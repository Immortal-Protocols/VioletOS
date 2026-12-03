//! Native implementation of Faceplate 0.12's bottom-edge Home gesture.
//! The reference recognizer is src/motion/gesture.js and the transition is os/shell.js.
#[allow(dead_code)]
#[path = "../../system/compositor/motion_math.rs"]
mod math;
#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
use tokens::{gesture, layout, spring};

/// Up to here the opening movement shows only the tile's face (render_motion's cover is
/// whole until 0.2): it can run before the app has drawn anything.
pub const FACE_ONLY: f32 = 0.2;
/// From here on the face is gone and the app alone is drawn (the end of os/shell.js place()'s
/// `1 - smooth(0.2, 0.7, p)`).
const FACE_GONE: f32 = 0.7;
pub const W: i32 = 720;
pub const H: i32 = 1600;
/// The glass's own corner (device px): the cut's corner grows with the app no further than it,
/// so at full size the cut is the screen's own rounding rather than a larger one that pops away.
pub const SCREEN_CORNER: i32 = (tokens::device::HANDSET.corner * tokens::device::HANDSET.scale) as i32;
/// The pace of the touch controller's reports (ns, about 250 a second): a batch of them taken
/// together is spread back from the moment it was taken at this pace (`report_time`).
const REPORT_GAP: u64 = 4_000_000;
/// Where a swipe Home may begin: the bottom 56 logical px. The design's strip is 20
/// (gesture::EDGE_WIDTH), made for a mouse; on the glass the owner found 20 and then 34
/// hard to aim at ("very finicky to hit that sweet spot ... there should be more allowance").
/// A tap there that does not become the gesture is the application's all the same
/// (device.rs `home_contact` hands it back), and so is a drag sideways or down.
pub const EDGE: i32 = (56.0 * tokens::device::HANDSET.scale) as i32;
/// The app goes home on iPhone's own springs for it (iOS 27.0 simulator runtime,
/// SpringBoard.framework, -[SBFluidSwitcherAnimationSettings _setHomeGestureAnimationDefaultValues]
/// at 0x423d0, the phone's values of its `userInterfaceIdiom` choices): the position of an app
/// closing into an icon in the top row `homeGestureTopRowZoomDownPositionSettings` (damping ratio
/// 0.80, response 0.45 s), into one in the bottom row `homeGestureBottomRowZoomDownPositionSettings`
/// (0.86, 0.55 s); its scale (`...ZoomDownScaleSettings`) 0.84, 0.55 s. Here one spring moves the
/// app's place and size together, taken between the top row's and the bottom row's by where
/// its tile stands on the glass (`close_spring`); it keeps the finger's speed. Ours ran on
/// 0.82, 0.42 s (the owner's earlier spring), which iPhone's top row nearly is.
const CLOSE_TOP: tokens::Spring = tokens::Spring { response: 0.45, damping_ratio: 0.80, stiffness: 0.0, damping: 0.0 };
const CLOSE_BOTTOM: tokens::Spring = tokens::Spring { response: 0.55, damping_ratio: 0.86, stiffness: 0.0, damping: 0.0 };
/// A swipe that goes back to its app: iPhone's `homeGestureCenterRowZoomUpSettings` (damping
/// ratio 1.1, response 0.30 s; `homeGestureEdgeRowZoomUpSettings` 0.34 s at the top and the
/// foot), the same method. Over-damped: it comes back from the hand's speed without a swing.
const BACK_CENTRE: tokens::Spring = tokens::Spring { response: 0.30, damping_ratio: 1.1, stiffness: 0.0, damping: 0.0 };
const BACK_EDGE: f32 = 0.34;
/// How fast the tile gives way as the app lands in it, and comes back (1/s): a critically
/// damped spring struck by the landing, at its deepest after 1/LAND_OMEGA s (45 ms), within a
/// third of a pixel of a tile 330 high after 250 ms. Home draws it (apps/open/home/src/land.rs).
pub const LAND_OMEGA: f32 = 22.0;
/// The least and the most the tile gives way (a part of its size): a few percent, as an icon
/// on the iPhone is nudged when its app lands in it.
const NUDGE_LEAST: f32 = 0.012;
const NUDGE_MOST: f32 = 0.035;
// The Home edge sets a 4 logical-pixel slop in os/shell.js.
const SLOP: i32 = (4.0 * tokens::device::HANDSET.scale) as i32;
const PRECISION: f32 = 0.0015;
/// The smallest the app is drawn while the finger holds it (`p_for_rise`, `moved`).
const SMALLEST: f32 = 0.02;
/// From its smallest, a flick takes the app the rest of the way at most this fast (s for the
/// whole of it at that speed): it lands in about 65 ms, 26, 16, 8, 3 px from a row low on Home.
const LAST_REACH: f32 = 0.04;
/// A flick upward faster than this (device px a second) closes the application whatever its
/// length.
const FLICK: f32 = 280.0;
/// Risen this far (64 logical px, a twelfth of the screen) the app closes when the finger lets
/// go, unless it is on its way back down: a swipe that slows before it lifts, as a thumb's
/// does, was read as a drag that changed its mind ("the swipe up doesn't work", 3 December;
/// a 140 px swipe in 300 ms went back).
const FAR: f32 = 64.0 * tokens::device::HANDSET.scale;
/// Coming back down faster than this at the release (device px a second): the finger changed
/// its mind.
const RETURNING: f32 = 170.0;
/// How far a throw is carried on (s): a scroll's deceleration, 0.998 a ms, carries a speed
/// v a further v · 0.998 / (1000 · 0.002) (iOS, WWDC 2018 "Designing Fluid Interfaces").
const CARRY: f32 = 0.499;
/// The part of the finger's path its speed at the release is read from (ns).
const RECENT: u64 = 50_000_000;
const ONE_TILE_ROW: i32 = (((tokens::device::HANDSET.width - 2.0 * layout::MARGIN + layout::SEAM)
    / layout::COLS_COMPACT
    - layout::SEAM)
    * tokens::device::HANDSET.scale) as i32;

#[derive(Clone, Copy)]
pub struct Tile {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Tile {
    pub fn read(words: &mut core::str::SplitWhitespace<'_>) -> Option<Self> {
        let mut next = || words.next()?.parse().ok();
        let tile = Self {
            x: next()?,
            y: next()?,
            w: next()?,
            h: next()?,
        };
        (tile.x >= 0
            && tile.x < W
            && tile.y > -H
            && tile.y < H
            && tile.w > 0
            && tile.w <= W - tile.x
            && tile.h > 0
            && tile.h <= H)
            .then_some(tile)
    }
    /// The tile Home shows now for the application the `is_owner` path names, from Home's
    /// list of its tiles (/tmp/.home-tiles, written by Home whenever something comes in front
    /// of it: "/apps/NAME x y w h" a line, device pixels, where each tile stands with Home
    /// scrolled as it is). None when Home shows no tile for it, or its tile is mostly off the
    /// glass (scrolled away): the app then goes to the middle (`fallback`), never off screen.
    pub fn from_home(list: &str, is_owner: impl Fn(&str) -> bool) -> Option<Self> {
        list.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            let path = words.next()?;
            if !is_owner(path) {
                return None;
            }
            Self::read(&mut words).filter(|t| t.on_glass())
        })
    }

    /// At least half of it is on the glass.
    pub fn on_glass(self) -> bool {
        let seen = (self.y + self.h).min(H) - self.y.max(0);
        seen * 2 >= self.h
    }

    /// Its middle, device pixels.
    pub fn centre(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    /// The app's width and height at `p`, unrounded.
    fn size_at(self, p: f32) -> (f32, f32) {
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let scale = lerp(self.w as f32 / W as f32, 1.0);
        let visible = lerp(self.h as f32 * W as f32 / self.w as f32, H as f32).min(H as f32);
        (W as f32 * scale, visible * scale)
    }

    /// Where the tile stands on the glass, from 0 (its middle at the top) to 1 (at the foot).
    fn row(self) -> f32 {
        ((self.y + self.h / 2) as f32 / H as f32).clamp(0.0, 1.0)
    }

    /// The spring that takes an app home into this tile: iPhone's top row's at the top of the
    /// glass, its bottom row's at the foot, in between by where the tile stands.
    fn close_spring(self) -> tokens::Spring {
        let f = self.row();
        let lerp = |a: f32, b: f32| a + (b - a) * f;
        tokens::Spring {
            response: lerp(CLOSE_TOP.response, CLOSE_BOTTOM.response),
            damping_ratio: lerp(CLOSE_TOP.damping_ratio, CLOSE_BOTTOM.damping_ratio),
            stiffness: 0.0,
            damping: 0.0,
        }
    }

    /// The spring that brings the app back when the swipe did not take it home: iPhone's centre
    /// row's for a tile in the middle of the glass, its edge rows' at the top and the foot.
    fn back_spring(self) -> tokens::Spring {
        let edge = (self.row() * 2.0 - 1.0).abs();
        tokens::Spring { response: BACK_CENTRE.response + (BACK_EDGE - BACK_CENTRE.response) * edge, ..BACK_CENTRE }
    }

    pub const fn fallback() -> Self {
        Self {
            x: W / 2 - 80,
            y: H / 2 - 80,
            w: 160,
            h: 160,
        }
    }
    /// Where the app's foot is at `p` (device rows): the edge the finger holds.
    pub fn foot_at(self, p: f32) -> f32 {
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let scale = lerp(self.w as f32 / W as f32, 1.0);
        let visible = lerp(self.h as f32 * W as f32 / self.w as f32, H as f32).min(H as f32);
        lerp(self.y as f32, 0.0) + visible * scale
    }

    /// The `p` at which the app's foot has risen `rise` rows from the bottom of the glass: the
    /// app follows the finger one to one (it ran ahead of the finger, or fell behind it, by
    /// as much as the tile was low or high on Home). Below the glass's foot it gives way, a
    /// quarter as much.
    pub fn p_for_rise(self, rise: f32) -> f32 {
        if rise <= 0.0 {
            return (1.0 - rise / H as f32 * 0.25).min(1.04);
        }
        let want = H as f32 - rise;
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        if self.foot_at(lo) >= want {
            return 0.02;
        }
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if self.foot_at(mid) < want {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        ((lo + hi) / 2.0).max(0.02)
    }

    /// How far the app's foot has risen at `p`.
    pub fn rise_at(self, p: f32) -> f32 {
        if p > 1.0 {
            return -(p - 1.0) * H as f32 * 4.0;
        }
        H as f32 - self.foot_at(p)
    }

    pub fn at(self, p: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let scale = lerp(self.w as f32 / W as f32, 1.0);
        let visible = lerp(self.h as f32 * W as f32 / self.w as f32, H as f32).min(H as f32);
        let round = |n: f32| (n + if n < 0.0 { -0.5 } else { 0.5 }) as i32;
        // Each edge rounded where it is, not the place and the size apart: rounded apart, the far
        // edge (round(x) + round(w)) stepped back a pixel on some frames while it moved on.
        let (x, y) = (lerp(self.x as f32, 0.0), lerp(self.y as f32, 0.0));
        let (x0, y0) = (round(x), round(y));
        Self {
            x: x0,
            y: y0,
            w: (round(x + W as f32 * scale) - x0).max(1),
            h: (round(y + visible * scale) - y0).max(1),
        }
    }

    /// The corner of the cut at `rect` (device px), the tile's `corner` grown with the app, as
    /// os/shell.js place() does, but never rounder than the glass itself; none at full size.
    pub fn cut_corner(self, rect: Self, p: f32, corner: i32) -> i32 {
        if p >= 0.999 {
            return 0;
        }
        (corner * rect.w / self.w.max(1)).clamp(corner, SCREEN_CORNER.max(corner))
    }

    /// The tile face grows without stretching its contents: rows center the
    /// label and icon, while taller tiles pin the label and icon to their edges.
    /// Translate the two halves apart across the empty center of the tile.
    pub fn face_row(self, rect: Self, row: i32) -> i32 {
        let y = (row - rect.y) * self.w / rect.w;
        let height = (rect.h * self.w / rect.w).max(1);
        let extra = height - self.h;
        let source = if self.h <= ONE_TILE_ROW + 1 {
            y - extra / 2
        } else if y >= height / 2 {
            y - extra
        } else {
            y
        };
        self.y + source.clamp(0, self.h - 1)
    }
}

#[derive(Clone, Copy)]
enum Drag {
    Pending,
    Across,
    Vertical { initial: f32, slop: i32 },
}

#[derive(Clone, Copy)]
struct Contact {
    origin: (i32, i32),
    last: (i32, i32),
    drag: Drag,
    samples: [(i32, u64); 64],
    count: usize,
}

impl Contact {
    fn new(x: i32, y: i32, now: u64) -> Self {
        let mut contact = Self {
            origin: (x, y),
            last: (x, y),
            drag: Drag::Pending,
            samples: [(0, 0); 64],
            count: 0,
        };
        contact.add(y, now);
        contact
    }

    fn add(&mut self, y: i32, now: u64) {
        if self.count == self.samples.len() {
            self.samples.copy_within(1.., 0);
            self.count -= 1;
        }
        self.samples[self.count] = (y, now);
        self.count += 1;
        let window = (gesture::VELOCITY_WINDOW * 1_000_000.0) as u64;
        let mut first = 0;
        while self.count - first > 2 && now.saturating_sub(self.samples[first].1) > window {
            first += 1;
        }
        if first != 0 {
            self.samples.copy_within(first..self.count, 0);
            self.count -= first;
        }
    }

    /// The finger's speed as it lets go, device px a second (down is positive): over its last
    /// 50 ms (over the whole 100 ms window a finger that had turned back down still read as a
    /// flick up, and closed the app it meant to keep).
    fn velocity(&self) -> f32 {
        let (last_y, last_t) = self.samples[self.count - 1];
        let from = (0..self.count).find(|&k| last_t.saturating_sub(self.samples[k].1) <= RECENT).unwrap_or(0).min(self.count.saturating_sub(2));
        let (y, t) = self.samples[from];
        if last_t <= t {
            return 0.0;
        }
        (last_y - y) as f32 * 1e9 / (last_t - t) as f32
    }
}

#[derive(Clone, Copy)]
pub struct Motion {
    pub owner: u32,
    pub tile: Tile,
    pub p: f32,
    pub goal: f32,
    pub dirty: bool,
    next_draw: Option<u64>,
    /// One of the panel's refreshes (ns), taken at the movement's first frame: every frame of
    /// it is read on this grid (`frame_at`).
    phase: Option<u64>,
    /// Display still held the buffer: the same frame is tried again then.
    retry: Option<u64>,
    contact: Option<Contact>,
    initial: f32,
    initial_velocity: f32,
    elapsed: f32,
    stepped: u64,
    /// A finger let the app go (a swipe), rather than a tap opening it.
    released: bool,
    /// The tile is the one Home shows for the app (its own list, or the tile it was opened
    /// from): Home is told when the app lands in it, and gives way under it.
    pub at_home: bool,
    /// How fast the app was going as it landed in its tile (p a second, 0 until it has).
    landing: f32,
    /// The app has not drawn its first frame: only the face is drawn (`surface`).
    face_only: bool,
    /// The app's first frame came after the face had grown past FACE_ONLY: the face fades from
    /// there on a MOVE spring of its own, from rest at FACE_ONLY (its time, s, and its p).
    reveal: Option<(f32, f32)>,
    /// The app drawn round the movement (its pid): the one that opened this one, so it does not
    /// vanish while the new one grows over it. None: Home.
    pub under: Option<u32>,
}

impl Motion {
    pub fn opening(owner: u32, tile: Tile, now: u64) -> Self {
        Self {
            owner,
            tile,
            p: 0.0,
            goal: 1.0,
            dirty: true,
            next_draw: None,
            phase: None,
            retry: None,
            contact: None,
            initial: 0.0,
            initial_velocity: 0.0,
            elapsed: 0.0,
            stepped: now,
            released: false,
            at_home: false,
            landing: 0.0,
            face_only: false,
            reveal: None,
            under: None,
        }
    }

    pub fn opened(owner: u32, tile: Tile, now: u64) -> Self {
        Self {
            p: 1.0,
            initial: 1.0,
            dirty: false,
            ..Self::opening(owner, tile, now)
        }
    }

    /// The app in front sent home without a finger (the band held for a second, `home`):
    /// os/shell.js close(), on the closing spring into its tile, from rest.
    pub fn closing(owner: u32, tile: Tile, now: u64) -> Self {
        let mut motion = Self::opened(owner, tile, now);
        motion.retarget(0.0, true, now);
        motion
    }

    /// Turn the movement toward `goal` from where it is, at the speed it has now (an app still
    /// closing that is opened again turns back from there, as a spring caught in flight does):
    /// `released` picks the back spring over the opening's for a goal of 1.
    pub fn retarget(&mut self, goal: f32, released: bool, now: u64) {
        let velocity = self.velocity();
        self.contact = None;
        self.initial = self.p;
        self.initial_velocity = velocity;
        self.goal = goal;
        self.released = released;
        self.elapsed = 0.0;
        // (p and its speed are the last frame's, read at the refresh it is shown on, which may
        // be ahead of `now`: the new spring starts there, or that time would be counted twice
        // and the first step after the turn would jump)
        self.stepped = now.max(self.stepped);
        self.landing = 0.0;
        self.dirty = true;
    }

    /// How fast it goes now (p a second).
    fn velocity(&self) -> f32 {
        let d = self.initial - self.goal;
        if self.dragging() || (d == 0.0 && self.initial_velocity == 0.0) || self.p == self.goal {
            return 0.0;
        }
        spring_at(&self.spring(), d, self.initial_velocity, self.elapsed).1
    }

    /// Opening from a tap: the earlier spring (the owner's, 3 December); going home and going
    /// back after a swipe: iPhone's.
    fn spring(&self) -> tokens::Spring {
        if self.goal == 0.0 {
            self.tile.close_spring()
        } else if self.released {
            self.tile.back_spring()
        } else {
            spring::MOVE
        }
    }

    /// Whether the app has a frame to show. Before its first one the movement runs on as
    /// designed with the face alone (render_motion draws only the face without an app), and
    /// if the face has grown past FACE_ONLY by the time the frame comes, the app shows through
    /// as the face fades on a MOVE spring of its own from FACE_ONLY: nothing stops and starts.
    pub fn surface(&mut self, ready: bool) {
        if !ready {
            self.face_only |= self.goal == 1.0;
            return;
        }
        if core::mem::take(&mut self.face_only) && self.p > FACE_ONLY && self.reveal.is_none() {
            self.reveal = Some((0.0, FACE_ONLY));
            self.dirty = true;
        }
    }

    /// The p the face's fade (`1 - smooth(0.2, 0.7, p)`) is read at: the movement's own, or,
    /// while an app that drew late shows through, the slower of it and the reveal's.
    pub fn cover_p(&self) -> f32 {
        self.reveal.map_or(self.p, |(_, r)| r.min(self.p))
    }

    /// The runtime must wake for the next display frame independently of its service poll.
    pub fn draw_deadline(&self, now: u64) -> Option<u64> {
        (!self.dragging() || self.dirty).then_some(self.retry.or(self.next_draw).unwrap_or(now))
    }

    /// The refresh a frame drawn at `now` is shown on, the time the movement is read at: the
    /// first of the panel's refreshes at least `least` (the least time to draw it and for
    /// Display's copy) after `now`. The grid is the panel's (`vsync`, one of its refreshes, when
    /// it is known), taken at the first frame and kept: however late the loop wakes within a
    /// frame, the positions stand an even period apart, as the panel shows them.
    pub fn frame_at(&mut self, now: u64, period: u64, least: u64, vsync: Option<u64>) -> u64 {
        let period = period.max(1);
        let ready = now + least;
        let phase = *self.phase.get_or_insert(vsync.unwrap_or(ready));
        if ready <= phase {
            phase - (phase - ready) / period * period
        } else {
            phase + (ready - phase).div_ceil(period) * period
        }
    }

    /// The frame for the refresh `at` is drawn: the next is drawn `budget` before the refresh
    /// after it.
    pub fn painted(&mut self, at: u64, period: u64, budget: u64) {
        self.next_draw = Some(at + period - budget.min(period));
        self.retry = None;
    }

    pub fn retry_at(&mut self, now: u64) {
        self.retry = Some(now + 1_000_000);
    }

    pub fn grab(&mut self, x: i32, y: i32, now: u64) {
        self.contact = Some(Contact::new(x, y, now));
    }

    /// The app stands whole in its place: nothing of the movement is drawn (a finger waiting
    /// in the edge strip, before it is the gesture), so the app's own frames reach the screen.
    pub fn shows_app(&self) -> bool {
        self.p >= 1.0 && self.goal == 1.0 && !self.dragging() && !self.face_only && self.reveal.is_none()
    }

    pub fn has_contact(&self) -> bool {
        self.contact.is_some()
    }

    pub fn dragging(&self) -> bool {
        self.contact
            .is_some_and(|c| matches!(c.drag, Drag::Vertical { .. }))
    }

    /// Where a contact began, while it has not become the Home gesture.
    pub fn pending_origin(&self) -> Option<(i32, i32)> {
        self.contact.filter(|c| matches!(c.drag, Drag::Pending)).map(|c| c.origin)
    }

    /// Give up a contact that is not the Home gesture: the caller hands it to the app.
    pub fn let_go(&mut self) -> Option<(i32, i32)> {
        let origin = self.contact.filter(|c| !matches!(c.drag, Drag::Vertical { .. })).map(|c| c.origin);
        if origin.is_some() {
            self.contact = None;
        }
        origin
    }

    /// The finger moved. A contact that leaves the edge sideways or downward is not the Home
    /// gesture: it is marked so, and `let_go` hands it to the app (a key in the keyboard's
    /// bottom padding, a slider dragged along the foot).
    pub fn moved(&mut self, x: i32, y: i32, now: u64) {
        let Some(contact) = self.contact.as_mut() else {
            return;
        };
        if contact.last == (x, y) {
            return;
        }
        contact.last = (x, y);
        contact.add(y, now);
        let dx = x - contact.origin.0;
        let dy = y - contact.origin.1;
        if matches!(contact.drag, Drag::Pending) && dx * dx + dy * dy >= SLOP * SLOP {
            // upward is any drag that rises more than half as much as it goes sideways (a thumb
            // swipes up on a slant): only a drag that goes mostly across, or down, is the app's
            contact.drag = if dy >= 0 || 2 * dy.abs() < dx.abs() {
                Drag::Across
            } else {
                Drag::Vertical {
                    initial: self.p,
                    slop: dy.clamp(-SLOP, SLOP),
                }
            };
        }
        if let Drag::Vertical { initial, slop } = contact.drag {
            // the app's foot under the finger: where it was when the finger took it, and as far
            // again as the finger has risen since
            let rise = self.tile.rise_at(initial) - (dy - slop) as f32;
            let p = self.tile.p_for_rise(rise).clamp(0.02, 1.04);
            self.dirty |= p != self.p;
            self.p = p;
        }
    }

    pub fn release(&mut self, now: u64) {
        let Some(mut contact) = self.contact.take() else {
            return;
        };
        if !matches!(contact.drag, Drag::Vertical { .. }) {
            return;
        }
        contact.add(contact.last.1, now);
        self.initial = self.p;
        // the finger's speed as the app's: rows a second turned into p a second where it is
        let speed = contact.velocity();
        let rise = self.tile.rise_at(self.p);
        let mut per_row = self.tile.p_for_rise(rise + 1.0) - self.tile.p_for_rise(rise);
        // At its smallest (0.02: the finger has gone on above the foot of a tile low on Home)
        // the app no longer follows the finger, and the finger's speed read through it was 0: a
        // flick there crept the last 2 % into its tile over 18 frames. There it goes on at the
        // finger's speed as the whole way home measures it (the app's foot from the glass's
        // to the tile's; near its tile the foot of a low tile's app no longer moves one way
        // only), so a flick lands within four frames, easing into the tile rather than jumping
        // the last of the way (an app that stood still under the finger is not thrown from
        // rest: at most the rest of the way in LAST_REACH), and a finger held still lets it
        // settle from rest.
        let smallest = self.p <= SMALLEST + 1e-4;
        if smallest {
            per_row = -1.0 / (H as f32 - self.tile.foot_at(0.0)).max(EDGE as f32);
        }
        self.initial_velocity = -speed * per_row;
        if smallest {
            let most = self.p / LAST_REACH;
            self.initial_velocity = self.initial_velocity.clamp(-most, most);
        }
        // Where the throw would end with the deceleration of a scroll, a flick upward, or a
        // rise of a tenth of the screen: it closes, unless the finger is coming back down
        let projected = self.tile.p_for_rise(rise - speed * CARRY);
        let flick = speed < -FLICK && self.p < 0.985;
        let returning = speed > RETURNING;
        let far = rise >= FAR;
        let _ = gesture::DECELERATION;
        self.goal = if !returning && (far || flick || projected < 0.8) { 0.0 } else { 1.0 };
        self.released = true;
        self.landing = 0.0;
        self.elapsed = 0.0;
        self.stepped = now;
        self.dirty = true;
        // the movement after the finger has its own grid, from the release's frame: the drag's
        // frames came only as the finger moved, and on their grid the first frames after the
        // release stood up to a refresh and a half apart (25 ms on the phone)
        self.phase = None;
        self.next_draw = None;
    }

    /// The swipe let go and the app is going back to fill the glass (for the log: "back").
    pub fn went_back(&self) -> bool {
        self.released && self.goal == 1.0
    }

    /// The app has landed in its tile (the closing is over).
    pub fn landed(&self) -> bool {
        self.goal == 0.0 && self.p == 0.0 && self.landing > 0.0
    }

    /// How far the tile gives way as the app lands in it (a part of its size): the app's own
    /// shrinking at the moment it lands goes on into the tile, which takes it on a critically
    /// damped spring (`LAND_OMEGA`): struck at the app's rate r (1/s), it is deepest at
    /// r / (LAND_OMEGA e). Kept between a hint and a few percent.
    pub fn nudge(&self) -> f32 {
        let (w, h) = self.tile.size_at(0.0);
        let (w1, h1) = self.tile.size_at(0.01);
        let rate = self.landing * ((w1 - w) / w).max((h1 - h) / h) / 0.01;
        (rate / (LAND_OMEGA * core::f32::consts::E)).clamp(NUDGE_LEAST, NUDGE_MOST)
    }

    pub fn advance(&mut self, now: u64) -> bool {
        if self.dragging() {
            return false;
        }
        // (never back in time: a frame read before the release or the tap does not move it)
        let now = now.max(self.stepped);
        let dt = ((now - self.stepped) as f32 * 1e-9).min(0.064);
        self.elapsed += dt;
        self.stepped = now;
        if let Some((t, _)) = self.reveal {
            let t = t + dt;
            let (position, velocity) = spring_at(&spring::MOVE, FACE_ONLY - 1.0, 0.0, t);
            let r = 1.0 + position;
            let over = r >= FACE_GONE || (position.abs() < PRECISION && velocity.abs() < PRECISION * 20.0);
            self.reveal = (!over).then_some((t, r));
            self.dirty = true;
        }
        let spring = self.spring();
        let d = self.initial - self.goal;
        let (position, velocity) = spring_at(&spring, d, self.initial_velocity, self.elapsed);
        // Never past its place: the app lands in its tile the moment it reaches it (what is left
        // of its speed the tile takes, `nudge`), and it fills the glass again without going
        // beyond it. (iPhone's springs would carry it on by a percent or two and back.)
        let crossed = d != 0.0 && position * d <= 0.0;
        let settled = position.abs() < PRECISION && velocity.abs() < PRECISION * 20.0;
        let done = crossed || settled;
        if done && self.goal == 0.0 {
            self.landing = velocity.abs().max(1e-3);
        }
        let p = if done { self.goal } else { self.goal + position };
        self.dirty |= self.p != p;
        self.p = p;
        // An app that has not drawn yet waits whole, its face filling the glass at rest (nothing
        // moves, so nothing stops); one that drew late is over once its face has faded.
        let waiting = self.goal == 1.0 && (self.face_only || self.reveal.is_some());
        // A finger waiting to cross the edge slop still owns its contact when the app settles.
        done && !waiting && !self.has_contact()
    }
}

/// The agent's screen is left from the bottom edge as any application is (Faceplate round 35),
/// but it is no app shrinking into a tile: it IS the liquid's outline at p, which follows the
/// finger (os/agent.js `lip`: `p.set(clamp(1 + dy / span(), 0.02, 1.02))`, span the screen less
/// 30 logical px; here in device px). Display draws the outline (status_band.rs `track`).
pub const LIP_SPAN: f32 = (H - 60) as f32;
/// Let go where the throw would carry it short of this, it closes; else it goes back to 1
/// (agent.js: `p + project(vy, G['deceleration-fast']) / span() < 0.72`).
pub const LIP_SHUT: f32 = 0.72;

/// How far a throw at `v` (px a second) is carried when it keeps `rate` of its speed each ms
/// (spring.js `project`).
pub fn project(v: f32, rate: f32) -> f32 {
    v / 1000.0 * rate / (1.0 - rate)
}

/// A finger holding the agent's screen from the bottom edge.
#[derive(Clone, Copy)]
pub struct Lip {
    contact: Contact,
    /// The row its way counts from: where it came down, and the slop taken off, so the screen
    /// does not jump as the drag is recognised (gesture.js `oy`).
    from: i32,
    /// The p the screen stands at (Display's answer to the finger's last move: it counts from
    /// where a screen still going back to 1 was caught).
    pub p: f32,
}

impl Motion {
    /// The Home gesture recognised on the agent's own screen: its finger, as the agent's lip
    /// (None while the contact is not a drag up).
    pub fn lip(&self) -> Option<Lip> {
        let contact = self.contact?;
        let Drag::Vertical { slop, .. } = contact.drag else { return None };
        Some(Lip { contact, from: contact.origin.1 + slop, p: 1.0 })
    }
}

impl Lip {
    /// The finger's way since the drag began, a share of the span (up is negative).
    pub fn way(&self) -> f32 {
        (self.contact.last.1 - self.from) as f32 / LIP_SPAN
    }

    /// The finger moved: true if its way changed.
    pub fn moved(&mut self, x: i32, y: i32, now: u64) -> bool {
        if self.contact.last == (x, y) {
            return false;
        }
        let was = self.contact.last.1;
        self.contact.last = (x, y);
        self.contact.add(y, now);
        y != was
    }

    /// The finger let go at `now`: whether the screen closes, and the hand's speed in p a
    /// second (the closing and the return keep it). Its speed is read over its last 50 ms, as
    /// the Home gesture's is; a finger held still before it lifts throws nothing.
    pub fn release(&mut self, now: u64) -> (bool, f32) {
        self.contact.add(self.contact.last.1, now);
        let vy = self.contact.velocity();
        (Self::shuts(self.p, vy), vy / LIP_SPAN)
    }

    /// Whether a screen let go at `p` by a hand going `vy` (device px a second, down positive)
    /// closes: where the throw would carry it with a paging deceleration is short of LIP_SHUT.
    pub fn shuts(p: f32, vy: f32) -> bool {
        p + project(vy, gesture::DECELERATION_FAST) / LIP_SPAN < LIP_SHUT
    }

    /// How long (s) a screen let go at `p` with `v` (p a second) takes on its way back to 1 to
    /// reach `to`: agent.js `p.to(1, { velocity })` on p's own spring, 'sheet' (Display's
    /// `track_back` runs the same). 0 if it is there already; None if it never gets there.
    pub fn back_after(p: f32, v: f32, to: f32) -> Option<f32> {
        if p >= to {
            return Some(0.0);
        }
        let v = v.clamp(-40.0, 40.0);
        (1..=2000).map(|ms| ms as f32 / 1000.0).find(|&t| 1.0 + spring_at(&spring::SHEET, p - 1.0, v, t).0 >= to)
    }
}

/// When the `k`th of `n` touch reports taken together at `now` was most likely made: the ring
/// carries no time, and a batch waits while a frame is drawn, so its reports are spread back
/// from `now` at the controller's pace, never before the batch before it (`prev`). Read with
/// one time for all, the finger's speed at the release was misjudged by the wait.
pub fn report_time(prev: u64, now: u64, k: usize, n: usize) -> u64 {
    if n <= 1 || k + 1 >= n {
        return now;
    }
    let step = (now.saturating_sub(prev) / n as u64).min(REPORT_GAP);
    now - (n - 1 - k) as u64 * step
}

/// A spring of `s`'s response and damping ratio, let go `d` from its rest at speed `v` (toward
/// rest is the sign that takes `d` to 0): where it is and how fast it goes `t` s later.
fn spring_at(s: &tokens::Spring, d: f32, v: f32, t: f32) -> (f32, f32) {
    let w = core::f32::consts::TAU / s.response;
    let z = s.damping_ratio;
    if z < 0.999 {
        let a = z * w;
        let wd = w * math::sqrtf(1.0 - z * z);
        let c = (v + a * d) / wd;
        let e = math::expf(-a * t);
        let cos = math::sinf(wd * t + core::f32::consts::FRAC_PI_2);
        let sin = math::sinf(wd * t);
        (e * (d * cos + c * sin), e * ((c * wd - a * d) * cos - (a * c + d * wd) * sin))
    } else if z <= 1.001 {
        let c = v + w * d;
        let e = math::expf(-w * t);
        (e * (d + c * t), e * (c - w * (d + c * t)))
    } else {
        let root = w * math::sqrtf(z * z - 1.0);
        let (r1, r2) = (-z * w + root, -z * w - root);
        let c2 = (v - r1 * d) / (r2 - r1);
        let c1 = d - c2;
        let (e1, e2) = (math::expf(r1 * t), math::expf(r2 * t));
        (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn opened() -> Motion {
        Motion::opened(1, Tile::fallback(), 0)
    }
    const PERIOD: u64 = 16_666_667;

    #[test]
    fn a_cold_open_grows_on_without_a_stop_and_its_face_fades_when_the_app_draws() {
        // (the movement used to freeze at FACE_ONLY until the first frame, from about 6.5 p a
        // second, and start again at that speed)
        let tile = Tile { x: 368, y: 1300, w: 328, h: 160 };
        let mut cold = Motion::opening(1, tile, 0);
        let mut warm = Motion::opening(1, tile, 0);
        let mut steps = Vec::new();
        let mut last = 0.0f32;
        for k in 1..=40u64 {
            cold.surface(false);
            warm.surface(true);
            let done = cold.advance(k * PERIOD);
            warm.advance(k * PERIOD);
            assert_eq!(cold.p, warm.p, "the face grows on the designed curve");
            assert!(!done, "it waits whole for the app");
            steps.push(cold.p - last);
            last = cold.p;
        }
        // through FACE_ONLY without a stop: every step until it is nearly there moves it on
        let through = steps.iter().take_while(|_| true).position(|&s| s <= 0.0).unwrap_or(steps.len());
        assert!(cold.p == 1.0 && through >= 10, "{steps:?}");
        assert!(!cold.shows_app(), "the face, not the app, fills the glass");
        // the app draws: its face fades from FACE_ONLY's cover, on a spring from rest
        cold.surface(true);
        assert!((cold.cover_p() - FACE_ONLY).abs() < 1e-6);
        let mut was = cold.cover_p();
        let mut first = None;
        let mut n = 0;
        for k in 41..100u64 {
            n += 1;
            let done = cold.advance(k * PERIOD);
            let c = cold.cover_p();
            assert!(c >= was - 1e-6, "the face only fades: {was} then {c}");
            first.get_or_insert(c - was);
            was = c;
            if done {
                break;
            }
        }
        assert!(first.unwrap() < 0.05, "from rest: {first:?}");
        assert!(cold.shows_app() && n <= 20, "faded within a third of a second: {n} frames");
        // an app that draws before the face has grown that far needs no fade of its own
        let mut m = Motion::opening(1, tile, 0);
        m.surface(false);
        m.advance(PERIOD);
        assert!(m.p < FACE_ONLY);
        m.surface(true);
        assert_eq!(m.cover_p(), m.p);
    }

    #[test]
    fn the_movement_after_a_release_keeps_a_frame_a_refresh() {
        let tile = Tile { x: 368, y: 1300, w: 328, h: 160 };
        let mut m = Motion::opened(1, tile, 0);
        m.grab(360, 1590, 0);
        // the drag draws on its own grid, from its first frame
        m.moved(360, 1500, 3_000_000);
        let first = m.frame_at(3_000_000, PERIOD, PERIOD / 8, None);
        m.advance(first);
        m.painted(first, PERIOD, PERIOD / 2);
        // let go 87 ms later, at no particular point of that grid
        m.release(90_300_000);
        let due = m.draw_deadline(90_300_000).unwrap();
        assert_eq!(due, 90_300_000, "drawn at once");
        let at = m.frame_at(due, PERIOD, PERIOD / 8, None);
        assert!(at - due <= PERIOD / 8 + 1, "read where it is shown: {}", at - due);
        m.advance(at);
        m.painted(at, PERIOD, PERIOD / 2);
        let next = m.frame_at(m.draw_deadline(0).unwrap(), PERIOD, PERIOD / 8, None);
        assert_eq!(next - at, PERIOD, "a refresh apart");
    }

    #[test]
    fn frames_are_read_on_the_panels_grid_however_late_the_loop_wakes() {
        // (the spring used to be read whenever the loop reached motion_tick, which wandered by
        // milliseconds from frame to frame)
        let tile = Tile { x: 368, y: 1300, w: 328, h: 160 };
        let budget = PERIOD / 2;
        let least = PERIOD / 4;
        let vsync = 3_000_000;
        let mut steady = Motion::opening(1, tile, 1_000_000);
        let mut jittery = Motion::opening(1, tile, 1_000_000);
        // woken up to 4 ms late (poll_runtime, the touches, the band before motion_tick)
        let jitter = [0u64, 3_100_000, 700_000, 3_900_000, 1_200_000, 2_400_000, 0, 4_000_000];
        let mut shown = Vec::new();
        for k in 0..24usize {
            let due = |m: &Motion| m.draw_deadline(1_000_000).unwrap();
            let (a, b) = (due(&steady), due(&jittery));
            let at_a = steady.frame_at(a, PERIOD, least, Some(vsync));
            let at_b = jittery.frame_at(b + jitter[k % jitter.len()], PERIOD, least, Some(vsync + 7 * PERIOD));
            assert_eq!(at_a, at_b, "frame {k}: the same refresh");
            assert_eq!((at_a - vsync) % PERIOD, 0, "on the panel's refreshes");
            steady.advance(at_a);
            jittery.advance(at_b);
            assert_eq!(steady.p, jittery.p, "frame {k}: the same position");
            steady.painted(at_a, PERIOD, budget);
            jittery.painted(at_b, PERIOD, budget);
            shown.push(at_a);
        }
        assert!(shown.windows(2).all(|w| w[1] - w[0] == PERIOD), "an even period apart: {shown:?}");
        // the next frame is drawn the budget before the refresh after it
        assert_eq!(steady.draw_deadline(0), Some(shown[23] + PERIOD - budget));
        // a frame the loop reaches too late for its refresh is read at the next, still on the grid
        let late = shown[23] + PERIOD - least + 1;
        assert_eq!(steady.frame_at(late, PERIOD, least, None), shown[23] + 2 * PERIOD);
        // Display held the buffer: tried again a millisecond later, for the same refresh
        steady.retry_at(shown[23] + PERIOD - budget);
        assert_eq!(steady.draw_deadline(0), Some(shown[23] + PERIOD - budget + 1_000_000));
        assert_eq!(steady.frame_at(shown[23] + PERIOD - budget + 1_000_000, PERIOD, least, None), shown[23] + PERIOD);
        // the first frame of an open already moves: it is read at the refresh it is shown on
        let mut m = Motion::opening(1, tile, 10_000_000);
        let at = m.frame_at(10_000_000, PERIOD, least, Some(vsync));
        assert!(at >= 10_000_000 + least && at < 10_000_000 + least + PERIOD);
        m.advance(at);
        assert!(m.p > 0.0);
    }
    #[test]
    fn first_move_and_velocity_survive_release() {
        let mut m = opened();
        m.grab(359, 1590, 0);
        m.moved(359, 1584, 1_000_000);
        assert_eq!(m.p, 1.0);
        m.moved(359, 1580, 2_000_000);
        // the app's foot is under the finger: 2 rows past the slop
        assert!((m.tile.rise_at(m.p) - 2.0).abs() < 0.05, "rise {}", m.tile.rise_at(m.p));
        m.moved(359, 1460, 16_000_000);
        assert!((m.tile.rise_at(m.p) - 122.0).abs() < 0.05);
        m.release(18_000_000);
        assert_eq!(m.goal, 0.0);
        // it goes on at the finger's speed and lands in the tile
        let mut last = m.p;
        for i in 1..90 {
            m.advance(18_000_000 + i * 16_666_667);
            assert!(m.p <= last + 0.02, "no swing back up: {} after {}", m.p, last);
            last = m.p;
        }
        assert_eq!(m.p, 0.0);
    }
    #[test]
    fn frame_deadlines_do_not_drift_to_the_service_poll() {
        // (the grid is now the panel's refreshes, a frame drawn the budget before each)
        let mut m = opened();
        let (period, budget) = (16_666_667, 8_000_000);
        assert_eq!(m.draw_deadline(0), Some(0));
        let at = m.frame_at(0, period, 4_000_000, Some(period));
        assert_eq!(at, period);
        m.painted(at, period, budget);
        assert_eq!(m.draw_deadline(16_000_000), Some(2 * period - budget));
        // woken a millisecond late: the same refresh, and the next wake stays on the grid
        let at = m.frame_at(2 * period - budget + 1_000_000, period, 4_000_000, None);
        assert_eq!(at, 2 * period);
        m.painted(at, period, budget);
        assert_eq!(m.draw_deadline(0), Some(3 * period - budget));
        // woken frames late: the next refresh it can make
        let at = m.frame_at(4 * period + 500_000, period, 4_000_000, None);
        assert_eq!(at, 5 * period);
        m.painted(at, period, budget);
        assert_eq!(m.draw_deadline(0), Some(6 * period - budget));
    }

    #[test]
    fn an_app_closing_that_is_opened_again_turns_back_without_a_jump() {
        for tile in TILES {
            let mut m = Motion::opened(1, tile, 0);
            let at = swipe(&mut m, 10, 12, 16_666_667);
            assert_eq!(m.goal, 0.0);
            // two frames into the close, its tile is tapped
            let mut t = at;
            let mut ps = vec![m.p];
            for _ in 0..2 {
                t += PERIOD;
                m.advance(t);
                ps.push(m.p);
            }
            assert!(m.p > 0.0 && m.p < 1.0, "{ps:?}");
            let speed = (ps[2] - ps[1]) / (PERIOD as f32 * 1e-9);
            m.retarget(1.0, false, t);
            assert_eq!((m.goal, m.went_back(), m.landed()), (1.0, false, false));
            // it goes on the way it was going for a moment, turning, never jumping
            t += PERIOD;
            m.advance(t);
            let first = m.p - ps[2];
            assert!(first.abs() <= speed.abs() * PERIOD as f32 * 1e-9 * 1.2 + 1e-3, "no jump: {first} after a speed of {speed}");
            assert!(first < 0.0 || speed >= 0.0, "it keeps its speed: {first} after {speed}");
            let fr = frames(&mut m, t);
            assert_eq!(fr.last().unwrap().0, 1.0, "it opens again: {fr:?}");
            assert!(fr.iter().all(|&(p, _)| p >= 0.0 && p <= 1.0), "{fr:?}");
            assert!(m.shows_app());
        }
    }

    #[test]
    fn a_turn_between_frames_starts_from_the_last_frames_time() {
        // A frame is read at the refresh it is shown on, ahead of the loop's clock: a turn
        // (`home`, the band held, the tile tapped again) taken before that refresh starts the
        // new spring from it, exactly as a turn taken at that refresh would.
        let tile = TILES[2];
        let shown = 5 * PERIOD;
        let mut a = Motion::opening(1, tile, 0);
        a.advance(shown);
        let mut b = a;
        a.retarget(0.0, true, shown - 12_000_000);
        b.retarget(0.0, true, shown);
        for k in 1..=4u64 {
            a.advance(shown + k * PERIOD);
            b.advance(shown + k * PERIOD);
            assert_eq!(a.p, b.p, "frame {k}");
        }
    }

    #[test]
    fn a_band_hold_closes_on_the_close_spring_into_the_tile() {
        for tile in TILES {
            let mut m = Motion::closing(1, tile, 0);
            assert!(m.goal == 0.0 && m.p == 1.0 && !m.shows_app());
            let fr = frames(&mut m, 0);
            assert!(m.landed() && fr.iter().all(|&(p, _)| p >= 0.0), "{fr:?}");
            // from rest: the first frame barely moves
            assert!(1.0 - fr[0].0 < 0.05, "{fr:?}");
            assert!(fr.len() <= 36, "{} frames", fr.len());
            assert!((NUDGE_LEAST..=NUDGE_MOST).contains(&m.nudge()));
        }
        // an opening caught by it turns back from where it is, at its speed
        let mut m = Motion::opening(1, TILES[1], 0);
        for k in 1..=5u64 {
            m.advance(k * PERIOD);
        }
        let (p, was) = (m.p, m.velocity());
        assert!(was > 0.0);
        m.retarget(0.0, true, 5 * PERIOD);
        m.advance(6 * PERIOD);
        assert!(m.p > p, "still going up a moment: {p} then {}", m.p);
        let fr = frames(&mut m, 6 * PERIOD);
        assert!(m.landed(), "{fr:?}");
    }

    #[test]
    fn the_cut_edges_never_step_against_the_way_they_move() {
        // each edge is its true place rounded, so it never steps back a pixel while the true
        // edge moves on (the right edge was round(x) + round(w))
        for tile in TILES.iter().copied().chain([Tile::fallback()]) {
            let right = |p: f32| tile.x as f32 * (1.0 - p) + W as f32 * (tile.w as f32 / W as f32 + (1.0 - tile.w as f32 / W as f32) * p);
            let mut was = tile.at(0.0);
            assert_eq!((was.x, was.y, was.w, was.h), (tile.x, tile.y, tile.w, tile.h));
            for k in 1..=2000 {
                let (p0, p) = ((k - 1) as f32 / 2000.0, k as f32 / 2000.0);
                let r = tile.at(p);
                assert!(r.x <= was.x && r.y.abs() <= was.y.abs(), "the top left goes to the glass's corner: {k}");
                assert!(((r.x + r.w) - was.x - was.w) as f32 * (right(p) - right(p0)) >= 0.0, "the right edge: {k}");
                assert!(((r.y + r.h) - was.y - was.h) as f32 * (tile.foot_at(p) - tile.foot_at(p0)) >= 0.0, "the foot: {k}");
                assert!(((r.y + r.h) as f32 - tile.foot_at(p)).abs() <= 0.5 + 1e-3, "the foot where it is: {k}");
                was = r;
            }
            assert_eq!((was.x, was.y, was.w, was.h), (0, 0, W, H));
        }
    }

    #[test]
    fn the_cut_is_never_rounder_than_the_glass() {
        assert_eq!(SCREEN_CORNER, 48);
        for tile in TILES.iter().copied().chain([Tile::fallback()]) {
            let mut was = 0;
            for k in 0..=1000 {
                let p = k as f32 / 1000.0;
                let c = tile.cut_corner(tile.at(p), p, 16);
                if p < 0.999 {
                    assert!((16..=SCREEN_CORNER).contains(&c) && c >= was, "{p}: {c}");
                    was = c;
                } else {
                    assert_eq!(c, 0);
                }
            }
        }
        // a small tile keeps its own corner
        let t = Tile { x: 24, y: 160, w: 672, h: 330 };
        assert_eq!(t.cut_corner(t.at(0.0), 0.0, 16), 16);
    }

    #[test]
    fn a_batch_of_touches_is_spread_back_at_the_controllers_pace() {
        assert_eq!(report_time(0, 100_000_000, 0, 1), 100_000_000);
        // three reports waiting behind a frame: 4 ms apart, the last now
        let t: Vec<u64> = (0..3).map(|k| report_time(80_000_000, 100_000_000, k, 3)).collect();
        assert_eq!(t, [92_000_000, 96_000_000, 100_000_000]);
        // never before the batch before
        let t: Vec<u64> = (0..4).map(|k| report_time(98_000_000, 100_000_000, k, 4)).collect();
        assert!(t[0] > 98_000_000 && t.windows(2).all(|w| w[0] < w[1]) && t[3] == 100_000_000, "{t:?}");
        // a finger going up 3750 px a second, reported every 4 ms, read three at a time every
        // 12 ms (the loop drawing meanwhile): its speed is the finger's, not a third more
        let speed = |spread: bool| {
            let mut m = opened();
            m.grab(360, 1590, 0);
            let mut y = 1590;
            for batch in 1..=6u64 {
                let now = batch * 12_000_000;
                for k in 0..3 {
                    y -= 15;
                    m.moved(360, y, if spread { report_time(now - 12_000_000, now, k, 3) } else { now });
                }
            }
            m.contact.unwrap().velocity()
        };
        assert!((speed(true) + 3750.0).abs() < 50.0, "{}", speed(true));
        assert!((speed(false) + 3750.0).abs() > 500.0, "(read at once: {})", speed(false));
    }

    #[test]
    fn diagonal_recognition_never_adds_travel() {
        let mut m = opened();
        m.grab(359, 1580, 0);
        m.moved(365, 1574, 10_000_000);
        assert!(m.dragging());
        assert_eq!(m.p, 1.0);
        m.moved(365, 1571, 14_000_000);
        assert!((m.tile.rise_at(m.p) - 3.0).abs() < 0.05);
    }

    #[test]
    fn crossing_slop_horizontally_refuses_the_gesture() {
        let mut m = opened();
        m.grab(359, 1580, 0);
        m.moved(377, 1578, 10_000_000);
        m.moved(377, 1100, 30_000_000);
        m.release(40_000_000);
        assert_eq!(m.p, 1.0);
        assert_eq!(m.goal, 1.0);
    }

    #[test]
    fn a_paused_short_drag_returns_to_the_app() {
        let mut m = opened();
        m.grab(359, 1590, 0);
        m.moved(359, 1500, 20_000_000);
        m.release(220_000_000);
        assert_eq!(m.goal, 1.0);
        for i in 1..90 {
            m.advance(220_000_000 + i * 16_666_667);
        }
        assert_eq!(m.p, 1.0);
    }
    #[test]
    fn a_tap_in_the_edge_strip_is_the_apps() {
        // a key in the keyboard's bottom padding: down and up without leaving the slop
        let mut m = opened();
        m.grab(300, 1580, 0);
        m.moved(302, 1582, 8_000_000);
        assert_eq!(m.pending_origin(), Some((300, 1580)));
        m.release(16_000_000);
        assert!(!m.has_contact() && m.goal == 1.0 && m.shows_app());
    }
    #[test]
    fn a_drag_sideways_or_down_from_the_edge_is_the_apps() {
        for (x, y) in [(330, 1585), (300, 1599)] {
            let mut m = opened();
            m.grab(300, 1580, 0);
            m.moved(x, y, 16_000_000);
            assert!(!m.dragging());
            assert_eq!(m.let_go(), Some((300, 1580)));
            assert!(!m.has_contact() && m.shows_app());
        }
        // up is the Home gesture, and it is not let go
        let mut m = opened();
        m.grab(300, 1580, 0);
        m.moved(300, 1560, 16_000_000);
        assert!(m.dragging() && m.let_go().is_none() && !m.shows_app());
    }
    #[test]
    fn a_short_flick_up_closes_and_a_slow_short_drag_does_not() {
        // 60 px up in 80 ms (750 px a second): closes
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=8u64 {
            m.moved(360, 1590 - (k as i32) * 8, k * 10_000_000);
        }
        m.release(80_000_000);
        assert_eq!(m.goal, 0.0, "a flick closes");
        // 40 px up over a second: goes back
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=20u64 {
            m.moved(360, 1590 - (k as i32) * 2, k * 50_000_000);
        }
        m.release(1_000_000_000);
        assert_eq!(m.goal, 1.0, "a slow short drag goes back");
    }
    #[test]
    fn the_app_follows_the_finger_one_to_one_wherever_its_tile_is() {
        for tile in [Tile { x: 24, y: 160, w: 672, h: 330 }, Tile { x: 368, y: 1300, w: 328, h: 160 }, Tile::fallback()] {
            let mut m = Motion::opened(1, tile, 0);
            m.grab(360, 1590, 0);
            m.moved(360, 1582, 8_000_000);
            for (k, y) in [1500, 1300, 1000, 700].iter().enumerate() {
                m.moved(360, *y, 16_000_000 * (k as u64 + 2));
                let rise = m.tile.rise_at(m.p);
                let want = (1582 - y) as f32;
                // a tile high on Home: its foot reaches where the finger is; one low on Home is
                // reached once the app is that small
                assert!((rise - want).abs() < 0.5 || m.p <= 0.0201, "tile {:?}: rise {rise} for {want}", (tile.y, tile.h));
            }
        }
    }
    #[test]
    fn a_thumbs_swipe_that_slows_before_it_lifts_closes() {
        // 140 logical px in 300 ms, easing out to a stop: closes
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=37u64 {
            let f = k as f32 / 37.0;
            let f = 1.0 - (1.0 - f) * (1.0 - f);
            m.moved(360, 1590 - (280.0 * f) as i32, k * 8_000_000);
        }
        m.release(380_000_000);
        assert_eq!(m.goal, 0.0);
        // up, then back down on the way out: stays
        let mut m = opened();
        m.grab(360, 1590, 0);
        for (k, y) in [1560, 1480, 1400, 1380, 1420, 1470].iter().enumerate() {
            m.moved(360, *y, 16_000_000 * (k as u64 + 1));
        }
        m.release(110_000_000);
        assert_eq!(m.goal, 1.0);
    }
    #[test]
    fn a_swipe_can_begin_34_points_above_the_bottom() {
        assert_eq!(EDGE, 112);
    }

    /// A swipe up from the foot: `steps` moves of `dy` device px, `dt` ns apart, then let go.
    fn swipe(m: &mut Motion, steps: u64, dy: i32, dt: u64) -> u64 {
        m.grab(360, 1590, 0);
        for k in 1..=steps {
            m.moved(360, 1590 - k as i32 * dy, k * dt);
        }
        let at = steps * dt + 4_000_000;
        m.release(at);
        at
    }
    /// Frames of 60 a second from `from` until the movement is over: each p, and whether the
    /// frame was the last.
    fn frames(m: &mut Motion, from: u64) -> Vec<(f32, bool)> {
        let mut out = Vec::new();
        for i in 1..200u64 {
            let done = m.advance(from + i * 16_666_667);
            out.push((m.p, done));
            if done {
                break;
            }
        }
        out
    }
    const TILES: [Tile; 4] = [
        // a full tile at the top, a half one in the middle, a quarter (a row) at the foot, and
        // a half one scrolled half under the top of the glass
        Tile { x: 24, y: 160, w: 672, h: 330 },
        Tile { x: 24, y: 700, w: 328, h: 330 },
        Tile { x: 368, y: 1300, w: 328, h: 160 },
        Tile { x: 368, y: -120, w: 328, h: 330 },
    ];
    #[test]
    fn the_app_lands_exactly_in_its_tile_and_never_past_it() {
        for tile in TILES {
            for (steps, dy, dt) in [(4u64, 60, 12_000_000u64), (20, 14, 16_000_000), (40, 12, 30_000_000)] {
                let mut m = Motion::opened(1, tile, 0);
                let at = swipe(&mut m, steps, dy, dt);
                assert_eq!(m.goal, 0.0);
                let fr = frames(&mut m, at);
                let (last, done) = *fr.last().unwrap();
                assert!(done && last == 0.0 && m.landed(), "lands: {fr:?}");
                assert!(fr.iter().all(|&(p, _)| p >= 0.0), "never smaller than its tile: {fr:?}");
                // the frame it lands on is the first at its tile
                assert_eq!(fr.iter().position(|&(p, _)| p == 0.0), Some(fr.len() - 1));
                let r = tile.at(m.p);
                assert_eq!((r.x, r.y, r.w, r.h), (tile.x, tile.y, tile.w, tile.h), "its exact place");
                // a close takes about as long as iPhone's: under half a second from the release
                assert!(fr.len() <= 30, "{} frames", fr.len());
            }
        }
    }
    #[test]
    fn a_close_keeps_the_fingers_speed_without_a_jump() {
        for tile in TILES {
            let mut m = Motion::opened(1, tile, 0);
            m.grab(360, 1590, 0);
            let mut last = m.p;
            let mut step = 0.0f32;
            for k in 1..=10u64 {
                m.moved(360, 1590 - k as i32 * 30, k * 16_666_667);
                step = last - m.p;
                last = m.p;
            }
            m.release(10 * 16_666_667 + 2_000_000);
            m.advance(11 * 16_666_667);
            let first = last - m.p;
            assert!(first > 0.0 && first < step * 2.0 + 0.01, "the first frame after the release goes on as the finger did: {first} after {step}");
        }
    }
    #[test]
    fn the_tile_gives_way_a_few_percent() {
        for tile in TILES {
            for (steps, dy, dt) in [(4u64, 60, 12_000_000u64), (40, 12, 30_000_000)] {
                let mut m = Motion::opened(1, tile, 0);
                let at = swipe(&mut m, steps, dy, dt);
                frames(&mut m, at);
                let n = m.nudge();
                assert!((NUDGE_LEAST..=NUDGE_MOST).contains(&n), "{n}");
            }
        }
        // before it has landed there is nothing to give way to
        assert!(!opened().landed());
    }
    #[test]
    fn a_cancelled_swipe_glides_back_without_a_jump_or_a_swing() {
        for tile in TILES {
            // up, then back down before the finger lifts
            let mut m = Motion::opened(1, tile, 0);
            m.grab(360, 1590, 0);
            let ys = [1560, 1480, 1380, 1300, 1340, 1420, 1500];
            let mut step = 0.0f32;
            for (k, y) in ys.iter().enumerate() {
                let was = m.p;
                m.moved(360, *y, 16_666_667 * (k as u64 + 1));
                step = m.p - was;
            }
            let at = 16_666_667 * ys.len() as u64 + 3_000_000;
            let before = m.p;
            m.release(at);
            assert_eq!(m.goal, 1.0);
            assert!(m.went_back());
            let fr = frames(&mut m, at);
            // no jump: the first frame goes on at about the finger's last step, no further
            assert!(fr[0].0 - before <= step * 1.3 + 0.005, "no jump: {before} then {} (the finger's step {step})", fr[0].0);
            let mut was = before;
            for &(p, _) in &fr {
                assert!(p >= was - 1e-6 && p <= 1.0, "straight back, never past the glass: {fr:?}");
                was = p;
            }
            assert_eq!(fr.last().unwrap().0, 1.0);
            assert!(fr.len() <= 30, "back within half a second: {}", fr.len());
            assert!(m.shows_app());
            // a short slow drag goes back the same way
            let mut m = Motion::opened(1, tile, 0);
            m.grab(360, 1590, 0);
            for k in 1..=20u64 {
                m.moved(360, 1590 - (k as i32) * 2, k * 50_000_000);
            }
            m.release(1_000_000_000);
            assert_eq!(m.goal, 1.0);
            let fr = frames(&mut m, 1_000_000_000);
            assert!(fr.iter().all(|&(p, _)| p <= 1.0) && fr.last().unwrap().0 == 1.0);
        }
    }
    #[test]
    fn a_flick_past_a_low_tile_keeps_its_speed_and_lands_at_once() {
        // the finger rises above the foot of a row low on Home: the app is at its smallest
        // (0.02) under it, and the flick's speed must not be lost there
        let tile = TILES[2];
        let mut m = Motion::opened(1, tile, 0);
        let at = swipe(&mut m, 4, 60, 12_000_000);
        assert!(m.p <= SMALLEST + 1e-4 && m.goal == 0.0, "{}", m.p);
        let fr = frames(&mut m, at);
        assert!(fr.len() <= 5 && m.landed(), "a flick lands within five frames: {fr:?}");
        // easing in: each frame a smaller step than the last, the first no jump from rest
        let mut was = m.tile.at(SMALLEST).y;
        let mut last_step = i32::MAX;
        for &(p, _) in &fr {
            assert!(p >= 0.0);
            let y = m.tile.at(p).y;
            assert!(y - was <= last_step && y - was <= 14, "{fr:?}");
            last_step = y - was;
            was = y;
        }
        // held still there and let go, it settles into the tile from rest, never past it
        let mut m = Motion::opened(1, tile, 0);
        m.grab(360, 1590, 0);
        for k in 1..=10u64 {
            m.moved(360, 1590 - k as i32 * 40, k * 16_666_667);
        }
        m.release(10 * 16_666_667 + 400_000_000);
        let fr = frames(&mut m, 10 * 16_666_667 + 400_000_000);
        assert!(m.landed() && fr.iter().all(|&(p, _)| p >= 0.0 && p <= SMALLEST));
        assert!(fr[0].0 > SMALLEST * 0.9, "from rest: {fr:?}");
    }
    #[test]
    fn a_swipe_that_pushes_the_app_down_comes_back_up_to_its_place() {
        let mut m = opened();
        m.grab(360, 1560, 0);
        m.moved(360, 1540, 10_000_000);
        m.moved(360, 1599, 30_000_000);
        assert!(m.p > 1.0);
        m.release(60_000_000);
        let fr = frames(&mut m, 60_000_000);
        assert!(fr.iter().all(|&(p, _)| p >= 1.0), "{fr:?}");
        assert_eq!(fr.last().unwrap().0, 1.0);
    }
    #[test]
    fn the_springs_are_iphones_by_where_the_tile_stands() {
        let top = Tile { x: 24, y: 0, w: 160, h: 0 + 2 };
        let s = Tile { y: -1, h: 2, ..top }.close_spring();
        assert!((s.response - 0.45).abs() < 0.01 && (s.damping_ratio - 0.80).abs() < 0.01);
        let s = Tile { y: H - 1, h: 2, ..top }.close_spring();
        assert!((s.response - 0.55).abs() < 0.01 && (s.damping_ratio - 0.86).abs() < 0.01);
        assert!((Tile { y: H / 2 - 1, h: 2, ..top }.back_spring().response - 0.30).abs() < 0.01);
        assert!((Tile { y: -1, h: 2, ..top }.back_spring().response - 0.34).abs() < 0.01);
    }
    #[test]
    fn the_spring_matches_its_equation_at_every_damping() {
        // against a fine numerical integration of x'' = -w^2 x - 2 z w x'
        for z in [0.8f32, 1.0, 1.1] {
            let s = tokens::Spring { response: 0.4, damping_ratio: z, stiffness: 0.0, damping: 0.0 };
            let w = core::f32::consts::TAU / s.response;
            let (mut x, mut v) = (1.0f64, -3.0f64);
            let dt = 1e-5f64;
            for i in 1..=30_000 {
                let a = -(w as f64).powi(2) * x - 2.0 * z as f64 * w as f64 * v;
                v += a * dt;
                x += v * dt;
                if i % 5_000 == 0 {
                    let (p, q) = spring_at(&s, 1.0, -3.0, i as f32 * dt as f32);
                    assert!((p as f64 - x).abs() < 2e-3 && (q as f64 - v).abs() < 2e-2, "z {z} t {}: {p} {q} vs {x} {v}", i as f64 * dt);
                }
            }
        }
    }
    #[test]
    fn the_tile_home_shows_now_is_the_one_the_app_goes_to() {
        let list = "/apps/notes 24 160 672 330\n/apps/music 368 1300 328 160\n/apps/maps 24 -400 328 330\n/apps/bad 1 2 three 4\n";
        let music = Tile::from_home(list, |p| p == "/apps/music").unwrap();
        assert_eq!((music.x, music.y, music.w, music.h), (368, 1300, 328, 160));
        // scrolled away: not off the glass, to the middle
        assert!(Tile::from_home(list, |p| p == "/apps/maps").is_none());
        assert!(Tile::from_home(list, |p| p == "/apps/bad").is_none());
        assert!(Tile::from_home(list, |p| p == "/apps/compass").is_none());
        assert!(Tile::from_home("", |_| true).is_none());
        assert_eq!(Tile { x: 24, y: 160, w: 672, h: 330 }.centre(), (360, 325));
    }
    #[test]
    fn an_opening_caught_by_the_edge_and_swiped_home_lands_back_in_its_tile() {
        let tile = TILES[1];
        let mut m = Motion::opening(1, tile, 0);
        for k in 1..=6u64 {
            m.advance(k * 16_666_667);
        }
        assert!(m.p > 0.3 && m.p < 1.0 && !m.went_back(), "opening: {}", m.p);
        let t = 7 * 16_666_667;
        m.grab(360, 1590, t);
        for k in 1..=5u64 {
            m.moved(360, 1590 - k as i32 * 50, t + k * 12_000_000);
        }
        m.release(t + 64_000_000);
        assert_eq!(m.goal, 0.0);
        let fr = frames(&mut m, t + 64_000_000);
        assert!(m.landed() && fr.iter().all(|&(p, _)| p >= 0.0));
        // a tap's opening is not a swipe going back
        let mut m = Motion::opening(1, tile, 0);
        frames(&mut m, 0);
        assert!(m.p == 1.0 && !m.went_back() && !m.landed());
    }

    // ---- display-agent-5: the agent's screen left from the bottom edge (os/agent.js `lip`)

    #[test]
    fn the_agents_lip_follows_the_finger_from_where_the_drag_began() {
        let mut m = opened();
        m.grab(360, 1580, 0);
        assert!(m.lip().is_none(), "not a drag yet");
        // up past the slop (8): the Home gesture, and the lip's way counts from the slop on
        m.moved(361, 1570, 8_000_000);
        let mut lip = m.lip().expect("a drag up");
        assert!((lip.way() - (-2.0 / LIP_SPAN)).abs() < 1e-6, "no jump at the slop: {}", lip.way());
        // one to one: a tenth of the span up is p 0.9 (agent.js 1 + dy / span)
        assert!(lip.moved(361, 1572 - 154, 16_000_000));
        assert!((lip.way() + 0.1).abs() < 1e-6, "{}", lip.way());
        assert!(!lip.moved(361, 1572 - 154, 20_000_000), "the same place is no move");
        // (span: the screen less 30 logical px, in device px)
        assert_eq!(LIP_SPAN, 1540.0);
        // a contact that went sideways is not the lip
        let mut m = opened();
        m.grab(360, 1580, 0);
        m.moved(380, 1578, 8_000_000);
        assert!(m.lip().is_none());
    }

    #[test]
    fn the_agents_lip_closes_where_the_throw_would_carry_it_short_of_072() {
        // spring.js project(v, 0.99): v / 1000 · 0.99 / 0.01
        assert!((project(1000.0, 0.99) - 99.0).abs() < 1e-3);
        // at rest: by where it stands
        assert!(Lip::shuts(0.6, 0.0));
        assert!(!Lip::shuts(0.8, 0.0));
        // thrown up from 0.8: 2000 px/s carries it 198 px, 0.13 of the span, past the line
        assert!(Lip::shuts(0.8, -2000.0));
        // thrown back down from 0.65: it goes back
        assert!(!Lip::shuts(0.65, 1500.0));
        // through the finger's own samples: up 20 px every 8 ms (2500 px/s) and let go
        let flick = |hold: u64| {
            let mut m = opened();
            m.grab(360, 1590, 0);
            let mut y = 1590;
            let mut t = 0;
            m.moved(360, y - 10, 4_000_000);
            let mut lip = m.lip().unwrap();
            for _ in 0..12 {
                y -= 20;
                t += 8_000_000;
                lip.moved(360, y, t);
            }
            lip.p = 0.85;
            lip.release(t + hold)
        };
        let (closes, v) = flick(0);
        assert!(closes, "flicked up from 0.85: it closes");
        assert!((v - (-2500.0 / LIP_SPAN)).abs() < 0.15, "the hand's speed in p a second: {v}");
        // the same, held still a tenth of a second before it lifts: no throw, it goes back
        let (closes, v) = flick(100_000_000);
        assert!(!closes && v.abs() < 1e-3, "{closes} {v}");
        // a drag reversed: drawn up, then pushed back down and let go moving down at 0.68: the
        // throw carries it back past the line, it goes back with the hand's (downward) speed
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1580, 4_000_000);
        let mut lip = m.lip().unwrap();
        let (mut y, mut t) = (1580, 4_000_000u64);
        for _ in 0..20 {
            y -= 30;
            t += 8_000_000;
            lip.moved(360, y, t);
        }
        for _ in 0..6 {
            y += 25;
            t += 8_000_000;
            lip.moved(360, y, t);
        }
        lip.p = 0.68;
        let (closes, v) = lip.release(t);
        assert!(!closes && v > 1.5, "pushed back down from 0.68: it goes back ({closes} {v})");
        // a move along the edge only is no change of its way (device.rs keeps its sample)
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1580, 4_000_000);
        let mut lip = m.lip().unwrap();
        assert!(!lip.moved(370, 1580, 8_000_000));
        assert!(lip.moved(370, 1560, 12_000_000));
    }

    #[test]
    fn the_agents_screen_let_go_short_is_known_on_its_way_back() {
        // on 'sheet' (0.42 s, critically damped) from 0.75 at rest: 1 − 0.25 e^(−wt)(1 + wt)
        let t = Lip::back_after(0.75, 0.0, 0.865).unwrap();
        let w = core::f32::consts::TAU / 0.42;
        let at = |t: f32| 1.0 - 0.25 * (-w * t).exp() * (1.0 + w * t);
        assert!(at(t) >= 0.865 && at(t - 0.001) < 0.865, "{t}");
        assert!((0.09..0.12).contains(&t), "about a tenth of a second: {t}");
        // thrown up it gets there sooner; already there: at once
        assert!(Lip::back_after(0.75, 2.0, 0.865).unwrap() < t);
        assert_eq!(Lip::back_after(0.9, 0.0, 0.865), Some(0.0));
        // thrown down hard it still comes back (critically damped, from below 0.02 it does)
        assert!(Lip::back_after(0.75, -5.0, 0.865).is_some());
    }
}
