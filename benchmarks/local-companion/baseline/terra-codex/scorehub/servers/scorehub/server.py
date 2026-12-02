"""Chariot shared-score backend; DATA_DIR persists across restarts."""
import json
import os
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

DATA = Path(os.environ.get("DATA_DIR", "."))
STORE = DATA / "score.json"
LOCK = threading.Lock()
MAX_BODY = 1024


def load():
    try:
        value = json.loads(STORE.read_text())
    except FileNotFoundError:
        return 0
    if not isinstance(value, dict) or type(value.get("score")) is not int:
        raise ValueError("invalid stored score")
    return value["score"]


def save(score):
    DATA.mkdir(parents=True, exist_ok=True)
    tmp = STORE.with_suffix(".tmp")
    tmp.write_text(json.dumps({"score": score}))
    tmp.replace(STORE)


class Handler(BaseHTTPRequestHandler):
    def reply(self, status, value, kind="application/json"):
        data = value.encode() if isinstance(value, str) else json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/health":
            return self.reply(200, "ok", "text/plain")
        if self.path != "/score":
            return self.reply(404, {"error": "not found"})
        try:
            with LOCK:
                score = load()
            self.reply(200, {"score": score})
        except (OSError, ValueError):
            self.reply(500, {"error": "storage unavailable"})

    def do_POST(self):
        if self.path != "/score":
            return self.reply(404, {"error": "not found"})
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= MAX_BODY:
                raise ValueError()
            data = json.loads(self.rfile.read(length))
            if not isinstance(data, dict) or type(data.get("delta")) is not int or data["delta"] != 1:
                raise ValueError()
        except (ValueError, UnicodeDecodeError):
            return self.reply(400, {"error": "delta must be 1"})
        try:
            with LOCK:
                score = load() + 1
                save(score)
            self.reply(200, {"score": score})
        except (OSError, ValueError):
            self.reply(500, {"error": "storage unavailable"})

    def log_message(self, format, *args):
        pass


if __name__ == "__main__":
    ThreadingHTTPServer((os.environ.get("HOST", "127.0.0.1"), int(os.environ.get("PORT", "8090"))), Handler).serve_forever()
