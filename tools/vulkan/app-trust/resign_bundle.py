#!/usr/bin/env python3
"""Give packaged mesh games a release's signature: sign the GPU program inside each app bundle again.

    VIOLET_RELEASE=1 VIOLET_GAMES_SIGNING_KEY=KEY.pem (or VIOLET_GAMES_SIGN_COMMAND='...') \\
      python3 tools/vulkan/app-trust/resign_bundle.py --from OLD.pub.pem --out NEW_DIR GAME.vbdl...

The game itself is not rebuilt. Of each bundle only two things change: the program's 64-byte signature, and
the SHA-256 of the chunks that hold it (tools/vbundle.py). A rebuild with another key changes the same bytes
and the linker's build ID, which nothing on the phone reads. The program must carry a valid signature by
OLD.pub.pem, and the new one is checked against the key a release image pins (sign.py). Existing files are
never replaced.
"""
import argparse
import hashlib
from pathlib import Path
import struct
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path[:0] = [str(ROOT / "tools"), str(ROOT / "image/packages")]
import importlib.util  # noqa: E402
import sign as package_sign  # noqa: E402
import vbundle  # noqa: E402

_spec = importlib.util.spec_from_file_location("violet_shader_trust", HERE / "sign.py")
trust = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(trust)


def chunks(blob):
    """(table offset, [(chunk start, its hash's offset)]) of a bundle whose every chunk matches its hash."""
    if len(blob) < vbundle.HEADER_SIZE or blob[:8] != vbundle.MAGIC:
        raise ValueError("not a VBDL1 bundle")
    version, flags = struct.unpack_from("<2I", blob, 8)
    total = struct.unpack_from("<I", blob, 44)[0]
    table, length, shift, _ = struct.unpack_from("<4I", blob, 48)
    start = vbundle.align(table + length, vbundle.CHUNK)
    if (version != vbundle.VERSION or flags != vbundle.HDR_CHUNKED or shift != vbundle.CHUNK_SHIFT
            or total != len(blob) or length != 32 * ((total - start) // vbundle.CHUNK) or (total - start) % vbundle.CHUNK):
        raise ValueError("not a complete bundle with a hash for every chunk")
    rows = [(start + k * vbundle.CHUNK, table + 32 * k) for k in range(length // 32)]
    for at, row in rows:
        if hashlib.sha256(blob[at:at + vbundle.CHUNK]).digest() != blob[row:row + 32]:
            raise ValueError("the bundle is damaged: a chunk does not match its hash")
    return rows


def programs(blob):
    """(offset, program with its signature) of each recorded mesh program, found by its own payload digest."""
    at, found = 0, []
    while (at := blob.find(b"A610", at + 1)) >= 0:
        head = at - 4
        if head < 0 or blob[head:head + 3] != b"VKM" or blob[head + 3:head + 4] not in (b"2", b"3", b"4", b"5", b"6"):
            continue
        commands, uploads = struct.unpack_from("<2I", blob, head + 24)
        if not (0 < commands <= 8 and 0 < uploads <= 16):
            continue
        end, last, digest = head + 64 + 8 * (commands + uploads), 0, hashlib.sha256()
        digest.update(blob[head + 64:end])
        while end + 72 <= len(blob) and (address := struct.unpack_from("<I", blob, end)[0]) > last:
            last = address
            digest.update(blob[end:end + 8])
            end += 8
            if digest.digest() == blob[head + 32:head + 64]:
                found.append((head, blob[head:end + 64]))
                break
    return found


def resigned(blob, accepted, signature):
    """The bundle with its one program signed by `signature` (bytes to r|s). `accepted`: the old key's point."""
    rows = chunks(blob)
    found = programs(blob)
    if len(found) != 1:
        raise ValueError(f"expected one signed mesh program in the bundle, found {len(found)}")
    at, program = found[0]
    message = trust.mesh_message(program)
    if not package_sign.openssl_verify(accepted, message, program[-64:]):
        raise ValueError("the program inside was not signed by the --from key")
    where = at + len(message)
    out = bytearray(blob)
    out[where:where + 64] = signature(message)
    for start, row in rows:
        if start < where + 64 and where < start + vbundle.CHUNK:
            out[row:row + 32] = hashlib.sha256(out[start:start + vbundle.CHUNK]).digest()
    chunks(out)
    return bytes(out)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--from", dest="accepted", type=Path, required=True, help="public key that signed the games until now")
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("bundles", type=Path, nargs="+")
    a = p.parse_args()
    if trust.os.environ.get("VIOLET_RELEASE") != "1":
        raise SystemExit("resign_bundle.py is for a release (VIOLET_RELEASE=1)")
    signature, accepted = trust.program_signer(), package_sign.public_point(a.accepted)
    made = []
    for path in a.bundles:  # all of them, or none
        try:
            made.append((a.out / path.name, resigned(path.read_bytes(), accepted, signature)))
        except ValueError as e:
            raise SystemExit(f"{path}: {e}")
    if len({path for path, _ in made}) != len(made) or any(path.exists() for path, _ in made):
        raise SystemExit("an output exists already, or two inputs have one name")
    a.out.mkdir(parents=True, exist_ok=True)
    for path, blob in made:
        with path.open("xb") as f:
            f.write(blob)
        print(f"{hashlib.sha256(blob).hexdigest()}  {path.name}")


if __name__ == "__main__":
    main()
