//! The phone's top edge: what the phone has to say runs out of it, and a finger pulls it down
//! (companion/mac/taste/os-store, version 8, 140 to 158).
//!
//! One small application of the image, `/apps/topedge`, draws it, into a screen surface like any
//! application's, only that its pixels carry their opacity. This lays that surface over whatever is
//! in front, as the last of every frame (`scanout::wrote`): an application never sees it, need not
//! know of it, and cannot draw over it. The camera's disc and the lamps of the microphone and the
//! camera stay Display's, above both.
//!
//! - **Place.** With each frame (seventeen words after `PresentRect`'s own, `Place::read`) it says how many
//!   rows from the top hold anything, how bright the rest of the screen stays (256 all of it) and how much lighter it is (`toplayer::lighten`), whether the
//!   time and the charge step aside (`BAND_*`), where a finger is its own, whether every finger is,
//!   where the page is out of focus while Violet looks at it (fog.rs), and from which row on something of it
//!   stands at the foot of the glass (Violet at the thumb), with where a finger is that's. What lies between
//!   the two is the page's alone: a page that scrolls there costs nothing more.
//! - **Fingers.** A pull that begins in the status band is the edge's (Display hands it over with
//!   where it began), and what begins on what it shows, or at Home's foot where it may pull Violet up. The
//!   application in front hears nothing of them.
//! - **News.** `top take` gives it what happened since: what an application notified, the volume, whether
//!   the screen can be seen, and what the phone's own applications let it say (`top say KEY WORDS`).
//!   What a person answered there goes back to who said it (`top tell`, `top answers`). Whoever says that something is only tried hears
//!   "lock" there as well, when the phone is put away (`Said::put_away`).
//! - **A live session.** While the Agent carries an installed app's live session (`agent.session`, docs/app-sessions.md) the
//!   runtime itself says a tile under the key `session`: the app's title and sign, Mute (or Unmute) and End. Its answers are
//!   the runtime's (`top_answer`): the key mutes or unmutes the Agent's microphone, End ends the call, and a touch opens the
//!   app, or the Agent while the session is shown on its purple screen (`agent.surface` = `agent`; the tile then wears the
//!   app's sign on purple). No application can say anything under that key, nor look like it (violet::top::Say `tamed`).
use super::super::toplayer::{session_say, News, Place, Said, Step, Trail, Volume, Waits};
use super::*;

pub const APP: &str = "/apps/topedge";
/// Home shows its first page before the edge starts.
const AFTER_HOME_NS: u64 = 700_000_000;
/// How often Audio is asked how loud it is: with every other pass, so that a press is seen soon; and with every picture while one of its keys is down, so that the edge's line ends with what one hears.
const VOLUME_EVERY_NS: u64 = 30_000_000;
const VOLUME_HELD_NS: u64 = 16_000_000;
const LINE: usize = 600;
/// The key of the live session's tile: the runtime's alone.
pub const SESSION: &str = "session";

#[derive(Default)]
pub struct Top {
    /// The process, and when it may be started again.
    app: Option<(usize, u32)>,
    again_ns: u64,
    falls: u32,
    /// Of the frame on the screen.
    pub place: Place,
    /// The finger that is down is its own; where it was last; and from which row on it is told of it (`top_pull`).
    held: bool,
    at: (i32, i32),
    from: i32,
    /// The finger Home has.
    pub trail: Trail,
    news: News,
    said: Said,
    said_ns: u64,
    answers: Vec<(u32, String)>,
    volume: Volume,
    volume_ns: u64,
    seen: bool,
    /// It has shown itself: from then on Display draws the drop at rest.
    shown: bool,
    /// Home has said that there is room at its foot for what may sit there (`top foot`).
    foot: bool,
    /// What of the page is to be laid again for its last frame, while that moves.
    pub waits: Waits,
    /// What the session's tile says now ("" none), and the app it is for with its title (read once for each session).
    session: String,
    session_of: (String, String),
}

impl Top {
    pub fn is(&self, i: usize, pid: u32) -> bool {
        self.app == Some((i, pid))
    }
    pub fn held(&self) -> bool {
        self.held
    }
    /// Something of it is on the glass: with each of its frames the page under it is laid again.
    pub fn lies(&self) -> bool {
        self.place.seen()
    }
    /// It runs: the black round the camera is there, whatever it shows beside that.
    pub fn shown(&self) -> bool {
        self.shown
    }
}

impl Runtime {
    /// Slot `i` holds the edge: it is never frozen nor closed for another app, as Home is not.
    pub fn is_top(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| self.shell.top.is(i, a.pid))
    }

    /// It has something to hear (`top take`), or the look is another one.
    pub fn wake_top(&mut self) {
        if let Some((i, _)) = self.shell.top.app {
            self.event(i, InputEvent { timestamp_us: sys::now_ns() / 1000, kind: EVENT_TOP, ..InputEvent::default() });
        }
    }
    pub fn top_news(&mut self, line: String) {
        if self.shell.top.app.is_some() {
            self.shell.top.news.add(line);
            self.wake_top();
        }
    }

    /// Once a pass: it runs, behind Home, and hears of what the runtime itself knows.
    pub fn top_tick(&mut self, now: u64) {
        let rests = self.page_rests();
        if let Some(t) = self.shell.top.waits.due(rests, now) {
            self.recompose(t);
        }
        if let Some((i, pid)) = self.shell.top.app {
            if !self.apps[i].as_ref().is_some_and(|a| a.pid == pid) {
                // gone: what it showed goes with it, and it comes again, later each time
                let t = &mut self.shell.top;
                t.falls += 1;
                t.again_ns = now + 1_000_000_000 * (1 << t.falls.min(6)) as u64;
                (t.app, t.place, t.held, t.shown) = (None, Place::default(), false, false);
                t.news.clear();
                super::super::scanout::set_top(None, false);
                self.recompose([0, 0, WIDTH as u32, HEIGHT as u32]);
            }
        }
        if self.shell.top.app.is_none() {
            let home_drawn = self.home.and_then(|h| self.apps[h].as_ref()).and_then(|a| a.surface.as_ref()).is_some_and(|s| s.has_frame);
            if !home_drawn || !self.focused {
                return;
            }
            if self.shell.top.again_ns == 0 {
                self.shell.top.again_ns = now + AFTER_HOME_NS;
            }
            if now < self.shell.top.again_ns {
                return;
            }
            self.shell.top.again_ns = u64::MAX;
            if self.fs.stat(APP).is_none() {
                return;
            }
            match self.launch(APP, &[], None) {
                Ok(i) => {
                    let pid = self.apps[i].as_ref().map_or(0, |a| a.pid);
                    let t = &mut self.shell.top;
                    (t.app, t.volume, t.seen) = (Some((i, pid)), Volume::default(), false);
                    t.said.again().for_each(|l| t.news.add(l));
                    // (what was said before it ran: which application is in front, and whether Home has room at its foot)
                    t.news.add(String::from(if t.foot { "foot 1" } else { "foot 0" }));
                    self.top_front();
                }
                Err(e) => crate::log!("could not start the top edge: {}", e),
            }
            return;
        }
        if now >= self.shell.top.said_ns {
            // (whoever said it is gone, so nobody will take it back)
            self.shell.top.said_ns = now + 500_000_000;
            let gone: Vec<String> = {
                let (apps, top) = (&self.apps, &mut self.shell.top);
                top.said.left(|pid| apps.iter().flatten().any(|a| a.pid == pid)).collect()
            };
            gone.into_iter().for_each(|l| self.top_news(l));
        }
        self.top_session();
        let seen = self.focused && !super::super::trusted_ui::covers() && !self.power.asleep;
        if seen != self.shell.top.seen {
            self.shell.top.seen = seen;
            if !seen {
                self.top_let_go();
                self.shell.top.volume.unseen();
                // (what stood there is old when the screen comes back: its next frame is a new one)
                self.shell.top.place = Place::default();
                super::super::scanout::set_top(None, self.shell.top.shown);
            }
            self.top_news(String::from(if seen { "screen on" } else { "screen off" }));
        }
        let away = !self.focused || self.power.asleep || super::super::trusted_ui::locked();
        if let Some(line) = self.shell.top.said.put_away(away) {
            self.top_answer(line);
        }
        if seen && self.audio && now >= self.shell.top.volume_ns {
            self.shell.top.volume_ns = now + VOLUME_EVERY_NS;
            let v = request(GET, VOLUME, 0);
            if v.op == OK {
                // (each press counts, at either end too; and a key that is down says for how long it has been)
                let way = [(AUDIO_KEY_UP, 1), (AUDIO_KEY_DOWN, -1)].into_iter().find(|k| v.arg & k.0 != 0).map(|k| k.1);
                let key = way.map(|way| (way, u16::from_le_bytes([v.tail[1], v.tail[2]])));
                if key.is_some() {
                    self.shell.top.volume_ns = now + VOLUME_HELD_NS;
                }
                if let Some(line) = self.shell.top.volume.hears(v.value, VOLUME_MAX, v.tail[0], key) {
                    self.top_news(line);
                }
            }
        }
    }
    /// The live session's tile: there while the Agent carries an app's call (`agent.session` names it and the call is on),
    /// said again when the microphone is muted or unmuted or the session moves to or from the Agent's screen
    /// (`agent.surface`), taken back when the call ends or the Agent is gone.
    fn top_session(&mut self) {
        let none = self.ephemeral_settings.get("agent.session").is_none_or(|n| n == "-");
        if none && self.shell.top.session.is_empty() {
            return;
        }
        let agent = self.apps.iter().flatten().find(|a| a.path == super::super::appstore::INSTALLER).map(|a| a.pid);
        let name = self.ephemeral_settings.get("agent.session").filter(|n| super::super::sysui::session_name_ok(n)).cloned();
        let line = match (name, agent) {
            (Some(name), Some(_)) if self.agent_on() => {
                if self.shell.top.session_of.0 != name {
                    let title = self.titles().into_iter().find(|(n, _)| *n == name).map(|(_, t)| t).unwrap_or_default();
                    self.shell.top.session_of = (name, title);
                }
                let (name, title) = &self.shell.top.session_of;
                let on_agent = self.ephemeral_settings.get("agent.surface").is_some_and(|s| s == "agent");
                String::from(SESSION) + " " + &session_say(name, title, self.agent_muted(), on_agent)
            }
            _ => String::new(),
        };
        if line == self.shell.top.session {
            return;
        }
        self.shell.top.session = line.clone();
        let said = if line.is_empty() { String::from(SESSION) } else { line };
        self.shell.top.said.say(agent.unwrap_or(0), SESSION, &said);
        self.top_news(String::from("say ") + &said);
    }

    /// What was answered on the session's tile: "key" mutes or unmutes, "end" ends the call. (A touch opens the app: the edge
    /// does that itself, from the tile's `open`.)
    fn session_answer(&mut self, what: &str) -> &'static str {
        let now = sys::now_ns();
        match what {
            "key" => {
                let verb = self.toggle_agent_mute(now);
                crate::log!("top edge: the session's microphone ({verb})");
            }
            "end" => {
                let verb = self.end_agent_voice_call(now);
                crate::log!("top edge: the session ends ({verb})");
            }
            _ => {}
        }
        "ok\n"
    }

    /// When `top_tick` is next due.
    pub fn top_deadline(&self) -> Option<u64> {
        let t = &self.shell.top;
        let own = if t.app.is_none() { (t.again_ns != 0 && t.again_ns != u64::MAX).then_some(t.again_ns) } else { (t.seen && self.audio).then_some(t.volume_ns) };
        [own, t.waits.deadline()].into_iter().flatten().min()
    }

    /// Another app came to the front, or Home: it may want to put away what it shows.
    pub fn top_front(&mut self) {
        let name = self.foreground.and_then(|i| self.apps[i].as_ref()).map(|a| a.path.clone()).unwrap_or_default();
        self.top_news(String::from("front ") + &name);
    }

    /// A frame of the edge.
    pub fn top_present(&mut self, i: usize, r: PresentRect, place: Place) {
        if r.buffer_index > 1 {
            return;
        }
        let Some(s) = self.apps[i].as_mut().and_then(|a| a.surface.as_mut()) else { return };
        s.shown = r.buffer_index;
        s.has_frame = true;
        s.presents = s.presents.wrapping_add(1);
        let (pages, base) = (s.pages.clone(), s.shown as usize * BUFFER_BYTES);
        // (its black is over all four corners of the glass: over all of it. It runs down from the top, or up from a thumb at the foot)
        let black = |x: usize, y: usize| unsafe { (s.byte(s.shown as usize * BUFFER_BYTES + y * STRIDE + x * 4) as *const u32).read_volatile() } >> 24 == 255;
        let covers = place.rows as usize >= HEIGHT && [(0, HEIGHT - 1), (WIDTH - 1, HEIGHT - 1), (0, 0), (WIDTH - 1, 0)].iter().all(|&(x, y)| black(x, y));
        if !self.shell.top.lies() && place.seen() {
            // (the page is read whenever a frame of the edge comes, also while its application draws in it: what that draws all the time is there
            // as it was last whole, stage.rs `Parts`. Half of the drawing on Violet's page was missing for a picture, twice in 36 times she came)
            if let Some((n, pid)) = self.on_glass().and_then(|n| Some((n, self.apps[n].as_ref()?.pid))) {
                self.parts_of(n, pid, sys::now_ns());
            }
        }
        let was = core::mem::replace(&mut self.shell.top.place, place);
        if place.fog.is_some() && self.shell.turning.turn.is_none() {
            // (she looks: the page that is seen is read, a part with each frame, before the blur is on it. While her own waits under the black that is still
            // the one behind it, and stays as far out of focus as it was)
            let page = self.seen().and_then(|i| self.apps[i].as_ref()).and_then(|a| Some((a.pid, a.surface.as_ref().filter(|s| s.has_frame)?)));
            if let Some((pid, s)) = page {
                super::super::scanout::haze(Some((&super::moving::Shown(s), (pid, s.presents))));
            }
        } else if place.fog.is_none() && was.fog.is_some() {
            super::super::scanout::haze(None);
        }
        super::super::scanout::set_top(place.seen().then(|| super::super::scanout::TopFrame { pages, base, rows: place.rows, foot: place.foot, keep: place.keep, lighter: place.lighter, band: if place.rests() { super::super::toplayer::BAND_REST } else { place.band.max(super::super::toplayer::BAND_EARS) }, fog: place.fog }), true);
        let first = !core::mem::replace(&mut self.shell.top.shown, true);
        let own = [r.x.min(WIDTH as u32), r.y.min(HEIGHT as u32), r.x.saturating_add(r.width).min(WIDTH as u32), r.y.saturating_add(r.height).min(HEIGHT as u32)];
        let mut t = place.touched(&was, own);
        if place.band != was.band || first || place.rests() != was.rests() {
            // the band is printed anew over what lies under it
            t = [0, t[1].min(0), WIDTH as u32, t[3].max(super::super::sysui::BAND_H)];
        }
        // (first, or what is no longer under its black would be seen once more)
        self.under_frame(place.all, covers);
        if t[0] < t[2] && t[1] < t[3] {
            // (a window that moves, and light that turns into dark, are pictures of the runtime's own: they have this frame with their next one)
            let rests = self.shell.motion.is_some() || self.shell.turning.turn.is_some() || self.page_rests();
            if let Some(t) = self.shell.top.waits.wants(t, rests, sys::now_ns()) {
                self.recompose(t);
            }
        }
    }

    /// Nobody draws in the page on the glass just now: each thread of its application waits for the runtime, and not in the middle of something (a page of memory, a file). (toplayer.rs `Waits`)
    fn page_rests(&self) -> bool {
        self.on_glass().is_none_or(|i| !self.at_work(i))
    }

    /// The app in front as it is, laid again over `r` and with it what stands above it.
    pub fn recompose(&mut self, r: [u32; 4]) {
        if !self.focused || super::super::trusted_ui::covers() || self.power.asleep {
            return;
        }
        if self.shell.motion.is_some() {
            // an app is on its way: its next frame is a whole one
            self.shell.motion_dirty = None;
            if let Some(m) = self.shell.motion.as_mut() {
                m.dirty = true;
            }
            return;
        }
        let Some(i) = self.on_glass().or(self.foreground) else {
            self.shell.dirty = true;
            return;
        };
        if self.shell.turning.turn.as_ref().is_some_and(|t| t.goes()) {
            return; // (all of the glass is composed with every refresh: turning.rs)
        }
        let Some(s) = self.apps[i].as_mut().and_then(|a| a.surface.as_mut()).filter(|s| s.has_frame) else {
            let ground = self.launch_ground();
            fill(r[0] as usize, r[1] as usize, (r[2] - r[0]) as usize, (r[3] - r[1]) as usize, ground);
            return;
        };
        let union = |p: [u32; 4]| [p[0].min(r[0]), p[1].min(r[1]), p[2].max(r[2]), p[3].max(r[3])];
        s.pending = Some(match s.pending {
            Some((p, since, took)) => (union(p), since, took),
            None => (r, sys::now_ns(), 0),
        });
        s.copy = Some(s.copy.map_or(r, union));
        self.flush_present(i);
    }

    /// The finger that is down is no longer anybody's (the screen went off, a question came).
    fn top_let_go(&mut self) {
        if core::mem::take(&mut self.shell.top.held) {
            self.shell.swallow = self.shell.held;
            self.shell.held = false;
            let (x, y) = self.shell.top.at;
            if let Some((i, _)) = self.shell.top.app {
                let y = y - self.shell.top.from;
                self.event(i, InputEvent { timestamp_us: sys::now_ns() / 1000, kind: EVENT_TOUCH_UP, code: 1, x, y, value: 0 });
            }
        }
    }

    /// Home was pulled down past its top, `from` the row the finger came from (the owner, 25 December: no search under Home
    /// any more, "we need to put this liquid thing at the top into place"): the finger is the edge's from now on, and to the
    /// edge it is as if it had come out of the glass just above it.
    fn top_pull(&mut self, i: usize, from: i32) -> &'static str {
        let Some((edge, _)) = self.shell.top.app.filter(|_| self.shell.top.seen) else {
            // (a phone without one has Home's own search there)
            return if self.fs.stat(APP).is_some() { "error soon\n" } else { "error nobody\n" };
        };
        if self.home != Some(i) || self.foreground != Some(i) || self.shell.top.held || self.shell.motion.is_some() {
            return "error no finger\n";
        }
        let now = sys::now_ns() / 1000;
        let way = self.shell.top.trail.pulled(from, now);
        if way.is_empty() {
            return "error no finger\n";
        }
        if self.shell.held {
            let (x, y) = self.shell.last_xy;
            let t = &mut self.shell.top;
            (t.held, t.at, t.from) = (true, (x, y), from);
            self.event(i, InputEvent { timestamp_us: now, kind: EVENT_TOUCH_UP, code: 1, x, y, value: 0 });
        }
        for step in way {
            let (kind, (timestamp_us, x, y), value) = match step {
                Step::Down(t, x, y) => (EVENT_TOUCH_DOWN, (t, x, y), 1),
                Step::Move(t, x, y) => (EVENT_TOUCH_MOVE, (t, x, y), 0),
                Step::Up(t, x, y) => (EVENT_TOUCH_UP, (t, x, y), 0),
            };
            self.event(edge, InputEvent { timestamp_us, kind, code: 0, x, y, value });
        }
        "ok\n"
    }

    /// A finger that only touched the foot of Home, where Violet may be pulled up from below: it was Home's, which hears of it as it happened.
    fn top_gives(&mut self, x: i32, y: i32) -> &'static str {
        let Some(h) = self.home.filter(|h| self.foreground == Some(*h) && self.focused) else { return "error nobody\n" };
        let timestamp_us = sys::now_ns() / 1000;
        for kind in [EVENT_TOUCH_DOWN, EVENT_TOUCH_UP] {
            self.event(h, InputEvent { timestamp_us, kind, code: 0, x, y, value: 0 });
        }
        "ok\n"
    }

    /// A report of the finger, before the app in front hears of it. True: it was the edge's.
    pub fn top_touch(&mut self, x: i32, y: i32, down: bool, now: u64) -> bool {
        let Some((i, _)) = self.shell.top.app else { return false };
        if !self.shell.top.held {
            let begins = down && !self.shell.held && self.focused && !super::super::trusted_ui::covers();
            // (with the band over the app, what begins in it and reaches here was pulled out of it)
            let pulled = cfg!(band_over_app) && (y as u32) < super::super::sysui::BAND_H && self.shell.motion.is_none();
            // (on what it shows it is a touch of that, not a pull out of the bare edge)
            let on_it = self.shell.top.place.owns(x, y, self.foreground == self.home, self.shell.motion.is_some());
            if !begins || !(pulled || on_it) {
                return false;
            }
            self.shell.top.held = true;
            self.shell.held = true;
            (self.shell.top.at, self.shell.top.from) = ((x, y), 0);
            self.shell.last_xy = (x, y);
            self.event(i, InputEvent { timestamp_us: now / 1000, kind: EVENT_TOUCH_DOWN, code: 0, x, y, value: i32::from(pulled && !on_it) });
            return true;
        }
        // (a lift need not say where: QEMU's says 0, 0)
        let (x, y) = if !down && (x, y) == (0, 0) { self.shell.top.at } else { (x, y) };
        let kind = if down { EVENT_TOUCH_MOVE } else { EVENT_TOUCH_UP };
        if down && (x, y) == self.shell.top.at {
            return true;
        }
        self.shell.top.at = (x, y);
        self.shell.last_xy = (x, y);
        self.shell.held = down;
        self.shell.top.held = down;
        self.event(i, InputEvent { timestamp_us: now / 1000, kind, code: 0, x, y: y - self.shell.top.from, value: 0 });
        true
    }

    /// How light the app in front is where the edge's shapes lie over it: 0 to 255.
    fn top_ground(&self) -> u32 {
        let Some(s) = self.foreground.and_then(|i| self.apps[i].as_ref()).and_then(|a| a.surface.as_ref()).filter(|s| s.has_frame) else { return 255 };
        let (mut sum, mut n) = (0u32, 0u32);
        for y in (24..200).step_by(16) {
            for x in (20..WIDTH).step_by(40) {
                let c = unsafe { (s.byte(s.shown as usize * BUFFER_BYTES + y * STRIDE + x * 4) as *const u32).read_volatile() };
                sum += ((c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255)) / 10;
                n += 1;
            }
        }
        sum / n.max(1)
    }

    /// `KEY WHAT`: what was answered to something that was said here, back to who said it.
    fn top_answer(&mut self, text: &str) -> &'static str {
        let Some(key) = text.split(' ').next() else { return "error key\n" };
        if key == SESSION {
            return self.session_answer(text.split(' ').nth(1).unwrap_or(""));
        }
        let Some(pid) = self.shell.top.said.of(key) else { return "error nobody\n" };
        // (what it opens now comes from here: places.rs)
        self.shell.places.answered(pid, text.split(' ').nth(1).unwrap_or(""), sys::now_ns());
        let t = &mut self.shell.top;
        if text.ends_with(" end") {
            t.said.over(key);
        }
        if t.answers.len() >= 16 {
            t.answers.remove(0);
        }
        t.answers.push((pid, String::from(text)));
        match self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == pid)) {
            Some(n) => {
                self.event(n, InputEvent { timestamp_us: sys::now_ns() / 1000, kind: EVENT_TOP, ..InputEvent::default() });
                "ok\n"
            }
            None => "error gone\n",
        }
    }

    /// `top …` (sysui.rs `may` says who may give which).
    pub fn top_command(&mut self, i: usize, cmd: &super::super::sysui::Command, _: &super::super::sysui::Permit) -> String {
        let (line, mut words) = (cmd.line, cmd.words());
        let pid = self.apps[i].as_ref().map_or(0, |a| a.pid);
        let rest = |verb: &str| line.trim_start().strip_prefix("top").map_or("", str::trim_start).strip_prefix(verb).unwrap_or("").trim();
        match words.next() {
            Some("take") => {
                self.shell.top.news.take()
            }
            Some("ground") => alloc::format!("{}\n", self.top_ground()),
            Some("pull") => String::from(self.top_pull(i, words.next().and_then(|w| w.parse().ok()).unwrap_or(0))),
            Some("gives") => {
                let mut at = || words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
                let (x, y) = (at(), at());
                String::from(self.top_gives(x, y))
            }
            // Talk was touched there: she is to hear, and is started if she does not run.
            Some("calls") => {
                self.agent_behind();
                String::from("ok\n")
            }
            // Home: there is room at its foot for what may sit there, or there is not.
            Some("foot") if self.home == Some(i) => {
                let free = words.next() == Some("1");
                if core::mem::replace(&mut self.shell.top.foot, free) != free {
                    self.top_news(String::from(if free { "foot 1" } else { "foot 0" }));
                }
                String::from("ok\n")
            }
            Some("foot") => String::from("error not allowed\n"),
            // What a person answered, back to who asked.
            Some("tell") => String::from(self.top_answer(rest("tell"))),
            Some("say" | "copied") if self.fs.stat(APP).is_none() => String::from("error nobody\n"),
            // `top copied`: whoever is in front says that something was copied. One word, the same for everyone, and none of its own.
            Some("copied") => match self.shell.top.said.copied(pid, rest("copied"), sys::now_ns()) {
                Ok(line) => {
                    if let Some(line) = line {
                        self.top_news(line);
                    }
                    String::from("ok\n")
                }
                Err(e) => String::from(e),
            },
            Some("say") => {
                let text: String = rest("say").chars().filter(|c| !c.is_control()).take(LINE).collect();
                let Some(key) = text.split(' ').next().filter(|k| !k.is_empty()).map(String::from) else { return String::from("error key\n") };
                // (the session's tile is the runtime's own)
                if key == SESSION {
                    return String::from("error not allowed\n");
                }
                // (the agent says it itself, and what copies for it has just said it: once is enough)
                if key == "copied" && text.len() > key.len() && !self.shell.top.said.copies(sys::now_ns()) {
                    return String::from("ok\n");
                }
                self.shell.top.said.say(pid, &key, &text);
                self.top_news(String::from("say ") + &text);
                String::from("ok\n")
            }
            // `top playing 1|0 TITLE<TAB>LINE`: what an application that may be heard plays; nothing: no more.
            Some("playing") => {
                if !self.holds(i, Cap::AudioOut) {
                    return String::from("error not allowed\n");
                }
                let text: String = rest("playing").chars().filter(|c| !c.is_control() || *c == '\t').take(160).collect();
                let path = self.apps[i].as_ref().map_or("", |a| a.path.as_str());
                let line = if text.is_empty() { String::from("music") } else { alloc::format!("music {path} {text}") };
                if text.is_empty() && self.shell.top.said.of("music") != Some(pid) {
                    return String::from("ok\n");
                }
                self.shell.top.said.say(pid, "music", &line);
                self.top_news(String::from("say ") + &line);
                String::from("ok\n")
            }
            // `top live WORDS`: how far something of any application's own is; nothing: no more. It stands there under the application's own
            // name and sign and leads back to it, whatever it says of itself (the edge sees to that: violet::top::Say `tamed`).
            Some("live") if self.fs.stat(APP).is_none() => String::from("error nobody\n"),
            Some("live") => {
                let text: String = rest("live").chars().filter(|c| !c.is_control()).take(LINE).collect();
                let path = self.apps[i].as_ref().map_or(String::new(), |a| String::from(self.started_as(&a.path)));
                let key = String::from("live:") + &path;
                let line = if text.is_empty() { key.clone() } else { alloc::format!("{key} {text}") };
                self.shell.top.said.say(pid, &key, &line);
                self.top_news(String::from("say ") + &line);
                String::from("ok\n")
            }
            Some("answers") => {
                let mut out = String::new();
                self.shell.top.answers.retain(|a| {
                    if a.0 == pid {
                        out.push_str(&a.1);
                        out.push('\n');
                    }
                    a.0 != pid
                });
                out
            }
            _ => String::from("error usage: top say KEY WORDS | copied | playing 1|0 TITLE | live WORDS | answers\n"),
        }
    }
}
