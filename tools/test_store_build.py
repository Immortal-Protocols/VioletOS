"""Offline fixtures for the Store publisher and independent reviewer."""
import io
import json
import os
from pathlib import Path
import runpy
import stat
import subprocess
import sys
import tempfile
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

    def test_unknown_builder_fingerprint_is_rejected(self):
        unknown = "ab" * 32
        with patch.dict(self.info, {"builder_sha256": unknown}):
            with self.assertRaisesRegex(ValueError, "Unknown builder fingerprint"):
                self.run_verify()

    def test_registry_dependencies_require_a_lock(self):
        with patch.object(sys, "path", sys.path.copy()):
            builder = runpy.run_path(str(b.ROOT / "tools/store-builder/compile_app.py"))
        manifest = (b'[package]\nname="demo"\nversion="1.0.0"\nedition="2021"\n'
                    b'[dependencies]\nviolet.workspace=true\n')
        files = {"Cargo.toml": manifest + b'hex="0.4"'}
        project = builder["project"]
        with self.assertRaisesRegex(SystemExit, "commit Cargo.lock"):
            project(files)
        self.assertIsNone(project(files, generating=True)[2])
        for spec in (b'path="local"', b'git="https://example.org"', b'registry="custom"'):
            files["Cargo.toml"] = manifest + b'hex={version="0.4", ' + spec + b'}'
            with self.assertRaisesRegex(SystemExit, "crates.io"):
                project(files, generating=True)
        files["Cargo.toml"] = manifest + b'hex="0.4"'
        for source in (b'', b'source="git+https://example.org"', b'source="registry+https://example.org"',
                       b'source="registry+https://github.com/rust-lang/crates.io-index"'):
            files["Cargo.lock"] = b'version=4\n[[package]]\nname="hex"\n' + source
            if b"crates.io-index" not in source:
                files["Cargo.lock"] += b'\nchecksum="' + b'0' * 64 + b'"'
            with self.assertRaisesRegex(SystemExit, "checksummed"):
                project(files)

    def test_only_metadata_online_and_no_shared_writable_cache(self):
        files = b.sources(archive("repo-tag/Cargo.lock"))
        with patch.object(b, "builder_image", return_value="image"), \
                patch.object(subprocess, "check_output", side_effect=["fresh", b"", b"\x7fELF"]) as run, \
                patch.object(subprocess, "run") as cleanup:
            b.compile_app(self.recipe, files)
            _, fetch, build = run.call_args_list
            self.assertEqual(set(json.loads(fetch.kwargs["input"])), {"Cargo.toml", "Cargo.lock"})
            self.assertIn("--network=none", build.args[0])
            self.assertIn("type=volume,src=fresh,dst=/deps,readonly", build.args[0])
            self.assertEqual(set(json.loads(build.kwargs["input"])), set(files))
            self.assertEqual(cleanup.call_args.args[0], ["docker", "volume", "rm", "fresh"])
            run.side_effect = ["other", subprocess.CalledProcessError(1, "download")]
            with self.assertRaises(subprocess.CalledProcessError):
                b.compile_app(self.recipe, files)
            self.assertEqual(cleanup.call_args.args[0], ["docker", "volume", "rm", "other"])

    @unittest.skipUnless(os.getenv("VIOLET_TEST_DOCKER") == "1", "Opt in with VIOLET_TEST_DOCKER=1")
    def test_real_publisher_and_reviewer(self):
        for locked in (False, True):
            with self.subTest(locked=locked):
                self.round_trip(locked)

    def round_trip(self, locked):
        # Stub only GitHub transport. Both paths must build in fresh containers.
        with tempfile.TemporaryDirectory() as tmp:
            app, out = Path(tmp) / "demo", Path(tmp) / "out"
            (app / "src").mkdir(parents=True)
            (app / "src/main.rs").write_text("fn main() {}")
            (app / "manifest.txt").write_text("min-api: 1\ncaps: net\nwhy: Download weather\n")
            (app / "Cargo.toml").write_text('[package]\nname="demo"\nversion="1.0.0"\n'
                                           'edition="2021"\n[dependencies]\nviolet.workspace=true\n')
            if locked:
                with (app / "Cargo.toml").open("a") as manifest:
                    manifest.write('hex = "0.4"\n')
                (app / "src/main.rs").write_text('fn main() { println!("{}", hex::encode(b"demo")); }')
                b.lock(app)
                with self.assertRaisesRegex(ValueError, "existing"):
                    b.lock(app)
                stale = {"Cargo.toml": (app / "Cargo.toml").read_bytes().replace(b"1.0.0", b"1.0.1"),
                         "Cargo.lock": (app / "Cargo.lock").read_bytes()}
                with self.assertRaises(subprocess.CalledProcessError) as failure:
                    b.compile_app(b.context(), stale)
                self.assertEqual(failure.exception.cmd[-1], "download")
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


PINNED = "d70fef080c37ed86c663ce88ce95757db06ad6dccfd2e8ced1ccc4a6468cee57"
PINNED_COMMIT = "0cd699c44a58c5103eedddcee420a3dea326e9f5"
DAYPRESS = "1ce826553d35f87f137c03fe6d145c1d9369e36224caf701428da2f880643a98"
DAYPRESS_COMMIT = "c799856cd5b61744a4cf84bc8981c823924bb3e3"


def _have_commit(commit):
    return subprocess.run(["git", "-C", str(b.ROOT), "cat-file", "-e", f"{commit}^{{commit}}"],
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


def _shallow():
    return subprocess.check_output(["git", "-C", str(b.ROOT), "rev-parse", "--is-shallow-repository"],
                                   text=True).strip() == "true"


class Allowlist(unittest.TestCase):
    def test_production_allowlist_maps_known_fingerprints(self):
        builders = b.load_builders()
        self.assertEqual(builders[PINNED], PINNED_COMMIT)
        self.assertEqual(builders[DAYPRESS], DAYPRESS_COMMIT)
        self.assertEqual(set(builders), {PINNED, DAYPRESS})

    def test_unknown_and_invalid_fingerprints_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "Unknown builder fingerprint"):
            b.resolve_builder("ab" * 32)
        with self.assertRaisesRegex(ValueError, "Invalid builder fingerprint"):
            b.resolve_builder("not-a-fingerprint")
        self.assertIn("Unknown builder fingerprint", b.mismatch_reason("ab" * 32, PINNED))

    def test_resolve_returns_only_the_allowlisted_commit(self):
        with patch.object(b, "ensure_commit") as ensure, patch.object(b, "require_ancestor") as ancestor, \
                patch.object(b, "fingerprint_at", return_value=PINNED) as hashed:
            self.assertEqual(b.resolve_builder(PINNED), PINNED_COMMIT)
            ensure.assert_called_once_with(PINNED_COMMIT, b.ROOT)
            ancestor.assert_called_once()
            hashed.assert_called_once_with(PINNED_COMMIT, b.ROOT)

    def test_allowlist_rejects_non_ancestors_and_fingerprint_mismatches(self):
        with patch.object(b, "ensure_commit"), \
                patch.object(b, "require_ancestor", side_effect=ValueError("not an ancestor of reviewed main")):
            with self.assertRaisesRegex(ValueError, "ancestor"):
                b.resolve_builder(PINNED)
        with patch.object(b, "ensure_commit"), patch.object(b, "require_ancestor"), \
                patch.object(b, "fingerprint_at", return_value="cd" * 32):
            with self.assertRaisesRegex(ValueError, "fingerprint"):
                b.resolve_builder(PINNED)

    def test_malformed_allowlist_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "builders.json").write_text(json.dumps(dict(schema=1, builders=[])))
            with self.assertRaisesRegex(ValueError, "Invalid builder allowlist"):
                b.load_builders(path)
            (path / "builders.json").write_text(json.dumps(dict(schema=1, builders=[
                dict(commit=PINNED_COMMIT, builder_sha256=PINNED, note="no")])))
            with self.assertRaisesRegex(ValueError, "Invalid builder allowlist row"):
                b.load_builders(path)
            (path / "builders.json").write_text(json.dumps(dict(schema=1, builders=[
                dict(commit=PINNED_COMMIT, builder_sha256=PINNED),
                dict(commit=DAYPRESS_COMMIT, builder_sha256=PINNED)])))
            with self.assertRaisesRegex(ValueError, "Duplicate builder fingerprint"):
                b.load_builders(path)

    def test_matching_checkout_explains_which_revision_to_use(self):
        with patch.object(b, "resolve_builder", return_value=DAYPRESS_COMMIT):
            reason = b.mismatch_reason(DAYPRESS, PINNED)
        self.assertIn(DAYPRESS_COMMIT, reason)
        self.assertIn("allowlisted revision", reason)

    @unittest.skipUnless(not _shallow() and _have_commit(PINNED_COMMIT) and _have_commit(DAYPRESS_COMMIT),
                         "Need full git history for the allowlisted builder commits")
    def test_allowlisted_revisions_match_recorded_fingerprints(self):
        self.assertEqual(b.resolve_builder(PINNED), PINNED_COMMIT)
        self.assertEqual(b.resolve_builder(DAYPRESS), DAYPRESS_COMMIT)
        self.assertEqual(b.fingerprint_at(PINNED_COMMIT), PINNED)
        self.assertEqual(b.fingerprint_at(DAYPRESS_COMMIT), DAYPRESS)


if __name__ == "__main__":
    unittest.main()
