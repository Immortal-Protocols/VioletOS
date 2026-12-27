"""Publisher signatures for VPK2 packages (ECDSA P-256 over SHA-256).

A VPK2 record is  header[24] | image[size] | trailer[80]:

    trailer = "VSG1" | key_id u32 | version u32 | target u32 | r[32] | s[32]

The signature covers every byte before it: the header (ABI, component ID,
code and image lengths, CRC), the image, and the trailer's key ID, security
version and target tag. The supervisor (system/package-manager/verify.rs)
checks the same bytes with BearSSL against the keys pinned in the boot image.

Keys
- Developer builds (the default) sign with a key generated once per build
  directory, build/sel4/<target>/developer-signing.pem (key ID 2). It never
  leaves the machine and is not a production key.
- VIOLET_RELEASE must be unset, 0 or 1. Any other value stops the build, and so
  does a signing key or command given without VIOLET_RELEASE=1: neither may
  quietly produce a developer-keyed image.
- Release builds (VIOLET_RELEASE=1) pin only the release root public key
  (key ID 1, image/keys/release-root.pub.pem or VIOLET_RELEASE_PUBLIC_KEY) and
  sign with VIOLET_SIGNING_KEY (a PEM private key) or VIOLET_SIGN_COMMAND (a
  command that reads the bytes to sign on stdin and writes a DER ECDSA-SHA256
  signature to stdout, for a key held in an HSM). The build stops if the
  signatures it gets do not verify under the pinned release key.

Vulkan games
- One more key, never one of the above, signs the GPU programs of Vulkan games
  (tools/vulkan/app-trust/sign.py), and the GPU service pins it. `games_public`
  names a release's, `games_config` signs with it, and `games_record` is what
  package-keys.json says about the key an image pins.
"""

from functools import lru_cache
import hashlib
import hmac
import json
import os
from pathlib import Path
import shlex
import struct
import subprocess
import sys
import tempfile

HEADER = 24
SIGNED_TRAILER = 16
TRAILER = SIGNED_TRAILER + 64
GAMES_KEY = "image/keys/vulkan-games.pub.pem"
# SHA-256 of the points of games keys that are some Mac's development key. An RC may
# pin one; tools/publish_ota.py never sends such an image to every phone.
DEVELOPMENT_GAMES_KEYS = frozenset({
    "a1015bb97905f7d04ee718fc635053b9ecd02c03e3f84fbf7b4373bc318b76c8",
})
RELEASE_KEY_ID = 1
DEVELOPER_KEY_ID = 2
TARGETS = {"qemu": b"QEMU", "moto": b"MOTO", "fogona": b"FOGO"}
SPKI = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")
ORDER = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
_P256_P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
_P256_GX = 0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296
_P256_GY = 0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5
_REPO = Path(__file__).resolve().parents[2]


def _p256_double(pt):
    X1, Y1, Z1 = pt
    if Z1 == 0 or Y1 == 0:
        return (0, 1, 0)
    P = _P256_P
    Y2 = (Y1 * Y1) % P
    S = (4 * X1 * Y2) % P
    Z2 = (Z1 * Z1) % P
    M = (3 * (X1 - Z2) * (X1 + Z2)) % P
    X3 = (M * M - 2 * S) % P
    Y4 = (Y2 * Y2) % P
    Y3 = (M * (S - X3) - 8 * Y4) % P
    Z3 = (2 * Y1 * Z1) % P
    return (X3, Y3, Z3)


def _p256_add(p1, p2):
    X1, Y1, Z1 = p1
    X2, Y2, Z2 = p2
    if Z1 == 0:
        return p2
    if Z2 == 0:
        return p1
    P = _P256_P
    Z1Z1 = (Z1 * Z1) % P
    Z2Z2 = (Z2 * Z2) % P
    U1 = (X1 * Z2Z2) % P
    U2 = (X2 * Z1Z1) % P
    S1 = (Y1 * Z2 * Z2Z2) % P
    S2 = (Y2 * Z1 * Z1Z1) % P
    if U1 == U2:
        if S1 != S2:
            return (0, 1, 0)
        return _p256_double(p1)
    H = (U2 - U1) % P
    I = (4 * H * H) % P
    J = (H * I) % P
    r = (2 * (S2 - S1)) % P
    V = (U1 * I) % P
    X3 = (r * r - J - 2 * V) % P
    Y3 = (r * (V - X3) - 2 * S1 * J) % P
    Z3 = (2 * Z1 * Z2 * H) % P
    return (X3, Y3, Z3)


def _p256_mul(k, point=(_P256_GX, _P256_GY)):
    acc = (0, 1, 0)
    cur = (point[0] % _P256_P, point[1] % _P256_P, 1)
    while k:
        if k & 1:
            acc = _p256_add(acc, cur)
        cur = _p256_double(cur)
        k >>= 1
    X, Y, Z = acc
    if Z == 0:
        return (0, 0)
    zi = pow(Z, _P256_P - 2, _P256_P)
    zi2 = (zi * zi) % _P256_P
    zi3 = (zi2 * zi) % _P256_P
    return ((X * zi2) % _P256_P, (Y * zi3) % _P256_P)


def _rfc6979_p256_sign_digest(priv_scalar, h1_bytes):
    """RFC 6979 Section 3.2 deterministic ECDSA P-256 over a 32-byte SHA-256 digest."""
    if not 0 < priv_scalar < ORDER or len(h1_bytes) != 32:
        raise ValueError("invalid P-256 scalar or digest")
    z1 = int.from_bytes(h1_bytes, "big")
    if z1 >= ORDER:
        z1 -= ORDER
    bx = priv_scalar.to_bytes(32, "big") + z1.to_bytes(32, "big")
    v = b"\x01" * 32
    k_mac = b"\x00" * 32
    k_mac = hmac.new(k_mac, v + b"\x00" + bx, hashlib.sha256).digest()
    v = hmac.new(k_mac, v, hashlib.sha256).digest()
    k_mac = hmac.new(k_mac, v + b"\x01" + bx, hashlib.sha256).digest()
    v = hmac.new(k_mac, v, hashlib.sha256).digest()
    h_int = int.from_bytes(h1_bytes, "big")
    while True:
        v = hmac.new(k_mac, v, hashlib.sha256).digest()
        k = int.from_bytes(v, "big")
        if 1 <= k < ORDER:
            rx, _ = _p256_mul(k)
            r = rx % ORDER
            if r != 0:
                s = (pow(k, -1, ORDER) * (h_int + r * priv_scalar)) % ORDER
                if s != 0:
                    return r.to_bytes(32, "big") + s.to_bytes(32, "big")
        k_mac = hmac.new(k_mac, v + b"\x00", hashlib.sha256).digest()
        v = hmac.new(k_mac, v, hashlib.sha256).digest()


def _der_read_len(der, pos):
    if pos >= len(der):
        raise ValueError("truncated DER")
    first = der[pos]
    if first < 0x80:
        return first, pos + 1
    n = first & 0x7F
    if n == 0 or pos + 1 + n > len(der):
        raise ValueError("invalid DER length")
    return int.from_bytes(der[pos + 1 : pos + 1 + n], "big"), pos + 1 + n


@lru_cache(maxsize=64)
def _private_scalar(pem_str, pem_sha):
    der = subprocess.run(["openssl", "ec", "-in", pem_str, "-outform", "DER"],
                         capture_output=True, check=True).stdout
    if not der or der[0] != 0x30:
        raise ValueError(f"{pem_str} is not SEC1 ECPrivateKey DER")
    seq_len, pos = _der_read_len(der, 1)
    if pos + seq_len > len(der) or der[pos : pos + 3] != b"\x02\x01\x01":
        raise ValueError(f"{pem_str} unsupported ECPrivateKey version")
    pos += 3
    if der[pos] != 0x04:
        raise ValueError(f"{pem_str} missing private octet string")
    plen, pos = _der_read_len(der, pos + 1)
    scalar = int.from_bytes(der[pos : pos + plen], "big")
    if not 0 < scalar < ORDER:
        raise ValueError(f"{pem_str} private scalar out of range")
    return scalar


def _pem_sha(pem):
    return hashlib.sha256(Path(pem).read_bytes()).hexdigest()


def _seed_sec1_pem(seed_bytes):
    """Derive a valid P-256 key PEM deterministically from seed_bytes (dev builds only)."""
    import base64
    counter = 0
    while True:
        digest = hashlib.sha256(seed_bytes + struct.pack("<I", counter)).digest()
        d = int.from_bytes(digest, "big")
        if 1 <= d < ORDER:
            break
        counter += 1
    px, py = _p256_mul(d)
    pub = b"\x04" + px.to_bytes(32, "big") + py.to_bytes(32, "big")
    # SEC1 ECPrivateKey for prime256v1 (OID 1.2.840.10045.3.1.7 = 06 08 2a 86 48 ce 3d 03 01 07)
    oid = bytes.fromhex("a00a06082a8648ce3d030107")
    bit_pub = bytes([0xA1, 2 + 1 + len(pub), 0x03, len(pub) + 1, 0x00]) + pub
    body = b"\x02\x01\x01\x04\x20" + d.to_bytes(32, "big") + oid + bit_pub
    der = bytes([0x30, len(body)]) + body
    b64 = base64.encodebytes(der).decode("ascii")
    return "-----BEGIN EC PRIVATE KEY-----\n" + b64 + "-----END EC PRIVATE KEY-----\n"


def _sig_cache_path(priv_sha, point, message):
    if os.environ.get("VIOLET_DISABLE_SIG_CACHE") == "1":
        return None
    base = Path(os.environ.get("VIOLET_CAS_DIR") or (_REPO / "build/cas")) / "sigs"
    key = hashlib.sha256(b"VSG-RFC6979-v1\0" + priv_sha.encode() + b"\0" + point + hashlib.sha256(message).digest()).hexdigest()
    return base / (key + ".sig")


def der_to_raw(der):
    """ASN.1 SEQUENCE { INTEGER r, INTEGER s } to r[32] | s[32]."""

    def integer(pos):
        if pos + 2 > len(der) or der[pos] != 2 or der[pos + 1] & 0x80:
            raise ValueError("invalid ECDSA signature")
        end = pos + 2 + der[pos + 1]
        value = int.from_bytes(der[pos + 2 : end], "big")
        if end > len(der) or not 0 < value < ORDER:
            raise ValueError("invalid ECDSA signature")
        return value.to_bytes(32, "big"), end

    if len(der) < 8 or der[0] != 0x30 or der[1] & 0x80 or der[1] != len(der) - 2:
        raise ValueError("invalid ECDSA signature")
    r, pos = integer(2)
    s, pos = integer(pos)
    if pos != len(der):
        raise ValueError("invalid ECDSA signature")
    return r + s


def raw_to_der(raw):
    def integer(value):
        body = value.lstrip(b"\0") or b"\0"
        if body[0] & 0x80:
            body = b"\0" + body
        return bytes([2, len(body)]) + body

    body = integer(raw[:32]) + integer(raw[32:])
    return bytes([0x30, len(body)]) + body


@lru_cache(maxsize=64)
def _public_point_cached(pem_str, pem_sha):
    text = Path(pem_str).read_text()
    command = ["openssl", "ec", "-in", pem_str, "-pubout", "-outform", "DER", "-conv_form", "uncompressed"]
    if "PRIVATE KEY" not in text:
        command.insert(2, "-pubin")
    der = subprocess.run(command, capture_output=True, check=True).stdout
    if len(der) != len(SPKI) + 65 or not der.startswith(SPKI + b"\x04"):
        raise SystemExit(f"{pem_str} is not a P-256 key")
    return der[len(SPKI) :]


def public_point(pem):
    """The 65-byte uncompressed point of a P-256 key in a PEM file (private or public)."""
    p = Path(pem)
    return _public_point_cached(str(p), _pem_sha(p))


def openssl_verify(point, message, raw):
    """True when raw (r|s) is a valid ECDSA-SHA256 signature of message by point."""
    with tempfile.TemporaryDirectory() as directory:
        d = Path(directory)
        (d / "key.der").write_bytes(SPKI + point)
        (d / "sig").write_bytes(raw_to_der(raw))
        (d / "message").write_bytes(message)
        return (
            subprocess.run(
                ["openssl", "dgst", "-sha256", "-verify", d / "key.der", "-keyform", "DER",
                 "-signature", d / "sig", d / "message"],
                capture_output=True,
            ).returncode
            == 0
        )


class Signer:
    """One signing identity: who signs (key ID), for which target, and how."""

    def __init__(self, target, key_id, keys, private=None, command=None, release=False, games=None):
        self.target, self.key_id, self.keys = TARGETS[target], key_id, dict(keys)
        self.private, self.command, self.release = private, command, release
        # The games key a Fogona release must pin (None: one without Vulkan games).
        self.games = games

    def signature(self, message):
        pinned = self.keys[self.key_id]
        if self.command:
            der = subprocess.run(shlex.split(self.command), input=message, capture_output=True, check=True).stdout
            raw = der_to_raw(der)
        else:
            pem_sha = _pem_sha(self.private)
            cache = _sig_cache_path(pem_sha, pinned, message)
            if cache and cache.is_file() and cache.stat().st_size == 64:
                raw = cache.read_bytes()
                if openssl_verify(pinned, message, raw):
                    return raw
            scalar = _private_scalar(str(self.private), pem_sha)
            digest = hashlib.sha256(message).digest()
            raw = _rfc6979_p256_sign_digest(scalar, digest)
            if cache:
                try:
                    if openssl_verify(pinned, message, raw):
                        cache.parent.mkdir(parents=True, exist_ok=True)
                        tmp = cache.with_name(f".{cache.name}.{os.getpid()}.tmp")
                        tmp.write_bytes(raw)
                        os.replace(tmp, cache)
                        return raw
                except OSError:
                    pass
        # Never ship a package the pinned key would refuse.
        if not openssl_verify(pinned, message, raw):
            raise SystemExit("The signature does not verify under the pinned key (wrong signing key?)")
        return raw

    def sign(self, unsigned, version):
        """unsigned is header[24] | image; returns the complete VPK2 record."""
        if not 0 < version < 1 << 32:
            raise ValueError("a package security version is 1 or more")
        if len(unsigned) < HEADER or unsigned[:4] != b"VPK2" or len(unsigned) != HEADER + struct.unpack_from("<I", unsigned, 16)[0]:
            raise ValueError("not an unsigned VPK2 header and image")
        message = bytes(unsigned) + b"VSG1" + struct.pack("<2I", self.key_id, version) + self.target
        return message + self.signature(message)


def fields(blob):
    """(key_id, version, target) of a complete record, after checking the trailer's shape."""
    if len(blob) < HEADER + TRAILER:
        raise ValueError("truncated package")
    size = struct.unpack_from("<I", blob, 16)[0]
    if blob[:4] != b"VPK2" or len(blob) != HEADER + size + TRAILER:
        raise ValueError("package has no signature trailer")
    magic, key_id, version, target = struct.unpack_from("<4s2I4s", blob, HEADER + size)
    if magic != b"VSG1" or not version:
        raise ValueError("invalid signature trailer")
    return key_id, version, target


def verify(blob, keys, target):
    """Check a record's signature against pinned keys {key_id: point}; returns its version."""
    key_id, version, tag = fields(blob)
    if tag != TARGETS[target]:
        raise ValueError("package was signed for another target")
    if key_id not in keys:
        raise ValueError("package is signed by a key this image does not trust")
    if not openssl_verify(keys[key_id], bytes(blob[:-64]), bytes(blob[-64:])):
        raise ValueError("package signature is invalid")
    return version


def resign(blob, signer, version=None):
    """Sign an edited record again (tests that patch an image): fixes the CRC too."""
    import binascii

    size = struct.unpack_from("<I", blob, 16)[0]
    body = bytearray(blob[: HEADER + size])
    struct.pack_into("<I", body, 20, binascii.crc32(body[HEADER:]))
    return signer.sign(bytes(body), version or fields(blob)[1])


def developer_key(directory):
    key = Path(directory) / "developer-signing.pem"
    if not key.exists():
        key.parent.mkdir(parents=True, exist_ok=True)
        seed = os.environ.get("VIOLET_DEV_KEY_SEED")
        with tempfile.TemporaryDirectory(dir=key.parent) as temporary:
            new = Path(temporary) / "key.pem"
            if seed:
                new.write_text(_seed_sec1_pem(b"violet-dev-key\0" + seed.encode()))
            else:
                subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", new], check=True)
            new.chmod(0o600)
            new.replace(key)
    return key


def config(repo, target, environ=None):
    """The signer and pinned keys of this build. Fails closed for a release without keys."""
    environ = os.environ if environ is None else environ
    release_public = Path(environ.get("VIOLET_RELEASE_PUBLIC_KEY", repo / "image/keys/release-root.pub.pem"))
    flavour = environ.get("VIOLET_RELEASE", "")
    # Anything but an exact 1 must not quietly become a developer-keyed image.
    if flavour not in ("", "0", "1"):
        raise SystemExit(f"VIOLET_RELEASE={flavour}: use VIOLET_RELEASE=1 for a release build, or leave it unset (or 0) for a developer build")
    if flavour != "1":
        for name in ("VIOLET_SIGNING_KEY", "VIOLET_SIGN_COMMAND"):
            if environ.get(name):
                raise SystemExit(f"{name} is set without VIOLET_RELEASE=1: a developer build would ignore it and sign with the developer key")
    if flavour == "1":
        if not release_public.is_file():
            raise SystemExit(f"VIOLET_RELEASE=1 needs the release root public key at {release_public}")
        private, command = environ.get("VIOLET_SIGNING_KEY"), environ.get("VIOLET_SIGN_COMMAND")
        if not private and not command:
            raise SystemExit("VIOLET_RELEASE=1 needs VIOLET_SIGNING_KEY or VIOLET_SIGN_COMMAND")
        if private and not Path(private).is_file():
            raise SystemExit(f"VIOLET_SIGNING_KEY: {private} not found")
        games = None
        if target == "fogona" and environ.get("VIOLET_TURNIP_PLAY") != "0":
            games = games_public(repo, environ)[0]
        # Only the release root is pinned: no developer key in a release image.
        return Signer(target, RELEASE_KEY_ID, {RELEASE_KEY_ID: public_point(release_public)},
                      private=private, command=None if private else command, release=True, games=games)
    key = developer_key(Path(environ.get("VIOLET_DEVELOPER_KEY_DIR", repo / "build/sel4" / target)))
    keys = {DEVELOPER_KEY_ID: public_point(key)}
    if release_public.is_file():
        keys[RELEASE_KEY_ID] = public_point(release_public)
    return Signer(target, DEVELOPER_KEY_ID, keys, private=key)


def games_public(repo, environ=None):
    """(point, where it came from) of the key that signs a release's Vulkan games:
    image/keys/vulkan-games.pub.pem, or the file VIOLET_GAMES_PUBLIC_KEY names (rehearsals, developer images)."""
    environ = os.environ if environ is None else environ
    override = environ.get("VIOLET_GAMES_PUBLIC_KEY")
    path = Path(override) if override else Path(repo) / GAMES_KEY
    if not path.is_file():
        raise SystemExit(f"Vulkan games: no public key at {path}")
    point = public_point(path)
    root = Path(environ.get("VIOLET_RELEASE_PUBLIC_KEY") or Path(repo) / "image/keys/release-root.pub.pem")
    if root.is_file() and public_point(root) == point:
        raise SystemExit("The games key is the release root: use a key of its own, so that neither can stand in for the other")
    return point, "VIOLET_GAMES_PUBLIC_KEY" if override else GAMES_KEY


def games_config(repo, environ=None):
    """The signer of a release's GPU programs, held to the key a release image pins."""
    environ = os.environ if environ is None else environ
    if environ.get("VIOLET_RELEASE") != "1":
        raise SystemExit("Games are signed with the release's key under VIOLET_RELEASE=1 only")
    point, _ = games_public(repo, environ)
    private, command = environ.get("VIOLET_GAMES_SIGNING_KEY"), environ.get("VIOLET_GAMES_SIGN_COMMAND")
    if bool(private) == bool(command):
        raise SystemExit("A release's games need either VIOLET_GAMES_SIGNING_KEY or VIOLET_GAMES_SIGN_COMMAND")
    if private and not Path(private).is_file():
        raise SystemExit("VIOLET_GAMES_SIGNING_KEY: no such file")
    # Not a package signer: the ID names nothing in the program, whose bytes alone are signed.
    return Signer("fogona", "games", {"games": point}, private=private, command=command, release=True)


def games_record(point, source):
    """What package-keys.json says about the games key an image pins."""
    fingerprint = hashlib.sha256(point).hexdigest()
    return {"key": point.hex(), "sha256": fingerprint, "source": source,
            "development": source == "developer" or fingerprint in DEVELOPMENT_GAMES_KEYS}


def version_overrides(signer, environ=None):
    """{component name: version} from VIOLET_PACKAGE_VERSIONS="radio=2,audio=3".

    For local tests of the version floors (system/package-manager/
    test_signed_boot.py), which need a factory catalog above version 1. A
    release build refuses it: release versions come from components.json alone.
    """
    text = (os.environ if environ is None else environ).get("VIOLET_PACKAGE_VERSIONS", "")
    if not text:
        return {}
    if signer.release:
        raise SystemExit("VIOLET_PACKAGE_VERSIONS is for developer test builds, not VIOLET_RELEASE=1")
    versions = {}
    for item in text.split(","):
        name, _, value = item.partition("=")
        if not name or not value.isdigit() or not 0 < int(value) < 1 << 32:
            raise SystemExit(f"VIOLET_PACKAGE_VERSIONS: expected name=version, got {item!r}")
        versions[name] = int(value)
    return versions


def games_summary(games):
    """The same for the Vulkan games' key (a `games_record`, or None)."""
    if games is None:
        return "Vulkan games: none, so no games key."
    kind = "a DEVELOPMENT key, not for every phone" if games["development"] else "not a known development key"
    return f"Vulkan games: trusts {games['sha256'][:16]} ({games['source']}), {kind}."


def summary(signer):
    """One line for the end of an image build: which keys the image trusts."""
    names = {RELEASE_KEY_ID: "release root", DEVELOPER_KEY_ID: "developer"}
    pinned = ", ".join(f"{names.get(k, 'key')} (ID {k})" for k in sorted(signer.keys))
    if signer.release:
        return f"Package signing: RELEASE image. Trusts only: {pinned}."
    return (f"Package signing: DEVELOPER image, not for release. Trusts: {pinned}; "
            f"signed with the developer key (ID {signer.key_id}).")


def write_keys(signer, out, games=None):
    """The pinned keys for the supervisor (Rust) and for the host tools (JSON).
    `games` is the `games_record` of the key the GPU service pins, for the JSON alone."""
    target = struct.unpack("<I", signer.target)[0]
    rows = "".join(f"    ({key_id}, [{','.join(map(str, point))}]),\n" for key_id, point in sorted(signer.keys.items()))
    rust = Path(out) / "package_keys.rs"
    rust.write_text(
        "// Generated by image/packages/sign.py: the package signing keys this image trusts.\n"
        f"pub const TARGET: u32 = {target:#x};\n"
        f"pub const RELEASE: bool = {'true' if signer.release else 'false'};\n"
        f"pub const KEYS: &[(u32, [u8; 65])] = &[\n{rows}];\n"
    )
    (Path(out) / "package-keys.json").write_text(
        json.dumps({"target": signer.target.decode(), "release": signer.release,
                    "keys": {str(k): v.hex() for k, v in sorted(signer.keys.items())},
                    "vulkan_games": games}, indent=1) + "\n"
    )
    return rust


def load_keys(path):
    """(target name, {key_id: point}) from a build's package-keys.json."""
    data = json.loads(Path(path).read_text())
    target = next(name for name, tag in TARGETS.items() if tag.decode() == data["target"])
    return target, {int(k): bytes.fromhex(v) for k, v in data["keys"].items()}


def digest(blob):
    return hashlib.sha256(blob[:-64]).hexdigest()


if __name__ == "__main__":
    # sign.py verify <package-keys.json> <file.vpk>...
    if len(sys.argv) < 4 or sys.argv[1] != "verify":
        sys.exit("usage: sign.py verify build/sel4/<target>/package-keys.json FILE.vpk...")
    target_name, pinned = load_keys(sys.argv[2])
    for name in sys.argv[3:]:
        try:
            data = Path(name).read_bytes()
            print(name, "key", fields(data)[0], "version", verify(data, pinned, target_name))
        except (OSError, ValueError) as exc:
            sys.exit(f"{name}: {exc}")
