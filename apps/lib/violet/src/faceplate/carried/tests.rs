use super::*;
use crate::faceplate::{self as fp, Typography, SCALE};

const WHITE: Color = 0xFFFF_FFFF;
const INK: Color = 0xFF0F_0F0F;
fn paper() -> Canvas {
    let mut c = Canvas::new(400, 160);
    c.fill(c.bounds(), 0xFFF0_F0F0);
    c
}
/// Where the middle of what is darker than the paper lies.
fn middle(c: &Canvas) -> [f64; 2] {
    let (mut all, mut x, mut y) = (0.0, 0.0, 0.0);
    for (i, p) in c.px.iter().enumerate() {
        let d = f64::from(240 - (p & 255).min(240));
        (all, x, y) = (all + d, x + d * (i % c.w) as f64, y + d * (i / c.w) as f64);
    }
    [x / all, y / all]
}
fn words(f: &Typography, x: f32, y: f32) -> Mask {
    let style = fp::studio::text_style();
    Mask::of(fp::bounds(x - 2.0, y, f.width(style, "Talk to her") + 4.0, 24.0), |cv, dx, dy| f.label(cv, style, "Talk to her", x + dx as f32 / SCALE, y + dy as f32 / SCALE, WHITE))
}

/// Where it rests it is what drawing it there gives, to the bit, wherever that is.
#[test]
fn at_rest_it_is_what_is_drawn_there() {
    let (_worn, f) = (fp::look::hold_worn(), Typography::load());
    for (x, y) in [(20.0, 20.0), (20.5, 21.0), (33.25, 20.5), (41.5, 30.0)] {
        let (mut drawn, mut carried) = (paper(), paper());
        f.label(&mut drawn, fp::studio::text_style(), "Talk to her", x, y, INK);
        words(&f, x, y).lay(&mut carried, [0.0; 2], 1.0, INK);
        let far = drawn.px.iter().zip(carried.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap();
        assert_eq!(far, 0, "{x} {y}");
    }
}

/// On a dark page an ink is exchanged for the dark's, as a label's is; one that is meant as it stands (`dusk::own`) stays, at its own size and at another.
#[test]
fn a_colour_that_is_meant_as_it_stands_stays() {
    let (_worn, f, own) = (fp::look::hold_worn(), Typography::load(), crate::dusk::own(INK));
    for size in [1.0, 0.97] {
        let darkest = |ink: Color| {
            let mut c = Canvas::new(400, 160);
            c.fill(c.bounds(), 0xFF80_8080);
            c.in_the_dark(true);
            words(&f, 40.0, 30.0).lay_sized(&mut c, [80.0, 60.0], size, [0.0; 2], 1.0, ink);
            c.px.iter().map(|p| p & 255).fold((255, 0), |(low, high), p| (low.min(p), high.max(p)))
        };
        assert!(darkest(own).0 <= 0x20 && darkest(own).1 == 0x80, "{size}: {:x?}", darkest(own));
        assert!(darkest(INK).0 == 0x80 && darkest(INK).1 >= 0xD0, "{size}: {:x?}", darkest(INK));
    }
}

/// On its way it is where it is said to be, also between two pixels, and never jumps: its middle goes as far as it is carried.
#[test]
fn on_its_way_it_never_goes_in_steps() {
    let (_worn, f) = (fp::look::hold_worn(), Typography::load());
    let (it, mut was) = (words(&f, 40.0, 30.0), None::<[f64; 2]>);
    for n in (0..=60).rev() {
        let by = [n as f32 * 0.11, n as f32 * -0.07];
        let mut c = paper();
        it.lay(&mut c, by, 1.0, INK);
        let at = middle(&c);
        if let Some(w) = was {
            // (as near as eight bits a pixel can say it; in steps it would be nothing, nothing, one)
            assert!((w[0] - at[0] - 0.11).abs() < 0.035 && (at[1] - w[1] - 0.07).abs() < 0.035, "{n}: {:?}", [w[0] - at[0], at[1] - w[1]]);
        }
        was = Some(at);
    }
}

/// A little larger or smaller it keeps its middle, and at its own size it is itself.
#[test]
fn its_size_comes_to_rest_without_a_step() {
    let (_worn, f) = (fp::look::hold_worn(), Typography::load());
    let it = words(&f, 40.0, 30.0);
    let r = it.room();
    let about = [(r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0];
    let light = |c: &Canvas| c.px.iter().map(|p| u64::from(240 - (p & 255).min(240))).sum::<u64>() as f64;
    let mut own = paper();
    it.lay(&mut own, [0.0; 2], 1.0, INK);
    for n in 1..=20 {
        let size = 1.0 - 0.004 * n as f32;
        let mut c = paper();
        it.lay_sized(&mut c, about, size, [0.0; 2], 1.0, INK);
        let (a, b) = (middle(&own), middle(&c));
        let off: [f64; 2] = std::array::from_fn(|k| (a[k] + 0.5 - f64::from(about[k])) * f64::from(size - 1.0));
        // (thin strokes are met a little unevenly by the pixels, the less the nearer it is to its own size)
        let near = 0.03 + 0.008 * n as f64;
        assert!((b[0] - a[0] - off[0]).abs() < near && (b[1] - a[1] - off[1]).abs() < near, "{size}: {:?} {off:?}", [b[0] - a[0], b[1] - a[1]]);
        assert!((light(&c) / light(&own) / f64::from(size * size) - 1.0).abs() < 0.05, "{size}: {}", light(&c) / light(&own) / f64::from(size * size));
    }
}

/// A tile with round corners and a word in it, carried: at rest it is the tile; what is round its corners is the page.
#[test]
fn a_picture_keeps_what_is_open_open() {
    let (_worn, f) = (fp::look::hold_worn(), Typography::load());
    let draw = |cv: &mut Canvas, dx: i32, dy: i32| {
        let r = Rect::new(40 + dx, 20 + dy, 240 + dx, 120 + dy);
        cv.soft_rect(r, 30.0, 0xFF20_4060);
        f.label(cv, fp::studio::text_style(), "Mod", 40.0 + dx as f32 / SCALE, 30.0 + dy as f32 / SCALE, WHITE);
    };
    let (mut drawn, mut carried) = (paper(), paper());
    draw(&mut drawn, 0, 0);
    let it = Picture::of(&drawn, Rect::new(36, 16, 244, 124), draw);
    it.lay(&mut carried, [0.0; 2], 1.0);
    let far = drawn.px.iter().zip(carried.px.iter()).map(|(a, b)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap();
    assert!(far <= 2, "{far}");
    // half a pixel to the right: its left edge is half there
    let mut c = paper();
    it.lay(&mut c, [0.5, 0.0], 1.0);
    let edge = c.get(40, 70) >> 16 & 255;
    assert!((130..=142).contains(&edge), "{edge}");
    assert_eq!(c.get(20, 70), 0xFFF0_F0F0);
}
