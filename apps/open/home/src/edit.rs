use crate::{bento::TileSize, ui::App};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    sync::Mutex,
};

const FILE: &str = "/data/home.layout";
const TEMP: &str = "/data/home.layout.tmp";
pub const SUGGEST: &str = "suggest-";
/// The reference's offer of an application that is not there (the Mac draws the design's
/// scenes with it; the phone shows only what is built: `on_home`).
const CATALOG: [(&str, &str, &str); 5] = [
    ("weather", "Weather", "weather"),
    ("browser", "Browser", "ladybird"),
    ("camera", "Camera", "obskura"),
    ("messages", "Messages", "buzz"),
    ("calendar", "Calendar", "calendar"),
];

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub order: Vec<String>,
    pub hidden: HashSet<String>,
    pub sizes: HashMap<String, TileSize>,
    /// The games that have a tile on Home (`homeGames`, Round 25): set in the Arcade, so kept
    /// in the shared settings (games.rs), not in this file. Read when Home is shown.
    #[serde(skip)]
    pub games: Vec<String>,
    /// (9 Dec) the names their owner gave applications (the hold menu's Rename, os/appsheets.js
    /// `renameSheet`), by id: kept in the shared settings `fp.names.<id>` as My Violet keeps them
    /// (apps/open/myviolet/src/mine.rs: spaces as `+`, `-` no new name), read when Home is shown
    #[serde(skip)]
    pub names: HashMap<String, String>,
    /// (9 Dec) the applications opened from Home last, the newest first (os/shell.js
    /// `state.recent`, four): what search offers before anything is typed, in Studio
    pub recent: Vec<String>,
}

/// A name as one word for a setting, and back (as My Violet writes it).
fn encode(name: &str) -> String {
    name.replace('%', "%25").replace('+', "%2B").replace(' ', "+")
}

fn decode(word: &str) -> String {
    word.replace('+', " ").replace("%2B", "+").replace("%25", "%")
}

/// The names given, as Home last read or wrote them (the tiles print them).
static NAMES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The name its owner gave the application `id`, if one was given.
pub fn renamed(id: &str) -> Option<String> {
    NAMES.lock().ok()?.iter().find(|(k, _)| k == id).map(|(_, v)| v.clone())
}
impl Layout {
    pub fn load() -> Self {
        let mut layout: Self = fs::read(FILE)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        layout.games = crate::games::read();
        layout
    }
    /// The names given are what the tiles print from here on.
    pub fn publish_names(&self) {
        if let Ok(mut n) = NAMES.lock() {
            *n = self.names.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        }
    }
    /// The application `id` is called `name` from now on (its own `title` again: forgotten).
    pub fn rename(&mut self, id: &str, name: &str, title: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let key = format!("fp.names.{id}");
        if name == title {
            self.names.remove(id);
            violet::sys(&format!("set {key} -"));
        } else {
            let name: String = name.chars().take(24).collect();
            violet::sys(&format!("set {key} {}", encode(&name)));
            self.names.insert(id.to_string(), name);
        }
        self.publish_names();
    }
    /// The application `id` was opened from Home: it is the first of the ones used last.
    pub fn used(&mut self, id: &str) {
        if self.recent.first().is_some_and(|r| r == id) || id.starts_with(SUGGEST) {
            return;
        }
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(4);
        if let Err(err) = self.save() {
            println!("home: layout save: {err}");
        }
    }
    /// The names given to `ids`, read from the shared settings.
    pub fn read_names<'a>(&mut self, ids: impl Iterator<Item = &'a str>) {
        self.names.clear();
        for id in ids {
            let v = violet::sys(&format!("get fp.names.{id}"));
            let v = v.trim();
            if !v.is_empty() && v != "-" && !v.starts_with("error") {
                self.names.insert(id.to_string(), decode(v));
            }
        }
        self.publish_names();
    }
    /// The application `id` leaves Home (its tile went into the bin). A game goes back to being
    /// only in the Arcade (it is taken out of `homeGames`); anything else is hidden.
    pub fn take_off(&mut self, id: &str) {
        if crate::games::is_game(id) {
            self.games = crate::games::with(&self.games, id, false);
            if !crate::games::write(&self.games) {
                println!("home: the games on Home could not be kept");
            }
        } else {
            self.hidden.insert(id.to_string());
        }
    }
    pub fn save(&self) -> io::Result<()> {
        fs::write(TEMP, serde_json::to_vec(self)?)?;
        fs::rename(TEMP, FILE)
    }
    pub fn visible(&self, installed: &[App], visit: usize) -> Vec<App> {
        let mut apps: Vec<_> = installed
            .iter()
            // Faceplate opens the system Agent from the power key or Settings.
            .filter(|a| a.name != "agent")
            // a game lives in the Arcade; it has a tile on Home only if its owner put one there
            // (Round 25), and then whether it was hidden before does not matter
            .filter(|a| if crate::games::is_game(&a.name) { self.games.contains(&a.name) } else {
                // only what is built for this design (3 December: "remove all the apps from the
                // home screen we haven't built"); the rest stays installed, off Home
                (!phone() || on_home(&a.name)) && (!self.hidden.contains(&a.name) || protected(&a.name))
            })
            .cloned()
            .collect();
        apps.sort_by_key(|a| {
            self.order
                .iter()
                .position(|n| n == &a.name)
                .unwrap_or(usize::MAX)
        });
        // round 29: Community is not built (taken off, "make it the build screen ... don't like
        // it yet"); its tile stays on Home and opens its page in the Store, "not built yet · Ask
        // the agent", even where the earlier Community (round 27) is still installed
        // (8 Dec, the owner: "just to test it, the browser, camera and messages; when you tap on that it
        // should have the Build with Violet screen where it's just the icon") three tiles not built yet,
        // each opening its page: its picture, Build with Violet, Take it off Home
        if phone() {
            for (id, title) in [("browser", "Browser"), ("camera", "Camera"), ("messages", "Messages")] {
                if !self.hidden.contains(&format!("{SUGGEST}{id}")) {
                    apps.push(App { name: format!("{SUGGEST}{id}"), title: title.to_string() });
                }
            }
            // (9 Dec) My Violet stands after them, the last tile, unless its owner has moved it
            if !self.order.iter().any(|n| n == "myviolet") {
                if let Some(at) = apps.iter().position(|a| a.name == "myviolet") {
                    let mine = apps.remove(at);
                    apps.push(mine);
                }
            }
        }
        // (on the phone no tile offers an application that is not built: the Store has them)
        let options: Vec<_> = CATALOG
            .iter()
            .filter(|(id, label, alias)| {
                !phone()
                    && !self.hidden.contains(&format!("{SUGGEST}{id}"))
                    && !installed.iter().any(|a| a.name == *alias || a.name == *id || a.title.eq_ignore_ascii_case(label))
            })
            .collect();
        if !options.is_empty() {
            let (id, title, _) = options[visit % options.len()];
            apps.push(App { name: format!("{SUGGEST}{id}"), title: title.to_string() })
        }
        apps
    }
}

/// The phone (and its emulator), not the Mac that draws the design's scenes.
const PHONE: bool = cfg!(not(target_os = "macos"));
/// The phone's Home also on the Mac, to draw the owner's scenes (FACEPLATE_PHONE=1).
fn phone() -> bool {
    PHONE || std::env::var_os("FACEPLATE_PHONE").is_some()
}

/// The applications other than games that Home shows on the phone: the design's own (os/shell.js
/// CORE at 6c4c3f4: Music, Recorder, Calculator, Compass, Notes, Maps, the Arcade, Health,
/// Pixels, the Store and Settings; Chess and Meld are games, on Home when their owner puts them
/// there, games.rs). Community is not built (round 29): its tile is the Store's offer of it
/// (`visible`), never the earlier application.
pub fn on_home(name: &str) -> bool {
    matches!(
        name,
        // (8 Dec, the owner: "the essential apps we need are missions, music, compass, recorder, and
        // then health, calculator, arcade, notes, store, settings"): Maps and Icons are off Home
        // (9 Dec) My Violet, your applications (faceplate os/shell.js CORE)
        "missions" | "music" | "locomo" | "recorder" | "calculator" | "compass" | "notes" | "faceplate-notes" | "arcade"
            | "health" | "store" | "violet-repos" | "settings" | "myviolet"
    )
}
pub fn protected(id: &str) -> bool {
    matches!(id, "settings" | "store" | "violet-repos")
}
pub fn open_suggestion(app: &App) -> bool {
    if app.name.starts_with(SUGGEST) {
        let path = "/tmp/.faceplate-suggestion";
        if fs::write(path, app.name.trim_start_matches(SUGGEST)).is_ok() {
            if violet::sys("open /apps/store") != "ok" {
                let _ = fs::remove_file(path);
            }
        }
        true
    } else {
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hides_and_restores_without_reinstalling() {
        let _look = violet::faceplate::look::hold_worn();
        let installed: Vec<_> = ["notes", "settings", "weather", "music"]
            .iter()
            .map(|n| App {
                name: n.to_string(),
                title: n.to_string(),
            })
            .collect();
        let mut layout = Layout::default();
        layout.order = vec!["music".into(), "notes".into()];
        layout.hidden.insert("notes".into());
        layout.hidden.insert("settings".into());
        let names: Vec<_> = layout
            .visible(&installed, 0)
            .into_iter()
            .map(|a| a.name)
            .collect();
        // on the phone weather, not built for the design, stays installed, off Home, and no
        // tile offers what is not there; the Mac draws the reference's Home
        if PHONE {
            assert_eq!(names, ["music", "settings"]);
        } else {
            assert_eq!(names, ["music", "settings", "weather", "suggest-browser"]);
        }
        layout.hidden.remove("notes");
        assert_eq!(layout.visible(&installed, 1)[1].name, "notes");
    }

    fn listed(names: &[&str]) -> Vec<App> {
        names.iter().map(|n| App { name: n.to_string(), title: n.to_string() }).collect()
    }

    #[test]
    fn on_the_phone_home_keeps_the_designs_apps_and_the_arcade_and_no_game() {
        let _look = violet::faceplate::look::hold_worn();
        let installed = listed(&["music", "meld", "moonlander", "hypernova", "orbit", "ladybird", "bitchat", "fingerid", "chess", "arcade", "community"]);
        let mut names: Vec<_> = installed.iter().filter(|a| on_home(&a.name)).map(|a| a.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["arcade", "music"]);
    }

    /// Round 25: a game is on Home only once its owner put it there (the Arcade's key), even if
    /// its tile had been taken off before; taken off Home it is only in the Arcade again.
    #[test]
    fn a_game_has_a_tile_on_home_only_while_its_owner_keeps_it_there() {
        let _look = violet::faceplate::look::hold_worn();
        let installed = listed(&["music", "arcade", "chess", "meld", "moonlander", "settings"]);
        let mut layout = Layout::default();
        let names = |layout: &Layout| -> Vec<String> { layout.visible(&installed, 0).into_iter().map(|a| a.name).filter(|n| !n.starts_with(SUGGEST)).collect() };
        assert_eq!(names(&layout), ["music", "arcade", "settings"], "Chess has no tile on Home by default");
        layout.hidden.insert("meld".into());
        layout.games = vec!["meld".into(), "chess".into()];
        assert_eq!(names(&layout), ["music", "arcade", "chess", "meld", "settings"]);
        // (`take_off` keeps the list in the shared settings; here only the list is changed)
        layout.games = crate::games::with(&layout.games, "chess", false);
        assert_eq!(names(&layout), ["music", "arcade", "meld", "settings"]);
        assert!(!layout.hidden.contains("chess"), "a game taken off Home is not hidden: it stays in the Arcade");
    }
}
