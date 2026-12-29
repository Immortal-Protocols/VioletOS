"""Host-only checks for private symbol storage. Never use a real release folder."""
import hashlib
import os
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import violet_symbols as vs


class ArchiveTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.root = self.base / "symbols"
        self.elf = self.base / "open.elf"
        self.elf.write_bytes(b"test debug info")
        self.vpk = self.base / "open.vpk"
        self.vpk.write_bytes(b"test signed bytes")

    def store(self):
        return vs.archive("vpk-" + vs.digest(self.vpk), self.elf, {"arch": "aarch32"}, root=self.root)

    def test_repeat_collision_and_corruption(self):
        entry = self.store()
        self.assertEqual(entry, self.store())
        self.assertEqual(self.root.stat().st_mode & 0o777, 0o700)
        info, binary = vs.read_entry(self.root, "vpk-" + vs.digest(self.vpk))
        self.assertEqual(info["arch"], "aarch32")
        self.elf.write_bytes(b"different symbols")
        with self.assertRaises(OSError):
            self.store()
        self.assertEqual(binary.read_bytes(), b"test debug info")
        binary.write_bytes(b"broken")
        with self.assertRaises(ValueError):
            vs.resolve(self.root, entry.name, [0x100000])

    def test_reject_bad_lookups(self):
        entry = self.store()
        self.vpk.write_bytes(b"different build")
        with self.assertRaises(FileNotFoundError):
            vs.resolve(self.root, "vpk-" + vs.digest(self.vpk), [0x100000])
        for key, addr in [(entry.name, -1), (entry.name, 2**32), ("../file", 1)]:
            with self.assertRaises(ValueError):
                vs.resolve(self.root, key, [addr])

    def test_pair_factory_package_with_debug_elf(self):
        # Factory-only package_manager (9), with 8 bytes of code page padding omitted.
        page = b"A" * 4088
        header = struct.pack("<4s5I", b"VPK2", 1, 9, 4096 | (8 << 20), len(page), 0)
        self.vpk.write_bytes(header + page + b"VSG1" + bytes(76))
        strings = b"\0.text\0.debug_line\0"
        data = bytearray(52)
        data[:6] = b"\x7fELF\x01\x01"
        struct.pack_into("<I", data, 32, 52)
        struct.pack_into("<3H", data, 46, 40, 3, 0)
        for name, offset, size in [(0, 172, len(strings)), (1, 172 + len(strings), 4096), (7, 0, 1)]:
            data.extend(struct.pack("<10I", name, 1, 0, 0, offset, size, 0, 0, 0, 0))
        self.elf.write_bytes(data + strings + page + bytes(8))

        def strip(args, check):
            self.assertEqual(args[1], "--only-keep-debug")
            self.assertTrue(check)
            args[-1].write_bytes(b"line tables")

        with patch.object(vs, "llvm_tool", return_value="llvm-objcopy"), patch.object(vs.subprocess, "run", strip):
            entry = vs.archive_component(self.elf, self.vpk, "qemu", "aarch32", root=self.root)
            self.assertEqual(vs.read_entry(self.root, entry.name)[1].read_bytes(), b"line tables")
            with self.assertRaisesRegex(ValueError, "architecture"):
                vs.archive_component(self.elf, self.vpk, "qemu", "aarch64", root=self.root)
            self.vpk.write_bytes(header + b"B" + page[1:] + b"VSG1" + bytes(76))
            with self.assertRaisesRegex(ValueError, "code mismatch"):
                vs.archive_component(self.elf, self.vpk, "qemu", "aarch32", root=self.root)

    def test_python_sources_are_not_copied(self):
        for preamble, shift in [("", 1), ("#!/bin/python3 -B\n", 0)]:
            code = preamble + "raise ValueError('private details')\n"
            data = vs.python_image(code, root=self.root)
            key = "python-" + hashlib.sha256(data).hexdigest()
            recorded = vs.resolve(self.root, key, [shift + 1])
            self.assertIn("main.py:1 ", recorded)
            self.assertIn(hashlib.sha256(code.encode()).hexdigest(), recorded)
            for file in (self.root / key).iterdir():
                self.assertNotIn(b"private details", file.read_bytes())
            for line in [0, shift, 3]:
                with self.assertRaises(ValueError):
                    vs.resolve(self.root, key, [line])

    def test_js_concatenation_maps_boundary_columns_without_source(self):
        parts = [("platform-render.js", "abc\n💡".encode()), ("game.js", b"secret();\r\nxy"),
                 ("target-loop.js", b"loop()")]
        folder = vs.javascript_map(parts, root=self.root)
        key = "js-" + hashlib.sha256(b"".join(data for _, data in parts)).hexdigest()
        self.assertEqual(folder.name, key)
        self.assertIn("game.js:1:0 ", vs.resolve(self.root, key, [2, 2]))
        self.assertIn("game.js:2:1 ", vs.resolve(self.root, key, [3, 1]))
        self.assertIn("target-loop.js:1:0 ", vs.resolve(self.root, key, [3, 2]))
        self.assertNotIn("secret", (folder / "source.json").read_text())
        with self.assertRaises(ValueError):
            vs.resolve(self.root, key, [3, 8])
        with self.assertRaises(ValueError):
            vs.javascript_map([("/tmp/secret", b"x")], root=self.root)

    def test_directory_script_keeps_the_interpreters_line_numbers(self):
        contents = b"print(42)\r\nraise ValueError\r\n"
        key = vs.python_source(contents, root=self.root)
        self.assertIn("main.py:2 ", vs.resolve(self.root, key, [2]))
        self.assertIn(hashlib.sha256(contents).hexdigest(), vs.resolve(self.root, key, [2]))
        with self.assertRaises(ValueError):
            vs.resolve(self.root, key, [3])

    def test_cross_file_crlf_and_invalid_columns(self):
        path = vs.javascript_map([("platform-render.js", b"a\r"), ("game.js", b"\nbc")], root=self.root)
        self.assertIn("game.js:2:0 ", vs.resolve(self.root, path.name, [2, 0]))
        with self.assertRaises(ValueError):
            vs.resolve(self.root, path.name, [1, 25])

    def test_verified_lazy_app_alias_does_not_guess_by_name_or_prefix(self):
        data = b"a"*65536 + b"xyz"
        alias = vs.bundle_program_id(data)
        self.assertEqual(alias, "3e6972364aebc1a0090ac1edb3ce4cfd2ff21872d2aef5befd55a6c1a1e3582a")
        self.assertNotEqual(alias, vs.bundle_program_id(data + b"\0"))
        self.assertNotEqual(alias, vs.bundle_program_id(data[:-1] + b"b"))
        key = "app-" + hashlib.sha256(data).hexdigest()
        meta = {"arch": "aarch64", "vbdl_code": alias}
        vs.archive(key, self.elf, {"arch": "aarch64"}, root=self.root)
        vs.archive(key, self.elf, meta, root=self.root)
        with self.assertRaisesRegex(FileExistsError, "ambiguous"):
            vs.archive(key, self.elf, dict(meta, vbdl_code="0"*64), root=self.root)
        self.assertEqual(vs.app_key(self.root, "app-" + alias), key)
        self.assertEqual(vs.app_key(self.root, key), key)
        with self.assertRaisesRegex(ValueError, "Invalid symbol ID"):
            vs.resolve(self.root, "app-" + alias[:8], [1])
        vs.archive("app-" + "1"*64, self.elf, meta, root=self.root)
        with self.assertRaisesRegex(ValueError, "Ambiguous"):
            vs.app_key(self.root, "app-" + alias)

    def test_relink_accepts_only_private_llvm_suffix_changes(self):
        key = "app-" + "a"*64
        meta = {"arch": "aarch64", "vbdl_code": "b"*64}
        first = b"DWARF\n0004 0030 t work.llvm.1737\n0008 0010 b .Lswitch.table.llvm.1737.576"
        self.elf.write_bytes(first)
        vs.archive(key, self.elf, meta, root=self.root)

        def copy(args, check):
            self.assertEqual(args[1:3], ["--remove-section=.symtab", "--remove-section=.strtab"])
            args[-1].write_bytes(args[-2].read_bytes().split(b"\n")[0])

        def names(args):
            self.assertEqual(args[1], "-anS")
            return args[-1].read_bytes().split(b"\n", 1)[1]

        with patch.object(vs, "llvm_tool", side_effect=lambda name: name), \
                patch.object(vs.subprocess, "run", copy), patch.object(vs.subprocess, "check_output", names):
            self.elf.write_bytes(first.replace(b"1737", b"218"))
            vs.archive(key, self.elf, meta, root=self.root)
            for before, after in [(b"DWARF", b"other"), (b"0004", b"0008"), (b"work", b"wrong"),
                                  (b"0030", b"0001"), (b" t ", b" b "), (b"1737", b"changed"), (b".576", b".577")]:
                self.elf.write_bytes(first.replace(before, after))
                with self.assertRaisesRegex(FileExistsError, "ambiguous"):
                    vs.archive(key, self.elf, meta, root=self.root)
        self.assertEqual(vs.read_entry(self.root, key)[1].read_bytes(), first)

    def test_only_source_line_changed_produces_a_distinct_app_id(self):
        # Keep machine code fixed while a mapped line moves in the same file.
        header = b"\x7fELF\x02\x01" + bytes(12) + b"\xb7\x00"
        self.elf.write_bytes(header + b"code")
        def copy(args, check):
            if args[1] == "--only-keep-debug":
                args[-1].write_bytes(b".debug_line\0private/path:" + line)
            elif args[1] == "--remove-section=.symtab":
                args[-1].write_bytes(args[-2].read_bytes())
            else:
                self.assertEqual(args[1], "--strip-all")
                self.assertTrue(args[2].startswith("--add-section=.violet.id="))
                marker = Path(args[2].split("=", 2)[2]).read_bytes()
                self.assertEqual(len(marker), 32)
                args[-1].write_bytes(args[-2].read_bytes() + marker)
        ids = []
        with patch.object(vs, "llvm_tool", return_value="llvm-objcopy"), patch.object(vs.subprocess, "run", copy):
            for line in (b"1", b"4", b"1"):
                app, key = vs.split_elf(self.elf, "aarch64", "app", root=self.root)
                self.assertNotIn(b"private/path", app)
                self.assertEqual(key, "app-" + hashlib.sha256(app).hexdigest())
                self.assertTrue(vs.read_entry(self.root, key)[1].read_bytes().endswith(b":" + line))
                ids.append(key)
        self.assertNotEqual(ids[0], ids[1])
        self.assertEqual(ids[0], ids[2])

    def test_wrong_architecture_before_using_host_tools(self):
        self.elf.write_bytes(b"\x7fELF\x02\x01" + bytes(12) + b"\xb7\x00")
        with self.assertRaisesRegex(ValueError, "architecture"):
            vs.split_elf(self.elf, "aarch32", "app", root=self.root)

    def test_preview_rebuild_uses_its_own_output_and_settings(self):
        commit = "a" * 40
        with patch.object(vs.subprocess, "check_output", side_effect=[commit, "", commit, ""]), \
                patch.object(vs.subprocess, "run") as run:
            with self.assertRaisesRegex(ValueError, "No exact artifact"):
                vs.rebuild("preview", commit, "app-" + "0"*64, [0])
            self.assertEqual(run.call_args.args[0][2:], ["qemu", "--out", "build/sel4/rebuild-preview"])
            env = run.call_args.kwargs["env"]
            self.assertEqual(env["VIOLET_EMULATOR_STUDIO_DEFAULT"], "1")
            self.assertEqual(env["VIOLET_OPEN_LDSO"], "1")

    def test_rebuild_uses_only_clean_current_commit_and_fixed_commands(self):
        commit = "3"*40
        key = "core-" + "b"*64
        with patch.object(vs.subprocess, "run") as run:
            for target, claimed in [("qemu;exit", commit), ("qemu", "HEAD")]:
                with self.assertRaises(ValueError):
                    vs.rebuild(target, claimed, key, [1])
            for reply in [[commit + "\n", " M source"], ["0"*40]]:
                with patch.object(vs.subprocess, "check_output", side_effect=reply):
                    with self.assertRaisesRegex(ValueError, "clean checkout"):
                        vs.rebuild("qemu", commit, key, [1])
            run.assert_not_called()
            with patch.object(vs.subprocess, "check_output", side_effect=[commit, "", commit, ""]), \
                    patch.dict(os.environ, VIOLET_RELEASE="1", VIOLET_SIGN_COMMAND="unused"):
                with self.assertRaisesRegex(ValueError, "No exact artifact match"):
                    vs.rebuild("qemu", commit, key, [1])
                env = run.call_args.kwargs["env"]
                self.assertEqual(env["VIOLET_RELEASE"], "0")
                self.assertNotIn("VIOLET_SIGN_COMMAND", env)
                self.assertFalse(Path(env["VIOLET_SYMBOL_DIR"]).exists())

    def test_vpk_rebuild_compares_all_bytes_apart_from_signing_trailer(self):
        payload = struct.pack("<4s5I", b"VPK2", 1, 9, 4, 4, 0) + b"test"
        one = payload + b"VSG1" + b"a"*76
        self.vpk.write_bytes(payload + b"VSG1" + b"b"*76)
        rebuilt = "vpk-" + hashlib.sha256(one).hexdigest()
        vs.archive(rebuilt, self.elf, {"payload_sha256": hashlib.sha256(payload).hexdigest()}, root=self.root)
        self.assertEqual(vs.matching_package(self.root, "vpk-" + vs.digest(self.vpk), self.vpk), rebuilt)
        with self.assertRaisesRegex(ValueError, "Shipped package mismatch"):
            vs.matching_package(self.root, rebuilt, self.vpk)
        self.vpk.write_bytes(self.vpk.read_bytes().replace(b"test", b"diff"))
        with self.assertRaisesRegex(ValueError, "payload differs"):
            vs.matching_package(self.root, "vpk-" + vs.digest(self.vpk), self.vpk)

    def test_private_storage_required(self):
        self.root.mkdir()
        self.root.chmod(0o755)
        with self.assertRaises(ValueError):
            self.store()

    def test_mac_requires_same_uuid_and_arch(self):
        with patch.object(vs, "macho_id", side_effect=["mac-" + "1"*32, "mac-" + "2"*32]):
            with self.assertRaisesRegex(ValueError, "UUID mismatch"):
                vs.archive_mac(self.base / "Violet Agent.app", "test", root=self.root)
        with patch.object(vs.subprocess, "check_output", return_value="UUID: " + "0"*32 + " (x86_64) foo"):
            with self.assertRaises(ValueError):
                vs.macho_id(self.elf)


if __name__ == "__main__":
    unittest.main()
