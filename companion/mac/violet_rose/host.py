"""Violet Agent's agent: Rose (companion/mac/roseos), run for the VioletOS phone.

Violet Agent for macOS starts this with Rose's Python environment:

    $ROSE_ENV/bin/python companion/mac/violet_rose/host.py --profile DIR [--port N]

It runs Rose's own server (rose.app.Server: listener, speaker, the Codex
conductor with her tasks, identity, transcripts and life) with three Violet
parts swapped in: the phone transport (the phone's microphone and player
over Violet Agent's link), VioletConductor (Violet's app tools) and no Android
phone. Rose's dashboard and HTTP API (/api/life ...) are served on
127.0.0.1:PORT. Rose keeps her state in the profile directory: her name and
voice (identity.json), her life and journal (rosie-life/), transcripts.

Frames on stdin/stdout (frames.py). Commands, Swift to Rose:
  {"cmd":"phone","online":bool}        the phone's link came or went
  {"cmd":"client","msg":{...}}         a playback report from the phone's player
  {"cmd":"text","text":"..."}          a typed turn (tests, the Mac window)
  {"cmd":"interrupt"}                  the owner tapped the phone to stop Rose speaking
  {"cmd":"rename","name":"..."}        the owner renamed the agent in the Mac window
  {"cmd":"answer","id":N,"result":{}}  Violet Agent's answer to a call
  {"cmd":"build_progress","task":N,"detail":"..."}
  {"cmd":"slow_build","task":N,"text":"..."}
  {"cmd":"build_done","task":N,"status":"done|failed|cancelled","result":"..."}
Events, Rose to Swift: {"ev":"bus","msg":{...}} for every event on Rose's bus
(status, partial, user_turn, rose_turn, task, assistant_name, voice, ready,
error...), {"ev":"control","msg":{...}} for the phone's player,
{"ev":"call","id":N,"name":"open_app|list_apps|remove_app","args":{}},
{"ev":"build"|"build_update"|"build_cancel", ...}, {"ev":"dashboard","url":...}.
"""
from __future__ import annotations

import argparse
import asyncio
import itertools
import json
import os
import socket
import sqlite3
import sys
import threading
from contextlib import closing
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROSE = HERE.parent / "roseos" / "prototypes" / "voice-phone-demo"
sys.path.insert(0, str(ROSE))
sys.path.insert(0, str(HERE.parent))

from violet_rose import frames  # noqa: E402



QUIET = {"vad", "level", "stats"}


class Bridge:
    """Calls from Rose to Violet Agent, answered by an "answer" command."""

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


def seed_identity(profile: Path, name: str | None, voice: str | None) -> None:
    """Rose's identity.json starts from what Violet Agent already called the agent."""
    path = profile / "identity.json"
    if path.exists() or not (name or voice):
        return
    data = {k: v for k, v in (("name", name), ("voice", voice)) if v}
    path.write_text(json.dumps(data, indent=1, sort_keys=True) + "\n")
    os.chmod(path, 0o600)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def recent_conversation(directory: Path) -> list[dict[str, object]]:
    """Read the redacted messages that were actually sent or heard."""
    path = directory.expanduser() / "conversations.sqlite3"
    if not path.is_file():
        return []
    try:
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=1)) as db:
            rows = db.execute("""
                SELECT kind, data FROM events
                WHERE session = 'conversation' AND kind IN ('user_message', 'assistant_heard')
                ORDER BY seq DESC LIMIT 200
            """).fetchall()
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


def main() -> int:
    frames.take_stdout()
    ap = argparse.ArgumentParser(description="Rose for the VioletOS phone")
    ap.add_argument("--profile", type=Path, required=True, help="Rose's state: identity, life, transcripts")
    ap.add_argument("--port", type=int, default=0, help="Rose's dashboard on 127.0.0.1 (0: any free port)")
    ap.add_argument("--name", help="the agent's name, for a new profile")
    ap.add_argument("--voice", help="the agent's voice, for a new profile")
    ap.add_argument("--no-phone-control", action="store_true", help="withhold phone_task and look_at_screen")
    ap.add_argument("--no-local-chat", action="store_true",
                    help="every turn to Codex (else a local model answers the turns that are only conversation)")
    ap.add_argument("--local-only", action="store_true",
                    help="Use the local model (Inkling 2 Mini when --nano-port is set, else local MLX) for every turn")
    ap.add_argument("--nano-port", type=int, default=int(os.environ.get("VIOLET_NANO_PORT", "0")),
                    help="loopback port of the local nanoattention Inkling 2 Mini server")
    a = ap.parse_args()
    local_only = a.local_only or os.environ.get("VIOLET_LOCAL_ONLY", "0") == "1"
    nano_port = a.nano_port or (int(os.environ.get("VIOLET_NANO_PORT", "0")))
    profile = a.profile.expanduser()
    profile.mkdir(parents=True, exist_ok=True, mode=0o700)
    os.environ["ROSE_CONFIG_DIR"] = str(profile)
    os.environ.setdefault("ROSE_TRANSCRIPT_DIR", str(profile / "transcripts"))
    seed_identity(profile, a.name, a.voice)
    history = recent_conversation(Path(os.environ["ROSE_TRANSCRIPT_DIR"]).resolve())
    frames.event(ev="bus", msg={"kind": "conversation_history", "lines": history})

    import traceback
    import rose.bus
    import rose.codex_conductor
    from rose import app as rose_app
    # Rose's speaker sends at most MAX_AHEAD_S of speech past what the player has
    # reported playing. The phone's reports come back a round trip late, two
    # seconds and more through a Chariot (each request costs about a second), so
    # 1.5 s ahead ran the phone dry between bursts: choppy speech. A stop still
    # clears all of it at once; only that much synthesis is wasted.
    from rose import speaker as rose_speaker
    rose_speaker.MAX_AHEAD_S = max(rose_speaker.MAX_AHEAD_S, float(os.environ.get("VIOLET_ROSE_AHEAD_S", "4")))
    # (before BroSpeaker, which takes its own copy of MAX_AHEAD_S when imported)
    if os.environ.get("VIOLET_BRO_SPEECH"):
        from rose import speaker as speaker_module
        from violet_rose.bro_voice import BroSpeaker

        speaker_module.Speaker = BroSpeaker

    # Rose's conductor reports a failure in its event loop as a bare "Codex event handling failed": put each
    # distinct cause in rose.log (the emit runs inside the except block, so the exception is at hand).
    emit, causes = rose.bus.Bus.emit, set()

    def emit_with_cause(self, kind, **data):
        if kind == "error" and sys.exc_info()[0] is not None:
            if a.local_only and str(data.get("message", "")).startswith("startup failed:"):
                data["message"] = "Local model startup failed. See rose.log."
            cause = traceback.format_exc()
            if cause not in causes:
                causes.add(cause)
                print(f"[violet] {data.get('message')}:\n{cause}", file=sys.stderr, flush=True)
        return emit(self, kind, **data)
    rose.bus.Bus.emit = emit_with_cause
    from violet_rose.conductor import LocalHarnessConductor, LocalVioletConductor, VioletConductor
    from violet_rose.phone import VioletPhone
    from violet_rose.transport import PhoneTransport

    bridge = Bridge()
    transport = PhoneTransport()
    phone = VioletPhone(lambda name, args: bridge.call(name, args, timeout=25))

    base = VioletConductor
    if a.local_only:
        binary = os.environ.get("VIOLET_CODEX_BIN")
        base = LocalHarnessConductor if binary and os.access(binary, os.X_OK) else LocalVioletConductor
    class Conductor(base):
        provider_ready = staticmethod(lambda **values: frames.event(ev="local_provider", **values))
        previous_conversation = history if base is LocalHarnessConductor else ()
    Conductor.bridge = bridge
    Conductor.phone_control = base is not LocalVioletConductor and not a.no_phone_control
    # Rose's server constructs rose.codex_conductor.CodexConductor when it loads: ours, with Violet's tools.
    rose.codex_conductor.CodexConductor = Conductor

    class VioletServer(rose_app.Server):
        def __init__(self, args):
            super().__init__(args)
            # The VioletOS phone, in place of Rose's fake one (phone.py).
            self.phone = phone
            phone.listeners.append(self._on_phone)

        def _start_conductor(self):
            if local_only or (not a.no_local_chat and os.environ.get("VIOLET_ROSE_LOCAL_CHAT", "1") != "0"):
                conductor = self.conductor
                if nano_port and os.environ.get("VIOLET_USE_QWEN", "0") != "1":
                    from violet_rose.local_inkling import LocalInklingChat
                    import base64

                    def exec_tool(name, args):
                        if name == "look_at_screen":
                            try:
                                shot = phone.look()
                                png = shot.get("png") if isinstance(shot, dict) else None
                                if png:
                                    return {"ok": True, "png_b64": base64.b64encode(png).decode("ascii")}
                                return {"ok": False, "error": "No screenshot available"}
                            except Exception as exc:
                                return {"ok": False, "error": str(exc)}
                        res, _ = conductor._conversation_tool(name, args)
                        return res

                    conductor.local = LocalInklingChat(
                        system=conductor.local_system,
                        port=nano_port,
                        local_only=local_only,
                        tool_executor=exec_tool if local_only else None,
                        log=lambda line: print(line, flush=True),
                    )
                else:
                    from violet_rose.local_chat import LocalChat
                    conductor.local = LocalChat(self.runtime, system=conductor.local_system,
                                                log=lambda line: print(line, flush=True),
                                                codex_fallback=not local_only)
            super()._start_conductor()
            if self.conductor.local is not None and (nano_port or not local_only):
                self.conductor.local.start()

        def _make_transport(self):
            transport.on_mic = self.mic.mic
            transport.on_client = self._on_client
            return transport

    port = a.port or free_port()
    args = rose_app.parse_args(["--brain", "codex", "--phone", "fake", "--no-remote", "--port", str(port)])
    server = VioletServer(args)
    # Every bus event but the per-frame ones (voice activity, levels, stats) goes to Violet Agent.
    server.bus.subscribe(lambda msg: msg.get("kind") in QUIET or frames.event(ev="bus", msg=msg))

    def commands():
        for kind, body in frames.frames():
            if kind == frames.MIC:
                transport.mic(body)
                continue
            try:
                c = json.loads(body)
            except ValueError:
                continue
            cmd = c.get("cmd")
            conductor = server.conductor
            if cmd == "phone":
                transport.set_online(bool(c.get("online")))
                phone.set_connected(bool(c.get("online")))
            elif cmd == "client":
                transport.report(c.get("msg") or {})
            elif cmd == "text" and conductor is not None:
                conductor.inject_text_turn(str(c.get("text", "")))
            elif cmd == "interrupt" and conductor is not None:
                # The owner tapped the phone while Rose spoke: her own interrupt, as for a voice hold.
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
        # Violet Agent closed the link: stop Rose.
        os.kill(os.getpid(), 15)

    threading.Thread(target=commands, name="violet-frames", daemon=True).start()
    servers = rose_app.build_servers(server, args, None)
    frames.event(ev="dashboard", url=f"http://127.0.0.1:{port}")
    print(f"[violet] Rose for the VioletOS phone; profile {profile}; dashboard http://127.0.0.1:{port}", flush=True)
    try:
        asyncio.run(rose_app.serve_all(servers, shutdown=server.shutdown))
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
