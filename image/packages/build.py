"""Link each guest component at its private virtual base, with a versioned package header."""

import binascii
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys

_TOOLS = str(Path(__file__).resolve().parents[2] / "tools")
if _TOOLS not in sys.path:
    sys.path.insert(0, _TOOLS)
import violet_build_cas as cas
import violet_symbols as symbols



# An Open Runtime panic logs, before its fault, the words on its stack (top
# 0x02c00000, supervisor.c OPEN_STACK_TOP) that point into its code: return
# addresses to give to llvm-addr2line with build/sel4/*/packages/open.elf.
# Panic messages and locations would cost tens of KiB of the catalog's window.
# Other components keep the bare udf.
OPEN_PANIC = (
    "#[panic_handler] fn panic(_: &core::panic::PanicInfo)->!{"
    "let w=process::Log::write;let sp:usize;"
    "unsafe{core::arch::asm!(\"mov {}, sp\",out(reg) sp)};"
    "w(b\"[open] PANIC stack:\");"
    "let hex=|v:usize|{let mut b=[b' ';9];for k in 0..8{let d=(v>>(28-4*k))&15;b[k+1]=if d<10{b'0'+d as u8}else{b'a'+d as u8-10};}b};"
    "let mut n=0;let mut a=sp;"
    "while a+8<=0x0280_0000+0x0040_0000&&n<24{let v=unsafe{(a as *const usize).read_volatile()};"
    "if (0x0010_0000..0x0040_0000).contains(&v){w(&hex(v));n+=1;}a+=8;}"
    "w(b\"\\n\");"
    "unsafe{core::arch::asm!(\"udf #86\",options(noreturn))}}\n"
)

# A process manager panic (an allocation failure included) records the
# return addresses on its stack before its fault (system/procmgr/process.rs
# `panicked`); the supervisor keeps them as the last fault, which
# `moto-debug` prints. A message would cost kilobytes of the catalog's window.
PROCMGR_PANIC = "#[panic_handler] fn panic(_: &core::panic::PanicInfo)->!{process::panicked()}\n"

def usb_test_image(target, environ):
    """Whether the cable may hold the power key and make a game's draw fail: never in a release."""
    return (target == "fogona" and environ.get("VIOLET_TEST_USB_PROMPTS") == "1"
            and environ.get("VIOLET_RELEASE") != "1")


# What only a private image may be built with: measuring, comparing and rehearsing.
GPU_DIAGNOSTICS = ("VIOLET_GPU_RATE_DIAG", "VIOLET_GPU_CHECK_STAGING", "VIOLET_GPU_SUBMIT", "VIOLET_GPU_VOTE_RELEASE",
                   "VIOLET_GPU_TRIP_REHEARSAL", "VIOLET_TURNIP_QUALIFY", "VIOLET_W4_LAYOUT", "FG_OBSERVE")
RELEASE_FORBIDDEN_ENV = GPU_DIAGNOSTICS + ("VIOLET_SENTINEL_FAULT", "VIOLET_LOOP_METER", "VIOLET_MOTION_SLOW")


def refuse_diagnostics(environ):
    """A release has Vulkan games with the automatic clock, or neither, and no diagnostic or dev seed."""
    if environ.get("VIOLET_RELEASE") != "1":
        return
    for name in RELEASE_FORBIDDEN_ENV:
        if environ.get(name, "0") not in ("", "0"):
            raise SystemExit(f"{name} is for private images. A release never has it.")
    if environ.get("VIOLET_DEV_KEY_SEED"):
        raise SystemExit("VIOLET_DEV_KEY_SEED is for developer builds. A release never has it.")
    if environ.get("VIOLET_GPU_GOVERNOR", "") not in ("", "auto"):
        raise SystemExit("A release has VIOLET_GPU_GOVERNOR=auto or none")


def companion_key_path(repo, environ=None):
    """Where the companion's Shield-signing key PEM lives.

    A release (VIOLET_RELEASE=1) must name an existing key file via
    VIOLET_SHIELD_KEY outside build/shield, and never uses VIOLET_DEV_KEY_SEED
    or generates a local key. Developer builds default to
    build/shield/companion-signing.pem and generate one on first use.
    """
    environ = os.environ if environ is None else environ
    repo = Path(repo)
    dev_dir = (repo / "build/shield").resolve()
    default = repo / "build/shield/companion-signing.pem"
    configured = environ.get("VIOLET_SHIELD_KEY", "").strip()
    if environ.get("VIOLET_RELEASE") == "1":
        if environ.get("VIOLET_DEV_KEY_SEED"):
            raise SystemExit("VIOLET_DEV_KEY_SEED is for developer builds. A release never has it.")
        if not configured:
            raise SystemExit(
                "VIOLET_RELEASE=1 needs VIOLET_SHIELD_KEY: an existing companion public key PEM "
                "(never the local build/shield development key)"
            )
        key = Path(configured)
        if not key.is_file():
            raise SystemExit(
                f"VIOLET_SHIELD_KEY: {key} not found (a release build never generates a local companion key)"
            )
        resolved = key.resolve()
        if resolved == default.resolve() or resolved.is_relative_to(dev_dir):
            raise SystemExit(
                f"VIOLET_RELEASE=1 refuses the local development companion key under {dev_dir}: {key}"
            )
        return key
    return Path(configured) if configured else default


def companion_key(repo, dest, environ=None):
    """The iPhone companion's Shield-signing public key, pinned into the image.

    On a real pairing this is the Secure Enclave key's public half. For the
    emulator the Mac makes a P-256 key once (build/shield/companion-signing.pem)
    and hands the private half to the companion in the iOS Simulator, which has
    no Secure Enclave. Only the public key enters the image.
    """
    environ = os.environ if environ is None else environ
    pkg_dir = str(Path(__file__).resolve().parent)
    if pkg_dir not in sys.path:
        sys.path.insert(0, pkg_dir)
    from sign import _seed_sec1_pem, public_point
    key = companion_key_path(repo, environ)
    if not key.exists():
        if environ.get("VIOLET_RELEASE") == "1":
            raise SystemExit(f"VIOLET_SHIELD_KEY: {key} not found (a release build never generates a local companion key)")
        key.parent.mkdir(parents=True, exist_ok=True)
        seed = environ.get("VIOLET_DEV_KEY_SEED")
        tmp = key.with_suffix(".new")
        if seed:
            tmp.write_text(_seed_sec1_pem(b"violet-companion-key\0" + seed.encode()))
        else:
            subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", tmp], check=True)
        tmp.chmod(0o600)
        tmp.replace(key)
    public = public_point(key)
    out = dest / "companion_key.rs"
    text = "pub const COMPANION_KEY: [u8; 65] = [" + ",".join(map(str, public)) + "];\n"
    if not out.is_file() or out.read_text() != text:
        out.write_text(text)
    return out


# In front of the games key in the GPU service, so that a tool can read which key an image
# pins (tools/ota_bundle.py games_key).
GAMES_MARK = b"VIOLETGAMESKEY1"


def games_key(repo, environ):
    """(point, source) of the one key whose signature lets a Vulkan game's GPU program run.

    A release pins the committed public half (sign.py games_public); a developer
    image pins this machine's own key, made on first use, or the public key that
    VIOLET_GAMES_PUBLIC_KEY names, to try a release's games. No private key is read then."""
    release = environ.get("VIOLET_RELEASE")
    if release == "1" or release == "0" and environ.get("VIOLET_GAMES_PUBLIC_KEY"):
        from sign import games_public
        return games_public(repo, environ)
    if release != "0":
        raise SystemExit("Vulkan games need VIOLET_RELEASE to be 0 or 1")
    signer = repo / "tools/vulkan/app-trust/sign.py"
    public_hex = subprocess.check_output(
        [sys.executable, signer, "--init"], cwd=repo, env=environ, text=True,
    ).strip()
    if not re.fullmatch(r"04[0-9a-fA-F]{128}", public_hex):
        raise SystemExit("shader signer must return one 65-byte uncompressed public key")
    return bytes.fromhex(public_hex), "developer"


def shader_key(repo, dest, environ):
    """games_key as the GPU service's module. The key it checks with is the marked one itself."""
    public, _ = games_key(repo, environ)
    out = dest / "shader_key.rs"
    row = ",".join(map(str, public))
    text = (f"#[repr(C)] pub struct Pin {{ mark: [u8; {len(GAMES_MARK)}], key: [u8; 65] }}\n"
            f"#[used] static PIN: Pin = Pin {{ mark: *b\"{GAMES_MARK.decode()}\", key: [{row}] }};\n"
            "pub static PUBLIC: &[u8; 65] = &PIN.key;\n")
    if not out.is_file() or out.read_text() != text:
        out.write_text(text)
    return out


def sentinel_key_path(repo, environ=None):
    """Where the handset Sentinel's build secret is kept (QEMU uses none).

    VIOLET_SENTINEL_SEAL names the file. A release (VIOLET_RELEASE=1) must name
    it: the build fails rather than invent one. A developer build keeps it
    beside the developer signing key when VIOLET_DEVELOPER_KEY_DIR is set
    (image/packages/sign.py), so every worktree shares it, else in this tree.
    """
    environ = os.environ if environ is None else environ
    if environ.get("VIOLET_SENTINEL_SEAL"):
        return Path(environ["VIOLET_SENTINEL_SEAL"])
    if environ.get("VIOLET_RELEASE") == "1":
        raise SystemExit("VIOLET_RELEASE=1 needs VIOLET_SENTINEL_SEAL: the Sentinel's sealing secret (system/sentinel/README.md)")
    if environ.get("VIOLET_DEVELOPER_KEY_DIR"):
        return Path(environ["VIOLET_DEVELOPER_KEY_DIR"]) / "sentinel-seal.bin"
    return repo / "build/sentinel/seal-secret.bin"


def sentinel_key(repo, dest):
    """The handset Sentinel's sealing secret (system/sentinel/seal.rs), built into its package only.

    32 random bytes, made once where `sentinel_key_path` says. Phones built
    from the same file share it, and a Sentinel built with another secret
    opens nothing the old one sealed. A QEMU Sentinel has no build secret: it
    derives its key from the device root key (cfg device_root_key).
    """
    key = sentinel_key_path(repo)
    if not key.exists() and os.environ.get("VIOLET_SENTINEL_SEAL"):
        raise SystemExit(f"VIOLET_SENTINEL_SEAL: {key} not found")
    if not key.exists():
        key.parent.mkdir(parents=True, exist_ok=True)
        tmp = key.with_suffix(".new")
        tmp.write_bytes(os.urandom(32))
        tmp.chmod(0o600)
        tmp.replace(key)
    secret = key.read_bytes()
    if len(secret) != 32:
        raise SystemExit(f"{key} is not a 32-byte sealing secret")
    out = dest / "sentinel_key.rs"
    out.write_text("pub const SEAL_SECRET: [u8; 32] = [" + ",".join(map(str, secret)) + "];\n")
    return out


BASE = 0x100000


def component_script(arch):
    """Every component's linker script: linked at BASE, its entry first.

    AArch64 also drops the unwind tables clang and rustc emit there (panics
    abort; nothing unwinds). The AArch32 text is the one the build always used.
    """
    discard = "*(.ARM.exidx*) *(.ARM.extab*)" + (" *(.eh_frame*)" if arch == "aarch64" else "")
    return f"""ENTRY(process_entry)
SECTIONS {{
 . = {BASE:#x};
 .text : {{ KEEP(*(.entry)) *(.text*) *(.rodata*) . = ALIGN(4096); }}
 .data : {{ *(.data*) *(.got*) }}
 .bss (NOLOAD) : {{ *(.bss*) *(COMMON) }}
 image_end = .;
 /DISCARD/ : {{ {discard} }}
}}"""


def link_flags(arch):
    """ld.lld flags beyond the script. lld's AArch64 default page size is 64 KiB;
    the supervisor maps packages in 4 KiB pages on both architectures."""
    return ["-z", "max-page-size=4096"] if arch == "aarch64" else []


def page_frames(data):
    """[(address, bytes)]: functions of an AArch64 ELF whose stack frame takes a
    page or more. A service's stack is a few pages and host tests cannot see it
    overflow: one value of the GPU's state on it was over the GPU service's two."""
    import violet_arch
    found = []
    for s in violet_arch.sections(data)[0]:
        if s[1] == 1 and s[2] & 4:  # code
            for n, (word,) in enumerate(struct.iter_unpack("<I", data[s[4] : s[4] + s[5] // 4 * 4])):
                # sub sp, sp, #imm, lsl #12
                if word & 0xFFC003FF == 0xD14003FF and word >> 10 & 0xFFF:
                    found.append((s[3] + 4 * n, (word >> 10 & 0xFFF) << 12))
    return found


def package_image(data, skip_bss_at=None):
    """(code size, image bytes) of a linked component ELF (ELF32 or ELF64).

    The image is every allocated section from BASE, NOBITS left zero, except a
    NOBITS section at `skip_bss_at` (the handset Radio's private RAM, which is
    outside its image). The code (.text) must start at BASE and fill whole pages.
    """
    import violet_arch
    sections, idx = violet_arch.sections(data)
    st = sections[idx]
    strings = data[st[4] : st[4] + st[5]]
    allocated = [s for s in sections if s[2] & 2 and s[5]]
    code = next(s for s in allocated if strings[s[0] :].split(b"\0")[0] == b".text")
    if code[3] != BASE or code[5] % 4096:
        raise ValueError(f".text must start at {BASE:#x} and fill whole pages")
    if skip_bss_at is not None:
        allocated = [s for s in allocated if not (s[1] == 8 and s[3] == skip_bss_at)]
    end = max(s[3] + s[5] for s in allocated)
    image = bytearray(end - BASE)
    for s in allocated:
        if s[1] != 8:
            image[s[3] - BASE : s[3] - BASE + s[5]] = data[s[4] : s[4] + s[5]]
    return code[5], image


def components(repo, out, cc, common, incs, rustc, objects, only=None, selected=None, storage_backend=None, target="qemu", touch_backend=None, power_backend=None, radio_backend=None, radio_objects=(), audio_backend=None, camera_backend=None, fingerprint_backend=None, fingerprint_objects=(), gpu_backend=None, volatile_storage=False):
    coherent_shot = os.environ.get("VIOLET_USB_COHERENT_SHOT") == "1"
    if coherent_shot and (os.environ.get("VIOLET_RELEASE") != "0" or target != "fogona"):
        raise SystemExit("Coherent USB screenshots require a private Fogona development image")
    from package_format import package_abi, radio_abi
    # The architecture comes from VIOLET_ARCH (violet_arch.py): aarch32 unless set.
    # It decides the Rust target, the link, and the architecture recorded in
    # every package's ABI word (package_format.ARCH_ABI); `common` and `incs`
    # (the C flags and libsel4 headers) come from the caller for the same one.
    refuse_diagnostics(os.environ)
    if os.environ.get("VIOLET_RELEASE") == "1":
        companion_key_path(repo, os.environ)
    import violet_arch
    violet_arch.require_components()
    arch = violet_arch.selected()
    from agent_support import configure
    support_manifest = configure(os.environ, arch, {"fogona": "play", "moto": "pure"}.get(target),
              set(os.environ.get("VIOLET_OPEN_SKIP", "").split(",")))


    platform_include = repo / "platform/sel4/include"
    dest = out / "packages"
    dest.mkdir(exist_ok=True)

    def run(args):
        subprocess.run(args, check=True, cwd=out)

    glyphs = (repo / "src/glyphs.h").read_text()
    alphabet = re.search(r'alphabet\[\] = "([^"]+)"', glyphs)[1]
    rows = re.findall(r"\{([\d, ]+)\}", glyphs)
    glyphs_text = (
        'const ALPHABET:&[u8]=b"'
        + alphabet
        + '";\nconst GLYPHS:&[[u8;5]]=&['
        + ",".join("[" + row + "]" for row in rows)
        + "];"
    )
    glyphs_path = out / "glyphs.rs"
    if not glyphs_path.is_file() or glyphs_path.read_text() != glyphs_text:
        glyphs_path.write_text(glyphs_text)

    os.environ["VIOLET_GLYPHS_RS"] = str(glyphs_path)
    scripts = {
        "launcher": repo / "apps/launcher/process.rs",
        "runtime": repo / "runtime/process.rs",
        "display": repo / "services/display/process.rs",
        "radio": radio_backend or repo / "services/radio/process.rs",
        "power": repo / "services/power/process.rs",
        "audio": repo / "services/audio/process.rs",
        "camera": repo / "services/camera/process.rs",
        "open": repo / "runtime/open/mod.rs",
        "sentinel": repo / "system/sentinel/process.rs",
        "procmgr": repo / "system/procmgr/process.rs",
        "net": repo / "services/net/process.rs",
        "bluetooth": repo / "services/bluetooth/process.rs",
        "files": repo / "services/files/process.rs",
        "fingerprint": repo / "services/fingerprint/process.rs",
    }
    if gpu_backend is not None:
        scripts["gpu"] = repo / "services/gpu/process.rs"
    board = repo / "targets" / ("moto-g-pure" if target == "moto" else "qemu")
    if target == "moto":
        scripts["radio"] = board / "radio.rs"
        scripts["usb-diagnostics"] = repo / "services/usb-diagnostics/process.rs"
    script = dest / "component.ld"
    ld_text = component_script(arch)
    if not script.is_file() or script.read_text() != ld_text:
        script.write_text(ld_text)

    repo_res = repo.resolve()
    out_res = out.resolve()
    c_remap = cas.c_remap_flags(repo_res, out_res)
    cc_path = Path(cc)
    cc_ver = cas.tool_version(cc_path, "--version")
    ld_path = cc_path.with_name("ld.lld")
    ld_ver = cas.tool_version(ld_path, "--version")
    rustc_ver = cas.tool_version(rustc, "-vV")
    rustc_sys = cas.rust_sysroot(rustc)
    rust_remap = cas.rust_remap_flags(repo_res, out_res, sysroot=rustc_sys)

    def _norm_tok(tok):
        s = str(tok)
        s = s.replace(str(out_res), "/violet-out").replace(str(out), "/violet-out")
        s = s.replace(str(repo_res), "/violet").replace(str(repo), "/violet")
        if rustc_sys:
            s = s.replace(str(rustc_sys), "/violet-rust")
        return s

    # Keep line tables in the host ELF only. package_image copies allocated sections.
    retain_symbols = symbols.enabled()
    if volatile_storage and (target != "fogona" or os.environ.get("VIOLET_RELEASE") != "0"):
        raise SystemExit("Volatile storage is only for development trials on the Play.")
    common = violet_arch.service_c(common)
    common_mapped = list(common) + c_remap + [f for f in symbols.c_flags() if f not in common]
    # The C libraries (BearSSL, hostap, lwIP) and their glue are optimized as one
    # program when a service is linked: 14 KB less in the Moto G Pure's Radio.
    # The Moto G Play has the room, and keeps the code its handsets have run.
    library = [*common_mapped, *(["-flto"] if arch == "aarch64" and target != "fogona" else [])]

    def run(args, env=None):
        subprocess.run([str(a) for a in args], check=True, cwd=out, env=env)

    # CAS-cache runtime/transport.c -> transport.o
    transport_src = repo / "runtime/transport.c"
    transport = dest / "transport.o"
    t_key = hashlib.sha256("\0".join([
        "transport-v1", cc_ver, *map(_norm_tok, common_mapped + incs), cas.sha256_file(transport_src)
    ]).encode()).hexdigest()[:16]
    t_cas = cas.cas_dir(repo_res, "objs", f"transport-{t_key}")
    t_meta_p = t_cas / "meta.json"
    t_obj_cas = t_cas / "transport.o"
    t_hit = False
    if t_meta_p.is_file() and t_obj_cas.is_file():
        t_meta = json.loads(t_meta_p.read_text())
        if cas.verify_closure(t_meta["deps"], repo_res, out_res) and cas.sha256_file(t_obj_cas) == t_meta["sha256"]:
            if not transport.is_file() or cas.sha256_file(transport) != t_meta["sha256"]:
                cas.apfs_clone_file(t_obj_cas, transport)
            t_hit = True
    if not t_hit:
        with cas.cas_lock(t_cas / ".lock"):
            t_dep = dest / "transport.d"
            run(common_mapped + incs + ["-DNDEBUG", "-I", platform_include, "-MMD", "-MF", t_dep, "-c", transport_src, "-o", transport])
            deps = cas.parse_dep_info(t_dep)
            closure = cas.encode_closure(deps, repo_res, out_res)
            if closure is not None:
                cas.apfs_clone_file(transport, t_obj_cas)
                t_meta_p.write_text(json.dumps({"sha256": cas.sha256_file(t_obj_cas), "deps": closure}))
    manifest = json.loads((repo / "image/catalog/components.json").read_text())
    from sign import config as signing_config, _private_scalar, _pem_sha

    package_signer = signing_config(repo, target)
    if package_signer.private:
        _private_scalar(str(package_signer.private), _pem_sha(package_signer.private))
    from sign import version_overrides
    test_versions = version_overrides(package_signer)
    unknown = set(test_versions) - {item.get("name") for item in manifest}
    if unknown:
        raise SystemExit(f"VIOLET_PACKAGE_VERSIONS names no component: {sorted(unknown)}")
    # Built-in library apps (IDs 11–14) name their source; they ship with the APP1 trailer.
    for item in manifest:
        if "entry" in item:
            item["entry"] = repo / item["entry"]
            scripts[item["name"]] = item["entry"]
    if target == "moto":
        manifest.append({"id": 21, "name": "usb-diagnostics", "required": True})
    if fingerprint_backend is not None and arch == "aarch64":
        manifest.append({"id": 30, "name": "fingerprint", "required": False, "version": 1})
    if gpu_backend is not None and arch == "aarch64":
        manifest.append({"id": 31, "name": "gpu", "required": False})
    # The network bridge (services/net) and the file bridge (services/files)
    # are AArch64's: the 32-bit Open Runtime keeps its sockets
    # (runtime/open/net.rs) and /data (data.rs) itself, as its catalog window
    # has no room for another package.
    # So is the Bluetooth service (services/bluetooth/process.rs): the 32-bit
    # Open Runtime runs the HCI multiplexer and the host itself.
    if arch == "aarch32":
        manifest = [item for item in manifest if item["name"] not in ("net", "bluetooth", "files")]
    # VIOLET_NO_BLUETOOTH=1 (the 64-bit Moto G Pure, targets/moto-g-pure/build64.py):
    # an image without the Bluetooth service, to fit the catalog limit. Its
    # Open Runtime is built to answer for the missing service (cfg no_bluetooth).
    no_bluetooth = os.environ.get("VIOLET_NO_BLUETOOTH") == "1"
    if no_bluetooth:
        if arch != "aarch64" or target != "moto":
            sys.exit("VIOLET_NO_BLUETOOTH=1 is for the 64-bit Moto G Pure image (make moto) only")
        manifest = [item for item in manifest if item["name"] != "bluetooth"]
    # The Open Runtime is built for size (z) everywhere: built for speed it is
    # over its window on the Moto G Pure. VIOLET_OPEN_OPT=s is for comparing.
    open_opt = os.environ.get("VIOLET_OPEN_OPT", "")
    if open_opt not in ("", "s", "z"):
        sys.exit("VIOLET_OPEN_OPT is s (speed and size) or z (size)")
    if selected is not None:
        manifest = [item for item in manifest if item["name"] in selected]
    # Components a measurement image leaves out to make room in QEMU's 1 MiB
    # catalog (tools/loop_bench.py: Camera, which QEMU has no camera for).
    left_out = {n for n in os.environ.get("VIOLET_CATALOG_SKIP", "").split(",") if n}
    manifest = [item for item in manifest if item["name"] not in left_out]
    names = [item["name"] for item in manifest]
    if only is not None and only not in [*names, "package_manager"]:
        raise ValueError(f"Unknown component: {only}")
    # Open apps' wall clock starts at the source's commit time (no RTC driver yet).
    if "VIOLET_BUILD_EPOCH" not in os.environ:
        stamp = subprocess.run(["git", "log", "-1", "--format=%ct"], cwd=repo, capture_output=True, text=True).stdout.strip()
        os.environ["VIOLET_BUILD_EPOCH"] = os.environ.get("SOURCE_DATE_EPOCH", stamp or "1795000000")
    build_epoch = os.environ["VIOLET_BUILD_EPOCH"]
    build_epoch = int(build_epoch) if re.fullmatch(r"[0-9]{1,18}", build_epoch) else 1795000000
    # Package manager is always loaded from the factory recovery image.
    manifest.append({"id": 9, "name": "package_manager"})
    scripts["package_manager"] = repo / "system/package-manager/process.rs"
    env_snapshot = os.environ.copy()
    measure_rt = (env_snapshot.get("VIOLET_MEASURE_RT") == "1" and target == "qemu"
                  and os.environ.get("VIOLET_ARCH", "aarch32") == "aarch64" and env_snapshot.get("VIOLET_RELEASE") != "1")
    measure_profile = env_snapshot.get("VIOLET_MEASURE_PROFILE", "") if measure_rt else ""
    if measure_profile not in ("", "pure", "play"):
        raise SystemExit("VIOLET_MEASURE_PROFILE is pure or play")
    play = (target == "fogona" and env_snapshot.get("VIOLET_TURNIP_PLAY") == "1"
            and env_snapshot.get("VIOLET_RELEASE") in ("0", "1"))
    refuse_diagnostics(env_snapshot)
    if env_snapshot.get("VIOLET_RELEASE") == "1":
        companion_key_path(repo, env_snapshot)
    rate_diag = env_snapshot.get("VIOLET_GPU_RATE_DIAG") == "1"
    governor = env_snapshot.get("VIOLET_GPU_GOVERNOR", "")
    if governor and not play:
        raise SystemExit("The GPU governor is in a Fogona Vulkan image only")
    if rate_diag and not play:
        raise SystemExit("GPU rate diagnostics require a Fogona Vulkan development image")
    # How the Open Runtime submits mesh draws, to compare: "sync" waits for
    # each one, "ab" changes every 120 draws. Unset is what ships.
    gpu_submit = env_snapshot.get("VIOLET_GPU_SUBMIT", "")
    if gpu_submit and (gpu_submit not in ("sync", "ab") or not play):
        raise SystemExit("VIOLET_GPU_SUBMIT is sync or ab, in a Fogona Vulkan development image only")
    usb_test = usb_test_image(target, env_snapshot)
    env_kv = {
        k: env_snapshot.get(k, "")
        for k in (
            "VIOLET_TURNIP_PLAY", "VIOLET_GPU_RATE_DIAG", "VIOLET_GPU_GOVERNOR", "VIOLET_GPU_CHECK_STAGING", "VIOLET_GPU_SUBMIT", "VIOLET_TEST_USB_PROMPTS", "VIOLET_ARCH", "VIOLET_LOOP_METER", "VIOLET_FOGONA_BEAM",
            "VIOLET_PHONE_BAND", "VIOLET_DISPLAY_OVERLAY", "VIOLET_SENTINEL_FAULT",
            "VIOLET_TEST_FAULT", "VIOLET_RELEASE", "VIOLET_CORES", "VIOLET_RELEASE_PARITY",
            "VIOLET_NO_BLUETOOTH", "VIOLET_OPEN_OPT",
            "VIOLET_MEASURE_RT", "VIOLET_MEASURE_PROFILE", "VIOLET_MEASURE_SLOTS",
        )
    }
    # VIOLET_BUILD_EPOCH is not here: it changes with every commit. Only the Open Runtime has it, from
    # a C file (runtime/open/sel4.c): its Rust is kept and linked again (`_compiled`). Each hit checks
    # the variables the compiler says it read.
    for env_file_var in ("VIOLET_GLYPHS_RS", "VIOLET_FIRMWARE_RS", "VIOLET_CATALOG_VOLUME_RS"):
        p = env_snapshot.get(env_file_var)
        env_kv[env_file_var + ":sha"] = cas.sha256_file(p) if p and Path(p).is_file() else ""
    obj_hashes = [cas.sha256_file(o) for o in objects]
    transport_hash = cas.sha256_file(transport)
    from package_format import package_abi, package_window, radio_abi, touch_assets_abi, code_word, trim_zeros

    def _build_component(item):
        name = item["name"]
        modules = {"protocol": repo / "runtime/protocol.rs"}
        if name == "power":
            modules["power_backend"] = power_backend or board / "power.rs"
        if name == "audio":
            modules["audio_backend"] = audio_backend or board / "audio.rs"
        if name == "camera":
            modules["camera_backend"] = camera_backend or board / "camera.rs"
            if target == "moto":
                sys.path.insert(0, str(repo / "tools"))
                from sensor_tables import generate

                generate(dest / "sensor_tables.rs", repo / "build/downloads")
                modules["sensor_tables"] = dest / "sensor_tables.rs"
        if name == "fingerprint":
            modules["fingerprint_backend"] = fingerprint_backend
        if name == "gpu":
            modules["gpu_backend"] = gpu_backend
            if play:
                modules["shader_key"] = shader_key(repo, dest, env_snapshot)
        if name in scripts:
            modules["process"] = scripts[name]
        if name == "launcher" or "entry" in item:
            modules.update(
                sdk=repo / "runtime/sdk.rs", drawing=repo / "apps/drawing.rs"
            )
        if name == "open":
            modules["companion_key"] = companion_key(repo, dest, env_snapshot)
            if support_manifest:
                from agent_support import rust_source
                support_rs = dest / "agent_support.rs"
                support_rs.write_text(rust_source(support_manifest))
                modules["agent_support"] = support_rs
        if name == "sentinel" and target == "moto":
            modules["sentinel_key"] = sentinel_key(repo, dest)
        body = "process::run()"
        if name == "runtime":
            modules["lanes"] = repo / "runtime/lanes.rs"
            modules["router"] = repo / "runtime/router.rs"
            body = "if identity>=15 {lanes::work(identity-15+4)} else {process::run()}"
        if name == "touch":
            if touch_backend is not None:
                modules["touch"] = touch_backend
            else:
                modules.update(
                    touch=repo / "services/touch/touch.rs",
                    spi=repo / "services/touch/spi.rs",
                )
            body = 'unsafe { extern "C" {fn touch_task();} touch_task(); }'
        if name == "storage":
            modules.update(
                storage=repo / "services/storage/storage.rs",
                block=storage_backend or repo / "services/storage/block.rs",
                journal=repo / "services/storage/journal.rs",
                blockdev=repo / "services/storage/blockdev.rs",
            )
            body = "storage::storage_task()"
        crate = dest / (name + ".rs")
        prelude = "extern crate alloc;\n" if name in ("open", "sentinel", "procmgr", "net", "bluetooth", "files") else ""
        panic = (OPEN_PANIC if name == "open" else PROCMGR_PANIC if name == "procmgr" else '#[panic_handler] fn panic(_: &core::panic::PanicInfo)->!{unsafe{core::arch::asm!("udf #86",options(noreturn))}}\n')
        crate_text = (
            "#![no_std]\n#![allow(dead_code)]\n" + prelude
            + "".join(
                f"#[path={json.dumps(cas.rel_module_path(v, dest, repo_res))}] mod {k};\n" for k, v in modules.items()
            )
            + panic
            + '#[no_mangle] pub extern "C" fn component_main(identity:u32){let _=identity;'
            + body
            + "}\n"
        )
        if not crate.is_file() or crate.read_text() != crate_text:
            crate.write_text(crate_text)
        crate_norm = "".join(f"{k}:{_norm_tok(v)};" for k, v in sorted(modules.items())) + prelude + body + panic
        lib = dest / (name + ".a")
        elf = dest / (name + ".elf")
        vpk = dest / (name + ".vpk")
        dep_file = dest / (name + ".d")
        rustc_cmd = [
            rustc,
            "--edition=2021",
            "--crate-type=staticlib",
            "--target=" + violet_arch.rust_target(),
            "-Cpanic=abort",
            *(["-Cdebuginfo=line-tables-only"] if retain_symbols else []),
            *(["--cfg", "fogona_volatile_storage"] if volatile_storage and name == "storage" else []),
            *(["--cfg", "fogona_vulkan"] if play and name in ("open", "gpu", "procmgr", "files") else []),
            *(["--cfg", "gpu_async_meter"] if rate_diag and name == "open" else []),
            *(["--cfg", "gpu_submit_" + gpu_submit] if gpu_submit and name == "open" else []),
            *(["--cfg", "fogona_gpu_governor"] if governor and name == "gpu" else []),
            # The Open Runtime draws applications that open and close by itself (runtime/open/moving.rs) and never asks
            # the GPU service to: its 11 KB for that would not fit the catalog (package_format.py FACTORY_LIMIT).
            *(["--cfg", "cpu_motion"] if name == "gpu" else []),
            *(["--cfg", "gpu_cycle" if governor == "cycle" else "gpu_fixed_" + governor] if governor not in ("", "auto") and name == "gpu" else []),
            *(["--cfg", "fogona_gpu_rate_diag"] if rate_diag and name in ("gpu", "display") else []),
            f"-Copt-level={open_opt}" if name == "open" and open_opt else
            "-Copt-level=z" if play and name == "gpu" else
            "-Copt-level=z" if name in ("open", "sentinel", "procmgr", "net", "bluetooth", "files")
            # Preview draws the full handset overlay. Use the same size profile as
            # the Play display to keep the catalog inside the QEMU root window.
            or (target == "qemu" and name == "display" and env_snapshot.get("VIOLET_PHONE_BAND") == "1")
            or (arch == "aarch64" and target == "moto")
            or (arch == "aarch32" and name in ("runtime", "display", "storage", "radio", "audio", "touch", "power", "camera", "launcher"))
            or (target == "fogona" and name in ("fingerprint", "power", "touch", "storage", "radio", "display", "camera", "audio")) else "-Copt-level=s",
            "-Clto=fat",
            # The shared runtime must fit its fixed package window on QEMU and
            # both handsets. Use the handset's existing instruction outlining.
            *(["-Cllvm-args=--enable-machine-outliner=always", "-Cllvm-args=--machine-outliner-reruns=2", "-Cllvm-args=--enable-linkonceodr-outlining"] if arch == "aarch64" and (name == "open" or target == "fogona" and name in ("radio", "display", "bluetooth", "storage")) else []),
            # Keep Preview's two install transports in the fixed Open window.
            # Merge identical functions and outline repeated IR before machine outlining.
            *(["-Cllvm-args=--enable-merge-functions", "-Cllvm-args=--ir-outliner", "-Cllvm-args=--enable-linkonceodr-ir-outlining"] if arch == "aarch64" and target == "qemu" and name == "open" else []),
            # A component is under 1 MiB (package_window), so one instruction reaches
            # any of its addresses instead of two. Not the handsets' Radio, whose
            # private RAM is linked at 0x02800000.
            *(["-Ccode-model=tiny"] if arch == "aarch64" and name != "radio" else []),
            *(["--cfg", "preserve_plain_volume"] if name == "storage" and target == "fogona" else []),
            *(["--cfg", "files_bridge"] if name == "files" else []),
            *(["--cfg", "open_runtime"] if name == "open" else []),
            *(["--cfg", "agent_support"] if name == "open" and support_manifest else []),
            # its loops over pixels are compiled by themselves, for speed (`pixels_cmd`)
            *(["--cfg", "pixels_apart"] if name == "open" and arch == "aarch64" else []),
            *(["--cfg", "no_bluetooth"] if name == "open" and no_bluetooth else []),
            *(["--cfg", "small_catalog"] if target == "qemu" and arch == "aarch32" and name in ("open", "display") else []),
            *(["--cfg", "loop_meter"] if name == "open" and env_snapshot.get("VIOLET_LOOP_METER") == "1" else []),
            *(["--cfg", "heap_free"] if name == "procmgr" else []),
            *(["-Ctarget-feature=+thumb-mode"] if arch == "aarch32" else []),
            "-Ccodegen-units=1",
            *(["--cfg", "daily_audio", "--cfg", "fogona_speaker"] if audio_backend and name == "power" else []),
            *(["--cfg", "fogona_dsp_protect"] if audio_backend and target == "fogona" and name == "audio" else []),
            *(["--cfg", "fogona_slot_health"] if target == "fogona" and name == "storage" else []),
            *(["--cfg", "fogona_power"] if target == "fogona" and name == "power" else []),
            *(["--cfg", "fogona_usb_status"] if target == "fogona" and name == "open" else []),
            *(["--cfg", "usb_coherent_shot"] if coherent_shot and name == "open" else []),
            *(["--cfg", "fogona_wlan"] if radio_objects and name in ("radio", "launcher") else []),
            *(["--cfg", "moto_touch_assets"] if target == "moto" and name == "touch" else []),
            *(["--cfg", "moto_board"] if target=="moto" and name in ("power", "open", "launcher", "display", "procmgr", "files", "storage") else []),
            *(["--cfg", "fogona_board"] if target=="fogona" and name in ("open", "procmgr", "files", "storage", "display") else []),
            # The Moto G Play's Power never asks for sleep or wake (apps/launcher/process.rs).
            *(["--cfg", "power_never_asks"] if target == "fogona" and name == "launcher" else []),
            *(["--cfg", "fogona_beam"] if target == "fogona" and name in ("open", "display")
              and env_snapshot.get("VIOLET_FOGONA_BEAM") == "1" else []),
            *(["--cfg", "band_over_app"] if name in ("open", "display") and (target == "fogona" or (target == "qemu" and env_snapshot.get("VIOLET_PHONE_BAND") == "1")) else []),
            *(["--cfg", "fogona_fp_rpmb"] if target=="fogona" and name == "storage" and fingerprint_backend else []),
            *(["--cfg", "fp_service"] if name == "display" and fingerprint_backend is not None else []),
            *(["--cfg", "fogona_gpu"] if gpu_backend is not None and name == "display" else []),
            *(["--cfg", "sha2_instructions"] if target=="fogona" and name == "open" else []),
            *(["--cfg", "motion_slow"] if name == "open" and env_snapshot.get("VIOLET_MOTION_SLOW") == "1" else []),
            *(["--cfg", "qemu_board"] if target=="qemu" and name in ("open", "display") else []),
            *(["--cfg", "qemu_vaud"] if target == "qemu" and arch == "aarch64" and name == "audio" else []),
            *(["--cfg", "wide_sockets"] if target == "moto" and name == "net" and arch == "aarch64" else []),
            *(["--cfg", "fogona_wide_sockets"] if target == "fogona" and name == "net" and arch == "aarch64" else []),
            *(["--cfg", "display_overlay"] if target == "moto" and name == "display" and arch == "aarch64"
              and env_snapshot.get("VIOLET_DISPLAY_OVERLAY") != "0" else []),
            *(["--cfg", "sentinel_fault"] if name == "open" and env_snapshot.get("VIOLET_SENTINEL_FAULT") == "1" else []),
            *(["--cfg", "device_root_key"] if name == "sentinel" and target != "moto" else []),
            # A test image (targets/moto-g-play-2024/build.py `usb_test_defines`): the cable
            # may hold the power key and make a game's next draw fail.
            *(["--cfg", "cable_key"] if usb_test and name == "open" else []),
            *(["--cfg", "gpu_fault_test"] if usb_test and governor and name == "gpu" else []),
            *(["--cfg", "open_fault_probe"] if name == "open" and env_snapshot.get("VIOLET_TEST_FAULT") == "1"
              and env_snapshot.get("VIOLET_RELEASE") != "1" else []),
            *(["--cfg", "net_fault_probe"] if name in ("open", "net") and target == "qemu" and arch == "aarch64"
              and env_snapshot.get("VIOLET_RELEASE") != "1" else []),
            *(["--cfg", "bt_fault_probe"] if name in ("open", "bluetooth") and target == "qemu" and arch == "aarch64"
              and env_snapshot.get("VIOLET_RELEASE") != "1" else []),
            *(["--cfg", "bt_service"] if name == "display" and arch == "aarch64" else []),
            # The Mac emulator's frame doorbell (docs/design/doorbell-frame-signaling.md):
            # QEMU virt's second PL011, armed at boot by the host's parameter word.
            *(["--cfg", "frame_doorbell"] if target == "qemu" and arch == "aarch64" and name == "display" else []),
            *(["--cfg", "files_fault_probe"] if name in ("open", "files") and target == "qemu" and arch == "aarch64"
              and env_snapshot.get("VIOLET_RELEASE") != "1" else []),
            *(["--cfg", "boot_trace", "--cfg", "package_catalog"] if target == "moto" and name == "storage" else []),
            *(["--cfg", "large_catalog"] if target == "qemu" and name == "storage" else []),
            *(["--cfg", "large_slices"] if target == "qemu" and arch == "aarch64" and name == "procmgr" else []),
            # Runtime-overhead measurement images (docs/open-runtime-instances.md):
            # several Open Runtimes at once, with a phone's pool.
            *(["--cfg", "measure_rt"] if measure_rt and name in ("open", "procmgr", "files", "net", "sentinel") else []),
            *(["--cfg", "measure_" + measure_profile] if measure_rt and measure_profile and name in ("open", "procmgr", "files") else []),
            *(["--cfg", "measure_slots32"] if measure_rt and env_snapshot.get("VIOLET_MEASURE_SLOTS") == "32" and name in ("open", "procmgr") else []),
            *(["--cfg", "disk_root_key"] if target == "moto" and name == "storage" else []),
            *(["--cfg", "slot_mark"] if target == "moto" and name == "storage" and arch == "aarch64" else []),
            *(["--cfg", "emmc_dma"] if target == "moto" and name == "storage" and arch == "aarch64" else []),
            *(["--cfg", "disk_reports_aes"] if target in ("moto", "fogona") and name == "storage" and arch == "aarch64" else []),
            *rust_remap,
            f"--emit=dep-info={dep_file},link",
            crate,
            "-o",
            lib,
        ]
        # The Open Runtime is built small, and for memory in which an access across a boundary faults:
        # a store of four pixels becomes four of one. Its loops over pixels work on ordinary memory
        # only and are compiled for speed (runtime/open/pixels.rs says more).
        pixels = pixels_dep = None
        pixels_cmd = []
        if name == "open" and arch == "aarch64":
            pixels, pixels_dep, pixels_crate = dest / "open-pixels.o", dest / "open-pixels.d", dest / "open-pixels.rs"
            pixels_text = f"#![no_std]\n#[path={json.dumps(cas.rel_module_path(repo / 'runtime/open/pixels.rs', dest, repo_res))}] pub mod pixels;\n"
            if not pixels_crate.is_file() or pixels_crate.read_text() != pixels_text:
                pixels_crate.write_text(pixels_text)
            pixels_cmd = [
                rustc, "--edition=2021", "--crate-type=lib", "--target=" + violet_arch.rust_target(), "-Cpanic=abort",
                "-Copt-level=3", "-Ccodegen-units=1", "-Ctarget-feature=-strict-align", "--cfg", "pixels_alone", *rust_remap,
                f"--emit=dep-info={pixels_dep},obj={pixels}", pixels_crate,
            ]
        fogona_radio = bool(radio_objects) and name == "radio"
        moto_radio = (target == "moto" and name == "radio") or fogona_radio
        version = int(test_versions.get(name, item.get("version", 1)))
        abi = radio_abi(5 if fogona_radio else 4, arch) if moto_radio else package_abi(item["id"], arch, target)
        if target == "moto" and name == "touch":
            abi = touch_assets_abi(arch)
        extra_hashes = []
        if target == "moto" and name == "touch":
            extra_hashes.append(cas.sha256_file(out / "touch-assets.bin"))
        extra_hashes.extend(cas.sha256_file(o) for o in (radio_objects if name == "radio" else ()) )
        extra_hashes.extend(cas.sha256_file(o) for o in (fingerprint_objects if name == "fingerprint" else ()))
        extra_hashes.extend(cas.sha256_file(v) for v in modules.values())
        if name == "open" and env_snapshot.get("VIOLET_CHATGPT_TRIAL") == "1":
            extra_hashes.extend(["chatgpt-trial", env_snapshot.get("VIOLET_AUTH_BROWSER_SHA256", "")])
        if name == "open" and pixels_cmd:
            extra_hashes.append(cas.sha256_file(repo / "runtime/open/pixels.rs"))
            extra_hashes.append(hashlib.sha256(json.dumps([_norm_tok(x) for x in pixels_cmd if not str(x).startswith("--emit=")]).encode()).hexdigest())
        if name == "open" or (play and name == "gpu"):
            bear_tar = repo / "build/sel4/downloads/bearssl-0.6.tar.gz"
            if bear_tar.is_file():
                extra_hashes.append(cas.sha256_file(bear_tar))
        elif name in ("bluetooth", "radio"):
            bear_tar = repo / "build/sel4/downloads/bearssl-0.6.tar.gz"
            if bear_tar.is_file():
                extra_hashes.append(cas.sha256_file(bear_tar))
        if play and name == "gpu":
            # These linked inputs are not Rust module dependencies. Pin them
            # before a component CAS hit, alongside the generated public key.
            extra_hashes.extend(cas.sha256_file(repo / p) for p in (
                "system/package-manager/verify_crypto.c", "services/radio/build_tls.py",
            ))
        link_script_text = (
            ld_text.replace(".bss (NOLOAD)", ". = 0x02800000; .bss (NOLOAD)")
            + f'\nASSERT(SIZEOF(.bss) <= {(0x100000 if fogona_radio else 0x30000):#x}, "Radio private RAM exceeded")\n'
        ) if moto_radio else ld_text
        pub_hex = package_signer.keys[package_signer.key_id].hex()
        fold_identical = arch == "aarch64" and (target != "qemu" or name == "open")
        comp_digest = hashlib.sha256(json.dumps({
            "v": 5,
            "name": name,
            "id": item["id"],
            "title": item.get("title", ""),
            "abi": abi,
            "version": version,
            "target": target,
            "arch": arch,
            "pub": pub_hex,
            "key_id": package_signer.key_id,
            "sign_cmd": package_signer.command or "",
            "rustc_ver": rustc_ver,
            "cc_ver": cc_ver,
            "ld_ver": ld_ver,
            "fold_identical": fold_identical,
            "flags": [_norm_tok(x) for x in rustc_cmd if not str(x).startswith("--emit=dep-info=")],
            "common": [_norm_tok(x) for x in common_mapped + incs],
            "library": [_norm_tok(x) for x in library],
            "crate": crate_norm,
            "ld": link_script_text,
            "env": env_kv,
            "transport": transport_hash,
            "objs": obj_hashes,
            "extra": extra_hashes,
        }, sort_keys=True).encode()).hexdigest()[:20]

        comp_cas = cas.cas_dir(repo_res, "components", f"{name}-{comp_digest}")
        meta_path = comp_cas / "manifest.json"
        cas_a, cas_elf, cas_vpk = comp_cas / f"{name}.a", comp_cas / f"{name}.elf", comp_cas / f"{name}.vpk"

        linked_epoch = build_epoch if name == "open" else None

        def _compiled():
            """The manifest of a kept build whose compiled Rust (`cas_a`) is still current, or None."""
            if not (meta_path.is_file() and cas_a.is_file()):
                return None
            meta = json.loads(meta_path.read_text())
            if not cas.verify_env(meta["env"], env_snapshot) or not cas.verify_closure(meta["deps"], repo_res, out_res):
                return None
            return meta if cas.sha256_file(cas_a) == meta["a"] else None

        def _hit():
            meta = _compiled()
            if meta is None or meta["epoch"] != linked_epoch or not (cas_elf.is_file() and cas_vpk.is_file()):
                return False
            if (cas.sha256_file(cas_elf) != meta["elf"]
                    or cas.sha256_file(cas_vpk) != meta["vpk"]):
                return False
            for src_p, dst_p, expected_h in ((cas_a, lib, meta["a"]), (cas_elf, elf, meta["elf"]), (cas_vpk, vpk, meta["vpk"])):
                if not dst_p.is_file() or cas.sha256_file(dst_p) != expected_h:
                    cas.apfs_clone_file(src_p, dst_p)
            return True

        # (the Open Runtime's kept files are replaced at a new epoch: read under the lock only)
        if linked_epoch is None and _hit():
            return name

        with cas.cas_lock(comp_cas / ".lock"):
            if _hit():
                return name
            kept = _compiled() if linked_epoch is not None else None
            if kept is not None:
                cas.apfs_clone_file(cas_a, lib)
                dep_paths, env_deps = [], {}
            else:
                run(rustc_cmd, env=env_snapshot)
                dep_paths = list(cas.parse_dep_info(dep_file))
                env_deps = cas.parse_env_deps(dep_file)
            tls_objects = []
            if name == "open":
                shim = dest / "open-sel4.o"
                shim_d = dest / "open-sel4.d"
                run([*common_mapped, *incs, "-DNDEBUG", f"-DVIOLET_BUILD_EPOCH={build_epoch}ull", "-std=gnu11", "-I", platform_include, "-MMD", "-MF", shim_d, "-c", repo / "runtime/open/sel4.c", "-o", shim], env=env_snapshot)
                dep_paths.extend(cas.parse_dep_info(shim_d))
                tls_objects.append(shim)
                if pixels_cmd:
                    run(pixels_cmd, env=env_snapshot)
                    dep_paths.extend(cas.parse_dep_info(pixels_dep))
                    env_deps.update(cas.parse_env_deps(pixels_dep))
                    tls_objects.append(pixels)
                sys.path.insert(0, str(repo / "services/radio"))
                from build_tls import build as build_crypto
                bearssl = build_crypto(repo, out, library)[1]
                crypto = dest / "sentinel-crypto.o"
                crypto_d = dest / "sentinel-crypto.d"
                run([*library, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                     "-MMD", "-MF", crypto_d, "-c", repo / "services/sentinel/crypto.c", "-o", crypto], env=env_snapshot)
                dep_paths.extend(cas.parse_dep_info(crypto_d))
                bt_crypto = dest / "bluetooth-crypto.o"
                bt_d = dest / "bluetooth-crypto.d"
                run([*library, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                     "-MMD", "-MF", bt_d, "-c", repo / "services/bluetooth/crypto.c", "-o", bt_crypto], env=env_snapshot)
                dep_paths.extend(cas.parse_dep_info(bt_d))
                tls_objects += [crypto, bt_crypto, bearssl]
            if play and name == "gpu":
                sys.path.insert(0, str(repo / "services/radio"))
                from build_tls import build as build_crypto
                bearssl = build_crypto(repo, out, library)[1]
                crypto = dest / "shader-verify-crypto.o"
                crypto_d = dest / "shader-verify-crypto.d"
                run([*library, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                     "-MMD", "-MF", crypto_d, "-c", repo / "system/package-manager/verify_crypto.c", "-o", crypto], env=env_snapshot)
                dep_paths.extend(cas.parse_dep_info(crypto_d))
                tls_objects += [crypto, bearssl]
            if name == "bluetooth":
                sys.path.insert(0, str(repo / "services/radio"))
                from build_tls import build as build_crypto
                bearssl = build_crypto(repo, out, library)[1]
                bt_crypto = dest / "bluetooth-service-crypto.o"
                bt_d = dest / "bluetooth-service-crypto.d"
                run([*library, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                     "-MMD", "-MF", bt_d, "-c", repo / "services/bluetooth/crypto.c", "-o", bt_crypto], env=env_snapshot)
                dep_paths.extend(cas.parse_dep_info(bt_d))
                tls_objects += [bt_crypto, bearssl]
            if name == "procmgr":
                shim = dest / "procmgr-sel4.o"
                shim_d = dest / "procmgr-sel4.d"
                run([*common_mapped, *incs, "-DNDEBUG", "-std=gnu11", "-I", platform_include, "-MMD", "-MF", shim_d, "-c", repo / "system/procmgr/sel4.c", "-o", shim], env=env_snapshot)
                dep_paths.extend(cas.parse_dep_info(shim_d))
                tls_objects.append(shim)
            if name == "radio" and target == "qemu" and radio_backend is None:
                sys.path.insert(0, str(repo / "services/radio"))
                from build_tls import build
                tls_objects = build(repo, out, library)
                platform_tls = dest / "tls-platform.o"
                pt_d = dest / "tls-platform.d"
                run([*common_mapped, "-I", repo / "services/radio/freestanding", "-MMD", "-MF", pt_d, "-c",
                     board / "tls_platform.c", "-o", platform_tls], env=env_snapshot)
                dep_paths.extend(cas.parse_dep_info(pt_d))
                tls_objects.append(platform_tls)
            if name == "radio" and target == "moto":
                sys.path.insert(0, str(board))
                from build_supplicant import objects as supplicant_objects
                from build_ip import objects as ip_objects
                sys.path.insert(0, str(repo / "services/radio"))
                from build_tls import build
                tls_objects.extend(supplicant_objects(repo, out, library))
                tls_objects.extend(ip_objects(repo, out, [*library, "-DVIOLET_WIDE_SOCKETS"] if arch == "aarch64" else library))
                tls_objects.extend(build(repo, out, library))
                eap_tls = dest / "eap-tls.o"
                run([*library, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                     "-c", board / "eap_tls_bearssl.c", "-o", eap_tls], env=env_snapshot)
                tls_objects.append(eap_tls)
            if name == "radio":
                tls_objects.extend(radio_objects)
            if name == "fingerprint":
                tls_objects.extend(fingerprint_objects)
            link_script = script
            if moto_radio:
                link_script = dest / "radio.ld"
                if not link_script.is_file() or link_script.read_text() != link_script_text:
                    link_script.write_text(link_script_text)
            run([
                ld_path,
                "--gc-sections",
                *(["--icf=all"] if fold_identical else []),
                *link_flags(arch),
                "-T",
                link_script,
                "--start-group",
                transport,
                *objects,
                *tls_objects,
                lib,
                "--end-group",
                "-o",
                elf,
            ], env=env_snapshot)
            if name == "gpu" and arch == "aarch64" and page_frames(elf.read_bytes()):
                raise SystemExit(f"gpu: a function's frame takes a page or more of its two-page stack: {page_frames(elf.read_bytes())}")
            # The services with C that keeps arrays on its stack (runtime/stack_guard.h).
            if arch == "aarch64" and tls_objects and name in ("radio", "bluetooth", "open") and not violet_arch.guarded_calls(elf.read_bytes()):
                raise SystemExit(f"{name}: none of its C checks its stack: an object was built without violet_arch.service_c")
            code_size, image = package_image(elf.read_bytes(), 0x02800000 if moto_radio else None)
            word = code_word(code_size)
            if "entry" in item:
                image += b"APP1" + item["title"].encode("ascii").ljust(16, b"\0")
                if len(image) > 65512:
                    raise ValueError("application exceeds 64 KiB package slot")
            elif target == "moto" and name == "touch":
                image += hashlib.sha256((out / "touch-assets.bin").read_bytes()).digest()
            window = package_window(item["id"])
            if len(image) > window:
                raise SystemExit(f"{name}: {len(image):#x} bytes, over its {window:#x}-byte package window")
            if "entry" not in item and not (target == "moto" and name == "touch"):
                image, word = trim_zeros(image, code_size)
            header = struct.pack(
                "<4s5I",
                b"VPK2",
                abi,
                item["id"],
                word,
                len(image),
                binascii.crc32(image),
            )
            vpk.write_bytes(package_signer.sign(header + image, version))
            # (relinked: the C files' dependencies are in the kept closure too, just checked)
            closure = kept["deps"] if kept is not None else cas.encode_closure(dep_paths, repo_res, out_res)
            if closure is not None and not package_signer.command:
                cas.apfs_clone_file(lib, cas_a)
                cas.apfs_clone_file(elf, cas_elf)
                cas.apfs_clone_file(vpk, cas_vpk)
                tmp_m = meta_path.with_name(f".manifest.{os.getpid()}.tmp")
                tmp_m.write_text(json.dumps({
                    "a": cas.sha256_file(cas_a),
                    "elf": cas.sha256_file(cas_elf),
                    "vpk": cas.sha256_file(cas_vpk),
                    "deps": closure,
                    # A path's contents are in the key (env_kv ":sha"); its place may differ.
                    "env": kept["env"] if kept is not None else {k: v for k, v in env_deps.items() if k + ":sha" not in env_kv},
                    "epoch": linked_epoch,
                }))
                os.replace(tmp_m, meta_path)
            return name

    from concurrent.futures import ThreadPoolExecutor
    selected_items = [
        item for item in sorted(manifest, key=lambda item: item["name"] != "open")
        if not only or item["name"] == only
    ]
    with ThreadPoolExecutor(min(len(selected_items) or 1, os.cpu_count() or 1)) as pool:
        list(pool.map(_build_component, selected_items))
    if retain_symbols:
        for item in selected_items:
            name = item["name"]
            symbols.archive_component(dest / (name + ".elf"), dest / (name + ".vpk"),
                                             target, arch, root=symbols.archive_root())
    if only:
        return
    from package_format import factory_limit, pack

    w4_layout = os.environ.get("VIOLET_W4_LAYOUT", "0")
    if w4_layout not in ("0", "1"):
        raise SystemExit("VIOLET_W4_LAYOUT must be 0 or 1")
    if w4_layout == "1" and (not play or target != "fogona" or env_snapshot.get("VIOLET_RELEASE") != "0"):
        raise SystemExit("W4 layout requires a private Fogona Vulkan development image")
    (out / "catalog.bin").write_bytes(
        pack([(dest / (n + ".vpk")).read_bytes() for n in names], limit=factory_limit(target, arch), arch=arch)
    )
    if retain_symbols:
        services = {item["name"]: {"id": item["id"], "vpk": symbols.digest(dest / (item["name"] + ".vpk"))}
                    for item in selected_items}
        (out / "catalog.symbols.json").write_text(json.dumps({
            "sha256": symbols.digest(out / "catalog.bin"), "services": services}, sort_keys=True))
