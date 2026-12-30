"""Standard Agent build defaults and immutable support asset staging."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import agent_support as support
import vbundle
import publish_ota


class AgentSupport(unittest.TestCase):
    def bundle(self, root, name):
        folder = root / name
        folder.mkdir()
        (folder / "run.py").write_text("#!/bin/python3\n")
        path = root / (name + ".vbdl")
        path.write_bytes(vbundle.pack_bundle(folder, "run.py", "caps:\n"))
        return path

    def test_handsets_have_both_modes_without_private_build_flags(self):
        for board in ("play", "pure"):
            env = {}
            value = support.configure(env, "aarch64", board)
            self.assertEqual(env["VIOLET_PHONE_LIVE"], "1")
            self.assertEqual(env["VIOLET_CHATGPT_TRIAL"], "1")
            self.assertEqual(env["VIOLET_OPEN_LDSO"], "1")
            self.assertEqual(env["VIOLET_AUTH_BROWSER_SHA256"], value["packages"][0]["metadata_sha256"])
        for arch, board, skip in (("aarch32", "play", ()), ("aarch64", None, ()), ("aarch64", "play", ("agent",))):
            env = {}
            self.assertIsNone(support.configure(env, arch, board, skip))
            self.assertEqual(env, {})

    def test_invalid_or_incomplete_support_cannot_become_a_standard_image(self):
        good = support.manifest()
        for edit in (lambda v: v["packages"].pop(),
                     lambda v: v["packages"].append(v["packages"][0]),
                     lambda v: v["packages"][0].update(url="http://untrusted/voice"),
                     lambda v: v["packages"][0].update(bytes=513 << 20)):
            value = copy.deepcopy(good)
            edit(value)
            if len(value["packages"]) == len(good["packages"]) - 1:
                value["packages"] = [p for p in value["packages"] if p["name"] != "agent-zoey"]
            with self.assertRaises(ValueError):
                support.validate(value)

    def test_chunk_corruption_is_detected_even_when_metadata_pin_is_unchanged(self):
        with tempfile.TemporaryDirectory() as folder:
            path = self.bundle(Path(folder), "voice")
            support.bundle_identity(path)
            raw = bytearray(path.read_bytes())
            raw[-1] ^= 1
            path.write_bytes(raw)
            with self.assertRaisesRegex(ValueError, "Corrupt"):
                support.bundle_identity(path)

    def test_release_kit_preserves_exact_objects_and_contains_no_local_paths(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            inputs = {name: self.bundle(root, name) for name in support.REQUIRED}
            path = support.stage(inputs, root / "out", "https://example.test/os/support")
            value = support.manifest(path)
            self.assertEqual({r["name"] for r in value["packages"]}, support.REQUIRED)
            self.assertNotIn(folder, path.read_text())
            for row in value["packages"]:
                staged = root / "out" / row["sha256"] / (row["name"] + ".vbdl")
                self.assertEqual(staged.read_bytes(), inputs[row["name"]].read_bytes())
                self.assertIn(row["sha256"], row["url"])
            support.stage(inputs, root / "out", "https://example.test/os/support", path)

    def test_publisher_reads_the_manifest_from_the_image(self):
        text = json.dumps(support.manifest()).encode()
        name = b"etc/agent-support.json\0"
        fields = [0, 0o100444, 0, 0, 1, 0, len(text), 0, 0, 0, 0, len(name), 0]
        header = b"070701" + b"".join(f"{n:08x}".encode() for n in fields)
        archive = header + name
        archive += bytes(-len(archive) % 4) + text
        self.assertEqual(json.loads(publish_ota._image_field(archive, name)), support.manifest())


if __name__ == "__main__":
    unittest.main()
