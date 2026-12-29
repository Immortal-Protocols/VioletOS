#!/usr/bin/env python3
"""Keep per-build symbols off the distribution path and resolve code locations offline."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import sys
import subprocess
import tempfile
import uuid


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def archive_root():
    # Separate from the app, DerivedData, publish directories and disposable build caches.
    configured = os.environ.get("VIOLET_SYMBOL_DIR")
    return Path(configured).expanduser().absolute() if configured else Path.home() / ".violet-symbols"


def archive(key, artifact, metadata, *, root):
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    if root.is_symlink() or root.stat().st_mode & 0o077 or root.stat().st_uid != os.getuid():
        raise ValueError("VIOLET_SYMBOL_DIR must be a private directory owned by the builder (0700)")
    dest = root / key
    with tempfile.TemporaryDirectory(dir=root) as stage:
        entry = Path(stage) / "entry"
        entry.mkdir(mode=0o700)
        if artifact.is_dir():
            shutil.copytree(artifact, entry / "app.dSYM")
            binary = entry / "app.dSYM/Contents/Resources/DWARF/Violet Agent"
        else:
            binary = entry / "component.elf"
            shutil.copyfile(artifact, binary)
        manifest = dict(metadata, id=key, symbols_sha256=digest(binary))
        (entry / "manifest.json").write_text(json.dumps(manifest, sort_keys=True, indent=2) + "\n")
        try:
            entry.rename(dest)
        except OSError:
            # A concurrent or repeated build may have already published this exact pair.
            if not dest.is_dir() or read_entry(root, key)[0] != manifest:
                raise
    return dest


def read_entry(root, key):
    if not re.fullmatch(r"(mac-[0-9a-f]{32}|vpk-[0-9a-f]{64})", key):
        raise ValueError("Invalid symbol ID")
    folder = root / key
    manifest = json.loads((folder / "manifest.json").read_text())
    binary = folder / ("app.dSYM/Contents/Resources/DWARF/Violet Agent" if key.startswith("mac-") else "component.elf")
    if manifest["id"] != key or digest(binary) != manifest["symbols_sha256"]:
        raise ValueError("Symbols missing or mismatched")
    return manifest, binary


def macho_id(path):
    output = subprocess.check_output(["xcrun", "dwarfdump", "--uuid", path], text=True)
    rows = re.findall(r"^UUID: ([\w-]+) \((\w+)\)", output, re.MULTILINE)
    if len(rows) != 1 or rows[0][1] != "arm64":
        raise ValueError("Expected one arm64 Violet Agent image")
    return "mac-" + uuid.UUID(rows[0][0]).hex


def archive_mac(app, source, *, root):
    dsym = app.with_name(app.name + ".dSYM")
    key = macho_id(app / "Contents/MacOS/Violet Agent")
    if key != macho_id(dsym / "Contents/Resources/DWARF/Violet Agent"):
        raise ValueError("Violet Agent dSYM UUID mismatch")
    return archive(key, dsym, {"arch": "arm64", "source": source}, root=root)


def llvm_tool(name):
    import violet_toolchain
    path = violet_toolchain.find_llvm_bin(name, repo=Path(__file__).resolve().parents[1])
    if not path:
        raise ValueError(f"{name} is required on PATH or in the Violet toolchain")
    return str(path)


def archive_component(elf, vpk, target, arch, *, root):
    # Check the actual executable bytes even on cache hits. The package can omit
    # trailing zeroes from the final page of .text.
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "image/packages"))
    try:
        import package_format
        import violet_arch
    finally:
        sys.path.pop(0)
    blob = vpk.read_bytes()
    # Factory-only services (including package_manager) are absent from the
    # update validator's allowlist. Its OTA policy does not apply at link time.
    if blob[:4] != b"VPK2" or package_format.package_arch(blob) != arch:
        raise ValueError(f"{elf.name}: wrong package format or architecture")
    code, _, padding = package_format.split_code(struct.unpack_from("<I", blob, 12)[0])
    data = elf.read_bytes()
    rows, names = violet_arch.sections(data)
    strings = data[rows[names][4]:][:rows[names][5]]
    sections = {strings[row[0]:].split(b"\0", 1)[0]: row for row in rows}
    text = sections.get(b".text")
    start = package_format.HEADER
    if (not text or text[5] != code or data[4] != {"aarch32": 1, "aarch64": 2}[arch]
            or data[text[4]:text[4]+code] != blob[start:start+code-padding] + bytes(padding)):
        raise ValueError(f"{elf.name}: package and ELF code mismatch")
    if b".debug_line" not in sections:
        raise ValueError(f"{elf.name}: missing line tables")
    key = "vpk-" + hashlib.sha256(blob).hexdigest()
    # An ELF may contain embedded data, including key material. Retain only debug sections.
    with tempfile.TemporaryDirectory() as tmp:
        debug = Path(tmp) / "component.debug"
        subprocess.run([llvm_tool("llvm-objcopy"), "--only-keep-debug", elf, debug], check=True)
        return archive(key, debug, {"target": target, "arch": arch, "component": elf.stem}, root=root)


def resolve(root, key, addresses):
    if not addresses or any(not 0 <= n < 2**64 for n in addresses):
        raise ValueError("Expected unsigned code locations")
    manifest, binary = read_entry(root, key)
    if key.startswith("mac-"):
        if key != macho_id(binary):
            raise ValueError("Crash UUID mismatch")
        args = ["xcrun", "atos", "-o", str(binary), "-arch", "arm64", "-offset"]
    else:
        if manifest["arch"] == "aarch32" and any(n >= 2**32 for n in addresses):
            raise ValueError("Address outside AArch32")
        args = [llvm_tool("llvm-symbolizer"), "--obj", str(binary), "--inlines", "--demangle"]
    # Never pass a report-supplied path or look up symbols over the network.
    env = dict(os.environ, DEBUGINFOD_URLS="", LLVM_SYMBOLIZER_OPTS="")
    return subprocess.check_output([*args, *map(hex, addresses)], env=env, text=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    mac = sub.add_parser("archive-mac")
    mac.add_argument("app", type=Path)
    mac.add_argument("commit")
    for name in ("mac", "vpk"):
        cmd = sub.add_parser(name)
        cmd.add_argument("identifier", help="Image UUID" if name == "mac" else "SHA-256 of exact signed VPK")
        cmd.add_argument("locations", nargs="+", type=lambda s: int(s, 0),
                         help="Image offsets" if name == "mac" else "Linked component PCs")
    args = parser.parse_args()
    try:
        root = archive_root()
        if args.command == "archive-mac":
            print(archive_mac(args.app, args.commit, root=root))
        else:
            key = "mac-" + uuid.UUID(args.identifier).hex if args.command == "mac" else "vpk-" + args.identifier
            print(resolve(root, key, args.locations), end="")
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
