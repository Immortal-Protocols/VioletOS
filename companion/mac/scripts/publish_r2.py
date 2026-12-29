#!/usr/bin/env python3
"""Atomic S3-compatible parallel multipart publisher for Cloudflare R2 (supports >300 MB DMGs).

Cloudflare's `cf r2 objects put` REST endpoint has a hard 300 MB upload limit and lacks
`Cache-Control` flags. This tool uses pure-Python AWS SigV4 + parallel S3 multipart uploads
to upload large macOS releases safely and atomically:
  1. Preflight validate DMG, .sha256, release-metadata.json, and EdDSA-signed appcast.xml
  2. Upload immutable versioned artifacts first (DMG via multipart, .sha256, releases/<ver>/<dmg>.json)
  3. Verify uploaded DMG object size/metadata via S3 HEAD (and optional public URL HEAD + range check)
  4. Flip mutable feed pointers ONLY after Step 3 succeeds (latest.json, then appcast.xml with
     Cache-Control: no-cache, max-age=60)
  5. Re-fetch appcast.xml and re-verify EdDSA signature via Sparkle's sign_update
"""
from __future__ import annotations

import argparse
import concurrent.futures
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
TOOLS_DIR = REPO_ROOT / "tools"
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import daily_release  # noqa: E402
import r2_guard  # noqa: E402
from mac_build_utils import sha256_file  # noqa: E402
from generate_appcast import sign_and_verify_feed  # noqa: E402

SPARKLE_NS = "http://www.andymatuschak.org/xml-namespaces/sparkle"
CHANNEL = f"{{{SPARKLE_NS}}}channel"
VERSION = f"{{{SPARKLE_NS}}}version"

DEFAULT_BUCKET = "violet-downloads"
DEFAULT_KEY_PREFIX = "mac"
DEFAULT_PUBLIC_BASE = "https://downloads.tellviolet.com/mac"
IMMUTABLE_CACHE_CONTROL = r2_guard.IMMUTABLE_CACHE_CONTROL
FEED_CACHE_CONTROL = r2_guard.FEED_CACHE_CONTROL

ArtifactExistsError = r2_guard.ArtifactExistsError
BackendVerificationError = r2_guard.BackendVerificationError
S3Client = r2_guard.S3Client
S3RequestError = r2_guard.S3RequestError
_hmac_sha256 = r2_guard._hmac_sha256
_sigv4_headers = r2_guard._sigv4_headers


def build_latest_manifest(meta: dict, *, public_base_url: str) -> dict:
    base = public_base_url.rstrip("/")
    dmg_name = meta["filename"]
    return {
        "product": meta["product"],
        "bundle_id": meta["bundle_id"],
        "version": meta["version"],
        "build": meta["build"],
        "platform": meta["platform"],
        "arch": meta["arch"],
        "min_macos": meta["min_macos"],
        "source_commit": meta.get("source_commit", ""),
        **({"release_source": meta["release_source"]} if "release_source" in meta else {}),
        "filename": dmg_name,
        "sha256": meta["sha256"],
        "size_bytes": meta["size_bytes"],
        "notarization_id": meta.get("notarization_id"),
        "notary_app_id": meta.get("notary_app_id"),
        "notary_dmg_id": meta.get("notary_dmg_id"),
        "team_id": meta["team_id"],
        "published_at": meta["published_at"],
        "download_url": f"{base}/{dmg_name}",
        "sha256_url": f"{base}/{dmg_name}.sha256",
        "stable_download_url": "https://tellviolet.com/download/mac",
        "stable_sha256_url": "https://tellviolet.com/download/mac/sha256",
        "stable_manifest_url": "https://tellviolet.com/download/mac/latest.json",
    }


def _sign_update_verify(
    sign_update: Path,
    appcast_path: Path,
    *,
    account: str | None,
    ed_key_file: Path | None,
) -> None:
    cmd = [str(sign_update)]
    if ed_key_file is not None:
        cmd += ["--ed-key-file", str(ed_key_file)]
    elif account:
        cmd += ["--account", account]
    cmd += ["--verify", str(appcast_path)]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f"sign_update --verify failed for {appcast_path}: {r.stderr.strip() or r.stdout.strip()}")


def preflight_validate(
    *,
    dmg_path: Path,
    sha_path: Path,
    meta_path: Path,
    appcast_path: Path,
    sign_update: Path,
    account: str | None,
    ed_key_file: Path | None,
    public_base_url: str,
    allow_unnotarized: bool = False,
) -> tuple[dict, str, bytes]:
    if not dmg_path.is_file():
        raise SystemExit(f"Missing DMG: {dmg_path}")
    if not sha_path.is_file():
        raise SystemExit(f"Missing SHA-256 file: {sha_path}")
    if not meta_path.is_file():
        raise SystemExit(f"Missing release-metadata.json: {meta_path}")
    if not appcast_path.is_file():
        raise SystemExit(f"Missing appcast.xml: {appcast_path}")
    if not sign_update.is_file():
        raise SystemExit(f"Missing sign_update binary: {sign_update}")

    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    daily_release.verify_artifact(daily_release.check(REPO_ROOT), meta.get("release_source"), meta.get("source_commit"))
    actual_sha = sha256_file(dmg_path)
    actual_size = dmg_path.stat().st_size
    if meta.get("filename") != dmg_path.name:
        raise SystemExit(f"Metadata filename mismatch: {meta.get('filename')!r} != {dmg_path.name!r}")
    if meta.get("sha256") != actual_sha:
        raise SystemExit(f"Metadata sha256 mismatch: {meta.get('sha256')!r} != {actual_sha!r}")
    if meta.get("size_bytes") != actual_size:
        raise SystemExit(f"Metadata size_bytes mismatch: {meta.get('size_bytes')!r} != {actual_size!r}")
    sha_line = sha_path.read_text(encoding="utf-8").strip().split()
    if not sha_line or sha_line[0] != actual_sha:
        raise SystemExit(f"{sha_path} digest mismatch: {sha_line!r} != {actual_sha!r}")
    if not allow_unnotarized and not meta.get("notary_dmg_id"):
        raise SystemExit("Refusing to publish unnotarized release (missing notary_dmg_id)")

    _sign_update_verify(sign_update, appcast_path, account=account, ed_key_file=ed_key_file)
    appcast_bytes = appcast_path.read_bytes()
    root = ET.fromstring(appcast_bytes)
    items = root.findall("./channel/item")
    if len(items) != 1 or len(items[0].findall(CHANNEL)) > 1:
        raise SystemExit("Publish a single signed release item at a time")
    item = items[0]
    channel = item.findtext(CHANNEL)
    if channel not in (None, "beta"):
        raise SystemExit("Unsupported release channel")
    if item.findtext(VERSION) != str(meta["build"]):
        raise SystemExit("Appcast build does not match release metadata")
    enclosure = item.find("enclosure")
    if enclosure is None:
        raise SystemExit("appcast.xml missing <enclosure>")
    if channel == "beta":
        public_base_url = beta_base(public_base_url, meta)
    expected_url = f"{public_base_url.rstrip('/')}/{dmg_path.name}"
    if enclosure.attrib.get("url") != expected_url:
        raise SystemExit(f"appcast enclosure url {enclosure.attrib.get('url')!r} != {expected_url!r}")
    if enclosure.attrib.get("length") != str(actual_size):
        raise SystemExit(f"appcast enclosure length {enclosure.attrib.get('length')!r} != {actual_size}")
    if not enclosure.attrib.get("sparkle:edSignature") and not any(k.endswith("}edSignature") for k in enclosure.attrib):
        raise SystemExit("appcast enclosure missing sparkle:edSignature")

    return meta, actual_sha, appcast_bytes


def beta_base(base: str, meta: dict) -> str:
    build = str(meta["build"])
    if not build.isascii() or not build.isdecimal():
        raise SystemExit("Beta builds require a numeric CFBundleVersion")
    return f"{base.rstrip('/')}/beta/{build}"


def combine_beta(current: bytes, beta: ET.Element, sign_update: Path,
                 account: str | None, ed_key_file: Path | None) -> bytes:
    # Only carry forward a stable item from a verified feed. Replace any older beta.
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "appcast.xml"
        path.write_bytes(current)
        _sign_update_verify(sign_update, path, account=account, ed_key_file=ed_key_file)
        root = ET.fromstring(current)
        channel = root.find("channel")
        if channel is None or len(root.findall("channel")) != 1:
            raise SystemExit("Expected one existing appcast channel")
        for item in channel.findall("item"):
            if int(item.findtext(VERSION)) >= int(beta.findtext(VERSION)):
                raise SystemExit("Beta build must be newer than all published builds")
            if item.findtext(CHANNEL) == "beta":
                channel.remove(item)
            elif item.find(CHANNEL) is not None:
                raise SystemExit("Unexpected channel in published appcast")
        if len(channel.findall("item")) != 1:
            raise SystemExit("Expected one stable release in the published appcast")
        channel.append(beta)
        ET.register_namespace("sparkle", SPARKLE_NS)
        ET.ElementTree(root).write(path, encoding="utf-8", xml_declaration=True)
        sign_and_verify_feed(sign_update, path, account, ed_key_file)
        return path.read_bytes()


def publish_release(
    *,
    client: S3Client,
    bucket: str,
    key_prefix: str,
    public_base_url: str,
    dmg_path: Path,
    sha_path: Path,
    meta_path: Path,
    appcast_path: Path,
    sign_update: Path,
    account: str | None = None,
    ed_key_file: Path | None = None,
    part_size: int = 16 << 20,
    max_workers: int = 8,
    verify_public_http: bool = False,
    allow_unnotarized: bool = False,
) -> dict:
    meta, actual_sha, appcast_bytes = preflight_validate(
        dmg_path=dmg_path,
        sha_path=sha_path,
        meta_path=meta_path,
        appcast_path=appcast_path,
        sign_update=sign_update,
        account=account,
        ed_key_file=ed_key_file,
        public_base_url=public_base_url,
        allow_unnotarized=allow_unnotarized,
    )
    prefix = key_prefix.strip("/")
    appcast_key = f"{prefix}/appcast.xml"
    feed_url = f"{public_base_url.rstrip('/')}/appcast.xml"
    item = ET.fromstring(appcast_bytes).find("./channel/item")
    beta = item.findtext(CHANNEL) == "beta"
    feed_headers = {"Content-Type": "application/xml; charset=utf-8", "Cache-Control": FEED_CACHE_CONTROL}
    if beta:
        _, headers, current = client.request("GET", bucket, appcast_key)
        # Fail closed if another release changed the feed while the DMG was uploading.
        feed_headers["If-Match"] = headers["etag"]
        appcast_bytes = combine_beta(current, item, sign_update, account, ed_key_file)
        public_base_url = beta_base(public_base_url, meta)
        prefix = beta_base(prefix, meta)
    dmg_key = f"{prefix}/{dmg_path.name}"
    sha_key = f"{prefix}/{sha_path.name}"
    version = str(meta["version"])
    rel_key = f"{prefix}/releases/{version}/{dmg_path.name}.json"
    latest_key = f"{key_prefix.strip('/')}/beta/latest.json" if beta else f"{prefix}/latest.json"

    latest_payload = (json.dumps(build_latest_manifest(meta, public_base_url=public_base_url), indent=2) + "\n").encode("utf-8")
    sha_bytes = sha_path.read_bytes()
    expected_size = dmg_path.stat().st_size
    sha_digest = hashlib.sha256(sha_bytes).hexdigest()
    rel_digest = hashlib.sha256(latest_payload).hexdigest()

    # Phase 0: Preflight all versioned immutable artifacts before uploading any of them.
    # Refuses immediately on content conflict or backend error; detects byte-identical partial retries.
    _, dmg_existing_hdrs = r2_guard.preflight_immutable_artifact(
        client, bucket, dmg_key, expected_size=expected_size, expected_sha256=actual_sha
    )
    _, sha_existing_hdrs = r2_guard.preflight_immutable_artifact(
        client, bucket, sha_key, expected_size=len(sha_bytes), expected_sha256=sha_digest
    )
    _, rel_existing_hdrs = r2_guard.preflight_immutable_artifact(
        client, bucket, rel_key, expected_size=len(latest_payload), expected_sha256=rel_digest
    )

    # Phase 1: Conditionally upload the primary versioned DMG first (with If-None-Match: *)
    # so concurrent publishers for the same version cannot split-brain DMG vs .sha256/metadata.
    dmg_action, dmg_etag = r2_guard.put_immutable_file_multipart(
        client,
        bucket,
        dmg_key,
        dmg_path,
        expected_sha256=actual_sha,
        content_type="application/x-apple-diskimage",
        cache_control=IMMUTABLE_CACHE_CONTROL,
        part_size=part_size,
        max_workers=max_workers,
        already_verified_headers=dmg_existing_hdrs,
        skip_preflight=True,
    )
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        f_sha = pool.submit(
            r2_guard.put_immutable_bytes,
            client,
            bucket,
            sha_key,
            sha_bytes,
            content_type="text/plain; charset=utf-8",
            cache_control=IMMUTABLE_CACHE_CONTROL,
            expected_sha256=sha_digest,
            already_verified_headers=sha_existing_hdrs,
            skip_preflight=True,
        )
        f_rel = pool.submit(
            r2_guard.put_immutable_bytes,
            client,
            bucket,
            rel_key,
            latest_payload,
            content_type="application/json; charset=utf-8",
            cache_control=IMMUTABLE_CACHE_CONTROL,
            expected_sha256=rel_digest,
            already_verified_headers=rel_existing_hdrs,
            skip_preflight=True,
        )
        sha_action, _ = f_sha.result()
        rel_action, _ = f_rel.result()

    # Phase 2: Verify DMG object BEFORE mutating latest.json or appcast.xml
    head_hdrs = client.head_object(bucket, dmg_key)
    got_len = int(head_hdrs.get("content-length", "-1"))
    if got_len != expected_size:
        raise RuntimeError(f"Uploaded DMG size mismatch on S3 HEAD: {got_len} != {expected_size}")
    if verify_public_http:
        dmg_url = f"{public_base_url.rstrip('/')}/{dmg_path.name}"
        req = urllib.request.Request(dmg_url, method="HEAD")
        with urllib.request.urlopen(req, timeout=30) as resp:
            pub_len = int(resp.headers.get("Content-Length", "-1"))
            if resp.status != 200 or pub_len != expected_size:
                raise RuntimeError(f"Public HEAD check failed for {dmg_url}: status={resp.status} len={pub_len}")

    # Phase 3: Atomically flip mutable pointers (latest.json, then appcast.xml)
    client.put_bytes(
        bucket,
        latest_key,
        latest_payload,
        content_type="application/json; charset=utf-8",
        cache_control=FEED_CACHE_CONTROL,
    )
    client.request("PUT", bucket, appcast_key, body=appcast_bytes, extra_headers=feed_headers)

    # Phase 4: Fetch back published appcast.xml and verify byte equality + EdDSA signature
    fetched_xml = client.get_object(bucket, appcast_key)
    if fetched_xml != appcast_bytes:
        raise RuntimeError("Fetched appcast.xml from R2 differs from uploaded bytes")
    with tempfile.NamedTemporaryFile(suffix=".xml", delete=False) as tf:
        tf.write(fetched_xml)
        tmp_xml = Path(tf.name)
    try:
        _sign_update_verify(sign_update, tmp_xml, account=account, ed_key_file=ed_key_file)
    finally:
        tmp_xml.unlink(missing_ok=True)
    if verify_public_http:
        req = urllib.request.Request(
            feed_url,
            headers={"Cache-Control": "no-cache"},
        )
        with urllib.request.urlopen(req, timeout=30) as resp:
            pub_xml = resp.read()
            if pub_xml != appcast_bytes:
                raise RuntimeError("Public appcast.xml differs from uploaded bytes")

    return {
        "dmg_key": dmg_key,
        "dmg_etag": dmg_etag,
        "dmg_size": expected_size,
        "dmg_sha256": actual_sha,
        "latest_key": latest_key,
        "appcast_key": appcast_key,
        "artifact_actions": {
            "dmg": dmg_action,
            "sha256": sha_action,
            "release_metadata": rel_action,
        },
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Atomic R2 S3 multipart publisher for Violet Agent macOS releases.")
    ap.add_argument("--dmg", type=Path, required=True)
    ap.add_argument("--sha256", type=Path, default=None)
    ap.add_argument("--metadata", type=Path, required=True)
    ap.add_argument("--appcast", type=Path, required=True)
    ap.add_argument("--sign-update", type=Path, required=True)
    ap.add_argument("--account", default="violet-agent-release")
    ap.add_argument("--ed-key-file", type=Path, default=None)
    ap.add_argument("--bucket", default=DEFAULT_BUCKET)
    ap.add_argument("--key-prefix", default=DEFAULT_KEY_PREFIX)
    ap.add_argument("--public-base-url", default=DEFAULT_PUBLIC_BASE)
    ap.add_argument("--endpoint-url", default=os.environ.get("VIOLET_R2_S3_ENDPOINT", ""))
    ap.add_argument("--access-key", default=os.environ.get("R2_ACCESS_KEY_ID", ""))
    ap.add_argument("--secret-key", default=os.environ.get("R2_SECRET_ACCESS_KEY", ""))
    ap.add_argument("--session-token", default=os.environ.get("R2_SESSION_TOKEN", ""))
    ap.add_argument("--part-size-mb", type=int, default=16)
    ap.add_argument("--workers", type=int, default=8)
    ap.add_argument("--verify-public-http", action="store_true")
    ap.add_argument("--allow-unnotarized", action="store_true")
    ap.add_argument("--confirm-live-r2", action="store_true", help="Explicit safety flag required for non-loopback endpoints")
    ap.add_argument("--dry-run", action="store_true", help="Run preflight validation only without uploading")
    args = ap.parse_args(argv)

    sha_path = args.sha256 or Path(str(args.dmg) + ".sha256")
    account = None if args.ed_key_file is not None else args.account

    if args.dry_run:
        meta, sha, _ = preflight_validate(
            dmg_path=args.dmg.resolve(),
            sha_path=sha_path.resolve(),
            meta_path=args.metadata.resolve(),
            appcast_path=args.appcast.resolve(),
            sign_update=args.sign_update.resolve(),
            account=account,
            ed_key_file=args.ed_key_file,
            public_base_url=args.public_base_url,
            allow_unnotarized=args.allow_unnotarized,
        )
        summary = {"dry_run": True, "filename": meta["filename"], "sha256": sha, "size_bytes": meta["size_bytes"]}
        if "release_source" in meta:
            summary["release_source"] = meta["release_source"]
        print(json.dumps(summary, indent=2))
        return 0

    if not args.endpoint_url or not args.access_key or not args.secret_key:
        raise SystemExit("S3 credentials required: --endpoint-url, --access-key, --secret-key (or VIOLET_R2_S3_ENDPOINT / R2_ACCESS_KEY_ID / R2_SECRET_ACCESS_KEY)")
    host = urllib.parse.urlsplit(args.endpoint_url).hostname or ""
    if host not in ("127.0.0.1", "localhost") and not args.confirm_live_r2 and os.environ.get("VIOLET_ALLOW_LIVE_R2") != "1":
        raise SystemExit("Refusing to write to non-local R2 endpoint without --confirm-live-r2 or VIOLET_ALLOW_LIVE_R2=1")

    if host not in ("127.0.0.1", "localhost"):
        daily_release.check(REPO_ROOT, publishing=True)
    client = S3Client(
        endpoint_url=args.endpoint_url,
        access_key=args.access_key,
        secret_key=args.secret_key,
        session_token=args.session_token or None,
    )
    summary = publish_release(
        client=client,
        bucket=args.bucket,
        key_prefix=args.key_prefix,
        public_base_url=args.public_base_url,
        dmg_path=args.dmg.resolve(),
        sha_path=sha_path.resolve(),
        meta_path=args.metadata.resolve(),
        appcast_path=args.appcast.resolve(),
        sign_update=args.sign_update.resolve(),
        account=account,
        ed_key_file=args.ed_key_file,
        part_size=max(5, args.part_size_mb) << 20,
        max_workers=max(1, args.workers),
        verify_public_http=args.verify_public_http,
        allow_unnotarized=args.allow_unnotarized,
    )
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
