//! The question's card: its way, its shape, and what is written on it (ask_card.rs). What it is to say and who may answer it: tests/server.rs.
use super::*;
use crate::{display::{CLASSIC_W, PIXELS, TAIL_WORDS}, scene::{Rect, H}, trusted::Ask};

/// A sheet to draw on.
pub struct Sheet(Vec<u32>);
impl Hardware for Sheet {
    fn classic_row(&mut self, _client: u32, _y: usize, _out: &mut [u32; CLASSIC_W]) {}
    fn scanout(&mut self) -> &mut [u32] {
        &mut self.0
    }
    fn ticks(&mut self) -> u32 {
        0
    }
    fn ticks_per_ms(&mut self) -> u32 {
        1000
    }
    fn glyph(&self, _c: u8) -> Option<[u8; 5]> {
        None
    }
}
pub const PAGE: u32 = 0xffb4_78c8;
pub fn on_page(draw: impl FnOnce(&mut Pen<Sheet>)) -> Vec<u32> {
    let mut s = Sheet(vec![PAGE; PIXELS + TAIL_WORDS]);
    draw(&mut Pen::new(&mut s, Rect::new(0, 0, W, H)));
    s.0
}
fn asks() -> Vec<Ask> {
    let share = Ask::new(7, trusted::CAP_SCREEN_ONCE, b"Notes", false);
    let pair = Ask::pair(7, b"Headphones", b"482913", trusted::PAIR_NUMERIC);
    let system = Ask::owner_os(7, trusted::CAP_OWNER_TRY, b"A MacBook Pro with a long name", *b"1A2B-3C4D");
    vec![share, pair, system]
}
fn way_there(open: bool, from: Way) -> Vec<Way> {
    let mut w = from;
    let mut all = Vec::new();
    loop {
        let there = w.step(1.0 / 60.0, open, true);
        all.push(w);
        assert!(all.len() < 60, "it never rests");
        if there { return all; }
    }
}

/// It comes and goes in the time every card of the phone does (apps/lib/violet/src/faceplate/pours.rs, its tests): there but for a fiftieth after 13 pictures, too large once by a fiftieth, and no second swing; back in as many. Turned
/// round on its way it goes on from where it is, as fast as it is.
#[test]
fn it_comes_and_goes_in_the_time_of_the_phones_cards() {
    let comes = way_there(true, Way::SHUT);
    let at = |w: &[Way]| w.iter().map(|w| w.at).collect::<Vec<_>>();
    let up = at(&comes);
    let there = up.iter().position(|k| *k >= 0.98).unwrap() + 1;
    let most = up.iter().cloned().fold(0.0, f32::max);
    assert!((12..=16).contains(&there) && up.len() <= 27 && (1.008..1.03).contains(&most), "{there}, {}, {most}", up.len());
    let top = up.iter().position(|k| *k == most).unwrap();
    assert!(up[..=top].windows(2).all(|w| w[1] > w[0]) && up[top..].iter().all(|k| *k > 0.998), "no second swing: {up:?}");
    let down = at(&way_there(false, Way::OPEN));
    let small = down.iter().position(|k| *k <= 0.05).unwrap() + 1;
    assert!((10..=15).contains(&small) && down.iter().all(|k| *k >= -1e-4) && down.windows(2).all(|w| w[1] <= w[0]), "{small}: {down:?}");
    for n in 1..14 {
        let back = way_there(false, comes[n]);
        let speed = comes[n].at - comes[n - 1].at;
        assert!((back[0].at - comes[n].at - speed).abs() < 0.035, "picture {n}: it turns without a jerk, {} after {}", back[0].at - comes[n].at, speed);
        assert_eq!(back.last(), Some(&Way::SHUT));
    }
}

/// Where it comes from it is the black round the camera, dot for dot what Display draws there otherwise; and it is that or more in every picture, the same at both sides, without a hole.
#[test]
fn its_black_is_the_islands() {
    let drop = include_bytes!("../drop.alpha");
    let row = |b: &Body, y: u32| {
        let px = on_page(|p| b.row(p, y));
        px[(y * W) as usize..((y + 1) * W) as usize].iter().map(|c| 1.0 - (c >> 16 & 255) as f32 / 180.0).collect::<Vec<_>>()
    };
    let rest = Body::new(0.0, 500.0, 0.0);
    for y in 0..72 {
        let r = row(&rest, y);
        for x in 0..112 {
            let is = drop[(y * 112) as usize + x] as f32 / 255.0;
            assert!((r[360 + x] - is).abs() < 0.12, "({x}, {y}): {} and {is}", r[360 + x]);
        }
    }
    let mut was = vec![0.0; 720];
    for k in [0.0, 0.05, 0.15, 0.3, 0.5, 0.7, 0.9, 1.0] {
        let b = Body::new(k, 560.0, 0.0);
        for y in [10, 50, 200, 500] {
            let r = row(&b, y);
            assert!((0..360).all(|x| (r[x] - r[719 - x]).abs() < 0.01), "{k}, {y}: both sides");
            if y == 50 {
                assert!(r.iter().zip(&was).all(|(a, b)| a >= &(b - 0.01)), "{k}: it only gets more");
                let inside: Vec<usize> = (100..620).filter(|x| r[*x] > 0.5).collect();
                assert!(inside.windows(2).all(|w| w[1] == w[0] + 1), "{k}: no hole");
                was = r;
            }
        }
    }
    // open it leaves 28 points of the page at both sides (topedge/src/card.rs)
    let r = row(&Body::new(1.0, 560.0, 0.0), 250);
    assert!(r[55] < 0.01 && r[56] > 0.95 && r[663] > 0.95 && r[664] < 0.01, "{:?}", &r[52..60]);
}

/// What is written goes with the black: in every picture, coming and going, all of it is well within that, none of it is behind the camera, it is in the middle, and it gets larger as the card does. The keys are drawn where they are judged.
#[test]
fn what_is_written_goes_with_it() {
    for (which, ask) in asks().iter().enumerate() {
        let asked = super::super::asked(Some(ask), false);
        let ways = way_there(true, Way::SHUT).into_iter().chain(way_there(false, Way::OPEN));
        let mut wide = 0;
        for (n, way) in ways.enumerate() {
            let card = Card::new(&asked, &way, 0.0);
            let bare = on_page(|p| (0..card.rows()).for_each(|y| card.body.row(p, y)));
            let px = on_page(|p| card.draw(p));
            let lit = |x: usize, y: usize| px[y * 720 + x] != bare[y * 720 + x];
            let (mut l, mut r, mut t, mut b) = (720, 0, 1600, 0);
            for y in 0..card.rows() as usize + 8 {
                for x in 0..720 {
                    if lit(x, y) {
                        assert_eq!(bare[y * 720 + x], BLACK, "question {which}, picture {n}: ({x}, {y}) is on the black's edge or beside it");
                        (l, r, t, b) = (l.min(x), r.max(x), t.min(y), b.max(y));
                    }
                }
            }
            // (as good as nothing is seen of it yet, or any more)
            if l > r || way.clear().0 < 0.2 { continue; }
            assert!(t as u32 >= trusted::BAND_H, "question {which}, picture {n}: row {t} is behind the camera");
            assert!((l as i32 + r as i32 - 719).abs() <= 3, "question {which}, picture {n}: {l} to {r}");
            assert!(way.leaves > 0.0 || n > 20 || r - l + 2 >= wide, "question {which}, picture {n}: it only gets larger");
            wide = if way.leaves > 0.0 { 0 } else { r - l };
        }
        let card = Card::new(&asked, &Way::OPEN, 0.0);
        let px = on_page(|p| card.draw(p));
        for (b, tone) in [(trusted::ALLOW, WHITE), (trusted::DENY, GREY)] {
            let [x, y, w, h] = trusted::studio_rect(b, card.keys_y);
            let at = |x: u32, y: u32| px[(y * W + x) as usize];
            assert_eq!([at(x + w / 2, y + 2), at(x + w / 2, y + h - 3), at(x + 3, y + h / 2), at(x + w - 4, y + h / 2)], [tone; 4]);
            assert_eq!([at(x + w / 2, y - 2), at(x + w / 2, y + h + 1), at(x - 2, y + h / 2), at(x + w + 1, y + h / 2), at(x + 4, y + 4)], [BLACK; 5]);
        }
        // as far from the foot of the card as from its sides
        assert_eq!(card.body.h as u32, card.keys_y + trusted::STUDIO_KEY + trusted::STUDIO_IN);
    }
}

/// Drawn a strip of rows at a time, in memory, it is what it is drawn at once.
#[test]
fn a_strip_at_a_time_it_is_the_same() {
    let ask = &asks()[1];
    let asked = super::super::asked(Some(ask), false);
    for way in [way_there(true, Way::SHUT)[6], Way::OPEN] {
        let card = Card::new(&asked, &way, 0.0);
        let whole = on_page(|p| card.draw(p));
        let mut s = Sheet(Vec::new());
        for y in (0..H).step_by(16) {
            let mut strip = vec![PAGE; 16 * W as usize];
            card.draw(&mut Pen { hw: &mut s, clip: Rect::new(0, y, W, y + 16), row: Some((y, &mut strip[..])) });
            assert!(strip[..] == whole[(y * W) as usize..((y + 16) * W) as usize], "from row {y}");
        }
    }
}

/// The point is small, white and round, on black of Display's own, whatever lies there; and beside the camera, not under it.
#[test]
fn the_point_is_white_on_black_of_its_own() {
    let px = on_page(|p| point(p, 1.0));
    let at = |x: u32, y: u32| px[(y * W + x) as usize];
    assert_eq!((at(400, 44), at(400, 37), at(392, 44), at(407, 44)), (WHITE, BLACK, BLACK, BLACK));
    let white = px.iter().filter(|c| **c == WHITE).count();
    assert!((28..=60).contains(&white), "4 points across: {white}");
    assert!((0..W * H).filter(|i| px[*i as usize] != PAGE).all(|i| (388..413).contains(&(i % W)) && (32..57).contains(&(i / W))));
    assert_eq!(on_page(|p| point(p, 0.0)).iter().filter(|c| **c != PAGE).count(), 0);
    // on its way nothing of it is beside the black round the camera, and it only gets clearer and goes one way
    let (mut was, mut lit) = (0, 0);
    for k in 0..=40 {
        let seen = k as f32 / 40.0;
        let body = Body::new(0.0, 0.0, smooth(0.0, 1.0, seen));
        let bare = on_page(|p| (0..90).for_each(|y| body.row(p, y)));
        let px = on_page(|p| { (0..90).for_each(|y| body.row(p, y)); point(p, seen) });
        assert!(px.iter().zip(&bare).all(|(a, b)| a == b || *b == BLACK), "{k}: it is beside the black");
        let bright: Vec<(usize, u32)> = px.iter().enumerate().filter(|(i, c)| i / 720 == 44 && bare[*i] == BLACK && **c & 255 > 0).map(|(i, c)| (i % 720, c & 255)).collect();
        if let Some(at) = bright.iter().max_by_key(|b| b.1) {
            let middle = bright.iter().map(|b| b.0).sum::<usize>() / bright.len();
            assert!(at.1 >= lit && middle >= was, "{k}: {at:?} after {lit}, {middle} after {was}");
            (was, lit) = (middle, at.1);
        }
    }
    assert!(lit > 250 && (399..=400).contains(&was), "{lit} at {was}");
}
