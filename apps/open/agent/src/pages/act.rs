//! What each key does. Nothing here only looks as if: a key that could not do its work is not drawn.
use super::*;
use crate::builds::Ask;
use crate::timer;
use crate::wish::{self, About};
use serde_json::json;

/// It needs the Mac, and there is none.
const AWAY: &str = "Your Mac is not there right now.";
/// It was asked, and says nothing.
pub(super) const SILENT: &str = "Your Mac does not answer. Try again.";

impl Agent {
    /// A message was sent and its answer has not come: the Mac thinks, or will as soon as it has it.
    pub(crate) fn answering(&self) -> bool {
        self.activity == Activity::Thinking || (self.session.is_some() && !self.chat.known_ids().is_empty())
    }

    /// The Mac by its name, at the beginning of a sentence.
    pub(crate) fn mac_name_first(&self) -> String {
        if self.saved.peer_name.is_empty() { "Your Mac".into() } else { self.saved.peer_name.clone() }
    }

    /// The app a build became, by the name it is opened by: the Mac says it; an older one does not, and then it is the one
    /// with that title.
    pub(crate) fn app_of(&self, job: &crate::builds::Job) -> Option<String> {
        if !job.app.is_empty() {
            return crate::secure_name(&job.app).then(|| job.app.clone());
        }
        self.built.as_ref().filter(|(_, title)| title.eq_ignore_ascii_case(&job.title)).map(|(name, _)| name.clone())
    }

    /// The apps that were installed, for "an app, to change it": their names and titles.
    pub(crate) fn own_apps(&mut self) -> Vec<(String, String)> {
        let list = (self.sys_hook)("installed");
        let mut out: Vec<(String, String)> = list
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                // (a package, such as Python, has a fourth word and is no app)
                match f.as_slice() {
                    [name, _, title] if crate::secure_name(name) && !title.trim().is_empty() => Some((name.to_string(), title.trim().to_string())),
                    _ => None,
                }
            })
            .collect();
        out.sort_by_key(|a| a.1.to_lowercase());
        out
    }

    pub(super) fn chosen_writing(&mut self, hit: Hit) {
        match hit {
            Hit::Orb => self.talk_here(),
            Hit::Tip(0) | Hit::Change => self.mod_an_app(),
            Hit::Tip(1) => self.wish_for(About::new_one(false), ""),
            Hit::Tip(_) => {
                let _ = (self.sys_hook)("open /apps/missions");
            }
            Hit::Again => self.ask_again(),
            Hit::Field => {
                self.type_here();
                self.composer.message.clear();
            }
            Hit::Plus => {
                // (the application one came from can be looked at, while she may see the screen: look.rs)
                let before = (self.sys_hook)("front before");
                let before = before.trim().strip_prefix("ok ").filter(|n| crate::secure_name(n) && !matches!(*n, "home" | "settings" | "agent")).unwrap_or("").to_string();
                let go = self.mac_tells;
                let v = &mut self.composer.view;
                v.came_from = before;
                v.pictures_go = go;
                v.menu = Menu::Plus;
            }
            Hit::App(name) => {
                let Some(about) = self.composer.view.apps.iter().find(|a| a.name == name).map(About::app) else { return };
                self.wish_for(about, "");
            }
            // (without it there is nothing to ask)
            Hit::Untag => self.go_back(),
            Hit::Pick => {
                self.models.error.clear();
                if self.session.is_some() {
                    self.send_json_sure(json!({"t": "chat_models"}));
                }
                let v = &mut self.composer.view;
                v.menu = Menu::Models;
                v.list.borrow_mut().set(0.);
                v.hard.get_mut().shows();
            }
            // (what hears there is the talk: it ends as a dictation does, with what was said in the field)
            Hit::Mic if self.reads_along() => self.keep_said(),
            Hit::Mic => self.dictate(),
            Hit::Drop => self.cancel_dictation(),
            Hit::When(at_once) => self.composer.view.at_once = at_once,
            Hit::Go if self.composer.dictation.is_some() => self.send_dictated(),
            Hit::Go if !self.composer.whole().trim().is_empty() || self.composer.view.picture.is_some() => self.page_send(),
            Hit::Go if self.can_stop() => self.stop_work(),
            Hit::Go => self.talk_here(),
            Hit::Mute => {
                self.handle_agent_cmd(if self.muted { "talk" } else { "mute" });
            }
            // (she may have ended by herself as the finger came down: then there is nothing to stop, and a build least of all)
            Hit::Stop if self.answers() => self.stop_all(),
            Hit::End => self.end_talk(),
            _ => {}
        }
    }

    /// The apps of this phone, as Home and My Violet know them.
    pub(crate) fn phone_apps(&mut self) -> Vec<wish::App> {
        #[cfg(not(any(test, target_os = "macos")))]
        let mut all = violet::top::all;
        #[cfg(any(test, target_os = "macos"))]
        let mut all = |line: &str| (self.sys_hook)(line);
        let from = wish::Sources { installed: all("installed"), names: all("get-prefix fp.names."), mine: all("get-prefix fp.mine."), home: std::fs::read_to_string(&self.home_apps).unwrap_or_default() };
        wish::apps(&from, &self.made.with(self.builds.made()))
    }
    /// Which app is to be changed is asked on a page of its own.
    pub(crate) fn mod_an_app(&mut self) {
        self.look_up_apps();
        let v = &mut self.composer.view;
        v.search.clear();
        self.composer.typing = false;
        v.go(Page::Apps);
    }
    /// What should change, or what a new one should do, is asked for. `wish`: as much of it as is known.
    pub(crate) fn wish_for(&mut self, about: About, wish: &str) {
        self.composer.wipe();
        self.composer.draft = wish.into();
        self.composer.message.clear();
        let v = &mut self.composer.view;
        v.go(Page::Wish);
        v.about = Some(about);
        self.type_here();
    }
    /// One went back from there: what was begun belongs to it.
    pub(super) fn no_wish(&mut self) {
        self.cancel_dictation();
        self.composer.typing = false;
        self.composer.message.clear();
        // (another app can be chosen for the same words)
        if self.composer.view.page != Page::Apps {
            self.composer.wipe();
        }
    }
    /// Something that is there is to be changed, or, if nobody knows what it is, one writes in the conversation what should be different.
    fn change(&mut self, about: Option<About>) {
        match about {
            Some(about) => self.wish_for(about, ""),
            None => {
                self.composer.view.home();
                self.write("");
            }
        }
    }
    /// What the build `id` became: an app, or a change of the phone itself that lies in the OS Store.
    fn became(&mut self, id: u64) -> Option<About> {
        let job = self.builds.job(id)?.clone();
        let words = |text: String| Some(About { name: String::new(), title: job.title.clone(), sign: "system".into(), what: wish::What::Handed(text) });
        if !job.change.is_empty() {
            return words(format!("Change {}, the change to my phone’s system I made with you:", job.title));
        }
        let name = self.app_of(&job).unwrap_or_default();
        Some(self.app_named(&name, &job.title))
    }
    /// An app by its name, as the phone knows it; one it does not know (yet) by what the Mac calls it.
    fn app_named(&mut self, name: &str, title: &str) -> About {
        let known = self.phone_apps().into_iter().find(|a| a.name == name || name.is_empty() && a.title.eq_ignore_ascii_case(title));
        About::app(&known.unwrap_or_else(|| wish::App { name: name.into(), title: title.into(), sign: violet::shop::parts::of_app(name, title), whose: wish::Whose::Mine, at: 0 }))
    }

    /// Put words into the field and the keyboard under it.
    pub(crate) fn write(&mut self, words: &str) {
        self.composer.wipe();
        self.composer.draft = words.into();
        self.composer.message.clear();
        self.type_here();
    }
    /// The keyboard comes up, and nobody is listened to any more: one types or talks, never both.
    pub(crate) fn type_here(&mut self) {
        if self.reads_along() {
            self.keep_said();
        } else if self.home_session {
            self.end_voice_session(true);
        }
        self.composer.typing = true;
    }
    /// The talk that was read along ends, and what was said and had not gone to the Mac's answer yet stays in the field.
    fn keep_said(&mut self) {
        let words = std::mem::take(&mut self.hearing);
        self.end_voice_session(true);
        let edit = &mut self.composer;
        edit.draft = crate::dictate::joined(&edit.draft, &words, crate::chat::MOST_WRITTEN);
        edit.view.dictation_left(&edit.draft);
    }

    /// What is dictated goes as soon as its last word is there: the key was touched while one still spoke, or just after.
    pub(crate) fn send_dictated(&mut self) {
        let said = self.composer.dictation.as_ref().is_some_and(|d| !d.heard.trim().is_empty());
        if !said && self.composer.whole().trim().is_empty() && self.composer.view.picture.is_none() {
            // (nothing was said yet: the key talks, as it shows)
            return self.talk_here();
        }
        self.finish_dictation();
        if let Some(d) = self.composer.dictation.as_mut() {
            d.sends = true;
        }
        self.dirty = true;
    }

    /// Talk with it here: the ring goes to the middle and hears.
    fn talk_here(&mut self) {
        // (only one of the two hears)
        self.take_dictation();
        self.composer.typing = false;
        self.composer.view.reads = false;
        let step = self.composer.view.page == Page::Wish;
        self.turns_to_talk();
        if step {
            // (one says it: that is a talk like every other)
            self.composer.wipe();
        }
        self.hearing.clear();
        if !self.home_session || self.muted {
            self.toggle_voice();
        }
    }

    /// One talks from now on, in front of her: that is the page for it, wherever one was, and nothing lies over it. (Held on the page of the chats, or with a menu open, the side key
    /// had her listen under those, and nobody saw it.)
    pub(crate) fn turns_to_talk(&mut self) {
        if !self.paired() || self.rejoin {
            return;
        }
        self.stop_photo();
        let v = &mut self.composer.view;
        v.left_step.replace(v.about.take());
        if v.page != Page::Talk || v.old.is_some() { v.home() } else { v.close() }
    }

    /// The talk ends, and what was said of an answer that goes on stays in the chat.
    pub(crate) fn end_talk(&mut self) {
        if self.answers() {
            self.end_answer();
        }
        let words = std::mem::take(&mut self.hearing);
        self.end_voice_session(true);
        if self.session.is_none() && !words.trim().is_empty() {
            // (nobody heard it: what was said is kept, to be sent when the Mac is there)
            self.write(words.trim());
            self.composer.message = AWAY.into();
        }
    }

    /// There is something the field's key can stop.
    pub(crate) fn can_stop(&self) -> bool {
        talk::stops(self).is_some()
    }

    /// Stop what goes on. A build is stopped on the Mac, which says so; an answer ends here at once, and nothing more of it
    /// is taken, whatever is still on its way.
    pub(crate) fn stop_work(&mut self) {
        match talk::stops(self) {
            Some(talk::Stops::Build(id)) => {
                self.send_json_sure(json!({"t": "build_stop", "id": id}));
                self.builds.ask(id, Ask::Stop, Instant::now());
            }
            // (Violet Agent 1.4.12 has no word for that: its stop only quiets it, and the app came all the same. It is told as somebody would tell it, and says when it has
            // stopped)
            Some(talk::Stops::Work) if !self.mac_tells => {
                self.submit_as("Stop building it".into(), "Stop the app build that is running now: cancel its task, and don’t start another one.".into());
            }
            Some(what) => {
                if what == talk::Stops::Work {
                    self.send_json_sure(json!({"t": "build_stop"}));
                }
                self.end_answer();
                self.say_line(false, "Stopped.".into());
                self.stopped = true;
                self.persist_chat();
            }
            None => {}
        }
    }

    /// What is said aloud here is the answer to what was said here.
    fn aloud(&self) -> bool {
        self.home_session && !self.speech_origin_mac && self.chat.known_ids().is_empty()
    }

    /// The answer ends, at once and all of it: what is said, what is written, what is thought about and what is done on this
    /// phone for it. What was heard or could be read of it stays in the talk; the rest is not wanted, whenever it comes
    /// (halt.rs).
    pub(crate) fn end_answer(&mut self) {
        let stays = if self.aloud() {
            self.follow_voice(Instant::now());
            self.partial = None;
            self.said.heard()
        } else {
            // (what was written and had not come on the page yet never does)
            let seen = self.composer.view.coming.borrow().as_ref().map(|c| c.so_far());
            self.partial.take().map(|all| seen.unwrap_or(all))
        };
        self.said.clear();
        for id in self.chat.known_ids() {
            self.chat.acknowledge(&id);
            self.chat.remember_transcript(&id, false);
        }
        self.pending_send = None;
        self.typed_retry_at = None;
        self.chat.error.clear();
        self.composer.message.clear();
        self.work = Default::default();
        self.stop_speaking(true);
        if let Some(words) = stays.filter(|w| !w.trim().is_empty()) {
            self.say_line(false, words);
            self.persist_chat();
        }
        self.dirty = true;
    }

    /// Something of an answer goes on: it is thought about, written or said.
    pub(crate) fn answers(&self) -> bool {
        self.answering() || self.works || self.partial.is_some() || (self.speaking || self.activity == Activity::Speaking) && self.saying.is_none()
    }

    /// The one key that stops: first the answer, all of it. When there is none, what is being built.
    pub(crate) fn stop_all(&mut self) {
        if self.answers() || self.saying.is_some() {
            self.end_answer();
        } else if self.can_stop() {
            self.stop_work();
        }
    }

    /// Send what is written.
    pub(crate) fn page_send(&mut self) {
        if let Some(late) = self.composer.late.as_mut() {
            // (the last words of what was dictated are on their way: it goes with them)
            late.it.sends = true;
            return;
        }
        if self.composer.dictation.is_none() {
            self.composer.gather();
        }
        let mut text = self.composer.draft.trim().to_string();
        let pictured = self.composer.view.picture.is_some();
        if text.is_empty() && pictured {
            text = "What do you see here?".into();
        }
        if text.is_empty() || self.composer.dictation.is_some() {
            return;
        }
        // (what it is about is told with it, in a whole sentence; in the talk it stands short)
        let about = self.composer.view.about.take();
        let mut told = text.clone();
        if let Some(about) = &about {
            (text, told) = about.says(&text, self.mac_tells);
        } else if !pictured {
            // a sentence that leaves out what it is about is asked for it here, before anybody else has to ask back
            match wish::asks_for(&text) {
                Some(wish::Lacks::New(plays)) => return self.wish_for(About::new_one(plays), ""),
                Some(wish::Lacks::Which) => {
                    self.composer.wipe();
                    return self.mod_an_app();
                }
                None => {}
            }
        }
        if about.is_none() && timer::read(&text).is_some_and(|asked| self.set_timer(asked, &text)) {
            self.composer.wipe();
            self.composer.typing = false;
            self.composer.view.home();
            return;
        }
        if let Some(id) = self.composer.view.old.clone() {
            return self.go_on(&id, text, told);
        }
        if !pictured && about.is_none() && talk::plan(self).is_some() && talk::is_yes(&text) && self.session.is_some() {
            self.composer.wipe();
            self.composer.typing = false;
            return self.chosen(Hit::BuildIt);
        }
        let at_once = std::mem::replace(&mut self.composer.view.at_once, true);
        // (a builder takes words; a picture is a question)
        if let Some(id) = talk::adds_to(self).filter(|_| !pictured && about.is_none()) {
            return self.add_to_build(id, text, at_once);
        }
        if self.mac_tells && at_once && self.answering() {
            self.end_answer();
        }
        self.composer.view.home();
        if self.submit_as(text, told) {
            self.composer.wipe();
        }
    }

    /// Words for a build that goes on: its builder takes them at once, or they are built once it is on the phone.
    fn add_to_build(&mut self, id: u64, text: String, at_once: bool) {
        self.send_json_sure(json!({"t": "build_add", "id": id, "text": text, "now": at_once}));
        self.composer.wipe();
        self.composer.typing = false;
        let said = if at_once { "It goes into this build." } else { "That comes next, once this one is on your phone." };
        if matches!(self.composer.view.page, Page::Build(_)) {
            self.composer.message = said.into();
        } else {
            self.say_line(true, text);
            self.say_line(false, said.into());
            self.composer.log.borrow_mut().at_end = true;
            self.persist_chat();
        }
    }

    /// Write in a chat from before: it is the one that goes on now, under an identifier of its own, and the Mac hears with
    /// the first words what was said in it.
    fn go_on(&mut self, id: &str, text: String, told: String) {
        let Some(old) = self.chats.take(id) else { return self.composer.view.home() };
        let told = crate::chats::told(&old.lines, &told);
        if !self.start_conversation(None) {
            self.chats.list.insert(0, old);
            return;
        }
        self.chat.name = old.title;
        self.chat.was = [old.was, vec![old.id]].concat();
        self.lines = old.lines;
        self.composer.view.home();
        self.submit_as(text, told);
        self.save_chats();
    }

    /// Once a pass of the loop: a Mac that can is told which chats are gone for good (slip.rs says when they are), once a connection and again when there is another. (One that says nothing is
    /// told again with the next connection: they are kept in a file until it answers.)
    pub(super) fn tell_gone(&mut self, now: Instant) {
        if self.mac_forgets && self.session.is_some() && self.told_gone.is_none() && !self.gone.ids.is_empty() {
            self.told_gone = Some(now);
            self.send_json_sure(json!({"t": "forget_chats", "ids": self.gone.ids}));
        }
    }

    /// The same question once more: its answer gives way to the new one.
    fn ask_again(&mut self) {
        let Some(at) = self.lines.iter().rposition(|(you, text)| *you && MissionCard::from_brief(text).is_none()) else { return };
        let (_, text) = self.lines[at].clone();
        if timer::read(&text).is_some_and(|asked| self.set_timer(asked, &text)) {
            return;
        }
        self.lines.truncate(at);
        self.submit_handoff(text);
    }

    pub(super) fn chosen_foot(&mut self, hit: Hit) {
        let here = self.composer.view.page;
        match hit {
            Hit::Install | Hit::TryIt => {
                self.edge_answered("ask");
                self.accept_staged_offer(hit == Hit::TryIt)
            }
            Hit::NotNow => {
                self.edge_answered("ask");
                // (one that only waits, or that nobody asked for yet, goes on among the chats)
                if self.staged_offer.as_ref().is_some_and(|o| o.accepted || !matches!(o.state.as_str(), "ready" | "building")) {
                    self.dismiss_staged_offer();
                }
                self.composer.view.go_back();
            }
            Hit::Retry => {
                let ended = match (&self.composer.view.outcome, here) {
                    (_, Page::Build(id)) => Some(id),
                    (Some(Outcome::Build(id)), _) => Some(*id),
                    _ => None,
                };
                if let Some(id) = ended {
                    self.build_again(id);
                    self.composer.view.clears.set(true);
                }
            }
            Hit::Leave => {
                self.composer.view.clears.set(true);
                self.edge_answered("ask");
                if let Some(id) = self.waiting_here() {
                    self.composer.view.left.push(id);
                }
                self.composer.view.outcome = None;
                if matches!(here, Page::Build(_)) {
                    self.composer.view.go_back();
                }
            }
            Hit::Open(name) => {
                self.composer.view.outcome = None;
                self.open_app(&name, true);
            }
            Hit::Different => {
                let about = match (self.composer.view.outcome.clone(), here) {
                    (_, Page::Build(id)) | (Some(Outcome::Build(id)), _) => self.became(id),
                    (Some(Outcome::App(name, title)), _) => Some(self.app_named(&name, &title)),
                    _ => None,
                };
                self.composer.view.outcome = None;
                self.change(about);
            }
            Hit::Restart => {
                let _ = (self.sys_hook)("power reboot");
            }
            Hit::Settings => {
                let _ = (self.sys_hook)("set ui.settings updates");
                let _ = (self.sys_hook)("open /apps/settings");
            }
            _ => {}
        }
    }

    /// One came by what the edge says: to the voice while there is one, to the question that waits, to what is being made, or
    /// to the answer that is being written.
    pub(crate) fn stand_at_work(&mut self) {
        let live = self.builds.live();
        let asks = live.iter().find(|j| j.waits).map(|j| j.id);
        let goes = live.iter().find(|j| j.goes()).map(|j| j.id);
        let offer = self.staged_offer.as_ref().filter(|o| o.accepted || o.state == "ready").map(|o| o.state == "ready" && !o.accepted);
        let talks = self.header_voice_active();
        let page = if talks {
            self.composer.typing = false;
            None
        } else if let Some(id) = asks {
            Some(Page::Build(id))
        } else if offer == Some(true) {
            Some(Page::Offer)
        } else if self.answering() || self.partial.is_some() {
            None
        } else if let Some(id) = goes {
            Some(Page::Build(id))
        } else {
            offer.map(|_| Page::Offer)
        };
        let view = &mut self.composer.view;
        view.home();
        if let Some(page) = page {
            view.go(page);
        }
        self.composer.log.borrow_mut().at_end = true;
        self.dirty = true;
        // (in front already, the ring goes from where it is)
        if talks && !self.focused {
            self.opens_talk();
        }
        self.composer.view.reads &= !talks;
    }

    /// Once a pass of the loop: nothing waits for the Mac in silence. What it was asked and says nothing to is said here, and
    /// everything is as it was before.
    pub(super) fn watch(&mut self, now: Instant) {
        let here = self.session.is_some();
        // (without the keyboard one writes at the end)
        if !self.composer.typing && self.composer.dictation.is_none() && !self.composer.rest.is_empty() {
            self.composer.gather();
            self.dirty = true;
        }
        let yes = self.chat.plan.as_ref().filter(|p| p.built && self.builds.job(p.id).is_none() && self.lines.last().is_some_and(|l| l.1 == talk::YES)).map(|p| p.id);
        self.step_dictation(now);
        let speaks = self.speaking || self.activity == Activity::Speaking;
        let w = &mut self.composer.view.waits;
        Waits::long(&mut w.unsent, here && !self.chat.pending.is_empty(), now);
        let say = Waits::long(&mut w.say, self.saying.is_some() && !speaks, now) >= ANSWERS;
        let plan = Waits::long(&mut w.plan, here && yes.is_some(), now) >= STUCK;
        // (a Mac that shows a new code by now, or none, never answers to the old one)
        let pairs = self.invitation.is_some() && self.relay_up;
        let was = self.composer.view.waits.no_mac(now);
        Waits::long(&mut self.composer.view.waits.pairs, pairs, now);
        self.dirty |= self.composer.view.waits.no_mac(now) != was;
        // (from now on something grows with it, or with what was asked for while talking)
        let made = self.making.makes_from(now).is_some();
        if self.builds.begins(now) | (std::mem::replace(&mut self.composer.view.makes, made) != made) {
            self.dirty = true;
        }
        if self.builds.unanswered(here, now) {
            self.composer.message = SILENT.into();
            self.dirty = true;
        }
        if say {
            self.saying = None;
            self.composer.message = "Your Mac does not read it out. Try again.".into();
            self.dirty = true;
        }
        if plan {
            // (the yes is taken back: its key stands there again)
            self.lines.pop();
            if let Some(p) = self.chat.plan.as_mut() {
                p.built = false;
            }
            self.composer.message = SILENT.into();
            self.persist_chat();
            self.dirty = true;
        }
    }

    /// The build on the page that waits for a yes.
    fn waiting_here(&self) -> Option<u64> {
        let on = if let Page::Build(id) = self.composer.view.page { Some(id) } else { None };
        self.builds.live().iter().filter(|j| j.waits).map(|j| j.id).find(|&id| on.map_or(self.asked_here(id), |o| o == id))
    }

    /// Yes: what was built goes on this phone. A change to the system itself is put on by the OS Store, which asks.
    pub(crate) fn install_build(&mut self, id: u64) {
        let Some(change) = self.builds.job(id).filter(|j| j.waits).map(|j| j.change.clone()) else { return };
        if self.session.is_none() {
            // (it comes from the Mac: the question stays)
            self.composer.message = AWAY.into();
            return;
        }
        self.edge_answered("ask");
        self.send_json_sure(json!({"t": "build_install", "id": id}));
        if change.is_empty() {
            self.builds.ask(id, Ask::Install, Instant::now());
            // (one sees it going on)
            if matches!(self.composer.view.page, Page::Look(_)) {
                self.composer.view.go_back();
            }
        } else {
            self.open_store(id, false);
        }
    }

    /// The store that has it, on that thing: to put it on this phone, or (`share`) to get its page ready for everyone, as
    /// the store's own ＋ does. Nothing is public before its owner says so there.
    fn open_store(&mut self, id: u64, share: bool) {
        let Some(job) = self.builds.job(id).cloned() else { return };
        if job.change.is_empty() {
            let app = self.app_of(&job).unwrap_or_default();
            let _ = (self.sys_hook)(&format!("set ui.store {app}"));
            let _ = (self.sys_hook)("open /apps/store");
            return;
        }
        if share {
            let ask = json!({"ask": "prepare", "id": job.change, "title": job.title});
            if std::fs::write(&self.shop.files.ask, ask.to_string()).is_ok() {
                self.shop_errand();
            }
        }
        // (what the store opens at: apps/open/osstore/src/main.rs `seen`)
        let _ = std::fs::write(format!("{}show", self.shop.files.ask.trim_end_matches("ask")), if share { format!("publish/{}\t{}", job.change, job.title) } else { format!("made/{}", job.change) });
        let _ = (self.sys_hook)("open /apps/osstore");
    }

    pub(super) fn chosen_more(&mut self, hit: Hit) {
        let now = Instant::now();
        match hit {
            Hit::Copy(text) => match violet::clip::copy(&text) {
                Ok(()) => {
                    fp::feel::haptic("tick");
                    self.edge_copied();
                }
                Err(violet::clip::Not::TooLong) => self.composer.message = "Too long to copy.".into(),
                Err(_) => self.composer.message = "Could not copy it.".into(),
            },
            // (a second touch on the same one ends it; on another one that is read instead)
            Hit::Say(text) if self.saying.as_ref() == Some(&text) || self.speaking && self.saying.is_none() => self.stop_speaking(true),
            Hit::Say(text) => {
                if self.saying.is_some() {
                    self.stop_speaking(true);
                }
                if self.session.is_none() {
                    self.composer.message = "Your Mac reads it out, and it is not there right now.".into();
                } else {
                    self.send_json_sure(json!({"t": "say", "text": text}));
                    self.halt.new_sound();
                    self.saying = Some(text);
                }
            }
            Hit::BuildIt if self.session.is_none() => self.composer.message = AWAY.into(),
            Hit::BuildIt => {
                let Some(id) = talk::plan(self).map(|p| p.id) else { return };
                self.send_json_sure(json!({"t": "build_plan", "id": id}));
                if let Some(p) = self.chat.plan.as_mut() {
                    p.built = true;
                }
                self.composer.view.expects = Some(id);
                self.say_line(true, talk::YES.into());
                // (said yes to while talking: one sees it being built)
                if self.home_session {
                    self.end_voice_session(true);
                }
                self.composer.log.borrow_mut().at_end = true;
                self.persist_chat();
            }
            Hit::Differently => self.write(""),
            Hit::NoPicture => {
                if let Some(p) = self.composer.view.picture.take() {
                    let _ = std::fs::remove_file(p.path);
                }
            }
            Hit::Photo => {
                self.composer.typing = false;
                self.composer.view.go(Page::Photo);
                self.start_photo();
            }
            Hit::Screen => {
                let name = std::mem::take(&mut self.composer.view.came_from);
                self.composer.view.menu = Menu::None;
                self.composer.typing = false;
                crate::look::before(name, self.saved.screenshot_pairing(), self.looks());
            }
            Hit::Shoot => {
                fp::feel::haptic("commit");
                if let Some((_, take)) = &self.photo {
                    take.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Hit::Allow(id) => self.install_build(id),
            Hit::Discard(_) if self.session.is_none() => self.composer.message = AWAY.into(),
            Hit::Discard(id) => {
                self.edge_answered("ask");
                self.send_json_sure(json!({"t": "build_stop", "id": id}));
                self.go_back();
            }
            Hit::See(id) => {
                let v = &mut self.composer.view;
                v.pour.set(show::Pour::new());
                v.poured.set(false);
                v.go(Page::Look(id));
            }
            Hit::SeeOffer => {
                let v = &mut self.composer.view;
                v.pour.set(show::Pour::new());
                v.poured.set(false);
                v.go(Page::LookOffer);
            }
            Hit::ChangeOffer => {
                let offer = self.staged_offer.as_ref().map(|o| (o.kind == "app", o.target_name.clone(), o.title.clone()));
                let about = offer.map(|(app, name, title)| if app { self.app_named(&name, &title) } else { About { name: String::new(), sign: "system".into(), what: wish::What::Handed(format!("Change {title}:")), title } });
                self.change(about);
            }
            Hit::ToStore(id) => {
                // (from its own page it is to be shared; from the talk it is to be found)
                let share = matches!(self.composer.view.page, Page::Look(_));
                self.open_store(id, share);
            }
            Hit::ChangeIt(id) => {
                let about = self.became(id);
                self.change(about);
            }
            Hit::Side(new) => self.composer.view.pour_to(new, now),
            _ => {}
        }
    }

    /// Where a picture that was taken comes in.
    fn looks(&self) -> std::sync::mpsc::Sender<crate::look::Seen> {
        let (tx, rx) = std::sync::mpsc::channel();
        let app = self.tx.clone();
        std::thread::spawn(move || {
            for seen in rx {
                if app.send(crate::Msg::Look(seen)).is_err() {
                    return;
                }
            }
        });
        tx
    }

    pub(crate) fn start_photo(&mut self) {
        self.stop_photo();
        let (stop, take) = (std::sync::Arc::new(false.into()), std::sync::Arc::new(false.into()));
        crate::look::camera(std::sync::Arc::clone(&stop), std::sync::Arc::clone(&take), self.looks());
        self.photo = Some((stop, take));
    }

    pub(crate) fn stop_photo(&mut self) {
        if let Some((stop, _)) = self.photo.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.photo_view = None;
    }

    pub(crate) fn on_look(&mut self, seen: crate::look::Seen) {
        match seen {
            crate::look::Seen::Preview(w, h, px) if self.photo.is_some() => self.photo_view = Some((w, h, px)),
            crate::look::Seen::Preview(..) => return,
            crate::look::Seen::Taken(taken) => {
                if self.composer.view.page == Page::Photo {
                    self.go_back();
                }
                match taken {
                    Ok(held) => {
                        if let Some(old) = self.composer.view.picture.replace(held) {
                            let _ = std::fs::remove_file(old.path);
                        }
                        self.composer.typing = true;
                    }
                    Err(why) => self.composer.message = why,
                }
            }
        }
        self.dirty = true;
    }

    /// Build it once more: the Mac still has it, or its brief is in the talk and is handed over again.
    fn build_again(&mut self, id: u64) {
        self.composer.view.outcome = None;
        if self.session.is_none() {
            self.composer.message = AWAY.into();
        } else if self.mac_tells {
            self.send_json_sure(json!({"t": "build_retry", "id": id}));
            self.builds.ask(id, Ask::Again, Instant::now());
            self.composer.view.expects = Some(id);
        } else if let Some((_, brief)) = self.lines.iter().rev().find(|(you, t)| *you && MissionCard::from_brief(t).is_some_and(|c| c.number == id)).cloned() {
            self.composer.view.home();
            self.submit_handoff(brief);
        } else {
            self.composer.message = "Try it again in Violet Agent on your Mac.".into();
        }
    }

    pub(super) fn chosen_mac(&mut self, hit: Hit) {
        match hit {
            Hit::Read => {
                self.stop_scan();
                // (the code from before did not lead to a Mac: it is not waited for any more)
                if self.invitation.take().is_some() {
                    self.connect();
                }
                self.composer.view.go(Page::Scan);
                self.start_scan();
            }
            Hit::Show => {
                self.stop_scan();
                self.composer.view.go(Page::Show);
                // (a phone that has a Mac leaves it for as long as its code is shown; it is kept until another answered)
                if self.paired() && !self.rejoin {
                    self.rejoin = true;
                    self.connect();
                } else if !self.relay_up {
                    self.relay_send(Vec::new());
                }
            }
            Hit::Wifi => {
                // (the page stays where it is: online again, it shows the code)
                let _ = (self.sys_hook)("set ui.settings wifi");
                let _ = (self.sys_hook)("open /apps/settings");
            }
            Hit::Local if !self.local_pending => self.pair_local(),
            Hit::Cancel => {
                self.invitation = None;
                self.composer.view.page = if self.paired() { Page::Mac } else { Page::Talk };
                self.composer.view.back.clear();
                if self.rejoin { self.stay_with_this_mac() } else { self.connect() }
            }
            Hit::Start => {
                self.composer.view.paired_at = None;
                self.composer.view.home();
            }
            Hit::Awake(on) | Hit::Ask(on) => {
                let key = if matches!(hit, Hit::Awake(_)) { "awake" } else { "ask" };
                // (shown at once; the Mac says how it stands)
                if let Some(s) = self.mac_settings.as_mut() {
                    if key == "awake" { s.0 = on } else { s.1 = on }
                }
                self.send_json_sure(json!({"t": "setting", "key": key, "on": on}));
                // (Settings, Violet, says the same of what comes out of the Mac's own chats: one choice for both, main.rs `apply_install_prefs`)
                if key == "ask" && self.auto_apps == on {
                    self.auto_apps = !on;
                    (self.sys_hook)(if on { "set fp.agentAutoApps off" } else { "set fp.agentAutoApps on" });
                    self.send_json_sure(json!({"t": "install_prefs", "apps": !on}));
                }
            }
            Hit::Who => {
                self.models.error.clear();
                if self.session.is_some() && !self.models.ready {
                    self.send_json_sure(json!({"t": "chat_models"}));
                }
                self.composer.view.go(Page::Who);
            }
            Hit::Choose(choice) => {
                self.models.error.clear();
                let v = &mut self.composer.view;
                let listed = menus::lists(v.menu);
                if self.models.asks(&choice).is_none() {
                    // (chosen: the list stays, and under the one that was touched one sets how hard it thinks. With a Mac that names no levels there is nothing more to set, and it goes back into its key)
                    if listed && !self.models.sets_levels() {
                        v.menu = Menu::None;
                    }
                    return self.choose(&choice);
                }
                if listed {
                    // the question grows out of the whole list
                    v.touched.set(Some(menus::Out::floating(v.menu_at.get())));
                    v.menu = Menu::None;
                    v.menu_was.set(Menu::None);
                    v.menu_in.set(motion::Slide::at(0.));
                    v.list_ends();
                }
                v.float = Some(Float::Use(choice));
            }
            Hit::Unpair => self.composer.view.float = Some(Float::Unpair),
            Hit::Yes => match self.composer.view.float.take() {
                Some(Float::Unpair) => self.unpair(true),
                Some(Float::Use(choice)) => self.choose(&choice),
                _ => {}
            },
            _ => {}
        }
    }

    /// Who answers from now on. What is sent meanwhile goes after it on the same way, so nothing has to wait for the Mac's yes.
    pub(crate) fn choose(&mut self, choice: &crate::models::Choice) {
        if self.session.is_none() {
            self.composer.message = AWAY.into();
        } else if let Some(ask) = self.models.pick(choice, Instant::now()) {
            self.send_json_sure(ask);
        }
        self.dirty = true;
    }

    /// Nobody else is to be paired after all: back to the Mac this phone has.
    pub(crate) fn stay_with_this_mac(&mut self) {
        self.rejoin = false;
        self.invitation = None;
        self.connect();
    }
}
