"""Model servers ("lanes") for the benchmarks, started the way the Mac app starts them.

The companion runs two Inkling servers, each its own process and port: a voice
lane and a build lane, so talking never waits on a build. A benchmark takes a
port per lane. If a server already answers there it is used as it is (its flags
are unknown, and the results say so); otherwise one is started through
companion/mac/violet_rose/inkling_launch.py, the single source of launch flags,
and stopped at the end. --no-launch never starts one.
"""
from __future__ import annotations

import http.client
import json
import os
import signal
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
LAUNCH = REPO / "companion/mac/violet_rose/inkling_launch.py"
_open = urllib.request.build_opener(urllib.request.ProxyHandler({})).open
WARM_UP = {"messages": [{"role": "user", "content": "Say hi."}], "max_tokens": 8}


def health(port: int, timeout: float = 2.0) -> dict | None:
    """The server's /health answer, or None when nothing answers on the port."""
    try:
        with _open(f"http://127.0.0.1:{port}/health", timeout=timeout) as r:
            return json.load(r)
    except (OSError, ValueError):
        return None


def chat(port: int, payload: dict, timeout: float = 300.0) -> tuple[int, dict]:
    """POST /v1/chat/completions; (HTTP status, body). 429 means the lane is busy with another request;
    status 0 means no answer at all (refused, reset, timed out, or not JSON), with the reason in body["error"]."""
    request = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions",
                                     data=json.dumps({"model": "flint", **payload}).encode(),
                                     headers={"Content-Type": "application/json", "Authorization": "Bearer local"})
    try:
        with _open(request, timeout=timeout) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as error:
        return error.code, {"error": error.read().decode(errors="replace")[:300]}
    except (OSError, ValueError, http.client.HTTPException) as error:
        return 0, {"error": f"{type(error).__name__}: {error}"[:300]}


def chat_when_free(port: int, payload: dict, timeout: float = 300.0, patience: float = 600.0) -> tuple[int, dict]:
    """chat(), waiting with backoff while the lane answers 429 (for use where busy is not what is measured)."""
    wait, end = 0.5, time.monotonic() + patience
    while True:
        status, body = chat(port, payload, timeout)
        if status != 429 or time.monotonic() > end:
            return status, body
        time.sleep(wait)
        wait = min(wait * 1.6, 8.0)


def command(port: int, environment: Path | None = None) -> list[str]:
    """The argv inkling_launch.py would run for this port (the server stops if this process dies)."""
    asked = [sys.executable, str(LAUNCH), "--port", str(port), "--print", "--exit-with-parent"]
    if environment:
        asked += ["--environment", str(environment)]
    r = subprocess.run(asked, capture_output=True, text=True, timeout=30)
    if r.returncode:
        raise SystemExit(f"Cannot start a lane on port {port}: {r.stderr.strip() or r.stdout.strip()}")
    return json.loads(r.stdout)


class Lane:
    """A server on a port for the length of a `with`: the one already there, or one started and stopped here."""

    def __init__(self, port: int, *, launch: bool = True, environment: Path | None = None, wait: float = 600.0):
        self.port, self.launch, self.environment, self.wait = port, launch, environment, wait
        self.proc = None
        self.command: list[str] | None = None
        self.log = None

    def __enter__(self):
        if health(self.port) is not None:
            return self
        if not self.launch:
            raise SystemExit(f"No server answers on 127.0.0.1:{self.port} (and --no-launch was given)")
        if not LAUNCH.is_file():
            raise SystemExit(f"No server answers on 127.0.0.1:{self.port} and {LAUNCH} is missing")
        self.command = command(self.port, self.environment)
        self.log = tempfile.NamedTemporaryFile(prefix=f"violet-lane-{self.port}-", suffix=".log", delete=False)
        env = dict(os.environ, HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1", PYTHONUNBUFFERED="1")
        self.proc = subprocess.Popen(self.command, env=env, stdout=self.log, stderr=subprocess.STDOUT, start_new_session=True)
        print(f"Starting a lane on port {self.port} (log {self.log.name})", file=sys.stderr, flush=True)
        try:
            end = time.monotonic() + self.wait
            while health(self.port) is None:
                if self.proc.poll() is not None or time.monotonic() > end:
                    raise SystemExit(f"The lane on port {self.port} did not come up:\n{self._tail()}")
                time.sleep(0.25)
            # /health answers before the model is loaded: load it now, so no suite measures the load.
            status, body = chat_when_free(self.port, WARM_UP, timeout=self.wait, patience=self.wait)
            if status != 200:
                raise SystemExit(f"The lane on port {self.port} did not answer its first request "
                                 f"(HTTP {status} {body.get('error', '')}):\n{self._tail()}")
        except BaseException:       # Ctrl-C too: `with` does not call __exit__ when __enter__ raises
            self.__exit__()
            raise
        return self

    def _tail(self) -> str:
        return Path(self.log.name).read_text(errors="replace")[-800:]

    def __exit__(self, *exc):
        if self.proc is not None and self.proc.poll() is None:
            os.killpg(self.proc.pid, signal.SIGTERM)
            try:
                self.proc.wait(timeout=20)
            except subprocess.TimeoutExpired:
                os.killpg(self.proc.pid, signal.SIGKILL)
        self.proc = None

    def meta(self) -> dict:
        """For the results: whether this run started the server, and with which flags."""
        if self.command:
            flags = self.command[self.command.index("--engine"):]
            return {"port": self.port, "started_here": True, "flags": " ".join(Path(f).name if "/" in f else f for f in flags)}
        return {"port": self.port, "started_here": False, "flags": "unknown (the server was already running)"}


def add_arguments(ap) -> None:
    ap.add_argument("--no-launch", action="store_true", help="the servers are already running; never start one")
    ap.add_argument("--environment", type=Path, default=None,
                    help="the companion's model environment for a started server (default: inkling_launch.py's)")
