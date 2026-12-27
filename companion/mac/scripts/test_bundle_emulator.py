#!/usr/bin/env python3
"""Host unit tests for companion/mac/scripts/bundle_emulator.py and qemu_emulator.lock.json."""
from __future__ import annotations

import json
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))

import bundle_emulator as be
import mac_build_utils as mbu


class BundleEmulatorTests(unittest.TestCase):
    def test_macho_parser_rejects_non_macho_and_matches_otool(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            fake_class = Path(tmp) / "Fake.class"
            # Java .class magic shares 0xCAFEBABE with FAT Mach-O
            fake_class.write_bytes(b"\xca\xfe\xba\xbe\x00\x00\x00\x3d" + b"\x00" * 64)
            self.assertIsNone(mbu.inspect_macho(fake_class))
        sys_bin = Path("/usr/bin/true")
        if sys.platform == "darwin" and sys_bin.is_file():
            import re, subprocess
            got = mbu.inspect_macho(sys_bin)
            self.assertIsNotNone(got)
            # macOS's own lipo and otool: another toolchain's earlier on PATH (an older cctools
            # otool lists every architecture of a universal file, not the host's) is not the reference.
            lipo, otool = (f"/usr/bin/{tool}" if Path(f"/usr/bin/{tool}").is_file() else tool for tool in ("lipo", "otool"))
            archs = subprocess.check_output([lipo, "-archs", str(sys_bin)], text=True).split()
            self.assertEqual(got["archs"], archs)
            otool_l = subprocess.check_output([otool, "-L", str(sys_bin)], text=True).splitlines()[1:]
            libs = [l.strip().split(" (")[0] for l in otool_l if l.strip()]
            self.assertEqual(got["libs"], libs)
    def test_lockfile_structure_and_pins(self) -> None:
        lock = be.load_lockfile()
        self.assertEqual(lock["schema_version"], 1)
        self.assertEqual(lock["host_arch"], "arm64")
        self.assertEqual(lock["min_macos"], "15.0")
        self.assertEqual(lock["qemu_formula"], "qemu")
        bottles = lock["bottles"]
        self.assertIn("qemu", bottles)
        self.assertGreaterEqual(len(bottles), 20)
        for name, info in bottles.items():
            self.assertEqual(len(info["sha256"]), 64, f"invalid sha256 for {name}")
            self.assertTrue(info["url"].startswith("https://ghcr.io/"), f"unexpected url for {name}")
            self.assertIn(info["bottle_tag"], ("arm64_sequoia", "all"))
            self.assertTrue(info["license"], f"missing license for {name}")

    def test_entitlements_plist_has_jit_and_hypervisor(self) -> None:
        import plistlib

        data = plistlib.loads(be.QEMU_ENTITLEMENTS_PATH.read_bytes())
        self.assertTrue(data.get("com.apple.security.cs.allow-jit"))
        self.assertTrue(data.get("com.apple.security.cs.allow-unsigned-executable-memory"))
        self.assertTrue(data.get("com.apple.security.hypervisor"))

    def test_manifest_and_refresh(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp) / "Test.app"
            helpers = app / "Contents" / "Helpers" / "emulator"
            image_dir = app / "Contents" / "Resources" / "Emulator" / "image"
            helpers.mkdir(parents=True)
            image_dir.mkdir(parents=True)

            qemu_bin = helpers / "qemu-system-aarch64"
            qemu_bin.write_bytes(b"fake-qemu-v1")
            (image_dir / "qemu64.json").write_text(
                json.dumps({"board": "qemu64", "image": "qemu64.bin", "cores": 4}),
                encoding="utf-8",
            )
            (image_dir / "qemu64.bin").write_bytes(b"fake-kernel")
            (image_dir / "initfs.cpio").write_bytes(b"fake-initfs")

            manifest = be._compute_manifest(app, qemu_version="11.1.4", image_version="v1-abc")
            manifest_path = app / "Contents" / "Resources" / "Emulator" / "manifest.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")

            self.assertEqual(manifest["schemaVersion"], 1)
            self.assertEqual(manifest["qemuBinary"], "../../Helpers/emulator/qemu-system-aarch64")
            self.assertEqual(manifest["sha256"]["qemuBinary"], be.sha256_file(qemu_bin))

            # Simulate re-signing changing the binary bytes and refreshing manifest
            qemu_bin.write_bytes(b"fake-qemu-v2-signed")
            be.refresh_manifest(app)
            refreshed = json.loads(manifest_path.read_text(encoding="utf-8"))
            self.assertEqual(refreshed["sha256"]["qemuBinary"], be.sha256_file(qemu_bin))

    @staticmethod
    def _make_cpio_newc(entries: list[tuple[str, bytes, int]]) -> bytes:
        out = bytearray()
        for idx, (name, payload, mode) in enumerate(entries, start=1):
            name_bytes = name.encode("utf-8") + b"\x00"
            hdr = (
                f"070701{idx:08x}{mode:08x}00000000000000000000000100000000"
                f"{len(payload):08x}00000000000000000000000000000000{len(name_bytes):08x}00000000"
            ).encode("ascii")
            out.extend(hdr)
            out.extend(name_bytes)
            while len(out) % 4:
                out.append(0)
            out.extend(payload)
            while len(out) % 4:
                out.append(0)
        trailer_name = b"TRAILER!!!\x00"
        hdr = f"070701000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000{len(trailer_name):08x}00000000".encode("ascii")
        out.extend(hdr)
        out.extend(trailer_name)
        while len(out) % 4:
            out.append(0)
        return bytes(out)

    @staticmethod
    def _loader(machine: int = 183, kind: int = 3, interp: bool = False) -> bytes:
        # ELF64 PIE with a single executable load segment and optional PT_INTERP.
        offset = 64 + 56 * (1 + interp)
        header = struct.pack("<16sHHIQQQIHHHHHH", b"\x7fELF\x02\x01\x01", kind, machine, 1,
                             0x10000 + offset, 64, 0, 0, 64, 56, 1 + interp, 0, 0, 0)
        load = struct.pack("<IIQQQQQQ", 1, 5, 0, 0x10000, 0, offset + 4, offset + 4, 4096)
        other = struct.pack("<IIQQQQQQ", 3, 4, offset, 0, 0, 4, 4, 1) if interp else b""
        return header + load + other + b"xyz\0"

    def test_preview_needs_a_runnable_aarch64_loader(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            image = Path(tmp) / "initfs.cpio"
            name = "lib/ld-musl-aarch64.so.1"
            valid = (name, self._loader(), 0o100755)
            image.write_bytes(self._make_cpio_newc([valid]))
            self.assertIsNone(be.preview_loader_problem(image))
            for entries in ([], [valid, valid], [(name, valid[1], 0o100644)],
                            [(name, valid[1], 0o120777)], [("apps/" + name, valid[1], valid[2])]):
                image.write_bytes(self._make_cpio_newc(entries))
                self.assertIn("make mac-emulator-image", be.preview_loader_problem(image))
            for bad in (b"", valid[1][:-1], self._loader(machine=62),
                        self._loader(kind=2), self._loader(interp=True)):
                image.write_bytes(self._make_cpio_newc([(name, bad, valid[2])]))
                self.assertIn(name, be.preview_loader_problem(image))

    def test_reused_image_without_loader_stops_before_staging(self) -> None:
        with tempfile.TemporaryDirectory() as tmp, patch.object(be, "stage_qemu") as stage:
            root = Path(tmp)
            (root / "Contents").mkdir()
            (root / "qemu64.json").write_text("{}")
            (root / "qemu64.bin").write_bytes(b"image")
            (root / "initfs.cpio").write_bytes(self._make_cpio_newc([("bin/python3", b"python", 0o100755)]))
            with self.assertRaisesRegex(SystemExit, "ld-musl-aarch64"):
                be.bundle_emulator(root, cache_dir=root, image_dir=root, fetch=False, sign_identity=None,
                                   hardened_runtime=False, timestamp=False, required_builtins=[])
            stage.assert_not_called()

    def test_initfs_builtin_app_parity_detection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base_entries = [
                ("apps/.home", b"settings\tSettings\nstore\tStore\n", 0o100644),
                ("apps/.manifests", b"", 0o100644),
                ("apps/home", b"\x7fELF", 0o100755),
                ("apps/settings", b"\x7fELF", 0o100755),
                ("apps/store", b"\x7fELF", 0o100755),
            ]
            old_initfs = Path(tmp) / "old-initfs.cpio"
            old_initfs.write_bytes(self._make_cpio_newc(base_entries))
            self.assertEqual(be.list_initfs_builtin_apps(old_initfs), ["home", "settings", "store"])
            self.assertEqual(
                be.check_builtin_parity(old_initfs, "settings,store,violet3d,wireguard"),
                ["violet3d", "wireguard"],
            )

            # Adding violet3d and wireguard executables (without forcing them into unpaired apps/.home)
            # satisfies built-in parity while keeping unpaired Home unchanged.
            v22_entries = base_entries + [
                ("apps/violet3d", b"\x7fELF", 0o100755),
                ("apps/wireguard", b"\x7fELF", 0o100755),
            ]
            v22_initfs = Path(tmp) / "v22-initfs.cpio"
            v22_initfs.write_bytes(self._make_cpio_newc(v22_entries))
            self.assertEqual(
                be.list_initfs_builtin_apps(v22_initfs),
                ["home", "settings", "store", "violet3d", "wireguard"],
            )
            self.assertEqual(
                be.check_builtin_parity(v22_initfs, ["settings", "store", "violet3d", "wireguard"]),
                [],
            )

            # Manifest records builtinApps and verify_bundled_emulator flags missing required built-ins
            app = Path(tmp) / "Parity.app"
            helpers = app / "Contents" / "Helpers" / "emulator"
            image_dir = app / "Contents" / "Resources" / "Emulator" / "image"
            helpers.mkdir(parents=True)
            image_dir.mkdir(parents=True)
            qemu_dst = helpers / "qemu-system-aarch64"
            # A minimal arm64 Mach-O header keeps the fixture identical on Linux and macOS.
            qemu_dst.write_bytes(struct.pack("<8I", 0xFEEDFACF, 0x0100000C, 0, 2, 0, 0, 0, 0))
            qemu_dst.chmod(0o755)
            (image_dir / "qemu64.json").write_text(
                json.dumps({"board": "qemu64", "image": "qemu64.bin", "cores": 4}),
                encoding="utf-8",
            )
            (image_dir / "qemu64.bin").write_bytes(b"fake-kernel")
            (image_dir / "initfs.cpio").write_bytes(old_initfs.read_bytes())

            manifest = be._compute_manifest(app, qemu_version="11.1.4", image_version="v22-test")
            self.assertEqual(manifest["builtinApps"], ["home", "settings", "store"])
            (app / "Contents" / "Resources" / "Emulator" / "manifest.json").write_text(
                json.dumps(manifest), encoding="utf-8"
            )
            # This header can be inspected but cannot execute QEMU's version command.
            version = [str(qemu_dst.resolve()), "--version"]
            with patch.object(be.subprocess, "run", return_value=be.subprocess.CompletedProcess(
                version, 0, stdout="QEMU emulator version 11.1.4", stderr=""
            )) as run:
                rep_missing = be.verify_bundled_emulator(
                    app, skip_codesign=True, required_builtins="violet3d,wireguard"
                )
            run.assert_called_once()
            self.assertEqual(run.call_args.args[0], version)
            self.assertFalse(rep_missing["passed"])
            self.assertTrue(any("ld-musl-aarch64" in p for p in rep_missing["problems"]))
            self.assertTrue(
                any("violet3d, wireguard" in p for p in rep_missing["problems"]),
                f"expected missing builtins problem, got: {rep_missing['problems']}",
            )


if __name__ == "__main__":
    unittest.main()
