"""Where Home (apps/open/home/src/ui.rs) draws each app's icon, for tests that
tap them: the built-in apps in Home's order, then the image's other titled apps."""

BUILT_IN = ["ladybird", "bitchat", "agent", "settings"]
MAX_APPS = 20
# Home's layout (ui.rs): up to four apps in the dock, the rest in a 4-column grid.
DOCK = ["agent", "locomo", "bitchat", "settings"]
DOCK_RECT = (24, 1390, 696, 1564)
GRID_COLS = [106, 275, 445, 614]
GRID_TOP, GRID_ROW_H = 340, 210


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
    """Home's apps in its order (ui.rs `apps`): the built-in ones present, then
    the others; Home hides its own icon and prefers Locomo when both music apps are installed."""
    listed = titled(cpio)
    others = [n for n in listed if n not in BUILT_IN and n != "home" and not (n == "music" and "locomo" in listed)]
    return ([n for n in BUILT_IN if n in listed] + others)[:MAX_APPS]


def icon(index, names):
    """The centre of an app's icon (ui.rs `centre`): in the dock or the grid."""
    dock = [names.index(n) for n in DOCK if n in names][:4]
    if index in dock:
        step = (DOCK_RECT[2] - DOCK_RECT[0] - 32) // len(dock)
        return DOCK_RECT[0] + 16 + step * dock.index(index) + step // 2, (DOCK_RECT[1] + DOCK_RECT[3]) // 2
    pos = sum(1 for i in range(index) if i not in dock)
    return GRID_COLS[pos % 4], GRID_TOP + (pos // 4) * GRID_ROW_H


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
