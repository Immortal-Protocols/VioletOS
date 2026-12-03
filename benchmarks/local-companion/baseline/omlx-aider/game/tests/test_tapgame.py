import importlib.util
import os
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PYLIB = ROOT / "pylib"
APP = ROOT / "python" / "tapgame" / "main.py"

os.environ["VIOLET_FAKE"] = "1"
sys.path.insert(0, str(PYLIB))

spec = importlib.util.spec_from_file_location("tapgame_main", APP)
tapgame = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tapgame)


def fresh_state(tmp):
    os.environ["VIOLET_FAKE_DATA"] = str(tmp)
    return tapgame.new_state()


def tap_rect(rect):
    return rect[0] + rect[2] // 2, rect[1] + rect[3] // 2


class TapgameTests(unittest.TestCase):
    def test_left_tap_scores_and_switches_side(self):
        with tempfile.TemporaryDirectory() as tmp:
            state = fresh_state(tmp)
            x, y = tap_rect(tapgame.LEFT)
            self.assertEqual(tapgame.handle_tap(state, x, y), "correct")
            self.assertEqual(state["score"], 1)
            self.assertEqual(state["side"], "right")
            self.assertEqual(state["best"], 1)

    def test_right_tap_after_left_scores_and_switches_back(self):
        with tempfile.TemporaryDirectory() as tmp:
            state = fresh_state(tmp)
            lx, ly = tap_rect(tapgame.LEFT)
            rx, ry = tap_rect(tapgame.RIGHT)
            tapgame.handle_tap(state, lx, ly)
            self.assertEqual(tapgame.handle_tap(state, rx, ry), "correct")
            self.assertEqual(state["score"], 2)
            self.assertEqual(state["side"], "left")
            self.assertEqual(state["best"], 2)

    def test_wrong_tap_resets_current_score(self):
        with tempfile.TemporaryDirectory() as tmp:
            state = fresh_state(tmp)
            lx, ly = tap_rect(tapgame.LEFT)
            rx, ry = tap_rect(tapgame.RIGHT)
            tapgame.handle_tap(state, lx, ly)
            self.assertEqual(tapgame.handle_tap(state, lx, ly), "wrong")
            self.assertEqual(state["score"], 0)
            self.assertEqual(state["side"], "right")
            self.assertEqual(tapgame.handle_tap(state, rx, ry), "correct")
            self.assertEqual(state["score"], 1)

    def test_restart_persists_best(self):
        with tempfile.TemporaryDirectory() as tmp:
            state = fresh_state(tmp)
            lx, ly = tap_rect(tapgame.LEFT)
            tapgame.handle_tap(state, lx, ly)
            restarted = fresh_state(tmp)
            self.assertEqual(restarted["score"], 0)
            self.assertEqual(restarted["side"], "left")
            self.assertEqual(restarted["best"], 1)


if __name__ == "__main__":
    unittest.main()
