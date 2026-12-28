#!/usr/bin/env python3
"""Shared Chariot router. Chariot terminates TLS. The private release socket is SSH-only."""
from concurrent.futures import ThreadPoolExecutor
import argparse
import contextlib
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import signal
import socket
import socketserver
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler
from http.server import ThreadingHTTPServer as StandardServer

MAX_BINARY = 32 << 20
MAX_BODY = 4 << 20
APP_ID = re.compile(r"[a-z0-9][a-z0-9_-]{0,11}")


def atomic(path, data, mode):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
        try:
            out.write(data)
            os.fchmod(out.fileno(), mode)
            out.flush()
            os.fsync(out.fileno())
            out.close()
            os.replace(out.name, path)
            fd = os.open(path.parent, os.O_RDONLY)
            try:
                os.fsync(fd)
            finally:
                os.close(fd)
        finally:
            Path(out.name).unlink(missing_ok=True)


def isolated(binary, data, listener):
    # Only fd 0 (the listening socket) and /data cross into the new namespaces.
    command = ["/usr/bin/bwrap", "--unshare-all", "--die-with-parent", "--new-session",
               "--clearenv", "--setenv", "DATA_DIR", "/data", "--setenv", "DATABASE_PATH",
               "/data/shared.sqlite3", "--ro-bind", str(binary), "/server", "--bind",
               str(data), "/data", "--tmpfs", "/tmp", "--chdir", "/data", "/server"]
    return subprocess.Popen(command, stdin=listener, stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL, env={})


def reviewed_trial(approved):
    """Run only the operator-reviewed, app-bound trial binaries on restricted pods."""
    def launch(binary, data, listener):
        allowed = approved.get(binary.parent.name, ())
        if binary.name not in allowed or hashlib.sha256(binary.read_bytes()).hexdigest() != binary.name:
            raise ValueError("binary has no operator approval for this app")
        return subprocess.Popen([binary], cwd=data, stdin=listener, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, env={"DATA_DIR": str(data),
                                "DATABASE_PATH": str(data / "shared.sqlite3")})
    return launch


class ThreadingHTTPServer(StandardServer):
    """The standard one lets five callers wait and hangs up on the sixth: eight phones that wrote at once were a reset now and then."""
    request_queue_size = 128


class Running:
    def __init__(self, version, process, port):
        self.version = version
        self.process = process
        self.port = port
        self.requests = 0
        self.retired = False

    def stop(self):
        self.process.terminate()
        try:
            self.process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


class Host:
    def __init__(self, root, launch=isolated):
        self.root = Path(root).resolve()
        self.data = self.root / "data"
        self.apps = self.root / "apps"
        self.data.mkdir(parents=True, exist_ok=True)
        self.apps.mkdir(exist_ok=True)
        self.launch = launch
        # Linux delivers parent-death signals when the spawning *thread* exits.
        # A release must outlive the HTTP worker that received its deploy.
        self.launch_thread = ThreadPoolExecutor(max_workers=1, thread_name_prefix="app-launch")
        self.active = {}
        self.locks = {}
        self.lock = threading.Lock()

    def start(self, binary):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            port = listener.getsockname()[1]
            proc = self.launch_thread.submit(self.launch, binary, self.data, listener).result()
        running = Running(binary.name, proc, port)
        try:
            deadline = time.monotonic() + 10
            while proc.poll() is None and time.monotonic() < deadline:
                conn = http.client.HTTPConnection("127.0.0.1", port, timeout=.5)
                try:
                    conn.request("GET", "/health")
                    if conn.getresponse().status == 200:
                        return running
                except (OSError, http.client.HTTPException):
                    pass
                finally:
                    conn.close()
                time.sleep(.05)
            raise ValueError("candidate did not pass its health check")
        except BaseException:
            running.stop()
            raise

    def select(self, name, payload=None, rollback=False, repository=None):
        if not APP_ID.fullmatch(name):
            raise ValueError("invalid app ID")
        with self.lock:
            lock = self.locks.setdefault(name, threading.Lock())
        with lock:
            directory = self.apps / name
            directory.mkdir(exist_ok=True)
            manifest = directory / "release.json"
            state = json.loads(manifest.read_bytes()) if manifest.exists() else {}
            if repository is not None and state and state.get("repository") != repository:
                raise ValueError("app belongs to another repository")
            if payload is not None:
                version = hashlib.sha256(payload).hexdigest()
                binary = directory / version
                if not binary.exists():
                    atomic(binary, payload, 0o500)
            else:
                version = state.get("previous" if rollback else "active")
                if not version:
                    raise ValueError("no saved release")
                binary = directory / version
            old = self.active.get(name)
            if old and old.version == version and old.process.poll() is None:
                return version
            try:
                new = self.start(binary)
            except (ValueError, OSError):
                if version not in (state.get("active"), state.get("previous")):
                    binary.unlink(missing_ok=True)
                raise
            try:
                if state.get("active") != version:
                    atomic(manifest, json.dumps(dict(active=version, previous=state.get("active"), repository=repository or state.get("repository"))).encode(), 0o600)
            except BaseException:
                new.stop()
                raise
            with self.lock:
                self.active[name] = new
                if old:
                    old.retired = True
                drain = old and old.requests == 0
            if drain:
                old.stop()
            previous = state.get("previous") if version == state.get("active") else state.get("active")
            for saved in directory.iterdir():
                if re.fullmatch(r"[a-f0-9]{64}", saved.name) and saved.name not in (version, previous):
                    saved.unlink(missing_ok=True)
            return version

    @contextlib.contextmanager
    def route(self, name):
        with self.lock:
            running = self.active.get(name)
            if running:
                running.requests += 1
        try:
            yield running
        finally:
            if running:
                with self.lock:
                    running.requests -= 1
                    drain = running.retired and running.requests == 0
                if drain:
                    running.stop()

    def restore(self):
        for manifest in sorted(self.apps.glob("*/release.json")):
            name = manifest.parent.name
            try:
                self.select(name)
            except (ValueError, OSError):
                try:
                    self.select(name, rollback=True)
                except (ValueError, OSError):
                    print(f"could not restore {name}", flush=True)


class Handler(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(30)

    def log_message(self, *args):
        pass

    def reply(self, status, body=b"", content_type="text/plain"):
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Content-Type", content_type)
        self.end_headers()
        self.wfile.write(body)

    def body(self, limit):
        lengths = self.headers.get_all("Content-Length", [])
        if self.headers.get("Transfer-Encoding") or len(lengths) > 1:
            raise ValueError("unsupported body framing")
        length = int(lengths[0]) if lengths else 0
        if length < 0 or length > limit:
            raise ValueError("invalid body size")
        body = self.rfile.read(length)
        if len(body) != length:
            raise ValueError("incomplete body")
        return body


class Control(Handler):
    def do_POST(self):
        parts = self.path.split("/")
        if len(parts) != 3 or parts[1] not in ("deploy", "rollback"):
            return self.reply(404)
        try:
            repo = self.headers.get("X-Violet-Repository", "")
            if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo):
                raise ValueError("invalid repository")
            body = self.body(MAX_BINARY)
            version = self.server.host.select(parts[2], body if parts[1] == "deploy" else None,
                                               rollback=parts[1] == "rollback", repository=repo.lower())
            self.reply(200, version.encode())
        except (ValueError, OSError) as error:
            self.reply(400, str(error).encode())


class Router(Handler):
    def forward(self):
        if self.path == "/health":
            return self.reply(200, b"ok")
        path, sep, query = self.path.partition("?")
        parts = path.split("/", 3)
        if len(parts) < 3 or parts[1] != self.server.owner:
            return self.reply(404)
        with self.server.host.route(parts[2]) as running:
            if not running:
                return self.reply(404)
            conn = http.client.HTTPConnection("127.0.0.1", running.port, timeout=20)
            try:
                body = self.body(MAX_BODY)
                target = "/" + (parts[3] if len(parts) == 4 else "") + sep + query
                headers = {k: self.headers[k] for k in ("Content-Type", "Accept", "Authorization")
                           if self.headers.get(k)}
                conn.request(self.command, target, body, headers)
                response = conn.getresponse()
                data = response.read(MAX_BODY + 1)
                if len(data) > MAX_BODY:
                    return self.reply(502)
                self.reply(response.status, data, response.getheader("Content-Type", "application/octet-stream"))
            except ValueError:
                self.reply(400)
            except (OSError, http.client.HTTPException):
                self.reply(502)
            finally:
                conn.close()

    do_GET = do_POST = do_PUT = do_DELETE = do_PATCH = forward


class PrivateServer(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True


class PrivateConnection(http.client.HTTPConnection):
    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(str(self.socket_path))


def release(root, action, app, payload, repository):
    conn = PrivateConnection("localhost", timeout=45)
    conn.socket_path = root / "control"
    try:
        conn.request("POST", f"/{action}/{app}", payload, {"X-Violet-Repository": repository})
        response = conn.getresponse()
        message = response.read().decode()
        if response.status != 200:
            raise ValueError(message)
        return message
    finally:
        conn.close()


def serve(root, owner, port, approved=None):
    import fcntl
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    with (root / "host.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        host = Host(root, reviewed_trial(approved) if approved is not None else isolated)
        path = root / "control"
        path.unlink(missing_ok=True)
        with PrivateServer(str(path), Control) as control, ThreadingHTTPServer(("127.0.0.1", port), Router) as public:
            os.chmod(path, 0o600)
            control.host = public.host = host
            public.owner = owner
            host.restore()
            threading.Thread(target=control.serve_forever, daemon=True).start()
            try:
                public.serve_forever()
            finally:
                control.shutdown()
                for proc in host.active.values():
                    proc.stop()


if __name__ == "__main__":
    import sys
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=("serve", "deploy", "rollback"))
    p.add_argument("name")
    p.add_argument("--reviewed-trial", type=Path)
    p.add_argument("--digest")
    p.add_argument("--repository", default="")
    p.add_argument("--root", type=Path, default=Path("/agent-data/workspace/.violet-host"))
    args = p.parse_args()
    if args.action == "serve":
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
        approved = json.loads(args.reviewed_trial.read_bytes()) if args.reviewed_trial else None
        serve(args.root, args.name, int(os.environ.get("PORT", "8090")), approved)
    else:
        payload = sys.stdin.buffer.read(MAX_BINARY + 1)
        if len(payload) > MAX_BINARY:
            sys.exit("binary too large")
        if args.action == "deploy" and hashlib.sha256(payload).hexdigest() != args.digest:
            sys.exit("binary digest mismatch")
        print(release(args.root, args.action, args.name, payload, args.repository))
