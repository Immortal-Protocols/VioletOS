use super::*;

const SYSTEM: &str = r#"{"violet":1,"id":"abc123","changes":[{"repo":"ann/snow","commit":"1","name":"Snowfall","line":"It snows on Home","sign":"flake"}]}"#;

fn form(key: &str, value: &str) -> Form {
    Form::of(key, value).unwrap()
}
/// A phone and what is on it, on which Home does what it decided: what was said there, and what is written down of what is tried.
#[derive(Default)]
struct Phone {
    worn: Worn,
    on: Vec<Form>,
    says: std::collections::BTreeMap<&'static str, Say>,
    kept: Option<Tried>,
    turned: usize,
}
impl Phone {
    fn new() -> Phone {
        Phone { on: worn::PARTS.iter().map(|(k, v)| form(k, v)).collect(), ..Phone::default() }
    }
    fn does(&mut self, acts: Vec<Act>) {
        for act in acts {
            match act {
                Act::Wear(f) => *self.on.iter_mut().find(|o| o.key == f.key).unwrap() = f,
                Act::Try(t) => self.kept = t,
                Act::Say(key, say) => drop(self.says.insert(key, say)),
                Act::Hush(key) => drop(self.says.remove(key)),
                Act::Turned => self.turned += 1,
            }
        }
    }
    fn hears(&mut self, word: Option<Word>) {
        let on = self.on.clone();
        let acts = self.worn.hears(word, &|key| on.iter().find(|o| o.key == key).copied());
        self.does(acts);
    }
    fn answered(&mut self, key: &str, what: &str) {
        let acts = self.worn.answer(key, what).unwrap();
        self.does(acts);
    }
    fn tries(&mut self, key: &str, value: &str, name: &str) {
        self.hears(Some(Word::Try { form: form(key, value), name: name.into(), sign: "pill".into() }));
    }
    /// Whoever is in front changes the look.
    fn chosen(&mut self, key: &str, value: &str) {
        *self.on.iter_mut().find(|o| o.key == key).unwrap() = form(key, value);
    }
    fn has(&self, key: &str) -> &'static str {
        self.on.iter().find(|o| o.key == key).unwrap().value
    }
}

/// What the OS Store leaves word of when it puts something on that comes with the phone (../../osstore/src/ships.rs `wear`).
#[test]
fn what_was_put_on_comes_with_the_way_back() {
    let (on, back) = (Say::note("Loop", "On your phone").sign("loop/home").undo("Go back", 8), Say::note("Your old icons are back", "").sign("home"));
    let mut p = Phone::new();
    p.chosen("iconTheme", "loop");
    p.hears(Some(Word::Put { before: form("iconTheme", "rough"), said: on.clone(), back: back.clone() }));
    assert_eq!((p.says.get(ON), p.turned), (Some(&on), 0), "the store knows itself what it did");
    p.answered(ON, "key");
    assert_eq!((p.has("iconTheme"), p.says.get(ON), p.turned), ("rough", Some(&back), 1), "and hears of what Home did");
    p.answered(ON, "key");
    assert_eq!(p.turned, 1, "once");
    assert!(p.worn.answer("agent", "key").is_none() && p.worn.answer(ON, "tap") == Some(Vec::new()), "what is somebody else's is not touched");
}

/// (The owner, 26 December, of trying something until the phone is locked: "this is good".)
#[test]
fn what_is_tried_goes_when_the_phone_is_locked_and_stays_when_it_is_installed() {
    for (what, stays) in [("no", false), ("lock", false), ("yes", true)] {
        let mut p = Phone::new();
        p.tries("control", "slim", "Slim");
        let t = Tried { form: form("control", "slim"), before: form("control", "hill"), name: "Slim".into(), sign: "pill".into() };
        assert_eq!((p.has("control"), p.kept.as_ref(), p.says.get(TRIED)), ("slim", Some(&t), Some(&Say::tries("Slim", "pill"))));
        // (a look that is said to be another one, and is not, ends nothing; nor does a touch on what stands there)
        p.hears(None);
        p.answered(TRIED, "tap");
        assert_eq!(p.kept.as_ref(), Some(&t));
        p.answered(TRIED, what);
        assert_eq!((p.has("control"), p.kept.as_ref(), p.says.get(TRIED)), (if stays { "slim" } else { "hill" }, None, None), "{what}");
        // (the edge has shown it already)
        assert_eq!((p.turned, p.says.get(ON)), (usize::from(stays), None));
        // the phone is locked again, or somebody answers late: nothing more
        p.answered(TRIED, "lock");
        assert_eq!(p.has("control"), if stays { "slim" } else { "hill" });
    }
    // the store may say the same: from the page of what is tried
    for (word, on) in [(Word::Goes, "hill"), (Word::Stays, "slim")] {
        let mut p = Phone::new();
        p.tries("control", "slim", "Slim");
        p.hears(Some(word));
        assert_eq!((p.has("control"), p.kept.is_none(), p.says.contains_key(TRIED)), (on, true, false));
        assert_eq!(p.says.get(ON).cloned(), (on == "slim").then(|| Say::word("Slim", With::Check).stays(1)), "its name and a check, for a second");
    }
}

#[test]
fn a_second_thing_is_tried_when_the_first_has_gone_back() {
    // another part of the phone: the first one is as it was
    let mut p = Phone::new();
    p.tries("control", "slim", "Slim");
    p.tries("violet", "thumb", "At your thumb");
    assert_eq!((p.has("control"), p.has("violet"), p.kept.as_ref().map(|t| t.name.as_str())), ("hill", "thumb", Some("At your thumb")));
    p.answered(TRIED, "lock");
    assert_eq!((p.has("control"), p.has("violet")), ("hill", "side"));
    // the same part: what was there before both comes back, not the first
    p.chosen("iconTheme", "crayon");
    p.tries("iconTheme", "loop", "Loop");
    p.tries("iconTheme", "pebble", "Pebble");
    assert_eq!((p.has("iconTheme"), p.kept.as_ref().map(|t| t.before.value)), ("pebble", Some("crayon")));
    p.answered(TRIED, "no");
    assert_eq!(p.has("iconTheme"), "crayon");
    // what is on already is not tried, and what one tried before is gone with it
    p.tries("iconTheme", "loop", "Loop");
    p.tries("iconTheme", "crayon", "Crayon");
    assert_eq!((p.has("iconTheme"), p.kept.is_none(), p.says.contains_key(TRIED)), ("crayon", true, false));
}

#[test]
fn whoever_chooses_something_else_meanwhile_has_chosen() {
    let mut p = Phone::new();
    p.tries("iconTheme", "loop", "Loop");
    // in Settings, or in the store, which then says so itself
    p.chosen("iconTheme", "thread");
    let on = Say::note("Thread", "On your phone").sign("thread/home").undo("Go back", 8);
    p.hears(Some(Word::Put { before: form("iconTheme", "rough"), said: on.clone(), back: Say::note("Your old icons are back", "") }));
    assert_eq!((p.kept.as_ref(), p.says.get(TRIED), p.says.get(ON)), (None, None, Some(&on)));
    p.answered(TRIED, "lock");
    assert_eq!(p.has("iconTheme"), "thread", "it stays when the phone is locked");
    // what was put on a moment ago cannot be taken back from under what is tried now
    p.tries("iconTheme", "pebble", "Pebble");
    assert_eq!(p.says.get(ON), None);
    p.answered(ON, "key");
    assert_eq!(p.has("iconTheme"), "pebble");
    p.answered(TRIED, "no");
    assert_eq!(p.has("iconTheme"), "thread");
}

#[test]
fn it_is_said_only_of_the_system_that_runs() {
    let now = Instant::now();
    let on = say("abc123|install|Snowfall", SYSTEM, now).unwrap();
    assert_eq!((on.title.as_str(), on.line.as_str(), on.sign.as_str()), ("Snowfall is on", "It snows on Home", "flake"));
    assert!(!on.gone(now) && on.gone(now + STANDS));
    for next in ["zzz|install|Snowfall", "-", "", "empty", "abc123|install|Rain", "abc123|other|Snowfall"] {
        assert_eq!(say(next, SYSTEM, now), None, "{next}");
    }
    assert_eq!(say("abc123|update|Snowfall", SYSTEM, now).unwrap().title, "Snowfall is updated");
    assert_eq!(say("abc123|remove|Droplet~volume", SYSTEM, now).unwrap().title, "Droplet volume is gone");
    assert_eq!(say("abc123|back|yesterday,~21:40", SYSTEM, now).unwrap().title, "Back to yesterday, 21:40");
}

#[test]
fn a_new_violet_says_what_it_is_without() {
    let now = Instant::now();
    let system = |changes: &[(&str, &str)]| {
        let one = |(name, inside): &(&str, &str)| format!(r#"{{"repo":"ann/x","commit":"c","name":"{name}","sign":"flake","in":"{inside}"}}"#);
        Ran::now(&format!(r#"{{"violet":1,"id":"x","base":"0123","changes":[{}]}}"#, changes.iter().map(one).collect::<Vec<_>>().join(",")), "")
    };
    let said = |r: &Ran, commit: &str| without(r, commit, now).map(|c| (c.title.clone(), c.line.clone(), c.word()));
    let one = system(&[("Droplet volume", "")]);
    assert_eq!(said(&one, "4567\n"), Some(("Violet is new".into(), "Without Droplet volume".into(), "Put back")));
    assert_eq!(said(&one, "0123\n").unwrap().0, "Violet as it came");
    // a whole system is one thing, whatever is in it; two changes are two
    assert_eq!(said(&system(&[("Night Phone", ""), ("Night", "ann/x")]), "f").unwrap().1, "Without Night Phone");
    assert_eq!(said(&system(&[("Night", ""), ("Snowfall", "")]), "f").unwrap().1, "Without your 2 changes");
    assert_eq!(said(&system(&[]), "f"), None);
    let c = without(&one, "f", now).unwrap();
    assert!(!c.gone(now + STANDS) && c.gone(now + WAITS));
    // each is kept as a line
    let own = Ran::now("", "0123\n");
    assert_eq!((own.id.as_str(), own.base.as_str(), own.changes.len()), ("own", "0123", 0));
    for r in [&one, &own, &Ran { at: 1_766_500_000, ..system(&[("A \"b\"", ""), ("C", "")]) }] {
        assert_eq!(Ran::read(r.line().trim()).as_ref(), Some(r));
    }
    assert_eq!((Ran::read(""), Ran::read("{}"), Ran::read(r#"{"at":1,"changes":[]}"#)), (None, None, None));
}

#[test]
fn the_capsule_has_its_words_and_a_key_beside_them() {
    let _look = fp::look::hold_worn();
    let f = Typography::load();
    let mut c = say("abc123|install|Snowfall", SYSTEM, Instant::now()).unwrap();
    c.title = "A change with a very long name is on".into();
    let mut cv = Canvas::new(violet::W, violet::H);
    cv.fill(cv.bounds(), WHITE);
    c.draw(&mut cv, &f, false);
    let at = |x: f32, y: f32| cv.px[(y * SCALE) as usize * violet::W + (x * SCALE) as usize];
    assert_eq!((at(20.0, 750.0), at(13.0, 713.0), at(11.0, 750.0)), (BLACK, WHITE, WHITE), "a black capsule, round");
    assert_eq!(at(334.0 - 20.0, 728.0), KEY);
    assert!(c.undo_rect(&f).contains(fp::px(300.0), fp::px(748.0)) && !c.undo_rect(&f).contains(fp::px(120.0), fp::px(748.0)));
    for (text, whole) in [("Easy swipe back is updated", true), ("Twenty-four letters long is updated", false)] {
        let (small, said) = fitted(&f, text, 169.0);
        assert!(said.ends_with(" is updated") && (said == text) == whole && f.width(small, &said) <= 170.0, "{said}");
    }
    assert!((0..violet::W).any(|x| cv.px[(748.0 * SCALE) as usize * violet::W + x] == SOFT || cv.px[(738.0 * SCALE) as usize * violet::W + x] == WHITE), "its words");
}
