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
pub const MAX_PREFS_BYTES: usize = 16 * 1024;
/// Upper bound on serialized `/data/home.layout` mirrored via `twin.home_layout=`.
pub const MAX_HOME_LAYOUT_BYTES: usize = 16 * 1024;
/// Upper bound on a single VBDL1 bundle mirrored over Phone Twin (32 MiB;
/// covers shipped v22 Vulkan game bundles such as 17,104,896-byte `dead-west.vbdl`
/// while staying below Mac `maxAppBytes` = 64 MiB and excluding huge browsers).
pub const MAX_TWIN_BUNDLE_BYTES: u32 = 32 * 1024 * 1024;
/// Maximum raw VBDL1 bytes returned by a single `twin-apps read` call (64 KiB).
pub const MAX_TWIN_BUNDLE_READ_BYTES: usize = 64 * 1024;
/// Explicit sentinel emitted when `/data/home.layout` does not exist on the phone.
pub const HOME_LAYOUT_ABSENT: &str = "-";

/// Action derived from `twin_prefs.blob` for `/data/home.layout`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeLayoutAction {
    Replace(String),
    Unlink,
    Keep,
}

/// Result of planning a `twin_prefs.blob` application against existing `/data/.settings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwinPrefsPlan {
    pub merged_settings: String,
    pub home_layout: HomeLayoutAction,
    pub bumped_rev: u64,
    pub invalid_home_layout: bool,
    pub truncated_settings: bool,
}

/// Storage operations used to apply a preferences plan. Replacement must preserve
/// the existing destination when staging or publishing the new file fails.
pub enum PrefsWrite<'a> {
    Replace(&'a str, &'a [u8]),
    Unlink(&'a str),
    Sync,
}

/// Report success only after every required file operation and durable sync succeeds.
/// Keep the first failed operation visible to the caller so it can retry the snapshot.
pub fn apply_prefs_plan(plan: &TwinPrefsPlan, mut write: impl FnMut(PrefsWrite<'_>) -> bool) -> bool {
    let layout_ok = match &plan.home_layout {
        HomeLayoutAction::Replace(bytes) => write(PrefsWrite::Replace("/data/home.layout", bytes.as_bytes())),
        HomeLayoutAction::Unlink => write(PrefsWrite::Unlink("/data/home.layout")),
        HomeLayoutAction::Keep => true,
    };
    layout_ok
        && write(PrefsWrite::Replace("/data/.settings", plan.merged_settings.as_bytes()))
        && write(PrefsWrite::Sync)
}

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

/// Strict single-segment app name validator for `twin-apps stat/read <name>`.
pub fn is_mirrorable_bundle_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 120 || name.contains('/') {
        return false;
    }
    let mut path = String::with_capacity(6 + name.len());
    path.push_str("/apps/");
    path.push_str(name);
    !matches!(path.as_str(), "/apps/.home" | "/apps/.manifests") && is_mirrorable_app_path(&path)
}

fn collect_mirrorable_entries(raw: &str) -> BTreeMap<&str, &str> {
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
    entries
}

/// Serialize `entries` within `MAX_PREFS_BYTES` in lexicographic key order, reserving budget
/// for priority keys (such as `fp.rev`, `fp.form`, `fp.look`, `fp.theme`) and `keep_priority`
/// entries first so optional tail entries cannot push critical keys out. Returns `(text, truncated)`.
fn serialize_prefs_bounded<'a>(
    entries: &BTreeMap<impl AsRef<str> + Ord, impl AsRef<str>>,
    keep_priority: impl Fn(&str, &str) -> bool,
) -> (String, bool) {
    let mut selected: BTreeMap<&str, &str> = BTreeMap::new();
    let mut used = 0usize;
    let mut truncated = false;
    for (k, v) in entries {
        let (ks, vs) = (k.as_ref(), v.as_ref());
        if keep_priority(ks, vs) {
            let need = ks.len() + 1 + vs.len() + 1;
            if used + need <= MAX_PREFS_BYTES {
                selected.insert(ks, vs);
                used += need;
            } else {
                truncated = true;
            }
        }
    }
    for (k, v) in entries {
        let (ks, vs) = (k.as_ref(), v.as_ref());
        if !keep_priority(ks, vs) {
            let need = ks.len() + 1 + vs.len() + 1;
            if used + need <= MAX_PREFS_BYTES {
                selected.insert(ks, vs);
                used += need;
            } else {
                truncated = true;
            }
        }
    }
    let mut out = String::with_capacity(used);
    for (k, v) in selected {
        out.push_str(k);
        out.push('=');
        out.push_str(v);
        out.push('\n');
    }
    (out, truncated)
}

/// Filter `/data/.settings` into a canonical, deterministic, non-secret opaque
/// preferences blob (`key=value\n` sorted lexicographically by key).
///
/// Defense-in-depth: strips ephemeral IPC keys, security/network/pairing keys,
/// any key with credential/secret tokens, and any value resembling a token,
/// PEM key, JWT, URL with credentials, or high-entropy secret.
pub fn filter_mirrorable_prefs(raw: &str) -> String {
    let entries = collect_mirrorable_entries(raw);
    serialize_prefs_bounded(&entries, |k, _| is_priority_pref_key(k)).0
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
        "twin.",
        // what the OS Store put on this one phone, and since when (apps/open/home/src/changed.rs)
        "osstore.",
    ];
    for p in EXCLUDED_PREFIXES {
        if key_lower.starts_with(p) {
            return true;
        }
    }

    // Custom Home tile names (`fp.names.<app_id>`) use the app identifier as the
    // key suffix. Do not discard names for apps whose id happens to contain words
    // like `wifi`, `bt`, `pin`, or `lock` — only validate suffix syntax and value.
    if let Some(app_id) = key.strip_prefix("fp.names.") {
        let valid_id = !app_id.is_empty()
            && app_id.len() <= 55
            && !app_id.contains("..")
            && app_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        return !valid_id || looks_like_secret_value(value);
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

/// Validates that `s` is a complete single-line JSON object (`{ ... }`) so a truncated
/// `twin.home_layout` payload never overwrites `/data/home.layout` with corrupt JSON.
pub fn is_valid_json_object(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.len() < 2 || trimmed.len() > MAX_HOME_LAYOUT_BYTES {
        return false;
    }
    let bytes = trimmed.as_bytes();
    if bytes.first() != Some(&b'{') || bytes.last() != Some(&b'}') {
        return false;
    }
    let mut stack: Vec<u8> = Vec::new();
    let mut in_str = false;
    let mut escape = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if b < 0x20 && !( !in_str && matches!(b, b' ' | b'\t') ) {
            return false;
        }
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' | b'[' => {
                if stack.len() >= 64 {
                    return false;
                }
                stack.push(if b == b'{' { b'}' } else { b']' });
            }
            b'}' | b']' => {
                if stack.pop() != Some(b) {
                    return false;
                }
                if stack.is_empty() && idx + 1 != bytes.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    !in_str && !escape && stack.is_empty()
}

/// Compacts `/data/home.layout` bytes into a single-line validated JSON object suitable for
/// `twin.home_layout=<json>` export.
pub fn format_home_layout_pref(raw: &[u8]) -> Option<String> {
    if raw.is_empty() || raw.len() > MAX_HOME_LAYOUT_BYTES {
        return None;
    }
    let text = core::str::from_utf8(raw).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    let mut one_line = String::with_capacity(text.len());
    let mut in_str = false;
    let mut escape = false;
    for b in text.bytes() {
        if in_str {
            if b == b'\n' || b == b'\r' {
                return None;
            }
            one_line.push(b as char);
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            if matches!(b, b'\r' | b'\n') {
                continue;
            }
            if b == b'"' {
                in_str = true;
            }
            one_line.push(b as char);
        }
    }
    is_valid_json_object(&one_line).then_some(one_line)
}

fn is_priority_pref_key(k: &str) -> bool {
    matches!(
        k,
        "fp.rev"
            | "fp.form"
            | "fp.look"
            | "fp.theme"
            | "fp.appearance"
            | "fp.ground"
            | "fp.box"
            | "fp.iconTheme"
            | "fp.icons"
            | "fp.v"
    )
}

/// Parse `twin_prefs.blob` and merge mirrored preferences with local/excluded keys in
/// `existing_settings`. Empty `blob` resets `/data/home.layout` (`Unlink`), explicit
/// `twin.home_layout=` / `twin.home_layout=-` unlinks it, valid JSON replaces it, and a
/// non-empty blob omitting `twin.home_layout=` preserves any existing `/data/home.layout`.
pub fn plan_twin_prefs_apply(existing_settings: &str, blob: &[u8]) -> TwinPrefsPlan {
    let mut entries: BTreeMap<String, String> = BTreeMap::new();
    let mut old_rev: u64 = 0;
    for line in existing_settings.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        if k == "fp.rev" {
            old_rev = old_rev.max(v.trim().parse::<u64>().unwrap_or(0));
        }
        if is_excluded_pref_entry(k, v) {
            entries.insert(String::from(k), String::from(v));
        }
    }

    let mut new_rev: u64 = 0;
    let mut home_layout = if blob.is_empty() {
        HomeLayoutAction::Unlink
    } else {
        HomeLayoutAction::Keep
    };
    let mut invalid_home_layout = false;

    if let Ok(raw) = core::str::from_utf8(blob) {
        let mut prefs_only = String::with_capacity(raw.len());
        for line in raw.lines() {
            if let Some(layout_raw) = line.strip_prefix("twin.home_layout=") {
                let trimmed = layout_raw.trim();
                if trimmed.is_empty() || trimmed == HOME_LAYOUT_ABSENT {
                    home_layout = HomeLayoutAction::Unlink;
                    invalid_home_layout = false;
                } else if is_valid_json_object(trimmed) {
                    home_layout = HomeLayoutAction::Replace(String::from(trimmed));
                    invalid_home_layout = false;
                } else {
                    invalid_home_layout = true;
                }
                continue;
            }
            prefs_only.push_str(line);
            prefs_only.push('\n');
        }
        for (k, v) in collect_mirrorable_entries(&prefs_only) {
            if k == "fp.rev" {
                new_rev = new_rev.max(v.trim().parse::<u64>().unwrap_or(0));
            }
            entries.insert(String::from(k), String::from(v));
        }
    }

    // Prevent Preview's QEMU schema migrations (< 12, < 15, < 20 in `look.rs`) from
    // overwriting mirrored phone preferences (where physical phones stop at `fp.v=19`).
    if !blob.is_empty() && entries.keys().any(|k| k.starts_with("fp.") && k != "fp.rev") {
        let cur_v = entries.get("fp.v").and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
        if cur_v < 20 {
            entries.insert(String::from("fp.v"), String::from("20"));
        }
    }

    let bumped_rev = old_rev.max(new_rev).saturating_add(1);
    let mut rev_str = String::new();
    push_u64(&mut rev_str, bumped_rev);
    entries.insert(String::from("fp.rev"), rev_str.clone());
    match home_layout {
        HomeLayoutAction::Replace(_) => { entries.insert(String::from("twin.layout_rev"), rev_str); }
        HomeLayoutAction::Unlink => { entries.remove("twin.layout_rev"); }
        HomeLayoutAction::Keep => {}
    }


    let (merged, truncated_settings) = serialize_prefs_bounded(&entries, |k, v| {
        is_priority_pref_key(k) || is_excluded_pref_entry(k, v)
    });

    TwinPrefsPlan {
        merged_settings: merged,
        home_layout,
        bumped_rev,
        invalid_home_layout,
        truncated_settings,
    }
}
