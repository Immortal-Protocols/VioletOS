use super::*;

fn phone() -> Vec<App> {
    let s = Sources {
        installed: ".free\t900\t\npython\t9000\tPython\tpackage\ntide-table\t9000\tTide Table\nsunslip\t100\tSunslip\nrounds\t100\tRounds\nlocomo\t1\tLocomo\nbad name\t1\tNo\n".into(),
        home: "agent\tAgent\nhome\tHome\nmusic\tMusic\nchess\tChess\nladybird\tLadybird\nstore\tStore\nosstore\tOS Store\nsunslip\tSunslip\nbitchat\tbitchat\npixels\tIcons\n".into(),
        names: "fp.names.music=My+Songs\nfp.names.chess=-\n".into(),
        mine: "fp.mine.sunslip=arcade\nfp.mine.gone=clock\nfp.mine.rounds=-\n".into(),
    };
    apps(&s, &[(String::new(), "Tide table".into(), 0), ("music".into(), "Music".into(), 0)])
}

/// What the marker draws for a sign: the app's own, else the first letter of what it is called.
fn drawn(sign: &str) -> String {
    match violet::faceplate::initial::Is::of(sign) {
        violet::faceplate::initial::Is::Own(id) => format!("own:{id}"),
        violet::faceplate::initial::Is::Drawn(name) => name,
    }
}

#[test]
fn the_apps_are_called_as_on_home_and_ones_own_are_known() {
    let _worn = violet::faceplate::look::hold_worn();
    let all: Vec<String> = phone().into_iter().map(|a| format!("{} {} {} {:?}", a.name, a.title.replace(' ', "_"), drawn(&a.sign), a.whose)).collect();
    assert_eq!(all, ["store App_Store store Phone", "chess Chess chess Phone", "pixels Icons pixels Phone", "ladybird Ladybird browser Phone", "bitchat Messages messages Phone", "music My_Songs music Phone", "rounds Rounds letter/R Put", "sunslip Sunslip letter/S Mine", "tide-table Tide_Table letter/T Mine"]);
    // (nobody has said anything: nothing is there)
    assert!(apps(&Sources::default(), &[]).is_empty());
    let called = |w: &str| phone().iter().filter(|a| a.is_called(w)).map(|a| a.title.clone()).collect::<Vec<_>>();
    assert_eq!((called("so"), called(" TABLE "), called("app s"), called("x"), called("").len()), (vec!["My Songs".to_string()], vec!["Tide Table".into()], vec!["App Store".into()], vec![], 9));
}

#[test]
fn what_came_from_the_mac_stays_ones_own() {
    let path = std::env::temp_dir().join(format!("agent-made-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut made = Made::load(path.to_str().unwrap());
    for (name, at) in [("rounds", 0), ("tea", 7_000), ("rounds", 9_000)] {
        made.note(name, Some(at));
    }
    made.note("tea", None);
    made.note("never", None);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "rounds\t9000");
    let again = Made::load(path.to_str().unwrap());
    let s = Sources { installed: "rounds\t100\tRounds\ntea\t100\tTea\n".into(), ..Sources::default() };
    let of = |built| apps(&s, &again.with(built)).into_iter().map(|a| (a.name, a.whose)).collect::<Vec<_>>();
    assert_eq!(of(vec![]), [("rounds".to_string(), Whose::Mine), ("tea".into(), Whose::Put)]);
    assert_eq!(of(vec![(String::new(), "Tea".into())])[1].1, Whose::Mine);
    // (a phone from before knows only the names; the one that was changed last stands first, and those nobody knows the day of after them)
    std::fs::write(&path, "tea\nrounds\t9000\nwest\t9500\n").unwrap();
    let s = Sources { installed: "west\t1\tDead West\nrounds\t100\tRounds\ntea\t100\tA tea timer\n".into(), home: "chess\tChess\n".into(), ..Sources::default() };
    let all = apps(&s, &Made::load(path.to_str().unwrap()).with(vec![("rounds".into(), "Rounds".into())]));
    assert_eq!(all.iter().map(|a| (a.name.as_str(), a.at)).collect::<Vec<_>>(), [("west", 9_500), ("rounds", 9_000), ("tea", 0), ("chess", 0)]);
    let _ = std::fs::remove_file(path);
}

/// What the stores and My Violet write, word for word (apps/open/store/src/front.rs, apps/open/osstore/src/app.rs, apps/open/myviolet/src/hub.rs, apps/open/meld and arcade).
#[test]
fn the_app_is_read_out_of_the_words_that_are_handed_over() {
    let mut all = phone();
    all.push(App { name: "meld".into(), title: "Meld".into(), sign: "meld".into(), whose: Whose::Phone, at: 0 });
    let _worn = violet::faceplate::look::hold_worn();
    let of = |text: &str| read(text, &all).map(|(a, wish)| (a.name, a.title, drawn(&a.sign), wish, a.what));
    let handed = |words: &str| What::Handed(words.into());
    let mod_words = "Mod github.com/Leander/tide-table for me. Copy it to my GitHub and change this:";
    assert_eq!(of(&format!("{mod_words} ")), Some(("tide-table".into(), "Tide Table".into(), "letter/T".into(), String::new(), handed(mod_words))));
    let other = "Mod github.com/Somebody/violet-droplet-volume for me. Copy it to my GitHub and change this:";
    assert_eq!(of(other), Some((String::new(), "Droplet Volume".into(), "fork".into(), String::new(), handed(other))));
    let icons = "Make my own icon set out of Crayon and change this: ";
    assert_eq!(of(icons), Some((String::new(), "Crayon".into(), "look".into(), String::new(), handed(icons.trim()))));
    let mine = "Change Night drops, the change to my phone’s system I made with you: ";
    assert_eq!(of(mine), Some((String::new(), "Night drops".into(), "system".into(), String::new(), handed(mine.trim()))));
    // My Violet, and a game's own key
    assert_eq!(of("Change Sunslip: "), Some(("sunslip".into(), "Sunslip".into(), "letter/S".into(), String::new(), What::App { phone: false })));
    assert_eq!(of("Change Meld:"), Some(("meld".into(), "Meld".into(), "meld".into(), String::new(), What::App { phone: true })));
    assert_eq!(of("Change My Songs: the words larger"), Some(("music".into(), "My Songs".into(), "music".into(), "the words larger".into(), What::App { phone: true })));
    // a new one: with what was looked for, or with nothing
    assert_eq!(of("Make an app for my phone: "), Some((String::new(), "New app".into(), String::new(), String::new(), What::New { plays: false })));
    assert_eq!(of("Make an app for my phone: tides"), Some((String::new(), "New app".into(), String::new(), "tides".into(), What::New { plays: false })));
    for (words, wish) in [("Add a setting:", ""), ("Add a setting: dark icons", "dark icons")] {
        assert_eq!(of(words), Some(("settings".into(), "New setting".into(), "settings".into(), wish.into(), What::Setting)), "{words}");
    }
    assert_eq!(About::setting().says("dark icons", false).1, "Add a setting: dark icons");
    assert_eq!(of("Make me a new game"), Some((String::new(), "New game".into(), String::new(), String::new(), What::New { plays: true })));
    assert_eq!(of("Build an application").map(|a| a.4), Some(What::New { plays: false }));
    // and what is whole already stays what it is
    for words in ["Where is Nieuwmarkt?", "Change the alarm to seven", "Change the time: now", "Take Sunslip back to version 2, Monday", "Draw an icon: a boat", "Mod my phone: larger", "Put Sunslip into the App Store: its code and a finished build", ""] {
        assert_eq!(of(words), None, "{words}");
    }
}

/// (The same sentences are in companion/mac/voice/violet_voice/tests/test_local_inkling.py: that the Mac has its tools ready for each.)
#[test]
fn what_is_sent_is_a_whole_sentence_with_the_wish_in_it() {
    let all = phone();
    let app = |name: &str| About::app(all.iter().find(|a| a.name == name).unwrap());
    assert_eq!(app("tide-table").says(" larger words", true), ("Change Tide Table: larger words".into(), "Change the app Tide Table on my phone. What should be different: larger words.".into()));
    assert_eq!(stands(&app("tide-table").says("larger words", true).0), Some(("Tide Table", "larger words")));
    assert_eq!((stands("Change the time"), stands("A list: milk"), stands("Change : x")), (None, None, None));
    assert_eq!(app("music").says("Make it simpler.", true).1, "Change My Songs, an app that came with my phone. What should be different: Make it simpler.");
    assert_eq!(About::new_one(false).says("a tea timer that rings twice", true), ("A tea timer that rings twice".into(), "Make a new app for my phone. What it should do: a tea timer that rings twice.".into()));
    assert_eq!(About::new_one(true).says("a small puzzle", true).1, "Make a new app for my phone, a game. What kind of game: a small puzzle.");
    // a Mac that would ask back is told not to
    assert!(About::new_one(false).says("a list", false).1.ends_with("What it should do: a list. Build it now, without asking me anything first."));
    // what a store wrote keeps its form
    let words = "Mod github.com/Somebody/violet-droplet-volume for me. Copy it to my GitHub and change this: ";
    let (about, _) = read(words, &all).unwrap();
    for asks in [true, false] {
        let text = format!("{words}bigger drops");
        assert_eq!(about.says("bigger drops", asks), (text.clone(), text));
    }
    // and each step asks for something, and says how an answer can begin
    for about in [about, app("sunslip"), app("music"), About::new_one(false), About::new_one(true)] {
        assert!(about.asks().ends_with('?') && about.hint().ends_with('…'));
    }
}

#[test]
fn a_sentence_without_its_wish_is_asked_for_it() {
    for text in ["Build an app", "make me an app", "Can you build me a new app, please?", "I’d like you to make an app for my phone", "create an application", "Hey Violet, let’s build an app!", "make a new app for me"] {
        assert_eq!(asks_for(text), Some(Lacks::New(false)), "{text}");
    }
    assert_eq!(asks_for("Make me a new game"), Some(Lacks::New(true)));
    for text in ["Mod an app", "change an app", "I want to modify one of my apps", "Edit my app"] {
        assert_eq!(asks_for(text), Some(Lacks::Which), "{text}");
    }
    for text in ["Build an app that rings twice", "make a tea timer", "Make a weather app", "what is an app", "build it", "open the app", "Make apps", "app", "Delete an app", ""] {
        assert_eq!(asks_for(text), None, "{text}");
    }
}
