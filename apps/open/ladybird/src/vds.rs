//! VioletGlass v2 client, strictly bounded Hit-Map / Reader / Tiles metadata
//! parser, and smart Zero-JS auto-escalation detector.
//!
//! Security invariants (defense-in-depth on the phone side):
//! - Zero JavaScript engine on the phone; standalone Native mode is always default.
//! - Strict bounds enforced BEFORE/DURING parsing: max 512 KiB JSON, max 1000 links,
//!   max 128 inputs, max 120 reader blocks, max 60 tiles, max 24000 logical px height,
//!   max 4 MiB JPEG/H.264 frame or tile.
//! - All coordinates sanitized against NaN/Inf and clamped to safe device bounds.
//! - Dangerous URL schemes (`javascript:`, `data:`, `file:`) stripped from remote links.
//! - Bearer token is ONLY sent to the configured Glass endpoint; frame/tile URLs must be
//!   same-server `/v1/frame...` or `/v1/tile...` paths.
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::dom::{Document, Kind, DOCUMENT};
use crate::reader::{Article, Block};
use crate::storage::host_label;
use crate::tabs::ReaderArticle;
use crate::url::{self, Url};
use violet::{rgb, Color};

// ---------------------------------------------------------------------------
// Strict defense-in-depth bounds
// ---------------------------------------------------------------------------

pub const MAX_VDS_JSON_BYTES: usize = 512 << 10; // 512 KiB
pub const MAX_VDS_LINKS: usize = 1000;
pub const MAX_VDS_INPUTS: usize = 128;
pub const MAX_VDS_READER_BLOCKS: usize = 120;
pub const MAX_VDS_TILES: u32 = 60;
pub const MAX_VDS_HEIGHT: f32 = 24_000.0;
pub const MAX_VDS_WIDTH: f32 = 1200.0;
pub const MAX_VDS_FRAME_BYTES: usize = 4 << 20; // 4 MiB
const MAX_JSON_DEPTH: usize = 32;
const MAX_READER_BLOCK_LEN: usize = 2048;
const MAX_URL_LEN: usize = 4096;
const MAX_HEADERS: usize = 64;
const MAX_HEADER_LINE: usize = 8 << 10;
const MAX_HEADER_BYTES: usize = 32 << 10;

pub const GLASS_APP_FILE: &str = "/data/ladybird.glass";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const HEALTH_TIMEOUT: Duration = Duration::from_millis(1500);
const READ_TIMEOUT: Duration = Duration::from_secs(25);
const TILE_READ_TIMEOUT: Duration = Duration::from_secs(25);
const WRITE_TIMEOUT: Duration = Duration::from_secs(6);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

// ---------------------------------------------------------------------------
// Glass endpoint discovery
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlassConfig {
    pub base_url: String,
    pub token: Option<String>,
}

impl GlassConfig {
    /// Discover a configured VioletGlass endpoint in priority order:
    /// 1. `VIOLET_GLASS_URL` (+ optional `VIOLET_GLASS_TOKEN`) env vars
    /// 2. `/data/ladybird.glass` file (line 1 = URL, optional line 2 = bearer token). It is
    ///    named for this app: reading any other name in /data counts to Violet Shield as
    ///    reading another app's data, and marks the browser until the phone restarts.
    /// 3. Optional persisted `glass_url` from `/data/ladybird.json`
    pub fn discover(store_url: Option<&str>) -> Option<Self> {
        if let Ok(raw) = std::env::var("VIOLET_GLASS_URL") {
            if let Some(base_url) = sanitize_glass_base_url(&raw) {
                let token = std::env::var("VIOLET_GLASS_TOKEN")
                    .ok()
                    .and_then(|t| sanitize_token(&t));
                return Some(Self { base_url, token });
            }
        }
        if let Ok(cfg_path) = std::env::var("VIOLET_GLASS_CONFIG_PATH") {
            let trimmed = cfg_path.trim();
            if !trimmed.is_empty()
                && let Ok(text) = fs::read_to_string(trimmed)
                && let Some(cfg) = parse_glass_config_text(&text)
            {
                return Some(cfg);
            }
        }
        if let Ok(text) = fs::read_to_string(GLASS_APP_FILE)
            && let Some(cfg) = parse_glass_config_text(&text)
        {
            return Some(cfg);
        }
        if let Some(raw) = store_url {
            if let Some(base_url) = sanitize_glass_base_url(raw) {
                return Some(Self { base_url, token: None });
            }
        }
        // On VioletOS handsets, default to the local Agent PhoneLink Glass proxy
        // (127.0.0.1:7842) so every paired Violet gets `• Live` automatically with
        // zero manual configuration.
        #[cfg(all(target_os = "linux", not(test)))]
        {
            return Some(Self {
                base_url: "http://127.0.0.1:7842".to_string(),
                token: None,
            });
        }
        #[cfg(not(all(target_os = "linux", not(test))))]
        None
    }

    pub fn display_host(&self) -> String {
        host_label(&self.base_url)
    }
}

pub fn parse_glass_config_text(text: &str) -> Option<GlassConfig> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let first = lines.next()?;
    let base_url = sanitize_glass_base_url(first)?;
    let token = lines.next().and_then(sanitize_token);
    Some(GlassConfig { base_url, token })
}

fn sanitize_glass_base_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty()
        || trimmed.len() > 512
        || url::has_control_or_nul(trimmed)
        || trimmed.bytes().any(|b| b.is_ascii_whitespace())
    {
        return None;
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return None;
    }
    Url::parse(trimmed)?;
    Some(trimmed.to_string())
}

fn sanitize_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || url::has_control_or_nul(trimmed) {
        return None;
    }
    Some(trimmed.to_string())
}

// ---------------------------------------------------------------------------
// VioletGlass v2 Data Model (WebKit Retina Tiles + Canvas H.264 + Hit-Map)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassMode {
    Tiles,
    Canvas,
}

impl GlassMode {
    pub fn as_str(self) -> &'static str {
        match self {
            GlassMode::Tiles => "tiles",
            GlassMode::Canvas => "canvas",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VdsLink {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub href: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VdsInput {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: String,
    pub val: String,
    pub ph: String,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct VdsPage {
    pub version: u32,
    pub session: String,
    pub url: String,
    pub title: String,
    pub bg: Color,
    pub w: f32,
    pub h: f32,
    pub vw: f32,
    pub vh: f32,
    pub scroll_y: f32,
    pub seq: u64,
    pub mode: GlassMode,
    pub tile_h: f32,
    pub tile_count: u32,
    pub snapshot_url: Option<String>,
    pub links: Vec<VdsLink>,
    pub inputs: Vec<VdsInput>,
    pub reader: Vec<String>,
    pub focused_input: Option<String>,
    pub settling: bool,
    pub sticky_canvas: bool,
    pub raw_bytes: usize,
}

// ---------------------------------------------------------------------------
// Strictly bounded zero-dependency JSON parser for VDS v1
// ---------------------------------------------------------------------------

fn clamp_coord_x(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.clamp(-MAX_VDS_WIDTH, MAX_VDS_WIDTH * 2.0)
}

fn clamp_coord_y(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.clamp(-1000.0, MAX_VDS_HEIGHT)
}

fn clamp_dim_w(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.clamp(0.0, MAX_VDS_WIDTH * 2.0)
}

fn clamp_dim_h(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.clamp(0.0, MAX_VDS_HEIGHT)
}

pub fn parse_hex_color(s: &str) -> Option<Color> {
    let hex = s.trim().strip_prefix('#')?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            if a == 0 {
                None
            } else {
                Some(rgb(r, g, b))
            }
        }
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(rgb(r, g, b))
        }
        _ => None,
    }
}

fn sanitize_remote_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LEN || url::has_control_or_nul(trimmed) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || trimmed.starts_with('/') {
        return Some(trimmed.to_string());
    }
    if lower.starts_with('#') {
        return Some(trimmed.to_string());
    }
    // Reject javascript:, data:, file:, vbscript:, blob:, about:, etc.
    if let Some(colon) = trimmed.find(':') {
        let slash = trimmed.find('/').unwrap_or(trimmed.len());
        if colon < slash {
            return None;
        }
    }
    Some(trimmed.to_string())
}

pub fn sanitize_frame_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || url::has_control_or_nul(trimmed)
        || trimmed.bytes().any(|b| b.is_ascii_whitespace())
    {
        return None;
    }
    // Strictly restrict frame paths to same-origin `/v1/frame` so bearer auth never leaks.
    if trimmed.starts_with("/v1/frame?") || trimmed == "/v1/frame" {
        Some(trimmed.to_string())
    } else {
        None
    }
}

struct JsonReader<'a> {
    s: &'a str,
    b: &'a [u8],
    pos: usize,
}

impl<'a> JsonReader<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, b: s.as_bytes(), pos: 0 }
    }

    fn ws(&mut self) {
        while self.pos < self.b.len() && matches!(self.b[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.b.get(self.pos).copied()
    }

    fn eat(&mut self, ch: u8) -> bool {
        if self.peek() == Some(ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn read_string(&mut self, max_len: usize) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.b.len() {
            // Fast O(N) path: bulk-slice contiguous unescaped UTF-8 bytes in one pass.
            let run_start = self.pos;
            while self.pos < self.b.len() {
                let c = self.b[self.pos];
                if c == b'"' || c == b'\\' {
                    break;
                }
                self.pos += 1;
            }
            if self.pos > run_start {
                let rem = max_len.saturating_sub(out.len());
                if rem > 0 {
                    let slice = &self.s[run_start..self.pos];
                    if slice.len() <= rem {
                        out.push_str(slice);
                    } else {
                        let mut end = rem;
                        while end > 0 && !slice.is_char_boundary(end) {
                            end -= 1;
                        }
                        out.push_str(&slice[..end]);
                    }
                }
            }
            if self.pos >= self.b.len() {
                return None;
            }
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
                    let push_ch = |out: &mut String, ch: char| {
                        if out.len() + ch.len_utf8() <= max_len {
                            out.push(ch);
                        }
                    };
                    match esc {
                        b'"' => push_ch(&mut out, '"'),
                        b'\\' => push_ch(&mut out, '\\'),
                        b'/' => push_ch(&mut out, '/'),
                        b'n' => push_ch(&mut out, '\n'),
                        b'r' => push_ch(&mut out, '\r'),
                        b't' => push_ch(&mut out, '\t'),
                        b'b' => push_ch(&mut out, '\u{0008}'),
                        b'f' => push_ch(&mut out, '\u{000C}'),
                        b'u' if self.pos + 4 <= self.b.len() => {
                            let hex = std::str::from_utf8(&self.b[self.pos..self.pos + 4]).ok()?;
                            let code = u16::from_str_radix(hex, 16).ok()?;
                            self.pos += 4;
                            if (0xD800..=0xDBFF).contains(&code) {
                                // High surrogate: decode trailing `\uXXXX` low surrogate if present.
                                if self.pos + 6 <= self.b.len()
                                    && self.b[self.pos] == b'\\'
                                    && self.b[self.pos + 1] == b'u'
                                {
                                    let hex2 = std::str::from_utf8(&self.b[self.pos + 2..self.pos + 6]).ok()?;
                                    let low = u16::from_str_radix(hex2, 16).ok()?;
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        self.pos += 6;
                                        let cp = 0x10000
                                            + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                        if let Some(ch) = char::from_u32(cp) {
                                            push_ch(&mut out, ch);
                                        }
                                        continue;
                                    }
                                }
                                push_ch(&mut out, '\u{FFFD}');
                            } else if let Some(ch) = char::from_u32(code as u32) {
                                push_ch(&mut out, ch);
                            }
                        }
                        _ => return None,
                    }
                }
                _ => unreachable!(),
            }
        }
        None
    }

    fn read_f32(&mut self) -> Option<f32> {
        self.ws();
        let start = self.pos;
        if self.pos < self.b.len() && self.b[self.pos] == b'-' {
            self.pos += 1;
        }
        let mut has_digit = false;
        while self.pos < self.b.len() && self.b[self.pos].is_ascii_digit() {
            has_digit = true;
            self.pos += 1;
        }
        if self.pos < self.b.len() && self.b[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.b.len() && self.b[self.pos].is_ascii_digit() {
                has_digit = true;
                self.pos += 1;
            }
        }
        if self.pos < self.b.len() && matches!(self.b[self.pos], b'e' | b'E') {
            self.pos += 1;
            if self.pos < self.b.len() && matches!(self.b[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            while self.pos < self.b.len() && self.b[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }
        if !has_digit {
            return None;
        }
        std::str::from_utf8(&self.b[start..self.pos]).ok()?.parse::<f32>().ok()
    }

    fn read_u64(&mut self) -> Option<u64> {
        let f = self.read_f32()?;
        if !f.is_finite() || f < 0.0 {
            return Some(0);
        }
        Some(f as u64)
    }

    fn read_bool_or_int(&mut self) -> Option<bool> {
        match self.peek()? {
            b't' if self.b[self.pos..].starts_with(b"true") => {
                self.pos += 4;
                Some(true)
            }
            b'f' if self.b[self.pos..].starts_with(b"false") => {
                self.pos += 5;
                Some(false)
            }
            b'-' | b'0'..=b'9' => Some(self.read_f32()? != 0.0),
            _ => None,
        }
    }

    fn read_opt_string(&mut self, max_len: usize) -> Option<Option<String>> {
        match self.peek()? {
            b'"' => Some(Some(self.read_string(max_len)?)),
            b'n' if self.b[self.pos..].starts_with(b"null") => {
                self.pos += 4;
                Some(None)
            }
            _ => {
                self.skip_value(0)?;
                Some(None)
            }
        }
    }

    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth > MAX_JSON_DEPTH {
            return None;
        }
        match self.peek()? {
            b'"' => {
                self.read_string(64)?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                if self.eat(b'}') {
                    return Some(());
                }
                loop {
                    self.read_string(256)?;
                    if !self.eat(b':') {
                        return None;
                    }
                    self.skip_value(depth + 1)?;
                    if self.eat(b'}') {
                        return Some(());
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                if self.eat(b']') {
                    return Some(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    if self.eat(b']') {
                        return Some(());
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                self.read_f32()?;
                Some(())
            }
            b't' if self.b[self.pos..].starts_with(b"true") => {
                self.pos += 4;
                Some(())
            }
            b'f' if self.b[self.pos..].starts_with(b"false") => {
                self.pos += 5;
                Some(())
            }
            b'n' if self.b[self.pos..].starts_with(b"null") => {
                self.pos += 4;
                Some(())
            }
            _ => None,
        }
    }
}

fn parse_vds_link(r: &mut JsonReader<'_>) -> Option<Option<VdsLink>> {
    if !r.eat(b'{') {
        return None;
    }
    let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut href = String::new();
    if !r.eat(b'}') {
        loop {
            let key = r.read_string(64)?;
            if !r.eat(b':') {
                return None;
            }
            match key.as_str() {
                "x" => x = r.read_f32().unwrap_or(0.0),
                "y" => y = r.read_f32().unwrap_or(0.0),
                "w" => w = r.read_f32().unwrap_or(0.0),
                "h" => h = r.read_f32().unwrap_or(0.0),
                "href" => href = r.read_opt_string(MAX_URL_LEN)?.unwrap_or_default(),
                _ => r.skip_value(1)?,
            }
            if r.eat(b'}') {
                break;
            }
            if !r.eat(b',') {
                return None;
            }
        }
    }
    let w = clamp_dim_w(w);
    let h = clamp_dim_h(h);
    if w <= 0.0 || h <= 0.0 {
        return Some(None);
    }
    Some(sanitize_remote_url(&href).map(|clean| VdsLink {
        x: clamp_coord_x(x),
        y: clamp_coord_y(y),
        w,
        h,
        href: clean,
    }))
}

fn parse_vds_input(r: &mut JsonReader<'_>) -> Option<Option<VdsInput>> {
    if !r.eat(b'{') {
        return None;
    }
    let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut id = String::new();
    let mut kind = String::from("text");
    let mut val = String::new();
    let mut ph = String::new();
    if !r.eat(b'}') {
        loop {
            let key = r.read_string(64)?;
            if !r.eat(b':') {
                return None;
            }
            match key.as_str() {
                "id" => id = r.read_opt_string(64)?.unwrap_or_default(),
                "x" => x = r.read_f32().unwrap_or(0.0),
                "y" => y = r.read_f32().unwrap_or(0.0),
                "w" => w = r.read_f32().unwrap_or(0.0),
                "h" => h = r.read_f32().unwrap_or(0.0),
                "kind" => kind = r.read_opt_string(32)?.unwrap_or_else(|| "text".into()),
                "val" => val = r.read_opt_string(512)?.unwrap_or_default(),
                "ph" => ph = r.read_opt_string(256)?.unwrap_or_default(),
                _ => r.skip_value(1)?,
            }
            if r.eat(b'}') {
                break;
            }
            if !r.eat(b',') {
                return None;
            }
        }
    }
    let w = clamp_dim_w(w);
    let h = clamp_dim_h(h);
    if id.is_empty() || w <= 0.0 || h <= 0.0 {
        return Some(None);
    }
    Some(Some(VdsInput {
        id,
        x: clamp_coord_x(x),
        y: clamp_coord_y(y),
        w,
        h,
        kind,
        val,
        ph,
    }))
}

/// Parse a `VdsPage` JSON payload with strict memory, op-count, and coordinate bounds.
pub fn parse_vds_json(bytes: &[u8]) -> Result<VdsPage, String> {
    if bytes.is_empty() {
        return Err("empty VDS payload".into());
    }
    if bytes.len() > MAX_VDS_JSON_BYTES {
        return Err(format!(
            "VDS payload {} bytes exceeds {} byte limit",
            bytes.len(),
            MAX_VDS_JSON_BYTES
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "VDS payload is not valid UTF-8".to_string())?;
    let mut r = JsonReader::new(text);
    if !r.eat(b'{') {
        return Err("VDS payload is not a JSON object".into());
    }

    let mut version = 2u32;
    let mut session = String::new();
    let mut page_url = String::new();
    let mut title = String::new();
    let mut bg = rgb(0xff, 0xff, 0xff);
    let mut w = 360.0f32;
    let mut h = 636.0f32;
    let mut vw = 360.0f32;
    let mut vh = 636.0f32;
    let mut scroll_y = 0.0f32;
    let mut seq = 0u64;
    let mut mode = GlassMode::Tiles;
    let mut tile_h_raw: Option<f32> = None;
    let mut tile_count_raw: Option<u32> = None;
    let mut snapshot_url: Option<String> = None;
    let mut links = Vec::new();
    let mut inputs = Vec::new();
    let mut reader = Vec::new();
    let mut focused_input: Option<String> = None;
    let mut settling = false;
    let mut sticky_canvas = false;
    let mut error_code: Option<String> = None;
    let mut error_detail: Option<String> = None;

    if !r.eat(b'}') {
        loop {
            let key = r.read_string(64).ok_or_else(|| "invalid JSON key in VDS".to_string())?;
            if !r.eat(b':') {
                return Err("expected ':' in VDS JSON".into());
            }
            match key.as_str() {
                "v" => version = r.read_u64().unwrap_or(2) as u32,
                "session" => session = r.read_opt_string(128).ok_or("bad session")?.unwrap_or_default(),
                "url" => page_url = r.read_opt_string(MAX_URL_LEN).ok_or("bad url")?.unwrap_or_default(),
                "title" => title = r.read_opt_string(512).ok_or("bad title")?.unwrap_or_default(),
                "bg" => {
                    if let Some(s) = r.read_opt_string(32).ok_or("bad bg")?
                        && let Some(c) = parse_hex_color(&s)
                    {
                        bg = c;
                    }
                }
                "w" => w = r.read_f32().unwrap_or(360.0),
                "h" => h = r.read_f32().unwrap_or(636.0),
                "vw" => vw = r.read_f32().unwrap_or(360.0),
                "vh" => vh = r.read_f32().unwrap_or(636.0),
                "scroll_y" => scroll_y = r.read_f32().unwrap_or(0.0),
                "seq" => seq = r.read_u64().unwrap_or(0),
                "mode" => {
                    let m = r.read_opt_string(32).ok_or("bad mode")?.unwrap_or_default();
                    mode = if m.eq_ignore_ascii_case("canvas") {
                        GlassMode::Canvas
                    } else {
                        GlassMode::Tiles
                    };
                }
                "tile_h" => tile_h_raw = r.read_f32(),
                "tile_count" => tile_count_raw = r.read_u64().map(|n| n.min(u64::from(MAX_VDS_TILES)) as u32),
                "snapshot_url" | "snapshot" => {
                    if let Some(s) = r.read_opt_string(512).ok_or("bad snapshot_url")? {
                        snapshot_url = sanitize_frame_path(&s);
                    }
                }
                "focused_input" => {
                    focused_input = r
                        .read_opt_string(64)
                        .ok_or("bad focused_input")?
                        .filter(|s| !s.is_empty());
                }
                "settling" => {
                    settling = r.read_bool_or_int().unwrap_or(false);
                }
                "sticky_canvas" => {
                    sticky_canvas = r.read_bool_or_int().unwrap_or(false);
                }
                "error" => error_code = r.read_opt_string(128).ok_or("bad error")?,
                "detail" => error_detail = r.read_opt_string(256).ok_or("bad detail")?,
                "reader" => {
                    if !r.eat(b'[') {
                        return Err("expected '[' for reader".into());
                    }
                    if !r.eat(b']') {
                        loop {
                            if reader.len() < MAX_VDS_READER_BLOCKS {
                                if let Some(s) = r.read_opt_string(MAX_READER_BLOCK_LEN).ok_or("bad reader block")? {
                                    let trimmed = s.trim();
                                    if !trimmed.is_empty() {
                                        reader.push(trimmed.to_string());
                                    }
                                }
                            } else {
                                r.skip_value(1).ok_or("bad skipped reader block")?;
                            }
                            if r.eat(b']') {
                                break;
                            }
                            if !r.eat(b',') {
                                return Err("expected ',' or ']' in reader".into());
                            }
                        }
                    }
                }
                "links" => {
                    if !r.eat(b'[') {
                        return Err("expected '[' for links".into());
                    }
                    if !r.eat(b']') {
                        loop {
                            if links.len() < MAX_VDS_LINKS {
                                if let Some(lk) = parse_vds_link(&mut r).ok_or("bad link in VDS")? {
                                    links.push(lk);
                                }
                            } else {
                                r.skip_value(1).ok_or("bad skipped link in VDS")?;
                            }
                            if r.eat(b']') {
                                break;
                            }
                            if !r.eat(b',') {
                                return Err("expected ',' or ']' in links".into());
                            }
                        }
                    }
                }
                "inputs" => {
                    if !r.eat(b'[') {
                        return Err("expected '[' for inputs".into());
                    }
                    if !r.eat(b']') {
                        loop {
                            if inputs.len() < MAX_VDS_INPUTS {
                                if let Some(inp) = parse_vds_input(&mut r).ok_or("bad input in VDS")? {
                                    inputs.push(inp);
                                }
                            } else {
                                r.skip_value(1).ok_or("bad skipped input in VDS")?;
                            }
                            if r.eat(b']') {
                                break;
                            }
                            if !r.eat(b',') {
                                return Err("expected ',' or ']' in inputs".into());
                            }
                        }
                    }
                }
                _ => r.skip_value(1).ok_or("failed skipping unknown VDS field")?,
            }
            if r.eat(b'}') {
                break;
            }
            if !r.eat(b',') {
                return Err("expected ',' or '}' in VDS root".into());
            }
        }
    }

    if let Some(code) = error_code {
        let msg = match error_detail {
            Some(d) if !d.is_empty() => format!("{code}: {d}"),
            _ => code,
        };
        return Err(msg);
    }

    let vw = if vw.is_finite() { vw.clamp(120.0, MAX_VDS_WIDTH) } else { 360.0 };
    let vh = if vh.is_finite() { vh.clamp(120.0, 2400.0) } else { 636.0 };
    let w = if w.is_finite() { w.clamp(120.0, MAX_VDS_WIDTH) } else { vw };
    let h = if h.is_finite() { h.clamp(vh, MAX_VDS_HEIGHT) } else { vh };
    let tile_h = tile_h_raw
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(vh)
        .clamp(64.0, 2400.0);
    let computed_tiles = ((h / tile_h).ceil() as u32).clamp(1, MAX_VDS_TILES);
    let tile_count = tile_count_raw
        .filter(|&n| n > 0)
        .unwrap_or(computed_tiles)
        .clamp(1, MAX_VDS_TILES);
    let scroll_y = if scroll_y.is_finite() {
        scroll_y.clamp(0.0, (h - vh).max(0.0))
    } else {
        0.0
    };

    Ok(VdsPage {
        version,
        session,
        url: page_url,
        title,
        bg,
        w,
        h,
        vw,
        vh,
        scroll_y,
        seq,
        mode,
        tile_h,
        tile_count,
        snapshot_url,
        links,
        inputs,
        reader,
        focused_input,
        settling,
        sticky_canvas,
        raw_bytes: bytes.len(),
    })
}

/// Build a native Faceplate `ReaderArticle` from VioletGlass `reader` text blocks.
pub fn vds_to_reader(page: &VdsPage) -> Option<ReaderArticle> {
    if page.mode != GlassMode::Tiles || page.reader.is_empty() {
        return None;
    }
    let mut blocks: Vec<Block> = Vec::new();
    let mut total_chars = 0usize;
    for (idx, text) in page.reader.iter().enumerate() {
        let clean = text.trim();
        if clean.len() < 8 {
            continue;
        }
        total_chars += clean.len();
        if idx == 0 && clean.len() <= 140 {
            blocks.push(Block::Heading(1, clean.to_string()));
        } else {
            blocks.push(Block::Paragraph(clean.to_string()));
        }
        if blocks.len() >= MAX_VDS_READER_BLOCKS {
            break;
        }
    }
    if total_chars < 120 || blocks.is_empty() {
        return None;
    }
    let host = host_label(&page.url);
    let title = if page.title.trim().is_empty() {
        host.clone()
    } else {
        page.title.trim().to_string()
    };
    Some(ReaderArticle {
        host,
        article: Article {
            title,
            byline: None,
            blocks,
        },
    })
}

// ---------------------------------------------------------------------------
// Smart Zero-JS Auto-Escalation Detection
// ---------------------------------------------------------------------------

/// Hosts that should NEVER escalate to VioletGlass:
/// - Private/local hosts (VioletGlass SSRF-blocks them; local QA tests stay Native)
/// - YouTube (handled natively by `hydrate.rs` + FFmpeg `video.rs`!)
pub fn is_never_escalate_host(url: &Url) -> bool {
    if url.is_private_or_local_host() {
        return true;
    }
    let host = url.host().to_ascii_lowercase();
    matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be"
    )
}

/// Pure, lightweight, zero-JS-friendly sites that stay on Native Zero-JS by default
/// even when Mac VioletGlass is available (unless the user explicitly toggles `Live`).
pub fn is_native_default_host(url: &Url) -> bool {
    if is_never_escalate_host(url) {
        return true;
    }
    let host = url.host().to_ascii_lowercase();
    if host == "wikipedia.org" || host.ends_with(".wikipedia.org") {
        return true;
    }
    matches!(
        host.as_str(),
        "news.ycombinator.com"
            | "lobste.rs"
            | "lite.cnn.com"
            | "lite.duckduckgo.com"
            | "info.cern.ch"
            | "example.com"
            | "www.example.com"
            | "ladybird.org"
            | "www.ladybird.org"
            | "wttr.in"
    )
}

/// Live-First routing policy when Mac `VioletGlass` is configured & reachable:
/// - Never-escalate hosts (YouTube, private/LAN) always stay Native.
/// - Explicit per-host overrides (`user_pinned_live` / `user_pinned_native`) win.
/// - Known pure/lite sites (`is_native_default_host`) default to Native Zero-JS.
/// - Everything else on the modern web goes straight to `• Live` (eliminating double-fetch!).
pub fn should_prefer_live(url: &Url, user_pinned_native: bool, user_pinned_live: bool) -> bool {
    if is_never_escalate_host(url) {
        return false;
    }
    if user_pinned_live {
        return true;
    }
    if user_pinned_native {
        return false;
    }
    !is_native_default_host(url)
}

/// Returns `true` ONLY when an error from `GlassClient::open` means the Mac companion /
/// PhoneLink Glass proxy itself is unreachable or offline (so `Auto` mode should enter a
/// short backoff and fall back immediately to standalone Native Zero-JS).
/// Returns `false` for single-page timeouts (`HTTP 504`, socket read timeout), upstream
/// render/proxy errors (`HTTP 500`/`502`, `render_error`), and policy rejections (`401`, `403`).
pub fn is_glass_unavailable_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("connection refused")
        || lower.contains("mac companion not connected")
        || lower.contains("violet-glass unavailable")
        || lower.contains("agent unavailable")
        || lower.contains("http 503")
        || lower.contains("unreachable")
        || lower.contains("no route to host")
}

/// Inspect a native HTTP response and its RAW parsed DOM (before `hydrate::try_hydrate_spa_fallback`)
/// to decide whether to auto-escalate to VioletGlass.
/// Returns `Some(reason)` when WAF-blocked or when the page is a JS/`<canvas>` shell.
pub fn detect_escalation_reason(
    url: &Url,
    status: u16,
    raw_doc: &Document,
    html: &str,
) -> Option<&'static str> {
    if is_never_escalate_host(url) {
        return None;
    }

    // 1. Explicit WAF / anti-bot HTTP status blocks (e.g., Akamai 403 on text.npr.org,
    // DataDome 403 on nytimes.com, Amazon 202/503, npmjs Cloudflare 403).
    if matches!(status, 202 | 403 | 429 | 503) {
        return Some("waf-status");
    }

    let (vis_chars, link_count, script_count, has_canvas, has_stage_canvas) = analyze_dom(raw_doc);

    // 2. WAF / JS challenge interstitial returned with HTTP 200.
    if vis_chars < 450 {
        let lower_head = &html[..html.len().min(8192)].to_ascii_lowercase();
        let waf_markers = [
            "just a moment...",
            "checking your browser",
            "attention required! | cloudflare",
            "captcha-delivery.com",
            "datadome",
            "please enable js and disable any ad blocker",
            "enable javascript and cookies to continue",
            "pardon our interruption",
            "access to this page has been denied",
        ];
        if waf_markers.iter().any(|m| lower_head.contains(m)) {
            return Some("waf-challenge");
        }
    }

    // 3. Prominent `<canvas>` app shell (e.g., tellviolet.com with `<canvas id="stage">`
    // or canvas-driven web apps with script hydration and modest link count).
    if has_stage_canvas
        || (has_canvas && (vis_chars < 350 || (script_count > 0 && link_count <= 20 && vis_chars < 1500)))
    {
        return Some("canvas-shell");
    }

    // 4. Empty JS SPA shell (e.g., x.com, reddit.com, client-rendered React apps).
    if script_count > 0 && vis_chars < 140 && link_count <= 3 {
        return Some("js-shell");
    }

    None
}

fn analyze_dom(doc: &Document) -> (usize, usize, usize, bool, bool) {
    let mut vis_chars = 0usize;
    let mut links = 0usize;
    let mut scripts = 0usize;
    let mut has_canvas = false;
    let mut has_stage_canvas = false;

    #[allow(clippy::too_many_arguments)]
    fn walk(
        doc: &Document,
        node: usize,
        depth: usize,
        in_head: bool,
        vis_chars: &mut usize,
        links: &mut usize,
        scripts: &mut usize,
        has_canvas: &mut bool,
        has_stage_canvas: &mut bool,
    ) {
        if depth > 64 || node == 0 || node > doc.nodes.len() {
            return;
        }
        match &doc.node(node).kind {
            Kind::Text(t) => {
                if !in_head {
                    *vis_chars += t.split_whitespace().map(str::len).sum::<usize>();
                }
            }
            Kind::Element { name, .. } => {
                match name.as_str() {
                    "script" => {
                        *scripts += 1;
                        return;
                    }
                    "style" | "noscript" | "template" | "svg" => return,
                    "head" => {
                        for &c in &doc.node(node).children {
                            walk(doc, c, depth + 1, true, vis_chars, links, scripts, has_canvas, has_stage_canvas);
                        }
                        return;
                    }
                    "canvas" if !in_head => {
                        *has_canvas = true;
                        let id = doc.attribute(node, "id").unwrap_or("").to_ascii_lowercase();
                        let cls = doc.attribute(node, "class").unwrap_or("").to_ascii_lowercase();
                        if matches!(id.as_str(), "stage" | "canvas" | "scene" | "hero" | "webgl" | "app")
                            || cls.contains("stage")
                            || cls.contains("webgl")
                            || cls.contains("hero-canvas")
                        {
                            *has_stage_canvas = true;
                        }
                        return;
                    }
                    "a" if !in_head => *links += 1,
                    _ => {}
                }
                for &c in &doc.node(node).children {
                    walk(doc, c, depth + 1, in_head, vis_chars, links, scripts, has_canvas, has_stage_canvas);
                }
            }
            Kind::Document | Kind::Fragment | Kind::ShadowRoot => {
                for &c in &doc.node(node).children {
                    walk(doc, c, depth + 1, in_head, vis_chars, links, scripts, has_canvas, has_stage_canvas);
                }
            }
            Kind::DocumentType | Kind::Comment => {}
        }
    }

    walk(
        doc,
        DOCUMENT,
        0,
        false,
        &mut vis_chars,
        &mut links,
        &mut scripts,
        &mut has_canvas,
        &mut has_stage_canvas,
    );
    (vis_chars, links, scripts, has_canvas, has_stage_canvas)
}

// ---------------------------------------------------------------------------
// GlassClient HTTP/1.1 (Keep-Alive pooled) + HTTPS transport
// ---------------------------------------------------------------------------

const MAX_GLASS_POOL: usize = 4;
const GLASS_POOL_TTL: Duration = Duration::from_secs(25);

struct PooledGlassConn {
    authority: String,
    conn: BufReader<TcpStream>,
    stored_at: Instant,
}

fn glass_http_pool() -> &'static Mutex<Vec<PooledGlassConn>> {
    static POOL: OnceLock<Mutex<Vec<PooledGlassConn>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(Vec::new()))
}

fn take_glass_conn(authority: &str) -> Option<BufReader<TcpStream>> {
    let mut pool = glass_http_pool().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    pool.retain(|e| now.duration_since(e.stored_at) < GLASS_POOL_TTL);
    let idx = pool.iter().rposition(|e| e.authority == authority)?;
    Some(pool.remove(idx).conn)
}

fn put_glass_conn(authority: String, conn: BufReader<TcpStream>) {
    let mut pool = glass_http_pool().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    pool.retain(|e| now.duration_since(e.stored_at) < GLASS_POOL_TTL);
    while pool.len() >= MAX_GLASS_POOL {
        pool.remove(0);
    }
    pool.push(PooledGlassConn {
        authority,
        conn,
        stored_at: now,
    });
}

/// Result of a Retina compositor tile fetch `GET /v1/tile?session=<id>&idx=<k>&seq=<n>`.
#[derive(Clone, Debug)]
pub struct TileFrame {
    pub jpeg: Vec<u8>,
    pub idx: u32,
    pub tile_y: f32,
    pub tile_h: f32,
    pub doc_h: f32,
    pub seq: u64,
}

/// Result of the 1-RTT fast gesture endpoint `POST /v1/scroll-frame`.
#[derive(Clone, Debug)]
pub struct ScrollFrame {
    pub payload: Vec<u8>,
    pub is_h264: bool,
    pub scroll_y: f32,
    pub seq: u64,
    pub doc_h: f32,
    pub mode: GlassMode,
    pub sticky_canvas: bool,
    #[allow(dead_code)]
    pub keyframe: bool,
}

#[derive(Clone, Debug)]
pub struct GlassClient {
    config: GlassConfig,
}

impl GlassClient {
    pub fn new(config: GlassConfig) -> Self {
        Self { config }
    }

    #[allow(dead_code)]
    pub fn config(&self) -> &GlassConfig {
        &self.config
    }

    /// Quick health probe (`GET /health`). Returns `true` if VioletGlass responds 200.
    #[allow(dead_code)]
    pub fn health(&self) -> bool {
        self.request(
            "GET",
            "/health",
            &[],
            false,
            false,
            true,
            4096,
            HEALTH_TIMEOUT,
            HEALTH_TIMEOUT,
        )
        .is_ok_and(|(status, _, _)| status == 200)
    }

    pub fn open(
        &self,
        session: &str,
        url: &str,
        w: u32,
        h: u32,
        dpr: u32,
        mode: &str,
        dark: bool,
    ) -> Result<VdsPage, String> {
        let mut body = String::with_capacity(256);
        body.push_str("{\"session\":");
        push_json_str(session, &mut body);
        body.push_str(",\"url\":");
        push_json_str(url, &mut body);
        body.push_str(&format!(",\"w\":{w},\"h\":{h},\"dpr\":{dpr},\"mode\":"));
        push_json_str(mode, &mut body);
        body.push_str(&format!(",\"dark\":{}}}", if dark { "true" } else { "false" }));
        self.post_vds("/v1/open", body.as_bytes())
    }

    pub fn tap(&self, session: &str, x: f32, y: f32, scroll_y: f32) -> Result<VdsPage, String> {
        let mut body = String::with_capacity(128);
        body.push_str("{\"session\":");
        push_json_str(session, &mut body);
        body.push_str(&format!(
            ",\"x\":{:.1},\"y\":{:.1},\"scroll_y\":{:.1}}}",
            x.max(0.0),
            y.max(0.0),
            scroll_y.max(0.0)
        ));
        self.post_vds("/v1/tap", body.as_bytes())
    }

    #[allow(dead_code)]
    pub fn scroll(&self, session: &str, scroll_y: f32) -> Result<VdsPage, String> {
        let mut body = String::with_capacity(96);
        body.push_str("{\"session\":");
        push_json_str(session, &mut body);
        body.push_str(&format!(",\"scroll_y\":{:.1}}}", scroll_y.max(0.0)));
        self.post_vds("/v1/scroll", body.as_bytes())
    }

    /// 1-RTT fast Canvas scroll endpoint: sends `POST /v1/scroll-frame` (`draft` during
    /// active drag/coast at 360×636, `final` on drag settle at 720×1272) with negotiated
    /// `codec` (`"h264"` or `"jpeg"`) and optional `keyframe` request over Keep-Alive.
    pub fn scroll_frame(
        &self,
        session: &str,
        scroll_y: f32,
        final_quality: bool,
        codec: &str,
        keyframe: bool,
    ) -> Result<ScrollFrame, String> {
        let mut body = String::with_capacity(160);
        body.push_str("{\"session\":");
        push_json_str(session, &mut body);
        body.push_str(&format!(
            ",\"scroll_y\":{:.1},\"quality\":\"{}\",\"codec\":",
            scroll_y.max(0.0),
            if final_quality { "final" } else { "draft" }
        ));
        push_json_str(codec, &mut body);
        body.push_str(&format!(
            ",\"keyframe\":{}}}",
            if keyframe { "true" } else { "false" }
        ));
        let (status, headers, payload) = self
            .request(
                "POST",
                "/v1/scroll-frame",
                body.as_bytes(),
                true,
                false,
                true,
                MAX_VDS_FRAME_BYTES,
                CONNECT_TIMEOUT,
                READ_TIMEOUT,
            )
            .map_err(|e| format!("scroll-frame failed: {e}"))?;
        if status == 401 {
            return Err("VioletGlass rejected token (HTTP 401)".into());
        }
        if status != 200 {
            return Err(format!("scroll-frame returned HTTP {status}"));
        }
        if payload.len() > MAX_VDS_FRAME_BYTES || payload.len() < 4 {
            return Err("scroll-frame returned invalid frame size".into());
        }
        let hdr = |name: &str| -> Option<&str> {
            headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        };
        let is_h264 = hdr("content-type")
            .is_some_and(|ct| ct.to_ascii_lowercase().contains("video/h264"))
            || hdr("x-glass-codec").is_some_and(|c| c.eq_ignore_ascii_case("h264"));
        let actual_y = hdr("x-glass-scroll-y")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(scroll_y)
            .clamp(0.0, MAX_VDS_HEIGHT);
        let seq = hdr("x-glass-seq")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let doc_h = hdr("x-glass-h")
            .or_else(|| hdr("x-glass-doc-h"))
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, MAX_VDS_HEIGHT);
        let mode = match hdr("x-glass-mode") {
            Some(m) if m.eq_ignore_ascii_case("tiles") || m.eq_ignore_ascii_case("vds") => GlassMode::Tiles,
            _ => GlassMode::Canvas,
        };
        let sticky_canvas = hdr("x-glass-sticky")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let got_keyframe = hdr("x-glass-keyframe")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        Ok(ScrollFrame {
            payload,
            is_h264,
            scroll_y: actual_y,
            seq,
            doc_h,
            mode,
            sticky_canvas,
            keyframe: got_keyframe,
        })
    }

    /// Progressive settle refresh (`POST /v1/refresh`): waits briefly for a
    /// `settling: true` page to finish hydrating/loading and returns the settled metadata.
    pub fn refresh(&self, session: &str) -> Result<VdsPage, String> {
        let mut body = String::with_capacity(64);
        body.push_str("{\"session\":");
        push_json_str(session, &mut body);
        body.push('}');
        self.post_vds("/v1/refresh", body.as_bytes())
    }

    /// Fetch a WebKit 2× Retina compositor tile (`GET /v1/tile?session=<id>&idx=<k>&seq=<n>`)
    /// over the persistent Keep-Alive socket with strict 4 MiB + bounds checks.
    pub fn fetch_tile(
        &self,
        session: &str,
        idx: u32,
        seq: u64,
        default_tile_h: f32,
    ) -> Result<TileFrame, String> {
        if session.is_empty() || session.len() > 128 || url::has_control_or_nul(session) {
            return Err("invalid tile session".into());
        }
        if idx >= MAX_VDS_TILES {
            return Err("tile index out of bounds".into());
        }
        let path = format!(
            "/v1/tile?session={}&idx={idx}&seq={seq}",
            percent_encode_query(session),
        );
        let (status, headers, jpeg) = self
            .request(
                "GET",
                &path,
                &[],
                true,
                false,
                true,
                MAX_VDS_FRAME_BYTES,
                CONNECT_TIMEOUT,
                TILE_READ_TIMEOUT,
            )
            .map_err(|e| format!("tile fetch failed: {e}"))?;
        if status == 401 {
            return Err("VioletGlass rejected token (HTTP 401)".into());
        }
        if status != 200 {
            return Err(format!("tile fetch returned HTTP {status}"));
        }
        if jpeg.len() > MAX_VDS_FRAME_BYTES || jpeg.len() < 8 {
            return Err("tile fetch returned invalid JPEG size".into());
        }
        let hdr = |name: &str| -> Option<&str> {
            headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        };
        let got_idx = hdr("x-glass-tile-idx")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&n| n < MAX_VDS_TILES)
            .unwrap_or(idx);
        let fallback_y = (got_idx as f32 * default_tile_h.max(64.0)).clamp(0.0, MAX_VDS_HEIGHT);
        let tile_y = hdr("x-glass-tile-y")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(fallback_y)
            .clamp(0.0, MAX_VDS_HEIGHT);
        let tile_h = hdr("x-glass-tile-h")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(default_tile_h.max(64.0))
            .clamp(1.0, 2400.0);
        let doc_h = hdr("x-glass-doc-h")
            .or_else(|| hdr("x-glass-h"))
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.0)
            .clamp(0.0, MAX_VDS_HEIGHT);
        let got_seq = hdr("x-glass-seq")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(seq);
        Ok(TileFrame {
            jpeg,
            idx: got_idx,
            tile_y,
            tile_h,
            doc_h,
            seq: got_seq,
        })
    }

    pub fn input(&self, session: &str, id: &str, value: &str, submit: bool) -> Result<VdsPage, String> {
        let mut body = String::with_capacity(192);
        body.push_str("{\"session\":");
        push_json_str(session, &mut body);
        body.push_str(",\"id\":");
        push_json_str(id, &mut body);
        body.push_str(",\"value\":");
        push_json_str(value, &mut body);
        body.push_str(&format!(",\"submit\":{}}}", if submit { "true" } else { "false" }));
        self.post_vds("/v1/input", body.as_bytes())
    }

    pub fn fetch_frame(&self, frame_path: &str) -> Result<Vec<u8>, String> {
        let clean = sanitize_frame_path(frame_path)
            .ok_or_else(|| "rejected non-local frame path".to_string())?;
        let (status, _, body) = self
            .request(
                "GET",
                &clean,
                &[],
                true,
                false,
                true,
                MAX_VDS_FRAME_BYTES,
                CONNECT_TIMEOUT,
                READ_TIMEOUT,
            )
            .map_err(|e| format!("frame fetch failed: {e}"))?;
        if status != 200 {
            return Err(format!("frame fetch returned HTTP {status}"));
        }
        if body.len() > MAX_VDS_FRAME_BYTES {
            return Err("frame exceeds 4 MiB limit".into());
        }
        Ok(body)
    }

    pub fn close(&self, session: &str) {
        let mut body = String::with_capacity(64);
        body.push_str("{\"session\":");
        push_json_str(session, &mut body);
        body.push('}');
        let _ = self.request(
            "POST",
            "/v1/close",
            body.as_bytes(),
            true,
            false,
            false,
            4096,
            CLOSE_TIMEOUT,
            CLOSE_TIMEOUT,
        );
    }

    fn post_vds(&self, path: &str, req_body: &[u8]) -> Result<VdsPage, String> {
        let (status, _, resp_body) = self
            .request(
                "POST",
                path,
                req_body,
                true,
                true,
                true,
                MAX_VDS_JSON_BYTES,
                CONNECT_TIMEOUT,
                READ_TIMEOUT,
            )
            .map_err(|e| format!("VioletGlass request failed: {e}"))?;
        if status == 401 {
            return Err("VioletGlass rejected token (HTTP 401)".into());
        }
        if status == 403 {
            if let Err(detail) = parse_vds_json(&resp_body) {
                return Err(format!("VioletGlass blocked request ({detail})"));
            }
            return Err("VioletGlass blocked request (HTTP 403)".into());
        }
        if status != 200 {
            if let Err(detail) = parse_vds_json(&resp_body) {
                return Err(format!("VioletGlass HTTP {status}: {detail}"));
            }
            return Err(format!("VioletGlass returned HTTP {status}"));
        }
        parse_vds_json(&resp_body)
    }

    #[allow(clippy::too_many_arguments)]
    fn request(
        &self,
        method: &str,
        path: &str,
        body: &[u8],
        send_auth: bool,
        want_gzip: bool,
        allow_retry_pooled: bool,
        max_resp: usize,
        connect_timeout: Duration,
        read_timeout: Duration,
    ) -> io::Result<(u16, Vec<(String, String)>, Vec<u8>)> {
        let full_url = format!("{}{}", self.config.base_url, path);
        let auth_header = if send_auth {
            self.config.token.as_ref().map(|t| format!("Bearer {t}"))
        } else {
            None
        };

        if full_url.starts_with("https://") {
            let mut hdrs: Vec<(&str, &str)> = Vec::with_capacity(5);
            hdrs.push(("User-Agent", "Ladybird-VioletGlass/1.0"));
            hdrs.push(("Accept", if want_gzip { "application/json" } else { "*/*" }));
            hdrs.push(("Accept-Encoding", if want_gzip { "gzip" } else { "identity" }));
            if !body.is_empty() {
                hdrs.push(("Content-Type", "application/json"));
            }
            if let Some(a) = auth_header.as_deref() {
                hdrs.push(("Authorization", a));
            }
            let resp = if allow_retry_pooled {
                violet::http::request_idempotent_with_limit(method, &full_url, &hdrs, body, max_resp)?
            } else {
                violet::http::request_with_limit(method, &full_url, &hdrs, body, max_resp)?
            };
            return Ok((resp.status, resp.headers, resp.body));
        }

        // Plain HTTP/1.1 Keep-Alive pooled client for local Mac / LAN companion.
        let parsed = Url::parse(&full_url)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid glass URL"))?;

        let mut req = format!(
            "{method} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Ladybird-VioletGlass/1.0\r\nAccept: {}\r\nAccept-Encoding: {}\r\nConnection: keep-alive\r\n",
            parsed.path,
            parsed.authority,
            if want_gzip { "application/json" } else { "*/*" },
            if want_gzip { "gzip" } else { "identity" },
        );
        if !body.is_empty() {
            req.push_str("Content-Type: application/json\r\n");
        }
        if let Some(a) = auth_header.as_deref() {
            req.push_str(&format!("Authorization: {a}\r\n"));
        }
        if !body.is_empty() || method == "POST" {
            req.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        req.push_str("\r\n");
        let mut req_bytes = req.into_bytes();
        req_bytes.extend_from_slice(body);

        for attempt in 0..2 {
            let kept = if attempt == 0 && allow_retry_pooled {
                take_glass_conn(&parsed.authority)
            } else {
                None
            };
            let fresh = kept.is_none();
            let mut conn = match kept {
                Some(c) => {
                    let _ = c.get_ref().set_read_timeout(Some(read_timeout));
                    let _ = c.get_ref().set_write_timeout(Some(WRITE_TIMEOUT));
                    c
                }
                None => {
                    let host = parsed.host();
                    let port = parsed.port();
                    let addrs = (host, port).to_socket_addrs()?;
                    let mut sock = None;
                    let mut last_err = None;
                    for addr in addrs {
                        match TcpStream::connect_timeout(&addr, connect_timeout) {
                            Ok(s) => {
                                sock = Some(s);
                                break;
                            }
                            Err(e) => last_err = Some(e),
                        }
                    }
                    let sock = sock.ok_or_else(|| {
                        last_err.unwrap_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "no glass addr"))
                    })?;
                    let _ = sock.set_read_timeout(Some(read_timeout));
                    let _ = sock.set_write_timeout(Some(WRITE_TIMEOUT));
                    let _ = sock.set_nodelay(true);
                    BufReader::with_capacity(32 << 10, sock)
                }
            };

            match exchange_glass_http(&mut conn, &req_bytes, max_resp) {
                Ok((status, headers, resp_body, reusable)) => {
                    if reusable {
                        put_glass_conn(parsed.authority.clone(), conn);
                    }
                    return Ok((status, headers, resp_body));
                }
                Err(e) if fresh || !is_stale_keepalive_error(&e) => return Err(e),
                Err(_) => continue,
            }
        }
        Err(io::Error::other("glass request failed after retry"))
    }
}

fn is_stale_keepalive_error(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::NotConnected
    )
}

fn exchange_glass_http(
    conn: &mut BufReader<TcpStream>,
    req_bytes: &[u8],
    max_resp: usize,
) -> io::Result<(u16, Vec<(String, String)>, Vec<u8>, bool)> {
    conn.get_mut().write_all(req_bytes)?;
    conn.get_mut().flush()?;

    let mut line = String::new();
    if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "glass connection closed"));
    }
    let is_http10 = line.starts_with("HTTP/1.0");
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad glass status line"))?;

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut total_hdr = line.len();
    loop {
        let n = read_line_bounded(conn, &mut line, MAX_HEADER_LINE)?;
        if n == 0 {
            break;
        }
        total_hdr += n;
        if total_hdr > MAX_HEADER_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "glass headers too large"));
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "too many glass headers"));
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }

    let header = |name: &str| -> Option<&str> {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    let conn_hdr = header("connection").map(|v| v.to_ascii_lowercase());
    let server_close = conn_hdr.as_deref().is_some_and(|v| v.contains("close"))
        || (is_http10 && !conn_hdr.as_deref().is_some_and(|v| v.contains("keep-alive")));

    let mut resp_body = Vec::new();
    let framed: bool;
    if header("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        loop {
            if read_line_bounded(conn, &mut line, MAX_HEADER_LINE)? == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated chunk"));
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
            if size > max_resp.saturating_sub(resp_body.len()) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "chunk exceeds limit"));
            }
            let at = resp_body.len();
            resp_body.resize(at + size, 0);
            conn.read_exact(&mut resp_body[at..])?;
            read_line_bounded(conn, &mut line, 128)?;
        }
        framed = true;
    } else if let Some(cl) = header("content-length") {
        let n: usize = cl
            .trim()
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad content-length"))?;
        if n > max_resp {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "glass body exceeds limit"));
        }
        resp_body.resize(n, 0);
        conn.read_exact(&mut resp_body)?;
        framed = true;
    } else {
        conn.take(max_resp as u64 + 1).read_to_end(&mut resp_body)?;
        if resp_body.len() > max_resp {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "glass body exceeds limit"));
        }
        framed = false;
    }

    if resp_body.len() >= 2
        && resp_body[0] == 0x1f
        && resp_body[1] == 0x8b
        && header("content-encoding").is_some_and(|v| {
            v.split(',')
                .any(|p| matches!(p.trim().to_ascii_lowercase().as_str(), "gzip" | "x-gzip"))
        })
    {
        resp_body = violet::http::gunzip_with_limit(&resp_body, max_resp)?;
    }

    Ok((status, headers, resp_body, framed && !server_close))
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
                return Err(io::Error::new(io::ErrorKind::InvalidData, "header line too long"));
            }
            raw.extend_from_slice(&buf[..take]);
            reader.consume(take);
            break;
        }
        let len = buf.len();
        if raw.len() + len > limit {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "header line too long"));
        }
        raw.extend_from_slice(buf);
        reader.consume(len);
    }
    *out = String::from_utf8_lossy(&raw).into_owned();
    Ok(raw.len())
}

fn percent_encode_query(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len() + 16);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

fn push_json_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom;
    use std::net::TcpListener;

    #[test]
    fn parses_v2_tiles_payload_hitmap_and_reader() {
        let json = r##"{
            "v": 2,
            "session": "s1",
            "url": "https://www.tesla.com/",
            "title": "Electric Cars, Solar & Clean Energy | Tesla",
            "bg": "#000000",
            "w": 360,
            "h": 3594,
            "vw": 360,
            "vh": 636,
            "scroll_y": 0,
            "seq": 3,
            "mode": "tiles",
            "tile_h": 636,
            "tile_count": 6,
            "settling": false,
            "sticky_canvas": false,
            "snapshot_url": "",
            "links": [
                {"x":16,"y":124,"w":328,"h":40,"href":"https://www.tesla.com/modely"}
            ],
            "inputs": [
                {"id":"in0","x":16,"y":64,"w":328,"h":42,"kind":"search","val":"","ph":"Search Tesla"}
            ],
            "reader": [
                "Model Y — Starting at $37,490",
                "Experience full self-driving capability, long range battery performance, and seamless home solar integration across every modern vehicle.",
                "Reserve online in minutes with transparent pricing and instant delivery scheduling."
            ],
            "focused_input": null
        }"##;

        let page = parse_vds_json(json.as_bytes()).expect("valid v2 tiles");
        assert_eq!(page.version, 2);
        assert_eq!(page.session, "s1");
        assert_eq!(page.mode, GlassMode::Tiles);
        assert_eq!(page.seq, 3);
        assert_eq!(page.tile_h, 636.0);
        assert_eq!(page.tile_count, 6);
        assert_eq!(page.links.len(), 1);
        assert_eq!(page.inputs.len(), 1);
        assert_eq!(page.reader.len(), 3);
        assert!(page.snapshot_url.is_none());

        let reader = vds_to_reader(&page).expect("v2 reader article");
        assert_eq!(reader.host, "tesla.com");
        assert_eq!(reader.article.blocks.len(), 3);
    }

    #[test]
    fn enforces_json_size_tile_count_height_and_url_security_bounds() {
        // 1. Oversized JSON payload (> 512 KiB) must be rejected before parsing.
        let huge = vec![b' '; MAX_VDS_JSON_BYTES + 1];
        assert!(parse_vds_json(&huge).is_err());

        // 2. Link/reader counts capped, tile_count & height clamped, dangerous schemes &
        // foreign snapshot_url stripped cleanly; legacy `ops` cleanly skipped.
        let mut links = String::from("[");
        links.push_str(r#"{"x":0,"y":0,"w":50,"h":20,"href":"javascript:alert(1)"},"#);
        links.push_str(r#"{"x":0,"y":20,"w":50,"h":20,"href":"file:///etc/passwd"},"#);
        links.push_str(r#"{"x":0,"y":40,"w":50,"h":20,"href":"https://safe.example/ok"}"#);
        links.push(']');
        let payload = format!(
            r##"{{
                "v": 2, "session": "s2", "url": "https://example.com/", "title": "Bounds",
                "w": 99999, "h": 999999, "vw": 360, "vh": 636, "mode": "canvas",
                "tile_count": 999,
                "snapshot_url": "https://evil.example/steal-token",
                "ops": [{{"t":"rect","x":0,"y":0,"w":10,"h":10}}],
                "links": {links}
            }}"##
        );
        let page = parse_vds_json(payload.as_bytes()).expect("clamped VDS");
        assert_eq!(page.h, MAX_VDS_HEIGHT);
        assert_eq!(page.w, MAX_VDS_WIDTH);
        assert_eq!(page.tile_count, MAX_VDS_TILES);
        assert!(page.snapshot_url.is_none(), "foreign snapshot_url must be rejected");
        assert_eq!(page.links.len(), 1);
        assert_eq!(page.links[0].href, "https://safe.example/ok");
    }

    #[test]
    fn detects_waf_and_js_canvas_shells_without_escalating_native_or_youtube() {
        // 1. tellviolet.com-style `<canvas>` shell -> escalate ("canvas-shell")
        let tv_url = Url::parse("https://tellviolet.com/").unwrap();
        let tv_html = r#"<!doctype html><html><head><title>Violet</title></head><body><canvas id="stage"></canvas><main id="one"></main><script src="/app.js"></script><noscript>Enable JS</noscript></body></html>"#;
        let tv_doc = dom::parse(tv_html);
        assert_eq!(
            detect_escalation_reason(&tv_url, 200, &tv_doc, tv_html),
            Some("canvas-shell")
        );

        // 2. Akamai 403 on text.npr.org -> escalate ("waf-status")
        let npr_url = Url::parse("https://text.npr.org/").unwrap();
        let npr_doc = dom::parse("<html><body>Access Denied</body></html>");
        assert_eq!(
            detect_escalation_reason(&npr_url, 403, &npr_doc, "Access Denied"),
            Some("waf-status")
        );

        // 3. Empty React SPA shell -> escalate ("js-shell")
        let spa_url = Url::parse("https://x.com/").unwrap();
        let spa_html = r#"<html><body><div id="root"></div><script src="/bundle.js"></script></body></html>"#;
        let spa_doc = dom::parse(spa_html);
        assert_eq!(
            detect_escalation_reason(&spa_url, 200, &spa_doc, spa_html),
            Some("js-shell")
        );

        // 3b. Blank body with `<script>` ONLY inside `<head>` (e.g., Reddit JS PoW challenge)
        let reddit_url = Url::parse("https://www.reddit.com/").unwrap();
        let reddit_html = r#"<!doctype html><html><head><title>Reddit</title><script>window.__pow=1;</script></head><body></body></html>"#;
        let reddit_doc = dom::parse(reddit_html);
        assert_eq!(
            detect_escalation_reason(&reddit_url, 200, &reddit_doc, reddit_html),
            Some("js-shell")
        );

        // 4. YouTube MUST NEVER auto-escalate (native hydrate.rs + FFmpeg!)
        let yt_url = Url::parse("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(detect_escalation_reason(&yt_url, 200, &spa_doc, spa_html), None);

        // 5. Local / private host MUST NEVER auto-escalate
        let local_url = Url::parse("http://127.0.0.1:8080/").unwrap();
        assert_eq!(detect_escalation_reason(&local_url, 403, &spa_doc, spa_html), None);

        // 6. Rich native site (Hacker News / Wikipedia) MUST stay Native
        let hn_url = Url::parse("https://news.ycombinator.com/").unwrap();
        let hn_html = "<html><body><a href='1'>Story One Headline</a><a href='2'>Story Two Headline</a><a href='3'>Story Three Headline</a><a href='4'>Story Four Headline</a><p>Lots of real server-rendered HTML content that Ladybird renders fast and natively with zero JavaScript needed at all.</p><script src='hn.js'></script></body></html>";
        let hn_doc = dom::parse(hn_html);
        assert_eq!(detect_escalation_reason(&hn_url, 200, &hn_doc, hn_html), None);
    }

    #[test]
    fn parses_glass_config_text_and_validates_urls() {
        let cfg = parse_glass_config_text("# VioletGlass\nhttp://192.168.1.42:7842/\nsecret-tok-123\n")
            .expect("valid config");
        assert_eq!(cfg.base_url, "http://192.168.1.42:7842");
        assert_eq!(cfg.token.as_deref(), Some("secret-tok-123"));

        assert!(parse_glass_config_text("ftp://evil.com\n").is_none());
        assert!(parse_glass_config_text("http://127.0.0.1:7842\r\nX-Inject: 1").is_some());
        assert!(sanitize_glass_base_url("http://127.0.0.1:7842\r\nEvil: 1").is_none());
    }

    #[test]
    fn glass_client_roundtrips_open_and_frame_over_local_http() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                assert!(req.contains("Authorization: Bearer test-secret"));
                if req.starts_with("POST /v1/open") {
                    let body = r##"{"v":1,"session":"s1","url":"https://tellviolet.com/","title":"Violet","bg":"#0b0b0c","w":360,"h":3000,"vw":360,"vh":636,"scroll_y":0,"seq":1,"mode":"canvas","snapshot_url":"/v1/frame?session=s1&seq=1","ops":[],"links":[],"inputs":[],"focused_input":null}"##;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                } else if req.starts_with("GET /v1/frame?session=s1&seq=1") {
                    let fake_jpg = b"\xff\xd8\xff\xe0FAKEJPEG";
                    let mut resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        fake_jpg.len()
                    )
                    .into_bytes();
                    resp.extend_from_slice(fake_jpg);
                    stream.write_all(&resp).unwrap();
                }
            }
        });

        let client = GlassClient::new(GlassConfig {
            base_url: format!("http://127.0.0.1:{port}"),
            token: Some("test-secret".into()),
        });
        let page = client
            .open("s1", "https://tellviolet.com/", 360, 636, 2, "auto", false)
            .expect("open succeeded");
        assert_eq!(page.mode, GlassMode::Canvas);
        assert_eq!(page.title, "Violet");
        let snap = page.snapshot_url.as_deref().expect("snapshot_url");
        let frame = client.fetch_frame(snap).expect("frame bytes");
        assert!(frame.starts_with(b"\xff\xd8"));

        handle.join().unwrap();
    }

    #[test]
    fn glass_client_reuses_keep_alive_socket_for_scroll_frame() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        // Server accepts ONLY ONE TCP connection and serves 2 sequential Keep-Alive scroll-frame RPCs!
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            for seq in 1..=2u64 {
                let mut line = String::new();
                let n = reader.read_line(&mut line).unwrap();
                assert!(n > 0 && line.starts_with("POST /v1/scroll-frame"));
                let mut cl = 0usize;
                let mut saw_ka = false;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            cl = v.trim().parse().unwrap();
                        }
                        if k.eq_ignore_ascii_case("connection") && v.to_ascii_lowercase().contains("keep-alive") {
                            saw_ka = true;
                        }
                    }
                }
                assert!(saw_ka, "expected Connection: keep-alive");
                let mut body = vec![0u8; cl];
                reader.read_exact(&mut body).unwrap();
                let fake_jpg = b"\xff\xd8\xff\xe0KEEPALIVEJPEG";
                let mut resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: keep-alive\r\nX-Glass-Scroll-Y: {}\r\nX-Glass-Seq: {}\r\nX-Glass-H: 4800\r\nX-Glass-Mode: canvas\r\n\r\n",
                    fake_jpg.len(),
                    seq * 250,
                    seq
                )
                .into_bytes();
                resp.extend_from_slice(fake_jpg);
                stream.write_all(&resp).unwrap();
                stream.flush().unwrap();
            }
        });

        let client = GlassClient::new(GlassConfig {
            base_url: format!("http://127.0.0.1:{port}"),
            token: Some("ka-tok".into()),
        });
        let f1 = client.scroll_frame("s1", 250.0, false, "jpeg", false).expect("draft scroll-frame");
        assert_eq!(f1.seq, 1);
        assert_eq!(f1.scroll_y, 250.0);
        assert_eq!(f1.doc_h, 4800.0);
        assert_eq!(f1.mode, GlassMode::Canvas);
        assert!(!f1.is_h264);
        assert!(f1.payload.starts_with(b"\xff\xd8"));

        let f2 = client.scroll_frame("s1", 500.0, true, "jpeg", false).expect("final scroll-frame on same socket");
        assert_eq!(f2.seq, 2);
        assert_eq!(f2.scroll_y, 500.0);

        handle.join().unwrap();
    }

    #[test]
    fn parses_v2_flags_h264_scroll_frame_refresh_and_retina_tile() {
        // 1. settling & sticky_canvas & snapshot alias parse cleanly
        let with_flags = r##"{"v":2,"session":"s2","url":"https://ford.com/","title":"Ford","bg":"#ffffff","w":360,"h":2400,"vw":360,"vh":636,"mode":"tiles","tile_h":636,"tile_count":4,"settling":true,"sticky_canvas":true,"snapshot":"/v1/frame?session=s2&seq=1","links":[],"inputs":[]}"##;
        let p = parse_vds_json(with_flags.as_bytes()).expect("v2 with flags");
        assert!(p.settling);
        assert!(p.sticky_canvas);
        assert_eq!(p.tile_count, 4);
        assert_eq!(p.snapshot_url.as_deref(), Some("/v1/frame?session=s2&seq=1"));

        let without_flags = r##"{"v":2,"session":"s2","url":"https://ford.com/","title":"Ford","bg":"#ffffff","w":360,"h":2400,"vw":360,"vh":636,"mode":"tiles","links":[],"inputs":[]}"##;
        let p2 = parse_vds_json(without_flags.as_bytes()).expect("v2 default flags");
        assert!(!p2.settling);
        assert!(!p2.sticky_canvas);
        assert_eq!(p2.tile_count, 4); // ceil(2400 / 636)

        // 2. Round-trip H.264 scroll-frame + /v1/refresh + GET /v1/tile over Keep-Alive
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());

            // Req 1: POST /v1/scroll-frame with codec="h264"
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("POST /v1/scroll-frame"));
            let mut cl = 0usize;
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() { break; }
                if let Some((k, v)) = line.split_once(':') && k.eq_ignore_ascii_case("content-length") {
                    cl = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0u8; cl];
            reader.read_exact(&mut body).unwrap();
            let body_s = String::from_utf8_lossy(&body);
            assert!(body_s.contains("\"codec\":\"h264\""), "body={body_s}");
            assert!(body_s.contains("\"keyframe\":true"), "body={body_s}");
            let h264 = b"\x00\x00\x00\x01\x67FAKEH264IDR";
            let mut r1 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: video/h264\r\nContent-Length: {}\r\nConnection: keep-alive\r\nX-Glass-Scroll-Y: 420\r\nX-Glass-Seq: 9\r\nX-Glass-H: 6000\r\nX-Glass-Mode: canvas\r\nX-Glass-Sticky: 1\r\nX-Glass-Keyframe: 1\r\n\r\n",
                h264.len()
            ).into_bytes();
            r1.extend_from_slice(h264);
            stream.write_all(&r1).unwrap();
            stream.flush().unwrap();

            // Req 2: POST /v1/refresh
            line.clear();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("POST /v1/refresh"));
            cl = 0;
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() { break; }
                if let Some((k, v)) = line.split_once(':') && k.eq_ignore_ascii_case("content-length") {
                    cl = v.trim().parse().unwrap();
                }
            }
            let mut rb = vec![0u8; cl];
            reader.read_exact(&mut rb).unwrap();
            let vds_json = br##"{"v":2,"session":"s2","url":"https://www.reddit.com/","title":"Reddit","bg":"#ffffff","w":360,"h":4000,"vw":360,"vh":636,"mode":"tiles","tile_h":636,"tile_count":7,"settling":false,"links":[],"inputs":[]}"##;
            let mut r2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                vds_json.len()
            ).into_bytes();
            r2.extend_from_slice(vds_json);
            stream.write_all(&r2).unwrap();
            stream.flush().unwrap();

            // Req 3: GET /v1/tile?session=s2&idx=5&seq=2
            line.clear();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("GET /v1/tile?session=s2&idx=5&seq=2 "), "got {line}");
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() { break; }
            }
            let fake_jpg = b"\xff\xd8\xff\xe0RETINATILE";
            let mut r3 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: keep-alive\r\nX-Glass-Tile-Idx: 5\r\nX-Glass-Tile-Y: 3180\r\nX-Glass-Tile-H: 414\r\nX-Glass-Doc-H: 3594\r\nX-Glass-Seq: 2\r\n\r\n",
                fake_jpg.len()
            ).into_bytes();
            r3.extend_from_slice(fake_jpg);
            stream.write_all(&r3).unwrap();
            stream.flush().unwrap();
        });

        let client = GlassClient::new(GlassConfig {
            base_url: format!("http://127.0.0.1:{port}"),
            token: Some("tok2".into()),
        });
        let sf = client.scroll_frame("s2", 420.0, false, "h264", true).expect("h264 frame");
        assert!(sf.is_h264);
        assert!(sf.sticky_canvas);
        assert!(sf.keyframe);
        assert_eq!(sf.seq, 9);
        assert!(sf.payload.starts_with(b"\x00\x00\x00\x01"));

        let refreshed = client.refresh("s2").expect("refresh");
        assert!(!refreshed.settling);
        assert_eq!(refreshed.mode, GlassMode::Tiles);
        assert_eq!(refreshed.title, "Reddit");

        let tile = client.fetch_tile("s2", 5, 2, 636.0).expect("retina tile");
        assert_eq!(tile.idx, 5);
        assert_eq!(tile.tile_y, 3180.0);
        assert_eq!(tile.tile_h, 414.0);
        assert_eq!(tile.doc_h, 3594.0);
        assert_eq!(tile.seq, 2);
        assert!(tile.jpeg.starts_with(b"\xff\xd8"));

        handle.join().unwrap();
    }

    #[test]
    fn parses_large_hitmap_linearly_and_escalates_stage_canvas_with_nav_links() {
        let mut links = String::from("[");
        for i in 0..400 {
            if i > 0 {
                links.push(',');
            }
            links.push_str(&format!(
                r##"{{"x":16,"y":{},"w":328,"h":20,"href":"https://www.nytimes.com/story/{}"}}"##,
                i * 24,
                i
            ));
        }
        links.push(']');
        let payload = format!(
            r##"{{"v":2,"session":"s1","url":"https://www.nytimes.com/","title":"NYT — café","bg":"#ffffff","w":360,"h":10000,"vw":360,"vh":636,"mode":"tiles","tile_h":636,"tile_count":16,"links":{links},"inputs":[]}}"##
        );
        let t0 = Instant::now();
        let page = parse_vds_json(payload.as_bytes()).expect("large hitmap");
        let elapsed_ms = t0.elapsed().as_millis();
        assert_eq!(page.links.len(), 400);
        assert!(elapsed_ms < 50, "O(N) parse should be fast, took {elapsed_ms}ms");

        // Malformed \u followed by multi-byte UTF-8 must error cleanly without panicking.
        let bad = "{\"v\":2,\"title\":\"\\uéé\"}";
        assert!(parse_vds_json(bad.as_bytes()).is_err());

        // Updated tellviolet.com with `<canvas id="stage">` + 8 nav links + 500 chars still escalates!
        let tv_url = Url::parse("https://tellviolet.com/").unwrap();
        let tv_html = r#"<!doctype html><html><head><title>Violet OS</title></head><body><nav><a href="/a">1</a><a href="/b">2</a><a href="/c">3</a><a href="/d">4</a><a href="/e">5</a><a href="/f">6</a><a href="/g">7</a><a href="/h">8</a></nav><canvas id="stage"></canvas><main><h1>Built different.</h1><p>Open-source phone your agent builds with hardware security and clean typography across chapters.</p></main><script type="module" src="/app.js"></script></body></html>"#;
        let tv_doc = dom::parse(tv_html);
        assert_eq!(
            detect_escalation_reason(&tv_url, 200, &tv_doc, tv_html),
            Some("canvas-shell")
        );
    }

    #[test]
    fn live_first_routing_and_offline_error_classification() {
        // Modern web sites go straight to Live-First when Glass is available.
        for live_url in [
            "https://www.ford.com/",
            "https://www.tesla.com/",
            "https://www.apple.com/",
            "https://github.com/LadybirdBrowser/ladybird",
            "https://www.cnn.com/",
            "https://www.nytimes.com/",
            "https://tellviolet.com/",
        ] {
            let u = Url::parse(live_url).unwrap();
            assert!(should_prefer_live(&u, false, false), "{live_url} should default to Live");
            // Explicit user pin to Native overrides Live-First.
            assert!(!should_prefer_live(&u, true, false), "{live_url} pinned Native should stay Native");
        }

        // Pure/lite sites stay fast Native by default, unless user explicitly pins Live.
        for lite_url in [
            "https://news.ycombinator.com/",
            "https://lobste.rs/",
            "https://en.m.wikipedia.org/wiki/Ladybird_(web_browser)",
            "https://lite.cnn.com/",
            "https://lite.duckduckgo.com/lite/",
            "http://info.cern.ch/",
            "https://example.com/",
            "https://ladybird.org/",
            "https://wttr.in/",
        ] {
            let u = Url::parse(lite_url).unwrap();
            assert!(!should_prefer_live(&u, false, false), "{lite_url} should default to Native");
            assert!(should_prefer_live(&u, false, true), "{lite_url} pinned Live should go Live");
        }

        // YouTube and private/LAN hosts NEVER escalate even if pinned Live.
        for never_url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://m.youtube.com/",
            "https://youtu.be/dQw4w9WgXcQ",
            "http://127.0.0.1:8080/",
            "http://192.168.1.5/",
        ] {
            let u = Url::parse(never_url).unwrap();
            assert!(!should_prefer_live(&u, false, false), "{never_url} must stay Native");
            assert!(!should_prefer_live(&u, false, true), "{never_url} must never escalate");
        }

        // True companion-offline errors trigger short global backoff; single-page
        // timeouts (504 / os error 11), upstream 502/render errors, and policy blocks do NOT.
        assert!(is_glass_unavailable_error("VioletGlass request failed: connection refused"));
        assert!(is_glass_unavailable_error("VioletGlass request failed: Connection refused (os error 111)"));
        assert!(is_glass_unavailable_error("VioletGlass HTTP 503: Mac companion not connected"));
        assert!(is_glass_unavailable_error("VioletGlass HTTP 503: violet-glass unavailable"));
        assert!(is_glass_unavailable_error("VioletGlass HTTP 503: agent unavailable"));
        assert!(is_glass_unavailable_error("VioletGlass returned HTTP 503"));
        assert!(is_glass_unavailable_error("VioletGlass request failed: Network is unreachable"));
        assert!(!is_glass_unavailable_error("VioletGlass returned HTTP 504"));
        assert!(!is_glass_unavailable_error("VioletGlass HTTP 504: timeout"));
        assert!(!is_glass_unavailable_error("VioletGlass returned HTTP 502"));
        assert!(!is_glass_unavailable_error("VioletGlass HTTP 500: render_error"));
        assert!(!is_glass_unavailable_error(
            "VioletGlass request failed: Resource temporarily unavailable (os error 11)"
        ));
        assert!(!is_glass_unavailable_error("VioletGlass request failed: operation timed out"));
        assert!(!is_glass_unavailable_error("VioletGlass rejected token (HTTP 401)"));
        assert!(!is_glass_unavailable_error("VioletGlass blocked request (ssrf_blocked)"));
    }

    #[test]
    fn glass_http_tolerates_pre_decompressed_gzip_header() {
        use std::io::Write as _;
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = r##"{"v":1,"session":"s1","url":"https://ford.com/","title":"Ford","bg":"#ffffff","w":360,"h":1200,"vw":360,"vh":636,"scroll_y":0,"seq":1,"mode":"tiles","tile_h":636,"tile_count":2,"ops":[],"links":[],"inputs":[],"focused_input":null}"##;
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = sock.read(&mut req);
            // Simulate an older URLSession proxy that decompressed gzip into plain JSON
            // while leaving `Content-Encoding: gzip` on the response header.
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).unwrap();
        });

        let client = GlassClient::new(GlassConfig {
            base_url: format!("http://127.0.0.1:{port}"),
            token: None,
        });
        let page = client.open("s1", "https://ford.com/", 360, 636, 2, "tiles", false).unwrap();
        assert_eq!(page.title, "Ford");
        assert_eq!(page.mode, GlassMode::Tiles);
        server.join().unwrap();
    }
}
