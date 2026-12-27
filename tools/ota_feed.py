#!/usr/bin/env python3
"""Build, verify, and locally serve signed VioletOS OTA update feeds.

A feed JSON document points Settings › Updates at a signed VOT1 bundle and
carries the bundle's 128-byte signed VOT1 manifest inline (`manifest_hex`), so
Settings can have the supervisor cryptographically verify the advertised
release (signature, board target, key, version floor, slot size) before
downloading a 76 MiB+ system image.

    python3 tools/ota_feed.py build --bundle build/ota/fogona.vota \\
        --url https://192.168.1.10:8443/fogona.vota -o build/ota/feed.json
    python3 tools/ota_feed.py verify build/ota/feed.json \\
        --keys build/sel4/fogona/package-keys.json --bundle build/ota/fogona.vota
    python3 tools/ota_feed.py serve --bundle build/ota/fogona.vota \\
        --host 192.168.1.10 --port 8443
"""
import argparse
import hashlib
import ipaddress
import json
import ssl
import struct
import subprocess
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlparse

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "image/packages"))
sys.path.insert(0, str(ROOT / "tools"))
import ota_bundle  # noqa: E402
import sign  # noqa: E402

FEED_SCHEMA = 1
TAG_TO_BOARD = {tag: name for name, tag in sign.TARGETS.items()}


def _valid_https_url(url):
    if not isinstance(url, str) or not url.startswith("https://"):
        return False
    if any(ch in url for ch in ("\r", "\n", " ", "\t")):
        return False
    parsed = urlparse(url)
    return parsed.scheme == "https" and bool(parsed.hostname)


def build_feed(bundle_bytes, bundle_url, board=None):
    """Build a feed metadata dict from a signed VOT1 bundle and HTTPS bundle URL."""
    data = bytes(bundle_bytes)
    if len(data) < ota_bundle.SECTOR * 2:
        raise ValueError("bundle is too short")
    if data[ota_bundle.MANIFEST : ota_bundle.SECTOR] != bytes(ota_bundle.SECTOR - ota_bundle.MANIFEST):
        raise ValueError("manifest sector trailing padding is not zero")
    key_id, version, tag, layout, image_len, digest = ota_bundle.fields(data[: ota_bundle.SECTOR])
    if layout not in ota_bundle.LAYOUTS:
        raise ValueError(f"unsupported layout {layout}")
    if tag not in TAG_TO_BOARD:
        raise ValueError(f"unknown target tag {tag!r}")
    inferred_board = TAG_TO_BOARD[tag]
    if (tag == sign.TARGETS["fogona"]) != (layout == ota_bundle.LAYOUT_ANDROID_V4):
        raise ValueError("bundle layout does not match target board")
    if board is not None and board != inferred_board:
        raise ValueError(f"bundle target is {inferred_board!r}, not {board!r}")
    if not version:
        raise ValueError("bundle version 0")
    padded_len = len(ota_bundle.pad(bytes(image_len)))
    expected_size = ota_bundle.SECTOR + padded_len
    if image_len == 0 or len(data) != expected_size:
        raise ValueError(f"bundle size {len(data)} does not match manifest image_len {image_len} (expected {expected_size})")
    if hashlib.sha256(data[ota_bundle.SECTOR :]).digest() != digest:
        raise ValueError("bundle payload does not match manifest digest")
    if not _valid_https_url(bundle_url):
        raise ValueError(f"bundle_url must be a valid https:// URL: {bundle_url!r}")
    return {
        "schema": FEED_SCHEMA,
        "board": inferred_board,
        "version": version,
        "bundle_url": bundle_url,
        "bundle_size": len(data),
        "bundle_sha256": hashlib.sha256(data).hexdigest(),
        "manifest_hex": data[: ota_bundle.MANIFEST].hex(),
    }


def verify_feed(feed, keys, expected_board=None, bundle_bytes=None):
    """Verify a feed dict against pinned public keys (and optionally the bundle bytes)."""
    if not isinstance(feed, dict):
        raise ValueError("feed must be a JSON object")
    if feed.get("schema") != FEED_SCHEMA:
        raise ValueError(f"unsupported feed schema: {feed.get('schema')!r}")
    board = feed.get("board")
    if not isinstance(board, str) or board not in sign.TARGETS:
        raise ValueError(f"unknown feed board: {board!r}")
    if expected_board is not None and board != expected_board:
        raise ValueError(f"feed board {board!r} does not match expected {expected_board!r}")
    version = feed.get("version")
    if not isinstance(version, int) or isinstance(version, bool) or not 0 < version < (1 << 32):
        raise ValueError(f"invalid feed version: {version!r}")
    bundle_url = feed.get("bundle_url")
    if not _valid_https_url(bundle_url):
        raise ValueError(f"invalid feed bundle_url: {bundle_url!r}")
    bundle_size = feed.get("bundle_size")
    if not isinstance(bundle_size, int) or isinstance(bundle_size, bool) or bundle_size < ota_bundle.SECTOR * 2:
        raise ValueError(f"invalid feed bundle_size: {bundle_size!r}")
    bundle_sha256 = feed.get("bundle_sha256")
    if not isinstance(bundle_sha256, str) or len(bundle_sha256) != 64:
        raise ValueError("invalid feed bundle_sha256")
    try:
        bytes.fromhex(bundle_sha256)
    except ValueError as exc:
        raise ValueError("invalid feed bundle_sha256 hex") from exc
    manifest_hex = feed.get("manifest_hex")
    if not isinstance(manifest_hex, str) or len(manifest_hex) != ota_bundle.MANIFEST * 2:
        raise ValueError("manifest_hex must be 256 hex characters (128 bytes)")
    try:
        manifest_bytes = bytes.fromhex(manifest_hex)
    except ValueError as exc:
        raise ValueError("manifest_hex is not valid hex") from exc

    key_id, m_version, tag, layout, image_len, _digest = ota_bundle.fields(manifest_bytes)
    if layout not in ota_bundle.LAYOUTS:
        raise ValueError("unsupported manifest layout")
    if tag != sign.TARGETS[board]:
        raise ValueError("manifest target does not match feed board")
    if (tag == sign.TARGETS["fogona"]) != (layout == ota_bundle.LAYOUT_ANDROID_V4):
        raise ValueError("manifest layout does not match target board")
    if m_version != version:
        raise ValueError(f"feed version {version} does not match manifest version {m_version}")
    if key_id not in keys:
        raise ValueError("manifest is signed by an untrusted key")
    if not sign.openssl_verify(keys[key_id], manifest_bytes[: ota_bundle.SIGNED], manifest_bytes[ota_bundle.SIGNED : ota_bundle.MANIFEST]):
        raise ValueError("manifest signature is invalid")
    padded_len = len(ota_bundle.pad(bytes(image_len)))
    expected_size = ota_bundle.SECTOR + padded_len
    if image_len == 0 or bundle_size != expected_size:
        raise ValueError(f"feed bundle_size {bundle_size} does not match manifest image_len {image_len}")

    if bundle_bytes is not None:
        raw = bytes(bundle_bytes)
        if len(raw) != bundle_size:
            raise ValueError(f"bundle length {len(raw)} does not match feed bundle_size {bundle_size}")
        if hashlib.sha256(raw).hexdigest() != bundle_sha256.lower():
            raise ValueError("bundle SHA-256 does not match feed bundle_sha256")
        if raw[: ota_bundle.MANIFEST] != manifest_bytes:
            raise ValueError("bundle manifest does not match feed manifest_hex")
        if raw[ota_bundle.MANIFEST : ota_bundle.SECTOR] != bytes(ota_bundle.SECTOR - ota_bundle.MANIFEST):
            raise ValueError("bundle manifest sector padding is not zero")
        ota_bundle.verify(raw, keys, board)

    return {
        "board": board,
        "version": version,
        "key_id": key_id,
        "layout": layout,
        "image_len": image_len,
        "bundle_url": bundle_url,
        "bundle_size": bundle_size,
        "bundle_sha256": bundle_sha256.lower(),
    }


def _openssl(*args):
    subprocess.run(["openssl", *args], check=True, capture_output=True)


def _san_entry(host):
    try:
        ipaddress.ip_address(host)
        return f"IP:{host}"
    except ValueError:
        return f"DNS:{host}"


def generate_test_tls(cert_dir, host):
    """Create a local P-256 test CA + server cert for `host` (DNS name or IP)."""
    d = Path(cert_dir)
    d.mkdir(parents=True, exist_ok=True)
    ca_pem, ca_key = d / "ca.pem", d / "ca-key.pem"
    server_pem, server_key = d / "server.pem", d / "server-key.pem"
    host_stamp = d / "server.host"
    if not ca_pem.exists() or not ca_key.exists():
        _openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", str(ca_key))
        _openssl(
            "req", "-x509", "-new", "-sha256", "-key", str(ca_key), "-days", "3650",
            "-subj", "/CN=VioletOS Local OTA Test CA",
            "-addext", "basicConstraints=critical,CA:TRUE",
            "-addext", "keyUsage=critical,keyCertSign,cRLSign",
            "-out", str(ca_pem),
        )
    if not server_pem.exists() or not server_key.exists() or not host_stamp.exists() or host_stamp.read_text().strip() != host:
        csr, ext = d / "server.csr", d / "server.ext"
        _openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", str(server_key))
        _openssl("req", "-new", "-key", str(server_key), "-subj", f"/CN={host}", "-out", str(csr))
        ext.write_text(f"subjectAltName={_san_entry(host)}\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n")
        # Explicit -sha256: LibreSSL defaults to ECDSA-SHA1 otherwise, which rustls rejects.
        _openssl(
            "x509", "-req", "-sha256", "-in", str(csr),
            "-CA", str(ca_pem), "-CAkey", str(ca_key), "-CAcreateserial",
            "-days", "3650", "-extfile", str(ext), "-out", str(server_pem),
        )
        host_stamp.write_text(host + "\n")
    ca_der = subprocess.run(["openssl", "x509", "-in", str(ca_pem), "-outform", "DER"], check=True, capture_output=True).stdout
    return {
        "host": host,
        "ca_pem": ca_pem,
        "ca_der_hex": ca_der.hex(),
        "server_pem": server_pem,
        "server_key_pem": server_key,
    }


def apply_fault(bundle_bytes, *, corrupt=False, downgrade=False, signing_key=None, truncate=None):
    """Apply a developer test fault to a bundle, returning (wire_bytes, content_length, feed_bundle_bytes)."""
    raw = bytearray(bundle_bytes)
    if downgrade:
        key_id, version, tag, layout, image_len, _digest = ota_bundle.fields(raw[: ota_bundle.SECTOR])
        low_version = max(1, version - 1) if version > 1 else 0
        if signing_key is not None and low_version >= 1:
            if key_id == sign.RELEASE_KEY_ID:
                raise ValueError("a test fault is never signed with the release key")
            board = TAG_TO_BOARD[tag]
            point = sign.public_point(signing_key)
            signer = sign.Signer(board, key_id, {key_id: point}, private=str(signing_key))
            raw[: ota_bundle.SECTOR] = ota_bundle.manifest(signer, low_version, layout, raw[ota_bundle.SECTOR : ota_bundle.SECTOR + image_len], check_version=False)
        else:
            struct.pack_into("<I", raw, 8, low_version)
    if corrupt:
        if len(raw) <= ota_bundle.SECTOR:
            raise ValueError("bundle too small to corrupt payload")
        raw[ota_bundle.SECTOR] ^= 0xFF
    feed_source = bytes(raw)
    content_length = len(raw)
    wire = bytes(raw[:truncate]) if truncate is not None else bytes(raw)
    return wire, content_length, feed_source


class _Server(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def make_https_server(host, port, cert_dir, feed_bytes, bundle_path_name, bundle_wire, bundle_content_length):
    """Create a local TLS ThreadingHTTPServer serving /feed.json and /<bundle_path_name>."""
    tls_info = generate_test_tls(cert_dir, host)
    bundle_route = "/" + bundle_path_name.lstrip("/")

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            path = self.path.split("?", 1)[0]
            if path in ("/feed.json", "/"):
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(feed_bytes)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(feed_bytes)
                return
            if path == bundle_route:
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(bundle_content_length))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(bundle_wire)
                return
            self.send_error(404)

        def log_message(self, fmt, *args):
            print(f"ota-feed: {self.address_string()} {fmt % args}", flush=True)

    bind_host = "0.0.0.0" if host not in ("127.0.0.1", "localhost", "::1") else host
    server = _Server((bind_host, port), Handler)
    if callable(feed_bytes):
        feed_bytes = feed_bytes(server.server_address[1])
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(str(tls_info["server_pem"]), str(tls_info["server_key_pem"]))
    server.socket = ctx.wrap_socket(server.socket, server_side=True)
    return server, tls_info


def _format_authority(host, port):
    try:
        ip = ipaddress.ip_address(host)
        h = f"[{host}]" if ip.version == 6 else host
    except ValueError:
        h = host
    return f"{h}:{port}"


def _cmd_build(args):
    if args.bundle:
        bundle_path = Path(args.bundle)
        bundle_bytes = bundle_path.read_bytes()
    else:
        if not args.target or not args.bundle_out:
            raise SystemExit("build needs --bundle FILE.vota, or --target TARGET --bundle-out FILE.vota")
        bundle_path = Path(args.bundle_out)
        argv = [args.target, "-o", str(bundle_path)]
        if args.image:
            argv += ["--image", args.image]
        if args.version is not None:
            argv += ["--version", str(args.version)]
        ota_bundle.main(argv)
        bundle_bytes = bundle_path.read_bytes()

    feed = build_feed(bundle_bytes, args.url, board=args.board)
    out = Path(args.output)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(feed, indent=2) + "\n")
    print(f"{out}: board={feed['board']} version={feed['version']} size={feed['bundle_size']} url={feed['bundle_url']}")


def _cmd_verify(args):
    feed = json.loads(Path(args.feed).read_text())
    target_name, pinned = sign.load_keys(args.keys)
    expected_board = args.board or target_name
    bundle_bytes = Path(args.bundle).read_bytes() if args.bundle else None
    info = verify_feed(feed, pinned, expected_board=expected_board, bundle_bytes=bundle_bytes)
    print(
        f"{args.feed}: OK board={info['board']} version={info['version']} key={info['key_id']} "
        f"layout={info['layout']} size={info['bundle_size']} sha256={info['bundle_sha256']}"
    )


def _cmd_serve(args):
    bundle_path = Path(args.bundle)
    raw = bundle_path.read_bytes()
    wire, declared_len, feed_source = apply_fault(
        raw,
        corrupt=args.corrupt,
        downgrade=args.downgrade,
        signing_key=args.signing_key,
        truncate=args.truncate,
    )
    bundle_name = bundle_path.name

    def build_feed_bytes(actual_port):
        authority = _format_authority(args.host, actual_port)
        bundle_url = f"https://{authority}/{bundle_name}"
        if args.feed:
            feed = json.loads(Path(args.feed).read_text())
        elif args.corrupt:
            # In --corrupt mode, advertise the original signed manifest so payload tampering is caught on download/hash.
            feed = build_feed(raw, bundle_url)
        elif args.downgrade:
            _key_id, version, tag, _layout, _image_len, _ = ota_bundle.fields(feed_source[: ota_bundle.SECTOR])
            feed = {
                "schema": FEED_SCHEMA,
                "board": TAG_TO_BOARD[tag],
                "version": version,
                "bundle_url": bundle_url,
                "bundle_size": len(feed_source),
                "bundle_sha256": hashlib.sha256(feed_source).hexdigest(),
                "manifest_hex": feed_source[: ota_bundle.MANIFEST].hex(),
            }
        else:
            feed = build_feed(raw, bundle_url)
        return (json.dumps(feed, indent=2) + "\n").encode()

    server, tls_info = make_https_server(
        args.host, args.port, args.cert_dir, build_feed_bytes, bundle_name, wire, declared_len
    )
    actual_port = server.server_address[1]
    feed_url = f"https://{_format_authority(args.host, actual_port)}/feed.json"
    print(f"Serving OTA feed at {feed_url} (bundle /{bundle_name}, {declared_len} bytes, wire {len(wire)} bytes)", flush=True)
    print(f"export VIOLET_UPDATE_URL={feed_url}", flush=True)
    print(f"export VIOLET_UPDATE_TEST_ROOT={tls_info['ca_der_hex']}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)

    b = sub.add_parser("build", help="emit feed.json from a signed .vota bundle (or build one)")
    b.add_argument("--bundle", help="existing signed .vota bundle")
    b.add_argument("--target", choices=("qemu", "moto", "fogona"), help="build a bundle first if --bundle is omitted")
    b.add_argument("--image", help="image path for ota_bundle when --target is used")
    b.add_argument("--version", type=int, help="version for ota_bundle when --target is used")
    b.add_argument("--bundle-out", help="output path for newly built .vota bundle")
    b.add_argument("--board", choices=("qemu", "moto", "fogona"), help="assert board matches bundle target")
    b.add_argument("--url", required=True, help="HTTPS URL where the bundle will be served")
    b.add_argument("-o", "--output", required=True, help="output feed.json path")
    b.set_defaults(func=_cmd_build)

    v = sub.add_parser("verify", help="verify feed.json against pinned keys and optional bundle")
    v.add_argument("feed", help="path to feed.json")
    v.add_argument("--keys", required=True, help="path to package-keys.json")
    v.add_argument("--board", choices=("qemu", "moto", "fogona"), help="expected board (default: package-keys target)")
    v.add_argument("--bundle", help="optional .vota bundle to check against the feed")
    v.set_defaults(func=_cmd_verify)

    s = sub.add_parser("serve", help="run a local developer HTTPS feed + bundle server")
    s.add_argument("--bundle", required=True, help="signed .vota bundle to serve")
    s.add_argument("--feed", help="optional prebuilt feed.json (otherwise synthesized)")
    s.add_argument("--host", default="127.0.0.1", help="DNS name or LAN IP for TLS SAN and feed URL")
    s.add_argument("--port", type=int, default=8443, help="TCP port (default: 8443)")
    s.add_argument("--cert-dir", default=str(ROOT / "build/ota-dev-tls"), help="directory for generated test CA/cert")
    s.add_argument("--corrupt", action="store_true", help="flip a byte in the served bundle payload")
    s.add_argument("--downgrade", action="store_true", help="serve a downgraded manifest version")
    s.add_argument("--signing-key", help="PEM private key to re-sign --downgrade manifests")
    s.add_argument("--truncate", type=int, help="truncate served bundle body after N bytes")
    s.set_defaults(func=_cmd_serve)

    args = p.parse_args(argv)
    try:
        args.func(args)
    except ValueError as exc:
        raise SystemExit(f"ota_feed: {exc}")


if __name__ == "__main__":
    main()
