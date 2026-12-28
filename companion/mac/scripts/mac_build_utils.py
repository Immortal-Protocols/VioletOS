#!/usr/bin/env python3
"""Shared APFS cloning, hashing, chunked scanning, and Mach-O inspection helpers for macOS build/release scripts."""
from __future__ import annotations

import ctypes
import hashlib
import os
import platform
import re
import shutil
import struct
import subprocess
import sys
from pathlib import Path

MACHO_THIN_MAGICS = {
    b"\xfe\xed\xfa\xce": (">", False),
    b"\xce\xfa\xed\xfe": ("<", False),
    b"\xfe\xed\xfa\xcf": (">", True),
    b"\xcf\xfa\xed\xfe": ("<", True),
}
MACHO_FAT_MAGICS = {
    b"\xca\xfe\xba\xbe": (">", False),
    b"\xbe\xba\xfe\xca": ("<", False),
    b"\xca\xfe\xba\xbf": (">", True),
    b"\xbf\xba\xfe\xca": ("<", True),
}
MACHO_ALL_MAGICS = frozenset(MACHO_THIN_MAGICS) | frozenset(MACHO_FAT_MAGICS)

_LC_LOAD_DYLIB = 0xC
_LC_ID_DYLIB = 0xD
_LC_LOAD_WEAK_DYLIB = 0x80000018
_LC_RPATH = 0x8000001C
_LC_REEXPORT_DYLIB = 0x8000001F
_LC_LAZY_LOAD_DYLIB = 0x20
_LC_LOAD_UPWARD_DYLIB = 0x80000023
_LC_VERSION_MIN_MACOSX = 0x24
_LC_BUILD_VERSION = 0x32
_DYLIB_CMDS = frozenset({
    _LC_LOAD_DYLIB,
    _LC_ID_DYLIB,
    _LC_LOAD_WEAK_DYLIB,
    _LC_REEXPORT_DYLIB,
    _LC_LAZY_LOAD_DYLIB,
    _LC_LOAD_UPWARD_DYLIB,
})

_CPU_ARCH_ABI64 = 0x01000000
_CPU_ARCH_ABI64_32 = 0x02000000
_CPU_TYPE_X86 = 7
_CPU_TYPE_ARM = 12
_CPU_TYPE_X86_64 = _CPU_TYPE_X86 | _CPU_ARCH_ABI64
_CPU_TYPE_ARM64 = _CPU_TYPE_ARM | _CPU_ARCH_ABI64
_CPU_TYPE_ARM64_32 = _CPU_TYPE_ARM | _CPU_ARCH_ABI64_32

_clonefile_fn = None
if sys.platform == "darwin":
    try:
        _libc = ctypes.CDLL("libc.dylib", use_errno=True)
        _cf = _libc.clonefile
        _cf.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint32]
        _cf.restype = ctypes.c_int
        _clonefile_fn = _cf
    except OSError:
        _clonefile_fn = None


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_tree_manifest(root: Path) -> str:
    """Hash sorted relative file paths + digests under `root` for sound CAS keys."""
    h = hashlib.sha256()
    if root.is_file():
        h.update(f"F:{root.name}:{sha256_file(root)}\n".encode("utf-8"))
        return h.hexdigest()
    for p in sorted(root.rglob("*")):
        rel = p.relative_to(root).as_posix()
        if p.is_symlink():
            h.update(f"L:{rel}:{os.readlink(p)}\n".encode("utf-8"))
        elif p.is_file():
            h.update(f"F:{rel}:{sha256_file(p)}\n".encode("utf-8"))
    return h.hexdigest()


def remove_path(path: Path) -> None:
    if path.is_symlink() or path.is_file():
        path.unlink()
    elif path.is_dir():
        shutil.rmtree(path)


def clone_file(src: Path, dst: Path, *, mode: int | None = None) -> None:
    """APFS copy-on-write clone a single file (falling back to shutil.copy2)."""
    remove_path(dst)
    dst.parent.mkdir(parents=True, exist_ok=True)
    if _clonefile_fn is not None and not src.is_symlink():
        if _clonefile_fn(os.fsencode(src), os.fsencode(dst), 0) == 0:
            if mode is not None:
                dst.chmod(mode)
            return
    shutil.copy2(src, dst)
    if mode is not None:
        dst.chmod(mode)


def clone_dir(src: Path, dst: Path) -> None:
    """APFS copy-on-write clone an entire directory tree in one syscall when possible."""
    remove_path(dst)
    dst.parent.mkdir(parents=True, exist_ok=True)
    if _clonefile_fn is not None and not src.is_symlink():
        if _clonefile_fn(os.fsencode(src), os.fsencode(dst), 0) == 0:
            return
    shutil.copytree(src, dst, symlinks=True)


def clone_tree_filtered(
    src: Path,
    dst: Path,
    *,
    skip_dirs: frozenset[str] = frozenset(),
    skip_file_pred=None,
) -> None:
    """Clone a directory tree file-by-file via APFS clonefile while filtering unwanted entries."""
    remove_path(dst)
    dst.mkdir(parents=True, exist_ok=True)
    dst.chmod(0o755)
    for root, dirs, files in os.walk(src):
        dirs[:] = sorted(d for d in dirs if d not in skip_dirs)
        rel_root = Path(root).relative_to(src)
        target_dir = dst / rel_root
        target_dir.mkdir(parents=True, exist_ok=True)
        target_dir.chmod(0o755)
        for name in sorted(files):
            if skip_file_pred is not None and skip_file_pred(name):
                continue
            file_src = Path(root) / name
            if file_src.is_symlink() or not file_src.is_file():
                continue
            mode = 0o755 if (file_src.stat().st_mode & 0o111) else 0o644
            clone_file(file_src, target_dir / name, mode=mode)


def clear_xattrs(path: Path) -> None:
    if sys.platform == "darwin":
        subprocess.run(["/usr/bin/xattr", "-cr", str(path)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def scan_user_paths(path: Path, pattern: re.Pattern[bytes], chunk_size: int = 4 << 20, needle: bytes = b"/Users/") -> list[str]:
    """Stream `path` in chunks with fast C `needle in buf` prefilter before running regex."""
    overlap = 256
    hits: set[str] = set()
    tail = b""
    with path.open("rb") as fh:
        while True:
            chunk = fh.read(chunk_size)
            if not chunk:
                break
            buf = tail + chunk
            if needle in buf:
                for m in pattern.findall(buf):
                    hits.add(m.decode("ascii", "replace"))
            tail = buf[-overlap:] if len(buf) >= overlap else buf
    return sorted(hits)


def _cpu_arch_name(cputype: int, cpusubtype: int) -> str:
    sub = cpusubtype & 0x00FFFFFF
    if cputype == _CPU_TYPE_ARM64:
        # (12: what macOS 27's own programs carry besides)
        return {2: "arm64e", 12: "arm64e.x1"}.get(sub, "arm64")
    if cputype == _CPU_TYPE_X86_64:
        return "x86_64h" if sub == 8 else "x86_64"
    if cputype == _CPU_TYPE_ARM64_32:
        return "arm64_32"
    if cputype == _CPU_TYPE_X86:
        return "i386"
    if cputype == _CPU_TYPE_ARM:
        return {9: "armv7", 10: "armv7f", 11: "armv7s", 12: "armv7k"}.get(sub, "arm")
    return f"cpu_{cputype}_{sub}"


def _format_packed_version(ver: int) -> str:
    major = (ver >> 16) & 0xFFFF
    minor = (ver >> 8) & 0xFF
    patch = ver & 0xFF
    return f"{major}.{minor}.{patch}" if patch else f"{major}.{minor}"


def _parse_macho_slice(fh, offset: int) -> dict | None:
    fh.seek(offset)
    magic = fh.read(4)
    if magic not in MACHO_THIN_MAGICS:
        return None
    endian, is64 = MACHO_THIN_MAGICS[magic]
    hdr_rest_size = 28 if is64 else 24
    hdr_rest = fh.read(hdr_rest_size)
    if len(hdr_rest) < hdr_rest_size:
        return None
    if is64:
        cputype, cpusubtype, _filetype, ncmds, sizeofcmds, _flags, _res = struct.unpack(endian + "iiIIIII", hdr_rest)
    else:
        cputype, cpusubtype, _filetype, ncmds, sizeofcmds, _flags = struct.unpack(endian + "iiIIII", hdr_rest)

    arch = _cpu_arch_name(cputype, cpusubtype)
    cmds_data = fh.read(sizeofcmds)
    if len(cmds_data) < sizeofcmds:
        return None

    libs: list[str] = []
    rpaths: list[str] = []
    minos: str | None = None
    pos = 0
    for _ in range(ncmds):
        if pos + 8 > len(cmds_data):
            break
        cmd, cmdsize = struct.unpack_from(endian + "II", cmds_data, pos)
        if cmdsize < 8 or pos + cmdsize > len(cmds_data):
            break
        if cmd in _DYLIB_CMDS and cmdsize >= 24:
            str_off = struct.unpack_from(endian + "I", cmds_data, pos + 8)[0]
            if str_off < cmdsize:
                raw_s = cmds_data[pos + str_off : pos + cmdsize].split(b"\x00", 1)[0]
                libs.append(raw_s.decode("utf-8", "replace"))
        elif cmd == _LC_RPATH and cmdsize >= 12:
            str_off = struct.unpack_from(endian + "I", cmds_data, pos + 8)[0]
            if str_off < cmdsize:
                raw_s = cmds_data[pos + str_off : pos + cmdsize].split(b"\x00", 1)[0]
                rpaths.append(raw_s.decode("utf-8", "replace"))
        elif cmd == _LC_BUILD_VERSION and cmdsize >= 24 and minos is None:
            ver = struct.unpack_from(endian + "I", cmds_data, pos + 12)[0]
            minos = _format_packed_version(ver)
        elif cmd == _LC_VERSION_MIN_MACOSX and cmdsize >= 16 and minos is None:
            ver = struct.unpack_from(endian + "I", cmds_data, pos + 8)[0]
            minos = _format_packed_version(ver)
        pos += cmdsize

    return {"arch": arch, "libs": libs, "rpaths": rpaths, "minos": minos}


def inspect_macho(path: Path) -> dict | None:
    """Parse Mach-O (thin or FAT) header & load commands in-process.

    Returns None for non-Mach-O files (including Java .class files sharing 0xcafebabe).
    """
    try:
        file_size = path.stat().st_size
        if file_size < 28:
            return None
        with path.open("rb") as fh:
            magic = fh.read(4)
            if magic in MACHO_THIN_MAGICS:
                sl = _parse_macho_slice(fh, 0)
                if sl is None:
                    return None
                return {
                    "archs": [sl["arch"]],
                    "libs": sl["libs"],
                    "all_libs": list(sl["libs"]),
                    "rpaths": sl["rpaths"],
                    "all_rpaths": list(sl["rpaths"]),
                    "minos": sl["minos"],
                    "slices": [sl],
                }
            if magic in MACHO_FAT_MAGICS:
                endian, is_fat64 = MACHO_FAT_MAGICS[magic]
                nfat = struct.unpack(endian + "I", fh.read(4))[0]
                if nfat == 0 or nfat > 32:
                    return None
                entry_fmt = endian + ("iiQQII" if is_fat64 else "iiIII")
                entry_sz = struct.calcsize(entry_fmt)
                entries_raw = fh.read(nfat * entry_sz)
                if len(entries_raw) < nfat * entry_sz:
                    return None
                slices: list[dict] = []
                for idx in range(nfat):
                    fields = struct.unpack_from(entry_fmt, entries_raw, idx * entry_sz)
                    offset = fields[2]
                    size = fields[3]
                    if offset < 8 or offset + 28 > file_size or offset + size > file_size:
                        return None
                    sl = _parse_macho_slice(fh, offset)
                    if sl is None:
                        return None
                    slices.append(sl)
                host_arch = "arm64" if platform.machine() == "arm64" else "x86_64"
                primary = next((s for s in slices if s["arch"] == host_arch), slices[0])
                minos = primary["minos"] if primary["minos"] is not None else next((s["minos"] for s in slices if s["minos"] is not None), None)
                all_libs = list(dict.fromkeys(lib for s in slices for lib in s["libs"]))
                all_rpaths = list(dict.fromkeys(rp for s in slices for rp in s["rpaths"]))
                return {
                    "archs": [s["arch"] for s in slices],
                    "libs": primary["libs"],
                    "all_libs": all_libs,
                    "rpaths": primary["rpaths"],
                    "all_rpaths": all_rpaths,
                    "minos": minos,
                    "slices": slices,
                }
    except OSError:
        return None
    return None
