"""Stdio JSON-RPC builder server for Violet Agent (replaces `codex app-server` in local-only mode).

Protocol (one JSON object per line on stdin/stdout):
  Swift -> Server:
    {"cmd": "build", "id": N, "request": "...", "lang": null|"python"|"rust"}
    {"cmd": "cancel", "id": N}
  Server -> Swift:
    {"ev": "ready", "port": 8080, "model": "flint"}
    {"ev": "progress", "id": N, "detail": "..."}
    {"ev": "source_inputs", "id": N, "name": "...", "lang": "rust", "files": {"relative/path": "base64"}}
    {"ev": "install", "id": N, "name": "...", "title": "...", "path": "..."}
    {"ev": "done", "id": N, "ok": true|false, "summary": "...", "seconds": 4.2, "lang": "python"}
"""
from __future__ import annotations

import argparse
import base64
import json
import os
import re
import shutil
import sys
import threading
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from violet_builder.harness import build_app_local  # noqa: E402

_emit_lock = threading.Lock()


def emit(**data) -> None:
    line = json.dumps(data, separators=(",", ":"))
    with _emit_lock:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


def failure_text(res) -> str:
    """The card's words: what went wrong in one line, then the errors themselves for its Details."""
    error = res.error.strip() or "The builder gave no reason."
    summary = res.summary or error.splitlines()[0]
    return summary if summary == error else f"{summary}\n\n{error}"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--workspace", type=Path, required=True)
    ap.add_argument("--port", type=int, default=int(os.environ.get("VIOLET_NANO_PORT", "8080")))
    ap.add_argument("--model", default=os.environ.get("VIOLET_NANO_MODEL", "flint"))
    default_python = os.environ.get("VIOLET_HOST_PYTHON") or next(
        (p for p in ("/opt/homebrew/bin/python3.12", shutil.which("python3.12"), "/opt/homebrew/bin/python3", "/usr/local/bin/python3", sys.executable) if p and Path(p).exists()),
        sys.executable,
    )
    ap.add_argument("--host-python", default=default_python)
    args = ap.parse_args()

    # The companion can cancel a compiler and its child processes along with
    # this worker before handing the host build slot to the next phone.
    if os.getpgrp() != os.getpid():
        os.setpgid(0, 0)
    emit(ev="ready", port=args.port, model=args.model)

    for raw in sys.stdin:
        raw = raw.strip()
        if not raw:
            continue
        try:
            msg = json.loads(raw)
        except ValueError:
            continue
        cmd = msg.get("cmd")
        req_id = msg.get("id", 0)
        if cmd == "build":
            request = str(msg.get("request") or "").strip()
            lang = msg.get("lang")
            name = msg.get("name")
            if name is not None and (not isinstance(name, str) or not re.fullmatch(r"[a-z0-9_-]{1,12}", name)):
                emit(ev="done", id=req_id, ok=False, summary="Invalid app package name.")
                continue
            if lang not in (None, "python", "rust"):
                emit(ev="done", id=req_id, ok=False,
                     summary="Unsupported app language; choose rust or python.")
                continue
            try:
                res = build_app_local(
                    request,
                    args.workspace.resolve(),
                    port=args.port,
                    model=args.model,
                    lang=lang,
                    forced_name=name,
                    forced_title=msg.get("title"),
                    host_python=args.host_python,
                    on_progress=lambda detail: emit(ev="progress", id=req_id, detail=detail),
                    on_source_inputs=lambda name, language, files: emit(
                        ev="source_inputs", id=req_id, name=name, lang=language,
                        files={path: base64.b64encode(data).decode("ascii") for path, data in files.items()}),
                )
            except Exception as exc:
                # Nobody reads this process's stderr: say it on the card, and stay up for the next request.
                emit(ev="done", id=req_id, ok=False, summary=f"The local builder failed: {type(exc).__name__}: {exc}"[:400])
                continue
            if res.ok and res.path:
                emit(ev="install", id=req_id, name=res.name, title=res.title, path=res.path)
                emit(ev="done", id=req_id, ok=True, lang=res.lang, seconds=res.total_s,
                     summary=f"Built {res.title} ({res.lang}) in {res.total_s:.1f}s.")
            else:
                emit(ev="done", id=req_id, ok=False, lang=res.lang, seconds=res.total_s,
                     summary=failure_text(res))
    return 0


if __name__ == "__main__":
    sys.exit(main())
