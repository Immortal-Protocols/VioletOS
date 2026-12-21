"""Pack the Studio app marks at rest for the compositor. Run after render_marks.mjs."""

from pathlib import Path
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1]
SIDE = 24


def pictures(data):
    assert data[:4] == b"MKP2"
    pos = 6
    for _ in range(struct.unpack_from("<H", data, 4)[0]):
        length = data[pos]
        name = data[pos + 1:pos + 1 + length]
        pos += 1 + length
        side, x, y, w, h, frames, kept = struct.unpack_from("<HhhHHHH", data, pos)
        frame = struct.unpack_from("<H", data, pos + 14)[0]
        pos += 14 + 2 * frames
        size = struct.unpack_from("<I", data, pos)[0]
        pixels = zlib.decompress(data[pos + 4:pos + 4 + size], -15)
        pos += 4 + size
        assert side == 64 and frame < kept and len(pixels) == w * h * kept
        canvas = bytearray(side * side)
        for j in range(h):
            for i in range(w):
                if 0 <= x + i < side and 0 <= y + j < side:
                    canvas[(j + y) * side + x + i] = pixels[(frame * h + j) * w + i]
        yield name, canvas


def pack(pixels):
    # Area sample at 3/8 scale before thresholding to keep thin nib strokes.
    bits = bytearray(SIDE * SIDE // 8)
    for pixel in range(SIDE * SIDE):
        y, x = divmod(pixel, SIDE)
        ink = sum(pixels[((8*y+j)//3)*64 + (8*x+i)//3] for j in range(8) for i in range(8))
        if ink >= 100 * 64:
            bits[pixel // 8] |= 1 << (pixel % 8)
    return bits


if __name__ == "__main__":
    marks = ROOT / "apps/lib/violet/marks/pixels-64.bin"
    out = bytearray()
    for name, pixels in pictures(marks.read_bytes()):
        out.extend(bytes([len(name)]) + name + pack(pixels))
    (ROOT / "runtime/open/notice-marks.bin").write_bytes(out)
