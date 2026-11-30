"""Stage modem and WLAN firmware from the XT2413-2 RETUS -21 factory ZIP."""
import argparse
import gzip
import hashlib
import io
from pathlib import Path
import struct
import tarfile
import tempfile
from zipfile import ZipFile


DEST = Path(__file__).resolve().parents[2] / "build/moto-fogona/wlan-firmware.tar"
RADIO_SHA256 = "0030f0def1307c2b9c831f6ad907b2ed79269341aca48dba2d9cd9fb35218e5f"
WLAN_FILES = ("bdwlan_fogona_epa.bin", "regdb.bin", "wlanmdsp.mbn", "modemuw.jsn")
FSG_RECORD = 0x4bf7500
RETAIL_EFS_BYTES = 89000
RETAIL_EFS_SHA256 = "4446010d0523c15434071da3f47c74c816e464e23e910490f506da81fa10de4f"


def expand_modem(radio, out):
    # The release hash pins the Motorola container and its NON-HLOS.bin entry.
    if radio[0x3400:0x340d] != b"NON-HLOS.bin\0":
        raise ValueError("missing NON-HLOS.bin")
    size, = struct.unpack_from("<Q", radio, 0x34f8)
    image = memoryview(radio)[0x3500:0x3500 + size]
    magic, major, _, header, chunk_header, block, blocks, chunks, _ = struct.unpack_from("<I4H4I", image)
    if (magic, major, header, chunk_header, block) != (0xed26ff3a, 1, 28, 12, 4096):
        raise ValueError("unsupported Android sparse modem image")
    at = header
    for _ in range(chunks):
        kind, _, count, length = struct.unpack_from("<HHII", image, at)
        expanded = count * block
        if kind == 0xcac1 and length == chunk_header + expanded:
            out.write(image[at + chunk_header:at + length])
        elif kind == 0xcac3 and length == chunk_header:
            out.seek(expanded, 1)
        else:
            raise ValueError("unexpected sparse chunk in modem image")
        at += length
    if at != size or out.tell() != blocks * block:
        raise ValueError("incomplete sparse modem image")
    out.truncate()
    out.seek(0)


def dsp_inputs(fs, processor, base, limit):
    def read(name):
        return fs.get("/image/" + name).open().read()

    mdt = read(processor + ".mdt")
    if mdt[:7] != b"\x7fELF\x01\x01\x01" or struct.unpack_from("<H", mdt, 18)[0] != 164:
        raise ValueError("expected Qualcomm DSP ELF32 metadata")
    table, = struct.unpack_from("<I", mdt, 28)
    width, count = struct.unpack_from("<HH", mdt, 42)
    if width != 32 or table + count * width > len(mdt):
        raise ValueError("invalid program headers")
    header, authentication = read(processor + ".b00"), read(processor + ".b01")
    if header + authentication != mdt:
        raise ValueError("modem metadata differs from its header and authentication segment")
    yield processor + ".mdt", mdt
    yield processor + ".b00", header
    yield processor + ".b01", authentication
    for index in range(count):
        kind, _, _, address, size, memory, _, _ = struct.unpack_from("<8I", mdt, table + index * width)
        if kind != 1:
            continue
        if not (base <= address < limit and size <= memory <= limit - address):
            raise ValueError(f"segment {index} exceeds the {processor} reservation")
        if size:
            name = f"{processor}.b{index:02d}"
            data = read(name)
            if len(data) != size:
                raise ValueError(f"{name} differs from the segment length in {processor}.mdt")
            yield name, data


def inputs(fs, efs):
    yield from dsp_inputs(fs, "modem", 0x4ab00000, 0x51400000)
    for name in WLAN_FILES:
        yield name, fs.get("/image/" + name).open().read()
    yield "modem_fsg", efs


def retail_efs(radio):
    from dissect.extfs import ExtFS

    if radio[FSG_RECORD:FSG_RECORD + 8] != b"fsg.mbn\0":
        raise ValueError("missing fsg.mbn")
    size, = struct.unpack_from("<Q", radio, FSG_RECORD + 0xf8)
    start = FSG_RECORD + 0x100
    if size == 0 or size > len(radio) - start:
        raise ValueError("invalid fsg.mbn extent")

    fs = ExtFS(io.BytesIO(radio[start:start + size]))
    with gzip.GzipFile(fileobj=fs.get("/fogona_ret.img.gz").open()) as stream:
        image = stream.read(RETAIL_EFS_BYTES + 1)
    if len(image) != RETAIL_EFS_BYTES or hashlib.sha256(image).hexdigest() != RETAIL_EFS_SHA256:
        raise ValueError("unexpected Fogona retail EFS seed")
    return image


def extract(factory, output, *, audio_dsp=False):
    from dissect.extfs import ExtFS

    with ZipFile(factory) as archive:
        entry = archive.getinfo("radio.img")
        if entry.file_size != 98363136:
            raise ValueError("unexpected radio.img size")
        radio = archive.read(entry)
    if hashlib.sha256(radio).hexdigest() != RADIO_SHA256:
        raise ValueError("expected the XT2413-2 RETUS U1TFS34.100-35-14-1-21 radio.img")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryFile() as raw, tempfile.TemporaryDirectory(dir=output.parent) as work:
        expand_modem(radio, raw)
        staged = Path(work) / "firmware.tar"
        with tarfile.open(staged, "w") as tar:
            fs = ExtFS(raw)
            firmware = (dsp_inputs(fs, "adsp", 0x53800000, 0x55600000) if audio_dsp
                        else inputs(fs, retail_efs(radio)))
            for name, data in firmware:
                item = tarfile.TarInfo(name)
                item.size = len(data)
                tar.addfile(item, io.BytesIO(data))
        staged.replace(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("factory_zip", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--audio-dsp", action="store_true", help="extract the signed audio DSP firmware instead")
    args = parser.parse_args()
    output = args.out or (DEST.with_name("audio-dsp.tar") if args.audio_dsp else DEST)
    extract(args.factory_zip, output, audio_dsp=args.audio_dsp)
    print(f"{output} ({output.stat().st_size:,} bytes)")
