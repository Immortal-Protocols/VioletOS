use super::{dust, motion, Activity, Agent};
use std::cell::{Cell, RefCell};
use std::time::Instant;
use violet::{
    faceplate::{
        self as fp,
        tokens,
        Typography,
    },
    keyboard::{Key, Keyboard},
    Canvas, Fonts,
};
const TIPS: [(&str, &str); 4] = [
    ("Build a weather", "application"),
    ("Make a mixtape", "for the evening"),
    ("Where is the", "nearest water?"),
    ("Go dark when the", "sun sets"),
];
pub struct Dictation {
    pub token: u32,
    pub ready: bool,
    pub finishing: bool,
    pub heard: String,
    pub began: std::time::Instant,
}
const ATTACHMENTS: [(&str, &str, &str); 5] = [
    ("A photo", "Photo", "image"),
    ("Take a picture", "Picture", "camera"),
    ("A file", "File", "file"),
    ("What is on screen", "This screen", "copy"),
    // round 35: the key for a new conversation at the top is gone; it is the plus key's last
    // entry (not something attached)
    ("A new conversation", "New", "plus"),
];
/// The entry of the plus menu that begins a new conversation.
const NEW_CONVERSATION: usize = 4;
/// The plus menu: its rows' height in all, and how far above the composer's keys it begins.
const ATTACH_MENU_H: f32 = 44. * ATTACHMENTS.len() as f32;
const ATTACH_MENU_ABOVE: f32 = ATTACH_MENU_H + 4.;
/// The agent on its own screen (round 25): the ring of fine dust, when it was last moved on,
/// and whether it stood on the screen then (a ring that comes again starts afresh, as
/// agent.js makes a new one each time).
pub struct Ring {
    pub dust: dust::Dust,
    points: usize,
    drawn: std::time::Instant,
    shown: bool,
}
impl Ring {
    pub fn new(points: usize) -> Self {
        Ring { dust: dust::Dust::new(points), points, drawn: std::time::Instant::now(), shown: false }
    }
    /// Move it on to now in `mode` with the voice at `level`; it is about to be drawn.
    fn step(&mut self, mode: dust::Mode, level: f32) {
        let now = std::time::Instant::now();
        if !self.shown {
            self.dust = dust::Dust::new(self.points);
            self.drawn = now;
        }
        self.shown = true;
        self.dust.mode = mode;
        self.dust.push(level);
        self.dust.advance(now.duration_since(self.drawn).as_secs_f32());
        self.drawn = now;
    }
    /// It is not on the screen: it rests until it comes again.
    fn hide(&mut self) {
        self.shown = false;
        self.dust.mode = dust::Mode::Idle;
        self.dust.push(0.);
    }
}
/// The ring over the first words of an empty conversation: 128 across (`.ag-first`).
pub const FIRST_SIDE: f32 = tokens::space::S96 + tokens::space::S32;
/// The ring where the answer will stand while it thinks: 48 across (`.ag-pend`).
pub const PENDING_SIDE: f32 = tokens::space::S48;
/// The conversation as a round window under the two keys (round 21, "no cut edges"): what
/// scrolls, how high its words stood when last drawn, and whether it rests at its end.
pub struct Log {
    pub scroll: fp::scroll::Scroller,
    height: f32,
    view: f32,
    at_end: bool,
}
/// The two sides along the top edge (os/edge.js), and when they were last moved on.
pub struct Sides {
    edge: fp::edge::Edge,
    stepped: std::time::Instant,
    was: fp::edge::Phase,
}
/// A key under the finger (it takes the pressed tone until the finger lifts or moves off).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Close,
    New,
    Foot,
    Local,
    /// The three keys of the composer: the plus, the microphone, the orange key.
    Plus,
    Mic,
    Send,
}

impl Press {
    /// What the key is felt as when it goes down (fp-button's press): the square keys and the
    /// orange one press; the key at the foot of the pairing screen (a plain key) and the
    /// emulator's own key give nothing.
    pub fn feel(self) -> Option<&'static str> {
        match self {
            Press::Close | Press::New | Press::Plus | Press::Mic | Press::Send => Some("press"),
            Press::Foot | Press::Local => None,
        }
    }
}
/// A finger on the agent's screen: where it came down, and whether the conversation took it.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    x: f32,
    y: f32,
    scrolling: bool,
    caught: bool,
    moved: bool,
}
pub struct Composer {
    /// The ring over the first words of an empty conversation (round 25: the grille and the
    /// chosen figure are gone from the agent's own screen).
    pub first_ring: std::cell::RefCell<Ring>,
    /// The ring where the answer will stand, while the agent thinks and speaks.
    pub pending_ring: std::cell::RefCell<Ring>,
    pub log: std::cell::RefCell<Log>,
    pub sides: std::cell::RefCell<Sides>,
    /// Display prints the agent's edge over every app on this phone, the agent's own page
    /// included (its band over the app: `band=over` in the runtime's status). There is then
    /// one edge, Display's, continuous across opening and closing (os/agent.js has one edge
    /// canvas); this screen draws its own only where Display's is not there.
    pub edge_by_display: bool,
    /// Display's edge was the one at the last frame (this screen drew none).
    sides_off: Cell<bool>,
    pub press: Option<Press>,
    pub touch: Option<Touch>,
    pub attachment_menu: bool,
    pub attachments: Vec<usize>,
    pub dictation: Option<Dictation>,
    pub draft: String,
    pub typing: bool,
    pub menu: bool,
    pub keys: Keyboard,
    pub message: String,
    /// Where the live grain of the orange key stood when it was last drawn (`grain_step`).
    grain_drawn: std::cell::Cell<usize>,
    /// The pairing screen's moving parts.
    pub pair: PairView,
    /// The two menus as they open and close (round 27: on the glide).
    menu_pop: Cell<motion::Pop>,
    attach_pop: Cell<motion::Pop>,
    /// The keyboard: how far up it is (the text box rides on it), and whether it was asked up.
    kb: Cell<motion::Slide>,
    kb_on: Cell<bool>,
    /// The pairing screen as a pane from the bottom: how far up it stands (1: it is the
    /// screen), whether the phone was paired at the last frame, and the picture it moves over
    /// (or the picture of it, while it leaves).
    pane: Cell<motion::Slide>,
    pane_was: Cell<Option<bool>>,
    pane_under: RefCell<Option<Canvas>>,
    /// A screen to draw a part at rest into, before it is put where its movement has it.
    scratch: RefCell<Option<Canvas>>,
    /// The conversation's entrances (os/agent.js, display-agent-12): how many lines it had at
    /// the last frame (None before the first), your newest words and when they came, when the
    /// ring where the answer will stand came, and the orange key's glyph and when it changed.
    lines_seen: Cell<Option<usize>>,
    you_in: Cell<Option<(usize, Instant)>>,
    ring_in: Cell<Option<Instant>>,
    key_pop: Cell<(&'static str, Option<Instant>)>,
}
/// What moves on the pairing screen (round 26): the code arriving ring by ring since it was
/// shown, and the agent's ring of fine dust in the plate while it pairs.
pub struct PairView {
    ring: std::cell::RefCell<Ring>,
    /// When the code was last shown (another state in between shows it anew).
    code_shown: std::cell::Cell<Option<std::time::Instant>>,
    /// The code's modules for the address they were made from: encoded once, not at every
    /// frame (the screen is drawn 30 times a second while the code arrives or the relay is
    /// being reached, and choosing a code's mask is the costly part on the phone).
    code: RefCell<Option<(String, Option<super::code::Code>)>>,
}
impl PairView {
    fn new() -> Self {
        PairView { ring: std::cell::RefCell::new(Ring::new(dust::PAIRING_POINTS)), code_shown: std::cell::Cell::new(None), code: RefCell::new(None) }
    }
    /// The code for `url`, made again only when the address changes.
    fn code(&self, url: &str) -> std::cell::Ref<'_, Option<super::code::Code>> {
        if self.code.borrow().as_ref().is_none_or(|(made, _)| made != url) {
            *self.code.borrow_mut() = Some((url.to_string(), super::code::Code::new(url)));
        }
        std::cell::Ref::map(self.code.borrow(), |c| &c.as_ref().unwrap().1)
    }
    /// The code is still arriving (and motion is not reduced).
    fn arriving(&self) -> bool {
        !fp::look().is("reduce", "on") && self.code_shown.get().is_some_and(|t| t.elapsed().as_secs_f32() < super::code::arrival())
    }
}
impl Composer {
    pub fn new() -> Self {
        Self {
            first_ring: std::cell::RefCell::new(Ring::new(dust::FIRST_POINTS)),
            pending_ring: std::cell::RefCell::new(Ring::new(dust::PENDING_POINTS)),
            log: std::cell::RefCell::new(Log { scroll: fp::scroll::Scroller::new(1., 0.), height: 0., view: 0., at_end: true }),
            sides: std::cell::RefCell::new(Sides { edge: fp::edge::Edge::new(tokens::device::HANDSET.width), stepped: std::time::Instant::now(), was: fp::edge::Phase::Idle }),
            edge_by_display: false,
            sides_off: Cell::new(false),
            press: None,
            touch: None,
            attachment_menu: false,
            attachments: Vec::new(),
            dictation: None,
            draft: String::new(),
            typing: false,
            menu: false,
            keys: Keyboard::with_action("send"),
            message: String::new(),
            grain_drawn: std::cell::Cell::new(0),
            pair: PairView::new(),
            menu_pop: Cell::new(motion::Pop::default()),
            attach_pop: Cell::new(motion::Pop::default()),
            kb: Cell::new(motion::Slide::at(0.)),
            kb_on: Cell::new(false),
            pane: Cell::new(motion::Slide::at(0.)),
            pane_was: Cell::new(None),
            pane_under: RefCell::new(None),
            scratch: RefCell::new(None),
            lines_seen: Cell::new(None),
            you_in: Cell::new(None),
            ring_in: Cell::new(None),
            key_pop: Cell::new(("", None)),
        }
    }
    /// The live grain of the orange key has stepped on since it was drawn (eight times a
    /// second): the screen is drawn again then, not at every frame.
    pub fn grain_due(&self) -> bool {
        fp::parts::grain_live() && fp::parts::grain_step() != self.grain_drawn.get()
    }
    pub fn receive(&mut self) {
        let path = "/tmp/.faceplate-ask";
        if let Ok(request) = std::fs::read_to_string(path) {
            if !request.is_empty() && request.len() <= 4096 {
                self.draft = request;
                self.typing = true
            }
            let _ = std::fs::remove_file(path);
        }
    }
}
/// Where the first screen stands: the ring, the heading, the four suggestions. All of it
/// rides on the text box, which rides on the keyboard.
struct First {
    ring: f32,
    heading: f32,
    lines: Vec<String>,
    tips: f32,
}
/// The ring stands 4 in from the window's edge and 4 over the heading, which the log sets 16
/// further down (`.ag-first` margin 0 4 4 in `.ag-log`, gap 16).
const FIRST_INSET: f32 = tokens::space::S4;
const FIRST_GAP: f32 = tokens::space::S16 + tokens::space::S4;
impl Composer {
    fn first(&self, f: &Typography) -> First {
        let rows = self.field_rows(f).len();
        let module = tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT);
        let tips = self.plate_y(rows) - tokens::layout::STACK_XL - tokens::layout::SEAM - 2. * module - tokens::layout::SEAM;
        let style = fp::t().readout_md;
        let lines = fp::parts::wrap(f, style, "or say what to build", tokens::device::HANDSET.width - 2. * tokens::layout::INSET);
        // the heading's box (its text set half a point higher, as the type sits in it)
        let words = tips - tokens::layout::STACK_MD - style.line * (1 + lines.len()) as f32;
        let heading = words - 0.5;
        // too tall for the window (the keyboard is up): it starts at the window's top instead
        // and the window cuts it at its foot (agent-app-typing: the ring at 128)
        let ring = words - FIRST_GAP - FIRST_SIDE;
        let down = (WINDOW_TOP + tokens::space::S32 - ring).max(0.);
        First { ring: ring + down, heading: heading + down, lines, tips: tips + down }
    }
    /// The keyboard follows `typing`, gliding up or down from where it is (round 27; the
    /// library's keyboard stands, and is drawn lower by as much as it is still down). Returns
    /// how far up it is at `now`.
    fn keyboard_at(&self, now: Instant) -> f32 {
        let mut kb = self.kb.get();
        if self.kb_on.get() != self.typing {
            kb.go(self.typing, now);
            self.kb_on.set(self.typing);
        }
        let up = kb.at_now(now);
        self.kb.set(kb);
        up
    }
    /// Something on the agent's screens opens or closes now: it is drawn again at every frame.
    pub fn moving(&self) -> bool {
        self.menu_pop.get().moving() || self.attach_pop.get().moving() || self.kb.get().moving() || self.kb_on.get() != self.typing || self.pane.get().moving() || self.entering()
    }
    /// An entrance of the conversation is under way: drawn on every frame.
    fn entering(&self) -> bool {
        let under = |at: Instant, long: f32| at.elapsed().as_secs_f32() < long;
        self.you_in.get().is_some_and(|(_, at)| under(at, motion::YOU_IN))
            || self.ring_in.get().is_some_and(|at| under(at, motion::RING_IN.0 + motion::RING_IN.1))
            || self.key_pop.get().1.is_some_and(|at| under(at, motion::KEY_POP))
    }
    /// The screen-sized canvas to draw a part at rest into.
    fn scratch(&self, w: usize, h: usize) -> std::cell::RefMut<'_, Canvas> {
        std::cell::RefMut::map(self.scratch.borrow_mut(), |s| s.get_or_insert_with(|| Canvas::new(w, h)))
    }
    /// Is the ring moving: the screen is then drawn again without waiting for news.
    pub fn lively(&self) -> bool {
        self.first_ring.borrow().dust.lively() || self.pending_ring.borrow().dust.lively() || self.log.borrow().scroll.moving() || (!self.sides_off.get() && self.sides.borrow().edge.phase != fp::edge::Phase::Idle)
    }
    /// The row of keys in the text box: the plate stands 12 over the bottom edge, or over the
    /// keyboard while it is up, and its keys 8 above its foot.
    fn tool_y(&self) -> f32 {
        let floor = tokens::device::HANDSET.height - violet::keyboard::HEIGHT * self.kb.get().value();
        floor - tokens::layout::MARGIN - tokens::space::S8 - tokens::size::CONTROL_SM
    }
    fn field_rows(&self, f: &Typography) -> Vec<String> {
        if self.draft.is_empty() || self.dictation.is_some() {
            return vec![String::new()];
        }
        let mut rows = Vec::new();
        let mut row = String::new();
        for ch in self.draft.chars() {
            if ch == '\n' {
                rows.push(std::mem::take(&mut row));
                continue;
            }
            row.push(ch);
            if f.width(fp::t().body, &row) > FIELD_W && row.len() > ch.len_utf8() {
                row.pop();
                if let Some(space) = row.rfind(' ') {
                    let tail = row.split_off(space + 1);
                    row.pop();
                    rows.push(std::mem::replace(&mut row, tail));
                } else {
                    rows.push(std::mem::take(&mut row));
                }
                row.push(ch);
            }
        }
        rows.push(row);
        if rows.len() > 4 {
            rows.drain(..rows.len() - 4);
        }
        rows
    }
    /// The field's text: the plate's 8 and the field's own 8 in from the plate's edge
    /// (`.ag-comp` padding 8, its textarea padding 0 8).
    fn field_x() -> f32 {
        tokens::layout::MARGIN + tokens::space::S16
    }
    fn field_y(&self, rows: usize) -> f32 {
        self.tool_y() - 8. - 24. * rows.max(1) as f32
    }
    fn plate_y(&self, rows: usize) -> f32 {
        self.field_y(rows) - 12. - if self.attachments.is_empty() { 0. } else { 32. }
    }
    fn chips(&self, f: &Typography) -> Vec<(usize, f32, f32)> {
        let mut x = 24.;
        self.attachments
            .iter()
            .map(|&i| {
                let w = f.width(fp::t().caption, ATTACHMENTS[i].1) + 26.;
                let pos = (i, x, w);
                x += w + 4.;
                pos
            })
            .collect()
    }
}
/// A square key with its icon. Pressed it travels 2 px per edge, and its icon shrinks with it
/// round the same middle (parts::key; the owner, 3 December).
fn square(cv: &mut Canvas, x: f32, y: f32, side: f32, icon: &str, color: u32, ink: u32, pressed: bool) {
    let travel = if pressed { tokens::press::TRAVEL } else { 0. };
    fp::plate(cv, fp::bounds(x + travel, y + travel, side - 2. * travel, side - 2. * travel), color);
    let k = (side - 2. * travel) / side;
    let size = (if side < 36. { 16. } else { 20. }) * k;
    fp::icon(
        cv,
        icon,
        x + (side - size) / 2.,
        y + (side - size) / 2.,
        size,
        ink,
    )
}
fn lines(f: &Typography, t: &str, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for p in t.split('\n') {
        let mut line = String::new();
        for word in p.split_whitespace() {
            let next = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && f.width(fp::t().body, &next) > width {
                out.push(std::mem::take(&mut line));
                line = word.into()
            } else {
                line = next
            }
        }
        out.push(line)
    }
    out
}
/// The two square keys at the top of the agent's screen, (x, y, side): the one that closes
/// and the one for a new conversation (`.ag-top`: 4 under the band's 36, the margin at the sides).
const HEAD_KEY: (f32, f32, f32) = (tokens::layout::MARGIN, 40., tokens::size::CONTROL_MD);
/// Where what scrolls begins: under the two keys and the 8 below them (`.ag-top`).
/// Round 35: no keys at the top of the agent's screen ("these two top buttons on the agent
/// top can be removed"), and no row for them: the conversation's window begins at the top,
/// between the two corners of dots (agent-app-typing at 71cbb77: the ring at 64, 32 under it).
const WINDOW_TOP: f32 = tokens::space::S32;
const FULL: f32 = tokens::device::HANDSET.width - 2. * tokens::layout::MARGIN;
/// How wide the field's text may run: the plate less 16 at each side.
const FIELD_W: f32 = FULL - 2. * tokens::space::S16;

fn in_key(k: (f32, f32, f32), x: f32, y: f32) -> bool {
    x >= k.0 && x < k.0 + k.2 && y >= k.1 && y < k.1 + k.2
}

/// What a notice says, since when, for how long (os/isle.js: 4 s unless told otherwise), and
/// how far it is out of the island (round 27: it comes and goes on the glide).
pub struct Notice {
    pub heading: String,
    pub message: String,
    pub shown: std::time::Instant,
    pub lasts: std::time::Duration,
    isle: Cell<motion::Slide>,
}
impl Notice {
    pub fn new(heading: impl Into<String>, message: impl Into<String>, ms: u64) -> Self {
        let now = Instant::now();
        let mut isle = motion::Slide::at(0.);
        isle.go(true, now);
        Notice { heading: heading.into(), message: message.into(), shown: now, lasts: std::time::Duration::from_millis(ms), isle: Cell::new(isle) }
    }
    /// Its time is up: it goes back into the island.
    pub fn over(&self) -> bool {
        self.shown.elapsed() >= self.lasts
    }
    /// How far out it is at `now`, 0 to 1; once its time is up it goes.
    fn out(&self, now: Instant) -> f32 {
        let mut isle = self.isle.get();
        if self.over() {
            isle.go(false, now);
        }
        let v = isle.at_now(now);
        self.isle.set(isle);
        v
    }
    /// It is back in the island: it can be let go.
    pub fn gone(&self) -> bool {
        self.over() && self.out(Instant::now()) <= 0. && !self.isle.get().moving()
    }
    pub fn moving(&self) -> bool {
        self.isle.get().moving() || (self.over() && self.isle.get().value() > 0.)
    }
}

/// A notice over the agent's screen: a box of the screen it stands on (os/isle.js), so in the
/// agent's dress: its `raised` tone, `ink-1` for the heading and `ink-2` for the line. It comes
/// out of the island as isle.js has it: from a plate of 72 × 24 at 44 over its place to its
/// size and place, its words fading in over the second half of the way.
fn draw_notice(a: &Agent, cv: &mut Canvas, f: &Typography, dress: &fp::Roles, dark: bool) {
    let Some(n) = a.notice.as_ref() else { return };
    let v = n.out(Instant::now());
    if v <= 0. {
        return;
    }
    let ((x, y, w, h), _) = fp::parts::notice_frames(f, &n.heading, &n.message, None, fp::parts::NOTICE_TOP);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let (pw, ph) = (lerp(72., w, v), lerp(24., h, v));
    let (px, py) = (x + (w - pw) / 2., y + lerp(-44., 0., (v * 3.).min(1.)));
    let raised = if dark { violet::mix(dress.chassis, dress.key, 0.42) } else { dress.key_pressed };
    cv.round_rect(fp::bounds(px, py, pw, ph), tokens::space::S12 * fp::SCALE, raised);
    let words = ((v - 0.5) * 2.4).clamp(0., 1.);
    if words <= 0. {
        return;
    }
    // the words stand in the middle of the plate as it grows, cut by it
    let (dx, dy) = (px + pw / 2. - (x + w / 2.), py + ph / 2. - (y + h / 2.));
    cv.set_clip(fp::bounds(px, py, pw, ph).intersect(cv.bounds()));
    let style = fp::t().label;
    let pad = tokens::space::S16;
    let room = w - 2. - 2. * pad;
    let heading = f.fit(style, &n.heading, room);
    let top = y + dy + (h - style.line) / 2.;
    let left = x + dx + 1. + pad;
    f.label(cv, style, &heading, left, top, violet::mix(raised, dress.ink_1, words));
    let said = f.width(style, &heading) + f.width(style, " ");
    if !n.message.is_empty() && room - said > 0. {
        f.label(cv, style, &f.fit(style, &n.message, room - said), left + said, top, violet::mix(raised, dress.ink_2, words));
    }
    cv.reset_clip();
}

/// Paint the corners of a window back in `ground` after what scrolls in it is drawn (the
/// shared `parts::round_window` paints the phone's own ground; the agent's screen has its own).
fn round_corners(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, ground: u32) {
    let r = r * fp::SCALE;
    let frame = fp::bounds(x, y, w, h).intersect(cv.bounds());
    let ri = r.ceil() as i32;
    for (cx, cy, x0, y0) in [
        (frame.x0 as f32 + r, frame.y0 as f32 + r, frame.x0, frame.y0),
        (frame.x1 as f32 - r, frame.y0 as f32 + r, frame.x1 - ri, frame.y0),
        (frame.x0 as f32 + r, frame.y1 as f32 - r, frame.x0, frame.y1 - ri),
        (frame.x1 as f32 - r, frame.y1 as f32 - r, frame.x1 - ri, frame.y1 - ri),
    ] {
        for py in y0..y0 + ri {
            for qx in x0..x0 + ri {
                let d = ((qx as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                let outside = (d + 0.5).clamp(0., 1.);
                if outside > 0. {
                    cv.blend(qx, py, ground, outside);
                }
            }
        }
    }
}

/// The conversation (os.css .ag-log in an `fp-screen window`): a window as wide as the boxes
/// (margin to margin, corner 8) from under the two keys to the seam over the text box. In it
/// 16 above and below and 16 between: your words in a key box at the right, at most 80 % wide,
/// padded 12 and 16; the agent's at the window's inset (12), at most 92 % wide. Short, it rests
/// at the foot; long, it scrolls and stays at its end while words come. While the agent thinks
/// the ring stands where its answer will be; while it speaks the ring stays over its words.
fn draw_log(a: &Agent, cv: &mut Canvas, f: &Typography, top: f32) {
    let dress = &fp::look().opposite;
    let (x, w) = (tokens::layout::MARGIN, FULL);
    let foot = top - tokens::layout::SEAM;
    let view = (foot - WINDOW_TOP).max(0.);
    let body = fp::t().body;
    let (pad, pad_lg, gap) = (tokens::layout::PAD, tokens::layout::PAD_LG, tokens::space::S16);
    let said: Vec<(bool, &str)> = a.lines.iter().map(|(b, v)| (*b, v.as_str())).chain(a.partial.as_deref().map(|s| (false, s))).collect();
    let ringed = pending(a, &said);
    let items: Vec<(bool, bool, Vec<String>)> = said
        .iter()
        .map(|&(you, text)| (you, false, lines(f, text, if you { 0.8 * w - 2. * pad_lg } else { 0.92 * w - 2. * pad })))
        .chain(std::iter::once((false, true, Vec::new())).filter(|_| ringed == Some(said.len())))
        .enumerate()
        .map(|(i, (you, ring, rows))| (you, ring || ringed == Some(i), rows))
        .collect();
    let high = |&(you, ring, ref rows): &(bool, bool, Vec<String>)| item_height(you, ring, rows.len());
    // the log's own 16 above and below, and under it the display zone's 24 (fp-display, window)
    let total = gap + items.iter().map(high).sum::<f32>() + gap * items.len().saturating_sub(1) as f32 + gap + tokens::layout::STACK_LG;
    let most = (total - view).max(0.);
    let mut log = a.composer.log.borrow_mut();
    let now = std::time::Instant::now();
    // your words just sent come in (the conversation's jump to its end is covered by them)
    if let Some(seen) = a.composer.lines_seen.replace(Some(a.lines.len())) {
        if a.lines.len() > seen && a.lines.last().is_some_and(|l| l.0) {
            a.composer.you_in.set(Some((a.lines.len() - 1, now)));
        }
    }
    let entering = a.composer.you_in.get().map(|(i, at)| (i, motion::you_in(now.saturating_duration_since(at).as_secs_f32())));
    let held = a.composer.touch.is_some_and(|t| t.scrolling);
    log.scroll.resize(view.max(1.), most);
    if log.scroll.moving() {
        log.scroll.step(now);
    } else if !held && log.at_end {
        // at its end it stays there while words come (os/agent.js scrollEnd)
        log.scroll.set(most);
    }
    if !held && !log.scroll.moving() {
        log.at_end = log.scroll.offset() >= most - 0.5;
    }
    log.height = total;
    log.view = view;
    let mut y = WINDOW_TOP + (view - total).max(0.) - log.scroll.offset() + gap;
    drop(log);
    cv.set_clip(fp::bounds(x, WINDOW_TOP, w, view));
    let mut ring_at = None;
    for (n, item) in items.iter().enumerate() {
        let h = high(item);
        let (you, ring, rows) = item;
        if *ring {
            ring_at = Some(y);
        }
        if y + h > WINDOW_TOP && y < foot {
            if *you {
                let text_w = rows.iter().map(|r| f.width(body, r)).fold(0., f32::max);
                let bw = (text_w + 2. * pad_lg).ceil().min(0.8 * w);
                let words = |cv: &mut Canvas, y: f32| {
                    fp::plate(cv, fp::bounds(x + w - bw, y, bw, h), dress.key);
                    for (i, row) in rows.iter().enumerate() {
                        f.label(cv, body, row, x + w - bw + pad_lg, y + pad + body.line * i as f32, dress.ink_1);
                    }
                };
                match entering {
                    // just sent: they rise 36 from 0.92 of their size round their bottom right
                    // corner and fade in (agent.js:200)
                    Some((i, e)) if i == n && e < 1. => {
                        let y = y + 36. * (1. - e);
                        let frame = fp::bounds(x + w - bw, y, bw, h);
                        popped(&a.composer, cv, &[(frame, fp::look().corner.key, dress.key)], (x + w, y + h), 0.92 + 0.08 * e, e, |s| words(s, y));
                    }
                    _ => words(cv, y),
                }
            } else {
                let words = if *ring { y + PENDING_SIDE + tokens::space::S8 } else { y };
                for (i, row) in rows.iter().enumerate() {
                    f.label(cv, body, row, x + pad, words + body.line * i as f32, dress.ink_1);
                }
            }
        }
        y += h + gap;
    }
    // the ring where the answer will stand: in the accent, its comet running while it thinks
    let mut ring = a.composer.pending_ring.borrow_mut();
    match ring_at {
        Some(ry) => {
            let speaking = a.speaking || a.activity == Activity::Speaking;
            let (mode, level) = if a.activity == Activity::Thinking || !speaking { (dust::Mode::Think, 0.) } else { (dust::Mode::Speak, a.out_level) };
            ring.step(mode, level);
            // it comes in: 12 below its place and clear, after 120 ms on the ease-out (agent.js:192)
            let came = match a.composer.ring_in.get() {
                Some(at) => at,
                None => {
                    a.composer.ring_in.set(Some(now));
                    now
                }
            };
            let e = motion::ring_in(now.saturating_duration_since(came).as_secs_f32());
            let ry = ry + 12. * (1. - e);
            if e > 0. && ry + PENDING_SIDE > WINDOW_TOP && ry < foot {
                ring.dust.draw(cv, x + pad, ry, PENDING_SIDE, violet::mix(dress.chassis, dress.accent, e));
            }
        }
        None => {
            a.composer.ring_in.set(None);
            ring.hide()
        }
    }
    drop(ring);
    cv.reset_clip();
    round_corners(cv, x, WINDOW_TOP, w, view, fp::look().corner.plate, dress.chassis);
}

/// How high an item of the conversation is: your words in their box, padded 12 above and
/// below; the agent's words as they are, under the ring (48, then 8) while it thinks or speaks.
fn item_height(you: bool, ring: bool, rows: usize) -> f32 {
    let words = fp::t().body.line * rows as f32;
    if you {
        words + 2. * tokens::layout::PAD
    } else if ring {
        PENDING_SIDE + if rows > 0 { tokens::space::S8 + words } else { 0. }
    } else {
        words
    }
}

/// Which item of what was said carries the ring (an index one past the end: the ring alone,
/// after everything). While the agent thinks: alone, where its answer will be. While it
/// speaks: over the words it is saying (the partial line, or its last line if that is the
/// agent's), else alone. Otherwise none.
fn pending(a: &Agent, said: &[(bool, &str)]) -> Option<usize> {
    let speaking = a.speaking || a.activity == Activity::Speaking;
    pending_index(a.activity == Activity::Thinking, speaking, said)
}

fn pending_index(thinking: bool, speaking: bool, said: &[(bool, &str)]) -> Option<usize> {
    if thinking {
        Some(said.len())
    } else if speaking {
        match said.last() {
            Some((false, _)) => Some(said.len() - 1),
            _ => Some(said.len()),
        }
    } else {
        None
    }
}

/// Is there a conversation (the first screen shows what could be asked instead).
fn has_talk(a: &Agent) -> bool {
    !(a.lines.iter().all(|(user, _)| !*user) && a.partial.is_none())
}

/// The two sides along the top edge over the agent's own screen, with the edge chosen
/// (`agentForm: edge`; os/agent.js: they stay and frame the screen, in the print of what lies
/// under them). Nothing while the agent is idle.
fn draw_sides(a: &Agent, cv: &mut Canvas, dress: &fp::Roles) {
    let look = fp::look();
    let mut sides = a.composer.sides.borrow_mut();
    // Display's edge is over this screen: none of its own under it, out of step with it
    // (display-agent-8). Its own comes into view afresh if Display's goes.
    let off = display_edge(a);
    a.composer.sides_off.set(off);
    if off {
        sides.was = fp::edge::Phase::Idle;
        sides.edge.phase = fp::edge::Phase::Idle;
        sides.stepped = std::time::Instant::now();
        return;
    }
    let phase = if look.is("agentForm", "edge") { phase(a) } else { fp::edge::Phase::Idle };
    let now = std::time::Instant::now();
    let dt = now.duration_since(sides.stepped).as_secs_f32();
    sides.stepped = now;
    if phase != fp::edge::Phase::Idle && sides.was == fp::edge::Phase::Idle {
        sides.edge.start();
    }
    sides.was = phase;
    sides.edge.phase = phase;
    sides.edge.reduced = look.is("reduce", "on");
    // the agent's voice on its side, only while it speaks; yours on your side, half as much
    // unless it listens (os/agent.js:219-220)
    let you = if phase == fp::edge::Phase::Listening { a.level } else { a.level * 0.5 };
    let its = if phase == fp::edge::Phase::Speaking { a.out_level } else { 0. };
    sides.edge.push(its, you);
    sides.edge.step(dt);
    // your side in the print of what lies under it, `ink-1` (round 27; it was ink-2 and faint)
    sides.edge.draw(cv, 0., dress.accent, dress.ink_1);
}

// ---------------------------------------------------------------- pairing (HANDOFF @fcf999b, 2)

/// The theme of the agent's dress: ash, unless its shade is the theme's own (`agentShade: warm`).
fn pair_theme() -> &'static fp::themes::Theme {
    let look = fp::look();
    if look.is("agentShade", "grey") {
        fp::themes::THEMES.iter().find(|t| t.name == "ash").unwrap_or(look.theme)
    } else {
        look.theme
    }
}

/// The pairing screen's dress (os/apps/handset.js `pairing`): the other appearance of the
/// agent's theme, as a pane of its own (no grey shade over it).
fn pair_dress() -> fp::Roles {
    let theme = pair_theme();
    if fp::look().dark { theme.light } else { theme.dark }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pairing {
    Code,
    Scan,
    NoCamera,
    Pairing,
}

fn pair_mode(a: &Agent) -> Pairing {
    if a.invitation.is_some() {
        Pairing::Pairing
    } else if a.scanning.is_some() {
        if a.camera_failed { Pairing::NoCamera } else { Pairing::Scan }
    } else {
        Pairing::Code
    }
}

/// The key at the foot (`fp-button shape="block" size="key"`): the margin at the sides, a
/// module high, 12 above the bottom edge.
fn foot_key() -> (f32, f32, f32, f32) {
    let h = tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT);
    (tokens::layout::MARGIN, tokens::device::HANDSET.height - tokens::layout::MARGIN - h, FULL, h)
}

/// On the emulator only (no camera there): a key that pairs with the Mac it runs on, at the
/// right of the key that closes. Not in the design; the phone never shows it.
fn local_key(f: &Typography, a: &Agent) -> (f32, f32, f32, f32) {
    let w = f.width(fp::t().label, local_word(a)) + 2. * tokens::space::S20;
    (tokens::device::HANDSET.width - tokens::layout::MARGIN - w, HEAD_KEY.1, w, HEAD_KEY.2)
}

fn local_word(a: &Agent) -> &'static str {
    if a.local_pending { "Looking for this Mac…" } else { "Connect to this Mac" }
}

/// What a finger on the pairing screen is on.
pub fn pair_hit(a: &Agent, f: &Typography, x: f32, y: f32) -> Option<Press> {
    let mode = pair_mode(a);
    let (kx, ky, kw, kh) = foot_key();
    let (lx, ly, lw, lh) = local_key(f, a);
    if in_key(HEAD_KEY, x, y) {
        Some(Press::Close)
    } else if mode != Pairing::Pairing && x >= kx && x < kx + kw && y >= ky && y < ky + kh {
        Some(Press::Foot)
    } else if a.emulator && mode == Pairing::Code && x >= lx && x < lx + lw && y >= ly && y < ly + lh {
        Some(Press::Local)
    } else {
        None
    }
}

/// The pairing screen moves: the code arriving, the agent's ring while it pairs, a small ring
/// while the relay is being reached.
pub fn pairing_lively(a: &Agent) -> bool {
    !fp::look().is("reduce", "on") && (pair_mode(a) == Pairing::Pairing || !a.relay_shown() || a.composer.pair.arriving())
}

/// A turning quarter of a ring on a track (fp-progress ring indeterminate, fp-spinner): the
/// arc starts at the top and turns clockwise once in 800 ms (`--fp-loop-spin`), still with
/// reduced motion.
fn turning(cv: &mut Canvas, cx: f32, cy: f32, r: f32, width: f32, track: u32, ink: u32) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let t = if fp::look().is("reduce", "on") { 0. } else { EPOCH.get_or_init(std::time::Instant::now).elapsed().as_secs_f32() };
    let (cx, cy, r, width) = (cx * fp::SCALE, cy * fp::SCALE, r * fp::SCALE, width * fp::SCALE);
    cv.ring(cx, cy, r, width, track);
    // (angles: 0 at the right, positive up; clockwise on the screen is falling)
    let to = FRAC_PI_2 - (t / 0.8).fract() * TAU;
    let from = to - FRAC_PI_2;
    let wrap = |v: f32| if v < -PI { v + TAU } else { v };
    let (from, to) = (wrap(from), wrap(to));
    if from <= to {
        cv.arc(cx, cy, r, width, from, to, ink);
    } else {
        cv.arc(cx, cy, r, width, from, PI, ink);
        cv.arc(cx, cy, r, width, -PI, to, ink);
    }
    for end in [from, to] {
        cv.circle(cx + r * end.cos(), cy - r * end.sin(), width / 2., ink);
    }
}

/// Lines as `text-wrap: balance` sets them (fp-heading): as many as the width needs, each as
/// nearly as long as the others.
fn balanced(f: &Typography, style: fp::Style, text: &str, width: f32) -> Vec<String> {
    let rows = fp::parts::wrap(f, style, text, width);
    if rows.len() < 2 {
        return rows;
    }
    let (mut lo, mut hi) = (0., width);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.;
        if fp::parts::wrap(f, style, text, mid).len() > rows.len() { lo = mid } else { hi = mid }
    }
    fp::parts::wrap(f, style, text, hi)
}

/// The steps counted in a box (`.hs-steps`, round 26): one row a step, at least a control
/// high, the figure in `data` type and `ink-3` in a column of 24, the words in `label` 12
/// after it (wrapped when they need two lines), a hairline between the rows. Returns its height.
fn steps(cv: &mut Canvas, f: &Typography, d: &fp::Roles, y: f32, list: &[&str]) -> f32 {
    let (label, data) = (fp::t().label, fp::t().data);
    let (pad, column, gap) = (tokens::layout::PAD, tokens::space::S24, tokens::space::S12);
    let left = tokens::layout::MARGIN + pad + column + gap;
    let room = tokens::layout::MARGIN + FULL - tokens::layout::PAD_LG - left;
    let rows: Vec<Vec<String>> = list.iter().map(|words| fp::parts::wrap(f, label, words, room)).collect();
    let tall = |lines: &Vec<String>| (label.line * lines.len() as f32 + 2. * tokens::space::S8).max(tokens::size::CONTROL_MD);
    let height = rows.iter().map(tall).sum();
    fp::plate(cv, fp::bounds(tokens::layout::MARGIN, y, FULL, height), d.key);
    let mut top = y;
    for (i, lines) in rows.iter().enumerate() {
        let h = tall(lines);
        if i > 0 {
            // `box-shadow: inset 0 1px 0 var(--fp-line)`: the row's own top pixel
            fp::parts::hairline(cv, tokens::layout::MARGIN, top + tokens::size::STROKE_HAIR, FULL, d);
        }
        let x = tokens::layout::MARGIN + pad;
        f.label_mid(cv, data, &(i + 1).to_string(), x, x + column, top + (h - data.line) / 2., d.ink_3);
        let first = top + (h - label.line * lines.len() as f32) / 2.;
        for (n, line) in lines.iter().enumerate() {
            f.label(cv, label, line, left, first + label.line * n as f32, d.ink_1);
        }
        top += h;
    }
    height
}

/// The camera's picture, turned upright (the sensor lies on its side), filling the square and
/// cut to it.
fn draw_camera(cv: &mut Canvas, frame: Option<&(usize, usize, Vec<u8>)>, x: f32, y: f32, side: f32) {
    let Some((w, h, g)) = frame else { return };
    let r = fp::bounds(x, y, side, side).intersect(cv.bounds());
    // upright the picture is h wide and w tall; scaled to cover
    let scale = (r.width() as f32 / *h as f32).max(r.height() as f32 / *w as f32);
    let (uw, uh) = (*h as f32 * scale, *w as f32 * scale);
    let (ox, oy) = (r.x0 as f32 + (r.width() as f32 - uw) / 2., r.y0 as f32 + (r.height() as f32 - uh) / 2.);
    let width = cv.w;
    for py in r.y0..r.y1 {
        let sx = (((py as f32 - oy) / scale) as usize).min(w - 1);
        for qx in r.x0..r.x1 {
            let sy = h - 1 - (((qx as f32 - ox) / scale) as usize).min(h - 1);
            let v = g[sy * w + sx] as u32;
            cv.px[py as usize * width + qx as usize] = 0xff00_0000 | v << 16 | v << 8 | v;
        }
    }
}

/// Four corner marks 48 in from the plate's corners: two bars each, 32 long and 2 thick.
fn corner_marks(cv: &mut Canvas, x: f32, y: f32, side: f32, ink: u32) {
    let (inset, long, thick) = (tokens::space::S48, tokens::space::S32, tokens::space::S2);
    let r = fp::look().corner.inner * fp::SCALE;
    for (sx, sy) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
        let cx = if sx > 0. { x + inset } else { x + side - inset };
        let cy = if sy > 0. { y + inset } else { y + side - inset };
        let across = if sx > 0. { cx } else { cx - long };
        let down = if sy > 0. { cy } else { cy - long };
        cv.round_rect(fp::bounds(across, if sy > 0. { cy } else { cy - thick }, long, thick), r.min(thick * fp::SCALE / 2.), ink);
        cv.round_rect(fp::bounds(if sx > 0. { cx } else { cx - thick }, down, thick, long), r.min(thick * fp::SCALE / 2.), ink);
    }
}

/// Pairing the agent with a Mac (HANDOFF round 26, os/apps/handset.js `pairing`): the key that
/// closes, a two-line heading, the plate (the code in dots on a light plate 3.6 modules high,
/// the camera's view, or the agent's ring while it pairs), the steps counted in a box, the
/// relay's state in a list of one row, and at the foot one key.
pub fn pairing(a: &Agent, cv: &mut Canvas, f: &Typography) {
    let d = pair_dress();
    let theme = pair_theme();
    let mode = pair_mode(a);
    cv.fill(cv.bounds(), d.chassis);
    let press = a.composer.press;
    let tone = |p: Press| if press == Some(p) { d.key_pressed } else { d.key };
    square(cv, HEAD_KEY.0, HEAD_KEY.1, HEAD_KEY.2, "chevron-down", tone(Press::Close), d.ink_1, press == Some(Press::Close));
    if a.emulator && mode == Pairing::Code {
        let (x, y, w, h) = local_key(f, a);
        fp::plate(cv, fp::bounds(x, y, w, h), tone(Press::Local));
        f.label_mid(cv, fp::t().label, local_word(a), x, x + w, y + (h - fp::t().label.line) / 2., d.ink_1);
    }
    let name = a.invitation.as_ref().map_or(String::new(), |i| i.name.clone());
    let (primary, secondary) = match mode {
        Pairing::Code => ("Pair", "with your Mac".to_string()),
        Pairing::Scan | Pairing::NoCamera => ("Scan", "the code on your Mac".to_string()),
        Pairing::Pairing => ("Pairing", format!("with {name}")),
    };
    // the heading (fp-heading size lg) 16 under the keys, at the inset
    let head = fp::t().readout_md;
    let top = WINDOW_TOP + tokens::layout::STACK_MD;
    let rows = balanced(f, head, &secondary, tokens::device::HANDSET.width - 2. * tokens::layout::INSET);
    f.label(cv, head, primary, tokens::layout::INSET, top, d.ink_1);
    for (i, row) in rows.iter().enumerate() {
        f.label(cv, head, row, tokens::layout::INSET, top + head.line * (i + 1) as f32, d.ink_3);
    }
    // the plate: as wide as the boxes, corner 8; square, but for the code 3.6 modules high
    let (px, side) = (tokens::layout::MARGIN, FULL);
    let py = top + head.line * (1 + rows.len()) as f32 + tokens::layout::STACK_MD;
    let corner = fp::look().corner.tile;
    let view = &a.composer.pair;
    let reduced = fp::look().is("reduce", "on");
    if mode == Pairing::Code {
        if view.code_shown.get().is_none() {
            view.code_shown.set(Some(std::time::Instant::now()));
        }
    } else {
        view.code_shown.set(None);
    }
    let mut ring = view.ring.borrow_mut();
    if mode != Pairing::Pairing {
        ring.hide();
    }
    // the display ends a seam over the deck's key (fp-screen no-scroll: what does not fit is
    // cut there, as the relay's row is while the camera's view stands)
    let deck = mode != Pairing::Pairing;
    if deck {
        cv.set_clip(fp::bounds(0., 0., tokens::device::HANDSET.width, foot_key().1 - tokens::layout::SEAM));
    }
    let high = match mode {
        Pairing::Code => {
            // always light, whatever the screen's colours: a scanner needs dark on light
            let high = tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT) * super::code::PLATE_MODULES;
            let light = theme.light;
            fp::tile(cv, fp::bounds(px, py, side, high), light.key);
            if let Some(code) = view.code(&a.pairing_url()).as_ref() {
                let shown = if reduced { None } else { view.code_shown.get().map(|t| t.elapsed().as_secs_f32()) };
                code.draw(cv, px + (side - high) / 2., py, high, light.ink_1, light.key, shown);
            }
            high
        }
        Pairing::Scan | Pairing::NoCamera => {
            let dark = theme.dark;
            fp::tile(cv, fp::bounds(px, py, side, side), dark.recess);
            if mode == Pairing::Scan {
                draw_camera(cv, a.preview.as_ref(), px, py, side);
                round_corners(cv, px, py, side, side, corner, d.chassis);
            } else {
                let style = fp::t().label;
                f.label_mid(cv, style, "No camera here", px, px + side, py + (side - style.line) / 2., dark.ink_2);
            }
            corner_marks(cv, px, py, side, dark.ink_1);
            side
        }
        Pairing::Pairing => {
            fp::tile(cv, fp::bounds(px, py, side, side), d.key);
            // the agent's ring of fine dust, 96 across, in the accent, its brighter part
            // running round (`createOrb(…, { points: 640, form: 'ring', fine: true })`, think)
            let across = tokens::space::S96;
            ring.step(dust::Mode::Think, 0.);
            ring.dust.draw(cv, px + (side - across) / 2., py + (side - across) / 2., across, d.accent);
            side
        }
    };
    drop(ring);
    // the steps, counted (handoff round 26: the words are the phone's own states)
    let found = format!("Found {name}");
    let list: [&str; 2] = match mode {
        Pairing::Code => ["Open Violet Agent on your Mac", "Show it this code to pair"],
        Pairing::Scan => ["Open Violet Agent on your Mac", "Point the camera at the code it shows"],
        Pairing::NoCamera => ["The camera did not start", "Show your own code instead"],
        Pairing::Pairing => [&found, "Keys are being exchanged"],
    };
    let ly = py + high + tokens::layout::STACK_MD;
    let box_h = steps(cv, f, &d, ly, &list);
    // the relay's state: a list of one row with a lamp, or a small ring while it is reached
    let label = fp::t().label;
    let up = a.relay_shown();
    let (ry, rh) = (ly + box_h + tokens::layout::STACK_MD, fp::look().row);
    fp::tile(cv, fp::bounds(tokens::layout::MARGIN, ry, FULL, rh), d.key);
    f.label(cv, label, if up { "Relay connected" } else { "Connecting to the relay" }, tokens::layout::MARGIN + tokens::layout::PAD_LG, ry + (rh - label.line) / 2., d.ink_1);
    let right = tokens::layout::MARGIN + FULL - tokens::layout::PAD_LG;
    if up {
        let lamp = tokens::size::LAMP_MD;
        fp::parts::lamp(cv, right - lamp / 2., ry + rh / 2., lamp, d.active);
    } else {
        // fp-spinner sm: 20 across (r 9 of 24), 2 thick, its track the print at 0.2
        let s = tokens::size::ICON_SM;
        turning(cv, right - s / 2., ry + rh / 2., s * 9. / 24., tokens::size::STROKE_MARK, violet::mix(d.key, d.ink_1, 0.2), d.ink_1);
    }
    cv.reset_clip();
    if deck {
        let (word, glyph) = if mode == Pairing::Code { ("Scan the Mac’s code", "camera") } else { ("Show my code instead", "qr") };
        large_key(cv, f, foot_key(), word, glyph, press == Some(Press::Foot), &d);
    }
    draw_sides(a, cv, &d);
    draw_notice(a, cv, f, &d, !fp::look().dark);
}

/// The large key of a deck in a dress of its own (parts::large_key takes the phone's boxes):
/// its plate key (pressed: key-pressed, 2 in at every edge), the picture 32 and the word in the
/// key's type with `title` tracking, centred; with `keys: split` the word left, the picture right.
fn large_key(cv: &mut Canvas, f: &Typography, (x, y, w, h): (f32, f32, f32, f32), word: &str, glyph: &str, pressed: bool, d: &fp::Roles) {
    let travel = if pressed { tokens::press::TRAVEL } else { 0. };
    fp::plate(cv, fp::bounds(x + travel, y + travel, w - 2. * travel, h - 2. * travel), if pressed { d.key_pressed } else { d.key });
    let look = fp::look();
    // pressed, the word and the picture shrink with the plate round its middle (parts::key)
    let k = (h - 2. * travel) / h;
    let (x, y, w, h) = (x + w * (1. - k) / 2., y + h * (1. - k) / 2., w * k, h * k);
    let base = look.key_text();
    let style = fp::Style { tracking_em: fp::t().title.tracking_em, size: base.size * k, line: base.line * k, ..base };
    let (side, gap, pad) = (tokens::size::ICON_LG * k, tokens::space::S8 * k, tokens::space::S24 * k);
    let top = y + (h - style.line) / 2.;
    if look.is("keys", "split") {
        let small = side * look.key_icon_scale;
        f.label(cv, style, word, x + pad, top, d.ink_1);
        fp::icon(cv, glyph, x + w - pad - side + (side - small) / 2., y + (h - small) / 2., small, d.ink_1);
    } else {
        let left = x + (w - side - gap - f.width(style, word)) / 2.;
        fp::icon(cv, glyph, left, y + (h - side) / 2., side, d.ink_1);
        f.label(cv, style, word, left + side + gap, top, d.ink_1);
    }
}
pub fn draw(a: &Agent, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
    cv.fill(cv.bounds(), fp::look().opposite.chassis);
    let edit = &a.composer;
    let now = Instant::now();
    let up = edit.keyboard_at(now);
    let rows = edit.field_rows(f);
    let top = edit.plate_y(rows.len());
    let tools_y = edit.tool_y();
    let field_y = edit.field_y(rows.len());
    let dress = &fp::look().opposite;
    let tone = |p: Press| if edit.press == Some(p) { dress.key_pressed } else { dress.key };
    let _ = tone;
    if a.lines.iter().all(|(user, _)| !*user) && a.partial.is_none() {
        // the first screen: the agent's figure at rest, the heading, four suggestions
        let first = edit.first(f);
        let style = fp::t().readout_md;
        let room = fp::parts::TOP + tokens::size::CONTROL_MD + tokens::space::S8;
        // all of it inside the conversation's window: what passes its foot is cut there
        cv.set_clip(fp::bounds(0., WINDOW_TOP, tokens::device::HANDSET.width, (top - tokens::layout::SEAM - WINDOW_TOP).max(0.)));
        // the ring of fine dust, whatever form stands at the top edge; while you talk here it
        // gives way (one figure at a time)
        let mut ring = edit.first_ring.borrow_mut();
        if first.ring >= room && !talking(a) {
            let (mode, level, accent) = first_state(a);
            ring.step(mode, level);
            let dress = &fp::look().opposite;
            ring.dust.draw(cv, tokens::layout::MARGIN + FIRST_INSET, first.ring, FIRST_SIDE, if accent { dress.accent } else { dress.ink_1 });
        } else {
            ring.hide();
        }
        drop(ring);
        edit.pending_ring.borrow_mut().hide();
        if first.heading >= room {
            f.label(cv, style, "Ask,", tokens::layout::INSET, first.heading, fp::look().opposite.ink_1);
            for (i, line) in first.lines.iter().enumerate() {
                f.label(cv, style, line, tokens::layout::INSET, first.heading + style.line * (i + 1) as f32, fp::look().opposite.ink_3);
            }
        }
        let module = tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT);
        for (i, (one, two)) in TIPS.iter().enumerate() {
            let x = tokens::layout::MARGIN + (2. * module + 2. * tokens::layout::SEAM) * (i % 2) as f32;
            let sy = first.tips + (module + tokens::layout::SEAM) * (i / 2) as f32;
            if sy < room {
                continue;
            }
            fp::tile(cv, fp::bounds(x, sy, 2. * module + tokens::layout::SEAM, module), fp::look().opposite.key);
            let words = format!("{one} {two}");
            for (n, line) in fp::parts::wrap(f, fp::t().label, &words, 2. * module + tokens::layout::SEAM - 2. * tokens::layout::PAD_LG).iter().enumerate() {
                f.label(cv, fp::t().label, line, x + tokens::layout::PAD_LG, sy + tokens::layout::PAD + fp::t().label.line * n as f32, fp::look().opposite.ink_1);
            }
        }
        cv.reset_clip();
    } else {
        edit.first_ring.borrow_mut().hide();
        draw_log(a, cv, f, top);
    }
    fp::plate(cv, fp::bounds(12., top, 336., tools_y + 40. - top), fp::look().opposite.key);
    for (index, x, w) in edit.chips(f) {
        fp::plate(cv, fp::bounds(x, top + 8., w, 24.), fp::look().opposite.key_well);
        f.label(
            cv,
            fp::t().caption,
            ATTACHMENTS[index].1,
            x + 6.,
            top + 11.,
            fp::look().opposite.ink_1,
        );
        fp::icon(cv, "close", x + w - 15., top + 14., 10., fp::look().opposite.ink_2);
    }
    let field_x = Composer::field_x();
    cv.set_clip(fp::bounds(field_x, field_y, FIELD_W, 24. * rows.len() as f32));
    let entry = edit
        .dictation
        .as_ref()
        .map(|d| {
            if !d.heard.is_empty() {
                d.heard.as_str()
            } else if d.ready {
                "Listening"
            } else if d.finishing {
                "Transcribing…"
            } else {
                "Starting dictation…"
            }
        })
        .unwrap_or_else(|| {
            if edit.draft.is_empty() {
                "Ask the agent"
            } else {
                &edit.draft
            }
        });
    if edit.dictation.is_some() {
        for i in 0..12 {
            let amplitude = edit
                .dictation
                .as_ref()
                .filter(|d| d.ready)
                .map_or(0., |_| a.level);
            let h = (20. * amplitude * (0.25 + 0.75 * ((i as f32 * 2.3).sin()).abs())).max(2.);
            cv.round_rect(
                fp::bounds(field_x + 5. * i as f32, field_y + 12. - h / 2., 3., h),
                3.,
                fp::look().opposite.ink_1,
            );
        }
        // what was heard, 12 after the voice (58 wide, 20 high round the field's middle) and
        // centred on it, in the second ink until there are words
        let ink = if edit.dictation.as_ref().is_some_and(|d| !d.heard.is_empty()) { fp::look().opposite.ink_1 } else { fp::look().opposite.ink_2 };
        let caption = fp::t().caption;
        f.label(cv, caption, entry, field_x + 58. + tokens::space::S12, field_y + 12. - caption.line / 2., ink);
    } else if edit.draft.is_empty() {
        f.label(cv, fp::t().body, entry, field_x, field_y, fp::look().opposite.ink_3)
    } else {
        for (i, row) in rows.iter().enumerate() {
            f.label(cv, fp::t().body, row, field_x, field_y + 24. * i as f32, fp::look().opposite.ink_1);
        }
    }
    cv.reset_clip();
    // a key in the well, pressed, takes 30 % of the ink (parts::key_tones, Tone::Well)
    let well = |on: bool| if on { violet::mix(dress.key_well, dress.ink_1, 0.3) } else { dress.key_well };
    let (plus, mic, send) = (edit.press == Some(Press::Plus), edit.press == Some(Press::Mic), edit.press == Some(Press::Send));
    square(cv, 20., tools_y, 32., "plus", well(plus), dress.ink_1, plus);
    square(
        cv,
        272.,
        tools_y,
        32.,
        if edit.dictation.is_some() {
            "check"
        } else {
            "mic"
        },
        match (edit.dictation.is_some(), mic) {
            (true, false) => dress.strong,
            (true, true) => dress.strong_pressed,
            (false, on) => well(on),
        },
        if edit.dictation.is_some() {
            dress.on_strong
        } else {
            dress.ink_1
        },
        mic,
    );
    // the orange key: the accent of the agent's dress, lit from its corner and grained as
    // every accent key is (the library's surface, round 25)
    let glyph = if !edit.draft.trim().is_empty() || !edit.attachments.is_empty() {
        "arrow-up"
    } else if talking(a) {
        // talking with it here: the key stops
        "stop"
    } else {
        "wave"
    };
    let (kx, side) = (308., tokens::size::CONTROL_SM);
    let step = fp::parts::grain_step();
    edit.grain_drawn.set(step);
    // its glyph changed: it pops, 0.8 → 1.08 → 1 round its middle (agent.js:306)
    let (was, _) = edit.key_pop.get();
    if was != glyph {
        edit.key_pop.set((glyph, if was.is_empty() { None } else { Some(now) }));
    }
    let pop = edit.key_pop.get().1.map_or(1., |at| motion::key_pop(now.saturating_duration_since(at).as_secs_f32()));
    // pressed, it travels 2 px per edge in the accent's pressed tone, its icon with it
    let travel = if send { tokens::press::TRAVEL } else { 0. };
    let fill = if send { dress.accent_pressed } else { dress.accent };
    let key = fp::bounds(kx + travel, tools_y + travel, side - 2. * travel, side - 2. * travel);
    let small = tokens::size::ICON_XS * (side - 2. * travel) / side;
    let orange = |cv: &mut Canvas| {
        fp::parts::grain_surface(cv, key, fp::look().corner.key * fp::SCALE, fill, step);
        fp::icon(cv, glyph, kx + (side - small) / 2., tools_y + (side - small) / 2., small, dress.on_accent);
    };
    popped(edit, cv, &[(key, fp::look().corner.key, fill)], (kx + side / 2., tools_y + side / 2.), pop, 1., orange);
    if !edit.message.is_empty() {
        f.label(cv, fp::t().caption, &edit.message, 24., top - 22., fp::look().opposite.ink_2)
    }
    if !edit.typing {
        fp::home_indicator(cv)
    }
    if up >= 1. {
        edit.keys.draw_dark(cv, fonts)
    } else if up > 0. {
        // the keyboard drawn standing, then put as far down as it still is
        let mut s = edit.scratch(cv.w, cv.h);
        edit.keys.draw_dark(&mut s, fonts);
        motion::lowered(cv, &s, violet::keyboard::TOP, fp::px((1. - up) * violet::keyboard::HEIGHT));
    }
    // the menu of the plus key opens above it, from its corner by the key
    let mut pop = edit.attach_pop.get();
    if edit.attachment_menu { pop.show(now) } else { pop.hide(now) }
    if let Some((scale, alpha)) = pop.frame(now) {
        let start = tools_y - ATTACH_MENU_ABOVE;
        let frame = fp::bounds(20., start, attach_menu_w(f), ATTACH_MENU_H);
        let dress = &fp::look().opposite;
        popped(edit, cv, &[(frame, fp::look().corner.key, dress.strong)], (20., start + ATTACH_MENU_H), scale, alpha, |cv| draw_attach_menu(cv, f, start));
    }
    edit.attach_pop.set(pop);
    // the conversation's menu opens under the key at the top right, from its corner
    let mut pop = edit.menu_pop.get();
    if edit.menu { pop.show(now) } else { pop.hide(now) }
    if let Some((scale, alpha)) = pop.frame(now) {
        let labels = menu(a);
        let plates: Vec<_> = (0..labels.len()).map(|i| (fp::bounds(92., 97. + 52. * i as f32, 256., 48.), fp::look().corner.key, fp::look().opposite.key)).collect();
        popped(edit, cv, &plates, (348., 97.), scale, alpha, |cv| {
            for (i, label) in labels.iter().enumerate() {
                let y = 97. + 52. * i as f32;
                fp::plate(cv, fp::bounds(92., y, 256., 48.), fp::look().opposite.key);
                f.label(cv, fp::t().body, label, 108., y + 12., fp::look().opposite.ink_1)
            }
        });
    }
    edit.menu_pop.set(pop);
    // over everything: the two sides along the top edge, then a notice
    let dress = fp::look().opposite;
    draw_sides(a, cv, &dress);
    draw_notice(a, cv, f, &dress, !fp::look().dark);
}
/// The menu of the plus key: the strong plate with its own print (os/menu.js), in the agent's
/// dress, its rows of 44 separated by a hairline (fp-menu-item), the last without.
fn draw_attach_menu(cv: &mut Canvas, f: &Typography, start: f32) {
    let dress = &fp::look().opposite;
    let (row, label, icon_side) = (tokens::size::ROW_SM, fp::t().label, tokens::size::ICON_SM);
    let menu_w = attach_menu_w(f);
    fp::plate(cv, fp::bounds(20., start, menu_w, ATTACH_MENU_H), dress.strong);
    for (i, (name, _, icon)) in ATTACHMENTS.iter().enumerate() {
        let y = start + i as f32 * row;
        let lead = 20. + tokens::layout::PAD_LG;
        fp::icon(cv, icon, lead, y + (row - icon_side) / 2., icon_side, dress.on_strong);
        f.label(cv, label, name, lead + icon_side + tokens::space::S12, y + (row - label.line) / 2., dress.on_strong);
        if i + 1 < ATTACHMENTS.len() {
            let hair = tokens::size::STROKE_HAIR;
            cv.round_rect_alpha(fp::bounds(20., y + row - hair, menu_w, hair), 0., dress.strong_line, (dress.strong_line >> 24) as f32 / 255.);
        }
    }
}

/// A menu as it opens or closes (`motion::Pop`): at rest drawn as it is; moving, drawn at rest
/// into the scratch screen over its plates' own tones, then put onto the screen at `scale`
/// round `anchor` (logical px) and at `alpha`, cut by its plates (frame, corner, tone).
#[allow(clippy::too_many_arguments)]
fn popped(edit: &Composer, cv: &mut Canvas, plates: &[(violet::Rect, f32, u32)], anchor: (f32, f32), scale: f32, alpha: f32, draw: impl FnOnce(&mut Canvas)) {
    // (at its size: drawn as it is; a pop past its size, 1.08, is scaled too)
    if (scale - 1.).abs() < 0.001 && alpha >= 0.999 {
        draw(cv);
        return;
    }
    let mut s = edit.scratch(cv.w, cv.h);
    for &(frame, _, tone) in plates {
        s.fill(frame, tone);
    }
    draw(&mut s);
    let shapes: Vec<_> = plates.iter().map(|&(frame, corner, _)| (frame, corner * fp::SCALE)).collect();
    motion::scaled(cv, &s, &shapes, (anchor.0 * fp::SCALE, anchor.1 * fp::SCALE), scale, alpha);
}

/// The agent's screen as it stands now: the conversation once paired, else the pairing screen,
/// which comes and goes as a pane from the bottom (handset.js `pane(host, { from: 'bottom' })`,
/// round 27: on the glide). Pairing done, it goes down off the conversation (the last picture
/// of it); unpaired, it comes up over the conversation, both drawn as they are.
pub fn frame(a: &Agent, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
    let edit = &a.composer;
    let paired = a.paired();
    let now = Instant::now();
    let mut pane = edit.pane.get();
    match edit.pane_was.replace(Some(paired)) {
        None => pane.set(if paired { 0. } else { 1. }),
        Some(was) if was != paired => {
            if paired && !motion::reduced() {
                let mut last = Canvas::new(cv.w, cv.h);
                last.copy_rows(cv, 0, cv.h as i32);
                *edit.pane_under.borrow_mut() = Some(last);
            }
            if !paired {
                // a new pane: its code arrives anew, ring by ring
                edit.pair.code_shown.set(None);
            }
            pane.go(!paired, now);
        }
        Some(_) => {}
    }
    let v = pane.at_now(now);
    edit.pane.set(pane);
    let down = fp::px((1. - v) * tokens::device::HANDSET.height);
    if !pane.moving() {
        edit.pane_under.borrow_mut().take();
    }
    if !pane.moving() {
        if paired { draw(a, cv, f, fonts) } else { pairing(a, cv, f) }
    } else if paired {
        draw(a, cv, f, fonts);
        if let Some(last) = edit.pane_under.borrow().as_ref() {
            motion::lowered(cv, last, 0, down);
        }
    } else {
        draw(a, cv, f, fonts);
        let mut s = edit.scratch(cv.w, cv.h);
        pairing(a, &mut s, f);
        motion::lowered(cv, &s, 0, down);
    }
}

/// Talking with the agent here, on its own screen (a voice session while the screen is open).
fn talking(a: &Agent) -> bool {
    a.home_session && !a.muted
}

/// The ring over the first words: ink while it listens, the accent while it thinks and speaks.
/// The screen open, the agent is with you: at rest it listens (agent.js `set('listening')`),
/// with your voice in it only while you talk here.
fn first_state(a: &Agent) -> (dust::Mode, f32, bool) {
    if a.activity == Activity::Thinking {
        (dust::Mode::Think, 0., true)
    } else if a.speaking || a.activity == Activity::Speaking {
        (dust::Mode::Speak, a.out_level, true)
    } else {
        (dust::Mode::Listen, if talking(a) { a.level } else { 0. }, false)
    }
}

/// Display prints the agent's edge now: on a phone whose band lies over the app, while the
/// agent's voice is live (Display's edge is on with the voice: `voice` with its first word 1,
/// main.rs) and the edge is the agent's form.
fn display_edge(a: &Agent) -> bool {
    a.composer.edge_by_display && fp::look().is("agentForm", "edge") && (a.home_session || !a.muted || a.speaking || a.activity == Activity::Speaking)
}

/// What the agent is doing, as the two sides along the top edge show it.
fn phase(a: &Agent) -> fp::edge::Phase {
    if a.activity == Activity::Thinking {
        fp::edge::Phase::Thinking
    } else if a.speaking || a.activity == Activity::Speaking {
        fp::edge::Phase::Speaking
    } else if a.home_session && !a.muted {
        fp::edge::Phase::Listening
    } else {
        fp::edge::Phase::Idle
    }
}

/// The menu of the plus key is as wide as its longest line: the picture's 48 before it, 16
/// after (agent-app-attach: 182).
fn attach_menu_w(f: &Typography) -> f32 {
    48. + ATTACHMENTS.iter().map(|(name, _, _)| f.width(fp::t().label, name)).fold(0., f32::max) + tokens::space::S16
}

fn menu(a: &Agent) -> Vec<String> {
    let mut rows = vec!["New conversation".into()];
    if let Some((_, title)) = &a.built {
        rows.push(format!("Open {title}"))
    }
    rows.push("Unpair Mac".into());
    rows.push("Cancel".into());
    rows
}
impl Agent {
    /// A finger came down (device pixels; `t_us` the runtime's stamp): a key under it takes its
    /// pressed tone; in the conversation's window the finger may become a scroll.
    pub fn touch_down(&mut self, x: i32, y: i32, t_us: u64, f: &Typography) {
        let (lx, ly) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        let now = std::time::Instant::now();
        let talk = has_talk(self);
        let paired = self.paired();
        let press = if paired {
            // (round 35: no keys at the top of the conversation)
            None
        } else {
            pair_hit(self, f, lx, ly)
        };
        let edit = &mut self.composer;
        let on_keys = edit.typing && y >= violet::keyboard::TOP;
        let free = paired && talk && !edit.menu && !edit.attachment_menu && !on_keys;
        let foot = edit.plate_y(edit.field_rows(f).len()) - tokens::layout::SEAM;
        let scrolling = free && (tokens::layout::MARGIN..tokens::layout::MARGIN + FULL).contains(&lx) && (WINDOW_TOP..foot).contains(&ly);
        let caught = scrolling && edit.log.borrow_mut().scroll.down(ly, fp::scroll::stamp(t_us, now), now);
        // the composer's three keys, where compose_tap takes them
        let tools_y = edit.tool_y();
        let tool = (paired && !on_keys && (tools_y..tools_y + 40.).contains(&ly)).then(|| {
            if lx >= 306. {
                Some(Press::Send)
            } else if lx >= 268. {
                Some(Press::Mic)
            } else if lx <= 55. {
                Some(Press::Plus)
            } else {
                None
            }
        });
        let press = press.or(tool.flatten());
        edit.press = if caught || edit.menu || edit.attachment_menu { None } else { press };
        // a key is felt and drawn down on the frame the finger lands (fp-button; keyboard.js)
        if let Some(feel) = edit.press.and_then(Press::feel) {
            fp::feel::haptic(feel);
        }
        if on_keys && paired && !edit.menu && !edit.attachment_menu && edit.dictation.is_none() {
            edit.keys.pressed = edit.keys.key_for_text(x, y, &edit.draft);
            if edit.keys.pressed.is_some() {
                fp::feel::haptic("tick");
            }
        }
        edit.touch = Some(Touch { x: lx, y: ly, scrolling, caught, moved: caught });
        self.dirty = true;
    }

    /// The finger moved: off a key it lets the key go; in the window, past the slop and more
    /// up and down than across, the conversation follows it one to one.
    pub fn touch_move(&mut self, x: i32, y: i32, t_us: u64) {
        let (lx, ly) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        let edit = &mut self.composer;
        let Some(touch) = edit.touch.as_mut() else { return };
        let (dx, dy) = (lx - touch.x, ly - touch.y);
        if dx.abs().max(dy.abs()) > tokens::press::CANCEL_DISTANCE && (edit.press.take().is_some() | edit.keys.pressed.take().is_some()) {
            self.dirty = true;
        }
        if !touch.scrolling {
            return;
        }
        if !touch.moved && dy.abs() > tokens::gesture::SLOP && dy.abs() >= dx.abs() {
            touch.moved = true;
            edit.press = None;
        }
        let t_us = fp::scroll::stamp(t_us, std::time::Instant::now());
        let mut log = edit.log.borrow_mut();
        if touch.moved {
            log.scroll.moved(ly, t_us);
            self.dirty = true;
        } else {
            log.scroll.sample(ly, t_us);
        }
    }

    /// The finger lifted. True when the touch was the conversation's (it presses nothing).
    pub fn touch_up(&mut self, t_us: u64) -> bool {
        let edit = &mut self.composer;
        if edit.press.take().is_some() | edit.keys.pressed.take().is_some() {
            self.dirty = true;
        }
        let Some(touch) = edit.touch.take() else { return false };
        if touch.scrolling {
            let now = std::time::Instant::now();
            let mut log = edit.log.borrow_mut();
            if touch.moved {
                // let go, it runs on by its speed, or comes back from past an end
                log.scroll.up(fp::scroll::stamp(t_us, now), now);
                self.dirty = true;
                return true;
            }
            log.scroll.cancel(now);
        }
        touch.caught
    }

    pub fn cancel_dictation(&mut self) {
        if let Some(d) = self.composer.dictation.take() {
            self.send_json(serde_json::json!({"t":"dictation","action":"cancel","id":d.token}));
            self.update_mic();
        }
    }
    fn dictate(&mut self) {
        // the microphone key (agent.js: felt as it is let go, too)
        fp::feel::haptic("press");
        if let Some(d) = self.composer.dictation.as_mut() {
            if !d.finishing {
                d.ready = false;
                d.finishing = true;
                let token = d.token;
                self.update_mic();
                self.send_json(serde_json::json!({"t":"dictation","action":"finish","id":token}));
            }
            return;
        }
        if self.session.is_none() {
            self.composer.message = "Waiting for the paired Mac".into();
            return;
        }
        let token = u32::from_le_bytes(super::secure::random());
        self.muted = true;
        self.home_session = false;
        self.pending_mic_wake = false;
        self.update_mic();
        self.send_json(serde_json::json!({"t":"mic","listening":false,"end":true}));
        self.composer.typing = false;
        self.composer.message.clear();
        self.composer.dictation = Some(Dictation {
            token,
            ready: false,
            finishing: false,
            heard: String::new(),
            began: std::time::Instant::now(),
        });
        self.send_json(serde_json::json!({"t":"dictation","action":"start","id":token}));
    }
    pub fn dictation_reply(&mut self, packet: &serde_json::Value) {
        let Some(d) = self.composer.dictation.as_mut() else {
            return;
        };
        if packet["id"].as_u64() != Some(u64::from(d.token)) {
            return;
        }
        if let Some(text) = packet["text"].as_str() {
            d.heard = text.chars().take(1024).collect();
        }
        if packet["ready"] == true && !d.finishing {
            d.ready = true;
        }
        if packet["final"] == true {
            let text = std::mem::take(&mut d.heard);
            self.composer.dictation = None;
            self.composer.typing = true;
            if !text.trim().is_empty() {
                let draft = &mut self.composer.draft;
                if !draft.is_empty() && draft.len() < 1024 {
                    draft.push(' ')
                }
                for ch in text.trim().chars() {
                    if draft.len() + ch.len_utf8() > 1024 {
                        break;
                    }
                    draft.push(ch)
                }
            }
            if let Some(error) = packet["error"].as_str() {
                self.composer.message = error.chars().take(100).collect();
            }
        }
        self.update_mic();
        self.dirty = true;
    }
    pub fn typed_key(&mut self, key: Key) {
        if self.composer.dictation.is_some() {
            return;
        }
        if key == Key::Go {
            self.send_draft()
        } else {
            self.composer
                .keys
                .press(key, &mut self.composer.draft, 1024);
        }
        self.dirty = true
    }
    fn send_draft(&mut self) {
        if self.composer.dictation.is_some() {
            return;
        }
        let mut message = self.composer.draft.trim().to_string();
        if !self.composer.attachments.is_empty() {
            if message.is_empty() {
                message.push_str("Look at this");
            }
            let tags = self
                .composer
                .attachments
                .iter()
                .map(|&i| ATTACHMENTS[i].1)
                .collect::<Vec<_>>()
                .join(", ");
            message.push_str(&format!(" [{tags}]"));
        }
        if message.is_empty() {
            return;
        }
        if self.session.is_none() {
            self.composer.message = "Waiting for the paired Mac".into();
            return;
        }
        // handing words to the agent (agent.js `say`)
        fp::feel::haptic("press");
        self.send_json(serde_json::json!({"t":"typed","text":message}));
        self.composer.typing = false;
        self.composer.draft.clear();
        self.composer.attachments.clear();
        self.composer.message.clear();
    }
    /// A new conversation (the reference draws the log anew).
    fn new_conversation(&mut self) {
        let edit = &mut self.composer;
        edit.log.borrow_mut().at_end = true;
        edit.draft.clear();
        edit.attachments.clear();
        edit.message.clear();
        edit.typing = false;
        self.cancel_dictation();
        self.lines.clear();
        self.partial = None
    }

    pub fn compose_tap(&mut self, x: i32, y: i32, f: &Typography) {
        let edit = &mut self.composer;
        let (lx, ly) = (x as f32 / 2., y as f32 / 2.);
        if edit.attachment_menu {
            edit.attachment_menu = false;
            let start = edit.tool_y() - ATTACH_MENU_ABOVE;
            if (20. ..20. + attach_menu_w(f)).contains(&lx) && (start..start + ATTACH_MENU_H).contains(&ly) {
                // a choice in a menu (menu.js)
                fp::feel::haptic("tick");
                let i = (((ly - start) / 44.) as usize).min(ATTACHMENTS.len() - 1);
                if i == NEW_CONVERSATION {
                    // round 35 (agent.js): what was said, asked and attached goes; it listens
                    self.new_conversation();
                } else if !edit.attachments.contains(&i) {
                    edit.attachments.push(i);
                }
            }
            self.dirty = true;
            return;
        }
        if edit.menu {
            edit.menu = false;
            let n = ((ly - 97.) / 52.).floor() as i32;
            if lx >= 92. && ly >= 97. && n <= 1 + i32::from(self.built.is_some()) {
                // a choice in a menu (menu.js)
                fp::feel::haptic("tick");
            }
            if lx >= 92. && ly >= 97. {
                if n == 0 {
                    self.new_conversation()
                } else if n == 1 && self.built.is_some() {
                    let name = self.built.as_ref().unwrap().0.clone();
                    self.open_app(&name)
                } else if n == 1 + i32::from(self.built.is_some()) {
                    self.unpair(true)
                }
            }
            self.dirty = true;
            return;
        }
        let tools_y = edit.tool_y();
        let top = edit.plate_y(edit.field_rows(f).len());
        if edit.typing && y >= violet::keyboard::TOP {
            if let Some(k) = edit.keys.key_for_text(x, y, &edit.draft) {
                self.typed_key(k)
            }
        } else if ly >= top && ly < tools_y + 40. {
            if !edit.attachments.is_empty() && ly < top + 32. {
                if let Some((index, _, _)) = edit
                    .chips(f)
                    .iter()
                    .find(|(_, x, w)| lx >= *x && lx < *x + *w)
                {
                    edit.attachments.retain(|i| i != index);
                }
            } else if ly >= tools_y
                && lx >= 306.
                && (!edit.draft.trim().is_empty() || !edit.attachments.is_empty())
            {
                self.send_draft()
            } else if ly >= tools_y && lx >= 306. && edit.dictation.is_none() {
                self.toggle_voice();
                if self.home_session {
                    violet::home();
                }
            } else if ly >= tools_y && lx >= 268. {
                self.dictate()
            } else if ly >= tools_y && lx <= 55. {
                edit.attachment_menu = true
            } else {
                edit.typing = true;
                edit.message.clear()
            }
        } else {
            let first = edit.first(f).tips;
            if self.lines.iter().all(|(user, _)| !*user)
                && ly >= first
                && ly < first + 166.
                && lx >= 12.
                && lx <= 348.
            {
                let i = (((ly - first) / 85.) as usize).min(1) * 2 + usize::from(lx >= 182.);
                let tip = TIPS[i];
                edit.draft = format!("{} {}", tip.0, tip.1);
                self.send_draft()
            }
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_square_keys_and_the_orange_key_press_as_they_go_down_and_the_plain_ones_do_not() {
        for p in [Press::Close, Press::New, Press::Plus, Press::Mic, Press::Send] {
            assert_eq!(p.feel(), Some("press"), "{p:?}");
        }
        assert_eq!(Press::Foot.feel(), None);
        assert_eq!(Press::Local.feel(), None);
    }

    #[test]
    fn the_ring_stands_where_the_answer_will_be() {
        let asked = [(true, "Build a weather application")];
        // thinking: alone, after everything
        assert_eq!(pending_index(true, false, &asked), Some(1));
        // speaking with nothing of its words yet: alone; with its words: over them
        assert_eq!(pending_index(false, true, &asked), Some(1));
        let saying = [(true, "Build a weather application"), (false, "I would write")];
        assert_eq!(pending_index(false, true, &saying), Some(1));
        // thinking again after an answer: a new place under it
        assert_eq!(pending_index(true, false, &saying), Some(2));
        // listening: none
        assert_eq!(pending_index(false, false, &saying), None);
    }

    #[test]
    fn an_item_is_as_high_as_its_ring_and_words() {
        let line = fp::t().body.line;
        assert_eq!(item_height(false, true, 0), PENDING_SIDE);
        assert_eq!(item_height(false, true, 2), PENDING_SIDE + tokens::space::S8 + 2. * line);
        assert_eq!(item_height(false, false, 3), 3. * line);
        assert_eq!(item_height(true, false, 1), line + 2. * tokens::layout::PAD);
    }

    #[test]
    fn a_still_grain_asks_for_no_frames() {
        // the grain moves only when it is live: otherwise the key alone never wakes the screen
        let c = Composer::new();
        assert_eq!(c.grain_due(), fp::parts::grain_live() && fp::parts::grain_step() != 0);
        c.grain_drawn.set(fp::parts::grain_step());
        assert!(!c.grain_due());
    }

    #[test]
    fn the_first_ring_rides_on_the_text_box() {
        let f = Typography::load();
        let mut c = Composer::new();
        // the text box's keys 12 + 8 over the bottom edge, or over the keyboard
        assert_eq!(c.tool_y(), 748.);
        let first = c.first(&f);
        // 128 across, 4 over the heading and the log's 16: at (16, 254) over the tips at 494
        // (agent-app), on whole points
        assert_eq!(FIRST_SIDE, 128.);
        assert_eq!(first.tips, 494.);
        assert_eq!(first.ring, 254.);
        assert_eq!(first.heading - first.ring, 147.5);
        c.typing = true;
        // the keyboard glides up; once there, the text box rides on it
        let now = Instant::now();
        assert_eq!(c.keyboard_at(now), 0.);
        let rising = c.keyboard_at(now + std::time::Duration::from_millis(16));
        assert!(rising > 0. && rising < 0.1 && c.tool_y() < 748. && c.tool_y() > 516., "{rising}");
        // nine tenths of the way or more after one response, not yet at rest
        let most = c.keyboard_at(now + std::time::Duration::from_secs_f32(fp::spring::GLIDE_OPEN));
        assert!(most >= 0.9 && most < 1. && c.tool_y() < 748. && c.tool_y() > 516., "{most}");
        c.keyboard_at(now + std::time::Duration::from_secs(2));
        assert_eq!(c.tool_y(), 516.);
        let up = c.first(&f);
        // the keyboard up, it no longer fits: it starts at the window's top (agent-app-typing;
        // round 35, no row of keys over it: the ring at 64)
        assert_eq!(up.ring, WINDOW_TOP + 32.);
        assert_eq!(up.ring, 64.);
        assert_eq!(up.tips, 304.);
        assert_eq!(up.heading - up.ring, first.heading - first.ring);
        assert_eq!(up.tips - up.ring, first.tips - first.ring);
    }
}
