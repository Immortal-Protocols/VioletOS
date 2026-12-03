use crate::{bento::TileSize, ui::App};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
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
}
impl Layout {
    pub fn load() -> Self {
        fs::read(FILE)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default()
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
            // only what is built for this design, and the two games the owner keeps (3 December:
            // "remove all the apps from the home screen we haven't built, except for the meld
            // ball thing and the moonlander game"); the rest stays installed, off Home
            .filter(|a| !PHONE || on_home(&a.name))
            .filter(|a| !self.hidden.contains(&a.name) || protected(&a.name))
            .cloned()
            .collect();
        apps.sort_by_key(|a| {
            self.order
                .iter()
                .position(|n| n == &a.name)
                .unwrap_or(usize::MAX)
        });
        // (on the phone no tile offers an application that is not built: the Store has them)
        let options: Vec<_> = CATALOG
            .iter()
            .filter(|(id, label, alias)| {
                !PHONE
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

/// The applications Home shows on the phone: the design's own, and Meld and Moonlander.
pub fn on_home(name: &str) -> bool {
    matches!(
        name,
        "music" | "locomo" | "recorder" | "calculator" | "compass" | "notes" | "faceplate-notes" | "maps" | "health"
            | "chess" | "pixels" | "store" | "violet-repos" | "settings" | "meld" | "moonlander"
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

    #[test]
    fn home_keeps_the_designs_apps_and_meld_and_moonlander() {
        let installed: Vec<_> = ["music", "meld", "moonlander", "hypernova", "orbit", "ladybird", "bitchat", "fingerid", "chess"]
            .iter()
            .map(|n| App { name: n.to_string(), title: n.to_string() })
            .collect();
        let mut names: Vec<_> = installed.iter().filter(|a| on_home(&a.name)).map(|a| a.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["chess", "meld", "moonlander", "music"]);
    }
}
