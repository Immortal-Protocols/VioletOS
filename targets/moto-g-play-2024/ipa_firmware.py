#!/usr/bin/env python3
"""Pack SM6225 IPA firmware (`ipa_fws.mdt` + `.bNN` segments) into a bootable blob.

Reads a tarball produced by `extract_ipa.py` (`ipa_fws.mdt` and `ipa_fws.b00..`)
and writes an aligned binary blob (`"IPAF"`) for `loader/loader.c` PAS ID 15:
  - Header: <4sIIIII -> magic ("IPAF"), mdt_size, seg_count, fw_base, span_bytes, pas_id
  - Records (seg_count x <4I): (phys_addr, memsz, blob_offset, filesz)
  - Payload: exact signed `.mdt` bytes followed by relocatable PT_LOAD segments.
"""
import argparse
import io
import struct
import tarfile
from pathlib import Path

MAGIC = b"IPAF"
IPA_FW_BASE = 0x55600000
IPA_FW_LIMIT = 0x00010000
IPA_PAS_ID = 15
PT_LOAD = 1


def _load_tar_members(archive: Path) -> dict[str, bytes]:
    members: dict[str, bytes] = {}
    with tarfile.open(archive, "r:*") as tf:
        for member in tf.getmembers():
            if not member.isfile():
                continue
            name = Path(member.name).name
            if not name.startswith("ipa_fws."):
                continue
            fobj = tf.extractfile(member)
            if fobj is not None:
                members[name] = fobj.read()
    return members


def pack_bytes(members: dict[str, bytes], fw_base: int = IPA_FW_BASE, fw_limit: int = IPA_FW_LIMIT) -> bytes:
    """Validate Hexagon ELF32 `.mdt` + segments and build the `"IPAF"` boot payload."""
    mdt = members.get("ipa_fws.mdt")
    if not mdt or len(mdt) < 52:
        raise ValueError("ipa-firmware tarball missing ipa_fws.mdt")

    (
        ident,
        etype,
        machine,
        _ver,
        _entry,
        phoff,
        _shoff,
        _flags,
        _ehsize,
        phentsize,
        phnum,
        _shentsize,
        _shnum,
        _shstrndx,
    ) = struct.unpack("<16sHHIIIIIHHHHHH", mdt[:52])
    if ident[:4] != b"\x7fELF" or ident[4] != 1 or machine != 164 or etype != 2:
        raise ValueError(f"unexpected ipa_fws ELF header (machine={machine}, type={etype})")
    if phentsize != 32 or phoff + phnum * phentsize > len(mdt):
        raise ValueError("truncated program header table in ipa_fws.mdt")

    records = []
    segs_blob = bytearray()
    header_size = 24
    # Defer record count until PT_LOAD entries are validated.
    load_ph = []
    min_end = 0
    for idx in range(phnum):
        ptype, _off, _va, pa, fsz, msz, _pfl, _algn = struct.unpack(
            "<8I", mdt[phoff + idx * phentsize : phoff + (idx + 1) * phentsize]
        )
        if ptype != PT_LOAD or (fsz == 0 and msz == 0):
            continue
        seg_name = f"ipa_fws.b{idx:02d}"
        seg_bytes = members.get(seg_name, b"")
        if fsz and len(seg_bytes) != fsz:
            raise ValueError(f"{seg_name}: expected {fsz} bytes, got {len(seg_bytes)}")
        target_pa = pa if pa >= fw_base else fw_base + pa
        if target_pa < fw_base or target_pa + msz > fw_base + fw_limit:
            raise ValueError(
                f"{seg_name}: target {target_pa:#x}+{msz:#x} outside {fw_base:#x}+{fw_limit:#x}"
            )
        min_end = max(min_end, (target_pa - fw_base) + msz)
        load_ph.append((target_pa, msz, seg_bytes))

    if not load_ph:
        raise ValueError("ipa_fws.mdt contains no PT_LOAD segments")

    span_bytes = (min_end + 0xfff) & ~0xfff
    mdt_offset = header_size + len(load_ph) * 16
    seg_base_offset = mdt_offset + len(mdt)

    for target_pa, msz, seg_bytes in load_ph:
        records.append((target_pa, msz, seg_base_offset + len(segs_blob), len(seg_bytes)))
        segs_blob.extend(seg_bytes)

    out = bytearray(struct.pack("<4sIIIII", MAGIC, len(mdt), len(records), fw_base, span_bytes, IPA_PAS_ID))
    for rec in records:
        out.extend(struct.pack("<4I", *rec))
    out.extend(mdt)
    out.extend(segs_blob)
    return bytes(out)


def pack(archive: Path, output: Path) -> bytes:
    """Pack `archive` (tar of `ipa_fws.*`) to `output` and return raw payload bytes."""
    members = _load_tar_members(Path(archive))
    blob = pack_bytes(members)
    Path(output).parent.mkdir(parents=True, exist_ok=True)
    Path(output).write_bytes(blob)
    return blob


def main() -> None:
    ap = argparse.ArgumentParser(description="Pack SM6225 ipa_fws.* into an IPAF loader blob")
    ap.add_argument("archive", type=Path, help="Input tarball containing ipa_fws.{mdt,b00..}")
    ap.add_argument("output", type=Path, help="Output packed ipa_fw.bin path")
    args = ap.parse_args()
    blob = pack(args.archive, args.output)
    print(f"packed {len(blob)} bytes to {args.output}")


if __name__ == "__main__":
    main()
