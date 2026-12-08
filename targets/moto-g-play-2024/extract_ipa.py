#!/usr/bin/env python3
"""Extract SM6225 IPA firmware (`ipa_fws.*`) and IPA/UIM DTB metadata for Fogona.

Reads the stock XT2413-2 RETUS U1TFS34.100-35-14-1-21 factory ZIP (`radio.img`,
plus DTBO/vendor_boot DTB if present) or unpacked `--radio-raw` / `--dtb` files,
and outputs:
  - `ipa-firmware.tar` containing `ipa_fws.{mdt,b00..}` for `ipa_firmware.py`
  - `ipa-dt.json` recording stock `qcom,ipa`, reserved memory, SMMU SIDs, clocks,
    and `uim1_{data,clk,reset,present}` TLMM pin metadata.

Exact factory ZIP extraction command:
  python3 targets/moto-g-play-2024/extract_ipa.py \\
    ~/Downloads/XT2413-2_FOGONA_RETUS_14_U1TFS34.100-35-14-1-21_*.zip \\
    --out-dir build/moto-fogona
"""
import argparse
import io
import json
import struct
import tarfile
from pathlib import Path
from typing import Optional
from zipfile import ZipFile

SPARSE_MAGIC = 0xed26ff3a
EXT4_MAGIC = 0xef53
FDT_MAGIC = 0xd00dfeed
FDT_BEGIN_NODE = 1
FDT_END_NODE = 2
FDT_PROP = 3
FDT_NOP = 4
FDT_END = 9

DEFAULT_UIM1_PINS = {
    "source": "SM6225 pinctrl-sm6115.c SOUTH tile",
    "tile_offset": "0x00900000",
    "func": 1,
    "uim1_data": 76,
    "uim1_clk": 77,
    "uim1_reset": 78,
    "uim1_present": 79,
}


def unsparse_bytes(data: bytes) -> bytes:
    """Expand an Android sparse image buffer to a raw filesystem buffer (or passthrough if raw)."""
    if len(data) >= 28 and struct.unpack("<I", data[:4])[0] == SPARSE_MAGIC:
        magic, _maj, _min, hdr_sz, chunk_hdr_sz, blk_sz, total_blks, total_chunks, _crc = struct.unpack(
            "<IHHHHIIII", data[:28]
        )
        assert magic == SPARSE_MAGIC
        out = bytearray(total_blks * blk_sz)
        pos = hdr_sz
        out_blk = 0
        for _ in range(total_chunks):
            ctype, _res, c_blks, t_sz = struct.unpack("<HHII", data[pos : pos + 12])
            pos += chunk_hdr_sz
            payload_sz = t_sz - chunk_hdr_sz
            span = c_blks * blk_sz
            if ctype == 0xcac1:
                out[out_blk * blk_sz : out_blk * blk_sz + span] = data[pos : pos + span]
            elif ctype == 0xcac2:
                fill = data[pos : pos + 4] * (blk_sz // 4)
                for b in range(c_blks):
                    off = (out_blk + b) * blk_sz
                    out[off : off + blk_sz] = fill
            pos += payload_sz
            out_blk += c_blks
        return bytes(out)
    return data


class Ext4Reader:
    """Minimal read-only pure-Python ext2/ext4 extent image reader."""

    def __init__(self, fobj):
        self.f = fobj
        self.f.seek(1024)
        sb = self.f.read(1024)
        magic, = struct.unpack("<H", sb[56:58])
        if magic != EXT4_MAGIC:
            raise ValueError(f"not an ext4 image (magic={magic:#x})")
        log_bs = struct.unpack("<I", sb[24:28])[0]
        self.bs = 1024 << log_bs
        self.ipg = struct.unpack("<I", sb[40:44])[0]
        self.inode_sz = struct.unpack("<H", sb[88:90])[0] or 128
        desc_sz = struct.unpack("<H", sb[254:256])[0]
        self.desc_sz = desc_sz if desc_sz >= 32 else 32
        self.gdt_off = 2048 if self.bs == 1024 else self.bs

    def _read_inode(self, ino: int) -> bytes:
        grp = (ino - 1) // self.ipg
        idx = (ino - 1) % self.ipg
        self.f.seek(self.gdt_off + grp * self.desc_sz)
        gd = self.f.read(self.desc_sz)
        it_lo = struct.unpack("<I", gd[8:12])[0]
        it_hi = struct.unpack("<I", gd[40:44])[0] if self.desc_sz >= 64 else 0
        it = (it_hi << 32) | it_lo
        self.f.seek(it * self.bs + idx * self.inode_sz)
        return self.f.read(self.inode_sz)

    def _walk_extents(self, block: bytes) -> list[tuple[int, int, int]]:
        eh_magic, eh_entries, _eh_max, eh_depth = struct.unpack("<4H", block[:8])
        if eh_magic != 0xf30a:
            raise ValueError(f"expected ext4 extent header, got {eh_magic:#x}")
        chunks = []
        if eh_depth == 0:
            for i in range(eh_entries):
                off = 12 + i * 12
                ee_blk, ee_len, ee_hi, ee_lo = struct.unpack("<IHHI", block[off : off + 12])
                if ee_len > 32768:
                    continue
                chunks.append((ee_blk, ee_len, (ee_hi << 32) | ee_lo))
        else:
            for i in range(eh_entries):
                off = 12 + i * 12
                _blk, lo, hi, _ = struct.unpack("<IIHH", block[off : off + 12])
                self.f.seek(((hi << 32) | lo) * self.bs)
                chunks.extend(self._walk_extents(self.f.read(self.bs)))
        return chunks

    def read_inode_bytes(self, ino: int) -> bytes:
        ind = self._read_inode(ino)
        sz = struct.unpack("<I", ind[4:8])[0] | (struct.unpack("<I", ind[108:112])[0] << 32)
        out = bytearray(sz)
        for lblk, cnt, pblk in self._walk_extents(ind[40:100]):
            self.f.seek(pblk * self.bs)
            chunk = self.f.read(cnt * self.bs)
            pos = lblk * self.bs
            if pos < sz:
                n = min(len(chunk), sz - pos)
                out[pos : pos + n] = chunk[:n]
        return bytes(out)

    def list_dir(self, ino: int) -> dict[str, int]:
        raw = self.read_inode_bytes(ino)
        pos = 0
        entries: dict[str, int] = {}
        while pos + 8 <= len(raw):
            e_ino, rec_len, name_len, _ = struct.unpack("<IHBB", raw[pos : pos + 8])
            if rec_len == 0:
                break
            if e_ino and name_len:
                entries[raw[pos + 8 : pos + 8 + name_len].decode("utf-8", "ignore")] = e_ino
            pos += rec_len
        return entries

    def read_path(self, path: str) -> bytes:
        cur = 2
        for part in [p for p in path.split("/") if p]:
            cur = self.list_dir(cur)[part]
        return self.read_inode_bytes(cur)


def extract_ipa_files_from_raw(raw_fobj) -> dict[str, bytes]:
    """Read `image/ipa_fws.{mdt,b00..}` from an ext4 `radio.raw` file stream."""
    reader = Ext4Reader(raw_fobj)
    img_ino = reader.list_dir(2)["image"]
    img_dir = reader.list_dir(img_ino)
    files = {}
    for name, ino in sorted(img_dir.items()):
        if name.startswith("ipa_fws."):
            files[name] = reader.read_inode_bytes(ino)
    if "ipa_fws.mdt" not in files:
        raise ValueError("image/ipa_fws.mdt not found in radio filesystem")
    return files


def _read_cstr(buf: bytes, off: int) -> str:
    end = buf.find(b"\x00", off)
    return buf[off : end if end >= 0 else len(buf)].decode("utf-8", "replace")


def _parse_fdt_ipa(dtb: bytes) -> dict:
    """Scan an FDT blob for `qcom,ipa`, reserved memory, SMMU CBs, and `uim1_*` nodes."""
    if len(dtb) < 40 or struct.unpack(">I", dtb[:4])[0] != FDT_MAGIC:
        return {}
    _magic, totalsize, off_struct, off_strings, _off_rsv, _ver, _lver, _boot, sz_str, sz_struct = struct.unpack(
        ">10I", dtb[:40]
    )
    if totalsize > len(dtb):
        return {}
    sb = dtb[off_struct : off_struct + sz_struct]
    strs = dtb[off_strings : off_strings + sz_str]

    pos = 0
    stack: list[tuple[str, dict[str, bytes]]] = []
    found: dict = {
        "ipa": {},
        "reserved_memory": {},
        "smmu": {},
        "uim1": dict(DEFAULT_UIM1_PINS),
    }

    def flush_node(path: str, base: str, cur_props: dict[str, bytes]):
        if base.startswith("qcom,ipa@") or "qcom,ipa" in base or (
            cur_props.get("compatible", b"").split(b"\x00")[0] == b"qcom,ipa"
        ):
            found["ipa"]["path"] = path
            if "reg" in cur_props and len(cur_props["reg"]) >= 16:
                regs = struct.unpack(f">{len(cur_props['reg']) // 4}I", cur_props["reg"])
                found["ipa"]["reg"] = [hex(x) for x in regs]
            if "interrupts" in cur_props:
                irqs = struct.unpack(f">{len(cur_props['interrupts']) // 4}I", cur_props["interrupts"])
                found["ipa"]["interrupts_cells"] = [hex(x) for x in irqs]
            if "clocks" in cur_props:
                clks = struct.unpack(f">{len(cur_props['clocks']) // 4}I", cur_props["clocks"])
                found["ipa"]["clocks_cells"] = [hex(x) for x in clks]
            if "clock-names" in cur_props:
                found["ipa"]["clock_names"] = [
                    x.decode("ascii", "ignore") for x in cur_props["clock-names"].split(b"\x00") if x
                ]
            if "pas-ids" in cur_props and len(cur_props["pas-ids"]) >= 4:
                found["ipa"]["pas_id"] = struct.unpack(">I", cur_props["pas-ids"][:4])[0]
            if "firmware-names" in cur_props:
                found["ipa"]["firmware_names"] = cur_props["firmware-names"].split(b"\x00")[0].decode("ascii", "ignore")
            if "interconnect-names" in cur_props:
                found["ipa"]["interconnect_names"] = [
                    x.decode("ascii", "ignore") for x in cur_props["interconnect-names"].split(b"\x00") if x
                ]
        elif base.startswith("ipa_fw_region@") or base.startswith("ipa_gsi_region@"):
            if "reg" in cur_props and len(cur_props["reg"]) >= 8:
                cells = struct.unpack(f">{len(cur_props['reg']) // 4}I", cur_props["reg"])
                found["reserved_memory"][base] = [hex(x) for x in cells]
        elif base.startswith("ipa_smmu_"):
            entry: dict = {}
            if "iommus" in cur_props and len(cur_props["iommus"]) >= 8:
                cells = struct.unpack(f">{len(cur_props['iommus']) // 4}I", cur_props["iommus"])
                entry["iommus"] = [hex(x) for x in cells]
            if "qcom,iommu-dma-addr-pool" in cur_props and len(cur_props["qcom,iommu-dma-addr-pool"]) >= 8:
                cells = struct.unpack(">II", cur_props["qcom,iommu-dma-addr-pool"][:8])
                entry["dma_pool"] = [hex(x) for x in cells]
            if "qcom,additional-mapping" in cur_props and len(cur_props["qcom,additional-mapping"]) >= 12:
                cells = struct.unpack(">III", cur_props["qcom,additional-mapping"][:12])
                entry["additional_mapping"] = [hex(x) for x in cells]
            found["smmu"][base] = entry
        elif base.startswith("uim1"):
            if "pins" in cur_props:
                found["uim1"][base] = [
                    x.decode("ascii", "ignore") for x in cur_props["pins"].split(b"\x00") if x
                ]

    while pos + 4 <= len(sb):
        tok, = struct.unpack(">I", sb[pos : pos + 4])
        pos += 4
        if tok == FDT_BEGIN_NODE:
            name = _read_cstr(sb, pos)
            pos = (pos + len(name) + 1 + 3) & ~3
            stack.append((name, {}))
        elif tok == FDT_PROP:
            plen, nameoff = struct.unpack(">II", sb[pos : pos + 8])
            pos += 8
            val = sb[pos : pos + plen]
            pos = (pos + plen + 3) & ~3
            if stack:
                stack[-1][1][_read_cstr(strs, nameoff)] = val
        elif tok == FDT_END_NODE:
            if stack:
                path = "/" + "/".join(n for n, _ in stack if n)
                base, cur_props = stack.pop()
                flush_node(path, base, cur_props)
        elif tok == FDT_NOP:
            continue
        elif tok == FDT_END:
            break
        else:
            break
    return found


def find_ipa_dtb_in_zip(archive: ZipFile) -> dict:
    """Scan zip members (`dtbo.img`, `vendor_boot.img`, `*.dtb`) for `qcom,ipa` FDT data."""
    best: dict = {}
    for info in archive.infolist():
        low = info.filename.lower()
        if not any(tag in low for tag in ("dtbo", "vendor_boot", ".dtb")):
            continue
        blob = archive.read(info)
        off = 0
        while True:
            idx = blob.find(b"\xd0\x0d\xfe\xed", off)
            if idx < 0:
                break
            parsed = _parse_fdt_ipa(blob[idx:])
            if parsed.get("ipa"):
                return parsed
            if not best and parsed.get("smmu"):
                best = parsed
            off = idx + 4
    return best


def write_tar(files: dict[str, bytes], out_tar: Path) -> None:
    out_tar.parent.mkdir(parents=True, exist_ok=True)
    with tarfile.open(out_tar, "w") as tf:
        for name, data in sorted(files.items()):
            ti = tarfile.TarInfo(name=name)
            ti.size = len(data)
            ti.mode = 0o644
            tf.addfile(ti, io.BytesIO(data))


def extract(
    factory_zip: Optional[Path],
    radio_raw: Optional[Path],
    dtb_path: Optional[Path],
    out_dir: Path,
) -> tuple[Path, Path]:
    """Extract `ipa-firmware.tar` and `ipa-dt.json` into `out_dir`."""
    dt_info: dict = {"uim1": dict(DEFAULT_UIM1_PINS)}
    ipa_files: dict[str, bytes] = {}

    if factory_zip is not None:
        with ZipFile(factory_zip) as zf:
            names = {Path(n).name: n for n in zf.namelist()}
            radio_name = names.get("radio.img") or names.get("NON-HLOS.bin")
            if not radio_name:
                raise ValueError("factory ZIP does not contain radio.img or NON-HLOS.bin")
            raw_bytes = unsparse_bytes(zf.read(radio_name))
            ipa_files = extract_ipa_files_from_raw(io.BytesIO(raw_bytes))
            dt_info = find_ipa_dtb_in_zip(zf) or dt_info
    elif radio_raw is not None:
        with radio_raw.open("rb") as f:
            ipa_files = extract_ipa_files_from_raw(f)
    else:
        raise ValueError("specify FACTORY_ZIP or --radio-raw")

    if dtb_path is not None:
        dt_info = _parse_fdt_ipa(dtb_path.read_bytes()) or dt_info

    out_dir.mkdir(parents=True, exist_ok=True)
    tar_path = out_dir / "ipa-firmware.tar"
    dt_path = out_dir / "ipa-dt.json"
    write_tar(ipa_files, tar_path)
    dt_path.write_text(json.dumps(dt_info, indent=2) + "\n")
    return tar_path, dt_path


def main() -> None:
    ap = argparse.ArgumentParser(description="Extract SM6225 IPA firmware and DTB properties for Fogona")
    ap.add_argument("factory_zip", nargs="?", type=Path, help="Stock XT2413-2 (-21) factory ZIP")
    ap.add_argument("--radio-raw", type=Path, help="Unpacked raw radio ext4 image instead of factory ZIP")
    ap.add_argument("--dtb", type=Path, help="Optional stock DTB blob (e.g. merged-01.dtb) for DT audit")
    ap.add_argument("--out-dir", type=Path, default=Path("build/moto-fogona"), help="Output directory")
    args = ap.parse_args()

    tar_path, dt_path = extract(args.factory_zip, args.radio_raw, args.dtb, args.out_dir)
    print(f"wrote {tar_path} and {dt_path}")


if __name__ == "__main__":
    main()
