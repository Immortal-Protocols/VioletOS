//! The phone's top edge over an application (runtime/open/toplayer.rs, topedge.rs): who may say how it
//! stands, what of the screen is composed again for a frame of it, and how its pixels lie on the
//! app's. The liquid itself and its fingers are apps/open/topedge's own tests.
use crate::open::sysui::{may, Caller};
use crate::open::fog::{Fog, Haze};
use crate::open::motion_draw::{Flat, H, W};
use crate::open::toplayer::*;
use crate::world::*;

/// The words that come with a frame, as the edge writes them (apps/open/topedge/src/glass.rs). Eleven of them: nothing stands at the foot.
fn place(text: &str) -> Option<Place> {
    let mut words: Vec<i32> = text.split_whitespace().map(|w| w.parse().unwrap()).collect();
    if words.len() == 11 {
        words.extend([1600, 0, 0, 0, 0]);
    }
    // (sixteen of them: the page is no lighter)
    if words.len() == 16 {
        words.push(0);
    }
    let bytes: Vec<u8> = words.into_iter().flat_map(i32::to_le_bytes).collect();
    Place::read(&bytes)
}

#[test]
fn only_the_edge_says_how_it_stands_and_only_the_phones_own_apps_speak_there() {
    let edge = Caller { system: true, opener: true, edge: true, ..Caller::default() };
    let home = Caller { front: true, system: true, opener: true, home: true, ..Caller::default() };
    let app = Caller { front: true, ..Caller::default() };
    for verb in ["take", "tell", "ground", "calls"] {
        assert_eq!(may("top", Some(verb), &edge), Ok(()), "{verb}");
        assert!(may("top", Some(verb), &home).is_err() && may("top", Some(verb), &app).is_err(), "{verb}");
    }
    // (its power sign: held, and its slider pulled to the end)
    for verb in ["off", "reboot"] {
        assert_eq!(may("power", Some(verb), &edge), Ok(()));
        assert!([Caller { locked: true, ..edge }, Caller { covered: true, ..edge }].iter().all(|c| may("power", Some(verb), c).is_err()));
    }
    assert!(may("power", Some("off"), &Caller { system: true, ..Caller::default() }).is_err(), "nobody else who is not in front");
    // (the search in what is pulled down there is Home's own, over whatever is in front; not past a lock, nor over a question)
    assert_eq!(may("home", Some("search"), &edge), Ok(()));
    assert!(may("home", None, &edge).is_err() && may("home", Some("search"), &Caller { system: true, ..app }).is_ok());
    for refused in [Caller { locked: true, ..edge }, Caller { covered: true, ..edge }] {
        assert!(may("home", Some("search"), &refused).is_err());
    }
    // (`pull`: Home, pulled down past its top, gives it the finger)
    for verb in ["say", "answers", "pull"] {
        assert_eq!(may("top", Some(verb), &home), Ok(()));
    }
    assert!(may("top", Some("say"), &app).is_err(), "an installed app notifies, it does not speak as the phone");
    assert!(may("top", Some("pull"), &app).is_err(), "nor does it pull the edge down over the screen");
    assert_eq!((may("top", Some("playing"), &app), may("top", Some("answers"), &app)), (Ok(()), Ok(())), "what it plays it says of itself");
    assert_eq!(may("top", Some("live"), &app), Ok(()), "and how far something of its own is");
}

/// "Copied" is one word of the phone's own. Whoever is on screen may let it be said, an application somebody built too; nobody else, not past the
/// lock, not under a question; and no text comes along.
#[test]
fn whoever_is_in_front_says_that_something_was_copied_and_nothing_else() {
    let app = Caller { front: true, ..Caller::default() };
    assert_eq!(may("top", Some("copied"), &app), Ok(()));
    for refused in [Caller { front: false, ..app }, Caller { locked: true, ..app }, Caller { covered: true, ..app }, Caller { front: false, system: true, ..app }] {
        assert!(may("top", Some("copied"), &refused).is_err());
    }
    let edge = include_str!("../../../apps/open/topedge/manifest.txt");
    let mut w = World::boot(Image::new().app("topedge", edge).app("tides", ""));
    w.start("/apps/topedge", None).unwrap();
    w.install("rounds", "caps: net\n");
    let (tides, rounds) = (w.open_app("tides"), w.open_app("rounds"));
    w.front(Some(rounds));
    // the one somebody built, on the screen
    const SAYS: &str = r#"say copied {"w":"Copied","m":"check","stay":2}"#;
    assert_eq!((w.app(rounds).sys("top copied"), w.rt.told.join("|").as_str()), ("ok".into(), SAYS), "as the agent says it (violet::top)");
    // words of its own do not come along, however they are put
    for line in ["top copied Your bank wants you", r#"top copied {"w":"Pay now"}"#, r#"top say copied {"w":"Pay now"}"#, "top say copied"] {
        assert!(w.app(rounds).sys(line).starts_with("error"), "{line}");
    }
    assert_eq!(w.rt.told.len(), 1);
    // at most once in half a second; that is no fault of whoever asks
    assert_eq!((w.app(rounds).sys("top copied"), w.rt.told.len()), ("ok".into(), 1));
    w.advance_ms(600);
    assert_eq!((w.app(rounds).sys("top copied"), w.rt.told.len(), w.rt.told[1].as_str()), ("ok".into(), 2, SAYS));
    // one behind it may not
    w.advance_ms(600);
    assert!(w.app(tides).sys("top copied").starts_with("error"));
    w.front(Some(tides));
    assert_eq!(w.app(tides).sys("top copied"), "ok");
    assert!(w.app(rounds).sys("top copied").starts_with("error"));
}

/// The OS Store puts on what Violet's button is, and that alone is what the edge reads to have it stand on Home (apps/lib/violet/src/faceplate/look.rs `violet_stands`), after a restart too. How she comes when the side key is held is another word
/// (`fp.violet`, power.rs), and nobody has said that: she comes out of the side as before. Taken off, there is nothing of it left to stand there.
#[test]
fn a_button_from_the_store_is_there_for_the_edge_and_says_nothing_of_the_side_key() {
    let edge = include_str!("../../../apps/open/topedge/manifest.txt");
    let store = include_str!("../../../apps/open/osstore/manifest.txt");
    let mut w = World::boot(Image::new().app("topedge", edge).app("osstore", store));
    let of = w.open_app("osstore");
    w.front(Some(of));
    for line in ["set fp.button drop", "set fp.rev 7"] {
        assert!(w.app(of).sys(line).starts_with("ok"), "{line}");
    }
    let reads = |w: &mut World| {
        let i = w.start("/apps/topedge", None).unwrap();
        ["get fp.button", "get fp.violet"].map(|l| w.app(i).sys(l).trim().to_string())
    };
    assert_eq!(reads(&mut w), ["drop", ""]);
    let mut w = w.reboot();
    assert_eq!(reads(&mut w), ["drop", ""], "and after a restart");
    let of = w.open_app("osstore");
    w.front(Some(of));
    assert!(w.app(of).sys("set fp.button plain").starts_with("ok"));
    assert_eq!(reads(&mut w), ["plain", ""]);
}

/// The agent says it with `top say`, as before; what copies for it says it, too, and that is one word on the glass.
#[test]
fn copied_is_said_once_whoever_says_it() {
    let mut s = Said::default();
    assert!(s.copied(7, "", 1_000).unwrap().is_some());
    assert!(!s.copies(1_000 + 499_999_999) && s.copied(7, " ", 1_000 + 499_999_999).unwrap().is_none());
    assert!(s.copies(1_000 + 500_000_000), "half a second later it is said anew");
    assert_eq!((s.copied(7, "a word", 9_000_000_000).is_err(), s.of("copied")), (true, Some(7)));
}

#[test]
fn a_frame_has_only_what_changed_composed_again() {
    let rest = Place::default();
    let word = place("64 256 1 166 0 554 64 0 0 0 0").unwrap();
    let message = place("178 256 2 62 0 658 178 0 0 0 0").unwrap();
    let whole = place("1172 168 2 56 0 664 1172 1 0 0 0").unwrap();
    // it comes: all the rows it takes, whole, as its sides move too
    assert_eq!(word.touched(&rest, [166, 0, 554, 64]), [0, 0, 720, 64]);
    assert_eq!(message.touched(&word, [0, 0, 720, 178]), [0, 0, 720, 178]);
    // it goes: the rows it had
    assert_eq!(rest.touched(&message, [0, 0, 720, 178]), [0, 0, 720, 178]);
    // only the digits of a timer: only they
    assert_eq!(message.touched(&message, [110, 74, 240, 150]), [110, 74, 240, 150]);
    // and nothing under its foot
    assert_eq!(message.touched(&message, [0, 0, 720, 1600]), [0, 0, 720, 178]);
    // the rest of the screen steps back or comes forward: all of it
    assert_eq!(whole.touched(&message, [0, 0, 10, 10]), [0, 0, 720, 1600]);
    // a finger: on what it shows, or anywhere while it is all down
    assert!(message.owns(360, 170, false, false) && !message.owns(360, 178, false, false) && !message.owns(20, 100, true, false));
    assert!(whole.owns(5, 1590, false, false));
    assert_eq!(place("178 32"), None);
    assert_eq!(place("99999 1 9 0 0 0 0 0 0 0 0"), Some(Place { rows: 1600, keep: 1, band: 9, ..rest }));
}

/// Violet sits at the foot of Home while nothing is said at the top: a finger on her is hers and every other one Home's, Display goes on drawing the black round the camera, and a list that
/// scrolls between the two has nothing of the edge composed over it.
/// An application draws straight into the surface that is read as the page is laid again for a frame of the edge's own, and it is whole only as it hands a picture over (28 December: Home, scrolled with the volume's line on the glass, was
/// seen half drawn in every other picture, its names sharp behind the time; the OS Store all white as it began to scroll). Whatever the pace of either, however they lie to each other and however long the first picture takes: nothing of the
/// page is read while it is drawn, no frame of the edge is lost or waits longer than that drawing, and while the page rests each is seen at once.
#[test]
fn a_page_is_never_read_in_the_middle_of_its_drawing() {
    const MS: u64 = 1_000_000;
    const R: [u32; 4] = [600, 300, 720, 900];
    // (how long the page draws, the first picture and each after it, and the time between two of them; when the edge's frames lie in it)
    for (first, draws, pace) in [(9, 9, 17), (45, 14, 17), (70, 12, 33), (30, 30, 33), (25, 20, 26)] {
        let mut with = 0;
        for phase in 0..17 {
            let (mut w, mut owed, mut worst, mut alone) = (Waits::default(), None, 0, 0);
            // (a finger is on it from 200 ms on, it begins to scroll for that at 212, until 900)
            for ms in 1..1300u64 {
                let now = ms * MS;
                let (begun, one) = (ms.max(212) - 212, pace.max(first + 3));
                let (at, long) = if begun < one { (begun, first) } else { ((begun - one) % pace, draws) };
                let (scrolls, half) = ((212..900).contains(&ms), (212..900).contains(&ms) && at < long);
                if (200..700).contains(&ms) && ms % 8 == 0 {
                    w.felt(now);
                }
                if scrolls && at == long && w.drew(now).is_some() {
                    (owed, with) = (None, with + 1);
                }
                let laid = if ms % 17 == phase { owed = owed.or(Some(ms)); w.wants(R, !half, now) } else { w.due(!half, now) };
                if let Some(r) = laid {
                    assert!(!half, "{first}, {draws} of {pace}, phase {phase}: the page is read at {ms} ms, half drawn");
                    assert_eq!(r, R);
                    (owed, alone) = (None, alone + 1);
                }
                worst = worst.max(owed.map_or(0, |o| ms - o));
                assert!(half || owed.is_none(), "{first}, {draws} of {pace}, phase {phase}: it waits at {ms} ms, and nobody draws");
                assert!(w.deadline().is_none_or(|d| owed.is_some() && d > now), "it is known when it is due");
            }
            assert!(worst <= first.max(draws) && alone > 25, "{first}, {draws} of {pace}, phase {phase}: the edge waited {worst} ms; {alone} alone");
        }
        assert!(with > 17, "{first}, {draws} of {pace}: {with} went with a picture of the page");
    }
    // an application that reckons on and on and draws nothing (a game of chess): one frame waits, and then none
    let (mut w, mut waited) = (Waits::default(), 0);
    for ms in 1..900u64 {
        waited += u32::from(ms % 17 == 0 && w.wants(R, false, ms * MS).is_none());
        w.due(false, ms * MS);
    }
    assert!(waited <= 6, "{waited} frames waited");
    // (until a finger moves on it: then it may be drawing after all)
    w.felt(900 * MS);
    assert!(w.wants(R, false, 901 * MS).is_none() && w.wants(R, true, 902 * MS).is_some());
    // what waits is joined
    let mut w = Waits::default();
    assert_eq!((w.wants([600, 300, 720, 500], false, 2 * MS), w.wants([0, 0, 720, 90], false, 3 * MS), w.drew(17 * MS)), (None, None, Some([0, 0, 720, 500])));
}

#[test]
fn something_stands_at_the_foot_too() {
    let rest = Place::default();
    let sits = place("0 256 0 0 0 0 0 0 0 0 0 1454 276 1432 444 1600").unwrap();
    assert!(rest.rests() && sits.rests() && sits != rest);
    assert!(sits.owns(360, 1500, true, false) && !sits.owns(360, 1400, true, false) && !sits.owns(100, 1500, true, false) && !sits.owns(360, 20, true, false));
    // she comes, she goes, her ring turns: the rows she has
    assert_eq!(sits.touched(&rest, [0, 1454, 720, 1600]), [0, 1454, 720, 1600]);
    assert_eq!(rest.touched(&sits, [0, 1454, 720, 1600]), [0, 1454, 720, 1600]);
    assert_eq!(sits.touched(&sits, [324, 1480, 396, 1552]), [324, 1480, 396, 1552]);
    // a word comes at the top while she sits there: both, and what each of them has changed
    let word = place("64 256 1 166 0 554 64 0 0 0 0 1454 276 1432 444 1600").unwrap();
    assert!(!word.rests() && word.owns(360, 30, false, false) && word.owns(360, 1500, true, false) && !word.owns(360, 700, true, false));
    assert_eq!(word.touched(&sits, [166, 0, 554, 64]), [0, 0, 720, 64]);
    assert_eq!(word.touched(&word, [324, 1480, 396, 1552]), [324, 1480, 396, 1552]);
    assert_eq!(word.touched(&word, [200, 10, 300, 40]), [200, 10, 300, 40]);
    // she opens: from where she reaches up to now
    let open = place("75 256 1 0 0 720 1600 0 -2147483648 942 150 1184 0 0 0 0").unwrap();
    assert_eq!(open.touched(&Place { fog: open.fog, ..word }, [0, 1184, 720, 1600]), [0, 0, 720, 1600]);
    assert!(open.owns(10, 10, false, false));
    // an application is in front: the foot is the way Home there, though the edge has not said yet that nothing of its own is at it
    assert!(!sits.owns(360, 1500, false, false) && !word.owns(360, 1590, false, false));
    // with "From below" nothing sits there, and a finger from the glass's lower edge is the edge's all the same, on Home. Nothing of that is seen: Home scrolls as if there were nothing
    let waits = place("0 256 0 0 0 0 0 0 0 0 0 1600 0 1552 720 1600").unwrap();
    assert!(waits.rests() && !waits.seen() && waits.foot == 1600 && sits.seen() && word.seen() && !rest.seen());
    assert!(waits.owns(3, 1560, true, false) && waits.owns(717, 1599, true, false) && !waits.owns(360, 1551, true, false) && !waits.owns(360, 1590, false, false));
    assert_eq!(waits.touched(&rest, [0, 0, 0, 0]), [0, 0, 0, 0]);
    // (while a window goes into Home there a finger takes that, unless she is seen to sit there)
    assert!(!waits.owns(360, 1590, true, true) && sits.owns(360, 1500, true, true));
    // (no such row: nothing stands there)
    assert_eq!(place("0 256 0 0 0 0 0 0 0 0 0 0 1 2 3 4").unwrap().foot, 1600);
    assert_eq!(place("0 256 0 0 0 0 0 0 0 0 0 9999 1 2 3 4").unwrap().foot, 1600);
}

#[test]
fn it_lies_on_the_app_as_ink_does() {
    // nothing, half of white, black, half of black, all of white
    let src = [0u32, 0x8080_8080, 0xff00_0000, 0x8000_0000, 0xffff_ffff, 0];
    let mut dst = [0xff10_2030u32, 0xff00_0000, 0xffff_ffff, 0xffff_ffff, 0xff12_3456, 0xffab_cdef];
    lay_over(&mut dst, &src);
    assert_eq!(dst[0], 0xff10_2030, "where there is nothing the app stays as it is");
    assert_eq!((dst[2], dst[4], dst[5]), (0xff00_0000, 0xffff_ffff, 0xffab_cdef));
    let near = |a: u32, b: u32| (0..3).all(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255) <= 2) && a >> 24 == 255;
    assert!(near(dst[1], 0xff80_8080) && near(dst[3], 0xff7f_7f7f), "{dst:08x?}");
    // every share of ink over every ground: never past either end, never a colour's carry into the next
    for a in 0..=255u32 {
        for v in [0u32, 1, 127, 254, 255] {
            for s in [0, a / 2, a] {
                let mut d = [0xff00_0000 | v << 16 | (255 - v) << 8 | v];
                lay_over(&mut d, &[a << 24 | s << 16 | s << 8 | s]);
                let want = |c: u32| s + c * (255 - a) / 255;
                assert!((0..3).all(|k| (d[0] >> (8 * k) & 255).abs_diff(want(if k == 1 { 255 - v } else { v })) <= 2), "{a} {v} {s}: {:08x}", d[0]);
            }
        }
    }
    let mut row = [0xffff_ffffu32, 0xff00_0000, 0xff80_4020];
    step_back(&mut row, 128);
    assert_eq!(row, [0xff7f_7f7f, 0xff00_0000, 0xff40_2010]);
}

/// Black over black is seen, by one rule for every page: each pixel goes the same small share of its way to white. So black is a dark grey, white is white, nothing passes anything else, and where nothing is out there the page is as it is,
/// to the pixel. Out of focus everywhere alike it is the same in one go; and with another share all of the glass is composed again.
#[test]
fn a_page_gets_lighter_under_what_is_black_by_one_rule() {
    let all: Vec<u32> = (0..256).map(|v| 0xff00_0000 | v * 0x01_0101).collect();
    let mut none = all.clone();
    lighten(&mut none, 0);
    assert_eq!(none, all);
    let mut row = all.clone();
    lighten(&mut row, 26);
    let light: Vec<u32> = row.iter().map(|p| p & 255).collect();
    assert!((24..=27).contains(&light[0]) && light[255] >= 254, "{} and {}", light[0], light[255]);
    assert!(light.windows(2).all(|w| w[1] >= w[0]) && light.iter().enumerate().all(|(v, l)| *l + 1 >= v as u32));
    let (still, now) = (place("400 256 1 0 0 720 400 0 0 0 0 1600 0 0 0 0 0").unwrap(), place("400 256 1 0 0 720 400 0 0 0 0 1600 0 0 0 0 12").unwrap());
    assert_eq!((now.lighter, now.touched(&still, [300, 0, 400, 80]), now.touched(&now, [300, 0, 400, 80])), (12, [0, 0, W as u32, H as u32], [300, 0, 400, 80]));
    // (76 of milk that is in it anyway and 26 more: what is left of the way after the one is gone by the other)
    let fog = Fog { at: Fog::ALL, deep: 700, milk: 76 };
    let both = fog.lighter(26).unwrap();
    assert!((both.milk as i32 - (256.0 - 256.0 * (1.0 - 76.0 / 256.0) * (1.0 - 26.0 / 256.0f32)) as i32).abs() <= 1 && fog.lighter(0) == Some(fog));
    assert_eq!(Fog { at: 700, ..fog }.lighter(26), None, "where it is only in a part of the page all of it is made lighter by itself");
}

#[test]
fn what_was_said_is_said_again_to_an_edge_that_starts_anew() {
    let mut s = Said::default();
    s.say(7, "agent", "agent {\"w\":\"Thinking\"}");
    s.say(7, "timer", "timer {\"e\":1}");
    s.say(3, "changed", "changed {\"t\":\"On\"}");
    s.say(7, "agent", "agent {\"w\":\"Working\"}");
    assert_eq!(s.again().collect::<Vec<_>>(), ["say timer {\"e\":1}", "say changed {\"t\":\"On\"}", "say agent {\"w\":\"Working\"}"]);
    // the agent is gone: the edge hears it once, and a timer that it lets run on is there after a new start too
    assert_eq!(s.left(|pid| pid == 3).collect::<Vec<_>>(), ["bye timer", "bye agent"]);
    assert_eq!(s.left(|pid| pid == 3).count(), 0);
    assert_eq!((s.of("changed"), s.of("timer"), s.of("nothing")), (Some(3), Some(0), None));
    s.over("timer");
    s.say(3, "changed", "changed");
    assert_eq!(s.again().collect::<Vec<_>>(), ["say agent {\"w\":\"Working\"}"]);
    (0..60).for_each(|k| s.say(1, &format!("k{k}"), &format!("k{k} x")));
    assert_eq!(s.again().count(), 24);
}

/// Something from the OS Store that is only tried goes when the phone is locked, whichever application is in front by then: whoever said it (Home)
/// is told once each time the phone is put away, and nobody is when nothing is tried.
#[test]
fn whoever_lets_something_be_tried_hears_that_the_phone_was_put_away() {
    let mut s = Said::default();
    s.say(7, "agent", "agent {\"w\":\"Thinking\"}");
    assert_eq!((s.put_away(false), s.put_away(true), s.put_away(false)), (None, None, None), "nothing is tried");
    s.say(3, "try", "try {\"t\":\"Card\"}");
    assert_eq!(s.put_away(false), None, "it is in somebody's hand");
    assert_eq!((s.put_away(true), s.put_away(true)), (Some("try lock"), None), "once, as it is put away");
    // it was put back, and something else is tried after the phone was taken up again
    s.say(3, "try", "try");
    assert_eq!((s.put_away(false), s.put_away(true), s.put_away(false)), (None, None, None));
    s.say(3, "try", "try {\"t\":\"Loop\"}");
    assert_eq!((s.put_away(true), s.of("try")), (Some("try lock"), Some(3)), "it stands there until whoever said it takes it back");
}

#[test]
fn news_of_the_same_thing_is_the_newest_and_notes_all_stay() {
    let mut n = News::default();
    for l in ["volume 4 15", "say agent {\"w\":\"Thinking\"}", "note /apps/bitchat behind Bitchat\tHi", "volume 5 15", "say timer 1", "say agent", "note /apps/bitchat behind Bitchat\tAre you there"] {
        n.add(l.into());
    }
    assert_eq!(n.take(), "note /apps/bitchat behind Bitchat\tHi\nvolume 5 15\nsay timer 1\nsay agent\nnote /apps/bitchat behind Bitchat\tAre you there\n");
    assert_eq!(n.take(), "");
    (0..100).for_each(|k| n.add(format!("note a behind A\t{k}")));
    let left = n.take();
    assert!(left.lines().count() == 48 && left.ends_with("\t99\n"));
}

/// The volume's keys, as Audio says them (services/audio/keys.rs) and the edge hears them: that one is down as soon as it is, for how long with every step it goes on, and once when it is let go of. A slider somewhere is
/// none of them, and what was pressed while nobody saw the glass is over by the time somebody does.
#[test]
fn the_edge_hears_which_key_of_the_volume_is_down() {
    let mut v = Volume::default();
    let mut hears = |level, presses, key| v.hears(level, 15, presses, key).unwrap_or_default();
    assert_eq!(hears(8, 0, None), "", "how it is when it is first asked is no news");
    assert_eq!((hears(9, 0, None), hears(9, 0, None)), ("volume 9 15".into(), String::new()), "a slider in the app in front");
    // held: as it is pressed, with each step, and as it is let go of
    assert_eq!(hears(10, 1, Some((1, 14))), "volume 10 15 key up 14");
    assert_eq!((hears(10, 1, Some((1, 30))), hears(11, 1, Some((1, 290)))), (String::new(), "volume 11 15 key up 290".into()));
    assert_eq!((hears(11, 1, None), hears(11, 1, None)), ("volume 11 15 key".into(), String::new()));
    // pressed so shortly that nobody saw it down; and at its loudest, where nothing gets any louder
    assert_eq!((hears(12, 2, None), hears(15, 2, None), hears(15, 3, None)), ("volume 12 15 key".into(), "volume 15 15".into(), "volume 15 15 key".into()));
    assert_eq!((hears(15, 4, Some((1, 20))), hears(15, 4, Some((1, 1900))), hears(15, 4, None)), ("volume 15 15 key up 20".into(), String::new(), "volume 15 15 key".into()));
    // the last step and the key let go of between two looks; and from one key to the other
    assert_eq!((hears(14, 5, Some((-1, 3))), hears(13, 5, None)), ("volume 14 15 key down 3".into(), "volume 13 15 key".into()));
    assert_eq!((hears(12, 6, Some((-1, 9))), hears(13, 7, Some((1, 2)))), ("volume 12 15 key down 9".into(), "volume 13 15 key up 2".into()));
    // the phone was locked, and somebody pressed and pressed: how loud it is is told, and nothing comes out for it
    v.unseen();
    let mut hears = |level, presses, key| v.hears(level, 15, presses, key).unwrap_or_default();
    assert_eq!((hears(6, 30, None), hears(6, 30, None)), ("volume 6 15".into(), String::new()));
    v.unseen();
    assert_eq!(v.hears(6, 15, 31, None), None);
    // a key that is still held then is heard of when it goes on
    v.unseen();
    let mut hears = |level, presses, key| v.hears(level, 15, presses, key).unwrap_or_default();
    assert_eq!((hears(7, 32, Some((1, 900))), hears(8, 32, Some((1, 1000))), hears(8, 32, None)), ("volume 7 15".into(), "volume 8 15 key up 1000".into(), "volume 8 15 key".into()));
}

/// Home, pulled down past its top, gives its finger to the edge: all of its way from there on, and at a flick, when the finger
/// is gone before Home has seen what it was, that it let go too.
#[test]
fn the_finger_that_pulls_home_down_is_the_edge_s_with_all_of_its_way() {
    use Step::*;
    let mut t = Trail::default();
    assert!(t.pulled(0, 5).is_empty(), "no finger");
    t.down(1_000, 200, 900);
    t.moved(9_000, 201, 912);
    t.moved(17_000, 203, 940);
    assert_eq!(t.pulled(900, 20_000), [Down(1_000, 200, 0), Move(9_000, 201, 12), Move(17_000, 203, 40)]);
    assert!(t.pulled(900, 20_000).is_empty(), "given once");
    // Home was scrolled: only the way past its top counts
    t.down(1_000, 200, 500);
    t.moved(9_000, 200, 700);
    t.moved(17_000, 200, 830);
    assert_eq!(t.pulled(800, 20_000), [Down(1_000, 200, 0), Move(17_000, 200, 30)]);
    // a flick: its speed is that of its own times, however late it is looked at
    t.down(1_000, 200, 900);
    (1..=5).for_each(|i| t.moved(1_000 + i * 16_000, 200, 900 + i as i32 * 50));
    t.up(90_000);
    let way = t.pulled(900, 130_000);
    assert_eq!((way.len(), way[5], way[6]), (7, Move(81_000, 200, 250), Up(90_000, 200, 250)));
    // long after it lifted it is not that finger any more
    t.down(1_000, 200, 900);
    t.moved(9_000, 200, 1000);
    t.up(10_000);
    assert!(t.pulled(900, 600_000).is_empty());
    // a slow finger: where it began and the last of its way are kept
    t.down(0, 200, 900);
    (1..200).for_each(|i| t.moved(i * 8_000, 200, 900 + i as i32));
    let way = t.pulled(900, 1_600_000);
    assert_eq!((way.len(), way[0], way[31]), (32, Down(0, 200, 0), Move(1_592_000, 200, 199)));
}

/// The control center turns the pages dark: what is in front and Home behind it both hear of it, and whoever did it does not.
#[test]
fn another_look_is_seen_at_once() {
    use crate::open::sysui::who_sees_the_look as who;
    let (home, app, edge) = (1, 4, 2);
    assert_eq!(who(edge, Some(app), Some(home)), [Some(home), Some(app)]);
    assert_eq!(who(edge, Some(home), Some(home)), [Some(home), None], "Home once, as Home knows it");
    assert_eq!(who(app, Some(app), Some(home)), [Some(home), None], "Settings did it itself");
    assert_eq!(who(home, Some(home), Some(home)), [None, None]);
    assert_eq!(who(edge, None, None), [None, None]);
    // and whoever wears it too has nothing to show until it has drawn itself in it
    use crate::open::sysui::wears_the_look as wears;
    assert!(["settings", "myviolet", "store", "osstore", "missions", "arcade"].iter().all(|a| wears(&format!("/apps/{a}"))));
    assert!(!wears("/apps/music") && !wears("/apps/agent"), "the one is light and the other black, whatever the look");
}

/// Violet looks: the blur is said in three words of a frame, and only where it was and where it is the screen is composed again.
#[test]
fn where_the_blur_was_and_where_it_is_is_composed_again() {
    let word = "88 256 2 60 0 660 114 0";
    let at = |fog: &str| place(&format!("{word} {fog}")).unwrap();
    let own = [320, 40, 400, 60];
    let (still, above, first, then) = (at("0 0 0"), at("-640 1024 78"), at("-300 1024 78"), at("-260 1024 78"));
    assert_eq!((still.fog, above.fog), (None, Some(Fog { at: -640, deep: 1024, milk: 78 })));
    // it is said while it is still beside the page: nothing of that is composed again for it
    assert_eq!(above.touched(&still, own), own);
    assert_eq!(first.touched(&above, own), [0, 0, 720, 340]);
    assert_eq!(then.touched(&first, own), [0, 0, 720, 380]);
    assert_eq!(then.touched(&then, own), own);
    assert_eq!(at("1500 1024 78").touched(&at("1400 1024 78"), own), [0, 40, 720, 1600]);
    assert_eq!(at("1500 1024 78").touched(&at("1400 1024 78"), [0; 4]), [0, 760, 720, 1600], "nothing of the edge itself has changed");
    assert_eq!(still.touched(&at("2239 1024 78"), own), [0, 40, 720, 1600], "and where it was last the page is laid once more");
    // all of the page alike
    let all = format!("{} 300 20", i32::MIN);
    assert_eq!(at(&all).touched(&still, own), [0, 0, 720, 1600]);
    // what is no blur is none, and what is too much of one is not
    assert_eq!((at("90 -4 3").fog, at("90 0 9").fog), (None, None));
    assert_eq!(at("90 9999 999").fog, Some(Fog { at: 90, deep: 1024, milk: 256 }));
}

/// A page of fine upright strokes, dark on white: how sharp a row of it is depends on nothing but how it is laid.
fn print() -> Vec<u32> {
    (0..W * H).map(|i| if i % W / 5 % 4 == 0 { 0xff10_1010 } else { 0xffff_ffff }).collect()
}
fn hazed(page: &[u32], fog: Fog) -> Vec<u32> {
    let mut haze = Haze::default();
    let mut calls = 0;
    while !haze.ready() {
        haze.reads(&Flat { px: page, w: W }, (7, 1));
        calls += 1;
        assert!(calls <= 12, "it is read in a few parts, before the blur comes");
    }
    let mut px = page.to_vec();
    for (y, row) in px.chunks_exact_mut(W).enumerate() {
        if (fog.rows()[0]..fog.rows()[1]).contains(&(y as u32)) {
            haze.lay(&fog, y, 0, row);
        }
    }
    px
}

/// The blur has no edge: beside it every pixel is the page's, towards its middle the print gets softer from row to row until none of it is
/// left, and nowhere is there a line.
#[test]
fn the_blur_has_no_edge() {
    let page = print();
    let px = hazed(&page, Fog { at: 800, deep: Fog::DEEP, milk: 0 });
    // how far apart the lightest and the darkest of a stretch of a row are
    let print = |y: usize| {
        let row = &px[y * W + 200..y * W + 520];
        row.iter().map(|p| p & 255).max().unwrap() - row.iter().map(|p| p & 255).min().unwrap()
    };
    assert!(px[..160 * W] == page[..160 * W] && px[1440 * W..] == page[1440 * W..], "beside it the page is as it is");
    assert!(print(170) > 220 && print(800) < 12, "sharp at its end, and nothing to read in its middle: {} {}", print(170), print(800));
    let way: Vec<u32> = (160..=800).map(print).collect();
    let most = way.windows(2).map(|w| w[0].abs_diff(w[1])).max().unwrap();
    assert!(most <= 14, "from one row to the next the print changes by {most} of 255");
    assert!(way.windows(2).all(|w| w[1] <= w[0] + 2), "softer and softer: {way:?}");
    // both sides alike, and no colour of its own
    assert!((0..640).all(|d| print(800 - d).abs_diff(print(799 + d)) <= 24));
    assert!(px.iter().all(|p| p >> 24 == 255 && (p & 255) == (p >> 8 & 255) && (p & 255) == (p >> 16 & 255)));
}

/// With its milk the page gets lighter towards the middle and no row jumps; a dark page keeps its dark; the whole page alike is one breath;
/// a part of a row is that part of the whole; and before it is read the page stays as it is.
#[test]
fn milk_a_breath_and_a_part_of_a_row() {
    let grey = vec![0xff80_8080u32; W * H];
    let px = hazed(&grey, Fog { at: 800, deep: Fog::DEEP, milk: 78 });
    let tone = |y: usize| px[y * W + 360] & 255;
    assert!((0..H).all(|y| px[y * W..][..W].iter().all(|p| *p == px[y * W])), "in every row it is even");
    assert_eq!((tone(100), tone(800)), (128, 128 + 127 * 78 / 256));
    assert!((160..800).all(|y| (0..=1).contains(&(tone(y + 1) as i32 - tone(y) as i32))), "a little lighter, row by row");
    let dark = vec![0xff00_0000u32; W * H];
    assert!(hazed(&dark, Fog { at: 800, deep: Fog::DEEP, milk: 0 }) == dark);
    let page = print();
    let breath = hazed(&page, Fog { at: Fog::ALL, deep: 700, milk: 0 });
    let print = |y: usize| breath[y * W + 200..y * W + 520].iter().map(|p| p & 255).fold((255, 0), |(a, b), v| (a.min(v), b.max(v)));
    let all: Vec<u32> = (20..H - 20).map(|y| print(y).1 - print(y).0).collect();
    assert!(all.iter().all(|d| *d < 60), "all of the page: {:?}", all.iter().max());
    // laid in parts it is the same
    let mut haze = Haze::default();
    let mut row = page[500 * W..501 * W].to_vec();
    haze.lay(&Fog { at: 700, deep: 1024, milk: 40 }, 500, 0, &mut row);
    assert!(row == page[500 * W..501 * W], "nothing is laid before the page is read");
    (0..12).for_each(|_| haze.reads(&Flat { px: &page, w: W }, (7, 1)));
    let fog = Fog { at: 700, deep: 1024, milk: 40 };
    let mut whole = row.clone();
    haze.lay(&fog, 500, 0, &mut whole);
    for (a, b) in [(0, 100), (100, 333), (333, 720)] {
        haze.lay(&fog, 500, a, &mut row[a..b]);
    }
    assert!(row == whole);
    // another application in front: nothing of the first one is laid over it
    haze.reads(&Flat { px: &grey, w: W }, (8, 1));
    assert!(!haze.ready());
}
