"""Build the read-only RAM boot image for backing up the Fogona violetdata partition."""
import argparse
from pathlib import Path
import os
import subprocess
import re
import shlex
from build import REPO, find_rustc, pack_boot_v4

def build(out, *, reset_id=None, userdata_bytes=None, apply=False):
    board = Path(__file__).resolve().parent
    usb = REPO / "spikes/fogona-wlan"
    out.mkdir(parents=True, exist_ok=True)
    ndk = Path(os.environ.get("ANDROID_NDK_HOME", Path.home() / "Library/Android/sdk/ndk/28.2.13676358"))
    cc = next(ndk.glob("toolchains/llvm/prebuilt/*/bin/clang"))
    arch = "aarch64-unknown-none"
    archive = out / "backup.a"
    cflags = ["-DFOGONA_BACKUP"]
    rustflags = []
    source = board / "backup.rs"
    if reset_id is not None:
        if not re.fullmatch(r"[a-f0-9]{16}", reset_id) or not userdata_bytes or userdata_bytes <= 0:
            raise ValueError("expected a reset session ID and userdata size")
        product = f'-DFOGONA_RESET_PRODUCT="VioletOS Reset {reset_id}"'
        cflags.append(product)
        if apply:
            rustflags.append("--cfg=reset_apply")
        source = board / "reset_image.rs"
        (out / "size.rs").write_text(str(userdata_bytes) + "u64")
        usb_flags = shlex.split(subprocess.check_output(
            ["pkg-config", "--cflags", "--libs", "libusb-1.0"], text=True))
        subprocess.run(["cc", "-O2", product, board / "fogona_host.c", *usb_flags, "-o", out / "reset-host"], check=True)
    subprocess.run([find_rustc(arch), "--edition=2021", "--target", arch, "-O", "--cfg", "fogona_backup",
                    "-C", "relocation-model=pic", "-C", "panic=abort", "--crate-type=staticlib",
                    *rustflags, source, "-o", archive], check=True,
                    env=dict(os.environ, VIOLET_RESET_SIZE=str((out / "size.rs").resolve())))
    objects = []
    for src in [usb / "head.S", usb / "probe_usb.c", REPO / "platform/sel4/loader/strings.c"]:
        obj = out / (src.stem + ".o")
        subprocess.run([cc, "--target=aarch64-none-elf", "-mcpu=cortex-a53", "-mgeneral-regs-only",
                        "-mstrict-align", "-ffunction-sections", "-fdata-sections", "-ffreestanding",
                        "-fno-builtin", "-fno-stack-protector", "-fpie", "-fvisibility=hidden", "-O2",
                        *cflags, "-c", src, "-o", obj],check=True)
        objects.append(obj)
    elf = out / "backup.elf"
    subprocess.run([cc.with_name("ld.lld"), "--gc-sections", "-z", "max-page-size=4096",
                    "-T",usb / "link.ld",*objects,archive,"-o",elf],check=True)
    image = out / "Image"
    subprocess.run([cc.with_name("llvm-objcopy"),"-O","binary",elf,image],check=True)
    pack_boot_v4(image.read_bytes(),out / "boot.img")

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    parser.add_argument("--reset-id")
    parser.add_argument("--userdata-bytes", type=int)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if (args.apply or args.userdata_bytes is not None) and args.reset_id is None:
        parser.error("--apply and --userdata-bytes require --reset-id")
    build(args.out, reset_id=args.reset_id, userdata_bytes=args.userdata_bytes, apply=args.apply)
