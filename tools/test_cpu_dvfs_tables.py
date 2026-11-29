"""Host test of tools/cpu_dvfs_tables.py: finding the vendor kernel's tables."""
import gzip
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cpu_dvfs_tables as t


def table(top_khz, bottom_khz):
    """Sixteen (kHz, 10 uV) pairs, fastest first, as the kernel lays them out."""
    step = (top_khz - bottom_khz) // 15
    return [(top_khz - i * step, 111875 - i * 3437) for i in range(16)]


def image(corrupt=False):
    """A fake kernel image: padding, 27 tables, the opp_tbls array, the dividers."""
    body = bytearray(b"\0" * 0x100)
    starts = []
    for i in range(27):
        top, bottom = [(2_001_000, 900_000), (1_500_000, 400_000), (1_048_000, 300_000)][i // 9]
        starts.append(len(body))
        for khz, v in table(top, bottom):
            body += struct.pack("<II", khz, v)
    for s in starts:
        body += struct.pack("<II", t.LOAD + s, 16)
    for i in range(27):
        for j in range(16):
            khz = table(*[(2_001_000, 900_000), (1_500_000, 400_000), (1_048_000, 300_000)][i // 9])[j][0]
            post = 1 if khz >= 1_600_000 else 2 if khz >= 800_000 else 4
            clk = 2 if khz < 400_000 else 1
            body += bytes([post, clk])
    if corrupt:
        struct.pack_into("<I", body, 0x108, 2_500_000)  # a table no longer falls
    return bytes(body)


def boot_image(kernel):
    payload = b"\0" * 64 + gzip.compress(kernel) + b"trailing zImage bytes"
    header = bytearray(2048)
    header[:8] = b"ANDROID!"
    struct.pack_into("<I", header, 8, len(payload))
    struct.pack_into("<I", header, 36, 2048)
    return bytes(header) + payload


class Tables(unittest.TestCase):
    def test_finds_the_tables_and_reverses_them(self):
        found = t.find(t.kernel_image(boot_image(image())))
        self.assertEqual(len(found), 27)
        domain, level, points = found[4]
        self.assertEqual((domain, level), ("L", 4))
        self.assertEqual(points[0][0], 900_000 + 0)  # slowest first
        self.assertEqual(points[-1][:2], (2_001_000, 1_118_750))
        self.assertIn("pub static CCI: [[Point; 16]; 9] = [", t.render(found))

    def test_refuses_an_image_that_does_not_hold(self):
        with self.assertRaises(ValueError):
            t.find(image(corrupt=True))
        with self.assertRaises(ValueError):
            t.kernel_image(b"not a boot image")

    def test_checked_in_tables_are_this_generator_s_output(self):
        root = Path(__file__).resolve().parents[1]
        stock = root / "build/xt2163dl/S3RHS32.20-42-13-2-3-2/stock/boot.img"
        if not stock.exists():
            self.skipTest("no factory boot image")
        text = t.render(t.find(t.kernel_image(stock.read_bytes())))
        self.assertEqual(text, (root / "targets/moto-g-pure/cpu_dvfs_tables.rs").read_text())


if __name__ == "__main__":
    unittest.main()
