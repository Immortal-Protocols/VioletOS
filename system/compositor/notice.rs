//! A system notification is a short-lived way back to an item. The current
//! app stays interactive outside it. Display owns the visual queue and touch
//! claims. Only the Open Runtime knows how to find the sending application.
use super::{trusted, ui, Hardware, Pen, Rect, BAND_H, W};
use crate::protocol::*;

#[path = "notice_motion.rs"]
mod motion;
#[path = "notice_view.rs"]
mod view;

use motion::{Action, Motion};
use view::{Frame, Layout};

const TIMEOUT: u64 = 5_000_000_000;
const READING: u64 = 12_000_000_000;

#[derive(Clone, Copy)]
struct Note {
    pid: u32,
    route: [u8; 8],
    title: [u8; 20],
    text: [u8; 80],
    mark: [[u8; 3]; 24],
    has_mark: bool,
    installed: bool,
    large: bool,
    count: u8,
    posted: u64,
    kind: u32,
}

#[derive(Default)]
pub struct Notices {
    active: Option<Note>,
    waiting: [Option<Note>; 7],
    // Only one live presentation. A foreground visit, expiry or end
    // withdraws it. A transient alert borrows its place and then returns it.
    live: Option<Note>,
    hidden: bool,
    motion: Motion,
    layout: Layout,
    pub frame: Frame,
    pub printed: Frame,
    remaining: u64,
    clock: u64,
    reduced: bool,
    // Keep a confirmed offer on screen until Agent responds or the
    // bounded handoff elapses. No further action can be sent meanwhile.
    confirmation: u64,
    staged: Option<(u32, [u8; 160], u32)>,
    open: Option<(u32, [u8; 8])>,
    feedback: u32,
}

// The guest runs one Display per address space, on a guarded two-page
// stack. Keep both frame descriptions and the bounded queue off that stack.
// Each host test world instead owns an independent allocation.
#[cfg(target_os = "none")]
pub type Store = &'static mut Notices;
#[cfg(not(target_os = "none"))]
pub type Store = Box<Notices>;

#[cfg(not(target_os = "none"))]
pub fn store() -> Store {
    Box::default()
}

#[cfg(target_os = "none")]
pub fn store() -> Store {
    use core::sync::atomic::{AtomicBool, Ordering};
    static TAKEN: AtomicBool = AtomicBool::new(false);
    static mut STORAGE: core::mem::MaybeUninit<Notices> = core::mem::MaybeUninit::uninit();
    assert!(!TAKEN.swap(true, Ordering::Relaxed));
    // SAFETY: only the first caller can reach this write or take a reference.
    unsafe { (*core::ptr::addr_of_mut!(STORAGE)).write(Notices::default()) }
}

impl Notices {
    pub fn clear(&mut self) {
        if self.active.is_none() && self.live.is_none() && self.staged.is_none() && self.events() == 0 && self.printed.rect.is_empty() {
            return;
        }
        self.active = None;
        self.live = None;
        self.hidden = false;
        self.waiting.fill(None);
        self.staged = None;
        self.confirmation = 0;
        self.feedback = 0;
        self.open = None;
        self.motion = Motion::default();
        self.layout = Layout::default();
        self.frame = Frame::default();
        self.printed = Frame::default();
    }

    pub fn request(&mut self, m: &Message, now: u64) -> Message {
        if m.value == 0 {
            return Message::error(INVALID);
        }
        // Four 40-byte body fragments followed by an atomic header. A lock,
        // wrong sender, missing fragment or out-of-order write aborts staging.
        if m.key == SCREEN_NOTICE_TEXT {
            if m.arg == 0 {
                self.staged = Some((m.value, [0; 160], 0));
            }
            if let Some((pid, bytes, next)) = &mut self.staged {
                if *pid == m.value && m.arg < 4 && m.arg == *next {
                    let at = m.arg as usize * 40;
                    bytes[at..at + 32].copy_from_slice(&m.data);
                    bytes[at + 32..at + 40].copy_from_slice(&m.tail);
                    *next += 1;
                    return Message::result(0);
                }
            }
        } else if let Some((pid, body, 4)) = self.staged.take() {
            if pid == m.value {
                let note = Note {
                    pid,
                    text: body[..80].try_into().unwrap(),
                    route: m.tail,
                    installed: m.arg & 1 != 0,
                    large: m.arg & 2 != 0,
                    title: m.data[..20].try_into().unwrap(),
                    mark: core::array::from_fn(|i| body[80 + i * 3..83 + i * 3].try_into().unwrap()),
                    has_mark: m.arg & 5 == 4,
                    count: 1,
                    posted: now,
                    kind: m.arg & (NOTICE_LIVE | NOTICE_AGENT | NOTICE_OFFER | NOTICE_END | NOTICE_PLAYBACK),
                };
                if note.kind == 0 {
                    self.push(note, now);
                } else if !note.installed || matches!(note.kind, NOTICE_LIVE | NOTICE_PLAYBACK | NOTICE_END) {
                    self.update_live(note, now);
                } else {
                    return Message::error(INVALID);
                }
                return Message::result(0);
            }
        }
        self.staged = None;
        Message::error(INVALID)
    }

    fn show(&mut self, note: Note, now: u64) {
        self.confirmation = 0;
        self.layout = Layout::new(&note);
        self.active = Some(note);
        self.motion = Motion::enter(now, self.layout.compact());
        self.motion.expanded = note.kind == NOTICE_OFFER;
        self.clock = now;
        self.remaining = if self.motion.expanded { READING } else { TIMEOUT };
    }

    fn update_live(&mut self, note: Note, now: u64) {
        let same = self.live.is_some_and(|l| l.pid == note.pid);
        if note.kind == NOTICE_END {
            if same { self.end_live(); }
            return;
        }
        // Voice and builds displace playback. A choice outranks both.
        if !same && self.live.is_some_and(|l| l.kind == NOTICE_OFFER ||
            (l.kind == NOTICE_AGENT && note.kind != NOTICE_OFFER)) { return; }
        let continuing = self.live.is_some_and(|l|
            l.pid == note.pid && l.route == note.route && l.kind == note.kind);
        self.live = Some(note);
        if !continuing { self.hidden = false; }
        if self.hidden { return; }
        let Some(current) = self.active else { return self.show(note, now) };
        if same && current.kind == NOTICE_OFFER && note.kind == NOTICE_AGENT && !self.motion.captured()
            && !self.motion.leaving {
            // Retain the exact expanded geometry while it closes. The
            // controls are inert from the moment the choice goes away.
            self.layout.fold(&note);
            self.active = Some(note);
            self.motion.fold(now);
            self.confirmation = 0;
            self.remaining = TIMEOUT;
            return;
        }
        if self.motion.leaving { return; }
        if current.kind == 0 {
            if note.kind == NOTICE_OFFER && !self.motion.captured() { self.motion.leave(); }
        } else if same && current.kind == NOTICE_AGENT && !self.motion.captured() && !self.motion.expanded {
            if continuing && current.text == note.text { return; }
            // Morph directly from the last drawn job to the decision.
            let mut next = Layout::new(&note);
            next.from_job(&self.layout, now);
            self.layout = next;
            self.active = Some(note);
            if note.kind == NOTICE_OFFER {
                self.motion.expanded = true;
                self.remaining = READING;
            }
        } else if !continuing {
            // An old offer can never be confirmed by lifting on a newer one.
            self.motion.retire();
        } else if current.text != note.text && !self.motion.captured() {
            self.layout = Layout::new(&note);
            self.active = Some(note);
        }
    }

    fn end_live(&mut self) {
        self.live = None;
        self.hidden = false;
        if self.active.is_some_and(|n| n.kind != 0) { self.motion.retire(); }
    }

    fn push(&mut self, mut note: Note, now: u64) {
        let Some(front) = self.active else { return self.show(note, now) };
        // Retries are idempotent even while the original is being read.
        if core::iter::once(&front).chain(self.waiting.iter().flatten())
            .any(|n| n.pid == note.pid && n.route == note.route && n.text == note.text) {
            return;
        }
        // Never retarget a press or change the contents someone is reading.
        if front.kind != 0 && front.kind != NOTICE_OFFER && !self.motion.captured() && !self.motion.expanded {
            self.motion.leave();
        }
        if front.kind == 0 && front.pid == note.pid
            && !self.motion.captured()
            && !self.motion.expanded
            && !self.motion.leaving
            && !self.waiting.iter().flatten().any(|n| n.pid == note.pid)
        {
            note.count = front.count.saturating_add(1);
            self.layout = Layout::new(&note);
            self.active = Some(note);
            return;
        }
        for entry in &mut self.waiting {
            if let Some(other) = entry {
                if other.pid != note.pid {
                    continue;
                }
                note.count = other.count.saturating_add(1);
            }
            *entry = Some(note);
            return;
        }
        // Preserve the oldest waiting groups. The full history has its own
        // eight-entry bound in sysui::Notes.
        *self.waiting.last_mut().unwrap() = Some(note);
    }

    // The person followed a different route to the sender. Retire its
    // surface and any queued group. Keep ownership through the final lift.
    pub fn foreground(&mut self, pid: u32) {
        if pid == 0 { return; }
        if self.live.is_some_and(|n| n.pid == pid && n.kind != NOTICE_OFFER) { self.end_live(); }
        if self.active.is_some_and(|n| n.pid == pid && n.kind == 0) {
            self.motion.retire();
        }
        if let Some(i) = self.waiting.iter().position(|e| e.is_some_and(|n| n.pid == pid)) {
            self.waiting[i..].rotate_left(1);
            *self.waiting.last_mut().unwrap() = None;
        }
    }

    pub fn active(&self) -> bool {
        self.active.is_some()
    }
    // A stationary live activity can stay for minutes. Wake for expiry
    // or the next input/update, without polling at animation frequency.
    pub fn wake_ms(&self, now: u64, frame_ms: u32) -> u32 {
        if self.confirmation != 0 || (self.layout.working() && !self.reduced) { return frame_ms; }
        if self.active.is_none() || !self.motion.settled() || self.printed != self.frame {
            return frame_ms;
        }
        let deadline = if self.motion.expanded || self.active.is_some_and(|n| n.kind == 0) {
            self.clock.saturating_add(self.remaining)
        } else { u64::MAX };
        let lease = self.live.map_or(u64::MAX, |n| n.posted.saturating_add(6_000_000_000));
        deadline.min(lease).saturating_sub(now).div_ceil(1_000_000).clamp(1, 6000) as u32
    }
    pub fn bounds(&self) -> Rect {
        self.frame.rect.bound(&self.printed.rect)
    }

    fn act(&mut self, a: Action) {
        match a {
            Action::Expand => {
                self.remaining = READING;
                self.feedback = EV_NOTICE_HOLD;
            }
            Action::Collapse => {
                self.remaining = TIMEOUT;
                self.feedback = EV_NOTICE_HOLD;
            }
            Action::Primary | Action::Open | Action::Dismiss => {
                if a != Action::Dismiss {
                    self.open = self.active.map(|n| (n.pid, n.route));
                }
                if let Some(n) = self.active {
                    if n.kind != 0 { self.hidden = true; }
                }
                self.feedback = EV_NOTICE_COMMIT;
                if a == Action::Primary {
                    self.feedback |= match self.active.map(|n| n.kind) {
                        Some(NOTICE_OFFER) => EV_NOTICE_INSTALL,
                        Some(NOTICE_PLAYBACK) => EV_NOTICE_PAUSE,
                        _ => 0,
                    };
                }
                if self.feedback & EV_NOTICE_INSTALL != 0 {
                    self.confirmation = self.clock + 320_000_000;
                } else {
                    self.motion.leave();
                }
            }
            Action::None => {}
        }
    }

    pub fn events(&self) -> u32 {
        self.feedback | if self.open.is_some() { EV_NOTICE_OPEN } else { 0 }
    }

    pub fn reply(&mut self, r: &mut Message) {
        r.arg |= self.events();
        self.feedback = 0;
        if let Some((pid, route)) = self.open.take() {
            r.data[16..20].copy_from_slice(&pid.to_le_bytes());
            r.tail = route;
        }
    }

    fn account(&mut self, now: u64) {
        if !self.motion.captured() && (self.motion.expanded || self.active.is_some_and(|n| n.kind == 0)) {
            self.remaining = self.remaining.saturating_sub(now.saturating_sub(self.clock));
        }
        self.clock = now;
    }

    pub fn touch(&mut self, fresh: bool, x: i32, y: i32, down: bool, now: u64) -> bool {
        let hit = self.printed.hit(x, y);
        if fresh && self.printed.rect.contains(x, y) {
            if self.confirmation != 0 || self.layout.folding { return true; }
            self.account(now);
            if self.active() && self.open.is_none() && !self.printed.rect.is_empty() {
                if self.remaining == 0 {
                    self.remaining = TIMEOUT;
                }
                self.motion.down(hit, x, y, now);
            }
            return true;
        }
        if !self.motion.captured() {
            return false;
        }
        self.account(now);
        let action = self.motion.touch(x, y, down, hit, now);
        self.act(action);
        true
    }

    pub fn advance(&mut self, now: u64, reduce: bool) -> bool {
        if self.live.is_some_and(|n| now.saturating_sub(n.posted) >= 6_000_000_000) {
            self.end_live();
        }
        if self.confirmation != 0 && now >= self.confirmation {
            self.confirmation = 0;
            self.motion.leave();
        }
        if self.active() {
            self.account(now);
            if self.remaining == 0 && !self.motion.captured() {
                if self.active.is_some_and(|n| n.kind != 0) {
                    self.motion.expanded = false;
                    self.remaining = TIMEOUT;
                } else { self.motion.leave(); }
            }
            if !self.motion.captured() && !self.motion.expanded && self.waiting[0].is_some()
                && self.active.is_some_and(|n| matches!(n.kind, NOTICE_LIVE | NOTICE_PLAYBACK | NOTICE_AGENT)) {
                self.motion.leave();
            }
            let h = self.layout.compact() + self.motion.extra() + 8;
            let a = self.motion.advance(now, h, self.layout.extra(), reduce);
            self.act(a);
            if self.layout.folding && self.motion.settled() {
                if let Some(note) = self.active { self.layout = Layout::new(&note); }
            }
            if self.motion.gone(h) {
                self.active = None;
                if let Some(offer) = self.live.filter(|n| !self.hidden && n.kind == NOTICE_OFFER) {
                    self.show(offer, now);
                }
                while self.active.is_none() {
                    let Some(next) = self.waiting[0].take() else { break };
                    self.waiting.rotate_left(1);
                    // After a long read, old events belong in history.
                    if now.saturating_sub(next.posted) > READING { continue; }
                    self.show(next, now);
                    self.motion.advance(now, self.layout.compact(), self.layout.extra(), reduce);
                    break;
                }
            }
        }
        if self.active.is_none() && !self.hidden {
            if let Some(live) = self.live { self.show(live, now); }
        }
        self.reduced = reduce;
        let frame = if self.active() {
            Frame::new(self.layout, &self.motion, now, reduce)
        } else {
            Frame::default()
        };
        let changed = self.frame != frame;
        self.frame = frame;
        changed
    }
}
