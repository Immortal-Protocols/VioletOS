"""Rose's local conversation & tool-use engine powered by Inkling 2 Mini on nanoattention.

Replaces Qwen3.5-35B-A3B-4bit (`local_chat.py`) for normal conversation, and in
`local_only=True` mode handles ALL turns (conversation + VioletOS tools +
multimodal screen inspection) with zero Codex CLI / ChatGPT dependency.
"""
from __future__ import annotations

import base64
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
_TOOL_INTENT_RE = re.compile(
    r"\b("
    r"app|apps|build|make me|create|modify|edit|change my|update my|"
    r"open|launch|start|close|remove|delete|uninstall|list|installed|"
    r"share|publish|github|search|find|"
    r"screen|display|look at|what'?s on|what is on|showing|read the|"
    r"stopwatch|settings|music|timer|calculator|counter|weather|tracker"
    r")\b",
    re.IGNORECASE,
)


# Direct commands have enough information to submit the original request unchanged.
# Keep questions about building, quoted instructions, and conditional requests conversational.
_BUILD_COMMAND = re.compile(
    r"^(?:(?:can|could|would) you )?(?:please )?(?:build|make|create) "
    r"(?:me )?(?:a|an) [^?.!]*?\b(?:app|game)\b(?: for me)?[.!?]*$", re.I,
)


def needs_tools(text: str, history: list[dict] | None = None) -> bool:
    """Fast intent check: pure conversation skips tool schemas so nano_server force-prefills
    `<|message_model|><|content_text|>` (zero thinking tokens, ~300-480ms warm turns)."""
    if _TOOL_INTENT_RE.search(text or ""):
        return True
    # Short confirmations ("yes", "go ahead", "do it") right after assistant asked to confirm a tool action
    if history and len(history) >= 1 and history[-1].get("role") == "assistant":
        prev = (history[-1].get("content") or "").lower()
        if any(k in prev for k in ("remove", "delete", "sure you want", "publish", "share", "build")):
            if re.search(r"\b(yes|yeah|yep|sure|go ahead|do it|confirm|ok|okay)\b", (text or "").lower()):
                return True
    return False


def sanitize_inkling_text(text: str) -> str:
    """Strip any leaked Inkling `<|content_thinking|>...` blocks or `<|...|>` control tokens."""
    if not text:
        return ""
    cleaned = _THINK_BLOCK_RE.sub("", text)
    cleaned = _CTRL_TAG_RE.sub("", cleaned)
    return cleaned.strip()


class _StreamSanitizer:
    """Incrementally strips `<|content_thinking|>...` and `<|...|>` tokens from SSE deltas."""

    def __init__(self, emit: Callable[[str], None]):
        self._emit = emit
        self._buf = ""
        self._in_thinking = False
        self._emitted_text = False
        self._done = False

    def feed(self, chunk: str) -> None:
        if not chunk or self._done:
            return
        self._buf += chunk
        while self._buf and not self._done:
            if self._in_thinking:
                end = self._buf.find("<|end_message|>")
                if end != -1:
                    self._buf = self._buf[end + len("<|end_message|>"):]
                    self._in_thinking = False
                    continue
                keep = self._buf[-15:]
                self._buf = keep if "<" in keep else ""
                return
            tag_start = self._buf.find("<|")
            if tag_start == -1:
                if self._buf.endswith("<"):
                    safe, self._buf = self._buf[:-1], "<"
                else:
                    safe, self._buf = self._buf, ""
                if safe:
                    self._emitted_text = True
                    self._emit(safe)
                return
            if tag_start > 0:
                self._emitted_text = True
                self._emit(self._buf[:tag_start])
                self._buf = self._buf[tag_start:]
            tag_end = self._buf.find("|>")
            if tag_end == -1:
                return
            tag = self._buf[:tag_end + 2]
            self._buf = self._buf[tag_end + 2:]
            if tag == "<|content_thinking|>":
                self._in_thinking = True
            elif tag == "<|end_message|>" and self._emitted_text:
                # End of the model's visible text turn: ignore any trailing duplicate block
                self._done = True
                self._buf = ""
                return

    def flush(self) -> None:
        if not self._done and not self._in_thinking and self._buf and not self._buf.startswith("<|"):
            self._emit(self._buf)
        self._buf = ""

DEFAULT_PORT = int(os.environ.get("VIOLET_NANO_PORT", "8080"))
DEFAULT_MODEL = os.environ.get("VIOLET_NANO_MODEL", "flint")
MAX_HISTORY_TURNS = 24

VIOLET_LOCAL_TOOLS = [
    {"type": "function", "function": {
        "name": "find_apps",
        "description": "Search GitHub for public VioletOS apps tagged with violetos.",
        "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]},
    }},
    {"type": "function", "function": {
        "name": "build_app",
        "description": "Build a new app for the owner's VioletOS phone, or modify an existing one.",
        "parameters": {"type": "object", "properties": {"request": {"type": "string"}}, "required": ["request"]},
    }},
    {"type": "function", "function": {
        "name": "open_app",
        "description": "Open an installed app on the VioletOS phone.",
        "parameters": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]},
    }},
    {"type": "function", "function": {
        "name": "list_apps",
        "description": "List apps installed on the VioletOS phone.",
        "parameters": {"type": "object", "properties": {}},
    }},
    {"type": "function", "function": {
        "name": "remove_app",
        "description": "Remove an installed app after the owner explicitly confirmed removal.",
        "parameters": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]},
    }},
    {"type": "function", "function": {
        "name": "share_app",
        "description": "Publish a built app to GitHub when the owner asks to share it.",
        "parameters": {"type": "object", "properties": {
            "name": {"type": "string"},
            "description": {"type": "string"},
        }, "required": ["name"]},
    }},
    {"type": "function", "function": {
        "name": "look_at_screen",
        "description": "Capture and inspect the current phone screen.",
        "parameters": {"type": "object", "properties": {}},
    }},
]


def _chat_completion(port: int, payload: dict, timeout: float = 60.0) -> dict:
    url = f"http://127.0.0.1:{port}/v1/chat/completions"
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode(),
        headers={"Content-Type": "application/json", "Authorization": "Bearer local"},
    )
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(req, timeout=timeout) as r:
        return json.load(r)


def _chat_stream(port: int, payload: dict, on_delta: Callable[[str], None], cancelled: Callable[[], bool],
                 timeout: float = 60.0) -> tuple[str, list[dict]]:
    """Stream SSE deltas from nanoattention for minimum time-to-first-spoken-word."""
    url = f"http://127.0.0.1:{port}/v1/chat/completions"
    stream_payload = dict(payload, stream=True)
    req = urllib.request.Request(
        url,
        data=json.dumps(stream_payload).encode(),
        headers={"Content-Type": "application/json", "Authorization": "Bearer local"},
    )
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    full = []
    tool_calls: dict[int, dict] = {}
    sanitizer = _StreamSanitizer(lambda s: (full.append(s), on_delta(s)))
    with opener.open(req, timeout=timeout) as r:
        for raw_line in r:
            if cancelled():
                break
            line = raw_line.decode("utf-8", errors="ignore").strip()
            if not line.startswith("data:"):
                continue
            data = line[5:].strip()
            if data == "[DONE]":
                break
            try:
                chunk = json.loads(data)
            except ValueError:
                continue
            delta = (chunk.get("choices") or [{}])[0].get("delta") or {}
            text_part = delta.get("content")
            if text_part:
                sanitizer.feed(text_part)
            for tc in delta.get("tool_calls") or []:
                idx = tc.get("index", 0)
                cur = tool_calls.setdefault(idx, {"id": tc.get("id", f"call_{idx}"), "type": "function",
                                                  "function": {"name": "", "arguments": ""}})
                fn = tc.get("function") or {}
                if fn.get("name"):
                    cur["function"]["name"] += fn["name"]
                if fn.get("arguments"):
                    cur["function"]["arguments"] += fn["arguments"]
    sanitizer.flush()
    ordered_tools = [tool_calls[k] for k in sorted(tool_calls)]
    return sanitize_inkling_text("".join(full)), ordered_tools


class LocalInklingChat:
    """Drop-in replacement for LocalChat (Qwen) using Inkling 2 Mini on nanoattention.

    Implements the same `.ready`, `.start()`, `.turn(text, on_piece, cancelled)`,
    and `.record(user, reply)` interface used by `VioletConductor`, plus optional
    full local tool execution when `local_only=True`.
    """

    def __init__(
        self,
        system: Callable[[], str],
        *,
        port: int = DEFAULT_PORT,
        model: str = DEFAULT_MODEL,
        local_only: bool = False,
        tool_executor: Callable[[str, dict], dict] | None = None,
        log: Callable[[str], None] = print,
    ):
        self.system = system
        self.port = port
        self.model = model
        self.local_only = local_only
        self.tool_executor = tool_executor
        self.log = log
        self.ready = threading.Event()
        self.failed: str | None = None
        self.history: list[dict] = []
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

    def _probe(self) -> None:
        t0 = time.monotonic()
        for _ in range(90):
            try:
                _chat_completion(self.port, {
                    "model": self.model,
                    "messages": [{"role": "user", "content": "Say ok."}],
                    "temperature": 0.0,
                    "max_tokens": 8,
                }, timeout=15.0)
                self.ready.set()
                mode = "local-only" if self.local_only else "chat"
                self.log(f"[violet] Inkling 2 Mini ({mode}) ready on 127.0.0.1:{self.port} in {time.monotonic() - t0:.1f}s")
                return
            except Exception as exc:
                self.failed = f"{type(exc).__name__}: {exc}"
                time.sleep(1.0)
        self.log(f"[violet] Inkling 2 Mini unavailable on port {self.port} ({self.failed})")

    def _trim(self) -> None:
        if len(self.history) > MAX_HISTORY_TURNS * 2:
            self.history = self.history[-MAX_HISTORY_TURNS * 2:]

    def turn(self, text: str, on_piece: Callable[[str], None], cancelled: Callable[[], bool], *, force_local=False) -> str | None:
        """Handle one user turn on Inkling 2 Mini.

        Returns None only when `local_only=False` and the model requests a tool that
        should be escalated to Codex; otherwise returns the spoken reply after
        streaming it to `on_piece`.
        """
        if not self.ready.is_set():
            return None
        with self._lock:
            if self.local_only and self.tool_executor and _BUILD_COMMAND.fullmatch(text.strip()):
                result = self.tool_executor("build_app", {"request": text.strip()})
                if result.get("ok") and result.get("task_id") is not None:
                    reply = f"Your build request is with the builder. Task {result['task_id']}."
                else:
                    reply = "I couldn't submit the build request."
                self.history.extend([{"role": "user", "content": text}, {"role": "assistant", "content": reply}])
                self._trim()
                if not cancelled():
                    on_piece(reply)
                return reply
            sys_prompt = self.system()
            messages = [{"role": "system", "content": sys_prompt}, *self.history, {"role": "user", "content": text.strip()}]
            use_tools = (self.local_only or self.tool_executor is not None) and needs_tools(text, self.history)
            tools = VIOLET_LOCAL_TOOLS if use_tools else None

            for _step in range(4):
                if cancelled():
                    return ""
                payload = {
                    "model": self.model,
                    "messages": messages,
                    "temperature": 0.0,
                    "max_tokens": 96 if not tools else 256,
                }
                if tools:
                    payload["tools"] = tools
                try:
                    if not tools:
                        # Pure conversation-only fast path: stream directly into TTS!
                        content, tool_calls = _chat_stream(self.port, payload, on_piece, cancelled, timeout=45.0)
                        msg = {"role": "assistant", "content": content}
                    else:
                        body = _chat_completion(self.port, payload, timeout=45.0)
                        msg = body["choices"][0]["message"]
                        tool_calls = msg.get("tool_calls") or []
                        content = sanitize_inkling_text(msg.get("content") or "")
                        if not tool_calls and not content and not cancelled():
                            # Model got truncated inside thinking on a tool turn: retry once on
                            # the fast zero-think chat path so the user always gets a clean reply.
                            fast_payload = {
                                "model": self.model,
                                "messages": messages,
                                "temperature": 0.0,
                                "max_tokens": 96,
                            }
                            content, tool_calls = _chat_stream(self.port, fast_payload, on_piece, cancelled, timeout=45.0)
                            msg = {"role": "assistant", "content": content}
                        elif not tool_calls and re.search(r'\{\s*"name"\s*:', content):
                            content = "I couldn’t send that action to the tool."
                            if not cancelled():
                                on_piece(content)
                        elif not tool_calls and content and not cancelled():
                            for piece in _chunk_speech(content):
                                if cancelled():
                                    break
                                on_piece(piece)
                except urllib.error.HTTPError as exc:
                    if exc.code == 429 and self.local_only:
                        if cancelled():
                            return ""
                        reply = "The local model is busy. Try speaking again in a moment."
                        on_piece(reply)
                        return reply
                    self.log(f"[violet] Inkling turn error: {exc}")
                    return None
                except Exception as exc:
                    self.log(f"[violet] Inkling turn error: {exc}")
                    return None

                if tool_calls:
                    if not self.local_only or self.tool_executor is None:
                        # Escalate tool-using turn to Codex in hybrid mode
                        return None
                    messages.append(msg)
                    for tc in tool_calls:
                        fn = tc["function"]["name"]
                        try:
                            args = json.loads(tc["function"].get("arguments") or "{}")
                        except ValueError:
                            args = {}
                        result = self.tool_executor(fn, args)
                        # Support multimodal screen capture returned as png_bytes
                        if fn == "look_at_screen" and isinstance(result, dict) and result.get("png_b64"):
                            messages.append({
                                "role": "tool",
                                "tool_call_id": tc.get("id", "call_0"),
                                "name": fn,
                                "content": json.dumps({k: v for k, v in result.items() if k != "png_b64"}),
                            })
                            messages.append({
                                "role": "user",
                                "content": [
                                    {"type": "text", "text": "Here is the current phone screen. Answer concisely in 1-2 spoken sentences."},
                                    {"type": "image_url", "image_url": {"url": f"data:image/png;base64,{result['png_b64']}", "detail": "low"}},
                                ],
                            })
                        else:
                            messages.append({
                                "role": "tool",
                                "tool_call_id": tc.get("id", "call_0"),
                                "name": fn,
                                "content": json.dumps(result),
                            })
                    continue

                if cancelled():
                    return ""
                self.history.append({"role": "user", "content": text.strip()})
                self.history.append({"role": "assistant", "content": content})
                self._trim()
                return content
            return ""

    def record(self, user: str, reply: str) -> None:
        if self.ready.is_set():
            with self._lock:
                self.history.append({"role": "user", "content": user.strip()})
                self.history.append({"role": "assistant", "content": reply.strip()})
                self._trim()


def _chunk_speech(text: str):
    """Yield small chunks so Rose's SpeechSplitter can start TTS immediately."""
    words = text.split(" ")
    for i, w in enumerate(words):
        yield w + (" " if i + 1 < len(words) else "")
