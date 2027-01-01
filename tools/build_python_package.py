#!/usr/bin/env python3
"""Python for the phone as one installable package (runtime/open/appstore.rs).

    python3 tools/build_python_package.py [OUT]   # default build/python-package-gpu-v1-aarch64.vgz

VIOLET_ARCH=aarch32 packs the 32-bit Python instead (build/python-package-gpu-v1-aarch32.vgz).

The Moto G Play image bundles these runtime files. On images that omit
Python, the agent can install the same files as a package. Its format is
"VGZ1", the gzip length
and the gzip of a cpio archive holding:

- /bin/python3: CPython 3.12, static for AArch64 (or ARMv7) musl (tools/build_python.py python)
- /lib/python312.zip: the standard library, compiled to .pyc on this Mac
  (Homebrew's python3.12, the same release), minus what cannot run on the phone
- /lib/python3.12/violet.py and violet_font.bin: the phone's API for Python apps
  (apps/lib/python) and the letters of the Go fonts at fixed sizes

About 5 MB, unpacked into /bin and /lib at every start.
"""
import gzip
import io
import json
import re
import os
import py_compile
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import build_initfs  # noqa: E402
import build_python  # noqa: E402

FONT = ROOT / "build/violet-font.bin"
# Homebrew's or uv's python3.12, else the first python3.12 on PATH (as tools/build_python.py looks).
def _find_host_python():
    uv_pythons = sorted(
        str(p) for p in Path.home().glob(".local/share/uv/python/cpython-3.12*-macos-*/bin/python3.12")
    )
    for candidate in (
        os.environ.get("VIOLET_HOST_PYTHON"),
        os.environ.get("VIOLET_HOST_PYTHON312"),
        "/opt/homebrew/bin/python3.12",
        "/opt/homebrew/opt/python@3.12/bin/python3.12",
        str(Path.home() / ".local/bin/python3.12"),
        *uv_pythons,
        shutil.which("python3.12"),
    ):
        if candidate and Path(candidate).exists():
            return candidate
    return "/opt/homebrew/bin/python3.12"


HOST_PYTHON = _find_host_python()
# Parts of the standard library that need what the phone lacks (a terminal,
# Tk, a compiler, pip) or that only test CPython.
# The two Violet modules ship as source next to the font atlas, outside the zip.
LEAVE_OUT = {"violet.py", "violet_gpu.py", "violet_list.py", "idlelib", "tkinter", "turtledemo", "test", "ensurepip", "lib2to3", "venv", "site-packages",
             "pydoc_data", "curses", "dbm", "sqlite3", "__phello__", "turtle.py", "idle.py",
             # No processes, consoles, mail or debuggers on the phone.
             "multiprocessing", "concurrent", "unittest", "doctest.py", "pdb.py", "pydoc.py", "bdb.py", "profile.py",
             "cProfile.py", "pstats.py", "trace.py", "tracemalloc.py", "timeit.py", "pty.py", "tty.py", "getpass.py",
             "imaplib.py", "nntplib.py", "poplib.py", "smtplib.py", "ftplib.py", "telnetlib.py", "mailbox.py",
             "mailcap.py", "xmlrpc", "wsgiref", "cgi.py", "cgitb.py", "webbrowser.py", "subprocess.py", "venv",
             "ctypes", "_pydecimal.py", "pydoc.py", "lzma.py", "bz2.py", "crypt.py", "msilib", "zipapp.py",
             "tabnanny.py", "pyclbr.py", "modulefinder.py", "symtable.py", "compileall.py", "aifc.py", "sunau.py",
             "sndhdr.py", "chunk.py", "uu.py", "xdrlib.py", "nturl2path.py", "_aix_support.py", "_osx_support.py",
             "antigravity.py", "this.py", "__hello__.py", "asyncio"}
# Text encodings beyond these are rare in an app; the rest of encodings/ is 1.7 MB.
ENCODINGS = {"__init__.py", "aliases.py", "utf_8.py", "utf_8_sig.py", "ascii.py", "latin_1.py", "utf_16.py",
             "utf_16_le.py", "utf_16_be.py", "utf_32.py", "utf_32_le.py", "utf_32_be.py", "idna.py", "punycode.py",
             "raw_unicode_escape.py", "unicode_escape.py", "charmap.py", "cp1252.py", "cp437.py", "base64_codec.py",
             "hex_codec.py", "zlib_codec.py"}


def font():
    """The glyph atlas from apps/lib/violet/examples/font_atlas.rs."""
    # Also rebuild an atlas left by a previous version of the app generator.
    library = ROOT / "apps/lib/violet"
    inputs = (library / "examples/font_atlas.rs", library / "fonts/faceplate/Inter-Regular.ttf",
              library / "fonts/faceplate/Inter-Medium.ttf")
    if not FONT.exists() or any(path.exists() and path.stat().st_mtime_ns > FONT.stat().st_mtime_ns for path in inputs):
        rustc, _ = build_initfs.toolchain(build_initfs.app()["target"])   # any toolchain the build has: this runs on the Mac
        env = dict(os.environ, RUSTC=str(rustc), CARGO_HOME=str(ROOT / "build/cargo-home"))
        subprocess.run([str(rustc.parent / "cargo"), "run", "-q", "--release", "--example", "font_atlas", "-p", "violet",
                        "--target-dir", str(ROOT / "build/open-cargo-host"), "--", str(FONT)],
                       cwd=ROOT / "apps", env=env, check=True)
    return FONT.read_bytes()


def letter_font(ttf, letter):
    """A font of this one letter, and only what fontdue reads of it: fontdue loads all of a font at once,
    and on the phone the memory for a whole alphabet costs more time than a page of text."""
    import font_trim
    tables = font_trim._tables(ttf)
    table = lambda tag: ttf[tables[tag][0]:sum(tables[tag])]
    head, count = table("head"), struct.unpack_from(">H", table("maxp"), 4)[0]
    long = struct.unpack_from(">h", head, 50)[0]
    loca = [v if long else 2 * v for v in struct.unpack_from(f">{count + 1}{'I' if long else 'H'}", table("loca"))]
    glyph = font_trim._cmap(ttf, tables)[letter]
    outline = table("glyf")[loca[glyph]:loca[glyph + 1]]
    if outline and struct.unpack_from(">h", outline)[0] < 0:
        raise SystemExit(f"Letter {letter:#x} is made of other glyphs")
    wide = struct.unpack_from(">H", table("hhea"), 34)[0]
    advance = table("hmtx")[4 * min(glyph, wide - 1):][:2]
    outline += bytes(-len(outline) % 4)
    keep = {"cmap": struct.pack(">HHHHIHHIIIIII", 0, 1, 3, 10, 12, 12, 0, 28, 0, 1, letter, letter, 1),
            "glyf": outline, "head": head[:50] + struct.pack(">h", 1) + head[52:],
            "hhea": table("hhea")[:34] + struct.pack(">H", 2), "hmtx": bytes(4) + advance + bytes(2),
            "loca": struct.pack(">3I", 0, 0, len(outline)), "maxp": struct.pack(">IH", 0x00005000, 2)}
    out, body, at = struct.pack(">IHHHH", 0x00010000, len(keep), 0, 0, 0), b"", 12 + 16 * len(keep)
    for tag, data in keep.items():
        out += struct.pack(">4sIII", tag.encode(), 0, at + len(body), len(data))
        body += data + bytes(-len(data) % 4)
    return out + body


def phone_font(atlas):
    """The atlas with a font of each letter in place of the drawn letters, which the phone's Python draws from
    them (apps/lib/violet/src/python_font.rs): "VFNP", the atlas's table, then regular and bold: a count, and
    each letter, the length of its font and the font."""
    if atlas[:4] != b"VFNT":
        raise SystemExit("Not a font atlas")
    out, at, letters = bytearray(b"VFNP" + atlas[4:6]), 6, set()
    for _ in range(struct.unpack_from("<H", atlas, 4)[0]):
        count = struct.unpack_from("<H", atlas, at + 8)[0]
        out += atlas[at:at + 10]
        at += 10
        for _ in range(count):
            letters.add(struct.unpack_from("<I", atlas, at)[0])
            out += atlas[at:at + 16] + bytes(4)   # the place of its pixels in the atlas
            at += 20
    for name in ("Go-Regular.ttf", "Go-Bold.ttf"):
        ttf = (ROOT / "apps/lib/violet/fonts" / name).read_bytes()
        out += struct.pack("<H", len(letters))
        for letter in sorted(letters):
            one = letter_font(ttf, letter)
            out += struct.pack("<IH", letter, len(one)) + one
    return bytes(out)


def default_out(arch):
    """Keep older cached interpreters without _violet_gpu out of new installs.
    The Mac companion uses the same versioned filename for each architecture."""
    return ROOT / f"build/python-package-gpu-v1-{arch}.vgz"


def stdlib_zip(python_root, *, preview=False, store_modules=False):
    """The standard library as sourceless .pyc files in a zip (zipimport reads them)."""
    lib = python_root / "lib/python3.12"
    # Bytecode is independent of ARM word size, but must match the target
    # interpreter's format. Read that format from the pinned CPython sources.
    target_importer = lib / "importlib/_bootstrap_external.py"
    if not target_importer.is_file():
        raise SystemExit("Missing target Python bytecode format")
    match = re.search(r"(?m)^MAGIC_NUMBER = \((\d+)\)\.to_bytes\(2, 'little'\) \+ b'\\r\\n'$",
                      target_importer.read_text())
    if match is None:
        raise SystemExit("Cannot identify the target Python bytecode format")
    expected_magic = int(match[1]).to_bytes(2, "little") + b"\r\n"
    expected_version = tuple(map(int, build_python.PYTHON[0].split("-")[1].split(".")[:2]))
    check = subprocess.run([HOST_PYTHON, "-c",
        "import sys,json,importlib.util; print(json.dumps(dict(version=list(sys.version_info[:2]), "
        "implementation=sys.implementation.name, magic=importlib.util.MAGIC_NUMBER.hex())))"],
        capture_output=True, text=True)
    try:
        compiler = json.loads(check.stdout)
    except (ValueError, TypeError):
        compiler = {}
    if not isinstance(compiler, dict):
        compiler = {}
    if (check.returncode != 0 or compiler.get("implementation") != "cpython"
            or compiler.get("version") != list(expected_version)
            or compiler.get("magic") != expected_magic.hex()):
        raise SystemExit(f"Need CPython {'.'.join(map(str, expected_version))} matching target bytecode "
                         f"{expected_magic.hex()}; incompatible compiler: {HOST_PYTHON}")
    def wanted(p):
        rel = p.relative_to(lib)
        if preview:
            # A zip package hides its source directory. Keep every submodule
            # of included packages, and retain excluded whole packages (e.g.
            # venv, which reads adjacent scripts) at their existing source paths.
            return rel.parts[0] not in LEAVE_OUT
        parts = rel.parts
        # The program itself has these, and imports its own before it looks in the zip.
        if ".".join(rel.with_suffix("").parts) in build_python.FROZEN:
            return False
        if any(part in LEAVE_OUT for part in parts):
            return False
        return parts[0] != "encodings" or parts[-1] in ENCODINGS
    sources = [p for p in sorted(lib.rglob("*.py")) if wanted(p)]
    resources = []
    if preview:
        resources = [p for p in sorted(lib.rglob("*"))
            if p.is_file() and p.suffix not in {".py", ".pyc"}
            and "__pycache__" not in p.relative_to(lib).parts
            and p.relative_to(lib).parts[0] not in LEAVE_OUT
            and (lib / p.relative_to(lib).parts[0] / "__init__.py").is_file()]
    buf = io.BytesIO()
    with tempfile.TemporaryDirectory() as tmp:
        # Compile with the Mac's 3.12 (the same bytecode as the phone's), one process.
        listing = Path(tmp) / "files.txt"
        listing.write_text("\n".join(f"{p}\t{Path(tmp) / p.relative_to(lib)}c\t/lib/python3.12/{p.relative_to(lib)}" for p in sources))
        optimization = 0 if preview else 2
        script = ("import py_compile,sys\n"
                  "for line in open(sys.argv[1]).read().splitlines():\n"
                  "    src, out, shown = line.split('\\t')\n"
                  f"    py_compile.compile(src, out, shown, doraise=True, optimize={optimization},\n"
                  "        invalidation_mode=py_compile.PycInvalidationMode.UNCHECKED_HASH)\n")
        subprocess.run([HOST_PYTHON, "-c", script, str(listing)], check=True)
        method = zipfile.ZIP_STORED if store_modules else zipfile.ZIP_DEFLATED
        with zipfile.ZipFile(buf, "w") as z:
            for p in sources:
                pyc = Path(tmp) / f"{p.relative_to(lib)}c"
                if not pyc.is_file() or pyc.read_bytes()[:4] != expected_magic:
                    raise SystemExit(f"Invalid target bytecode for {p.relative_to(lib)}")
                # Without the time of this build: same sources, same image.
                info = zipfile.ZipInfo(f"{p.relative_to(lib)}c")
                info.external_attr = 0o100644 << 16
                z.writestr(info, pyc.read_bytes(), method, 9)
            for p in resources:
                info = zipfile.ZipInfo(str(p.relative_to(lib)))
                info.external_attr = 0o100644 << 16
                z.writestr(info, p.read_bytes(), zipfile.ZIP_DEFLATED, 9)
    return buf.getvalue()


def runtime_files(arch, *, compact=False):
    target = build_python.target(arch, compact=compact)
    python_root = target.pyroot
    binary = python_root / "bin/python3"
    if not binary.exists():
        build_python.build_python(target)
    # Use the same ELF checks for the bundled runtime and the downloadable package.
    import elf_check
    try:
        elf_check.check({"bin/python3": binary.read_bytes()}, allow_fixed=elf_check.fixed_allowed(), arch=arch)
    except SystemExit as e:
        raise SystemExit(f"{e}\nrelink it with VIOLET_ARCH={arch} python3 tools/build_python.py python")
    # Reject unsafe binaries before deciding whether a cached runtime needs refreshing.
    if not build_python.runtime_current(target) or not build_python.has_https(binary):
        build_python.build_python(target)
    stdlib = stdlib_zip(python_root, store_modules=compact)
    return {
        "bin/python3": (binary.read_bytes(), 0o100755),
        "lib/python3.12/violet-https-v1": (b"1\n", 0o100644),
        "lib/python312.zip": (stdlib, 0o100644),
        # The landmark CPython looks for to find its library (the code is in the zip).
        "lib/python3.12/os.py": (b"", 0o100644),
        "lib/python3.12/lib-dynload/.keep": (b"", 0o100644),
        "lib/python3.12/violet.py": ((ROOT / "apps/lib/python/violet.py").read_bytes(), 0o100644),
        "lib/python3.12/violet_gpu.py": ((ROOT / "apps/lib/python/violet_gpu.py").read_bytes(), 0o100644),
        "lib/python3.12/violet_list.py": ((ROOT / "apps/lib/python/violet_list.py").read_bytes(), 0o100644),
        "lib/python3.12/violet_font.bin": (phone_font(font()), 0o100644),
    }


def archive(arch):
    files = runtime_files(arch)
    blob = bytearray()
    dirs = sorted({str(q) for p in files for q in Path(p).parents if str(q) != "."})
    for d in dirs:
        blob += build_initfs.entry(d, b"", stat.S_IFDIR | 0o755)
    for name, (data, mode) in sorted(files.items()):
        blob += build_initfs.entry(name, data, mode)
    blob += build_initfs.entry("TRAILER!!!", b"", 0)
    packed = gzip.compress(bytes(blob), compresslevel=9, mtime=0)
    return b"VGZ1" + struct.pack("<I", len(packed)) + packed, len(blob)


def main():
    arch = build_initfs.arch_of()
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else default_out(arch)
    data, raw = archive(arch)
    # A second companion may open this path as soon as it appears.
    with tempfile.NamedTemporaryFile(dir=out.parent, delete=False) as stage:
        try:
            stage.write(data)
            stage.flush()
            os.replace(stage.name, out)
        finally:
            Path(stage.name).unlink(missing_ok=True)
    print(f"python package: {len(data)} bytes ({raw} unpacked) -> {out}")


if __name__ == "__main__":
    main()
