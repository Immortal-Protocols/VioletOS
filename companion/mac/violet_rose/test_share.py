"""share_app with a fake gh and git (no network, no GitHub):
    python3 companion/mac/violet_rose/test_share.py"""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

from violet_rose.share import share_app  # noqa: E402


class FakeGitHub:
    """Answers gh as a signed-in account `owner`; runs git for real except push."""

    def __init__(self, signed_in=True, existing=()):
        self.signed_in, self.repos, self.calls = signed_in, set(existing), []
        self.pushed = {}  # repo -> files at the root of what was pushed

    def __call__(self, args, cwd=None, env=None, **kw):
        self.calls.append(args)
        ok = SimpleNamespace(returncode=0, stdout="", stderr="")
        tool = os.path.basename(args[0])
        if tool == "gh":
            sub = args[1:3]
            if sub[0] == "auth":
                return ok if self.signed_in else SimpleNamespace(returncode=1, stdout="", stderr="not logged in")
            if sub[0] == "api":
                return SimpleNamespace(returncode=0, stdout="owner\n", stderr="")
            if sub == ["repo", "view"]:
                return ok if args[3] in self.repos else SimpleNamespace(returncode=1, stdout="", stderr="not found")
            if sub == ["repo", "clone"]:
                dst = Path(args[4])
                subprocess.run(["git", "init", "-q", "-b", "main", str(dst)], check=True)
                (dst / "old.py").write_text("gone")
                return ok
            if sub == ["repo", "create"]:
                src = Path(args[args.index("--source") + 1])
                self.repos.add(args[3])
                self.pushed[args[3]] = sorted(p.name for p in src.iterdir() if p.name != ".git")
                return ok
            if sub == ["repo", "edit"]:
                return ok
            raise AssertionError(f"unexpected gh {args}")
        if args[:2] == ["git", "push"]:
            self.pushed["owner/" + Path(cwd).name] = sorted(p.name for p in Path(cwd).iterdir() if p.name != ".git")
            return ok
        return subprocess.run(args, cwd=cwd, env=env, **kw)


class ShareTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.ws = Path(self.tmp.name)
        app = self.ws / "python" / "wifispeed"
        (app / "__pycache__").mkdir(parents=True)
        (app / "main.py").write_text("print('hi')\n")
        (app / "app.txt").write_text("Wi-Fi Speed\n")
        (app / "manifest.txt").write_text("caps: net\n")
        (app / ".DS_Store").write_text("x")
        (app / "__pycache__" / "main.pyc").write_text("x")
        (self.ws / "apps" / "stopwatch").mkdir(parents=True)

    def tearDown(self):
        self.tmp.cleanup()

    def test_creates_public_repo_with_store_topic(self):
        gh = FakeGitHub()
        r = share_app(self.ws, "wifispeed", run=gh, gh="/opt/homebrew/bin/gh")
        self.assertTrue(r["ok"], r)
        self.assertEqual(r["url"], "https://github.com/owner/wifispeed")
        self.assertEqual(gh.pushed["owner/wifispeed"], ["app.txt", "main.py", "manifest.txt"])
        create = next(c for c in gh.calls if c[1:3] == ["repo", "create"])
        self.assertIn("--public", create)
        self.assertIn("Wi-Fi Speed, a Python app for VioletOS", create)
        self.assertIn(["/opt/homebrew/bin/gh", "repo", "edit", "owner/wifispeed", "--add-topic", "violetos"], gh.calls)

    def test_sharing_again_pushes_current_code(self):
        gh = FakeGitHub(existing={"owner/wifispeed"})
        r = share_app(self.ws, "wifispeed", run=gh, gh="/opt/homebrew/bin/gh")
        self.assertTrue(r["ok"] and r["updated"] and not r["unchanged"], r)
        self.assertEqual(gh.pushed["owner/wifispeed"], ["app.txt", "main.py", "manifest.txt"])
        self.assertFalse(any(c[1:3] == ["repo", "create"] for c in gh.calls))

    def test_refusals(self):
        def reason(name, **kw):
            return share_app(self.ws, name, **{"run": FakeGitHub(), "gh": "/x/gh", **kw})["reason"]
        self.assertIn("Rust app", reason("stopwatch"))
        self.assertIn("no app named", reason("nothere"))
        self.assertIn("not an app name", reason("../etc"))
        self.assertIn("isn't signed in", reason("wifispeed", run=FakeGitHub(signed_in=False)))
        r = share_app(self.ws, "wifispeed", run=FakeGitHub(), gh=None)
        if not r["ok"]:  # this Mac may have a real gh, found on PATH; only a missing one is checked here
            self.assertIn("isn't installed", r["reason"])


class PolicyTest(unittest.TestCase):
    def test_publish_exception_matches_rose_policy(self):
        """conductor.py amends the line of Rose's policy that forbids publishing: it must still be there."""
        here = Path(__file__).resolve().parent
        ours = (here / "conductor.py").read_text()
        rose = (here.parent / "roseos/prototypes/voice-phone-demo/rose/codex_conductor.py").read_text()
        marker = ours.split("NO_PUBLISH = '", 1)[1].split("'", 1)[0]
        self.assertIn(marker, rose)
        self.assertIn("'name': 'share_app'", ours)


if __name__ == "__main__":
    unittest.main()
