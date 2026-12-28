//! What is wished for: another look or way of an app that is there, or a new app. (471 and 474 of the canvas, companion/mac/taste/os-store/v18.)
//!
//! Somebody who only says "build an app" is asked back what it should do, and a sentence that ends in a colon is no better. So the agent asks for what is
//! missing before anything is sent: which app, on a page of its own (pages/select.rs), and then what should change, or what a new one should do. What goes
//! to the Mac is always a whole sentence with the wish in it (`About::says`).
//!
//! The stores, My Violet and the games hand their words over in a file (`/tmp/.faceplate-ask`), as they always did. The agent reads the app out of them
//! (`read`) and begins with the second step.

/// Whose an app is, as far as the phone knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// The phone's owner made it with Violet, or it is theirs in the App Store.
    Mine,
    /// Somebody put it here.
    Put,
    /// It came with the phone.
    Phone,
}

/// An app of this phone: what it is opened by, what it is called and its sign, the same as on Home and in My Violet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub title: String,
    pub sign: String,
    pub whose: Whose,
    /// When it was made or changed last, seconds since 1970; 0: nobody knows.
    pub at: i64,
}

/// Where the phone says what is on it.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// `installed`: name, size and title of what somebody put here.
    pub installed: String,
    /// `/apps/.home`: name and title of everything.
    pub home: String,
    /// `fp.names.ID=…`: what somebody called an app; `fp.mine.ID=…`: which are one's own in the App Store.
    pub names: String,
    pub mine: String,
}

/// Not to be changed by anybody: Violet herself, where changes come from, and Home, which is no app.
const NOT: [&str; 3] = ["agent", "osstore", "home"];
/// An older app that stands behind one of the phone's own.
const BEHIND: [(&str, &str); 3] = [("locomo", "music"), ("violet-repos", "store"), ("faceplate-notes", "notes")];

/// The name of an app by what it is opened by, where nobody has said another ("tide-table": "Tide Table").
fn told(name: &str) -> String {
    name.split(['-', '_']).filter(|w| !w.is_empty()).map(|w| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// The value of one of the shared settings: `+` is a space, and `%2B` a plus.
fn plain(value: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = value.trim().bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'+' => out.push(b' '),
            b'%' => {
                let two: Vec<u8> = bytes.by_ref().take(2).collect();
                match std::str::from_utf8(&two).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => out.push(b),
                    None => out.extend([b'%'].iter().chain(&two)),
                }
            }
            _ => out.push(b),
        }
    }
    String::from_utf8_lossy(&out).trim().into()
}

/// Something that was made with Violet: its name, or its title where only that is known, and when it came.
pub type Built = (String, String, i64);

/// The apps of this phone that can be changed: those that were made last first, then by their names. `built`: what was made here.
pub fn apps(s: &Sources, built: &[Built]) -> Vec<App> {
    let said = |all: &str, before: &str| -> Vec<(String, String)> {
        all.lines().filter_map(|l| l.trim().strip_prefix(before)?.split_once('=')).filter(|(_, v)| !matches!(v.trim(), "" | "-")).map(|(id, v)| (id.to_string(), v.to_string())).collect()
    };
    let (names, mine) = (said(&s.names, "fp.names."), said(&s.mine, "fp.mine."));
    let of = |all: &[(String, String)], id: &str| all.iter().find(|n| n.0 == id).map(|n| n.1.clone());
    // (a package, such as Python, has a fourth word and is no app; what is left free is no app either)
    let put = s.installed.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        matches!(f.as_slice(), [name, _, title] if !name.starts_with('.') && !title.trim().is_empty()).then(|| (f[0].trim(), f[2].trim(), true))
    });
    let came = s.home.lines().filter_map(|l| l.split_once('\t')).map(|(n, t)| (n.trim(), t.trim(), false));
    let mut out: Vec<App> = Vec::new();
    for (name, title, put) in put.chain(came) {
        if !crate::secure_name(name) || NOT.contains(&name) || out.iter().any(|a| a.name == name) {
            continue;
        }
        let own = match name {
            "store" => "App Store".into(),
            "bitchat" => "Messages".into(),
            _ if title.is_empty() => told(name),
            _ => title.to_string(),
        };
        let is_mine = of(&mine, name);
        let own_one = built.iter().filter(|(n, t, _)| put && if n.is_empty() { t.eq_ignore_ascii_case(title) } else { n == name });
        let at = own_one.clone().map(|b| b.2).max().unwrap_or(0);
        let made = is_mine.is_some() || own_one.count() > 0;
        let title = of(&names, name).map(|n| plain(&n)).filter(|n| !n.is_empty()).unwrap_or(own);
        out.push(App { name: name.into(), sign: violet::shop::parts::of_app(name, &title), title, whose: if made { Whose::Mine } else if put { Whose::Put } else { Whose::Phone }, at });
    }
    let there: Vec<String> = out.iter().map(|a| a.name.clone()).collect();
    out.retain(|a| !BEHIND.iter().any(|(old, new)| a.name == *old && there.iter().any(|n| n == new)));
    out.sort_by_key(|a| (std::cmp::Reverse(a.at), a.title.to_lowercase(), a.name.clone()));
    out
}

/// The apps that came from the Mac onto this phone, by what they are opened by, and when each did last: they were made with Violet. The Mac's own list goes back a few days
/// only. In the file a line is a name, and a tab and the second it came (the first ones have none).
#[derive(Default)]
pub struct Made {
    names: Vec<(String, i64)>,
    pub path: Option<String>,
}
pub const MADE: &str = "/data/agent.made";
impl Made {
    pub fn load(path: &str) -> Made {
        let line = |l: &str| {
            let (name, at) = l.split_once('\t').unwrap_or((l, ""));
            crate::secure_name(name).then(|| (name.to_string(), at.trim().parse().unwrap_or(0)))
        };
        let names = std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(line).collect();
        Made { names, path: Some(path.into()) }
    }
    /// One came, at this time, or it is gone.
    pub fn note(&mut self, name: &str, came: Option<i64>) {
        if came.is_none() && self.names.iter().all(|n| n.0 != name) {
            return;
        }
        self.names.retain(|n| n.0 != name);
        if let Some(at) = came {
            self.names.push((name.into(), at));
        }
        let over = self.names.len().saturating_sub(200);
        self.names.drain(..over);
        if let Some(path) = &self.path {
            let all: Vec<String> = self.names.iter().map(|(name, at)| if *at > 0 { format!("{name}\t{at}") } else { name.clone() }).collect();
            if let Err(e) = std::fs::write(path, all.join("\n")) {
                println!("agent: could not keep what was made: {e}");
            }
        }
    }
    /// With what the Mac's list says, for `apps`.
    pub fn with(&self, built: Vec<(String, String)>) -> Vec<Built> {
        self.names.iter().map(|(name, at)| (name.clone(), String::new(), *at)).chain(built.into_iter().map(|(name, title)| (name, title, 0))).collect()
    }
}

impl App {
    /// It has this word at the beginning of one of its own.
    pub fn is_called(&self, sought: &str) -> bool {
        let (title, sought) = (self.title.to_lowercase(), sought.trim().to_lowercase());
        title.starts_with(&sought) || title.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&sought))
    }
}

/// What the words in the field are about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    /// What it is opened by; empty: it is not on this phone.
    pub name: String,
    pub title: String,
    pub sign: String,
    pub what: What,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// An app that is to be changed, and whether it came with the phone.
    App { phone: bool },
    /// One that is not there yet, and whether it is to be a game.
    New { plays: bool },
    /// A setting the phone does not have (Settings, "Add a setting").
    Setting,
    /// Something a store has, and the words it came with.
    Handed(String),
}

impl About {
    pub fn app(app: &App) -> About {
        About { name: app.name.clone(), title: app.title.clone(), sign: app.sign.clone(), what: What::App { phone: app.whose == Whose::Phone } }
    }
    pub fn new_one(plays: bool) -> About {
        About { name: String::new(), title: if plays { "New game" } else { "New app" }.into(), sign: String::new(), what: What::New { plays } }
    }
    pub fn setting() -> About {
        About { name: "settings".into(), title: "New setting".into(), sign: "settings".into(), what: What::Setting }
    }
    pub fn is_new(&self) -> bool {
        matches!(self.what, What::New { .. })
    }
    /// What is asked.
    pub fn asks(&self) -> &'static str {
        match self.what {
            What::New { plays: true } => "What kind of game?",
            What::New { .. } | What::Setting => "What should it do?",
            _ => "What should change?",
        }
    }
    /// How an answer can begin.
    pub fn hint(&self) -> &'static str {
        match self.what {
            What::New { plays: true } => "One where …",
            What::New { .. } => "An app that …",
            What::Setting => "A setting that …",
            _ => "Make it …",
        }
    }
    /// The wish as it stands in the talk, and the whole sentence the Mac is told. `asks`: the Mac shows a plan first and waits for a yes; one that does not
    /// would ask back what it was told already.
    pub fn says(&self, wish: &str, asks: bool) -> (String, String) {
        let wish = wish.trim();
        let (shown, told) = match &self.what {
            What::App { phone } => {
                let which = if *phone { format!("{}, an app that came with my phone", self.title) } else { format!("the app {} on my phone", self.title) };
                (format!("Change {}: {wish}", self.title), format!("Change {which}. What should be different: {}", sentence(wish)))
            }
            What::New { plays } => {
                // (it is an app also when one plays it: a Mac that looks for that word before it has its tools ready would only talk about a game)
                let what = if *plays { ", a game. What kind of game" } else { ". What it should do" };
                (first_large(wish), format!("Make a new app for my phone{what}: {}", sentence(wish)))
            }
            // (it is a change of the phone itself, and the Mac knows it by these words)
            What::Setting => {
                let text = format!("Add a setting: {wish}");
                return (text.clone(), text);
            }
            // (as the store wrote it)
            What::Handed(words) => {
                let text = format!("{} {wish}", words.trim_end());
                return (text.clone(), text);
            }
        };
        (shown, if asks { told } else { format!("{told} Build it now, without asking me anything first.") })
    }
}

/// What stands in the talk of a wish for an app that is there: the app, and what should be different (`About::says`).
pub fn stands(text: &str) -> Option<(&str, &str)> {
    let (title, wish) = text.strip_prefix("Change ")?.split_once(": ")?;
    (!title.is_empty() && title.chars().count() <= 40 && !wish.trim().is_empty()).then(|| (title, wish.trim()))
}

fn sentence(text: &str) -> String {
    if text.ends_with(['.', '!', '?', '…']) { text.into() } else { format!("{text}.") }
}
fn first_large(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or(String::new(), |c| c.to_uppercase().chain(all).collect())
}

/// Words another app hands over: what they are about, and what of the wish is in them already. None: they are words like others.
pub fn read(text: &str, apps: &[App]) -> Option<(About, String)> {
    let text = text.trim();
    let some = |about: About, wish: &str| Some((about, wish.trim().to_string()));
    // ---- something in a store: "Mod github.com/OWNER/REPO for me. Copy it to my GitHub and change this: "
    if let Some(rest) = text.strip_prefix("Mod ") {
        let (words, wish) = split(text)?;
        let repo = rest.split_whitespace().next()?.trim_start_matches("https://").strip_prefix("github.com/")?;
        let id = repo.trim_end_matches('/').rsplit('/').next().filter(|r| !r.is_empty())?;
        let known = apps.iter().find(|a| a.name == id || a.whose != Whose::Phone && told(id).eq_ignore_ascii_case(&a.title));
        let title = known.map_or_else(|| told(id.strip_prefix("violetos-").or(id.strip_prefix("violet-")).filter(|r| !r.is_empty()).unwrap_or(id)), |a| a.title.clone());
        return some(About { name: known.map_or(String::new(), |a| a.name.clone()), title, sign: known.map_or("fork".into(), |a| a.sign.clone()), what: What::Handed(words.into()) }, wish);
    }
    if let Some(rest) = text.strip_prefix("Make my own icon set out of ") {
        let (words, wish) = split(text)?;
        let title = rest.split(" and change this").next()?.trim();
        return some(About { name: String::new(), title: title.into(), sign: "look".into(), what: What::Handed(words.into()) }, wish);
    }
    if let Some(rest) = text.strip_prefix("Change ") {
        let (words, wish) = split(text)?;
        let which = rest[..words.len() - "Change ".len()].trim_end_matches(':').trim();
        // ---- "Change NAME, the change to my phone’s system I made with you: "
        if let Some(title) = which.split_once(", the change to my phone").map(|w| w.0) {
            return some(About { name: String::new(), title: title.into(), sign: "system".into(), what: What::Handed(words.into()) }, wish);
        }
        // ---- "Change NAME: ", of an app that is here
        return apps.iter().find(|a| a.title.eq_ignore_ascii_case(which)).and_then(|a| some(About::app(a), wish));
    }
    // ---- a setting the phone does not have, with what somebody looked for in vain, or with nothing: "Add a setting: "
    if let Some(wish) = text.strip_prefix("Add a setting:") {
        return some(About::setting(), wish);
    }
    // ---- a new one, with what somebody looked for in vain, or with nothing: "Make an app for my phone: "
    if let Some(wish) = text.strip_prefix("Make an app for my phone:") {
        return some(About::new_one(false), wish);
    }
    match asks_for(text)? {
        Lacks::New(plays) => some(About::new_one(plays), ""),
        Lacks::Which => None,
    }
}
/// The words up to a colon, with it, and what stands after it. (The one of an address is none.)
fn split(text: &str) -> Option<(&str, &str)> {
    let at = text.match_indices(':').map(|m| m.0).find(|&i| !text[i..].starts_with("://"))?;
    Some((&text[..=at], &text[at + 1..]))
}

/// What a sentence leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lacks {
    /// What a new app, or game, should do.
    New(bool),
    /// Which app is meant.
    Which,
}
/// "Build an app", and nothing more: that has to be asked for. Any word that says something about it is a wish already.
pub fn asks_for(text: &str) -> Option<Lacks> {
    const FILL: [&str; 41] = [
        "please", "violet", "hey", "hi", "hello", "ok", "okay", "can", "could", "would", "will", "you", "i", "want", "wanna", "id", "like", "to", "lets", "let", "us", "me", "a", "an", "the", "another", "one", "some", "new", "small", "own", "my", "for", "phone", "this", "just", "now", "of", "on", "need", "d",
    ];
    let words: Vec<String> = text.to_lowercase().replace(['’', '\''], "").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
    let said: Vec<&str> = words.iter().map(String::as_str).filter(|w| !FILL.contains(w)).collect();
    let [does, what] = said[..] else { return None };
    let (plays, several) = match what {
        "app" | "application" => (false, false),
        "apps" | "applications" => (false, true),
        "game" => (true, false),
        "games" => (true, true),
        _ => return None,
    };
    match does {
        "make" | "build" | "create" | "write" | "code" | "design" | "program" | "develop" if !several => Some(Lacks::New(plays)),
        "mod" | "modify" | "change" | "edit" | "customize" | "customise" => Some(Lacks::Which),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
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
}
