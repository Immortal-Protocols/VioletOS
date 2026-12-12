#!/usr/bin/python3 -I
"""A stand-in for `codex app-server` (JSON-RPC over stdio) for ChatGPT sign-in tests.

It speaks the parts of Codex 0.167's app-server protocol Violet Agent uses: initialize, account/read,
account/login/start (type chatgpt), account/login/cancel, account/login/completed, model/list and
thread/start. Nothing leaves this Mac and no real account is touched: "signed in" is an `auth.json`
of its own making ({"fake": true}) in $CODEX_HOME, where Codex keeps its sign-in. It refuses to run in
a Codex home that holds anything else there, so it can never overwrite a real session.

The sign-in page is a local HTTP server on 127.0.0.1. GET /fake-auth/<loginId> stands for finishing
sign-in in the browser; GET /fake-deny/<loginId> for refusing it. Files in $CODEX_HOME steer it:
  fake-port-busy  account/login/start fails as Codex does when its callback port is taken
Every request's method (no parameters) is added to $CODEX_HOME/fake-calls.log, and any other
first argument than app-server (`login`, the old Terminal flow) is logged as `argv:<arg>` and refused.
"""
import http.server
import json
import os
import sys
import threading
import uuid

HOME = os.environ.get("CODEX_HOME", "")
lock = threading.Lock()
logins = {}


def path(name):
    return os.path.join(HOME, name)


def note(entry):
    with open(path("fake-calls.log"), "a") as f:
        f.write(entry + "\n")


def send(obj):
    with lock:
        sys.stdout.write(json.dumps(obj) + "\n")
        sys.stdout.flush()


def signed_in():
    return os.path.exists(path("auth.json"))


def real_session():
    try:
        with open(path("auth.json")) as f:
            return json.load(f) != {"fake": True}
    except FileNotFoundError:
        return False
    except ValueError:
        return True


def complete(login_id, success, error=None):
    entry = logins.pop(login_id, None)
    if entry is None:
        return False
    if success:
        with open(path("auth.json"), "w") as f:
            json.dump({"fake": True}, f)
    send({"method": "account/login/completed",
          "params": {"loginId": login_id, "success": success, "error": error}})
    threading.Thread(target=entry.shutdown, daemon=True).start()
    return True


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        try:
            self.page()
        except Exception:
            import traceback
            with open(path("fake-errors.log"), "a") as f:
                traceback.print_exc(file=f)
            raise

    def page(self):
        parts = self.path.split("?")[0].strip("/").split("/")
        ok = len(parts) == 2 and parts[0] in ("fake-auth", "fake-deny") and \
            complete(parts[1], parts[0] == "fake-auth", None if parts[0] == "fake-auth" else "access_denied")
        self.send_response(200 if ok else 404)
        self.end_headers()
        self.wfile.write(b"done" if ok else b"no such sign-in")

    def log_message(self, *args):
        pass


def answer(req):
    method, params = req.get("method"), req.get("params") or {}
    if method == "initialize":
        return {"userAgent": "fake-codex/0.167.1"}
    if method == "account/read":
        account = {"type": "chatgpt", "email": "preview@example.invalid", "planType": "plus"} if signed_in() else None
        return {"account": account, "requiresOpenaiAuth": True}
    if method == "account/login/start":
        if params.get("type") != "chatgpt":
            raise ValueError("unsupported login type")
        if os.path.exists(path("fake-port-busy")):
            raise ValueError("Port 127.0.0.1:1455 is already in use")
        login_id = str(uuid.uuid4())
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        logins[login_id] = server
        port = server.server_address[1]
        return {"type": "chatgpt", "loginId": login_id,
                "authUrl": f"http://127.0.0.1:{port}/fake-auth/{login_id}?state=fake-state&code_challenge=fake"}
    if method == "account/login/cancel":
        found = complete(params.get("loginId"), False, "Login was cancelled")
        return {"status": "canceled" if found else "notFound"}
    if method == "model/list":
        return {"data": [{"id": "gpt-fake", "displayName": "Fake GPT", "description": "Test model",
                          "isDefault": True, "supportedReasoningEfforts": [{"reasoningEffort": "low"}]}]}
    if method == "thread/start":
        return {"thread": {"id": "fake-thread"}}
    raise ValueError(f"unsupported method {method}")


def main():
    if not HOME:
        sys.exit("CODEX_HOME is not set")
    if real_session():
        sys.exit("refusing: CODEX_HOME holds a real Codex sign-in")
    if sys.argv[1:2] != ["app-server"]:
        note("argv:" + (sys.argv[1] if len(sys.argv) > 1 else ""))
        sys.exit(2)
    for line in sys.stdin:
        try:
            req = json.loads(line)
        except ValueError:
            continue
        if "id" not in req:
            continue
        note(req.get("method", ""))
        try:
            send({"id": req["id"], "result": answer(req)})
        except ValueError as e:
            send({"id": req["id"], "error": {"code": -32600, "message": str(e)}})


if __name__ == "__main__":
    main()
