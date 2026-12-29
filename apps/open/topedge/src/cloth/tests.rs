use super::*;

const FRAME: f32 = 1.0 / 60.0;
/// What `hangAt21` says: how far down, half its width, and how it is joined to the edge. (Its lower end is another one since, `Sheet`, and its first stop 12 further down: from there on all of it is.)
const SLIM_AT: [(f32, f32, f32); 8] = [(60.00, 50.03, 23.05), (90.00, 93.44, 27.18), (140.00, 146.92, 33.72), (200.00, 149.00, 34.00), (324.32, 149.00, 34.00), (420.32, 180.00, 8.00), (506.32, 180.00, 8.00), (712.00, 180.00, 8.00)];
fn at(c: &Cloth) -> Vec<f32> {
    let mut l = Vec::new();
    c.line(&mut l);
    l.into_iter().map(|p| p.0).collect()
}
/// One liquid: from its head it only rises, to both shoulders, and has no corner but the page's own round ones at the glass's sides.
fn is_one_liquid(c: &Cloth, when: &str) {
    let l = at(c);
    let low = (112..608).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap_or(0);
    for i in 112..608 {
        let up = if i <= low { l[i] - l[i - 1] } else { l[i - 1] - l[i] };
        assert!(up > -0.07, "{when}: it turns round at column {i}: {} {}", l[i - 1], l[i]);
    }
    if c.tip > 60.0 {
        assert!((l[low] - c.tip).abs() < 0.3 && (low as f32 / 2.0 - HALF_W).abs() < 26.0, "{when}: its tip is {} at {low}", l[low]);
        for i in 112..608 {
            assert!((l[i + 1] - 2.0 * l[i] + l[i - 1]).abs() < 0.03, "{when}: a corner at {i}");
        }
    }
}

/// Pulled at any place of the edge, slow or fast, let go and caught again, up and all the way down: one soft arc at every moment, near
/// the middle, that never jumps; and up it stands as it stood at the same place on the way down.
#[test]
fn it_is_one_liquid_all_the_way() {
    for (x, per_frame) in [(180.0, 4.0), (24.0, 2.0), (336.0, 22.0)] {
        let mut c = Cloth::default();
        c.begins();
        let (mut dy, mut was, mut down, mut let_go) = (0.0, at(&c), Vec::new(), 0);
        for n in 0..420 {
            match n {
                _ if dy < c.first() - 30.0 && n < 200 => {
                    dy += per_frame;
                    c.follows(pulled(8.0, dy), x - 180.0);
                }
                n if c.held => {
                    assert!(n < 200);
                    let_go = n - 1;
                    c.goes(Stop::Keys, per_frame * 60.0, false);
                }
                280 => c.goes(Stop::Up, -900.0, false),
                _ => {}
            }
            c.step(FRAME);
            let when = format!("from {x}, {per_frame} a frame, frame {n}, tip {}", c.tip);
            is_one_liquid(&c, &when);
            let now = at(&c);
            let most = now[8..712].iter().zip(&was[8..712]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(most < 60.0, "{when}: it jumps by {most}");
            if n < 280 { down.push(c.tip) }
            was = now;
        }
        assert!(!c.on() && down[let_go..].iter().all(|t| *t <= down[let_go].max(c.first()) + 15.0), "it hardly goes past its place, and up again only the drop is left: {} {:?}", down[let_go], &down[let_go..let_go + 20]);
    }
}

/// It is over when nothing of it is seen any more: no thin line that creeps along the glass's edge. And it takes its time: "still feels very fast and hectic".
#[test]
fn it_ends_without_creeping_and_takes_its_time() {
    for slim in [false, true] {
        let mut c = Cloth { slim, ..Cloth::default() };
        c.goes(Stop::Keys, 0.0, true);
        c.goes(Stop::Up, 0.0, false);
        let (mut frames, mut thin) = (0, 0);
        while c.on() {
            thin += usize::from(c.tip < 6.0);
            frames += 1;
            c.step(FRAME);
            assert!(frames < 200);
        }
        assert!((24..38).contains(&frames) && thin <= 4, "{frames} frames, {thin} of them a thin line");
        c.goes(Stop::Keys, 0.0, true);
        c.goes(Stop::Hers, 0.0, false);
        let mut frames = 0;
        while !c.all() {
            frames += 1;
            c.step(FRAME);
            assert!(frames < 70);
        }
        assert!((28..52).contains(&frames), "{frames}");
        for _ in 0..30 {
            c.step(FRAME);
        }
        assert!(!c.moving() && c.all(), "all of the glass, and at rest");
        // thrown, it is as calm as by itself
        for speed in [0.0, 900.0, 2600.0] {
            c = Cloth { slim, ..Cloth::default() };
            c.begins();
            c.follows(120.0, 0.0);
            c.step(FRAME);
            c.goes(Stop::Keys, speed, false);
            let mut frames = 0;
            while (c.tip - c.first()).abs() > 2.0 {
                frames += 1;
                c.step(FRAME);
                assert!(frames < 200);
            }
            assert!((24..56).contains(&frames), "let go at {speed}: {frames} frames");
        }
    }
}

/// At the first stop: her ring lies in the belly, in the middle, with room over it and under it; and what stands in it is as far from
/// the page's edge, all along it, as it is from the glass's sides.
#[test]
fn there_is_room_round_what_stands_in_it() {
    for slim in [false, true] {
        let mut c = Cloth { slim, ..Cloth::default() };
        c.stands_on(236.0);
        c.goes(Stop::Keys, 0.0, true);
        let (x, y, size, there) = c.ring();
        assert_eq!((x, size, there), (180.0, RING, 1.0));
        let (over, under) = c.room();
        let line = LINE * size;
        assert!((y - line - 236.0 - over).abs() < 0.01 && (c.tip - y - line - under).abs() < 0.01);
        assert_eq!(c.clear(), 1.0);
        if !slim {
            let least = (0..=154).map(|i| c.at(26.0 + 2.0 * i as f32) - 236.0).fold(f32::MAX, f32::min);
            assert!((25.0..29.0).contains(&least), "{least} under the last line");
        }
    }
}

/// The wave is number 436 of the canvas (`wave16`): half a cosine, 58 high, from its lowest point to each side, from the glass's one side to its other, the same on both, and wherever it is on its way the same wave. It has no corner
/// and nowhere a straight piece but where it is level. What stands in it has as much room to it as to the hill. Pulled on to Violet it is one straight line, and all of the glass in the end.
#[test]
fn the_wave_is_one_wave_from_side_to_side() {
    let mut c = Cloth { wave: true, ..Cloth::default() };
    c.stands_on(236.0);
    c.goes(Stop::Keys, 0.0, true);
    let line = at(&c);
    for (i, y) in line.iter().enumerate() {
        let u = ((i as f32 + 0.5) / 2.0 - 180.0).abs() / 180.0;
        assert!((c.tip - 58.0 * (1.0 - (std::f32::consts::PI * u).cos()) / 2.0 - y).abs() < 0.05, "at {i}: {y}");
        assert!((y - line[719 - i]).abs() < 0.01 && (i == 0 || i == 719 || (line[i + 1] - 2.0 * y + line[i - 1]).abs() < 0.0023), "at {i}");
    }
    let least = (0..=154).map(|i| c.at(26.0 + 2.0 * i as f32) - 236.0).fold(f32::MAX, f32::min);
    assert!((25.0..29.0).contains(&least), "{least} under the last line");
    // (calm it is the same one higher up, too: only out of the edge it comes softly)
    c.goes(Stop::Up, 0.0, false);
    c.tip = 200.0;
    let higher = at(&c);
    assert!(line.iter().zip(&higher).all(|(a, b)| (a - b - (line[360] - higher[360])).abs() < 0.05));
    c.goes(Stop::Keys, 0.0, true);
    c.goes(Stop::Hers, 0.0, false);
    while !c.all() {
        c.step(FRAME);
        let l = at(&c);
        assert!(c.tip < c.first() + TURNS || l.iter().all(|y| (y - l[360]).abs() < 0.05), "a straight line at {}", c.tip);
    }
    (0..30).for_each(|_| c.step(FRAME));
    assert!(!c.moving() && c.all());
}

/// Pulled at any place of the edge, slow or fast, held or let go, and thrown up again: her ring lies still, and is all there is of it from the moment the edge comes to it, never pale; what else stands
/// there comes once, with the way, is clear before the edge is at rest, and goes the way it came.
#[test]
fn what_stands_in_it_lies_still() {
    for slim in [false, true] {
        for x in [8.0f32, 58.0, 180.0, 250.0, 352.0] {
            for per_frame in [2.0f32, 6.0, 14.0, 34.0] {
                let mut c = Cloth { slim, ..Cloth::default() };
                c.stands_on(236.0);
                c.begins();
                let (mut t, mut was, mut seen, mut clear) = (0.0f32, 0.0f32, false, false);
                for n in 0..400 {
                    if t < c.first() - 4.0 && n < 300 {
                        t += per_frame;
                        c.follows(t, x - 180.0);
                    } else if c.held {
                        c.goes(Stop::Keys, per_frame * 60.0, false);
                    } else if n == 330 {
                        c.goes(Stop::Up, -1800.0, false);
                    }
                    c.step(FRAME);
                    if !c.on() {
                        break;
                    }
                    let when = format!("slim {slim}, from {x}, {per_frame} a frame, frame {n}, tip {}", c.tip);
                    let (rx, ry, size, there) = c.ring();
                    let place = c.first() - c.room().1 - LINE * RING;
                    assert!((ry - place - (c.tip - c.first()).max(0.0)).abs() < 0.01 && size == RING && (rx - 180.0).abs() < 14.0, "{when}: her ring lies in its place");
                    assert!(there == if c.tip > ry - LINE * RING { 1.0 } else { 0.0 } || c.tip > c.first() + RING_GOES.0, "{when}: her ring is pale, {there}");
                    let now = c.clear();
                    if n < 330 {
                        assert!(now >= was - 1e-3 || c.tip > c.first(), "{when}: it goes again, {now} after {was}");
                        assert!((now == 1.0) == (c.tip >= CLEARS.1 * c.first()) || c.tip > c.first(), "{when}: {now}");
                    } else {
                        assert!(now <= was + 1e-3, "{when}: it comes again, {now} after {was}");
                    }
                    assert!((now - was).abs() < 0.5 && (now == 0.0 || c.tip > CLEARS.0 * c.first()), "{when}: {now} after {was}");
                    (seen, clear) = (seen || there == 1.0, clear || now == 1.0);
                    was = now;
                }
                assert!(seen && clear, "all of it is there in the end");
            }
        }
    }
}

/// Pulled on to Violet it goes out on the way, and her ring too, which goes with the hand: by the time all of it is hers there is nothing in the black.
#[test]
fn on_the_way_to_her_it_goes_out() {
    for slim in [false, true] {
        let mut c = Cloth { slim, ..Cloth::default() };
        c.stands_on(236.0);
        c.goes(Stop::Keys, 0.0, true);
        c.goes(Stop::Hers, 0.0, false);
        let (mut was, mut frames) = ((1.0, 1.0), 0);
        while !c.all() {
            c.step(FRAME);
            frames += 1;
            assert!(frames < 200);
            let (there, (x, y, size, seen)) = (c.clear(), c.ring());
            assert!(x == 180.0 && size == RING && (y - (c.tip - c.room().1 - LINE * RING)).abs() < 0.01);
            assert!(there <= was.0 && seen <= was.1 && was.0 - there < 0.3 && was.1 - seen < 0.3, "{there} {seen} after {was:?}");
            was = (there, seen);
        }
        assert_eq!(was, (0.0, 0.0));
    }
}

/// Let go, or touched, it never jerks: from one frame to the next its step changes by a little, from the first to the last, whatever the
/// finger did; and it goes past nothing.
#[test]
fn it_never_jerks() {
    for (from, stop, speed) in [(0.0, Stop::Hers, 0.0), (322.0, Stop::Hers, 0.0), (420.0, Stop::Hers, 1600.0), (180.0, Stop::Keys, 900.0), (300.0, Stop::Keys, 2400.0), (400.0, Stop::Keys, -300.0), (322.0, Stop::Up, 0.0), (250.0, Stop::Up, -2200.0), (640.0, Stop::Up, -700.0)] {
        let mut c = Cloth::default();
        c.begins();
        c.tip = from;
        c.was = from;
        c.goes(stop, speed, false);
        let to = match stop { Stop::Up => 0.0, Stop::Keys => c.first(), Stop::Field => crate::find::HEAD, Stop::Hers => HERS };
        let (mut tip, mut step, mut frames) = (c.tip, c.way.unwrap().speed * FRAME, 0);
        while c.moving() && frames < 130 {
            c.step(FRAME);
            frames += 1;
            // (all of the glass is under it: nothing more of its line is seen)
            if !c.on() || c.all() {
                break;
            }
            let now = c.tip - tip;
            assert!((now - step).abs() < 6.5 + 0.12 * speed.abs() * FRAME, "{from} to {stop:?} at {speed}, frame {frames}: a step of {now} after one of {step}");
            assert!(if to > from { c.tip <= to + PAST_HERS && (stop == Stop::Hers || c.tip <= to + 0.05) } else { c.tip >= to - 0.05 }, "{from} to {stop:?} at {speed}: it goes past its place, {}", c.tip);
            (tip, step) = (c.tip, now);
        }
        // (with the time it takes to settle)
        assert!(frames < 128, "{from} to {stop:?}: {frames} frames");
    }
}

/// One way from the edge to Violet: nothing on it holds the finger, or lets go of it.
#[test]
fn it_goes_with_the_finger() {
    let mut c = Cloth::default();
    c.begins();
    let mut was = 0.0;
    for dy in 0..700 {
        let t = pulled(12.0, dy as f32);
        c.follows(t, 0.0);
        c.step(FRAME);
        let step = c.tip - was;
        assert!((0.99..1.7).contains(&step) || dy == 0, "{dy}: it goes {step} for one");
        assert!(dy < 82 || (step - 1.0).abs() < 0.01 && t == c.tip);
        was = c.tip;
    }
}

/// A word that is touched flows open: it begins as the word and only gets more; the ring beside the word stays where it is and goes out. With the slim one too: the black comes
/// out of the glass's edge there, from side to side.
#[test]
fn a_word_of_hers_flows_open() {
    for slim in [false, true] {
        let mut c = Cloth { slim, ..Cloth::default() };
        c.pours([292.0, 21.8, 30.0]);
        assert_eq!(c.ring(), (292.0, 21.8, 30.0, 1.0));
        let first = at(&c);
        assert!(first.iter().all(|y| *y == 0.0));
        c.goes(Stop::Hers, 0.0, false);
        let (mut was, mut seen, mut frames) = (first, 1.0, 0);
        while !c.all() {
            c.step(FRAME);
            frames += 1;
            assert!(frames < 200);
            let now = at(&c);
            assert!(was.iter().zip(&now).all(|(a, b)| *b >= a.min(HILL.depth) - 0.05), "it only gets more");
            assert_eq!(c.clear(), 0.0);
            let r = c.ring();
            assert!((r.0, r.1, r.2) == (292.0, 21.8, 30.0) && r.3 <= seen, "{r:?}");
            (was, seen) = (now, r.3);
        }
        assert_eq!(seen, 0.0);
    }
}

/// The slim one as the canvas draws it (v21/top21.js `hangAt21`): out of the drop, 31 of the page free at its sides at the keys, and all of the glass in the end; no measure of it ever jumps.
#[test]
fn the_slim_one_grows_out_of_the_drop_and_becomes_all_of_the_glass() {
    let mut c = Cloth { slim: true, ..Cloth::default() };
    c.stands_on(236.0);
    assert!((c.first() - 324.32).abs() < 0.01);
    c.begins();
    for (t, half, k) in SLIM_AT {
        c.follows(t, 0.0);
        let s = c.sheet().unwrap();
        for (name, is, want) in [("half", s.half, half), ("k", s.k, k)] {
            assert!((is - want).abs() < 0.3, "{t}: {name} {is}, drawn {want}");
        }
    }
    c.follows(0.0, 0.0);
    let s = c.sheet().unwrap();
    assert!((s.half, s.low, s.k, s.deep, s.bend, s.full) == (REST.w, REST.h, REST.k, REST.r, 2.0, 0.0), "at first it is the drop round the camera: {s:?}");
    let mut was = s;
    for t in 0..=(HERS as i32 * 2) {
        c.follows(t as f32 / 2.0, 0.0);
        let s = c.sheet().unwrap();
        for (a, b) in [(was.half, s.half), (was.deep, s.deep), (was.k, s.k), (was.low, s.low), (20.0 * was.bend, 20.0 * s.bend), (20.0 * was.full, 20.0 * s.full)] {
            assert!((a - b).abs() < 1.3, "{t}: from {was:?} to {s:?}");
        }
        was = s;
    }
    assert!(c.all());
    // at the keys the page is free on both sides, as wide as it was in 391
    c.goes(Stop::Keys, 0.0, true);
    let s = c.sheet().unwrap();
    assert_eq!((s.x - s.half, 360.0 - s.x - s.half), (31.0, 31.0));
}

/// Pulled on to Violet it comes down as a page does, the slim one and the wide one ("I don't like the big arch, it doesn't look neat and smooth", the owner, 27 December, late; and of the tongue that hung under the hand
/// after that: "I don't like the bottom edge of the agent, this round thing", 28 December): soon its lower end is one straight line from side to side, under a hand that goes slowly or fast and far at the side, held still and
/// let go of, until all of the glass is hers. The slim one has the glass's own round corners there. Up it stands as it stood there on the way down.
#[test]
fn pulled_on_it_comes_down_as_a_page() {
    for slim in [true, false] {
        let begin = || {
            let mut c = Cloth { slim, ..Cloth::default() };
            c.stands_on(260.0);
            c.goes(Stop::Keys, 0.0, true);
            c
        };
        let first = begin().first();
        let straight = |c: &Cloth, when: &str| {
            let line: Vec<f32> = (56..=304).map(|x| c.at(x as f32)).collect();
            assert!(line.iter().all(|y| (y - c.tip).abs() < 0.3), "slim {slim}, {when}: {} down it goes from {:?} to {:?}", c.tip, line.iter().copied().reduce(f32::min), line.iter().copied().reduce(f32::max));
        };
        // (the glass's own corner, on its own curve)
        let corner = PAGE.0;
        let round = |x: f32| corner * (1.0 - (1.0 - ((corner - x) / corner).clamp(0.0, 1.0).powf(PAGE.1)).powf(1.0 / PAGE.1));
        let (mut c, mut before) = (begin(), Vec::new());
        let all = |c: &mut Cloth, t: f32| {
            c.follows(t, 0.0);
            (c.more, c.x) = (0.0, Motion::at(0.0));
            at(c)
        };
        for t in first as i32..HERS as i32 {
            before.push(all(&mut c, t as f32));
            if t as f32 >= first + TURNS {
                straight(&c, "calm");
                if let Some(s) = c.sheet() {
                    assert_eq!((s.x, s.half), (HALF_W, HALF_W), "its sides are the glass's");
                    for x in 1..360 {
                        let (x, want) = (x as f32, s.low - round((x as f32).min(360.0 - x as f32)));
                        assert!((s.at(x) - want).abs() < 0.12, "{t} at {x}: {} for {want}", s.at(x));
                    }
                }
            }
        }
        for t in (first as i32..HERS as i32).rev() {
            assert!(all(&mut c, t as f32) == before[(t - first as i32) as usize], "up is down backwards");
        }
        for (per_frame, dx) in [(2.0f32, 0.0f32), (6.0, 120.0), (12.0, -150.0), (24.0, 40.0)] {
            for holds in [0, 30] {
                let mut c = begin();
                let (mut t, when) = (first, format!("{per_frame} a frame, {dx} beside, held for {holds}"));
                while t < 520.0 {
                    t += per_frame;
                    c.follows(t, dx);
                    c.step(FRAME);
                    if t > first + TURNS {
                        straight(&c, &when);
                    }
                    assert_eq!(c.ring().0, HALF_W, "her ring stays in the middle of it");
                }
                for _ in 0..holds {
                    c.follows(t, dx);
                    c.step(FRAME);
                    straight(&c, &when);
                }
                c.goes(Stop::Hers, if holds > 0 { 0.0 } else { per_frame / FRAME }, false);
                let (mut last, mut frames) = (c.tip, 0);
                while !c.all() {
                    c.step(FRAME);
                    frames += 1;
                    assert!(c.tip >= last && frames < 60, "{when}: {frames}");
                    straight(&c, &when);
                    last = c.tip;
                }
            }
        }
        // pushed back to the keys it hangs there as it did, and nothing of its line jumps on the way (between the slim one's sides, which come in again)
        let mut c = begin();
        let rests = at(&c);
        c.follows(first + 160.0, 0.0);
        c.step(FRAME);
        c.goes(Stop::Keys, -300.0, false);
        let mut was = at(&c);
        for i in 0..90 {
            c.step(FRAME);
            let now = at(&c);
            let most = was[80..640].iter().zip(&now[80..640]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(most < 22.0, "slim {slim}, back, picture {i}: a part of it goes {most} at once");
            was = now;
        }
        assert!(was.iter().zip(&rests).all(|(a, b)| (a - b).abs() < 0.2), "slim {slim}: it hangs as it did");
    }
}

/// Its outline from the one side to the other, a point for each point of its length.
fn outline(s: &Sheet) -> Vec<(f64, f64)> {
    // (near a side by how far down it is, near its lowest place by how far beside that)
    let on = |x: f32, down: f32| (f64::from(x), f64::from(s.low - s.deep * (1.0 - down)));
    let at = |a: f64| on(s.column(a.cos() as f32), s.down(a.cos().abs() as f32));
    let mut fine: Vec<(f64, f64)> = (0..=1000).map(|i| i as f32 / 1250.0).map(|v| on(s.column(s.wide(v)), v)).collect();
    let (from, to) = (f64::from(s.wide(0.8)).acos(), std::f64::consts::PI - f64::from(s.wide(0.8)).acos());
    fine.extend((1..2000).map(|i| at(from + (to - from) * i as f64 / 2000.0)));
    fine.extend((0..=1000).rev().map(|i| i as f32 / 1250.0).map(|v| on(s.column(-s.wide(v)), v)));
    let (mut out, mut far, mut next) = (vec![fine[0]], 0.0, 1.0);
    for w in fine.windows(2) {
        let long = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        while far + long >= next {
            let k = (next - far) / long;
            out.push((w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k));
            next += 1.0;
        }
        far += long;
    }
    out
}
/// How much an outline turns at each of its points (1 / its round there, in points).
fn turns(l: &[(f64, f64)]) -> Vec<f64> {
    let way: Vec<f64> = l.windows(2).map(|w| (w[1].1 - w[0].1).atan2(w[1].0 - w[0].0)).collect();
    way.windows(2).map(|w| (w[1] - w[0] + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).collect()
}

/// "On the slim control the edges at the bottom are weird looking, not smooth" (the owner, 27 December): each side came down, turned in a tight corner, ran flat, and then began a belly. Now one curve goes from side
/// to side, at rest and at every moment on the way down and up, whatever the hand does: it always turns the same way, begins to turn at nothing where a side ends, and how much it turns never jumps. And so it is all the way on
/// to Violet. (TOPEDGE_CURVES=DIR writes it down, for a graph.)
#[test]
fn its_side_goes_over_into_its_belly_in_one_curve() {
    let dir = std::env::var("TOPEDGE_CURVES").ok();
    let mut c = Cloth { slim: true, ..Cloth::default() };
    c.stands_on(260.0);
    c.begins();
    let mut looked = 0;
    for t in (60..=860).step_by(4) {
        for (more, off) in [(0.0, 0.0), (3.2, 0.0), (14.0, 14.0), (6.0, -14.0)] {
            c.follows(t as f32, 0.0);
            (c.more, c.x) = (more, Motion::at(off));
            let s = c.sheet().unwrap();
            let (when, l) = (format!("{t} down, {more} fast, {off} beside: {s:?}"), outline(&s));
            let k = turns(&l);
            let most = k.iter().fold(0.0f64, |a, b| a.max(*b));
            assert!(k.iter().all(|k| *k > -1e-3), "{when}: it turns the other way, {:?}", k.iter().fold(0.0f64, |a, b| a.min(*b)));
            // (nowhere tighter than half as round as it is large)
            assert!(most < 2.5 / f64::from(s.deep.min(s.half)) && k[0] < 0.12 * most + 0.002 && k[k.len() - 1] < 0.12 * most + 0.002, "{when}: it begins to turn at once, {} of {most}", k[0]);
            let at = (0..k.len() - 1).max_by(|a, b| (k[a + 1] - k[*a]).abs().total_cmp(&(k[b + 1] - k[*b]).abs())).unwrap();
            let jump = (k[at + 1] - k[at]).abs();
            assert!(jump < 0.12 * most, "{when}: how much it turns jumps by {jump} of {most}, at {:?}: {:.5?}", l[at + 1], &k[at.saturating_sub(4)..(at + 6).min(k.len())]);
            // (from where it turns most to its lowest place: nowhere straight)
            if t >= 150 && t <= 336 {
                let at = (0..k.len() / 2).max_by(|a, b| k[*a].total_cmp(&k[*b])).unwrap();
                let least = k[at..k.len() - at].iter().fold(f64::MAX, |a, b| a.min(*b));
                assert!(least > 1.0 / 400.0, "{when}: a straight piece, {least}");
            }
            looked += 1;
            if let Some(dir) = dir.as_ref().filter(|_| off == 0.0) {
                let text: String = l.iter().zip(&k).map(|(p, k)| format!("{:.3} {:.3} {:.6}\n", p.0, p.1, k)).collect();
                std::fs::write(format!("{dir}/slim-{t:03}-{more}.txt"), text).unwrap();
            }
        }
    }
    assert!(looked > 400);
    // what stands in it has room all along the bend: the last row, or the last box, with none of them, and with five
    for tiles in 0..=5 {
        let plan = crate::panel::plan(true);
        c.stands_on(plan.base(tiles as f32));
        c.goes(Stop::Keys, 0.0, true);
        let l = outline(&c.sheet().unwrap());
        // (the round sign at the row's left, the figure's corner at its right; or a box's own corners)
        let (left, right) = if tiles == 0 { ((plan.x + 10.0, plan.lines[1].unwrap(), 10.0), (plan.x + plan.w, plan.lines[1].unwrap() + 6.0, 0.0)) } else { ((plan.x + 27.0, plan.base(tiles as f32) - 27.0, 27.0), (plan.x + plan.w - 27.0, plan.base(tiles as f32) - 27.0, 27.0)) };
        for (x, y, r) in [left, right] {
            let least = l.iter().map(|p| (p.0 - f64::from(x)).hypot(p.1 - f64::from(y)) - f64::from(r)).fold(f64::MAX, f64::min);
            assert!((12.0..19.0).contains(&least), "{tiles} boxes: {least} round what stands at {x} {y}");
        }
    }
}
