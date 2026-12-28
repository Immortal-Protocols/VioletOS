use super::*;
use crate::faceplate::look;

const F: f32 = 1. / 60.;
const WHITE: Color = 0xffff_ffff;
fn wears(work: &str) {
    look::wear(look::settings_from(&[("form", "studio"), ("work", work)]));
}
fn held() -> impl Drop {
    let held = look::hold_worn();
    wears("flower");
    held
}
fn picture(m: &Made, side: f32) -> Canvas {
    let n = (side * SCALE) as usize + 80;
    let mut cv = Canvas::new(n, n);
    cv.px.fill(0xff00_0000);
    m.draw(&mut cv, n as f32 / 2. / SCALE, n as f32 / 2. / SCALE, side, WHITE);
    cv
}
fn sum(cv: &Canvas) -> u64 {
    cv.px.iter().map(|c| u64::from(c & 255)).sum()
}
fn thing() -> Thing {
    Thing { fill: 0xff2b_2b2b, sign: "letter/T".into() }
}

/// Put on, an app grows as the flower or opens as the blossom, large and small; a phone and what is fetched are her dots as before. Another one put on while an app is made goes on as that, as far as it was.
#[test]
fn an_app_is_the_flower_for_whoever_put_it_on() {
    let _look = held();
    for (work, film) in [("flower", Film::Seed), ("blossom", Film::Day)] {
        wears(work);
        for form in [Form::Large, Form::Small] {
            assert!(matches!(&Made::begins(What::App, form, 100.).0, Is::Plant(p) if p.film == film) && matches!(Made::begins(What::Phone, form, 100.).0, Is::Dust(_)));
        }
    }
    let mut m = Made::at(What::App, Form::Small, 28., 0.4);
    wears("flower");
    m.step(0.4, Stands::Goes, F);
    assert!(matches!(&m.0, Is::Plant(p) if p.film == Film::Seed) && m.far() == 0.4);
    wears("ring");
    m.step(0.4, Stands::Goes, F);
    assert!(matches!(&m.0, Is::Closes(_)) && m.far() == 0.4);
}

/// The day's film goes as far as the work is and no further: at half of it it is half way to its bloom. There it stands, and lives: it sways and breathes a little, and nothing of it jumps. What is done stands in bloom.
#[test]
fn the_blossom_is_as_far_as_the_work_and_breathes_there() {
    let _look = held();
    wears("blossom");
    for far in [0.5, 1.] {
        let mut m = Made::at(What::App, Form::Large, 100., far);
        let Is::Plant(p) = &m.0 else { panic!() };
        assert!((p.at() - film().bloom() * far).abs() < 0.001);
        let (first, mut was, mut most) = (picture(&m, 100.), picture(&m, 100.), 0f32);
        let light = sum(&first) as f32;
        for i in 0..400 {
            m.step(far, Stands::Goes, 0.04);
            let is = picture(&m, 100.);
            let other = |a: &Canvas| a.px.iter().zip(is.px.iter()).map(|(a, b)| u64::from((a & 255).abs_diff(b & 255))).sum::<u64>() as f32 / light;
            assert!(other(&was) < 0.12, "{far} {i}: {} at once", other(&was));
            most = most.max(other(&first));
            was = is;
        }
        assert!(m.moves() == Moves::Lives && m.far() == far && most > 0.05, "{far}: {most}");
    }
}

/// The seed acts: whatever the work does, it plays at its own pace, from one of its rests to the next, twelve drawings a second and none left out; it is never further than the work lets it, and has something to do while it waits. It opens only
/// when the work is done.
#[test]
fn the_seed_plays_at_its_own_pace_to_where_the_work_is() {
    let _look = held();
    // (whoever comes for it does so for each drawing, a few milliseconds early or late)
    let mut m = Made::begins(What::App, Form::Large, 190.);
    let (mut t, mut n, mut seen) = (0f32, 0, Vec::<i32>::new());
    let f = |m: &Made| if let Is::Plant(p) = &m.0 { (p.plays.f, p.plays.does) } else { panic!() };
    while t < 60. {
        let every = m.moves().every().expect("it goes on") as f32 / 1000.;
        assert!(t < 1.5 || m.moves() == Moves::Drawn, "{t}: {:?}", m.moves());
        n += 1;
        let dt = every + [0.0003, 0.004, -0.003, 0.001][n % 4];
        t += dt;
        m.step(t / 80., Stands::Goes, dt);
        let to = RESTS.iter().rev().find(|r| m.far() >= r.0).unwrap().1.max(LOOKED);
        assert!(f(&m).0 <= to && f(&m).0 < OPEN, "{t}: {} at {}", f(&m).0, m.far());
        seen.push(f(&m).0 as i32);
    }
    // each drawing between two of its rests is seen, once
    for rest in RESTS[1..4].windows(2) {
        let from = seen.iter().rposition(|f| *f == rest[0].1 as i32).unwrap();
        assert_eq!(seen[from..from + (rest[1].1 - rest[0].1) as usize + 1], (rest[0].1 as i32..=rest[1].1 as i32).collect::<Vec<_>>());
    }
    assert!(seen.iter().filter(|f| **f == 14).count() >= 2, "it looks round more than once");
    // and while it rests it sways a little, comes back, and rests again
    let does: Vec<f32> = (0..90).map(|_| { m.step(0.75, Stands::Goes, 1. / 12.); f(&m).1 }).collect();
    assert!(does.iter().any(|d| *d == 0.) && does.iter().any(|d| *d > 15.));
    // the work is done: it bursts open, whole after less than two seconds, and stays in bloom
    let mut left = 0.;
    while !m.whole() {
        m.step(1., Stands::Done, 1. / 12.);
        left += 1. / 12.;
        assert!(left < 2.6, "{left}: {:?}", f(&m));
    }
    assert!(f(&m).0 >= OPEN);
}

/// Built, the one at the edge is open after less than two seconds, wherever its film was; and there it stays.
#[test]
fn the_one_that_goes_round_ends_in_its_bloom() {
    let _look = held();
    for from in [0, 5, 9, 15, 23, 30, 46, 52, 60, 77, 80, 90, 99] {
        let mut b = Blooms::default();
        (0..from * 5).for_each(|_| b.step(None, false, F));
        assert_eq!((b.at().0 * DRAWN + 1e-3) as i32, from);
        let n = (0..600).take_while(|_| { b.step(None, true, F); !b.whole() }).count();
        assert!(n < 116, "from {from}: {n} pictures");
        for _ in 0..200 {
            b.step(None, true, F);
            assert!(b.whole(), "from {from}: {:?}", b.at());
        }
    }
}

/// Whoever wants less movement has one that stands still, as far as the work is; and where nobody says how far, in bloom.
#[test]
fn with_less_movement_it_stands_still() {
    let _look = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio"), ("work", "flower"), ("reduce", "on")]));
    let mut m = Made::begins(What::App, Form::Large, 100.);
    m.step(0.5, Stands::Goes, F);
    let was = picture(&m, 100.);
    (0..90).for_each(|_| m.step(0.5, Stands::Goes, F));
    assert!(m.moves() == Moves::Still && m.far() == 0.5 && picture(&m, 100.).px[..] == was.px[..] && sum(&was) > 0);
    let mut b = Blooms::default();
    b.step(None, false, F);
    assert_eq!((b.at(), b.whole()), ((SWAYS.1 / DRAWN, 1.), true));
    let small_at = |now: f64| { let mut cv = Canvas::new(80, 80); cv.px.fill(0xff00_0000); small(&mut cv, (20., 20.), 24., What::App, 0.7, now, WHITE); cv };
    assert!(small_at(3.).px[..] == small_at(4.4).px[..]);
}

/// It goes after the work and never back, is whole only when that is done, stands so for a moment, and then is the app.
#[test]
fn it_is_whole_when_the_work_is_done_and_becomes_the_app() {
    let _look = held();
    let mut m = Made::begins(What::App, Form::Large, 190.);
    let (mut far, mut t) = (0., 0.);
    while t < 30. {
        m.step((t / 30.) * 0.9, Stands::Goes, F);
        assert!(m.far() >= far && !m.whole());
        (far, t) = (m.far(), t + F);
    }
    assert!(far > 0.8, "{far}");
    m.becomes(thing());
    let mut left = 0.;
    while !m.whole() {
        m.step(1., Stands::Done, F);
        left += F;
        assert!(left < 3., "it takes for ever: {}", m.far());
    }
    let (mut stood, mut all) = (0., 0.);
    while m.moves() != Moves::Still {
        m.step(1., Stands::Done, F);
        stood += if m.is_it().is_none() { F } else { 0. };
        all += F;
        assert!(all < 5.);
    }
    assert!((stood - STANDS_WHOLE).abs() < 0.05, "{stood}");
    let mut cv = Canvas::new(460, 460);
    cv.px.fill(0xff00_0000);
    stands(&mut cv, What::App, (115., 115.), 190., &thing(), WHITE, 1.);
    assert!(cv.px[..] == picture(&m, 190.).px[..], "in the end it is the app's tile and nothing else");
}

/// One whose work ends early does not wait for its spring; one that nobody saw stands as it is by now.
#[test]
fn it_never_dawdles() {
    let _look = held();
    let mut m = Made::at(What::App, Form::Small, 28., 0.2);
    let n = (0..600).take_while(|_| { m.step(1., Stands::Done, F); !m.whole() }).count();
    assert!((60..240).contains(&n), "{n}");
    let mut m = Made::at(What::App, Form::Large, 190., 0.2);
    m.becomes(thing());
    m.step(0.7, Stands::Goes, 40.);
    assert_eq!(m.far(), 0.7);
    m.step(1., Stands::Done, 40.);
    assert!(m.whole() && m.moves() == Moves::Still && m.is_it().is_some());
}

/// Waiting it is paler and calm, and comes back; failed it gets paler still, and stands.
#[test]
fn it_waits_and_it_fails() {
    let _look = held();
    let mut m = Made::at(What::App, Form::Large, 190., 0.6);
    let run = |m: &mut Made, s: Stands, n: usize| (0..n).for_each(|_| m.step(0.6, s, F));
    run(&mut m, Stands::Goes, 60);
    let full = sum(&picture(&m, 190.));
    run(&mut m, Stands::Waits, 200);
    assert!((sum(&picture(&m, 190.)) as f32 / full as f32 - WAITING).abs() < 0.03 && m.moves() == Moves::Drawn);
    run(&mut m, Stands::Goes, 200);
    assert!((sum(&picture(&m, 190.)) as f32 / full as f32 - 1.).abs() < 0.03);
    run(&mut m, Stands::Failed, 400);
    assert!(m.moves() == Moves::Still && m.far() < 1.);
    let was = picture(&m, 190.);
    run(&mut m, Stands::Failed, 60);
    assert!(was.px[..] == picture(&m, 190.).px[..] && ((sum(&was) as f32 / full as f32) - PALE).abs() < 0.04);
}

/// Told to wait, or that it came to nothing, in the middle of a jump or of a look round, the seed comes down first and then stands.
#[test]
fn nobody_is_left_in_the_middle_of_a_jump() {
    let _look = held();
    for stands in [Stands::Waits, Stands::Failed] {
        for far in [0.1, 0.3, 0.5, 0.8] {
            for n in [3, 9, 14, 20] {
                let mut m = Made::at(What::App, Form::Large, 100., 0.);
                (0..n * 5).for_each(|_| m.step(0., Stands::Goes, F));
                (0..n * 5).for_each(|_| m.step(far, Stands::Goes, F));
                (0..240).for_each(|_| m.step(far, stands, F));
                let Is::Plant(p) = &m.0 else { panic!() };
                assert!(RESTS.iter().any(|r| r.1 == p.plays.f) && p.plays.does == 0., "{stands:?} {far} {n}: {:?}", p.plays);
                assert!(m.moves() == if stands == Stands::Waits { Moves::Drawn } else { Moves::Still });
            }
        }
    }
}

/// Her ring falls into the place it comes up from: no picture is empty, and nothing is left of it.
#[test]
fn it_comes_up_where_her_ring_fell_in() {
    let _look = held();
    let ring = Ring::settled(ring::TALK_POINTS, Mode::Idle, 3.);
    let mut m = Made::begins_in(&ring, What::App, 190.);
    for i in 0..60 {
        m.step(0.1, Stands::Goes, F);
        assert!(sum(&picture(&m, 190.)) > 400, "{i}");
    }
    let Is::Plant(p) = &m.0 else { panic!() };
    assert!(p.from.is_none() && p.far.is() > 0.);
    // (and a blossom's bud is there as the last of it has gone)
    wears("blossom");
    let mut m = Made::begins_in(&ring, What::App, 190.);
    for i in 0..60 {
        m.step(0.1, Stands::Goes, F);
        assert!(sum(&picture(&m, 190.)) > 400, "{i}");
    }
}

/// MADE_SHOTS=folder: pictures of it, large and small, to look at.
#[test]
fn films_of_the_flower() {
    let Ok(dir) = std::env::var("MADE_SHOTS") else { return };
    let _look = held();
    let mut cv = Canvas::new(2000, 1300);
    cv.px.fill(0xffff_ffff);
    let put = |cv: &mut Canvas, m: &Made, x: f32, y: f32, side: f32, ink| m.draw(cv, x, y, side, ink);
    let ring = Ring::settled(ring::TALK_POINTS, Mode::Idle, 3.);
    let mut m = Made::begins_in(&ring, What::App, 190.);
    for i in 0..5 {
        put(&mut cv, &m, 100. + i as f32 * 200., 110., 190., 0xff00_0000);
        (0..10).for_each(|_| m.step(0.15, Stands::Goes, F));
    }
    for (i, far) in [0.3, 0.55, 0.8].into_iter().enumerate() {
        let mut m = Made::at(What::App, Form::Large, 190., far);
        (0..90).for_each(|_| m.step(far, if i == 1 { Stands::Waits } else { Stands::Goes }, F));
        put(&mut cv, &m, 100. + i as f32 * 200., 320., 190., 0xff00_0000);
    }
    let mut m = Made::at(What::App, Form::Large, 190., 0.8);
    (0..300).for_each(|_| m.step(0.8, Stands::Failed, F));
    put(&mut cv, &m, 700., 320., 190., 0xff00_0000);
    let mut m = Made::at(What::App, Form::Large, 190., 1.);
    m.becomes(Thing { fill: 0xfff1_f1f1, sign: "letter/T".into() });
    (0..60).for_each(|_| m.step(1., Stands::Done, F));
    put(&mut cv, &m, 900., 320., 190., 0xff00_0000);
    cv.fill(crate::Rect::new(0, 860, 2000, 1300), 0xff00_0000);
    for (row, side) in [22., 28., 40.].into_iter().enumerate() {
        for i in 0..14 {
            let far = (i + 1) as f32 / 14.;
            small(&mut cv, (40. + i as f32 * 60., 460. + row as f32 * 60.), side, What::App, far, i as f64, WHITE);
        }
    }
    let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
    out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(format!("{dir}/flower.ppm"), out).unwrap();
    // a whole build of eleven seconds, drawing by drawing, from her ring to the app
    let mut cv = Canvas::new(16 * 140, 11 * 150);
    cv.px.fill(0xffff_ffff);
    let mut m = Made::begins_in(&ring, What::App, 60.);
    m.becomes(Thing { fill: 0xffe4_e4e4, sign: "letter/T".into() });
    for i in 0..16 * 11 {
        put(&mut cv, &m, 35. + (i % 16) as f32 * 70., 37. + (i / 16) as f32 * 75., 66., 0xff00_0000);
        let t = i as f32 / 12.;
        (0..5).for_each(|_| m.step((t / 11.).min(0.97), if t < 11. { Stands::Goes } else { Stands::Done }, F));
    }
    let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
    out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(format!("{dir}/flower-build.ppm"), out).unwrap();
}
