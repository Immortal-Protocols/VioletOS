#!/usr/bin/env python3
"""tools/sheet.py OUT.png COLS IMG [IMG ...]: pictures side by side at half size, each labelled with its file's name."""
import sys
from pathlib import Path
from PIL import Image, ImageDraw
out, cols, files = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
ims = [Image.open(f).convert("RGB") for f in files]
w, h = 360, 800
rows = (len(ims) + cols - 1) // cols
sheet = Image.new("RGB", (cols * (w + 10), rows * (h + 30)), (200, 200, 200))
d = ImageDraw.Draw(sheet)
for i, (f, im) in enumerate(zip(files, ims)):
    im = im.resize((w, h))
    x, y = (i % cols) * (w + 10), (i // cols) * (h + 30)
    sheet.paste(im, (x, y + 24))
    d.text((x + 4, y + 6), Path(f).stem, fill=(0, 0, 0))
sheet.save(out)
