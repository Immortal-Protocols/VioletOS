use super::{Activity, Agent};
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
const ATTACHMENTS: [(&str, &str, &str); 4] = [
    ("A photo", "Photo", "image"),
    ("Take a picture", "Picture", "camera"),
    ("A file", "File", "file"),
    ("What is on screen", "This screen", "copy"),
];
/// The agent as a figure: the chosen form, fed with its voice, and when it was last drawn.
pub struct Figure {
    orb: fp::orb::Orb,
    voice: fp::voice::Voice,
    drawn: std::time::Instant,
}
/// A grille (round 20) and when it was last moved on.
pub struct Grille {
    pub tape: fp::tape::Tape,
    stepped: std::time::Instant,
}
impl Grille {
    pub fn new(w: f32, h: f32) -> Self {
        Grille { tape: fp::tape::Tape::new(w, h), stepped: std::time::Instant::now() }
    }
}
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
    pub figure: std::cell::RefCell<Figure>,
    /// The agent's screen with the edge or voices chosen: the grille, large over an empty
    /// conversation. (Round 21: nothing stands between the two keys at the top.)
    pub grille: std::cell::RefCell<Grille>,
    pub log: std::cell::RefCell<Log>,
    pub sides: std::cell::RefCell<Sides>,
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
}
impl Composer {
    pub fn new() -> Self {
        Self {
            // 420 points on the first screen (HANDOFF, the agent's forms)
            figure: std::cell::RefCell::new(Figure {
                orb: fp::orb::Orb::new(420, fp::orb::Form::Orb),
                voice: fp::voice::Voice::default(),
                drawn: std::time::Instant::now(),
            }),
            grille: std::cell::RefCell::new(Grille::new(336., 88.)),
            log: std::cell::RefCell::new(Log { scroll: fp::scroll::Scroller::new(1., 0.), height: 0., view: 0., at_end: true }),
            sides: std::cell::RefCell::new(Sides { edge: fp::edge::Edge::new(tokens::device::HANDSET.width), stepped: std::time::Instant::now(), was: fp::edge::Phase::Idle }),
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
        }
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
/// Where the first screen stands: the figure, the heading, the four suggestions. All of it
/// rides on the text box, which rides on the keyboard.
struct First {
    figure: f32,
    heading: f32,
    lines: Vec<String>,
    tips: f32,
}
const FIGURE: f32 = 96.;
impl Composer {
    fn first(&self, f: &Typography) -> First {
        let rows = self.field_rows(f).len();
        let module = tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT);
        let tips = self.plate_y(rows) - tokens::layout::STACK_XL - tokens::layout::SEAM - 2. * module - tokens::layout::SEAM;
        let style = fp::t().readout_md;
        let lines = fp::parts::wrap(f, style, "or say what to build", tokens::device::HANDSET.width - 2. * tokens::layout::INSET);
        let heading = tips - tokens::layout::STACK_MD - 0.5 - style.line * (1 + lines.len()) as f32;
        First { figure: (heading - tokens::space::S20 - FIGURE).ceil(), heading, lines, tips }
    }
    /// Is the figure moving: the screen is then drawn again without waiting for news.
    pub fn lively(&self) -> bool {
        let figure = self.figure.borrow();
        figure.orb.lively() || figure.voice.lively() || self.grille.borrow().tape.lively() || self.log.borrow().scroll.moving() || self.sides.borrow().edge.phase != fp::edge::Phase::Idle
    }
    fn tool_y(&self) -> f32 {
        if self.typing {
            520.
        } else {
            748.
        }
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
            if f.width(fp::t().body, &row) > 312. && row.len() > ch.len_utf8() {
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
fn square(cv: &mut Canvas, x: f32, y: f32, side: f32, icon: &str, color: u32, ink: u32) {
    fp::plate(cv, fp::bounds(x, y, side, side), color);
    let size = if side < 36. { 16. } else { 20. };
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
const NEW_KEY: (f32, f32, f32) = (tokens::device::HANDSET.width - tokens::layout::MARGIN - tokens::size::CONTROL_MD, 40., tokens::size::CONTROL_MD);
/// Where what scrolls begins: under the two keys and the 8 below them (`.ag-top`).
const WINDOW_TOP: f32 = 40. + tokens::size::CONTROL_MD + tokens::space::S8;
const FULL: f32 = tokens::device::HANDSET.width - 2. * tokens::layout::MARGIN;

fn in_key(k: (f32, f32, f32), x: f32, y: f32) -> bool {
    x >= k.0 && x < k.0 + k.2 && y >= k.1 && y < k.1 + k.2
}

/// What a notice says, since when, and for how long (os/isle.js: 4 s unless told otherwise).
pub struct Notice {
    pub heading: String,
    pub message: String,
    pub shown: std::time::Instant,
    pub lasts: std::time::Duration,
}
impl Notice {
    pub fn new(heading: impl Into<String>, message: impl Into<String>, ms: u64) -> Self {
        Notice { heading: heading.into(), message: message.into(), shown: std::time::Instant::now(), lasts: std::time::Duration::from_millis(ms) }
    }
    pub fn over(&self) -> bool {
        self.shown.elapsed() >= self.lasts
    }
}

/// A notice over the agent's screen: a box of the screen it stands on (os/isle.js), so in the
/// agent's dress: its `raised` tone, `ink-1` for the heading and `ink-2` for the line.
fn draw_notice(a: &Agent, cv: &mut Canvas, f: &Typography, dress: &fp::Roles, dark: bool) {
    let Some(n) = a.notice.as_ref().filter(|n| !n.over()) else { return };
    let ((x, y, w, h), _) = fp::parts::notice_frames(f, &n.heading, &n.message, None, fp::parts::NOTICE_TOP);
    let raised = if dark { violet::mix(dress.chassis, dress.key, 0.42) } else { dress.key_pressed };
    cv.round_rect(fp::bounds(x, y, w, h), tokens::space::S12 * fp::SCALE, raised);
    let style = fp::t().label;
    let pad = tokens::space::S16;
    let room = w - 2. - 2. * pad;
    let heading = f.fit(style, &n.heading, room);
    let top = y + (h - style.line) / 2.;
    let left = x + 1. + pad;
    f.label(cv, style, &heading, left, top, dress.ink_1);
    let said = f.width(style, &heading) + f.width(style, " ");
    if !n.message.is_empty() && room - said > 0. {
        f.label(cv, style, &f.fit(style, &n.message, room - said), left + said, top, dress.ink_2);
    }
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
/// at the foot; long, it scrolls and stays at its end while words come.
fn draw_log(a: &Agent, cv: &mut Canvas, f: &Typography, top: f32) {
    let dress = &fp::look().opposite;
    let (x, w) = (tokens::layout::MARGIN, FULL);
    let foot = top - tokens::layout::SEAM;
    let view = (foot - WINDOW_TOP).max(0.);
    let body = fp::t().body;
    let (pad, pad_lg, gap) = (tokens::layout::PAD, tokens::layout::PAD_LG, tokens::space::S16);
    let items: Vec<(bool, Vec<String>)> = a
        .lines
        .iter()
        .map(|(b, v)| (*b, v.as_str()))
        .chain(a.partial.as_deref().map(|s| (false, s)))
        .map(|(you, text)| (you, lines(f, text, if you { 0.8 * w - 2. * pad_lg } else { 0.92 * w - 2. * pad })))
        .collect();
    let high = |(you, rows): &(bool, Vec<String>)| body.line * rows.len() as f32 + if *you { 2. * pad } else { 0. };
    let total = gap + items.iter().map(high).sum::<f32>() + gap * items.len().saturating_sub(1) as f32 + gap;
    let most = (total - view).max(0.);
    let mut log = a.composer.log.borrow_mut();
    let now = std::time::Instant::now();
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
    for item in &items {
        let h = high(item);
        let (you, rows) = item;
        if y + h > WINDOW_TOP && y < foot {
            if *you {
                let text_w = rows.iter().map(|r| f.width(body, r)).fold(0., f32::max);
                let bw = (text_w + 2. * pad_lg).ceil().min(0.8 * w);
                fp::plate(cv, fp::bounds(x + w - bw, y, bw, h), dress.key);
                for (i, row) in rows.iter().enumerate() {
                    f.label(cv, body, row, x + w - bw + pad_lg, y + pad + body.line * i as f32, dress.ink_1);
                }
            } else {
                for (i, row) in rows.iter().enumerate() {
                    f.label(cv, body, row, x + pad, y + body.line * i as f32, dress.ink_1);
                }
            }
        }
        y += h + gap;
    }
    cv.reset_clip();
    round_corners(cv, x, WINDOW_TOP, w, view, fp::look().corner.plate, dress.chassis);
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
    sides.edge.draw(cv, 0., dress.accent, dress.ink_2);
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

/// The pairing screen moves: a ring turns while it pairs or while the relay is being reached.
pub fn pairing_lively(a: &Agent) -> bool {
    !fp::look().is("reduce", "on") && (pair_mode(a) == Pairing::Pairing || !a.relay_up)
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

/// One or two sentences (`.hs-line`): label type, the first in `ink-1`, the rest in `ink-2`.
/// Returns how many lines.
#[allow(clippy::too_many_arguments)]
fn sentences(cv: &mut Canvas, f: &Typography, first: &str, rest: &str, x: f32, y: f32, width: f32, ink_1: u32, ink_2: u32) -> usize {
    let style = fp::t().label;
    let words: Vec<(bool, &str)> = first.split_whitespace().map(|w| (true, w)).chain(rest.split_whitespace().map(|w| (false, w))).collect();
    let mut rows: Vec<Vec<(bool, &str)>> = vec![Vec::new()];
    for word in words {
        let row = rows.last_mut().unwrap();
        let mut line = row.iter().map(|(_, w)| *w).collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word.1);
        if !row.is_empty() && f.width(style, &line) > width {
            rows.push(vec![word]);
        } else {
            row.push(word);
        }
    }
    for (i, row) in rows.iter().enumerate() {
        let lead = row.iter().filter(|(b, _)| *b).map(|(_, w)| *w).collect::<Vec<_>>().join(" ");
        let tail = row.iter().filter(|(b, _)| !*b).map(|(_, w)| *w).collect::<Vec<_>>().join(" ");
        let top = y + style.line * i as f32;
        let mut left = x;
        if !lead.is_empty() {
            f.label(cv, style, &lead, left, top, ink_1);
            left += f.width(style, &format!("{lead} "));
        }
        if !tail.is_empty() {
            f.label(cv, style, &tail, left, top, ink_2);
        }
    }
    rows.len()
}

/// The code that pairs this phone (version and level M by the standard, a four-module quiet
/// zone inside the plate): squares, never dots, without smoothing, on the whole plate.
fn draw_code(cv: &mut Canvas, text: &str, x: f32, y: f32, side: f32, ink: u32) {
    let Ok(q) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return };
    let n = (q.size() + 8) as f32;
    let at = |o: f32, k: i32| ((o + k as f32 * side / n) * fp::SCALE).round() as i32;
    for my in 0..q.size() {
        for mx in 0..q.size() {
            if q.get_module(mx, my) {
                cv.fill(violet::Rect::new(at(x, mx + 4), at(y, my + 4), at(x, mx + 5), at(y, my + 5)), ink);
            }
        }
    }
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

/// Pairing the agent with a Mac (HANDOFF @fcf999b, 2): the key that closes, a two-line heading,
/// the plate (the code, the camera, or a turning ring), one or two sentences, the relay's
/// state in a list of one row, and at the foot one key.
pub fn pairing(a: &Agent, cv: &mut Canvas, f: &Typography) {
    let d = pair_dress();
    let theme = pair_theme();
    let mode = pair_mode(a);
    cv.fill(cv.bounds(), d.chassis);
    let press = a.composer.press;
    let tone = |p: Press| if press == Some(p) { d.key_pressed } else { d.key };
    square(cv, HEAD_KEY.0, HEAD_KEY.1, HEAD_KEY.2, "chevron-down", tone(Press::Close), d.ink_1);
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
    // the plate: a square as wide as the boxes, corner 8
    let (px, side) = (tokens::layout::MARGIN, FULL);
    let py = top + head.line * (1 + rows.len()) as f32 + tokens::layout::STACK_MD;
    let corner = fp::look().corner.tile;
    match mode {
        Pairing::Code => {
            // always light, whatever the screen's colours: a scanner needs dark on light
            fp::tile(cv, fp::bounds(px, py, side, side), theme.light.key);
            draw_code(cv, &a.pairing_url(), px, py, side, theme.light.ink_1);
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
        }
        Pairing::Pairing => {
            fp::tile(cv, fp::bounds(px, py, side, side), d.key);
            // fp-progress ring lg: 48 across (r 15.9155 of 36), 3 thick, the track line-strong
            let track = violet::mix(d.key, d.line_strong | 0xff00_0000, (d.line_strong >> 24) as f32 / 255.);
            turning(cv, px + side / 2., py + side / 2., tokens::space::S48 * 15.9155 / 36., tokens::size::STROKE_BOLD, track, d.ink_1);
        }
    }
    let (first, rest) = match mode {
        Pairing::Code => ("Open Violet Agent on your Mac.", "Show it this code to pair.".to_string()),
        Pairing::Scan => ("", "Point the camera at the code on your Mac.".to_string()),
        Pairing::NoCamera => ("", "The camera did not start. Show your own code instead.".to_string()),
        Pairing::Pairing => ("", format!("Pairing with {name}…")),
    };
    let ly = py + side + tokens::layout::STACK_MD;
    let n = sentences(cv, f, first, &rest, tokens::layout::PAD, ly, tokens::device::HANDSET.width - 2. * tokens::layout::PAD, d.ink_1, d.ink_2);
    // the relay's state: a list of one row with a lamp, or a small ring while it is reached
    let label = fp::t().label;
    let (ry, rh) = (ly + label.line * n as f32 + tokens::layout::STACK_MD, fp::look().row);
    fp::tile(cv, fp::bounds(tokens::layout::MARGIN, ry, FULL, rh), d.key);
    f.label(cv, label, if a.relay_up { "Relay connected" } else { "Connecting to the relay" }, tokens::layout::MARGIN + tokens::layout::PAD_LG, ry + (rh - label.line) / 2., d.ink_1);
    let right = tokens::layout::MARGIN + FULL - tokens::layout::PAD_LG;
    if a.relay_up {
        let lamp = tokens::size::LAMP_MD;
        fp::parts::lamp(cv, right - lamp / 2., ry + rh / 2., lamp, d.active);
    } else {
        // fp-spinner sm: 20 across (r 9 of 24), 2 thick, its track the print at 0.2
        let s = tokens::size::ICON_SM;
        turning(cv, right - s / 2., ry + rh / 2., s * 9. / 24., tokens::size::STROKE_MARK, violet::mix(d.key, d.ink_1, 0.2), d.ink_1);
    }
    if mode != Pairing::Pairing {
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
    let style = fp::Style { tracking_em: fp::t().title.tracking_em, ..look.key_text() };
    let (side, gap, pad) = (tokens::size::ICON_LG, tokens::space::S8, tokens::space::S24);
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
    let rows = edit.field_rows(f);
    let top = edit.plate_y(rows.len());
    let tools_y = edit.tool_y();
    let field_y = edit.field_y(rows.len());
    let dress = &fp::look().opposite;
    let tone = |p: Press| if edit.press == Some(p) { dress.key_pressed } else { dress.key };
    square(cv, HEAD_KEY.0, HEAD_KEY.1, HEAD_KEY.2, "chevron-up", tone(Press::Close), dress.ink_1);
    square(cv, NEW_KEY.0, NEW_KEY.1, NEW_KEY.2, "plus", tone(Press::New), dress.ink_1);
    if a.lines.iter().all(|(user, _)| !*user) && a.partial.is_none() {
        // the first screen: the agent's figure at rest, the heading, four suggestions
        let first = edit.first(f);
        let style = fp::t().readout_md;
        let room = fp::parts::TOP + tokens::size::CONTROL_MD + tokens::space::S8;
        if taped() {
            // the grille, large over the empty conversation
            if first.figure >= room {
                draw_tape(a, cv, &edit.grille, tokens::layout::MARGIN, first.figure, true);
            }
        } else if first.figure >= room {
            draw_figure(a, cv, tokens::layout::MARGIN, first.figure, FIGURE);
        }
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
    } else {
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
    cv.set_clip(fp::bounds(24., field_y, 312., 24. * rows.len() as f32));
    let entry = edit
        .dictation
        .as_ref()
        .map(|d| {
            if !d.heard.is_empty() {
                d.heard.as_str()
            } else if d.ready {
                "Listening…"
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
                fp::bounds(24. + 5. * i as f32, field_y + 12. - h / 2., 3., h),
                3.,
                fp::look().opposite.ink_1,
            );
        }
        f.label(cv, fp::t().caption, entry, 90., field_y + 3., fp::look().opposite.ink_1);
    } else if edit.draft.is_empty() {
        f.label(cv, fp::t().body, entry, 24., field_y, fp::look().opposite.ink_3)
    } else {
        for (i, row) in rows.iter().enumerate() {
            f.label(cv, fp::t().body, row, 24., field_y + 24. * i as f32, fp::look().opposite.ink_1);
        }
    }
    cv.reset_clip();
    square(cv, 20., tools_y, 32., "plus", fp::look().opposite.key_well, fp::look().opposite.ink_1);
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
        if edit.dictation.is_some() {
            fp::look().opposite.strong
        } else {
            fp::look().opposite.key_well
        },
        if edit.dictation.is_some() {
            fp::look().opposite.on_strong
        } else {
            fp::look().opposite.ink_1
        },
    );
    square(
        cv,
        308.,
        tools_y,
        32.,
        if !edit.draft.trim().is_empty() || !edit.attachments.is_empty() {
            "arrow-up"
        } else if taped() && a.home_session && !a.muted {
            // talking with it: the key stops (the grille is where the voice shows)
            "stop"
        } else {
            "wave"
        },
        fp::look().opposite.accent,
        fp::look().opposite.on_accent,
    );
    // with the edge or voices, your voice shows in the grille: no figure over the text box
    let over_box = if taped() { a.speaking || a.activity == Activity::Speaking || a.activity == Activity::Thinking } else { a.home_session || a.speaking || a.activity == Activity::Thinking };
    if over_box {
        // the agent's voice where its words will be: the chosen form, orange while it
        // thinks and speaks, ink while it listens
        let has_talk = !(a.lines.iter().all(|(user, _)| !*user) && a.partial.is_none());
        if has_talk {
            draw_figure(a, cv, tokens::layout::INSET, top - tokens::space::S16 - fp::voice::HEIGHT - tokens::space::S24, tokens::space::S24 + fp::voice::HEIGHT);
        }
    }
    if !edit.message.is_empty() {
        f.label(cv, fp::t().caption, &edit.message, 24., top - 22., fp::look().opposite.ink_2)
    }
    if edit.typing {
        edit.keys.draw_dark(cv, fonts)
    } else {
        fp::home_indicator(cv)
    }
    if edit.attachment_menu {
        let start = tools_y - 180.;
        // the menu is the strong plate with its own print (os/menu.js), in the agent's dress
        let dress = &fp::look().opposite;
        fp::plate(cv, fp::bounds(20., start, 190., 176.), dress.strong);
        for (i, (name, _, icon)) in ATTACHMENTS.iter().enumerate() {
            let y = start + i as f32 * 44.;
            fp::icon(cv, icon, 36., y + 12., 20., dress.on_strong);
            f.label(cv, fp::t().label, name, 68., y + 12., dress.on_strong);
        }
    }
    if edit.menu {
        let labels = menu(a);
        for (i, label) in labels.iter().enumerate() {
            let y = 97. + 52. * i as f32;
            fp::plate(cv, fp::bounds(92., y, 256., 48.), fp::look().opposite.key);
            f.label(cv, fp::t().body, label, 108., y + 12., fp::look().opposite.ink_1)
        }
    }
    // over everything: the two sides along the top edge, then a notice
    let dress = fp::look().opposite;
    draw_sides(a, cv, &dress);
    draw_notice(a, cv, f, &dress, !fp::look().dark);
}
/// The edge or voices chosen: the agent's own screen shows its voice and yours in the grille
/// (`taped` in os/agent.js).
fn taped() -> bool {
    let look = fp::look();
    look.is("agentForm", "edge") || look.is("agentForm", "voices")
}

/// What the agent is doing, as the grille shows it.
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

/// Move a grille on with the two voices and, if `visible`, draw it at `x`, `y`.
fn draw_tape(a: &Agent, cv: &mut Canvas, grille: &std::cell::RefCell<Grille>, x: f32, y: f32, visible: bool) {
    let phase = phase(a);
    let agent = if phase == fp::edge::Phase::Speaking { a.out_level } else { 0. };
    let you = if phase == fp::edge::Phase::Listening && a.composer.dictation.is_none() { a.level } else { 0. };
    let mut g = grille.borrow_mut();
    let now = std::time::Instant::now();
    let dt = now.duration_since(g.stepped).as_secs_f32().min(0.05);
    g.stepped = now;
    g.tape.phase = phase;
    g.tape.reduced = fp::look().is("reduce", "on");
    g.tape.push(agent, you);
    g.tape.step(dt);
    if visible {
        let look = fp::look();
        g.tape.draw(cv, x, y, look.opposite.ink_1, look.opposite.accent);
    }
}

/// The agent in its chosen form (`agentForm`): two voices and the line are drawn as a voice,
/// the three figures as a figure of fine points. One colour: ink while it listens, accent
/// while it thinks and speaks.
fn draw_figure(a: &Agent, cv: &mut Canvas, x: f32, y: f32, side: f32) {
    let look = fp::look();
    let mut figure = a.composer.figure.borrow_mut();
    let now = std::time::Instant::now();
    let dt = now.duration_since(figure.drawn).as_secs_f32();
    figure.drawn = now;
    let (thinking, speaking) = (a.activity == Activity::Thinking, a.speaking || a.activity == Activity::Speaking);
    let listening = a.home_session && !a.muted && !speaking && !thinking;
    let color = if thinking || speaking { look.opposite.accent } else { look.opposite.ink_1 };
    let level = if thinking { 0. } else { a.level };
    match fp::orb::Form::chosen() {
        // the first screen always shows a figure: with voices or the line chosen, the sphere
        Some(_) | None if side >= FIGURE => {
            let form = fp::orb::Form::chosen().unwrap_or(fp::orb::Form::Orb);
            figure.orb.form = form;
            figure.orb.mode = if thinking { fp::orb::Mode::Think } else if speaking { fp::orb::Mode::Speak } else if listening { fp::orb::Mode::Listen } else { fp::orb::Mode::Idle };
            figure.orb.push(level);
            figure.orb.advance(dt);
            figure.orb.draw(cv, x, y, side, side, color);
        }
        Some(form) => {
            figure.orb.form = form;
            figure.orb.mode = if thinking { fp::orb::Mode::Think } else if speaking { fp::orb::Mode::Speak } else { fp::orb::Mode::Listen };
            figure.orb.push(level);
            figure.orb.advance(dt);
            figure.orb.draw(cv, x, y, side, side, color);
        }
        None => {
            figure.voice.mode = if thinking { fp::voice::Mode::Think } else { fp::voice::Mode::Wave };
            figure.voice.push(level);
            figure.voice.advance(dt);
            let top = y + (side - fp::voice::HEIGHT) / 2.;
            if look.is("agentForm", "line") {
                figure.voice.wave(cv, x, top, fp::voice::WAVE_W, color, false);
            } else {
                figure.voice.draw(cv, x, top, color, false, &look.opposite);
            }
        }
    }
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
            if in_key(HEAD_KEY, lx, ly) { Some(Press::Close) } else if in_key(NEW_KEY, lx, ly) { Some(Press::New) } else { None }
        } else {
            pair_hit(self, f, lx, ly)
        };
        let edit = &mut self.composer;
        let free = paired && talk && !edit.menu && !edit.attachment_menu && !(edit.typing && y >= violet::keyboard::TOP);
        let foot = edit.plate_y(edit.field_rows(f).len()) - tokens::layout::SEAM;
        let scrolling = free && (tokens::layout::MARGIN..tokens::layout::MARGIN + FULL).contains(&lx) && (WINDOW_TOP..foot).contains(&ly);
        let caught = scrolling && edit.log.borrow_mut().scroll.down(ly, fp::scroll::stamp(t_us, now), now);
        edit.press = if caught || edit.menu || edit.attachment_menu { None } else { press };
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
        if dx.abs().max(dy.abs()) > tokens::press::CANCEL_DISTANCE && edit.press.take().is_some() {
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
        if edit.press.take().is_some() {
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
        self.send_json(serde_json::json!({"t":"typed","text":message}));
        self.composer.typing = false;
        self.composer.draft.clear();
        self.composer.attachments.clear();
        self.composer.message.clear();
    }
    pub fn compose_tap(&mut self, x: i32, y: i32, f: &Typography) {
        let edit = &mut self.composer;
        let (lx, ly) = (x as f32 / 2., y as f32 / 2.);
        if edit.attachment_menu {
            edit.attachment_menu = false;
            let start = edit.tool_y() - 180.;
            if (20. ..210.).contains(&lx) && (start..start + 176.).contains(&ly) {
                let i = ((ly - start) / 44.) as usize;
                if !edit.attachments.contains(&i) {
                    edit.attachments.push(i);
                }
            }
            self.dirty = true;
            return;
        }
        if edit.menu {
            edit.menu = false;
            let n = ((ly - 97.) / 52.).floor() as i32;
            if lx >= 92. && ly >= 97. {
                if n == 0 {
                    // a new conversation: a new grille (the reference draws the log anew)
                    *edit.grille.borrow_mut() = Grille::new(336., 88.);
                    edit.log.borrow_mut().at_end = true;
                    edit.draft.clear();
                    edit.attachments.clear();
                    edit.message.clear();
                    edit.typing = false;
                    self.cancel_dictation();
                    self.lines.clear();
                    self.partial = None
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
        } else if ly >= 40. && ly <= 88. {
            if lx < 62. {
                violet::home()
            } else if lx >= 300. {
                edit.menu = true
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
