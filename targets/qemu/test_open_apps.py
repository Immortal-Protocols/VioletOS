"""Home, Settings and Music in QEMU, driven by touch.

First boot, with the fixture's watchdog armed: Home comes up by itself; its
Settings icon opens Settings, where Date & Time picks New York (a shared setting
kept in /data), the Wi-Fi page scans the virtual networks, and Agent Apps
opens. Back on Home, Music opens and starts (when the image has it). Then the
watchdog was kept fed and Touch met no controller faults (what
test_guest.py --spi normal --watchdog-enabled checks; make test-ci runs only
this test, so CI boots once fewer). With VIOLET_BOOT_SMOKE=1 stop after opening Settings and checking the touch
fixture and watchdog. Otherwise, second boot on the same disk: Settings
starts with New York still chosen.

`--arch aarch64` runs the same two boots on the AArch64 build of the system
(targets/qemu64/stack.py, `make qemu-image`).
"""

from pathlib import Path
from tempfile import TemporaryDirectory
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
def until(what, check, timeout=15.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(0.05)
    fail(what)
def count(line):
    return everything().count(line)
def contact(x, y):
    return bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1])
def tap(x, y):
    # Queue the release with the press. The fixture presents reports across
    # guest polls, so a runner pause cannot turn the tap into a long press.
    os.write(1, contact(x, y) + bytes(6))
    time.sleep(.5)
def swipe_home():
    # The Touch fixture delivers one report per guest poll. Queue the whole
    # stroke so a host pause cannot turn the initial edge contact into a hold.
    # The rise clears the distance threshold even if the release is slow.
    reports = [contact(360, y) for y in range(1588, 599, -80)]
    os.write(1, b"".join(reports) + bytes(6))
def back():
    tap(100, 113)
def back_to_menu(what):
    before = count("settings: Menu")
    back()
    until(what, lambda: count("settings: Menu") > before)
    time.sleep(1.5)

def check_fixture():
    # The checks test_guest.py --spi normal --watchdog-enabled makes, on this boot:
    # the watchdog was armed and kept fed, and Touch met no controller faults.
    mode, _, reload, _, scenario, injections, resets, reads, invalid, _ = struct.unpack_from("<10I", fixture, 0)
    if (mode, reload) != (1, 0x1971):
        fail(f"watchdog register fixture: mode {mode}, reload {reload:#x}")
    if (scenario, injections, resets, reads, invalid) != (0, 0, 0, 0, 0):
        fail(f"touch fixture: scenario {scenario}, {injections} faults, {resets} controller recoveries, "
             f"{reads} SRAM reads, {invalid} register violations")
    print("touch: 0 faults; watchdog register fixture verified (enabled)", file=sys.stderr)

until("Home starts", lambda: "home: ready" in everything(), 90)
time.sleep(2)

def settings_opened():
    log = everything()
    return "home: opening settings" in log or "settings: root shown, city=" in log

# Even with both touch reports queued, a slow guest can pause long enough
# between them for Home to enter edit mode. Leave through Done before
# retrying the tile, and still require Settings to come to the front.
for attempt in range(3):
    edits = count("home: editing")
    open_icon("settings")
    deadline = time.monotonic() + 15
    while not settings_opened() and count("home: editing") == edits and time.monotonic() < deadline:
        time.sleep(0.05)
    if settings_opened():
        break
    if count("home: editing") > edits:
        print("Home read the Settings tap as a long press; leaving edit mode", file=sys.stderr)
        exits = count("home: edit mode ended")
        tap(360, 1512)  # center of Home's Done button (bento.rs)
        until("Home leaves edit mode", lambda: count("home: edit mode ended") > exits, 12)
        cancel_home_open()
    else:
        print("Home did not report opening Settings; retrying the tile tap", file=sys.stderr)
        cancel_home_open()
until("Home opens Settings", settings_opened, 12)
until("Settings root shown", lambda: "settings: root shown, city=" in everything(), 60)
if STAGE == "smoke":
    check_fixture()
    sys.exit(0)
if STAGE == "second":
    if "settings: root shown, city=New York" not in everything():
        fail("the city chosen before the restart was lost")
    print("settings: New York kept across the restart", file=sys.stderr)
    sys.exit(0)
time.sleep(2)
settings_open("Date & Time")
until("Date & Time opens", lambda: "settings: Time" in everything())
time.sleep(1.5)
# Pick a different time zone from the visible city rows without depending on scroll inertia.
tap(360, 994)  # New York (row 5 at the top of Date & Time)
until("New York chosen", lambda: "settings: time city New York" in everything())
back_to_menu("back on the menu")
shown = count("settings: Wi-Fi shown")
settings_open("Wi-Fi")
until("Wi-Fi scans", lambda: "wifi: found" in everything(), 30)
print("settings:", [l for l in everything().splitlines() if "wifi: found" in l][-1], file=sys.stderr)
# Scan results can arrive mid-slide. Tap Back only once it is at (100, 113).
until("Wi-Fi page settles", lambda: count("settings: Wi-Fi shown") > shown)
back_to_menu("back on the menu again")
settings_open("Applications")
until("Agent Apps opens", lambda: "settings: AgentApps" in everything())
time.sleep(1.5)
back_to_menu("back on the menu once more")
settings_open("Passcode")
time.sleep(0.6)
tap(360, 700)  # Fingerprint row (apps/open/settings/src/faceplate.rs Page::Passcode)
until("Fingerprint opens", lambda: "settings: Fingerprint" in everything(), 15)
time.sleep(0.5)
back()
time.sleep(0.6)
back_to_menu("back on the menu from Passcode")
leave_to_home(swipe_home)
time.sleep(1)
if "music" in HOME_ICONS:
    open_icon("music")
    until("Music starts", lambda: "music: Locomo Music starting" in everything(), 60)
    print("music: started from Home", file=sys.stderr)
time.sleep(2)  # the runtime writes /data back on its next pass
check_fixture()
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
    cpio = (original / "initfs.cpio").read_bytes()
    apps = home_grid.fresh_phone_apps(cpio)
    if "fingerid" in apps or "fingerid" in home_grid.manifests(cpio):
        raise SystemExit("fingerid must not ship as a standalone app (integrated into Settings)")
    viewer.write_text(home_grid.viewer(SCRIPT, cpio, apps))
    viewer.chmod(0o755)
    smoke = os.environ.get("VIOLET_BOOT_SMOKE") == "1"
    stages = ("smoke",) if smoke else ("first", "second")
    for stage in stages:
        os.environ["OPEN_STAGE"] = stage
        # The watchdog armed, as test_guest.py --watchdog-enabled boots it.
        status = run.main(str(viewer), watchdog=True)
        if status != 0:
            raise SystemExit(f"open apps test failed in the {stage} boot (viewer status {status})")
    if smoke:
        print(f"{ARCH}: Home opened Settings, touch and watchdog verified")
    else:
        print(("AArch64: " if ARCH == "aarch64" else "") + "Open apps verified: Home, Settings (a setting kept across a restart, Wi-Fi, Agent Apps)" + (", Music" if "music" in apps else ""))
