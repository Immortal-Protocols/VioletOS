//! Native implementation of Faceplate 0.12's bottom-edge Home gesture.
//! The reference recognizer is src/motion/gesture.js and the transition is os/shell.js.
#[allow(dead_code)]
#[path = "../../system/compositor/motion_math.rs"]
mod math;
#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
use tokens::{gesture, layout};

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
/// The tau of the glide from `d` (where it is, less where it goes) with the hand's `speed`
/// (p a second; 0 when nothing threw it): the base tau, shortened when the hand is faster
/// than the curve begins, never under glide::LEAST (Faceplate round 27, `glideTo()`).
fn glide_tau(d: f32, speed: f32, opening: bool) -> f32 {
    let base = if opening { tokens::glide::OPEN } else { tokens::glide::CLOSE };
    let way = -d;
    let along = if way >= 0.0 { speed } else { -speed };
    let way = way.abs();
    if way <= f32::EPSILON || along <= way / base {
        return base;
    }
    (way / along).clamp(tokens::glide::LEAST, base)
}
// The Home edge sets a 4 logical-pixel slop in os/shell.js.
const SLOP: i32 = (4.0 * tokens::device::HANDSET.scale) as i32;
const PRECISION: f32 = 0.0015;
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
        let per_row = self.tile.p_for_rise(rise + 1.0) - self.tile.p_for_rise(rise);
        self.initial_velocity = -speed * per_row;
        // Where the throw would end with the deceleration of a scroll, a flick upward, or a
        // rise of a tenth of the screen: it closes, unless the finger is coming back down
        let projected = self.tile.p_for_rise(rise - speed * CARRY);
        let flick = speed < -FLICK && self.p < 0.985;
        let returning = speed > RETURNING;
        let far = rise >= FAR;
        let _ = gesture::DECELERATION;
        self.goal = if !returning && (far || flick || projected < 0.8) { 0.0 } else { 1.0 };
        self.elapsed = 0.0;
        self.stepped = now;
        self.dirty = true;
    }

    pub fn advance(&mut self, now: u64) -> bool {
        if self.dragging() {
            return false;
        }
        self.elapsed += (now.saturating_sub(self.stepped) as f32 * 1e-9).min(0.064);
        self.stepped = now;
        // Round 27: one movement for everything that opens or closes, x(t) = 1 - e^(-t / tau),
        // tau glide::OPEN (0.085 s) opening and glide::CLOSE (0.07 s) closing; let go by a
        // hand faster than the curve begins (the way / tau), tau is shortened to way / speed,
        // never under glide::LEAST. Full speed at the first frame, never past its place.
        let t = self.elapsed;
        let d = self.initial - self.goal;
        let tau = glide_tau(d, self.initial_velocity, self.goal == 1.0);
        let e = math::expf(-t / tau);
        let (position, velocity) = (d * e, -d * e / tau);
        // (closing, the movement has landed once the app is a hundredth of its height from its
        // tile and slow: the rest of the spring's tail is not seen, and Home is shown sooner)
        let landed = self.goal == 0.0 && position.abs() < 0.01 && velocity.abs() < 0.3;
        let done = landed || (position.abs() < PRECISION && velocity.abs() < PRECISION * 20.0);
        let p = if done {
            self.goal
        } else {
            self.goal + position
        };
        self.dirty |= self.p != p;
        self.p = p;
        // A finger waiting to cross the edge slop still owns its contact when the app settles.
        done && !self.has_contact()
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
        // round 27's glide: full speed from the first frame, 1 - e^(-0.016 / 0.085)
        let want = 1.0 - (-0.016f32 / tokens::glide::OPEN).exp();
        assert!((m.p - want).abs() < 0.01, "p {} want {want}", m.p);
    }

    #[test]
    fn opening_and_closing_glide_and_never_pass_their_place() {
        let mut m = Motion::opening(1, Tile::fallback(), 0);
        let mut most: f32 = 0.0;
        let mut t = 0;
        while !m.advance(t) && t < 2_000_000_000 {
            most = most.max(m.p);
            t += 16_666_667;
        }
        assert!(most <= 1.0 && m.p == 1.0);
        // 95 % of the way after three taus (255 ms)
        // (stepped frame by frame: one step takes at most 64 ms, so a stall never jumps)
        let mut m = Motion::opening(1, Tile::fallback(), 0);
        for k in 1..=15 {
            m.advance(k * 17_000_000);
        }
        assert!((m.p - 0.95).abs() < 0.01, "{}", m.p);
        // a fast hand shortens tau, never under LEAST; a slow one leaves it
        assert_eq!(glide_tau(-1.0, 0.5, false), tokens::glide::CLOSE);
        assert!((glide_tau(1.0, -20.0, false) - 0.05).abs() < 1e-6);
        assert_eq!(glide_tau(1.0, -1000.0, false), tokens::glide::LEAST);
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
}
