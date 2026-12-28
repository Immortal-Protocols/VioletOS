//! The liquid as one part for the system and for every application (330 of the canvas, and 418 to 425): somebody says
//! *what* is to be shown (violet::top::Say), and here, the same for everyone, is decided how large that is and where each part of it stands.
//!
//! Five sizes: the **drop** round the camera; the **bead**, as deep as the band of the time; the **bar**, one row under the camera; the **card**, a
//! question or a list of steps; and what is pulled down (panel.rs).
//!
//! **In a bead a word stands left of the camera and its sign right of it**, each in the middle of its half, never both on one side: "Copied" and its sign, "Listening" and her ring. Without a word
//! (a timer, the charge, what plays) the sign stands left and the figure right. (26 December, the owner, of a check and "Copied" on one side: "makes no sense to have both
//! on one side"; of her word left and her ring right: "looks good"; and of the ring beside its word: "needs slightly more space around the ring".) How far her work is
//! stands in the word's place.
//!
//! 25 December, the owner: "listening and thinking at the top is off balance, not center; you can make that longer on the right side". So
//! everything is as wide right of the camera as left of it. And later that evening: "I also want more padding"; it had enough of it only
//! while a finger was on it; and at night: "it can slightly be wider, so the speaking text is not so close to the camera": 18 from that. A light runs through a word of Violet's.
//!
//! **The room in them** goes by one sheet for the whole system (docs/design/os-store/v22.md, "Containers"; 27 December: "a bit more padding and spacing for buttons"): in a capsule a word has
//! half its height to its end and a sign a third, for a round sign looks further away than a straight letter; so do the words of a key; two keys side by side stand 8 apart; a key in a card
//! has the card's corner less the room round it.
//!
//! Only when two things go on at once does the bead stand off the middle: the newer one has it, and the older one hangs beside it as a drop
//! with its sign (339: "two at once, only then the main thing is allowed to not be centered").
//!
//! The parts are the same in all of them: the sign at the left, words, the end at the right, keys, and more below.
use crate::{
    draw::{cap, cap_width, carry, clock_of, figure, figure_width, large, left_of, made, ring_mode, sign, two, words, Hit, Tones, ALL_ROWS, BLACK, IN_ASK, IN_BAR, T14, T15, T17, THIN34, WHITE},
    edge::{Card, Stands},
    her,
    isle,
    liquid::{self, Shape, CAMERA_X, CAMERA_Y, DROP, JOIN, REST, SQ},
    signs,
};
use violet::{
    faceplate::{self as fp, dark, glint, ring, slider::Slider, touch::{Pressed, Touch}, Typography, SCALE},
    top::{Say, Step, What, With},
    Canvas, Rect,
};

/// The bead: what stands beside the camera stands in the middle of its half, between the camera (so far from the middle) and the bead's end, with so much air to the one and to the other. (870, the owner, 28 December: "with the
/// flower, more spacing, better spacing, this looks off balance": it kept to the two ends.)
const CAMERA: f32 = 12.0;
const AIR_IN: f32 = 16.0;
const AIR_OUT: f32 = 18.0;
const SIGN: f32 = 22.0;
/// From the bead to the drop of what else goes on.
const BESIDE: f32 = 15.0;
/// A sign has air of its own: it stands so much nearer to the end.
const AIR: f32 = 1.5;
/// The bar and the card: 28 of the page free at both sides. (With less the page would run out into a tip there, between the glass's corner and the card.) A sign has 40 of room, 20 in on three sides, and
/// its words stand 13 after what is seen of it.
const HALF: f32 = 152.0;
const LEFT: f32 = CAMERA_X - HALF;
const RIGHT: f32 = CAMERA_X + HALF;
const IN: f32 = 20.0;
const WORDS_X: f32 = LEFT + IN + 40.0 + 12.0;
/// Where words begin without a sign.
const BARE_X: f32 = LEFT + IN + 3.0;
/// The row of a bar begins 12 under the camera and ends 20 over its foot.
const BAR: Shape = Shape { x: CAMERA_X, w: HALF, h: 106.0, r: 38.0 * SQ, k: JOIN };
const ROW: f32 = 46.0;
/// A key in a bar is 40 high and stands as far in as the sign; words end so far before it.
const KEY: f32 = 40.0;
const KEY_FREE: f32 = 10.0;
/// The keys of a card: 52 high, 12 in from its sides and its foot: its corner, 38, less that is theirs. And so far are two keys apart, wherever they stand side by side.
const KEYS: f32 = 52.0;
const KEYS_IN: f32 = 12.0;
const APART: f32 = 8.0;
/// Keep was touched: over so long (seconds) a check is drawn in its place. The same with a word that something is done, so long after it came.
pub const KEPT_COMES: f32 = 0.34;
pub const CHECK_AT: f64 = 0.16;
/// A check is being drawn in it, `age` after it came. (Also one that was asked for by its name: Home's "Done" stood there with the first dot of it until the next minute came.)
pub fn check_comes(stands: &Stands, age: f64) -> bool {
    age < CHECK_AT + f64::from(KEPT_COMES) + 0.03 && matches!(stands, Stands::Said(s) | Stands::Small(s) if matches!(s.what, What::Word { .. }) && bead_sign(s) == "check")
}
const CARD_TOP: f32 = 52.0;
const CARD_R: f32 = 38.0 * SQ;
/// The volume's row, as in the control center: from where its sign begins to where its figure ends, and its middle. From the camera's lower edge to the line are as many as from that row to the card's foot and sides: 20.
pub const ROW_OF_SOUND: (f32, f32) = (SLIDER_LEFT + 20.0, 2.0 * liquid::SLIDER.w - 40.0);
const SLIDER_LEFT: f32 = CAMERA_X - liquid::SLIDER.w;
const SOUND_Y: f32 = 58.0;
const STEP: f32 = 28.0;

/// How deep the deepest of them is: what a picture of one needs.
pub const DEEPEST: f32 = 310.0;

// ---------------------------------------------------------------- how large

/// What stands right of the camera.
#[derive(Clone, Debug, PartialEq)]
enum End {
    Nothing,
    /// Violet's ring, in what she does.
    Ring(String),
    Sign(String),
    Figure(String),
    /// A key, as a word alone.
    Key(String),
    /// Bars that go with what plays.
    Bars,
}
/// What stands in a bead: a sign left of the camera only where there is no word, a word, and what ends it.
#[derive(Clone, Debug, PartialEq)]
struct Holds {
    sign: String,
    word: String,
    end: End,
}
fn holds(f: &Typography, s: &Say) -> Holds {
    let (sign, word) = (bead_sign(s), bead_text(f, s));
    let hers = is_hers(&sign);
    let figure = match &s.what {
        What::Word { with: With::Share(p), .. } | What::Note { share: Some(p), .. } => Some(format!("{p}%")),
        What::Timer { end_ms, .. } => Some(clock_of(left_of(*end_ms))),
        _ => None,
    };
    match (&s.what, figure) {
        // (what is being built says so, and what grows there says how far: 870 of the canvas)
        (_, Some(_)) if builds(&sign) => Holds { sign: String::new(), word, end: End::Ring(sign) },
        // (how far other work of hers is stands where its word would)
        (_, Some(n)) if hers => Holds { sign: String::new(), word: n, end: End::Ring(sign) },
        (_, Some(n)) if word.is_empty() => Holds { sign, word, end: End::Figure(n) },
        (_, Some(n)) => Holds { sign: String::new(), word, end: End::Figure(n) },
        (What::Music { .. }, _) => Holds { sign, word, end: End::Bars },
        (What::Try { yes, .. }, _) => Holds { sign: String::new(), word, end: End::Key(yes.clone()) },
        _ => Holds { sign: String::new(), word, end: if hers { End::Ring(sign) } else if sign.is_empty() { End::Nothing } else { End::Sign(sign) } },
    }
}
impl End {
    fn width(&self, f: &Typography) -> f32 {
        match self {
            End::Nothing => 0.0,
            End::Ring(_) => 2.0 * crate::cloth::LINE * her::RING,
            End::Sign(_) => SIGN - 2.0 * AIR,
            End::Figure(n) => figure_width(f, T14, n),
            End::Key(word) => f.width(T14, word),
            End::Bars => 23.0,
        }
    }
}
/// The word of a bead, cut to what fits before the time.
fn bead_word<'a>(s: &'a Say) -> &'a str {
    match &s.what {
        What::Word { word, .. } => word,
        What::Note { then, title, .. } => if then.is_empty() { title } else { then },
        What::Ask { title, .. } => title,
        // (a sign and a figure are enough: 403)
        What::Music { .. } | What::Timer { .. } => "",
        What::Try { title, .. } => title,
    }
}
/// The sign of a bead. Violet's own words carry her ring, in what she does; what is done a check, if it has no sign of its own.
fn bead_sign(s: &Say) -> String {
    match (&s.what, s.sign.as_str()) {
        (What::Word { with: With::Eye, .. }, _) => "ring:think".into(),
        (What::Word { with: With::Check, .. }, "") => "check".into(),
        (What::Word { word, with }, "") if s.open.ends_with("/agent") => match with {
            With::Voice if word.starts_with("Talk") || word.starts_with("Speak") => "ring:speak".into(),
            With::Voice => "ring:listen".into(),
            With::Share(_) => "ring:build".into(),
            _ => "ring:think".into(),
        },
        (What::Timer { .. }, _) => "timer".into(),
        (What::Music { .. }, "") => "app:music".into(),
        (_, sign) => sign.into(),
    }
}
/// Something is being built: an app, which is a flower that grows, or the phone's own system.
pub fn builds(sign: &str) -> bool {
    matches!(sign, "made" | "made:phone")
}
/// It is her ring: in what she does, or in what she makes, which closes it.
fn is_hers(sign: &str) -> bool {
    sign.starts_with("ring") || sign.starts_with("made")
}
const WORD_MOST: f32 = 96.0;
/// What stands there of a line that is longer: whole words, as "Tapping" of "Tapping Obskura". Where too little would be left of it
/// ("My" of a long name) it is cut as any other line.
fn bead_text(f: &Typography, s: &Say) -> String {
    let all = bead_word(s);
    let mut some = all;
    while f.width(T14, some) > WORD_MOST {
        some = some.rfind(' ').map_or("", |at| some[..at].trim_end_matches([' ', ',', ':']));
    }
    if some.len() == all.len() || f.width(T14, some) >= WORD_MOST * 0.4 { some.into() } else { f.fit(T14, all, WORD_MOST) }
}

/// A bead reaches as far to the left of the camera as to the right, and what stands on a side stands in the middle of that: the word on one line with the sign, both with the same air round them. Beside something else (`two`) each
/// side is only as wide as it needs to be.
struct Bead {
    /// How far it reaches from the camera's middle, to the left and to the right.
    left: f32,
    right: f32,
    /// The sign's left, if it stands left; the word's left and width; the end's left.
    sign: Option<f32>,
    word: (f32, f32),
    end: f32,
    wide_end: f32,
    holds: Holds,
}
fn bead(f: &Typography, s: &Say, two: bool) -> Bead {
    let holds = holds(f, s);
    let word = f.width(T14, &holds.word).ceil();
    let (sign, end) = (if holds.sign.is_empty() { 0.0 } else { SIGN - 2.0 * AIR }, holds.end.width(f).ceil());
    let side = |w: f32| if w > 0.0 { CAMERA + AIR_IN + w + AIR_OUT } else { REST.w };
    let (left, right) = (side(word.max(sign)), side(end));
    let (left, right) = if two { (left, right) } else { (left.max(right), left.max(right)) };
    // (words are set on whole dots: where it stands is one)
    let mid = |reach: f32| (CAMERA + reach) / 2.0;
    let from = |x: f32| fp::snap(x);
    Bead { left, right, sign: (sign > 0.0).then_some(from(CAMERA_X - mid(left) - sign / 2.0) - AIR), word: (from(CAMERA_X - mid(left) - word / 2.0), word), end: from(CAMERA_X + mid(right) - end / 2.0), wide_end: end, holds }
}
impl Bead {
    fn shape(&self) -> Shape {
        Shape { x: CAMERA_X + (self.right - self.left) / 2.0, w: (self.left + self.right) / 2.0, h: BEAD, r: BEAD / 2.0, k: 28.0 }
    }
}
/// The bead beside something else that goes on, and the middle of that one's drop.
pub fn shape_of_two(f: &Typography, s: &Say) -> (Shape, f32) {
    let b = bead(f, s, true);
    (b.shape(), CAMERA_X + b.right + BESIDE + DROP)
}
/// The charge as it is told once: a sign and a figure, as everything that is only that (421).
fn plugged(level: i32) -> Say {
    Say::word("", With::Share(level.clamp(0, 100) as u8)).sign("bolt")
}

fn words_x(signed: bool) -> f32 {
    if signed { WORDS_X } else { BARE_X }
}
/// A question's lines: its title in one or two, what it says in up to three.
struct Asked {
    title: Vec<String>,
    line: Vec<String>,
    sign: bool,
    keys: f32,
}
const ASK_W: f32 = 2.0 * HALF - 56.0;
/// Its sign, and the room under it.
const ASK_SIGN: f32 = IN_ASK + 10.0;
fn asked(f: &Typography, s: &Say) -> Asked {
    let (title, line, sign) = match &s.what {
        What::Ask { title, line, .. } => (title.clone(), line.as_str(), s.sign != "none"),
        // (what is tried: the question is all there is to say. A name of several words is told from the rest of it)
        What::Try { title, yes, .. } => (if title.contains(' ') { format!("{yes} “{title}”?") } else { format!("{yes} {title}?") }, "", false),
        _ => (String::new(), "", false),
    };
    let (title, line) = (lines(f, T17, &title, ASK_W, 2), lines(f, T14, line, ASK_W, 3));
    let keys = CARD_TOP + if sign { ASK_SIGN } else { 0.0 } + 22.0 * title.len() as f32 + if line.is_empty() { 0.0 } else { 2.0 + 20.0 * line.len() as f32 } + 18.0;
    Asked { title, line, sign, keys }
}
/// Words in lines, the last one cut.
fn lines(f: &Typography, s: fp::Style, text: &str, w: f32, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let full = out.len() == most;
        match out.last_mut() {
            Some(l) if full || f.width(s, &format!("{l} {word}")) <= w => {
                l.push(' ');
                l.push_str(word);
            }
            _ => out.push(word.into()),
        }
    }
    if let Some(l) = out.last_mut() {
        *l = f.fit(s, l, w);
    }
    out
}

/// How deep a drop with a word is: as deep as the band of the time, with the camera's middle in its own.
pub const BEAD: f32 = 2.0 * CAMERA_Y;

/// How large it is, and where.
pub fn shape(stands: &Stands, f: &Typography) -> Shape {
    match stands {
        Stands::Small(s) => bead(f, s, false).shape(),
        Stands::Plugged { level, .. } => bead(f, &plugged(*level), false).shape(),
        Stands::Volume => liquid::SLIDER,
        Stands::Low { .. } => BAR,
        Stands::Said(s) => match &s.what {
            What::Word { .. } => bead(f, s, false).shape(),
            What::Note { steps, .. } if !steps.is_empty() => Shape { h: BAR.h + STEP * steps.len() as f32 + 16.0, r: CARD_R, ..BAR },
            What::Note { .. } | What::Music { .. } | What::Timer { .. } => BAR,
            What::Ask { .. } | What::Try { .. } => Shape { h: asked(f, s).keys + KEYS + KEYS_IN, r: CARD_R, ..BAR },
        },
    }
}
/// Something stands before its words. (What plays always has a sign: an application's own, or that of music.)
fn signed(s: &Say) -> bool {
    !s.sign.is_empty() || matches!(s.what, What::Music { .. })
}
/// Where Violet's ring stands in a word of hers: its middle and its box.
pub fn ring_in(stands: &Stands, f: &Typography) -> [f32; 3] {
    match stands {
        Stands::Small(s) | Stands::Said(s) if is_bead(stands) => [ring_of(&bead(f, s, false)), CAMERA_Y, her::RING],
        _ => [LEFT + IN + 20.0, ROW + 20.0, 34.0],
    }
}
fn ring_of(b: &Bead) -> f32 {
    b.end + b.wide_end / 2.0
}
/// Her sign beside a word, and its middle. It is no part of a card: it is the same one whatever the word is (her.rs).
pub fn her(stands: &Stands, f: &Typography, two: bool) -> Option<(her::Sign, f32)> {
    let (Stands::Small(s) | Stands::Said(s)) = stands else { return None };
    if !is_bead(stands) {
        return None;
    }
    let b = bead(f, s, two);
    let End::Ring(what) = &b.holds.end else { return None };
    Some((if what.starts_with("made") { her::Sign::Made(made(what)) } else { her::Sign::Ring(ring_mode(what)) }, ring_of(&b)))
}
/// An app or the phone's system is being built, and it stands beside the camera as a word: that can be opened (isle.rs).
pub fn opens(stands: &Stands) -> Option<&Say> {
    match stands {
        Stands::Small(s) if builds(&s.sign) && matches!(s.what, What::Note { .. }) => Some(s),
        _ => None,
    }
}
pub fn is_bead(stands: &Stands) -> bool {
    matches!(stands, Stands::Small(_) | Stands::Plugged { .. } | Stands::Said(Say { what: What::Word { .. }, .. }))
}

// ---------------------------------------------------------------- where its keys are

/// Two answers, side by side.
fn two_keys(y: f32) -> Vec<(f32, f32, f32, f32)> {
    let w = (RIGHT - LEFT - 2.0 * KEYS_IN - APART) / 2.0;
    vec![(LEFT + KEYS_IN, y, w, KEYS), (LEFT + KEYS_IN + w + APART, y, w, KEYS)]
}

/// From which row of its picture on (device pixels) the two answers of a question are, and how much of them there is (of 256) as long as the black is only `deep`: they come once there is black round them, and go before
/// that closes. (A white key was cut by the edge that came down over it.)
pub fn answers_yet(stands: &Stands, f: &Typography, deep: f32) -> (i32, u32) {
    let Stands::Said(s @ Say { what: What::Ask { .. } | What::Try { .. }, .. }) = stands else { return ALL_ROWS };
    let top = asked(f, s).keys;
    (((top - 9.0) * SCALE) as i32, (256.0 * fp::spring::smoothstep(top + KEYS - 6.0, top + KEYS + KEYS_IN - 1.0, deep)) as u32)
}

/// Each key and where it stands, from the left (points).
fn keys(stands: &Stands, f: &Typography) -> Vec<(f32, f32, f32, f32)> {
    let end = |words: &[&str]| {
        let y = ROW;
        let mut x = RIGHT - IN;
        let mut out: Vec<_> = words.iter().rev().map(|w| {
            let wide = if signs::known(w) { KEY } else { cap_width(f, w, KEY) };
            x -= wide;
            let at = (x, y, wide, KEY);
            x -= APART;
            at
        }).collect();
        out.reverse();
        out
    };
    match stands {
        Stands::Said(s) => match &s.what {
            What::Note { key, .. } if !key.is_empty() => end(&[key]),
            What::Timer { .. } => end(&["Stop"]),
            What::Music { playing, .. } => end(&[if *playing { "pause" } else { "play" }, "next"]),
            What::Ask { .. } | What::Try { .. } => two_keys(asked(f, s).keys),
            _ => Vec::new(),
        },
        Stands::Low { key: true, .. } => end(&["Dim"]),
        _ => Vec::new(),
    }
}

pub fn hit(c: &Card, f: &Typography, x: f32, y: f32) -> Option<Hit> {
    if c.stands == Stands::Volume {
        return (y > SOUND_Y - 26.0).then_some(Hit::Slide(1));
    }
    // (beside the camera Keep has all of its side)
    if let Stands::Small(Say { what: What::Try { .. }, .. }) = &c.stands {
        return (c.kept.is_none() && x > CAMERA_X + REST.w + 4.0).then_some(Hit::Key(1));
    }
    // (a finger has 52 by 52, however small a key is drawn; between two it is the nearer one's)
    let all = keys(&c.stands, f);
    let near = |k: &(f32, f32, f32, f32)| (k.0 - x).max(x - k.0 - k.2).max(0.0);
    (0..all.len()).filter(|&i| near(&all[i]) <= 6.0 && (y - all[i].1 - all[i].3 / 2.0).abs() < all[i].3 / 2.0 + 8.0).min_by(|a, b| near(&all[*a]).total_cmp(&near(&all[*b]))).map(Hit::Key)
}

// ---------------------------------------------------------------- how it looks

/// How often a thing looks another way by itself, in seconds. `age`: how long it stands there; a sign of the marker moves only at first.
pub fn beat(stands: &Stands, age: f64) -> Option<f64> {
    use violet::shop::parts::{has_sign, BOILS, STEPS};
    let of = |s: &str| if is_hers(s) { Some(1.0 / 30.0) } else { (age < BOILS + 1.0 / STEPS && has_sign(s)).then_some(1.0 / STEPS) };
    match stands {
        Stands::Said(s) | Stands::Small(s) => match &s.what {
            What::Word { with: With::Dots | With::Voice | With::Eye, .. } => Some(1.0 / 30.0),
            What::Timer { .. } => Some(0.25),
            What::Music { playing: true, .. } if is_bead(stands) => Some(1.0 / 30.0),
            What::Note { steps, .. } if steps.iter().any(|s| s.1 == Step::Now) => Some(1.0 / 30.0),
            _ if is_bead(stands) => of(&bead_sign(s)),
            _ => of(&s.sign),
        },
        _ => None,
    }
}
/// A word of a voice: her ring goes with it.
pub fn speaks(stands: &Stands) -> bool {
    matches!(stands, Stands::Said(s) | Stands::Small(s) if matches!(s.what, What::Word { with: With::Voice, .. }))
}

fn bars(cv: &mut Canvas, x: f32, cy: f32, now: f64) {
    for i in 0..5 {
        let (n, t) = (i as f64, now);
        let a = 0.28 + 0.72 * ((t * (3.1 + n * 0.7) + n * 1.7).sin() * (t * 1.3 + n * 0.6).sin()).abs() as f32;
        let h = 14.0 * a;
        cv.round_rect(fp::bounds(x + i as f32 * 5.0, cy - h / 2.0, 2.5, h), 1.25 * SCALE, WHITE);
    }
}
/// What waits, in a list of steps: three dots, one after the other.
fn dots(cv: &mut Canvas, x: f32, cy: f32, now: f64) {
    for i in 0..3 {
        let p = ((now - i as f64 * 0.16) / 1.2).rem_euclid(1.0) as f32;
        let up = if p < 0.6 { fp::spring::smoothstep(0.0, 1.0, 1.0 - (p / 0.3 - 1.0).abs()) } else { 0.0 };
        let v = (255.0 * (0.3 + 0.7 * up)) as u32;
        cv.circle((x + 2.5 + i as f32 * 7.5) * SCALE, (cy - 2.0 * up) * SCALE, 2.0 * SCALE, BLACK | v << 16 | v << 8 | v);
    }
}

/// It is something she does: her word has the light.
fn hers(s: &Say) -> bool {
    is_hers(&bead_sign(s)) && !matches!(s.what, What::Word { with: With::Nothing | With::Check, .. })
}

/// A sign of a bead, in a box of `SIGN` whose left is `x`.
fn small_sign(cv: &mut Canvas, f: &Typography, t: &Tones, s: &Say, name: &str, x: f32, now: f64) {
    let (cx, cy) = (x + SIGN / 2.0, CAMERA_Y);
    match name {
        _ if signs::known(name) => signs::draw(cv, name, cx - SIGN / 2.0, cy - SIGN / 2.0, SIGN, 1.8, WHITE, if name == "copy" { 0.0 } else { 1.0 }),
        _ if name.starts_with("ring") => ring::draw(cv, cx, cy, SIGN, ring_mode(name), now, WHITE),
        _ if name.starts_with("made") => fp::made::small(cv, (cx, cy), SIGN, made(name), s.share_of().unwrap_or(1.0), now, WHITE),
        _ => small_picture(cv, f, t, name, bead_word(s), cx, cy, now, s.share_of()),
    }
}
/// An application, a person or a sign of the marker, small. With a share an application's sign fills with it, from its foot.
#[allow(clippy::too_many_arguments)]
fn small_picture(cv: &mut Canvas, f: &Typography, t: &Tones, name: &str, title: &str, cx: f32, cy: f32, now: f64, share: Option<f32>) {
    let mut big = Canvas::new(96, 96);
    // (drawn at its usual size and made smaller: every sign there is has that one)
    sign(&mut big, f, t, name, title, (24.0, 24.0, IN_BAR), (now, f64::MAX), 1.0);
    let side = (SIGN * SCALE) as i32;
    let (x0, y0) = ((cx * SCALE) as i32 - side / 2, (cy * SCALE) as i32 - side / 2);
    let from = 8.0;
    let k = (96.0 - 2.0 * from) / side as f32;
    for y in 0..side {
        for x in 0..side {
            let (a, b) = (from + (x as f32 + 0.5) * k, from + (y as f32 + 0.5) * k);
            let (mut sum, n) = ([0f32; 3], 9.0);
            for i in 0..9 {
                let (u, v) = (a + (i % 3 - 1) as f32 * k / 3.0, b + (i / 3 - 1) as f32 * k / 3.0);
                let p = big.get(u as i32, v as i32);
                for (c, s) in sum.iter_mut().enumerate() {
                    *s += (p >> (16 - 8 * c) & 255) as f32 / n;
                }
            }
            // (what is not there yet is pale)
            let there = share.map_or(1.0, |s| if 1.0 - (y as f32 + 0.5) / side as f32 <= s { 1.0 } else { 0.3 });
            let c = sum.map(|v| (v * there).round().min(255.0) as u32);
            let to = 0xff00_0000 | c[0] << 16 | c[1] << 8 | c[2];
            if to != BLACK {
                cv.fill(Rect::new(x0 + x, y0 + y, x0 + x + 1, y0 + y + 1), to);
            }
        }
    }
}

/// Beside the camera, on one line with its middle: a word to its left, its sign to its right. `age`: how long it stands there;
/// `shine`: where the light that runs through her words is by now, and how far the island is opened to both sides; `two`: something else goes on beside it; how its key stands under a finger, and how long ago it was touched, if it was.
#[allow(clippy::too_many_arguments)]
fn draw_bead(cv: &mut Canvas, f: &Typography, t: &Tones, s: &Say, two: bool, (now, age): (f64, f64), (shine, wide): (f64, f32), (key, kept): (Pressed, Option<f64>)) {
    let b = bead(f, s, two);
    let (cy, top) = (CAMERA_Y, CAMERA_Y.round() - 10.0);
    if let Some(x) = b.sign {
        small_sign(cv, f, t, s, &b.holds.sign, x, now);
    }
    // (a light runs through a word of hers; a figure stands as it is)
    let word = &b.holds.word;
    if word.ends_with('%') {
        figure(cv, f, T14, word, b.word.0, top, WHITE);
    } else if let End::Key(_) = b.holds.end {
        // (what it is about stands back a little: what one can do is white. Once it is done the name is what counts)
        let k = kept.map_or(0.0, |t| fp::spring::smoothstep(0.0, KEPT_COMES, t as f32));
        words(cv, f, T14, word, b.word.0, top, WORD_MOST, violet::mix(t.soft, WHITE, k));
    } else if hers(s) {
        let x = b.word.0 + (isle::IN - b.word.0) * wide;
        if wide <= 0.0 || (x * SCALE).fract() == 0.0 {
            glint::draw(cv, f, T14, word, x, top, dark::SECOND, WHITE, shine);
        } else {
            // (on its way it is carried, between two dots: set anew at each place its letters went by whole ones)
            let mut own = Canvas::new(((b.word.1 + 6.0) * SCALE) as usize, (22.0 * SCALE) as usize);
            own.fill(own.bounds(), BLACK);
            glint::draw(&mut own, f, T14, word, 2.0, 0.0, dark::SECOND, WHITE, shine);
            carry(cv, &own, [(x - 2.0) * SCALE, top * SCALE], 256);
        }
    } else {
        words(cv, f, T14, word, b.word.0, top, WORD_MOST, WHITE);
    }
    match &b.holds.end {
        End::Nothing => {}
        // (that is one thing whatever the word is: her.rs)
        End::Ring(_) => {}
        // (what is done: its check is drawn once the word can be read)
        End::Sign(what) if what == "check" => signs::draw(cv, what, b.end - AIR, cy - SIGN / 2.0, SIGN, 1.8, WHITE, fp::spring::smoothstep(0.0, 1.0, ((age - CHECK_AT) as f32 / KEPT_COMES).clamp(0.0, 1.0))),
        End::Sign(what) => small_sign(cv, f, t, s, what, b.end - AIR, now),
        End::Figure(n) => figure(cv, f, T14, n, b.end, top, WHITE),
        End::Key(word) => {
            // (touched, it goes, and a check is drawn where it ended)
            let gone = kept.map_or(0.0, |t| fp::spring::smoothstep(0.0, 0.10, t as f32));
            if gone < 1.0 {
                f.label(cv, T14, word, b.end, top, violet::mix(violet::mix(WHITE, t.soft, key.tone), BLACK, gone) | BLACK);
            }
            let there = kept.map_or(0.0, |t| ((t as f32 - 0.08) / (KEPT_COMES - 0.08)).clamp(0.0, 1.0));
            if there > 0.0 {
                let x = ring_of(&b) - SIGN / 2.0;
                signs::draw(cv, "check", x, cy - SIGN / 2.0, SIGN, 1.8, WHITE, fp::spring::smoothstep(0.0, 1.0, there));
            }
        }
        End::Bars => bars(cv, b.end, cy, if matches!(s.what, What::Music { playing: true, .. }) { now } else { 0.0 }),
    }
}
/// Two answers under it, the second one white.
fn draw_answers(cv: &mut Canvas, f: &Typography, t: &Tones, at: &[(f32, f32, f32, f32)], words: [&str; 2], tone: &dyn Fn(usize) -> Pressed) {
    for (i, (word, white)) in words.into_iter().zip([false, true]).enumerate() {
        let (k, b) = (tone(i), at[i]);
        let (rest, down, ink) = if white { (dark::WHITE, dark::WHITE_DOWN, BLACK) } else { (t.key, t.key_down, WHITE) };
        let (kx, ky, kw, kh) = k.rect(b.0, b.1, b.2, b.3);
        // (round ends, as every key's: with the softer curve of a box they came nearer to the card's corner than to its sides, 9.6 for 12)
        cv.round_rect(fp::bounds(kx, ky, kw, kh), kh / 2.0 * SCALE, violet::mix(rest, down, k.tone));
        f.label_mid(cv, T15, &f.fit(T15, word, b.2 - 24.0), kx, kx + kw, fp::snap(ky + kh / 2.0 - 10.0), ink);
    }
}

/// The two lines of a bar; `right`: where they have to end.
#[allow(clippy::too_many_arguments)]
fn draw_words(cv: &mut Canvas, f: &Typography, t: &Tones, a: &str, b: &str, signed: bool, right: f32) {
    let x = words_x(signed);
    two(cv, f, t, a, b, x, ROW - 2.0, right - x);
}
/// A key at the end of a bar: its word, or its sign.
fn draw_key(cv: &mut Canvas, f: &Typography, t: &Tones, at: (f32, f32, f32, f32), word: &str, white: bool, k: Pressed) {
    if !signs::known(word) {
        cap(cv, f, t, word, at.0 + at.2, at.1, KEY, white, k);
        return;
    }
    let (rest, down, ink) = if white { (dark::WHITE, dark::WHITE_DOWN, BLACK) } else { (t.key, t.key_down, WHITE) };
    let (cx, cy, r) = k.circle(at.0 + KEY / 2.0, at.1 + KEY / 2.0, KEY / 2.0);
    cv.circle(cx * SCALE, cy * SCALE, r * SCALE, violet::mix(rest, down, k.tone));
    let side = 21.0 * k.scale(KEY, KEY);
    signs::draw(cv, word, cx - side / 2.0, cy - side / 2.0, side, 1.8, ink, 1.0);
}

/// A card as it stands, on the black it stands on. `other`: what else goes on, in the drop beside it; `volume` and how far its sign is crossed out; `shine`, `wide`: `draw_bead`.
#[allow(clippy::too_many_arguments)]
pub fn draw(cv: &mut Canvas, f: &Typography, t: &Tones, c: &Card, other: Option<&Say>, touch: &Touch<Hit>, (volume, silent): (&Slider, f32), now: f64, (shine, wide): (f64, f32)) {
    let rows = ((shape(&c.stands, f).h + 10.0) * SCALE) as i32;
    cv.fill(Rect::new(0, 0, 720, rows.min(cv.h as i32)), BLACK);
    let tone = |n: usize| touch.of(&Hit::Key(n));
    let at = keys(&c.stands, f);
    // where the words of a row have to end
    let ends = |n: usize| at.get(n).map_or(RIGHT - IN - 4.0, |k| k.0 - KEY_FREE);
    let (two, times, no_key) = (other.is_some(), (now, now - c.since), (Pressed::default(), None));
    if let (Stands::Small(s) | Stands::Said(s), Some(b), true) = (&c.stands, other, wide <= 0.0) {
        small_sign(cv, f, t, b, &bead_sign(b), shape_of_two(f, s).1 - SIGN / 2.0, now);
    }
    match &c.stands {
        Stands::Plugged { level: charge, .. } => draw_bead(cv, f, t, &plugged(*charge), false, times, (shine, 0.0), no_key),
        Stands::Volume => crate::panel::line(cv, f, t, ROW_OF_SOUND, SOUND_Y, ("mute", silent), volume),
        Stands::Low { level, line, key } => {
            draw_words(cv, f, t, "Battery low", &if line.is_empty() { format!("{level}%") } else { format!("{level}%, {}", lower(line)) }, false, ends(0));
            if *key {
                draw_key(cv, f, t, at[0], "Dim", false, tone(0));
            }
        }
        Stands::Small(s) => draw_bead(cv, f, t, s, two, times, (shine, wide), (tone(1), c.kept.map(|t| now - t))),
        Stands::Said(s) => match &s.what {
            What::Word { .. } => draw_bead(cv, f, t, s, two, times, (shine, wide), no_key),
            What::Note { title, line, key, light, share, steps, .. } => {
                if signed(s) {
                    sign(cv, f, t, &s.sign, title, (LEFT + IN + 20.0, ROW + 20.0, IN_BAR), times, c.grown.is());
                }
                let mut right = ends(0);
                if !key.is_empty() {
                    draw_key(cv, f, t, at[0], key, *light, tone(0));
                } else if let Some(p) = share {
                    let n = format!("{p}%");
                    let w = figure_width(f, T14, &n);
                    figure(cv, f, T14, &n, right - w, ROW + 10.0, t.soft);
                    right -= w + 12.0;
                }
                draw_words(cv, f, t, title, line, signed(s), right);
                draw_steps(cv, f, t, steps, BAR.h + 2.0, now);
            }
            What::Ask { title, no, yes, .. } | What::Try { title, no, yes } => {
                let a = asked(f, s);
                let mut y = CARD_TOP;
                if a.sign {
                    sign(cv, f, t, if s.sign.is_empty() { "ring:hand" } else { &s.sign }, title, (CAMERA_X, CARD_TOP + IN_ASK / 2.0 - 2.0, IN_ASK), times, 1.0);
                    y += ASK_SIGN;
                }
                for l in &a.title {
                    f.label_mid(cv, T17, l, LEFT, RIGHT, y, WHITE);
                    y += 22.0;
                }
                y += 2.0;
                for l in &a.line {
                    f.label_mid(cv, T14, l, LEFT, RIGHT, y, t.soft);
                    y += 20.0;
                }
                draw_answers(cv, f, t, &at, [no, yes], &tone);
            }
            What::Timer { end_ms, .. } => {
                large(cv, f, THIN34, &clock_of(left_of(*end_ms)), BARE_X, ROW + 1.0, WHITE);
                draw_key(cv, f, t, at[0], "Stop", false, tone(0));
            }
            What::Music { title, line, playing } => {
                sign(cv, f, t, if s.sign.is_empty() { "app:music" } else { &s.sign }, title, (LEFT + IN + 20.0, ROW + 20.0, IN_BAR), times, 1.0);
                draw_words(cv, f, t, title, line, true, ends(0));
                draw_key(cv, f, t, at[0], if *playing { "pause" } else { "play" }, true, tone(0));
                draw_key(cv, f, t, at[1], "next", false, tone(1));
            }
        },
    }
}
/// The steps of a work: done ones with a check, the one it is at with dots, the others pale.
fn draw_steps(cv: &mut Canvas, f: &Typography, t: &Tones, steps: &[(String, Step)], top: f32, now: f64) {
    for (i, (word, step)) in steps.iter().enumerate() {
        let y = top + STEP * i as f32;
        let (cx, cy) = (LEFT + IN + 20.0, y + STEP / 2.0);
        let ink = match step {
            Step::Done => {
                signs::draw(cv, "check", cx - 8.0, cy - 8.0, 16.0, 1.6, t.soft, 1.0);
                t.soft
            }
            Step::Now => {
                dots(cv, cx - 10.0, cy, now);
                WHITE
            }
            Step::Next => dark::HINT,
        };
        words(cv, f, T14, word, WORDS_X, cy - 10.0, RIGHT - IN - WORDS_X, ink);
    }
}
fn lower(line: &str) -> String {
    let mut c = line.chars();
    c.next().map_or(String::new(), |a| a.to_lowercase().collect::<String>() + c.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A check is drawn to its end whoever asked for it: said with it, or by its name (Home's "Done").
    #[test]
    fn a_check_is_drawn_to_its_end() {
        let ends = CHECK_AT + f64::from(KEPT_COMES);
        for s in [Say::word("Installed", With::Check), Say::word("Done", With::Nothing).sign("check")] {
            for stands in [Stands::Said(s.clone()), Stands::Small(s.clone())] {
                assert!(check_comes(&stands, 0.0) && check_comes(&stands, ends) && !check_comes(&stands, ends + 0.05));
            }
        }
        assert!(!check_comes(&Stands::Said(Say::word("Listening", With::Voice).opens("/apps/agent")), 0.1));
    }

    /// Whatever is said, the camera is in the middle of it, nothing stands nearer to it than it may, and no word has its sign on its own side.
    #[test]
    fn a_word_stands_left_and_its_sign_right() {
        let f = Typography::load();
        let agent = |s: Say| s.opens("/apps/agent");
        let all = [
            (agent(Say::word("Listening", With::Voice)), "Listening", End::Ring("ring:listen".into())),
            (agent(Say::word("Thinking", With::Dots)), "Thinking", End::Ring("ring:think".into())),
            (agent(Say::word("Working", With::Share(64))), "64%", End::Ring("ring:build".into())),
            (agent(Say::word("Looking", With::Eye)), "Looking", End::Ring("ring:think".into())),
            (Say::note("Tide Table", "").share(64, "Building").sign("made"), "Building", End::Ring("made".into())),
            (agent(Say::word("Building", With::Share(64)).sign("made:phone")), "Building", End::Ring("made:phone".into())),
            (Say::note("Tide Table", "").share(64, "Copying").sign("made:copy"), "64%", End::Ring("made:copy".into())),
            (Say::note("Tide Table", "").share(64, "Tide Table").sign("app:tide"), "Tide Table", End::Figure("64%".into())),
            (Say::word("Copied", With::Check).sign("copy"), "Copied", End::Sign("copy".into())),
            (Say::word("Installed", With::Check), "Installed", End::Sign("check".into())),
            (Say::word("Delivered", With::Nothing).sign("app:meld"), "Delivered", End::Sign("app:meld".into())),
            (Say::tries("At your thumb", "thumb"), "At your thumb", End::Key("Keep".into())),
            (Say::music("Tin roof", "Mara", true), "", End::Bars),
            (Say::timer(161), "", End::Figure(String::new())),
            (plugged(62), "", End::Figure("62%".into())),
        ];
        for (s, word, end) in &all {
            let b = bead(&f, s, false);
            let shape = shape(&Stands::Small(s.clone()), &f);
            assert_eq!((shape.x, shape.w), (CAMERA_X, b.left), "{s:?}");
            assert!(b.holds.word == *word && (b.holds.end == *end || matches!((&b.holds.end, &s.what), (End::Figure(_), What::Timer { .. }))), "{s:?}: {:?}", b.holds);
            assert!(b.holds.sign.is_empty() != b.holds.word.is_empty(), "{s:?}: a sign stands left only where there is no word");
            let (l, r) = (CAMERA_X - b.left, CAMERA_X + b.right);
            assert_eq!(b.left, b.right, "{s:?}: as wide on both sides");
            // each in the middle of its half, with at least as much air as the word has
            let mid = |x: f32, w: f32, from: f32, to: f32| (x + w / 2.0 - (from + to) / 2.0).abs() < 0.3 && x - from >= AIR_IN - 0.3 && to - x - w >= AIR_IN - 0.3;
            if let Some(x) = b.sign {
                assert!(mid(x + AIR, SIGN - 2.0 * AIR, l, CAMERA_X - CAMERA), "{s:?}: its sign stands in the middle of the left half");
            }
            assert!(b.word.1 == 0.0 || mid(b.word.0, b.word.1, l, CAMERA_X - CAMERA), "{s:?}: its word stands in the middle of the left half: {:?} in {l}", b.word);
            let wide = end.width(&f).max(b.holds.end.width(&f)).ceil();
            assert!(wide == 0.0 || mid(b.end, wide, CAMERA_X + CAMERA, r), "{s:?}: what ends it stands in the middle of the right half");
        }
        // her ring stands where its half has its middle, whichever it is; and the flower too, on one line with the word
        let rings: Vec<_> = [&all[0].0, &all[4].0].map(|s| her(&Stands::Small(s.clone()), &f, false).unwrap()).to_vec();
        assert!(matches!(rings[0].0, her::Sign::Ring(ring::Mode::Listen)) && rings[1].0 == her::Sign::Made(fp::made::What::App));
        for (s, (_, x)) in [&all[0].0, &all[4].0].into_iter().zip(&rings) {
            let right = CAMERA_X + bead(&f, s, false).right;
            assert!((x - (CAMERA_X + CAMERA + right) / 2.0).abs() < 0.3, "{x} of {right}");
        }
    }

    /// What is tried is asked as everything is: its name in the question, and two keys in the black with the same room on three sides, 8 apart. Beside the camera Keep is a key, and all of that side is its for a finger.
    #[test]
    fn something_tried_is_a_question_with_two_keys() {
        let f = Typography::load();
        let s = Say::tries("Slim", "pill");
        let (small, open) = (Stands::Small(s.clone()), Stands::Said(s.clone()));
        assert!(is_bead(&small) && !is_bead(&open) && keys(&small, &f).is_empty());
        assert_eq!((asked(&f, &s).title, asked(&f, &s).sign), (vec!["Keep Slim?".to_string()], false));
        let (shape, k) = (shape(&open, &f), keys(&open, &f));
        assert_eq!(k.len(), 2);
        let (l, r) = (shape.x - shape.w, shape.x + shape.w);
        assert!((k[0].0 - l - KEYS_IN).abs() < 0.01 && (r - k[1].0 - k[1].2 - KEYS_IN).abs() < 0.01 && (shape.h - k[0].1 - k[0].3 - KEYS_IN).abs() < 0.01);
        assert!(k[0].1 >= BEAD + 12.0 && (k[1].0 - k[0].0 - k[0].2 - APART).abs() < 0.01);
        // (its corner is the card's less the room round it, and a finger finds it as wide as it needs)
        assert!((shape.r / SQ - KEYS_IN - KEYS / 2.0).abs() < 0.01 && KEYS >= 52.0 && KEY + 2.0 * 8.0 >= 52.0);
        let c = Card::still(small);
        let b = bead(&f, &s, false);
        assert_eq!([b.end - 8.0, b.end + 26.0, CAMERA_X - 40.0, CAMERA_X].map(|x| hit(&c, &f, x, 20.0)), [Some(Hit::Key(1)), Some(Hit::Key(1)), None, None]);
        assert!(CAMERA_X + b.right + 12.0 - (CAMERA_X + REST.w + 4.0) >= 48.0, "wide enough for a finger");
    }

    /// Two at once: the bead reaches only as far as it needs to on each side, the drop hangs 15 beside it, and all of it is on the glass.
    #[test]
    fn two_at_once_stand_beside_each_other() {
        let f = Typography::load();
        for s in [Say::word("Working", With::Share(64)).opens("/apps/agent"), Say::word("Thinking", With::Dots).opens("/apps/agent"), Say::timer(161), Say::note("Tide Table", "").share(64, "Tide Table").sign("ring:build"), Say::music("Tin roof", "Side A", true)] {
            let (shape, drop) = shape_of_two(&f, &s);
            let b = bead(&f, &s, true);
            assert!((drop - DROP - shape.x - shape.w - BESIDE).abs() < 0.01, "{s:?}");
            assert!(shape.x - shape.w > 24.0 && drop + DROP < 340.0, "{s:?}: from {} to {}", shape.x - shape.w, drop + DROP);
            assert!(b.end >= CAMERA_X + CAMERA + AIR_IN - 0.5 && (b.word.1 == 0.0 || b.word.0 + b.word.1 <= CAMERA_X - CAMERA - AIR_IN + 0.5), "{s:?}: the camera is free");
            assert!((shape.x - shape.w - (CAMERA_X - b.left)).abs() < 0.01 && b.left <= bead(&f, &s, false).left + 0.01);
        }
    }

    #[test]
    fn beside_the_camera_stand_whole_words() {
        let f = Typography::load();
        let said = |s: Say| bead_text(&f, &s);
        assert_eq!(said(Say::taps("Tapping Obskura", 270, 460)), "Tapping");
        assert_eq!(said(Say::looks("Looking")), "Looking");
        assert_eq!(said(Say::note("Tide Table is ready", "").sign("ring")), "Tide Table is");
        let cut = said(Say::note("My extraordinarily long name", ""));
        assert!(cut.starts_with("My extra") && cut.ends_with('\u{2026}'), "{cut}");
    }
}
