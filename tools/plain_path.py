"""Paths that make, configure scripts and shell wrappers can take as one word.

A checkout under a folder with a space in its name ("~/Desktop/CLAUDE CODE/...")
breaks every tool that splits on spaces: musl's and zlib's Makefiles split
DESTDIR into two targets, CPython's makesetup splits Setup.local, and a CC
of "clang --sysroot=<path>" falls apart in every configure script. Quoting
cannot help there, because those tools split the value themselves.

plain(path) returns `path` itself when it is already one shell word, and
otherwise a symbolic link to it in a folder of this user's own under the
temporary directory, named after a digest of the path so the same path gets
the same link on every run (a configured CPython build keeps working).
Programs run through argv lists need none of this: only values that a tool
splits again (make variables, CC strings, generated scripts) go through it.
"""
import hashlib
import os
from pathlib import Path
import re
import tempfile

UNSAFE = re.compile(r"[^\w@%+=:,./-]", re.ASCII)   # shlex.quote's test for a word that needs quoting


def needs_alias(path):
    return bool(UNSAFE.search(str(path)))


def links_folder():
    """This user's folder of links: created private, and refused if it is anyone else's."""
    base = Path(tempfile.gettempdir())
    if needs_alias(base):
        base = Path("/tmp")
    folder = base / f"violet-paths-{os.getuid()}"
    try:
        folder.mkdir(mode=0o700)
    except FileExistsError:
        pass
    info = os.lstat(folder)
    if not folder.is_dir() or folder.is_symlink() or info.st_uid != os.getuid() or info.st_mode & 0o022:
        raise SystemExit(f"{folder} is not a private folder of this user's: remove it and build again")
    return folder


def plain(path):
    """`path`, or a link to it whose own path has no spaces or other characters a shell splits on."""
    path = Path(path)
    if not needs_alias(path):
        return path
    path = path.absolute()
    name = path.name if not needs_alias(path.name) else ""
    link = links_folder() / (hashlib.sha256(str(path).encode()).hexdigest()[:16] + (f"-{name}" if name else ""))
    if not (link.is_symlink() and os.readlink(link) == str(path)):
        part = link.with_name(f".{link.name}.{os.getpid()}")
        part.unlink(missing_ok=True)
        part.symlink_to(path)
        part.replace(link)
    return link
