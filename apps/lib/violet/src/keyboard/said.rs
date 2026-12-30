//! One word over the keys, letter by letter. Not the word changes but its letters: those that are the same from its beginning on stay as they are and glide along as it gets longer or shorter (it is centred); new ones come one after the other
//! from left to right; those that are no more get pale, the last one first; and its closing quotation mark goes with its end. Whoever types on finds everything where it is: nothing begins anew, and nothing is waited for. (28 December 2026, the
//! owner: "on the iOS keyboard it changes as you type smoothly, here it jumps from word to word". Measured on the iPhone, picture by picture.)
//!
//! Each letter is a picture of its own, made exactly where the whole line has it, and carried from there (faceplate/carried.rs). So the last picture of a change is the line as it is written at rest, to the pixel.
use crate::faceplate::{self as fp, carried::Mask, spring::{smoothstep, spring, Motion}, tokens::Spring, Style, Typography, SCALE};
use crate::{Canvas, Color};
use std::ops::Range;
use std::time::{Duration, Instant};

/// (s) A letter comes in this, from so much of its size; one after the other, but a long word no slower than that all of them begin within the last one.
const COMES: f32 = 0.20;
const SMALL: f32 = 0.75;
const AFTER: f32 = 0.030;
const ALL: f32 = 0.24;
/// One goes in this, and the first of them begins so much after the last.
const GOES: f32 = 0.09;
const LAST_FIRST: f32 = 0.06;
/// Where letters go, others begin once they are almost gone: after this if it is another word altogether, or the two would lie over each other; soon, if only its end is another and somebody types on. Whoever types on meanwhile does not wait
/// anew: what comes then takes the turn of what had not begun yet.
const WAITS: f32 = 0.12;
const HURRIES: f32 = 0.035;
/// A word that is taken goes up as one (`takes`), so far (points) and in this; and what comes in its place waits for it so long.
const RISES: f32 = 17.0;
const UP: f32 = 0.26;
const AFTER_IT: f32 = 0.16;
/// The word goes to its new place, its closing mark to its end (that is as fast as letters are typed, or it would lie on the last one all the time), and its ink to its new strength.
const GLIDES: Spring = spring(0.30, 1.0);
const CLOSES: Spring = spring(0.12, 1.0);
const INKS: Spring = spring(0.24, 1.0);

/// The closing mark has made way for a letter once it is past so much of that one's width: what is left of its way it goes while that is still pale. And of one that goes so much may still be seen.
const CLEAR: f32 = 0.6;
const STILL: f32 = 0.1;

struct Letter {
    mask: Mask,
    /// Its middle, and the line it stands on (device pixels).
    about: [f32; 2],
    came: Instant,
}
struct Gone {
    mask: Mask,
    about: [f32; 2],
    by: f32,
    had: f32,
    size: f32,
    ink: f32,
    goes: Instant,
    /// It goes up, with all of its word.
    up: bool,
}
impl Gone {
    fn lasts(&self) -> f32 {
        if self.up { UP } else { GOES }
    }
}
/// What it says.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct What {
    /// With its quotation marks, which are its first and its last letter then.
    pub text: String,
    pub quoted: bool,
    pub style: Style,
    /// Its middle, and the top of its line (points).
    pub middle: f32,
    pub top: f32,
    /// How much of the ink it has.
    pub ink: f32,
}
#[derive(Default)]
pub(super) struct Said {
    what: Option<What>,
    left: i32,
    letters: Vec<Letter>,
    gone: Vec<Gone>,
    /// How far it is from its place, and its closing mark from that (device pixels); its ink.
    shift: Option<Motion>,
    close: Option<Motion>,
    ink: Option<Motion>,
    /// Nothing comes here before that.
    until: Option<Instant>,
}

fn since(at: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(at).as_secs_f32()
}
/// How much of a letter is there, and how large it is, so long after it began.
fn there(t: f32) -> (f32, f32) {
    let k = (t / COMES).clamp(0.0, 1.0);
    (1.0 - (1.0 - k.powf(1.35)).powf(2.2), SMALL + (1.0 - SMALL) * (1.0 - (1.0 - k).powi(3)))
}

impl Said {
    /// It says this from now on. `still`: at once; `fast`: somebody types on.
    pub fn says(&mut self, f: &Typography, what: Option<What>, now: Instant, still: bool, fast: bool) {
        if self.what == what {
            return;
        }
        let was = std::mem::replace(&mut self.what, what);
        let old = std::mem::take(&mut self.letters);
        let Some(what) = self.what.clone() else {
            let by = self.shift.as_ref().map_or(0.0, |m| m.value);
            return if still { self.gone.clear() } else { self.leave(old.into_iter().map(|l| (l, by)).collect(), now) };
        };
        let ink = self.ink.get_or_insert_with(|| Motion::at(what.ink));
        if still || was.is_none() && self.gone.is_empty() { ink.set(what.ink) } else { ink.aim(what.ink) }
        let (letters, wide) = (what.text.chars().count(), f.width(what.style, &what.text));
        let left = fp::px(fp::snap(what.middle - wide / 2.0));
        // which of its letters stood there: those of the word itself are counted from its beginning, whatever is round it
        let marks = usize::from(what.quoted);
        // (where a long word leaves room for two only, the letters go along to the new place)
        let stays = |w: &What| w.style == what.style && w.top == what.top;
        let same = was.as_ref().filter(|w| !still && stays(w)).map_or(0, |w| {
            let core = |w: &What| { let all: Vec<char> = w.text.chars().collect(); let m = usize::from(w.quoted); all[m..all.len() - m].to_vec() };
            core(w).iter().zip(core(&what)).take_while(|(a, b)| **a == *b).count()
        });
        let (old_marks, old_left) = (was.as_ref().map_or(0, |w| usize::from(w.quoted)), self.left);
        let of = |i: usize, n: usize, m: usize| if m == 1 && i == 0 { Is::Opens } else if m == 1 && i + 1 == n { Is::Closes } else { Is::Letter(i - m) };
        let n_old = old.len();
        let mut old: Vec<Option<Letter>> = old.into_iter().map(Some).collect();
        let keeps_marks = same > 0 && marks == 1 && old_marks == 1;
        // where a letter is, to where it has to: all of them by as much, for the word is one
        let at = |text: &str, i: usize| { let mut x = 0.0; let mut k = 0; f.steps(what.style, text, |_, to| { if k < i { x = to } k += 1 }); x * SCALE };
        let first_old = was.as_ref().map_or(0.0, |w| old_left as f32 + at(&w.text, old_marks));
        let first_new = left as f32 + at(&what.text, marks);
        let shift = self.shift.get_or_insert_with(|| Motion::at(0.0));
        let before = shift.value;
        if same > 0 {
            shift.value += first_old - first_new;
            shift.aim(0.0);
        } else {
            shift.set(0.0);
        }
        let close = self.close.get_or_insert_with(|| Motion::at(0.0));
        let close_before = close.value;
        if keeps_marks {
            let end = |w: &What, left: i32| left as f32 + at(&w.text, w.text.chars().count() - 1);
            close.value += (end(was.as_ref().expect("it stood there"), old_left) - first_old) - (end(&what, left) - first_new);
            close.aim(0.0);
        } else {
            close.set(0.0);
        }
        self.left = left;
        let mut leaves = Vec::new();
        let mut kept: Vec<Option<Instant>> = vec![None; letters];
        for (i, slot) in old.iter_mut().enumerate() {
            let to = match of(i, n_old, old_marks) {
                Is::Letter(k) if k < same => Some(k + marks),
                Is::Opens if keeps_marks => Some(0),
                Is::Closes if keeps_marks => Some(letters - 1),
                _ => None,
            };
            let letter = slot.take().expect("each once");
            match to {
                Some(to) => kept[to] = Some(letter.came),
                None => leaves.push((letter, before + if old_marks == 1 && i + 1 == n_old { close_before } else { 0.0 })),
            }
        }
        let waits = if still || leaves.is_empty() && self.gone.is_empty() { 0.0 } else if fast && same > 0 { HURRIES } else { WAITS };
        let turn = leaves.iter().map(|l| l.0.came).filter(|at| *at > now).min();
        if still { self.gone.clear() } else { self.leave(leaves, now) }
        // (one that has not begun yet waits no longer than the ones after it do)
        let fresh = kept.iter().filter(|k| k.is_none()).count();
        let each = AFTER.min(ALL / fresh.max(2) as f32);
        let until = self.until.take().filter(|_| !still);
        let mut next = kept.iter().flatten().filter(|at| **at > now).max().map_or_else(|| { let at = now + Duration::from_secs_f32(waits); let at = turn.map_or(at, |t| t.min(at)); until.map_or(at, |u| u.max(at)) }, |last| *last + Duration::from_secs_f32(each));
        self.letters = (0..letters).map(|i| {
            let came = kept[i].unwrap_or_else(|| {
                let at = if still { now.checked_sub(Duration::from_secs(1)).unwrap_or(now) } else { next };
                next += Duration::from_secs_f32(each);
                at
            });
            Letter { came, ..letter(f, &what, left, i..i + 1) }
        }).collect();
    }
    /// Its word is written: it goes up to the text as one, and out, and what is said here next waits for that. (Only where the likely word lies in the keyboard's liquid, liquid.rs.)
    pub fn takes(&mut self, now: Instant) {
        let Some(what) = self.what.take() else { return };
        let value = |m: &Option<Motion>| m.as_ref().map_or(0.0, |m| m.value);
        let (shift, close, n) = (value(&self.shift), value(&self.close), self.letters.len());
        for (i, l) in std::mem::take(&mut self.letters).into_iter().enumerate() {
            let (had, size) = there(since(l.came, now));
            if had > 0.01 && l.came < now {
                let by = shift + if what.quoted && i + 1 == n { close } else { 0.0 };
                self.gone.push(Gone { mask: l.mask, about: l.about, by, had, size, ink: 1.0, goes: now, up: true });
            }
        }
        self.waits(now);
    }
    /// What is said here next waits for a word that goes up over it.
    pub fn waits(&mut self, now: Instant) {
        self.until = Some(now + Duration::from_secs_f32(AFTER_IT));
    }
    /// Its middle and half as wide as it is, as it will stand here (points).
    pub fn stands(&self, f: &Typography) -> Option<(f32, f32)> {
        self.what.as_ref().map(|w| (w.middle, f.width(w.style, &w.text) / 2.0))
    }
    /// They get pale where they are, the last one first.
    fn leave(&mut self, all: Vec<(Letter, f32)>, now: Instant) {
        let (n, ink) = (all.len(), self.ink.as_ref().map_or(1.0, |m| m.value));
        for (i, (l, by)) in all.into_iter().enumerate() {
            let (had, size) = there(since(l.came, now));
            if had > 0.01 && l.came < now {
                let goes = now + Duration::from_secs_f32(LAST_FIRST * (n - 1 - i) as f32 / n.max(2) as f32);
                self.gone.push(Gone { mask: l.mask, about: l.about, by, had, size, ink, goes, up: false });
            }
        }
    }
    /// True: it is another picture now.
    pub fn step(&mut self, now: Instant, dt: f32) -> bool {
        let moves = self.moves(now, dt);
        for (m, how, fine) in [(&mut self.shift, &GLIDES, 0.05), (&mut self.close, &CLOSES, 0.05), (&mut self.ink, &INKS, 0.005)] {
            if let Some(m) = m {
                m.step(dt, how, fine);
            }
        }
        self.gone.retain(|g| since(g.goes, now) < g.lasts() || g.goes > now);
        self.keeps_clear(now, dt);
        moves
    }
    /// A letter begins only where there is room: not while the closing mark still stands on its place (one types on, and it has yet to make way), nor on one that goes and is still to be read. Those after it wait with it.
    /// (Until 28 December they came under each other.)
    fn keeps_clear(&mut self, now: Instant, dt: f32) {
        let value = |m: &Option<Motion>| m.as_ref().map_or(0.0, |m| m.value);
        let (shift, close, n) = (value(&self.shift), value(&self.close), self.letters.len());
        let quoted = self.what.as_ref().is_some_and(|w| w.quoted);
        // (the room of a letter has two points more at each side)
        let side = |r: crate::Rect, by: f32| [r.x0 as f32 + 2.0 * SCALE + by, r.x1 as f32 - 2.0 * SCALE + by];
        let mark = self.letters.last().filter(|_| quoted).map(|l| side(l.mask.room(), shift + close)[0]);
        let mut later = None;
        for (i, l) in self.letters.iter_mut().enumerate() {
            // (one that has just begun is not seen yet)
            if since(l.came, now) > dt * 1.2 {
                continue;
            }
            let [a, b] = side(l.mask.room(), shift);
            let marked = mark.is_some_and(|m| i + 1 < n && m < a + (b - a) * CLEAR);
            let taken = || self.gone.iter().any(|g| {
                let [c, d] = side(g.mask.room(), g.by);
                !g.up && b.min(d) - a.max(c) > SCALE && g.had * (1.0 - smoothstep(0.0, GOES, since(g.goes, now))) > STILL
            });
            if later.is_none() && l.came <= now + Duration::from_secs_f32(dt) && (marked || taken()) {
                later = Some(now + Duration::from_secs_f32(dt) - l.came.min(now));
            }
            if let Some(by) = later {
                l.came += by;
            }
        }
    }
    /// Something of it is on its way, or was one picture (`dt` seconds) ago.
    pub fn moves(&self, now: Instant, dt: f32) -> bool {
        !self.gone.is_empty() || [&self.shift, &self.close, &self.ink].into_iter().flatten().any(|m| m.moving()) || self.letters.iter().any(|l| since(l.came, now) < COMES + dt)
    }
    /// Two of them could be read at one place: the closing mark on a letter, or one that comes on one that goes.
    #[cfg(test)]
    pub fn over_each_other(&self, now: Instant) -> bool {
        let value = |m: &Option<Motion>| m.as_ref().map_or(0.0, |m| m.value);
        let (shift, close, n) = (value(&self.shift), value(&self.close), self.letters.len());
        let side = |r: crate::Rect, by: f32| (r.x0 as f32 + 2.0 * SCALE + by, r.x1 as f32 - 2.0 * SCALE + by);
        let quoted = self.what.as_ref().is_some_and(|w| w.quoted);
        let all: Vec<_> = self.letters.iter().enumerate().filter(|(_, l)| l.came <= now).map(|(i, l)| (side(l.mask.room(), shift + if quoted && i + 1 == n { close } else { 0.0 }), there(since(l.came, now)).0)).collect();
        let goes: Vec<_> = self.gone.iter().filter(|g| !g.up).map(|g| (side(g.mask.room(), g.by), g.had * (1.0 - smoothstep(0.0, GOES, since(g.goes, now))))).collect();
        // (a mark has air on both sides of it: two rooms may share a little of the narrower one)
        let hit = |a: &((f32, f32), f32), b: &((f32, f32), f32)| a.0 .1.min(b.0 .1) - a.0 .0.max(b.0 .0) > 0.45 * (a.0 .1 - a.0 .0).min(b.0 .1 - b.0 .0) && a.1.min(b.1) > 0.2;
        all.iter().enumerate().any(|(i, a)| all[i + 1..].iter().chain(&goes).any(|b| hit(a, b)))
    }
    /// It, in `ink` on `tone`, or in so much of that ink as `k` says; `gone` of it is not to be seen.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, c: &mut Canvas, f: &Typography, now: Instant, down: f32, (tone, ink): (Color, Color), k: Option<f32>, gone: f32) {
        let of = |k: f32| crate::mix(tone, ink, k * (1.0 - gone)) | 0xFF00_0000;
        for g in &self.gone {
            if g.up {
                let q = (since(g.goes, now) / UP).clamp(0.0, 1.0);
                let (v, rises) = ((q * 1.12).min(1.0), RISES * (1.0 - (1.0 - q.powf(1.6)).powf(2.4)));
                g.mask.lay_sized(c, g.about, g.size, [g.by, (down - rises) * SCALE], g.had * (1.0 - v * v * v * (v * (v * 6.0 - 15.0) + 10.0)), of(g.ink));
                continue;
            }
            let seen = g.had * (1.0 - smoothstep(0.0, GOES, since(g.goes, now)));
            g.mask.lay_sized(c, g.about, g.size, [g.by, down * SCALE], seen, of(k.unwrap_or(g.ink)));
        }
        let Some(what) = &self.what else { return };
        let value = |m: &Option<Motion>| m.as_ref().map_or(0.0, |m| m.value);
        let (shift, close, ink) = (value(&self.shift), value(&self.close), of(k.unwrap_or(value(&self.ink))));
        if shift == 0.0 && close == 0.0 && self.letters.iter().all(|l| since(l.came, now) >= COMES) {
            // (at rest it is a line like every other)
            return f.label(c, what.style, &what.text, self.left as f32 / SCALE, what.top + down, ink);
        }
        for (i, l) in self.letters.iter().enumerate().filter(|(_, l)| l.came <= now) {
            let ((seen, size), own) = (there(since(l.came, now)), if what.quoted && i + 1 == self.letters.len() { close } else { 0.0 });
            l.mask.lay_sized(c, l.about, size, [shift + own, down * SCALE], seen, ink);
        }
    }
}
enum Is {
    Opens,
    Closes,
    /// Which one of the word itself.
    Letter(usize),
}
/// A letter of it, exactly where the whole line has it.
fn letter(f: &Typography, what: &What, left: i32, i: Range<usize>) -> Letter {
    let (mut from, mut to, mut k) = (0.0, 0.0, 0);
    f.steps(what.style, &what.text, |_, end| {
        if k + 1 == i.end { to = end } else if k < i.start { from = end }
        k += 1;
    });
    let x = left as f32 / SCALE;
    let room = fp::bounds(x + from - 2.0, what.top - 1.0, to - from + 4.0, what.style.line + 2.0);
    let mask = Mask::of(room, |cv, dx, dy| f.label_part(cv, what.style, &what.text, i.clone(), x + dx as f32 / SCALE, what.top + dy as f32 / SCALE, 0xFFFF_FFFF));
    // (it grows from the line it stands on)
    Letter { mask, about: [left as f32 + (from + to) / 2.0 * SCALE, (what.top + what.style.line * 0.5 + what.style.size * 0.36) * SCALE], came: Instant::now() }
}
