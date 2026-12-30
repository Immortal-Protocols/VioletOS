#!/usr/bin/env python3
"""Shared S3-compatible Cloudflare R2 client and immutable artifact overwrite guard.

Protects versioned release artifacts (e.g. `.vota` bundles, `.dmg`, `.sha256`,
`releases/<ver>/*.json`) against accidental or concurrent replacement while
preserving intentional updates to mutable channel pointers (`feed.json`,
`latest.json`, `appcast.xml`).

Overwrite-protection invariants:
  1. Fail closed on backend/transport errors during existence checks (`HEAD`)
     and content verification (`GET`). Only an explicit HTTP 404 is treated as
     "object absent".
  2. Use server-side conditional writes (`If-None-Match: *`) on both single-part
     `PutObject` and `CompleteMultipartUpload` so concurrent publishers racing
     on the same versioned key cannot silently overwrite each other.
  3. On preflight hit (`200`) or conditional-write conflict (`412`/`409`),
     cryptographically verify the existing remote object's byte length and
     SHA-256 digest via streaming `GET`:
       - If byte-for-byte identical: treat as an idempotent partial retry or
         intentional channel-pointer refresh without overwriting the artifact.
       - If different: raise `ArtifactExistsError` and never touch channel
         pointers.
       - If verification fails: raise `BackendVerificationError` (fail closed).
"""
from __future__ import annotations

import concurrent.futures
import datetime
import hashlib
import hmac
import http.client
import time
import urllib.parse
import xml.etree.ElementTree as ET
from pathlib import Path

IMMUTABLE_CACHE_CONTROL = "public, max-age=31536000, immutable"
FEED_CACHE_CONTROL = "no-cache, max-age=60"
SHA256_META_HEADER = "x-amz-meta-violet-sha256"
CONFLICT_STATUSES = frozenset({409, 412})


class S3RequestError(RuntimeError):
    """Structured HTTP error returned by an S3-compatible backend."""

    def __init__(
        self,
        *,
        status: int,
        method: str,
        path: str,
        body: bytes = b"",
        headers: dict[str, str] | None = None,
    ) -> None:
        self.status = status
        self.method = method
        self.path = path
        self.body = body
        self.headers = dict(headers or {})
        super().__init__(f"S3 {method} {path} failed HTTP {status}: {body[:400]!r}")


class ArtifactExistsError(RuntimeError):
    """Raised when a versioned artifact already exists with different content."""

    def __init__(
        self,
        *,
        bucket: str,
        key: str,
        expected_size: int,
        expected_sha256: str,
        actual_size: int | None = None,
        actual_sha256: str | None = None,
        reason: str = "",
    ) -> None:
        self.bucket = bucket
        self.key = key
        self.expected_size = expected_size
        self.expected_sha256 = expected_sha256
        self.actual_size = actual_size
        self.actual_sha256 = actual_sha256
        detail = f" ({reason})" if reason else ""
        super().__init__(
            f"Refusing to overwrite already published versioned artifact {bucket}/{key}{detail}: "
            f"existing size={actual_size} sha256={actual_sha256}, "
            f"candidate size={expected_size} sha256={expected_sha256}. "
            "Publish a new version instead of replacing an existing versioned artifact."
        )


class BackendVerificationError(RuntimeError):
    """Raised when existence or digest verification cannot be completed safely."""


def _hmac_sha256(key: bytes, msg: str) -> bytes:
    return hmac.new(key, msg.encode("utf-8"), hashlib.sha256).digest()


def _sigv4_headers(
    *,
    method: str,
    host: str,
    canonical_uri: str,
    canonical_query: str,
    payload_sha256: str,
    access_key: str,
    secret_key: str,
    region: str = "auto",
    service: str = "s3",
    extra_headers: dict[str, str] | None = None,
    session_token: str | None = None,
    now: datetime.datetime | None = None,
) -> dict[str, str]:
    dt = now or datetime.datetime.now(datetime.timezone.utc)
    amz_date = dt.strftime("%Y%m%dT%H%M%SZ")
    date_stamp = dt.strftime("%Y%m%d")

    headers_lower: dict[str, str] = {
        "host": host,
        "x-amz-content-sha256": payload_sha256,
        "x-amz-date": amz_date,
    }
    if session_token:
        headers_lower["x-amz-security-token"] = session_token
    if extra_headers:
        for k, v in extra_headers.items():
            headers_lower[k.lower()] = str(v).strip()

    signed_keys = sorted(headers_lower.keys())
    canonical_headers = "".join(f"{k}:{headers_lower[k]}\n" for k in signed_keys)
    signed_headers = ";".join(signed_keys)
    canonical_request = "\n".join(
        [
            method,
            canonical_uri,
            canonical_query,
            canonical_headers,
            signed_headers,
            payload_sha256,
        ]
    )
    credential_scope = f"{date_stamp}/{region}/{service}/aws4_request"
    string_to_sign = "\n".join(
        [
            "AWS4-HMAC-SHA256",
            amz_date,
            credential_scope,
            hashlib.sha256(canonical_request.encode("utf-8")).hexdigest(),
        ]
    )
    k_date = _hmac_sha256(b"AWS4" + secret_key.encode("utf-8"), date_stamp)
    k_region = _hmac_sha256(k_date, region)
    k_service = _hmac_sha256(k_region, service)
    k_signing = _hmac_sha256(k_service, "aws4_request")
    signature = hmac.new(k_signing, string_to_sign.encode("utf-8"), hashlib.sha256).hexdigest()

    auth = (
        f"AWS4-HMAC-SHA256 Credential={access_key}/{credential_scope}, "
        f"SignedHeaders={signed_headers}, Signature={signature}"
    )
    out = dict(extra_headers or {})
    out["Host"] = host
    out["x-amz-date"] = amz_date
    out["x-amz-content-sha256"] = payload_sha256
    if session_token:
        out["x-amz-security-token"] = session_token
    out["Authorization"] = auth
    return out


class S3Client:
    """Minimal pure-Python AWS SigV4 S3 client with conditional write support."""

    def __init__(
        self,
        *,
        endpoint_url: str,
        access_key: str,
        secret_key: str,
        session_token: str | None = None,
        region: str = "auto",
        timeout: int = 120,
    ) -> None:
        parsed = urllib.parse.urlsplit(endpoint_url)
        if parsed.scheme not in ("http", "https") or not parsed.netloc:
            raise ValueError(f"Invalid S3 endpoint URL: {endpoint_url!r}")
        self.scheme = parsed.scheme
        self.netloc = parsed.netloc
        self.base_path = parsed.path.rstrip("/")
        self.access_key = access_key
        self.secret_key = secret_key
        self.session_token = session_token
        self.region = region
        self.timeout = timeout

    def _connect(self) -> http.client.HTTPConnection:
        if self.scheme == "https":
            return http.client.HTTPSConnection(self.netloc, timeout=self.timeout)
        return http.client.HTTPConnection(self.netloc, timeout=self.timeout)

    def _canonical_target(
        self,
        bucket: str,
        key: str,
        query: dict[str, str] | None = None,
    ) -> tuple[str, str, str]:
        encoded_key = urllib.parse.quote(key.lstrip("/"), safe="/-_.~")
        canonical_uri = f"{self.base_path}/{bucket}/{encoded_key}"
        q_items = sorted(
            (urllib.parse.quote(k, safe="-_.~"), urllib.parse.quote(v, safe="-_.~"))
            for k, v in (query or {}).items()
        )
        canonical_query = "&".join(f"{k}={v}" if v != "" else f"{k}=" for k, v in q_items)
        req_path = canonical_uri + (f"?{canonical_query}" if canonical_query else "")
        return canonical_uri, canonical_query, req_path

    def request(
        self,
        method: str,
        bucket: str,
        key: str,
        *,
        query: dict[str, str] | None = None,
        body: bytes = b"",
        extra_headers: dict[str, str] | None = None,
        retries: int = 3,
    ) -> tuple[int, dict[str, str], bytes]:
        canonical_uri, canonical_query, req_path = self._canonical_target(bucket, key, query)
        payload_sha = hashlib.sha256(body).hexdigest()
        delay = 0.3
        last_exc: Exception | None = None
        for attempt in range(retries):
            headers = _sigv4_headers(
                method=method,
                host=self.netloc,
                canonical_uri=canonical_uri,
                canonical_query=canonical_query,
                payload_sha256=payload_sha,
                access_key=self.access_key,
                secret_key=self.secret_key,
                region=self.region,
                extra_headers=extra_headers,
                session_token=self.session_token,
            )
            if body or method in ("PUT", "POST"):
                headers["Content-Length"] = str(len(body))
            conn = self._connect()
            try:
                conn.request(method, req_path, body=body if body else None, headers=headers)
                resp = conn.getresponse()
                resp_body = resp.read()
                resp_headers = {k.lower(): v for k, v in resp.getheaders()}
                if resp.status >= 500 and attempt + 1 < retries:
                    time.sleep(delay)
                    delay *= 2
                    continue
                if resp.status < 200 or resp.status >= 300:
                    raise S3RequestError(
                        status=resp.status,
                        method=method,
                        path=req_path,
                        body=resp_body,
                        headers=resp_headers,
                    )
                return resp.status, resp_headers, resp_body
            except (OSError, http.client.HTTPException) as exc:
                last_exc = exc
                if attempt + 1 >= retries:
                    raise
                time.sleep(delay)
                delay *= 2
            finally:
                conn.close()
        raise RuntimeError(f"S3 {method} {req_path} failed: {last_exc}")

    def put_bytes(
        self,
        bucket: str,
        key: str,
        data: bytes,
        *,
        content_type: str,
        cache_control: str,
        extra_headers: dict[str, str] | None = None,
        if_none_match: str | None = None,
    ) -> dict[str, str]:
        headers = {
            "Content-Type": content_type,
            "Cache-Control": cache_control,
            **(extra_headers or {}),
        }
        if if_none_match is not None:
            headers["If-None-Match"] = if_none_match
        _, hdrs, _ = self.request("PUT", bucket, key, body=data, extra_headers=headers)
        return hdrs

    def head_object(self, bucket: str, key: str) -> dict[str, str]:
        _, hdrs, _ = self.request("HEAD", bucket, key)
        return hdrs

    def head_object_or_none(self, bucket: str, key: str) -> dict[str, str] | None:
        """Return object headers if present, None ONLY on HTTP 404; fail closed on all other errors."""
        try:
            return self.head_object(bucket, key)
        except S3RequestError as exc:
            if exc.status == 404:
                return None
            raise BackendVerificationError(
                f"Existence check failed for {bucket}/{key}: {exc}"
            ) from exc
        except (OSError, http.client.HTTPException, RuntimeError) as exc:
            raise BackendVerificationError(
                f"Existence check failed for {bucket}/{key}: {exc}"
            ) from exc

    def get_object(self, bucket: str, key: str, *, byte_range: str | None = None) -> bytes:
        extra = {"Range": byte_range} if byte_range else None
        _, _, data = self.request("GET", bucket, key, extra_headers=extra)
        return data

    def get_object_sha256(
        self,
        bucket: str,
        key: str,
        *,
        chunk_size: int = 1 << 20,
        retries: int = 3,
    ) -> tuple[int, str, dict[str, str]]:
        """Stream-download an object and return (size_bytes, sha256_hex, headers). Fail closed."""
        canonical_uri, canonical_query, req_path = self._canonical_target(bucket, key)
        payload_sha = hashlib.sha256(b"").hexdigest()
        delay = 0.3
        last_exc: Exception | None = None
        for attempt in range(retries):
            headers = _sigv4_headers(
                method="GET",
                host=self.netloc,
                canonical_uri=canonical_uri,
                canonical_query=canonical_query,
                payload_sha256=payload_sha,
                access_key=self.access_key,
                secret_key=self.secret_key,
                region=self.region,
                session_token=self.session_token,
            )
            conn = self._connect()
            try:
                conn.request("GET", req_path, headers=headers)
                resp = conn.getresponse()
                resp_headers = {k.lower(): v for k, v in resp.getheaders()}
                if resp.status >= 500 and attempt + 1 < retries:
                    resp.read()
                    time.sleep(delay)
                    delay *= 2
                    continue
                if resp.status < 200 or resp.status >= 300:
                    resp_body = resp.read(4096)
                    raise S3RequestError(
                        status=resp.status,
                        method="GET",
                        path=req_path,
                        body=resp_body,
                        headers=resp_headers,
                    )
                digest = hashlib.sha256()
                total = 0
                while True:
                    chunk = resp.read(chunk_size)
                    if not chunk:
                        break
                    digest.update(chunk)
                    total += len(chunk)
                declared = resp_headers.get("content-length")
                if declared is not None:
                    try:
                        expected_len = int(declared)
                    except ValueError as exc:
                        raise BackendVerificationError(
                            f"Invalid Content-Length {declared!r} for {bucket}/{key}"
                        ) from exc
                    if total != expected_len:
                        raise BackendVerificationError(
                            f"Truncated GET response for {bucket}/{key}: read {total} != Content-Length {expected_len}"
                        )
                return total, digest.hexdigest(), resp_headers
            except (OSError, http.client.HTTPException) as exc:
                last_exc = exc
                if attempt + 1 >= retries:
                    raise BackendVerificationError(
                        f"GET verification failed for {bucket}/{key}: {exc}"
                    ) from exc
                time.sleep(delay)
                delay *= 2
            finally:
                conn.close()
        raise BackendVerificationError(f"GET verification failed for {bucket}/{key}: {last_exc}")

    def put_file_multipart(
        self,
        bucket: str,
        key: str,
        path: Path,
        *,
        content_type: str,
        cache_control: str,
        part_size: int = 16 << 20,
        max_workers: int = 8,
        extra_headers: dict[str, str] | None = None,
        if_none_match: str | None = None,
    ) -> str:
        size = path.stat().st_size
        if size <= part_size:
            hdrs = self.put_bytes(
                bucket,
                key,
                path.read_bytes(),
                content_type=content_type,
                cache_control=cache_control,
                extra_headers=extra_headers,
                if_none_match=if_none_match,
            )
            return hdrs.get("etag", "")

        init_headers = {
            "Content-Type": content_type,
            "Cache-Control": cache_control,
            **(extra_headers or {}),
        }
        _, _, init_xml = self.request(
            "POST",
            bucket,
            key,
            query={"uploads": ""},
            extra_headers=init_headers,
        )
        root = ET.fromstring(init_xml)
        upload_id = next((el.text for el in root.iter() if el.tag.endswith("UploadId") and el.text), None)
        if not upload_id:
            raise RuntimeError(f"Missing UploadId in CreateMultipartUpload response: {init_xml!r}")

        total_parts = (size + part_size - 1) // part_size
        part_specs = [(idx + 1, idx * part_size, min(part_size, size - idx * part_size)) for idx in range(total_parts)]

        def _upload_part(spec: tuple[int, int, int]) -> tuple[int, str]:
            part_no, offset, length = spec
            with path.open("rb") as fh:
                fh.seek(offset)
                chunk = fh.read(length)
            _, hdrs, _ = self.request(
                "PUT",
                bucket,
                key,
                query={"partNumber": str(part_no), "uploadId": upload_id},
                body=chunk,
            )
            etag = hdrs.get("etag")
            if not etag:
                raise RuntimeError(f"Missing ETag for part {part_no}")
            return part_no, etag

        try:
            with concurrent.futures.ThreadPoolExecutor(max_workers=min(max_workers, len(part_specs))) as pool:
                completed = sorted(pool.map(_upload_part, part_specs), key=lambda x: x[0])
            xml_parts = ["<CompleteMultipartUpload>"]
            for pno, etag in completed:
                clean_etag = etag.strip('"')
                xml_parts.append(f'<Part><PartNumber>{pno}</PartNumber><ETag>"{clean_etag}"</ETag></Part>')
            xml_parts.append("</CompleteMultipartUpload>")
            complete_body = "".join(xml_parts).encode("utf-8")
            complete_headers = {"Content-Type": "application/xml"}
            if if_none_match is not None:
                complete_headers["If-None-Match"] = if_none_match
            _, _, comp_xml = self.request(
                "POST",
                bucket,
                key,
                query={"uploadId": upload_id},
                body=complete_body,
                extra_headers=complete_headers,
            )
            comp_root = ET.fromstring(comp_xml)
            final_etag = next((el.text for el in comp_root.iter() if el.tag.endswith("ETag") and el.text), "")
            return final_etag
        except BaseException:
            try:
                self.request("DELETE", bucket, key, query={"uploadId": upload_id}, retries=1)
            except Exception:
                pass
            raise


def verify_existing_artifact(
    client: S3Client,
    bucket: str,
    key: str,
    *,
    expected_size: int,
    expected_sha256: str,
    head_headers: dict[str, str] | None = None,
) -> dict[str, str]:
    """Verify an existing remote object is byte-for-byte identical to the candidate.

    Returns the object's headers if identical. Raises ArtifactExistsError if size
    or SHA-256 differs, or BackendVerificationError if verification fails.
    """
    hdrs = head_headers
    if hdrs is None:
        try:
            hdrs = client.head_object(bucket, key)
        except (S3RequestError, OSError, http.client.HTTPException, RuntimeError) as exc:
            raise BackendVerificationError(
                f"Cannot verify existing artifact {bucket}/{key}: {exc}"
            ) from exc

    declared_len = hdrs.get("content-length")
    if declared_len is not None:
        try:
            actual_len = int(declared_len)
        except ValueError as exc:
            raise BackendVerificationError(
                f"Invalid Content-Length {declared_len!r} on HEAD {bucket}/{key}"
            ) from exc
        if actual_len != expected_size:
            raise ArtifactExistsError(
                bucket=bucket,
                key=key,
                expected_size=expected_size,
                expected_sha256=expected_sha256,
                actual_size=actual_len,
                actual_sha256=hdrs.get(SHA256_META_HEADER),
                reason="size mismatch",
            )

    declared_sha = hdrs.get(SHA256_META_HEADER)
    if declared_sha is not None and declared_sha.lower() != expected_sha256.lower():
        raise ArtifactExistsError(
            bucket=bucket,
            key=key,
            expected_size=expected_size,
            expected_sha256=expected_sha256,
            actual_size=int(declared_len) if declared_len is not None else None,
            actual_sha256=declared_sha,
            reason="metadata digest mismatch",
        )

    try:
        actual_size, actual_sha, get_hdrs = client.get_object_sha256(bucket, key)
    except BackendVerificationError:
        raise
    except (S3RequestError, OSError, http.client.HTTPException, RuntimeError) as exc:
        raise BackendVerificationError(
            f"Cannot verify content digest of existing artifact {bucket}/{key}: {exc}"
        ) from exc

    if actual_size != expected_size or actual_sha != expected_sha256:
        raise ArtifactExistsError(
            bucket=bucket,
            key=key,
            expected_size=expected_size,
            expected_sha256=expected_sha256,
            actual_size=actual_size,
            actual_sha256=actual_sha,
            reason="content digest mismatch",
        )

    merged = dict(hdrs)
    if "etag" in get_hdrs and "etag" not in merged:
        merged["etag"] = get_hdrs["etag"]
    return merged


def preflight_immutable_artifact(
    client: S3Client,
    bucket: str,
    key: str,
    *,
    expected_size: int,
    expected_sha256: str,
) -> tuple[bool, dict[str, str] | None]:
    """Check whether an immutable versioned artifact already exists in the bucket.

    Returns (False, None) when absent (HTTP 404).
    Returns (True, headers) when already present with byte-identical content.
    Raises ArtifactExistsError when already present with different content.
    Raises BackendVerificationError on any backend/transport error.
    """
    hdrs = client.head_object_or_none(bucket, key)
    if hdrs is None:
        return False, None
    verified = verify_existing_artifact(
        client,
        bucket,
        key,
        expected_size=expected_size,
        expected_sha256=expected_sha256,
        head_headers=hdrs,
    )
    return True, verified


def put_immutable_bytes(
    client: S3Client,
    bucket: str,
    key: str,
    data: bytes,
    *,
    content_type: str,
    cache_control: str = IMMUTABLE_CACHE_CONTROL,
    expected_sha256: str | None = None,
    already_verified_headers: dict[str, str] | None = None,
    skip_preflight: bool = False,
) -> tuple[str, dict[str, str]]:
    """Upload immutable bytes without ever overwriting an existing different object.

    Returns ("uploaded", headers) or ("already_present", headers).
    """
    expected_size = len(data)
    sha256_hex = expected_sha256 or hashlib.sha256(data).hexdigest()

    if already_verified_headers is not None:
        return "already_present", already_verified_headers

    if not skip_preflight:
        exists, verified_hdrs = preflight_immutable_artifact(
            client,
            bucket,
            key,
            expected_size=expected_size,
            expected_sha256=sha256_hex,
        )
        if exists and verified_hdrs is not None:
            return "already_present", verified_hdrs

    try:
        hdrs = client.put_bytes(
            bucket,
            key,
            data,
            content_type=content_type,
            cache_control=cache_control,
            extra_headers={SHA256_META_HEADER: sha256_hex},
            if_none_match="*",
        )
        return "uploaded", hdrs
    except S3RequestError as exc:
        if exc.status not in CONFLICT_STATUSES:
            raise
        verified_hdrs = verify_existing_artifact(
            client,
            bucket,
            key,
            expected_size=expected_size,
            expected_sha256=sha256_hex,
        )
        return "already_present", verified_hdrs


def put_immutable_file_multipart(
    client: S3Client,
    bucket: str,
    key: str,
    path: Path,
    *,
    expected_sha256: str,
    content_type: str,
    cache_control: str = IMMUTABLE_CACHE_CONTROL,
    part_size: int = 16 << 20,
    max_workers: int = 8,
    already_verified_headers: dict[str, str] | None = None,
    skip_preflight: bool = False,
) -> tuple[str, str]:
    """Upload an immutable file via conditional single-part or multipart upload.

    Returns ("uploaded", etag) or ("already_present", etag).
    """
    expected_size = path.stat().st_size

    if already_verified_headers is not None:
        return "already_present", already_verified_headers.get("etag", "")

    if not skip_preflight:
        exists, verified_hdrs = preflight_immutable_artifact(
            client,
            bucket,
            key,
            expected_size=expected_size,
            expected_sha256=expected_sha256,
        )
        if exists and verified_hdrs is not None:
            return "already_present", verified_hdrs.get("etag", "")

    try:
        etag = client.put_file_multipart(
            bucket,
            key,
            path,
            content_type=content_type,
            cache_control=cache_control,
            part_size=part_size,
            max_workers=max_workers,
            extra_headers={SHA256_META_HEADER: expected_sha256},
            if_none_match="*",
        )
        return "uploaded", etag
    except S3RequestError as exc:
        # Handle 412/409 conditional conflict, AND 404 NoSuchUpload on CompleteMultipartUpload
        # (which happens if attempt 1 committed before a 5xx/disconnect and attempt 2 retried).
        is_no_such_upload = (
            exc.status == 404
            and exc.method == "POST"
            and "uploadId=" in exc.path
            and b"NoSuchUpload" in exc.body
        )
        if exc.status not in CONFLICT_STATUSES and not is_no_such_upload:
            raise
        verified_hdrs = verify_existing_artifact(
            client,
            bucket,
            key,
            expected_size=expected_size,
            expected_sha256=expected_sha256,
        )
        return "already_present", verified_hdrs.get("etag", "")
