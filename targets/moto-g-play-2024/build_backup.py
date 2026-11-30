"""Build the read-only RAM boot image for backing up the Fogona violetdata partition."""
from pathlib import Path
import os
import subprocess
import sys
from build import REPO, find_rustc, pack_boot_v4

def build(out):
    board = Path(__file__).resolve().parent
    usb = REPO / "spikes/fogona-wlan"
    out.mkdir(parents=True, exist_ok=True)
    ndk = Path(os.environ.get("ANDROID_NDK_HOME", Path.home() / "Library/Android/sdk/ndk/28.2.13676358"))
    cc = next(ndk.glob("toolchains/llvm/prebuilt/*/bin/clang"))
    arch = "aarch64-unknown-none"
    archive = out / "backup.a"
    subprocess.run([find_rustc(arch), "--edition=2021", "--target", arch, "-O", "--cfg", "fogona_backup",
                    "-C", "relocation-model=pic", "-C", "panic=abort", "--crate-type=staticlib",
                    board / "backup.rs", "-o", archive], check=True)
    objects = []
    for src in [usb / "head.S", usb / "probe_usb.c", REPO / "platform/sel4/loader/strings.c"]:
        obj = out / (src.stem + ".o")
        subprocess.run([cc, "--target=aarch64-none-elf", "-mcpu=cortex-a53", "-mgeneral-regs-only",
                        "-mstrict-align", "-ffunction-sections", "-fdata-sections", "-ffreestanding",
                        "-fno-builtin", "-fno-stack-protector", "-fpie", "-fvisibility=hidden", "-O2",
                        "-DFOGONA_BACKUP", "-c", src, "-o", obj],check=True)
        objects.append(obj)
    elf = out / "backup.elf"
    subprocess.run([cc.with_name("ld.lld"), "--gc-sections", "-z", "max-page-size=4096",
                    "-T",usb / "link.ld",*objects,archive,"-o",elf],check=True)
    image = out / "Image"
    subprocess.run([cc.with_name("llvm-objcopy"),"-O","binary",elf,image],check=True)
    pack_boot_v4(image.read_bytes(),out / "boot.img")

if __name__ == "__main__":
    build(Path(sys.argv[1]))
