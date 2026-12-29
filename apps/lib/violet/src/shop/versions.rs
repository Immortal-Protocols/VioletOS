//! The versions of an app, on a page of their own, the same in the App Store and in My Violet. All its downloads are the one large figure at its head; under it stand the versions, the newest
//! first, each in a row of two lines: its number, and the day it came. At the row's end stands how often it was fetched, one figure under the other, and beside its number the one that is on the
//! phone has a check. (The owner, 27 December, late, of the rows with a key and a paragraph in each: "redesign this versions and downloads button … its page is super ugly".)
//!
//! No row has a key in it. Touched, one opens where it stands (`Opens`): the others make room, and in it what is new gets clear, and under that the one key that brings this version, if it is
//! another than the phone's. Touched again it closes, and so it does when another one opens. The newest is open from the start if it says something new.
//!
//! An application says what there is (`Versions`), what a touch does (`hit`), and brings `Opens` on from picture to picture, which also says where the page goes, so that all of a row that opens
//! is to be seen. What nobody knows is left out: without a download anybody has counted there is no figure.
use super::{
    page::{El, Page},
    parts::{self as p, There, INK, SOFT, SOFT_TILE, TW, TX, W, X},
    product::Act,
};
use crate::{
    faceplate::{self as fp, spring::{spring, Motion}, studio as st, tokens::Spring, touch::Pressed, Typography, SCALE},
    Canvas,
};
use std::time::Instant;

/// One of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Version {
    /// "Version 1.2"; no two of an app have the same.
    pub name: String,
    /// The day it came, or what there is to say instead: "Newer than 1.2".
    pub day: String,
    /// How often it was fetched; empty: nobody knows.
    pub got: String,
    /// It is the one on the phone.
    pub here: bool,
    /// What is new in it, and what the key says that brings it. Without either there is nothing to open.
    pub news: String,
    pub key: &'static str,
}
impl Version {
    pub fn opens(&self) -> bool {
        !self.news.is_empty() || !self.key.is_empty()
    }
}

/// What there is to say of all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Versions {
    /// The app's name.
    pub app: String,
    /// All its downloads, and the line under that figure.
    pub all: Option<(String, String)>,
    pub rows: Vec<Version>,
    /// What is the matter with the figures: they are not of today.
    pub notes: Vec<String>,
}

/// A row opens and closes on this one, and gets there by no less than so much of its way in a second: a pixel in every picture.
const TURNS: Spring = spring(0.36, 1.0);
const LEAST: f32 = 0.36;
/// What is in it comes when so much of the way is done, and is clear at the end of it.
const COMES: f32 = 0.35;
const BLUR: f32 = 5.0;

/// What stands in a row begins so far under its top, and ends so far over its foot; what is new begins `APART` under its day, the key twice as far under that.
const OVER: f32 = p::OVER;
const LINE: f32 = 20.0;
const APART: f32 = 8.0;
/// The key in a row is the one that ends other rows (parts.rs `pill`), under the words and on their column.
const KEY_H: f32 = 40.0;
const CHECK: f32 = 18.0;

/// A row as it stands now (page.rs `El::Version`).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub day: String,
    pub got: String,
    pub here: bool,
    pub news: Vec<String>,
    /// How far it is open.
    pub there: f32,
}
/// The key in it (page.rs `El::Bring`): so much of it is uncovered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bring {
    pub word: &'static str,
    there: f32,
    room: f32,
}

/// How high a row is that is open, and where the key in it begins.
fn open_to(news: usize, key: bool) -> (f32, f32) {
    let words = OVER + 2.0 * LINE + if news > 0 { APART + LINE * news as f32 } else { 0.0 };
    if key { (words + 2.0 * APART + KEY_H + OVER, words + 2.0 * APART) } else { (words + OVER, words) }
}

/// Which of them is open, and how far: one at a time.
#[derive(Clone, Debug, Default)]
pub struct Opens {
    /// Somebody has touched one: until then it is the first, if that says something.
    touched: bool,
    on: Option<String>,
    /// Those that are open or on their way.
    ways: Vec<(String, Motion)>,
    /// How far down the page was as one was touched, and where it goes with it.
    along: Option<(f32, f32)>,
}

impl Opens {
    fn first(rows: &[Version]) -> Option<&str> {
        rows.first().filter(|v| !v.news.is_empty()).map(|v| v.name.as_str())
    }
    /// How far version `name` is open, 0 to 1.
    fn there(&self, rows: &[Version], name: &str) -> f32 {
        if !self.touched {
            return if Opens::first(rows) == Some(name) { 1.0 } else { 0.0 };
        }
        self.ways.iter().find(|w| w.0 == name).map_or(0.0, |w| w.1.value.clamp(0.0, 1.0))
    }
    /// The one that is open, or on its way there.
    pub fn on<'a>(&'a self, rows: &'a [Version]) -> Option<&'a str> {
        if self.touched { self.on.as_deref() } else { Opens::first(rows) }
    }
    /// Row `n` was touched, on a page `view` high that is `off` down: it opens, or closes, and the one that was open closes. For whoever wants nothing to move (`still`) that is so at once, and this is how far down
    /// the page is then.
    pub fn touch(&mut self, f: &Typography, it: &Versions, n: usize, [off, view]: [f32; 2], now: Instant, still: bool) -> Option<f32> {
        let rows = &it.rows[..];
        let row = rows.get(n).filter(|v| v.opens())?;
        if !std::mem::replace(&mut self.touched, true) {
            self.on = Opens::first(rows).map(String::from);
            self.ways = self.on.iter().map(|name| (name.clone(), Motion::at(1.0))).collect();
        }
        self.on = Some(row.name.clone()).filter(|name| self.on.as_ref() != Some(name));
        if self.ways.iter().all(|w| w.0 != row.name) {
            self.ways.push((row.name.clone(), Motion::at(0.0)));
        }
        for (name, way) in &mut self.ways {
            let to = if self.on.as_ref() == Some(name) { 1.0 } else { 0.0 };
            if still { way.set(to) } else { way.aim_at(to, now) }
        }
        self.ways.retain(|w| w.1.moving() || w.1.value > 0.0);
        let to = self.sees(f, it, off, view);
        self.along = Some((off, to)).filter(|_| !still && (to - off).abs() > 0.5);
        still.then_some(to)
    }
    /// One picture further. None: nothing moves. Else how far down the page is with it, if it goes along.
    pub fn step(&mut self, now: Instant) -> Option<Option<f32>> {
        if !self.moving() {
            self.along = None;
            return None;
        }
        self.ways.iter_mut().for_each(|w| w.1.advance_evenly(now, &TURNS, LEAST));
        self.ways.retain(|w| w.1.moving() || w.1.value > 0.0);
        Some(self.along.map(|(from, to)| from + (to - from) * self.way()))
    }
    /// A finger has the page: it is where that takes it.
    pub fn lets_go(&mut self) {
        self.along = None;
    }
    pub fn moving(&self) -> bool {
        self.ways.iter().any(|w| w.1.moving())
    }
    /// How far down a page `view` high has to be, that is `off` down now, so that the row that opens is in sight once it has.
    fn sees(&self, f: &Typography, it: &Versions, off: f32, view: f32) -> f32 {
        let ends = Opens { ways: self.on(&it.rows).into_iter().map(|name| (name.to_string(), Motion::at(1.0))).collect(), ..self.clone() };
        let page: Page<Act, ()> = page(f, it, &ends, &|act| act);
        let Some(row) = page.put.iter().find(|q| matches!(&q.el, El::Version(v) if Some(v.name.as_str()) == self.on(&it.rows))) else { return off.min(page.max()) };
        off.max(row.y + row.h + UNDER_IT - view).min(row.y - p::BELOW).clamp(0.0, page.max())
    }
    /// How far the row that opens last is on its way: with it the page goes to where `sees` says.
    fn way(&self) -> f32 {
        self.on.as_ref().and_then(|on| self.ways.iter().find(|w| w.0 == *on)).map_or(1.0, |w| w.1.value.clamp(0.0, 1.0))
    }
}
/// So much of the page is to be seen under a row that has opened.
const UNDER_IT: f32 = 28.0;

/// The page: `hit` says what a touch is there, a row or the key in one by its place.
pub fn page<H: Copy, O>(f: &Typography, it: &Versions, open: &Opens, hit: &dyn Fn(Act) -> H) -> Page<H, O> {
    let mut page = Page::new(800.0, true);
    page.head("Versions", &it.app);
    if let Some((figure, line)) = &it.all {
        let top = page.height;
        page.at(X, top, W, 64.0, El::Big(figure.clone(), ""), None);
        page.at(X, top + 68.0, W, 20.0, El::Centre(line.clone(), SOFT), None);
        page.height = top + st::FIGURE_H + st::APART;
    }
    let mut at = page.height;
    for (n, v) in it.rows.iter().enumerate() {
        let there = open.there(&it.rows, &v.name);
        let news = if v.news.is_empty() { Vec::new() } else { p::pretty(f, &v.news, TW - 2.0 * st::IN) };
        let (opened, key_at) = open_to(news.len(), !v.key.is_empty());
        // (each edge on a whole pixel, worked out from where it is exactly: while one closes and another opens the rows under them go one way)
        let from = at + if n > 0 { p::GAP } else { 0.0 };
        at = from + st::ROW_H + (opened - st::ROW_H) * there;
        let (y, high) = (fp::snap(from), fp::snap(at) - fp::snap(from));
        page.at(TX, y, TW, high, El::Version(Box::new(Row { name: v.name.clone(), day: v.day.clone(), got: v.got.clone(), here: v.here, news, there })), v.opens().then(|| hit(Act::Row(n as u8))));
        if there > 0.0 && !v.key.is_empty() && high > key_at {
            // (it is touched once it stands there)
            page.at(TX + st::IN, y + key_at, p::pill_width(f, v.key), KEY_H, El::Bring(Bring { word: v.key, there: comes(there), room: high - key_at }), (there > 0.9).then(|| hit(Act::Take(n as u8))));
        }
    }
    page.height = fp::snap(at);
    // (in one line, if they fit into one)
    let one = it.notes.join(". ");
    let notes = if f.width(p::body(), &one) <= TW - 2.0 * st::IN { vec![one] } else { it.notes.clone() };
    for (n, note) in notes.into_iter().filter(|n| !n.is_empty()).enumerate() {
        page.add(if n == 0 { 20.0 } else { 0.0 }, 20.0, El::Centre(note, SOFT), None);
    }
    page.height += 40.0;
    page
}
/// How much of what is in a row is there when the row is so far open.
fn comes(there: f32) -> f32 {
    fp::spring::smoothstep(COMES, 1.0, there)
}

impl Row {
    pub(super) fn draw(&self, cv: &mut Canvas, f: &Typography, [x, y, w, h]: [f32; 4], down: f32) {
        st::tile(cv, x, y, w, h, st::pressed_fill(st::TILE, st::PRESSED, down));
        let (left, mut right) = (x + st::IN, x + w - st::IN);
        if !self.got.is_empty() {
            f.label_end(cv, p::body(), &self.got, right, y + st::ROW_H / 2.0 - LINE / 2.0, SOFT_TILE);
            right -= f.width(p::body(), &self.got) + 12.0;
        }
        if self.here {
            right -= CHECK + 4.0;
            let after = fp::snap(f.width(p::body(), &self.name).min(right - left));
            p::icon(cv, "check", left + after + 4.0, y + OVER + (LINE - CHECK) / 2.0, CHECK, 1.6, INK);
        }
        p::words(cv, f, &self.name, left, y + OVER, right - left, INK);
        p::words(cv, f, &self.day, left, y + OVER + LINE, right - left, SOFT_TILE);
        let seen = comes(self.there);
        if seen <= 0.0 || self.news.is_empty() {
            return;
        }
        // (the row uncovers it as it grows)
        let clip = cv.clip();
        cv.set_clip(clip.intersect(st::rect(x, y, w, h)));
        for (n, line) in self.news.iter().enumerate() {
            p::clear(cv, f, p::body(), line, left, y + OVER + 2.0 * LINE + APART + LINE * n as f32, INK, There::clear(seen, BLUR));
        }
        cv.set_clip(clip);
    }
}
impl Bring {
    pub(super) fn draw(&self, cv: &mut Canvas, f: &Typography, [x, y, w, h]: [f32; 4], pressed: Pressed) {
        let clip = cv.clip();
        cv.set_clip(clip.intersect(st::rect(x, y, w, self.room.min(h))));
        let (left, top, wide, high) = pressed.rect(x, y, w, h);
        cv.round_rect(st::rect(left, top, wide, high), high / 2.0 * SCALE, crate::mix(st::TILE, st::pressed_fill(p::PILL, p::PILL_DOWN, pressed.tone), self.there));
        p::clear(cv, f, p::body(), self.word, x + h / 2.0, y + (h - LINE) / 2.0, INK, There::clear(self.there, BLUR));
        cv.set_clip(clip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{faceplate::look, shop::page::Pen};
    use std::collections::HashMap;

    type P = Page<Act, ()>;
    /// The page stands at its beginning, and has all of the glass.
    const TOP: [f32; 2] = [0.0, 800.0];

    fn held() -> impl Drop {
        let held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        held
    }
    fn draw(page: &P, off: f32, dark: bool) -> Canvas {
        let (f, none) = (Typography::load(), HashMap::new());
        let pen = Pen { f: &f, pics: &none, t: 9.0, still: true, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Default::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false };
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.in_the_dark(dark);
        pen.page(&mut cv, page, off, Act::Back, (&[], 0.0));
        cv
    }
    fn past() -> Versions {
        let version = |name: &str, day: &str, got: &str, news: &str, key: &'static str| Version { name: name.into(), day: day.into(), got: got.into(), news: news.into(), key, here: key.is_empty() };
        Versions {
            app: "Sunslip".into(),
            all: Some(("1,204".into(), "downloads".into())),
            rows: vec![
                version("Version 1.2", "20 December", "803", "The glider leans into its turns, and its shadow runs along under it.", ""),
                version("Version 1.1", "11 December", "221", "It begins slower, so that one has learned it after one flight.", "Go back to this"),
                version("Version 1.0", "2 December", "180", "", "Go back to this"),
                Version { name: "Version 0.9".into(), day: "1 December".into(), got: "0".into(), ..Version::default() },
            ],
            notes: Vec::new(),
        }
    }
    fn of(it: &Versions, open: &Opens) -> P {
        page(&Typography::load(), it, open, &|act| act)
    }
    fn tops(page: &P) -> Vec<(f32, f32)> {
        page.put.iter().filter(|q| matches!(q.el, El::Version(_))).map(|q| (q.y, q.h)).collect()
    }

    /// The newest is open from the start, for it says what is new; another one opens where it is touched, and that one closes. One is open at a time, touched again it closes, and one that
    /// has nothing to say cannot be touched.
    #[test]
    fn one_version_is_open_at_a_time() {
        let _held = held();
        let (f, it, mut open, now) = (Typography::load(), past(), Opens::default(), crate::frame::time());
        assert_eq!((open.on(&it.rows), tops(&of(&it, &open))), (Some("Version 1.2"), vec![(232.0, 128.0), (364.0, 80.0), (448.0, 80.0), (532.0, 80.0)]));
        open.touch(&f, &it, 1, TOP, now, true);
        assert_eq!((open.on(&it.rows), tops(&of(&it, &open))), (Some("Version 1.1"), vec![(232.0, 80.0), (316.0, 184.0), (504.0, 80.0), (588.0, 80.0)]));
        let page = of(&it, &open);
        // (its key stands on the column of the words, and a finger gets 52 there)
        let key = page.put.iter().find(|q| matches!(q.el, El::Bring(_))).map(|q| (q.x, q.y, q.h)).unwrap();
        assert_eq!((key, [440.0, 460.0, 485.0].map(|y| page.hit(90.0, y - 5.0, 0.0, Act::Back).map(|h| h.0))), ((32.0, 440.0, 40.0), [Some(Act::Take(1)); 3]));
        assert_eq!([250.0, 330.0, 520.0, 600.0].map(|y| page.hit(180.0, y, 0.0, Act::Back).map(|h| h.0)), [Some(Act::Row(0)), Some(Act::Row(1)), Some(Act::Row(2)), None]);
        open.touch(&f, &it, 3, TOP, now, true);
        assert_eq!(open.on(&it.rows), Some("Version 1.1"), "it says nothing: nothing happens");
        open.touch(&f, &it, 1, TOP, now, true);
        assert_eq!((open.on(&it.rows), tops(&of(&it, &open))[3]), (None, (484.0, 80.0)));
        // nobody knows any downloads: no figure, and one that says nothing new is not open
        let few = Versions { all: None, rows: it.rows[2..].to_vec(), ..it.clone() };
        assert_eq!((Opens::default().on(&few.rows), tops(&of(&few, &Opens::default()))[0]), (None, (112.0, 80.0)));
    }

    /// (The owner, 27 December: "before settling, icons and text shift position by a few pixels".) A row that opens while another closes, picture by picture: each row under them is the same
    /// picture moved by whole pixels, one way and evenly; the words in the one that opens are on their pixels from the first picture they are seen in; and the last picture is the one at rest.
    #[test]
    fn nothing_jumps_when_a_version_opens() {
        let _held = held();
        let (f, it, mut open, begin) = (Typography::load(), past(), Opens::default(), crate::frame::time());
        let rest = draw(&of(&it, &open), 0.0, false);
        let last_row = |page: &P| tops(page)[3].0;
        open.touch(&f, &it, 1, TOP, begin, false);
        let (mut at, mut steps, mut n) = (last_row(&of(&it, &open)), Vec::new(), 0u64);
        let foot = |y: f32| st::rect(8.0, y, 344.0, 80.0);
        let was = at;
        let mut last = Canvas::new(crate::W, crate::H);
        let words = |top: f32| st::rect(30.0, top + 66.0, 300.0, 44.0);
        // how it is at rest in the end
        let mut ends = open.clone();
        ends.step(begin + std::time::Duration::from_secs(5));
        let end = draw(&of(&it, &ends), 0.0, false);
        let dark = |cv: &Canvas, r: crate::Rect| -> Vec<(i32, i32)> {
            let deep = |x: i32, y: i32| (st::TILE & 255) as i32 - (cv.get(x, y) & 255) as i32;
            let all: Vec<_> = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).collect();
            let most = all.iter().map(|(x, y)| deep(*x, *y)).max().unwrap();
            all.into_iter().filter(|(x, y)| deep(*x, *y) * 3 > most * 2).collect()
        };
        loop {
            n += 1;
            let moves = open.step(begin + std::time::Duration::from_micros(16_667 * n)).is_some();
            let page = of(&it, &open);
            let (cv, y) = (draw(&page, 0.0, false), last_row(&page));
            let by = ((y - was) * 2.0).round() as i32;
            assert_eq!(crate::still::differs(&rest, foot(was), &cv, (0, by)), None, "picture {n}: the row under it is another picture");
            steps.push(y - at);
            // (hardly out of focus any more: the words are on the pixels they end on)
            if open.way() > 0.93 {
                let top = tops(&page)[1].0;
                let (now, then) = (dark(&cv, words(top)), dark(&end, words(tops(&of(&it, &ends))[1].0)));
                let mid = |all: &[(i32, i32)]| (all.iter().map(|p| p.0).sum::<i32>() as f32 / all.len() as f32, all.iter().map(|p| p.1).sum::<i32>() as f32 / all.len() as f32);
                let ((ax, ay), (bx, by)) = (mid(&now), mid(&then));
                let moved = (tops(&of(&it, &ends))[1].0 - top) * 2.0;
                assert!((ax - bx).abs() < 0.6 && (ay + moved - by).abs() < 0.6, "picture {n}: the words are beside their place: {ax} {ay} for {bx} {by}");
            }
            at = y;
            if !moves || !open.moving() {
                last.copy_rows(&cv, 0, crate::H as i32);
                break;
            }
            assert!(n < 60, "it comes to rest");
        }
        assert!((18..45).contains(&n) && steps.iter().all(|s| *s >= 0.0) && steps.windows(2).all(|w| (w[1] - w[0]).abs() < 4.0), "{n}: {steps:?}");
        assert!(steps.iter().rev().take(3).all(|s| *s <= 0.5), "it gets there softly: {steps:?}");
        assert!(last.px[..] == end.px[..], "the last picture of the way is the one at rest");
    }

    /// A row far down opens, and the page goes along with it so far that all of it is to be seen: up, never back, and there as the row is. One that is in sight already moves nothing, a finger that comes takes the
    /// page away from it, and whoever wants nothing to move is there at once.
    #[test]
    fn a_version_that_opens_is_to_be_seen() {
        let _held = held();
        let f = Typography::load();
        let mut it = past();
        it.rows.extend((0..9).map(|n| Version { name: format!("Version 0.{n}"), day: "1 November".into(), key: "Go back to this", news: "Something else.".into(), ..Version::default() }));
        let now = crate::frame::time();
        let after = |ms: u64| now + std::time::Duration::from_millis(ms);
        let mut open = Opens::default();
        assert_eq!((open.touch(&f, &it, 1, TOP, now, false), open.step(after(50))), (None, Some(None)), "it is in sight");
        open = Opens::default();
        assert_eq!(open.touch(&f, &it, 7, [60.0, 800.0], now, false), None);
        let (mut was, mut n) = (60.0, 0);
        while let Some(at) = open.step(after(16 * n)) {
            let at = at.expect("the page goes along");
            assert!(at >= was && at - was < 40.0, "{was} {at}");
            (was, n) = (at, n + 1);
        }
        let (y, h) = tops(&of(&it, &open))[7];
        assert_eq!((y + h - was, open.on(&it.rows)), (772.0, Some("Version 0.3")), "all of it, and a little under it");
        // from far down: never under the head
        assert_eq!(open.sees(&f, &it, 900.0, 800.0), (y - p::BELOW).min(of(&it, &open).max()));
        open = Opens::default();
        open.touch(&f, &it, 7, [60.0, 800.0], now, false);
        open.step(after(32));
        open.lets_go();
        assert_eq!(open.step(after(64)), Some(None));
        assert_eq!(Opens::default().touch(&f, &it, 7, [60.0, 800.0], now, true), Some(was));
    }

    /// VERSIONS_SHOTS=DIR writes what the page looks like, and a row that opens picture by picture.
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("VERSIONS_SHOTS") else { return };
        let _held = held();
        let save = |name: &str, cv: &Canvas| {
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/versions-{name}.ppm"), out).unwrap();
        };
        let (f, it) = (Typography::load(), past());
        for dark in [false, true] {
            let tail = if dark { "-dark" } else { "" };
            let mut open = Opens::default();
            save(&format!("first{tail}"), &draw(&of(&it, &open), 0.0, dark));
            open.touch(&f, &it, 1, TOP, crate::frame::time(), true);
            save(&format!("other{tail}"), &draw(&of(&it, &open), 0.0, dark));
        }
        let (mut open, begin) = (Opens::default(), crate::frame::time());
        open.touch(&f, &it, 1, TOP, begin, false);
        for n in 0..36u64 {
            open.step(begin + std::time::Duration::from_micros(16_667 * n));
            save(&format!("film-{n:02}"), &draw(&of(&it, &open), 0.0, false));
        }
    }
}
