"""Offline fixtures for the Store publisher and independent reviewer."""
import io
import json
import os
from pathlib import Path
import runpy
import stat
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch
import zipfile

import store_build as b
from store_index import verdict_bytes


def archive(extra=None):
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w") as z:
        z.writestr("repo-tag/Cargo.toml", '[package]\nname="demo"')
        z.writestr("repo-tag/src/main.rs", "fn main() {}")
        z.writestr("repo-tag/manifest.txt", "network")
        z.writestr("repo-tag/README.md", "ignored")
        if extra:
            z.writestr(extra, "extra")
    return stream.getvalue()


MEDIA = """violet = { workspace = true, features = ["net"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
symphonia = { version = "0.5", default-features = false, features = ["mp3", "wav", "pcm"] }
jpeg-decoder = { version = "0.3", default-features = false }
"""


class Rebuild(unittest.TestCase):
    def setUp(self):
        self.repo = "owner/app"
        self.commit = "a" * 40
        self.recipe = b"trusted sdk"
        self.program = b"program with manifest"
        self.source = archive()
        self.info = b.metadata(b.sources(self.source), self.recipe, self.commit)
        self.info["sha256"] = b.sha(self.program)
        self.move = False
        self.calls = 0

    def fetch(self, url, limit):
        api = f"{b.API}/repos/{self.repo}"
        assets = {b.MANIFEST: json.dumps(self.info).encode(), "demo-violet-aarch64.elf": self.program}
        if url == api:
            return b'{"full_name":"owner/app","private":false,"id":123,"owner":{"id":42}}'
        if url == api + "/git/ref/tags/v1":
            self.calls += 1
            return json.dumps({"object": {"type": "tag", "sha": "b" * 40}})
        if url == api + "/git/tags/" + "b" * 40:
            commit = "c" * 40 if self.move and self.calls > 1 else self.commit
            return json.dumps({"object": {"type": "commit", "sha": commit}})
        if url == api + "/releases/tags/v1":
            return json.dumps(dict(tag_name="v1", id=1, draft=False, prerelease=False, assets=[
                dict(name=name, id=i, size=len(data), digest="sha256:" + b.sha(data))
                for i, (name, data) in enumerate(assets.items())]))
        if url == f"https://codeload.github.com/{self.repo}/zip/{self.commit}":
            return self.source
        self.assertTrue(url.startswith(f"https://github.com/{self.repo}/releases/download/v1/"))
        return assets[url.split("/")[-1]]

    def run_verify(self, change=b""):
        def compile_app(recipe, files):
            self.assertEqual(recipe, self.recipe)
            self.assertEqual(set(files), {"Cargo.toml", "src/main.rs", "manifest.txt"})
            return self.program + change

        with patch.object(b, "bounded", self.fetch), patch.object(b, "context", return_value=self.recipe), \
                patch.object(b, "compile_app", compile_app):
            return b.verify(self.repo, "v1")

    def test_review_evidence_required_without_changing_signed_bytes(self):
        row = self.run_verify()
        self.assertEqual((row["repo_id"], row["docker"]["owner_id"]), (123, 42))
        doc = dict(sequence=2, reviewed=[row], revoked=[])
        self.assertEqual(verdict_bytes(doc)[16:], (123).to_bytes(8, "little") + bytes.fromhex(row["sha256"]))
        row["docker"]["rebuild_sha256"] = "1" * 64
        with self.assertRaisesRegex(ValueError, "Docker"):
            verdict_bytes(doc)
        del row["docker"]
        with self.assertRaisesRegex(ValueError, "Docker"):
            verdict_bytes(doc)

    def test_exact_bytes_and_stable_release(self):
        with self.assertRaisesRegex(ValueError, "differs"):
            self.run_verify(b"changed trailer")
        self.calls = 0
        self.move = True
        with self.assertRaisesRegex(ValueError, "changed during"):
            self.run_verify()

    def test_publisher_cannot_select_builder_commit_or_asset(self):
        for field in ("builder_sha256", "source_commit", "artifact", "sha256"):
            with self.subTest(field=field), patch.dict(self.info, {field: "other"}):
                with self.assertRaisesRegex(ValueError, "manifest"):
                    self.run_verify()

    def test_exact_dependency_sets(self):
        with patch.object(sys, "path", sys.path.copy()):
            profile = runpy.run_path(str(b.ROOT / "tools/store-builder/compile_app.py"))["profile"]
        basic = tomllib.loads("violet.workspace = true")
        media = tomllib.loads(MEDIA)
        self.assertNotEqual(profile(basic), profile(media))
        for change in (dict(basic, ring="0.17"), dict(media, serde_json={"path": "."}),
                       dict(media, violet={"workspace": True, "features": ["store-index"]}),
                       dict(media, symphonia="0.5"), dict(media, serde="1")):
            with self.subTest(change=change), self.assertRaises(SystemExit):
                profile(change)

    @unittest.skipUnless(os.getenv("VIOLET_TEST_DOCKER") == "1", "Opt in with VIOLET_TEST_DOCKER=1")
    def test_real_publisher_and_reviewer(self):
        for dependencies in ("violet.workspace=true\n", MEDIA):
            with self.subTest(dependencies=dependencies):
                self.round_trip(dependencies)

    def round_trip(self, dependencies):
        # Stub only GitHub transport. Both paths must build in fresh containers.
        with tempfile.TemporaryDirectory() as tmp:
            app, out = Path(tmp) / "demo", Path(tmp) / "out"
            (app / "src").mkdir(parents=True)
            (app / "src/main.rs").write_text("fn main() {}")
            (app / "manifest.txt").write_text("min-api: 1\ncaps: net\nwhy: Download weather\n")
            (app / "Cargo.toml").write_text('[package]\nname="demo"\nversion="1.0.0"\n'
                                           'edition="2021"\n[dependencies]\n' + dependencies)
            b.git(app, "init", "-q")
            b.git(app, "add", ".")
            b.git(app, "-c", "user.name=Test", "-c", "user.email=test@example.org",
                  "-c", "commit.gpgsign=false", "commit", "-qm", "fixture")
            b.build(app, out)
            self.info = json.loads((out / b.MANIFEST).read_bytes())
            self.program = (out / self.info["artifact"]).read_bytes()
            self.assertTrue(self.program.endswith(b"VMF1"))
            self.assertIn(b"min-api: 1\ncaps: net", self.program[-64:])
            self.commit = b.git(app, "rev-parse", "HEAD").decode().strip()
            self.source = b.git(app, "archive", "--format=zip", "--prefix=demo-tag/", self.commit)
            with patch.object(b, "bounded", self.fetch):
                self.assertEqual(b.verify(self.repo, "v1")["sha256"], b.sha(self.program))

    def test_reject_unsupported_inputs(self):
        link = zipfile.ZipInfo("repo-tag/src/link")
        link.external_attr = stat.S_IFLNK << 16
        for path in (link, "repo-tag/src/../bad", "repo-tag/.cargo/config", "repo-tag/build.rs"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                b.sources(archive(path))


if __name__ == "__main__":
    unittest.main()
