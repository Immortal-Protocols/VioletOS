"""Dry-run the proposal from PR 570. Synthetic keys and mocked GitHub metadata only."""
from copy import deepcopy
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import store_build as builder
import store_index as idx
import store_updates as updates
import store_review as review
from test_store_index import signing_key


BOT = 375799698
DIGEST = "d17a751cd5c52a39a1ec6b68a750004f59223b215b306520ee829bbaa50537b3"
REPO = 1515757698
PROPOSAL = dict(decision="pass", repo="nskpaun/tunedrift", repo_id=REPO, tag="v0.5.0", owner_id=1668967,
                asset_id=968165079, release_id=503176025, sha256=DIGEST,
                source_commit="5bed2953a6b58d47517099054e01f93869089413",
                builder_sha256="d70fef080c37ed86c663ce88ce95757db06ad6dccfd2e8ced1ccc4a6468cee57",
                source="Synthetic source review for the exact commit.",
                dependencies="Synthetic checks of lockfile and build scripts.",
                permissions="Synthetic review of net and audio-out.",
                behavior="Synthetic launch, playback and favorites checks.")


class ReviewTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)
        self.owner = signing_key("verdict", self.path)
        self.secret = signing_key("index", self.path)
        self.key = idx.public("index", self.path)
        self.publisher = signing_key("index", self.path)
        self.event = dict(sender=dict(id=BOT, type="Bot"), repository=dict(full_name="Immortal-Protocols/VioletOS"),
                          action="created", issue=dict(state="open", pull_request={"number": 570}),
                          comment=dict(user=dict(id=BOT), created_at="1970-01-01T00:00:01Z",
                                       body=review.PREFIX + json.dumps(PROPOSAL)))
        self.old, self.cert = self.authority()

    def authority(self, revoked=(), sequence=3):
        raw = idx.verdict_bytes(dict(sequence=sequence, reviewed=[], revoked=revoked))
        v = dict(body=raw.hex(), signature=idx.openssl("verdict", raw, private=self.owner).hex())
        cert = idx.openssl("verdict", idx.authority_payload(v, self.key), private=self.owner)
        return dict(verdicts=v), dict(key=self.key.hex(), certificate=cert.hex())

    def test_proposal(self):
        data = review.request(self.event, BOT, 2)
        evidence = dict(repo_id=REPO, sha256=DIGEST, docker=dict(
            owner_id=1668967, source_commit=data["source_commit"], tag="v0.5.0",
            builder_sha256=data["builder_sha256"], rebuild_sha256=DIGEST))
        review.compare(data, evidence)
        with patch.object(review.builder, "release", return_value=(
                REPO, 1668967, data["source_commit"], 503176025,
                [("tunedrift-violet-aarch64.elf", "sha256:" + DIGEST, 5020058, 968165079)])):
            review.snapshot(data)
            for key in ("release_id", "repo_id", "owner_id", "asset_id", "source_commit", "sha256"):
                with self.assertRaises(ValueError):
                    review.snapshot(dict(data, **{key: "0"*64 if key == "sha256" else 42}))
        for field in ("builder_sha256", "rebuild_sha256", "source_commit", "tag", "owner_id"):
            bad = deepcopy(evidence)
            bad["docker"][field] = "wrong"
            with self.assertRaises(ValueError):
                review.compare(data, bad)

    def test_rebuild_uses_only_the_allowlisted_builder(self):
        data = review.request(self.event, BOT, 2)
        with tempfile.TemporaryDirectory() as tmp:
            checkout = Path(tmp) / "trusted-builder"
            checkout.mkdir()
            with patch.object(review.builder, "resolve_builder", return_value="0" * 40) as resolve, \
                    patch.object(review.builder, "git", return_value=b"0" * 40 + b"\n"), \
                    patch.object(review.builder, "fingerprint_checkout", return_value=data["builder_sha256"]):
                self.assertEqual(review.confirm_builder(data, checkout), "0" * 40)
                resolve.assert_called_once_with(data["builder_sha256"])
            with patch.object(review.builder, "resolve_builder", return_value="0" * 40), \
                    patch.object(review.builder, "git", return_value=b"1" * 40 + b"\n"):
                with self.assertRaisesRegex(ValueError, "allowlisted revision"):
                    review.confirm_builder(data, checkout)
            with patch.object(review.builder, "resolve_builder",
                              side_effect=ValueError("Unknown builder fingerprint")):
                with self.assertRaisesRegex(ValueError, "Unknown builder fingerprint"):
                    review.confirm_builder(data, checkout)
            with patch.object(review.builder, "resolve_builder", return_value="0" * 40), \
                    patch.object(review.builder, "git", return_value=b"0" * 40 + b"\n"), \
                    patch.object(review.builder, "fingerprint_checkout", return_value="ff" * 32):
                with self.assertRaisesRegex(ValueError, "fingerprint"):
                    review.confirm_builder(data, checkout)
        with self.assertRaisesRegex(ValueError, "Unknown builder fingerprint"):
            builder.resolve_builder("ab" * 32)

    def test_untrusted_and_incomplete(self):
        for bot, now in [(BOT + 1, 2), (BOT, 3602)]:
            with self.assertRaises(ValueError):
                review.request(self.event, bot, now)
        for bad in [dict(PROPOSAL, decision="inconclusive"), dict(PROPOSAL, behavior=""), dict(PROPOSAL, revoked=[]),
                    dict(PROPOSAL, tag="v1/other"), dict(PROPOSAL, repo_id=True)]:
            self.event["comment"]["body"] = review.PREFIX + json.dumps(bad)
            with self.assertRaises(ValueError):
                review.request(self.event, BOT, 2)

    def test_additive_only(self):
        first = review.issue(PROPOSAL, self.old, self.cert, self.secret, self.path)
        old = dict(self.old, delegated=first)
        next_release = dict(PROPOSAL, sha256="22"*32, tag="v0.6.0")
        second = review.issue(next_release, old, self.cert, self.secret, self.path)
        self.assertEqual(second["reviews"][:1], first["reviews"])
        self.assertEqual(idx.carry_grants(old, old["verdicts"], None, self.path)[0], first)
        with self.assertRaises(ValueError):
            idx.carry_grants(dict(old, delegated=second), old["verdicts"], first, self.path)
        with self.assertRaises(ValueError):
            review.issue(PROPOSAL, old, self.cert, self.secret, self.path)
        later, _ = self.authority(sequence=4)
        self.assertEqual(idx.carry_grants(old, later["verdicts"], None, self.path), (None, []))
        with self.assertRaises(ValueError):
            idx.check_grants(dict(later, delegated=first), self.path)
        for field in ("key", "signature", "certificate", "reviews"):
            bad = deepcopy(first)
            if field == "reviews":
                bad[field][0]["repo_id"] += 1
            else:
                bad[field] = "00"*32
            with self.assertRaises(ValueError):
                idx.check_grants(dict(old, delegated=bad), self.path)

    def test_publication_and_retention(self):
        (self.path / "verdicts.json").write_text(json.dumps(dict(sequence=3, reviewed=[], revoked=[])))
        (self.path / "verdicts.sig").write_text(self.old["verdicts"]["signature"])
        (self.path / "missions.json").write_text("{}")
        grant = review.issue(PROPOSAL, self.old, self.cert, self.secret, self.path)
        release = dict(sha256=DIGEST, tag=PROPOSAL["tag"])
        listing = dict(repo_id=REPO, releases=[release])
        def discover(old, now, verdicts, *, directory, reviewed):
            self.assertEqual(reviewed[-1]["docker"]["tag"], release["tag"])
            return dict(verdicts=verdicts, apps=[listing], schema_version=1, sequence=123)

        with patch.object(idx, "previous", return_value=self.old), patch.object(idx, "generate", discover):
            idx.build(self.path, False, keys=self.path, incoming=grant)
            idx.sign(self.path, self.publisher, self.path)
        body = (self.path / "store-index.json").read_bytes()
        sig = (self.path / "store-index.json.sig").read_bytes()
        with patch.object(idx, "bounded", side_effect=[body, sig]):
            doc = idx.previous(directory=self.path)
        self.assertEqual(doc["delegated"], grant)
        with patch.object(idx, "previous", return_value=doc), patch.object(idx, "generate", discover):
            idx.build(self.path, False, keys=self.path)
            self.assertEqual(json.loads((self.path / "store-index.json").read_bytes())["delegated"], grant)
            listing["releases"] = []
            with self.assertRaisesRegex(ValueError, "missing"):
                idx.build(self.path, False, keys=self.path, incoming=grant)

    def test_partial_release_check_preserves_delegated_reviews(self):
        grant = review.issue(PROPOSAL, self.old, self.cert, self.secret, self.path)
        old = dict(self.old, sequence=7, generated_at=100, expires=1000, delegated=grant,
                   names={}, apps=[])
        repo = dict(id=7, owner=dict(id=8), fork=False, topics=["violetos"], private=False, visibility="public")
        with patch.object(idx, "generate", return_value=dict(names={"7": "demo"},
                          apps=[dict(repo_id=7, releases=[dict(release_id=9)], mac_releases=[])])) as generate:
            result = updates.refresh(old, 180, [(7, 8, 9)], dict(sequence=3, reviewed=[], revoked=[]),
                                     keys=self.path, api=lambda url: (repo, False))
        self.assertEqual(result["delegated"], grant)
        self.assertEqual(generate.call_args.kwargs["reviewed"][-1]["docker"]["tag"], PROPOSAL["tag"])
        self.assertEqual(result["expires"], old["expires"])

    def test_blocks_and_key_separation(self):
        for block in [dict(repo_id=REPO), dict(sha256=DIGEST)]:
            old, cert = self.authority([dict(block, reason="test")])
            with self.assertRaisesRegex(ValueError, "Blocked"):
                review.issue(PROPOSAL, old, cert, self.secret, self.path)
        with self.assertRaises(ValueError):
            review.issue(PROPOSAL, self.old, self.cert, self.publisher, self.path)
        with self.assertRaises(ValueError):
            idx.check_grants(dict(self.old, delegated=dict(self.cert, key=idx.public("index", self.path).hex(),
                                                          reviews=[], signature="")), self.path)


if __name__ == "__main__":
    unittest.main()
