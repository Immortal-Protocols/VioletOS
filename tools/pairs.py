#!/usr/bin/env python3
"""tools/pairs.py OUT.png DIR SCENE ...: the design and the phone of each scene (DIR/<scene>-pair.png) side by side, half size."""
import sys
from PIL import Image
out, d, names = sys.argv[1], sys.argv[2], sys.argv[3:]
ims = [Image.open(f'{d}/{n}-pair.png').crop((0, 0, 1460, 1600)).resize((730, 800)) for n in names]
sheet = Image.new('RGB', (740 * len(ims), 800), 'white')
for i, im in enumerate(ims):
    sheet.paste(im, (i * 740, 0))
sheet.save(out)
