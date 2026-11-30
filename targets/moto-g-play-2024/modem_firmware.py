"""Pack the signed Khaje modem image for loading before the seL4 kernel."""
from pathlib import Path
import struct
import tarfile

MODEM_BASE = 0x4AB00000
MODEM_END = 0x51400000
MDT_SIZE = 9100
MAX_SEGMENTS = 32


def pack(archive: Path, output: Path, *, audio=False) -> None:
    name, magic, base, end, metadata_size, max_segments = (
        ("adsp", b"ADSP", 0x53800000, 0x55600000, 9580, 37) if audio else
        ("modem", b"MPSS", MODEM_BASE, MODEM_END, MDT_SIZE, MAX_SEGMENTS)
    )
    with tarfile.open(archive) as firmware:
        def read(name, expected):
            member = firmware.getmember(name)
            if not member.isfile() or member.size != expected:
                raise ValueError(f"unexpected {name} member in {archive}")
            with firmware.extractfile(member) as stream:
                return stream.read()

        mdt = read(name + ".mdt", metadata_size)
        if mdt[:7] != b"\x7fELF\x01\x01\x01" or struct.unpack_from("<H", mdt, 18)[0] != 164:
            raise ValueError("expected little-endian Hexagon ELF32 modem metadata")
        table, = struct.unpack_from("<I", mdt, 28)
        width, count = struct.unpack_from("<HH", mdt, 42)
        if table != 52 or width != 32 or count > max_segments or table + width * count > len(mdt):
            raise ValueError("invalid modem program header table")

        segments = []
        for index in range(count):
            kind, _, _, pa, size, memory, flags, _ = struct.unpack_from("<8I", mdt, table + index * width)
            if kind != 1:
                continue
            if not (0 < memory and size <= memory and base <= pa <= end - memory):
                raise ValueError(f"modem segment {index} falls outside its reserved memory")
            if not flags & (1 << 27):
                raise ValueError(f"modem segment {index} is not relocatable")
            if any(pa < other + length and other < pa + memory for other, length, _ in segments):
                raise ValueError(f"modem segment {index} overlaps another segment")
            data = read(f"{name}.b{index:02d}", size) if size else b""
            segments.append((pa, memory, data))

    if not segments or min(pa for pa, _, _ in segments) != base:
        raise ValueError("modem image does not start in the expected reservation")
    segments.sort(key=lambda segment: segment[0])
    output_offset = 16 + 16 * len(segments)
    with output.open("wb") as dest:
        dest.write(struct.pack("<4sIII", magic, len(segments), output_offset, len(mdt)))
        output_offset += len(mdt)
        for pa, memory, data in segments:
            dest.write(struct.pack("<IIII", pa, memory, output_offset, len(data)))
            output_offset += len(data)
        dest.write(mdt)
        for _, _, data in segments:
            dest.write(data)


def pack_pages(data: bytes) -> bytes:
    """Index identical firmware pages so both remote processors fit below the FDT."""
    page_size = 4096
    pages = {}
    indices = bytearray()
    for offset in range(0, len(data), page_size):
        page = data[offset:offset + page_size].ljust(page_size, b"\0")
        index = pages.setdefault(page, len(pages))
        indices.extend(struct.pack("<H", index))
    return struct.pack("<II", len(data), len(pages)) + indices + bytes(-len(indices) % 8) + b"".join(pages)
