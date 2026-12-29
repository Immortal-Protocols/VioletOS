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
