"""Stdio builder server for Violet Agent's local mode (in place of `codex app-server`).

One JSON object per line. Builds run on worker threads, one at a time on the
build lane, so the commands below are read while a build is running.

  Swift -> server:
    {"cmd": "build", "id": N, "request": "...", "lang": null|"python"|"rust"}
    {"cmd": "update", "id": N, "instruction": "..."}   change build N: applied when it finishes, or to the app it made
                                                       (then "install" and "done" come again for N)
    {"cmd": "cancel", "id": N}
    {"cmd": "installed", "id": N, "ok": true|false, "text": "..."}   the phone's answer to "install"
  server -> Swift:
    {"ev": "ready", "port": P, "model": "flint"}
    {"ev": "progress", "id": N, "phase": "brief|design|code|check|repair|install", "attempt": K, "detail": "sentence"}
    {"ev": "install", "id": N, "name": "...", "title": "...", "path": "..."}   then the server waits for "installed"
    {"ev": "done", "id": N, "ok": bool, "summary": "one spoken sentence", "seconds": S, "lang": "...", "name": "...", "title": "..."}
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from violet_builder.harness import BuildResult, build_app_local  # noqa: E402

INSTALL_SECONDS = 180


class Job:
    def __init__(self, job_id, request: str, lang):
        self.id, self.request, self.lang = job_id, request, lang
        self.cancel = threading.Event()
        self.installed = threading.Event()
        self.install_ok, self.install_text = False, ""
        self.updates: list[str] = []
        self.running = True
        self.app: BuildResult | None = None     # the last app this job built


class Server:
    """The protocol, apart from stdin and stdout: `emit(**event)` writes one event,
    `build` is build_app_local (tests pass a fake)."""

    def __init__(self, emit, *, workspace: Path, port: int, model: str = "flint",
                 host_python: str = "/opt/homebrew/bin/python3.12", build=build_app_local,
                 install_seconds: float = INSTALL_SECONDS):
        self.emit, self.build = emit, build
        self.workspace, self.port, self.model, self.host_python = Path(workspace).resolve(), port, model, host_python
        self.install_seconds = install_seconds
        self.jobs: dict = {}
        self.lock = threading.Lock()        # jobs and their fields
        self.lane = threading.Lock()        # one build at a time
        self.threads: list[threading.Thread] = []

    def handle(self, msg: dict) -> None:
        cmd, job_id = msg.get("cmd"), msg.get("id", 0)
        with self.lock:
            job = self.jobs.get(job_id)
            if cmd == "build":
                job = self.jobs[job_id] = Job(job_id, str(msg.get("request") or "").strip(), msg.get("lang"))
                self._start(job, None)
            elif cmd == "update":
                instruction = str(msg.get("instruction") or "").strip()
                if job is None or not instruction:
                    self.emit(ev="done", id=job_id, ok=False, seconds=0.0, lang="", name="", title="",
                              summary="I couldn't find that build to change.")
                elif job.running:
                    job.updates.append(instruction)
                else:
                    job.running = True
                    job.cancel, job.installed = threading.Event(), threading.Event()
                    self._start(job, instruction)
            elif cmd == "cancel" and job is not None:
                job.cancel.set()
            elif cmd == "installed" and job is not None:
                job.install_ok, job.install_text = bool(msg.get("ok")), str(msg.get("text") or "")
                job.installed.set()

    def _start(self, job: Job, instruction: str | None) -> None:
        t = threading.Thread(target=self._work, args=(job, instruction), daemon=True)
        self.threads.append(t)
        t.start()

    def _build(self, job: Job, request: str, previous: BuildResult | None) -> BuildResult:
        """One build, or one change to the app `previous` built."""
        if previous is not None:
            source = self.workspace / ("python" if previous.lang == "python" else "apps") / previous.name
            source = source / ("main.py" if previous.lang == "python" else "src/main.rs")
            extra = dict(forced_name=previous.name, forced_title=previous.title, seed_code=source.read_text(),
                         lang=previous.lang)
        else:
            extra = dict(lang=job.lang)
        return self.build(request, self.workspace, port=self.port, model=self.model, host_python=self.host_python,
                          cancel=job.cancel, on_event=lambda e: self.emit(ev="progress", id=job.id, **e),
                          additions=None if previous is not None else lambda: self._take_updates(job), **extra)

    def _take_updates(self, job: Job) -> list[str]:
        """What was asked for since the build began, for the build to include as it writes the app."""
        with self.lock:
            taken, job.updates[:] = list(job.updates), []
        return taken

    def _work(self, job: Job, instruction: str | None) -> None:
        start = time.monotonic()
        res, sent, note = None, None, ""
        while True:
            try:
                res, note = self._round(job, instruction, res, note)
                ok, summary = res.ok, res.summary + note
                if res.ok and res.path and res is not sent:
                    sent = res
                    ok, summary = self._install(job, res, summary)
            except Exception as exc:  # a bug here must still end the task for Rose
                res = BuildResult(ok=False, name="", title="the app", lang=job.lang or "", error=repr(exc),
                                  summary="I couldn't finish the app: the builder itself failed.")
                ok, summary = False, res.summary
            with self.lock:
                if ok and job.updates:
                    continue        # asked for while the phone was installing: change the app and send it again
                job.running = False
                if job.updates:
                    job.updates.clear()
                    summary += " The change you asked for was not made."
                self.emit(ev="done", id=job.id, ok=ok, summary=summary, seconds=round(time.monotonic() - start, 1),
                          lang=res.lang, name=res.name, title=res.title)
                return

    def _round(self, job: Job, instruction: str | None, res: BuildResult | None, note: str) -> tuple[BuildResult, str]:
        """On the lane: the build (or the change to the app this job made before), then every
        update that has arrived. `res` is the app of an earlier round of this task."""
        held = False
        while not held and not job.cancel.is_set():
            held = self.lane.acquire(timeout=0.2)
        try:
            if job.cancel.is_set():
                return BuildResult(ok=False, name="", title="the app", lang=job.lang or "", cancelled=True,
                                   summary="I stopped that build."), note
            if res is None and instruction is None:
                res = self._build(job, job.request, None)
            elif res is None and job.app is None:     # a change to a build that made no app: build it with the change
                job.request += "\nAlso: " + instruction
                res = self._build(job, job.request, None)
            elif res is None:
                res = self._build(job, instruction, job.app)
            while res.ok:
                job.app = res
                with self.lock:
                    if not job.updates:
                        break
                    # Everything asked for meanwhile is one change, not a pass each.
                    instruction = " Also: ".join(job.updates)
                    job.updates.clear()
                changed = self._build(job, instruction, res)
                if changed.ok or changed.cancelled:
                    res, note = changed, ""
                else:       # the build put the app back as it was
                    note = " I couldn't make the change you asked for after that."
            return res, note
        finally:
            if held:
                self.lane.release()

    def _install(self, job: Job, res: BuildResult, summary: str) -> tuple[bool, str]:
        """Ask for the install and wait for the phone's answer: (ok, the summary to say)."""
        job.installed.clear()
        self.emit(ev="progress", id=job.id, phase="install", attempt=0, detail=f"Sending {res.title} to the phone.")
        self.emit(ev="install", id=job.id, name=res.name, title=res.title, path=res.path)
        end = time.monotonic() + self.install_seconds
        while not job.installed.wait(0.1) and not job.cancel.is_set() and time.monotonic() < end:
            pass
        if not job.installed.is_set() and job.cancel.is_set():
            return False, f"I stopped waiting for the phone; {res.title} may still have been installed."
        if not job.installed.is_set():
            return False, f"I built {res.title}, but the phone did not confirm the install."
        if not job.install_ok:
            return False, f"I built {res.title}, but the phone did not install it" + (f": {job.install_text[:160]}" if job.install_text else ".")
        return True, summary


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--workspace", type=Path, required=True)
    ap.add_argument("--port", type=int, default=int(os.environ.get("VIOLET_NANO_PORT", "8080")), help="the build lane")
    ap.add_argument("--model", default=os.environ.get("VIOLET_NANO_MODEL", "flint"))
    ap.add_argument("--host-python", default=os.environ.get("VIOLET_HOST_PYTHON", "/opt/homebrew/bin/python3.12"))
    args = ap.parse_args()

    out_lock = threading.Lock()

    def emit(**data) -> None:
        line = json.dumps(data, separators=(",", ":"))
        with out_lock:
            sys.stdout.write(line + "\n")
            sys.stdout.flush()

    server = Server(emit, workspace=args.workspace, port=args.port, model=args.model, host_python=args.host_python)
    emit(ev="ready", port=args.port, model=args.model)
    for raw in sys.stdin:
        try:
            msg = json.loads(raw)
        except ValueError:
            continue
        if isinstance(msg, dict):
            server.handle(msg)
    for job in list(server.jobs.values()):      # Violet Agent went away: stop what is running
        job.cancel.set()
    return 0


if __name__ == "__main__":
    sys.exit(main())
