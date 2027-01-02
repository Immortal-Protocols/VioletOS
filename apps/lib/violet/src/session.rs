//! A live voice conversation held through the phone's Agent (docs/app-sessions.md): the app
//! gives the coach's prompt, context, history and tools; the Agent keeps the microphone and
//! the speaker, and the Mac's engine listens, decides when the user has finished and speaks
//! the replies. The app answers the tool calls and hears what was said. Needs `caps: llm mic`
//! in manifest.txt, both granted, the app in front and the phone unlocked when it starts, and
//! a system of API level 2 (`min-api: 2`, [`SESSION_API_LEVEL`]).
//!
//! ```no_run
//! use violet::agent::{Session, SessionConfig, Event};
//! let cfg = SessionConfig { system: "You are a strength coach.".into(), kickoff: "Greet the user.".into(),
//!                           persona: "coach".into(), ..SessionConfig::default() };
//! let s = Session::start(&cfg)?;
//! // `recv` waits for the next event; None only once the session is over. (`wait` also
//! // returns None when its timeout passes: use it in a loop that does other work too.)
//! while let Some(e) = s.recv() {
//!     match e {
//!         Event::Tool { id, .. } => s.tool_result(&id, "done", true),
//!         Event::Ended { .. } => break,
//!         _ => {}
//!     }
//! }
//! # Ok::<(), violet::agent::Error>(())
//! ```
//!
//! The connection is the one `Ask` uses: u32 LE length and a JSON body, both ways. The start
//! goes in frames of at most 60 KiB (`session`, then `session_part` frames); the whole of it
//! at most 256 KiB. A thread reads the Agent's frames into events; another sends `heartbeat`
//! every 4 s, since the Agent ends a session it has not heard from for 15 s (`frozen`).
use super::{err, frame, quote, Error, Json};
use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The API level a system needs to hold sessions (runtime/open/abi.rs `AGENT_SESSION_VERSION`).
pub const SESSION_API_LEVEL: u32 = 2;
/// The body of one frame, at most.
pub const SESSION_FRAME: usize = 60 << 10;
/// The bodies of all the start's frames together, at most.
pub const SESSION_BYTES: usize = 256 << 10;
/// How often the app says it is still there.
pub const HEARTBEAT: Duration = Duration::from_secs(4);

/// A tool the coach may call. `parameters` is a JSON Schema object, as JSON text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub parameters: String,
}

/// The session's own turn-taking: words that only hold the floor, words that only
/// acknowledge, and whether speech that comes before any reply was heard joins the last turn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnRules {
    pub holds: Vec<String>,
    pub backchannels: Vec<String>,
    pub merge: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    User,
    Coach,
}

/// How a session starts.
#[derive(Clone, Debug, Default)]
pub struct SessionConfig {
    pub system: String,
    /// Notes the model reads before the conversation, in order.
    pub context: Vec<String>,
    pub history: Vec<(Who, String)>,
    pub tools: Vec<Tool>,
    /// The instruction for the coach's first turn: the coach always speaks first.
    pub kickoff: String,
    /// One of the Mac's voices, or the one Violet uses.
    pub voice: Option<String>,
    pub turn: Option<TurnRules>,
    /// A label for the persona ("coach", "planner").
    pub persona: String,
    /// A rejoin after a drop.
    pub resume: bool,
    /// Where the call is shown: the app's own screen, or the Agent's (purple) screen.
    pub surface: Surface,
}

/// Where the call is shown. `Agent`: the Agent comes to the front in purple with the app's name,
/// the orb, the captions, Mute and End, and what the app puts there with `Session::show`; the app
/// keeps running behind it and still answers the tools. `App` (the default): the app draws its own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Surface {
    #[default]
    App,
    Agent,
}

/// What the app puts on the Agent's screen during an `Agent`-surface session: the system draws it
/// (the app cannot draw there). Each `show` replaces the last one; an empty one clears it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Show {
    /// At most 80 characters each.
    pub title: String,
    pub line: String,
    pub timer: Option<ShowTimer>,
    /// At most two; a tap comes back as `Event::Key`.
    pub keys: Vec<ShowKey>,
    /// At most three, newest first.
    pub cards: Vec<ShowCard>,
}

/// A countdown: it ends at `end_ms` (UTC milliseconds), or stands still with `paused_ms` left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShowTimer {
    pub label: String,
    pub end_ms: i64,
    pub paused_ms: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShowKey {
    /// At most 32 characters: letters, digits, `_` and `-`.
    pub id: String,
    /// At most 16 characters.
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShowCard {
    pub title: String,
    pub line: String,
}

/// The limits the Agent applies to `show` (longer text is cut, extra keys and cards dropped).
pub const SHOW_TEXT: usize = 80;
pub const SHOW_KEYS: usize = 2;
pub const SHOW_CARDS: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Connecting,
    Listening,
    /// The user is speaking.
    User,
    Thinking,
    Speaking,
    Muted,
    /// The link to the Mac is gone; the Agent opens the session again when it is back.
    Lost,
}

impl Phase {
    fn parse(s: &str) -> Option<Phase> {
        Some(match s {
            "connecting" => Phase::Connecting,
            "listening" => Phase::Listening,
            "user" => Phase::User,
            "thinking" => Phase::Thinking,
            "speaking" => Phase::Speaking,
            "muted" => Phase::Muted,
            "lost" => Phase::Lost,
            _ => return None,
        })
    }
}

/// What the Agent says.
#[derive(Clone, Debug)]
pub enum Event {
    /// The session is up (again, after `Lost`); the coach's first turn follows.
    Ready { backend: String, voice: String },
    State { phase: Phase, barge_in: bool },
    /// The user's words, partial and then final.
    User { text: String, final_: bool },
    /// What the coach says; with `final_` the text as it was heard (cut where the user spoke over it).
    Coach { text: String, final_: bool, heard: bool },
    /// A call for the app: answer with `tool_result` within 5 s.
    Tool { id: String, name: String, arguments: String },
    /// `failed` is one turn; the session goes on. Others come just before `Ended`.
    Error(Error),
    /// The last event: end, replaced, lost, denied, error, frozen or user.
    Ended { reason: String },
    /// A key the app put on the Agent's screen (`Session::show`) was tapped.
    Key { id: String },
    /// The user holds the session to ask Violet something (`on`), and is back (`!on`). While it
    /// is held the coach neither hears nor speaks and nudges wait.
    Aside { on: bool },
}

/// An app-started coach turn (a timer finished, a button). It waits on the Mac while the user
/// speaks, while a turn is answered and while the coach is heard; a newer one with the same
/// `key` takes its place; it is dropped after `expires_ms`.
#[derive(Clone, Debug)]
pub struct Nudge {
    pub text: String,
    pub reply: bool,
    pub key: Option<String>,
    pub expires_ms: u32,
    pub urgent: bool,
}

impl Nudge {
    pub fn new(text: &str) -> Nudge {
        Nudge { text: text.into(), reply: true, key: None, expires_ms: 60000, urgent: false }
    }
}

type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

/// A live session. Dropping it ends the session.
pub struct Session {
    out: Writer,
    events: Receiver<Event>,
    /// Dropped to stop the heartbeat.
    beat: Mutex<Option<Sender<()>>>,
    /// The connection, to wake the reading thread when the session is dropped.
    fd: Option<i32>,
}

impl Session {
    /// Open /dev/violet/agent and start.
    pub fn start(cfg: &SessionConfig) -> Result<Session, Error> {
        use std::os::fd::AsRawFd;
        let frames = Session::encode(cfg)?;
        let f = super::open_agent()?;
        let reader = f.try_clone().map_err(|_| err("unavailable", "The Agent connection could not be shared."))?;
        let fd = f.as_raw_fd();
        let mut s = Session::begin(reader, f, frames, HEARTBEAT)?;
        s.fd = Some(fd);
        Ok(s)
    }

    /// Start over any two-way stream (the tests' fake Agent).
    pub fn over(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static, cfg: &SessionConfig) -> Result<Session, Error> {
        Session::begin(reader, writer, Session::encode(cfg)?, HEARTBEAT)
    }

    fn begin(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static, frames: Vec<Vec<u8>>, every: Duration) -> Result<Session, Error> {
        let out: Writer = Arc::new(Mutex::new(Box::new(writer)));
        {
            let mut w = out.lock().unwrap_or_else(|e| e.into_inner());
            for f in &frames {
                w.write_all(f).map_err(|_| err("offline", "The Agent closed the connection."))?;
            }
            let _ = w.flush();
        }
        let (tx, events) = mpsc::channel();
        let (beat, beats) = mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("violet-session-read".into())
            .spawn(move || read_events(reader, tx))
            .map_err(|_| err("failed", "No thread for the session."))?;
        let w = out.clone();
        std::thread::Builder::new()
            .name("violet-session-beat".into())
            .spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) = beats.recv_timeout(every) {
                    if !send(&w, "{\"t\":\"heartbeat\"}") {
                        return;
                    }
                }
            })
            .map_err(|_| err("failed", "No thread for the session."))?;
        Ok(Session { out, events, beat: Mutex::new(Some(beat)), fd: None })
    }

    /// The start as it goes on the connection: each element is one frame (its length, then at
    /// most 60 KiB of JSON). A long system prompt is cut across frames; an element of
    /// `context`, `history` or `tools` is never cut.
    pub fn encode(cfg: &SessionConfig) -> Result<Vec<Vec<u8>>, Error> {
        let mut head = format!("\"kickoff\":{},\"persona\":{}", quote(&cfg.kickoff), quote(&cfg.persona));
        if let Some(v) = &cfg.voice {
            head += &format!(",\"voice\":{}", quote(v));
        }
        if let Some(t) = &cfg.turn {
            let words = |w: &[String]| w.iter().map(|s| quote(s)).collect::<Vec<_>>().join(",");
            head += &format!(",\"turn\":{{\"holds\":[{}],\"backchannels\":[{}],\"merge\":{}}}", words(&t.holds), words(&t.backchannels), t.merge);
        }
        if cfg.resume {
            head += ",\"resume\":true";
        }
        if cfg.surface == Surface::Agent {
            head += ",\"surface\":\"agent\"";
        }
        let mut items: Vec<(usize, String)> = Vec::new();
        items.extend(cfg.context.iter().map(|c| (0, quote(c))));
        items.extend(cfg.history.iter().map(|(who, text)| {
            (1, format!("{{\"who\":\"{}\",\"text\":{}}}", if *who == Who::User { "user" } else { "coach" }, quote(text)))
        }));
        for t in &cfg.tools {
            items.push((2, tool_json(t)?));
        }
        let mut parts = vec![Part::default()];
        // The system prompt first, cut where a frame is full.
        let mut rest = cfg.system.as_str();
        loop {
            let last = parts.len() - 1;
            let mut probe = parts[last].clone();
            probe.system_key = true;
            let room = SESSION_FRAME.saturating_sub(probe.render(&head, last == 0).len());
            let (piece, left) = cut(rest, room);
            if piece.is_empty() && !left.is_empty() {
                if parts[last].empty() && last > 0 {
                    return Err(err("too_large", "The session does not fit in its frames."));
                }
                parts.push(Part::default());
                continue;
            }
            parts[last].system.push_str(piece);
            parts[last].system_key |= !piece.is_empty();
            rest = left;
            if rest.is_empty() {
                break;
            }
            parts.push(Part::default());
        }
        for (field, item) in items {
            let last = parts.len() - 1;
            let mut probe = parts[last].clone();
            probe.lists[field].push(item.clone());
            if probe.render(&head, last == 0).len() <= SESSION_FRAME {
                parts[last] = probe;
                continue;
            }
            let mut fresh = Part::default();
            fresh.lists[field].push(item);
            if fresh.render(&head, false).len() > SESSION_FRAME {
                return Err(err("too_large", "One context note, history entry or tool is larger than a frame (60 KiB)."));
            }
            parts.push(fresh);
        }
        if parts[0].render(&head, true).len() > SESSION_FRAME {
            return Err(err("too_large", "The kickoff and turn rules are larger than a frame (60 KiB)."));
        }
        let n = parts.len();
        let bodies: Vec<String> = parts.iter().enumerate().map(|(k, p)| p.render_more(&head, k == 0, k + 1 < n)).collect();
        if bodies.iter().map(|b| b.len()).sum::<usize>() > SESSION_BYTES {
            return Err(err("too_large", "The session is larger than 256 KiB."));
        }
        Ok(bodies.iter().map(|b| frame(b.as_bytes())).collect())
    }

    /// The next event, if one is waiting.
    pub fn poll(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    /// The next event, waiting at most `timeout`. None when the timeout passes with no event
    /// (a pause in the conversation: the session goes on) and once the session is over.
    pub fn wait(&self, timeout: Duration) -> Option<Event> {
        self.events.recv_timeout(timeout).ok()
    }

    /// The next event, waiting for it. None only once the session is over (after its
    /// `Event::Ended`).
    pub fn recv(&self) -> Option<Event> {
        self.events.recv().ok()
    }

    /// The answer to `Event::Tool` `id`. `reply`: the coach speaks next; false: silently.
    pub fn tool_result(&self, id: &str, output: &str, reply: bool) {
        self.put(&format!("{{\"t\":\"tool_result\",\"id\":{},\"output\":{},\"reply\":{reply}}}", quote(id), quote(output)));
    }

    pub fn nudge(&self, n: &Nudge) {
        let key = n.key.as_ref().map_or(String::new(), |k| format!(",\"key\":{}", quote(k)));
        self.put(&format!(
            "{{\"t\":\"nudge\",\"text\":{},\"reply\":{},\"expires_ms\":{},\"urgent\":{}{key}}}",
            quote(&n.text), n.reply, n.expires_ms, n.urgent
        ));
    }

    pub fn cancel_nudge(&self, key: &str) {
        self.put(&format!("{{\"t\":\"cancel_nudge\",\"key\":{}}}", quote(key)));
    }

    /// A silent note the model reads before the next turn.
    pub fn context(&self, text: &str) {
        self.put(&format!("{{\"t\":\"context\",\"text\":{}}}", quote(text)));
    }

    /// Hand the conversation to another persona: its prompt and tools. With `kickoff` it
    /// speaks first.
    pub fn instructions(&self, system: &str, tools: &[Tool], kickoff: Option<&str>, persona: &str) {
        let mut list = Vec::new();
        for t in tools {
            match tool_json(t) {
                Ok(j) => list.push(j),
                Err(_) => continue,
            }
        }
        let kick = kickoff.map_or(String::new(), |k| format!(",\"kickoff\":{}", quote(k)));
        self.put(&format!(
            "{{\"t\":\"instructions\",\"system\":{},\"tools\":[{}],\"persona\":{}{kick}}}",
            quote(system), list.join(","), quote(persona)
        ));
    }

    /// Put a title, a line, a timer, keys and cards on the Agent's screen (an `Agent`-surface
    /// session; ignored otherwise). Replaces the last one; `Show::default()` clears it.
    pub fn show(&self, v: &Show) {
        self.put(&show_json(v));
    }

    /// The microphone off (privacy) or on. The coach can still speak.
    pub fn mute(&self, on: bool) {
        self.put(&format!("{{\"t\":\"mute\",\"on\":{on}}}"));
    }

    /// Stop the coach's speech now.
    pub fn interrupt(&self) {
        self.put("{\"t\":\"interrupt\"}");
    }

    /// End the session; `Ended { reason: "end" }` follows.
    pub fn end(&self) {
        self.put("{\"t\":\"end\"}");
        self.stop_beat();
    }

    fn put(&self, body: &str) {
        send(&self.out, body);
    }

    fn stop_beat(&self) {
        self.beat.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.end();
        if let Some(fd) = self.fd {
            // Wakes the reading thread; the descriptor closes with `out` after this.
            unsafe { libc::shutdown(fd, libc::SHUT_RDWR) };
        }
    }
}

fn send(w: &Writer, body: &str) -> bool {
    let mut w = w.lock().unwrap_or_else(|e| e.into_inner());
    w.write_all(&frame(body.as_bytes())).is_ok() && w.flush().is_ok()
}

fn tool_json(t: &Tool) -> Result<String, Error> {
    if t.name.trim().is_empty() {
        return Err(err("invalid", "A tool needs a name."));
    }
    if !matches!(Json::parse(&t.parameters), Some(Json::Object(_))) {
        return Err(err("invalid", &format!("The parameters of tool {} are not a JSON object.", t.name)));
    }
    Ok(format!("{{\"name\":{},\"description\":{},\"parameters\":{}}}", quote(&t.name), quote(&t.description), t.parameters.trim()))
}

/// One frame of the start: a piece of the system prompt and elements of the three lists.
#[derive(Clone, Default)]
struct Part {
    system: String,
    system_key: bool,
    /// context, history, tools: each element as JSON.
    lists: [Vec<String>; 3],
}

impl Part {
    fn empty(&self) -> bool {
        self.system.is_empty() && self.lists.iter().all(|l| l.is_empty())
    }
    fn render(&self, head: &str, first: bool) -> String {
        self.render_more(head, first, false)
    }
    fn render_more(&self, head: &str, first: bool, more: bool) -> String {
        let names = ["context", "history", "tools"];
        let mut fields = Vec::new();
        if first || self.system_key {
            fields.push(format!("\"system\":{}", quote(&self.system)));
        }
        for (k, list) in self.lists.iter().enumerate() {
            if first || !list.is_empty() {
                fields.push(format!("\"{}\":[{}]", names[k], list.join(",")));
            }
        }
        // (`false` is the longer word: a frame measured by `render` fits with either.)
        let more = if more { "true" } else { "false" };
        if first {
            format!("{{\"session\":{{{head},{},\"more\":{more}}}}}", fields.join(","))
        } else {
            fields.insert(0, "\"t\":\"session_part\"".into());
            format!("{{{},\"more\":{more}}}", fields.join(","))
        }
    }
}

/// The longest start of `s` whose JSON string (with its quotes) takes at most `room` bytes,
/// and the rest.
fn cut(s: &str, room: usize) -> (&str, &str) {
    let mut used = 2;
    for (at, c) in s.char_indices() {
        let n = match c {
            '"' | '\\' | '\n' | '\r' | '\t' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        };
        if used + n > room {
            return s.split_at(at);
        }
        used += n;
    }
    (s, "")
}

/// Read the Agent's frames as events until it closes.
fn read_events(mut r: impl Read, tx: Sender<Event>) {
    loop {
        let msg = match super::next_message(&mut r) {
            Ok(m) => m,
            Err(e) => {
                let _ = tx.send(Event::Error(e));
                let _ = tx.send(Event::Ended { reason: "error".into() });
                return;
            }
        };
        if let Some(e) = event(&msg) {
            let last = matches!(e, Event::Ended { .. });
            if tx.send(e).is_err() || last {
                return;
            }
        }
    }
}

/// One frame from the Agent as an event (None: one this version does not know).
pub fn event(msg: &Json) -> Option<Event> {
    let text = |k: &str| msg.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    let flag = |k: &str, or: bool| msg.get(k).and_then(Json::as_bool).unwrap_or(or);
    Some(match msg.get("t").and_then(Json::as_str)? {
        "ready" => Event::Ready { backend: text("backend"), voice: text("voice") },
        "state" => Event::State { phase: Phase::parse(&text("phase"))?, barge_in: flag("barge_in", false) },
        "user" => Event::User { text: text("text"), final_: flag("final", true) },
        "coach" => Event::Coach { text: text("text"), final_: flag("final", true), heard: flag("heard", true) },
        "tool" => Event::Tool {
            id: text("id"),
            name: text("name"),
            arguments: msg.get("arguments").map_or("{}".into(), to_json),
        },
        "error" => Event::Error(Error { code: text("code"), message: text("message") }),
        "ended" => Event::Ended { reason: text("reason") },
        "key" => Event::Key { id: text("id") },
        "aside" => Event::Aside { on: flag("on", false) },
        _ => return None,
    })
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// A `show` frame, with the limits applied.
pub fn show_json(v: &Show) -> String {
    let mut out = format!("{{\"t\":\"show\",\"title\":{},\"line\":{}", quote(&clip(&v.title, SHOW_TEXT)), quote(&clip(&v.line, SHOW_TEXT)));
    if let Some(t) = &v.timer {
        out += &format!(",\"timer\":{{\"label\":{},\"end_ms\":{}", quote(&clip(&t.label, SHOW_TEXT)), t.end_ms);
        if let Some(p) = t.paused_ms {
            out += &format!(",\"paused_ms\":{p}");
        }
        out += "}";
    }
    let ok_id = |id: &str| !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    let keys: Vec<String> = v.keys.iter().filter(|k| ok_id(&k.id)).take(SHOW_KEYS)
        .map(|k| format!("{{\"id\":{},\"label\":{}}}", quote(&k.id), quote(&clip(&k.label, 16)))).collect();
    let cards: Vec<String> = v.cards.iter().take(SHOW_CARDS)
        .map(|c| format!("{{\"title\":{},\"line\":{}}}", quote(&clip(&c.title, SHOW_TEXT)), quote(&clip(&c.line, SHOW_TEXT)))).collect();
    out + &format!(",\"keys\":[{}],\"cards\":[{}]}}", keys.join(","), cards.join(","))
}

/// A value as JSON text.
pub fn to_json(v: &Json) -> String {
    match v {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
        Json::Number(n) if n.is_finite() => format!("{n}"),
        Json::Number(_) => "null".into(),
        Json::String(s) => quote(s),
        Json::Array(a) => format!("[{}]", a.iter().map(to_json).collect::<Vec<_>>().join(",")),
        Json::Object(f) => format!("{{{}}}", f.iter().map(|(k, v)| format!("{}:{}", quote(k), to_json(v))).collect::<Vec<_>>().join(",")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Instant;

    fn bodies(frames: &[Vec<u8>]) -> Vec<Json> {
        frames
            .iter()
            .map(|f| {
                let n = u32::from_le_bytes(f[..4].try_into().unwrap()) as usize;
                assert_eq!(n + 4, f.len());
                assert!(n <= SESSION_FRAME, "a frame of {n} bytes");
                Json::parse(std::str::from_utf8(&f[4..]).unwrap()).unwrap()
            })
            .collect()
    }

    fn tool(name: &str) -> Tool {
        Tool { name: name.into(), description: "Logs a set.".into(), parameters: r#"{"type":"object","properties":{"reps":{"type":"number"}}}"#.into() }
    }

    /// The start put back together as the Agent does: strings and lists appended.
    fn assemble(frames: &[Json]) -> (String, Vec<Json>, Vec<Json>, Vec<Json>) {
        let first = frames[0].get("session").unwrap();
        let (mut system, mut lists) = (String::new(), [Vec::new(), Vec::new(), Vec::new()]);
        for (k, f) in frames.iter().enumerate() {
            let f = if k == 0 { first } else { f };
            assert_eq!(f.get("more").and_then(Json::as_bool), Some(k + 1 < frames.len()));
            if k > 0 {
                assert_eq!(f.get("t").and_then(Json::as_str), Some("session_part"));
            }
            system += f.get("system").and_then(Json::as_str).unwrap_or("");
            for (i, name) in ["context", "history", "tools"].iter().enumerate() {
                lists[i].extend(f.get(name).and_then(Json::as_array).unwrap_or(&[]).iter().cloned());
            }
        }
        let [c, h, t] = lists;
        (system, c, h, t)
    }

    #[test]
    fn a_small_session_is_one_frame() {
        let cfg = SessionConfig {
            system: "Coach \"hard\".".into(),
            context: vec!["User memory:\nlikes squats".into()],
            history: vec![(Who::User, "hi".into()), (Who::Coach, "hello".into())],
            tools: vec![tool("log_set")],
            kickoff: "Greet.".into(),
            voice: Some("nova".into()),
            turn: Some(TurnRules { holds: vec![], backchannels: vec!["yeah".into()], merge: true }),
            persona: "live".into(),
            resume: false,
            surface: Surface::App,
        };
        let frames = bodies(&Session::encode(&cfg).unwrap());
        assert_eq!(frames.len(), 1);
        let s = frames[0].get("session").unwrap();
        assert_eq!(s.get("system").and_then(Json::as_str), Some("Coach \"hard\"."));
        assert_eq!(s.get("voice").and_then(Json::as_str), Some("nova"));
        assert_eq!(s.get("turn").and_then(|t| t.get("merge")).and_then(Json::as_bool), Some(true));
        assert!(s.get("resume").is_none());
        let h = s.get("history").and_then(Json::as_array).unwrap();
        assert_eq!(h[1].get("who").and_then(Json::as_str), Some("coach"));
        let t = &s.get("tools").and_then(Json::as_array).unwrap()[0];
        assert_eq!(t.get("parameters").and_then(|p| p.get("type")).and_then(Json::as_str), Some("object"));
    }

    #[test]
    fn a_large_session_is_split_at_60_kib_and_comes_back_whole() {
        let system: String = (0..150_000).map(|i| if i % 97 == 0 { '\n' } else if i % 89 == 0 { 'é' } else { 'a' }).collect();
        let cfg = SessionConfig {
            system: system.clone(),
            context: (0..6).map(|i| format!("note {i} {}", "x".repeat(9000))).collect(),
            history: (0..40).map(|i| (if i % 2 == 0 { Who::User } else { Who::Coach }, format!("turn {i}"))).collect(),
            tools: (0..15).map(|i| tool(&format!("tool_{i}"))).collect(),
            kickoff: "Go.".into(),
            persona: "live".into(),
            resume: true,
            ..SessionConfig::default()
        };
        let frames = bodies(&Session::encode(&cfg).unwrap());
        assert!(frames.len() >= 4, "{} frames", frames.len());
        assert_eq!(frames[0].get("session").and_then(|s| s.get("resume")).and_then(Json::as_bool), Some(true));
        let (s, c, h, t) = assemble(&frames);
        assert_eq!(s, system);
        assert_eq!(c.len(), 6);
        assert_eq!(c[5].as_str().unwrap().len(), 9007);
        assert_eq!(h.iter().map(|e| e.get("text").and_then(Json::as_str).unwrap().to_string()).collect::<Vec<_>>(), (0..40).map(|i| format!("turn {i}")).collect::<Vec<_>>());
        assert_eq!(t.len(), 15);
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        let big = SessionConfig { system: "x".repeat(SESSION_BYTES), kickoff: "k".into(), ..SessionConfig::default() };
        assert_eq!(Session::encode(&big).unwrap_err().code, "too_large");
        let note = SessionConfig { context: vec!["y".repeat(SESSION_FRAME)], ..SessionConfig::default() };
        assert_eq!(Session::encode(&note).unwrap_err().code, "too_large");
        let bad = SessionConfig { tools: vec![Tool { name: "t".into(), description: String::new(), parameters: "[1]".into() }], ..SessionConfig::default() };
        assert_eq!(Session::encode(&bad).unwrap_err().code, "invalid");
        let nameless = SessionConfig { tools: vec![Tool { parameters: "{}".into(), ..Tool::default() }], ..SessionConfig::default() };
        assert_eq!(Session::encode(&nameless).unwrap_err().code, "invalid");
    }

    #[test]
    fn the_cut_never_splits_a_character_or_an_escape() {
        assert_eq!(cut("abc", 4), ("ab", "c"));
        assert_eq!(cut("a\"b", 4), ("a", "\"b"));
        assert_eq!(cut("éé", 5), ("é", "é"));
        assert_eq!(cut("", 2), ("", ""));
    }

    #[test]
    fn events_are_read_from_the_agents_frames() {
        let wire: Vec<u8> = [
            r#"{"t":"ready","backend":"codex","voice":"nova"}"#,
            r#"{"t":"state","phase":"speaking","barge_in":true}"#,
            r#"{"t":"state","phase":"dancing"}"#,
            r#"{"t":"user","text":"ten reps","final":true}"#,
            r#"{"t":"coach","text":"Nice","final":true,"heard":false}"#,
            r#"{"t":"tool","id":"c1","name":"log_set","arguments":{"reps":10,"w":62.5,"tags":["a"],"ok":true,"n":null}}"#,
            r#"{"t":"error","code":"failed","message":"one turn"}"#,
            r#"{"t":"ended","reason":"end"}"#,
            r#"{"t":"ready","backend":"late","voice":""}"#,
        ]
        .iter()
        .flat_map(|m| frame(m.as_bytes()))
        .collect();
        let s = Session::over(Cursor::new(wire), Vec::new(), &SessionConfig::default()).unwrap();
        let mut got = Vec::new();
        while let Some(e) = s.wait(Duration::from_secs(2)) {
            got.push(e);
        }
        assert!(matches!(&got[0], Event::Ready { backend, voice } if backend == "codex" && voice == "nova"));
        assert!(matches!(got[1], Event::State { phase: Phase::Speaking, barge_in: true }));
        assert!(matches!(&got[2], Event::User { text, final_: true } if text == "ten reps"));
        assert!(matches!(&got[3], Event::Coach { heard: false, final_: true, .. }));
        match &got[4] {
            Event::Tool { id, name, arguments } => {
                assert_eq!((id.as_str(), name.as_str()), ("c1", "log_set"));
                assert_eq!(arguments, r#"{"reps":10,"w":62.5,"tags":["a"],"ok":true,"n":null}"#);
            }
            e => panic!("{e:?}"),
        }
        assert!(matches!(&got[5], Event::Error(e) if e.code == "failed"));
        assert!(matches!(&got[6], Event::Ended { reason } if reason == "end"));
        assert_eq!(got.len(), 7, "nothing after the end");
    }

    #[test]
    fn a_closed_connection_ends_the_session() {
        let s = Session::over(Cursor::new(Vec::new()), Vec::new(), &SessionConfig::default()).unwrap();
        assert!(matches!(s.wait(Duration::from_secs(2)), Some(Event::Error(e)) if e.code == "offline"));
        assert!(matches!(s.wait(Duration::from_secs(2)), Some(Event::Ended { reason }) if reason == "error"));
    }

    #[test]
    fn a_pause_is_not_the_end_and_recv_waits_for_the_next_event() {
        use std::os::unix::net::UnixStream;
        let (agent, mut app_side) = UnixStream::pair().unwrap();
        let s = Session::over(agent, Vec::new(), &SessionConfig::default()).unwrap();
        assert!(s.wait(Duration::from_millis(50)).is_none(), "a timeout: the session goes on");
        let later = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            app_side.write_all(&frame(br#"{"t":"ended","reason":"end"}"#)).unwrap();
            app_side
        });
        assert!(matches!(s.recv(), Some(Event::Ended { reason }) if reason == "end"));
        assert!(s.recv().is_none(), "nothing after the end");
        drop(later.join());
    }

    /// A writer the test can read back.
    #[derive(Clone, Default)]
    struct Pipe(Arc<Mutex<Vec<u8>>>);
    impl Write for Pipe {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Pipe {
        fn frames(&self) -> Vec<Json> {
            let mut r = Cursor::new(self.0.lock().unwrap().clone());
            let mut out = Vec::new();
            while let Ok(m) = super::super::next_message(&mut r) {
                out.push(m);
            }
            out
        }
    }

    /// A reader that never has anything: the Agent is quiet.
    struct Quiet;
    impl Read for Quiet {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_secs(60));
            Ok(0)
        }
    }

    #[test]
    fn what_the_app_says_goes_up_as_frames() {
        let pipe = Pipe::default();
        let cfg = SessionConfig { kickoff: "Go".into(), ..SessionConfig::default() };
        let s = Session::over(Quiet, pipe.clone(), &cfg).unwrap();
        s.tool_result("c1", "Logged 10 reps", false);
        s.nudge(&Nudge { key: Some("rest".into()), ..Nudge::new("Rest is over.") });
        s.cancel_nudge("rest");
        s.context("Muted by the user.");
        s.instructions("Plan.", &[tool("handoff")], Some("Say hi"), "planner");
        s.mute(true);
        s.interrupt();
        s.end();
        let f = pipe.frames();
        let t: Vec<&str> = f.iter().map(|m| m.get("t").and_then(Json::as_str).unwrap_or("session")).collect();
        assert_eq!(t, ["session", "tool_result", "nudge", "cancel_nudge", "context", "instructions", "mute", "interrupt", "end"]);
        assert_eq!(f[1].get("reply").and_then(Json::as_bool), Some(false));
        assert_eq!(f[2].get("expires_ms").and_then(Json::as_f64), Some(60000.0));
        assert_eq!(f[2].get("key").and_then(Json::as_str), Some("rest"));
        assert_eq!(f[5].get("kickoff").and_then(Json::as_str), Some("Say hi"));
        assert_eq!(f[5].get("tools").and_then(Json::as_array).unwrap()[0].get("name").and_then(Json::as_str), Some("handoff"));
        assert_eq!(f[6].get("on").and_then(Json::as_bool), Some(true));
    }

    #[test]
    fn a_heartbeat_goes_at_least_every_five_seconds() {
        // The Agent ends a session after 15 s of nothing; the app says something every 4 s.
        assert!(HEARTBEAT <= Duration::from_secs(5));
        // (the same thread, a tenth as slow)
        let every = HEARTBEAT / 10;
        let pipe = Pipe::default();
        let frames = Session::encode(&SessionConfig::default()).unwrap();
        let s = Session::begin(Quiet, pipe.clone(), frames, every).unwrap();
        let start = Instant::now();
        let beats = || pipe.frames().iter().filter(|m| m.get("t").and_then(Json::as_str) == Some("heartbeat")).count();
        while beats() < 3 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let at = start.elapsed();
        assert_eq!(beats(), 3);
        assert!(at >= every * 3 - Duration::from_millis(30) && at < every * 4 + Duration::from_millis(300), "{at:?}");
        s.end();
        std::thread::sleep(every * 2);
        assert_eq!(beats(), 3, "no heartbeat after the end");
    }

    #[test]
    fn the_agent_surface_and_show_go_up_and_keys_and_asides_come_back() {
        let cfg = SessionConfig { system: "s".into(), kickoff: "k".into(), surface: Surface::Agent, ..SessionConfig::default() };
        let first = &bodies(&Session::encode(&cfg).unwrap())[0];
        assert_eq!(first.get("session").and_then(|s| s.get("surface")).and_then(Json::as_str), Some("agent"));
        let plain = SessionConfig { system: "s".into(), kickoff: "k".into(), ..SessionConfig::default() };
        assert!(bodies(&Session::encode(&plain).unwrap())[0].get("session").unwrap().get("surface").is_none());
        let v = Show {
            title: "x".repeat(200),
            line: "Next: Bench press".into(),
            timer: Some(ShowTimer { label: "Rest".into(), end_ms: 1_800_000_000_000, paused_ms: Some(42_000) }),
            keys: vec![
                ShowKey { id: "done".into(), label: "Done".into() },
                ShowKey { id: "bad id".into(), label: "No".into() },
                ShowKey { id: "skip".into(), label: "Skip".into() },
                ShowKey { id: "third".into(), label: "Third".into() },
            ],
            cards: (0..5).map(|i| ShowCard { title: format!("Set {i}"), line: "Logged".into() }).collect(),
        };
        let j = Json::parse(&show_json(&v)).unwrap();
        assert_eq!(j.get("title").and_then(Json::as_str).unwrap().chars().count(), SHOW_TEXT);
        let keys: Vec<_> = j.get("keys").unwrap().as_array().unwrap().iter().map(|k| k.get("id").and_then(Json::as_str).unwrap().to_string()).collect();
        assert_eq!(keys, ["done", "skip"], "bad ids dropped, at most two");
        assert_eq!(j.get("cards").unwrap().as_array().unwrap().len(), SHOW_CARDS);
        assert_eq!(j.get("timer").and_then(|t| t.get("paused_ms")).and_then(Json::as_f64), Some(42_000.0));
        assert!(matches!(event(&Json::parse(r#"{"t":"key","id":"done"}"#).unwrap()), Some(Event::Key { id }) if id == "done"));
        assert!(matches!(event(&Json::parse(r#"{"t":"aside","on":true}"#).unwrap()), Some(Event::Aside { on: true })));
    }

    #[test]
    fn values_write_back_as_json() {
        for text in [r#"{"a":[1,-2.5,"x\"y"],"b":{},"c":false}"#, "[]", "\"é\\n\""] {
            assert_eq!(to_json(&Json::parse(text).unwrap()), text);
        }
    }
}
