"""Local chat in front of Rose's Codex conversation, with a fake local model and a fake Codex (no GPU, no network):
    build/rose-env/bin/python companion/mac/violet_rose/test_local_chat.py"""
import os
import sys
import tempfile
import threading
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "roseos", "prototypes", "voice-phone-demo"))
sys.path.insert(0, os.path.join(HERE, ".."))

from rose.bus import Bus  # noqa: E402
from rose.tests.test_codex import FakeCodex, FakeSpeaker  # noqa: E402
from rose.transcripts import Transcripts  # noqa: E402
from violet_rose.conductor import VioletConductor, github_search  # noqa: E402
from violet_rose.local_chat import route_of  # noqa: E402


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
        self.ready = threading.Event()
        self.ready.set()

    def turn(self, text, on_piece, cancelled):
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
