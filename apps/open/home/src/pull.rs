//! Pulling Home down for search (HANDOFF round 15, "Pull-down for search"; `shift()` and the
//! drag on Home in os/shell.js, ported as written).
//!
//! Two numbers. `sp`: how far Home is drawn down, in heights of what a pull uncovers (the
//! field and the seam under it: 1 = the field stands where it belongs). `go`: 0 Home, 1
//! search (the tiles have made room, what was found stands there). While the finger is down
//! the field and every tile move by the same amount, one to one until the field is down and
//! then less and less (a rubber band); let go, and it glides to where it belongs (round 27:
//! the one movement, `spring::Glide`, tau 0.085 s opening and 0.07 s closing, shortened by
//! the finger's speed; no bounce).
use crate::{
    bento::{Home, FIELD_Y},
    ui::State,
};
use std::time::Instant;
use violet::{
    canvas::mix_w,
    faceplate::{
        self as fp,
        spring::{project, rubberband, smoothstep, Glide},
        tokens::{device, gesture, layout, size},
    },
    Canvas, Fonts, Rect, H, W,
};

/// The size of the part a rubber band stretches against.
const BAND: f32 = 260.0;

/// What a pull has to uncover: the field and the seam under it.
pub fn reach() -> f32 {
    size::CONTROL_MD + layout::SEAM
}

/// Is the field always there (above the tiles), or does it come only with a pull.
fn always() -> bool {
    fp::look().is("searchBar", "always")
}

/// Letting go past this opens search.
fn threshold() -> f32 {
    if always() { 0.5 } else { 0.62 }
}

/// Everything under the band is drawn by the pull while it lasts.
pub fn area() -> Rect {
    Rect::new(0, fp::px(device::HANDSET.safe_top), W as i32, H as i32)
}

/// How far Home is drawn down for a finger that has travelled `d` px (in heights of `reach`).
pub fn drawn(d: f32) -> f32 {
    let (r, d) = (reach(), d.max(0.0));
    let free = if always() { 0.0 } else { r };
    (if d <= free { d } else { free + rubberband(d - free, BAND) }) / r
}

/// How far Home has given way to what is found (`c` in os/shell.js, round 17): with the
/// field pulled, already under the finger; with the field always there, only once search opens.
pub fn gives_way(sp: f32, go: f32) -> f32 {
    let go = go.clamp(0.0, 1.0);
    if always() { go } else { go.max(smoothstep(0.3, 0.95, sp)) }
}

/// Does a release at `sp` with the finger's speed (px a second, downward) open search.
pub fn opens(sp: f32, velocity: f32) -> bool {
    sp + project(velocity, gesture::DECELERATION_FAST) / reach() > threshold()
}

/// Search's picture drawn ahead: `ROWS` rows a frame while Home is idle, from the top of what
/// a pull draws down; `next` is the first row not yet drawn, `query` what it was drawn for.
struct Ahead {
    cv: Option<Canvas>,
    next: i32,
    query: String,
}

thread_local! {
    static AHEAD: std::cell::RefCell<Ahead> = const { std::cell::RefCell::new(Ahead { cv: None, next: 0, query: String::new() }) };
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
pub fn forget() {
    AHEAD.with(|a| a.borrow_mut().next = 0);
}

/// Draw the next strip of search's picture. True once all of it is there.
pub fn prepare(home: &mut Home, state: &State, fonts: &Fonts) -> bool {
    AHEAD.with(|a| {
        let a = &mut *a.borrow_mut();
        let r = area();
        if a.query != home.query {
            a.query = home.query.clone();
            a.next = 0;
        }
        if a.next >= r.y1 {
            return true;
        }
        let y0 = a.next.max(r.y0);
        let strip = Rect::new(0, y0, W as i32, (y0 + ROWS).min(r.y1));
        let cv = a.cv.get_or_insert_with(|| Canvas::new(W, H));
        let mut released = state.clone();
        released.pressed = None;
        let saved = home.searching;
        home.searching = true;
        cv.set_clip(strip);
        home.draw(cv, fonts, &released, strip);
        cv.set_clip(cv.bounds());
        home.searching = saved;
        a.next = strip.y1;
        a.next >= r.y1
    })
}

/// The picture drawn ahead, if all of it is there and it was drawn for this query.
fn ready(query: &str) -> Option<Canvas> {
    AHEAD.with(|a| {
        let a = &mut *a.borrow_mut();
        if a.next < area().y1 || a.query != query {
            return None;
        }
        let cv = a.cv.as_ref()?;
        let mut copy = spare();
        copy.px.copy_from_slice(&cv.px);
        Some(copy)
    })
}

pub struct Pull {
    tiles: Canvas,
    results: Option<Canvas>,
    sp: Glide,
    go: Glide,
    keyboard: Glide,
    /// Where search is going: Some(1.0) open, Some(0.0) Home; None while the finger leads.
    pub target: Option<f32>,
    /// Where `sp` was when the finger took hold of Home again.
    from: f32,
    /// Letting go here would open search: one tick each time that changes.
    over: bool,
    /// When search began to open or close by itself.
    since: Option<Instant>,
}

/// For pictures of search on its way (tools/faceplate_scenes_home27.py, on the host only):
/// `VIOLET_HOME_HOLD_MS` stops the glides that long after search began to open or close, as
/// the reference takes its picture `home-search-arriving` 200 ms after the key.
fn hold() -> Option<std::time::Duration> {
    static HOLD: std::sync::OnceLock<Option<std::time::Duration>> = std::sync::OnceLock::new();
    *HOLD.get_or_init(|| std::env::var("VIOLET_HOME_HOLD_MS").ok().and_then(|v| v.parse().ok()).map(std::time::Duration::from_millis))
}

impl Pull {
    pub fn begin(home: &mut Home, state: &State, fonts: &Fonts, presented: &Canvas) -> Self {
        let opened = home.searching;
        let mut tiles = spare();
        let mut released = state.clone();
        released.pressed = None;
        // the tiles as they stand on Home, without the field: the field is a layer of its own.
        // When the screen shows exactly that already (Home at rest, no field above the tiles,
        // nothing over them) it is taken as it is and only a pressed tile is drawn again: the
        // whole drawing took 70 to 85 ms on the phone, a stall at the start of every pull.
        let plain = !opened && !crate::bento::bar_always() && !home.editing && state.launch_error.is_none() && state.notice.is_none() && state.sheet.is_none();
        if plain {
            tiles.copy_rows(presented, area().y0, H as i32);
            if let Some(r) = state.pressed.and_then(|i| home.tile_rect(i)) {
                let r = r.inset(-fp::px(fp::tokens::press::TRAVEL) - 1).intersect(area());
                tiles.set_clip(r);
                home.draw(&mut tiles, fonts, &released, r);
                tiles.set_clip(tiles.bounds());
            }
        } else {
            home.searching = false;
            home.bar_hidden = true;
            home.draw(&mut tiles, fonts, &released, area());
            home.bar_hidden = false;
            home.searching = opened;
        }
        let results = opened.then(|| {
            let mut results = spare();
            results.copy_rows(presented, area().y0, H as i32);
            results
        });
        let p = if opened { 1.0 } else { 0.0 };
        Self {
            tiles,
            results,
            sp: Glide::at(if always() { 0.0 } else { p }),
            go: Glide::at(p),
            keyboard: Glide::at(p),
            target: None,
            from: 0.0,
            over: false,
            since: None,
        }
    }

    /// How far Home is drawn down now, in heights of what a pull uncovers.
    pub fn position(&self) -> f32 {
        self.sp.value
    }

    /// The finger has travelled `distance` px down since it took hold. Returns true when it
    /// crosses the point from which letting go would open search (one tick).
    pub fn follow(&mut self, distance: f32) -> bool {
        if self.target.is_some() {
            // caught again while it was still gliding
            self.from = self.sp.value * reach();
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

    /// The finger has let go with a speed in px a second (downward positive).
    pub fn release(&mut self, speed: f32) {
        if opens(self.sp.value, speed) {
            self.open(speed / reach())
        } else {
            self.close(speed / reach())
        }
    }

    /// Search opens (os/shell.js `openSearch`: `glideTo(sp, 1, { velocity })`, `glideTo(go,
    /// 1)`; the keyboard rises on the same glide): `velocity` the finger's, in heights of
    /// `reach` a second.
    fn open(&mut self, velocity: f32) {
        // search opening is felt (os/shell.js `openSearch`)
        violet::haptic("tick");
        let now = Instant::now();
        self.since = Some(now);
        self.target = Some(1.0);
        self.sp.to(if always() { 0.0 } else { 1.0 }, true, velocity, now);
        self.go.to(1.0, true, 0.0, now);
        self.keyboard.to(1.0, true, 0.0, now);
    }

    /// Search closes (`closeSearch`: the same glides, closing).
    fn close(&mut self, velocity: f32) {
        let now = Instant::now();
        self.since = Some(now);
        self.target = Some(0.0);
        self.sp.to(0.0, false, velocity, now);
        self.go.to(0.0, false, 0.0, now);
        self.keyboard.to(0.0, false, 0.0, now);
    }

    /// Open or close without a pull (a touch on the field, a touch beside the results).
    pub fn settle(&mut self, open: bool, velocity: f32) {
        if open { self.open(velocity) } else { self.close(velocity) }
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

    /// The glides at `now`.
    pub fn step_at(&mut self, now: Instant) -> bool {
        if self.target.is_none() {
            return false;
        }
        let now = match (hold(), self.since) {
            (Some(h), Some(at)) => now.min(at + h),
            _ => now,
        };
        self.sp.advance(now);
        self.go.advance(now);
        self.keyboard.advance(now);
        !(self.sp.moving() || self.go.moving() || self.keyboard.moving())
    }

    pub fn draw(&mut self, cv: &mut Canvas, home: &mut Home, state: &State, fonts: &Fonts) {
        let top = area().y0 as usize;
        let (v, g) = (self.sp.value, self.go.value.clamp(0.0, 1.0));
        let look = fp::look();
        let chassis = look.ground.chassis;
        let y = v * reach();
        let shift = fp::px(y);
        if self.results.is_none() {
            // what search looks like once it is open: the field, what was found, the keyboard;
            // drawn ahead while Home was idle (`prepare`), or now if it was not ready
            self.results = Some(ready(&home.query).unwrap_or_else(|| {
                let mut results = spare();
                results.fill(results.bounds(), fp::look().ground.chassis);
                let saved = home.searching;
                home.searching = true;
                home.draw(&mut results, fonts, state, area());
                home.searching = saved;
                results
            }));
        }
        let results = self.results.as_ref().unwrap();
        // the field: with "pull" it comes down from under the top edge with the pull
        let pull = !always();
        let bar_alpha = if pull { (256.0 * smoothstep(0.0, 0.4, v)).round() as u32 } else { 256 };
        let bar_shift = if pull { fp::px(y - reach()) } else { shift };
        let (bar_top, bar_bottom) = (fp::px(FIELD_Y), fp::px(FIELD_Y + size::CONTROL_MD));
        // c: how far Home has given way to what is found. Round 17: not only once the finger
        // has let go. While the field is pulled down the tiles already fade and the four small
        // pictures under the field come, so at the mark where letting go opens search (0.62)
        // Home is all but gone.
        let c = gives_way(v, g);
        // the tiles are drawn down with the field; they step back, drop away or are cut
        let mode = look.settings.get("searchMove");
        let (scale, tiles_shift, tile_alpha) = match mode {
            "cut" => (1.0, shift, if c > 0.5 { 0 } else { 256 }),
            "drop" => (1.0, shift + fp::px(smoothstep(0.1, 1.0, g) * (device::HANDSET.height - 88.0)), 256),
            _ => (1.0 - 0.06 * c, shift + fp::px(14.0 * c), (256.0 * (1.0 - smoothstep(0.05, 0.6, c))).round() as u32),
        };
        let tile_alpha = if c > 0.995 { 0 } else { tile_alpha };
        // what is found hangs under the field and goes where the field goes: down past its
        // place when Home is pulled far, up and away with it when search closes
        let found_alpha = (256.0 * smoothstep(0.25, 0.85, c)).round() as u32;
        let found_shift = fp::px((1.0 - smoothstep(0.2, 1.0, c)) * 16.0) + bar_shift;
        let kb_top = violet::keyboard::TOP;
        let kb_shift = ((H as i32 - kb_top) as f32 * (1.0 - self.keyboard.value.clamp(0.0, 1.0))).round() as i32;
        // the tiles step back about a point a fifth of the way down
        let anchor = (H as f32 - top as f32) * 0.2 + top as f32;
        let xmap: Vec<usize> = (0..W)
            .map(|x| {
                let sx = ((x as f32 + 0.5 - W as f32 * 0.5) / scale + W as f32 * 0.5).floor();
                if sx >= 0.0 && sx < W as f32 { sx as usize } else { W }
            })
            .collect();
        for row_y in top..H {
            let yi = row_y as i32;
            let row = &mut cv.px[row_y * W..(row_y + 1) * W];
            if yi >= kb_top + kb_shift {
                let start = (yi - kb_shift) as usize * W;
                row.copy_from_slice(&results.px[start..start + W]);
                continue;
            }
            let sy = ((row_y as f32 + 0.5 - anchor - tiles_shift as f32) / scale + anchor).floor();
            if tile_alpha > 0 && sy >= top as f32 && sy < H as f32 {
                let start = sy as usize * W;
                if scale == 1.0 && tile_alpha == 256 {
                    row.copy_from_slice(&self.tiles.px[start..start + W]);
                } else {
                    for (dest, &x) in row.iter_mut().zip(&xmap) {
                        *dest = if x >= W {
                            chassis
                        } else if tile_alpha == 256 {
                            self.tiles.px[start + x]
                        } else {
                            mix_w(chassis, self.tiles.px[start + x], tile_alpha)
                        };
                    }
                }
            } else {
                row.fill(chassis);
            }
            let from_bar = yi - bar_shift;
            if bar_alpha > 0 && from_bar >= bar_top && from_bar < bar_bottom {
                let start = from_bar as usize * W;
                for (dest, &src) in row.iter_mut().zip(&results.px[start..start + W]) {
                    if src != chassis {
                        *dest = if bar_alpha == 256 { src } else { mix_w(*dest, src, bar_alpha) };
                    }
                }
            }
            let from_found = yi - found_shift;
            if found_alpha > 0 && from_found >= bar_bottom && from_found < kb_top && from_bar >= bar_bottom {
                let start = from_found as usize * W;
                for (dest, &src) in row.iter_mut().zip(&results.px[start..start + W]) {
                    if src != chassis {
                        *dest = if found_alpha == 256 { src } else { mix_w(*dest, src, found_alpha) };
                    }
                }
            }
        }
    }
}

impl Drop for Pull {
    /// Its canvases go back to the spares for the next pull.
    fn drop(&mut self) {
        let tiles = std::mem::replace(&mut self.tiles, Canvas::new(0, 0));
        SPARE.with(|s| {
            let mut s = s.borrow_mut();
            if tiles.w == W && tiles.h == H {
                s.push(tiles);
            }
            if let Some(r) = self.results.take() {
                s.push(r);
            }
            s.truncate(2);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn home_gives_way_under_the_finger() {
        let _look = violet::faceplate::look::hold_worn();
        wear(settings_from(&[]));
        // nothing yet for the first third of the pull …
        assert_eq!(gives_way(0.3, 0.0), 0.0);
        // … at the mark where letting go opens search the tiles are at about a tenth
        let c = gives_way(0.62, 0.0);
        let tiles = 1.0 - smoothstep(0.05, 0.6, c);
        assert!((0.05..0.2).contains(&tiles), "{tiles}");
        // … and the four small pictures a third in
        let found = smoothstep(0.25, 0.85, c);
        assert!((0.25..0.45).contains(&found), "{found}");
        // once search is open it is open, wherever the field is on its way
        assert_eq!(gives_way(0.1, 1.0), 1.0);
        // with the field always on Home the tiles stay until search opens
        wear(settings_from(&[("searchBar", "always")]));
        assert_eq!(gives_way(0.9, 0.0), 0.0);
        wear(settings_from(&[]));
    }

    fn pull_at(sp: f32, go: f32) -> Pull {
        Pull { tiles: Canvas::new(1, 1), results: None, sp: Glide::at(sp), go: Glide::at(go), keyboard: Glide::at(go), target: None, from: 0.0, over: false, since: None }
    }

    #[test]
    fn search_glides_open_and_shut_and_never_passes_its_place() {
        let _look = violet::faceplate::look::hold_worn();
        use std::time::Duration;
        use violet::faceplate::spring::{GLIDE_CLOSE, GLIDE_OPEN};
        wear(settings_from(&[]));
        // let go past the mark, still: opening on the glide (response 0.35 s), from rest
        let mut p = pull_at(0.7, 0.0);
        let t0 = Instant::now();
        p.release(0.0);
        assert_eq!(p.target, Some(1.0));
        let mut last = (p.sp.value, p.go.value, p.keyboard.value);
        let mut first = None;
        let mut at_response = None;
        let mut rest = None;
        let open = (GLIDE_OPEN * 1000.0).round() as u64;
        for ms in (5..1000).step_by(5) {
            let now = t0 + Duration::from_millis(ms);
            let done = p.step_at(now);
            // no bounce: every value goes one way and none passes 1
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
        // under a tenth of the way at the first frame, nine tenths or more after one response
        // (the step's own clock is a hair behind t0), at rest within two
        let g = first.unwrap();
        assert!(g > 0.0 && g < 0.1, "{g}");
        let g = at_response.unwrap();
        assert!(g >= 0.9, "{g}");
        assert!(rest.is_some_and(|ms| ms < 2 * open), "{rest:?}");
        assert_eq!((p.sp.value, p.go.value, p.keyboard.value), (1.0, 1.0, 1.0));
        // closed: on its own response (0.32 s), down to 0 and not past it
        let t1 = Instant::now();
        p.settle(false, 0.0);
        p.step_at(t1 + Duration::from_millis(15));
        assert!(p.go.value > 0.9 && p.go.value < 1.0, "{}", p.go.value);
        p.step_at(t1 + Duration::from_secs_f32(GLIDE_CLOSE));
        assert!((0.0..=0.1).contains(&p.go.value), "{}", p.go.value);
        p.step_at(t1 + Duration::from_secs(2));
        assert_eq!((p.sp.value, p.go.value, p.keyboard.value), (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_throw_carries_the_glide_further_and_does_not_overshoot() {
        let _look = violet::faceplate::look::hold_worn();
        use std::time::Duration;
        wear(settings_from(&[]));
        // a short pull thrown down hard: the field starts at the hand's speed, not past 1, so
        // 100 ms in it is further down than one opened still
        let t0 = Instant::now();
        let mut still = pull_at(0.3, 0.0);
        still.settle(true, 0.0);
        let mut p = pull_at(0.3, 0.0);
        p.release(2000.0);
        assert_eq!(p.target, Some(1.0));
        p.step_at(t0 + Duration::from_millis(100));
        still.step_at(t0 + Duration::from_millis(100));
        let early = p.sp.value;
        assert!(early > still.sp.value, "{early} {}", still.sp.value);
        for ms in (105..800).step_by(5) {
            p.step_at(t0 + Duration::from_millis(ms));
            assert!(p.sp.value <= 1.0);
        }
        assert_eq!(p.sp.value, 1.0);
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
}
