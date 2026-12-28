//! What every page is drawn with: the inks and the sizes of type (version 8: 16/24 what is said, 28/34 thin the question,
//! 17/22 a name, 15/20 a key's word, 14/20 the rest; version 13: 24/30 thin what is said while talking), the round keys, the
//! keys at the foot, and with each thing where a finger finds it and whether it moves by itself.
use super::*;
use fp::studio as st;
use fp::touch::Pressed;

/// The one scale of dark (version 12, law 5): the page, what lies on it, a key, a key under a finger; words, what stands behind
/// them, a hint. There is no other grey in the agent.
pub use fp::dark::{BLACK, BOX, DOWN, HINT, KEY, SECOND as SOFT, WHITE, WHITE_DOWN, WORDS as INK};

fn style(size: f32, line: f32, weight: u16, tracking_em: f32) -> fp::Style {
    fp::Style { mono: false, size, line, weight, tracking_em, uppercase: false }
}
pub fn said() -> fp::Style {
    style(16., 24., 400, -0.008)
}
pub fn written() -> fp::Style {
    style(16., 24., 400, -0.006)
}
pub fn thin() -> fp::Style {
    style(28., 34., 300, -0.02)
}
pub fn spoken() -> fp::Style {
    style(24., 30., 300, -0.018)
}
pub fn name() -> fp::Style {
    style(17., 22., 400, -0.012)
}
pub fn word() -> fp::Style {
    style(15., 20., 400, -0.008)
}
pub fn small() -> fp::Style {
    style(14., 20., 400, -0.006)
}

/// The keys at the foot: 63 high, 4 apart, 12 from the sides and the bottom.
pub const KEY_H: f32 = st::KEY_H;
pub const EDGE: f32 = st::FOOT_SIDE;
pub const GAP: f32 = 4.;
/// A key under words.
pub const ANSWER_H: f32 = 56.;
/// A row of a page, with one line and with two: 24 beside what stands in it, and 20 over and under two lines (docs/design/os-store/v22.md, "Containers"). A label takes this much over
/// the first row, its words 28 under what is above; under the head they stand 24.
pub const ROW_1: f32 = 64.;
pub const ROW_2: f32 = 80.;
pub const LABELED: f32 = 56.;
pub const LISTS: f32 = HEAD_END + 24. - 28.;
/// The columns on which all that stands in rows begins and ends, and the labels over them. A sign before the words of a row is so large, and they begin 16 after it.
pub const COLUMN: f32 = st::EDGE + 24.;
pub const COLUMN_END: f32 = 360. - COLUMN;
pub const ROW_SIGN: f32 = 28.;
pub const AFTER_SIGN: f32 = COLUMN + ROW_SIGN + 16.;
/// What stands at the end of a row and is `size` high is as far from that as from its upper and lower edge: where it ends.
pub const fn row_end(row: f32, size: f32) -> f32 {
    360. - st::EDGE - (row - size) / 2.
}
pub const FLOOR: f32 = 800. - st::FOOT_BOTTOM;
/// Where the upper of `n` keys at the foot begins.
pub fn keys_top(n: usize) -> f32 {
    FLOOR - KEY_H * n as f32 - GAP * n.saturating_sub(1) as f32
}

/// The two round keys of a page's head: how large they are, where their tops are and their left edges; where they end, and where the line of the page's name begins, whose middle
/// is theirs. (27 December, the owner: "the icons at the top and the name of the chat almost touch the system icons like battery and Wi-Fi": all of it stands 8 lower.)
pub const HEAD: f32 = 44.;
pub const HEAD_TOP: f32 = 44.;
pub const HEADS: [f32; 2] = [12., 304.];
pub const HEAD_END: f32 = HEAD_TOP + HEAD;
pub const NAME_TOP: f32 = HEAD_TOP + 11.;

/// Left, top, width, height (points).
pub type Box4 = (f32, f32, f32, f32);

/// Something a finger can touch, and where it is (points).
#[derive(Clone, Debug)]
pub struct Target {
    pub at: (f32, f32, f32, f32),
    pub hit: Hit,
}
impl Target {
    pub fn holds(&self, x: f32, y: f32) -> bool {
        self.near(x, y, 0.)
    }
    /// As far as `by` beside it, too: a finger rolls while it presses.
    pub fn near(&self, x: f32, y: f32, by: f32) -> bool {
        let (l, t, w, h) = self.at;
        x >= l - by && x < l + w + by && y >= t - by && y < t + h + by
    }
}

/// What scrolls: the talk, or the one list of a page or a menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Roll {
    Talk,
    List,
}

/// Something that moves by itself, and how often it has to be drawn; a caret says itself when there is another picture of it.
#[derive(Clone, Copy, Debug)]
pub struct Live {
    pub at: Rect,
    pub every: Duration,
    pub caret: Option<violet::select::Caret>,
}
impl Live {
    /// How long after the picture of `drawn` it needs the next one.
    pub fn waits(&self, drawn: Instant) -> Duration {
        self.caret.map_or(self.every, |c| c.due(drawn).unwrap_or(Duration::MAX))
    }
}

/// What stands at the foot of a page that scrolls: where the highest of it begins, how much of the page is still below that, and how far up the keyboard is.
pub struct Foot {
    pub bar: f32,
    pub left: f32,
    pub keys: f32,
}

pub struct Pen<'a> {
    pub cv: &'a mut Canvas,
    pub f: &'a Typography,
    pub view: &'a View,
    pub now: Instant,
    /// How much of what is drawn is there. A colour that fades goes into what it stands on (`on`), never into a black that is
    /// not there: `base` is what of that ground is in it by now.
    pub seen: f32,
    base: [f32; 3],
    ground: [f32; 3],
    /// What is drawn stands this much lower than it says (points, on whole pixels).
    pub down: f32,
    /// Between which heights a finger finds what is drawn (points): what scrolls runs on under the head and the foot, but there it is only to be seen.
    reach: (f32, f32),
    /// It scrolls: what changes in it is seen a little further where it is out of focus.
    runs: bool,
    /// The page is drawn whole: what can be touched and what moves is noted.
    pub whole: bool,
    /// The page is a picture (the camera's): keys on it are glass.
    pub over_picture: bool,
}

fn channels(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|by| (c >> by & 0xff) as f32)
}

impl<'a> Pen<'a> {
    /// For a black page.
    pub fn new(cv: &'a mut Canvas, f: &'a Typography, view: &'a View, now: Instant, whole: bool) -> Pen<'a> {
        Pen { cv, f, view, now, seen: 1., base: [0.; 3], ground: [0.; 3], down: 0., reach: (0., 800.), runs: false, whole, over_picture: false }
    }

    /// A colour as it stands there with only `seen` of it. (What it stands on has one colour, so a part that comes or goes is
    /// its own colours by that share: nothing has to be laid over anything.)
    pub fn ink(&self, c: u32) -> u32 {
        if self.seen >= 0.999 {
            return c;
        }
        let own = if c >> 24 == 0 { 0xff00_0000 } else { c & 0xff00_0000 };
        let to = channels(c);
        (0..3).fold(own, |all, i| all | ((self.base[i] + self.seen * to[i]).round().clamp(0., 255.) as u32) << (16 - 8 * i))
    }
    /// Draw with only `seen` of it there.
    pub fn faded(&mut self, seen: f32, draw: impl FnOnce(&mut Self)) {
        let was = (self.seen, self.base);
        let k = seen.clamp(0., 1.);
        self.seen *= k;
        for (b, g) in self.base.iter_mut().zip(self.ground) {
            *b = *b * k + g * (1. - k);
        }
        if self.seen > 0.004 {
            draw(self);
        }
        (self.seen, self.base) = was;
    }
    /// What `draw` draws is the page behind something that floats over it: as far as that is there (`veil`) it gets darker, as behind the box that asks. `foot`: so far down; under it are the
    /// keys, which one goes on writing with.
    pub fn behind(&mut self, veil: f32, foot: f32, draw: impl FnOnce(&mut Self)) {
        draw(self);
        if veil <= 0.004 {
            return;
        }
        let v = self.view;
        self.within((0., 0., 360., foot), |p| {
            // (the row that grows into what floats is not behind that as well, until that is as small as it again. Only one that stands on the black: in the field it left a black edge round the grey key the list
            // comes out of, and the list, which the question comes out of, is no row at all)
            if let Some(t) = v.touched.get().filter(|t| veil > 0.03 && t.said && t.at.1 + t.at.3 <= v.field_top.get() && v.came_of.borrow().is_some()) {
                p.cv.fill(st::rect(t.at.0, t.at.1, t.at.2, t.at.3), BLACK);
            }
            fp::afar::Afar::darker(fp::ask::VEIL.1).over(p.cv, veil);
        });
    }
    /// Draw what stands on a box in the colour `fill`.
    pub fn on(&mut self, fill: u32, draw: impl FnOnce(&mut Self)) {
        let was = self.ground;
        self.ground = channels(self.ink(fill));
        draw(self);
        self.ground = was;
    }

    /// Draw `by` points lower, the text with its boxes pixel for pixel.
    pub fn moved(&mut self, by: f32, draw: impl FnOnce(&mut Self)) {
        let was = self.down;
        let by = fp::snap(by);
        self.down = was + by;
        let shift = self.cv.shift_by(fp::px(by));
        draw(self);
        self.cv.set_shift_y(shift);
        self.down = was;
    }

    /// Draw what scrolls, `off` of it gone already: it runs to the glass at both ends, and goes softly out of sight under the head and under what stands at the foot
    /// (violet::faceplate::edges). A finger finds it between the two.
    pub fn scrolls(&mut self, off: f32, foot: Option<Foot>, draw: impl FnOnce(&mut Self)) {
        use fp::edges::{there, Page, RUN};
        let keys = foot.as_ref().filter(|f| f.keys > 0.).map(|f| compose::keys_top(f.keys));
        let mut soft = Page::new().on(BLACK).head(HEAD_END, off);
        if let Some(f) = &foot {
            soft = soft.foot_to(f.bar, keys.unwrap_or(800.), f.left);
        }
        let bar = foot.as_ref().map_or(800., |f| f.bar);
        self.view.soft.set(soft);
        self.view.clear.set((if there(off) > 0. { HEAD_END + RUN } else { 0. }, if foot.as_ref().is_some_and(|f| there(f.left) > 0.) { bar - RUN } else { bar }));
        let (reach, runs) = (std::mem::replace(&mut self.reach, (HEAD_END, bar)), std::mem::replace(&mut self.runs, true));
        let open = soft.under(self.cv);
        // (of a part a little more is drawn, round it, for what is out of focus: on the black, as the whole page is)
        if !self.whole {
            self.cv.fill(self.cv.clip(), BLACK);
        }
        self.moved(-off, draw);
        hold::under_edges(self);
        open.lay(self.cv);
        (self.reach, self.runs) = (reach, runs);
        // (the keyboard stands on black: what is still seen beside the field goes into that before its keys begin)
        if let Some(keys) = keys.filter(|_| foot.is_some_and(|f| f.left > 0.)) {
            let (r, c) = (self.rect(0., keys - compose::LOW, 360., compose::LOW), self.ink(BLACK));
            let high = r.height().max(1) as u32;
            for y in r.y0..r.y1 {
                self.cv.blend_span_weight(y, r.x0, r.x1, c, (y - r.y0 + 1) as u32 * 256 / high);
            }
        }
    }

    /// Draw only within a box.
    pub fn within(&mut self, (x, y, w, h): (f32, f32, f32, f32), draw: impl FnOnce(&mut Self)) {
        let was = self.cv.clip();
        let r = self.rect(x, y, w, h).intersect(was);
        if !r.is_empty() {
            self.cv.set_clip(r);
            draw(self);
            self.cv.set_clip(was);
        }
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        st::rect(x, y + self.down, w, h)
    }

    /// Nothing of a box can be seen here.
    pub fn away(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        !self.rect(x, y, w, h).touches(self.cv.clip())
    }

    pub fn hit(&mut self, hit: Hit, x: f32, y: f32, w: f32, h: f32) {
        if !self.whole || self.seen < 0.5 {
            return;
        }
        // (only what can be seen of it can be touched)
        let reach = Rect::new(0, fp::px(self.reach.0), i32::MAX, fp::px(self.reach.1));
        let r = self.rect(x, y, w, h).intersect(self.cv.clip()).intersect(reach);
        if !r.is_empty() {
            let s = fp::SCALE;
            let at = (r.x0 as f32 / s, r.y0 as f32 / s, r.width() as f32 / s, r.height() as f32 / s);
            self.view.targets.borrow_mut().push(Target { at, hit });
        }
    }

    /// What has been drawn since scrolls in this box. Said after its content: what a finger then finds over it is not its own.
    pub fn rolls(&mut self, which: Roll, x: f32, y: f32, w: f32, h: f32) {
        self.hit(Hit::Rolls(which), x, y, w, h);
        if self.whole {
            self.view.rolled.set(self.view.rolled.get() | 1 << which as u8);
        }
    }

    /// How a key that has its place at `at` answers the finger now (version 12, law 1). What still moves of it is drawn again by
    /// itself.
    pub fn feels(&mut self, hit: &Hit, at: Box4) -> Pressed {
        let how = self.view.touch.borrow().of(hit);
        if !how.rests() && self.view.stirs.get() & TOUCH != 0 {
            self.lives(at.0 - REACH, at.1 - REACH, at.2 + 2. * REACH, at.3 + 2. * REACH, 0);
        }
        how
    }
    /// A row does not grow: how much of the pressed ground it has.
    pub fn tone(&mut self, hit: &Hit, at: Box4) -> f32 {
        self.feels(hit, at).tone
    }

    /// This box moves by itself: it is drawn again that often while nothing else happens.
    pub fn lives(&mut self, x: f32, y: f32, w: f32, h: f32, every: u64) {
        let mut at = self.rect(x, y, w, h).intersect(self.cv.clip());
        if self.runs && !at.is_empty() {
            at = self.view.soft.get().reach(at);
        }
        if self.whole && !at.is_empty() {
            let (mut live, mut every) = (self.view.live.borrow_mut(), Duration::from_millis(every));
            // (what lies in another box is drawn with it, not twice)
            let holds = |a: Rect, b: Rect| a.x0 <= b.x0 && a.y0 <= b.y0 && a.x1 >= b.x1 && a.y1 >= b.y1;
            if let Some(l) = live.iter_mut().find(|l| l.caret.is_none() && holds(l.at, at)) {
                l.every = l.every.min(every);
                return;
            }
            live.retain(|l| {
                let in_it = l.caret.is_none() && holds(at, l.at);
                if in_it {
                    every = every.min(l.every);
                }
                !in_it
            });
            live.push(Live { at, every, caret: None });
        }
    }
    /// The line that says where the next letter goes, beside words in `style` whose box begins at `top` (violet::select): it stands at x, and `seen` of it is there while it is there at
    /// all. It goes and comes by itself.
    pub fn caret(&mut self, style: fp::Style, x: f32, top: f32, caret: violet::select::Caret, seen: f32) {
        let (there, ink) = (caret.there(self.now) * seen * self.seen, violet::select::Ground::Dark.caret());
        let at = self.set(top, |cv, f, top| {
            violet::select::caret(cv, f, style, x, top, ink, there);
            violet::select::caret_box(cv, f, style, x, top)
        }).intersect(self.cv.clip());
        if self.whole && seen > 0. && !at.is_empty() {
            self.view.live.borrow_mut().push(Live { at, every: Duration::ZERO, caret: Some(caret) });
        }
    }

    // ------------------------------------------------------------ shapes

    /// (For the ruler: what is drawn where.)
    fn notes(&self, _what: impl FnOnce(&Self) -> Noted) {
        #[cfg(test)]
        if self.whole && self.seen > 0.99 {
            let drawn = super::measures::Drawn::of(_what(self), self.down, self.cv.clip());
            self.view.ruler.borrow_mut().push(drawn);
        }
    }
    /// A box with round corners; one as high as its corners are round is a capsule.
    pub fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        self.notes(|_| Noted::Box((x, y, w, h), r, c));
        let (rect, c) = (self.rect(x, y, w, h), self.ink(c));
        self.cv.round_rect(rect, r * fp::SCALE, c);
    }
    /// A box whose corners bend as Apple's do and look as round as `corner`.
    pub fn soft(&mut self, x: f32, y: f32, w: f32, h: f32, corner: f32, c: u32) {
        self.notes(|_| Noted::Box((x, y, w, h), corner, c));
        let (rect, c) = (self.rect(x, y, w, h), self.ink(c));
        self.cv.soft_rect(rect, corner * fp::SCALE, c);
    }
    /// The same, and what is behind it shines through: only `k` of the colour. `curve` as in violet::corner.
    #[allow(clippy::too_many_arguments)]
    pub fn glass(&mut self, x: f32, y: f32, w: f32, h: f32, corner: f32, curve: f32, c: u32, k: f32) {
        let rect = self.rect(x, y, w, h);
        let cut = violet::corner::Cut::new(rect, corner * fp::SCALE, curve);
        let r = rect.intersect(self.cv.clip());
        for y in r.y0..r.y1 {
            let whole = cut.whole(y);
            let (a, b) = (whole.0.max(r.x0), whole.1.min(r.x1));
            if a < b {
                self.cv.blend_span_weight(y, a, b, c, (k * 256.) as u32);
            }
            for x in (r.x0..r.x1).filter(|x| !(a..b).contains(x)) {
                self.cv.blend(x, y, c, k * f32::from(cut.at(x, y)) / 255.);
            }
        }
    }
    /// A box with round corners whose edges need not lie on whole pixels: what grows under a finger does not go in steps.
    pub fn blob(&mut self, at: Box4, r: f32, c: u32) {
        self.notes(|_| Noted::Box(at, r, c));
        let (s, c) = (fp::SCALE, self.ink(c));
        let half = (at.2 * s / 2., at.3 * s / 2.);
        let middle = (at.0 * s + half.0, (at.1 + self.down) * s + half.1);
        let r = (r * s).min(half.0).min(half.1);
        if r <= 0. {
            return;
        }
        let clip = self.cv.clip();
        for y in ((middle.1 - half.1 - 0.5).floor() as i32).max(clip.y0)..((middle.1 + half.1 + 0.5).ceil() as i32).min(clip.y1) {
            // how far this row is into the round of the corners, and how far from the middle it is all there, and there at all
            let up = (y as f32 + 0.5 - middle.1).abs() - half.1 + r;
            let reach = |r: f32| if up <= 0. { r } else { (r * r - up * up).max(-1.).sqrt() };
            let straight = half.0 - r;
            let (whole, some) = (straight + reach(r - 0.5), straight + reach(r + 0.5));
            if some.is_nan() || up > r + 0.5 {
                continue;
            }
            let from = (middle.0 - some - 1.).floor() as i32;
            let (a, b) = if whole.is_nan() || up > r - 0.5 { (0, 0) } else { ((middle.0 - whole - 0.5).ceil() as i32, (middle.0 + whole - 0.5).floor() as i32 + 1) };
            let edge = |x: i32| {
                let along = (x as f32 + 0.5 - middle.0).abs() - straight;
                let d = along.max(up).min(0.) + along.max(0.).hypot(up.max(0.)) - r;
                ((0.5 - d).clamp(0., 1.) * 255. + 0.5) as u8
            };
            if a < b {
                self.cv.blend_span8(y, a, b, c, 255);
            }
            let to = (middle.0 + some + 1.).ceil() as i32;
            // (only its two ends are looked at pixel by pixel: a wide one is mostly middle)
            let (a, b) = if a < b { (a, b) } else { (to, to) };
            for x in (from..a).chain(b..to) {
                match edge(x) {
                    0 => {}
                    k => self.cv.blend8(x, y, c, k),
                }
            }
        }
    }
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: u32) {
        let c = self.ink(c);
        self.cv.circle(cx * fp::SCALE, (cy + self.down) * fp::SCALE, r * fp::SCALE, c);
    }
    pub fn sign(&mut self, name: &'static str, x: f32, y: f32, side: f32, width: f32, c: u32) {
        self.notes(|_| Noted::Sign(name, (x, y, side, side)));
        let c = self.ink(c);
        crate::signs::draw(self.cv, name, x, y + self.down, side, width, c);
    }

    // ------------------------------------------------------------ words

    pub fn text(&mut self, style: fp::Style, text: &str, x: f32, top: f32, c: u32) {
        self.notes(|p| Noted::Words(text.into(), (x, top, p.width(style, text), style.line)));
        let c = self.ink(c);
        self.set(top, |cv, f, top| f.label(cv, style, text, x, top, c));
    }
    /// Draw lines whose box begins at `top`, to the pixel where that is; `draw` gets where that is on the canvas. (`Typography::label` sets a line that begins between two points on
    /// the next whole one, as a browser does: words on their way then go in other steps than the box they stand in, and tremble in it. 27 December, the owner: "lots of things still
    /// have pixel shift". The half point is the canvas's own here, as a list's is that scrolls.)
    pub fn set<R>(&mut self, top: f32, draw: impl FnOnce(&mut Canvas, &Typography, f32) -> R) -> R {
        let whole = top.floor();
        let part = fp::px(top) - fp::px(whole);
        let shift = self.cv.shift_by(part);
        let out = draw(self.cv, self.f, whole + self.down + part as f32 / fp::SCALE);
        self.cv.set_shift_y(shift);
        out
    }
    pub fn width(&self, style: fp::Style, text: &str) -> f32 {
        self.f.width(style, text)
    }
    /// In the middle between `left` and `right`, cut to what fits.
    pub fn middle(&mut self, style: fp::Style, text: &str, left: f32, right: f32, top: f32, c: u32) {
        let line = self.f.fit(style, text, right - left);
        let w = self.width(style, &line);
        self.text(style, &line, fp::snap((left + right - w) / 2.), top, c);
    }
    /// One line, cut to what fits. How wide it is.
    pub fn line(&mut self, style: fp::Style, text: &str, x: f32, top: f32, w: f32, c: u32) -> f32 {
        let line = fp::parts::one_line_text(self.f, style, text, w);
        self.text(style, &line, x, top, c);
        self.width(style, &line)
    }
    pub fn end(&mut self, style: fp::Style, text: &str, right: f32, top: f32, c: u32) -> f32 {
        let w = self.width(style, text);
        self.text(style, text, right - w, top, c);
        w
    }
    /// A soft word at the end of a row beside a name that leaves it `room`: cut to that, or left out where nothing of it would
    /// be read. How much of the row it takes.
    pub fn note(&mut self, text: &str, right: f32, top: f32, room: f32) -> f32 {
        if room - 12. < self.width(small(), text).min(48.) {
            return 0.;
        }
        let line = fp::parts::one_line_text(self.f, small(), text, room - 12.);
        self.end(small(), &line, right, top, HINT) + 12.
    }
    /// Lines in the middle, as even as they can be. How many there are.
    pub fn balanced(&mut self, style: fp::Style, text: &str, left: f32, right: f32, top: f32, c: u32) -> usize {
        let rows = even(self.f, style, text, right - left);
        for (i, row) in rows.iter().enumerate() {
            self.middle(style, row, left, right, top + style.line * i as f32, c);
        }
        rows.len()
    }

    // ------------------------------------------------------------ keys

    /// A round key 44 across on the page, its sign in the middle.
    pub fn disc(&mut self, hit: Hit, sign: &'static str, side: f32, x: f32, y: f32) {
        if let Some(i) = HEADS.iter().position(|h| *h == x).filter(|_| y == HEAD_TOP && self.whole && self.seen > 0.99 && !self.over_picture) {
            self.view.heads.set(self.view.heads.get() | 1 << i);
        }
        if self.over_picture {
            let how = self.feels(&hit, (x, y, 44., 44.));
            let at = how.rect(x, y, 44., 44.);
            self.glass(at.0, at.1, at.2, at.3, at.3 / 2., 2., BLACK, 0.42 + 0.18 * how.tone);
            self.sign_in(sign, at, side * how.scale(44., 44.), 1.6, INK);
        } else {
            let (dx, dy) = self.alive(&hit, (x, y, 44., 44.), KEY);
            self.sign_in(sign, (x + dx, y + dy, 44., 44.), side, 1.6, INK);
        }
        self.hit(hit, x - 8., y - 8., 60., 60.);
    }
    /// The ground of a small round key that answers the finger (violet::faceplate::alive): its rim flows to it, light lies where it is touched. So far beside its middle its sign
    /// stands. (The white ones stay white, and give in as the wide ones do.)
    pub fn alive(&mut self, hit: &Hit, at: Box4, fill: u32) -> (f32, f32) {
        let how = self.view.alive.borrow().of(hit);
        if how.rests() {
            self.blob(at, at.3 / 2., fill);
            return (0., 0.);
        }
        if self.view.stirs.get() & TOUCH != 0 {
            self.lives(at.0 - REACH, at.1 - REACH, at.2 + 2. * REACH, at.3 + 2. * REACH, 0);
        }
        let fill = self.ink(fill);
        how.draw(self.cv, (at.0 + at.2 / 2., at.1 + self.down + at.3 / 2.), at.3 / 2., fill);
        how.sign()
    }
    /// A round key `size` across.
    #[allow(clippy::too_many_arguments)]
    pub fn round_key(&mut self, hit: &Hit, x: f32, y: f32, size: f32, fill: u32, sign: &'static str, side: f32, width: f32, ink: u32) {
        let how = self.feels(hit, (x, y, size, size));
        let at = how.rect(x, y, size, size);
        self.blob(at, at.2.min(at.3) / 2., lit(fill, how.tone));
        self.sign_in(sign, at, side * how.scale(size, size), width, ink);
    }
    /// A sign in the middle of a box of which only `k` is there: out of focus and, from `from` of its size on, smaller. One that
    /// turns into another, or comes with its key (version 12, law 4).
    #[allow(clippy::too_many_arguments)]
    pub fn sign_soft(&mut self, name: &'static str, at: Box4, side: f32, width: f32, c: u32, k: f32, from: f32) {
        if k >= 0.999 {
            return self.sign_in(name, at, side, width, c);
        }
        // (it is drawn once, where and as large as it is at rest, and carried: in another size for every picture its lines went to and fro by half a pixel)
        let (k, x, y) = (k.max(0.), at.0 + (at.2 - side) / 2., at.1 + (at.3 - side) / 2.);
        let (room, y) = (self.rect(x - 2., y - 2., side + 4., side + 4.), y + self.down);
        fp::focus::soft_sized(self.cv, room, (5. * (1. - k), from + (1. - from) * k), k * self.seen, c, |own, dx, dy| crate::signs::draw(own, name, x + dx as f32 / fp::SCALE, y + dy as f32 / fp::SCALE, side, width, WHITE));
    }
    /// A line of which only `k` is there, the same way: a name that comes in another one's place.
    pub fn text_soft(&mut self, style: fp::Style, text: &str, x: f32, top: f32, c: u32, k: f32) {
        if k >= 0.999 {
            return self.text(style, text, x, top, c);
        }
        let seen = self.seen;
        self.set(top, |cv, f, top| fp::words::line(cv, f, style, text, x, top, c, k, seen));
    }
    /// A sign in the middle of a box.
    pub fn sign_in(&mut self, name: &'static str, at: Box4, side: f32, width: f32, c: u32) {
        // (half a device pixel is the least a sign grows by: each of its sizes is worked out once)
        let side = (side * 2. * fp::SCALE).round() / 2. / fp::SCALE;
        self.notes(|_| Noted::Sign(name, (at.0 + (at.2 - side) / 2., at.1 + (at.3 - side) / 2., side, side)));
        let c = self.ink(c);
        crate::signs::draw_near(self.cv, name, at.0 + (at.2 - side) / 2., at.1 + self.down + (at.3 - side) / 2., side, width, c);
    }

    /// The name of a page, in the line of its two round keys.
    pub fn title(&mut self, text: &str) {
        self.middle(name(), text, 70., 290., NAME_TOP, INK);
    }

    /// A key at the foot, `main` the white one; `sign` before its word.
    #[allow(clippy::too_many_arguments)]
    pub fn key(&mut self, hit: Hit, text: &str, sign: &'static str, main: bool, x: f32, y: f32, w: f32, corner: f32) {
        let how = self.feels(&hit, (x, y, w, KEY_H));
        let at = how.rect(x, y, w, KEY_H);
        let (fill, ink) = if main { (lit(WHITE, how.tone), BLACK) } else { (lit(KEY, how.tone), INK) };
        if self.over_picture && !main {
            self.glass(at.0, at.1, at.2, at.3, corner, violet::corner::CURVE, WHITE, 0.16 + 0.1 * how.tone);
        } else {
            self.notes(|_| Noted::Box(at, corner, fill));
            let fill = self.ink(fill);
            st::soft_key(self.cv, at.0, at.1 + self.down, at.2, at.3, corner, fill);
        }
        self.word_in(text, sign, (x, y, w, KEY_H), ink);
        self.hit(hit, x, y, w, KEY_H);
    }
    /// The word of a key in the middle of its box, a sign before it.
    fn word_in(&mut self, text: &str, sign: &'static str, (x, y, w, h): Box4, ink: u32) {
        // (the sign hangs 6 out, so the word looks centred: `.key .i { margin-left: -6px }`)
        let ahead = if sign.is_empty() { 0. } else { 21. + 10. - 6. };
        let left = x + (w - self.width(word(), text) - ahead) / 2.;
        if !sign.is_empty() {
            self.sign(sign, left - 6., y + (h - 21.) / 2., 21., 1.6, ink);
        }
        self.text(word(), text, fp::snap(left + ahead), y + (h - 20.) / 2., ink);
    }

    /// Keys as they stand under words: 56 high, 4 apart, from the first one at `y` down.
    pub fn answers(&mut self, keys: &[(Hit, String, &'static str, bool)], y: f32) {
        for (i, (hit, text, sign, main)) in keys.iter().enumerate() {
            let y = y + (ANSWER_H + GAP) * i as f32;
            let w = 360. - 2. * EDGE;
            let how = self.feels(hit, (EDGE, y, w, ANSWER_H));
            let at = how.rect(EDGE, y, w, ANSWER_H);
            let (fill, ink) = if *main { (WHITE, BLACK) } else { (KEY, INK) };
            self.blob(at, at.3 / 2., lit(fill, how.tone));
            self.word_in(text, sign, (EDGE, y, w, ANSWER_H), ink);
            self.hit(hit.clone(), EDGE, y, w, ANSWER_H);
        }
    }
    /// Draw the row of `hit`, unless what floats is that row, grown large.
    pub fn unless_gone(&mut self, hit: &Hit, draw: impl FnOnce(&mut Self)) {
        let own = self.view.came_of.borrow().as_ref() == Some(hit);
        // (as far as it is in this picture, though what floats is drawn after it)
        let gone = if own { menus::part(self.view.float_in.get().at_now(self.now), 0.3, 0.6) } else { 0. };
        self.faded(1. - gone, draw);
    }
    /// The label over a group of rows, its words from `y` on.
    pub fn label(&mut self, text: &str, y: f32) {
        self.text(small(), text, COLUMN, y, SOFT);
    }
    /// A row of a page: its box, pressed or not.
    pub fn row(&mut self, hit: Option<Hit>, y: f32, h: f32) {
        let tone = hit.as_ref().map_or(0., |hit| self.tone(hit, (st::EDGE, y, 360. - 2. * st::EDGE, h)));
        self.soft(st::EDGE, y, 360. - 2. * st::EDGE, h, st::ROW_RADIUS, lit(BOX, tone));
        if let Some(hit) = hit {
            self.hit(hit, st::EDGE, y - GAP / 2., 360. - 2. * st::EDGE, h + GAP);
        }
    }

    /// The keys at the foot of a page, the first one above.
    pub fn foot(&mut self, keys: &[(Hit, String, &'static str, bool)]) {
        for (i, (hit, text, sign, main)) in keys.iter().enumerate() {
            let y = keys_top(keys.len()) + (KEY_H + GAP) * i as f32;
            self.key(hit.clone(), text, sign, *main, EDGE, y, 360. - 2. * EDGE, st::FOOT_CORNER);
        }
    }

    /// A switch, 50 by 30: `on` 0 to 1 as its knob goes over.
    pub fn switch(&mut self, x: f32, y: f32, on: f32) {
        let on = on.clamp(0., 1.);
        self.round(x, y, 50., 30., 15., violet::mix(DOWN, WHITE, on) | 0xff00_0000);
        self.circle(x + 15. + 20. * on, y + 15., 12., violet::mix(WHITE, BLACK, on));
    }

    /// Words over which a light runs, for what goes on (`.shim`: 46 % white, all of it in the band, once in 2.2 s).
    pub fn shimmer(&mut self, style: fp::Style, text: &str, x: f32, top: f32, w: f32) {
        let line = self.f.fit(style, text, w);
        if motion::reduced() {
            return self.text(style, &line, x, top, SOFT);
        }
        let wide = self.width(style, &line);
        let (quiet, light, t) = (self.ink(SOFT), self.ink(INK), f64::from(seconds(self.now)));
        self.notes(|_| Noted::Words(line.as_str().into(), (x, top, wide, style.line)));
        self.set(top, |cv, f, top| fp::glint::draw(cv, f, style, &line, x, top, quiet, light, t));
        self.lives(x, top, wide + 2., style.line, 33);
    }
}

/// What is drawn: a box with its corner and its colour, words, a sign. (Only the ruler reads it.)
#[cfg_attr(not(test), allow(dead_code))]
pub enum Noted {
    Box(Box4, f32, u32),
    Words(String, Box4),
    Sign(&'static str, Box4),
}

/// So far beyond its place a key can reach: it grows, leans and swings.
const REACH: f32 = 14.;
/// A ground with `tone` of a finger on it.
pub fn lit(fill: u32, tone: f32) -> u32 {
    if tone <= 0. { fill } else { violet::mix(fill, if fill == WHITE { WHITE_DOWN } else { DOWN }, tone) | 0xff00_0000 }
}

/// Seconds on a clock that every page shares.
pub fn seconds(now: Instant) -> f64 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    now.saturating_duration_since(*EPOCH.get_or_init(Instant::now)).as_secs_f64()
}

/// Lines no wider than `w`; a word that alone is wider is broken, after a stroke or a dash where it has one.
pub fn wrap(f: &Typography, style: fp::Style, text: &str, w: f32) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split('\n') {
        let mut line = String::new();
        for whole in part.split_whitespace() {
            let mut left = whole;
            while !left.is_empty() {
                let next = if line.is_empty() { left.to_string() } else { format!("{line} {left}") };
                if f.width(style, &next) <= w {
                    line = next;
                    break;
                }
                if !line.is_empty() && f.width(style, left) <= w {
                    out.push(std::mem::replace(&mut line, left.into()));
                    break;
                }
                // too long for any line: as much of it as fits
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                let fits = left.char_indices().map(|(i, c)| i + c.len_utf8()).take_while(|&i| f.width(style, &left[..i]) <= w).last().unwrap_or(left.chars().next().map_or(0, char::len_utf8));
                let cut = left[..fits].rfind(['/', '-', '_', '.', '?', '&', '=']).map(|i| i + 1).filter(|&i| i > fits / 3 && i < left.len()).unwrap_or(fits);
                if cut >= left.len() {
                    line = left.into();
                    break;
                }
                out.push(left[..cut].into());
                left = &left[cut..];
            }
        }
        out.push(line);
    }
    out
}

/// The same lines as even as they can be: no last word alone (`text-wrap: balance`).
pub fn even(f: &Typography, style: fp::Style, text: &str, w: f32) -> Vec<String> {
    let rows = wrap(f, style, text, w);
    if rows.len() < 2 || rows.len() > 6 {
        return rows;
    }
    let (mut lo, mut hi) = (0., w);
    for _ in 0..12 {
        let mid = (lo + hi) / 2.;
        if wrap(f, style, text, mid).len() > rows.len() { lo = mid } else { hi = mid }
    }
    wrap(f, style, text, hi)
}
