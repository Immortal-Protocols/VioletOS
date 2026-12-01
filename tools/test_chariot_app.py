#!/usr/bin/env python3
"""Host tests for tools/chariot_app.py with a fake chariot CLI (no network)."""
import json
import os
import shlex
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import chariot_app as ca  # noqa: E402

AGENT_ID = "0123abcd-4567-89ab-cdef-0123456789ab"


class FakeChariot(ca.Chariot):
    def __init__(self, existing=()):
        super().__init__(binary="chariot", ssh="", log=lambda s: None)
        self.rows = list(existing)
        self.calls = []
        self.uploads = []

    def run(self, *args, input=None, timeout=120, check=True):
        self.calls.append(args)
        if args[0] == "list":
            head = "AGENT ID  SLUG  NAME  STATE\n"
            return head + "".join(f"{i}  agent-{n:06d}  {name}  active\n" for n, (i, name) in enumerate(self.rows))
        if args[0] == "deploy":
            self.rows.append((AGENT_ID, "-"))
        if args[0] == "rename":
            self.rows = [(i, args[2] if i == args[1] else n) for i, n in self.rows]
        return ""

    def ssh(self, agent, command, input=None, timeout=180):
        self.uploads.append((agent, command, input))
        return "unpacked 1\n"


def test_names():
    assert ca.agent_name("sketch-feed") == "violet-app-sketch-feed"
    for bad in ["", "Sketch", "a b", "-x", "x-", "../x"]:
        try:
            ca.agent_name(bad)
        except ca.Failed:
            continue
        raise AssertionError(bad)
    assert ca.url_for(AGENT_ID) == "https://agent-0123abcd456789abcdef0123456789ab.apps.chariots.sh"


def test_bundle_needs_server_and_skips_junk():
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        try:
            ca.bundle(d)
            raise AssertionError("no server.py accepted")
        except ca.Failed:
            pass
        (d / "server.py").write_text("print('hi')\n")
        (d / "static").mkdir()
        (d / "static/index.html").write_text("<p>feed</p>")
        (d / "__pycache__").mkdir()
        (d / "__pycache__/x.pyc").write_bytes(b"x")
        import io
        import tarfile
        names = tarfile.open(fileobj=io.BytesIO(ca.bundle(d)), mode="r:gz").getnames()
        assert sorted(names) == ["server.py", "static/index.html"], names


def test_first_deploy_creates_names_and_keeps_awake():
    with tempfile.TemporaryDirectory() as d:
        (Path(d) / "server.py").write_text("")
        fake = FakeChariot(existing=[("ffffffff-0000-0000-0000-000000000000", "violet-chariot")])
        checked = []
        result = ca.deploy("sketch", d, chariot=fake, healthy=checked.append)
        assert result == {"url": ca.url_for(AGENT_ID), "agent": "violet-app-sketch", "created": True}, result
        assert ("deploy", "--count", "1", "--image", "zeroclaw") in fake.calls
        assert ("rename", AGENT_ID, "violet-app-sketch") in fake.calls
        assert ("hibernate-after", "set", "90:00:00", "--agent", "violet-app-sketch") in fake.calls
        # Restarted after the upload so the new code runs, then checked.
        order = [c[0] for c in fake.calls]
        assert order.index("hibernate") > order.index("rename")
        assert fake.uploads and fake.uploads[0][0] == "violet-app-sketch"
        assert checked == [ca.url_for(AGENT_ID)]


def test_redeploy_reuses_the_agent():
    with tempfile.TemporaryDirectory() as d:
        (Path(d) / "server.py").write_text("")
        fake = FakeChariot(existing=[(AGENT_ID, "violet-app-sketch")])
        result = ca.deploy("sketch", d, chariot=fake, healthy=lambda u: None)
        assert result["created"] is False
        assert not any(c[0] in ("deploy", "rename") for c in fake.calls)


def test_unpack_script_installs_app_and_start():
    """Run the remote unpack exactly as the pod would, against a temp root."""
    with tempfile.TemporaryDirectory() as src, tempfile.TemporaryDirectory() as root:
        (Path(src) / "server.py").write_text("v2")
        (Path(root) / "app").mkdir()
        (Path(root) / "app/old.py").write_text("v1")
        script = ca.UNPACK.replace(repr(ca.APP), repr(root))
        p = subprocess.run([sys.executable, "-c", script, '{"format":"chariot-agent-app/v1"}', ca.START],
                           input=ca.bundle(src), capture_output=True)
        assert p.returncode == 0, p.stderr
        assert (Path(root) / "app/server.py").read_text() == "v2"
        assert not (Path(root) / "app/old.py").exists()
        assert json.loads((Path(root) / "app.json").read_text())["format"] == "chariot-agent-app/v1"
        start = Path(root) / "start"
        assert os.stat(start).st_mode & 0o700 == 0o700
        assert "DATA_DIR=" in start.read_text() and "server.py" in start.read_text()


def test_ssh_command_quotes_the_payload():
    with tempfile.TemporaryDirectory() as d:
        (Path(d) / "server.py").write_text("")
        fake = FakeChariot(existing=[(AGENT_ID, "violet-app-x")])
        ca.deploy("x", d, chariot=fake, healthy=lambda u: None)
        command = fake.uploads[0][1]
        argv = shlex.split(command.split("&&", 1)[1])
        assert argv[:2] == ["/usr/bin/python3", "-c"] and argv[2] == ca.UNPACK and argv[4] == ca.START


def test_health_wait_retries_then_gives_up():
    answers = iter([503, 503, 200])
    ca.wait_healthy("https://x", timeout=60, sleep=lambda s: None, fetch=lambda u: next(answers))
    try:
        ca.wait_healthy("https://x", timeout=0.01, sleep=lambda s: time.sleep(0.01), fetch=lambda u: 503)
        raise AssertionError("no timeout")
    except ca.Failed as e:
        assert "HTTP 503" in str(e)


def test_template_server_answers_health():
    """The workspace's server template runs as the start script runs it."""
    template = Path(__file__).resolve().parent / "agent-workspace/servers/example/server.py"
    if not template.exists():
        return
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    with tempfile.TemporaryDirectory() as data:
        env = {**os.environ, "PORT": str(port), "HOST": "127.0.0.1", "DATA_DIR": data}
        server = subprocess.Popen([sys.executable, str(template)], env=env, cwd=template.parent,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            base = f"http://127.0.0.1:{port}"
            for _ in range(50):
                try:
                    assert urllib.request.urlopen(base + "/health", timeout=1).status == 200
                    break
                except OSError:
                    time.sleep(0.1)
            else:
                raise AssertionError("template server never answered /health")
            body = json.dumps({"text": "hi"}).encode()
            req = urllib.request.Request(base + "/items", data=body, headers={"Content-Type": "application/json"})
            assert urllib.request.urlopen(req, timeout=2).status == 201
            items = json.loads(urllib.request.urlopen(base + "/items", timeout=2).read())
            assert [i["text"] for i in items] == ["hi"], items
        finally:
            server.terminate()
            server.wait()


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok", name)
