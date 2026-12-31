"""The reviewer attests source and behavior. Only a separate trusted job can issue a grant."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import time

import store_build as builder
import store_index as idx
from store_index import require

PREFIX = "/violet-reviewed "
FIELDS = {"decision", "repo", "repo_id", "owner_id", "tag", "release_id", "asset_id", "source_commit",
          "sha256", "builder_sha256", "source", "dependencies", "permissions", "behavior"}


def unique(pairs):
    require(len(dict(pairs)) == len(pairs), "Duplicate field")
    return dict(pairs)


def request(event, expected, now):
    actor = event["sender"]
    comment = event["comment"]
    require(event["repository"]["full_name"] == "Immortal-Protocols/VioletOS"
            and event["action"] == "created" and event["issue"].get("pull_request")
            and event["issue"]["state"] == "open" and actor["type"] == "Bot"
            and actor["id"] == comment["user"]["id"] == idx.identity(expected), "Unknown reviewer")
    stamp = datetime.fromisoformat(comment["created_at"].replace("Z", "+00:00"))
    require(0 <= now - stamp.timestamp() <= 3600, "Expired proposal")
    body = comment["body"]
    require(body.startswith(PREFIX) and len(body) <= 8192, "Invalid proposal")
    data = json.loads(body[len(PREFIX):], object_pairs_hook=unique)
    require(set(data) == FIELDS and data["decision"] == "pass", "Incomplete or unsuccessful review")
    for key in ("repo_id", "owner_id", "asset_id", "release_id"):
        idx.identity(data[key])
    for key in ("source", "dependencies", "permissions", "behavior"):
        require(isinstance(data[key], str) and 20 <= len(data[key].strip()) <= 1500,
                "Supply the review findings for " + key)
    require(re.fullmatch(r"[\w-]+/[\w-][\w.-]*", data["repo"], re.ASCII)
            and re.fullmatch(r"[\w-][\w.-]{0,127}", data["tag"], re.ASCII)
            and builder.COMMIT.fullmatch(data["source_commit"]) and idx.HEX.fullmatch(data["sha256"])
            and idx.HEX.fullmatch(data["builder_sha256"]), "Bad review identity")
    return data


def snapshot(data):
    rid, owner, commit, release, assets = builder.release(data["repo"], data["tag"])
    require((rid, owner, commit, release) == tuple(data[k] for k in
            ("repo_id", "owner_id", "source_commit", "release_id")), "Release changed")
    require(any(name.endswith("-violet-aarch64.elf") and asset == data["asset_id"]
                and digest == "sha256:" + data["sha256"] for name, digest, _, asset in assets),
            "Reviewed ELF has changed")


def compare(data, evidence):
    docker = evidence["docker"]
    require(evidence["repo_id"] == data["repo_id"] and evidence["sha256"] ==
            docker["rebuild_sha256"] == data["sha256"] and all(
                docker[k] == data[k] for k in ("owner_id", "tag", "source_commit", "builder_sha256")),
            "Independent verifier disagrees with proposal")


def confirm_builder(data, directory="trusted-builder"):
    """Rebuild only with an allowlisted main revision, never a publisher builder."""
    commit = builder.resolve_builder(data["builder_sha256"])
    checked = builder.git(directory, "rev-parse", "HEAD").decode().strip()
    require(checked == commit, "Trusted builder checkout is not the allowlisted revision")
    actual = builder.fingerprint_checkout(directory)
    require(actual == data["builder_sha256"],
            f"Trusted builder fingerprint {actual} does not match {data['builder_sha256']}")
    return commit


def issue(data, old, authority, secret, directory=idx.STORE):
    # No arbitrary signing input. Reconstruct from the last verified snapshot.
    verdicts = old["verdicts"]
    _, body, blocks = idx.check_verdicts(verdicts, directory)
    rows = idx.check_grants(old, directory)
    rid = struct.pack("<Q", data["repo_id"])
    digest = bytes.fromhex(data["sha256"])
    require(rid + bytes(32) not in blocks and bytes(8) + digest not in blocks, "Blocked release")
    count = struct.unpack_from("<H", body, 12)[0]
    require(all(body[i:i+40] != rid + digest for i in range(16, 16 + 40 * count, 40)),
            "Already reviewed offline")
    require(all((r["repo_id"], r["sha256"]) != (data["repo_id"], data["sha256"]) for r in rows),
            "Already reviewed")
    key = bytes.fromhex(authority["key"])
    idx.openssl("verdict", idx.authority_payload(verdicts, key),
                signature=bytes.fromhex(authority["certificate"]), directory=directory)
    rows = rows + [{k: data[k] for k in ("repo_id", "sha256", "tag")}]
    signature = idx.openssl("index", idx.grant_payload(verdicts, rows), private=secret)
    value = dict(authority, reviews=rows, signature=signature.hex())
    idx.carry_grants(old, verdicts, value, directory)
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["resolve", "rebuild", "issue", "authority-payload"])
    parser.add_argument("--public-key")
    args = parser.parse_args()
    if args.action == "authority-payload":
        body = idx.verdict_bytes(json.loads((idx.STORE / "verdicts.json").read_text()))
        public = bytes.fromhex(args.public_key)
        require(public != idx.public("index"), "Use a distinct key")
        sys.stdout.buffer.write(idx.authority_payload(dict(body=body.hex()), public))
        return
    secret = os.environ.pop("STORE_REVIEW_KEY", "").encode()
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    data = request(event, 375799698, time.time())
    snapshot(data)
    if args.action == "resolve":
        commit = builder.resolve_builder(data["builder_sha256"])
        print(json.dumps(dict(commit=commit, builder_sha256=data["builder_sha256"]),
                         indent=2, sort_keys=True))
        if os.environ.get("GITHUB_OUTPUT"):
            with open(os.environ["GITHUB_OUTPUT"], "a") as out:
                print("commit=" + commit, file=out)
        return
    if args.action == "rebuild":
        confirm_builder(data)
        output = subprocess.check_output([sys.executable, "tools/store_build.py", "verify",
                                          data["repo"], data["tag"]], cwd="trusted-builder")
        compare(data, json.loads(output))
        return
    old = idx.previous()
    idx.require_fresh(old, int(time.time()))
    current = idx.verdict_bytes(json.loads((idx.STORE / "verdicts.json").read_text()))
    require(current == bytes.fromhex(old["verdicts"]["body"]), "Publish offline decisions first")
    value = issue(data, old, json.loads((idx.STORE / "review-authority.json").read_text()), secret)
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print("grant=" + json.dumps(value, separators=(",", ":")), file=out)


if __name__ == "__main__":
    main()
