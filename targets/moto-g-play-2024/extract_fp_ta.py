#!/usr/bin/env python3
"""Extract and pack signed Qualcomm QSEE fingerprint TAs (`fpctzapp`, `fngap64`)
from the fogona stock `radio.raw` EXT4 image for the Phase 1 RAM-boot probe.

Each packed output file uses the compact FPTA header followed immediately by
the back-to-back split-ELF concatenation expected by QSEOS_APP_START_COMMAND:
  - u32 magic      = b"FPTA" (0x41545046)
  - u32 mdt_len    = byte length of `<name>.mdt`
  - u32 total_len  = mdt_len + sum(len(`<name>.bNN`) for NN in 0..e_phnum-1)
  - u32 flags      = e_phnum
  - bytes[mdt_len] = `<name>.mdt`
  - bytes[...]     = `<name>.b00` + `<name>.b01` + ... + `<name>.b{e_phnum-1}`
"""
import argparse
import hashlib
import os
import struct
import sys
from pathlib import Path

def _default_radio_raw() -> Path:
    if env := os.environ.get("FOGONA_RADIO_RAW"):
        return Path(env)
    return Path(__file__).resolve().parents[2] / "build/moto-fogona/radio-assets/radio.raw"

DEFAULT_RADIO_RAW = _default_radio_raw()
TA_NAMES = ("fpctzapp", "fngap64")


def pack_ta(fs, name: str, out_path: Path) -> None:
    mdt = fs.get(f"/image/{name}.mdt").open().read()
    if len(mdt) < 64 or mdt[:4] != b"\x7fELF":
        raise ValueError(f"{name}.mdt is not an ELF binary")
    elf_class = mdt[4]
    if elf_class == 2:
        # ELF64 little-endian: e_machine @ 18, e_phnum @ 56
        e_machine, = struct.unpack_from("<H", mdt, 18)
        e_phnum, = struct.unpack_from("<H", mdt, 56)
    elif elf_class == 1:
        # ELF32 little-endian: e_machine @ 18, e_phnum @ 44
        e_machine, = struct.unpack_from("<H", mdt, 18)
        e_phnum, = struct.unpack_from("<H", mdt, 44)
    else:
        raise ValueError(f"{name}.mdt unexpected ELF class {elf_class}")
    if e_phnum == 0 or e_phnum > 32:
        raise ValueError(f"{name}.mdt unexpected e_phnum={e_phnum}")

    payload = bytearray(mdt)
    seg_sizes = []
    for idx in range(e_phnum):
        seg_path = f"/image/{name}.b{idx:02d}"
        data = fs.get(seg_path).open().read()
        seg_sizes.append(len(data))
        payload.extend(data)

    header = struct.pack("<4sIII", b"FPTA", len(mdt), len(payload), e_phnum)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(header + payload)
    digest = hashlib.sha256(payload).hexdigest()[:16]
    print(
        f"extract_fp_ta: {name} -> {out_path} "
        f"(class={elf_class}, mach={e_machine}, phnum={e_phnum}, "
        f"mdt={len(mdt)}, total={len(payload)}, segs={seg_sizes}, sha256={digest}...)"
    )


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument(
        "--radio-raw",
        type=Path,
        default=DEFAULT_RADIO_RAW,
        help="Path to stock fogona radio.raw EXT4 image",
    )
    p.add_argument(
        "--out-dir",
        type=Path,
        required=True,
        help="Output directory for fpctzapp.fpta and fngap64.fpta",
    )
    args = p.parse_args()
    if not args.radio_raw.is_file():
        sys.exit(f"Missing radio.raw at {args.radio_raw}")

    from dissect.extfs import ExtFS

    with args.radio_raw.open("rb") as fh:
        fs = ExtFS(fh)
        for name in TA_NAMES:
            pack_ta(fs, name, args.out_dir / f"{name}.fpta")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
