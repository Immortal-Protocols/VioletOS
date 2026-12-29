#!/usr/bin/env python3
"""Regression tests for release overwrite protection across VioletOS publishers.

Covers both release publishing entry points against local mock backends only:
  1. `tools/publish_ota.py` (S3-compatible R2 backend + `cf` CLI backend)
  2. `companion/mac/scripts/publish_r2.py` (S3-compatible multipart R2 backend)

Tests:
  - Blocking overwrites of already published versioned artifacts
  - Concurrent publish races (both single-part PUT and CompleteMultipartUpload)
  - Partial retries (resuming when existing versioned artifacts are byte-identical,
    including ambiguous retry after 5xx on a committed write)
  - Fail-closed behavior on backend errors (403, 500, 503, truncated GET, CLI errors)
  - Preserving intentional channel pointer updates (`feed.json`, `latest.json`, `appcast.xml`)

No network calls outside loopback (127.0.0.1), no credentials, no real signing or publishing.
"""
from __future__ import annotations

import base64
import contextlib
import hashlib
import http.server
import io
import json
import os
import stat
import subprocess
import sys
import tempfile
import threading
import unittest
import urllib.parse
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "image/packages"))
sys.path.insert(0, str(ROOT / "companion/mac/scripts"))

import generate_appcast  # noqa: E402
import publish_ota  # noqa: E402
import publish_r2  # noqa: E402
import r2_guard  # noqa: E402
import sign  # noqa: E402


class MockR2S3Server:
    """Thread-safe local mock S3/R2 server with SigV4 verification, conditional writes, and fault injection."""

    def __init__(self, *, credentials: dict[str, str] | None = None) -> None:
        self.credentials: dict[str, str] = dict(credentials or {})
        self.objects: dict[str, bytes] = {}
        self.headers: dict[str, dict[str, str]] = {}
        self.uploads: dict[str, dict] = {}
        self.events: list[tuple[str, str]] = []
        self.put_headers_log: list[tuple[str, dict[str, str]]] = []
        self.mpu_complete_headers_log: list[tuple[str, dict[str, str]]] = []
        self.sigv4_missing: list[str] = []
        self.sigv4_invalid: list[str] = []

        # Fault-injection knobs
        self.head_error_status: dict[str, int] = {}
        self.get_error_status: dict[str, int] = {}
        self.truncate_get_keys: set[str] = set()
        self.fail_put_status: dict[str, int] = {}
        self.commit_then_503_once: set[str] = set()
        self.complete_mpu_commit_then_503_once: set[str] = set()
        self.conflict_status_code: int = 412

        # Concurrency hooks (called WITHOUT holding self._lock so barriers don't deadlock)
        self.on_before_put = None
        self.on_before_complete_mpu = None

        self._lock = threading.Lock()
        self._next_upload = 1
        srv = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def _check_sigv4(self, body: bytes = b"") -> bool:
                auth = self.headers.get("Authorization", "")
                if not auth.startswith("AWS4-HMAC-SHA256 "):
                    with srv._lock:
                        srv.sigv4_missing.append(f"{self.command} {self.path}")
                    return False
                if not srv.credentials:
                    return True
                try:
                    parts = dict(item.strip().split("=", 1) for item in auth[len("AWS4-HMAC-SHA256 "):].split(","))
                    cred_fields = parts["Credential"].split("/")
                    ak, date_stamp, region, service, term = cred_fields
                    secret = srv.credentials.get(ak)
                    if not secret or term != "aws4_request":
                        raise ValueError("unknown credential")
                    signed_headers = parts["SignedHeaders"].split(";")
                    parsed = urllib.parse.urlsplit(self.path)
                    q_pairs = urllib.parse.parse_qsl(parsed.query, keep_blank_values=True)
                    q_pairs.sort()
                    canonical_query = "&".join(
                        f"{urllib.parse.quote(k, safe='-_.~')}={urllib.parse.quote(v, safe='-_.~')}"
                        for k, v in q_pairs
                    )
                    hdrs_lower = {k.lower(): v.strip() for k, v in self.headers.items()}
                    canonical_headers = "".join(f"{h}:{hdrs_lower[h]}\n" for h in signed_headers)
                    payload_sha = hdrs_lower["x-amz-content-sha256"]
                    if payload_sha != hashlib.sha256(body).hexdigest():
                        raise ValueError("payload sha mismatch")
                    canonical_request = "\n".join([
                        self.command,
                        parsed.path,
                        canonical_query,
                        canonical_headers,
                        ";".join(signed_headers),
                        payload_sha,
                    ])
                    scope = f"{date_stamp}/{region}/{service}/aws4_request"
                    string_to_sign = "\n".join([
                        "AWS4-HMAC-SHA256",
                        hdrs_lower["x-amz-date"],
                        scope,
                        hashlib.sha256(canonical_request.encode("utf-8")).hexdigest(),
                    ])
                    k_date = r2_guard._hmac_sha256(b"AWS4" + secret.encode("utf-8"), date_stamp)
                    k_region = r2_guard._hmac_sha256(k_date, region)
                    k_service = r2_guard._hmac_sha256(k_region, service)
                    k_signing = r2_guard._hmac_sha256(k_service, "aws4_request")
                    expected_sig = r2_guard.hmac.new(k_signing, string_to_sign.encode("utf-8"), hashlib.sha256).hexdigest()
                    if not r2_guard.hmac.compare_digest(expected_sig, parts["Signature"]):
                        raise ValueError("signature mismatch")
                    return True
                except Exception as exc:
                    with srv._lock:
                        srv.sigv4_invalid.append(f"{self.command} {self.path}: {exc}")
                    return False

            def do_POST(self):
                parsed = urllib.parse.urlsplit(self.path)
                qs = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
                key = parsed.path.lstrip("/")
                length = int(self.headers.get("Content-Length", "0"))
                body = self.rfile.read(length) if length else b""
                if not self._check_sigv4(body):
                    self.send_response(403)
                    self.end_headers()
                    return

                if "uploads" in qs:
                    with srv._lock:
                        uid = f"upload-{srv._next_upload}"
                        srv._next_upload += 1
                        srv.uploads[uid] = {
                            "key": key,
                            "parts": {},
                            "headers": {
                                "content-type": self.headers.get("Content-Type", ""),
                                "cache-control": self.headers.get("Cache-Control", ""),
                                "x-amz-meta-violet-sha256": self.headers.get("x-amz-meta-violet-sha256", ""),
                            },
                        }
                        srv.events.append(("INIT_MPU", key))
                    xml = f"<InitiateMultipartUploadResult><UploadId>{uid}</UploadId></InitiateMultipartUploadResult>".encode()
                    self.send_response(200)
                    self.send_header("Content-Length", str(len(xml)))
                    self.end_headers()
                    self.wfile.write(xml)
                    return

                if "uploadId" in qs:
                    uid = qs["uploadId"][0]
                    if srv.on_before_complete_mpu is not None:
                        srv.on_before_complete_mpu(key)
                    with srv._lock:
                        hdrs_lower = {k.lower(): v for k, v in self.headers.items()}
                        srv.mpu_complete_headers_log.append((key, hdrs_lower))
                        up = srv.uploads.get(uid)
                        if up is None:
                            err_xml = b"<Error><Code>NoSuchUpload</Code><Message>The specified multipart upload does not exist.</Message></Error>"
                            srv.events.append(("NO_SUCH_UPLOAD", key))
                            self.send_response(404)
                            self.send_header("Content-Length", str(len(err_xml)))
                            self.end_headers()
                            self.wfile.write(err_xml)
                            return
                        if self.headers.get("If-None-Match") == "*" and up["key"] in srv.objects:
                            srv.events.append(("CONFLICT_MPU", up["key"]))
                            self.send_response(srv.conflict_status_code)
                            self.end_headers()
                            return
                        up = srv.uploads.pop(uid)
                        root = ET.fromstring(body)
                        assembled = bytearray()
                        for part_el in root.findall("Part"):
                            pno = int(part_el.findtext("PartNumber"))
                            assembled.extend(up["parts"][pno])
                        data = bytes(assembled)
                        srv.objects[up["key"]] = data
                        srv.headers[up["key"]] = up["headers"]
                        if up["key"] in srv.complete_mpu_commit_then_503_once:
                            srv.complete_mpu_commit_then_503_once.remove(up["key"])
                            srv.events.append(("COMPLETE_MPU_COMMIT_THEN_503", up["key"]))
                            self.send_response(503)
                            self.end_headers()
                            return
                        srv.events.append(("COMPLETE_MPU", up["key"]))
                        etag = hashlib.md5(data).hexdigest()
                    xml = f'<CompleteMultipartUploadResult><ETag>"{etag}"</ETag></CompleteMultipartUploadResult>'.encode()
                    self.send_response(200)
                    self.send_header("Content-Length", str(len(xml)))
                    self.end_headers()
                    self.wfile.write(xml)
                    return

                self.send_response(400)
                self.end_headers()

            def do_PUT(self):
                parsed = urllib.parse.urlsplit(self.path)
                qs = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
                key = parsed.path.lstrip("/")
                length = int(self.headers.get("Content-Length", "0"))
                body = self.rfile.read(length) if length else b""
                if not self._check_sigv4(body):
                    self.send_response(403)
                    self.end_headers()
                    return

                if "uploadId" in qs and "partNumber" in qs:
                    uid = qs["uploadId"][0]
                    pno = int(qs["partNumber"][0])
                    with srv._lock:
                        srv.uploads[uid]["parts"][pno] = body
                        srv.events.append((f"PART_{pno}", key))
                    etag = hashlib.md5(body).hexdigest()
                    self.send_response(200)
                    self.send_header("ETag", f'"{etag}"')
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return

                if srv.on_before_put is not None:
                    srv.on_before_put(key)

                with srv._lock:
                    hdrs_lower = {k.lower(): v for k, v in self.headers.items()}
                    srv.put_headers_log.append((key, hdrs_lower))
                    if key in srv.fail_put_status:
                        status = srv.fail_put_status[key]
                        srv.events.append((f"PUT_ERR_{status}", key))
                        self.send_response(status)
                        self.end_headers()
                        return
                    if self.headers.get("If-None-Match") == "*" and key in srv.objects:
                        srv.events.append(("CONFLICT_PUT", key))
                        self.send_response(srv.conflict_status_code)
                        self.end_headers()
                        return
                    if "If-Match" in self.headers:
                        if key not in srv.objects:
                            self.send_response(412)
                            self.end_headers()
                            return
                        etag = hashlib.md5(srv.objects[key]).hexdigest()
                        if self.headers["If-Match"] != f'"{etag}"':
                            self.send_response(412)
                            self.end_headers()
                            return
                    srv.objects[key] = body
                    srv.headers[key] = {
                        "content-type": self.headers.get("Content-Type", ""),
                        "cache-control": self.headers.get("Cache-Control", ""),
                        "x-amz-meta-violet-sha256": self.headers.get("x-amz-meta-violet-sha256", ""),
                    }
                    if key in srv.commit_then_503_once:
                        srv.commit_then_503_once.remove(key)
                        srv.events.append(("PUT_COMMIT_THEN_503", key))
                        self.send_response(503)
                        self.end_headers()
                        return
                    srv.events.append(("PUT", key))
                    etag = hashlib.md5(body).hexdigest()
                self.send_response(200)
                self.send_header("ETag", f'"{etag}"')
                self.send_header("Content-Length", "0")
                self.end_headers()

            def do_HEAD(self):
                parsed = urllib.parse.urlsplit(self.path)
                key = parsed.path.lstrip("/")
                with srv._lock:
                    if key in srv.head_error_status:
                        status = srv.head_error_status[key]
                        srv.events.append((f"HEAD_ERR_{status}", key))
                        self.send_response(status)
                        self.end_headers()
                        return
                    if key not in srv.objects:
                        srv.events.append(("HEAD_404", key))
                        self.send_response(404)
                        self.end_headers()
                        return
                    data = srv.objects[key]
                    meta = srv.headers.get(key, {})
                    srv.events.append(("HEAD_200", key))
                self.send_response(200)
                self.send_header("Content-Length", str(len(data)))
                self.send_header("ETag", f'"{hashlib.md5(data).hexdigest()}"')
                if meta.get("x-amz-meta-violet-sha256"):
                    self.send_header("x-amz-meta-violet-sha256", meta["x-amz-meta-violet-sha256"])
                self.end_headers()

            def do_GET(self):
                parsed = urllib.parse.urlsplit(self.path)
                key = parsed.path.lstrip("/")
                with srv._lock:
                    if key in srv.get_error_status:
                        status = srv.get_error_status[key]
                        srv.events.append((f"GET_ERR_{status}", key))
                        self.send_response(status)
                        self.end_headers()
                        return
                    if key not in srv.objects:
                        self.send_response(404)
                        self.end_headers()
                        return
                    data = srv.objects[key]
                    truncate = key in srv.truncate_get_keys
                    srv.events.append(("GET_200", key))
                self.send_response(200)
                self.send_header("ETag", f'"{hashlib.md5(data).hexdigest()}"')
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                if truncate and len(data) > 4:
                    self.wfile.write(data[:-4])
                else:
                    self.wfile.write(data)

            def do_DELETE(self):
                parsed = urllib.parse.urlsplit(self.path)
                qs = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
                key = parsed.path.lstrip("/")
                with srv._lock:
                    uid = qs.get("uploadId", [""])[0]
                    srv.uploads.pop(uid, None)
                    srv.events.append(("ABORT_MPU", key))
                self.send_response(204)
                self.end_headers()

            def log_message(self, format, *args):
                pass

        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.httpd.server_port}"
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()

    def close(self) -> None:
        self.httpd.shutdown()
        self.httpd.server_close()


class DummyGit:
    remote = "origin"

    def has_commit(self, _commit: str) -> bool:
        return False


def _make_fake_sign_update(path: Path) -> Path:
    """Create a deterministic local mock Sparkle sign_update executable (no external binary needed)."""
    script = """#!/usr/bin/env python3
import hashlib, sys, xml.etree.ElementTree as ET
from pathlib import Path

args = sys.argv[1:]
key_path = None
verify = False
target = None
i = 0
while i < len(args):
    if args[i] == "--ed-key-file":
        key_path = Path(args[i + 1])
        i += 2
    elif args[i] == "--account":
        i += 2
    elif args[i] == "--verify":
        verify = True
        i += 1
    else:
        target = Path(args[i])
        i += 1

assert target is not None, "missing target"
key_bytes = key_path.read_bytes() if key_path else b"default-key"
data = target.read_bytes()
sig = hashlib.sha256(key_bytes + b":" + data).hexdigest()
if verify:
    # Accept XML appcasts whose enclosure has a sparkle:edSignature attribute
    root = ET.fromstring(data)
    enclosures = root.findall("./channel/item/enclosure")
    if not enclosures:
        sys.exit("no enclosure")
    for enc in enclosures:
        if not any(k.endswith("edSignature") for k in enc.attrib):
            sys.exit("missing signature")
    print("OK")
    sys.exit(0)
print(f'sparkle:edSignature="{sig}" length="{len(data)}"')
"""
    path.write_text(script, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


def _make_mock_cf_script(path: Path, store_dir: Path) -> Path:
    """Create a local mock `cf` CLI executable backed by `store_dir`."""
    script = f"""#!/usr/bin/env python3
import json, os, sys
from pathlib import Path

STORE = Path({str(store_dir)!r})
STORE.mkdir(parents=True, exist_ok=True)
LOG = STORE / "_events.jsonl"

def log(event):
    with LOG.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(event) + "\\n")

args = [a for a in sys.argv[1:] if a != "-q"]
if len(args) < 4 or args[0:2] != ["r2", "objects"]:
    sys.stderr.write(f"unexpected args: {{args}}\\n")
    sys.exit(2)

op = args[2]
key = args[3]
bucket = None
file_path = None
i = 4
while i < len(args):
    if args[i] == "--bucket-name":
        bucket = args[i + 1]
        i += 2
    elif args[i] == "--file":
        file_path = args[i + 1]
        i += 2
    elif args[i] == "--content-type":
        i += 2
    else:
        i += 1

obj_path = STORE / bucket / key
log({{"op": op, "bucket": bucket, "key": key}})

if op == "get":
    mode = os.environ.get("MOCK_CF_GET_ERROR", "")
    if mode == "403":
        sys.stderr.write("API Error 403: Unauthorized\\n")
        sys.exit(1)
    if mode == "500":
        sys.stderr.write("API Error 500: Internal Server Error\\n")
        sys.exit(1)
    if mode == "stray404":
        sys.stderr.write("API Error 502: upstream proxy failed (request 40412 / code 10007)\\n")
        sys.exit(1)
    if mode == "empty":
        sys.exit(1)
    if not obj_path.is_file():
        sys.stderr.write('API Error 404: {{"code": 10007, "message": "The specified key does not exist."}}\\n')
        sys.exit(1)
    sys.stdout.buffer.write(obj_path.read_bytes())
    sys.exit(0)

if op == "put":
    fail_key = os.environ.get("MOCK_CF_FAIL_PUT_KEY", "")
    if fail_key and key == fail_key:
        sys.stderr.write("API Error 500: simulated put failure\\n")
        sys.exit(1)
    obj_path.parent.mkdir(parents=True, exist_ok=True)
    obj_path.write_bytes(Path(file_path).read_bytes())
    sys.exit(0)

sys.exit(2)
"""
    path.write_text(script, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


class PublishOtaS3GuardTests(unittest.TestCase):
    """End-to-end overwrite-protection tests for `tools/publish_ota.py` against MockR2S3Server."""

    def setUp(self) -> None:
        # These transport and tagging fixtures predate source stamps.
        policy = mock.patch.object(publish_ota.daily_release, "REQUIRE_DAILY_FOR_PUBLICATION", False)
        policy.start()
        self.addCleanup(policy.stop)
        sleep_patch = mock.patch.object(r2_guard.time, "sleep", return_value=None)
        sleep_patch.start()
        self.addCleanup(sleep_patch.stop)
        self.srv = MockR2S3Server(credentials={"AK_LOCAL_TEST": "SK_LOCAL_TEST", "AK_RACE": "SK_RACE", "AK": "SK"})
        self.addCleanup(self.srv.close)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def _make_build(self, name: str, payload: bytes, version: int = 20) -> Path:
        build = self.root / name
        build.mkdir(parents=True, exist_ok=True)
        (build / "boot.img").write_bytes(payload)
        (build / "package-keys.json").write_text("{}")
        return build

    def _run_ota_s3(
        self,
        build: Path,
        *,
        version: int = 20,
        channel: str = "prod",
        extra_args: list[str] | None = None,
    ) -> dict:
        bundle_payload = (build / "boot.img").read_bytes()
        real_run = subprocess.run

        def fake_subprocess_run(cmd, *args, **kwargs):
            if len(cmd) >= 2 and Path(cmd[1]).name == "ota_bundle.py":
                out_path = Path(cmd[cmd.index("-o") + 1])
                out_path.write_bytes(bundle_payload)
                return subprocess.CompletedProcess(cmd, 0)
            if len(cmd) >= 2 and Path(cmd[1]).name == "ota_feed.py":
                return subprocess.CompletedProcess(cmd, 0)
            return real_run(cmd, *args, **kwargs)

        argv = [
            "--channel", channel,
            "--build", str(build),
            "--version", str(version),
            "--bucket", "violet-downloads",
            "--base-url", f"{self.srv.url}/violet-downloads",
            "--backend", "s3",
            "--endpoint-url", self.srv.url,
            "--access-key", "AK_LOCAL_TEST",
            "--secret-key", "SK_LOCAL_TEST",
            "--publish",
            *(["--confirm-prod"] if channel == "prod" else []),
            *(extra_args or []),
        ]
        out, err = io.StringIO(), io.StringIO()
        with (
            mock.patch.object(publish_ota.subprocess, "run", side_effect=fake_subprocess_run),
            mock.patch.object(
                publish_ota.ota_bundle,
                "fields",
                side_effect=lambda _sector: (sign.RELEASE_KEY_ID, version, b"", 0, len(bundle_payload), b""),
            ),
            mock.patch.object(
                publish_ota.ota_feed,
                "build_feed",
                side_effect=lambda data, url, board=None: {
                    "schema": 1,
                    "board": board,
                    "version": version,
                    "bundle_url": url,
                    "sha256": hashlib.sha256(data).hexdigest(),
                },
            ),
            contextlib.redirect_stdout(out),
            contextlib.redirect_stderr(err),
        ):
            code = publish_ota.main(argv, git=DummyGit())
        self.assertEqual(code, 0)
        return json.loads(out.getvalue())

    def test_fresh_publish_uses_conditional_put_and_updates_feed_last(self) -> None:
        payload = b"VOT1_BUNDLE_V20_ALPHA" * 64
        build = self._make_build("b1", payload, version=20)
        summary = self._run_ota_s3(build, version=20)

        self.assertTrue(summary["published"])
        self.assertEqual(summary["backend"], "s3")
        self.assertEqual(summary["bundle_action"], "uploaded")
        self.assertEqual(summary["feed_action"], "updated")
        self.assertEqual(self.srv.sigv4_missing, [])
        self.assertEqual(self.srv.sigv4_invalid, [])

        bundle_key = "violet-downloads/os/fogona/fogona-v20.vota"
        feed_key = "violet-downloads/os/fogona/feed.json"
        self.assertEqual(self.srv.objects[bundle_key], payload)
        self.assertEqual(json.loads(self.srv.objects[feed_key])["version"], 20)

        # Verify If-None-Match: * on bundle PUT, and NO If-None-Match on feed.json PUT
        bundle_puts = [h for k, h in self.srv.put_headers_log if k == bundle_key]
        feed_puts = [h for k, h in self.srv.put_headers_log if k == feed_key]
        self.assertEqual(len(bundle_puts), 1)
        self.assertEqual(bundle_puts[0].get("if-none-match"), "*")
        self.assertEqual(bundle_puts[0].get("cache-control"), r2_guard.IMMUTABLE_CACHE_CONTROL)
        self.assertEqual(bundle_puts[0].get("x-amz-meta-violet-sha256"), hashlib.sha256(payload).hexdigest())
        self.assertEqual(len(feed_puts), 1)
        self.assertNotIn("if-none-match", feed_puts[0])
        self.assertEqual(feed_puts[0].get("cache-control"), r2_guard.FEED_CACHE_CONTROL)

        # Verify ordering: bundle PUT -> bundle HEAD -> feed PUT
        i_put_b = self.srv.events.index(("PUT", bundle_key))
        i_head_b = self.srv.events.index(("HEAD_200", bundle_key))
        i_put_f = self.srv.events.index(("PUT", feed_key))
        self.assertLess(i_put_b, i_head_b)
        self.assertLess(i_head_b, i_put_f)

    def test_refuses_replacing_already_published_version_with_different_bytes(self) -> None:
        v20_orig = b"VOT1_BUNDLE_V20_ORIG_" * 64
        v20_evil = b"VOT1_BUNDLE_V20_EVIL_" * 64
        self._run_ota_s3(self._make_build("orig", v20_orig, version=20), version=20)
        bundle_key = "violet-downloads/os/fogona/fogona-v20.vota"
        feed_key = "violet-downloads/os/fogona/feed.json"
        feed_before = self.srv.objects[feed_key]
        puts_before = len(self.srv.put_headers_log)

        with self.assertRaises(publish_ota.ArtifactExistsError):
            self._run_ota_s3(self._make_build("evil", v20_evil, version=20), version=20)

        self.assertEqual(self.srv.objects[bundle_key], v20_orig)
        self.assertEqual(self.srv.objects[feed_key], feed_before)
        self.assertEqual(len(self.srv.put_headers_log), puts_before)

    def test_concurrent_different_attempts_allow_one_and_block_other(self) -> None:
        payload_a = b"VOT1_CONCURRENT_AAA_" * 64
        payload_b = b"VOT1_CONCURRENT_BBB_" * 64
        build_a = self._make_build("race-a", payload_a, version=20)
        build_b = self._make_build("race-b", payload_b, version=20)
        bundle_key = "violet-downloads/os/fogona/fogona-v20.vota"
        feed_key = "violet-downloads/os/fogona/feed.json"

        # Synchronize both threads right after preflight HEAD (both saw 404) before PUT
        barrier = threading.Barrier(2, timeout=10)

        def on_before_put(key: str) -> None:
            if key == bundle_key:
                barrier.wait()

        self.srv.on_before_put = on_before_put

        # Test concurrently via _publish_s3 directly (so subprocess/ota mocks don't contend on shared patches)
        results: list[tuple[str, str | None, Exception | None]] = []

        def worker(name: str, data: bytes) -> None:
            client = publish_ota.S3Client(
                endpoint_url=self.srv.url,
                access_key="AK_RACE",
                secret_key="SK_RACE",
            )
            feed = json.dumps({"winner": name, "sha256": hashlib.sha256(data).hexdigest()}).encode()
            try:
                action = publish_ota._publish_s3(
                    client,
                    "violet-downloads",
                    "os/fogona/fogona-v20.vota",
                    "os/fogona/feed.json",
                    data,
                    hashlib.sha256(data).hexdigest(),
                    feed,
                )
                results.append((name, action, None))
            except Exception as exc:
                results.append((name, None, exc))

        t1 = threading.Thread(target=worker, args=("A", payload_a))
        t2 = threading.Thread(target=worker, args=("B", payload_b))
        t1.start()
        t2.start()
        t1.join(timeout=15)
        t2.join(timeout=15)

        winners = [r for r in results if r[2] is None]
        losers = [r for r in results if r[2] is not None]
        self.assertEqual(len(winners), 1, results)
        self.assertEqual(len(losers), 1, results)
        self.assertEqual(winners[0][1], "uploaded")
        self.assertIsInstance(losers[0][2], publish_ota.ArtifactExistsError)
        self.assertIn(("CONFLICT_PUT", bundle_key), self.srv.events)

        winner_name = winners[0][0]
        winner_payload = payload_a if winner_name == "A" else payload_b
        self.assertEqual(self.srv.objects[bundle_key], winner_payload)
        self.assertEqual(json.loads(self.srv.objects[feed_key])["winner"], winner_name)

    def test_concurrent_identical_attempts_never_overwrite(self) -> None:
        payload = b"VOT1_CONCURRENT_SAME" * 64
        bundle_key = "violet-downloads/os/fogona/fogona-v20.vota"
        barrier = threading.Barrier(2, timeout=10)
        self.srv.on_before_put = lambda key: barrier.wait() if key == bundle_key else None

        actions: list[str] = []
        errors: list[Exception] = []

        def worker() -> None:
            client = publish_ota.S3Client(endpoint_url=self.srv.url, access_key="AK", secret_key="SK")
            try:
                act = publish_ota._publish_s3(
                    client,
                    "violet-downloads",
                    "os/fogona/fogona-v20.vota",
                    "os/fogona/feed.json",
                    payload,
                    hashlib.sha256(payload).hexdigest(),
                    b'{"version":20}\n',
                )
                actions.append(act)
            except Exception as exc:
                errors.append(exc)

        t1 = threading.Thread(target=worker)
        t2 = threading.Thread(target=worker)
        t1.start()
        t2.start()
        t1.join(timeout=15)
        t2.join(timeout=15)

        self.assertEqual(errors, [])
        self.assertEqual(sorted(actions), ["already_present", "uploaded"])
        self.assertEqual(self.srv.objects[bundle_key], payload)

    def test_partial_retry_after_feed_failure_and_ambiguous_503_commit(self) -> None:
        payload = b"VOT1_PARTIAL_RETRY__" * 64
        build = self._make_build("retry", payload, version=20)
        bundle_key = "violet-downloads/os/fogona/fogona-v20.vota"
        feed_key = "violet-downloads/os/fogona/feed.json"

        # Attempt 1: bundle commits then returns 503 (ambiguous retry -> 412 -> verified identical),
        # then feed.json fails with 500.
        self.srv.commit_then_503_once.add(bundle_key)
        self.srv.fail_put_status[feed_key] = 500
        with self.assertRaises(publish_ota.S3RequestError) as raised:
            self._run_ota_s3(build, version=20)
        self.assertEqual(raised.exception.status, 500)
        self.assertIn(("PUT_COMMIT_THEN_503", bundle_key), self.srv.events)
        self.assertIn(("CONFLICT_PUT", bundle_key), self.srv.events)
        self.assertEqual(self.srv.objects[bundle_key], payload)
        self.assertNotIn(feed_key, self.srv.objects)

        # Attempt 2: feed.json recovers -> bundle is NOT re-uploaded; feed.json is updated!
        self.srv.fail_put_status.pop(feed_key)
        bundle_puts_before = sum(1 for k, _ in self.srv.put_headers_log if k == bundle_key)
        summary = self._run_ota_s3(build, version=20)
        bundle_puts_after = sum(1 for k, _ in self.srv.put_headers_log if k == bundle_key)
        self.assertEqual(bundle_puts_before, bundle_puts_after)
        self.assertEqual(summary["bundle_action"], "already_present")
        self.assertEqual(summary["feed_action"], "updated")
        self.assertEqual(json.loads(self.srv.objects[feed_key])["version"], 20)

    def test_preserves_intentional_channel_pointer_updates(self) -> None:
        v20 = b"VOT1_RELEASE_V20____" * 64
        v21 = b"VOT1_RELEASE_V21____" * 64
        b20 = self._make_build("v20", v20, version=20)
        b21 = self._make_build("v21", v21, version=21)
        feed_key = "violet-downloads/os/fogona/feed.json"

        self._run_ota_s3(b20, version=20)
        self.assertEqual(json.loads(self.srv.objects[feed_key])["version"], 20)

        self._run_ota_s3(b21, version=21)
        self.assertEqual(json.loads(self.srv.objects[feed_key])["version"], 21)

        # Intentional rollback/re-point of channel pointer back to already-published identical v20
        summary = self._run_ota_s3(b20, version=20)
        self.assertEqual(summary["bundle_action"], "already_present")
        self.assertEqual(summary["feed_action"], "updated")
        self.assertEqual(json.loads(self.srv.objects[feed_key])["version"], 20)
        # Both versioned bundles remain intact
        self.assertEqual(self.srv.objects["violet-downloads/os/fogona/fogona-v20.vota"], v20)
        self.assertEqual(self.srv.objects["violet-downloads/os/fogona/fogona-v21.vota"], v21)

    def test_backend_errors_fail_closed(self) -> None:
        payload = b"VOT1_BACKEND_ERR____" * 64
        build = self._make_build("err", payload, version=20)
        bundle_key = "violet-downloads/os/fogona/fogona-v20.vota"
        feed_key = "violet-downloads/os/fogona/feed.json"

        for status in (307, 403, 500):
            with self.subTest(head_status=status):
                self.srv.head_error_status[bundle_key] = status
                with self.assertRaises(publish_ota.BackendVerificationError):
                    self._run_ota_s3(build, version=20)
                self.assertNotIn(bundle_key, self.srv.objects)
                self.assertNotIn(feed_key, self.srv.objects)
                self.srv.head_error_status.pop(bundle_key)

        # HTTP 307 redirect on PUT must fail closed (never treated as 2xx upload success)
        self.srv.fail_put_status[bundle_key] = 307
        with self.assertRaises(publish_ota.S3RequestError) as raised_307:
            self._run_ota_s3(build, version=20)
        self.assertEqual(raised_307.exception.status, 307)
        self.assertNotIn(bundle_key, self.srv.objects)
        self.assertNotIn(feed_key, self.srv.objects)
        self.srv.fail_put_status.pop(bundle_key)

        # Existing object where verification GET fails with 500 or truncated body -> fail closed
        self.srv.objects[bundle_key] = payload
        self.srv.headers[bundle_key] = {}
        self.srv.get_error_status[bundle_key] = 500
        with self.assertRaises(publish_ota.BackendVerificationError):
            self._run_ota_s3(build, version=20)
        self.assertNotIn(feed_key, self.srv.objects)
        self.srv.get_error_status.pop(bundle_key)

        self.srv.truncate_get_keys.add(bundle_key)
        with self.assertRaises(publish_ota.BackendVerificationError):
            self._run_ota_s3(build, version=20)
        self.assertNotIn(feed_key, self.srv.objects)
        self.srv.truncate_get_keys.remove(bundle_key)

    def test_handles_409_conflict_same_as_412(self) -> None:
        self.srv.conflict_status_code = 409
        payload_orig = b"VOT1_409_ORIG_______" * 64
        payload_new = b"VOT1_409_DIFFERENT__" * 64
        bundle_key = "violet-downloads/os/fogona/fogona-v20.vota"
        self.srv.objects[bundle_key] = payload_orig
        self.srv.headers[bundle_key] = {}

        client = publish_ota.S3Client(endpoint_url=self.srv.url, access_key="AK", secret_key="SK")
        with self.assertRaises(publish_ota.ArtifactExistsError):
            r2_guard.put_immutable_bytes(
                client,
                "violet-downloads",
                "os/fogona/fogona-v20.vota",
                payload_new,
                content_type="application/octet-stream",
                skip_preflight=True,
            )
        self.assertEqual(self.srv.objects[bundle_key], payload_orig)


class PublishOtaCfCliGuardTests(unittest.TestCase):
    """Overwrite-protection tests for `tools/publish_ota.py` via local mock `cf` CLI."""

    def setUp(self) -> None:
        # These transport and tagging fixtures predate source stamps.
        policy = mock.patch.object(publish_ota.daily_release, "REQUIRE_DAILY_FOR_PUBLICATION", False)
        policy.start()
        self.addCleanup(policy.stop)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.store = self.root / "cf-store"
        self.cf_script = _make_mock_cf_script(self.root / "mock-cf", self.store)

    def _events(self) -> list[dict]:
        log = self.store / "_events.jsonl"
        if not log.exists():
            return []
        return [json.loads(line) for line in log.read_text().splitlines() if line.strip()]

    def _run_cf_ota(self, payload: bytes, *, version: int = 20, env_extra: dict[str, str] | None = None) -> dict:
        build = self.root / f"build-{hashlib.sha256(payload).hexdigest()[:8]}-{version}"
        build.mkdir(parents=True, exist_ok=True)
        (build / "boot.img").write_bytes(payload)
        (build / "package-keys.json").write_text("{}")

        real_run = subprocess.run

        def fake_run(cmd, *args, **kwargs):
            if len(cmd) >= 2 and Path(cmd[1]).name == "ota_bundle.py":
                Path(cmd[cmd.index("-o") + 1]).write_bytes(payload)
                return subprocess.CompletedProcess(cmd, 0)
            if len(cmd) >= 2 and Path(cmd[1]).name == "ota_feed.py":
                return subprocess.CompletedProcess(cmd, 0)
            return real_run(cmd, *args, **kwargs)

        argv = [
            "--channel", "prod",
            "--build", str(build),
            "--version", str(version),
            "--backend", "cf",
            "--publish",
            "--confirm-prod",
            "--allow-non-atomic-cf",
        ]
        out, err = io.StringIO(), io.StringIO()
        with (
            mock.patch.dict(os.environ, env_extra or {}),
            mock.patch.object(publish_ota.subprocess, "run", side_effect=fake_run),
            mock.patch.object(publish_ota, "_find_cf_cmd", return_value=([str(self.cf_script)], None)),
            mock.patch.object(publish_ota, "_verify_http", return_value=None),
            mock.patch.object(
                publish_ota.ota_bundle,
                "fields",
                side_effect=lambda _s: (sign.RELEASE_KEY_ID, version, b"", 0, len(payload), b""),
            ),
            mock.patch.object(
                publish_ota.ota_feed,
                "build_feed",
                side_effect=lambda data, url, board=None: {"version": version, "url": url},
            ),
            contextlib.redirect_stdout(out),
            contextlib.redirect_stderr(err),
        ):
            code = publish_ota.main(argv, git=DummyGit())
        self.assertEqual(code, 0)
        return json.loads(out.getvalue())

    def test_cf_fresh_publish_and_refuse_different_overwrite(self) -> None:
        v20_a = b"CF_BUNDLE_V20_A" * 64
        v20_b = b"CF_BUNDLE_V20_B" * 64
        summary = self._run_cf_ota(v20_a, version=20)
        self.assertEqual(summary["backend"], "cf")
        self.assertEqual(summary["bundle_action"], "uploaded")

        bundle_file = self.store / "violet-downloads/os/fogona/fogona-v20.vota"
        feed_file = self.store / "violet-downloads/os/fogona/feed.json"
        self.assertEqual(bundle_file.read_bytes(), v20_a)
        feed_before = feed_file.read_bytes()

        with self.assertRaises(publish_ota.ArtifactExistsError):
            self._run_cf_ota(v20_b, version=20)

        self.assertEqual(bundle_file.read_bytes(), v20_a)
        self.assertEqual(feed_file.read_bytes(), feed_before)

    def test_cf_partial_retry_skips_bundle_put_and_updates_feed(self) -> None:
        v20 = b"CF_BUNDLE_RETRY" * 64
        with self.assertRaises(subprocess.CalledProcessError):
            self._run_cf_ota(v20, version=20, env_extra={"MOCK_CF_FAIL_PUT_KEY": "os/fogona/feed.json"})

        bundle_puts_1 = [e for e in self._events() if e["op"] == "put" and e["key"].endswith(".vota")]
        self.assertEqual(len(bundle_puts_1), 1)
        self.assertFalse((self.store / "violet-downloads/os/fogona/feed.json").exists())

        summary = self._run_cf_ota(v20, version=20)
        self.assertEqual(summary["bundle_action"], "already_present")
        self.assertEqual(summary["feed_action"], "updated")
        bundle_puts_2 = [e for e in self._events() if e["op"] == "put" and e["key"].endswith(".vota")]
        self.assertEqual(len(bundle_puts_2), 1, "must not re-PUT already present versioned .vota")
        self.assertTrue((self.store / "violet-downloads/os/fogona/feed.json").is_file())

    def test_cf_backend_errors_fail_closed(self) -> None:
        v20 = b"CF_BUNDLE_ERROR" * 64
        for mode in ("403", "500", "stray404", "empty"):
            with self.subTest(mode=mode):
                with self.assertRaises(publish_ota.BackendVerificationError):
                    self._run_cf_ota(v20, version=20, env_extra={"MOCK_CF_GET_ERROR": mode})
        puts = [e for e in self._events() if e["op"] == "put"]
        self.assertEqual(puts, [])

    def test_cf_refused_on_prod_and_rc_without_explicit_opt_in(self) -> None:
        v20 = b"CF_REFUSED_OPTIN" * 64
        build = self.root / "build-refuse-cf"
        build.mkdir(parents=True, exist_ok=True)
        (build / "boot.img").write_bytes(v20)
        (build / "package-keys.json").write_text("{}")

        def fake_run(cmd, *args, **kwargs):
            if len(cmd) >= 2 and Path(cmd[1]).name == "ota_bundle.py":
                Path(cmd[cmd.index("-o") + 1]).write_bytes(v20)
                return subprocess.CompletedProcess(cmd, 0)
            return subprocess.CompletedProcess(cmd, 0)

        for channel, extra in (("prod", ["--confirm-prod"]), ("rc", [])):
            with self.subTest(channel=channel):
                with (
                    mock.patch.dict(os.environ, {"VIOLET_R2_S3_ENDPOINT": ""}, clear=False),
                    mock.patch.object(publish_ota.subprocess, "run", side_effect=fake_run),
                    mock.patch.object(
                        publish_ota.ota_bundle,
                        "fields",
                        side_effect=lambda _s: (sign.RELEASE_KEY_ID, 20, b"", 0, len(v20), b""),
                    ),
                    mock.patch.object(
                        publish_ota.ota_feed,
                        "build_feed",
                        side_effect=lambda data, url, board=None: {"version": 20, "url": url},
                    ),
                    self.assertRaisesRegex(SystemExit, "Refusing non-atomic `cf` CLI publish"),
                ):
                    publish_ota.main(
                        ["--channel", channel, "--build", str(build), "--version", "20", "--publish", *extra],
                        git=DummyGit(),
                    )
        self.assertEqual(self._events(), [])


class PublishMacR2GuardTests(unittest.TestCase):
    """Overwrite-protection tests for `companion/mac/scripts/publish_r2.py` (runs without Sparkle binary)."""

    def setUp(self) -> None:
        sleep_patch = mock.patch.object(r2_guard.time, "sleep", return_value=None)
        sleep_patch.start()
        self.addCleanup(sleep_patch.stop)
        self.srv = MockR2S3Server(credentials={"AK_MAC": "SK_MAC"})
        self.addCleanup(self.srv.close)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.sign_update = _make_fake_sign_update(self.root / "sign_update")
        self.priv_key = self.root / "ed.key"
        self.priv_key.write_text(base64.b64encode(b"\x42" * 32).decode("ascii") + "\n", encoding="utf-8")
        self.priv_key.chmod(0o600)

    def _make_mac_release(
        self,
        subdir: str,
        *,
        version: str = "1.3.0",
        build: str = "8",
        seed: bytes = b"DMG_PAYLOAD_A_",
        size: int = 260_000,
        channel: str | None = None,
    ) -> tuple[Path, Path, Path, Path]:
        d = self.root / subdir
        d.mkdir(parents=True, exist_ok=True)
        dmg = d / f"Violet-Agent-{version}-macos-arm64.dmg"
        dmg.write_bytes((seed * ((size // len(seed)) + 1))[:size])
        sha_hex = hashlib.sha256(dmg.read_bytes()).hexdigest()
        sha_path = d / f"{dmg.name}.sha256"
        sha_path.write_text(f"{sha_hex}  {dmg.name}\n", encoding="utf-8")
        meta_path = d / "release-metadata.json"
        meta_path.write_text(
            json.dumps(
                {
                    "product": "Violet Agent",
                    "bundle_id": "com.immortal.violet.agent",
                    "version": version,
                    "build": build,
                    "platform": "macos",
                    "arch": "arm64",
                    "min_macos": "15.0",
                    "source_commit": "deadbeef",
                    "filename": dmg.name,
                    "sha256": sha_hex,
                    "size_bytes": size,
                    "notarization_id": "notary-dmg-1",
                    "notary_app_id": "notary-app-1",
                    "notary_dmg_id": "notary-dmg-1",
                    "team_id": "3UGCLFLDJ6",
                    "published_at": "2026-12-24T10:00:00Z",
                }
            ),
            encoding="utf-8",
        )
        appcast = d / "appcast.xml"
        cmd = [
            "--artifact", str(dmg),
            "--metadata", str(meta_path),
            "--output", str(appcast),
            "--sign-update", str(self.sign_update),
            "--ed-key-file", str(self.priv_key),
        ]
        if channel:
            cmd += ["--channel", channel]
        generate_appcast.main(cmd)
        return dmg, sha_path, meta_path, appcast

    def _client(self) -> publish_r2.S3Client:
        return publish_r2.S3Client(endpoint_url=self.srv.url, access_key="AK_MAC", secret_key="SK_MAC")

    def test_fresh_multipart_publish_sends_if_none_match_and_updates_pointers(self) -> None:
        dmg, sha, meta, appcast = self._make_mac_release("r1", size=260_000)
        summary = publish_r2.publish_release(
            client=self._client(),
            bucket="violet-downloads",
            key_prefix="mac",
            public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
            dmg_path=dmg,
            sha_path=sha,
            meta_path=meta,
            appcast_path=appcast,
            sign_update=self.sign_update,
            ed_key_file=self.priv_key,
            part_size=100_000,
            max_workers=4,
        )
        self.assertEqual(summary["artifact_actions"], {
            "dmg": "uploaded",
            "sha256": "uploaded",
            "release_metadata": "uploaded",
        })
        self.assertEqual(self.srv.sigv4_missing, [])
        self.assertEqual(self.srv.sigv4_invalid, [])

        dmg_key = "violet-downloads/mac/Violet-Agent-1.3.0-macos-arm64.dmg"
        sha_key = f"{dmg_key}.sha256"
        rel_key = "violet-downloads/mac/releases/1.3.0/Violet-Agent-1.3.0-macos-arm64.dmg.json"
        latest_key = "violet-downloads/mac/latest.json"
        appcast_key = "violet-downloads/mac/appcast.xml"

        # CompleteMultipartUpload for DMG must include If-None-Match: *
        mpu_hdrs = [h for k, h in self.srv.mpu_complete_headers_log if k == dmg_key]
        self.assertEqual(len(mpu_hdrs), 1)
        self.assertEqual(mpu_hdrs[0].get("if-none-match"), "*")

        # Companion versioned artifacts must include If-None-Match: *
        for k in (sha_key, rel_key):
            puts = [h for pk, h in self.srv.put_headers_log if pk == k]
            self.assertEqual(len(puts), 1)
            self.assertEqual(puts[0].get("if-none-match"), "*")

        # Channel pointers must NOT send If-None-Match: *
        for k in (latest_key, appcast_key):
            puts = [h for pk, h in self.srv.put_headers_log if pk == k]
            self.assertEqual(len(puts), 1)
            self.assertNotIn("if-none-match", puts[0])

    def test_refuses_overwrite_of_any_versioned_artifact_before_uploading_others(self) -> None:
        dmg, sha, meta, appcast = self._make_mac_release("r1", size=260_000)
        dmg_key = "violet-downloads/mac/Violet-Agent-1.3.0-macos-arm64.dmg"
        sha_key = f"{dmg_key}.sha256"
        rel_key = "violet-downloads/mac/releases/1.3.0/Violet-Agent-1.3.0-macos-arm64.dmg.json"

        for conflict_key in (dmg_key, sha_key, rel_key):
            with self.subTest(conflict_key=conflict_key):
                self.srv.objects.clear()
                self.srv.headers.clear()
                self.srv.events.clear()
                self.srv.objects[conflict_key] = b"EXISTING_DIFFERENT_CONTENT"
                self.srv.headers[conflict_key] = {}

                with self.assertRaises(publish_r2.ArtifactExistsError):
                    publish_r2.publish_release(
                        client=self._client(),
                        bucket="violet-downloads",
                        key_prefix="mac",
                        public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
                        dmg_path=dmg,
                        sha_path=sha,
                        meta_path=meta,
                        appcast_path=appcast,
                        sign_update=self.sign_update,
                        ed_key_file=self.priv_key,
                        part_size=100_000,
                    )

                # Only the pre-existing object should exist; zero uploads or channel pointer updates
                self.assertEqual(list(self.srv.objects.keys()), [conflict_key])
                self.assertEqual(self.srv.objects[conflict_key], b"EXISTING_DIFFERENT_CONTENT")

    def test_concurrent_multipart_race_blocks_loser_and_aborts_mpu(self) -> None:
        rel_a = self._make_mac_release("race-a", seed=b"DMG_WINNER_AAA_", size=260_000)
        rel_b = self._make_mac_release("race-b", seed=b"DMG_WINNER_BBB_", size=260_000)
        dmg_key = "violet-downloads/mac/Violet-Agent-1.3.0-macos-arm64.dmg"
        latest_key = "violet-downloads/mac/latest.json"

        barrier = threading.Barrier(2, timeout=15)
        self.srv.on_before_complete_mpu = lambda key: barrier.wait() if key == dmg_key else None

        outcomes: list[tuple[str, dict | None, Exception | None]] = []

        def worker(name: str, bundle: tuple[Path, Path, Path, Path]) -> None:
            dmg, sha, meta, appcast = bundle
            try:
                res = publish_r2.publish_release(
                    client=self._client(),
                    bucket="violet-downloads",
                    key_prefix="mac",
                    public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
                    dmg_path=dmg,
                    sha_path=sha,
                    meta_path=meta,
                    appcast_path=appcast,
                    sign_update=self.sign_update,
                    ed_key_file=self.priv_key,
                    part_size=100_000,
                    max_workers=2,
                )
                outcomes.append((name, res, None))
            except Exception as exc:
                outcomes.append((name, None, exc))

        t1 = threading.Thread(target=worker, args=("A", rel_a))
        t2 = threading.Thread(target=worker, args=("B", rel_b))
        t1.start()
        t2.start()
        t1.join(timeout=20)
        t2.join(timeout=20)

        winners = [o for o in outcomes if o[2] is None]
        losers = [o for o in outcomes if o[2] is not None]
        self.assertEqual(len(winners), 1, outcomes)
        self.assertEqual(len(losers), 1, outcomes)
        self.assertIsInstance(losers[0][2], publish_r2.ArtifactExistsError)
        self.assertIn(("CONFLICT_MPU", dmg_key), self.srv.events)
        self.assertIn(("ABORT_MPU", dmg_key), self.srv.events)

        winner_bundle = rel_a if winners[0][0] == "A" else rel_b
        self.assertEqual(self.srv.objects[dmg_key], winner_bundle[0].read_bytes())
        self.assertEqual(
            json.loads(self.srv.objects[latest_key])["sha256"],
            hashlib.sha256(winner_bundle[0].read_bytes()).hexdigest(),
        )

    def test_partial_retry_skips_identical_artifacts_and_finishes_pointers(self) -> None:
        dmg, sha, meta, appcast = self._make_mac_release("partial", size=260_000)
        dmg_key = "violet-downloads/mac/Violet-Agent-1.3.0-macos-arm64.dmg"
        sha_key = f"{dmg_key}.sha256"
        rel_key = "violet-downloads/mac/releases/1.3.0/Violet-Agent-1.3.0-macos-arm64.dmg.json"
        latest_key = "violet-downloads/mac/latest.json"
        appcast_key = "violet-downloads/mac/appcast.xml"

        # Pre-seed DMG and .sha256 as if a previous run died before rel_key / latest.json / appcast.xml
        self.srv.objects[dmg_key] = dmg.read_bytes()
        self.srv.headers[dmg_key] = {"x-amz-meta-violet-sha256": hashlib.sha256(dmg.read_bytes()).hexdigest()}
        self.srv.objects[sha_key] = sha.read_bytes()
        self.srv.headers[sha_key] = {}

        summary = publish_r2.publish_release(
            client=self._client(),
            bucket="violet-downloads",
            key_prefix="mac",
            public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
            dmg_path=dmg,
            sha_path=sha,
            meta_path=meta,
            appcast_path=appcast,
            sign_update=self.sign_update,
            ed_key_file=self.priv_key,
            part_size=100_000,
        )
        self.assertEqual(summary["artifact_actions"], {
            "dmg": "already_present",
            "sha256": "already_present",
            "release_metadata": "uploaded",
        })
        self.assertNotIn(("INIT_MPU", dmg_key), self.srv.events)
        self.assertNotIn(("PUT", sha_key), self.srv.events)
        self.assertIn(("PUT", rel_key), self.srv.events)
        self.assertIn(latest_key, self.srv.objects)
        self.assertIn(appcast_key, self.srv.objects)

    def test_preserves_intentional_channel_pointer_updates_stable_and_beta(self) -> None:
        stable = self._make_mac_release("stable", version="1.3.0", build="8", seed=b"STABLE_8_", size=120_000)
        beta9 = self._make_mac_release("beta9", version="1.3.1", build="9", seed=b"BETA_9___", size=120_000, channel="beta")
        beta10 = self._make_mac_release("beta10", version="1.3.1", build="10", seed=b"BETA_10__", size=120_000, channel="beta")

        for bundle in (stable, beta9, beta10):
            dmg, sha, meta, appcast = bundle
            publish_r2.publish_release(
                client=self._client(),
                bucket="violet-downloads",
                key_prefix="mac",
                public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
                dmg_path=dmg,
                sha_path=sha,
                meta_path=meta,
                appcast_path=appcast,
                sign_update=self.sign_update,
                ed_key_file=self.priv_key,
                part_size=100_000,
            )

        self.assertEqual(json.loads(self.srv.objects["violet-downloads/mac/beta/latest.json"])["build"], "10")
        items = ET.fromstring(self.srv.objects["violet-downloads/mac/appcast.xml"]).findall("./channel/item")
        self.assertEqual([i.findtext(publish_r2.VERSION) for i in items], ["8", "10"])

        # Intentional stable channel pointer refresh with identical stable artifacts succeeds without overwriting them
        dmg, sha, meta, appcast = stable
        res = publish_r2.publish_release(
            client=self._client(),
            bucket="violet-downloads",
            key_prefix="mac",
            public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
            dmg_path=dmg,
            sha_path=sha,
            meta_path=meta,
            appcast_path=appcast,
            sign_update=self.sign_update,
            ed_key_file=self.priv_key,
            part_size=100_000,
        )
        self.assertEqual(res["artifact_actions"], {
            "dmg": "already_present",
            "sha256": "already_present",
            "release_metadata": "already_present",
        })

    def test_backend_errors_fail_closed(self) -> None:
        dmg, sha, meta, appcast = self._make_mac_release("err", size=120_000)
        dmg_key = "violet-downloads/mac/Violet-Agent-1.3.0-macos-arm64.dmg"
        for status in (307, 403, 500):
            with self.subTest(head_status=status):
                self.srv.head_error_status[dmg_key] = status
                with self.assertRaises(publish_r2.BackendVerificationError):
                    publish_r2.publish_release(
                        client=self._client(),
                        bucket="violet-downloads",
                        key_prefix="mac",
                        public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
                        dmg_path=dmg,
                        sha_path=sha,
                        meta_path=meta,
                        appcast_path=appcast,
                        sign_update=self.sign_update,
                        ed_key_file=self.priv_key,
                        part_size=100_000,
                    )
                self.assertEqual(self.srv.objects, {})
                self.srv.head_error_status.pop(dmg_key)

    def test_multipart_commit_then_503_recovers_via_no_such_upload_verification(self) -> None:
        dmg, sha, meta, appcast = self._make_mac_release("mpu503", size=260_000)
        dmg_key = "violet-downloads/mac/Violet-Agent-1.3.0-macos-arm64.dmg"
        self.srv.complete_mpu_commit_then_503_once.add(dmg_key)

        summary = publish_r2.publish_release(
            client=self._client(),
            bucket="violet-downloads",
            key_prefix="mac",
            public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
            dmg_path=dmg,
            sha_path=sha,
            meta_path=meta,
            appcast_path=appcast,
            sign_update=self.sign_update,
            ed_key_file=self.priv_key,
            part_size=100_000,
            max_workers=2,
        )
        self.assertIn(("COMPLETE_MPU_COMMIT_THEN_503", dmg_key), self.srv.events)
        self.assertIn(("NO_SUCH_UPLOAD", dmg_key), self.srv.events)
        self.assertEqual(summary["artifact_actions"]["dmg"], "already_present")
        self.assertEqual(self.srv.objects[dmg_key], dmg.read_bytes())
        self.assertEqual(self.srv.sigv4_invalid, [])

    def test_multipart_8_way_concurrent_storm_exactly_one_winner(self) -> None:
        bundles = [
            self._make_mac_release(f"storm-{i}", seed=f"STORM_WRITER_{i:02d}_".encode(), size=220_000)
            for i in range(8)
        ]
        dmg_key = "violet-downloads/mac/Violet-Agent-1.3.0-macos-arm64.dmg"
        latest_key = "violet-downloads/mac/latest.json"
        barrier = threading.Barrier(8, timeout=20)
        self.srv.on_before_complete_mpu = lambda key: barrier.wait() if key == dmg_key else None

        outcomes: list[tuple[int, dict | None, Exception | None]] = []
        lock = threading.Lock()

        def worker(idx: int, bundle: tuple[Path, Path, Path, Path]) -> None:
            dmg, sha, meta, appcast = bundle
            try:
                res = publish_r2.publish_release(
                    client=self._client(),
                    bucket="violet-downloads",
                    key_prefix="mac",
                    public_base_url=publish_r2.DEFAULT_PUBLIC_BASE,
                    dmg_path=dmg,
                    sha_path=sha,
                    meta_path=meta,
                    appcast_path=appcast,
                    sign_update=self.sign_update,
                    ed_key_file=self.priv_key,
                    part_size=100_000,
                    max_workers=2,
                )
                with lock:
                    outcomes.append((idx, res, None))
            except Exception as exc:
                with lock:
                    outcomes.append((idx, None, exc))

        threads = [threading.Thread(target=worker, args=(i, b)) for i, b in enumerate(bundles)]
        for t in threads:
            t.start()
        for t in threads:
            t.join(timeout=30)

        winners = [o for o in outcomes if o[2] is None]
        losers = [o for o in outcomes if o[2] is not None]
        self.assertEqual(len(winners), 1, outcomes)
        self.assertEqual(len(losers), 7, outcomes)
        for _, _, exc in losers:
            self.assertIsInstance(exc, publish_r2.ArtifactExistsError)
        self.assertEqual(self.srv.events.count(("CONFLICT_MPU", dmg_key)), 7)
        self.assertEqual(self.srv.events.count(("ABORT_MPU", dmg_key)), 7)
        self.assertEqual(self.srv.sigv4_invalid, [])

        win_idx = winners[0][0]
        win_bytes = bundles[win_idx][0].read_bytes()
        self.assertEqual(self.srv.objects[dmg_key], win_bytes)
        self.assertEqual(json.loads(self.srv.objects[latest_key])["sha256"], hashlib.sha256(win_bytes).hexdigest())


if __name__ == "__main__":
    unittest.main()
