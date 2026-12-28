"""Exercise the actual offline image, Compose settings, CLI, and guest API."""

import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import tempfile
import time
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import build_opener, ProxyHandler, Request

ROOT = Path(__file__).resolve().parents[1]
COMPOSE = ROOT / "deploy/linux/compose.yaml"


def check(temp):
    data = temp / "data"
    # Deliberately overlap the mounts to ensure a second path to /config cannot leak it.
    config = data / "RustSharePrefs"
    shared = data / "课程资料"
    inbox = data / "收集"
    for directory in (data, shared, inbox, config):
        directory.mkdir()
    (shared / "hello.txt").write_bytes(b"hello")
    (data / "report.txt").write_bytes(b"report")
    uid = (os.getuid() or 1000) if hasattr(os, "getuid") else 1000
    gid = (os.getgid() or 1000) if hasattr(os, "getgid") else 1000
    if hasattr(os, "getuid") and os.getuid() == 0:
        for directory in (data, shared, inbox, config):
            os.chown(directory, uid, gid)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    origin = f"http://127.0.0.1:{port}"
    client = build_opener(ProxyHandler({}))
    env = dict(os.environ, RUSTSHARE_HOST_IP="127.0.0.1", RUSTSHARE_PORT=str(port),
               RUSTSHARE_UID=str(uid), RUSTSHARE_GID=str(gid),
               RUSTSHARE_DATA=str(data), RUSTSHARE_CONFIG=str(config))
    project = "rustshare-qa-" + secrets.token_hex(5)

    def compose(*args, stdin="", ok=True):
        result = subprocess.run(
            ["docker", "compose", "-p", project, "-f", str(COMPOSE), *args],
            env=env, encoding="utf-8", errors="replace", input=stdin, capture_output=True,
            timeout=90,
        )
        if (result.returncode == 0) != ok:
            raise AssertionError((args, result.stdout, result.stderr))
        return result.stdout.strip()

    def cli(*args, **kw):
        return compose("exec", "-T", "rustshare", "rustshare", *args, **kw)

    def ready():
        for _ in range(40):
            try:
                return cli("status")
            except AssertionError:
                time.sleep(0.25)
        raise AssertionError(compose("logs", "rustshare"))

    def request(path, status=200, data=None, cookie=None):
        headers = {"X-RustShare": "1", "Origin": origin}
        if cookie:
            headers["Cookie"] = cookie
        method = "GET" if data is None else "PUT"
        if isinstance(data, dict):
            method = "POST"
            headers["Content-Type"] = "application/json"
            data = json.dumps(data).encode()
        req = Request(origin + path, data=data, headers=headers, method=method)
        try:
            response = client.open(req, timeout=12)
        except HTTPError as e:
            response = e
        with response:
            body = response.read()
            assert response.status == status, (path, response.status, body[:200])
            return body, response.headers.get("Set-Cookie", "").split(";")[0]

    try:
        compose("up", "-d")
        assert "stopped" in ready()
        cli("share", "add", "/config", ok=False)
        cli("share", "add", "/data/RustSharePrefs", ok=False)
        cli("share", "add", "/data/RustSharePrefs/shares.json", ok=False)
        root_id = cli("share", "add", "/data").split()[0]
        listing = json.loads(request("/s/" + root_id + "/list")[0])
        assert all(entry["name"] != "RustSharePrefs" for entry in listing["entries"])
        cli("share", "remove", root_id)
        cli("share", "add", "/data/../config", ok=False)
        result = cli("share", "add", "/data/课程资料", "--mode", "read")
        assert origin + "/课程资料" in result
        key = result.split()[0]
        url = "/s/" + key
        assert request(url + "/file?path=hello.txt")[0] == b"hello"
        request(url + "/upload?name=test.txt", 403, b"blocked")
        secret = secrets.token_urlsafe(12)
        cli("user", "set", key, "writer", "--writable", stdin=secret + "\n")
        cli("share", "edit", key, "--mode", "private", "--max-mb", "2")
        cli("user", "remove", key, "writer", ok=False)
        request(url + "/list", 401)
        _, cookie = request(url + "/access", 204, {"user": "writer", "password": secret})
        assert cookie.startswith("rs_session=")
        request(url + "/upload?name=test.txt", 200, b"saved", cookie)
        assert (shared / "test.txt").read_bytes() == b"saved"
        assert secret not in (config / "shares.json").read_text(encoding="utf-8")
        assert "test.txt" in cli("logs")
        cli("share", "pause", key)
        assert "stopped" in cli("status")
        cli("share", "resume", key)
        request(url + "/list", 401, cookie=cookie)
        report = cli("share", "add", "/data/report.txt", "--alias", "report",
                     "--password", stdin=secret + "\n").split()[0]
        request("/report/file?path=report.txt", 401)
        _, guest = request("/report/access", 204, {"password": secret})
        assert request("/report/file?path=report.txt", cookie=guest)[0] == b"report"
        cli("share", "edit", report, "--clear-password")
        assert request("/report/file?path=report.txt")[0] == b"report"
        box = cli("share", "add", "/data/收集", "--mode", "inbox").split()[0]
        request("/s/" + box + "/upload?" + urlencode({"name": "file.txt", "owner": "小李"}),
                data=b"inbox")
        assert (inbox / "小李/file.txt").read_bytes() == b"inbox"
        cli("stop")
        assert "stopped" in cli("status")
        cli("start")
        compose("restart")
        assert "online" in ready()
        assert key in cli("share", "list")
        request(url + "/list", 401)
        cli("share", "remove", key)
        request(url + "/list", 410)
        assert (shared / "hello.txt").read_bytes() == b"hello"
        cli("share", "edit", report, "--expires", "1")
        time.sleep(2)
        request("/report/list", 410)
        cli("share", "resume", report, ok=False)
        cli("share", "edit", report, "--expires", "0")
        assert request("/report/file?path=report.txt")[0] == b"report"
        print("Compose, CLI, access controls, transfers and restart passed.")
    finally:
        compose("down", "--timeout", "10")


if __name__ == "__main__":
    (ROOT / ".work").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / ".work") as tmp:
        check(Path(tmp))
