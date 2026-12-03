"""Install the pinned Apple Silicon nanoattention runtime alongside Rose's Python."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile

COMMIT = "b5f30899256a62a8095a61c06825faefade18c99"
VERSION = "0.3.4"


def unpack(url, digest, directory, destination, prefix, include):
    archive = directory / "download.tar.gz"
    subprocess.run(["/usr/bin/curl", "--fail", "--silent", "--show-error", "--location",
                    "--retry", "3", "--output", str(archive), url], check=True)
    with archive.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
            raise ValueError(f"Unexpected checksum for {url}")
    with tarfile.open(archive) as tar:
        for member in tar:
            relative = member.name.removeprefix(prefix)
            if not member.isfile() or not include(relative):
                continue
            path = destination / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(member) as source, path.open("wb") as target:
                shutil.copyfileobj(source, target)


def install_runtime(environment):
    # inkling_launch.py takes both from these when set: nothing to install.
    if os.environ.get("VIOLET_NANO_BINARY") and os.environ.get("VIOLET_NANO_TOOLS"):
        return
    runtime = environment / f"nanoattention-{VERSION}"
    if runtime.is_dir():
        return
    with tempfile.TemporaryDirectory(dir=environment) as stage:
        directory = Path(stage)
        prepared = directory / "runtime"
        unpack(f"https://github.com/justrach/nanoattention/releases/download/v{VERSION}/nano-aarch64-macos.tar.gz",
               "862d38bbbed9844865847c9c72a9eaa272ba608bd17d89e13c23f899573b3e87",
               directory, prepared, "", lambda path: path in ("nano", "LICENSE", "THIRD_PARTY_NOTICES.md"))
        (prepared / "nano").chmod(0o755)
        unpack(f"https://codeload.github.com/justrach/nanoattention/tar.gz/{COMMIT}",
               "bbb7948d539170e16dea4d27d5479b2b9af1a8cbc29433824bec837ba171023f",
               directory, prepared, f"nanoattention-{COMMIT}/",
               lambda path: path.startswith(("tools/", "src/mega/presets/")))
        try:
            prepared.rename(runtime)
        except OSError:
            if not runtime.is_dir():
                raise
