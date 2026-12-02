import importlib.util
import os
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def load_module():
    spec = importlib.util.spec_from_file_location("tapgame", os.path.join(ROOT, "python", "tapgame", "main.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class TapgameTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        os.environ["VIOLET_FAKE"] = "1"
        os.environ["VIOLET_FAKE_DATA"] = self.tmp
        self.mod = load_module()

    def test_left_correct_scores_and_switches(self):
        score, best, side, outcome = self.mod.tap(180, 750, 0, 0, "left")
        self.assertEqual((score, best, side, outcome), (1, 1, "right", "correct"))

    def test_right_correct_after_switch(self):
        score, best, side, outcome = self.mod.tap(500, 750, 1, 1, "right")
        self.assertEqual((score, best, side, outcome), (2, 2, "left", "correct"))

    def test_wrong_tap_resets_score_keeps_best(self):
        score, best, side, outcome = self.mod.tap(500, 750, 3, 5, "left")
        self.assertEqual((score, best, side, outcome), (0, 5, "left", "wrong"))

    def test_restart_resets_score_and_side(self):
        score, best, side, outcome = self.mod.tap(360, 1320, 4, 9, "right")
        self.assertEqual((score, best, side, outcome), (0, 9, "left", "restart"))

    def test_miss_keeps_state(self):
        score, best, side, outcome = self.mod.tap(360, 100, 2, 7, "left")
        self.assertEqual((score, best, side, outcome), (2, 7, "left", "miss"))

    def test_best_persists_under_key_best(self):
        import violet
        violet.save("best", 12)
        self.assertEqual(violet.load("best", 0), 12)


if __name__ == "__main__":
    unittest.main()
