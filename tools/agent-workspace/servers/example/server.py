"""A full-stack app's backend: a shared list of items, kept in $DATA_DIR.

Runs on the app's own Chariot agent (deploy_backend), behind HTTPS at
https://agent-<id>.apps.chariots.sh. Standard library only. The start script
sets PORT, HOST (127.0.0.1) and DATA_DIR (kept across redeploys).

    GET  /health        200 "ok" (the deploy waits for it)
    GET  /items         the newest 50 items as JSON, newest first
    GET  /items.txt     the same as lines: id<TAB>time<TAB>text (easy to parse on the phone)
    POST /items         {"text": "..."} or a plain-text body; answers 201 with the item
"""
import json
import os
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

DATA = Path(os.environ.get("DATA_DIR", "."))
STORE = DATA / "items.json"
MAX_BODY = 256 << 10
KEEP = 500
lock = threading.Lock()


def load():
    try:
        return json.loads(STORE.read_text())
    except (OSError, ValueError):
        return []


def save(items):
    DATA.mkdir(parents=True, exist_ok=True)
    tmp = STORE.with_suffix(".tmp")
    tmp.write_text(json.dumps(items[-KEEP:]))
    tmp.replace(STORE)


class Handler(BaseHTTPRequestHandler):
    def reply(self, status, body, kind="application/json"):
        data = body if isinstance(body, bytes) else body.encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/health":
            return self.reply(200, "ok", "text/plain")
        with lock:
            items = load()[-50:][::-1]
        if self.path == "/items":
            return self.reply(200, json.dumps(items))
        if self.path == "/items.txt":
            lines = "".join(f"{i['id']}\t{i['time']}\t{i['text']}\n" for i in items)
            return self.reply(200, lines, "text/plain; charset=utf-8")
        self.reply(404, json.dumps({"error": "not found"}))

    def do_POST(self):
        if self.path != "/items":
            return self.reply(404, json.dumps({"error": "not found"}))
        n = int(self.headers.get("Content-Length") or 0)
        if n <= 0 or n > MAX_BODY:
            return self.reply(413, json.dumps({"error": "empty or too large"}))
        raw = self.rfile.read(n).decode("utf-8", "replace")
        try:
            text = json.loads(raw)["text"] if self.headers.get("Content-Type", "").startswith("application/json") else raw
        except (ValueError, KeyError, TypeError):
            return self.reply(400, json.dumps({"error": "send {\"text\": ...}"}))
        text = str(text).replace("\t", " ").replace("\n", " ")
        with lock:
            items = load()
            item = {"id": (items[-1]["id"] + 1) if items else 1, "time": int(time.time()), "text": text}
            items.append(item)
            save(items)
        self.reply(201, json.dumps(item))

    def log_message(self, fmt, *args):
        pass


if __name__ == "__main__":
    port = int(os.environ.get("PORT", "8090"))
    ThreadingHTTPServer((os.environ.get("HOST", "127.0.0.1"), port), Handler).serve_forever()
