use super::*;
use crate::faceplate::look;

const F: f32 = 1. / 60.;
const WHITE: Color = 0xffff_ffff;
fn held() -> impl Drop {
    let held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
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

/// An app grows as the flower, large and small; a phone and what is fetched are her dots as before.
#[test]
fn an_app_is_the_flower() {
    let _look = held();
    for form in [Form::Large, Form::Small] {
        assert!(matches!(Made::begins(What::App, form, 100.).0, Is::Plant(_)) && matches!(Made::begins(What::Phone, form, 100.).0, Is::Dust(_)));
    }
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

/// Waiting it is paler and calm, and comes back; failed it hangs its head once, and stays so.
#[test]
fn it_waits_and_it_fails() {
    let _look = held();
    let mut m = Made::at(What::App, Form::Large, 190., 0.6);
    let run = |m: &mut Made, s: Stands, n: usize| (0..n).for_each(|_| m.step(0.6, s, F));
    run(&mut m, Stands::Goes, 60);
    let full = sum(&picture(&m, 190.));
    run(&mut m, Stands::Waits, 200);
    assert!((sum(&picture(&m, 190.)) as f32 / full as f32 - WAITING).abs() < 0.03 && m.moves() == Moves::Lives);
    run(&mut m, Stands::Goes, 200);
    assert!((sum(&picture(&m, 190.)) as f32 / full as f32 - 1.).abs() < 0.03);
    run(&mut m, Stands::Failed, 400);
    assert!(m.moves() == Moves::Still && m.far() < 1.);
    let was = picture(&m, 190.);
    run(&mut m, Stands::Failed, 60);
    assert!(was.px[..] == picture(&m, 190.).px[..] && ((sum(&was) as f32 / full as f32) - PALE).abs() < 0.04);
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
}
