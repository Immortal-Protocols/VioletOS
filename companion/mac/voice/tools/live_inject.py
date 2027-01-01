#!/usr/bin/env python3
"""Drive a phone app's live session (violet_voice/app_session.py) without a phone, and measure it.

Two ways, both local only (they need the speech models, and a signed-in model for codex or claude):

  wav   Spawns the voice server (host.py) with a profile of its own, opens an app session on it, and feeds WAV
        files to it as the phone's microphone, in real time, with silence between them. It plays the speech the
        server sends as the phone would (reporting what was played), answers tool calls, and prints for every
        turn: end of speech -> commit, first coach text, first coach audio sent. The voice server's own record
        (PROFILE/app-sessions/latency.jsonl) is printed too. Run it with the voice server's Python:

          build/voice-env/bin/python companion/mac/voice/tools/live_inject.py wav --backend scripted \\
              speech1.wav speech2.wav

        WAVs may be any rate and 8/16-bit mono or stereo; they are converted to 16 kHz mono.

  text  Runs the session in this process, without speech models: typed lines stand for what the user said,
        and the coach's replies are "played" at a speaking pace. For scripted conversations against a real
        model (the conversation suite):

          python3 companion/mac/voice/tools/live_inject.py text --backend codex --session coach.json \\
              --script lines.json

        lines.json is a list: a string is something the user says; {"nudge": "...", "key", "urgent"},
        {"context": "..."} and {"wait_s": N} act as the app would.

--session names the app's session as JSON (docs/app-sessions.md: system, kickoff, tools, ...); a small coach
is the default. --answers names {"tool": {"output": "...", "reply": true}}; any other call gets "Done."
--backend scripted needs no model (VIOLET_APP_SESSION_SCRIPT may give its steps).
"""
from __future__ import annotations

import argparse
import json
import os
import queue
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
VOICE = HERE.parent
sys.path.insert(0, str(VOICE))

JSON, SPEECH, MIC = 1, 2, 3
MIC_RATE, CHUNK = 16000, 320  # 20 ms of microphone audio per frame, as the phone sends it
SPEAK_RATE = 24000
VOICED = 900  # |s16| above this is speech, for finding where a WAV's speech ends

DEFAULT_SESSION = {
    "system": "You are a friendly strength coach on a live call. Keep replies to one or two short sentences.",
    "kickoff": "Greet the user and ask if they are ready for the first set of squats.",
    "tools": [{"name": "log_set", "description": "Log the set the user just finished.",
               "parameters": {"type": "object", "properties": {"reps": {"type": "integer"}}, "required": ["reps"]}}],
    "persona": "live_coach",
}


def load_json(path, default):
    return json.loads(Path(path).read_text()) if path else default


def answer_for(answers: dict, name: str) -> tuple[str, bool]:
    a = answers.get(name)
    if isinstance(a, dict):
        return str(a.get("output", "Done.")), a.get("reply", True) is not False
    return (str(a), True) if a is not None else ("Done.", True)


# ----------------------------------------------------------------- WAV input
def read_wav(path: str) -> bytes:
    """16 kHz mono s16le."""
    with wave.open(path, "rb") as w:
        rate, channels, width = w.getframerate(), w.getnchannels(), w.getsampwidth()
        raw = w.readframes(w.getnframes())
    if width == 1:
        samples = [(b - 128) << 8 for b in raw]
    elif width == 2:
        samples = list(struct.unpack(f"<{len(raw) // 2}h", raw))
    else:
        raise SystemExit(f"{path}: only 8- and 16-bit WAVs")
    if channels > 1:
        samples = [sum(samples[i:i + channels]) // channels for i in range(0, len(samples), channels)]
    if rate != MIC_RATE:
        n = int(len(samples) * MIC_RATE / rate)
        step = rate / MIC_RATE
        samples = [samples[min(int(i * step), len(samples) - 1)] for i in range(n)]
    return struct.pack(f"<{len(samples)}h", *samples)


def last_voiced(pcm: bytes) -> int:
    """Index (in samples) just after the last loud sample."""
    samples = struct.unpack(f"<{len(pcm) // 2}h", pcm)
    for i in range(len(samples) - 1, -1, -1):
        if abs(samples[i]) > VOICED:
            return i + 1
    return 0


class FakeInkling:
    """Answers Violet's own startup check when the session runs on the scripted coach (no model needed)."""

    def __init__(self):
        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def _json(self, body):
                data = json.dumps(body).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                self._json({"data": [{"id": "flint"}]})

            def do_POST(self):
                self.rfile.read(int(self.headers.get("Content-Length") or 0))
                self._json({"choices": [{"message": {"role": "assistant", "content": "ok"}}]})
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.port = self.server.server_address[1]


class VoiceServerRun:
    """host.py as a child, spoken to over its framed stdin/stdout as Violet Agent does."""

    def __init__(self, args, profile: Path):
        cmd = [sys.executable, str(VOICE / "violet_voice" / "host.py"), "--profile", str(profile)]
        env = dict(os.environ)
        if args.backend == "scripted":
            env["VIOLET_APP_SESSION_BACKEND"] = "scripted"
            self.fake = FakeInkling()
            cmd += ["--assistant", "local", "--nano-port", str(self.fake.port)]
        elif args.backend == "inkling":
            cmd += ["--assistant", "local", "--nano-port", str(args.nano_port)]
        else:
            cmd += ["--assistant", args.backend]
        self.proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=open(profile / "voice.log", "wb"), env=env)
        self.lock = threading.Lock()
        self.events: queue.Queue = queue.Queue()
        self.log: list[dict] = []
        self.started = time.monotonic()
        self.speech: queue.Queue = queue.Queue()
        self.first_speech_after: dict = {}
        threading.Thread(target=self._read, daemon=True).start()
        threading.Thread(target=self._play, daemon=True).start()

    def put(self, kind: int, body: bytes) -> None:
        with self.lock:
            self.proc.stdin.write(struct.pack("!BI", kind, len(body)) + body)
            self.proc.stdin.flush()

    def cmd(self, **c) -> None:
        self.put(JSON, json.dumps(c).encode())

    def _read(self):
        out = self.proc.stdout
        while True:
            head = out.read(5)
            if len(head) < 5:
                self.events.put(None)
                return
            kind, n = struct.unpack("!BI", head)
            body = out.read(n)
            now = time.monotonic()
            if kind == SPEECH:
                seg = struct.unpack("<I", body[:4])[0]
                self.speech.put((seg, (len(body) - 4) // 2, now))
                self.events.put({"ev": "_speech", "seg": seg, "t": now})
            elif kind == JSON:
                e = json.loads(body)
                e["_t"] = now
                if e.get("ev") == "control" and (e.get("msg") or {}).get("type") == "stop":
                    self._stop()
                self.events.put(e)

    def _play(self):
        """The phone's player: plays each piece in real time and reports it."""
        while True:
            seg, samples, _ = self.speech.get()
            if seg is None:
                continue
            time.sleep(samples / SPEAK_RATE)
            try:
                self.cmd(cmd="client", msg={"type": "played", "seg": seg, "samples": samples, "done": True})
            except (BrokenPipeError, ValueError, OSError):
                return

    def _stop(self):
        seg = None
        while True:
            try:
                seg = self.speech.get_nowait()[0]
            except queue.Empty:
                break
        try:
            self.cmd(cmd="client", msg={"type": "stopped", "seg": seg if seg is not None else -1, "samples": 0})
        except (BrokenPipeError, ValueError, OSError):
            pass  # the voice server is stopping

    def close(self):
        try:
            self.proc.stdin.close()
        except OSError:
            pass
        try:
            self.proc.wait(10)
        except subprocess.TimeoutExpired:
            self.proc.kill()


class Mic:
    """The phone's microphone: 20 ms frames in real time, silence unless a WAV is playing."""

    def __init__(self, run: VoiceServerRun):
        self.run = run
        self.pending = b""
        self.lock = threading.Lock()
        self.voice_end_at = None  # wall time the last voiced sample of the current WAV was sent
        self._voiced_left = None
        self.stopped = threading.Event()
        threading.Thread(target=self._send, daemon=True).start()

    def say(self, pcm: bytes) -> float:
        with self.lock:
            self.pending += pcm
            self._voiced_left = last_voiced(pcm) * 2
            self.voice_end_at = None
        return len(pcm) / 2 / MIC_RATE

    def _send(self):
        silence = b"\0" * (CHUNK * 2)
        t = time.monotonic()
        while not self.stopped.is_set():
            with self.lock:
                chunk, self.pending = self.pending[:CHUNK * 2], self.pending[CHUNK * 2:]
                if self._voiced_left is not None:
                    self._voiced_left -= len(chunk)
                    if self._voiced_left <= 0:
                        self.voice_end_at = time.monotonic() + self._voiced_left / 2 / MIC_RATE
                        self._voiced_left = None
            try:
                self.run.put(MIC, chunk.ljust(CHUNK * 2, b"\0") if chunk else silence)
            except (BrokenPipeError, ValueError, OSError):
                return
            t += CHUNK / MIC_RATE
            time.sleep(max(0.0, t - time.monotonic()))


def run_wav(args) -> int:
    session = load_json(args.session, DEFAULT_SESSION)
    answers = load_json(args.answers, {})
    profile = Path(tempfile.mkdtemp(prefix="live-inject-"))
    run = VoiceServerRun(args, profile)
    sid = 1
    turns, current = [], None
    log_out = open(args.out, "w") if args.out else None

    def pump(until, timeout):
        """Handle events until ``until(event)`` is true, or ``timeout`` passes. The matching event, or None."""
        nonlocal current
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                e = run.events.get(timeout=0.1)
            except queue.Empty:
                continue
            if e is None:
                raise SystemExit(f"the voice server stopped; see {profile / 'voice.log'}")
            ev = e.get("ev")
            if log_out and ev != "_speech":
                log_out.write(json.dumps({k: v for k, v in e.items() if k != "_t"}) + "\n")
            if ev == "app_session_tool":
                out, reply = answer_for(answers, e["name"])
                print(f"    tool {e['name']} {json.dumps(e.get('arguments'))} -> {out!r} reply={reply}")
                run.cmd(cmd="app_session_tool_result", id=sid, call=e["call"], output=out, reply=reply)
            elif ev == "app_session_user" and e.get("final") and current is not None and "commit" not in current:
                current["commit"], current["words"] = e["_t"], e["text"]
            elif ev == "app_session_coach" and current is not None and "commit" in current:
                current.setdefault("first_text", e["_t"])
                if e.get("final"):
                    current["said"] = e["text"]
            elif ev == "_speech" and current is not None and "commit" in current:
                current.setdefault("first_audio", e["t"])
            elif ev == "app_session_error":
                print(f"    error {e.get('code')}: {e.get('message')}")
            elif ev == "app_session_ended":
                print(f"    ended: {e.get('reason')}")
            if until(e):
                return e
        return None

    try:
        print(f"voice server starting (profile {profile}) ...")
        t0 = time.monotonic()
        if not pump(lambda e: e.get("ev") == "bus" and e["msg"].get("kind") == "ready", 240):
            raise SystemExit(f"the voice server did not get ready; see {profile / 'voice.log'}")
        print(f"ready in {time.monotonic() - t0:.1f} s")
        run.cmd(cmd="phone", online=True)
        if args.route:
            run.cmd(cmd="client", msg={"type": "route", "output": args.route})
        mic = Mic(run)
        t0 = time.monotonic()
        run.cmd(cmd="app_session_start", id=sid, app="live-inject", session=session)
        ready = pump(lambda e: e.get("ev") in ("app_session_ready", "app_session_ended"), 90)
        if not ready or ready["ev"] != "app_session_ready":
            raise SystemExit("the session did not start")
        print(f"session ready on {ready['backend']} in {time.monotonic() - t0:.2f} s (voice {ready['voice']})")
        current = {"commit": t0}
        pump(lambda e: e.get("ev") == "app_session_coach" and e.get("final"), 60)
        print(f"  coach: {current.get('said', '')!r}  (first audio {1000 * (current.get('first_audio', t0) - t0):.0f} ms "
              "after the start)")
        for path in args.wav:
            pcm = read_wav(path)
            time.sleep(0.5)
            current = {"wav": path}
            seconds = mic.say(pcm)
            print(f"> {Path(path).name} ({seconds:.1f} s)")
            pump(lambda e: e.get("ev") == "app_session_coach" and e.get("final") and "said" in current,
                 seconds + args.turn_timeout)
            current["speech_end"] = mic.voice_end_at
            turns.append(current)
            ms = lambda k: None if k not in current or not current.get("speech_end") else round(1000 * (current[k] - current["speech_end"]))
            print(f"  user: {current.get('words', '')!r}\n  coach: {current.get('said', '')!r}\n"
                  f"  end of speech -> commit {ms('commit')} ms, first text {ms('first_text')} ms, "
                  f"first audio sent {ms('first_audio')} ms")
        run.cmd(cmd="app_session_end", id=sid)
        pump(lambda e: e.get("ev") == "app_session_ended", 5)
        mic.stopped.set()
    finally:
        run.close()
        if log_out:
            log_out.close()
    record = profile / "app-sessions" / "latency.jsonl"
    if record.exists():
        print("voice server's record (ms from the listener's end of speech):")
        for line in record.read_text().splitlines():
            r = json.loads(line)
            if r.get("event") == "turn":
                print(f"  {r['kind']:8} commit {r['commit_ms']} first text {r['first_text_ms']} "
                      f"first audio {r['first_audio_ms']} tools {r['tools']}{' (cut off)' if r['interrupted'] else ''}")
    firsts = sorted(round(1000 * (t["first_audio"] - t["speech_end"])) for t in turns
                    if t.get("first_audio") and t.get("speech_end"))
    if firsts:
        print(f"end of speech -> first audio sent: median {firsts[len(firsts) // 2]} ms, worst {firsts[-1]} ms, "
              f"n={len(firsts)}")
    return 0


# ----------------------------------------------------------------- text conversations
class _TextUtterance:
    def __init__(self, speaker, rid):
        self.speaker, self.id, self.text = speaker, rid, ""
        self.done, self.interrupted, self.first_audio_at = threading.Event(), False, None
        self.playing = False
        self._heard = ""

    def add(self, text):
        self.text += text
        if self.first_audio_at is None:
            self.first_audio_at = time.monotonic()

    def flush(self):
        pass

    def finish(self):
        def play():
            self.playing = True
            time.sleep(self.speaker.seconds(self.text))
            if not self.done.is_set():
                self._heard, self.playing = self.text, False
                self.done.set()
        threading.Thread(target=play, daemon=True).start()

    def cancel(self):
        if not self.done.is_set():
            self.interrupted, self.playing = True, False
            self._heard = self.text
            self.done.set()

    def heard(self):
        return self._heard


class TextSpeaker:
    """Plays replies at a speaking pace (``wpm``), so nudges and turn-taking behave as in a call."""

    def __init__(self, wpm: float):
        self.wpm, self.utterances, self.voice = wpm, [], "zoey"

    def seconds(self, text):
        return 0 if not self.wpm else len(text.split()) * 60 / self.wpm

    @property
    def audible(self):
        return any(u.playing and not u.done.is_set() for u in self.utterances)

    def utterance(self, rid, _t, origin="app", voice=None):
        u = _TextUtterance(self, rid)
        self.utterances.append(u)
        return u

    def stop(self):
        for u in self.utterances:
            u.cancel()

    def duck(self, gain=0.25): pass
    def unduck(self): pass
    def pause(self): pass
    def resume(self): pass


def run_text(args) -> int:
    from violet_voice.app_session import AppSessionConductor, ScriptedBackend, load_script, make_backend, parse_session

    session = load_json(args.session, DEFAULT_SESSION)
    answers = load_json(args.answers, {})
    script = load_json(args.script, ["I'm ready.", "I did eight reps.", "What's next?"])
    data = Path(tempfile.mkdtemp(prefix="live-text-"))
    if args.backend == "scripted":
        backend = ScriptedBackend(load_script())
    else:
        backend = make_backend({"inkling": "local"}.get(args.backend, args.backend), nano_port=args.nano_port,
                               data_dir=data, log=lambda line: None)
    holder = {}
    out = open(args.out, "w") if args.out else None

    def emit(ev, **fields):
        if out:
            out.write(json.dumps({"ev": ev, **fields}) + "\n")
        kind = ev.removeprefix("app_session_")
        if kind == "coach" and fields["final"] and fields["text"]:
            print(f"  coach: {fields['text']}")
        elif kind == "tool":
            output, reply = answer_for(answers, fields["name"])
            print(f"    tool {fields['name']} {json.dumps(fields['arguments'])} -> {output!r} reply={reply}")
            holder["live"].command("app_session_tool_result", {"call": fields["call"], "output": output, "reply": reply})
        elif kind in ("error", "ended", "ready"):
            print(f"  [{kind}] {json.dumps({k: v for k, v in fields.items() if k != 'id'})}")

    speaker = TextSpeaker(args.wpm)
    live = holder["live"] = AppSessionConductor(1, "live-inject", parse_session(session), backend, speaker=speaker,
                                                emit=emit, data_dir=data, log=lambda line: print(line))

    def idle(timeout):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline and not live.ended.is_set():
            if live.ready.is_set() and live._turn is None and not speaker.audible:
                return True
            time.sleep(0.05)
        return False

    live.start()
    idle(args.turn_timeout + 30)
    for item in script:
        if live.ended.is_set():
            break
        if isinstance(item, str):
            print(f"> {item}")
            live.say(item)
            time.sleep(0.1)
        elif "nudge" in item:
            print(f"[nudge] {item['nudge']}")
            live.nudge(item["nudge"], reply=item.get("reply", True) is not False, key=item.get("key"),
                       urgent=item.get("urgent") is True)
            time.sleep(0.1)
        elif "context" in item:
            live.context(item["context"])
        elif "wait_s" in item:
            time.sleep(float(item["wait_s"]))
        idle(args.turn_timeout)
    live.end("end")
    time.sleep(0.2)
    rows = [json.loads(l) for l in (data / "latency.jsonl").read_text().splitlines()] if (data / "latency.jsonl").exists() else []
    firsts = sorted(r["first_text_ms"] for r in rows if r.get("event") == "turn" and r.get("first_text_ms") is not None)
    if firsts:
        print(f"submit -> first text: median {firsts[len(firsts) // 2]} ms, worst {firsts[-1]} ms, n={len(firsts)}")
    if out:
        out.close()
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("mode", choices=("wav", "text"))
    ap.add_argument("wav", nargs="*", help="wav: recordings of the user, in order")
    ap.add_argument("--backend", choices=("scripted", "codex", "claude", "inkling"), default="scripted")
    ap.add_argument("--nano-port", type=int, default=int(os.environ.get("VIOLET_NANO_PORT", "0")),
                    help="inkling: the local Inkling server's port")
    ap.add_argument("--session", help="the app's session, as JSON")
    ap.add_argument("--answers", help="tool answers, as JSON")
    ap.add_argument("--script", help="text: what the user says, as a JSON list")
    ap.add_argument("--route", choices=("speaker", "headphones"), help="wav: the phone's output, as it reports it")
    ap.add_argument("--wpm", type=float, default=170, help="text: speaking pace of the coach (0: instant)")
    ap.add_argument("--turn-timeout", type=float, default=30)
    ap.add_argument("--out", help="write every event as JSON lines here")
    args = ap.parse_args()
    if args.backend == "inkling" and not args.nano_port:
        ap.error("--backend inkling needs --nano-port")
    if args.mode == "wav":
        if not args.wav:
            ap.error("wav needs at least one recording")
        return run_wav(args)
    return run_text(args)


if __name__ == "__main__":
    sys.exit(main())
