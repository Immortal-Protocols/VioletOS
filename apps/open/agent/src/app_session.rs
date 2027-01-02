//! Apps' live sessions (docs/app-sessions.md): an app's own voice conversation carried by this
//! Agent's voice call. The app's connection to /dev/violet/agent (llm.rs) opens with
//! `{"session": ...}`; from then on it is this module's. Its thread reads the app's frames and
//! watches the app (heartbeats, tool answers, a phone call); a second thread writes to the app.
//! The main loop only moves records: it takes the `live_*` records for the Mac and the voice
//! actions from the `Hub` (`take`), and hands it the Mac's answers (`from_mac`), so a slow app
//! or a large session never holds it up (the runtime ends a call whose Agent is quiet for 5 s).
//!
//! One session per phone. A link loss keeps the app's connection: the app hears `state lost`,
//! and when the Mac is back (`hello` with `live: true`) the session starts again on it with
//! `resume: true`, the latest prompt and tools, and the turns said so far.
use serde_json::{json, Map, Value};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One frame from the app, at most.
pub const MAX_FRAME: usize = 60 << 10;
/// The frames of one `session` start together, at most.
pub const MAX_SESSION: usize = 256 << 10;
/// Nothing from the app for this long: it is frozen or gone.
pub const FROZEN: Duration = Duration::from_secs(15);
/// The app answers a tool call within 5 s (the Mac then answers for it); a second more for the way.
pub const TOOL_ANSWER: Duration = Duration::from_secs(6);
/// Tool calls in a row the app did not answer before the session counts as frozen.
pub const MISSED_TOOLS: u32 = 2;
/// How often the app's thread looks at the clock when the app says nothing.
const TICK: Duration = Duration::from_millis(500);
/// How often it asks the runtime about a phone call.
const CALL_EVERY: Duration = Duration::from_secs(1);
/// The tool that hands over to another persona: the new persona answers it, not the app.
const HANDOFF: &str = "handoff_agent";
/// A `show` frame, at most (docs/app-sessions.md section 5).
pub const MAX_SHOW: usize = 4 << 10;
/// What `show` keeps: text cut to 80 characters, key labels to 16, two keys, three cards.
pub const SHOW_TEXT: usize = 80;
pub const SHOW_KEY: usize = 16;
pub const SHOW_KEYS: usize = 2;
pub const SHOW_CARDS: usize = 3;

/// Where a session is shown: the app's own screen, or this Agent's (purple) screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Surface {
    #[default]
    App,
    Agent,
}

/// What the app put on the Agent's screen (`show`), with the limits applied.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Show {
    pub title: String,
    pub line: String,
    pub timer: Option<Timer>,
    /// (id, label)
    pub keys: Vec<(String, String)>,
    /// (title, line), newest first
    pub cards: Vec<(String, String)>,
}

/// A countdown to `end_ms` (UTC ms), or standing with `paused_ms` left.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timer {
    pub label: String,
    pub end_ms: i64,
    pub paused_ms: Option<u64>,
}

impl Timer {
    /// What is left at `now_ms` (the phone's UTC clock): at zero it stays at zero.
    pub fn left_ms(&self, now_ms: i64) -> u64 {
        match self.paused_ms {
            Some(p) => p,
            None => self.end_ms.saturating_sub(now_ms).max(0) as u64,
        }
    }
}

/// `text` cut to `n` characters.
fn clip(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

fn ok_key_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Show {
    /// A `show` frame as the Agent keeps it; Err for fields of the wrong kind.
    pub fn parse(v: &Value) -> Result<Show, &'static str> {
        let text = |x: &Value, k: &str, n: usize| -> Result<String, &'static str> {
            match &x[k] {
                Value::Null => Ok(String::new()),
                Value::String(t) => Ok(clip(t, n)),
                _ => Err("A show's text must be text."),
            }
        };
        let list = |k: &str| -> Result<Vec<Value>, &'static str> {
            match &v[k] {
                Value::Null => Ok(Vec::new()),
                Value::Array(a) => Ok(a.clone()),
                _ => Err("A show's keys and cards must be lists."),
            }
        };
        let timer = match &v["timer"] {
            Value::Null => None,
            t @ Value::Object(_) => {
                let Some(end_ms) = t["end_ms"].as_i64().or_else(|| t["end_ms"].as_f64().map(|f| f as i64)) else {
                    return Err("A show's timer needs end_ms.");
                };
                Some(Timer { label: text(t, "label", SHOW_TEXT)?, end_ms, paused_ms: t["paused_ms"].as_u64() })
            }
            _ => return Err("A show's timer must be an object."),
        };
        let mut keys = Vec::new();
        for k in list("keys")? {
            let id = k["id"].as_str().unwrap_or("");
            if ok_key_id(id) && keys.len() < SHOW_KEYS {
                keys.push((id.to_string(), text(&k, "label", SHOW_KEY)?));
            }
        }
        let mut cards = Vec::new();
        for c in list("cards")?.iter().take(SHOW_CARDS) {
            cards.push((text(c, "title", SHOW_TEXT)?, text(c, "line", SHOW_TEXT)?));
        }
        Ok(Show { title: text(v, "title", SHOW_TEXT)?, line: text(v, "line", SHOW_TEXT)?, timer, keys, cards })
    }

    pub fn is_empty(&self) -> bool {
        self == &Show::default()
    }
}

/// The session as the Agent's screen shows it (`Hub::view`).
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub app: String,
    pub surface: Surface,
    /// The coach's phase as the Mac said it (`listening`, `user`, `thinking`, `speaking`), or
    /// the phone's (`connecting`, `muted`, `lost`).
    pub phase: String,
    pub muted: bool,
    pub lost: bool,
    pub aside: bool,
    /// The user's last words (partial or final) and the coach's, as heard.
    pub user: String,
    pub user_final: bool,
    pub coach: String,
    pub show: Option<Show>,
}

/// How the session before ended, for where the Agent goes after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    pub app: String,
    pub surface: Surface,
    pub reason: String,
    /// The app's connection closed, or the app stopped answering: it may not be there.
    pub gone: bool,
}

/// A system command (violet::sys; a fake in the tests).
pub type Sys = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// What the main loop does to its voice call for a session.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    /// Carry this app's session: the call in the app route, the microphone open.
    Begin(String),
    /// The Mac is back: ask for the voice again.
    Resume,
    /// The microphone off (privacy) or on.
    Mute(bool),
    /// Stop the coach's speech at once.
    Interrupt,
    /// The session is over: Violet's own state again.
    End,
    /// The session's aside is over without the Agent asking (the link went): Violet's turn ends.
    AsideOff,
    /// Something on the Agent's screen for the session changed (`show`).
    Screen,
}

/// The sessions' shared state. Clones share it.
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Mutex<State>>,
    sys: Sys,
}

#[derive(Default)]
struct State {
    /// A paired Mac; its session is up and its hello said; it carries sessions (`live`).
    paired: bool,
    online: bool,
    live_ok: bool,
    next_id: u32,
    next_conn: u64,
    live: Option<Live>,
    to_mac: Vec<Value>,
    controls: Vec<Control>,
    wake: Option<Box<dyn Fn() + Send>>,
    ended: Option<Ended>,
}

/// The session now.
struct Live {
    /// The app's connection and the thread that writes to it.
    conn: u64,
    out: Sender<Value>,
    app: String,
    /// The Mac's name for it; new each time it starts there.
    id: u32,
    /// As the app started it, and its latest `instructions`.
    session: Value,
    instructions: Option<Value>,
    /// The app's `context` notes since, and the final turns since (user's, and the coach's as
    /// heard): the newest of each, as much as a rejoin can carry (`keep_newest`).
    notes: Vec<String>,
    said: Vec<Value>,
    lost: bool,
    muted: bool,
    /// Muted for a phone call, and since when.
    call: Option<Instant>,
    /// The app's nudges held during a phone call, and when each came: they go after it.
    held: Vec<(Value, Instant)>,
    heard: Instant,
    /// Tool calls the app has yet to answer, and when each went to it.
    tools: Vec<(String, Instant)>,
    missed: u32,
    surface: Surface,
    show: Option<Show>,
    /// Talking to Violet (call waiting), since.
    aside: Option<Instant>,
    phase: String,
    user: (String, bool),
    coach: String,
}

impl Live {
    fn new(conn: u64, out: Sender<Value>, app: &str, id: u32, session: Value, surface: Surface) -> Live {
        Live {
            conn, out, app: app.to_string(), id, session, instructions: None, notes: Vec::new(), said: Vec::new(),
            lost: false, muted: false, call: None, held: Vec::new(), heard: Instant::now(), tools: Vec::new(), missed: 0,
            surface, show: None, aside: None, phase: "connecting".into(), user: (String::new(), true), coach: String::new(),
        }
    }
}

impl Default for Hub {
    fn default() -> Hub {
        Hub::new()
    }
}

impl Hub {
    pub fn new() -> Hub {
        Hub::with_sys(Arc::new(|line: &str| violet::sys(line)))
    }

    pub fn with_sys(sys: Sys) -> Hub {
        Hub { inner: Arc::new(Mutex::new(State { next_id: 0, ..State::default() })), sys }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Called when there is something to `take` (the main loop's `Msg::Live`).
    pub fn set_wake(&self, wake: impl Fn() + Send + 'static) {
        self.lock().wake = Some(Box::new(wake));
    }

    /// What the main loop has to do: records for the Mac, then voice actions.
    pub fn take(&self) -> (Vec<Value>, Vec<Control>) {
        let mut s = self.lock();
        (std::mem::take(&mut s.to_mac), std::mem::take(&mut s.controls))
    }

    /// The app whose session is up (also while the link is lost).
    pub fn app(&self) -> Option<String> {
        self.lock().live.as_ref().map(|l| l.app.clone())
    }

    pub fn muted(&self) -> bool {
        self.lock().live.as_ref().is_some_and(|l| l.muted)
    }

    /// Where the session now is shown.
    pub fn surface(&self) -> Option<Surface> {
        self.lock().live.as_ref().map(|l| l.surface)
    }

    /// The session as the Agent's screen shows it.
    pub fn view(&self) -> Option<View> {
        let s = self.lock();
        let l = s.live.as_ref()?;
        Some(View {
            app: l.app.clone(), surface: l.surface, phase: l.phase.clone(), muted: l.muted, lost: l.lost, aside: l.aside.is_some(),
            user: l.user.0.clone(), user_final: l.user.1, coach: l.coach.clone(), show: l.show.clone(),
        })
    }

    /// A system command, through the same runtime the checks use (a fake in the tests).
    pub fn sys(&self, line: &str) -> String {
        (self.sys)(line)
    }

    /// How the last session ended (once).
    pub fn take_ended(&self) -> Option<Ended> {
        self.lock().ended.take()
    }

    /// A key of the app's `show` was tapped: the app hears `key` (also while it is behind).
    pub fn key(&self, id: &str) -> bool {
        let s = self.lock();
        let Some(l) = s.live.as_ref() else { return false };
        if !l.show.as_ref().is_some_and(|v| v.keys.iter().any(|(k, _)| k == id)) {
            return false;
        }
        l.out.send(json!({"t": "key", "id": id})).is_ok()
    }

    /// Start (`on`) or end the aside: the session waits while the user talks to Violet. The Mac
    /// hears `live_aside` (it gives the listener to Violet and back; the microphone keeps
    /// streaming throughout), the app `aside`; at its end the coach gets a note of how long it
    /// was. False when nothing changed (no session, the link lost, already so).
    pub fn set_aside(&self, on: bool) -> bool {
        let mut s = self.lock();
        let Some(l) = s.live.as_mut() else { return false };
        if on == l.aside.is_some() || (on && l.lost) {
            return false;
        }
        let since = if on {
            l.aside = Some(Instant::now());
            None
        } else {
            l.aside.take()
        };
        let _ = l.out.send(json!({"t": "aside", "on": on}));
        if !on {
            // (the Mac said `muted` for the session meanwhile: the phone's own mute stands)
            l.phase = if l.muted { "muted" } else { "listening" }.into();
            let _ = l.out.send(json!({"t": "state", "phase": l.phase, "barge_in": false}));
        }
        let (id, lost) = (l.id, l.lost);
        let note = since.map(|t| format!("The user talked to Violet for {} s.", t.elapsed().as_secs().max(1)));
        if let Some(n) = &note {
            l.notes.push(n.clone());
            keep_newest(&mut l.notes);
        }
        // (the Mac gives the coach this note itself when the aside ends; it is kept here only for a rejoin)
        if !lost {
            s.to_mac.push(json!({"t": "live_aside", "id": id, "on": on}));
        }
        s.poke();
        true
    }

    pub fn aside(&self) -> bool {
        self.lock().live.as_ref().is_some_and(|l| l.aside.is_some())
    }

    pub fn set_paired(&self, paired: bool) {
        let mut s = self.lock();
        s.paired = paired;
        if !paired && s.live.is_some() {
            s.end_with(Some(("unpaired", "The phone is no longer paired with a Mac.")), "error", false);
        }
    }

    /// The Mac's hello: it is there, and whether it carries sessions. A session lost on the
    /// way starts again now.
    pub fn hello(&self, live: bool) {
        let mut s = self.lock();
        s.online = true;
        s.live_ok = live;
        let Some(l) = s.live.as_ref() else { return };
        if !live {
            let reason = if l.lost { "lost" } else { "error" };
            let tell = !l.lost;
            s.end_with(Some(("no_live", "Violet Agent on the Mac cannot hold live sessions.")), reason, tell);
        } else if l.lost {
            s.restart();
        }
        s.poke();
    }

    /// `live_available`: the Mac's switch for sessions changed.
    pub fn available(&self, enabled: bool) {
        let mut s = self.lock();
        s.live_ok = enabled;
        if !enabled && s.live.as_ref().is_some_and(|l| !l.lost) {
            s.end_with(Some(("no_live", "Violet Agent on the Mac stopped holding live sessions.")), "error", true);
            s.poke();
        }
    }

    /// The Mac's session is gone: the app hears `lost`, and keeps its connection.
    pub fn lost(&self) {
        let mut s = self.lock();
        s.online = false;
        s.live_ok = false;
        if let Some(l) = s.live.as_mut().filter(|l| !l.lost) {
            l.lost = true;
            l.tools.clear();
            l.missed = 0;
            l.phase = "lost".into();
            // (an aside ends with the link: the Mac that held the session has let it go)
            let aside = l.aside.take().is_some();
            if aside {
                let _ = l.out.send(json!({"t": "aside", "on": false}));
            }
            let _ = l.out.send(json!({"t": "state", "phase": "lost", "barge_in": false}));
            if aside {
                s.controls.push(Control::AsideOff);
                s.poke();
            }
        }
    }

    /// End the session from the phone's side (On-phone mode, the voice gone, the microphone
    /// taken away): the app hears `code`, then `ended {reason}`.
    pub fn abort(&self, code: &str, message: &str, reason: &str) {
        let mut s = self.lock();
        if s.live.is_some() {
            s.end_with(Some((code, message)), reason, true);
            s.poke();
        }
    }

    /// The person ended it (the top edge's End, Home, the power key's menu).
    pub fn end_by_user(&self) {
        let mut s = self.lock();
        if s.live.is_some() {
            s.end_with(None, "user", true);
            s.poke();
        }
    }

    /// The person muted or unmuted on the phone (the power key, the top edge): the Mac and the
    /// app are told. The main loop changes its own microphone itself.
    pub fn phone_mute(&self, on: bool) {
        let mut s = self.lock();
        let Some(l) = s.live.as_mut() else { return };
        l.muted = on;
        l.call = None;
        if l.aside.is_none() {
            l.phase = if on { "muted" } else { "listening" }.into();
        }
        let _ = l.out.send(json!({"t": "state", "phase": if on { "muted" } else { "listening" }, "barge_in": false}));
        let (id, lost) = (l.id, l.lost);
        if !lost {
            s.to_mac.push(json!({"t": "live_mute", "id": id, "on": on}));
        }
        s.release_held(Instant::now());
        s.poke();
    }

    /// The session is lost and waits for the Mac: the microphone stays closed meanwhile (its
    /// words would go to Violet's own conversation there).
    pub fn waiting(&self) -> bool {
        self.lock().live.as_ref().is_some_and(|l| l.lost)
    }

    /// A phone call holds the session: the coach's speech is not played.
    pub fn in_call(&self) -> bool {
        self.lock().live.as_ref().is_some_and(|l| l.call.is_some())
    }

    /// The person spoke over the coach on the phone (a tap): the Mac stops it too.
    pub fn phone_interrupt(&self) {
        let mut s = self.lock();
        let Some(l) = s.live.as_ref().filter(|l| !l.lost) else { return };
        let id = l.id;
        s.to_mac.push(json!({"t": "live_interrupt", "id": id}));
        s.poke();
    }

    /// A `live_*` record from the Mac, for the app: false when it is not the session's now
    /// (an earlier start's, or one from before the link went), and was dropped.
    pub fn from_mac(&self, v: &Value) -> bool {
        let mut s = self.lock();
        let Some(l) = s.live.as_mut() else { return false };
        if v["id"].as_u64() != Some(l.id as u64) || l.lost {
            return false;
        }
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let out = match v["t"].as_str().unwrap_or("") {
            "live_ready" => {
                l.phase = if l.muted { "muted" } else { "listening" }.into();
                json!({"t": "ready", "backend": text("backend"), "voice": text("voice")})
            }
            // (during an aside the Mac says `muted` for the session: not the user's mute, so it
            // is neither shown nor passed on; the aside's end says the phase again)
            "live_state" if l.aside.is_some() && text("phase") == "muted" => return true,
            "live_state" => {
                l.phase = text("phase");
                json!({"t": "state", "phase": text("phase"), "barge_in": v["barge_in"] == true})
            }
            "live_user" => {
                let fin = v["final"] != false;
                l.user = (text("text"), fin);
                if fin && !text("text").trim().is_empty() {
                    l.said.push(json!({"who": "user", "text": text("text")}));
                    keep_newest(&mut l.said);
                }
                json!({"t": "user", "text": text("text"), "final": fin})
            }
            "live_coach" => {
                let fin = v["final"] != false;
                if !text("text").trim().is_empty() {
                    l.coach = text("text");
                }
                if fin && !text("text").trim().is_empty() {
                    l.said.push(json!({"who": "coach", "text": text("text")}));
                    keep_newest(&mut l.said);
                }
                json!({"t": "coach", "text": text("text"), "final": fin, "heard": v["heard"] != false})
            }
            "live_tool" => {
                let call = text("call");
                if text("name") != HANDOFF {
                    l.tools.push((call.clone(), Instant::now()));
                }
                let arguments = if v["arguments"].is_object() { v["arguments"].clone() } else { json!({}) };
                json!({"t": "tool", "id": call, "name": text("name"), "arguments": arguments})
            }
            "live_error" => json!({"t": "error", "code": text("code"), "message": text("message")}),
            "live_ended" => {
                let reason = Some(text("reason")).filter(|r| !r.is_empty()).unwrap_or_else(|| "error".into());
                s.end_with(None, &reason, false);
                s.poke();
                return true;
            }
            _ => return true,
        };
        let _ = l.out.send(out);
        true
    }

    /// Why `app` may not start a session now, as the app's error code and words.
    fn refused(&self, app: &str) -> Option<(&'static str, &'static str)> {
        // Both powers, granted. A built-in app's powers are its image manifest's: it lists no
        // consents at all. A system without the command lets the runtime's own checks stand.
        let consents = (self.sys)(&format!("consents {app}"));
        let answer = |cap: &str| consents.split_whitespace().find_map(|w| w.strip_prefix(cap)?.strip_prefix('=')).map(str::to_string);
        if !consents.starts_with("error") && !consents.trim().is_empty() {
            if answer("mic").as_deref() != Some("allow") {
                return Some(("mic_denied", "The app may not use the microphone (manifest 'caps: llm mic', and the user's yes)."));
            }
            if answer("llm").as_deref() != Some("allow") {
                return Some(("denied", "The app may not use the Agent's model (manifest 'caps: llm', and the user's yes)."));
            }
        }
        if in_front(&self.sys, app) == Some(false) {
            return Some(("not_front", "A session starts only while the app is in front and the phone is unlocked."));
        }
        if phone_call(&self.sys) == Some(true) {
            return Some(("in_call", "Please try again after your call ends."));
        }
        let s = self.lock();
        if !s.paired {
            return Some(("unpaired", "The phone is not paired with a Mac."));
        }
        if !s.online {
            return Some(("unreachable", "The phone is not connected to the Mac."));
        }
        if !s.live_ok {
            return Some(("no_live", "Violet Agent on the Mac cannot hold live sessions (update it, or check Phone apps may ask this model)."));
        }
        None
    }

    /// A new session on connection `out`: the one before it ends (`replaced`).
    fn begin(&self, app: &str, mut session: Value, out: Sender<Value>) -> u64 {
        // (where it is shown is the phone's alone: the Mac is not told)
        let surface = match session.as_object_mut().and_then(|o| o.remove("surface")) {
            Some(v) if v == "agent" => Surface::Agent,
            _ => Surface::App,
        };
        let mut s = self.lock();
        if s.live.is_some() {
            s.end_with(None, "replaced", true);
            // The call goes on for the new one: its End is not the voice's.
            if s.controls.last() == Some(&Control::End) {
                s.controls.pop();
            }
        }
        s.next_conn += 1;
        s.next_id = s.next_id.wrapping_add(1).max(1);
        let (conn, id) = (s.next_conn, s.next_id);
        s.to_mac.push(json!({"t": "live_start", "id": id, "app": app, "session": session}));
        s.controls.push(Control::Begin(app.to_string()));
        s.ended = None;
        s.live = Some(Live::new(conn, out, app, id, session, surface));
        s.poke();
        conn
    }

    /// For the Agent's tests: a session from `app` as if it came on a connection, and what the app hears.
    #[cfg(test)]
    pub(crate) fn test_open(&self, app: &str) -> (u64, mpsc::Receiver<Value>) {
        let (out, rx) = mpsc::channel();
        (self.begin(app, tests::start("Go")["session"].clone(), out), rx)
    }

    /// The same, shown on the Agent's own (purple) screen.
    #[cfg(test)]
    pub(crate) fn test_open_agent(&self, app: &str) -> (u64, mpsc::Receiver<Value>) {
        let (out, rx) = mpsc::channel();
        let mut session = tests::start("Go")["session"].clone();
        session["surface"] = json!("agent");
        (self.begin(app, session, out), rx)
    }

    #[cfg(test)]
    pub(crate) fn test_from_app(&self, conn: u64, v: Value) {
        self.from_app(conn, v.to_string().as_bytes());
    }

    /// For the Agent's tests: the app's connection closed.
    #[cfg(test)]
    pub(crate) fn test_close(&self, conn: u64) {
        self.closed(conn);
    }

    /// For the Agent's tests: the runtime says a phone call is on (or over).
    #[cfg(test)]
    pub(crate) fn test_call(&self, conn: u64, on: bool) {
        self.tick(conn, Instant::now(), Some(on));
    }

    /// The app's connection closed: the session ends with it.
    fn closed(&self, conn: u64) {
        let mut s = self.lock();
        if s.live.as_ref().is_some_and(|l| l.conn == conn) {
            s.end_with(None, "end", true);
            if let Some(e) = s.ended.as_mut() {
                e.gone = true;
            }
            s.poke();
        }
    }

    /// One frame from the app.
    fn from_app(&self, conn: u64, body: &[u8]) {
        let mut s = self.lock();
        let Some(l) = s.live.as_mut().filter(|l| l.conn == conn) else { return };
        l.heard = Instant::now();
        let bad = |l: &Live, message: &str| {
            let _ = l.out.send(json!({"t": "error", "code": "invalid", "message": message}));
        };
        let Ok(v) = serde_json::from_slice::<Value>(body) else { return bad(l, "A frame is not JSON.") };
        if v["t"] == "show" {
            // (the Agent's own screen: an app-surface session's `show` is ignored)
            if l.surface != Surface::Agent {
                return;
            }
            if body.len() > MAX_SHOW {
                let _ = l.out.send(json!({"t": "error", "code": "too_large", "message": "A show is larger than 4 KiB."}));
                return;
            }
            match Show::parse(&v) {
                Ok(show) => l.show = Some(show).filter(|v| !v.is_empty()),
                Err(why) => return bad(l, why),
            }
            s.controls.push(Control::Screen);
            s.poke();
            return;
        }
        let (id, lost) = (l.id, l.lost);
        let up = |s: &mut State, m: Value| {
            if !lost {
                s.to_mac.push(m);
            }
        };
        match v["t"].as_str().unwrap_or("") {
            "heartbeat" => return,
            "tool_result" => {
                let call = v["id"].as_str().unwrap_or("").to_string();
                l.tools.retain(|(c, _)| *c != call);
                l.missed = 0;
                let output = v["output"].as_str().map(str::to_string).unwrap_or_else(|| v["output"].to_string());
                up(&mut s, json!({"t": "live_tool_result", "id": id, "call": call, "output": output, "reply": v["reply"] != false}));
            }
            "nudge" => {
                let Some(text) = v["text"].as_str().filter(|t| !t.trim().is_empty()) else { return bad(l, "A nudge needs text.") };
                let expires = v["expires_ms"].as_u64().unwrap_or(60000).min(600000);
                let mut m = json!({"t": "live_nudge", "id": id, "text": text, "reply": v["reply"] != false, "expires_ms": expires, "urgent": v["urgent"] == true});
                if let Some(key) = v["key"].as_str() {
                    m["key"] = json!(key);
                }
                if l.call.is_some() {
                    // Held until the call is over; a newer one with its key takes its place.
                    l.held.retain(|(h, _)| m["key"].is_null() || h["key"] != m["key"]);
                    l.held.push((m, Instant::now()));
                    return;
                }
                up(&mut s, m);
            }
            "cancel_nudge" => {
                let key = v["key"].as_str().unwrap_or("").to_string();
                l.held.retain(|(h, _)| h["key"] != json!(key));
                up(&mut s, json!({"t": "live_cancel_nudge", "id": id, "key": key}));
            }
            "context" => {
                let Some(text) = v["text"].as_str() else { return bad(l, "A context note needs text.") };
                l.notes.push(text.to_string());
                keep_newest(&mut l.notes);
                up(&mut s, json!({"t": "live_context", "id": id, "text": text}));
            }
            "instructions" => {
                let tools = match check_tools(&v["tools"]) {
                    Ok(t) => t,
                    Err(why) => return bad(l, why),
                };
                let Some(system) = v["system"].as_str() else { return bad(l, "Instructions need a system prompt.") };
                let mut i = json!({"system": system, "tools": tools, "persona": v["persona"].as_str().unwrap_or("")});
                if let Some(k) = v["kickoff"].as_str() {
                    i["kickoff"] = json!(k);
                }
                l.instructions = Some(i.clone());
                i["t"] = json!("live_instructions");
                i["id"] = json!(id);
                up(&mut s, i);
            }
            "mute" => {
                let on = v["on"] == true;
                l.muted = on;
                l.call = None;
                s.controls.push(Control::Mute(on));
                up(&mut s, json!({"t": "live_mute", "id": id, "on": on}));
                s.release_held(Instant::now());
            }
            "interrupt" => {
                s.controls.push(Control::Interrupt);
                up(&mut s, json!({"t": "live_interrupt", "id": id}));
            }
            "end" => s.end_with(None, "end", true),
            "session" | "session_part" => return bad(l, "The session has started; a new one needs a new connection."),
            _ => return bad(l, "An unknown frame."),
        }
        s.poke();
    }

    /// The clock, when the app has been quiet: false once `conn` is not the session.
    fn tick(&self, conn: u64, now: Instant, call: Option<bool>) -> bool {
        let mut s = self.lock();
        let Some(l) = s.live.as_mut().filter(|l| l.conn == conn) else { return false };
        let late = l.tools.iter().filter(|(_, at)| now.saturating_duration_since(*at) >= TOOL_ANSWER).count() as u32;
        l.tools.retain(|(_, at)| now.saturating_duration_since(*at) < TOOL_ANSWER);
        l.missed += late;
        if now.saturating_duration_since(l.heard) >= FROZEN || l.missed >= MISSED_TOOLS {
            s.end_with(None, "frozen", true);
            s.poke();
            return false;
        }
        // A phone call mutes the microphone and holds the coach; after it the coach is told.
        let (id, lost) = (l.id, l.lost);
        match (call, l.call) {
            (Some(true), None) if !l.muted => {
                l.muted = true;
                l.call = Some(now);
                let _ = l.out.send(json!({"t": "state", "phase": "muted", "barge_in": false}));
                s.controls.push(Control::Mute(true));
                s.controls.push(Control::Interrupt);
                if !lost {
                    s.to_mac.push(json!({"t": "live_mute", "id": id, "on": true}));
                    s.to_mac.push(json!({"t": "live_interrupt", "id": id}));
                    s.to_mac.push(json!({"t": "live_context", "id": id, "text": "The user is on a phone call; the microphone is off until it ends."}));
                }
                s.poke();
            }
            (Some(false), Some(since)) => {
                l.muted = false;
                l.call = None;
                let _ = l.out.send(json!({"t": "state", "phase": "listening", "barge_in": false}));
                s.controls.push(Control::Mute(false));
                if !lost {
                    let minutes = (now.saturating_duration_since(since).as_secs() + 30) / 60;
                    let away = if minutes <= 1 { "a minute".to_string() } else { format!("{minutes} minutes") };
                    s.to_mac.push(json!({"t": "live_mute", "id": id, "on": false}));
                    s.to_mac.push(json!({"t": "live_nudge", "id": id, "text": format!("The phone call is over. The user was away for {away}."),
                        "reply": true, "key": "phone_call", "expires_ms": 60000, "urgent": false}));
                }
                s.release_held(now);
                s.poke();
            }
            _ => {}
        }
        true
    }
}

impl State {
    fn poke(&self) {
        if let Some(w) = &self.wake {
            w();
        }
    }

    /// The session ends: the app hears why (`error`, then `ended`) and its connection closes
    /// once that is written; the Mac is told when `tell` and it knows the session.
    fn end_with(&mut self, error: Option<(&str, &str)>, reason: &str, tell: bool) {
        let Some(l) = self.live.take() else { return };
        if l.aside.is_some() {
            let _ = l.out.send(json!({"t": "aside", "on": false}));
        }
        if let Some((code, message)) = error {
            let _ = l.out.send(json!({"t": "error", "code": code, "message": message}));
        }
        self.ended = Some(Ended { app: l.app.clone(), surface: l.surface, reason: reason.to_string(), gone: reason == "frozen" });
        let _ = l.out.send(json!({"t": "ended", "reason": reason}));
        if tell && !l.lost {
            self.to_mac.push(json!({"t": "live_end", "id": l.id}));
        }
        self.controls.push(Control::End);
    }

    /// The nudges held for a phone call go to the Mac now, each with the time it has left;
    /// those that expired meanwhile, or any while the link is lost, are dropped.
    fn release_held(&mut self, now: Instant) {
        let Some(l) = self.live.as_mut() else { return };
        let (id, lost) = (l.id, l.lost);
        for (mut m, at) in std::mem::take(&mut l.held) {
            let waited = now.saturating_duration_since(at).as_millis() as u64;
            let left = m["expires_ms"].as_u64().unwrap_or(0).saturating_sub(waited);
            if lost || left == 0 {
                continue;
            }
            m["id"] = json!(id);
            m["expires_ms"] = json!(left);
            self.to_mac.push(m);
        }
    }

    /// Start the lost session again on a Mac that is back.
    fn restart(&mut self) {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = self.next_id;
        let Some(l) = self.live.as_mut() else { return };
        l.id = id;
        l.lost = false;
        l.heard = Instant::now();
        let session = resumed(l);
        let (app, muted) = (l.app.clone(), l.muted);
        self.to_mac.push(json!({"t": "live_start", "id": id, "app": app, "session": session}));
        if muted {
            self.to_mac.push(json!({"t": "live_mute", "id": id, "on": true}));
        }
        self.controls.push(Control::Resume);
    }
}

/// Whether `app` is in front of an open phone: `front session` answers "ok NAME locked|unlocked";
/// a system without it, `front`: "ok NAME", or "error unavailable" while the phone is locked,
/// covered or asleep. None: the system cannot say (the session may start).
fn in_front(sys: &Sys, app: &str) -> Option<bool> {
    let answer = sys("front session");
    match answer.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["ok", name, "unlocked"] => return Some(*name == app),
        ["ok", _, "locked"] => return Some(false),
        _ => {}
    }
    let answer = sys("front");
    match answer.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["ok", name] => Some(*name == app),
        ["error", "unavailable"] => Some(false),
        _ => None,
    }
}

/// Whether a phone call is on (`front phone_call`: "ok yes|no"); None: the system cannot say.
fn phone_call(sys: &Sys) -> Option<bool> {
    match sys("front phone_call").trim() {
        "ok yes" => Some(true),
        "ok no" => Some(false),
        _ => None,
    }
}

/// The session as it stands now, to start again: the latest prompt and tools, the notes and
/// the turns since, `resume: true`. Past the limit, the oldest of the notes or the turns
/// (whichever takes more room) go first.
fn resumed(l: &Live) -> Value {
    let mut s = l.session.clone();
    if let Some(i) = &l.instructions {
        for k in ["system", "tools", "persona", "kickoff"] {
            if !i[k].is_null() {
                s[k] = i[k].clone();
            }
        }
    }
    let history: Vec<Value> = s["history"].as_array().cloned().unwrap_or_default().into_iter().chain(l.said.iter().cloned()).collect();
    let context = s["context"].as_array().cloned();
    let notes: Vec<Value> = l.notes.iter().map(|n| json!(n)).collect();
    s["resume"] = json!(true);
    let (mut h, mut n) = (&history[..], &notes[..]);
    loop {
        s["history"] = json!(h);
        if let Some(c) = &context {
            s["context"] = json!(c.iter().chain(n).collect::<Vec<_>>());
        }
        if s.to_string().len() <= MAX_SESSION || (h.is_empty() && n.is_empty()) {
            return s;
        }
        let size = |x: &[Value]| x.iter().map(|v| v.to_string().len()).sum::<usize>();
        if !h.is_empty() && (n.is_empty() || size(h) >= size(n)) {
            h = &h[(h.len() / 8).max(1)..];
        } else {
            n = &n[(n.len() / 8).max(1)..];
        }
    }
}

/// Keep only the newest of `list` that a rejoin's 256 KiB could carry.
fn keep_newest<T: Bytes>(list: &mut Vec<T>) {
    let mut total: usize = list.iter().map(Bytes::bytes).sum();
    let mut drop = 0;
    while total > MAX_SESSION && drop < list.len() {
        total -= list[drop].bytes();
        drop += 1;
    }
    list.drain(..drop);
}

/// Roughly the room an entry takes in a rejoin's session.
trait Bytes {
    fn bytes(&self) -> usize;
}

impl Bytes for String {
    fn bytes(&self) -> usize {
        self.len() + 3
    }
}

impl Bytes for Value {
    fn bytes(&self) -> usize {
        self["text"].as_str().map_or(0, str::len) + 24
    }
}

/// Tools as the Mac takes them: each with a name, a description and a JSON Schema object.
fn check_tools(v: &Value) -> Result<Vec<Value>, &'static str> {
    let Some(list) = v.as_array() else { return Err("The tools must be a list.") };
    list.iter()
        .map(|t| match (t["name"].as_str(), t["parameters"].is_object()) {
            (Some(name), true) if !name.trim().is_empty() => Ok(json!({
                "name": name, "description": t["description"].as_str().unwrap_or(""), "parameters": t["parameters"]})),
            _ => Err("Each tool needs a name and a JSON Schema object as its parameters."),
        })
        .collect()
}

/// The start, put together from its frames and checked: what the Mac is sent.
#[derive(Default)]
pub struct Assembly {
    system: String,
    lists: [Vec<Value>; 3],
    head: Map<String, Value>,
    bytes: usize,
    pub more: bool,
}

const LISTS: [&str; 3] = ["context", "history", "tools"];

impl Assembly {
    /// The first frame's `session` object.
    pub fn first(v: &Value, bytes: usize) -> Result<Assembly, (&'static str, &'static str)> {
        let Some(s) = v["session"].as_object() else { return Err(("invalid", "The session must be an object.")) };
        let mut a = Assembly { bytes, ..Assembly::default() };
        for k in ["kickoff", "persona", "voice", "turn", "resume", "surface"] {
            if let Some(x) = s.get(k) {
                a.head.insert(k.into(), x.clone());
            }
        }
        a.part(&Value::Object(s.clone()), 0)?;
        Ok(a)
    }

    /// A frame's strings and lists, appended.
    pub fn part(&mut self, v: &Value, bytes: usize) -> Result<(), (&'static str, &'static str)> {
        self.bytes += bytes;
        if self.bytes > MAX_SESSION {
            return Err(("too_large", "The session is larger than 256 KiB."));
        }
        match &v["system"] {
            Value::Null => {}
            Value::String(s) => self.system.push_str(s),
            _ => return Err(("invalid", "The system prompt must be text.")),
        }
        for (k, name) in LISTS.iter().enumerate() {
            match &v[*name] {
                Value::Null => {}
                Value::Array(items) => self.lists[k].extend(items.iter().cloned()),
                _ => return Err(("invalid", "context, history and tools must be lists.")),
            }
        }
        self.more = v["more"] == true;
        Ok(())
    }

    /// The whole session, checked.
    pub fn finish(self) -> Result<Value, (&'static str, &'static str)> {
        let [context, history, tools] = self.lists;
        if context.iter().any(|c| !c.is_string()) {
            return Err(("invalid", "Each context note must be text."));
        }
        if history.iter().any(|h| !matches!(h["who"].as_str(), Some("user" | "coach")) || !h["text"].is_string()) {
            return Err(("invalid", "Each history entry needs who (user or coach) and text."));
        }
        let history: Vec<Value> = history.iter().map(|h| json!({"who": h["who"], "text": h["text"]})).collect();
        let tools = check_tools(&Value::Array(tools)).map_err(|why| ("invalid", why))?;
        let text = |k: &str| self.head.get(k).and_then(Value::as_str);
        let Some(kickoff) = text("kickoff").filter(|k| !k.trim().is_empty()) else {
            return Err(("invalid", "The session needs a kickoff: the coach speaks first."));
        };
        let mut out = json!({
            "system": self.system, "context": context, "history": history, "tools": tools,
            "kickoff": kickoff, "persona": text("persona").unwrap_or(""), "resume": self.head.get("resume") == Some(&json!(true)),
        });
        match self.head.get("surface") {
            None | Some(Value::Null) => {}
            Some(v) if v == "app" => {}
            Some(v) if v == "agent" => out["surface"] = json!("agent"),
            _ => return Err(("invalid", "The surface must be app or agent.")),
        }
        match self.head.get("voice") {
            None | Some(Value::Null) => {}
            Some(Value::String(v)) if v.len() <= 64 => out["voice"] = json!(v),
            _ => return Err(("invalid", "The voice must be a voice's name.")),
        }
        match self.head.get("turn") {
            None | Some(Value::Null) => {}
            Some(t) if t.is_object() => {
                let words = |k: &str| -> Option<Vec<Value>> {
                    match &t[k] {
                        Value::Null => Some(Vec::new()),
                        Value::Array(w) if w.iter().all(Value::is_string) => Some(w.clone()),
                        _ => None,
                    }
                };
                let (Some(holds), Some(back)) = (words("holds"), words("backchannels")) else {
                    return Err(("invalid", "Turn rules are lists of words."));
                };
                out["turn"] = json!({"holds": holds, "backchannels": back, "merge": t["merge"] == true});
            }
            _ => return Err(("invalid", "Turn rules must be an object.")),
        }
        Ok(out)
    }
}

/// Frames from a connection read with a short timeout: whole frames as they complete, `None`
/// at each timeout. A frame over the limit is skipped and reported as `Err(Some(len))`.
struct Frames {
    buf: Vec<u8>,
    skip: usize,
}

enum Read1 {
    Frame(Vec<u8>),
    TooLarge,
    Idle,
    Closed,
}

impl Frames {
    fn next(&mut self, r: &mut impl Read) -> Read1 {
        loop {
            if self.skip > 0 {
                let n = self.skip.min(self.buf.len());
                self.buf.drain(..n);
                self.skip -= n;
            }
            if self.skip == 0 && self.buf.len() >= 4 {
                let n = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
                if n > MAX_FRAME {
                    self.buf.drain(..4);
                    self.skip = n;
                    return Read1::TooLarge;
                }
                if self.buf.len() >= 4 + n {
                    let body = self.buf[4..4 + n].to_vec();
                    self.buf.drain(..4 + n);
                    return Read1::Frame(body);
                }
            }
            let mut chunk = [0u8; 16 << 10];
            match r.read(&mut chunk) {
                Ok(0) => return Read1::Closed,
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => return Read1::Idle,
                Err(_) => return Read1::Closed,
            }
        }
    }
}

fn write_frame(w: &mut impl Write, v: &Value) -> bool {
    let body = v.to_string();
    let mut out = Vec::with_capacity(body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body.as_bytes());
    w.write_all(&out).is_ok()
}

/// Refuse a session on its connection: the error, then `ended`.
pub fn refuse(s: &mut impl Write, code: &str, message: &str) {
    let reason = if matches!(code, "mic_denied" | "denied") { "denied" } else { "error" };
    write_frame(s, &json!({"t": "error", "code": code, "message": message}));
    write_frame(s, &json!({"t": "ended", "reason": reason}));
}

/// Serve one app's session connection: `first` is its first frame (`{"session": ...}`,
/// `bytes` long), already read by llm.rs. Returns when the session is over.
pub fn serve(mut s: TcpStream, app: String, first: Value, bytes: usize, hub: Hub) {
    if s.set_read_timeout(Some(TICK)).is_err() {
        return;
    }
    let mut frames = Frames { buf: Vec::new(), skip: 0 };
    let session = match assemble(&mut s, &mut frames, &first, bytes) {
        Ok(v) => v,
        Err((code, message)) => return refuse(&mut s, code, message),
    };
    if let Some((code, message)) = hub.refused(&app) {
        println!("agent: session from {app} refused: {code}");
        return refuse(&mut s, code, message);
    }
    let Ok(mut writer) = s.try_clone() else { return };
    let (out, queue) = mpsc::channel::<Value>();
    // The app's frames go out in order from here; when the session is over and the last is
    // written, the connection closes (which also ends the read below).
    let written = std::thread::Builder::new().name("agent-session-write".into()).spawn(move || {
        for v in queue {
            if !write_frame(&mut writer, &v) {
                break;
            }
        }
        let _ = writer.shutdown(Shutdown::Both);
    });
    if written.is_err() {
        return refuse(&mut s, "failed", "The Agent could not start the session.");
    }
    println!("agent: live session from {app} ({} bytes)", session.to_string().len());
    let conn = hub.begin(&app, session, out);
    watch(&mut s, &mut frames, &hub, conn);
}

/// Put the start together from its frames.
fn assemble(s: &mut impl Read, frames: &mut Frames, first: &Value, bytes: usize) -> Result<Value, (&'static str, &'static str)> {
    if bytes > MAX_FRAME {
        return Err(("too_large", "A frame is larger than 60 KiB."));
    }
    let mut a = Assembly::first(first, bytes)?;
    let mut since = Instant::now();
    while a.more {
        match frames.next(s) {
            Read1::Frame(body) => {
                let v: Value = serde_json::from_slice(&body).map_err(|_| ("invalid", "A frame is not JSON."))?;
                if v["t"] != "session_part" {
                    return Err(("invalid", "The session is not finished: session_part frames come next."));
                }
                a.part(&v, body.len())?;
                since = Instant::now();
            }
            Read1::TooLarge => return Err(("too_large", "A frame is larger than 60 KiB.")),
            Read1::Idle if since.elapsed() < FROZEN => {}
            Read1::Idle | Read1::Closed => return Err(("invalid", "The session ended before all of it came.")),
        }
    }
    a.finish()
}

/// Read the app's frames until the session is over.
fn watch(s: &mut impl Read, frames: &mut Frames, hub: &Hub, conn: u64) {
    let mut asked = Instant::now() - CALL_EVERY;
    let mut call = None;
    loop {
        match frames.next(s) {
            Read1::Frame(body) => hub.from_app(conn, &body),
            Read1::TooLarge => {
                let mut st = hub.lock();
                if let Some(l) = st.live.as_mut().filter(|l| l.conn == conn) {
                    l.heard = Instant::now();
                    let _ = l.out.send(json!({"t": "error", "code": "too_large", "message": "A frame is larger than 60 KiB."}));
                }
            }
            Read1::Closed => return hub.closed(conn),
            Read1::Idle => {}
        }
        let now = Instant::now();
        if now.saturating_duration_since(asked) >= CALL_EVERY {
            asked = now;
            call = phone_call(&hub.sys);
        }
        if !hub.tick(conn, now, call) {
            return;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A hub whose runtime says `answers` to each command (the rest: nothing).
    pub(crate) fn hub(answers: &[(&str, &str)]) -> Hub {
        let answers: Vec<(String, String)> = answers.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let answers = Arc::new(Mutex::new(answers));
        Hub::with_sys(Arc::new(move |line: &str| {
            answers.lock().unwrap().iter().find(|(k, _)| k == line).map_or(String::new(), |(_, v)| v.clone())
        }))
    }

    /// A hub as `hub`, and every command it gave the runtime.
    pub(crate) fn hub_log(answers: &[(&str, &str)]) -> (Hub, Arc<Mutex<Vec<String>>>) {
        let answers: Vec<(String, String)> = answers.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = log.clone();
        let h = Hub::with_sys(Arc::new(move |line: &str| {
            seen.lock().unwrap().push(line.to_string());
            answers.iter().find(|(k, _)| k == line).map_or(String::new(), |(_, v)| v.clone())
        }));
        (h, log)
    }

    pub(crate) fn current_id(h: &Hub) -> u32 {
        h.lock().live.as_ref().unwrap().id
    }

    pub(crate) fn online(h: &Hub) {
        h.set_paired(true);
        h.hello(true);
    }

    fn frame(v: &Value) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame(&mut out, v);
        out
    }

    fn read(r: &mut TcpStream) -> Option<Value> {
        r.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        crate::llm::read_frame(r, 1 << 20).ok().map(|b| serde_json::from_slice(&b).unwrap())
    }

    pub(crate) fn start(kickoff: &str) -> Value {
        json!({"session": {"system": "You coach.", "context": ["User memory:\nnone"], "history": [{"who": "user", "text": "hi"}],
            "tools": [{"name": "log_set", "description": "Log", "parameters": {"type": "object"}}], "kickoff": kickoff, "persona": "live"}})
    }

    /// An app connected to `serve` on a thread: (the app's end, the thread).
    fn connect(hub: &Hub, app: &str, first: Value, rest: &[Value]) -> (TcpStream, std::thread::JoinHandle<()>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut phone = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (agent, _) = l.accept().unwrap();
        for v in rest {
            phone.write_all(&frame(v)).unwrap();
        }
        let (h, app, bytes) = (hub.clone(), app.to_string(), first.to_string().len());
        let t = std::thread::spawn(move || serve(agent, app, first, bytes, h));
        (phone, t)
    }

    fn wait_for(hub: &Hub, what: impl Fn(&(Vec<Value>, Vec<Control>)) -> bool) -> (Vec<Value>, Vec<Control>) {
        let until = Instant::now() + Duration::from_secs(3);
        let mut all = (Vec::new(), Vec::new());
        loop {
            let (m, c) = hub.take();
            all.0.extend(m);
            all.1.extend(c);
            if what(&all) || Instant::now() > until {
                return all;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_session_in_parts_is_put_together_and_checked() {
        let mut a = Assembly::first(&json!({"session": {"system": "ab", "tools": [], "kickoff": "Go", "persona": "p", "more": true,
            "voice": "nova", "turn": {"holds": ["wait"], "merge": true}}}), 100).unwrap();
        assert!(a.more);
        a.part(&json!({"t": "session_part", "system": "cd", "context": ["x"], "more": true}), 100).unwrap();
        a.part(&json!({"t": "session_part", "history": [{"who": "coach", "text": "hey", "extra": 1}], "more": false}), 100).unwrap();
        assert!(!a.more);
        let v = a.finish().unwrap();
        assert_eq!(v, json!({"system": "abcd", "context": ["x"], "history": [{"who": "coach", "text": "hey"}], "tools": [],
            "kickoff": "Go", "persona": "p", "resume": false, "voice": "nova", "turn": {"holds": ["wait"], "backchannels": [], "merge": true}}));
        for bad in [
            json!({"session": {"kickoff": ""}}),
            json!({"session": {"kickoff": "k", "system": 3}}),
            json!({"session": {"kickoff": "k", "context": [1]}}),
            json!({"session": {"kickoff": "k", "history": [{"who": "violet", "text": "x"}]}}),
            json!({"session": {"kickoff": "k", "tools": [{"name": "t", "parameters": []}]}}),
            json!({"session": {"kickoff": "k", "turn": {"holds": "wait"}}}),
            json!({"session": "x"}),
        ] {
            let r = Assembly::first(&bad, 10).and_then(Assembly::finish);
            assert_eq!(r.err().map(|e| e.0), Some("invalid"), "{bad}");
        }
        let mut big = Assembly::first(&start("k"), MAX_SESSION - 10).unwrap();
        assert_eq!(big.part(&json!({}), 11).unwrap_err().0, "too_large");
    }

    #[test]
    fn frames_are_read_whole_and_a_large_one_is_skipped() {
        let big = vec![b'x'; MAX_FRAME + 1];
        let mut wire = frame(&json!({"t": "heartbeat"}));
        wire.extend_from_slice(&((big.len()) as u32).to_le_bytes());
        wire.extend_from_slice(&big);
        wire.extend(frame(&json!({"t": "end"})));
        let mut r = io::Cursor::new(wire);
        let mut f = Frames { buf: Vec::new(), skip: 0 };
        assert!(matches!(f.next(&mut r), Read1::Frame(b) if b == br#"{"t":"heartbeat"}"#));
        assert!(matches!(f.next(&mut r), Read1::TooLarge));
        assert!(matches!(f.next(&mut r), Read1::Frame(b) if b == br#"{"t":"end"}"#));
        assert!(matches!(f.next(&mut r), Read1::Closed));
    }

    #[test]
    fn a_session_is_refused_for_each_reason() {
        let cases: &[(&[(&str, &str)], bool, &str, &str)] = &[
            (&[("consents trainer", "llm=allow mic=ask")], true, "mic_denied", "denied"),
            (&[("consents trainer", "llm=allow")], true, "mic_denied", "denied"),
            (&[("consents trainer", "llm=deny mic=allow")], true, "denied", "denied"),
            (&[("front session", "ok notes unlocked")], true, "not_front", "error"),
            (&[("front session", "ok trainer locked")], true, "not_front", "error"),
            (&[("front", "ok notes")], true, "not_front", "error"),
            (&[("front", "error unavailable")], true, "not_front", "error"),
            (&[("front phone_call", "ok yes")], true, "in_call", "error"),
            (&[], false, "unpaired", "error"),
        ];
        for (answers, paired, code, reason) in cases {
            let h = hub(answers);
            if *paired {
                online(&h);
            }
            let (mut app, t) = connect(&h, "trainer", start("Go"), &[]);
            assert_eq!(read(&mut app).unwrap()["code"], *code, "{answers:?}");
            assert_eq!(read(&mut app).unwrap(), json!({"t": "ended", "reason": reason}));
            t.join().unwrap();
            assert!(h.app().is_none() && h.take().0.is_empty());
        }
        let h = hub(&[]);
        h.set_paired(true);
        let (mut app, _) = connect(&h, "trainer", start("Go"), &[]);
        assert_eq!(read(&mut app).unwrap()["code"], "unreachable");
        h.hello(false);
        let (mut app, _) = connect(&h, "trainer", start("Go"), &[]);
        assert_eq!(read(&mut app).unwrap()["code"], "no_live", "a Mac without live sessions");
    }

    #[test]
    fn a_session_relays_both_ways_and_ends() {
        // A built-in app (no consents), in front of an open phone, no call.
        let h = hub(&[("consents trainer", ""), ("front session", "ok trainer unlocked"), ("front", "error unavailable"), ("front phone_call", "ok no")]);
        online(&h);
        let mut first = start("Go");
        first["session"]["more"] = json!(true);
        let part = json!({"t": "session_part", "context": ["plan"], "more": false});
        let (mut app, t) = connect(&h, "trainer", first, &[part]);
        let (to_mac, controls) = wait_for(&h, |(m, _)| !m.is_empty());
        assert_eq!(controls, [Control::Begin("trainer".into())]);
        let id = to_mac[0]["id"].as_u64().unwrap();
        assert_eq!(to_mac[0]["t"], "live_start");
        assert_eq!(to_mac[0]["session"]["context"], json!(["User memory:\nnone", "plan"]));
        assert_eq!(h.app().as_deref(), Some("trainer"));

        h.from_mac(&json!({"t": "live_ready", "id": id, "backend": "codex", "voice": "nova"}));
        h.from_mac(&json!({"t": "live_ready", "id": id + 7, "backend": "other"}));
        h.from_mac(&json!({"t": "live_tool", "id": id, "call": "c1", "name": "log_set", "arguments": {"reps": 8}}));
        assert_eq!(read(&mut app).unwrap(), json!({"t": "ready", "backend": "codex", "voice": "nova"}));
        assert_eq!(read(&mut app).unwrap(), json!({"t": "tool", "id": "c1", "name": "log_set", "arguments": {"reps": 8}}));
        for v in [json!({"t": "tool_result", "id": "c1", "output": "Logged", "reply": false}), json!({"t": "mute", "on": true}),
                  json!({"t": "nudge", "text": "Rest is over", "key": "rest"}), json!({"t": "bogus"})] {
            app.write_all(&frame(&v)).unwrap();
        }
        assert_eq!(read(&mut app).unwrap()["code"], "invalid", "an unknown frame is an error, not the end");
        let (to_mac, controls) = wait_for(&h, |(m, _)| m.len() >= 3);
        assert_eq!(to_mac[0], json!({"t": "live_tool_result", "id": id, "call": "c1", "output": "Logged", "reply": false}));
        assert_eq!(to_mac[1], json!({"t": "live_mute", "id": id, "on": true}));
        assert_eq!(to_mac[2], json!({"t": "live_nudge", "id": id, "text": "Rest is over", "reply": true, "key": "rest", "expires_ms": 60000, "urgent": false}));
        assert_eq!(controls, [Control::Mute(true)]);
        assert!(h.muted());

        app.write_all(&frame(&json!({"t": "end"}))).unwrap();
        assert_eq!(read(&mut app).unwrap(), json!({"t": "ended", "reason": "end"}));
        assert!(read(&mut app).is_none(), "the Agent closes after the last frame");
        t.join().unwrap();
        let (to_mac, controls) = h.take();
        assert_eq!((to_mac, controls), (vec![json!({"t": "live_end", "id": id})], vec![Control::End]));
    }

    #[test]
    fn a_new_session_replaces_the_one_before() {
        let h = hub(&[]);
        online(&h);
        let (mut first, t1) = connect(&h, "trainer", start("Go"), &[]);
        wait_for(&h, |(_, c)| !c.is_empty());
        let (_second, _t2) = connect(&h, "notes", start("Hi"), &[]);
        let (to_mac, controls) = wait_for(&h, |(m, _)| m.len() >= 2);
        assert_eq!(read(&mut first).unwrap(), json!({"t": "ended", "reason": "replaced"}));
        t1.join().unwrap();
        assert_eq!(to_mac.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["live_end", "live_start"]);
        assert_eq!(controls, [Control::Begin("notes".into())], "the call goes on for the new app");
        assert_eq!(h.app().as_deref(), Some("notes"));
    }

    #[test]
    fn a_quiet_app_or_two_unanswered_tools_end_it_as_frozen() {
        let h = hub(&[]);
        online(&h);
        let (out, _rx) = mpsc::channel();
        let conn = h.begin("trainer", json!({}), out);
        let now = Instant::now();
        assert!(h.tick(conn, now + FROZEN - Duration::from_secs(1), None));
        assert!(!h.tick(conn, now + FROZEN, None));
        assert!(h.take().0.iter().any(|m| m["t"] == "live_end"));

        let (out, rx) = mpsc::channel();
        let conn = h.begin("trainer", json!({}), out);
        let id = h.take().0[0]["id"].clone();
        for call in ["a", "b"] {
            h.from_mac(&json!({"t": "live_tool", "id": id, "call": call, "name": "log_set", "arguments": {}}));
        }
        h.from_mac(&json!({"t": "live_tool", "id": id, "call": "h", "name": HANDOFF, "arguments": {}}));
        h.from_app(conn, br#"{"t":"tool_result","id":"a","output":"ok"}"#);
        let now = Instant::now();
        assert!(h.tick(conn, now + TOOL_ANSWER, None), "one miss is not enough (and the handoff does not count)");
        h.from_mac(&json!({"t": "live_tool", "id": id, "call": "c", "name": "log_set", "arguments": {}}));
        assert!(!h.tick(conn, Instant::now() + TOOL_ANSWER, None));
        assert_eq!(rx.try_iter().last().unwrap(), json!({"t": "ended", "reason": "frozen"}));
    }

    #[test]
    fn a_lost_link_keeps_the_app_and_starts_again_with_what_was_said() {
        let h = hub(&[]);
        online(&h);
        let (out, rx) = mpsc::channel();
        let conn = h.begin("trainer", start("Go")["session"].clone(), out);
        let id = h.take().0[0]["id"].as_u64().unwrap();
        h.from_mac(&json!({"t": "live_user", "id": id, "text": "did ten", "final": true}));
        h.from_mac(&json!({"t": "live_user", "id": id, "text": "did", "final": false}));
        h.from_mac(&json!({"t": "live_coach", "id": id, "text": "Nice, ten", "final": true, "heard": true}));
        h.from_app(conn, br#"{"t":"context","text":"Muted by the user."}"#);
        h.from_app(conn, br#"{"t":"instructions","system":"Plan now.","tools":[],"persona":"planner","kickoff":"Say hi"}"#);
        h.from_app(conn, br#"{"t":"mute","on":true}"#);
        h.take();
        h.lost();
        h.from_app(conn, br#"{"t":"nudge","text":"later"}"#);
        h.from_mac(&json!({"t": "live_coach", "id": id, "text": "late", "final": true}));
        assert!(h.take().0.is_empty(), "nothing goes to a Mac that is not there");
        assert!(rx.try_iter().any(|v| v == json!({"t": "state", "phase": "lost", "barge_in": false})));
        assert_eq!(h.app().as_deref(), Some("trainer"), "the app keeps its session");

        h.hello(true);
        let (to_mac, controls) = h.take();
        assert_eq!(controls, [Control::Resume]);
        let s = &to_mac[0]["session"];
        assert_eq!((to_mac[0]["t"].as_str(), s["resume"].as_bool(), s["system"].as_str(), s["kickoff"].as_str(), s["persona"].as_str()),
            (Some("live_start"), Some(true), Some("Plan now."), Some("Say hi"), Some("planner")));
        assert_eq!(s["history"], json!([{"who": "user", "text": "hi"}, {"who": "user", "text": "did ten"}, {"who": "coach", "text": "Nice, ten"}]));
        assert_eq!(s["context"], json!(["User memory:\nnone", "Muted by the user."]));
        assert_eq!(to_mac[1], json!({"t": "live_mute", "id": to_mac[0]["id"], "on": true}), "still muted on the Mac that is back");
        assert_ne!(to_mac[0]["id"].as_u64(), Some(id));
        h.from_mac(&json!({"t": "live_ready", "id": id, "backend": "codex"}));
        assert!(rx.try_iter().next().is_none(), "the earlier start's records are not this one's");
    }

    #[test]
    fn the_resumed_history_keeps_to_the_limit() {
        let (out, _rx) = mpsc::channel();
        let said: Vec<Value> = (0..400).map(|i| json!({"who": "user", "text": format!("{i} {}", "w".repeat(1000))})).collect();
        let mut l = Live::new(1, out, "t", 1, start("Go")["session"].clone(), Surface::App);
        l.said = said;
        l.lost = true;
        let s = resumed(&l);
        assert!(s.to_string().len() <= MAX_SESSION);
        let h = s["history"].as_array().unwrap();
        assert!(h.last().unwrap()["text"].as_str().unwrap().starts_with("399 "), "the newest turns stay");
    }

    #[test]
    fn the_notes_and_turns_kept_for_a_rejoin_stay_bounded_and_keep_the_newest_of_both() {
        let h = hub(&[]);
        online(&h);
        let (out, _rx) = mpsc::channel();
        // A large start: a rejoin with every note would not fit, even with no history at all.
        let mut session = start("Go")["session"].clone();
        session["system"] = json!("s".repeat(200 << 10));
        let conn = h.begin("trainer", session, out);
        let id = h.take().0[0]["id"].as_u64().unwrap();
        for i in 0..200 {
            h.from_app(conn, json!({"t": "context", "text": format!("note {i} {}", "n".repeat(4000))}).to_string().as_bytes());
            h.from_mac(&json!({"t": "live_user", "id": id, "text": format!("turn {i} {}", "u".repeat(1000)), "final": true}));
        }
        {
            let st = h.lock();
            let l = st.live.as_ref().unwrap();
            assert!(l.notes.iter().map(String::len).sum::<usize>() <= MAX_SESSION, "the notes kept are bounded");
            assert!(l.said.iter().map(|v| v["text"].as_str().unwrap().len()).sum::<usize>() <= MAX_SESSION, "the turns too");
        }
        h.take();
        h.lost();
        h.hello(true);
        let s = &h.take().0[0]["session"];
        assert!(s.to_string().len() <= MAX_SESSION, "the rejoin fits");
        let (context, history) = (s["context"].as_array().unwrap(), s["history"].as_array().unwrap());
        assert_eq!(context[0], "User memory:\nnone", "the app's own context stays");
        assert!(context.last().unwrap().as_str().unwrap().starts_with("note 199 "), "the newest note stays");
        assert!(history.last().unwrap()["text"].as_str().unwrap().starts_with("turn 199 "), "the newest turn stays");
    }

    #[test]
    fn a_phone_call_holds_the_apps_nudges_until_it_is_over() {
        let h = hub(&[]);
        online(&h);
        let (out, _rx) = mpsc::channel();
        let conn = h.begin("trainer", json!({}), out);
        let id = h.take().0[0]["id"].clone();
        let now = Instant::now();
        assert!(h.tick(conn, now, Some(true)));
        assert!(h.in_call());
        h.take();
        h.from_app(conn, br#"{"t":"nudge","text":"Rest is over","key":"rest","urgent":true}"#);
        h.from_app(conn, br#"{"t":"nudge","text":"Rest is over now","key":"rest"}"#);
        h.from_app(conn, br#"{"t":"nudge","text":"Gone","key":"gone"}"#);
        h.from_app(conn, br#"{"t":"cancel_nudge","key":"gone"}"#);
        h.from_app(conn, br#"{"t":"nudge","text":"Brief","expires_ms":1}"#);
        let (m, _) = h.take();
        assert_eq!(m, vec![json!({"t": "live_cancel_nudge", "id": id, "key": "gone"})], "no nudge reaches the Mac during the call");
        h.lock().live.as_mut().unwrap().heard = Instant::now() + Duration::from_secs(1);
        assert!(h.tick(conn, Instant::now() + Duration::from_secs(1), Some(false)));
        assert!(!h.in_call());
        let (m, _) = h.take();
        let nudges: Vec<&str> = m.iter().filter(|v| v["t"] == "live_nudge").map(|v| v["text"].as_str().unwrap()).collect();
        assert_eq!(nudges.len(), 2, "{m:?}");
        assert!(nudges[0].starts_with("The phone call is over."));
        assert_eq!(nudges[1], "Rest is over now", "the newest with its key; a cancelled or expired one does not go");
        let held = m.iter().find(|v| v["text"] == "Rest is over now").unwrap();
        assert!(held["id"] == id && held["expires_ms"].as_u64().unwrap() < 60000);
    }

    #[test]
    fn a_mac_back_without_live_sessions_ends_the_lost_one() {
        let h = hub(&[]);
        online(&h);
        let (out, rx) = mpsc::channel();
        h.begin("trainer", json!({}), out);
        h.take();
        h.lost();
        h.hello(false);
        let got: Vec<Value> = rx.try_iter().collect();
        assert_eq!(got[1]["code"], "no_live");
        assert_eq!(got[2], json!({"t": "ended", "reason": "lost"}));
        assert_eq!(h.take(), (vec![], vec![Control::End]), "the Mac is not told of a session it does not have");
    }

    #[test]
    fn a_phone_call_mutes_and_holds_the_coach_then_tells_it() {
        let h = hub(&[]);
        online(&h);
        let (out, rx) = mpsc::channel();
        let conn = h.begin("trainer", json!({}), out);
        h.take();
        let now = Instant::now();
        assert!(h.tick(conn, now, Some(true)));
        let (m, c) = h.take();
        assert_eq!(c, [Control::Mute(true), Control::Interrupt]);
        assert_eq!(m.iter().map(|v| v["t"].as_str().unwrap()).collect::<Vec<_>>(), ["live_mute", "live_interrupt", "live_context"]);
        h.lock().live.as_mut().unwrap().heard = now + Duration::from_secs(3 * 60);
        assert!(h.tick(conn, now + Duration::from_secs(3 * 60), Some(false)));
        let (m, c) = h.take();
        assert_eq!(c, [Control::Mute(false)]);
        assert_eq!(m[1]["text"], "The phone call is over. The user was away for 3 minutes.");
        assert_eq!(rx.try_iter().map(|v| v["phase"].clone()).collect::<Vec<_>>(), [json!("muted"), json!("listening")]);
        // A user's own mute is left as it is by a call.
        h.from_app(conn, br#"{"t":"mute","on":true}"#);
        h.take();
        assert!(h.tick(conn, Instant::now(), Some(true)));
        assert!(h.tick(conn, Instant::now(), Some(false)));
        assert!(h.take().1.is_empty() && h.muted());
    }

    #[test]
    fn the_mac_ending_it_closes_the_app() {
        let h = hub(&[]);
        online(&h);
        let (out, rx) = mpsc::channel();
        h.begin("trainer", json!({}), out);
        let id = h.take().0[0]["id"].clone();
        h.from_mac(&json!({"t": "live_error", "id": id, "code": "failed", "message": "model"}));
        h.from_mac(&json!({"t": "live_ended", "id": id, "reason": "lost"}));
        assert_eq!(rx.try_iter().map(|v| v["t"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["error", "ended"]);
        assert_eq!(h.take(), (vec![], vec![Control::End]));
        assert!(h.app().is_none());
    }

    #[test]
    fn the_surface_is_read_checked_and_kept_from_the_mac() {
        let mut first = start("Go");
        first["session"]["surface"] = json!("agent");
        let v = Assembly::first(&first, 10).and_then(Assembly::finish).unwrap();
        assert_eq!(v["surface"], "agent");
        first["session"]["surface"] = json!("app");
        assert!(Assembly::first(&first, 10).and_then(Assembly::finish).unwrap().get("surface").is_none());
        first["session"]["surface"] = json!("phone");
        assert_eq!(Assembly::first(&first, 10).and_then(Assembly::finish).err().map(|e| e.0), Some("invalid"));

        let h = hub(&[]);
        online(&h);
        let (out, _rx) = mpsc::channel();
        h.begin("trainer", v, out);
        let (m, _) = h.take();
        assert!(m[0]["session"].get("surface").is_none(), "the Mac is not told where it is shown");
        assert_eq!(h.surface(), Some(Surface::Agent));
        h.end_by_user();
        assert_eq!(h.take_ended().map(|e| (e.surface, e.reason, e.gone)), Some((Surface::Agent, "user".into(), false)));
        let _ = h.test_open("trainer");
        assert_eq!(h.surface(), Some(Surface::App), "by default the app shows its own");
    }

    #[test]
    fn a_show_is_kept_within_its_limits_and_its_keys_come_back_to_the_app() {
        let h = hub(&[]);
        online(&h);
        let (conn, rx) = h.test_open_agent("trainer");
        h.take();
        h.test_from_app(conn, json!({"t": "show", "title": "t".repeat(200), "line": "Set 3",
            "timer": {"label": "Rest", "end_ms": 1_800_000_000_000i64, "paused_ms": 42_000},
            "keys": [{"id": "bad id", "label": "No"}, {"id": "done", "label": "A label far longer than sixteen"}, {"id": "skip", "label": "Skip"}, {"id": "more", "label": "More"}],
            "cards": (0..5).map(|i| json!({"title": format!("Set {i}"), "line": "Logged"})).collect::<Vec<_>>()}));
        let (_, c) = h.take();
        assert_eq!(c, [Control::Screen]);
        let show = h.view().unwrap().show.unwrap();
        assert_eq!(show.title.chars().count(), SHOW_TEXT);
        assert_eq!(show.keys, [("done".to_string(), "A label far long".to_string()), ("skip".into(), "Skip".into())]);
        assert_eq!(show.cards.len(), SHOW_CARDS);
        assert_eq!(show.timer.as_ref().unwrap().left_ms(0), 42_000, "a paused timer stands");
        assert_eq!(Timer { label: String::new(), end_ms: 1000, paused_ms: None }.left_ms(5000), 0, "at zero it stays at zero");

        assert!(h.key("done"));
        assert!(!h.key("more"), "a key that is not shown");
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [json!({"t": "key", "id": "done"})]);

        // over 4 KiB: refused, the last one stays; bad fields: invalid; an empty one clears it
        h.test_from_app(conn, json!({"t": "show", "line": "x".repeat(MAX_SHOW)}));
        h.test_from_app(conn, json!({"t": "show", "keys": "done"}));
        let codes: Vec<Value> = rx.try_iter().map(|v| v["code"].clone()).collect();
        assert_eq!(codes, [json!("too_large"), json!("invalid")]);
        assert!(h.view().unwrap().show.is_some());
        h.test_from_app(conn, json!({"t": "show"}));
        assert!(h.view().unwrap().show.is_none());

        // an app-surface session's show is ignored, without an error
        let (conn, rx) = h.test_open("notes");
        h.take();
        h.test_from_app(conn, json!({"t": "show", "title": "Mine", "keys": [{"id": "k", "label": "K"}]}));
        assert!(h.view().unwrap().show.is_none() && !h.key("k"));
        assert!(rx.try_iter().all(|v| v["t"] != "error"));
    }

    #[test]
    fn an_aside_holds_the_session_and_ends_with_a_note_or_with_the_link() {
        let h = hub(&[]);
        online(&h);
        let (conn, rx) = h.test_open("trainer");
        let id = current_id(&h);
        h.take();
        h.test_from_app(conn, json!({"t": "mute", "on": true}));
        h.take();
        rx.try_iter().count();
        assert!(h.set_aside(true));
        assert!(!h.set_aside(true), "one at a time");
        assert_eq!(h.take().0, [json!({"t": "live_aside", "id": id, "on": true})]);
        // (the Mac says `muted` for the session meanwhile: not passed on, not the phone's mute)
        h.test_from_app(conn, json!({"t": "mute", "on": false}));
        h.take();
        assert!(h.from_mac(&json!({"t": "live_state", "id": id, "phase": "muted"})));
        let v = h.view().unwrap();
        assert!(v.aside && !v.muted && v.phase != "muted");
        assert!(h.set_aside(false));
        let (m, _) = h.take();
        assert_eq!(m, [json!({"t": "live_aside", "id": id, "on": false})], "the Mac writes the coach's note itself");
        assert!(h.view().is_some());
        let heard: Vec<Value> = rx.try_iter().collect();
        assert_eq!(heard[0], json!({"t": "aside", "on": true}));
        assert!(heard.contains(&json!({"t": "aside", "on": false})));
        assert_eq!(heard.last().unwrap(), &json!({"t": "state", "phase": "listening", "barge_in": false}));

        // the link goes during an aside: it ends here, and none starts while it is lost
        assert!(h.set_aside(true));
        h.take();
        h.lost();
        assert_eq!(h.take(), (vec![], vec![Control::AsideOff]));
        assert!(!h.aside() && !h.set_aside(true));
        assert!(rx.try_iter().any(|v| v == json!({"t": "aside", "on": false})));
        // and an end during one tells the app first
        h.hello(true);
        h.take();
        assert!(h.set_aside(true));
        h.end_by_user();
        let heard: Vec<Value> = rx.try_iter().collect();
        let n = heard.len();
        assert_eq!(&heard[n - 2..], [json!({"t": "aside", "on": false}), json!({"t": "ended", "reason": "user"})]);
    }
}
