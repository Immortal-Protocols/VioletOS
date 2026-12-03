"""Violet's wrapper around nanoattention's inkling_adapter.py. Each request may say

  "reasoning_effort": "none" | "minimal" | "low" | "medium" | "high"   (default --effort, 'none')
  "prefill_text": true | false   (default: true when the effort is none and no tools are offered)

A prefilled prompt ends with `<|message_model|><|content_text|>`, so the model answers at
once with no thinking block; without it the model chooses (thinking, text, tool calls).
The effort line follows the system prompt in the checkpoint's template: changing the effort
within a conversation re-reads the turns after it. Thinking and control tokens never reach
`content`, and neither does a tool call the adapter did not accept (not offered, malformed
or cut short): such a turn has empty content and no tool_calls. With --exit-with-parent the
server stops when the process that started it goes away. Start it with
violet_rose/inkling_launch.py, which holds the flags.
"""
from __future__ import annotations

import os
import re
import signal
import sys
import threading
import time
from pathlib import Path

EFFORTS = ("none", "minimal", "low", "medium", "high")
MESSAGE = "<|message_model|>"
INVOKE = "<|content_invoke_tool_json|>"
PREFILL = MESSAGE + "<|content_text|>"
_THINK_BLOCK_RE = re.compile(r"<\|content_thinking\|>(.*?)(?:<\|end_message\|>|$)", re.DOTALL)
_CTRL_TAG_RE = re.compile(r"<\|[^|>]+\|>")


def sanitize(text: str) -> str:
    """The words to show or speak in the model's raw output: no thinking block (closed or cut
    short), no tool-call message (accepted calls are in tool_calls; a rejected or cut one is
    not speech), no control tokens."""
    said = [_THINK_BLOCK_RE.sub("", part) for part in (text or "").split(MESSAGE) if INVOKE not in part]
    return _CTRL_TAG_RE.sub("", "".join(said)).strip()


def request_options(payload, default_effort):
    """Take Violet's keys out of the request (the adapter rejects them): (effort, prefill or None)."""
    if not isinstance(payload, dict):
        return default_effort, None
    effort = payload.pop("reasoning_effort", None)
    prefill = payload.pop("prefill_text", None)
    if effort is not None and effort not in EFFORTS:
        raise ValueError("reasoning_effort must be one of " + ", ".join(EFFORTS))
    if prefill is not None and type(prefill) is not bool:
        raise ValueError("prefill_text must be true or false")
    return effort or default_effort, prefill


def install(adapter, default_effort):
    """Patch `adapter` (the imported inkling_adapter module) for per-request effort and prefill.

    The adapter runs prepare() (which renders the template) and execute() for one request at a
    time under its gate, so the request's choices live in `current` for that time.
    """
    backend = adapter.InklingBackend
    current = dict(prefill=None, prefilled=False)
    adapter.EFFORT = default_effort

    original_init = backend.__init__

    def init(self, *args, **kwargs):
        original_init(self, *args, **kwargs)
        render = self.tokenizer.apply_chat_template

        def apply_chat_template(messages, *a, **options):
            text = render(messages, *a, **options)
            wanted = current["prefill"]
            if wanted is None:
                wanted = options.get("reasoning_effort") == "none" and not options.get("tools")
            current["prefilled"] = bool(wanted and options.get("add_generation_prompt") and isinstance(text, str))
            return text + PREFILL if current["prefilled"] else text

        self.tokenizer.apply_chat_template = apply_chat_template

    backend.__init__ = init

    original_prepare = backend.prepare

    def prepare(self, payload):
        try:
            effort, current["prefill"] = request_options(payload, default_effort)
        except ValueError as error:
            raise adapter.AdapterError(str(error))
        adapter.EFFORT = effort
        current["prefilled"] = False
        try:
            plan = original_prepare(self, payload)
        finally:
            adapter.EFFORT = default_effort
            current["prefill"] = None
        plan["prefilled"] = current["prefilled"]
        return plan

    backend.prepare = prepare

    original_parse = adapter.base.parse_completion

    def parse_completion(text, *args, **kwargs):
        # A prefilled completion starts inside the text message the prompt opened.
        if current["prefilled"] and isinstance(text, str):
            text = PREFILL + text
        parsed = original_parse(text, *args, **kwargs)
        if not isinstance(text, str):
            return parsed
        # The adapter keeps no reasoning from a reply cut by the token limit.
        reasoning = parsed.get("reasoning_content") or "".join(_THINK_BLOCK_RE.findall(text)).strip()
        return dict(parsed, content=sanitize(text), reasoning_content=reasoning)

    adapter.base.parse_completion = parse_completion

    original_execute = backend.execute

    def execute(self, plan):
        current["prefilled"] = bool(plan.get("prefilled"))
        last = self.records[-1] if self.records else None
        result = original_execute(self, plan)
        record = self.records[-1] if self.records else None
        if current["prefilled"] and record is not None and record is not last:
            # The echoed turn is spliced back as these tokens: keep the prefix the KV cache holds.
            record["raw"] = PREFILL + record["raw"]
        return result

    backend.execute = execute


def exit_with_parent(parent: int) -> None:
    """Stop this server (as SIGTERM does) once `parent` is no longer its parent process: the
    Mac app that started it crashed or was force quit, and nothing else would free the model."""
    def watch():
        while os.getppid() == parent:
            time.sleep(1)
        os.kill(os.getpid(), signal.SIGTERM)
        time.sleep(60)  # the adapter closes its worker first; do not let a stuck one keep this alive
        os._exit(1)

    threading.Thread(target=watch, daemon=True).start()


def main() -> int:
    argv = list(sys.argv[1:])
    parent = os.getppid()
    with_parent = False
    nano_tools = os.environ.get("VIOLET_NANO_TOOLS")
    effort = os.environ.get("VIOLET_INKLING_EFFORT", "none")
    rest = []
    i = 0
    while i < len(argv):
        if argv[i] == "--nano-tools" and i + 1 < len(argv):
            nano_tools = argv[i + 1]
            i += 2
        elif argv[i] == "--effort" and i + 1 < len(argv):
            effort = argv[i + 1]
            i += 2
        elif argv[i] == "--exit-with-parent":
            with_parent = True
            i += 1
        else:
            rest.append(argv[i])
            i += 1
    if not nano_tools:
        raise SystemExit("Pass --nano-tools PATH/TO/nanoattention/tools or set VIOLET_NANO_TOOLS")
    if effort not in EFFORTS:
        raise SystemExit("--effort must be one of " + ", ".join(EFFORTS))
    sys.path.insert(0, str(Path(nano_tools).resolve()))
    import inkling_adapter  # type: ignore

    install(inkling_adapter, effort)
    if with_parent:
        exit_with_parent(parent)
    sys.argv = [sys.argv[0], *rest]
    return inkling_adapter.main() or 0


if __name__ == "__main__":
    sys.exit(main())
