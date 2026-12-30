#!/usr/bin/env python3
"""Trim a TrueType font for the phone: every glyph a character of the kept ranges reaches
(and the parts of composite glyphs) keeps its outline; every other glyph's outline is emptied.
Nothing else changes: the glyph numbers, the cmap, the metrics and the other tables stay as
they are, so text that uses a kept character is drawn exactly as before.

Why: fontdue parses every glyph's outline when an application starts. The Faceplate faces
carry 968 glyphs of which the system's text reaches about half; the rest (alternates, other
scripts) cost each application's start for nothing (`start:` lines in the log).

    tools/font_trim.py IN.ttf OUT.ttf      (tools/build_initfs.py calls `trim(bytes)`)
"""
import struct
import sys

# what the system's text can reach: Latin with its extensions (Vietnamese too), the
# combining marks, punctuation, currency, letterlike symbols, arrows, maths, shapes
KEEP_EN = [(0x0000, 0x036F), (0x1E00, 0x1EFF), (0x2000, 0x206F), (0x20A0, 0x20CF), (0x2100, 0x214F),
           (0x2190, 0x21FF), (0x2200, 0x22FF), (0x2300, 0x23FF), (0x25A0, 0x25FF), (0x2600, 0x26FF),
           (0xFB00, 0xFB06), (0xFFFD, 0xFFFD)]
# Japanese text: punctuation and iteration marks, kana with combining voicing marks,
# kanji and compatibility ideographs, fullwidth and halfwidth forms, circled digits
KEEP_JA_EXTRA = [(0x2460, 0x24FF), (0x2500, 0x257F), (0x3000, 0x303F), (0x3040, 0x309F),
                 (0x30A0, 0x30FF), (0x31F0, 0x31FF), (0x3200, 0x33FF), (0x3400, 0x4DBF),
                 (0x4E00, 0x9FFF), (0xF900, 0xFAFF), (0xFF00, 0xFFEF)]
KEEP = KEEP_EN
PROFILES = {"en": KEEP_EN, "ja": KEEP_EN + KEEP_JA_EXTRA}


def _tables(d):
    n = struct.unpack(">H", d[4:6])[0]
    out = {}
    for i in range(n):
        tag, _cs, off, ln = struct.unpack(">4sIII", d[12 + 16 * i:28 + 16 * i])
        out[tag.decode("latin-1")] = (off, ln)
    return out


def _cmap(d, t):
    off, _ = t["cmap"]
    n = struct.unpack(">H", d[off + 2:off + 4])[0]
    m = {}
    for i in range(n):
        pid, eid, so = struct.unpack(">HHI", d[off + 4 + 8 * i:off + 12 + 8 * i])
        if not (pid == 0 or (pid == 3 and eid in (1, 10))):
            continue  # Unicode subtables only; a legacy encoding would map other codepoints
        s = off + so
        fmt = struct.unpack(">H", d[s:s + 2])[0]
        if fmt == 4:
            segx2 = struct.unpack(">H", d[s + 6:s + 8])[0]
            seg = segx2 // 2
            ends = struct.unpack(">%dH" % seg, d[s + 14:s + 14 + segx2])
            starts = struct.unpack(">%dH" % seg, d[s + 16 + segx2:s + 16 + 2 * segx2])
            deltas = struct.unpack(">%dh" % seg, d[s + 16 + 2 * segx2:s + 16 + 3 * segx2])
            ro = s + 16 + 3 * segx2
            ros = struct.unpack(">%dH" % seg, d[ro:ro + segx2])
            for k in range(seg):
                for c in range(starts[k], ends[k] + 1):
                    if c == 0xFFFF:
                        continue
                    if ros[k] == 0:
                        g = (c + deltas[k]) & 0xFFFF
                    else:
                        a = ro + 2 * k + ros[k] + 2 * (c - starts[k])
                        g = struct.unpack(">H", d[a:a + 2])[0]
                        if g:
                            g = (g + deltas[k]) & 0xFFFF
                    m[c] = g
        elif fmt == 12:
            ng = struct.unpack(">I", d[s + 12:s + 16])[0]
            for k in range(ng):
                a, b, g = struct.unpack(">III", d[s + 16 + 12 * k:s + 28 + 12 * k])
                for c in range(a, b + 1):
                    m[c] = g + c - a
    return m


def trim(d, keep=None):
    """The font with the outlines of unreached glyphs emptied; the same bytes if it cannot be
    read as a glyf font."""
    t = _tables(d)
    if not all(k in t for k in ("glyf", "loca", "head", "maxp", "cmap")):
        return d
    long_loca = struct.unpack(">h", d[t["head"][0] + 50:t["head"][0] + 52])[0] == 1
    count = struct.unpack(">H", d[t["maxp"][0] + 4:t["maxp"][0] + 6])[0]
    lo, _ = t["loca"]
    if long_loca:
        loca = list(struct.unpack(">%dI" % (count + 1), d[lo:lo + 4 * (count + 1)]))
    else:
        loca = [2 * v for v in struct.unpack(">%dH" % (count + 1), d[lo:lo + 2 * (count + 1)])]
    go, _ = t["glyf"]
    glyph = lambda g: d[go + loca[g]:go + loca[g + 1]]
    ranges = KEEP if keep is None else keep
    keep = {0} | {g for c, g in _cmap(d, t).items() if any(a <= c <= b for a, b in ranges) and g < count}
    # the parts of composite glyphs are kept with them
    todo = list(keep)
    while todo:
        g = glyph(todo.pop())
        if len(g) < 10 or struct.unpack(">h", g[:2])[0] >= 0:
            continue
        at = 10
        while True:
            flags, part = struct.unpack(">HH", g[at:at + 4])
            if part not in keep and part < count:
                keep.add(part)
                todo.append(part)
            at += 4 + (4 if flags & 0x0001 else 2)
            at += 8 if flags & 0x0080 else 4 if flags & 0x0040 else 2 if flags & 0x0008 else 0
            if not flags & 0x0020:
                break
    glyf = bytearray()
    new = []
    for g in range(count):
        new.append(len(glyf))
        if g in keep:
            glyf += glyph(g)
            glyf += b"\0" * (-len(glyf) % 4)
    new.append(len(glyf))
    if long_loca:
        loca_bytes = struct.pack(">%dI" % (count + 1), *new)
    else:
        if new[-1] // 2 > 0xFFFF:
            return d
        loca_bytes = struct.pack(">%dH" % (count + 1), *[v // 2 for v in new])
    # the file again, every table where it was in the directory's order, glyf and loca new
    n = struct.unpack(">H", d[4:6])[0]
    entries = []
    for i in range(n):
        tag, cs, off, ln = struct.unpack(">4sIII", d[12 + 16 * i:28 + 16 * i])
        body = {b"glyf": bytes(glyf), b"loca": loca_bytes}.get(tag, d[off:off + ln])
        entries.append((tag, body))
    out = bytearray(d[:12 + 16 * n])
    at = len(out)
    at += -at % 4
    out += b"\0" * (at - len(out))
    for i, (tag, body) in enumerate(entries):
        padded = body + b"\0" * (-len(body) % 4)
        cs = sum(struct.unpack(">%dI" % (len(padded) // 4), padded)) & 0xFFFFFFFF
        struct.pack_into(">4sIII", out, 12 + 16 * i, tag, cs, len(out), len(body))
        out += padded
    return bytes(out)


def kept(d):
    """How many glyphs keep an outline, of how many."""
    t = _tables(d)
    count = struct.unpack(">H", d[t["maxp"][0] + 4:t["maxp"][0] + 6])[0]
    long_loca = struct.unpack(">h", d[t["head"][0] + 50:t["head"][0] + 52])[0] == 1
    lo, _ = t["loca"]
    if long_loca:
        loca = struct.unpack(">%dI" % (count + 1), d[lo:lo + 4 * (count + 1)])
    else:
        loca = [2 * v for v in struct.unpack(">%dH" % (count + 1), d[lo:lo + 2 * (count + 1)])]
    return sum(1 for g in range(count) if loca[g + 1] > loca[g]), count


if __name__ == "__main__":
    args = sys.argv[1:]
    profile = "en"
    if len(args) >= 2 and args[0] == "--profile":
        profile, args = args[1], args[2:]
    src = open(args[0], "rb").read()
    out = trim(src, PROFILES[profile])
    open(args[1], "wb").write(out)
    print(f"[{profile}] {args[0]}: {len(src)} -> {len(out)} bytes, outlines {kept(src)} -> {kept(out)}")
