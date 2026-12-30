"""Offline Agent support kits stored beside the OS image.

The signed image pins the manifest. Large bundles live in the normal sealed app
store under immutable versioned package IDs. Kits contain no account material.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import struct

ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / "image/agent-support.json"
ORDER = ("violet-auth", "agent-zoey", "native-tools", "violet-sdk", "os-inputs")
ROLES = set(ORDER)
REQUIRED = set(ORDER[:4])
PREFIX = {"violet-auth": "vau", "agent-zoey": "vvo", "native-tools": "vnt", "violet-sdk": "vsk", "os-inputs": "vos"}
TITLES = {"violet-auth": "Violet Sign In", "agent-zoey": "Violet Voice", "native-tools": "Build Tools",
          "violet-sdk": "Violet SDK", "os-inputs": "OS Build Inputs"}
HEX = re.compile(r"[a-f0-9]{64}\Z")


def package_id(role, sha256):
    if role not in ROLES or not isinstance(sha256, str) or not HEX.fullmatch(sha256):
        raise ValueError("Invalid support role or content digest")
    return PREFIX[role] + sha256[:9]


def object_file(role, sha256):
    package_id(role, sha256)
    return f"objects/{sha256}/{role}.vbdl"


def manifest(path=LOCK):
    return validate(json.loads(Path(path).read_text()))


def validate(value):
    if (not isinstance(value, dict) or type(value.get("schema")) is not int or value["schema"] != 1
            or not isinstance(value.get("packages"), list)):
        raise ValueError("Invalid Agent support manifest")
    names, packages = set(), set()
    allowed = {"name", "package", "title", "bytes", "sha256", "metadata_sha256", "compatible_metadata_sha256", "file"}
    for row in value["packages"]:
        if not isinstance(row, dict) or set(row) - allowed:
            raise ValueError("Unexpected Agent support package fields")
        name = row.get("name")
        if (not isinstance(name, str) or name not in ROLES or name in names
                or not isinstance(row.get("title"), str) or not 1 <= len(row["title"]) <= 512
                or any(ord(c) < 32 or ord(c) == 127 for c in row["title"])
                or type(row.get("bytes")) is not int or not 64 <= row["bytes"] <= 512 << 20
                or not isinstance(row.get("sha256"), str) or not HEX.fullmatch(row["sha256"])
                or not isinstance(row.get("metadata_sha256"), str) or not HEX.fullmatch(row["metadata_sha256"])):
            raise ValueError("Invalid or duplicate Agent support package")
        if (row.get("package") != package_id(name, row["sha256"]) or row["package"] in packages
                or row.get("file") != object_file(name, row["sha256"])):
            raise ValueError("Invalid versioned support package or object path")
        compatible = row.get("compatible_metadata_sha256", [])
        if (not isinstance(compatible, list) or any(not isinstance(v, str) or not HEX.fullmatch(v) for v in compatible)
                or len(set(compatible)) != len(compatible)):
            raise ValueError("Invalid compatible support identity")
        names.add(name)
        packages.add(row["package"])
    if not REQUIRED <= names:
        raise ValueError("Agent support needs sign-in, voice, build tools and the SDK")
    return value


def enabled(arch, board, skip=()):
    return arch == "aarch64" and board in ("play", "pure") and "agent" not in skip


def configure(env, arch, board, skip=(), path=LOCK):
    """Normal handset builds always have both modes. Legacy flags aren't inputs."""
    if not enabled(arch, board, skip):
        return None
    value = manifest(path)
    browser = next(p for p in value["packages"] if p["name"] == "violet-auth")
    env.update(VIOLET_CHATGPT_TRIAL="1", VIOLET_PHONE_VOICE="1", VIOLET_PHONE_LIVE="1",
               VIOLET_OPEN_LDSO="1", VIOLET_AUTH_BROWSER_SHA256=browser["metadata_sha256"])
    return value


def rust_source(value):
    """Generate immutable role/version bindings for the built-in Runtime."""
    value = validate(value)
    lines = ["// Generated from the signed image's offline Agent support manifest.",
             "pub const ROWS: &[(&str, &str, [u8; 32], &[[u8; 32]])] = &["]
    for role in ORDER:
        row = next((p for p in value["packages"] if p["name"] == role), None)
        if row is None:
            continue
        quote = lambda text: json.dumps(text, ensure_ascii=True)
        array = lambda pin: "[" + ", ".join(f"0x{n:02x}" for n in bytes.fromhex(pin)) + "]"
        compatible = ", ".join(map(array, row.get("compatible_metadata_sha256", [])))
        lines.append(f'    ({quote(role)}, {quote(row["package"])}, {array(row["metadata_sha256"])}, &[{compatible}]),')
    lines.append("];")
    return "\n".join(lines) + "\n"


def digest(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def bundle_identity(path):
    """Check each VBDL payload chunk and report its sealed metadata identity."""
    path = Path(path)
    with path.open("rb") as stream:
        header = stream.read(64)
        if len(header) != 64 or header[:8] != b"VBDL1\0\0\0":
            raise ValueError("Expected a VBDL1 support bundle")
        version, flags, count, ix, il, mo, ml, eo, el, total, table, table_len, shift, reserved = struct.unpack_from("<14I", header, 8)
        if (version != 1 or flags != 1 or shift != 16 or not 1 <= count <= 16384
                or total != path.stat().st_size or total > 512 << 20
                or table_len % 32 or not table_len or reserved):
            raise ValueError("Invalid support bundle dimensions")
        hashes = table_len // 32
        end = max(ix + il, mo + ml, eo + el, table + table_len)
        if not 64 <= end <= 4 << 20 or min(ix, mo, eo, table) < 64:
            raise ValueError("Invalid support bundle metadata")
        stream.seek(0)
        metadata = stream.read(end)
        payload = (end + 65535) & ~65535
        if total <= payload or hashes != (total - payload + 65535) // 65536 or len(metadata) != end:
            raise ValueError("Invalid support chunk table")
        stream.seek(payload)
        for i in range(hashes):
            chunk = stream.read(min(65536, total - payload - i * 65536))
            if hashlib.sha256(chunk).digest() != metadata[table + i * 32:table + (i + 1) * 32]:
                raise ValueError("Corrupt support bundle payload")
    return {"bytes": total, "sha256": digest(path), "metadata_sha256": hashlib.sha256(metadata).hexdigest()}


def object_path(kit, row):
    root = Path(kit).resolve()
    path = root / row["file"]
    if not path.resolve().is_relative_to(root):
        raise ValueError("Support object escapes the local kit")
    return path


def stage(inputs, out, expected=None):
    """Build a local content-addressed kit. Never contacts a phone or a server."""
    reviewed = validate(expected) if isinstance(expected, dict) else manifest(expected) if expected else None
    rows, sources = [], {}
    if set(inputs) - ROLES:
        raise ValueError("Unknown support role")
    # Validate every source before creating any output.
    for name in ORDER:
        if name not in inputs:
            continue
        identity = bundle_identity(inputs[name])
        row = dict(name=name, package=package_id(name, identity["sha256"]), title=TITLES[name],
                   **identity, file=object_file(name, identity["sha256"]))
        if reviewed:
            old = next((p for p in reviewed["packages"] if p["name"] == name), {})
            if old.get("sha256") == row["sha256"] and "compatible_metadata_sha256" in old:
                row["compatible_metadata_sha256"] = old["compatible_metadata_sha256"]
        rows.append(row)
        sources[name] = Path(inputs[name])
    value = validate({"schema": 1, "packages": rows})
    if reviewed and reviewed != value:
        raise ValueError("Support kit differs from the reviewed OS manifest")
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    for row in rows:
        target = object_path(out, row)
        target.parent.mkdir(parents=True, exist_ok=True)
        if not target.exists():
            temp = target.with_suffix(".partial")
            shutil.copyfile(sources[row["name"]], temp)
            if bundle_identity(temp) != {k: row[k] for k in ("bytes", "sha256", "metadata_sha256")}:
                temp.unlink(missing_ok=True)
                raise ValueError("Support source changed while staging")
            temp.replace(target)
        if bundle_identity(target) != {k: row[k] for k in ("bytes", "sha256", "metadata_sha256")}:
            raise ValueError("Staged support object changed")
    dest = out / "agent-support.json"
    temp = dest.with_suffix(".partial")
    temp.write_text(json.dumps(value, indent=2) + "\n")
    temp.replace(dest)
    return dest


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="command", required=True)
    command = sub.add_parser("stage")
    for name in ("browser", "voice", "tools", "sdk"):
        command.add_argument("--" + name, type=Path, required=True)
    command.add_argument("--os-inputs", type=Path)
    command.add_argument("--out", type=Path, required=True)
    command.add_argument("--expected", type=Path)
    args = p.parse_args()
    inputs = {"violet-auth": args.browser, "agent-zoey": args.voice, "native-tools": args.tools, "violet-sdk": args.sdk}
    if args.os_inputs:
        inputs["os-inputs"] = args.os_inputs
    print(stage(inputs, args.out, args.expected))


if __name__ == "__main__":
    main()
