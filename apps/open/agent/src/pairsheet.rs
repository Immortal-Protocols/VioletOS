//! (9 Dec) The first run's "Pair with your Mac" as a card over Home (Faceplate os/pairsheet.js,
//! `.ps-*` of os/looks.css, interactions.pairSheet; reference handoff/screens/owner-setup-pair-sheet,
//! the owner: "design the pair with Mac pop-up that you get when setting up the device").
//!
//! Home's foot key "Pair with your Mac" hands Home's picture over (violet::faceplate::under) and
//! opens the agent with `ui.agent sheet`; the agent, unpaired, then draws this instead of its
//! pairing page: Home under the sheet's scrim (#0f0f0f at 72 %), the grab 12 over the card, and
//! the card, white, 12 from the screen's sides and foot, corner 27: the Mac (34), its name 17/22,
//! one sentence 14/20 at 56 %, the real pairing code in the system's dots on a #f0f0f0 plate 216
//! (corner 23, the code 20 in), the relay's real state with a small ring, and two grey keys (63,
//! corner 19, 4 apart, 8 in): the other way round (the camera reads the Mac's code, in the plate)
//! and Not now. When the phone reads the Mac's code, a turning ring and "Pairing with <Mac>";
//! paired, a tick; then the card goes, and with it the agent, and Home's first run is over.
//!
//! Everything the card says is the agent's own state: the code's secret, the relay, the camera
//! and the pairing never leave it. Lengths are logical points (360 × 800).
use super::*;
use violet::faceplate::interactions::pair_sheet as numbers;

/// The sheet's scrim (fp-sheet: #0f0f0f at 72 %, as a browser lays it: 184 of 255) and the
/// card's inks on white.
const SCRIM: u32 = 0x0F;
const SCRIM_AT: u32 = 184;
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;
/// black at 56 % on the white card (the sentence, the relay's line and its ring)
const SOFT: u32 = 0xFF70_7070;
/// the camera's view in the plate (`.ps-view`)
const VIEW: u32 = 0xFF2A_2A2A;

/// The card: 12 in from the screen's sides and foot, corner 27; 24 over its contents, 8 at its
/// sides, 8 under its keys (28 when it has none).
const CARD_X: f32 = 12.;
const CARD_W: f32 = 336.;
const CARD_R: f32 = 27.;
const CARD_FOOT: f32 = 12.;
const PAD_TOP: f32 = 24.;
const PAD_X: f32 = 8.;
const PAD_FOOT: f32 = 8.;
const PAD_FOOT_BARE: f32 = 28.;
/// The grab: 32 × 4, its top 12 over the card's.
const GRAB_W: f32 = 32.;
const GRAB_H: f32 = 4.;
const GRAB_OVER: f32 = 12.;
/// The head: the Mac 34, 10 under it the name 17/22, 2 apart its lines; the sentence 14/20 in
/// lines as balanced as `text-wrap: balance` sets them, within 20 of the card's sides.
const MAC: f32 = 34.;
const MAC_GAP: f32 = 10.;
const HEAD_GAP: f32 = 2.;
const HEAD_ROOM: f32 = CARD_W - 2. * PAD_X - 40.;
/// The plate 20 under the sentence; the relay's line 12 under it; the keys 20 under that.
const PLATE_GAP: f32 = 20.;
const STATUS_GAP: f32 = 12.;
const KEYS_GAP: f32 = 20.;
/// The relay's small ring: 16, 8 before its words.
const STATUS_RING: f32 = 16.;
const STATUS_RING_GAP: f32 = 8.;
/// The keys: 63 high, 4 apart, corner 19.
const KEY_H: f32 = 63.;
const KEY_GAP: f32 = 4.;
const KEY_R: f32 = 19.;
/// The turning ring and the tick in the plate: 56.
const MARK: f32 = 56.;

fn style(size: f32, line: f32, tracking_px: f32) -> fp::Style {
    fp::Style { mono: false, size, line, weight: 400, tracking_em: tracking_px / size, uppercase: false }
}
/// The name: 17/22 (letter-spacing −0.112 px, as the card's every line; here 0.17 px more, as
/// the design's Inter, variable, sets 17 narrower at its optical size than the phone's at 14:
/// "Pair with your Mac" as wide as in the reference).
fn title() -> fp::Style {
    style(17., 22., -0.112 - 0.17)
}
/// The sentence and the relay's line: 14/20.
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

/// What the card shows.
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
    /// Where its moving parts stood when it was last drawn whole.
    drawn: Cell<Option<Drawn>>,
}

/// What the last whole frame showed, for the frames that draw only what moves.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Drawn {
    mode: Mode,
    relay: bool,
    press: Option<Key>,
    card: f32,
    plate: f32,
    status: f32,
    ring_x: f32,
    code_whole: bool,
}

impl Sheet {
    pub fn new(under: Option<Canvas>, now: Instant) -> Self {
        let mut slide = motion::Slide::at(0.);
        slide.go(true, now);
        Sheet { under, dimmed: RefCell::new(None), slide: Cell::new(slide), going: false, paired_at: None, press: None, drawn: Cell::new(None) }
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

/// What the card says in `mode`: its name and its sentence.
fn words(mode: Mode, mac: &str) -> (String, &'static str) {
    match mode {
        Mode::Code => ("Pair with your Mac".into(), "Open Violet on your Mac and scan this code with it."),
        Mode::Scan => ("Scan your Mac’s code".into(), "Hold the phone up to the code Violet shows on your Mac."),
        Mode::NoCamera => ("Scan your Mac’s code".into(), "The camera did not start. Show your own code instead."),
        Mode::Pairing => (format!("Pairing with {mac}"), "Keys are being exchanged, on this phone and on the Mac."),
        Mode::Paired => (format!("Paired with {mac}"), "Build with Violet from now on."),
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

fn keyed(mode: Mode) -> bool {
    matches!(mode, Mode::Code | Mode::Scan | Mode::NoCamera)
}

/// Where the card's parts stand, the card at rest.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Card {
    pub y: f32,
    pub h: f32,
    pub title: f32,
    pub lines: Vec<String>,
    pub sentence: f32,
    pub plate: f32,
    pub status: f32,
    pub keys: Option<f32>,
}

pub(super) fn card(f: &Typography, mode: Mode, mac: &str) -> Card {
    let (_, sentence) = words(mode, mac);
    let lines = balanced(f, line(), sentence, HEAD_ROOM);
    let title_top = PAD_TOP + MAC + MAC_GAP + HEAD_GAP;
    let sentence_top = title_top + title().line + HEAD_GAP;
    let plate = sentence_top + line().line * lines.len() as f32 + PLATE_GAP;
    let status = plate + numbers::PLATE + STATUS_GAP;
    let after = status + line().line;
    let (keys, h) = if keyed(mode) {
        let k = after + KEYS_GAP;
        (Some(k), k + 2. * KEY_H + KEY_GAP + PAD_FOOT)
    } else {
        (None, after + PAD_FOOT_BARE)
    };
    let y = tokens::device::HANDSET.height - CARD_FOOT - h;
    Card { y, h, title: y + title_top, lines, sentence: y + sentence_top, plate: y + plate, status: y + status, keys: keys.map(|k| y + k) }
}

/// How far down the card stands at `v` (1 up, 0 gone): wholly under the screen's foot at 0.
fn lowered(c: &Card, v: f32) -> f32 {
    (1. - v) * (c.h + CARD_FOOT + GRAB_OVER)
}

/// The keys' boxes, the card at rest.
fn key_box(c: &Card, k: Key) -> Option<(f32, f32, f32, f32)> {
    let top = c.keys?;
    let y = if k == Key::Swap { top } else { top + KEY_H + KEY_GAP };
    Some((CARD_X + PAD_X, y, CARD_W - 2. * PAD_X, KEY_H))
}

/// What a finger at (x, y) is on: a key; or the scrim over the card, which says Not now as the
/// sheet's scrim does; or the card itself (nothing).
pub(super) fn hit(a: &Agent, s: &Sheet, f: &Typography, x: f32, y: f32) -> Option<Key> {
    let m = mode(a, s);
    let c = card(f, m, &mac(a));
    for k in [Key::Swap, Key::Later] {
        if let Some((kx, ky, kw, kh)) = key_box(&c, k) {
            if x >= kx && x < kx + kw && y >= ky && y < ky + kh {
                return Some(k);
            }
        }
    }
    (keyed(m) && y < c.y - GRAB_OVER).then_some(Key::Later)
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

/// The Mac (os/pairsheet.js `MAC`, a 34 box): a screen 22 × 15 at (6, 8), corner 2.5, and its
/// foot from 3 to 31 at 26.5; lines 1.5 wide, round, in black.
fn mac_mark(cv: &mut Canvas, x: f32, y: f32) {
    let s = fp::SCALE;
    let w = 1.5;
    cv.round_rect(fp::bounds(x + 6. - w / 2., y + 8. - w / 2., 22. + w, 15. + w), (2.5 + w / 2.) * s, BLACK);
    cv.round_rect(fp::bounds(x + 6. + w / 2., y + 8. + w / 2., 22. - w, 15. - w), (2.5 - w / 2.) * s, WHITE);
    cv.line((x + 3.) * s, (y + 26.5) * s, (x + 31.) * s, (y + 26.5) * s, w * s, BLACK);
}

/// The tick (`.ps-tick`: M9 17.5 14.5 23 25 11 in a 34 box), `MARK` across, 1.5 of its box wide.
fn tick(cv: &mut Canvas, x: f32, y: f32) {
    let k = MARK / 34.;
    let p = |px: f32, py: f32| ((x + px * k) * fp::SCALE, (y + py * k) * fp::SCALE);
    let w = 1.5 * k * fp::SCALE;
    let (a, b, c) = (p(9., 17.5), p(14.5, 23.), p(25., 11.));
    cv.line(a.0, a.1, b.0, b.1, w, BLACK);
    cv.line(b.0, b.1, c.0, c.1, w, BLACK);
}

/// The camera's view in the plate (`.ps-view`): its picture (or the words, without a camera) in
/// a square of the plate's inside, corner 12, and a corner mark 22 long and 2 wide, 14 in from
/// each corner, rounded 6 at its bend.
fn view(a: &Agent, f: &Typography, cv: &mut Canvas, x: f32, y: f32, side: f32, no_camera: bool) {
    cv.round_rect(fp::bounds(x, y, side, side), 12. * fp::SCALE, VIEW);
    if no_camera {
        let st = line();
        f.label_mid(cv, st, "No camera here", x, x + side, y + (side - st.line) / 2., 0xFFB8_B8B8);
    } else {
        draw_camera(cv, a.preview.as_ref(), x, y, side);
        round_corners(cv, x, y, side, side, 12., fp::studio::TILE);
    }
    let (inset, long, wide, bend) = (14., 22., 2., 6.);
    let s = fp::SCALE;
    use std::f32::consts::{FRAC_PI_2, PI};
    for (sx, sy) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
        // the corner's own point, and the way in from it
        let cx = if sx > 0. { x + inset } else { x + side - inset };
        let cy = if sy > 0. { y + inset } else { y + side - inset };
        // the bend: a quarter of a ring round (cx + sx·bend, cy + sy·bend), its middle line `bend − 1` out
        let (ox, oy) = (cx + sx * bend, cy + sy * bend);
        let from = match (sx > 0., sy > 0.) {
            (true, true) => FRAC_PI_2,
            (false, true) => 0.,
            (true, false) => -PI,
            (false, false) => -FRAC_PI_2,
        };
        cv.arc(ox * s, oy * s, (bend - wide / 2.) * s, wide * s, from, from + FRAC_PI_2, WHITE);
        // the two arms from the bend to 22
        let (ax0, ax1) = if sx > 0. { (cx + bend, cx + long) } else { (cx - long, cx - bend) };
        let (ay0, ay1) = if sy > 0. { (cy + bend, cy + long) } else { (cy - long, cy - bend) };
        let edge_y = if sy > 0. { cy } else { cy - wide };
        let edge_x = if sx > 0. { cx } else { cx - wide };
        cv.fill(fp::bounds(ax0, edge_y, ax1 - ax0, wide), WHITE);
        cv.fill(fp::bounds(edge_x, ay0, wide, ay1 - ay0), WHITE);
    }
}

/// The card's grey key with its word.
fn key(cv: &mut Canvas, f: &Typography, (x, y, w, h): (f32, f32, f32, f32), word: &str, pressed: bool) {
    cv.round_rect(fp::bounds(x, y, w, h), KEY_R * fp::SCALE, if pressed { fp::studio::PRESSED } else { fp::studio::TILE });
    let st = key_word();
    f.label(cv, st, word, x + (w - f.width(st, word)) / 2., y + (h - st.line) / 2., BLACK);
}

/// Draw the whole screen at `now`: Home under the scrim, the grab and the card.
pub(super) fn draw(a: &Agent, s: &Sheet, cv: &mut Canvas, f: &Typography, now: Instant) {
    let mut slide = s.slide.get();
    let v = slide.at_now(now);
    s.slide.set(slide);
    ground(s, cv, v);
    let m = mode(a, s);
    let name = mac(a);
    let rest = card(f, m, &name);
    let down = lowered(&rest, v);
    let at = |y: f32| y + down;
    let c = Card { y: at(rest.y), title: at(rest.title), sentence: at(rest.sentence), plate: at(rest.plate), status: at(rest.status), keys: rest.keys.map(at), ..rest.clone() };
    // the grab and the card
    cv.round_rect(fp::bounds((360. - GRAB_W) / 2., c.y - GRAB_OVER, GRAB_W, GRAB_H), GRAB_H / 2. * fp::SCALE, fp::studio::TILE);
    cv.round_rect(fp::bounds(CARD_X, c.y, CARD_W, c.h), CARD_R * fp::SCALE, WHITE);
    mac_mark(cv, (360. - MAC) / 2., c.y + PAD_TOP);
    let (head, _) = words(m, &name);
    let t = title();
    f.label(cv, t, &head, (360. - f.width(t, &head)) / 2., c.title, BLACK);
    let l = line();
    for (i, row) in c.lines.iter().enumerate() {
        f.label(cv, l, row, (360. - f.width(l, row)) / 2., c.sentence + l.line * i as f32, SOFT);
    }
    // the plate
    let px = (360. - numbers::PLATE) / 2.;
    cv.round_rect(fp::bounds(px, c.plate, numbers::PLATE, numbers::PLATE), numbers::PLATE_CORNER * fp::SCALE, fp::studio::TILE);
    let inside = numbers::PLATE - 2. * numbers::CODE_IN;
    let (ix, iy) = (px + numbers::CODE_IN, c.plate + numbers::CODE_IN);
    let view_ = &a.composer.pair;
    if m == Mode::Code {
        if view_.code_shown.get().is_none() {
            view_.code_shown.set(Some(now));
        }
    } else {
        view_.code_shown.set(None);
    }
    let mut code_whole = true;
    match m {
        Mode::Code => {
            let shown = view_.code_age(now);
            if let Some(code) = view_.code(&a.pairing_url()).as_ref() {
                code.draw(cv, ix, iy, inside, BLACK, fp::studio::TILE, shown);
            }
            code_whole = shown.is_none_or(|t| t >= super::super::code::arrival());
        }
        Mode::Scan | Mode::NoCamera => view(a, f, cv, ix, iy, inside, m == Mode::NoCamera),
        Mode::Pairing => ring(cv, 180., c.plate + numbers::PLATE / 2., MARK, now, BLACK),
        Mode::Paired => tick(cv, (360. - MARK) / 2., c.plate + (numbers::PLATE - MARK) / 2.),
    }
    // the relay's line: the small ring and its words, centred together (while it waits for the Mac)
    let said: &str = match m {
        Mode::Pairing => "Found it",
        Mode::Paired => "Done",
        _ if a.relay_shown() => "Relay connected · waiting for your Mac",
        _ => "Connecting to the relay",
    };
    let turning = keyed(m);
    let lw = f.width(l, said) + if turning { STATUS_RING + STATUS_RING_GAP } else { 0. };
    let left = (360. - lw) / 2.;
    if turning {
        ring(cv, left + STATUS_RING / 2., c.status + l.line / 2., STATUS_RING, now, SOFT);
    }
    f.label(cv, l, said, left + if turning { STATUS_RING + STATUS_RING_GAP } else { 0. }, c.status, SOFT);
    // the keys
    if let Some(top) = c.keys {
        let first = if m == Mode::Code { "Scan the Mac’s code instead" } else { "Show my code instead" };
        let box_ = |k: Key| {
            let (x, y, w, h) = key_box(&rest, k).unwrap();
            (x, y - rest.keys.unwrap() + top, w, h)
        };
        key(cv, f, box_(Key::Swap), first, s.press == Some(Key::Swap));
        key(cv, f, box_(Key::Later), "Not now", s.press == Some(Key::Later));
    }
    let still = !slide.moving();
    s.drawn.set(still.then_some(Drawn { mode: m, relay: a.relay_shown(), press: s.press, card: c.y, plate: c.plate, status: c.status, ring_x: left + STATUS_RING / 2., code_whole }));
}

/// What moves on the card now (`faceplate::motion`): the card coming or going moves the screen
/// whole, as does news it has not drawn; the code arriving and the rings turning are its parts.
pub(super) fn motion(a: &Agent, s: &Sheet) -> Motion {
    if s.moving() || s.going {
        return Motion::Whole;
    }
    let Some(d) = s.drawn.get() else { return Motion::Whole };
    if d.mode != mode(a, s) || d.relay != a.relay_shown() || d.press != s.press {
        return Motion::Whole;
    }
    if motion::reduced() {
        return Motion::Still;
    }
    if keyed(d.mode) || d.mode == Mode::Pairing || (d.mode == Mode::Code && !d.code_whole) {
        Motion::Parts
    } else {
        Motion::Still
    }
}

/// Draw only what moves over the last whole frame, and say which rectangles to present.
pub(super) fn parts(a: &Agent, s: &Sheet, cv: &mut Canvas, now: Instant) -> Option<Vec<violet::Rect>> {
    let mut d = s.drawn.get()?;
    let mut out = Vec::with_capacity(2);
    let l = line();
    if keyed(d.mode) {
        let half = STATUS_RING / 2. + 1.;
        let (cx, cy) = (d.ring_x, d.status + l.line / 2.);
        let r = fp::bounds(cx - half, cy - half, 2. * half, 2. * half);
        cv.set_clip(r.intersect(cv.bounds()));
        cv.fill(r, WHITE);
        ring(cv, cx, cy, STATUS_RING, now, SOFT);
        out.push(r);
    }
    if d.mode == Mode::Pairing {
        let half = MARK / 2. + 2.;
        let (cx, cy) = (180., d.plate + numbers::PLATE / 2.);
        let r = fp::bounds(cx - half, cy - half, 2. * half, 2. * half);
        cv.set_clip(r.intersect(cv.bounds()));
        cv.fill(r, fp::studio::TILE);
        ring(cv, cx, cy, MARK, now, BLACK);
        out.push(r);
    }
    if d.mode == Mode::Code && !d.code_whole {
        let inside = numbers::PLATE - 2. * numbers::CODE_IN;
        let (x, y) = ((360. - numbers::PLATE) / 2. + numbers::CODE_IN, d.plate + numbers::CODE_IN);
        let r = fp::bounds(x, y, inside, inside);
        cv.set_clip(r.intersect(cv.bounds()));
        cv.fill(r, fp::studio::TILE);
        let view_ = &a.composer.pair;
        let shown = view_.code_age(now);
        if let Some(code) = view_.code(&a.pairing_url()).as_ref() {
            code.draw(cv, x, y, inside, BLACK, fp::studio::TILE, shown);
        }
        d.code_whole = shown.is_none_or(|t| t >= super::super::code::arrival());
        out.push(r);
    }
    cv.reset_clip();
    s.drawn.set(Some(d));
    Some(out)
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

    /// A finger came down on the card: its key takes the pressed tone.
    pub fn sheet_down(&mut self, f: &Typography, x: i32, y: i32) {
        let Some(s) = self.sheet.as_ref() else { return };
        let k = hit(self, s, f, x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        let pressed = k.filter(|_| {
            // (the scrim is no key: it has no pressed tone)
            let m = mode(self, s);
            let c = card(f, m, &mac(self));
            let (lx, ly) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
            [Key::Swap, Key::Later].iter().any(|&kk| key_box(&c, kk).is_some_and(|(kx, ky, kw, kh)| lx >= kx && lx < kx + kw && ly >= ky && ly < ky + kh))
        });
        if let Some(s) = self.sheet.as_mut() {
            s.press = pressed;
        }
        self.dirty = true;
    }

    /// A tap on the card (os/pairsheet.js: a tick for either key).
    pub fn sheet_tap(&mut self, f: &Typography, x: i32, y: i32) {
        let Some(s) = self.sheet.as_ref() else { return };
        if s.going {
            return;
        }
        match hit(self, s, f, x as f32 / fp::SCALE, y as f32 / fp::SCALE) {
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

    /// owner-setup-pair-sheet.json: the card 336 × 560 at (12, 228), the name's line at 298, the
    /// sentence's at 322 (two lines), the plate 216 at (72, 382), the relay's line at 610, the
    /// keys 320 × 63 at (20, 650) and (20, 717).
    #[test]
    fn the_card_stands_where_the_design_has_it() {
        let _look = classic();
        let f = Typography::load();
        let c = card(&f, Mode::Code, "Studio Mac");
        near(c.y, 228., "the card");
        near(c.h, 560., "its height");
        near(c.title, 298., "the name");
        near(c.sentence, 322., "the sentence");
        assert_eq!(c.lines.len(), 2, "{:?}", c.lines);
        near(c.plate, 382., "the plate");
        near(c.status, 610., "the relay's line");
        assert_eq!(key_box(&c, Key::Swap), Some((20., 650., 320., 63.)));
        assert_eq!(key_box(&c, Key::Later), Some((20., 717., 320., 63.)));
        // pairing and paired have no keys: 28 under the relay's line
        let p = card(&f, Mode::Paired, "Studio Mac");
        assert_eq!(p.keys, None);
        near(p.y + p.h, 788., "the card's foot");
        // (its sentence, "Build with Violet from now on.", is one line)
        assert_eq!(p.lines.len(), 1, "{:?}", p.lines);
        near(p.h, 560. - (2. * KEY_H + KEY_GAP + KEYS_GAP + PAD_FOOT) + PAD_FOOT_BARE - 20., "its height");
        // gone, it stands wholly under the screen, grab and all
        near(c.y + lowered(&c, 0.) - GRAB_OVER, 800., "gone");
    }
}
