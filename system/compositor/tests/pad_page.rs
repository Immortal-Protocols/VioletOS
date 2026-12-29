//! The phone's lock and pad: what is drawn, and where (pad_page.rs). When it comes and what a touch does: tests/server.rs.
use super::*;
use super::super::ask_card::tests::{on_page, PAGE};

fn pad(mode: Mode, keyboard: bool) -> Pad {
    Pad { mode, keyboard, shift: false, title: "LOCKED", note: "", wait: 0, notes: 0, warnings: 0, finger: "", typed: 0, wrong: None }
}
fn drawn(pad: &Pad, way: &Way) -> Vec<u32> {
    on_page(|p| Page::new(pad, way, &Body::new(0.0, 0.0, 0.0)).draw(p))
}
/// From where to where two pictures differ.
fn differ(a: &[u32], b: &[u32]) -> Option<[u32; 4]> {
    (0..W * 1600).filter(|i| a[*i as usize] != b[*i as usize]).map(|i| (i % W, i / W)).fold(None, |all, (x, y)| {
        let [l, t, r, f] = all.unwrap_or([x, y, x, y]);
        Some([l.min(x), t.min(y), r.max(x), f.max(y)])
    })
}

/// Every key is drawn within the rectangle its touch is judged by, and there is something of each: on the pad and on the keyboard, with Cancel and without. Between them all is black, but for the lines over them.
#[test]
fn every_key_is_where_its_touch_is() {
    for (mode, keyboard) in [(Mode::Lock, false), (Mode::Lock, true), (Mode::Entry, false), (Mode::Entry, true)] {
        let px = drawn(&pad(mode, keyboard), &Way::OPEN);
        let cancel = mode == Mode::Entry;
        let rects: Vec<[u32; 4]> = if keyboard { trusted::kb_keys(cancel).map(|n| trusted::kb_key(n).1).collect() } else { trusted::pad_keys(cancel).map(trusted::pad_rect).collect() };
        let within = |x: u32, y: u32| rects.iter().any(|[a, b, w, h]| (*a..a + w).contains(&x) && (*b..b + h).contains(&y));
        for y in 600..1600 {
            for x in 0..W {
                assert!(px[(y * W + x) as usize] == BLACK || within(x, y), "{mode:?}, keyboard {keyboard}: ({x}, {y}) is lit, and no key is there");
            }
        }
        for [x, y, w, h] in rects {
            let lit = (y..y + h).flat_map(|b| (x..x + w).map(move |a| (a, b))).filter(|(a, b)| px[(b * W + a) as usize] != BLACK).count();
            assert!(lit > 300, "{mode:?}, keyboard {keyboard}: the key at {x}, {y}");
        }
    }
}

/// Of a passcode nothing is seen but how many characters it has; as many as there may be have room, in the middle.
#[test]
fn it_says_how_many_and_nothing_else() {
    let mut it = pad(Mode::Lock, false);
    let none = drawn(&it, &Way::OPEN);
    for n in [1, 4, 6, 14, 15, 32] {
        it.typed = n;
        let [l, t, r, b] = differ(&drawn(&it, &Way::OPEN), &none).unwrap();
        assert!((l as i32 + r as i32 - 719).abs() <= 1 && l > 20 && t >= DOTS_Y - 11 && b <= DOTS_Y + 11, "{n}: {l} to {r}, {t} to {b}");
    }
}

/// A wrong one shakes them, to both sides, less and less, and in the end they are gone; nothing else moves.
#[test]
fn a_wrong_one_shakes_the_dots() {
    let mut it = pad(Mode::Lock, false);
    let none = drawn(&it, &Way::OPEN);
    it.typed = 4;
    let middle = |it: &Pad| differ(&drawn(it, &Way::OPEN), &none).map(|[l, t, r, b]| { assert!(t >= DOTS_Y - 11 && b <= DOTS_Y + 11); (l + r) as f32 / 2.0 - 359.5 });
    assert_eq!(middle(&it), Some(0.0));
    let way: Vec<f32> = (0..=23).filter_map(|i| { it.wrong = Some(i as f32 / 60.0); middle(&it) }).collect();
    let (most, least) = (way.iter().cloned().fold(0.0, f32::max), way.iter().cloned().fold(0.0, f32::min));
    assert!((14.0..=22.0).contains(&most) && (-22.0..=-10.0).contains(&least), "{way:?}");
    assert!(way[16..].iter().all(|v| v.abs() < 9.0) && way.windows(2).all(|w| (w[1] - w[0]).abs() < 18.0), "{way:?}");
    it.wrong = Some(SHAKES);
    assert_eq!(middle(&it), None);
}

/// On its way it is as large as the black is by now, none of it beside that nor behind the camera; and once the black is all of the glass nothing of the page is seen any more.
#[test]
fn it_goes_with_the_black() {
    let it = Pad { typed: 4, note: "WRONG PASSCODE", ..pad(Mode::Entry, false) };
    for k in 1..=20 {
        let mut way = Way::OPEN;
        way.at = k as f32 / 20.0;
        let page = Page::new(&it, &way, &Body::new(0.0, 0.0, 0.0));
        let (px, bare) = (drawn(&it, &way), on_page(|p| (0..page.rows().min(1600)).for_each(|y| page.body.row(p, y))));
        for i in 0..(W * 1600) as usize {
            assert!(px[i] == bare[i] || bare[i] == BLACK, "{k}: ({}, {}) is beside the black", i as u32 % W, i as u32 / W);
        }
        if let Some([_, t, ..]) = differ(&px, &bare) {
            assert!(t >= trusted::BAND_H, "{k}: row {t} is behind the camera");
        }
        assert_eq!(px[..(W * 1600) as usize].contains(&PAGE), k < 19, "{k}");
        // (no long finger: never more than twice as deep as it is wide, before it is as wide as the glass)
        assert!(page.body.h < 2.0 * 2.0 * page.body.half() || page.body.half() >= 360.0 || k == 1, "{k}: {} deep, {} wide", page.body.h, 2.0 * page.body.half());
    }
}

/// Nearly as wide as the glass the black runs into its sides: what is left of the page there begins as an arch, and nowhere has it a square end.
#[test]
fn what_is_left_at_the_sides_has_no_square_end() {
    let mut seen = 0;
    for k in 1..200 {
        let body = Body::new(0.0, 0.0, 0.0).over_all(k as f32 / 200.0);
        let px = on_page(|p| (0..1600).for_each(|y| body.row(p, y)));
        // (how much of a row at the left is the page's, above the round of its foot)
        let left = |y: u32| (0..W / 2).filter(|x| px[(y * W + x) as usize] != BLACK).count() as i32;
        let gap = 360.0 - body.half();
        if !(4.0..60.0).contains(&gap) {
            continue;
        }
        seen += 1;
        let foot = (body.h - 110.0) as u32;
        for y in 1..foot.min(1590) {
            assert!((left(y) - left(y - 1)).abs() as f32 <= (0.5 * gap).max(9.0), "{k}: {} and then {} of the page in row {y}, with {gap} beside the black", left(y - 1), left(y));
        }
        assert!((left(foot.min(1590) - 1) as f32 - gap).abs() < 2.0, "{k}: and lower down it is all there");
    }
    assert!(seen >= 3, "{seen}");
}

