"""Start a native Mac build with an isolated loopback-only share on the runner."""
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import tempfile
import time
from urllib.error import URLError
from urllib.request import build_opener, ProxyHandler


def check(binary, home):
    config = home / "Library/Application Support/RustShare"
    config.mkdir(parents=True)
    folder = home / "共享"
    folder.mkdir()
    payload = secrets.token_bytes(64)
    (folder / "sample.txt").write_bytes(payload)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        ip, port = sock.getsockname()
    share = dict(id=secrets.token_hex(16), name="共享", paths=[str(folder)], folder=True,
                 mode="read", password=None, expires=0, max_mb=1, enabled=True)
    settings = dict(ip=ip, port=port, running=True, shares=[share])
    (config / "shares.json").write_text(json.dumps(settings), encoding="utf-8")
    url = f"http://{ip}:{port}/s/{share['id']}/file?path=sample.txt"
    client = build_opener(ProxyHandler({}))
    app = subprocess.Popen([binary], env=dict(os.environ, HOME=str(home)))
    try:
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline:
            if app.poll() is not None:
                raise RuntimeError(f"RustShare exited during startup ({app.returncode})")
            try:
                with client.open(url, timeout=3) as response:
                    if response.read() != payload:
                        raise RuntimeError("Downloaded file did not match the test fixture")
                print(f"Native startup and download passed on {os.uname().machine}")
                return
            except URLError:
                time.sleep(0.5)
        raise TimeoutError("RustShare did not serve the test file")
    finally:
        if app.poll() is None:
            app.terminate()
            try:
                app.wait(timeout=5)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()


if __name__ == "__main__":
    if sys.platform != "darwin":
        raise SystemExit("Run this check on macOS")
    with tempfile.TemporaryDirectory() as root:
        check(Path(sys.argv[1]).resolve(strict=True), Path(root).resolve())
