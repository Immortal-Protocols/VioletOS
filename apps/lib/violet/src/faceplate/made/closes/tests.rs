use super::*;
use crate::faceplate::look;

const F: f32 = 1. / 60.;
const WHITE: Color = 0xffff_ffff;
const ALL: [Stands; 4] = [Stands::Goes, Stands::Waits, Stands::Failed, Stands::Done];
fn wear(work: &str) {
    look::wear(look::settings_from(&[("form", "studio"), ("work", work)]));
}
fn page(side: f32, draw: impl FnOnce(&mut Canvas, f32)) -> Canvas {
    let n = (side * 1.3 * SCALE) as usize + 8;
    let mut cv = Canvas::new(n, n);
    cv.px.fill(0xff00_0000);
    draw(&mut cv, n as f32 / 2. / SCALE);
    cv
}
/// It is a ring and nothing else: something in each of twelve directions as far out as her ring's line is, nothing in the middle, and nothing far outside. `r`: that line (points).
fn is_a_ring(cv: &Canvas, r: f32) -> bool {
    let (mid, mut on, mut off) = (cv.w as f32 / 2., [false; 12], 0);
    for y in 0..cv.h {
        for x in 0..cv.w {
            let (dx, dy) = (x as f32 + 0.5 - mid, y as f32 + 0.5 - mid);
            if cv.px[y * cv.w + x] & 255 > 12 {
                let far = dx.hypot(dy) / SCALE / r;
                if (0.60..1.52).contains(&far) { on[((dy.atan2(dx) / TAU).rem_euclid(1.) * 12.) as usize % 12] = true } else { off += 1 }
            }
        }
    }
    on.iter().all(|o| *o) && off == 0
}

/// (28 December, the owner: "I don't want the flower as the base … our well designed, not wobbly ring for all the screens where you used the flower".) Whichever way somebody shows an app that is made, as large as it is anywhere,
/// however far it is and however the work stands: it is her ring. And it is the flower in every one of them once that is put on, so this finds it where it is.
#[test]
fn an_app_that_is_made_is_her_ring_wherever_it_is_shown() {
    let _held = look::hold_worn();
    let ring = Ring::settled(ring::TALK_POINTS, Mode::Think, 3.);
    for work in ["ring", "flower"] {
        wear(work);
        let round = |cv: &Canvas, r: f32, what: &str| assert_eq!(is_a_ring(cv, r), work == "ring", "{work}: {what}");
        // on its own page, in a talk, in a tile and a row of Home
        for (form, side) in [(Form::Large, 268.), (Form::Large, 220.), (Form::Large, 172.), (Form::Small, 44.), (Form::Small, 28.), (Form::Small, 22.)] {
            let r = side * 0.33 * if form == Form::Small { AS_A_SIGN } else { 1. };
            for share in [0.35, 0.7, 0.97] {
                for stands in ALL {
                    let mut begun = Made::begins(What::App, form, side);
                    let mut all = vec![("it stood there", Made::at(What::App, form, side, share))];
                    if form == Form::Large {
                        let mut out = Made::begins_in(&ring, What::App, side);
                        (0..400).for_each(|_| out.step(share, Stands::Goes, F));
                        all.push(("out of the ring that thought", out));
                    }
                    (0..400).for_each(|_| begun.step(share, Stands::Goes, F));
                    all.push(("it began", begun));
                    for (how, mut m) in all {
                        for _ in 0..12 {
                            (0..7).for_each(|_| m.step(share, stands, F));
                            round(&page(side, |cv, mid| m.draw(cv, mid, mid, side, WHITE)), r, &format!("{how}, {form:?} {side} {share} {stands:?}"));
                        }
                    }
                }
            }
        }
        // and for whoever keeps nothing of it: My Violet, the top edge
        for side in [22., 24., 28., 40.] {
            for (n, share) in [0.3, 0.6, 0.97, 1.].into_iter().enumerate() {
                let cv = page(side, |cv, mid| small(cv, (mid, mid), side, What::App, share, 8. + n as f64 * 0.7, WHITE));
                round(&cv, side * AS_A_SIGN * 0.33, &format!("small {side} {share}"));
            }
        }
    }
}

/// It goes after the work and never back; done, it closes, the light goes round, and it is the app.
#[test]
fn it_closes_with_the_work_and_becomes_the_app() {
    let _held = look::hold_worn();
    wear("ring");
    let thing = Thing { fill: 0xff2b_2b2b, sign: "letter/T".into() };
    let mut m = Made::begins(What::App, Form::Large, 190.);
    let (mut far, mut t) = (0., 0.);
    while t < 20. {
        m.step((t / 20.) * 0.9, Stands::Goes, F);
        assert!(m.far() >= far && m.far() - far < 0.02 && !m.whole());
        (far, t) = (m.far(), t + F);
    }
    m.becomes(thing.clone());
    let mut n = 0;
    while m.moves() != Moves::Still {
        m.step(1., Stands::Done, F);
        n += 1;
        assert!(n < 300, "it takes for ever: {}", m.far());
    }
    let page = |draw: &dyn Fn(&mut Canvas)| { let mut cv = Canvas::new(460, 460); cv.px.fill(0xff00_0000); draw(&mut cv); cv };
    assert!(page(&|cv| super::super::stands(cv, What::App, (115., 115.), 190., &thing, WHITE, 1.)).px[..] == page(&|cv| m.draw(cv, 115., 115., 190., WHITE)).px[..], "in the end it is the app's tile and nothing else");
}

/// Out of the ring that thought it goes on as that one: no dot of it is elsewhere in the first picture.
#[test]
fn it_goes_on_from_the_ring_that_stood_there() {
    let _held = look::hold_worn();
    wear("ring");
    let ring = Ring::settled(ring::TALK_POINTS, Mode::Think, 3.);
    let was = page(220., |cv, mid| ring.draw(cv, mid, mid, 220., WHITE));
    let mut m = Made::begins_in(&ring, What::App, 220.);
    let first = page(220., |cv, mid| m.draw(cv, mid, mid, 220., WHITE));
    assert!(was.px[..] == first.px[..]);
    let sum = |cv: &Canvas| cv.px.iter().map(|c| (c & 255) as f32).sum::<f32>();
    let mut last = sum(&first);
    for i in 0..60 {
        m.step(0.1, Stands::Goes, F);
        let now = sum(&page(220., |cv, mid| m.draw(cv, mid, mid, 220., WHITE)));
        assert!((now - last).abs() < last * 0.12, "{i}: {last} and then {now}");
        last = now;
    }
}

/// The flower is put on, or taken off, while something is made: it goes on as that, as far as it was.
#[test]
fn another_sign_is_worn_at_once() {
    let _held = look::hold_worn();
    wear("ring");
    let mut m = Made::at(What::App, Form::Small, 28., 0.6);
    for work in ["flower", "ring"] {
        wear(work);
        m.step(0.6, Stands::Goes, F);
        assert_eq!((is_a_ring(&page(28., |cv, mid| m.draw(cv, mid, mid, 28., WHITE)), 28. * AS_A_SIGN * 0.33), m.far()), (work == "ring", 0.6));
    }
}
