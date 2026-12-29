//! (9 Dec) Pair with your Mac in Studio: the first run's card over Home (`Sheet`). The agent's own pages for it are
//! pages/pair.rs (24 Dec).
//! (Faceplate os/pairsheet.js `pairSteps`, `.pm-*` of os/looks.css, interactions.pairMac;
//! references handoff/screens/owner-setup-pair-sheet(-scan, -pairing) and studio-pair(-scan,
//! -pairing)).
//!
//! (9 Dec, item 45, the owner: "We still got this ugly QR code moving in on the screen ... the
//! spacing of the container ... 'relay connected' still has a green dot ... we also don't need a
//! grey box around the QR code") In the order of every Studio page: the name (17/22, one line,
//! centred), 4 under it one sentence at 56 % that says what to do, the code itself in the system's
//! dots on the white (its quiet zone of four modules is the white round it: no plate, and it does
//! not arrive on its own), how it stands in words at 56 % with the small turning ring before them
//! while it waits (no lamp), and grey keys at the foot. Code, scan, pairing and paired fill the
//! same slots: what stood in one goes, then the next comes (27 December: they crossed over), a
//! key that goes fades and keeps its room, so nothing moves. The card comes with all of it on it,
//! the code too, as the agent's own page does (code.rs); while there is none yet her ring stands
//! in its place.
//!
//! The card: Home's picture out of focus, as behind the box that asks (27 December, the owner: "I don't think we need the black shadow"; it lay under 72 % of black), and only so much darker
//! that a white card is told from it; the card white; it floats as every pop-up of version 8 does
//! (`studio::pop`: 8 from the screen's sides and foot, corner 31, its keys 8 in with corner 23), 28 over its name;
//! the code 216, the keys "Scan the Mac's code instead" and "Not now" (grey, 63, 4 apart). Found:
//! the ring turns in the square, "Pairing with <Mac>"; paired, a tick; then the card goes, and
//! with it the agent, and Home's first run is over. Everything it says is the agent's own state.
//! Lengths are logical points (360 × 800).
use super::*;
use crate::code::BEFORE;
use fp::words::{soft, COMES};
use violet::faceplate::interactions::pair_mac as layout;
use violet::faceplate::interactions::pair_sheet as numbers;

/// The code is black on white in both looks: a reader wants it so. In the dark it lies on a white tile of its own, whose corners are the camera's view's.
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;
/// The card's own tones are those of the box that asks (violet::faceplate::ask), in the light and in the dark.
#[derive(Clone, Copy)]
struct Tones {
    dark: bool,
    of: fp::ask::Tones,
}
fn tones() -> Tones {
    let dark = fp::look().settings.dark_appearance();
    Tones { dark, of: fp::ask::Tones::of(dark) }
}
/// the camera's view in the square (`.pm-view`), and the words in it without a camera
const VIEW: u32 = fp::dark::DOWN;
const VIEW_WORDS: u32 = fp::dark::WORDS;

/// The card: 8 in from the screen's sides and foot.
const CARD_X: f32 = fp::studio::POP_IN;
const CARD_W: f32 = 360. - 2. * CARD_X;
/// The keys: 63 high, 4 apart, 8 in.
const KEY_H: f32 = fp::studio::KEY_H;
const KEY_GAP: f32 = 4.;
/// The small ring before the status's words: 16, 8 before them; the ring and the tick in the
/// square: 56.
const STATUS_RING: f32 = 16.;
const STATUS_RING_GAP: f32 = 8.;
const MARK: f32 = 56.;
/// The camera's view: corner 23, its marks 22 long and 2 wide, 18 in from its corners, bent 6.
const VIEW_R: f32 = 23.;
/// So long after the other words of a step how it stands comes (s).
const STATUS_AFTER: f32 = 0.09;
/// Her ring where there is no code yet, as large as in the middle of the one on her page: there it is twelve clear dots.
const NO_CODE: f32 = 40.;

fn style(size: f32, line: f32, tracking_px: f32) -> fp::Style {
    fp::Style { mono: false, size, line, weight: 400, tracking_em: tracking_px / size, uppercase: false }
}
/// The name: 17/22 (letter-spacing −0.112 px, as every line of it; here 0.17 px more, as the
/// design's Inter, variable, sets 17 narrower at its optical size than the phone's at 14: "Pair
/// with your Mac" 145.2 across, as in the reference).
fn title() -> fp::Style {
    style(17., 22., -0.112 - 0.17)
}
/// The sentence and the status: 14/20.
fn line() -> fp::Style {
    style(14., 20., -0.112)
}
/// A key's word: 15/20 (−0.112 px, and 0.09 more for the optical size, as the name's).
fn key_word() -> fp::Style {
    style(15., 20., -0.112 - 0.09)
}

/// The keys of the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// "Scan the Mac's code instead", or "Show my code instead"
    Swap,
    /// "Not now"
    Later,
}

/// A step of pairing, for the card and the page alike.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Code,
    Scan,
    NoCamera,
    Pairing,
    Paired,
}

/// The card while it is up.
pub struct Sheet {
    /// Home's picture, as Home left it (None: Home left none; the page is white), that out of focus, and what stands behind the card once it is up: each made once.
    under: Option<Canvas>,
    behind: OnceCell<Canvas>,
    /// Up (1) or going (to 0).
    slide: Cell<motion::Slide>,
    going: bool,
    /// When the phone was paired (the tick stands `numbers::PAIRED`, then the card goes).
    paired_at: Option<Instant>,
    /// Its key led to the Wi-Fi settings: it is over once the agent has left the front.
    pub for_wifi: bool,
    /// The key under a finger; how the keys answer it, and whether one of them still moves.
    press: Option<Key>,
    touch: RefCell<fp::touch::Touch<Key>>,
    stirs: Cell<bool>,
    /// The step shown, and the one before it with when that began to go.
    steps: Steps,
    /// Where its moving parts stood when it was last drawn whole.
    drawn: Cell<Option<Drawn>>,
}

/// The step on the screen, and since when it is there instead of the one before.
#[derive(Default)]
pub(super) struct Steps {
    shown: Cell<Option<Mode>>,
    from: Cell<Option<(Mode, Instant)>>,
}

/// A step in the place of another: how much there is of the one before, and how long ago that was gone (s; less than nothing: it is not yet).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Turn {
    pub was: Mode,
    pub left: f32,
    pub gone: f32,
}
impl Steps {
    pub(super) fn new() -> Self {
        Steps::default()
    }
    /// The step `now` is `mode`: how far it has taken the place of the one before, or None when it stands whole.
    pub(super) fn at(&self, mode: Mode, now: Instant) -> Option<Turn> {
        match self.shown.replace(Some(mode)) {
            Some(was) if was != mode && !motion::reduced() => self.from.set(Some((was, now))),
            None => self.from.set(None),
            _ => {}
        }
        let (was, since) = self.from.get().filter(|_| self.turning(now))?;
        let t = now.saturating_duration_since(since).as_secs_f32();
        Some(Turn { was, left: 1. - soft(t / BEFORE), gone: t - BEFORE })
    }
    /// It is still on its way.
    pub(super) fn turning(&self, now: Instant) -> bool {
        self.from.get().is_some_and(|(_, since)| now.saturating_duration_since(since).as_secs_f32() < BEFORE + STATUS_AFTER + COMES)
    }
}

/// What the last whole frame showed, for the frames that draw only what moves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Drawn {
    pub mode: Mode,
    pub relay: (bool, Option<crate::NoWay>),
    pub press: Option<Key>,
    pub dark: bool,
    /// The middle of the small ring before the status (while it waits), and the ring in the
    /// square (while it pairs, or while there is no code yet).
    pub ring: Option<(f32, f32)>,
    pub big: Option<Big>,
}
/// A ring in the square: its middle, how large, what it does, its colour and what it stands on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Big {
    at: (f32, f32),
    side: f32,
    mode: fp::ring::Mode,
    ink: u32,
    ground: u32,
}

impl Sheet {
    pub fn new(under: Option<Canvas>, now: Instant) -> Self {
        let mut slide = motion::Slide::at(0.);
        slide.go(true, now);
        Sheet { under, behind: OnceCell::new(), slide: Cell::new(slide), going: false, paired_at: None, for_wifi: false, press: None, touch: RefCell::new(Default::default()), stirs: Cell::new(false), steps: Steps::new(), drawn: Cell::new(None) }
    }
    /// Send the card away (Not now, or paired and its tick shown).
    pub fn go(&mut self, now: Instant) {
        if !self.going {
            self.going = true;
            let mut s = self.slide.get();
            s.go(false, now);
            self.slide.set(s);
        }
    }
    /// It has gone: the agent leaves the front.
    pub fn gone(&self) -> bool {
        self.going && self.slide.get().value() <= 0. && !self.slide.get().moving()
    }
    pub fn moving(&self) -> bool {
        self.slide.get().moving()
    }
    /// The finger lifted: no key is pressed any more (true: one was).
    pub fn press_take(&mut self) -> bool {
        self.touch.borrow_mut().up();
        self.press.take().is_some()
    }
}

/// What a step says (os/pairsheet.js `pairWords`): the name, the sentence, how it stands (with the
/// small ring while it waits) and the swap key's words (none: no keys).
pub(super) struct Words {
    pub name: String,
    pub say: &'static str,
    pub status: String,
    pub ring: bool,
    pub swap: &'static str,
}

pub(super) fn words(mode: Mode, mac: &str, relay_up: bool) -> Words {
    let w = |name: String, say, status: String, ring, swap| Words { name, say, status, ring, swap };
    match mode {
        Mode::Code => w("Pair with your Mac".into(), "Open Violet on your Mac and scan this code", if relay_up { "Waiting for your Mac" } else { "Looking for the internet" }.into(), true, "Scan the Mac’s code instead"),
        Mode::Scan => w("Scan your Mac’s code".into(), "Hold the phone up to the code on your Mac", "Looking for the code".into(), true, "Show my code instead"),
        Mode::NoCamera => w("Scan your Mac’s code".into(), "The camera did not start", "Show your own code instead".into(), false, "Show my code instead"),
        Mode::Pairing => w(format!("Pairing with {mac}"), "Keys are being exchanged", format!("Found {mac}"), false, ""),
        Mode::Paired => w(format!("Paired with {mac}"), "Build with Violet from now on", "Done".into(), false, ""),
    }
}

/// The words for `mode` as this phone stands now: without the internet, what keeps it from the Mac, and the way out.
fn words_now(a: &Agent, mode: Mode, mac: &str) -> Words {
    let mut w = words(mode, mac, a.relay_shown());
    if let (Mode::Code, Some(why)) = (mode, pages::kept(a)) {
        w.say = "Your Mac finds it over the internet";
        w.status = match why {
            crate::NoWay::Offline => "This phone is not online",
            crate::NoWay::Silent => "The internet does not answer",
        }
        .into();
        w.ring = false;
        w.swap = "Open Wi-Fi";
    }
    w
}

pub(super) fn mode(a: &Agent, s: &Sheet) -> Mode {
    if s.paired_at.is_some() || a.paired() {
        return Mode::Paired;
    }
    match pair_mode(a) {
        Pairing::Code => Mode::Code,
        Pairing::Scan => Mode::Scan,
        Pairing::NoCamera => Mode::NoCamera,
        Pairing::Pairing => Mode::Pairing,
    }
}

/// The Mac's name as the card says it.
fn mac(a: &Agent) -> String {
    a.invitation.as_ref().map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| a.mac_name())
}

pub(super) fn keyed(mode: Mode) -> bool {
    matches!(mode, Mode::Code | Mode::Scan | Mode::NoCamera)
}

/// Where the card's parts stand, the card at rest: its top and height, the name's line, the
/// sentence's, the square's top, the status's line, the keys' top. One height for every step
/// (its keys keep their room while they are gone).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Card {
    pub y: f32,
    pub h: f32,
    pub title: f32,
    pub sentence: f32,
    pub square: f32,
    pub status: f32,
    pub keys: f32,
}

pub(super) fn card() -> Card {
    use layout::card as c;
    let title = c::PAD[0];
    let sentence = title + title_line() + layout::SAY;
    let square = sentence + line().line + c::CODE_TOP;
    let status = square + c::CODE + c::STATUS;
    let keys = status + line().line + c::KEYS;
    let h = keys + 2. * KEY_H + KEY_GAP + c::PAD[2];
    let y = tokens::device::HANDSET.height - fp::studio::POP_IN - h;
    Card { y, h, title: y + title, sentence: y + sentence, square: y + square, status: y + status, keys: y + keys }
}
fn title_line() -> f32 {
    title().line
}

/// How far down the card stands at `v` (1 up, 0 gone): wholly under the screen's foot at 0.
fn lowered(c: &Card, v: f32) -> f32 {
    (1. - v) * (c.h + fp::studio::POP_IN)
}

/// The keys' boxes, the card at rest.
fn key_box(c: &Card, k: Key) -> (f32, f32, f32, f32) {
    let x = CARD_X + layout::card::PAD[1];
    let y = if k == Key::Swap { c.keys } else { c.keys + KEY_H + KEY_GAP };
    (x, y, CARD_W - 2. * layout::card::PAD[1], KEY_H)
}

/// What a finger at (x, y) is on: a key (while there are keys); or Home over the card, which
/// says Not now, as beside every box that asks; or the card itself (nothing).
pub(super) fn hit(a: &Agent, s: &Sheet, x: f32, y: f32) -> Option<Key> {
    if !keyed(mode(a, s)) {
        return None;
    }
    let c = card();
    for k in [Key::Swap, Key::Later] {
        let (kx, ky, kw, kh) = key_box(&c, k);
        if x >= kx && x < kx + kw && y >= ky && y < ky + kh {
            return Some(k);
        }
    }
    (y < c.y).then_some(Key::Later)
}

fn spin(now: Instant) -> f64 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    if motion::reduced() {
        return 0.;
    }
    now.saturating_duration_since(*EPOCH.get_or_init(Instant::now)).as_secs_f64()
}

/// A ring at (cx, cy), `side` across.
fn ring(cv: &mut Canvas, cx: f32, cy: f32, side: f32, mode: fp::ring::Mode, now: Instant, ink: u32) {
    if motion::reduced() {
        fp::ring::Ring::settled(fp::ring::POINTS, mode, 0.).draw(cv, cx, cy, side, ink);
    } else {
        fp::ring::draw(cv, cx, cy, side, mode, spin(now), ink);
    }
}
impl Big {
    fn draw(self, cv: &mut Canvas, now: Instant) {
        ring(cv, self.at.0, self.at.1, self.side, self.mode, now, self.ink);
    }
}

/// Home behind the card, which is `v` of its way up: as much darker.
fn ground(s: &Sheet, cv: &mut Canvas, v: f32) {
    let v = v.clamp(0., 1.);
    let dark = tones().dark;
    let veil = if dark { fp::ask::VEIL.1 } else { fp::ask::VEIL.0 };
    let lay = |cv: &mut Canvas| {
        let all = cv.bounds();
        match s.under.as_ref() {
            Some(home) => fp::afar::Afar::darker(veil).lay(home, cv, all, v),
            None => {
                cv.fill(all, if dark { BLACK } else { WHITE });
                fp::afar::Afar::darker(veil).over(cv, v);
            }
        }
    };
    if v < 1. {
        return lay(cv);
    }
    let there = s.behind.get_or_init(|| {
        let mut behind = Canvas::new(cv.w, cv.h);
        lay(&mut behind);
        behind
    });
    cv.copy_rows(there, 0, cv.h as i32);
}

/// How much there is of some words: those that come get clear as they do, those that go only pale.
#[derive(Clone, Copy)]
enum There {
    Comes(f32),
    Goes(f32),
}
impl There {
    fn ink(self, ground: u32, c: u32) -> u32 {
        let (There::Comes(k) | There::Goes(k)) = self;
        violet::mix(ground, c, k)
    }
    fn line(self, cv: &mut Canvas, f: &Typography, style: fp::Style, text: &str, x: f32, top: f32, c: u32) {
        let (k, seen) = match self {
            There::Comes(k) => (k, 1.),
            There::Goes(seen) => (1., seen),
        };
        fp::words::line(cv, f, style, text, x, top, c, k, seen);
    }
}

/// The name centred, its line box's top at `top`, and 4 under it the sentence in the second ink.
fn head(cv: &mut Canvas, f: &Typography, top: f32, w: &Words, there: There, of: fp::ask::Tones) {
    let (t, l) = (title(), line());
    there.line(cv, f, t, &w.name, (360. - f.width(t, &w.name)) / 2., top, of.ink);
    there.line(cv, f, l, w.say, (360. - f.width(l, w.say)) / 2., top + t.line + layout::SAY, of.second);
}

/// How it stands, centred on its line at `top`: the small turning ring 8 before the words while it
/// waits. Where the ring's middle is, if it has one.
fn status(cv: &mut Canvas, f: &Typography, top: f32, w: &Words, there: There, now: Instant, of: fp::ask::Tones) -> Option<(f32, f32)> {
    let l = line();
    let lw = f.width(l, &w.status) + if w.ring { STATUS_RING + STATUS_RING_GAP } else { 0. };
    let left = (360. - lw) / 2.;
    there.line(cv, f, l, &w.status, left + if w.ring { STATUS_RING + STATUS_RING_GAP } else { 0. }, top, of.second);
    w.ring.then(|| {
        let at = (left + STATUS_RING / 2., top + l.line / 2.);
        ring(cv, at.0, at.1, STATUS_RING, fp::ring::Mode::Load, now, there.ink(of.ground, of.second));
        at
    })
}

/// The square's content for `mode`, `k` of it, the square `side` across at (x, y) (os/pairsheet.js): the
/// camera's view `view_in` inside it; the ring turning in its middle; or the tick. (The code: `code`.)
/// The ring, if it is there.
#[allow(clippy::too_many_arguments)]
fn square(a: &Agent, f: &Typography, cv: &mut Canvas, mode: Mode, (x, y, side): (f32, f32, f32), view_in: f32, now: Instant, k: f32) -> Option<Big> {
    let of = tones().of;
    let (cx, cy, ink) = (x + side / 2., y + side / 2., violet::mix(of.ground, of.ink, k));
    match mode {
        Mode::Code => None,
        Mode::Scan | Mode::NoCamera => {
            let inner = side - 2. * view_in;
            view(a, f, cv, x + view_in, y + view_in, inner, mode == Mode::NoCamera, of.ground);
            pale(cv, fp::bounds(x + view_in, y + view_in, inner, inner), k, of.ground);
            None
        }
        Mode::Pairing => {
            let big = Big { at: (cx, cy), side: MARK, mode: fp::ring::Mode::Load, ink, ground: of.ground };
            big.draw(cv, now);
            Some(big)
        }
        Mode::Paired => {
            tick(cv, cx - MARK / 2., cy - MARK / 2., ink);
            None
        }
    }
}

/// This phone's code in the square, there with its step; while there is none, because this phone has no way to its Mac, her ring. (The ring, if it is there.)
fn code(a: &Agent, cv: &mut Canvas, mode: Mode, turn: Option<Turn>, (x, y, side): (f32, f32, f32), now: Instant) -> Option<Big> {
    let (here, of) = (mode == Mode::Code, tones());
    let seen = if here { turn.map_or(1., |t| soft(t.gone / COMES)) } else { turn.filter(|t| t.was == Mode::Code).map_or(0., |t| t.left) };
    let mut shown = a.composer.pair.shown.borrow_mut();
    if here {
        // (one that comes with its step is whole from the first picture of that on)
        if turn.is_some_and(|t| t.gone <= 0.) {
            *shown = Default::default();
        }
        let made = a.relay_shown().then(|| a.composer.pair.code(&a.pairing_url()));
        shown.turn(made.as_ref().and_then(|c| c.as_ref()), now, motion::reduced());
    }
    if seen <= 0. {
        return None;
    }
    // (in the dark it has a white tile of its own, which comes and goes with it)
    let paper = if of.dark { WHITE } else { of.of.ground };
    if of.dark {
        fp::studio::soft(cv, x, y, side, side, VIEW_R, paper);
    }
    shown.draw(cv, x, y, side, BLACK, paper, false, if of.dark { 1. } else { seen });
    let left = 1. - shown.light();
    let ring = (left > 0.).then(|| Big { at: (x + side / 2., y + side / 2.), side: NO_CODE, mode: fp::ring::Mode::Idle, ink: violet::mix(paper, BLACK, left * if of.dark { 1. } else { seen }) | 0xff00_0000, ground: paper });
    if let Some(ring) = ring {
        ring.draw(cv, now);
    }
    if of.dark {
        pale(cv, fp::bounds(x, y, side, side), seen, of.of.ground);
    }
    ring
}

/// What is in `r` with only `k` of it there, on the card's ground.
fn pale(cv: &mut Canvas, r: violet::Rect, k: f32, ground: u32) {
    let r = r.intersect(cv.bounds());
    if k >= 0.999 || r.is_empty() {
        return;
    }
    for y in r.y0 as usize..r.y1 as usize {
        let row = &mut cv.px[y * violet::W + r.x0 as usize..y * violet::W + r.x1 as usize];
        row.iter_mut().for_each(|p| *p = violet::mix(ground, *p, k));
    }
}

/// A quiet key with its word, `seen` of it (a key that goes fades into the card).
fn grey_key(cv: &mut Canvas, f: &Typography, (x, y, w, h): (f32, f32, f32, f32), (word, there): (&str, There), how: fp::touch::Pressed, seen: f32, of: fp::ask::Tones) {
    if seen <= 0.01 {
        return;
    }
    let fill = violet::mix(of.key, of.down, how.tone);
    let at = how.rect(x, y, w, h);
    fp::studio::soft_key(cv, at.0, at.1, at.2, at.3, fp::studio::POP_KEY_CORNER, violet::mix(of.ground, fill, seen));
    let st = key_word();
    there.line(cv, f, st, word, fp::snap(x + (w - f.width(st, word)) / 2.), y + (h - st.line) / 2., violet::mix(of.ground, of.ink, seen));
}

/// The tick (`.pm-tick`: M9 17.5 14.5 23 25 11 in a 34 box), `MARK` across, 1.5 of its box wide.
fn tick(cv: &mut Canvas, x: f32, y: f32, ink: u32) {
    let k = MARK / 34.;
    let p = |px: f32, py: f32| ((x + px * k) * fp::SCALE, (y + py * k) * fp::SCALE);
    let w = 1.5 * k * fp::SCALE;
    let (a, b, c) = (p(9., 17.5), p(14.5, 23.), p(25., 11.));
    cv.line(a.0, a.1, b.0, b.1, w, ink);
    cv.line(b.0, b.1, c.0, c.1, w, ink);
}

/// The camera's view (`.pm-view`): its picture (or the words, without a camera) in a square,
/// corner 23, and a corner mark 22 long and 2 wide, 18 in from each corner, rounded 6 at its bend.
fn view(a: &Agent, f: &Typography, cv: &mut Canvas, x: f32, y: f32, side: f32, no_camera: bool, ground: u32) {
    cv.round_rect(fp::bounds(x, y, side, side), VIEW_R * fp::SCALE, VIEW);
    if no_camera {
        let st = line();
        f.label_mid(cv, st, "No camera here", x, x + side, y + (side - st.line) / 2., VIEW_WORDS);
    } else {
        draw_camera(cv, a.preview.as_ref(), x, y, side);
        round_corners(cv, x, y, side, side, VIEW_R, ground);
    }
    let (inset, long, wide, bend) = (18., 22., 2., 6.);
    let s = fp::SCALE;
    use std::f32::consts::{FRAC_PI_2, PI};
    for (sx, sy) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
        let cx = if sx > 0. { x + inset } else { x + side - inset };
        let cy = if sy > 0. { y + inset } else { y + side - inset };
        let (ox, oy) = (cx + sx * bend, cy + sy * bend);
        let from = match (sx > 0., sy > 0.) {
            (true, true) => FRAC_PI_2,
            (false, true) => 0.,
            (true, false) => -PI,
            (false, false) => -FRAC_PI_2,
        };
        cv.arc(ox * s, oy * s, (bend - wide / 2.) * s, wide * s, from, from + FRAC_PI_2, WHITE);
        let (ax0, ax1) = if sx > 0. { (cx + bend, cx + long) } else { (cx - long, cx - bend) };
        let (ay0, ay1) = if sy > 0. { (cy + bend, cy + long) } else { (cy - long, cy - bend) };
        let edge_y = if sy > 0. { cy } else { cy - wide };
        let edge_x = if sx > 0. { cx } else { cx - wide };
        cv.fill(fp::bounds(ax0, edge_y, ax1 - ax0, wide), WHITE);
        cv.fill(fp::bounds(edge_x, ay0, wide, ay1 - ay0), WHITE);
    }
}

/// How much of the keys is seen in `mode` (1 with keys, 0 without), in the place of another step or not.
fn keys_seen(mode: Mode, turn: Option<Turn>) -> f32 {
    let k = |m: Mode| if keyed(m) { 1. } else { 0. };
    match turn {
        Some(t) => k(mode) + (k(t.was) - k(mode)) * t.left,
        None => k(mode),
    }
}

/// Draw the whole screen at `now`: Home out of focus, and the card.
pub(super) fn draw(a: &Agent, s: &Sheet, cv: &mut Canvas, f: &Typography, now: Instant) {
    let mut slide = s.slide.get();
    let v = slide.at_now(now);
    s.slide.set(slide);
    ground(s, cv, v);
    let m = mode(a, s);
    let name = mac(a);
    let rest = card();
    let down = lowered(&rest, v);
    let turn = s.steps.at(m, now);
    let after = |later: f32| There::Comes(turn.map_or(1., |t| soft((t.gone - later) / COMES)));
    let Tones { dark, of } = tones();
    fp::studio::soft(cv, CARD_X, rest.y + down, CARD_W, rest.h, fp::studio::POP_CORNER, of.ground);
    if dark {
        // (told from a dark Home by the same fine line as the box that asks)
        fp::ask::edge(cv, CARD_X, rest.y + down, CARD_W, rest.h);
    }
    let w = words_now(a, m, &name);
    let before = turn.filter(|t| t.left > 0.).map(|t| (t, words_now(a, t.was, &name)));
    if let Some((t, w)) = &before {
        head(cv, f, rest.title + down, w, There::Goes(t.left), of);
        status(cv, f, rest.status + down, w, There::Goes(t.left), now, of);
    }
    head(cv, f, rest.title + down, &w, after(0.), of);
    let side = layout::card::CODE;
    let sq = ((360. - side) / 2., rest.square + down, side);
    let no_code = code(a, cv, m, turn, sq, now);
    if let Some((t, _)) = &before {
        square(a, f, cv, t.was, sq, layout::card::VIEW_IN, now, t.left);
    }
    let big = turn.map_or(1., |t| soft(t.gone / COMES));
    let big = if big > 0. { square(a, f, cv, m, sq, layout::card::VIEW_IN, now, big) } else { None }.or(no_code);
    let ring_at = status(cv, f, rest.status + down, &w, after(STATUS_AFTER), now, of);
    // the keys, there while it waits; fading where they stand when it pairs
    let seen = keys_seen(m, turn);
    let swap = if w.swap.is_empty() { before.as_ref().map_or("", |(_, was)| was.swap) } else { w.swap };
    s.stirs.set(s.touch.borrow_mut().step(now));
    for k in [Key::Swap, Key::Later] {
        let (x, y, kw, kh) = key_box(&rest, k);
        let at = (x, y + down, kw, kh);
        // (another word for the same key comes as the words over it do)
        let words = match &before {
            _ if k == Key::Later => ("Not now", There::Comes(1.)),
            Some((t, was)) if !was.swap.is_empty() && was.swap != swap => (was.swap, There::Goes(t.left)),
            _ if turn.is_some_and(|t| keyed(t.was)) && keyed(m) => (swap, after(0.)),
            _ => (swap, There::Comes(1.)),
        };
        grey_key(cv, f, at, words, s.touch.borrow().of(&k), seen, of);
    }
    let still = !slide.moving() && !s.steps.turning(now) && !a.composer.pair.shown.borrow().moves();
    s.drawn.set(still.then_some(Drawn { mode: m, relay: (a.relay_shown(), a.no_way), press: s.press, dark, ring: ring_at, big }));
}

/// What moves on the card now (`faceplate::motion`): the card coming or going, and a step crossing
/// over, move the screen whole, as does news it has not drawn; the rings turning are its parts.
pub(super) fn motion(a: &Agent, s: &Sheet) -> Motion {
    if s.moving() || s.going || s.stirs.get() || s.steps.turning(Instant::now()) || a.composer.pair.shown.borrow().moves() {
        return Motion::Whole;
    }
    let Some(d) = s.drawn.get() else { return Motion::Whole };
    if d.mode != mode(a, s) || d.relay != (a.relay_shown(), a.no_way) || d.press != s.press || d.dark != tones().dark {
        return Motion::Whole;
    }
    if motion::reduced() {
        return Motion::Still;
    }
    if d.ring.is_some() || d.big.is_some() { Motion::Parts } else { Motion::Still }
}

/// Draw the turning rings over the last whole frame (the small one before the status, the one in
/// the square while it pairs, or while there is no code), and say which rectangles to present.
pub(super) fn ring_parts(cv: &mut Canvas, ring_at: Option<(f32, f32)>, big: Option<Big>, now: Instant) -> Vec<violet::Rect> {
    let (mut out, of) = (Vec::with_capacity(2), tones().of);
    let small = ring_at.map(|at| Big { at, side: STATUS_RING, mode: fp::ring::Mode::Load, ink: of.second, ground: of.ground });
    for one in small.into_iter().chain(big) {
        let half = one.side / 2. + 2.;
        let r = fp::bounds(one.at.0 - half, one.at.1 - half, 2. * half, 2. * half);
        cv.set_clip(r.intersect(cv.bounds()));
        cv.fill(r, one.ground);
        one.draw(cv, now);
        out.push(r);
    }
    cv.reset_clip();
    out
}

/// Draw only what moves over the last whole frame, and say which rectangles to present.
pub(super) fn parts(_a: &Agent, s: &Sheet, cv: &mut Canvas, now: Instant) -> Option<Vec<violet::Rect>> {
    let d = s.drawn.get()?;
    Some(ring_parts(cv, d.ring, d.big, now))
}

impl Agent {
    /// The agent came to the front: Home asked for the card (`ui.agent sheet`), and the phone is
    /// not paired yet: the card, over Home's picture, its code shown first.
    pub fn ask_sheet(&mut self) {
        if violet::sys(&format!("get {}", fp::under::HINT)).trim() != fp::under::SHEET {
            return;
        }
        let _ = violet::sys(&format!("set {} {}", fp::under::HINT, fp::under::READ));
        let under = fp::under::take();
        if self.paired() || !pages::on() {
            return;
        }
        if self.scanning.is_some() || self.invitation.is_some() {
            self.stop_scan();
            self.invitation = None;
            self.connect();
        }
        self.composer.pair.shown.take();
        self.sheet = Some(Sheet::new(under, Instant::now()));
        self.dirty = true;
    }

    /// A finger came down on the card: its key takes the pressed tone (Home beside it is no key: it has
    /// no pressed tone).
    pub fn sheet_down(&mut self, _f: &Typography, x: i32, y: i32) {
        let Some(s) = self.sheet.as_ref() else { return };
        let (lx, ly) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        let c = card();
        let pressed = hit(self, s, lx, ly).filter(|&k| {
            let (kx, ky, kw, kh) = key_box(&c, k);
            lx >= kx && lx < kx + kw && ly >= ky && ly < ky + kh
        });
        if let Some(s) = self.sheet.as_mut() {
            s.press = pressed;
            if let Some(key) = pressed {
                s.touch.borrow_mut().down(key);
            }
        }
        self.dirty = true;
    }

    /// A tap on the card (os/pairsheet.js: a tick for either key).
    pub fn sheet_tap(&mut self, _f: &Typography, x: i32, y: i32) {
        let Some(s) = self.sheet.as_ref() else { return };
        if s.going {
            return;
        }
        let keeps = mode(self, s) == Mode::Code && pages::kept(self).is_some();
        match hit(self, s, x as f32 / fp::SCALE, y as f32 / fp::SCALE) {
            Some(Key::Swap) if keeps => {
                fp::feel::haptic("tick");
                if let Some(s) = self.sheet.as_mut() {
                    s.for_wifi = true;
                }
                self.chosen(pages::Hit::Wifi);
            }
            Some(Key::Swap) if !self.local_pending => {
                fp::feel::haptic("tick");
                if self.scanning.is_some() || self.invitation.is_some() {
                    self.stop_scan();
                    self.invitation = None;
                    self.connect();
                } else {
                    self.start_scan();
                }
            }
            Some(Key::Later) => {
                fp::feel::haptic("tick");
                if self.scanning.is_some() {
                    self.stop_scan();
                }
                if let Some(s) = self.sheet.as_mut() {
                    s.go(Instant::now());
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// Once a pass of the loop: paired, the tick (with its haptic), then the card goes; gone,
    /// the agent leaves the front for Home.
    pub fn step_sheet(&mut self) {
        let now = Instant::now();
        let paired = self.paired();
        let Some(s) = self.sheet.as_mut() else { return };
        if paired && s.paired_at.is_none() {
            s.paired_at = Some(now);
            fp::feel::haptic("success");
            self.notice = None;
            self.dirty = true;
        }
        let s = self.sheet.as_mut().unwrap();
        if s.paired_at.is_some_and(|t| now.saturating_duration_since(t).as_secs_f32() >= numbers::PAIRED) {
            s.go(now);
        }
        if s.gone() {
            self.sheet = None;
            violet::home();
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(port: f32, design: f32, what: &str) {
        assert!((port - design).abs() <= 0.501, "{what}: the port has {port}, the design {design}");
    }

    /// The card as owner-setup-pair-sheet.json (item 45) has it inside, 496 high, floating as version 8's pop-ups do: 8
    /// from the sides and the foot, its keys 8 in. One height for every step.
    #[test]
    fn the_card_stands_where_the_design_has_it() {
        let c = card();
        near(c.y, 296., "the card");
        near(c.h, 496., "its height");
        near(c.title, 324., "the name");
        near(c.sentence, 350., "the sentence");
        near(c.square, 382., "the code");
        near(c.status, 610., "the status");
        assert_eq!(key_box(&c, Key::Swap), (16., 654., 328., 63.));
        assert_eq!(key_box(&c, Key::Later), (16., 721., 328., 63.));
        // gone, it stands wholly under the screen
        near(c.y + lowered(&c, 0.), 800., "gone");
    }

    /// Studio's own white, or its dark. (In a look of another light the card has the tones of that, as every box that asks.)
    fn wears(dark: bool) {
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("appearance", if dark { "dark" } else { "light" })]));
    }

    /// The card at every step, in the light and in the dark, with AGENT_SCREEN_OUT=dir as dir/card-STEP.ppm; its corners stand off the screen's by 8.
    #[test]
    fn the_card_floats_over_home() {
        let _look = studio();
        let f = Typography::load();
        for (dark, (name, mode)) in [false, true].into_iter().flat_map(|dark| [("code", Mode::Code), ("offline", Mode::Code), ("nocam", Mode::NoCamera), ("pairing", Mode::Pairing), ("paired", Mode::Paired)].map(|m| (dark, m))) {
            wears(dark);
            let mut a = crate::test_agent();
            a.secret = Some([9; 32]);
            a.relay_up = true;
            if name == "offline" {
                (a.relay_up, a.no_way) = (false, Some(crate::NoWay::Offline));
            }
            if mode == Mode::NoCamera {
                a.scanning = Some(Default::default());
                a.camera_failed = true;
            }
            if mode == Mode::Pairing {
                a.invitation = Some(crate::secure::Invitation { relay: a.relay.clone(), key: [0; 32], secret: [0; 32], name: "MacBook Air".into(), from_mac: true });
            }
            let t = Instant::now();
            a.sheet = Some(Sheet::new(None, t));
            if mode == Mode::Paired {
                a.sheet.as_mut().unwrap().paired_at = Some(t);
            }
            let mut cv = Canvas::new(720, 1600);
            for ms in [0, 900, 950] {
                draw(&a, a.sheet.as_ref().unwrap(), &mut cv, &f, t + std::time::Duration::from_millis(ms));
            }
            assert_eq!(super::mode(&a, a.sheet.as_ref().unwrap()), mode, "{name}");
            // the code on it is read as it stands there, and only while a Mac that reads it is answered
            let grey: Vec<u8> = cv.px.iter().map(|p| *p as u8).collect();
            assert_eq!(crate::scan::decode(720, 1600, &grey), if name == "code" { vec![a.pairing_url()] } else { vec![] }, "{name}");
            let (inside, outside) = (cv.get(360, 2 * 310) & 0xff, cv.get(8, 2 * 500) & 0xff);
            if dark {
                // (the box that asks in the dark: its ground, its keys, its fine line; what is written on it is light, and nothing of it is white but the code's tile)
                let line = cv.get(16, 2 * 500) & 0xff;
                assert!((inside, outside) == (0x17, 0) && line > 0x20 && line < 0x30, "{name}: {inside:x} on {outside:x}, its line {line:x}");
                let c = card();
                let most = |(x, y, w, h): (f32, f32, f32, f32)| {
                    let r = fp::bounds(x, y, w, h);
                    (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y) & 0xff).max().unwrap()
                };
                assert!((0xd0..0xf0).contains(&most((40., c.title, 280., 22.))) && (0x80..0xb0).contains(&most((40., c.sentence, 280., 20.))), "{name}: its words");
                if keyed(mode) {
                    assert_eq!(cv.get(2 * 40, fp::px(c.keys + 30.)) & 0xff, 0x23, "{name}: its keys");
                }
                // (as light as paper all over but for the dots; and no tile where there is no code)
                let paper = cv.get(2 * 75, fp::px(c.square + 100.)) & 0xff;
                assert_eq!(paper, if mode == Mode::Code { 0xff } else { paper.min(0x30) }, "{name}");
            } else {
                assert!(inside == 0xff && (0xc8..0xd0).contains(&outside), "{name}: the card is white and 8 in, on a page a little darker: {outside:x}");
            }
            assert_eq!(cv.get(360, 2 * 796) & 0xff, outside, "{name}: Home is seen under it");
            let name = if dark { format!("{name}-dark") } else { name.to_string() };
            if let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") {
                let mut ppm = b"P6\n720 1600\n255\n".to_vec();
                ppm.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(std::path::Path::new(&dir).join(format!("card-{name}.ppm")), ppm).unwrap();
            }
        }
    }

    /// Home, for the card to lie on: AGENT_UNDER names a picture of it (720 x 1600, P6), else it is a light page with its tiles.
    fn home() -> Canvas {
        let mut cv = Canvas::new(720, 1600);
        if let Some(b) = std::env::var("AGENT_UNDER").ok().and_then(|p| std::fs::read(p).ok()) {
            let px = &b[b.len() - 3 * 720 * 1600..];
            cv.px.iter_mut().zip(px.chunks_exact(3)).for_each(|(p, c)| *p = 0xff00_0000 | u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]));
            return cv;
        }
        cv.fill(cv.bounds(), WHITE);
        for (i, tone) in (0..8).zip([0xffe8_e8e8u32, 0xff00_0000].into_iter().cycle()) {
            cv.round_rect(violet::Rect::new(24 + 344 * (i % 2), 120 + 344 * (i / 2), 356 + 344 * (i % 2), 452 + 344 * (i / 2)), 46., tone);
        }
        cv
    }

    /// Home gets a shade as the card comes, evenly, and loses it as that goes; every line on it stays where it is. At first and at the end it is Home itself, to the pixel, and with the card
    /// up what is behind the box that asks.
    #[test]
    fn home_gets_a_shade_under_the_card_and_nothing_else() {
        let _look = studio();
        let f = Typography::load();
        let mut a = crate::test_agent();
        (a.secret, a.relay_up) = (Some([9; 32]), true);
        let (t, home) = (Instant::now(), home());
        let mut copy = Canvas::new(720, 1600);
        copy.px.copy_from_slice(&home.px);
        a.sheet = Some(Sheet::new(Some(copy), t));
        let mut cv = Canvas::new(720, 1600);
        // (how strong the edges over the card are, and how light it is)
        let seen = |cv: &Canvas| {
            let (mut edges, mut light) = (0u64, 0u64);
            for row in cv.px[..720 * 560].chunks_exact(720) {
                edges += row.windows(2).map(|w| u64::from((w[0] & 255).abs_diff(w[1] & 255)).pow(2)).sum::<u64>();
                light += row.iter().map(|p| u64::from(p & 255)).sum::<u64>();
            }
            (edges, light)
        };
        let shot = |cv: &Canvas, name: &str| {
            let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") else { return };
            let mut ppm = b"P6\n720 1600\n255\n".to_vec();
            ppm.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), ppm).unwrap();
        };
        let mut way = Vec::new();
        let at = |n: u64| t + std::time::Duration::from_millis(16 * n);
        draw(&a, a.sheet.as_ref().unwrap(), &mut cv, &f, t);
        assert!(cv.px[..] == home.px[..], "it begins as Home stands there");
        for n in 0..60 {
            draw(&a, a.sheet.as_ref().unwrap(), &mut cv, &f, at(n));
            if n % 4 == 0 {
                shot(&cv, &format!("film-under-comes-{n:03}"));
            }
            way.push(seen(&cv));
        }
        assert!(way.windows(2).all(|w| w[1].1 <= w[0].1 && w[0].1 - w[1].1 <= w[0].1 / 15), "it only gets darker, a little at a time");
        let (sharp, soft) = (way[0], *way.last().unwrap());
        assert!((0.62..0.66).contains(&(soft.0 as f64 / sharp.0 as f64)) && (0.79..0.81).contains(&(soft.1 as f64 / sharp.1 as f64)), "{sharp:?} {soft:?}");
        let mut asked = Canvas::new(720, 1600);
        fp::afar::Afar::darker(fp::ask::VEIL.0).lay(&home, &mut asked, home.bounds(), 1.);
        assert!(cv.px[..720 * 560] == asked.px[..720 * 560], "as behind the box that asks");
        // (Not now)
        a.sheet.as_mut().unwrap().go(at(60));
        let mut way = vec![soft];
        for n in 61..140 {
            draw(&a, a.sheet.as_ref().unwrap(), &mut cv, &f, at(n));
            way.push(seen(&cv));
        }
        assert!(way.windows(2).all(|w| w[1].0 + w[1].0 / 1000 >= w[0].0) && a.sheet.as_ref().unwrap().gone());
        assert!(cv.px[..] == home.px[..], "and Home is there as it was");
    }

    /// What each step says, as os/pairsheet.js `pairWords` (the reference's words): no lamp, the
    /// small ring only while it waits, and no keys while it pairs.
    #[test]
    fn each_step_says_what_the_design_says() {
        let code = words(Mode::Code, "Studio Mac", true);
        assert_eq!((code.name.as_str(), code.say, code.status.as_str(), code.ring, code.swap), ("Pair with your Mac", "Open Violet on your Mac and scan this code", "Waiting for your Mac", true, "Scan the Mac’s code instead"));
        assert_eq!(words(Mode::Code, "Studio Mac", false).status, "Looking for the internet");
        let mut a = crate::test_agent();
        a.no_way = Some(crate::NoWay::Offline);
        let offline = words_now(&a, Mode::Code, "Studio Mac");
        assert_eq!((offline.status.as_str(), offline.ring, offline.swap), ("This phone is not online", false, "Open Wi-Fi"));
        a.relay_up = true;
        assert_eq!(words_now(&a, Mode::Code, "Studio Mac").swap, code.swap, "it is, after all");
        let pairing = words(Mode::Pairing, "Studio Mac", true);
        assert_eq!((pairing.name.as_str(), pairing.status.as_str(), pairing.ring, pairing.swap), ("Pairing with Studio Mac", "Found Studio Mac", false, ""));
        assert_eq!(keys_seen(Mode::Pairing, None), 0.);
        assert_eq!(keys_seen(Mode::Pairing, Some(Turn { was: Mode::Code, left: 0.75, gone: -0.1 })), 0.75);
    }

    /// What stood in the card's places goes before the next step comes there: never is one read
    /// through the other. (Reduced motion: at once.)
    #[test]
    fn a_step_goes_before_the_next_one_comes() {
        let s = Steps::new();
        let t0 = Instant::now();
        assert_eq!(s.at(Mode::Code, t0), None, "the first step stands whole");
        if motion::reduced() {
            return;
        }
        let at = |ms: u64| s.at(Mode::Pairing, t0 + std::time::Duration::from_millis(ms));
        let turn = at(0).expect("on its way");
        assert_eq!((turn.was, turn.left), (Mode::Code, 1.));
        let mut last = 1.;
        for ms in (0..500).step_by(16) {
            let t = at(ms).unwrap();
            assert!(t.left <= last && (t.left == 0. || t.gone <= 0.), "{ms}: {t:?}");
            last = t.left;
        }
        assert_eq!(at(520), None, "and then it stands");
    }

    /// In the dark the code's white tile goes with it when another step takes its place, evenly and once, and comes with it again: in no picture is there a dot of the code without it, and
    /// none flashes. (The code on it is black on white, and is read.)
    #[test]
    fn in_the_dark_the_code_has_a_tile_that_comes_and_goes_with_it() {
        let _look = studio();
        wears(true);
        let f = Typography::load();
        let mut a = crate::test_agent();
        (a.secret, a.relay_up) = (Some([9; 32]), true);
        let t = Instant::now();
        a.sheet = Some(Sheet::new(None, t));
        let mut cv = Canvas::new(720, 1600);
        let c = card();
        // (the tile's own edge, where no dot is)
        let tile = |cv: &Canvas| cv.get(fp::px(180.), fp::px(c.square + 3.)) & 255;
        let mut film = |a: &Agent, from: u64, to: u64| -> Vec<u32> {
            (from..to).map(|n| {
                draw(a, a.sheet.as_ref().unwrap(), &mut cv, &f, t + std::time::Duration::from_millis(n * 16));
                if let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") {
                    let mut ppm = b"P6\n720 1600\n255\n".to_vec();
                    ppm.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                    std::fs::write(std::path::Path::new(&dir).join(format!("film-dark-card-{n:03}.ppm")), ppm).unwrap();
                }
                tile(&cv)
            }).collect()
        };
        let comes = film(&a, 40, 66);
        assert!(comes.iter().all(|v| *v == 255), "{comes:?}");
        a.scanning = Some(Default::default());
        a.camera_failed = true;
        let goes = film(&a, 66, 110);
        assert!(goes.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 70) && goes[43] == 0x17, "{goes:?}");
        a.scanning = None;
        let again = film(&a, 110, 190);
        assert!(again.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 50) && again[79] == 255, "{again:?}");
        let grey: Vec<u8> = cv.px.iter().map(|p| *p as u8).collect();
        assert_eq!(crate::scan::decode(720, 1600, &grey), vec![a.pairing_url()]);
    }

    /// The first run's card comes with the code on it, whole, and with how it stands: what is on it is one picture that comes up with it. Another step takes its places when it has gone; and
    /// while there is no code her ring stands where it will be.
    #[test]
    fn the_card_comes_with_the_code_on_it() {
        let _look = studio();
        wears(false);
        let f = Typography::load();
        let mut a = crate::test_agent();
        (a.secret, a.relay_up) = (Some([9; 32]), true);
        let t = Instant::now();
        let at = |ms: u64| t + std::time::Duration::from_millis(ms);
        a.sheet = Some(Sheet::new(None, t));
        let mut cv = Canvas::new(720, 1600);
        let c = card();
        // (how dark a part of the card is, of all it could be)
        let ink = |cv: &Canvas, (x, y, w, h): (f32, f32, f32, f32)| -> f32 {
            // (what is still under the glass's foot is not there)
            let r = fp::bounds(x, y, w, h).intersect(cv.bounds());
            (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| 255 - (cv.get(x, y) & 255)).sum::<u32>() as f32 / (r.width() * r.height()).max(1) as f32 / 255.
        };
        let (near, mark, status) = ((160., c.square + 88., 40., 40.), (82., c.square + 10., 30., 30.), (60., c.status, 240., 20.));
        let mut frame = |a: &Agent, n: u64, name: &str, down: f32| {
            draw(a, a.sheet.as_ref().unwrap(), &mut cv, &f, at(n * 16));
            if let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") {
                let mut ppm = b"P6\n720 1600\n255\n".to_vec();
                ppm.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(std::path::Path::new(&dir).join(format!("film-card-{name}-{n:03}.ppm")), ppm).unwrap();
            }
            [near, mark, status].map(|r| ink(&cv, (r.0, r.1 + down, r.2, r.3)))
        };
        // (as far down as it still is: all of it is on it there)
        let seen: Vec<[f32; 3]> = (0..40).map(|n| {
            let mut slide = a.sheet.as_ref().unwrap().slide.get();
            frame(&a, n, "comes", fp::snap(lowered(&c, slide.at_now(at(n * 16)))))
        }).collect();
        let end = seen[39];
        assert!(end[0] > 0.3 && end[1] > 0.2 && end[2] > 0.02, "{end:?}");
        for (n, s) in seen.iter().enumerate().skip(12) {
            assert!((0..3).all(|i| (s[i] - end[i]).abs() < 0.03), "picture {n}: {s:?} of {end:?}");
        }
        assert_eq!(motion(&a, a.sheet.as_ref().unwrap()), Motion::Parts, "only the small ring goes on");
        // (the camera: the code goes, and then the view is there)
        a.scanning = Some(Default::default());
        a.camera_failed = true;
        let seen: Vec<[f32; 3]> = (66..120).map(|n| frame(&a, n, "scans", 0.)).collect();
        let empty = |all: &[[f32; 3]]| all[..14].iter().any(|s| s[0] < 0.03 && s[1] < 0.02);
        assert!(empty(&seen), "in between nothing is there: {:?}", &seen[..14]);
        assert!(seen[53][0] > 0.6, "and then the view: {:?}", seen[53]);
        // (and back)
        a.scanning = None;
        let seen: Vec<[f32; 3]> = (120..190).map(|n| frame(&a, n, "again", 0.)).collect();
        assert!(empty(&seen) && seen.last().unwrap().iter().zip(end).all(|(a, b)| (a - b).abs() < 0.02), "{:?} {end:?}", seen.last());
        // the line breaks: her ring takes its place in 120 ms, and it is all that moves besides the small one
        a.relay_up = false;
        let seen: Vec<[f32; 3]> = (190..230).map(|n| frame(&a, n, "waits", 0.)).collect();
        assert!(seen[9][1] < 0.001 && (0.005..0.2).contains(&seen[39][0]), "{:?} {:?}", seen[9], seen[39]);
        let drawn = a.sheet.as_ref().unwrap().drawn.get().unwrap();
        assert!(drawn.big.is_some_and(|b| b.side == NO_CODE) && drawn.ring.is_some());
        let parts = parts(&a, a.sheet.as_ref().unwrap(), &mut cv, at(230 * 16)).unwrap();
        assert!(parts.len() == 2 && parts.iter().all(|r| r.width() <= 96), "{parts:?}");
        let mut whole = Canvas::new(720, 1600);
        draw(&a, a.sheet.as_ref().unwrap(), &mut whole, &f, at(230 * 16));
        assert!(whole.px[..] == cv.px[..], "the parts are the whole picture");
    }
}
