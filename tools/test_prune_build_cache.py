import json
import os
from pathlib import Path
import tempfile
import unittest

import prune_build_cache as prune


class PruneBuildCache(unittest.TestCase):
    def test_the_newest_builds_of_each_component_stay(self):
        with tempfile.TemporaryDirectory() as tmp:
            cas = Path(tmp)
            for name, built in (("audio-aa", 3), ("audio-bb", 1), ("audio-cc", 2), ("package_manager-aa", 1)):
                entry = cas / "components" / name
                entry.mkdir(parents=True)
                (entry / "manifest.json").write_text("{}")
                os.utime(entry / "manifest.json", (built, built))
            (cas / "components" / "audio-dd").mkdir()  # a build that never finished
            self.assertEqual(prune.prune_builds(cas, 2), 2)
            self.assertEqual({p.name for p in (cas / "components").iterdir()}, {"audio-aa", "audio-cc", "package_manager-aa"})

    def test_outputs_a_manifest_names_stay(self):
        with tempfile.TemporaryDirectory() as tmp:
            cas = Path(tmp)
            (cas / "manifests").mkdir()
            (cas / "blobs").mkdir()
            kept, old = "a" * 64, "b" * 64
            (cas / "manifests" / "one.json").write_text(json.dumps({"blob": kept, "deps": []}))
            for blob in (kept, old):
                (cas / "blobs" / blob).write_bytes(b"")
            self.assertEqual(prune.prune_tests(cas), 1)
            self.assertEqual([p.name for p in (cas / "blobs").iterdir()], [kept])
            self.assertEqual(prune.prune_tests(cas / "none"), 0)


if __name__ == "__main__":
    unittest.main()
