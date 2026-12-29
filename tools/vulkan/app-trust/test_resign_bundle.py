"""resign_bundle.py with throwaway keys and a small made-up bundle: what changes, and what is refused."""
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import resign_bundle  # noqa: E402
from resign_bundle import package_sign, vbundle  # noqa: E402


def mesh():
    payload = struct.pack("<4I", 0xF2C00000, 8, 0xF2C01000, 8) + b"".join(struct.pack("<2I", 0xF2C00000 + 4 * i, i + 1) for i in range(40))
    return struct.pack("<8s6I32s", b"VKM5A610", 720, 1600, 4096, 0, 1, 1, hashlib.sha256(payload).digest()) + payload


class ResignBundle(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.d = Path(folder.name)
        for name in ("old", "new", "stranger"):
            subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", cls.d / f"{name}.pem"], check=True)
            subprocess.run(["openssl", "ec", "-in", cls.d / f"{name}.pem", "-pubout", "-out", cls.d / f"{name}.pub.pem"], check=True, capture_output=True)
        # The signature crosses from one 64 KiB chunk into the next.
        program = mesh() + cls.signed_by("old", mesh())
        cls.lead = bytes(vbundle.CHUNK - len(program) + 24)
        cls.game = cls.bundle(cls.lead + program + bytes(3 * vbundle.CHUNK))

    @classmethod
    def signed_by(cls, name, message):
        return package_sign.der_to_raw(subprocess.run(["openssl", "dgst", "-sha256", "-sign", cls.d / f"{name}.pem"],
                                                      input=message, capture_output=True, check=True).stdout)

    @classmethod
    def bundle(cls, main):
        tree = Path(tempfile.mkdtemp(dir=cls.d))
        (tree / "main").write_bytes(main)
        (tree / "main").chmod(0o755)
        return vbundle.pack_bundle(tree, "main", "net\n")

    def run_tool(self, *blobs, old="old", **env):
        work = Path(tempfile.mkdtemp(dir=self.d))
        for i, blob in enumerate(blobs):
            (work / f"game{i}.vbdl").write_bytes(blob)
        base = {k: v for k, v in os.environ.items() if not k.startswith("VIOLET_")}
        run = subprocess.run([sys.executable, HERE / "resign_bundle.py", "--from", self.d / f"{old}.pub.pem", "--out", work / "out", *sorted(work.glob("*.vbdl"))],
                             env={**base, "VIOLET_RELEASE": "1", "VIOLET_DISABLE_SIG_CACHE": "1", "VIOLET_GAMES_PUBLIC_KEY": str(self.d / "new.pub.pem"),
                                  "VIOLET_GAMES_SIGNING_KEY": str(self.d / "new.pem"), **env}, capture_output=True, text=True)
        made = [p.read_bytes() for p in sorted((work / "out").glob("*"))]
        self.assertEqual(run.returncode == 0, bool(made), run.stderr)
        return made or run.stderr

    def test_it_is_what_packing_the_newly_signed_game_gives(self):
        new, = self.run_tool(self.game)
        (at, program), = resign_bundle.programs(new)
        self.assertTrue(package_sign.openssl_verify(package_sign.public_point(self.d / "new.pub.pem"), mesh(), program[-64:]))
        self.assertEqual(program[:-64], mesh())
        self.assertEqual(new, self.bundle(self.lead + program + bytes(3 * vbundle.CHUNK)))

    def test_what_it_refuses_leaves_no_file(self):
        damaged = bytearray(self.game)
        damaged[-1] ^= 1
        program = mesh() + self.signed_by("old", mesh())
        for why, blobs, more in (
                ("not signed by the --from key", [self.game], {"old": "stranger"}),
                ("not signed by the --from key", [self.bundle(mesh() + bytes(64))], {}),
                ("does not match its hash", [bytes(damaged)], {}),
                ("not a complete bundle", [self.game[:-vbundle.CHUNK]], {}),
                ("not a VBDL1", [b"x" * 100], {}),
                ("found 0", [self.bundle(b"no program")], {}),
                ("found 2", [self.bundle(program + program)], {}),
                ("damaged", [self.game, bytes(damaged)], {}),  # one bad game: none is written
                ("wrong signing key", [self.game], {"VIOLET_GAMES_SIGNING_KEY": str(self.d / "stranger.pem")}),
                ("is for a release", [self.game], {"VIOLET_RELEASE": "0"})):
            said = self.run_tool(*blobs, **more)
            self.assertIsInstance(said, str, why)
            self.assertIn(why, said)


if __name__ == "__main__":
    unittest.main()
