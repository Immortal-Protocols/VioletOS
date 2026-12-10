//! Zero-dependency atomic two-slot JSON persistence for Ladybird bookmarks and
//! recent history (`/data/ladybird.json.0` / `.1`, matching Notes' persistence).
use std::{fs, io};

pub const BASE_PATH: &str = "/data/ladybird.json";
const MAX_BOOKMARKS: usize = 64;
const MAX_HISTORY: usize = 60;
const MAX_LIVE_HOSTS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    pub added: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub title: String,
    pub url: String,
    pub visited: i64,
}

#[derive(Clone, Debug)]
pub struct Store {
    pub revision: u64,
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub live_hosts: Vec<String>,
    pub glass_url: Option<String>,
}

/// Default pinned sites shown on first start (includes `info.cern.ch` first for
/// instant access & QEMU test compatibility).
pub const DEFAULT_BOOKMARKS: [(&str, &str); 8] = [
    ("First Web Page", "http://info.cern.ch/hypertext/WWW/TheProject.html"),
    ("Example", "https://example.com/"),
    ("Hacker News", "https://news.ycombinator.com/"),
    ("CNN Lite", "https://lite.cnn.com/"),
    ("Lobsters", "https://lobste.rs/"),
    ("Wikipedia", "https://en.m.wikipedia.org/wiki/Ladybird_(web_browser)"),
    ("DuckDuckGo", "https://lite.duckduckgo.com/lite/"),
    ("Ladybird", "https://ladybird.org/"),
];

impl Store {
    pub fn default_seeded() -> Self {
        let now = violet::time::now_utc();
        let bookmarks = DEFAULT_BOOKMARKS
            .iter()
            .enumerate()
            .map(|(i, &(title, url))| Bookmark {
                title: title.to_string(),
                url: url.to_string(),
                added: now - (DEFAULT_BOOKMARKS.len() - i) as i64,
            })
            .collect();
        Self {
            revision: 0,
            bookmarks,
            history: Vec::new(),
            live_hosts: Vec::new(),
            glass_url: None,
        }
    }

    pub fn load(base: &str) -> Self {
        let mut best: Option<Store> = None;
        for slot in 0..2 {
            let path = format!("{base}.{slot}");
            if let Ok(text) = fs::read_to_string(&path)
                && let Some(parsed) = parse_store(&text)
                && best.as_ref().is_none_or(|b| parsed.revision > b.revision)
            {
                best = Some(parsed);
            }
        }
        best.unwrap_or_else(Self::default_seeded)
    }

    pub fn save(&mut self, base: &str) -> io::Result<()> {
        let next = self.revision.saturating_add(1);
        let data = serialize_store(
            next,
            &self.bookmarks,
            &self.history,
            &self.live_hosts,
            self.glass_url.as_deref(),
        );
        let slot = next % 2;
        fs::write(format!("{base}.{slot}"), data)?;
        self.revision = next;
        Ok(())
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    /// Toggle bookmark for `url`. Returns `true` if now bookmarked, `false` if removed.
    pub fn toggle_bookmark(&mut self, title: &str, url: &str) -> bool {
        if let Some(idx) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(idx);
            false
        } else {
            let clean_title = if title.trim().is_empty() { host_label(url) } else { title.trim().to_string() };
            self.bookmarks.push(Bookmark {
                title: clean_title,
                url: url.to_string(),
                added: violet::time::now_utc(),
            });
            if self.bookmarks.len() > MAX_BOOKMARKS {
                self.bookmarks.remove(0);
            }
            true
        }
    }

    pub fn add_bookmark(&mut self, title: &str, url: &str) {
        if !self.is_bookmarked(url) {
            self.toggle_bookmark(title, url);
        }
    }

    pub fn record_visit(&mut self, title: &str, url: &str) {
        if url.is_empty() || url == "about:home" {
            return;
        }
        let clean_title = if title.trim().is_empty() { host_label(url) } else { title.trim().to_string() };
        if let Some(idx) = self.history.iter().position(|h| h.url == url) {
            self.history.remove(idx);
        }
        self.history.insert(0, HistoryEntry {
            title: clean_title,
            url: url.to_string(),
            visited: violet::time::now_utc(),
        });
        if self.history.len() > MAX_HISTORY {
            self.history.truncate(MAX_HISTORY);
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn normalize_host(host: &str) -> String {
        let lower = host.trim().to_ascii_lowercase();
        lower.strip_prefix("www.").unwrap_or(&lower).to_string()
    }

    pub fn is_live_host(&self, host: &str) -> bool {
        let norm = Self::normalize_host(host);
        !norm.is_empty() && self.live_hosts.iter().any(|h| h == &norm)
    }

    pub fn set_live_host(&mut self, host: &str, live: bool) {
        let norm = Self::normalize_host(host);
        if norm.is_empty() {
            return;
        }
        self.live_hosts.retain(|h| h != &norm);
        if live {
            self.live_hosts.push(norm);
            if self.live_hosts.len() > MAX_LIVE_HOSTS {
                self.live_hosts.remove(0);
            }
        }
    }
}

pub fn host_label(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

// ---------------------------------------------------------------- tiny JSON

fn escape_json(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn serialize_store(
    revision: u64,
    bookmarks: &[Bookmark],
    history: &[HistoryEntry],
    live_hosts: &[String],
    glass_url: Option<&str>,
) -> String {
    let mut out = String::with_capacity(512);
    out.push_str("{\"rev\":");
    out.push_str(&revision.to_string());
    out.push_str(",\"bookmarks\":[");
    for (i, b) in bookmarks.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"t\":");
        escape_json(&b.title, &mut out);
        out.push_str(",\"u\":");
        escape_json(&b.url, &mut out);
        out.push_str(",\"a\":");
        out.push_str(&b.added.to_string());
        out.push('}');
    }
    out.push_str("],\"history\":[");
    for (i, h) in history.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"t\":");
        escape_json(&h.title, &mut out);
        out.push_str(",\"u\":");
        escape_json(&h.url, &mut out);
        out.push_str(",\"v\":");
        out.push_str(&h.visited.to_string());
        out.push('}');
    }
    out.push(']');
    if !live_hosts.is_empty() {
        out.push_str(",\"live_hosts\":[");
        for (i, h) in live_hosts.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            escape_json(h, &mut out);
        }
        out.push(']');
    }
    if let Some(u) = glass_url.filter(|s| !s.trim().is_empty()) {
        out.push_str(",\"glass_url\":");
        escape_json(u, &mut out);
    }
    out.push('}');
    out
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self { bytes: s.as_bytes(), pos: 0 }
    }

    fn ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.bytes.get(self.pos).copied()
    }

    fn eat(&mut self, ch: u8) -> bool {
        if self.peek() == Some(ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            // Fast path: bulk-slice unescaped plain bytes (Parser::new takes `&str`, so UTF-8 is already valid!).
            let run_start = self.pos;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'"' || b == b'\\' {
                    break;
                }
                self.pos += 1;
            }
            if self.pos > run_start {
                out.push_str(std::str::from_utf8(&self.bytes[run_start..self.pos]).ok()?);
            }
            if self.pos >= self.bytes.len() {
                return None;
            }
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return None;
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'u' if self.pos + 4 <= self.bytes.len() => {
                            let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4]).ok()?;
                            let code = u32::from_str_radix(hex, 16).ok()?;
                            self.pos += 4;
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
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

    fn int(&mut self) -> Option<i64> {
        self.ws();
        let start = self.pos;
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'-' {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse().ok()
    }

    fn skip_value(&mut self) -> Option<()> {
        match self.peek()? {
            b'"' => {
                self.string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                if self.eat(b'}') {
                    return Some(());
                }
                loop {
                    self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    self.skip_value()?;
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
                    self.skip_value()?;
                    if self.eat(b']') {
                        return Some(());
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                while self.pos < self.bytes.len()
                    && matches!(self.bytes[self.pos], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    self.pos += 1;
                }
                Some(())
            }
            b't' if self.bytes[self.pos..].starts_with(b"true") => {
                self.pos += 4;
                Some(())
            }
            b'f' if self.bytes[self.pos..].starts_with(b"false") => {
                self.pos += 5;
                Some(())
            }
            b'n' if self.bytes[self.pos..].starts_with(b"null") => {
                self.pos += 4;
                Some(())
            }
            _ => None,
        }
    }
}

fn parse_entry(p: &mut Parser) -> Option<(String, String, i64)> {
    if !p.eat(b'{') {
        return None;
    }
    let (mut t, mut u, mut ts) = (String::new(), String::new(), 0i64);
    if !p.eat(b'}') {
        loop {
            let key = p.string()?;
            if !p.eat(b':') {
                return None;
            }
            match key.as_str() {
                "t" => t = p.string()?,
                "u" => u = p.string()?,
                "a" | "v" => ts = p.int()?,
                _ => p.skip_value()?,
            }
            if p.eat(b'}') {
                break;
            }
            if !p.eat(b',') {
                return None;
            }
        }
    }
    if u.is_empty() {
        return None;
    }
    Some((t, u, ts))
}

fn parse_store(text: &str) -> Option<Store> {
    let mut p = Parser::new(text);
    if !p.eat(b'{') {
        return None;
    }
    let mut rev = 0u64;
    let mut bookmarks = Vec::new();
    let mut history = Vec::new();
    let mut live_hosts = Vec::new();
    let mut glass_url: Option<String> = None;
    if !p.eat(b'}') {
        loop {
            let key = p.string()?;
            if !p.eat(b':') {
                return None;
            }
            match key.as_str() {
                "rev" => rev = p.int()?.max(0) as u64,
                "bookmarks" => {
                    if !p.eat(b'[') {
                        return None;
                    }
                    if !p.eat(b']') {
                        loop {
                            let (title, url, added) = parse_entry(&mut p)?;
                            bookmarks.push(Bookmark { title, url, added });
                            if p.eat(b']') {
                                break;
                            }
                            if !p.eat(b',') {
                                return None;
                            }
                        }
                    }
                }
                "history" => {
                    if !p.eat(b'[') {
                        return None;
                    }
                    if !p.eat(b']') {
                        loop {
                            let (title, url, visited) = parse_entry(&mut p)?;
                            history.push(HistoryEntry { title, url, visited });
                            if p.eat(b']') {
                                break;
                            }
                            if !p.eat(b',') {
                                return None;
                            }
                        }
                    }
                }
                "live_hosts" => {
                    if !p.eat(b'[') {
                        return None;
                    }
                    if !p.eat(b']') {
                        loop {
                            let h = p.string()?;
                            let norm = Store::normalize_host(&h);
                            if !norm.is_empty() && live_hosts.len() < MAX_LIVE_HOSTS && !live_hosts.contains(&norm) {
                                live_hosts.push(norm);
                            }
                            if p.eat(b']') {
                                break;
                            }
                            if !p.eat(b',') {
                                return None;
                            }
                        }
                    }
                }
                "glass_url" => {
                    if p.peek() == Some(b'"') {
                        let s = p.string()?;
                        if !s.trim().is_empty() {
                            glass_url = Some(s);
                        }
                    } else {
                        p.skip_value()?;
                    }
                }
                _ => p.skip_value()?,
            }
            if p.eat(b'}') {
                break;
            }
            if !p.eat(b',') {
                return None;
            }
        }
    }
    Some(Store {
        revision: rev,
        bookmarks,
        history,
        live_hosts,
        glass_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_two_slot_persistence() {
        let dir = std::env::temp_dir().join(format!("ladybird-store-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("ladybird.json").to_string_lossy().into_owned();

        let mut store = Store::load(&base);
        assert_eq!(store.bookmarks.len(), DEFAULT_BOOKMARKS.len());
        assert_eq!(store.bookmarks[0].url, "http://info.cern.ch/hypertext/WWW/TheProject.html");

        assert!(store.toggle_bookmark("Rust \"Lang\" \\ Test", "https://www.rust-lang.org/"));
        store.record_visit("Example\nTitle", "https://example.com/");
        store.set_live_host("www.Stripe.com", true);
        store.glass_url = Some("http://127.0.0.1:7842".into());
        store.save(&base).unwrap();
        assert_eq!(store.revision, 1);

        // Corrupt slot 0, slot 1 is still newer and valid.
        fs::write(format!("{base}.0"), "{corrupt").unwrap();
        let loaded = Store::load(&base);
        assert_eq!(loaded.revision, 1);
        assert!(loaded.is_bookmarked("https://www.rust-lang.org/"));
        assert_eq!(loaded.bookmarks.last().unwrap().title, "Rust \"Lang\" \\ Test");
        assert_eq!(loaded.history.len(), 1);
        assert_eq!(loaded.history[0].title, "Example\nTitle");
        assert!(loaded.is_live_host("stripe.com"));
        assert!(loaded.is_live_host("www.stripe.com"));
        assert_eq!(loaded.glass_url.as_deref(), Some("http://127.0.0.1:7842"));

        let _ = fs::remove_dir_all(&dir);
    }
}
