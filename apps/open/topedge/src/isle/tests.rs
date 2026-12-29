use super::*;

fn opened(steps: usize) -> Isle {
    let all: Vec<(String, Step)> = (0..steps).map(|i| (format!("Step {i}"), if i == 0 { Step::Done } else if i == 1 { Step::Now } else { Step::Next })).collect();
    let all: Vec<(&str, Step)> = all.iter().map(|(w, s)| (w.as_str(), *s)).collect();
    let mut isle = Isle::default();
    isle.says(&Say::note("Birdsong", "Violet makes it").share(30, "Building").steps(&all), (WORD.w, WORD.h), &Typography::load());
    isle
}
const WORD: Shape = Shape { x: HALF_W, w: 101.0, h: 44.0, r: 22.0, k: 28.0 };

/// One shape all the way: it begins as the word's own and gets wider and lower together, neither before the other, and nothing of it ever jumps. At the end it is the card a question stands in, 28 from the glass. Up is down backwards.
#[test]
fn it_is_one_shape_from_the_word_to_the_card() {
    let mut isle = opened(4);
    assert_eq!(isle.shape(WORD), WORD);
    let way = isle.way();
    let (mut was, mut was_size) = (WORD, 0.0);
    let mut down = Vec::new();
    for i in 1..=way as i32 {
        isle.follows(0.0, i as f32);
        let s = isle.shape(WORD);
        // (the finger has it: its lowest point goes one to one)
        assert!((s.h - 44.0 - i as f32).abs() < 0.01, "{i}: {}", s.h);
        assert!(s.w > was.w && s.w - was.w < 0.6 && s.h > was.h, "{i}: from {was:?} to {s:?}");
        let (wide, low) = ((s.w - WORD.w) / (CARD.w - WORD.w), i as f32 / way);
        assert!((wide - low).abs() < 0.04, "{i}: {wide} of its width at {low} of its depth");
        // what stands in it goes with the black: as large as the room for it, about its middle, and never beside it
        if let Some(by) = isle.by(&s) {
            assert!(by.size >= was_size, "{i}: {by:?}");
            assert!(by.size < 0.02 || by.to(IN, 0) > s.x - s.w && by.to(isle.full.value - UNDER, 1) < s.h && by.to(FIRST, 1) >= 43.7, "{i}: {by:?}");
            was_size = by.size;
        } else {
            assert!(i as f32 > 0.97 * way, "{i}");
        }
        was = s;
        down.push(s);
    }
    for i in (1..=way as i32).rev() {
        isle.follows(0.0, i as f32);
        assert_eq!(isle.shape(WORD), down[i as usize - 1]);
    }
    isle.goes(true, 0.0, true);
    let s = isle.shape(WORD);
    assert_eq!((s, isle.by(&s)), (Shape { h: isle.full.value, ..CARD }, None));
}

/// A step has as many lines as it needs, and nothing of it is left out; those under it stand so much lower, and there is as much under the last line whatever that is. (Only what is longer than any step is ends with an ellipsis, on
/// its third line.)
#[test]
fn a_long_step_has_more_lines() {
    let f = Typography::load();
    let long = "Choose one die or two, and keep that for the next time";
    let longer = format!("{long}, whoever throws it and wherever");
    let endless = format!("{longer} it falls down, as long as somebody plays with them and nobody is asleep");
    let mut isle = Isle::default();
    isle.says(&Say::note("Dice", "").share(30, "Building").steps(&[("One", Step::Done), (long, Step::Now), (&longer, Step::Next), (&endless, Step::Next)]), (WORD.w, WORD.h), &f);
    assert_eq!(isle.steps.iter().map(|s| s.lines.len()).collect::<Vec<_>>(), [1, 2, 3, 3]);
    assert!(isle.steps[1].lines.join(" ") == long && isle.steps[2].lines.join(" ") == longer);
    assert!(isle.steps[3].lines[2].ends_with('…') && isle.steps.iter().flat_map(|s| &s.lines).all(|l| f.width(T14, l) <= ROOM), "{:?}", isle.steps[3].lines);
    assert_eq!(isle.rows().map(|r| r.0).collect::<Vec<_>>(), [56.0, 92.0, 148.0, 224.0]);
    assert_eq!(isle.full.value, 224.0 + 60.0 + UNDER);
    // (one word that never ends; and as much as there can be has room in its picture)
    assert_eq!(lines_of(&f, &"a".repeat(200)).len(), 1);
    let all: Vec<(&str, Step)> = vec![(endless.as_str(), Step::Next); MOST + 2];
    isle.says(&Say::note("Dice", "").share(30, "Building").steps(&all), (WORD.w, WORD.h), &f);
    assert!(isle.steps.len() == MOST && isle.full.value * SCALE <= ROWS as f32);
}

/// Let go it goes on by itself, at the hand's speed, and does not swing; caught on its way it is where it is. At the end it is the word again, and nothing of it moves.
#[test]
fn let_go_it_opens_or_closes_and_does_not_swing() {
    for (from, speed, opens) in [(45.0, 900.0, true), (45.0, 0.0, false), (120.0, 0.0, true), (120.0, -1200.0, false), (145.0, 300.0, true)] {
        let mut isle = opened(4);
        isle.follows(0.0, from);
        assert_eq!(isle.lets_go(speed), opens, "{from} {speed}");
        let (mut was, mut frames) = (isle.at(), 0);
        while isle.moving() {
            isle.step(1.0 / 60.0);
            let now = isle.at();
            assert!(if opens { now >= was - 0.02 && now < 1.06 } else { now <= was + 0.09 && now >= 0.0 }, "{from} {speed}: {now} after {was}");
            assert!((now - was).abs() < 0.12, "{from} {speed}: {now} after {was}");
            (was, frames) = (now, frames + 1);
            assert!(frames < 90);
        }
        assert_eq!((isle.at(), isle.is()), if opens { (1.0, true) } else { (0.0, false) });
        assert!(opens || isle.shape(WORD) == WORD);
    }
}

/// A step that is done gets its check while one looks, and one more step makes all of it longer, softly.
#[test]
fn a_step_is_ticked_off_where_it_stands() {
    let mut isle = opened(2);
    isle.goes(true, 0.0, true);
    let full = isle.full.value;
    isle.says(&Say::note("Birdsong", "").share(60, "Building").steps(&[("Step 0", Step::Done), ("Step 1", Step::Done), ("Step 2", Step::Now)]), (WORD.w, WORD.h), &Typography::load());
    assert!(isle.steps[0].done.value == 1.0 && isle.steps[1].done.value == 0.0 && isle.full.value == full && isle.moving());
    (0..60).for_each(|_| isle.step(1.0 / 60.0));
    assert!(isle.steps[1].done.value == 1.0 && isle.full.value == full + LINE + APART && !isle.moving());
    assert_eq!([isle.hit(SIGN, 20.0), isle.hit(80.0, 90.0), isle.hit(80.0, isle.full.value + 9.0), isle.hit(20.0, 120.0)], [Hit::Ring, Hit::Within, Hit::Beside, Hit::Beside]);
}
