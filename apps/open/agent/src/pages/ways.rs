//! Every way to the page one talks on and back, frame by frame as the panel shows them (27 December, the owner: "when you click on that the bottom button there is glitching, it's cut
//! off for first seconds"). The other tests look at a page once it has come to rest, and so none of them ever saw one on its way; these look at what is seen until then.
//! With AGENT_SCREEN_OUT every frame is a picture (`film-way-…`).
use super::tests::{picture, with_mac, Hand, Runs};
use super::*;

/// What stands at the foot of the glass, device pixels: its first and last row, and its first and last column in the row of its middle. Nothing else of the page is lit down there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Foot {
    top: i32,
    foot: i32,
    left: i32,
    right: i32,
}
/// (the box is 0x17, and dimmer than that only as all of it comes out of the black. `keys`: under it there are those of the keyboard)
fn foot(cv: &Canvas, from: f32, faint: u32, keys: bool) -> Option<Foot> {
    let lit = |x: i32, y: i32| cv.get(x, y) & 0xff >= faint;
    let row = |y: &i32| (190..200).all(|x| lit(x, *y));
    let top = (fp::px(from)..1600).find(row)?;
    let end = (top..1600).find(|y| !row(y)).unwrap_or(1600) - 1;
    assert!(keys || !(end + 1..1600).any(|y| row(&y)), "it is one box, from its top at {top} to its foot at {end}");
    let y = (top + end) / 2;
    let left = (0..720).find(|&x| lit(x, y))?;
    let right = (0..720).rev().find(|&x| lit(x, y))?;
    Some(Foot { top, foot: end, left, right })
}

/// A phone with a talk in it, or with none yet.
fn phone(talked: bool) -> Hand {
    let (mut h, ..) = with_mac();
    if talked {
        h.a.say_line(true, "Why is my battery low?".into());
        h.a.say_line(false, "Maps was open for two hours with the screen on. That took 38 of the 60 per cent you used today.".into());
    }
    h.look();
    h
}
/// A finger on that, and gone again: nothing is drawn yet.
fn taps(h: &mut Hand, hit: Hit) {
    h.down_on(&hit);
    h.lift();
}
/// The frames until nothing changes its place, as the main loop draws them, each looked at.
fn film(h: &mut Hand, name: &str, mut look: impl FnMut(&Hand, usize)) {
    for n in 0..90 {
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        picture(&h.cv, &format!("film-way-{name}-{n:03}"));
        look(h, n);
        if n > 2 && !moves(&h.a) {
            return;
        }
    }
    panic!("{name}: it never comes to rest");
}

/// What one writes in becomes the bar one talks with, and that the field again: one box, whole in every frame, whose edges go to their places and never jump or turn back. (The one
/// went pale over the other, which was cut off under it for 26 frames and then there at once.)
#[test]
fn the_field_becomes_the_bar_and_the_bar_the_field_in_one_movement() {
    let _look = studio();
    for (talked, typing) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut h = phone(talked);
        h.a.composer.typing = typing;
        h.look();
        let name = |way: &str| format!("{way}{}{}", if talked { "" } else { "-empty" }, if typing { "-keys" } else { "" });
        for (hit, way) in [(Hit::Go, "in"), (Hit::End, "out")] {
            let begins = foot(&h.cv, 420., 0x10, typing).unwrap();
            taps(&mut h, hit);
            let mut seen = vec![begins];
            film(&mut h, &name(way), |h, n| seen.push(foot(&h.cv, 420., 0x10, typing).unwrap_or_else(|| panic!("{way}, frame {n}: nothing stands there"))));
            let ends = *seen.last().unwrap();
            // (each edge goes from where it was to where it will be, no farther with any frame than a movement of a third of a second takes it; with the keyboard up that goes down, too)
            for (edge, of) in [("top", (|f: &Foot| f.top) as fn(&Foot) -> i32), ("foot", |f| f.foot), ("left", |f| f.left), ("right", |f| f.right)] {
                let at: Vec<i32> = seen.iter().map(of).collect();
                let (a, b) = (at[0], *at.last().unwrap());
                let most = ((b - a).abs() as f32 * if typing { 0.19 } else { 0.12 }).ceil() as i32 + 1;
                assert!(at.windows(2).all(|w| (w[1] - w[0]).abs() <= most && (w[1] - w[0]) * (b - a).signum() >= -1), "{}: its {edge} goes {at:?}", name(way));
            }
            let is = if way == "in" { (1364, 1507) } else { (1360, 1575) };
            assert_eq!((ends.top, ends.foot), is, "{way}: where it stands in the end");
        }
    }
}

/// The side key is held while she is in front already, wherever one is and whatever is open there: the page one talks on comes, all of it, and nothing lies over it or dims it.
#[test]
fn held_anywhere_in_her_the_side_key_leads_to_the_page_one_talks_on() {
    let _look = studio();
    for (from, go) in [
        ("menu", (|h: &mut Hand| h.tap(Hit::Plus)) as fn(&mut Hand)),
        ("models", |h| h.tap(Hit::Pick)),
        ("chats", |h| h.tap(Hit::Chats)),
        ("mac", |h| h.a.composer.view.go(Page::Mac)),
        ("wish", |h| h.a.wish_for(crate::wish::About::new_one(false), "")),
        ("steps", |h| h.a.composer.view.float = Some(Float::Steps(Did::Now))),
    ] {
        let mut h = phone(true);
        go(&mut h);
        h.look();
        h.a.handle_agent_cmd("talk");
        let mut last = 0;
        film(&mut h, &format!("held-{from}"), |h, n| {
            last = n;
            // (once the bar is there it is whole)
            foot(&h.cv, 670., 0x15, true);
        });
        assert!(h.a.home_session && scene(&h.a) == Scene::Talk && !h.a.composer.view.over(), "{from}: {:?}", scene(&h.a));
        let is = foot(&h.cv, 420., 0x10, false).unwrap();
        assert_eq!((is.top, is.foot, h.cv.get(fp::px(300.) + 40, fp::px(718.))), (1364, 1507, WHITE), "{from}: the bar as it stands, after {last} frames");
        assert!(h.there(&Hit::End) && h.there(&Hit::Mute), "{from}");
    }
}

/// Her ring is touched, the large one of the first page or the small one over her words: she listens.
#[test]
fn a_touch_on_her_ring_and_she_listens() {
    let _look = studio();
    for talked in [true, false] {
        let mut h = phone(talked);
        let at = h.a.composer.view.target(&Hit::Orb).unwrap();
        assert!(at.2 >= 44. && at.3 >= 44., "a finger finds it: {at:?}");
        h.tap(Hit::Orb);
        assert!(h.a.home_session && !h.a.muted && h.there(&Hit::End));
    }
}

/// The page one talks on is swiped back as every other page is, from anywhere on it: it goes with the finger, and under it is the chat as it will stand. Gone, the talk is over; let go
/// of before that it comes back, and she hears all the time.
#[test]
fn the_page_one_talks_on_is_swiped_back_to_the_chat() {
    let _look = studio();
    let talks = || {
        let mut h = phone(true);
        h.tap(Hit::Go);
        assert!(h.a.home_session && h.there(&Hit::End));
        Runs(h)
    };
    for (name, x, y) in [("words", 180., 420.), ("bar", 120., 718.)] {
        fp::swiped::goes_back(talks, &format!("agent-talk-{name}"), x, y);
        fp::swiped::comes_back(talks, &format!("agent-talk-{name}-stays"), x, y);
    }
    // (and what that means for the talk)
    for (far, over) in [(220., true), (30., false)] {
        let mut h = talks().0;
        h.a.touch_down(fp::px(120.), fp::px(420.), 1, &h.f);
        for n in 1..=8 {
            h.a.touch_move(fp::px(120. + far * n as f32 / 8.), fp::px(420.), 1 + n * 20_000);
            h.now += Duration::from_millis(16);
            draw(&h.a, &mut h.cv, &h.f, h.now);
            assert!(h.a.home_session, "she hears until it has gone");
            if n == 6 {
                picture(&h.cv, &format!("swipe-talk-{over}"));
            }
        }
        h.a.touch_up(1_000_000);
        for _ in 0..60 {
            h.now = Instant::now().max(h.now) + Duration::from_millis(16);
            draw(&h.a, &mut h.cv, &h.f, h.now);
            h.a.step_pages_at(h.now);
        }
        assert_eq!((h.a.home_session, h.there(&Hit::Field), scene(&h.a)), (!over, over, Scene::Talk), "{far} points far");
        assert!(!h.a.composer.typing && !moves(&h.a));
    }
}

/// What was said while one talked stands in the chat as that comes back: under the field that the bar becomes nothing goes up, and no word is another one from the first picture on that has
/// it, but that all of it gets its light.
#[test]
fn what_was_said_stands_in_the_chat_as_it_comes_back() {
    let _look = studio();
    for (name, lines) in [("you", vec![(true, "Dim the screen, please.")]), ("both", vec![(true, "Dim the screen, please."), (false, "It is dimmed now. I leave it so until you charge the phone.")])] {
        let mut h = phone(true);
        h.tap(Hit::Go);
        assert!(h.a.home_session);
        for (you, text) in lines {
            h.a.on_json(serde_json::json!({"t": "transcript", "who": if you { "user" } else { "agent" }, "text": text, "final": true}));
            h.look();
        }
        taps(&mut h, Hit::End);
        let mut frames: Vec<Vec<u32>> = Vec::new();
        film(&mut h, &format!("back-{name}"), |h, _| frames.push(h.cv.px.to_vec()));
        assert!(!h.a.home_session && h.there(&Hit::Field));
        h.look();
        // (over the field and beside her ring, which has a place of its own by the last words)
        let ring = h.a.composer.view.glow.borrow().was.unwrap().1;
        let ground = |i: usize| i / 720 < 1300 && ((i % 720) as f32 / 2. - ring.0).hypot((i / 720) as f32 / 2. - ring.1) > ring.2 * 0.8 + 4.;
        let end = h.cv.px.to_vec();
        // (the words of the talk have gone before anything of the chat comes)
        let of = |f: &[u32]| (0..f.len()).filter(|i| ground(*i) && f[*i] & 255 > 0 && end[*i] & 255 > 24).count();
        let all = of(&end);
        let from = frames.iter().position(|f| (0..f.len()).filter(|i| ground(*i) && end[*i] & 255 > 160).all(|i| f[i] & 255 > 8)).unwrap();
        assert!(from < 24, "{name}: it comes within the way of the bar: {from}");
        let mut was = vec![0u32; end.len()];
        for (n, f) in frames.iter().enumerate().skip(from) {
            let wrong = (0..f.len()).filter(|i| ground(*i)).find(|i| f[*i] & 255 > (end[*i] & 255) + 6 || (f[*i] & 255) + 6 < was[*i] & 255);
            assert!(wrong.is_none(), "{name}, picture {n} from {from}: at {:?} is something that does not stand there: {all}", wrong.map(|i| (i % 720 / 2, i / 720 / 2)));
            was.clone_from(f);
        }
    }
}

/// How she is opened from another application: the word that says where, or the words that are left for her.
#[derive(Clone, Copy, Debug)]
enum Asked {
    Word(&'static str),
    Words(&'static str),
    Sent(&'static str),
}

/// Another application was in front, and leads to her: she comes in front as the main loop has it.
fn led(h: &mut Hand, asked: Asked) {
    crate::agent_focus_lost(&mut h.a);
    h.now += Duration::from_secs(20);
    let word = if let Asked::Word(word) = asked { word } else { "-" };
    h.a.sys_hook = Box::new(move |c| match c {
        "get ui.agent" => word.into(),
        "installed" => "tides\t9000\tTide Table\n".into(),
        _ => "ok".into(),
    });
    if let Asked::Words(words) | Asked::Sent(words) = asked {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("agent-handed-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::write(&path, words).unwrap();
        h.a.handed[usize::from(matches!(asked, Asked::Sent(_)))] = path.to_string_lossy().into();
    }
    crate::comes_in_front(&mut h.a);
}

/// Whatever leads to a page of hers, from Settings, the stores, Home's tile, the control center or the thumb: her first picture is that page as it stands at rest, its keyboard up and what
/// it is about in the field, and never the talk of before or a page that turns into another one. Only her ring is not there yet: it gets its light where it stands, once the window she comes
/// in is all but whole, and never moves. (27 December, the owner: "it opens the agent glitchy … the agent ring moves weirdly, travels weirdly".)
#[test]
fn a_page_that_is_asked_for_is_finished_before_anybody_sees_it() {
    let _look = studio();
    let builds = |stage: &str| serde_json::json!({"t": "builds", "sequence": 1, "builds": [{"id": 7, "title": "Tide Table", "stage": stage, "waits": false}]});
    for (name, asked, scene_is, typing) in [
        ("setting", Asked::Words("Add a setting: "), Scene::Wish, true),
        ("setting-sought", Asked::Words("Add a setting: dark icons"), Scene::Wish, true),
        ("mod-store", Asked::Words("Mod github.com/ann/violet-droplet-volume for me. Copy it to my GitHub and change this: "), Scene::Wish, true),
        ("words", Asked::Words("“the tide comes twice a day” "), Scene::Talk, true),
        ("sent", Asked::Sent("Take on the mission about the clock"), Scene::Talk, false),
        ("write", Asked::Word("write"), Scene::Talk, true),
        ("build", Asked::Word("build"), Scene::Wish, true),
        ("make", Asked::Word("make"), Scene::Wish, true),
        ("mod", Asked::Word("mod"), Scene::Apps, false),
        ("model", Asked::Word("model"), Scene::Who, false),
        ("mac", Asked::Word("mac"), Scene::Mac, false),
        ("work", Asked::Word("work"), Scene::Build(7), false),
    ] {
        let mut h = phone(true);
        h.a.home_apps = "/nowhere".into();
        if name == "work" {
            h.a.on_json(builds("building"));
            h.look();
        }
        led(&mut h, asked);
        assert_eq!((scene(&h.a), h.a.composer.typing, h.a.home_session), (scene_is.clone(), typing, false), "{name}");
        // (all of it once more, much later: this is what it is at rest)
        let (mut frames, mut places): (Vec<Vec<u32>>, Vec<_>) = Default::default();
        for n in 0..60 {
            let drew = h.frame(16);
            places.push(h.a.composer.view.glow.borrow().was.map(|w| w.1));
            assert!(n > 0 || drew == super::feel::Drew::Whole, "{name}: the first is all of it");
            assert_eq!(scene(&h.a), scene_is, "{name}");
            if n % 5 == 0 {
                picture(&h.cv, &format!("film-led-{name}-{n:03}"));
            }
            frames.push(h.cv.px.to_vec());
        }
        let ring = h.a.composer.view.glow.borrow().was.map(|w| w.1);
        let near = |i: usize| ring.is_some_and(|(x, y, side)| ((i % 720) as f32 / 2. - x).hypot((i / 720) as f32 / 2. - y) < side * 0.8 + 12.);
        // (what goes on by itself at rest, too: a caret, two drops, a small ring that turns)
        let lives: Vec<Rect> = h.a.composer.view.live.borrow().iter().map(|l| l.at).collect();
        let lives = |i: usize| lives.iter().any(|r| r.contains(i as i32 % 720, i as i32 / 720));
        let last = frames.last().unwrap().clone();
        for (n, f) in frames.iter().enumerate() {
            let off = f.iter().zip(&last).enumerate().filter(|(i, (a, b))| a != b && !near(*i) && !lives(*i)).count();
            assert_eq!(off, 0, "{name}, picture {n}: something else than the page as it stands");
        }
        let Some((x, y, side)) = ring else { continue };
        assert!(places.iter().flatten().all(|p| *p == (x, y, side)), "{name}: her ring stands: {places:?}");
        // her light, all of it, and where its middle is (points)
        let light = |f: &[u32]| {
            let of = |i: usize| if near(i) { f64::from(f[i] & 255) } else { 0. };
            let sum = (0..f.len()).map(of).sum::<f64>();
            let at = |by: &dyn Fn(usize) -> f64| (0..f.len()).map(|i| of(i) * by(i)).sum::<f64>() / sum.max(1.) / 2.;
            (sum, at(&|i| (i % 720) as f64), at(&|i| (i / 720) as f64))
        };
        let seen: Vec<(f64, f64, f64)> = frames.iter().map(|f| light(f)).collect();
        // (what else is near it stands there from the first picture on)
        let (none, all) = (seen[0].0, seen[59].0);
        assert!(all > none * 1.05, "{name}: she is there in the end");
        for (n, s) in seen.iter().enumerate() {
            let share = (s.0 - none) / (all - none);
            assert!(if n < 16 { share < 0.01 } else if n > 40 { share > 0.8 } else { true }, "{name}, picture {n}: {share}");
        }
        if none == 0. {
            // (small and thinking it is brighter at one side, and that goes round: the middle of its light is a little beside its own)
            for (n, s) in seen.iter().enumerate().filter(|(_, s)| s.0 > all / 10.) {
                assert!((s.1 - f64::from(x)).hypot(s.2 - f64::from(y)) < 1. + f64::from(side) * if side < 60. { 0.1 } else { 0.03 }, "{name}, picture {n}: her ring stands: {s:?}, {x} {y}");
            }
        }
    }
}

/// Write is for writing (27 December, the owner: "when I open write it not opens the agent chat but the agent talk"): the last talk with the keyboard up, or an empty one, and she does not
/// listen; a talk that went on is over. Only Talk opens the page one talks on.
#[test]
fn only_talk_makes_her_listen() {
    let _look = studio();
    for (word, listens) in [("talk", true), ("write", false), ("build", false), ("mod", false), ("make", false)] {
        for talks in [false, true] {
            let mut h = phone(true);
            if talks {
                h.a.handle_agent_cmd("talk");
                h.look();
            }
            led(&mut h, Asked::Word(word));
            h.look();
            assert_eq!((h.a.home_session, h.there(&Hit::End)), (listens, listens), "{word}, while she listened: {talks}");
            assert_eq!(h.a.composer.typing, matches!(word, "write" | "build" | "make"), "{word}");
            if word == "write" {
                assert!(scene(&h.a) == Scene::Talk && h.there(&Hit::Keys) && h.a.lines.len() == 2, "the talk one had last");
            }
        }
    }
}

/// She is called from outside to talk, whatever page she was on, with the keyboard up or not: the bar comes where it stands, all of it in every picture, and nothing of the page before is seen.
#[test]
fn called_from_outside_the_bar_is_there_whole() {
    let _look = studio();
    for (from, go) in [
        ("the chat", (|_: &mut Hand| ()) as fn(&mut Hand)),
        ("a word half written", |h| {
            h.a.type_here();
            h.a.composer.draft = "half a wo".into();
        }),
        ("the chats", |h| h.tap(Hit::Chats)),
        ("a new app", |h| h.a.wish_for(crate::wish::About::new_one(false), "")),
        ("the Mac", |h| h.a.composer.view.go(Page::Mac)),
    ] {
        let mut h = phone(true);
        go(&mut h);
        h.look();
        led(&mut h, Asked::Word("talk"));
        let mut seen = Vec::new();
        for n in 0..60 {
            h.frame(16);
            let row = |y: i32| (0..720).map(|x| h.cv.get(x, y) & 0xff).max().unwrap();
            assert!((0..260).chain(1520..1600).all(|y| row(y) == 0), "{from}, picture {n}: something else than she, her words and the bar");
            seen.extend(foot(&h.cv, 660., 0x08, false));
        }
        assert!(seen.len() > 30 && seen.windows(2).all(|w| w[0] == w[1]), "{from}: {:?} and {:?}", seen.first(), seen.last());
        assert_eq!((seen[0].top, seen[0].foot), (1364, 1507), "{from}: where it stands");
        assert!(h.there(&Hit::End) && h.there(&Hit::Mute) && h.a.home_session && !h.a.composer.typing);
    }
}

/// What a frame of each of these costs, as the main loop makes them: `cargo test --release -p agent -- --ignored what_the_frames_of_the_ways_cost --nocapture`. The phone takes 10 to 15 times
/// as long.
#[test]
#[ignore = "a measurement, not a check"]
fn what_the_frames_of_the_ways_cost() {
    let _look = studio();
    for _ in 0..2 {
        let mut h = phone(true);
        taps(&mut h, Hit::Go);
        h.costs("from the chat to the talk", 40);
        let mut h = phone(true);
        taps(&mut h, Hit::Plus);
        h.costs("a menu over the chat", 24);
        let mut a = crate::test_agent();
        assert!(scenes::set(&mut a, "first"));
        a.relay_up = true;
        let mut h = Hand::new(a);
        h.look();
        h.a.dirty = false;
        assert!(h.a.ready_ahead(&h.f) && h.a.ready_ahead(&h.f) && !h.a.ready_ahead(&h.f), "what its first picture needs is there, in two steps");
        taps(&mut h, Hit::Show);
        h.costs("this phone's code", 60);
    }
}
