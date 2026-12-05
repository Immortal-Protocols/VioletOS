"""Pack the design's map file (Faceplate os/data/map.json) as the handset's offline map set (.vmap).

    git -C <faceplate> show f0176a7:os/data/map.json > map.json
    python3 -I tools/lastbook_map.py map.json apps/lib/atlas/maps/berlin.vmap

Round 23 of the design draws Lastbook's own map set: the centre of its Berlin region (DE-BE),
13.385-13.425 E, 52.505-52.535 N, made by the design's tools/map/lastbook.py from a Lastbook
SQLite set. That file holds what the reference draws, already chosen and simplified (the paths
inside courtyards left out, Lastbook's classes put in the reference's layers and ranks), in half
metres from its centre. This script turns it back into Lastbook's own form (a feat/poi SQLite
with delta-encoded geometry in millionths of a degree) and packs that with tools/pack_lastbook.py,
so the handset reads the very shapes and points the reference draws.

The half metres are undone with the design's own constants (tools/map/lastbook.py: x east with
cos(lat0) * 111320 m a degree, y north with 110574 m a degree), so the points stand where they
are on the earth. Map data (c) OpenStreetMap contributors, ODbL 1.0 (see apps/lib/atlas/maps/NOTICE).
"""
import argparse
import json
import math
from pathlib import Path
import sqlite3
import struct
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pack_lastbook import pack  # noqa: E402

# the six widths of the reference back to one class of Lastbook's each (the port ranks them again: ground.rs)
ROAD = {0: "path", 1: "service", 2: "residential", 3: "secondary", 4: "primary", 5: "motorway"}
STREAM = {1: "stream", 2: "river"}


def convert(source, output):
    data = json.loads(Path(source).read_text(encoding="utf-8"))
    meta = data["meta"]
    lat0, lon0 = float(meta["lat"]), float(meta["lon"])
    if "Lastbook" not in meta.get("source", "") or "OpenStreetMap" not in meta.get("source", ""):
        raise ValueError("Not a Lastbook map file with its OpenStreetMap attribution: " + meta.get("source", ""))
    kx, ky = math.cos(math.radians(lat0)) * 111320.0, 110574.0

    def micro(x, y):
        return (round((lon0 + x / 2 / kx) * 1e6), round((lat0 + y / 2 / ky) * 1e6))

    def geom(flat):
        pts = [micro(flat[i], flat[i + 1]) for i in range(0, len(flat) - 1, 2)]
        ints, last = [1, len(pts)], (0, 0)
        for i, p in enumerate(pts):
            ints += list(p) if i == 0 else [p[0] - last[0], p[1] - last[1]]
            last = p
        lons, lats = [p[0] / 1e6 for p in pts], [p[1] / 1e6 for p in pts]
        return struct.pack(f"<{len(ints)}i", *ints), (min(lons), max(lons), min(lats), max(lats))

    with tempfile.TemporaryDirectory() as work:
        stage = Path(work) / "set.sqlite"
        with sqlite3.connect(stage) as db:
            db.executescript("""CREATE TABLE feat(id INTEGER PRIMARY KEY,layer TEXT,cls TEXT,name TEXT,minz INT,geom BLOB);
                CREATE VIRTUAL TABLE feat_idx USING rtree(id,minx,maxx,miny,maxy,minz,maxz);
                CREATE TABLE poi(id INTEGER PRIMARY KEY,cls TEXT,name TEXT,lon REAL,lat REAL);
                CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT);""")
            db.executemany("INSERT INTO meta VALUES(?,?)", [("bounds", ",".join(map(str, meta.get("bounds", [])))), ("source", meta["source"]), ("name", meta.get("name", ""))])

            def feat(layer, cls, name, flat):
                if len(flat) < 4:
                    return
                blob, (w, e, s, n) = geom(flat)
                key = db.execute("INSERT INTO feat(layer,cls,name,minz,geom) VALUES(?,?,?,0,?)", (layer, cls, name, blob)).lastrowid
                db.execute("INSERT INTO feat_idx VALUES(?,?,?,?,?,0,0)", (key, w, e, s, n))

            # in the order the reference draws them
            for cls, flat in data["land"]:
                feat("land", cls, "", flat)
            for flat in data["water"]:
                feat("water", "water", "", flat)
            for rank, flat in data["streams"]:
                feat("river", STREAM.get(rank, "stream"), "", flat)
            for flat in data["bldg"]:
                feat("building", "building", "", flat)
            for rank, name, flat in data["roads"]:
                feat("road", ROAD[rank], name, flat)
            for flat in data["rail"]:
                feat("rail", "rail", "", flat)
            # names on the map, then the points in the reference's own kinds ("food shop", "chemist")
            for cls, name, x, y in data["places"]:
                lon, lat = micro(x, y)
                db.execute("INSERT INTO poi(cls,name,lon,lat) VALUES(?,?,?,?)", (cls, name, lon / 1e6, lat / 1e6))
            for _layer, kind, name, x, y in data["pois"]:
                lon, lat = micro(x, y)
                db.execute("INSERT INTO poi(cls,name,lon,lat) VALUES(?,?,?,?)", (kind, name, lon / 1e6, lat / 1e6))
            db.commit()
        db.close()
        pack(stage, output)
    Path(output).chmod(0o644)  # read by everyone, like the rest of the tree (pack stages it private)
    counts = {k: len(v) for k, v in data.items() if isinstance(v, list)}
    print(counts, Path(output).stat().st_size, "bytes")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("source", type=Path)
    p.add_argument("output", type=Path)
    a = p.parse_args()
    convert(a.source, a.output)
