#!/usr/bin/env python3
"""Keep Cargo's work between CI runs, where every checkout is new.

    python3 tools/source_times.py restore build/open-cargo    after the cache is restored, before the build
    python3 tools/source_times.py save build/open-cargo       after the build, before the cache is saved

Cargo rebuilds a crate when one of its sources is newer than its last build. A
fresh checkout makes every file new, so the workspace's own crates were rebuilt
on every run. `save` writes, inside the target directory it describes, each
tracked file's Git object ID and modification time. `restore` gives a file its
recorded time back when its contents are the recorded ones, as if the checkout
had stayed on disk. A file that is new, changed, or changed back since then
keeps its checkout time, which is later than any cached output, and what reads
it is rebuilt.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

NAME = ".source-times.json"


def tracked(repo):
    """{path: object ID} of the regular files whose contents on disk are the index's."""
    def git(*args):
        return subprocess.run(["git", *args, "-z"], cwd=repo, check=True, capture_output=True).stdout.decode("utf-8", "surrogateescape").split("\0")
    subprocess.run(["git", "update-index", "-q", "--refresh"], cwd=repo, stdout=subprocess.DEVNULL)
    touched = set(git("diff-files", "--name-only"))
    found = {}
    for row in filter(None, git("ls-files", "-s")):
        (mode, blob, stage), path = row.split("\t", 1)[0].split(), row.split("\t", 1)[1]
        if mode in ("100644", "100755") and stage == "0" and path not in touched:
            found[path] = blob
    return found


def save(repo, target):
    if not target.is_dir():
        return 0
    rows = {path: [blob, os.stat(repo / path).st_mtime_ns] for path, blob in tracked(repo).items()}
    fresh = target / (NAME + ".new")
    fresh.write_text(json.dumps(rows))
    os.replace(fresh, target / NAME)
    return len(rows)


def restore(repo, target):
    record = target / NAME
    try:
        rows = json.loads(record.read_text())
    except (OSError, ValueError):
        return 0
    # The record describes the outputs as they are now. A build that stops half
    # way must not be saved with it.
    record.unlink()
    kept = 0
    for path, blob in tracked(repo).items():
        old = rows.get(path)
        if old and old[0] == blob:
            os.utime(repo / path, ns=(old[1], old[1]))
            kept += 1
    return kept


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("action", choices=("save", "restore"))
    parser.add_argument("target", type=Path, help="the Cargo target directory")
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    args = parser.parse_args(argv)
    count = (save if args.action == "save" else restore)(args.repo, args.target)
    print(f"source times: {args.action}d {count} files for {args.target}")


if __name__ == "__main__":
    sys.exit(main())
