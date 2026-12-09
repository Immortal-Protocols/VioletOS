//! Direct GitHub catalog discovery, ELF release download, verification, and
//! on-device installation via `/dev/violet/sys` (`install-app`).
//!
//! Uses only `std` + `violet::http` (rustls + webpki-roots) so `store` adds
//! zero external crates to `boot.img`.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

pub const SEARCH_URL: &str =
    "https://api.github.com/search/repositories?q=topic:violetos&sort=stars&order=desc&per_page=100";
pub const MAX_ELF_BYTES: usize = 8 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;
const CACHE_FILE: &str = "/data/store";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetArch {
    Aarch64,
    Armv7,
}

impl TargetArch {
    pub const fn current() -> Self {
        #[cfg(target_arch = "arm")]
        {
            TargetArch::Armv7
        }
        #[cfg(not(target_arch = "arm"))]
        {
            TargetArch::Aarch64
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepoKind {
    Games,
    Tools,
    Media,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteRepo {
    pub full_name: String,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub stars: u32,
    pub topics: Vec<String>,
    pub default_branch: String,
    pub pkg_id: String,
    pub title: String,
    pub kind: RepoKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallStage {
    Checking,
    Downloading,
    Installing,
}

#[derive(Clone, Debug)]
pub enum InstallOutcome {
    Ok {
        key: String,
        pkg_id: String,
    },
    NoRelease {
        key: String,
        repo: String,
        reason: String,
    },
    Error {
        key: String,
        message: String,
    },
}

pub enum WorkerMsg {
    Catalog(Result<Vec<RemoteRepo>, String>),
    InstallProgress { key: String, stage: InstallStage },
    InstallDone(InstallOutcome),
}

// ---------------------------------------------------------------- repository & package naming

/// Normalize `"https://github.com/owner/repo.git/"` or `"owner/repo"` into `"owner/repo"`.
pub fn normalize_repo(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    loop {
        let lower = s.to_ascii_lowercase();
        if lower.starts_with("https://") {
            s = &s[8..];
        } else if lower.starts_with("http://") {
            s = &s[7..];
        } else if lower.starts_with("www.github.com/") {
            s = &s[15..];
        } else if lower.starts_with("github.com/") {
            s = &s[11..];
        } else {
            break;
        }
    }
    s = s.trim_matches('/');
    if let Some(stripped) = s.strip_suffix(".git") {
        s = stripped;
    }
    s = s.trim_matches('/');
    let mut parts = s.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let sound = |p: &str| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && p.bytes()
                .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'.' | b'_'))
    };
    (sound(owner) && sound(repo)).then(|| format!("{owner}/{repo}"))
}

fn is_reserved_pkg(id: &str) -> bool {
    matches!(id, "python" | "agent" | "home" | "store" | "settings")
}

/// Derive a valid VioletOS package ID (`1..=12` chars of `a-z0-9_-`, never reserved)
/// matching `runtime/open/appstore.rs::NEW_NAME` and `KNOWN` catalog IDs.
pub fn derive_pkg_id(full_name: &str, repo_name: &str) -> Option<String> {
    let lower_full = full_name.to_ascii_lowercase();
    let lower_repo = repo_name.to_ascii_lowercase();
    let mapped = match lower_full.as_str() {
        "ladybirdbrowser/ladybird" => Some("ladybird"),
        "nskpaun/skybreak-arena" => Some("skybreak"),
        "nskpaun/violet-app-store" => Some("app-store"),
        _ => match lower_repo.as_str() {
            "skybreak-arena" => Some("skybreak"),
            "violetos-moonlander" => Some("moonlander"),
            "violetos-hypernova" => Some("hypernova"),
            "violetos-orbit" => Some("orbit"),
            "violetos-stack" => Some("stack"),
            "violetos-bastion" => Some("bastion"),
            "violetos-violetcity" => Some("violetcity"),
            "violetos-obskura" => Some("obskura"),
            "violetos-meld" => Some("meld"),
            "violetos-afterglow" => Some("afterglow"),
            "violetos-kino" => Some("kino"),
            "violetos-locomo" => Some("locomo"),
            "violet-app-store" => Some("app-store"),
            _ => None,
        },
    };
    if let Some(id) = mapped {
        return Some(id.to_string());
    }
    let stripped = lower_repo
        .strip_prefix("violetos-")
        .or_else(|| lower_repo.strip_prefix("violet-"))
        .unwrap_or(&lower_repo);
    let mut slug = String::with_capacity(12);
    for b in stripped.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_' {
            slug.push(b as char);
        } else if b == b'.' || b == b' ' {
            if !slug.ends_with('-') && !slug.is_empty() {
                slug.push('-');
            }
        }
        if slug.len() == 12 {
            break;
        }
    }
    let trimmed = slug.trim_matches(|c| c == '-' || c == '_').to_string();
    if trimmed.is_empty() || trimmed.len() > 12 || is_reserved_pkg(&trimmed) {
        return None;
    }
    Some(trimmed)
}

pub fn clean_title(raw: &str, fallback: &str) -> String {
    let s: String = raw
        .chars()
        .filter(|c| !c.is_control() && *c != '\t' && *c != '\n')
        .collect();
    let trimmed = s.trim();
    let base = if trimmed.is_empty() { fallback } else { trimmed };
    base.chars().take(23).collect()
}

pub fn derive_title(repo_name: &str, pkg_id: &str) -> String {
    match pkg_id {
        "moonlander" => return "Moon Lander".into(),
        "violetcity" => return "Violet City".into(),
        "wifispeed" => return "WifiSpeed".into(),
        "app-store" => return "Violet App Store".into(),
        _ => {}
    }
    let cleaned = repo_name
        .strip_prefix("violetos-")
        .or_else(|| repo_name.strip_prefix("violetOS-"))
        .or_else(|| repo_name.strip_prefix("violet-"))
        .unwrap_or(repo_name);
    let words: Vec<String> = cleaned
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(first) => first.to_uppercase().collect::<String>() + ch.as_str(),
                None => String::new(),
            }
        })
        .collect();
    let joined = if words.is_empty() {
        pkg_id.to_string()
    } else {
        words.join(" ")
    };
    clean_title(&joined, pkg_id)
}

pub fn classify_kind(repo_name: &str, pkg_id: &str, description: &str, topics: &[String]) -> RepoKind {
    let hay = format!(
        "{} {} {} {}",
        repo_name.to_ascii_lowercase(),
        pkg_id.to_ascii_lowercase(),
        description.to_ascii_lowercase(),
        topics.join(" ").to_ascii_lowercase()
    );
    const GAME_KEYS: &[&str] = &[
        "hypernova", "moonlander", "skybreak", "violetcity", "orbit", "stack", "bastion",
        "meld", "chess", "arena", "shooter", "arcade", "game", "lander", "puzzle",
        "marble", "race", "circuit",
    ];
    if GAME_KEYS.iter().any(|k| hay.contains(k)) {
        return RepoKind::Games;
    }
    const MEDIA_KEYS: &[&str] = &[
        "afterglow", "kino", "locomo", "obskura", "camera", "video", "cinema", "movie",
        "music", "audio", "player", "hls", "stream", "photo", "sketch", "paint", "draw",
    ];
    if MEDIA_KEYS.iter().any(|k| hay.contains(k)) {
        return RepoKind::Media;
    }
    RepoKind::Tools
}

// ---------------------------------------------------------------- lightweight JSON parser

pub mod json {
    #[derive(Clone, Debug, PartialEq)]
    pub enum Val {
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<Val>),
        Obj(Vec<(String, Val)>),
    }

    impl Val {
        pub fn get(&self, key: &str) -> Option<&Val> {
            match self {
                Val::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                _ => None,
            }
        }
        pub fn as_str(&self) -> Option<&str> {
            match self {
                Val::Str(s) => Some(s.as_str()),
                _ => None,
            }
        }
        pub fn as_u64(&self) -> Option<u64> {
            match self {
                Val::Num(n) if *n >= 0.0 => Some(*n as u64),
                _ => None,
            }
        }
        pub fn as_arr(&self) -> Option<&[Val]> {
            match self {
                Val::Arr(a) => Some(a.as_slice()),
                _ => None,
            }
        }
    }

    struct Parser<'a> {
        b: &'a [u8],
        i: usize,
    }

    impl<'a> Parser<'a> {
        fn ws(&mut self) {
            while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
        }
        fn peek(&mut self) -> Option<u8> {
            self.ws();
            self.b.get(self.i).copied()
        }
        fn next(&mut self) -> Option<u8> {
            let c = self.b.get(self.i).copied()?;
            self.i += 1;
            Some(c)
        }
        fn expect(&mut self, want: u8) -> Result<(), String> {
            self.ws();
            match self.next() {
                Some(c) if c == want => Ok(()),
                _ => Err(format!("expected '{}' at {}", want as char, self.i)),
            }
        }
        fn parse_str(&mut self) -> Result<String, String> {
            self.expect(b'"')?;
            let mut out = String::new();
            while let Some(c) = self.next() {
                if c == b'"' {
                    return Ok(out);
                }
                if c == b'\\' {
                    let esc = self.next().ok_or("unterminated escape")?;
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
                            let code = self.hex4()?;
                            if (0xD800..=0xDBFF).contains(&code)
                                && self.b.get(self.i..self.i + 2) == Some(b"\\u")
                            {
                                self.i += 2;
                                let low = self.hex4()?;
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let cp = 0x10000
                                        + (((u32::from(code) - 0xD800) << 10)
                                            | (u32::from(low) - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                        continue;
                                    }
                                }
                            }
                            out.push(char::from_u32(u32::from(code)).unwrap_or('\u{FFFD}'));
                        }
                        other => return Err(format!("bad escape \\{}", other as char)),
                    }
                } else if c < 0x80 {
                    out.push(c as char);
                } else {
                    let start = self.i - 1;
                    let width = if c & 0xE0 == 0xC0 {
                        2
                    } else if c & 0xF0 == 0xE0 {
                        3
                    } else {
                        4
                    };
                    let end = (start + width).min(self.b.len());
                    let s = std::str::from_utf8(&self.b[start..end])
                        .map_err(|_| "invalid utf8")?;
                    out.push_str(s);
                    self.i = end;
                }
            }
            Err("unterminated string".into())
        }
        fn hex4(&mut self) -> Result<u16, String> {
            let slice = self
                .b
                .get(self.i..self.i + 4)
                .ok_or("truncated \\u escape")?;
            self.i += 4;
            let s = std::str::from_utf8(slice).map_err(|_| "bad \\u")?;
            u16::from_str_radix(s, 16).map_err(|_| "bad \\u hex".into())
        }
        fn parse_num(&mut self) -> Result<Val, String> {
            let start = self.i;
            if self.b.get(self.i) == Some(&b'-') {
                self.i += 1;
            }
            while self.i < self.b.len()
                && matches!(
                    self.b[self.i],
                    b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'
                )
            {
                self.i += 1;
            }
            let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad num")?;
            let n = s.parse::<f64>().map_err(|_| format!("bad number {s}"))?;
            Ok(Val::Num(n))
        }
        fn parse_val(&mut self) -> Result<Val, String> {
            match self.peek().ok_or("unexpected eof")? {
                b'{' => {
                    self.i += 1;
                    let mut pairs = Vec::new();
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                        return Ok(Val::Obj(pairs));
                    }
                    loop {
                        let k = self.parse_str()?;
                        self.expect(b':')?;
                        let v = self.parse_val()?;
                        pairs.push((k, v));
                        match self.peek() {
                            Some(b',') => self.i += 1,
                            Some(b'}') => {
                                self.i += 1;
                                break;
                            }
                            _ => return Err("expected , or }".into()),
                        }
                    }
                    Ok(Val::Obj(pairs))
                }
                b'[' => {
                    self.i += 1;
                    let mut items = Vec::new();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        return Ok(Val::Arr(items));
                    }
                    loop {
                        items.push(self.parse_val()?);
                        match self.peek() {
                            Some(b',') => self.i += 1,
                            Some(b']') => {
                                self.i += 1;
                                break;
                            }
                            _ => return Err("expected , or ]".into()),
                        }
                    }
                    Ok(Val::Arr(items))
                }
                b'"' => self.parse_str().map(Val::Str),
                b't' if self.b.get(self.i..self.i + 4) == Some(b"true") => {
                    self.i += 4;
                    Ok(Val::Bool(true))
                }
                b'f' if self.b.get(self.i..self.i + 5) == Some(b"false") => {
                    self.i += 5;
                    Ok(Val::Bool(false))
                }
                b'n' if self.b.get(self.i..self.i + 4) == Some(b"null") => {
                    self.i += 4;
                    Ok(Val::Null)
                }
                b'-' | b'0'..=b'9' => self.parse_num(),
                c => Err(format!("unexpected byte {}", c as char)),
            }
        }
    }

    pub fn parse(bytes: &[u8]) -> Result<Val, String> {
        let mut p = Parser { b: bytes, i: 0 };
        p.parse_val()
    }

    pub fn push_escaped(out: &mut String, s: &str) {
        out.push('"');
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if c.is_control() => {
                    out.push_str(&format!("\\u{:04x}", c as u32));
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
}

// ---------------------------------------------------------------- SHA-256 & ELF verification

/// Pure-Rust FIPS 180-4 SHA-256 returning 64 lowercase hex characters.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

/// Validate ELF magic, endianness, class, machine architecture, and 8 MiB limit.
pub fn verify_elf(bytes: &[u8], arch: TargetArch) -> Result<(), &'static str> {
    if bytes.is_empty() || bytes.len() > MAX_ELF_BYTES {
        return Err("Binary exceeds 8 MiB limit");
    }
    if bytes.len() < 64 || &bytes[..4] != b"\x7fELF" {
        return Err("Download is not an ELF binary");
    }
    if bytes[5] != 1 {
        return Err("ELF is not little-endian");
    }
    let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    match arch {
        TargetArch::Aarch64 => {
            if bytes[4] != 2 || machine != 183 {
                return Err("Binary is not an AArch64 ELF");
            }
        }
        TargetArch::Armv7 => {
            if bytes[4] != 1 || machine != 40 {
                return Err("Binary is not an ARMv7 ELF");
            }
        }
    }
    Ok(())
}

/// Append a `VMF1` manifest trailer after `program` (`body + len_u16_le + "VMF1"`),
/// matching `runtime/open/policy.rs::envelope` and `tools/build_initfs.py`.
pub fn wrap_vmf1(program: &[u8], manifest: &str) -> Option<Vec<u8>> {
    let mut body = String::new();
    for line in manifest.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            body.push_str(trimmed);
            body.push('\n');
        }
    }
    if body.len() > u16::MAX as usize {
        return None;
    }
    let mut out = Vec::with_capacity(program.len() + body.len() + 6);
    out.extend_from_slice(program);
    out.extend_from_slice(body.as_bytes());
    out.extend_from_slice(&(body.len() as u16).to_le_bytes());
    out.extend_from_slice(b"VMF1");
    Some(out)
}

/// Validate and normalize a Python `main.py` app payload (`#!/bin/python3` or
/// `#!/usr/bin/env python3`), appending a `VMF1` trailer when `manifest` has lines.
pub fn prepare_python_program(raw: &[u8], manifest: Option<&str>) -> Option<Vec<u8>> {
    if raw.is_empty() || raw.len() > MAX_ELF_BYTES {
        return None;
    }
    let text = std::str::from_utf8(raw).ok()?;
    if text.trim_start().starts_with('<') {
        return None;
    }
    let normalized = if let Some(rest) = text.strip_prefix("#!/usr/bin/env python3") {
        if !rest.is_empty() && !rest.starts_with(['\n', '\r', ' ', '\t']) {
            return None;
        }
        let mut out = Vec::with_capacity("#!/bin/python3".len() + rest.len());
        out.extend_from_slice(b"#!/bin/python3");
        out.extend_from_slice(rest.as_bytes());
        out
    } else if let Some(rest) = text.strip_prefix("#!/bin/python3") {
        if !rest.is_empty() && !rest.starts_with(['\n', '\r', ' ', '\t']) {
            return None;
        }
        raw.to_vec()
    } else {
        return None;
    };
    let payload = match manifest {
        Some(m) if m.lines().any(|l| !l.trim().is_empty()) => wrap_vmf1(&normalized, m)?,
        _ => normalized,
    };
    if payload.len() > MAX_ELF_BYTES {
        return None;
    }
    Some(payload)
}

// ---------------------------------------------------------------- GitHub JSON parsing & asset picking

pub fn parse_search_json(bytes: &[u8]) -> Result<Vec<RemoteRepo>, String> {
    let root = json::parse(bytes).map_err(|_| "Malformed GitHub JSON".to_string())?;
    let items = root
        .get("items")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "Missing items in GitHub response".to_string())?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(full_name) = item.get("full_name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some((owner_fallback, name_fallback)) = full_name.split_once('/') else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(name_fallback)
            .to_string();
        let owner = item
            .get("owner")
            .and_then(|o| o.get("login"))
            .and_then(|v| v.as_str())
            .unwrap_or(owner_fallback)
            .to_string();
        let Some(pkg_id) = derive_pkg_id(full_name, &name) else {
            continue;
        };
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let stars = item
            .get("stargazers_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let default_branch = item
            .get("default_branch")
            .and_then(|v| v.as_str())
            .unwrap_or("main")
            .to_string();
        let topics: Vec<String> = item
            .get("topics")
            .and_then(|v| v.as_arr())
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| t.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let kind = classify_kind(&name, &pkg_id, &description, &topics);
        let title = derive_title(&name, &pkg_id);
        out.push(RemoteRepo {
            full_name: full_name.to_string(),
            name,
            owner,
            description,
            stars,
            topics,
            default_branch,
            pkg_id,
            title,
            kind,
        });
    }
    Ok(out)
}

pub fn pick_release_asset(
    releases_json: &[u8],
    pkg_id: &str,
    arch: TargetArch,
) -> Result<Option<ReleaseAsset>, String> {
    let root = json::parse(releases_json).map_err(|_| "Invalid GitHub releases JSON".to_string())?;
    let Some(releases) = root.as_arr() else {
        return Ok(None);
    };
    let pkg_lower = pkg_id.to_ascii_lowercase();
    for rel in releases {
        let Some(assets) = rel.get("assets").and_then(|v| v.as_arr()) else {
            continue;
        };
        let mut best: Option<(i32, ReleaseAsset)> = None;
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let size = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            if name.is_empty() || url.is_empty() || size == 0 || size > MAX_ELF_BYTES as u64 {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if !lower.ends_with(".elf") {
                continue;
            }
            let is_arm64 = lower.contains("aarch64") || lower.contains("arm64");
            let is_arm32 = lower.contains("armv7")
                || lower.contains("arm32")
                || lower.contains("armhf")
                || lower.contains("aarch32");
            let is_x86 = lower.contains("x86_64") || lower.contains("amd64");
            if is_x86 {
                continue;
            }
            match arch {
                TargetArch::Aarch64 if is_arm32 && !is_arm64 => continue,
                TargetArch::Armv7 if is_arm64 && !is_arm32 => continue,
                _ => {}
            }
            let mut score = 6i32;
            match arch {
                TargetArch::Aarch64 if is_arm64 => score += 10,
                TargetArch::Armv7 if is_arm32 => score += 10,
                _ => {}
            }
            if lower.contains("violet") {
                score += 3;
            }
            if lower == pkg_lower || lower.starts_with(&pkg_lower) {
                score += 4;
            }
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((
                    score,
                    ReleaseAsset {
                        name: name.to_string(),
                        url: url.to_string(),
                        size,
                    },
                ));
            }
        }
        if let Some((_, asset)) = best {
            return Ok(Some(asset));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------- local cache (/data/store)

fn cache_path() -> PathBuf {
    if let Ok(dir) = std::env::var("VIOLET_FAKE_DATA") {
        if !dir.is_empty() {
            return Path::new(&dir).join("store");
        }
    }
    PathBuf::from(CACHE_FILE)
}

pub fn encode_cache(repos: &[RemoteRepo]) -> String {
    let mut out = String::from("[");
    for (idx, r) in repos.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_str("\"full_name\":");
        json::push_escaped(&mut out, &r.full_name);
        out.push_str(",\"name\":");
        json::push_escaped(&mut out, &r.name);
        out.push_str(",\"owner\":");
        json::push_escaped(&mut out, &r.owner);
        let desc: String = r.description.chars().take(120).collect();
        out.push_str(",\"description\":");
        json::push_escaped(&mut out, &desc);
        out.push_str(&format!(",\"stars\":{}", r.stars));
        let kind_str = match r.kind {
            RepoKind::Games => "games",
            RepoKind::Media => "media",
            RepoKind::Tools => "tools",
        };
        out.push_str(",\"kind\":");
        json::push_escaped(&mut out, kind_str);
        out.push_str(",\"pkg_id\":");
        json::push_escaped(&mut out, &r.pkg_id);
        out.push_str(",\"title\":");
        json::push_escaped(&mut out, &r.title);
        out.push_str(",\"default_branch\":");
        json::push_escaped(&mut out, &r.default_branch);
        out.push('}');
    }
    out.push(']');
    out
}

pub fn decode_cache(raw: &str) -> Vec<RemoteRepo> {
    let Ok(json::Val::Arr(items)) = json::parse(raw.as_bytes()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(full_name) = item.get("full_name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some((owner_fb, name_fb)) = full_name.split_once('/') else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(name_fb)
            .to_string();
        let owner = item
            .get("owner")
            .and_then(|v| v.as_str())
            .unwrap_or(owner_fb)
            .to_string();
        let Some(pkg_id) = item
            .get("pkg_id")
            .and_then(|v| v.as_str())
            .map(String::from)
            .or_else(|| derive_pkg_id(full_name, &name))
        else {
            continue;
        };
        if is_reserved_pkg(&pkg_id) {
            continue;
        }
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let stars = item.get("stars").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let kind = match item.get("kind").and_then(|v| v.as_str()) {
            Some("games") => RepoKind::Games,
            Some("media") => RepoKind::Media,
            Some("tools") => RepoKind::Tools,
            _ => classify_kind(&name, &pkg_id, &description, &[]),
        };
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .map(|t| clean_title(t, &pkg_id))
            .unwrap_or_else(|| derive_title(&name, &pkg_id));
        let default_branch = item
            .get("default_branch")
            .and_then(|v| v.as_str())
            .unwrap_or("main")
            .to_string();
        out.push(RemoteRepo {
            full_name: full_name.to_string(),
            name,
            owner,
            description,
            stars,
            topics: Vec::new(),
            default_branch,
            pkg_id,
            title,
            kind,
        });
    }
    out
}

pub fn load_cache() -> Vec<RemoteRepo> {
    if cfg!(target_os = "macos") && std::env::var_os("VIOLET_FAKE_DATA").is_none() {
        return Vec::new();
    }
    fs::read_to_string(cache_path())
        .map(|s| decode_cache(&s))
        .unwrap_or_default()
}

pub fn save_cache(repos: &[RemoteRepo]) {
    if cfg!(target_os = "macos") && std::env::var_os("VIOLET_FAKE_DATA").is_none() {
        return;
    }
    let path = cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let encoded = encode_cache(repos);
    let _ = fs::write(path, encoded);
}

// ---------------------------------------------------------------- HTTPS requests & install

fn http_get_follow(url: &str, initial_headers: &[(&str, &str)]) -> Result<violet::http::Response, String> {
    let mut cur = url.to_string();
    for hop in 0..MAX_REDIRECTS {
        let headers: &[(&str, &str)] = if hop > 0 && cur.contains("release-assets.githubusercontent.com") {
            &[("User-Agent", "VioletOS")]
        } else {
            initial_headers
        };
        let resp = violet::http::get(&cur, headers).map_err(|e| format!("Network error: {e}"))?;
        if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
            if let Some(loc) = resp.header("location") {
                if loc.starts_with("https://") {
                    cur = loc.to_string();
                    continue;
                }
                return Err("Unsafe HTTP redirect".into());
            }
        }
        return Ok(resp);
    }
    Err("Too many HTTP redirects".into())
}

pub fn fetch_catalog() -> Result<Vec<RemoteRepo>, String> {
    // (the Mac's scenes, tools/faceplate_scenes_store_mix_owner.py: the catalogue the image
    // carries, not what GitHub lists that day, so a picture can be compared with the design's)
    if cfg!(target_os = "macos") && std::env::var_os("STORE_OFFLINE").is_some() {
        return Err("offline".into());
    }
    let resp = http_get_follow(
        SEARCH_URL,
        &[
            ("User-Agent", "VioletOS"),
            ("Accept", "application/vnd.github+json"),
        ],
    )?;
    if resp.status == 403 || resp.status == 429 {
        return Err("GitHub rate limit reached".into());
    }
    if resp.status != 200 {
        return Err(format!("GitHub returned HTTP {}", resp.status));
    }
    parse_search_json(&resp.body)
}

pub fn spawn_catalog_fetch(tx: Sender<WorkerMsg>) {
    std::thread::spawn(move || {
        let _ = tx.send(WorkerMsg::Catalog(fetch_catalog()));
    });
}

fn ensure_install_consent() -> Result<(), String> {
    if cfg!(target_os = "macos") {
        return Ok(());
    }
    for _ in 0..300 {
        let reply = violet::sys("consent install-apps");
        match reply.as_str() {
            "allow" | "" => return Ok(()),
            "pending" => std::thread::sleep(Duration::from_millis(200)),
            "deny" => return Err("Install permission denied".into()),
            other => {
                let msg = other.strip_prefix("error ").unwrap_or(other).trim();
                return Err(if msg.is_empty() {
                    "Install permission denied".into()
                } else {
                    msg.to_string()
                });
            }
        }
    }
    Err("Install permission timed out".into())
}

pub fn format_install_error(raw: &str) -> String {
    let trimmed = raw.trim();
    let msg = trimmed.strip_prefix("error ").unwrap_or(trimmed).trim();
    if msg == "remove existing version first" {
        "Remove existing version in Settings first".into()
    } else if msg.is_empty() {
        "Install failed".into()
    } else {
        msg.to_string()
    }
}

fn resolve_default_branch(repo: &str, known_branch: Option<&str>) -> String {
    if let Some(branch) = known_branch.map(str::trim).filter(|b| !b.is_empty()) {
        return branch.to_string();
    }
    let url = format!("https://api.github.com/repos/{repo}");
    if let Ok(resp) = http_get_follow(
        &url,
        &[
            ("User-Agent", "VioletOS"),
            ("Accept", "application/vnd.github+json"),
        ],
    ) {
        if resp.status == 200 {
            if let Ok(val) = json::parse(&resp.body) {
                if let Some(branch) = val
                    .get("default_branch")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|b| !b.is_empty())
                {
                    return branch.to_string();
                }
            }
        }
    }
    "main".to_string()
}

fn fetch_raw_text(repo: &str, branch: &str, file: &str) -> Option<String> {
    let url = format!("https://raw.githubusercontent.com/{repo}/{branch}/{file}");
    let resp = http_get_follow(&url, &[("User-Agent", "VioletOS")]).ok()?;
    if resp.status != 200 {
        return None;
    }
    let text = String::from_utf8(resp.body).ok()?;
    if text.trim_start().starts_with('<') {
        return None;
    }
    Some(text)
}

enum PreparedPayload {
    Ready { bytes: Vec<u8>, title: String },
    NoRelease,
    Error(String),
}

fn try_python_fallback(
    repo: &str,
    known_branch: Option<&str>,
    initial_title: &str,
    progress: &impl Fn(InstallStage),
) -> PreparedPayload {
    let branch = resolve_default_branch(repo, known_branch);
    let main_url = format!("https://raw.githubusercontent.com/{repo}/{branch}/main.py");
    progress(InstallStage::Downloading);
    let py_resp = match http_get_follow(&main_url, &[("User-Agent", "VioletOS")]) {
        Ok(r) => r,
        Err(_) => return PreparedPayload::NoRelease,
    };
    if py_resp.status != 200 || prepare_python_program(&py_resp.body, None).is_none() {
        return PreparedPayload::NoRelease;
    }
    let mut title = initial_title.to_string();
    if let Some(app_txt) = fetch_raw_text(repo, &branch, "app.txt") {
        if let Some(line) = app_txt.lines().map(str::trim).find(|l| !l.is_empty()) {
            title = clean_title(line, &title);
        }
    }
    let manifest_txt = fetch_raw_text(repo, &branch, "manifest.txt");
    match prepare_python_program(&py_resp.body, manifest_txt.as_deref()) {
        Some(bytes) => PreparedPayload::Ready { bytes, title },
        None => PreparedPayload::Error("Python app exceeds 8 MiB limit".into()),
    }
}

pub fn install_from_github(
    key: &str,
    repo: &str,
    preferred_pkg_id: Option<&str>,
    preferred_title: Option<&str>,
    preferred_branch: Option<&str>,
    progress: impl Fn(InstallStage),
) -> InstallOutcome {
    let Some(repo) = normalize_repo(repo) else {
        return InstallOutcome::Error {
            key: key.to_string(),
            message: "Enter a GitHub owner and repository".into(),
        };
    };
    let repo_name = repo.split('/').nth(1).unwrap_or(&repo);
    let derived_id = preferred_pkg_id
        .filter(|id| !id.is_empty() && !is_reserved_pkg(id))
        .map(String::from)
        .or_else(|| derive_pkg_id(&repo, repo_name));
    let Some(pkg_id) = derived_id else {
        return InstallOutcome::Error {
            key: key.to_string(),
            message: "Invalid application name".into(),
        };
    };
    let default_title = preferred_title
        .map(|t| clean_title(t, &pkg_id))
        .unwrap_or_else(|| derive_title(repo_name, &pkg_id));

    progress(InstallStage::Checking);
    let rel_url = format!("https://api.github.com/repos/{repo}/releases?per_page=3");
    let resp = match http_get_follow(
        &rel_url,
        &[
            ("User-Agent", "VioletOS"),
            ("Accept", "application/vnd.github+json"),
        ],
    ) {
        Ok(r) => r,
        Err(e) => {
            return InstallOutcome::Error {
                key: key.to_string(),
                message: e,
            };
        }
    };
    if resp.status == 403 || resp.status == 429 {
        return InstallOutcome::Error {
            key: key.to_string(),
            message: "GitHub rate limit reached".into(),
        };
    }
    if resp.status == 404 {
        return InstallOutcome::Error {
            key: key.to_string(),
            message: "Repository not found on GitHub".into(),
        };
    }
    if resp.status != 200 {
        return InstallOutcome::Error {
            key: key.to_string(),
            message: format!("GitHub returned HTTP {}", resp.status),
        };
    }

    let arch = TargetArch::current();
    let (payload, title) = match pick_release_asset(&resp.body, &pkg_id, arch) {
        Ok(Some(asset)) => {
            progress(InstallStage::Downloading);
            let bin_resp = match http_get_follow(
                &asset.url,
                &[
                    ("Accept", "application/octet-stream"),
                    ("User-Agent", "VioletOS"),
                ],
            ) {
                Ok(r) => r,
                Err(e) => {
                    return InstallOutcome::Error {
                        key: key.to_string(),
                        message: e,
                    };
                }
            };
            if bin_resp.status != 200 {
                return InstallOutcome::Error {
                    key: key.to_string(),
                    message: format!("Download returned HTTP {}", bin_resp.status),
                };
            }
            if let Err(why) = verify_elf(&bin_resp.body, arch) {
                return InstallOutcome::Error {
                    key: key.to_string(),
                    message: why.into(),
                };
            }
            (bin_resp.body, default_title)
        }
        Ok(None) => match try_python_fallback(&repo, preferred_branch, &default_title, &progress) {
            PreparedPayload::Ready { bytes, title } => (bytes, title),
            PreparedPayload::NoRelease => {
                return InstallOutcome::NoRelease {
                    key: key.to_string(),
                    repo,
                    reason: "No release binary yet".into(),
                };
            }
            PreparedPayload::Error(message) => {
                return InstallOutcome::Error {
                    key: key.to_string(),
                    message,
                };
            }
        },
        Err(e) => {
            return InstallOutcome::Error {
                key: key.to_string(),
                message: e,
            };
        }
    };

    progress(InstallStage::Installing);
    if let Err(msg) = ensure_install_consent() {
        return InstallOutcome::Error {
            key: key.to_string(),
            message: msg,
        };
    }

    let sha256 = sha256_hex(&payload);
    let staged_path = format!("/tmp/get-{sha256}");
    if let Err(e) = fs::write(&staged_path, &payload) {
        let _ = fs::remove_file(&staged_path);
        return InstallOutcome::Error {
            key: key.to_string(),
            message: format!("Staging failed: {e}"),
        };
    }

    let result = violet::sys(&format!("install-app {pkg_id} {sha256} {title}"));
    let _ = fs::remove_file(&staged_path);
    if result.trim() == "ok" {
        InstallOutcome::Ok {
            key: key.to_string(),
            pkg_id,
        }
    } else {
        InstallOutcome::Error {
            key: key.to_string(),
            message: format_install_error(&result),
        }
    }
}

pub fn spawn_install(
    tx: Sender<WorkerMsg>,
    key: String,
    repo: String,
    preferred_pkg_id: Option<String>,
    preferred_title: Option<String>,
    preferred_branch: Option<String>,
) {
    std::thread::spawn(move || {
        let outcome = install_from_github(
            &key,
            &repo,
            preferred_pkg_id.as_deref(),
            preferred_title.as_deref(),
            preferred_branch.as_deref(),
            |stage| {
                let _ = tx.send(WorkerMsg::InstallProgress {
                    key: key.clone(),
                    stage,
                });
            },
        );
        let _ = tx.send(WorkerMsg::InstallDone(outcome));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_elf(class: u8, machine: u16, extra: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; 64 + extra.len()];
        buf[..4].copy_from_slice(b"\x7fELF");
        buf[4] = class;
        buf[5] = 1; // ELFDATA2LSB
        buf[6] = 1; // EV_CURRENT
        buf[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
        buf[18..20].copy_from_slice(&machine.to_le_bytes());
        buf[64..].copy_from_slice(extra);
        buf
    }

    #[test]
    fn normalizes_github_urls_and_rejects_bad_paths() {
        assert_eq!(normalize_repo("owner/repo"), Some("owner/repo".into()));
        assert_eq!(normalize_repo("github.com/owner/repo/"), Some("owner/repo".into()));
        assert_eq!(normalize_repo("https://github.com/owner/repo.git/"), Some("owner/repo".into()));
        assert_eq!(normalize_repo("http://www.github.com/owner/repo.git"), Some("owner/repo".into()));
        assert_eq!(normalize_repo("https://GITHUB.COM/WonderDawg/violetos-kino/"), Some("WonderDawg/violetos-kino".into()));
        assert_eq!(normalize_repo("onlyowner"), None);
        assert_eq!(normalize_repo("a/b/c"), None);
        assert_eq!(normalize_repo("../repo"), None);
        assert_eq!(normalize_repo("owner/bad repo"), None);
    }

    #[test]
    fn derives_valid_package_ids_and_rejects_reserved_names() {
        assert_eq!(derive_pkg_id("wonderdawg/violetos-hypernova", "violetos-hypernova").as_deref(), Some("hypernova"));
        assert_eq!(derive_pkg_id("nskpaun/skybreak-arena", "skybreak-arena").as_deref(), Some("skybreak"));
        assert_eq!(derive_pkg_id("nskpaun/violet-app-store", "violet-app-store").as_deref(), Some("app-store"));
        assert_eq!(derive_pkg_id("nskpaun/wifispeed", "wifispeed").as_deref(), Some("wifispeed"));
        assert_eq!(derive_pkg_id("user/violetos-superlongname123", "violetos-superlongname123").as_deref(), Some("superlongnam"));
        assert_eq!(derive_pkg_id("x/store", "store"), None);
        assert_eq!(derive_pkg_id("x/python", "python"), None);
        assert_eq!(derive_pkg_id("x/agent", "agent"), None);
    }

    #[test]
    fn parses_github_search_json_with_escapes_and_nested_owner() {
        let sample = br#"{
            "total_count": 2,
            "items": [
                {
                    "full_name": "wonderdawg/violetos-kino",
                    "name": "violetos-kino",
                    "owner": {"login": "wonderdawg"},
                    "description": "Cinema & \"video\" player\nfor VioletOS",
                    "stargazers_count": 42,
                    "default_branch": "main",
                    "topics": ["violetos", "video"]
                },
                {
                    "full_name": "nskpaun/wifispeed",
                    "name": "wifispeed",
                    "owner": {"login": "nskpaun"},
                    "description": null,
                    "stargazers_count": 7,
                    "default_branch": "master",
                    "topics": ["violetos"]
                }
            ]
        }"#;
        let repos = parse_search_json(sample).unwrap();
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0].pkg_id, "kino");
        assert_eq!(repos[0].owner, "wonderdawg");
        assert_eq!(repos[0].stars, 42);
        assert_eq!(repos[0].kind, RepoKind::Media);
        assert_eq!(repos[0].description, "Cinema & \"video\" player\nfor VioletOS");
        assert_eq!(repos[1].pkg_id, "wifispeed");
        assert_eq!(repos[1].kind, RepoKind::Tools);
        assert_eq!(repos[1].default_branch, "master");
    }

    #[test]
    fn picks_release_asset_for_target_architecture_and_size_limit() {
        let releases = br#"[
            {
                "tag_name": "v0.1.0",
                "assets": [
                    {"name": "app-notes.txt", "browser_download_url": "https://example.com/notes.txt", "size": 100},
                    {"name": "kino-x86_64.elf", "browser_download_url": "https://example.com/x86.elf", "size": 500000},
                    {"name": "kino-too-big-aarch64.elf", "browser_download_url": "https://example.com/big.elf", "size": 9000000},
                    {"name": "kino-armv7.elf", "browser_download_url": "https://example.com/arm32.elf", "size": 900000},
                    {"name": "kino-violet-aarch64.elf", "browser_download_url": "https://example.com/arm64.elf", "size": 5561394}
                ]
            }
        ]"#;
        let a64 = pick_release_asset(releases, "kino", TargetArch::Aarch64).unwrap().unwrap();
        assert_eq!(a64.name, "kino-violet-aarch64.elf");
        let a32 = pick_release_asset(releases, "kino", TargetArch::Armv7).unwrap().unwrap();
        assert_eq!(a32.name, "kino-armv7.elf");
        let empty = pick_release_asset(b"[]", "kino", TargetArch::Aarch64).unwrap();
        assert!(empty.is_none());
    }

    #[test]
    fn verifies_sha256_against_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn verifies_elf_architecture_and_rejects_bad_binaries() {
        let arm64 = fake_elf(2, 183, b"caps: net\n\x0a\x00VMF1");
        let arm32 = fake_elf(1, 40, b"");
        assert!(verify_elf(&arm64, TargetArch::Aarch64).is_ok());
        assert!(verify_elf(&arm64, TargetArch::Armv7).is_err());
        assert!(verify_elf(&arm32, TargetArch::Armv7).is_ok());
        assert!(verify_elf(&arm32, TargetArch::Aarch64).is_err());
        assert!(verify_elf(b"not an elf", TargetArch::Aarch64).is_err());
        let mut big_endian = arm64.clone();
        big_endian[5] = 2;
        assert!(verify_elf(&big_endian, TargetArch::Aarch64).is_err());
        let oversized = vec![0u8; MAX_ELF_BYTES + 1];
        assert!(verify_elf(&oversized, TargetArch::Aarch64).is_err());
    }

    #[test]
    fn cache_round_trips_remote_repos() {
        let repos = vec![RemoteRepo {
            full_name: "wonderdawg/violetos-afterglow".into(),
            name: "violetos-afterglow".into(),
            owner: "wonderdawg".into(),
            description: "Streaming \"TV\" app".into(),
            stars: 15,
            topics: vec!["violetos".into()],
            default_branch: "main".into(),
            pkg_id: "afterglow".into(),
            title: "Afterglow".into(),
            kind: RepoKind::Media,
        }];
        let encoded = encode_cache(&repos);
        let decoded = decode_cache(&encoded);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].full_name, repos[0].full_name);
        assert_eq!(decoded[0].pkg_id, "afterglow");
        assert_eq!(decoded[0].kind, RepoKind::Media);
        assert_eq!(decoded[0].stars, 15);
        assert_eq!(decoded[0].description, repos[0].description);
    }

    #[test]
    fn formats_install_errors_concisely() {
        assert_eq!(
            format_install_error("error remove existing version first\n"),
            "Remove existing version in Settings first"
        );
        assert_eq!(format_install_error("error bad download digest"), "bad download digest");
        assert_eq!(format_install_error(""), "Install failed");
    }

    #[test]
    fn wraps_and_unwraps_vmf1_trailer() {
        let program = b"#!/bin/python3\nprint('hi')\n";
        let manifest = "\n  caps: net  \n\n  tmp: .foo  \n";
        let wrapped = wrap_vmf1(program, manifest).unwrap();
        assert!(wrapped.starts_with(program));
        assert!(wrapped.ends_with(b"VMF1"));
        let head = wrapped.strip_suffix(b"VMF1").unwrap();
        let (body_plus, len_bytes) = head.split_at(head.len() - 2);
        let len = u16::from_le_bytes([len_bytes[0], len_bytes[1]]) as usize;
        assert_eq!(len, "caps: net\ntmp: .foo\n".len());
        let (prog_out, mf_out) = body_plus.split_at(body_plus.len() - len);
        assert_eq!(prog_out, program);
        assert_eq!(std::str::from_utf8(mf_out).unwrap(), "caps: net\ntmp: .foo\n");

        let huge = "a".repeat(u16::MAX as usize + 1);
        assert!(wrap_vmf1(program, &huge).is_none());
    }

    #[test]
    fn prepares_python_programs_and_rejects_bad_inputs() {
        let valid = b"#!/bin/python3\nprint(1)\n";
        assert_eq!(prepare_python_program(valid, None).as_deref(), Some(valid.as_slice()));

        let env_py = b"#!/usr/bin/env python3\nprint(2)\n";
        let norm = prepare_python_program(env_py, None).unwrap();
        assert_eq!(norm, b"#!/bin/python3\nprint(2)\n");

        let with_mf = prepare_python_program(env_py, Some("  caps: net \n\n")).unwrap();
        let expected_mf = b"#!/bin/python3\nprint(2)\ncaps: net\n\x0a\x00VMF1";
        assert_eq!(with_mf, expected_mf);

        let blank_mf = prepare_python_program(valid, Some("  \n \n")).unwrap();
        assert_eq!(blank_mf, valid);

        assert!(prepare_python_program(b"", None).is_none());
        assert!(prepare_python_program(b"<html><body>404 Not Found</body></html>", None).is_none());
        assert!(prepare_python_program(b"404: Not Found", None).is_none());
        assert!(prepare_python_program(&[0xff, 0xfe, 0x00], None).is_none());
        let oversized = vec![b'a'; MAX_ELF_BYTES + 1];
        assert!(prepare_python_program(&oversized, None).is_none());
    }

    #[test]
    fn classifies_marble_run_as_game() {
        assert_eq!(
            classify_kind("marble-run", "marble-run", "Marble Circuit game", &["violetos".into()]),
            RepoKind::Games
        );
        assert_eq!(
            classify_kind("wifispeed", "wifispeed", "Wi-Fi speed test", &["violetos".into()]),
            RepoKind::Tools
        );
        assert_eq!(
            classify_kind("sketch", "sketch", "Pixel drawing pad", &["violetos".into()]),
            RepoKind::Media
        );
    }
}
