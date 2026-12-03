#!/usr/bin/env python3
"""Write the data of Community (apps/open/community/data/), once, by hand.

  tools/community_data.py [--design PATH] [--commit a4d9ef6]

Two files, both read into the application when it is built (it has no network):

  land.bits         which of the 5,600 points of the globe lie on land (HANDOFF round 25,
                    "Community"): point i of an even spiral over the ball, at height
                    1 - (2i + 1) / N and turned 2.39996323 a step, as os/apps/community.js
                    places them; kept where os/earth.js says the point is on land (Natural
                    Earth's land at 1:110 million, os/data/land.json of the design, public
                    domain). One bit a point, the first point in the lowest bit of the first
                    byte. The application computes the points' places itself from their
                    numbers; only the answer "land or not" comes from here.

  contributors.tsv  the project's contributors as `git log origin/main` of this repository
                    names them: the name, how many commits, the time of the last one (Unix
                    seconds, the committer's time: the log knows commits, not pushes), and a
                    place (name, latitude, longitude). No e-mail address is read or written.
                    The log has no places: those columns stay empty, and a contributor
                    without a place has no dot on the globe. A place may be filled in by hand
                    later (only a real one, said by the person themselves).

The design repository is only read (`git show COMMIT:PATH`), never changed.
"""
import argparse
import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "apps/open/community/data"
DESIGN = Path.home() / "Desktop/CLAUDE CODE/faceplate"
N = 5600
STEP = 2.39996323
RAD = math.pi / 180
TAU = math.pi * 2


def unit(lat, lon):
    c = math.cos(lat)
    return (c * math.sin(lon), math.sin(lat), c * math.cos(lon))


def ring(ll):
    """os/earth.js `ring`: the ring's points on the ball, its middle and how far it reaches."""
    n = len(ll) // 2
    v = [unit(ll[i * 2 + 1] * RAD, ll[i * 2] * RAD) for i in range(n)]
    cx, cy, cz = (sum(p[k] for p in v) for k in range(3))
    l = math.sqrt(cx * cx + cy * cy + cz * cz) or 1
    c = (cx / l, cy / l, cz / l)
    least = min([1.0] + [p[0] * c[0] + p[1] * c[1] + p[2] * c[2] for p in v])
    return {"ll": ll, "c": c, "r": math.acos(max(-1.0, min(1.0, least)))}


def holds(r, lon, lat):
    """os/earth.js `holds`: does the ring hold this point (degrees)?"""
    a, inside = r["ll"], False
    j = len(a) - 2
    for i in range(0, len(a), 2):
        x1, y1, x2, y2 = a[i], a[i + 1], a[j], a[j + 1]
        if (y1 > lat) != (y2 > lat) and lon < (x2 - x1) * (lat - y1) / (y2 - y1) + x1:
            inside = not inside
        j = i
    return inside


def land_bits(land):
    rings = [ring(ll) for ll in land]
    bits = bytearray((N + 7) // 8)
    for i in range(N):
        y = 1 - (2 * (i + 0.5)) / N
        lat = math.asin(y)
        lon = ((i * STEP) % TAU + TAU) % TAU - math.pi
        p = unit(lat, lon)
        if any(p[0] * r["c"][0] + p[1] * r["c"][1] + p[2] * r["c"][2] >= math.cos(r["r"]) - 0.001 and holds(r, lon / RAD, lat / RAD) for r in rings):
            bits[i >> 3] |= 1 << (i & 7)
    return bytes(bits)


def contributors():
    log = subprocess.run(["git", "-C", str(ROOT), "log", "origin/main", "--format=%aN%x09%ct"],
                         check=True, capture_output=True, text=True).stdout
    people = {}
    for line in log.splitlines():
        name, _, at = line.partition("\t")
        name = name.strip()
        if not name or not at.strip().isdigit():
            continue
        count, last = people.get(name, (0, 0))
        people[name] = (count + 1, max(last, int(at)))
    head = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", "origin/main"],
                          check=True, capture_output=True, text=True).stdout.strip()
    rows = sorted(people.items(), key=lambda kv: (-kv[1][0], kv[0]))
    lines = [f"# git log origin/main at {head}: name, commits, last commit (unix s), place, latitude, longitude"]
    lines += [f"{name}\t{count}\t{last}\t\t\t" for name, (count, last) in rows]
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--design", default=str(DESIGN))
    parser.add_argument("--commit", default="a4d9ef6")
    args = parser.parse_args()
    raw = subprocess.run(["git", "-C", args.design, "show", f"{args.commit}:os/data/land.json"],
                         check=True, capture_output=True).stdout
    bits = land_bits(json.loads(raw)["land"])
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "land.bits").write_bytes(bits)
    (OUT / "contributors.tsv").write_text(contributors())
    kept = sum(bin(b).count("1") for b in bits)
    print(f"land.bits: {kept} of {N} points on land · contributors.tsv: {(OUT / 'contributors.tsv').read_text().count(chr(10)) - 1} people")


if __name__ == "__main__":
    main()
