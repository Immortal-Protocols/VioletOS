//! How it looks (the canvas, version 23, 780 to 783). What is taken lies under a thin film, and at each end of it stands a handle: the caret with a round head. Over it stands its menu, one line of words
//! on black, and over a finger that moves an end a lens. What was copied says so itself: a light runs through it, once.
//!
//! The owner, 27 December, late, of the version before, in which all of this was one liquid and rose out of the words on a neck: "this droplet when you select on the text is too much", "we don't need to
//! overdo it", "instantly is good too, just instant". So everything is at its place from its first picture on and only gets its light there; the menu and the lens are a little smaller at first. Nothing
//! joins them to the words, and one thing at a time answers.
//!
//! All of it is laid over the page as the application has drawn it. The film is a veil one sees through, so the letters stay as they are, and no text is set again for it; smoke and the lens are worked
//! out from the page itself (faceplate/glass.rs). So all of it is right over a picture, too.
use super::{caret::{caret, WIDE}, letter::{letter, Shows}, take::{Menu, Word, HEAD, OFF, OUT}, Take, Text};
use crate::{
    canvas::{blend_slice_w, mix_toward, mix_w},
    dusk,
    faceplate::{self as fp, carried::Mask, dark, glass::{self, At, Under}, glint, loupe::{self, Loupe}, spring::Motion, Typography, SCALE},
    Canvas, Color, Rect,
};
use std::cell::RefCell;

/// What the page is made of, where the text stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ground {
    #[default]
    Light,
    /// Hers, and every page in the dark.
    Dark,
}
struct Tones {
    /// The film, thin enough to be seen through: so much (256ths) of black over a light page, of white over a dark one. White is 216 under it and black is 58, ink stays ink, and a picture stays that
    /// picture.
    film: (Color, u32),
    /// The handles, and the caret.
    ink: Color,
}
const LIGHT: Tones = Tones { film: (0xFF00_0000, 39), ink: 0xFF00_0000 };
const DARK: Tones = Tones { film: (0xFFFF_FFFF, 58), ink: dusk::own(0xFF_FFFF) };
impl Ground {
    fn tones(self) -> &'static Tones {
        if self == Ground::Dark { &DARK } else { &LIGHT }
    }
    /// What the caret is drawn in here, and the handles at the ends of what is taken: the ink, all of it. It is there or it is away, never grey.
    pub fn caret(self) -> Color {
        self.tones().ink
    }
}
/// The caret at the letter another one that a finger leads would fall to: so much of it, and from so far beside that on (points).
const PALE: (f32, f32) = (0.28, 2.5);
/// White as it is: a look that is worn by day has a white of its own, and that is its page's.
const WHITE: Color = dusk::own(0xFF_FFFF);

/// The light that runs through what was copied: so far it reaches to either side of its middle (a share of what it runs through, and at least and at most so many points), and so much lighter that gets.
const REACH: (f32, f32, f32) = (0.45, 26.0, 60.0);
const LIT: f32 = 0.33;

/// The magnifier (faceplate/loupe.rs): its middle so far over the middle of the line it stands for, and this far from the sides of the glass. What is under the finger is over it in the glass, no nearer to its side than so.
const OVER: f32 = 68.0;
const SIDES: f32 = 6.0;
const INSIDE: f32 = 12.0;
/// It comes out of the caret as a round drop, so large at first (of all of it) and half there, and is long from here on (of its way).
const DROP: f32 = 0.24;
const LONG: f32 = 0.30;
/// A fast finger draws it out: by so much along its way and so much less high.
const DRAWN: (f32, f32) = (0.23, 0.17);
/// A letter instead of it (letter.rs; whoever has that from the OS Store): so large, its foot so far over the line, and in it everything is `LARGE` times as large.
const LENS: (f32, f32) = (128.0, 48.0);
const OVER_LETTER: f32 = 15.0;
const LARGE: f32 = 1.25;
/// Over it the clock stands. A field at the very top of the glass has it lower for that, nearer to the line, and the letter not as high.
const CLOCK: f32 = 20.0;
const NEAR: f32 = 2.0;
const LEAST: f32 = 30.0;
/// The letter comes out of the place it stands for, so large at first and nothing enlarged in it, and goes back into that; from this share of the way on all of it is there.
const LENS_SMALL: f32 = 0.30;
const LENS_THERE: f32 = 0.35;

/// The menu: how high it is, how far its words stand from its ends and from each other, her ring and how far that is from the end. A word that is pressed has a field, `IN` from the menu's edge.
const HIGH: f32 = 44.0;
const END: f32 = 20.0;
const BETWEEN: f32 = 24.0;
const RING: f32 = 22.0;
const RING_END: f32 = 14.0;
const IN: f32 = 4.0;
/// How far it stands from the line of what is taken, or of the caret: so it lies exactly over the two lines beyond the next one (of 24, as what one reads and writes here has them). The next one can be
/// read, and of none half a letter looks out; and it is 8 to 10 clear of the field round a line. (At 10, and at 20, it cut the letters over it.) And from the sides of the glass.
pub(super) const APART: f32 = 26.0;
const MARGIN: f32 = 8.0;
/// It comes out of so much of its size.
const SMALL: f32 = 0.96;
/// The line between two words (28 December, of 0.12: "make them slightly less faint, just slightly"): so much of white, and so far from the menu's upper and lower edge.
const SEAM: f32 = 0.20;
/// The same on a dark page, where the menu is no longer black.
const SEAM_NIGHT: f32 = 0.27;
const SEAM_IN: f32 = 12.0;
/// The menu itself and the field of a pressed word: black on a light page. On a dark one it is as grey as every key there is, so that one sees it on black and on a field alike (28 December, the owner: "looks very good, but on black
/// background the pills need to have the dark grey, otherwise you won't be able to see them").
const TONES: [Color; 2] = [dark::BLACK, dark::DOWN];
const TONES_NIGHT: [Color; 2] = [dark::KEY, 0xFF3D_3D3D];
/// The field of a pressed word on smoke: so much of white.
const DOWN: f32 = 0.17;

fn mixed(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Where the menu stands. `side`: over what is taken (1), under it (-1), or in the middle of it (0), where there is room for it neither over it nor under it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Place {
    pub x: f32,
    pub y: f32,
    pub side: f32,
    /// Where its text began on the glass then.
    text: (f32, f32),
}
impl Place {
    /// Its text went on, and it goes along.
    pub fn along(&mut self, text: (f32, f32)) {
        (self.x, self.y) = (self.x + text.0 - self.text.0, self.y + text.1 - self.text.1);
        self.text = text;
    }
    /// `to` is another place all at once: neither the one it had on the glass nor the one it had by its text (a keyboard came, and there is no room any more where it stood).
    pub fn leaps(&self, to: &Place) -> bool {
        let (with, by) = (to.text.1 - self.text.1, to.y - self.y);
        self.side != to.side || by < with.min(0.0) - 8.0 || by > with.max(0.0) + 8.0
    }
}

impl Menu {
    pub fn new(f: &Typography, words: &[Word]) -> Menu {
        let (style, last) = (fp::studio::text_style(), words.len().saturating_sub(1));
        let top = (HIGH - style.line) / 2.0;
        let (mut x, mut fields, mut prints) = (IN, Vec::new(), Vec::new());
        for (n, &word) in words.iter().enumerate() {
            let (says, end) = (word.says(), if word == Word::Violet { RING_END } else { END } - IN);
            let (before, own) = (if n == 0 { end } else { BETWEEN / 2.0 }, if word == Word::Violet { RING } else { f.width(style, says).ceil() });
            // (each word is drawn once, where it stands in the menu, and that is carried)
            let left = x + before;
            prints.push(Mask::of(fp::bounds(left - 1.0, top, if says.is_empty() { 0.0 } else { own + 2.0 }, style.line), |cv, dx, dy| f.label(cv, style, says, left + dx as f32 / SCALE, top + dy as f32 / SCALE, 0xFFFF_FFFF)));
            let wide = before + own + if n == last { end } else { BETWEEN / 2.0 };
            fields.push((word, x, wide));
            x += wide;
        }
        Menu { words: fields, prints, wide: x + IN, there: Motion::at(0.0), size: SMALL, touch: Default::default(), place: Place::default() }
    }
    /// It is a little larger with every picture in which it comes; one that goes goes as large as it is.
    pub fn grows(&mut self) {
        self.size = mixed(SMALL, 1.0, self.there.value);
    }
    /// What a finger finds there: Some(Some(n)) a word, Some(None) between them; None, it is beside it.
    pub fn at(&self, x: f32, y: f32) -> Option<Option<usize>> {
        let (x, y) = (x - self.place.x, y - self.place.y);
        let inside = x >= -4.0 && x < self.wide + 4.0 && y >= -6.0 && y < HIGH + 6.0;
        inside.then(|| self.words.iter().position(|w| x >= w.1 && x < w.1 + w.2))
    }
    /// The middle of the word `n` on the glass.
    pub fn middle(&self, n: usize) -> (f32, f32) {
        let w = &self.words[n];
        (self.place.x + w.1 + w.2 / 2.0, self.place.y + HIGH / 2.0)
    }
    /// What stays where it is as it comes: the middle of the edge that is next to the words (from its own corner).
    fn about(&self) -> [f32; 2] {
        [self.wide / 2.0, HIGH * (self.place.side + 1.0) / 2.0]
    }
    /// A part of it (left, top, right, bottom, from its own corner) on the glass, `size` times as large (device pixels).
    fn on_glass(&self, part: [f32; 4], size: f32) -> At {
        let (about, place) = (self.about(), [self.place.x, self.place.y]);
        std::array::from_fn(|n| (place[n % 2] + about[n % 2] + (part[n] - about[n % 2]) * size) * SCALE)
    }
    /// All of it as it is now, and as it is once it rests.
    pub fn stands(&self) -> At {
        self.on_glass([0.0, 0.0, self.wide, HIGH], self.size)
    }
    fn rests(&self) -> At {
        self.on_glass([0.0, 0.0, self.wide, HIGH], 1.0)
    }
    fn covers(&self) -> Rect {
        glass::covers(self.stands())
    }
    /// It as it is now: one thing, words and ground alike. `night`: its page is dark.
    fn draw(&self, cv: &mut Canvas, under: &mut Under, smoky: bool, night: bool) {
        let at = self.stands();
        // (28 December, the owner: "why are the copy, cut, select all buttons having a grey border around them, and why are they not black in the first place, and why don't they have very faint separation lines". So there is
        // nothing along its edge, on a dark page either)
        let ([tone, down], seam) = if night { (TONES_NIGHT, SEAM_NIGHT) } else { (TONES, SEAM) };
        as_one(cv, self.covers(), self.there.value, |cv| {
            if smoky { under.smoke(cv, at, if night { &glass::SMOKE_DARK } else { &glass::SMOKE }) } else { glass::body(cv, at, tone, 0.0, 1.0) }
            // (between two words, where the field of the one ends and that of the next begins; one pixel, whatever its size)
            for (n, &(_, left, _)) in self.words.iter().enumerate().skip(1) {
                let pressed = [n - 1, n].iter().map(|n| self.touch.of(n).tone).fold(0.0, f32::max);
                let [x, y0, _, y1] = self.on_glass([left, SEAM_IN, left, HIGH - SEAM_IN], self.size).map(|v| v.round() as i32);
                let w = (seam * (1.0 - pressed.min(1.0)) * 256.0).round() as u32;
                let clip = cv.clip();
                for y in y0.max(clip.y0)..y1.min(clip.y1) {
                    if (clip.x0..clip.x1).contains(&x) {
                        let p = &mut cv.px[y as usize * cv.w + x as usize];
                        *p = mix_w(*p, 0xFFFF_FFFF, w);
                    }
                }
            }
            for (n, (&(word, left, wide), print)) in self.words.iter().zip(&self.prints).enumerate() {
                let how = self.touch.of(&n);
                if how.tone > 0.0 {
                    let (x, y, w, h) = how.rect(left, IN, wide, HIGH - 2.0 * IN);
                    let (tone, seen) = if smoky { (0xFFFF_FFFF, DOWN) } else { (down, 1.0) };
                    glass::body(cv, self.on_glass([x, y, x + w, y + h], self.size), tone, 0.0, how.tone * seen);
                }
                if word == Word::Violet {
                    let [x, y, ..] = self.on_glass([left + wide - RING_END + IN - RING / 2.0, HIGH / 2.0, 0.0, 0.0], self.size);
                    fp::ring::draw(cv, x / SCALE, y / SCALE, RING * self.size * how.scale(wide, HIGH), fp::ring::Mode::Hand, fp::ring::clock(), WHITE);
                } else {
                    let about = self.about().map(|v| v * SCALE);
                    print.lay_sized(cv, about, self.size, [self.place.x * SCALE, self.place.y * SCALE], 1.0, WHITE);
                }
            }
        });
    }
}

thread_local! {
    /// What lay there before, kept from one picture to the next: fresh memory is dear (faceplate/focus.rs).
    static WAS: RefCell<Vec<Color>> = const { RefCell::new(Vec::new()) };
}
/// What `draw` draws within `room` (device pixels) is one thing, and `seen` of it is there: what lies under it shows through its words as much as through its ground. All of its colours are meant as they
/// are said, in the dark too.
fn as_one(cv: &mut Canvas, room: Rect, seen: f32, draw: impl FnOnce(&mut Canvas)) {
    let (room, share, clip) = (room.intersect(cv.clip()), (seen.clamp(0.0, 1.0) * 256.0).round() as u32, cv.clip());
    if room.is_empty() || share == 0 {
        return;
    }
    let (wide, long) = (cv.w, room.width() as usize);
    let row = |y: i32| y as usize * wide + room.x0 as usize..y as usize * wide + room.x1 as usize;
    let mut was = WAS.take();
    was.clear();
    if share < 256 {
        (room.y0..room.y1).for_each(|y| was.extend_from_slice(&cv.px[row(y)]));
    }
    cv.set_clip(room);
    cv.as_it_is(draw);
    cv.set_clip(clip);
    for (y, was) in (room.y0..room.y1).zip(was.chunks_exact(long)) {
        mix_toward(&mut cv.px[row(y)], was, 256 - share);
    }
    WAS.set(was);
}

impl Take {
    /// Where a menu that is `wide` stands for what is taken now, or for the caret.
    pub(super) fn stands(&mut self, f: &Typography, t: &Text, wide: f32) -> Place {
        let line = |n: usize| t.lines.get(n).copied().unwrap_or_default();
        // (as wide as the film, or where the caret is; from the line of the first end to that of the other)
        let ((n, x), [(a, _), (b, _)]) = (self.caret_at(f, t), self.ends_at(f, t));
        let (l, r) = self.want(f, t).iter().map(|&(n, l, r)| (line(n).x + l, line(n).x + r)).reduce(|p, q| (p.0.min(q.0), p.1.max(q.1))).unwrap_or((line(n).x + x, line(n).x + x));
        let (a, b) = if self.any() { (a, b) } else { (n, n) };
        let (top, foot) = (line(a).y.clamp(t.seen[1], t.seen[3]), (line(b).y + t.high()).clamp(t.seen[1], t.seen[3]));
        // over it; under it where there is no room; and in the middle of it where there is none at all
        let (side, y) = if top - APART - HIGH >= self.room.0 {
            (1.0, top - APART - HIGH)
        } else if foot + APART + HIGH <= self.room.1 {
            (-1.0, foot + APART)
        } else {
            (0.0, ((top.max(self.room.0) + foot.min(self.room.1) - HIGH) / 2.0).max(self.room.0))
        };
        let x = ((l + r - wide) / 2.0).clamp(MARGIN, (360.0 - MARGIN - wide).max(MARGIN));
        Place { x: fp::snap(x), y: fp::snap(y), side, text: t.lines.first().map_or((0.0, 0.0), |l| (l.x, l.y)) }
    }

    /// Draw it over the page. `texts` as they stand in this frame (`step` has been called with them).
    pub fn draw(&mut self, cv: &mut Canvas, f: &Typography, texts: &[Text], ground: Ground) {
        self.on_page(cv, f, texts, ground, (f32::MIN, f32::MAX));
        self.over_page(cv, f, texts, ground);
    }
    /// What belongs to the words: the film, the light that runs through what was copied, the caret. A page that goes softly out of sight at its ends (faceplate::edges) lays this over all of its texts
    /// before it gets soft, so it goes with them; and `over_page` in the end, with `Text::seen` as it is `clear`, between these heights. (The two are `draw`. Laid twice the film is lighter than it is.)
    pub fn on_page(&mut self, cv: &mut Canvas, f: &Typography, texts: &[Text], ground: Ground, clear: (f32, f32)) {
        let Some(t) = self.shown(texts) else { return };
        let (tones, clip) = (ground.tones(), cv.clip());
        let [l, top, r, foot] = t.seen;
        let films = self.films(t);
        let light = self.answered().and_then(|k| Light::through(&films, k));
        cv.set_clip(fp::bounds(l, top, r - l, foot - top).intersect(clip));
        shape(cv, &films, tones.film.0, (self.fill.value.clamp(0.0, 1.0) * tones.film.1 as f32).round() as u32, light.as_ref());
        cv.set_clip(clip);
        self.caret.drawn = self.seen();
        let c = &self.caret;
        if let Some(q) = t.lines.get(c.own.line()).filter(|_| c.there.value > 0.02) {
            let (x, there) = (q.x + c.own.x(), c.there.value.clamp(0.0, 1.0));
            if self.free.on {
                // it is with the finger; and at the letter it would fall to a pale one stands, as soon as there is room for the two beside each other
                let (fx, fy) = (self.free.x.value, self.free.y.value);
                let apart = (((fx - x).abs().max((fy - q.y).abs()) - PALE.1) / PALE.1).clamp(0.0, 1.0);
                caret(cv, f, t.style, x, q.y, tones.ink, PALE.0 * apart * there);
                caret(cv, f, t.style, fx, fy, tones.ink, there);
            } else {
                caret(cv, f, t.style, x, q.y, tones.ink, c.drawn * there);
            }
        }
        // (an end that is not clear any more goes with its line. Of the others a lens shows where they stand in its own line, not the heads that are over it and under it)
        let (seen, lens, line) = (self.fill.value.clamp(0.0, 1.0), self.letter.there.value > 0.0, t.lines.first().map_or(0.0, |l| l.y) + self.letter.y.value);
        self.handles(t, |x, y, head| if y + t.high() <= clear.0 - 6.0 || y >= clear.1 + 6.0 {
            handle(cv, stem(t, x, y), head * SCALE, head < y, tones.ink, seen);
        } else if lens && (y - line).abs() < t.high() / 2.0 {
            cv.fill(stem(t, x, y), tones.ink);
        });
    }
    /// What lies over the page: the handles, the menu that goes and the one that is there, the lens.
    pub fn over_page(&mut self, cv: &mut Canvas, f: &Typography, texts: &[Text], ground: Ground) {
        let Some(t) = self.shown(texts) else { return self.under.gone() };
        // (a page that scrolls takes the menu along in the same frame)
        self.places(f, t, self.moment());
        // (what one sees through needs the page as it is now, and the same part of it in every picture)
        let (lens, smoky) = (self.lens(t), fp::look().is("textmenu", "smoke"));
        // (`fp.lens`, from the OS Store: a letter over the finger, which is no glass)
        let plain = fp::look().is("lens", "letter");
        let looks = self.gone.iter().chain(&self.menu).filter(|_| smoky).map(|m| glass::looks(m.rests())).chain(lens.filter(|_| !plain).map(|l| l.0.looks()));
        match looks.reduce(|a, b| a.union(b)) {
            Some(r) => self.under.keep(cv, r),
            None => self.under.gone(),
        }
        let (seen, ink) = (self.fill.value.clamp(0.0, 1.0), ground.tones().ink);
        self.handles(t, |x, y, head| handle(cv, stem(t, x, y), head * SCALE, head < y, ink, seen));
        // (a page of a look's own colour is as light as that)
        let night = self.page.map_or(ground == Ground::Dark, |c| c >> 8 & 255 < 110);
        for menu in self.gone.iter().chain(&self.menu) {
            menu.draw(cv, &mut self.under, smoky, night);
        }
        if let Some((lens, seen)) = lens {
            as_one(cv, glass::covers(lens.at), seen, |cv| if plain { letter(cv, f, t, &self.in_letter(), lens.at, lens.times, night) } else { lens.draw(cv, &self.under, night) });
        }
    }
    /// Something of it lies on the page: it is taken, or still goes.
    pub fn on_words(&self) -> bool {
        self.fill.value > 0.0
    }
    /// The ends of what is taken that can be seen: where each stands, and how high the middle of its head is.
    fn handles(&self, t: &Text, mut draw: impl FnMut(f32, f32, f32)) {
        for (n, _) in self.ends.iter().enumerate().filter(|e| e.1.seen && self.fill.value > 0.0) {
            let (x, y) = self.end_on(t, n, t.lines.first().map_or(0.0, |l| l.y));
            if y + t.high() > t.seen[1] - 6.0 && y < t.seen[3] + 6.0 {
                draw(x, y, if n == 0 { y - OFF } else { y + t.high() + OFF });
            }
        }
    }

    /// The lines of the film as they are now.
    fn films(&self, t: &Text) -> Vec<Band> {
        self.rows.iter().filter_map(|r| {
            let q = t.lines.get(r.line)?;
            Some(Band { l: (q.x + r.l.value) * SCALE, r: (q.x + r.r.value) * SCALE, top: (q.y * SCALE).round(), foot: ((q.y + t.high()) * SCALE).round() })
        }).collect()
    }

    /// The same as a letter: what of that line is taken, and the ends of it, or the caret, that stand there.
    fn in_letter(&self) -> Shows {
        let n = self.letter.line;
        let of = |r: &super::take::Row| (r.l.value, r.r.value);
        let (first, last) = (self.rows.iter().map(|r| r.line).min(), self.rows.iter().map(|r| r.line).max());
        let taken = self.rows.iter().find(|r| r.line == n).map(of).filter(|_| self.fill.value > 0.0);
        let ends = match taken {
            Some((l, r)) => [(first == Some(n)).then_some(l), (last == Some(n)).then_some(r)],
            None => [(self.caret.there.value > 0.0 && self.caret.own.line() == n).then(|| self.caret.own.x()), None],
        };
        Shows { n, at: self.letter.x.value, taken, ends }
    }

    /// The magnifier over the finger, and how much of it is there. What it shows is always the place in the line it stands for.
    pub(super) fn lens(&self, t: &Text) -> Option<(Loupe, f32)> {
        let k = self.letter.there.value.clamp(0.0, 1.0);
        let q = t.lines.get(self.letter.line).filter(|_| k > 0.0)?;
        let (x, top) = (q.x + self.letter.x.value, t.lines[0].y + self.letter.y.value);
        let of = (x, top + t.high() / 2.0);
        if fp::look().is("lens", "letter") {
            return Some(self.letter_box(of, top, k));
        }
        let (w, h) = loupe::SIZE;
        // (it follows the finger by its own weight, and stays on the glass whole)
        let middle = self.letter.glass.value.clamp(SIDES + w / 2.0, 360.0 - SIDES - w / 2.0);
        let over = (of.1 - OVER).max(CLOCK + h / 2.0);
        // it rises as it gets larger: round at first, then long
        let fast = self.letter.fast * k;
        let high = h * mixed(DROP, 1.0, fp::branch::smooth(0.0, 1.0, (k * 1.2).min(1.0)));
        let wide = high * mixed(1.0, w / h, fp::branch::smooth(LONG, 1.0, k));
        let (wide, high) = (wide * (1.0 + DRAWN.0 * fast), high * (1.0 - DRAWN.1 * fast));
        let (mx, my) = (mixed(x, middle, k), mixed(of.1, over, k));
        let within = (wide / 2.0 - INSIDE).max(0.0);
        let on = (x.clamp(mx - within, mx + within), my);
        let at = [mx - wide / 2.0, my - high / 2.0, mx + wide / 2.0, my + high / 2.0].map(|v| v * SCALE);
        // (half there as it leaves the caret; and as it is in that again nothing of it is left)
        let seen = (0.4 + 2.2 * k).min(1.0).min(k / 0.08);
        Some((Loupe { at, on: (on.0 * SCALE, on.1 * SCALE), of: (of.0 * SCALE, of.1 * SCALE), times: mixed(1.0, loupe::TIMES, k) }, seen))
    }
    /// Where the letter stands that somebody has instead of it.
    fn letter_box(&self, of: (f32, f32), top: f32, k: f32) -> (Loupe, f32) {
        let over = OVER_LETTER.min((top - CLOCK - LENS.1).max(NEAR));
        let (size, foot) = (mixed(LENS_SMALL, 1.0, k), top - over);
        let high = LENS.1.min((foot - CLOCK).max(LEAST));
        let (w, h) = (LENS.0 * size, high * size);
        // (at the side of the glass it stands still and looks further: the place that is meant is under the finger all the same)
        let middle = of.0.clamp(SIDES + LENS.0 / 2.0, 360.0 - SIDES - LENS.0 / 2.0);
        let (mx, my) = (mixed(of.0, middle, k), mixed(of.1, foot - high / 2.0, k));
        let at = [mx - w / 2.0, my - h / 2.0, mx + w / 2.0, my + h / 2.0].map(|v| v * SCALE);
        (Loupe { at, on: (mx * SCALE, my * SCALE), of: (of.0 * SCALE, of.1 * SCALE), times: mixed(1.0, LARGE, k) }, (k / LENS_THERE).min(1.0))
    }

    /// Where an end stands on the glass: beside the letters.
    fn end_on(&self, t: &Text, n: usize, first: f32) -> (f32, f32) {
        let e = &self.ends[n];
        // (between two lines it goes from the left edge of the one to that of the other)
        let y = first + e.y.value;
        let left = t.lines.get(t.line_at(y + t.high() / 2.0)).map_or(0.0, |l| l.x);
        (left + e.x.value + if n == 0 { -OUT } else { OUT }, y)
    }

    /// Where on the glass something of it is drawn now (device pixels). An application that draws only what changes draws these again, and
    /// those of the frame before.
    pub fn boxes(&self, texts: &[Text]) -> Vec<Rect> {
        let mut out = Vec::new();
        if let Some(t) = self.shown(texts) {
            let h = t.high();
            let mut all: Option<Rect> = None;
            let mut add = |r: Rect| all = Some(all.map_or(r, |a| a.union(r)));
            if self.fill.value > 0.0 {
                for r in &self.rows {
                    if let Some(q) = t.lines.get(r.line) {
                        add(fp::bounds(q.x + r.l.value.min(r.l.target) - 2.0, q.y - 1.0, r.r.value.max(r.r.target) - r.l.value.min(r.l.target) + 4.0, h + 2.0));
                    }
                }
                let first = t.lines.first().map_or(0.0, |l| l.y);
                for (n, _) in self.ends.iter().enumerate().filter(|e| e.1.seen) {
                    let ((x, y), far) = (self.end_on(t, n, first), OFF + HEAD + 2.0);
                    add(fp::bounds(x - far, y - far, 2.0 * far, h + 2.0 * far));
                }
            }
            if self.caret.there.value > 0.0 {
                if let Some(q) = t.lines.get(self.caret.own.line()) {
                    add(fp::bounds(q.x + self.caret.own.x() - 3.0, q.y - 1.0, 6.0, h + 2.0));
                    if self.free.on {
                        add(fp::bounds(self.free.x.value - 3.0, self.free.y.value - 2.0, 6.0, h + 4.0));
                    }
                }
            }
            out.extend(all);
            out.extend(self.lens(t).map(|l| glass::covers(l.0.at)));
        }
        out.extend(self.gone.iter().chain(&self.menu).map(Menu::covers));
        out
    }
    /// What goes on moving when all else is at rest, and is another now than it was drawn: her ring in the menu, and the caret as it goes
    /// and comes.
    pub fn lives(&self, texts: &[Text]) -> Vec<Rect> {
        self.ring_at().into_iter().chain(self.blinked(texts)).collect()
    }
    /// Where her ring stands in the menu.
    pub(super) fn ring_at(&self) -> Option<Rect> {
        let m = self.menu.as_ref()?;
        let w = m.words.iter().find(|w| w.0 == Word::Violet)?;
        Some(fp::bounds(m.place.x + w.1, m.place.y + 6.0, w.2, HIGH - 12.0))
    }
    /// Where the caret stands, if there is more of it now, or less, than was drawn.
    pub(super) fn blinked(&self, texts: &[Text]) -> Option<Rect> {
        // (at either end of its way it is there whole, or gone whole)
        let (is, was) = (self.seen(), self.caret.drawn);
        let changes = (is - was).abs() > 0.02 || is != was && (is == 0.0 || is == 1.0);
        let t = self.shown(texts).filter(|_| self.caret.there.value > 0.0 && !self.led() && !self.free.on && changes)?;
        let q = t.lines.get(self.caret.own.line())?;
        Some(fp::bounds(q.x + self.caret.own.x() - 3.0, q.y - 1.0, 6.0, t.high() + 2.0))
    }
}

// ---------------------------------------------------------------- shapes (device pixels)

/// A line of the film.
#[derive(Clone, Copy, Debug)]
struct Band {
    l: f32,
    r: f32,
    top: f32,
    foot: f32,
}
/// Lines that lie under each other, each a plain rectangle on whole pixels, no corner of it round: the first of a text as its last, one word as all of it. (The owner, 28 December: "it should not be rounded at the
/// end … that makes no sense that the box is rounded when fully selected".) A line reaches as far as the next one begins, so there is nothing between two of them, and nowhere two films. What it lies on goes `w` of
/// 256 of the way to `tone`. `light`: that runs through it.
fn shape(cv: &mut Canvas, lines: &[Band], tone: Color, w: u32, light: Option<&Light>) {
    if w == 0 {
        return;
    }
    let clip = cv.clip();
    for (n, b) in lines.iter().enumerate() {
        // (where a whole line is left out, that is an empty one, and nothing is taken there)
        let next = lines.get(n + 1).map(|c| c.top).filter(|top| *top > b.top && top - b.foot < b.foot - b.top);
        let (l, r) = (b.l.round() as i32, b.r.round() as i32);
        let (from, to) = (l.max(clip.x0), r.min(clip.x1));
        for y in (b.top as i32).max(clip.y0)..(next.unwrap_or(b.foot) as i32).min(clip.y1) {
            if from < to {
                blend_slice_w(&mut cv.px[y as usize * cv.w..][from as usize..to as usize], tone, w);
            }
            if let Some(light) = light {
                light.on(cv, y, l, r);
            }
        }
    }
}
/// The light on its way through what was copied, by the law of the one that runs through a word (`faceplate::glint`): faint, a soft hill without an edge, from outside to outside. It stands a little aslant.
struct Light {
    /// Where it begins in the first row, and which row that is; how much of white it is, column by column (256ths).
    from: f32,
    top: f32,
    shares: Vec<u32>,
}
impl Light {
    /// `k` of its way.
    fn through(lines: &[Band], k: f32) -> Option<Light> {
        let (first, last) = (lines.first()?, lines.last()?);
        let (l, r) = lines.iter().fold((f32::MAX, f32::MIN), |(l, r), b| (l.min(b.l), r.max(b.r)));
        let (reach, tall) = (((r - l) * REACH.0).clamp(REACH.1 * SCALE, REACH.2 * SCALE), last.foot - first.top);
        let shares = (0..=(2.0 * reach) as usize).map(|n| (glint::hill(n as f32 / reach - 1.0) * LIT * 256.0) as u32).collect();
        Some(Light { from: mixed(l - 2.0 * reach, r + tall / 2.0, glint::way(k)), top: first.top, shares })
    }
    /// On the row `y`, from the column x0 to x1.
    fn on(&self, cv: &mut Canvas, y: i32, x0: i32, x1: i32) {
        let (clip, from) = (cv.clip(), (self.from - (y as f32 - self.top) / 2.0) as i32);
        let (x0, x1) = (x0.max(clip.x0).max(from), x1.min(clip.x1).min(from + self.shares.len() as i32));
        if y < clip.y0 || y >= clip.y1 || x0 >= x1 {
            return;
        }
        let row = y as usize * cv.w;
        for (p, w) in cv.px[row + x0 as usize..row + x1 as usize].iter_mut().zip(&self.shares[(x0 - from) as usize..]) {
            *p = mix_w(*p, 0xFFFF_FFFF, *w);
        }
    }
}
/// The line at an end of what is taken, beside words whose line begins at `y`: as wide as the caret, and exactly as high as the film. (28 December, the owner: "the grey box is higher than the black lines left and right". They were
/// the caret's own height, 21 beside a film of 24.)
fn stem(t: &Text, x: f32, y: f32) -> Rect {
    let half = (WIDE * SCALE / 2.0).round() as i32;
    Rect::new(fp::px(x) - half, (y * SCALE).round() as i32, fp::px(x) + half, ((y + t.high()) * SCALE).round() as i32)
}
/// An end of what is taken: its line (`stem`), whose free end is as straight as the film's edge, and a round head over its line (`up`) or under it, whose middle is at the height `head`. `seen` of it.
fn handle(cv: &mut Canvas, stem: Rect, head: f32, up: bool, ink: Color, seen: f32) {
    let (x, half, round) = ((stem.x0 + stem.x1) as f32 / 2.0, WIDE * SCALE / 2.0, HEAD * SCALE);
    let (from, to) = if up { (head, stem.y1 as f32) } else { (stem.y0 as f32, head) };
    let (x0, y0, y1) = ((x - round) as i32 - 1, from.min(head - round) as i32 - 1, to.max(head + round) as i32 + 2);
    let mut row = [0u8; (HEAD * SCALE) as usize * 2 + 4];
    for y in y0..y1 {
        for (n, to_) in row.iter_mut().enumerate() {
            let (dx, y) = (x0 as f32 + n as f32 + 0.5 - x, y as f32 + 0.5);
            let far = (dx.abs() - half).max(from - y).max(y - to).min(dx.hypot(y - head) - round);
            *to_ = ((0.5 - far).clamp(0.0, 1.0) * seen * 255.0).round() as u8;
        }
        cv.blend_row(x0, y, &row, ink);
    }
}
