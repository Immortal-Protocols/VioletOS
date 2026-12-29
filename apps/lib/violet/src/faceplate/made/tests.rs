use super::*;
use crate::faceplate::look;

const F: f32 = 1. / 60.;
const WHITE: Color = 0xffff_ffff;
const BLACK: Color = 0xff00_0000;
const ALL: [What; 2] = [What::Phone, What::Copy];
/// What has an outline of its own.
const MADE: [What; 1] = [What::Phone];

/// It goes on until it is `to` far, all of it in `all` seconds; then for `more` seconds.
fn on(m: &mut Dust, share: &mut f32, to: f32, all: f32, more: f32) {
    while *share < to {
        *share = (*share + F / all).min(to);
        m.step(*share, Stands::Goes, F);
    }
    (0..(more / F) as usize).for_each(|_| m.step(to, Stands::Goes, F));
}
fn all_of(m: &Dust, side: f32) -> Vec<Mark> {
    let mut out = Vec::new();
    m.each(side, |i, mark| {
        if i < m.dots.len() {
            out.resize(out.len().max(i + 1), Mark { at: (f32::NAN, 0.), size: 0., light: 0., tail: None });
            out[i] = mark;
        }
    });
    out
}
fn on_a_page(side: f32, draw: impl FnOnce(&mut Canvas, f32)) -> Canvas {
    let n = (side * SCALE) as usize + 60;
    let mut cv = Canvas::new(n, n);
    cv.px.fill(BLACK);
    draw(&mut cv, n as f32 / 2. / SCALE);
    cv
}
fn picture(m: &Dust, side: f32) -> Canvas {
    on_a_page(side, |cv, mid| m.draw(cv, mid, mid, side, WHITE))
}
/// How much two pictures differ: the mean over what either has in it, of 255.
fn apart(a: &Canvas, b: &Canvas) -> f32 {
    let all = a.px.iter().zip(&b.px).map(|(a, b)| (a & 0xff, b & 0xff)).filter(|(a, b)| a + b > 0);
    let (sum, n) = all.fold((0, 0), |s, (a, b)| (s.0 + a.abs_diff(b), s.1 + 1));
    sum as f32 / n.max(1) as f32
}
fn held() -> impl Drop {
    let held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    held
}
fn tile() -> Thing {
    Thing { fill: 0xff17_1717, sign: "letter/T".into() }
}

#[test]
fn it_is_the_same_however_often_it_is_drawn() {
    let _look = held();
    let after = |steps: &[f32]| {
        let mut m = Dust::begins(What::Phone, Form::Large, 132.);
        let (mut t, mut k) = (0., 0);
        while t < 5. {
            let dt = steps[k % steps.len()].min(5. - t);
            (t, k) = (t + dt, k + 1);
            m.step(0.4, Stands::Goes, dt);
        }
        all_of(&m, 132.)
    };
    let (often, seldom, unevenly) = (after(&[F]), after(&[1. / 30.]), after(&[0.011, 0.029, 0.016]));
    for other in [&seldom, &unevenly] {
        let far = often.iter().zip(other).map(|(a, b)| (a.at.0 - b.at.0).hypot(a.at.1 - b.at.1)).fold(0., f32::max);
        assert!(far < 1.2, "one stands {far} points elsewhere");
    }
    // and drawn twice it is twice the same
    assert!(after(&[F]) == often);
}

/// How many have settled is how far the work is; and they close the outline from the middle of its top, clockwise, without a gap.
#[test]
fn it_closes_from_its_top_clockwise_as_far_as_the_work_is() {
    let _look = held();
    for what in MADE {
        let mut m = Dust::begins(what, Form::Large, 132.);
        assert!(m.dots.iter().all(|d| d.left == NEVER), "at first her ring is whole");
        let mut share = 0.;
        for to in [0.05, 0.2, 0.5, 0.8, 0.95] {
            on(&mut m, &mut share, to, 20., 4.);
            let sit: Vec<f32> = m.dots.iter().filter(|d| d.sits != NEVER).map(|d| m.seats[d.seat].round).collect();
            let many = sit.len() as f32 / m.dots.len() as f32;
            assert!((many - to).abs() < 0.07 && (m.far() - to).abs() < 0.01, "{what:?} at {to}: {many}");
            // (the drop of the phone is there first)
            let end = sit.iter().copied().fold(0., f32::max);
            assert!((end - to).abs() < 0.08 && (0..(end * 40.) as usize).all(|k| sit.iter().any(|r| (r - k as f32 / 40.).abs() < 0.03)), "{what:?} at {to}: closed up to {end}");
            // (never back, whatever anybody says)
            m.step(0.01, Stands::Goes, F);
            assert!(m.far() > to - 0.01);
            // one that stands there when one comes has as many, in the same places
            let stands = Dust::at(what, Form::Large, 132., to);
            let n = (to * m.dots.len() as f32).round() as usize;
            assert!(stands.dots.iter().filter(|d| d.sits != NEVER).count() == n && stands.dots.iter().filter(|d| d.sits != NEVER).all(|d| d.seat < n));
            assert_eq!(stands.moves(), Moves::Lives);
        }
    }
}

/// The ring gets thinner and is never broken: wherever one looks on it the next dot is not much further than the others are apart.
#[test]
fn her_ring_never_has_a_hole() {
    let _look = held();
    for what in MADE {
        let mut m = Dust::begins(what, Form::Large, 132.);
        let mut share = 0.;
        for to in [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.88] {
            on(&mut m, &mut share, to, 25., 1.);
            let mut at: Vec<f32> = m.round.iter().map(|&i| m.dots[i].a).collect();
            at.sort_by(f32::total_cmp);
            let widest = (0..at.len()).map(|k| (at[(k + 1) % at.len()] - at[k]).rem_euclid(TAU)).fold(0., f32::max);
            let mean = TAU / at.len() as f32;
            assert!(widest < (mean * 3.).max(0.34), "{what:?} at {to}: {:.0} degrees with nothing in them, and {:.0} between two", widest.to_degrees(), mean.to_degrees());
        }
    }
}

/// A whole life of it, picture by picture: from her ring to the closed outline. No dot is ever at two places in two pictures, none sets off or stops at once, and none shoots through the middle.
#[test]
fn no_dot_jumps_and_none_goes_through_the_middle() {
    let _look = held();
    for what in MADE {
        let mut m = Dust::begins(what, Form::Large, 132.);
        let (mut share, mut film) = (0f32, vec![all_of(&m, 132.)]);
        for n in 0..900 {
            share = (share + if (300..330).contains(&n) { 0.004 } else { 0.0009 }).min(0.88);
            m.step(share, Stands::Goes, F);
            film.push(all_of(&m, 132.));
        }
        let ends = film.len();
        for _ in 0..220 {
            m.step(1., Stands::Done, F);
            film.push(all_of(&m, 132.));
        }
        assert!(m.moves() == Moves::Still, "{what:?}: it comes to rest");
        let (mut fastest, mut hardest) = ((0f32, 0), (0f32, 0));
        for n in 1..film.len() - 1 {
            for i in 0..m.dots.len() {
                let [a, b, c] = [&film[n - 1][i], &film[n][i], &film[n + 1][i]];
                let (v, w) = ((b.at.0 - a.at.0, b.at.1 - a.at.1), (c.at.0 - b.at.0, c.at.1 - b.at.1));
                let (fast, hard) = (w.0.hypot(w.1), (w.0 - v.0).hypot(w.1 - v.1));
                if fast > fastest.0 {
                    fastest = (fast, n);
                }
                if hard > hardest.0 {
                    hardest = (hard, n);
                }
                // (the last lights are three to seven times as fast as the others)
                let most = if n + 1 < ends { (0.3, 0.8) } else { (0.62, 1.4) };
                assert!((c.light - b.light).abs() < most.0 && (c.size - b.size).abs() < most.1, "{what:?}: dot {i} in picture {n}: {b:?} and then {c:?}");
            }
        }
        // (points in a sixtieth of a second)
        assert!(fastest.0 < 13. && fastest.1 >= ends, "{what:?}: {fastest:?}");
        assert!(hardest.0 < 1.6, "{what:?}: {hardest:?}");
        // while it is made they are no faster than one can follow, and on its way from the ring to its place none comes much nearer to the middle than that is
        let calm = &film[60..ends];
        for i in 0..m.dots.len() {
            let fast = calm.windows(2).map(|p| (p[1][i].at.0 - p[0][i].at.0).hypot(p[1][i].at.1 - p[0][i].at.1)).fold(0., f32::max);
            assert!(fast < 4.6, "{what:?}: dot {i}: {fast} points in one picture");
            let way: Vec<f32> = calm.iter().map(|p| p[i].at.0.hypot(p[i].at.1)).collect();
            let least = way.iter().copied().fold(f32::MAX, f32::min);
            // (what is in the ring grows with it by a third)
            assert!(least > way[0].min(way[way.len() - 1]) * 0.74 - 2.5, "{what:?}: dot {i} goes from {} to {} and comes as near as {least}", way[0], way[way.len() - 1]);
        }
    }
}

/// It gets calm, all of it at a part of its light, one light comes and goes at its top, and nothing goes any further; answered, it goes on with what was done meanwhile.
#[test]
fn it_waits_calmly_and_goes_on() {
    let _look = held();
    for (form, side) in [(Form::Large, 132.), (Form::Small, 28.)] {
        let mut m = Dust::begins(What::Phone, form, side);
        let mut share = 0.;
        on(&mut m, &mut share, 0.5, 12., 3.);
        let light = |m: &Dust, top: bool| {
            let cv = picture(m, side);
            let half = cv.w / 2;
            // (the upper sixth of it, near its middle; and its lower half)
            let of = |x: usize, y: usize| if top { x.abs_diff(half) < (side * 0.18) as usize && y < half - (side * 0.42) as usize } else { y > half + (side * 0.2) as usize };
            (0..cv.h).flat_map(|y| (0..cv.w).map(move |x| (x, y))).filter(|&(x, y)| of(x, y)).map(|(x, y)| cv.px[y * cv.w + x] & 0xff).sum::<u32>() as f32
        };
        let (goes, far) = (light(&m, false), m.far());
        (0..150).for_each(|_| m.step(0.9, Stands::Waits, F));
        let film: Vec<(f32, f32)> = (0..180).map(|_| { m.step(0.9, Stands::Waits, F); (light(&m, true), light(&m, false)) }).collect();
        let ends = |of: fn(&(f32, f32)) -> f32| film.iter().map(of).fold((f32::MAX, 0f32), |e, v| (e.0.min(v), e.1.max(v)));
        assert!(ends(|f| f.1).1 < goes * 0.72, "{form:?}: the rest of it is paler: {goes}, and then {:?}", ends(|f| f.1));
        assert!(ends(|f| f.0).1 > ends(|f| f.0).0 * 1.7 && ends(|f| f.1).1 < ends(|f| f.1).0 * 1.2, "{form:?}: one light, at the top: {:?}, and below {:?}", ends(|f| f.0), ends(|f| f.1));
        assert!((m.far() - far).abs() < 0.02 && m.moves() == Moves::Lives, "{form:?}: no further than {far}");
        (0..240).for_each(|_| m.step(0.9, Stands::Goes, F));
        assert!(m.far() > 0.7, "{form:?}: it goes on: {}", m.far());
    }
}

#[test]
fn what_failed_falls_apart_a_little_gets_pale_and_stays_so() {
    let _look = held();
    for (form, side) in [(Form::Large, 132.), (Form::Small, 48.), (Form::Small, 22.)] {
        let mut m = Dust::begins(What::Phone, form, side);
        let mut share = 0.;
        on(&mut m, &mut share, 0.6, 12., 0.3);
        let (was, light) = (all_of(&m, side), |cv: &Canvas| cv.px.iter().map(|p| u64::from(p & 0xff)).sum::<u64>() as f32);
        let before = light(&picture(&m, side));
        let mut pictures = vec![before];
        for n in 0..90 {
            m.step(0.7, Stands::Failed, F);
            pictures.push(light(&picture(&m, side)));
            assert!(pictures[n + 1] <= pictures[n] * if n == 0 { 1.05 } else { 1.02 } && pictures[n + 1] > pictures[n] * 0.92, "{form:?}, picture {n}: it gets pale evenly: {} and then {}", pictures[n], pictures[n + 1]);
        }
        assert!((0.2..0.42).contains(&(pictures[90] / before)), "{form:?}: {} of it is left", pictures[90] / before);
        let is = all_of(&m, side);
        // (what was on its way comes to a stop, too)
        let far: Vec<f32> = was.iter().zip(&is).map(|(a, b)| (a.at.0 - b.at.0).hypot(a.at.1 - b.at.1)).collect();
        assert!(far.is_empty() || far.iter().all(|d| *d < 40.) && far.iter().sum::<f32>() / far.len() as f32 > 2., "{form:?}: {far:?}");
        // it stays so, and asks for no more pictures
        assert_eq!(m.moves(), Moves::Still);
        let stays = picture(&m, side);
        (0..60).for_each(|_| m.step(0.7, Stands::Failed, F));
        assert!(picture(&m, side).px[..] == stays.px[..], "{form:?}");
    }
}

/// At the end it is the thing itself, to the pixel as it stands for somebody who did not see it come; and on the way there nothing is there at once and nothing moves by a pixel: the outline goes,
/// and in the same place the tile gets clear, and the phone.
#[test]
fn the_outline_becomes_the_thing_itself() {
    let _look = held();
    for (what, side) in [(What::Phone, 132.), (What::Phone, 190.), (What::Phone, 268.)] {
        let mut m = Dust::at(what, Form::Large, side, 0.88);
        m.becomes(tile());
        let mut film = Vec::new();
        for n in 0..300 {
            m.step(1., Stands::Done, F);
            film.push((m.is_it(), picture(&m, side)));
            if m.moves() == Moves::Still {
                assert!((120..230).contains(&n), "{what:?}: all of it takes two to four seconds: {n} pictures");
                break;
            }
        }
        assert_eq!(m.moves(), Moves::Still);
        let is = on_a_page(side, |cv, mid| stands(cv, what, (mid, mid), side, &tile(), WHITE, 1.));
        assert!(film[film.len() - 1].1.px[..] == is.px[..] && film[film.len() - 2].1.px[..] == is.px[..], "{what:?}: the last pictures of it are the thing as it stands");
        // its shape stands where the outline ran: the middle of the line is its edge
        let n = is.w;
        let edge = |cv: &Canvas, least: u32| (0..n / 2).find(|x| cv.px[n / 2 * n + x] & 0xff > least).unwrap() as i32;
        let line = film.iter().rev().find(|f| f.0.is_none()).unwrap();
        assert!((edge(&line.1, 0x60) - edge(&is, 0x08)).abs() <= 3, "{what:?}: the outline is at {}, the thing at {}", edge(&line.1, 0x60), edge(&is, 0x08));
        // no picture is another one all at once, but where the pen has gone on (seven times)
        let from = film.iter().position(|f| f.0.is_some()).unwrap();
        let steps: Vec<f32> = film[from - 1..].windows(2).map(|p| apart(&p[0].1, &p[1].1)).collect();
        assert!(steps.iter().all(|s| *s < 16.), "{what:?}: {steps:?}");
    }
}

/// Somebody who wants no motion finds it as far as the work is, and the thing itself as soon as that is there; and nothing asks for another picture.
#[test]
fn without_motion_it_stands() {
    let _look = held();
    look::wear(look::settings_from(&[("form", "studio"), ("reduce", "on")]));
    let mut m = Dust::begins(What::Phone, Form::Large, 132.);
    m.step(0.4, Stands::Goes, F);
    let first = picture(&m, 132.);
    assert!(m.moves() == Moves::Still && m.dots.iter().filter(|d| d.sits != NEVER).count() == (0.4f32 * 408.).round() as usize);
    (0..50).for_each(|_| m.step(0.4, Stands::Goes, F));
    assert!(picture(&m, 132.).px[..] == first.px[..]);
    m.step(1., Stands::Done, F);
    m.becomes(tile());
    assert!(m.moves() == Moves::Still && m.whole() && picture(&m, 132.).px[..] == on_a_page(132., |cv, mid| stands(cv, What::Phone, (mid, mid), 132., &tile(), WHITE, 1.)).px[..]);
}

/// A page that shows a build makes one out of the ring that stood there: in the first picture every grain is where it was.
#[test]
fn it_begins_in_the_ring_that_stood_there() {
    let _look = held();
    let mut ring = Ring::settled(ring::TALK_POINTS, Mode::Think, 5.);
    (0..40).for_each(|_| ring.step(F));
    let m = Dust::begins_in(&ring, What::Phone, 190.);
    let was = on_a_page(190., |cv, mid| ring.draw(cv, mid, mid, 190., WHITE));
    let is = picture(&m, 190.);
    assert!(apart(&was, &is) < 2., "{}", apart(&was, &is));
    // and from there on no more of it changes from picture to picture than while it thought
    let (mut m, mut last) = (m, is);
    ring.step(F);
    let next = on_a_page(190., |cv, mid| ring.draw(cv, mid, mid, 190., WHITE));
    let thinks = apart(&was, &next);
    for n in 0..60 {
        m.step(0.1, Stands::Goes, F);
        let is = picture(&m, 190.);
        assert!(apart(&last, &is) < thinks * 1.25, "picture {n}: {}, and {thinks} before", apart(&last, &is));
        last = is;
    }
}

/// The small one is her ring itself: it goes over into what it will be, softly, and closes to a line along that, as a clock does; whoever keeps none of it draws the same.
#[test]
fn a_small_one_goes_over_into_the_outline_and_closes() {
    let _look = held();
    for what in ALL {
        let outline = what.outline();
        let high = small::high(what, 22.);
        let line = |cv: &Canvas| {
            let mid = cv.w as f32 / 2.;
            (0..100).filter(|i| { let p = outline.at((*i as f32 + 0.5) / 100.); cv.get((mid + p.x * high * SCALE) as i32, (mid + p.y * high * SCALE) as i32) & 0xff > 190 }).collect::<Vec<usize>>()
        };
        for k in 0..=10 {
            let share = k as f32 / 10.;
            let kept = on_a_page(22., |cv, mid| small(cv, (mid, mid), 22., what, share, 0., WHITE));
            for cv in [picture(&Dust::at(what, Form::Small, 22., share), 22.), kept] {
                // (how far it is a line without a gap, from the middle of its top on)
                let is = line(&cv);
                let closed = (0..100).take_while(|i| is.contains(i) || is.contains(&(i + 1))).count();
                assert!(closed + 5 >= 10 * k && closed <= 10 * k + if k == 9 { 10 } else { 8 }, "{what:?} at {share}: {closed} of a hundred");
            }
        }
        // from the circle to the outline: no picture is another one all at once
        let mut m = Dust::begins(what, Form::Small, 22.);
        let mut film = Vec::new();
        for n in 0..70 {
            m.step(0.1, Stands::Goes, F);
            if n > 26 {
                film.push(picture(&m, 22.));
            }
        }
        assert!(film.windows(2).all(|p| apart(&p[0], &p[1]) < 14.), "{what:?}: {:?}", film.windows(2).map(|p| apart(&p[0], &p[1])).collect::<Vec<_>>());
        assert!(m.over.value > 0.99);
    }
}

/// Closed, a light runs round it once, and behind that it is as dark as ink; then it asks for no more pictures.
#[test]
fn a_small_one_that_is_done_closes_and_a_light_runs_round_it_once() {
    let _look = held();
    let mut m = Dust::at(What::Phone, Form::Small, 28., 0.85);
    let light = |m: &Dust| picture(m, 28.).px.iter().map(|p| p & 0xff).sum::<u32>() as f32;
    let mut film = Vec::new();
    while m.moves() != Moves::Still && film.len() < 200 {
        m.step(1., Stands::Done, F);
        film.push(light(&m));
    }
    assert!((60..130).contains(&film.len()), "{} pictures", film.len());
    assert!(film.windows(2).all(|w| (w[1] - w[0]).abs() < film[0] * 0.05), "evenly: {film:?}");
    assert!(film[film.len() - 1] > film[0] * 1.15 && m.whole() && m.is_it().is_some());
}

/// On the spring it sets off softly from where it stands, is on its way at once where it begins, is never over the work, and arrives.
#[test]
fn it_goes_after_the_work_on_a_spring() {
    let mut g = Growing::begins();
    let mut way = vec![g.is()];
    let mut share = 0.07;
    for n in 0..1200 {
        // (the work goes on a step now and then)
        share = match n { 0..=199 => 0.07, 200..=399 => 0.3, 400..=599 => 0.62, 600..=649 => 0.4, _ => 1.0 };
        g.step(share, F);
        assert!(g.is() <= if n < 650 { 0.62 } else { 1.0 } && g.is() >= *way.last().unwrap(), "{n}: {} after {:?}", g.is(), way.last());
        way.push(g.is());
    }
    assert!(way[6] > 0.01 && g.is() == share, "{} {}", way[6], g.is());
    let speed: Vec<f32> = way.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(speed.windows(2).skip(1).all(|s| (s[1] - s[0]).abs() < 0.0008), "no picture in which it suddenly goes faster");
    assert!(speed.iter().all(|s| *s < 0.0085), "and never in a rush: {:?}", speed.iter().cloned().fold(0.0, f32::max));
    let mut late = Growing::at(0.2);
    late.step(0.8, 60.0);
    assert!(late.is() > 0.79, "looked at again after a while it has gone on");
}

/// `MADE_FILM=dir cargo test -p violet made::tests::films`: how it looks, for the eye. In each file many pictures beside each other, white on black and black on white.
#[test]
fn films() {
    let Ok(dir) = std::env::var("MADE_FILM") else { return };
    let _look = held();
    let save = |name: &str, side: f32, columns: usize, all: &[Dust]| {
        for (ground, ink, end) in [(BLACK, WHITE, ""), (0xffff_ffff, 0xff1c_1c1c, "-light")] {
            let cell = side + 18.;
            let mut cv = Canvas::new((cell * SCALE) as usize * columns, (cell * SCALE) as usize * all.len().div_ceil(columns));
            cv.px.fill(ground);
            for (n, m) in all.iter().enumerate() {
                let mut m = m.clone();
                if let Some(thing) = &mut m.becomes {
                    thing.fill = if ground == BLACK { 0xff17_1717 } else { 0xfff0_f0f0 };
                }
                m.draw(&mut cv, ((n % columns) as f32 + 0.5) * cell, ((n / columns) as f32 + 0.5) * cell, side, ink);
            }
            let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/made-{name}-{side}{end}.ppm"), out).unwrap();
        }
    };
    let sides = std::env::var("MADE_SIDES").map_or(vec![132., 28., 22.], |s| s.split(',').map(|v| v.parse().unwrap()).collect::<Vec<f32>>());
    for side in sides {
        let form = if side > 60. { Form::Large } else { Form::Small };
        // as far as this, for each thing
        let mut far = Vec::new();
        for what in ALL {
            let mut m = Dust::begins(what, form, side);
            let mut share = 0.;
            for to in [0.0, 0.05, 0.12, 0.2, 0.35, 0.5, 0.65, 0.8, 0.9] {
                if to == 0. { (0..40).for_each(|_| m.step(0., Stands::Waits, F)) } else { on(&mut m, &mut share, to, 14., 2.5) }
                far.push(m.clone());
            }
        }
        save("far", side, 9, &far);
        // how it begins, every fifth picture
        let mut m = Dust::begins(What::Phone, form, side);
        let mut share = 0.;
        let film: Vec<Dust> = (0..24).map(|_| { (0..5).for_each(|_| { share += 0.0006; m.step(share, Stands::Goes, F) }); m.clone() }).collect();
        save("begins", side, 8, &film);
        // single dots on their way, every third picture
        let mut m = Dust::begins(What::Phone, form, side);
        let mut share = 0.;
        on(&mut m, &mut share, 0.4, 14., 2.5);
        let film: Vec<Dust> = (0..24).map(|_| { (0..3).for_each(|_| m.step(0.43, Stands::Goes, F)); m.clone() }).collect();
        save("flies", side, 8, &film);
        for what in [What::Phone, What::Copy] {
            // the end, every fifth picture
            let mut m = Dust::begins(what, form, side);
            let mut share = 0.;
            on(&mut m, &mut share, 0.84, 14., 1.);
            m.becomes(Thing { fill: 0xff17_1717, sign: "letter/T".into() });
            let mut film = vec![m.clone()];
            for n in 1..200 {
                m.step(1., Stands::Done, F);
                if n % 5 == 0 {
                    film.push(m.clone());
                }
            }
            save(&format!("ends-{what:?}").to_lowercase(), side, 10, &film);
        }
        // one that waits, every eighth; and one that fails, every fifth
        for (stands, by) in [(Stands::Waits, 10), (Stands::Failed, 5)] {
            let mut m = Dust::begins(What::Phone, form, side);
            let mut share = 0.;
            on(&mut m, &mut share, 0.6, 14., 0.3);
            let film: Vec<Dust> = (0..24).map(|_| { (0..by).for_each(|_| m.step(0.6, stands, F)); m.clone() }).collect();
            save(&format!("{stands:?}").to_lowercase(), side, 8, &film);
        }
    }
}
