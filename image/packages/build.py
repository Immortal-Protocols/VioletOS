"""Link each guest component at its private virtual base, with a versioned package header."""

import binascii
import os
import json
from pathlib import Path
import re
import struct
import subprocess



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
    "unsafe{core::arch::asm!(\"udf #1\",options(noreturn))}}\n"
)

# A process manager panic (an allocation failure included) records the
# return addresses on its stack before its fault (system/procmgr/process.rs
# `panicked`); the supervisor keeps them as the last fault, which
# `moto-debug` prints. A message would cost kilobytes of the catalog's window.
PROCMGR_PANIC = "#[panic_handler] fn panic(_: &core::panic::PanicInfo)->!{process::panicked()}\n"

def companion_key(repo, dest):
    """The iPhone companion's Shield-signing public key, pinned into the image.

    On a real pairing this is the Secure Enclave key's public half. For the
    emulator the Mac makes a P-256 key once (build/shield/companion-signing.pem)
    and hands the private half to the companion in the iOS Simulator, which has
    no Secure Enclave. Only the public key enters the image.
    """
    key = Path(os.environ.get("VIOLET_SHIELD_KEY", repo / "build/shield/companion-signing.pem"))
    if not key.exists():
        key.parent.mkdir(parents=True, exist_ok=True)
        tmp = key.with_suffix(".new")
        subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", tmp], check=True)
        tmp.chmod(0o600)
        tmp.replace(key)
    public = subprocess.check_output(["openssl", "ec", "-in", key, "-pubout", "-outform", "DER",
                                      "-conv_form", "uncompressed"], stderr=subprocess.DEVNULL)
    prefix = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")
    if len(public) != len(prefix) + 65 or not public.startswith(prefix + b"\x04"):
        raise SystemExit(f"{key} is not a P-256 key")
    out = dest / "companion_key.rs"
    out.write_text("pub const COMPANION_KEY: [u8; 65] = [" + ",".join(map(str, public[len(prefix):])) + "];\n")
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


def components(repo, out, cc, common, incs, rustc, objects, only=None, selected=None, storage_backend=None, target="qemu", touch_backend=None, power_backend=None, radio_backend=None, radio_objects=(), audio_backend=None, camera_backend=None, fingerprint_backend=None, fingerprint_objects=(), gpu_backend=None):
    from package_format import package_abi, radio_abi
    # The architecture comes from VIOLET_ARCH (violet_arch.py): aarch32 unless set.
    # It decides the Rust target, the link, and the architecture recorded in
    # every package's ABI word (package_format.ARCH_ABI); `common` and `incs`
    # (the C flags and libsel4 headers) come from the caller for the same one.
    import violet_arch
    violet_arch.require_components()
    arch = violet_arch.selected()

    platform_include = repo / "platform/sel4/include"
    dest = out / "packages"
    dest.mkdir(exist_ok=True)

    def run(args):
        subprocess.run(args, check=True, cwd=out)

    glyphs = (repo / "src/glyphs.h").read_text()
    alphabet = re.search(r'alphabet\[\] = "([^"]+)"', glyphs)[1]
    rows = re.findall(r"\{([\d, ]+)\}", glyphs)
    (out / "glyphs.rs").write_text(
        'const ALPHABET:&[u8]=b"'
        + alphabet
        + '";\nconst GLYPHS:&[[u8;5]]=&['
        + ",".join("[" + row + "]" for row in rows)
        + "];"
    )
    import os

    os.environ["VIOLET_GLYPHS_RS"] = str(out / "glyphs.rs")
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
    script.write_text(component_script(arch))
    transport = dest / "transport.o"
    run(
        common
        + incs
        + ["-DNDEBUG", "-I", platform_include, "-c", repo / "runtime/transport.c", "-o", transport]
    )
    manifest = json.loads((repo / "image/catalog/components.json").read_text())
    from sign import config as signing_config

    # Preserve the signing domain of existing Fogona development images.
    package_signer = signing_config(repo, "qemu" if target == "fogona" else target)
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
    if selected is not None:
        manifest = [item for item in manifest if item["name"] in selected]
    # Components a measurement image leaves out to make room in QEMU's 1 MiB
    # catalog (tools/loop_bench.py: Camera, which QEMU has no camera for).
    left_out = {n for n in os.environ.get("VIOLET_CATALOG_SKIP", "").split(",") if n}
    manifest = [item for item in manifest if item["name"] not in left_out]
    names = [item["name"] for item in manifest]
    external = os.environ.get("VIOLET_APP_DIR") if selected is None else None
    if external:
        folder = Path(external).resolve()
        entry = json.loads((folder / "app.json").read_text())
        if not 11 <= entry["id"] <= 14 or not re.fullmatch(
            r"[A-Z0-9 -]{1,16}", entry["title"]
        ):
            raise ValueError(
                "app ID must be 11–14 and title must fit 16 display characters"
            )
        name = f"app-{entry['id']}"
        entry["name"] = name
        entry["entry"] = folder / "process.rs"
        scripts[name] = entry["entry"]
        manifest.append(entry)
        names.append(name)
        only = name
    if only is not None and only not in [*names, "package_manager"]:
        raise ValueError(f"Unknown component: {only}")
    # Open apps' wall clock starts at the source's commit time (no RTC driver yet).
    if "VIOLET_BUILD_EPOCH" not in os.environ:
        stamp = subprocess.run(["git", "log", "-1", "--format=%ct"], cwd=repo, capture_output=True, text=True).stdout.strip()
        os.environ["VIOLET_BUILD_EPOCH"] = os.environ.get("SOURCE_DATE_EPOCH", stamp or "1795000000")
    # Package manager is always loaded from the factory recovery image.
    manifest.append({"id": 9, "name": "package_manager"})
    scripts["package_manager"] = repo / "system/package-manager/process.rs"
    # The components' rustc runs are independent: they run in parallel, the
    # Open Runtime (the longest, fat LTO) first, and each package is linked
    # and signed below in turn once its library is built (CI has three cores).
    from concurrent.futures import ThreadPoolExecutor
    pool = ThreadPoolExecutor(os.cpu_count() or 1)
    compiles = []
    for item in sorted(manifest, key=lambda item: item["name"] != "open"):
        name = item["name"]
        if only and name != only:
            continue
        modules = {"protocol": repo / "runtime/protocol.rs"}
        if name == "power":
            modules["power_backend"] = power_backend or board / "power.rs"
        if name == "audio":
            modules["audio_backend"] = audio_backend or board / "audio.rs"
        if name == "camera":
            modules["camera_backend"] = camera_backend or board / "camera.rs"
            if target == "moto":
                import sys

                sys.path.insert(0, str(repo / "tools"))
                from sensor_tables import generate

                generate(dest / "sensor_tables.rs", repo / "build/downloads")
                modules["sensor_tables"] = dest / "sensor_tables.rs"
        if name == "fingerprint":
            modules["fingerprint_backend"] = fingerprint_backend
        if name == "gpu":
            modules["gpu_backend"] = gpu_backend
        if name in scripts:
            modules["process"] = scripts[name]
        if name == "launcher" or "entry" in item:
            modules.update(
                sdk=repo / "runtime/sdk.rs", drawing=repo / "apps/drawing.rs"
            )
        if name == "open":
            modules["companion_key"] = companion_key(repo, dest)
        if name == "sentinel" and target == "moto":
            modules["sentinel_key"] = sentinel_key(repo, dest)
        body = "process::run()"
        if name == "runtime":
            modules["lanes"] = repo / "runtime/lanes.rs"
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
                # The trait VioletFS (and the cipher under it) sit on: /data.
                blockdev=repo / "services/storage/blockdev.rs",
            )
            body = "storage::storage_task()"
        crate = dest / (name + ".rs")
        # The Open Runtime keeps its tables on a heap.
        prelude = "extern crate alloc;\n" if name in ("open", "sentinel", "procmgr", "net", "bluetooth", "files") else ""
        crate.write_text(
            "#![no_std]\n#![allow(dead_code)]\n" + prelude
            + "".join(
                f"#[path={json.dumps(str(v))}] mod {k};\n" for k, v in modules.items()
            )
            + (OPEN_PANIC if name == "open" else PROCMGR_PANIC if name == "procmgr" else '#[panic_handler] fn panic(_: &core::panic::PanicInfo)->!{unsafe{core::arch::asm!("udf #1",options(noreturn))}}\n')
            + '#[no_mangle] pub extern "C" fn component_main(identity:u32){let _=identity;'
            + body
            + "}\n"
        )
        lib = dest / (name + ".a")
        compiles.append((item, lib, pool.submit(run,
            [
                rustc,
                "--edition=2021",
                "--crate-type=staticlib",
                "--target=" + violet_arch.rust_target(),
                "-Cpanic=abort",
                # The Open Runtime has a 0x80000-byte window. On the 64-bit Moto
                # every package is size-optimized so the catalog fits its
                # 0x170000-byte boot window.
                # The Open Runtime serves every app's calls on one thread: on the
                # 64-bit images (QEMU's catalog has the handset's room, and the
                # handset's panel firmware is outside its catalog) it is built
                # for speed (opt-level=s; tools/loop_bench.py measures it).
                "-Copt-level=s" if name == "open" and arch == "aarch64" and target in ("qemu", "moto") else
                # On fogona the drivers that wait on a bus are too (the fingerprint sensor, the
                # power chip, the touch controller): with the screen's timing and multi-touch the
                # catalog passed its window (December 3, 2026). Display and audio stay at s.
                "-Copt-level=z" if name in ("open", "sentinel", "procmgr", "net", "bluetooth", "files")
                or (arch == "aarch64" and target == "moto")
                or (arch == "aarch32" and name in ("display", "storage", "radio", "audio", "touch", "power", "camera", "launcher"))
                or (target == "fogona" and name in ("fingerprint", "power", "touch", "storage", "radio", "display", "camera", "audio")) else "-Copt-level=s",
                # The Open Runtime is also optimised together with core and
                # alloc (fat LTO): their unused generic code goes, which keeps
                # the handset catalog inside its 1 MiB banks.
                # On AArch64 every package is: the handset's catalog holds the
                # Bluetooth service and the file bridge beside everything else
                # within its fixed 1.4375 MiB (package_format.HANDSET_LIMIT),
                # and LTO takes 4 to 12 KiB from nine of its drivers (56 KiB in all).
                # AArch32's packages stay as they were.
                *(["-Clto=fat"] if name in ("open", "sentinel", "procmgr", "net", "bluetooth", "files")
                  or arch == "aarch64" else []),
                *(["--cfg", "preserve_plain_volume"] if name == "storage" and target == "fogona" else []),
                # The file bridge runs data.rs as /data's holder (services/files).
                *(["--cfg", "files_bridge"] if name == "files" else []),
                # The Open Runtime's CSpace is its own small one (pages.rs
                # RUNTIME_CNODE_BITS); the process manager's holds the pool.
                *(["--cfg", "open_runtime"] if name == "open" else []),
                # The serve loop's meter (runtime/open/meter.rs): tools/loop_bench.py's images only.
                *(["--cfg", "loop_meter"] if name == "open" and os.environ.get("VIOLET_LOOP_METER") == "1" else []),
                # The process manager counts its heap's free bytes (heap.rs
                # FREE, sys.rs `heap_low`); no other component pays for it.
                *(["--cfg", "heap_free"] if name == "procmgr" else []),
                # On AArch32 the Open Runtime, the process manager, the
                # Sentinel and Runtime are Thumb-2 (a quarter smaller): the
                # 32-bit handset's catalog has to hold the process manager
                # within its 1.25 MiB beside everything it held before.
                *(["-Ctarget-feature=+thumb-mode"] if name in ("open", "procmgr", "sentinel", "runtime", "display") and arch == "aarch32" else []),
                # One codegen unit: smaller code.
                "-Ccodegen-units=1",
                *(["--cfg", "daily_audio", "--cfg", "fogona_speaker"] if audio_backend and name == "power" else []),
                *(["--cfg", "fogona_dsp_protect"] if audio_backend and target == "fogona" and name == "audio" else []),
                *(["--cfg", "fogona_slot_health"] if target == "fogona" and name == "storage" else []),
                *(["--cfg", "fogona_power"] if target == "fogona" and name == "power" else []),
                *(["--cfg", "fogona_usb_status"] if target == "fogona" and name == "open" else []),
                *(["--cfg", "fogona_wlan"] if radio_objects and name in ("radio", "launcher") else []),
                *(["--cfg", "moto_touch_assets"] if target == "moto" and name == "touch" else []),
                *(["--cfg", "moto_board"] if target=="moto" and name in ("power", "open", "launcher", "display", "procmgr", "files", "storage") else []),
                *(["--cfg", "fogona_board"] if target=="fogona" and name in ("open", "procmgr", "files", "storage", "display") else []),
                # The Moto G Play 2024's screen timing. By default the panel's beam (Faceplate round
                # four, targets/moto-g-play-2024/intf_beam.rs): one scanout buffer, the Open Runtime
                # holding presents for the scan line and Display writing behind it, from MDSS
                # INTF_1's line counter (the supervisor turns it on and maps its page). With
                # VIOLET_FOGONA_FLIP=1 the page flips of PR 148 instead: two scanout buffers and the
                # zero-copy layer flipped on the panel's VSync (services/display/process.rs). On the
                # phone (December 3, 2026) the beam ran the opens and closes at 16.5 ms a frame, none
                # over 17.3 ms; the flips at 17-18 ms with frames of 30 ms, to be tuned.
                *(["--cfg", "fogona_beam"] if target == "fogona" and name in ("open", "display")
                  and os.environ.get("VIOLET_FOGONA_FLIP") != "1" else []),
                # The app's own pixels reach the top of the glass and Display prints the band over
                # them (system/compositor/server.rs `over_app`): the handset, and the emulator when
                # it is to look like the handset (tools/sim.py sets VIOLET_PHONE_BAND=1).
                *(["--cfg", "band_over_app"] if name in ("open", "display") and (target == "fogona" or (target == "qemu" and os.environ.get("VIOLET_PHONE_BAND") == "1")) else []),
                *(["--cfg", "fogona_fp_rpmb"] if target=="fogona" and name == "storage" and fingerprint_backend else []),
                *(["--cfg", "fogona_gpu"] if gpu_backend is not None and name == "display" else []),
                # The SM6225's cores have the ARMv8 SHA-256 instructions: the
                # runtime checks installed bundles' chunks with them
                # (runtime/open/bundle.rs chunk_digest).
                *(["--cfg", "sha2_instructions"] if target=="fogona" and name == "open" else []),
                # QEMU's Mac install window (runtime/open/mod.rs usb_installs):
                # 0x09500000 is a socket page on the Moto G Play 2024.
                *(["--cfg", "qemu_board"] if target=="qemu" and name == "open" else []),
                # The AArch64 handsets' wider socket rings (runtime/open/net.rs,
                # Radio's VIOLET_WIDE_SOCKETS, the supervisor's mapping).
                *(["--cfg", "wide_sockets"] if target in ("moto", "fogona") and name == "net" and arch == "aarch64" else []),
                # The AArch64 handset: Display shows the Open Runtime's surfaces
                # as a DISP_OVL0 layer instead of copying them (system/compositor/
                # planes.rs), with the supervisor confining the display engine's
                # reads with the M4U and mapping DISP_OVL0 writable (the same
                # variable, targets/moto-g-pure/build64.py). VIOLET_DISPLAY_OVERLAY=0
                # builds the copy instead.
                *(["--cfg", "display_overlay"] if target == "moto" and name == "display" and arch == "aarch64"
                  and os.environ.get("VIOLET_DISPLAY_OVERLAY") != "0" else []),
                # Test images only: the Open Runtime damages its own requests about
                # paths ending in "sentinel-fault-probe" (runtime/open/policy.rs).
                *(["--cfg", "sentinel_fault"] if name == "open" and os.environ.get("VIOLET_SENTINEL_FAULT") == "1" else []),
                # QEMU: the Sentinel's sealing key comes from the device root key page.
                *(["--cfg", "device_root_key"] if name == "sentinel" and target != "moto" else []),
                # Test images only: a system call that makes the Open Runtime fault, to
                # show the fault ends one app (runtime/open/contain.rs). Never in a release.
                *(["--cfg", "open_fault_probe"] if name == "open" and os.environ.get("VIOLET_TEST_FAULT") == "1"
                  and os.environ.get("VIOLET_RELEASE") != "1" else []),
                # Emulator test images only, never the handset nor a release: the
                # Open Runtime makes the network bridge fault once at boot, to show
                # the supervisor restarts it alone (services/net/process.rs).
                *(["--cfg", "net_fault_probe"] if name in ("open", "net") and target == "qemu" and arch == "aarch64"
                  and os.environ.get("VIOLET_RELEASE") != "1" else []),
                # The same for the Bluetooth service (services/bluetooth/process.rs).
                *(["--cfg", "bt_fault_probe"] if name in ("open", "bluetooth") and target == "qemu" and arch == "aarch64"
                  and os.environ.get("VIOLET_RELEASE") != "1" else []),
                # AArch64: the Bluetooth service asks Display for the pairing
                # prompt itself, and Display takes none from the Open Runtime
                # (system/compositor/server.rs `pair_by`).
                *(["--cfg", "bt_service"] if name == "display" and arch == "aarch64" else []),
                # The same for the file bridge (services/files/process.rs):
                # once at boot, after /data is read.
                *(["--cfg", "files_fault_probe"] if name in ("open", "files") and target == "qemu" and arch == "aarch64"
                  and os.environ.get("VIOLET_RELEASE") != "1" else []),
                *(["--cfg", "boot_trace", "--cfg", "package_catalog"] if target == "moto" and name == "storage" else []),
                # 64-bit QEMU's catalog banks are the handset's size (catalog_volume.rs).
                *(["--cfg", "large_catalog"] if target == "qemu" and arch == "aarch64" and name == "storage" else []),
                # 64-bit QEMU's apps get 2 MiB kernel slices (process.rs APP_KERNEL_BITS).
                *(["--cfg", "large_slices"] if target == "qemu" and arch == "aarch64" and name == "procmgr" else []),
                # The handset has no root key from hardware: Storage keeps one on
                # the eMMC (services/storage/mount.rs disk_root). QEMU's comes
                # from the provisioning blob's page.
                *(["--cfg", "disk_root_key"] if target == "moto" and name == "storage" else []),
                # The AArch64 handset marks its running boot slot successful
                # (targets/moto-g-pure/emmc.rs mark_running_slot): only misc's
                # bootloader_control record, after the supervisor's health signal.
                *(["--cfg", "slot_mark"] if target == "moto" and name == "storage" and arch == "aarch64" else []),
                # Its eMMC runs go by the controller's DMA through the window the
                # supervisor maps (targets/moto-g-pure/emmc.rs `dma`).
                *(["--cfg", "emmc_dma"] if target == "moto" and name == "storage" and arch == "aarch64" else []),
                # The disk driver passes on whether the CPU has the AES
                # instructions (the loader reads ID_AA64ISAR0_EL1): the
                # AArch64 handsets' Storage.
                *(["--cfg", "disk_reports_aes"] if target in ("moto", "fogona") and name == "storage" and arch == "aarch64" else []),
                crate,
                "-o",
                lib,
            ]
        )))
    for item, lib, compiled in compiles:
        name = item["name"]
        compiled.result()
        tls_objects = []
        if name == "open":
            shim = dest / "open-sel4.o"
            run([*common, *incs, "-DNDEBUG", "-std=gnu11", "-I", platform_include, "-c", repo / "runtime/open/sel4.c", "-o", shim])
            tls_objects.append(shim)
            # The Sentinel verifies Shields with BearSSL's P-256, like the supervisor.
            import sys

            sys.path.insert(0, str(repo / "services/radio"))
            from build_tls import build as build_crypto

            bearssl = build_crypto(repo, out, common)[1]
            crypto = dest / "sentinel-crypto.o"
            run([*common, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                 "-c", repo / "services/sentinel/crypto.c", "-o", crypto])
            # The Bluetooth host's AES-128 and P-256 (services/bluetooth/crypto.c), the same BearSSL.
            bt_crypto = dest / "bluetooth-crypto.o"
            run([*common, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                 "-c", repo / "services/bluetooth/crypto.c", "-o", bt_crypto])
            tls_objects += [crypto, bt_crypto, bearssl]
        if name == "bluetooth":
            # The host's AES-128 and P-256 (services/bluetooth/crypto.c), on BearSSL.
            import sys

            sys.path.insert(0, str(repo / "services/radio"))
            from build_tls import build as build_crypto

            bearssl = build_crypto(repo, out, common)[1]
            bt_crypto = dest / "bluetooth-service-crypto.o"
            run([*common, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                 "-c", repo / "services/bluetooth/crypto.c", "-o", bt_crypto])
            tls_objects += [bt_crypto, bearssl]
        if name == "procmgr":
            shim = dest / "procmgr-sel4.o"
            run([*common, *incs, "-DNDEBUG", "-std=gnu11", "-I", platform_include, "-c", repo / "system/procmgr/sel4.c", "-o", shim])
            tls_objects.append(shim)
        if name == "radio" and target == "qemu" and radio_backend is None:
            import sys

            sys.path.insert(0, str(repo / "services/radio"))
            from build_tls import build

            tls_objects = build(repo, out, common)
            platform_tls = dest / "tls-platform.o"
            run([*common, "-I", repo / "services/radio/freestanding", "-c",
                 board / "tls_platform.c", "-o", platform_tls])
            tls_objects.append(platform_tls)
        if name == "radio" and target == "moto":
            import sys
            sys.path.insert(0, str(board))
            from build_supplicant import objects as supplicant_objects
            from build_ip import objects as ip_objects
            sys.path.insert(0, str(repo / "services/radio"))
            from build_tls import build
            tls_objects.extend(supplicant_objects(repo, out, common))
            tls_objects.extend(ip_objects(repo, out, [*common, "-DVIOLET_WIDE_SOCKETS"] if arch == "aarch64" else common))
            tls_objects.extend(build(repo, out, common))
            # 802.1X's TLS session (targets/moto-g-pure/join.rs), on the same BearSSL.
            eap_tls = dest / "eap-tls.o"
            run([*common, "-I", repo / "build/sel4/bearssl-0.6/inc", "-I", repo / "services/radio/freestanding",
                 "-c", board / "eap_tls_bearssl.c", "-o", eap_tls])
            tls_objects.append(eap_tls)
        fogona_radio = bool(radio_objects) and name == "radio"
        moto_radio = (target == "moto" and name == "radio") or fogona_radio
        if name == "radio":
            tls_objects.extend(radio_objects)
        if name == "fingerprint":
            tls_objects.extend(fingerprint_objects)
        link_script = script
        if moto_radio:
            # ABI 4 reserves 192 KiB for Ellis. Fogona's ABI 5 also holds its
            # firmware transport and station queues in 256 KiB of private RAM.
            link_script = dest / "radio.ld"
            private_bytes = 0x40000 if fogona_radio else 0x30000
            link_script.write_text(script.read_text().replace(".bss (NOLOAD)", ". = 0x02800000; .bss (NOLOAD)")
                                   + f'\nASSERT(SIZEOF(.bss) <= {private_bytes:#x}, "Radio private RAM exceeded")\n')
        elf = dest / (name + ".elf")
        run(
            [
                cc.with_name("ld.lld"),
                "--gc-sections",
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
            ]
        )
        code_size, image = package_image(elf.read_bytes(), 0x02800000 if moto_radio else None)
        if "entry" in item:
            image += b"APP1" + item["title"].encode("ascii").ljust(16, b"\0")
            if len(image) > 65512:
                raise ValueError("application exceeds 64 KiB package slot")
        # The supervisor rejects a package over its image window and boots
        # whatever older copy it has, so stop here instead.
        from package_format import package_window, touch_assets_abi
        abi = radio_abi(5 if fogona_radio else 4, arch) if moto_radio else package_abi(item["id"], arch)
        if target == "moto" and name == "touch":
            import hashlib
            image += hashlib.sha256((out / "touch-assets.bin").read_bytes()).digest()
            abi = touch_assets_abi(arch)
        window = package_window(item["id"])
        if len(image) > window:
            raise SystemExit(f"{name}: {len(image):#x} bytes, over its {window:#x}-byte package window")
        header = struct.pack(
            "<4s5I",
            b"VPK2",
            abi,
            item["id"],
            code_size,
            len(image),
            binascii.crc32(image),
        )
        # Every package carries a publisher signature over its header, image and
        # security version (sign.py); the supervisor runs nothing without one.
        (dest / (name + ".vpk")).write_bytes(package_signer.sign(header + image, int(test_versions.get(name, item.get("version", 1)))))
    pool.shutdown()
    if only:
        return
    from package_format import HANDSET_LIMIT, catalog_limit, pack

    # Fogona embeds the factory catalog in its 2 MiB root image. Its RAM
    # update windows still enforce their independent 1 MiB bounds.
    factory_limit = HANDSET_LIMIT if target == "fogona" else catalog_limit(target, arch)
    (out / "catalog.bin").write_bytes(
        pack([(dest / (n + ".vpk")).read_bytes() for n in names], limit=factory_limit, arch=arch)
    )
