"""Rasterize the trusted band's tiny status glyphs without a font engine in Display.

Usage: python3 tools/build_faceplate_band.py   (writes system/compositor/faceplate-band.alpha;
status_band.rs reads its header).

(Version 23, 27 December, late, the owner: "having the percentage inside the bar would be better; besides, either inside or no number, and then lines, not this weird thing with blobs", and of a large
time: "why is it always in this mono font": companion/mac/taste/os-store, 765) The time is in the size of the system's words (14/20, weight 400, tracking -0.0095 em) with figures as they are written, each as
wide as it is, no typewriter's 1, the colon in the middle of their height; so are "LTE" and "No SIM" (kerned: GPOS `kern`). The charge's own figure is 10.8, weight 500. The signs have one weight and
round ends: Wi-Fi a dot and two bows, 1.7 thick. The bolt stands over the middle of the charge while it charges, a little higher than that, with a gap cut round it (28 December: "for charging actually this icon that the
Mac uses while charging is good", 904; the outline is our own). So it is kept as how far each pixel lies from its outline: the bolt and the gap are both read from that.
The body of the charge and the lines of the signal are drawn by Display.

PIL here has no libraqm and fontTools is not installed, so the
font is read here: cmap, GSUB, GPOS, glyf outlines (composites included), and the
outlines filled with the nonzero rule at 16 samples a pixel down and exact coverage across.

Atlas (device px, scale 2), all alpha bytes:
  header 60 bytes: b"FBA7", TIME_W, TIME_H, WIFI_W, WIFI_H, LTE_W, NOSIM_W, BOLT_W, BOLT_H, SMALL_W, SMALL_H, LTE_ADV (u16, 1/16 px), the advance of '0'..'9' and ':' (11 u16, 1/16 px),
                   that of the small '0'..'9' (10 u16, 1/16 px), 2 x 0
  '0'..'9', ':'    each TIME_W x TIME_H (its line box), the pen at column 0, the baseline where CSS puts it in a 20 px line
  the Wi-Fi sign   WIFI_W x WIFI_H
  "LTE", "No SIM"  each its width x TIME_H: the word's advance (its trailing tracking too, as CSS measures it) ends at the
                   strip's right edge
  the bolt         BOLT_W x BOLT_H: 128 on its outline, 32 more for each px outside it, 32 less inside (as far as 0 to 255 go)
  the small '0'..'9', each SMALL_W x SMALL_H: its ink's own height, the pen at column 0
"""
from pathlib import Path
import math
import struct

ROOT = Path(__file__).resolve().parents[1]
SCALE = 2
FONT = ROOT / "apps/lib/violet/fonts/faceplate/Inter-Regular.ttf"
SMALL = ROOT / "apps/lib/violet/fonts/faceplate/Inter-Medium.ttf"


class Font:
    def __init__(self, path):
        d = self.d = path.read_bytes()
        n = struct.unpack(">H", d[4:6])[0]
        self.t = {}
        for i in range(n):
            tag, _, off, ln = struct.unpack(">4sIII", d[12 + 16 * i:28 + 16 * i])
            self.t[tag.decode()] = (off, ln)
        h = self.t["head"][0]
        self.upm = struct.unpack(">H", d[h + 18:h + 20])[0]
        self.long_loca = struct.unpack(">h", d[h + 50:h + 52])[0] == 1
        hh = self.t["hhea"][0]
        self.ascent, self.descent = struct.unpack(">hh", d[hh + 4:hh + 8])
        self.n_hmetrics = struct.unpack(">H", d[hh + 34:hh + 36])[0]
        self.cmap = self._cmap()

    def u16(self, at):
        return struct.unpack(">H", self.d[at:at + 2])[0]

    def i16(self, at):
        return struct.unpack(">h", self.d[at:at + 2])[0]

    def _cmap(self):
        base = self.t["cmap"][0]
        out = {}
        for i in range(self.u16(base + 2)):
            pid, eid, off = struct.unpack(">HHI", self.d[base + 4 + 8 * i:base + 12 + 8 * i])
            sub = base + off
            if self.u16(sub) != 4:
                continue
            segs = self.u16(sub + 6) // 2
            ends, starts = sub + 14, sub + 16 + 2 * segs
            deltas, ranges = starts + 2 * segs, starts + 4 * segs
            for s in range(segs):
                end, start = self.u16(ends + 2 * s), self.u16(starts + 2 * s)
                delta, ro = self.i16(deltas + 2 * s), self.u16(ranges + 2 * s)
                for c in range(start, min(end, 0xfffe) + 1):
                    if ro == 0:
                        g = (c + delta) & 0xffff
                    else:
                        at = ranges + 2 * s + ro + 2 * (c - start)
                        g = self.u16(at)
                        g = (g + delta) & 0xffff if g else 0
                    out.setdefault(c, g)
        return out

    def advance(self, g):
        hm = self.t["hmtx"][0]
        return self.u16(hm + 4 * min(g, self.n_hmetrics - 1))

    def coverage(self, cov):
        """Glyph ids in an OpenType Coverage table, in order."""
        if self.u16(cov) == 1:
            return [self.u16(cov + 4 + 2 * i) for i in range(self.u16(cov + 2))]
        out = []
        for i in range(self.u16(cov + 2)):
            start, end = self.u16(cov + 4 + 6 * i), self.u16(cov + 6 + 6 * i)
            out.extend(range(start, end + 1))
        return out

    def feature_map(self, tag):
        """GSUB single substitutions of feature `tag` (glyph -> glyph)."""
        gsub = self.t["GSUB"][0]
        flist, llist = gsub + self.u16(gsub + 6), gsub + self.u16(gsub + 8)
        lookups = set()
        for i in range(self.u16(flist)):
            ftag = self.d[flist + 2 + 6 * i:flist + 6 + 6 * i].decode()
            if ftag != tag:
                continue
            feat = flist + self.u16(flist + 6 + 6 * i)
            for k in range(self.u16(feat + 2)):
                lookups.add(self.u16(feat + 4 + 2 * k))
        out = {}
        for li in sorted(lookups):
            lk = llist + self.u16(llist + 2 + 2 * li)
            kind = self.u16(lk)
            for k in range(self.u16(lk + 4)):
                st = lk + self.u16(lk + 6 + 2 * k)
                if kind == 7:  # extension
                    kind, st = self.u16(st + 2), st + struct.unpack(">I", self.d[st + 4:st + 8])[0]
                if kind != 1:
                    continue
                cov = self.coverage(st + self.u16(st + 2))
                if self.u16(st) == 1:
                    delta = self.i16(st + 4)
                    out.update({g: (g + delta) & 0xffff for g in cov})
                else:
                    out.update({g: self.u16(st + 6 + 2 * i) for i, g in enumerate(cov)})
        return out

    def kern(self, g1, g2):
        """GPOS `kern` pair adjustment (XAdvance, font units) between g1 and g2: PairPos formats 1
        and 2, in extension lookups too; the first lookup that has the pair decides."""
        gpos = self.t["GPOS"][0]
        flist, llist = gpos + self.u16(gpos + 6), gpos + self.u16(gpos + 8)
        size = lambda fmt: 2 * bin(fmt & 0xff).count("1")
        xadv = lambda at, fmt: self.i16(at + 2 * bin(fmt & 3).count("1")) if fmt & 4 else 0
        lookups = set()
        for i in range(self.u16(flist)):
            if self.d[flist + 2 + 6 * i:flist + 6 + 6 * i] == b"kern":
                feat = flist + self.u16(flist + 6 + 6 * i)
                lookups.update(self.u16(feat + 4 + 2 * k) for k in range(self.u16(feat + 2)))
        for li in sorted(lookups):
            lk = llist + self.u16(llist + 2 + 2 * li)
            for k in range(self.u16(lk + 4)):
                kind, st = self.u16(lk), lk + self.u16(lk + 6 + 2 * k)
                if kind == 9:  # extension
                    kind, st = self.u16(st + 2), st + struct.unpack(">I", self.d[st + 4:st + 8])[0]
                if kind != 2:
                    continue
                cov = self.coverage(st + self.u16(st + 2))
                if g1 not in cov:
                    continue
                vf1, vf2 = self.u16(st + 4), self.u16(st + 6)
                if self.u16(st) == 1:
                    ps = st + self.u16(st + 10 + 2 * cov.index(g1))
                    rec = 2 + size(vf1) + size(vf2)
                    for i in range(self.u16(ps)):
                        if self.u16(ps + 2 + rec * i) == g2:
                            return xadv(ps + 4 + rec * i, vf1)
                else:
                    c1, c2 = self.class_of(st + self.u16(st + 8), g1), self.class_of(st + self.u16(st + 10), g2)
                    v = xadv(st + 16 + (c1 * self.u16(st + 14) + c2) * (size(vf1) + size(vf2)), vf1)
                    if v:
                        return v
        return 0

    def class_of(self, cd, g):
        """The class of glyph g in an OpenType ClassDef table."""
        if self.u16(cd) == 1:
            start, n = self.u16(cd + 2), self.u16(cd + 4)
            return self.u16(cd + 6 + 2 * (g - start)) if start <= g < start + n else 0
        for i in range(self.u16(cd + 2)):
            s, e, c = self.u16(cd + 4 + 6 * i), self.u16(cd + 6 + 6 * i), self.u16(cd + 8 + 6 * i)
            if s <= g <= e:
                return c
        return 0

    def contours(self, g, dx=0.0, dy=0.0, m=(1.0, 0.0, 0.0, 1.0)):
        """The glyph's contours as lists of (x, y, on-curve), in font units."""
        lo = self.t["loca"][0]
        if self.long_loca:
            a, b = struct.unpack(">II", self.d[lo + 4 * g:lo + 4 * g + 8])
        else:
            a, b = 2 * self.u16(lo + 2 * g), 2 * self.u16(lo + 2 * g + 2)
        if a == b:
            return []
        at = self.t["glyf"][0] + a
        n = self.i16(at)
        tr = lambda x, y: (m[0] * x + m[2] * y + dx, m[1] * x + m[3] * y + dy)
        if n < 0:  # composite
            out, p = [], at + 10
            while True:
                flags, gi = self.u16(p), self.u16(p + 2)
                p += 4
                if flags & 1:
                    a1, a2 = self.i16(p), self.i16(p + 2)
                    p += 4
                else:
                    a1, a2 = struct.unpack(">bb", self.d[p:p + 2])
                    p += 2
                sm = (1.0, 0.0, 0.0, 1.0)
                if flags & 8:
                    s = self.i16(p) / 16384
                    sm, p = (s, 0.0, 0.0, s), p + 2
                elif flags & 0x40:
                    sm, p = (self.i16(p) / 16384, 0.0, 0.0, self.i16(p + 2) / 16384), p + 4
                elif flags & 0x80:
                    sm, p = tuple(self.i16(p + 2 * i) / 16384 for i in range(4)), p + 8
                if not flags & 2:
                    raise ValueError("point-matched components are not handled")
                ox, oy = tr(a1, a2)
                mm = (m[0] * sm[0] + m[2] * sm[1], m[1] * sm[0] + m[3] * sm[1], m[0] * sm[2] + m[2] * sm[3], m[1] * sm[2] + m[3] * sm[3])
                out.extend(self.contours(gi, ox, oy, mm))
                if not flags & 0x20:
                    return out
        ends = [self.u16(at + 10 + 2 * i) for i in range(n)]
        count = ends[-1] + 1 if ends else 0
        p = at + 10 + 2 * n
        p += 2 + self.u16(p)
        flags = []
        while len(flags) < count:
            f = self.d[p]
            p += 1
            flags.append(f)
            if f & 8:
                flags.extend([f] * self.d[p])
                p += 1
        flags = flags[:count]

        def coords(short, same):
            vals, v, q = [], 0, p
            for f in flags:
                if f & short:
                    d = self.d[q]
                    q += 1
                    v += d if f & same else -d
                elif not f & same:
                    v += self.i16(q)
                    q += 2
                vals.append(v)
            return vals, q

        xs, p = coords(2, 16)
        ys, p = coords(4, 32)
        out, start = [], 0
        for e in ends:
            out.append([(*tr(xs[i], ys[i]), bool(flags[i] & 1)) for i in range(start, e + 1)])
            start = e + 1
        return out


def flatten(contour, steps=12):
    """A TrueType contour (quadratic, implied on-curve points) as a closed polyline."""
    pts = contour
    if not pts:
        return []
    # start at an on-curve point (or the midpoint of the first two off-curve ones)
    k = next((i for i, p in enumerate(pts) if p[2]), None)
    if k is None:
        a, b = pts[0], pts[1]
        pts = [((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, True)] + pts[1:] + pts[:1]
    else:
        pts = pts[k:] + pts[:k]
    out = [(pts[0][0], pts[0][1])]
    cur, ctrl = (pts[0][0], pts[0][1]), None
    for p in pts[1:] + pts[:1]:
        if p[2]:
            if ctrl is None:
                out.append((p[0], p[1]))
            else:
                for s in range(1, steps + 1):
                    t = s / steps
                    out.append(((1 - t) ** 2 * cur[0] + 2 * (1 - t) * t * ctrl[0] + t * t * p[0],
                                (1 - t) ** 2 * cur[1] + 2 * (1 - t) * t * ctrl[1] + t * t * p[1]))
            cur, ctrl = (p[0], p[1]), None
        else:
            if ctrl is not None:
                mid = ((ctrl[0] + p[0]) / 2, (ctrl[1] + p[1]) / 2)
                for s in range(1, steps + 1):
                    t = s / steps
                    out.append(((1 - t) ** 2 * cur[0] + 2 * (1 - t) * t * ctrl[0] + t * t * mid[0],
                                (1 - t) ** 2 * cur[1] + 2 * (1 - t) * t * ctrl[1] + t * t * mid[1]))
                cur = mid
            ctrl = (p[0], p[1])
    return out


def fill(polys, w, h, ss=16):
    """Coverage (0..1) of each pixel of a w x h cell by the polygons (pixel coordinates, y down),
    nonzero rule: ss samples down each pixel, exact across."""
    edges = []
    for poly in polys:
        for i in range(len(poly)):
            (x0, y0), (x1, y1) = poly[i], poly[(i + 1) % len(poly)]
            if y0 != y1:
                edges.append((x0, y0, x1, y1, 1 if y1 > y0 else -1))
    cov = [[0.0] * w for _ in range(h)]
    for row in range(h):
        acc = cov[row]
        for s in range(ss):
            y = row + (s + 0.5) / ss
            xs = []
            for x0, y0, x1, y1, wnd in edges:
                if (y0 <= y < y1) or (y1 <= y < y0):
                    xs.append((x0 + (y - y0) * (x1 - x0) / (y1 - y0), wnd))
            xs.sort()
            winding = 0
            for i, (x, wnd) in enumerate(xs):
                before = winding
                winding += wnd
                if before == 0 and winding != 0:
                    left = x
                elif before != 0 and winding == 0:
                    span(acc, left, x, 1.0 / ss, w)
    return cov


def span(acc, a, b, weight, w):
    a, b = max(a, 0.0), min(b, float(w))
    if b <= a:
        return
    i, j = int(a), int(b)
    if i == j:
        acc[i] += (b - a) * weight
        return
    acc[i] += (i + 1 - a) * weight
    for k in range(i + 1, min(j, w)):
        acc[k] += weight
    if j < w:
        acc[j] += (b - j) * weight


def glyph_cell(font, g, size, cell_w, cell_h, baseline):
    """Glyph `g` at `size` device px, its pen at column 0 and its baseline at row `baseline`."""
    s = size / font.upm
    polys = [[(x * s, baseline - y * s) for x, y in flatten(c)] for c in font.contours(g)]
    cov = fill(polys, cell_w, cell_h)
    return bytes(min(255, round(v * 255)) for row in cov for v in row)


def ink_box(cell, w, h):
    cols = [x for y in range(h) for x in range(w) if cell[y * w + x] > 8]
    rows = [y for y in range(h) for x in range(w) if cell[y * w + x] > 8]
    return (min(cols), min(rows), max(cols) + 1, max(rows) + 1) if cols else None


def baseline_in(font, size, line):
    """Where CSS puts the baseline in a line box `line` px high (half-leading model)."""
    s = size / font.upm
    content = (font.ascent - font.descent) * s
    return (line - content) / 2 + font.ascent * s


def word_strip(font, text, size, track, line, baseline):
    """`text` at `size` device px, kerned, `track` after every letter: a strip line px high whose
    right edge is where the advance ends (the pen starts at the fraction that puts it there)."""
    gs = [font.cmap[ord(c)] for c in text]
    s = size / font.upm
    advance = sum(font.advance(g) * s + track for g in gs) + sum(font.kern(a, b) * s for a, b in zip(gs, gs[1:]))
    w = math.ceil(advance)
    pen, polys = w - advance, []
    for i, g in enumerate(gs):
        polys += [[(pen + x * s, baseline - y * s) for x, y in flatten(c)] for c in font.contours(g)]
        pen += font.advance(g) * s + track + (font.kern(g, gs[i + 1]) * s if i + 1 < len(gs) else 0)
    cov = fill(polys, w, line)
    return w, advance, bytes(min(255, round(v * 255)) for row in cov for v in row)


def oriented(poly):
    """The polygon turning one way (positive area), so that shapes laid together add up."""
    area = sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(poly, poly[1:] + poly[:1]))
    return poly if area > 0 else poly[::-1]


def circle(cx, cy, r, n=48):
    return oriented([(cx + r * math.cos(2 * math.pi * k / n), cy + r * math.sin(2 * math.pi * k / n)) for k in range(n)])


def arc_stroke(x0, y0, x1, r, width, scale):
    """An SVG arc from (x0, y0) to (x1, y0) of radius r over the top (sweep 1, small), stroked
    `width` wide with round ends, in device px."""
    cx, cy = (x0 + x1) / 2, y0 + math.sqrt(r * r - ((x1 - x0) / 2) ** 2)
    a0, a1 = math.atan2(y0 - cy, x0 - cx), math.atan2(y0 - cy, x1 - cx)
    n, h = 48, width / 2
    angles = [a0 + (a1 - a0) * k / n for k in range(n + 1)]
    ring = [((cx + (r + h) * math.cos(a)) * scale, (cy + (r + h) * math.sin(a)) * scale) for a in angles]
    ring += [((cx + (r - h) * math.cos(a)) * scale, (cy + (r - h) * math.sin(a)) * scale) for a in reversed(angles)]
    return [oriented(ring), circle(x0 * scale, y0 * scale, h * scale), circle(x1 * scale, y0 * scale, h * scale)]


#: The bolt (points), 9.3 by 14.6: BOLT25 of companion/mac/taste/os-store/v25/line25.js. Its cell, twice as many px: the bolt in the middle, and room for the gap at its sides (over and under the body there is nothing to cut).
BOLT = [(6.15, 0), (0, 8.3), (4.25, 8.3), (3.05, 14.6), (9.3, 6.15), (5, 6.15)]
BOLT_CELL = (24, 30)


def from_outline(poly, x, y):
    """How far (x, y) lies from the polygon's outline; under 0 inside of it."""
    least, inside = math.inf, False
    for (x0, y0), (x1, y1) in zip(poly, poly[1:] + poly[:1]):
        dx, dy = x1 - x0, y1 - y0
        t = max(0.0, min(1.0, ((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)))
        least = min(least, math.hypot(x - x0 - t * dx, y - y0 - t * dy))
        if (y0 <= y) != (y1 <= y) and x < x0 + (y - y0) * dx / dy:
            inside = not inside
    return -least if inside else least


def bolt_cell():
    w, h = BOLT_CELL
    left, top = (w - 9.3 * SCALE) / 2, (h - 14.6 * SCALE) / 2
    poly = [(left + x * SCALE, top + y * SCALE) for x, y in BOLT]
    return bytes(max(0, min(255, round(128 + 32 * from_outline(poly, x + 0.5, y + 0.5)))) for y in range(h) for x in range(w))


def main():
    font = Font(FONT)
    glyph = lambda c: font.cmap[ord(c)]
    alpha = lambda cov: bytes(min(255, round(v * 255)) for row in cov for v in row)
    size, line = 14 * SCALE, 20 * SCALE
    track = -0.0095 * size
    advs = [font.advance(glyph(c)) * size / font.upm + track for c in "0123456789:"]
    base = baseline_in(font, size, line)
    w = math.ceil(max(advs)) + 1
    lte_w, lte_adv, lte = word_strip(font, "LTE", size, track, line, base)
    nosim_w, nosim_adv, nosim = word_strip(font, "No SIM", size, track, line, base)
    # Wi-Fi, 17 x 13: the dot 1.45 round at (8.5, 11.2), the bows round it, 5.2 and 9.55 from it, 45 degrees each way
    wifi_w, wifi_h = 17 * SCALE, 13 * SCALE
    bow = lambda r, a: arc_stroke(8.5 - r * math.sin(a), 11.3 - r * math.cos(a), 8.5 + r * math.sin(a), r, 1.7, SCALE)
    wifi = fill(bow(5.2, 0.78) + bow(9.55, 0.79) + [circle(8.5 * SCALE, 11.2 * SCALE, 1.45 * SCALE)], wifi_w, wifi_h)
    bolt_w, bolt_h = BOLT_CELL
    # the figure in the charge
    small, small_size = Font(SMALL), 10.8 * SCALE
    small_track = -0.015 * small_size
    small_advs = [small.advance(small.cmap[ord(c)]) * small_size / small.upm + small_track for c in "0123456789"]
    small_w, small_h = math.ceil(max(small_advs)) + 1, 18
    atlas = bytearray(b"FBA7" + struct.pack("<10BH", w, line, wifi_w, wifi_h, lte_w, nosim_w, bolt_w, bolt_h, small_w, small_h, round(lte_adv * 16)))
    atlas += struct.pack("<21H2x", *(round(a * 16) for a in advs + small_advs))
    assert len(atlas) == 60, len(atlas)
    # (it stands on the line, as high as small letters; between figures it belongs in the middle of their height)
    high = lambda c: (lambda b: b[3] - b[1])(ink_box(glyph_cell(font, glyph(c), size, w, line, base), w, line))
    up = {":": round((high("0") - high(":")) / 2)}
    for c in "0123456789:":
        cell = glyph_cell(font, glyph(c), size, w, line, base - up.get(c, 0))
        atlas.extend(cell)
        print(f"{c!r}: ink {ink_box(cell, w, line)}")
    for part in (alpha(wifi), lte, nosim, bolt_cell()):
        atlas.extend(part)
    for c in "0123456789":
        cell = glyph_cell(small, small.cmap[ord(c)], small_size, small_w, small_h, small_h - 1.15)
        atlas.extend(cell)
        print(f"small {c!r}: ink {ink_box(cell, small_w, small_h)}")
    print(f"advances {' '.join(f'{a:.2f}' for a in advs)}, cell {w}x{line}, baseline {base:.3f}; small {' '.join(f'{a:.2f}' for a in small_advs)}, cell {small_w}x{small_h}; LTE {lte_adv:.3f}, No SIM {nosim_adv:.3f}; {len(atlas)} bytes")
    (ROOT / "system/compositor/faceplate-band.alpha").write_bytes(atlas)


if __name__ == "__main__":
    main()
