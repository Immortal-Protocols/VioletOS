use crate::{bento::TileSize, ui::App};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
    time::SystemTime,
};

const FILE: &str = "/data/home.layout";
const TEMP: &str = "/data/home.layout.tmp";
const MANIFESTS_FILE: &str = "/apps/.manifests";
pub const SUGGEST: &str = "suggest-";
/// What My Violet leaves for Home to do about its tiles (`wanted`).
pub const WANTS: &str = "/tmp/.home-wants";
/// The reference's offer of an application that is not there (the Mac draws the design's
/// scenes with it; the phone shows only what is built: `on_home`).
const CATALOG: [(&str, &str, &str); 5] = [
    ("weather", "Weather", "weather"),
    ("browser", "Browser", "ladybird"),
    ("camera", "Camera", "obskura"),
    ("messages", "Messages", "buzz"),
    ("calendar", "Calendar", "calendar"),
];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub order: Vec<String>,
    pub hidden: HashSet<String>,
    /// Applications of the phone that Home does not show by itself (Maps, Icons), and that somebody wanted there: Settings › Apps has a switch for every application.
    pub asked: HashSet<String>,
    #[serde(flatten, serialize_with = "keeps_sizes", deserialize_with = "kept_sizes")]
    pub sizes: HashMap<String, TileSize>,
    /// None on upgrade, so the first catalog read does not relabel existing apps.
    known_installed: Option<HashSet<String>>,
    pub new_apps: HashSet<String>,
    /// The games that have a tile on Home (`homeGames`, Round 25): set in the Arcade, so kept
    /// in the shared settings (games.rs), not in this file. Read when Home is shown.
    #[serde(skip)]
    pub games: Vec<String>,
    /// (9 Dec) the names their owner gave applications (rename.rs, os/appsheets.js
    /// `renameSheet`), by id: kept in the shared settings `fp.names.<id>` as My Violet keeps them
    /// (apps/open/myviolet/src/mine.rs: spaces as `+`, `-` no new name), read when Home is shown
    #[serde(skip)]
    pub names: HashMap<String, String>,
    /// (9 Dec) the applications opened from Home last, the newest first (os/shell.js
    /// `state.recent`, four): what search offers before anything is typed, in Studio
    pub recent: Vec<String>,
    /// What was thrown away and is not gone yet (app_remove.rs): it has no tile.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thrown: Vec<crate::app_remove::Thrown>,
}

/// How large the tiles are, as the file has it. The flat ones (version 28) stand apart: a version from before them, which one can go back to, knows no such size, and a size it does not know made it forget all of the file; so it finds them as
/// large as every tile is, and everything else as it was.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Sizes {
    sizes: HashMap<String, TileSize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    flat: Vec<String>,
}
fn keeps_sizes<S: serde::Serializer>(all: &HashMap<String, TileSize>, to: S) -> Result<S::Ok, S::Error> {
    let (flat, sizes): (HashMap<_, _>, HashMap<_, _>) = all.iter().map(|(n, s)| (n.clone(), *s)).partition(|s| s.1 == TileSize::Flat);
    let mut flat: Vec<String> = flat.into_keys().collect();
    flat.sort();
    Sizes { sizes, flat }.serialize(to)
}
fn kept_sizes<'a, D: serde::Deserializer<'a>>(from: D) -> Result<HashMap<String, TileSize>, D::Error> {
    let Sizes { mut sizes, flat } = Sizes::deserialize(from)?;
    sizes.extend(flat.into_iter().map(|n| (n, TileSize::Flat)));
    Ok(sizes)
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
struct SaveState {
    pending: Option<Vec<u8>>,
    in_flight: bool,
    /// Snapshot of what Home last loaded from or wrote to the layout file.
    /// `None` = not yet observed; `Some(None)` = file did not exist; `Some(Some(b))` = exact bytes.
    known_disk: Option<Option<Vec<u8>>>,
}

struct LayoutSaver {
    file: PathBuf,
    state: Arc<(Mutex<SaveState>, Condvar)>,
}

impl LayoutSaver {
    fn new(file: PathBuf, temp: PathBuf) -> Self {
        let pair = Arc::new((
            Mutex::new(SaveState {
                pending: None,
                in_flight: false,
                known_disk: None,
            }),
            Condvar::new(),
        ));
        let bg = Arc::clone(&pair);
        let bg_file = file.clone();
        let bg_temp = temp;
        let _ = std::thread::Builder::new().name("home-layout-save".into()).spawn(move || {
            let (lock, cvar) = &*bg;
            loop {
                let (data, expected) = {
                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                    while guard.pending.is_none() {
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                    }
                    let data = guard.pending.take().unwrap();
                    let expected = guard.known_disk.clone();
                    guard.in_flight = true;
                    (data, expected)
                };
                let disk_now = fs::read(&bg_file).ok();
                let mut wrote = false;
                let mut aborted_external = false;
                if let Some(ref exp) = expected {
                    if &disk_now != exp {
                        aborted_external = true;
                        println!("home: layout save skipped stale snapshot");
                    }
                }
                if !aborted_external {
                    match fs::write(&bg_temp, &data).and_then(|()| fs::rename(&bg_temp, &bg_file)) {
                        Ok(()) => wrote = true,
                        Err(err) => println!("home: layout save: {err}"),
                    }
                }
                let mut guard = match lock.lock() {
                    Ok(g) => g,
                    Err(e) => e.into_inner(),
                };
                guard.in_flight = false;
                if !aborted_external && wrote && guard.known_disk == expected {
                    guard.known_disk = Some(Some(data));
                }
                cvar.notify_all();
            }
        });
        Self { file, state: pair }
    }

    fn save(&self, bytes: Vec<u8>) {
        let (lock, cvar) = &*self.state;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        guard.pending = Some(bytes);
        cvar.notify_one();
    }

    fn load_checking_external(&self) -> (Layout, bool) {
        let (lock, cvar) = &*self.state;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        // Wait for any in-flight write, and let non-external pending writes finish before checking disk.
        loop {
            if guard.in_flight {
                guard = match cvar.wait(guard) {
                    Ok(g) => g,
                    Err(e) => e.into_inner(),
                };
                continue;
            }
            if guard.pending.is_some() {
                let disk_probe = fs::read(&self.file).ok();
                if let Some(ref exp) = guard.known_disk {
                    if &disk_probe != exp {
                        // External writer (e.g. Phone Twin) already updated/removed the file: drop stale pending save.
                        guard.pending = None;
                        break;
                    }
                }
                guard = match cvar.wait(guard) {
                    Ok(g) => g,
                    Err(e) => e.into_inner(),
                };
                continue;
            }
            break;
        }
        let disk_now = fs::read(&self.file).ok();
        let external = guard.known_disk.as_ref().is_some_and(|prev| prev != &disk_now);
        guard.known_disk = Some(disk_now.clone());
        drop(guard);
        let mut layout: Layout = disk_now
            .as_deref()
            .and_then(|s| serde_json::from_slice(s).ok())
            .unwrap_or_default();
        layout.games = crate::games::read();
        (layout, external)
    }

    /// The layout as it is kept, if somebody else wrote it since Home last read or wrote it. (It is
    /// not taken over by that: `took`.)
    fn elsewhere(&self) -> Option<Kept> {
        let (lock, cvar) = &*self.state;
        loop {
            let known = {
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                while guard.in_flight || guard.pending.is_some() {
                    guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                }
                guard.known_disk.clone()
            };
            // (read without the lock: Home, which may save meanwhile, waits for nobody)
            let disk = fs::read(&self.file).ok();
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.in_flight && guard.pending.is_none() && guard.known_disk == known {
                return known.is_some_and(|known| known != disk).then_some(Kept(disk));
            }
        }
    }

    /// Home has `kept` now.
    fn took(&self, kept: &Kept) {
        self.state.0.lock().unwrap_or_else(|e| e.into_inner()).known_disk = Some(kept.0.clone());
    }

    #[cfg(test)]
    fn wait_idle(&self) {
        let (lock, cvar) = &*self.state;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        while guard.in_flight || guard.pending.is_some() {
            guard = match cvar.wait(guard) {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
        }
    }
}

/// The layout as it is kept (None: there is none).
#[derive(Clone, Default)]
pub struct Kept(Option<Vec<u8>>);

impl Kept {
    fn layout(&self) -> Layout {
        self.0.as_deref().and_then(|s| serde_json::from_slice(s).ok()).unwrap_or_default()
    }
}

/// For a test that has a phone of its own (phone.rs): its layout is kept in `file` from now on.
#[cfg(test)]
pub fn keeps_in(file: Option<PathBuf>) {
    *KEEPS_IN.lock().unwrap_or_else(|e| e.into_inner()) = file.map(|f| &*Box::leak(Box::new(LayoutSaver::new(f.clone(), f.with_extension("tmp")))));
}
#[cfg(test)]
static KEEPS_IN: Mutex<Option<&'static LayoutSaver>> = Mutex::new(None);

fn default_saver() -> &'static LayoutSaver {
    #[cfg(test)]
    if let Some(own) = *KEEPS_IN.lock().unwrap_or_else(|e| e.into_inner()) {
        return own;
    }
    static SAVER: OnceLock<LayoutSaver> = OnceLock::new();
    SAVER.get_or_init(|| LayoutSaver::new(PathBuf::from(FILE), PathBuf::from(TEMP)))
}

impl Layout {
    #[cfg(test)]
    pub fn load_from(path: &Path) -> Self {
        let mut layout: Self = fs::read(path)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        layout.games = crate::games::read();
        layout
    }

    pub fn load() -> Self {
        Self::load_checking_external().0
    }

    /// Loads `/data/home.layout` after synchronizing with any background save, returning
    /// `(layout, true)` if an external writer (such as Phone Twin) modified or removed
    /// the file since Home last observed it.
    pub fn load_checking_external() -> (Self, bool) {
        default_saver().load_checking_external()
    }

    /// What somebody else wrote since, on whatever thread that is asked (since.rs); and Home takes
    /// it (its games and names, which are kept elsewhere, stay as they are, and so does what was thrown away here).
    pub fn elsewhere() -> Option<Kept> {
        default_saver().elsewhere()
    }
    pub fn take(&mut self, kept: &Kept) {
        default_saver().took(kept);
        let mut layout = kept.layout();
        (layout.games, layout.names, layout.thrown) = (std::mem::take(&mut self.games), std::mem::take(&mut self.names), std::mem::take(&mut self.thrown));
        *self = layout;
    }

    /// The names given are what the tiles print from here on. (Their generation is another only if
    /// they are: Home draws itself anew for it.)
    pub fn publish_names(&self) {
        let same = NAMES.lock().is_ok_and(|mut n| {
            let same = n.len() == self.names.len() && n.iter().all(|(k, v)| self.names.get(k) == Some(v));
            if !same {
                *n = self.names.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            }
            same
        });
        if !same {
            NAMES_GEN.fetch_add(1, Ordering::Release);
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
        self.read_names_with(ids, &mut violet::sys);
    }

    pub(crate) fn read_names_with<'a>(&mut self, ids: impl Iterator<Item = &'a str>, sys_fn: &mut impl FnMut(&str) -> String) {
        self.names = names_given(ids, sys_fn);
        self.publish_names();
    }

    // An absent tile alone doesn't prove deletion. Check the complete store list
    // before dropping a hidden app's preferences, including after a Settings uninstall.
    fn forget_removed(&mut self, installed: &[App], sys: &mut impl FnMut(&str) -> String) {
        if installed.is_empty() { return; }
        let Some(known) = &self.known_installed else { return };
        let missing: Vec<_> = known.iter()
            .filter(|id| !installed.iter().any(|app| app.name == **id))
            .cloned().collect();
        if missing.is_empty() { return; }
        let store = sys("installed");
        if !store.lines().last().is_some_and(|row| row.starts_with(".free\t")) { return; }
        for id in missing {
            if store.lines().any(|row| row.split('\t').next() == Some(id.as_str())) { continue; }
            self.hidden.remove(&id);
            self.order.retain(|item| item != &id);
            self.sizes.remove(&id);
            self.recent.retain(|item| item != &id);
            self.names.remove(&id);
            if !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)) {
                sys(&format!("set fp.names.{id} -"));
            }
        }
    }

    /// Persist a catalog change and tell Home whether an app moved to the top.
    pub fn record_installations(&mut self, installed: &[App]) -> bool {
        let image = read_image_apps();
        self.forget_removed(installed, &mut violet::sys);
        let (changed, added) = self.update_installations(installed, &image);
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
                && !self.order.contains(&app.name)
                && !self.hidden.contains(&app.name)
                && (!crate::games::is_game(&app.name) || self.games.contains(&app.name))
            {
                self.new_apps.insert(app.name.clone());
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
        self.asked.remove(id);
        if crate::games::is_game(id) {
            self.games = crate::games::with(&self.games, id, false);
            if !crate::games::write(&self.games) {
                println!("home: the games on Home could not be kept");
            }
        } else {
            self.hidden.insert(id.to_string());
        }
    }
    /// The application `id` is to stand on Home, also if it is one that does not by itself.
    pub fn put_on(&mut self, id: &str) {
        self.hidden.remove(id);
        if !on_home(id) {
            self.asked.insert(id.to_string());
        }
    }
    /// What was switched "On Home" in My Violet or in Settings since Home was seen last (`WANTS`), a line for each
    /// app: "+ music" puts its tile back, "- music" takes it off. True when anything is another now.
    pub fn wanted(&mut self, wants: &str) -> bool {
        let before = (self.hidden.clone(), self.games.clone(), self.asked.clone());
        for (on, id) in wants.lines().filter_map(|l| l.split_once(' ')) {
            match on {
                "-" => self.take_off(id),
                "+" if crate::games::is_game(id) => {
                    self.games = crate::games::with(&self.games, id, true);
                    if !crate::games::write(&self.games) {
                        println!("home: the games on Home could not be kept");
                    }
                }
                "+" => self.put_on(id),
                _ => {}
            }
        }
        before != (self.hidden.clone(), self.games.clone(), self.asked.clone())
    }
    /// The application `id` was thrown away and is wanted back: it stands where it stood among the tiles `before`. `closed`: the order there was once it was gone; if that still stands, every tile goes back to where it was.
    pub fn put_back(&mut self, id: &str, before: &[String], closed: &[String]) {
        if self.order == closed {
            self.order = before.to_vec();
        } else if let Some(at) = before.iter().position(|n| n == id) {
            // (after the nearest of those before it that is still there)
            let after = before[..at].iter().rev().find_map(|n| self.order.iter().position(|o| o == n));
            self.order.retain(|n| n != id);
            self.order.insert(after.map_or(0, |k| k + 1).min(self.order.len()), id.to_string());
        }
    }
    /// Serialize the layout in memory and hand the write+rename to a single background
    /// writer thread (coalescing back-to-back saves) so flash I/O never stalls the UI thread.
    pub fn save(&self) -> io::Result<()> {
        let bytes = serde_json::to_vec(self)?;
        default_saver().save(bytes);
        Ok(())
    }
    pub fn visible(&self, installed: &[App], visit: usize) -> Vec<App> {
        let image = read_image_apps();
        self.visible_on(installed, visit, &image, phone())
    }

    pub fn visible_on(&self, installed: &[App], visit: usize, image: &HashSet<String>, phone: bool) -> Vec<App> {
        let has_store = installed.iter().any(|a| a.name == "store");
        let mut apps: Vec<_> = installed
            .iter()
            // Faceplate opens the system Agent from the power key or Settings.
            .filter(|a| a.name != "agent" && !self.thrown.iter().any(|t| t.id == a.name))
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
                (!phone || !is_image || on_home(&a.name) || self.asked.contains(&a.name)) && (!self.hidden.contains(&a.name) || protected(&a.name))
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

/// The names given to `ids`, by id, read with `sys_fn`.
pub fn names_given<'a>(ids: impl Iterator<Item = &'a str>, sys_fn: &mut impl FnMut(&str) -> String) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let wanted: Vec<&'a str> = ids.collect();
    if wanted.is_empty() {
        return names;
    }
    let bulk = sys_fn("get-prefix fp.names.");
    if bulk == "empty" || bulk.is_empty() {
        return names;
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
                names.insert(id, name);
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
                names.insert(id.to_string(), decode(v));
            }
        }
    }
    names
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

static IMAGE_APPS_GEN: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct ImageAppsCache {
    gen: u64,
    meta: Option<(u64, Option<SystemTime>)>,
    apps: Arc<HashSet<String>>,
}

static IMAGE_APPS_CACHE: Mutex<Option<ImageAppsCache>> = Mutex::new(None);

/// Invalidates the cached `/apps/.manifests` built-in image set (e.g. on `APPS_CHANGED`).
pub fn invalidate_image_apps() {
    IMAGE_APPS_GEN.fetch_add(1, Ordering::Release);
}

fn read_image_apps_at(path: &Path, cache: &Mutex<Option<ImageAppsCache>>) -> Arc<HashSet<String>> {
    let gen = IMAGE_APPS_GEN.load(Ordering::Acquire);
    let meta = fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()));
    if let Ok(guard) = cache.lock() {
        if let Some(c) = guard.as_ref() {
            if c.gen == gen && c.meta == meta {
                return Arc::clone(&c.apps);
            }
        }
    }
    let manifests = fs::read_to_string(path).unwrap_or_default();
    let parsed = Arc::new(image_apps(&manifests));
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(ImageAppsCache {
            gen,
            meta,
            apps: Arc::clone(&parsed),
        });
    }
    parsed
}

pub(crate) fn read_image_apps() -> Arc<HashSet<String>> {
    read_image_apps_at(Path::new(MANIFESTS_FILE), &IMAGE_APPS_CACHE)
}

/// The phone (and its emulator), not the Mac that draws the design's scenes.
const PHONE: bool = cfg!(target_env = "musl");
/// The phone's Home also on the Mac, to draw the owner's scenes (FACEPLATE_PHONE=1).
fn phone() -> bool {
    PHONE || std::env::var_os("FACEPLATE_PHONE").is_some()
}

/// The applications other than games that Home shows on the phone: the design's own (os/shell.js
/// CORE at 6c4c3f4: Music, Recorder, Calculator, Compass, Notes, Maps, the Arcade, Health,
/// Pixels, the Store and Settings, and Trainer, which came after it beside Health; Chess and Meld are games, on Home when their owner puts them
/// there, games.rs). Community is not built (round 29): its tile is the Store's offer of it
/// (`visible`), never the earlier application.
pub fn on_home(name: &str) -> bool {
    // (9 Dec) the owner's set is Studio's; the classic look keeps the set it had (CI's QEMU tests tap it)
    if !violet::faceplate::studio::on() {
        return matches!(
            name,
            "music" | "locomo" | "recorder" | "calculator" | "compass" | "notes" | "faceplate-notes" | "maps" | "arcade"
                | "health" | "trainer" | "pixels" | "store" | "violet-repos" | "settings" | "missions"
                | "violet3d" | "abi64" | "sounds"
        );
    }
    matches!(
        name,
        // (8 Dec, the owner: "the essential apps we need are missions, music, compass, recorder, and
        // then health, calculator, arcade, notes, store, settings"): Maps and Icons are off Home
        // (9 Dec) My Violet, your applications (faceplate os/shell.js CORE)
        "missions" | "music" | "locomo" | "recorder" | "calculator" | "compass" | "notes" | "faceplate-notes" | "arcade"
            | "health" | "trainer" | "store" | "osstore" | "violet-repos" | "settings" | "myviolet"
            // (9 Dec) Messages is built (bitchat in Studio): its real tile, not the page of one not built
            | "bitchat"
            | "violet3d" | "abi64" | "sounds"
    )
}
pub fn protected(id: &str) -> bool {
    // (9 Dec, night, the owner: "Recorder should be a system app") Recorder stays on Home with Settings and
    // the Store; it is in the image, so it cannot be uninstalled either (runtime: "a built-in app")
    violet::phone::stays_on_home(id)
}
pub fn is_suggestion(app: &App) -> bool {
    app.name.starts_with(SUGGEST)
}
pub fn open_suggestion(app: &App) -> bool {
    if is_suggestion(app) {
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

    /// An app that was thrown away and is wanted back stands where it stood, among what is there now.
    #[test]
    fn an_app_taken_back_stands_where_it_stood() {
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let (before, closed) = (names(&["notes", "tide", "music", "pond"]), names(&["notes", "music", "pond"]));
        let put = |order: &[&str]| {
            let mut l = Layout { order: names(order), ..Layout::default() };
            l.put_back("tide", &before, &closed);
            l.order
        };
        assert_eq!(put(&["notes", "music", "pond"]), before, "nobody moved anything: all as it was");
        assert_eq!(put(&["pond", "notes", "music"]), ["pond", "notes", "tide", "music"], "after the one it stood after");
        assert_eq!(put(&["music", "pond"]), ["tide", "music", "pond"], "that is gone too");
        assert_eq!(put(&["music", "tide", "pond"]), ["tide", "music", "pond"], "it is there once");
    }
    #[test]
    fn my_violet_s_switches_are_done_when_home_is_seen() {
        let mut layout = Layout::default();
        layout.hidden.insert("notes".into());
        assert!(layout.wanted("+ notes\n- music\n- weather\n+ weather\nno\n? lake\n"));
        assert_eq!(layout.hidden.iter().map(String::as_str).collect::<Vec<_>>(), ["music"]);
        assert!(!layout.wanted("- music\n") && !layout.wanted(""), "nothing is another");
    }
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
    fn reinstall_after_settings_deletion_does_not_inherit_hidden_tile() {
        let image = image_apps("@settings\n");
        let both = crate::ui::apps("settings\tSettings\nexample\tExample\n");
        let remaining = crate::ui::apps("settings\tSettings\n");
        let mut layout = Layout::default();
        layout.update_installations(&both, &image);
        layout.order = vec!["settings".into(), "example".into()];
        layout.take_off("example");
        for answer in ["error", "example\t60\tExample\n.free\t100\t\n"] {
            layout.forget_removed(&remaining, &mut |_| answer.to_string());
            assert!(layout.hidden.contains("example"));
        }
        layout.forget_removed(&remaining, &mut |cmd| match cmd {
            "installed" => ".free\t160\t\n".into(),
            "set fp.names.example -" => "ok".into(),
            _ => panic!("unexpected command {cmd}"),
        });
        layout.update_installations(&remaining, &image);
        assert_eq!(layout.order, ["settings"]);
        assert_eq!(layout.update_installations(&both, &image), (true, true));
        assert!(!layout.hidden.contains("example"));
        assert!(layout.new_apps.contains("example"));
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

        // One of the phone's own that does not stand there by itself does once somebody wants it to, and goes again.
        assert!(layout.wanted("+ community\n") && names(&layout).contains(&"community".to_string()));
        assert!(layout.wanted("- community\n") && !names(&layout).contains(&"community".to_string()) && layout.asked.is_empty());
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

    #[test]
    fn image_apps_cache_reloads_when_manifests_updated_live() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let dir = std::env::temp_dir().join(format!(
            "violet_home_manifests_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::create_dir_all(&dir);
        let manifests_path = dir.join(".manifests");
        let cache = Mutex::new(None);

        // Preview initfs initially ships `@ladybird` in `/apps/.manifests`, hiding it on Home.
        fs::write(&manifests_path, "@missions\n@store\n@arcade\n@settings\n@ladybird\n").unwrap();
        let installed = listed(&["missions", "store", "arcade", "settings", "ladybird"]);
        let layout = Layout::default();

        let img1 = read_image_apps_at(&manifests_path, &cache);
        assert!(img1.contains("ladybird"));
        let names1: Vec<String> = layout
            .visible_on(&installed, 0, &img1, true)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names1, ["missions", "store", "arcade", "settings"]);

        // Phone Twin pushes phone's `/apps/.manifests` without `@ladybird` (and invalidates cache).
        fs::write(&manifests_path, "@missions\n@store\n@arcade\n@settings\n").unwrap();
        invalidate_image_apps();
        let img2 = read_image_apps_at(&manifests_path, &cache);
        assert!(!img2.contains("ladybird"));
        let names2: Vec<String> = layout
            .visible_on(&installed, 0, &img2, true)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names2, ["missions", "store", "arcade", "settings", "ladybird"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_somebody_else_wrote_is_found_until_home_takes_it() {
        let dir = std::env::temp_dir().join(format!("violet_home_since_{}_{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("home.layout");
        let saver = LayoutSaver::new(file.clone(), dir.join("home.layout.tmp"));
        assert!(saver.elsewhere().is_none(), "nothing is known yet: nothing to compare with");
        saver.load_checking_external();
        assert!(saver.elsewhere().is_none(), "there is none, and Home knows that");
        // what Home wrote itself is no news, however soon it is asked
        saver.save(br#"{"order":["music","notes"]}"#.to_vec());
        assert!(saver.elsewhere().is_none());
        // Phone Twin writes it: found, and found again while nobody took it (an answer that was lost)
        fs::write(&file, br#"{"order":["notes","music"],"sizes":{"music":"Full"}}"#).unwrap();
        let kept = saver.elsewhere().expect("another layout");
        assert_eq!(kept.layout().order, ["notes", "music"]);
        assert!(saver.elsewhere().is_some(), "looking takes nothing over");
        // and until then what Home saves does not write over it
        saver.save(br#"{"order":["music"]}"#.to_vec());
        saver.wait_idle();
        assert_eq!(fs::read(&file).unwrap(), br#"{"order":["notes","music"],"sizes":{"music":"Full"}}"#);
        saver.took(&kept);
        assert!(saver.elsewhere().is_none(), "Home has it now");
        // it was taken away altogether
        fs::remove_file(&file).unwrap();
        assert!(saver.elsewhere().is_some_and(|k| k.layout().order.is_empty()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_names_are_new_only_when_one_is() {
        let _look = violet::faceplate::look::hold_worn();
        let mut layout = Layout::default();
        layout.names = [("music", "Songs"), ("notes", "Mine")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        layout.publish_names();
        let gen = names_gen();
        // (Home drew itself completely anew at every return, only because the same names were read again)
        layout.publish_names();
        layout.read_names_with(["notes", "music"].into_iter(), &mut |_| "fp.names.notes=Mine\nfp.names.music=Songs\n".into());
        assert_eq!(names_gen(), gen);
        layout.names.remove("notes");
        layout.publish_names();
        assert_eq!((names_gen(), renamed("notes"), renamed("music").as_deref()), (gen + 1, None, Some("Songs")));
        layout.names.clear();
        layout.publish_names();
    }

    #[test]
    fn layout_saver_guards_against_stale_overwrite_and_reloads_external_twin() {
        let dir = std::env::temp_dir().join(format!(
            "violet_home_saver_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("home.layout");
        let temp = dir.join("home.layout.tmp");
        let saver = LayoutSaver::new(file.clone(), temp.clone());

        // 1. Initial load sees missing file (`known_disk = Some(None)`).
        let (l0, ext0) = saver.load_checking_external();
        assert!(!ext0);
        assert!(l0.order.is_empty());

        // 2. Normal local save persists cleanly and subsequent reload sees `external == false`.
        let mut local_layout = Layout::default();
        local_layout.order = vec!["missions".into(), "music".into()];
        saver.save(serde_json::to_vec(&local_layout).unwrap());
        saver.wait_idle();
        let (l1, ext1) = saver.load_checking_external();
        assert!(!ext1);
        assert_eq!(l1.order, ["missions", "music"]);

        // 3. Simulate Phone Twin replacing `/data/home.layout` externally while Home had stale `local_bytes`.
        let mut stale_local = Layout::default();
        stale_local.order = vec!["notes".into()];
        let stale_bytes = serde_json::to_vec(&stale_local).unwrap();
        let mut twin_layout = Layout::default();
        twin_layout.order = vec!["missions".into(), "ladybird".into(), "store".into()];
        twin_layout.sizes.insert("ladybird".into(), TileSize::Half);
        let twin_bytes = serde_json::to_vec(&twin_layout).unwrap();

        fs::write(&file, &twin_bytes).unwrap();
        saver.save(stale_bytes);
        saver.wait_idle();
        assert_eq!(
            fs::read(&file).unwrap(),
            twin_bytes,
            "background save must not clobber externally updated /data/home.layout"
        );
        let (reloaded, ext2) = saver.load_checking_external();
        assert!(ext2);
        assert_eq!(reloaded.order, ["missions", "ladybird", "store"]);
        assert_eq!(reloaded.sizes.get("ladybird"), Some(&TileSize::Half));

        // 4. External unlink (clearPrefs / Reset to Stock) also reports external change cleanly.
        fs::remove_file(&file).unwrap();
        let (cleared, ext3) = saver.load_checking_external();
        assert!(ext3);
        assert!(cleared.order.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missions_order_studio_vs_classic_and_update_installations_keeps_placed_ladybird() {
        let _look = violet::faceplate::look::hold_worn();
        let installed = listed(&["missions", "store", "arcade", "settings", "ladybird", "music"]);
        let image = image_apps("@missions\n@store\n@arcade\n@settings\n@music\n");

        // Phone synced layout places `ladybird` explicitly after `store`, omits `ladybird` from `known_installed`.
        let mut layout = Layout::default();
        layout.order = vec!["store".into(), "missions".into(), "ladybird".into(), "arcade".into(), "settings".into()];
        layout.known_installed = Some(HashSet::new());

        // `update_installations` updates `known_installed` WITHOUT yanking pre-ordered `ladybird` to index 0.
        let (changed, added) = layout.update_installations(&installed, &image);
        assert!(changed);
        assert!(!added);
        assert_eq!(layout.order, ["store", "missions", "ladybird", "arcade", "settings"]);

        // Classic mode respects `home.layout.order` (`store` before `missions`).
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "faceplate")]));
        let classic_names: Vec<String> = layout
            .visible_on(&installed, 0, &image, true)
            .into_iter()
            .filter(|a| !a.name.starts_with(SUGGEST))
            .map(|a| a.name)
            .collect();
        assert_eq!(classic_names, ["store", "missions", "ladybird", "arcade", "settings", "music"]);

        // Studio mode keeps Missions pinned at index 0.
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let studio_names: Vec<String> = layout
            .visible_on(&installed, 0, &image, true)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(studio_names, ["missions", "store", "ladybird", "arcade", "settings", "music"]);
    }

    #[test]
    fn read_names_handles_long_store_app_ids_and_clears_reset_names() {
        let mut layout = Layout::default();
        let ids = ["calculator-advanced", "ladybird"];
        layout.read_names_with(ids.iter().copied(), &mut |cmd| {
            if cmd == "get-prefix fp.names." {
                "fp.names.calculator-advanced=Calc+Pro\nfp.names.ladybird=Web+Browser\n".into()
            } else {
                "error unexpected".into()
            }
        });
        assert_eq!(layout.names.get("calculator-advanced").map(String::as_str), Some("Calc Pro"));
        assert_eq!(layout.names.get("ladybird").map(String::as_str), Some("Web Browser"));

        // Clearing via `-` removes stale name cleanly and fallback `get` works for long keys.
        layout.read_names_with(ids.iter().copied(), &mut |cmd| match cmd {
            "get-prefix fp.names." => "error too large".into(),
            "get fp.names.calculator-advanced" => "Calc+Pro".into(),
            "get fp.names.ladybird" => "-".into(),
            _ => "error missing".into(),
        });
        assert_eq!(layout.names.get("calculator-advanced").map(String::as_str), Some("Calc Pro"));
        assert!(!layout.names.contains_key("ladybird"));
    }
    /// How wide each tile is is kept with everything else, in one line, and is what it was after a restart and after an update; an app that is gone takes its width along.
    #[test]
    fn how_wide_the_tiles_are_is_kept() {
        let _look = violet::faceplate::look::hold_worn();
        let dir = std::env::temp_dir().join(format!("violet-home-layout-wide-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("home.layout");
        // (as version 25 wrote it)
        let raw = r#"{"order":["missions","music","compass","settings"],"hidden":["notes"],"sizes":{"music":"Half"},"known_installed":["missions","music","compass","settings"],"new_apps":["compass"],"recent":["music","settings"]}"#;
        fs::write(&file, raw).unwrap();
        let saver = LayoutSaver::new(file.clone(), dir.join("home.layout.tmp"));
        let mut layout = saver.load_checking_external().0;
        assert_eq!(layout.sizes, HashMap::from([("music".into(), TileSize::Half)]));
        layout.sizes.insert("missions".into(), TileSize::Full);
        layout.sizes.insert("compass".into(), TileSize::Quarter);
        layout.sizes.insert("settings".into(), TileSize::Flat);
        saver.save(serde_json::to_vec(&layout).unwrap());
        saver.wait_idle();
        assert!(!fs::read_to_string(&file).unwrap().contains('\n'), "single-line JSON for Twin mirror");
        let again = Layout::load_from(&file);
        assert_eq!((&again.sizes, &again.order, &again.hidden, &again.new_apps, &again.recent), (&layout.sizes, &layout.order, &layout.hidden, &layout.new_apps, &layout.recent));
        assert_eq!((again.sizes["compass"], again.sizes["settings"]), (TileSize::Quarter, TileSize::Flat));
        // (version 27 knows three sizes, and reads all of it)
        #[derive(Deserialize)]
        enum Three { Full, Half, Quarter }
        #[derive(Deserialize)]
        struct Before { order: Vec<String>, sizes: HashMap<String, Three> }
        let before: Before = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert!(before.order == layout.order && matches!(before.sizes["compass"], Three::Quarter) && matches!(before.sizes["missions"], Three::Full) && matches!(before.sizes["music"], Three::Half) && !before.sizes.contains_key("settings"));
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn mirrored_catalog_refresh_preserves_order_hidden_and_new_badges() {
        let mut layout = Layout::default();
        layout.order = vec!["notes".into(), "calculator".into()];
        layout.hidden.insert("notes".into());
        layout.new_apps.insert("calculator".into());
        let order = layout.order.clone();
        let hidden = layout.hidden.clone();
        let new_apps = layout.new_apps.clone();
        layout.sync_mirrored_installations(&listed(&["notes", "calculator", "compass"]));
        assert_eq!(layout.order, order);
        assert_eq!(layout.hidden, hidden);
        assert_eq!(layout.new_apps, new_apps);
    }

}
