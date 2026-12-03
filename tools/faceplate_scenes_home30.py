"""An application landing in its tile on Home (round 30, the close): pictures on the Mac.

The runtime closes an application into the tile Home shows for it now (Home tells it where
every tile stands when something comes in front: /tmp/.home-tiles), and on the frame it lands
tells Home (a lifecycle event, value 6: x and y the tile's middle, `code` how far the tile gives
way in ten-thousandths). Home then draws that tile giving way and coming back
(apps/open/home/src/land.rs). There is no picture of it in the handoff (the reference closes
into the tile and stops), so these are not compared with one: they are kept to be looked at.

  /usr/bin/python3 tools/faceplate_scenes_home30.py [TARGET_DIR]

TARGET_DIR: where Home was built for the Mac (`VIOLET_MAC_HOST=1 cargo build --release -p home
--target-dir ...`), by default build/open-cargo-host. For a few tiles (a full one, a half one,
a row) it writes build/faceplate-host/home30-land-NAME-MS.png at 0 (Home as the app lands), 45
(the tile at its deepest), 120 and 400 ms, and prints, for each, how far the tile's box has
come in from its own edges (device pixels), read from the picture.
"""
import json
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

LIFECYCLE, GAINED, LOST, LANDED = 7, 1, 2, 6
TILES = Path("/tmp/.home-tiles")
MOMENTS = (0, 45, 120, 400)

# (tools/faceplate_host.py collects the SCENES of every faceplate_scenes_*.py and compares each
# with a picture of the handoff: the landing has none, so it is not one of them)
SCENES = {}


def tiles(session):
    """Where Home says its tiles are: it tells when something comes in front of it."""
    if TILES.exists():
        TILES.unlink()
    session.send(LIFECYCLE, value=LOST)
    for _ in range(50):
        time.sleep(.02)
        if TILES.exists() and TILES.read_text().strip():
            break
    out = {}
    for line in TILES.read_text().splitlines():
        path, x, y, w, h = line.split()
        out[path.rsplit("/", 1)[-1]] = tuple(int(v) for v in (x, y, w, h))
    session.send(LIFECYCLE, value=GAINED)
    session.settle(quiet=.5)
    return out


def inset(raw, rect, ground):
    """How far in from its box's left edge, at its middle row, the tile's own colour begins."""
    import struct
    x, y, w, h = rect
    row = y + h // 2
    W = 720
    for d in range(0, w // 4):
        b, g, r, _ = struct.unpack_from("4B", raw, (row * W + x + d) * 4)
        if abs(r - ground[0]) + abs(g - ground[1]) + abs(b - ground[2]) > 24:
            return d
    return None


def main():
    import faceplate_host as host
    if len(sys.argv) > 1:
        host.BIN = Path(sys.argv[1]) / "release"
    host.OUT.mkdir(parents=True, exist_ok=True)
    from PIL import Image
    layout = {"order": [], "hidden": [], "sizes": {}}
    from faceplate_scenes import CATALOG
    session = host.Session("home", settings={"fp.reduce": "on"}, catalog=CATALOG, files={"home.layout": json.dumps(layout)})
    try:
        session.settle()
        where = tiles(session)
        print("tiles:", ", ".join(f"{n} {r}" for n, r in where.items()))
        rest = session.picture()
        # the ground: the pixel just outside the first tile's left edge
        import struct
        fx, fy, fw, fh = next(iter(where.values()))
        b, g, r, _ = struct.unpack_from("4B", rest, ((fy + fh // 2) * 720 + fx - 4) * 4)
        ground = (r, g, b)
        by_size = {}
        for name, rect in where.items():
            by_size.setdefault((rect[2], rect[3]), (name, rect))
        for name, rect in list(by_size.values())[:3]:
            x, y, w, h = rect
            if y < 0 or y + h > 1600:
                continue
            session.send(LIFECYCLE, x=x + w // 2, y=y + h // 2, value=LANDED, code=300)
            began = time.time()
            report = []
            for ms in MOMENTS:
                time.sleep(max(0.0, began + ms / 1000 - time.time()))
                raw = session.picture()
                Image.frombytes("RGBA", (720, 1600), raw, "raw", "BGRA").convert("RGB").save(host.OUT / f"home30-land-{name}-{ms}.png")
                report.append(f"{ms} ms: in by {inset(raw, rect, ground)}")
            print(f"{name} {w}x{h}: " + " · ".join(report))
            session.settle(quiet=.5)
        print("log:", *[l for l in session.log if "landing" in l], sep="\n  ")
    finally:
        session.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
