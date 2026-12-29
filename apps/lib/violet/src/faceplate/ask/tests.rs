use super::*;
use crate::faceplate::look;
use std::time::Duration;

fn ask(f: &Typography, dark: bool) -> Ask {
    Ask::new(f, dark, "Delete Tide Table?", "What you saved in it goes with it.", "Keep", "Delete").sign(|cv, x, y, side, ink| signed(cv, x, y, side, ink))
}
/// The sign it is asked about: the stores' where they are built in, else a ring.
fn signed(cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color) {
    #[cfg(feature = "net")]
    crate::shop::parts::sign(cv, "arcade", x, y, side, 0.0, true, ink);
    #[cfg(not(feature = "net"))]
    cv.arc((x + side / 2.0) * SCALE, (y + side / 2.0) * SCALE, side * 0.4 * SCALE, 3.0 * SCALE, 0.0, std::f32::consts::TAU, ink);
}
/// Frames of 8 ms, `ms` of them.
fn run(a: &mut Ask, from: Instant, ms: u64) -> Instant {
    let mut now = from;
    for _ in 0..ms / 8 {
        now += Duration::from_millis(8);
        a.step(now);
    }
    now
}
fn tap(a: &mut Ask, n: usize) -> Option<Said> {
    let (x, y, w, h) = a.key(n);
    a.born -= Duration::from_secs(1);
    assert_eq!(a.touch(TOUCH_DOWN, x + w / 2.0, y + h / 2.0, 0), None);
    a.touch(TOUCH_UP, x + w / 2.0, y + h / 2.0, 20_000)
}

/// Yes: the key answers, then the box falls with all that stands in it, then it is gone; no: it falls at once.
#[test]
fn yes_and_the_box_falls_with_its_sign() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let mut a = ask(&f, false);
    let now = run(&mut a, crate::frame::time(), 800);
    assert!(!a.moving() && (a.veil() - VEIL.0).abs() < 0.001);
    assert_eq!(tap(&mut a, 1), Some(Said::Yes));
    let now = run(&mut a, now, 64);
    assert!(!a.falls() && a.there == 1.0, "one sees the key answer, and the sign is where it was");
    assert_eq!(a.touch(TOUCH_DOWN, 60.0, 740.0, 0), None, "and nothing else is answered");
    let now = run(&mut a, now, 64);
    assert!(a.falls() && !a.gone());
    run(&mut a, now, 800);
    assert!(a.gone() && a.veil() == 0.0);

    let mut a = ask(&f, true);
    let now = run(&mut a, crate::frame::time(), 800);
    assert_eq!(tap(&mut a, 0), Some(Said::No));
    assert!(a.falls());
    run(&mut a, now, 800);
    assert!(a.gone());
    look::wear(look::Settings::default());
}

/// The page laid there first, or taken from the picture it is: the same to the pixel in every picture of the way, and within what may be drawn on.
#[test]
fn over_a_picture_it_is_the_same_as_over_the_page() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let mut page = Canvas::new(crate::W, crate::H);
    page.fill(page.bounds(), 0xFFFF_FFFF);
    page.fill(crate::Rect::new(100, 300, 460, 700), 0xFF00_0000);
    let [mut one, mut other] = [0, 1].map(|_| ask(&f, false));
    let (mut laid, mut over) = (Canvas::new(crate::W, crate::H), Canvas::new(crate::W, crate::H));
    let mut now = crate::frame::time();
    for n in 0..24 {
        run(&mut other, now, 16);
        now = run(&mut one, now, 16);
        laid.copy_rows(&page, 0, crate::H as i32);
        one.draw(&mut laid, &f);
        other.draw_over(&page, &mut over, &f);
        assert!(laid.px[..] == over.px[..], "picture {n}");
    }
    assert!(one.up() > 0.9);
    look::wear(look::Settings::default());
}

/// The tap that put it up, made twice, does not say yes; beside it is no; a finger that leaves a key says nothing; pulled down it goes.
#[test]
fn only_a_finger_that_means_it_says_yes() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let mut a = ask(&f, false);
    let (x, y, w, h) = a.key(1);
    let at = (x + w / 2.0, y + h / 2.0);
    a.touch(TOUCH_DOWN, at.0, at.1, 0);
    assert_eq!(a.touch(TOUCH_UP, at.0, at.1, 0), None, "too soon");
    run(&mut a, crate::frame::time(), 800);
    a.born -= Duration::from_secs(1);
    a.touch(TOUCH_DOWN, at.0, at.1, 0);
    a.touch(TOUCH_MOVE, 180.0, 300.0, 0);
    assert_eq!(a.touch(TOUCH_UP, 180.0, 300.0, 0), None, "it left the key");
    // the phone was slow and the finger was there before the box
    let before = a.stands.unwrap() - 40_000;
    a.touch(TOUCH_DOWN, at.0, at.1, before);
    assert_eq!(a.touch(TOUCH_UP, at.0, at.1, before + 60_000), None, "it was not there to be read");
    // a little down and slowly: it comes back; far: it goes, and nothing was said yes to
    let top = a.place().1 + 10.0;
    a.touch(TOUCH_DOWN, 180.0, top, 0);
    for i in 1..=20u64 {
        a.touch(TOUCH_MOVE, 180.0, top + 2.0 * i as f32, i * 40_000);
    }
    assert_eq!(a.touch(TOUCH_UP, 180.0, top + 40.0, 21 * 40_000), None);
    assert!(!a.falls());
    a.touch(TOUCH_DOWN, 180.0, top, 0);
    for i in 1..=20u64 {
        a.touch(TOUCH_MOVE, 180.0, top + 8.0 * i as f32, i * 20_000);
    }
    assert_eq!(a.touch(TOUCH_UP, 180.0, top + 160.0, 21 * 20_000), Some(Said::No));
    let mut a = ask(&f, false);
    a.born -= Duration::from_secs(1);
    a.touch(TOUCH_DOWN, 180.0, 200.0, 0);
    assert_eq!(a.touch(TOUCH_UP, 180.0, 200.0, 0), Some(Said::No), "beside it");
    look::wear(look::Settings::default());
}

/// What could not be done is said in the same box, with one key that only closes it.
#[test]
fn it_says_when_it_could_not_be_done() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let mut a = ask(&f, false);
    let now = run(&mut a, crate::frame::time(), 800);
    assert_eq!(tap(&mut a, 1), Some(Said::Yes));
    a.busy();
    let now = run(&mut a, now, 160);
    a.failed(&f, "Could not delete it", "The phone's storage did not answer.");
    let now = run(&mut a, now, 800);
    assert!(!a.falls() && a.words == ["OK"] && a.there == 1.0);
    assert_eq!(tap(&mut a, 0), Some(Said::No));
    run(&mut a, now, 800);
    assert!(a.gone());
    look::wear(look::Settings::default());
}

/// What takes a moment keeps the box there, three dots in its key, until it is done.
#[test]
fn it_stays_until_it_is_done() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let mut a = ask(&f, false);
    let now = run(&mut a, crate::frame::time(), 800);
    assert_eq!(tap(&mut a, 1), Some(Said::Yes));
    a.busy();
    let now = run(&mut a, now, 2000);
    assert!(a.waits > 1.5 && !a.falls() && a.moving());
    a.done();
    let now = run(&mut a, now, 16);
    assert!(a.falls());
    run(&mut a, now, 800);
    assert!(a.gone());
    look::wear(look::Settings::default());
}

/// The third way has its own words and its own answer, and moves nothing else in the box.
#[test]
fn a_third_way_is_told_apart() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let plain = ask(&f, false).height();
    let mut a = ask(&f, false).also(&f, "Only take it off Home");
    assert_eq!(a.height(), plain + ALSO + ALSO_LINE);
    run(&mut a, crate::frame::time(), 800);
    let (x, y, w, h) = a.also_at().unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    a.touch(TOUCH_DOWN, x, y, 0);
    assert_eq!(a.touch(TOUCH_UP, x, y, 0), None, "not with the tap that put it up");
    a.born -= Duration::from_secs(1);
    a.touch(TOUCH_DOWN, x, y, 0);
    assert_eq!(a.touch(TOUCH_UP, x, y, 0), Some(Said::Also));
    assert!(a.falls());
    // it lies between the lines and the keys, and meets neither
    assert!(y + h / 2.0 <= a.key(0).1 - 8.0 && a.on(x, a.key(0).1) != Some(THIRD));
    look::wear(look::Settings::default());
}

/// A list of what can be done: a row says which, a switch stays where it is, a finger that goes down takes the box along from any row, and a row that has to be asked about
/// becomes the question in the same box, which is then as high as that.
#[test]
fn what_can_be_done_is_a_list_that_can_become_a_question() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let list = || Ask::list(false, vec![Row::new("Rename").at("Tide Table"), Row::new("On Home").switch(false), Row::new("Delete")]);
    let at = |a: &Ask, n: usize| { let (x, y, w, h) = a.row(n); (x + w / 2.0, y + h / 2.0) };
    let mut a = list();
    assert_eq!((a.height(), a.row(0).1 - a.place().1, a.place().1 + a.place().3), (172.0, 8.0, 792.0));
    let mut now = run(&mut a, crate::frame::time(), 800);
    let tap = |a: &mut Ask, n: usize| { let (x, y) = at(a, n); a.touch(TOUCH_DOWN, x, y, 0); a.touch(TOUCH_UP, x, y, 60_000) };
    assert_eq!(tap(&mut a, 1), Some(Said::Row(1)));
    a.switched(1, true);
    now = run(&mut a, now, 600);
    assert!(!a.falls() && !a.moving() && a.knobs[1].value == 1.0);
    // pulled a little from a row it comes back, and no row was meant; far, it goes
    for (far, goes) in [(30.0, false), (150.0, true)] {
        let mut a = list();
        run(&mut a, now, 800);
        let (x, y) = at(&a, 0);
        a.touch(TOUCH_DOWN, x, y, 0);
        (1..=20u64).for_each(|i| assert_eq!(a.touch(TOUCH_MOVE, x, y + far * i as f32 / 20.0, i * 30_000), None));
        assert_eq!((a.touch(TOUCH_UP, x, y + far, 21 * 30_000), a.falls()), (goes.then_some(Said::No), goes));
    }
    // the question, where the list was: never away, never lower than either, and as high as it needs in the end
    assert_eq!(tap(&mut a, 2), Some(Said::Row(2)));
    a.turns(ask(&f, false));
    let (mut heights, to) = (Vec::new(), ask(&f, false).height());
    for _ in 0..100 {
        now = run(&mut a, now, 8);
        assert!(!a.falls() && a.rise.value == 1.0);
        heights.push(a.place().3);
    }
    assert!(heights.windows(2).all(|w| (-0.6..16.0).contains(&(w[1] - w[0]))) && heights[0] < 174.0 && a.place().3 == to, "{heights:?}");
    assert!(a.rows.is_empty() && a.name == "Delete Tide Table?" && a.there == 1.0);
    assert_eq!(super::tests::tap(&mut a, 1), Some(Said::Yes));
    look::wear(look::Settings::default());
}

/// One of a few is chosen in such a list: quiet words over it, a check at the one that is. What becomes of it is written in it where it stands; other rows come in the same box, and one that goes is left alone.
#[test]
fn one_of_a_few_is_chosen_in_a_list() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    let rows = |phone: bool, value: &str| vec![Row::new("This phone").check(phone), Row::new("Studio Headphones").check(!phone).at(value)];
    let mut a = Ask::list(false, rows(true, "")).over("Play sound on");
    assert_eq!((a.height(), a.row(0).1 - a.place().1, a.row(1).1 + ROW), (160.0, 48.0, 784.0));
    let mut now = run(&mut a, crate::frame::time(), 800);
    let ink = |a: &Ask, n: usize| {
        let mut cv = Canvas::new(crate::W, crate::H);
        let all = cv.bounds();
        cv.fill(all, st::GROUND);
        a.draw_box(&mut cv, &f);
        let (x, y, w, h) = a.row(n);
        // (where its check stands, up to where words end)
        let at = st::rect(x + w - ROW_IN - 20.0, y, 20.0, h);
        (at.y0..at.y1).flat_map(|y| (at.x0..at.x1).map(move |x| (x, y))).filter(|(x, y)| cv.px[*y as usize * cv.w + *x as usize] & 255 < 64).count()
    };
    assert!(ink(&a, 0) > 40 && ink(&a, 1) == 0);
    a.says(rows(false, ""));
    assert!(!a.moving() && ink(&a, 0) == 0 && ink(&a, 1) > 40, "at once, and nothing else moves");
    // more rows than before
    let more = |n: usize| (0..n).map(|n| Row::new(format!("Headphones {n}")).check(n == 1)).collect::<Vec<_>>();
    a.says(more(3));
    a.says(more(3));
    now = run(&mut a, now, 800);
    assert!((a.rows.len(), a.over.as_str(), a.place().3) == (3, "Play sound on", 212.0) && !a.moving() && !a.falls());
    let (x, y, w, h) = a.row(2);
    a.touch(TOUCH_DOWN, x + w / 2.0, y + h / 2.0, 0);
    assert_eq!(a.touch(TOUCH_UP, x + w / 2.0, y + h / 2.0, 60_000), Some(Said::Row(2)));
    a.says(more(5));
    assert!(a.falls() && a.rows.len() == 3);
    run(&mut a, now, 800);
    assert!(a.gone());
    look::wear(look::Settings::default());
}

/// A list that became a question, and one that could not be done, are in the end the same picture as if that had been asked at once: the page under the box is whole wherever the box
/// had been higher.
#[test]
fn the_page_is_whole_where_the_box_was_higher() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    for dark in [false, true] {
        let page = || {
            let mut cv = Canvas::new(crate::W, crate::H);
            cv.fill(cv.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
            (0..10).for_each(|n| cv.round_rect(st::rect(8.0, 100.0 + 68.0 * n as f32, 344.0, 64.0), 46.0, if dark { 0xFF90_9090 } else { 0xFF30_3030 }));
            cv.round_rect(st::rect(12.0, 725.0, 336.0, 63.0), 54.0, if dark { 0xFFFF_FFFF } else { 0xFF00_0000 });
            cv
        };
        let at_rest = |mut a: Ask, then: &dyn Fn(&mut Ask)| {
            let now = run(&mut a, crate::frame::time(), 900);
            let mut cv = page();
            a.draw(&mut cv, &f);
            then(&mut a);
            run(&mut a, now, 1600);
            let mut cv = page();
            a.draw(&mut cv, &f);
            cv
        };
        let list = Ask::list(dark, (0..5).map(|n| Row::new(&format!("Row {n}"))).collect());
        let (turned, at_once) = (at_rest(list, &|a| a.turns(ask(&f, dark))), at_rest(ask(&f, dark), &|_| ()));
        assert_eq!(crate::still::differs(&turned, turned.bounds(), &at_once, (0, 0)), None);
    }
    look::wear(look::Settings::default());
}

/// (The owner, 27 December: "before settling, icons and text shift position by a few pixels".) As it comes, picture by picture: the keys and their words are one picture that goes up by whole pixels, never
/// down and never after it had stood; and so do the rows of a list. The last picture of the way is the one at rest.
#[test]
fn nothing_in_it_shifts_as_it_comes() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    // (the keys, or the last row, with what is written there; from 8 under their top, for they are round)
    let choice = Ask::list(false, vec![Row::new("This phone").check(true), Row::new("Studio Headphones").check(true)]).over("Play sound on");
    let lists = [ask(&f, false), Ask::list(false, vec![Row::new("Copy link"), Row::new("Delete")]), choice];
    for (mut a, x0, x1) in lists.into_iter().zip([(30, 690), (40, 600), (40, 680)]).map(|(a, (x0, x1))| (a, x0, x1)) {
        let page = || {
            let mut cv = Canvas::new(crate::W, crate::H);
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            cv
        };
        let mut rest = page();
        let mut end = if a.rows.is_empty() { ask(&f, false) } else { Ask::list(false, a.rows.clone()).over(a.over.clone()) };
        run(&mut end, crate::frame::time(), 1200);
        end.draw(&mut rest, &f);
        let (y, h) = if a.rows.is_empty() { (a.key(0).1, KEY_H) } else { (a.row(1).1, ROW) };
        let (y0, y1) = ((y * SCALE) as i32 + 40, ((y + h) * SCALE) as i32 - 36);
        // (and all from the words over them on, where there are such)
        let y0 = if a.over.is_empty() { y0 } else { ((a.row(0).1 - 26.0) * SCALE) as i32 };
        let (mut now, mut at, mut stood, mut asked) = (crate::frame::time(), None::<i32>, 0, Vec::new());
        a.step(now);
        for n in 0..80 {
            now += Duration::from_micros(16_667);
            let moves = a.step(now);
            let mut cv = page();
            a.draw(&mut cv, &f);
            // (as soon as all of it is clear and on the glass)
            let off = ((a.height() + st::POP_IN) * (1.0 - a.rise.value) * SCALE).round() as i32;
            if a.there >= 1.0 {
                let on = |y: i32, cv: &Canvas| (x0..x1).map(|x| cv.get(x, y)).collect::<Vec<_>>();
                assert!((y0..y1).filter(|y| y + off < crate::H as i32).all(|y| on(y, &rest) == on(y + off, &cv)), "picture {n}, {off} from its place: it is another picture");
                let goes = at.map_or(1, |at| at - off);
                assert!(goes >= 0 && (goes == 0 || stood < 2), "picture {n}: it had stood, and goes on by {goes}");
                stood = if goes == 0 { stood + 1 } else { 0 };
                at = Some(off);
            }
            if !moves {
                assert!(cv.px[..] == rest.px[..], "the last picture of the way is the one at rest");
                assert!(asked[..] == rest.px[..], "and whoever draws only while it says that it moves has drawn that");
                break;
            }
            asked = cv.px.to_vec();
            assert!(n < 79, "it comes to rest");
        }
        assert!(at == Some(0));
    }
    look::wear(look::Settings::default());
}

/// (28 December: it came up empty, and was empty for a picture where a list became a question and where something could not be done.) What is written in it is there from its first picture to its last, and in
/// every picture of a turn there is something of it; the sign of what could not be done stays as it is.
#[test]
fn it_is_never_empty() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    // how much of the box is not its ground: as far as it is on the glass
    let page = |a: &Ask| {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), Tones::of(false).ground);
        a.draw_box(&mut cv, &f);
        cv
    };
    let ink = |cv: &Canvas, r: Rect| {
        let ground = (Tones::of(false).ground & 255) as i64;
        (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| (ground - (cv.get(x, y) & 255) as i64).abs()).sum::<i64>()
    };
    let head = |a: &Ask, off: i32| { let (x, y, w, _) = a.place(); let r = st::rect(x + 20.0, y + 20.0, w - 40.0, 120.0); Rect::new(r.x0, r.y0 + off, r.x1, (r.y1 + off).min(crate::H as i32)) };
    // (a question; a list that becomes one; a choice that has more to choose from)
    let choice = |n: usize| (0..n).map(|n| Row::new(format!("Headphones {n}")).check(n == 1)).collect::<Vec<_>>();
    for what in 0..3 {
        let list = what > 0;
        let made = || match what {
            0 => ask(&f, false),
            1 => Ask::list(false, (0..5).map(|n| Row::new(format!("Row {n}"))).collect()),
            _ => Ask::list(false, choice(3)).over("Play sound on"),
        };
        let mut a = made();
        let mut now = crate::frame::time();
        a.step(now);
        let mut shares = Vec::new();
        let rest = { let mut a = made(); run(&mut a, now, 900); page(&a) };
        for _ in 0..40 {
            now += Duration::from_micros(16_667);
            a.step(now);
            let off = ((a.height() + st::POP_IN) * (1.0 - a.rise.value) * SCALE).round() as i32;
            let r = head(&a, off);
            if r.height() > 100 {
                let there = ink(&page(&a), r) as f32 / ink(&rest, Rect::new(r.x0, r.y0 - off, r.x1, r.y1 - off)) as f32;
                shares.push(there);
            }
        }
        assert!(shares.len() > 30 && shares.iter().all(|s| (0.96..1.04).contains(s)), "{shares:?}");
        // it becomes the question; or it says that it could not be done
        let before = ink(&page(&a), Rect::new(0, 0, 720, 1600));
        match what {
            0 => a.failed(&f, "Could not delete it", "The phone's storage did not answer."),
            1 => a.turns(ask(&f, false)),
            _ => a.says(choice(5)),
        }
        let sign = { let (_, y, ..) = a.place(); st::rect(180.0 - SIGN / 2.0, y + TOP, SIGN, SIGN) };
        let stays = ink(&page(&a), sign);
        let (mut seen, mut over) = (Vec::new(), 0);
        for _ in 0..40 {
            now += Duration::from_micros(16_667);
            a.step(now);
            let cv = page(&a);
            seen.push(ink(&cv, Rect::new(0, 0, 720, 1600)));
            assert!(list || (ink(&cv, sign) - stays).abs() < 200, "its sign stays");
            if what == 2 {
                // the words over it stay at its top as they are, wherever that is by now
                let top = ((a.place().1 + OVER_AT) * SCALE).round() as i32;
                let words = ink(&cv, Rect::new(40, top - 4, 640, top + 36));
                assert!(over == 0 || (words - over).abs() * 12 < over, "{over}, then {words}");
                over = words;
            }
        }
        let least = before.min(*seen.last().unwrap());
        assert!(seen.iter().all(|s| *s * 5 > least * 2), "{before}: {seen:?}");
        assert!(a.was.is_none() && a.there == 1.0);
    }
    look::wear(look::Settings::default());
}

/// Under Reduce motion it is there, and away, at once.
#[test]
fn it_does_not_move_for_somebody_who_wants_none() {
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio"), ("reduce", "on")]));
    let f = Typography::load();
    let mut a = ask(&f, false);
    let now = run(&mut a, crate::frame::time(), 16);
    assert!(!a.moving());
    assert_eq!(tap(&mut a, 1), Some(Said::Yes));
    run(&mut a, now, 16);
    assert!(a.gone());
    look::wear(look::Settings::default());
}

/// `ASK_FILM=DIR`: every picture of it, light and dark: it comes and is said yes to, a list becomes the question, and it could not be done.
#[test]
fn a_film() {
    let Ok(dir) = std::env::var("ASK_FILM") else { return };
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    for dark in [false, true] {
        let mut film = |name: &str, mut a: Ask, n: usize, then: &dyn Fn(&mut Ask, usize)| {
            let mut now = crate::frame::time();
            for i in 0..n {
                then(&mut a, i);
                now += Duration::from_micros(16_667);
                a.step(now);
                let mut cv = Canvas::new(crate::W, crate::H);
                cv.fill(cv.bounds(), if dark { dark::BLACK } else { st::GROUND });
                (0..12).for_each(|n| st::tile(&mut cv, 12.0 + 170.0 * (n % 2) as f32, 100.0 + 116.0 * (n / 2) as f32, 166.0, 112.0, if dark { dark::BOX } else { st::TILE }));
                if !a.gone() {
                    a.draw(&mut cv, &f);
                }
                let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/film-ask-{name}{}-{i:03}.ppm", if dark { "-dark" } else { "" }), out).expect("a picture");
            }
        };
        let rows = || vec![Row::new("Rename"), Row::new("On Home").switch(true), Row::new("Permissions"), Row::new("In the App Store").at("Since Sunday"), Row::new("Delete")];
        film("comes", ask(&f, dark), 70, &|a, i| if i == 40 { tap(a, 1); });
        film("turns", Ask::list(dark, rows()), 70, &|a, i| if i == 40 { a.turns(ask(&f, dark)) });
        let choice = |n: usize| (0..n).map(|n| Row::new(["This phone", "Studio Headphones", "Kitchen", "Car"][n]).check(n == 1)).collect::<Vec<_>>();
        film("choice", Ask::list(dark, choice(2)).over("Play sound on"), 110, &|a, i| match i { 36 => a.says(choice(4)), 74 => a.says(choice(3)), _ => {} });
        film("failed", ask(&f, dark), 90, &|a, i| match i {
            36 => { tap(a, 1); a.busy() }
            44 => a.failed(&f, "Could not delete it", "The phone's storage did not answer."),
            _ => {}
        });
    }
    look::wear(look::Settings::default());
}

/// ASK_SHOTS=dir writes the box at rest and on its way, light and dark (PPM), for the eye.
#[test]
fn pictures() {
    let Ok(dir) = std::env::var("ASK_SHOTS") else { return };
    let _held = look::hold_worn();
    look::wear(look::settings_from(&[("form", "studio")]));
    let f = Typography::load();
    for dark in [false, true] {
        let mut a = ask(&f, dark);
        if std::env::var("ASK_ALSO").is_ok() {
            a = a.also(&f, "Only take it off Home");
        }
        let shot = |a: &Ask, name: &str| {
            let mut cv = Canvas::new(crate::W, crate::H);
            let all = cv.bounds();
            cv.fill(all, if dark { dark::BLACK } else { st::GROUND });
            for n in 0..12 {
                st::tile(&mut cv, 12.0 + 170.0 * (n % 2) as f32, 100.0 + 116.0 * (n / 2) as f32, 166.0, 112.0, if dark { dark::BOX } else { st::TILE });
            }
            a.draw(&mut cv, &f);
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/ask-{name}{}.ppm", if dark { "-dark" } else { "" }), out).expect("a picture");
        };
        let mut now = crate::frame::time();
        let mut l = Ask::list(dark, vec![Row::new("Rename"), Row::new("On Home").switch(true), Row::new("Permissions"), Row::new("In the App Store").at("Since Sunday"), Row::new("Delete")]);
        run(&mut l, now, 800);
        shot(&l, "list");
        l.turns(ask(&f, dark));
        for n in 1..=5 {
            now = run(&mut l, now, 40);
            shot(&l, &format!("turns-{n}"));
        }
        for (ms, name) in [(96, "comes-1"), (96, "comes-2"), (96, "comes-3"), (600, "rests")] {
            now = run(&mut a, now, ms);
            shot(&a, name);
        }
        tap(&mut a, 1);
        for name in ["yes", "falls-1", "falls-2", "falls-3"] {
            now = run(&mut a, now, 80);
            shot(&a, name);
        }
    }
    look::wear(look::Settings::default());
}
