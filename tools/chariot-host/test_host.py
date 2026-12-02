"""Local release trial. The launch adapter runs host binaries on the Mac."""
import concurrent.futures
import hashlib
import http.client
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest

from deploy import broker, submit
from host import Host, PrivateServer, Control, Router, ThreadingHTTPServer, release

# Cheap unit-test binary. Set the two environment variables below for the
# compiled Sketch Feed and Scorekeeper binaries from their individual repos.
SCRIPT = b"""#!/usr/bin/env python3
import os, socket, sqlite3
from pathlib import Path
from http.server import BaseHTTPRequestHandler, HTTPServer
db = sqlite3.connect(os.environ["DATABASE_PATH"])
db.execute('CREATE TABLE IF NOT EXISTS profile(name TEXT)')
file = Path(os.environ["DATA_DIR"]) / 'shared.txt'
class App(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers['Content-Length'])).decode()
        if self.path == '/file': file.write_text(body)
        elif self.path == '/profile':
            with db:
                db.execute('DELETE FROM profile')
                db.execute('INSERT INTO profile VALUES (?)', (body,))
        self.send_response(200)
        self.end_headers()
    def do_GET(self):
        body = 'ok'
        if self.path == '/profile': body = db.execute('SELECT name FROM profile').fetchone()[0]
        if self.path == '/file': body = file.read_text()
        self.send_response(200)
        self.end_headers()
        self.wfile.write(body.encode())
    def log_message(self, *args): pass
s = HTTPServer(('localhost', 0), App, bind_and_activate=False)
s.socket.close()
s.socket = socket.socket(fileno=0)
s.serve_forever()
"""


def native(binary, data, listener):
    return subprocess.Popen([binary], stdin=listener, env={**os.environ, "DATA_DIR": str(data),
                            "DATABASE_PATH": str(data / "shared.sqlite3")})


class Trial(unittest.TestCase):
    def test_scoped_offline_channel(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            channel = root / "channel"
            channel.mkdir()
            running = threading.Event()
            running.set()
            attempts = []

            def publish(body):
                attempts.append(body)
                if len(attempts) == 1:
                    raise ValueError("interrupted before acknowledgement")
                return {"url": "https://trial.invalid/account/sketch-feed",
                        "release": hashlib.sha256(body).hexdigest()}

            worker = threading.Thread(target=broker, args=(channel, publish), kwargs={"valid": running.is_set})
            worker.start()
            try:
                binary = root / "server"
                binary.write_bytes(b"candidate")
                with self.assertRaisesRegex(ValueError, "interrupted"):
                    submit(channel, binary)
                self.assertEqual(submit(channel, binary)["release"], hashlib.sha256(b"candidate").hexdigest())
                self.assertEqual(attempts, [b"candidate", b"candidate"])
            finally:
                running.clear()
                worker.join(2)
            self.assertFalse(worker.is_alive())

    def test_two_routes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            launch_threads = []
            def launch(binary, data, listener):
                launch_threads.append(threading.current_thread())
                return native(binary, data, listener)
            host = Host(root, launch)
            with PrivateServer(str(root / "control"), Control) as control, ThreadingHTTPServer(("127.0.0.1", 0), Router) as router:
                control.host = router.host = host
                router.owner = "trial"
                for server in (control, router):
                    threading.Thread(target=server.serve_forever, kwargs={"poll_interval": .01}, daemon=True).start()
                    self.addCleanup(server.shutdown)
                def request(app, path, data=None):
                    conn = http.client.HTTPConnection(*router.server_address, timeout=4)
                    try:
                        conn.request("POST" if data is not None else "GET", "/trial/" + app + path, data)
                        response = conn.getresponse()
                        return response.status, response.read()
                    finally:
                        conn.close()

                def install(app, binary, repo=None):
                    return release(root, "deploy", app, binary, repo or "trial/" + app)

                def stop():
                    for proc in host.active.values():
                        proc.stop()
                self.addCleanup(stop)
                bins = {}
                for app, var in (("sketch-feed", "VIOLET_SKETCH_BINARY"), ("scorekeeper", "VIOLET_SCORE_BINARY")):
                    bins[app] = Path(os.environ[var]).read_bytes() if var in os.environ else SCRIPT
                    install(app, bins[app])
                # bwrap --die-with-parent observes the spawning Linux thread.
                # Both control request handlers have returned; its owner lives on.
                self.assertIs(launch_threads[0], launch_threads[1])
                self.assertTrue(launch_threads[0].is_alive())
                def cross_writes(app, other):
                    for path in ("/profile", "/file"):
                        self.assertEqual(request(app, path, b"from " + app.encode())[0], 200)
                        self.assertEqual(request(other, path), (200, b"from " + app.encode()))
                cross_writes("scorekeeper", "sketch-feed")
                cross_writes("sketch-feed", "scorekeeper")
                with concurrent.futures.ThreadPoolExecutor() as pool:
                    writes = [pool.submit(request, app, "/profile", str(i).encode())
                              for i, app in enumerate(["scorekeeper", "sketch-feed"] * 4)]
                    self.assertTrue(all(job.result()[0] == 200 for job in writes))
                if "VIOLET_SCORE_BINARY" in os.environ:
                    self.assertEqual(request("scorekeeper", "/point", b""), (200, b"1"))
                    self.assertEqual(request("sketch-feed", "/point", b"")[0], 404)
                    self.assertEqual(request("sketch-feed", "/items", b"picture")[0], 201)
                    self.assertEqual(request("sketch-feed", "/items.txt"), (200, b"picture"))
                unchanged = host.active["scorekeeper"]
                original = host.active["sketch-feed"]
                # A separate linked binary is supplied for the native trial.
                upgrade = (Path(os.environ["VIOLET_UPGRADE_BINARY"]).read_bytes()
                           if "VIOLET_UPGRADE_BINARY" in os.environ else SCRIPT + b"\n# v2\n")
                with host.route("sketch-feed") as inflight, concurrent.futures.ThreadPoolExecutor() as pool:
                    updates = [pool.submit(install, "sketch-feed", upgrade) for _ in range(3)]
                    while not all(job.done() for job in updates):
                        self.assertEqual(request("scorekeeper", "/health"), (200, b"ok"))
                    self.assertEqual(len({job.result() for job in updates}), 1)
                    self.assertIs(inflight, original)
                    self.assertIsNone(inflight.process.poll())
                self.assertIsNotNone(original.process.poll())
                self.assertIs(unchanged, host.active["scorekeeper"])
                self.assertIsNot(original, host.active["sketch-feed"])
                with self.assertRaises(ValueError):
                    install("scorekeeper", upgrade, "trial/sketch-feed")
                with self.assertRaises(ValueError):
                    install("sketch-feed", b"#!/bin/sh\nexit 1\n")
                self.assertEqual(request("sketch-feed", "/health"), (200, b"ok"))
                self.assertEqual(release(root, "rollback", "sketch-feed", b"", "trial/sketch-feed"), original.version)
                before = request("scorekeeper", "/profile")
                stop()
                host = Host(root, native)
                host.restore()
                router.host = control.host = host
                self.assertEqual(request("sketch-feed", "/profile"), before)
                self.assertEqual(request("scorekeeper", "/file"), (200, b"from sketch-feed"))
                self.assertEqual(request("unknown", "/health")[0], 404)
                router.shutdown()
                control.shutdown()


if __name__ == "__main__":
    unittest.main()
