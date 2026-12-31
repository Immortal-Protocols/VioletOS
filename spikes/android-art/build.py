#!/usr/bin/env python3
"""Packs Android's runtime (ART) and a .dex into one VioletOS app bundle, and
builds the stock QEMU image that runs it (README.md).

ART is Alpine Linux's art_standalone package (AArch64, musl, Apache-2.0),
its libraries unchanged, checked against the SHA-256 in packages.txt. The
image is the ordinary one with musl's loader in it (VIOLET_OPEN_LDSO=1, as the
Mac app's emulator and the Moto G Play have); it goes to build/sel4/android-art.

    python3 spikes/android-art/build.py [--apk] [--bundle-only] [--dex2oat FILE]

--apk: not the demo but an app from F-Droid, its APK as it was published
(packages.txt), or the one --apk=FILE names. FILE of --dex2oat is from
dex2oat.sh: the .dex files as ARM64 code, too (README.md)."""
from pathlib import Path
import hashlib
import os
import shutil
import subprocess
import sys
import tarfile
import urllib.request

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
WORK = ROOT / "build/android-art"
APK = next((a for a in sys.argv if a == "--apk" or a.startswith("--apk=")), None)
NAME = "androidapk" if APK else "dexhello"
HOME = f"/apps/{NAME}"
BUNDLE = WORK / f"{NAME}.vbdl"
OUT = ROOT / "build/sel4/android-art"
MIRROR = "https://dl-cdn.alpinelinux.org/alpine/edge"
sys.path.insert(0, str(ROOT / "tools"))

ART = ["libart", "libartbase", "libartpalette", "libbacktrace", "libbase", "libcutils", "libdexfile", "liblog",
       "libnativebridge", "libprofile", "libsigchain", "libunwind", "libziparchive"]
NATIVES = ["libjavacore", "libnativehelper", "libopenjdk", "libopenjdkjvm"]
PLAIN = ["libatomic.so.1", "libbsd.so.0", "libmd.so.0", "libexpat.so.1", "libgcc_s.so.1", "libicudata.so.78",
         "libicui18n.so.78", "libicuuc.so.78", "liblz4.so.1", "libstdc++.so.6", "libz.so.1"]
# The file each needs, by its path in the packages, and where it goes in the bundle.
WANTED = {f"usr/lib/art/{n}.so": f"lib/{n}.so" for n in ART}
WANTED |= {f"usr/lib/java/dex/art/natives/{n}.so": f"lib/{n}.so" for n in NATIVES}
WANTED |= {f"usr/lib/{n}": f"lib/{n}" for n in PLAIN}
WANTED |= {f"usr/lib/java/dex/art/{n}-hostdex.jar": f"art/{n}-hostdex.jar" for n in ("core-oj", "core-libart")}
WANTED["usr/share/icu/78.3/icudt78l.dat"] = "art/icu/icudt78l.dat"


def fetch(url, sha256):
    path = WORK / "downloads" / url.rsplit("/", 1)[1]
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(url, timeout=60) as r:
            path.write_bytes(r.read())
    found = hashlib.sha256(path.read_bytes()).hexdigest()
    if found != sha256:
        path.unlink()
        raise SystemExit(f"{url}: SHA-256 is {found}, not {sha256}")
    return path


def packages():
    """{path: bytes} of WANTED; a symbolic link gives the file it names."""
    files, links = {}, {}
    pins = [l.split() for l in (HERE / "packages.txt").read_text().splitlines() if l and l[0] != "#"]
    for sha256, where in pins:
        if where.startswith("https:"):
            continue
        with tarfile.open(fetch(f"{MIRROR}/{where}", sha256), "r:gz") as tar:
            for m in tar:
                if m.isfile():
                    files[m.name] = tar.extractfile(m).read()
                elif m.issym():
                    links[m.name] = os.path.normpath(f"{os.path.dirname(m.name)}/{m.linkname}")
    return lambda path: files[links.get(path, path)]


def pinned(part):
    line = next(l for l in (HERE / "packages.txt").read_text().splitlines() if part in l)
    sha256, url = line.split()
    return fetch(url, sha256)


def glass(out, link):
    """screen/: VioletOS's drawing library, as the native half of violet.Glass."""
    import build_initfs
    cargo, env = build_initfs.cargo_build_env("aarch64")
    target = build_initfs.ARCHES["aarch64"]["target"]
    # A library beside musl's shared libc: none of a static program's start files.
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(["-C", "target-cpu=cortex-a53", "-C", "target-feature=-outline-atomics,-crt-static",
                                                  "-C", "relocation-model=pic", f"--remap-path-prefix={ROOT}=/violet"])
    env["CARGO_TARGET_DIR"] = str(WORK / "cargo")
    subprocess.run([cargo, "build", "--release", "--locked", "--target", target], cwd=HERE / "screen", env=env, check=True)
    exports = WORK / "glass.map"
    exports.write_text("{ global: Java_violet_*; local: *; };\n")
    subprocess.run([*link, "-shared", "-Wl,-soname,libviolet_glass.so", f"-Wl,--version-script={exports},--gc-sections",
                    "-Wl,-u,Java_violet_Glass_open", "-Wl,--whole-archive", WORK / f"cargo/{target}/release/libviolet_glass.a", "-Wl,--no-whole-archive",
                    out.parent / "libgcc_s.so.1", "-lc", "-o", out], check=True)


def allowed(path):
    """The phone maps a bundle's code by the same rules as the image's: no segment
    writable and executable, no code in a 64 KiB window with anything else."""
    import elf_check
    info = elf_check.inspect(path.read_bytes(), "aarch64")
    bad = elf_check.problems(dict(info, interp=elf_check.ARCHES["aarch64"]["loader"]))
    if bad:
        raise SystemExit(f"{path.name}: {'; '.join(bad)}")


def compiled(tree, dex2oat):
    """The libraries' and the app's .dex as ARM64 code, by the dex2oat of
    dex2oat.sh. The phone maps it from the bundle like any other code; without
    it ART interprets, which works and is slow."""
    root = Path(dex2oat).resolve().parents[1]
    home = HOME
    env = dict(os.environ, LD_LIBRARY_PATH=f"{root}/lib64", ANDROID_ROOT=str(tree / "art"), ANDROID_DATA=str(WORK),
               BOOTCLASSPATH=":".join(f"{home}/art/core-{n}-hostdex.jar" for n in ("oj", "libart")))
    common = [dex2oat, "--instruction-set=arm64", "--instruction-set-variant=cortex-a53", "--host", "--compiler-filter=speed", "--strip",
              "--avoid-storing-invocation", f"--android-root={home}/art", "--runtime-arg", "-Xms64m", "--runtime-arg", "-Xmx512m"]
    jars = [f"art/core-{n}-hostdex.jar" for n in ("oj", "libart")]
    (tree / "boot/arm64").mkdir(parents=True)
    (tree / "oat/arm64").mkdir(parents=True)
    subprocess.run([*common, *(f"--dex-file={tree / j}" for j in jars), *(f"--dex-location={home}/{j}" for j in jars),
                    f"--oat-file={tree}/boot/arm64/boot.oat", f"--oat-location={home}/boot/arm64/boot.oat", f"--image={tree}/boot/arm64/boot.art", "--base=0x70000000"], env=env, check=True)
    subprocess.run([*common, f"--dex-file={tree}/classes.dex", f"--dex-location={home}/classes.dex", f"--boot-image={tree}/boot/boot.art",
                    f"--oat-file={tree}/oat/arm64/classes.odex", f"--oat-location={home}/oat/arm64/classes.odex", "--class-loader-context=PCL[]"], env=env, check=True)
    if APK: # it finds the framework before it on the class path
        subprocess.run([*common, f"--dex-file={tree}/app.apk", f"--dex-location={home}/app.apk", f"--boot-image={tree}/boot/boot.art",
                        f"--oat-file={tree}/oat/arm64/app.odex", f"--oat-location={home}/oat/arm64/app.odex", f"--class-loader-context=PCL[{tree}/classes.dex]",
                        f"--stored-class-loader-context=PCL[{home}/classes.dex]"], env=env, check=True)


def main():
    import build_initfs
    import violet_toolchain as tc
    import vbundle
    tree = WORK / "bundle"
    for d in (tree, WORK / "classes"):
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir(parents=True)
    (tree / "bin").mkdir()
    read = packages()
    for source, target in WANTED.items():
        (tree / target).parent.mkdir(parents=True, exist_ok=True)
        (tree / target).write_bytes(read(source))

    # The launcher and the shim, against VioletOS's own musl.
    clang, flags, _, _ = build_initfs.c_toolchain("aarch64")
    sysroot = Path(next(f[10:] for f in flags if str(f).startswith("--sysroot=")))
    lib = build_initfs.musl_loader("aarch64")
    builtins = tc.find_builtins("aarch64", clang_bin=clang, repo=ROOT)
    jni = next(Path(clang).parents[1].glob("sysroot/usr/include/jni.h"))
    shutil.copy(jni, WORK / "jni.h")
    link = [clang, *flags, "-O2", "-Wall", f"-I{WORK}", "-fuse-ld=lld", "-nostdlib", f"-L{lib.parent}", "-Wl,-z,relro,-z,now"]
    subprocess.run([*link, "-fPIC", "-shared", "-Wl,-soname,libdl_bio.so.0", HERE / "launcher/libdl_bio.c", "-lc",
                    "-o", tree / "lib/libdl_bio.so.0"], check=True)
    subprocess.run([*link, "-fPIE", "-pie", f'-DHOME="{HOME}"', sysroot / "lib/Scrt1.o", sysroot / "lib/crti.o", HERE / "launcher/main.c", "-lc",
                    builtins, sysroot / "lib/crtn.o", "-Wl,-dynamic-linker,/lib/ld-musl-aarch64.so.1,--export-dynamic-symbol=mmap,--export-dynamic-symbol=getpwuid_r,--export-dynamic-symbol=process_vm_readv,-rpath,$ORIGIN/../lib",
                    "-o", tree / "bin/dexhello"], check=True)
    glass(tree / "lib/libviolet_glass.so", link)
    for path in sorted([*(tree / "lib").iterdir(), tree / "bin/dexhello"]):
        allowed(path)

    # Java to .dex, as the Android SDK does it.
    quiet = {k: v for k, v in os.environ.items() if k not in ("JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS")}
    subprocess.run(["javac", "--release", "8", "-Xlint:-options", "-d", WORK / "classes", *sorted(f for d in ("java", "framework", "demo") for f in (HERE / d).rglob("*.java"))],
                   env=quiet, check=True)
    subprocess.run(["java", "-cp", pinned("/r8/"), "com.android.tools.r8.D8", "--release", "--min-api", "28", "--output", tree,
                    *sorted((WORK / "classes").rglob("*.class"))], env=quiet, check=True)
    if APK:
        shutil.copy(APK[6:] or pinned("f-droid.org"), tree / "app.apk")
    if "--dex2oat" in sys.argv:
        compiled(tree, sys.argv[sys.argv.index("--dex2oat") + 1])
        for path in tree.glob("*/arm64/*.oat"):
            allowed(path)
        for path in tree.glob("oat/arm64/*.odex"):
            allowed(path)
    BUNDLE.write_bytes(vbundle.pack_bundle(tree, "bin/dexhello", (HERE / "launcher/manifest.txt").read_text()))
    print(f"{BUNDLE.relative_to(ROOT)}: {BUNDLE.stat().st_size / 1048576:.1f} MiB, of them {(tree / 'classes.dex').stat().st_size} bytes of .dex")
    if "--bundle-only" in sys.argv:
        return
    env = dict(os.environ, VIOLET_ARCH="aarch64", VIOLET_OPEN_LDSO="1")
    subprocess.run([sys.executable, ROOT / "tools/build_sel4.py", "qemu", "--out", OUT], env=env, check=True)


if __name__ == "__main__":
    main()
