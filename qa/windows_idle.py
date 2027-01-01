"""Exercise the real Windows message loop using an isolated, loopback-only preview build."""
import ctypes as ct
from ctypes import wintypes as win
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
from urllib.request import build_opener, ProxyHandler


def build_preview():
    # Only preview builds honor RUSTSHARE_PREVIEW. Never launch the installed copy.
    result = subprocess.run(
        ["cargo", "build", "--locked", "--release", "--features", "preview",
         "--message-format=json-render-diagnostics"],
        cwd=Path(__file__).resolve().parents[1], check=True, stdout=subprocess.PIPE,
    )
    for line in result.stdout.splitlines():
        event = json.loads(line)
        if event.get("executable") and event["target"]["name"] == "RustShare":
            return event["executable"]
    raise RuntimeError("Missing preview executable")


def main_window(pid):
    windows = []

    @ct.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
    def visit(hwnd, _):
        owner = win.DWORD()
        user.GetWindowThreadProcessId(hwnd, ct.byref(owner))
        if owner.value == pid and user.IsWindowVisible(hwnd):
            title = ct.create_unicode_buffer(128)
            user.GetWindowTextW(hwnd, title, len(title))
            if title.value.startswith("RustShare v"):
                windows.append(hwnd)
        return True

    user.EnumWindows(visit, 0)
    return windows[0] if windows else None


def cpu_seconds(process):
    times = [ct.c_uint64() for _ in range(4)]
    if not ct.windll.kernel32.GetProcessTimes(win.HANDLE(process._handle),
                                              *(ct.byref(t) for t in times)):
        raise ct.WinError()
    return (times[2].value + times[3].value) / 10_000_000


def check(binary, root):
    folder = root / "public"
    folder.mkdir()
    (folder / "example.txt").write_bytes(b"sample")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        ip, port = sock.getsockname()
    expires = int(time.time()) + 10
    share = dict(id="test", name="test", paths=[str(folder)], folder=True,
                 mode="read", password=None, expires=expires, max_mb=1, enabled=True)
    settings = dict(ip=ip, port=port, running=True, close_action="tray", shares=[share])
    (root / "shares.json").write_text(json.dumps(settings), encoding="utf-8")
    env = dict(os.environ, RUSTSHARE_PREVIEW=str(root))
    env.pop("RUSTSHARE_CAPTURE", None)
    env.pop("RUSTSHARE_PAGE", None)
    app = subprocess.Popen([binary], env=env)
    try:
        while not (hwnd := main_window(app.pid)):
            if app.poll() is not None or time.time() >= expires - 4:
                raise RuntimeError("Window did not appear")
            time.sleep(0.05)
        if not user.PostMessageW(hwnd, 0x0010, 0, 0):  # WM_CLOSE -> tray
            raise ct.WinError()
        time.sleep(0.6)
        if user.IsWindowVisible(hwnd):
            raise RuntimeError("Window did not hide")
        client = build_opener(ProxyHandler({}))
        with client.open(f"http://{ip}:{port}/s/test/file?path=example.txt", timeout=2) as r:
            if r.read() != b"sample":
                raise RuntimeError("Background download failed")
        start = cpu_seconds(app)
        time.sleep(2)
        used = cpu_seconds(app) - start
        print(f"Tray idle CPU time: {used:.3f} s over 2 s")
        if used > 0.4:
            raise RuntimeError("High CPU while hidden")
        time.sleep(max(0, expires + 1 - time.time()))
        with socket.socket() as sock:
            sock.bind((ip, port))  # Expiry must release the port even without a visible window.
        if app.poll() is not None or user.IsWindowVisible(hwnd):
            raise RuntimeError("Expected RustShare to stay in the tray")
    finally:
        if app.poll() is None:
            app.terminate()
        app.wait(timeout=5)


if __name__ == "__main__":
    if sys.platform != "win32":
        raise SystemExit("Run this check on a Windows desktop")
    user = ct.windll.user32
    with tempfile.TemporaryDirectory() as temp:
        check(build_preview(), Path(temp).resolve())
