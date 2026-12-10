//! Zero-dependency server-embedded data hydrator for YouTube (`ytInitialData` /
//! `ytInitialPlayerResponse`) and generic JS-only SPAs (`<noscript>`, OpenGraph
//! meta tags, JSON-LD `application/ld+json`, and Google Search fallback).
//!
//! Strictly bounded (max JSON depth 64, max decoded payload 2 MiB, max 40
//! videos) with zero panics on malformed input.
use std::collections::HashSet;

use crate::dom::{Document, Kind, DOCUMENT};
use crate::url::Url;

const MAX_JSON_DEPTH: usize = 64;
const MAX_JSON_BYTES: usize = 2 << 20;
const MAX_VIDEOS: usize = 40;

// ---------------------------------------------------------------------------
// Compact, bounded zero-dependency JSON parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
#[allow(dead_code)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Extract YouTube text objects (`{"simpleText": "..."}` or `{"runs": [{"text": "..."}]}` or `{"content": "..."}`).
    fn yt_text(&self) -> Option<String> {
        if let Some(s) = self.as_str() {
            return (!s.is_empty()).then(|| s.to_string());
        }
        if let Some(s) = self.get("simpleText").and_then(Json::as_str) {
            return (!s.is_empty()).then(|| s.to_string());
        }
        if let Some(s) = self.get("content").and_then(Json::as_str) {
            return (!s.is_empty()).then(|| s.to_string());
        }
        if let Some(runs) = self.get("runs").and_then(Json::as_arr) {
            let mut out = String::new();
            for r in runs {
                if let Some(t) = r.get("text").and_then(Json::as_str) {
                    out.push_str(t);
                }
            }
            if !out.is_empty() {
                return Some(out);
            }
        }
        None
    }
}

struct JsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self { b: s.as_bytes(), i: 0 }
    }

    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn parse_val(&mut self, depth: usize) -> Option<Json> {
        if depth > MAX_JSON_DEPTH {
            return None;
        }
        self.skip_ws();
        let &c = self.b.get(self.i)?;
        match c {
            b'{' => self.parse_obj(depth + 1),
            b'[' => self.parse_arr(depth + 1),
            b'"' => self.parse_str().map(Json::Str),
            b't' if self.b[self.i..].starts_with(b"true") => {
                self.i += 4;
                Some(Json::Bool(true))
            }
            b'f' if self.b[self.i..].starts_with(b"false") => {
                self.i += 5;
                Some(Json::Bool(false))
            }
            b'n' if self.b[self.i..].starts_with(b"null") => {
                self.i += 4;
                Some(Json::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_num(),
            _ => None,
        }
    }

    fn parse_obj(&mut self, depth: usize) -> Option<Json> {
        self.i += 1; // '{'
        let mut pairs = Vec::new();
        self.skip_ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Some(Json::Obj(pairs));
        }
        loop {
            self.skip_ws();
            if self.b.get(self.i) != Some(&b'"') {
                return None;
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.b.get(self.i) != Some(&b':') {
                return None;
            }
            self.i += 1;
            let val = self.parse_val(depth)?;
            pairs.push((key, val));
            self.skip_ws();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Some(Json::Obj(pairs));
                }
                _ => return None,
            }
        }
    }

    fn parse_arr(&mut self, depth: usize) -> Option<Json> {
        self.i += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Some(Json::Arr(items));
        }
        loop {
            let val = self.parse_val(depth)?;
            items.push(val);
            self.skip_ws();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Some(Json::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_str(&mut self) -> Option<String> {
        self.i += 1; // '"'
        let start = self.i;
        // Fast path: scan for unescaped closing quote.
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b'"' {
                let s = std::str::from_utf8(&self.b[start..self.i]).ok()?.to_string();
                self.i += 1;
                return Some(s);
            }
            if c == b'\\' {
                break;
            }
            self.i += 1;
        }
        let mut out = String::from_utf8_lossy(&self.b[start..self.i]).into_owned();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'"' {
                return Some(out);
            }
            if c == b'\\' {
                let esc = *self.b.get(self.i)?;
                self.i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xd800..=0xdbff).contains(&code)
                            && self.b.get(self.i..self.i + 2) == Some(b"\\u")
                        {
                            self.i += 2;
                            if let Some(low) = self.parse_hex4()
                                && (0xdc00..=0xdfff).contains(&low)
                            {
                                let cp = 0x10000 + (((code as u32 - 0xd800) << 10) | (low as u32 - 0xdc00));
                                if let Some(ch) = char::from_u32(cp) {
                                    out.push(ch);
                                    continue;
                                }
                            }
                        }
                        if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else if c < 0x80 {
                out.push(c as char);
            } else {
                // Multi-byte UTF-8 sequence starting at self.i - 1.
                let s0 = self.i - 1;
                let width = if c & 0xe0 == 0xc0 {
                    2
                } else if c & 0xf0 == 0xe0 {
                    3
                } else if c & 0xf8 == 0xf0 {
                    4
                } else {
                    1
                };
                let end = (s0 + width).min(self.b.len());
                self.i = end;
                out.push_str(&String::from_utf8_lossy(&self.b[s0..end]));
            }
        }
        None
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        let slice = self.b.get(self.i..self.i + 4)?;
        let mut v = 0u16;
        for &b in slice {
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return None,
            };
            v = (v << 4) | d;
        }
        self.i += 4;
        Some(v)
    }

    fn parse_num(&mut self) -> Option<Json> {
        let start = self.i;
        while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'0'..=b'9' | b'.' | b'e' | b'E') {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        Some(Json::Num(s.parse::<f64>().unwrap_or(0.0)))
    }
}

fn parse_json_prefix(s: &str) -> Option<Json> {
    if s.len() > MAX_JSON_BYTES {
        return None;
    }
    let mut p = JsonParser::new(s);
    p.parse_val(0)
}

// ---------------------------------------------------------------------------
// JS embedded variable extractor (raw `{...}` AND `'\x7b\x22...'` hex strings)
// ---------------------------------------------------------------------------

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Unescape a single- or double-quoted JS string literal (`\xNN`, `\\`, `\'`, `\"`, `\n`, `\uNNNN`)
/// into the raw JSON text it encodes.
fn unescape_js_string(raw: &[u8]) -> Option<String> {
    if raw.len() > MAX_JSON_BYTES * 2 {
        return None;
    }
    let mut out = String::with_capacity(raw.len().min(MAX_JSON_BYTES));
    let mut i = 0;
    while i < raw.len() {
        if out.len() > MAX_JSON_BYTES {
            return None;
        }
        let b = raw[i];
        if b == b'\\' && i + 1 < raw.len() {
            let next = raw[i + 1];
            match next {
                b'x' if i + 3 < raw.len() => {
                    if let (Some(hi), Some(lo)) = (hex_nibble(raw[i + 2]), hex_nibble(raw[i + 3])) {
                        let byte = (hi << 4) | lo;
                        out.push(byte as char);
                        i += 4;
                        continue;
                    }
                }
                b'\\' => {
                    out.push('\\');
                    i += 2;
                    continue;
                }
                b'\'' => {
                    out.push('\'');
                    i += 2;
                    continue;
                }
                b'"' => {
                    out.push('"');
                    i += 2;
                    continue;
                }
                b'n' => {
                    out.push('\n');
                    i += 2;
                    continue;
                }
                b'r' => {
                    out.push('\r');
                    i += 2;
                    continue;
                }
                b't' => {
                    out.push('\t');
                    i += 2;
                    continue;
                }
                b'/' => {
                    out.push('/');
                    i += 2;
                    continue;
                }
                _ => {
                    out.push('\\');
                    i += 1;
                    continue;
                }
            }
        }
        if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else {
            let width = if b & 0xe0 == 0xc0 {
                2
            } else if b & 0xf0 == 0xe0 {
                3
            } else if b & 0xf8 == 0xf0 {
                4
            } else {
                1
            };
            let end = (i + width).min(raw.len());
            out.push_str(&String::from_utf8_lossy(&raw[i..end]));
            i = end;
        }
    }
    Some(out)
}

/// Extract the balanced JSON object `{...}` starting at `s[0] == '{'`.
fn slice_balanced_object(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    if b.first() != Some(&b'{') {
        return None;
    }
    let limit = b.len().min(MAX_JSON_BYTES);
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for (i, &c) in b[..limit].iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
        } else {
            match c {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&s[..=i]);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// Find a JS assignment to `var_name` (skipping `= null;`) and parse its JSON object.
fn extract_js_json(html: &str, var_name: &str) -> Option<Json> {
    let mut search_from = 0usize;
    while let Some(rel) = html[search_from..].find(var_name) {
        let after_name = search_from + rel + var_name.len();
        search_from = after_name;
        let rest = &html[after_name..];
        let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n', ']', '"', '\'']);
        let Some(after_eq) = trimmed.strip_prefix('=') else {
            continue;
        };
        let val = after_eq.trim_start();
        if val.starts_with('{') {
            if let Some(obj_slice) = slice_balanced_object(val)
                && let Some(j) = parse_json_prefix(obj_slice)
            {
                return Some(j);
            }
        } else if val.starts_with('\'') || val.starts_with('"') {
            let quote = val.as_bytes()[0];
            let vb = val.as_bytes();
            let limit = vb.len().min(MAX_JSON_BYTES * 2);
            let mut end = None;
            let mut k = 1usize;
            while k < limit {
                if vb[k] == b'\\' {
                    k += 2;
                    continue;
                }
                if vb[k] == quote {
                    end = Some(k);
                    break;
                }
                k += 1;
            }
            if let Some(end_idx) = end
                && let Some(decoded) = unescape_js_string(&vb[1..end_idx])
                && let Some(j) = parse_json_prefix(&decoded)
            {
                return Some(j);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// YouTube Hydrator
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct YtVideo {
    id: String,
    title: String,
    channel: String,
    channel_url: Option<String>,
    views: String,
    duration: String,
    published: String,
}

#[derive(Clone, Debug)]
struct YtWatchDetails {
    id: String,
    title: String,
    author: String,
    channel_id: String,
    views: String,
    duration: String,
    description: String,
}

#[derive(Clone, Debug)]
struct YtChannelMeta {
    title: String,
    description: String,
}

fn is_youtube_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "youtube.com" || h == "www.youtube.com" || h == "m.youtube.com" || h == "youtu.be"
}

fn is_valid_video_id(id: &str) -> bool {
    (8..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn format_duration_secs(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn format_view_count(raw: &str) -> String {
    let Ok(n) = raw.trim().parse::<u64>() else {
        return raw.to_string();
    };
    if n >= 1_000_000_000 {
        format!("{:.1}B views", n as f64 / 1_000_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.1}M views", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K views", n as f64 / 1_000.0)
    } else {
        format!("{n} views")
    }
}

fn extract_channel_url(owner_obj: &Json) -> Option<String> {
    let runs = owner_obj.get("runs").and_then(Json::as_arr)?;
    let first = runs.first()?;
    let nav = first.get("navigationEndpoint")?;
    if let Some(u) = nav.get("browseEndpoint").and_then(|b| b.get("canonicalBaseUrl")).and_then(Json::as_str)
        && u.starts_with('/')
    {
        return Some(format!("https://www.youtube.com{u}"));
    }
    if let Some(u) = nav.get("commandMetadata").and_then(|c| c.get("webCommandMetadata")).and_then(|w| w.get("url")).and_then(Json::as_str)
        && u.starts_with('/')
    {
        return Some(format!("https://www.youtube.com{u}"));
    }
    None
}

fn parse_video_renderer(obj: &Json) -> Option<YtVideo> {
    let id = obj.get("videoId").and_then(Json::as_str)?;
    if !is_valid_video_id(id) {
        return None;
    }
    let title = obj
        .get("headline")
        .and_then(Json::yt_text)
        .or_else(|| obj.get("title").and_then(Json::yt_text))?;
    if title.trim().is_empty() {
        return None;
    }
    let owner_obj = obj
        .get("shortBylineText")
        .or_else(|| obj.get("ownerText"))
        .or_else(|| obj.get("longBylineText"));
    let channel = owner_obj.and_then(Json::yt_text).unwrap_or_default();
    let channel_url = owner_obj.and_then(extract_channel_url);
    let views = obj
        .get("shortViewCountText")
        .and_then(Json::yt_text)
        .or_else(|| obj.get("viewCountText").and_then(Json::yt_text))
        .unwrap_or_default();
    let duration = obj
        .get("lengthText")
        .and_then(Json::yt_text)
        .unwrap_or_default();
    let published = obj
        .get("publishedTimeText")
        .and_then(Json::yt_text)
        .unwrap_or_default();
    Some(YtVideo { id: id.to_string(), title, channel, channel_url, views, duration, published })
}

fn parse_lockup_view_model(obj: &Json) -> Option<YtVideo> {
    let id = obj.get("contentId").and_then(Json::as_str)?;
    if !is_valid_video_id(id) {
        return None;
    }
    let meta = obj.get("metadata")?.get("lockupMetadataViewModel")?;
    let title = meta.get("title").and_then(Json::yt_text)?;
    let mut parts: Vec<String> = Vec::new();
    if let Some(rows) = meta
        .get("metadata")
        .and_then(|m| m.get("contentMetadataViewModel"))
        .and_then(|c| c.get("metadataRows"))
        .and_then(Json::as_arr)
    {
        for row in rows {
            if let Some(mp) = row.get("metadataParts").and_then(Json::as_arr) {
                for p in mp {
                    if let Some(t) = p.get("text").and_then(Json::yt_text) {
                        parts.push(t);
                    }
                }
            }
        }
    }
    let channel = parts.first().cloned().unwrap_or_default();
    let views = parts.get(1).cloned().unwrap_or_default();
    let published = parts.get(2).cloned().unwrap_or_default();
    Some(YtVideo { id: id.to_string(), title, channel, channel_url: None, views, duration: String::new(), published })
}

fn collect_videos_and_channel(root: &Json) -> (Vec<YtVideo>, Option<YtChannelMeta>) {
    let mut videos = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut channel: Option<YtChannelMeta> = None;

    let mut stack: Vec<&Json> = vec![root];
    while let Some(node) = stack.pop() {
        if videos.len() >= MAX_VIDEOS && channel.is_some() {
            break;
        }
        match node {
            Json::Obj(pairs) => {
                for (k, v) in pairs {
                    match k.as_str() {
                        "videoRenderer"
                        | "videoWithContextRenderer"
                        | "compactVideoRenderer"
                        | "gridVideoRenderer"
                        | "playlistVideoRenderer"
                        | "endScreenVideoRenderer" => {
                            if videos.len() < MAX_VIDEOS
                                && let Some(vid) = parse_video_renderer(v)
                                && seen.insert(vid.id.clone())
                            {
                                videos.push(vid);
                            }
                        }
                        "lockupViewModel" => {
                            if videos.len() < MAX_VIDEOS
                                && let Some(vid) = parse_lockup_view_model(v)
                                && seen.insert(vid.id.clone())
                            {
                                videos.push(vid);
                            }
                        }
                        "channelMetadataRenderer" if channel.is_none() => {
                            if let Some(title) = v.get("title").and_then(Json::as_str) {
                                let description = v.get("description").and_then(Json::as_str).unwrap_or("").to_string();
                                channel = Some(YtChannelMeta { title: title.to_string(), description });
                            }
                        }
                        _ => stack.push(v),
                    }
                }
            }
            Json::Arr(items) => {
                for item in items.iter().rev() {
                    stack.push(item);
                }
            }
            _ => {}
        }
    }
    (videos, channel)
}

fn extract_watch_details(player: &Json) -> Option<YtWatchDetails> {
    let vd = player.get("videoDetails")?;
    let id = vd.get("videoId").and_then(Json::as_str)?.to_string();
    if !is_valid_video_id(&id) {
        return None;
    }
    let title = vd.get("title").and_then(Json::as_str).unwrap_or("YouTube Video").to_string();
    let author = vd.get("author").and_then(Json::as_str).unwrap_or("").to_string();
    let channel_id = vd.get("channelId").and_then(Json::as_str).unwrap_or("").to_string();
    let views = vd.get("viewCount").and_then(Json::as_str).map(format_view_count).unwrap_or_default();
    let duration = vd
        .get("lengthSeconds")
        .and_then(Json::as_str)
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&s| s > 0)
        .map(format_duration_secs)
        .unwrap_or_default();
    let description = vd.get("shortDescription").and_then(Json::as_str).unwrap_or("").to_string();
    Some(YtWatchDetails { id, title, author, channel_id, views, duration, description })
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if b[i] == b'%' && i + 2 < b.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(b[i + 1]), hex_nibble(b[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(path: &str, key: &str) -> Option<String> {
    let (_, q) = path.split_once('?')?;
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

const YT_CSS: &str = r#"
body { margin: 0; padding: 0; background: #ffffff; color: #111114; font-size: 15px; line-height: 1.35; }
.yt-bar { background: #18181b; color: #ffffff; padding: 10px 12px; display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.yt-logo { color: #ffffff; text-decoration: none; font-weight: bold; font-size: 17px; display: flex; align-items: center; gap: 8px; }
.yt-badge { display: inline-block; background: #dc2626; color: #ffffff; padding: 2px 7px; border-radius: 5px; font-size: 13px; font-weight: bold; }
.yt-sub { color: #a1a1aa; font-size: 12px; }
.yt-search { padding: 10px 12px; background: #f4f4f6; border-bottom: 1px solid #e4e4e7; }
.yt-search form { display: flex; gap: 6px; align-items: center; }
.yt-search input[type="search"] { flex: 1; padding: 6px 10px; border-radius: 8px; border: 1px solid #d4d4d8; background: #ffffff; color: #111114; }
.yt-search button { padding: 6px 12px; border-radius: 8px; background: #dc2626; color: #ffffff; border: 0; font-weight: bold; }
.yt-wrap { padding: 10px 12px 24px 12px; }
.yt-topics { display: flex; flex-wrap: wrap; gap: 8px; margin: 10px 0 14px 0; }
.yt-chip { display: inline-block; padding: 6px 12px; background: #f1f1f4; color: #18181b; text-decoration: none; border-radius: 14px; font-size: 13px; font-weight: bold; }
.yt-card { margin-bottom: 16px; padding-bottom: 14px; border-bottom: 1px solid #e8e8ec; }
.yt-thumb { display: block; border-radius: 8px; margin-bottom: 8px; }
.yt-title { display: block; color: #111114; text-decoration: none; font-weight: bold; font-size: 15px; margin-bottom: 4px; }
.yt-meta { color: #52525b; font-size: 13px; }
.yt-meta a { color: #3f3f46; text-decoration: none; font-weight: bold; }
.yt-dur { display: inline-block; background: #18181b; color: #ffffff; padding: 1px 6px; border-radius: 4px; font-size: 11px; font-weight: bold; margin-right: 6px; }
.yt-h1 { font-size: 18px; font-weight: bold; margin: 10px 0 6px 0; color: #111114; }
.yt-h2 { font-size: 15px; font-weight: bold; margin: 16px 0 10px 0; color: #27272a; border-bottom: 1px solid #e4e4e7; padding-bottom: 4px; }
.yt-play-btn { display: block; text-align: center; background: #dc2626; color: #ffffff; text-decoration: none; font-weight: bold; font-size: 16px; padding: 12px 16px; border-radius: 10px; margin: 10px 0 12px 0; }
.yt-desc { background: #f7f7f9; padding: 10px; border-radius: 8px; font-size: 13px; color: #27272a; margin: 10px 0; }
.yt-desc p { margin: 0 0 8px 0; }
"#;

fn push_yt_chrome(out: &mut String, page_title: &str, query: &str) {
    out.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><title>");
    out.push_str(&escape_html(page_title));
    out.push_str("</title><style>");
    out.push_str(YT_CSS);
    out.push_str("</style></head><body>");
    out.push_str("<div class=\"yt-bar\"><a class=\"yt-logo\" href=\"https://www.youtube.com/\"><span class=\"yt-badge\">YT</span> YouTube</a><span class=\"yt-sub\">Lite View</span></div>");
    out.push_str("<div class=\"yt-search\"><form action=\"https://www.youtube.com/results\" method=\"get\"><input type=\"search\" name=\"search_query\" placeholder=\"Search YouTube\" value=\"");
    out.push_str(&escape_html(query));
    out.push_str("\"><button type=\"submit\">Search</button></form></div><div class=\"yt-wrap\">");
}

fn push_video_card(out: &mut String, v: &YtVideo) {
    let href = format!("https://www.youtube.com/watch?v={}", v.id);
    let thumb = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", v.id);
    out.push_str("<div class=\"yt-card\"><a class=\"yt-thumb\" href=\"");
    out.push_str(&href);
    out.push_str("\"><img src=\"");
    out.push_str(&thumb);
    out.push_str("\" width=\"336\" height=\"189\" alt=\"");
    out.push_str(&escape_html(&v.title));
    out.push_str("\"></a><a class=\"yt-title\" href=\"");
    out.push_str(&href);
    out.push_str("\">");
    out.push_str(&escape_html(&v.title));
    out.push_str("</a><div class=\"yt-meta\">");
    if !v.duration.is_empty() {
        out.push_str("<span class=\"yt-dur\">");
        out.push_str(&escape_html(&v.duration));
        out.push_str("</span>");
    }
    if !v.channel.is_empty() {
        if let Some(cu) = &v.channel_url {
            out.push_str("<a href=\"");
            out.push_str(&escape_html(cu));
            out.push_str("\">");
            out.push_str(&escape_html(&v.channel));
            out.push_str("</a>");
        } else {
            out.push_str(&escape_html(&v.channel));
        }
    }
    let mut extras = Vec::new();
    if !v.views.is_empty() {
        extras.push(v.views.as_str());
    }
    if !v.published.is_empty() {
        extras.push(v.published.as_str());
    }
    if !extras.is_empty() {
        if !v.channel.is_empty() {
            out.push_str(" · ");
        }
        out.push_str(&escape_html(&extras.join(" · ")));
    }
    out.push_str("</div></div>");
}

fn push_topic_pills(out: &mut String) {
    const TOPICS: &[(&str, &str)] = &[
        ("Trending Music", "https://www.youtube.com/channel/UC-9-kyTW8ZkZNDHQJ6FgpwQ"),
        ("Gaming", "https://www.youtube.com/results?search_query=gaming+highlights"),
        ("Tech", "https://www.youtube.com/results?search_query=technology+news"),
        ("Science", "https://www.youtube.com/results?search_query=veritasium+science"),
        ("News", "https://www.youtube.com/results?search_query=world+news+today"),
        ("Ladybird", "https://www.youtube.com/results?search_query=ladybird+browser"),
    ];
    out.push_str("<div class=\"yt-topics\">");
    for &(label, href) in TOPICS {
        out.push_str("<a class=\"yt-chip\" href=\"");
        out.push_str(href);
        out.push_str("\">");
        out.push_str(label);
        out.push_str("</a>");
    }
    out.push_str("</div>");
}

/// Hydrate YouTube (`www.youtube.com`, `m.youtube.com`, `youtube.com`, `youtu.be`)
/// from embedded `ytInitialData` / `ytInitialPlayerResponse` JSON into clean,
/// fast 360px mobile HTML.
pub fn try_hydrate_youtube(url: &Url, html: &str) -> Option<String> {
    if !is_youtube_host(url.host()) {
        return None;
    }
    let path_only = url.path.split('?').next().unwrap_or("/");
    let search_query = query_param(&url.path, "search_query").unwrap_or_default();

    let watch_id_from_url = if url.host().eq_ignore_ascii_case("youtu.be") {
        let id = path_only.trim_start_matches('/');
        is_valid_video_id(id).then(|| id.to_string())
    } else if path_only.starts_with("/watch") {
        query_param(&url.path, "v").filter(|id| is_valid_video_id(id))
    } else if let Some(rest) = path_only.strip_prefix("/shorts/") {
        let id = rest.split('/').next().unwrap_or("");
        is_valid_video_id(id).then(|| id.to_string())
    } else {
        None
    };

    let initial_data = extract_js_json(html, "ytInitialData");
    let player_resp = extract_js_json(html, "ytInitialPlayerResponse");

    let (videos, channel_meta) = initial_data
        .as_ref()
        .map(collect_videos_and_channel)
        .unwrap_or_else(|| (Vec::new(), None));
    let watch_details = player_resp.as_ref().and_then(extract_watch_details);

    let mut out = String::with_capacity(8192);

    // 1. Watch / Shorts page
    if let Some(wd) = watch_details {
        push_yt_chrome(&mut out, &format!("{} - YouTube", wd.title), "");
        let thumb = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", wd.id);
        let play_href = format!("https://www.youtube.com/watch?v={}&amp;lb_play=1", wd.id);
        out.push_str("<a class=\"yt-thumb\" href=\"");
        out.push_str(&play_href);
        out.push_str("\"><img src=\"");
        out.push_str(&thumb);
        out.push_str("\" width=\"336\" height=\"189\" alt=\"");
        out.push_str(&escape_html(&wd.title));
        out.push_str("\"></a>");
        out.push_str("<a class=\"yt-play-btn\" href=\"");
        out.push_str(&play_href);
        out.push_str("\">Play Video (360p)</a>");
        out.push_str("<h1 class=\"yt-h1\">");
        out.push_str(&escape_html(&wd.title));
        out.push_str("</h1><div class=\"yt-meta\">");
        if !wd.duration.is_empty() {
            out.push_str("<span class=\"yt-dur\">");
            out.push_str(&escape_html(&wd.duration));
            out.push_str("</span>");
        }
        if !wd.author.is_empty() {
            if !wd.channel_id.is_empty() {
                out.push_str("<a href=\"https://www.youtube.com/channel/");
                out.push_str(&escape_html(&wd.channel_id));
                out.push_str("/videos\">");
                out.push_str(&escape_html(&wd.author));
                out.push_str("</a>");
            } else {
                out.push_str(&escape_html(&wd.author));
            }
        }
        if !wd.views.is_empty() {
            if !wd.author.is_empty() {
                out.push_str(" · ");
            }
            out.push_str(&escape_html(&wd.views));
        }
        out.push_str("</div>");
        if !wd.description.trim().is_empty() {
            out.push_str("<div class=\"yt-desc\">");
            let mut chars = 0usize;
            for line in wd.description.lines() {
                let l = line.trim();
                if l.is_empty() {
                    continue;
                }
                if chars > 2400 {
                    out.push_str("<p>…</p>");
                    break;
                }
                out.push_str("<p>");
                out.push_str(&escape_html(l));
                out.push_str("</p>");
                chars += l.len();
            }
            out.push_str("</div>");
        }
        let related: Vec<&YtVideo> = videos.iter().filter(|v| v.id != wd.id).collect();
        if !related.is_empty() {
            out.push_str("<h2 class=\"yt-h2\">Up Next</h2>");
            for v in related {
                push_video_card(&mut out, v);
            }
        }
        out.push_str("</div></body></html>");
        return Some(out);
    } else if let Some(vid) = watch_id_from_url {
        // Minimal watch fallback when player JSON wasn't present
        push_yt_chrome(&mut out, "YouTube Video", "");
        let thumb = format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg");
        let play_href = format!("https://www.youtube.com/watch?v={vid}&amp;lb_play=1");
        out.push_str("<a class=\"yt-thumb\" href=\"");
        out.push_str(&play_href);
        out.push_str("\"><img src=\"");
        out.push_str(&thumb);
        out.push_str("\" width=\"336\" height=\"189\" alt=\"YouTube Video\"></a>");
        out.push_str("<a class=\"yt-play-btn\" href=\"");
        out.push_str(&play_href);
        out.push_str("\">Play Video (360p)</a>");
        if !videos.is_empty() {
            out.push_str("<h2 class=\"yt-h2\">Up Next</h2>");
            for v in &videos {
                push_video_card(&mut out, v);
            }
        }
        out.push_str("</div></body></html>");
        return Some(out);
    }

    // 2. Search results page
    if path_only.starts_with("/results") {
        let title = if search_query.is_empty() {
            "Search - YouTube".into()
        } else {
            format!("{search_query} - YouTube")
        };
        push_yt_chrome(&mut out, &title, &search_query);
        if !search_query.is_empty() {
            out.push_str("<h1 class=\"yt-h1\">Results for “");
            out.push_str(&escape_html(&search_query));
            out.push_str("”</h1>");
        }
        if videos.is_empty() {
            out.push_str("<p class=\"yt-meta\">No videos found for this query. Try another search above.</p>");
            push_topic_pills(&mut out);
        } else {
            for v in &videos {
                push_video_card(&mut out, v);
            }
        }
        out.push_str("</div></body></html>");
        return Some(out);
    }

    // 3. Channel page (`/@handle`, `/channel/...`, `/c/...`, `/user/...`)
    if path_only.starts_with("/@")
        || path_only.starts_with("/channel/")
        || path_only.starts_with("/c/")
        || path_only.starts_with("/user/")
    {
        let chan_title = channel_meta
            .as_ref()
            .map(|c| c.title.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| path_only.trim_start_matches('/').split('/').next().unwrap_or("Channel"));
        push_yt_chrome(&mut out, &format!("{chan_title} - YouTube"), "");
        out.push_str("<h1 class=\"yt-h1\">");
        out.push_str(&escape_html(chan_title));
        out.push_str("</h1>");
        if let Some(meta) = &channel_meta
            && !meta.description.trim().is_empty()
        {
            let desc: String = meta.description.chars().take(240).collect();
            out.push_str("<p class=\"yt-meta\">");
            out.push_str(&escape_html(desc.trim()));
            out.push_str("</p>");
        }
        out.push_str("<h2 class=\"yt-h2\">Videos</h2>");
        if videos.is_empty() {
            out.push_str("<p class=\"yt-meta\">No channel videos embedded in this page. Try searching by channel name above.</p>");
            push_topic_pills(&mut out);
        } else {
            for v in &videos {
                push_video_card(&mut out, v);
            }
        }
        out.push_str("</div></body></html>");
        return Some(out);
    }

    // 4. Home page `/` (and any other YouTube shell)
    push_yt_chrome(&mut out, "YouTube", "");
    out.push_str("<h1 class=\"yt-h1\">Explore YouTube</h1>");
    out.push_str("<p class=\"yt-meta\">Search videos or browse a topic below.</p>");
    push_topic_pills(&mut out);
    if !videos.is_empty() {
        out.push_str("<h2 class=\"yt-h2\">Featured</h2>");
        for v in &videos {
            push_video_card(&mut out, v);
        }
    }
    out.push_str("</div></body></html>");
    Some(out)
}

// ---------------------------------------------------------------------------
// Generic JS-only SPA Fallback Hydrator
// ---------------------------------------------------------------------------

fn count_visible_text_links_scripts(doc: &Document) -> (usize, usize, usize) {
    let mut text_chars = 0usize;
    let mut links = 0usize;
    let mut scripts = 0usize;
    let mut stack = vec![DOCUMENT];
    while let Some(n) = stack.pop() {
        match &doc.node(n).kind {
            Kind::Text(t) => {
                text_chars += t.split_whitespace().map(str::len).sum::<usize>();
            }
            Kind::Element { name, .. } => {
                if name == "script" {
                    scripts += 1;
                    continue;
                }
                if matches!(name.as_str(), "head" | "style" | "noscript" | "template" | "svg" | "title") {
                    continue;
                }
                if name == "a" && doc.attribute(n, "href").is_some() {
                    links += 1;
                }
                for &c in doc.node(n).children.iter().rev() {
                    stack.push(c);
                }
            }
            _ => {
                for &c in doc.node(n).children.iter().rev() {
                    stack.push(c);
                }
            }
        }
    }
    (text_chars, links, scripts)
}

fn is_google_search(url: &Url) -> bool {
    let h = url.host().to_ascii_lowercase();
    (h == "google.com" || h == "www.google.com" || h.ends_with(".google.com"))
        && (url.path.starts_with("/search") || url.path == "/" || url.path.starts_with("/?"))
}

fn extract_json_ld_fields(doc: &Document) -> (Option<String>, Option<String>, Option<String>, Option<String>, Option<String>) {
    let mut headline = None;
    let mut description = None;
    let mut body = None;
    let mut image = None;
    let mut author = None;

    for idx in 1..=doc.nodes.len() {
        if doc.name(idx) == "script"
            && doc.attribute(idx, "type").is_some_and(|t| t.to_ascii_lowercase().contains("ld+json"))
        {
            let raw = doc.text(idx);
            let Some(json) = parse_json_prefix(raw.trim()) else {
                continue;
            };
            let mut stack = vec![&json];
            while let Some(node) = stack.pop() {
                match node {
                    Json::Obj(_) => {
                        if headline.is_none() {
                            headline = node
                                .get("headline")
                                .or_else(|| node.get("name"))
                                .and_then(Json::as_str)
                                .map(str::to_string);
                        }
                        if description.is_none() {
                            description = node.get("description").and_then(Json::as_str).map(str::to_string);
                        }
                        if body.is_none() {
                            body = node.get("articleBody").and_then(Json::as_str).map(str::to_string);
                        }
                        if image.is_none() {
                            image = node.get("image").and_then(|im| {
                                im.as_str()
                                    .map(str::to_string)
                                    .or_else(|| im.get("url").and_then(Json::as_str).map(str::to_string))
                                    .or_else(|| im.as_arr().and_then(|a| a.first()).and_then(Json::as_str).map(str::to_string))
                            });
                        }
                        if author.is_none() {
                            author = node.get("author").and_then(|au| {
                                au.as_str()
                                    .map(str::to_string)
                                    .or_else(|| au.get("name").and_then(Json::as_str).map(str::to_string))
                                    .or_else(|| au.as_arr().and_then(|a| a.first()).and_then(|x| x.get("name")).and_then(Json::as_str).map(str::to_string))
                            });
                        }
                        if let Some(graph) = node.get("@graph") {
                            stack.push(graph);
                        }
                    }
                    Json::Arr(items) => {
                        for it in items {
                            stack.push(it);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    (headline, description, body, image, author)
}

/// For non-YouTube pages whose parsed DOM is an empty JS-only shell, synthesize
/// a clean readable fallback from `<noscript>`, OpenGraph/meta tags, JSON-LD,
/// or a Google -> DuckDuckGo Lite search bridge.
pub fn try_hydrate_spa_fallback(url: &Url, _html: &str, doc: &Document) -> Option<String> {
    let (vis_chars, links, scripts) = count_visible_text_links_scripts(doc);
    let google = is_google_search(url);

    // Only activate when the DOM is truly an empty JS shell (or Google's JS search shell).
    if !google && !(scripts > 0 && vis_chars < 120 && links <= 3) {
        return None;
    }
    if google && vis_chars >= 600 && links >= 10 {
        return None;
    }

    if google {
        let q = query_param(&url.path, "q").unwrap_or_default();
        let ddg_url = if q.is_empty() {
            "https://lite.duckduckgo.com/lite/".to_string()
        } else {
            format!("https://lite.duckduckgo.com/lite/?q={}", crate::url::form_encode(&[("q".to_string(), q.clone())]).trim_start_matches("q="))
        };
        let mut out = String::from("<!doctype html><html><head><meta charset=\"utf-8\"><title>");
        out.push_str(&escape_html(if q.is_empty() { "Search" } else { &q }));
        out.push_str(" - Search</title><style>body{margin:0;padding:14px;background:#fff;color:#111;font-size:15px}h1{font-size:20px;margin:0 0 8px}p{color:#555;font-size:14px}form{display:flex;gap:8px;margin:12px 0}input{flex:1;padding:8px 10px;border:1px solid #ccc;border-radius:8px}button,.btn{display:inline-block;padding:10px 16px;background:#1a55c4;color:#fff;text-decoration:none;border-radius:8px;font-weight:bold;border:0}.pill{display:inline-block;background:#eef2ff;color:#1e40af;padding:3px 8px;border-radius:10px;font-size:12px;margin-bottom:10px}</style></head><body>");
        out.push_str("<div class=\"pill\">JavaScript-light view</div>");
        out.push_str("<h1>Web Search</h1>");
        out.push_str("<p>Google Search requires JavaScript. Search directly with DuckDuckGo Lite instead:</p>");
        out.push_str("<form action=\"https://lite.duckduckgo.com/lite/\" method=\"get\"><input type=\"search\" name=\"q\" placeholder=\"Search the web\" value=\"");
        out.push_str(&escape_html(&q));
        out.push_str("\"><button type=\"submit\">Search</button></form>");
        if !q.is_empty() {
            out.push_str("<p><a class=\"btn\" href=\"");
            out.push_str(&escape_html(&ddg_url));
            out.push_str("\">Search “");
            out.push_str(&escape_html(&q));
            out.push_str("” on DuckDuckGo Lite</a></p>");
        }
        out.push_str("</body></html>");
        return Some(out);
    }

    // Collect meta tags (og:*, twitter:*, description).
    let mut og_title: Option<String> = None;
    let mut og_desc: Option<String> = None;
    let mut og_image: Option<String> = None;
    let mut og_site: Option<String> = None;
    for idx in 1..=doc.nodes.len() {
        if doc.name(idx) == "meta" {
            let key = doc.attribute(idx, "property").or_else(|| doc.attribute(idx, "name")).unwrap_or("").to_ascii_lowercase();
            let Some(val) = doc.attribute(idx, "content").map(str::trim).filter(|v| !v.is_empty()) else {
                continue;
            };
            match key.as_str() {
                "og:title" | "twitter:title" if og_title.is_none() => og_title = Some(val.to_string()),
                "og:description" | "description" | "twitter:description" if og_desc.is_none() => og_desc = Some(val.to_string()),
                "og:image" | "twitter:image" if og_image.is_none() => og_image = Some(val.to_string()),
                "og:site_name" if og_site.is_none() => og_site = Some(val.to_string()),
                _ => {}
            }
        }
    }

    let (ld_title, ld_desc, ld_body, ld_image, ld_author) = extract_json_ld_fields(doc);

    // Collect meaningful <noscript> text (skipping "enable JavaScript" boilerplate).
    let mut noscript_paras: Vec<String> = Vec::new();
    for idx in 1..=doc.nodes.len() {
        if doc.name(idx) == "noscript" {
            let txt = doc.text(idx).split_whitespace().collect::<Vec<_>>().join(" ");
            let lower = txt.to_ascii_lowercase();
            if txt.len() >= 20
                && !lower.contains("enable javascript")
                && !lower.contains("javascript is disabled")
                && !lower.contains("turn on javascript")
            {
                noscript_paras.push(txt);
            }
        }
    }

    let title = ld_title
        .or(og_title)
        .or_else(|| {
            let t = doc.title();
            (!t.is_empty()).then_some(t)
        })
        .unwrap_or_else(|| url.host().to_string());
    let desc = og_desc.or(ld_desc);
    let image = og_image.or(ld_image);

    // Only replace the page if we actually extracted richer content than the empty shell.
    if desc.is_none() && ld_body.is_none() && image.is_none() && noscript_paras.is_empty() {
        return None;
    }

    let mut out = String::with_capacity(2048);
    out.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><title>");
    out.push_str(&escape_html(&title));
    out.push_str("</title><style>body{margin:0;padding:14px;background:#fff;color:#141418;font-size:15px;line-height:1.45}.pill{display:inline-block;background:#f1f1f5;color:#52525b;padding:3px 9px;border-radius:10px;font-size:12px;margin-bottom:10px}h1{font-size:21px;margin:4px 0 8px}.meta{color:#63636e;font-size:13px;margin-bottom:12px}img{border-radius:8px;margin:8px 0 12px}p{margin:0 0 12px}</style></head><body>");
    out.push_str("<div class=\"pill\">JavaScript-light view</div>");
    out.push_str("<h1>");
    out.push_str(&escape_html(&title));
    out.push_str("</h1>");
    if og_site.is_some() || ld_author.is_some() {
        let meta_line: Vec<&str> = [og_site.as_deref(), ld_author.as_deref()].into_iter().flatten().collect();
        out.push_str("<div class=\"meta\">");
        out.push_str(&escape_html(&meta_line.join(" · ")));
        out.push_str("</div>");
    }
    if let Some(src) = image
        && (src.starts_with("http://") || src.starts_with("https://") || src.starts_with('/'))
    {
        out.push_str("<img src=\"");
        out.push_str(&escape_html(&src));
        out.push_str("\" width=\"332\" height=\"186\" alt=\"");
        out.push_str(&escape_html(&title));
        out.push_str("\">");
    }
    if let Some(d) = desc {
        out.push_str("<p>");
        out.push_str(&escape_html(&d));
        out.push_str("</p>");
    }
    if let Some(b) = ld_body {
        for para in b.split('\n').filter(|l| !l.trim().is_empty()).take(30) {
            out.push_str("<p>");
            out.push_str(&escape_html(para.trim()));
            out.push_str("</p>");
        }
    }
    for ns in noscript_paras.iter().take(6) {
        out.push_str("<p>");
        out.push_str(&escape_html(ns));
        out.push_str("</p>");
    }
    out.push_str("</body></html>");
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hydrates_youtube_search_from_hex_escaped_mobile_payload() {
        // Simulates m.youtube.com's `\x7b\x22...\x7d` single-quoted ytInitialData string.
        let json = r#"{"contents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[{"videoWithContextRenderer":{"videoId":"aJELcmyV__0","headline":{"runs":[{"text":"First Look At Ladybird Browser"}]},"shortBylineText":{"runs":[{"text":"DistroTube","navigationEndpoint":{"browseEndpoint":{"canonicalBaseUrl":"/@DistroTube"}}}]},"shortViewCountText":{"runs":[{"text":"54K views"}]},"lengthText":{"runs":[{"text":"14:03"}]},"publishedTimeText":{"runs":[{"text":"3 days ago"}]}}}]}}]}}}"#;
        let mut escaped = String::new();
        for b in json.bytes() {
            match b {
                b'{' | b'}' | b'"' | b'[' | b']' => escaped.push_str(&format!("\\x{b:02x}")),
                b'\\' => escaped.push_str("\\\\"),
                b'\'' => escaped.push_str("\\'"),
                _ => escaped.push(b as char),
            }
        }
        let html = format!("<html><body><script>var ytInitialData = '{escaped}';</script></body></html>");
        let url = Url::parse("https://m.youtube.com/results?search_query=ladybird+browser").unwrap();
        let out = try_hydrate_youtube(&url, &html).expect("hydrated");
        assert!(out.contains("First Look At Ladybird Browser"));
        assert!(out.contains("https://www.youtube.com/watch?v=aJELcmyV__0"));
        assert!(out.contains("https://i.ytimg.com/vi/aJELcmyV__0/hqdefault.jpg"));
        assert!(out.contains("DistroTube"));
        assert!(out.contains("54K views"));
        assert!(out.contains("14:03"));
        assert!(out.contains("value=\"ladybird browser\""));
    }

    #[test]
    fn hydrates_youtube_watch_skipping_initial_null_player_response() {
        let html = r#"<html><body>
        <script>var ytInitialPlayerResponse = null;</script>
        <script>var ytInitialPlayerResponse = {"videoDetails":{"videoId":"dQw4w9WgXcQ","title":"Never Gonna Give You Up","author":"Rick Astley","channelId":"UCuAXFkgsw1L7xaCfnd5JJOw","lengthSeconds":"213","viewCount":"1845091922","shortDescription":"Official music video.\nSecond line."}};</script>
        <script>var ytInitialData = {"contents":{"related":[{"compactVideoRenderer":{"videoId":"abc123XYZ99","title":{"simpleText":"Related Track"},"shortBylineText":{"simpleText":"80s Hits"},"lengthText":{"simpleText":"4:05"}}}]}};</script>
        </body></html>"#;
        let url = Url::parse("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        let out = try_hydrate_youtube(&url, html).expect("hydrated watch");
        assert!(out.contains("Never Gonna Give You Up"));
        assert!(out.contains("Rick Astley"));
        assert!(out.contains("3:33"));
        assert!(out.contains("1.8B views"));
        assert!(out.contains("Official music video."));
        assert!(out.contains("Play Video (360p)"));
        assert!(out.contains("lb_play=1"));
        assert!(out.contains("Up Next"));
        assert!(out.contains("Related Track"));
        assert!(out.contains("https://i.ytimg.com/vi/abc123XYZ99/hqdefault.jpg"));
    }

    #[test]
    fn hydrates_youtube_home_and_channel() {
        let home_url = Url::parse("https://www.youtube.com/").unwrap();
        let home = try_hydrate_youtube(&home_url, "<html><body><div id='skeleton'></div></body></html>").expect("home");
        assert!(home.contains("Search YouTube"));
        assert!(home.contains("Trending Music"));
        assert!(home.contains("action=\"https://www.youtube.com/results\""));

        let chan_url = Url::parse("https://www.youtube.com/@Veritasium/videos").unwrap();
        let chan_html = r#"<script>var ytInitialData = {"metadata":{"channelMetadataRenderer":{"title":"Veritasium","description":"An element of truth"}},"tabs":[{"compactVideoRenderer":{"videoId":"A_5xGnBny0k","title":{"runs":[{"text":"Stealth Explained"}]},"lengthText":{"runs":[{"text":"37:28"}]}}}]};</script>"#;
        let chan = try_hydrate_youtube(&chan_url, chan_html).expect("channel");
        assert!(chan.contains("Veritasium"));
        assert!(chan.contains("Stealth Explained"));
    }

    #[test]
    fn hydrates_generic_spa_and_google_search_fallback() {
        let spa_html = r#"<html><head>
            <meta property="og:title" content="Modern SPA Article">
            <meta property="og:description" content="Rich summary extracted without running JS.">
            <meta property="og:image" content="https://example.com/hero.jpg">
            <script type="application/ld+json">{"@type":"NewsArticle","author":{"name":"Jane Doe"},"articleBody":"First paragraph of article.\nSecond paragraph."}</script>
        </head><body><div id="root"></div><script src="/bundle.js"></script></body></html>"#;
        let spa_url = Url::parse("https://spa.example.com/post").unwrap();
        let doc = crate::dom::parse(spa_html);
        let out = try_hydrate_spa_fallback(&spa_url, spa_html, &doc).expect("spa fallback");
        assert!(out.contains("Modern SPA Article"));
        assert!(out.contains("Jane Doe"));
        assert!(out.contains("First paragraph of article."));
        assert!(out.contains("https://example.com/hero.jpg"));

        // Normal static page must NOT be replaced!
        let normal_html = "<html><body><h1>Normal Page</h1><p>This is a normal static page with plenty of real visible content and links so the SPA hydrator must leave it completely untouched.</p><a href='/1'>1</a><a href='/2'>2</a><a href='/3'>3</a><a href='/4'>4</a></body></html>";
        let normal_doc = crate::dom::parse(normal_html);
        assert!(try_hydrate_spa_fallback(&spa_url, normal_html, &normal_doc).is_none());

        // Google Search shell -> DuckDuckGo Lite bridge
        let g_url = Url::parse("https://www.google.com/search?q=violetos").unwrap();
        let g_doc = crate::dom::parse("<html><body><script>window.location='/x'</script></body></html>");
        let g_out = try_hydrate_spa_fallback(&g_url, "", &g_doc).expect("google bridge");
        assert!(g_out.contains("DuckDuckGo Lite"));
        assert!(g_out.contains("violetos"));
    }

    #[test]
    fn malformed_deep_json_never_panics() {
        let deep = format!("{}{}", "{".repeat(500), "}".repeat(500));
        assert!(parse_json_prefix(&deep).is_none());
        let bad = r#"<script>var ytInitialData = '\x7b\x22broken\xZZ';</script>"#;
        let url = Url::parse("https://m.youtube.com/results?search_query=test").unwrap();
        // Should still cleanly produce search UI without panicking.
        assert!(try_hydrate_youtube(&url, bad).is_some());
    }
}
