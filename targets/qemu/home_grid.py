"""Where Home (apps/open/home/src/ui.rs) draws each app's icon, for tests that
tap them: the built-in apps in Home's order, then the image's other titled apps."""

BUILT_IN = ["ladybird", "agent", "music", "bitchat", "settings"]
MAX_APPS = 20
# Home's Swiss Editorial categorized grid (apps/open/home/src/ui.rs).
PAD_X, COLS, TILE_SZ, COL_GAP = 34, 4, 136, 36
ROW_STEP, SEC_HEADER_H, SEC_GAP = 196, 44, 24

ENTERTAINMENT = {"locomo", "music", "afterglow"}
GAMES = {"hypernova", "moonlander", "orbit", "stack", "skybreak", "violetcity"}
RANKS = {
    "locomo": 0, "music": 0, "afterglow": 1,
    "hypernova": 0, "moonlander": 1, "orbit": 2, "stack": 3, "skybreak": 4, "violetcity": 5,
    "violet-repos": 0, "agent": 1, "obskura": 2, "buzz": 3, "settings": 4,
}


def _category(name):
    if name in ENTERTAINMENT:
        return 0
    if name in GAMES:
        return 1
    return 2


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


def icon(index, names):
    """The centre of an app's tile (ui.rs `layout` / `tile_rect`)."""
    y = 112
    for cat in (0, 1, 2):
        idxs = [i for i, n in enumerate(names) if _category(n) == cat]
        if not idxs:
            continue
        idxs.sort(key=lambda i: (RANKS.get(names[i], 10), i))
        y += SEC_HEADER_H
        for slot, app_idx in enumerate(idxs):
            if app_idx == index:
                col, row = slot % COLS, slot // COLS
                x0 = PAD_X + col * (TILE_SZ + COL_GAP)
                y0 = y + row * ROW_STEP
                return x0 + TILE_SZ // 2, y0 + TILE_SZ // 2
        rows = (len(idxs) + COLS - 1) // COLS
        y += rows * ROW_STEP + SEC_GAP
    return PAD_X + TILE_SZ // 2, 112 + SEC_HEADER_H + TILE_SZ // 2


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
def open_icon(name):
    """Tap an app's icon on Home."""
    if name not in HOME_ICONS:
        fail(f"{name} is not on Home")
    tap(*HOME_ICONS[name])
'''


def viewer(script, cpio):
    """`script` with VIEWER after its imports, and the icons in its environment."""
    import json
    import os
    names = apps(cpio)
    os.environ["HOME_ICONS"] = json.dumps({n: icon(i, names) for i, n in enumerate(names)})
    lines = script.splitlines(keepends=True)
    at = max(i for i, l in enumerate(lines) if l.startswith("import ")) + 1
    return "".join(lines[:at]) + VIEWER + "".join(lines[at:])
