"""Local release kits use the normal signed OS validator and offline installer."""
import copy
import gzip
import hashlib
import json
from pathlib import Path
import stat
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch
import warnings
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import agent_provision
import agent_release as release
import agent_support as support
import fogona_factory as factory
import ota_bundle
from test_agent_provision import FakeBackend, kit
import test_fogona_factory as fixtures


def cpio(value):
    body = json.dumps(value).encode()
    name = release.MEMBER
    fields = [0, 0o100444, 0, 0, 1, 0, len(body), 0, 0, 0, 0, len(name), 0]
    raw = b"070701" + b"".join(f"{field:08x}".encode() for field in fields) + name
    raw += bytes(-len(raw) % 4)
    return raw + body


def fixture(root, *, compressed=False, voice=b"voice"):
    local, value = kit(root, voice=voice)
    mark = cpio(value)
    if compressed:
        zipped = gzip.compress(mark, mtime=0)
        mark = b"VGZ1" + len(zipped).to_bytes(4, "little") + zipped
    bundle, image, public = fixtures.FactoryHandoff().bundle_fixture(root, mark=mark)
    return local, value, bundle, image, public


class ReleaseKit(unittest.TestCase):
    def test_full_kit_installs_on_fresh_store_and_reads_no_payload_per_checkpoint(self):
        for compressed in (False, True):
            with self.subTest(compressed=compressed), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                local, value, bundle, image, public = fixture(root, compressed=compressed)
                with patch.object(ota_bundle.sign, "public_point", return_value=public):
                    path = release.create(bundle, local, root / "full.vkit")
                    opened = []
                    original = zipfile.ZipFile.open
                    def observe(archive, name, *args, **kwargs):
                        opened.append(name.filename if isinstance(name, zipfile.ZipInfo) else name)
                        return original(archive, name, *args, **kwargs)
                    with patch.object(zipfile.ZipFile, "open", observe):
                        actual, receipt = factory.release_image(path)
                    self.assertEqual(actual, image)
                    self.assertEqual(receipt["bundle_sha256"], hashlib.sha256(bundle.read_bytes()).hexdigest())
                    self.assertEqual(set(opened), {"os.vota", "agent-support.json"})
                    backend = FakeBackend()
                    result = release.provision(path, backend)
                self.assertTrue(result["complete"])
                self.assertEqual(result["installed"], 4)
                self.assertEqual(len(backend.calls), 4)

    def test_os_only_kit_reuses_installed_seals_without_any_payload(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            local, value, bundle, image, public = fixture(root)
            backend = FakeBackend()
            backend.installed = {row["package"]: row["metadata_sha256"] for row in value["packages"]}
            with patch.object(ota_bundle.sign, "public_point", return_value=public):
                path = release.create(bundle, local, root / "os-only.vkit", include=[])
                with zipfile.ZipFile(path) as archive:
                    self.assertEqual(set(archive.namelist()), {"os.vota", "agent-support.json"})
                result = release.provision(path, backend)
            self.assertTrue(result["complete"])
            self.assertEqual(result["installed"], 0)
            self.assertEqual(backend.calls, [])

    def test_incremental_local_kit_retains_previous_versions_for_rollback(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            old, baseline, old_bundle, _, public = fixture(root / "old")
            backend = FakeBackend()
            agent_provision.install(old, backend, expected=baseline)
            retained = dict(backend.installed)
            new, candidate, new_bundle, _, new_public = fixture(root / "new", voice=b"new voice")
            with patch.object(ota_bundle.sign, "public_point", return_value=new_public):
                path = release.create(new_bundle, new, root / "changed.vkit", include=["agent-zoey"])
                result = release.provision(path, backend)
            self.assertEqual(result["installed"], 1)
            self.assertEqual({key: backend.installed[key] for key in retained}, retained)
            with patch.object(ota_bundle.sign, "public_point", return_value=public):
                rollback = release.create(old_bundle, old, root / "rollback.vkit", include=[])
                self.assertEqual(release.provision(rollback, backend)["installed"], 0)

    def test_missing_package_has_actionable_error_before_any_write(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            local, value, bundle, _, public = fixture(root)
            backend = FakeBackend()
            with patch.object(ota_bundle.sign, "public_point", return_value=public):
                path = release.create(bundle, local, root / "os-only.vkit", include=[])
                with self.assertRaisesRegex(ValueError, "full .vkit"):
                    release.provision(path, backend)
                self.assertEqual(backend.calls, [])
                self.assertEqual(release.provision(bundle, backend, support_kit=local)["installed"], 4)

    def test_bad_archive_paths_symlinks_and_manifest_mismatch_are_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            local, value, bundle, _, public = fixture(root)
            with patch.object(ota_bundle.sign, "public_point", return_value=public):
                good = release.create(bundle, local, root / "full.vkit")
                with zipfile.ZipFile(good) as source:
                    members = {name: source.read(name) for name in source.namelist()}
                first_object = value["packages"][0]["file"]
                for kind in ("traversal", "absolute", "duplicate", "symlink", "compressed", "manifest"):
                    with self.subTest(kind=kind):
                        bad = root / (kind + ".vkit")
                        with warnings.catch_warnings(), zipfile.ZipFile(bad, "w") as target:
                            warnings.simplefilter("ignore", UserWarning)
                            for name, data in members.items():
                                if kind == "manifest" and name == "agent-support.json":
                                    wrong = copy.deepcopy(value)
                                    wrong["packages"][0]["title"] += " different"
                                    data = json.dumps(wrong).encode()
                                info = zipfile.ZipInfo(name)
                                if kind == "symlink" and name == first_object:
                                    info.external_attr = (stat.S_IFLNK | 0o777) << 16
                                if kind == "compressed" and name == first_object:
                                    info.compress_type = zipfile.ZIP_DEFLATED
                                target.writestr(info, data)
                            if kind in ("traversal", "absolute", "duplicate"):
                                name = {"traversal": "../outside", "absolute": "/outside", "duplicate": "os.vota"}[kind]
                                target.writestr(name, b"bad")
                        with self.assertRaises((ValueError, KeyError, zipfile.BadZipFile)):
                            release.read_release(bad)

    def test_compressed_manifest_is_bounded_and_duplicates_are_rejected(self):
        value = support.manifest()
        raw = cpio(value)
        compressed = gzip.compress(raw, mtime=0)
        image = b"VGZ1" + len(compressed).to_bytes(4, "little") + compressed
        self.assertEqual(release.image_manifest(image), value)
        with patch.object(release, "MAX_INITFS", 64):
            with self.assertRaisesRegex(ValueError, "bounds"):
                release.image_manifest(image)
        with self.assertRaisesRegex(ValueError, "multiple"):
            release.image_manifest(raw + raw)

    def test_zip64_directory_is_bounded_even_without_legacy_sentinels(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            local, value, bundle, _, public = fixture(root)
            with patch.object(ota_bundle.sign, "public_point", return_value=public), patch.object(zipfile, "ZIP64_LIMIT", 100):
                path = release.create(bundle, local, root / "zip64.vkit", include=[])
                self.assertEqual(release.read_release(path)[2], value)
            raw = bytearray(path.read_bytes())
            locator = raw.rfind(b"PK\x06\x07")
            self.assertGreaterEqual(locator, 0)
            directory = struct.unpack_from("<Q", raw, locator + 8)[0]
            struct.pack_into("<QQ", raw, directory + 24, 1_000_000, 1_000_000)
            path.write_bytes(raw)
            with self.assertRaisesRegex(ValueError, "bounds"):
                release.read_release(path)

    def test_inner_signature_and_legacy_vota_behavior_are_preserved(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            bundle, expected, public = fixtures.FactoryHandoff().bundle_fixture(root)
            with patch.object(ota_bundle.sign, "public_point", return_value=public):
                image, receipt, manifest = release.read_release(bundle)
                self.assertEqual(image, expected)
                self.assertIsNone(manifest)
                self.assertEqual(factory.release_image(bundle), (image, receipt))
                backend = FakeBackend()
                self.assertTrue(release.provision(bundle, backend)["legacy"])
                self.assertEqual(backend.calls, [])
            with self.assertRaisesRegex(ValueError, "signature"):
                release.read_release(bundle)


if __name__ == "__main__":
    unittest.main()
