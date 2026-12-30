#!/usr/bin/env python3
"""Local kits containing a signed OS and offline Agent support bundles.

The inner OS signature is authoritative. ZIP_STORED packages carry the same
manifest as their verified image and keep large assets outside the boot image.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import tempfile
import zipfile
import zlib
import agent_support as support
import pure_initfs

MAX_OS = (96 << 20) + 512
MAX_MANIFEST = 128 << 10
MAX_INITFS = 96 << 20
MAX_ARCHIVE = 3 << 30
MEMBER = b"etc/agent-support.json\0"


def _cpio_manifests(raw):
    found = []
    at = raw.find(MEMBER)
    while at >= 0:
        head = at - 110
        if head >= 0 and raw[head:head + 6] in (b"070701", b"070702"):
            try:
                fields = [int(raw[head + 6 + i * 8:head + 14 + i * 8], 16) for i in range(13)]
            except ValueError:
                fields = []
            if fields and fields[11] == len(MEMBER):
                size, mode = fields[6], fields[1]
                if not 0 < size <= MAX_MANIFEST or stat.S_IFMT(mode) != stat.S_IFREG:
                    raise ValueError("Invalid embedded Agent support manifest")
                start = at + len(MEMBER)
                start += -(start - head) % 4
                if start + size > len(raw):
                    raise ValueError("Truncated embedded Agent support manifest")
                found.append(raw[start:start + size])
        at = raw.find(MEMBER, at + 1)
    return found


def image_manifest(image):
    """Read the raw, VGZ1 or VLZ1 initfs in an already verified image."""
    archive = pure_initfs.archive_from_image(image)
    found = _cpio_manifests(archive if archive is not None else image)
    # A decoded Pure archive can itself contain packed files. As on the
    # VGZ1 path, read only the manifest in the outer ramdisk.
    at = -1 if archive is not None else image.find(b"VGZ1")
    while at >= 0:
        if image[at + 8:at + 10] == b"\x1f\x8b" and at + 8 <= len(image):
            length = int.from_bytes(image[at + 4:at + 8], "little")
            if 0 < length <= MAX_OS and at + 8 + length <= len(image):
                decoder = zlib.decompressobj(31)
                try:
                    raw = decoder.decompress(image[at + 8:at + 8 + length], MAX_INITFS + 1)
                except zlib.error as error:
                    raise ValueError("Invalid compressed initfs in signed OS") from error
                if len(raw) > MAX_INITFS or decoder.unconsumed_tail or not decoder.eof or decoder.unused_data:
                    raise ValueError("Compressed initfs exceeds its bounds or is incomplete")
                found.extend(_cpio_manifests(raw))
        at = image.find(b"VGZ1", at + 1)
    if not found:
        return None
    if len(found) != 1:
        raise ValueError("Signed OS has multiple Agent support manifests")
    try:
        return support.validate(json.loads(found[0]))
    except (ValueError, UnicodeError) as error:
        raise ValueError("Signed OS has an invalid Agent support manifest") from error


def is_kit(path):
    path = Path(path)
    with path.open("rb") as source:
        magic = source.read(4)
    return path.suffix.lower() == ".vkit" or magic == b"PK\x03\x04"


def _directory_bound(path):
    """Bound the central directory before zipfile allocates it, including ZIP64."""
    with Path(path).open("rb") as source:
        source.seek(0, 2)
        size = source.tell()
        if not 22 <= size <= MAX_ARCHIVE:
            raise ValueError("Offline release kit has an unsupported size")
        source.seek(max(0, size - 65557))
        tail = source.read(65557)
        relative = tail.rfind(b"PK\x05\x06")
        if relative < 0 or len(tail) - relative < 22:
            raise ValueError("Offline release kit has no complete ZIP directory")
        end = size - len(tail) + relative
        _, disk, start_disk, on_disk, count, length, offset, comment = struct.unpack_from("<4s4H2IH", tail, relative)
        if end + 22 + comment != size or disk or start_disk:
            raise ValueError("Unsupported split or incomplete offline kit")
        bound = end
        source.seek(max(0, end - 20))
        locator = source.read(20)
        if count == 0xffff or length == 0xffffffff or offset == 0xffffffff or locator[:4] == b"PK\x06\x07":
            if end < 20 or len(locator) != 20:
                raise ValueError("Missing ZIP64 kit directory")
            magic, disk, where, disks = struct.unpack("<4sIQI", locator)
            if magic != b"PK\x06\x07" or disk or disks != 1 or where > end - 76:
                raise ValueError("Invalid ZIP64 kit directory")
            source.seek(where)
            magic, record, _, _, disk, start_disk, on_disk, count, length, offset = struct.unpack("<4sQ2H2I4Q", source.read(56))
            if magic != b"PK\x06\x06" or not 44 <= record <= 1024 or where + 12 + record != end - 20 or disk or start_disk:
                raise ValueError("Invalid ZIP64 kit directory")
            bound = where
        if on_disk != count or not 2 <= count <= len(support.ROLES) + 2 or length > 16 << 10 or offset + length > bound:
            raise ValueError("Offline release kit directory exceeds its bounds")


def _archive(path):
    try:
        _directory_bound(path)
        archive = zipfile.ZipFile(path, "r")
    except (struct.error, zipfile.BadZipFile) as error:
        raise ValueError("Invalid offline release kit directory") from error
    try:
        infos = archive.infolist()
        if len({info.filename for info in infos}) != len(infos):
            raise ValueError("Duplicate offline release kit member")
        for info in infos:
            kind = stat.S_IFMT(info.external_attr >> 16)
            if (info.compress_type != zipfile.ZIP_STORED or info.compress_size != info.file_size or info.flag_bits & 1
                    or info.is_dir() or kind not in (0, stat.S_IFREG) or info.file_size > 512 << 20):
                raise ValueError("Offline release kits require bounded stored regular files")
        os_member = archive.getinfo("os.vota")
        manifest_member = archive.getinfo("agent-support.json")
        if not 512 < os_member.file_size <= MAX_OS or not 0 < manifest_member.file_size <= MAX_MANIFEST:
            raise ValueError("Offline release kit OS or manifest is outside its bounds")
        value = support.validate(json.loads(archive.read(manifest_member)))
        allowed = {"os.vota": os_member.file_size, "agent-support.json": manifest_member.file_size}
        allowed.update({row["file"]: row["bytes"] for row in value["packages"]})
        for info in infos:
            if info.filename not in allowed or info.file_size != allowed[info.filename]:
                raise ValueError("Unexpected path or length in offline release kit")
        return archive, value
    except (KeyError, zipfile.BadZipFile) as error:
        archive.close()
        raise ValueError("Invalid offline release kit members") from error
    except BaseException:
        archive.close()
        raise


def read_release(path, verifier=None):
    """Return verified image, normal OS receipt and embedded support manifest."""
    if verifier is None:
        from fogona_factory import _release_vota
        verifier = _release_vota
    path = Path(path)
    if not is_kit(path):
        image, receipt = verifier(path)
        return image, receipt, image_manifest(image)
    archive, value = _archive(path)
    try:
        with archive, tempfile.TemporaryDirectory(prefix="violet-kit-os-") as temp:
            target = Path(temp) / "os.vota"
            with archive.open("os.vota") as source, target.open("wb") as out:
                shutil.copyfileobj(source, out, 1 << 20)
            image, receipt = verifier(target)
    except zipfile.BadZipFile as error:
        raise ValueError("Corrupt OS member in offline release kit") from error
    embedded = image_manifest(image)
    if embedded is None or embedded != value:
        raise ValueError("Kit manifest differs from the signed OS support manifest")
    return image, receipt, embedded


def _copy_member(archive, name, path, expected_size, expected_sha):
    member = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
    member.compress_type = zipfile.ZIP_STORED
    member.external_attr = 0o100444 << 16
    member.file_size = expected_size
    h, size = hashlib.sha256(), 0
    with Path(path).open("rb") as source, archive.open(member, "w") as target:
        for chunk in iter(lambda: source.read(1 << 20), b""):
            size += len(chunk)
            if size > expected_size:
                raise ValueError("Local release object changed while packaging")
            h.update(chunk)
            target.write(chunk)
    if size != expected_size or h.hexdigest() != expected_sha:
        raise ValueError("Local release object changed while packaging")


def create(os_bundle, kit, out, include=None, verifier=None):
    """Package all roles, an explicit changed-role subset, or an empty OS-only kit."""
    if is_kit(os_bundle):
        raise ValueError("Use the signed .vota as packaging input")
    _, receipt, embedded = read_release(os_bundle, verifier)
    if embedded is None:
        raise ValueError("Legacy OS has no Agent manifest; distribute its .vota directly")
    value = support.manifest(Path(kit) / "agent-support.json")
    if value != embedded:
        raise ValueError("Local support kit differs from the signed OS manifest")
    names = {row["name"] for row in value["packages"]}
    wanted = names if include is None else set(include)
    if not wanted <= names:
        raise ValueError("Requested support role is absent from this signed OS")
    rows = [row for row in value["packages"] if row["name"] in wanted]
    paths = {}
    for row in rows:
        path = support.object_path(kit, row)
        if support.bundle_identity(path) != {key: row[key] for key in ("bytes", "sha256", "metadata_sha256")}:
            raise ValueError("Local support object differs from the signed OS manifest")
        paths[row["name"]] = path
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    if out.exists():
        raise ValueError("Use a new offline release kit output path")
    with tempfile.NamedTemporaryFile(prefix=".vkit-", dir=out.parent, delete=False) as temporary:
        temp = Path(temporary.name)
    try:
        with zipfile.ZipFile(temp, "w", compression=zipfile.ZIP_STORED, allowZip64=True) as archive:
            _copy_member(archive, "os.vota", os_bundle, Path(os_bundle).stat().st_size, receipt["bundle_sha256"])
            text = json.dumps(value, indent=2).encode() + b"\n"
            info = zipfile.ZipInfo("agent-support.json", date_time=(1980, 1, 1, 0, 0, 0))
            info.external_attr = 0o100444 << 16
            archive.writestr(info, text)
            for row in rows:
                _copy_member(archive, row["file"], paths[row["name"]], row["bytes"], row["sha256"])
        os.link(temp, out)
    finally:
        temp.unlink(missing_ok=True)
    return out


def provision(release, backend, *, expected=None, support_kit=None, report=None, verifier=None):
    """Plan before extracting and install only missing immutable package versions.

    `expected` comes from read_release's verified OS. Callers without a verified
    image omit it, so this function verifies the release first.
    """
    import agent_provision
    if expected is None:
        _, _, expected = read_release(release, verifier)
    if expected is None:
        return {"schema": 1, "complete": True, "installed": 0, "packages": [], "legacy": True}
    expected = support.validate(expected)
    archive = None
    if is_kit(release):
        archive, value = _archive(release)
        if value != expected:
            archive.close()
            raise ValueError("Kit manifest differs from the signed OS support manifest")
    if support_kit is not None and support.manifest(Path(support_kit) / "agent-support.json") != expected:
        if archive:
            archive.close()
        raise ValueError("Local sidecar differs from the signed OS support manifest")
    try:
        with tempfile.TemporaryDirectory(prefix="violet-kit-support-") as temp:
            root = Path(temp)
            (root / "agent-support.json").write_text(json.dumps(expected))
            plan = agent_provision.plan(root, backend, expected)
            pending = [row for row in plan["packages"] if row["action"] == "install"]
            members = set(archive.namelist()) if archive else set()
            sources = {}
            for row in pending:
                if row["file"] in members:
                    sources[row["name"]] = None
                elif support_kit is not None:
                    path = support.object_path(support_kit, row)
                    if path.is_file():
                        sources[row["name"]] = path
                        continue
                    raise ValueError("Missing offline support object. Supply the full .vkit or --support-kit directory.")
                else:
                    raise ValueError("Missing offline support object for " + row["name"] + ". Supply the full .vkit or --support-kit directory.")
            for row in pending:
                dest = support.object_path(root, row)
                dest.parent.mkdir(parents=True, exist_ok=True)
                path = sources[row["name"]]
                if path is not None:
                    shutil.copyfile(path, dest)
                else:
                    with archive.open(row["file"]) as source, dest.open("wb") as target:
                        shutil.copyfileobj(source, target, 1 << 20)
            return agent_provision.install(root, backend, expected=expected, report=report)
    except zipfile.BadZipFile as error:
        raise ValueError("Corrupt support object in offline release kit") from error
    finally:
        if archive:
            archive.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--os", required=True, type=Path, help="official signed .vota")
    parser.add_argument("--kit", required=True, type=Path, help="local support kit directory")
    parser.add_argument("--out", required=True, type=Path, help="new .vkit output")
    parser.add_argument("--include", nargs="*", choices=sorted(support.ROLES),
                        help="only these roles; use --include without values for OS-only")
    args = parser.parse_args()
    print(create(args.os, args.kit, args.out, args.include))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError, zipfile.BadZipFile) as error:
        raise SystemExit("Offline release kit failed: " + str(error)) from None
