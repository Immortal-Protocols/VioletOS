#!/usr/bin/env python3
"""Unit tests for companion/mac/scripts/shield_models.py."""
from __future__ import annotations

import hashlib
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import shield_models


def _make_fake_stage(root: Path, marker: bytes = b"local") -> None:
    for rel in shield_models.REQUIRED_STAGED_FILES:
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(marker + rel.encode("utf-8"))
    (root / "ShieldFixtures.json").write_text("[]\n", encoding="utf-8")


def _make_lock_and_cache(tmp: Path) -> tuple[Path, Path]:
    rev = "deadbeef"
    cache_root = tmp / "cache"
    rev_dir = cache_root / rev
    files = []
    for rel in list(shield_models.REQUIRED_STAGED_FILES) + ["ShieldFixtures.json"]:
        p = rev_dir / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        data = b"cached:" + rel.encode("utf-8")
        p.write_bytes(data)
        files.append({
            "remote": rel.replace("ShieldTokenizer/", "tokenizer/"),
            "local": rel,
            "size": len(data),
            "sha256": hashlib.sha256(data).hexdigest(),
        })
    lock_path = tmp / "lock.json"
    lock_path.write_text(json.dumps({
        "repo": "NateRunsA-LIST/violet-shield-embeddinggemma2",
        "revision": rev,
        "url_template": "https://example.invalid/{repo}/{revision}/{remote}",
        "files": files,
    }), encoding="utf-8")
    return lock_path, cache_root


class ShieldModelsTests(unittest.TestCase):
    def test_reuses_existing_local_stage_without_overwriting(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            stage = tmp / "build/shield"
            _make_fake_stage(stage, marker=b"trained:")
            lock_path, cache_root = _make_lock_and_cache(tmp)
            ok = shield_models.stage_assets(
                stage_dir=stage,
                cache_root=cache_root,
                allow_fetch=False,
                lock_path=lock_path,
            )
            self.assertTrue(ok)
            self.assertTrue((stage / "ShieldTokenizer/tokenizer.json").read_bytes().startswith(b"trained:"))

    def test_stages_from_verified_cache(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            stage = tmp / "build/shield"
            lock_path, cache_root = _make_lock_and_cache(tmp)
            ok = shield_models.stage_assets(
                stage_dir=stage,
                cache_root=cache_root,
                allow_fetch=False,
                lock_path=lock_path,
            )
            self.assertTrue(ok)
            self.assertTrue(shield_models.has_required_staged_assets(stage))
            self.assertTrue((stage / "ShieldTokenizer/tokenizer.json").read_bytes().startswith(b"cached:"))

    def test_missing_assets_fallback_cleans_resources(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            stage = tmp / "build/shield"
            resources = tmp / "Resources"
            (resources / "VioletShieldEmbedder.mlmodelc").mkdir(parents=True)
            lock_path, _ = _make_lock_and_cache(tmp)
            empty_cache = tmp / "empty-cache"
            rc = shield_models.bundle_assets(
                stage_dir=stage,
                resources_dir=resources,
                cache_root=empty_cache,
                allow_fetch=False,
                lock_path=lock_path,
            )
            self.assertEqual(rc, 0)
            self.assertFalse((resources / "VioletShieldEmbedder.mlmodelc").exists())
            self.assertEqual(shield_models.verify_resources(resources), 1)

    def test_skip_env_removes_bundled_assets(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            stage = tmp / "build/shield"
            _make_fake_stage(stage)
            resources = tmp / "Resources"
            (resources / "ShieldTokenizer").mkdir(parents=True)
            with mock.patch.dict(os.environ, {"VIOLET_SHIELD_SKIP": "1"}):
                rc = shield_models.bundle_assets(stage_dir=stage, resources_dir=resources)
            self.assertEqual(rc, 0)
            self.assertFalse((resources / "ShieldTokenizer").exists())


if __name__ == "__main__":
    unittest.main()
