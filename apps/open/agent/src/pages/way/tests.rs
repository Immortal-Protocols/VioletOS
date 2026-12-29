use super::super::tests::{picture, with_mac, Hand};
use super::*;

/// A phone with a talk in it, at rest.
fn phone() -> Hand {
    let (mut h, ..) = with_mac();
    h.a.say_line(true, "Why is my battery low?".into());
    h.a.say_line(false, "Maps was open for two hours with the screen on. That took 38 of the 60 per cent you used today.".into());
    h.look();
    h
}
fn touches(h: &mut Hand, hit: &Hit) {
    h.down_on(hit);
    h.lift();
}
fn frame(h: &mut Hand) -> Option<f32> {
    h.now += Duration::from_micros(16_667);
    draw(&h.a, &mut h.cv, &h.f, h.now);
    h.a.composer.view.way.borrow().as_ref().map(|w| w.x.value)
}
/// The picture is the one page with its left edge at `x`, over the other: nothing of it is anything else.
fn lies_so(h: &Hand, over: &Canvas, under: &Canvas, x: f32, what: &str) {
    let mut both = Canvas::new(violet::W, violet::H);
    fp::back::lay(&mut both.px, &over.px, &under.px, x);
    let off = both.px.iter().zip(h.cv.px.iter()).filter(|(a, b)| a != b).count();
    assert_eq!(off, 0, "{what}: at {x}");
}
fn copy(cv: &Canvas) -> Canvas {
    let mut c = Canvas::new(violet::W, violet::H);
    c.copy_rows(cv, 0, violet::H as i32);
    c
}

/// (28 December.) The chats come from the right over the talk, and go back there by their key: one page over the other in every picture, neither ever pale, no picture with nothing on it; and the page one
/// comes to is the one that lay there. As every page she opens.
#[test]
fn a_page_comes_from_the_right_and_goes_back_there() {
    let _look = studio();
    for (name, hit, there) in [("chats", Hit::Chats, Scene::Chats), ("mac", Hit::Mac, Scene::Mac)] {
        let mut h = phone();
        if !h.there(&hit) {
            // (it has its key on the empty page)
            h.a.lines.clear();
            h.look();
        }
        for (hit, comes, scene_is) in [(hit, true, there), (Hit::Back, false, scene(&h.a))] {
            touches(&mut h, &hit);
            let (mut at, mut last) = (Vec::new(), None);
            for n in 0..60 {
                let x = frame(&mut h);
                picture(&h.cv, &format!("film-over-{name}-{}-{n:03}", if comes { "in" } else { "out" }));
                assert_eq!(scene(&h.a), scene_is);
                let Some(x) = x else { break };
                let two = h.a.composer.view.two.borrow();
                let two = two.as_ref().unwrap();
                lies_so(&h, &two.over, &two.under, x, &format!("picture {n}"));
                let of = |c: &Canvas| c.px.iter().filter(|p| **p & 255 > 100).count();
                assert!(of(&two.over).min(of(&two.under)) > 1000, "{name}: both are pages");
                last = Some(copy(if comes { &two.over } else { &two.under }));
                at.push(x);
            }
            assert!((9..40).contains(&at.len()), "{} pictures", at.len());
            assert!(at.windows(2).all(|w| if comes { w[1] <= w[0] } else { w[1] >= w[0] }), "it goes one way: {at:?}");
            assert!(at[1] != at[0], "and from the first picture on: {at:?}");
            // (only her ring goes on by itself)
            let lives: Vec<Rect> = h.a.composer.view.live.borrow().iter().map(|l| l.at).collect();
            let off = last.unwrap().px.iter().zip(h.cv.px.iter()).enumerate().filter(|(i, (a, b))| a != b && !lives.iter().any(|r| r.contains(*i as i32 % 720, *i as i32 / 720))).count();
            assert_eq!(off, 0, "it is the page that came");
            // (nor does her ring go and come once more as the page stands: in the emulator it did)
            let light = |h: &Hand, r: &Rect| (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| i64::from(h.cv.get(x, y) & 0xff)).sum::<i64>();
            let mut seen = vec![lives.iter().map(|r| light(&h, r)).sum::<i64>()];
            for _ in 0..24 {
                frame(&mut h);
                seen.push(lives.iter().map(|r| light(&h, r)).sum());
            }
            assert!(seen.iter().all(|s| s * 4 >= seen[24] * 3), "{name}: {seen:?}");
        }
    }
}

/// Its key is touched while it still comes: it turns round where it is, with the speed it has. And a finger at its edge has it, puts it back or takes it along.
#[test]
fn it_can_be_turned_round() {
    let _look = studio();
    let mut h = phone();
    touches(&mut h, &Hit::Chats);
    let mut at = Vec::new();
    while at.last().is_none_or(|x| *x > 60.) {
        at.push(frame(&mut h).unwrap());
    }
    touches(&mut h, &Hit::Back);
    assert_eq!(scene(&h.a), Scene::Talk);
    let from = *at.last().unwrap();
    let mut back = Vec::new();
    while let Some(x) = frame(&mut h) {
        back.push(x);
        assert!(back.len() < 60);
    }
    assert!((back[0] - from).abs() < 30. && *back.last().unwrap() > 600., "from {from}: {back:?}");
    // (a finger that is there before the page is means what was there)
    for goes in [false, true] {
        let mut h = phone();
        touches(&mut h, &Hit::Chats);
        let mut x = 720.;
        while x > 300. {
            x = frame(&mut h).unwrap();
        }
        h.t_us += 400_000;
        let (from, y) = (x / fp::SCALE + 6., 400.);
        h.a.touch_down(fp::px(from), fp::px(y), h.t_us, &h.f);
        assert!(h.a.composer.view.pulled() && !h.a.composer.view.on_its_way(), "it has it");
        for n in 1..=12 {
            h.t_us += 16_000;
            h.a.touch_move(fp::px(from + if goes { 14. } else { -7. } * n as f32), fp::px(y), h.t_us);
            h.now += Duration::from_millis(16);
            draw(&h.a, &mut h.cv, &h.f, h.now);
        }
        h.t_us += 4_000;
        assert!(h.a.touch_up(h.t_us));
        for _ in 0..100 {
            h.now = Instant::now().max(h.now) + Duration::from_millis(16);
            h.a.step_pages_at(h.now);
            draw(&h.a, &mut h.cv, &h.f, h.now);
        }
        assert_eq!(scene(&h.a), if goes { Scene::Talk } else { Scene::Chats });
        assert!(!h.a.composer.view.pulled());
    }
}

/// Whoever wants none of it has the page at once.
#[test]
fn it_is_there_at_once_for_somebody_who_wants_no_movement() {
    let _look = studio();
    fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("reduce", "on")]));
    let mut h = phone();
    touches(&mut h, &Hit::Chats);
    assert_eq!((frame(&mut h), scene(&h.a)), (None, Scene::Chats));
}
