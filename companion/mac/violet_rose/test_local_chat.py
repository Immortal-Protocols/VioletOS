"""Local chat in front of Rose's Codex conversation, with a fake local model and a fake Codex (no GPU, no network):
    build/rose-env/bin/python companion/mac/violet_rose/test_local_chat.py"""
import os
import sys
import tempfile
import threading
import time
from pathlib import Path
import unittest
from unittest.mock import patch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "roseos", "prototypes", "voice-phone-demo"))
sys.path.insert(0, os.path.join(HERE, ".."))

from rose.bus import Bus  # noqa: E402
from rose.tests.test_codex import FakeCodex, FakeSpeaker  # noqa: E402
from rose.transcripts import Transcripts  # noqa: E402
from violet_rose.conductor import LocalHarnessConductor, LocalVioletConductor, VioletConductor, github_search  # noqa: E402
from violet_rose.local_chat import route_of  # noqa: E402
from violet_rose.local_harness import prompt_messages, tool_arguments, tools_for_template  # noqa: E402


def wait(cond, timeout=3.0):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if cond():
            return True
        time.sleep(0.01)
    return False


class FakeLocal:
    """LocalChat's interface: answers chat turns in pieces, hands the rest to Codex."""

    def __init__(self, replies):
        self.replies, self.recorded = replies, []
        self.forced = []
        self.ready = threading.Event()
        self.ready.set()

    def start(self, *, wait=False):
        self.ready.set()

    def turn(self, text, on_piece, cancelled, *, force_local=False):
        if force_local:
            self.forced.append(text)
        reply = self.replies.get(text)
        if reply is None:
            return None
        for word in reply.split(" "):
            if cancelled():
                break
            on_piece(word + " ")
        return reply

    def record(self, user, reply):
        self.recorded.append((user, reply))


class LocalChatTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.store = Transcripts(self.tmp.name)
        self.bus = Bus()
        self.events = []
        self.bus.subscribe(self.events.append)
        self.speaker = FakeSpeaker()
        self.engine = VioletConductor(None, self.bus, self.speaker, self.store, client_factory=FakeCodex)
        self.engine.local = FakeLocal({"How was your evening?": "Lovely, thanks. How was yours?"})
        self.engine.start()

    def tearDown(self):
        self.engine.stop()
        self.store.close()
        self.tmp.cleanup()

    def submits(self):
        return [p["text"] for op, _, p in self.engine.client.calls if op == "submit"]

    def test_slow_build_and_completion_are_both_spoken(self):
        with patch.object(self.engine, "bridge"):
            task = self.engine.start_build("Make a scorekeeper.")
        self.engine.announce_slow_build(task.id, "You can connect Codex for future builds.")
        self.engine.build_done(task.id, "done", "Your scorekeeper is ready.")
        self.engine.announce_slow_build(task.id, "This build is already finished.")
        self.assertTrue(wait(lambda: len(self.speaker.utterances) >= 2))
        self.assertEqual([u.text.strip() for u in self.speaker.utterances], [
            "You can connect Codex for future builds.",
            "Your scorekeeper is ready.",
        ])

    def test_chat_stays_here_and_codex_hears_of_it(self):
        self.engine.inject_text_turn("How was your evening?")
        self.assertTrue(wait(lambda: any(e.get("kind") == "rose_turn" for e in self.events)))
        self.assertEqual(self.submits(), [])  # Codex never saw this turn
        self.assertEqual(self.speaker.utterances[-1].text.strip(), "Lovely, thanks. How was yours?")
        self.engine.inject_text_turn("Build me a stopwatch app.")
        self.assertTrue(wait(lambda: self.submits()))
        sent = self.submits()[0]
        self.assertIn('the owner said "How was your evening?"', sent)  # the local turn rides along as a note
        self.assertIn('you said "Lovely, thanks. How was yours?"', sent)
        self.assertTrue(sent.endswith("Build me a stopwatch app."))

    def test_codex_turns_reach_the_local_model(self):
        self.engine.inject_text_turn("What's the weather?")
        self.assertTrue(wait(lambda: self.submits()))
        s = self.engine.sessions["conversation"]
        self.engine._events.put({"event": "delta", "session": "conversation", "turnId": s.turn, "threadId": s.thread,
                                 "delta": "Sunny and mild."})
        self.engine._events.put({"event": "done", "session": "conversation", "threadId": s.thread,
                                 "turn": {"id": s.turn, "status": "completed"}})
        self.assertTrue(wait(lambda: self.engine.local.recorded))
        self.assertEqual(self.engine.local.recorded, [("What's the weather?", "Sunny and mild.")])

    def test_without_a_ready_local_model_codex_answers(self):
        self.engine.local.ready.clear()
        self.engine.inject_text_turn("How was your evening?")
        self.assertTrue(wait(lambda: self.submits()))

    def test_routes(self):
        self.assertEqual(route_of(" codex"), "codex")
        self.assertEqual(route_of(" chat\nHi"), "chat")


class HistoryRestoreTest(unittest.TestCase):
    def test_restore_only_visible_messages_in_order(self):
        from violet_rose.host import recent_conversation

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            self.assertEqual(recent_conversation(path), [])
            store = Transcripts(directory)
            try:
                conversation = store.new("test")
                for session, kind, text in [
                    ("conversation", "user_message", "First question"),
                    ("worker", "user_message", "Internal request"),
                    ("conversation", "assistant_message", "Unspoken draft"),
                    ("conversation", "assistant_heard", "Spoken reply"),
                ]:
                    store.append(conversation, session, kind, {"text": text})
            finally:
                store.close()
            self.assertEqual(recent_conversation(path), [
                {"user": True, "text": "First question"},
                {"user": False, "text": "Spoken reply"},
            ])


class LocalOnlyTest(unittest.TestCase):
    def test_conversation_starts_without_codex_and_never_delegates(self):
        question = "Build a stopwatch app."
        reply = "I can outline the implementation."
        with tempfile.TemporaryDirectory() as directory:
            store = Transcripts(directory)
            self.addCleanup(store.close)
            events, speaker, bus = [], FakeSpeaker(), Bus()
            bus.subscribe(events.append)
            with patch("rose.codex_client.subprocess.Popen", side_effect=AssertionError("Started Codex")):
                engine = LocalVioletConductor(None, bus, speaker, store)
                engine.local = FakeLocal({question: reply})
                engine.start()
                try:
                    engine.inject_text_turn(question)
                    self.assertTrue(wait(lambda: any(e["kind"] == "rose_turn" for e in events)))
                    self.assertEqual(engine.local.forced, [question])
                    self.assertEqual(speaker.utterances[-1].text.strip(), reply)
                finally:
                    engine.stop()


class LocalHarnessProtocolTest(unittest.TestCase):
    def test_chat_uses_warm_model_and_builds_keep_the_harness(self):
        class FakeLocalHarness(FakeCodex):
            def start(self, provider):
                pass

            def request(self, op, session, **params):
                result = super().request(op, session, **params)
                if op == "open":
                    result.update(model=params["model"], authMode="local")
                return result

        with tempfile.TemporaryDirectory() as directory:
            store, bus, speaker = Transcripts(directory), Bus(), FakeSpeaker()
            events = []
            bus.subscribe(events.append)
            engine = LocalHarnessConductor(None, bus, speaker, store)
            local = FakeLocal({"Hello.": "Hi, I’m here."})
            local.runtime = local.brain = None
            engine.local = local
            engine.client = FakeLocalHarness(engine._events.put)
            engine.provider_ready = lambda **_: None
            engine.previous_conversation = [{"user": True, "text": "Earlier context"}]
            with patch("violet_rose.local_harness.LocalProvider"):
                engine.start()
            try:
                engine.inject_text_turn("Hello.")
                self.assertTrue(wait(lambda: any(e["kind"] == "rose_turn" for e in events)))
                self.assertEqual(speaker.utterances[-1].text.strip(), "Hi, I’m here.")
                self.assertFalse(any(op == "submit" for op, _, _ in engine.client.calls))
                engine.inject_text_turn("Build a stopwatch app.")
                def submits():
                    return [p["text"] for op, _, p in engine.client.calls if op == "submit"]
                self.assertTrue(wait(submits))
                self.assertIn('"user_message": "Build a stopwatch app."', submits()[0])
                self.assertIn("Earlier context", submits()[0])
            finally:
                engine.stop()
                store.close()

    def test_functions_keep_schema_namespace_and_typed_arguments(self):
        schema = {"type": "object", "properties": {"count": {"type": "integer"}, "path": {"type": "string"}}}
        definitions = tools_for_template([{"type": "namespace", "name": "workspace", "tools": [
            {"type": "function", "name": "read", "parameters": schema},
            {"type": "custom", "name": "patch"},
        ]}])
        name, namespace, kind, function = definitions["workspace__read"]
        self.assertEqual((name, namespace, kind), ("read", "workspace", "function"))
        self.assertEqual(tool_arguments({"count": "2", "path": "12"}, function), {"count": 2, "path": "12"})
        self.assertEqual(definitions["workspace__patch"][3]["parameters"]["required"], ["input"])

    def test_full_history_round_trips_tool_input_and_output(self):
        messages, images = prompt_messages({"instructions": "Instructions", "input": [
            {"type": "message", "role": "developer", "content": [{"type": "input_text", "text": "Policy"}]},
            {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Apply the patch"}]},
            {"type": "custom_tool_call", "call_id": "call_1", "name": "apply_patch", "input": "exact patch"},
            {"type": "custom_tool_call_output", "call_id": "call_1", "output": "success"},
        ]})
        self.assertEqual(messages[0], {"role": "system", "content": "Instructions\n\nPolicy"})
        self.assertEqual(messages[2]["tool_calls"][0]["function"]["arguments"], {"input": "exact patch"})
        self.assertEqual(messages[3], {"role": "tool", "tool_call_id": "call_1", "content": "success"})
        self.assertEqual(images, [])


class GitHubAppsTest(unittest.TestCase):
    """Violet finds apps on GitHub by the violetos topic, and knows that is where apps come from."""

    def test_search_is_scoped_to_the_topic(self):
        asked = []

        def fetch(url):
            asked.append(url)
            return {"items": [{"full_name": "someone/hypernova", "description": "A shooter", "stargazers_count": 3,
                               "language": "Rust"}]}
        found = github_search("arcade shooter", fetch)
        self.assertIn("q=arcade+shooter+topic%3Avioletos", asked[0])
        self.assertEqual(found["apps"], [{"repo": "someone/hypernova", "description": "A shooter", "stars": 3,
                                          "language": "Rust"}])
        github_search("", fetch)
        self.assertIn("q=topic%3Avioletos&", asked[1])
        self.assertFalse(github_search("x", lambda u: (_ for _ in ()).throw(OSError("offline")))["ok"])

    def test_violet_is_told_github_is_where_apps_come_from(self):
        engine = VioletConductor(None, Bus(), FakeSpeaker(), Transcripts(tempfile.mkdtemp()), client_factory=FakeCodex)
        self.assertIn("find_apps", [t["name"] for t in engine._conversation_tools()])
        policy = engine._policy()
        self.assertIn("search public GitHub repositories with the violetos topic using find_apps", policy)
        self.assertIn("install it with build_app and its OWNER/REPO", policy)


if __name__ == "__main__":
    unittest.main()
