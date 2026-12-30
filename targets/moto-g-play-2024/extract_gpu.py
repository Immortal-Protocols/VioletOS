"""Extract SHA-256-verified Adreno 610 firmware from the XT2413-2 RETUS -21 factory ZIP.

    build/sel4/venv/bin/python targets/moto-g-play-2024/extract_gpu.py FACTORY.zip [--cache DIR]

Outputs into DIR (default: shared `build/moto-fogona` cache):
  - `gpu-firmware/a630_sqe.fw` (from `vendor_a/firmware/a630_sqe.fw`; needs `fsck.erofs`
    or `--sqe-file PATH` for an already-extracted copy)
  - `gpu-zap/a610_zap.mdt` and `gpu-zap/a610_zap.b02` (from `radio.img` -> `NON-HLOS.bin`
    `/image/`; Motorola TrustZone PAS 13 accepts ONLY the radio `/image` copy and refuses
    the different `vendor_a/firmware/a610_zap.mdt` with `gpu_err 0x302`).
"""
from __future__ import annotations

import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
if str(REPO / "tools") not in sys.path:
    sys.path.insert(0, str(REPO / "tools"))
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

# Pinned XT2413-2 RETUS Adreno 610 firmware digests (both -14 and -21 radio /image ZAPs
# accepted by TrustZone PAS 13; SQE v0x016ee206 verified live on silicon).
GPU_BLOBS: dict[str, set[tuple[int, str]]] = {
    "a630_sqe.fw": {
        (32504, "413dbae60f122fe682a7c5500cb8788a6c0427b4c0b76abd6b08bb8061a10129"),
    },
    "a610_zap.mdt": {
        # RETUS U1TFS34.100-35-14-1-21 radio.img /image/a610_zap.mdt
        (6860, "b3563d81866b5555755ccd9f3f6d6adba3f3594609299cbc97db6ed8ff4541d8"),
        # RETUS U1TF34.100-35-14 radio.img /image/a610_zap.mdt (verified live on a test phone)
        (6860, "c11d94b5e1b16463ccb0b53508d19e6bc3f8a5e3ba746de5c25e60ceb22cbd27"),
    },
    "a610_zap.b02": {
        (2096, "84c657996f3ec60a90d0c7223faad9b0700074fe00dc55596e0d3ba69b914d33"),
    },
}

# Known-incompatible `vendor_a/firmware/a610_zap.mdt` digest from RETUS.
# Passing this copy fails TrustZone PAS 13 authentication at boot (`gpu_err 0x302`).
REJECTED_VENDOR_ZAP_MDT_SHA256 = (
    "b755e1451f44205152a22284b255ed37540970b794b52771b0b8de8f7839df4b"
)


def verify_blob(name: str, data: bytes) -> str:
    """Verify an Adreno 610 firmware blob against its pinned RETUS digests."""
    digest = hashlib.sha256(data).hexdigest()
    if name == "a610_zap.mdt" and digest == REJECTED_VENDOR_ZAP_MDT_SHA256:
        raise ValueError(
            "a610_zap.mdt is the vendor_a partition copy, which Motorola TrustZone "
            "refuses at PAS 13 init (gpu_err 0x302). Extract the radio /image copy "
            "with targets/moto-g-play-2024/extract_gpu.py."
        )
    allowed = GPU_BLOBS.get(name)
    if allowed is None:
        raise ValueError(f"unknown Adreno 610 firmware blob: {name}")
    if (len(data), digest) not in allowed:
        expected = ", ".join(f"{sz}B/{sha[:12]}…" for sz, sha in sorted(allowed))
        raise ValueError(
            f"{name} digest/size mismatch: got {len(data)} bytes sha256={digest}, "
            f"expected one of [{expected}]"
        )
    return digest


def _atomic_write(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(data)
        tmp_path = Path(tmp.name)
    tmp_path.replace(path)


def extract_zap(factory_zip: Path, zap_dir: Path) -> dict[str, tuple[Path, int, str]]:
    """Extract radio `/image/a610_zap.{mdt,b02}` from the factory ZIP."""
    from dissect.extfs import ExtFS
    import extract_wlan

    with ZipFile(factory_zip) as archive:
        entry = archive.getinfo("radio.img")
        if entry.file_size != 98363136:
            raise ValueError(f"unexpected radio.img size: {entry.file_size}")
        radio = archive.read(entry)
    if hashlib.sha256(radio).hexdigest() != extract_wlan.RADIO_SHA256:
        raise ValueError("expected the XT2413-2 RETUS U1TFS34.100-35-14-1-21 radio.img")

    out: dict[str, tuple[Path, int, str]] = {}
    with tempfile.TemporaryFile() as raw:
        extract_wlan.expand_modem(radio, raw)
        fs = ExtFS(raw)
        for name in ("a610_zap.mdt", "a610_zap.b02"):
            data = fs.get("/image/" + name).open().read()
            digest = verify_blob(name, data)
            dest = zap_dir / name
            _atomic_write(dest, data)
            out[name] = (dest, len(data), digest)
    return out


def extract_sqe(
    factory_zip: Path,
    sqe_dir: Path,
    *,
    sqe_file: Path | None = None,
    tmp_parent: Path | None = None,
) -> tuple[Path, int, str]:
    """Extract `vendor_a/firmware/a630_sqe.fw` from the factory ZIP or stage `--sqe-file`."""
    if sqe_file is not None:
        data = sqe_file.read_bytes()
    else:
        fsck = shutil.which("fsck.erofs")
        if not fsck:
            raise RuntimeError(
                "fsck.erofs is missing (install via `brew install erofs-utils`), "
                "or pass `--sqe-file /path/to/a630_sqe.fw` or `--zap-only`."
            )
        import extract_speaker

        with tempfile.TemporaryDirectory(
            prefix="fogona-gpu-vendor-",
            dir=tmp_parent if tmp_parent and tmp_parent.is_dir() else None,
        ) as tmp:
            tmp_dir = Path(tmp)
            extract_speaker.expand_super(factory_zip, tmp_dir / "super.img")
            extract_speaker.extract_partition(tmp_dir / "super.img", "vendor_a", tmp_dir / "vendor_a.img")
            (tmp_dir / "super.img").unlink()
            subprocess.run(
                [fsck, f"--extract={tmp_dir / 'vendor'}", str(tmp_dir / "vendor_a.img")],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            data = (tmp_dir / "vendor/firmware/a630_sqe.fw").read_bytes()

    digest = verify_blob("a630_sqe.fw", data)
    dest = sqe_dir / "a630_sqe.fw"
    _atomic_write(dest, data)
    return dest, len(data), digest


def main() -> int:
    p = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    p.add_argument("factory_zip", type=Path, help="RETUS U1TFS34.100-35-14-1-21 factory ZIP")
    p.add_argument("--cache", type=Path, help="firmware cache directory (default: shared build/moto-fogona)")
    p.add_argument("--zap-only", action="store_true", help="extract only radio /image/a610_zap.{mdt,b02}")
    p.add_argument("--sqe-file", type=Path, help="stage and verify an already-extracted a630_sqe.fw instead of unpacking vendor_a")
    args = p.parse_args()

    if args.cache is None:
        from fogona_firmware import firmware_cache
        cache = firmware_cache()
    else:
        cache = args.cache.resolve()

    zap_results = extract_zap(args.factory_zip, cache / "gpu-zap")
    for name, (dest, size, digest) in zap_results.items():
        print(f"{dest} ({size:,} bytes, sha256 {digest[:16]}…)")

    if not args.zap_only:
        dest, size, digest = extract_sqe(
            args.factory_zip,
            cache / "gpu-firmware",
            sqe_file=args.sqe_file,
            tmp_parent=cache.parent,
        )
        print(f"{dest} ({size:,} bytes, sha256 {digest[:16]}…)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
