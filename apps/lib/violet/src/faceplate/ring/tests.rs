use super::*;
use crate::faceplate::look;

const F: f32 = 1. / 60.;
const WHITE: Color = 0xffff_ffff;
const ALL: [Mode; 11] = [Mode::Idle, Mode::Listen, Mode::Think, Mode::Speak, Mode::Build, Mode::Fetch, Mode::Load, Mode::Ask, Mode::Stopped, Mode::Hand, Mode::Sits];

fn held() -> impl Drop {
    let held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    held
}
/// A ring that has been in `mode` for some seconds, with a voice in it where that is what it shows.
fn in_it(points: usize, mode: Mode, t: f64) -> Ring {
    let mut r = Ring::new(points);
    r.fetched(0.6);
    r.settle(mode, t);
    if matches!(mode, Mode::Listen | Mode::Speak) {
        (0..60).for_each(|i| speaks(&mut r, i));
    }
    r
}
/// A sixtieth of a second further, while somebody speaks in words: four or five syllables a second, none as loud as the one before.
fn speaks(r: &mut Ring, i: usize) {
    r.push(0.7 * (0.5 + 0.5 * (i as f32 * 0.46).sin()) * (0.7 + 0.3 * (i as f32 * 0.11).cos()));
    r.step(F);
}
fn picture(r: &Ring, size: f32) -> Canvas {
    let n = (size * SCALE) as usize + 8;
    let mut cv = Canvas::new(n, n);
    cv.px.fill(0xff00_0000);
    r.draw(&mut cv, n as f32 / 2. / SCALE, n as f32 / 2. / SCALE, size, WHITE);
    cv
}
/// Where every dot is, how large and how bright.
fn dots(r: &Ring, size: f32) -> Vec<Option<(f32, f32, f32, f32)>> {
    let mut all = vec![None; r.grains.len()];
    r.dots(size, |i, (x, y), large, light| all[i] = Some((x, y, large, light)));
    all
}
fn lit_in(cv: &Canvas) -> f32 {
    cv.px.iter().map(|p| (p & 0xff) as f32).sum()
}

#[test]
fn the_grains_are_those_of_ring_js() {
    // 90 points: 306 grains on the line and 216 of the finer dust; 150: 510 and 360
    assert_eq!(grains(90).len(), 522);
    assert_eq!(grains(150).len(), 870);
    assert_eq!(grains(90).iter().filter(|g| g.extra).count(), 216);
    let g = grains(90);
    let near = g.iter().filter(|g| !g.extra && g.faint == 1.).count() as f32 / 306.;
    assert!((0.72..0.88).contains(&near), "{near}");
    assert!(g.iter().filter(|g| !g.extra && g.faint == 1.).all(|g| g.o.abs() <= 0.1275));
}

/// Two programs draw one ring, the one at the top edge and the one on her page: at the same time it is the same.
#[test]
fn a_ring_in_one_state_is_a_function_of_its_time() {
    let _look = held();
    for mode in ALL {
        let mut stepped = Ring::settled(POINTS, mode, 3.);
        (0..30).for_each(|_| stepped.step(F));
        let fresh = Ring::settled(POINTS, mode, 3.5);
        for (a, b) in dots(&stepped, 52.).iter().zip(dots(&fresh, 52.)) {
            let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
            assert!((a.0 - b.0).hypot(a.1 - b.1) < 0.05 && (a.3 - b.3).abs() < 0.02, "{mode:?}: {a:?} {b:?}");
        }
    }
}

/// Where the lights of a ring that thinks are, from the top on, clockwise (rounds): wherever it is brighter than anywhere near.
fn lights(r: &Ring) -> Vec<f32> {
    const N: usize = 72;
    let (mut sum, mut all) = ([0f32; N], [0.001f32; N]);
    r.each(90., |_, g| Some(r.turned_to(g)), |i, d| {
        let k = ((d.a / TAU + 0.25).rem_euclid(1.) * N as f32) as usize % N;
        if r.grains[i].faint == 1. && r.grains[i].o.abs() < 0.06 {
            (sum[k], all[k]) = (sum[k] + d.light, all[k] + 1.);
        }
    });
    let of = |k: usize| (0..3).map(|d| sum[(k + N + d - 1) % N]).sum::<f32>() / (0..3).map(|d| all[(k + N + d - 1) % N]).sum::<f32>();
    (0..N).filter(|&k| of(k) > 0.62 && (1..=8).all(|d| of(k) >= of((k + d) % N) && of(k) > of((k + N - d) % N))).map(|k| k as f32 / N as f32).collect()
}

/// One light when she thinks a little, then two, then three, evenly after each other; and the harder she thinks the more of the ring is bright. Something that is only on its way is one light,
/// however hard she thinks otherwise.
#[test]
fn how_hard_she_thinks_is_how_many_lights_follow_each_other() {
    let _look = held();
    let think = |mode: Mode, hard: f32, t: f64| {
        let mut r = Ring::new(FIRST_POINTS);
        r.hard(hard);
        r.settle(mode, t);
        r
    };
    for (mode, hard, many) in [(Mode::Think, 0., 1), (Mode::Think, 0.5, 2), (Mode::Think, 1., 3), (Mode::Load, 1., 1)] {
        for t in [2., 5.3, 9.1] {
            let all = lights(&think(mode, hard, t));
            assert_eq!(all.len(), many, "{mode:?} {hard}: {all:?}");
            for w in all.windows(2) {
                assert!((w[1] - w[0] - 1. / many as f32).abs() < 0.06, "{hard}: evenly round it: {all:?}");
            }
        }
    }
    let bright: Vec<f32> = [0., 0.25, 0.5, 0.75, 1.].map(|hard| [2., 5.3, 9.1].map(|t| lit_in(&picture(&think(Mode::Think, hard, t), 90.))).iter().sum()).to_vec();
    assert!(bright.windows(2).all(|w| w[1] > w[0] * 1.03) && bright[4] > bright[0] * 1.6, "{bright:?}");
}

/// Somebody pulls her level from one end to the other, and it goes with the finger: no light is ever at another place at once, and it comes to rest by itself.
#[test]
fn another_level_moves_the_lights_and_never_puts_them_elsewhere() {
    let _look = held();
    let mut r = Ring::settled(POINTS, Mode::Think, 2.);
    r.hard(0.);
    (0..120).for_each(|_| r.step(F));
    let (mut last, mut most) = (behind_the_first(r.hard.value), 0f32);
    assert_eq!(last, [0.; 3]);
    for _ in 0..120 {
        // (all of the way at once, which no finger does)
        r.hard(1.);
        r.step(F);
        let now = behind_the_first(r.hard.value);
        most = most.max((0..3).map(|k| (now[k] - last[k]).abs()).fold(0., f32::max));
        last = now;
    }
    assert!((last[1] - TAU * 2. / 3.).abs() < 0.01 && (last[2] - TAU / 3.).abs() < 0.01, "{last:?}");
    // (a twentieth of a round in a picture, one after the other: a light that goes there, not one that is there)
    assert!(most < 0.32 && r.over(), "{most}");
}

/// From every state into every other: no dot is at another place at once, none is there or gone at once, and soon it is as if it had never been in another one.
#[test]
fn from_one_state_to_another_nothing_jumps() {
    let _look = held();
    for size in [22., 52., 164.] {
        for from in ALL {
            for to in ALL.into_iter().filter(|to| *to != from) {
                let mut r = in_it(TALK_POINTS, from, 4.);
                let mut last = dots(&r, size);
                r.set(to);
                for n in 0..110 {
                    if matches!(to, Mode::Listen | Mode::Speak) { speaks(&mut r, n) } else { r.step(F) }
                    let now = dots(&r, size);
                    for (i, (a, b)) in last.iter().zip(&now).enumerate() {
                        let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
                        // (one that is not seen may be anywhere)
                        let far = if a.3 > 0.02 && b.3 > 0.02 { (a.0 - b.0).hypot(a.1 - b.1) } else { 0. };
                        // (a light that goes round comes over a dot in a tenth of a second, and one that goes back to the others in half of that)
                        // (a voice that comes to a dot takes it along faster than anything she does)
                        let most = if to == Mode::Listen { 0.06 } else { 0.034 } * size + 0.3;
                        assert!(far < most && (a.3 - b.3).abs() < 0.45, "{size}: {from:?} to {to:?}, picture {n}, dot {i}: {a:?} and then {b:?}");
                    }
                    last = now;
                }
                assert!(r.over(), "{from:?} to {to:?}: it has arrived");
            }
        }
    }
}

/// At a glance, as small as in a key: how wide the ring is, how thick, how bright, where it is brightest and how round it is tell every state from every other one.
#[test]
fn small_or_large_no_state_is_taken_for_another() {
    let _look = held();
    #[derive(Clone, Copy, Debug)]
    struct Glance {
        far: f32,
        thick: f32,
        bright: f32,
        /// How much brighter the brightest eighth of it is than all of it; how much farther out it is at its corners than at its sides.
        one: f32,
        square: f32,
        low: f32,
    }
    let glance = |r: &Ring, size: f32| {
        let all: Vec<_> = dots(r, size).into_iter().flatten().map(|d| (d.0.hypot(d.1) / size, d.1.atan2(d.0), d.3 * d.2 * d.2, d.1 / size)).collect();
        let sum: f32 = all.iter().map(|d| d.2).sum();
        let mean = |of: &dyn Fn(&(f32, f32, f32, f32)) -> f32| all.iter().map(|d| of(d) * d.2).sum::<f32>() / sum;
        let far = mean(&|d| d.0);
        let at = |a: f32| all.iter().filter(|d| ((d.1 - a + PI).rem_euclid(TAU) - PI).abs() < TAU / 16.).map(|d| (d.0 * d.2, d.2)).fold((0., 0.001), |s, d| (s.0 + d.0, s.1 + d.1));
        let eighths: Vec<(f32, f32)> = (0..16).map(|k| at(k as f32 / 16. * TAU)).collect();
        let out = |k: usize| eighths[k].0 / eighths[k].1;
        let corners = (out(2) + out(6) + out(10) + out(14)) / (out(0) + out(4) + out(8) + out(12));
        Glance { far, thick: mean(&|d| (d.0 - far).abs()), bright: sum / size / size * 10., one: eighths.iter().map(|e| e.1).fold(0., f32::max) / sum * 8., square: corners, low: mean(&|d| d.3) }
    };
    for size in [22., 164.] {
        let states = [Mode::Idle, Mode::Listen, Mode::Think, Mode::Speak, Mode::Build, Mode::Fetch, Mode::Ask, Mode::Stopped];
        // (each at a few moments of itself: a voice is loud and low, a light is here and there)
        let all: Vec<(Mode, Vec<Glance>)> = states.iter().map(|&m| (m, (0..6).map(|k| glance(&in_it(TALK_POINTS, m, 4. + 0.37 * k as f64), size)).collect())).collect();
        for (n, (a, la)) in all.iter().enumerate() {
            for (b, lb) in &all[n + 1..] {
                // (how far apart they are in what tells them best, in steps of what one sees at once)
                let apart = |of: fn(&Glance) -> f32, step: f32| {
                    let ends = |l: &[Glance]| l.iter().map(of).fold((f32::MAX, f32::MIN), |e, v| (e.0.min(v), e.1.max(v)));
                    let ((a0, a1), (b0, b1)) = (ends(la), ends(lb));
                    (b0 - a1).max(a0 - b1) / step
                };
                let most = [apart(|g| g.far, 0.012), apart(|g| g.thick, 0.008), apart(|g| g.bright.ln(), 0.16), apart(|g| g.one, 0.35), apart(|g| g.square, 0.05), apart(|g| g.low, 0.012)];
                assert!(most.iter().any(|m| *m > 1.), "{size}: {a:?} and {b:?} look alike: {most:?}\n{la:?}\n{lb:?}");
            }
        }
    }
}

/// One's own voice begins at the top and runs down both sides; hers moves all of the circle at once.
#[test]
fn ones_voice_runs_round_and_hers_moves_all_of_it() {
    let _look = held();
    // how far apart the dust is at the top and at the foot, how far out all of it is, soon after a sound
    let after = |mode: Mode, pictures: usize| {
        let mut r = Ring::settled(TALK_POINTS, mode, 4.);
        for n in 0..pictures {
            if n < 8 {
                r.push(1.);
            }
            r.step(F);
        }
        let (mut wide, mut out) = ([(0f32, 0f32); 2], (0f32, 0f32));
        for d in dots(&r, 164.).into_iter().flatten().filter(|d| d.3 > 0.1) {
            let far = d.0.hypot(d.1);
            out = (out.0 + far, out.1 + 1.);
            if d.0.abs() < 20. {
                let w = &mut wide[usize::from(d.1 > 0.)];
                *w = (w.0 + (far - 54.).abs(), w.1 + 1.);
            }
        }
        (wide.map(|w| w.0 / w.1), out.0 / out.1)
    };
    let (rests, early, late) = (after(Mode::Listen, 0), after(Mode::Listen, 9), after(Mode::Listen, 44));
    assert!(early.0[0] > rests.0[0] * 2.2 && early.0[1] < rests.0[1] * 1.3, "at first only the top hears it: {rests:?} {early:?}");
    assert!(late.0[1] > early.0[1] * 1.3, "and then the foot: {early:?} {late:?}");
    let (rests, early) = (after(Mode::Speak, 0), after(Mode::Speak, 9));
    assert!(early.1 > rests.1 * 1.10 && early.0.iter().zip(rests.0).all(|(a, b)| a > &(b + 3.)), "all of it, outwards: {rests:?} {early:?}");
}

/// All of it is a quarter of itself, and one soft light comes and goes at the top.
#[test]
fn while_she_waits_one_light_comes_and_goes_at_the_top() {
    let _look = held();
    let at = |r: &Ring, top: bool| {
        let all: Vec<f32> = dots(r, 52.).into_iter().flatten().filter(|d| if top { d.1 < -14. && d.0.abs() < 5. } else { d.1 > -6. }).map(|d| d.3).collect();
        all.iter().sum::<f32>() / all.len() as f32
    };
    let rests = at(&Ring::settled(POINTS, Mode::Idle, 4.), false);
    let film: Vec<(f32, f32)> = (0..=28).map(|k| Ring::settled(POINTS, Mode::Ask, 28. + 0.1 * k as f64)).map(|r| (at(&r, true) / rests, at(&r, false) / rests)).collect();
    assert!(film.iter().all(|f| (0.18..0.40).contains(&f.1)), "the rest of it is calm: {film:?}");
    assert!(film[0].0 < 0.4 && film[14].0 > 0.8 && film[28].0 < 0.4 && film.windows(2).all(|w| (w[1].0 - w[0].0).abs() < 0.18), "{film:?}");
}

/// They fall a few points, get pale and stand; and nothing asks for another picture.
#[test]
fn what_stopped_falls_a_little_gets_pale_and_stands_still() {
    let _look = held();
    for (size, least, most) in [(22., 0.6, 2.5), (52., 1.2, 5.), (164., 3., 10.)] {
        let mut r = in_it(TALK_POINTS, Mode::Think, 4.);
        let was = dots(&Ring::settled(TALK_POINTS, Mode::Idle, 0.), size);
        r.set(Mode::Stopped);
        (0..200).for_each(|_| r.step(F));
        assert!(!r.lively(), "it stands");
        let stands = dots(&r, size);
        (0..30).for_each(|_| r.step(F));
        for (a, b) in stands.iter().zip(dots(&r, size)) {
            assert!(a.unwrap_or_default().0 == b.unwrap_or_default().0);
        }
        let fell: Vec<f32> = (0..was.len()).filter(|i| stands[*i].is_some()).map(|i| { let (x, y) = fallen(i, size); x.hypot(y) }).collect();
        let mean = fell.iter().sum::<f32>() / fell.len() as f32;
        assert!(mean > least && fell.iter().all(|f| *f < most), "{size}: {mean}, and at the most {}", fell.iter().copied().fold(0., f32::max));
        assert!(stands.iter().flatten().all(|d| d.3 < 0.32) && lit_in(&picture(&r, size)) > 100.);
    }
}

/// However loud somebody is, nothing of it is cut off: every dot is in the ring's box.
#[test]
fn nothing_leaves_its_box() {
    let _look = held();
    for mode in ALL {
        for size in [22., 28., 52., 164.] {
            let mut r = Ring::settled(TALK_POINTS, mode, 4.);
            for n in 0..240 {
                if n % 60 < 40 {
                    r.push(1.);
                }
                r.step(F);
                for d in dots(&r, size).into_iter().flatten().filter(|d| d.3 > 0.02) {
                    // (a square is that at its corners; what fell apart may lie under it)
                    let most = size / 2. + if mode == Mode::Stopped { 0.05 * size } else { 0. };
                    assert!(d.0.abs() + d.2 / 2. < most + 0.4 && d.1.abs() + d.2 / 2. < most + 0.4, "{mode:?} at {size}: {d:?}");
                }
            }
        }
    }
}

/// Somebody who wants no motion sees one picture of each state, and each says which it is.
#[test]
fn without_motion_each_state_has_its_picture() {
    let _look = held();
    look::wear(look::settings_from(&[("form", "studio"), ("reduce", "on")]));
    let mut seen: Vec<(Mode, Vec<u32>)> = Vec::new();
    for mode in [Mode::Idle, Mode::Listen, Mode::Think, Mode::Speak, Mode::Build, Mode::Ask, Mode::Stopped] {
        let mut r = Ring::settled(POINTS, Mode::Idle, 3.);
        r.set(mode);
        r.step(F);
        let first = picture(&r, 28.).px.to_vec();
        (0..20).for_each(|_| r.step(F));
        assert!(picture(&r, 28.).px[..] == first[..] && !r.lively() && !moving(mode), "{mode:?} moves");
        for (other, px) in &seen {
            let differ = px.iter().zip(&first).filter(|(a, b)| (*a & 0xff).abs_diff(*b & 0xff) > 60).count();
            assert!(differ > 60, "{mode:?} and {other:?}: {differ}");
        }
        seen.push((mode, first));
    }
}

#[test]
fn the_kept_ring_follows_a_moving_key() {
    let _look = held();
    let mut cv = Canvas::new(200, 200);
    draw(&mut cv, 20., 20., 28., Mode::Hand, 5.0, WHITE);
    draw(&mut cv, 20., 24., 28., Mode::Hand, 5.016, WHITE);
    assert_eq!(KEPT.with(|k| k.borrow().len()), 1);
    // two keys in one frame: two rings
    draw(&mut cv, 70., 24., 28., Mode::Hand, 5.016, WHITE);
    assert_eq!(KEPT.with(|k| k.borrow().len()), 2);
}

/// `RING_SHOT=dir cargo test -p violet ring::tests::pictures`: every state at every size there is, on black and on white, six moments of each beside each other, for a look by eye.
#[test]
fn pictures() {
    let Ok(dir) = std::env::var("RING_SHOT") else { return };
    let _look = held();
    let states: [(Mode, f32); 11] = [(Mode::Fetch, 0.5), (Mode::Idle, 0.5), (Mode::Listen, 0.5), (Mode::Think, 0.), (Mode::Think, 0.5), (Mode::Think, 1.), (Mode::Speak, 0.5), (Mode::Build, 0.5), (Mode::Ask, 0.5), (Mode::Stopped, 0.5), (Mode::Load, 0.5)];
    for (ground, ink, end) in [(0xff00_0000, WHITE, ""), (0xffff_ffff, 0xff1c_1c1c, "-light")] {
        for (size, points) in [(164f32, TALK_POINTS), (52., POINTS), (34., POINTS), (28., POINTS), (22., POINTS)] {
            let (cell, n) = (size + 16., 6);
            let mut cv = Canvas::new((cell * SCALE) as usize * n, (cell * SCALE) as usize * states.len());
            cv.px.fill(ground);
            for (row, (mode, hard)) in states.into_iter().enumerate() {
                let mut r = in_it(points, mode, 4.);
                r.hard(hard);
                (0..60).for_each(|i| if matches!(mode, Mode::Listen | Mode::Speak) { speaks(&mut r, i) } else { r.step(F) });
                for col in 0..n {
                    (0..14).for_each(|i| if matches!(mode, Mode::Listen | Mode::Speak) { speaks(&mut r, 60 + 14 * col + i) } else { r.step(F) });
                    r.draw(&mut cv, (col as f32 + 0.5) * cell, (row as f32 + 0.5) * cell, size, ink);
                }
            }
            let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/ring-{size}{end}.ppm"), out).unwrap();
        }
    }
}

/// (dots, pixels, ms) of a picture of it, the mean of a second.
fn costs(points: usize, mode: Mode, size: f32) -> (f32, f32, f64) {
    let mut r = in_it(points, mode, 9.);
    let c = size / 2. + 4.;
    let frame = [4. * SCALE, 4. * SCALE, (size + 4.) * SCALE, (size + 4.) * SCALE];
    let (mut dots, mut pixels, mut took) = (0usize, 0usize, 0.);
    let n = ((size + 8.) * SCALE) as usize;
    let mut cv = Canvas::new(n, n);
    for i in 0..60 {
        if matches!(mode, Mode::Listen | Mode::Speak) { speaks(&mut r, 60 + i) } else { r.step(F) }
        r.dots(size, |_, (x, y), large, light| {
            if light > 0.004 {
                dots += 1;
                covers(frame, (c + x) * SCALE, (c + y) * SCALE, large / 2. * SCALE, |_, _, _| pixels += 1);
            }
        });
        let at = std::time::Instant::now();
        (0..8).for_each(|_| r.draw(&mut cv, c, c, size, WHITE));
        took += at.elapsed().as_secs_f64() * 1000. / 8.;
    }
    (dots as f32 / 60., pixels as f32 / 60., took / 60.)
}
/// Her ring in a talk, on her page while one talks and on a build's page: at its dearest it costs no more than the ring before it did at its own, which was while it thought (counted in that
/// of version 22, the mean of a second: so many dots, and so many pixels written for them). `--nocapture`: how long a picture takes here.
#[test]
fn it_costs_no_more_than_the_ring_before_it() {
    let _look = held();
    for (size, points, had) in [(52., POINTS, (522., 2978.)), (134., TALK_POINTS, (696., 5671.)), (268., FIRST_POINTS, (870., 20692.))] {
        for mode in ALL {
            let (dots, pixels, ms) = costs(points, mode, size);
            eprintln!("{size:>4} {mode:?}: {dots:.0} dots, {pixels:.0} pixels, {ms:.3} ms");
            assert!(dots <= had.0 && pixels <= had.1, "{mode:?} at {size}: {dots} dots and {pixels} pixels, and {had:?} before");
        }
    }
}

/// (28 December, the owner, of the ring at the top edge: "sometimes looking a bit flat, not feeling alive going through the different thinking, loading etc. states") As small as it is there it has a near and a far side, that
/// goes round, and its circle is wider with a voice in it; and going over into something else it draws together and lets go. Large, there is none of that.
#[test]
fn small_it_stands_in_space_and_is_never_flat() {
    let _look = held();
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    // how wide it is, and where its brightest quarter is (rounds) and how much brighter that is than the one across
    let seen = |r: &Ring, size: f32| {
        let all: Vec<_> = dots(r, size).into_iter().flatten().filter(|d| d.3 > 0.02).collect();
        let quarter = |k: usize| all.iter().filter(|d| ((d.1.atan2(d.0) / TAU - k as f32 / 16. + 0.5).rem_euclid(1.) - 0.5).abs() < 0.125).map(|d| d.3 * d.2 * d.2).sum::<f32>();
        let light: Vec<f32> = (0..16).map(quarter).collect();
        let at = (0..16).max_by(|a, b| light[*a].total_cmp(&light[*b])).unwrap();
        (mean(&all.iter().map(|d| d.0.hypot(d.1)).collect::<Vec<_>>()) / size, at as f32 / 16., light[at] / light[(at + 8) % 16].max(0.01))
    };
    for mode in [Mode::Idle, Mode::Sits, Mode::Think, Mode::Load] {
        let film: Vec<_> = (0..12).map(|k| seen(&Ring::settled(POINTS, mode, 40. + 0.5 * k as f64), 28.)).collect();
        assert!(film.iter().filter(|f| f.2 > 1.3).count() >= 8, "{mode:?}: one side is nearer: {film:?}");
        let mut places: Vec<_> = film.iter().map(|f| (f.1 * 16.) as i32).collect();
        places.sort();
        places.dedup();
        assert!(places.len() >= 5, "{mode:?}: and that goes round: {film:?}");
    }
    for (size, wider) in [(28., 1.17), (164., 1.10)] {
        let quiet = Ring::settled(POINTS, Mode::Speak, 4.);
        let mut loud = quiet.clone();
        (0..14).for_each(|_| { loud.push(0.8); loud.step(F) });
        assert!(seen(&loud, size).0 > seen(&quiet, size).0 * wider, "{size}: {} and {}", seen(&loud, size).0, seen(&quiet, size).0);
    }
    for (size, narrower) in [(28., 0.90), (164., 0.98)] {
        let mut r = Ring::settled(POINTS, Mode::Think, 4.);
        r.set(Mode::Speak);
        let wide: Vec<f32> = (0..90).map(|_| { r.step(F); seen(&r, size).0 }).collect();
        let least = wide.iter().copied().fold(1., f32::min) / wide[89];
        assert!(if size < 100. { least < narrower } else { least > narrower - 0.03 }, "{size}: {least}");
    }
}

/// `RING_FILM=dir cargo test -p violet ring::tests::films`: three seconds of every state as it stands at the top edge, white on black, thirty pictures a second beside each other; and she goes from one into the next. For a look by eye.
#[test]
fn films() {
    let Ok(dir) = std::env::var("RING_FILM") else { return };
    let _look = held();
    let save = |name: &str, r: &mut Ring, size: f32, n: usize, set: &dyn Fn(&mut Ring, usize)| {
        let side = ((size + 4.) * SCALE) as usize;
        let mut cv = Canvas::new(side * n, side);
        cv.px.fill(0xff00_0000);
        for col in 0..n {
            for i in 0..2 {
                set(r, col * 2 + i);
                if matches!(r.mode(), Mode::Listen | Mode::Speak) && (col * 2 + i) % 150 > 30 { speaks(r, col * 2 + i) } else { r.step(F) }
            }
            r.draw(&mut cv, (col as f32 + 0.5) * side as f32 / SCALE, side as f32 / 2. / SCALE, size, WHITE);
        }
        let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    };
    for (size, points) in [(28., POINTS), (41., TALK_POINTS)] {
        for mode in ALL {
            let mut r = Ring::settled(points, mode, 4.);
            r.fetched(0.6);
            save(&format!("{size}-{mode:?}"), &mut r, size, 90, &|_, _| {});
        }
        let order = [Mode::Listen, Mode::Think, Mode::Build, Mode::Speak, Mode::Ask, Mode::Idle];
        save(&format!("{size}-goes"), &mut Ring::settled(points, Mode::Idle, 4.), size, 180, &|r, i| r.set(order[(i / 60).min(5)]));
    }
}
