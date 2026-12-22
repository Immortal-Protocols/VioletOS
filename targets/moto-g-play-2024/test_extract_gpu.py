"""Host unit tests for Fogona Adreno 610 firmware verification & build discovery."""
import hashlib
import importlib.util
import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import extract_gpu


def _load_build():
    spec = importlib.util.spec_from_file_location("fogona_build_gpu_test", HERE / "build.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class TestExtractGpu(unittest.TestCase):
    def test_verify_blob_rejects_mismatch_and_vendor_zap(self):
        with self.assertRaisesRegex(ValueError, "digest/size mismatch"):
            extract_gpu.verify_blob("a630_sqe.fw", b"bad")
        with self.assertRaisesRegex(ValueError, "unknown Adreno 610"):
            extract_gpu.verify_blob("bogus.bin", b"data")

        # Simulate the known-rejected vendor_a/firmware/a610_zap.mdt digest.
        fake_vendor = mock.Mock()
        fake_vendor.hexdigest.return_value = extract_gpu.REJECTED_VENDOR_ZAP_MDT_SHA256
        with mock.patch.object(extract_gpu.hashlib, "sha256", return_value=fake_vendor):
            with self.assertRaisesRegex(ValueError, "gpu_err 0x302"):
                extract_gpu.verify_blob("a610_zap.mdt", b"\x00" * 6860)

    def test_resolve_gpu_firmware_warns_or_fails_and_prefers_worktree(self):
        fb = _load_build()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wt_cache = root / "worktree-cache"
            shared_cache = root / "shared-cache"
            wt_cache.mkdir()
            shared_cache.mkdir()

            # 1. Missing firmware emits loud warning by default, hard-fails when required.
            buf = io.StringIO()
            sqe, zap = fb.resolve_gpu_firmware(
                cache_roots=[wt_cache, shared_cache],
                warn_stream=buf,
            )
            self.assertEqual((sqe, zap), (None, None))
            self.assertIn("WARNING: fogona: building WITHOUT Adreno 610 GPU", buf.getvalue())
            self.assertIn("extract_gpu.py", buf.getvalue())

            with self.assertRaises(SystemExit) as cm:
                fb.resolve_gpu_firmware(
                    cache_roots=[wt_cache, shared_cache],
                    require_gpu=True,
                    warn_stream=io.StringIO(),
                )
            self.assertIn("Adreno 610 GPU firmware missing", str(cm.exception))

            # 2. --no-gpu or --no-radio is silent.
            buf = io.StringIO()
            self.assertEqual(
                fb.resolve_gpu_firmware(no_gpu=True, cache_roots=[wt_cache], warn_stream=buf),
                (None, None),
            )
            self.assertEqual(buf.getvalue(), "")

            # 3. Worktree-local cache wins over shared cache when valid blobs are staged.
            (wt_cache / "gpu-firmware").mkdir()
            (wt_cache / "gpu-zap").mkdir()
            (wt_cache / "gpu-firmware/a630_sqe.fw").write_bytes(b"sqe-ok")
            (wt_cache / "gpu-zap/a610_zap.mdt").write_bytes(b"mdt-ok")
            (wt_cache / "gpu-zap/a610_zap.b02").write_bytes(b"b02-ok")

            fake_blobs = {
                "a630_sqe.fw": {(6, hashlib.sha256(b"sqe-ok").hexdigest())},
                "a610_zap.mdt": {(6, hashlib.sha256(b"mdt-ok").hexdigest())},
                "a610_zap.b02": {(6, hashlib.sha256(b"b02-ok").hexdigest())},
            }
            with mock.patch.dict(extract_gpu.GPU_BLOBS, fake_blobs):
                buf = io.StringIO()
                sqe, zap = fb.resolve_gpu_firmware(
                    cache_roots=[wt_cache, shared_cache],
                    require_gpu=True,
                    warn_stream=buf,
                )
                self.assertEqual(sqe, (wt_cache / "gpu-firmware").resolve())
                self.assertEqual(zap, (wt_cache / "gpu-zap").resolve())
                self.assertEqual(buf.getvalue(), "")

            # 4. Corrupt blob in explicit --gpu-firmware fails loudly.
            (wt_cache / "gpu-firmware/a630_sqe.fw").write_bytes(b"corrupt")
            with self.assertRaises(SystemExit) as cm:
                fb.resolve_gpu_firmware(
                    gpu_firmware=wt_cache / "gpu-firmware",
                    gpu_zap_dir=wt_cache / "gpu-zap",
                )
            self.assertIn("Invalid Adreno 610 firmware blob", str(cm.exception))


if __name__ == "__main__":
    unittest.main()
