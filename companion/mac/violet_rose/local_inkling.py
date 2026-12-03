"""The voice agent's conversation on Inkling 2 Mini (nanoattention), on its own server: the voice lane.

Every turn declares the same tools and the model chooses natively between talking
and calling one (measured against a tool-less text path with a routing marker:
that path answers chat about 0.2 s sooner, but each switch between the two
prompts prefills the whole conversation again, a second or more).

The server keeps one KV prefix and reuses it only when a request extends the
previous request and its reply token for token, so:

- the system prompt and tools never change between turns; anything dynamic (the
  build status note) rides at the end of the newest user message and stays in
  the history as sent;
- the server's assistant messages go back exactly as they came (tool calls and
  reasoning included), which lets the adapter splice in its recorded tokens;
- the history is cut rarely and by half, and the prefix is warmed again at once.

The adapter buffers a whole reply before sending it, so replies are kept short
and handed to speech a sentence at a time.

Whatever the model does, the owner hears a true sentence: a call written out as
text is never spoken or run, a lane that is busy, slow or gone gets a short
line (one that says so when a tool had already run), and remove_app runs only
for the app a question was just asked about, after the owner's yes.
"""
from __future__ import annotations

import json
import os
import re
import threading
import time
import urllib.error
import urllib.request
from typing import Callable

_THINK_BLOCK_RE = re.compile(r"<\|content_thinking\|>.*?(?:<\|end_message\|>|$)", re.DOTALL)
_CTRL_TAG_RE = re.compile(r"<\|[^|>]+\|>")
# A call written out: a JSON object that opens with a call's keys, or the markup of one.
_CALL_RE = re.compile(r'\{\s*"(?:name|arguments|function|tool|tool_calls?)"\s*:|"arguments"\s*:|<tool_call|\btool_calls?\s*[:(\[{]')
_SENTENCE_RE = re.compile(r"(?<=[.!?])\s+")
_REMOVAL_RE = re.compile(r"remov|delet|uninstall|get rid|trash|eras", re.I)
_YES_RE = re.compile(r"\b(?:yes|yeah|yep|yup|sure|ok|okay|please|go ahead|go for it|do it|do that|confirm|confirmed|"
                     r"absolutely|definitely|correct|right|of course|fine|alright|all right|positive|"
                     r"(?:remove|delete|uninstall|trash|erase|get rid of) (?:it|that|them))\b", re.I)
_NO_RE = re.compile(r"\b(?:no|nope|nah|not|don'?t|never ?mind|cancel|wait|stop|keep|leave)\b", re.I)

DEFAULT_PORT = int(os.environ.get("VIOLET_NANO_PORT", "8080"))
DEFAULT_MODEL = os.environ.get("VIOLET_NANO_MODEL", "flint")
MAX_USER_TURNS = 40      # past this (or MAX_PROMPT_TOKENS) the older half of the history goes
MAX_PROMPT_TOKENS = 12000
MAX_STEPS = 4            # model requests in one turn
REPLY_TOKENS = 256       # the short reasoning block, then a call or a sentence or two
AFTER_TOOL_TOKENS = 128
BUSY_WAIT_S = 1.5
TURN_TIMEOUT_S = 30.0    # one request of a turn; a healthy long reply took 15 s on a loaded Mac
WARM_TIMEOUT_S = 60.0    # the first request loads the model; the one after a cut prefills thousands of tokens
START_WAIT_S = 180.0     # how long start() waits for the server to answer /health
BUSY_REPLY = "Give me a second, I'm still finishing my last thought."
FAILED_REPLY = "Sorry, I couldn't do that just now."
LOST_REPLY = "Sorry, I lost my train of thought. Can you say that again?"
# Said when a tool ran and the lane then gave no reply: what the tool's own result supports.
BUILD_STARTED_REPLY = "I've added that build, and I'll tell you when it's done."
TOOL_DONE_REPLY = "That's done, but I lost my words for a moment."
TOOL_FAILED_REPLY = "That didn't work just now."
ACTION_TOOLS = {"open_app", "remove_app", "share_app", "update_task", "cancel_task"}
WARM_NOTE = "[system note: the session is starting and the owner has said nothing yet. Reply with the one word: ready]"
TRIM_NOTE = ("[system note: the earlier part of this conversation was dropped to save memory; the owner has said "
             "nothing new. Reply with the one word: ready]")
UNHEARD_NOTE = "[system note: the owner cut in before your last reply was spoken, so they did not hear it.]"
NUDGE_NOTE = ("[system note: your reply to that was not usable, so nothing was run and nothing was said. "
              "If you meant to use a tool, call it now; otherwise answer in one short plain sentence.]")


def _tool(name, description, /, **fields):
    return {"type": "function", "function": {"name": name, "description": description, "parameters": {
        "type": "object", "properties": {k: {"type": v} for k, v in fields.items()}, "required": list(fields)}}}


# The task tools take the argument names of Rose's own (rose/codex_conductor.py).
VIOLET_LOCAL_TOOLS = [
    _tool("find_apps", "Search GitHub for public VioletOS apps.", query="string"),
    _tool("build_app", "Start building a new app or game for the phone, or changing one built before. "
          "It runs in the background as a task; one app builds at a time and further ones wait their turn.",
          request="string"),
    _tool("open_app", "Open an installed app on the phone.", name="string"),
    _tool("list_apps", "List the apps installed on the phone."),
    _tool("remove_app", "Remove an installed app. Only after the owner confirmed removing that app.", name="string"),
    _tool("share_app", "Publish a built app to GitHub. Only when the owner asked to share or publish it.",
          name="string"),
    _tool("list_tasks", "Read the build tasks: ids, status and results."),
    _tool("update_task", "Give a running build task a further instruction.", task_id="integer", instruction="string"),
    _tool("cancel_task", "Stop a running build task.", task_id="integer"),
]


def sanitize_inkling_text(text: str) -> str:
    """Strip any leaked Inkling `<|content_thinking|>...` blocks or `<|...|>` control tokens."""
    if not text:
        return ""
    cleaned = _THINK_BLOCK_RE.sub("", text)
    cleaned = _CTRL_TAG_RE.sub("", cleaned)
    return cleaned.strip()


def narrates_tool(text: str, names) -> bool:
    """Text that reads as a tool call written out and must not be spoken: a call's JSON or markup, or a
    tool's name used as one ("calling list_apps", "build_app(")."""
    if _CALL_RE.search(text):
        return True
    tool = "(?:" + "|".join(map(re.escape, names)) + ")"
    return bool(names) and bool(re.search(
        rf"\b(?:call|calls|calling|use|using|run|running|invoke|invoking)\s+(?:the\s+)?`?{tool}\b|\b{tool}`?\s*[({{:]", text, re.I))


def _words(text: str) -> list[str]:
    return re.findall(r"[a-z0-9]+", text.casefold())


def _agrees(text: str) -> bool:
    """The owner's answer to "shall I remove it?" is a yes, and nothing in it takes the yes back."""
    return bool(_YES_RE.search(text)) and not _NO_RE.search(text)


def _request(port: int, path: str, payload: dict | None = None, timeout: float = 45.0) -> dict:
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}{path}",
        data=None if payload is None else json.dumps(payload).encode(),
        headers={"Content-Type": "application/json", "Authorization": "Bearer local"},
    )
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(req, timeout=timeout) as r:
        return json.load(r)


def _chat_completion(port: int, payload: dict, timeout: float = 45.0) -> dict:
    return _request(port, "/v1/chat/completions", payload, timeout)


class LocalInklingChat:
    """`.ready`, `.start()`, `.turn(text, on_piece, cancelled)`, `.record(user, reply)` and `.reset()`,
    as local_chat.LocalChat has them for VioletConductor.

    ``tool_executor(name, args) -> dict`` runs a tool the model called. Without one a turn that calls a
    tool returns None, for the caller to answer some other way. ``status()`` is the build status note.
    """

    def __init__(
        self,
        system: Callable[[], str],
        *,
        port: int = DEFAULT_PORT,
        model: str = DEFAULT_MODEL,
        local_only: bool = False,
        tool_executor: Callable[[str, dict], dict] | None = None,
        tools: list[dict] = VIOLET_LOCAL_TOOLS,
        status: Callable[[], str] | None = None,
        log: Callable[[str], None] = print,
    ):
        self.system = system
        self.port = port
        self.model = model
        self.local_only = local_only
        self.tool_executor = tool_executor
        self.tools = tools
        self.names = [t["function"]["name"] for t in tools]
        self.status = status
        self.log = log
        self.ready = threading.Event()
        self.failed: str | None = None
        self.history: list[dict] = []
        self.last: dict = {}  # the newest response's usage and timings, for logs and measurements
        self._prompt_tokens = 0
        self._noted = ""  # the status note the history ends with
        # The turn before this one, for remove_app: what the owner said, what was answered, and the app a
        # refused remove_app named. A removal is confirmed against these and nothing older.
        self._before = ("", "", None)
        self._unheard = False  # the newest reply in the history was never spoken
        self._lock = threading.Lock()

    def start(self, *, wait=False) -> None:
        if wait:
            self._probe()
            if not self.ready.is_set():
                raise RuntimeError(self.failed or "Inkling failed to start")
        else:
            threading.Thread(target=self._probe, name="inkling-chat-probe", daemon=True).start()

    def reset(self):
        with self._lock:
            self.history.clear()
            self._noted, self._before, self._unheard = "", ("", "", None), False
        self._warm_soon(WARM_NOTE)

    def _probe(self) -> None:
        """Ready once the server answers /health, within START_WAIT_S. The warm-up is a head start only."""
        t0 = time.monotonic()
        while time.monotonic() - t0 < START_WAIT_S:
            try:
                _request(self.port, "/health", timeout=5.0)
            except Exception as exc:
                self.failed = f"{type(exc).__name__}: {exc}"
                time.sleep(1.0)
                continue
            try:
                self._warm(WARM_NOTE)
            except Exception as exc:  # the first turn prefills instead
                self.log(f"[violet] Inkling warm-up failed: {type(exc).__name__}: {exc}")
            self.ready.set()
            mode = "local-only" if self.local_only else "chat"
            self.log(f"[violet] Inkling 2 Mini ({mode}) ready on 127.0.0.1:{self.port} in {time.monotonic() - t0:.1f}s")
            return
        self.log(f"[violet] Inkling 2 Mini unavailable on port {self.port} ({self.failed})")

    # ------------------------------------------------------------ the prefix
    def _warm(self, note: str) -> None:
        """Prefill the system prompt, the tools and the history now, so the owner's next turn only adds itself.
        The exchange stays in the history: a request the next one does not extend would be thrown away."""
        with self._lock:
            new = [{"role": "user", "content": note}]
            choice = self._complete(self._base() + new, AFTER_TOOL_TOKENS, WARM_TIMEOUT_S)["choices"][0]
            if choice.get("finish_reason") == "stop" and not choice["message"].get("tool_calls"):
                self.history += [*new, choice["message"]]

    def _warm_soon(self, note: str) -> None:
        def run():
            try:
                self._warm(note)
            except Exception as exc:  # the next turn prefills instead
                self.log(f"[violet] Inkling warm-up failed: {type(exc).__name__}: {exc}")
        threading.Thread(target=run, name="inkling-chat-warm", daemon=True).start()

    def _base(self) -> list[dict]:
        return [{"role": "system", "content": self.system()}, *self.history]

    def _trim(self) -> bool:
        """Cut the older half at a user message. Rarely: every cut costs one whole prefill."""
        users = [i for i, m in enumerate(self.history) if m["role"] == "user"]
        if len(users) <= MAX_USER_TURNS and (self._prompt_tokens <= MAX_PROMPT_TOKENS or len(users) < 2):
            return False
        self.history = self.history[users[len(users) // 2]:]
        self._noted = ""
        self._prompt_tokens = 0
        return True

    def _complete(self, messages: list[dict], max_tokens: int, timeout: float = TURN_TIMEOUT_S) -> dict:
        """One request. The voice lane has its own server, so busy is brief: wait for it a moment."""
        payload = {"model": self.model, "messages": messages, "temperature": 0, "max_tokens": max_tokens}
        if self.tools:
            payload["tools"] = self.tools
        deadline, delay = time.monotonic() + BUSY_WAIT_S, 0.05
        while True:
            try:
                body = _chat_completion(self.port, payload, timeout)
                break
            except urllib.error.HTTPError as exc:
                if exc.code != 429 or time.monotonic() + delay > deadline:
                    raise
            time.sleep(delay)
            delay = min(delay * 2, 0.4)
        usage, timings = body.get("usage") or {}, body.get("nanoattention") or {}
        self._prompt_tokens = int(usage.get("prompt_tokens") or 0)
        self.last = {"prompt_tokens": self._prompt_tokens,
                     "completion_tokens": int(usage.get("completion_tokens") or 0),
                     "cached_tokens": int(timings.get("reused_prefix_tokens") or 0),
                     "finish_reason": body["choices"][0].get("finish_reason")}
        return body

    # ------------------------------------------------------------ a turn
    def turn(self, text: str, on_piece: Callable[[str], None], cancelled: Callable[[], bool], *, force_local=False) -> str | None:
        """Answer one user turn: the spoken reply (already given to ``on_piece`` by sentence), "" when the
        owner cut in before any of it, or None when the turn could not be answered here."""
        if not self.ready.is_set():
            return None
        with self._lock:
            started = time.monotonic()
            reply = self._turn(text.strip(), on_piece, cancelled)
            self.log(f"[violet] Inkling turn {(time.monotonic() - started) * 1000:.0f} ms, "
                     f"{self.last.get('cached_tokens', 0)}/{self.last.get('prompt_tokens', 0)} prompt tokens reused")
            trimmed = self._trim()
        if trimmed:
            self._warm_soon(TRIM_NOTE)
        return reply

    def _turn(self, text, on_piece, cancelled):
        status = self.status() if self.status else ""
        note = status if status != self._noted else ""  # the history already says it
        parts = [UNHEARD_NOTE] * self._unheard + [text] + [note] * bool(note)
        new = [{"role": "user", "content": "\n\n".join(parts)}]
        base = self._base()
        before, self._before = self._before, ("", "", None)
        ran, refused = [], None  # the tools that ran this turn, and the app a remove_app was refused for
        reply, nudged, failure = "", False, None
        try:
            for _ in range(MAX_STEPS):
                if cancelled():
                    break
                choice = self._complete(base + new, AFTER_TOOL_TOKENS if new[-1]["role"] == "tool" else REPLY_TOKENS)["choices"][0]
                msg = choice["message"]
                calls = msg.get("tool_calls") or []
                if calls and self.tool_executor is None:
                    return None
                if calls:
                    new.append(msg)  # exactly as it came: the adapter matches it to the tokens it generated
                    for call in calls:
                        name, result, unconfirmed = self._run_tool(call, text, before, cancelled)
                        refused = unconfirmed or refused
                        if unconfirmed is None and name is not None:
                            ran.append((name, result))
                        new.append({"role": "tool", "tool_call_id": call.get("id", "call_0"), "content": json.dumps(result)})
                    continue
                reply = sanitize_inkling_text(msg.get("content") or "")
                if reply and not narrates_tool(reply, self.names):
                    # A reply cut by the token limit is kept as plain text: its tokens have no ending to reuse.
                    new.append(msg if choice.get("finish_reason") == "stop" else {"role": "assistant", "content": reply + " …"})
                    break
                # A call written out as text, or nothing at all: never spoken, never run and not kept. One more try.
                reply = ""
                if nudged:
                    break
                nudged = True
                new.append({"role": "user", "content": NUDGE_NOTE})
        except Exception as exc:
            failure = exc
        if new[-1].get("content") == NUDGE_NOTE:
            new.pop()  # unanswered
        said = new[-1]["role"] == "assistant" and not new[-1].get("tool_calls")
        busy = isinstance(failure, urllib.error.HTTPError) and failure.code == 429
        if failure is not None and not busy:
            self.log(f"[violet] Inkling turn error: {type(failure).__name__}: {failure}")
            if not self.local_only and not ran:
                return None  # Codex answers instead
        if not said and (failure is not None or not cancelled()):
            # No usable reply (the lane busy, slow or gone; unusable twice; still calling tools after
            # MAX_STEPS requests): a line that is true of what ran.
            if ran:
                reply = self._fallback(ran)
            elif failure is None:
                reply = FAILED_REPLY
            else:
                reply = BUSY_REPLY if busy else LOST_REPLY
            new.append({"role": "assistant", "content": reply})
            said = True
        if len(new) > 1:
            # What the model saw and did stays true, and (unless a reply was dropped) the prefix stays valid.
            self.history += new
            self._noted = status
            self._unheard = False
        spoken = 0
        for sentence in _SENTENCE_RE.split(reply) if said else ():
            if cancelled():
                break
            on_piece(sentence + " ")
            spoken += 1
        if not spoken:
            self._unheard = self._unheard or said  # in the history and never heard: the next turn says so
            return ""
        self._before = (text, reply, refused)
        return reply

    @staticmethod
    def _fallback(ran) -> str:
        """What to say when tools ran and the model then gave no reply: only what the last result supports."""
        name, result = ran[-1]
        if result.get("ok") is False or "error" in result:
            return TOOL_FAILED_REPLY
        if name == "build_app":
            return BUILD_STARTED_REPLY
        return TOOL_DONE_REPLY if name in ACTION_TOOLS else LOST_REPLY

    def _run_tool(self, call, text, before, cancelled):
        """One call from the model: (its name or None when it was not a real call, the result for the model,
        the app whose removal it asked for without the owner's yes or None)."""
        name = call["function"]["name"]
        args = call["function"].get("arguments") or {}
        if isinstance(args, str):
            try:
                args = json.loads(args)
            except ValueError:
                args = None
        if name not in self.names or not isinstance(args, dict):
            return None, {"ok": False, "error": "No such tool or arguments."}, None
        if cancelled():
            return None, {"ok": False, "error": "The owner interrupted before this ran."}, None
        if name == "remove_app" and not self._removal_confirmed(str(args.get("name", "")), text, before):
            return name, {"ok": False, "error": "Not removed: the owner has not confirmed. Ask them to confirm removing "
                                                 "this app, and call remove_app again only after they say yes."}, \
                " ".join(_words(str(args.get("name", "")))) or None
        try:
            return name, self.tool_executor(name, args), None
        except Exception as exc:
            return name, {"ok": False, "error": f"{type(exc).__name__}: {exc}"}, None

    @staticmethod
    def _removal_confirmed(name, text, before) -> bool:
        """The owner said yes just now, to a question about removing this very app in the turn before: either
        a remove_app for it was refused then (the model was told to ask), or the reply asked a question
        that names it, in a turn about removing."""
        said, asked, refused = before
        app = _words(name)
        if not app or not _agrees(text):
            return False
        if refused == " ".join(app):
            return True
        heard = _words(asked)
        return "?" in asked and all(w in heard for w in app) and bool(_REMOVAL_RE.search(said + " " + asked))

    def record(self, user: str, reply: str) -> None:
        """Something said outside a turn (a task announcement): the model should know it was said."""
        if self.ready.is_set():
            with self._lock:
                self.history.append({"role": "user", "content": user.strip()})
                self.history.append({"role": "assistant", "content": reply.strip()})
                self._before = ("", "", None)  # a yes now answers nothing asked before the announcement
