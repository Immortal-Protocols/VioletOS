"""The genres drawn by hand (faceplate os/genre-sketch.js, round 42) as polylines for the handset:
every SVG path of the table `P` on its 64 grid sampled into points about a unit apart (lines,
cubic curves, arcs), so the handset can draw them with round-capped lines and jitter the points
as the reference's turbulence filter boils them. Writes src/faceplate/sketch_data.rs.

    python3 -I apps/open/music/tools/sketch_data.py [path/to/genre-sketch.js]
"""
import math
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOURCE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.home() / "Desktop/CLAUDE CODE/faceplate/os/genre-sketch.js"
OUT = HERE.parent / "src/faceplate/sketch_data.rs"
STEP = 1.0   # the longest stretch between two points, on 64


def table(js):
    body = js[js.index("const P = {"):js.index("};", js.index("const P = {"))]
    return [(m.group(1) or m.group(2), m.group(3)) for m in re.finditer(r"(?:'([^']+)'|(\w[\w-]*)):\s*'([^']*)'", body)]


def tokens(d):
    for t in re.findall(r"[MmLlHhVvCcSsAaZz]|-?\d*\.?\d+(?:e-?\d+)?", d):
        yield t


def arc(x1, y1, rx, ry, phi, large, sweep, x2, y2):
    """SVG's endpoint arc as points (F.6.5 of the SVG spec)."""
    if rx == 0 or ry == 0:
        return [(x2, y2)]
    c, s = math.cos(math.radians(phi)), math.sin(math.radians(phi))
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    xp, yp = c * dx + s * dy, -s * dx + c * dy
    rx, ry = abs(rx), abs(ry)
    lam = xp * xp / (rx * rx) + yp * yp / (ry * ry)
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp
    den = rx * rx * yp * yp + ry * ry * xp * xp
    k = math.sqrt(max(0, num / den)) * (-1 if large == sweep else 1)
    cxp, cyp = k * rx * yp / ry, -k * ry * xp / rx
    cx, cy = c * cxp - s * cyp + (x1 + x2) / 2, s * cxp + c * cyp + (y1 + y2) / 2
    ang = lambda ux, uy, vx, vy: math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)
    t1 = ang(1, 0, (xp - cxp) / rx, (yp - cyp) / ry)
    dt = ang((xp - cxp) / rx, (yp - cyp) / ry, (-xp - cxp) / rx, (-yp - cyp) / ry)
    if not sweep and dt > 0:
        dt -= 2 * math.pi
    elif sweep and dt < 0:
        dt += 2 * math.pi
    n = max(2, math.ceil(abs(dt) * max(rx, ry) / STEP))
    out = []
    for i in range(1, n + 1):
        t = t1 + dt * i / n
        out.append((cx + c * rx * math.cos(t) - s * ry * math.sin(t), cy + s * rx * math.cos(t) + c * ry * math.sin(t)))
    return out


def cubic(p0, p1, p2, p3):
    length = sum(math.dist(a, b) for a, b in [(p0, p1), (p1, p2), (p2, p3)])
    n = max(2, math.ceil(length / STEP))
    out = []
    for i in range(1, n + 1):
        t = i / n
        u = 1 - t
        out.append(tuple(u ** 3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t ** 3 * d for a, b, c, d in zip(p0, p1, p2, p3)))
    return out


def line(p0, p1):
    n = max(1, math.ceil(math.dist(p0, p1) / STEP))
    return [(p0[0] + (p1[0] - p0[0]) * i / n, p0[1] + (p1[1] - p0[1]) * i / n) for i in range(1, n + 1)]


def polylines(d):
    t = list(tokens(d))
    i, cmd = 0, None
    x = y = sx = sy = 0.0
    last_ctrl = None
    lines, cur = [], []

    def num():
        nonlocal i
        v = float(t[i])
        i += 1
        return v

    def flush():
        nonlocal cur
        if len(cur) > 1:
            lines.append(cur)
        cur = []

    while i < len(t):
        if re.match(r"[A-Za-z]", t[i]):
            cmd = t[i]
            i += 1
            if cmd in "Zz":
                if cur:
                    cur.extend(line((x, y), (sx, sy)))
                x, y = sx, sy
                flush()
                cur = []
                last_ctrl = None
                continue
        rel = cmd.islower()
        C = cmd.upper()
        ox, oy = (x, y) if rel else (0.0, 0.0)
        if C == "M":
            flush()
            x, y = num() + ox, num() + oy
            sx, sy = x, y
            cur = [(x, y)]
            cmd = "l" if rel else "L"   # further pairs are lines
            last_ctrl = None
        elif C == "L":
            nx, ny = num() + ox, num() + oy
            cur.extend(line((x, y), (nx, ny)))
            x, y = nx, ny
            last_ctrl = None
        elif C == "H":
            nx = num() + (x if rel else 0)
            cur.extend(line((x, y), (nx, y)))
            x = nx
            last_ctrl = None
        elif C == "V":
            ny = num() + (y if rel else 0)
            cur.extend(line((x, y), (x, ny)))
            y = ny
            last_ctrl = None
        elif C == "C":
            p1 = (num() + ox, num() + oy)
            p2 = (num() + ox, num() + oy)
            p3 = (num() + ox, num() + oy)
            cur.extend(cubic((x, y), p1, p2, p3))
            last_ctrl, (x, y) = p2, p3
        elif C == "S":
            p1 = (2 * x - last_ctrl[0], 2 * y - last_ctrl[1]) if last_ctrl else (x, y)
            p2 = (num() + ox, num() + oy)
            p3 = (num() + ox, num() + oy)
            cur.extend(cubic((x, y), p1, p2, p3))
            last_ctrl, (x, y) = p2, p3
        elif C == "A":
            rx, ry, phi, large, sweep = num(), num(), num(), num(), num()
            nx, ny = num() + ox, num() + oy
            cur.extend(arc(x, y, rx, ry, phi, int(large), int(sweep), nx, ny))
            x, y = nx, ny
            last_ctrl = None
        else:
            raise SystemExit(f"command {cmd} is not read")
    flush()
    return lines


def main():
    rows = table(SOURCE.read_text())
    out = ["// Written by tools/sketch_data.py from faceplate os/genre-sketch.js: do not edit.",
           "// Every genre's drawing on its 64 grid as polylines, points about a unit apart.",
           "#[rustfmt::skip]",
           "pub const SKETCHES: &[(&str, &[&[(f32, f32)]])] = &["]
    for name, d in rows:
        lines = polylines(d)
        body = ", ".join("&[" + ", ".join(f"({px:.2f}, {py:.2f})" for px, py in pl) + "]" for pl in lines)
        out.append(f'    ("{name}", &[{body}]),')
    out.append("];")
    OUT.write_text("\n".join(out) + "\n")
    print(f"{len(rows)} drawings, {sum(len(polylines(d)) for _, d in rows)} lines, {sum(len(p) for _, d in rows for p in polylines(d))} points -> {OUT}")


main()
