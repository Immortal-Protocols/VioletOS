import importlib.util
import os
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
os.environ["VIOLET_FAKE"] = "1"
_TMP = tempfile.mkdtemp(prefix="tapgame-test-")
os.environ["VIOLET_FAKE_DATA"] = _TMP
sys.path.insert(0, str(ROOT / "pylib"))

spec = importlib.util.spec_from_file_location("tapgame_main", ROOT / "python" / "tapgame" / "main.py")
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class TapgameTests(unittest.TestCase):
    def setUp(self):
        for p in Path(_TMP).iterdir():
            p.unlink()
        self.state = mod.new_state()

    def test_left_correct_scores_and_flips(self):
        box = mod.LEFT
        new = mod.tap(self.state, box[0] + 10, box[1] + 10)
        self.assertEqual(new["score"], 1)
        self.assertEqual(new["side"], "right")
        self.assertEqual(new["best"], 1)

    def test_right_correct_after_flip(self):
        new = mod.tap(self.state, mod.LEFT[0] + 10, mod.LEFT[1] + 10)
        new2 = mod.tap(new, mod.RIGHT[0] + 10, mod.RIGHT[1] + 10)
        self.assertEqual(new2["score"], 2)
        self.assertEqual(new2["side"], "left")
        self.assertEqual(new2["best"], 2)

    def test_wrong_tap_resets_score_keeps_side(self):
        new = mod.tap(self.state, mod.LEFT[0] + 10, mod.LEFT[1] + 10)
        wrong = mod.tap(new, mod.LEFT[0] + 10, mod.LEFT[1] + 10)
        self.assertEqual(wrong["score"], 0)
        self.assertEqual(wrong["side"], "right")

    def test_best_persists_across_restart(self):
        new = mod.tap(self.state, mod.LEFT[0] + 10, mod.LEFT[1] + 10)
        new = mod.tap(new, mod.RIGHT[0] + 10, mod.RIGHT[1] + 10)
        restarted = mod.new_state()
        self.assertEqual(restarted["best"], 2)
        self.assertEqual(restarted["score"], 0)
        self.assertEqual(restarted["side"], "left")


if __name__ == "__main__":
    unittest.main()
