#!/usr/bin/env python3
"""Sign a Store release file with the developer's own key (docs/store-releases.md).

    python3 tools/store_sign.py keygen ~/.violet/demo-release.pem
    python3 tools/store_sign.py sign ~/.violet/demo-release.pem demo-violet-aarch64.elf --repo OWNER/REPO
    python3 tools/store_sign.py verify demo-violet-aarch64.elf --repo-id 123456789

`sign` writes FILE.vsig next to FILE. Publish it in the same GitHub release.
The phone records the key on the first signed install and refuses later
updates that are unsigned or signed by a different key.

The key is ECDSA P-256, the curve the Open Runtime already verifies (Store
verdicts, overlays), so the check adds no new crypto to the phone image.
The signed value is SHA-256("VDEVSIG1" || repository ID, u64 little-endian ||
SHA-256 of FILE), the file's GitHub-published digest. Signing never changes
FILE, so a Docker-reproduced release still matches byte for byte.
Uses the system `openssl`; the private key is never a command argument.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

MAGIC = b"VDEVSIG1"
SPKI_P256 = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")
LINE = re.compile(r"VDEVSIG1 ([0-9a-f]{130}) ([0-9a-f]{16,144})")
MAX_SIG_FILE = 512


def message(repo_id: int, artifact_sha256: bytes) -> bytes:
    if not 0 < repo_id < 2**53 or len(artifact_sha256) != 32:
        raise ValueError("invalid repository ID or digest")
    return hashlib.sha256(MAGIC + struct.pack("<Q", repo_id) + artifact_sha256).digest()


def _openssl(*args: str, data: bytes | None = None) -> bytes:
    result = subprocess.run(["openssl", *args], input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode != 0:
        raise RuntimeError(f"openssl {args[0]} failed: {result.stderr.decode(errors='replace').strip()}")
    return result.stdout


def keygen(path: Path) -> bytes:
    if path.exists():
        raise FileExistsError(f"{path} exists; keep your release key, do not replace it")
    pem = _openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout")
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "wb") as out:
        out.write(pem)
    return public_key(path)


def public_key(private: Path) -> bytes:
    der = _openssl("ec", "-in", str(private), "-pubout", "-outform", "DER")
    if not der.startswith(SPKI_P256) or len(der) != len(SPKI_P256) + 65:
        raise ValueError("not a P-256 key")
    return der[len(SPKI_P256):]


def sign(private: Path, artifact: bytes, repo_id: int) -> str:
    digest = message(repo_id, hashlib.sha256(artifact).digest())
    with tempfile.TemporaryDirectory() as tmp:
        m = Path(tmp) / "m"
        m.write_bytes(digest)
        # Without -rawin, pkeyutl signs its 32-byte input as the digest,
        # which is what the phone's verifier takes.
        sig = _openssl("pkeyutl", "-sign", "-inkey", str(private), "-in", str(m))
    line = f"VDEVSIG1 {public_key(private).hex()} {sig.hex()}\n"
    verify(line, artifact, repo_id)
    return line


def parse(text: str) -> tuple[bytes, bytes]:
    match = LINE.fullmatch(text.strip())
    if not match or len(text) > MAX_SIG_FILE:
        raise ValueError("not a VDEVSIG1 signature file")
    key = bytes.fromhex(match.group(1))
    if key[0] != 4:
        raise ValueError("expected an uncompressed P-256 key")
    return key, bytes.fromhex(match.group(2))


def verify(text: str, artifact: bytes, repo_id: int) -> bytes:
    """Return the key's fingerprint, as the phone records it."""
    key, sig = parse(text)
    digest = message(repo_id, hashlib.sha256(artifact).digest())
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "k").write_bytes(SPKI_P256 + key)
        (root / "m").write_bytes(digest)
        (root / "s").write_bytes(sig)
        result = subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-keyform", "DER", "-inkey", str(root / "k"),
                                 "-in", str(root / "m"), "-sigfile", str(root / "s")],
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode != 0:
        raise ValueError("signature does not verify for this file and repository")
    return hashlib.sha256(key).digest()


def repo_id(repo: str) -> int:
    if not re.fullmatch(r"[A-Za-z0-9-]+/[A-Za-z0-9._-]+", repo):
        raise ValueError("expected OWNER/REPO")
    request = urllib.request.Request(f"https://api.github.com/repos/{repo}",
                                     headers={"Accept": "application/vnd.github+json", "User-Agent": "violet-store-sign"})
    with urllib.request.urlopen(request, timeout=30) as response:
        value = json.load(response)["id"]
    if type(value) is not int:
        raise ValueError("GitHub returned no repository ID")
    return value


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    k = sub.add_parser("keygen", help="create a release key (mode 0600)")
    k.add_argument("key", type=Path)
    p = sub.add_parser("pubkey", help="print the key and the fingerprint phones record")
    p.add_argument("key", type=Path)
    for name in ("sign", "verify"):
        c = sub.add_parser(name)
        if name == "sign":
            c.add_argument("key", type=Path)
        c.add_argument("file", type=Path)
        who = c.add_mutually_exclusive_group(required=True)
        who.add_argument("--repo", help="OWNER/REPO, looked up on GitHub")
        who.add_argument("--repo-id", type=int, help="GitHub's numeric repository ID")
    args = parser.parse_args(argv)
    try:
        if args.command in ("keygen", "pubkey"):
            key = keygen(args.key) if args.command == "keygen" else public_key(args.key)
            print(f"public key   {key.hex()}\nfingerprint  {hashlib.sha256(key).hexdigest()}")
            return 0
        rid = args.repo_id if args.repo_id is not None else repo_id(args.repo)
        artifact = args.file.read_bytes()
        sig_path = args.file.with_name(args.file.name + ".vsig")
        if args.command == "sign":
            sig_path.write_text(sign(args.key, artifact, rid))
            print(f"wrote {sig_path} (repository {rid}); upload it with {args.file.name}")
        else:
            print(f"ok, developer fingerprint {verify(sig_path.read_text(), artifact, rid).hex()}")
        return 0
    except (OSError, ValueError, RuntimeError) as error:
        print(f"store_sign: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
