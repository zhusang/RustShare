"""Package native test builds without publishing to a registry or GitHub Release."""

import argparse
import hashlib
import json
import os
import plistlib
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
from zipfile import ZipFile, ZIP_DEFLATED
import zlib

ROOT = Path(__file__).resolve().parents[1]
NOTICES = ROOT / "THIRD-PARTY-NOTICES.txt"


def project_version():
    if sys.version_info >= (3, 11):
        import tomllib
        return tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    # Apple's command line tools include Python 3.9. Let Cargo parse its own manifest.
    meta = subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version=1", "--locked"], cwd=ROOT)
    return next(p["version"] for p in json.loads(meta)["packages"]
                if Path(p["manifest_path"]).resolve() == ROOT / "Cargo.toml")


def run(*cmd):
    subprocess.run(cmd, check=True)


def build_macos(slices):
    targets = {"arm64": "aarch64-apple-darwin", "x86_64": "x86_64-apple-darwin"}
    native = targets[os.uname().machine]
    os.environ["MACOSX_DEPLOYMENT_TARGET"] = "13.0"
    if shutil.which("rustup"):
        installed = subprocess.check_output(["rustup", "target", "list", "--installed"], text=True)
        missing = [target for target in targets.values() if target not in installed.splitlines()]
        if missing:
            run("rustup", "target", "add", *missing)
    run("cargo", "test", "--release", "--locked", "--target", native)
    for arch, target in targets.items():
        folder = slices / arch
        folder.mkdir(parents=True)
        # Use Cargo's output paths even with a custom target dir or stale build folders.
        messages = subprocess.check_output([
            "cargo", "build", "--release", "--locked", "--target", target,
            "--message-format=json-render-diagnostics",
        ])
        for item in map(json.loads, messages.splitlines()):
            if item.get("executable") and item["target"]["name"] == "RustShare":
                shutil.copy(item["executable"], folder / "RustShare")
            if arch == "arm64" and item["reason"] == "build-script-executed":
                icon = Path(item["out_dir"]) / "mac-icon.rgba"
                if icon.is_file():
                    shutil.copyfile(icon, folder / icon.name)
        run("lipo", folder / "RustShare", "-verify_arch", arch)


def mac_icon(raw, output, tmp):
    # build.rs generates the same artwork as the Windows and in-app icons.
    pixels = raw.read_bytes()
    if len(pixels) != 1024 * 1024 * 4:
        raise ValueError("Invalid mac-icon.rgba")

    def chunk(name, data):
        return (struct.pack(">I", len(data)) + name + data
                + struct.pack(">I", zlib.crc32(name + data)))

    icons = tmp / "RustShare.iconset"
    icons.mkdir()
    source = icons / "icon_512x512@2x.png"
    rows = b"".join(b"\0" + pixels[i:i + 4096] for i in range(0, len(pixels), 4096))
    source.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", 1024, 1024, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
    )
    for size in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            suffix = "@2x" if scale == 2 else ""
            dest = icons / f"icon_{size}x{size}{suffix}.png"
            if dest != source:
                run("sips", "-Z", str(size * scale), source, "--out", dest)
    run("iconutil", "-c", "icns", icons, "-o", output)


def macos(archive, slices, tmp, version):
    app = tmp / "RustShare.app"
    resources = app / "Contents/Resources"
    resources.mkdir(parents=True)
    binary = app / "Contents/MacOS/RustShare"
    binary.parent.mkdir()
    run("lipo", "-create", slices / "arm64/RustShare", slices / "x86_64/RustShare",
        "-output", binary)
    binary.chmod(0o755)
    archs = subprocess.check_output(["lipo", "-archs", binary], text=True).split()
    if set(archs) != {"arm64", "x86_64"}:
        raise ValueError(f"Unexpected Universal architectures: {archs}")
    mac_icon(slices / "arm64/mac-icon.rgba", resources / "RustShare.icns", tmp)
    (resources / NOTICES.name).write_bytes(NOTICES.read_bytes())
    plist = app / "Contents/Info.plist"
    plist.write_bytes(plistlib.dumps({
        "CFBundleIdentifier": "com.github.zhusang.rustshare",
        "CFBundleExecutable": "RustShare",
        "CFBundleName": "RustShare",
        "CFBundleIconFile": "RustShare.icns",
        "CFBundlePackageType": "APPL",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "13.0",
        "NSHighResolutionCapable": True,
        "NSLocalNetworkUsageDescription": "RustShare 在你选择的局域网上提供文件共享和收集。",
    }))
    run("plutil", "-lint", plist)
    run("codesign", "--force", "--sign", "-", "--timestamp=none", app)
    run("codesign", "--verify", "--strict", "--verbose", app)
    run("ditto", "-c", "-k", "--keepParent", app, archive)
    # Test the exact archive that will be uploaded.
    run("ditto", "-x", "-k", archive, tmp / "verify")
    run("codesign", "--verify", "--strict", tmp / "verify/RustShare.app")


def linux(archive, tmp, version):
    tag = f"rustshare:{version}"
    image = tmp / f"rustshare-{version}-linux-amd64.tar"
    arch = subprocess.check_output(
        ["docker", "image", "inspect", "--format", "{{.Os}}/{{.Architecture}}", tag],
        text=True).strip()
    if arch != "linux/amd64":
        raise ValueError(f"Expected linux/amd64, got {arch}")
    run("docker", "image", "save", "-o", image, tag)
    deploy = ROOT / "deploy/linux"
    with ZipFile(archive, "w", ZIP_DEFLATED) as package:
        package.write(image, image.name)
        package.write(deploy / "compose.yaml", "compose.yaml")
        package.write(deploy / "README.md", "README.md")
        package.write(deploy / ".env.example", ".env.example")
        package.write(NOTICES, NOTICES.name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--windows", type=Path, metavar="EXE")
    group.add_argument("--linux", action="store_true")
    group.add_argument("--macos", type=Path, metavar="SLICES")
    group.add_argument("--build-macos", action="store_true",
                       help="Test, build both architectures and verify the Universal app on one Mac")
    args = parser.parse_args()
    if args.build_macos:
        if sys.platform != "darwin":
            parser.error("--build-macos requires macOS")
        os.chdir(ROOT)
        if not shutil.which("cargo"):
            os.environ["PATH"] = str(Path.home() / ".cargo/bin") + os.pathsep + os.environ["PATH"]
    version = project_version()
    platform = "Windows-x64" if args.windows else "Linux-amd64" if args.linux else "macOS-Universal"
    output = ROOT / "dist/packages" / platform
    output.mkdir(parents=True, exist_ok=True)
    name = f"RustShare-v{version}-{platform}.zip"
    with tempfile.TemporaryDirectory(dir=output) as temp:
        tmp = Path(temp)
        archive = tmp / name
        if args.build_macos:
            build_macos(tmp / "slices")
            macos(archive, tmp / "slices", tmp, version)
            run(sys.executable, ROOT / "qa/macos_smoke.py",
                tmp / "verify/RustShare.app/Contents/MacOS/RustShare")
        elif args.macos:
            macos(archive, args.macos, tmp, version)
        elif args.linux:
            linux(archive, tmp, version)
        else:
            with ZipFile(archive, "w", ZIP_DEFLATED) as package:
                package.write(args.windows, "RustShare.exe")
                package.write(NOTICES, NOTICES.name)
        with ZipFile(archive) as package:
            if package.testzip() is not None:
                raise ValueError("Archive verification failed")
        hasher = hashlib.sha256()
        with archive.open("rb") as stream:
            for block in iter(lambda: stream.read(1024 * 1024), b""):
                hasher.update(block)
        digest = hasher.hexdigest()
        archive.replace(output / name)
        (output / f"{name}.sha256").write_bytes(f"{digest}  {name}\n".encode("ascii"))
    print(f"{output / name}\nSHA-256 {digest}")


if __name__ == "__main__":
    main()
