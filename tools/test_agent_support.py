"""Standard Agent defaults and offline immutable support kits."""
import copy
import json
from pathlib import Path
import subprocess
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import agent_support as support
import vbundle


def bundle(root, name, content=b"#!/bin/python3\n"):
    folder = root / (name + "-src")
    folder.mkdir(exist_ok=True)
    (folder / "run.py").write_bytes(content)
    path = root / (name + ".vbdl")
    path.write_bytes(vbundle.pack_bundle(folder, "run.py", "caps:\n"))
    return path


class AgentSupport(unittest.TestCase):
    def test_voice_choices_ship_without_replacing_factory_pack(self):
        from build_initfs import add_voice_extras
        files = {}
        add_voice_extras(files)
        self.assertEqual({key for key in files if key.endswith(".safetensors")},
                         {f"etc/voice-extras/{name}.safetensors" for name in ("bryony", "easton", "spencer")})
        for data, mode in files.values():
            self.assertTrue(data)
            self.assertEqual(mode, 0o100444)
        base = json.loads((support.ROOT / "image/phone-voice-files.json").read_text())["files"]
        self.assertIn("zoey.safetensors", base)
        self.assertFalse({Path(key).name for key in files} & base.keys())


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
                     lambda v: v["packages"][0].update(file="../outside.vbdl"),
                     lambda v: v["packages"][0].update(file="/absolute.vbdl"),
                     lambda v: v["packages"][0].update(package="unversioned"),
                     lambda v: v["packages"][0].update(url="unexpected"),
                     lambda v: v["packages"][0].update(bytes=513 << 20)):
            value = copy.deepcopy(good)
            edit(value)
            with self.assertRaises(ValueError):
                support.validate(value)

    def test_chunk_corruption_is_detected_even_when_metadata_pin_is_unchanged(self):
        with tempfile.TemporaryDirectory() as folder:
            path = bundle(Path(folder), "voice")
            support.bundle_identity(path)
            raw = bytearray(path.read_bytes())
            raw[-1] ^= 1
            path.write_bytes(raw)
            with self.assertRaisesRegex(ValueError, "Corrupt"):
                support.bundle_identity(path)

    def test_local_kit_preserves_exact_objects_and_contains_no_host_paths(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            inputs = {name: bundle(root, name) for name in support.REQUIRED}
            path = support.stage(inputs, root / "out")
            value = support.manifest(path)
            self.assertEqual({r["name"] for r in value["packages"]}, support.REQUIRED)
            self.assertNotIn(folder, path.read_text())
            for row in value["packages"]:
                staged = root / "out" / row["file"]
                self.assertEqual(staged.read_bytes(), inputs[row["name"]].read_bytes())
                self.assertEqual(len(row["package"]), 12)
                self.assertEqual(row["package"], support.PREFIX[row["name"]] + row["sha256"][:9])
            support.stage(inputs, root / "out", path)

    def test_generated_runtime_rows_have_compiler_checked_binary_pins(self):
        value = support.manifest()
        source = support.rust_source(value)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "rows.rs"
            path.write_text("#![no_std]\n" + source)
            tool = shutil.which("rustc")
            if not tool:
                self.skipTest("host rustc unavailable")
            subprocess.run([tool, str(path), "--crate-type", "lib", "--emit", "metadata", "-o", str(Path(folder) / "rows.rmeta")], check=True, capture_output=True)

    def test_local_paths_cannot_follow_an_object_link_out_of_the_kit(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            row = support.manifest()["packages"][0]
            path = root / row["file"]
            path.parent.mkdir(parents=True)
            path.symlink_to(Path(folder).parent / "outside.vbdl")
            with self.assertRaisesRegex(ValueError, "escapes"):
                support.object_path(root, row)


if __name__ == "__main__":
    unittest.main()
