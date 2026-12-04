"""Profile configuration directory and durable file writes."""
from __future__ import annotations

import contextlib
import os
import tempfile
from pathlib import Path

CONFIG_ENV = "VIOLET_VOICE_CONFIG_DIR"


def config_dir() -> Path:
    """The voice profile directory (created 0700; an existing one is tightened to 0700)."""
    raw = os.environ.get(CONFIG_ENV) or os.environ.get("ROSE_CONFIG_DIR")
    path = Path(raw).expanduser() if raw else Path.home() / ".config" / "violet-voice"
    path.mkdir(mode=0o700, parents=True, exist_ok=True)
    os.chmod(path, 0o700)
    return path


def atomic_write(path: Path, data: bytes) -> None:
    """Write ``data`` to ``path`` as a 0600 file via a temporary file and rename."""
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.", suffix=".tmp")
    try:
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "wb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
    except BaseException:
        with contextlib.suppress(OSError):
            os.unlink(tmp)
        raise
    with contextlib.suppress(OSError):
        dfd = os.open(path.parent, os.O_RDONLY)
        try:
            os.fsync(dfd)
        finally:
            os.close(dfd)
