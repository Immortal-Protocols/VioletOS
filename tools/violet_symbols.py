#!/usr/bin/env python3
"""Keep per-build symbols off the distribution path and resolve code locations offline."""

import argparse
from functools import lru_cache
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


REPO = Path(__file__).resolve().parents[1]
REBUILD_TARGETS = ("qemu", "qemu32", "preview", "moto", "moto32", "fogona", "fogona-ram")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def enabled():
    return os.environ.get("VIOLET_RELEASE") == "1" or bool(os.environ.get("VIOLET_SYMBOL_DIR"))


def kernel_flags(source):
    # CMake caches the value. Reset it when a developer turns symbol builds off.
    flags = "-gline-tables-only -fdebug-prefix-map=" + str(source.parent) + "=/sel4" if enabled() else ""
    return "-DCMAKE_C_FLAGS=" + flags


def c_flags():
    return ["-gline-tables-only"] if enabled() else []


def rust_flags():
    return ["-Cdebuginfo=line-tables-only"] if enabled() else []


def archive_root():
    # Separate from the app, DerivedData, publish directories and disposable build caches.
    configured = os.environ.get("VIOLET_SYMBOL_DIR")
    return Path(configured).expanduser().absolute() if configured else Path.home() / ".violet-symbols"


def private_dir(root):
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    if root.is_symlink() or root.stat().st_mode & 0o077 or root.stat().st_uid != os.getuid():
        raise ValueError("VIOLET_SYMBOL_DIR must be a private directory owned by the builder (0700)")
    return root


def debug_map_digest(path, scratch):
    # The same machine code can refer to new source lines. Bind this mapping
    # to the app, independent of ThinLTO's unstable private symbol suffixes.
    subprocess.run([llvm_tool("llvm-objcopy"), "--remove-section=.symtab",
                    "--remove-section=.strtab", path, scratch], check=True)
    return digest(scratch)


def same_app_symbols(left, right, stage):
    """ThinLTO may change private .llvm.<hash> suffixes on an identical relink.
    Require every DWARF byte to match and compare the complete multiset of
    symbol addresses, sizes, types and names with just those suffixes removed.
    """
    def identity(path, name):
        mapping = debug_map_digest(path, stage / name)
        rows = subprocess.check_output([llvm_tool("llvm-nm"), "-anS", path]).splitlines()
        # Local labels can retain a numeric disambiguator after the hash.
        return mapping, sorted(re.sub(rb"\.llvm\.[0-9]+(?=(?:\.[0-9]+)*$)", b"", row) for row in rows)

    return identity(left, "old") == identity(right, "new")


def archive(key, artifact, metadata, *, root):
    dest = private_dir(root) / key
    with tempfile.TemporaryDirectory(dir=root) as stage:
        entry = Path(stage) / "entry"
        entry.mkdir(mode=0o700)
        if artifact is None:
            binary = entry / "source.json"
            binary.write_text(json.dumps(metadata, sort_keys=True))
        elif artifact.is_dir():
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
            if not dest.is_dir():
                raise
            existing, previous = read_entry(root, key)
            if key.startswith("app-") and existing != manifest:
                if (existing["symbols_sha256"] != manifest["symbols_sha256"]
                        and same_app_symbols(previous, binary, Path(stage))):
                    # Keep the first verified pair, including its original digest.
                    manifest["symbols_sha256"] = existing["symbols_sha256"]
                if ("vbdl_code" in manifest and "vbdl_code" not in existing
                        and dict(existing, vbdl_code=manifest["vbdl_code"]) == manifest):
                    # Same ELF, line tables and metadata. Add just the new lookup ID.
                    index = entry / "manifest.json"
                    index.write_text(json.dumps(manifest, sort_keys=True, indent=2) + "\n")
                    os.replace(index, dest / "manifest.json")
                    return dest
            if existing != manifest:
                raise FileExistsError(f"{key}: ambiguous source mapping, kept existing symbols") from None
    return dest


def read_entry(root, key):
    if not re.fullmatch(r"(mac-[0-9a-f]{32}|(?:vpk|app|core|python|js)-[0-9a-f]{64})", key):
        raise ValueError("Invalid symbol ID")
    folder = root / key
    manifest = json.loads((folder / "manifest.json").read_text())
    if key.startswith("mac-"):
        binary = folder / "app.dSYM/Contents/Resources/DWARF/Violet Agent"
    elif key.startswith(("python-", "js-")):
        binary = folder / "source.json"
    else:
        binary = folder / "component.elf"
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


@lru_cache(maxsize=None)
def llvm_tool(name):
    import violet_toolchain
    path = violet_toolchain.find_llvm_bin(name, repo=Path(__file__).resolve().parents[1])
    if not path:
        raise ValueError(f"{name} is required on PATH or in the Violet toolchain")
    return str(path)


def bundle_program_id(data):
    """runtime/open/bundle.rs sealed::program_id, for a chunked VBDL1 executable."""
    size = 1 << 16
    state = hashlib.sha256(struct.pack("<I", len(data)))
    for start in range(0, len(data), size):
        state.update(hashlib.sha256(data[start:start+size].ljust(size, b"\0")).digest())
    return state.hexdigest()


def app_key(root, key):
    """An installed lazy app may supply its verified chunk ID instead of a flat file SHA."""
    if not re.fullmatch(r"app-[0-9a-f]{64}", key) or (root / key).is_dir():
        return key
    match = None
    for path in root.glob("app-*/manifest.json"):
        if json.loads(path.read_text()).get("vbdl_code") == key[4:]:
            if match is not None:
                raise ValueError("Ambiguous installed app code ID")
            match = path.parent.name
    return match or key


def split_elf(elf, arch, kind, *, root, strip="--strip-all"):
    """Return the actual distribution bytes and key binding their detached line tables."""
    with elf.open("rb") as stream:
        header = stream.read(20)
    if (len(header) != 20 or header[:4] != b"\x7fELF" or header[5] != 1 or
            (header[4], int.from_bytes(header[18:20], "little")) !=
            {"aarch32": (1, 40), "aarch64": (2, 183)}[arch]):
        raise ValueError("Unexpected target architecture")
    with tempfile.TemporaryDirectory() as tmp:
        clean = Path(tmp) / "image"
        debug = Path(tmp) / "symbols"
        copy = llvm_tool("llvm-objcopy")
        subprocess.run([copy, "--only-keep-debug", elf, debug], check=True)
        if b".debug_line\0" not in debug.read_bytes():
            raise ValueError(f"{elf.name}: missing line tables")
        options = []
        if kind == "app":
            # Non-allocated ELF section. No paths, source, DWARF or loaded bytes.
            marker = Path(tmp) / "map-id"
            marker.write_bytes(bytes.fromhex(debug_map_digest(debug, Path(tmp) / "map")))
            options = ["--add-section=.violet.id=" + str(marker)]
        subprocess.run([copy, strip, *options, elf, clean], check=True)
        data = clean.read_bytes()
        key = kind + "-" + hashlib.sha256(data).hexdigest()
        # Only debug sections may go into the archive. Neither the app nor its
        # packaging metadata (URLs, permissions, developer identity) goes in.
        metadata = {"arch": arch}
        if kind == "app":
            metadata["vbdl_code"] = bundle_program_id(data)
        archive(key, debug, metadata, root=root)
        return data, key


def app_image(elf, arch, *, root=None):
    """Do not overwrite Cargo's linked output. Only strip its distribution copy."""
    if root is None and not enabled():
        return elf.read_bytes()
    return split_elf(elf, arch, "app", root=root or archive_root())[0]


def python_image(source, *, root):
    """A shebang added by the packager shifts traceback lines by one."""
    original = source.encode()
    shift = int(not source.startswith("#!"))
    data = b"#!/bin/python3\n" * shift + original
    python_source(data, root=root, added=shift)
    return data


def python_source(data, *, root, added=0):
    """A directory entry from initfs already has the exact bytes Python runs."""
    original = data[len(b"#!/bin/python3\n"):] if added else data
    key = "python-" + hashlib.sha256(data).hexdigest()
    length = len(original.replace(b"\r\n", b"\n").replace(b"\r", b"\n").split(b"\n"))
    length -= int(not original or original.endswith((b"\r", b"\n")))
    archive(key, None, {"source_sha256": hashlib.sha256(original).hexdigest(),
                        "lines_added": added, "length": length}, root=root)
    return key


def javascript_map(parts, *, root):
    """The SDK concatenates three files verbatim. Index the exact boundaries without retaining source."""
    bundle = hashlib.sha256()
    segments = []
    widths = []
    line, column = 1, 0
    last_cr = False
    for name, data in parts:
        if name not in ("platform-render.js", "game.js", "target-loop.js"):
            raise ValueError("Unknown JavaScript source")
        bundle.update(data)
        if not data:
            continue
        # One-based lines and zero-based UTF-16 columns, as in source maps.
        text = data.decode("utf-8")
        # If a CRLF crosses a boundary, the bundle has one line break.
        # In the second source its LF still advances the local line number.
        skipped = int(last_cr and text.startswith("\n"))
        last_cr = text.endswith("\r")
        lines = re.split(r"\r\n|[\r\n\u2028\u2029]", text[skipped:])
        segments.append({"name": name, "start": [line, column], "skip": skipped,
                         "sha256": hashlib.sha256(data).hexdigest()})
        for part in lines[:-1]:
            widths.append(column + len(part.encode("utf-16-le")) // 2)
            column = 0
            line += 1
        column += len(lines[-1].encode("utf-16-le")) // 2
    widths.append(column)
    return archive("js-" + bundle.hexdigest(), None, {"segments": segments, "end": [line, column],
                                                      "widths": widths}, root=root)


def script_location(record, locations):
    if len(locations) != 2:
        raise ValueError("Expected a generated line and a zero-based UTF-16 column")
    line, col = locations
    if (line < 1 or col < 0 or [line, col] >= record["end"] or
            "widths" in record and col >= record["widths"][line - 1]):
        raise ValueError("Outside the generated script")
    for part in reversed(record["segments"]):
        if [line, col] >= part["start"]:
            origin, start = part["start"]
            return (f"{part['name']}:{line-origin+1+part.get('skip', 0)}:{col-start if line == origin else col} "
                    f"(source SHA-256 {part['sha256']})\n")
    raise ValueError("No JavaScript mapping")


def system_image(out, target, arch, kernel, distribution, *, loader="loader", options=None):
    """Store only detached symbols and a small, non-executable build receipt."""
    if not enabled():
        return
    root = archive_root()
    modules = {}
    for name, elf in [("kernel", kernel / "kernel.elf"), ("supervisor", out / "root.elf"),
                      ("loader", out / (loader + ".elf"))]:
        _, modules[name] = split_elf(elf, arch, "core", root=root, strip="--strip-debug")
    receipt = {"format": 1, "target": target, "arch": arch, "modules": modules,
               "image": digest(out / distribution), "options": options or {},
               "release": os.environ.get("VIOLET_RELEASE") == "1"}
    repo = REPO
    result = subprocess.run(["git", "-C", repo, "rev-parse", "HEAD"], capture_output=True, text=True)
    if result.returncode == 0:
        receipt["commit"] = result.stdout.strip()
        receipt["dirty"] = bool(subprocess.check_output(
            ["git", "-C", repo, "status", "--porcelain", "--untracked-files=normal"]))
    import violet_toolchain as tc
    rustc = tc.find_rustc("aarch64-unknown-none" if arch == "aarch64" else "armv7a-none-eabi", repo=repo)
    for tool, path in [("rustc", rustc), ("clang", llvm_tool("clang")), ("lld", llvm_tool("ld.lld"))]:
        if path:
            receipt[tool] = subprocess.check_output([path, "--version"], text=True).splitlines()[0]
    for env in ("VIOLET_SYSTEM_VERSION", "VIOLET_CORES", "VIOLET_RELEASE_PARITY", "VIOLET_OPEN_LDSO",
                "VIOLET_BOOT_BIND_APPS", "VIOLET_MCS", "VIOLET_OPEN_NO_PYTHON",
                "VIOLET_EMULATOR_STUDIO_DEFAULT", "VIOLET_TEST_FAULT", "VIOLET_TEST_USB_PROMPTS"):
        value = os.environ.get(env, "")
        if value.isdecimal() and len(value) <= 12:
            receipt["options"][env] = value
    if os.environ.get("VIOLET_OPEN_OPT") in ("s", "z"):
        receipt["options"]["VIOLET_OPEN_OPT"] = os.environ["VIOLET_OPEN_OPT"]
    app_index = out / "initfs.cpio.symbols.json"
    if app_index.is_file() and (out / "initfs.cpio").is_file():
        apps = json.loads(app_index.read_text())
        if apps["sha256"] == digest(out / "initfs.cpio"):
            receipt["apps"] = apps["apps"]
            receipt["initfs"] = apps["sha256"]
    # The component builder knows which files belong to this build, even when
    # the package directory still contains binaries from a different board.
    package_index = out / "catalog.symbols.json"
    if package_index.is_file() and (out / "catalog.bin").is_file():
        catalog = json.loads(package_index.read_text())
        if catalog["sha256"] == digest(out / "catalog.bin"):
            receipt["services"] = catalog["services"]
    keys = set(modules.values()) | set(receipt.get("apps", {}).values())
    keys.update("vpk-" + row["vpk"] for row in receipt.get("services", {}).values())
    receipt["symbols"] = {key: read_entry(root, key)[0]["symbols_sha256"] for key in keys}
    directory = private_dir(root / "images")
    with tempfile.NamedTemporaryFile(dir=directory, mode="w", delete=False) as tmp:
        json.dump(receipt, tmp, sort_keys=True, indent=2)
        tmp.write("\n")
    name = receipt["image"] + "-" + receipt.get("initfs", "none")[:16] + ".json"
    os.replace(tmp.name, directory / name)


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
        return archive(key, debug, {"arch": arch, "component": elf.stem,
                                   "payload_sha256": hashlib.sha256(blob[:-package_format.TRAILER]).hexdigest()}, root=root)


def resolve(root, key, addresses):
    if not addresses or any(not 0 <= n < 2**64 for n in addresses):
        raise ValueError("Expected unsigned code locations")
    key = app_key(root, key)
    manifest, binary = read_entry(root, key)
    if key.startswith("js-"):
        return script_location(json.loads(binary.read_text()), addresses)
    if key.startswith("python-"):
        record = json.loads(binary.read_text())
        lines = [n - record["lines_added"] for n in addresses]
        if any(n < 1 or n > record["length"] for n in lines):
            raise ValueError("Line outside the packaged Python source")
        return "".join(f"main.py:{n} (source SHA-256 {record['source_sha256']})\n" for n in lines)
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


def rebuild_command(target):
    if target not in REBUILD_TARGETS:
        raise ValueError("Unsupported rebuild target")
    if target.startswith("fogona"):
        args = [sys.executable, "targets/moto-g-play-2024/build.py", "--out", "build/sel4/rebuild-" + target]
        if target == "fogona-ram":
            args += ["--timeout-sec", "240", "--lightweight", "--no-radio", "--no-gpu", "--volatile-storage"]
        return args
    args = [sys.executable, "tools/build_sel4.py", "qemu" if target == "preview" else target]
    if not target.endswith("32"):
        args.extend(["--out", "build/sel4/rebuild-" + target])
    return args


def matching_package(root, key, shipped):
    """A different signing trailer is OK only after matching the entire shipped VPK and all executable payload bytes."""
    if not key.startswith("vpk-") or not shipped.is_file() or shipped.stat().st_size > 4 * 1024 * 1024:
        raise ValueError("Expected one shipped service package")
    blob = shipped.read_bytes()
    if ("vpk-" + hashlib.sha256(blob).hexdigest() != key or len(blob) < 104 or
            blob[:4] != b"VPK2" or blob[-80:-76] != b"VSG1" or
            struct.unpack_from("<I", blob, 16)[0] != len(blob) - 104):
        raise ValueError("Shipped package mismatch")
    payload = hashlib.sha256(blob[:-80]).hexdigest()
    for folder in root.glob("vpk-*"):
        manifest, _ = read_entry(root, folder.name)
        if manifest.get("payload_sha256") == payload:
            return folder.name
    raise ValueError("The rebuilt service payload differs from the shipped version")


def rebuild(target, commit, key, locations, shipped=None):
    """Build only the maintainer's already checked-out source, with a fixed local recipe.
    Never fetch or check out a revision, use a command from a report or call a signing/release pipeline.
    """
    cmd = rebuild_command(target)
    if not re.fullmatch(r"(?:core|app|vpk)-[0-9a-f]{64}", key):
        raise ValueError("An exact OS module, app or signed VPK hash is required")
    if not re.fullmatch(r"[0-9a-f]{40}", commit or ""):
        raise ValueError("Use --commit with the full, trusted source commit")
    def verify():
        def git(*args):
            return subprocess.check_output(["git", *args], cwd=REPO, text=True).strip()
        if git("rev-parse", "HEAD") != commit or git("status", "--porcelain", "--untracked-files=normal"):
            raise ValueError("Rebuild requires a clean checkout at the requested commit")
    verify()
    with tempfile.TemporaryDirectory(prefix="violet-symbols-") as tmp:
        root = Path(tmp)
        env = dict(os.environ, VIOLET_SYMBOL_DIR=tmp, VIOLET_RELEASE="0",
                   VIOLET_ARCH="aarch32" if target.endswith("32") else "aarch64")
        if target == "preview":
            env.update(VIOLET_EMULATOR_STUDIO_DEFAULT="1", VIOLET_OPEN_LDSO="1")
        # Keep compile options from the local maintainer, never paths to release signing material.
        for name in list(env):
            if name.startswith("VIOLET_") and ("SIGN" in name or "PRIVATE" in name or name.endswith("_KEY")):
                env.pop(name)
        subprocess.run(cmd, cwd=REPO, env=env, stdout=sys.stderr, check=True)
        verify()
        if shipped:
            key = matching_package(root, key, shipped)
        key = app_key(root, key)
        if not (root / key).is_dir():
            raise ValueError("No exact artifact match. Check target, flags, dependencies and compiler versions.")
        return resolve(root, key, locations)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    mac = sub.add_parser("archive-mac")
    mac.add_argument("app", type=Path)
    mac.add_argument("commit")
    for name in ("mac", "vpk", "app", "core", "python", "js"):
        cmd = sub.add_parser(name)
        cmd.add_argument("identifier", help="Image UUID" if name == "mac" else "SHA-256 of exact matching artifact")
        cmd.add_argument("locations", nargs="+", type=lambda s: int(s, 0),
                         help="Image offsets" if name == "mac" else "Traceback lines" if name == "python" else
                              "Line and zero-based UTF-16 column" if name == "js" else "Linked PCs")
        if name in ("vpk", "app", "core"):
            cmd.add_argument("--rebuild", choices=REBUILD_TARGETS, help="Build locally from a clean trusted checkout")
            cmd.add_argument("--commit", help="Full source commit required by --rebuild")
        if name == "vpk":
            cmd.add_argument("--shipped", type=Path, help="Exact shipped VPK for a differently signed rebuild")
    args = parser.parse_args()
    try:
        root = archive_root()
        if args.command == "archive-mac":
            print(archive_mac(args.app, args.commit, root=root))
        else:
            key = "mac-" + uuid.UUID(args.identifier).hex if args.command == "mac" else args.command + "-" + args.identifier
            if getattr(args, "rebuild", None):
                print(rebuild(args.rebuild, args.commit, key, args.locations, getattr(args, "shipped", None)), end="")
            else:
                if getattr(args, "commit", None) or getattr(args, "shipped", None):
                    raise ValueError("--commit and --shipped require --rebuild")
                print(resolve(root, key, args.locations), end="")
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
