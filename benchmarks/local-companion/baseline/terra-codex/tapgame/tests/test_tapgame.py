#!/usr/bin/env python3
"""Exercise real Violet fake events and storage with a recording screen."""
import importlib.util
import os
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "pylib"))
import violet

spec = importlib.util.spec_from_file_location("tapgame", ROOT / "python/tapgame/main.py")
game = importlib.util.module_from_spec(spec)
spec.loader.exec_module(game)


class RecordingScreen:
    frames = []

    def __init__(self):
        self.texts = []

    def fill(self, *args):
        self.texts = []

    def header(self, *args):
        pass

    def text_center(self, x, y, w, text, **kwargs):
        self.texts.append(((x, y), text))

    def button(self, *args, **kwargs):
        pass

    def show(self):
        self.frames.append(dict(self.texts))


class GameTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.old_screen = violet.Screen
        self.addCleanup(setattr, violet, "Screen", self.old_screen)
        violet.Screen = RecordingScreen
        self.old_env = os.environ.copy()
        self.addCleanup(self.restore_env)
        os.environ["VIOLET_FAKE_DATA"] = self.temp.name
        RecordingScreen.frames = []

    def restore_env(self):
        os.environ.clear()
        os.environ.update(self.old_env)

    def run_game(self, events):
        os.environ["VIOLET_FAKE_EVENTS"] = events
        game.main()
        return RecordingScreen.frames[-1]

    def test_sequence_and_restart(self):
        frame = self.run_game("100,1000")
        self.assertEqual((frame[(40, 500)], frame[(40, 720)]), ("1", "Tap RIGHT"))
        frame = self.run_game("100,1000;500,1000;500,1000")
        self.assertEqual((frame[(40, 500)], frame[(40, 720)]), ("0", "Tap LEFT"))
        self.assertEqual(violet.load("best"), 2)
        frame = self.run_game("")
        self.assertEqual(frame[(40, 720)], "Tap LEFT")
        self.assertEqual(frame[(40, 500)], "0")
        self.assertEqual(frame[(380, 500)], "2")
        self.assertEqual(violet.load("best"), 2)

    def test_outside_and_non_down_are_ignored(self):
        frame = self.run_game("10,400;100,1000;500,1000")
        self.assertEqual(frame[(40, 720)], "Tap LEFT")
        self.assertEqual(violet.load("best"), 2)


if __name__ == "__main__":
    unittest.main()
