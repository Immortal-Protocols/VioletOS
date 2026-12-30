"""Provision the checkout companion's sparse disk without resetting an existing phone."""
import fcntl
import os
from pathlib import Path
import shutil
import struct
import tempfile
import zlib

import root_key

MIB = 1 << 20
LARGE = 1024 * MIB
LEGACY = 16 * MIB
# services/storage/extent.rs, records.rs. Both encrypted extents use
# relative sector numbers. The location record itself uses absolute sectors.
RECORD = 1122
OLD_DATA = (28672, 4096)
NEW_DATA = (1572864, 262144)


def _place(first, count):
    sector = bytearray(512)
    struct.pack_into("<24s4I", sector, 0, b"VioletOS data place v1\n", first, count, 0, 1)
    struct.pack_into("<I", sector, 508, zlib.crc32(sector[:508]))
    return sector


def _migrate(path, src, env):
    # Never edit the live file. A failed upgrade can be retried with the
    # original disk and its unchanged .packages and .rootkey siblings.
    fcntl.lockf(src, fcntl.LOCK_EX | fcntl.LOCK_NB)
    if not os.path.samestat(os.fstat(src.fileno()), path.stat()):
        raise RuntimeError("Preview disk changed during startup")
    data = src.read(LEGACY + 1)
    if len(data) <= LEGACY and not data.strip(b"\0"):
        src.truncate(LARGE)
        return
    records = slice(RECORD * 512, (RECORD + 2) * 512)
    if len(data) != LEGACY or data[records] != _place(*OLD_DATA) * 2:
        raise RuntimeError(f"Unrecognized Preview disk layout at {path}. Original disk left untouched.")
    key = Path(env.get("VIOLET_ROOT_KEY") or str(path) + ".rootkey")
    if not key.is_file() or root_key.parse(key.read_bytes()) is None:
        raise RuntimeError(f"Missing or invalid Preview root key for {path}")

    with tempfile.TemporaryDirectory(dir=path.parent, prefix=".upgrade-") as tmp:
        replacement = Path(tmp) / path.name
        with replacement.open("xb") as out:
            os.fchmod(out.fileno(), 0o600)
            out.truncate(LARGE)
            prefix = bytearray(data[:2 * MIB])
            prefix[records] = _place(*NEW_DATA) * 2
            out.write(prefix)
            out.seek(256 * MIB)
            out.write(data[2 * MIB:14 * MIB])
            out.seek(NEW_DATA[0] * 512)
            # Keep the original filesystem size in its volume header.
            out.write(data[14 * MIB:])
            out.flush()
            os.fsync(out.fileno())
        backup = Path(tempfile.mkdtemp(dir=path.parent, prefix=path.name + ".backup-"))
        with (backup / path.name).open("xb") as original:
            original.write(data)
            original.flush()
            os.fsync(original.fileno())
        for suffix in (".packages", ".rootkey"):
            sibling = Path(str(path) + suffix)
            if sibling.exists():
                shutil.copy2(sibling, backup / sibling.name)
        os.replace(replacement, path)


def prepare_disk(image, env):
    override = env.get("VIOLET_EMULATOR_DISK")
    path = Path(override) if override else image / "stopwatch.disk"
    # The checkout companion passes the viewer handshake path. Standalone
    # runs and test images keep their compact default.
    large = override or env.get("VIOLET_VIEWER_RAM")
    try:
        with path.open("xb") as disk:
            disk.truncate(LARGE if large else LEGACY)
    except FileExistsError:
        size = path.stat().st_size
        if large and size < LARGE:
            if path.is_symlink():
                raise RuntimeError(f"Refusing to replace a symlink at {path}")
            with path.open("r+b") as disk:
                _migrate(path, disk, env)
        elif size < LEGACY:
            with path.open("r+b") as disk:
                disk.truncate(LEGACY)
    return path
