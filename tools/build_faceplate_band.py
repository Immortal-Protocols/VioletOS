"""Rasterize the trusted band's tiny status glyphs without a font engine in Display."""
from pathlib import Path
import json
import sys
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
icons = json.loads((Path(sys.argv[1]) / "handoff/data/icons.json").read_text())
font = ImageFont.truetype(str(ROOT / "apps/lib/violet/fonts/faceplate/SpaceGrotesk-Medium.ttf"), 26)
atlas = bytearray()
for letter in "0123456789:":
    cell = Image.new("L", (20, 32))
    ascent, descent = font.getmetrics()
    ImageDraw.Draw(cell).text((0, round((32 + ascent - descent) / 2)), letter, font=font, fill=255, anchor="ls")
    atlas.extend(cell.tobytes())
for name in ("wifi", "battery"):
    cell = Image.new("L", (256, 256))
    draw = ImageDraw.Draw(cell)
    pitch = 256 / icons["grid"]
    for row, mask in enumerate(icons["icons"][name]):
        for col, state in enumerate(mask):
            if state == "#":
                cx, cy = (col + .5) * pitch, (row + .5) * pitch
                radius = pitch * .25
                draw.ellipse((cx-radius, cy-radius, cx+radius, cy+radius), fill=255)
    atlas.extend(cell.resize((32, 32), Image.Resampling.LANCZOS).tobytes())
# round 22: the island's words, in the caption type (13 at the phone's scale of 2, medium), each
# in a strip WORD_W wide, its first column where the word begins (status_band.rs WORDS)
WORD_W = 160
for word in ("listening", "thinking", "speaking", "pull down"):
    cell = Image.new("L", (WORD_W, 32))
    ascent, descent = font.getmetrics()
    ImageDraw.Draw(cell).text((0, round((32 + ascent - descent) / 2)), word, font=font, fill=255, anchor="ls")
    atlas.extend(cell.tobytes())
    print(word, round(font.getlength(word)))
(ROOT / "system/compositor/faceplate-band.alpha").write_bytes(atlas)
