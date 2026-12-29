#!/usr/bin/env python3
"""tools/source_times.py: a source keeps its time only while its contents are the ones that were built."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

import source_times


class SourceTimes(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name) / "repo"
        self.repo.mkdir()
        self.target = Path(tmp.name) / "target"
        self.target.mkdir()
        self.git("init", "-q")
        for name in ("same.rs", "edited.rs", "gone.rs", "dirty name.rs"):
            (self.repo / name).write_text(name)
        self.git("add", ".")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.repo, check=True)

    def at(self, name, seconds=None):
        if seconds is not None:
            os.utime(self.repo / name, (seconds, seconds))
        return int(os.stat(self.repo / name).st_mtime)

    def checkout(self, seconds):
        for path in self.repo.glob("*.rs"):
            os.utime(path, (seconds, seconds))

    def test_only_unchanged_sources_get_their_time_back(self):
        self.checkout(1000)
        self.assertEqual(source_times.save(self.repo, self.target), 4)
        (self.repo / "edited.rs").write_text("other")
        (self.repo / "gone.rs").unlink()
        (self.repo / "new.rs").write_text("new")
        self.git("add", "-A")
        (self.repo / "dirty name.rs").write_text("not what the index says")
        self.checkout(5000)
        self.assertEqual(source_times.restore(self.repo, self.target), 1)
        self.assertEqual([self.at(n) for n in ("same.rs", "edited.rs", "new.rs", "dirty name.rs")], [1000, 5000, 5000, 5000])
        # Used once: a build that fails half way leaves no record to be saved.
        self.assertEqual(source_times.restore(self.repo, self.target), 0)

    def test_contents_that_come_back_are_newer_than_what_was_built_between(self):
        # An output built from "edited.rs" at 1000 can outlive the change at 2000 (a crate left out
        # of that build). Its first contents returning at 3000 must not make it look current.
        self.checkout(1000)
        source_times.save(self.repo, self.target)
        for text, when in (("other", 2000), ("edited.rs", 3000)):
            (self.repo / "edited.rs").write_text(text)
            self.git("add", "-A")
            self.checkout(when)
            source_times.restore(self.repo, self.target)
            self.assertEqual(self.at("edited.rs"), when)
            self.assertEqual(self.at("same.rs"), 1000)
            source_times.save(self.repo, self.target)

    def test_no_record_changes_nothing(self):
        self.checkout(5000)
        self.assertEqual(source_times.restore(self.repo, self.target), 0)
        self.assertEqual(self.at("same.rs"), 5000)


if __name__ == "__main__":
    unittest.main()
