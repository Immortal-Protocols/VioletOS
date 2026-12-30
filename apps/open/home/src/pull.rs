//! Pulling Home down for search (HANDOFF round 15, "Pull-down for search"; `shift()` and the
//! drag on Home in os/shell.js), and search's own stretch once it is open.
//!
//! Two numbers. `sp`: how far Home is drawn down, in heights of what a pull uncovers (the
//! field and the seam under it: 1 = the field stands where it belongs). `go`: 0 Home, 1
//! search (the tiles have made room, what was found stands there). While the finger is down
//! the field, what was found under it and every tile move by the same amount, one to one until
//! the field is down and then less and less (a rubber band). The field comes from under the
//! status band at the very top of the glass (round 4: it was cut by a hard edge at 36), and
//! the four found hang under it from the first pixel and ride down with it.
//!
//! Let go (round 4, the owner: "the spring back ... more alive"): below the field, opening,
//! Home goes on with the finger's speed on iOS's own pull-to-search spring (SpringBoardHome
//! `SBHHomePullToSearchSettings.pullTransitionAnimationSettings`, damping 0.8, response 0.47,
//! all of the finger's velocity injected); from the rubber band it comes back the way a list
//! comes back from past its end (scroll.rs `bounce`: it leaves at full speed and never swings,
//! the spring-back the owner calls great). Closing, and opening or closing by a touch (the
//! field's key, a touch beside, a result chosen, the bottom edge), stay the one movement
//! (`spring::Glide`, critically damped, 0.35 s opening and 0.32 s closing): it never passes
//! its place, and Home's tiles have no rows above the top or below the foot to show.
//!
//! **Out of the phone's top edge** (28 December 2026: the search in the control center) nothing is pulled: the field stands on the black already, on its way to its place here, and search opens in
//! its place under that (`under_the_edge`). Its field does not come down from above, and the tiles only step back; the edge uncovers it (apps/open/topedge/src/find.rs).
//!
//! In search (round 4, the owner: "once in the search view you should still be able to
//! scroll down and have this physical feedback spring back") the field and what was found
//! are a list that fits: pulled either way it gives like rubber and comes back on the lists'
//! own physics (`scroll::Scroller`); the keyboard stays where it is. A pull still on its way
//! is caught where it is drawn the moment a finger lands, as a list is.
use crate::{
    bento::{Home, FIELD_Y},
    ui::State,
};
use std::time::Instant;
use violet::{
    canvas::mix_w,
    faceplate::{
        self as fp,
        scroll::{self, Scroller},
        spring::{project, rubberband, smoothstep, Glide},
        tokens::{device, gesture, layout, size},
    },
    Canvas, Fonts, Rect, H, W,
};

/// The size of the part a rubber band stretches against.
const BAND: f32 = 260.0;

/// iOS 27's pull to search (SpringBoardHome, `SBHHomePullToSearchSettings`
/// `pullTransitionAnimationSettings`): response 0.47 s, damping ratio 0.8. Its first frames
/// cover a still release's way a little slower than the glide; the shared setting
/// `home.spring` `snappy` (read when Home is shown anew, `read_spring`) takes the Spotlight's
/// snappy scale spring instead (`SBSpotlightSettings`, 0.30 s, 0.68), which sets off faster
/// and follows through by about 5 %, to feel the two on the phone.
///
/// The owner, 3 December, on the phone: the pull to search "feels too instant ... make this more
/// physically smooth and satisfying". A softer spring of the same family takes it on: response
/// 0.55 s (from 0.47), damping ratio 0.82, the finger's speed still carried, so search settles
/// in rather than snapping into place, with a hint of follow-through.
const SPRING_RESPONSE: f32 = 0.55;
const SPRING_DAMPING: f32 = 0.82;
const SNAPPY_RESPONSE: f32 = 0.30;
const SNAPPY_DAMPING: f32 = 0.68;
/// The spring has come to rest within this of its place (pt) and slower than this (pt/s):
/// under half a device pixel, so the last step is never a jump.
const SPRING_REST: f32 = 0.2;
const SPRING_STILL: f32 = 6.0;

/// The rows under the status band (device px): Home's tiles never stand there at rest, and the
/// tiles step back about a point a fifth of the way down from them.
fn band_rows() -> i32 {
    fp::px(device::HANDSET.safe_top)
}

/// What a pull has to uncover: the field and the seam under it.
pub fn reach() -> f32 {
    size::CONTROL_MD + layout::SEAM
}

/// Is the field always there (above the tiles), or does it come only with a pull.
fn always() -> bool {
    fp::look().is("searchBar", "always")
}

/// Where `sp` rests with search open: the field down (1), or, with the field always there,
/// nothing pulled (0).
fn rest() -> f32 {
    if always() { 0.0 } else { 1.0 }
}

/// Letting go past this opens search.
fn threshold() -> f32 {
    if always() { 0.5 } else { 0.62 }
}

/// What a pull draws: the whole glass, from its top row (the field comes from under the band;
/// Display prints the band over these rows in the same present).
pub fn area() -> Rect {
    Rect::new(0, 0, W as i32, H as i32)
}

/// A finger that came down at column `x` of search and has gone so far (points) swipes back, as on every page of the phone (faceplate/back.rs `means`: from the left edge soon, from anywhere else a little later and nearly level): search
/// closes then, at once and as a touch beside the field closes it. (The swipe up from the glass's foot does the same.)
pub fn swiped_back(x: f32, dx: f32, dy: f32) -> bool {
    fp::back::means(x, dx, dy) == Some(true)
}

/// How far Home is drawn down for a finger that has travelled `d` px (in heights of `reach`).
pub fn drawn(d: f32) -> f32 {
    let (r, d) = (reach(), d.max(0.0));
    let free = if always() { 0.0 } else { r };
    (if d <= free { d } else { free + rubberband(d - free, BAND) }) / r
}

/// The finger's travel that draws Home down `sp` (the inverse of `drawn`, rubber band and
/// all): where a finger that takes hold of a pull on its way counts from, so it does not jump
/// (diag-pull pull-6: it was `sp · reach`, 4 to 44 pt short inside the band).
pub fn undrawn(sp: f32) -> f32 {
    let r = reach();
    let free = if always() { 0.0 } else { r };
    let s = (sp * r).max(0.0);
    if s <= free {
        return s;
    }
    let k = gesture::RUBBER_BAND;
    // (the band never draws as much as D: a spring's follow-through may stand past what any
    // finger draws, and is read as the deepest the band goes, never as a travel below zero)
    let f = (s - free).min(BAND * 0.999);
    // f = x·D·k / (D + k·x)  ⇒  x = f·D / (k·D − k·f)
    free + f * BAND / (k * BAND - k * f)
}

/// How far Home has given way to what is found (`c` in os/shell.js, round 17): what the tiles
/// step back by. With the field pulled, already under the finger; with the field always
/// there, only once search opens.
pub fn gives_way(sp: f32, go: f32) -> f32 {
    let go = go.clamp(0.0, 1.0);
    // (over the field's whole way down and a little past it, eased at both ends: it stepped back
    // over a third of it, which read as instant, the owner, 3 December)
    if always() { go } else { go.max(smoothstep(0.15, 1.1, sp)) }
}

/// How far what was found has taken the tiles' place under a pull (0 to 1), with the finger's
/// travel: first the tiles go, then the four come (`swap`: never both, a double exposure), over the field's whole way down from a sixth of it, eased in and
/// out, all in once the field stands in its place; a release past the mark where letting go
/// opens search carries the rest on the spring (round 4, the owner: "the suggestions just
/// appear"; then, 3 December: the swap over a sixth of the pull "feels too instant").
/// Nothing with the field always there.
pub fn reveal(sp: f32) -> f32 {
    if always() { 0.0 } else { smoothstep(REVEAL_FROM, 1.0, sp) }
}

/// Where in the field's way down the four begin to come in.
const REVEAL_FROM: f32 = 0.15;

/// How much is still seen of the tiles, and how much already of what was found, once search is so far there: first the ones go, then the others come, and in the middle both are as good as nothing. (Version 28, the audit of every movement: until
/// then both were half there at once, and names were read through names. And both are even over a way that itself sets off and lands softly: eased once more they stood for three pictures and then went in two.)
pub fn swap(k: f32) -> (f32, f32) {
    (1.0 - ramp(0.0, 0.6, k), ramp(0.55, 1.0, k))
}
/// The same for search that opens in its place (`under_the_edge`), and its field: that has to stand before the black's edge is at it.
fn swap_in_place(k: f32) -> (f32, f32, f32) {
    let comes = ramp(0.34, 1.0, k);
    (1.0 - ramp(0.0, 0.28, k), ramp(0.22, 0.5, k), comes * (2.0 - comes))
}
fn ramp(from: f32, to: f32, v: f32) -> f32 {
    ((v - from) / (to - from)).clamp(0.0, 1.0)
}

/// How fast Home is drawn down for a finger's speed when it is drawn down `sp`: one to one
/// until the field is down (with the field always there, from the start), then the rubber
/// band's slope where it is stretched, k·(1 − s/BAND)² for `s` px drawn into it (the
/// derivative of `rubberband`, written in what it has drawn).
pub fn band_slope(sp: f32) -> f32 {
    let r = reach();
    let free = if always() { 0.0 } else { r };
    let s = sp * r - free;
    if s <= 0.0 {
        return 1.0;
    }
    let left = (1.0 - s / BAND).max(0.0);
    gesture::RUBBER_BAND * left * left
}

/// Does a release at `sp` with the finger's speed (px a second, downward) open search.
pub fn opens(sp: f32, velocity: f32) -> bool {
    sp + project(velocity, gesture::DECELERATION_FAST) / reach() > threshold()
}

thread_local! {
    /// `home.spring` is `snappy`.
    static SNAPPY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Read which spring a release below the field opens on (`home.spring`), when Home is shown.
pub fn read_spring() {
    spring(violet::sys("get home.spring").trim() == "snappy");
}

/// The same, read already (since.rs).
pub fn spring(snappy: bool) {
    SNAPPY.with(|s| s.set(snappy));
}

pub fn snappy() -> bool {
    SNAPPY.with(|s| s.get())
}

/// The spring a release below the field opens on: (response s, damping ratio).
fn spring_of() -> (f32, f32) {
    if snappy() { (SNAPPY_RESPONSE, SNAPPY_DAMPING) } else { (SPRING_RESPONSE, SPRING_DAMPING) }
}

/// What moves `sp` once the finger has let go.
#[derive(Clone, Copy, Debug)]
enum Way {
    /// At rest, or the finger's.
    Still,
    /// The one movement: closing, and anything a touch opens or closes.
    Glide(Glide, Time),
    /// Let go below the field, opening: a damped spring to `to` from `x0` with the speed `v0`
    /// (heights of `reach` a second) since `at`, `response` s and `damping` its ratio.
    Spring { to: f32, x0: f32, v0: f32, at: Instant, response: f32, damping: f32 },
    /// Let go in the rubber band past `to`: `s0` pt past it with the outward speed term `u0`
    /// (pt/s) since `at`, coming back as a list does (scroll.rs `bounce`).
    Bounce { to: f32, s0: f32, u0: f32, at: Instant },
}

/// A damped spring's way from its place and speed `t` s after it set off `d` from it at `v0`
/// (closed form: the same at any frame rate; underdamped, or critically damped at 1).
fn spring_at(d: f32, v0: f32, t: f32, response: f32, damping: f32) -> (f32, f32) {
    let w = std::f32::consts::TAU / response;
    let a = w * damping;
    let decay = (-a * t).exp();
    if damping < 1.0 {
        let b = w * (1.0 - damping * damping).sqrt();
        let c = (v0 + a * d) / b;
        let (s, co) = (b * t).sin_cos();
        (decay * (d * co + c * s), decay * ((c * b - a * d) * co - (a * c + d * b) * s))
    } else {
        let c = v0 + w * d;
        (decay * (d + c * t), decay * (c - w * (d + c * t)))
    }
}

/// `sp`: where Home is drawn down to, and what moves it.
#[derive(Clone, Copy, Debug)]
struct Sp {
    value: f32,
    way: Way,
}

impl Sp {
    fn at(value: f32) -> Self {
        Sp { value, way: Way::Still }
    }

    /// The finger's (or at rest): it stands where it is put.
    fn set(&mut self, value: f32) {
        *self = Sp::at(value);
    }

    fn moving(&self) -> bool {
        !matches!(self.way, Way::Still)
    }

    /// Where it is and how fast it goes at `now` (heights of `reach`, and a second), without
    /// moving it.
    fn sample(&self, now: Instant) -> (f32, f32, bool) {
        let r = reach();
        match self.way {
            Way::Still => (self.value, 0.0, true),
            Way::Glide(g, time) => {
                let mut g = g;
                let v = g.advance(time.own(now));
                (v, 0.0, !g.moving())
            }
            Way::Spring { to, x0, v0, at, response, damping } => {
                let t = now.saturating_duration_since(at).as_secs_f32();
                let (x, v) = spring_at(x0 - to, v0, t, response, damping);
                let done = (x * r).abs() < SPRING_REST && (v * r).abs() < SPRING_STILL;
                if done { (to, 0.0, true) } else { (to + x, v, false) }
            }
            Way::Bounce { to, s0, u0, at } => {
                let t = now.saturating_duration_since(at).as_secs_f32();
                let (s, ds) = scroll::bounce(s0, u0, t);
                if s < 0.0 {
                    // let go moving back past its place: from the moment it crosses it goes on on
                    // the spring, with the speed it has there (it does not stop dead at the field)
                    let tx = scroll::crossing(s0, u0, t);
                    let (_, vx) = scroll::bounce(s0, u0, tx);
                    if always() {
                        // (the tiles have no rows above the top to show: it stops at its place)
                        return (to, 0.0, true);
                    }
                    let (response, damping) = spring_of();
                    let then = at + std::time::Duration::from_secs_f32(tx);
                    return Sp { value: to, way: Way::Spring { to, x0: to, v0: vx / r, at: then, response, damping } }.sample(now);
                }
                if scroll::bounced(s, ds) { (to, 0.0, true) } else { (to + s / r, ds / r, false) }
            }
        }
    }

    /// Moved on to `now`.
    fn advance(&mut self, now: Instant) {
        if let Way::Bounce { to, s0, u0, at } = self.way {
            let t = now.saturating_duration_since(at).as_secs_f32();
            if scroll::bounce(s0, u0, t).0 < 0.0 && !always() {
                // over to the spring at the crossing, kept from here on
                let tx = scroll::crossing(s0, u0, t);
                let (_, vx) = scroll::bounce(s0, u0, tx);
                let (response, damping) = spring_of();
                let then = at + std::time::Duration::from_secs_f32(tx);
                self.way = Way::Spring { to, x0: to, v0: vx / reach(), at: then, response, damping };
            }
        }
        if let Way::Glide(mut g, time) = self.way {
            self.value = g.advance(time.own(now));
            self.way = if g.moving() { Way::Glide(g, time) } else { Way::Still };
            return;
        }
        let (v, _, done) = self.sample(now);
        self.value = v;
        if done {
            self.way = Way::Still;
        }
    }

    /// Its speed at `now` (heights of `reach` a second).
    #[cfg(test)]
    fn velocity(&self, now: Instant) -> f32 {
        match self.way {
            Way::Glide(g, time) => {
                let (mut a, mut b) = (g, g);
                let dt = 0.001;
                let v0 = a.advance(time.own(now));
                let v1 = b.advance(time.own(now + std::time::Duration::from_secs_f32(dt)));
                (v1 - v0) / dt
            }
            _ => self.sample(now).1,
        }
    }

    /// Sent to `to` on the one movement (critically damped, never past its place), with a
    /// hand's speed (`speed`), or the speed it has when it was moving otherwise.
    fn glide(&mut self, to: f32, opening: bool, speed: f32, now: Instant) {
        // (what moves already goes on from there, a glide by itself, anything else with the speed it has; in the keyboard's own time, so that the field is there with it. Its clock may go slower than ours: then a hand is faster by it)
        let (mut g, mut time, moves, speed) = match self.way {
            Way::Glide(g, time) => (g, time, true, speed),
            _ => {
                let (at, v, _) = self.sample(now);
                (Glide::at(at), Time::default(), false, if speed == 0.0 { v } else { speed })
            }
        };
        let own = time.begins(opening, moves, now);
        // (with the finger's speed whichever way it goes: spring::Glide::release)
        g.release(to, opening, speed / pace(opening), own);
        self.value = g.value;
        self.way = if g.moving() { Way::Glide(g, time) } else { Way::Still };
    }

    /// Let go at `v` (heights of `reach` a second) toward `to`, opening: from the rubber band
    /// past it back as a list comes back; from short of it on the spring.
    fn fling(&mut self, to: f32, v: f32, now: Instant) {
        let r = reach();
        if self.value > to {
            self.way = Way::Bounce { to, s0: (self.value - to) * r, u0: v * r, at: now };
        } else {
            let (response, damping) = spring_of();
            self.way = Way::Spring { to, x0: self.value, v0: v, at: now, response, damping };
        }
        self.advance(now);
        if !self.moving() && (self.value - to).abs() * r < SPRING_REST {
            self.value = to;
        }
    }
}

/// Search's picture drawn ahead: `ROWS` rows a frame while Home is idle, from the top of what
/// a pull draws down; `next` is the first row not yet drawn, `query` what it was drawn for and
/// `sig` what else it shows (`results_sig`): it is drawn again only when one of them changes,
/// not on every drawing of Home (a status line or the minute drew it again each time, and a
/// pull begun in the 17 frames it took drew search whole on its first frame). A pull takes the
/// picture itself (`ready`), not a copy of it, and gives it back unchanged when it ends
/// (`give_ahead`): the copy was 4.6 MB on the first frame of every pull.
struct Ahead {
    cv: Option<Canvas>,
    ink: Option<Ink>,
    next: i32,
    query: String,
    sig: u64,
}

thread_local! {
    static AHEAD: std::cell::RefCell<Ahead> = const { std::cell::RefCell::new(Ahead { cv: None, ink: None, next: 0, query: String::new(), sig: 0 }) };
}

/// What search's picture shows besides the query: the applications (their names and titles),
/// custom tile renames, recent items, the look, and the keyboard's page and shift.
pub fn results_sig(home: &Home, state: &State) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for a in &state.apps {
        a.name.hash(&mut h);
        a.title.hash(&mut h);
    }
    crate::edit::names_gen().hash(&mut h);
    home.layout.recent.hash(&mut h);
    (fp::look() as *const fp::Look as usize).hash(&mut h);
    format!("{:?}{:?}", home.keyboard.page, home.keyboard.shift).hash(&mut h);
    h.finish()
}

/// What the tiles' picture of a pull shows: where Home is scrolled, the tiles and their lamps,
/// custom names, new-app badges, the minute, the look. A pull that came to rest with search
/// open keeps its picture of the tiles (`KEPT`) under this, and the pull that closes search
/// takes it back while it is still this: drawing it anew held the first frame of every close
/// 70 to 85 ms on the phone.
pub fn tiles_sig(home: &Home, state: &State) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    home.scroll.to_bits().hash(&mut h);
    home.index.hash(&mut h);
    crate::edit::names_gen().hash(&mut h);
    for (i, a) in state.apps.iter().enumerate() {
        a.name.hash(&mut h);
        a.title.hash(&mut h);
        home.layout.new_apps.contains(&a.name).hash(&mut h);
        // (where it stands and how large: sizes change in edit mode)
        home.tile_rect(i).map(|r| (r.x0, r.y0, r.x1, r.y1)).hash(&mut h);
    }
    let mut running: Vec<&String> = state.running.iter().collect();
    running.sort();
    running.hash(&mut h);
    state.now.as_ref().map(|t| (t.day, t.hour, t.minute)).hash(&mut h);
    (fp::look() as *const fp::Look as usize).hash(&mut h);
    h.finish()
}

thread_local! {
    /// The tiles' picture (and precomputed row-runs) of the pull that opened search, and what
    /// it shows (`tiles_sig`).
    static KEPT: std::cell::RefCell<Option<(u64, Canvas, Runs)>> = const { std::cell::RefCell::new(None) };
}

/// The tiles' picture (and its `Runs`) kept from the pull that opened search, if it still
/// shows Home as it is.
fn take_kept(sig: u64) -> Option<(Canvas, Runs)> {
    KEPT.with(|k| match k.borrow_mut().take() {
        Some((at, cv, runs)) if at == sig && cv.w == W && cv.h == H => Some((cv, runs)),
        Some((_, cv, _)) => {
            give_back(cv);
            None
        }
        None => None,
    })
}

/// A canvas back to the spares.
fn give_back(cv: Canvas) {
    if cv.w == W && cv.h == H {
        SPARE.with(|s| {
            let mut s = s.borrow_mut();
            s.push(cv);
            s.truncate(2);
        });
    }
}

/// Home's tiles as a pull draws them: taken as they are on the screen when it shows exactly
/// that (Home at rest, nothing over the tiles; with `bar_always()`, the bar rect is cleared
/// to `chassis` in place), else drawn anew. A notice or a failed launch is not drawn by Home,
/// so it does not count (it sent every pull to the whole drawing while any notification was
/// kept).
pub fn plain(home: &Home, opened: bool) -> bool {
    !opened && !home.editing
}

thread_local! {
    /// Full-screen canvases a pull draws from, kept between pulls: made new for each pull (9 MB,
    /// mapped page by page) the first frame of a pull took twice as long as the others.
    static SPARE: std::cell::RefCell<Vec<Canvas>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A full-screen canvas from the spares (its pixels whatever they were).
fn spare() -> Canvas {
    SPARE.with(|s| s.borrow_mut().pop()).unwrap_or_else(|| Canvas::new(W, H))
}

/// Rows of search's picture drawn in one idle frame (about 4 ms on the phone).
const ROWS: i32 = 96;

/// What Home shows has changed: the picture drawn ahead is drawn again.
#[allow(dead_code)]
pub fn forget() {
    AHEAD.with(|a| {
        let mut a = a.borrow_mut();
        a.next = 0;
        a.ink = None;
    });
}

/// Home drawn as search, as a pull moves it: no caret (the field is focused once search has
/// come to rest open, diag-look look-6), and optionally nothing pressed (without cloning `State`).
fn draw_search(home: &mut Home, cv: &mut Canvas, fonts: &Fonts, state: &State, area: Rect, unpressed: bool) {
    let (searching, caret, was_unpressed) = (home.searching, home.no_caret, home.unpressed);
    home.searching = true;
    home.no_caret = true;
    home.unpressed = unpressed;
    cv.set_clip(area);
    home.draw(cv, fonts, state, area);
    cv.set_clip(cv.bounds());
    home.searching = searching;
    home.no_caret = caret;
    home.unpressed = was_unpressed;
}

/// Draw the next strip of search's picture. True once all of it is there.
pub fn prepare(home: &mut Home, state: &State, fonts: &Fonts) -> bool {
    AHEAD.with(|a| {
        let a = &mut *a.borrow_mut();
        let r = area();
        let sig = results_sig(home, state);
        if a.query != home.query || a.sig != sig {
            a.query = home.query.clone();
            a.sig = sig;
            a.next = 0;
            a.ink = None;
        }
        if a.next >= r.y1 {
            return true;
        }
        let y0 = a.next.max(r.y0);
        let strip = Rect::new(0, y0, W as i32, (y0 + ROWS).min(r.y1));
        // (a spare's pixels are whatever they were: Home's drawing fills what it draws)
        let cv = a.cv.get_or_insert_with(spare);
        draw_search(home, cv, fonts, state, strip, true);
        a.next = strip.y1;
        a.next >= r.y1
    })
}

/// The phone's top edge waits for search: its picture is drawn on, a strip where something still moves (the application that was in front goes into its tile) and three where nothing does. True once it is there, and only then search
/// begins. (Whoever opens an application changes what is suggested, so the picture is another one; out of that application there was no moment to draw it ahead, and the first frame of the search drew all of it: 50 ms on the phone.)
pub fn made(home: &mut Home, state: &State, fonts: &Fonts, still: bool) -> bool {
    (0..if still { 3 } else { 1 }).any(|_| prepare(home, state, fonts))
}

/// The picture drawn ahead (and its cached `Ink` spans if returned from a prior pull), if all
/// of it is there and it was drawn for this query and `sig`: taken (it is drawn again from
/// the top unless it is given back, `give_ahead`).
fn ready(query: &str, sig: u64) -> Option<(Canvas, Option<Ink>)> {
    AHEAD.with(|a| {
        let a = &mut *a.borrow_mut();
        if a.next < area().y1 || a.query != query || a.sig != sig {
            return None;
        }
        let cv = a.cv.take()?;
        let ink = a.ink.take();
        a.next = 0;
        Some((cv, ink))
    })
}

/// Search's picture (and its `Ink` spans) taken by `ready` for `query` and `sig`, back
/// unchanged: the next pull finds it there (if nothing has been drawn ahead since; else it
/// goes to the spares).
fn give_ahead(cv: Canvas, ink: Ink, query: String, sig: u64) {
    AHEAD.with(|a| {
        let a = &mut *a.borrow_mut();
        if a.cv.is_none() && a.next == 0 && cv.w == W && cv.h == H {
            a.cv = Some(cv);
            a.ink = Some(ink);
            a.query = query;
            a.sig = sig;
            a.next = area().y1;
        } else {
            give_back(cv);
        }
    })
}

/// Horizontal ink span `(x0, x1)` of rows that are not all `ground`, found out as they are
/// asked for (a pull's field and found are laid only across the columns that have ink: most of
/// search's picture is ground). `(0, 0)`: not known yet, `(u16::MAX, 0)`: ground only.
struct Ink {
    rows: Vec<(u16, u16)>,
}

impl Ink {
    fn new() -> Self {
        Ink { rows: vec![(0, 0); H] }
    }

    fn span(&mut self, pic: &Canvas, y: usize, ground: u32) -> Option<(usize, usize)> {
        let mut s = self.rows[y];
        if s == (0, 0) {
            let row = &pic.px[y * W..(y + 1) * W];
            s = match row.iter().position(|&p| p != ground) {
                Some(x0) => {
                    let x1 = x0 + row[x0..].iter().rposition(|&p| p != ground).unwrap_or(0) + 1;
                    (x0 as u16, x1 as u16)
                }
                None => (u16::MAX, 0),
            };
            self.rows[y] = s;
        }
        (s.0 < s.1).then_some((s.0 as usize, s.1 as usize))
    }

    /// Rows `y0..y1` were drawn anew.
    fn forget(&mut self, y0: i32, y1: i32) {
        for y in y0.max(0)..y1.min(H as i32) {
            self.rows[y as usize] = (0, 0);
        }
    }
}

/// Sentinel run ID for a row whose pixels are all `chassis` (skips reads/copies/blends).
const PLAIN: u32 = u32::MAX;

/// The tiles' picture by runs of equal rows (`run[y]` the first row of the run row `y` is in,
/// or `PLAIN` when the entire row is `chassis`), found out as far down as it is asked for: two
/// output rows of the tiles' recede whose source rows lie in one run are the same row, made
/// once and copied (lossless: Home's picture repeats row after row, three in four rows equal
/// the one above; diag-pull pull-5).
struct Runs {
    run: Vec<u32>,
    known: usize,
    chassis: u32,
}

impl Runs {
    fn new(chassis: u32) -> Self {
        Runs { run: vec![0; H], known: 0, chassis }
    }

    fn of(&mut self, pic: &Canvas, y: usize, chassis: u32) -> u32 {
        if self.chassis != chassis {
            self.known = 0;
            self.chassis = chassis;
        }
        while self.known <= y {
            let k = self.known;
            let row = &pic.px[k * W..(k + 1) * W];
            self.run[k] = if all_one(row) && row[0] == chassis {
                PLAIN
            } else if k > 0 && self.run[k - 1] != PLAIN && row == &pic.px[(k - 1) * W..k * W] {
                self.run[k - 1]
            } else {
                k as u32
            };
            self.known += 1;
        }
        self.run[y]
    }
}

/// The last row of the tiles a frame made (before the field and the found were laid on it),
/// and the run its source rows lay in: the next output row from the same run is this row.
/// `Some(src_y)` means the unmodified row lives directly in `cv.px[src_y * W..]` (no copy to
/// `made_row` needed); `None` means it was saved in `made_row` before an overlay drew over it.
#[derive(Clone, Copy, PartialEq)]
enum Made {
    None,
    Smooth(u32, Option<usize>),
    Nearest(u32, Option<usize>),
}

pub struct Pull {
    tiles: Canvas,
    results: Option<Canvas>,
    sp: Sp,
    go: Glide,
    keyboard: Glide,
    /// Both go in the keyboard's own time (violet::keyboard `Time`).
    time: Time,
    /// It opens under the phone's top edge, in its place: `sp` is where the field stands from there, and Home's tiles where they stand.
    in_place: bool,
    /// Where search is going: Some(1.0) open, Some(0.0) Home; None while the finger leads.
    pub target: Option<f32>,
    /// The finger's travel (through the rubber band) where it took hold of Home.
    from: f32,
    /// Letting go here would open search: one tick each time that changes.
    over: bool,
    /// When search began to open or close by itself.
    since: Option<Instant>,
    /// What the tiles' picture shows (`tiles_sig`), for keeping it while search is open.
    sig: u64,
    /// The source column of every column of the glass for the tiles' recede (packed `u16`
    /// nearest, and packed `u32` `(x << 8) | wx` for bilinear), and the scale they were made
    /// for (made again only when the scale changes, not every frame).
    xmap: Vec<u16>,
    xmap_range: (usize, usize),
    xmap_scale: f32,
    xpair: Vec<u32>,
    xpair_range: (usize, usize),
    xpair_scale: f32,
    /// Search open, its field and what was found stretched by a finger and coming back: the
    /// lists' own physics, its offset the field's (logical, up positive).
    stretch: Option<Scroller>,
    /// How far a stretch's fades stand at least (where a pull caught on its way had them).
    floor: f32,
    runs: Runs,
    ink: Ink,
    row: Vec<u32>,
    /// What the frame before showed: something under the band, the keyboard where.
    upper: bool,
    /// The tiles' picture has tiles under the band (Home scrolled when search was asked for by
    /// its key): every frame is presented from the top.
    tiles_upper: bool,
    kb_was: Option<i32>,
    /// Rows made once and copied, rows without ink left out (off only to measure them against
    /// every pixel made, in the tests).
    opt: bool,
    /// `results` is the picture drawn ahead, unchanged, for this query and `results_sig`: it
    /// goes back there when the pull ends (`give_ahead`).
    ahead: Option<(String, u64)>,
}

/// While Home steps back for search the tiles are sampled between pixels (single columns and
/// rows of their dots dropped in and out, a shimmer) as long as they are well seen; fainter
/// than this (of 256) the nearest pixel does, and costs half.
const SMOOTH_FROM: u32 = 102;

/// For pictures of search on its way (tools/faceplate_scenes_home27.py, on the host only):
/// `VIOLET_HOME_HOLD_MS` stops the glides that long after search began to open or close, as
/// the reference takes its picture `home-search-arriving` 200 ms after the key.
fn hold() -> Option<std::time::Duration> {
    static HOLD: std::sync::OnceLock<Option<std::time::Duration>> = std::sync::OnceLock::new();
    *HOLD.get_or_init(|| std::env::var("VIOLET_HOME_HOLD_MS").ok().and_then(|v| v.parse().ok()).map(std::time::Duration::from_millis))
}

impl Pull {
    fn with(tiles: Canvas, results: Option<Canvas>, sp: f32, go: f32, sig: u64) -> Self {
        Self {
            tiles,
            results,
            sp: Sp::at(sp),
            go: Glide::at(go),
            keyboard: Glide::at(go).evenly(30.0 / violet::keyboard::HEIGHT),
            time: Time::default(),
            in_place: false,
            target: None,
            from: 0.0,
            over: false,
            since: None,
            sig,
            xmap: Vec::new(),
            xmap_range: (0, 0),
            xmap_scale: f32::NAN,
            xpair: Vec::new(),
            xpair_range: (0, 0),
            xpair_scale: f32::NAN,
            stretch: None,
            floor: 0.0,
            runs: Runs::new(fp::look().ground.chassis),
            ink: Ink::new(),
            row: vec![0; W],
            upper: true,
            tiles_upper: false,
            kb_was: None,
            opt: true,
            ahead: None,
        }
    }

    /// Anything but ground in the tiles' picture under the band.
    fn tiles_under_band(tiles: &Canvas) -> bool {
        let rows = band_rows().max(0) as usize * W;
        tiles.w == W && tiles.h == H && !(all_one(&tiles.px[..rows]) && tiles.px[0] == fp::look().ground.chassis)
    }

    pub fn begin(home: &mut Home, state: &State, fonts: &Fonts, presented: &Canvas) -> Self {
        let opened = home.searching;
        let sig = tiles_sig(home, state);
        let kept = if opened { take_kept(sig) } else { None };
        let mut tiles = kept.as_ref().map_or_else(spare, |_| Canvas::new(0, 0));
        let mut kept_runs: Option<Runs> = None;
        let band = band_rows();
        // the tiles as they stand on Home, without the field: the field is a layer of its own.
        // When the screen shows exactly that already (Home at rest, nothing over the tiles; with
        // `bar_always()`, the bar rect is cleared to `chassis` in place) it is taken as it is
        // and only a pressed tile is drawn again: the whole drawing took 70 to 85 ms on the
        // phone, a stall at the start of every pull.
        // Closing search, the picture the opening pull had is taken back when it is still Home.
        // (Under the band, at rest, there is only ground: on the phone Display prints the
        // status there; on the Mac Home's own status would slide down with the tiles.)
        if let Some((cv, runs)) = kept {
            tiles = cv;
            kept_runs = Some(runs);
        } else if plain(home, opened) {
            let from_y = if home.scroll > 0.0 { 0 } else { band };
            tiles.copy_rows(presented, from_y, H as i32);
            if crate::bento::bar_always() {
                let bar = crate::bento::field()
                    .union(crate::bento::mic())
                    .offset(0, -fp::px(home.scroll))
                    .intersect(Rect::new(0, from_y, W as i32, H as i32));
                if !bar.is_empty() {
                    tiles.fill(bar, fp::look().ground.chassis);
                }
            }
            if let Some(r) = state.pressed.and_then(|i| home.tile_rect(i)) {
                let r = r.inset(-fp::px(fp::tokens::press::TRAVEL) - 1).intersect(Rect::new(0, band, W as i32, H as i32));
                let was = home.unpressed;
                home.unpressed = true;
                tiles.set_clip(r);
                home.draw(&mut tiles, fonts, state, r);
                tiles.set_clip(tiles.bounds());
                home.unpressed = was;
            }
        } else {
            let was = home.unpressed;
            home.unpressed = true;
            home.searching = false;
            home.bar_hidden = true;
            home.draw(&mut tiles, fonts, state, area());
            home.bar_hidden = false;
            home.searching = opened;
            home.unpressed = was;
        }
        if tiles.w == W && home.scroll <= 0.0 {
            let chassis = fp::look().ground.chassis;
            tiles.px[..band as usize * W].fill(chassis);
        }
        let results = opened.then(|| Self::taken(home, state, fonts, presented));
        let p = if opened { 1.0 } else { 0.0 };
        let upper = Self::tiles_under_band(&tiles);
        let mut pull = Self::with(tiles, results, if always() { 0.0 } else { p }, p, sig);
        if opened && home.query.is_empty() && !home.editing {
            // Taken from search at rest with empty query: return it to `AHEAD` when dismiss ends
            // so the next pull-down finds search already rendered (no 6 ms frame-1 draw_search).
            pull.ahead = Some((String::new(), results_sig(home, state)));
        }
        if let Some(runs) = kept_runs {
            pull.runs = runs;
        }
        pull.tiles_upper = upper;
        pull
    }

    /// Search as it stands on the screen, for a pull that moves it: without its caret.
    fn taken(home: &mut Home, state: &State, fonts: &Fonts, presented: &Canvas) -> Canvas {
        let mut results = spare();
        results.copy_rows(presented, 0, H as i32);
        // (the field's rows drawn again without the caret, not a box painted over it: the
        // last letter's edge may touch it)
        let field = crate::bento::field().union(crate::bento::mic());
        draw_search(home, &mut results, fonts, state, Rect::new(0, field.y0, W as i32, field.y1), true);
        results
    }

    /// Search open and at rest, taken hold of by a finger at `y` (logical, at `t_us`): its
    /// field and what was found are stretched from here (the lists' physics), the keyboard
    /// stays. `presented` is search as it stands on the screen.
    pub fn stretch(home: &mut Home, state: &State, fonts: &Fonts, presented: &Canvas, y: f32, t_us: u64) -> Self {
        let results = Self::taken(home, state, fonts, presented);
        // (the tiles are not seen under search: none are taken)
        let mut p = Self::with(Canvas::new(0, 0), Some(results), rest(), 1.0, 0);
        p.floor = 1.0;
        let mut s = Scroller::new(BAND, 0.0);
        s.grab(0.0, y, t_us);
        p.stretch = Some(s);
        // (the keyboard on the screen is the keyboard of the picture: it is not presented again)
        p.kb_was = Some(violet::keyboard::TOP);
        p
    }

    /// A pull on its way open caught by a finger at `y` (logical, at `t_us`): it is search's
    /// stretch from where it is drawn, no jump; the tiles' fade and the keyboard go on.
    pub fn catch_open(&mut self, y: f32, t_us: u64) {
        let offset = (rest() - self.sp.value) * reach();
        let mut s = self.stretch.take().unwrap_or_else(|| Scroller::new(BAND, 0.0));
        s.grab(offset, y, t_us);
        self.stretch = Some(s);
        self.floor = self.sp.value.min(1.0).max(self.floor);
        self.sp.set(self.sp.value);
        self.target = None;
    }

    /// A stretch's finger moved to `y` (logical, at `t_us`).
    pub fn stretch_to(&mut self, y: f32, t_us: u64) {
        if let Some(s) = self.stretch.as_mut() {
            s.moved(y, t_us);
            self.sp.value = rest() - s.offset() / reach();
        }
    }

    /// A stretch let go (at `t_us`): it comes back on the lists' physics with the finger's
    /// speed; search stays open.
    pub fn stretch_up(&mut self, t_us: u64, now: Instant) {
        match self.stretch.as_mut() {
            Some(s) => {
                s.up(t_us, now);
                self.sp.value = rest() - s.offset() / reach();
            }
            // (nothing stretched to let go: back to where search stands on the one movement,
            // never left where it was with nothing to move it)
            None => self.sp.glide(rest(), true, 0.0, now),
        }
        self.target = Some(1.0);
        self.since = Some(now);
    }

    /// Closing search from a stretch, which took no picture of the tiles: the one the pull
    /// that opened search kept, or Home drawn (as a close begun afresh has it).
    pub fn ready_to_close(&mut self, home: &mut Home, state: &State, fonts: &Fonts) {
        if self.tiles.w == W {
            return;
        }
        let sig = tiles_sig(home, state);
        let (tiles, runs) = take_kept(sig).unwrap_or_else(|| {
            let mut tiles = spare();
            let (searching, hidden, unpressed) = (home.searching, home.bar_hidden, home.unpressed);
            home.searching = false;
            home.bar_hidden = true;
            home.unpressed = true;
            home.draw(&mut tiles, fonts, state, area());
            home.searching = searching;
            home.bar_hidden = hidden;
            home.unpressed = unpressed;
            if home.scroll <= 0.0 {
                let chassis = fp::look().ground.chassis;
                tiles.px[..band_rows() as usize * W].fill(chassis);
            }
            (tiles, Runs::new(fp::look().ground.chassis))
        });
        self.tiles_upper = Self::tiles_under_band(&tiles);
        self.tiles = tiles;
        self.sig = sig;
        self.runs = runs;
    }

    /// `sp` moves by itself toward where search is going (not the finger's, not at rest).
    pub fn moving_by_itself(&self) -> bool {
        self.target.is_some() && self.sp_moving()
    }

    /// Search's own stretch (pulled or coming back), not a pull of Home.
    pub fn stretching(&self) -> bool {
        self.stretch.is_some()
    }

    /// A finger has landed on the pull while it moves by itself: it stops where it is drawn
    /// (the frame on the glass) and is the finger's from here, with no slop: the finger's
    /// travel counts from where that is (through the rubber band, `undrawn`), so it does not
    /// jump; what was found and the keyboard go on (os/shell.js `onStart`: `sp.stop()`). A
    /// stretch coming back is caught the lists' way. True when it was moving.
    pub fn take_hold(&mut self, y: f32, t_us: u64, now: Instant) -> bool {
        if let Some(s) = self.stretch.as_mut() {
            // (a stretch at rest is told where this finger came down too: a drag of it counts
            // from here, not from where the finger before it took hold, a jump of the whole way
            // between the two)
            let was = s.down(y, t_us, now);
            if was {
                self.sp.value = rest() - s.offset() / reach();
                self.target = None;
            }
            return was;
        }
        if self.target.is_none() || !self.sp.moving() {
            return false;
        }
        self.sp.set(self.sp.value);
        self.from = undrawn(self.sp.value);
        self.over = self.sp.value > threshold();
        self.target = None;
        true
    }

    /// How far the keyboard is still below where it stands (device px): it rises with search.
    pub fn kb_shift(&self) -> i32 {
        ((H as i32 - violet::keyboard::TOP) as f32 * (1.0 - self.keyboard.value.clamp(0.0, 1.0))).round() as i32
    }

    /// Search's picture (what was found, the field, the keyboard) changed while the pull still
    /// moves: drawn into the pull's own copy within `area`, as it stands at rest; the pull's
    /// next frame shows it where it is on its way (a key typed while the keyboard still rose
    /// was drawn over the moving frame at rest, a flash).
    pub fn redraw_results(&mut self, home: &mut Home, state: &State, fonts: &Fonts, area: Rect) {
        let Some(results) = self.results.as_mut() else { return };
        let area = area.intersect(self::area());
        draw_search(home, results, fonts, state, area, false);
        self.ink.forget(area.y0, area.y1);
        self.kb_was = None;
        // (not the picture drawn ahead any more)
        self.ahead = None;
    }

    /// Something of it still moves by itself: `sp` going to its place, or `go` and the
    /// keyboard, which go on with a close while a finger holds Home again.
    pub fn gliding(&self) -> bool {
        self.target.is_some() || self.go.moving() || self.keyboard.moving()
    }

    /// How far Home is drawn down now, in heights of what a pull uncovers.
    pub fn position(&self) -> f32 {
        self.sp.value
    }

    /// The finger has travelled `distance` px down since it took hold. Returns true when it
    /// crosses the point from which letting go would open search (one tick).
    pub fn follow(&mut self, distance: f32) -> bool {
        if self.target.is_some() {
            // caught again while it was still gliding (and not stopped where a finger landed):
            // from where it is drawn, through the rubber band
            self.from = undrawn(self.sp.value);
            self.target = None;
        }
        self.sp.set(drawn(self.from + distance));
        let now = self.sp.value > threshold();
        let crossed = now != self.over;
        self.over = now;
        // one tick where letting go would open search, and back (os/shell.js)
        if crossed {
            violet::haptic("tick");
        }
        crossed
    }

    /// The finger has let go with a speed in px a second (downward positive). Home goes on at
    /// the speed it was drawn moving under the finger: in the rubber band that is the finger's
    /// speed times the band's slope where it is stretched. Opening it goes on on iOS's
    /// pull-to-search spring below the field and comes back as a list does from the band;
    /// closing it glides, never past Home's place.
    pub fn release(&mut self, speed: f32) {
        self.release_at(speed, Instant::now())
    }

    pub fn release_at(&mut self, speed: f32, now: Instant) {
        let v = speed / reach() * band_slope(self.sp.value);
        if opens(self.sp.value, speed) {
            self.open(Some(v), now)
        } else {
            self.close(v, now)
        }
    }

    /// Search opens (os/shell.js `openSearch`; the keyboard rises on the glide): from a finger
    /// (`hand`: its speed, heights of `reach` a second) on the pull's own spring or bounce;
    /// without one on the glide.
    fn open(&mut self, hand: Option<f32>, now: Instant) {
        // search opening is felt (os/shell.js `openSearch`)
        violet::haptic("tick");
        self.since = Some(now);
        self.target = Some(1.0);
        self.stretch = None;
        match hand {
            Some(v) => self.sp.fling(rest(), v, now),
            None => self.sp.glide(rest(), true, 0.0, now),
        }
        self.keys_go(true, now);
    }

    /// The phone's top edge asks for search: it opens in its place, under the black. (One that is on its way already goes on as it does.)
    pub fn under_the_edge(&mut self) {
        self.under_the_edge_at(Instant::now())
    }
    fn under_the_edge_at(&mut self, now: Instant) {
        if !always() && self.sp.value == 0.0 && !self.sp.moving() && self.go.value == 0.0 {
            self.in_place = true;
            self.sp.set(rest());
        }
        self.open(None, now);
    }

    /// Search closes (`closeSearch`: the same glides, closing).
    fn close(&mut self, velocity: f32, now: Instant) {
        self.since = Some(now);
        self.target = Some(0.0);
        // (a stretch on its way back closes from where it is drawn with the speed it has there:
        // it does not stop dead and set off again)
        let carried = self.stretch.take().filter(|s| s.moving()).map(|s| {
            let dt = 0.004;
            let ahead = now + std::time::Duration::from_secs_f32(dt);
            -(s.at(ahead) - s.at(now)) / dt / reach()
        });
        let velocity = if velocity == 0.0 { carried.unwrap_or(0.0) } else { velocity };
        // (one that opened in its place goes back in it)
        self.sp.glide(if self.in_place { rest() } else { 0.0 }, false, velocity, now);
        self.keys_go(false, now);
    }
    /// The keyboard comes or goes, and the page of what was found with it.
    fn keys_go(&mut self, comes: bool, now: Instant) {
        let (to, own) = (f32::from(u8::from(comes)), self.time.begins(comes, self.go.moving() || self.keyboard.moving(), now));
        self.go.to(to, comes, 0.0, own);
        self.keyboard.to(to, comes, 0.0, own);
    }

    /// Open or close without a pull (a touch on the field, a touch beside the results, a
    /// result chosen, the bottom edge): the one movement.
    pub fn settle(&mut self, open: bool, velocity: f32) {
        let now = Instant::now();
        if open {
            let _ = velocity;
            self.open(None, now)
        } else {
            self.close(velocity, now)
        }
    }

    /// Rows made once and copied and rows without ink left out, or every pixel made (to
    /// measure the one against the other).
    #[cfg(test)]
    pub fn set_opt(&mut self, on: bool) {
        self.opt = on;
    }

    /// Put the pull at a moment of its way, for measuring what a frame costs.
    #[cfg(test)]
    pub fn at(&mut self, sp: f32, go: f32) {
        self.sp.set(sp);
        self.go.set(go);
        self.keyboard.set(go);
    }

    /// Advance the glides. True when everything has come to rest.
    pub fn step(&mut self) -> bool {
        self.step_at(Instant::now())
    }

    /// Held for a picture (`VIOLET_HOME_HOLD_MS`) and drawn there a while already: nothing
    /// more to draw.
    pub fn held(&self) -> bool {
        matches!((hold(), self.since), (Some(h), Some(at)) if at.elapsed() >= h + std::time::Duration::from_millis(100))
    }

    /// `sp` moves by itself (not the finger's, not at rest).
    fn sp_moving(&self) -> bool {
        match &self.stretch {
            Some(s) => s.moving(),
            None => self.sp.moving(),
        }
    }

    /// The glides at `now`. True when everything has come to rest after a release. While a
    /// finger holds Home only `sp` is its (os/shell.js: the pull's `onStart` stops `sp`
    /// alone): `go` and the keyboard go on to where the last release sent them.
    pub fn step_at(&mut self, now: Instant) -> bool {
        let now = match (hold(), self.since) {
            (Some(h), Some(at)) => now.min(at + h),
            _ => now,
        };
        if self.target.is_some() {
            match self.stretch.as_mut() {
                Some(s) => {
                    s.step(now);
                    self.sp.value = rest() - s.offset() / reach();
                }
                None => self.sp.advance(now),
            }
        }
        self.go.advance(self.time.own(now));
        self.keyboard.advance(self.time.own(now));
        self.target.is_some() && !(self.sp_moving() || self.go.moving() || self.keyboard.moving())
    }

    /// Compose the frame into `cv` and return the rows that changed (what to present): from
    /// the top while the field (or what was found) is under the status band, or was a frame
    /// ago; down to the keyboard while it stands where it stood a frame ago.
    pub fn draw(&mut self, cv: &mut Canvas, home: &mut Home, state: &State, fonts: &Fonts) -> Rect {
        let band = band_rows();
        let (v, g) = (self.sp.value, self.go.value.clamp(0.0, 1.0));
        // (a stretch's fades stay where they stood when it began: pushed up, the field does
        // not fade; only where things are follows the finger)
        let vf = if self.stretch.is_some() { v.max(self.floor) } else { v };
        let look = fp::look();
        let chassis = look.ground.chassis;
        let in_place = self.in_place;
        let y = (if in_place { v - rest() } else { v }) * reach();
        let shift = fp::px(y);
        if self.results.is_none() {
            // what search looks like once it is open: the field, what was found, the keyboard;
            // drawn ahead while Home was idle (`prepare`, taken as it is and given back at the
            // end), or now if it was not ready
            let sig = results_sig(home, state);
            match ready(&home.query, sig) {
                Some((cv, ink)) => {
                    self.ahead = Some((home.query.clone(), sig));
                    self.results = Some(cv);
                    self.ink = ink.unwrap_or_else(Ink::new);
                }
                None => {
                    let mut results = spare();
                    results.fill(results.bounds(), chassis);
                    draw_search(home, &mut results, fonts, state, area(), false);
                    self.results = Some(results);
                    self.ink = Ink::new();
                }
            }
        }
        // the field: with "pull" it comes down from under the top edge with the pull
        let pull = !always();
        let (tiles_there, bar_there, found_there) = swap_in_place(g);
        let bar_alpha = if in_place { (256.0 * bar_there).round() as u32 } else if pull { (256.0 * smoothstep(0.0, 0.4, vf)).round() as u32 } else { 256 };
        let bar_shift = if pull && !in_place { fp::px(y - reach()) } else { shift };
        // (all of it: the lowest 8 of a field in Studio, which is 56 high, came with what was found)
        let (bar_top, bar_bottom) = (fp::px(FIELD_Y), crate::bento::field().y1.max(fp::px(FIELD_Y + size::CONTROL_MD)));
        // c: how far Home has given way to what is found (the tiles' step back); p: how far
        // what was found has taken the tiles' place, straight with the finger's travel
        let (c, p) = if in_place { (g, 0.0) } else { (gives_way(vf, g), reveal(vf)) };
        // the tiles are drawn down with the field, one to one (iOS: the icons follow the
        // pull); they step back, drop away or are cut
        let (tiles_there, found_there) = if in_place { (tiles_there, found_there) } else { swap(p.max(if pull { g } else { c })) };
        let mode = look.settings.get("searchMove");
        let (scale, tiles_shift, tile_alpha) = match mode {
            "cut" => (1.0, shift, if c > 0.5 { 0 } else { 256 }),
            "drop" => (1.0, shift + fp::px(smoothstep(0.1, 1.0, g) * (device::HANDSET.height - 88.0)), 256),
            _ => {
                let sink = if pull { 0 } else { fp::px(14.0 * c) };
                (1.0 - 0.06 * c, shift + sink, (256.0 * tiles_there).round() as u32)
            }
        };
        let tile_alpha = if c > 0.995 || self.tiles.w != W { 0 } else { tile_alpha };
        // what is found hangs under the field and goes where the field goes, from the first
        // pixel of the pull: down past its place when Home is pulled far, up and away with it
        // when search closes
        let comes = ramp(0.34, 1.0, c);
        let found_alpha = (256.0 * found_there).round() as u32;
        let found_shift = if in_place { fp::px((1.0 - comes) * (1.0 - comes) * 16.0) + bar_shift } else if pull { bar_shift } else { fp::px((1.0 - smoothstep(0.2, 1.0, c)) * 16.0) + bar_shift };
        let kb_top = violet::keyboard::TOP;
        let kb_shift = self.kb_shift();
        // the tiles step back about a point a fifth of the way down from the band
        let anchor = (H as f32 - band as f32) * 0.2 + band as f32;
        let need_smooth = tile_alpha >= SMOOTH_FROM && scale < 1.0;
        let need_xmap = tile_alpha > 0 && ((!need_smooth && scale < 1.0) || !self.opt);
        if need_xmap && (self.xmap_scale != scale || self.xmap.len() != W) {
            self.xmap_scale = scale;
            self.xmap.clear();
            self.xmap.extend((0..W).map(|x| {
                let sx = ((x as f32 + 0.5 - W as f32 * 0.5) / scale + W as f32 * 0.5).floor();
                if sx >= 0.0 && sx < W as f32 { sx as u16 } else { W as u16 }
            }));
            let xm_lo = self.xmap.iter().position(|&x| (x as usize) < W).unwrap_or(W);
            let xm_hi = self.xmap.iter().rposition(|&x| (x as usize) < W).map_or(xm_lo, |i| i + 1);
            self.xmap_range = (xm_lo, xm_hi);
        }
        if need_smooth && (self.xpair_scale != scale || self.xpair.len() != W) {
            self.xpair_scale = scale;
            self.xpair.clear();
            self.xpair.extend((0..W).map(|x| {
                let sx = (x as f32 + 0.5 - W as f32 * 0.5) / scale + W as f32 * 0.5 - 0.5;
                let f = sx.floor();
                let w = ((sx - f) * 256.0) as u32;
                if f >= 0.0 && f < W as f32 - 1.0 { ((f as u32) << 8) | w } else { (W as u32) << 8 }
            }));
            let xp_lo = self.xpair.iter().position(|&p| (p >> 8) < W as u32).unwrap_or(W);
            let xp_hi = self.xpair.iter().rposition(|&p| (p >> 8) < W as u32).map_or(xp_lo, |i| i + 1);
            self.xpair_range = (xp_lo, xp_hi);
        }
        let opt = self.opt;
        // (the keyboard where it stood a frame ago, unchanged since: its rows on the glass are
        // already these; copied again they were a megabyte and a half a frame for nothing, all
        // through a stretch and the end of every opening)
        let keys_there = opt && self.kb_was == Some(kb_top + kb_shift);
        let (xm_lo, xm_hi) = self.xmap_range;
        let (xp_lo, xp_hi) = self.xpair_range;
        let Pull { xmap, xpair, tiles, results, runs, ink, row: made_row, .. } = self;
        let results = results.as_ref().unwrap();
        let mut made = Made::None;
        let mut upper = false;
        for row_y in 0..H {
            let yi = row_y as i32;
            if yi >= kb_top + kb_shift {
                if keys_there {
                    break;
                }
                let start = (yi - kb_shift) as usize * W;
                cv.px[row_y * W..(row_y + 1) * W].copy_from_slice(&results.px[start..start + W]);
                continue;
            }
            let from_bar = yi - bar_shift;
            let from_found = yi - found_shift;
            let overlay = if bar_alpha > 0 && from_bar >= bar_top && from_bar < bar_bottom {
                Some((from_bar as usize, bar_alpha))
            } else if found_alpha > 0 && from_found >= bar_bottom && from_found < kb_top && from_bar >= bar_bottom {
                Some((from_found as usize, found_alpha))
            } else {
                None
            };
            let overlay_span = overlay.and_then(|(src_y, alpha)| {
                let span = if opt { ink.span(results, src_y, chassis) } else { Some((0, W)) };
                span.map(|(x0, x1)| (src_y, alpha, x0, x1))
            });
            let fy = (row_y as f32 + 0.5 - anchor - tiles_shift as f32) / scale + anchor;
            let sy = fy.floor();
            let by = (fy - 0.5).floor();
            let mut row_is_chassis = false;
            if tile_alpha >= SMOOTH_FROM && scale < 1.0 && by >= 0.0 && by < H as f32 - 1.0 {
                // stepping back, well seen: between pixels (two channels at once)
                let by = by as usize;
                let (r0, r1) = (runs.of(tiles, by, chassis), runs.of(tiles, by + 1, chassis));
                if opt && r0 == PLAIN && r1 == PLAIN {
                    row_is_chassis = true;
                } else if opt && r0 == r1 {
                    match made {
                        Made::Smooth(mr, src) if mr == r0 => match src {
                            Some(src_y) => cv.px.copy_within(src_y * W..(src_y + 1) * W, row_y * W),
                            None => cv.px[row_y * W..(row_y + 1) * W].copy_from_slice(made_row),
                        },
                        _ => {
                            let row = &mut cv.px[row_y * W..(row_y + 1) * W];
                            let s0 = by * W;
                            draw_smooth_same_row(row, &tiles.px[s0..s0 + W], xpair, xp_lo, xp_hi, tile_alpha, chassis);
                            if overlay_span.is_some() {
                                made_row.copy_from_slice(row);
                                made = Made::Smooth(r0, None);
                            } else {
                                made = Made::Smooth(r0, Some(row_y));
                            }
                        }
                    }
                } else if opt {
                    let row = &mut cv.px[row_y * W..(row_y + 1) * W];
                    let (s0, wy) = (by * W, ((fy - 0.5 - by as f32) * 256.0) as u32);
                    draw_smooth_diff_row(row, &tiles.px[s0..s0 + W], &tiles.px[s0 + W..s0 + 2 * W], xpair, xp_lo, xp_hi, wy, tile_alpha, chassis);
                    made = Made::None;
                } else {
                    let row = &mut cv.px[row_y * W..(row_y + 1) * W];
                    let (s0, wy) = (by * W, ((fy - 0.5 - by as f32) * 256.0) as u32);
                    let px = &tiles.px;
                    for (dest, &packed) in row.iter_mut().zip(xpair.iter()) {
                        let (x, wx) = ((packed >> 8) as usize, packed & 255);
                        let p = if x >= W {
                            chassis
                        } else {
                            let (p00, p10, p01, p11) = (px[s0 + x], px[s0 + x + 1], px[s0 + W + x], px[s0 + W + x + 1]);
                            if p00 == p10 && p00 == p01 && p00 == p11 {
                                p00
                            } else {
                                mix_w(mix_w(p00, p10, wx), mix_w(p01, p11, wx), wy)
                            }
                        };
                        *dest = if tile_alpha == 256 { p } else { mix_w(chassis, p, tile_alpha) };
                    }
                    made = Made::None;
                }
            } else if tile_alpha > 0 && sy >= 0.0 && sy < H as f32 {
                let start = sy as usize * W;
                if scale == 1.0 && tile_alpha == 256 {
                    cv.px[row_y * W..(row_y + 1) * W].copy_from_slice(&tiles.px[start..start + W]);
                } else {
                    let r = runs.of(tiles, sy as usize, chassis);
                    if opt && r == PLAIN {
                        row_is_chassis = true;
                    } else if opt && need_smooth {
                        // Boundary row (by < 0 or by >= H - 1) during smooth recede: compute inline
                        // without building xmap for all 720 columns.
                        let row = &mut cv.px[row_y * W..(row_y + 1) * W];
                        let src = &tiles.px[start..start + W];
                        let half = W as f32 * 0.5;
                        let inv = 1.0 / scale;
                        for (col, dest) in row.iter_mut().enumerate() {
                            let sx = ((col as f32 + 0.5 - half) * inv + half).floor();
                            *dest = if sx >= 0.0 && sx < W as f32 {
                                let p = src[sx as usize];
                                if tile_alpha == 256 || p == chassis { p } else { mix_w(chassis, p, tile_alpha) }
                            } else {
                                chassis
                            };
                        }
                        made = Made::None;
                    } else if opt {
                        match made {
                            Made::Nearest(mr, src) if mr == r => match src {
                                Some(src_y) => cv.px.copy_within(src_y * W..(src_y + 1) * W, row_y * W),
                                None => cv.px[row_y * W..(row_y + 1) * W].copy_from_slice(made_row),
                            },
                            _ => {
                                let row = &mut cv.px[row_y * W..(row_y + 1) * W];
                                let src = &tiles.px[start..start + W];
                                if scale == 1.0 {
                                    let (mut prev_s, mut prev_o) = (chassis, chassis);
                                    for (dest, &s) in row.iter_mut().zip(src.iter()) {
                                        if s != prev_s {
                                            prev_s = s;
                                            prev_o = if s == chassis { chassis } else { mix_w(chassis, s, tile_alpha) };
                                        }
                                        *dest = prev_o;
                                    }
                                } else {
                                    row[..xm_lo].fill(chassis);
                                    row[xm_hi..].fill(chassis);
                                    if tile_alpha == 256 {
                                        for (dest, &x) in row[xm_lo..xm_hi].iter_mut().zip(&xmap[xm_lo..xm_hi]) {
                                            *dest = src[x as usize];
                                        }
                                    } else {
                                        let (mut prev_s, mut prev_o) = (chassis, chassis);
                                        for (dest, &x) in row[xm_lo..xm_hi].iter_mut().zip(&xmap[xm_lo..xm_hi]) {
                                            let s = src[x as usize];
                                            if s != prev_s {
                                                prev_s = s;
                                                prev_o = if s == chassis { chassis } else { mix_w(chassis, s, tile_alpha) };
                                            }
                                            *dest = prev_o;
                                        }
                                    }
                                }
                                if overlay_span.is_some() {
                                    made_row.copy_from_slice(row);
                                    made = Made::Nearest(r, None);
                                } else {
                                    made = Made::Nearest(r, Some(row_y));
                                }
                            }
                        }
                    } else {
                        let row = &mut cv.px[row_y * W..(row_y + 1) * W];
                        for (dest, &x) in row.iter_mut().zip(xmap.iter()) {
                            let x = x as usize;
                            *dest = if x >= W {
                                chassis
                            } else if tile_alpha == 256 {
                                tiles.px[start + x]
                            } else {
                                mix_w(chassis, tiles.px[start + x], tile_alpha)
                            };
                        }
                        made = Made::None;
                    }
                }
            } else {
                row_is_chassis = true;
            }
            let row = &mut cv.px[row_y * W..(row_y + 1) * W];
            if let Some((src_y, alpha, x0, x1)) = overlay_span {
                upper |= yi < band;
                let start = src_y * W;
                if row_is_chassis {
                    if alpha == 256 {
                        row.copy_from_slice(&results.px[start..start + W]);
                    } else {
                        row[..x0].fill(chassis);
                        row[x1..].fill(chassis);
                        let (mut prev_s, mut prev_o) = (chassis, chassis);
                        for (dest, &src) in row[x0..x1].iter_mut().zip(&results.px[start + x0..start + x1]) {
                            if src != prev_s {
                                prev_s = src;
                                prev_o = if src == chassis { chassis } else { mix_w(chassis, src, alpha) };
                            }
                            *dest = prev_o;
                        }
                    }
                } else if alpha == 256 {
                    for (dest, &src) in row[x0..x1].iter_mut().zip(&results.px[start + x0..start + x1]) {
                        if src != chassis {
                            *dest = src;
                        }
                    }
                } else {
                    let (mut prev_d, mut prev_s, mut prev_o) = (0u32, chassis, 0u32);
                    for (dest, &src) in row[x0..x1].iter_mut().zip(&results.px[start + x0..start + x1]) {
                        if src != chassis {
                            let d = *dest;
                            if d != prev_d || src != prev_s {
                                prev_d = d;
                                prev_s = src;
                                prev_o = mix_w(d, src, alpha);
                            }
                            *dest = prev_o;
                        }
                    }
                }
                row_is_chassis = false;
            }
            if row_is_chassis {
                row.fill(chassis);
            }
        }
        // (on the Mac Home prints its own status there, as the band does over the frames on
        // the phone)
        if cfg!(not(target_env = "musl")) {
            let clip = cv.clip();
            cv.reset_clip();
            home.draw_own_status(cv, state);
            cv.set_clip(clip);
        }
        // what changed: under the band only while something is (or was) there, and the
        // keyboard only when it moved or was drawn anew
        let y0 = if upper || self.upper || self.tiles_upper { 0 } else { band };
        self.upper = upper;
        let kb = kb_top + kb_shift;
        let y1 = if self.kb_was == Some(kb) { kb.min(H as i32) } else { H as i32 };
        self.kb_was = Some(kb);
        Rect::new(0, y0, W as i32, y1)
    }
}

/// Smooth horizontal recede for two identical source rows (`r0 == r1`): skips vertical mix,
/// hoists `tile_alpha == 256`, and fast-fills uniform runs.
#[inline(always)]
fn draw_smooth_same_row(row: &mut [u32], row0: &[u32], xpair: &[u32], xp_lo: usize, xp_hi: usize, tile_alpha: u32, chassis: u32) {
    row[..xp_lo].fill(chassis);
    row[xp_hi..].fill(chassis);
    let opaque = tile_alpha == 256;
    let mut n = xp_lo;
    while n < xp_hi {
        let packed = xpair[n];
        let x = (packed >> 8) as usize;
        let wx = packed & 255;
        let p00 = row0[x];
        let p10 = row0[x + 1];
        if p00 == p10 {
            let mut last = x + 1;
            while last + 1 < W && row0[last + 1] == p00 {
                last += 1;
            }
            let lim = last as u32;
            let mut m = n + 1;
            while m < xp_hi && (xpair[m] >> 8) + 1 <= lim {
                m += 1;
            }
            let out_px = if opaque || p00 == chassis { p00 } else { mix_w(chassis, p00, tile_alpha) };
            row[n..m].fill(out_px);
            n = m;
        } else {
            let p = mix_w(p00, p10, wx);
            row[n] = if opaque { p } else { mix_w(chassis, p, tile_alpha) };
            n += 1;
        }
    }
}

/// Smooth 4-tap bilinear recede for two differing source rows (`r0 != r1`): inline uniform-run
/// fills, 1-tap vertical/horizontal edge shortcuts, and hoisted `tile_alpha == 256`.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn draw_smooth_diff_row(row: &mut [u32], row0: &[u32], row1: &[u32], xpair: &[u32], xp_lo: usize, xp_hi: usize, wy: u32, tile_alpha: u32, chassis: u32) {
    row[..xp_lo].fill(chassis);
    row[xp_hi..].fill(chassis);
    let opaque = tile_alpha == 256;
    let mut n = xp_lo;
    while n < xp_hi {
        let packed = xpair[n];
        let x = (packed >> 8) as usize;
        let wx = packed & 255;
        let p00 = row0[x];
        let p10 = row0[x + 1];
        let p01 = row1[x];
        let p11 = row1[x + 1];
        if p00 == p10 && p00 == p01 && p00 == p11 {
            let mut last = x + 1;
            while last + 1 < W && row0[last + 1] == p00 && row1[last + 1] == p00 {
                last += 1;
            }
            let lim = last as u32;
            let mut m = n + 1;
            while m < xp_hi && (xpair[m] >> 8) + 1 <= lim {
                m += 1;
            }
            let out_px = if opaque || p00 == chassis { p00 } else { mix_w(chassis, p00, tile_alpha) };
            row[n..m].fill(out_px);
            n = m;
        } else {
            let p = if p00 == p01 && p10 == p11 {
                mix_w(p00, p10, wx)
            } else if p00 == p10 && p01 == p11 {
                mix_w(p00, p01, wy)
            } else {
                mix_w(mix_w(p00, p10, wx), mix_w(p01, p11, wx), wy)
            };
            row[n] = if opaque { p } else { mix_w(chassis, p, tile_alpha) };
            n += 1;
        }
    }
}

impl Drop for Pull {
    /// Its canvases go back to the spares for the next pull; the tiles' picture of a pull that
    /// came to rest with search open is kept for the pull that closes it (`KEPT`).
    fn drop(&mut self) {
        let tiles = std::mem::replace(&mut self.tiles, Canvas::new(0, 0));
        let open = self.target == Some(1.0) && !self.go.moving() && !self.sp_moving();
        if open && tiles.w == W && tiles.h == H {
            let runs = std::mem::replace(&mut self.runs, Runs { run: Vec::new(), known: 0, chassis: 0 });
            let old = KEPT.with(|k| k.borrow_mut().replace((self.sig, tiles, runs)));
            if let Some((_, cv, _)) = old {
                give_back(cv);
            }
        } else {
            give_back(tiles);
        }
        if let Some(r) = self.results.take() {
            match self.ahead.take() {
                Some((query, sig)) => {
                    let ink = std::mem::replace(&mut self.ink, Ink { rows: Vec::new() });
                    give_ahead(r, ink, query, sig);
                }
                None => give_back(r),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::Duration;
    use violet::faceplate::look::{settings_from, wear};

    #[test]
    fn home_follows_the_finger_one_to_one_and_then_gives_less_and_less() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let r = reach();
        assert_eq!(r, 52.0);
        // one to one until the field is all the way down
        assert!((drawn(26.0) - 0.5).abs() < 1e-6 && (drawn(r) - 1.0).abs() < 1e-6);
        // past that a rubber band: 100 px more move Home by 100 · 260 · 0.55 / (260 + 55)
        let more = (drawn(r + 100.0) - 1.0) * r;
        assert!((more - 100.0 * 260.0 * 0.55 / (260.0 + 55.0)).abs() < 1e-3);
        // and there is no stop
        assert!(drawn(r + 400.0) > drawn(r + 300.0));
    }

    /// The finger's travel read back from where Home is drawn is the travel (diag-pull pull-6).
    #[test]
    fn undrawn_reads_back_the_fingers_travel() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        for d in (0..600).map(|d| d as f32) {
            let back = undrawn(drawn(d));
            assert!((back - d).abs() < 1e-2 * d.max(1.0), "{d}: {back}");
        }
        wear(settings_from(&[("searchBar", "always")]));
        for d in [0.0f32, 5.0, 60.0, 300.0] {
            assert!((undrawn(drawn(d)) - d).abs() < 1e-2 * d.max(1.0));
        }
        wear(settings_from(&[]));
        // a spring's follow-through may stand deeper than any finger draws (the band never
        // draws its whole 260): read as the deepest travel, never infinite or below zero
        let mut last = 0.0f32;
        for sp in [1.0f32, 3.0, 5.5, 6.0, 6.5, 8.0, 20.0] {
            let u = undrawn(sp);
            assert!(u.is_finite() && u >= last, "{sp}: {u}");
            last = u;
        }
    }

    /// Round 4: what was found takes the tiles' place straight with the finger's travel, from
    /// a quarter of the way, all in at the mark where letting go opens search (it was a third
    /// in there, fading in over 16 pt while it stood still); the two never stand at full
    /// together. (Changed from round 17's check: the change makes the old numbers wrong.)
    #[test]
    fn home_gives_way_under_the_finger() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        // nothing yet for the first sixth of the pull …
        assert_eq!(gives_way(0.15, 0.0), 0.0);
        assert_eq!(reveal(0.15), 0.0);
        // … over the field's whole way down: about half at the mark where letting go opens
        // search, all in with the field in its place, eased at both ends
        assert!((0.45..0.65).contains(&reveal(0.62)), "{}", reveal(0.62));
        assert!((reveal(1.0) - 1.0).abs() < 1e-6);
        assert!(reveal(0.2) < 0.02 && reveal(0.95) > 0.98);
        assert!((reveal(0.575) - 0.5).abs() < 1e-3);
        // once search is open it is open, wherever the field is on its way
        assert_eq!(gives_way(0.1, 1.0), 1.0);
        // with the field always there the tiles stay until search opens
        wear(settings_from(&[("searchBar", "always")]));
        assert_eq!(gives_way(0.9, 0.0), 0.0);
        assert_eq!(reveal(0.9), 0.0);
        wear(settings_from(&[]));
    }

    pub(crate) fn pull_at(sp: f32, go: f32) -> Pull {
        Pull::with(Canvas::new(1, 1), None, sp, go, 0)
    }

    /// A finger that takes hold of Home while search closes stops `sp` alone: what was found
    /// and the keyboard go on closing on their own glides (os/shell.js: the pull's `onStart`
    /// is `sp.stop()`), and the pull keeps drawing frames for them (home-11).
    #[test]
    fn caught_while_closing_go_and_the_keyboard_go_on() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut p = pull_at(1.0, 1.0);
        let t0 = Instant::now();
        p.close(0.0, t0);
        p.step_at(t0 + Duration::from_millis(60));
        let (go, kb) = (p.go.value, p.keyboard.value);
        assert!(go < 1.0 && go > 0.0);
        // the finger takes hold
        p.follow(0.0);
        assert!(p.target.is_none());
        let sp = p.sp.value;
        assert!(p.gliding(), "frames go on for go and the keyboard");
        assert!(!p.step_at(t0 + Duration::from_millis(120)), "not at rest: the finger holds sp");
        assert!(p.go.value < go && p.keyboard.value < kb, "{} {}", p.go.value, p.keyboard.value);
        assert!((p.sp.value - sp).abs() < 1e-4, "sp is the finger's");
        p.step_at(t0 + Duration::from_secs(2));
        assert_eq!((p.go.value, p.keyboard.value), (0.0, 0.0));
        assert!(!p.gliding());
    }

    /// A finger landing on a pull on its way stops it where it is drawn and leads it from
    /// there, through the rubber band: no jump (diag-pull pull-6: 4 to 44 pt).
    #[test]
    fn a_pull_caught_on_its_way_does_not_jump() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let r = reach();
        for extra in [20.0f32, 60.0, 150.0, 300.0] {
            // pulled past the field, let go thrown up hard enough to close: on its way back
            let mut p = pull_at(drawn(r + extra), 0.0);
            let t0 = Instant::now();
            p.release_at(-4000.0, t0);
            assert_eq!(p.target, Some(0.0), "{extra}");
            p.step_at(t0 + Duration::from_millis(40));
            let before = p.sp.value;
            assert!(p.take_hold(300.0, 1, t0 + Duration::from_millis(45)));
            assert_eq!(p.sp.value, before, "stopped where it is drawn");
            p.follow(0.0);
            assert!((p.sp.value - before).abs() * r < 0.05, "{extra}: {} from {before}", p.sp.value);
            // and the finger moves it on through the band from there
            p.follow(10.0);
            assert!(p.sp.value > before);
        }
    }

    /// A kept notification is not drawn by Home: the presented rows are
    /// still the tiles, and the pull takes them as they are (home-5).
    #[test]
    fn a_kept_notice_does_not_make_the_pull_draw_home_whole() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let home = Home::new();
        let mut s = state();
        assert!(plain(&home, false));
        s.notice = Some("CHAT · new message".into());
        assert!(plain(&home, false));
        assert!(!plain(&home, true), "closing search draws the tiles (or takes them kept)");
    }

    /// The tiles' picture of the pull that opened search is kept, and the close takes it back
    /// while Home is still what it shows; anything that changes the tiles drops it (home-6).
    #[test]
    fn closing_search_takes_back_the_tiles_of_the_pull_that_opened_it() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let sig = tiles_sig(&home, &s);
        let mut marked = Canvas::new(W, H);
        marked.px[12345] = 0xff12_3456;
        let mut p = pull_at(1.0, 1.0);
        p.tiles = marked;
        p.sig = sig;
        p.target = Some(1.0);
        drop(p);
        // a lamp lit since: not Home as it is
        let mut lit = s.clone();
        lit.running.insert("/apps/notes".into());
        assert_ne!(tiles_sig(&home, &lit), sig);
        assert!(take_kept(tiles_sig(&home, &lit)).is_none());
        // kept again, and taken back unchanged
        let mut p = pull_at(1.0, 1.0);
        let mut marked = Canvas::new(W, H);
        marked.px[12345] = 0xff12_3456;
        p.tiles = marked;
        p.sig = sig;
        p.target = Some(1.0);
        drop(p);
        let (back, _) = take_kept(sig).expect("kept");
        assert_eq!(back.px[12345], 0xff12_3456);
        assert!(take_kept(sig).is_none(), "taken once");
        // a pull let go closed keeps nothing
        let mut p = pull_at(0.0, 0.0);
        p.tiles = Canvas::new(W, H);
        p.sig = sig;
        p.target = Some(0.0);
        drop(p);
        assert!(take_kept(sig).is_none());
        // scrolled is another picture
        home.scroll = 3.0;
        assert_ne!(tiles_sig(&home, &s), sig);
    }

    /// Search's picture drawn ahead is drawn again when what it shows changes, not when Home
    /// is drawn for something else (home-14).
    #[test]
    fn search_drawn_ahead_stays_until_what_it_shows_changes() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let fonts = Fonts::faceplate();
        forget();
        while !prepare(&mut home, &s, &fonts) {}
        // (round 4: a pull takes the picture itself and gives it back when it ends)
        let (taken, ink) = ready("", results_sig(&home, &s)).expect("ready");
        give_ahead(taken, ink.unwrap_or_else(Ink::new), String::new(), results_sig(&home, &s));
        // the status changed (a lamp, the minute): what is found is the same picture
        let mut other = s.clone();
        other.running.insert("/apps/notes".into());
        other.notice = Some("x".into());
        assert_eq!(results_sig(&home, &other), results_sig(&home, &s));
        assert!(prepare(&mut home, &other, &fonts), "nothing to draw again");
        // another application: drawn again
        other.apps.pop();
        assert_ne!(results_sig(&home, &other), results_sig(&home, &s));
        assert!(!prepare(&mut home, &other, &fonts));
        assert!(ready("", results_sig(&home, &other)).is_none());
    }

    /// Stepping back for search the tiles are sampled between pixels while they are well seen:
    /// a row of one-pixel stripes gives the tones between, not only its two (a shimmer of
    /// columns dropping in and out); the columns are worked out once per scale (home-24).
    #[test]
    fn home_steps_back_sampled_between_pixels() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        let fonts = Fonts::faceplate();
        let mut p = pull_at(0.0, 0.0);
        let mut stripes = Canvas::new(W, H);
        for (n, px) in stripes.px.iter_mut().enumerate() {
            *px = if n % 2 == 0 { 0xff00_0000 } else { 0xffff_ffff };
        }
        p.tiles = stripes;
        p.results = Some(Canvas::new(W, H));
        let mut cv = Canvas::new(W, H);
        // a fifth of the way: 0.988 of its size, still well seen
        p.at(0.0, 0.2);
        p.draw(&mut cv, &mut home, &s, &fonts);
        let row = &cv.px[H / 2 * W..H / 2 * W + W];
        let tones: std::collections::HashSet<u32> = row[40..W - 40].iter().copied().collect();
        assert!(tones.len() > 6, "{} tones", tones.len());
        let made = p.xpair_scale;
        p.draw(&mut cv, &mut home, &s, &fonts);
        assert_eq!(p.xpair_scale, made, "made once for a scale");
    }

    /// A finger let go in the rubber band moving on down: Home sets off at the speed it was
    /// drawn moving (the finger's times the band's slope there), carries on a little, turns
    /// and comes back to where the field belongs the way a list comes back, never past it.
    #[test]
    fn let_go_in_the_band_it_goes_on_with_the_speed_it_was_drawn_at() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let r = reach();
        // the slope is the band's own: the derivative of how far Home is drawn
        assert_eq!(band_slope(0.5), 1.0);
        for extra in [10.0f32, 60.0, 200.0] {
            let sp = drawn(r + extra);
            let h = 0.01;
            let numeric = (drawn(r + extra + h) - drawn(r + extra - h)) * r / (2.0 * h);
            assert!((band_slope(sp) - numeric).abs() < 1e-3, "{extra}: {} vs {numeric}", band_slope(sp));
        }
        // let go 80 px into the band moving down at 900 px a second: search opens
        let sp0 = drawn(r + 80.0);
        let mut p = pull_at(sp0, 0.0);
        let t0 = Instant::now();
        p.release_at(900.0, t0);
        assert_eq!(p.target, Some(1.0));
        // UIKit's way back (scroll.rs): the finger's speed, as Home was drawn moving, is the
        // speed term the band is let go with
        let (s0, u0) = ((sp0 - 1.0) * r, 900.0 * band_slope(sp0));
        let mut least = f32::MAX;
        for ms in (8..1500).step_by(8) {
            p.step_at(t0 + Duration::from_millis(ms));
            let (s, ds) = scroll::bounce(s0, u0, ms as f32 / 1000.0);
            if !scroll::bounced(s, ds) {
                assert!((p.sp.value - (1.0 + s / r)).abs() * r < 0.01, "{ms} ms: {} vs {}", p.sp.value, 1.0 + s / r);
            }
            least = least.min(p.sp.value);
        }
        // let go moving on down fast 200 into the band it carries on before it turns
        let sp1 = drawn(r + 200.0);
        let mut q = pull_at(sp1, 0.0);
        q.release_at(6000.0, t0);
        q.step_at(t0 + Duration::from_millis(16));
        assert!(q.sp.value > sp1, "{} from {sp1}", q.sp.value);
        assert!(least >= 1.0 - 1e-4, "never past its place: {least}");
        assert_eq!(p.sp.value, 1.0);
        // let go the same way at the field's place (no band): the finger's speed as it is
        assert_eq!(band_slope(1.0), 1.0);
    }

    /// Pulled into the band, held, let go still (the owner's usual pull): it leaves at once,
    /// at the lists' own rate (scroll.rs's bounce: 15 % of the way in the first frame, the
    /// glide took 4 %), and ends exactly at the field, never past it.
    #[test]
    fn let_go_still_in_the_band_it_comes_back_as_a_list_does() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let r = reach();
        let sp0 = drawn(r + 60.0);
        let mut p = pull_at(sp0, 0.0);
        let t0 = Instant::now();
        p.release_at(0.0, t0);
        assert_eq!(p.target, Some(1.0));
        p.step_at(t0 + Duration::from_micros(16_667));
        let first = (sp0 - p.sp.value) / (sp0 - 1.0);
        assert!(first >= 0.15, "{first}");
        let mut least = f32::MAX;
        let mut done = None;
        for f in 2..120 {
            let at = t0 + Duration::from_micros(16_667 * f);
            if p.step_at(at) && done.is_none() {
                done = Some(f);
            }
            least = least.min(p.sp.value);
        }
        assert!(least >= 1.0, "never past the field: {least}");
        assert_eq!(p.sp.value, 1.0);
        assert!(done.is_some_and(|f| f < 60), "{done:?}");
    }

    /// Let go still short of the field, opening: iOS's pull-to-search spring (0.8, 0.47 s),
    /// a hair past its place and back, at rest exactly at it.
    #[test]
    fn let_go_still_below_the_field_it_opens_on_ioss_spring() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let r = reach();
        let mut p = pull_at(0.7, 0.0);
        let t0 = Instant::now();
        p.release_at(0.0, t0);
        assert_eq!(p.target, Some(1.0));
        let (mut most, mut at_300) = (0.0f32, None);
        let mut rest = None;
        for ms in (4..1200).step_by(4) {
            let done = p.step_at(t0 + Duration::from_millis(ms));
            most = most.max(p.sp.value);
            // (the softer spring of 3 December: in its place within half a point by 400 ms)
            if ms == 400 {
                at_300 = Some(p.sp.value);
            }
            if done && rest.is_none() {
                rest = Some(ms);
            }
            // go and the keyboard on the glide: one way, never past their places
            assert!((0.0..=1.0).contains(&p.go.value) && p.kb_shift() >= 0);
        }
        assert!((most - 1.0) * r <= 0.5, "follows through a hair: {}", (most - 1.0) * r);
        assert!((at_300.unwrap() - 1.0).abs() * r < 0.5, "{at_300:?}");
        assert_eq!(p.sp.value, 1.0);
        assert!(rest.is_some_and(|ms| ms < 700), "{rest:?}");
    }

    /// Thrown open from half way at 600 pt/s: it runs past the field by a few points on the
    /// spring and settles there exactly (the finger's energy is not thrown away).
    #[test]
    fn a_throw_below_the_field_follows_through_and_settles() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let r = reach();
        let mut p = pull_at(0.5, 0.0);
        let t0 = Instant::now();
        p.release_at(600.0, t0);
        assert_eq!(p.target, Some(1.0));
        // it sets off at the finger's speed
        let v = p.sp.velocity(t0) * r;
        assert!((v - 600.0).abs() < 0.05 * 600.0, "{v}");
        let mut most = 0.0f32;
        let mut rest = None;
        for ms in (4..1500).step_by(4) {
            if p.step_at(t0 + Duration::from_millis(ms)) && rest.is_none() {
                rest = Some(ms);
            }
            most = most.max(p.sp.value);
        }
        let over = (most - 1.0) * r;
        assert!((4.0..9.0).contains(&over), "{over}");
        assert_eq!(p.sp.value, 1.0);
        assert!(rest.is_some_and(|ms| ms <= 800), "{rest:?}");
        // the snappy choice sets off faster from still, and follows through more
        SNAPPY.with(|s| s.set(true));
        let (mut a, mut b) = (pull_at(0.7, 0.0), pull_at(0.7, 0.0));
        a.release_at(0.0, t0);
        a.step_at(t0 + Duration::from_micros(16_667));
        SNAPPY.with(|s| s.set(false));
        b.release_at(0.0, t0);
        b.step_at(t0 + Duration::from_micros(16_667));
        assert!(a.sp.value > b.sp.value);
    }

    /// Closing (let go short of the mark, or thrown back up) glides to Home and never passes
    /// it: the tiles have no rows above the top of the glass or below its foot to show.
    #[test]
    fn closing_glides_and_never_passes_home() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        for (sp, speed) in [(0.5f32, 0.0f32), (0.45, -600.0), (0.9, -2000.0), (0.3, 50.0)] {
            let mut p = pull_at(sp, 0.0);
            let t0 = Instant::now();
            p.release_at(speed, t0);
            assert_eq!(p.target, Some(0.0), "{sp} {speed}");
            let mut last_go = p.go.value;
            for ms in (4..1500).step_by(4) {
                p.step_at(t0 + Duration::from_millis(ms));
                assert!(p.sp.value >= 0.0, "{sp} {speed}: {}", p.sp.value);
                assert!(p.go.value <= last_go && p.kb_shift() >= 0);
                last_go = p.go.value;
            }
            assert_eq!(p.sp.value, 0.0);
        }
    }

    /// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth" (canvas 907). Search, its field and its keyboard are one thing: none of them
    /// is further on its way than another in any picture of coming, going and turning round.
    #[test]
    fn search_and_its_keyboard_come_and_go_as_one() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let (mut p, mut now) = (pull_at(0.0, 0.0), Instant::now());
        for (up, pictures) in [(true, 9), (false, 6), (true, 60), (false, 60)] {
            if up { p.open(None, now) } else { p.close(0.0, now) }
            for k in 0..pictures {
                now += Duration::from_micros(16_667);
                p.step_at(now);
                let (field, page, keys) = (p.sp.value / rest(), p.go.value, p.keyboard.value);
                assert!((page - keys).abs() < 0.012 && (field - keys).abs() < 0.012, "{up} {k}: {field} {page} {keys}");
            }
        }
        assert_eq!((p.sp.value, p.go.value, p.kb_shift()), (0.0, 0.0, H as i32 - violet::keyboard::TOP));
    }

    /// A touch that opens or closes search (the field's key, a touch beside) is the one
    /// movement: from rest, critically damped, never past its place.
    #[test]
    fn a_touch_opens_and_shuts_search_on_the_glide() {
        let _look = violet::faceplate::look::hold_worn();
        use super::{COMES, GOES};
        wear(settings_from(&[]));
        let mut p = pull_at(0.0, 0.0);
        let t0 = Instant::now();
        p.open(None, t0);
        assert_eq!(p.target, Some(1.0));
        let mut last = (p.sp.value, p.go.value, p.keyboard.value);
        let mut first = None;
        let mut at_response = None;
        let mut rest = None;
        let open = (COMES * 1000.0).round() as u64;
        for ms in (5..1000).step_by(5) {
            let done = p.step_at(t0 + Duration::from_millis(ms));
            assert!(p.sp.value >= last.0 && p.go.value >= last.1 && p.keyboard.value >= last.2);
            assert!(p.sp.value <= 1.0 && p.go.value <= 1.0 && p.keyboard.value <= 1.0);
            last = (p.sp.value, p.go.value, p.keyboard.value);
            if ms == 15 {
                first = Some(p.go.value);
            }
            if ms == open {
                at_response = Some(p.go.value);
            }
            if done {
                rest = Some(ms);
                break;
            }
        }
        let g = first.unwrap();
        assert!(g > 0.0 && g < 0.1, "{g}");
        assert!(at_response.unwrap() >= 0.9);
        assert!(rest.is_some_and(|ms| ms < 2 * open), "{rest:?}");
        assert_eq!((p.sp.value, p.go.value, p.keyboard.value), (1.0, 1.0, 1.0));
        let t1 = Instant::now();
        p.close(0.0, t1);
        p.step_at(t1 + Duration::from_millis(15));
        assert!(p.go.value > 0.9 && p.go.value < 1.0, "{}", p.go.value);
        p.step_at(t1 + Duration::from_secs_f32(GOES));
        assert!((0.0..=0.1).contains(&p.go.value), "{}", p.go.value);
        p.step_at(t1 + Duration::from_secs(2));
        assert_eq!((p.sp.value, p.go.value, p.keyboard.value), (0.0, 0.0, 0.0));
    }

    #[test]
    fn letting_go_opens_search_past_0_62_or_when_thrown() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        assert!(!opens(0.6, 0.0) && opens(0.63, 0.0));
        // a short pull that is thrown downward still opens: project(v) = v / 1000 · 0.99 / 0.01
        assert!(opens(0.3, 200.0));
        // thrown back up it does not
        assert!(!opens(0.9, -300.0));
        // with the field always there any pull past half opens
        wear(settings_from(&[("searchBar", "always")]));
        assert!(opens(0.51, 0.0) && (drawn(10.0) - rubberband(10.0, BAND) / reach()).abs() < 1e-6);
        wear(settings_from(&[]));
    }

    const FIELD_INK: u32 = 0xff10_2030;
    const FOUND_INK: u32 = 0xff40_5060;

    /// Search's picture with the field in one flat tone and, in the gap between the field and
    /// the agent's key, a mark where the first row of what was found stands (nothing else).
    fn marked_results() -> Canvas {
        let chassis = fp::look().ground.chassis;
        let mut results = Canvas::new(W, H);
        results.fill(results.bounds(), chassis);
        let field = crate::bento::field();
        results.fill(field, FIELD_INK);
        let found_top = fp::px(FIELD_Y + reach());
        results.fill(Rect::new(field.x1, found_top, field.x1 + 4, found_top + fp::px(81.0)), FOUND_INK);
        results
    }

    /// The first row with anything but ground between columns `x0` and `x1`.
    fn first_row_in(cv: &Canvas, x0: i32, x1: i32) -> Option<i32> {
        let chassis = fp::look().ground.chassis;
        (0..H).find(|&y| cv.px[y * W + x0 as usize..y * W + x1 as usize].iter().any(|&p| p != chassis)).map(|y| y as i32)
    }

    /// Round 4 (the owner: "the 4 suggested icons to move also smoothly physically ... with
    /// real physics down"): the field comes from under the band at the very top of the glass,
    /// no edge at 36; what was found hangs the seam under it from the first pixel and rides
    /// down with it, seen once the tiles are as good as gone (version 28: they were read through each other until then).
    #[test]
    fn the_field_comes_from_the_top_and_what_was_found_rides_under_it() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        let fonts = Fonts::faceplate();
        let chassis = fp::look().ground.chassis;
        let mut p = pull_at(0.0, 0.0);
        let mut tiles = Canvas::new(W, H);
        tiles.fill(tiles.bounds(), chassis);
        p.tiles = tiles;
        p.results = Some(marked_results());
        let mut cv = Canvas::new(W, H);
        let seam = fp::px(FIELD_Y + reach()) - fp::px(FIELD_Y);
        let mut last_found_alpha = 0.0f32;
        for d in (2..=80).step_by(2).map(|d| d as f32) {
            p.follow(d);
            let shown = p.draw(&mut cv, &mut home, &s, &fonts);
            let sp = p.position();
            let field_top = fp::px(FIELD_Y + sp * reach() - reach());
            let field = crate::bento::field();
            let seen = first_row_in(&cv, field.x0, field.x1);
            if field_top + fp::px(size::CONTROL_MD) > 0 && smoothstep(0.0, 0.4, sp) > 0.02 {
                let at = seen.unwrap_or_else(|| panic!("{d}: no field"));
                assert!((at - field_top.max(0)).abs() <= 1, "{d}: field at {at}, {field_top} expected");
                if field_top < fp::px(device::HANDSET.safe_top) {
                    assert_eq!(shown.y0, 0, "{d}: rows under the band presented");
                }
            }
            // what was found: exactly the seam under the field, wherever it is
            let (tiles, a) = swap(reveal(sp));
            assert!(tiles.min(a) < 0.12, "{d}: names are read through names: {tiles} {a}");
            if a > 0.02 {
                let found = first_row_in(&cv, field.x1, field.x1 + 4).unwrap_or_else(|| panic!("{d}: nothing found"));
                assert!((found - (field_top + seam)).abs() <= 1, "{d}: found at {found}, field {field_top}");
            }
            assert!(a >= last_found_alpha, "only ever more as the finger goes on");
            last_found_alpha = a;
        }
        assert_eq!(last_found_alpha, 1.0);
    }

    /// The field passes under the band at the top: rows under the band are drawn (no edge),
    /// and once it is below them for a frame they are left out of what is presented.
    #[test]
    fn rows_under_the_band_are_drawn_while_the_field_is_there() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        let fonts = Fonts::faceplate();
        let chassis = fp::look().ground.chassis;
        let band = fp::px(device::HANDSET.safe_top) as usize;
        let mut p = pull_at(0.0, 0.0);
        let mut tiles = Canvas::new(W, H);
        tiles.fill(tiles.bounds(), chassis);
        p.tiles = tiles;
        p.results = Some(marked_results());
        let mut cv = Canvas::new(W, H);
        p.follow(14.0);
        p.draw(&mut cv, &mut home, &s, &fonts);
        assert!(cv.px[50 * W..band * W].iter().any(|&x| x != chassis), "the field under the band, no cut at 36");
        p.follow(60.0);
        let a = p.draw(&mut cv, &mut home, &s, &fonts);
        let b = p.draw(&mut cv, &mut home, &s, &fonts);
        assert_eq!(a.y0, 0, "the frame after it left still presents the rows it left");
        assert_eq!(b.y0, band as i32);
        assert!(cv.px[..band * W].iter().all(|&x| x == chassis));
    }

    /// Search asked for by the field's key with Home scrolled (the field always there): the
    /// tiles under the band move and fade with the others, so every frame is presented from
    /// the top (they stood there unpresented, a stale strip under the band).
    #[test]
    fn tiles_under_the_band_are_presented_with_the_rest() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[("searchBar", "always")]));
        let fonts = Fonts::faceplate();
        let mut s = state();
        // (Home far taller than the glass)
        let more = "camera weather messages calendar scorekeeper dice tips x1 x2 x3 x4 x5 x6 x7 x8";
        s.apps.extend(more.split(' ').map(|n| crate::ui::App { name: n.into(), title: n.into() }));
        s.now = None;
        let band = fp::px(device::HANDSET.safe_top);
        for (scroll, under) in [(0.0f32, false), (60.0, true)] {
            let mut home = Home::new();
            home.arrange(&s.apps);
            home.scroll = scroll.min(home.max_scroll());
            let mut presented = Canvas::new(W, H);
            let all = presented.bounds();
            home.draw(&mut presented, &fonts, &s, all);
            let mut p = Pull::begin(&mut home, &s, &fonts, &presented);
            assert!(!under || home.scroll > 30.0, "Home scrolls: {}", home.max_scroll());
            assert_eq!(p.tiles_upper, under, "{scroll}");
            p.results = Some(marked_results());
            p.at(0.0, 0.5);
            let mut cv = Canvas::new(W, H);
            p.draw(&mut cv, &mut home, &s, &fonts);
            let second = p.draw(&mut cv, &mut home, &s, &fonts);
            assert_eq!(second.y0, if p.tiles_upper { 0 } else { band }, "{scroll}");
        }
        wear(settings_from(&[]));
    }

    /// The pull's picture of search has no caret (the field is focused once search is open,
    /// os/shell.js `openSearch(true)` on the release; look-6), and the caret laid over it
    /// alone is what Home draws.
    #[test]
    fn the_moving_field_has_no_caret() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let fonts = Fonts::faceplate();
        forget();
        while !prepare(&mut home, &s, &fonts) {}
        let (pic, _) = ready("", results_sig(&home, &s)).unwrap();
        // laid over it alone, it is Home's search with its caret
        let mut with = Canvas::new(W, H);
        home.searching = true;
        let mut released = s.clone();
        released.pressed = None;
        let all = with.bounds();
        home.draw(&mut with, &fonts, &released, all);
        let mut without = Canvas::new(W, H);
        without.px.copy_from_slice(&pic.px);
        home.draw_caret(&mut without);
        let field = crate::bento::field();
        let (n, at) = violet::still::differs(&pic, field, &without, (0, 0)).expect("there was none in the picture");
        assert!(n <= 4 * 60, "it alone is new: {n} pixels from {at:?}");
        for y in field.y0..field.y1 {
            let row = y as usize * W;
            assert_eq!(&with.px[row..row + W], &without.px[row..row + W], "row {y}");
        }
    }

    /// The rows made once and copied, and the rows without ink left out, give the frame every
    /// pixel made would (diag-pull pull-5's check, on Home's own pictures and a typed query).
    #[test]
    fn the_quick_frame_is_the_frame() {
        let _look = violet::faceplate::look::hold_worn();
        for settings in [settings_from(&[]), settings_from(&[("tones", "lead"), ("fullIcon", "large")])] {
            wear(settings);
            let mut home = Home::new();
            let s = state();
            home.arrange(&s.apps);
            let fonts = Fonts::faceplate();
            let mut presented = Canvas::new(W, H);
            let all = presented.bounds();
            home.draw(&mut presented, &fonts, &s, all);
            for query in ["", "ca"] {
                home.query = query.into();
                let mut a = Pull::begin(&mut home, &s, &fonts, &presented);
                let mut b = Pull::begin(&mut home, &s, &fonts, &presented);
                b.opt = false;
                let (mut ca, mut cb) = (Canvas::new(W, H), Canvas::new(W, H));
                for (sp, go) in [(0.2, 0.0), (0.4, 0.0), (0.5, 0.0), (0.62, 0.0), (0.7, 0.0), (0.8, 0.0), (1.0, 0.0), (1.5, 0.0), (1.0, 0.3), (1.0, 1.0), (0.3, 0.6)] {
                    a.at(sp, go);
                    b.at(sp, go);
                    a.draw(&mut ca, &mut home, &s, &fonts);
                    b.draw(&mut cb, &mut home, &s, &fonts);
                    let differ = ca.px.iter().zip(cb.px.iter()).filter(|(x, y)| x != y).count();
                    assert_eq!(differ, 0, "{query:?} at {sp}/{go}");
                }
            }
            home.query.clear();
        }
        wear(settings_from(&[]));
    }

    /// In search (round 4, the owner): the field and what was found pulled down give like
    /// rubber, as much as the pull past the field does, and come back exactly, the lists' way;
    /// pushed up they go under the band; the keyboard does not move.
    #[test]
    fn in_search_the_field_stretches_and_comes_back() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let fonts = Fonts::faceplate();
        home.searching = true;
        let mut screen = Canvas::new(W, H);
        let all = screen.bounds();
        home.draw(&mut screen, &fonts, &s, all);
        let kb_top = violet::keyboard::TOP as usize;
        let keys: Vec<u32> = screen.px[kb_top * W..].to_vec();
        let t = 1_000_000u64;
        let mut p = Pull::stretch(&mut home, &s, &fonts, &screen, 400.0, t);
        p.kb_was = None;
        // down by 100 (past the slop the touch already took)
        for k in 1..=10u64 {
            p.stretch_to(400.0 + 10.0 * k as f32, t + 8_000 * k);
        }
        let down = (p.position() - 1.0) * reach();
        assert!((down - 100.0 * 260.0 * 0.55 / (260.0 + 55.0)).abs() < 0.5, "{down}");
        let mut cv = Canvas::new(W, H);
        cv.px.copy_from_slice(&screen.px);
        let shown = p.draw(&mut cv, &mut home, &s, &fonts);
        assert_eq!(&cv.px[kb_top * W..], &keys[..], "the keyboard does not move");
        let _ = shown;
        // let go still: back exactly, never past
        let t0 = Instant::now();
        p.stretch_up(t + 8_000 * 10 + 80_000, t0);
        assert_eq!(p.target, Some(1.0));
        let mut least = f32::MAX;
        let mut done = false;
        for f in 1..200 {
            done |= p.step_at(t0 + Duration::from_micros(16_667 * f));
            least = least.min(p.position());
        }
        assert!(done && p.position() == 1.0, "{}", p.position());
        assert!((1.0 - least) * reach() <= 0.6, "{least}");
        // pushed up 60: up by the band, under the status band
        let mut p = Pull::stretch(&mut home, &s, &fonts, &screen, 400.0, t);
        for k in 1..=6u64 {
            p.stretch_to(400.0 - 10.0 * k as f32, t + 8_000 * k);
        }
        let up = (1.0 - p.position()) * reach();
        assert!((up - 60.0 * 260.0 * 0.55 / (260.0 + 33.0)).abs() < 0.5, "{up}");
        let shown = p.draw(&mut cv, &mut home, &s, &fonts);
        assert_eq!(shown.y0, 0);
        assert!(shown.y1 <= violet::keyboard::TOP, "the keyboard's rows are not presented: {}", shown.y1);
        let band = fp::px(device::HANDSET.safe_top) as usize;
        let chassis = fp::look().ground.chassis;
        assert!(cv.px[..band * W].iter().any(|&x| x != chassis), "the field under the band");
        // the field is not faded however far it is pushed
        assert_eq!((256.0 * smoothstep(0.0, 0.4, p.position().max(p.floor))).round() as u32, 256);
        home.searching = false;
    }

    /// A stretch coming back is caught where it is drawn; a pull still opening is caught as
    /// search's stretch where it is drawn (no jump either way).
    #[test]
    fn a_stretch_and_an_opening_pull_are_caught_where_they_are() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let fonts = Fonts::faceplate();
        home.searching = true;
        let mut screen = Canvas::new(W, H);
        let all = screen.bounds();
        home.draw(&mut screen, &fonts, &s, all);
        let t = 1_000_000u64;
        let mut p = Pull::stretch(&mut home, &s, &fonts, &screen, 400.0, t);
        for k in 1..=10u64 {
            p.stretch_to(400.0 + 12.0 * k as f32, t + 8_000 * k);
        }
        let t0 = Instant::now();
        p.stretch_up(t + 88_000, t0);
        p.step_at(t0 + Duration::from_millis(50));
        let drawn_at = p.position();
        assert!(drawn_at > 1.0);
        assert!(p.take_hold(300.0, t + 200_000, t0 + Duration::from_millis(60)));
        assert_eq!(p.position(), drawn_at);
        p.stretch_to(300.5, t + 208_000);
        assert!((p.position() - drawn_at).abs() * reach() < 0.5);
        // an opening pull, caught on its spring
        let mut p = pull_at(0.7, 0.0);
        p.results = Some(Canvas::new(W, H));
        let t0 = Instant::now();
        p.release_at(400.0, t0);
        p.step_at(t0 + Duration::from_millis(60));
        let at = p.position();
        p.catch_open(300.0, t + 300_000);
        assert!(p.stretching() && p.target.is_none());
        assert!((p.position() - at).abs() < 1e-5);
        p.stretch_to(301.0, t + 308_000);
        assert!((p.position() - at).abs() * reach() < 1.0, "{} vs {at}", p.position());
        home.searching = false;
    }

    /// A stretch come to rest while what was found and the keyboard still go on (a pull caught
    /// on its way open): a new finger drags it from where that finger came down, with the
    /// lists' slop, not from where the finger before it took hold (a jump of the whole way
    /// between the two).
    #[test]
    fn a_stretch_at_rest_is_dragged_from_where_the_new_finger_lands() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut p = pull_at(0.7, 0.0);
        p.results = Some(Canvas::new(W, H));
        let t0 = Instant::now();
        p.release_at(400.0, t0);
        p.step_at(t0 + Duration::from_millis(20));
        let t = 1_000_000u64;
        p.catch_open(300.0, t);
        p.stretch_up(t + 8_000, t0 + Duration::from_millis(28));
        // the stretch comes back and stands; `go` and the keyboard still rise
        let mut now = t0 + Duration::from_millis(28);
        while p.sp_moving() {
            now += Duration::from_millis(4);
            assert!(!p.step_at(now), "go and the keyboard still move");
            assert!(now < t0 + Duration::from_secs(2));
        }
        assert!(p.stretching() && p.gliding(), "{} {}", p.go.value, p.keyboard.value);
        let rested = p.position();
        // another finger, far from the first
        assert!(!p.take_hold(520.0, t + 400_000, now), "nothing was moving");
        p.stretch_to(531.0, t + 408_000);
        assert!((p.position() - rested).abs() * reach() < 1.0, "{} from {rested}", p.position());
        p.stretch_to(560.0, t + 416_000);
        assert!(p.position() > rested, "it follows the new finger down");
    }

    /// Search closed by a touch while its stretch is still coming back sets off with the speed
    /// the stretch had there (it does not stop dead and start again).
    #[test]
    fn closing_a_stretch_on_its_way_back_keeps_its_speed() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let fonts = Fonts::faceplate();
        home.searching = true;
        let mut screen = Canvas::new(W, H);
        let all = screen.bounds();
        home.draw(&mut screen, &fonts, &s, all);
        let t = 1_000_000u64;
        let mut p = Pull::stretch(&mut home, &s, &fonts, &screen, 300.0, t);
        for k in 1..=10u64 {
            p.stretch_to(300.0 + 12.0 * k as f32, t + 8_000 * k);
        }
        let t0 = Instant::now();
        p.stretch_up(t + 8_000 * 10 + 60_000, t0);
        let at = t0 + Duration::from_millis(40);
        p.step_at(at);
        let back = {
            let s = p.stretch.as_ref().unwrap();
            -(s.at(at + Duration::from_millis(4)) - s.at(at)) / 0.004 / reach()
        };
        assert!(back < -0.5, "coming back up: {back}");
        p.close(0.0, at);
        let v = p.sp.velocity(at);
        assert!((v - back).abs() < 0.15 * back.abs(), "{v} vs {back}");
        home.searching = false;
    }

    /// The keyboard standing where it stood a frame ago is neither copied again nor presented;
    /// moved or drawn anew it is both.
    #[test]
    fn the_keyboard_standing_still_is_left_as_it_is() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        let fonts = Fonts::faceplate();
        let chassis = fp::look().ground.chassis;
        let mut p = pull_at(1.0, 1.0);
        let mut tiles = Canvas::new(W, H);
        tiles.fill(tiles.bounds(), chassis);
        p.tiles = tiles;
        p.results = Some(marked_results());
        let kb = violet::keyboard::TOP as usize;
        let mut cv = Canvas::new(W, H);
        let first = p.draw(&mut cv, &mut home, &s, &fonts);
        assert_eq!(first.y1, H as i32);
        assert_eq!(&cv.px[kb * W..], &p.results.as_ref().unwrap().px[kb * W..]);
        const MARK: u32 = 0xff01_0203;
        cv.px[kb * W] = MARK;
        let second = p.draw(&mut cv, &mut home, &s, &fonts);
        assert!(second.y1 <= kb as i32 && cv.px[kb * W] == MARK, "left as it is, not presented");
        // drawn anew (a key typed): copied and presented again
        p.kb_was = None;
        let third = p.draw(&mut cv, &mut home, &s, &fonts);
        assert!(third.y1 == H as i32 && cv.px[kb * W] != MARK);
    }

    /// A pull takes search's picture drawn ahead itself (no copy of 4.6 MB on its first frame)
    /// and gives it back when it ends, so the next pull finds it ready; changed under the pull
    /// (a key typed) it is not given back.
    #[test]
    fn the_picture_drawn_ahead_is_lent_to_a_pull_and_comes_back() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let fonts = Fonts::faceplate();
        let mut presented = Canvas::new(W, H);
        let all = presented.bounds();
        home.draw(&mut presented, &fonts, &s, all);
        forget();
        while !prepare(&mut home, &s, &fonts) {}
        let lent = AHEAD.with(|a| a.borrow().cv.as_ref().map(|c| c.px.as_ptr() as usize)).unwrap();
        let mut p = Pull::begin(&mut home, &s, &fonts, &presented);
        p.follow(20.0);
        let mut cv = Canvas::new(W, H);
        p.draw(&mut cv, &mut home, &s, &fonts);
        assert_eq!(p.results.as_ref().map(|c| c.px.as_ptr() as usize), Some(lent), "the picture itself");
        assert!(ready("", results_sig(&home, &s)).is_none(), "lent");
        drop(p);
        assert!(prepare(&mut home, &s, &fonts), "back, nothing to draw again");
        // a key typed while it was lent: drawn again ahead, not given back
        let mut p = Pull::begin(&mut home, &s, &fonts, &presented);
        p.follow(20.0);
        p.draw(&mut cv, &mut home, &s, &fonts);
        home.query = "c".into();
        p.redraw_results(&mut home, &s, &fonts, Rect::new(0, fp::px(FIELD_Y), W as i32, H as i32));
        drop(p);
        home.query.clear();
        assert!(!prepare(&mut home, &s, &fonts), "drawn again from the top");
    }

    #[test]
    fn bar_always_plain_copies_screen_and_clears_bar_rect() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[("searchBar", "always")]));
        let mut home = Home::new();
        let s = state();
        home.arrange(&s.apps);
        let fonts = Fonts::faceplate();
        assert!(plain(&home, false), "bar_always uses fast plain path");
        let mut presented = Canvas::new(W, H);
        home.draw(&mut presented, &fonts, &s, area());
        let p = Pull::begin(&mut home, &s, &fonts, &presented);
        let mut expected = Canvas::new(W, H);
        home.bar_hidden = true;
        home.draw(&mut expected, &fonts, &s, area());
        home.bar_hidden = false;
        let band = band_rows() as usize;
        let chassis = fp::look().ground.chassis;
        expected.px[..band * W].fill(chassis);
        assert_eq!(p.tiles.px[band * W..], expected.px[band * W..], "bar_always plain tiles match full bar_hidden draw");
        wear(settings_from(&[]));
    }

    pub(crate) fn state() -> State {
        let listing: String = crate::ui::BUILT_IN.iter().map(|(n, t)| format!("{n}\t{t}\n")).collect();
        State {
            now: None,
            apps: crate::ui::apps(&listing),
            running: Default::default(),
            pressed: None,
            notice: None,
            can_lock: false,
            shield: Default::default(),
            wifi: crate::ui::WifiStatus::Off,
            wifi_name: String::new(),
            wifi_joining: false,
            battery: -1,
            charging: false,
            listening: false,
            agent: Default::default(),
            setup: crate::ui::Setup::Ready,
            anim_tick: 0,
            row_scroll: [0; crate::ui::CATEGORY_COUNT],
            build: None,
            built: None,
            update: None,
            mac_offer: None,
            offer_sheet: None,
        }
    }

    /// Out of the phone's top edge search opens in its place (28 December 2026: "glitches and rigid transitions"): the field stands from the first picture on where it will stand, and where the one on the black goes to (find.rs of the edge); it only
    /// gets its light. Home's tiles hardly move, the keyboard only rises, and turned round on its way all of it goes back to the picture there was.
    #[test]
    fn under_the_top_edge_search_opens_in_its_place() {
        let _look = violet::faceplate::look::hold_worn();
        for dark in [false, true] {
            let (mut home, s, fonts) = crate::carrysim::home(if dark { &[("appearance", "dark")] } else { &[] });
            assert_eq!(crate::bento::field(), fp::bounds(12.0, 40.0, 336.0, 56.0), "apps/open/topedge/src/find.rs `homes` says the same");
            let mut c = Canvas::new(W, H);
            let all = c.bounds();
            home.draw(&mut c, &fonts, &s, all);
            let rest = c.px.to_vec();
            for turns in [None, Some(5), Some(11)] {
                let t0 = Instant::now();
                let at = |n: usize| t0 + Duration::from_secs_f64(n as f64 / 60.0);
                c.px.copy_from_slice(&rest);
                while !prepare(&mut home, &s, &fonts) {}
                let mut p = Pull::begin(&mut home, &s, &fonts, &c);
                p.under_the_edge_at(t0);
                let (mut all, mut keys) = (Vec::new(), Vec::new());
                for n in 0..80 {
                    if turns == Some(n) {
                        p.close(0.0, at(n));
                    }
                    let done = p.step_at(at(n));
                    p.draw(&mut c, &mut home, &s, &fonts);
                    all.push(c.px[80 * W..192 * W].to_vec());
                    keys.push(p.kb_shift());
                    if done {
                        break;
                    }
                }
                let n = all.len();
                assert!((12..60).contains(&n), "{turns:?}: {n} pictures");
                if turns.is_some() {
                    let differ = (80 * W..H * W).filter(|i| c.px[*i] != rest[*i]).count();
                    assert_eq!(differ, 0, "{turns:?}, dark {dark}: turned round it is Home as it was");
                    continue;
                }
                assert!(keys.windows(2).all(|k| k[1] <= k[0]) && *keys.last().unwrap() == 0, "the keyboard only rises: {keys:?}");
                // (a place in the field, at its head, in its middle and at its foot, where no word is: from the ground, or the tile that lay there, to the field, and never past it or back)
                let end = all[n - 1].clone();
                for (x, y) in [(300, 4), (300, 56), (300, 108), (600, 100), (40, 56)] {
                    let i = y * W + x;
                    let far: Vec<u32> = all.iter().map(|px| (px[i] & 255).abs_diff(end[i] & 255)).collect();
                    assert!(far[8..].iter().all(|f| *f <= 3), "{x}, {y}: it is there after eight pictures, before the edge is at it: {far:?}");
                }
                // (and its outline has never been anywhere else: right over it and under it there is only ground once the tiles have gone)
                assert!(all[12..].iter().all(|px| px[2 * W + 20] == px[W + 4] || (px[2 * W + 20] & 255).abs_diff(px[W + 4] & 255) < 4));
            }
        }
        wear(violet::faceplate::look::Settings::default());
    }

    /// The swipe back ends search from the middle of it too (28 December 2026: it did nothing there, and leaves every other page); what goes up or down, to the left, or only a little is none.
    #[test]
    fn a_swipe_to_the_right_ends_search() {
        // (from x 100 on, as a finger goes: at which of its touches)
        let when = |x: f32, dx: f32, dy: f32| (1..=40).find(|n| swiped_back(x, dx * *n as f32 / 40.0, dy * *n as f32 / 40.0)).map(|n| dx * n as f32 / 40.0);
        assert!(when(100.0, 190.0, 6.0).is_some_and(|dx| dx < 24.0), "{:?}", when(100.0, 190.0, 6.0));
        assert!(when(4.0, 120.0, 20.0).is_some_and(|dx| dx < 16.0), "{:?}", when(4.0, 120.0, 20.0));
        for (what, dx, dy) in [("to the left", -190.0, 4.0), ("down, a stretch", 20.0, 160.0), ("aslant", 90.0, 80.0), ("a touch that rolls", 9.0, 2.0)] {
            assert_eq!(when(180.0, dx, dy), None, "{what}");
        }
    }

    /// Out of an application, which is suggested first from then on, search's picture is another one: it is made in strips before search begins, and the first frame of that has it.
    #[test]
    fn the_picture_of_search_is_made_before_the_top_edge_has_it() {
        let _look = violet::faceplate::look::hold_worn();
        let (mut home, s, fonts) = crate::carrysim::home(&[]);
        let mut c = Canvas::new(W, H);
        let all = c.bounds();
        home.draw(&mut c, &fonts, &s, all);
        for (still, app) in [(false, "compass"), (true, "notes")] {
            while !prepare(&mut home, &s, &fonts) {}
            home.layout.recent.insert(0, app.into());
            assert!(ready(&home.query, results_sig(&home, &s)).is_none(), "what was drawn ahead is of before");
            let passes = (1..40).find(|_| made(&mut home, &s, &fonts, still)).unwrap();
            assert_eq!(passes, if still { 6 } else { 17 }, "so many turns of Home's loop, none of them long");
            let mut p = Pull::begin(&mut home, &s, &fonts, &c);
            p.under_the_edge_at(Instant::now());
            p.draw(&mut c, &mut home, &s, &fonts);
            assert!(p.ahead.is_some(), "the first frame of the search draws nothing of it anew");
        }
        wear(violet::faceplate::look::Settings::default());
    }

    /// For a film of the search out of the phone's top edge (apps/open/topedge/src/tests.rs `films`, TOPEDGE_PAGES): HOME_SEARCH=DIR writes what Home draws, picture after picture, from the moment the edge asks for it, `in-000.raw` on, and
    /// as it closes again, `out-000.raw` on (720 by 1600, BGRA); HOME_SEARCH_DARK=1 the dark one; HOME_SEARCH_APP=NAME: out of that application, whose tile it says.
    #[test]
    fn a_film_of_search_for_the_top_edge() {
        let Ok(dir) = std::env::var("HOME_SEARCH") else { return };
        let _look = violet::faceplate::look::hold_worn();
        let dark = std::env::var_os("HOME_SEARCH_DARK").is_some();
        let (mut home, mut s, fonts) = crate::carrysim::home(if dark { &[("appearance", "dark")] } else { &[] });
        s.apps = crate::carrysim::LIST.iter().map(|(n, t)| crate::ui::App { name: n.to_string(), title: t.to_string() }).collect();
        home.arrange(&s.apps);
        if let Ok(app) = std::env::var("HOME_SEARCH_APP") {
            let r = home.tile_rect(s.apps.iter().position(|a| a.name == app).unwrap()).unwrap();
            std::fs::write(format!("{dir}/tile"), format!("{} {} {} {}", r.x0, r.y0, r.width(), r.height())).unwrap();
            home.layout.recent.insert(0, app);
        }
        let mut c = Canvas::new(W, H);
        let all = c.bounds();
        home.draw(&mut c, &fonts, &s, all);
        let write = |c: &Canvas, name: String| std::fs::write(format!("{dir}/{name}.raw"), c.px.iter().flat_map(|p| (p | 0xff00_0000).to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        write(&c, "rest".into());
        while !prepare(&mut home, &s, &fonts) {}
        for (name, opens) in [("in", true), ("out", false)] {
            let t0 = Instant::now();
            let mut p = Pull::begin(&mut home, &s, &fonts, &c);
            if opens { p.under_the_edge_at(t0) } else { p.ready_to_close(&mut home, &s, &fonts); p.close(0.0, t0) }
            home.searching = opens;
            for n in 0..60 {
                let done = p.step_at(t0 + Duration::from_secs_f64(n as f64 / 60.0));
                p.draw(&mut c, &mut home, &s, &fonts);
                write(&c, format!("{name}-{n:03}"));
                if done {
                    break;
                }
            }
        }
        wear(violet::faceplate::look::Settings::default());
    }
}

/// Every pixel of `strip` is the same (an empty strip is).
fn all_one(strip: &[u32]) -> bool {
    let Some(&first) = strip.first() else { return true };
    // (eight at a time: most strips that are not plain differ early)
    let mut chunks = strip.chunks_exact(8);
    (&mut chunks).all(|c| c.iter().fold(0, |unlike, &p| unlike | (p ^ first)) == 0) && chunks.remainder().iter().all(|&p| p == first)
}
pub const COMES: f32 = 0.40;
pub const GOES: f32 = 0.36;
/// So many times as fast as everything else that opens and closes (`Glide`) that is: for what moves with a keyboard it draws itself.
pub fn pace(comes: bool) -> f32 {
    if comes { fp::spring::GLIDE_OPEN / COMES } else { fp::spring::GLIDE_CLOSE / GOES }
}
/// The keyboard's own time, for a `Glide` that is to be as long as it: what that is at a moment.
#[derive(Clone, Copy, Default, Debug)]
pub struct Time(Option<(Instant, Instant, f32)>);
impl Time {
    pub fn own(&self, now: Instant) -> Instant {
        self.0.map_or(now, |(own, at, pace)| own + now.saturating_duration_since(at).mul_f32(pace))
    }
    /// It comes (or goes) from `now` on, and `moves` already: the moment in its own time it does that at.
    pub fn begins(&mut self, comes: bool, moves: bool, now: Instant) -> Instant {
        let own = if moves { self.own(now) } else { now };
        self.0 = Some((own, now, pace(comes)));
        own
    }
}
