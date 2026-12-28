"""The Bluetooth controller's firmware: from the RETUS factory ZIP into the image.

    python3 targets/moto-g-play-2024/bt_firmware.py FACTORY.zip

BTFM.bin in the ZIP is an ext4 image with a patch and an NVM file for every
Qualcomm controller Motorola shipped on this platform. The controller says
which it is when it starts (bt_qca.rs); CHIPS names its two files, as the
stock phone's Bluetooth HAL does (android.hardware.bluetooth@1.0-impl-qti.so,
PatchDLManager::LoadPatchMaptable). Only the two families this board's pins
and supplies fit are kept: WCN3988 ("ap") and WCN3950 ("cm").
"""
import argparse
import hashlib
import io
from pathlib import Path
import struct
import sys
import tarfile
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "tools"))
from fogona_firmware import firmware_cache  # noqa: E402

BTFM_SHA256 = "a9aefd9ac03553440ea9de0e21933566b8a7ebc1b66497700d26e836d67c44f9"
# (SoC ID, product ID) from the controller's version answer: patch, NVM.
CHIPS = {
    (0x40020120, 0x0a): ("apbtfw10.tlv", "apnv10.bin"),
    (0x40020130, 0x0a): ("apbtfw11.tlv", "apnv11.bin"),
    (0x40020140, 0x0a): ("apbtfw11.tlv", "apnv11.bin"),
    (0x40020150, 0x0a): ("apbtfw11.tlv", "apnv11.bin"),
    (0x40070101, 0x0f): ("cmbtfw10.tlv", "cmnv10.bin"),
    (0x40070110, 0x0f): ("cmbtfw11.tlv", "cmnv11.bin"),
    (0x40070120, 0x0f): ("cmbtfw12.tlv", "cmnv12.bin"),
    (0x40070130, 0x0f): ("cmbtfw13.tlv", "cmnv13.bin"),
    (0x40074130, 0x0f): ("cmbtfw13.tlv", "cmnv13t.bin"),
    (0x40075130, 0x0f): ("cmbtfw13.tlv", "cmnv13s.bin"),
}
FILES = {
    "apbtfw10.tlv": "07f0f45cff57347a73ada68bf2bd564e17998383388ef27bd2e9de5269c1986f",
    "apbtfw11.tlv": "c7c3d29da3bb141e81528f8dad9d283c56262c9e7a272249633d59946474876a",
    "apnv10.bin": "4cb35fec741a3294f5c64d41aefba45cf899c42cc4c00800bba7029cca5919d9",
    "apnv11.bin": "ee8ffd472c29f3b1e6878dfef84a372769f05a2ba6e4092723bf19cfda32ce02",
    "cmbtfw10.tlv": "987b1dadda62ca29f4a25ae0b43b9b14bcbda814fce52621e4a66ec3ccedc8b4",
    "cmbtfw11.tlv": "825e0d96c6511bc5935944ada14334090eab5d82da7e2fa872b30b9667cfd48b",
    "cmbtfw12.tlv": "8153326b7750eb119e1d386cbe782f0fa044821f692b13a56362080ea21194a2",
    "cmbtfw13.tlv": "10557dd971c9b822265a81531e1396329ea365cdd85eff9b02b47005481265b9",
    "cmnv10.bin": "cc9e0d06a659fcb61dd9d88eca651687208dd3b6e34c467867b0928693daf391",
    "cmnv11.bin": "cf6ce8a3c81bab76ed8608a2fb1fa0b3bcf36b7c3e88636e91a27a74f392fe74",
    "cmnv12.bin": "71138720716049971aefb5acdfde7e1fa4195353c6c443eab618e237c24fb0ae",
    "cmnv13.bin": "9d8ee65d5d92e4460ea1b6b2b4a1fcefa24ac134a930391f18106f9545ecb737",
    "cmnv13s.bin": "3e3abba09e558d80018216bba4069cf3d50170082c40defa8b62c6ea7de01bd5",
    "cmnv13t.bin": "9d8ee65d5d92e4460ea1b6b2b4a1fcefa24ac134a930391f18106f9545ecb737",
}
PACK_LIMIT = 0x80000 - 16  # wlan/memory.h FG_BT_PACK_BYTES, less FG_BT_ADDRESS


def cached():
    return firmware_cache() / "bt-firmware.tar"


def expand_sparse(image):
    magic, major, _, header, chunk_header, block, blocks, chunks, _ = struct.unpack_from("<I4H4I", image)
    if (magic, major, header, chunk_header) != (0xED26FF3A, 1, 28, 12):
        raise ValueError("BTFM.bin is not the expected Android sparse image")
    out, at = bytearray(), header
    for _ in range(chunks):
        kind, _, count, length = struct.unpack_from("<HHII", image, at)
        body = image[at + chunk_header:at + length]
        if kind == 0xCAC1 and len(body) == count * block:
            out += body
        elif kind == 0xCAC2 and len(body) == 4:
            out += body * (count * block // 4)
        elif kind == 0xCAC3:
            out += bytes(count * block)
        else:
            raise ValueError("unexpected sparse chunk in BTFM.bin")
        at += length
    if len(out) != blocks * block:
        raise ValueError("incomplete BTFM.bin")
    return bytes(out)


def extract(factory, output):
    from dissect.extfs import ExtFS

    with ZipFile(factory) as archive:
        image = archive.read("BTFM.bin")
    if hashlib.sha256(image).hexdigest() != BTFM_SHA256:
        raise ValueError("expected the XT2413-2 RETUS U1TFS34.100-35-14-1-21 BTFM.bin")
    fs = ExtFS(io.BytesIO(expand_sparse(image)))
    output.parent.mkdir(parents=True, exist_ok=True)
    staged = output.with_suffix(".part")
    with tarfile.open(staged, "w") as tar:
        for name in sorted(FILES):
            data = fs.get("/image/" + name).open().read()
            item = tarfile.TarInfo(name)
            item.size = len(data)
            tar.addfile(item, io.BytesIO(data))
    read(staged)
    staged.replace(output)


def read(path):
    """The files of the tar by name, each checked against its digest."""
    files = {}
    with tarfile.open(path) as tar:
        for name, digest in FILES.items():
            data = tar.extractfile(tar.getmember(name)).read()
            if hashlib.sha256(data).hexdigest() != digest:
                raise ValueError(f"unexpected Bluetooth firmware digest for {name}")
            files[name] = data
    return files


def pack(files, chips=CHIPS):
    """bt_qca.rs Pack: "BTP1", a count, six words a chip, then the files, each once."""
    base, data, where = 8 + 24 * len(chips), bytearray(), {}
    for pair in chips.values():
        for name in pair:
            if name not in where:
                where[name] = (base + len(data), len(files[name]))
                data += files[name] + bytes(-len(files[name]) % 4)
    head = struct.pack("<4sI", b"BTP1", len(chips))
    for (soc, product), (patch, nvm) in chips.items():
        head += struct.pack("<6I", soc, product, *where[patch], *where[nvm])
    out = head + bytes(data)
    if len(out) > PACK_LIMIT:
        raise ValueError(f"the Bluetooth firmware pack is {len(out)} bytes, over {PACK_LIMIT}")
    return out


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("factory_zip", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    target = args.out or cached()
    extract(args.factory_zip, target)
    print(f"{target} ({target.stat().st_size:,} bytes)")
