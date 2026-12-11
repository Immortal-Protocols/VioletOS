//! Phone Twin OS boundary state: monotonic `state_generation`, `base_commit`
//! resolution, `/apps/` mirror path filtering, and strict secret-excluding
//! shared preferences filtering (`/data/.settings`).
//!
//! Zero schema coupling: this module never hardcodes app names, Home layout
//! keys, or feature schemas. It operates purely on generic storage boundaries
//! and defense-in-depth secret/transient exclusions.
#![allow(dead_code)]

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// Runtime dot-file persisting `state_generation` across reboots (invisible to apps).
pub const TWIN_GEN_FILE: &str = "/data/.twin-gen";
/// Read-only initfs file holding the baked OS git commit SHA.
pub const COMMIT_FILE: &str = "/etc/violet-commit";
/// Upper bound on mirrored preferences payload (matches `/data/.settings`).
pub const MAX_PREFS_BYTES: usize = 4096;

/// Monotonic generation counter for Phone Twin storage boundaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwinState {
    generation: u64,
    last_mirrored_prefs: Option<String>,
}

impl Default for TwinState {
    fn default() -> Self {
        Self::new()
    }
}

impl TwinState {
    pub const fn new() -> Self {
        Self { generation: 1, last_mirrored_prefs: None }
    }

    /// Restore persisted generation after `/data` opens, clamping to at least 1
    /// and never regressing below the current in-memory generation.
    pub fn load(&mut self, raw: Option<&str>) {
        if let Some(text) = raw {
            if let Ok(parsed) = text.trim().parse::<u64>() {
                if parsed > self.generation {
                    self.generation = parsed;
                }
            }
        }
        if self.generation == 0 {
            self.generation = 1;
        }
    }

    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Monotonically advance generation (saturating, never 0).
    pub fn bump(&mut self) -> u64 {
        self.generation = self.generation.saturating_add(1).max(1);
        self.generation
    }

    /// Seed the baseline canonical mirrorable preferences snapshot at boot so
    /// subsequent `/data/.settings` writes only bump generation when a mirrorable
    /// preference actually changes.
    pub fn seed_mirrored_prefs(&mut self, canonical_prefs: &str) {
        self.last_mirrored_prefs = Some(String::from(canonical_prefs));
    }

    /// Compare a new canonical mirrorable preferences snapshot against the last
    /// observed snapshot. Returns `true` iff the mirrored prefs changed.
    pub fn update_mirrored_prefs(&mut self, canonical_prefs: &str) -> bool {
        if self.last_mirrored_prefs.as_deref() == Some(canonical_prefs) {
            return false;
        }
        self.last_mirrored_prefs = Some(String::from(canonical_prefs));
        true
    }

    /// Format generation for persistence in `/data/.twin-gen`.
    pub fn format_persisted(&self) -> String {
        let mut s = String::new();
        push_u64(&mut s, self.generation);
        s.push('\n');
        s
    }
}

/// Classification of a storage mutation path for the Phone Twin generation boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwinPathKind {
    /// Not part of the Phone Twin mirror boundary (e.g. `/tmp/*`, `/data/.twin-gen`).
    Ignored,
    /// Directly mirrored boundary file (`/data/home.layout` or mirrorable `/apps/*`).
    Tracked,
    /// `/data/.settings`: bumps generation only when `filter_mirrorable_prefs` changes.
    Settings,
}

/// Classify a VFS path at the storage mutation boundary.
pub fn classify_twin_path(path: &str) -> TwinPathKind {
    if path == "/data/.settings" {
        TwinPathKind::Settings
    } else if path == "/data/home.layout" || is_mirrorable_app_path(path) {
        TwinPathKind::Tracked
    } else {
        TwinPathKind::Ignored
    }
}

/// Resolve `base_commit`: prefer a valid commit SHA / fingerprint from
/// `/etc/violet-commit`, otherwise fall back to 64-char hex `base_os_digest`.
pub fn resolve_base_commit(commit_file: Option<&[u8]>, base_os_digest: &[u8; 32]) -> String {
    if let Some(bytes) = commit_file {
        if let Ok(text) = core::str::from_utf8(bytes) {
            let trimmed = text.trim();
            if (7..=64).contains(&trimmed.len())
                && trimmed != "unknown"
                && trimmed.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            {
                return String::from(trimmed);
            }
        }
    }
    encode_hex(base_os_digest)
}

/// Strict path validator for the `/apps/` mirror boundary.
///
/// Accepts clean `/apps/<name>` paths without traversal, unknown dotfiles,
/// transient/staging suffixes, or private key/secret suffixes, excludes
/// `/apps/agent` itself, and explicitly allows `/apps/.home` and
/// `/apps/.manifests` metadata files.
pub fn is_mirrorable_app_path(path: &str) -> bool {
    let Some(rel) = path.strip_prefix("/apps/") else {
        return false;
    };
    if rel.is_empty() || rel.len() > 128 {
        return false;
    }
    if rel.bytes().any(|b| b == 0 || b == b'\\' || b < 0x20 || b == 0x7f) {
        return false;
    }
    if path == "/apps/agent" {
        return false;
    }
    if matches!(path, "/apps/.home" | "/apps/.manifests") {
        return true;
    }
    // Validate every path segment: no empty segments (`//`), no `.` or `..`, no dotfiles.
    let mut last_seg = "";
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.starts_with('.') {
            return false;
        }
        last_seg = seg;
    }
    let lower = to_ascii_lower(last_seg);
    const EXCLUDED_SUFFIXES: &[&str] = &[
        ".tmp",
        ".temp",
        ".part",
        ".partial",
        ".staging",
        ".stage",
        ".bak",
        ".old",
        ".new",
        ".swp",
        ".swo",
        ".lock",
        ".key",
        ".pem",
        ".p8",
        ".p12",
        ".pfx",
        ".jks",
        ".keystore",
        ".sec",
        ".secret",
        ".token",
        ".cred",
        ".creds",
        ".env",
        ".private",
    ];
    for suf in EXCLUDED_SUFFIXES {
        if lower.ends_with(suf) {
            return false;
        }
    }
    true
}

/// Filter `/data/.settings` into a canonical, deterministic, non-secret opaque
/// preferences blob (`key=value\n` sorted lexicographically by key).
///
/// Defense-in-depth: strips ephemeral IPC keys, security/network/pairing keys,
/// any key with credential/secret tokens, and any value resembling a token,
/// PEM key, JWT, URL with credentials, or high-entropy secret.
pub fn filter_mirrorable_prefs(raw: &str) -> String {
    let mut entries: BTreeMap<&str, &str> = BTreeMap::new();
    for line in raw.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.is_empty() || key.len() > 64 || value.len() > 256 {
            continue;
        }
        if is_excluded_pref_entry(key, value) {
            entries.remove(key);
            continue;
        }
        entries.insert(key, value);
    }
    let mut out = String::new();
    for (k, v) in entries {
        if out.len() + k.len() + 1 + v.len() + 1 > MAX_PREFS_BYTES {
            break;
        }
        out.push_str(k);
        out.push('=');
        out.push_str(v);
        out.push('\n');
    }
    out
}

/// Returns `true` if a preference entry must NEVER be mirrored off the phone.
pub fn is_excluded_pref_entry(key: &str, value: &str) -> bool {
    let key_lower = to_ascii_lower(key);

    // 1. Exclude ephemeral IPC, network, security, system, and pairing namespaces.
    const EXCLUDED_PREFIXES: &[&str] = &[
        "agent.",
        "ui.",
        "sound.",
        "net.",
        "wifi.",
        "bt.",
        "bluetooth.",
        "shield.",
        "security.",
        "auth.",
        "crypto.",
        "key.",
        "keys.",
        "secret.",
        "cred.",
        "token.",
        "pair.",
        "overlay.",
        "ota.",
        "update.",
        "sys.",
        "relay.",
        "stun.",
        "cellular.",
        "sim.",
    ];
    for p in EXCLUDED_PREFIXES {
        if key_lower.starts_with(p) {
            return true;
        }
    }

    // 2. Tokenize key on `.`, `_`, `-`, and camelCase boundaries, and reject any
    //    sensitive/credential/security token.
    let tokens = split_key_tokens(key);
    const SENSITIVE_TOKENS: &[&str] = &[
        "secret",
        "secrets",
        "token",
        "tokens",
        "pass",
        "passwd",
        "password",
        "passcode",
        "pin",
        "auth",
        "oauth",
        "cred",
        "creds",
        "credential",
        "credentials",
        "jwt",
        "bearer",
        "cookie",
        "cookies",
        "session",
        "priv",
        "private",
        "seed",
        "mnemonic",
        "pubkey",
        "privkey",
        "apikey",
        "masterkey",
        "rootkey",
        "sshkey",
        "accesskey",
        "secretkey",
        "authkey",
        "enckey",
        "signing",
        "hmac",
        "cert",
        "certs",
        "certificate",
        "wifi",
        "ssid",
        "psk",
        "network",
        "networks",
        "relay",
        "stun",
        "proxy",
        "shield",
        "grant",
        "grants",
        "lock",
        "unlock",
        "bluetooth",
        "bt",
        "pair",
        "pairing",
        "paired",
        "enroll",
        "enrolled",
        "publish",
        "publisher",
        "encrypt",
        "decrypt",
        "cipher",
        "nonce",
        "salt",
        "ssh",
        "tls",
        "ssl",
    ];
    let mut has_key_token = false;
    let mut has_key_qualifier = false;
    for tok in &tokens {
        let t = tok.as_str();
        if SENSITIVE_TOKENS.contains(&t) {
            return true;
        }
        if t == "key" || t == "keys" {
            has_key_token = true;
        }
        if matches!(
            t,
            "api" | "access" | "enc" | "dec" | "pub" | "sign" | "master" | "root" | "client" | "server" | "host" | "peer" | "mac" | "device" | "user" | "account" | "wallet" | "vault"
        ) {
            has_key_qualifier = true;
        }
    }
    if has_key_token && has_key_qualifier {
        return true;
    }

    // 3. Value inspection: reject PEM blocks, JWTs, known API token prefixes,
    //    URLs with embedded credentials, or long high-entropy hex/base64 runs.
    if looks_like_secret_value(value) {
        return true;
    }

    false
}

fn looks_like_secret_value(value: &str) -> bool {
    let v = value.trim();
    if v.is_empty() {
        return false;
    }
    if v.contains("-----BEGIN") || v.contains("-----END") {
        return true;
    }
    // JWT: `eyJ...` containing a dot.
    if v.starts_with("eyJ") && v.contains('.') {
        return true;
    }
    // Common API key / token prefixes.
    const SECRET_PREFIXES: &[&str] = &[
        "sk-",
        "sk_",
        "pk_",
        "rk_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "xoxr-",
        "AIza",
        "AKIA",
        "ASIA",
        "Bearer ",
        "Basic ",
    ];
    for p in SECRET_PREFIXES {
        if v.starts_with(p) {
            return true;
        }
    }
    // URL with embedded userinfo credentials (e.g. `https://user:pass@host`).
    if let Some(pos) = v.find("://") {
        let rest = &v[pos + 3..];
        let authority = rest.split('/').next().unwrap_or(rest);
        if authority.contains('@') {
            return true;
        }
    }
    // Long continuous hex (32+ hex chars) or high-entropy base64url token (32+ chars with mixed classes).
    let mut hex_run = 0usize;
    let mut b64_run = 0usize;
    let mut has_upper = false;
    let mut has_lower = false;
    let mut has_digit = false;
    for b in v.bytes() {
        if b.is_ascii_hexdigit() {
            hex_run += 1;
            if hex_run >= 32 {
                return true;
            }
        } else {
            hex_run = 0;
        }
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'+' | b'/' | b'=') {
            b64_run += 1;
            has_upper |= b.is_ascii_uppercase();
            has_lower |= b.is_ascii_lowercase();
            has_digit |= b.is_ascii_digit();
            if b64_run >= 32 && has_upper && has_lower && has_digit {
                return true;
            }
        } else {
            b64_run = 0;
            has_upper = false;
            has_lower = false;
            has_digit = false;
        }
    }
    false
}

fn to_ascii_lower(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        out.push(b.to_ascii_lowercase() as char);
    }
    out
}

/// Split `key` on `.`, `_`, `-`, and camelCase boundaries, returning lowercase tokens.
fn split_key_tokens(key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower_or_digit = false;
    for b in key.bytes() {
        if matches!(b, b'.' | b'_' | b'-' | b'/' | b':') {
            if !cur.is_empty() {
                out.push(core::mem::take(&mut cur));
            }
            prev_lower_or_digit = false;
            continue;
        }
        if b.is_ascii_uppercase() && prev_lower_or_digit && !cur.is_empty() {
            out.push(core::mem::take(&mut cur));
        }
        cur.push(b.to_ascii_lowercase() as char);
        prev_lower_or_digit = b.is_ascii_lowercase() || b.is_ascii_digit();
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn push_u64(out: &mut String, mut n: u64) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    while n > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    for &b in &buf[i..] {
        out.push(b as char);
    }
}
