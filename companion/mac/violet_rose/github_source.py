"""Unpack a GitHub source archive into a fresh directory in the builder workspace."""
from pathlib import Path, PurePosixPath
import shutil
import sys
import tarfile


def unpack(archive, dest):
    total = 0
    root = None
    with tarfile.open(archive, "r:gz") as tar:
        for count, member in enumerate(tar):
            path = PurePosixPath(member.name)
            if (not path.parts or path.is_absolute() or ".." in path.parts
                    or ".git" in path.parts or count >= 10000):
                raise ValueError("Unexpected archive path or file count")
            if root is None:
                root = path.parts[0]
            if path.parts[0] != root:
                raise ValueError("Expected one repository in the archive")
            if member.isdir():
                continue
            if not member.isfile() or len(path.parts) < 2:
                raise ValueError("Expected regular source files")
            total += member.size
            if total > 64 << 20:
                raise ValueError("Expanded app sources exceed 64 MiB")
            target = dest.joinpath(*path.parts[1:])
            target.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(member) as source, target.open("xb") as output:
                shutil.copyfileobj(source, output)


if __name__ == "__main__":
    unpack(Path(sys.argv[1]), Path(sys.argv[2]))
