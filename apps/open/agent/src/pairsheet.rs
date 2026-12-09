//! (9 Dec) Pair with your Mac in Studio: one design for the first run's card over Home (this file:
//! `Sheet`) and the agent's own page (faceplate.rs `pairing_studio`), both made of the parts below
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
//! same slots: the words change, the square's content crosses over in 0.25 s, a key that goes
//! fades and keeps its room, so nothing moves.
//!
//! The card: Home's picture under the sheet's scrim, the grab 12 over the card, the card white,
//! 12 from the screen's sides and foot, corner 27, 28 over its name and 8 at its sides and foot;
//! the code 216, the keys "Scan the Mac's code instead" and "Not now" (grey, 63, 4 apart). Found:
//! the ring turns in the square, "Pairing with <Mac>"; paired, a tick; then the card goes, and
//! with it the agent, and Home's first run is over. Everything it says is the agent's own state.
//! Lengths are logical points (360 × 800).
use super::*;
use violet::faceplate::interactions::pair_mac as layout;
use violet::faceplate::interactions::pair_sheet as numbers;

/// The sheet's scrim (fp-sheet: #0f0f0f at 72 %, as a browser lays it: 184 of 255) and the
/// card's inks on white.
const SCRIM: u32 = 0x0F;
const SCRIM_AT: u32 = 184;
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;
/// black at 56 % on the white (the sentence, the status and its ring)
const SOFT: u32 = 0xFF70_7070;
/// the camera's view in the square (`.pm-view`), and the words in it without a camera
const VIEW: u32 = 0xFF2A_2A2A;
const VIEW_WORDS: u32 = 0xFFB8_B8B8;

/// The card: 12 in from the screen's sides and foot, corner 27.
const CARD_X: f32 = 12.;
const CARD_W: f32 = 336.;
const CARD_R: f32 = 27.;
const CARD_FOOT: f32 = 12.;
/// The grab: 32 × 4, its top 12 over the card's.
const GRAB_W: f32 = 32.;
const GRAB_H: f32 = 4.;
const GRAB_OVER: f32 = 12.;
/// The keys: 63 high, 4 apart, corner 19.
const KEY_H: f32 = 63.;
const KEY_GAP: f32 = 4.;
const KEY_R: f32 = 19.;
/// The small ring before the status's words: 16, 8 before them; the ring and the tick in the
/// square: 56.
const STATUS_RING: f32 = 16.;
const STATUS_RING_GAP: f32 = 8.;
const MARK: f32 = 56.;
/// The camera's view: corner 23, its marks 22 long and 2 wide, 18 in from its corners, bent 6.
const VIEW_R: f32 = 23.;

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
    /// Home's picture, as Home left it (None: Home left none; the page is white under the scrim).
    under: Option<Canvas>,
    /// That picture under the whole scrim, made once.
    dimmed: RefCell<Option<Canvas>>,
    /// Up (1) or going (to 0).
    slide: Cell<motion::Slide>,
    going: bool,
    /// When the phone was paired (the tick stands `numbers::PAIRED`, then the card goes).
    paired_at: Option<Instant>,
    /// The key under a finger.
    press: Option<Key>,
    /// The step shown, and the one before it with when they began to cross over.
    steps: Steps,
    /// Where its moving parts stood when it was last drawn whole.
    drawn: Cell<Option<Drawn>>,
}

/// The step on the screen, and the crossing over from the one before (`layout::FADE`).
#[derive(Default)]
pub(super) struct Steps {
    shown: Cell<Option<Mode>>,
    from: Cell<Option<(Mode, Instant)>>,
}

impl Steps {
    pub(super) fn new() -> Self {
        Steps::default()
    }
    /// The step `now` is `mode`: the one before it and how far the crossing has come (0 to 1, on
    /// the ease of the design's `cubic-bezier(.16, 1, .3, 1)`), or None when it stands whole.
    pub(super) fn at(&self, mode: Mode, now: Instant) -> Option<(Mode, f32)> {
        match self.shown.replace(Some(mode)) {
            Some(was) if was != mode && !motion::reduced() => self.from.set(Some((was, now))),
            None => self.from.set(None),
            _ => {}
        }
        let (was, since) = self.from.get()?;
        let t = now.saturating_duration_since(since).as_secs_f32() / layout::FADE;
        if t >= 1. {
            self.from.set(None);
            return None;
        }
        Some((was, 1. - (1. - t).powi(4)))
    }
    /// Crossing over still.
    pub(super) fn crossing(&self, now: Instant) -> bool {
        self.from.get().is_some_and(|(_, since)| now.saturating_duration_since(since).as_secs_f32() < layout::FADE)
    }
    /// Forget: the next step is shown whole.
    pub(super) fn reset(&self) {
        self.shown.set(None);
        self.from.set(None);
    }
}

/// What the last whole frame showed, for the frames that draw only what moves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Drawn {
    pub mode: Mode,
    pub relay: bool,
    pub press: Option<Key>,
    /// The middle of the small ring before the status (while it waits), and of the ring in the
    /// square (while it pairs).
    pub ring: Option<(f32, f32)>,
    pub big: Option<(f32, f32)>,
}

impl Sheet {
    pub fn new(under: Option<Canvas>, now: Instant) -> Self {
        let mut slide = motion::Slide::at(0.);
        slide.go(true, now);
        Sheet { under, dimmed: RefCell::new(None), slide: Cell::new(slide), going: false, paired_at: None, press: None, steps: Steps::new(), drawn: Cell::new(None) }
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
        Mode::Code => w("Pair with your Mac".into(), "Open Violet on your Mac and scan this code", if relay_up { "Waiting for your Mac" } else { "Connecting to the relay" }.into(), true, "Scan the Mac’s code instead"),
        Mode::Scan => w("Scan your Mac’s code".into(), "Hold the phone up to the code on your Mac", "Looking for the code".into(), true, "Show my code instead"),
        Mode::NoCamera => w("Scan your Mac’s code".into(), "The camera did not start", "Show your own code instead".into(), false, "Show my code instead"),
        Mode::Pairing => w(format!("Pairing with {mac}"), "Keys are being exchanged", format!("Found {mac}"), false, ""),
        Mode::Paired => w(format!("Paired with {mac}"), "Build with Violet from now on", "Done".into(), false, ""),
    }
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

pub(super) fn mac_of(a: &Agent) -> String {
    mac(a)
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
    let y = tokens::device::HANDSET.height - CARD_FOOT - h;
    Card { y, h, title: y + title, sentence: y + sentence, square: y + square, status: y + status, keys: y + keys }
}
fn title_line() -> f32 {
    title().line
}

/// How far down the card stands at `v` (1 up, 0 gone): wholly under the screen's foot at 0.
fn lowered(c: &Card, v: f32) -> f32 {
    (1. - v) * (c.h + CARD_FOOT + GRAB_OVER)
}

/// The keys' boxes, the card at rest.
fn key_box(c: &Card, k: Key) -> (f32, f32, f32, f32) {
    let x = CARD_X + layout::card::PAD[1];
    let y = if k == Key::Swap { c.keys } else { c.keys + KEY_H + KEY_GAP };
    (x, y, CARD_W - 2. * layout::card::PAD[1], KEY_H)
}

/// What a finger at (x, y) is on: a key (while there are keys); or the scrim over the card, which
/// says Not now as the sheet's scrim does; or the card itself (nothing).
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
    (y < c.y - GRAB_OVER).then_some(Key::Later)
}

fn spin(now: Instant) -> f64 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    if motion::reduced() {
        return 0.;
    }
    now.saturating_duration_since(*EPOCH.get_or_init(Instant::now)).as_secs_f64()
}

/// A ring (os/ring.js, load) at (cx, cy), `side` across.
fn ring(cv: &mut Canvas, cx: f32, cy: f32, side: f32, now: Instant, ink: u32) {
    if motion::reduced() {
        fp::ring::Ring::settled(fp::ring::POINTS, fp::ring::Mode::Load, 0.).draw(cv, cx, cy, side, ink);
    } else {
        fp::ring::draw(cv, cx, cy, side, fp::ring::Mode::Load, spin(now), ink);
    }
}

/// A colour under the scrim laid `a` of 255 strong (rounded as a browser composites it).
fn scrimmed(p: u32, a: u32) -> u32 {
    let ch = |c: u32| (c * (255 - a) + SCRIM * a + 127) / 255;
    0xff00_0000 | ch(p >> 16 & 0xff) << 16 | ch(p >> 8 & 0xff) << 8 | ch(p & 0xff)
}

/// Home under the scrim at `v` of its strength.
fn ground(s: &Sheet, cv: &mut Canvas, v: f32) {
    let a = (SCRIM_AT as f32 * v.clamp(0., 1.)).round() as u32;
    if a >= SCRIM_AT {
        let mut dimmed = s.dimmed.borrow_mut();
        if dimmed.is_none() {
            let mut d = Canvas::new(cv.w, cv.h);
            match s.under.as_ref() {
                Some(u) => {
                    for (o, p) in d.px.iter_mut().zip(u.px.iter()) {
                        *o = scrimmed(*p, a);
                    }
                }
                None => d.fill(d.bounds(), scrimmed(WHITE, a)),
            }
            *dimmed = Some(d);
        }
        cv.copy_rows(dimmed.as_ref().unwrap(), 0, cv.h as i32);
        return;
    }
    match s.under.as_ref() {
        Some(u) => {
            for (o, p) in cv.px.iter_mut().zip(u.px.iter()) {
                *o = scrimmed(*p, a);
            }
        }
        None => cv.fill(cv.bounds(), scrimmed(WHITE, a)),
    }
}

/// The name centred, its line box's top at `top`, and 4 under it the sentence at 56 %.
pub(super) fn head(cv: &mut Canvas, f: &Typography, top: f32, w: &Words) {
    let (t, l) = (title(), line());
    f.label(cv, t, &w.name, (360. - f.width(t, &w.name)) / 2., top, BLACK);
    f.label(cv, l, w.say, (360. - f.width(l, w.say)) / 2., top + t.line + layout::SAY, SOFT);
}

/// How it stands, centred on its line at `top`: the small turning ring 8 before the words while it
/// waits. Where the ring's middle is, if it has one.
pub(super) fn status(cv: &mut Canvas, f: &Typography, top: f32, w: &Words, now: Instant) -> Option<(f32, f32)> {
    let l = line();
    let lw = f.width(l, &w.status) + if w.ring { STATUS_RING + STATUS_RING_GAP } else { 0. };
    let left = (360. - lw) / 2.;
    f.label(cv, l, &w.status, left + if w.ring { STATUS_RING + STATUS_RING_GAP } else { 0. }, top, SOFT);
    w.ring.then(|| {
        let at = (left + STATUS_RING / 2., top + l.line / 2.);
        ring(cv, at.0, at.1, STATUS_RING, now, SOFT);
        at
    })
}

/// The square's content for `mode`, the square `side` across at (x, y) (os/pairsheet.js): the
/// code whole, black on the white with its quiet zone in the square; the camera's view `view_in`
/// inside it; the ring turning in its middle; or the tick. Where the ring's middle is, if it
/// turns.
#[allow(clippy::too_many_arguments)]
pub(super) fn square(a: &Agent, f: &Typography, cv: &mut Canvas, mode: Mode, (x, y, side): (f32, f32, f32), view_in: f32, now: Instant) -> Option<(f32, f32)> {
    let (cx, cy) = (x + side / 2., y + side / 2.);
    match mode {
        Mode::Code => {
            if let Some(code) = a.composer.pair.code(&a.pairing_url()).as_ref() {
                code.draw(cv, x, y, side, BLACK, WHITE, None);
            }
            None
        }
        Mode::Scan | Mode::NoCamera => {
            let inner = side - 2. * view_in;
            view(a, f, cv, x + view_in, y + view_in, inner, mode == Mode::NoCamera);
            None
        }
        Mode::Pairing => {
            ring(cv, cx, cy, MARK, now, BLACK);
            Some((cx, cy))
        }
        Mode::Paired => {
            tick(cv, cx - MARK / 2., cy - MARK / 2.);
            None
        }
    }
}

/// What stood in `r` (drawn by `old`) and what stands there now (drawn by `new`), crossed over
/// at `k` (0 the old, 1 the new), on the white.
pub(super) fn crossed(cv: &mut Canvas, r: violet::Rect, k: f32, old: impl FnOnce(&mut Canvas), new: impl FnOnce(&mut Canvas)) {
    let r = r.intersect(cv.bounds());
    if r.is_empty() {
        return;
    }
    cv.set_clip(r);
    cv.fill(r, WHITE);
    old(cv);
    let w = cv.w;
    let rows: Vec<u32> = (r.y0..r.y1).flat_map(|y| cv.px[y as usize * w + r.x0 as usize..y as usize * w + r.x1 as usize].to_vec()).collect();
    cv.fill(r, WHITE);
    new(cv);
    let rw = (r.x1 - r.x0) as usize;
    for (n, y) in (r.y0..r.y1).enumerate() {
        let row = &mut cv.px[y as usize * w + r.x0 as usize..y as usize * w + r.x1 as usize];
        for (i, px) in row.iter_mut().enumerate() {
            let was = rows[n * rw + i];
            if was != *px {
                *px = violet::mix(was, *px, k);
            }
        }
    }
    cv.reset_clip();
}

/// A grey key with its word, `seen` of it (a key that goes fades into the white).
pub(super) fn grey_key(cv: &mut Canvas, f: &Typography, (x, y, w, h): (f32, f32, f32, f32), word: &str, pressed: bool, seen: f32) {
    if seen <= 0.01 {
        return;
    }
    let fill = if pressed { fp::studio::PRESSED } else { fp::studio::TILE };
    cv.round_rect(fp::bounds(x, y, w, h), KEY_R * fp::SCALE, violet::mix(WHITE, fill, seen));
    let st = key_word();
    f.label(cv, st, word, x + (w - f.width(st, word)) / 2., y + (h - st.line) / 2., violet::mix(WHITE, BLACK, seen));
}

/// The tick (`.pm-tick`: M9 17.5 14.5 23 25 11 in a 34 box), `MARK` across, 1.5 of its box wide.
fn tick(cv: &mut Canvas, x: f32, y: f32) {
    let k = MARK / 34.;
    let p = |px: f32, py: f32| ((x + px * k) * fp::SCALE, (y + py * k) * fp::SCALE);
    let w = 1.5 * k * fp::SCALE;
    let (a, b, c) = (p(9., 17.5), p(14.5, 23.), p(25., 11.));
    cv.line(a.0, a.1, b.0, b.1, w, BLACK);
    cv.line(b.0, b.1, c.0, c.1, w, BLACK);
}

/// The camera's view (`.pm-view`): its picture (or the words, without a camera) in a square,
/// corner 23, and a corner mark 22 long and 2 wide, 18 in from each corner, rounded 6 at its bend.
fn view(a: &Agent, f: &Typography, cv: &mut Canvas, x: f32, y: f32, side: f32, no_camera: bool) {
    cv.round_rect(fp::bounds(x, y, side, side), VIEW_R * fp::SCALE, VIEW);
    if no_camera {
        let st = line();
        f.label_mid(cv, st, "No camera here", x, x + side, y + (side - st.line) / 2., VIEW_WORDS);
    } else {
        draw_camera(cv, a.preview.as_ref(), x, y, side);
        round_corners(cv, x, y, side, side, VIEW_R, WHITE);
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

/// How much of the keys is seen in `mode` (1 with keys, 0 without), crossing from `from`.
fn keys_seen(mode: Mode, from: Option<(Mode, f32)>) -> f32 {
    let k = |m: Mode| if keyed(m) { 1. } else { 0. };
    match from {
        Some((was, t)) => k(was) + (k(mode) - k(was)) * t,
        None => k(mode),
    }
}

/// Draw the whole screen at `now`: Home under the scrim, the grab and the card.
pub(super) fn draw(a: &Agent, s: &Sheet, cv: &mut Canvas, f: &Typography, now: Instant) {
    let mut slide = s.slide.get();
    let v = slide.at_now(now);
    s.slide.set(slide);
    ground(s, cv, v);
    let m = mode(a, s);
    let name = mac(a);
    let rest = card();
    let down = lowered(&rest, v);
    let from = s.steps.at(m, now);
    // the grab and the card
    cv.round_rect(fp::bounds((360. - GRAB_W) / 2., rest.y + down - GRAB_OVER, GRAB_W, GRAB_H), GRAB_H / 2. * fp::SCALE, fp::studio::TILE);
    cv.round_rect(fp::bounds(CARD_X, rest.y + down, CARD_W, rest.h), CARD_R * fp::SCALE, WHITE);
    let w = words(m, &name, a.relay_shown());
    head(cv, f, rest.title + down, &w);
    let side = layout::card::CODE;
    let sq = ((360. - side) / 2., rest.square + down, side);
    let big = match from {
        Some((was, k)) => {
            let r = fp::bounds(sq.0, sq.1, side, side);
            crossed(cv, r, k, |cv| { square(a, f, cv, was, sq, layout::card::VIEW_IN, now); }, |cv| { square(a, f, cv, m, sq, layout::card::VIEW_IN, now); });
            None
        }
        None => square(a, f, cv, m, sq, layout::card::VIEW_IN, now),
    };
    let ring_at = status(cv, f, rest.status + down, &w, now);
    // the keys, there while it waits; fading where they stand when it pairs
    let seen = keys_seen(m, from);
    let first = if w.swap.is_empty() { from.map_or("", |(was, _)| words(was, &name, a.relay_shown()).swap) } else { w.swap };
    for (k, word) in [(Key::Swap, first), (Key::Later, "Not now")] {
        let (x, y, kw, kh) = key_box(&rest, k);
        grey_key(cv, f, (x, y + down, kw, kh), word, s.press == Some(k), seen);
    }
    let still = !slide.moving() && from.is_none();
    s.drawn.set(still.then_some(Drawn { mode: m, relay: a.relay_shown(), press: s.press, ring: ring_at, big }));
}

/// What moves on the card now (`faceplate::motion`): the card coming or going, and a step crossing
/// over, move the screen whole, as does news it has not drawn; the rings turning are its parts.
pub(super) fn motion(a: &Agent, s: &Sheet) -> Motion {
    if s.moving() || s.going || s.steps.crossing(Instant::now()) {
        return Motion::Whole;
    }
    let Some(d) = s.drawn.get() else { return Motion::Whole };
    if d.mode != mode(a, s) || d.relay != a.relay_shown() || d.press != s.press {
        return Motion::Whole;
    }
    if motion::reduced() {
        return Motion::Still;
    }
    if d.ring.is_some() || d.big.is_some() { Motion::Parts } else { Motion::Still }
}

/// Draw the turning rings over the last whole frame (the small one before the status, the one in
/// the square while it pairs), and say which rectangles to present.
pub(super) fn ring_parts(cv: &mut Canvas, ring_at: Option<(f32, f32)>, big: Option<(f32, f32)>, now: Instant) -> Vec<violet::Rect> {
    let mut out = Vec::with_capacity(2);
    for (at, side, ink) in [(ring_at, STATUS_RING, SOFT), (big, MARK, BLACK)] {
        let Some((cx, cy)) = at else { continue };
        let half = side / 2. + 2.;
        let r = fp::bounds(cx - half, cy - half, 2. * half, 2. * half);
        cv.set_clip(r.intersect(cv.bounds()));
        cv.fill(r, WHITE);
        ring(cv, cx, cy, side, now, ink);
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
        if self.paired() || !studio::on() {
            return;
        }
        if self.scanning.is_some() || self.invitation.is_some() {
            self.stop_scan();
            self.invitation = None;
            self.connect();
        }
        self.composer.pair.code_shown.set(None);
        self.sheet = Some(Sheet::new(under, Instant::now()));
        self.dirty = true;
    }

    /// A finger came down on the card: its key takes the pressed tone (the scrim is no key: it has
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
        }
        self.dirty = true;
    }

    /// A tap on the card (os/pairsheet.js: a tick for either key).
    pub fn sheet_tap(&mut self, _f: &Typography, x: i32, y: i32) {
        let Some(s) = self.sheet.as_ref() else { return };
        if s.going {
            return;
        }
        match hit(self, s, x as f32 / fp::SCALE, y as f32 / fp::SCALE) {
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

    /// owner-setup-pair-sheet.json (item 45): the card 336 × 496 at (12, 292), the name's line at
    /// 320, the sentence's at 346, the code 216 at (72, 378), the status's line at 606, the keys
    /// 320 × 63 at (20, 650) and (20, 717); one height for every step (the pairing's card is the
    /// same, owner-setup-pair-sheet-pairing.json).
    #[test]
    fn the_card_stands_where_the_design_has_it() {
        let c = card();
        near(c.y, 292., "the card");
        near(c.h, 496., "its height");
        near(c.title, 320., "the name");
        near(c.sentence, 346., "the sentence");
        near(c.square, 378., "the code");
        near(c.status, 606., "the status");
        assert_eq!(key_box(&c, Key::Swap), (20., 650., 320., 63.));
        assert_eq!(key_box(&c, Key::Later), (20., 717., 320., 63.));
        // gone, it stands wholly under the screen, grab and all
        near(c.y + lowered(&c, 0.) - GRAB_OVER, 800., "gone");
    }

    /// What each step says, as os/pairsheet.js `pairWords` (the reference's words): no lamp, the
    /// small ring only while it waits, and no keys while it pairs.
    #[test]
    fn each_step_says_what_the_design_says() {
        let code = words(Mode::Code, "Studio Mac", true);
        assert_eq!((code.name.as_str(), code.say, code.status.as_str(), code.ring, code.swap), ("Pair with your Mac", "Open Violet on your Mac and scan this code", "Waiting for your Mac", true, "Scan the Mac’s code instead"));
        assert_eq!(words(Mode::Code, "Studio Mac", false).status, "Connecting to the relay");
        let pairing = words(Mode::Pairing, "Studio Mac", true);
        assert_eq!((pairing.name.as_str(), pairing.status.as_str(), pairing.ring, pairing.swap), ("Pairing with Studio Mac", "Found Studio Mac", false, ""));
        assert_eq!(keys_seen(Mode::Pairing, None), 0.);
        assert_eq!(keys_seen(Mode::Pairing, Some((Mode::Code, 0.25))), 0.75);
    }

    /// A step crossing over: the old content and the new mixed by how far it has come; whole
    /// again after 0.25 s (reduced motion: at once).
    #[test]
    fn a_step_crosses_over_in_place_and_stands_whole_after_a_quarter_second() {
        let s = Steps::new();
        let t0 = Instant::now();
        assert_eq!(s.at(Mode::Code, t0), None, "the first step stands whole");
        if motion::reduced() {
            return;
        }
        let (was, k) = s.at(Mode::Pairing, t0).expect("crossing");
        assert_eq!((was, k), (Mode::Code, 0.));
        let (_, k) = s.at(Mode::Pairing, t0 + std::time::Duration::from_millis(100)).unwrap();
        assert!(k > 0.8 && k < 1., "an ease out: {k}");
        assert_eq!(s.at(Mode::Pairing, t0 + std::time::Duration::from_millis(260)), None);
        let mut cv = Canvas::new(40, 40);
        crossed(&mut cv, violet::Rect::new(0, 0, 40, 40), 0.5, |cv| cv.fill(cv.bounds(), BLACK), |cv| cv.fill(cv.bounds(), WHITE));
        assert!(matches!(cv.px[20 * 40 + 20] & 0xff, 0x7f..=0x80), "half way between");
    }
}
