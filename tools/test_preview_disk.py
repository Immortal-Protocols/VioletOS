"""Checkout Preview storage, without starting QEMU."""
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
import zlib

import root_key
from preview_disk import prepare_disk


class PreviewDiskTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.image = Path(tmp.name)
        self.preview = {"VIOLET_VIEWER_RAM": "ram-path"}

    def legacy(self):
        path = prepare_disk(self.image, {})
        self.assertEqual(path.stat().st_size, 16 << 20)
        record = struct.pack("<24s4I468x", b"VioletOS data place v1\n", 28672, 4096, 0, 1)
        with path.open("r+b") as f:
            f.seek(1122 * 512)
            f.write((record + struct.pack("<I", zlib.crc32(record))) * 2)
            for offset in [0, 2 << 20, 14 << 20]:
                f.seek(offset)
                f.write(bytes([(offset >> 20) + 1]) * 512)
        Path(str(path) + ".rootkey").write_bytes(root_key.blob(bytes(range(32))))
        Path(str(path) + ".packages").write_bytes(b"fixture")
        return path

    def test_defaults_and_override(self):
        override = self.image / "custom.disk"
        self.assertEqual(prepare_disk(self.image, dict(self.preview, VIOLET_EMULATOR_DISK=str(override))), override)
        self.assertEqual(override.stat().st_size, 1 << 30)
        self.assertFalse((self.image / "stopwatch.disk").exists())
        self.assertEqual(prepare_disk(self.image, self.preview).stat().st_size, 1 << 30)

    def test_empty_and_missing_key(self):
        path = prepare_disk(self.image, {})
        prepare_disk(self.image, self.preview)
        self.assertEqual(path.stat().st_size, 1 << 30)
        path.unlink()
        path = self.legacy()
        Path(str(path) + ".rootkey").unlink()
        with self.assertRaises(RuntimeError):
            prepare_disk(self.image, self.preview)
        self.assertEqual(path.stat().st_size, 16 << 20)

    def test_upgrade_and_reopen(self):
        path = self.legacy()
        original = path.read_bytes()
        self.assertEqual(prepare_disk(self.image, self.preview), path)
        self.assertEqual(path.stat().st_size, 1 << 30)
        with path.open("rb") as f:
            self.assertEqual(f.read(512), original[:512])
            f.seek(1122 * 512)
            record = f.read(512)
            self.assertEqual(f.read(512), record)
            self.assertEqual(struct.unpack_from("<4I", record, 24), (1572864, 262144, 0, 1))
            self.assertEqual(zlib.crc32(record[:508]), int.from_bytes(record[508:], "little"))
            f.seek(256 << 20)
            self.assertEqual(f.read(12 << 20), original[2 << 20:14 << 20])
            f.seek(768 << 20)
            self.assertEqual(f.read(2 << 20), original[14 << 20:])
        inode = path.stat().st_ino
        prepare_disk(self.image, self.preview)
        self.assertEqual(path.stat().st_ino, inode)
        backup, = self.image.glob("stopwatch.disk.backup-*")
        self.assertEqual((backup / path.name).read_bytes(), original)
        for suffix in [".rootkey", ".packages"]:
            self.assertEqual((backup / (path.name + suffix)).read_bytes(), Path(str(path) + suffix).read_bytes())

    def test_interrupted_upgrade_and_bad_record_leave_original(self):
        path = self.legacy()
        original = path.read_bytes()
        with patch("preview_disk.os.replace", side_effect=OSError), self.assertRaises(OSError):
            prepare_disk(self.image, self.preview)
        self.assertEqual(path.read_bytes(), original)
        with path.open("r+b") as f:
            f.seek(1122 * 512)
            f.write(b"?")
        with self.assertRaises(RuntimeError):
            prepare_disk(self.image, self.preview)
        self.assertEqual(path.stat().st_size, len(original))


if __name__ == "__main__":
    unittest.main()
