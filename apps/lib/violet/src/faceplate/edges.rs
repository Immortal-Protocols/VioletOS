//! The soft edges (version 22, plain since version 26): what scrolls goes softly out of sight under what stands at the head and at the foot of a page. The page's own ground lies over it, a little at first and
//! more towards the glass: light on a light page, dark on a dark one.
//!
//! An application draws what scrolls over all of its page, to the glass at both ends, and then, before anything that stands still:
//!
//! ```ignore
//! let soft = edges::Page::new().head(88.0, off).foot(732.0, most - off).under(cv); // what stands at the head ends at 88, the highest thing at the foot begins at 732
//! // … what scrolls …
//! soft.lay(cv);
//! ```
//!
//! Who draws the whole of an edge each time may say only `edges::head(cv, 88.0, off)` and `edges::foot(cv, 732.0, most - off)` after what scrolls.
//!
//! **One share of the ground for a row, and nothing else.** What scrolls was out of focus there as well at first, as on the iPhone. The owner, 28 December, with it in the hand: "top edge universally on the complete OS always runs
//! into some glitches and flashes", and then: "instead of this top edge blur, which seems to run into issues, let's start with a progressive darker or progressive light gradient for the top, like iOS on iPhone does it, and make sure
//! it doesn't reach in too much". So a row needs no neighbour, no second picture of the page and no copy of one: it is drawn with what scrolls, into the same picture, and can be no picture late. A part is exactly the whole.
//!
//! **Its course** (`BACK`) is the iPhone's, read off iOS 27 row by row, and half as long: from the glass to `HEAD_TIME` where only the time stands. What scrolls is sharp now, so behind the time there is more of the ground than on the
//! iPhone (`GROUND_THERE`), or its letters and the figures of the time would be one tangle. It has no corner at either end and is even nowhere on a page with only the time: over a dark picture that is a grey bar with an end. It is
//! never a wall either ("too harsh and brutal", of one that hid all of it down to a line).
use super::{studio::GROUND, SCALE};
use crate::{canvas::blend_slice_w, Canvas, Color, Rect};

/// Where the line with the time and the charge ends: the head of a page on which nothing else stands there.
pub const TIME: f32 = 36.0;
/// From the glass to here (points) the ground gets less, where only the time stands: from there on the page is itself. So far down the edge of such a page reaches.
const LONG: f32 = 58.0;
pub const TIME_LOW: f32 = LONG;
/// Under a head's keys, wherever they end, the page is itself so far below them, and the way is as long.
const AFTER: f32 = 13.0;
/// At the foot the page is itself down to so far before what stands there, and the way is as long.
pub const BEFORE: f32 = 12.0;
/// So much of the ground there is at the glass.
const THERE: f32 = 0.90;
/// The way back, from there (0) to where the page is itself (1): how much of the page that was missing is there again. The iPhone's, each step a little later (`t` to the power of 1 / 1.13): so two thirds of it are the ground at the foot of
/// the figures of the time, a third 12 points under them.
const BACK: [(f32, f32); 16] = [(0.0, 0.0), (0.158, 0.03), (0.235, 0.06), (0.309, 0.1), (0.381, 0.154), (0.451, 0.225), (0.52, 0.317), (0.588, 0.42), (0.654, 0.545), (0.72, 0.675), (0.785, 0.8), (0.85, 0.895), (0.881, 0.935), (0.914, 0.967), (0.961, 0.993), (1.0, 1.0)];
/// It is all there once so much of the page has gone under it.
const APPEARS: f32 = 16.0;
/// What ends by itself (`head_ends`) goes through all of it in so many points.
const ENDS: f32 = 40.0;

/// What stands at the two ends of a page that scrolls.
#[derive(Clone, Copy, Default)]
pub struct Page {
    head: Option<[f32; 2]>,
    /// All of the head's course lies before its bar, and what is over that is not touched (`head_ends`).
    ends: bool,
    foot: Option<[f32; 3]>,
    ground: Option<Color>,
}

/// The edge at the head of a page on the system's ground: what stands there ends at `bar` (points from the top), and the page is scrolled by `off`.
pub fn head(cv: &mut Canvas, bar: f32, off: f32) {
    Page::new().head(bar, off).over(cv);
}
/// The edge at its foot: the highest thing that stands there begins at `bar`, and so much of the page (`left`) is still below what is seen.
pub fn foot(cv: &mut Canvas, bar: f32, left: f32) {
    Page::new().foot(bar, left).over(cv);
}
/// The same on another ground (her pages are black).
pub fn head_on(cv: &mut Canvas, bar: f32, off: f32, ground: Color) {
    Page::new().head(bar, off).on(ground).over(cv);
}
pub fn foot_on(cv: &mut Canvas, bar: f32, left: f32, ground: Color) {
    Page::new().foot(bar, left).on(ground).over(cv);
}

/// How much of an edge there is when so much of the page has gone under it.
pub fn there(gone: f32) -> f32 {
    super::spring::smoothstep(0.0, APPEARS, gone)
}

impl Page {
    pub fn new() -> Self {
        Self::default()
    }
    /// What stands at the head ends at `bar`; the page is scrolled by `off`.
    pub fn head(mut self, bar: f32, off: f32) -> Self {
        (self.head, self.ends) = (Some([bar, there(off)]), false);
        self
    }
    /// The same for a place in the middle of a page, where something stands over what scrolls but does not hide it (Violet's ring, over what is said): by `bar` all of it is out of sight. It
    /// is the same course over `ENDS` points before that; what is over `bar` is left alone, and nothing that scrolls may be drawn there.
    pub fn head_ends(mut self, bar: f32, off: f32) -> Self {
        (self.head, self.ends) = (Some([bar, there(off)]), true);
        self
    }
    /// The highest thing at the foot begins at `bar`; so much of the page is still below what is seen.
    pub fn foot(self, bar: f32, left: f32) -> Self {
        self.foot_to(bar, f32::MAX, left)
    }
    /// The same where the glass ends at `low` for the page: something stands there from side to side (a keyboard).
    pub fn foot_to(mut self, bar: f32, low: f32, left: f32) -> Self {
        self.foot = Some([bar, low, there(left)]);
        self
    }
    /// The same, and so much of it (0 to 1), whatever is still below.
    pub fn foot_there(mut self, bar: f32, there: f32) -> Self {
        self.foot = Some([bar, f32::MAX, there]);
        self
    }
    pub fn on(mut self, ground: Color) -> Self {
        self.ground = Some(ground);
        self
    }

    /// The two edges on a canvas so many pixels wide and high, none where there is none now.
    fn bands(&self, w: usize, h: usize) -> [Option<Band>; 2] {
        let high = h as f32 / SCALE;
        // `whole`: there is as much of the ground there as there is at all; `clear`: none; `glass`: where the page ends
        let band = |whole: f32, clear: f32, glass: f32, there: f32| {
            let (a, b) = (clear.min(glass).max(0.0), clear.max(glass).min(high));
            (there > 0.0 && b > a).then(|| Band { whole: whole * SCALE, clear: clear * SCALE, there, on: Rect::new(0, (a * SCALE).floor() as i32, w as i32, (b * SCALE).ceil() as i32) })
        };
        let head = self.head.and_then(|[bar, there]| {
            if self.ends {
                // (where it ends by itself nothing at all is left)
                return band(bar, bar + ENDS, bar, there);
            }
            let clear = LONG.max(bar + AFTER);
            band(clear - LONG, clear, 0.0, there * THERE)
        });
        let foot = self.foot.and_then(|[bar, low, there]| {
            let clear = bar - BEFORE;
            band(clear + LONG, clear, low.min(high), there * THERE)
        });
        [head, foot]
    }

    /// The rows between its two edges (points), in which what scrolls is as it is.
    pub fn clear(&self) -> (f32, f32) {
        let [head, foot] = self.bands(crate::W, crate::H).map(|b| b.map(|b| b.on));
        (head.map_or(0.0, |r| r.y1 as f32 / SCALE), foot.map_or(crate::H as f32 / SCALE, |r| r.y0 as f32 / SCALE))
    }

    /// Before what scrolls is drawn: what the canvas is clipped to now is what `lay` goes over.
    pub fn under(self, cv: &mut Canvas) -> Soft {
        Soft { page: self, clip: cv.clip() }
    }
    /// Over what scrolls, within what the canvas is clipped to.
    pub fn over(self, cv: &mut Canvas) {
        let (clip, ground) = (cv.clip(), self.ground.unwrap_or_else(|| cv.toned(GROUND)));
        for band in self.bands(cv.w, cv.h).iter().flatten() {
            let part = clip.intersect(band.on);
            if part.is_empty() {
                continue;
            }
            for y in part.y0..part.y1 {
                let at = y as usize * cv.w;
                blend_slice_w(&mut cv.px[at + part.x0 as usize..at + part.x1 as usize], ground, band.ground(y));
            }
        }
    }
}

/// `page` where there is an edge at all: for an application that has other looks as well.
pub fn when(on: bool, page: Page, cv: &mut Canvas) -> Option<Soft> {
    on.then(|| page.under(cv))
}

/// The edges of a page whose scrolling part is being drawn.
#[must_use = "once what scrolls is drawn, `lay` it"]
pub struct Soft {
    page: Page,
    clip: Rect,
}
impl Soft {
    pub fn lay(self, cv: &mut Canvas) {
        cv.set_clip(self.clip);
        self.page.over(cv);
    }
}

/// One edge: from where to where the ground gets less (device pixels), how much of it there is at the most, and what it lies on.
struct Band {
    whole: f32,
    clear: f32,
    there: f32,
    on: Rect,
}
impl Band {
    /// How much of row `y` is the ground (256ths).
    fn ground(&self, y: i32) -> u32 {
        let t = (y as f32 + 0.5 - self.whole) / (self.clear - self.whole);
        let k = BACK.partition_point(|p| p.0 <= t);
        let back = match (k, BACK.get(k)) {
            (0, _) => 0.0,
            (_, None) => 1.0,
            (_, Some(b)) => {
                let a = BACK[k - 1];
                a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
            }
        };
        ((1.0 - back) * self.there * 256.0).round() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page nobody could draw: every pixel is another colour, the same ones each time.
    fn noise(w: usize, h: usize) -> Canvas {
        let mut cv = Canvas::new(w, h);
        let mut n = 0x9E37_79B9u32;
        for p in cv.px.iter_mut() {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *p = 0xFF00_0000 | (n >> 8);
        }
        cv
    }
    fn copy(of: &Canvas) -> Canvas {
        let mut cv = Canvas::new(of.w, of.h);
        cv.px.copy_from_slice(&of.px);
        cv
    }

    /// The ground at the head gets less in the iPhone's course: how much of what was missing is there again, row by row, read off a picture of iOS 27 (what is left of black on white from its 42nd to its 155th point). It is half as long, and
    /// there is more of it: from the glass to 58 where only the time stands, and to 13 under a head's keys.
    #[test]
    fn the_head_goes_as_the_iphone_s_does() {
        const BLACK: [(f32, f32); 14] = [(44.0, 149.0), (52.0, 148.0), (60.0, 145.0), (68.0, 140.0), (76.0, 133.0), (84.0, 124.0), (92.0, 111.0), (100.0, 96.0), (108.0, 77.0), (116.0, 58.0), (124.0, 39.0), (132.0, 22.0), (140.0, 10.0), (148.0, 2.0)];
        for (bar, clear) in [(TIME, 58.0), (88.0, 101.0), (134.0, 147.0)] {
            let mut cv = Canvas::new(40, 400);
            cv.fill(cv.bounds(), 0xFF00_0000);
            Page::new().head(bar, 40.0).on(0xFFFF_FFFF).over(&mut cv);
            let row = |y: f32| (cv.get(20, (y * SCALE) as i32) & 255) as f32;
            let most = 255.0 * THERE;
            for (at, is) in BLACK {
                let y = clear - 58.0 + ((at - 42.0) / 113.0f32).powf(1.0 / 1.13) * 58.0;
                assert!((row(y) / most - is / 152.0).abs() <= 0.06, "bar {bar}: {} at {y}, the iPhone has {is} at {at}", row(y));
            }
            assert!((most - 4.0..=most + 1.0).contains(&row(0.0)) && row(clear) == 0.0, "bar {bar}: {} at the glass, nothing from {clear} on", row(0.0));
        }
    }

    /// The time and the signs stand from 17 to 28 on a page that only has them: whatever scrolls there, what is behind them stays so near to the page's ground that their one ink reads on it, on a light page and on a dark one.
    #[test]
    fn the_time_reads_on_whatever_passes_under_it() {
        for (page, ground) in [(0xFF00_0000u32, 0xFFFF_FFFFu32), (0xFFFF_FFFF, 0xFF00_0000)] {
            let mut cv = Canvas::new(40, 400);
            cv.fill(cv.bounds(), page);
            Page::new().head(TIME, 40.0).on(ground).over(&mut cv);
            let off: Vec<u32> = (34..56).map(|y| (cv.get(20, y) & 255).abs_diff(ground & 255)).collect();
            assert!(off[..11].iter().all(|o| *o <= 66) && off.iter().all(|o| *o <= 90), "on {ground:08x}: {off:?}");
        }
    }

    /// What scrolls is never all gone under an edge, light or dark, at any step of a scroll and under every kind of it, and from the glass on there is more of it in every row. And there is no line: no row differs from its neighbour by more
    /// than a few, nor does that step change at once. ("Too harsh and brutal", of one that hid everything down to a line.)
    #[test]
    fn it_has_no_line_and_is_no_wall() {
        for (ground, ink) in [(0xFFFF_FFFFu32, 0xFF00_0000u32), (0xFF00_0000, 0xFFFF_FFFF), (0xFFF4_F4F6, 0xFF10_1010)] {
            for bar in [TIME, 52.0, 88.0] {
                let mut first: Option<Vec<Color>> = None;
                for off in 0..160 {
                    let mut cv = Canvas::new(40, 400);
                    cv.fill(cv.bounds(), ground);
                    let white = cv.px[0];
                    // (what begins the page stands 8 under its bar, and is all of one colour from there on)
                    let top = ((bar + 8.0) * SCALE) as i32 - off * 2;
                    cv.fill(Rect::new(0, top, 40, 400), ink);
                    Page::new().head(bar, off as f32).on(white).over(&mut cv);
                    let rows: Vec<i32> = (0..300).map(|y| (cv.get(20, y) & 255) as i32).collect();
                    if top <= 0 {
                        // (it goes nowhere now, so it is the same picture each time)
                        assert_eq!(first.get_or_insert_with(|| cv.px.to_vec()), &cv.px.to_vec(), "bar {bar}, {off} scrolled");
                        let left = |y: usize| (rows[y] - (white & 255) as i32).abs() as f32 / ((white & 255) as i32 - (ink & 255) as i32).abs() as f32;
                        assert!((0.05..0.2).contains(&left(0)) && (0..299).all(|y| left(y) <= left(y + 1) + 0.006) && left(299) == 1.0, "bar {bar}: {}", left(0));
                        let steps: Vec<i32> = rows.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
                        assert!(steps.iter().all(|s| *s <= 5), "{:?}", steps.iter().max());
                        assert!(steps.windows(2).all(|s| (s[1] - s[0]).abs() <= 2), "bar {bar}: a step in {steps:?}");
                    }
                }
                assert!(first.is_some());
            }
        }
    }

    /// At the foot it is the same, seen from below; and a page that lies still at its top has neither.
    #[test]
    fn the_foot_is_the_head_seen_from_below() {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), 0xFF00_0000);
        head(&mut cv, 88.0, 0.0);
        foot(&mut cv, 732.0, 0.0);
        assert!(cv.px.iter().all(|p| *p == 0xFF00_0000));
        head(&mut cv, 88.0, 40.0);
        foot(&mut cv, 732.0, 400.0);
        let row = |y: f32| (cv.px[(y * SCALE) as usize * crate::W + 300] & 255) as i32;
        // (its last row is as far from where it begins as that row of the head is)
        for d in 1..=57 {
            let (a, b) = (row(101.0 - d as f32), row(720.0 + d as f32 - 0.5));
            assert!((a - b).abs() <= 3, "{d} points in: {a} at the head, {b} at the foot");
        }
        assert!(row(101.0) == 0 && row(719.5) == 0 && row(400.0) == 0);
        assert!((30..=60).contains(&row(88.0)) && (30..=60).contains(&row(732.0)), "where a bar begins the page is a fifth paler: {} {}", row(88.0), row(732.0));
    }

    /// Under something that hides nothing it is all gone where that ends, and over it nothing is touched.
    #[test]
    fn in_the_middle_of_a_page_it_ends_by_itself() {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        let page = Page::new().head_ends(384.0, 30.0).on(0xFF00_0000);
        page.over(&mut cv);
        let row = |y: usize| (cv.px[y * crate::W + 300] & 255) as i32;
        assert!((0..768).all(|y| row(y) == 255) && (848..1600).all(|y| row(y) == 255), "only the {ENDS} points before it are another");
        assert!(row(768) <= 4 && row(847) >= 254 && (60..140).contains(&row(808)), "{} {} {}", row(768), row(847), row(808));
        assert!((768..847).all(|y| (0..=12).contains(&(row(y + 1) - row(y)))), "{:?}", (768..847).map(|y| row(y + 1) - row(y)).max());
        // (and a part of it is the whole there)
        let sharp = noise(crate::W, crate::H);
        let mut whole = copy(&sharp);
        page.over(&mut whole);
        let part = Rect::new(80, 800, 333, 812);
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.set_clip(part);
        let soft = page.under(&mut cv);
        let clip = cv.clip();
        cv.copy_rows(&sharp, clip.y0, clip.y1);
        soft.lay(&mut cv);
        assert!((part.y0..part.y1).all(|y| (part.x0..part.x1).all(|x| cv.get(x, y) == whole.get(x, y))));
    }

    /// The ground of a page is exactly the same in it, whatever it is.
    #[test]
    fn a_ground_stays_what_it_is() {
        for ground in [0xFFFF_FFFFu32, 0xFF00_0000, 0xFFF4_F4F6, 0xFF12_3457] {
            let mut cv = Canvas::new(crate::W, crate::H);
            cv.fill(cv.bounds(), ground);
            let ground = cv.px[0];
            Page::new().head(88.0, 40.0).foot(732.0, 400.0).on(ground).over(&mut cv);
            assert_eq!(cv.px.iter().find(|p| **p != ground), None);
        }
    }

    /// Any part of a page drawn alone is what it is on the page drawn whole, and nothing round it is touched.
    #[test]
    fn a_part_drawn_alone_is_the_whole_page_there() {
        for (w, h) in [(720, 1600), (360, 460), (101, 330)] {
            let sharp = noise(w, h);
            let draw = |cv: &mut Canvas| {
                let clip = cv.clip();
                cv.copy_rows(&sharp, clip.y0, clip.y1);
            };
            let high = h as f32 / 2.0;
            for (off, left) in [(40.0, 400.0), (5.0, 9.0)] {
                let page = Page::new().head((high / 8.0).min(60.0), off).foot(high - (high / 8.0).min(50.0), left);
                let mut whole = Canvas::new(w, h);
                let soft = page.under(&mut whole);
                draw(&mut whole);
                soft.lay(&mut whole);
                let (w, h) = (w as i32, h as i32);
                for part in [Rect::new(0, 0, w, 77), Rect::new(0, 77, w, h), Rect::new(13, 9, 14, 10), Rect::new(33, 60, 90, 171), Rect::new(w - 41, h - 90, w, h), Rect::new(3, 150, w - 2, h - 100), Rect::new(0, h - 1, 5, h)] {
                    let mut cv = Canvas::new(w as usize, h as usize);
                    cv.fill(cv.bounds(), 0xFF12_AB34);
                    cv.set_clip(part);
                    let soft = page.under(&mut cv);
                    draw(&mut cv);
                    soft.lay(&mut cv);
                    assert_eq!(cv.clip(), part);
                    for y in 0..h {
                        for x in 0..w {
                            let want = if part.contains(x, y) { whole.get(x, y) } else { 0xFF12_AB34 };
                            assert_eq!(cv.get(x, y), want, "{w}x{h}, {off} scrolled, part {part:?}, at {x}, {y}");
                        }
                    }
                }
            }
        }
    }

    /// "This should be a universal thing, so I don't have to do that individually for every single app": an application of the system that has something to scroll has the
    /// edges (its own, or those of a store's page), or it is named here with the reason.
    #[test]
    fn every_application_that_scrolls_has_them() {
        // (an application that scrolls and has none, and why)
        const NOT: [(&str, &str); 1] = [("ladybird", "its page begins under its own bar, which has a ground: nothing of it passes behind the time")];
        let open = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../open");
        let Ok(all) = std::fs::read_dir(&open) else { return };
        fn sources(dir: &std::path::Path, to: &mut String) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    sources(&p, to);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    to.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                }
            }
        }
        let mut without = Vec::new();
        for app in all.flatten() {
            let (name, mut text) = (app.file_name().to_string_lossy().into_owned(), String::new());
            sources(&app.path().join("src"), &mut text);
            let scrolls = text.contains("scroll::Scroller") || text.contains("Scroller::new");
            if scrolls && !["edges::", ".edges(", "shop::page", "page::Pen"].iter().any(|w| text.contains(w)) && !NOT.iter().any(|(n, _)| *n == name) {
                without.push(name);
            }
        }
        assert!(without.is_empty(), "these scroll and have no soft edges (faceplate/edges.rs says how): {without:?}");
    }

    /// `CLOCK=1 cargo test --release -p violet how_long_the_edges_take -- --ignored --nocapture`. A phone takes 10 to 15 times as long.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn how_long_the_edges_take() {
        let mut cv = noise(crate::W, crate::H);
        for (name, page) in [("time", Page::new().head(TIME, 40.0)), ("head", Page::new().head(88.0, 40.0)), ("foot", Page::new().foot(732.0, 400.0)), ("both", Page::new().head(88.0, 40.0).foot(732.0, 400.0))] {
            // (the least of many: other things run on a Mac as well)
            let least = (0..400).map(|_| {
                let t = std::time::Instant::now();
                page.over(&mut cv);
                t.elapsed()
            }).min().unwrap();
            println!("{name}: {:.3} ms", least.as_secs_f64() * 1000.0);
        }
    }
}
