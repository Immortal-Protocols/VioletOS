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
pub const W: i32 = 720;
pub const H: i32 = 1600;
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
        Self {
            x: round(lerp(self.x as f32, 0.0)),
            y: round(lerp(self.y as f32, 0.0)),
            w: round(W as f32 * scale).max(1),
            h: round(visible * scale).max(1),
        }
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
            contact: None,
            initial: 0.0,
            initial_velocity: 0.0,
            elapsed: 0.0,
            stepped: now,
            released: false,
            at_home: false,
            landing: 0.0,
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

    pub fn wait_for_surface(&mut self, now: u64) {
        self.stepped = now;
    }

    /// The runtime must wake for the next display frame independently of its service poll.
    pub fn draw_deadline(&self, now: u64) -> Option<u64> {
        (!self.dragging() || self.dirty).then_some(self.next_draw.unwrap_or(now))
    }

    /// Keep a steady frame phase even when a frame is late.
    pub fn painted(&mut self, now: u64, period: u64) {
        let due = self.next_draw.unwrap_or(now);
        let periods = now.saturating_sub(due) / period + 1;
        self.next_draw = Some(due + periods * period);
    }

    pub fn retry_at(&mut self, now: u64) {
        self.next_draw = Some(now + 1_000_000);
    }

    pub fn grab(&mut self, x: i32, y: i32, now: u64) {
        self.contact = Some(Contact::new(x, y, now));
    }

    /// The app stands whole in its place: nothing of the movement is drawn (a finger waiting
    /// in the edge strip, before it is the gesture), so the app's own frames reach the screen.
    pub fn shows_app(&self) -> bool {
        self.p >= 1.0 && self.goal == 1.0 && !self.dragging()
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
        self.elapsed += (now.saturating_sub(self.stepped) as f32 * 1e-9).min(0.064);
        self.stepped = now;
        // opening from a tap: the earlier spring (the owner's, 3 December); going home and
        // going back after a swipe: iPhone's
        let spring = if self.goal == 0.0 {
            self.tile.close_spring()
        } else if self.released {
            self.tile.back_spring()
        } else {
            spring::MOVE
        };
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
        // A finger waiting to cross the edge slop still owns its contact when the app settles.
        done && !self.has_contact()
    }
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
    #[test]
    fn a_cold_open_starts_with_the_first_surface_frame() {
        let mut m = Motion::opening(1, Tile::fallback(), 0);
        m.wait_for_surface(2_000_000_000);
        assert!(!m.advance(2_016_000_000));
        assert!(m.p > 0.0 && m.p < 0.1);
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
        let mut m = opened();
        let period = 16_666_667;
        assert_eq!(m.draw_deadline(0), Some(0));
        m.painted(0, period);
        assert_eq!(m.draw_deadline(16_000_000), Some(period));
        m.painted(period + 1_000_000, period);
        assert_eq!(m.draw_deadline(period + 1_000_000), Some(2 * period));
        m.painted(4 * period + 500_000, period);
        assert_eq!(m.draw_deadline(4 * period + 500_000), Some(5 * period));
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
}
