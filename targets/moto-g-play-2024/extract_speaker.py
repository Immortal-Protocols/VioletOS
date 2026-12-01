"""Extract the RETUS speaker calibration and amplifier profile from the factory ZIP.

    python3 targets/moto-g-play-2024/extract_speaker.py FACTORY.zip [--cache DIR]

The two files live in the factory `vendor_a` partition, inside the dynamic
`super` image that the ZIP ships as `super.img_sparsechunk.N`. This expands the
sparse chunks, reads `vendor_a`'s extents from the LP metadata and unpacks it
with `fsck.erofs` (`brew install erofs-utils`), so Android's simg2img and
lpunpack are not needed. Output: DIR/service-ref/vendor-files/..., where DIR is
the shared firmware cache (build/moto-fogona in the primary checkout).
"""
import argparse
import hashlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
FILES = (
    "etc/acdbdata/bengal_idp/IDP_acdb_cal.acdb",
    "firmware/aw882xx_acf.bin",
)
SPARSE_MAGIC = 0xED26FF3A
LP_MAGIC = 0x414C5030
LP_METADATA = 4096 + 2 * 4096  # reserved bytes, then primary and backup geometry


def expand_super(factory, out):
    """Write the full super image from the ZIP's sparse chunks (holes stay sparse)."""
    z = zipfile.ZipFile(factory)
    chunks = sorted((n for n in z.namelist() if re.search(r"super\.img_sparsechunk\.\d+$", n)),
                    key=lambda n: int(n.rsplit(".", 1)[1]))
    if not chunks:
        sys.exit(f"{factory} has no super.img_sparsechunk.N members")
    end = 0
    with open(out, "wb") as dst:
        for name in chunks:
            with z.open(name) as f:
                magic, _, _, fhs, chs, blk, _, count, _ = struct.unpack("<IHHHHIIII", f.read(28))
                if magic != SPARSE_MAGIC:
                    sys.exit(f"{name} is not an Android sparse image")
                f.read(fhs - 28)
                pos = 0
                for _ in range(count):
                    kind, _, blocks, _ = struct.unpack("<HHII", f.read(12))
                    f.read(chs - 12)
                    n = blocks * blk
                    if kind == 0xCAC1:  # raw
                        dst.seek(pos)
                        while n:
                            buf = f.read(min(n, 1 << 22))
                            dst.write(buf)
                            n -= len(buf)
                    elif kind == 0xCAC2:  # fill
                        fill = f.read(4)
                        if fill != bytes(4):
                            dst.seek(pos)
                            dst.write(fill * (n // 4))
                    elif kind == 0xCAC4:  # crc32
                        f.read(4)
                    elif kind != 0xCAC3:  # don't care
                        sys.exit(f"{name}: unknown sparse chunk {kind:#x}")
                    pos += blocks * blk
                end = max(end, pos)
        dst.truncate(end)


def extract_partition(super_img, name, out):
    with open(super_img, "rb") as s:
        s.seek(LP_METADATA)
        header = s.read(128)
        magic, _, _, header_size = struct.unpack_from("<IHHI", header, 0)
        if magic != LP_MAGIC:
            sys.exit("super image has no LP metadata")
        tables_size = struct.unpack_from("<I", header, 44)[0]
        p_off, p_num, p_size, e_off, e_num, e_size = struct.unpack_from("<6I", header, 80)
        s.seek(LP_METADATA + header_size)
        tables = s.read(tables_size)
        extents = [struct.unpack_from("<QIQI", tables, e_off + i * e_size) for i in range(e_num)]
        for i in range(p_num):
            raw, _, first, count, _ = struct.unpack_from("<36sIIII", tables, p_off + i * p_size)
            if raw.rstrip(b"\0").decode() != name:
                continue
            with open(out, "wb") as dst:
                for sectors, target, sector, _ in extents[first:first + count]:
                    if target != 0:
                        sys.exit(f"{name}: unsupported extent type {target}")
                    s.seek(sector * 512)
                    n = sectors * 512
                    while n:
                        buf = s.read(min(n, 1 << 22))
                        dst.write(buf)
                        n -= len(buf)
            return
    sys.exit(f"super image has no {name} partition")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("factory", type=Path)
    p.add_argument("--cache", type=Path, help="firmware cache (default: the shared build/moto-fogona)")
    args = p.parse_args()
    fsck = shutil.which("fsck.erofs")
    if not fsck:
        sys.exit("fsck.erofs is missing: brew install erofs-utils")
    if args.cache is None:
        sys.path.insert(0, str(HERE))
        from build import firmware_cache
        args.cache = firmware_cache()
    dest = args.cache / "service-ref/vendor-files"
    with tempfile.TemporaryDirectory(prefix="fogona-vendor-", dir=args.cache.parent if args.cache.parent.is_dir() else None) as tmp:
        tmp = Path(tmp)
        expand_super(args.factory, tmp / "super.img")
        extract_partition(tmp / "super.img", "vendor_a", tmp / "vendor_a.img")
        (tmp / "super.img").unlink()
        subprocess.run([fsck, f"--extract={tmp / 'vendor'}", str(tmp / "vendor_a.img")], check=True,
                       stdout=subprocess.DEVNULL)
        for rel in FILES:
            target = dest / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(tmp / "vendor" / rel, target)
            print(f"{target} ({target.stat().st_size:,} bytes, sha256 {hashlib.sha256(target.read_bytes()).hexdigest()[:16]}…)")


if __name__ == "__main__":
    main()
