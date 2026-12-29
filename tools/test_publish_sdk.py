#!/usr/bin/env python3
"""The copy of the violet crate staged for crates.io (tools/publish_sdk.py) is named violet-os-sdk, keeps the library `violet`, and names no file outside itself."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import publish_sdk as sdk  # noqa: E402


class Staged(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stage = sdk.stage()

    def test_the_published_name_and_the_library(self):
        text = (self.stage / "Cargo.toml").read_text()
        self.assertIn('name = "violet-os-sdk"', text)
        self.assertIn('[lib]\nname = "violet"', text)
        version = sdk.release((sdk.CRATE / "CHANGELOG.md").read_text())
        self.assertIn(f'\nversion = "{version}"\n', text)
        for field in ("license", "repository", "readme"):
            self.assertIn(f"\n{field} = ", text)
        self.assertTrue((self.stage / "LICENSE").is_file())
        self.assertTrue((self.stage / "README.md").is_file())

    def test_nothing_reaches_outside_the_copy(self):
        seen = 0
        for source in self.stage.rglob("*.rs"):
            for match in sdk.INCLUDE.finditer(source.read_text()):
                target = (source.parent / match.group(2)).resolve()
                self.assertTrue(target.is_relative_to(self.stage), f"{source}: {match.group(2)}")
                self.assertTrue(target.is_file(), f"{source}: {match.group(2)}")
                seen += 1
        self.assertGreater(seen, 8)

    def test_a_crate_with_a_lib_table_is_refused(self):
        with self.assertRaises(ValueError):
            sdk.manifest('[package]\nname = "violet"\nversion = "0.1.0"\n\n[lib]\nname = "x"\n\n[dependencies]\n', "0.1.1")

    def test_the_version_is_the_first_the_changelog_lists(self):
        self.assertEqual(sdk.release("# Releases\n\n## 0.2.0\n\n- more\n\n## 0.1.0\n"), "0.2.0")
        with self.assertRaises(ValueError):
            sdk.release("# Releases\n")


if __name__ == "__main__":
    unittest.main()
