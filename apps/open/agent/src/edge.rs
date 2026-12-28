//! What the phone's top edge says of the agent (violet::top; the edge draws it): a word for as long as something goes on,
//! also while the agent works behind another app; a message when what one waited for is there and one is somewhere else; the
//! question that nothing happens without; and a timer, which is the phone's own.
//!
//! It is worked out from what the agent knows on every pass, and said only when it changed.
use std::time::{Duration, Instant};
use violet::top::{Say, Step, With};

use crate::timer::{long, Asked};
use crate::{Activity, Agent};

/// A Mac is said to be asleep only after this: a short drop is not worth a word (as builds.rs).
const AWAY: Duration = Duration::from_secs(20);
const HERE: &str = "/apps/agent";

#[derive(Default)]
pub struct Edge {
    /// What was said last under each key, as it was said.
    said: Vec<(&'static str, String)>,
    /// The offer that was asked about: once is enough.
    asked: String,
    /// The app a message offers to open, and what was said to be ready last, and when: the link and the Mac may both tell it.
    built: String,
    ready: Option<(String, Instant)>,
    /// The Mac's sleep was told.
    slept: bool,
    away_since: Option<Instant>,
}

/// The word for what goes on now, and what stands beside it.
fn word(a: &Agent) -> Option<(&'static str, With)> {
    let talks = a.speaking || a.activity == Activity::Speaking;
    let on_the_line = a.header_voice_active();
    if talks {
        return Some(("Speaking", With::Voice));
    }
    if on_the_line && a.session.is_none() {
        return Some(("Connecting", With::Dots));
    }
    if a.answering() {
        return Some(("Thinking", With::Dots));
    }
    if on_the_line {
        return Some(if a.muted { ("Muted", With::Nothing) } else { ("Listening", With::Voice) });
    }
    if a.composer.dictation.as_ref().is_some_and(|d| d.ready) {
        return Some(("Listening", With::Voice));
    }
    if let Some(o) = a.staged_offer.as_ref().filter(|o| o.accepted && matches!(o.state.as_str(), "building" | "installing" | "verifying")) {
        return Some((if o.pct > 0 { "Building" } else { "Working" }, if o.pct > 0 { With::Share(o.pct) } else { With::Dots }));
    }
    if a.works {
        return Some(("Working", With::Dots));
    }
    let builds = a.session.is_some() && a.builds.live().iter().any(|j| j.goes() && j.stage != crate::builds::Stage::Queued);
    (builds || a.activity == Activity::Building).then_some(("Working", With::Dots))
}

impl Agent {
    /// Say it under `key`, or take it back. Whether the edge took it (a phone without one says nothing).
    pub(crate) fn edge_say(&mut self, key: &'static str, what: Option<&Say>) -> bool {
        let wire = what.map_or(String::new(), Say::wire);
        let was = self.edge.said.iter().position(|s| s.0 == key);
        if was.map_or(wire.is_empty(), |i| self.edge.said[i].1 == wire) {
            return true;
        }
        let taken = (self.sys_hook)(format!("top say {key} {wire}").trim_end()).trim() == "ok";
        if let Some(i) = was {
            self.edge.said.remove(i);
        }
        if !wire.is_empty() {
            self.edge.said.push((key, wire));
        }
        taken
    }

    /// Long work behind (an application that is built, a system that is put together, an install), for as long as it goes on: its
    /// name, what is done, how far it is, and the steps as far as they are known. What is seen grow is what it will be: `made` for an app, a flower, `made:phone` for a system. None: it is over.
    pub(crate) fn edge_work(&mut self, work: Option<(&str, &str, u8)>, made: &str, steps: &[(String, Step)]) {
        let steps: Vec<(&str, Step)> = steps.iter().map(|(w, s)| (w.as_str(), *s)).collect();
        let say = work.map(|(title, line, pct)| Say::note(title, line).sign(made).opens(HERE).share(pct, "Building").steps(&steps));
        self.edge_say("work", say.as_ref());
    }

    /// The build that goes on, for somebody who is somewhere else: its last steps, the one it is at, and what comes at the end. Its card has her ring, which closes as
    /// far as it is, so it is there once its app is really being made (563 of the canvas); until then the word says that she works.
    fn build_work(&self, now: Instant) -> Option<(String, String, u8, Vec<(String, Step)>)> {
        let job = self.builds.live().into_iter().find(|j| j.goes() && j.made && j.stage != crate::builds::Stage::Queued)?;
        let line = if self.builds.waiting(now) { "Waiting for your Mac" } else if job.stage == crate::builds::Stage::Installing { "It goes on your phone" } else { "Violet makes it" };
        // (of a plan its own steps, as they are ticked off in the talk: at most four, the one she is at among them)
        if let Some(steps) = crate::faceplate::pages::plan_steps(self, job) {
            let at = steps.iter().position(|s| s.1 == Step::Now).unwrap_or(steps.len());
            let from = at.saturating_sub(2).min(steps.len().saturating_sub(4));
            return Some((job.title.clone(), line.into(), job.percent(now).min(100) as u8, steps.into_iter().skip(from).take(4).collect()));
        }
        // (the same words one after the other are one step there, and none of them names a file)
        let mut steps: Vec<(String, Step)> = Vec::new();
        for (words, done) in job.steps.said() {
            steps.pop_if(|s| s.0 == words);
            steps.push((words.to_string(), if done { Step::Done } else { Step::Now }));
        }
        steps.drain(..steps.len().saturating_sub(3));
        if !steps.is_empty() && job.stage != crate::builds::Stage::Installing {
            steps.push(("Install it".into(), Step::Next));
        }
        Some((job.title.clone(), line.into(), job.percent(now).min(100) as u8, steps))
    }

    /// An application was deleted for somebody: for a few seconds one can take that back.
    pub(crate) fn edge_deleted(&mut self, name: &str, title: &str) {
        self.deleted = name.into();
        self.edge.said.retain(|s| s.0 != "gone");
        self.edge_say("gone", Some(&Say::note(title, "Deleted").sign(&format!("app:{name}")).undo("Undo", 6)));
    }

    /// It was answered on the page: the edge need not ask any more.
    pub(crate) fn edge_answered(&mut self, key: &'static str) {
        self.edge_say(key, None);
    }

    /// What came of something, when one is somewhere else.
    pub(crate) fn edge_built(&mut self, title: &str, took: Duration, app: Option<String>) {
        let now = Instant::now();
        let told = self.edge.ready.as_ref().is_some_and(|(t, at)| t.eq_ignore_ascii_case(title) && now.saturating_duration_since(*at) < Duration::from_secs(60));
        if self.focused || told {
            return;
        }
        self.edge.ready = Some((title.into(), now));
        let line = if took.as_secs() > 2 { format!("Built in {}", crate::work::long(took)) } else { "On your phone".into() };
        // (an app is there with its own sign; what is no app, with hers)
        // (a long name stands alone: beside the key there is room for about eighteen letters)
        let words = if title.chars().count() > 11 { title.to_string() } else { format!("{title} is ready") };
        let mut say = Say::note(&words, &line).sign(&app.as_ref().map_or("ring".into(), |name| format!("app:{name}"))).opens(HERE);
        if app.is_some() {
            say = say.main_key("Open");
        }
        self.edge.built = app.unwrap_or_default();
        self.edge_say("built", None);
        self.edge_say("built", Some(&say));
    }

    /// "Copied", for two seconds. (Said anew each time, also when it was the same text.)
    pub(crate) fn edge_copied(&mut self) {
        self.edge.said.retain(|s| s.0 != "copied");
        self.edge_say("copied", Some(&Say::word("Copied", With::Check).stays(2)));
    }

    /// On every pass of the loop.
    pub(crate) fn poll_edge(&mut self, now: Instant) {
        // work that takes long stands as a message while one is somewhere else, and as a word on the agent's own pages
        let work = self.staged_offer.as_ref().filter(|o| !self.focused && o.kind == "os" && o.accepted && matches!(o.state.as_str(), "building" | "installing" | "verifying"));
        let work = work.map(|o| (o.title.clone(), if o.summary.is_empty() { "Your Mac is building it".into() } else { o.summary.clone() }, o.pct));
        let build = if work.is_none() && !self.focused { self.build_work(now) } else { None };
        match &build {
            Some((title, line, pct, steps)) => self.edge_work(Some((title, line, *pct)), "made", steps),
            None => self.edge_work(work.as_ref().map(|(t, l, p)| (t.as_str(), l.as_str(), *p)), "made:phone", &[]),
        }
        // what she does on the screen goes before every word; work that has its card needs no word beside it
        let shown = work.is_some() || build.is_some();
        let hands = self.hands.say(self.works, now);
        let say = hands.or_else(|| word(self).filter(|w| !shown || !matches!(w.0, "Working" | "Building")).map(|(w, with)| {
            // (how far it is, what grows beside the word says: a flower for an app, the phone for what changes that)
            let os = self.staged_offer.as_ref().is_some_and(|o| o.kind == "os");
            let says = Say::word(w, with).opens(HERE);
            if w == "Building" { says.sign(if os { "made:phone" } else { "made" }) } else { says }
        }));
        self.edge_say("agent", say.as_ref());

        // the question: once for each offer, and gone when it is no longer one
        let ready = self.staged_offer.as_ref().filter(|o| o.state == "ready").map(|o| (o.offer_id.clone(), o.title.clone(), o.requires_restart, o.kind == "app"));
        // (a build that waits for a yes asks the same way)
        let ready = ready.or_else(|| self.builds.live().iter().find(|j| j.waits).map(|j| (format!("build-{}", j.id), j.title.clone(), false, j.change.is_empty())));
        match ready {
            Some((id, title, restarts, app)) if !self.focused => {
                if self.edge.asked != id {
                    self.edge.asked = id;
                    let line = if restarts { "Your phone restarts once.".into() } else if app { format!("{} made it for your phone.", self.mac_name_first()) } else { "It changes how your phone works.".into() };
                    self.edge_say("ask", Some(&Say::ask(&format!("Install {title}?"), &line, "Not now", "Install").sign("ring:hand")));
                }
            }
            // (seen on the page or on Home, it need not be asked again)
            Some((id, ..)) => {
                self.edge.asked = id;
                self.edge_say("ask", None);
            }
            None => {
                self.edge_say("ask", None);
            }
        }

        // the Mac is away while something waits for it: once each time
        if self.session.is_some() || !self.paired() || self.rejoin {
            self.edge.away_since = None;
            self.edge.slept = false;
            self.edge_say("mac", None);
            return;
        }
        let since = *self.edge.away_since.get_or_insert(now);
        let waits = !self.chat.pending.is_empty() || !self.builds.live().is_empty() || self.staged_offer.as_ref().is_some_and(|o| o.accepted && o.state == "building");
        if waits && !self.edge.slept && !self.focused && now.saturating_duration_since(since) >= AWAY {
            self.edge.slept = true;
            self.edge_say("mac", Some(&Say::note("Your Mac is asleep", "Violet goes on when it wakes").sign("icon:mac").opens(HERE)));
        }
    }

    /// Something in the edge was answered.
    pub(crate) fn top_answered(&mut self, key: &str, what: &str) {
        if (key, what) == ("agent", "landed") {
            return self.hands.landed();
        }
        // (what was pushed away or used up is not there any more: said again, it is new)
        self.edge.said.retain(|s| s.0 != key || key == "agent" || key == "work");
        match (key, what) {
            // it led here: one stands where that is
            ("agent" | "work" | "ask" | "built" | "mac", "tap") => self.stand_at_work(),
            // (her "Listening" was thrown out of the control center: as the cross on her own page. What was dictated stays in the field)
            ("agent", "end") => {
                self.take_dictation();
                self.end_talk();
            }
            ("built", "key") => {
                let app = std::mem::take(&mut self.edge.built);
                if !app.is_empty() {
                    self.open_app(&app, true);
                }
            }
            ("gone", "key") => {
                let name = std::mem::take(&mut self.deleted);
                if !name.is_empty() && (self.sys_hook)(&format!("uninstall undo {name}")).starts_with("ok") {
                    self.poll_twin(true);
                }
            }
            ("ask", "yes") => match self.edge.asked.strip_prefix("build-").and_then(|id| id.parse().ok()) {
                Some(id) => self.install_build(id),
                None => self.accept_staged_offer(false),
            },
            // "Not now": it goes on waiting among the chats
            _ => {}
        }
        self.dirty = true;
    }

    /// A timer: the edge counts, rings and has Stop. False when this phone's edge cannot, and then it is the Mac's to answer.
    pub(crate) fn set_timer(&mut self, asked: Asked, words: &str) -> bool {
        let said = match asked {
            Asked::For(seconds) => {
                self.edge_say("timer", None);
                if !self.edge_say("timer", Some(&Say::timer(seconds))) {
                    self.edge.said.retain(|s| s.0 != "timer");
                    return false;
                }
                format!("Timer, {}.", long(seconds))
            }
            Asked::Stop => {
                if !self.edge.said.iter().any(|s| s.0 == "timer") {
                    return false;
                }
                self.edge_say("timer", None);
                "The timer is off.".into()
            }
        };
        self.say_line(true, words.into());
        self.say_line(false, said);
        self.persist_chat();
        self.dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(news(&all), [r#"top say agent {"w":"Listening","m":"voice","open":"/apps/agent"}"#]);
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
}
