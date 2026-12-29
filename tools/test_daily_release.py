"""Daily release gates with an isolated origin and no release credentials."""
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from unittest import mock

import build_initfs
import daily_release as daily
import publish_ota
from test_publish_ota import vgz1

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "companion/mac/scripts"))
import mac_whats_new
import publish_r2

BRANCH = "release/2028-02-29"


class Candidate(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name)
        self.git("init", "-q", "-b", "main")
        self.git("remote", "add", "origin", str(self.repo))
        self.git("commit", "-qm", "candidate", "--allow-empty")
        self.sha = self.git("rev-parse", "HEAD")
        self.git("branch", BRANCH)
        self.git("checkout", "-q", "--detach")
        self.pin = f"{BRANCH}@{self.sha}"
        for patch in (mock.patch.object(daily, "ORIGINS", {str(self.repo)}),
                      mock.patch.dict(os.environ, {daily.VARIABLE: self.pin}),
                      mock.patch.object(build_initfs, "ROOT", self.repo),
                      mock.patch.object(publish_r2, "REPO_ROOT", self.repo)):
            patch.start()
            self.addCleanup(patch.stop)

    def git(self, *args):
        return subprocess.check_output(["git", "-c", "user.name=Fixture", "-c", "user.email=test@example.invalid",
                                        "-c", "commit.gpgsign=false", *args], cwd=self.repo, text=True).strip()

    def test_both_builders_stamp_the_same_source(self):
        self.assertEqual(daily.resolve(self.repo, BRANCH), self.pin)
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp)
            path = app / "Contents/Info.plist"
            path.parent.mkdir()
            path.write_bytes(plistlib.dumps({}))
            mac_whats_new.stamp_build(app, self.sha, repo=self.repo)
            info = plistlib.loads(path.read_bytes())
        files = {}
        build_initfs.stamp_source(files, self.pin)
        archive = b"".join(build_initfs.entry(name, *item) for name, item in files.items())
        image = vgz1(archive)
        self.assertEqual(info["VioletSourceCommit"], publish_ota.image_commit(image))
        self.assertEqual(info["VioletReleaseSource"], self.pin)
        publish_ota.check_source(image, info["VioletReleaseSource"])
        for wrong in (None, self.pin.replace("29@", "28@")):
            with self.assertRaisesRegex(SystemExit, "Artifact"):
                publish_ota.check_source(image, wrong)
        with mock.patch.dict(os.environ, VIOLET_BASE_COMMIT="0" * 40), self.assertRaisesRegex(SystemExit, "Artifact"):
            build_initfs.stamp_source({}, self.pin)

    def test_preview_without_release_tools(self):
        del os.environ[daily.VARIABLE]
        with mock.patch.dict(sys.modules, daily_release=None):
            files = {}
            build_initfs.stamp_source(files, None)
            self.assertEqual(files["etc/violet-commit"][0], (self.sha + "\n").encode())
            self.assertNotIn("etc/violet-release", files)

    def test_no_floating_or_invented_source(self):
        for branch in ("main", "release/2027-02-29", "release/2028-02-29/fix", "release/mac-1.3.3",
                       "release/2028-02-28"):
            with self.assertRaises(SystemExit):
                daily.resolve(self.repo, branch)
        for pin in ("", BRANCH, self.pin[:-1], BRANCH + "@" + "f" * 40):
            with mock.patch.dict(os.environ, {daily.VARIABLE: pin}), self.assertRaises(SystemExit):
                daily.check(self.repo)
        with mock.patch.object(daily, "ORIGINS", set()), self.assertRaisesRegex(SystemExit, "official"):
            daily.check(self.repo)
        self.git("checkout", "-q", "main")
        with self.assertRaisesRegex(SystemExit, "worktree"):
            daily.check(self.repo)
        self.git("checkout", "-q", BRANCH)
        (self.repo / "untracked").touch()
        with self.assertRaisesRegex(SystemExit, "dirty"):
            daily.check(self.repo)

    def test_backport_requires_new_pin_and_new_artifacts(self):
        self.git("checkout", "-q", BRANCH)
        self.git("commit", "--allow-empty", "-qm", "backport")
        with self.assertRaisesRegex(SystemExit, "moved"):
            daily.check(self.repo)
        new = daily.resolve(self.repo, BRANCH)
        os.environ[daily.VARIABLE] = new
        self.assertEqual(daily.check(self.repo), new)
        with self.assertRaisesRegex(SystemExit, "Artifact"):
            daily.verify_artifact(new, self.pin, self.sha)
        self.git("checkout", "-q", "--detach", self.sha)
        with self.assertRaisesRegex(SystemExit, "worktree"):
            daily.check(self.repo)

    def test_rollout(self):
        del os.environ[daily.VARIABLE]
        with mock.patch.object(daily, "REQUIRE_DAILY_FOR_PUBLICATION", False):
            self.assertIsNone(daily.check(self.repo, publishing=True))
        with mock.patch.object(daily, "REQUIRE_DAILY_FOR_PUBLICATION", True):
            self.assertIsNone(daily.check(self.repo))
            with self.assertRaisesRegex(SystemExit, daily.VARIABLE):
                daily.check(self.repo, publishing=True)

    def test_mac_preflight_rejects_other_source_before_signature_or_upload(self):
        with tempfile.TemporaryDirectory() as tmp:
            fixture = Path(tmp) / "metadata.json"
            for pin, commit in [(None, self.sha), (self.pin, "0" * 40), (self.pin.replace("29@", "28@"), self.sha)]:
                fixture.write_text(json.dumps(dict(release_source=pin, source_commit=commit)))
                args = [x for flag in ("--dmg", "--metadata", "--sha256", "--appcast", "--sign-update")
                        for x in (flag, str(fixture))]
                with self.assertRaisesRegex(SystemExit, "Artifact"):
                    publish_r2.main(args + ["--dry-run"])


@unittest.skipUnless(shutil.which("jq") and shutil.which("bash"), "GitHub runner shell tools")
class Cut(unittest.TestCase):
    def test_workflow_body(self):
        path = ROOT / ".github/workflows/daily-release.yml"
        template = path if path.exists() else path.with_suffix(".yml.disabled")
        body = textwrap.dedent(template.read_text().split("        run: |\n", 1)[1])
        # Only a shell function handles the exact gh calls in the workflow.
        fake = r'''
        gh() {
          case "$*" in
            "api repos/test/repo/actions/runs/1 --jq .created_at") echo 2028-02-29T23:59:59Z ;;
            "api repos/test/repo/git/matching-refs/heads/release/2028-02-29")
              if [[ "$MODE" == existing || -e raced ]]; then
                echo '[{"ref":"refs/heads/release/2028-02-29","object":{"sha":"fix"}}]'
              elif [[ "$MODE" == offline ]]; then return 1
              else echo '[]'; fi ;;
            "api --method POST repos/test/repo/git/refs -f ref=refs/heads/release/2028-02-29 -f sha=trunk --silent")
              echo post >> calls
              if [[ "$MODE" == race ]]; then touch raced; return 1; fi
              [[ "$MODE" == create ]] ;;
            *) return 2 ;;
          esac
        }
        '''
        for mode, posts, result in [("preview", 0, "Would create"), ("create", 1, "Created"), ("existing", 0, "@fix"),
                                    ("race", 1, "@fix"), ("denied", 1, None), ("offline", 0, None)]:
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as tmp:
                env = dict(PATH=os.environ["PATH"], GITHUB_REPOSITORY="test/repo", GITHUB_RUN_ID="1",
                           GITHUB_SHA="trunk", MODE=mode, GITHUB_EVENT_NAME="workflow_dispatch" if mode == "preview" else "schedule")
                run = subprocess.run(["bash", "-c", fake + body], text=True, env=env, cwd=tmp, capture_output=True)
                calls = Path(tmp) / "calls"
                self.assertEqual(len(calls.read_text().splitlines()) if calls.exists() else 0, posts, run.stderr)
                self.assertEqual(run.returncode == 0, result is not None, run.stderr)
                if result:
                    self.assertIn(result, run.stdout)


if __name__ == "__main__":
    unittest.main()
