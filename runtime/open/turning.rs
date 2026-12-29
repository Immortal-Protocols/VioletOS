//! Light turns into dark on the glass (turn.rs has how): when that begins, what is composed while it goes on, and who hears of the other look when. The application in front is the first; it stands as it was until it is done. Home, behind
//! it, draws itself anew while the one page goes into the other, which wants nothing of the application any more; and the others once that is over. (All of them at once had the processor while the page in front was waited for.)
use super::super::motion_draw::Rect;
use super::super::stage::Whole;
use super::super::turn::{Step, Turn};
use super::super::{scanout, sysui, trusted_ui};
use super::moving::Shown;
use super::*;

/// Who still has to hear that the look is another one: Home; the others behind it. And whether what was changed is its light or dark (`sys_set`).
#[derive(Default)]
pub struct Turning {
    pub turn: Option<Turn>,
    pub other_light: bool,
    home: bool,
    rest: Option<usize>,
    /// It was an application's own change, told in this order: Display's answer has only the others to tell (`config_applied`).
    told: bool,
}

impl Runtime {
    /// The look was changed by application `by`: its number is the last thing set (look.rs `commit`). Who has to know does, in its turn.
    pub(super) fn look_changed(&mut self, by: usize) {
        let (seen, kept) = (self.foreground, self.home);
        for (i, app) in self.apps.iter_mut().enumerate() {
            let Some(app) = app.as_mut().filter(|a| i != by && ![seen, kept].contains(&Some(i)) && sysui::wears_the_look(&a.path)) else { continue };
            if let Some(s) = app.surface.as_mut() {
                s.has_frame = false;
            }
        }
        let turns = core::mem::take(&mut self.shell.turning.other_light) && self.turn_begins(by);
        let [home, front] = sysui::who_sees_the_look(by, self.foreground, self.home);
        if let Some(i) = front.filter(|&i| self.apps[i].is_some()) {
            // (as if it came to the front anew, and with a word why: Settings keeps its page)
            self.event(i, InputEvent { timestamp_us: sys::now_ns() / 1000, kind: EVENT_LIFECYCLE, code: FOCUS_LOOKS, x: 0, y: 0, value: LIFECYCLE_FOCUS_GAINED });
        }
        self.shell.turning.home = home.is_some();
        self.shell.turning.rest = Some(by);
        self.shell.turning.told = true;
        if !turns || home == self.foreground {
            self.home_hears();
        }
        // (what is pulled down at the top wears it too)
        self.wake_top();
    }
    /// Display has the new look on (its answer to the SYNC that told it of the commit). The applications this phone keeps an order for have
    /// heard of it, or will (`look_changed`, `turn_tick`); all others hear it now: one that came with nothing but the kit takes it on, too.
    /// A look that no application here set (a paired phone's, mod.rs) is everybody's news at once.
    pub(in super::super) fn config_applied(&mut self) {
        let ordered = core::mem::take(&mut self.shell.turning.told);
        for i in 0..MAX_APPS {
            let Some(app) = self.apps[i].as_ref() else { continue };
            let known = Some(i) == self.foreground || Some(i) == self.home || sysui::wears_the_look(&app.path);
            if !(ordered && known) {
                self.lifecycle(i, LIFECYCLE_CONFIG_CHANGED);
            }
        }
    }
    fn home_hears(&mut self) {
        if core::mem::take(&mut self.shell.turning.home) {
            if let Some(i) = self.home.filter(|&i| self.apps[i].is_some()) {
                self.lifecycle(i, LIFECYCLE_CONFIG_CHANGED);
            }
        }
    }
    /// The page that is seen is kept as it is.
    fn turn_begins(&mut self, by: usize) -> bool {
        let now = sys::now_ns();
        if !self.focused || trusted_ui::covers() || self.power.asleep || self.shell.motion.is_some() {
            return false;
        }
        let still = self.setting("fp.reduce").is_some_and(|v| v.trim() == "on");
        let Some(i) = self.on_glass() else { return false };
        let Some(app) = self.apps[i].as_ref() else { return false };
        let Some(s) = app.surface.as_ref().filter(|s| s.has_frame) else { return false };
        let page = Whole { page: &Shown(s), owner: app.pid, parts: &self.shell.moving.parts };
        match self.shell.turning.turn.as_mut().filter(|t| t.pid == app.pid) {
            Some(t) => {
                // (what is out of focus under it cannot be mixed once more: it goes on from the one there is more of)
                if t.there() >= 128 {
                    scanout::haze_turned();
                }
                t.again(&page, i == by, now);
            }
            None => self.shell.turning.turn = Turn::of(app.pid, &page, i == by, still, now),
        }
        scanout::haze_turns(None);
        self.shell.turning.turn.is_some()
    }

    pub fn turn_tick(&mut self, now: u64) {
        let Some(turn) = self.shell.turning.turn.as_mut() else {
            self.home_hears();
            if let Some(by) = self.shell.turning.rest.take() {
                for i in 0..MAX_APPS {
                    let hears = |a: &super::super::App| sysui::wears_the_look(&a.path);
                    if i != by && Some(i) != self.foreground && Some(i) != self.home && self.apps[i].as_ref().is_some_and(hears) {
                        self.lifecycle(i, LIFECYCLE_CONFIG_CHANGED);
                    }
                }
            }
            return;
        };
        let pid = turn.pid;
        let on = self.on_glass().filter(|&i| self.apps[i].as_ref().is_some_and(|a| a.pid == pid));
        let Some(i) = on.filter(|_| self.focused && self.shell.motion.is_none() && !trusted_ui::covers() && !self.power.asleep) else {
            // (something else is seen now: what is under it is its application's own again)
            self.shell.turning.turn = None;
            scanout::haze_turns(None);
            return;
        };
        if self.present_pending(i) {
            return; // (the last picture still waits for the panel)
        }
        let Some(turn) = self.shell.turning.turn.as_mut() else { return };
        match turn.step(now) {
            Step::Nothing => {}
            Step::Softens => {
                let page = self.apps[i].as_ref().and_then(|a| a.surface.as_ref());
                let ready = page.is_none_or(|s| scanout::haze_turns(Some((&Shown(s), (pid, s.presents)))));
                if let Some(turn) = self.shell.turning.turn.as_mut().filter(|_| ready) {
                    turn.softened();
                }
            }
            Step::Frame { begins } => {
                scanout::haze_there(turn.there());
                self.compose_all(i);
                if begins {
                    self.home_hears();
                    // (over a dark page a line runs along the edge's black, and what is out of focus under it has no milk in it: the edge asks what it lies over from now on)
                    self.top_news(String::from("ground"));
                }
            }
            Step::Over => {
                self.shell.turning.turn = None;
                scanout::haze_turned();
                self.compose_all(i);
            }
        }
    }
    pub fn turn_deadline(&self) -> Option<u64> {
        let t = &self.shell.turning;
        t.turn.as_ref().map(Turn::deadline).or((t.home || t.rest.is_some()).then_some(0))
    }
    fn compose_all(&mut self, i: usize) {
        if let Some(s) = self.apps[i].as_mut().and_then(|a| a.surface.as_mut()) {
            let all = [0, 0, WIDTH as u32, HEIGHT as u32];
            s.pending = Some((all, sys::now_ns(), 0));
            s.copy = Some(all);
            self.flush_present(i);
        }
    }

    /// Application `i` hands `r` of its page over while that turns: it is composed with the next picture. False: nothing turns.
    pub(super) fn turn_has(&mut self, i: usize, r: &PresentRect) -> bool {
        let Some(pid) = self.apps[i].as_ref().map(|a| a.pid) else { return false };
        let Some(t) = self.shell.turning.turn.as_mut().filter(|t| t.pid == pid) else { return false };
        t.handed(Rect { x: r.x as i32, y: r.y as i32, w: r.width.min(WIDTH as u32) as i32, h: r.height.min(HEIGHT as u32) as i32 });
        true
    }
}
