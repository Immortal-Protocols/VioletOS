"""GitHub is mocked. The review branch lives in a disposable local git remote."""

import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import missions_index as index

REPO = "owner/project"
ISSUE = {"number": 4, "title": "New", "state": "open", "updated_at": "2026-12-01T10:00:00Z",
         "labels": [{"name": "mission"}, "mission:app"], "body": None}


class MissionIndexTests(unittest.TestCase):
    def test_pagination_deduplicates_and_keeps_closed_issues_but_not_pull_requests(self):
        result = index.build(REPO, [[ISSUE, dict(ISSUE, number=5, pull_request={})],
                                    [ISSUE, dict(ISSUE, number=6, state="closed")]])
        rows = result["missions"]
        self.assertEqual(result["count"], 2)
        self.assertEqual([(m["number"], m["state"]) for m in rows], [(6, "closed"), (4, "open")])
        self.assertEqual(rows[1]["labels"], ["mission", "mission:app"])
        self.assertEqual(rows[1]["body"], "")

    def test_a_failed_request_is_not_an_empty_mission_list(self):
        with self.assertRaises(ValueError):
            index.build(REPO, [{"message": "rate limit exceeded"}])
        self.assertEqual(index.build(REPO, [[]])["count"], 0)


class PublicationTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(tmp.name)
        self.git("init", "--bare", "-q", "remote.git")
        Path("checkout").mkdir()
        os.chdir("checkout")
        self.git("init", "-q", "-b", "main")
        self.git("remote", "add", "origin", "../remote.git")
        index.INDEX.parent.mkdir()
        index.INDEX.write_text(json.dumps(index.build(REPO, [[ISSUE]])))
        self.git("add", str(index.INDEX))
        self.git("-c", "user.name=test", "-c", "user.email=test@example.org", "commit", "-qm", "base")
        self.git("push", "-q", "origin", "main")
        self.main = self.git("rev-parse", "main")

    @property
    def pr(self):
        return [{"number": 7, "user": {"login": "github-actions[bot]"},
                 "head": {"repo": {"full_name": REPO}, "sha": self.tip()}}]

    @staticmethod
    def git(*args):
        return index.run("git", *args)

    def publish(self, issue, pulls):
        # Each workflow run starts from a fresh checkout of the same main.
        self.git("checkout", "-q", "--detach", self.main)
        with patch.object(index, "gh", return_value=json.dumps(pulls)) as gh:
            index.publish(REPO, index.build(REPO, [[issue]]))
        self.assertEqual(self.git("ls-remote", "origin", "refs/heads/main").split()[0], self.main)
        return [c.args for c in gh.call_args_list[1:]]

    def tip(self):
        return self.git("ls-remote", "origin", "refs/heads/" + index.BRANCH).split()[0]

    def test_one_proposal_changes_only_when_the_content_changes(self):
        self.assertEqual(self.publish(dict(ISSUE, updated_at="later"), []), [])
        closed = dict(ISSUE, state="closed")
        self.assertEqual(self.publish(closed, [])[0][:2], ("pr", "create"))
        first = self.tip()
        self.assertEqual(self.publish(closed, self.pr), [])
        self.assertEqual(self.tip(), first)
        self.assertEqual(self.publish(dict(closed, title="Renamed"), self.pr), [])
        self.assertNotEqual(self.tip(), first)
        self.assertEqual(self.git("rev-parse", self.tip() + "^"), self.main)
        closed = self.publish(ISSUE, self.pr)
        self.assertEqual(closed, [("api", "-X", "PATCH", "repos/owner/project/pulls/7", "-f", "state=closed")])

    def test_stale_branch_is_rebuilt_on_the_current_index(self):
        edited = dict(ISSUE, title="New proposal")
        self.publish(edited, [])
        self.git("checkout", "-q", "main")
        self.git("merge", "--ff-only", self.tip())
        self.git("-c", "user.name=test", "-c", "user.email=test@example.org", "revert", "--no-edit", "HEAD")
        self.git("push", "-q", "origin", "main")
        self.main = self.git("rev-parse", "main")
        self.publish(edited, [])
        self.assertEqual(self.git("rev-parse", self.tip() + "^"), self.main)

    def test_does_not_replace_an_unrelated_branch(self):
        self.git("push", "-q", "origin", "main:refs/heads/" + index.BRANCH)
        with self.assertRaisesRegex(ValueError, "Unexpected commit"):
            self.publish(dict(ISSUE, state="closed"), [])
        self.assertEqual(self.tip(), self.main)

    def test_do_not_close_a_proposal_if_its_head_changed(self):
        self.publish(dict(ISSUE, state="closed"), [])
        outdated = self.pr
        self.publish(dict(ISSUE, title="Later change"), self.pr)
        with self.assertRaisesRegex(ValueError, "changed branch"):
            self.publish(ISSUE, outdated)

    def test_recover_after_branch_push_but_failed_pr_creation(self):
        edited = dict(ISSUE, body="Edit")
        self.publish(edited, [])
        first = self.tip()
        self.assertEqual(self.publish(edited, [])[0][:2], ("pr", "create"))
        self.assertEqual(self.tip(), first)


if __name__ == "__main__":
    unittest.main()
