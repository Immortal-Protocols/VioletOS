//! The tile list is derived from both the saved layout and the installed
//! catalog. Home and Settings use the same rules for partial layouts.
use std::collections::HashSet;

#[derive(Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub title: String,
}

pub const SUGGEST: &str = "suggest-";
/// Parse `/apps/.home` lines ("name<TAB>title"), hiding internal/dock-removed apps.
pub fn apps(listing: &str, studio: bool) -> Vec<App> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for line in listing.lines() {
        let Some((name, title)) = line.split_once('\t') else {
            continue;
        };
        let name = name.trim();
        let title = title.trim();
        // (9 Dec) in Studio bitchat is Messages, designed (faceplate os/apps/messages.js): it is on Home
        if name.is_empty()
            || name == "home"
            || (name == "bitchat" && !studio)
            || !seen.insert(name.to_string())
        {
            continue;
        }
        found.push(App {
            name: name.to_string(),
            title: title.to_string(),
        });
    }
    // Prefer built-in `music` (Faceplate Music + Locomo) over legacy `/data` `locomo` when both are present.
    if found.iter().any(|a| a.name == "music") {
        found.retain(|a| a.name != "locomo");
    }
    // Prefer built-in `store` over legacy `/data` `violet-repos` when both are present.
    if found.iter().any(|a| a.name == "store") {
        found.retain(|a| a.name != "violet-repos");
    }
    // Home's order (round 25: the Arcade after Maps, its games after it when their owner puts
    // them on Home; round 29: Community is installed, not the system's own, so it comes after
    // the Store and Settings, as os/shell.js's CORE leaves it out), followed by the handset's
    // remaining applications.
    let mut out = Vec::with_capacity(found.len());
    // Clean-boot Studio order: Missions (full-width black), Apps (store), Arcade, Settings,
    // followed by any other installed apps.
    const STUDIO_ORDER: [&str; 22] = [
        "missions",
        "store",
        "violet-repos",
        "arcade",
        "settings",
        "locomo",
        "music",
        "recorder",
        "compass",
        "calculator",
        "notes",
        "faceplate-notes",
        "health",
        "myviolet",
        "maps",
        "chess",
        "meld",
        "hypernova",
        "moonlander",
        "pixels",
        "community",
        "ladybird",
    ];
    const CLASSIC_ORDER: [&str; 18] = [
        "music",
        "locomo",
        "recorder",
        "calculator",
        "compass",
        "notes",
        "maps",
        "arcade",
        "chess",
        "meld",
        "health",
        "pixels",
        "violet-repos",
        "store",
        "settings",
        "community",
        "ladybird",
        "missions",
    ];
    let order: &[&str] = if studio {
        &STUDIO_ORDER
    } else {
        &CLASSIC_ORDER
    };
    for &name in order {
        if let Some(pos) = found.iter().position(|a| a.name == name) {
            out.push(found.remove(pos));
        }
    }
    out.extend(found);
    out
}

/// Editorial display label for known apps.
pub fn display_label(a: &App, studio: bool) -> &str {
    match a.name.as_str() {
        "locomo" | "music" => "Music",
        "afterglow" => "TV",
        "kino" => "Kino",
        "podcasts" => "Podcasts",
        "books" => "Books",
        "violet-repos" | "store" => {
            if studio {
                "Apps"
            } else {
                "Store"
            }
        }
        "agent" => "Agent",
        "obskura" => "Camera",
        "buzz" => "Chat",
        "bitchat" => "Messages",
        "settings" => "Settings",
        "missions" => "Missions",
        // the games' names, as the Arcade prints them (games.rs)
        game if crate::games::is_game(game) => {
            crate::games::name(game).unwrap_or(if a.title.is_empty() {
                &a.name
            } else {
                &a.title
            })
        }
        _ => {
            if a.title.is_empty() {
                &a.name
            } else {
                &a.title
            }
        }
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

/// The applications other than games that Home shows on the phone: the design's own (os/shell.js
/// CORE at 6c4c3f4: Music, Recorder, Calculator, Compass, Notes, Maps, the Arcade, Health,
/// Pixels, the Store and Settings; Chess and Meld are games, on Home when their owner puts them
/// there, games.rs). Community is not built (round 29): its tile is the Store's offer of it
/// (`visible`), never the earlier application.
pub fn on_home(name: &str, studio: bool) -> bool {
    // (9 Dec) the owner's set is Studio's; the classic look keeps the set it had (CI's QEMU tests tap it)
    if !studio {
        return matches!(
            name,
            "music"
                | "locomo"
                | "recorder"
                | "calculator"
                | "compass"
                | "notes"
                | "faceplate-notes"
                | "maps"
                | "arcade"
                | "health"
                | "pixels"
                | "store"
                | "violet-repos"
                | "settings"
                | "missions"
                | "abi64"
                | "sounds"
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

pub struct LayoutView<'a> {
    pub order: &'a [String],
    pub hidden: &'a HashSet<String>,
    pub games: &'a [String],
}

impl LayoutView<'_> {
    pub fn visible(
        &self,
        installed: &[App],
        image: &HashSet<String>,
        phone: bool,
        studio: bool,
    ) -> Vec<App> {
        let has_store = installed.iter().any(|a| a.name == "store");
        let mut apps: Vec<_> = installed
            .iter()
            // Faceplate opens the system Agent from the power key or Settings.
            .filter(|a| a.name != "agent")
            // Legacy violet-repos is suppressed when the built-in Store is present.
            .filter(|a| !(has_store && a.name == "violet-repos"))
            // a game lives in the Arcade; it has a tile on Home only if its owner put one there
            // (Round 25), and then whether it was hidden before does not matter
            .filter(|a| {
                if crate::games::is_game(&a.name) {
                    self.games.contains(&a.name)
                } else {
                    // Image apps follow `on_home` (keeping unbuilt/internal image apps like
                    // bitchat, community off Home); user-installed apps (present in `/apps/.home` and
                    // not in `/apps/.manifests`) appear on Home unless hidden by the user.
                    // (no manifests to read, as on the Mac that draws the owner's scenes: everything is
                    // the image's, and Home shows only what is built for this design)
                    let is_image =
                        image.is_empty() || image.contains(&a.name) || a.name == "community";
                    (!phone || !is_image || on_home(&a.name, studio))
                        && (!self.hidden.contains(&a.name) || protected(&a.name))
                }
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
        if phone && !studio && !self.hidden.contains(&format!("{SUGGEST}community")) {
            // the classic look: the Store's offer of Community, as before Studio
            apps.push(App {
                name: format!("{SUGGEST}community"),
                title: "Community".to_string(),
            });
        } else if phone {
            // (9 Dec, night, the owner: "Missions should always be at the top: a rule that always
            // applies") in Studio Missions is Home's first tile, wherever it was put
            if studio {
                if let Some(at) = apps
                    .iter()
                    .position(|a| a.name == "missions")
                    .filter(|&at| at > 0)
                {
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
        apps
    }
}
