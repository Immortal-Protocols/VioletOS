use super::*;

fn f(key: &str, value: &str) -> Form {
    Form::of(key, value).unwrap()
}
fn plain() {
    look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("iconTheme", "rough")]));
}

#[test]
fn each_of_them_is_in_the_store_with_its_own_sign_and_picture() {
    let all = items();
    assert_eq!(all.iter().map(|i| i.name.as_str()).filter(|n| *n != "Volume card").collect::<Vec<_>>(), ["A drop", "Only Violet", "A small tile", "A hole", "Black keys", "Once round", "Black inside", "Black bar", "Open letters", "Far side", "No bar", "Grey by day", "Wave", "Ivory", "Flower", "Blossom", "Dots", "At the left", "Out of focus", "Ring first", "Plain lens", "Her own light", "Firm sliders", "Small bolt", "Plain battery", "Wall", "By part", "Liquid words", "Round keys", "Smoke", "Hill", "Slim", "At your thumb", "From below", "At the side", "Loop", "Crayon", "Pebble", "Thread"]);
    assert_eq!(all.iter().filter(|i| i.repo.starts_with("icons/")).filter_map(|i| form(&i.repo)).map(|f| f.value).collect::<Vec<_>>(), sets::NAMES, "every set of the phone");
    let mut signs = violet::Canvas::new(120, 120);
    for i in &all {
        assert!(i.name.chars().count() <= 24 && i.line.chars().count() <= 28 && i.text.chars().count() <= 400, "{}", i.name);
        assert!(sets::named(&i.sign).is_some() || violet::shop::parts::has_sign(&i.sign), "{}", i.sign);
        signs.fill(signs.bounds(), 0xFFFF_FFFF);
        violet::shop::parts::sign(&mut signs, &i.sign, 8.0, 8.0, 34.0, 9.0, true, 0xFF00_0000);
        assert!(signs.px.iter().any(|p| p & 0xFF < 60), "{} is drawn", i.sign);
        assert!(picture(&i.picture).is_some() && picture(&large(&i.picture)).is_some(), "{}", i.picture);
        assert!(i.stars == 0.0 && i.installs == 0 && i.checked && i.by == MAKER && !i.public(), "{i:?}");
        assert_eq!(i.size > 3_000, i.repo.starts_with("icons/"), "{}", i.name);
        assert!(form(&i.repo).is_some() && asks(&i.repo).unwrap().contains(&i.name));
    }
    // (a page shows them dot for dot, and the Mac app, which carries them, gets no dot more: tools/osstore_pictures.py `SIZE`)
    for (name, png) in PICTURES {
        let dots = [16, 20].map(|at| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()));
        assert_eq!(dots, [WIDE, violet::shop::pics::tall(WIDE)].map(|v| (v * violet::faceplate::SCALE).round() as u32), "{name}");
    }
    for part in parts() {
        assert!(brings(part.came) && picture(part.came).is_some() && picture(&large(part.came)).is_some(), "{}", part.came);
        assert!(violet::shop::parts::has_sign(part.back.1), "{}", part.back.1);
        assert!(worn::parts().any(|w| w.0 == part.key));
    }
    assert!(picture("icons/none.png").is_none() && form("icons/none").is_none() && is("icons/none") && !is("ann/snow") && !is("control/slim"));
    assert_eq!((large("https://x/phone.png"), large("home")), ("https://x/phone.png".into(), "home+".into()));
}

#[test]
fn of_each_part_one_is_on_and_taken_off_what_was_there_is_back() {
    let _look = look::hold_worn();
    plain();
    let names = |t: Option<&Tried>| kept(t).into_iter().map(|k| k.name).collect::<Vec<_>>();
    assert!(names(None).is_empty(), "what the phone came with is no change");
    assert!(came("own.control/hill") && !came("own.control/slim") && !came("icons/loop"));
    for (repo, now) in [("icons/loop", vec!["Loop"]), ("own.control/slim", vec!["Loop", "Slim"]), ("icons/thread", vec!["Thread", "Slim"]), ("own.violet/thumb", vec!["Thread", "Slim", "At your thumb"]), ("own.control/hill", vec!["Thread", "At your thumb"])] {
        wear(form(repo).unwrap(), false, false, None);
        assert_eq!(names(None), now, "{repo}");
    }
    assert_eq!(look::look().settings.look, "Studio", "the look stays the one it is");
    for repo in ["icons/thread", "own.violet/thumb"] {
        wear(without(repo).unwrap(), false, true, None);
    }
    assert_eq!((names(None), look::look().settings.get("iconTheme"), look::look().settings.get("violet")), (vec![], "rough", "side"));
    // what is only tried is not on the phone for good: what was there before still is
    wear(f("control", "slim"), false, false, None);
    look::put_on("iconTheme", "loop");
    let t = Tried { form: f("iconTheme", "loop"), before: f("iconTheme", "crayon"), name: "Loop".into(), sign: "loop/home".into() };
    assert_eq!((names(None), names(Some(&t))), (vec!["Loop".to_string(), "Slim".into()], vec!["Crayon".to_string(), "Slim".into()]));
    look::wear(look::Settings::default());
}

#[test]
fn what_the_phone_shows_now_is_what_theirs_is_compared_with() {
    let _look = look::hold_worn();
    plain();
    let now = |repo: &str| shown(repo, None);
    assert_eq!((now("icons/loop"), now("own.control/slim").as_deref(), now("own.violet/thumb").as_deref()), (None, Some("own.control/hill.png"), Some("own.violet/side.png")));
    look::put_on("iconTheme", "pebble");
    look::put_on("control", "slim");
    assert_eq!((now("icons/loop"), now("own.control/hill").as_deref()), (None, Some("own.control/slim.png")));
    let t = Tried { form: f("control", "slim"), before: f("control", "hill"), name: "Slim".into(), sign: "pill".into() };
    assert_eq!(shown("own.control/slim", Some(&t)).as_deref(), Some("own.control/hill.png"), "while it is tried yours is what was there");
    look::wear(look::Settings::default());
}

/// (The owner, 27 December: "put 630 Smoke, one with the words, in the OS Store".) The menu over a word is black on every phone; whoever puts Smoke on has it like that everywhere at once, for that is one setting,
/// and taken off it is black again. Nothing of it is seen on Home: tried it leads to Notes.
#[test]
fn smoke_is_put_on_with_one_setting_and_shown_where_there_are_words() {
    let _look = look::hold_worn();
    plain();
    let menu = || look::look().settings.get("textmenu");
    assert_eq!((menu(), shown("own.text/smoke", None).as_deref(), came("own.text/smoke")), ("black", Some("own.text/black.png"), false));
    wear(form("own.text/smoke").unwrap(), false, false, None);
    assert_eq!((menu(), kept(None).into_iter().map(|k| (k.name, k.line)).collect::<Vec<_>>()), ("smoke", vec![("Smoke".to_string(), "The text menu, see-through".to_string())]));
    wear(without("own.text/smoke").unwrap(), false, true, None);
    assert_eq!((menu(), kept(None).len()), ("black", 0));
    for part in &PARTS {
        assert!(part.seen_in.is_empty() || violet::phone::own_name(part.seen_in).is_some(), "{}", part.seen_in);
    }
    assert_eq!(part_of("own.text/smoke").map(|p| p.seen_in), Some("faceplate-notes"));
    // (Liquid was one more of the same part for a morning: "not a fan of, don't want these". Whoever still has it on has the phone's own, and nothing says a word of it; in Time Machine it is no change)
    for (key, value) in [("textmenu", "smoke"), ("textmenu", "liquid")] {
        look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), (key, value)]));
        assert_eq!((menu(), kept(None).len()), if value == "smoke" { ("smoke", 1) } else { ("black", 0) });
    }
    assert!(gone("own.text/liquid") && is("own.text/liquid") && form("own.text/liquid").is_none() && picture("own.text/liquid.png").is_none() && !items().iter().any(|i| i.repo == "own.text/liquid"));
    // (clear pages as well: a phone that has them on, or in its Time Machine, is as every phone, and the Mac is asked for nothing)
    assert!(gone("own.edges/clear") && is("own.edges/clear") && form("own.edges/clear").is_none() && without("own.edges/clear").is_none() && !items().iter().any(|i| i.repo == "own.edges/clear"));
    assert!(built(&[(Ref { repo: "own.edges/clear".into(), commit: String::new() }, String::new(), String::new())]).is_empty());
    // (and the shade as she looks: every phone has that now)
    assert!(gone("own.sees/shade") && is("own.sees/shade") && form("own.sees/shade").is_none() && without("own.sees/shade").is_none() && !items().iter().any(|i| i.repo.starts_with("own.sees/")));
    assert!(of(&[(Ref { repo: "own.text/liquid".into(), commit: String::new() }, String::new(), String::new())]).iter().any(|f| (f.key, f.value) == ("textmenu", "black")));
    look::wear(look::Settings::default());
}

/// (The owner, 28 December, of 790: "in its card can add to the OS store".) The volume in its card is one setting, `volume`: on a phone whose look has that it stands in the store, is put on and taken off like all the others; on one that
/// has not, nobody is offered it, and nothing of the rest is another. Its pictures are there either way.
#[test]
fn the_volume_card_is_offered_where_the_phone_has_it() {
    let _look = look::hold_worn();
    plain();
    let (repo, has) = ("own.volume/card", look::OPTIONS.iter().any(|o| o.0 == "volume"));
    assert!(is(repo) && dark(repo) && ["own.volume/side.png", "own.volume/card.png"].iter().all(|p| brings(p) && picture(p).is_some() && picture(&large(p)).is_some()));
    assert!(violet::shop::parts::has_sign("volume") && ALL.windows(2).all(|w| w[0].made > w[1].made), "what came last stands first");
    assert_eq!((form(repo).is_some(), items().iter().any(|i| i.repo == repo), Form::on("volume").map(|f| f.value)), (has, has, has.then_some("side")));
    if let Some(card) = form(repo) {
        assert_eq!((cut(repo), shown(repo, None).as_deref(), came(repo)), ([0.0, 0.5], Some("own.volume/side.png"), false), "all of the card is seen at first");
        wear(card, false, false, None);
        assert_eq!(kept(None).into_iter().map(|k| (k.name, k.line, k.sign)).collect::<Vec<_>>(), [("Volume card".to_string(), "Volume at the top".to_string(), "volume".to_string())]);
        wear(without(repo).unwrap(), false, true, None);
        assert_eq!((look::look().settings.text("volume").as_str(), kept(None).len()), ("side", 0));
    }
    look::wear(look::Settings::default());
}

/// (The owner, 28 December: "Is good: 896 Keyboard: one tone, larger letters and put 897 Keyboard: rounder, closer in the store".) The phone has its own; whoever puts Round keys on has them in every application at once, and taken off its
/// own are back. Tried, they lead to Notes: nothing of them is seen on Home.
#[test]
fn round_keys_are_put_on_with_one_setting_and_shown_where_one_writes() {
    let _look = look::hold_worn();
    plain();
    let (repo, on) = ("own.keys/round", || look::look().settings.get("keyboard"));
    assert_eq!((on(), shown(repo, None).as_deref(), came(repo)), ("own", Some("own.keys/own.png"), false));
    wear(form(repo).unwrap(), false, false, None);
    assert_eq!((on(), kept(None).into_iter().map(|k| (k.name, k.line, k.sign)).collect::<Vec<_>>()), ("round", vec![("Round keys".to_string(), "A rounder keyboard".to_string(), "keyboard".to_string())]));
    wear(without(repo).unwrap(), false, true, None);
    assert_eq!((on(), kept(None).len(), part_of(repo).map(|p| p.seen_in)), ("own", 0, Some("faceplate-notes")));
    look::wear(look::Settings::default());
}

/// (The owner, 28 December, of the button at the foot of Home: "it feels a bit 2D flat".) Her own light is off until somebody puts it on; that and taking it off changes this one setting and nothing else, least of all the way she sits there.
#[test]
fn her_button_is_lit_with_one_setting_of_its_own() {
    let _look = look::hold_worn();
    plain();
    look::put_on("violet", "thumb");
    // (and each other way her light goes there takes the place of the one before)
    for way in ["brim", "across", "turn", "drop", "bare", "tile", "hole", "day"] {
        wear(form(&format!("own.button/{way}")).unwrap(), false, false, None);
        assert!(look::look().is("button", way) && look::look().is("violet", "thumb") && kept(None).iter().filter(|k| k.part == "button").count() == 1, "{way}");
    }
    wear(without("own.button/day").unwrap(), false, true, None);
    // (Soft light is no more: who had it put on has the plain button, and nothing in the store or in what is installed names it)
    assert!(form("own.button/glow").is_none() && !items().iter().any(|i| i.name == "Soft light"));
    look::wear(look::settings_from(&[look::PHONE_BASE, &[("button", "glow"), ("violet", "thumb")][..]].concat()));
    assert!(look::look().is("button", "plain") && kept(None).iter().all(|k| k.part != "button"));
    plain();
    look::put_on("violet", "thumb");
    // (each of them brings the button: nobody has to have "At your thumb" as well. So nothing of the store asks for that; what one's own phone looks like without it is Home, and no button that is not there; and once the look is gone it says that the
    // button is, where she is not at the thumb anyway. What is on the phone is the look, and nothing one has not chosen)
    let buttons: Vec<_> = items().into_iter().filter(|i| i.part == "button" && !came(&i.repo)).collect();
    assert!(buttons.len() == crate::ships::look::OPTIONS.iter().find(|o| o.0 == "button").unwrap().1.len() - 1);
    for i in &buttons {
        assert!(!i.text.contains("At your thumb") && i.text.contains("at the foot of Home"), "{}: {}", i.name, i.text);
        let form = form(&i.repo).unwrap();
        for (thumb, before, gone) in [("side", None, "Violet\u{2019}s button is gone"), ("below", None, "Violet\u{2019}s button is gone"), ("thumb", Some("own.button/plain.png"), "Violet\u{2019}s button is plain again")] {
            look::wear(look::settings_from(&[look::PHONE_BASE, &[("violet", thumb)][..]].concat()));
            assert_eq!(shown(&i.repo, None).as_deref(), before, "{}, {thumb}", i.name);
            assert!(look::look().settings.violet_stands() == (thumb == "thumb"));
            let others = kept(None).len();
            let Some(Word::Put { back, .. }) = told(form, f("button", "plain"), false) else { panic!("{}", i.name) };
            assert!(back.wire().contains(gone), "{}", back.wire());
            wear(form, false, false, None);
            assert!(look::look().settings.violet_stands() && look::look().is("violet", thumb) && kept(None).len() == others + 1, "{}: it is there, and only it was put on", i.name);
            assert_eq!(shown(&i.repo, None), Some(i.picture.clone()));
            // (while another one is tried, what was there before is what one's own phone shows)
            let tried = Tried { form, before: f("button", "plain"), name: i.name.clone(), sign: i.sign.clone() };
            assert_eq!(shown(&i.repo, Some(&tried)).as_deref(), before);
            wear(without(&i.repo).unwrap(), false, true, None);
            assert!(look::look().settings.violet_stands() == (thumb == "thumb") && kept(None).len() == others);
        }
    }
    plain();
    look::put_on("violet", "thumb");
    let (repo, on) = ("own.button/lit", || (look::look().is("button", "lit"), look::look().is("violet", "thumb")));
    assert_eq!((on(), shown(repo, None).as_deref(), came(repo), without(repo)), ((false, true), Some("own.button/plain.png"), false, Some(f("button", "plain"))));
    let has = kept(None).len();
    wear(form(repo).unwrap(), false, false, None);
    assert!(on() == (true, true) && kept(None).len() == has + 1 && kept(None).iter().any(|k| k.name == "Her own light"));
    wear(without(repo).unwrap(), false, true, None);
    assert!(on() == (false, true) && kept(None).len() == has);
    look::wear(look::Settings::default());
}

/// (The owner, 28 December, of the word a space writes: "use our liquid design but in the color of the keyboard tones".) It is off until somebody puts it on; that and taking it off changes this one setting, and the keyboard stays the one it is.
#[test]
fn the_words_over_the_keys_lie_in_liquid_with_one_setting_of_its_own() {
    let _look = look::hold_worn();
    plain();
    look::put_on("keyboard", "round");
    let (repo, on) = ("own.words/liquid", || (look::look().is("words", "liquid"), look::look().is("keyboard", "round")));
    assert_eq!((on(), shown(repo, None).as_deref(), came(repo), without(repo)), ((false, true), Some("own.words/plain.png"), false, Some(f("words", "plain"))));
    let has = kept(None).len();
    wear(form(repo).unwrap(), false, false, None);
    assert!(on() == (true, true) && kept(None).len() == has + 1 && kept(None).iter().any(|k| k.name == "Liquid words"));
    wear(without(repo).unwrap(), false, true, None);
    assert!(on() == (false, true) && kept(None).len() == has);
    look::wear(look::Settings::default());
}

/// (The owner, 28 December: "I don't want the flower as the base … I want our well designed, not wobbly ring".) An app that is made is Violet's ring on every phone. Her dots (752), a flower that grows and a blossom that opens (both drawn anew
/// that evening: "a beautiful, hand-drawn Zeitraffer") can be had: whoever puts one on sees it everywhere at once, for whatever shows such an app asks one place (faceplate/made.rs), and taken off, her ring is back.
#[test]
fn what_one_sees_while_she_works_is_put_on_with_one_setting() {
    use violet::faceplate::made::{self, Form as Size, Made, What};
    let _look = look::hold_worn();
    plain();
    // (they make the outline of a tile, which reaches further into the corners than a ring; and nothing stands in the middle of either)
    let drawn = || {
        let (mut large, mut small) = (violet::Canvas::new(240, 240), violet::Canvas::new(240, 240));
        Made::at(What::App, Size::Large, 100.0, 1.0).draw(&mut large, 60.0, 60.0, 100.0, 0xFFFF_FFFF);
        made::small(&mut small, (60.0, 60.0), 100.0, What::App, 1.0, 5.0, 0xFFFF_FFFF);
        [large, small].map(|cv| {
            assert!((90..150).all(|y| (90..150).all(|x| cv.get(x, y) & 0xFF < 60)));
            (0..240 * 240).filter(|i: &i32| cv.get(i % 240, i / 240) & 0xFF > 60).map(|i| (i % 240 - 120).abs().min((i / 240 - 120).abs())).max().unwrap()
        })
    };
    let (repo, ring) = ("own.work/dots", drawn());
    assert_eq!((shown(repo, None).as_deref(), came(repo), without(repo)), (Some("own.work/ring.png"), false, Some(f("work", "ring"))));
    wear(form(repo).unwrap(), false, false, None);
    let dots = drawn();
    assert_eq!(kept(None).into_iter().map(|k| k.name).collect::<Vec<_>>(), ["Dots"]);
    assert!(dots.iter().zip(ring).all(|(d, r)| *d > r + 2), "{ring:?} {dots:?}");
    wear(without(repo).unwrap(), false, true, None);
    assert_eq!((drawn(), kept(None).len()), (ring, 0));
    // (a flower has her heart where a ring has nothing; the two are not the same one; and nothing of it is there once it is taken off)
    let sums = |share: f32| {
        let (mut large, mut small) = (violet::Canvas::new(240, 240), violet::Canvas::new(240, 240));
        Made::at(What::App, Size::Large, 100.0, share).draw(&mut large, 60.0, 60.0, 100.0, 0xFFFF_FFFF);
        made::small(&mut small, (60.0, 60.0), 100.0, What::App, share, 5.0, 0xFFFF_FFFF);
        [large, small].map(|cv| cv.px.iter().map(|p| u64::from(p & 0xFF)).sum::<u64>())
    };
    let mut all = vec![sums(1.0)];
    for (id, name) in [("flower", "Flower"), ("blossom", "Blossom")] {
        let repo = format!("own.work/{id}");
        assert_eq!((shown(&repo, None).as_deref(), came(&repo), without(&repo)), (Some("own.work/ring.png"), false, Some(f("work", "ring"))));
        wear(form(&repo).unwrap(), false, false, None);
        assert!(made::flower() && kept(None).into_iter().map(|k| k.name).collect::<Vec<_>>() == [name]);
        assert!(sums(0.1).iter().zip(sums(1.0)).all(|(young, bloom)| *young > 0 && young * 2 < bloom), "it has grown");
        all.push(sums(1.0));
        wear(without(&repo).unwrap(), false, true, None);
        assert!(!made::flower() && sums(1.0) == all[0]);
    }
    assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
    look::wear(look::Settings::default());
}

/// What a phone keeps in its settings (`fp.*`), and what it asks of them: the runtime's own rules for a value (one word, at most 64 letters: runtime/open/device.rs `sys_set`).
#[derive(Default, Clone, PartialEq, Debug)]
struct Stored(std::collections::BTreeMap<String, String>);
impl Stored {
    fn sys(&mut self, c: &str) -> String {
        let words: Vec<&str> = c.split_whitespace().collect();
        match words[..] {
            ["set", key, value] if value.len() <= 64 => {
                self.0.insert(key.into(), value.into());
                "ok".into()
            }
            ["get", key] => self.0.get(key).cloned().unwrap_or_else(|| "error".into()),
            ["get-prefix", with] => self.0.iter().filter(|(k, _)| k.starts_with(with)).map(|(k, v)| format!("{k}={v}\n")).collect(),
            _ => panic!("{c}"),
        }
    }
    /// It is put on, by an application that wears what `drawn` makes of the settings.
    fn puts(&mut self, form: Form) {
        let worn = look::read_by(&mut |c| self.sys(c));
        drop(look::put_on_by(worn, form.key, form.value, &mut |c| self.sys(c)));
    }
    /// The phone starts again, and this is what it wears.
    fn starts(&mut self) -> look::Settings {
        let was = self.clone();
        let worn = look::read_by(&mut |c| self.sys(c));
        assert_eq!(*self, was, "a start changes nothing");
        worn
    }
}

/// (The owner, 28 December: "all variations we liked, put them in the OS Store".) Each one of them is real: put on, by day or at night, it is another setting, and the phone that starts again still has it and nothing else that
/// is another; taken off, everything is as it was before, to the letter. So it is with all of them on at once.
#[test]
fn each_of_them_is_put_on_taken_off_and_outlives_a_restart_by_day_and_at_night() {
    let _look = look::hold_worn();
    look::wear(look::settings_from(look::PHONE_BASE));
    for (when, more) in [("by day", &[][..]), ("at night", &[("appearance", "dark"), ("ground", "950"), ("box", "850"), ("day", "studio_theme_theme")])] {
        let mut phone = Stored::default();
        for (key, value) in look::PHONE_BASE.iter().chain(more).chain(&[("v", "21")]) {
            phone.sys(&format!("set fp.{key} {value}"));
        }
        // (each has been the phone's own once: then it is stored, and not only what nobody said)
        parts().filter_map(|p| without(p.at)).for_each(|own| {
            phone.sys(&format!("set fp.{} {}", own.key, own.value));
        });
        let (first, plain) = (phone.clone(), phone.starts());
        for one in all() {
            let (form, own) = (one.form(), without(&one.at().repo).unwrap());
            phone.puts(form);
            let worn = phone.starts();
            assert_eq!(worn.get(form.key), form.value, "{} {when}", one.name);
            assert_eq!(worn == plain, one.came(), "{} {when}: it is another phone, if it is not the phone's own", one.name);
            for part in parts().filter(|p| p.key != form.key) {
                assert_eq!(worn.get(part.key), plain.get(part.key), "{} {when}: nothing of {}", one.name, part.key);
            }
            assert_eq!((worn.look.as_str(), worn.dark_appearance()), (plain.look.as_str(), plain.dark_appearance()), "{} {when}", one.name);
            phone.puts(own);
            assert_eq!(phone, first, "{} {when}: and off", one.name);
        }
        let last: Vec<&One> = parts().filter_map(|p| all().filter(|o| PARTS[o.part].key == p.key && !o.came()).last()).collect();
        last.iter().for_each(|o| phone.puts(o.form()));
        let worn = phone.starts();
        assert!(last.len() == parts().count() && last.iter().all(|o| worn.get(PARTS[o.part].key) == o.id), "all at once {when}");
        last.iter().for_each(|o| phone.puts(without(&o.at().repo).unwrap()));
        assert_eq!(phone, first, "and all off {when}");
        // (what somebody has put into the control center, which is none of these: stored, read by the phone that starts, and gone again)
        phone.puts(form("own.controls/w+nd-L-S").unwrap());
        let worn = phone.starts();
        assert!(worn.controls == "w+nd-L-S" && worn != plain && plain.controls == look::USUAL, "{when}");
        phone.puts(without("own.controls/w+nd-L-S").unwrap());
        assert!(phone.starts() == plain, "{when}");
    }
    look::wear(look::Settings::default());
}

/// Ivory is the one whose picture is Home, and it is compared with Home as it is. Firm sliders are felt by the next finger.
#[test]
fn ivory_and_firm_sliders_are_what_they_say() {
    let _look = look::hold_worn();
    plain();
    look::wear(look::settings_from(look::PHONE_BASE));
    // (what every application that is drawn on white has for its white, this store too: `look::by_day`)
    let ground = || look::of_day(0xFFFF_FFFF) & 0xFF_FFFF;
    let item = items().into_iter().find(|i| i.repo == "own.pages/ivory").unwrap();
    assert!(item.shows_home() && shown(&item.repo, None).is_none() && ground() == 0xFF_FFFF);
    wear(form(&item.repo).unwrap(), false, false, None);
    assert_eq!((ground(), look::look().ground.chassis & 0xFF_FFFF, look::look().boxes.key & 0xFF_FFFF), (0xE0_DFD8, 0xE0_DFD8, 0xF3_F2ED), "the owner's picture of it");
    wear(without(&item.repo).unwrap(), false, true, None);
    assert_eq!((ground(), look::look().settings.clone()), (0xFF_FFFF, look::settings_from(look::PHONE_BASE)));
    // a line pulled past its end, before and after
    use violet::faceplate::slider::{Slider, LINE};
    let gives = |s: &mut Slider| {
        s.down(100.0);
        s.pull(150.0);
        // (what stands beside it keeps its place: the line itself gets longer)
        let out = s.stretch()[1];
        s.up(0.0);
        for _ in 0..120 {
            s.step(1.0 / 60.0, false);
        }
        out
    };
    let (mut line, repo) = (Slider::new(LINE, 226.0, 0, 1.0), "own.sliders/firm");
    assert!(gives(&mut line) > 2.0 && shown(repo, None).as_deref() == Some("own.sliders/weight.png"));
    wear(form(repo).unwrap(), false, false, None);
    assert_eq!(gives(&mut line), 0.0);
    wear(without(repo).unwrap(), false, true, None);
    assert!(gives(&mut line) > 2.0);
    look::wear(look::Settings::default());
}

#[test]
fn a_moment_says_what_was_on_for_each_part() {
    let c = |repo: &str| (Ref { repo: repo.into(), commit: String::new() }, String::new(), String::new());
    let values = |l: &[Change]| of(l).iter().map(|f| f.value).collect::<Vec<_>>();
    assert_eq!(values(&[])[..5], ["rough", "hill", "side", "called", "black"]);
    let list = [c("ann/snow"), c("icons/loop"), c("own.violet/thumb"), c("icons/none"), c("own.side/stays"), c("own.text/smoke")];
    assert_eq!(values(&list)[..5], ["loop", "hill", "thumb", "stays", "smoke"]);
    assert_eq!(built(&list).iter().map(|c| c.0.repo.as_str()).collect::<Vec<_>>(), ["ann/snow"], "none of them goes to the Mac");
}

#[test]
fn the_top_edge_says_what_is_on_now_with_the_way_back() {
    use violet::top::What;
    let words = |s: &Say| match &s.what {
        What::Note { title, line, key, runs, .. } => (format!("{title}, {line}"), key.clone(), *runs, s.sign.clone()),
        _ => panic!("a message"),
    };
    let is = |a: &str, key: &str, sign: &str| (a.to_string(), key.to_string(), !key.is_empty(), sign.to_string());
    let put = |a: Form, b: Form, off: bool| match told(a, b, off) {
        Some(Word::Put { before, said, back }) => (before.value, words(&said), words(&back)),
        other => panic!("{other:?}"),
    };
    let icons = |v: &str| f("iconTheme", v);
    assert_eq!(put(icons("pebble"), icons("rough"), false), ("rough", is("Pebble, On your phone", "Go back", "pebble/home"), is("Your old icons are back, ", "", "home")));
    assert_eq!(put(icons("loop"), icons("pebble"), false).2, is("Pebble is back, ", "", "pebble/home"));
    assert_eq!(put(icons("rough"), icons("loop"), true), ("loop", is("Loop, Removed", "Undo", "loop/home"), is("Loop is back, ", "", "loop/home")));
    // the control center: both have a name, and taken off it says so
    assert_eq!(put(f("control", "slim"), f("control", "hill"), false), ("hill", is("Slim, On your phone", "Go back", "pill"), is("Hill is back, ", "", "pill")));
    assert_eq!(put(f("control", "hill"), f("control", "slim"), false).1, is("Hill, On your phone", "Go back", "pill"));
    assert_eq!(put(f("control", "hill"), f("control", "slim"), true).1, is("Slim, Removed", "Undo", "pill"));
    assert_eq!(put(f("violet", "thumb"), f("violet", "side"), false).2, is("Violet comes as before, ", "", "thumb"));
    assert_eq!(put(f("textmenu", "smoke"), f("textmenu", "black"), false), ("black", is("Smoke, On your phone", "Go back", "words"), is("Your text menu is back, ", "", "words")));
    assert!(told(icons("rough"), icons("rough"), true).is_none() && told(icons("loop"), icons("loop"), false).is_none(), "nothing changed");
}

/// (26 December, seen in the emulator: "At your thumb rem…".) A bar of the top edge has its sign, then the words from 100 on, in 14, and a key whose
/// right end is at 312 and 10 clear of them (../../topedge/src/card.rs `WORDS_X`, `keys`, `ends`; draw.rs `cap_width`, `T14`). Whatever is put on
/// where anything else of its part was, or taken off, and then taken back: both lines have room.
#[test]
fn nothing_is_cut_at_the_top_edge() {
    use violet::{faceplate::{Style, Typography}, top::What};
    let _look = look::hold_worn();
    plain();
    let f = Typography::load();
    let small = Style { mono: false, size: 14.0, line: 20.0, weight: 400, tracking_em: -0.006, uppercase: false };
    let mut said = 0;
    let mut fits = |s: &Say| {
        let What::Note { title, line, key, .. } = &s.what else { panic!("a message") };
        let ends = if key.is_empty() { 308.0 } else { 312.0 - (f.width(small, key) + 40.0).max(56.0).round() - 10.0 };
        for words in [title, line] {
            assert!(f.width(small, words) <= ends - 100.0, "{words}: {} of {}", f.width(small, words), ends - 100.0);
        }
        said += 1;
    };
    for one in all() {
        let part = &PARTS[one.part];
        let others = look::OPTIONS.iter().find(|o| o.0 == part.key).unwrap().1.iter().filter_map(|v| Form::of(part.key, v));
        for other in others.filter(|o| *o != one.form()) {
            for word in [told(one.form(), other, false), told(other, one.form(), false), told(other, one.form(), true)].into_iter().flatten() {
                let Word::Put { said, back, .. } = word else { panic!() };
                fits(&said);
                fits(&back);
            }
        }
        // its name beside the camera, while it is tried and when it stays (../../home/src/changed.rs; topedge/src/card.rs `WORD_MOST`)
        assert!(f.width(small, one.name) <= 96.0, "{}", one.name);
    }
    assert!(said > 60, "{said}");
    look::wear(look::Settings::default());
}

/// (The owner, 28 December: "so when someone downloads it appears on there".) What the store puts on is among the keyboards of this phone from then on, also while another one is in use; what it takes off is not.
#[test]
fn what_is_got_here_is_in_the_keyboards_own_list() {
    use violet::keyboard::boards;
    let _look = look::hold_worn();
    plain();
    let stored = std::sync::Arc::new(std::sync::Mutex::new(Stored::default()));
    let of = stored.clone();
    violet::device::answers(Some(Box::new(move |line: &str| if line.starts_with("get ") || line.starts_with("set ") { of.lock().unwrap().sys(line) } else { "error".into() })));
    let names = || [&boards::KEYS[..], &boards::MORE].iter().flat_map(|all| boards::here(all)).map(|b| b.name).collect::<Vec<_>>();
    assert_eq!(names(), ["Plain keys"]);
    let all: Vec<&One> = ALL.iter().filter(|o| matches!(PARTS[o.part].key, "keyboard" | "words") && !o.came()).collect();
    assert_eq!(all.len(), boards::KEYS.len() - 1 + boards::MORE.len(), "the store has every keyboard there is");
    for o in &all {
        wear(o.form(), false, false, None);
        look::put_on(PARTS[o.part].key, without(&o.at().repo).unwrap().value);
        assert!(names().contains(&o.name), "{} is on this phone, though it is not in use: {:?}", o.name, names());
    }
    for o in &all {
        wear(o.form(), false, false, None);
        wear(without(&o.at().repo).unwrap(), false, true, None);
        assert!(!names().contains(&o.name), "{} was taken off", o.name);
    }
    assert_eq!(names(), ["Plain keys"]);
    violet::device::answers(None);
    look::wear(look::Settings::default());
}
