"""Build Fogona's pinned FGFW1 UFS firmware manifest and optional FGZ4 embed payloads."""
import argparse
from dataclasses import dataclass
import hashlib
import importlib.util
from pathlib import Path
import struct
import tarfile
import tempfile
from typing import Iterable, Optional
import zlib

HERE = Path(__file__).resolve().parent
FG_FW_MANIFEST_MAGIC = 0x57464746  # "FGFW"
FG_FW_MANIFEST_VERSION = 1
FG_FW_MANIFEST_MAX_ENTRIES = 16
FG_FW_FLAG_ALLOW_ANY_SIGNED = 1

FG_LZ4_MAGIC = 0x345A4746  # "FGZ4"
FG_LZ4_DEFAULT_CHUNK = 65536


@dataclass(frozen=True)
class FirmwareDigestSet:
    """Verified SHA-256 manifest entry for one Fogona NON-HLOS factory build."""

    label: str
    modem_mdt_sha256: str
    modem_sha256: str
    adsp_mdt_sha256: str
    adsp_sha256: str
    wlanmdsp_sha256: str
    wlanmdsp_size: int
    flags: int = 0

    def key(self):
        return (
            self.modem_mdt_sha256,
            self.modem_sha256,
            self.adsp_mdt_sha256,
            self.adsp_sha256,
            self.wlanmdsp_sha256,
            self.wlanmdsp_size,
        )


# Pinned Moto G Play 2024 (XT2413-2 RETUS) factory builds verified from radio artifacts.
PINNED_BUILDS = (
    FirmwareDigestSet(
        label="retus-14",
        modem_mdt_sha256="a027afabafb6e61fd3b150a9ec68ff57dfb96a778f6a9d3e0967f92ad4bb8773",
        modem_sha256="0990d96ce5e39abe5fd49dd41c4ad88e56d7f0339545534cc570c07917b33d40",
        adsp_mdt_sha256="919e2f3fb50f595fc5fb7f01aa5d3af17a81130551f17b5ac42196973c398701",
        adsp_sha256="06579f595a8d4fe21d9055aa6d8ebf2ab56e798698bf60150691f176964ec7a0",
        wlanmdsp_sha256="d2dc5a304d486d93b9681bbda5ee4d5e21875ad45adcd39dd51d30fd8c88cabe",
        wlanmdsp_size=3820064,
    ),
    FirmwareDigestSet(
        label="retus-21",
        modem_mdt_sha256="e1ee4c7cea76e569a09d883047e4363786ec522e688a630fe6194728bbe43b93",
        modem_sha256="134909e97583420318216260bea6c6d8669d1981949723d185525b4156fbbda6",
        adsp_mdt_sha256="77564382d72cc6e39121e4b0d4af0ab1fb50f58efd5876a14eb3d1093855c216",
        adsp_sha256="34be9021b0dc1a85fb1d183d98ee0e12f50da1bc6bcfbdccd3d983619325e23d",
        wlanmdsp_sha256="8b0c00b5c14725c8a51f737dc0bdbdae221b4ab040baf12f2d9f0ba275a7910e",
        wlanmdsp_size=3820116,
    ),
)


def _load_modem_firmware():
    spec = importlib.util.spec_from_file_location("fogona_modem_firmware", HERE / "modem_firmware.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _read_tar_member(tar_path: Path, name: str) -> bytes:
    with tarfile.open(tar_path) as tf:
        member = tf.getmember(name)
        if not member.isfile():
            raise ValueError(f"{tar_path}: {name} is not a regular file")
        with tf.extractfile(member) as stream:
            return stream.read()


def entry_from_tars(wlan_tar: Path, adsp_tar: Path, label: str = "build-tar") -> FirmwareDigestSet:
    """Compute an exact FirmwareDigestSet from extracted wlan and audio-dsp TAR archives."""
    modem_fw = _load_modem_firmware()
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        modem_bin = tmp_dir / "modem.bin"
        adsp_bin = tmp_dir / "adsp.bin"
        modem_fw.pack(wlan_tar, modem_bin, audio=False)
        modem_fw.pack(adsp_tar, adsp_bin, audio=True)

        modem_mdt = _read_tar_member(wlan_tar, "modem.mdt")
        if _read_tar_member(wlan_tar, "modem.b00") + _read_tar_member(wlan_tar, "modem.b01") != modem_mdt:
            raise ValueError(f"{wlan_tar}: modem.mdt does not match modem.b00 + modem.b01")
        adsp_mdt = _read_tar_member(adsp_tar, "adsp.mdt")
        if _read_tar_member(adsp_tar, "adsp.b00") + _read_tar_member(adsp_tar, "adsp.b01") != adsp_mdt:
            raise ValueError(f"{adsp_tar}: adsp.mdt does not match adsp.b00 + adsp.b01")
        wlanmdsp = _read_tar_member(wlan_tar, "wlanmdsp.mbn")

        return FirmwareDigestSet(
            label=label,
            modem_mdt_sha256=hashlib.sha256(modem_mdt).hexdigest(),
            modem_sha256=hashlib.sha256(modem_bin.read_bytes()).hexdigest(),
            adsp_mdt_sha256=hashlib.sha256(adsp_mdt).hexdigest(),
            adsp_sha256=hashlib.sha256(adsp_bin.read_bytes()).hexdigest(),
            wlanmdsp_sha256=hashlib.sha256(wlanmdsp).hexdigest(),
            wlanmdsp_size=len(wlanmdsp),
        )


def merge_entries(*groups: Iterable[FirmwareDigestSet]):
    """Merge and deduplicate manifest entries while preserving order."""
    merged = []
    seen = set()
    for grp in groups:
        for entry in grp:
            k = entry.key()
            if k in seen:
                continue
            seen.add(k)
            merged.append(entry)
    if len(merged) > FG_FW_MANIFEST_MAX_ENTRIES:
        raise ValueError(f"too many FGFW1 manifest entries: {len(merged)}")
    return merged


def pack_manifest(entries: Iterable[FirmwareDigestSet], *, allow_any_signed: bool = False) -> bytes:
    """Serialize an FGFW1 binary manifest table matching targets/moto-g-play-2024/loader/ufs_fw.h."""
    entries = list(entries)
    if len(entries) > FG_FW_MANIFEST_MAX_ENTRIES:
        raise ValueError(f"manifest exceeds max entries ({FG_FW_MANIFEST_MAX_ENTRIES})")
    if not entries and not allow_any_signed:
        raise ValueError("strict FGFW1 manifest requires at least one entry")

    flags = FG_FW_FLAG_ALLOW_ANY_SIGNED if allow_any_signed else 0
    out = bytearray(struct.pack("<IIII", FG_FW_MANIFEST_MAGIC, FG_FW_MANIFEST_VERSION, len(entries), flags))
    for entry in entries:
        lbl = entry.label.encode("ascii", errors="strict")[:15].ljust(16, b"\0")
        digests = b"".join(
            bytes.fromhex(h)
            for h in (
                entry.modem_mdt_sha256,
                entry.modem_sha256,
                entry.adsp_mdt_sha256,
                entry.adsp_sha256,
                entry.wlanmdsp_sha256,
            )
        )
        if len(digests) != 160:
            raise ValueError(f"invalid SHA-256 hex digest length in entry {entry.label!r}")
        out.extend(lbl)
        out.extend(digests)
        out.extend(struct.pack("<II", entry.wlanmdsp_size, entry.flags))
    return bytes(out)


def build_manifest(wlan_tar: Optional[Path] = None, adsp_tar: Optional[Path] = None,
                   *, allow_any_signed: bool = False, pinned_only: bool = False) -> bytes:
    """Build FGFW1 manifest containing pinned RETUS builds plus optional local TAR entry.

    With `pinned_only` (a release) nothing else may start: the local TARs must
    hold one of the pinned builds, and "any signed" is refused.
    """
    extra = []
    if wlan_tar is not None and adsp_tar is not None:
        extra.append(entry_from_tars(wlan_tar, adsp_tar, label="local-tar"))
    if pinned_only:
        if allow_any_signed:
            raise SystemExit("A release cannot allow unpinned modem firmware.")
        pinned = {entry.key() for entry in PINNED_BUILDS}
        if not extra or extra[0].key() not in pinned:
            raise SystemExit("The modem and audio DSP firmware given to this release is not a build pinned in "
                             "targets/moto-g-play-2024/fw_manifest.py (PINNED_BUILDS). Review it and add it there first.")
    entries = merge_entries(PINNED_BUILDS, extra)
    return pack_manifest(entries, allow_any_signed=allow_any_signed)


def _emit_lz4_length(out: bytearray, n: int) -> None:
    while n >= 255:
        out.append(255)
        n -= 255
    out.append(n)


def lz4_compress_block(src: bytes) -> bytes:
    """Compress one block (<= 4 MiB) into standard raw LZ4 block format."""
    n = len(src)
    if n == 0:
        return b""
    out = bytearray()
    if n < 13:
        token = min(n, 15) << 4
        out.append(token)
        if n >= 15:
            _emit_lz4_length(out, n - 15)
        out.extend(src)
        return bytes(out)

    ht = [-1] * (1 << 14)
    mv = memoryview(src)
    anchor = 0
    ip = 0
    limit = n - 5
    mf_limit = n - 12

    while ip <= mf_limit:
        hval = ((int.from_bytes(mv[ip:ip + 4], "little") * 2654435761) >> 18) & 0x3FFF
        ref = ht[hval]
        ht[hval] = ip
        if ref < 0 or ip - ref > 65535 or mv[ref:ref + 4] != mv[ip:ip + 4]:
            ip += 1
            continue

        # Emit preceding literals + match token.
        lit_len = ip - anchor
        match_len = 4
        while ip + match_len < limit and src[ref + match_len] == src[ip + match_len]:
            match_len += 1

        token = (min(lit_len, 15) << 4) | min(match_len - 4, 15)
        out.append(token)
        if lit_len >= 15:
            _emit_lz4_length(out, lit_len - 15)
        if lit_len:
            out.extend(mv[anchor:ip])
        out.extend(struct.pack("<H", ip - ref))
        if match_len - 4 >= 15:
            _emit_lz4_length(out, match_len - 4 - 15)

        ip += match_len
        anchor = ip

    rem = n - anchor
    out.append(min(rem, 15) << 4)
    if rem >= 15:
        _emit_lz4_length(out, rem - 15)
    out.extend(mv[anchor:])
    return bytes(out)


def fgz4_compress(data: bytes, chunk_size: int = FG_LZ4_DEFAULT_CHUNK) -> bytes:
    """Compress `data` into FGZ4 chunked LZ4 format matching loader/lz4.c."""
    if not data:
        raise ValueError("FGZ4 does not support empty input")
    if chunk_size <= 0 or chunk_size > 0x400000:
        raise ValueError(f"invalid FGZ4 chunk size {chunk_size}")
    if len(data) > 128 * 1024 * 1024:
        raise ValueError("input exceeds 128 MiB FGZ4 ceiling")

    out = bytearray(struct.pack("<IIII", FG_LZ4_MAGIC, len(data), chunk_size, 0))
    for off in range(0, len(data), chunk_size):
        chunk = data[off:off + chunk_size]
        # Skip Python LZ4 hashing when zlib fast-level finds the chunk incompressible.
        if len(chunk) >= 512 and len(zlib.compress(chunk[:min(len(chunk), 8192)], 1)) >= min(len(chunk), 8192):
            comp = chunk
        else:
            cand = lz4_compress_block(chunk)
            comp = cand if len(cand) < len(chunk) else chunk
        out.extend(struct.pack("<I", len(comp)))
        out.extend(comp)
    return bytes(out)


def pack_embed_fgz4(src: Path, dst: Path, *, chunk_size: int = FG_LZ4_DEFAULT_CHUNK) -> int:
    """Compress `src` into an FGZ4 blob at `dst` and return compressed byte length."""
    compressed = fgz4_compress(src.read_bytes(), chunk_size=chunk_size)
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_bytes(compressed)
    return len(compressed)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wlan-firmware", type=Path)
    parser.add_argument("--audio-firmware", type=Path)
    parser.add_argument("--allow-any-signed", action="store_true")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--embed-fgz4", nargs=2, metavar=("SRC", "DST"), type=Path,
                        help="compress SRC into an FGZ4 payload at DST for --firmware-source=embed")
    args = parser.parse_args()

    if args.embed_fgz4 is not None:
        src_p, dst_p = args.embed_fgz4
        n = pack_embed_fgz4(src_p, dst_p)
        print(f"{dst_p} ({n:,} bytes from {src_p.stat().st_size:,})")
    if args.out is not None:
        blob = build_manifest(args.wlan_firmware, args.audio_firmware, allow_any_signed=args.allow_any_signed)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_bytes(blob)
        print(f"{args.out} ({len(blob):,} bytes, entries={(len(blob) - 16) // 184})")
    if args.embed_fgz4 is None and args.out is None:
        parser.error("specify --out and/or --embed-fgz4")


if __name__ == "__main__":
    main()
