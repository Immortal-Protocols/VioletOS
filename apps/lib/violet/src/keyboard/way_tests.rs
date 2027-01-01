//! The liquid words' way (liquid.rs): how the liquid comes under the word a space would write, stands there while one types, and goes. (The owner, 28 December, of version 27: "the animation of it wiggling to that is weird, like when it just
//! recommends you, this is the one right now, then the movement to that".)
use super::*;

/// Somebody who types on the glass, a letter every so many pictures.
struct Types {
    kb: Keyboard,
    text: String,
    now: Instant,
    dark: bool,
    /// What is seen of the liquid in each picture: its left and right side and its depth (points).
    seen: Vec<Option<[f32; 3]>>,
    /// The row, picture after picture, if they are wanted (`LIQUID_WAY`).
    film: Option<Vec<u8>>,
}
impl Types {
    fn new(dark: bool, begins: &str) -> Types {
        let mut t = Types { kb: Keyboard::default(), text: String::new(), now: Instant::now(), dark, seen: Vec::new(), film: std::env::var("LIQUID_WAY").is_ok().then(Vec::new) };
        t.kb.stand();
        t.types(begins, 8);
        t.waits(30);
        t.seen.clear();
        t.film.iter_mut().for_each(Vec::clear);
        t
    }
    fn picture(&mut self) {
        self.now += Duration::from_micros(16_667);
        self.kb.tick_at(self.now);
        self.draws();
    }
    fn draws(&mut self) {
        let mut c = Canvas::new(720, 1600);
        c.fill(c.bounds(), if self.dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
        if self.dark { self.kb.draw_dark(&mut c, &Fonts::faceplate()) } else { self.kb.draw(&mut c, &Fonts::faceplate()) }
        self.seen.push(self.kb.row.as_ref().unwrap().sees_liquid());
        if let Some(film) = &mut self.film {
            film.extend(c.px[(TOP as usize - 8) * 720..(TOP as usize + 100) * 720].iter().map(|p| *p as u8));
        }
    }
    fn waits(&mut self, pictures: usize) {
        (0..pictures).for_each(|_| self.picture());
    }
    fn types(&mut self, what: &str, each: usize) {
        for c in what.chars() {
            let key = if c == ' ' { Key::Space } else { Key::Char(c) };
            let k = *keys(Page::Letters, false, true).iter().find(|k| k.0 == key).unwrap();
            for n in 0..each {
                if n == 0 || n == 3 {
                    for key in self.kb.touch_at(if n == 0 { TOUCH_DOWN } else { TOUCH_UP }, fp::px(k.1 + k.3 / 2.0), fp::px(k.2 + k.4 / 2.0), &self.text, self.now) {
                        self.kb.press_at(key, &mut self.text, 400, self.now);
                    }
                }
                self.picture();
            }
        }
    }
}
/// How often something that goes one way goes back by more than `least` again, and how far it goes in all.
fn turns(v: &[f32], least: f32) -> (usize, f32) {
    let (mut n, mut end, mut way, mut all) = (0, v[0], 0.0f32, 0.0);
    for (a, b) in v.iter().zip(&v[1..]) {
        all += (b - a).abs();
        // (from the farthest it came)
        if way == 0.0 && (b - end).abs() > least { (way, end) = ((b - end).signum(), *b) }
        else if way != 0.0 && (b - end) * way > 0.0 { end = *b }
        else if way != 0.0 && (end - b) * way > least { (n, way, end) = (n + 1, -way, *b) }
    }
    (n, all)
}

/// It comes when somebody hesitates, and not while they type. It comes down in the shape it has: only its depth grows, in one movement, and its sides stand where they are. With another word it stays in its place and gets as wide as that, once. It goes
/// as it came. `LIQUID_WAY=FILE`: every picture of it, light and then dark, one under the other.
#[test]
fn the_liquid_goes_to_its_word_in_one_movement() {
    let _look = fp::look::hold_worn();
    fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, &[("words", "liquid")][..]].concat()));
    // ---- typed on, slow or fast, with words in it that a space changes: nothing of it is seen
    for each in [6, 9, 12] {
        let mut t = Types::new(false, "so ");
        t.types("der gartem ist navh der schule und wir treffem uns dort ", each);
        assert!(t.text.starts_with("So der Garten ist nach der Schule und wir treffen"), "{}", t.text);
        let there = t.seen.iter().flatten().count();
        assert!(there <= 6, "{each} pictures a letter: it is there in {there} of {}", t.seen.len());
    }
    let mut film = Vec::new();
    for dark in [false, true] {
        for (begins, word) in [("der ", "gartem"), ("wir gehen ", "navh"), ("die ", "geschwindigkeitd"), ("wir ", "treffem")] {
            // ---- it comes
            let mut t = Types::new(dark, begins);
            t.types(word, 9);
            t.waits(50);
            let first = t.seen.iter().position(Option::is_some).unwrap_or_else(|| panic!("{word}: it comes: {:?} {}", t.kb.row.as_ref().unwrap().shows(), t.text));
            let came: Vec<[f32; 3]> = t.seen[first..].iter().map(|s| s.expect("and is there from then on")).collect();
            let of = |v: &[[f32; 3]], n: usize| v.iter().map(|s| s[n]).collect::<Vec<f32>>();
            let (deep, left, right) = (turns(&of(&came, 2), 0.6), turns(&of(&came, 0), 0.6), turns(&of(&came, 1), 0.6));
            assert_eq!((deep.0, left.0, right.0), (0, 0, 0), "{word}: nothing of it goes back on its way: {came:?}");
            // (5 under the edge one sees its shoulders come, and no more than those)
            // (at the side of the glass it goes on down round the last key)
            let most = if word.len() > 12 { 57.0 } else { 42.5 };
            assert!(left.1 < 12.0 && right.1 < 12.0 && (40.0..most).contains(&came[came.len() - 1][2]), "{word}: its sides go {} and {} points, {:?}", left.1, right.1, came[came.len() - 1]);
            let rests = came.iter().rposition(|s| *s != came[came.len() - 1]).unwrap() + 1;
            assert!((12..=32).contains(&rests), "{word}: at rest after {rests} pictures");
            // ---- two letters more, and one taken away: other words, and it stands where it is
            let from = t.seen.len();
            t.types("e", 9);
            t.waits(24);
            let still: Vec<[f32; 3]> = t.seen[from..].iter().flatten().copied().collect();
            if still.len() == t.seen.len() - from {
                assert_eq!((turns(&of(&still, 0), 0.6).0, turns(&of(&still, 1), 0.6).0, turns(&of(&still, 2), 0.6).0), (0, 0, 0), "{word}: another word, one movement: {still:?}");
            }
            // ---- and it goes: with the space, or because nothing is meant any more
            let mut t = Types::new(dark, begins);
            t.types(word, 9);
            t.waits(50);
            let from = t.seen.len();
            t.types(" ", 9);
            t.waits(40);
            let went: Vec<[f32; 3]> = t.seen[from..].iter().map_while(|s| *s).collect();
            assert!((6..=20).contains(&went.len()) && t.seen[from + went.len()..].iter().all(Option::is_none), "{word}: gone after {} pictures, and it stays so", went.len());
            assert_eq!((turns(&of(&went, 0), 0.6).0, turns(&of(&went, 1), 0.6).0, turns(&of(&went, 2), 0.6).0), (0, 0, 0), "{word}: it goes as it came: {went:?}");
            if word != "treffem" { film.extend(t.film.take().unwrap_or_default()) }
            // ---- turned round half way: a space while it is still on its way down. It goes on from where it is, with the speed it has, and in no picture it is somewhere else
            let mut t = Types::new(dark, begins);
            t.types(word, 9);
            let mut n = 0;
            while t.seen.last().unwrap().is_none_or(|s| s[2] < 18.0) {
                t.picture();
                n += 1;
                assert!(n < 60, "{word}: it comes");
            }
            let from = t.seen.len() - 1;
            t.film.iter_mut().for_each(Vec::clear);
            t.types(" ", 9);
            t.waits(40);
            // (what is less than 5 deep cannot be measured, and counts as gone)
            let deep: Vec<f32> = t.seen[from..].iter().map_while(|s| s.map(|s| s[2])).collect();
            let most = deep.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(turns(&deep, 0.6).0 <= 1 && most <= 5.0 && *deep.last().unwrap() < 9.0 && t.seen[from + deep.len()..].iter().all(Option::is_none), "{word}: turned round, {most} points in one picture at most: {deep:?}");
            if word == "gartem" { film.extend(t.film.take().unwrap_or_default().chunks_exact(720 * 108).take(24).flatten()) }
        }
    }
    if let Ok(file) = std::env::var("LIQUID_WAY") {
        std::fs::write(file, [format!("P5 720 {} 255\n", film.len() / 720).into_bytes(), film].concat()).unwrap();
    }
    fp::look::wear(fp::look::Settings::default());
}

/// An application sleeps until the keyboard says when it wants to be asked again (`next_tick`), and not one moment sooner: going by that alone the liquid comes under its word, and then the keyboard rests; and it goes again.
#[test]
fn whoever_only_wakes_when_asked_to_sees_all_of_it() {
    let _look = fp::look::hold_worn();
    fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, &[("words", "liquid")][..]].concat()));
    let mut t = Types::new(false, "der ");
    t.types("gartem", 9);
    let sees = |t: &Types| t.kb.row.as_ref().unwrap().sees_liquid();
    assert!(sees(&t).is_none(), "nobody has hesitated yet");
    let sleeps = |t: &mut Types| {
        let begins = t.now;
        let mut woken = 0;
        while let Some(at) = t.kb.next_tick() {
            assert!(at.saturating_duration_since(t.now) < Duration::from_millis(600), "it is asked again soon enough to be seen coming");
            // (a loop that is woken comes a little later than it was asked to)
            // (on its way it says: with the next picture, by the clock on the wall, which is behind the one here)
            t.now = if at > t.now { at + Duration::from_millis(1) } else { t.now + Duration::from_micros(16_667) };
            // (and it draws when the keyboard says that it is another, and not otherwise)
            let again = t.kb.tick_at(t.now).1;
            if again {
                t.draws();
            }
            woken += 1;
            assert!(woken < 200, "and it comes to rest");
        }
        t.now.saturating_duration_since(begins)
    };
    let took = sleeps(&mut t);
    let there = sees(&t).expect("it came");
    assert!((40.0..42.5).contains(&there[2]) && took < Duration::from_millis(1200), "{there:?} after {took:?}");
    t.types(" ", 9);
    sleeps(&mut t);
    assert!(sees(&t).is_none() && t.text.ends_with("Garten "), "{}", t.text);
    fp::look::wear(fp::look::Settings::default());
}
