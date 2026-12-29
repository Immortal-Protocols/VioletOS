use super::*;
use crate::{card::CARD, liquid::REST};
use violet::Rect;

const BAR: Shape = Shape { h: 106.0, ..CARD };
const IN_BAR: (f32, f32) = (46.0, 86.0);
/// A sign, two lines and a key, white on black, as they stand in a message.
fn written() -> Canvas {
    let mut cv = Canvas::new(720, 620);
    cv.fill(cv.bounds(), BLACK);
    for r in [[96, 92, 176, 172], [200, 96, 400, 120], [200, 140, 440, 164], [500, 92, 624, 172]] {
        cv.fill(Rect::new(r[0], r[1], r[2], r[3]), 0xffff_ffff);
    }
    cv
}
/// Black on its way from the drop round the camera to a message.
fn black(k: f32) -> Shape {
    let to = |a: f32, b: f32| a + (b - a) * k;
    Shape { x: 180.0, w: to(REST.w, BAR.w), h: to(REST.h, BAR.h), r: to(REST.r, BAR.r), k: to(REST.k, BAR.k) }
}
/// From where to where anything is lit (device pixels).
fn lit(cv: &Canvas, rows: usize, over: u32) -> [usize; 4] {
    let mut b = [720, 1600, 0, 0];
    for y in 0..rows {
        for x in (0..720).filter(|x| cv.px[y * 720 + x] & 255 > over) {
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
        }
    }
    b
}

/// At rest it stands where it is written, in black that is larger, too; on its way it is as large as the room for it, never under the camera and never beside the black.
#[test]
fn it_goes_with_the_black() {
    assert_eq!(Carried::by(&BAR, &BAR, HEAD, IN_BAR), None);
    assert_eq!(Carried::by(&Shape { h: 300.0, ..CARD }, &BAR, HEAD, IN_BAR), None);
    assert_eq!(Carried::by(&Shape { w: BAR.w + 1.0, h: BAR.h + 2.0, ..BAR }, &BAR, HEAD, IN_BAR), None, "black that passes its place leaves it there");
    let mut was = 0.0;
    for i in 1..60 {
        let now = black(i as f32 / 60.0);
        let Some(by) = Carried::by(&now, &BAR, HEAD, IN_BAR) else { assert!(i > 58, "{i}"); continue };
        assert!(by.size >= was, "{i}: {by:?}");
        // (it ends 12 before the card's sides and its foot, and there is always something of that left)
        assert!(by.size < 0.02 || by.to(40.0, 0) > now.x - now.w + 2.0 * by.size && by.to(320.0, 0) < now.x + now.w - 2.0 * by.size && by.to(86.0, 1) < now.h - 2.0 * by.size, "{i}: {by:?}");
        assert!(by.size < 0.1 || by.to(46.0, 1) > HEAD - 0.5, "{i}: behind the camera");
        assert!(by.light() == 0.0 || by.size > 0.14);
        was = by.size;
    }
}

/// A finger pushes a card up: what is written goes up with it, as large as it is, as long as there is room for it; then it gets smaller, and is never cut.
#[test]
fn pushed_up_it_goes_along_first() {
    for (open, written) in [(BAR, IN_BAR), (Shape { h: 290.0, ..CARD }, (52.0, 278.0))] {
        let mut was = (open.h, 1.0);
        for i in 1..(open.h - HEAD - 8.0) as i32 {
            let now = Shape { h: open.h - i as f32, ..open };
            let by = Carried::by(&now, &open, HEAD, written).unwrap_or(Carried::stands(false));
            let (top, foot) = (by.to(written.0, 1), by.to(written.1, 1));
            assert!(top >= HEAD - 1.0 && foot < now.h && foot <= was.0 + 0.01 && by.size <= was.1, "{i}: {top} to {foot} of {}", now.h);
            assert!(i as f32 > 0.12 * (open.h - HEAD) || by.size > 0.86, "{i}: {}", by.size);
            was = (foot, by.size);
        }
    }
}

/// The picture of it is where it says it is, as sharp as that is said, and dark where nothing is; once it is all but there it is what was drawn, but for a hair.
#[test]
fn its_picture_is_where_it_says() {
    let (cv, mut out, mut small) = (written(), Canvas::new(720, 620), Smaller::new(620));
    out.fill(out.bounds(), 0xff12_3456);
    let of = [96.0, 92.0, 624.0, 172.0];
    for (n, k) in [0.2, 0.35, 0.5, 0.65, 0.8, 0.9, 0.95].into_iter().enumerate() {
        for soft in [0.0, 0.5, 1.0] {
            let by = Carried::by(&black(k), &BAR, HEAD, IN_BAR).unwrap();
            let end = small.lay(&mut out, &cv, (1.0, 1), 228, &by, soft);
            assert!(end <= (black(k).h * 2.0) as usize + 28, "{k}: {end}");
            assert!(out.px[end * 720..].iter().all(|c| *c == BLACK || *c == 0xff12_3456) && (n > 0 || out.px[..end * 720].iter().all(|c| c >> 24 == 255)));
            let b = lit(&out, end, 127);
            // (a line that is thinner than a pixel is wide out of focus is not half lit any more: then only where the thick ones are)
            let want = [by.to(of[0] / 2.0, 0), by.to(of[1] / 2.0, 1), by.to(of[2] / 2.0, 0), by.to(of[3] / 2.0, 1)].map(|v| v * 2.0);
            let near = 1.5 + 3.0 * soft;
            assert!(b.iter().zip(want).all(|(is, want)| (*is as f32 - want).abs() <= near), "{k}, {soft} out of focus: {b:?} and not {want:?}");
        }
    }
    // the same picture of the same thing is not made twice, another one is
    let by = Carried::by(&black(0.95), &BAR, HEAD, IN_BAR).unwrap();
    let dark = Canvas::new(720, 620);
    small.lay(&mut out, &dark, (1.0, 1), 228, &by, 1.0);
    let before = lit(&out, 228, 127);
    small.lay(&mut out, &dark, (1.0, 2), 228, &by, 1.0);
    assert!(before[2] > before[0] && lit(&out, 228, 20) == [720, 1600, 0, 0]);
}

/// At its place, and as clear as it is drawn, its picture is what was drawn, all of it.
#[test]
fn at_its_place_it_is_what_was_drawn() {
    let (cv, mut out, mut small) = (written(), Canvas::new(720, 620), Smaller::new(620));
    let end = small.lay(&mut out, &cv, (1.0, 1), 228, &Carried::stands(false), 0.0);
    assert!(end >= 228 && out.px[..228 * 720] == cv.px[..228 * 720]);
    small.lay(&mut out, &cv, (1.0, 1), 228, &Carried::stands(false), 1.0);
    let b = lit(&out, 228, 127);
    assert!(b.iter().zip([96, 92, 624, 172]).all(|(a, b)| a.abs_diff(b) <= 5), "{b:?}");
}
