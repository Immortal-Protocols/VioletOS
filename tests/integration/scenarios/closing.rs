//! Applications opening and closing, frame by frame, as the phone draws them: the movement
//! (runtime/open/app_motion.rs), what a frame is made of (stage.rs) and its drawing
//! (motion_draw.rs), over a Home and a page made here. What is measured is the picture: where the
//! window's edges and its page's foot are seen, between the pixels, and what changes from one frame
//! to the next, to the application's own first frame, and to Home's.
//!
//! The owner, 25 December: "whenever opening an app at the last few frames it weirdly jumps". The
//! foot of the page went back and forth by up to 3.7 px in the last ten frames, its corner went from
//! 48 to nothing in the last one, and the frames near full size came at half the rate. (Before that,
//! 8 and 9 December: the sign and the application seen over each other, Home half drawn at the
//! window's edges.)
use crate::open::app_motion::{Motion, Tile};
use crate::open::motion_draw::{Flat, Frame, Last, Rect, BESIDE, CURVE, H, W};
use crate::open::stage::{Drawn, Page, Parts, Stage, Whole};
use std::cell::Cell;

/// Nothing of Home has any blue in it, and all of an application and of its sign is all blue: how
/// blue a pixel is says how much of it the window covers, however dark and soft the rest is.
const GROUND: u32 = 0xff20_1800;
const TONE: u32 = 0xff30_50ff;
const PAPER: u32 = 0xff00_90ff;
const CORNER: i32 = 46;
/// The page is red in these rows, near its foot, and nothing else is.
const FOOT: core::ops::Range<usize> = 1480..1520;

/// Where signs stand: at the top left, in the middle, at the foot, a big one, the search's list, the
/// key the agent's page comes out of, the row that is half under the glass's foot.
const TILES: [(&str, Tile); 7] = [
    ("top left", Tile { x: 24, y: 80, w: 332, h: 332 }),
    ("middle", Tile { x: 364, y: 760, w: 332, h: 332 }),
    ("foot", Tile { x: 24, y: 1240, w: 332, h: 332 }),
    ("big", Tile { x: 24, y: 420, w: 672, h: 672 }),
    ("search", Tile { x: 24, y: 560, w: 672, h: 128 }),
    ("agent", Tile { x: 24, y: 1452, w: 560, h: 104 }),
    ("last row", Tile { x: 364, y: 1440, w: 332, h: 332 }),
];

/// A round box as Home draws it (violet's canvas.rs `round_rect`).
fn sign(px: &mut [u32], t: Tile, tone: u32) {
    let c = CORNER as f32;
    for y in t.y.max(0)..(t.y + t.h).min(H as i32) {
        for x in t.x..t.x + t.w {
            let near = |v: i32, a: i32, len: i32| (a as f32 + c - (v as f32 + 0.5)).max(v as f32 + 0.5 - (a + len) as f32 + c).max(0.0);
            put(px, x, y, tone, (0.5 - (near(x, t.x, t.w).hypot(near(y, t.y, t.h)) - c)).clamp(0.0, 1.0));
        }
    }
}

/// `share` of a pixel is `tone`.
fn put(px: &mut [u32], x: i32, y: i32, tone: u32, share: f32) {
    let (p, share) = (&mut px[y as usize * W + x as usize], (share * 256.0) as u32);
    *p = 0xff00_0000 | (0..3).map(|k| ((*p >> (8 * k) & 255) * (256 - share) + (tone >> (8 * k) & 255) * share >> 8) << (8 * k)).sum::<u32>();
}

/// A box as every application draws it (violet's corner.rs): its corner is not a circle but the softer curve that looks as round. An eighth of a
/// pixel at a time.
fn soft_box(px: &mut [u32], t: Tile, tone: u32, corner: i32) {
    let n = CURVE as f64;
    let bend = corner as f64 * (1.0 - 0.5f64.sqrt()) / (1.0 - 0.5f64.powf(1.0 / n));
    let inside = |x: f64, y: f64| {
        let near = |v: f64, a: i32, len: i32| ((a as f64 + bend - v).max(v - (a + len) as f64 + bend).max(0.0) / bend).powf(n);
        near(x, t.x, t.w) + near(y, t.y, t.h) <= 1.0
    };
    for (y, x) in (t.y.max(0)..(t.y + t.h).min(H as i32)).flat_map(|y| (t.x..t.x + t.w).map(move |x| (y, x))) {
        let whole = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().all(|(dx, dy)| inside(x as f64 + dx, y as f64 + dy));
        let of = if whole { 64 } else { (0..64).filter(|k| inside(x as f64 + ((k % 8) as f64 + 0.5) / 8.0, y as f64 + ((k / 8) as f64 + 0.5) / 8.0)).count() };
        put(px, x, y, tone, of as f32 / 64.0);
    }
}

/// Home with the sign `t` of the application, and others round it.
fn home(t: Tile) -> Vec<u32> {
    let mut px = vec![GROUND; W * H];
    for (_, o) in TILES {
        if o.x >= t.x + t.w + 8 || t.x >= o.x + o.w + 8 || o.y >= t.y + t.h + 8 || t.y >= o.y + o.h + 8 {
            sign(&mut px, o, 0xff60_7000);
        }
    }
    sign(&mut px, t, TONE);
    px
}

fn page() -> Vec<u32> {
    (0..W * H).map(|i| if FOOT.contains(&(i / W)) { PAPER | 0x00ff_0000 } else { PAPER }).collect()
}

/// A frame whose reading is counted: the phone's time goes with the pixels it moves.
struct Counted<'a> {
    px: Flat<'a>,
    read: &'a Cell<u64>,
}
impl Frame for Counted<'_> {
    fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
        self.read.set(self.read.get() + out.len() as u64);
        self.px.read(y, x0, out);
    }
}

const HOME: u32 = 9;

/// What the runtime keeps from frame to frame, and the glass it draws on.
struct Side {
    stage: Stage,
    glass: Vec<u32>,
    last: Option<Last>,
}

/// The applications' frames and Home's, and two phones that show them: one as it is shipped, which
/// draws only what a frame changed, and one that draws every frame whole. They must look the same.
struct Phone {
    home: Vec<u32>,
    pages: Vec<(u32, Vec<u32>)>,
    sides: [Side; 2],
    now: u64,
    period: u64,
    /// The pixels the last frame read and wrote.
    moved: u64,
}

impl Phone {
    /// `opener`: what an opening begins over (its glass is known); else an application is in front.
    fn new(home: Vec<u32>, pages: &[(u32, &[u32])], front: Option<u32>, hz: u64) -> Phone {
        let pages: Vec<_> = pages.iter().map(|(pid, px)| (*pid, px.to_vec())).collect();
        let glass = pages.iter().find(|p| Some(p.0) == front).map_or(&home, |p| &p.1);
        let sides = [0, 1].map(|_| Side { stage: Stage::default(), glass: glass.clone(), last: None });
        Phone { home, pages, sides, now: 0, period: 1_000_000_000 / hz, moved: 0 }
    }

    fn glass(&self) -> &[u32] {
        &self.sides[0].glass
    }

    /// Something happens to both.
    fn both(&mut self, f: impl Fn(&mut Side)) {
        self.sides.iter_mut().for_each(f);
    }

    /// The application `pid` is opened out of its sign `t`, all made ready while the finger rested.
    fn opens(&mut self, pid: u32, t: Tile, m: Motion, before: Option<&Motion>) -> Motion {
        let mut m = on_home(m);
        let of = Flat { px: &self.home, w: W };
        let page = self.pages.iter().find(|p| p.0 == pid).map(|p| Flat { px: &p.1, w: W });
        for s in &mut self.sides {
            match before {
                Some(b) => s.stage.goes_on(*b),
                None => {
                    s.stage.behind_anew(HOME);
                    let page = page.as_ref().map(|of| Page { of, owner: pid, frame: 1 });
                    while s.stage.ahead(Some(&Page { of: &of, owner: HOME, frame: 1 }), page.as_ref()) {}
                    s.last = Some(s.stage.begins(None));
                }
            }
            s.stage.take_sign(pid, &of, t);
        }
        if let Some(b) = before {
            m.behind_as(b);
        }
        m
    }

    /// The next refresh: whether the movement is over there, and its frame if not (moving.rs
    /// `motion_tick`).
    fn next(&mut self, m: &mut Motion, what: &str) -> bool {
        self.now += self.period;
        m.surface(self.pages.iter().any(|p| p.0 == m.owner));
        let mut done = m.advance(self.now);
        for u in self.sides.iter_mut().flat_map(|s| &mut s.stage.under) {
            done &= u.advance(self.now) || !m.home;
        }
        if done {
            return true;
        }
        for (n, s) in self.sides.iter_mut().enumerate() {
            let read = Cell::new(0);
            let of = Counted { px: Flat { px: &self.home, w: W }, read: &read };
            let shown: Vec<_> = s.stage.under.iter().chain([&*m]).map(|m| self.pages.iter().find(|p| p.0 == m.owner)).collect();
            let shown: Vec<_> = shown.iter().map(|p| p.map(|(pid, px)| (*pid, Counted { px: Flat { px, w: W }, read: &read }))).collect();
            let pages: Vec<_> = shown.iter().map(|p| p.as_ref().map(|(pid, of)| Page { of, owner: *pid, frame: 1 })).collect();
            let (mut wrote, glass) = (0, &mut s.glass);
            let last = s.last.filter(|_| n == 0);
            match s.stage.frame(m, &Page { of: &of, owner: HOME, frame: 1 }, &of, &pages, last, 0, |clip| {
                wrote = (clip.w * clip.h) as u64;
                Some(&mut glass[..])
            }) {
                Drawn::Frame(last) => s.last = Some(last),
                Drawn::Nothing => {}
                Drawn::Busy => unreachable!(),
            }
            if n == 0 {
                self.moved = read.get() + wrote;
            }
            s.stage.under.iter_mut().for_each(|m| m.dirty = false);
        }
        m.dirty = false;
        let [a, b] = &self.sides;
        let differs = a.glass.iter().zip(&b.glass).position(|(a, b)| a != b).map(|i| (i % W, i / W, a.last));
        assert!(differs.is_none(), "{what}: the part that is drawn is not all that changed: {differs:?}");
        false
    }

    /// Home again after a closing (moving.rs `moved`): only where the windows were is put down.
    fn landed(&mut self) {
        for s in &mut self.sides {
            let part = s.last.take().and_then(|l| l.windows).into_iter().chain(s.stage.take_changed()).reduce(Rect::with).unwrap().on_glass(0);
            for y in part.y as usize..(part.y + part.h) as usize {
                let row = y * W + part.x as usize..y * W + (part.x + part.w) as usize;
                s.glass[row.clone()].copy_from_slice(&self.home[row]);
            }
            s.stage.rest();
        }
    }
}

fn on_home(mut m: Motion) -> Motion {
    (m.at_home, m.ground, m.corner, m.paper) = (true, Some(GROUND), Some(CORNER), PAPER);
    m
}

/// Where the picture shows the window: its left, top, right and foot, measured across its middle;
/// and the middle of the red rows in its page (None: they are not to be seen, or not all of them).
fn seen(px: &[u32], about: (f32, f32)) -> ([f32; 4], Option<f32>) {
    let (cx, cy) = ((about.0 as usize).clamp(1, W - 2), (about.1 as usize).clamp(1, H - 2));
    let blue = |x: usize, y: usize| (px[y * W + x] & 255) as f32 / 255.0;
    // from the middle out to where it ends: whole pixels, and a part of the last
    let out = |at: &dyn Fn(usize) -> f32, from: usize, len: usize| {
        let low = (0..from).rev().find(|&k| at(k) < 0.98).map_or(0.0, |k| k as f32 + 1.0 - at(k));
        let high = (from..len).find(|&k| at(k) < 0.98).map_or(len as f32, |k| k as f32 + at(k));
        (low, high)
    };
    let (x0, x1) = out(&|x| blue(x, cy), cx, W);
    let (y0, y1) = out(&|y| blue(cx, y), cy, H);
    let (mut sum, mut at) = (0.0, 0.0);
    for y in 0..H {
        let red = (px[y * W + cx] >> 16 & 255) as f32 * blue(cx, y).floor();
        (sum, at) = (sum + red, at + red * (y as f32 + 0.5));
    }
    let k = (x1 - x0) / W as f32;
    let should = y0 + 1500.0 * k;
    ([x0, y0, x1, y1], (sum > 0.0 && should + 24.0 * k < y1 && y1 < H as f32 - 0.5).then(|| at / sum))
}

/// A fifth of a pixel: an edge between the two furthest colours changes by this much when it moves
/// so far (the last step of a movement is up to 0.17, by where the refreshes fall).
const A_HAIR: u32 = 51;

fn levels(a: u32, b: u32) -> u32 {
    (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()
}

/// How an application gets home or to the front.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Open,
    Key,
    Flick,
}

/// One opening or closing, every frame of it measured.
fn film(way: Way, name: &str, t: Tile, hz: u64) {
    let what = format!("{way:?}, {name}, {hz} Hz");
    let (home, page) = (home(t), page());
    let mut phone = Phone::new(home.clone(), &[(1, &page)], (way != Way::Open).then_some(1), hz);
    let mut m = match way {
        Way::Open => phone.opens(1, t, Motion::opening(1, t, 0), None),
        Way::Key => on_home(Motion::closing(1, t, 0)),
        Way::Flick => on_home(Motion::opened(1, t, 0)),
    };
    let mut thrown = [0.0f32; 4];
    if way == Way::Flick {
        m.grab(360, 1590, 0);
        for k in 1..=20u64 {
            m.moved(360, 1590 - 12 * k as i32, k * 4_000_000);
        }
        phone.now = 84_000_000;
        assert!(m.release(phone.now));
        // (the hand's 3000 px a second, which its edges may have beside their springs')
        thrown = [900.0, 3000.0, 900.0, 3000.0];
    }
    let from = m.look();
    let to = if m.home { [t.x, t.y, t.x + t.w, t.y + t.h].map(|v| v as f32) } else { [0.0, 0.0, W as f32, H as f32] };
    // no edge goes further in a frame than its middle's spring and half its size's take it at their
    // fastest (a way times 2 pi over the response, over e), and what a hand threw it with
    let far = |a: f32, b: f32| (a - b).abs() * 1.02 * core::f32::consts::TAU / core::f32::consts::E / hz as f32;
    let middle = |e: [f32; 4], k: usize| (e[k] + e[k + 2]) / 2.0;
    let start = [from.x0, from.y0, from.x1, from.y1];
    let most: [f32; 4] = core::array::from_fn(|i| {
        let k = i % 2;
        far(middle(start, k), middle(to, k)) / 0.18 + far(start[k + 2] - start[k], to[k + 2] - to[k]) / 2.0 / 0.30 + thrown[i] / hz as f32 + 0.3
    });
    let mut shown = Vec::new();
    let mut feet = Vec::new();
    loop {
        if phone.next(&mut m, &what) {
            break;
        }
        assert!(shown.len() < 60, "{what}: it never arrives");
        let l = m.look();
        let (e, foot) = seen(phone.glass(), ((l.x0.max(0.0) + l.x1.min(W as f32)) / 2.0, (l.y0.max(0.0) + l.y1.min(H as f32)) / 2.0));
        // the picture is where the numbers say it is
        for (seen, is) in e.iter().zip([l.x0, l.y0, l.x1, l.y1]) {
            assert!((seen - is.clamp(0.0, if is == l.x0 || is == l.x1 { W as f32 } else { H as f32 })).abs() < 0.35, "{what}, frame {}: {e:?} seen for {l:?}", shown.len() + 1);
        }
        shown.push(e);
        feet.push(foot);
    }
    // from one frame to the next no edge jumps
    for (n, w) in std::iter::once(&start.map(|v| v.max(0.0))).chain(&shown).collect::<Vec<_>>().windows(2).enumerate().skip((way == Way::Flick) as usize) {
        for i in 0..4 {
            assert!((w[1][i] - w[0][i]).abs() <= most[i], "{what}, frame {}: edge {i} jumps from {} to {} (at most {})", n + 1, w[0][i], w[1][i], most[i]);
        }
    }
    // nor goes back and forth: one turn at most, none near the end, where from the longest step on each
    // is shorter than the one before (measured to a twentieth of a pixel); nor does the foot of the page
    // (an edge that stands a little outside the glass is seen at its end, and at rest: it counts from
    // where it comes in)
    let on_glass = |i: usize| {
        let far = if i % 2 == 0 { W } else { H } as f32;
        let from = shown.iter().rposition(|e| e[i] <= 0.0 || e[i] >= far).map_or(0, |k| k + 1);
        shown[if m.home { from } else { 0 }..].iter().map(|e| e[i]).collect::<Vec<f32>>()
    };
    let mut lines: Vec<(String, Vec<f32>, f32)> = (0..4).map(|i| (format!("edge {i}"), on_glass(i), 0.05)).collect();
    if !m.home {
        lines.push(("the page's foot".into(), feet.iter().flatten().copied().collect(), 0.45));
    }
    for (which, at, fine) in lines {
        let steps: Vec<f32> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let ways: Vec<f32> = steps.iter().filter(|s| s.abs() > fine).map(|s| s.signum()).collect();
        let turns = ways.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(turns <= 1 + (way == Way::Flick) as usize, "{what}: {which} goes back and forth: {steps:?}");
        let end = &steps[steps.len().saturating_sub(8 * hz as usize / 60)..];
        let longest = (0..end.len()).max_by(|&a, &b| end[a].abs().total_cmp(&end[b].abs())).unwrap_or(0);
        assert!(end[longest..].windows(2).all(|s| s[1].abs() <= s[0].abs() + 2.0 * fine), "{what}: {which} does not settle: {end:?}");
        assert!(end.iter().all(|s| s.abs() <= fine || s.signum() == end[0].signum()), "{what}: {which} turns round at the end: {end:?}");
    }
    // and the frame in which the application's own, or Home's, takes over changes nothing: the last
    // one drawn is that but for the breadth of a hair at an edge
    let own = if m.home { &home } else { &page };
    let changed = phone.glass().iter().zip(own).filter(|(a, b)| levels(**a, **b) > A_HAIR).count();
    let all = phone.glass().iter().zip(own).map(|(a, b)| levels(*a, *b) as u64).sum::<u64>();
    assert_eq!(changed, 0, "{what}: pixels that change as the hand-over happens");
    assert!(all < A_HAIR as u64 * 2 * (W + H) as u64, "{what}: the hand-over is seen: {all} levels in all");
    if m.home {
        phone.landed();
        assert!(phone.glass() == home, "{what}: Home, all of it, though only the window's place was put down");
    }
}

#[test]
fn no_frame_goes_the_wrong_way_jumps_or_shows_the_hand_over() {
    for (name, t) in TILES {
        for way in [Way::Open, Way::Key, Way::Flick] {
            film(way, name, t, 60);
        }
        film(Way::Open, name, t, 90);
        film(Way::Key, name, t, 90);
    }
}

/// A page with nothing on it but the place an application comes out of, and what stands round that, a phone's body.
const BODY: u32 = 0xff00_0000;
fn page_with(t: Tile, corner: i32, edge: i32) -> Vec<u32> {
    let mut px = vec![GROUND; W * H];
    if edge > 0 {
        soft_box(&mut px, Tile { x: t.x - edge, y: t.y - edge, w: t.w + 2 * edge, h: t.h + 2 * edge }, BODY, corner + edge);
    }
    soft_box(&mut px, t, TONE, corner);
    px
}

/// Out of a place on the page of another application, and back in there (places.rs `Place::Page`): the phone an app stands in on My Violet's page,
/// with its body round it, and a row.
///
/// - There is one phone, never two: as long as the window is away, all of the glass that is not the window with its body is the page's ground,
///   as dark as it is in that frame. (26 December, seen on the phone: the one that came back, and the one it came back to.)
/// - The window has the picture of its place, as large as it is itself, and the application's page comes in over that and goes out into it
///   evenly: no frame puts more than a part of it there or takes it away, and one that has not drawn yet opens as that picture, never as an
///   empty sheet.
/// - The first and the last frame are the page and the application's own, but for a hair at an edge.
#[test]
fn out_of_a_place_on_a_page_and_back_into_it() {
    let begins = |phone: &mut Phone, t: Tile, m: &mut Motion, [corner, edge]: [i32; 2]| {
        let of = phone.home.clone();
        phone.both(|s| {
            s.stage.behind_anew(HOME);
            s.last = Some(s.stage.begins(None));
            s.stage.take_sign(1, &Flat { px: &of, w: W }, t);
        });
        m.paper = PAPER;
        m.put_on(HOME, corner, edge, Some(GROUND), BODY);
    };
    // how much of the application's page is there, and how far the window is from its place
    let shows = |m: &Motion, t: Tile| {
        let l = m.look();
        let far = [l.x0 - t.x as f32, l.y0 - t.y as f32, (t.x + t.w) as f32 - l.x1, (t.y + t.h) as f32 - l.y1].iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(l.there == 256 && l.gap == 0 && (l.sign == 256) == (l.page < 256) && l.hole.is_some() == (far > 0.0), "{l:?}");
        // (a phone is as round as the glass, as much smaller, wherever it is; near its full size the glass itself is round)
        assert!(l.body == 0.0 || l.w() > 0.98 * W as f32 || (l.corner - 78.0 * l.w() / W as f32).abs() < 2.0, "{l:?}");
        (l.page, far)
    };
    let evenly = |now: u32, was: u32| now.abs_diff(was) < 140;
    // all of the glass but the window and what goes round it: one colour (to the level it is rounded to)
    let alone = |phone: &Phone, m: &Motion, what: &str| {
        let (l, by) = (m.look(), m.look().body + 2.0);
        let of = |x: usize, y: usize| ((x as f32) < l.x0 - by || (x as f32) >= l.x1 + by || (y as f32) < l.y0 - by || (y as f32) >= l.y1 + by).then(|| phone.glass()[y * W + x]);
        let mut round = (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter_map(|(x, y)| of(x, y).map(|c| (x, y, c)));
        let Some((_, _, first)) = round.next() else { return };
        let other = round.find(|(_, _, c)| levels(*c, first) > 2);
        assert!(other.is_none(), "{what}: beside the window something else is seen than the page's ground {first:x}: {other:x?}");
    };
    let hair = |phone: &Phone, own: &[u32]| phone.glass().iter().zip(own).enumerate().filter(|(_, (a, b))| levels(**a, **b) > A_HAIR).map(|(i, (a, b))| ((i % W) as i32, (i / W) as i32, levels(*a, *b))).collect::<Vec<_>>();
    for (name, t, corner, edge) in [("the phone on it", Tile { x: 188, y: 212, w: 344, h: 764 }, 37, 9), ("half scrolled away", Tile { x: 188, y: -340, w: 344, h: 764 }, 37, 9), ("a row", Tile { x: 16, y: 1100, w: 688, h: 120 }, 46, 0)] {
        for hz in [60, 90] {
            let (mine, page) = (page_with(t, corner, edge), page());
            let mut m = Motion::opening(1, t, 0);
            let mut phone = Phone::new(mine.clone(), &[(1, &page)], None, hz);
            begins(&mut phone, t, &mut m, [corner, edge]);
            m.surface(true);
            let (page_there, far) = shows(&m, t);
            assert!((page_there, far) == (0, 0.0), "{name}: it begins as what stands in its place");
            let (mut was, mut frames) = (0, 0);
            while !phone.next(&mut m, name) {
                let (there, _) = shows(&m, t);
                assert!(there >= was && evenly(there, was), "{name}, {hz} Hz: {was} to {there} of 256");
                alone(&phone, &m, &format!("{name}, {hz} Hz, out, frame {}", frames + 1));
                (was, frames) = (there, frames + 1);
            }
            assert!(was == 256 && frames > 8, "{name}: {frames} frames");
            assert_eq!(hair(&phone, &page), [], "{name}: pixels that change as the application's own frame takes over");

            // back, thrown up from the foot
            let now = phone.now;
            let mut phone = Phone::new(mine.clone(), &[(1, &page)], Some(1), hz);
            phone.now = now;
            let mut m = Motion::opened(1, t, now);
            begins(&mut phone, t, &mut m, [corner, edge]);
            m.retarget(true, true, now);
            let (mut was, mut frames) = (256, 0);
            while !phone.next(&mut m, name) {
                let (there, _) = shows(&m, t);
                assert!(m.onto && m.under == Some(HOME) && there <= was && evenly(there, was), "{name}, {hz} Hz: {was} to {there} of 256");
                alone(&phone, &m, &format!("{name}, {hz} Hz, back, frame {}", frames + 1));
                (was, frames) = (there, frames + 1);
            }
            let (there, far) = shows(&m, t);
            assert!(there <= 4 && far < 1.0, "{name}: it ends as what stands in its place: {there}, {far}");
            // what is there then is that page, before it is put down once more. (Only at the round corners the picture has the pixels already that
            // what is round it takes a part of: for this frame they are up to a quarter of it, 64 levels, and it is a tenth of a pixel away.)
            let near = |v: i32, a: i32, len: i32| (v - a).min(a + len - 1 - v);
            for (x, y, by) in hair(&phone, &mine) {
                assert!(by <= 64 + A_HAIR / 2 && near(x, t.x, t.w) < 60 && near(y, t.y, t.h) < 60, "{name}: {x}, {y} changes by {by} as that page takes over");
            }
            phone.landed();
            assert!(phone.glass() == mine, "{name}: that page as it was");
        }
    }
    // held by a finger somewhere on its way there is one phone too
    let t = Tile { x: 188, y: 212, w: 344, h: 764 };
    let (mine, page) = (page_with(t, 37, 9), page());
    let mut phone = Phone::new(mine, &[(1, &page)], Some(1), 60);
    let mut m = Motion::opened(1, t, 0);
    begins(&mut phone, t, &mut m, [37, 9]);
    m.grab(360, 1590, 0);
    for k in 1..=40u64 {
        m.moved(360 + k as i32, 1590 - 18 * k as i32, k * phone.period);
        phone.next(&mut m, "held");
        alone(&phone, &m, &format!("held, frame {k}"));
    }
    // one that has not drawn yet: its place's picture until it has, and then its page comes in over that
    let mut phone = Phone::new(page_with(t, 37, 9), &[], None, 60);
    let mut m = Motion::opening(1, t, 0);
    begins(&mut phone, t, &mut m, [37, 9]);
    let middle = |phone: &Phone| phone.glass()[800 * W + 360];
    for _ in 0..30 {
        assert!(!phone.next(&mut m, "not drawn yet"));
        assert_eq!((shows(&m, t).0, middle(&phone)), (0, TONE), "no empty sheet");
    }
    phone.pages.push((1, page));
    let (mut was, mut frames) = (0, 0);
    while !phone.next(&mut m, "late") {
        let there = shows(&m, t).0;
        assert!(there >= was && evenly(there, was), "late: {was} to {there}");
        (was, frames) = (there, frames + 1);
    }
    assert!(frames >= 3 && levels(middle(&phone), PAPER) <= A_HAIR, "{frames} frames");
}

/// A key at the foot of a page that leads to Violet: what scrolls grows pale under it, so what is round it has no one colour. While she is away from there nobody sees that a key stood there: all
/// that is beside her window is that page as it is without the key, in every frame, in focus or not. (27 December, of Settings' key: a box of one colour, with four edges, was left in its place.)
#[test]
fn nothing_is_left_where_a_key_was_that_became_a_window() {
    let key = Tile { x: 144, y: 1464, w: 552, h: 112 };
    // the page grows paler from row to row, and is a little darker at one side than at the other
    let bare: Vec<u32> = (0..W * H).map(|i| {
        let (x, y) = (i % W, i / W);
        let light = 0x30 + (y.saturating_sub(1300) * 0x60 / 300) as u32 - (x * 8 / W) as u32;
        0xff00_0000 | light << 16 | light << 8
    }).collect();
    let mut with = bare.clone();
    soft_box(&mut with, key, TONE, 56);
    let page = page();
    for back in [false, true] {
        let begins = |mine: &[u32]| {
            let mut phone = Phone::new(mine.to_vec(), &[(1, &page)], back.then_some(1), 60);
            let of = phone.home.clone();
            phone.both(|s| {
                s.stage.behind_anew(HOME);
                s.last = Some(s.stage.begins(None));
                s.stage.take_sign(1, &Flat { px: &of, w: W }, key);
            });
            let mut m = if back { Motion::opened(1, key, 0) } else { Motion::opening(1, key, 0) };
            m.paper = PAPER;
            m.put_on(HOME, 56, 0, Some(BESIDE), BODY);
            if back {
                m.retarget(true, true, 0);
            }
            (phone, m)
        };
        let ((mut a, mut ma), (mut b, mut mb)) = (begins(&with), begins(&bare));
        let mut frames = 0;
        loop {
            let (over, _) = (a.next(&mut ma, "the page with the key"), b.next(&mut mb, "the page without it"));
            if over {
                break;
            }
            frames += 1;
            let l = ma.look();
            // (the key's own round corners take a part of the pixels beside them, out of focus a little further)
            let beside = |x: usize, y: usize| (x as f32) < l.x0 - 2.0 || x as f32 >= l.x1 + 2.0 || (y as f32) < l.y0 - 2.0 || y as f32 >= l.y1 + 2.0;
            let other = (0..W * H).filter(|i| beside(i % W, i / W)).find(|i| levels(a.glass()[*i], b.glass()[*i]) > 3);
            assert!(other.is_none(), "back {back}, frame {frames}: at {:?} something of it is left: {:x?}", other.map(|i| (i % W, i / W)), other.map(|i| (a.glass()[i], b.glass()[i])));
        }
        assert!(frames > 8);
    }
}

#[test]
fn a_first_frame_that_comes_late_comes_out_of_the_pages_ground() {
    let (_, t) = TILES[1];
    let (home, page) = (home(t), page());
    for late in [3usize, 8, 14, 30] {
        let mut phone = Phone::new(home.clone(), &[], None, 60);
        let mut m = phone.opens(1, t, Motion::opening(1, t, 0), None);
        let (mut n, mut red, mut seen) = (0, 0.0f32, false);
        loop {
            n += 1;
            if n == late {
                phone.pages.push((1, page.clone()));
            }
            if phone.next(&mut m, &format!("{late} frames late")) {
                break;
            }
            // how much of the page is there: how red its red rows are, against its ground
            let l = m.look();
            let k = l.w() / W as f32;
            let row = ((l.y0 + 1500.0 * k) as usize).min(H - 1);
            // (they stand at the page's foot: until the window is as high as that they are not in it)
            let there = l.y1 > row as f32 + 8.0;
            let now = if there { (phone.glass()[row * W + 360] >> 16 & 255) as f32 / 255.0 } else { red };
            assert!(n >= late || now < 0.01, "{late}: a page before there is one, frame {n}");
            assert!(now >= red - 0.01 && (late < 5 || now - red < 0.18 || !seen), "{late}: the page pops in frame {n}: {red} then {now}");
            seen |= there;
            red = now;
        }
        assert!(n <= 28.max(late + 11), "{late}: over after {n} frames");
        let differ = phone.glass().iter().zip(&page).filter(|(a, b)| levels(**a, **b) > A_HAIR).count();
        assert_eq!(differ, 0, "{late}: the last frame is the page");
    }
}

#[test]
fn everything_can_be_caught_and_turned_round_and_another_opened_meanwhile() {
    let (first, second) = (TILES[1].1, TILES[2].1);
    let mut under = home(first);
    sign(&mut under, second, TONE);
    let page = page();
    let area = |px: &[u32]| px.iter().map(|p| (p & 255) as f32 / 255.0).sum::<f32>();
    for turn in [2usize, 4, 7, 11, 15] {
        let mut phone = Phone::new(under.clone(), &[(1, &page), (2, &page)], None, 60);
        // opened, sent home on its way, opened again on its way home, sent home
        let mut m = phone.opens(1, first, Motion::opening(1, first, 0), None);
        let mut was = area(phone.glass());
        let mut on = |phone: &mut Phone, m: &mut Motion, frames: usize, what: &str| {
            for n in 0..frames {
                if phone.next(m, what) {
                    return true;
                }
                // (at 60 Hz the glass's size is never crossed in under four frames)
                let now = area(phone.glass());
                assert!((now - was).abs() < 0.27 * (W * H) as f32, "{what}, {n}: the window's size jumps by {} px", now - was);
                was = now;
            }
            false
        };
        for (home, frames) in [(true, turn), (false, turn), (true, turn / 2 + 1)] {
            on(&mut phone, &mut m, frames, &format!("turned after {turn}, home {home}"));
            let now = phone.now;
            m.retarget(home, false, now);
        }
        // and while that one closes, another: the first goes on into its sign under it
        on(&mut phone, &mut m, 3, "closing");
        let new = Motion::opening(2, second, phone.now);
        let mut b = phone.opens(2, second, new, Some(&m));
        assert_eq!(phone.sides[0].stage.under.len(), 1);
        // (one more turn: the first is opened again before it is there)
        if turn == 4 {
            on(&mut phone, &mut b, 2, "the second opens");
            let mut a = phone.sides[0].stage.take_under(1).unwrap();
            assert!(phone.sides[1].stage.take_under(1).is_some() && phone.sides[1].stage.take_under(1).is_none());
            a.behind_as(&b);
            a.retarget(false, false, phone.now);
            b.retarget(true, false, phone.now);
            phone.both(|s| s.stage.goes_on(b));
            b = a;
        }
        assert!(on(&mut phone, &mut b, 40, "the second opens"), "it opens");
        let differ = phone.glass().iter().zip(&page).filter(|(a, b)| levels(**a, **b) > A_HAIR).count();
        assert_eq!(differ, 0, "after {turn}: the page, and nothing of what closed");
    }
}

/// A sign stands pressed, a little smaller than its place, as its window comes out of it, and the picture of it is kept for that. On the way home its place is all of it again. Touched once more before it is there, the window turns round and has
/// the kept picture in it, as large as it was: read by its new width it was sheared, and past its end the runtime stopped. (28 December: the emulator stood still after Settings was opened, left and opened again within a third of a second.)
#[test]
fn an_app_opened_again_on_its_way_home_has_its_own_sign_in_its_window() {
    for (name, t) in [TILES[0], TILES[1], TILES[3]] {
        let within = |by: i32| Tile { x: t.x + by * t.w / t.h.min(t.w), y: t.y + by * t.h / t.h.min(t.w), w: t.w - 2 * (by * t.w / t.h.min(t.w)), h: t.h - 2 * (by * t.h / t.h.min(t.w)) };
        let pressed = within(4);
        // (its lower half is another blue: a sheared picture has it where it is not)
        let mut home = home(t);
        sign(&mut home, t, GROUND);
        sign(&mut home, pressed, TONE);
        let page = page();
        for turn in 2..=20 {
            let mut phone = Phone::new(home.clone(), &[(1, &page)], None, 60);
            let mut m = phone.opens(1, pressed, Motion::opening(1, pressed, 0), None);
            let what = format!("{name}, turned round after {turn}");
            (0..turn).for_each(|_| assert!(!phone.next(&mut m, &what)));
            m.retarget(true, false, phone.now);
            // (moving.rs `motion_tick`: it goes to where Home has its sign now, and that is not pressed any more)
            m.sign_at(Some(t));
            sign(&mut phone.home, t, TONE);
            let mut there = false;
            for _ in 0..turn {
                there |= phone.next(&mut m, &what);
            }
            if there {
                continue;
            }
            m.retarget(false, false, phone.now);
            while !phone.next(&mut m, &what) {
                // in the middle of the window there is its sign's one tone, or its page's, or both: never Home's ground, which is what lies beside the sign
                let l = m.look();
                let (x, y) = (((l.x0 + l.x1) / 2.0).clamp(0.0, W as f32 - 1.0) as usize, ((l.y0 + l.y1) / 2.0).clamp(0.0, H as f32 - 1.0) as usize);
                assert!(phone.glass()[y * W + x] & 255 > 0xf0, "{what}: {:08x} in the middle of the window", phone.glass()[y * W + x]);
            }
            assert!(phone.glass().iter().zip(&page).all(|(a, b)| levels(*a, *b) <= A_HAIR), "{what}: the page in the end");
        }
    }
}

#[test]
fn what_home_draws_while_an_application_lands_is_on_the_glass_in_the_end() {
    let (_, t) = TILES[0];
    let home = home(t);
    let page = page();
    let mut phone = Phone::new(home, &[(1, &page)], Some(1), 60);
    let mut m = on_home(Motion::closing(1, t, 0));
    let mut n = 0;
    while !phone.next(&mut m, "landing") {
        n += 1;
        // Home's clock, a sign that moves: a little of it, early and late
        if n == 4 || n == 17 {
            for y in 700..760 {
                phone.home[y * W + 400..y * W + 460].fill(0xff70_7000 + n);
            }
            let part = Rect { x: 400, y: 700, w: 60, h: 60 };
            phone.both(|s| s.stage.presented(HOME, part, Some(HOME)));
        }
    }
    phone.landed();
    assert!(phone.glass() == phone.home, "Home's newest, everywhere");
}

#[test]
fn a_finger_takes_a_window_on_its_way_home_and_no_frame_jumps() {
    let (name, t) = TILES[1];
    let (home, page) = (home(t), page());
    for (at, drag, opens) in [(3usize, 0, true), (6, 0, true), (4, -4, false), (4, 5, true)] {
        let mut phone = Phone::new(home.clone(), &[(1, &page)], Some(1), 60);
        let mut m = on_home(Motion::opened(1, t, 0));
        m.grab(360, 1590, 0);
        (1..=20u64).for_each(|k| {
            m.moved(360, 1590 - 12 * k as i32, k * 4_000_000);
        });
        phone.now = 84_000_000;
        assert!(m.release(phone.now));
        let what = format!("{name}, taken after {at}, drawn {drag}");
        let mut was: Option<[f32; 4]> = None;
        let mut most = 0.0f32;
        let mut on = |phone: &mut Phone, m: &mut Motion, held: bool| {
            let done = phone.next(m, &what);
            let l = m.look();
            let (e, _) = seen(phone.glass(), ((l.x0.max(0.0) + l.x1.min(W as f32)) / 2.0, (l.y0.max(0.0) + l.y1.min(H as f32)) / 2.0));
            if let Some(w) = was.filter(|_| !done) {
                let step = (0..4).map(|i| (e[i] - w[i]).abs()).fold(0.0, f32::max);
                // (taken, it goes on no faster than it went)
                assert!(!held || step <= most + 1.0, "{what}: held, it steps {step} after {most}");
                most = most.max(step);
            }
            was = Some(e);
            done
        };
        (0..at).for_each(|_| assert!(!on(&mut phone, &mut m, false)));
        let l = m.look();
        let (x, y) = (((l.x0 + l.x1) / 2.0) as i32, ((l.y0 + l.y1) / 2.0) as i32);
        assert!(m.take(x, y, phone.now), "{what}");
        for k in 1..=12 {
            m.moved(x, y + drag * k, phone.now + 8_000_000);
            assert!(!on(&mut phone, &mut m, true));
        }
        assert_eq!(m.release(phone.now + 4_000_000), !opens, "{what}");
        while !on(&mut phone, &mut m, false) {}
        let own = if opens { &page } else { &home };
        assert!(phone.glass().iter().zip(own).all(|(a, b)| levels(*a, *b) <= A_HAIR), "{what}: it ends as what it is");
    }
}

#[test]
fn a_sign_home_shows_pressed_is_seen_behind_a_window_too() {
    let (t, other) = (TILES[1].1, TILES[2].1);
    let mut before = home(t);
    sign(&mut before, other, 0xff60_7000);
    let page = page();
    let mut phone = Phone::new(before, &[(1, &page)], Some(1), 60);
    let mut m = on_home(Motion::closing(1, t, 0));
    let at = (other.y as usize + 200) * W + other.x as usize + 60;
    let mut soft = [0u32; 2];
    for n in 1..=8 {
        assert!(!phone.next(&mut m, "pressed behind"));
        if n == 4 {
            // Home draws another sign darker, under a finger, while it is still out of focus
            soft[0] = phone.glass()[at];
            sign(&mut phone.home, other, 0xff30_3800);
            let part = Rect { x: other.x, y: other.y, w: other.w, h: other.h };
            phone.both(|s| s.stage.presented(HOME, part, Some(HOME)));
        } else if n == 5 {
            soft[1] = phone.glass()[at];
        }
    }
    let red = soft.map(|p| p >> 16 & 255);
    assert!(red[1] * 3 < red[0] * 2, "seen in the next frame, as soft as the rest: {red:?}");
}

/// Home's other signs end where they always do, however far out of focus and dark they are: across the edge of one, the middle between its tone
/// and the ground is at that edge. Four edges are looked at, those the window is not over; how many that were.
fn stands_still(px: &[u32], what: &str) -> usize {
    const NEAR: usize = 70;
    let mut looked = 0;
    // the first sign's right side and its lower one, and the upper sides of the two at the foot
    for (edge, beside, across) in [(356, 246, true), (412, 190, false), (1240, 190, false), (1440, 530, false)] {
        let line: Vec<u32> = (edge - NEAR..edge + NEAR).map(|k| if across { px[beside * W + k] } else { px[k * W + beside] }).collect();
        if line.iter().any(|p| p & 255 != 0) {
            continue;
        }
        let light: Vec<f32> = line.iter().map(|p| ((p >> 16 & 255) + (p >> 8 & 255)) as f32).collect();
        let mean = |of: &[f32]| of.iter().sum::<f32>() / of.len() as f32;
        let middle = (mean(&light[..4]) + mean(&light[2 * NEAR - 4..])) / 2.0;
        let k = light.windows(2).position(|w| (w[0] - middle) * (w[1] - middle) <= 0.0).expect("an edge");
        let step = light[k + 1] - light[k];
        let is = (edge - NEAR + k) as f32 + 0.5 + if step == 0.0 { 0.0 } else { (middle - light[k]) / step };
        assert!((is - edge as f32).abs() < 0.9, "{what}: a sign of Home ends at {is}, not at {edge}");
        looked += 1;
    }
    looked
}

/// The owner, 25 December: "the motion when closing an app, returning to the home screen, that all the apps are gliding in the center on the home
/// screen, is not really smooth". (They were pushed aside by the window, and flowed back.)
#[test]
fn nothing_of_home_moves_while_a_window_opens_or_closes() {
    let (_, t) = TILES[1];
    let (home, page) = (home(t), page());
    for way in [Way::Open, Way::Key, Way::Flick] {
        let mut phone = Phone::new(home.clone(), &[(1, &page)], (way != Way::Open).then_some(1), 60);
        let mut m = match way {
            Way::Open => phone.opens(1, t, Motion::opening(1, t, 0), None),
            Way::Key => on_home(Motion::closing(1, t, 0)),
            Way::Flick => on_home(Motion::opened(1, t, 0)),
        };
        let what = format!("{way:?}");
        let mut looked = 0;
        if way == Way::Flick {
            m.grab(360, 1590, 0);
            for k in 1..=30u64 {
                m.moved(360, 1590 - 18 * k as i32, k * 16_666_667);
                assert!(!phone.next(&mut m, &what));
                looked += stands_still(phone.glass(), &what);
            }
            assert!(m.release(phone.now + 1_000_000));
        }
        while !phone.next(&mut m, &what) {
            looked += stands_still(phone.glass(), &what);
        }
        assert!(looked > 15, "{what}: {looked}");
    }
}

/// Applications draw straight into what a movement reads. One that draws on while its window moves (the phone and the Mac on Violet's page turn
/// 24 times a second) is seen as it was last handed over, never half done: her drawing was gone for a picture, five times in a slow swipe.
#[test]
fn what_an_application_is_drawing_is_never_seen_half_done() {
    let mut seed = 7u32;
    let mut dice = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % n
    };
    // where it draws: beside each other, over each other, one in another, at the glass's edges; and a sign of Home's that turns meanwhile
    let places = [(40, 300, 180, 200), (200, 320, 230, 160), (100, 900, 500, 60), (140, 910, 60, 30), (0, 1560, 720, 40), (300, 460, 100, 60)].map(|(x, y, w, h)| Rect { x, y, w, h });
    let own = |at: Rect, k: u32, px: &mut [u32]| (at.y..at.y + at.h).for_each(|y| (at.x..at.x + at.w).for_each(|x| px[y as usize * W + x as usize] = 0xff00_0000 | k * 7919 + (x * 31 + y * 17) as u32));
    let mut live = page();
    let mut whole = live.clone();
    let mut parts = Parts::default();
    for p in places {
        parts.handed(1, p, &Flat { px: &live, w: W });
    }
    let sign = vec![0xff12_3456u32; W * H];
    parts.handed(HOME, places[0], &Flat { px: &sign, w: W });
    let reads = |parts: &Parts, live: &[u32], whole: &[u32], what: &str, y: usize, a: usize, b: usize| {
        let mut row = vec![7u32; b - a];
        Whole { page: &Flat { px: live, w: W }, owner: 1, parts }.read(y, a, &mut row);
        assert!(row == whole[y * W + a..y * W + b], "{what}: row {y} from {a} to {b}");
    };
    for turn in 1..=120u32 {
        // it is drawing: what stood there is erased, or half of the new is there
        let p = places[dice(places.len() as u32) as usize];
        own(p, 0, &mut live);
        own(Rect { h: p.h / 2, ..p }, turn, &mut live);
        for _ in 0..40 {
            let (y, a) = (p.y as usize + dice(p.h as u32) as usize, dice(700) as usize);
            reads(&parts, &live, &whole, "drawing", y, a, a + 1 + dice((W - a) as u32) as usize);
        }
        reads(&parts, &live, &whole, "drawing", dice(H as u32) as usize, 0, W);
        // and hands it over
        own(p, turn, &mut live);
        parts.handed(1, p, &Flat { px: &live, w: W });
        whole.copy_from_slice(&live);
        (0..H).step_by(7).for_each(|y| reads(&parts, &live, &whole, "handed over", y, 0, W));
    }
    // as its window lands it is put on the glass the same way, though it draws at that moment
    let mut glass = whole.clone();
    own(places[1], 0, &mut live);
    glass.copy_from_slice(&live);
    parts.over(1, Rect::GLASS, &mut glass);
    assert!(glass == whole);
    // Home's is Home's
    let mut row = vec![0u32; W];
    Whole { page: &Flat { px: &live, w: W }, owner: HOME, parts: &parts }.read(400, 0, &mut row);
    assert!(row[40..220].iter().all(|p| *p == 0xff12_3456) && row[220..] == live[400 * W + 220..401 * W]);
    // one that draws more than a fifth of its page each time is read as it is (there is no time to keep that), and one that stands still too
    for much in [Rect::GLASS, Rect { x: 0, y: 200, w: 720, h: 330 }] {
        parts.handed(2, much, &Flat { px: &whole, w: W });
        Whole { page: &Flat { px: &live, w: W }, owner: 2, parts: &parts }.read(400, 0, &mut row);
        assert!(row == live[400 * W..401 * W]);
    }
    parts.forget(1);
    reads(&parts, &live, &live, "at rest", 400, 0, W);
}

/// One that draws all of its page anew while its window opens (every application does as it comes in front) lays the ground first and its keys last, straight into what the movement reads. What is seen is its page as it was last handed over: the same
/// opening as one in which it draws nothing, but for the sharpness of an edge. (28 December, the owner: "sometimes when opening apps buttons and pills etc flash".)
#[test]
fn a_page_drawn_anew_as_its_window_opens_keeps_its_keys() {
    // a page with a black key at its foot and lines of words
    let (page, ground) = (|| {
        let mut px = vec![PAPER; W * H];
        for y in (300..1300).filter(|y| y % 90 < 24) {
            px[y * W + 60..y * W + 500].fill(0xff00_0080);
        }
        for y in 1450..1560 {
            px[y * W + 40..y * W + 680].fill(0xffff_00ff);
        }
        px
    }, vec![PAPER; W * H]);
    let (_, t) = TILES[1];
    let home = home(t);
    let whole = Rect::GLASS;
    for (from, frames) in [(1usize, 2usize), (4, 3), (9, 2), (14, 3), (19, 4), (23, 2)] {
        let [mut still, mut drawing] = [0, 1].map(|_| Phone::new(home.clone(), &[(1, &page())], None, 60));
        let [mut a, mut b] = [&mut still, &mut drawing].map(|p| p.opens(1, t, Motion::opening(1, t, 0), None));
        let what = format!("drawn anew in frames {from} to {}", from + frames);
        let handed = |p: &mut Phone, frame: u32| {
            let px = p.pages[0].1.clone();
            p.both(|s| s.stage.handed(&Page { of: &Flat { px: &px, w: W }, owner: 1, frame }, whole));
        };
        handed(&mut drawing, 1);
        let mut n = 0;
        while !still.next(&mut a, &what) {
            if n == from {
                // it has laid its ground, and half of its words
                drawing.pages[0].1.copy_from_slice(&ground);
                drawing.pages[0].1[..800 * W].copy_from_slice(&page()[..800 * W]);
                drawing.both(|s| s.stage.at_work = true);
            } else if n == from + frames {
                drawing.pages[0].1.copy_from_slice(&page());
                handed(&mut drawing, 1);
                drawing.both(|s| s.stage.at_work = false);
            }
            assert!(!drawing.next(&mut b, &what));
            let other = still.glass().iter().zip(drawing.glass()).filter(|(a, b)| levels(**a, **b) > 150).count();
            assert!(other < 400, "{what}: {other} pixels are another colour in frame {n}");
            n += 1;
        }
        assert!(n > from + frames, "{what}: {n} frames");
    }
    // at work, but not on its page: that is as sharp as ever
    let [mut still, mut busy] = [0, 1].map(|_| Phone::new(home.clone(), &[(1, &page())], None, 60));
    let [mut a, mut b] = [&mut still, &mut busy].map(|p| p.opens(1, t, Motion::opening(1, t, 0), None));
    busy.both(|s| s.stage.at_work = true);
    while !still.next(&mut a, "still") {
        assert!(!busy.next(&mut b, "busy"));
        let other = still.glass().iter().zip(busy.glass()).filter(|(a, b)| levels(**a, **b) > A_HAIR).count();
        assert_eq!(other, 0, "at work, but not on its page");
    }
}

// ---- up into the top edge, for what came out of there

/// How a page that came out of the top edge goes back there, or comes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Up {
    Thrown,
    Slowly,
    WithoutAFinger,
    LetGoTooEarly,
    Down,
}

/// Home without any blue: the application's own sign stays there, for what comes out of the top edge is not away from it.
fn home_whole() -> Vec<u32> {
    home(TILES[1].1).iter().map(|p| p & 0xffff_ff00).collect()
}

/// How far down the page hangs in every column: all of it is all blue, and nothing of Home (`home_whole`) has any blue in it.
fn hangs(px: &[u32]) -> Vec<f32> {
    let mut deep = vec![0u32; W];
    for row in px.chunks_exact(W) {
        deep.iter_mut().zip(row).for_each(|(d, p)| *d += p & 255);
    }
    deep.iter().map(|d| *d as f32 / 255.0).collect()
}

/// A page of `paper` that came out of the top edge.
fn from_the_top(mut m: Motion, paper: u32) -> Motion {
    (m.ground, m.corner, m.paper) = (Some(GROUND), Some(CORNER), paper);
    m
}

/// The hand: how far up it is with its report `k` (4 ms apart), and how many there are.
fn hand(way: Up) -> Option<(fn(i32) -> i32, i32)> {
    match way {
        Up::Thrown => Some((|k| 16 * k, 24)),
        Up::Slowly => Some((|k| 5 * k, 200)),
        // (drawn up a little, and held there before it lets go)
        Up::LetGoTooEarly => Some((|k| (2 * k).min(110), 90)),
        Up::WithoutAFinger | Up::Down => None,
    }
}

/// One of them at the column `x`, every picture of it measured.
fn curtain(way: Up, x: i32, hz: u64) {
    let what = format!("{way:?} at {x}, {hz} Hz");
    let (home, page) = (home_whole(), page());
    let down = way == Up::Down;
    let mut phone = Phone::new(home.clone(), &[(1, &page)], (!down).then_some(1), hz);
    let mut m = from_the_top(if down { Motion::falling(1, 0) } else { Motion::upward(1, 0) }, PAPER);
    if down {
        phone.both(|s| {
            s.stage.behind_anew(HOME);
            s.last = Some(s.stage.begins(None));
        });
    }
    let mut was = hangs(phone.glass());
    let mut looked = 0;
    // each picture: whether it is over; by how much of a column it may differ from the one before, at most
    let mut picture = |phone: &mut Phone, m: &mut Motion, most: f32| -> bool {
        if phone.next(m, &what) {
            return true;
        }
        let (is, c) = (hangs(phone.glass()), m.look().curtain.expect("a curtain"));
        // the picture is where the numbers say it is (it hangs past the glass's foot at first)
        for (x, d) in is.iter().enumerate().step_by(9) {
            let should = c.deep(x as f32 + 0.5).min(H as f32);
            // (the page's round corners at the sides are steep: a column is only partly in them)
            let fine = if (112..W - 112).contains(&x) { 0.2 } else { 1.2 };
            assert!((d - should).abs() < fine, "{what}: column {x} is {d} deep, not {should}");
        }
        // its tip leans to the finger and stays near the middle, and from there it only rises to both shoulders, in one line: no corner in it but
        // the page's own round ones at the sides (three columns, each a tenth of a pixel off at most, may look like a bend of a third of
        // one; the line itself is looked at more closely in curtain.rs)
        let low = c.middle() as usize;
        assert!((311..=409).contains(&low), "{what}: {low}");
        for k in 112..W - 112 {
            let (a, b, d) = (is[k - 1], is[k], is[k + 1]);
            assert!(if k <= low { b >= a - 0.03 } else { b <= a + 0.03 }, "{what}: it goes back and forth at {k}: {a} {b}, its lowest at {low}");
            assert!((a - 2.0 * b + d).abs() < 0.3 || a.max(d) > H as f32 - 1.0, "{what}: a kink at {k}: {a} {b} {d}");
        }
        let step = was.iter().zip(&is).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(step <= most, "{what}: it jumps by {step} (at most {most})");
        // (let go, all of it goes one way)
        if !m.dragging() {
            // (one that a hand still drew up as it let go gives by a hair first)
            assert!(was.iter().zip(&is).all(|(a, b)| if m.home { b <= &(a + 0.05) } else { b >= &(a - 4.0) }), "{what}: it turns round");
        }
        looked += stands_still(phone.glass(), &what);
        was = is;
        false
    };
    // it goes no further than this in a picture (belly.rs `Glide`: all of its way times how quick it is, times 0.271), its shoulders half
    // as much again as they catch up with that
    let far = 1832.0 * 1.5 * 16.0 * 0.271 / hz as f32;
    let mut thrown = 0.0;
    if let Some((up, reports)) = hand(way) {
        m.grab(x, 1590, 0);
        let mut k = 0;
        while k < reports {
            let from = up(k);
            while k < reports && (k as u64 + 1) * 4_000_000 <= phone.now + phone.period {
                k += 1;
                m.moved(x, 1590 - up(k), k as u64 * 4_000_000);
            }
            // (as far as the hand, half as much again while its lowest point catches up with that, and what the hand will have gone by the
            // refresh the picture is for)
            assert!(!picture(&mut phone, &mut m, 3.0 * (up(k) - from) as f32 + 12.0));
        }
        thrown = 2.0 * (up(reports) - up(reports - 1)) as f32 * 250.0 / hz as f32;
        assert_eq!(m.release(phone.now + 1_000_000), way != Up::LetGoTooEarly, "{what}");
    } else if !down {
        m.retarget(true, false, 0);
    }
    let mut n = 0;
    while !picture(&mut phone, &mut m, far + thrown) {
        n += 1;
        assert!(n as f32 / (hz as f32) < 0.45, "{what}: it never arrives");
    }
    // it goes in, or comes, at a pace to the end: in the last picture drawn there is a little of it still to go, no more than its next step
    // takes, and all the rest is Home's own frame, or the page's, but for a hair
    let own = if m.home { &home } else { &page };
    let rows = if m.home { 0..60 } else { H - 60..H };
    // (what stands on the page may have one row still to go)
    let unlike = |y: usize| (y * W..(y + 1) * W).any(|i| [i, (i + W).min(W * H - 1)].iter().all(|j| levels(phone.glass()[i], own[*j]) > A_HAIR));
    assert!((0..H).all(|y| rows.contains(&y) || !unlike(y)), "{what}: the hand-over is seen");
    if m.home {
        phone.landed();
        assert!(phone.glass() == home, "{what}: Home, all of it");
    }
    // (one that is let go so early never uncovers a sign)
    assert!(looked > 4 || way == Up::LetGoTooEarly, "{what}: {looked}");
}

/// The owner, 25 December: "when you pull down the agent from the top and exit the agent from there … then it should also go back to that".
#[test]
fn what_came_out_of_the_top_edge_goes_up_into_it_as_a_curtain() {
    for (way, x, hz) in [
        (Up::Thrown, 360, 60),
        (Up::Thrown, 40, 60),
        (Up::Thrown, 640, 90),
        (Up::Slowly, 470, 60),
        (Up::Slowly, 20, 60),
        (Up::WithoutAFinger, 360, 60),
        (Up::LetGoTooEarly, 250, 60),
        (Up::Down, 360, 60),
        (Up::Down, 360, 90),
    ] {
        curtain(way, x, hz);
    }
}

/// Violet's page is as black as the drop round the camera: it runs into that, and nothing of it is left on Home when it is there.
#[test]
fn a_black_page_runs_into_the_drop_and_leaves_nothing_of_itself() {
    let black = vec![0xff00_0000; W * H];
    let light = home_whole().iter().map(|p| p | 0xff80_8080).collect::<Vec<u32>>();
    for drop in [true, false] {
        let mut phone = Phone::new(light.clone(), &[(1, &black)], Some(1), 60);
        phone.both(|s| s.stage.drop = drop);
        let mut m = from_the_top(Motion::upward(1, 0), 0xff00_0000);
        m.retarget(true, false, 0);
        // how much black there is in the columns of the drop, and beside it (Home has none; behind the window it is a little darker)
        let deep = |phone: &Phone, x: usize| (0..H).filter(|y| phone.glass()[y * W + x] >> 8 & 255 < 60).count();
        let (mut was, mut met) = ([H; 2], false);
        while !phone.next(&mut m, "black") {
            let is = [360, 60].map(|x| deep(&phone, x));
            assert!(is[0] <= was[0] && is[1] <= was[1], "it only goes up: {was:?} {is:?}");
            // (where it hangs deeper than the page itself does by now, that is the drop's)
            met |= is[0] as f32 > m.look().curtain.unwrap().tip + 10.0;
            was = is;
        }
        assert!(met == drop, "it runs into the drop where there is one: {drop}");
        // (its last picture has a little of it round the camera; the next is Home)
        assert!(phone.glass()[90 * W..].iter().zip(&light[90 * W..]).all(|(a, b)| levels(*a, *b) <= A_HAIR), "nothing of it is left under the drop");
        phone.landed();
        assert!(phone.glass() == light);
    }
}

/// The Moto G Play moves a pixel to or from memory in about 5.7 ns (a copy of the whole glass takes
/// 13 ms; from its own `frames` counters, 24 December), and a refresh is 16.7 ms.
#[test]
fn no_frame_moves_more_than_a_refresh_has_time_for() {
    let phone_ms = |px: u64| px as f64 * 5.7e-6;
    let (_, t) = TILES[1];
    let (home, page) = (home(t), page());
    for (way, all) in [(Way::Open, 250.0), (Way::Key, 125.0)] {
        let open = way == Way::Open;
        let mut phone = Phone::new(home.clone(), &[(1, &page)], (!open).then_some(1), 60);
        let mut m = phone.opens(1, t, if open { Motion::opening(1, t, 0) } else { Motion::closing(1, t, 0) }, None);
        if !open {
            phone.both(|s| s.last = None);
        }
        let mut took = Vec::new();
        while !phone.next(&mut m, "cost") {
            took.push(phone_ms(phone.moved));
        }
        let worst = took.iter().copied().fold(0.0, f64::max);
        let total: f64 = took.iter().sum();
        eprintln!("{way:?}: {} frames, {total:.0} ms of the phone's memory, the longest {worst:.1}: {:.1?}", took.len(), took);
        assert!(worst < 13.4, "{way:?}: a frame of {worst} ms: {took:.1?}");
        assert!(total < all, "{way:?}: {total} ms in all: {took:.1?}");
        if open {
            assert!(took[0] < 2.5, "its first frame comes right after the finger: {} ms", took[0]);
            assert!(took[1..9].iter().all(|ms| *ms < 9.0), "and the fast ones fit 90 a second too: {took:.1?}");
        } else {
            assert!(took[took.len() - 5..].iter().all(|ms| *ms < 2.5), "it lands with nothing but its window to draw: {took:.1?}");
        }
    }
    // in a hand, and then let go: Home gets lighter and sharper with every step of that, all of it is drawn again each time
    for up in [false, true] {
        let mut phone = Phone::new(home.clone(), &[(1, &page)], Some(1), 60);
        let mut m = if up { from_the_top(Motion::upward(1, 0), PAPER) } else { on_home(Motion::opened(1, t, 0)) };
        // (what is behind is read while the finger rests, before anything moves)
        phone.both(|s| s.stage.behind_anew(HOME));
        let of = Flat { px: &home, w: W };
        let own = Flat { px: &page, w: W };
        for s in &mut phone.sides {
            while s.stage.ahead(Some(&Page { of: &of, owner: HOME, frame: 1 }), Some(&Page { of: &own, owner: 1, frame: 1 })) {}
        }
        m.grab(360, 1590, 0);
        let mut took = Vec::new();
        for k in 1..=40u64 {
            m.moved(360, 1590 - 16 * k as i32, k * 16_666_667);
            assert!(!phone.next(&mut m, "in a hand"));
            took.push(phone_ms(phone.moved));
        }
        m.release(phone.now + 1_000_000);
        while !phone.next(&mut m, "let go") {
            took.push(phone_ms(phone.moved));
        }
        let worst = took.iter().copied().fold(0.0, f64::max);
        eprintln!("in a hand, up {up}: {} frames, the longest {worst:.1}: {took:.1?}", took.len());
        assert!(worst < 13.4, "up {up}: a frame of {worst} ms: {took:.1?}");
        assert!(took[took.len() - 4..].iter().all(|ms| *ms < 2.5), "up {up}: it lands with nothing but itself to draw: {took:.1?}");
    }
}

/// The frames as pictures, for the eye: with CLOSE_FRAMES set to a folder, and CLOSE_HOME and
/// CLOSE_APP to raw 720 x 1600 0xAARRGGBB frames (little-endian), each frame of a swipe into the
/// tile CLOSE_TILE ("x y w h") is written there as a PPM; CLOSE_WAY=open or key for the others, and out or back for a
/// place on the page of another application, whose corner and edge CLOSE_SPOT says ("37 9", a phone's).
#[test]
#[ignore]
fn close_frames_for_the_eye() {
    let read = |var: &str| -> Option<Vec<u32>> {
        let bytes = std::fs::read(std::env::var(var).ok()?).ok()?;
        Some(bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
    };
    let (Ok(out), Some(home), Some(app)) = (std::env::var("CLOSE_FRAMES"), read("CLOSE_HOME"), read("CLOSE_APP")) else { return };
    let t: Vec<i32> = std::env::var("CLOSE_TILE").unwrap_or_default().split_whitespace().filter_map(|w| w.parse().ok()).collect();
    let tile = Tile { x: t[0], y: t[1], w: t[2], h: t[3] };
    let way = std::env::var("CLOSE_WAY").unwrap_or_default();
    let mut phone = Phone::new(home, &[(1, &app)], (!matches!(way.as_str(), "open" | "out")).then_some(1), 60);
    let mut m = match way.as_str() {
        "open" => phone.opens(1, tile, Motion::opening(1, tile, 0), None),
        // (out of a place on the page of another application, whose picture CLOSE_HOME is, and back into it)
        "out" | "back" => {
            let of = phone.home.clone();
            phone.both(|s| {
                s.stage.behind_anew(HOME);
                s.last = Some(s.stage.begins(None));
                s.stage.take_sign(1, &Flat { px: &of, w: W }, tile);
            });
            let mut m = if way == "out" { Motion::opening(1, tile, 0) } else { Motion::opened(1, tile, 0) };
            let spot: Vec<i32> = std::env::var("CLOSE_SPOT").unwrap_or("37 9".into()).split_whitespace().filter_map(|w| w.parse().ok()).collect();
            m.put_on(HOME, spot[0], spot[1], Some(BESIDE), phone.home[(tile.y + tile.h / 2) as usize * W + tile.x as usize - 5]);
            if way == "back" {
                m.retarget(true, true, 0);
            }
            m
        }
        "key" => on_home(Motion::closing(1, tile, 0)),
        _ => on_home(Motion::opened(1, tile, 0)),
    };
    m.paper = app[600 * W + 6];
    if !m.onto {
        m.ground = Some(phone.home[(tile.y as usize - 4) * W + tile.x as usize + tile.w as usize / 2]);
    }
    let mut n = 0;
    let mut write = |phone: &Phone, m: &Motion| {
        n += 1;
        let l = m.look();
        eprintln!("frame {n}: {:.1} {:.1} {:.1} {:.1}, corner {:.1}, page {} sign {} veil {:.2}", l.x0, l.y0, l.w(), l.h(), l.corner, l.page, l.sign, l.veil);
        let mut ppm = format!("P6 {W} {H} 255\n").into_bytes();
        phone.glass().iter().for_each(|p| ppm.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{out}/close-{n:03}.ppm"), ppm).unwrap();
    };
    if !matches!(way.as_str(), "open" | "key" | "out" | "back") {
        m.grab(360, 1590, 0);
        for k in 1..=12u64 {
            m.moved(360, 1590 - k as i32 * 45, k * phone.period);
            phone.next(&mut m, "held");
            write(&phone, &m);
        }
        m.release(phone.now + 2_000_000);
    }
    while !phone.next(&mut m, "for the eye") {
        write(&phone, &m);
    }
}

/// On a phone, 24 December: Arrakis exits as it is swiped home. Home, in front since the finger let go,
/// stood small and dim under two of its own pictures for a minute: the movement was dropped with
/// its app and nobody showed Home again.
#[test]
fn an_app_gone_on_its_way_home_leaves_home_whole() {
    let (_, t) = TILES[1];
    let (home, page) = (home(t), page());
    let mut phone = Phone::new(home.clone(), &[(1, &page)], Some(1), 60);
    let mut m = on_home(Motion::opened(1, t, 0));
    assert!(!m.leaves_home_undrawn(true) && !m.leaves_home_undrawn(false), "an app standing whole");
    m.grab(360, 1590, 0);
    (1..=20u64).for_each(|k| {
        m.moved(360, 1590 - 12 * k as i32, k * 4_000_000);
    });
    phone.now = 84_000_000;
    assert!(m.release(phone.now));
    let mut dim = 0;
    while !phone.next(&mut m, "gone on its way home") {
        dim += u32::from(phone.glass() != home);
        assert!(m.leaves_home_undrawn(true), "its last drawing is not Home");
        assert!(!m.leaves_home_undrawn(false), "another app in front shows itself");
    }
    assert!(dim > 3, "{dim} frames of the way were not Home at rest");
    // moving.rs is not built for the host: its way out for a movement whose app is gone.
    let shipped = include_str!("../../../runtime/open/moving.rs");
    let out = shipped.split("|| owner.is_none() || !in_place {").nth(1).and_then(|s| s.split("\n            return;").next()).unwrap();
    let (cleared, shown) = (out.find("self.shell.motion = None;").unwrap(), out.find("self.refresh(h);").expect("Home is shown again"));
    assert!(cleared < shown && out.contains("leaves_home_undrawn("), "present() shows nothing while a movement is on");
}

#[test]
fn paired_refresh_requires_exact_visible_safe_released_app() {
    use crate::open::replacement::Eligibility;
    let ready = Eligibility { paired_agent: true, exact_front: true, framed: true,
        focused: true, awake: true, uncovered: true, stable: true, released: true };
    assert!(ready.allowed());
    // Home/another package, no frame, untrusted installer, display focus, lock,
    // permission sheet, gestures/pending opens and held touches all veto refresh.
    for blocked in [Eligibility { paired_agent: false, ..ready },
        Eligibility { exact_front: false, ..ready }, Eligibility { framed: false, ..ready },
        Eligibility { focused: false, ..ready }, Eligibility { awake: false, ..ready },
        Eligibility { uncovered: false, ..ready }, Eligibility { stable: false, ..ready },
        Eligibility { released: false, ..ready }] {
        assert!(!blocked.allowed());
    }
}

#[test]
fn paired_refresh_holds_only_until_its_frame_or_deadline() {
    use crate::open::replacement::Replacement;
    for pid in 1..50 {
        let hold = Replacement::launched(pid, 100);
        assert!(hold.first_frame(pid));
        assert!(!hold.first_frame(pid + 1));
        assert!(!hold.expired(101, true));
        assert!(hold.expired(101, false)); // focus/lock/consent/power cancelled
        assert!(hold.expired(hold.deadline(), true));
        assert_eq!(hold.deadline(), 3_000_000_100);
    }
    assert_eq!(Replacement::launched(1, u64::MAX).deadline(), u64::MAX);
}

#[test]
fn paired_refresh_never_replays_touches_and_home_edges_remain_available() {
    use crate::open::{app_motion::{W,H}, replacement::Replacement};
    assert!(!Replacement::home_contact(W/2, H/2, true));
    assert!(!Replacement::home_contact(W/2, H-1, false));
    assert!(Replacement::home_contact(W/2, H-1, true));
    assert!(Replacement::home_contact(W/2, 1, true));
    assert!(!Replacement::home_contact(-1, H-1, true));
    assert!(!Replacement::home_contact(W, H-1, true));
}

#[test]
fn paired_refresh_legacy_duplicate_open_is_exact_and_bounded() {
    use crate::open::replacement::Receipt;
    let done = Receipt::new("/apps/counter".into(), 7, 10);
    assert!(!done.matches("/apps/counter", 7, 11, true));
    assert!(done.matches("/apps/counter", 7, 11, false));
    assert!(!done.matches("/apps/counter2", 7, 11, false));
    assert!(!done.matches("/apps/counter", 8, 11, false));
    assert!(!done.matches("/apps/counter", 7, 5_000_000_010, false));
}
