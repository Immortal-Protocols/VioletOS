"""Build the pinned TLS library with the guest compiler; no host TLS linkage."""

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


def _canonical_flags(repo, flags):
    r = str(Path(repo).resolve())
    return [str(f).replace(r, "/violet") for f in flags]


def build(repo, out, flags):
    repo, out = Path(repo).resolve(), Path(out).resolve()
    src = repo / "build/sel4/bearssl-0.6"
    local = repo / "services/radio"
    cc = Path(flags[0])
    remap = cas.c_remap_flags(repo, out, extra=[(str(src), "/violet-bearssl")])
    args = list(flags) + remap + [
        "-DBR_USE_UNIX_TIME=0",
        "-DBR_USE_URANDOM=0",
        "-DBR_USE_GETENTROPY=0",
        "-I",
        src / "inc",
        "-I",
        src / "src",
        "-I",
        local / "freestanding",
    ]
    c_sources = sorted((src / "src").rglob("*.c"))
    headers = sorted((local / "freestanding").glob("*.h"))
    src_hash = hashlib.sha256()
    tarball = repo / "build/sel4/downloads/bearssl-0.6.tar.gz"
    if tarball.is_file():
        src_hash.update(cas.sha256_file(tarball).encode())
    else:
        for p in c_sources:
            src_hash.update(p.read_bytes())
    for h in headers:
        src_hash.update(h.read_bytes())
    cc_ver = cas.tool_version(cc, "--version")
    norm = _canonical_flags(repo, flags)
    key = hashlib.sha256(
        "\0".join([*norm, cc_ver, src_hash.hexdigest(), cas.sha256_file(local / "tls.c"), cas.sha256_file(__file__)]).encode()
    ).hexdigest()[:16]

    obj = out / ("bearssl-" + key[:12])
    obj.mkdir(parents=True, exist_ok=True)
    archive = obj / "libbearssl.a"
    shim = obj / "client.o"

    cas_entry = cas.cas_dir(repo, "bearssl", key)
    cas_archive = cas_entry / "libbearssl.a"
    cas_shim = cas_entry / "client.o"
    cas_manifest = cas_entry / "sha256.txt"

    def _cas_valid():
        if not (cas_archive.is_file() and cas_shim.is_file() and cas_manifest.is_file()):
            return False
        lines = cas_manifest.read_text().splitlines()
        return lines == [cas.sha256_file(cas_archive), cas.sha256_file(cas_shim)]

    if not _cas_valid():
        with cas.cas_lock(cas_entry / ".lock"):
            if not _cas_valid():
                def compile_obj(file):
                    dest = obj / (file.stem + ".o")
                    subprocess.run([*args, "-c", file, "-o", dest], check=True)
                    return dest

                with ThreadPoolExecutor(min(8, os.cpu_count() or 1)) as pool:
                    objects = list(pool.map(compile_obj, c_sources))
                tmp_a = obj / f"new.{os.getpid()}.a"
                subprocess.run([cc.with_name("llvm-ar"), "rcsD", tmp_a, *objects], check=True)
                os.replace(tmp_a, archive)
                tmp_o = obj / f"client.{os.getpid()}.o"
                subprocess.run([*args, "-c", local / "tls.c", "-o", tmp_o], check=True)
                os.replace(tmp_o, shim)
                cas.apfs_clone_file(archive, cas_archive)
                cas.apfs_clone_file(shim, cas_shim)
                cas_manifest.write_text(f"{cas.sha256_file(cas_archive)}\n{cas.sha256_file(cas_shim)}\n")
                return [shim, archive]

    # Populate `out/bearssl-*` cleanly via APFS CoW clones only if missing/mismatched
    expected_a, expected_s = cas_manifest.read_text().splitlines()[:2]
    if not archive.is_file() or cas.sha256_file(archive) != expected_a:
        cas.apfs_clone_file(cas_archive, archive)
    if not shim.is_file() or cas.sha256_file(shim) != expected_s:
        cas.apfs_clone_file(cas_shim, shim)
    return [shim, archive]
