"""Resolve one daily branch once, then verify the same pin on both release builders."""
from __future__ import annotations

import argparse
from datetime import date
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
VARIABLE = "VIOLET_RELEASE_SOURCE"
# Switch in a separate rollout after the first cut and both builder rehearsals.
REQUIRE_DAILY_FOR_PUBLICATION = False
ORIGINS = {"https://github.com/Immortal-Protocols/VioletOS", "git@github.com:Immortal-Protocols/VioletOS",
           "ssh://git@github.com/Immortal-Protocols/VioletOS"}


def git(repo: Path, *args: str) -> str:
    try:
        return subprocess.check_output(
            ["git", *args], cwd=repo, text=True, timeout=60, stdin=subprocess.DEVNULL,
            env={**os.environ, "GIT_TERMINAL_PROMPT": "0"},
        ).strip()
    except (subprocess.SubprocessError, OSError) as exc:
        raise SystemExit(f"Cannot verify daily release source ({args[0]}): {exc}") from None


def resolve(repo: Path, branch: str) -> str:
    """Read the exact head. Never infer a date, fetch an arbitrary ref or move a branch."""
    try:
        if not re.fullmatch(r"release/[0-9]{4}-[0-9]{2}-[0-9]{2}", branch):
            raise ValueError
        date.fromisoformat(branch.split("/")[1])
    except ValueError:
        raise SystemExit("Expected release/YYYY-MM-DD with a valid UTC date") from None
    if git(repo, "remote", "get-url", "origin").removesuffix(".git") not in ORIGINS:
        raise SystemExit("Use the official Immortal-Protocols/VioletOS origin")
    ref = f"refs/heads/{branch}"
    sha, _, found = git(repo, "ls-remote", "--heads", "origin", ref).partition("\t")
    if found != ref or not re.fullmatch("[0-9a-f]{40}", sha):
        raise SystemExit(f"Missing or ambiguous origin/{branch}")
    return f"{branch}@{sha}"


def check(repo: Path, *, publishing: bool = False) -> str | None:
    pin = os.environ.get(VARIABLE)
    if pin is None and not (publishing and REQUIRE_DAILY_FOR_PUBLICATION):
        return None
    branch, _, sha = (pin or "").partition("@")
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise SystemExit(f"Set {VARIABLE}=release/YYYY-MM-DD@<full commit SHA>")
    if resolve(repo, branch) != pin:
        raise SystemExit(f"origin/{branch} moved. Review and pin a new candidate for both products.")
    if git(repo, "branch", "--show-current") not in ("", branch) or git(repo, "rev-parse", "HEAD") != sha:
        raise SystemExit(f"Use a detached worktree or the matching branch at {pin}")
    if git(repo, "status", "--porcelain", "--untracked-files=all"):
        raise SystemExit("Daily release source is dirty")
    return pin


def verify_artifact(pin: str | None, stamp: str | None, commit: str | None) -> None:
    if stamp != pin or (pin and commit != pin.split("@")[1]):
        raise SystemExit(f"Artifact does not match {VARIABLE}. Rebuild from the pinned daily source.")


def pair(pin: str, ota: Path, mac: Path) -> dict:
    """Compare already verified publisher outputs before approving a paired release."""
    import publish_ota
    import ota_bundle

    meta = json.loads(mac.read_text())
    verify_artifact(pin, meta.get("release_source"), meta.get("source_commit"))
    bundle = ota.read_bytes()
    _, version, target, _, length, digest = ota_bundle.fields(bundle[:ota_bundle.SECTOR])
    payload = bundle[ota_bundle.SECTOR:]
    if length > len(payload) or hashlib.sha256(payload).digest() != digest:
        raise SystemExit("OTA payload differs from its manifest")
    publish_ota.check_source(payload[:length], pin)
    return {
        "release_source": pin,
        "os": {"target": target.decode("ascii"), "version": version, "sha256": hashlib.sha256(bundle).hexdigest()},
        "mac": {key: meta[key] for key in ("version", "build", "filename", "sha256")},
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("branch", nargs="?", help="Resolve release/YYYY-MM-DD. Omit to check the exported pin.")
    parser.add_argument("--ota", type=Path, help="Verified .vota for a paired release")
    parser.add_argument("--mac", type=Path, help="Verified Mac release-metadata.json")
    args = parser.parse_args()
    if bool(args.ota) != bool(args.mac) or (args.ota and args.branch):
        parser.error("For a pair, set the pin and supply both --ota and --mac without a branch")
    if args.branch:
        print(resolve(ROOT, args.branch))
    else:
        pin = check(ROOT)
        if not pin:
            parser.error(f"Set {VARIABLE} first")
        print(json.dumps(pair(pin, args.ota, args.mac), indent=2) if args.ota else pin)
