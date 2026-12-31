"""The supervisor's seeds from the hardware random source (hwseed.h): every
service gets its own, and none can be worked out from another. `make
test-unit`; well under a second. SHA-256 is hashlib's."""
import ctypes as c
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
SOURCE = """#include <string.h>
#include "%s"
static void (*sha)(const unsigned char *, size_t, unsigned char *);
void package_sha256(const unsigned char *p, size_t n, unsigned char *out) { sha(p, n, out); }
void use(void *f) { sha = f; }
int add(struct hwseed *h, const unsigned char *raw, size_t n) { return hwseed_add(h, raw, n); }
int page(struct hwseed *h, unsigned who, unsigned char *p) { return hwseed_page(h, who, p); }
void handoff(struct hwseed *h, unsigned who, unsigned char *at) { hwseed_handoff(h, who, at); }
size_t size(void) { return sizeof(struct hwseed); }
"""
SHA = c.CFUNCTYPE(None, c.POINTER(c.c_ubyte), c.c_size_t, c.POINTER(c.c_ubyte))
STORAGE, BT, OPEN_RT, RADIO = 3, 23, 25, 4


@SHA
def sha(data, n, out):
    c.memmove(out, hashlib.sha256(c.string_at(data, n)).digest(), 32)


class Hwseed(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.TemporaryDirectory()
        source, library = Path(cls.dir.name) / "hwseed.c", Path(cls.dir.name) / "hwseed.so"
        source.write_text(SOURCE % (ROOT / "system/supervisor/hwseed.h"))
        subprocess.run([os.environ.get("CC") or "cc", "-O2", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", source, "-o", library], check=True)
        cls.lib = c.CDLL(str(library))
        cls.lib.add.argtypes = [c.c_void_p, c.c_char_p, c.c_size_t]
        cls.lib.size.restype = c.c_size_t
        cls.lib.use(sha)

    @classmethod
    def tearDownClass(cls):
        cls.dir.cleanup()

    def pool(self, raw=None):
        h = c.create_string_buffer(self.lib.size())
        if raw is not None:
            self.assertTrue(self.lib.add(h, raw, len(raw)))
        return h

    def page(self, h, who):
        out = c.create_string_buffer(b"\xaa" * 36, 36)
        n = self.lib.page(h, who, out)
        return out.raw[:n]

    def test_every_seed_is_its_own(self):
        raw = bytes(range(64))
        h = self.pool(raw)
        seeds = [self.page(h, who) for who in (STORAGE, OPEN_RT, BT, BT, STORAGE)]
        magic = int(re.search(r"MAGIC: u32 = (0x[0-9a-f_]+)", (ROOT / "services/hwseed.rs").read_text())[1].replace("_", ""), 16)
        for seed in seeds:
            self.assertEqual((len(seed), int.from_bytes(seed[:4], "little")), (36, magic))
            self.assertNotIn(seed[4:], raw)
        self.assertEqual(len(set(seeds)), len(seeds))
        # What stays in the supervisor's memory gives none of them again.
        self.assertFalse(any(seed[4:] in h.raw for seed in seeds))
        # Who it is for matters, not only the order.
        self.assertNotEqual(self.page(self.pool(raw), BT), seeds[0])
        # The layout, once, worked out here.
        def step(tag, who, count, pool, more=b""):
            return hashlib.sha256(b"violet hwseed v1" + tag + who.to_bytes(4, "little") + count.to_bytes(4, "little") + pool + more).digest()
        first = step(b"A", 0, 0, bytes(32), raw)
        self.assertEqual(seeds[0][4:], step(b"S", STORAGE, 1, first))
        self.assertEqual(seeds[1][4:], step(b"S", OPEN_RT, 2, step(b"N", 0, 1, first)))

    def test_more_from_the_hardware_adds_to_the_pool(self):
        a, b = self.pool(bytes(range(16))), self.pool(bytes(range(16)))
        self.assertTrue(self.lib.add(b, bytes(range(1, 17)), 16))
        self.assertNotEqual(self.page(a, BT), self.page(b, BT))

    def test_no_source_gives_no_seed(self):
        for raw in (b"", bytes(64), b"\xff" * 32, bytes(range(15)), bytes(range(65))):
            h = self.pool()
            self.assertFalse(self.lib.add(h, raw, len(raw)))
            self.assertEqual(self.page(h, STORAGE), b"")
            self.assertEqual(h.raw, bytes(len(h.raw)))
        # One that failed later takes nothing from what is there.
        h = self.pool(bytes(range(32)))
        self.assertFalse(self.lib.add(h, bytes(64), 64))
        self.assertEqual(self.page(h, BT), self.page(self.pool(bytes(range(32))), BT))

    def test_radio_never_gets_the_bootloaders_bytes(self):
        raw = bytes(range(100, 164))
        h, at = self.pool(), c.create_string_buffer(raw, 64)
        self.lib.handoff(h, RADIO, at)
        first = at.raw
        self.assertFalse({first[:32], first[32:]} & {raw[:32], raw[32:], bytes(32)})
        self.assertNotEqual(first[:32], first[32:])
        self.assertNotIn(self.page(h, STORAGE)[4:], first)
        # After a restart, with its seed used up (zero): a new one.
        at = c.create_string_buffer(64)
        self.lib.handoff(h, RADIO, at)
        self.assertNotIn(bytes(32), (at.raw[:32], at.raw[32:]))
        self.assertNotEqual(at.raw, first)
        # No bootloader seed: nothing is made up.
        h, at = self.pool(), c.create_string_buffer(64)
        self.lib.handoff(h, RADIO, at)
        self.assertEqual((at.raw, self.page(h, STORAGE)), (bytes(64), b""))

    def test_each_page_is_where_its_service_reads_it(self):
        supervisor = (ROOT / "system/supervisor/supervisor.c").read_text()
        rust = (ROOT / "services/hwseed.rs").read_text()
        for c_name, name in (("OPEN_SEED", "OPEN"), ("STORAGE_SEED", "STORAGE"), ("BT_SEED", "BLUETOOTH")):
            a = int(re.search(rf"\b{c_name} = (0x[0-9a-f]+)", supervisor)[1], 16)
            b = int(re.search(rf"pub const {name}: \*mut u32 = (0x[0-9a-f_]+)", rust)[1].replace("_", ""), 16)
            self.assertEqual(a, b, name)


if __name__ == "__main__":
    unittest.main()
