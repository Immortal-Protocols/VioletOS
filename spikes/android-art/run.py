#!/usr/bin/env python3
"""Boots build.py's image in QEMU, installs the bundle as a phone does, opens
it from Home and prints what it logs.  python3 run.py [--keep-disk]

Exits 0 when Main reported every check (EXPECTED)."""
from pathlib import Path
import json
import os
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "targets/qemu"))
IMAGE, WORK = ROOT / "build/sel4/android-art", ROOT / "build/android-art"
NAME = "dexhello"
EXPECTED = ["dex: hello from a .dex on Dalvik, aarch64", "dex: collections {and=2, dog=1, end=1, fox=1, lazy=1, quick=1, the=3}",
            "dex: null pointer caught", "dex: 4 threads counted 4000", "dex: garbage collected", "dex: ICU upper STRASSE, format 1,234,567.89",
            "dex: file read back kept", "dex: microphone refused", "dex: network refused", "dex: its own code refused", "dex: fib(27) = 196418", "dex: checks done",
            "dex: resumed", "dex: first frame", "dex: tapped 3", "dex: stroke ended, "]

SCRIPT = r'''#!/usr/bin/env python3
import json, math, mmap, os, re, struct, sys, time, zlib
ram = open(sys.argv[1], "r+b")
log = mmap.mmap(ram.fileno(), 0x10000, offset=0x49220000 - 0x40000000)
screen = mmap.mmap(ram.fileno(), 720 * 1600 * 4 + 4096, offset=0x79450000 - 0x40000000, prot=mmap.PROT_READ)
seen = ""
def everything():
    """All of the Open Runtime's log: a 4 KiB ring, so what scrolled past is kept."""
    global seen
    n = struct.unpack_from("<I", log, 4)[0]
    data = bytes(log[8:4096])
    s = n % len(data)
    t = (data[:n] if n <= len(data) else data[s:] + data[:s]).decode(errors="replace")
    k = next((k for k in range(min(len(seen), len(t)), 0, -1) if seen.endswith(t[:k])), 0)
    seen += t[k:]
    return seen
def shot(name):
    frame = screen[:720 * 1600 * 4]
    rows = b"".join(b"\0" + bytes(v for x in range(0, 2880, 4) for v in (frame[y + x + 2], frame[y + x + 1], frame[y + x])) for y in range(0, len(frame), 2880))
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    open(os.path.join(os.environ["DEX_WORK"], name), "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", 720, 1600, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
def until(what, check, timeout):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if check():
            return True
        time.sleep(.05)
    print("run.py: not seen in time:", what, file=sys.stderr)
    return False
def tap(x, y):
    os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]) + bytes(6))
def finish(code):
    open(os.path.join(os.environ["DEX_WORK"], "log.txt"), "w").write(everything())
    sys.exit(code)

if not until("Home", lambda: "home: shown" in everything(), 60): finish(1)
if not until("the bundle installed", lambda: "installed /apps/" + os.environ["DEX_NAME"] in everything(), 60): shot("home.png"); finish(1)
time.sleep(1.5)
shot("home.png")
started = len(everything())
for _ in range(6):  # a tap is lost while Home draws its new tile
    tap(*json.loads(os.environ["DEX_ICON"]))
    if until("Home to open the app", lambda: "[open] started /lib/ld-musl" in everything()[started:], 3):
        break
def ended():  # the app itself, not a process it forked
    log = everything()[started:]
    pid = re.search(r"started /lib/ld-musl\S+ as pid (\d+)", log)
    return re.search(r"dex: (checks|done|failed) (done|failed|after)", log) or (pid and re.search(rf"pid {pid.group(1)}\).* (exited|closed)", log))
def finger(points):
    for x, y in points:
        os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
        time.sleep(.05)
    os.write(1, bytes(6))
if until("the first frame", lambda: "dex: first frame" in everything()[started:] or ended(), float(os.environ["DEX_TIMEOUT"])):
    time.sleep(.3)
    shot("first.png")
if "dex: first frame" in everything()[started:] and until("the checks to end", ended, 30) and "dex: checks" in everything()[started:]:
    for n in range(1, 4):
        finger([(180, 300)] * 2)
        until(f"tap {n}", lambda: f"dex: tapped {n}" in everything()[started:], 5)
    finger([(140 + 9 * k, 900 + int(220 * math.sin(k / 8))) for k in range(50)])
    until("the stroke", lambda: "dex: stroke ended" in everything()[started:], 5)
    time.sleep(.3)
shot("app.png")
print(everything()[started:], file=sys.stderr)
finish(0)
'''


def main():
    import home_grid
    import run
    os.environ.update(VIOLET_ARCH="aarch64", DEX_WORK=str(WORK), DEX_NAME=NAME, DEX_ICON=json.dumps(home_grid.icon(0, [NAME])),  # a new app is Home's first tile
                      DEX_TIMEOUT=os.environ.get("DEX_TIMEOUT", "60"), VIOLET_EMULATOR_BUNDLE=f"{NAME}:Hello dex={WORK / (NAME + '.vbdl')}")
    run.IMAGES["aarch64"] = IMAGE
    (WORK / "log.txt").unlink(missing_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        disk = WORK / "disk" if "--keep-disk" in sys.argv else Path(tmp) / "disk"
        os.environ["VIOLET_EMULATOR_DISK"] = str(disk)
        viewer = Path(tmp) / "viewer.py"
        viewer.write_text(SCRIPT)
        viewer.chmod(0o755)
        run.main(str(viewer))
    log = (WORK / "log.txt").read_text() if (WORK / "log.txt").exists() else ""
    missing = [line for line in EXPECTED if line not in log]
    for line in missing:
        print(f"MISSING: {line}", file=sys.stderr)
    print("android-art: " + ("a .dex ran on VioletOS, every check passed" if not missing else f"{len(missing)} of {len(EXPECTED)} checks missing"))
    return bool(missing)


if __name__ == "__main__":
    raise SystemExit(main())
