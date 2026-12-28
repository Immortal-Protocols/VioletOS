//! Whole phones, one close behind the other, on black: the OS Store's Time Machine (840 of the canvas, companion/mac/taste/os-store/v23). Each is solid, its body round its
//! screen and a fine line along the edge of that. One further back is a little smaller and has less light, and of it only that is drawn which the one before it leaves to be
//! seen. (In version 22 they ran away into the dark, went by out of focus and had the light on what was new. The owner, 27 December: "inside the Time Machine there is weird glow
//! and the phones are very far apart … the Time Machine we had before was better looking".)
//!
//! **Nothing is made smaller in a frame.** `Shown` is a phone's picture in every size it rests at, made once and beside the loop (`Phones`). On its way from one place to the next
//! a phone is mixed of the two its own size lies between, rows of both read between two pixels (blend.rs); where it rests it is one of them, dot for dot.
use super::{
    blend::{self, Across},
    pics::{self, Picture, Row, ON_BLACK},
};
use crate::{
    canvas::PICTURE,
    corner::{stretch, CURVE},
    faceplate::{spring::smoothstep, studio::GLASS, SCALE},
    Canvas, Color, Rect,
};
use std::{
    collections::HashMap,
    sync::mpsc::{channel, Receiver, Sender},
};

/// How wide the screen of the first phone is (points); its body round that, and the line round the body. They get larger and smaller with it.
pub const WIDE: f32 = 156.0;
const BODY: f32 = ON_BLACK.0;
const RIM: f32 = ON_BLACK.1;
const LINE: Color = ON_BLACK.2;
const BLACK: Color = 0xFF00_0000;
/// A phone whose picture is on its way.
const EMPTY: Color = PICTURE | 0xF4_F4F4;

/// So many of them rest one behind the other. Further back only the head of one is ever seen: so many rows of it are kept.
const REST: usize = 4;
const HEAD: usize = 96;
/// How many dots the screen of one has across that stands `d` places behind the first.
fn across(d: f32) -> f32 {
    WIDE * SCALE - 38.0 * d + 2.0 * d * d
}
/// How large it is; 1: as the first one.
pub fn size(d: f32) -> f32 {
    across(d) / (WIDE * SCALE)
}

/// The picture of a phone in one size: how many dots it has across, and the rows of it that are kept.
struct Kept {
    wide: usize,
    rows: usize,
    px: Vec<Color>,
}
/// In every size it rests at.
pub struct Shown([Kept; REST]);

impl Shown {
    /// `None`: a phone whose picture is on its way.
    pub fn of(pic: Option<&Picture>) -> Shown {
        let (first, high) = pics::size(WIDE);
        Shown(std::array::from_fn(|n| {
            let wide = across(n as f32) as usize;
            let all = (high * wide + first / 2) / first;
            let rows = if n < 2 { all } else { HEAD };
            let px = pic.map_or_else(|| vec![EMPTY; wide * rows], |p| {
                let mut px = p.sized(wide, all);
                px.truncate(wide * rows);
                px.shrink_to_fit();
                px
            });
            Kept { wide, rows, px }
        }))
    }
    /// The first of the two sizes one lies between that is `k` as large, and how far it is on its way to the second.
    fn between(k: f32) -> (usize, f32) {
        let n = (0..REST - 1).rev().find(|n| k <= size(*n as f32)).unwrap_or(0);
        let [a, b] = [n, n + 1].map(|n| size(n as f32));
        (n, ((a - k) / (a - b)).clamp(0.0, 1.0))
    }
}
/// The row of a picture `v` 65536ths of one down, between two of them, in so much `light` (of 256); one pixel more at its end.
fn between(out: &mut [Color], px: &[Color], w: usize, h: usize, v: i64, light: u32) {
    let v = v.clamp(0, (h as i64 - 1) << 16);
    let (y, f) = ((v >> 16) as usize, (v >> 8 & 255) as u32);
    let next = f * light >> 8;
    blend::both(&mut out[..w], &px[y * w..][..w], light - next, &px[(y + 1).min(h - 1) * w..][..w], next);
    out[w] = out[w - 1];
}

/// Where a phone stands: the middle of its screen's top edge (points), and how large it is; 1: as the first one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub cx: f32,
    pub top: f32,
    pub k: f32,
}
/// As large as this its screen is the glass.
pub const GLASS_K: f32 = 360.0 / WIDE;
/// A box on the glass (device pixels), and how long its bend is.
#[derive(Clone, Copy)]
pub struct Edge((f32, f32, f32, f32), f32);

impl Stand {
    /// So far (0 to 1) on its way to filling the glass.
    pub fn toward_glass(self, far: f32) -> Stand {
        let left = (self.cx - WIDE * self.k / 2.0) * (1.0 - far);
        let k = self.k + (GLASS_K - self.k) * far;
        Stand { cx: left + WIDE * k / 2.0, top: self.top * (1.0 - far), k }
    }
    /// Its screen with `by` points round it.
    fn edge(self, by: f32) -> Edge {
        let (wide, high) = pics::size(WIDE);
        let (half, y, by) = (wide as f32 * self.k / 2.0, self.top * SCALE, by * self.k * SCALE);
        let bend = (GLASS * SCALE / GLASS_K * self.k + by) * stretch(CURVE);
        Edge((self.cx * SCALE - half - by, y - by, self.cx * SCALE + half + by, y + high as f32 * self.k + by), bend)
    }
    /// All of it: nothing is seen through a phone.
    pub fn whole(self) -> Edge {
        self.edge(BODY + RIM)
    }
    /// A page in the place of its screen.
    pub fn screen(self) -> Edge {
        self.edge(0.0)
    }
}
impl Edge {
    fn row(&self, y: i32) -> Row {
        Row::of(y, self.0, self.1)
    }
    /// Whether none of its bends is in this row.
    fn straight(&self, y: i32) -> bool {
        y as f32 >= self.0 .1 + self.1 && y as f32 + 1.0 <= self.0 .3 - self.1
    }
}

/// How a phone is seen.
#[derive(Clone, Copy)]
pub struct Seen {
    /// How much light it has (0 to 1).
    pub light: f32,
    /// What stands before it: of what that hides nothing is drawn.
    pub front: Option<Edge>,
    /// From where to where down the glass (points) it goes into the dark.
    pub foot: [f32; 2],
}
impl Default for Seen {
    fn default() -> Self {
        Seen { light: 1.0, front: None, foot: [800.0, 801.0] }
    }
}
impl Seen {
    fn ends(&self) -> i32 {
        (self.foot[1] * SCALE).ceil() as i32
    }
    /// How much light there is in this row (of 256).
    fn at(&self, y: f32) -> u32 {
        (self.light * (1.0 - smoothstep(self.foot[0] * SCALE, self.foot[1] * SCALE, y)) * 256.0).round() as u32
    }
}

/// How the pixels of a row of the glass read one row of a picture of the screen: the picture, and each of them.
struct Reads<'a> {
    px: &'a [Color],
    w: usize,
    h: usize,
    /// How large one of its pixels is on the glass, and where its first row is there.
    k: f32,
    y: f32,
    across: Across,
    here: Vec<Color>,
}
impl<'a> Reads<'a> {
    fn new((px, w, h): (&'a [Color], usize, usize), k: f32, [x, y]: [f32; 2], first: i32, n: usize) -> Reads<'a> {
        let begin = ((first as f32 + 0.5 - x) / k - 0.5) * 65536.0;
        Reads { px, w, h, k, y, across: Across::new(n, begin as i64, (65536.0 / k) as i64, w), here: vec![EMPTY; w + 1] }
    }
    fn row(&mut self, line: &mut [Color], y: i32, light: u32) {
        let v = ((y as f32 + 0.5 - self.y) / self.k - 0.5) * 65536.0;
        between(&mut self.here, self.px, self.w, self.h, v as i64, light);
        self.across.draw(line, 0, &self.here);
    }
}

/// A pixel at the edge of a phone: how much of it is the phone, of that its body, and of that its screen.
struct Side {
    x: i32,
    round: f32,
    black: f32,
    on: f32,
}

/// A phone where it stands.
pub fn phone(cv: &mut Canvas, what: &Shown, at: Stand, seen: Seen) {
    let (outer, frame, screen) = (at.whole(), at.edge(BODY), at.screen());
    let clip = cv.clip();
    let first = (outer.0 .0.floor() as i32).max(clip.x0);
    let n = ((outer.0 .2.ceil() as i32).min(clip.x1) - first).max(0) as usize;
    let (size_of, far) = Shown::between(at.k);
    let from = [screen.0 .0, screen.0 .1];
    let reads = |n_th: usize| {
        let kept = &what.0[n_th];
        Reads::new((&kept.px, kept.wide, kept.rows), at.k / size(n_th as f32), from, first, n)
    };
    let mut one = (far < 1.0).then(|| reads(size_of));
    let mut two = (far > 0.0).then(|| reads(size_of + 1));
    let (mut line, mut other) = (vec![EMPTY; n], vec![EMPTY; n]);
    let mut sides: Vec<Side> = Vec::new();
    // (of a row at an end of the screen so little may be the screen's that it is the body's)
    let (mut straight, mut span, mut there) = (false, (0, 0), false);
    for y in (outer.0 .1.floor() as i32).max(clip.y0)..(outer.0 .3.ceil() as i32).min(clip.y1).min(seen.ends()) {
        // (between its bends every row has the same sides)
        let is = [&outer, &frame, &screen].iter().all(|e| e.straight(y));
        if !(straight && is) {
            let [round, black, glass] = [&outer, &frame, &screen].map(|e| e.row(y));
            if round.n == 0 {
                continue;
            }
            let (from, to) = round.any();
            let (from, to) = (from.max(clip.x0), to.min(clip.x1));
            // the screen goes in one go, what lies round it pixel by pixel; above and below the screen nearly all of a row is black
            let (a, b) = if glass.n > 0 { glass.whole() } else { black.whole() };
            span = if a < b { (a.clamp(from, to), b.clamp(from, to)) } else { (to, to) };
            sides.clear();
            sides.extend((from..span.0).chain(span.1..to).map(|x| Side { x, round: round.at(x), black: black.at(x), on: glass.at(x) }));
            (straight, there) = (is, glass.n > 0);
        }
        let hidden = seen.front.map(|e| e.row(y)).filter(|r| r.n == 4).map_or((0, 0), |r| r.whole());
        // (all of a row is hidden: so is every row further down)
        if sides.first().is_none_or(|s| hidden.0 <= s.x) && sides.last().is_none_or(|s| s.x < hidden.1) && hidden.0 <= span.0 && span.1 <= hidden.1 {
            break;
        }
        let light = seen.at(y as f32 + 0.5);
        // (what a page lies on is not read)
        let covered = hidden.0 <= span.0 && span.1 <= hidden.1;
        if there && !covered {
            if let Some(one) = &mut one {
                one.row(&mut line, y, light);
            }
            if let Some(two) = &mut two {
                two.row(if one.is_some() { &mut other } else { &mut line }, y, light);
            }
            if one.is_some() && two.is_some() {
                blend::onto(&mut line, &other, (far * 256.0).round() as u32);
            }
        }
        let rim = BLACK | ((LINE & 0xFF_00FF) * light >> 8 & 0xFF_00FF) | ((LINE & 0xFF00) * light >> 8 & 0xFF00);
        for s in sides.iter().filter(|s| !(hidden.0..hidden.1).contains(&s.x)) {
            let c = if s.black >= 1.0 { BLACK } else { crate::mix(rim, BLACK, s.black) };
            cv.blend(s.x, y, if s.on > 0.0 && !covered { crate::mix(c, line[(s.x - first) as usize], s.on) } else { c }, s.round);
        }
        let row = y as usize * cv.w;
        let (a, b) = span;
        for (a, b) in if hidden.0 < hidden.1 { [(a, b.min(hidden.0)), (a.max(hidden.1), b)] } else { [(a, b), (0, 0)] } {
            if a < b {
                let out = &mut cv.px[row + a as usize..row + b as usize];
                if there { crate::canvas::copy_u32(out, &line[(a - first) as usize..][..(b - a) as usize]) } else { out.fill(BLACK) }
            }
        }
    }
}

/// A page as large as the glass (`px`: all its pixels) in the place of a phone's screen, as that grows to be the glass. `over`: how much of it (0 to 1) lies over what is there.
pub fn page(cv: &mut Canvas, px: &[Color], at: Stand, over: f32) {
    let (w, h, over) = (crate::W, crate::H, over.clamp(0.0, 1.0));
    if over <= 0.0 {
        return;
    }
    let (edge, clip, k) = (at.screen(), cv.clip(), at.k * WIDE / 360.0);
    let Edge((x0, y0, x1, y1), _) = edge;
    let first = (x0.floor() as i32).max(clip.x0);
    let n = ((x1.ceil() as i32).min(clip.x1) - first).max(0) as usize;
    let mut reads = Reads::new((px, w, h), k, [x0, y0], first, n);
    let (mut line, weight) = (vec![0; n], (over * 256.0).round() as u32);
    for y in (y0.floor() as i32).max(clip.y0)..(y1.ceil() as i32).min(clip.y1) {
        let (from, to, at) = (first, first + n as i32, y as usize * cv.w + first as usize);
        // (between its bends, and as large as the glass, it is in every row from side to side)
        if k >= 1.0 || edge.straight(y) && weight == 256 {
            let (left, right) = (cv.px[at], cv.px[at + n - 1]);
            if weight == 256 {
                reads.row(&mut cv.px[at..at + n], y, 256);
            } else {
                reads.row(&mut line, y, 256);
                blend::onto(&mut cv.px[at..at + n], &line, weight);
            }
            if k < 1.0 {
                let row = edge.row(y);
                for (x, was) in [(from, left), (to - 1, right)] {
                    let c = cv.px[at + (x - first) as usize];
                    cv.px[at + (x - first) as usize] = PICTURE | crate::mix(was, c, row.at(x)) & 0xFF_FFFF;
                }
            }
            continue;
        }
        let row = edge.row(y);
        reads.row(&mut line, y, 256);
        let (a, b) = row.whole();
        let (a, b) = if a < b { (a.clamp(from, to), b.clamp(from, to)) } else { (to, to) };
        (from..a).chain(b..to).for_each(|x| cv.blend(x, y, line[(x - first) as usize], row.at(x) * over));
        blend::onto(&mut cv.px[at + (a - first) as usize..at + (b - first) as usize], &line[(a - first) as usize..], weight);
    }
}

/// Black, but where a page lies over it whole.
pub fn black(cv: &mut Canvas, page: Option<Edge>) {
    let (clip, w) = (cv.clip(), cv.w);
    let Some(page) = page else { return cv.fill(clip, BLACK) };
    for y in clip.y0.max(0)..clip.y1 {
        let (a, b) = if page.straight(y) { page.row(y).whole() } else { (clip.x1, clip.x1) };
        for (from, to) in [(clip.x0, a.clamp(clip.x0, clip.x1)), (b.clamp(clip.x0, clip.x1), clip.x1)] {
            if from < to {
                crate::canvas::fill_u32(&mut cv.px[y as usize * w + from as usize..y as usize * w + to as usize], BLACK);
            }
        }
    }
}

/// `share` (0 to 1) of what is there goes into black.
pub fn darker(cv: &mut Canvas, at: Rect, share: f32) {
    let at = at.intersect(cv.clip());
    for y in at.y0..at.y1 {
        let row = y as usize * cv.w;
        blend::into(&mut cv.px[row + at.x0 as usize..row + at.x1 as usize], BLACK, (share.clamp(0.0, 1.0) * 256.0).round() as u32);
    }
}

// ------------------------------------------------------------------ made beside the loop

/// What is made of a picture: the phone in all its sizes, or as large as the glass.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Phone,
    Whole,
}
enum Made {
    Phone(Shown),
    Whole(Vec<Color>),
}
type Job = (String, Kind, Picture);
/// The phones that may be seen soon, by the names of their pictures, each made once on a thread of its own: a frame shows what is there.
#[derive(Default)]
pub struct Phones {
    all: HashMap<String, Shown>,
    /// One as large as the glass, for it to fill that.
    whole: Option<(String, Vec<Color>)>,
    /// What is being made; none waits for it but `finish`.
    asked: Vec<(String, Kind)>,
    works: Option<(Sender<Job>, Receiver<(String, Made)>)>,
    empty: Option<Shown>,
}
impl Phones {
    /// These are near; what is far is let go of. The ones that are not there yet are made.
    pub fn near(&mut self, names: &[String], pics: &HashMap<String, Picture>) {
        self.empty.get_or_insert_with(|| Shown::of(None));
        self.all.retain(|k, _| names.contains(k));
        for name in names {
            if let Some(pic) = pics.get(name).filter(|_| !self.all.contains_key(name)) {
                self.ask(name, Kind::Phone, pic);
            }
        }
    }
    /// This one may fill the glass soon.
    pub fn may_fill(&mut self, name: &str, pics: &HashMap<String, Picture>) {
        if let Some(pic) = pics.get(name).filter(|_| self.whole.as_ref().is_none_or(|w| w.0 != name)) {
            self.ask(name, Kind::Whole, pic);
        }
    }
    fn ask(&mut self, name: &str, kind: Kind, pic: &Picture) {
        if self.asked.iter().any(|a| a.0 == name && a.1 == kind) {
            return;
        }
        let (to, _) = self.works.get_or_insert_with(|| {
            let ((to, jobs), (made, from)) = (channel::<Job>(), channel());
            let work = move || {
                for (name, kind, pic) in jobs {
                    let one = match kind {
                        Kind::Phone => Made::Phone(Shown::of(Some(&pic))),
                        Kind::Whole => Made::Whole(pic.whole()),
                    };
                    if made.send((name, one)).is_err() {
                        return;
                    }
                }
            };
            let _ = std::thread::Builder::new().name("depth".into()).spawn(work);
            (to, from)
        });
        if to.send((name.into(), kind, pic.again())).is_ok() {
            self.asked.push((name.into(), kind));
        }
    }
    /// What was made since. True: something was.
    pub fn poll(&mut self) -> bool {
        let made: Vec<_> = self.works.as_ref().map_or(Vec::new(), |(_, from)| from.try_iter().collect());
        let any = !made.is_empty();
        made.into_iter().for_each(|m| self.has(m));
        any
    }
    fn has(&mut self, (name, made): (String, Made)) {
        let kind = if matches!(made, Made::Phone(_)) { Kind::Phone } else { Kind::Whole };
        self.asked.retain(|a| a.0 != name || a.1 != kind);
        match made {
            Made::Phone(shown) => drop(self.all.insert(name, shown)),
            Made::Whole(px) => self.whole = Some((name, px)),
        }
    }
    /// All that was asked for is there: for a page that opens on them at once.
    pub fn finish(&mut self) {
        while !self.asked.is_empty() {
            let Some(Ok(made)) = self.works.as_ref().map(|(_, from)| from.recv()) else { return };
            self.has(made);
        }
    }
    /// The phone with this picture, or one that is empty yet.
    pub fn get(&self, name: &str) -> Option<&Shown> {
        self.all.get(name).or(self.empty.as_ref())
    }
    pub fn whole(&self, name: &str) -> Option<&[Color]> {
        self.whole.as_ref().filter(|w| w.0 == name).map(|w| &w.1[..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with a picture on it: lines, and a patch at `at` of its height in `color`.
    fn picture(at: usize, color: Color) -> Picture {
        Picture::of((0..pics::W * pics::H).map(|i| {
            let (x, y) = (i % pics::W, i / pics::W);
            if (40..320).contains(&x) && (at..at + 120).contains(&y) { color } else if y % 40 < 3 || x % 60 < 2 { 0xFF20_3040 } else { 0xFFF0_F0F0 }
        }).collect())
    }
    fn black() -> Canvas {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), BLACK);
        cv
    }
    fn apart(a: &Canvas, b: &Canvas) -> f32 {
        let far = |p: &Color, q: &Color| (0..3).map(|n| (p >> (8 * n) & 255).abs_diff(q >> (8 * n) & 255)).sum::<u32>();
        a.px.iter().zip(&b.px[..]).map(|(p, q)| far(p, q) as f32).sum::<f32>() / a.px.len() as f32 / 3.0
    }
    const FIRST: Stand = Stand { cx: 180.0, top: 160.0, k: 1.0 };
    /// How one stands `d` places behind it.
    fn behind(d: f32) -> Stand {
        Stand { top: 160.0 - 21.0 * d + d * d, k: size(d), ..FIRST }
    }

    #[test]
    fn the_first_phone_is_dot_for_dot_the_one_that_stands_still() {
        let pic = picture(300, 0xFF10_8030);
        let (mut a, mut b) = (black(), black());
        phone(&mut a, &Shown::of(Some(&pic)), FIRST, Seen::default());
        pics::moving(&mut b, Some(&pic), 180.0, 160.0, WIDE, 1.0, 0.0, None, 0.0);
        assert!(apart(&a, &b) < 0.01, "{}", apart(&a, &b));
        let inside = |y: usize| &a.px[y * crate::W + 204..][..312];
        assert!((400..1000).all(|y| inside(y) == &b.px[y * crate::W + 204..][..312]), "its picture is the same dot for dot");
    }

    /// Where one rests behind another it is a picture of that very size, dot for dot, and not a larger one looked at between its dots.
    #[test]
    fn each_of_them_rests_as_a_picture_of_its_own_size() {
        let shown = Shown::of(Some(&picture(20, 0xFF10_8030)));
        for (n, wide) in [312, 276, 244, 216].into_iter().enumerate() {
            let at = behind(n as f32);
            assert_eq!((across(n as f32), at.top.fract(), shown.0[n].wide), (wide as f32, 0.0, wide), "whole dots");
            let mut cv = black();
            phone(&mut cv, &shown, at, Seen::default());
            let (left, top) = (360 - wide / 2, (at.top * SCALE) as usize);
            for y in 30..HEAD {
                assert_eq!(&cv.px[(top + y) * crate::W + left + 2..][..wide - 4], &shown.0[n].px[y * wide + 2..][..wide - 4], "{n}: row {y}");
            }
        }
    }

    /// From one place to the next no step of it is much larger than those beside it, also where one of its pictures takes over from another, and it lands without one.
    #[test]
    fn a_phone_that_comes_forward_never_jumps() {
        let shown = Shown::of(Some(&picture(20, 0xFF10_8030)));
        let at = |d: f32| {
            let mut cv = black();
            phone(&mut cv, &shown, behind(d), Seen { light: 0.62f32.powf(d), ..Seen::default() });
            cv
        };
        let steps: Vec<f32> = (0..=60).map(|n| n as f32 / 30.0).collect::<Vec<_>>().windows(2).map(|w| apart(&at(w[0]), &at(w[1]))).collect();
        for (n, w) in steps.windows(3).enumerate() {
            assert!(w[1] < 1.5 * w[0].max(w[2]) + 0.1, "step {n}: {w:?}");
        }
        // (between two pixels each is up to one level darker than it is)
        assert!(apart(&at(0.0001), &at(0.0)) < 0.2, "{}", apart(&at(0.0001), &at(0.0)));
    }

    /// Between two pixels, too, a phone's screen ends where its body begins: no line of it lies across the body.
    #[test]
    fn no_line_of_the_screen_lies_on_the_body() {
        let shown = Shown::of(None);
        for n in 0..40 {
            let at = FIRST.toward_glass(n as f32 * 0.013);
            let mut cv = black();
            phone(&mut cv, &shown, at, Seen::default());
            let Edge((x0, y0, x1, y1), _) = at.screen();
            let lit = |x: i32, y: i32| cv.px[y as usize * crate::W + x as usize] & 255 > 0x60;
            // (a column in the bend of each corner, over and under which there is body)
            for x in [x0 as i32 + 3, x1 as i32 - 4] {
                assert!((y0 as i32 - 8..y0 as i32 + 3).chain(y1 as i32 - 3..y1 as i32 + 8).all(|y| !lit(x, y)), "{at:?} at {x}");
            }
        }
    }

    /// Of one behind another only that is drawn which looks out over it, and what the one before it hides is as black as that is.
    #[test]
    fn nothing_is_seen_through_a_phone() {
        let shown = Shown::of(Some(&picture(20, 0xFF10_8030)));
        let mut both = black();
        phone(&mut both, &shown, behind(1.0), Seen { front: Some(FIRST.whole()), ..Seen::default() });
        let lit = |y: f32| (0..crate::W).filter(|x| both.px[(y * SCALE) as usize * crate::W + x] & 0xFF_FFFF != 0).count();
        assert!(lit(150.0) > 200 && [168.0, 200.0, 400.0].iter().all(|y| lit(*y) == 0), "{} {}", lit(150.0), lit(168.0));
    }

    #[test]
    fn as_large_as_the_glass_a_page_is_the_page() {
        let px: Vec<Color> = (0..crate::W * crate::H).map(|i| PICTURE | (i as u32).wrapping_mul(2_654_435_761) >> 8).collect();
        let mut cv = black();
        page(&mut cv, &px, FIRST.toward_glass(1.0), 1.0);
        assert!(cv.px[..] == px[..], "dot for dot");
        // in the phone's place it is where the phone's screen is
        let mut cv = black();
        page(&mut cv, &vec![0xFFFF_FFFF; px.len()], FIRST, 1.0);
        let lit = |x: usize, y: usize| cv.px[y * crate::W + x] & 255 > 200;
        assert!(!lit(203, 700) && lit(204, 700) && lit(515, 700) && !lit(516, 700) && !lit(360, 319) && lit(360, 320));
        // and what it hides is not drawn
        let (mut a, shown) = (black(), Shown::of(None));
        phone(&mut a, &shown, FIRST, Seen { front: Some(FIRST.screen()), ..Seen::default() });
        assert_eq!(a.px[700 * crate::W + 360] & 0xFF_FFFF, 0);
        assert_eq!(a.px[700 * crate::W + 204 - 11] & 0xFF_FFFF, LINE & 0xFF_FFFF, "the line round its body is");
    }

    #[test]
    fn the_phones_are_made_beside_the_loop_and_what_is_far_is_let_go_of() {
        let pics: HashMap<String, Picture> = [("a", 200), ("b", 500), ("c", 500)].map(|(n, y)| (n.to_string(), picture(y, 0xFF10_8030))).into();
        let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let mut phones = Phones::default();
        let empty = |p: &Phones, n: &str| p.get(n).is_some_and(|s| s.0[0].px[0] == EMPTY);
        phones.near(&names(&["a", "b", "a", "c", "late"]), &pics);
        assert!(empty(&phones, "a"), "it is empty until it is there");
        phones.finish();
        assert!(!empty(&phones, "a") && !empty(&phones, "c") && empty(&phones, "late"));
        phones.may_fill("b", &pics);
        phones.finish();
        assert!(phones.whole("b").is_some_and(|w| w.len() == crate::W * crate::H) && phones.whole("a").is_none());
        phones.near(&names(&["b"]), &pics);
        assert!(phones.all.len() == 1 && phones.asked.is_empty() && !phones.poll());
    }

    /// CLOCK=1 cargo test -p violet --release what_they_cost -- --nocapture
    #[test]
    fn what_they_cost() {
        if std::env::var_os("CLOCK").is_none() {
            return;
        }
        let shown = Shown::of(Some(&picture(300, 0xFF10_8030)));
        let mut cv = black();
        let mut clock = |name: &str, draw: &mut dyn FnMut(&mut Canvas)| {
            // (a fast one of many: the machine has other work, too)
            let mut all: Vec<f64> = (0..200).map(|_| {
                let t = std::time::Instant::now();
                draw(&mut cv);
                t.elapsed().as_secs_f64() * 1000.0
            }).collect();
            all.sort_by(f64::total_cmp);
            println!("{name}: {:.3} ms, the middle one {:.3}", all[20], all[100]);
        };
        clock("black", &mut |cv| cv.fill(Rect::new(0, 184, 720, 1080), BLACK));
        clock("the first, at rest", &mut |cv| phone(cv, &shown, FIRST, Seen::default()));
        clock("on its way down", &mut |cv| phone(cv, &shown, Stand { top: 240.3, ..FIRST }, Seen { foot: [516.0, 540.0], ..Seen::default() }));
        for d in [0.5f32, 1.0, 1.5, 3.0] {
            clock(&format!("{d} behind"), &mut |cv| phone(cv, &shown, behind(d), Seen { light: 0.5, front: Some(if d < 1.0 { Stand { top: 350.0, ..FIRST } } else { behind(d - 1.0) }.whole()), ..Seen::default() }));
        }
        let px = vec![0xFF80_8080; crate::W * crate::H];
        for far in [0.98, 0.7, 0.3] {
            clock(&format!("a page, {far} of the glass"), &mut |cv| page(cv, &px, FIRST.toward_glass(far), if far > 0.5 { 1.0 } else { 0.5 }));
        }
        let t = std::time::Instant::now();
        let pic = picture(300, 0xFF10_8030);
        (0..10).for_each(|_| drop(Shown::of(Some(&pic))));
        println!("one made: {:.2} ms", t.elapsed().as_secs_f64() * 100.0);
    }
}
