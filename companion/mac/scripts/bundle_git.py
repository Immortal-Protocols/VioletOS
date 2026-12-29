"""Build the standalone history helper and ship its exact source alongside it."""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from mac_build_utils import inspect_macho, sha256_file

VERSION = "2.56.1"
ARCHIVE = f"git-{VERSION}.tar.xz"
# https://www.kernel.org/pub/software/scm/git/sha256sums.asc
SHA256 = "f0b0bf89264b9bd2e1c640363e7529643989da76281600473c50745cd34a607f"
LICENSE_SHA256 = "5b2198d1645f767585e8a88ac0499b04472164c0d2da22e75ecf97ef443ab32e"
RECIPE = Path(__file__).with_name("build_git_helper.sh")
SOURCE_DIR = "Git-Source"


def verify(contents: Path) -> list[str]:
    problems = []
    git = contents / "Helpers/git"
    info = inspect_macho(git) if git.is_file() and not git.is_symlink() else None
    if not info or not os.access(git, os.X_OK) or info["archs"] != ["arm64"]:
        problems.append("Missing or invalid standalone arm64 executable: Contents/Helpers/git")
    elif any(not lib.startswith(("/usr/lib/", "/System/Library/")) or "libxcselect" in lib
             for lib in info["libs"]):
        problems.append("Unexpected Git dependency in Contents/Helpers/git")
    return problems + verify_sources(contents)


def verify_sources(contents: Path) -> list[str]:
    problems = []
    source = contents / "Resources" / SOURCE_DIR
    for name, digest in [(ARCHIVE, SHA256), ("COPYING", LICENSE_SHA256), (RECIPE.name, sha256_file(RECIPE))]:
        path = source / name
        if source.is_symlink() or path.is_symlink() or not path.is_file() or sha256_file(path) != digest:
            problems.append(f"Missing or incorrect Git source file: {name}")
    return problems


def stage(cache: Path, fetch: bool) -> Path:
    import fcntl

    cache.mkdir(parents=True, exist_ok=True)
    archive = cache / ARCHIVE
    # Share one local build across Xcode and release assembly. Never fetch a binary.
    output = cache / f"git-{SHA256}-{sha256_file(RECIPE)}"
    with (cache / "git.lock").open("a") as lock, tempfile.TemporaryDirectory(dir=cache) as tmp:
        fcntl.flock(lock, fcntl.LOCK_EX)
        work = Path(tmp)
        if not archive.is_file():
            if not fetch:
                raise SystemExit(f"Missing {archive}. Stage with bundle_git.py --cache {cache} --fetch")
            download = work / ARCHIVE
            subprocess.run(["/usr/bin/curl", "--proto", "=https", "-fsSL", "--retry", "2",
                            "-o", str(download), f"https://www.kernel.org/pub/software/scm/git/{ARCHIVE}"],
                           check=True)
            if sha256_file(download) != SHA256:
                raise SystemExit(f"Git source checksum mismatch: {download}")
            download.replace(archive)
        if archive.is_symlink() or sha256_file(archive) != SHA256:
            raise SystemExit(f"Git source checksum mismatch: {archive}")
        binary = output / "git"
        stamp = output / "git.sha256"
        if (binary.is_file() and not binary.is_symlink() and stamp.is_file()
                and stamp.read_text() == sha256_file(binary)
                and (output / "COPYING").is_file() and sha256_file(output / "COPYING") == LICENSE_SHA256):
            return output

        subprocess.run(["/usr/bin/tar", "-xf", str(archive), "-C", str(work)], check=True)
        src = work / f"git-{VERSION}"
        env = {"TMPDIR": str(work), "PATH": "/usr/bin:/bin"}
        if os.getenv("DEVELOPER_DIR"):
            env["DEVELOPER_DIR"] = os.environ["DEVELOPER_DIR"]
        subprocess.run(["/bin/sh", str(RECIPE.resolve())], cwd=src, env=env, check=True)
        if sha256_file(src / "COPYING") != LICENSE_SHA256:
            raise SystemExit("Git license mismatch")
        output.mkdir(exist_ok=True)
        for name in ("git", "COPYING"):
            (src / name).replace(output / name)
        stamp.write_text(sha256_file(binary))
        return output


def bundle(contents: Path, cache: Path, fetch: bool) -> None:
    built = stage(cache.resolve(), fetch)
    source = contents / "Resources" / SOURCE_DIR
    helpers = contents / "Helpers"
    source.mkdir(parents=True, exist_ok=True)
    helpers.mkdir(parents=True, exist_ok=True)
    if source.is_symlink() or helpers.is_symlink():
        raise SystemExit("Refusing linked Git bundle directory")
    git = helpers / "git"
    for src, dst in [(built / "git", git), (built / "COPYING", source / "COPYING"),
                     (cache / ARCHIVE, source / ARCHIVE), (RECIPE, source / RECIPE.name)]:
        dst.unlink(missing_ok=True)
        shutil.copyfile(src, dst)
        dst.chmod(0o755 if dst == git else 0o644)
    problems = verify(contents)
    if problems:
        raise SystemExit("\n".join(problems))
    version = subprocess.check_output([str(git.resolve()), "--version"], text=True,
                                      env={"PATH": "/nonexistent", "GIT_EXEC_PATH": "/nonexistent"})
    if version.strip() != f"git version {VERSION}":
        raise SystemExit(f"Unexpected Git version: {version}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--contents", type=Path)
    parser.add_argument("--fetch", action="store_true")
    args = parser.parse_args()
    if args.contents:
        bundle(args.contents, args.cache, args.fetch)
    else:
        stage(args.cache.resolve(), args.fetch)
