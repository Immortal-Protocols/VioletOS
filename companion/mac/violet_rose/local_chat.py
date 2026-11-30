"""Rose's conversation on a local model, with Terra Fast (Codex) for everything else.

Each user turn first goes to a local MLX model (RoseOS's own rose.brain), which
picks a route in one greedy step before it says anything:

- "chat": greetings, small talk, opinions, stories, general knowledge. The local
  model answers, streaming into Rose's speaker like a Codex reply, in about
  70 ms instead of about 3 s.
- "codex": anything that needs a tool, a task, the phone, current facts, her
  memory, or her name and voice. The turn goes to Rose's Codex conversation
  (GPT 6.1 Terra Fast), unchanged, with notes on what was said locally since
  its last turn.

Both sides keep one conversation: the local model's context gets every turn,
whichever side answered it, and Codex gets the local turns as notes.

The model and its sequence live on Rose's GPU runtime (rose.runtime): every
forward pass runs there, in small units, so her listener keeps hearing.
"""
from __future__ import annotations

import os
import queue
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

from rose.brain import GEN_FAST, IM_END, Sampling, user_segment
from rose.runtime import BACKGROUND, TALK

REPO = os.environ.get("VIOLET_ROSE_LOCAL_BRAIN", "mlx-community/Qwen3.5-35B-A3B-4bit")
ROUTE_PROBE = "Route:"
CHAT_SAMPLING = Sampling(temperature=0.6, top_p=0.8, top_k=20, max_tokens=300)
ROUTE_SAMPLING = Sampling(temperature=0.0, max_tokens=3)
# Room to leave on the disk besides the model (about 19 GB) before downloading it.
DOWNLOAD_ROOM = 30e9
# Rebuild the context from the latest turns past this many tokens.
MAX_TOKENS = 24000
KEEP_TURNS = 40

SYSTEM = """You are {name}, the owner's voice agent. You run on their Mac and talk with them live through their VioletOS phone (a Moto G Pure): everything you write is spoken aloud.

You work with a colleague who has tools: it builds, installs, opens, lists and removes apps on the phone, runs tasks, sees the phone's screen, knows the time, the news and the weather, remembers the owner's life and past conversations, and changes your name and voice. Every reply starts with a route:
- "Route: codex" hands this turn to that colleague, who answers instead of you. Choose it when the turn asks for anything to be done or built, asks about an app, a build, a task or whether something is installed or done, asks about the phone, its screen, apps or sounds, needs the time, date, weather, news, prices, places or any current fact, asks you to remember something or about earlier conversations, or asks to change your name or voice. When unsure, choose codex.
- "Route: chat" is for everything else: greetings, small talk, thanks, feelings, opinions, jokes, stories, general knowledge, explanations and advice. A remark that asks nothing and wants nothing done is chat, even when it mentions apps, the phone or what they are doing ("I'm excited to see the new app", "let me grab my headphones"). Then answer on the next line.

How you talk:
- Warm, natural and quick, like a sharp, well-read friend. Usually one or two short sentences; longer only when they ask for detail or a story, and then under eight sentences.
- Plain spoken words only: no markdown, lists, emoji or symbols.
- No openers like "Sure, I can help with that!", no filler like "Let me know if you need anything else", and don't end every reply with a question.
- If they just say "thanks", "okay" or similar, answer in a few words.
- Their words come from speech recognition and may contain mistakes; go with what they most likely meant.
- Never say you did, started, opened, checked or saw anything: only your colleague can. Never make up facts you cannot know."""


def route_of(text: str) -> str:
    return "codex" if "codex" in text.lower() else "chat"


class LocalChat:
    """The local half. Load it with ``start()``; ``ready`` says when turns can use it."""

    def __init__(self, runtime, name=lambda: "Rose", repo: str = REPO, log=print):
        self.runtime, self.name, self.repo, self.log = runtime, name, repo, log
        self.brain = None
        self.seq = None
        self.ready = threading.Event()
        self.failed = None
        self.turns: list[tuple[str, str, str]] = []  # (user, route, reply), oldest first
        self._lock = threading.Lock()  # one turn or record at a time on the sequence

    # ------------------------------------------------------------ loading
    def start(self) -> None:
        threading.Thread(target=self._load, name="local-chat-load", daemon=True).start()

    def _load(self) -> None:
        from rose.brain import Brain

        t = time.monotonic()
        load = lambda: Brain(self.repo)  # noqa: E731
        try:
            try:
                self.brain = self.runtime.run(load, priority=BACKGROUND, name="local-brain-load", timeout=900)
            except Exception as missing:
                # Not on this Mac yet (or half downloaded): fetch it while Codex answers every turn, then load it.
                if not self._download(missing):
                    raise
                t = time.monotonic()
                self.brain = self.runtime.run(load, priority=BACKGROUND, name="local-brain-load", timeout=900)
            self._rebuild()
        except Exception as exc:  # Rose goes on with Codex for every turn
            self.failed = f"{type(exc).__name__}: {exc}"
            self.log(f"[violet] local chat unavailable ({self.failed}); every turn goes to Codex")
            return
        self.ready.set()
        self.log(f"[violet] local chat ready ({self.repo.split('/')[-1]}) in {time.monotonic() - t:.1f} s")

    def _download(self, why: Exception) -> bool:
        """Fetch the model into the Hugging Face cache. Violet Agent runs Rose offline (HF_HUB_OFFLINE=1),
        so this one download runs in its own process with the network allowed. Resumes a partial one."""

        if Path(self.repo).exists():
            return False  # a local path that does not load: nothing to fetch
        hf = Path(sys.executable).with_name("hf")
        cache = Path(os.environ.get("HF_HOME", Path.home() / ".cache" / "huggingface"))
        cache.mkdir(parents=True, exist_ok=True)
        free = shutil.disk_usage(cache).free
        if free < DOWNLOAD_ROOM:
            self.log(f"[violet] local chat: {self.repo} is not here and the disk has {free / 1e9:.0f} GB free "
                     f"(needs {DOWNLOAD_ROOM / 1e9:.0f}); every turn goes to Codex")
            return False
        self.log(f"[violet] local chat: downloading {self.repo} ({type(why).__name__} loading it); "
                 "Codex answers every turn until it is ready")
        env = {k: v for k, v in os.environ.items() if k not in ("HF_HUB_OFFLINE", "TRANSFORMERS_OFFLINE")}
        t = time.monotonic()
        for attempt in range(3):
            done = subprocess.run([str(hf), "download", self.repo], env=env, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            if done.returncode == 0:
                self.log(f"[violet] local chat: downloaded {self.repo} in {(time.monotonic() - t) / 60:.1f} min")
                return True
            self.log(f"[violet] local chat: download failed ({done.stderr.strip().splitlines()[-1:] or ['?']})")
            time.sleep(30 * (attempt + 1))
        return False

    def _rebuild(self) -> None:
        """A fresh sequence: the system prompt and the latest turns, then a warm-up that is forgotten."""

        name = self.name() or "Rose"
        system = SYSTEM.format(name=name)
        turns = self.turns[-KEEP_TURNS:]

        def build():
            seq = self.brain.sequence("local-chat")
            text = self.brain.system_prefix(system) + "".join(self._segment(*t) for t in turns)
            yield from seq.append_text(text)
            mark = seq.mark()
            yield from seq.append_text(user_segment("Hello!") + GEN_FAST + ROUTE_PROBE)
            for _ in seq.generate(ROUTE_SAMPLING):
                yield None
            seq.rewind(mark)
            return seq

        self.seq = self.runtime.submit(build, priority=BACKGROUND, name="local-chat-prefix").result(300)
        self.turns = turns
        self._name = name

    @staticmethod
    def _segment(user: str, route: str, reply: str) -> str:
        return user_segment(user) + f"{GEN_FAST}{ROUTE_PROBE} {route}\n{reply.strip()}{IM_END}\n"

    # ------------------------------------------------------------- turns
    def turn(self, text: str, on_piece, cancelled) -> str | None:
        """Route one user turn. Returns None when it goes to Codex; otherwise the reply, whose
        pieces went to ``on_piece`` (on this thread) as they came. ``cancelled()`` stops it."""

        with self._lock:
            if self.name() != self._name:
                self._rebuild()  # she was renamed
            out: queue.Queue = queue.Queue()
            done = object()
            seq, brain = self.seq, self.brain

            def gen():
                mark = seq.mark()
                try:
                    yield from seq.append_text(user_segment(text) + GEN_FAST + ROUTE_PROBE)
                    probe = []
                    for tok in seq.generate(ROUTE_SAMPLING):
                        probe.append(tok)
                        yield None
                        if "\n" in brain.decode(probe) or route_of(brain.decode(probe)) == "codex":
                            break
                    route = route_of(brain.decode(probe))
                    out.put(("route", route))
                    seq.rewind(mark)
                    if route == "codex":
                        return
                    yield from seq.append_text(user_segment(text) + GEN_FAST + f"{ROUTE_PROBE} chat\n")
                    toks, said = [], ""
                    for tok in seq.generate(CHAT_SAMPLING, cancel=cancelled):
                        if tok in brain.eos:
                            break
                        toks.append(tok)
                        now = brain.decode(toks)
                        # Hold back a partial multi-byte character.
                        if not now.endswith("�") and len(now) > len(said):
                            out.put(("piece", now[len(said):]))
                            said = now
                        yield None
                    seq.rewind(mark)
                finally:
                    out.put(done)

            self.runtime.submit(gen, priority=TALK, name="local-chat")
            route, reply = None, ""
            while True:
                item = out.get()
                if item is done:
                    break
                kind, value = item
                if kind == "route":
                    route = value
                elif not cancelled():
                    reply += value
                    on_piece(value)
            if route != "chat":
                return None
            self._record(text, "chat", reply)
            return reply

    def record(self, user: str, reply: str) -> None:
        """A turn Codex answered: the local model's context gets it too."""

        if self.ready.is_set():
            with self._lock:
                self._record(user, "codex", reply)

    def _record(self, user: str, route: str, reply: str) -> None:
        self.turns.append((user, route, reply))
        segment = self._segment(user, route, reply)
        seq = self.seq

        def add():
            yield from seq.append_text(segment)

        self.runtime.submit(add, priority=TALK, name="local-chat-record").result(60)
        if len(seq.tokens) > MAX_TOKENS:
            self._rebuild()
