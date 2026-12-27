"""Build the RAM-only Fogona WLAN diagnostic from the extracted RETUS tar."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile

HERE = Path(__file__).resolve().parent
MEMBERS = {
    "rfs_fsg_blob": ("modem_fsg", 89_000),
    "wlan_dsp_blob": ("wlanmdsp.mbn", 3_820_116),
    "wlan_board_blob": ("bdwlan_fogona_epa.bin", 26_328),
    "wlan_regdb_blob": ("regdb.bin", None),
}


def build(repo, firmware, out, station=False, wpa2=False):
    out.mkdir(parents=True, exist_ok=True)
    sys.path.insert(0, str(repo / "targets/moto-g-play-2024"))
    import modem_firmware
    from build import pack_boot_v4

    ndk = Path(os.environ.get("ANDROID_NDK_HOME", Path.home() / "Library/Android/sdk/ndk/28.2.13676358"))
    cc = next(ndk.glob("toolchains/llvm/prebuilt/*/bin/clang"), None)
    if cc is None:
        raise SystemExit("Set ANDROID_NDK_HOME to an installed Android NDK.")
    modem = out / "modem.bin"
    modem_firmware.pack(firmware, modem)
    payload = {"modem_blob": modem}
    with tarfile.open(firmware) as archive:
        for label, (name, size) in MEMBERS.items():
            member = archive.getmember(name)
            if not member.isfile() or (size is not None and member.size != size) or not 0 < member.size < 4 << 20:
                raise ValueError(f"Wrong size or file type for {name}.")
            target = out / name
            with archive.extractfile(member) as source:
                data = source.read()
            if name == "modem_fsg" and hashlib.sha256(data).hexdigest() != (
                "4446010d0523c15434071da3f47c74c816e464e23e910490f506da81fa10de4f"
            ):
                raise ValueError("The retail modem seed digest differs.")
            target.write_bytes(data)
            payload[label] = target
    assembly = out / "payload.S"
    assembly.write_text('.section .payload,"a"\n' + "".join(
        f'.balign 16\n.global {name},{name}_end\n{name}: .incbin "{path}"\n{name}_end:\n'
        for name, path in payload.items()
    ))
    flags = [
        "--target=aarch64-none-elf", "-ffunction-sections", "-fdata-sections", "-mcpu=cortex-a53", "-mgeneral-regs-only", "-mstrict-align",
        "-O2", "-ffreestanding", "-fno-builtin", "-fno-stack-protector",
        "-fno-unwind-tables", "-fno-asynchronous-unwind-tables", "-fpie", "-fvisibility=hidden",
    ]
    objects = []
    if station or wpa2:
        flags.append("-DFOGONA_JOIN")
        rust = (HERE / "fogona-station.rs").read_text()
        for name in ("station.rs", "passive_scan.rs"):
            local = repo / "targets/moto-g-pure" / name
            rust = rust.replace(json.dumps("../../targets/moto-g-pure/" + name),
                                json.dumps(str(local)))
        staging = out / "fogona-station.rs"
        staging.write_text(rust)
        archive = out / "fogona-station.a"
        subprocess.run([os.environ.get("RUSTC", "rustc"), "--target", "aarch64-unknown-none",
                        "--crate-type", "staticlib", "--edition", "2021", "-O",
                        "-C", "panic=abort", "-C", "relocation-model=pic",
                        staging, "-o", archive], check=True)
        objects.append(archive)
    if wpa2:
        sys.path.insert(0, str(repo / "targets/moto-g-pure"))
        import build_supplicant
        flags.append("-DFOGONA_WPA")
        objects.extend(obj for obj in build_supplicant.objects(repo, out, [cc, *flags], own_hashes=True)
                       if obj.name != "ap_wpa.o")
    wlan = repo / "targets/moto-g-play-2024/wlan"
    flags.extend(["-I", wlan, "-I", HERE])
    sources = [HERE / "head.S", HERE / "probe_usb.c",
               *(wlan / name for name in ("modem_smem.c", "modem_boot.c", "firmware_services.c"))]
    strings = repo / "platform/sel4/loader/strings.c"
    for source in [*sources, strings, assembly]:
        obj = out / f"{source.stem}.o"
        subprocess.run([cc, *flags, "-Wall", "-Wextra", "-Werror", "-c", source, "-o", obj], check=True)
        objects.append(obj)
    elf, image = out / "probe.elf", out / "Image"
    script=HERE / "link.ld"
    if wpa2:
        bound=out / "link-fixed.ld"
        bound.write_text(script.read_text().replace(". = 0;", ". = 0x40000000;"))
        script=bound
    subprocess.run([cc.with_name("ld.lld"), *(["--gc-sections"] if wpa2 else []),
                    "-z", "max-page-size=4096", "-T", script,
                    *objects, "-o", elf], check=True)
    subprocess.run([cc.with_name("llvm-objcopy"), "-O", "binary", elf, image], check=True)
    pack_boot_v4(image.read_bytes(), out / "boot.img")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--station", action="store_true", help="Include the targeted association diagnostic")
    parser.add_argument("--wpa2", action="store_true", help="Include WPA2 and DHCP diagnostics")
    options = parser.parse_args()
    build(options.repo.resolve(), options.firmware.resolve(), options.out.resolve(),
          station=options.station, wpa2=options.wpa2)
