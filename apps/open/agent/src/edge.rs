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

    /// There is no talk, for somebody who began one somewhere else: why.
    pub(crate) fn edge_no_talk(&mut self, what: &str, why: &str) {
        self.edge.said.retain(|s| s.0 != "notalk");
        if !self.focused {
            self.edge_say("notalk", Some(&Say::note(what, why).sign("ring").opens(HERE)));
        }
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
            let says = Say::word(w, with).opens(HERE).talks(self.header_voice_active());
            // (whoever is somewhere else reads along there what she says)
            let says = if says.talk && w == "Speaking" && !self.focused && self.saying.is_none() {
                let (told, said) = self.said.told();
                says.says(&told, said)
            } else {
                says
            };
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
mod tests;
