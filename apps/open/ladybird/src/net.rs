#![allow(dead_code)]
//! Hardened, lightweight HTTP/HTTPS networking for Ladybird:
//! - Strict response size caps by resource kind (4 MiB HTML, 512 KiB CSS, 4 MiB Image)
//! - Bounded header count/size & line length, CRLF/control-char rejection
//! - Socket connect/read/write timeouts and bounded plain-HTTP keep-alive pool
//! - Gzip compression with bomb-safe decompressed output caps on both HTTP and HTTPS
//! - HTTPS stays HTTPS: no quiet retry over HTTP, and no redirect from HTTPS to HTTP
//! - Redirect security: scheme allowlist, private/local address block on HTTP and HTTPS
//! - Privacy shield (ad/tracker subresource blocker, no cross-origin Referer, tracking param strip)
//! - Bounded 6 MiB LRU cache, cancellation tokens, and parallel subresource fetching
#[path = "cache.rs"]
pub mod cache;
#[path = "privacy.rs"]
pub mod privacy;

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::pace::Pace;
use crate::url::{self, Url};

pub const MAX_HTML_BYTES: usize = 4 << 20; // 4 MiB
pub const MAX_SHEET_BYTES: usize = 512 << 10; // 512 KiB
pub const MAX_IMAGE_BYTES: usize = 4 << 20; // 4 MiB
pub const MAX_RANGE_CHUNK_BYTES: usize = 1 << 20; // 1 MiB per media range request

const MAX_HEADERS: usize = 128;
const MAX_HEADER_LINE: usize = 8 << 10; // 8 KiB
const MAX_HEADER_BYTES: usize = 64 << 10; // 64 KiB
const MAX_REDIRECTS: usize = 8;
const MAX_RANGE_REDIRECTS: usize = 5;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// Keep plain-HTTP pool tiny so we stay well within VioletOS's ~5-socket app budget.
const HTTP_POOL_MAX: usize = 2;
const HTTP_POOL_IDLE_TTL: Duration = Duration::from_secs(15);
const MAX_PARALLEL_SUBRESOURCES: usize = 3;

/// How the errors for refused redirects begin; what was refused follows. The error
/// page explains them (`main.rs`, `explain_failure`).
pub const UNSAFE_REDIRECT: &str = "blocked redirect from HTTPS to";
pub const PRIVATE_ADDRESS: &str = "blocked redirect to private address";

const USER_AGENT: &str = "Mozilla/5.0 (VioletOS; Mobile) Ladybird/1.0 Mobile";
const ACCEPT_HTML: &str = "text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.5";
const ACCEPT_CSS: &str = "text/css,*/*;q=0.1";
const ACCEPT_IMAGE: &str = "image/png,image/jpeg,image/gif,image/bmp,*/*;q=0.5";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecurityState {
    SecureHttps,
    InsecureHttp,
    Internal,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Html,
    Stylesheet,
    Image,
}

impl ResourceKind {
    pub const fn max_bytes(self) -> usize {
        match self {
            ResourceKind::Html => MAX_HTML_BYTES,
            ResourceKind::Stylesheet => MAX_SHEET_BYTES,
            ResourceKind::Image => MAX_IMAGE_BYTES,
        }
    }

    pub const fn accept(self) -> &'static str {
        match self {
            ResourceKind::Html => ACCEPT_HTML,
            ResourceKind::Stylesheet => ACCEPT_CSS,
            ResourceKind::Image => ACCEPT_IMAGE,
        }
    }

    const fn is_subresource(self) -> bool {
        !matches!(self, ResourceKind::Html)
    }
}

#[derive(Clone, Debug)]
pub struct Page {
    /// Where the page came from, after redirects.
    pub url: Url,
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct LoadedPage {
    pub page: Page,
    pub security: SecurityState,
    pub from_cache: bool,
    pub stripped_params: usize,
}

#[derive(Clone, Debug)]
pub struct SubresourceItem {
    pub url: Url,
    pub page: Option<Page>,
    pub from_cache: bool,
    pub blocked: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SubresourceBatch {
    pub items: Vec<SubresourceItem>,
    pub blocked_count: u32,
    pub cache_hits: u32,
    pub cancelled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedStream {
    pub url: Url,
    pub user_agent: String,
    pub width: u32,
    pub height: u32,
    pub content_length: Option<u64>,
    pub mime: String,
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

struct PooledConn {
    authority: String,
    conn: BufReader<TcpStream>,
    stored_at: Instant,
}

fn http_pool() -> &'static Mutex<Vec<PooledConn>> {
    static POOL: OnceLock<Mutex<Vec<PooledConn>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(Vec::new()))
}

fn take_pooled_http(authority: &str) -> Option<BufReader<TcpStream>> {
    let mut pool = http_pool().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    pool.retain(|entry| now.duration_since(entry.stored_at) < HTTP_POOL_IDLE_TTL);
    let idx = pool.iter().position(|e| e.authority == authority)?;
    Some(pool.remove(idx).conn)
}

fn return_pooled_http(authority: String, conn: BufReader<TcpStream>) {
    let mut pool = http_pool().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    pool.retain(|entry| now.duration_since(entry.stored_at) < HTTP_POOL_IDLE_TTL);
    if pool.len() >= HTTP_POOL_MAX {
        pool.remove(0);
    }
    pool.push(PooledConn {
        authority,
        conn,
        stored_at: now,
    });
}

pub fn blocked_count() -> u64 {
    privacy::blocked_count()
}

pub fn is_blocked_subresource(url: &Url) -> bool {
    privacy::is_blocked_subresource(url)
}

pub fn clear_cache() {
    cache::clear();
    http_pool().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn cache_bytes() -> usize {
    cache::bytes()
}

static PACE: Mutex<Pace> = Mutex::new(Pace::new());
static IN_FRONT: Condvar = Condvar::new();

/// Another app is in front (or no longer is): `pace.rs`.
pub fn set_behind(behind: bool) {
    PACE.lock().unwrap_or_else(|e| e.into_inner()).set_behind(behind);
    IN_FRONT.notify_all();
}

/// Before a connection that may be new: waits while Ladybird is behind
/// another app and has opened its share.
fn pace() {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let mut pace = PACE.lock().unwrap_or_else(|e| e.into_inner());
    while let Some(ms) = pace.take(start.elapsed().as_millis() as u64) {
        pace = IN_FRONT.wait_timeout(pace, Duration::from_millis(ms)).unwrap_or_else(|e| e.into_inner()).0;
    }
}

fn is_cancelled(cancel: Option<&Arc<AtomicU64>>, generation: u64) -> bool {
    cancel.is_some_and(|c| c.load(Ordering::Relaxed) != generation)
}

fn cancelled_err() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "request cancelled")
}

/// Backward-compatible page loader (HTML cap, hardened with full security & cache).
pub fn load(start: &Url) -> io::Result<Page> {
    load_with_cancel(start, ResourceKind::Html, None, 0).map(|l| l.page)
}

/// Load a resource (HTML, stylesheet, or image) with size caps, caching, tracker
/// stripping, redirect protection, and cancellation support. A failed `https://` load
/// is an error: only the user may choose to open the page over `http://` instead.
pub fn load_with_cancel(
    start: &Url,
    kind: ResourceKind,
    cancel: Option<&Arc<AtomicU64>>,
    generation: u64,
) -> io::Result<LoadedPage> {
    load_inner(start, kind, true, None, cancel, generation)
}

/// Same as `load_with_cancel`, bypassing the cache read (for Reload).
pub fn load_uncached(
    start: &Url,
    kind: ResourceKind,
    cancel: Option<&Arc<AtomicU64>>,
    generation: u64,
) -> io::Result<LoadedPage> {
    load_inner(start, kind, false, None, cancel, generation)
}

/// Submit an `application/x-www-form-urlencoded` POST form safely.
pub fn post_form<K: AsRef<str>, V: AsRef<str>>(
    start: &Url,
    fields: &[(K, V)],
    cancel: Option<&Arc<AtomicU64>>,
    generation: u64,
) -> io::Result<LoadedPage> {
    let encoded = url::form_encode(fields);
    exchange_with_redirects(
        start,
        "POST",
        Some(encoded.as_bytes()),
        Some("application/x-www-form-urlencoded"),
        ResourceKind::Html,
        false,
        None,
        cancel,
        generation,
    )
}

fn load_inner(
    start: &Url,
    kind: ResourceKind,
    use_cache: bool,
    referer_origin: Option<&Url>,
    cancel: Option<&Arc<AtomicU64>>,
    generation: u64,
) -> io::Result<LoadedPage> {
    if is_cancelled(cancel, generation) {
        return Err(cancelled_err());
    }
    if kind.is_subresource() && privacy::is_blocked_subresource(start) {
        privacy::record_blocked(1);
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("blocked tracker subresource {}", start.host()),
        ));
    }
    // Block cross-origin subresource requests from public pages to private/local hosts (SSRF).
    if kind.is_subresource()
        && let Some(page_origin) = referer_origin
        && !page_origin.is_private_or_local_host()
        && start.is_private_or_local_host()
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("blocked private subresource {}", start.host()),
        ));
    }
    exchange_with_redirects(
        start,
        "GET",
        None,
        None,
        kind,
        use_cache,
        referer_origin,
        cancel,
        generation,
    )
}

#[allow(clippy::too_many_arguments)]
fn exchange_with_redirects(
    start: &Url,
    initial_method: &str,
    initial_body: Option<&[u8]>,
    content_type_header: Option<&str>,
    kind: ResourceKind,
    use_cache: bool,
    referer_origin: Option<&Url>,
    cancel: Option<&Arc<AtomicU64>>,
    generation: u64,
) -> io::Result<LoadedPage> {
    let (mut url, mut stripped_params) = if initial_method == "GET" && !kind.is_subresource() {
        url::strip_tracking_params(start)
    } else {
        (start.clone(), 0)
    };
    let cache_key = url.document();
    if use_cache && initial_method == "GET" {
        if let Some(hit) = cache::get(&cache_key) {
            let mut final_url = hit.final_url;
            if final_url.fragment.is_none() {
                final_url.fragment = url.fragment.clone();
            }
            let security = classify_security(final_url.https);
            return Ok(LoadedPage {
                page: Page {
                    url: final_url,
                    status: hit.status,
                    content_type: hit.content_type,
                    body: hit.body,
                },
                security,
                from_cache: true,
                stripped_params,
            });
        }
    }

    let started_private = start.is_private_or_local_host();
    let max_body = kind.max_bytes();
    let mut method = initial_method;
    let mut req_body = initial_body.unwrap_or(&[]);
    let mut req_ct = content_type_header;
    let mut cross_origin_redirect_from_public = false;

    for _ in 0..=MAX_REDIRECTS {
        if is_cancelled(cancel, generation) {
            return Err(cancelled_err());
        }
        let referer = if method == "GET" {
            privacy::referer_for(referer_origin, &url)
        } else {
            None
        };
        let reply = if url.https {
            https_request(
                &url,
                method,
                req_body,
                req_ct,
                kind.accept(),
                referer.as_deref(),
                max_body,
                cross_origin_redirect_from_public,
            )?
        } else {
            http_request(
                &url,
                method,
                req_body,
                req_ct,
                kind.accept(),
                referer.as_deref(),
                max_body,
                cross_origin_redirect_from_public,
            )?
        };

        if matches!(reply.status, 301 | 302 | 303 | 307 | 308)
            && let Some(location) = reply.header("location")
        {
            let (next, stripped) =
                validate_redirect(&url, location, started_private, kind)?;
            stripped_params += stripped;
            if !started_private && !url.same_origin(&next) {
                cross_origin_redirect_from_public = true;
            }
            // Handle POST redirect method semantics safely.
            if method != "GET" && method != "HEAD" {
                if matches!(reply.status, 301 | 302 | 303) {
                    method = "GET";
                    req_body = &[];
                    req_ct = None;
                } else if !url.same_origin(&next) {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "blocked cross-origin POST redirect",
                    ));
                }
            }
            url = next;
            continue;
        }

        if reply.body.len() > max_body {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("response exceeds {} byte limit", max_body),
            ));
        }

        let content_type = reply
            .header("content-type")
            .unwrap_or("text/html")
            .to_ascii_lowercase();
        let security = classify_security(url.https);

        if initial_method == "GET"
            && let Some(ttl) = cache::cache_ttl(reply.status, &reply.headers, kind.is_subresource())
        {
            let entry = cache::CachedResource {
                final_url: url.clone(),
                status: reply.status,
                content_type: content_type.clone(),
                body: reply.body.clone(),
            };
            cache::put(cache_key, entry.clone(), ttl);
            let final_key = url.document();
            if final_key != start.document() {
                cache::put(final_key, entry, ttl);
            }
        }

        return Ok(LoadedPage {
            page: Page {
                url,
                status: reply.status,
                content_type,
                body: reply.body,
            },
            security,
            from_cache: false,
            stripped_params,
        });
    }
    Err(io::Error::other("too many redirects"))
}

fn validate_redirect(
    current: &Url,
    location: &str,
    started_private: bool,
    kind: ResourceKind,
) -> io::Result<(Url, usize)> {
    if url::has_control_or_nul(location) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid control character in redirect location",
        ));
    }
    let fragment = current.fragment.clone();
    let mut next = current.join(location).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("blocked redirect to disallowed URL: {location}"),
        )
    })?;
    let mut stripped = 0usize;
    if !kind.is_subresource() {
        let (cleaned, n) = url::strip_tracking_params(&next);
        stripped = n;
        next = cleaned;
    }
    if !started_private && next.is_private_or_local_host() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{PRIVATE_ADDRESS} {}", next.host()),
        ));
    }
    if kind.is_subresource() && privacy::is_blocked_subresource(&next) {
        privacy::record_blocked(1);
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("blocked tracker redirect to {}", next.host()),
        ));
    }
    if current.https && !next.https {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{UNSAFE_REDIRECT} {}", next.document()),
        ));
    }
    if next.fragment.is_none() {
        next.fragment = fragment;
    }
    Ok((next, stripped))
}

fn classify_security(https: bool) -> SecurityState {
    if https {
        SecurityState::SecureHttps
    } else {
        SecurityState::InsecureHttp
    }
}

/// Fetch a batch of subresources (stylesheets or images) in parallel (up to 3 workers),
/// automatically blocking ad/tracker hosts, reusing the LRU cache, enforcing SSRF rules,
/// and stopping immediately when `cancel` generation changes.
pub fn fetch_subresources(
    urls: &[Url],
    kind: ResourceKind,
    page_url: Option<&Url>,
    cancel: Option<&Arc<AtomicU64>>,
    generation: u64,
) -> SubresourceBatch {
    let mut results: Vec<Option<SubresourceItem>> = vec![None; urls.len()];
    let mut pending: Vec<(usize, Url)> = Vec::new();
    let mut blocked_count = 0u32;
    let mut cache_hits = 0u32;

    for (idx, u) in urls.iter().enumerate() {
        if is_cancelled(cancel, generation) {
            return SubresourceBatch {
                items: results.into_iter().flatten().collect(),
                blocked_count,
                cache_hits,
                cancelled: true,
            };
        }
        if privacy::is_blocked_subresource(u) {
            privacy::record_blocked(1);
            blocked_count += 1;
            results[idx] = Some(SubresourceItem {
                url: u.clone(),
                page: None,
                from_cache: false,
                blocked: true,
                error: Some("blocked by tracker shield".into()),
            });
            continue;
        }
        if let Some(origin) = page_url
            && !origin.is_private_or_local_host()
            && u.is_private_or_local_host()
        {
            results[idx] = Some(SubresourceItem {
                url: u.clone(),
                page: None,
                from_cache: false,
                blocked: true,
                error: Some("blocked private/local subresource".into()),
            });
            continue;
        }
        let key = u.document();
        if let Some(hit) = cache::get(&key) {
            cache_hits += 1;
            results[idx] = Some(SubresourceItem {
                url: u.clone(),
                page: Some(Page {
                    url: hit.final_url,
                    status: hit.status,
                    content_type: hit.content_type,
                    body: hit.body,
                }),
                from_cache: true,
                blocked: false,
                error: None,
            });
            continue;
        }
        pending.push((idx, u.clone()));
    }

    if !pending.is_empty() && !is_cancelled(cancel, generation) {
        let workers = pending.len().min(MAX_PARALLEL_SUBRESOURCES);
        let next = AtomicUsize::new(0);
        let fetched: Mutex<Vec<(usize, SubresourceItem, bool)>> =
            Mutex::new(Vec::with_capacity(pending.len()));

        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| loop {
                    if is_cancelled(cancel, generation) {
                        break;
                    }
                    let pos = next.fetch_add(1, Ordering::Relaxed);
                    if pos >= pending.len() {
                        break;
                    }
                    let (orig_idx, ref target) = pending[pos];
                    let (item, was_blocked) =
                        match load_inner(target, kind, true, page_url, cancel, generation) {
                            Ok(loaded) => (
                                SubresourceItem {
                                    url: target.clone(),
                                    page: Some(loaded.page),
                                    from_cache: loaded.from_cache,
                                    blocked: false,
                                    error: None,
                                },
                                false,
                            ),
                            Err(e) => {
                                let blk = e.kind() == io::ErrorKind::PermissionDenied;
                                (
                                    SubresourceItem {
                                        url: target.clone(),
                                        page: None,
                                        from_cache: false,
                                        blocked: blk,
                                        error: Some(e.to_string()),
                                    },
                                    blk,
                                )
                            }
                        };
                    fetched
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((orig_idx, item, was_blocked));
                });
            }
        });

        for (idx, item, was_blocked) in fetched.into_inner().unwrap_or_else(|e| e.into_inner()) {
            if was_blocked {
                blocked_count += 1;
            }
            if item.from_cache {
                cache_hits += 1;
            }
            results[idx] = Some(item);
        }
    }

    let cancelled = is_cancelled(cancel, generation);
    let items = results.into_iter().flatten().collect();
    SubresourceBatch {
        items,
        blocked_count,
        cache_hits,
        cancelled,
    }
}

const YT_ANDROID_VR_UA: &str =
    "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const YT_ANDROID_UA: &str =
    "com.google.android.youtube/20.10.38 (Linux; U; Android 14) gzip";
const YT_ANDROID_VR_FALLBACK_UA: &str =
    "com.google.android.apps.youtube.vr.oculus/1.43.32 (Linux; U; Android 10) gzip";

/// Resolve a direct, seekable progressive MP4 stream (`itag 18` 640×360 H.264+AAC
/// preferred) for a YouTube video via YouTube's Innertube `/youtubei/v1/player` API.
pub fn resolve_youtube_stream(video_id: &str) -> io::Result<ResolvedStream> {
    let vid = video_id.trim();
    if vid.len() < 6
        || vid.len() > 20
        || !vid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid YouTube video id",
        ));
    }

    let endpoint = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
    let attempts: [(&str, String); 3] = [
        (
            YT_ANDROID_VR_UA,
            format!(
                r#"{{"videoId":"{vid}","context":{{"client":{{"clientName":"ANDROID_VR","clientVersion":"1.60.19","deviceMake":"Oculus","deviceModel":"Quest 3","osName":"Android","osVersion":"12L","androidSdkVersion":32,"hl":"en","gl":"US"}}}},"contentCheckOk":true,"racyCheckOk":true}}"#
            ),
        ),
        (
            YT_ANDROID_UA,
            format!(
                r#"{{"videoId":"{vid}","context":{{"client":{{"clientName":"ANDROID","clientVersion":"20.10.38","osName":"Android","osVersion":"14","androidSdkVersion":34,"hl":"en","gl":"US"}}}},"contentCheckOk":true,"racyCheckOk":true}}"#
            ),
        ),
        (
            YT_ANDROID_VR_FALLBACK_UA,
            format!(
                r#"{{"videoId":"{vid}","context":{{"client":{{"clientName":"ANDROID_VR","clientVersion":"1.43.32","androidSdkVersion":30,"hl":"en","gl":"US"}}}},"contentCheckOk":true,"racyCheckOk":true}}"#
            ),
        ),
    ];

    let mut last_err = String::from("no playable MP4 stream found");
    for (ua, payload) in &attempts {
        let headers = [
            ("User-Agent", *ua),
            ("Content-Type", "application/json"),
            ("Accept", "application/json"),
            ("Accept-Encoding", "gzip"),
            ("Origin", "https://www.youtube.com"),
        ];
        match violet::http::request_with_limit(
            "POST",
            endpoint,
            &headers,
            payload.as_bytes(),
            MAX_HTML_BYTES,
        ) {
            Ok(resp) if resp.status == 200 => {
                let text = String::from_utf8_lossy(&resp.body);
                match extract_youtube_stream_from_json(&text, ua) {
                    Ok(stream) => return Ok(stream),
                    Err(e) => last_err = e,
                }
            }
            Ok(resp) => last_err = format!("YouTube player API returned HTTP {}", resp.status),
            Err(e) => last_err = format!("YouTube player request failed: {e}"),
        }
    }
    Err(io::Error::other(last_err))
}

/// Fetch an inclusive byte range `[start, end_inclusive]` of a video/media URL.
/// Uses `Accept-Encoding: identity` (never gzipping MP4 chunks), caps each chunk at
/// `MAX_RANGE_CHUNK_BYTES` (1 MiB), follows up to 5 redirects with SSRF/scheme checks,
/// and returns `(bytes, total_file_size)`.
pub fn fetch_range(
    start_url: &Url,
    user_agent: &str,
    start: u64,
    end_inclusive: u64,
) -> io::Result<(Vec<u8>, Option<u64>)> {
    if end_inclusive < start {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid byte range",
        ));
    }
    let span = end_inclusive
        .checked_sub(start)
        .and_then(|d| d.checked_add(1))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "byte range overflow"))?;
    if span > MAX_RANGE_CHUNK_BYTES as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("range chunk {span} exceeds {MAX_RANGE_CHUNK_BYTES} byte limit"),
        ));
    }
    let ua = if user_agent.is_empty() {
        USER_AGENT
    } else {
        user_agent
    };
    if url::has_control_or_nul(ua) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "control character in user-agent",
        ));
    }

    let range_hdr = format!("bytes={start}-{end_inclusive}");
    let mut url = start_url.clone();
    let started_private = start_url.is_private_or_local_host();
    let mut cross_origin_from_public = false;

    for _ in 0..=MAX_RANGE_REDIRECTS {
        let reply = if url.https {
            let headers = [
                ("User-Agent", ua),
                ("Accept", "*/*"),
                ("Accept-Encoding", "identity"),
                ("Range", range_hdr.as_str()),
            ];
            https_send(
                &url,
                "GET",
                &headers,
                &[],
                MAX_RANGE_CHUNK_BYTES,
                cross_origin_from_public,
            )?
        } else {
            http_request_with_headers(
                &url,
                "GET",
                &[],
                None,
                "*/*",
                None,
                ua,
                "identity",
                &[("Range", range_hdr.as_str())],
                MAX_RANGE_CHUNK_BYTES,
                cross_origin_from_public,
            )?
        };

        if matches!(reply.status, 301 | 302 | 303 | 307 | 308)
            && let Some(location) = reply.header("location")
        {
            let (next, _) =
                validate_redirect(&url, location, started_private, ResourceKind::Image)?;
            if !started_private && !url.same_origin(&next) {
                cross_origin_from_public = true;
            }
            url = next;
            continue;
        }

        return match reply.status {
            206 => {
                let total = reply
                    .header("content-range")
                    .and_then(parse_content_range)
                    .and_then(|(_, t)| t);
                Ok((reply.body, total))
            }
            200 => {
                let total = reply
                    .header("content-length")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .or(Some(reply.body.len() as u64));
                Ok((reply.body, total))
            }
            416 => {
                let total = reply
                    .header("content-range")
                    .and_then(parse_content_range)
                    .and_then(|(_, t)| t);
                Ok((Vec::new(), total))
            }
            code => Err(io::Error::other(format!("range fetch failed with HTTP {code}"))),
        };
    }
    Err(io::Error::other("too many redirects on media range request"))
}

/// Parse an HTTP `Content-Range` header (e.g. `bytes 0-262143/15830214`, `bytes 0-100/*`,
/// `bytes */15830214`) into `(Option<(start, end)>, Option<total>)`.
pub fn parse_content_range(header: &str) -> Option<(Option<(u64, u64)>, Option<u64>)> {
    let trimmed = header.trim();
    let rest = if trimmed.len() >= 6 && trimmed[..6].eq_ignore_ascii_case("bytes ") {
        trimmed[6..].trim()
    } else {
        return None;
    };
    let (range_part, total_part) = rest.split_once('/')?;
    let total = match total_part.trim() {
        "*" => None,
        n => Some(n.parse::<u64>().ok()?),
    };
    let range = match range_part.trim() {
        "*" => None,
        r => {
            let (s, e) = r.split_once('-')?;
            let start = s.trim().parse::<u64>().ok()?;
            let end = e.trim().parse::<u64>().ok()?;
            if end < start {
                return None;
            }
            Some((start, end))
        }
    };
    Some((range, total))
}

#[derive(Default)]
struct RawFormat {
    itag: u32,
    url: Option<String>,
    mime: String,
    width: u32,
    height: u32,
    content_length: Option<u64>,
}

/// Zero-dependency extractor for Innertube `/youtubei/v1/player` JSON responses.
/// Prefers progressive MP4 `itag 18`, falling back to any `formats[]` entry with a direct
/// `url` and `video/mp4` mime type.
fn extract_youtube_stream_from_json(json: &str, user_agent: &str) -> Result<ResolvedStream, String> {
    let mut best_18: Option<RawFormat> = None;
    let mut best_mp4: Option<RawFormat> = None;

    if let Some(formats_slice) = find_json_array_for_key(json, "formats") {
        let mut cur = JsonCur::new(formats_slice);
        cur.skip_ws();
        if cur.consume(b'[') {
            loop {
                cur.skip_ws();
                if cur.eof() || cur.consume(b']') {
                    break;
                }
                if cur.peek() == Some(b'{') {
                    if let Some(fmt) = parse_format_object(&mut cur) {
                        let has_url = fmt.url.as_deref().is_some_and(|u| !u.is_empty());
                        let is_mp4 = fmt.mime.to_ascii_lowercase().contains("video/mp4");
                        if has_url && fmt.itag == 18 && best_18.is_none() {
                            best_18 = Some(fmt);
                        } else if has_url && is_mp4 && best_mp4.is_none() {
                            best_mp4 = Some(fmt);
                        }
                    }
                } else {
                    cur.skip_value(0);
                }
                cur.skip_ws();
                let _ = cur.consume(b',');
            }
        }
    }

    if let Some(fmt) = best_18.or(best_mp4) {
        let raw_url = fmt.url.ok_or_else(|| "missing stream URL".to_string())?;
        let parsed = Url::parse(&raw_url).ok_or_else(|| "invalid stream URL".to_string())?;
        if parsed.is_private_or_local_host() {
            return Err("blocked private/local stream URL".to_string());
        }
        return Ok(ResolvedStream {
            url: parsed,
            user_agent: user_agent.to_string(),
            width: if fmt.width > 0 { fmt.width } else { 640 },
            height: if fmt.height > 0 { fmt.height } else { 360 },
            content_length: fmt.content_length,
            mime: if fmt.mime.is_empty() {
                "video/mp4".to_string()
            } else {
                fmt.mime
            },
        });
    }

    if let Some(ps_obj) = find_json_object_for_key(json, "playabilityStatus") {
        if let Some(reason) = extract_shallow_string(ps_obj, "reason") {
            return Err(format!("YouTube unavailable: {reason}"));
        }
        if let Some(status) = extract_shallow_string(ps_obj, "status") {
            if !status.eq_ignore_ascii_case("ok") {
                return Err(format!("YouTube playability status: {status}"));
            }
        }
    }
    Err("no direct progressive MP4 stream in YouTube player response".to_string())
}

fn find_json_array_for_key<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    find_json_container_for_key(json, key, b'[')
}

fn find_json_object_for_key<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    find_json_container_for_key(json, key, b'{')
}

fn find_json_container_for_key<'a>(json: &'a str, key: &str, open: u8) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let mut offset = 0usize;
    while let Some(found) = json[offset..].find(&needle) {
        let after = offset + found + needle.len();
        let mut cur = JsonCur::new(&json[after..]);
        cur.skip_ws();
        if cur.consume(b':') {
            cur.skip_ws();
            if cur.peek() == Some(open) {
                let start = after + cur.pos;
                cur.skip_value(0);
                let end = after + cur.pos;
                return Some(&json[start..end]);
            }
        }
        offset = after;
    }
    None
}

fn extract_shallow_string(obj: &str, want_key: &str) -> Option<String> {
    let mut cur = JsonCur::new(obj);
    cur.skip_ws();
    if !cur.consume(b'{') {
        return None;
    }
    loop {
        cur.skip_ws();
        if cur.eof() || cur.consume(b'}') {
            break;
        }
        let k = cur.read_string()?;
        cur.skip_ws();
        if !cur.consume(b':') {
            break;
        }
        cur.skip_ws();
        if k == want_key && cur.peek() == Some(b'"') {
            return cur.read_string();
        }
        cur.skip_value(0);
        cur.skip_ws();
        let _ = cur.consume(b',');
    }
    None
}

fn parse_format_object(cur: &mut JsonCur<'_>) -> Option<RawFormat> {
    if !cur.consume(b'{') {
        return None;
    }
    let mut fmt = RawFormat::default();
    loop {
        cur.skip_ws();
        if cur.eof() || cur.consume(b'}') {
            break;
        }
        let key = cur.read_string()?;
        cur.skip_ws();
        if !cur.consume(b':') {
            break;
        }
        cur.skip_ws();
        match key.as_str() {
            "itag" => {
                if let Some(n) = cur.read_u64() {
                    fmt.itag = n as u32;
                } else {
                    cur.skip_value(0);
                }
            }
            "width" => {
                if let Some(n) = cur.read_u64() {
                    fmt.width = n as u32;
                } else {
                    cur.skip_value(0);
                }
            }
            "height" => {
                if let Some(n) = cur.read_u64() {
                    fmt.height = n as u32;
                } else {
                    cur.skip_value(0);
                }
            }
            "contentLength" => {
                if cur.peek() == Some(b'"') {
                    fmt.content_length = cur.read_string().and_then(|s| s.parse::<u64>().ok());
                } else if let Some(n) = cur.read_u64() {
                    fmt.content_length = Some(n);
                } else {
                    cur.skip_value(0);
                }
            }
            "url" => {
                if cur.peek() == Some(b'"') {
                    fmt.url = cur.read_string();
                } else {
                    cur.skip_value(0);
                }
            }
            "mimeType" => {
                if cur.peek() == Some(b'"') {
                    fmt.mime = cur.read_string().unwrap_or_default();
                } else {
                    cur.skip_value(0);
                }
            }
            _ => cur.skip_value(0),
        }
        cur.skip_ws();
        let _ = cur.consume(b',');
    }
    Some(fmt)
}

struct JsonCur<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> JsonCur<'a> {
    fn new(s: &'a str) -> Self {
        Self { b: s.as_bytes(), pos: 0 }
    }

    fn eof(&self) -> bool {
        self.pos >= self.b.len()
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }

    fn consume(&mut self, ch: u8) -> bool {
        if self.peek() == Some(ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if matches!(c, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn read_u64(&mut self) -> Option<u64> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.b[start..self.pos]).ok()?.parse().ok()
    }

    fn read_string(&mut self) -> Option<String> {
        if !self.consume(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            self.pos += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    if self.pos >= self.b.len() {
                        return None;
                    }
                    let esc = self.b[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.read_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code)
                                && self.pos + 6 <= self.b.len()
                                && self.b[self.pos] == b'\\'
                                && self.b[self.pos + 1] == b'u'
                            {
                                self.pos += 2;
                                let low = self.read_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let cp = 0x10000
                                        + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            } else if let Some(ch) = char::from_u32(code as u32) {
                                out.push(ch);
                            }
                        }
                        other => out.push(other as char),
                    }
                }
                _ => {
                    if c < 0x80 {
                        out.push(c as char);
                    } else {
                        let start = self.pos - 1;
                        while self.pos < self.b.len() && (self.b[self.pos] & 0xc0) == 0x80 {
                            self.pos += 1;
                        }
                        out.push_str(&String::from_utf8_lossy(&self.b[start..self.pos]));
                    }
                }
            }
        }
        None
    }

    fn read_hex4(&mut self) -> Option<u16> {
        if self.pos + 4 > self.b.len() {
            return None;
        }
        let s = std::str::from_utf8(&self.b[self.pos..self.pos + 4]).ok()?;
        self.pos += 4;
        u16::from_str_radix(s, 16).ok()
    }

    fn skip_value(&mut self, depth: usize) {
        if depth > 64 {
            self.pos = self.b.len();
            return;
        }
        self.skip_ws();
        match self.peek() {
            Some(b'"') => {
                let _ = self.read_string();
            }
            Some(b'{') => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.eof() || self.consume(b'}') {
                        break;
                    }
                    if self.read_string().is_none() {
                        self.pos = self.b.len();
                        break;
                    }
                    self.skip_ws();
                    if !self.consume(b':') {
                        self.pos = self.b.len();
                        break;
                    }
                    self.skip_value(depth + 1);
                    self.skip_ws();
                    let _ = self.consume(b',');
                }
            }
            Some(b'[') => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.eof() || self.consume(b']') {
                        break;
                    }
                    self.skip_value(depth + 1);
                    self.skip_ws();
                    let _ = self.consume(b',');
                }
            }
            Some(_) => {
                while let Some(c) = self.peek() {
                    if matches!(c, b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n') {
                        break;
                    }
                    self.pos += 1;
                }
            }
            None => {}
        }
    }
}

fn https_request(
    url: &Url,
    method: &str,
    body: &[u8],
    content_type: Option<&str>,
    accept: &str,
    referer: Option<&str>,
    max_body: usize,
    enforce_resolved_ip_ssrf: bool,
) -> io::Result<Reply> {
    let mut headers: Vec<(&str, &str)> = vec![
        ("User-Agent", USER_AGENT),
        ("Accept", accept),
        ("Accept-Language", "en"),
        ("Accept-Encoding", "gzip"),
    ];
    if let Some(ct) = content_type {
        headers.push(("Content-Type", ct));
    }
    if let Some(r) = referer {
        headers.push(("Referer", r));
    }
    https_send(url, method, &headers, body, max_body, enforce_resolved_ip_ssrf)
}

/// One HTTPS request, under the same address rule as `http_connect`.
fn https_send(
    url: &Url,
    method: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    max_body: usize,
    enforce_resolved_ip_ssrf: bool,
) -> io::Result<Reply> {
    pace();
    let doc = url.document();
    let r = if enforce_resolved_ip_ssrf && !is_net_hosts_override(url.host()) {
        let refused = std::cell::Cell::new(None);
        let public = |ip: IpAddr| {
            let ok = !url::is_private_or_local_ip(ip);
            if !ok {
                refused.set(Some(ip));
            }
            ok
        };
        violet::http::request_vetted(method, &doc, headers, body, max_body, &public).map_err(|e| {
            match refused.get() {
                Some(ip) if e.kind() == io::ErrorKind::PermissionDenied => private_address(url.host(), ip),
                _ => e,
            }
        })?
    } else {
        violet::http::request_with_limit(method, &doc, headers, body, max_body)?
    };
    Ok(Reply {
        status: r.status,
        headers: r.headers,
        body: r.body,
    })
}

#[allow(clippy::too_many_arguments)]
fn http_request(
    url: &Url,
    method: &str,
    req_body: &[u8],
    content_type: Option<&str>,
    accept: &str,
    referer: Option<&str>,
    max_body: usize,
    enforce_resolved_ip_ssrf: bool,
) -> io::Result<Reply> {
    http_request_with_headers(
        url,
        method,
        req_body,
        content_type,
        accept,
        referer,
        USER_AGENT,
        "gzip",
        &[],
        max_body,
        enforce_resolved_ip_ssrf,
    )
}

#[allow(clippy::too_many_arguments)]
fn http_request_with_headers(
    url: &Url,
    method: &str,
    req_body: &[u8],
    content_type: Option<&str>,
    accept: &str,
    referer: Option<&str>,
    user_agent: &str,
    accept_encoding: &str,
    extra_headers: &[(&str, &str)],
    max_body: usize,
    enforce_resolved_ip_ssrf: bool,
) -> io::Result<Reply> {
    if url::has_control_or_nul(&url.authority)
        || url::has_control_or_nul(&url.path)
        || url::has_control_or_nul(method)
        || url::has_control_or_nul(user_agent)
        || url::has_control_or_nul(accept_encoding)
        || content_type.is_some_and(url::has_control_or_nul)
        || referer.is_some_and(url::has_control_or_nul)
        || extra_headers
            .iter()
            .any(|(k, v)| url::has_control_or_nul(k) || url::has_control_or_nul(v))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "control character in HTTP request",
        ));
    }

    // Retry once on a fresh socket if a pooled keep-alive connection was closed by the peer.
    let check_kept = enforce_resolved_ip_ssrf && !is_net_hosts_override(url.host());
    for attempt in 0..2 {
        let kept = if attempt == 0 && matches!(method, "GET" | "HEAD") {
            take_pooled_http(&url.authority).filter(|c| {
                !check_kept
                    || c.get_ref().peer_addr().is_ok_and(|a| !url::is_private_or_local_ip(a.ip()))
            })
        } else {
            None
        };
        let fresh = kept.is_none();
        let mut conn = match kept {
            Some(c) => c,
            None => http_connect(url, enforce_resolved_ip_ssrf)?,
        };
        match http_exchange(
            &mut conn,
            url,
            method,
            req_body,
            content_type,
            accept,
            referer,
            user_agent,
            accept_encoding,
            extra_headers,
            max_body,
        ) {
            Ok((reply, reusable)) => {
                if reusable {
                    return_pooled_http(url.authority.clone(), conn);
                }
                return Ok(reply);
            }
            Err(e) if fresh => return Err(e),
            Err(_) => continue,
        }
    }
    Err(io::Error::other("unreachable"))
}

fn private_address(host: &str, ip: IpAddr) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, format!("{PRIVATE_ADDRESS} {host} ({ip})"))
}

fn is_net_hosts_override(host: &str) -> bool {
    let Ok(val) = std::env::var("VIOLET_NET_HOSTS") else {
        return false;
    };
    // JSON object like {"info.cern.ch": "127.0.0.1:12345"}
    let needle = format!("\"{}\"", host.to_ascii_lowercase());
    val.to_ascii_lowercase().contains(&needle)
}

fn http_connect(url: &Url, enforce_resolved_ip_ssrf: bool) -> io::Result<BufReader<TcpStream>> {
    pace();
    let host = url.host();
    let port = url.port();
    let addrs = (host, port).to_socket_addrs()?;
    let check_ip = enforce_resolved_ip_ssrf && !is_net_hosts_override(host);
    let mut last_err = None;
    for addr in addrs {
        if check_ip && url::is_private_or_local_ip(addr.ip()) {
            return Err(private_address(host, addr.ip()));
        }
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(sock) => {
                let _ = sock.set_read_timeout(Some(READ_TIMEOUT));
                let _ = sock.set_write_timeout(Some(WRITE_TIMEOUT));
                let _ = sock.set_nodelay(true);
                return Ok(BufReader::with_capacity(32 << 10, sock));
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "no addresses")))
}

#[allow(clippy::too_many_arguments)]
fn http_exchange<S: Read + Write>(
    conn: &mut BufReader<S>,
    url: &Url,
    method: &str,
    req_body: &[u8],
    content_type: Option<&str>,
    accept: &str,
    referer: Option<&str>,
    user_agent: &str,
    accept_encoding: &str,
    extra_headers: &[(&str, &str)],
    max_body: usize,
) -> io::Result<(Reply, bool)> {
    let mut req = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {user_agent}\r\nAccept: {accept}\r\nAccept-Language: en\r\nAccept-Encoding: {accept_encoding}\r\nConnection: keep-alive\r\n",
        url.path, url.authority
    );
    if let Some(r) = referer {
        req.push_str(&format!("Referer: {r}\r\n"));
    }
    if let Some(ct) = content_type {
        req.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if !req_body.is_empty() || !matches!(method, "GET" | "HEAD" | "DELETE") {
        req.push_str(&format!("Content-Length: {}\r\n", req_body.len()));
    }
    req.push_str("\r\n");

    let mut out = req.into_bytes();
    out.extend_from_slice(req_body);
    conn.get_mut().write_all(&out)?;
    conn.get_mut().flush()?;

    let mut line = String::new();
    if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
    }
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("bad status line {:?}", line.trim())))?;
    let is_http_10 = line.starts_with("HTTP/1.0");

    let mut headers = Vec::new();
    let mut total_header_bytes = line.len();
    let header_deadline = Instant::now() + READ_TIMEOUT;
    loop {
        if Instant::now() > header_deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "response header timeout"));
        }
        let n = read_line_bounded(conn, &mut line, MAX_HEADER_LINE)?;
        if n == 0 {
            break;
        }
        total_header_bytes += n;
        if total_header_bytes > MAX_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "response headers exceed size limit",
            ));
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "too many response headers",
            ));
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }

    let reply = Reply {
        status,
        headers,
        body: Vec::new(),
    };
    let conn_hdr = reply.header("connection").map(|v| v.to_ascii_lowercase());
    let close = conn_hdr.as_deref().is_some_and(|v| v.contains("close"))
        || (is_http_10 && !conn_hdr.as_deref().is_some_and(|v| v.contains("keep-alive")));

    if method == "HEAD" || status == 204 || status == 304 || (100..200).contains(&status) {
        return Ok((reply, !close));
    }

    let mut body = Vec::new();
    let reusable;
    if reply
        .header("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        let body_deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if Instant::now() > body_deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "chunked response timeout"));
            }
            if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated chunked response",
                ));
            }
            let size_hex = line.trim().split(';').next().unwrap_or("");
            let size = usize::from_str_radix(size_hex, 16)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            if size == 0 {
                for _ in 0..MAX_HEADERS {
                    if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0
                        || line.trim_end().is_empty()
                    {
                        break;
                    }
                }
                break;
            }
            if size > max_body.saturating_sub(body.len()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "chunked response exceeds size limit",
                ));
            }
            let at = body.len();
            body.resize(at + size, 0);
            conn.read_exact(&mut body[at..])?;
            // Consume trailing CRLF after chunk payload.
            read_line_bounded(conn, &mut line, 128)?;
        }
        reusable = !close;
    } else if reply
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("content-length"))
    {
        let mut parsed_len: Option<usize> = None;
        for (k, v) in &reply.headers {
            if !k.eq_ignore_ascii_case("content-length") {
                continue;
            }
            for part in v.split(',') {
                let n = part
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid content-length"))?;
                if let Some(prev) = parsed_len && prev != n {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "conflicting content-length headers",
                    ));
                }
                parsed_len = Some(n);
            }
        }
        let n = parsed_len.unwrap_or(0);
        if n > max_body {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("response Content-Length {n} exceeds {max_body} byte limit"),
            ));
        }
        body.resize(n, 0);
        conn.read_exact(&mut body)?;
        reusable = !close;
    } else {
        conn.take(max_body as u64 + 1).read_to_end(&mut body)?;
        if body.len() > max_body {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("response exceeds {max_body} byte limit"),
            ));
        }
        reusable = false;
    }

    if !body.is_empty()
        && reply
            .header("content-encoding")
            .is_some_and(is_gzip_encoding)
    {
        body = violet::http::gunzip_with_limit(&body, max_body)?;
    }

    Ok((Reply { body, ..reply }, reusable))
}

fn is_gzip_encoding(value: &str) -> bool {
    value
        .split(',')
        .any(|part| matches!(part.trim().to_ascii_lowercase().as_str(), "gzip" | "x-gzip"))
}

fn read_line_bounded<R: BufRead>(reader: &mut R, out: &mut String, limit: usize) -> io::Result<usize> {
    out.clear();
    let mut raw = Vec::new();
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if raw.len() + take > limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "response line exceeds size limit",
                ));
            }
            raw.extend_from_slice(&buf[..take]);
            reader.consume(take);
            break;
        }
        let take = buf.len();
        if raw.len() + take > limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "response line exceeds size limit",
            ));
        }
        raw.extend_from_slice(buf);
        reader.consume(take);
    }
    let n = raw.len();
    *out = String::from_utf8_lossy(&raw).into_owned();
    Ok(n)
}

/// Suppress unused import warnings when IpAddr is referenced only via tests or helpers.
#[allow(dead_code)]
fn _assert_ip_type(_: IpAddr) {}

/// The page's text: UTF-8 when it is valid UTF-8 (or says so), otherwise
/// Windows-1252, the web's default for unlabelled pages.
pub fn decode(body: &[u8], content_type: &str) -> String {
    let labelled_utf8 = content_type.contains("utf-8") || content_type.contains("utf8");
    match std::str::from_utf8(body) {
        Ok(s) => s.to_string(),
        Err(_) if labelled_utf8 => String::from_utf8_lossy(body).into_owned(),
        Err(_) => body.iter().map(|&b| windows_1252(b)).collect(),
    }
}

fn windows_1252(b: u8) -> char {
    const HIGH: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160,
        0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013,
        0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    match b {
        0x80..=0x9f => char::from_u32(HIGH[(b - 0x80) as usize] as u32).unwrap_or('\u{fffd}'),
        _ => b as char,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Spawn a one-shot (or multi-request) local HTTP test server returning raw bytes.
    fn spawn_raw_server(responses: Vec<Vec<u8>>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for resp in responses {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(&resp);
                    let _ = stream.flush();
                }
            }
        });
        port
    }

    fn make_gzip_bytes(payload: &[u8]) -> Vec<u8> {
        // Minimal valid gzip using stored DEFLATE blocks or test fixture via small helper:
        // Use a real RFC 1952 stream built with uncompressed DEFLATE blocks for small payloads,
        // or run-length-like valid dynamic/fixed Huffman block for bombs!
        // Here we construct a valid fixed-Huffman DEFLATE stream of `n` repeated zero bytes when payload is all zeros.
        fn crc32(data: &[u8]) -> u32 {
            let mut crc = 0xffff_ffffu32;
            for &b in data {
                crc ^= b as u32;
                for _ in 0..8 {
                    crc = if crc & 1 != 0 {
                        0xedb8_8320 ^ (crc >> 1)
                    } else {
                        crc >> 1
                    };
                }
            }
            !crc
        }
        let mut out = vec![0x1f, 0x8b, 0x08, 0, 0, 0, 0, 0, 0, 0xff];
        // Emit stored (uncompressed) DEFLATE blocks (each up to 65535 bytes) for arbitrary payload.
        if payload.is_empty() {
            out.extend_from_slice(&[0x01, 0x00, 0x00, 0xff, 0xff]);
        } else if payload.len() >= 1024 && payload.iter().all(|&b| b == 0) {
            // Fixed Huffman block: literal 0 (code 00110000 -> reversed 8 bits 0x0c), then repeat len 258 dist 1!
            // Fixed Huffman code for literal 0 (0..143): 8-bit 0b00110000 -> LSB-first bits: 0,0,0,0,1,1,0,0
            // Code 285 (length 258): 8-bit 0b11000101 -> wait: 280..287 are 8-bit 192..199 (0b11000000..0b11000111),
            // so 285 = 197 = 0b11000101; dist 1 = code 0 (5 bits 00000); EOB = 256 (7 bits 0000000).
            struct BitWriter {
                buf: Vec<u8>,
                cur: u32,
                nbits: u8,
            }
            impl BitWriter {
                fn push_bits(&mut self, val: u32, n: u8) {
                    self.cur |= val << self.nbits;
                    self.nbits += n;
                    while self.nbits >= 8 {
                        self.buf.push((self.cur & 0xff) as u8);
                        self.cur >>= 8;
                        self.nbits -= 8;
                    }
                }
                fn push_huff(&mut self, code: u16, len: u8) {
                    let mut rev = 0u32;
                    for i in 0..len {
                        rev = (rev << 1) | (((code >> (len - 1 - i)) & 1) as u32);
                    }
                    self.push_bits(rev, len);
                }
                fn finish(mut self) -> Vec<u8> {
                    if self.nbits > 0 {
                        self.buf.push((self.cur & 0xff) as u8);
                    }
                    self.buf
                }
            }
            let mut bw = BitWriter { buf: Vec::new(), cur: 0, nbits: 0 };
            bw.push_bits(1, 1); // BFINAL = 1
            bw.push_bits(1, 2); // BTYPE = 01 (fixed Huffman)
            bw.push_huff(0x30, 8); // literal 0
            let mut rem = payload.len() - 1;
            while rem >= 258 {
                bw.push_huff(197, 8); // symbol 285 => len 258
                bw.push_bits(0, 5); // dist code 0 => dist 1
                rem -= 258;
            }
            for _ in 0..rem {
                bw.push_huff(0x30, 8);
            }
            bw.push_huff(0, 7); // symbol 256 (EOB)
            out.extend_from_slice(&bw.finish());
        } else {
            let chunks: Vec<&[u8]> = payload.chunks(65535).collect();
            for (i, ch) in chunks.iter().enumerate() {
                let last = i + 1 == chunks.len();
                out.push(if last { 0x01 } else { 0x00 });
                let len = ch.len() as u16;
                out.extend_from_slice(&len.to_le_bytes());
                out.extend_from_slice(&(!len).to_le_bytes());
                out.extend_from_slice(ch);
            }
        }
        out.extend_from_slice(&crc32(payload).to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out
    }

    #[test]
    fn rejects_oversized_content_length_before_allocating() {
        let port = spawn_raw_server(vec![
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 9999999999\r\nConnection: close\r\n\r\n".to_vec(),
        ]);
        let url = Url::parse(&format!("http://127.0.0.1:{port}/oom")).unwrap();
        let err = load_uncached(&url, ResourceKind::Html, None, 0).unwrap_err();
        assert!(err.to_string().contains("exceeds"), "unexpected err: {err}");
    }

    #[test]
    fn rejects_oversized_chunked_and_header_flood() {
        let port = spawn_raw_server(vec![
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\nFFFFFF\r\n".to_vec(),
        ]);
        let url = Url::parse(&format!("http://127.0.0.1:{port}/chunk-oom")).unwrap();
        assert!(load_uncached(&url, ResourceKind::Stylesheet, None, 0).is_err());

        // > 128 headers
        let mut hdrs = String::from("HTTP/1.1 200 OK\r\n");
        for i in 0..140 {
            hdrs.push_str(&format!("X-H-{i}: val\r\n"));
        }
        hdrs.push_str("Content-Length: 2\r\nConnection: close\r\n\r\nok");
        let port2 = spawn_raw_server(vec![hdrs.into_bytes()]);
        let url2 = Url::parse(&format!("http://127.0.0.1:{port2}/hdr-flood")).unwrap();
        assert!(load_uncached(&url2, ResourceKind::Html, None, 0).is_err());
    }

    #[test]
    fn gunzips_plain_http_and_blocks_gzip_bomb() {
        let body_text = b"<!doctype html><h1>Compressed hello!</h1>";
        let gz = make_gzip_bytes(body_text);
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            gz.len()
        )
        .into_bytes();
        resp.extend_from_slice(&gz);
        let port = spawn_raw_server(vec![resp]);
        let url = Url::parse(&format!("http://127.0.0.1:{port}/gz")).unwrap();
        let loaded = load_uncached(&url, ResourceKind::Html, None, 0).unwrap();
        assert_eq!(loaded.page.body, body_text);
        assert_eq!(loaded.security, SecurityState::InsecureHttp);

        // 1 MiB gzip bomb (~1.5 KB compressed) against 512 KiB Stylesheet limit!
        let bomb_raw = vec![0u8; 1 << 20];
        let bomb_gz = make_gzip_bytes(&bomb_raw);
        assert!(bomb_gz.len() < 8192, "bomb should compress tiny, got {}", bomb_gz.len());
        let mut bomb_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bomb_gz.len()
        )
        .into_bytes();
        bomb_resp.extend_from_slice(&bomb_gz);
        let port2 = spawn_raw_server(vec![bomb_resp]);
        let url2 = Url::parse(&format!("http://127.0.0.1:{port2}/bomb.css")).unwrap();
        assert!(load_uncached(&url2, ResourceKind::Stylesheet, None, 0).is_err());
    }

    #[test]
    fn blocks_dangerous_redirect_schemes_and_loops() {
        for loc in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,hi",
            "/ok\r\nX-Injected: 1",
        ] {
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .into_bytes();
            let port = spawn_raw_server(vec![resp]);
            let url = Url::parse(&format!("http://127.0.0.1:{port}/redir")).unwrap();
            assert!(
                load_uncached(&url, ResourceKind::Html, None, 0).is_err(),
                "redirect to {loc:?} must fail"
            );
        }

        // Redirect loop
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..=MAX_REDIRECTS + 1 {
                if let Ok((mut s, _)) = listener.accept() {
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf);
                    let _ = s.write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
        });
        let url = Url::parse(&format!("http://127.0.0.1:{port}/loop")).unwrap();
        let err = load_uncached(&url, ResourceKind::Html, None, 0).unwrap_err();
        assert!(err.to_string().contains("too many redirects"));
    }

    #[test]
    fn classifies_security_and_blocks_trackers_and_cancels() {
        assert_eq!(classify_security(true), SecurityState::SecureHttps);
        assert_eq!(classify_security(false), SecurityState::InsecureHttp);

        let before = blocked_count();
        let tracker = Url::parse("https://pagead2.googlesyndication.com/ad.css").unwrap();
        let err = load_with_cancel(&tracker, ResourceKind::Stylesheet, None, 0).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(blocked_count() > before);

        // Cancellation
        let cancel = Arc::new(AtomicU64::new(2));
        let u = Url::parse("http://127.0.0.1:1/cancelled").unwrap();
        let err = load_with_cancel(&u, ResourceKind::Html, Some(&cancel), 1).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn parallel_subresources_fetches_caches_and_blocks_trackers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut s, _)) = listener.accept() {
                    let mut buf = [0u8; 2048];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let body = if req.contains("/a.css") {
                        "body { color: red; }"
                    } else {
                        "p { color: blue; }"
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = s.write_all(resp.as_bytes());
                }
            }
        });

        let a = Url::parse(&format!("http://127.0.0.1:{port}/a.css")).unwrap();
        let b = Url::parse(&format!("http://127.0.0.1:{port}/b.css")).unwrap();
        let ad = Url::parse("https://doubleclick.net/track.css").unwrap();
        let page = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();

        let batch = fetch_subresources(
            &[a.clone(), ad.clone(), b.clone()],
            ResourceKind::Stylesheet,
            Some(&page),
            None,
            0,
        );
        assert!(!batch.cancelled);
        assert_eq!(batch.blocked_count, 1);
        assert_eq!(batch.items.len(), 3);
        assert_eq!(batch.items[0].page.as_ref().unwrap().body, b"body { color: red; }");
        assert!(batch.items[1].blocked);
        assert_eq!(batch.items[2].page.as_ref().unwrap().body, b"p { color: blue; }");

        // Second call hits cache with zero network requests!
        let batch2 = fetch_subresources(&[a, b], ResourceKind::Stylesheet, Some(&page), None, 0);
        assert_eq!(batch2.cache_hits, 2);
    }

    #[test]
    fn reuses_http_keep_alive_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepts = Arc::new(AtomicUsize::new(0));
        let accepts_srv = accepts.clone();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                accepts_srv.fetch_add(1, Ordering::SeqCst);
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 2048];
                for body in ["one", "two"] {
                    if s.read(&mut buf).unwrap_or(0) == 0 {
                        break;
                    }
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    if s.write_all(resp.as_bytes()).is_err() {
                        break;
                    }
                }
            }
        });

        let u1 = Url::parse(&format!("http://127.0.0.1:{port}/k1")).unwrap();
        let u2 = Url::parse(&format!("http://127.0.0.1:{port}/k2")).unwrap();
        let r1 = load_uncached(&u1, ResourceKind::Html, None, 0).unwrap();
        let r2 = load_uncached(&u2, ResourceKind::Html, None, 0).unwrap();
        assert_eq!(r1.page.body, b"one");
        assert_eq!(r2.page.body, b"two");
        assert_eq!(accepts.load(Ordering::SeqCst), 1, "expected single TCP connection via keep-alive");
    }

    #[test]
    fn enforces_ssrf_and_downgrade_redirect_rules() {
        let public = Url::parse("https://example.com/start#sec").unwrap();
        for ssrf_target in [
            "http://127.0.0.1:9/",
            "http://localhost:8080/admin",
            "http://[::1]/",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/",
            "http://172.16.0.5/",
            "http://192.168.1.1/",
            "http://printer.local/",
            "http://2130706433/",
            "http://0x7f000001/",
        ] {
            let err = validate_redirect(&public, ssrf_target, false, ResourceKind::Html).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "must block SSRF to {ssrf_target}");
        }

        // HTTPS -> HTTP is refused for pages, their parts and media, from any start.
        for kind in [ResourceKind::Html, ResourceKind::Stylesheet, ResourceKind::Image] {
            for started_private in [false, true] {
                let err = validate_redirect(&public, "http://example.com/plain", started_private, kind).unwrap_err();
                assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
                assert_eq!(err.to_string(), format!("{UNSAFE_REDIRECT} http://example.com/plain"));
            }
        }

        // HTTPS -> HTTPS and HTTP -> HTTPS go on.
        let (next, stripped) =
            validate_redirect(&public, "https://www.example.com/plain?utm_source=x&q=ok", false, ResourceKind::Html)
                .unwrap();
        assert_eq!(stripped, 1);
        assert_eq!(next.document(), "https://www.example.com/plain?q=ok");
        assert_eq!(next.fragment.as_deref(), Some("sec"));

        let plain = Url::parse("http://example.com/").unwrap();
        let (up, _) = validate_redirect(&plain, "https://example.com/", false, ResourceKind::Html).unwrap();
        assert!(up.https);

        // Local -> local redirect works cleanly for local dev/test servers.
        let local = Url::parse("http://127.0.0.1:8080/a").unwrap();
        let (next_local, _) =
            validate_redirect(&local, "http://127.0.0.1:8080/b", true, ResourceKind::Html).unwrap();
        assert_eq!(next_local.document(), "http://127.0.0.1:8080/b");

        // Same-host public redirect (e.g. info.cern.ch under VIOLET_NET_HOSTS) works cleanly.
        let cern = Url::parse("http://info.cern.ch/hypertext/WWW/TheProject.html").unwrap();
        let (next_cern, _) =
            validate_redirect(&cern, "second.html?from=first", false, ResourceKind::Html).unwrap();
        assert_eq!(next_cern.document(), "http://info.cern.ch/hypertext/WWW/second.html?from=first");
    }

    #[test]
    fn connections_wait_only_behind_another_app() {
        use crate::pace::{BURST, PER_MIN};
        let mut p = Pace::new();
        assert!((0..500).all(|_| p.take(0).is_none()), "in front");
        p.set_behind(true);
        assert_eq!((0..100).filter(|_| p.take(1_000).is_none()).count() as u64, BURST);
        let wait = p.take(1_000).expect("the rest waits");
        assert_eq!(wait, 60_000 / PER_MIN);
        assert!(p.take(1_000 + wait).is_none() && p.take(1_000 + wait).is_some());
        p.set_behind(false);
        assert!((0..500).all(|_| p.take(1_000).is_none()), "back in front at once");
    }

    #[test]
    fn a_failed_https_load_is_not_retried_over_http() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let seen = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut first = [0u8; 1];
            s.read_exact(&mut first).unwrap();
            let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n");
            drop(s);
            server.set_nonblocking(true).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            (first[0], server.accept().is_ok())
        });
        let url = Url::parse(&format!("https://127.0.0.1:{port}/")).unwrap();
        assert!(load_with_cancel(&url, ResourceKind::Html, None, 0).is_err());
        // 22: a TLS handshake record. Then nothing else.
        assert_eq!(seen.join().unwrap(), (22, false));
    }

    #[test]
    fn a_redirected_request_reaches_no_private_address_over_http_or_https() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let port = server.local_addr().unwrap().port();
        for scheme in ["http", "https"] {
            let url = Url::parse(&format!("{scheme}://127.0.0.1:{port}/")).unwrap();
            let err = if url.https {
                https_request(&url, "GET", &[], None, "*/*", None, 64, true)
            } else {
                http_request(&url, "GET", &[], None, "*/*", None, 64, true)
            }
            .err()
            .unwrap();
            assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "{scheme}");
            assert!(err.to_string().starts_with(PRIVATE_ADDRESS), "{err}");
        }
        assert!(server.accept().is_err(), "nothing connected");

        // Nor over a connection kept from an address the user opened themselves.
        let peer = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = peer.local_addr().unwrap();
        let authority = format!("127.0.0.1:{}", addr.port());
        return_pooled_http(authority.clone(), BufReader::new(TcpStream::connect(addr).unwrap()));
        let url = Url::parse(&format!("http://{authority}/")).unwrap();
        let err = http_request(&url, "GET", &[], None, "*/*", None, 64, true).err().unwrap();
        assert!(err.to_string().starts_with(PRIVATE_ADDRESS), "{err}");
    }

    #[test]
    fn rejects_oversized_header_line_and_unbounded_eof_body() {
        let huge_val = "x".repeat(MAX_HEADER_LINE + 64);
        let resp = format!("HTTP/1.1 200 OK\r\nX-Big: {huge_val}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        let port = spawn_raw_server(vec![resp.into_bytes()]);
        let url = Url::parse(&format!("http://127.0.0.1:{port}/big-hdr")).unwrap();
        assert!(load_uncached(&url, ResourceKind::Html, None, 0).is_err());

        // EOF-delimited body exceeding Stylesheet limit (512 KiB)
        let mut big_eof = b"HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nConnection: close\r\n\r\n".to_vec();
        big_eof.resize(big_eof.len() + MAX_SHEET_BYTES + 1024, b'a');
        let port2 = spawn_raw_server(vec![big_eof]);
        let url2 = Url::parse(&format!("http://127.0.0.1:{port2}/big.css")).unwrap();
        assert!(load_uncached(&url2, ResourceKind::Stylesheet, None, 0).is_err());
    }

    #[test]
    fn submits_url_encoded_post_form() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(String::new()));
        let rec_srv = received.clone();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                *rec_srv.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 9\r\nConnection: close\r\n\r\n<p>ok</p>",
                );
            }
        });

        let url = Url::parse(&format!("http://127.0.0.1:{port}/search")).unwrap();
        let res = post_form(&url, &[("q", "violet os"), ("safe", "1")], None, 0).unwrap();
        assert_eq!(res.page.body, b"<p>ok</p>");
        let req = received.lock().unwrap();
        assert!(req.starts_with("POST /search HTTP/1.1\r\n"));
        assert!(req.contains("Content-Type: application/x-www-form-urlencoded\r\n"));
        assert!(req.ends_with("\r\n\r\nq=violet+os&safe=1"));
    }

    #[test]
    fn parses_content_range_headers() {
        assert_eq!(
            parse_content_range("bytes 0-262143/15830214"),
            Some((Some((0, 262143)), Some(15830214)))
        );
        assert_eq!(
            parse_content_range("BYTES 10-20/*"),
            Some((Some((10, 20)), None))
        );
        assert_eq!(
            parse_content_range("bytes */98765"),
            Some((None, Some(98765)))
        );
        assert_eq!(parse_content_range("bytes 20-10/100"), None);
        assert_eq!(parse_content_range("items 0-5/10"), None);
        assert_eq!(parse_content_range("malformed"), None);
    }

    #[test]
    fn extracts_youtube_innertube_formats_and_unescapes_urls() {
        let json = r#"{
            "playabilityStatus": {"status": "OK"},
            "streamingData": {
                "formats": [
                    {
                        "itag": 22,
                        "url": "https://rr1.googlevideo.com/videoplayback?itag=22\u0026mime=video%2Fmp4",
                        "mimeType": "video/mp4; codecs=\"avc1.64001F, mp4a.40.2\"",
                        "width": 1280,
                        "height": 720,
                        "contentLength": "99999999"
                    },
                    {
                        "itag": 18,
                        "url": "https://rr2.googlevideo.com/videoplayback?expire=1\u0026itag=18\u0026c=ANDROID_VR",
                        "mimeType": "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"",
                        "width": 640,
                        "height": 360,
                        "contentLength": "15830214"
                    }
                ]
            }
        }"#;
        let s = extract_youtube_stream_from_json(json, YT_ANDROID_VR_UA).unwrap();
        assert_eq!(
            s.url.document(),
            "https://rr2.googlevideo.com/videoplayback?expire=1&itag=18&c=ANDROID_VR"
        );
        assert_eq!((s.width, s.height), (640, 360));
        assert_eq!(s.content_length, Some(15830214));
        assert!(s.mime.starts_with("video/mp4"));
        assert_eq!(s.user_agent, YT_ANDROID_VR_UA);

        // Fallback when itag 18 absent
        let fallback_json = r#"{"streamingData":{"formats":[{"itag":22,"url":"https://rr3.googlevideo.com/v?a=1\u0026b=2","mimeType":"video/mp4","width":1280,"height":720}]}}"#;
        let s2 = extract_youtube_stream_from_json(fallback_json, YT_ANDROID_UA).unwrap();
        assert_eq!(s2.width, 1280);
        assert_eq!(s2.url.document(), "https://rr3.googlevideo.com/v?a=1&b=2");

        // Unplayable video surfaces reason
        let err_json = r#"{"playabilityStatus":{"status":"UNPLAYABLE","reason":"Video unavailable"}}"#;
        let err = extract_youtube_stream_from_json(err_json, YT_ANDROID_VR_UA).unwrap_err();
        assert!(err.contains("Video unavailable"), "unexpected err: {err}");

        // Rejects SSRF stream URL
        let ssrf_json = r#"{"streamingData":{"formats":[{"itag":18,"url":"http://127.0.0.1:80/secret.mp4","mimeType":"video/mp4"}]}}"#;
        assert!(extract_youtube_stream_from_json(ssrf_json, YT_ANDROID_VR_UA).is_err());

        // Rejects invalid video IDs
        assert!(resolve_youtube_stream("bad/id").is_err());
        assert!(resolve_youtube_stream("short").is_err());
    }

    #[test]
    fn fetches_http_byte_ranges_with_identity_encoding_and_caps() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen_req = Arc::new(Mutex::new(String::new()));
        let seen_srv = seen_req.clone();
        std::thread::spawn(move || {
            for idx in 0..2 {
                if let Ok((mut s, _)) = listener.accept() {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = [0u8; 4096];
                    let n = s.read(&mut buf).unwrap_or(0);
                    if idx == 0 {
                        *seen_srv.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
                        let _ = s.write_all(
                            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-15/1000\r\nContent-Length: 16\r\nConnection: close\r\n\r\n0123456789ABCDEF",
                        );
                    } else {
                        let _ = s.write_all(
                            b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */1000\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
            }
        });

        let url = Url::parse(&format!("http://127.0.0.1:{port}/video.mp4")).unwrap();
        let (chunk, total) = fetch_range(&url, "TestPlayer/1.0", 0, 15).unwrap();
        assert_eq!(chunk, b"0123456789ABCDEF");
        assert_eq!(total, Some(1000));
        let req = seen_req.lock().unwrap();
        assert!(req.contains("Range: bytes=0-15\r\n"), "req was: {req}");
        assert!(req.contains("Accept-Encoding: identity\r\n"), "req was: {req}");
        assert!(req.contains("User-Agent: TestPlayer/1.0\r\n"), "req was: {req}");

        // 416 returns empty slice + total cleanly for AVIO EOF
        let (eof_chunk, eof_total) = fetch_range(&url, "TestPlayer/1.0", 1000, 1015).unwrap();
        assert!(eof_chunk.is_empty());
        assert_eq!(eof_total, Some(1000));

        // Rejects oversized range (> 1 MiB) and reversed range before hitting network
        assert!(fetch_range(&url, "TestPlayer/1.0", 0, MAX_RANGE_CHUNK_BYTES as u64).is_err());
        assert!(fetch_range(&url, "TestPlayer/1.0", 100, 50).is_err());
    }

    #[test]
    #[ignore]
    fn live_youtube_innertube_and_range_smoke() {
        let stream = resolve_youtube_stream("dQw4w9WgXcQ").expect("resolve live YouTube stream");
        eprintln!(
            "resolved: {}x{} len={:?} mime={} host={}",
            stream.width,
            stream.height,
            stream.content_length,
            stream.mime,
            stream.url.host()
        );
        let (chunk, total) = fetch_range(&stream.url, &stream.user_agent, 0, 65535)
            .expect("fetch first 64 KiB range");
        assert_eq!(chunk.len(), 65536);
        assert_eq!(&chunk[4..8], b"ftyp", "expected MP4 ftyp header");
        assert!(total.is_some_and(|t| t > 1_000_000), "expected total > 1 MB, got {total:?}");
        eprintln!("range 0..65535 verified: ftyp OK, total={total:?}");
    }
}
