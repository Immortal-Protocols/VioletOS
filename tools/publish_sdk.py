"""Package the violet crate for crates.io as violet-os-sdk.

    python3 tools/publish_sdk.py            stage, then `cargo package` (builds and checks the .crate; uploads nothing)
    python3 tools/publish_sdk.py --publish  stage, then `cargo publish` (permanent: a version can never be replaced)

In this tree the crate is the package `violet` at apps/lib/violet, and the
name `violet` on crates.io belongs to someone else. So the published package
is a staged copy under build/sdk-crate with three changes: the package is named
violet-os-sdk and its library stays `violet`, so `use violet::...` is the
same in both; its version is the first one apps/lib/violet/CHANGELOG.md
lists (the in-tree version stays, because the tree's builds are locked to
it); and every file the sources include from outside the crate
(a shared module, Store keys, test fixtures) is copied to vendored/ in the copy and the path
that names it rewritten, because a published crate holds only its own folder.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATE = ROOT / "apps/lib/violet"
STAGE = ROOT / "build/sdk-crate"
NAME = "violet-os-sdk"
INCLUDE = re.compile(r'((?:include_(?:bytes|str)!\(\s*|#\[path\s*=\s*)")([^"]+)(")')


def release(changelog):
    """The version to publish: the first one CHANGELOG.md lists."""
    found = re.search(r"(?m)^## (\d+\.\d+\.\d+)$", changelog)
    if not found:
        raise ValueError("apps/lib/violet/CHANGELOG.md: no `## X.Y.Z` heading")
    return found.group(1)


def manifest(text, version):
    """The staged Cargo.toml: the published name and version, and the library still `violet`."""
    out, count = re.subn(r'(?m)^name = "violet"$', f'name = "{NAME}"', text, count=1)
    out, versions = re.subn(r'(?m)^version = "[^"]+"$', f'version = "{version}"', out, count=1)
    if count != 1 or versions != 1 or "\n[lib]" in text:
        raise ValueError("apps/lib/violet/Cargo.toml: expected one `name = \"violet\"`, one version and no [lib] table")
    return out.replace("\n[dependencies]", '\n[lib]\nname = "violet"\n\n[dependencies]', 1)


def vendor(source, stage_file, crate=CRATE, stage=STAGE, root=ROOT):
    """Rewrite the includes of one staged source file that leave the crate; returns (text, files to copy)."""
    copies = {}

    def one(match):
        target = (source.parent / match.group(2)).resolve()
        if target.is_relative_to(crate):
            return match.group(0)
        if not target.is_relative_to(root) or not target.is_file():
            raise ValueError(f"{source}: {match.group(2)} is not a file of this repository")
        kept = stage / "vendored" / target.relative_to(root)
        copies[target] = kept
        return match.group(1) + os.path.relpath(kept, stage_file.parent) + match.group(3)

    return INCLUDE.sub(one, source.read_text()), copies


def stage():
    shutil.rmtree(STAGE, ignore_errors=True)
    tracked = subprocess.run(["git", "ls-files", "-z", "."], cwd=CRATE, check=True, capture_output=True).stdout
    for name in filter(None, tracked.decode().split("\0")):
        to = STAGE / name
        to.parent.mkdir(parents=True, exist_ok=True)
        if name.endswith(".rs"):
            text, copies = vendor(CRATE / name, to)
            to.write_text(text)
            for source, kept in copies.items():
                kept.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, kept)
        else:
            shutil.copyfile(CRATE / name, to)
    version = release((CRATE / "CHANGELOG.md").read_text())
    (STAGE / "Cargo.toml").write_text(manifest((CRATE / "Cargo.toml").read_text(), version) + "\n[workspace]\n")
    shutil.copyfile(ROOT / "LICENSE", STAGE / "LICENSE")
    return STAGE


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--publish", action="store_true", help="upload to crates.io (permanent)")
    p.add_argument("--stage-only", action="store_true", help="write build/sdk-crate and stop")
    a = p.parse_args()
    where = stage()
    print(f"staged {NAME} in {where}")
    if a.stage_only:
        return 0
    command = ["cargo", "publish" if a.publish else "package", "--allow-dirty"]
    return subprocess.run(command, cwd=where).returncode


if __name__ == "__main__":
    sys.exit(main())
