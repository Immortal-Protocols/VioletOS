use super::super::tests::Run;
use super::*;

/// The words of a talk (pen.rs `spoken`), and how high their middle stands on these pictures (points).
fn spoken() -> Style {
    Style { mono: false, size: 24.0, line: 30.0, weight: 300, tracking_em: -0.01, uppercase: false }
}
const WIDE: f32 = 312.0;
const MIDDLE: f32 = 100.0;
const TEXT: &str = "A tide table for your beach, with a curve of the day. I will build it now, it takes about four minutes. Shall it also wake you before high water? It rings half an hour before, and only when you are near the sea.";

fn run() -> Run {
    let mut w = Words::new(spoken(), WIDE);
    w.set_centred(3);
    Run::new(w)
}
fn page(r: &Run) -> Canvas {
    let mut cv = Canvas::new(720, 400);
    r.w.draw(&mut cv, &r.f, 24.0, MIDDLE, 0xFFFF_FFFF, 1.0);
    cv
}
fn rest(r: &mut Run) {
    for n in 0.. {
        assert!(n < 1500, "it never rests");
        if !r.go(16) {
            return;
        }
    }
}
/// What is written in each line that is there now.
fn lines(r: &Run) -> Vec<String> {
    r.w.rows.iter().filter(|row| row.turn == 0 && r.w.words[row.from].began.is_some()).map(|row| row.text.clone()).collect()
}
/// At rest: up to three lines, each in the middle, all of them about the middle of the page, and dot for dot what a label draws there.
fn stands(r: &Run, what: &str) {
    let all: Vec<&Row> = r.w.rows.iter().filter(|row| row.turn == 0).collect();
    assert!((1..=3).contains(&all.len()) && r.w.stirs().is_none(), "{what}: {}", all.len());
    let mut set = Canvas::new(720, 400);
    for (n, row) in all.iter().enumerate() {
        let wide = r.f.width(spoken(), &row.text);
        let x = snap((WIDE - wide) / 2.0);
        assert!((row.x.value - x).abs() < 1e-3, "{what}: {} for {x}", row.x.value);
        r.f.label(&mut set, spoken(), &row.text, 24.0 + x, MIDDLE + 30.0 * (n as f32 - all.len() as f32 / 2.0), 0xFFFF_FFFF);
    }
    assert!(page(r).px[..] == set.px[..], "{what}: not one dot differs");
}
/// The middle of the light in these rows (device pixels), and how much of it there is.
fn light(cv: &Canvas, y: std::ops::Range<usize>) -> (f64, f64, f64) {
    let (mut all, mut x, mut h) = (0.0, 0.0, 0.0);
    for v in y {
        for u in 0..720 {
            let l = f64::from(cv.px[v * 720 + u] & 255);
            (all, x, h) = (all + l, x + l * u as f64, h + l * v as f64);
        }
    }
    (x / all.max(1.0), h / all.max(1.0), all)
}

/// Word after word, each when the one before has come to rest, and all at once: whatever stands there at the end stands in the middle.
#[test]
fn every_line_stands_in_the_middle_and_all_of_them_about_it() {
    let all: Vec<&str> = TEXT.split(' ').collect();
    let mut r = run();
    for n in 1..=all.len() {
        r.say(&all[..n].join(" "));
        rest(&mut r);
        stands(&r, &format!("{n} words"));
    }
    let slowly = lines(&r);
    let mut r = run();
    r.say(TEXT);
    rest(&mut r);
    stands(&r, "all at once");
    assert_eq!(lines(&r), slowly);
    // (whoever comes back to the page finds them as they stood)
    let mut r = run();
    r.say(TEXT);
    r.w.settle();
    stands(&r, "come back to");
    assert_eq!(lines(&r), slowly);
}

/// As a voice says it: a line that is there gets longer to both sides, evenly, never back and forth and never by a whole pixel at once where it went slowly before; what stands in it keeps its distances; and no word goes from one line to another.
#[test]
fn a_line_glides_as_the_next_word_comes() {
    let all: Vec<&str> = TEXT.split(' ').collect();
    let mut r = run();
    r.say(all[0]);
    rest(&mut r);
    let mut stood = lines(&r);
    let (mut was, mut speed) = (r.w.rows[0].x.value, 0.0f32);
    for n in 2..=5 {
        r.say(&all[..n].join(" "));
        for i in 0..18 {
            r.go(16);
            let is = r.w.rows[0].x.value;
            assert!(is <= was + 1e-3, "word {n}, picture {i}: back from {was} to {is}");
            assert!((was - is - speed).abs() < 0.9, "word {n}, picture {i}: {speed} and then {}", was - is);
            (speed, was) = (was - is, is);
        }
    }
    for n in 6..=all.len() {
        r.say(&all[..n].join(" "));
        for _ in 0..18 {
            r.go(16);
            let is = lines(&r);
            // (the same lines, the last of them longer, or one more; or the first of the next, or none yet)
            if is.is_empty() {
                stood = is;
                continue;
            }
            let same = is.iter().zip(&stood).take_while(|(a, b)| a == b).count();
            assert!(same + 1 >= stood.len() || is.len() == 1, "{stood:?}, {is:?}");
            assert!(same == stood.len() || is[same].starts_with(&stood[same]) || is.len() == 1, "{stood:?}, {is:?}");
            stood = is;
        }
    }
}

/// What is seen of it goes as smoothly as it is worked out: the middle of the light of a line that is pushed goes on by a part of a pixel with every picture, and is where the numbers say.
#[test]
fn no_letter_takes_a_pixel_at_once() {
    let mut r = run();
    r.say("A tide table");
    rest(&mut r);
    let at = light(&page(&r), 0..400).0 - f64::from(r.w.rows[0].x.value * SCALE);
    // (the words that come are dark: only what stood there is looked at)
    let begin = r.now();
    r.say("A tide table for you");
    for n in 0..60 {
        r.ms += 16;
        let _ = r.w.step(begin + Duration::from_millis(16 * (n + 1)));
        let mut own = Words::new(spoken(), WIDE);
        own.set_centred(3);
        (own.words, own.rows, own.rise, own.now) = (r.w.words[..3].to_vec(), r.w.rows.clone(), r.w.rise, r.w.now);
        own.rows[0].to = 3;
        let mut cv = Canvas::new(720, 400);
        own.draw(&mut cv, &r.f, 24.0, MIDDLE, 0xFFFF_FFFF, 1.0);
        let off = light(&cv, 0..400).0 - f64::from(r.w.rows[0].x.value * SCALE) - at;
        assert!(off.abs() < 0.05, "picture {n}: {off}");
    }
}

/// One line more: those there are go up by half of its room, on one way and with the new one under them, and no line ever lies on another.
#[test]
fn a_line_more_and_they_make_room_as_one_body() {
    let mut r = run();
    r.say("A tide table for your beach,");
    rest(&mut r);
    r.say("A tide table for your beach, with a curve of the day");
    let mut was = r.w.rise.value;
    assert_eq!(was, 0.5);
    for n in 0..60 {
        r.go(16);
        let is = r.w.rise.value;
        assert!(is >= was - 1e-4 && is - was < 0.06, "picture {n}: {was}, {is}");
        assert!(r.w.rows.windows(2).all(|w| w[1].y.value - w[0].y.value == 1.0));
        was = is;
    }
    assert_eq!(was, 1.0);
    stands(&r, "two lines");
}

/// Three lines are full and a word comes: all of them go up by half a line and are gone in a quarter of a second, and the word stands alone in the middle. Never are both there to be read.
#[test]
fn three_lines_and_then_the_next() {
    let mut r = run();
    let all: Vec<&str> = TEXT.split(' ').collect();
    let full = (1..all.len()).find(|n| {
        r.say(&all[..*n].join(" "));
        rest(&mut r);
        r.w.turned > 0
    }).unwrap() - 1;
    let mut r = run();
    r.say(&all[..full].join(" "));
    rest(&mut r);
    // (there was time to read them)
    r.ms += 4_000;
    assert_eq!(lines(&r).len(), 3);
    let (whole, stood) = (light(&page(&r), 0..400), lines(&r));
    r.say(&all[..full + 1].join(" "));
    let (mut left, mut up, mut new) = (whole.2, whole.1, None);
    for n in 1..60 {
        r.go(16);
        let old = !r.w.old.is_empty();
        let seen = light(&page(&r), 0..400);
        if new.is_none() && r.w.words[full].began.is_some() {
            new = Some(n);
            assert!(seen.2 < whole.2 * 0.16, "picture {n}: {} of {} is still there as the next word begins", seen.2, whole.2);
        }
        if old && new.is_none() {
            assert!(seen.2 <= left && seen.1 <= up + 0.02, "picture {n}: only paler, and only up");
            assert!(whole.1 - seen.1 <= 30.5, "picture {n}: by half a line");
            (left, up) = (seen.2, seen.1);
        }
        assert!(n < 17 || !old, "gone in a quarter of a second");
    }
    assert!((10..=12).contains(&new.unwrap()), "{new:?}");
    assert_eq!(lines(&r), [all[full]]);
    assert_ne!(lines(&r), stood);
    stands(&r, "the next");
}

/// A long answer that is there at once: every three lines of it stand as long as it takes to read them.
#[test]
fn what_is_there_at_once_can_be_read() {
    let mut r = run();
    r.say(TEXT);
    let (mut since, mut turned, mut turns) = (0u64, 0, 0);
    for _ in 0..1200 {
        r.go(16);
        if r.w.turned != turned {
            let words = (r.w.turned - turned) as u64;
            assert!(r.ms - since >= 195 * words && r.ms - since < 240 * words + 400, "{words} words for {} ms", r.ms - since);
            (since, turned, turns) = (r.ms, r.w.turned, turns + 1);
        }
    }
    assert!(turns >= 2 && !r.w.moving());
}

/// A sentence that ends in the last line is the last thing there: a new one is not begun beside it. One that ends before that goes on in its line.
#[test]
fn a_new_sentence_does_not_begin_in_what_is_left() {
    let mut r = run();
    let first = "It is ready. I put it on the first page, beside the clock, where you see it.";
    r.say(first);
    rest(&mut r);
    assert!(lines(&r).len() == 3 && lines(&r)[0].starts_with("It is ready. I"), "{:?}", lines(&r));
    r.say(&format!("{first} Try it."));
    assert!(r.f.width(spoken(), &format!("{} Try", lines(&r)[2])) < WIDE, "there is room for it");
    rest(&mut r);
    assert_eq!(lines(&r), ["Try it."]);
    // (and what is no end of a sentence is none)
    for (word, is) in [("day.", true), ("water?", true), ("now!\u{201D}", true), ("so\u{2026}", true), ("so...", true), ("3.", false), ("z.B.", false), ("Dr.", false), ("Nr.", false), ("beach,", false), ("it.", true), ("12.30", false)] {
        assert_eq!(ends(word), is, "{word}");
    }
}

/// What is understood in the end is written another way, with capitals and stops: nothing that stands there goes for it, wherever a sentence ends by then, and what went before is not asked again.
#[test]
fn what_is_understood_later_moves_nothing_that_stands() {
    let mut r = run();
    let all = "make me an app that shows when the tide comes in at my beach it should ring twice before";
    for n in 1..=all.split(' ').count() {
        let said: Vec<&str> = all.split(' ').take(n).collect();
        r.hear(&said[..n.saturating_sub(2)].join(" "), &said[n.saturating_sub(2)..].join(" "));
        rest(&mut r);
    }
    let (stood, turned) = (lines(&r), r.w.turned);
    r.say("Make me an app that shows when the tide comes in at my beach. It should ring twice before.");
    assert!(r.w.turned == turned && r.w.old.is_empty(), "nothing went");
    rest(&mut r);
    assert_eq!(lines(&r).len(), stood.len());
    assert!(lines(&r).iter().zip(&stood).all(|(a, b)| a.split(' ').count() == b.split(' ').count()), "{stood:?}: {:?}", lines(&r));
    stands(&r, "understood");
    // (and as a letter becomes a capital nothing of the line is ever paler than it was)
    let mut r = run();
    r.say("make it darker");
    rest(&mut r);
    let before = light(&page(&r), 0..400).2;
    r.say("Make it darker.");
    for n in 0..20 {
        r.go(16);
        assert!(light(&page(&r), 0..400).2 > before * 0.98, "picture {n}");
    }
    rest(&mut r);
    stands(&r, "a capital");
    // a word more in what has gone: what stands there is the same still
    let mut r = run();
    r.say(TEXT);
    rest(&mut r);
    let stood = lines(&r);
    let was = page(&r).px.to_vec();
    r.say(&TEXT.replace("A tide table", "A good tide table"));
    r.go(16);
    assert!(lines(&r) == stood && page(&r).px[..] == was[..]);
    // and all of it another one, and shorter: it stands there from its first word on
    r.say("A boat");
    rest(&mut r);
    assert_eq!(lines(&r), ["A boat"]);
    stands(&r, "another one");
}

/// Words that are wider than a line, numbers, a list, German, and one that has no end: every one of them stands within the page, and all of it is said.
#[test]
fn whatever_is_said_has_its_place() {
    let all = [
        ("Die Donaudampfschifffahrtsgesellschaftskapit\u{e4}nsm\u{fc}tze liegt auf dem Tisch.", "Donaudampfschifffahrtsgesellschaftskapit\u{e4}nsm\u{fc}tze"),
        ("It is at https://example.com/tides/north-sea/today/high-water-and-low-water?beach=near", "https://example.com/tides/north-sea/today/high-water-and-low-water?beach=near"),
        ("1. Milk\n2. Bread, two of them, and the dark one if they have it\n3. Apples", "Bread,"),
        ("3.141592653589793238462643383279502884197169399375105820974944592307816406286", "3.14159"),
        ("Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "Aaaa"),
        ("Ja.", "Ja."),
    ];
    for (text, long) in all {
        let mut r = run();
        r.say(text);
        let said: String = r.w.words.iter().map(|w| w.text.trim_end_matches('-')).collect();
        assert!(said.contains(&long.replace('-', "")) || said.replace('-', "").contains(&long.replace('-', "")), "{said}");
        for _ in 0..1200 {
            r.go(16);
            for row in r.w.rows.iter().filter(|row| row.turn == 0) {
                assert!(r.f.width(spoken(), &row.text) <= WIDE && row.x.value >= 0.0, "{}", row.text);
            }
        }
        stands(&r, text);
    }
    // a voice says all of a long word at once, and no more than she has said
    let mut r = run();
    r.w.until(2);
    r.say(all[0].0);
    rest(&mut r);
    let said = |r: &Run| r.w.words[r.w.count().1 - 1].text.clone();
    assert!(said(&r).ends_with("tze"), "{}", said(&r));
    r.w.until(3);
    rest(&mut r);
    assert_eq!(said(&r), "liegt");
}

/// Somebody else speaks: all of it goes as at a turn, and what is said next begins alone.
#[test]
fn all_of_it_goes_as_one() {
    let mut r = run();
    r.say("A tide table for your beach, with a curve");
    rest(&mut r);
    r.w.leave(r.now());
    assert!(r.w.is_empty() && r.w.moving());
    r.say("Yes");
    rest(&mut r);
    assert_eq!(lines(&r), ["Yes"]);
    stands(&r, "the answer");
    // and in the middle of a movement it stands at once for whoever does not want any
    r.say(TEXT);
    r.go(400);
    r.w.still();
    assert!(r.w.old.is_empty() && !r.w.rise.moving() && r.w.rows.iter().all(|row| !row.x.moving()));
    r.w.set_centred(0);
    assert!(r.w.is_empty());
}
