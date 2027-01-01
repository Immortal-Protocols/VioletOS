#!/usr/bin/env python3
"""Tests for tools/store_sign.py: real P-256 keys and signatures via openssl."""
import hashlib
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import store_sign  # noqa: E402

# The same value runtime/open/install_review.rs `developer_message` gives
# (asserted in tests/integration/scenarios/integrity.rs).
VECTOR = "1a11d53f612484b1af924af0b546e5b443224a5d2e58ac66bdf2392335699b4a"


class StoreSign(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.key = self.dir / "release.pem"
        self.public = store_sign.keygen(self.key)

    def tearDown(self):
        self.tmp.cleanup()

    def test_message_matches_the_runtime(self):
        self.assertEqual(store_sign.message(34, bytes([0xab] * 32)).hex(), VECTOR)

    def test_key_is_private_and_not_replaced(self):
        self.assertEqual(self.key.stat().st_mode & 0o777, 0o600)
        self.assertEqual(len(self.public), 65)
        with self.assertRaises(FileExistsError):
            store_sign.keygen(self.key)

    def test_signature_verifies_only_for_its_file_repository_and_key(self):
        line = store_sign.sign(self.key, b"app v1", 34)
        self.assertEqual(store_sign.verify(line, b"app v1", 34), hashlib.sha256(self.public).digest())
        for artifact, repo in [(b"app v2", 34), (b"app v1", 35)]:
            with self.assertRaises(ValueError):
                store_sign.verify(line, artifact, repo)
        other = self.dir / "other.pem"
        store_sign.keygen(other)
        forged = line.split()
        forged[1] = store_sign.public_key(other).hex()
        with self.assertRaises(ValueError):
            store_sign.verify(" ".join(forged), b"app v1", 34)

    def test_malformed_files_are_refused(self):
        line = store_sign.sign(self.key, b"app", 7)
        for bad in ["", "VDEVSIG2" + line[8:], line.replace(" ", "  ", 1), line + "x" * 600,
                    "VDEVSIG1 02" + line[11:]]:
            with self.assertRaises(ValueError):
                store_sign.verify(bad, b"app", 7)

    def test_cli_writes_the_vsig_beside_the_file(self):
        app = self.dir / "demo-violet-aarch64.elf"
        app.write_bytes(b"\x7fELF demo")
        self.assertEqual(store_sign.main(["sign", str(self.key), str(app), "--repo-id", "99"]), 0)
        self.assertTrue((self.dir / "demo-violet-aarch64.elf.vsig").is_file())
        self.assertEqual(store_sign.main(["verify", str(app), "--repo-id", "99"]), 0)
        self.assertEqual(store_sign.main(["verify", str(app), "--repo-id", "98"]), 1)


if __name__ == "__main__":
    unittest.main()
