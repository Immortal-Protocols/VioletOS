"""A release from signing to the phone's check, on synthetic images.

    python3 tools/test_release_rehearsal.py

Every key is made here with openssl and deleted afterwards. Nothing uses the
build directory, a real key or the network, and nothing is uploaded: only the
dry run of tools/publish_ota.py is used.
"""
import contextlib
import hashlib
import io
import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "image/packages"))
import fogona_firmware  # noqa: E402
import ota_bundle  # noqa: E402
import ota_feed  # noqa: E402
import phone_image  # noqa: E402
import publish_ota  # noqa: E402
import sign  # noqa: E402

TOUCH = b"stand-in for the touch controller's firmware"


def boot_image(version, *marks):
    """The least that passes for a Fogona boot image, with the marks a build leaves in it."""
    kernel = bytearray(4096)
    kernel[0x38:0x3C] = b"ARM\x64"
    kernel[64:104] = b"FGIMAGE1" + bytes([0x33] * 32)
    text = ota_bundle.VERSION_NOTE + struct.pack("<2I", version, version ^ 0xFFFFFFFF) + TOUCH + b"".join(marks)
    kernel[256:256 + len(text)] = text
    header = bytearray(phone_image.V4_PAGE_SIZE)
    header[:8] = b"ANDROID!"
    struct.pack_into("<I", header, 8, len(kernel))
    struct.pack_into("<I", header, 20, phone_image.V4_HEADER_SIZE)
    struct.pack_into("<I", header, 40, 4)
    return bytes(header) + bytes(kernel)


class Rehearsal(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.directory.cleanup)
        cls.d = Path(cls.directory.name)
        for name in ("root", "developer", "stranger", "games"):
            subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout",
                            "-out", cls.d / f"{name}.pem"], check=True)
        for name in ("root", "games"):
            subprocess.run(["openssl", "ec", "-in", cls.d / f"{name}.pem", "-pubout", "-out", cls.d / f"{name}.pub.pem"],
                           check=True, capture_output=True)
        cls.games = ota_bundle.GAMES_MARK + sign.public_point(cls.d / "games.pub.pem")
        cls.root = sign.public_point(cls.d / "root.pub.pem")
        cls.release_phone = {sign.RELEASE_KEY_ID: cls.root}
        cls.developer_phone = {**cls.release_phone, sign.DEVELOPER_KEY_ID: sign.public_point(cls.d / "developer.pem")}

    def environ(self, key="root.pem", release="1", **more):
        env = {k: v for k, v in os.environ.items() if not k.startswith("VIOLET_")}
        env.update(VIOLET_RELEASE_PUBLIC_KEY=str(self.d / "root.pub.pem"),
                   VIOLET_GAMES_PUBLIC_KEY=str(self.d / "games.pub.pem"), VIOLET_DISABLE_SIG_CACHE="1")
        if release == "1":
            env.update(VIOLET_RELEASE="1", VIOLET_SIGNING_KEY=str(self.d / key))
        else:
            env["VIOLET_DEVELOPER_KEY_DIR"] = str(self.d / "dev")
        env.update(more)
        return env

    def release(self, image, version, *options, channel="prod", pinned=None, record=True, **environ):
        """publish_ota.py's dry run in this process: (bundle, feed), or the refusal it raises."""
        build = Path(tempfile.mkdtemp(dir=self.d))
        (build / "boot.img").write_bytes(image)
        keys = self.release_phone if pinned is None else pinned
        if record is True:  # what a build writes: the key that is in its image
            point = image.partition(ota_bundle.GAMES_MARK)[2][:65]
            record = sign.games_record(point, sign.GAMES_KEY) if point else None
        (build / "package-keys.json").write_text(json.dumps(
            {"target": "FOGO", "release": len(keys) == 1, "keys": {str(k): v.hex() for k, v in keys.items()},
             "vulkan_games": record}))

        run = subprocess.run

        def tool(command, **options):
            module = {"ota_bundle.py": ota_bundle, "ota_feed.py": ota_feed}.get(Path(command[1]).name)
            if module is None:
                return run(command, **options)  # openssl and git, which these use themselves
            self.assertIn(module.main(command[2:]), (None, 0))

        self.out = build / f"ota-{channel}"
        never = mock.Mock(side_effect=AssertionError("a dry run reaches nothing outside this Mac"))
        with mock.patch.dict(os.environ, self.environ(**environ), clear=True), \
                mock.patch.object(publish_ota.subprocess, "run", tool), \
                mock.patch.object(fogona_firmware, "require_touch", return_value=TOUCH), \
                mock.patch.multiple(publish_ota, _r2_put=never, _verify_http=never, _find_cf_cmd=never), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(publish_ota.main(["--channel", channel, "--build", str(build), "--version", str(version), *options]), 0)
        return next(self.out.glob("*.vota")).read_bytes(), json.loads((self.out / "feed.json").read_text())

    def refused(self, why, *args, **kwargs):
        with self.assertRaisesRegex((SystemExit, ValueError), why):
            self.release(*args, **kwargs)
        self.assertEqual(list(self.out.glob("*.vota")) if self.out.exists() else [], [], "a refused release leaves no bundle")

    def test_daily_source_survives_ota_packaging(self):
        from test_publish_ota import cpio_entry, initfs, vgz1
        commit = "a" * 40
        pin = "release/2028-02-29@" + commit

        def candidate(stamp):
            archive = cpio_entry("etc/violet-release", stamp.encode()) + initfs(commit)
            return boot_image(22, ota_bundle.RELEASE_MARK, self.root, self.games, vgz1(archive))

        with mock.patch.object(publish_ota.daily_release, "check", return_value=pin):
            for channel in ("prod", "rc"):
                bundle, feed = self.release(candidate(pin), 22, channel=channel)
                self.assertEqual(ota_feed.verify_feed(feed, self.release_phone, "fogona", bundle)["key_id"], sign.RELEASE_KEY_ID)
                self.refused("Artifact", candidate(pin.replace("29@", "28@")), 22, channel=channel)
                self.refused("Artifact", boot_image(22, ota_bundle.RELEASE_MARK, self.root, self.games), 22, channel=channel)
        ota, mac = self.d / "pair.vota", self.d / "pair.json"
        ota.write_bytes(bundle)
        meta = dict(release_source=pin, source_commit=commit, version="1.3.0", build="8",
                    filename="test.dmg", sha256="b" * 64)
        mac.write_text(json.dumps(meta))
        pair = publish_ota.daily_release.pair(pin, ota, mac)
        self.assertEqual(pair["os"]["version"], 22)
        self.assertEqual(pair["mac"]["build"], "8")
        mac.write_text(json.dumps(dict(meta, release_source=pin.replace("29@", "28@"))))
        with self.assertRaisesRegex(SystemExit, "Artifact"):
            publish_ota.daily_release.pair(pin, ota, mac)

    def test_a_release_image_reaches_a_release_phone(self):
        for channel in ("prod", "rc"):
            bundle, feed = self.release(boot_image(22, ota_bundle.RELEASE_MARK, self.root, self.games), 22, channel=channel)
            self.assertEqual(ota_feed.verify_feed(feed, self.release_phone, "fogona", bundle)["key_id"], sign.RELEASE_KEY_ID)
            self.assertEqual(ota_bundle.verify(bundle, self.release_phone, "fogona"), 22)
            self.assertEqual(ota_bundle.verify(bundle, self.developer_phone, "fogona"), 22, "a developer phone can go back to it")

    def test_the_release_key_signs_no_developer_image(self):
        # A developer's Vulkan image is one of these: it runs games signed on that Mac.
        for marks in ((ota_bundle.DEVELOPER_MARK,), (ota_bundle.RELEASE_MARK, ota_bundle.DEVELOPER_MARK)):
            for channel in ("prod", "rc"):
                self.refused("developer image", boot_image(22, *marks), 22, channel=channel, pinned=self.developer_phone)
        self.refused("does not say it is a release", boot_image(22, self.root), 22)
        # A rehearsal's image, built as a release but with another root.
        other = sign.public_point(self.d / "stranger.pem")
        self.refused("trusts another release key", boot_image(22, ota_bundle.RELEASE_MARK, other), 22)
        self.refused("test image", boot_image(22, ota_bundle.RELEASE_MARK, ota_bundle.TEST_MARK), 22)

    def test_no_other_key_makes_a_release(self):
        good = boot_image(22, ota_bundle.RELEASE_MARK, self.root, self.games)
        self.refused("wrong signing key", good, 22, key="stranger.pem")
        for image in (good, boot_image(22, ota_bundle.DEVELOPER_MARK)):
            with self.assertRaisesRegex(SystemExit, "expected Release Root key|developer image"):
                self.release(image, 22, release="0")

    def test_a_release_phone_refuses_everything_else(self):
        bundle, feed = self.release(boot_image(22, ota_bundle.RELEASE_MARK, self.root, self.games), 22)
        for at in (4, 8, 12, 16, 20, 32, 64, 127, 512, len(bundle) - 1):  # each field, the signature, the image
            bad = bytearray(bundle)
            bad[at] ^= 1
            with self.assertRaises(ValueError, msg=at):
                ota_bundle.verify(bytes(bad), self.release_phone, "fogona")
            with self.assertRaises(ValueError, msg=at):
                ota_feed.verify_feed(feed, self.release_phone, "fogona", bytes(bad))
        with self.assertRaises(ValueError):
            ota_bundle.verify(bundle[:-512], self.release_phone, "fogona")
        for board in ("moto", "qemu"):
            with self.assertRaises(ValueError):
                ota_bundle.verify(bundle, self.release_phone, board)
        for lie in ({"version": 23}, {"board": "moto"}, {"bundle_sha256": hashlib.sha256(b"").hexdigest()}, {"schema": 2}):
            with self.assertRaises(ValueError, msg=lie):
                ota_feed.verify_feed({**feed, **lie}, self.release_phone, "fogona", bundle)
        # a developer's own update, which a developer phone takes
        own = sign.Signer("fogona", sign.DEVELOPER_KEY_ID, self.developer_phone, private=self.d / "developer.pem")
        image = boot_image(22, ota_bundle.DEVELOPER_MARK)
        with mock.patch.dict(os.environ, VIOLET_DISABLE_SIG_CACHE="1"):
            bundle = ota_bundle.bundle(own, 22, ota_bundle.LAYOUT_ANDROID_V4, image)
        self.assertEqual(ota_bundle.verify(bundle, self.developer_phone, "fogona"), 22)
        with self.assertRaisesRegex(ValueError, "does not trust"):
            ota_bundle.verify(bundle, self.release_phone, "fogona")

    def test_a_release_runs_only_the_release_s_games(self):
        def image(*marks):
            return boot_image(22, ota_bundle.RELEASE_MARK, self.root, *marks)
        stranger = ota_bundle.GAMES_MARK + sign.public_point(self.d / "stranger.pem")
        for channel in ("prod", "rc"):
            self.refused("signed by another key", image(stranger), 22, channel=channel)
            self.refused("does not say which key", image(), 22, channel=channel)
            self.refused("several games keys", image(self.games, stranger), 22, channel=channel)
            self.refused("malformed", image(ota_bundle.GAMES_MARK), 22, channel=channel)
            self.refused("says it has none", image(self.games), 22, channel=channel, VIOLET_TURNIP_PLAY="0")
        self.release(image(self.games, self.games), 22)  # said twice is still one key
        self.release(image(), 22, VIOLET_TURNIP_PLAY="0")
        # the build's own record has to be this image's
        other = sign.games_record(sign.public_point(self.d / "stranger.pem"), sign.GAMES_KEY)
        for record in (None, other):
            self.refused("do not agree", image(self.games), 22, record=record)
        self.refused("do not agree", image(), 22, record=other, VIOLET_TURNIP_PLAY="0")
        # a rehearsal's key is never published for real
        self.refused("for rehearsals", image(self.games), 22, "--publish", "--confirm-prod")

    def test_a_development_games_key_reaches_a_private_rc_and_not_every_phone(self):
        point = sign.public_point(self.d / "games.pub.pem")
        image = boot_image(22, ota_bundle.RELEASE_MARK, self.root, self.games)
        known = mock.patch.object(sign, "DEVELOPMENT_GAMES_KEYS", {hashlib.sha256(point).hexdigest()})
        with known:
            self.release(image, 22, channel="rc")
            self.refused("development key", image, 22)
            self.refused("development key", image, 22, record={**sign.games_record(point, "x"), "development": False})
        self.refused("development key", image, 22, record=sign.games_record(point, "developer"))
        # a developer's own image and key stay as they were
        own = boot_image(22, ota_bundle.DEVELOPER_MARK, self.games)
        with mock.patch.dict(os.environ, self.environ(release="0"), clear=True):
            signer = sign.config(ROOT, "fogona")
            self.assertEqual(ota_bundle.verify(ota_bundle.bundle(signer, 22, ota_bundle.LAYOUT_ANDROID_V4, own), signer.keys, "fogona"), 22)
        self.release(own, 22, "--allow-dev-key", channel="rc", release="0", pinned=signer.keys)

    def test_the_version_is_the_one_the_image_enforces(self):
        self.refused("is not the image's own", boot_image(21, ota_bundle.RELEASE_MARK, self.root, self.games), 22)

    def test_stale_same_version_artifact_is_caught_before_publishing(self):
        highest = publish_ota.ReleaseGit().highest_prod_tag("fogona")
        if highest is None:
            self.skipTest("checkout has no os-v* production release tags")
        ver = highest[0]
        for channel in ("prod", "rc"):
            self.refused("Refusing stale", boot_image(ver, ota_bundle.RELEASE_MARK, self.root), ver, channel=channel)


if __name__ == "__main__":
    unittest.main()
