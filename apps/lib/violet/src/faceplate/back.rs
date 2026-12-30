//! The swipe back from the left edge, as iOS's interactive pop (faceplate os/pane.js ›
//! backStats; the numbers in `interactions::swipe_back`, measured on the iOS 27 simulator and
//! read out of UIKitCore: -[_UINavigationInteractiveTransitionBase
//! popGesture:withRemainingDuration:shouldPopWithVelocity:] and _updateStatistics).
//!
//! The owner (9 Dec): "swiping towards right at the left edge is not responsive enough, you have
//! to move your thumb a long way for it to not snap back". It was a 20 px strip, and a page let
//! go left only if where it was plus 0.099 s of its speed passed half the width. iOS starts in a
//! strip a tenth of the width wide (36 on 360), looks 0.35 s ahead (3.5 times as far) and counts
//! the finger's acceleration, leaves past 187.5 px (half the width at most), and throws a quick
//! flick 4.25 times as fast.
//!
//! **27 December.** "Swiping back left right still not butter, REA Apple iOS please." Measured again on iOS 27, picture by picture (a navigation controller of
//! our own in the simulator, its layers read at every refresh), against ours. When a page goes, and how it goes on, was the same. Three things were not. Its
//! page goes as even as the pictures come, because it is not where the last touch was but goes after the finger (`Follow`; `Tracker::at`). It is a card: it
//! keeps the glass's own round corners while it is on its way, and throws one wide, very soft shadow (`lay`). And every picture is in step with the panel
//! (crate::frame).
use super::interactions::{push, swipe_back as sb};
use super::spring::{rubberband, Tracker};
use super::{dark, studio::GLASS, tokens::gesture, SCALE};
use crate::{corner, Rect};
use std::{sync::OnceLock, time::Instant};

/// The strip at the left edge a swipe back starts in, logical px (36 on 360).
pub fn edge() -> f32 {
    sb::EDGE * super::parts::W
}

/// Whether a finger that came down at column `x` and has gone (`dx`, `dy`) means to swipe the page back: None as long as it is not clear. From the
/// edge it does once it goes more across than up or down; anywhere else on the page it has to go a little further, and nearly level: what
/// scrolls there scrolls, and what is pressed is pressed.
pub fn means(x: f32, dx: f32, dy: f32) -> Option<bool> {
    let far = dx.hypot(dy);
    if x < edge() {
        return (far > sb::SLOP).then(|| dx > dy.abs());
    }
    if far <= sb::SLOP {
        return None;
    }
    if dx <= dy.abs() * LEVEL {
        return Some(false);
    }
    (dx > FURTHER).then_some(true)
}
/// A finger that is clearly across from where it came down, to either side, presses nothing in a list, also on a page that lies on no other: whoever swipes back once more than there are pages
/// does not mean the row the finger happens to be on. (A list lets go of a key only when the finger goes up or down, so that row was opened.) It may roll on a key by less than that, and
/// it may come back.
pub fn across(dx: f32, dy: f32) -> bool {
    dx.abs() > ROLLS && dx.abs() > dy.abs() * LEVEL
}
const ROLLS: f32 = 32.0;
/// So much further across than up or down, and so far, a finger in the middle of a page has to go.
const LEVEL: f32 = 1.6;
const FURTHER: f32 = 14.0;

/// How far the page is once the finger that has it has gone `dx` (logical px): it goes from where it lay when it is clear that the finger means
/// it (the slop), and takes that little up over the next bit of the way. From then on it is as far as the finger. (It stayed the slop behind it
/// all the way: "super lagging behind", the owner, 26 December.)
pub fn along(dx: f32) -> f32 {
    dx - sb::SLOP * (1.0 - super::spring::smoothstep(sb::SLOP, sb::SLOP + TAKES_UP, dx))
}
const TAKES_UP: f32 = 50.0;

/// So much earlier than a picture's own moment the finger is looked for (µs): nearly always one of its touches has come since, and where it was lies between two.
pub const LOOKS_BACK: u64 = 5_000;
/// What a page is behind the finger when it is clear that it goes with it, it takes up in about three times this (s).
const CATCHES_UP: f32 = 0.040;

/// The touches' clock (µs, `Event::t_us`) at an instant of the pictures' (`frame::time`).
pub fn touch_time(at: Instant) -> u64 {
    static SAME: OnceLock<(Instant, u64)> = OnceLock::new();
    let &(then, us) = SAME.get_or_init(|| (Instant::now(), crate::device::monotonic_us()));
    match at.checked_duration_since(then) {
        Some(since) => us + since.as_micros() as u64,
        None => us.saturating_sub(then.duration_since(at).as_micros() as u64),
    }
}

/// How a page goes with the finger that has it: in every picture it is where the finger was at that picture's moment, and it sets off from where it lay.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follow {
    /// When it began (µs), and how far the finger was ahead of the page then.
    since: u64,
    ahead: f32,
    /// It was caught on its way, and is under the finger already.
    caught: bool,
}
impl Follow {
    /// The finger has gone `dx` when it is clear that the page goes with it (`means`), at `t_us`.
    pub fn begins(dx: f32, t_us: u64) -> Follow {
        Follow { since: t_us, ahead: along(dx), caught: false }
    }
    pub fn caught(t_us: u64) -> Follow {
        Follow { since: t_us, ahead: 0.0, caught: true }
    }
    /// How far it has come in the picture of `now` (logical px), with a finger that came down at column `from`.
    pub fn at(&self, trail: &Tracker, from: f32, now: Instant) -> f32 {
        let t = touch_time(now).saturating_sub(LOOKS_BACK);
        let dx = trail.at(t).map_or(0.0, |p| p.0 - from);
        if self.caught {
            return dx;
        }
        along(dx) - self.ahead * (-(t.saturating_sub(self.since) as f32) / (CATCHES_UP * 1e6)).exp()
    }
    /// The finger rests, and the page is where it is: no picture is wanted before it moves.
    pub fn rests(&self, trail: &Tracker, now: Instant) -> bool {
        let t = touch_time(now).saturating_sub(LOOKS_BACK);
        trail.last().is_none_or(|last| t > last + 26_000) && t > self.since + 5 * (CATCHES_UP * 1e6) as u64
    }
}

/// How wide the shadow is round a page that goes (device px), and how dark at its edge.
const SOFT: usize = (34.0 * SCALE) as usize;
const DARKEST: f32 = 0.085;
/// Black on black neither shadow nor corners are seen: there a fine line runs along the card's edge, as along the top edge's (`dark::EDGE`). A page is dark whose left end is, on the whole.
const NIGHT: u32 = 48;
/// The line is not there while the card lies in its place, and all of it after so far (device px).
const LINE_IN: f32 = 24.0;

/// How far the page under a card gives way (a share of the glass) while so much of it is covered (0 to 1): 0.3 (`push::UNDER`) where all of it is. As the card goes it sets off as fast as that share of it, and comes softly
/// into its place, whatever the card does: one that was let go of leaves the glass at full speed, and what stays does not stop with it. (Until 27 December it kept to that share all the way, and stood still at once out of
/// 11 and 6 pixels a picture.)
pub fn gives_way(covered: f32) -> f32 {
    let c = covered.clamp(0.0, 1.0);
    push::UNDER * c * c * (2.0 - c)
}

/// The same of a page that comes from below (a recording, the player), its upper edge at `split` (device px): a card with the glass's own corners, one soft shadow over it, and the page under it gets darker by as much as is covered. That one stays where it is.
/// (Until 28 December its edge was a straight line without either: nothing said that the one lies over the other.)
pub fn lay_from_below(out: &mut [u32], page: &[u32], under: &[u32], split: f32) {
    let (w, h) = (crate::W, crate::H);
    let split = (split.round().max(0.0) as usize).min(h);
    if split == 0 {
        let all = out.len().min(w * h);
        return out[..all].copy_from_slice(&page[..all]);
    }
    let covered = 1.0 - split as f32 / h as f32;
    let dim = 1.0 - sb::DIM * covered;
    // how much of its light the page under it keeps so far from the card's edge
    let keeps = |away: usize| {
        let k = (1.0 - (away as f32 + 0.5) / SOFT as f32).max(0.0);
        (256.0 * dim * (1.0 - DARKEST * covered * k * k)).round() as u32
    };
    let cut = corner::Cut::new(Rect::new(0, 0, w as i32, h as i32), GLASS * SCALE, corner::CURVE);
    let night = |c: &[u32], y: usize| (0..16).map(|i| c[y.min(h - 1) * w + w * (2 * i + 1) / 32] >> 8 & 0xff).sum::<u32>() / 16 < NIGHT;
    let line = if night(page, 2) && night(under, split.saturating_sub(3)) { (256.0 * dark::EDGE * (split as f32 / LINE_IN).min(1.0)) as u32 } else { 0 };
    for y in 0..split {
        let k = keeps(split - 1 - y);
        if k >= 256 {
            out[y * w..(y + 1) * w].copy_from_slice(&under[y * w..(y + 1) * w]);
        } else {
            out[y * w..(y + 1) * w].iter_mut().zip(&under[y * w..(y + 1) * w]).for_each(|(to, p)| *to = mul(*p, k));
        }
    }
    let near = keeps(0);
    for y in split..h {
        let (row, own) = (y * w, y - split);
        let (from, to) = cut.whole(own as i32);
        let (from, to) = (from.clamp(0, w as i32) as usize, to.clamp(0, w as i32) as usize);
        out[row + from..row + to].copy_from_slice(&page[own * w + from..own * w + to]);
        for x in (0..from).chain(to..w) {
            let a = u32::from(cut.at(x as i32, own as i32));
            out[row + x] = mix(mul(under[row + x], near), mix(page[own * w + x], 0xffff_ffff, line), a + (a >> 7));
        }
        if line > 0 && own == 0 {
            out[row + from..row + to].iter_mut().for_each(|p| *p = mix(*p, 0xffff_ffff, line));
        }
    }
}

/// Two pages that fill the glass, `page` with its left edge at `split` (device px) over the one under it, which gives way (`gives_way`).
///
/// `page` is a card: its corners are the glass's own, so at its place nothing of them is seen, and on its way they are. The one under it is a little darker the
/// more of it is covered, and round the card lies one wide soft shadow; both go as it goes (iOS 27: dimming and shadow have one opacity, 1 less the share it has gone).
/// (Before, its edge was a straight line with a shadow of 9 points: iOS's until 18.) Where both are dark a fine line shows where the card ends.
pub fn lay(out: &mut [u32], page: &[u32], under: &[u32], split: f32) {
    let (w, h) = (crate::W, crate::H);
    let split = (split.round().max(0.0) as usize).min(w);
    if split == 0 {
        return out[..w * h].copy_from_slice(&page[..w * h]);
    }
    let covered = 1.0 - split as f32 / w as f32;
    let shift = (gives_way(covered) * w as f32).round() as usize;
    let body = (256.0 * (1.0 - sb::DIM * covered)).round() as u32;
    // (so far from the card's edge: how much of its light the page under it keeps)
    let mut soft = [0u32; SOFT];
    for (i, f) in soft.iter_mut().enumerate() {
        let k = 1.0 - (i as f32 + 0.5) / SOFT as f32;
        *f = (256.0 * (1.0 - sb::DIM * covered) * (1.0 - DARKEST * covered * k * k)).round() as u32;
    }
    let cut = corner::Cut::new(Rect::new(0, 0, w as i32, h as i32), GLASS * SCALE, corner::CURVE);
    let night = |c: &[u32], x: usize| (0..16).map(|i| c[(h * (2 * i + 1) / 32) * w + x] >> 8 & 0xff).sum::<u32>() / 16 < NIGHT;
    let line = if night(page, 2) && night(under, (shift + split.saturating_sub(3)).min(w - 1)) { (256.0 * dark::EDGE * (split as f32 / LINE_IN).min(1.0)) as u32 } else { 0 };
    for y in 0..h {
        let row = y * w;
        let (out, under) = (&mut out[row..row + w], &under[row + shift..row + w]);
        let whole = cut.whole(y as i32).0 as usize;
        // from here on all of a pixel is the card's, and from here on some of it
        let from = (split + whole).min(w);
        let some = (0..whole).rev().take_while(|&x| cut.at(x as i32, y as i32) > 0).last().map_or(from, |x| (split + x).min(w));
        out[from..].copy_from_slice(&page[row + whole.min(w)..row + whole.min(w) + w - from]);
        // (where the card is not, the page under it: it reaches as far as it has columns, the last of them goes on)
        let last = under.len() - 1;
        let far = some.saturating_sub(SOFT);
        let plain = far.min(last + 1);
        if body < 256 {
            for (d, &p) in out[..plain].iter_mut().zip(&under[..plain]) {
                *d = mul(p, body);
            }
        } else {
            out[..plain].copy_from_slice(&under[..plain]);
        }
        for x in plain..some {
            out[x] = mul(under[x.min(last)], soft.get(some - 1 - x).copied().unwrap_or(body));
        }
        for x in some..from {
            let a = u32::from(cut.at((x - split) as i32, y as i32));
            let a = a + (a >> 7);
            out[x] = mix(mul(under[x.min(last)], soft[0]), mix(page[row + x - split], 0xffff_ffff, line), a);
        }
        if line > 0 && from < w {
            out[from] = mix(out[from], 0xffff_ffff, line);
        }
    }
}
/// `a` as far on its way to `b` as `k` of 256.
#[inline(always)]
fn mix(a: u32, b: u32, k: u32) -> u32 {
    let rb = ((a & 0x00ff_00ff) * (256 - k) + (b & 0x00ff_00ff) * k) >> 8 & 0x00ff_00ff;
    let g = ((a & 0x0000_ff00) * (256 - k) + (b & 0x0000_ff00) * k) >> 8 & 0x0000_ff00;
    0xff00_0000 | rb | g
}

/// The finger that swipes a page back: the page goes with it, one to one (`along`), in every picture where the finger was then (`shown`); the wrong way it resists.
///
/// It may come down anywhere on a page (26 December, the owner: "I wanted this to be universally in place": from a little further in than
/// the edge nothing happened at all). At the edge it is the swipe as soon as it goes across; further in only when it clearly does
/// (`means`), for there it may scroll, or press what is under it. Whoever asks leaves out what takes a finger sideways itself: a slider,
/// a row of phones, a field, the keyboard.
#[derive(Default)]
pub struct Edge {
    pub from: Option<(f32, f32)>,
    pub at: Option<f32>,
    start: f32,
    ox: Option<f32>,
    caught: bool,
    moved: bool,
    /// It is no page that goes back (`Swipe::quiet`): the line is not felt.
    pub(super) quiet: bool,
    follow: Follow,
    pub trail: Tracker,
}

impl Edge {
    pub fn down(x: f32, y: f32, t_us: u64) -> Edge {
        let mut e = Edge { from: Some((x, y)), ..Edge::default() };
        e.trail.start(t_us, x, y);
        e
    }
    /// A page still on its way in, caught where it is drawn.
    pub fn caught(x: f32, y: f32, t_us: u64, at: f32) -> Edge {
        Edge { at: Some(at), start: at, ox: Some(0.0), caught: true, follow: Follow::caught(t_us), ..Edge::down(x, y, t_us) }
    }
    /// Where the page is in the picture of `now` (device px): with the finger, at that picture's own moment (`Follow`). None: no finger has it.
    pub fn shown(&self, now: Instant) -> Option<f32> {
        self.at?;
        Some(Self::given(self.start / SCALE + self.follow.at(&self.trail, self.from?.0, now)))
    }
    /// It rests under the finger: until that moves every picture is the same.
    pub fn rests(&self, now: Instant) -> bool {
        self.follow.rests(&self.trail, now)
    }
    /// (the wrong way it resists)
    fn given(v: f32) -> f32 {
        SCALE * if v < 0.0 { rubberband(v, crate::W as f32 / SCALE) } else { v }
    }
    pub fn follow(&mut self, x: f32, y: f32, t_us: u64) -> Option<f32> {
        let (sx, sy) = self.from?;
        let (dx, dy) = (x - sx, y - sy);
        self.trail.add(t_us, x, y);
        self.moved |= dx.hypot(dy) > gesture::SLOP;
        let ox = match self.ox {
            Some(ox) => ox,
            None => match means(sx, dx, dy) {
                Some(true) => {
                    self.follow = Follow::begins(dx, t_us);
                    *self.ox.insert(gesture::SLOP)
                }
                Some(false) => {
                    self.from = None;
                    return None;
                }
                None => return None,
            },
        };
        // (caught on its way it is under the finger already)
        let next = Self::given(self.start / SCALE + if ox > 0.0 { along(dx) } else { dx });
        if !self.quiet {
            detent(self.at.unwrap_or(self.start), next, crate::W as f32);
        }
        self.at = Some(next);
        self.at
    }
    /// It caught a page on its way and has not moved it since: that was a tap.
    pub fn tapped(&self) -> bool {
        self.caught && !self.moved
    }
    /// Whether the page goes, and how fast. One that goes on speed alone is felt here (`finish`); one that passed the line was as it did (`follow`).
    pub fn release(&self, at: f32) -> (bool, f32) {
        if self.tapped() {
            return (false, 0.0);
        }
        let w = crate::W as f32 / SCALE;
        if self.quiet { release(&self.trail, at / SCALE / w, w) } else { finish(&self.trail, at / SCALE / w, w) }
    }
}

fn threshold() -> f32 {
    (sb::LEAVE / super::parts::W).min(0.5)
}

/// Feel the distance threshold while dragging, in logical or device pixels.
/// Only the finger calls this. A throw or a spring passing the line stays quiet.
pub fn detent(previous: f32, next: f32, width: f32) {
    let line = threshold() * width;
    if (previous > line) != (next > line) {
        super::feel::haptic(if next > line { "press" } else { "tick" });
    }
}

/// Finish a drag that used `detent`. A short flick can pop the page on speed
/// alone. Give it the usual release tick, without repeating a distance detent.
pub fn finish(trail: &Tracker, share: f32, width: f32) -> (bool, f32) {
    let result = release(trail, share, width);
    if result.0 && share <= threshold() {
        super::feel::haptic("tick");
    }
    result
}

/// Let go: whether the page leaves, and the speed it goes with (the tracker's units a second).
/// `share` is where the page's left edge is, as a share of the width; `width` is the width in
/// the tracker's units (logical or device px, whichever the app fed it).
///
/// It leaves when share + V·T passes min(187.5 / width, 0.5) (in logical px), V the finger's speed as it lifts in widths a second; with too few touches to know it, when
/// it is going right at all (or already past the line). Let go while it is still a flick (its mean speed never under 1.5
/// widths a second since it got going), it goes 4.25 times as fast as the finger.
///
/// That is iOS's rule but for two things. iOS has V from the last three touches, and adds how that changes, ½·A·T². Ours come in half points and a little early or late: from three of them V is
/// uneven and A is chance, and of a thousand swipes at one speed, let go at the same place, four hundred left and six hundred came back (27 December). So V comes from a line through the last
/// ones (`Tracker::lifts_at`), and A is left out: that a finger turns back or comes to rest V says too, and that it slows down as it lifts is no wish to stay.
pub fn release(trail: &Tracker, share: f32, width: f32) -> (bool, f32) {
    let w = width.max(1.0);
    let line = threshold();
    let boost = if trail.slowest().is_some_and(|s| s >= sb::FLICK_BELOW * w) { sb::FLICK_BOOST } else { 1.0 };
    match trail.lifts_at() {
        Some(v) => (share + v / w * sb::AHEAD > line, v * boost),
        None => {
            let v = trail.velocity().0;
            (v > 0.0 || share > line, v * boost)
        }
    }
}

/// How many device columns iOS's shadow left of the page takes (9 logical px).
pub const SHADOW_COLUMNS: usize = (sb::shadow::WIDTH * super::SCALE) as usize;

/// The shadow's alpha column by column, outer side first (a straight line from `FROM` to `TO`
/// against the page), in 1/65536: worked out once, when the system is built.
const SHADOW_RAMP: [u32; SHADOW_COLUMNS] = {
    let mut r = [0u32; SHADOW_COLUMNS];
    let mut i = 0;
    while i < SHADOW_COLUMNS {
        let a = sb::shadow::FROM + (sb::shadow::TO - sb::shadow::FROM) * (i as f32 + 0.5) / SHADOW_COLUMNS as f32;
        r[i] = (a * 65536.0) as u32;
        i += 1;
    }
    r
};

/// What iOS lays over the page under one from the right (9 Dec, faceplate os/pane.js and
/// interactions.swipeBack): black at `DIM` × the share still covered, and the shadow left of
/// the page's edge at the share uncovered. Both are straight lines in where the page is. One
/// pass over the uncovered part, a multiply a pixel (a factor in 1/256 for the dimming and one
/// a column for the shadow's band), fused into the copy where the apps copy the page under.
#[derive(Clone, Copy, Debug)]
pub struct Shade {
    /// the dimming's factor (256: none) and the factor of each of the shadow's columns
    body: u32,
    edge: [u32; SHADOW_COLUMNS],
}

impl Shade {
    /// The page's left edge at `split` device px on a screen `w` wide.
    pub fn new(split: usize, w: usize) -> Self {
        let share = (split as f32 / w.max(1) as f32).clamp(0.0, 1.0);
        let keep = 1.0 - sb::DIM * (1.0 - share);
        let body = (256.0 * keep).round() as u32;
        let mut edge = [0u32; SHADOW_COLUMNS];
        let op = (share * 65536.0) as u32;
        for (e, a) in edge.iter_mut().zip(SHADOW_RAMP) {
            // (1 − share·alpha) of what the dimming left, in 1/256
            *e = (body * (65536 - ((op as u64 * a as u64) >> 16) as u32)) >> 16;
        }
        Shade { body, edge }
    }

    /// Nothing to do: the page covers the screen (no part uncovered), or it has gone.
    pub fn none(&self) -> bool {
        self.body >= 256 && self.edge.iter().all(|&e| e >= 256)
    }

    /// The uncovered part of one row (columns 0 to the page's edge), shaded where it stands.
    pub fn row(&self, under: &mut [u32]) {
        let n = under.len();
        let s = n.min(SHADOW_COLUMNS);
        let (body, edge) = under.split_at_mut(n - s);
        if self.body < 256 {
            for p in body {
                *p = mul(*p, self.body);
            }
        }
        for (p, &f) in edge.iter_mut().zip(&self.edge[SHADOW_COLUMNS - s..]) {
            *p = mul(*p, f);
        }
    }

    /// Copy the uncovered part of one row from the page under (`src`) to the screen (`dst`),
    /// shaded on the way: the one pass the copy already was.
    pub fn copy(&self, dst: &mut [u32], src: &[u32]) {
        let n = dst.len().min(src.len());
        let s = n.min(SHADOW_COLUMNS);
        if self.body < 256 {
            for (d, &p) in dst[..n - s].iter_mut().zip(&src[..n - s]) {
                *d = mul(p, self.body);
            }
        } else {
            dst[..n - s].copy_from_slice(&src[..n - s]);
        }
        for ((d, &p), &f) in dst[n - s..n].iter_mut().zip(&src[n - s..n]).zip(&self.edge[SHADOW_COLUMNS - s..]) {
            *d = mul(p, f);
        }
    }
}

/// A pixel's colour times f / 256 (f at most 256), its alpha kept: two multiplies.
#[inline(always)]
fn mul(p: u32, f: u32) -> u32 {
    let rb = (((p & 0x00ff_00ff) * f) >> 8) & 0x00ff_00ff;
    let g = (((p & 0x0000_ff00) * f) >> 8) & 0x0000_ff00;
    (p & 0xff00_0000) | rb | g
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Pictures at sixty a second of a page that goes with a finger, whose touches come some 120 times a second, a little early or late, in whole
    /// pixels: how unlike each other two steps of the page are that follow each other (the mean, px), and how far it is behind the finger at the most.
    fn shown(path: impl Fn(f64) -> f64, every_us: f64, follows: bool) -> (f64, f64) {
        let (t0, us0) = (Instant::now(), touch_time(Instant::now()));
        let (mut trail, mut n, mut seed) = (Tracker::default(), 0u64, 0x2545_f491u32);
        let mut jitter = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed % 1400) - 700.0
        };
        // (when each was made, and when it is there: two milliseconds later)
        let touches: Vec<(f64, f64)> = (0..200).map(|i| (f64::from(i) * every_us + jitter() * 0.3, f64::from(i) * every_us + 2000.0 + jitter())).collect();
        let (mut at, mut behind) = (Vec::new(), 0.0f64);
        for f in 0..45 {
            let now = 30_000.0 + f64::from(f) * 16_667.0;
            while touches[n as usize].1 <= now {
                let made = touches[n as usize].0.max(0.0);
                let x = (path(made / 1e6) * 2.0).round() / 2.0;
                if n == 0 { trail.start(us0 + made as u64, x as f32, 0.0) } else { trail.add(us0 + made as u64, x as f32, 0.0) }
                n += 1;
            }
            let x = if follows {
                Follow::caught(us0).at(&trail, 0.0, t0 + Duration::from_micros(now as u64))
            } else {
                trail.at(u64::MAX).unwrap().0
            };
            behind = behind.max(path(now / 1e6) - f64::from(x));
            at.push(f64::from(x));
        }
        let steps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let of = |i: usize| path((30_000.0 + i as f64 * 16_667.0) / 1e6);
        let own: Vec<f64> = (1..45).map(|i| of(i) - of(i - 1)).collect();
        let unlike = steps.windows(2).zip(own.windows(2)).skip(3).map(|(s, o)| ((s[1] - s[0]) - (o[1] - o[0])).abs()).sum::<f64>() / (steps.len() - 4) as f64;
        (unlike, behind)
    }

    /// A page goes as even as the pictures come: from one to the next it goes on by nearly the same, though the touches do not run in step with them. (Where the last
    /// touch was, a page dragged at 500 points a second went on by four points once and by twelve the next time.)
    /// A page from below is a card as well: its two upper corners are the glass's, the page over it is darker by what is covered and darkest at its edge, and neither is seen where nothing is on its way.
    #[test]
    fn a_page_from_below_is_a_card() {
        let (w, h) = (crate::W, crate::H);
        let (page, under) = (vec![0xffff_ffffu32; w * h], vec![0xffc8_c8c8u32; w * h]);
        let mut out = vec![0u32; w * h];
        lay_from_below(&mut out, &page, &under, 0.0);
        assert!(out == page);
        lay_from_below(&mut out, &page, &under, h as f32);
        assert!(out == under);
        let at = |out: &[u32], x: usize, y: usize| out[y * w + x] & 255;
        let split = 700;
        lay_from_below(&mut out, &page, &under, split as f32);
        // the card: whole in its middle, round at both corners, and as it is further down
        assert_eq!((at(&out, w / 2, split), at(&out, 0, split + 200), at(&out, w - 1, split + 200)), (255, 255, 255));
        assert!(at(&out, 1, split + 1) < 200 && at(&out, w - 2, split + 1) < 200, "its corners are round");
        // over it: darker the nearer, and evenly so
        let column: Vec<u32> = (0..split).map(|y| at(&out, w / 2, y)).collect();
        assert!(column.windows(2).all(|p| p[1] <= p[0] && p[0] - p[1] <= 2) && column[0] < 200 && column[split - 1] < column[0] - 8, "{} to {}", column[0], column[split - 1]);
    }

    #[test]
    fn a_page_goes_with_the_finger_as_even_as_the_pictures_come() {
        for (every, name) in [(8_333.0, "120 a second"), (7_100.0, "141"), (11_000.0, "91"), (14_000.0, "71")] {
            for v in [150.0, 500.0, 1200.0] {
                // (it sets off, goes, and slows down)
                let path = move |t: f64| v * (t - 0.12 * (1.0 - (-t / 0.12).exp()));
                let (even, behind) = shown(path, every, true);
                let (last, late) = shown(path, every, false);
                // (half a point is what a touch is told in)
                if std::env::var("SAYS").is_ok() { println!("{name:>12} touches, {v:>5} pt/s: steps differ by {even:.2} pt (the last touch: {last:.2}), behind {behind:.1} pt ({late:.1})"); }
                assert!(even < 0.35 * last + 0.25, "{name}, {v} a second: {even:.2} after {last:.2}");
                assert!(behind < v * 0.0085 + 1.0, "{name}, {v} a second: {behind:.1} behind, {late:.1} before");
            }
        }
        // one that stops: the page is where it is, two pictures later, and not past it
        let path = |t: f64| 600.0 * t.min(0.4);
        let (t0, us0) = (Instant::now(), touch_time(Instant::now()));
        let mut trail = Tracker::default();
        trail.start(us0, 0.0, 0.0);
        (1..=48).for_each(|i| trail.add(us0 + i * 8_333, path(i as f64 * 0.008_333) as f32, 0.0));
        let f = Follow::caught(us0);
        assert!(!f.rests(&trail, t0 + Duration::from_millis(410)));
        for ms in [440, 500, 900] {
            let now = t0 + Duration::from_millis(ms);
            assert!((f.at(&trail, 0.0, now) - 240.0).abs() < 0.2 && f.rests(&trail, now), "{ms}: {}", f.at(&trail, 0.0, now));
        }
        // it sets off from where it lies, and is with the finger soon
        let mut trail = Tracker::default();
        trail.start(us0, 0.0, 0.0);
        let f = Follow::begins(14.0, us0 + 25_000);
        let mut was = 0.0;
        for i in 1..=30u64 {
            trail.add(us0 + i * 8_333, path(i as f64 * 0.008_333) as f32, 0.0);
            let (t, at) = (i as f64 * 8.333, f.at(&trail, 0.0, t0 + Duration::from_micros(i * 8_333)));
            if t > 31.0 {
                assert!(at >= was && at - was < 9.0, "{t}: from {was} to {at}");
                was = at;
            }
            assert!(!(30.0..38.0).contains(&t) || at < 4.5, "{t}: {at}");
            assert!(t < 200.0 || (f64::from(at) - path((t - 5.0) / 1000.0)).abs() < 0.6, "{t}: {at}");
        }
    }

    /// The card has the glass's corners: at its place it is all there is, on its way the page under it is seen in them, a little darker, darkest at the card's edge, and there
    /// is no line where its shadow begins.
    #[test]
    fn a_page_on_its_way_is_a_card() {
        let (w, h) = (crate::W, crate::H);
        let (page, under) = (vec![0xffff_ffffu32; w * h], vec![0xff80_8080u32; w * h]);
        let mut out = vec![0u32; w * h];
        lay(&mut out, &page, &under, 0.0);
        assert!(out == page);
        lay(&mut out, &page, &under, w as f32);
        assert!(out == under, "and gone it is gone");
        for split in [1.0, 60.0, 240.0, 500.0, 700.0] {
            lay(&mut out, &page, &under, split);
            let (s, mid) = (split as usize, 800 * w);
            assert!(out[mid + s..mid + w].iter().all(|p| *p == 0xffff_ffff) && out[mid..mid + s].iter().all(|p| p & 0xff < 0x81), "{split}");
            let light: Vec<i32> = out[mid..mid + s].iter().map(|p| (p & 0xff) as i32).collect();
            assert!(light.windows(2).all(|l| (0..=2).contains(&(l[0] - l[1]))), "{split}: it only gets darker towards the card, and nowhere at once");
            for (y, x) in [(0, s), (h - 1, s)] {
                assert!(x >= w || out[y * w + x] & 0xff < 0x81, "{split}: in its corner is the page under it");
            }
            // (the corner is as wide as it is high)
            let first = |y: usize| (s..w).find(|x| out[y * w + x] == 0xffff_ffff).map_or(w, |x| x) - s;
            assert!(first(0) > 90 || s > 600, "{split}: {}", first(0));
            assert!(first(110) <= 2 && first(h - 111) <= 2, "{split}: {}", first(110));
        }
    }

    /// Black on black a fine line shows where the card ends, all along it and round its corners; it is not there while the card lies in its place, nor on a light page.
    #[test]
    fn in_the_dark_a_card_has_a_fine_line() {
        let (w, h) = (crate::W, crate::H);
        let (black, white) = (vec![0xff00_0000u32; w * h], vec![0xffff_ffffu32; w * h]);
        let mut out = vec![0u32; w * h];
        lay(&mut out, &black, &black, 0.0);
        assert!(out == black);
        lay(&mut out, &black, &black, 240.0);
        let lit = |y: usize| (0..w).filter(|x| out[y * w + x] & 0xff > 12).collect::<Vec<_>>();
        assert!(lit(800) == [240] && (21..=24).contains(&(out[800 * w + 240] & 0xff)), "{:?} {}", lit(800), out[800 * w + 240] & 0xff);
        for y in (2..h - 2).step_by(7) {
            let l = lit(y);
            assert!(!l.is_empty() && l[0] >= 240 && l[l.len() - 1] < 340 && l.windows(2).all(|p| p[1] == p[0] + 1), "{y}: {l:?}");
        }
        lay(&mut out, &black, &black, 6.0);
        assert!((1..12).contains(&(out[800 * w + 6] & 0xff)), "it comes softly");
        for (page, under) in [(&white, &white), (&black, &white), (&white, &black)] {
            lay(&mut out, page, under, 240.0);
            assert!(out[800 * w + 240] == page[0] && out[800 * w + 241] == page[0]);
        }
    }

    /// What it costs: `cargo test --release -p violet -- --ignored a_card_costs --nocapture`
    #[test]
    #[ignore]
    fn a_card_costs() {
        let (w, h) = (crate::W, crate::H);
        let under: Vec<u32> = (0..w * h).map(|i| 0xff00_0000 | (i as u32).wrapping_mul(2654435761) >> 8).collect();
        let (page, mut out) = (under.clone(), vec![0u32; w * h]);
        let t = Instant::now();
        (0..200).for_each(|k| lay(&mut out, &page, &under, (40 + (k * 3) % 640) as f32));
        println!("a card: {:.3} ms", t.elapsed().as_secs_f64() * 1000.0 / 200.0);
        std::hint::black_box(&out);
    }

    /// At the edge any way across is the swipe; on the page only one that is nearly level and goes to the right, and never one that scrolls.
    #[test]
    fn a_page_is_swiped_back_from_anywhere_and_still_scrolls() {
        for (x, dx, dy, is) in [
            (8.0, 6.0, 2.0, None), (8.0, 11.0, 6.0, Some(true)), (8.0, 6.0, 11.0, Some(false)), (8.0, -12.0, 1.0, Some(false)),
            (180.0, 9.0, 1.0, None), (180.0, 12.0, 2.0, None), (180.0, 15.0, 4.0, Some(true)), (180.0, 11.0, 8.0, Some(false)), (180.0, 2.0, -12.0, Some(false)), (180.0, -20.0, 0.0, Some(false)), (340.0, 16.0, -3.0, Some(true)),
        ] {
            assert_eq!(means(x, dx, dy), is, "from {x}: {dx} {dy}");
        }
    }

    /// The page sets off from where it lies, never the other way and never much faster than the finger, and is as far as the finger soon.
    #[test]
    fn the_page_is_as_far_as_the_finger_soon() {
        assert_eq!(along(sb::SLOP), 0.0);
        let far: Vec<f32> = (0..=350).map(|i| along(sb::SLOP + i as f32)).collect();
        assert!(far.windows(2).all(|w| w[1] - w[0] >= 1.0 - 1e-3 && w[1] - w[0] < 1.35), "{far:?}");
        assert!((60..350).all(|x| (along(x as f32) - x as f32).abs() < 1e-3));
        // (brought back over where it began it goes on the other way without a jump)
        assert!((along(2.0) - (2.0 - sb::SLOP)).abs() < 1e-3);
    }

    /// A finger from 0 at `speed` (widths a second) to `to` (a share of 360) or just past it, a
    /// sample every 8 ms (the Moto's touch), then `then` samples of (dt ms, speed widths/s).
    fn swipe(speed: f32, to: f32, then: &[(u64, f32)]) -> (Tracker, f32) {
        let w = super::super::parts::W;
        let mut t = Tracker::default();
        let (mut us, mut x) = (0u64, 0.0f32);
        t.start(us, x, 400.0);
        while x < to * w {
            us += 8_000;
            x += speed * w * 0.008; // (whole steps: a last short one would be the finger slowing down)
            t.add(us, x, 400.0);
        }
        for &(ms, v) in then {
            us += ms * 1000;
            x += v * w * ms as f32 / 1000.0;
            t.add(us, x, 400.0);
        }
        (t, x / w)
    }

    #[test]
    fn a_finger_that_goes_clearly_across_presses_nothing() {
        assert!(across(36.0, 3.0) && across(-40.0, 20.0));
        assert!(!across(24.0, 0.0) && !across(40.0, 30.0) && !across(4.0, 60.0));
    }

    #[test]
    fn the_edge_strip_is_a_tenth_of_the_width() {
        assert_eq!(edge(), 36.0);
    }

    /// Touches as a panel gives them (every 8.3 ms, told up to a millisecond early or late, in half points): of a thousand swipes at that speed (widths a second) let go at `share`, how many leave.
    fn of_a_thousand(speed: f32, share: f32, rests_ms: u64) -> usize {
        let mut seed = 0x9e37_79b9u32;
        let mut some = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed % 2001) / 1000.0 - 1.0
        };
        (0..1000)
            .filter(|_| {
                let mut t = Tracker::default();
                let (w, v) = (360.0f64, f64::from(speed) * 360.0);
                let end = f64::from(share) * w / v;
                let (mut at, mut n, mut last) = (0.0, 0u64, (0, 0.0));
                while at <= end {
                    last = ((at * 1e6 + 1_000_000.0 + some() * 1000.0) as u64, (((v * at + some() * 0.15) * 2.0).round() / 2.0) as f32);
                    if n == 0 { t.start(last.0, last.1, 400.0) } else { t.add(last.0, last.1, 400.0) }
                    (at, n) = (at + 0.008_333, n + 1);
                }
                // (it lifts where it was last)
                t.add(last.0 + 8_000 + rests_ms * 1000, last.1, 400.0);
                release(&t, last.1 / 360.0, 360.0).0
            })
            .count()
    }
    /// What a swipe does is decided by how it went, not by chance: the same swipe always goes, or always stays. (27 December. With the speed and its change from the last three touches, as iOS
    /// has them, 409 of a thousand left at 1.1 widths a second and a quarter of the way, and 900 at 2.5.) One that rests before the finger lifts is decided by where it is alone.
    #[test]
    fn the_same_swipe_always_does_the_same() {
        for (speed, share) in [(0.15, 0.25), (0.3, 0.25), (0.5, 0.25), (0.8, 0.25), (1.1, 0.25), (1.6, 0.15), (0.5, 0.40), (1.1, 0.42), (2.5, 0.2), (0.3, 0.55)] {
            let goes = share + speed * sb::AHEAD > 0.5;
            let (n, rested) = (of_a_thousand(speed, share, 0), of_a_thousand(speed, share, 300));
            assert!(if goes { n >= 990 } else { n <= 10 }, "{speed} widths a second at {share}: {n} of a thousand leave");
            assert_eq!(rested, if share > 0.5 { 1000 } else { 0 }, "{speed} widths a second at {share}, rested");
        }
    }

    #[test]
    fn crossing_the_back_line_snaps_once_and_retreat_ticks() {
        use super::super::feel;
        feel::record(true);
        for width in [360.0, 720.0] {
            let half = width / 2.0;
            detent(0.0, half, width);
            assert!(feel::take().is_empty());
            detent(half, half + 1.0, width);
            assert_eq!(feel::take(), ["press"]);
            detent(half + 1.0, width, width);
            assert!(feel::take().is_empty());
            detent(width, half, width);
            assert_eq!(feel::take(), ["tick"]);
        }
        feel::record(false);
    }

    #[test]
    fn only_a_short_successful_flick_needs_a_release_tick() {
        use super::super::feel;
        feel::record(true);
        for (speed, share, leaves, tick) in [(0.93, 0.13, false, false), (1.25, 0.13, true, true), (1.5, 0.6, true, false)] {
            let (trail, at) = swipe(speed, share, &[]);
            assert_eq!(finish(&trail, at, 360.0).0, leaves);
            assert_eq!(feel::take(), if tick { &["tick"][..] } else { &[] });
        }
        feel::record(false);
    }

    #[test]
    fn held_short_of_half_it_comes_back_past_half_it_leaves() {
        // (iOS: held at 0.44 it came back, at 0.53 it left; on 360 the line is half the width)
        let creep = [(16, 0.05); 6];
        let (t, at) = swipe(1.5, 0.45, &creep);
        assert!(!release(&t, at, 360.0).0, "at {at}");
        let (t, at) = swipe(1.5, 0.53, &creep);
        assert!(release(&t, at, 360.0).0, "at {at}");
    }

    #[test]
    fn a_short_quick_swipe_leaves_where_the_old_rule_snapped_back() {
        // (iOS: from 0.13 at 373 pt/s (0.93 widths/s) it came back; at 503 (1.25) it left;
        // from 0.31 at 296 (0.74) it left. The old rule needed 0.5 − 0.099·v: all three came back)
        let (t, at) = swipe(0.93, 0.13, &[]);
        assert!(!release(&t, at, 360.0).0);
        let (t, at) = swipe(1.25, 0.13, &[]);
        assert!(release(&t, at, 360.0).0);
        let (t, at) = swipe(0.74, 0.31, &[]);
        assert!(release(&t, at, 360.0).0);
    }

    #[test]
    fn turned_back_it_comes_back_even_past_half() {
        let (t, at) = swipe(1.7, 0.64, &[(8, -0.84), (8, -0.84), (8, -0.84), (8, -0.84), (8, -0.84), (8, -0.84)]);
        assert!(at > 0.5);
        assert!(!release(&t, at, 360.0).0);
    }

    /// The page under a card that is thrown off comes softly into its place: it sets off with the hand, never goes the other way, and its last steps get smaller and smaller, however fast the card leaves.
    #[test]
    fn what_stays_comes_softly_into_its_place() {
        let w = crate::W as f32;
        assert!(gives_way(1.0) == push::UNDER && gives_way(0.0) == 0.0);
        let at = |split: f32| (gives_way(1.0 - split / w) * w).round();
        assert!((at(0.0) - at(20.0) - 20.0 * push::UNDER).abs() <= 1.0, "under the hand it goes with it");
        for speed in [18.0, 36.0, 60.0] {
            let way: Vec<f32> = (0..=(w / speed) as usize + 1).map(|n| at((n as f32 * speed).min(w))).collect();
            let steps: Vec<f32> = way.windows(2).map(|w| w[0] - w[1]).collect();
            assert!(steps.iter().all(|s| *s >= 0.0) && way.last() == Some(&0.0), "{steps:?}");
            let n = steps.len();
            assert!(steps[n - 1] <= 1.0 + 0.04 * speed && steps[n / 2..].windows(2).all(|w| w[1] <= w[0] + 1.0), "{speed}: {steps:?}");
        }
    }

    #[test]
    fn a_flick_leaves_four_and_a_quarter_times_as_fast() {
        let (t, at) = swipe(2.5, 0.2, &[]);
        let (leaves, speed) = release(&t, at, 360.0);
        assert!(leaves);
        assert!((speed - 2.5 * 360.0 * 4.25).abs() < 0.05 * speed, "speed {speed}");
        // slower than 1.5 widths a second it is not a flick: it goes at the finger's speed
        let (t, at) = swipe(1.25, 0.2, &[]);
        let (_, speed) = release(&t, at, 360.0);
        assert!((speed - 1.25 * 360.0).abs() < 0.05 * 1.25 * 360.0, "speed {speed}");
    }

    #[test]
    fn in_device_px_it_decides_the_same() {
        let w = super::super::parts::W * 2.0;
        let mut t = Tracker::default();
        let (mut us, mut x) = (0u64, 0.0f32);
        t.start(us, x, 800.0);
        while x < 0.31 * w {
            us += 8_000;
            x += 0.74 * w * 0.008;
            t.add(us, x, 800.0);
        }
        assert!(release(&t, x / w, w).0);
    }
    #[test]
    fn the_page_under_is_dimmed_in_a_straight_line_and_the_shadow_rides_at_the_edge() {
        let w = 720;
        let white = 0xffff_ffffu32;
        // the page covering everything: nothing to do; gone: nothing either but the shadow
        assert!(Shade::new(0, w).body == 230 || Shade::new(0, w).body == 231);
        let half = Shade::new(360, w);
        // half uncovered: black at 0.05 over the page under it (256 · 0.95 = 243)
        assert_eq!(half.body, 243);
        let mut row = vec![white; 360];
        half.row(&mut row);
        assert_eq!(row[0] & 0xff, (255 * 243) >> 8);
        // the band: 18 columns against the page, darker towards it, at half its alpha
        assert_eq!(SHADOW_COLUMNS, 18);
        let band: Vec<u32> = row[360 - 18..].iter().map(|p| p & 0xff).collect();
        assert!(band.windows(2).all(|p| p[0] >= p[1]), "{band:?}");
        let inner = 255.0 * 0.95 * (1.0 - 0.5 * 0.071);
        assert!(((band[17] as f32) - inner).abs() <= 1.5, "{} {inner}", band[17]);
        assert_eq!(row[0] >> 24, 0xff, "its alpha is kept");
        // the fused copy does the same
        let src = vec![white; 360];
        let mut dst = vec![0u32; 360];
        half.copy(&mut dst, &src);
        assert_eq!(dst, row);
        // the page all but gone: no dimming, the whole band
        let gone = Shade::new(719, w);
        assert_eq!(gone.body, 256);
        assert!(!gone.none());
    }

    /// The cost of the shading on the host: a full screen composed (the page under copied and
    /// shaded, the page over it copied) against the plain copy it was.
    /// `cargo test --release -p violet -- --ignored shading_cost --nocapture`
    #[test]
    #[ignore]
    fn shading_cost() {
        let (w, h) = (720usize, 1600usize);
        let under: Vec<u32> = (0..w * h).map(|i| 0xff00_0000 | (i as u32).wrapping_mul(2654435761) >> 8).collect();
        let page = under.clone();
        let mut out = vec![0u32; w * h];
        let frames = 200;
        for (name, shaded) in [("plain copy", false), ("copy and shade", true)] {
            let t = std::time::Instant::now();
            for k in 0..frames {
                let split = 40 + (k * 3) % 640;
                let shift = (gives_way(1.0 - split as f32 / w as f32) * w as f32).round() as usize;
                let shade = Shade::new(split, w);
                for y in 0..h {
                    let row = y * w;
                    if shaded {
                        shade.copy(&mut out[row..row + split], &under[row + shift..row + shift + split]);
                    } else {
                        out[row..row + split].copy_from_slice(&under[row + shift..row + shift + split]);
                    }
                    out[row + split..row + w].copy_from_slice(&page[row..row + w - split]);
                }
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
            println!("{name}: {ms:.3} ms a frame (720 x 1600, the page anywhere)");
            std::hint::black_box(&out);
        }
    }
}
