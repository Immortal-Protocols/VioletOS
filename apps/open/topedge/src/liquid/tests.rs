use super::*;
use crate::cloth;

const WORD: Shape = Shape { x: 170.0, w: 90.0, h: REST.h, r: 18.0, k: 24.0 };
const MESSAGE: Shape = Shape { x: HALF_W, w: 149.0, h: 74.0, r: 34.0 * SQ, k: 48.0 };
const ASK: Shape = Shape { h: 210.0, k: 62.0, ..MESSAGE };

/// How much each pixel is covered, by the walk and by asking at every one.
fn rows_are_the_field(l: &Liquid) -> usize {
    let f = l.field();
    let rows = (l.low() * 2.0) as usize + 4;
    let mut walked = Rows::default();
    walked.trace(&f, rows);
    let columns: Vec<Column> = (0..720).map(|x| f.column((x as f32 + 0.5) / 2.0)).collect();
    // (and nothing of it is any lower than it says: that would be cut off)
    let mut wrong = 0;
    for y in (rows..(rows + 60).min(1600)).step_by(2) {
        wrong += columns.iter().filter(|c| f.at(c, (y as f32 + 0.5) / 2.0) < 0.2).count();
    }
    for y in 0..rows {
        let mut line = [0u8; 720];
        for r in walked.line(y) {
            (r.x0..r.x1).for_each(|x| line[x as usize] = walked.cover(r, x));
        }
        for (x, c) in columns.iter().enumerate() {
            let d = f.at(c, (y as f32 + 0.5) / 2.0) * 2.0;
            wrong += usize::from(if d <= -0.5 { line[x] != 255 } else if d >= 0.5 { line[x] != 0 } else { false });
        }
    }
    wrong
}

#[test]
fn the_walk_along_a_row_misses_nothing() {
    let _look = violet::faceplate::look::hold_worn();
    let mut l = Liquid::default();
    assert_eq!(rows_are_the_field(&l), 0, "at rest");
    for s in [WORD, MESSAGE, SLIDER, ASK] {
        l.to(s, None);
        for i in 0..50 {
            l.step(1.0 / 60.0);
            assert!(rows_are_the_field(&l) == 0, "{s:?} on its way, frame {i}");
        }
    }
    // pulled, anywhere, slowly and far, with something hanging there and without
    for s in [REST, WORD, MESSAGE] {
        for x in [-160.0, 0.0, 120.0] {
            l.set(s);
            l.cloth.begins();
            for deep in 0..120 {
                l.cloth.follows(deep as f32 * 2.0, x);
                l.step(1.0 / 60.0);
                let wrong = rows_are_the_field(&l);
                assert!(wrong == 0, "{s:?} pulled at {x} to {deep}: {wrong} pixels");
            }
            l.cloth.goes(cloth::Stop::Up, 0.0, true);
        }
    }
    // the slim one, on a light page and on a dark one
    for (x, night) in [(-160.0, false), (0.0, true), (120.0, false)] {
        let mut l = Liquid { night, ..Liquid::default() };
        l.cloth.slim = true;
        l.cloth.begins();
        for deep in 0..150 {
            l.cloth.follows(deep as f32 * 3.0, x);
            l.step(1.0 / 60.0);
            let wrong = rows_are_the_field(&l);
            assert!(wrong == 0, "slim, pulled at {x} to {deep}: {wrong} pixels");
        }
    }
    // the slim one over a word that stands there, and over two things, down and up again
    for (x, w, drop) in [(HALF_W, 101.0, None), (148.0, 112.0, Some(148.0 + 112.0 + 15.0 + DROP))] {
        let mut l = Liquid::default();
        l.cloth.slim = true;
        l.set(Shape { x, w, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 });
        l.beside(drop, true);
        l.cloth.begins();
        for i in 0..140 {
            if i < 100 { l.cloth.follows(i as f32 * 4.6, 60.0) } else if i == 100 { l.cloth.goes(cloth::Stop::Up, 0.0, false) }
            l.step(1.0 / 60.0);
            let wrong = rows_are_the_field(&l);
            assert!(wrong == 0, "slim over a word, {drop:?}, frame {i}, {}: {wrong} pixels", l.cloth.tip);
        }
    }
    // beside something else that goes on: how its drop parts from the bead, and goes back into it
    let two = Shape { x: 148.0, w: 112.0, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 };
    l.set(Shape { x: HALF_W, ..two });
    for i in 0..90 {
        match i {
            0 => (l.to(two, None), l.beside(Some(two.x + two.w + 15.0 + DROP), false)),
            50 => (l.to(REST, None), l.beside(None, false)),
            _ => ((), ()),
        };
        l.step(1.0 / 60.0);
        assert!(rows_are_the_field(&l) == 0, "two at once, frame {i}");
    }
    assert!(l.drop().is_none());
}

/// Pulled down and gone up again: every pixel is as its line says, and where the one way of drawing it takes over from the other nothing
/// is another one. (The drop round the camera was drawn a little otherwise as soon as a finger pulled: "sometimes it still glitches from
/// one state to another".)
#[test]
fn what_is_pulled_down_has_a_whole_outline() {
    let _look = violet::faceplate::look::hold_worn();
    let covers = |rows: &Rows, y: usize| {
        let mut at = [0u8; 720];
        rows.line(y).iter().for_each(|r| (r.x0..r.x1).for_each(|x| at[x as usize] = rows.cover(r, x)));
        at
    };
    let mut l = Liquid::default();
    l.cloth.begins();
    let (mut line, mut both) = (Vec::new(), 0);
    for i in 0..190 {
        match i {
            0..70 => l.cloth.follows(cloth::pulled(8.0, i as f32 * 4.2), 30.0),
            70 => l.cloth.goes(cloth::Stop::Keys, 250.0, false),
            140 => l.cloth.goes(cloth::Stop::Up, 0.0, false),
            _ => {}
        }
        l.step(1.0 / 60.0);
        if !l.cloth.on() {
            break;
        }
        if !l.is_all() {
            continue;
        }
        let rows = (l.low() * 2.0) as usize;
        let mut walked = Rows::default();
        walked.of(&l, rows);
        l.cloth.line(&mut line);
        for y in 0..rows {
            let (p, at) = ((y as f32 + 0.5) / 2.0, covers(&walked, y));
            for x in 0..720 {
                let d = (p - line[x].0) * line[x].1 * 2.0;
                assert!(if d <= -0.5 { at[x] == 255 } else if d >= 0.5 { at[x] == 0 } else { true }, "frame {i}, row {y}, column {x}: {} at {d}", at[x]);
            }
        }
        if l.cloth.tip < 150.0 {
            both += 1;
            let mut field = Rows::default();
            field.trace(&l.field(), rows);
            for y in 0..rows {
                let (a, b) = (covers(&walked, y), covers(&field, y));
                // (at the glass's very sides the page's corner is as steep as a wall)
                let worst = (6..714).max_by_key(|&x| a[x].abs_diff(b[x])).unwrap_or(6);
                assert!(a[worst].abs_diff(b[worst]) < 14, "frame {i}, row {y}: the two ways of drawing it differ at {worst}: {} and {}, {:?}", a[worst], b[worst], &line[worst.max(3) - 3..(worst + 4).min(720)]);
            }
        }
    }
    assert!(both > 2, "{both}");
}

/// The outline of what hangs there has no corner anywhere, at rest, under a finger and beside a drop: along it the direction never
/// changes by more than a round of its size does. What is wide flows into the glass's own round corner; from a straight edge it met it
/// in a tip. (The owner had found one with the eye: "you can see a hard edge corner on the liquid design".)
#[test]
fn its_edge_has_no_corner() {
    let _look = violet::faceplate::look::hold_worn();
    let bead = |w: f32| Shape { x: HALF_W, w, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 };
    let bar = Shape { x: HALF_W, w: 152.0, h: 106.0, r: 38.0 * SQ, k: JOIN };
    for (what, s, drop) in [("a timer", bead(78.0), None), ("a word", bead(134.0), None), ("a longer one", bead(146.0), None), ("a bar", bar, None), ("a question", Shape { h: 230.0, ..bar }, None), ("two at once", Shape { x: 148.0, ..bead(112.0) }, Some(148.0 + 112.0 + 15.0 + DROP))] {
        for held in [0.0, 1.0] {
            let mut l = Liquid::default();
            l.set(Shape { w: s.w + held, h: s.h + held, ..s });
            l.beside(drop, true);
            let f = l.field();
            let at = |x: f32, y: f32| f.at(&f.column(x), y);
            // along the zero line in steps of half a point, from the glass's left side to its right: always at a right angle to the slope
            let slope = |x: f32, y: f32| {
                let g = (at(x + 0.05, y) - at(x - 0.05, y), at(x, y + 0.05) - at(x, y - 0.05));
                let n = g.0.hypot(g.1).max(1e-6);
                (g.0 / n, g.1 / n, n / 0.1)
            };
            let near = |mut x: f32, mut y: f32| {
                for _ in 0..4 {
                    let (gx, gy, n) = slope(x, y);
                    let d = at(x, y) / n.max(0.3);
                    (x, y) = (x - gx * d, y - gy * d);
                }
                (x, y)
            };
            // from the middle of its foot to both sides, until it is the glass's own edge
            let on_glass = |x: f32, y: f32| f.own(&f.column(x), y) > 0.12;
            let (mut sharpest, mut far) = (0.0f32, 0.0f32);
            for to in [1.0f32, -1.0] {
                let (mut x, mut y) = near(s.x, s.h + held);
                let mut last: Option<f32> = None;
                let mut steps = 0;
                while on_glass(x, y) && steps < 4000 {
                    let (gx, gy, _) = slope(x, y);
                    let way = (gy * to, -gx * to);
                    let turn = way.1.atan2(way.0);
                    if let Some(was) = last {
                        let by = (turn - was + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                        sharpest = sharpest.max(by.abs() / 0.5);
                    }
                    last = Some(turn);
                    (x, y) = near(x + way.0 * 0.5, y + way.1 * 0.5);
                    far = far.max((x - HALF_W).abs());
                    steps += 1;
                }
                assert!(steps < 4000 && y < GLASS, "{what}: it goes up to the glass's edge, and ends at {x}, {y}");
            }
            assert!(far > s.w * 0.9, "{what}: {far}");
            // (the arch between two that stand 15 apart is as tight as anything gets, and the page's own tongue beside a wide bead)
            let most = 1.0 / if drop.is_some() { 3.8 } else { 5.5 };
            assert!(sharpest < most, "{what}, held {held}: a round of {:.1} is the sharpest", 1.0 / sharpest);
        }
    }
}

/// How much the outline of everything turns along its length, for the eye: TOPEDGE_CURVES=DIR writes it for each size (x, y, 1 / its round there), half a point apart, from its foot's middle to the glass's right side.
#[test]
fn how_the_outlines_bend() {
    let _look = violet::faceplate::look::hold_worn();
    let Ok(dir) = std::env::var("TOPEDGE_CURVES") else { return };
    let bead = |w: f32| Shape { x: HALF_W, w, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 };
    let bar = Shape { x: HALF_W, w: 152.0, h: 106.0, r: 38.0 * SQ, k: JOIN };
    let mut hill = Liquid::default();
    hill.cloth.stands_on(260.0);
    hill.cloth.goes(cloth::Stop::Keys, 0.0, true);
    let mut all = vec![("hill", hill)];
    for (what, s) in [("word", bead(110.0)), ("bar", bar), ("question", Shape { h: 230.0, ..bar })] {
        let mut l = Liquid::default();
        l.set(s);
        all.push((what, l));
    }
    for (what, l) in all {
        let f = l.field();
        let at = |x: f32, y: f32| f.at(&f.column(x), y);
        let slope = |x: f32, y: f32| {
            let g = (at(x + 0.05, y) - at(x - 0.05, y), at(x, y + 0.05) - at(x, y - 0.05));
            let n = g.0.hypot(g.1).max(1e-6);
            (g.0 / n, g.1 / n, n / 0.1)
        };
        let near = |mut x: f32, mut y: f32| {
            for _ in 0..4 {
                let (gx, gy, n) = slope(x, y);
                let d = at(x, y) / n.max(0.3);
                (x, y) = (x - gx * d, y - gy * d);
            }
            (x, y)
        };
        let (mut x, mut y) = near(HALF_W, l.low() - 2.0);
        let mut out = String::new();
        let mut turns: Vec<(f32, f32, f32)> = Vec::new();
        while x < 359.5 && y > 0.3 && turns.len() < 3000 {
            let (gx, gy, _) = slope(x, y);
            let way = (gy, -gx);
            turns.push((x, y, way.1.atan2(way.0)));
            (x, y) = near(x + way.0 * 0.5, y + way.1 * 0.5);
        }
        for w in turns.windows(5) {
            let by = (w[4].2 - w[0].2 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            out += &format!("{:.3} {:.3} {:.6}\n", w[2].0, w[2].1, -by / 2.0);
        }
        std::fs::write(format!("{dir}/{what}.txt"), out).unwrap();
    }
}

/// Going home is the fastest it moves: the underside hangs far behind, while the body is hardly wider than the camera.
#[test]
fn what_closes_fast_keeps_a_whole_outline() {
    let _look = violet::faceplate::look::hold_worn();
    let mut l = Liquid::default();
    for s in [WORD, MESSAGE, SLIDER, ASK] {
        for by in [(0.44, 0.80), (0.42, 0.92), (0.42, 0.62), (0.24, 0.9)] {
            l.set(s);
            l.to(REST, Some(spring(by.0, by.1)));
            l.slow_corner();
            for i in 0..40 {
                l.step(1.0 / 60.0);
                let wrong = rows_are_the_field(&l);
                assert!(wrong == 0, "{s:?} home by {by:?}, frame {i}: {wrong} pixels");
            }
        }
    }
    l.set(REST);
    l.kick(700.0);
    for i in 0..40 {
        l.step(1.0 / 60.0);
        assert!(rows_are_the_field(&l) == 0, "a tap on the drop, frame {i}");
    }
    // a pull that is let go while the body still swings
    for (s, x) in [(REST, 180.0), (REST, 96.0), (MESSAGE, 250.0)] {
        l.set(s);
        l.kick(700.0);
        l.cloth.begins();
        l.cloth.follows(150.0, x - HALF_W);
        l.cloth.goes(cloth::Stop::Up, 0.0, false);
        for i in 0..40 {
            l.step(1.0 / 60.0);
            let wrong = rows_are_the_field(&l);
            assert!(wrong == 0, "let go at {x}, frame {i}: {wrong} pixels");
        }
    }
}

/// What it costs, for the eye: run with --nocapture.
#[test]
fn a_frame_costs_little() {
    let _look = violet::faceplate::look::hold_worn();
    let mut l = Liquid::default();
    let mut rows = Rows::default();
    for (what, s, pull) in [("a message", MESSAGE, false), ("a word", WORD, false), ("all of it", REST, false), ("the first of a pull", REST, true)] {
        l.set(s);
        l.cloth.goes(if what.contains("all") { cloth::Stop::Keys } else { cloth::Stop::Up }, 0.0, true);
        if pull {
            l.cloth.begins();
            l.cloth.follows(56.0, 20.0);
        }
        let t = std::time::Instant::now();
        for _ in 0..50 {
            rows.of(&l, (l.low() * 2.0) as usize + 3);
        }
        println!("{what}: {:.2} ms a frame", t.elapsed().as_secs_f64() * 20.0);
    }
    for (what, word) in [("the slim one goes up", false), ("the same over a word", true)] {
        let mut l = Liquid::default();
        l.cloth.slim = true;
        l.set(if word { WORD } else { REST });
        l.cloth.begins();
        l.cloth.follows(150.0, 0.0);
        let t = std::time::Instant::now();
        for _ in 0..50 {
            rows.of(&l, (l.low() * 2.0) as usize + 3);
        }
        println!("{what}: {:.2} ms a frame", t.elapsed().as_secs_f64() * 20.0);
    }
}

/// Black that is all but as wide as the glass runs into its sides: what is left of the page there begins as an arch. (It had a square end at the foot of the glass's round, for one picture, as all of the glass became hers.) A card in the middle leaves the sides as they are.
#[test]
fn what_is_left_at_the_sides_has_no_square_end() {
    let _look = violet::faceplate::look::hold_worn();
    let mut l = Liquid::default();
    for gap in 2..34 {
        l.set(Shape { x: HALF_W, w: HALF_W - gap as f32, h: 420.0, r: 34.0 * SQ, k: 48.0 });
        assert_eq!(rows_are_the_field(&l), 0, "{gap} beside it");
        let f = l.field();
        let left = |y: i32| (0..360).filter(|x| f.at(&f.column((*x as f32 + 0.5) / 2.0), (y as f32 + 0.5) / 2.0) > 0.0).count() as i32;
        for y in 40..600 {
            let (a, b) = (left(y - 1), left(y));
            assert!((a - b).abs() <= gap.max(9), "{gap} beside it: {a} and then {b} pixels of the page in row {y}");
        }
        assert!((left(599) - 2 * gap).abs() <= 1, "{gap} beside it, lower down: {}", left(599));
        if gap >= 28 {
            assert!((90..600).all(|y| left(y) >= 2 * gap - if y < 170 { 3 } else { 1 }), "{gap} beside it, that is a card");
        }
    }
}
