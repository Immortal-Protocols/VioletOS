"""Unit tests verifying Inkling thinking traces and control tokens never leak into speech/UI."""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from violet_voice.local_inkling import _StreamSanitizer, needs_tools, sanitize_inkling_text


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
            "<|end_",
            "message|><|message_model|><|con",
            "tent_thinking|>Secret internal reasoning about VioletOS phone",
            "<|end_mes",
            "sage|><|message_model|><|content_text|>",
            "Hey! ",
            "What's on ",
            "your mind?",
            "<|end_message|>",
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

    def test_needs_tools_fast_chat_routing(self):
        self.assertFalse(needs_tools("Hey there."))
        self.assertFalse(needs_tools("I wanna rename you. Can I rename you to my dude?"))
        self.assertFalse(needs_tools("What is 12 times 9?"))
        self.assertTrue(needs_tools("Make me a simple tip calculator app."))
        self.assertTrue(needs_tools("Open settings on my phone."))
        self.assertTrue(needs_tools("What's on my screen right now?"))
        self.assertTrue(
            needs_tools("Yes, go ahead.", [{"role": "assistant", "content": "Are you sure you want to remove counter?"}])
        )


if __name__ == "__main__":
    unittest.main()
