"""The standard handset Agent and its separately stored, image-pinned assets.

The signed image contains only the manifest. Large support bundles stay in the
normal sealed app store, so the same manifest covers new phones and OS updates.
No account or pairing data belongs in a support kit.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import struct
import tempfile
from urllib.parse import urlparse

ROOT = Path(__file__).resolve().parents[1]
LOCK = ROOT / "image/agent-support.json"
ROLES = {"violet-auth", "agent-zoey", "native-tools", "violet-sdk", "os-inputs"}
REQUIRED = {"violet-auth", "agent-zoey", "native-tools", "violet-sdk"}
HEX = re.compile(r"[a-f0-9]{64}\Z")


def manifest(path=LOCK):
    return validate(json.loads(Path(path).read_text()))


def validate(value):
    if value.get("schema") != 1 or not isinstance(value.get("packages"), list):
        raise ValueError("Invalid Agent support manifest")
    names = set()
    for row in value["packages"]:
        name = row.get("name")
        url = urlparse(row.get("url", ""))
        if (name not in ROLES or name in names or not isinstance(row.get("title"), str)
                or not 1 <= len(row["title"]) <= 512 or any(ord(c) < 32 for c in row["title"])
                or type(row.get("bytes")) is not int or not 64 <= row["bytes"] <= 512 << 20
                or not HEX.fullmatch(row.get("sha256", ""))
                or not HEX.fullmatch(row.get("metadata_sha256", ""))
                or url.scheme != "https" or not url.hostname or url.username or url.password
                or url.fragment or row["sha256"] not in url.path):
            raise ValueError("Invalid or duplicate Agent support package")
        compatible = row.get("compatible_metadata_sha256", [])
        if (not isinstance(compatible, list) or len(compatible) > 8
                or any(not isinstance(v, str) or not HEX.fullmatch(v) for v in compatible)
                or len(set(compatible)) != len(compatible)):
            raise ValueError("Invalid compatible support identity")
        names.add(name)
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
    # These names are retained for the existing runtime gates and Cargo cache.
    env.update(VIOLET_CHATGPT_TRIAL="1", VIOLET_PHONE_VOICE="1", VIOLET_PHONE_LIVE="1",
               VIOLET_OPEN_LDSO="1", VIOLET_AUTH_BROWSER_SHA256=browser["metadata_sha256"])
    return value


def digest(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def bundle_identity(path):
    """Check every VBDL payload chunk and report its sealed metadata identity."""
    with Path(path).open("rb") as stream:
        header = stream.read(64)
        if len(header) != 64 or header[:8] != b"VBDL1\0\0\0":
            raise ValueError("Expected a VBDL1 support bundle")
        version, flags, count, ix, il, mo, ml, eo, el, total, table, table_len, shift, reserved = struct.unpack_from("<14I", header, 8)
        if (version != 1 or flags != 1 or shift != 16 or not 1 <= count <= 16384
                or total != Path(path).stat().st_size or total > 512 << 20
                or table_len % 32 or not table_len or reserved):
            raise ValueError("Invalid support bundle dimensions")
        hashes = table_len // 32
        end = max(ix + il, mo + ml, eo + el, table + table_len)
        if not 64 <= end <= 4 << 20:
            raise ValueError("Invalid support bundle metadata")
        stream.seek(0)
        metadata = stream.read(end)
        payload = (end + 65535) & ~65535
        if hashes != (total - payload + 65535) // 65536 or len(metadata) != end:
            raise ValueError("Invalid support chunk table")
        stream.seek(payload)
        for i in range(hashes):
            chunk = stream.read(min(65536, total - payload - i * 65536))
            if hashlib.sha256(chunk).digest() != metadata[table + i * 32:table + (i + 1) * 32]:
                raise ValueError("Corrupt support bundle payload")
    return {"bytes": total, "sha256": digest(path), "metadata_sha256": hashlib.sha256(metadata).hexdigest()}


def stage(inputs, out, base_url, expected=None):
    """Prepare immutable release objects. Publication is a separate release step."""
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    rows = []
    reviewed = manifest(expected) if expected else None
    titles = {"violet-auth": "Violet Sign In", "agent-zoey": "Violet Voice", "native-tools": "Build Tools",
              "violet-sdk": "Violet SDK", "os-inputs": "OS Build Inputs"}
    for name, path in inputs.items():
        if name not in ROLES:
            raise ValueError("Unknown support role")
        identity = bundle_identity(path)
        target = out / identity["sha256"] / (name + ".vbdl")
        target.parent.mkdir(exist_ok=True)
        if not target.exists():
            shutil.copyfile(path, target)
        if bundle_identity(target) != identity:
            raise ValueError("Staged support object changed")
        rows.append(dict(name=name, title=titles[name], **identity,
                         url=base_url.rstrip("/") + "/" + identity["sha256"] + "/" + name + ".vbdl"))
    if reviewed:
        for row in rows:
            previous = next((p for p in reviewed["packages"] if p["name"] == row["name"]), {})
            if previous.get("sha256") == row["sha256"] and "compatible_metadata_sha256" in previous:
                row["compatible_metadata_sha256"] = previous["compatible_metadata_sha256"]
    value = {"schema": 1, "packages": rows}
    dest = out / "agent-support.json"
    validate(value)
    if reviewed and reviewed != value:
        raise ValueError("Support kit differs from the reviewed OS manifest")
    dest.write_text(json.dumps(value, indent=2) + "\n")
    return dest


def verify_remote(path=LOCK):
    """Release gate. Every immutable object must be downloadable before the feed."""
    from urllib.request import urlopen
    for row in (validate(path) if isinstance(path, dict) else manifest(path))["packages"]:
        with tempfile.TemporaryDirectory() as temp:
            dest = Path(temp) / (row["name"] + ".vbdl")
            with urlopen(row["url"], timeout=60) as source, dest.open("wb") as target:
                left = row["bytes"]
                while left:
                    data = source.read(min(1 << 20, left))
                    if not data:
                        raise ValueError("Support object is truncated")
                    target.write(data)
                    left -= len(data)
                if source.read(1):
                    raise ValueError("Support object exceeds pinned size")
            if any(bundle_identity(dest)[k] != row[k] for k in ("bytes", "sha256", "metadata_sha256")):
                raise ValueError("Published support object differs from the signed OS")


def publish_objects(client, bucket, folder, value):
    """Upload the exact reviewed objects before their OS can reference them."""
    import r2_guard
    value = validate(value)
    folder = Path(folder)
    for row in value["packages"]:
        path = folder / row["sha256"] / (row["name"] + ".vbdl")
        if any(bundle_identity(path)[k] != row[k] for k in ("bytes", "sha256", "metadata_sha256")):
            raise ValueError("Support kit differs from the signed OS")
    for row in value["packages"]:
        path = folder / row["sha256"] / (row["name"] + ".vbdl")
        data = path.read_bytes()
        if len(data) != row["bytes"] or hashlib.sha256(data).hexdigest() != row["sha256"]:
            raise ValueError("Support object changed before upload")
        r2_guard.put_immutable_bytes(client, bucket, urlparse(row["url"]).path.lstrip("/"),
            data, content_type="application/octet-stream", expected_sha256=row["sha256"])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="command", required=True)
    s = sub.add_parser("stage")
    for name in ("browser", "voice", "tools"):
        s.add_argument("--" + name, type=Path, required=True)
    s.add_argument("--sdk", type=Path, required=True)
    s.add_argument("--out", type=Path, required=True)
    s.add_argument("--base-url", default="https://downloads.tellviolet.com/os/support")
    s.add_argument("--expected", type=Path)
    sub.add_parser("verify-remote")
    a = p.parse_args()
    if a.command == "verify-remote":
        verify_remote()
    else:
        inputs = {"violet-auth": a.browser, "agent-zoey": a.voice, "native-tools": a.tools}
        if a.sdk: inputs["violet-sdk"] = a.sdk
        print(stage(inputs, a.out, a.base_url, a.expected))


if __name__ == "__main__":
    main()
