"""Synthetic release assets and ephemeral signing keys only. No network."""
import hashlib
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
        elf = bytearray(128)
        elf[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<HH", elf, 16, 2, 183)
        struct.pack_into("<Q", elf, 32, 64)
        struct.pack_into("<HH", elf, 54, 56, 1)
        struct.pack_into("<II5Q", elf, 64, 1, 5, 0, 0, 0, 128, 128)
        self.elf = bytes(elf)
        self.asset = self.elf + manifest + struct.pack("<H", len(manifest)) + b"VMF1"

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
        return [dict(id=700 + item["id"], tag_name="v1", draft=False, prerelease=False, assets=[asset, dict(asset, digest=None)])], False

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
        rows, _ = idx.release_window(feed, 100, records, 121, {"sampled_at": 120})
        self.assertEqual([r["tag_name"] for r in rows], [f"v{i}" for i in range(10, 1, -1)])
        self.assertEqual(rows[-1]["assets"], [dict(digest="sha256:" + "a"*64)])

    def test_history_is_bounded_and_missing_counts_are_unknown(self):
        def feed(url):
            return [dict(tag_name="v2", draft=False, published_at="2026-01-01T00:00:00Z",
                         body="x"*8000, assets=[dict(name="game.elf")]),
                    dict(tag_name="v1", draft=False, body=None, assets=[])], False

        _, stats = idx.release_window(feed, 100, [], 121, None)
        self.assertEqual(stats["downloads"], {"v1": 0})
        self.assertEqual(stats["history"][0], dict(tag="v2", published_at="2026-01-01T00:00:00Z", notes="x"*384))
        self.assertEqual(stats["history"][1]["notes"], "")

    def test_discovery_sheds_optional_history_before_exceeding_size_limit(self):
        stats = dict(downloads={"v1": 2}, history=[dict(tag=t, notes="x"*384, published_at="")
                                                   for t in ("v1", "v2")])
        doc = dict(apps=[dict(statistics=stats)])
        with patch.object(idx, "LIMIT", 180):
            with self.assertRaisesRegex(ValueError, "Catalogue too large"):
                idx.catalogue_bytes(doc, discovery=False)
            data = idx.catalogue_bytes(doc, discovery=True)
        self.assertEqual(json.loads(data)["apps"][0]["statistics"]["history"],
                         [dict(tag="v2", notes="", published_at="")])

    def test_daily_downloads_use_one_list_without_widening_release_window(self):
        calls = []
        def feed(url):
            calls.append(url)
            return [dict(tag_name=f"v{n}", draft=n == 1, assets=[
                dict(name="a.elf", download_count=n, digest="sha256:" + "a"*64),
                dict(name="a.vbdl", download_count=1),
                dict(name="violet-install.json", download_count=55)]) for n in range(10, 0, -1)], True

        selected, stats = idx.release_window(feed, 100, [], 123, None)
        self.assertEqual(len(selected), 8)
        self.assertTrue(stats["truncated"])
        self.assertEqual([h["tag"] for h in stats["history"]], [f"v{n}" for n in range(10, 1, -1)])
        self.assertEqual(stats["downloads"], {f"v{n}": n+1 for n in range(2, 11)})
        _, same = idx.release_window(feed, 100, [], 234, stats)
        self.assertEqual(same, stats)
        reviewed = [dict(repo_id=100, docker=dict(tag="v2"), sha256="a"*64)]
        selected, tomorrow = idx.release_window(feed, 100, reviewed, 86400, stats)
        self.assertEqual(tomorrow["sampled_at"], 86400)
        self.assertEqual(len(selected), 9)
        self.assertEqual([a["name"] for a in selected[-1]["assets"]], ["a.elf", "violet-install.json"])
        self.assertEqual(calls, [f"{idx.API}/repositories/100/releases?per_page={n}" for n in (100, 8, 100)])

    def test_mac_only_assets_are_signed_but_invisible_to_legacy_phone(self):
        self.repos = [dict(repo(100, "alice"), topics=["violetos", "game"], language="Python", forks_count=3)]
        descriptor = json.dumps(dict(schema=1, package="pixelstudio", artifact_sha256="a"*64,
                                     update_policy="replace", min_api=1)).encode()
        def api(url):
            page, more = self.api(url)
            if "/search/" not in url:
                first = page[0]["assets"][0]
                def new(name, size, number):
                    return dict(first, name=name, id=number, size=size, updated_at="2026-01-01T00:00:00Z",
                                browser_download_url=first["browser_download_url"].replace("app.elf", name))
                page[0]["assets"] += [new("radio-violet.py", len(self.asset), 12),
                                     new("game-aarch64.elf", 9 << 20, 13),
                                     new("too-big.elf", 33 << 20, 14),
                                     new("unrelated.py", 100, 15),
                                     dict(new("violet-install.json", len(descriptor), 16),
                                          digest="sha256:" + hashlib.sha256(descriptor).hexdigest())]
            return page, more

        def read(url, start, count, size):
            if url.endswith("violet-install.json"):
                return descriptor
            if url.endswith(".py"):
                self.reads.append((start, count))
                script = b"#!/bin/python3\n".ljust(size)
                return script[start:start + count]
            if size > 8 << 20:
                self.assertEqual(size, 9 << 20)
                return self.elf[start:start + count].ljust(count, b"\0")
            return self.read(url, start, count, size)

        first = idx.generate(None, 120, self.verdicts(), directory=self.keys, api=api, read=read)
        app = first["apps"][0]
        self.assertEqual([a["asset"] for a in app["releases"]], ["app.elf"])
        self.assertEqual([a["asset_id"] for a in app["mac_releases"]], [12, 13])
        self.assertEqual((app["language"], app["forks"], app["topics"]), ("Python", 3, ["violetos", "game"]))
        for row in app["releases"] + app["mac_releases"]:
            self.assertEqual(row["release_id"], 800)
            self.assertTrue(row["has_install_policy"])
            self.assertEqual(row["compatibility"]["program"], "python" if row["asset_id"] == 12 else "aarch64")
        # A prior v1 index can lack the new keys. Existing assets must remain usable.
        prior = dict(first, apps=[{k: v for k, v in app.items() if k not in ("statistics", "mac_releases")}])
        self.reads.clear()
        second = idx.generate(prior, 121, self.verdicts(), directory=self.keys, api=api, read=read)
        self.assertEqual(len(self.reads), 2)  # Python must not reuse the ELF cache entry.
        self.assertEqual(second["apps"][0]["mac_releases"], app["mac_releases"])
        idx.generate(second, 122, self.verdicts(), directory=self.keys, api=api,
                     read=lambda url, *_: descriptor if url.endswith("violet-install.json") else self.fail("Unexpected asset read"))

    def test_entrypoint_and_required_features(self):
        manifest = b"caps: camera\nmin-api: 2\nrequires: gpu, phone"
        header = struct.pack("<8s10I", b"VBDL1\0\0\0", 1, 0, 1, 128, 20, 64, len(manifest), 116, 4, 4224)
        record = struct.pack("<HHIII", 4, 1, 0o755, 4096, 128) + b"game"
        self.asset = ((header.ljust(64, b"\0") + manifest).ljust(116, b"\0") + b"game").ljust(128, b"\0")
        self.asset = (self.asset + record).ljust(4096, b"\0") + self.elf
        row = dict(asset="test.vbdl", size=len(self.asset), url="fixture")
        facts = idx.inspect_asset(row, self.read)
        self.assertEqual(facts["caps"], ["camera"])
        self.assertEqual(facts["compatibility"], dict(program="aarch64", requires=["gpu", "phone"],
                                                       min_api=2, staged_bytes=4224))
        self.assertTrue(all(n <= 64 for _, n in self.reads))
        self.asset = self.asset.replace(b"\x7fELF", b"oops")
        with self.assertRaises(ValueError):
            idx.inspect_asset(row, self.read)

    def test_python_arm32_and_dynamic_programs(self):
        def inspect(payload, name="app.elf"):
            row = dict(asset=name, size=len(payload), url="fixture")
            return idx.inspect_asset(row, lambda _, pos, n, size: payload[pos:pos+n])["compatibility"]
        self.assertEqual(inspect(b"#!/bin/python3\nprint(1)", "app.py")["program"], "python")
        with self.assertRaises(ValueError):
            inspect(b"#!/bin/bash\ntrue", "app.py")
        arm = bytearray(128)
        arm[:6] = b"\x7fELF\x01\x01"
        struct.pack_into("<HH", arm, 16, 2, 40)
        struct.pack_into("<I", arm, 28, 52)
        struct.pack_into("<HH", arm, 42, 32, 1)
        struct.pack_into("<8I", arm, 52, 1, 0, 0, 0, 128, 128, 5, 4096)
        self.assertEqual(inspect(arm)["program"], "aarch32")
        loader = b"/lib/ld-musl-armhf.so.1\0"
        struct.pack_into("<H", arm, 44, 2)
        struct.pack_into("<8I", arm, 84, 3, 128, 0, 0, len(loader), len(loader), 4, 1)
        self.assertEqual(inspect(arm + loader)["requires"], ["musl"])
        with self.assertRaises(ValueError):
            inspect(arm + loader.replace(b"musl", b"nope"))

    def test_policy_is_rechecked_on_cache_hits(self):
        self.repos = self.repos[:1]
        old = self.generate()
        descriptor = json.dumps(dict(schema=1, package="pixelstudio", artifact_sha256="a"*64,
                                     update_policy="replace", min_api=4)).encode()
        def api(url):
            rows, more = self.api(url)
            if "/releases?" in url:
                rows[0]["assets"].append(dict(name="violet-install.json", size=len(descriptor),
                    browser_download_url="https://github.com/alice/violetos-pixelstudio/releases/download/v1/policy",
                    digest="sha256:" + hashlib.sha256(descriptor).hexdigest()))
            return rows, more
        def generate(payload):
            return idx.generate(old, 150, self.verdicts(), directory=self.keys, api=api,
                                read=lambda *_: payload)["apps"][0]["releases"]
        self.assertEqual(generate(descriptor)[0]["policy_api"], 4)
        self.assertFalse(generate(b"changed"))

    def test_wrong_machine_and_malformed_api_excluded(self):
        for m in (b"min-api: rubbish", b"min-api: 2\nmin-api: 1", b"requires: unknown"):
            self.asset = self.elf + m + struct.pack("<H", len(m)) + b"VMF1"
            self.assertFalse(self.generate()["apps"][0]["releases"])
        self.asset = self.elf[:18] + b">" + self.elf[19:]
        self.assertFalse(self.generate()["apps"][0]["releases"])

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

    def site_fixture(self):
        site = self.keys / "site"
        site.mkdir()
        (site / "missions.json").write_bytes(b"fresh missions")
        (self.keys / "verdicts.json").write_text(json.dumps(dict(sequence=1, reviewed=[], revoked=[])))
        body = (json.dumps(self.generate(), indent=2) + "\n").encode()
        return site, body, idx.openssl("index", body, private=self.signer)

    def test_issue_only_copies_exact_signed_pair_without_discovery(self):
        site, body, sig = self.site_fixture()
        with patch.object(idx, "bounded", side_effect=[body, sig]) as gets, patch.object(idx, "generate") as generate:
            idx.reuse_store(site, 121, self.keys)
            self.assertEqual([c.args[0] for c in gets.call_args_list], [idx.BASE, idx.BASE + ".sig"])
            generate.assert_not_called()
        self.assertEqual((site / "store-index.json").read_bytes(), body)
        self.assertEqual((site / "store-index.json.sig").read_bytes(), sig)
        self.assertEqual((site / "missions.json").read_bytes(), b"fresh missions")

    def test_issue_rejects_incomplete_stale_or_tampered_store(self):
        site, body, sig = self.site_fixture()
        for data, signature, now in [(body + b" ", sig, 121), (body, b"", 121),
                                     (body, sig, json.loads(body)["expires"])]:
            with patch.object(idx, "bounded", side_effect=[data, signature]), self.assertRaises(ValueError):
                idx.reuse_store(site, now, self.keys)
        (self.keys / "verdicts.json").write_text(json.dumps(dict(sequence=2, reviewed=[], revoked=[])))
        with patch.object(idx, "bounded", side_effect=[body, sig]), self.assertRaises(ValueError):
            idx.reuse_store(site, 121, self.keys)
        self.assertEqual(list(site.iterdir()), [site / "missions.json"])

    def test_verdict_push_preserves_expiry_and_never_enumerates(self):
        site, body, sig = self.site_fixture()
        decisions = dict(sequence=2, reviewed=[], revoked=[dict(repo_id=200, reason="withdrawn")])
        (self.keys / "verdicts.json").write_text(json.dumps(decisions))
        (self.keys / "verdicts.sig").write_text(self.verdicts(2, True)["signature"])
        with patch.object(idx, "bounded", side_effect=[body, sig]), patch.object(idx.time, "time", return_value=130), \
                patch.object(idx, "generate") as generate:
            idx.build(site, False, verdicts_only=True, keys=self.keys)
            generate.assert_not_called()
        updated = json.loads((site / "store-index.json").read_bytes())
        self.assertEqual(idx.check_verdicts(updated["verdicts"], self.keys)[0], 2)
        self.assertEqual(updated, dict(json.loads(body), sequence=2, verdicts=updated["verdicts"]))
        idx.sign(site, self.signer, self.keys)

    def test_scheduled_store_carries_only_valid_mission_status(self):
        site = self.keys / "new-site"
        good = dict(repo="Immortal-Protocols/VioletOS", schema_version="2.0.0", count=1,
                    generated_at="2026-12-29T00:10:00Z", missions=[dict(number=1, state="open")])
        for bad in [dict(good, repo="other"), dict(good, count=0), dict(good, title="private"),
                    dict(good, missions=[dict(number=1, state="open", body="untrusted")]),
                    dict(good, missions=[dict(number=True, state="open")]),
                    dict(good, count=2, missions=good["missions"] * 2)]:
            with patch.object(idx, "bounded", return_value=json.dumps(bad).encode()), self.assertRaises(ValueError):
                idx.reuse_missions(site)
            self.assertFalse(site.exists())
        with patch.object(idx, "bounded", return_value=json.dumps(good).encode()):
            idx.reuse_missions(site)
        self.assertEqual(json.loads((site / "missions.json").read_bytes()), good)

    def test_range_refusal_does_not_read_fallback_body(self):
        with patch.object(idx, "urlopen") as request:
            response = request.return_value.__enter__.return_value
            response.status = 200
            with self.assertRaises(IOError):
                idx.read_range("https://github.com/demo", 0, 64, 500000000)
            response.read.assert_not_called()


if __name__ == "__main__":
    unittest.main()
