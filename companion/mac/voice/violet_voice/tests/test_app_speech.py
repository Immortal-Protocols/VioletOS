"""Apps' lines in Violet's voice (app_speech.py) with a fake model connection."""
import struct
import sys
import threading
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
try:  # numpy comes with the voice server's packages, not with a bare Python (CI)
    import numpy as np
except ImportError:
    np = None
if np:
    from violet_voice import app_speech, frames
    from violet_voice.model_daemon import Engine, Session
    from violet_voice.runtime import BACKGROUND, SPEAK


class FakeModels:
    """The model connection: each word is 0.2 s of padding, 0.2 s of voice, 0.2 s of padding."""

    def __init__(self, gate=None):
        self.calls = []
        self.frames = []
        self.gate = gate
        self.waiting = threading.Event()

    def call(self, command, **args):
        self.calls.append((command, args))
        if command == "load_voice":
            return {"voice": args["voice"]}
        if command == "speak":
            quiet, loud = np.zeros(4800, np.float32), np.full(4800, 0.5, np.float32)
            self.frames = [f for _ in args["text"].split() for f in (quiet, loud, quiet)]
        if command == "speech_frame":
            if self.gate is not None:
                self.waiting.set()
                self.gate.wait()
            if not self.frames:
                return {"finished": True}
            return {"audio": self.frames.pop(0).tobytes()}
        return {}


@unittest.skipUnless(np, "needs numpy")
class AppSpeechTest(unittest.TestCase):
    def setUp(self):
        self.clips, self.ends, self.done = [], [], threading.Event()
        self.models = FakeModels()
        self.voice = "zoey"

    def speech(self, models=None):
        def end(rid, **r):
            self.ends.append((rid, r))
            self.done.set()
        s = app_speech.AppSpeech(lambda: models or self.models, lambda: self.voice,
                                 lambda rid, i, pcm: self.clips.append((rid, i, pcm)), end)
        self.addCleanup(s.stop)
        return s

    def wait(self):
        self.assertTrue(self.done.wait(5))
        self.done.clear()

    def test_each_line_is_one_trimmed_clip_rendered_below_live_speech(self):
        s = self.speech()
        s.render(7, ["Ten seconds.", "Go!", "..."])
        self.wait()
        self.assertEqual(self.ends, [(7, {"ok": True, "count": 3})])
        self.assertEqual([(rid, i) for rid, i, _ in self.clips], [(7, 0), (7, 1), (7, 2)])
        two_words = len(self.clips[0][2]) // 2
        # 20 ms before the voice, the voice and the pause between the words, a short tail
        self.assertEqual(two_words, app_speech.FIRST_MARGIN + 4800 + 9600 + 4800 + app_speech.TAIL)
        pcm = struct.unpack(f"<{two_words}h", self.clips[0][2])
        self.assertEqual((pcm[0], pcm[app_speech.FIRST_MARGIN]), (0, 16383))
        self.assertEqual(self.clips[2][2], b"", "nothing to say is an empty clip")
        speaks = [a for c, a in self.models.calls if c == "speak"]
        self.assertEqual(speaks, [{"voice": "zoey", "text": "Ten seconds.", "background": True},
                                  {"voice": "zoey", "text": "Go!", "background": True}])
        self.assertTrue(all(a.get("background") for c, a in self.models.calls if c != "load_voice"))

    def test_clips_stop_at_twenty_seconds(self):
        s = self.speech()
        s.render(1, [" ".join(["word"] * 40)])  # 24 s of fake speech
        self.wait()
        self.assertLessEqual(len(self.clips[0][2]) // 2, int(app_speech.MAX_CLIP_S * app_speech.RATE))

    def test_bad_requests_and_no_voice_are_answered(self):
        s = self.speech()
        s.render(2, [])
        s.render(3, ["x" * 241])
        s.render(4, ["fine", 5])
        self.voice = None
        s.render(5, ["Go"])
        self.wait()
        codes = [(rid, r["code"]) for rid, r in self.ends]
        self.assertEqual(codes[:3], [(2, "invalid"), (3, "invalid"), (4, "invalid")])
        if len(codes) < 4:
            self.wait()
        self.assertEqual(self.ends[3], (5, {"ok": False, "count": 0, "code": "unavailable", "message": "Violet's voice is not loaded."}))
        self.assertEqual(self.clips, [])

    def test_a_cancel_stops_the_request_and_its_synthesis(self):
        gate = threading.Event()
        models = FakeModels(gate)
        s = self.speech(models)
        s.render(9, ["one two three", "four"])
        self.assertTrue(models.waiting.wait(5))
        s.cancel(9)
        gate.set()
        s.render(10, ["Go"])
        self.wait()
        self.assertEqual(self.ends, [(10, {"ok": True, "count": 1})], "the cancelled request says nothing")
        self.assertEqual([rid for rid, _, _ in self.clips], [10])
        self.assertIn("cancel_speech", [c for c, _ in models.calls])
        s.cancel(12)  # a render this server never had cancels nothing later
        s.render(12, ["Go"])
        self.wait()
        self.assertEqual(self.ends[-1], (12, {"ok": True, "count": 1}))

    def test_a_failed_render_is_reported(self):
        class Broken(FakeModels):
            def call(self, command, **args):
                if command == "speak":
                    raise RuntimeError("model gone")
                return super().call(command, **args)
        s = self.speech(Broken())
        s.render(11, ["Go"])
        self.wait()
        self.assertEqual(self.ends[0][1]["code"], "failed")

    def test_frames_carry_the_request_and_the_line(self):
        self.assertEqual(app_speech.clip_frame(0x01020304, 513, b"\x01\x00"), b"\x04\x03\x02\x01\x01\x02\x01\x00")
        self.assertEqual(frames.RENDER, 4)


@unittest.skipUnless(np, "needs numpy")
class BackgroundPriorityTest(unittest.TestCase):
    def test_background_calls_wait_for_live_speech(self):
        seen = []

        class Runtime:
            def run(self, fn, priority, name):
                seen.append((name, priority))
                return {}

        session = Session(Engine(Runtime(), None))
        session.call("cancel_speech", background=True)
        session.call("cancel_speech")
        self.assertEqual(seen, [("cancel_speech", BACKGROUND), ("cancel_speech", SPEAK)])


if __name__ == "__main__":
    unittest.main()
