use crate::{bento::TileSize, ui::App};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
};

const FILE: &str = "/data/home.layout";
const TEMP: &str = "/data/home.layout.tmp";
pub const SUGGEST: &str = "suggest-";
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
            .filter(|a| !self.hidden.contains(&a.name) || protected(&a.name))
            .cloned()
            .collect();
        apps.sort_by_key(|a| {
            self.order
                .iter()
                .position(|n| n == &a.name)
                .unwrap_or(usize::MAX)
        });
        let options: Vec<_> = CATALOG
            .iter()
            .filter(|(id, label, alias)| {
                !self.hidden.contains(&format!("{SUGGEST}{id}"))
                    && !installed.iter().any(|a| {
                        a.name == *alias || a.name == *id || a.title.eq_ignore_ascii_case(label)
                    })
            })
            .collect();
        if !options.is_empty() {
            let (id, title, _) = options[visit % options.len()];
            apps.push(App {
                name: format!("{SUGGEST}{id}"),
                title: title.to_string(),
            })
        }
        apps
    }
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
        assert_eq!(names, ["music", "settings", "weather", "suggest-browser"]);
        layout.hidden.remove("notes");
        assert_eq!(layout.visible(&installed, 1)[1].name, "notes");
    }
}
