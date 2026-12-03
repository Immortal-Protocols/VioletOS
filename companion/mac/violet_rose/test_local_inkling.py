"""Unit tests verifying Inkling thinking traces and control tokens never leak into speech/UI."""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from violet_rose.local_inkling import _StreamSanitizer, sanitize_inkling_text


class TestLocalInklingSanitizer(unittest.TestCase):
    def test_strips_escaped_thinking_leak(self):
        raw = (
            "<|end_message|><|message_model|><|content_thinking|>"
            "The user wants to rename me. The system prompt says I'm Violet."
        )
        self.assertEqual(sanitize_inkling_text(raw), "")

    def test_strips_truncated_thinking_block(self):
        raw = (
            "<|message_model|><|content_thinking|>"
            "The user wants to rename me to my dude..."
        )
        self.assertEqual(sanitize_inkling_text(raw), "")

    def test_preserves_text_after_thinking_block(self):
        raw = (
            "<|message_model|><|content_thinking|>User wants a rename.<|end_message|>"
            "<|message_model|><|content_text|>Sure, you can rename me in the top bar!<|end_message|>"
            "<|content_model_end_sampling|>"
        )
        self.assertEqual(sanitize_inkling_text(raw), "Sure, you can rename me in the top bar!")

    def test_stream_sanitizer_split_chunks(self):
        out: list[str] = []
        s = _StreamSanitizer(out.append)
        chunks = [
            "<|end_", "message|><|message_model|><|con",
            "tent_thinking|>Secret internal reasoning about VioletOS phone",
            "<|end_mes", "sage|><|message_model|><|content_text|>",
            "Hey! ", "What's on ", "your mind?", "<|end_message|>",
        ]
        for c in chunks:
            s.feed(c)
        s.flush()
        self.assertEqual("".join(out), "Hey! What's on your mind?")

    def test_stream_sanitizer_truncated_thinking_emits_nothing(self):
        out: list[str] = []
        s = _StreamSanitizer(out.append)
        for c in ["<|message_model|><|content_thinking|>", "The user wants to rename me", " to my dude"]:
            s.feed(c)
        s.flush()
        self.assertEqual("".join(out), "")


if __name__ == "__main__":
    unittest.main()
