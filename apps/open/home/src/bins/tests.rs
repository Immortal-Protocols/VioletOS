use super::*;
use crate::carrysim;
use std::time::Duration;

const BOTH: [(Which, Says); 2] = [(Which::Trash, Says::Remove), (Which::Source, Says::OpenSource)];
fn at(t0: Instant, frame: u32) -> Instant {
    t0 + Duration::from_micros(u64::from(frame) * 16_667)
}
fn page() -> Canvas {
    let mut c = Canvas::new(W, H);
    c.fill(c.bounds(), 0xFFF0_F0F0);
    c
}
/// It stands, `with` these in it.
fn stands(f: &Typography, with: &[(Which, Says)], t0: Instant) -> Bins {
    let mut b = Bins::default();
    b.rises(f, with, t0);
    (0..60).for_each(|k| b.step(at(t0, k)));
    assert!(!b.moving() && b.up.value == 1.0);
    b
}
fn light(c: &Canvas, r: Rect) -> [f64; 3] {
    let (mut all, mut x, mut y) = (0.0, 0.0, 0.0);
    for py in r.y0..r.y1 {
        for px in r.x0..r.x1 {
            let v = f64::from(c.get(px, py) & 255);
            (all, x, y) = (all + v, x + v * f64::from(px), y + v * f64::from(py));
        }
    }
    [x / all.max(1.0), y / all.max(1.0), all]
}

/// It comes up out of the glass in one piece, and what stands in it goes with it, as far as it does: no picture has a sign over its edge. It goes down again and nothing is left.
#[test]
fn it_comes_up_and_carries_what_stands_in_it() {
    let _held = fp::look::hold_worn();
    let f = Typography::load();
    for with in [&BOTH[..1], &BOTH[..], &[BOTH[0], (Which::Done, Says::Done), BOTH[1]]] {
        let t0 = Instant::now();
        let mut b = Bins::default();
        assert!(!b.shown());
        b.rises(&f, with, t0);
        let mut c = page();
        let (mut top, mut ways) = (H as i32, vec![Vec::new(); with.len()]);
        for k in 0..60 {
            b.step(at(t0, k));
            c = page();
            b.lay(&mut c);
            assert!(b.over().y0 <= top, "it only comes up");
            top = b.over().y0;
            // (as it is before the edge of the liquid cuts it; and as soon as all of it is over the foot of the glass)
            let (low, l) = (UNDER * (1.0 - b.up.value), b.liquid());
            for (way, h) in ways.iter_mut().zip(&b.heads).filter(|_| l.is_some() && low < 9.0) {
                let [x, y, all] = light(b.inside.borrow().as_ref().unwrap(), black::room(h.x, Y + low, (43.0, 24.0)).offset(0, -TOP));
                way.push([x, y - f64::from(low * SCALE), all]);
            }
            if b.up.value > 0.6 {
                assert!(b.heads.iter().all(|h| [-11.0, 0.0, 11.0].iter().all(|x| l.as_ref().unwrap().at(h.x + x, Y + low - 20.0) < 0.0)), "{k}: a sign over its edge");
            }
        }
        for way in &ways {
            let end = *way.last().unwrap();
            assert!(end[2] > 1000.0);
            assert!(way.len() > 20 && way.iter().all(|p| (p[0] - end[0]).abs() < 0.2 && (p[1] - end[1]).abs() < 0.2), "{way:?}");
        }
        // (all of what is said is in the black, with 12 of it over the sign and 8 beside the word: the hills are as small as they can be)
        let l = b.liquid().unwrap();
        carrysim::shot(&c, "HOLD_SHOTS", &format!("bins-{}", with.len()));
        for h in &b.heads {
            for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0)] {
                let word = f.width(black::T14, h.says.looks().1).max(22.0) / 2.0;
                assert!(l.at(h.x + x * (word + 8.0), Y + y * (15.0 + 12.0)) < 0.0, "{:?} {x} {y}", h.says);
            }
        }
        b.falls(at(t0, 60));
        (60..120).for_each(|k| b.step(at(t0, k)));
        let mut c = page();
        b.lay(&mut c);
        assert!(!b.shown() && c.px[..] == page().px[..]);
    }
}

/// It is one piece with the edge of the glass in every picture, as it comes up, opens, closes with its swing and goes down, light and dark: what lies behind it is nowhere seen under its outline.
#[test]
fn nothing_is_seen_under_its_outline() {
    let _held = fp::look::hold_worn();
    let (f, mut c) = (Typography::load(), page());
    const THREE: [(Which, Says); 3] = [BOTH[0], (Which::Done, Says::Done), BOTH[1]];
    for dark in [false, true] {
        fp::look::wear(fp::look::settings_from(if dark { &[("appearance", "dark")] } else { &[] }));
        for with in [&BOTH[..1], &BOTH[..], &THREE[..]] {
            let t0 = Instant::now();
            let mut b = Bins::default();
            b.rises(&f, with, t0);
            for k in 0..210 {
                match k {
                    40 => b.opens(Some(Which::Trash), at(t0, k)),
                    70 => b.opens(Some(Which::Source), at(t0, k)),
                    95 => b.closes(Which::Source, at(t0, k)),
                    115 => b.lets_out(Which::Trash, at(t0, k)),
                    170 => b.falls(at(t0, k)),
                    _ => {}
                }
                b.step(at(t0, k));
                c.fill(Rect::new(0, TOP - 2, W as i32, H as i32), carrysim::LOUD);
                b.lay(&mut c);
                assert_eq!(carrysim::shut_in(&c, Rect::new(0, TOP - 2, W as i32, H as i32), true), 0, "dark {dark}, {} of them, picture {k}", with.len());
            }
        }
    }
    fp::look::wear(fp::look::Settings::default());
}

/// One that is meant opens towards the tile, and is felt once; it closes with one small swing past its place, and then stands as before.
#[test]
fn the_one_that_is_meant_opens_and_closes_with_a_swing() {
    let _held = fp::look::hold_worn();
    let f = Typography::load();
    let t0 = Instant::now();
    let mut b = stands(&f, &BOTH, t0);
    let mut before = page();
    b.lay(&mut before);
    fp::feel::record(true);
    assert_eq!((b.near(108.0, 700.0), b.near(250.0, 760.0), b.near(180.0, 600.0)), (Some(Which::Trash), Some(Which::Source), None));
    b.opens(Some(Which::Trash), at(t0, 60));
    b.opens(Some(Which::Trash), at(t0, 61));
    let top = b.over().y0;
    (60..90).for_each(|k| b.step(at(t0, k)));
    assert_eq!(fp::feel::take(), ["tick"]);
    fp::feel::record(false);
    assert!(b.over().y0 < top - 20, "it is higher: {} {top}", b.over().y0);
    b.closes(Which::Trash, at(t0, 90));
    let mut least: f32 = 1.0;
    for k in 90..190 {
        b.step(at(t0, k));
        least = least.min(b.heads[0].open.value);
    }
    assert!((-0.25..-0.02).contains(&least), "one small swing: {least}");
    let mut after = page();
    b.lay(&mut after);
    assert!(!b.moving() && after.px[..] == before.px[..]);
}

/// The trash turns into the way back where it stands: what was goes, then that comes; and only what can take the tile is white.
#[test]
fn what_it_says_changes_in_its_place() {
    let _held = fp::look::hold_worn();
    let f = Typography::load();
    let t0 = Instant::now();
    let mut b = stands(&f, &BOTH, t0);
    let r = black::room(121.0, Y, (43.0, 24.0));
    let shows = |b: &Bins| {
        // (what stands in it, as it is before the liquid's edge cuts it)
        b.lay(&mut page());
        light(b.inside.borrow().as_ref().unwrap(), r.offset(0, -TOP))[2]
    };
    let remove = shows(&b);
    b.says(&f, Which::Trash, Says::Undo, at(t0, 60));
    let all: Vec<f64> = (60..100).map(|k| { b.step(at(t0, k)); shows(&b) }).collect();
    let least = all.iter().copied().fold(f64::MAX, f64::min);
    assert!(least < remove * 0.4 && all.windows(2).all(|w| (w[1] - w[0]).abs() < remove * 0.45), "{all:?}");
    let mut undo = page();
    b.lay(&mut undo);
    let mut own = page();
    stands(&f, &[(Which::Trash, Says::Undo), BOTH[1]], t0).lay(&mut own);
    assert!(own.px[..] == undo.px[..]);
    b.can(Which::Source, false, at(t0, 100));
    (100..130).for_each(|k| b.step(at(t0, k)));
    let source = |b: &Bins| {
        b.lay(&mut page());
        light(b.inside.borrow().as_ref().unwrap(), black::room(239.0, Y, (43.0, 24.0)).offset(0, -TOP))[2]
    };
    assert!((source(&b) / source(&stands(&f, &BOTH, t0)) - f64::from(DIM)).abs() < 0.05);
}

/// Nobody moves the tiles any more, and the trash has something: Open source goes where it is, the trash goes to the middle in one even way, and then it is what it is when it comes up alone; and back. In every picture it is
/// one piece with the edge of the glass, and no part of its outline jumps.
#[test]
fn the_trash_stays_alone_and_goes_to_the_middle() {
    let _held = fp::look::hold_worn();
    let (f, t0) = (Typography::load(), Instant::now());
    const UNDO: (Which, Says) = (Which::Trash, Says::Undo);
    for (n, (from, to)) in [(vec![UNDO, BOTH[1]], vec![UNDO]), (vec![UNDO, (Which::Done, Says::Done), BOTH[1]], vec![UNDO]), (vec![UNDO], vec![BOTH[0], BOTH[1]])].into_iter().enumerate() {
        let mut b = stands(&f, &from, t0);
        b.rises(&f, &to, at(t0, 60));
        assert_eq!(b.stay().map(|h| h.which).collect::<Vec<_>>(), to.iter().map(|w| w.0).collect::<Vec<_>>(), "a finger finds what stays, at once");
        assert_eq!(b.touched(b.mouth(Which::Trash)[0], Y), Some(Ok(Which::Trash)));
        let high = |b: &Bins| -> Vec<f32> { let l = b.liquid().unwrap(); (0..36).map(|x| (0..220).map(|y| 690.0 + y as f32 / 2.0).find(|y| l.at(x as f32 * 10.0 + 5.0, *y) < 0.0).unwrap_or(800.0)).collect() };
        let (mut c, mut k, mut was, mut x) = (page(), 60, high(&b), b.heads[0].at.value);
        while k == 60 || b.moving() {
            b.step(at(t0, k));
            let (now, trash) = (high(&b), b.heads.iter().find(|h| h.which == Which::Trash).unwrap().at.value);
            assert!(now.iter().zip(&was).all(|(a, b)| (a - b).abs() <= 40.0), "{n}, picture {k}: {was:?} {now:?}");
            assert!((trash - x) * (b.heads[0].x - x) >= -0.01, "one way");
            (was, x) = (now, trash);
            c.fill(Rect::new(0, TOP - 2, W as i32, H as i32), carrysim::LOUD);
            b.lay(&mut c);
            assert_eq!(carrysim::shut_in(&c, Rect::new(0, TOP - 2, W as i32, H as i32), true), 0, "{n}, picture {k}");
            carrysim::shot(&c, "HOLD_SHOTS", &format!("alone-{n}-{k:03}"));
            k += 1;
            assert!(k < 130, "it comes to rest");
        }
        let (mut c, mut own) = (page(), page());
        b.lay(&mut c);
        stands(&f, &to, t0).lay(&mut own);
        assert!(b.heads.len() == to.len() && c.px[..] == own.px[..], "{n}: as if it had come up like that");
    }
}

/// A finger finds every one of them with room round it; the black between them is nothing's.
#[test]
fn a_finger_finds_them() {
    let _held = fp::look::hold_worn();
    let f = Typography::load();
    let mut b = stands(&f, &BOTH, Instant::now());
    for (x, y, on) in [(108.0, 762.0, Some(Ok(Which::Trash))), (80.0, 790.0, Some(Ok(Which::Trash))), (252.0, 735.0, Some(Ok(Which::Source))), (180.0, 770.0, Some(Err(()))), (180.0, 600.0, None)] {
        assert_eq!(b.touched(x, y), on, "{x} {y}");
    }
    b.falls(Instant::now());
    assert_eq!(b.touched(108.0, 762.0), None, "it goes");
}

/// cargo test --release … bins -- --ignored --nocapture
#[test]
#[ignore = "a measurement"]
fn what_it_costs() {
    let _held = fp::look::hold_worn();
    let f = Typography::load();
    let b = stands(&f, &BOTH, Instant::now());
    let mut c = page();
    let t = Instant::now();
    (0..200).for_each(|_| b.lay(&mut c));
    println!("the foot, laid: {:.3} ms", t.elapsed().as_secs_f64() * 1000.0 / 200.0);
}
