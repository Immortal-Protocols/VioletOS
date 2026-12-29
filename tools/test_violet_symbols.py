"""Host-only checks for private symbol storage. Never use a real release folder."""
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
