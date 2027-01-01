"""Build Radio's TLS: pinned Mbed TLS 4.1 LTS (with TF-PSA-Crypto) under
services/radio/mbedtls's configuration, its platform layer, and the HTTPS
client (tls.c), with the guest compiler. No host TLS linkage.

`build` returns [tls.o, platform.o, libmbedtls.a]; `include_flags` the flags
other Radio code that calls Mbed TLS compiles with (targets/moto-g-pure/
eap_tls_mbedtls.c). Sources are fetched by kernel/sel4/build.py (MBEDTLS)."""

from concurrent.futures import ThreadPoolExecutor
import hashlib
import os
from pathlib import Path
import subprocess
import sys

_TOOLS = str(Path(__file__).resolve().parents[2] / "tools")
if _TOOLS not in sys.path:
    sys.path.insert(0, _TOOLS)
import violet_build_cas as cas

NAME = "mbedtls-4.1.2"
# What Radio never uses: sockets, timers, logging, writing certificates,
# CRLs and CSRs, PKCS#7, a server, TLS 1.3, and the file that only checks
# the library's default configuration.
SKIP = ("net_sockets", "timing", "debug", "x509write", "x509_csr", "x509_crl", "pkcs7",
        "ssl_srv", "ssl_tls13", "ssl_cookie", "ssl_ticket", "ssl_cache", "mbedtls_config")
DIRS = ("library", "tf-psa-crypto/core", "tf-psa-crypto/drivers/builtin/src", "tf-psa-crypto/platform",
        "tf-psa-crypto/utilities", "tf-psa-crypto/extras")


def source_dir(repo):
    return Path(repo).resolve() / "build/sel4" / NAME


def include_flags(repo, reseed=True, freestanding=True):
    """Where Mbed TLS's headers and Radio's configuration are, and which
    configuration to read. `reseed` False: the board has one seed and no
    entropy source after it (the Moto G Play), so the generator never asks.
    `freestanding` False: a host build, on the host's C library."""
    src, local = source_dir(repo), Path(repo).resolve() / "services/radio/mbedtls"
    flags = ["-DMBEDTLS_CONFIG_FILE=\"violet_mbedtls_config.h\"", "-DTF_PSA_CRYPTO_CONFIG_FILE=\"violet_crypto_config.h\"",
             *(["-I", local / "freestanding"] if freestanding else []), "-I", local, "-I", src / "include",
             "-I", src / "tf-psa-crypto/include", "-I", src / "tf-psa-crypto/drivers/builtin/include"]
    return flags + ([] if reseed else ["-DVIOLET_TLS_NO_RESEED"])


def _private_flags(repo):
    src = source_dir(repo)
    return ["-I", src / "library", "-I", src / "tf-psa-crypto/core", "-I", src / "tf-psa-crypto/drivers/builtin/src",
            "-I", src / "tf-psa-crypto/platform", "-I", src / "tf-psa-crypto/utilities", "-I", src / "tf-psa-crypto/extras",
            "-I", src / "tf-psa-crypto/dispatch"]


def sources(repo):
    src = source_dir(repo)
    return sorted(p for d in DIRS for p in (src / d).glob("*.c") if not p.stem.startswith(SKIP))


def _canonical_flags(repo, flags):
    r = str(Path(repo).resolve())
    return [str(f).replace(r, "/violet") for f in flags]


def build(repo, out, flags, reseed=True):
    repo, out = Path(repo).resolve(), Path(out).resolve()
    src = source_dir(repo)
    local = repo / "services/radio"
    if not src.is_dir():
        sys.exit(f"{src} is missing: run `make qemu-image` or `make moto` once to fetch Mbed TLS")
    cc = Path(flags[0])
    remap = cas.c_remap_flags(repo, out, extra=[(str(src), "/violet-mbedtls")])
    # -ffreestanding -nostdinc: no C library; the compiler's own headers
    # (stddef, stdint, stdarg, limits) and services/radio/mbedtls/freestanding.
    resource = subprocess.run([cc, "-print-resource-dir"], capture_output=True, text=True, check=True).stdout.strip()
    args = [*flags, *remap, "-ffreestanding", "-nostdinc", "-isystem", Path(resource) / "include", "-DNDEBUG",
            *include_flags(repo, reseed)]
    library_args = [*args, *_private_flags(repo)]
    c_sources = sources(repo)
    own = sorted((local / "mbedtls").rglob("*.[ch]"))
    src_hash = hashlib.sha256()
    tarball = repo / "build/sel4/downloads" / (NAME + ".tar.gz")
    if tarball.is_file():
        src_hash.update(cas.sha256_file(tarball).encode())
    else:
        for p in c_sources:
            src_hash.update(p.read_bytes())
    for p in own:
        src_hash.update(p.read_bytes())
    key = hashlib.sha256("\0".join([*_canonical_flags(repo, flags), str(reseed), cas.tool_version(cc, "--version"),
                                    src_hash.hexdigest(), cas.sha256_file(local / "tls.c"),
                                    cas.sha256_file(__file__)]).encode()).hexdigest()[:16]

    obj = out / ("mbedtls-" + key[:12])
    obj.mkdir(parents=True, exist_ok=True)
    names = ["libmbedtls.a", "tls.o", "platform.o"]
    cas_entry = cas.cas_dir(repo, "mbedtls", key)
    cas_manifest = cas_entry / "sha256.txt"

    def _cas_valid():
        if not all((cas_entry / n).is_file() for n in names) or not cas_manifest.is_file():
            return False
        return cas_manifest.read_text().splitlines() == [cas.sha256_file(cas_entry / n) for n in names]

    if not _cas_valid():
        with cas.cas_lock(cas_entry / ".lock"):
            if not _cas_valid():
                def compile_obj(file):
                    rel = file.relative_to(src)
                    dest = obj / (str(rel.with_suffix("")).replace("/", "_") + ".o")
                    subprocess.run([*library_args, "-c", file, "-o", dest], check=True)
                    return dest

                with ThreadPoolExecutor(min(8, os.cpu_count() or 1)) as pool:
                    objects = list(pool.map(compile_obj, c_sources))
                tmp_a = obj / f"new.{os.getpid()}.a"
                subprocess.run([cc.with_name("llvm-ar"), "rcsD", tmp_a, *objects], check=True)
                os.replace(tmp_a, obj / "libmbedtls.a")
                for name, source in (("tls.o", local / "tls.c"), ("platform.o", local / "mbedtls/platform.c")):
                    tmp_o = obj / f"{name}.{os.getpid()}"
                    subprocess.run([*args, "-c", source, "-o", tmp_o], check=True)
                    os.replace(tmp_o, obj / name)
                for n in names:
                    cas.apfs_clone_file(obj / n, cas_entry / n)
                cas_manifest.write_text("".join(cas.sha256_file(cas_entry / n) + "\n" for n in names))
                return [obj / "tls.o", obj / "platform.o", obj / "libmbedtls.a"]

    expected = dict(zip(names, cas_manifest.read_text().splitlines()))
    for n in names:
        if not (obj / n).is_file() or cas.sha256_file(obj / n) != expected[n]:
            cas.apfs_clone_file(cas_entry / n, obj / n)
    return [obj / "tls.o", obj / "platform.o", obj / "libmbedtls.a"]
