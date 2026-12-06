"""Tap locations for the vertical Faceplate bento Home, in output pixels."""

ORDER = ["locomo", "music", "recorder", "calculator", "compass", "notes", "maps",
         "arcade", "chess", "meld", "health", "pixels",
         "violet-repos", "store", "settings", "community", "ladybird"]
STEP, LEFT, TOP, SEAM = 170, 24, 80, 8


def titled(cpio):
    """The names in the image's apps/.home, in order."""
    at = 0
    while cpio[at:at + 6] == b"070701":
        size, namesize = int(cpio[at + 54:at + 62], 16), int(cpio[at + 94:at + 102], 16)
        name = cpio[at + 110:at + 110 + namesize - 1].decode()
        data = (at + 110 + namesize + 3) & ~3
        if name == "TRAILER!!!":
            break
        if name == "apps/.home":
            return [l.split("\t")[0] for l in cpio[data:data + size].decode().splitlines() if "\t" in l]
        at = (data + size + 3) & ~3
    return []


def apps(cpio):
    """Home's apps in its order (ui.rs `apps`): built-in order then installed;
    hides the system Agent and internal apps, and prefers `locomo` over `music`."""
    listed = []
    seen = set()
    for n in titled(cpio):
        n = n.strip()
        if not n or n in ("home", "bitchat", "agent") or n in seen:
            continue
        seen.add(n)
        listed.append(n)
    if "locomo" in listed:
        listed = [n for n in listed if n != "music"]
    if "store" in listed:
        listed = [n for n in listed if n != "violet-repos"]
    return [n for n in ORDER if n in listed] + [n for n in listed if n not in ORDER]


def _phone_size(i, n):
    """bento.rs `phone_size`: up to 5 full tiles spread down the page, 70% halves, rest quarters."""
    full = min(n, 5)
    at_full = lambda k: k * n // max(full, 1)
    if any(at_full(k) == i for k in range(full)):
        return 4, 2
    rest = n - full
    half = min(int(round(rest * 0.7)), rest)
    if half % 2 == 1 and half < rest:
        half += 1
    before = i - sum(1 for k in range(full) if at_full(k) < i)
    return (2, 2) if before < half else (2, 1)


def cells(names):
    """First-fit placement and the four hole-closing passes from Home."""
    occupied = {}
    tiles = []

    def area(x, y, w, h):
        return [(c, r) for r in range(y, y + h) for c in range(x, x + w)]

    def place(i):
        occupied.update((cell, i) for cell in area(*tiles[i]))

    count = len(names)
    for i in range(count):
        width, height = _phone_size(i, count)
        row, column = 0, 0
        while any(cell in occupied for cell in area(column, row, width, height)):
            column += 2
            if column + width > 4:
                column, row = 0, row + 1
        tiles.append([column, row, width, height])
        place(i)
    rows = max((row + height for _, row, _, height in tiles), default=0)
    for _ in range(4):
        for y in range(rows):
            for x in (0, 2):
                if (x, y) in occupied:
                    continue
                above = occupied.get((x, y - 1))
                if above is not None and tiles[above][2:] == [2, 1]:
                    tiles[above][3] = 2
                    place(above)
                    continue
                other = occupied.get((2-x, y))
                if other is None:
                    continue
                _, r, width, height = tiles[other]
                if width == 2 and all(cell not in occupied for cell in area(x, r, width, height)):
                    tiles[other] = [0, r, 4, height]
                    place(other)
    return tiles


def icon(index, names):
    x, y, w, h = cells(names)[index]
    return LEFT + x * STEP + (w * STEP - SEAM) // 2, TOP + y * STEP + (h * STEP - SEAM) // 2


def max_scroll(names):
    rows = max((row + height for _, row, _, height in cells(names)), default=0)
    return max(0, TOP + rows * STEP - SEAM + 24 - 1600)


# Helpers for the scripted viewers (tools/run.py runs them): put after the
# script's imports. They use the script's own tap(), until() and everything().
VIEWER = r'''
import json as _json, os as _os
HOME_ICONS = _json.loads(_os.environ.get("HOME_ICONS", "{}"))
def home_shown():
    """How many times Home has come to the front (it logs each time)."""
    return everything().count("home: shown") + everything().count("home: ready")
def leave_to_home(press=lambda: tap(100, 113), timeout=15, attempts=3):
    """Do `press` (an app's ‹ Home button by default) and wait for Home."""
    import time as _t
    n = home_shown()
    deadline = _t.monotonic() + timeout
    attempts = max(1, attempts)
    fault_check = globals().get("check_faults")
    for attempt in range(attempts):
        press()
        remaining = deadline - _t.monotonic()
        if remaining <= 0:
            break
        window = remaining if attempt + 1 == attempts else min(5.0, remaining)
        end = _t.monotonic() + window
        while _t.monotonic() < end:
            if fault_check is not None:
                fault_check()
            if home_shown() > n:
                return
            _t.sleep(0.05)
        if attempt + 1 < attempts:
            _t.sleep(0.5)
    if fault_check is not None:
        fault_check()
    if home_shown() > n:
        return
    fail("back on Home")
HOME_SCROLL_LIMIT = int(_os.environ.get("HOME_SCROLL_LIMIT", "0"))
_home_scroll = 0
def _drag(y0, y1, step=0.05, steps=8):
    import time as _t
    x = 360
    for k in range(steps + 1):
        y = y0 + (y1 - y0) * k // steps
        _os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
        _t.sleep(step)
    _os.write(1, bytes(6))
    _t.sleep(.3)
def swipe_home():
    """Swipe up from the bottom edge strip to return Home.

    Uses a 16 ms step cadence so the first upward move arrives well inside
    runtime/open/app_motion.rs's PENDING_MAX (120 ms) even under QEMU CPU
    jitter, keeps each step below JUMP (176 px), and rises > D_HOME (860 px).
    """
    _drag(1588, 680, step=0.016, steps=10)
_settings_at_bottom = False
def settings_open(label):
    global _settings_at_bottom
    import time as _t
    # Geometry of the Faceplate Settings root page, in scanout pixels (max_scroll = 1068).
    centers = {"Wi-Fi": 388, "Bluetooth": 518, "Applications": 1014,
               "Phone Link": 1894, "Passcode": 2036, "Date & Time": 2166, "Updates": 2308}
    y = centers[label]
    if y >= 1450:
        if not _settings_at_bottom:
            _drag(1250, 400)
            _drag(1250, 400)
            _t.sleep(1.5)
            _settings_at_bottom = True
        y -= 1068
    elif _settings_at_bottom:
        _drag(450, 1300)
        _drag(450, 1300)
        _t.sleep(1.5)
        _settings_at_bottom = False
    tap(360, y)
def open_icon(name):
    global _home_scroll
    if name == "agent":
        import time as _t
        open_icon("settings")
        _t.sleep(1.5)
        tap(360, 936)
        _t.sleep(.6)
        tap(360, 1200)
        return
    if name not in HOME_ICONS:
        fail(f"{name} is not on Home")
    x, y = HOME_ICONS[name]
    wanted = min(HOME_SCROLL_LIMIT, max(0, y - 800))
    while abs(wanted - _home_scroll) >= 20:
        step = max(-500, min(500, wanted - _home_scroll))
        _drag(900, 900-step)
        _home_scroll += step
    tap(x, y - _home_scroll)
'''


def viewer(script, cpio):
    """`script` with VIEWER after its imports, and the icons in its environment."""
    import json
    import os
    names = apps(cpio)
    os.environ["HOME_ICONS"] = json.dumps({n: icon(i, names) for i, n in enumerate(names)})
    os.environ["HOME_SCROLL_LIMIT"] = str(max_scroll(names))
    lines = script.splitlines(keepends=True)
    at = max(i for i, l in enumerate(lines) if l.startswith("import ")) + 1
    return "".join(lines[:at]) + VIEWER + "".join(lines[at:])
