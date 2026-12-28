use super::*;

/// In the middle: every line that rests stands in the middle of the page, however many of its words are there; a word that comes moves nothing against anything else in its line, the line glides, by a few pixels a picture, and never back; and at rest
/// it is what a label draws there. From the left nothing of all that is another than it was.
#[test]
fn in_the_middle_a_line_glides_and_stands() {
    let f = Typography::load();
    let mut w = Words::new(thin(), 312.0).window(9);
    w.set_middle(true);
    let all: Vec<&str> = TEXT.split(' ').collect();
    let (begin, mut ms) = (Instant::now(), 0u64);
    let place = |w: &Words, n: usize| w.rows[n].x.value;
    for n in 1..=all.len() {
        w.say(&f, &all[..n].join(" "), begin + Duration::from_millis(ms));
        let (row, was) = (w.rows.len() - 1, w.rows.last().map(|r| (r.placed, r.x.value)).unwrap());
        let mut last = was.1;
        for i in 0..90 {
            ms += 16;
            let moves = w.step(begin + Duration::from_millis(ms));
            let is = place(&w, row);
            if was.0 {
                assert!(is <= last + 1e-3 && last - is < 6.0, "word {n}, picture {i}: from {last} to {is}");
            }
            last = is;
            if !moves {
                break;
            }
            assert!(i < 88, "word {n} never rests");
        }
        for r in &w.rows {
            let (l, wide) = (r.x.value, f.width(thin(), &r.text));
            assert!((l + wide / 2.0 - 156.0).abs() < 0.3 && (l * SCALE).fract() == 0.0, "word {n}: {l} for {wide}");
        }
    }
    assert!(w.rows.len() >= 3 && w.stirs().is_none());
    let picture = |draw: &dyn Fn(&mut Canvas)| {
        let mut cv = Canvas::new(720, 400);
        cv.fill(cv.bounds(), 0xFF00_0000);
        draw(&mut cv);
        cv.px.to_vec()
    };
    let labels = |cv: &mut Canvas| w.rows.iter().enumerate().for_each(|(n, r)| f.label(cv, thin(), &r.text, 24.0 + r.x.value, 10.0 + 34.0 * n as f32, 0xFFFF_FFFF));
    assert!(picture(&|cv| w.draw(cv, &f, 24.0, 10.0, 0xFFFF_FFFF, 1.0)) == picture(&labels));
    // a word that turns out to be another one goes from where it stood, and the others stay in their line
    w.say(&f, &TEXT.replace("today", "yesterday"), begin + Duration::from_millis(ms));
    assert!(w.gone.iter().all(|g| g.off == snap(w.rows[g.row].x.value)) && !w.gone.is_empty());
    w.set_middle(false);
    ms += 2000;
    w.step(begin + Duration::from_millis(ms));
    assert!(w.rows.iter().all(|r| r.x.value == 0.0 && !r.x.moving()));
}

fn thin() -> Style {
    Style { mono: false, size: 28.0, line: 34.0, weight: 300, tracking_em: -0.02, uppercase: false }
}
const TEXT: &str = "I found three pictures of the beach. Two of them are from last summer, and one is from today.";

struct Run {
    f: Typography,
    w: Words,
    begin: Instant,
    ms: u64,
}
impl Run {
    fn new(w: Words) -> Run {
        Run { f: Typography::load(), w, begin: crate::frame::time(), ms: 0 }
    }
    fn now(&self) -> Instant {
        self.begin + Duration::from_millis(self.ms)
    }
    fn go(&mut self, ms: u64) -> bool {
        self.ms += ms;
        self.w.step(self.now())
    }
    fn say(&mut self, text: &str) {
        self.w.say(&self.f, text, self.now())
    }
    fn hear(&mut self, sure: &str, unsure: &str) {
        self.w.hear(&self.f, sure, unsure, self.now())
    }
    fn page(&self) -> Canvas {
        let mut cv = Canvas::new(720, 700);
        self.w.draw(&mut cv, &self.f, 28.0, 40.0, 0xFFFF_FFFF, 1.0);
        cv
    }
}

/// What somebody dictates: every word is in its place from the first moment it is seen, whatever is understood of the sentence later, and nothing that stands is another one from
/// then on, not by one dot, as long as nothing before it gets longer or shorter.
#[test]
fn words_only_get_clear_and_never_move() {
    let written = Style { size: 16.0, line: 24.0, weight: 400, tracking_em: -0.006, ..thin() };
    let mut r = Run::new(Words::new(written, 296.0));
    // the columns of a line in which anything is seen
    let ink = |cv: &Canvas, line: usize| -> Vec<bool> {
        (0..720).map(|x| (0..46).any(|y| cv.px[(80 + 48 * line + y) * 720 + x] & 255 > 24)).collect()
    };
    let mut texts = vec!["Make".to_string()];
    for word in ["a", "tea", "timer", "that", "rings", "twice", "and", "runs", "down", "in", "the", "top", "hedge"] {
        texts.push(format!("{} {word}", texts.last().unwrap()));
    }
    let mut last: Option<Canvas> = None;
    for text in &texts {
        let stood = r.w.end(&r.f);
        r.hear(text, "");
        for n in 0..30 {
            r.go(16);
            let cv = r.page();
            if let Some(was) = &last {
                // (left of the word that comes, and in the lines over it; as far as that is out of focus it lies a little over the end of the one before)
                let line = (stood.1 / 24.0).round() as usize;
                let end = px(28.0 + stood.0 - 9.0).max(0) as usize;
                let own = |i: usize| (i / 720) < 80 + 48 * line - 24 || (i / 720) < 80 + 48 * line + 48 && i % 720 < end && r.w.end(&r.f).1 == stood.1;
                assert!(cv.px.iter().zip(was.px.iter()).enumerate().all(|(i, (a, b))| !own(i) || a == b), "{text}: something moved in picture {n}");
            }
            last = Some(cv);
        }
    }
    // the last word turns out to be another one, of another length: it gives way on the spot, and nothing else changes
    let before = last.unwrap();
    r.hear("Make a tea timer that rings twice and runs down in the top edge", "");
    let edge = |cv: &Canvas| ink(cv, 1).iter().rposition(|on| *on).unwrap();
    let first = ink(&before, 0);
    for _ in 0..40 {
        r.go(16);
        assert_eq!(ink(&r.page(), 0), first, "the line over it stands");
    }
    assert!(edge(&r.page()) < edge(&before) && !r.w.moving());
    // one in the middle: what stands after it is at its new place at once, and goes at the old one
    r.hear("Make a coffee timer that rings twice and runs down in the top edge", "");
    r.go(16);
    assert!(r.w.gone.len() >= 4, "tea, and the words of its line: {}", r.w.gone.len());
    assert!(r.w.words.iter().all(|w| w.began.is_some()), "none of them waits for its turn");
    r.go(700);
    assert!(!r.w.moving());
    let mut own = Canvas::new(720, 700);
    for (n, row) in r.w.rows.iter().enumerate() {
        r.f.label(&mut own, written, &row.text, 28.0, 40.0 + 24.0 * n as f32, 0xFFFF_FFFF);
    }
    assert!(r.page().px.iter().zip(own.px.iter()).all(|(a, b)| (a & 255).abs_diff(b & 255) < 3), "and then it is the text");
}

#[test]
fn one_word_at_a_time_and_each_softly() {
    let mut r = Run::new(Words::new(thin(), 304.0));
    r.say("One two three");
    r.go(0);
    assert_eq!(r.w.count(), (3, 1));
    let mut begun = vec![0u64];
    let mut last = [(0.0f32, BLUR); 3];
    for _ in 0..500 {
        r.go(1);
        if r.w.count().1 > begun.len() {
            begun.push(r.ms);
        }
        for (i, last) in last.iter_mut().enumerate() {
            let Some((seen, blur)) = r.w.way(i) else { continue };
            assert!(seen >= last.0 - 1e-4 && blur <= last.1 + 1e-4, "word {i} only gets clear");
            // (its light and its focus go in step)
            assert!((seen - (1.0 - blur / BLUR)).abs() < 0.01, "{seen} and {blur}");
            *last = (seen, blur);
        }
    }
    assert!(begun[1].abs_diff(45) <= 1 && begun[2].abs_diff(90) <= 1, "{begun:?}");
    assert_eq!(last, [(1.0, 0.0); 3]);
    assert!(!r.w.moving(), "and then nothing moves");
}

/// The middle of its light stands still as it comes, up and down and sideways.
#[test]
fn a_word_that_comes_does_not_tremble() {
    let mut r = Run::new(Words::new(thin(), 304.0));
    r.say("shows");
    let middle = |r: &Run| -> [f64; 2] {
        let light = r.page().px.iter().enumerate().fold([0.0; 3], |a, (i, p)| {
            let l = f64::from(p & 255);
            [a[0] + l, a[1] + l * (i % 720) as f64, a[2] + l * (i / 720) as f64]
        });
        [light[1] / light[0].max(1.0), light[2] / light[0].max(1.0)]
    };
    for _ in 0..60 {
        r.go(8);
    }
    let stands = middle(&r);
    let mut r = Run::new(Words::new(thin(), 304.0));
    r.say("shows");
    r.go(24);
    for n in 0..50 {
        r.go(8);
        let is = middle(&r);
        assert!((is[0] - stands[0]).abs() < 0.6 && (is[1] - stands[1]).abs() < 0.6, "picture {n}: {is:?}, and it stands at {stands:?}");
    }
}

#[test]
fn what_came_is_the_line_as_it_is_always_drawn() {
    let mut r = Run::new(Words::new(thin(), 304.0));
    r.say(TEXT);
    for _ in 0..200 {
        r.go(16);
    }
    let mut plain = Canvas::new(720, 700);
    for (n, row) in r.w.rows.iter().enumerate() {
        r.f.label(&mut plain, thin(), &row.text, 28.0, 40.0 + 34.0 * n as f32, 0xFFFF_FFFF);
    }
    assert!(r.page().px[..] == plain.px[..], "not one dot differs");
}

#[test]
fn nothing_that_stands_is_pushed_about() {
    // the text grows as a model writes it, a piece at a time, and breaks into lines
    let mut r = Run::new(Words::new(thin(), 304.0));
    let mut stood: Vec<(String, f32, usize)> = Vec::new();
    for upto in 1..=TEXT.len() {
        // (a word that is still being written is not yet one: whoever says it gives whole words)
        let Some(end) = TEXT[..upto].rfind(' ') else { continue };
        r.say(&TEXT[..end]);
        r.go(16);
        let now: Vec<_> = r.w.words.iter().enumerate().filter(|(_, w)| w.began.is_some()).map(|(i, w)| {
            let (n, row) = r.w.rows.iter().enumerate().find(|(_, row)| (row.from..row.to).contains(&i)).unwrap();
            let before: String = row.text.chars().take(r.w.units_before(row, i)).collect();
            (w.text.clone(), r.f.width(thin(), &before), n)
        }).collect();
        assert!(now.len() >= stood.len());
        for (a, b) in stood.iter().zip(&now) {
            assert_eq!(a, b, "it moved");
        }
        stood = now;
    }
}

/// The last of those that a voice says at once is on its way a quarter of a second later; those of a whole paragraph follow each other as quickly as one can still tell them apart.
#[test]
fn words_never_fall_behind_the_voice() {
    for many in [1, 3, 6, 7, 12, 60] {
        let mut r = Run::new(Words::new(thin(), 304.0));
        let text: Vec<&str> = TEXT.split(' ').cycle().take(many).collect();
        r.say(&text.join(" "));
        r.go(0);
        let mut late = 0;
        while r.w.count().1 < many {
            r.go(1);
            late += 1;
            assert!(late < 2_000);
        }
        let most = if many <= 6 { 45 * (many as u64 - 1) + 1 } else if many <= 12 { 251 } else { 20 * many as u64 };
        assert!(late <= most, "{many} words took {late} ms");
    }
    let mut r = Run::new(Words::new(thin(), 304.0));
    r.w.until(2);
    r.say(TEXT);
    for _ in 0..100 {
        r.go(16);
    }
    assert_eq!(r.w.count().1, 2, "she has said two words");
    assert!(!r.w.moving(), "nothing has to be drawn while the others wait");
    r.w.stop(&r.f);
    assert_eq!(r.w.count(), (2, 2), "stopped: the others never come");
}

#[test]
fn dictated_words_change_in_place_until_they_are_sure() {
    let mut r = Run::new(Words::new(thin(), 304.0));
    r.hear("", "I want two");
    for _ in 0..40 {
        r.go(16);
    }
    assert!((r.w.way(0).unwrap().0 - UNSURE).abs() < 0.01, "not sure yet: a step paler");
    let at = |r: &Run, i: usize| {
        let row = &r.w.rows[0];
        r.f.width(thin(), &row.text.chars().take(r.w.units_before(row, i)).collect::<String>())
    };
    let third = at(&r, 2);
    r.hear("I want", "to go");
    assert_eq!(r.w.gone.len(), 1, "two goes ...");
    assert_eq!(at(&r, 2), third, "... and to comes in its place");
    r.go(16);
    assert!(r.w.count().1 >= 3);
    for _ in 0..40 {
        r.go(16);
    }
    assert!(r.w.gone.is_empty() && (r.w.way(0).unwrap().0 - 1.0).abs() < 0.01 && (r.w.way(3).unwrap().0 - UNSURE).abs() < 0.01);
}

/// There is room for three lines. As a fourth begins all of them go up by one, together and once, on whole pixels; its first word comes when they have nearly gone, where it will
/// stand, and is not lifted with them.
#[test]
fn a_line_without_room_lifts_the_others_by_one_and_its_words_stand() {
    let mut r = Run::new(Words::new(thin(), 304.0).window(3));
    r.say(&format!("{TEXT} {TEXT}"));
    let mut came: Vec<Option<(u64, f32)>> = vec![None; 12];
    let mut was: Vec<f32> = Vec::new();
    for _ in 0..700 {
        r.go(4);
        let ys: Vec<f32> = r.w.rows.iter().filter(|r2| r.w.words[r2.from].began.is_some()).map(|r| r.y.value).collect();
        for (n, y) in ys.iter().enumerate() {
            assert!((-9.0..=2.001).contains(y), "line {n} stands where there is room: {y}");
            match was.get(n) {
                // (it only ever goes up, never far with one picture)
                Some(before) => assert!(*y <= before + 1e-3 && before - y < 0.06, "line {n}: {before} to {y}"),
                None => came[n] = Some((r.ms, *y)),
            }
        }
        was = ys;
    }
    assert_eq!(r.w.rows(), was.len());
    assert!(was.len() > 5 && (was[was.len() - 1] - 2.0).abs() < 1e-3 && !r.w.moving());
    for (n, c) in came.iter().enumerate().take(was.len()) {
        assert_eq!(c.unwrap().1, (n as f32).min(2.0), "line {n} begins where it stands: {c:?}");
    }
    let (_, y) = r.w.end(&r.f);
    assert!((y - 2.0 * 34.0).abs() < 0.01, "the end stands in the last line there is room for: {y}");
    assert!((r.w.up() - 34.0 * (was.len() - 3) as f32).abs() < 0.01);
}

#[test]
fn it_leaves_together_and_can_be_settled() {
    let mut r = Run::new(Words::new(thin(), 304.0));
    r.say(TEXT);
    r.w.settle();
    assert!(!r.w.moving() && r.w.way(0).unwrap().0 == 1.0);
    let whole = r.page();
    let light = |cv: &Canvas| cv.px.iter().map(|p| u64::from(p & 255)).sum::<u64>();
    r.w.leave(r.now());
    r.go(60);
    let part = r.page();
    assert!(light(&part) < light(&whole) && light(&part) > 0);
    assert!(part.px.iter().zip(whole.px.iter()).all(|(a, b)| a & 255 <= b & 255), "it only gets paler");
    r.go(200);
    assert!(r.w.is_empty() && r.page().px.iter().all(|p| p & 0xFF_FFFF == 0));
}
