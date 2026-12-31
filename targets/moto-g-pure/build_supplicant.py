"""Cross-compile hostap's station state machine; only referenced sections enter Radio."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import subprocess


def android_flags(common):
    """The NDK target whose libc headers these sources compile against, for the
    architecture `common` builds (AArch32 unless it says aarch64)."""
    if "--target=aarch64-none-elf" in map(str, common):
        # The NDK defaults to Bionic's TLS canary. Radio has no Android TLS
        # and initializes its own __stack_chk_guard in process_entry.
        return ["--target=aarch64-linux-android21", "-mstack-protector-guard=global"]
    return ["--target=armv7a-linux-androideabi21"]

FILES = """
rsn_supp/wpa rsn_supp/wpa_ie rsn_supp/pmksa_cache
common/wpa_common common/ieee802_11_common utils/common utils/wpabuf
crypto/aes-unwrap crypto/aes-wrap
crypto/aes-omac1 crypto/md5 crypto/sha1 crypto/sha1-prf crypto/sha256 crypto/sha256-prf
""".split()
# hostap's own AES and hashes, for a program without BearSSL (crypto.c).
OWN_CRYPTO = ["crypto/aes-internal", "crypto/aes-internal-dec", "crypto/aes-internal-enc",
              "crypto/md5-internal", "crypto/sha1-internal", "crypto/sha256-internal"]

def objects(repo, out, common, own_crypto=False):
    src = repo / "build/sel4/wpa_supplicant-2.11/src"
    target = out / (("wpa2-lto" if "-flto" in common else "wpa2") + ("-guard" if "-fstack-protector-strong" in common else ""))
    target.mkdir(exist_ok=True)
    flags = [*common, *android_flags(common), "-I", src,
             "-I", src / "utils", "-I", repo / "build/sel4/bearssl-0.6/inc", "-Dos_snprintf=station_format_disabled", "-include", Path(__file__).with_name("supplicant_port.h"), "-DCONFIG_NO_STDOUT_DEBUG", "-DCONFIG_NO_RANDOM_POOL",
             "-DCONFIG_CRYPTO_INTERNAL", "-DCONFIG_NO_RC4", "-DCONFIG_INTERNAL_AES", "-DCONFIG_INTERNAL_SHA1", "-DCONFIG_INTERNAL_SHA256",
             "-DCONFIG_INTERNAL_MD5", "-DCONFIG_NO_WPA_MSG", "-DCONFIG_NO_WPA_TRACE",
             # Key management 00-0F-AC:8 (SAE) in the 4-way handshake: its MIC and key data.
             "-DCONFIG_SAE"]
    sources = [src / (name + ".c") for name in FILES + (OWN_CRYPTO if own_crypto else [])]
    if not own_crypto:
        sources.append(Path(__file__).with_name("crypto.c"))
    sources.append(Path(__file__).with_name("supplicant.c"))
    sources.append(Path(__file__).with_name("supplicant_os.c"))
    sources.append(Path(__file__).with_name("ap_wpa.c"))
    def compile(source):
        obj = target / (source.stem + ".o")
        if not obj.exists() or obj.stat().st_mtime_ns < max(
                source.stat().st_mtime_ns, Path(__file__).stat().st_mtime_ns):
            subprocess.run([*flags, "-c", source, "-o", obj], check=True)
        return obj
    with ThreadPoolExecutor(6) as pool:
        return list(pool.map(compile, sources))
