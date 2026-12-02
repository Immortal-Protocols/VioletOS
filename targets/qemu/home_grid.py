"""Where Home (apps/open/home/src/ui.rs) draws each app's icon, for tests that
tap them: the built-in apps in Home's order, then the image's other titled apps."""

BUILT_IN = ["ladybird", "agent", "music", "bitchat", "settings"]
MAX_APPS = 20
# Home's category shelves (apps/open/home/src/ui.rs `layout`): one row per
# category with apps, each a horizontally scrollable shelf (unscrolled here).
PAD_X, TILE_SZ, COL_GAP = 30, 128, 28
SEC_HEADER_H, ROW_STRIDE, FIRST_ROW_Y = 30, 210, 128

CATEGORIES = [
    {"locomo", "music", "afterglow", "kino", "podcasts", "books", "ladybird", "news", "radio", "wiki", "reader"},
    {"hypernova", "moonlander", "orbit", "stack", "meld", "bastion", "skybreak", "violetcity", "dice", "scorekeeper"},
    {"agent", "violet-repos", "notes", "calendar", "mail", "tasks", "docs", "terminal", "files", "calculator", "tips",
     "wifispeed", "example"},
    None,  # PERSONAL: everything else
    {"buzz", "phone", "contacts", "messages", "signal", "social", "chat"},
]
RANKS = {
    "locomo": 0, "music": 0, "afterglow": 1, "kino": 2, "podcasts": 3, "books": 4, "ladybird": 5,
    "hypernova": 0, "moonlander": 1, "orbit": 2, "stack": 3, "meld": 4, "bastion": 5, "skybreak": 6, "violetcity": 7,
    "agent": 0, "violet-repos": 1, "notes": 2,
    "obskura": 0, "settings": 1, "photosync": 2, "themes": 3, "sounds": 4,
    "buzz": 0, "phone": 1, "contacts": 2,
}


def _category(name):
    for k, names in enumerate(CATEGORIES):
        if names is not None and name in names:
            return k
    return 3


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
    hides `home` and `bitchat`, and prefers `locomo` over `music`."""
    listed = []
    seen = set()
    for n in titled(cpio):
        n = n.strip()
        if not n or n in ("home", "bitchat") or n in seen:
            continue
        seen.add(n)
        listed.append(n)
    if "locomo" in listed:
        listed = [n for n in listed if n != "music"]
    others = [n for n in listed if n not in BUILT_IN]
    return ([n for n in BUILT_IN if n in listed] + others)[:MAX_APPS]


def row_scroll(index, names):
    """How far the shelf holding app `index` scrolls (ui.rs `max_scroll_for`)."""
    cat = _category(names[index])
    n = sum(1 for m in names if _category(m) == cat)
    return max(0, PAD_X + n * TILE_SZ + (n - 1) * COL_GAP + PAD_X - 720)


def icon(index, names):
    """The centre of an app's tile (ui.rs `layout` / `tile_rect`), its shelf
    not scrolled."""
    y = FIRST_ROW_Y
    for cat in range(len(CATEGORIES)):
        idxs = [i for i, n in enumerate(names) if _category(n) == cat]
        if not idxs:
            continue
        idxs.sort(key=lambda i: (RANKS.get(names[i], 20), i))
        if index in idxs:
            slot = idxs.index(index)
            return PAD_X + slot * (TILE_SZ + COL_GAP) + TILE_SZ // 2, y + SEC_HEADER_H + TILE_SZ // 2
        y += ROW_STRIDE
    return PAD_X + TILE_SZ // 2, FIRST_ROW_Y + SEC_HEADER_H + TILE_SZ // 2


# Helpers for the scripted viewers (tools/run.py runs them): put after the
# script's imports. They use the script's own tap(), until() and everything().
VIEWER = r'''
import json as _json, os as _os
HOME_ICONS = _json.loads(_os.environ.get("HOME_ICONS", "{}"))
def home_shown():
    """How many times Home has come to the front (it logs each time)."""
    return everything().count("home: shown") + everything().count("home: ready")
def leave_to_home(press=lambda: tap(100, 113), timeout=10):
    """Do `press` (an app's ‹ Home button by default) and wait for Home."""
    n = home_shown()
    press()
    until("back on Home", lambda: home_shown() > n, timeout)
HOME_ROWS = _json.loads(_os.environ.get("HOME_ROWS", "{}"))
def _drag(x0, x1, y):
    """A finger down at x0, moved to x1 and lifted: Home scrolls the shelf
    there by x0 - x1 (main.rs TOUCH_MOVE)."""
    import time as _t
    for k in range(9):
        x = x0 + (x1 - x0) * k // 8
        _os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
        _t.sleep(.05)
    _os.write(1, bytes(6))
    _t.sleep(.4)
def open_icon(name):
    """Tap an app's icon on Home, scrolling its shelf first: back to its
    start, then just far enough that the tile is whole on screen."""
    if name not in HOME_ICONS:
        fail(f"{name} is not on Home")
    x, y = HOME_ICONS[name]
    most = HOME_ROWS.get(name, 0)
    if most:
        for _ in range(most // 500 + 1):
            _drag(100, 600, y)
        want = min(most, max(0, x + 64 + 30 - 720))
        while want > 0:
            step = min(want, 500)
            _drag(620, 620 - step, y)
            x -= step
            want -= step
    tap(x, y)
'''


def viewer(script, cpio):
    """`script` with VIEWER after its imports, and the icons in its environment."""
    import json
    import os
    names = apps(cpio)
    os.environ["HOME_ICONS"] = json.dumps({n: icon(i, names) for i, n in enumerate(names)})
    os.environ["HOME_ROWS"] = json.dumps({n: row_scroll(i, names) for i, n in enumerate(names)})
    lines = script.splitlines(keepends=True)
    at = max(i for i, l in enumerate(lines) if l.startswith("import ")) + 1
    return "".join(lines[:at]) + VIEWER + "".join(lines[at:])
