"""The three real builders' GitHub pictures (faceplate os/data/faces/*.png) as small raw assets for
the app, in the order of FACES in src/pic.rs, RGB (as differences()) over the picture's grey #e8e8e8 where it is
transparent: src/faces.rgb, each 88 x 88 device pixels (44 points, a row on the leaderboard), and
src/faces96.rgb, each 192 x 192 (96 points, the top of a person's page; 9 Dec).
Run: python3 make_faces.py <faceplate>"""
import sys
from pathlib import Path
from PIL import Image

NAMES = ["nskpaun", "wonderdawg", "leanderlorenzo"]


def differences(rgb, side):
    """Each byte less what its neighbours to the left and above suggest (src/pic.rs `colours` adds it back)."""
    row, out = side * 3, bytearray()
    for i, value in enumerate(rgb):
        left = rgb[i - 3] if i % row >= 3 else 0
        up = rgb[i - row] if i >= row else 0
        corner = rgb[i - row - 3] if i % row >= 3 and i >= row else 0
        out.append((value - min(max(left + up - corner, min(left, up)), max(left, up))) & 255)
    return out


faces = Path(sys.argv[1]) / "os/data/faces"
for side, name in ((88, "faces.rgb"), (192, "faces96.rgb")):
    out = bytearray()
    for who in NAMES:
        im = Image.open(faces / f"{who}.png").convert("RGBA")
        # object-fit: cover on a square: the middle square, scaled
        w, h = im.size
        s = min(w, h)
        im = im.crop(((w - s) // 2, (h - s) // 2, (w - s) // 2 + s, (h - s) // 2 + s)).resize((side, side), Image.LANCZOS)
        ground = Image.new("RGBA", im.size, (232, 232, 232, 255))
        out += differences(Image.alpha_composite(ground, im).convert("RGB").tobytes(), side)
    (Path(__file__).resolve().parent / "src" / name).write_bytes(bytes(out))
    print(f"{name}: {len(out)} bytes")
