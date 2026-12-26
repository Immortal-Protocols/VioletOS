"""AArch64 Moto G Pure ramdisk. The digest covers the original newc archive."""
import hashlib
import lzma
import struct

MAGIC = b"VLZ1"
HEADER = struct.Struct("<4sII32s")
MAX_PACKED = 16 << 20  # Includes the header. The complete v2 boot payload must fit too.
MAX_OUTPUT = 96 << 20
_FILTERS = [{"id": lzma.FILTER_LZMA1, "preset": 6, "dict_size": 64 << 20,
             "lc": 3, "lp": 0, "pb": 2}]


def pack(data: bytes) -> bytes:
    """One raw LZMA1 stream with an end marker, preceded by lengths and the CPIO hash."""
    if not 0 < len(data) <= MAX_OUTPUT:
        raise ValueError(f"VLZ1 archive size {len(data)} outside 1..{MAX_OUTPUT}")
    stream = lzma.compress(data, format=lzma.FORMAT_RAW, filters=_FILTERS)
    size = HEADER.size + len(stream)
    if size > MAX_PACKED:
        raise ValueError(f"VLZ1 ramdisk is {size} bytes, exceeding {MAX_PACKED} by {size - MAX_PACKED}")
    return HEADER.pack(MAGIC, len(stream), len(data), hashlib.sha256(data).digest()) + stream


def unpack(data: bytes) -> bytes:
    """Check one complete ramdisk, excluding any Android boot image alignment padding."""
    if not HEADER.size < len(data) <= MAX_PACKED:
        raise ValueError("invalid VLZ1 ramdisk size")
    magic, packed, size, digest = HEADER.unpack_from(data)
    if magic != MAGIC or packed != len(data) - HEADER.size or not 0 < size <= MAX_OUTPUT:
        raise ValueError("invalid VLZ1 header")
    try:
        decoder = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=_FILTERS)
        # Allow one extra byte to detect an understated output size without
        # inflating arbitrarily far, even when the first N bytes hash correctly.
        archive = decoder.decompress(memoryview(data)[HEADER.size:], max_length=size + 1)
    except lzma.LZMAError as exc:
        raise ValueError(f"invalid VLZ1 stream: {exc}") from exc
    if len(archive) != size or not decoder.eof or decoder.unused_data:
        raise ValueError("invalid VLZ1 size, end marker or trailing bytes")
    if hashlib.sha256(archive).digest() != digest:
        raise ValueError("VLZ1 archive digest mismatch")
    return archive
