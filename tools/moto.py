#!/usr/bin/env python3
"""The Faceplate build on the Moto G Play (fogona), in one command each.

    tools/moto.py ship             build, try from memory, check, then install on slot A
    tools/moto.py build            the phone image (about 30 s when one application changed)
    tools/moto.py try [IMAGE]      start an image from memory (nothing written) and check it
    tools/moto.py install [IMAGE]  write the image last tried to slot A, restart, check
    tools/moto.py meter            how smooth the last movements were, per application
    tools/moto.py status           faults, the application in front, the last log lines
    tools/moto.py shot NAME        a picture of the screen: build/phone/NAME.png
    tools/moto.py tap X Y          a tap, in logical pixels (360 x 800)
    tools/moto.py swipe X0 Y0 X1 Y1 [STEPS]   a drag, in logical pixels

Rules it keeps, whatever it is asked: only slot A is ever written, never slot B; an image is
installed only after the same bytes started and showed Home from memory; nothing is written
while a finger is on the screen (someone is using the phone); the slot must read
`current-slot: a` and the product `fogona` before anything is written. Nothing is pushed.

Run from the VioletOS worktree with /usr/bin/python3 (it sources nothing: the build step
reads ../violet-build-env.sh itself).
"""
import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORK = ROOT.parent
FASTBOOT = WORK / "platform-tools/fastboot"
HOST = ROOT / "build/fogona-tools/fogona-host"
FIRMWARE = WORK / "VioletOS/build/moto-fogona"
STATE = ROOT / "build/moto-state.json"
SERIAL = os.environ.get("MOTO_SERIAL", "ZL8326V44M")
SCALE = 2


def run(cmd, timeout=60, check=False, quiet=False):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return 124, ""
    out = (p.stdout or "") + (p.stderr or "")
    if check and p.returncode != 0:
        raise SystemExit(f"failed: {' '.join(map(str, cmd))}\n{out}")
    return p.returncode, out


def host(*args, timeout=25):
    if not HOST.exists():
        build_host()
    return run([str(HOST), *map(str, args)], timeout=timeout)[1]


def build_host():
    """fogona-host from this branch's own source (it has `screenshot`), linked with the
    toolchain's libusb."""
    usb = WORK / "toolchain/bottles/libusb/1.0.30"
    HOST.parent.mkdir(parents=True, exist_ok=True)
    run(["cc", "-O2", str(ROOT / "targets/moto-g-play-2024/fogona_host.c"), f"-I{usb}/include/libusb-1.0", f"-I{usb}/include",
         str(usb / "lib/libusb-1.0.a"), "-framework", "IOKit", "-framework", "CoreFoundation", "-framework", "Security", "-o", str(HOST)], check=True)


def fastboot(*args, timeout=60):
    return run([str(FASTBOOT), "-s", SERIAL, *map(str, args)], timeout=timeout)[1]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def state():
    return json.loads(STATE.read_text()) if STATE.exists() else {}


def remember(**kv):
    s = state()
    s.update(kv)
    STATE.write_text(json.dumps(s, indent=1))


def say(line):
    print(line, flush=True)


# ---------------------------------------------------------------- the phone

def status():
    return host("status")


def field(text, name):
    for line in text.splitlines():
        if line.startswith(name):
            return line.split()[-1]
    return None


def log_lines(text):
    return text.split("--- open log ---", 1)[1].splitlines() if "--- open log ---" in text else []


def running():
    return "VioletOS Fogona" in status()


def in_use():
    """A finger is on the screen, or moved in the last few seconds: someone is using it."""
    a = field(status(), "touch_xy")
    time.sleep(3)
    s = status()
    return a != field(s, "touch_xy") or field(s, "touch_down") not in (None, "0x0")


def to_bootloader():
    if SERIAL in run([str(FASTBOOT), "devices"], timeout=10)[1]:
        return True
    host("reboot-bootloader", timeout=15)
    for _ in range(30):
        time.sleep(2)
        if SERIAL in run([str(FASTBOOT), "devices"], timeout=10)[1]:
            return True
    return False


def wait_home(limit=120):
    end = time.time() + limit
    while time.time() < end:
        time.sleep(3)
        s = status()
        if any(l.startswith("home: shown") or l.startswith("home: ready") for l in log_lines(s)):
            return s
    return None


def checked(s):
    """Faults recorded since the start: none is the only good answer."""
    faults = {k: field(s, k) for k in ("open_fault0", "last_fault0")}
    bad = {k: v for k, v in faults.items() if v not in (None, "0x0")}
    return bad


# ---------------------------------------------------------------- commands

GPU_FIRMWARE = FIRMWARE / "service-ref/vendor-files/firmware"
RADIO_RAW = ROOT / "build/moto-fogona/radio-assets/radio.raw"
GPU_ZAP = ROOT / "build/moto-fogona/gpu-zap"


def hardware():
    """The Adreno 610 GPU (and Display's copy to the screen on it, #128) and the fingerprint
    service (#127), when this Mac has the phone's own firmware for them. Without the files the
    image is built as before, and the build says so."""
    extra = ""
    if (GPU_FIRMWARE / "a630_sqe.fw").is_file() and (GPU_ZAP / "a610_zap.mdt").is_file():
        # the zap image TrustZone accepts is the radio partition's /image copy: the vendor
        # partition's a610_zap.mdt differs and is refused at PAS init (gpu_err 0x302)
        extra += f" --gpu-firmware '{GPU_FIRMWARE}' --gpu-zap-dir '{GPU_ZAP}'"
    else:
        say("no Adreno firmware on this Mac: the image has no GPU")
    if RADIO_RAW.is_file():
        extra += f" --fp-service --fp-radio-raw '{RADIO_RAW}'"
    else:
        say(f"no {RADIO_RAW.relative_to(ROOT)}: the image has no fingerprint service")
    return extra


def cmd_build(name=None):
    name = name or "fogona-faceplate-" + time.strftime("%m%d-%H%M")
    out = ROOT / "build/sel4" / name
    env = (f"cd '{ROOT}' && source ../violet-build-env.sh && VIOLET_OPEN_NO_PYTHON=1 python3 targets/moto-g-play-2024/build.py "
           f"--out '{out}' --wlan-firmware '{FIRMWARE}/wlan-firmware-efs.tar' --audio-firmware '{FIRMWARE}/audio-dsp.tar' "
           f"--speaker-acdb '{FIRMWARE}/service-ref/vendor-files/etc/acdbdata/bengal_idp/IDP_acdb_cal.acdb' "
           f"--speaker-profile '{FIRMWARE}/service-ref/vendor-files/firmware/aw882xx_acf.bin'"
           + hardware())
    t = time.time()
    code, text = run(["/bin/zsh", "-c", env], timeout=1800)
    image = out / "boot.img"
    if code != 0 or not image.exists():
        tail = "\n".join(text.splitlines()[-30:])
        raise SystemExit(f"build failed:\n{tail}")
    commit = run(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"])[1].strip()
    dirty = bool(run(["git", "-C", str(ROOT), "status", "--porcelain", "--untracked-files=no"])[1].strip())
    digest = sha256(image)
    remember(built={"image": str(image), "sha256": digest, "commit": commit + ("+changes" if dirty else ""), "seconds": round(time.time() - t)})
    say(f"built {image.relative_to(ROOT)}: {image.stat().st_size:,} bytes, sha256 {digest}, from {commit}{' with uncommitted changes' if dirty else ''}, {round(time.time() - t)} s")
    return image


def image_arg(arg, key):
    if arg:
        return Path(arg).resolve()
    s = state().get(key)
    if not s:
        raise SystemExit(f"no image: build one first (tools/moto.py build) or name it")
    return Path(s["image"])


def cmd_try(arg=None):
    image = image_arg(arg, "built")
    digest = sha256(image)
    if running() and in_use():
        raise SystemExit("someone is using the phone (a finger moved in the last seconds): not restarting it")
    say(f"starting {image.name} from memory (nothing is written)")
    if not to_bootloader():
        raise SystemExit("the phone did not come to its start-up menu")
    out = fastboot("boot", image, timeout=180)
    if "Finished" not in out:
        raise SystemExit(f"fastboot boot failed:\n{out}")
    s = wait_home()
    if not s:
        raise SystemExit("Home did not come up within two minutes (see tools/moto.py status)")
    bad = checked(s)
    if bad:
        raise SystemExit(f"faults recorded: {bad}")
    remember(tried={"image": str(image), "sha256": digest, "at": time.strftime("%Y-%m-%d %H:%M")})
    say("Home is up, no faults. Try it on the phone; `tools/moto.py install` writes these same bytes to slot A.")


def cmd_install(arg=None):
    tried = state().get("tried")
    image = image_arg(arg, "tried")
    digest = sha256(image)
    if not tried or tried["sha256"] != digest:
        raise SystemExit("this image has not been tried from memory: `tools/moto.py try` it first")
    if running() and in_use():
        raise SystemExit("someone is using the phone (a finger moved in the last seconds): not restarting it")
    if not to_bootloader():
        raise SystemExit("the phone did not come to its start-up menu")
    product = fastboot("getvar", "product", timeout=10)
    slot = fastboot("getvar", "current-slot", timeout=10)
    if "product: fogona" not in product or "current-slot: a" not in slot:
        raise SystemExit(f"refusing to write: {product.strip()} / {slot.strip()} (only fogona, only slot A)")
    say(f"writing {image.name} (sha256 {digest}) to boot_a; slot B is not touched")
    out = fastboot("flash", "boot_a", image, timeout=240)
    if "Writing 'boot_a'" not in out or "OKAY" not in out:
        raise SystemExit(f"flash failed:\n{out}")
    fastboot("set_active", "a", timeout=30)
    retries = fastboot("getvar", "slot-retry-count:a", timeout=10).splitlines()[0]
    fastboot("reboot", timeout=30)
    s = wait_home()
    if not s:
        raise SystemExit("installed, but Home did not come up within two minutes: `tools/moto.py try` an earlier image")
    bad = checked(s)
    remember(installed={"image": str(image), "sha256": digest, "at": time.strftime("%Y-%m-%d %H:%M")})
    say(f"installed on slot A and running ({retries}){'; FAULTS: ' + str(bad) if bad else ', no faults'}")


def cmd_ship():
    image = cmd_build()
    cmd_try(str(image))
    cmd_install(str(image))
    built = state()["built"]
    say(f"shipped {built['commit']}: {image.relative_to(ROOT)}, sha256 {built['sha256']}")


def cmd_meter():
    lines = [l for l in log_lines(status()) if " movement " in l or "frames: window" in l]
    print("\n".join(lines[-20:]) or "no movement measured since the last read (the log keeps the last few)")


def cmd_status():
    s = status()
    bad = checked(s)
    print("faults:", bad or "none")
    keep = [l for l in log_lines(s) if "relay:" not in l and "microphone" not in l]
    print("\n".join(keep[-15:]))


def cmd_shot(name):
    out = ROOT / "build/phone" / f"{name}.png"
    out.parent.mkdir(parents=True, exist_ok=True)
    ppm = out.with_suffix(".ppm")
    host("screenshot", ppm, timeout=120)
    try:
        from PIL import Image
        Image.open(ppm).save(out)
        ppm.unlink()
        print(out)
    except ImportError:
        print(ppm)


def touch(x, y, down):
    host("touch", round(float(x) * SCALE), round(float(y) * SCALE), 1 if down else 0, timeout=10)


def hands_off():
    """Never touch the phone for a test while someone is using it."""
    if os.environ.get("MOTO_FORCE") != "1" and running() and in_use():
        raise SystemExit("someone is using the phone (a finger moved in the last seconds): not touching it")


def cmd_tap(x, y):
    hands_off()
    touch(x, y, True)
    time.sleep(0.1)
    touch(x, y, False)


def cmd_swipe(x0, y0, x1, y1, steps=10):
    hands_off()
    x0, y0, x1, y1, steps = float(x0), float(y0), float(x1), float(y1), int(steps)
    for i in range(steps + 1):
        touch(x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps, True)
    touch(x1, y1, False)


COMMANDS = {"ship": cmd_ship, "build": cmd_build, "try": cmd_try, "install": cmd_install, "meter": cmd_meter,
            "status": cmd_status, "shot": cmd_shot, "tap": cmd_tap, "swipe": cmd_swipe}

if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1] not in COMMANDS:
        print(__doc__)
        sys.exit(1)
    COMMANDS[sys.argv[1]](*sys.argv[2:])
