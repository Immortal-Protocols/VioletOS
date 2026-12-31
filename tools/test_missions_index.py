import json
from pathlib import Path
import tempfile
import unittest

from missions_index import API, REPO, generate

PUBLIC = {"full_name": REPO, "private": False, "visibility": "public"}
ISSUE = {
    "repository_url": API, "number": 8, "state": "open", "labels": [{"name": "mission"}],
    "body": "## Points\n99999\n::warning::untrusted", "title": "$(touch unwanted)",
    "user": {"email": "private@example.com"}, "assignees": ["user"],
}


class IndexTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.site = Path(temp.name) / "site"

    def test_only_public_status_across_pages(self):
        calls = []

        def read(url):
            calls.append(url)
            if url == API:
                return PUBLIC, False
            if url.endswith("page=1"):
                return [ISSUE, dict(ISSUE, number=5, pull_request={}),
                        dict(ISSUE, number=2, labels=[]), dict(ISSUE, number=4, private=True),
                        dict(ISSUE, number=6, visibility="internal")], True
            return [ISSUE, dict(ISSUE, number=11, state="closed")], False

        generate(self.site, read)
        self.assertEqual(calls, [API] + [
            f"{API}/issues?labels=mission&state=all&per_page=100&page={i}" for i in (1, 2)])
        self.assertEqual(list(self.site.iterdir()), [self.site / "missions.json"])
        doc = json.loads((self.site / "missions.json").read_text())
        self.assertRegex(doc.pop("generated_at"), r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")
        self.assertEqual(doc, {"schema_version": "2.0.0", "repo": REPO, "count": 2,
                               "missions": [{"number": 11, "state": "closed"},
                                            {"number": 8, "state": "open"}]})

    def test_removal_events_refresh_even_without_current_labels(self):
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/missions-index.yml").read_text()
        for event in ("closed", "unlabeled", "deleted", "transferred"):
            self.assertIn(event, workflow.split("types: [")[1].split("]")[0].split(", "))
        for clause in ("github.event.label.name == 'mission'", "github.event.action == 'deleted'",
                       "github.event.action == 'transferred'"):
            self.assertIn(clause, workflow)
        for index, remaining in enumerate(([dict(ISSUE, labels=[])], [], [dict(ISSUE, state="closed")])):
            site = self.site.with_name(f"site-{index}")
            generate(site, lambda url: (PUBLIC if url == API else remaining, False))
            doc = json.loads((site / "missions.json").read_text())
            self.assertEqual(doc["missions"], [{"number": 8, "state": "closed"}] if index == 2 else [])
            self.assertEqual(doc["count"], len(doc["missions"]))

    def test_issue_updates_cannot_discover_or_sign_store(self):
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/missions-index.yml").read_text()
        steps = workflow.split("      - name: ")
        def guard(command):
            step, = [step for step in steps if f"tools/store_index.py {command} " in step]
            return next(line.strip() for line in step.splitlines() if line.strip().startswith("if:"))
        self.assertIn("github.event_name == 'issues'", guard("reuse-store"))
        self.assertIn("github.event_name == 'push'", guard("update-verdicts"))
        self.assertIn("github.event_name == 'schedule' || github.event_name == 'workflow_dispatch'", guard("build"))
        self.assertIn("github.event_name != 'issues'", guard("sign"))

    def test_release_checks_cannot_run_full_discovery_or_deploy_an_empty_site(self):
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/missions-index.yml").read_text()
        self.assertIn("queue: max", workflow)
        self.assertIn("vars.STORE_RELEASE_CHECKS != 'false'", workflow)
        schedule = "3,8,13,18,28,33,38,43,48,53,58 * * * *"
        self.assertIn(f"cron: '{schedule}'", workflow)
        self.assertIn("RELEASE_CHECK: " + "$" + "{{ github.event.schedule == '" + schedule + "'", workflow)
        steps = workflow.split("      - ")
        for command in ("tools/store_index.py build ", "tools/store_index.py reuse-missions ", "tools/missions_index.py "):
            step, = [s for s in steps if command in s]
            self.assertIn("env.RELEASE_CHECK != 'true'", step)
        step, = [s for s in steps if "tools/store_updates.py " in s]
        self.assertIn("env.RELEASE_CHECK == 'true'", step)
        self.assertNotIn("secrets.", step)
        for command in ("tools/store_index.py sign ", "actions/upload-pages-artifact@"):
            step, = [s for s in steps if command in s]
            self.assertIn("env.RELEASE_CHECK != 'true' || steps.updates.outputs.changed == 'true'", step)
        self.assertIn("steps.upload.outcome == 'success'", workflow)
        self.assertIn("needs.build.outputs.publish == 'true'", workflow)

    def test_incomplete_pagination_does_not_publish(self):
        def read(url):
            if url == API:
                return PUBLIC, False
            if url.endswith("page=1"):
                return [ISSUE], True
            raise TimeoutError()
        with self.assertRaises(TimeoutError):
            generate(self.site, read)
        self.assertFalse(self.site.exists())

    def test_fail_closed(self):
        for repo, page in [(dict(PUBLIC, private=True), [ISSUE]),
                           (dict(PUBLIC, full_name="someone/fork"), [ISSUE]),
                           (PUBLIC, {"message": "rate limited"}),
                           (PUBLIC, [ISSUE, dict(ISSUE, number=True)]),
                           (PUBLIC, [dict(ISSUE, repository_url="other")]),
                           (PUBLIC, [dict(ISSUE, state="pending")])]:
            with self.assertRaises(ValueError):
                generate(self.site, lambda url: (repo if url == API else page, False))
            self.assertFalse(self.site.exists())

    def test_no_existing_site_reuse(self):
        self.site.mkdir()
        with self.assertRaises(FileExistsError):
            generate(self.site, lambda url: (PUBLIC if url == API else [ISSUE], False))


if __name__ == "__main__":
    unittest.main()
