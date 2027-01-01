//! The paired Agent's model: ask the model Violet Agent on the Mac builds
//! apps with (Codex, or the local Inkling) to answer a prompt, read images or
//! fill in structured data. Needs `caps: llm` in manifest.txt and the user's
//! yes (`violet::sys("consent llm")` until it is not `pending`).
//!
//! ```no_run
//! let meal = violet::agent::Ask::new("2 eggs and toast with butter")
//!     .schema(r#"{"type":"object","required":["kcal","protein_g","carbs_g","fat_g"],
//!                 "properties":{"kcal":{"type":"number"},"protein_g":{"type":"number"},
//!                               "carbs_g":{"type":"number"},"fat_g":{"type":"number"}}}"#)
//!     .send()?;
//! let kcal = meal.json.as_ref().and_then(|v| v.get("kcal")).and_then(|v| v.as_f64());
//! # Ok::<(), violet::agent::Error>(())
//! ```
//!
//! `Speak` asks for the app's own lines in Violet's voice instead, with no
//! model involved: the clips arrive one per line.
//!
//! /dev/violet/agent is a connection to the phone's Agent (the runtime tells
//! it which app is asking). Frames both ways are a u32 LE length and bytes:
//! the request's JSON, then each image; answers are JSON (`status`, `delta`
//! or `clip`, then `done` or `error`). docs/agent-protocol.md, "Apps and the model".
//!
//! `Session` holds a live voice conversation on the same connection instead
//! (docs/app-sessions.md; API level 2).
use std::fs::OpenOptions;
use std::io::{Read, Write};

#[path = "session.rs"]
mod session;
pub use session::{Event, Nudge, Phase, Session, SessionConfig, Show, ShowCard, ShowKey, ShowTimer, Surface, Tool, TurnRules, Who, HEARTBEAT, SESSION_API_LEVEL, SESSION_BYTES, SESSION_FRAME, SHOW_CARDS, SHOW_KEYS, SHOW_TEXT};

/// An image for the model: JPEG or PNG bytes, or 8-bit RGB pixels (the
/// Agent scales those down to 768 pixels on the longer side). Keep them
/// small: they travel to the Mac, sometimes through a slow relay.
pub enum Image {
    Jpeg(Vec<u8>),
    Png(Vec<u8>),
    Rgb { width: usize, height: usize, data: Vec<u8> },
}

/// A question for the model.
pub struct Ask {
    pub prompt: String,
    pub system: Option<String>,
    /// A JSON Schema, as JSON text: the answer's `json` then matches it.
    pub schema: Option<String>,
    pub images: Vec<Image>,
    pub max_tokens: Option<u32>,
}

/// The model's answer.
#[derive(Debug, Clone)]
pub struct Answer {
    pub text: String,
    /// With a schema: the JSON value that matched it.
    pub json: Option<Json>,
    /// Which model answered.
    pub model: String,
}

/// Why there is no answer. `code`: unavailable, offline, busy, denied,
/// too_large, invalid, timeout or failed; `cancelled` after `Cancel::cancel`.
#[derive(Debug, Clone)]
pub struct Error {
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Error {}

fn err(code: &str, message: &str) -> Error {
    Error { code: code.into(), message: message.into() }
}

/// Stops a request from another thread: `cancel` shuts its connection, which
/// cancels it on the Agent and frees its place among the app's two (the
/// waiting `send_cancellable` then returns the error `cancelled`). Cancelled
/// before it starts, a request is never sent. Clones share one state.
#[derive(Clone, Default)]
pub struct Cancel(std::sync::Arc<std::sync::Mutex<CancelState>>);

#[derive(Default)]
struct CancelState {
    cancelled: bool,
    /// The connection while a request is on it.
    fd: Option<i32>,
}

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }
    pub fn cancel(&self) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.cancelled = true;
        if let Some(fd) = s.fd {
            // The descriptor stays open (and so cannot be reused) until `run` takes it back under this lock.
            unsafe { libc::shutdown(fd, libc::SHUT_RDWR) };
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).cancelled
    }
    /// Open the connection, send `request`, and `read` the answers, unless cancelled.
    fn run<T>(&self, request: &[u8], read: impl FnOnce(&mut std::fs::File) -> Result<T, Error>) -> Result<T, Error> {
        use std::os::fd::AsRawFd;
        let cancelled = || err("cancelled", "The app cancelled the request.");
        let mut f = open_agent()?;
        {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if s.cancelled {
                return Err(cancelled());
            }
            s.fd = Some(f.as_raw_fd());
        }
        let result = f.write_all(request).map_err(|_| err("offline", "The Agent closed the connection.")).and_then(|_| read(&mut f));
        let was = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            s.fd = None;
            s.cancelled
        };
        drop(f);
        match result {
            Err(_) if was => Err(cancelled()),
            r => r,
        }
    }
}

impl Ask {
    pub fn new(prompt: &str) -> Ask {
        Ask { prompt: prompt.into(), system: None, schema: None, images: Vec::new(), max_tokens: None }
    }
    pub fn system(mut self, s: &str) -> Ask {
        self.system = Some(s.into());
        self
    }
    pub fn schema(mut self, json: &str) -> Ask {
        self.schema = Some(json.into());
        self
    }
    pub fn image(mut self, i: Image) -> Ask {
        self.images.push(i);
        self
    }
    pub fn max_tokens(mut self, n: u32) -> Ask {
        self.max_tokens = Some(n);
        self
    }

    /// The request as it goes on the connection.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if let Some(s) = &self.schema {
            if !matches!(Json::parse(s), Some(Json::Object(_))) {
                return Err(err("invalid", "The schema is not a JSON object."));
            }
        }
        let mut h = format!("{{\"prompt\":{}", quote(&self.prompt));
        if let Some(s) = &self.system {
            h += &format!(",\"system\":{}", quote(s));
        }
        if let Some(s) = &self.schema {
            h += &format!(",\"schema\":{}", s.trim());
        }
        if let Some(n) = self.max_tokens {
            h += &format!(",\"max_tokens\":{n}");
        }
        h += ",\"images\":[";
        for (k, i) in self.images.iter().enumerate() {
            let (kind, w, hgt, data) = match i {
                Image::Jpeg(d) => ("jpeg", 0, 0, d),
                Image::Png(d) => ("png", 0, 0, d),
                Image::Rgb { width, height, data } => {
                    if width * height * 3 != data.len() {
                        return Err(err("invalid", "An RGB image needs width * height * 3 bytes."));
                    }
                    ("rgb", *width, *height, data)
                }
            };
            h += &format!("{}{{\"type\":\"{kind}\",\"width\":{w},\"height\":{hgt},\"bytes\":{}}}", if k > 0 { "," } else { "" }, data.len());
        }
        h += "]}";
        let mut out = frame(h.as_bytes());
        for i in &self.images {
            out.extend(frame(match i {
                Image::Jpeg(d) | Image::Png(d) => d,
                Image::Rgb { data, .. } => data,
            }));
        }
        Ok(out)
    }

    /// Ask, and wait for the answer.
    pub fn send(&self) -> Result<Answer, Error> {
        self.send_with(|_| {})
    }

    /// Ask; `status` hears progress ("Asking Codex…") while it waits.
    pub fn send_with(&self, status: impl FnMut(&str)) -> Result<Answer, Error> {
        self.send_cancellable(status, &Cancel::new())
    }

    /// `send_with` that `cancel` can stop from another thread.
    pub fn send_cancellable(&self, mut status: impl FnMut(&str), cancel: &Cancel) -> Result<Answer, Error> {
        let request = self.encode()?;
        cancel.run(&request, |f| read_answers(f, &mut status))
    }
}

/// The connection to the Agent, or why there is none.
fn open_agent() -> Result<std::fs::File, Error> {
    OpenOptions::new().read(true).write(true).open("/dev/violet/agent").map_err(|e| match e.raw_os_error() {
        Some(libc::EACCES) | Some(libc::EPERM) => err("denied", "This app may not use the Agent's model (manifest 'caps: llm', and the user's yes)."),
        Some(libc::EAGAIN) => err("denied", "The user has not answered yet: ask with consent llm first."),
        _ => err("unavailable", "The Agent is not running."),
    })
}

/// The next JSON frame from the Agent.
fn next_message(r: &mut impl Read) -> Result<Json, Error> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).map_err(|_| err("offline", "The Agent closed the connection."))?;
    let n = u32::from_le_bytes(len) as usize;
    if n > 1 << 20 {
        return Err(err("failed", "The answer is too large."));
    }
    let mut body = vec![0; n];
    r.read_exact(&mut body).map_err(|_| err("offline", "The Agent closed the connection."))?;
    std::str::from_utf8(&body).ok().and_then(Json::parse).ok_or_else(|| err("failed", "The Agent's answer is not JSON."))
}

/// Read answer frames until `done` or `error`.
pub fn read_answers(r: &mut impl Read, status: &mut impl FnMut(&str)) -> Result<Answer, Error> {
    loop {
        let msg = next_message(r)?;
        let field = |k: &str| msg.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        match msg.get("t").and_then(|v| v.as_str()) {
            Some("done") => return Ok(Answer { text: field("text"), json: msg.get("json").cloned(), model: field("model") }),
            Some("error") => return Err(Error { code: field("code"), message: field("message") }),
            Some("status") => status(&field("message")),
            _ => {}
        }
    }
}

fn frame(body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(body);
    out
}

/// A JSON string literal.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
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
    out
}

/// A JSON value (the answers, and a schema answer's `json`).
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(s: &str) -> Option<Json> {
        let mut p = Parser { s: s.as_bytes(), at: 0 };
        let v = p.value()?;
        p.space();
        (p.at == p.s.len()).then_some(v)
    }
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Json::String(s) = self { Some(s) } else { None }
    }
    pub fn as_f64(&self) -> Option<f64> {
        if let Json::Number(n) = self { Some(*n) } else { None }
    }
    pub fn as_bool(&self) -> Option<bool> {
        if let Json::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn as_array(&self) -> Option<&[Json]> {
        if let Json::Array(a) = self { Some(a) } else { None }
    }
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.at).is_some_and(|c| c.is_ascii_whitespace()) {
            self.at += 1;
        }
    }
    fn eat(&mut self, word: &str) -> bool {
        let ok = self.s[self.at..].starts_with(word.as_bytes());
        if ok {
            self.at += word.len();
        }
        ok
    }
    fn value(&mut self) -> Option<Json> {
        self.space();
        match *self.s.get(self.at)? {
            b'n' => self.eat("null").then_some(Json::Null),
            b't' => self.eat("true").then_some(Json::Bool(true)),
            b'f' => self.eat("false").then_some(Json::Bool(false)),
            b'"' => self.string().map(Json::String),
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.eat("]") {
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    if self.eat("]") {
                        return Some(Json::Array(items));
                    }
                    if !self.eat(",") {
                        return None;
                    }
                }
            }
            b'{' => {
                self.at += 1;
                let mut fields = Vec::new();
                self.space();
                if self.eat("}") {
                    return Some(Json::Object(fields));
                }
                loop {
                    self.space();
                    let k = self.string()?;
                    self.space();
                    if !self.eat(":") {
                        return None;
                    }
                    fields.push((k, self.value()?));
                    self.space();
                    if self.eat("}") {
                        return Some(Json::Object(fields));
                    }
                    if !self.eat(",") {
                        return None;
                    }
                }
            }
            _ => {
                let start = self.at;
                while self.s.get(self.at).is_some_and(|c| matches!(c, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.at += 1;
                }
                std::str::from_utf8(&self.s[start..self.at]).ok()?.parse().ok().map(Json::Number)
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        if !self.eat("\"") {
            return None;
        }
        let mut out = String::new();
        loop {
            let c = *self.s.get(self.at)?;
            self.at += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = *self.s.get(self.at)?;
                    self.at += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut code = self.hex4()?;
                            if (0xd800..0xdc00).contains(&code) && self.eat("\\u") {
                                let low = self.hex4()?;
                                code = 0x10000 + ((code - 0xd800) << 10) + (low.checked_sub(0xdc00)?);
                            }
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // The rest of a UTF-8 character as it is.
                    let start = self.at - 1;
                    let len = match c { 0..=0x7f => 1, 0xc0..=0xdf => 2, 0xe0..=0xef => 3, _ => 4 };
                    let end = (start + len).min(self.s.len());
                    out.push_str(std::str::from_utf8(&self.s[start..end]).ok()?);
                    self.at = end;
                }
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(h, 16).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_encode_as_the_agent_reads_them() {
        let a = Ask::new("2 \"eggs\"\n").system("brief").schema(r#" {"type":"object"} "#)
            .image(Image::Rgb { width: 2, height: 1, data: vec![9; 6] }).max_tokens(50);
        let bytes = a.encode().unwrap();
        let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let header = Json::parse(std::str::from_utf8(&bytes[4..4 + n]).unwrap()).unwrap();
        assert_eq!(header.get("prompt").and_then(Json::as_str), Some("2 \"eggs\"\n"));
        assert_eq!(header.get("schema").and_then(|s| s.get("type")).and_then(Json::as_str), Some("object"));
        let image = &header.get("images").and_then(Json::as_array).unwrap()[0];
        assert_eq!(image.get("bytes").and_then(Json::as_f64), Some(6.0));
        assert_eq!(&bytes[4 + n..], &[6, 0, 0, 0, 9, 9, 9, 9, 9, 9]);
        assert_eq!(Ask::new("x").schema("[1]").encode().unwrap_err().code, "invalid");
        assert_eq!(Ask::new("x").image(Image::Rgb { width: 2, height: 2, data: vec![0; 3] }).encode().unwrap_err().code, "invalid");
    }

    #[test]
    fn answers_are_read_to_done_or_error() {
        let wire = |msgs: &[&str]| msgs.iter().flat_map(|m| frame(m.as_bytes())).collect::<Vec<u8>>();
        let mut heard = Vec::new();
        let mut r = std::io::Cursor::new(wire(&[r#"{"t":"status","message":"Asking"}"#, r#"{"t":"done","text":"{}","json":{"kcal":210.5,"tags":["egg","éé"]},"model":"m"}"#]));
        let a = read_answers(&mut r, &mut |s: &str| heard.push(s.to_string())).unwrap();
        assert_eq!(heard, ["Asking"]);
        assert_eq!(a.json.as_ref().and_then(|j| j.get("kcal")).and_then(Json::as_f64), Some(210.5));
        assert_eq!(a.json.as_ref().and_then(|j| j.get("tags")).and_then(Json::as_array).unwrap()[1].as_str(), Some("éé"));
        let mut r = std::io::Cursor::new(wire(&[r#"{"t":"error","code":"busy","message":"later"}"#]));
        assert_eq!(read_answers(&mut r, &mut |_: &str| {}).unwrap_err().code, "busy");
        assert_eq!(read_answers(&mut std::io::Cursor::new(Vec::new()), &mut |_: &str| {}).unwrap_err().code, "offline");
    }

    #[test]
    fn json_parses_and_rejects() {
        assert_eq!(Json::parse(" [1, -2.5e1, true, null, {}] ").unwrap().as_array().unwrap()[1], Json::Number(-25.0));
        assert_eq!(Json::parse("\"\\ud83d\\ude00\"").unwrap().as_str(), Some("😀"));
        for bad in ["", "[1,", "{\"a\" 1}", "tru", "[1] x"] {
            assert!(Json::parse(bad).is_none(), "{bad}");
        }
        assert_eq!(quote("a\"b\\\u{1}"), "\"a\\\"b\\\\\\u0001\"");
    }
}


/// Speech in Violet's voice for an app's own lines (docs/agent-protocol.md,
/// "Apps and the model": `speak`). The Mac renders each line with the voice
/// the user chose for Violet, without the model; the app gets 24 kHz µ-law
/// clips, one per line, in order, and keeps or plays them as it likes.
/// Needs `caps: llm`, like `Ask`.
///
/// ```no_run
/// let lines = vec!["Ten seconds.".to_string(), "Last set. Make it count.".to_string()];
/// let mut clips = Vec::new();
/// violet::agent::Speak::new(lines).send_with(|c| clips.push(c), |_| {})?;
/// # Ok::<(), violet::agent::Error>(())
/// ```
pub struct Speak {
    pub lines: Vec<String>,
}

/// One rendered line.
#[derive(Debug, Clone)]
pub struct Clip {
    /// Its place in `Speak::lines`.
    pub index: usize,
    /// Samples per second (24000).
    pub rate: u32,
    /// G.711 µ-law bytes.
    pub mulaw: Vec<u8>,
}

/// Lines in one `Speak`, at most.
pub const SPEAK_LINES: usize = 48;
/// Characters in one line, at most.
pub const SPEAK_LINE_CHARS: usize = 240;
/// Characters in all the lines of one `Speak`, at most.
pub const SPEAK_CHARS: usize = 6000;

impl Speak {
    /// At most 48 lines of at most 240 characters each.
    pub fn new(lines: Vec<String>) -> Speak {
        Speak { lines }
    }

    /// The request as it goes on the connection: `{"speak":[lines]}`.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.lines.is_empty() {
            return Err(err("invalid", "There are no lines to speak."));
        }
        if self.lines.len() > SPEAK_LINES {
            return Err(err("too_large", "At most 48 lines in one request."));
        }
        let mut total = 0;
        for line in &self.lines {
            let n = line.chars().count();
            if line.trim().is_empty() {
                return Err(err("invalid", "A line is empty."));
            }
            if n > SPEAK_LINE_CHARS {
                return Err(err("too_large", "A line is longer than 240 characters."));
            }
            total += n;
        }
        if total > SPEAK_CHARS {
            return Err(err("too_large", "The lines are longer than 6000 characters in all."));
        }
        let body = self.lines.iter().map(|l| quote(l)).collect::<Vec<_>>().join(",");
        Ok(frame(format!("{{\"speak\":[{body}]}}").as_bytes()))
    }

    /// Render the lines; `clip` is called as each one arrives. Returns how many arrived.
    pub fn send_with(self, clip: impl FnMut(Clip), status: impl FnMut(&str)) -> Result<usize, Error> {
        self.send_cancellable(clip, status, &Cancel::new())
    }

    /// `send_with` that `cancel` can stop from another thread; clips that
    /// arrived before it did were handed to `clip`.
    pub fn send_cancellable(self, mut clip: impl FnMut(Clip), mut status: impl FnMut(&str), cancel: &Cancel) -> Result<usize, Error> {
        let request = self.encode()?;
        let lines = self.lines.len();
        cancel.run(&request, |f| read_clips(f, lines, &mut clip, &mut status))
    }
}

/// Read clip frames until `done` or `error`; `lines` is how many were asked for.
pub fn read_clips(r: &mut impl Read, lines: usize, clip: &mut impl FnMut(Clip), status: &mut impl FnMut(&str)) -> Result<usize, Error> {
    let mut count = 0;
    loop {
        let msg = next_message(r)?;
        let field = |k: &str| msg.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        match msg.get("t").and_then(|v| v.as_str()) {
            Some("clip") => {
                let index = msg.get("i").and_then(Json::as_f64).filter(|i| i.fract() == 0.0 && *i >= 0.0 && (*i as usize) < lines);
                let rate = msg.get("rate").and_then(Json::as_f64).filter(|r| (8000.0..=48000.0).contains(r));
                let mulaw = (field("format") == "mulaw").then(|| base64_decode(&field("data"))).flatten();
                match (index, rate, mulaw) {
                    (Some(i), Some(rate), Some(mulaw)) => {
                        count += 1;
                        clip(Clip { index: i as usize, rate: rate as u32, mulaw });
                    }
                    _ => return Err(err("failed", "The Agent sent a clip that cannot be read.")),
                }
            }
            Some("done") => return Ok(count),
            Some("error") => return Err(Error { code: field("code"), message: field("message") }),
            Some("status") => status(&field("message")),
            _ => {}
        }
    }
}

/// Standard base64 with padding; None if it is not.
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.len() % 4 != 0 {
        return None;
    }
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for (k, quad) in b.chunks(4).enumerate() {
        let last = k + 1 == b.len() / 4;
        let pad = quad.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for &c in &quad[..4 - pad] {
            n = n << 6 | u32::from(value(c)?);
        }
        n <<= 6 * pad as u32;
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod speak_tests {
    use super::*;

    fn wire(msgs: &[&str]) -> std::io::Cursor<Vec<u8>> {
        std::io::Cursor::new(msgs.iter().flat_map(|m| frame(m.as_bytes())).collect())
    }

    #[test]
    fn lines_are_checked_and_encoded() {
        let bytes = Speak::new(vec!["Ten \"seconds\".".into(), "Go!".into()]).encode().unwrap();
        let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(n + 4, bytes.len());
        let v = Json::parse(std::str::from_utf8(&bytes[4..]).unwrap()).unwrap();
        let lines = v.get("speak").and_then(Json::as_array).unwrap();
        assert_eq!(lines[0].as_str(), Some("Ten \"seconds\"."));
        assert_eq!(Speak::new(vec![]).encode().unwrap_err().code, "invalid");
        assert_eq!(Speak::new(vec![" ".into()]).encode().unwrap_err().code, "invalid");
        assert_eq!(Speak::new(vec!["x".repeat(241)]).encode().unwrap_err().code, "too_large");
        assert!(Speak::new(vec!["é".repeat(240)]).encode().is_ok(), "characters, not bytes");
        assert_eq!(Speak::new(vec!["x".into(); 49]).encode().unwrap_err().code, "too_large");
        assert_eq!(Speak::new(vec!["x".repeat(200); 31]).encode().unwrap_err().code, "too_large");
    }

    #[test]
    fn clips_are_read_to_done_or_error() {
        let mut got = Vec::new();
        let mut heard = Vec::new();
        let mut r = wire(&[
            r#"{"t":"status","message":"Rendering"}"#,
            r#"{"t":"clip","i":1,"rate":24000,"format":"mulaw","data":"/38A"}"#,
            r#"{"t":"clip","i":0,"rate":24000,"format":"mulaw","data":""}"#,
            r#"{"t":"done","count":2}"#,
        ]);
        let n = read_clips(&mut r, 2, &mut |c: Clip| got.push(c), &mut |s: &str| heard.push(s.to_string())).unwrap();
        assert_eq!((n, heard.as_slice()), (2, ["Rendering".to_string()].as_slice()));
        assert_eq!((got[0].index, got[0].rate, got[0].mulaw.as_slice()), (1, 24000, &[0xff, 0x7f, 0][..]));
        assert!(got[1].mulaw.is_empty());
        let mut r = wire(&[r#"{"t":"error","code":"unavailable","message":"no voice"}"#]);
        assert_eq!(read_clips(&mut r, 1, &mut |_: Clip| {}, &mut |_: &str| {}).unwrap_err().code, "unavailable");
        for bad in [
            r#"{"t":"clip","i":2,"rate":24000,"format":"mulaw","data":""}"#,
            r#"{"t":"clip","i":0,"rate":24000,"format":"pcm","data":""}"#,
            r#"{"t":"clip","i":0,"rate":24000,"format":"mulaw","data":"abc"}"#,
        ] {
            assert_eq!(read_clips(&mut wire(&[bad]), 2, &mut |_: Clip| {}, &mut |_: &str| {}).unwrap_err().code, "failed", "{bad}");
        }
        assert_eq!(read_clips(&mut wire(&[]), 1, &mut |_: Clip| {}, &mut |_: &str| {}).unwrap_err().code, "offline");
    }

    #[test]
    fn base64_decodes_the_standard_alphabet() {
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(base64_decode("TQ==").unwrap(), b"M");
        assert_eq!(base64_decode("").unwrap(), b"");
        for bad in ["TQ=", "T===", "TQ==TWFu", "TW-u"] {
            assert!(base64_decode(bad).is_none(), "{bad}");
        }
    }
}
