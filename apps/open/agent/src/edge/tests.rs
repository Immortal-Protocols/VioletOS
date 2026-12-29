use super::*;
use serde_json::json;
use std::sync::{Arc, Mutex};

fn heard(edge: bool) -> (Agent, Arc<Mutex<Vec<String>>>) {
    let (mut a, ..) = crate::tests::connected_agent();
    let all = Arc::new(Mutex::new(Vec::new()));
    let log = all.clone();
    a.sys_hook = Box::new(move |line| {
        if line.starts_with("top say") {
            log.lock().unwrap().push(line.to_string());
        }
        if edge { "ok".into() } else { "error usage".into() }
    });
    a.focused = true;
    (a, all)
}
fn news(all: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *all.lock().unwrap())
}

/// Her word was thrown out of the control center while she listened: the talk is over, as with the cross on her page, and the word is taken back.
#[test]
fn thrown_out_of_the_control_center_she_hears_no_more() {
    let (mut a, all) = heard(true);
    let now = Instant::now();
    a.focused = false;
    a.handle_agent_cmd("talk");
    a.poll_edge(now);
    assert!(news(&all).iter().any(|l| l.contains("Listening")) && a.home_session);
    a.top_answered("agent", "end");
    a.poll_edge(now);
    assert!(!a.home_session && a.muted && news(&all) == ["top say agent"]);
    // (called again she says so again)
    a.handle_agent_cmd("talk");
    a.poll_edge(now);
    assert!(news(&all).iter().any(|l| l.contains("Listening")));
}

#[test]
fn the_word_is_said_when_it_changes_and_not_in_every_pass() {
    let (mut a, all) = heard(true);
    let now = Instant::now();
    a.poll_edge(now);
    assert!(news(&all).is_empty(), "nothing goes on, and nothing was said before");
    a.handle_agent_cmd("talk");
    for _ in 0..5 {
        a.poll_edge(now);
    }
    assert_eq!(news(&all), [r#"top say agent {"w":"Listening","m":"voice","open":"/apps/agent","talk":true}"#]);
    a.activity = Activity::Thinking;
    a.poll_edge(now);
    a.speaking = true;
    a.poll_edge(now);
    a.speaking = false;
    a.activity = Activity::Listening;
    a.handle_agent_cmd("mute");
    a.poll_edge(now);
    let words: Vec<String> = news(&all).iter().map(|l| l.split('"').nth(3).unwrap().to_string()).collect();
    assert_eq!(words, ["Thinking", "Speaking", "Muted"]);
    a.handle_agent_cmd("end");
    a.poll_edge(now);
    assert_eq!(news(&all), ["top say agent"]);
    // while she only reads for it a build is a word, wherever one is; once its app is being made it is that on its own page, and a card with its steps while one is somewhere else
    a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 1, "title": "Tide Table", "stage": "building", "steps": [{"text": "Reading how tides are told", "s": 20}]}]}));
    a.focused = false;
    a.poll_edge(now);
    assert_eq!(news(&all), [r#"top say agent {"w":"Working","m":"dots","open":"/apps/agent"}"#]);
    a.focused = true;
    a.poll_edge(now);
    assert!(news(&all).is_empty());
    a.on_json(json!({"t": "builds", "sequence": 2, "builds": [{"id": 1, "title": "Tide Table", "stage": "building", "steps": [{"text": "Reading how tides are told", "s": 20}, {"text": "Setting up the page", "s": 9}, {"text": "Drawing the curve", "s": 30}, {"text": "Trying it", "s": 2}]}]}));
    a.poll_edge(now);
    assert!(news(&all).is_empty(), "the word stands there already");
    a.focused = false;
    a.poll_edge(now);
    let said = news(&all);
    assert!(said[0].starts_with(r#"top say work {"t":"Tide Table","l":"Violet makes it","p":"#), "{said:?}");
    assert!(said[0].contains(r#""w":"Building","s":"made","open":"/apps/agent","st":"x Setting up the page|x Drawing the curve|> Trying it|. Install it""#), "{said:?}");
    assert_eq!(said[1..], ["top say agent"], "and no word beside it");
    // (it writes one file after the other: that is one step in the card, and no name of a file is in it)
    a.on_json(json!({"t": "builds", "sequence": 3, "builds": [{"id": 1, "title": "Tide Table", "stage": "building", "steps": [{"text": "Drawing the curve", "s": 30}, {"text": "Writing main.rs", "s": 2}, {"text": "Writing curve.rs", "s": 2}, {"text": "Building it", "s": 2}]}]}));
    a.poll_edge(now);
    let said = news(&all);
    assert!(said[0].contains(r#""st":"x Drawing the curve|x Writing the code|> Building it|. Install it""#), "{said:?}");
    // one that was planned has the steps of its plan there, as they are ticked off
    a.lines = vec![(true, "tides".into()), (false, "So:\n1. One\n2. Two\n3. Three\n4. Four\n5. Five".into()), (true, "Build it".into())];
    a.chat.plan = Some(crate::chat::Plan { id: 1, title: "Tide Table".into(), text: a.lines[1].1.clone(), built: true });
    a.on_json(json!({"t": "builds", "sequence": 4, "builds": [{"id": 1, "title": "Tide Table", "stage": "building", "done": 3, "of": 5, "steps": [{"text": "Writing main.rs", "s": 40}]}]}));
    a.poll_edge(now);
    let said = news(&all);
    assert!(said[0].contains(r#""st":"x Two|x Three|> Four|. Five""#), "{said:?}");
    // she speaks meanwhile: both are there
    a.speaking = true;
    a.poll_edge(now);
    assert!(news(&all)[0].contains("Speaking"));
}

/// What she does on the screen goes before every word, a touch waits for its drop, and stopped it is over.
#[test]
fn one_sees_where_she_looks_and_what_she_touches() {
    let (mut a, all) = heard(true);
    let now = Instant::now();
    a.focused = false;
    a.on_json(json!({"t": "state", "state": "thinking", "turn": 1, "works": true}));
    a.on_json(json!({"t": "phone", "id": 1, "action": "screenshot", "args": {}, "turn": 1}));
    a.poll_edge(now);
    assert_eq!(news(&all), [r#"top say agent {"w":"Looking","m":"eye","open":"/apps/agent"}"#]);
    a.hands.ends(1, now);
    a.poll_edge(now + Duration::from_secs(5));
    assert!(news(&all).is_empty(), "she goes on looking as long as she works there");
    a.on_json(json!({"t": "phone", "id": 2, "action": "gesture", "args": {"points": [600, 1280], "what": "Send"}, "turn": 1}));
    assert_eq!(news(&all), [r#"top say agent {"w":"Tapping Send","open":"/apps/agent","x":300,"y":640}"#]);
    a.top_answered("agent", "landed");
    a.poll_edge(now);
    assert!(news(&all).is_empty(), "the drop has landed, the word stands until it is done");
    a.hands.ends(2, now);
    // the spoken answer is over, the work is not: that can be stopped
    a.on_json(json!({"t": "state", "state": "listening", "works": true}));
    assert!(a.answers() && a.can_stop());
    a.stop_all();
    a.poll_edge(now);
    assert!(!a.answers() && !news(&all).iter().any(|l| l.contains("Looking") || l.contains("Working")));
}

#[test]
fn an_app_that_was_deleted_for_somebody_can_be_taken_back() {
    let (mut a, _) = heard(true);
    let said = Arc::new(Mutex::new(Vec::new()));
    let log = said.clone();
    a.sys_hook = Box::new(move |l| {
        log.lock().unwrap().push(l.to_string());
        match l {
            "installed" => "tides\t9000\tTide Table\n".into(),
            "uninstall tides undo" => "ok undo\n".into(),
            _ => "ok".into(),
        }
    });
    a.on_json(json!({"t": "uninstall", "name": "tides"}));
    assert!(said.lock().unwrap().iter().any(|l| l == r#"top say gone {"t":"Tide Table","l":"Deleted","k":"Undo","r":true,"s":"app:tides","stay":6}"#), "{:?}", said.lock().unwrap());
    a.top_answered("gone", "key");
    a.top_answered("gone", "key");
    assert_eq!(said.lock().unwrap().iter().filter(|l| *l == "uninstall undo tides").count(), 1);
}

#[test]
fn long_work_is_a_message_behind_and_a_word_on_the_page() {
    let (mut a, all) = heard(true);
    a.on_json(json!({"t": "staged_offer", "offer_id": "o", "kind": "os_full", "title": "Night"}));
    a.accept_staged_offer(false);
    a.on_json(json!({"t": "offer_status", "offer_id": "o", "state": "building", "pct": 34, "message": "Building the apps"}));
    a.poll_edge(Instant::now());
    assert_eq!(news(&all), [r#"top say agent {"w":"Building","p":34,"s":"made:phone","open":"/apps/agent"}"#]);
    a.focused = false;
    a.poll_edge(Instant::now());
    let said = news(&all);
    assert!(said[0].contains(r#""t":"Night","l":"Building the apps","p":34,"w":"Building""#) && said[1] == "top say agent", "{said:?}");
}

#[test]
fn a_question_is_asked_once_and_only_where_the_page_does_not() {
    let (mut a, all) = heard(true);
    a.focused = false;
    a.on_json(json!({"t": "staged_offer", "offer_id": "app-1", "kind": "app", "target_name": "tides", "title": "Tide Table"}));
    a.poll_edge(Instant::now());
    a.poll_edge(Instant::now());
    let said = news(&all);
    assert_eq!(said.len(), 1);
    assert!(said[0].starts_with(r#"top say ask {"q":"Install Tide Table?""#) && said[0].contains(r#""s":"ring:hand""#), "{said:?}");
    // "Not now": it is not asked again, and it goes on waiting
    a.top_answered("ask", "no");
    a.poll_edge(Instant::now());
    assert!(news(&all).is_empty() && a.staged_offer.is_some());
    a.top_answered("ask", "yes");
    assert_eq!(a.staged_offer.as_ref().unwrap().state, "installing");
    // one that comes while the agent is in front is asked there
    let (mut a, all) = heard(true);
    a.on_json(json!({"t": "staged_offer", "offer_id": "app-2", "kind": "app", "title": "Tide Table"}));
    a.poll_edge(Instant::now());
    a.focused = false;
    a.poll_edge(Instant::now());
    assert!(news(&all).is_empty());
}

#[test]
fn a_mac_that_sleeps_is_told_once_and_only_when_something_waits() {
    let (mut a, all) = heard(true);
    a.focused = false;
    let t = Instant::now();
    a.on_net(crate::link::Net::PeerDown);
    a.poll_edge(t);
    a.poll_edge(t + AWAY);
    assert!(news(&all).is_empty(), "nothing waits for it");
    a.chat.enqueue("make a timer app".into()).unwrap();
    for n in 0..4 {
        a.poll_edge(t + AWAY + Duration::from_secs(n));
    }
    let said = news(&all);
    assert!(said.len() == 1 && said[0].contains("Your Mac is asleep"), "{said:?}");
}

#[test]
fn what_is_ready_can_be_opened_from_anywhere() {
    let (mut a, all) = heard(true);
    a.edge_built("Tide Table", Duration::from_secs(190), Some("tides".into()));
    assert!(news(&all).is_empty(), "it is on the page");
    a.focused = false;
    a.edge_built("Tide Table", Duration::from_secs(190), Some("tides".into()));
    assert_eq!(news(&all), [r#"top say built {"t":"Tide Table is ready","l":"Built in 3 minutes","K":"Open","s":"app:tides","open":"/apps/agent"}"#], "with its own sign");
    a.top_answered("built", "key");
    assert!(a.edge.built.is_empty());
}

/// An app that was put on with a yes at the edge: how far it is stands there, and when it is on the phone one can open it
/// there, said once whoever tells it.
#[test]
fn an_offer_that_was_taken_at_the_edge_is_followed_there_to_its_end() {
    let (mut a, all) = heard(true);
    a.focused = false;
    a.on_json(json!({"t": "staged_offer", "offer_id": "f1", "kind": "app", "target_name": "focus", "title": "Focus Timer"}));
    a.poll_edge(Instant::now());
    a.top_answered("ask", "yes");
    a.on_json(json!({"t": "offer_status", "offer_id": "f1", "state": "installing", "pct": 40}));
    a.poll_edge(Instant::now());
    assert!(all.lock().unwrap().iter().any(|l| l.starts_with("top say agent") && l.contains("Building") && l.contains(r#""s":"made""#) && l.contains("40")), "{:?}", all.lock().unwrap());
    all.lock().unwrap().clear();
    a.on_json(json!({"t": "offer_status", "offer_id": "f1", "state": "installed", "pct": 100}));
    let ready = |all: &Arc<Mutex<Vec<String>>>| all.lock().unwrap().iter().filter(|l| l.starts_with("top say built ") && l.contains("Focus Timer is ready")).count();
    assert_eq!(ready(&all), 1, "{:?}", all.lock().unwrap());
    a.edge_built("focus timer", Duration::ZERO, Some("focus".into()));
    assert_eq!(ready(&all), 1, "the link tells the same: once is enough");
    a.top_answered("built", "key");
    assert!(a.told.iter().any(|m| m["t"] == "opened" && m["name"] == "focus"), "{:?}", a.told);
    // one that failed is Home's to say
    all.lock().unwrap().clear();
    a.on_json(json!({"t": "staged_offer", "offer_id": "f2", "kind": "app", "target_name": "rounds", "title": "Rounds"}));
    a.on_json(json!({"t": "offer_status", "offer_id": "f2", "state": "failed"}));
    a.poll_edge(Instant::now());
    assert!(!all.lock().unwrap().iter().any(|l| l.starts_with("top say") && l.contains("Rounds")), "{:?}", all.lock().unwrap());
}

/// A touch on what the edge says leads to where that is.
#[test]
fn the_edges_word_leads_to_what_it_speaks_of() {
    use crate::faceplate::pages::{scene, Scene};
    let (mut a, _) = heard(true);
    let builds = |n: u64, stage: &str, waits: bool| json!({"t": "builds", "sequence": n, "builds": [{"id": 7, "title": "Rounds", "stage": stage, "waits": waits}]});
    a.composer.view.go(crate::faceplate::pages::Page::Mac);
    a.on_json(builds(1, "building", false));
    a.top_answered("agent", "tap");
    assert_eq!(scene(&a), Scene::Build(7), "what is being made");
    a.on_json(builds(2, "ready", true));
    a.composer.view.home();
    a.top_answered("ask", "tap");
    assert_eq!(scene(&a), Scene::Build(7), "the question");
    a.on_json(builds(3, "building", false));
    a.composer.typing = true;
    a.handle_agent_cmd("talk");
    a.top_answered("agent", "tap");
    assert!(scene(&a) == Scene::Talk && a.home_session && !a.composer.typing, "the voice");
}

#[test]
fn a_timer_is_the_phones_own_when_its_edge_can_count() {
    let (mut a, all) = heard(true);
    a.composer.draft = "set a timer for 5 minutes".into();
    a.page_send();
    assert_eq!(a.lines, vec![(true, "set a timer for 5 minutes".into()), (false, "Timer, 5 minutes.".into())]);
    assert!(a.chat.pending.is_empty() && a.composer.draft.is_empty(), "the Mac is not asked");
    let said = news(&all);
    assert!(said.len() == 1 && said[0].starts_with(r#"top say timer {"e":"#) && said[0].ends_with(r#""of":300}"#), "{said:?}");
    a.composer.draft = "stop the timer".into();
    a.page_send();
    assert_eq!((news(&all), a.lines.last().unwrap().1.as_str()), (vec!["top say timer".to_string()], "The timer is off."));
    // no edge that counts: the Mac is asked, as for anything else
    let (mut a, _) = heard(false);
    a.composer.draft = "timer 5 minutes".into();
    a.page_send();
    assert_eq!((a.lines.len(), a.chat.pending.len()), (1, 1));
}

/// Talk was touched at the phone's edge (apps/open/topedge/src/edge/talk.rs): she hears at once and says so there, no page of hers is asked for, and whoever opens it finds this very talk on the page one talks on. Every word of it says that she hears.
#[test]
fn one_talks_from_anywhere() {
    use crate::faceplate::pages::{scene, Page, Scene};
    let (mut a, all) = heard(true);
    a.focused = false;
    a.composer.view.go(Page::Mac);
    a.talks_from_anywhere();
    assert_eq!(news(&all), [r#"top say agent {"w":"Listening","m":"voice","open":"/apps/agent","talk":true}"#], "in the same moment");
    assert!(a.home_session && !a.muted && !a.composer.view.reads && a.behind == crate::faceplate::pages::on(), "and her page is drawn, for whoever pulls it down");
    a.activity = Activity::Thinking;
    a.poll_edge(Instant::now());
    a.speaking = true;
    a.poll_edge(Instant::now());
    assert!(news(&all).iter().filter(|l| l.contains(r#""talk":true"#)).count() == 2);
    (a.speaking, a.activity) = (false, Activity::Listening);
    // her page is pulled down, and left again: the talk goes on
    a.top_answered("agent", "tap");
    crate::agent_focus_gained(&mut a);
    assert!(scene(&a) == Scene::Talk && a.home_session && !a.composer.view.reads);
    crate::agent_focus_lost(&mut a);
    a.poll_edge(Instant::now());
    assert!(a.home_session && news(&all).last().is_some_and(|l| l.contains("Listening") && l.contains(r#""talk":true"#)));
    // the word is touched
    a.top_answered("agent", "end");
    a.poll_edge(Instant::now());
    assert!(!a.home_session && a.muted && news(&all) == ["top say agent"]);
    // what is only read out, or answered in writing, is no talk: a touch on that leads to it, and ends nothing
    a.speaking = true;
    a.poll_edge(Instant::now());
    assert!(news(&all).iter().all(|l| l.contains("Speaking") && !l.contains("talk")));
}

/// Where the Mac is not there it says that it is looked for, and when nobody answered, that. On her own page it stands there and not at the edge.
#[test]
fn a_talk_that_does_not_come_about_says_why() {
    for focused in [false, true] {
        let (mut a, all) = heard(true);
        (a.focused, a.session) = (focused, None);
        a.talks_from_anywhere();
        assert!(news(&all).last().unwrap().contains(r#""w":"Connecting","m":"dots","open":"/apps/agent","talk":true"#));
        let begun = a.pending_mic_since.unwrap();
        a.check_pending_mic_timeout(begun + crate::PENDING_MIC_TIMEOUT);
        a.poll_edge(Instant::now());
        let said = news(&all);
        assert!(!a.home_session && said.iter().any(|l| l == "top say agent"));
        assert_eq!(said.iter().any(|l| l.contains("Your Mac did not answer")), !focused, "{said:?}");
    }
}

/// What she says in a talk goes to the edge as she says it, a word further each time, for whoever is somewhere else; on her own page, and where she only reads something out, nobody needs it there.
#[test]
fn the_edge_hears_what_she_says_as_she_says_it() {
    let (mut a, all) = heard(true);
    a.focused = false;
    a.talks_from_anywhere();
    news(&all);
    let now = Instant::now();
    a.on_json(json!({"t": "state", "state": "speaking", "origin": "phone", "turn": 1}));
    a.on_json(json!({"t": "voice", "turn": 1, "seg": 1, "text": "High water is at ten past four."}));
    a.said.sound(1, 24_000 * 3);
    a.said.end(1);
    a.line.lock().unwrap().push(1, 0, 24_000 * 3, now, now + Duration::from_secs(3));
    a.speaking = true;
    let mut said = Vec::new();
    for ms in (0..3_200).step_by(50) {
        a.follow_voice(now + Duration::from_millis(ms));
        a.poll_edge(now + Duration::from_millis(ms));
        said.extend(news(&all).iter().filter_map(|l| Say::read(l.strip_prefix("top say agent ")?)?.says));
    }
    assert!(said.iter().all(|s| s.words == "High water is at ten past four." && s.from == 0));
    assert_eq!(said.iter().map(|s| s.said).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 7]);
    a.focused = true;
    a.poll_edge(Instant::now());
    assert!(news(&all).iter().all(|l| l.contains("Speaking") && !l.contains("High water")));
}
