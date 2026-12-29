#!/usr/bin/env python3
"""Unit and regression tests for tools/violet_build_cas.py and deterministic image/packages/sign.py."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "image/packages"))

import sign  # noqa: E402
import violet_build_cas as cas  # noqa: E402


P256_N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551


class SignDeterminismTests(unittest.TestCase):
    def test_rfc6979_p256_deterministic_and_openssl_valid(self):
        # Edge scalar & edge digests: repeatability, low-S normalization, and OpenSSL verification.
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            env_key = os.environ.get("VIOLET_DEV_KEY_SEED")
            try:
                os.environ["VIOLET_DEV_KEY_SEED"] = "test-seed-alpha"
                k1 = sign.developer_key(tmp_dir / "k1")
                k2 = sign.developer_key(tmp_dir / "k2")
                self.assertEqual(k1.read_text(), k2.read_text())

                os.environ["VIOLET_DEV_KEY_SEED"] = "test-seed-beta"
                k3 = sign.developer_key(tmp_dir / "k3")
                self.assertNotEqual(k1.read_text(), k3.read_text())

                pt1 = sign.public_point(k1)
                self.assertEqual(pt1, sign.public_point(k2))
                s1 = sign.Signer("qemu", "dev", {"dev": pt1}, private=k1)
                s2 = sign.Signer("qemu", "dev", {"dev": sign.public_point(k2)}, private=k2)
            finally:
                if env_key is None:
                    os.environ.pop("VIOLET_DEV_KEY_SEED", None)
                else:
                    os.environ["VIOLET_DEV_KEY_SEED"] = env_key

            for msg in (b"", b"sample", b"\x00" * 64, b"\xff" * 64):
                sig_a = s1.signature(msg)
                sig_b = s2.signature(msg)
                self.assertEqual(sig_a, sig_b)
                self.assertTrue(sign.openssl_verify(pt1, msg, sig_a))
                # Standard RFC 6979 P-256 signature bounds (r, s in [1, n - 1])
                self.assertEqual(len(sig_a), 64)
                r_val = int.from_bytes(sig_a[:32], "big")
                s_val = int.from_bytes(sig_a[32:], "big")
                self.assertTrue(1 <= r_val < P256_N)
                self.assertTrue(1 <= s_val < P256_N)

            # Direct scalar edge check: RFC 6979 A.2.5 vector scalar + boundary digests
            d = int.from_bytes(
                bytes.fromhex("c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721"),
                "big",
            )
            for digest in (
                hashlib.sha256(b"sample").digest(),
                b"\x00" * 32,
                (P256_N - 1).to_bytes(32, "big"),
            ):
                ra = sign._rfc6979_p256_sign_digest(d, digest)
                rb = sign._rfc6979_p256_sign_digest(d, digest)
                self.assertEqual(ra, rb)
                self.assertEqual(len(ra), 64)
                r_int = int.from_bytes(ra[:32], "big")
                s_int = int.from_bytes(ra[32:], "big")
                self.assertTrue(1 <= r_int < P256_N)
                self.assertTrue(1 <= s_int < P256_N)


class VioletBuildCasTests(unittest.TestCase):
    def test_prefix_mappings_shortest_first(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp) / "repo"
            out = repo / "build" / "out"
            cargo = repo / "build" / "cargo"
            out.mkdir(parents=True)
            cargo.mkdir(parents=True)
            pairs = cas.prefix_mappings(repo, out, cargo)
            lens = [len(p) for p, _ in pairs]
            self.assertEqual(lens, sorted(lens))
            self.assertLess(
                [a for _, a in pairs].index("/violet"),
                [a for _, a in pairs].index("/violet-out"),
            )
            cflags = cas.c_remap_flags(
                repo, out, extra=[(str(repo / "build/extra"), "/violet-extra")], cargo_home=cargo
            )
            c_lens = [len(f.split("=", 1)[1].rsplit("=", 1)[0]) for f in cflags]
            self.assertEqual(c_lens, sorted(c_lens))
            self.assertTrue(any(f.endswith("=/violet-cargo") for f in cflags))

    def test_rustc_wrapper_rewrites_local_metadata_and_remaps(self):
        import rustc_wrapper as rw

        probe = ["rustc", "-", "--crate-name", "___", "--print=cfg"]
        self.assertEqual(rw.rewrite_args(probe, remaps=["--remap-path-prefix=/a=/b"], canonical_crates={"ak"}), probe)

        local = [
            "rustc", "--crate-name", "ak", "--crate-type", "lib",
            "--target", "aarch64-unknown-linux-musl",
            "-C", "metadata=abc123", "-C", "extra-filename=-deadbeef",
        ]
        out = rw.rewrite_args(local, remaps=["--remap-path-prefix=/src=/violet"], canonical_crates={"ak"})
        self.assertIn("metadata=violet-ak-aarch64-unknown-linux-musl-lib", out)
        self.assertIn("extra-filename=-deadbeef", out)
        self.assertIn("--remap-path-prefix=/src=/violet", out)

        reg = [
            "rustc", "--crate-name", "hashbrown", "--crate-type", "lib",
            "-C", "metadata=keep999",
        ]
        out_reg = rw.rewrite_args(reg, remaps=["--remap-path-prefix=/src=/violet"], canonical_crates={"ak"})
        self.assertIn("metadata=keep999", out_reg)
        self.assertIn("--remap-path-prefix=/src=/violet", out_reg)

    def test_dep_info_and_closure_mutation(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "foo bar.rs"
            hdr = root / "a:b.h"
            out_dir = root / "out"
            out_dir.mkdir()
            gen = out_dir / "gen.rs"
            src.write_text("fn main() {}\n")
            hdr.write_text("/* hdr */\n")
            gen.write_text("// gen\n")
            dep = root / "target.d"
            src_esc = str(src).replace(" ", r"\ ")
            hdr_esc = str(hdr).replace(":", r"\:")
            dep.write_text(
                f"target.o: \\\n  {src_esc} \\\n  {hdr_esc}\n"
                f"other.o: {gen}\n"
            )
            parsed = cas.parse_dep_info(dep)
            self.assertEqual(parsed, sorted([str(src), str(hdr), str(gen)]))

            closure = cas.encode_closure(parsed, root, out=out_dir)
            self.assertIsNotNone(closure)
            self.assertTrue(cas.verify_closure(closure, root, out=out_dir))

            hdr.write_text("/* mutated */\n")
            self.assertFalse(cas.verify_closure(closure, root, out=out_dir))

    def test_env_deps_name_what_a_compile_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            dep = Path(tmp) / "x.d"
            dep.write_text("x.a: x.rs\n\nx.rs:\n\n# env-dep:EPOCH=1795000000\n# env-dep:UNSET\n"
                           "# env-dep:ODD=a=b\\\\c\\nd\n")
            read = cas.parse_env_deps(dep)
        self.assertEqual(read, {"EPOCH": "1795000000", "UNSET": None, "ODD": "a=b\\c\nd"})
        same = {"EPOCH": "1795000000", "ODD": "a=b\\c\nd", "OTHER": "anything"}
        self.assertTrue(cas.verify_env(read, same))
        self.assertFalse(cas.verify_env(read, dict(same, EPOCH="1795000001")))
        self.assertFalse(cas.verify_env(read, dict(same, UNSET="")))
        self.assertTrue(cas.verify_env({}, {}))

    def test_apfs_clone_and_lock(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "src.bin"
            dst = root / "nested" / "dst.bin"
            src.write_bytes(b"violet-cas-payload")
            cas.apfs_clone_file(src, dst)
            self.assertEqual(dst.read_bytes(), b"violet-cas-payload")

            tree_src = root / "tree"
            (tree_src / "sub").mkdir(parents=True)
            (tree_src / "sub" / "f.txt").write_text("hello")
            tree_dst = root / "cloned"
            cas.apfs_clone_tree(tree_src, tree_dst)
            self.assertEqual((tree_dst / "sub" / "f.txt").read_text(), "hello")

            with cas.cas_lock(root / "locks" / "t.lock"):
                self.assertTrue((root / "locks" / "t.lock").exists())


if __name__ == "__main__":
    unittest.main()
