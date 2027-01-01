"""Cross-build the open apps' C library and Python for the build's architecture
(VIOLET_ARCH, aarch64 unless set): AArch64 Linux, or ARMv7 Linux (musl, hard
float) with VIOLET_ARCH=aarch32.

    VIOLET_ARCH=aarch32 python3 tools/build_python.py musl      # build/open-toolchain/sysroot
    VIOLET_ARCH=aarch32 python3 tools/build_python.py python    # build/open-toolchain/python-root

For AArch64 everything goes under build/open-toolchain/aarch64
instead (its own sources, sysroot, python-build and python-root), built for the
ARMv8.0 baseline of the handset's Cortex-A53: no LSE atomics, as
targets/qemu64/musl.py does. The AArch32 paths and flags are unchanged.

The second step produces a tree for the /apps image: a static /bin/python3 and
the standard library under /lib/python3.12. Point VIOLET_INITFS_EXTRA at it
when building the image (make qemu-image does this when the tree exists).
Downloads are pinned by SHA-256, as for the rest of the build. The Python build
needs a host Python of the same version (3.12) to run its build steps.
"""
from pathlib import Path
import ast
import hashlib
import pprint
import os
import re
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from plain_path import plain
import violet_build_cas as cas
import violet_toolchain as tc

ROOT = Path(__file__).resolve().parents[1]
WORK = ROOT / "build/open-toolchain"
SYSROOT = WORK / "sysroot"
PYROOT = WORK / "python-root"
MUSL = ("musl-1.2.5", "https://musl.libc.org/releases/musl-1.2.5.tar.gz",
        "a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4")
PYTHON = ("Python-3.12.16", "https://www.python.org/ftp/python/3.12.16/Python-3.12.16.tgz",
          "710c3e75dac8b2f258d9cd0f76e5c4c2e9175fac9e249c98901552f7cf33b7dd")
ZLIB = ("zlib-1.3.1", "https://zlib.net/fossils/zlib-1.3.1.tar.gz",
        "9a93b2b7dfdac77ceba5a558a580e74667dd6fede4585b91eefb60f03b72df23")
FLAGS = "--target=armv7-linux-musleabihf -march=armv7-a -mfpu=vfpv3-d16 -mfloat-abi=hard"


class Target:
    """What one architecture means for the apps' C library and Python."""

    def __init__(self, arch, flags, triple, builtins, work, *, compact=False):
        self.arch, self.flags, self.triple, self.work = arch, flags, triple, work
        self.builtins_arch = builtins
        self.builtins = f"libclang_rt.builtins-{builtins}.a"   # the NDK's compiler runtime
        self.sysroot = work / "sysroot"
        # Share the pinned sources and sysroot but never reuse the Pure
        # interpreter for Play, QEMU or the downloadable Python package.
        self.compact = compact
        suffix = "-pure" if compact else ""
        self.pyroot = work / ("python-root" + suffix)
        self.python_build = work / ("python-build" + suffix)
        self.wrapper = work / "bin" / f"{triple}-cc{suffix}"

    def plain(self):
        """This target with its folders reached through a path without spaces
        (tools/plain_path.py), for the Makefiles and configure scripts that split them."""
        self.work.mkdir(parents=True, exist_ok=True)
        return Target(self.arch, self.flags, self.triple, self.builtins_arch, plain(self.work), compact=self.compact)


TARGETS = {
    "aarch32": Target("aarch32", FLAGS, "arm-linux-musleabihf", "arm-android", WORK),
    "aarch64": Target("aarch64", "--target=aarch64-linux-musl -march=armv8-a -mcpu=cortex-a53 -mno-outline-atomics",
                      "aarch64-linux-musl", "aarch64-android", WORK / "aarch64"),
}


def target(arch=None, *, compact=False):
    """The Target for `arch`, or for VIOLET_ARCH (aarch64 unless set)."""
    if arch is None:
        sys.path.insert(0, str(ROOT / "image/packages"))
        import violet_arch
        arch = violet_arch.selected()
    t = TARGETS[arch]
    if compact and arch == "aarch64":
        return Target(t.arch, t.flags, t.triple, t.builtins_arch, t.work, compact=True)
    return t


def builtins_for(t, b=None):
    clang_bin = (Path(b) / "clang") if b else None
    found = tc.find_builtins(t.arch, clang_bin=clang_bin, repo=ROOT)
    if found is not None:
        return found
    b = b or ndk_bin()
    return next(b.parent.glob(f"lib/clang/*/lib/linux/{t.builtins}"))


def ndk_bin():
    d = tc.llvm_bin_dir(repo=ROOT)
    if d is not None:
        return d
    ndk = tc.ndk_root()
    bins = sorted(ndk.glob("toolchains/llvm/prebuilt/*/bin"))
    if bins:
        return bins[0]
    raise SystemExit("Install the hermetic toolchain or Android NDK (clang/llvm-ar not found)")


def _llvm_tool(name):
    found = tc.find_llvm_bin(name, repo=ROOT)
    if found is not None:
        return found
    return ndk_bin() / name


def _verified_hermetic_musl_sysroot(t):
    """Verify a prebuilt hermetic musl sysroot against MUSL version, source sha256, cflags and libc.a sha256."""
    sysroot = tc.find_musl_sysroot(t.arch, repo=ROOT)
    if sysroot is None:
        return None
    manifest = tc.musl_sysroot_manifest(sysroot)
    ver = manifest.get("musl_version") or manifest.get("muslVersion") or ""
    if ver not in (MUSL[0], MUSL[0].split("-", 1)[-1]):
        return None
    src_sha = manifest.get("source_sha256") or manifest.get("sourceSha256")
    if src_sha and src_sha != MUSL[2]:
        return None
    cflags = manifest.get("cflags")
    if cflags and cflags.strip() != t.flags.strip():
        return None
    required = ("include", "lib/libc.a", "lib/crt1.o", "lib/rcrt1.o", "lib/Scrt1.o", "lib/crti.o", "lib/crtn.o")
    if not all((sysroot / rel).exists() for rel in required):
        return None
    expected_libc = manifest.get("libc_sha256") or manifest.get("libcSha256")
    if not expected_libc and isinstance(manifest.get("sha256"), dict):
        expected_libc = manifest["sha256"].get("lib/libc.a")
    if not expected_libc or cas.sha256_file(sysroot / "lib/libc.a") != expected_libc:
        return None
    return sysroot, expected_libc


def fetch(package, work=WORK):
    """The unpacked source of `package` under `work` (each architecture has its own: musl and zlib build in tree)."""
    name, url, digest = package
    archive = ROOT / "build/downloads" / Path(url).name
    archive.parent.mkdir(parents=True, exist_ok=True)
    if not archive.exists():
        subprocess.run(["curl", "-fLsS", "--retry", "2", url, "-o", archive], check=True)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
        archive.unlink()
        sys.exit(f"Unexpected download checksum for {name}")
    source = work / name
    if not source.is_dir():
        work.mkdir(parents=True, exist_ok=True)
        subprocess.run(["tar", "xf", archive, "-C", work], check=True)
    return source


def build_musl(t=None):
    t_orig = t or target()
    prebuilt = _verified_hermetic_musl_sysroot(t_orig)
    if prebuilt is not None:
        sysroot_src, libc_sha = prebuilt
        hermetic_key = hashlib.sha256("\0".join([
            "hermetic-musl-v1", t_orig.arch, t_orig.triple, t_orig.flags, MUSL[2], libc_sha,
        ]).encode()).hexdigest()[:16]
        stamp = t_orig.sysroot / ".violet-musl-key"
        libc_dst = t_orig.sysroot / "lib/libc.a"
        if stamp.is_file() and stamp.read_text() == hermetic_key and libc_dst.is_file() and cas.sha256_file(libc_dst) == libc_sha:
            print("musl sysroot (hermetic cached):", t_orig.sysroot)
            return
        t_orig.work.mkdir(parents=True, exist_ok=True)
        with cas.cas_lock(t_orig.work / ".musl-clone.lock"):
            if stamp.is_file() and stamp.read_text() == hermetic_key and libc_dst.is_file() and cas.sha256_file(libc_dst) == libc_sha:
                print("musl sysroot (hermetic cached):", t_orig.sysroot)
                return
            cas.apfs_clone_tree(sysroot_src.resolve(), t_orig.sysroot)
            if sys.platform == "darwin":
                subprocess.run(["/bin/chmod", "-R", "u+w", str(t_orig.sysroot)], check=False)
            stamp.write_text(hermetic_key)
        print("musl sysroot (hermetic):", t_orig.sysroot)
        return
    t = t_orig.plain()
    clang = plain(_llvm_tool("clang"))
    ar = plain(_llvm_tool("llvm-ar"))
    ranlib = plain(_llvm_tool("llvm-ranlib"))
    archive = ROOT / "build/downloads" / Path(MUSL[1]).name
    if not archive.exists():
        fetch(MUSL, t.work)
    key = hashlib.sha256("\0".join([
        "musl-v1", t.arch, t.triple, t.flags, cas.sha256_file(archive),
        cas.tool_version(clang, "--version"), cas.sha256_file(__file__),
    ]).encode()).hexdigest()[:16]
    cas_sysroot = cas.cas_dir(ROOT, "musl", key, "sysroot")
    cas_sha = cas.cas_dir(ROOT, "musl", key) / "manifest.json"
    if cas_sha.is_file() and (cas_sysroot / "lib/libc.a").is_file():
        import json
        meta = json.loads(cas_sha.read_text())
        if cas.sha256_file(cas_sysroot / "lib/libc.a") == meta.get("libc"):
            if not (t_orig.sysroot / ".violet-musl-key").is_file() or (t_orig.sysroot / ".violet-musl-key").read_text() != key:
                cas.apfs_clone_tree(cas_sysroot, t_orig.sysroot)
                (t_orig.sysroot / ".violet-musl-key").write_text(key)
            print("musl sysroot (cached):", t_orig.sysroot)
            return
    with cas.cas_lock(cas_sysroot.parent / ".lock"):
        if cas_sha.is_file() and (cas_sysroot / "lib/libc.a").is_file():
            cas.apfs_clone_tree(cas_sysroot, t_orig.sysroot)
            (t_orig.sysroot / ".violet-musl-key").write_text(key)
            print("musl sysroot (cached):", t_orig.sysroot)
            return
        source = fetch(MUSL, t.work)
        env = dict(os.environ, CC=f"{clang} {t.flags}", AR=str(ar), RANLIB=str(ranlib))
        subprocess.run(["./configure", "--prefix=/", f"--target={t.triple}", "--disable-shared"],
                       cwd=source, env=env, check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["make", f"-j{os.cpu_count()}", f"AR={env['AR']}", f"RANLIB={env['RANLIB']}"],
                       cwd=source, check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["make", f"DESTDIR={t.sysroot}", "install"], cwd=source, check=True, stdout=subprocess.DEVNULL)
        if cas.cas_writable(cas_sysroot.parent):
            try:
                cas.apfs_clone_tree(t_orig.sysroot, cas_sysroot)
                import json
                cas_sha.write_text(json.dumps({"libc": cas.sha256_file(cas_sysroot / "lib/libc.a")}))
            except OSError:
                pass
        (t_orig.sysroot / ".violet-musl-key").write_text(key)
        print("musl sysroot:", t_orig.sysroot)


def compiler_wrapper(t=None):
    """A cc that compiles for the target and links fully static against musl:
    a static position-independent executable (musl's self-relocating rcrt1.o,
    no text relocations), which the Open Runtime loads at a random address,
    with its RELRO sealed read-only before main (tools/relro_seal.rs).
    VIOLET_OPEN_PIE=0 links at a fixed address instead, as tools/build_initfs.py
    does (a development build only)."""
    t = (t or target()).plain()
    clang = _llvm_tool("clang")
    builtins = plain(builtins_for(t, clang.parent))
    clang = plain(clang)
    wrapper = t.wrapper
    wrapper.parent.mkdir(parents=True, exist_ok=True)
    lib = t.sysroot / "lib"
    pie = not fixed_allowed()
    if pie:
        sys.path.insert(0, str(ROOT / "tools"))
        import build_initfs
        compile_flags, link_flags, start = "-fPIE", f"-static-pie -Wl,-z,text -Wl,-z,relro {plain(build_initfs.relro_seal(arch=t.arch))}", "rcrt1.o"
    else:
        compile_flags, link_flags, start = "", "-static", "crt1.o"
    # CPython uses __FILE__ in diagnostics even in a stripped release.
    import violet_build_cas as cas
    compile_flags = " ".join([compile_flags, *cas.c_remap_flags(plain(ROOT), t.work)])
    # All extension modules are linked statically. Override CPython's
    # -export-dynamic after its arguments so lld may drop unused functions.
    # Nothing in it unwinds: it is C, and Violet's module aborts on a panic.
    small_link = ""
    if t.arch == "aarch64":
        small_link = f" -Wl,--gc-sections,--no-export-dynamic -Wl,-T{plain(ROOT / 'tools/no-unwind.ld')}"
        if pie:
            # Its thousands of tables hold pointers: a bit for each instead of 24
            # bytes. The start code must know DT_RELR (musl 1.2.4 and later; not
            # the 1.2.3 of the Rust that builds the other apps).
            small_link += " -Wl,--pack-dyn-relocs=relr"
    what = "ARMv7" if t.arch == "aarch32" else "AArch64"
    text = f"""#!/bin/sh
# Compile for {what} Linux (musl); link statically with musl's start files.
cc="{clang} {t.flags} {compile_flags} --sysroot={t.sysroot} -isystem {t.sysroot / 'include'}"
for a in "$@"; do
  case "$a" in -c|-E|-S|-M|-MM) exec $cc "$@";; esac
done
exec $cc {link_flags} -fuse-ld=lld -nostdlib {lib / start} {lib / 'crti.o'} "$@"{small_link} -L{lib} -lc {builtins} {lib / 'crtn.o'}
"""
    wrapper.write_text(text)
    wrapper.chmod(0o755)
    return wrapper


def fixed_allowed():
    sys.path.insert(0, str(ROOT / "tools"))
    import elf_check
    return elf_check.fixed_allowed()


def stale(binary, pie):
    """Whether the linked interpreter at `binary` was linked by other rules than
    this build's (PIE or not, RELRO sealed or not): it is relinked then. Asked
    of the binary itself, so an interrupted run cannot leave it behind."""
    sys.path.insert(0, str(ROOT / "tools"))
    import elf_check
    if not binary.is_file():
        return False
    info = elf_check.inspect(binary.read_bytes())
    return info is None or info["pie"] != pie or (pie and not info["sealed"])


def has_https(binary):
    # The entry in CPython's built-in module table survives llvm-strip.
    return binary.is_file() and b"_violet_https\x00" in binary.read_bytes()


def host_python():
    found = tc.find_python312(repo=ROOT)
    if found is not None:
        return str(found)
    sys.exit("Install Python 3.12 on the Mac (brew install python@3.12 or uv python install 3.12) to cross-build Python 3.12")


def build_zlib(t=None):
    t = (t or target()).plain()
    source = fetch(ZLIB, t.work)
    clang = plain(_llvm_tool("clang"))
    ar = plain(_llvm_tool("llvm-ar"))
    ranlib = plain(_llvm_tool("llvm-ranlib"))
    env = dict(os.environ, CC=f"{clang} {t.flags} --sysroot={t.sysroot} -isystem {t.sysroot / 'include'}",
               AR=str(ar), RANLIB=str(ranlib), CHOST=t.triple)
    subprocess.run(["./configure", "--prefix=/", "--static"], cwd=source, env=env, check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["make", f"-j{os.cpu_count()}", "libz.a"], cwd=source, env=env, check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["make", f"DESTDIR={t.sysroot}", "install"], cwd=source, env=env, check=True, stdout=subprocess.DEVNULL)


NATIVE_INPUTS = (
    ROOT / "apps/lib/python/_violet_https.c",
    ROOT / "apps/lib/python/_violet_gpu.c",
    ROOT / "apps/lib/python/_violet_font.c",
    ROOT / "apps/lib/violet/include/violet_gpu.h",
)


# The standard modules CPython starts with. It has each as an object ready to run (Python/deepfreeze.c).
FROZEN = ("_collections_abc", "_sitebuiltins", "abc", "codecs", "genericpath", "importlib._bootstrap",
          "importlib._bootstrap_external", "importlib.machinery", "importlib.util", "io", "ntpath", "os",
          "posixpath", "runpy", "site", "stat", "zipimport")


def ready_modules_only(text):
    """Python/frozen.c without the second copy of each such module, in bytecode: 416 KB that only a second
    interpreter in the same process reads (Python/import.c unmarshal_frozen_code), which this Python cannot
    start (_xxsubinterpreters is left out). import.c takes such an entry as it is: "It is only deepfrozen"."""
    headers = set(re.findall(r'#include "frozen_modules/(.+)\.h"', text))
    missing = set(FROZEN) - headers
    text, n = re.subn(r"(_Py_M__\w+), \(int\)sizeof\(\1\), (true|false), (GET_CODE\()", r"NULL, 0, \2, \3", text)
    if missing or not n or re.search(r"_Py_M__\w+,", text):
        sys.exit(f"Python/frozen.c is not as expected: {', '.join(sorted(missing)) or n}")
    return text


def install_violet_modules(t, source, build):
    import build_initfs
    cargo, env = build_initfs.cargo_build_env(t.arch)
    triple = build_initfs.ARCHES[t.arch]["target"]
    # It parses a font and draws letters while a Python app starts: for speed, as the apps' own drawing.
    quick = [arg for name in ("fontdue", "ttf-parser") for arg in ("--config", f"profile.release.package.{name}.opt-level=3")]
    subprocess.run([cargo, "rustc", *quick, "--locked", "--release", "--target", triple,
                    "-p", "violet", "--lib", "--crate-type", "staticlib", "--features", "python-https"],
                   cwd=ROOT / "apps", env=env, check=True)
    library = Path(env["CARGO_TARGET_DIR"]) / triple / "release/libviolet.a"
    # CPython's makesetup expects its C source in the extracted Modules directory.
    for binding in NATIVE_INPUTS:
        dest = source / "Modules" / binding.name
        if not dest.exists() or dest.read_bytes() != binding.read_bytes():
            shutil.copyfile(binding, dest)
    setup = build / "Modules/Setup.local"
    setup.parent.mkdir(exist_ok=True)
    rust_sysroot = subprocess.check_output([env["RUSTC"], "--print", "sysroot"], text=True).strip()
    unwind = Path(rust_sysroot) / "lib/rustlib" / triple / "lib/self-contained/libunwind.a"
    definition = f"*static*\n_violet_https _violet_https.c {plain(library)} {plain(unwind)}\n_violet_gpu _violet_gpu.c\n_violet_font _violet_font.c\n"
    if not setup.exists() or setup.read_text() != definition:
        setup.write_text(definition)
    return library, unwind


def runtime_stamp(t):
    """Bind the recipe to the two installed artifacts that can retain build paths."""
    configs = list((t.pyroot / "lib/python3.12").glob("_sysconfigdata_*.py"))
    if not configs:
        return None
    digest = hashlib.sha256(Path(__file__).read_bytes())
    if t.arch == "aarch64":
        digest.update((ROOT / "tools/no-unwind.ld").read_bytes())
    for file in (*NATIVE_INPUTS, t.pyroot / "bin/python3", *sorted(configs)):
        if not file.is_file():
            return None
        digest.update(hashlib.sha256(file.read_bytes()).digest())
    return digest.hexdigest()


def runtime_current(t):
    stamp = t.python_build / ".installed-runtime"
    return stamp.is_file() and stamp.read_text() == runtime_stamp(t)


def portable_sysconfig(lib, prefixes):
    """Keep target ABI and library settings, without the host's build directories."""
    configs = list(lib.glob("_sysconfigdata_*.py"))
    if not configs:
        raise SystemExit("Missing target Python sysconfig data")
    prefixes = sorted(prefixes, key=lambda item: len(item[0]), reverse=True)
    for config in configs:
        module = ast.parse(config.read_text())
        if (len(module.body) != 1 or not isinstance(module.body[0], ast.Assign)
                or not isinstance(module.body[0].targets[0], ast.Name)
                or module.body[0].targets[0].id != "build_time_vars"):
            raise SystemExit("Unexpected target Python sysconfig format")
        settings = ast.literal_eval(module.body[0].value)
        for key, value in settings.items():
            if isinstance(value, str):
                for src, dst in prefixes:
                    value = value.replace(src, dst)
                settings[key] = value
        config.write_text("build_time_vars = " + pprint.pformat(settings) + "\n")


def ensure_python():
    t = target()
    if not runtime_current(t):
        build_python(t)


def build_python(t=None):
    t = (t or target()).plain()
    SYSROOT, PYROOT = t.sysroot, t.pyroot
    if not (SYSROOT / "lib/libc.a").exists():
        build_musl(t)
    if not (SYSROOT / "lib/libz.a").exists():
        build_zlib(t)
    source = fetch(PYTHON, t.work)
    frozen = source / "Python/frozen.c"
    if "{\"os\", NULL" not in frozen.read_text():
        frozen.write_text(ready_modules_only(frozen.read_text()))
    cc = compiler_wrapper(t)
    ar = plain(_llvm_tool("llvm-ar"))
    ranlib = plain(_llvm_tool("llvm-ranlib"))
    readelf = plain(_llvm_tool("llvm-readelf"))
    strip = plain(_llvm_tool("llvm-strip"))
    build = t.python_build
    if build.exists() and not runtime_current(t):
        shutil.rmtree(build)
    stamp = build / ".installed-runtime"
    stamp.unlink(missing_ok=True)
    build.mkdir(exist_ok=True)
    https_lib, unwind = install_violet_modules(t, source, build)
    site = build / "config.site"
    # Answers configure cannot find out by running target programs.
    # Modules a phone app does not need, left out so Python fits the handset's app
    # space (tools/build_python_package.py): the CJK codecs alone are over a megabyte.
    # _posixsubprocess stays: subprocess (and so asyncio) imports it, and the
    # Open Runtime runs fork, vfork and execve.
    unused = ["_codecs_cn", "_codecs_hk", "_codecs_iso2022", "_codecs_jp", "_codecs_kr", "_codecs_tw",
              "_multibytecodec", "_xxsubinterpreters", "_xxinterpchannels", "_lsprof", "spwd", "syslog",
              "termios", "_posixshmem", "_multiprocessing", "_crypt", "audioop",
              # CPython's own test modules, which it links as shared objects even here.
              "xxlimited", "xxlimited_35"]
    answers = ("ac_cv_file__dev_ptmx=no\nac_cv_file__dev_ptc=no\nac_cv_buggy_getaddrinfo=no\n" +
               "".join(f"py_cv_module_{m}=n/a\n" for m in unused))
    # Configure again when the answers change (a module added or left out),
    # or when the build was configured through another path to it.
    makefile = build / "Makefile"
    if not site.exists() or site.read_text() != answers or (
            makefile.exists() and f"abs_builddir=\t{build}\n" not in makefile.read_text()):
        makefile.unlink(missing_ok=True)
    site.write_text(answers)
    # pkg-config sees only the target's libraries, never the Mac's.
    env = dict(os.environ, CC=str(cc), AR=str(ar), RANLIB=str(ranlib),
               READELF=str(readelf), CONFIG_SITE=str(site),
               PKG_CONFIG_LIBDIR=str(SYSROOT / "lib/pkgconfig"), PKG_CONFIG_PATH="",
               PKG_CONFIG_SYSROOT_DIR=str(SYSROOT),
               # configure's abs_builddir is `pwd`: the shell keeps a PWD that names
               # the current folder, so it stays the path without spaces.
               PWD=str(build))
    if t.arch == "aarch64":
        env["CFLAGS"] = ("-Oz " if t.compact else "") + "-ffunction-sections -fdata-sections -fno-asynchronous-unwind-tables -fno-unwind-tables"
    if not (build / "Makefile").exists():
        subprocess.run([source / "configure", f"--host={t.triple}", "--build=aarch64-apple-darwin",
                        "--prefix=/", f"--with-build-python={plain(host_python())}", "--disable-shared",
                        "--without-ensurepip", "--disable-test-modules", "--with-pymalloc",
                        "MODULE_BUILDTYPE=static"], cwd=build, env=env, check=True)
    # The objects are position-independent either way (clang's default for
    # this target); only the link differs, so a binary linked otherwise goes.
    for name in ("python", "python.exe"):   # python.exe on a case-insensitive disk
        if stale(build / name, not fixed_allowed()) or (
                (build / name).is_file() and (build / name).stat().st_mtime < https_lib.stat().st_mtime):
            (build / name).unlink()
    # On case-insensitive disks "python" is a directory. Build the actual
    # executable in parallel before the serial install step.
    # getpath.c embeds VPATH verbatim to find an uninstalled source tree.
    make = ["make", f"VPATH={os.path.relpath(source, build)}"]
    subprocess.run([*make, f"-j{os.cpu_count()}", "all"], cwd=build, env=env, check=True)
    if PYROOT.exists():
        shutil.rmtree(PYROOT)
    subprocess.run([*make, f"DESTDIR={PYROOT}", "libinstall", "bininstall"], cwd=build, env=env, check=True,
                   stdout=subprocess.DEVNULL)
    lib = PYROOT / "lib/python3.12"
    prefixes = [(str(t.work), "/violet-out"), (str(plain(host_python())), "python3.12"),
                (str(ROOT), "/violet"), (str(plain(https_lib)), "libviolet.a"),
                (str(plain(unwind)), "libunwind.a")]
    prefixes.extend((str(tool), tool.name) for tool in (ar, ranlib, readelf, strip, cc))
    portable_sysconfig(lib, prefixes)
    for name in ("violet.py", "violet_gpu.py", "violet_list.py"):
        shutil.copyfile(ROOT / "apps/lib/python" / name, lib / name)
    (lib / "violet-https-v1").write_text("1\n")
    # Tests, IDLE and the Tk and Windows support are not needed on the phone.
    for name in ("test", "idlelib", "tkinter", "turtledemo", "ensurepip", "lib2to3", "pydoc_data"):
        shutil.rmtree(lib / name, ignore_errors=True)
    for cache in list(lib.rglob("__pycache__")):
        shutil.rmtree(cache, ignore_errors=True)
    for extra in ("lib/pkgconfig", "share", "include"):
        shutil.rmtree(PYROOT / extra, ignore_errors=True)
    for archive in (PYROOT / "lib").glob("*.a"):
        archive.unlink()
    for config in lib.glob("config-3.12-*"):
        shutil.rmtree(config, ignore_errors=True)
    shutil.rmtree(lib / "lib-dynload", ignore_errors=True)
    python = PYROOT / "bin/python3"
    for link in list((PYROOT / "bin").iterdir()):
        if link.name != "python3.12":
            link.unlink()
    (PYROOT / "bin/python3.12").rename(python)
    subprocess.run([strip, python], check=True)
    # What the image build will check again: a PIE the loader takes, whose
    # start code can relocate it (fail here, minutes earlier).
    sys.path.insert(0, str(ROOT / "tools"))
    import elf_check
    elf_check.check({"bin/python3": python.read_bytes()}, allow_fixed=elf_check.fixed_allowed())
    if not has_https(python):
        sys.exit("The linked Python is missing its built-in _violet_https module")
    for name in ("_violet_gpu", "_violet_font"):
        if name.encode() + b"\0" not in python.read_bytes():
            sys.exit(f"The linked Python is missing its built-in {name} module")
    # Use actual build roots. CPython docstrings include example home directories.
    roots = {ROOT, t.work, t.work.resolve(), Path.home()}
    for file in (python, *lib.glob("_sysconfigdata_*.py")):
        contents = file.read_bytes()
        if any(os.fsencode(root) + b"/" in contents for root in roots if root != Path("/")):
            raise SystemExit(f"Host path in guest Python: {file.name}")
    stamp.write_text(runtime_stamp(t))
    size = sum(p.stat().st_size for p in PYROOT.rglob("*") if p.is_file())
    print(f"Python tree: {PYROOT} ({size >> 20} MiB)")


if __name__ == "__main__":
    step = sys.argv[1] if len(sys.argv) > 1 else "python"
    {"musl": build_musl, "zlib": build_zlib, "python": build_python, "ensure": ensure_python}[step]()
