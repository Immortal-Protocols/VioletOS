"""Language policy and actual harness routing, without starting a model server."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from violet_builder.linter import route_language, select_language
from violet_builder.harness import build_app_local


class LanguagePolicyTests(unittest.TestCase):
    def test_new_apps_default_to_rust(self):
        for request in ("Make a counter", "Build a weather app", "Make a game"):
            self.assertEqual(route_language(request), "rust")
        self.assertEqual(route_language("Make a counter in Python"), "python")
        self.assertEqual(route_language("Make a counter in Rust"), "rust")

    def test_edits_preserve_existing_language(self):
        self.assertEqual(select_language("Update it", "rust", "python"), "python")
        self.assertEqual(select_language("Update it in Python", None, "rust"), "rust")
        with self.assertRaises(ValueError):
            select_language("Build it", "javascript")

    def test_real_harness_writes_selected_source_and_builds_same_package(self):
        for existing in (None, "python", "rust"):
            with self.subTest(existing=existing), tempfile.TemporaryDirectory() as tmp:
                ws = Path(tmp)
                if existing:
                    entry = ws / ("python/count/main.py" if existing == "python" else "apps/count/src/main.rs")
                    entry.parent.mkdir(parents=True)
                    entry.write_text("import violet\n" if existing == "python" else "fn main() {}\n")
                chosen = existing or "rust"
                code = "import violet\n" if chosen == "python" else "fn main() {}\n"
                reply = '```json\n{"name":"count","title":"Count"}\n```\n```' + chosen + '\n' + code + '```'
                with patch("violet_builder.harness._call_nano", return_value=(reply, 0)), patch(
                    "violet_builder.harness._run_agent_build", return_value=(True, {"path":"/test/count", "bytes":1}, "", 0)) as build:
                    result = build_app_local("Update count" if existing else "Make a counter", ws,
                                             lang="rust" if existing == "python" else None, max_repairs=0)
                self.assertTrue(result.ok, result.error)
                self.assertEqual(result.lang, chosen)
                build.assert_called_once()
                self.assertEqual(build.call_args.args[1], "count")
                self.assertTrue((ws / ("python/count/main.py" if chosen == "python" else "apps/count/src/main.rs")).is_file())


if __name__ == "__main__":
    unittest.main()
