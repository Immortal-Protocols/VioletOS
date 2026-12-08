"""The three real builders' GitHub pictures (faceplate os/data/faces/*.png) as one small raw asset
for the app: each 88 x 88 device pixels (44 points), RGB, over the picture's grey #e8e8e8 where it
is transparent, in the order of FACES in src/pic.rs. Run: python3 make_faces.py <faceplate>"""
import sys
from pathlib import Path
from PIL import Image

NAMES = ["nskpaun", "wonderdawg", "leanderlorenzo"]
SIDE = 88

faces = Path(sys.argv[1]) / "os/data/faces"
out = bytearray()
for name in NAMES:
    im = Image.open(faces / f"{name}.png").convert("RGBA")
    # object-fit: cover on a square: the middle square, scaled
    w, h = im.size
    s = min(w, h)
    im = im.crop(((w - s) // 2, (h - s) // 2, (w - s) // 2 + s, (h - s) // 2 + s)).resize((SIDE, SIDE), Image.LANCZOS)
    ground = Image.new("RGBA", im.size, (232, 232, 232, 255))
    out += Image.alpha_composite(ground, im).convert("RGB").tobytes()
(Path(__file__).resolve().parent / "src/faces.rgb").write_bytes(bytes(out))
print(f"{len(out)} bytes")
