"""Synthetic release assets and ephemeral signing keys only. No network."""
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import store_index as idx


def signing_key(kind, directory):
    cmd = ["openssl", "genpkey", "-algorithm"]
    cmd += ["ED25519"] if kind == "index" else ["EC", "-pkeyopt", "ec_paramgen_curve:P-256"]
    secret = subprocess.check_output(cmd)
    der = subprocess.check_output(["openssl", "pkey", "-pubout", "-outform", "DER"], input=secret)
    prefix = bytes.fromhex(idx.DER[kind])
    assert der.startswith(prefix)
    (directory / (kind + ".pub")).write_text(der[len(prefix):].hex())
    return secret


def repo(rid, owner):
    return dict(id=rid, private=False, owner=dict(login=owner, id=rid+30), name="violetos-pixelstudio",
                full_name=owner + "/violetos-pixelstudio", stargazers_count=1, description="Tiny")


class IndexTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.keys = Path(tmp.name)
        (self.keys / "names.json").write_text("{}")
        self.signer = signing_key("index", self.keys)
        self.offline = signing_key("verdict", self.keys)
        self.repos = [repo(100, "alice"), repo(200, "bob")]
        self.reads = []
        manifest = b"caps: net, mic # camera\nwhy: Radio"
        self.asset = b"\x7fELF" + bytes(123) + manifest + struct.pack("<H", len(manifest)) + b"VMF1"

    def verdicts(self, sequence=1, revoked=False):
        body = idx.verdict_bytes(dict(sequence=sequence, reviewed=[], revoked=[
            dict(repo_id=200, reason="withdrawn")] if revoked else []))
        return dict(body=body.hex(), signature=idx.openssl("verdict", body, private=self.offline).hex())

    def api(self, url):
        if "/search/" in url:
            page = int(url.split("=")[-1])
            return dict(total_count=len(self.repos), incomplete_results=False,
                        items=self.repos[page-1:page]), page < len(self.repos)
        item = next(x for x in self.repos if f"/{x['id']}/" in url)
        asset = dict(id=900 + item["id"], name="app.elf", size=len(self.asset), digest="sha256:" + "a"*64,
                     browser_download_url="https://github.com/" + item["full_name"] + "/releases/download/v1/app.elf")
        return [dict(tag_name="v1", draft=False, prerelease=False, assets=[asset, dict(asset, digest=None)])], False

    def read(self, url, start, count, size):
        self.assertLess(count, size)
        self.reads.append((start, count))
        return self.asset[start:start+count]

    def generate(self, previous=None, verdicts=None):
        return idx.generate(previous, 120, verdicts or self.verdicts(), directory=self.keys, api=self.api, read=self.read)

    def test_names_digest_cache_and_tombstones(self):
        first = self.generate()
        self.assertEqual(first["names"], {"100": "pixelstudio", "200": "pixelstudio2"})
        self.assertEqual(first["apps"][0]["releases"][0]["caps"], ["mic", "net"])
        self.assertEqual(len(first["apps"][1]["releases"]), 1)
        self.reads.clear()
        self.repos = [repo(200, "renamed"), repo(300, "third")]
        second = self.generate(first)
        self.assertEqual(self.reads, [])
        self.assertEqual([a["releases"][0]["asset_id"] for a in second["apps"]], [1100, 1200])
        self.assertEqual(second["sequence"], 2)
        self.assertEqual(second["names"], {**first["names"], "300": "pixelstudio3"})
        self.assertEqual(second["apps"][0]["name"], "pixelstudio2")

    def test_reviewed_tag_survives_window_only_with_original_bytes(self):
        records = [dict(repo_id=100, docker=dict(tag="v2"), sha256="a"*64)]
        def feed(url):
            if url.endswith("/tags/v2"):
                return dict(tag_name="v2", published_at="2026-01-01T00:00:00Z",
                            assets=[dict(digest="sha256:" + d*64) for d in "ab"]), False
            return [dict(tag_name=f"v{n}", published_at=f"2026-02-{n:02}T00:00:00Z")
                    for n in range(3, 11)], True
        rows = idx.release_window(feed, 100, records)
        self.assertEqual([r["tag_name"] for r in rows], [f"v{i}" for i in range(10, 1, -1)])
        self.assertEqual(rows[-1]["assets"], [dict(digest="sha256:" + "a"*64)])

    def test_only_bounded_vbdl_metadata(self):
        m = b"caps: camera"
        self.asset = struct.pack("<8s10I", b"VBDL1\0\0\0", 1, 0, 1, 128, 20, 64, len(m), 96, 4, 1024)
        self.asset = self.asset.ljust(64, b"\0") + m
        row = dict(asset="test.vbdl", size=1024, url="fixture")
        self.assertEqual(idx.manifest(row, self.read), (["camera"], ""))
        self.assertEqual(self.reads, [(0,64), (64,len(m))])
        self.asset = self.asset.replace(b"camera", b"forged")
        with self.assertRaises(ValueError):
            idx.manifest(row, self.read)

    def test_no_missing_or_replayed_verdict_and_no_revocation_removal(self):
        old = self.generate(verdicts=self.verdicts(2, True))
        for new in [self.verdicts(1), self.verdicts(2), self.verdicts(3), dict(self.verdicts(3, True), signature="00")]:
            with self.assertRaises(ValueError):
                self.generate(old, new)
        self.generate(old, self.verdicts(3, True))
        with self.assertRaises(ValueError):
            idx.repositories(lambda _: (dict(incomplete_results=True), False))

    def test_site_round_trip_and_tampered_cache(self):
        site = self.keys / "site"
        site.mkdir()
        body = json.dumps(self.generate()).encode()
        (site / "store-index.json").write_bytes(body)
        with self.assertRaises(ValueError):
            idx.sign(site, self.signer, self.keys)
        (site / "missions.json").write_bytes(b"preserve")
        idx.sign(site, self.signer, self.keys)
        self.assertEqual((site / "missions.json").read_bytes(), b"preserve")
        sig = (site / "store-index.json.sig").read_bytes()
        with patch.object(idx, "bounded", side_effect=[body, sig]):
            self.assertEqual(idx.previous(directory=self.keys)["sequence"], 1)
        with patch.object(idx, "bounded", side_effect=[body + b" ", sig]):
            with self.assertRaises(ValueError):
                idx.previous(directory=self.keys)

    def test_range_refusal_does_not_read_fallback_body(self):
        with patch.object(idx, "urlopen") as request:
            response = request.return_value.__enter__.return_value
            response.status = 200
            with self.assertRaises(IOError):
                idx.read_range("https://github.com/demo", 0, 64, 500000000)
            response.read.assert_not_called()


if __name__ == "__main__":
    unittest.main()
