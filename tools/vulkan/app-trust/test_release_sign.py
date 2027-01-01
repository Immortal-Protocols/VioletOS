"""The games' release signer (sign.py) with throwaway keys: which key signs, and what is refused. No compiler needed."""
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT / "image/packages"))
import build as packages  # noqa: E402
import sign as package_sign  # noqa: E402


def mesh():
    payload = struct.pack("<6I", *range(1, 7))
    return struct.pack("<8s6I32s", b"VKM5A610", 720, 1600, 4096, 0, 1, 1, hashlib.sha256(payload).digest()) + payload


class ReleaseSigner(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.d = Path(folder.name)
        for name in ("games", "development", "stranger"):
            pem = cls.d / f"{name}.pem"
            subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", pem], check=True)
            subprocess.run(["openssl", "ec", "-in", pem, "-pubout", "-out", cls.d / f"{name}.pub.pem"], check=True, capture_output=True)
        cls.old = cls.d / "old.vkm"
        cls.old.write_bytes(mesh() + cls.signed_by("development", mesh()))

    @classmethod
    def signed_by(cls, name, message):
        return package_sign.der_to_raw(subprocess.run(["openssl", "dgst", "-sha256", "-sign", cls.d / f"{name}.pem"],
                                                      input=message, capture_output=True, check=True).stdout)

    def environ(self, **more):
        env = {k: v for k, v in os.environ.items() if not k.startswith("VIOLET_")}
        return {**env, "VIOLET_RELEASE": "1", "VIOLET_DISABLE_SIG_CACHE": "1",
                "VIOLET_GAMES_PUBLIC_KEY": str(self.d / "games.pub.pem"), **more}

    def command(self, name):
        return f"openssl dgst -sha256 -sign '{self.d / name}.pem'"

    def resign(self, program, env, accept="development"):
        out = Path(tempfile.mkdtemp(dir=self.d)) / "new.vkm"
        run = subprocess.run([sys.executable, HERE / "sign.py", "--resign", program, "--from", self.d / f"{accept}.pub.pem", out],
                             env=env, capture_output=True, text=True)
        self.assertEqual(run.returncode == 0, out.exists(), run.stderr)
        return out.read_bytes() if out.exists() else run.stderr

    def refused(self, why, program, env, **more):
        said = self.resign(program, env, **more)
        self.assertIsInstance(said, str, "a program was signed")
        self.assertRegex(said, why)

    def test_a_key_file_and_a_command_sign_for_the_pinned_key(self):
        point = package_sign.public_point(self.d / "games.pub.pem")
        for how in ({"VIOLET_GAMES_SIGNING_KEY": str(self.d / "games.pem")}, {"VIOLET_GAMES_SIGN_COMMAND": self.command("games")}):
            new = self.resign(self.old, self.environ(**how))
            self.assertEqual(new[:-64], mesh())
            self.assertTrue(package_sign.openssl_verify(point, new[:-64], new[-64:]))

    def test_another_key_signs_nothing(self):
        for how in ({"VIOLET_GAMES_SIGNING_KEY": str(self.d / "stranger.pem")}, {"VIOLET_GAMES_SIGN_COMMAND": self.command("stranger")}):
            self.refused("wrong signing key", self.old, self.environ(**how))
        for command in ("false", "true", "echo no"):
            self.refused("Error", self.old, self.environ(VIOLET_GAMES_SIGN_COMMAND=command))

    def test_one_way_to_sign_and_only_for_a_release(self):
        key, command = str(self.d / "games.pem"), self.command("games")
        self.refused("need either", self.old, self.environ())
        self.refused("need either", self.old, self.environ(VIOLET_GAMES_SIGNING_KEY=key, VIOLET_GAMES_SIGN_COMMAND=command))
        self.refused("no such file", self.old, self.environ(VIOLET_GAMES_SIGNING_KEY=key + "x"))
        self.refused("public key", self.old, self.environ(VIOLET_GAMES_SIGNING_KEY=key, VIOLET_GAMES_PUBLIC_KEY=key + "x"))
        for flavour in ("", "0", "true"):
            self.refused("is for a release", self.old, self.environ(VIOLET_RELEASE=flavour, VIOLET_GAMES_SIGNING_KEY=key))
        # A developer's build says so instead of quietly signing with the development key.
        out = self.d / "never.vks"
        run = subprocess.run([sys.executable, HERE / "sign.py", self.d, out], capture_output=True, text=True,
                             env=self.environ(VIOLET_RELEASE="0", VIOLET_GAMES_SIGNING_KEY=key))
        self.assertIn("without VIOLET_RELEASE=1", run.stderr)
        self.assertFalse(out.exists())

    @unittest.skipUnless(sys.platform == "darwin", "Mac companion identity")
    def test_mac_compiler_exports_only_the_matching_public_point(self):
        with tempfile.TemporaryDirectory() as home:
            def initialize():
                return bytes.fromhex(subprocess.check_output(
                    [sys.executable, HERE / "sign.py", "--init"], text=True, stderr=subprocess.PIPE,
                    env={**os.environ, "HOME": home, "VIOLET_RELEASE": "0"}).strip())
            first = initialize()
            folder = Path(home) / "Library/Application Support/Violet Agent/GameSigning"
            secret = folder / "compiler.pem"
            self.assertEqual(secret.stat().st_mode & 0o077, 0)
            self.assertEqual(first, package_sign.public_point(secret))
            self.assertEqual((folder / "compiler.x963").read_bytes(), first)
            self.assertEqual(initialize(), first)
            secret.chmod(0o644)
            with self.assertRaises(subprocess.CalledProcessError):
                initialize()

    def test_a_developer_image_pins_a_named_public_key_and_makes_none(self):
        repo = self.d / "repo"
        signer = repo / "tools/vulkan/app-trust/sign.py"
        signer.parent.mkdir(parents=True)
        signer.write_text("import sys; print('04' + '11' * 64)")  # stands for this machine's own key
        point = package_sign.public_point(self.d / "games.pub.pem")
        env = self.environ(VIOLET_RELEASE="0")
        self.assertEqual(packages.games_key(repo, env), (point, "VIOLET_GAMES_PUBLIC_KEY"))
        self.assertFalse(package_sign.games_record(point, "VIOLET_GAMES_PUBLIC_KEY")["development"])
        with self.assertRaisesRegex(SystemExit, "no public key"):
            packages.games_key(repo, {**env, "VIOLET_GAMES_PUBLIC_KEY": str(self.d / "none.pem")})
        for flavour in ("", "true"):
            with self.assertRaisesRegex(SystemExit, "need VIOLET_RELEASE"):
                packages.games_key(repo, {**env, "VIOLET_RELEASE": flavour})
        del env["VIOLET_GAMES_PUBLIC_KEY"]
        default = repo / package_sign.GAMES_KEY
        default.parent.mkdir(parents=True)
        default.write_bytes((self.d / "games.pub.pem").read_bytes())
        for flavour in ("0", "1"):
            self.assertEqual(packages.games_key(repo, {**env, "VIOLET_RELEASE": flavour}), (point, package_sign.GAMES_KEY))

    def test_the_games_key_is_not_the_release_root(self):
        self.refused("is the release root", self.old, self.environ(
            VIOLET_GAMES_SIGNING_KEY=str(self.d / "games.pem"), VIOLET_RELEASE_PUBLIC_KEY=str(self.d / "games.pub.pem")))

    def test_only_a_recorded_program_with_a_known_signature(self):
        env = self.environ(VIOLET_GAMES_SIGNING_KEY=str(self.d / "games.pem"))
        self.refused("was not signed by", self.old, env, accept="stranger")
        message = mesh()
        changed = message[:-1] + bytes([message[-1] ^ 1])
        for why, bad in (("was not signed by", message + bytes(64)), ("own digest", changed + self.signed_by("development", changed)),
                         ("not a recorded", message), ("not a recorded", b""),
                         ("not a recorded", b"VKS1" + message[4:] + self.signed_by("development", b"VKS1" + message[4:]))):
            path = self.d / "bad.vkm"
            path.write_bytes(bad)
            self.refused(why, path, env)


if __name__ == "__main__":
    unittest.main()
