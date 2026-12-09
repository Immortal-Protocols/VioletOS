"""Violet wrapper around nanoattention's inkling_adapter.py adding configurable --effort
(default 'none' for <10s app builds and low-latency voice) and per-request reasoning_effort."""
from __future__ import annotations

import json
import os
import sys
from pathlib import Path


def _is_quantized_checkpoint(checkpoint) -> bool:
    try:
        config = json.loads((Path(checkpoint) / "config.json").read_text())
    except Exception:
        return False
    return bool(config.get("quantization") or config.get("quantization_config"))


def main() -> int:
    # Extract --nano-tools PATH and --effort LEVEL before delegating to inkling_adapter.main()
    argv = list(sys.argv[1:])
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
        else:
            rest.append(argv[i])
            i += 1
    if not nano_tools:
        raise SystemExit("Pass --nano-tools PATH/TO/nanoattention/tools or set VIOLET_NANO_TOOLS")
    sys.path.insert(0, str(Path(nano_tools).resolve()))
    import inkling_adapter  # type: ignore

    inkling_adapter.EFFORT = effort

    orig_native_command = inkling_adapter.native_command

    def patched_native_command(binary, checkpoint, context, **kwargs):
        command = orig_native_command(binary, checkpoint, context, **kwargs)
        if _is_quantized_checkpoint(checkpoint):
            has_override = any(
                arg.startswith("bf16_linear_tile=")
                for i, arg in enumerate(command)
                if i > 0 and command[i - 1] == "--knob"
            )
            if not has_override:
                command = [*command, "--knob", "bf16_linear_tile=false"]
        return command

    inkling_adapter.native_command = patched_native_command

    # When EFFORT == "none" and no tools are declared (pure chat or single-shot codegen),
    # force-prefill `<|message_model|><|content_text|>` so Inkling skips `<|content_thinking|>`
    # completely — cutting conversation-only latency to ~300-500ms and preventing thinking loops.
    orig_init = inkling_adapter.InklingBackend.__init__

    def patched_init(self, *a, **kw):
        orig_init(self, *a, **kw)
        orig_apply = self.tokenizer.apply_chat_template

        def fast_apply(rendered, *ta, **tkw):
            text = orig_apply(rendered, *ta, **tkw)
            if (
                inkling_adapter.EFFORT == "none"
                and tkw.get("add_generation_prompt")
                and not tkw.get("tools")
                and isinstance(text, str)
                and not text.endswith("<|content_text|>")
            ):
                text = text + "<|message_model|><|content_text|>"
            return text

        self.tokenizer.apply_chat_template = fast_apply

    inkling_adapter.InklingBackend.__init__ = patched_init

    # When we prefilled `<|message_model|><|content_text|>`, the model's completion starts
    # directly with the text content and ends at `<|end_message|>`; normalize it for the parser.
    # Also ensure truncated or escaped `<|content_thinking|>` blocks NEVER leak into `content`.
    import re

    _THINK_BLOCK_RE = re.compile(r"<\|content_thinking\|>.*?(?:<\|end_message\|>|$)", re.DOTALL)
    _CTRL_TAG_RE = re.compile(r"<\|[^|>]+\|>")

    def _sanitize_content(text: str) -> str:
        if not text:
            return ""
        cleaned = _THINK_BLOCK_RE.sub("", text)
        cleaned = _CTRL_TAG_RE.sub("", cleaned)
        return cleaned.strip()

    orig_parse = inkling_adapter.base.parse_completion

    def patched_parse(raw_text, *pa, **pkw):
        text_in = raw_text
        if isinstance(text_in, str):
            # If the model started directly with text (prefilled) and then tried to open a
            # thinking block after `<|end_message|>`, keep the prefilled text prefix intact.
            if not text_in.startswith("<|message_model|>"):
                text_in = "<|message_model|><|content_text|>" + text_in
        parsed = orig_parse(text_in, *pa, **pkw)
        # Guarantee zero thinking traces or Inkling control tokens ever leak into visible content.
        if isinstance(parsed, tuple) and len(parsed) >= 1 and isinstance(parsed[0], str):
            sanitized = _sanitize_content(parsed[0])
            parsed = (sanitized, *parsed[1:])
        elif isinstance(parsed, dict) and isinstance(parsed.get("content"), str):
            parsed = dict(parsed, content=_sanitize_content(parsed["content"]))
        elif hasattr(parsed, "content") and isinstance(parsed.content, str):
            parsed.content = _sanitize_content(parsed.content)
        return parsed

    inkling_adapter.base.parse_completion = patched_parse

    # Allow per-request override via `"reasoning_effort": "none"|"minimal"|"low"|"medium"`
    # and keep KV prefix cache aligned when `<|message_model|><|content_text|>` was prefilled.
    orig_execute = inkling_adapter.InklingBackend.execute

    def patched_execute(self, payload):
        req_effort = payload.pop("reasoning_effort", None)
        prev = inkling_adapter.EFFORT
        if isinstance(req_effort, str) and req_effort in ("none", "minimal", "low", "medium", "high"):
            inkling_adapter.EFFORT = req_effort
        prefilled = inkling_adapter.EFFORT == "none" and not payload.get("tools")
        before = len(getattr(self, "records", ()))
        try:
            result = orig_execute(self, payload)
            if prefilled and hasattr(self, "records") and len(self.records) > before:
                rec = self.records[-1]
                raw = rec.get("raw", "")
                if isinstance(raw, str) and not raw.startswith("<|message_model|>"):
                    rec["raw"] = "<|message_model|><|content_text|>" + raw
            return result
        finally:
            inkling_adapter.EFFORT = prev

    inkling_adapter.InklingBackend.execute = patched_execute
    sys.argv = [sys.argv[0], *rest]
    return inkling_adapter.main() or 0


if __name__ == "__main__":
    sys.exit(main())
