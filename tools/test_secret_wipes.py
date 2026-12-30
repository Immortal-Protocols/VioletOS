"""Keys and passcodes are wiped with writes the compiler may not drop
(services/storage/crypt/wipe.rs, services/wipe.h). `make test-unit`; seconds.

A buffer on its way out of scope is compiled with and without the wipe: were
the wipe dropped, as a plain fill or memset is, the two would be the same code.
Then the places that hold secrets are read: none of them zeroes with a plain
fill or memset, but for the lines named here, which hold none."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
RUSTC = os.environ.get("HOST_RUSTC") or shutil.which("rustc")
CC = os.environ.get("CC") or "cc"

RUST = """#![crate_type="lib"]
#[path = %s] pub mod wiping;
extern "C" { fn secret(p: *mut u8); fn words(p: *mut u32); }
#[no_mangle] pub fn probe() {
    let mut k = [0u8; 32];
    unsafe { secret(k.as_mut_ptr()) };
    #[cfg(wipe)] wiping::wipe(&mut k);
    #[cfg(plain)] k.fill(0);
}
#[no_mangle] pub fn probe_words() {
    let mut k = [0u32; 8];
    unsafe { words(k.as_mut_ptr()) };
    #[cfg(wipe)] wiping::wipe_words(&mut k);
    #[cfg(plain)] k.fill(0);
}
"""
C = """#include "%s"
extern void secret(unsigned char *);
void probe(void) {
  unsigned char k[32];
  secret(k);
#ifdef WIPE
  violet_wipe(k, sizeof k);
#endif
}
"""

# File: the plain zeroing left in it, and why it is not of a secret.
HOLDERS = {
    "services/storage/mount.rs": [],
    "services/sentinel/pairing.rs": [],
    "system/sentinel/process.rs": [],
    "services/storage/crypt/keys.rs": [],
    "services/storage/crypt/kdf.rs": [],
    "system/compositor/trusted.rs": [],
    # The padding of a hash's last block, which is wiped after it.
    "targets/moto-g-pure/eap_mschapv2.rs": ["block[fill..].fill(0)", "block[fill..56].fill(0)"],
    "services/bluetooth/crypto.c": [],
    # The start of a session, before there is a secret.
    "services/radio/tls.c": ["memset(&memory, 0, sizeof memory)"],
    "targets/moto-g-pure/supplicant.c": [],
    # An outgoing frame, and the MIC field of one received.
    "targets/moto-g-pure/ap_wpa.c": ["memset(f, 0, sizeof(f))", "memset(k + 77, 0, 16)"],
}
PLAIN = re.compile(r"[\w.:\[\]]+\.fill\(0(?:u8|u32)?\)|memset\([^,;]+, *0, *(?:[^();]|\([^()]*\))+\)")


def functions(text, name):
    """The text of function `name`, to the brace in the first column that ends it."""
    start = re.search(rf"^(?:pub fn|static \w+|void) {name}\([^;{{]*\{{\n", text, re.M)
    return text[start.start():text.index("\n}", start.end())]


class SecretWipes(unittest.TestCase):
    def assembly(self, command, source, suffix, flags):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / f"probe{suffix}").write_text(source)
            subprocess.run([*command, *flags, f"probe{suffix}", "-o", "probe.s"], cwd=d, check=True)
            return (Path(d) / "probe.s").read_text()

    @unittest.skipUnless(RUSTC, "no host rustc")
    def test_the_rust_wipe_stays_in_optimized_code(self):
        source = RUST % f'"{ROOT / "services/storage/crypt/wipe.rs"}"'
        rustc = Path(RUSTC) if Path(RUSTC).is_absolute() or os.sep not in RUSTC else ROOT / RUSTC
        with_, without, plain = (
            self.assembly([rustc, "--edition=2021", "-O", "-Awarnings", "--emit=asm"], source, ".rs", ["--check-cfg=cfg(wipe,plain)", *f])
            for f in (["--cfg", "wipe"], [], ["--cfg", "plain"]))
        def body(text, name):
            return re.search(rf"^_?{name}:\n(.*?)(?:\.cfi_endproc|\Z)", text, re.M | re.S)[1]
        for name in ("probe", "probe_words"):
            self.assertNotEqual(body(with_, name), body(without, name), name)
            # That the test can tell: a plain fill is dropped.
            self.assertEqual(body(plain, name), body(without, name), name)

    def test_the_c_wipe_stays_in_optimized_code(self):
        source = C % (ROOT / "services/wipe.h")
        with_, without = (self.assembly([CC, "-O2", "-S"], source, ".c", f) for f in (["-DWIPE"], []))
        self.assertNotEqual(with_, without)

    def test_nothing_that_holds_a_secret_zeroes_it_plainly(self):
        for name, allowed in HOLDERS.items():
            with self.subTest(name):
                self.assertEqual(PLAIN.findall((ROOT / name).read_text()), allowed)
        for name, function in (("system/compositor/server.rs", "key_call"),
                               ("targets/moto-g-play-2024/wlan/qmi_cellular.c", "fg_cell_set_pin")):
            with self.subTest(function):
                self.assertEqual(PLAIN.findall(functions((ROOT / name).read_text(), function)), [])
        supervisor = (ROOT / "system/supervisor/supervisor.c").read_text()
        self.assertNotIn("memset(profile_key", supervisor)


if __name__ == "__main__":
    unittest.main()
