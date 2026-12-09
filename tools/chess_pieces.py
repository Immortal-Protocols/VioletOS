#!/usr/bin/python3
"""Chess's pieces for the phone, from the design's own drawing (tools/chess_pieces.mjs).

    node tools/chess_pieces.mjs build/chess-pieces        (the design's dev server on :4410)
    /usr/bin/python3 tools/chess_pieces.py build/chess-pieces

writes apps/open/chess/pieces.bin: every figure at every size the game shows it, as the browser drew it (the
hand-drawn line roughened by feTurbulence and feDisplacementMap cannot be drawn again the same any other way), as a
premultiplied grey and a coverage per device pixel. Each was drawn twice, once over white and once over black:
coverage = 255 - (white - black), premultiplied grey = black.

The file: "CHP1", u16 count, then per figure: u8 form (0 Studio, 1 Faceplate), u8 set (0 board, 1 bar, 2 took,
3 pick), u8 piece (as chess.js: capitals White), u16 the figure's box side in device px × 100, u16 its phase (the
box's left and top past a whole device pixel, × 100, each a byte), i16 dx, i16 dy (the picture's top-left from the
box's top-left floored to a device pixel), u16 w, u16 h, u32 length, then runs: u8 count, u8 grey, u8 coverage.
"""
import json
import struct
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SETS = {"board": 0, "bar": 1, "took": 2, "pick": 3}
FORMS = {"studio": 0, "faceplate": 1}
# how far round a figure's box the picture is read: the stroke and the displacement reach past the box
MARGIN = 6


def runs(pixels):
    out = bytearray()
    i = 0
    while i < len(pixels):
        j = i
        while j < len(pixels) and j - i < 255 and pixels[j] == pixels[i]:
            j += 1
        out += bytes((j - i, *pixels[i]))
        i = j
    return bytes(out)


def main(folder):
    folder = Path(folder)
    figures = json.loads((folder / "pieces.json").read_text())
    shots = {}
    entries = []
    seen = set()
    for f in figures:
        key = (f["form"], f["set"], f["piece"])
        if key in seen:
            continue
        seen.add(key)
        if f["form"] not in shots:
            shots[f["form"]] = [Image.open(folder / f"{f['form']}-{tone}.png").convert("RGB").load() for tone in ("white", "black")]
        white, black = shots[f["form"]]
        x, y, w, h = (v * 2 for v in f["box"])
        fx, fy = int(x // 1), int(y // 1)
        x0, y0, x1, y1 = fx - MARGIN, fy - MARGIN, int(-(-(x + w) // 1)) + MARGIN, int(-(-(y + h) // 1)) + MARGIN
        grid = {}
        for py in range(y0, y1):
            for px in range(x0, x1):
                wv, bv = white[px, py], black[px, py]
                a = max(0, min(255, 255 - round(sum(wv[c] - bv[c] for c in range(3)) / 3)))
                g = min(a, round(sum(bv) / 3))
                grid[px, py] = (g, a) if a else (0, 0)
        lit = [p for p, v in grid.items() if v[1]]
        bx0, by0 = min(p[0] for p in lit), min(p[1] for p in lit)
        bx1, by1 = max(p[0] for p in lit) + 1, max(p[1] for p in lit) + 1
        if bx0 == x0 or by0 == y0 or bx1 == x1 or by1 == y1:
            raise SystemExit(f"{key}: the figure reaches the edge of what is read ({MARGIN} px round its box)")
        pixels = [grid[px, py] for py in range(by0, by1) for px in range(bx0, bx1)]
        data = runs(pixels)
        phase = (round((x - fx) * 100), round((y - fy) * 100))
        entries.append(struct.pack("<BBBHBBhhHHI", FORMS[f["form"]], SETS[f["set"]], ord(f["piece"]), round(w * 100),
                                   *phase, bx0 - fx, by0 - fy, bx1 - bx0, by1 - by0, len(data)) + data)
    blob = b"CHP1" + struct.pack("<H", len(entries)) + b"".join(entries)
    target = ROOT / "apps/open/chess/pieces.bin"
    target.write_bytes(blob)
    import zlib
    print(f"{len(entries)} figures, {len(blob):,} bytes ({len(zlib.compress(blob, 9)):,} compressed) -> {target.relative_to(ROOT)}")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/chess-pieces")
