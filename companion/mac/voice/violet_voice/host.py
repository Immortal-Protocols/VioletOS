"""Violet voice server entrypoint for Violet Agent (macOS).

Launched by VoiceAgent.swift inside build/voice-env/bin/python:

    $VOICE_ENV/bin/python companion/mac/voice/violet_voice/host.py --profile DIR [options]

Runs the local MLX audio pipeline (Silero VAD, Nemotron/Parakeet ASR, Smart-Turn,
Phonon TTS), manages voice identity, transcripts, and journal, and routes turns to:
  - Local Inkling 2 Mini on NanoServer (--local-only --nano-port PORT)
  - Local Inkling 2 Mini (fast chat) + Codex CLI (tools, phone tasks, builds, journal)

Communicates with Violet Agent over length-prefixed stdin/stdout frames (frames.py).
"""
from __future__ import annotations

import argparse
import base64
import contextlib
import itertools
import json
import os
import signal
import sqlite3
import sys
import threading
import time
import traceback
from contextlib import closing
from pathlib import Path

os.environ.setdefault("HF_HUB_OFFLINE", "1")

HERE = Path(__file__).resolve().parent
VOICE_ROOT = HERE.parent
MAC_ROOT = VOICE_ROOT.parent
sys.path.insert(0, str(VOICE_ROOT))
sys.path.insert(0, str(MAC_ROOT))

from violet_voice import frames  # noqa: E402

QUIET = {"vad", "level", "stats"}
KEEPALIVE_IDLE_S = 0.25


class Bridge:
    """Calls from the voice server to Violet Agent, answered by an 'answer' command."""

    def __init__(self):
        self._ids = itertools.count(1)
        self._waiting: dict[int, tuple[threading.Event, dict]] = {}
        self._lock = threading.Lock()

    def send(self, ev, **data):
        frames.event(ev=ev, **data)

    def call(self, name, args, timeout=20.0):
        cid = next(self._ids)
        done, box = threading.Event(), {}
        with self._lock:
            self._waiting[cid] = (done, box)
        frames.event(ev="call", id=cid, name=name, args=args)
        if not done.wait(timeout):
            with self._lock:
                self._waiting.pop(cid, None)
            return {"ok": False, "reason": "Violet Agent did not answer"}
        return box.get("result", {"ok": False})

    def answer(self, cid, result):
        with self._lock:
            waiting = self._waiting.pop(int(cid), None)
        if waiting:
            waiting[1]["result"] = result
            waiting[0].set()


class GpuKeepalive:
    """Tiny periodic MLX op so macOS Metal stays warm between turns."""

    def __init__(self, runtime, idle_s: float = KEEPALIVE_IDLE_S, poll_s: float = 0.05):
        self.runtime, self.idle_s, self.poll_s = runtime, idle_s, poll_s
        self._own_s = 0.0
        self._stop = threading.Event()

    def start(self) -> None:
        threading.Thread(target=self._run, name="gpu-keepalive", daemon=True).start()

    def stop(self) -> None:
        self._stop.set()

    @staticmethod
    def _ping() -> None:
        import mlx.core as mx

        mx.eval(mx.sum(mx.ones((64,), dtype=mx.float32)))

    def _busy_s(self, last: float) -> float:
        try:
            return sum(list(self.runtime.busy_s.values())) - self._own_s
        except RuntimeError:
            return last

    def _run(self) -> None:
        from violet_voice.runtime import BACKGROUND

        total = self._busy_s(0.0)
        last_work = last_ping = time.monotonic()
        pending = None
        while not self._stop.wait(self.poll_s):
            now = time.monotonic()
            busy = self._busy_s(total)
            if busy - total > 0.0005:
                total = busy
                last_work = now
                continue
            if pending is not None and not pending.done():
                continue
            if now - max(last_work, last_ping) < self.idle_s:
                continue
            last_ping = now
            t0 = time.monotonic()
            pending = self.runtime.call(self._ping, name="gpu-keepalive", priority=BACKGROUND).future
            with contextlib.suppress(Exception):
                pending.result(timeout=2.0)
                self._own_s += time.monotonic() - t0


def seed_identity(profile: Path, name: str | None, voice: str | None) -> None:
    path = profile / "identity.json"
    if path.exists() or not (name or voice):
        return
    data = {k: v for k, v in (("name", name), ("voice", voice)) if v}
    path.write_text(json.dumps(data, indent=1, sort_keys=True) + "\n")
    os.chmod(path, 0o600)


def recent_conversation(directory: Path) -> list[dict[str, object]]:
    """Read the redacted messages that were actually sent or heard."""
    path = directory.expanduser() / "conversations.sqlite3"
    if not path.is_file():
        return []
    try:
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=1)) as db:
            rows = db.execute(
                """
                SELECT kind, data FROM events
                WHERE session = 'conversation' AND kind IN ('user_message', 'assistant_heard')
                ORDER BY seq DESC LIMIT 200
                """
            ).fetchall()
        history = []
        for kind, data in reversed(rows):
            fields = json.loads(data)
            text = fields.get("text") if isinstance(fields, dict) else None
            if isinstance(text, str) and text.strip():
                history.append({"user": kind == "user_message", "text": text})
        return history
    except (OSError, sqlite3.Error, ValueError) as exc:
        print(f"[violet] could not restore conversation: {type(exc).__name__}", file=sys.stderr)
        return []


def journal_dir(profile: Path) -> Path:
    """Use profile/journal (migrating legacy profile/rosie-life if present)."""
    target = profile / "journal"
    legacy = profile / "rosie-life"
    if not target.exists() and legacy.exists():
        with contextlib.suppress(OSError):
            legacy.rename(target)
    return target if target.exists() or not legacy.exists() else legacy


class VoiceServer:
    """Owns the local voice pipeline, phone proxy, journal, and conversation conductor."""

    def __init__(
        self,
        profile: Path,
        *,
        voice: str | None,
        local_only: bool,
        nano_port: int,
        phone_control: bool,
        bridge: Bridge,
    ):
        from violet_voice.bus import Bus
        from violet_voice.phone import VioletPhone
        from violet_voice.transcripts import Transcripts
        from violet_voice.transport import PhoneTransport
        from violet_voice.voice_identity import IdentityStore, VoiceIdentity

        self.profile = profile
        self.local_only = local_only
        self.nano_port = nano_port
        self.phone_control = phone_control
        self.bridge = bridge
        self.bus = Bus()
        self.identity = VoiceIdentity(IdentityStore(profile))
        self.voice = self.identity.startup_voice(voice)
        self.transcripts = Transcripts(profile / "transcripts")
        self.transport = PhoneTransport()
        self.phone = VioletPhone(lambda name, args: bridge.call(name, args, timeout=25))
        self.phone.listeners.append(self._on_phone)

        self.runtime = None
        self.listener = None
        self.speaker = None
        self.conductor = None
        self.keepalive = None
        self.ready = False
        self._stopping = threading.Event()
        self._load_s: dict[str, float] = {}

    def _step(self, name: str, detail: str, fn):
        self.bus.emit("status", state="loading", detail=detail)
        t = time.monotonic()
        result = fn()
        self._load_s[name] = round(time.monotonic() - t, 2)
        print(f"[violet] {name}: {self._load_s[name]:.1f} s", flush=True)
        return result

    def _load_voice(self):
        try:
            self.speaker.load(self.voice)
        except (ValueError, RuntimeError) as exc:
            if self.voice == "zoey":
                raise
            print(f"[violet] saved voice {self.voice} could not be loaded ({type(exc).__name__}); using zoey", flush=True)
            self.voice = "zoey"
            self.speaker.load(self.voice)

    def start(self) -> None:
        self.bus.emit("status", state="loading", detail="Starting the local voice runtime")
        threading.Thread(target=self._load, name="voice-loader", daemon=True).start()

    def _load(self) -> None:
        t0 = time.monotonic()
        from violet_voice.local_inkling import InklingUnavailable, LocalInklingChat

        try:
            if not self.nano_port:
                raise InklingUnavailable("No local model server was configured")
            from violet_voice.conductor import LocalInklingConductor, VioletConductor
            from violet_voice.listener import Listener
            from violet_voice.runtime import Runtime
            from violet_voice.speaker import Speaker

            self.runtime = rt = Runtime()
            self.listener = Listener(rt, self.bus, on_event=self._on_listen)
            self._step("listener", "Loading speech detection and transcription", self.listener.load)
            self.speaker = Speaker(rt, self.bus, self.transport)
            self.speaker.on_audible = self.listener.set_assistant_audible
            self._step("speaker", f"Loading voice ({self.voice})", self._load_voice)
            self.identity.loaded(getattr(self.speaker, "voice", None) or self.voice)

            life = None
            if not self.local_only:
                from violet_voice.life_world import WorldLife, WorldStore

                try:
                    life = WorldLife(WorldStore(journal_dir(self.profile)))
                except Exception:
                    life = None
                    self.bus.emit("warning", message="Journal storage is unavailable; background journal is disabled.")

            conductor_cls = LocalInklingConductor if self.local_only else VioletConductor
            conductor = conductor_cls(
                self.phone,
                self.bus,
                self.speaker,
                self.transcripts,
                identity=self.identity,
                life=life,
            )
            conductor.bridge = self.bridge
            conductor.phone_control = self.phone_control

            def exec_tool(name, args):
                if name == "look_at_screen":
                    try:
                        png = self.phone.screenshot_png()
                        if png:
                            return {"ok": True, "png_b64": base64.b64encode(png).decode("ascii")}
                        return {"ok": False, "error": "No screenshot available"}
                    except Exception as exc:
                        return {"ok": False, "error": str(exc)}
                res, _ = conductor._conversation_tool(name, args)
                return res

            conductor.local = LocalInklingChat(
                system=conductor.local_system,
                port=self.nano_port,
                local_only=self.local_only,
                tool_executor=exec_tool if self.local_only else None,
                log=lambda line: print(line, flush=True),
            )

            self.conductor = conductor
            self._step("inkling", "Checking Inkling 2 Mini", conductor.local.start)
            self._step("conductor", "Starting conversation engine", self._start_conductor)

            self.transport.on_mic = self.listener.push
            self.transport.on_client = self._on_client
            self.listener.start()
            self.keepalive = GpuKeepalive(rt)
            self.keepalive.start()
            self.ready = True
            seconds = round(time.monotonic() - t0, 1)
            print(f"[violet] voice server ready in {seconds} s", flush=True)
            self.bus.emit("ready", seconds=seconds, load_s=dict(self._load_s))
        except InklingUnavailable:
            traceback.print_exc()
            self.bus.emit("inkling_unavailable")
        except Exception as exc:
            traceback.print_exc()
            if self.local_only:
                msg = f"Local Inkling voice startup failed: {type(exc).__name__}. See voice.log."
            else:
                msg = f"startup failed: {type(exc).__name__}; check Codex ChatGPT login and Terra Fast availability"
            self.bus.emit("error", message=msg)
            self.bus.emit("status", state="loading", detail=f"Startup failed ({type(exc).__name__}); see voice.log")

    def _start_conductor(self) -> None:
        if self._stopping.is_set():
            return
        self.conductor.start()

    def shutdown(self) -> None:
        if self._stopping.is_set():
            return
        self._stopping.set()
        for obj, method in (
            (self.listener, "stop"),
            (self.conductor, "stop"),
            (self.keepalive, "stop"),
            (self.transport, "stop"),
            (self.runtime, "stop"),
        ):
            if obj is not None and hasattr(obj, method):
                with contextlib.suppress(Exception):
                    getattr(obj, method)()
        with contextlib.suppress(Exception):
            self.phone.close()

    def _on_listen(self, ev) -> None:
        if self.conductor is not None:
            self.conductor.on_listen(ev)

    def _on_phone(self, what: str, info: dict | None = None) -> None:
        if self.conductor is not None:
            self.conductor.on_phone(what, info or {})

    def _on_client(self, msg: dict) -> None:
        if self.speaker is not None:
            self.speaker.on_client(msg)
        hook = getattr(self.conductor, "on_client", None)
        if hook is not None:
            hook(msg)


def main() -> int:
    frames.take_stdout()
    ap = argparse.ArgumentParser(description="Violet voice server for the VioletOS phone")
    ap.add_argument("--profile", type=Path, required=True, help="Profile directory: identity, journal, transcripts")
    ap.add_argument("--name", help="Assistant name for a new profile")
    ap.add_argument("--voice", help="Voice name for a new profile")
    ap.add_argument("--no-phone-control", action="store_true", help="Withhold phone_task and look_at_screen")
    ap.add_argument("--local-only", action="store_true", help="Use local Inkling 2 Mini for every turn (no Codex CLI)")
    ap.add_argument(
        "--nano-port",
        type=int,
        default=int(os.environ.get("VIOLET_NANO_PORT", "0")),
        help="Loopback port of the local Inkling 2 Mini server",
    )
    a = ap.parse_args()

    local_only = a.local_only or os.environ.get("VIOLET_LOCAL_ONLY", "0") == "1"
    nano_port = a.nano_port or int(os.environ.get("VIOLET_NANO_PORT", "0"))
    profile = a.profile.expanduser()
    profile.mkdir(parents=True, exist_ok=True, mode=0o700)
    os.environ["VIOLET_VOICE_CONFIG_DIR"] = str(profile)
    os.environ.setdefault("VIOLET_TRANSCRIPT_DIR", str(profile / "transcripts"))
    seed_identity(profile, a.name, a.voice)

    history = recent_conversation(Path(os.environ["VIOLET_TRANSCRIPT_DIR"]).resolve())
    frames.event(ev="bus", msg={"kind": "conversation_history", "lines": history})

    bridge = Bridge()
    server = VoiceServer(
        profile,
        voice=a.voice,
        local_only=local_only,
        nano_port=nano_port,
        phone_control=not a.no_phone_control,
        bridge=bridge,
    )
    server.bus.subscribe(lambda msg: msg.get("kind") in QUIET or frames.event(ev="bus", msg=msg))

    stop_event = threading.Event()

    def handle_signal(_signum, _frame):
        stop_event.set()

    signal.signal(signal.SIGTERM, handle_signal)
    signal.signal(signal.SIGINT, handle_signal)

    def commands():
        for kind, body in frames.frames():
            if kind == frames.MIC:
                server.transport.mic(body)
                continue
            try:
                c = json.loads(body)
            except ValueError:
                continue
            cmd = c.get("cmd")
            conductor = server.conductor
            if cmd == "phone":
                server.transport.set_online(bool(c.get("online")))
                server.phone.set_connected(bool(c.get("online")))
            elif cmd == "client":
                server.transport.report(c.get("msg") or {})
            elif cmd == "text" and conductor is not None:
                conductor.inject_text_turn(str(c.get("text", "")))
            elif cmd == "interrupt" and conductor is not None:
                conductor._background(conductor._interrupt_reply, "phone tap")
            elif cmd == "rename" and conductor is not None and conductor.identity is not None:
                result = conductor.identity.rename(str(c.get("name", "")))
                if result.get("ok"):
                    server.bus.emit("assistant_name", name=result["name"])
            elif cmd == "instructions" and conductor is not None:
                try:
                    server.bus.emit("instruction_settings", **conductor.instruction_settings())
                except (OSError, ValueError) as exc:
                    server.bus.emit("instruction_error", message=str(exc))
            elif cmd == "answer":
                bridge.answer(c.get("id"), c.get("result") or {})
            elif cmd == "build_progress" and conductor is not None:
                conductor.build_progress(c.get("task"), c.get("detail", ""))
            elif cmd == "slow_build" and conductor is not None:
                conductor.announce_slow_build(c.get("task"), c.get("text", ""))
            elif cmd == "build_done" and conductor is not None:
                conductor.build_done(c.get("task"), c.get("status", "failed"), c.get("result", ""))
        stop_event.set()

    threading.Thread(target=commands, name="violet-frames", daemon=True).start()
    print(f"[violet] voice server; profile {profile}; mode={'local-inkling' if local_only else 'inkling+codex'}", flush=True)
    server.start()
    while not stop_event.wait(0.5):
        pass
    server.shutdown()
    return 0


if __name__ == "__main__":
    sys.exit(main())
