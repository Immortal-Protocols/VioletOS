#!/usr/bin/env python3
"""Pack a directory tree into a deterministic, 4 KiB-aligned VioletOS VBDL1 RO app bundle.

Usage:
    python3 tools/vbundle.py --dir ./dist --entry bin/ladybird --manifest manifest.txt -o ladybird.vbdl
    python3 tools/vbundle.py --inspect ladybird.vbdl
"""

from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import struct
import sys

MAGIC = b"VBDL1\0\0\0"
VERSION = 1
HEADER_SIZE = 64
PAGE_ALIGN = 4096
FLAG_REG = 0
FLAG_EXEC = 1
# Header flag: the metadata holds a SHA-256 for every CHUNK bytes of the
# payload (from the 64 KiB-aligned end of the metadata to total_size), and
# every file starts on a chunk. The sealed directory then holds the hash of
# the metadata alone, and each chunk is checked when it is first read, so a
# large bundle mounts at boot without hashing all of it.
HDR_CHUNKED = 1
CHUNK_SHIFT = 16
CHUNK = 1 << CHUNK_SHIFT


def align(n: int, boundary: int) -> int:
    return (n + boundary - 1) & ~(boundary - 1)


def valid_rel_path(path: str) -> bool:
    if not path or len(path) > 512 or path.startswith("/") or path.endswith("/") or "\0" in path:
        return False
    return all(seg and seg not in (".", "..") for seg in path.split("/"))


def pack_bundle(root: Path, entry: str, manifest_text: str, chunked: bool = True) -> bytes:
    if not valid_rel_path(entry):
        raise ValueError(f"invalid entrypoint path: {entry!r}")
    files: list[tuple[str, int, bytes]] = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames.sort()
        filenames.sort()
        for name in filenames:
            full = Path(dirpath) / name
            rel = full.relative_to(root).as_posix()
            if not valid_rel_path(rel):
                raise ValueError(f"invalid relative path: {rel!r}")
            st = full.stat()
            mode = 0o100000 | (st.st_mode & 0o777)
            files.append((rel, mode, full.read_bytes()))
    files.sort(key=lambda item: item[0])
    if not files:
        raise ValueError("bundle directory has no files")
    if not any(rel == entry for rel, _, _ in files):
        raise ValueError(f"entrypoint {entry!r} not found under {root}")

    ep_bytes = entry.encode("utf-8")
    manifest_bytes = manifest_text.encode("utf-8")

    entry_path_offset = HEADER_SIZE
    entry_path_len = len(ep_bytes)
    manifest_offset = align(entry_path_offset + entry_path_len, 4)
    manifest_len = len(manifest_bytes)
    index_offset = align(manifest_offset + manifest_len, 4)

    index_len = sum(16 + align(len(rel.encode("utf-8")), 4) for rel, _, _ in files)
    file_align = CHUNK if chunked else PAGE_ALIGN

    def layout(table_len: int) -> tuple[int, int, list[int], int]:
        """Metadata end, payload start, file offsets and total size."""
        meta_end = index_offset + index_len + table_len
        start = align(meta_end, file_align)
        cursor, offsets = start, []
        for _, _, data in files:
            if not data:
                offsets.append(0)
            else:
                offsets.append(cursor)
                cursor = align(cursor + len(data), file_align)
        return meta_end, start, offsets, cursor

    table_len = 0
    if chunked:
        # The table's length moves the payload; settle it (two rounds at most).
        while True:
            _, start, _, total = layout(table_len)
            need = 32 * ((total - start) // CHUNK)
            if need == table_len:
                break
            table_len = need
    meta_end, payload_start, offsets, total_size = layout(table_len)
    table_offset = index_offset + index_len

    out = bytearray(total_size)
    struct.pack_into(
        "<8s10I4I",
        out,
        0,
        MAGIC,
        VERSION,
        HDR_CHUNKED if chunked else 0,
        len(files),
        index_offset,
        index_len,
        manifest_offset,
        manifest_len,
        entry_path_offset,
        entry_path_len,
        total_size,
        table_offset if chunked else 0,
        table_len,
        CHUNK_SHIFT if chunked else 0,
        0,
    )
    out[entry_path_offset : entry_path_offset + entry_path_len] = ep_bytes
    if manifest_bytes:
        out[manifest_offset : manifest_offset + manifest_len] = manifest_bytes

    pos = index_offset
    for (rel, mode, data), off in zip(files, offsets):
        rel_b = rel.encode("utf-8")
        flags = FLAG_EXEC if (mode & 0o111) else FLAG_REG
        struct.pack_into("<HHIII", out, pos, len(rel_b), flags, mode, off, len(data))
        pos += 16
        out[pos : pos + len(rel_b)] = rel_b
        pos += align(len(rel_b), 4)
        if data:
            out[off : off + len(data)] = data

    if chunked:
        for k in range((total_size - payload_start) // CHUNK):
            at = payload_start + k * CHUNK
            out[table_offset + 32 * k : table_offset + 32 * (k + 1)] = hashlib.sha256(out[at : at + CHUNK]).digest()
        assert meta_end == table_offset + table_len

    return bytes(out)


def inspect_bundle(path: Path) -> None:
    data = path.read_bytes()
    if len(data) < HEADER_SIZE or data[:8] != MAGIC:
        sys.exit(f"{path}: not a VBDL1 bundle")
    (
        _magic,
        version,
        flags,
        entry_count,
        index_offset,
        index_len,
        manifest_offset,
        manifest_len,
        entry_path_offset,
        entry_path_len,
        total_size,
    ) = struct.unpack_from("<8s10I", data, 0)
    entry = data[entry_path_offset : entry_path_offset + entry_path_len].decode("utf-8")
    manifest = data[manifest_offset : manifest_offset + manifest_len].decode("utf-8") if manifest_len else ""
    digest = hashlib.sha256(data).hexdigest()
    print(f"VBDL1 v{version} flags={flags} entries={entry_count} size={total_size} sha256={digest}")
    if flags & HDR_CHUNKED:
        table_offset, table_len, shift, _ = struct.unpack_from("<4I", data, 48)
        meta_end = table_offset + table_len
        start = align(meta_end, 1 << shift)
        bad = [k for k in range(table_len // 32)
               if hashlib.sha256(data[start + (k << shift) : start + ((k + 1) << shift)]).digest() != data[table_offset + 32 * k : table_offset + 32 * (k + 1)]]
        print(f"chunked: {table_len // 32} chunks of {1 << shift} bytes from 0x{start:x}; metadata sha256={hashlib.sha256(data[:meta_end]).hexdigest()}; {len(bad)} bad")
    print(f"entrypoint: {entry}")
    if manifest:
        print(f"manifest: {manifest.strip()!r}")
    pos = index_offset
    end = index_offset + index_len
    for _ in range(entry_count):
        path_len, fflags, mode, off, flen = struct.unpack_from("<HHIII", data, pos)
        pos += 16
        rel = data[pos : pos + path_len].decode("utf-8")
        pos += align(path_len, 4)
        print(f"  {oct(mode & 0o777):>6} {flen:>10} @ 0x{off:08x}  {rel}")
    assert pos == end


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--dir", type=Path, help="Input app bundle directory")
    p.add_argument("--entry", help="Relative path to entrypoint inside --dir (e.g. bin/ladybird)")
    p.add_argument("--manifest", type=Path, help="Optional VioletOS manifest file")
    p.add_argument("-o", "--out", type=Path, help="Output .vbdl path")
    p.add_argument("--inspect", type=Path, help="Inspect an existing .vbdl bundle")
    p.add_argument("--whole-hash", action="store_true", help="no chunk table (checked whole at boot, as before)")
    args = p.parse_args()

    if args.inspect:
        inspect_bundle(args.inspect)
        return
    if not args.dir or not args.entry or not args.out:
        p.error("--dir, --entry, and -o are required unless using --inspect")
    manifest_text = args.manifest.read_text("utf-8") if args.manifest else ""
    blob = pack_bundle(args.dir, args.entry, manifest_text, chunked=not args.whole_hash)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(blob)
    print(f"wrote {args.out} ({len(blob)} bytes, sha256={hashlib.sha256(blob).hexdigest()})")


if __name__ == "__main__":
    main()
