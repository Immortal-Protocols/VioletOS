use crate::{bento::TileSize, ui::App};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    sync::{Arc, Condvar, Mutex, OnceLock},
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
    /// None on upgrade, so the first catalog read does not relabel existing apps.
    known_installed: Option<HashSet<String>>,
    pub new_apps: HashSet<String>,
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

use std::sync::atomic::{AtomicU64, Ordering};

/// The names given, as Home last read or wrote them (the tiles print them).
static NAMES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static NAMES_GEN: AtomicU64 = AtomicU64::new(1);

/// Generation counter incremented whenever published custom tile names change.
pub fn names_gen() -> u64 {
    NAMES_GEN.load(Ordering::Acquire)
}

/// Snapshot published custom tile names for lock-free tile cache lookups.
pub fn snapshot_names(out: &mut HashMap<String, String>) -> u64 {
    let gen = NAMES_GEN.load(Ordering::Acquire);
    out.clear();
    if let Ok(n) = NAMES.lock() {
        for (k, v) in n.iter() {
            out.insert(k.clone(), v.clone());
        }
    }
    gen
}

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
        NAMES_GEN.fetch_add(1, Ordering::Release);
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
        self.read_names_with(ids, &mut violet::sys);
    }

    pub(crate) fn read_names_with<'a>(&mut self, ids: impl Iterator<Item = &'a str>, sys_fn: &mut impl FnMut(&str) -> String) {
        self.names.clear();
        let wanted: Vec<&'a str> = ids.collect();
        if wanted.is_empty() {
            self.publish_names();
            return;
        }
        let bulk = sys_fn("get-prefix fp.names.");
        if bulk == "empty" || bulk.is_empty() {
            self.publish_names();
            return;
        }
        let parsed = if !bulk.starts_with("error") && bulk.len() < 3900 {
            let wanted_set: HashSet<&str> = wanted.iter().copied().collect();
            let mut ok = true;
            let mut pairs = Vec::new();
            for line in bulk.lines() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let Some((k, v)) = line.split_once('=') else {
                    ok = false;
                    break;
                };
                if let Some(id) = k.strip_prefix("fp.names.") {
                    let v = v.trim();
                    if wanted_set.contains(id) && !v.is_empty() && v != "-" {
                        pairs.push((id.to_string(), decode(v)));
                    }
                }
            }
            if ok {
                for (id, name) in pairs {
                    self.names.insert(id, name);
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        if !parsed {
            for id in wanted {
                let v = sys_fn(&format!("get fp.names.{id}"));
                let v = v.trim();
                if !v.is_empty() && v != "-" && !v.starts_with("error") {
                    self.names.insert(id.to_string(), decode(v));
                }
            }
        }
        self.publish_names();
    }

    /// Persist a catalog change and tell Home whether an app moved to the top.
    pub fn record_installations(&mut self, installed: &[App]) -> bool {
        let (changed, added) = self.update_installations(installed, read_image_apps());
        if changed {
            if let Err(err) = self.save() {
                println!("home: layout save: {err}");
            }
        }
        added
    }

    /// Used when Phone Twin just wrote a mirrored `/data/home.layout` from the physical phone:
    /// preserve the phone's exact `order`, `hidden`, `sizes`, and `new_apps` verbatim without
    /// un-hiding apps, marking them `New`, or shoving them to index 0.
    pub fn sync_mirrored_installations(&mut self, installed: &[App]) {
        if installed.is_empty() {
            return;
        }
        let image = read_image_apps();
        let external = |app: &&App| !image.contains(&app.name) && !protected(&app.name);
        let current: HashSet<_> = installed.iter().filter(external).map(|app| app.name.clone()).collect();
        if self.known_installed.as_ref() != Some(&current) {
            self.known_installed = Some(current);
            let _ = self.save();
        }
    }

    fn update_installations(&mut self, installed: &[App], image: &HashSet<String>) -> (bool, bool) {
        if installed.is_empty() {
            return (false, false);
        }
        let external = |app: &&App| !image.contains(&app.name) && !protected(&app.name);
        let current: HashSet<_> = installed.iter().filter(external).map(|app| app.name.clone()).collect();
        if self.known_installed.as_ref() == Some(&current) {
            return (false, false);
        }
        let Some(previous) = self.known_installed.replace(current.clone()) else {
            return (true, false);
        };
        self.new_apps.retain(|id| current.contains(id));
        let mut added = false;
        for app in installed.iter().filter(external).rev() {
            if !previous.contains(&app.name)
                && (!crate::games::is_game(&app.name) || self.games.contains(&app.name))
            {
                self.hidden.remove(&app.name);
                self.new_apps.insert(app.name.clone());
                self.order.retain(|id| *id != app.name);
                self.order.insert(0, app.name.clone());
                added = true;
            }
        }
        (true, added)
    }

    pub fn opened(&mut self, id: &str) {
        if self.new_apps.remove(id) {
            if let Err(err) = self.save() {
                println!("home: layout save: {err}");
            }
        }
    }

    /// The application `id` leaves Home (its tile went into the bin). A game goes back to being
    /// only in the Arcade (it is taken out of `homeGames`); anything else is hidden.
    pub fn take_off(&mut self, id: &str) {
        self.new_apps.remove(id);
        if crate::games::is_game(id) {
            self.games = crate::games::with(&self.games, id, false);
            if !crate::games::write(&self.games) {
                println!("home: the games on Home could not be kept");
            }
        } else {
            self.hidden.insert(id.to_string());
        }
    }
    /// Serialize the layout in memory and hand the write+rename to a single background
    /// writer thread (coalescing back-to-back saves) so flash I/O never stalls the UI thread.
    pub fn save(&self) -> io::Result<()> {
        let bytes = serde_json::to_vec(self)?;
        static SAVER: OnceLock<Arc<(Mutex<Option<Vec<u8>>>, Condvar)>> = OnceLock::new();
        let slot = SAVER.get_or_init(|| {
            let pair = Arc::new((Mutex::new(None::<Vec<u8>>), Condvar::new()));
            let bg = Arc::clone(&pair);
            let _ = std::thread::Builder::new().name("home-layout-save".into()).spawn(move || {
                let (lock, cvar) = &*bg;
                loop {
                    let data = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                        while guard.is_none() {
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                        }
                        guard.take().unwrap()
                    };
                    if let Err(err) = fs::write(TEMP, &data).and_then(|()| fs::rename(TEMP, FILE)) {
                        println!("home: layout save: {err}");
                    }
                }
            });
            pair
        });
        let (lock, cvar) = &**slot;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        *guard = Some(bytes);
        cvar.notify_one();
        Ok(())
    }
    pub fn visible(&self, installed: &[App], visit: usize) -> Vec<App> {
        self.visible_on(installed, visit, read_image_apps(), phone())
    }

    pub fn visible_on(&self, installed: &[App], visit: usize, image: &HashSet<String>, phone: bool) -> Vec<App> {
        let has_store = installed.iter().any(|a| a.name == "store");
        let mut apps: Vec<_> = installed
            .iter()
            // Faceplate opens the system Agent from the power key or Settings.
            .filter(|a| a.name != "agent")
            // Legacy violet-repos is suppressed when the built-in Store is present.
            .filter(|a| !(has_store && a.name == "violet-repos"))
            // a game lives in the Arcade; it has a tile on Home only if its owner put one there
            // (Round 25), and then whether it was hidden before does not matter
            .filter(|a| if crate::games::is_game(&a.name) { self.games.contains(&a.name) } else {
                // Image apps follow `on_home` (keeping unbuilt/internal image apps like
                // bitchat, community off Home); user-installed apps (present in `/apps/.home` and
                // not in `/apps/.manifests`) appear on Home unless hidden by the user.
                // (no manifests to read, as on the Mac that draws the owner's scenes: everything is
                // the image's, and Home shows only what is built for this design)
                let is_image = image.is_empty() || image.contains(&a.name) || a.name == "community";
                (!phone || !is_image || on_home(&a.name)) && (!self.hidden.contains(&a.name) || protected(&a.name))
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
        if phone && !violet::faceplate::studio::on() && !self.hidden.contains(&format!("{SUGGEST}community")) {
            // the classic look: the Store's offer of Community, as before Studio
            apps.push(App { name: format!("{SUGGEST}community"), title: "Community".to_string() });
        } else if phone {
            // (9 Dec, night, the owner: "Missions should always be at the top: a rule that always
            // applies") in Studio Missions is Home's first tile, wherever it was put
            if violet::faceplate::studio::on() {
                if let Some(at) = apps.iter().position(|a| a.name == "missions").filter(|&at| at > 0) {
                    let m = apps.remove(at);
                    apps.insert(0, m);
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
                !phone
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

/// Parse built-in image app names (`@<name>` headers) from `/apps/.manifests`.
pub fn image_apps(manifests: &str) -> HashSet<String> {
    manifests
        .lines()
        .filter_map(|line| line.strip_prefix('@'))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect()
}

fn read_image_apps() -> &'static HashSet<String> {
    static IMAGE_APPS: OnceLock<HashSet<String>> = OnceLock::new();
    IMAGE_APPS.get_or_init(|| {
        let manifests = fs::read_to_string("/apps/.manifests").unwrap_or_default();
        image_apps(&manifests)
    })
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
    // (9 Dec) the owner's set is Studio's; the classic look keeps the set it had (CI's QEMU tests tap it)
    if !violet::faceplate::studio::on() {
        return matches!(
            name,
            "music" | "locomo" | "recorder" | "calculator" | "compass" | "notes" | "faceplate-notes" | "maps" | "arcade"
                | "health" | "pixels" | "store" | "violet-repos" | "settings" | "missions"
                | "abi64" | "sounds"
        );
    }
    matches!(
        name,
        // (8 Dec, the owner: "the essential apps we need are missions, music, compass, recorder, and
        // then health, calculator, arcade, notes, store, settings"): Maps and Icons are off Home
        // (9 Dec) My Violet, your applications (faceplate os/shell.js CORE)
        "missions" | "music" | "locomo" | "recorder" | "calculator" | "compass" | "notes" | "faceplate-notes" | "arcade"
            | "health" | "store" | "violet-repos" | "settings" | "myviolet"
            // (9 Dec) Messages is built (bitchat in Studio): its real tile, not the page of one not built
            | "bitchat"
            | "abi64" | "sounds"
    )
}
pub fn protected(id: &str) -> bool {
    // (9 Dec, night, the owner: "Recorder should be a system app") Recorder stays on Home with Settings and
    // the Store; it is in the image, so it cannot be uninstalled either (runtime: "a built-in app")
    matches!(id, "settings" | "store" | "violet-repos" | "recorder")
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
        // (the default look, worn here: other tests wear Studio, and the look is the process's)
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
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
        let image = image_apps("@notes\n@settings\n@weather\n@music\n");
        let names: Vec<_> = layout
            .visible_on(&installed, 0, &image, PHONE)
            .into_iter()
            .map(|a| a.name)
            .collect();
        // on the phone weather, not built for the design, stays installed, off Home, and no
        // tile offers what is not there; the Mac draws the reference's Home
        if PHONE {
            assert_eq!(names, ["music", "settings", "suggest-community"]);
        } else {
            assert_eq!(names, ["music", "settings", "weather", "suggest-browser"]);
        }
        layout.hidden.remove("notes");
        assert_eq!(layout.visible_on(&installed, 1, &image, PHONE)[1].name, "notes");
    }

    fn listed(names: &[&str]) -> Vec<App> {
        names.iter().map(|n| App { name: n.to_string(), title: n.to_string() }).collect()
    }

    #[test]
    fn on_the_phone_home_keeps_the_designs_apps_and_the_arcade_and_no_game() {
        let _look = violet::faceplate::look::hold_worn();
        // (Studio's set: the look is worn here, not left to whichever test ran before)
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let installed = listed(&["music", "meld", "moonlander", "hypernova", "orbit", "ladybird", "bitchat", "fingerid", "chess", "arcade", "community", "missions"]);
        let mut names: Vec<_> = installed.iter().filter(|a| on_home(&a.name)).map(|a| a.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["arcade", "bitchat", "missions", "music"]);
    }

    /// Round 25: a game is on Home only once its owner put it there (the Arcade's key), even if
    /// its tile had been taken off before; taken off Home it is only in the Arcade again.
    #[test]
    fn a_game_has_a_tile_on_home_only_while_its_owner_keeps_it_there() {
        let _look = violet::faceplate::look::hold_worn();
        // (the default look, worn here: other tests wear Studio, and the look is the process's)
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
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

    #[test]
    fn store_installed_non_game_apps_appear_on_phone_home_while_builtin_non_home_image_apps_stay_hidden() {
        let _look = violet::faceplate::look::hold_worn();
        // (the owner's set and the tiles not built yet are Studio's)
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let manifests = "@music\ncaps: audio-out\n@settings\ncaps: system\n@store\ncaps: net install-apps\n@fingerid\ncaps: system\n@bitchat\ncaps: net\n@community\ncaps: net\n@agent\ncaps: system\n";
        let image = image_apps(manifests);
        let installed = crate::ui::apps(
            "music\tMusic\nsettings\tSettings\nstore\tStore\nfingerid\tFingerID\nbitchat\tBitchat\ncommunity\tCommunity\nagent\tAgent\nviolet-repos\tApp Store\nkino\tKino\nafterglow\tAfterglow\nobskura\tCamera\nwifispeed\tWifiSpeed\ncustomapp\tCustom App\nhypernova\tHypernova\nbastion\tBastion\n",
        );
        let mut layout = Layout::default();
        let names = |layout: &Layout| -> Vec<String> {
            layout.visible_on(&installed, 0, &image, true).into_iter().map(|a| a.name).collect()
        };
        assert_eq!(
            names(&layout),
            ["store", "settings", "music", "bitchat", "kino", "afterglow", "obskura", "wifispeed", "customapp"]
        );

        // User-hidden installed app stays hidden until restored via home.restore.
        layout.take_off("kino");
        assert!(layout.hidden.contains("kino"));
        assert!(!names(&layout).contains(&"kino".to_string()));
        layout.hidden.remove("kino");
        assert!(names(&layout).contains(&"kino".to_string()));
    }

    #[test]
    fn new_installs_go_first_once_and_survive_a_layout_reload() {
        let image = image_apps("@music\n@settings\n");
        let before = listed(&["music", "existing"]);
        let after = listed(&["music", "existing", "new-app", "orbit"]);
        let mut layout = Layout::default();
        assert_eq!(layout.update_installations(&before, &image), (true, false));
        assert_eq!(layout.update_installations(&after, &image), (true, true));
        assert_eq!(layout.visible_on(&after, 0, &image, true)[0].name, "new-app");
        assert_eq!(layout.new_apps, HashSet::from(["new-app".to_string()]));
        let mut reopened: Layout = serde_json::from_slice(&serde_json::to_vec(&layout).unwrap()).unwrap();
        assert_eq!(reopened.update_installations(&after, &image), (false, false));
        assert_eq!(reopened.new_apps, layout.new_apps);
        assert!(reopened.new_apps.remove("new-app"));
        assert!(reopened.new_apps.is_empty());
        assert_eq!(reopened.visible_on(&after, 0, &image, true)[0].name, "new-app");
    }

    #[test]
    fn duplicate_violet_repos_stays_suppressed_when_store_is_present() {
        let _look = violet::faceplate::look::hold_worn();
        // (the owner's set and the tiles not built yet are Studio's)
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let image = image_apps("@store\n@settings\n");
        let installed = listed(&["store", "violet-repos", "settings", "customapp"]);
        let layout = Layout::default();
        let names: Vec<String> = layout
            .visible_on(&installed, 0, &image, true)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names, ["store", "settings", "customapp"]);
        // Also via ui::apps parsing /apps/.home directly.
        let parsed = crate::ui::apps("violet-repos\tApp Store\nstore\tStore\nsettings\tSettings\n");
        let parsed_names: Vec<&str> = parsed.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(parsed_names, ["store", "settings"]);
    }

    #[test]
    fn read_names_uses_get_prefix_with_exact_fallback_and_filter_parity() {
        let _look = violet::faceplate::look::hold_worn();
        let ids = ["home", "notes", "music", "store"];
        let mut calls = Vec::new();
        let mut bulk_layout = Layout::default();
        bulk_layout.read_names_with(ids.iter().copied(), &mut |cmd| {
            calls.push(cmd.to_string());
            if cmd == "get-prefix fp.names." {
                "fp.names.home=Start+Page\nfp.names.notes=A%2BB%25C\nfp.names.music=-\nfp.names.orphan=Ignored\n".into()
            } else {
                "error unexpected".into()
            }
        });
        assert_eq!(calls, vec!["get-prefix fp.names."]);
        assert_eq!(bulk_layout.names.get("home").map(String::as_str), Some("Start Page"));
        assert_eq!(bulk_layout.names.get("notes").map(String::as_str), Some("A+B%C"));
        assert!(!bulk_layout.names.contains_key("music"));
        assert!(!bulk_layout.names.contains_key("orphan"));

        // Older runtime without `get-prefix` falls back cleanly to per-key `get`.
        let mut fb_calls = Vec::new();
        let mut fb_layout = Layout::default();
        fb_layout.read_names_with(ids.iter().copied(), &mut |cmd| {
            fb_calls.push(cmd.to_string());
            match cmd {
                "get-prefix fp.names." => "error unknown command".into(),
                "get fp.names.home" => "Start+Page".into(),
                "get fp.names.notes" => "A%2BB%25C".into(),
                "get fp.names.music" => "-".into(),
                _ => "error missing".into(),
            }
        });
        assert_eq!(fb_layout.names, bulk_layout.names);
        assert_eq!(fb_calls.len(), 5);
    }
}
