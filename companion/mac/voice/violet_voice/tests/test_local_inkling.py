"""Unit tests verifying Inkling thinking traces and control tokens never leak into speech/UI."""
from __future__ import annotations

import json
import sys
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Barrier
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from violet_voice.codex_conductor import CodexConductor, Session
from violet_voice.conductor import VioletConductor
from violet_voice.local_inkling import (
    InklingUnavailable, LocalInklingChat, _ChatRoute, _StreamSanitizer, needs_tools, sanitize_inkling_text,
)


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


class TestLocalChatAvailability(unittest.TestCase):
    def test_explicit_app_retry_confirms_only_a_submitted_build(self):
        request = "Dice roller for D20, D10, D6 and D4"
        tool = Mock(return_value={"ok": True, "task_id": 1})
        chat = LocalInklingChat(lambda: "", local_only=True, tool_executor=tool)
        chat.ready.set()
        spoken = []
        with patch("violet_voice.local_inkling._chat_completion") as complete:
            complete.return_value = {"choices": [{"message": {"content": "Trying again now."}}]}
            reply = chat.turn("Okay, can you try that dice rolling app again, please?", spoken.append, lambda: False)
            self.assertIn("couldn’t queue", reply)
            self.assertEqual(spoken, [reply])
            tool.assert_not_called()
            self.assertEqual(complete.call_args.args[1]["tool_choice"]["function"]["name"], "build_app")
            complete.return_value = {"choices": [{"message": {"tool_calls": [{
                "function": {"name": "build_app", "arguments": json.dumps({"request": request})}
            }]}}]}
            self.assertEqual(chat.turn("Retry the dice roller app.", spoken.append, lambda: False),
                             "I queued the build.")
            tool.assert_called_once_with("build_app", {"request": request})
            tool.return_value = {"ok": False, "message": "A build is already running."}
            self.assertEqual(chat.turn("Retry the dice roller app.", spoken.append, lambda: False),
                             "A build is already running.")
        with patch("violet_voice.local_inkling._chat_completion") as complete:
            complete.return_value = {"choices": [{"message": {"content": "The build failed."}}]}
            chat.turn("Why did the retry of the app fail?", spoken.append, lambda: False)
            self.assertNotIn("tool_choice", complete.call_args.args[1])

    def test_startup_requires_a_chat_response(self):
        chat = LocalInklingChat(lambda: "", log=Mock())
        with patch("violet_voice.local_inkling._chat_completion", side_effect=ConnectionRefusedError):
            with self.assertRaises(InklingUnavailable):
                chat.start()
        self.assertFalse(chat.ready.is_set())

        with patch("violet_voice.local_inkling._chat_completion",
                   return_value={"choices": [{"message": {"content": "ok"}}]}):
            chat.start()
        self.assertTrue(chat.ready.is_set())

        with patch("violet_voice.local_inkling._chat_completion", return_value={}):
            with self.assertRaises(InklingUnavailable):
                chat.start()
        self.assertFalse(chat.ready.is_set())

    def test_startup_retries_once_after_native_worker_failure(self):
        chat = LocalInklingChat(lambda: "", log=Mock())
        failure = HTTPError("http://127.0.0.1", 502, "Bad Gateway", None, None)
        reply = {"choices": [{"message": {"content": "ok"}}]}
        with patch("violet_voice.local_inkling._chat_completion", side_effect=[failure, reply]) as complete:
            chat.start()
        self.assertTrue(chat.ready.is_set())
        self.assertEqual(complete.call_count, 2)

    def test_only_the_reply_is_spoken_with_a_chat_route(self):
        spoken = []
        route = _ChatRoute(spoken.append)
        for piece in ("Ro", "ute: ch", "at", "\n", "Hello"):
            route.feed(piece)
        route.finish()
        self.assertEqual(route.route, "chat")
        self.assertEqual("".join(spoken), "Hello")

    def test_a_codex_route_speaks_nothing(self):
        spoken = []
        route = _ChatRoute(spoken.append)
        for piece in ("Route:", " codex", "\n", "Do not speak this."):
            route.feed(piece)
        route.finish()
        self.assertEqual(route.route, "codex")
        self.assertEqual(spoken, [])

    def test_empty_reply_retries_locally_with_more_tokens(self):
        spoken, limits = [], []
        chat = LocalInklingChat(lambda: "")
        chat.ready.set()

        def stream(_port, payload, on_piece, _cancelled, **_kwargs):
            limits.append(payload["max_tokens"])
            response = "Route: chat" if len(limits) == 1 else "Route: chat\nHere is a joke."
            on_piece(response)
            return response, []

        with patch("violet_voice.local_inkling._chat_stream", side_effect=stream):
            reply = chat.turn("Tell me a joke.", spoken.append, lambda: False)
        self.assertEqual(limits, [256, 512])
        self.assertEqual(reply, "Here is a joke.")
        self.assertEqual(spoken, ["Here is a joke."])
        self.assertEqual(len(chat.history), 2)

    def test_empty_retry_shows_an_error_without_calling_codex(self):
        conductor = VioletConductor(phone=Mock(), bus=Mock(), speaker=None,
                                   transcripts=Mock(), client_factory=Mock())
        session = Session("conversation")
        conductor.sessions["conversation"] = session
        conductor.local = LocalInklingChat(lambda: "")
        conductor.local.ready.set()

        with patch.object(CodexConductor, "_submit") as cloud_submit, \
             patch("violet_voice.local_inkling._chat_stream", return_value=("", [])) as stream:
            conductor._submit(session, "Tell me a joke.")
            self.assertEqual(stream.call_count, 2)
            cloud_submit.assert_not_called()
        self.assertEqual(conductor.local.history, [])
        conductor.bus.emit.assert_any_call("assistant_turn", id=session.rid,
                                            text="Inkling couldn’t finish that reply. Please try again.",
                                            interrupted=False)

    def test_inkling_connection_failure_does_not_submit_to_codex(self):
        conductor = VioletConductor(phone=Mock(), bus=Mock(), speaker=None,
                                   transcripts=Mock(), client_factory=Mock())
        session = Session("conversation")
        conductor.sessions["conversation"] = session
        chat = LocalInklingChat(lambda: "")
        conductor.local = chat

        with patch.object(CodexConductor, "_submit") as cloud_submit:
            conductor._submit(session, "Hello")
            conductor.bus.emit.assert_called_with("inkling_unavailable")

            chat.ready.set()
            with patch("violet_voice.local_inkling._chat_stream", side_effect=ConnectionRefusedError):
                conductor._submit(session, "Hello again")
            conductor.bus.emit.assert_called_with("inkling_unavailable")
            self.assertFalse(chat.ready.is_set())
            cloud_submit.assert_not_called()


class TestBuildTaskIsolation(unittest.TestCase):
    def setUp(self):
        self.agent = VioletConductor(phone=Mock(), bus=Mock(), speaker=None,
                                     transcripts=Mock(), client_factory=Mock())
        self.agent.bridge = Mock()

    def tool(self, name, **arguments):
        return self.agent._conversation_tool(name, arguments)[0]

    def test_new_build_does_not_steer_an_active_build(self):
        first = self.tool("build_app", request="Build a music app")
        second = self.tool("build_app", request="Build a video app")
        self.assertEqual(second["reason"], "build_busy")
        self.assertEqual(second["active_task_id"], first["task_id"])
        self.assertNotIn("task_id", second)
        self.agent.bridge.send.assert_called_once_with("build", task=first["task_id"], request="Build a music app")
        self.assertEqual(self.agent.tasks[first["task_id"]].updates, [])

    def test_simultaneous_new_requests_start_only_one_build(self):
        ready = Barrier(2, timeout=5)

        def request(goal):
            ready.wait()
            return self.tool("build_app", request=goal)

        with ThreadPoolExecutor(max_workers=2) as workers:
            results = list(workers.map(request, ("Build a music app", "Build a video app")))
        started, busy = sorted(results, key=lambda result: not result["ok"])
        self.assertTrue(started["ok"])
        self.assertEqual(busy["reason"], "build_busy")
        self.assertEqual(busy["active_task_id"], started["task_id"])
        self.assertEqual(self.agent.bridge.send.call_count, 1)
        self.assertEqual(len(self.agent.tasks), 1)

    def test_only_an_explicit_update_reaches_the_running_build(self):
        first = self.tool("build_app", request="Build a music app")
        task_id = first["task_id"]
        result = self.tool("update_task", task_id=task_id, instruction="Add a shuffle button")
        self.assertEqual(result["task_id"], task_id)
        self.agent.bridge.send.assert_called_with("build_update", task=task_id, instruction="Add a shuffle button")

    def test_update_of_finished_build_does_not_create_a_new_build(self):
        first = self.tool("build_app", request="Build a music app")
        self.agent.build_done(first["task_id"], "done", "Installed")
        self.agent.bridge.reset_mock()
        result = self.tool("update_task", task_id=first["task_id"], instruction="Add a shuffle button")
        self.assertEqual(result["reason"], "build_finished")
        self.assertEqual(result["task_id"], first["task_id"])
        self.agent.bridge.send.assert_not_called()

        revision = self.tool("build_app", request="Add a shuffle button to the music app")
        self.assertNotEqual(revision["task_id"], first["task_id"])
        self.agent.bridge.send.assert_called_once_with("build", task=revision["task_id"],
                                                      request="Add a shuffle button to the music app")


class TestTextNormAndLocalUpdates(unittest.TestCase):
    def test_speakable_strips_chariot_and_github_urls(self):
        from violet_voice.textnorm import speakable

        url = "https://af5e6395ec133947d0faa3e4dcbe1b6418725f119.apps.chariots.sh"
        out = speakable(f"Published backend revision 1 at {url}. Installed Tally.")
        self.assertNotIn("https", out.lower())
        self.assertNotIn("chariots", out.lower())
        self.assertNotIn("133947", out)
        self.assertEqual(out, "Published backend revision one. Installed Tally.")

        gh = speakable("Shared at https://github.com/owner/app.")
        self.assertEqual(gh, "Shared.")

        md = speakable("Check [the site](https://example.com) at 6:30 PM.")
        self.assertEqual(md, "Check the site at six thirty P M.")

    def test_find_existing_app_loads_workspace_code_and_caps(self):
        import tempfile
        from pathlib import Path

        mac_root = Path(__file__).resolve().parents[3]
        if str(mac_root) not in sys.path:
            sys.path.insert(0, str(mac_root))
        from violet_builder.harness import find_existing_app

        with tempfile.TemporaryDirectory() as tmp:
            ws = Path(tmp)
            app = ws / "python" / "scorekeep"
            app.mkdir(parents=True)
            (app / "app.txt").write_text("Score Keeper\n")
            (app / "main.py").write_text("print('v1')\n")
            (app / "manifest.txt").write_text("caps: net audio-out\n")

            found = find_existing_app(ws, "Update my Score Keeper app to add a reset button")
            self.assertIsNotNone(found)
            self.assertEqual(found["name"], "scorekeep")
            self.assertEqual(found["title"], "Score Keeper")
            self.assertEqual(found["lang"], "python")
            self.assertEqual(found["caps"], ["net", "audio-out"])
            self.assertIn("print('v1')", found["code"])

            self.assertIsNone(find_existing_app(ws, "Make me a weather app"))


if __name__ == "__main__":
    unittest.main()
