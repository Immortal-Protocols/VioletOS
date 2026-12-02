import json
import os
import subprocess
import sys
import tempfile
import unittest

APP = os.path.join(os.path.dirname(__file__), "..", "python", "tapgame", "main.py")


def run_app(events, data_dir):
    env = dict(os.environ)
    env["VIOLET_FAKE"] = "1"
    env["VIOLET_FAKE_EVENTS"] = events
    env["VIOLET_FAKE_DATA"] = data_dir
    return subprocess.run([sys.executable, APP], env=env, capture_output=True, text=True, timeout=60)


class TapgameTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()

    def best(self):
        p = os.path.join(self.tmp, "best")
        if not os.path.exists(p):
            return None
        return json.load(open(p))

    def test_left_right_wrong_restart(self):
        # left target at (180,750): tap center (260,830); right at (500,750): center (580,830)
        r = run_app("260,830;580,830;100,100", self.tmp)
        self.assertEqual(r.returncode, 0, r.stderr)
        # left correct (score 1), right correct (score 2), wrong (reset) -> best 2
        self.assertEqual(self.best(), 2)
        # restart: best persists
        r = run_app("", self.tmp)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.best(), 2)

    def test_wrong_resets_score(self):
        r = run_app("260,830;100,100;260,830", self.tmp)
        self.assertEqual(r.returncode, 0, r.stderr)
        # left correct (1), wrong (reset), left correct again (1) -> best 1
        self.assertEqual(self.best(), 1)


if __name__ == "__main__":
    unittest.main()
