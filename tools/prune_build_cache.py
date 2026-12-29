#!/usr/bin/env python3
"""Drop what a later build can't use from the build caches, before CI saves them.

    python3 tools/prune_build_cache.py [--keep 2]

A saved cache is restored, added to and saved again, so without this it grows
with every change. Everything removed is rebuilt if it is ever wanted.

- build/cas: of each component (`audio-<key>`), the newest `--keep` builds stay.
- build/tests/cas: a source change replaces a test's manifest but leaves the
  old output behind. Outputs that no manifest names go.
"""
import argparse
from pathlib import Path
import re
import shutil

REPO = Path(__file__).resolve().parents[1]


def prune_builds(cas, keep):
    dropped = 0
    for layer in ("components", "root64"):
        named = {}
        for entry in (cas / layer).glob("*-*"):
            manifest = entry / "manifest.json"
            built = manifest.stat().st_mtime_ns if manifest.is_file() else 0
            named.setdefault(entry.name.rpartition("-")[0], []).append((built, entry))
        for entries in named.values():
            for _, entry in sorted(entries, reverse=True)[keep:]:
                shutil.rmtree(entry)
                dropped += 1
    return dropped


def prune_tests(cas):
    wanted = set()
    for manifest in (cas / "manifests").glob("*"):
        wanted.update(re.findall(r"\b[0-9a-f]{64}\b", manifest.read_text()))
    dropped = 0
    for blob in (cas / "blobs").glob("*"):
        if blob.name not in wanted:
            blob.unlink()
            dropped += 1
    return dropped


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--keep", type=int, default=2)
    args = parser.parse_args()
    print(f"dropped {prune_builds(REPO / 'build/cas', args.keep)} old component builds"
          f" and {prune_tests(REPO / 'build/tests/cas')} old test outputs")


if __name__ == "__main__":
    main()
