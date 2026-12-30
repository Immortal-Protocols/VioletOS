//! Applications' windows on their way: which one opens, which close under it, when each frame of
//! that is drawn, and the application's own frames before and after. (app_motion.rs has how a window
//! moves, motion_draw.rs how it is drawn, stage.rs what of the two makes a frame; this joins them to
//! the screen, the touches and the applications.)
//!
//! - **One movement, and the closings under it.** Another application opened while one still goes
//!   home does not end that: it goes on into its sign underneath. One opened again on its way home
//!   turns back from where it is.
//! - **Every frame is for one refresh of the panel** (`frame_at`) and shows where the windows are
//!   then, however late the loop came to it. One that cannot be done in time is read for the next.
//! - **Started, then moved.** An application that does not run yet is started first (18 to 57 ms on
//!   the Moto G Play, in which the runtime does nothing else) and its movement begins after that:
//!   the sign stands pressed that much longer, and the movement has no stop in it.
//! - **Made ready while the finger still rests.** An opening's second frame shows Home out of focus
//!   and its third the page: both are read from small copies, and reading a whole picture takes most
//!   of a frame. They are made a slice at a time from when a finger comes to rest on a sign, comes
//!   down at the foot of an application, or an opening is over, and kept until what they show
//!   changes.
//! - **The hand-over is not seen.** The last frame drawn is the application's own but for hundredths
//!   of a pixel; its own frames then go on from there. Home, on the way back, is already on the
//!   glass all round: only the sign's place is given to it.
//! - **Back to where it came from** (places.rs). Into a sign and up into the top edge it goes by itself, here, Violet as any
//!   other; to the right side Display takes her, as the liquid she came out of (device.rs `lip_begin`). What came out of a place on
//!   another application's page goes back in there, with that page round it, which is in front again from when it was let go (`put_on`).
use super::super::app_motion::{pace, Edge, Motion, Tile, EDGE, H, MARGIN};
use super::super::motion_draw::{halve, Focus, Frame, Rect, BESIDE, HH, HW};
use super::super::places::{Asks, Comes, Place, Spot, Under, Way, VIOLET};
use super::super::stage::{Drawn, Page, Parts, Stage, Whole};
use super::super::{scanout, sysui, trusted_ui};
use super::*;

/// Pictures are made small ahead while no frame of a movement is due sooner than this (ns).
const ROOM: u64 = 4_000_000;
/// The first frame of a movement takes about so long to draw.
const FIRST: u64 = 8_000_000;
/// A finger on Home rests this long before anything is made ready for it (one that pulls or throws
/// Home has moved by then), and has moved when it is this far from where it came down (device px).
const RESTS: u64 = 25_000_000;
const MOVED: i32 = 12;
/// Said to Home with its FOCUS_GAINED: a window is still on its way home over it (a finger comes
/// first then, and what changed while it was behind is read later); and once that is there.
const FLIES: u16 = 1;
const LANDED: u16 = 2;
/// How long after an opening Home, which drew its sign whole again meanwhile, is made small for the
/// way back (ns).
const AFTER: u64 = 400_000_000;
/// What an application has drawn anew this long before its window moves it is drawing again, perhaps just now (ns).
const LATELY: u64 = 2_000_000_000;

/// A surface's frame on show, as motion_draw reads frames.
pub(super) struct Shown<'a>(pub(super) &'a Surface);
impl Frame for Shown<'_> {
    fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
        let s = self.0;
        s.copy_span(s.shown as usize * BUFFER_BYTES + y * STRIDE + x0 * 4, out.as_mut_ptr() as usize, out.len() * 4);
    }
}

/// What the glass shows (scanout.rs `plain`), read the same way.
struct Glass(usize);
impl Frame for Glass {
    fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
        sys::copy_words(out.as_mut_ptr() as *mut u8, (self.0 + y * STRIDE + x0 * 4) as *const u8, out.len() * 4);
    }
}

/// The openings and closings under way, beside the window itself (`Shell::motion`).
#[derive(Default)]
pub struct Moving {
    pub stage: Stage,
    /// To be made ready from then on: what is behind, and the page of this application.
    ahead: Option<(u64, Option<u32>)>,
    /// What is made ready then has not been begun: what changed since is made anew.
    anew: bool,
    meter: MotionMeter,
    /// What is drawn anew while a window moves, as it was handed over; and what was, by whom and when, while none does.
    pub parts: Parts,
    lately: Vec<(u32, Rect, u64)>,
    /// Whose card was looked for last (`launch_cover`).
    #[cfg(fogona_vulkan)]
    covered: u32,
}

/// How the last open or close went, for the log (`tools/moto.py meter`): when it began, how
/// many frames, the time drawing them, the gaps between them, the wait for a cold app.
#[derive(Default, Clone, Copy)]
struct MotionMeter {
    began: u64,
    frames: u32,
    draw_ns: u64,
    draw_max: u64,
    /// The last frame's drawing: the next will take about as long.
    draw_last: u64,
    last: u64,
    gap_max: u64,
    over: u32,
    waited: u64,
    /// While the movement waits for a cold app's first frame: since when.
    wait_from: u64,
    first: u64,
    /// Where the longest gap ended (a frame's number) and where the finger let go of a
    /// closing (0: it did not): a stall before the release is the finger's (the cable's
    /// moves), at or after it the hand-over to Home's.
    gap_at: u32,
    released: u32,
    /// The time the hand-over to Home took (its focus and the closing app's loss of it).
    handed: u64,
    /// When the finger let go of a closing, and the time before it when nothing was due to be
    /// drawn (the finger held still, the movement at rest under it): that wait is the finger's,
    /// not a slow frame, so the gap across the release is counted from the release.
    release_at: u64,
    still: u64,
}

impl MotionMeter {
    /// Whether the app in front has drawn yet (the movement goes on while it has not).
    fn app_drawn(&mut self, drawn: bool, now: u64) {
        if !drawn && self.wait_from == 0 {
            self.wait_from = now;
        } else if drawn && self.wait_from != 0 {
            self.waited += now.saturating_sub(self.wait_from);
            self.wait_from = 0;
        }
    }
    /// Nothing is to be drawn at `at`: the window stands (under a finger that rests, or whole and
    /// waiting for its application's first frame). That is no gap between two frames.
    fn rests(&mut self, at: u64) {
        if self.frames != 0 && at > self.last {
            self.still += at - self.last;
            self.last = at;
        }
    }
    fn frame(&mut self, at: u64, drew: u64) {
        if self.frames == 0 {
            self.first = at.saturating_sub(self.began);
        } else {
            let from = if self.release_at > self.last {
                self.still += self.release_at - self.last;
                self.release_at
            } else {
                self.last
            };
            let gap = at.saturating_sub(from);
            if gap > self.gap_max {
                self.gap_at = self.frames;
            }
            self.gap_max = self.gap_max.max(gap);
            if gap > 20_000_000 {
                self.over += 1;
            }
        }
        self.last = at;
        self.frames += 1;
        self.draw_ns += drew;
        self.draw_max = self.draw_max.max(drew);
        self.draw_last = drew;
    }
    /// `what` came to its end, a closing in `into`.
    fn report(&self, what: &str, into: &str) {
        if self.frames == 0 {
            return;
        }
        // (one that went away before it had drawn waited to the end)
        let waited = self.waited + if self.wait_from != 0 { self.last.saturating_sub(self.wait_from) } else { 0 };
        let span = self.last.saturating_sub(self.began);
        let gaps = self.frames.saturating_sub(1).max(1) as u64;
        crate::log!(
            "{what}: movement {} frames in {} ms, first after {} ms (waited for the app {} ms), gap avg {} max {} ms, over 20 ms {}, draw avg {} max {} ms",
            self.frames,
            span / 1_000_000,
            self.first / 1_000_000,
            waited / 1_000_000,
            Tenths::ms((self.last.saturating_sub(self.began).saturating_sub(self.first).saturating_sub(self.still)) / gaps),
            Tenths::ms(self.gap_max),
            self.over,
            Tenths::ms(self.draw_ns / self.frames.max(1) as u64),
            Tenths::ms(self.draw_max),
        );
        crate::log!(
            "{what}: longest gap at frame {}, let go at {}, hand-over {} ms{}",
            self.gap_at,
            self.released,
            Tenths::ms(self.handed),
            into,
        );
    }
}

/// How a movement of Display's own went, a question, the lock or the pad, as it says so itself (protocol.rs `SYNC_MOVED`).
pub fn of_display(d: &[u8]) {
    let word = |i: usize| d[i] as u64 | (d[i + 1] as u64) << 8;
    crate::log!("display: movement {} frames in {} ms, gap avg {} max {} ms, over 20 ms {}, draw avg {} max {} ms", d[0], word(2), Tenths(word(4)), Tenths(word(6)), d[1], Tenths(word(8)), Tenths(word(10)));
}

/// A count of tenths written as "16.7", with integers alone: printing a float links core's
/// float formatting (12 KiB) into the Open Runtime, whose catalog has a fixed window on the
/// handset (image/packages/package_format.py HANDSET_LIMIT). The movement lines read as before
/// (tools/moto.py meter and smooth parse them).
struct Tenths(u64);

impl Tenths {
    /// Nanoseconds as milliseconds, rounded to a tenth.
    fn ms(ns: u64) -> Tenths {
        Tenths((ns + 50_000) / 100_000)
    }
}

impl core::fmt::Display for Tenths {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{}.{}", self.0 / 10, self.0 % 10)
    }
}

fn drawn(apps: &[Option<super::super::App>], pid: u32) -> Option<&Surface> {
    apps.iter().flatten().find(|a| a.pid == pid).and_then(|a| a.surface.as_ref()).filter(|s| s.has_frame)
}

/// Where Violet is told what she is opened for (apps/open/agent/src/told.rs), and where words for her lie until she has them.
const ASKS: &str = "ui.agent";
const LEFT_FOR_HER: [&str; 2] = ["/tmp/.faceplate-ask", "/tmp/.faceplate-send"];

/// Violet has a movement of her own out of there. (From anywhere else she comes in on Display's liquid, or is there at once.)
fn has_a_way(from: &Place) -> bool {
    matches!(from, Place::Sign(_) | Place::Top | Place::Page { .. })
}

impl Runtime {
    /// Application `pid`'s surface, once it has drawn.
    fn drawn(&self, pid: u32) -> Option<&Surface> {
        drawn(&self.apps, pid)
    }

    /// The application (its process) whose page another one came out of, as long as it runs and that page is there: its slot.
    pub(super) fn on_page(&self, pid: u32) -> Option<usize> {
        self.drawn(pid)?;
        self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == pid))
    }

    /// The last whole frame of the application in slot `n`, half its size, goes into the file `to`, as the glass has its pixels. False: it has
    /// drawn none (or on the graphics chip alone), or there is no room.
    #[inline(never)]
    pub(super) fn picture_into(&mut self, n: usize, to: &str) -> bool {
        let Some(app) = self.apps[n].as_ref() else { return false };
        let Some(page) = app.surface.as_ref().filter(|s| s.has_frame) else { return false };
        // (one piece of memory, which becomes the file: never a failed allocation that takes the runtime down)
        let mut file: Vec<u8> = Vec::new();
        if file.try_reserve_exact(4 * HW * HH).is_err() {
            return false;
        }
        file.resize(4 * HW * HH, 0);
        // SAFETY: any four bytes are a pixel. (What is this large begins on a pixel's bounds.)
        let (before, px, _) = unsafe { file.align_to_mut::<u32>() };
        if !before.is_empty() || px.len() != HW * HH {
            return false;
        }
        match self.shell.moving.stage.small(app.pid, page.presents) {
            // (its window has just moved: it is there)
            Some(small) => px.copy_from_slice(small),
            None => halve(&Shown(page), px, 0..HH),
        }
        match self.fs.writable(to, true, true, 0) {
            Some(f) => *f = file,
            None => return false,
        }
        true
    }

    /// Home's surface, once it has drawn.
    pub(super) fn home_surface(&self) -> Option<&Surface> {
        self.home.and_then(|i| self.apps[i].as_ref()).and_then(|a| a.surface.as_ref()).filter(|s| s.has_frame)
    }

    /// What the page of the application `path` stands on: what it stands on now, or stood on when it
    /// last went, or the ground of the look.
    fn page_paper(&mut self, path: &str) -> u32 {
        let now = (0..MAX_APPS).find(|&n| self.started_from(n, path)).and_then(|n| self.page_ground(n));
        let known = now.or_else(|| self.known_ground(path));
        known.or_else(|| self.active_ground()).unwrap_or(LAUNCH_GROUND)
    }

    /// What the page of application `i` stands on is kept with the look it is seen in, for the window
    /// it opens in the next time (one that is drawn for the light alone opened black in the dark and
    /// turned white).
    pub(super) fn note_ground(&mut self, i: usize) {
        let (Some(ground), look) = (self.page_ground(i), self.active_ground()) else { return };
        let Some(path) = self.apps[i].as_ref().map(|a| a.path.clone()) else { return };
        if self.shell.grounds.len() < 64 || self.shell.grounds.contains_key(&path) {
            self.shell.grounds.insert(path, (ground, look));
        }
    }

    /// The ground kept for the application `path`, if the look is still the one it was seen in. (Violet's is black in every
    /// look, before one has seen it too.)
    pub(super) fn known_ground(&mut self, path: &str) -> Option<u32> {
        let look = self.active_ground();
        let kept = self.shell.grounds.get(path).filter(|(_, seen_in)| *seen_in == look).map(|(ground, _)| *ground);
        kept.or((path == VIOLET).then_some(0xff00_0000))
    }

    /// The window of the application in front (slot `i`), at rest on the glass, with where it goes: its sign on
    /// Home, or the top edge.
    fn window_of(&mut self, i: usize, owner: u32, now: u64) -> Motion {
        self.parts_of(i, owner, now);
        let way = self.way_of(i, owner);
        let tile = match way {
            Way::Sign(tile) => Some(tile),
            Way::Page { at, .. } => Some(at.tile),
            _ => None,
        };
        let mut m = if way == Way::Up { Motion::upward(owner, now) } else { Motion::opened(owner, tile.unwrap_or(Tile::fallback()), now) };
        m.at_home = tile.is_some();
        m.ground = self.home_ground();
        m.corner = self.home_corner();
        m.paper = self.page_ground(i).unwrap_or(m.paper);
        if let Way::Page { of, at } = way {
            self.put_on(&mut m, of, &at);
        }
        m
    }

    /// The place `spot` on the page of the application `of` is the window's: with what stands round it there, and what that page is beside it.
    fn put_on(&self, m: &mut Motion, of: u32, spot: &Spot) {
        let page = self.drawn(of);
        let at = |x: i32, y: i32| {
            let mut px = [0u32; 1];
            let page = page.filter(|_| (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y))?;
            Shown(page).read(y as usize, x as usize, &mut px);
            Some(px[0] | 0xff00_0000)
        };
        let (t, by) = (spot.tile, spot.edge + 1);
        // (as the page is beside it; one that has all of the glass's width is as it is over it or under it)
        let ([x0, x1], [y0, y1]) = ([t.x - by, t.x + t.w - 1 + by], [t.y - by, t.y + t.h - 1 + by]);
        let beside = [x0 - 1, x1 + 1].iter().any(|x| (0..WIDTH as i32).contains(x)).then_some(BESIDE);
        let ground = beside.or_else(|| at(t.x + t.w / 2, y0)).or_else(|| at(t.x + t.w / 2, y1));
        let body = at(t.x - 1 - spot.edge / 2, (t.y + t.h / 2).clamp(0, HEIGHT as i32 - 1));
        m.put_on(of, spot.corner, spot.edge, ground, body.unwrap_or(0xff00_0000));
    }

    // Own the contact until release, including when the user catches an opening or returning app.
    pub(super) fn home_contact(&mut self, i: usize, x: i32, y: i32, down: bool, now: u64) -> bool {
        if !self.focused || trusted_ui::covers() { return false; }
        if self.home == Some(i) {
            return self.taken_contact(i, x, y, down, now);
        }
        let Some(app) = self.apps[i].as_ref() else { return false };
        let owner = app.pid;
        // (one that came out of this page is still on its way back onto it)
        if self.shell.motion.is_some_and(|m| m.onto && m.home && m.under == Some(owner)) && self.taken_contact(i, x, y, down, now) {
            return true;
        }
        if self.shell.under.is_some() {
            // (a finger of hers while the edge's black still runs down: her page is there from now on)
            self.comes(Comes::Now);
        }
        // the agent's screen held from the bottom edge: the finger draws its outline in until
        // it lets go
        if let Some(hold) = self.shell.lip.filter(|h| h.owner == owner) {
            if !(down && !self.shell.held) {
                self.lip_contact(i, hold, x, y, down, now);
                return true;
            }
            // a finger come down while the hold thought one was still on the glass (its lift
            // never reached the shell): the old hold is over, and this is a contact of its own
            self.lip_cancel();
        }
        // A finger down in the strip (or the margin above it, where only a flick whose first
        // move carries back into the strip becomes the gesture): undecided until it moves, the
        // same for every app, the agent too (app_motion `touch`).
        if down && !self.shell.held && y >= H - EDGE - MARGIN {
            if !self.shell.motion.is_some_and(|m| m.owner == owner) {
                self.shell.motion = Some(self.window_of(i, owner, now));
            }
            let m = self.shell.motion.as_mut().unwrap();
            m.grab(x, y, now);
            let up = m.is_curtain();
            self.shell.held = true;
            self.shell.last_xy = (x, y);
            if up {
                // (its page is never small: only what is behind it is)
                self.make_ready(now, None);
            } else if !self.goes_aside(i, owner) {
                self.make_ready(now, Some(owner));
            }
            return true;
        }
        let Some(m) = self.shell.motion.as_mut().filter(|m| m.owner == owner && m.has_contact()) else { return false };
        let edge = m.touch(x, y, down, now);
        let decided = m.decided;
        let lip = m.lip();
        let idle = m.shows_app() && !m.has_contact();
        match edge {
            Edge::Kept => {}
            // The agent's own screen is left from the bottom edge as any application is, but where it came
            // from the right side it runs back into the liquid (Faceplate rounds 34 and 35), and it follows the finger
            // there (os/agent.js `lip`): once the drag is the Home gesture the screen IS the
            // liquid's outline at the finger's p, drawn by Display, while the agent stays in
            // front; let go, it closes from there or goes back (`lip_contact`). One movement:
            // no app shrinks under it. Where Display draws no liquid it goes to Home at once
            // and Display's closing is that movement; the rest of the contact is no one's.
            Edge::Began if self.goes_aside(i, owner) => {
                self.shell.motion = None;
                self.shell.last_xy = (x, y);
                self.shell.held = true;
                if lip.is_some_and(|lip| self.lip_begin(i, owner, lip)) {
                    return true;
                }
                self.shell.swallow = true;
                self.hand_to_home();
                return true;
            }
            Edge::Began => {}
            // A contact in the edge strip that did not become the Home gesture is the app's: a
            // tap there (space, 123, the action key in the keyboard's bottom padding) or a drag
            // that went sideways or down. It reaches the app as it happened, from its start.
            Edge::Hand { origin: (ox, oy) } => {
                if idle {
                    self.shell.motion = None;
                }
                // a lift is where the finger last was (the controller's release need not carry a
                // place: QEMU's is 0, 0), as touch_at's own lifts are
                let (x, y) = if down { (x, y) } else { self.shell.last_xy };
                self.shell.held = down;
                self.shell.last_xy = (x, y);
                let t = now / 1000;
                self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_DOWN, code: 0, x: ox, y: oy, value: 0 });
                self.event(i, InputEvent { timestamp_us: t, kind: if down { EVENT_TOUCH_MOVE } else { EVENT_TOUCH_UP }, code: 0, x, y, value: 0 });
                return true;
            }
            Edge::Let { home } | Edge::Jumped { home } => {
                // (last_xy stays where the finger was last seen: a lift need not carry a place, and
                // another finger's press sets its own below)
                self.shell.held = false;
                // (a key in the strip whose finger rolled a little: it is pressed all the same)
                if let Some((x, y)) = decided.and_then(|d| d.tap) {
                    let t = now / 1000;
                    self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_DOWN, code: 0, x, y, value: 0 });
                    self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_UP, code: 0, x, y, value: 0 });
                }
                let meter = &mut self.shell.moving.meter;
                (meter.released, meter.release_at) = (meter.frames, now);
                if home {
                    // Committed to Home: from now on every touch is Home's, while the closing
                    // movement goes on drawing (os/shell.js close(): `current` is cleared at once).
                    let t0 = sys::now_ns();
                    self.hand_to_home();
                    self.shell.moving.meter.handed = sys::now_ns().saturating_sub(t0);
                }
                if let Edge::Jumped { .. } = edge {
                    // another finger: a contact of its own, routed as a new press
                    self.touch_at(x, y, true, now);
                }
                return true;
            }
        }
        self.shell.held = down;
        self.shell.last_xy = (x, y);
        true
    }

    /// Application `i` goes to the right side when it is left, and Display takes it there.
    fn goes_aside(&mut self, i: usize, owner: u32) -> bool {
        cfg!(band_over_app) && self.way_of(i, owner) == Way::Side
    }

    /// Application `i` is Violet, and it is not the right side that she goes back to.
    pub(in super::super) fn goes_by_itself(&mut self, i: usize) -> bool {
        let owner = self.apps[i].as_ref().map_or(0, |a| a.pid);
        self.started_from(i, VIOLET) && self.way_of(i, owner) != Way::Side
    }

    /// A finger while Home (slot `h`), or the page a window goes back onto, is in front. One that comes down on a window still on its way
    /// home, or on the sign it goes to, takes it, from where it is and at once (it waited for Home,
    /// which reads what changed when it comes back: 330 to 400 ms, by then the window had landed). Let
    /// go where it came down, or downward, its application opens again; upward it goes home. Any other
    /// finger is Home's.
    fn taken_contact(&mut self, h: usize, x: i32, y: i32, down: bool, now: u64) -> bool {
        let Some(m) = self.shell.motion.as_mut() else { return false };
        if !m.has_contact() {
            if !(down && !self.shell.held && m.take(x, y, now)) {
                return false;
            }
            self.shell.held = true;
            self.shell.last_xy = (x, y);
            return true;
        }
        let owner = m.owner;
        let edge = m.touch(x, y, down, now);
        let (Edge::Let { home } | Edge::Jumped { home }) = edge else {
            self.shell.held = down;
            self.shell.last_xy = (x, y);
            return true;
        };
        self.shell.held = false;
        let meter = &mut self.shell.moving.meter;
        (meter.released, meter.release_at) = (meter.frames, now);
        if let Some(n) = (0..MAX_APPS).find(|&n| !home && self.apps[n].as_ref().is_some_and(|a| a.pid == owner)) {
            self.front(Some(n), true);
            self.shield_fronted(self.home.unwrap_or(h), n);
            self.lifecycle(n, LIFECYCLE_FOCUS_GAINED);
        }
        if let Edge::Jumped { .. } = edge {
            self.touch_at(x, y, true, now);
        }
        true
    }

    /// Make Home the app in front without ending the movement in progress: the app that is
    /// closing loses focus, Home gains it and takes every touch, and motion_tick keeps
    /// drawing the closing app's last frame over Home's live one until it lands.
    pub(super) fn hand_to_home(&mut self) {
        // (it goes back onto the page it came out of: that is in front again, and round it as it was)
        if let Some(n) = self.shell.motion.filter(|m| m.onto).and_then(|m| self.on_page(m.under?)) {
            self.front(Some(n), true);
            self.home_has(n, FLIES, None);
            return;
        }
        let Some(h) = self.home.filter(|&h| self.apps[h].is_some()) else { return };
        if self.foreground == Some(h) {
            return;
        }
        // (it goes into Home: Home is drawn round it from now on, not the app that opened it)
        if let Some(m) = self.shell.motion.as_mut() {
            (m.under, m.onto) = (None, false);
        }
        self.front(Some(h), true);
        self.home_has(h, FLIES, None);
        if self.shell.motion.is_none() {
            // (Display takes it from here: nothing of ours will say that it is there)
            self.shell.places.home();
        }
    }

    /// Home (slot `h`), or the page a window goes back onto, is in front again; `code`: `FLIES` or `LANDED` (abi.rs FOCUS_GAINED), and what the window
    /// went into: the middle of its sign (nothing: 0, 0).
    fn home_has(&mut self, h: usize, code: u16, into: Option<Tile>) {
        let (x, y) = into.map_or((0, 0), |t| (t.x + t.w / 2, t.y + t.h / 2));
        self.event(h, InputEvent { timestamp_us: sys::now_ns() / 1000, kind: EVENT_LIFECYCLE, code, x, y, value: LIFECYCLE_FOCUS_GAINED });
    }

    /// Send the app in front home without a finger, as the band held for a second and `home` do: out
    /// of the glass to where it came from, from rest; one still opening turns back from where it is, at its
    /// speed. False when there is nothing to move (Home in front, no Home, the agent's screen that goes to the right side, where
    /// Display takes it): the caller goes home at once.
    #[inline(never)]
    pub fn close_to_home(&mut self) -> bool {
        let Some(i) = self.foreground else { return false };
        if self.home == Some(i) || !self.focused || trusted_ui::covers() || self.home_surface().is_none() || self.shell.under.is_some() {
            return false;
        }
        let Some(owner) = self.apps[i].as_ref().map(|a| a.pid) else { return false };
        if self.way_of(i, owner) == Way::Side {
            return false;
        }
        let now = sys::now_ns();
        // (a finger holding the window: the rest of its contact is no one's, not Home's)
        if self.shell.held && self.shell.motion.is_some_and(|m| m.owner == owner && m.has_contact()) {
            self.shell.held = false;
            self.shell.swallow = true;
        }
        let mut m = match self.shell.motion.filter(|m| m.owner == owner) {
            Some(m) => m,
            None => self.window_of(i, owner, now),
        };
        m.retarget(true, false, now);
        self.shell.motion = Some(m);
        self.shell.moving.meter = MotionMeter::default();
        self.hand_to_home();
        true
    }

    pub fn clear_motion_retry(&mut self) {
        if let Some(m) = self.shell.motion.as_mut() {
            m.clear_retry();
        }
    }

    pub fn motion_deadline(&self, now: u64) -> Option<u64> {
        let motion = self.shell.motion.as_ref().and_then(|motion| motion.draw_deadline(now));
        // (the agent's page into the surface as its screen goes back over Home)
        let lip = self.shell.lip_back.map(|(_, due)| due);
        // (nothing is made ahead right before a frame: `motion_tick`)
        let ahead = self.shell.moving.ahead.map(|(from, _)| from).filter(|_| motion.is_none_or(|due| due > now + ROOM));
        let under = self.shell.under.map(|u| u.due().0);
        let replacement = self.shell.replacement.as_ref().map(|r| r.deadline());
        [motion, lip, ahead, under, replacement].into_iter().flatten().min()
    }

    /// An opening or closing is under way.
    pub fn shell_moving(&self) -> bool {
        self.shell.motion.is_some()
    }
    /// And no finger has it, nor does it wait for its application's first frame: it is over within half a second.
    pub fn window_flies(&self) -> bool {
        self.shell.motion.is_some_and(|m| !m.dragging() && !m.waiting_for_frame())
    }

    /// Current display beam frame counter (used to pace off-screen GPU presents on `Wait::Vsync`).
    pub fn beam_frame(&self) -> u64 {
        self.beam.frame
    }

    /// The app in front is shown as it is: no opening or closing moves it.
    pub fn app_shown(&self) -> bool {
        self.shell.motion.is_none_or(|m| m.shows_app()) && self.shell.lip.is_none() && self.shell.lip_back.is_none()
    }

    /// The application one sees: the one in front, or what the top edge's black still runs down over (`Under`).
    pub(super) fn seen(&self) -> Option<usize> {
        match self.shell.under {
            Some(u) => self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == u.over)),
            None => self.foreground,
        }
    }

    /// Whose own frames the glass shows. (None: a movement draws.)
    pub fn on_glass(&self) -> Option<usize> {
        self.seen().filter(|_| self.app_shown())
    }

    /// Whether a frame of app `i` presented now would land on screen as it is, with nothing laid over it: its next draw may then go
    /// straight into the back surface. Changes nothing.
    #[cfg(fogona_vulkan)]
    pub fn gpu_direct_ready(&self, i: usize) -> bool {
        self.focused && self.on_glass() == Some(i) && scanout::bare()
    }

    /// Application `i` has a frame of the GPU's (`/dev/violet/gpu`): whether the glass takes it now. One that draws only there never hands a
    /// frame to `/dev/violet/screen`, so nothing else says that the window it opens in has what it waits for: its first frame ends that.
    pub fn gpu_present_ready(&mut self, i: usize) -> bool {
        if !self.focused || self.seen() != Some(i) {
            return false;
        }
        let Some(a) = self.apps[i].as_mut() else { return false };
        a.gpu_has_frame = true;
        let pid = a.pid;
        if self.app_shown() {
            return true;
        }
        let waits = self.shell.lip.is_none() && self.shell.lip_back.is_none() && self.shell.motion.is_some_and(|m| m.owner == pid && m.waiting_for_frame());
        if waits {
            self.shell.motion = None;
            self.shell.motion_dirty = None;
            self.shell.moving.stage.rest();
            scanout::clear_drawn();
            core::mem::take(&mut self.shell.moving.meter).report("open", "");
        }
        waits
    }

    /// Application `i` draws with the GPU alone: there is no picture of it here, only what is on the glass.
    fn draws_only_there(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| a.gpu_has_frame && drawn(&self.apps, a.pid).is_none())
    }

    /// A frame of the top edge while Violet is under its black (places.rs `Under`).
    pub(super) fn under_frame(&mut self, down: bool, covers: bool) {
        if let Some(what) = self.shell.under.as_mut().map(|u| u.frame(down, covers)) {
            self.comes(what);
        }
    }

    /// Her page is put on the glass, all of it black or not; or she falls out of the edge.
    fn comes(&mut self, what: Comes) {
        if what == Comes::Waits {
            return;
        }
        let Some(u) = self.shell.under.take() else { return };
        let Some(n) = self.foreground else { return };
        scanout::page_is_the_agents(true);
        let Some((pid, path)) = self.apps[n].as_ref().map(|a| (a.pid, a.path.clone())) else { return };
        let from = match what {
            Comes::Falls => Some(Place::Top),
            Comes::Opens(from) => Some(from).filter(has_a_way),
            _ => None,
        };
        match from.filter(|_| self.home_surface().is_some()) {
            Some(from) => {
                let opener = self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == u.over));
                self.open_window(pid, &path, from, opener);
            }
            None => {
                self.shell.motion = None;
                self.refresh(n);
            }
        }
    }

    /// Something is asked of Violet that she has not taken yet: a word that says where she opens, or words that were left for her.
    fn asked_of_violet(&self) -> bool {
        let word = self.setting(ASKS).is_some_and(|w| !matches!(w.trim(), "" | "-"));
        word || LEFT_FOR_HER.iter().any(|path| self.fs.stat(path).is_some())
    }

    /// Application `i` handed over a frame: it may be the page Violet was asked for (places.rs `Under`).
    pub(super) fn violet_drew(&mut self, i: usize) {
        if let Some(u) = self.shell.under.filter(|_| self.foreground == Some(i)) {
            self.comes(u.drew(self.asked_of_violet()));
        }
    }

    /// Application `i` presented `r` of its frame: what the movements know of it is a little older
    /// now, or no longer true.
    pub(super) fn motion_presented(&mut self, i: usize, r: &PresentRect) {
        let Some(pid) = self.apps[i].as_ref().map(|a| a.pid) else { return };
        let on = |v: u32, most: usize| v.min(most as u32) as i32;
        let (x, y) = (on(r.x, WIDTH), on(r.y, HEIGHT));
        let part = Rect { x, y, w: on(r.x.saturating_add(r.width), WIDTH) - x, h: on(r.y.saturating_add(r.height), HEIGHT) - y };
        let home = self.home.and_then(|h| self.apps[h].as_ref()).map(|a| a.pid);
        let behind = self.shell.motion.as_ref().and_then(|m| m.under.filter(|&u| self.drawn(u).is_some()).or(home));
        self.shell.moving.stage.presented(pid, part, behind);
        // it draws straight into what a movement reads, or the top edge while something of that is there: that is kept as it is handed over
        // (stage.rs `Parts`; one that draws in two buffers in turn is never read as it draws)
        let under_top = self.shell.top.lies() && self.on_glass() == Some(i);
        let moves = under_top || self.shell.motion.is_some_and(|m| m.owner == pid) || behind == Some(pid) || self.shell.moving.stage.is_under(pid);
        let parts = &mut self.shell.moving.parts;
        match drawn(&self.apps, pid).filter(|s| moves && s.shown == r.buffer_index) {
            Some(s) => parts.handed(pid, part, &Shown(s)),
            None => parts.forget(pid),
        }
        // (and the page of the window that moves small, all of it: its application waits for the answer, and nobody draws in it now)
        if self.shell.motion.is_some_and(|m| m.owner == pid) {
            if let Some(s) = self.apps[i].as_ref().and_then(|a| a.surface.as_ref()).filter(|s| s.shown == r.buffer_index) {
                self.shell.moving.stage.handed(&Page { of: &Shown(s), owner: pid, frame: s.presents }, part);
            }
        }
        let lately = &mut self.shell.moving.lately;
        lately.retain(|l| (l.0, l.1) != (pid, part));
        if lately.len() >= 8 {
            lately.remove(0);
        }
        if lately.try_reserve(1).is_ok() {
            lately.push((pid, part, sys::now_ns()));
        }
    }

    /// Application `i` may be drawing just now: one of its threads runs, or waits in the middle of something (a page of memory, a file).
    pub(super) fn at_work(&self, i: usize) -> bool {
        let waits = |w: &Wait| !matches!(w, Wait::Page | Wait::File { .. } | Wait::Sync { .. } | Wait::Yield);
        self.apps[i].as_ref().is_some_and(|a| a.threads.iter().any(|t| t.alive && !t.wait.as_ref().is_some_and(waits)))
    }

    /// The window of application `i` will move, or the top edge comes over it, and it stands on the glass. What it draws anew all the time it
    /// may be drawing just now: the glass has the last of that that was whole.
    pub(super) fn parts_of(&mut self, i: usize, pid: u32, now: u64) {
        let Some(at) = scanout::plain().filter(|_| self.on_glass() == Some(i)) else { return };
        let Moving { parts, lately, .. } = &mut self.shell.moving;
        for (_, part, _) in lately.iter().filter(|l| l.0 == pid && now.saturating_sub(l.2) < LATELY) {
            parts.handed(pid, *part, &Glass(at));
        }
    }

    /// What a finger does on Home: come to rest on a sign, what a window needs that opens out of it
    /// is made ready.
    pub(super) fn motion_soon(&mut self, x: i32, y: i32, kind: u16, now: u64) {
        if self.shell.motion.is_some() {
            return;
        }
        if kind != EVENT_TOUCH_DOWN {
            // (it went on: no tap)
            let moved = self.shell.down_at.is_none_or(|(x0, y0, _)| (x - x0).abs().max((y - y0).abs()) > MOVED);
            if moved {
                self.shell.moving.ahead = None;
            }
            return;
        }
        // (where the signs stood when something last came in front of Home: scrolled since, another
        // one's page is made ready, or none)
        self.sync_home_tiles();
        let on = |t: &Tile| x >= t.x && y >= t.y && x < t.x + t.w && y < t.y + t.h;
        let path = self.shell.home_tiles.tiles.iter().find(|(_, t)| on(t)).map(|(path, _)| path.clone());
        let page = path.and_then(|path| (0..MAX_APPS).find(|&n| self.started_from(n, &path))).and_then(|n| self.apps[n].as_ref()).map(|a| a.pid);
        self.make_ready(now + RESTS, page);
    }

    /// What a movement needs is made ready from `from` on: Home small, and the page of the
    /// application `page`.
    fn make_ready(&mut self, from: u64, page: Option<u32>) {
        self.shell.moving.ahead = Some((from, page));
        self.shell.moving.anew = true;
    }

    /// The next slice of it.
    fn motion_ahead(&mut self, now: u64) {
        let Some((_, page)) = self.shell.moving.ahead.filter(|&(from, _)| now >= from) else { return };
        // (behind an application that came out of another one's page stands that page)
        let page_of = |pid: u32| if let Place::Page { of, .. } = self.shell.places.from(pid) { self.on_page(of).map(|_| of) } else { None };
        let front = self.foreground.and_then(|i| self.apps[i].as_ref()).and_then(|a| page_of(a.pid));
        let home = front.or_else(|| self.home.and_then(|h| self.apps[h].as_ref()).map(|a| a.pid)).unwrap_or(0);
        if core::mem::take(&mut self.shell.moving.anew) {
            self.shell.moving.stage.behind_anew(home);
        }
        // (not of one that is just being drawn)
        let page = page.filter(|pid| self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == *pid)).is_some_and(|i| !self.at_work(i)));
        let of = |pid: u32| drawn(&self.apps, pid).map(|s| (Shown(s), pid, s.presents));
        let Moving { stage, parts, ahead, .. } = &mut self.shell.moving;
        let (behind, page) = (of(home), page.and_then(of));
        let whole = [&behind, &page].map(|p| p.as_ref().map(|(page, owner, frame)| (Whole { page, owner: *owner, parts }, *frame)));
        let [behind, page] = [&whole[0], &whole[1]].map(|p| p.as_ref().map(|(of, frame)| Page { of, owner: of.owner, frame: *frame }));
        if !stage.ahead(behind.as_ref(), page.as_ref()) {
            *ahead = None;
        }
    }

    /// Bring `n` to the front for `i` (`open`; `asks`: how) with a movement: out of Home's own sign for it; out of the phone's top edge;
    /// or, without a place one has seen (from search, the agent, another app, a request), out of the middle of the
    /// glass over the app that opened it. False: no movement (the caller shows the app at once).
    /// (Never inlined, and the movements changed where they are: the `open` command's frame is the
    /// one that once ran off the stack.)
    #[inline(never)]
    pub(super) fn bring_moving(&mut self, i: usize, n: usize, asks: Asks) -> bool {
        let opener = self.foreground;
        let Some((pid, path)) = self.apps[n].as_ref().map(|a| (a.pid, a.path.clone())) else { return false };
        let now = sys::now_ns();
        let from = self.shell.places.opens(pid, asks, now);
        // (Home is drawn round it: without it there is nothing to draw it over; the agent's own screen comes in on Display's liquid,
        // its one movement, unless it has a place of its own to come out of: Home's key for it (9 Dec, night, the owner: "when I tap
        // on it, it just opens instantly"), or the top edge)
        let moves = self.home_surface().is_some() && (path != VIOLET || has_a_way(&from));
        // (one of its own that is still on its way home turns round where it is)
        let flies = self.shell.motion.is_some_and(|m| m.owner == pid && m.home) || self.shell.moving.stage.is_under(pid);
        self.front(Some(n), true);
        self.shield_fronted(i, n); // Violet Shield: who put it in front
        let over = opener.and_then(|o| self.apps[o].as_ref()).map(|a| a.pid);
        if let Some(over) = over.filter(|_| path == VIOLET && !asks.edge && !flies && self.asked_of_violet()) {
            // she draws what is asked for before anything of her is seen, and comes then
            self.shell.under = Some(Under::asked(over, from, now));
            scanout::page_is_the_agents(false);
            return true;
        }
        if !moves {
            self.shell.motion = None;
            return false;
        }
        if let Some(over) = over.filter(|_| path == VIOLET && asks.edge && !flies) {
            // the edge's own black comes first, over what is there, and her page is under it
            self.shell.under = Some(Under::new(over, now));
            scanout::page_is_the_agents(false);
            return true;
        }
        self.open_window(pid, &path, from, opener);
        true
    }

    /// The application `pid` (`path`) out of `from`, over `opener`.
    fn open_window(&mut self, pid: u32, path: &str, from: Place, opener: Option<usize>) {
        let now = sys::now_ns();
        let tile = if let Place::Sign(tile) = from { Some(tile) } else { None };
        let place = if let Place::Page { at, .. } = from { Some(at.tile) } else { tile };
        // (one that stands whole, a finger resting at its foot, is no movement: the glass shows it)
        let before = self.shell.motion.take().filter(|m| !m.shows_app());
        self.shell.moving.meter = MotionMeter::default();
        // still on its way home: it turns back from where it is, at the speed it has
        let same = before.filter(|m| m.owner == pid).or_else(|| self.shell.moving.stage.take_under(pid));
        if let Some(mut m) = same {
            if let Some(other) = before.filter(|m| m.owner != pid) {
                m.behind_as(&other);
                self.shell.moving.stage.goes_on(other);
            }
            m.retarget(false, false, now);
            self.shell.motion = Some(m);
            return;
        }
        let under = opener
            .filter(|&o| Some(o) != self.home)
            .and_then(|o| self.apps[o].as_ref())
            .filter(|a| a.pid != pid && a.surface.as_ref().is_some_and(|s| s.has_frame))
            .map(|a| a.pid);
        let mut m = match from {
            Place::Top => Motion::falling(pid, now),
            _ => Motion::opening(pid, place.unwrap_or(Tile::fallback()), now),
        };
        // (Home's own tile: caught while it opens and swiped home, it lands back in it)
        m.at_home = tile.is_some();
        m.under = if tile.is_some() { None } else { under };
        m.ground = self.home_ground();
        m.corner = self.home_corner();
        m.paper = self.page_paper(path);
        if let Place::Page { of, at } = from {
            self.put_on(&mut m, of, &at);
        }
        match before {
            Some(other) => {
                m.behind_as(&other);
                self.shell.moving.stage.goes_on(other);
            }
            // what the glass shows is what is behind the window, as it is, but for what of it was not
            // shown yet
            None => {
                let shown = opener.and_then(|o| self.apps[o].as_ref()).and_then(|a| a.surface.as_ref());
                let owed = shown.and_then(|s| s.pending).map(|([x0, y0, x1, y1], ..)| Rect { x: x0 as i32, y: y0 as i32, w: (x1 - x0) as i32, h: (y1 - y0) as i32 });
                self.shell.motion_dirty = Some(self.shell.moving.stage.begins(owed));
            }
        }
        // (on Home, or on the page it comes out of)
        let on = if let Place::Page { of, .. } = from { self.on_page(of) } else { self.home };
        if let (Some(place), Some(page)) = (place, on.and_then(|h| self.apps[h].as_ref()).and_then(|a| a.surface.as_ref())) {
            self.shell.moving.stage.take_sign(pid, &Shown(page), place);
        }
        // (its page small at once, if the finger was too quick for that: it hears that it is in front next, and may draw all of it anew)
        if let Some(n) = self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == pid)).filter(|&n| !self.at_work(n)) {
            if let Some(s) = self.apps[n].as_ref().and_then(|a| a.surface.as_ref()).filter(|s| s.has_frame) {
                self.shell.moving.stage.handed(&Page { of: &Shown(s), owner: pid, frame: s.presents }, Rect { x: 0, y: 0, w: 0, h: 0 });
            }
        }
        self.shell.motion = Some(m);
    }

    // Never inlined: its movements (a KiB each, the finger's samples) stay out of the event
    // loop's own frame (Runtime::run), which once ran off the end of its stack.
    #[inline(never)]
    pub fn motion_tick(&mut self, now: u64) {
        let available = self.focused && !self.power.asleep && !trusted_ui::covers() && !trusted_ui::locked();
        if self.shell.replacement.as_ref().is_some_and(|r| r.expired(now, available)) {
            self.show_home();
        }
        self.lip_tick(now);
        if let Some((due, what)) = self.shell.under.map(|u| u.due()) {
            if !self.focused || trusted_ui::covers() {
                // (what comes back when that is over is her page)
                self.shell.under = None;
                scanout::page_is_the_agents(true);
            } else if now >= due {
                self.comes(what);
            }
        }
        // (a finger on Home while a window still goes home: Home hears of it before this pass draws its
        // frame, most of a refresh on the Moto G Play, and draws its sign pressed meanwhile)
        let unread = self.foreground.and_then(|i| self.apps[i].as_ref()).is_some_and(|a| !a.events.is_empty());
        if unread && self.shell.motion.is_some() {
            self.check_waiters();
        }
        let Some(mut motion) = self.shell.motion else {
            self.shell.moving.stage.rest();
            self.shell.motion_dirty = None;
            self.motion_ahead(now);
            return;
        };
        // The app the movement is about: in front while it opens or is dragged, behind Home
        // once its closing is decided (hand_to_home).
        let owner = self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == motion.owner));
        let front_pid = self.seen().and_then(|i| self.apps[i].as_ref()).map(|a| a.pid);
        let home_pid = self.home.and_then(|i| self.apps[i].as_ref()).map(|a| a.pid);
        // (or held by a finger that took it on its way there; what it goes back onto may be another application's page)
        let into = if motion.onto { motion.under } else { home_pid };
        let in_place = front_pid == Some(motion.owner) || ((motion.home || motion.dragging()) && front_pid.is_some() && front_pid == into);
        if !self.focused || trusted_ui::covers() || owner.is_none() || !in_place {
            // (a finger the edge strip held: the rest of its contact is no one's until it lifts)
            if motion.has_contact() && self.shell.held {
                self.shell.held = false;
                self.shell.swallow = true;
            }
            self.shell.motion = None;
            self.shell.motion_dirty = None;
            self.shell.moving.stage.rest();
            if self.foreground == self.home {
                self.shell.places.home();
            }
            // (its application went away on its way: what of it was drawn last is not Home, or the page it goes back onto. Another screen
            // over it, or none: whoever gives the screen back shows what is in front)
            let shows = self.seen().filter(|&i| self.focused && !trusted_ui::covers() && self.apps[i].as_ref().map(|a| a.pid) == into);
            if let Some(h) = shows.filter(|_| motion.leaves_home_undrawn(true)) {
                scanout::clear_drawn();
                self.refresh(h);
            }
            return;
        }
        // A finger resting undecided in the edge strip has become a press: the app's, from where
        // it came down (app_motion PENDING_MAX; a moment, above the strip).
        if let Some(((ox, oy), (x, y))) = motion.press_due(now) {
            let shows = motion.shows_app();
            self.shell.motion = (!shows).then_some(motion);
            if shows {
                self.shell.motion_dirty = None;
            }
            if let Some(i) = self.foreground.filter(|_| self.shell.held) {
                let t = now / 1000;
                self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_DOWN, code: 0, x: ox, y: oy, value: 0 });
                if (x, y) != (ox, oy) {
                    self.event(i, InputEvent { timestamp_us: t, kind: EVENT_TOUCH_MOVE, code: 0, x, y, value: 0 });
                }
                self.shell.last_xy = (x, y);
            }
            if shows {
                return;
            }
        }
        #[cfg(fogona_vulkan)]
        if motion.waiting_for_frame() && owner.is_some_and(|i| self.launch_cover(i, &motion)) {
            return;
        }
        match motion.draw_deadline(now) {
            Some(due) if now >= due => {}
            due => {
                if due.is_none() {
                    self.shell.moving.meter.rests(now);
                }
                if due.is_none_or(|due| due - now > ROOM) {
                    self.motion_ahead(now);
                }
                return;
            }
        }
        // (Home may have moved its sign meanwhile: it goes to where that is now)
        if let Some(i) = owner.filter(|_| motion.home && !motion.onto) {
            motion.sign_at(self.home_tile(i, motion.owner));
        }
        let period = (u64::from(self.beam.period_us()) * 1000).max(1_000_000);
        // Frames are for the panel's refreshes (`Beam::vsync_at`), where they are known. With two
        // surfaces `pace` says when one is begun; one surface is written behind the beam that reads it
        // (`fogona_beam`: 4 ms after a frame began).
        let flips = scanout::double_buffered();
        let vsync = if flips || cfg!(fogona_beam) { self.beam.vsync_at(now) } else { None };
        let held = motion.dragging();
        let paced = |drew: u64| match flips {
            // (from its beginning until Display has it for the panel)
            true => pace(period, if drew == 0 { FIRST } else { drew } + scanout::showing(), held),
            false if cfg!(fogona_beam) => (period * 3 / 4, period / 8),
            false => (period / 2, period / 8),
        };
        let at = motion.frame_at(now, period, paced(self.shell.moving.meter.draw_last).1, vsync);
        // (counted from when the movement shows: a finger resting in the edge strip, a tap there
        // that goes to the app, is not a movement; it once read as a close begun 35 s early)
        if self.shell.moving.meter.began == 0 && !motion.shows_app() {
            self.shell.moving.meter = MotionMeter { began: now, ..Default::default() };
        }
        // An application just started may take longer than the whole movement to draw its first frame:
        // the window grows as its page's ground, and the page comes in once it is there.
        let has_drawn = self.drawn(motion.owner).is_some();
        motion.surface(has_drawn);
        let by_gpu = owner.is_some_and(|i| self.draws_only_there(i));
        if !motion.home {
            self.shell.moving.meter.app_drawn(has_drawn || by_gpu, now);
        }
        // (one that draws with the GPU alone: its next frame goes to the glass by itself, once the window is whole)
        let mut done = motion.advance(at) || (by_gpu && motion.waiting_for_frame());
        // An app still closing under this one goes on into its tile, read at the same refresh
        // (in place: read twice at one refresh, as after a retry, it does not move). One that is
        // there stays, the sign it is, until all of it is over.
        let mut under = core::mem::take(&mut self.shell.moving.stage.under);
        under.retain(|m| self.drawn(m.owner).is_some());
        for m in &mut under {
            let there = m.advance(at);
            done &= there || !motion.home;
        }
        self.shell.moving.stage.under = under;
        if done {
            return self.moved(&motion);
        }
        let Some(drew) = self.draw_moving(&motion) else {
            // Leave the last visible position and spring time intact while Display owns the buffer.
            if let Some(m) = self.shell.motion.as_mut() {
                m.retry_at(now);
            }
            return;
        };
        match drew {
            0 => self.shell.moving.meter.rests(now),
            _ => self.shell.moving.meter.frame(now, drew),
        }
        let done_ns = sys::now_ns() + scanout::showing() + 200_000;
        let painted_at = if flips && done_ns > at { at + (done_ns - at).div_ceil(period) * period } else { at };
        // (the next frame takes about as long as this one: asked before this was drawn, the second of every closing went by none, was begun
        // half a refresh ahead, and came 1.5 ms too late for it)
        let budget = paced(drew).0;
        for m in self.shell.moving.stage.under.iter_mut().chain([&mut motion]) {
            m.dirty = false;
            m.painted(painted_at, period, budget);
        }
        self.shell.motion = Some(motion);
    }

    /// Trial-only opt-in of a bundle on the Moto G Play (`launch.idx`): its own card stands where its window has grown whole out of Home's
    /// sign and it has drawn nothing yet; its first frame goes over that. Once an opening; a missing or invalid card is none. Read with
    /// the same sealed bundle reader as its executable. True: it is there, and the movement is over.
    #[cfg(fogona_vulkan)]
    #[inline(never)]
    fn launch_cover(&mut self, i: usize, motion: &Motion) -> bool {
        use super::super::launch_cover;
        if core::mem::replace(&mut self.shell.moving.covered, motion.owner) == motion.owner || !motion.at_home || !self.shell.moving.stage.under.is_empty() {
            return false;
        }
        let Some(path) = self.apps[i].as_ref().map(|a| String::from(self.started_as(&a.path))) else { return false };
        if self.fs.local().resolve_app_entry(&path).is_none() {
            return false;
        }
        let Some(file) = self.fs.local().bundle_file(&alloc::format!("{path}/launch.idx")).filter(|f| f.len as usize == launch_cover::BYTES) else { return false };
        let start = sys::now_ns();
        let data = super::super::appstore::read_bundle_slice(&mut super::super::data::AppWindow, file, 0, launch_cover::BYTES);
        let Some(data) = data.filter(|d| d.len() == launch_cover::BYTES && !trusted_ui::covers()) else { return false };
        let band = sysui::BAND_H as usize;
        let Some(fb) = scanout::target(0, band as u32, WIDTH as u32, HEIGHT as u32) else {
            // (Display still has the surface: at the next pass)
            self.shell.moving.covered = 0;
            return false;
        };
        // SAFETY: the writable back surface (scanout `target`), as `fill` has it, below the trusted header.
        let dst = unsafe { core::slice::from_raw_parts_mut((fb as *mut u32).add(band * WIDTH), (HEIGHT - band) * WIDTH) };
        if !launch_cover::draw(&data, dst) {
            return false;
        }
        self.shell.motion = None;
        self.shell.motion_dirty = None;
        self.shell.moving.stage.rest();
        core::mem::take(&mut self.shell.moving.meter).report("open", "");
        scanout::mark_dirty(0, band as u32, WIDTH as u32, HEIGHT as u32);
        crate::log!("launch cover queued in {} us", (sys::now_ns() - start) / 1000);
        true
    }

    /// Draw the frame `motion` and the closings under it stand at. How long it took (0: there was
    /// nothing to draw); None: Display still holds the surface.
    #[inline(never)]
    fn draw_moving(&mut self, motion: &Motion) -> Option<u64> {
        // round it: Home, or the app that opened it while that one is still there to draw
        let home = self.home.and_then(|i| self.apps[i].as_ref()).map_or(0, |a| a.pid);
        let of = |pid: u32| drawn(&self.apps, pid).map(|s| (Shown(s), pid, s.presents));
        let Some(home) = of(home) else { return Some(0) };
        let opener = motion.under.and_then(of);
        let drop = cfg!(band_over_app) && self.shell.top.shown();
        let at_work = self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == motion.owner)).is_some_and(|i| self.at_work(i));
        let Moving { stage, parts, .. } = &mut self.shell.moving;
        (stage.drop, stage.at_work) = (drop, at_work);
        // (each as it was last handed over, and not as it is just being drawn)
        let shown: Vec<_> = stage.under.iter().chain([motion]).map(|m| of(m.owner)).collect();
        let pages: Vec<_> = shown.iter().map(|p| p.as_ref().map(|(page, owner, frame)| (Whole { page, owner: *owner, parts }, *frame))).collect();
        let pages: Vec<_> = pages.iter().map(|p| p.as_ref().map(|(of, frame)| Page { of, owner: of.owner, frame: *frame })).collect();
        let (page, owner, frame) = opener.as_ref().unwrap_or(&home);
        let back = Whole { page, owner: *owner, parts };
        let back = Page { of: &back, owner: *owner, frame: *frame };
        let home = Whole { page: &home.0, owner: home.1, parts };
        // (on the Moto G Play the app's top rows are its own, under the band drawn over them)
        let band = if cfg!(band_over_app) { 0 } else { sysui::BAND_H as usize };
        let t0 = sys::now_ns();
        let mut part = None;
        let drew = stage.frame(motion, &back, &home, &pages, self.shell.motion_dirty, band, |clip| {
            let r = [clip.x as u32, clip.y as u32, (clip.x + clip.w) as u32, (clip.y + clip.h) as u32];
            let at = scanout::target(r[0], r[1], r[2], r[3])?;
            part = Some(r);
            // SAFETY: the writable back surface, all of it (scanout `target`), which nothing else
            // writes while this frame is drawn.
            Some(unsafe { core::slice::from_raw_parts_mut(at as *mut u32, WIDTH * HEIGHT) })
        });
        match drew {
            Drawn::Nothing => Some(0),
            Drawn::Busy => None,
            Drawn::Frame(last) => {
                if let Some([x0, y0, x1, y1]) = part {
                    // Keep dirty strips >= 64 rows full-width so Display uses GPU A2D blit + `clean_back()`
                    // on `fogona_beam`; `Flip::begin` already carried any stale side strips into `back`.
                    scanout::mark_motion(x0, y0, x1, y1);
                }
                self.shell.motion_dirty = Some(last);
                Some(sys::now_ns().saturating_sub(t0).max(1))
            }
        }
    }

    /// The movement is over: the glass is the application's, or Home's.
    fn moved(&mut self, motion: &Motion) {
        let last = self.shell.motion_dirty.take();
        let changed = self.shell.moving.stage.take_changed();
        self.shell.motion = None;
        self.shell.moving.stage.rest();
        scanout::clear_drawn();
        let (what, into) = match motion.home {
            true if motion.is_curtain() => ("close", ", landed in the top edge"),
            true if motion.onto => ("close", ", landed on the page it came out of"),
            true if motion.at_home => ("close", ", landed in its tile"),
            true => ("close", ", landed in the middle (no tile)"),
            false if motion.went_back() => ("back", ""),
            false => ("open", ""),
        };
        core::mem::take(&mut self.shell.moving.meter).report(what, into);
        if !motion.home {
            // (what the GPU alone has drawn is on the glass, or comes there with its next frame)
            if let Some(i) = self.seen().filter(|&i| !self.draws_only_there(i)) {
                self.note_ground(i);
                // (one that is drawing just now is put there with its next picture, or once it rests: toplayer.rs `Waits`)
                let all = [0, 0, WIDTH as u32, HEIGHT as u32];
                if !self.at_work(i) {
                    self.refresh(i);
                } else if let Some(r) = self.shell.top.waits.wants(all, false, sys::now_ns()) {
                    self.recompose(r);
                }
            }
            self.make_ready(sys::now_ns() + AFTER, None);
            return;
        }
        // It is back on the page it came out of, which is in front already.
        if let Some(n) = self.seen().filter(|&n| motion.onto && self.apps[n].as_ref().map(|a| a.pid) == motion.under) {
            self.shell.places.over(motion.owner);
            self.home_has(n, LANDED, None);
            return self.refresh(n);
        }
        // Home is in front already when the close was decided by a release: its own frame is on the
        // glass but where the windows were (and what it drew since)
        let Some(h) = self.home.filter(|&h| self.seen() == Some(h)) else { return self.show_home() };
        if self.shell.under.is_none() {
            self.shell.places.home();
        }
        let shown = self.apps[h].as_ref().and_then(|a| a.surface.as_ref()).map(|s| s.shown);
        let part = last.filter(|l| l.focus == Focus::Clear).and_then(|l| [l.windows, changed].into_iter().flatten().reduce(Rect::with)).map(|r| r.on_glass(0));
        if self.foreground == Some(h) {
            self.home_has(h, LANDED, motion.at_home.then_some(motion.tile));
        }
        match (part, shown) {
            (Some(r), Some(buffer_index)) => {
                self.show_frame(h, PresentRect { x: r.x as u32, y: r.y as u32, width: r.w as u32, height: r.h as u32, buffer_index, flags: 0 });
            }
            _ => self.refresh(h),
        }
    }
}
