"""Print the digest kept for a chunked VBDL by runtime/open/appstore.rs."""
import hashlib
from pathlib import Path
import struct
import sys


def pin(path):
    with Path(path).open("rb") as handle:
        header = handle.read(64)
        if header[:8] != b"VBDL1\0\0\0" or struct.unpack_from("<II", header, 8) != (1, 1):
            raise ValueError("expected a chunked VBDL1 bundle")
        end = max(sum(struct.unpack_from("<II", header, i)) for i in (20, 28, 36, 48))
        handle.seek(0)
        metadata = handle.read(end)
        if len(metadata) != end:
            raise ValueError("incomplete bundle")
        return hashlib.sha256(metadata).hexdigest()


if __name__ == "__main__":
    print(pin(sys.argv[1]))
