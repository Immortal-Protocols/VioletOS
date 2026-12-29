#!/usr/bin/env python3
"""film22.py OUT.webp ACROSS WIDTH [CROP=x,y,w,h] FILE…: pictures (ppm, png, or raw BGRA of 720 x 1600) in their order on one sheet, for film22 of kit22.js. WIDTH: how wide each of them is on it"""
import sys
from PIL import Image
out, across, w, files = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4:]
crop = None
if files[0].startswith('CROP='): crop = [int(v) for v in files.pop(0)[5:].split(',')]
def pic(f):
    if f.endswith('.raw'): im = Image.frombytes('RGBA', (720, 1600), open(f, 'rb').read()); b, g, r, _ = im.split(); im = Image.merge('RGB', (r, g, b))
    else: im = Image.open(f).convert('RGB')
    return im.crop((crop[0], crop[1], crop[0] + crop[2], crop[1] + crop[3])) if crop else im
ps = [pic(f) for f in files]; h = round(ps[0].height * w / ps[0].width); ps = [p.resize((w, h), Image.LANCZOS) for p in ps]
o = Image.new('RGB', (across * w, (len(ps) + across - 1) // across * h))
for i, p in enumerate(ps): o.paste(p, (i % across * w, i // across * h))
assert o.width <= 16383 and o.height <= 16383, 'a webp is at most 16383 wide and high'
o.save(out, quality=86, method=5); print(out, o.size, len(ps), 'pictures,', across, 'across')
