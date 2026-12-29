//! What the phone's own settings know of the agent, and what they ask of it: the Mac's name, the model, the list it is chosen
//! from. Only the agent hears the Mac, so it says these things through the runtime's shared settings (one word of at most 64
//! bytes, its spaces as `~`) and a file in /tmp.
//!
//! - `agent.mac`: "NAME|1" while the Mac is there, "NAME|0" while it is not, "-" without one.
//! - `agent.model`: the model, as the key in the agent's field says it; "-" while nobody knows.
//! - `LIST`: {"groups":[{"label":…,"rows":[{"id":…,"name":…,"line":…,"on":…,"can":…}]}]}: `id` is one word (`Choice::key`), `line`
//!   why it cannot be had. Where somebody else would have the chat from then on, a row also has `title` and `ask`: the question
//!   that has to be said yes to first, as the agent asks it.
//! - `agent.cmd TOKEN:model=ID` chooses one.
//! - `ui.agent pair | mac | model | work | talk | write | build | mod | look`: where the agent opens; `work` (Home's tile of what is being made) is the
//!   build's page or the question that waits, as from the word at the phone's edge. `talk` begins to talk, as the held power key
//!   does. With all others nobody listens: `write` has the keyboard up, in the last chat or, when that one is older than an hour, in a new one; `build` (`make` is the same) asks what a new app
//!   should do, with the keyboard up; `mod` has the apps one can change; `look` has a picture of the application one was in, and asks what about it. (From the control center and from the body
//!   at the thumb, topedge/src/thumb.rs.)
//!   It takes the word once and leaves "-": the runtime waits for that, and for the picture after it, before it shows her (runtime/open/places.rs `Under`).
//!
//! What the Mac said last is kept: after a restart the model has its name before the Mac is there.
use super::faceplate::pages::{self, Page};
use super::models::Choice;
use super::{Agent, Instant};
use serde_json::{json, Value};
use std::time::Duration;

pub const LIST: &str = "/tmp/.agent-models.json";
pub const KEPT: &str = "/data/agent.models.json";
const LEADS: &str = "ui.agent";

/// What was told last.
#[derive(Default)]
pub struct Told {
    mac: Option<String>,
    model: Option<String>,
    list: Option<String>,
    kept: Option<String>,
    at: Option<Instant>,
}

impl Agent {
    fn mac_word(&self) -> String {
        if !self.paired() {
            return "-".into();
        }
        super::setting_value("", &self.mac_name(), if self.session.is_some() { "|1" } else { "|0" })
    }
    fn model_word(&self) -> String {
        if self.models.now().is_none() { "-".into() } else { super::setting_value("", &self.models.name(), "") }
    }
    fn models_list(&self) -> Value {
        let groups: Vec<Value> = self
            .models
            .groups(self.session.is_some())
            .iter()
            .map(|g| {
                let rows: Vec<Value> = g
                    .rows
                    .iter()
                    .map(|r| {
                        let mut row = json!({"id": r.choice.key(), "name": r.words(), "line": if r.name.is_empty() { "" } else { &r.why }, "on": r.on, "can": r.can()});
                        if let Some(ask) = self.models.asks(&r.choice).filter(|_| r.can()) {
                            row["title"] = format!("Switch to {}?", super::models::label(&r.choice.who)).into();
                            row["ask"] = ask.into();
                        }
                        row
                    })
                    .collect();
                json!({"label": g.label, "rows": rows})
            })
            .collect();
        json!({"groups": groups})
    }

    /// Say what changed since the last time: twice a second is soon enough.
    pub fn tell_settings(&mut self, told: &mut Told, now: Instant) {
        if told.at.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(500)) {
            return;
        }
        told.at = Some(now);
        let (mac, model) = (self.mac_word(), self.model_word());
        super::builds::publish(&mut told.mac, "agent.mac", &mac, |c| (self.sys_hook)(c));
        super::builds::publish(&mut told.model, "agent.model", &model, |c| (self.sys_hook)(c));
        let list = self.models_list().to_string();
        if told.list.as_ref() != Some(&list) && std::fs::write(&self.models.files.0, &list).is_ok() {
            told.list = Some(list);
        }
        // (only what the Mac itself said, never what was asked for and may be refused)
        let kept = self.models.kept().map(|v| v.to_string());
        if told.kept != kept {
            let path = self.models.files.1.clone();
            let done = match &kept {
                Some(text) => std::fs::write(&path, text).is_ok(),
                None => std::fs::remove_file(&path).is_ok() || !std::path::Path::new(&path).exists(),
            };
            if done {
                super::disk::settle(&path);
                told.kept = kept;
            }
        }
    }

    /// The model was chosen in Settings, by the name it has in the list.
    pub fn model_from_settings(&mut self, key: &str) {
        let known = Choice::from_key(key).filter(|c| self.models.groups(true).iter().flat_map(|g| &g.rows).any(|r| r.can() && r.choice == *c));
        if let Some(choice) = known {
            self.choose(&choice);
        }
    }

    /// The keyboard up, in the chat that goes on; in a new one when the last word in it is older than an hour and nothing waits there.
    fn write_here(&mut self) {
        let old = violet::time::now_utc() - self.chat.at > 3600;
        let waits = !self.composer.whole().trim().is_empty() || self.answers() || self.can_stop() || !self.builds.live().is_empty();
        if old && !waits && !self.lines.is_empty() {
            self.new_conversation();
        }
        self.type_here();
    }

    /// A picture of the application one came from goes with what is asked now (look.rs: where her owner lets her see the screen). Home has nothing to be looked at.
    fn looks_at_before(&mut self) {
        self.chosen(pages::Hit::Plus);
        let v = &self.composer.view;
        if v.pictures_go && !v.came_from.is_empty() {
            self.chosen(pages::Hit::Screen);
            self.type_here();
        } else {
            self.composer.view.menu = pages::Menu::None;
        }
    }

    /// Settings, or Home, said where to open. True: at a page that is there as soon as she is seen (`opens_page`; the one that one talks on comes in its own way).
    pub fn led_by_settings(&mut self) -> bool {
        let word = (self.sys_hook)(&format!("get {LEADS}"));
        let to = match word.trim() {
            "pair" => None,
            "mac" => Some(Page::Mac),
            "model" => Some(Page::Who),
            word @ ("talk" | "write" | "look" | "make" | "build" | "mod") => {
                let word = word.to_string();
                let _ = (self.sys_hook)(&format!("set {LEADS} -"));
                if pages::on() && self.paired() {
                    self.composer.view.home();
                    // (only who wants to talk is listened to)
                    if word != "talk" && self.home_session {
                        self.end_voice_session(true);
                    }
                    match word.as_str() {
                        "talk" => {
                            self.handle_agent_cmd("talk");
                            self.opens_talk();
                            return false;
                        }
                        "make" | "build" => self.chosen(pages::Hit::Tip(1)),
                        "mod" => self.chosen(pages::Hit::Tip(0)),
                        "look" => {
                            self.write_here();
                            self.looks_at_before();
                        }
                        _ => self.write_here(),
                    }
                    return true;
                }
                return false;
            }
            "work" => {
                let _ = (self.sys_hook)(&format!("set {LEADS} -"));
                if pages::on() && self.paired() {
                    self.stand_at_work();
                    if self.header_voice_active() {
                        self.opens_talk();
                    }
                    // (the tile is the build's, also while something is said or answered)
                    let live = self.builds.live();
                    let build = live.iter().find(|j| j.waits).or(live.iter().find(|j| j.goes())).map(|j| j.id);
                    if let Some(id) = build {
                        self.composer.view.go(Page::Build(id));
                    }
                    self.dirty = true;
                    return !self.header_voice_active();
                }
                return false;
            }
            "" | "-" => return false,
            // (a word nobody knows is not to stand there: whoever opens her would be kept waiting for it)
            _ => {
                let _ = (self.sys_hook)(&format!("set {LEADS} -"));
                return false;
            }
        };
        let _ = (self.sys_hook)(&format!("set {LEADS} -"));
        if !pages::on() || self.joins() && self.paired() {
            return false;
        }
        self.composer.typing = false;
        self.composer.view.home();
        // (a phone without a Mac has the page that pairs one, whatever was asked for)
        match to {
            _ if !self.paired() => {}
            Some(page) => self.composer.view.go(page),
            None => self.chosen(if self.emulator { pages::Hit::Show } else { pages::Hit::Read }),
        }
        self.dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn phone() -> (Agent, Arc<Mutex<Vec<String>>>, std::path::PathBuf) {
        let mut a = crate::test_agent();
        assert!(pages::scenes::set(&mut a, "home"));
        let said = Arc::new(Mutex::new(Vec::new()));
        let log = said.clone();
        a.sys_hook = Box::new(move |c| {
            log.lock().unwrap().push(c.to_string());
            if c == "get ui.agent" { "model\n".into() } else { "ok\n".into() }
        });
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("agent-told-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        a.models.files = (dir.join("list").display().to_string(), dir.join("kept").display().to_string());
        (a, said, dir)
    }

    #[test]
    fn settings_know_the_mac_the_model_and_the_list() {
        let _look = crate::faceplate::studio();
        let (mut a, said, dir) = phone();
        let (mut told, t) = (Told::default(), Instant::now());
        a.tell_settings(&mut told, t);
        assert_eq!(*said.lock().unwrap(), ["set agent.mac MacBook~Air|1", "set agent.model GPT-6.2~Sol"]);
        let list: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("list")).unwrap()).unwrap();
        let labels: Vec<&str> = list["groups"].as_array().unwrap().iter().map(|g| g["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["On your Mac", "ChatGPT", "Thinking"]);
        assert_eq!(list["groups"][1]["rows"][0], json!({"id": "codex/gpt-6.2-sol", "name": "GPT-6.2 Sol", "line": "", "on": true, "can": true}));
        assert_eq!(list["groups"][2]["rows"][2]["id"], "codex/gpt-6.2-sol/high");
        assert!(list["groups"][0]["rows"][0].get("ask").is_none(), "Inkling runs on the Mac itself: nothing leaves it");
        // every id is one word that Settings can send
        for id in list["groups"].as_array().unwrap().iter().flat_map(|g| g["rows"].as_array().unwrap()).map(|r| r["id"].as_str().unwrap()) {
            assert!(id.len() <= 40 && !id.contains(char::is_whitespace), "{id}");
        }
        // told once, and again only when it changed
        a.tell_settings(&mut told, t + Duration::from_secs(1));
        assert_eq!(said.lock().unwrap().len(), 2);
        a.session = None;
        a.tell_settings(&mut told, t + Duration::from_secs(2));
        assert_eq!(said.lock().unwrap().last().unwrap(), "set agent.mac MacBook~Air|0");
        // after a restart the name is there before the Mac is
        let mut b = crate::test_agent();
        b.models.recall(&std::fs::read_to_string(dir.join("kept")).unwrap());
        assert_eq!((b.models.name().as_str(), b.models.ready), ("GPT-6.2 Sol", false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_model_chosen_in_settings_goes_to_the_mac() {
        let _look = crate::faceplate::studio();
        let (mut a, _, dir) = phone();
        a.told.clear();
        a.handle_agent_cmd("model=codex/gpt-6.1-terra");
        let ask = a.told.iter().find(|m| m["t"] == "select_chat_model").cloned().unwrap();
        assert_eq!((ask["id"].as_str(), ask["model"].as_str(), ask["level"].as_str()), (Some("codex"), Some("gpt-6.1-terra"), Some("medium")), "it goes on thinking as hard");
        assert_eq!(a.models.name(), "GPT-6.1 Terra");
        // one that is not in the list, or cannot be had, is not asked for
        a.told.clear();
        for no in ["model=bro", "model=codex/gpt-9", "model=", "model=root"] {
            a.handle_agent_cmd(no);
        }
        assert!(a.told.is_empty(), "{:?}", a.told);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_lead_to_a_page_once() {
        let _look = crate::faceplate::studio();
        let (mut a, said, dir) = phone();
        a.led_by_settings();
        assert_eq!(a.composer.view.page, Page::Who);
        assert_eq!(*said.lock().unwrap(), ["get ui.agent", "set ui.agent -"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn homes_tile_leads_to_what_is_being_made_or_asks() {
        let _look = crate::faceplate::studio();
        let (mut a, _, dir) = phone();
        a.sys_hook = Box::new(|c| if c == "get ui.agent" { "work\n".into() } else { "ok\n".into() });
        let row = |n: u64, stage: &str| json!({"t": "builds", "sequence": n, "builds": [{"id": 7, "title": "Rounds", "stage": stage, "waits": stage == "ready"}]});
        a.on_json(row(1, "building"));
        a.composer.view.go(Page::Chats);
        a.led_by_settings();
        assert_eq!(pages::scene(&a), pages::Scene::Build(7), "what she makes");
        a.activity = crate::Activity::Thinking;
        a.composer.view.home();
        a.led_by_settings();
        assert_eq!(pages::scene(&a), pages::Scene::Build(7), "also while an answer is written");
        a.on_json(row(2, "ready"));
        a.composer.view.home();
        a.led_by_settings();
        assert_eq!(pages::scene(&a), pages::Scene::Build(7), "the question");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The control center's two keys.
    #[test]
    fn the_control_center_begins_to_talk_or_to_write() {
        let _look = crate::faceplate::studio();
        let (mut a, _, dir) = phone();
        let lead = |a: &mut Agent, word: &'static str| {
            a.sys_hook = Box::new(move |c| if c == "get ui.agent" { word.into() } else { "ok\n".into() });
            a.led_by_settings();
        };
        a.composer.view.go(Page::Mac);
        lead(&mut a, "talk\n");
        assert!(a.home_session && !a.muted && pages::scene(&a) == pages::Scene::Talk && !a.reads_along());
        // the chat that goes on
        a.say_line(true, "Why is my battery low?".into());
        lead(&mut a, "write\n");
        assert!(a.composer.typing && !a.home_session && a.lines.len() == 1, "one writes or talks, never both");
        // an old one: a new chat, but never away from what is written or goes on there
        a.chat.at = violet::time::now_utc() - 4_000;
        a.composer.draft = "half a tho".into();
        lead(&mut a, "write\n");
        assert_eq!((a.lines.len(), a.composer.draft.as_str()), (1, "half a tho"));
        a.composer.draft.clear();
        lead(&mut a, "write\n");
        assert!(a.lines.is_empty() && a.composer.typing);
        let _ = std::fs::remove_dir_all(dir);
    }
}
