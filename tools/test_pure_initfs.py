"""The VLZ1 wire format, archive bounds and selection in build_initfs.py."""
import gzip
import hashlib
import json
import lzma
import struct
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import agent_release  # noqa: E402
import agent_support  # noqa: E402
import build_initfs  # noqa: E402
import phone_image  # noqa: E402
import publish_ota  # noqa: E402
import pure_initfs  # noqa: E402


class PureInitfs(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Keep unrelated binary contents, paths and permissions intact.
        cls.archive = (build_initfs.entry("bin/python3", bytes(range(256)) * 24, 0o100755)
                       + build_initfs.entry("apps/bitchat", b"abc" * 1000, 0o100755)
                       + build_initfs.entry("TRAILER!!!", b"", 0))
        cls.blob = pure_initfs.pack(cls.archive)
        cls.stream = cls.blob[44:]

    def test_raw_lzma1_and_original_archive_digest(self):
        magic, packed, size, digest = struct.unpack("<4sII32s", self.blob[:44])
        self.assertEqual((magic, packed, size), (b"VLZ1", len(self.stream), len(self.archive)))
        self.assertEqual(digest, hashlib.sha256(self.archive).digest())
        filters = [{"id": lzma.FILTER_LZMA1, "dict_size": 64 << 20, "lc": 3, "lp": 0, "pb": 2}]
        self.assertEqual(lzma.decompress(self.stream, format=lzma.FORMAT_RAW, filters=filters), self.archive)
        self.assertEqual(pure_initfs.unpack(self.blob), self.archive)

    def boot_image(self, ramdisk):
        page = 4096
        header = bytearray(3 * page)
        header[:8] = b"ANDROID!"
        struct.pack_into("<II", header, 36, page, 2)
        struct.pack_into("<I", header, 1644, phone_image.V2_HEADER_SIZE)
        for field in (8, 16):
            struct.pack_into("<I", header, field, 1)
        kernel = bytes(56) + b"ARM\x64" + bytes(4)
        return phone_image.aarch64_v2(header, ramdisk, kernel)

    def test_ramdisk_survives_v2_alignment_and_storage_boundaries(self):
        payload = self.boot_image(self.blob)
        disk = phone_image.handset_storage(payload)
        self.assertEqual(phone_image.v2_payload_length(disk), len(payload))
        self.assertTrue(disk[16 << 20:].startswith(b"VioletOS XT2163DL boot_b storage v1"))
        length, = struct.unpack_from("<I", disk, 16)
        self.assertEqual(length, len(self.blob))
        self.assertEqual(pure_initfs.archive_from_image(disk), self.archive)
        with self.assertRaisesRegex(ValueError, "storage window"):
            phone_image.handset_storage(bytes((16 << 20) + 1))

    def test_release_and_support_tools_read_the_actual_ramdisk(self):
        commit = "a" * 40
        pin = "release/2026-12-28@" + commit
        support = agent_support.manifest()
        stamp = (build_initfs.entry("etc/violet-commit", commit.encode(), 0o100444)
                 + build_initfs.entry("etc/violet-release", pin.encode(), 0o100444)
                 + build_initfs.entry("etc/agent-support.json", json.dumps(support).encode(), 0o100444))
        packed = pure_initfs.pack(stamp + self.archive)
        boot = bytearray(self.boot_image(packed))
        # A valid copy in the kernel page must not override the actual section.
        boot[4096:4096 + len(self.blob)] = self.blob
        for image in (packed, bytes(boot)):
            self.assertEqual(publish_ota.image_commit(image), commit)
            publish_ota.check_source(image, pin)
            self.assertEqual(agent_release.image_manifest(image), support)
        with self.assertRaisesRegex(ValueError, "multiple"):
            agent_release.image_manifest(pure_initfs.pack(stamp + stamp + self.archive))
        boot[8192 + 12] ^= 1
        for reader in (publish_ota.image_commit, agent_release.image_manifest):
            with self.assertRaisesRegex(ValueError, "digest"):
                reader(bytes(boot))

    def test_packed_files_inside_the_ramdisk_are_not_a_support_manifest(self):
        support = agent_support.manifest()
        manifest = build_initfs.entry("etc/agent-support.json", json.dumps(support).encode(), 0o100444)
        nested = build_initfs.encode_archive(bytearray(manifest + self.archive), True, "aarch64", "play")
        archive = build_initfs.entry("etc/sample.vgz", nested, 0o100444) + self.archive
        self.assertIsNone(agent_release.image_manifest(pure_initfs.pack(archive)))
        self.assertEqual(agent_release.image_manifest(pure_initfs.pack(manifest + archive)), support)

    def test_only_the_compressed_pure_aarch64_path_changes(self):
        for arch in ("aarch64", "aarch32"):
            for board in ("pure", "play", None):
                with self.subTest(arch=arch, board=board):
                    raw = build_initfs.encode_archive(bytearray(self.archive), False, arch, board)
                    self.assertEqual(raw, self.archive)
                    blob = build_initfs.encode_archive(bytearray(self.archive), True, arch, board)
                    if arch == "aarch64" and board == "pure":
                        self.assertEqual(blob, self.blob)
                    else:
                        self.assertEqual(blob[:8], b"VGZ1" + struct.pack("<I", len(blob) - 8))
                        self.assertEqual(gzip.decompress(blob[8:]), self.archive)

    def test_one_complete_stream_with_mandatory_end_marker(self):
        for stream in (self.stream[:-1], self.stream[:-5], self.stream + b"\0",
                       self.stream * 2, b"not compressed"):
            # Fix the declared length to isolate the stream validation.
            data = b"VLZ1" + struct.pack("<I", len(stream)) + self.blob[8:44] + stream
            with self.subTest(length=len(stream)), self.assertRaises(ValueError):
                pure_initfs.unpack(data)

    def test_header_size_and_digest_are_checked(self):
        with self.assertRaisesRegex(ValueError, "newc"):
            pure_initfs.unpack(pure_initfs.pack(b"not an archive"))
        wrong_hash = self.blob[:12] + bytes(32) + self.stream
        invalid = [b"", self.blob[:43], self.blob[:44], b"XXXX" + self.blob[4:],
                   self.blob[:-1], self.blob + b"\0", wrong_hash]
        for size in (0, len(self.archive) - 1, len(self.archive) + 1, (96 << 20) + 1, 0xffffffff):
            invalid.append(self.blob[:8] + struct.pack("<I", size) + self.blob[12:])
        for i, data in enumerate(invalid):
            with self.subTest(case=i), self.assertRaises(ValueError):
                pure_initfs.unpack(data)

    def test_limits_include_the_header_and_precede_decompression(self):
        self.assertEqual((pure_initfs.MAX_PACKED, pure_initfs.MAX_OUTPUT), (16 << 20, 96 << 20))
        with mock.patch.object(pure_initfs, "MAX_PACKED", len(self.blob)):
            self.assertEqual(pure_initfs.unpack(pure_initfs.pack(self.archive)), self.archive)
        with mock.patch.object(pure_initfs, "MAX_PACKED", len(self.blob) - 1):
            with self.assertRaises(ValueError):
                pure_initfs.pack(self.archive)
            with mock.patch.object(lzma, "LZMADecompressor") as decoder, self.assertRaises(ValueError):
                pure_initfs.unpack(self.blob)
            decoder.assert_not_called()
        with mock.patch.object(pure_initfs, "MAX_OUTPUT", len(self.archive) - 1):
            with self.assertRaises(ValueError):
                pure_initfs.pack(self.archive)
            with mock.patch.object(lzma, "LZMADecompressor") as decoder, self.assertRaises(ValueError):
                pure_initfs.unpack(self.blob)
            decoder.assert_not_called()


if __name__ == "__main__":
    unittest.main()
