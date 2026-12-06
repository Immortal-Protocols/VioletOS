"""Home, Settings and Music in QEMU, driven by touch.

First boot, with the fixture's watchdog armed: Home comes up by itself; its
Settings icon opens Settings, where Date & Time picks Tokyo (a shared setting
kept in /data), the Wi-Fi page scans the virtual networks, and Agent Apps
opens. Back on Home, Music opens and starts (when the image has it). Then the
watchdog was kept fed and Touch met no controller faults (what
test_guest.py --spi normal --watchdog-enabled checks; make test-ci runs only
this test, so CI boots once fewer). Second boot on the same disk: Settings
starts with Tokyo still chosen.

`--arch aarch64` runs the same two boots on the AArch64 build of the system
(targets/qemu64/stack.py, `make qemu-image`).
"""

from pathlib import Path
from tempfile import TemporaryDirectory
import json
import os
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "targets/qemu"))
import home_grid
import run

SCRIPT = r'''#!/usr/bin/env python3
import json, mmap, os, struct, sys, time
ram = open(sys.argv[1], "r+b")
log = mmap.mmap(ram.fileno(), 0x10000, offset=0x49220000 - 0x40000000)
# The touch fixture's and the watchdog's counters (targets/qemu/fixture.c).
fixture = mmap.mmap(ram.fileno(), 0x1000, offset=0x49000000 - 0x40000000)
ICONS = json.loads(os.environ["OPEN_ICONS"])
STAGE = os.environ["OPEN_STAGE"]

def text():
    n = struct.unpack_from("<I", log, 4)[0]
    data = bytes(log[8:4096])
    if n <= len(data):
        return data[:n].decode(errors="replace")
    s = n % len(data)
    return (data[s:] + data[:s]).decode(errors="replace")
seen = ""
def everything():
    global seen
    t = text()
    for k in range(min(len(seen), len(t)), 0, -1):
        if seen.endswith(t[:k]):
            seen += t[k:]
            return seen
    seen += t
    return seen
def fail(why):
    print("open apps test failed:", why, "\n--- log ---\n" + everything()[-3000:], file=sys.stderr)
    sys.exit(1)
FAULT_MARKERS = ("[open] PANIC stack:", "killed by signal ", "panicked at ")
def check_faults():
    log_text = everything()
    for marker in FAULT_MARKERS:
        if marker in log_text:
            fail(f"guest fault detected ({marker.strip()})")
def wait_for(check, timeout=15.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        check_faults()
        if check():
            return True
        time.sleep(0.05)
    check_faults()
    return bool(check())
def until(what, check, timeout=15.0):
    if not wait_for(check, timeout):
        fail(what)
def count(line):
    return everything().count(line)
def tap(x, y):
    os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
    time.sleep(.04); os.write(1, bytes(6)); time.sleep(.5)
def back():
    tap(100, 113)
def tap_until(action, check, what, timeout=15.0, per_attempt=5.0, attempts=3):
    deadline = time.monotonic() + timeout
    for attempt in range(attempts):
        action()
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        window = remaining if attempt + 1 == attempts else min(per_attempt, remaining)
        if wait_for(check, window):
            return
        if attempt + 1 < attempts:
            time.sleep(0.5)
    check_faults()
    if not check():
        fail(what)
def open_from_home(name, timeout=30.0, attempts=4):
    opening = f"home: opening {name}"
    initial_opened = count(opening)
    deadline = time.monotonic() + timeout
    saw_edit = False
    for attempt in range(attempts):
        opened_before = count(opening)
        editing_before = count("home: editing")
        open_icon(name)
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        window = remaining if attempt + 1 == attempts else min(8.0, remaining)
        if wait_for(lambda: count(opening) > opened_before or count("home: editing") > editing_before, window):
            if count(opening) > opened_before:
                return
            # Under runner CPU jitter a tap can be stretched past LONG_PRESS (500 ms)
            # into Home edit mode; tap empty top margin (y=40, above TOP=80) to exit.
            saw_edit = True
            time.sleep(0.6)
            tap(360, 40)
            time.sleep(0.5)
        elif attempt + 1 < attempts:
            if saw_edit:
                tap(360, 40)
            time.sleep(0.5)
    check_faults()
    if count(opening) == initial_opened:
        fail(f"Home did not open {name}")
def back_to_menu(what):
    before = count("settings: Menu")
    tap_until(back, lambda: count("settings: Menu") > before, what, timeout=15.0, per_attempt=5.0, attempts=3)
    time.sleep(1.5)

until("Home starts", lambda: "home: ready" in everything(), 90)
wait_for(lambda: "home: shown" in everything(), 10.0)
# Wait briefly for background Settings pre-warming to settle so the first tap
# does not land during a boot-time QEMU stall (which can turn a tap into a long press).
wait_for(lambda: "[open] lifecycle: froze settings" in everything(), 10.0)
time.sleep(0.5)
open_from_home("settings")
until("Settings starts", lambda: "settings: ready" in everything(), 60)
if STAGE == "second":
    if "settings: ready, city=Tokyo" not in everything():
        fail("the city chosen before the restart was lost")
    print("settings: Tokyo kept across the restart", file=sys.stderr)
    sys.exit(0)
until("Settings menu shown", lambda: "settings: Menu" in everything(), 60)
time.sleep(1.5)
tap_until(lambda: settings_open("Date & Time"), lambda: "settings: Time" in everything(), "Date & Time opens")
time.sleep(1.5)
def pick_tokyo():
    _drag(1250, 400)
    _drag(1250, 400)
    time.sleep(2.0)
    tap(360, 1122)  # Tokyo (row 16 in Faceplate Date & Time scrolled to max_scroll=924)
tap_until(pick_tokyo, lambda: "settings: time city Tokyo" in everything(), "Tokyo chosen", timeout=20.0, per_attempt=6.0, attempts=3)
back_to_menu("back on the menu")
tap_until(lambda: settings_open("Wi-Fi"), lambda: "settings: Wifi" in everything(), "Wi-Fi opens")
until("Wi-Fi scans", lambda: "wifi: found" in everything(), 30)
print("settings:", [l for l in everything().splitlines() if "wifi: found" in l][-1], file=sys.stderr)
back_to_menu("back on the menu again")
tap_until(lambda: settings_open("Applications"), lambda: "settings: AgentApps" in everything(), "Agent Apps opens")
time.sleep(1.5)
back_to_menu("back on the menu once more")
leave_to_home(swipe_home, timeout=15, attempts=3)
time.sleep(1)
if "music" in ICONS:
    open_from_home("music")
    until("Music starts", lambda: "music: Locomo Music starting" in everything(), 60)
    print("music: started from Home", file=sys.stderr)
time.sleep(2)  # the runtime writes /data back on its next pass
# The checks test_guest.py --spi normal --watchdog-enabled makes, on this boot:
# the watchdog was armed and kept fed, and Touch met no controller faults.
mode, _, reload, _, scenario, injections, resets, reads, invalid, _ = struct.unpack_from("<10I", fixture, 0)
if (mode, reload) != (1, 0x1971):
    fail(f"watchdog register fixture: mode {mode}, reload {reload:#x}")
if (scenario, injections, resets, reads, invalid) != (0, 0, 0, 0, 0):
    fail(f"touch fixture: scenario {scenario}, {injections} faults, {resets} controller recoveries, "
         f"{reads} SRAM reads, {invalid} register violations")
print("touch: 0 faults; watchdog register fixture verified (enabled)", file=sys.stderr)
'''


# AArch64 unless --arch aarch32 (the 32-bit image, make qemu32-image).
ARCH = sys.argv[2] if sys.argv[1:2] == ["--arch"] else "aarch64"
# What boots each architecture's image (tools/run.py boot_devices).
FILES = {"aarch32": ("zImage", "handoff.dtb", "entry.bin", "initfs.cpio"),
         "aarch64": ("qemu64.bin", "qemu64.json", "initfs.cpio")}

with TemporaryDirectory() as tmp:
    viewer = Path(tmp) / "input.py"
    original = run.IMAGES[ARCH]
    if not (original / "initfs.cpio").exists():
        raise SystemExit("Build the QEMU image first (make " + ("qemu-image)." if ARCH == "aarch64" else "qemu32-image)."))
    image = Path(tmp) / "image"
    image.mkdir()
    for name in FILES[ARCH]:
        (image / name).symlink_to(original / name)
    # A fresh disk in this image directory for the two boots.
    os.environ["VIOLET_ARCH"] = ARCH
    if ARCH == "aarch32":
        run.IMAGE = image
    else:
        run.IMAGES[ARCH] = image
    viewer.write_text(home_grid.viewer(SCRIPT, (original / "initfs.cpio").read_bytes()))
    viewer.chmod(0o755)
    apps = home_grid.apps((original / "initfs.cpio").read_bytes())
    icons = {name: home_grid.icon(i, apps) for i, name in enumerate(apps)}
    os.environ["OPEN_ICONS"] = json.dumps(icons)
    for stage in ("first", "second"):
        os.environ["OPEN_STAGE"] = stage
        # The watchdog armed, as test_guest.py --watchdog-enabled boots it.
        status = run.main(str(viewer), watchdog=True)
        if status != 0:
            raise SystemExit(f"open apps test failed in the {stage} boot (viewer status {status})")
    print(("AArch64: " if ARCH == "aarch64" else "") + "Open apps verified: Home, Settings (a setting kept across a restart, Wi-Fi, Agent Apps)" + (", Music" if "music" in icons else ""))
