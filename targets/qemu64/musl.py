"""Build musl for AArch64 (static only), for the qemu64 target's C test program.

The same pinned musl release the AArch32 apps use (tools/build_python.py), built
with the same NDK clang for the ARMv8.0 baseline of the handset's Cortex-A53
(no LSE atomics). Everything goes under the qemu64 build directory.
"""
import hashlib
import os
from pathlib import Path
import subprocess
import sys

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools"))
FLAGS = "--target=aarch64-linux-musl -march=armv8-a -mno-outline-atomics"


def build(out):
    """Returns (cc command list for compiling, function linking objects into a static program)."""
    from build_python import MUSL, _verified_hermetic_musl_sysroot, ndk_bin, TARGETS
    from plain_path import plain
    import violet_build_cas as cas
    import violet_toolchain as tc

    work = out / "musl"
    sysroot = work / "sysroot"
    prebuilt = _verified_hermetic_musl_sysroot(TARGETS["aarch64"])
    if prebuilt is not None:
        sysroot_src, libc_sha = prebuilt
        if not (sysroot / "lib/libc.a").is_file() or cas.sha256_file(sysroot / "lib/libc.a") != libc_sha:
            cas.apfs_clone_tree(sysroot_src.resolve(), sysroot)
            if sys.platform == "darwin":
                subprocess.run(["/bin/chmod", "-R", "u+w", str(sysroot)], check=False)
    clang = tc.find_llvm_bin("clang", repo=REPO)
    ld = tc.find_llvm_bin("ld.lld", repo=REPO)
    ar = tc.find_llvm_bin("llvm-ar", repo=REPO)
    ranlib = tc.find_llvm_bin("llvm-ranlib", repo=REPO)
    if not all((clang, ld, ar, ranlib)):
        b = ndk_bin()
        clang = clang or (b / "clang")
        ld = ld or (b / "ld.lld")
        ar = ar or (b / "llvm-ar")
        ranlib = ranlib or (b / "llvm-ranlib")
    if not (sysroot / "lib/libc.a").exists():
        name, url, digest = MUSL
        archive = REPO / "build/downloads" / Path(url).name
        if not archive.exists():
            archive.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["curl", "-fLsS", "--retry", "2", url, "-o", archive], check=True)
        if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
            sys.exit(f"Unexpected checksum for {archive}")
        work.mkdir(parents=True, exist_ok=True)
        subprocess.run(["tar", "xf", archive, "-C", work], check=True)
        # musl's Makefile splits paths with spaces (DESTDIR, CC): give it ones without (tools/plain_path.py).
        source, sysroot_plain = plain(work) / name, plain(work) / "sysroot"
        env = dict(os.environ, CC=f"{plain(clang)} {FLAGS}", AR=str(plain(ar)), RANLIB=str(plain(ranlib)))
        subprocess.run(["./configure", "--prefix=/", "--target=aarch64-linux-musl", "--disable-shared"],
                       cwd=source, env=env, check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["make", f"-j{os.cpu_count()}", f"AR={env['AR']}", f"RANLIB={env['RANLIB']}"],
                       cwd=source, check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["make", f"DESTDIR={sysroot_plain}", "install"], cwd=source, check=True, stdout=subprocess.DEVNULL)
    builtins = tc.find_builtins("aarch64", clang_bin=clang, repo=REPO)
    if builtins is None:
        builtins = next(clang.parent.parent.glob("lib/clang/*/lib/linux/libclang_rt.builtins-aarch64-android.a"))
    cc = [str(clang), *FLAGS.split(), f"--sysroot={sysroot}", "-isystem", str(sysroot / "include"), "-O2", "-fno-pic"]
    lib = sysroot / "lib"

    def link(objects, output):
        # Fixed address, fully static, 4 KiB pages; no page is both writable and executable.
        subprocess.run([str(ld), "-static", "-z", "max-page-size=4096", "-z", "separate-code",
                        "--image-base=0x400000", str(lib / "crt1.o"), str(lib / "crti.o"), *map(str, objects),
                        f"-L{lib}", "-lc", str(builtins), str(lib / "crtn.o"), "-o", str(output)], check=True)

    return cc, link
