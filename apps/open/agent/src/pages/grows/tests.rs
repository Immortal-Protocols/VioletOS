use super::super::tests::{builds, picture, with_mac, Hand, BRIEF};
use super::*;
use crate::faceplate::studio;
use serde_json::json;

/// What an app can be seen as while it is made (`fp.work`): her ring, and the two flowers of the OS Store.
const WORKS: [&str; 3] = ["ring", "flower", "blossom"];
/// A picture of the panel further, as the loop of the phone does it: what is news is drawn whole, what moves in its own boxes, and else nothing.
fn step(h: &mut Hand) -> Motion {
    h.now += Duration::from_micros(16_667);
    h.a.watch(h.now);
    let what = if std::mem::take(&mut h.a.dirty) { Motion::Whole } else { motion(&h.a, h.now) };
    match what {
        Motion::Still => {}
        Motion::Parts if parts(&h.a, &mut h.cv, &h.f, h.now).is_some() => {}
        _ => {
            super::super::draw(&h.a, &mut h.cv, &h.f, h.now);
            return Motion::Whole;
        }
    }
    what
}
fn steps(all: &[(&str, u64)]) -> serde_json::Value {
    json!({"steps": all.iter().map(|(text, s)| json!({"text": text, "s": s})).collect::<Vec<_>>()})
}
fn grown(h: &Hand) -> f32 {
    h.a.composer.view.grown.borrow().iter().map(Grew::is).find(|g| g.0 == 7).map_or(0., |g| g.1)
}
fn says(h: &Hand) -> Option<(Says, String)> {
    h.a.composer.view.doing.borrow().says().map(|(s, w)| (s, w.to_string()))
}
/// How bright it is there (points).
fn light(cv: &Canvas, (x, y, w, h): Box4) -> u64 {
    (fp::px(y)..fp::px(y + h)).flat_map(|y| (fp::px(x)..fp::px(x + w)).map(move |x| (x, y))).map(|(x, y)| u64::from(cv.get(x, y) & 0xff)).sum()
}
fn begun() -> Hand {
    let (mut h, ..) = with_mac();
    h.a.lines = vec![(true, BRIEF.into())];
    h.look();
    h
}

/// (563; the owner, 26 December: "this should happen when it's already in the building process, not just from the start, only when the app is basically being built".) As long as she
/// reads for it her ring stands there with what she does, wherever one looks: in the talk, on the build's own page, among the chats. With the first step that makes something her dots
/// begin to put it together; the old line goes before the new one comes, and the page is never empty.
#[test]
fn it_is_seen_once_the_app_is_being_made() {
    let _look = studio();
    let mut h = begun();
    h.a.on_json(builds(1, "building", steps(&[("Starting", 4)])));
    h.look();
    h.a.on_json(builds(2, "building", steps(&[("Starting", 4), ("Reading how the drops are drawn", 2)])));
    for _ in 0..60 {
        step(&mut h);
    }
    picture(&h.cv, "grows-reads");
    assert_eq!((says(&h), grown(&h)), (Some((Says::Line, "Reading how the drops are drawn".into())), 0.));
    // on its own page, and in the list of the chats
    h.a.composer.view.go(Page::Build(7));
    h.look();
    assert_eq!((scene(&h.a), says(&h).map(|s| s.0), grown(&h)), (Scene::Build(7), Some(Says::Page), 0.));
    picture(&h.cv, "grows-reads-page");
    h.tap(Hit::Back);
    h.tap(Hit::Chats);
    picture(&h.cv, "grows-reads-chats");
    assert!(h.there(&Hit::Build(7)) && h.a.composer.view.grown.borrow().is_empty());
    h.tap(Hit::Back);
    // something is made now: in the talk it stays one line, on its own page the flower comes up where her ring falls in
    h.a.composer.view.go(Page::Build(7));
    h.look();
    let ring = light(&h.cv, (40., 120., 280., 340.));
    h.a.on_json(builds(3, "building", steps(&[("Starting", 4), ("Reading how the drops are drawn", 20), ("Putting them on the left", 0)])));
    let (mut last, mut still) = (0., 0);
    for n in 0..90 {
        still = if step(&mut h) == Motion::Still { still + 1 } else { 0 };
        assert!(still < 2, "picture {n}: something always moves there");
        if n % 4 == 0 {
            picture(&h.cv, &format!("film-grows-{:02}", n / 4));
        }
        let is = grown(&h);
        assert!(is >= last && is - last < 0.006, "picture {n}: from {last} to {is}");
        last = is;
        assert!(light(&h.cv, (40., 120., 280., 420.)) > ring / 40, "picture {n}: the page is never empty");
    }
    assert!(last > 0.02 && last < 0.2, "it begins small: {last}");
    assert_eq!(h.a.composer.view.glow.borrow().was, None, "her ring is not needed there");
    assert_eq!(says(&h), Some((Says::Page, "Putting them on the left".into())));
    picture(&h.cv, "grows-page");
    h.tap(Hit::Back);
    assert_eq!(says(&h), Some((Says::Line, "Putting them on the left".into())));
}

/// As long as something of it is on its way it has every picture of the panel, and when the work says nothing for long it only lives, 25 times a second (the drawn flower twelve times, always): a build can take many minutes.
#[test]
fn it_is_drawn_as_often_as_it_moves() {
    let _look = studio();
    for work in WORKS {
        fp::look::put_on("work", work);
        let mut h = begun();
        h.a.on_json(builds(1, "building", steps(&[("Writing main.rs", 1)])));
        h.a.composer.view.go(Page::Build(7));
        let count = |h: &mut Hand, pictures: usize| -> (usize, usize) {
            let all: Vec<Motion> = (0..pictures).map(|_| step(h)).collect();
            (all.iter().filter(|m| **m == Motion::Whole).count(), all.iter().filter(|m| **m == Motion::Parts).count())
        };
        let (whole, parts) = count(&mut h, 60);
        assert!(whole + parts > if work == "flower" { 24 } else { 30 } && whole < 45, "it makes room for itself: {whole} whole, {parts} in parts");
        // (the work goes on: another step, and more of it lets go)
        h.a.on_json(builds(2, "building", steps(&[("Writing main.rs", 9), ("Building it", 6), ("Testing it", 1)])));
        step(&mut h);
        for n in 0..8 {
            let (whole, parts) = count(&mut h, 60);
            // (its last bit it grows so slowly that 25 pictures a second are enough: every third of the panel's)
            // (a flower grows slowly: once her dots have fallen into its seed it never wants more than half of them)
            // (and the one that is drawn as a film is wants its twelve drawings a second)
            if work == "flower" && n > 0 {
                assert!(whole <= 1 && (10..=14).contains(&parts), "{work} {n}: {whole} whole, {parts} in parts");
                continue;
            }
            assert!(if work != "ring" { whole + parts >= 20 && parts <= if n == 0 { 45 } else { 33 } } else if n < 3 { parts >= 38 && whole + parts == 60 } else { whole + parts >= 20 }, "{work} {n}: {whole} whole, {parts} in parts");
        }
        // (a quarter of an hour, and nothing new)
        for _ in 0..3 {
            h.now += Duration::from_secs(900);
            count(&mut h, 240);
        }
        let (whole, parts) = count(&mut h, 60);
        assert!(whole <= 1 && if work == "flower" { 10..=14 } else { 18..=32 }.contains(&parts), "it only lives: {whole} whole, {parts} in parts");
        // and what is drawn in parts is what the whole page has
        for _ in 0..20 {
            h.frame_in(40, (0., 100., 360., 560.));
        }
    }
    fp::look::put_on("work", "ring");
}

/// Its whole life, in the talk and on its own page: it is made, its Mac is away for a moment, it asks, somebody says yes, the last of it comes in, and it is the app; and another one
/// that fails. In the talk nothing jumps: what is over it and the line under it stand still from the first dot to the last word. On its own page it makes room for the keys, softly.
#[test]
fn it_stands_in_one_place_from_the_first_dot_to_the_app() {
    let _look = studio();
    for work in WORKS {
        fp::look::put_on("work", work);
        for alone in [false, true] {
            for fails in [false, true] {
                let mut h = begun();
                h.a.sys_hook = Box::new(|l| if l == "installed" { "tea\t9000\tTea timer\n".into() } else { "ok".into() });
                let told = |n: u64, stage: &str, more: serde_json::Value| {
                    let mut all = builds(n, stage, more);
                    all["builds"][0]["title"] = "Tea timer".into();
                    all
                };
                h.a.on_json(told(1, "building", steps(&[("Writing main.rs", 30)])));
                if alone {
                    h.a.composer.view.go(Page::Build(7));
                }
                let name = format!("film-life-{work}{}{}", if alone { "-page" } else { "" }, if fails { "-fails" } else { "" });
                let (mut n, mut film) = (0, Vec::new());
                let mut goes_on = |h: &mut Hand, pictures: usize| {
                    for _ in 0..pictures {
                        step(h);
                        if n % 12 == 0 {
                            picture(&h.cv, &format!("{name}-{:03}", n / 12));
                        }
                        n += 1;
                        let v = &h.a.composer.view;
                        let hit = [Hit::Steps(Did::Build(7)), Hit::Build(7)].iter().find_map(|hit| v.target(hit));
                        film.push((hit.map(|t| t.1), v.bloomed.get().map(|b| b.kind)));
                    }
                };
                goes_on(&mut h, 90);
                h.a.on_json(told(2, "building", steps(&[("Writing main.rs", 60), ("Building it", 40), ("Testing it", 9)])));
                goes_on(&mut h, 240);
                if fails {
                    h.a.on_json(told(3, "failed", json!({"steps": [{"text": "Writing main.rs", "s": 60}, {"text": "Testing it", "s": 60}], "detail": "It took too long."})));
                    goes_on(&mut h, 160);
                    assert!(h.there(&Hit::Retry) && motion(&h.a, h.now) == Motion::Still, "{name}: it stays as it fell");
                } else {
                    h.a.on_json(told(3, "ready", json!({"waits": true, "steps": [{"text": "Writing main.rs", "s": 60}, {"text": "Testing it", "s": 60}]})));
                    goes_on(&mut h, 150);
                    assert!(h.there(&Hit::Allow(7)), "{name}: it asks");
                    h.a.on_json(told(4, "installing", json!({"steps": [{"text": "Writing main.rs", "s": 60}, {"text": "Testing it", "s": 60}]})));
                    goes_on(&mut h, 90);
                    h.a.on_json(told(5, "installed", json!({"app": "tea"})));
                    goes_on(&mut h, 280);
                    assert!(h.there(&Hit::Open("tea".into())) && motion(&h.a, h.now) == Motion::Still, "{name}: it is there");
                }
                // where it is (once it has the room it needs), and how fast that changes
                let at: Vec<f32> = film[45..].iter().filter_map(|f| f.0).collect();
                if alone {
                    // (other words may be more lines: then what is under them comes further down)
                    let most = film[45..].windows(2).filter(|w| w[0].1 == w[1].1).filter_map(|w| Some((w[1].0? - w[0].0?).abs())).filter(|d| *d < 21.).fold(0., f32::max);
                    assert!(most < 12., "{name}: {most} points at once");
                } else {
                    assert!(at.iter().all(|y| *y == at[0]), "{name}: {at:?}");
                }
            }
        }
    }
    fp::look::put_on("work", "ring");
}

/// Where the page is full, what stands over it has to go up for it, and for the keys under it, and comes down again when those were answered. It does that softly: from rest to rest, never
/// further than a finger's breadth in a quarter of a second.
#[test]
fn a_full_page_makes_room_softly_and_takes_it_back_softly() {
    let _look = studio();
    let mut h = begun();
    h.a.sys_hook = Box::new(|l| if l == "installed" { "tea\t9000\tTea timer\n".into() } else { "ok".into() });
    h.a.lines = (0..7).flat_map(|n| [(true, format!("Question number {n} of a long talk")), (false, "An answer that takes two lines at least, so that all of the page is full of what was said before.".into())]).collect();
    h.a.lines.push((true, BRIEF.into()));
    h.look();
    h.a.on_json(builds(1, "building", steps(&[("Starting", 4)])));
    h.look();
    let stands = |h: &Hand| [Hit::Works(7), Hit::Steps(Did::Build(7)), Hit::Build(7)].iter().find_map(|hit| h.a.composer.view.target(hit)).unwrap().1;
    let done = || json!({"steps": [{"text": "Writing main.rs", "s": 60}, {"text": "Testing it", "s": 60}]});
    let mut asked = done();
    asked["waits"] = true.into();
    let mut app = done();
    app["app"] = "tea".into();
    for (n, (stage, more, pictures, up)) in [("building", steps(&[("Starting", 4), ("Writing main.rs", 30)]), 60, true), ("ready", asked, 60, true), ("installing", done(), 60, false), ("installed", app, 200, true)].into_iter().enumerate() {
        let from = stands(&h);
        h.a.on_json(builds(2 + n as u64, stage, more));
        let mut film = vec![from; 2];
        for k in 0..pictures {
            step(&mut h);
            film.push(stands(&h));
            if k % 6 == 0 {
                picture(&h.cv, &format!("film-full-{n}-{:02}", k / 6));
            }
        }
        // (where her own line was before it, it begins as high as that)
        let ways: Vec<f32> = film.windows(2).map(|w| w[1] - w[0]).collect();
        let far = film[film.len() - 1] - from;
        // (the line stays a line while it is built)
        assert!(if stage == "building" { far.abs() < 1. } else if up { far < -60. } else { far > 60. }, "{stage}: {far}");
        // (from the one line to all of it, with its question and the keys, is half a page)
        assert!(ways.iter().all(|w| w.abs() < 32.) && ways.windows(2).all(|w| (w[1] - w[0]).abs() < 16.), "{stage}: {ways:?}");
    }
    // and what one can do with it stands over the field
    let foot = h.a.composer.view.target(&Hit::Field).unwrap().1;
    assert!(h.a.composer.view.target(&Hit::Different).is_some_and(|k| k.1 + k.3 <= foot + 1.), "under the field");
}

/// It is ready before anybody saw anything of it: while she asks whether to install it, it is put together as far as it is, and then it waits.
#[test]
fn what_was_ready_at_once_is_put_together_while_she_asks() {
    let _look = studio();
    let mut h = begun();
    h.a.on_json(builds(1, "building", steps(&[("Starting", 4)])));
    h.look();
    h.a.on_json(builds(2, "ready", json!({"waits": true, "steps": [{"text": "Writing main.rs", "s": 60}, {"text": "Testing it", "s": 60}]})));
    for _ in 0..30 {
        step(&mut h);
    }
    assert!(h.there(&Hit::Allow(7)) && grown(&h) < 0.35, "{}", grown(&h));
    for _ in 0..900 {
        step(&mut h);
    }
    let stands = h.a.composer.view.grown.borrow().iter().find(|g| g.id == 7).map(|g| g.is.stands()).unwrap();
    assert!(grown(&h) > 0.7 && stands == Stands::Waits, "{} {stands:?}", grown(&h));
}

/// Its Mac is gone for longer than a moment: that is said in the place of what is done, before anything is made and after, on every page; and what is there goes slower and comes no further.
#[test]
fn while_its_mac_is_away_that_is_said_and_it_goes_no_further() {
    let _look = studio();
    for made in [false, true] {
        let mut h = begun();
        let all = if made { vec![("Writing main.rs", 60), ("Building it", 30)] } else { vec![("Starting", 4)] };
        h.a.on_json(builds(1, "building", steps(&all)));
        for _ in 0..120 {
            step(&mut h);
        }
        h.a.builds.lost(h.now);
        h.now += Duration::from_secs(60);
        h.a.dirty = true;
        for _ in 0..60 {
            step(&mut h);
        }
        let (says_, far) = (says(&h), grown(&h));
        assert_eq!(says_, Some((Says::Line, "Waiting for your Mac".to_string())));
        for _ in 0..240 {
            step(&mut h);
        }
        assert_eq!(grown(&h), far, "made {made}");
        h.a.composer.view.go(Page::Build(7));
        h.look();
        let far = grown(&h);
        for _ in 0..240 {
            step(&mut h);
        }
        assert_eq!(grown(&h), far, "made {made}: nor on its own page");
        assert_eq!(says(&h), Some((Says::Page, "Waiting for your Mac".to_string())));
    }
}

/// A whole system is put together to a phone. In its place all of the phone is there, and stays; when it fails that falls apart, as far as it had come. At no moment is there nothing.
#[test]
fn a_system_is_a_phone_that_is_put_together() {
    let _look = studio();
    for fails in [false, true] {
        let mut h = begun();
        h.a.on_json(json!({"t": "staged_offer", "offer_id": "night", "kind": "os_full", "title": "Night"}));
        h.a.accept_staged_offer(false);
        h.a.composer.view.go(Page::Offer);
        let mut n = 0;
        let mut told = |h: &mut Hand, state: &str, pct: u8, message: &str, pictures: usize| {
            if state == "restart_ready" {
                // (that the phone says itself)
                h.a.staged_offer.as_mut().unwrap().state = state.into();
            } else {
                h.a.on_json(json!({"t": "offer_status", "offer_id": "night", "state": state, "pct": pct, "message": message}));
            }
            h.a.dirty = true;
            let mut least = u64::MAX;
            for _ in 0..pictures {
                step(h);
                least = least.min(light(&h.cv, (30., 100., 300., 330.)));
                if n % 15 == 0 {
                    picture(&h.cv, &format!("film-system{}-{:03}", if fails { "-fails" } else { "" }, n / 15));
                }
                n += 1;
            }
            least
        };
        told(&mut h, "building", 4, "Fetching the source", 90);
        told(&mut h, "building", 60, "Building the apps", 300);
        assert!(h.there(&Hit::NotNow) && !h.there(&Hit::Restart));
        let there = |h: &Hand| h.a.composer.view.grown.borrow().iter().find(|g| g.id == 0).map(|g| (g.is.what(), g.is.whole(), g.is.stands())).unwrap();
        let far = |h: &Hand| h.a.composer.view.grown.borrow().iter().find(|g| g.id == 0).map(|g| g.is.far()).unwrap();
        if fails {
            let least = told(&mut h, "failed", 60, "No space left", 160);
            assert_eq!(there(&h), (What::Phone, false, Stands::Failed));
            assert!(least > 100_000 && far(&h) > 0.4 && h.there(&Hit::Install) && h.there(&Hit::NotNow), "{least}, {}", far(&h));
        } else {
            told(&mut h, "installing", 90, "Installing", 120);
            let least = told(&mut h, "restart_ready", 100, "", 200);
            assert_eq!(there(&h), (What::Phone, true, Stands::Done));
            assert!(least > 300_000 && h.there(&Hit::Restart) && h.there(&Hit::Back), "{least}");
        }
        assert!(motion(&h.a, h.now) != Motion::Whole);
    }
}

/// Its app is on the phone: the last of it comes in, then the dots are the app's own sign, which stands there with what one can do. At no moment is there nothing, and nothing in it is
/// there at once.
#[test]
fn the_last_of_it_comes_in_and_it_is_the_apps_own_sign() {
    let _look = studio();
    for work in WORKS {
        fp::look::put_on("work", work);
        let mut h = begun();
        h.a.sys_hook = Box::new(|l| if l == "installed" { "drops\t9000\tBigger drops\n".into() } else { "ok".into() });
        h.a.on_json(builds(1, "building", steps(&[("Writing main.rs", 60), ("Building it", 30), ("Testing it", 9)])));
        h.look();
        h.a.on_json(builds(2, "installing", steps(&[("Writing main.rs", 60), ("Building it", 30), ("Testing it", 9)])));
        for _ in 0..30 {
            step(&mut h);
        }
        let far = grown(&h);
        h.a.on_json(builds(3, "installed", json!({"app": "drops"})));
        let mut film: Vec<(bool, f32, Canvas)> = Vec::new();
        for n in 0..400 {
            step(&mut h);
            if n % 6 == 0 {
                picture(&h.cv, &format!("film-made-{work}-{:02}", n / 6));
            }
            let there = h.a.composer.view.bloomed.get().is_some_and(|b| b.kind == 3);
            let y = h.a.composer.view.target(&Hit::Steps(Did::Build(7))).unwrap().1;
            let bed = (114., y + BED_IN, BED, BED);
            let mut cv = Canvas::new(264, 264);
            (0..264).for_each(|y| (0..264).for_each(|x| cv.blend(x, y, h.cv.get(fp::px(bed.0) + x, fp::px(bed.1) + y), 1.)));
            film.push((there, light(&h.cv, bed) as f32, cv));
            // (between two pictures of a flower nothing moves either)
            if there && motion(&h.a, h.now) == Motion::Still && h.a.composer.view.grown.borrow().iter().all(|g| g.is.moves() == Moves::Still) {
                break;
            }
        }
        let turn = film.iter().position(|f| f.0).unwrap();
        assert!(far < 0.9 && (20..150).contains(&turn), "all of it is there within two seconds and a half: {turn} pictures");
        assert!((60..190).contains(&(film.len() - turn)), "and it is the app's tile, with its sign, a good second later: {}", film.len() - turn);
        assert!(film.iter().all(|f| f.1 > film[0].1 * 0.45), "there is always something of it: {:?}", film.iter().map(|f| (f.1 / film[0].1 * 100.) as i32).collect::<Vec<_>>());
        assert!(h.there(&Hit::Different) && says(&h).is_none());
        // it is the sign as the phone has it, where it always stands
        let mut own = Canvas::new(264, 264);
        own.px.fill(BLACK);
        made::stands(&mut own, What::App, (BED / 2., BED / 2.), BED, &thing(&violet::shop::parts::of_app("drops", "Bigger drops")), INK, 1.);
        let last = &film[film.len() - 1].2;
        assert!(last.px.iter().zip(own.px.iter()).all(|(a, b)| (a & 0xff).abs_diff(b & 0xff) < 4));
        // one who comes back finds it as it is
        h.tap(Hit::Chats);
        h.tap(Hit::Back);
        assert!(!moves(&h.a) && h.there(&Hit::Different));
    }
    fp::look::put_on("work", "ring");
}

/// Somebody who wants no motion finds it as far as the work is, and the line under it changed at once; and nothing is drawn while nothing is news.
#[test]
fn without_motion_it_stands_as_far_as_the_work_is() {
    let _look = studio();
    for work in WORKS {
        fp::look::put_on("work", work);
        let mut h = begun();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("reduce", "on"), ("work", work)]));
        h.a.on_json(builds(1, "building", steps(&[("Reading the code", 30)])));
        step(&mut h);
        assert_eq!(says(&h), Some((Says::Line, "Reading the code".into())));
        h.a.composer.view.go(Page::Build(7));
        h.a.on_json(builds(2, "building", steps(&[("Reading the code", 30), ("Writing main.rs", 60), ("Building it", 9)])));
        step(&mut h);
        let share = h.a.builds.job(7).unwrap().grown(h.now);
        assert!(!moves(&h.a) && (grown(&h) - share).abs() < 0.02 && says(&h) == Some((Says::Page, "Building it".into())), "{} {share}", grown(&h));
        step(&mut h);
        assert_eq!(step(&mut h), Motion::Still);
        fp::look::wear(fp::look::settings_from(&[("form", "studio")]));
    }
    fp::look::put_on("work", "ring");
}

/// It ended before anything was made: nothing pale stands there. What happened is said, and what one can answer.
#[test]
fn what_ends_before_it_began_leaves_nothing() {
    let _look = studio();
    let mut h = begun();
    h.a.on_json(builds(1, "building", steps(&[("Starting", 4), ("Reading the code", 3)])));
    h.look();
    h.a.on_json(builds(2, "failed", json!({"steps": [{"text": "Starting", "s": 4}, {"text": "Reading the code", "s": 9}], "detail": "The app is larger than the phone’s limit."})));
    h.look();
    picture(&h.cv, "grows-never");
    let what = talk::what(&h.a, &Scene::Talk, h.now);
    assert!(!what.items.iter().any(|i| matches!(i, items::Item::Grows { .. })) && h.there(&Hit::Retry) && h.there(&Hit::Leave));
    // one that was being made stands pale, as far as it had come
    let mut h = begun();
    h.a.on_json(builds(1, "building", steps(&[("Writing main.rs", 70), ("Building it", 30), ("Testing it", 9)])));
    h.a.on_json(builds(2, "installing", steps(&[("Writing main.rs", 70), ("Building it", 30), ("Testing it", 9)])));
    for _ in 0..240 {
        step(&mut h);
    }
    let y = h.a.composer.view.target(&Hit::Build(7)).unwrap().1;
    let ink = |cv: &Canvas| light(cv, (114., y + BED_IN - 4., BED, BED + 8.)) as f32;
    let before = ink(&h.cv);
    step(&mut h);
    let is = grown(&h);
    assert!(before > 0. && (ink(&h.cv) / before - 1.).abs() < 0.05);
    h.a.on_json(builds(3, "failed", json!({"steps": [{"text": "Writing main.rs", "s": 70}, {"text": "Building it", "s": 30}, {"text": "Testing it", "s": 9}], "detail": "It took too long."})));
    step(&mut h);
    assert!((ink(&h.cv) / before - 1.).abs() < 0.08, "it does not jump as it ends: {} of {before}", ink(&h.cv));
    h.look();
    assert!((grown(&h) - is).abs() < 0.001 && says(&h).is_none() && h.there(&Hit::Retry));
    picture(&h.cv, "grows-ends");
}
