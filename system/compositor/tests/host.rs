//! Host tests for the compositor (system/compositor), run by `make test-unit`:
//! the real scene rules, blits and composition code over arrays in place of
//! the framebuffer and the apps' surfaces. No files, ports or globals: every
//! test builds its own screen.
#![allow(dead_code)]

#[path = "../blit.rs"]
mod blit;
#[path = "../display.rs"]
mod display;
#[path = "../gate.rs"]
mod gate;
#[path = "../planes.rs"]
mod planes;
#[path = "../scene.rs"]
mod scene;
#[path = "../trusted.rs"]
mod trusted;
#[path = "../ui.rs"]
mod ui;
#[path = "../server.rs"]
mod server;
#[path = "../../../runtime/protocol.rs"]
mod protocol;
/// Display's requests (server.rs) over a fake board.
#[path = "server.rs"]
mod server_tests;

// protocol.rs's IPC and clock, which nothing here calls.
#[no_mangle]
extern "C" fn ipc_call(_slot: u32, _m: &mut protocol::Message) {}
#[no_mangle]
extern "C" fn ipc_receive(_slot: u32, _m: &mut protocol::Message) -> u32 {
    0
}
#[no_mangle]
extern "C" fn ipc_reply(_m: &mut protocol::Message) {}
#[no_mangle]
extern "C" fn ticks() -> u32 {
    0
}
#[no_mangle]
#[allow(non_upper_case_globals)]
static ticks_per_ms: u32 = 1000;
#[no_mangle]
extern "C" fn delay_ms(_ms: u32) {}
#[no_mangle]
extern "C" fn hold_cpu(_on: u32) {}

use display::{Compositor, Hardware, CLASSIC_H, CLASSIC_W, PIXELS, STATS_AT, TAIL_WORDS};
use scene::*;

/// A screen, sixteen built-in surfaces and a clock that advances `step`
/// ticks each time it is read (1000 ticks a millisecond).
struct Fake {
    screen: Vec<u32>,
    surfaces: Vec<Vec<u32>>,
    /// The Open Runtime's surface.
    open: Vec<u32>,
    /// Rows cleaned to memory.
    cleaned: Vec<(u32, u32)>,
    /// The Open Runtime's rows copied (true) and cleaned (false), in order.
    log: Vec<(bool, u32, u32)>,
    clock: u32,
    step: u32,
    rows_read: usize,
}

impl Fake {
    fn new() -> Fake {
        let mut seed = 0x1234_5678u32;
        let surfaces = (0..16)
            .map(|_| (0..CLASSIC_W * CLASSIC_H).map(|_| next(&mut seed)).collect())
            .collect();
        Fake { screen: vec![0xdead_0000; PIXELS + TAIL_WORDS], surfaces, open: vec![0; PIXELS], cleaned: Vec::new(), log: Vec::new(), clock: 0, step: 500, rows_read: 0 }
    }
    fn tail(&self) -> &[u32] {
        &self.screen[PIXELS..]
    }
}

impl Hardware for Fake {
    fn classic_row(&mut self, client: u32, y: usize, out: &mut [u32; CLASSIC_W]) {
        self.rows_read += 1;
        out.copy_from_slice(&self.surfaces[client as usize - 1][y * CLASSIC_W..(y + 1) * CLASSIC_W]);
    }
    fn scanout(&mut self) -> &mut [u32] {
        &mut self.screen
    }
    fn ticks(&mut self) -> u32 {
        self.clock = self.clock.wrapping_add(self.step);
        self.clock
    }
    fn ticks_per_ms(&mut self) -> u32 {
        1000
    }
    fn open_rows(&mut self, _buf: usize, r: Rect) {
        self.log.push((true, r.y0, r.y1));
        for y in r.y0..r.y1 {
            let (a, b) = ((y * W + r.x0) as usize, (y * W + r.x1) as usize);
            self.screen[a..b].copy_from_slice(&self.open[a..b]);
        }
    }
    fn clean(&mut self, y0: u32, y1: u32) {
        self.cleaned.push((y0, y1));
        self.log.push((false, y0, y1));
    }
}

/// The Open Runtime's surface is `surface` and it names `r` of it.
fn present(c: &mut Compositor, hw: &mut Fake, client: u32, surface: &[u32], r: Rect) -> Result<Rect, Refusal> {
    hw.open.copy_from_slice(surface);
    c.present_open(hw, client, r, 0)
}
fn compose(c: &mut Compositor, hw: &mut Fake, surface: &[u32]) {
    hw.open.copy_from_slice(surface);
    // The client handed this frame over (its surface 0).
    c.front.get_or_insert(0);
    c.compose_open(hw);
}

fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *seed ^ (*seed >> 15)
}

/// What the Display process did before it was the compositor: every pixel of
/// rows first..end three wide and four high.
fn old_display(screen: &mut [u32], surface: &[u32], first: usize, end: usize) {
    for y in first..end {
        for x in 0..240 {
            let color = surface[y * 240 + x];
            for dy in 0..4 {
                let pos = (4 * y + dy) * 720 + 3 * x;
                for dx in 0..3 {
                    screen[pos + dx] = color;
                }
            }
        }
    }
}

// ---- rectangles and damage ----

/// How much lower the band's line stands where a camera is beside it.
const L: u32 = ui::LOWER;

#[test]
fn rect_basics() {
    let a = Rect::new(10, 10, 20, 20);
    assert_eq!(a.area(), 100);
    assert!(Rect::new(5, 5, 5, 9).is_empty());
    assert_eq!(Rect::new(5, 5, 5, 9).area(), 0);
    assert_eq!(a.intersect(&Rect::new(15, 0, 30, 12)), Rect::new(15, 10, 20, 12));
    assert!(a.intersect(&Rect::new(20, 10, 30, 20)).is_empty());
    assert_eq!(a.bound(&Rect::new(0, 0, 0, 0)), a);
    assert_eq!(a.bound(&Rect::new(30, 5, 40, 12)), Rect::new(10, 5, 40, 20));
    // Sharing an edge counts as touching; a gap of one pixel does not.
    assert!(a.touches(&Rect::new(20, 10, 30, 20)));
    assert!(!a.touches(&Rect::new(21, 10, 30, 20)));
    assert!(a.contains(10, 10) && a.contains(19, 19));
    assert!(!a.contains(20, 10) && !a.contains(-1, 12) && !a.contains(12, -1));
}

#[test]
fn damage_covers_everything_added_and_stays_small() {
    let mut seed = 7u32;
    for round in 0..300 {
        let mut damage = Damage::new();
        // A coarse map of the screen: one cell for 8x8 pixels.
        let (cw, ch) = (W as usize / 8, H as usize / 8);
        let mut map = vec![false; cw * ch];
        for _ in 0..(1 + round % 40) {
            let x0 = next(&mut seed) % 90;
            let y0 = next(&mut seed) % 200;
            let w = 1 + next(&mut seed) % 12;
            let h = 1 + next(&mut seed) % 20;
            // Some rectangles hang over the screen's edge.
            let r = Rect::new(x0 * 8, y0 * 8, (x0 + w) * 8, (y0 + h) * 8);
            damage.add(r);
            let c = r.intersect(&SCREEN);
            for y in c.y0 / 8..c.y1 / 8 {
                for x in c.x0 / 8..c.x1 / 8 {
                    map[y as usize * cw + x as usize] = true;
                }
            }
        }
        let rects = damage.rects();
        assert!(rects.len() <= DAMAGE_RECTS);
        for (i, a) in rects.iter().enumerate() {
            assert!(!a.is_empty() && a.intersect(&SCREEN) == *a, "inside the screen: {a:?}");
            for b in &rects[i + 1..] {
                assert!(!a.touches(b), "{a:?} and {b:?} should be one");
            }
        }
        for y in 0..ch {
            for x in 0..cw {
                if map[y * cw + x] {
                    assert!(rects.iter().any(|r| r.contains(x as i32 * 8, y as i32 * 8)), "cell {x},{y} lost in round {round}");
                }
            }
        }
        assert!(damage.area() <= SCREEN.area());
    }
}

#[test]
fn damage_keeps_far_apart_changes_apart() {
    let mut d = Damage::new();
    d.add(Rect::new(0, 0, 720, 32)); // the band
    d.add(Rect::new(300, 1500, 420, 1560)); // a button near the bottom
    assert_eq!(d.rects().len(), 2);
    assert_eq!(d.area(), 720 * 32 + 120 * 60);
    // Not the 720 x 1560 a single bounding rectangle would redraw.
    let taken = d.take();
    assert!(d.is_empty() && taken.rects().len() == 2);
    // Empty and off-screen rectangles add nothing.
    d.add(Rect::new(5, 5, 5, 5));
    d.add(Rect::new(800, 0, 900, 10));
    assert!(d.is_empty());
}

// ---- the built-in apps' path, as the Display process runs it ----

#[test]
fn classic_present_matches_the_old_display_pixel_for_pixel() {
    let mut seed = 99u32;
    for client in [1u32, 2, 10, 14] {
        let mut hw = Fake::new();
        let mut c = Compositor::new();
        let mut want = hw.screen.clone();
        for _ in 0..12 {
            let first = next(&mut seed) % 400;
            let end = first + 1 + next(&mut seed) % (400 - first);
            let shown = c.present_classic(&mut hw, client, first, end).unwrap();
            assert_eq!(shown, Rect::new(0, 4 * first, 720, 4 * end));
            old_display(&mut want, &hw.surfaces[client as usize - 1].clone(), first as usize, end as usize);
            assert!(hw.screen[..PIXELS] == want[..PIXELS], "client {client} rows {first}..{end}");
        }
        // The whole surface.
        c.present_classic(&mut hw, client, 0, 400).unwrap();
        old_display(&mut want, &hw.surfaces[client as usize - 1].clone(), 0, 400);
        assert!(hw.screen[..PIXELS] == want[..PIXELS]);
    }
}

#[test]
fn classic_present_reads_each_source_row_once() {
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    c.present_classic(&mut hw, 1, 100, 150).unwrap();
    assert_eq!(hw.rows_read, 50);
}

#[test]
fn classic_present_refuses_what_is_not_a_band_of_the_surface() {
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    let before = hw.screen.clone();
    assert_eq!(c.present_classic(&mut hw, 1, 10, 10), Err(Refusal::Invalid));
    assert_eq!(c.present_classic(&mut hw, 1, 20, 10), Err(Refusal::Invalid));
    assert_eq!(c.present_classic(&mut hw, 1, 0, 401), Err(Refusal::Invalid));
    assert_eq!(c.present_classic(&mut hw, 0, 0, 10), Err(Refusal::NotFront));
    assert!(hw.screen == before, "a refused present drew");
    assert_eq!(c.budget.frames, 0);
}

#[test]
fn the_dirty_record_tells_the_viewer_which_rows_changed() {
    let mut hw = Fake::new();
    hw.screen[PIXELS..].fill(0);
    let mut c = Compositor::new();
    c.present_classic(&mut hw, 1, 10, 20).unwrap();
    assert_eq!(&hw.tail()[..4], &[0x5452_4944, 40, 80, 1]);
    // The viewer has not copied them yet: the next rows are merged in.
    c.present_classic(&mut hw, 1, 100, 110).unwrap();
    assert_eq!(&hw.tail()[..4], &[0x5452_4944, 40, 440, 2]);
    // The viewer caught up (it stores the sequence it copied in word 4).
    hw.screen[PIXELS + 4] = 2;
    c.present_classic(&mut hw, 1, 300, 301).unwrap();
    assert_eq!(&hw.tail()[..4], &[0x5452_4944, 1200, 1204, 3]);
    c.clear(&mut hw);
    assert_eq!(&hw.tail()[..4], &[0x5452_4944, 0, 1600, 4]);
    assert!(hw.screen[..PIXELS].iter().all(|&p| p == 0));
}

// ---- system rows are never a client's ----

fn full_surface(seed: &mut u32) -> Vec<u32> {
    (0..PIXELS).map(|_| next(seed) | 1).collect()
}

#[test]
fn no_submission_changes_a_band_row() {
    let mut seed = 5u32;
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    const BAND: u32 = 32;
    c.scene.set_band(BAND);
    c.scene.set_front(9, 1, 1).unwrap();
    c.scene.damage.take();
    // The system draws its band.
    assert_eq!(c.system_fill(&mut hw, Rect::new(0, 0, W, BAND), 0xff0c_0a10), Rect::new(0, 0, W, BAND));
    let surface = full_surface(&mut seed);
    for _ in 0..200 {
        let x0 = next(&mut seed) % W;
        let y0 = next(&mut seed) % 120; // often inside or across the band
        let r = Rect::new(x0, y0, x0 + 1 + next(&mut seed) % (W - x0), y0 + 1 + next(&mut seed) % 200);
        match present(&mut c, &mut hw, 9, &surface, r) {
            Ok(shown) => {
                assert!(shown.y0 >= BAND && shown == r.intersect(&Rect::new(0, BAND, W, H)));
                for y in shown.y0..shown.y1 {
                    let (a, b) = ((y * W + shown.x0) as usize, (y * W + shown.x1) as usize);
                    assert!(hw.screen[a..b] == surface[a..b]);
                }
            }
            Err(e) => {
                assert_eq!(e, Refusal::SystemRows);
                assert!(r.y1 <= BAND);
            }
        }
        assert!(hw.screen[..(BAND * W) as usize].iter().all(|&p| p == 0xff0c_0a10), "a client drew on the band with {r:?}");
    }
    // The same for a built-in app's scaled surface: its first eight rows
    // would land on the band, and are not drawn.
    c.scene.set_front(1, 3, 4).unwrap();
    c.scene.damage.take();
    assert_eq!(c.present_classic(&mut hw, 1, 0, 8), Err(Refusal::SystemRows));
    assert_eq!(c.present_classic(&mut hw, 1, 0, 400).unwrap(), Rect::new(0, BAND, W, H));
    assert!(hw.screen[..(BAND * W) as usize].iter().all(|&p| p == 0xff0c_0a10));
    let mut want = vec![0; PIXELS];
    old_display(&mut want, &hw.surfaces[0], 0, 400);
    assert!(hw.screen[(BAND * W) as usize..PIXELS] == want[(BAND * W) as usize..]);
}

#[test]
fn nothing_is_shown_from_a_client_while_system_ui_covers_the_screen() {
    let mut seed = 11u32;
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    c.scene.set_band(32);
    c.scene.set_front(9, 1, 1).unwrap();
    let surface = full_surface(&mut seed);
    compose(&mut c, &mut hw, &surface);
    assert!(hw.screen[(32 * W) as usize..PIXELS] == surface[(32 * W) as usize..]);

    // A prompt comes up: the system may draw anywhere, the client nowhere.
    c.scene.set_cover(true);
    compose(&mut c, &mut hw, &surface);
    assert_eq!(c.system_fill(&mut hw, Rect::new(40, 500, 680, 1100), 0xff22_2222), Rect::new(40, 500, 680, 1100));
    let covered = hw.screen[..PIXELS].to_vec();
    let other = full_surface(&mut seed);
    assert_eq!(present(&mut c, &mut hw, 9, &other, SCREEN), Err(Refusal::Covered));
    assert_eq!(present(&mut c, &mut hw, 9, &other, Rect::new(100, 600, 200, 700)), Err(Refusal::Covered));
    compose(&mut c, &mut hw, &other);
    assert!(hw.screen[..PIXELS] == covered[..], "a client drew over system UI");

    // It goes: the client's rows are damaged and drawn again from its surface.
    c.scene.set_cover(false);
    assert!(!c.scene.damage.is_empty());
    compose(&mut c, &mut hw, &other);
    assert!(hw.screen[(32 * W) as usize..PIXELS] == other[(32 * W) as usize..]);
    // Uncovered, the system has only its band again.
    assert_eq!(c.system_fill(&mut hw, Rect::new(40, 500, 680, 1100), 0xff22_2222), Rect::default());
    assert_eq!(c.system_fill(&mut hw, Rect::new(700, 10, 900, 100), 7), Rect::new(700, 10, 720, 32));
    assert!(hw.screen[(32 * W) as usize..PIXELS] == other[(32 * W) as usize..]);
}

#[test]
fn only_the_client_in_front_is_shown() {
    let mut seed = 3u32;
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    let surface = full_surface(&mut seed);
    let before = hw.screen.clone();
    // No one is in front; then client 9 is, and client 3 is not.
    assert_eq!(present(&mut c, &mut hw, 9, &surface, SCREEN), Err(Refusal::NotFront));
    c.scene.set_front(9, 1, 1).unwrap();
    c.scene.damage.take();
    assert_eq!(present(&mut c, &mut hw, 3, &surface, SCREEN), Err(Refusal::NotFront));
    assert_eq!(present(&mut c, &mut hw, 0, &surface, SCREEN), Err(Refusal::NotFront));
    assert!(hw.screen == before);
    // A rectangle outside its surface is refused whole.
    assert_eq!(present(&mut c, &mut hw, 9, &surface, Rect::new(0, 0, 721, 10)), Err(Refusal::Invalid));
    assert_eq!(present(&mut c, &mut hw, 9, &surface, Rect::new(0, 1590, 10, 1601)), Err(Refusal::Invalid));
    assert!(hw.screen == before);
    assert!(present(&mut c, &mut hw, 9, &surface, SCREEN).is_ok());
    // A scale of nothing, or beyond MAX_SCALE, is no surface.
    assert_eq!(c.scene.set_front(4, 0, 4), Err(Refusal::Invalid));
    assert_eq!(c.scene.set_front(4, 3, 9), Err(Refusal::Invalid));
    // Coordinates chosen to overflow the bounds arithmetic are refused too.
    assert_eq!(present(&mut c, &mut hw, 9, &surface, Rect::new(0, 0, u32::MAX, 10)), Err(Refusal::Invalid));
    assert_eq!(present(&mut c, &mut hw, 9, &surface, Rect::new(0, 0, 10, 0x8000_0001)), Err(Refusal::Invalid));
    assert_eq!(c.scene.front(), 9);
    // With the screen off nothing is shown either.
    c.scene.set_power(false);
    assert_eq!(present(&mut c, &mut hw, 9, &surface, SCREEN), Err(Refusal::Off));
    assert!(c.scene.client_region().is_empty());
}

#[test]
fn the_open_runtimes_rows_reach_memory_band_by_band() {
    // The Open Runtime checked the beam just before it asked
    // (runtime/open/scanout.rs): each band of rows is cleaned to memory as
    // soon as it is copied, top down, so the copy stays ahead of the panel.
    let mut seed = 11u32;
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    let surface = full_surface(&mut seed);
    c.scene.set_front(9, 1, 1).unwrap();
    c.scene.damage.take();
    present(&mut c, &mut hw, 9, &surface, Rect::new(40, 500, 680, 1337)).unwrap();
    let mut want = Vec::new();
    let mut y = 500;
    while y < 1337 {
        let end = (y + crate::display::OPEN_BAND).min(1337);
        want.push((true, y, end));
        want.push((false, y, end));
        y = end;
    }
    assert_eq!(hw.log, want);
    assert!(hw.screen[(500 * W + 40) as usize..(500 * W + 680) as usize] == surface[(500 * W + 40) as usize..(500 * W + 680) as usize]);
    // Nothing is cleaned twice (`finish` does not clean the rows again).
    assert_eq!(hw.cleaned.iter().map(|(a, b)| b - a).sum::<u32>(), 1337 - 500);
}

// ---- touches ----

#[test]
fn a_gesture_belongs_to_whoever_owned_the_rows_it_started_on() {
    let mut s = Scene::new();
    s.set_band(32);
    s.set_front(9, 1, 1).unwrap();
    // On the app: all of it goes to the app, even when it slides onto the band.
    assert_eq!(s.route(100, 500, true, false, false), Route::Client(9));
    assert_eq!(s.route(100, 10, true, false, false), Route::Client(9));
    assert_eq!(s.route(100, 10, false, false, false), Route::Client(9));
    // On the band: none of it reaches the app, even when it slides off.
    assert_eq!(s.route(100, 10, true, false, false), Route::System);
    assert_eq!(s.route(100, 500, true, false, false), Route::System);
    assert_eq!(s.route(100, 500, false, false, false), Route::System);
    // A lift with no finger down is nobody's.
    assert_eq!(s.route(0, 0, false, false, false), Route::Nowhere);
    // No app in front: the system (its app list) has the screen.
    s.set_front(0, 0, 0).unwrap();
    assert_eq!(s.route(100, 500, true, false, false), Route::System);
    assert_eq!(s.route(100, 500, false, false, false), Route::System);
}

#[test]
fn system_ui_takes_every_touch_and_never_the_tail_of_an_apps_gesture() {
    let mut s = Scene::new();
    s.set_band(32);
    s.set_front(9, 1, 1).unwrap();
    assert_eq!(s.route(300, 900, true, false, false), Route::Client(9));
    // A prompt appears under the finger: the app is told its gesture ended,
    // and the finger still down does not press the prompt's button.
    assert_eq!(s.set_cover(true), Some(9));
    assert_eq!(s.route(300, 900, true, false, false), Route::Nowhere);
    assert_eq!(s.route(300, 900, false, false, false), Route::Nowhere);
    // The next touch is the system's, wherever it lands.
    assert_eq!(s.route(300, 900, true, false, false), Route::System);
    // The prompt goes while the finger is down: the app does not get the lift.
    assert_eq!(s.set_cover(false), None);
    assert_eq!(s.route(300, 900, true, false, false), Route::System);
    assert_eq!(s.route(300, 900, false, false, false), Route::System);
    assert_eq!(s.route(300, 900, true, false, false), Route::Client(9));
    // Another app comes to the front under the finger.
    assert_eq!(s.set_front(3, 3, 4), Ok(Some(9)));
    assert_eq!(s.route(300, 900, true, false, false), Route::Nowhere);
    assert_eq!(s.route(300, 900, false, false, false), Route::Nowhere);
    assert_eq!(s.route(300, 900, true, false, false), Route::Client(3));
    // The screen goes off: the gesture is dropped, and the touch that wakes
    // the phone is the system's.
    s.set_power(false);
    assert_eq!(s.route(300, 900, true, false, false), Route::System);
}

#[test]
fn synthetic_touches_never_reach_system_ui() {
    let mut s = Scene::new();
    s.set_band(32);
    s.set_front(9, 1, 1).unwrap();
    // Every combination: who made it, where, and what is on screen.
    for trusted in [false, true] {
        for covered in [false, true] {
            for (x, y) in [(100, 10), (100, 500), (-5, 500), (100, 1600)] {
                s.set_cover(covered);
                let to = s.route(x, y, true, true, trusted);
                let expect = if trusted && !covered && (x, y) == (100, 500) { Route::Client(9) } else { Route::Nowhere };
                assert_eq!(to, expect, "trusted {trusted} covered {covered} at {x},{y}");
                assert_ne!(to, Route::System);
            }
        }
    }
    s.set_cover(false);
    // Not while a real finger is on system rows, and not with no app in front.
    assert_eq!(s.route(100, 10, true, false, false), Route::System);
    assert_eq!(s.route(100, 500, true, true, true), Route::Nowhere);
    assert_eq!(s.route(100, 10, false, false, false), Route::System);
    assert_eq!(s.route(100, 500, true, true, true), Route::Client(9));
    s.set_front(0, 0, 0).unwrap();
    assert_eq!(s.route(100, 500, true, true, true), Route::Nowhere);
    s.set_front(9, 1, 1).unwrap();
    s.set_power(false);
    assert_eq!(s.route(100, 500, true, true, true), Route::Nowhere);
}

// ---- the frame budget ----

#[test]
fn compositions_are_measured_against_the_budget() {
    let mut hw = Fake::new();
    hw.screen[PIXELS..].fill(0);
    let mut c = Compositor::new();
    // The fake clock moves 500 ticks a reading at 1000 a millisecond: a
    // composition reads it at its start and its end.
    c.present_classic(&mut hw, 1, 0, 100).unwrap();
    assert_eq!(c.budget.budget(), 8_000);
    assert_eq!((c.budget.frames, c.budget.over, c.budget.last), (1, 0, 500));
    hw.step = 9_000;
    c.present_classic(&mut hw, 1, 0, 400).unwrap();
    assert_eq!((c.budget.frames, c.budget.over, c.budget.last, c.budget.max), (2, 1, 9_000, 9_000));
    assert_eq!(c.budget.pixels, 720 * 400 + 720 * 1600);
    // Published after the frame for whoever measures (magic "CMPS").
    let stats = &hw.tail()[STATS_AT..STATS_AT + STATS_WORDS];
    assert_eq!(stats, &[0x5350_4d43, 1_000, 2, 1, 9_000, 9_000, 9_500, 1_406]);
    // The dirty record before it is untouched by it.
    assert_eq!(hw.tail()[0], 0x5452_4944);
    assert!(hw.tail()[5..STATS_AT].iter().all(|&w| w == 0));
    // Exactly the budget is within it; the counter may wrap during a frame.
    let mut b = Budget::new();
    b.record(u32::MAX - 3_999, 4_000, 1_000, 10);
    assert_eq!((b.last, b.over), (8_000, 0));
    b.record(0, 8_001, 1_000, 10);
    assert_eq!((b.last, b.over, b.max, b.total), (8_001, 1, 8_001, 16_001));
    b.record(0, u32::MAX, 1_000, 0);
    assert_eq!(b.total, u32::MAX);
}

#[test]
fn ticks_as_microseconds() {
    assert_eq!(ticks_us(13_000, 13_000), 1_000);
    assert_eq!(ticks_us(0, 13_000), 0);
    // QEMU's 62.5 MHz counter and the phone's 13 MHz one.
    assert_eq!(ticks_us(62_500 * 8, 62_500), 8_000);
    assert_eq!(ticks_us(6_500, 13_000), 500);
    // A rate not yet known (0) divides by nothing; a huge gap does not overflow.
    assert_eq!(ticks_us(5, 0), 5_000);
    assert_eq!(ticks_us(u32::MAX, 1), u32::MAX);
}

// ---- blits ----

#[test]
fn blits_match_the_plain_loops_at_every_length() {
    let mut seed = 21u32;
    for n in 0..200usize {
        let src: Vec<u32> = (0..n).map(|_| next(&mut seed)).collect();
        let (mut a, mut b) = (vec![1u32; n + 2], vec![1u32; n + 2]);
        blit::copy(&mut a[1..n + 1], &src);
        blit::plain::copy(&mut b[1..n + 1], &src);
        assert!(a == b && a[0] == 1 && a[n + 1] == 1, "copy {n}");
        blit::fill(&mut a[1..n + 1], 0xabcd_0000 + n as u32);
        blit::plain::fill(&mut b[1..n + 1], 0xabcd_0000 + n as u32);
        assert!(a == b && a[0] == 1 && a[n + 1] == 1, "fill {n}");
        let (mut a, mut b) = (vec![2u32; 3 * n + 2], vec![2u32; 3 * n + 2]);
        blit::widen3(&mut a[1..3 * n + 1], &src);
        blit::plain::widen3(&mut b[1..3 * n + 1], &src);
        assert!(a == b && a[0] == 2 && a[3 * n + 1] == 2, "widen3 {n}");
        for (i, p) in src.iter().enumerate() {
            assert_eq!(&a[1 + 3 * i..4 + 3 * i], &[*p; 3]);
        }
    }
    // The shorter side decides.
    let mut d = [0u32; 4];
    blit::copy(&mut d, &[1, 2, 3, 4, 5, 6]);
    assert_eq!(d, [1, 2, 3, 4]);
    blit::widen3(&mut d, &[9, 8, 7]);
    assert_eq!(d, [9, 9, 9, 4]);
}

// ---- locked: what Runtime refuses (gate.rs) ----

#[test]
fn locked_nothing_else_comes_to_the_front_or_changes_the_system() {
    use gate::*;
    const GET: u32 = 2;
    // runtime/protocol.rs: FOCUS, SAVE, RADIO, POWER, FILE_WRITE.
    let (focus, save, radio, power, file_write) = (3u32, 5u32, 7u32, 8u32, 23u32);
    for from_open in [false, true] {
        // The focus cannot move, whoever asks.
        assert!(locked_refuses(EXECUTE, OPEN, from_open));
        assert!(locked_refuses(EXECUTE, QUIT, from_open));
        // Reading is never refused, nor are files, sleep and wake, or the
        // radio switch (the launcher's one-shot restore and USB Wi-Fi jobs).
        for key in [OPEN, QUIT, INSTALL, REMOVE, radio, RELAY, PRESENT, MICROPHONE, focus, power] {
            assert!(!locked_refuses(GET, key, from_open));
        }
        for key in [power, save, file_write, focus, radio] {
            assert!(!locked_refuses(EXECUTE, key, from_open));
        }
    }
    // Anyone but the Open Runtime (whose lock screen it is) draws nothing,
    // makes no sound, listens to nothing, and installs, removes and relays
    // nothing; the Open Runtime's own requests go on.
    for key in [PRESENT, VOLUME, PLAYBACK, MICROPHONE, INSTALL, REMOVE, RELAY] {
        assert!(locked_refuses(EXECUTE, key, false), "key {key}");
        assert!(!locked_refuses(EXECUTE, key, true), "key {key}");
    }
}

#[test]
fn the_hardware_layer_is_allowed_only_on_the_clients_rows_while_nothing_covers_them() {
    use planes::open_layer_rows;
    let mut s = Scene::new();
    assert_eq!(open_layer_rows(&s, 7), None, "no one in front");
    s.set_front(7, 1, 1).unwrap();
    s.set_band(32);
    assert_eq!(open_layer_rows(&s, 7), Some(Rect::new(0, 32, W, H)));
    assert_eq!(open_layer_rows(&s, 0), None);
    assert_eq!(open_layer_rows(&s, 8), None, "another client's layer");
    s.set_cover(true);
    assert_eq!(open_layer_rows(&s, 7), None, "under system UI");
    s.set_cover(false);
    s.set_power(false);
    assert_eq!(open_layer_rows(&s, 7), None, "screen off");
    s.set_power(true);
    s.set_front(7, 3, 4).unwrap();
    assert_eq!(open_layer_rows(&s, 7), None, "a scaled client is copied");
    s.set_front(7, 1, 1).unwrap();
    s.set_band(H);
    assert_eq!(open_layer_rows(&s, 7), None, "no rows of its own");
}

/// DISP_OVL0 as the bootloader leaves it on the handset (read back over
/// USB, `moto-package display-status`, November 28, 2026): layer 0 showing
/// scanout, layer 1 on (the bootloader's own buffer, transparent), 2 and 3 off.
fn bootloader_engine() -> planes::Engine {
    planes::Engine {
        en: 1,
        roi: 1600 << 16 | 720,
        src_con: 0b0011,
        con0: 0x0000_21ff,
        srckey0: 0,
        size0: 1600 << 16 | 720,
        offset0: 0,
        pitch0: 2880,
        rdma0: 0x006d_0001,
        gmc0: 0x03ff_03ff,
        fifo0: 0x00c0_0000,
        addr: [0x7945_0000, 0x798c_e000, 0, 0],
    }
}

#[test]
fn without_the_m4u_confining_the_engine_display_never_writes_disp_ovl0() {
    // As set up on the phone: a table, a protect page, all four display ports translated.
    let (record, ports) = ([0x40ce_0000, 0x40cf_0000, 0xf], [1, 1, 1, 1]);
    assert!(planes::confined(record, ports));
    // The supervisor could not build or enable the table (it then maps
    // DISP_OVL0 read-only): no layer, the copy path.
    assert!(!planes::confined([0, 0, 0], ports), "no table");
    assert!(!planes::confined([0x40ce_0000, 0x40cf_0000, 0x7], ports), "a display port did not switch");
    assert!(!planes::confined([0x40ce_0000, 0, 0xf], ports), "no protect page");
    // Its record says so, but a port reads physical: still no layer.
    assert!(!planes::confined(record, [1, 1, 0, 1]));
}

#[test]
fn a_layer_an_earlier_display_left_on_over_the_surface_is_turned_off_at_start() {
    use planes::ovl;
    let (pa, bytes) = (0xc600_0000, 720 * 1600 * 4 + 4096);
    // As the bootloader leaves it: nothing to turn off, layer 3 is free.
    let e = bootloader_engine();
    assert_eq!(e.left_on(pa, bytes), 0);
    let (same, writes) = e.reclaim(pa, bytes);
    assert_eq!((same, writes.len), (e, 0));
    // After a restart of every process: layer 3 still shows the surface
    // (as read on the phone with the layer on), and would sit over the new
    // Display's lock screen. It goes, and is the one chosen again.
    let restarted = planes::Engine { src_con: 0b1011, addr: [0x7945_0000, 0x798c_e000, 0, 0xc601_6800], ..e };
    assert_eq!(restarted.left_on(pa, bytes), 0b1000);
    let (after, writes) = restarted.reclaim(pa, bytes);
    let w: Vec<_> = writes.iter().copied().collect();
    assert_eq!(w, vec![(ovl::SRC_CON, 0b0011), (ovl::rdma_ctrl(3), 0)], "SRC_CON first, the bootloader's layers kept");
    assert_eq!(after.free_layer(0x7945_0000, 720, 1600), Some(3));
    // Any layer on over the surface, the last byte included; never layer 0,
    // never the bootloader's own buffer or memory past the surface.
    let both = planes::Engine { src_con: 0b1111, addr: [pa, 0x798c_e000, pa + bytes - 4, pa], ..e };
    assert_eq!(both.left_on(pa, bytes), 0b1100);
    assert_eq!(both.reclaim(pa, bytes).0.src_con, 0b0011);
    let elsewhere = planes::Engine { src_con: 0b1111, addr: [0x7945_0000, 0x798c_e000, pa + bytes, pa - 4], ..e };
    assert_eq!(elsewhere.left_on(pa, bytes), 0);
    // A layer off is left alone, wherever its address points.
    assert_eq!(planes::Engine { addr: [0x7945_0000, 0x798c_e000, pa, pa], ..e }.left_on(pa, bytes), 0);
}

#[test]
fn the_layer_for_the_open_runtime_is_the_highest_free_one_and_never_layer_0() {
    use planes::ovl;
    let e = bootloader_engine();
    assert_eq!(e.free_layer(0x7945_0000, 720, 1600), Some(3));
    assert_eq!(planes::Engine { src_con: 0b1011, ..e }.free_layer(0x7945_0000, 720, 1600), Some(2));
    assert_eq!(planes::Engine { src_con: 0b1111, ..e }.free_layer(0x7945_0000, 720, 1600), None);
    // Anything unexpected: no layer, the copy as before.
    for bad in [
        planes::Engine { addr: [0x7946_0000, 0x798c_e000, 0, 0], ..e },
        planes::Engine { en: 0, ..e },
        planes::Engine { roi: 1280 << 16 | 720, ..e },
        planes::Engine { pitch0: 2944, ..e },
        planes::Engine { offset0: 4, ..e },
        planes::Engine { rdma0: 0, ..e },
    ] {
        assert_eq!(bad.free_layer(0x7945_0000, 720, 1600), None, "{bad:?}");
    }
    // On: layer 3 reads the surface from the band's end, opaque, in layer 0's format.
    let rows = Rect::new(0, 32, 720, 1600);
    let on = e.program(3, Some(rows), 0xc600_0000, e.src_con);
    let w: Vec<_> = on.iter().copied().collect();
    assert!(w.contains(&(ovl::addr(3), 0xc600_0000 + 32 * 2880)));
    assert!(w.contains(&(ovl::src_size(3), 1568 << 16 | 720)));
    assert!(w.contains(&(ovl::offset(3), 32 << 16)));
    assert!(w.contains(&(ovl::pitch(3), 2880)));
    assert!(w.contains(&(ovl::con(3), 0x20ff)), "not layer 0's format, or blended");
    assert!(w.contains(&(ovl::rdma_fifo(3), 0x00c0_0000)) && w.contains(&(ovl::rdma_ctrl(3), 0x006d_0001)));
    assert_eq!(*w.last().unwrap(), (ovl::SRC_CON, 0b1011), "enabled last, the other layers kept");
    let aen = planes::Engine { con0: 0x2000 | ovl::CON_AEN | 0xff, ..e }.program(3, Some(rows), 0xc600_0000, e.src_con);
    assert!(aen.iter().any(|&(r, v)| r == ovl::con(3) && v & ovl::CON_AEN == 0), "the layer must be opaque");
    // Off: disabled first, the other layers kept.
    let off: Vec<_> = e.program(3, None, 0, 0b1011).iter().copied().collect();
    assert_eq!(off, vec![(ovl::SRC_CON, 0b0011), (ovl::rdma_ctrl(3), 0)]);
    // Layer 0 (scanout) and layers past the fourth are never written.
    for n in [0, 4] {
        assert_eq!(e.program(n, Some(rows), 0xc600_0000, e.src_con).len, 0);
        assert_eq!(e.program(n, None, 0, e.src_con).len, 0);
    }
    for n in 1..4 {
        let regs: Vec<_> = e.program(n, Some(rows), 0xc600_0000, e.src_con).iter().map(|&(r, _)| r).collect();
        for r in regs {
            assert!(r == ovl::SRC_CON || !(r == ovl::con(0) || r == ovl::addr(0) || r == ovl::pitch(0) || r == ovl::rdma_ctrl(0) || r == ovl::src_size(0) || r == ovl::offset(0)));
        }
    }
}

#[test]
fn an_overlay_is_always_left_to_its_print() {
    // display-agent-5, and round 4's agent-4: the app's pixels under the liquid (at rest beside
    // the key as much as the agent's screen as its outline) are given back by the liquid's own
    // print with the liquid over them, never copied there bare a moment before (the panel showed
    // the app without the liquid: the flash). (Before round 4 an overlay at rest let the
    // composition copy under it; that case is gone.)
    let mut seed = 11u32;
    let mut hw = Fake::new();
    let mut c = Compositor::new();
    c.scene.set_band(32);
    c.scene.set_front(9, 1, 1).unwrap();
    c.scene.damage.take();
    let ov = Rect::new(200, 300, W, 1300);
    c.overlay = ov;
    for damage in [Rect::new(0, 32, W, H), Rect::new(0, 600, 400, 700)] {
        hw.screen[..PIXELS].fill(0xdead_0000);
        c.overlay_wanted = false;
        c.overlay_left = Rect::new(0, 0, 0, 0);
        let surface = full_surface(&mut seed);
        present(&mut c, &mut hw, 9, &surface, damage).unwrap();
        assert!(c.overlay_wanted, "its print is asked for at once");
        assert_eq!(c.overlay_left, damage.intersect(&ov), "what it left is what the print gives back");
        for (x, y) in [(100u32, 800u32), (199, 300), (300, 1400), (300, 299), (400, 800), (719, 300), (200, 1299), (250, 650), (100, 650)] {
            let at = (y * W + x) as usize;
            if ov.contains(x as i32, y as i32) {
                assert_eq!(hw.screen[at], 0xdead_0000, "left to the print at {x},{y}");
            } else if damage.contains(x as i32, y as i32) {
                assert_eq!(hw.screen[at], surface[at], "copied at {x},{y}");
            }
        }
    }
}

#[test]
fn a_print_starts_only_when_the_beam_will_not_catch_it_up() {
    // round 4 (agent-9): rows y0..y1 written top down reach the panel in one frame when the beam
    // next reaches y0 far enough behind the writer, or once it has left y1; never with the beam
    // on them, never just before it comes round from the blanking to row 0
    use display::{beam_fit, beam_need, BEAM_MARGIN};
    let (lines, line_ns) = (2900u32, 5_747u64);
    // a writer of 128 whole rows, 2 us each (faster than the beam's 5.7 us a line): no lead needed
    // past the margin
    let need = beam_need(line_ns, |_| 2_000, 128);
    assert_eq!(need, 2_000, "only its first row");
    assert_eq!(beam_fit(1700, lines, line_ns, 0, 128, need), None, "in the blanking, far from its end");
    assert_eq!(beam_fit(400, lines, line_ns, 450, 750, need), None, "above, 50 lines ahead");
    // on its rows (or within the margin above them): wait until it has left the last
    assert_eq!(beam_fit(60, lines, line_ns, 0, 128, need), Some(68 * line_ns));
    assert_eq!(beam_fit(450 - BEAM_MARGIN, lines, line_ns, 450, 750, need), Some((750 - 450 + BEAM_MARGIN) as u64 * line_ns));
    // about to come round to row 0 (10 lines): too close; it waits until the beam has passed 128
    assert_eq!(beam_fit(2890, lines, line_ns, 0, 128, need), Some((10 + 128) as u64 * line_ns));
    // a writer slower than the beam (8 us a row) needs the lead it loses over its 128 rows
    let slow = beam_need(line_ns, |_| 8_000, 128);
    assert!(slow > 127 * (8_000 - line_ns) && slow <= 128 * 8_000);
    let lead = (slow.div_ceil(line_ns) as u32) + BEAM_MARGIN;
    assert_eq!(beam_fit(2900 - lead, lines, line_ns, 0, 128, slow), None, "just enough lead");
    assert!(beam_fit(2900 - lead + 2, lines, line_ns, 0, 128, slow).is_some(), "not enough");
    // a whole-screen print of 12 ms: from the start of the blanking it stays ahead of the next
    // frame's beam; begun later in the blanking it would not, and waits for the next frame's
    let full = beam_need(line_ns, |_| 7_500, 1600);
    assert_eq!(beam_fit(1600, lines, line_ns, 0, 1600, full), None);
    assert_eq!(beam_fit(2800, lines, line_ns, 0, 1600, full), Some((100 + 1600) as u64 * line_ns));
    // one no moment could keep ahead of (20 ms) is let go once the beam is off its rows
    let never = beam_need(line_ns, |_| 12_500, 1600);
    assert_eq!(beam_fit(2000, lines, line_ns, 0, 1600, never), None);
    assert_eq!(beam_fit(800, lines, line_ns, 0, 1600, never), Some(800 * line_ns));
    // nothing to write: at once
    assert_eq!(beam_fit(60, lines, line_ns, 128, 128, 0), None);
}

#[test]
fn damage_subtract_preserves_band_and_partial_regions() {
    let mut d = Damage::new();
    d.add(SCREEN);
    d.subtract(Rect::new(0, 72, W, 1600));
    assert_eq!(d.rects(), &[Rect::new(0, 0, W, 72)]);
    d.add(Rect::new(0, 200, W, 600));
    d.subtract(Rect::new(0, 0, W, 72));
    assert_eq!(d.rects(), &[Rect::new(0, 200, W, 600)]);
    d.subtract(Rect::new(0, 300, W, 500));
    assert_eq!(d.rects(), &[Rect::new(0, 200, W, 300), Rect::new(0, 500, W, 600)]);
}

// (the opaque band's case: with the band over the app, Display prints it over the app's frame,
// so a sync with no frame yet draws nothing)
#[cfg(not(band_over_app))]
#[test]
fn double_buffered_scanout_stays_pixel_exact_across_partial_band_and_pending_flips() {
    struct DbBoard {
        fb: [Vec<u32>; 2],
        front: usize,
        back: usize,
        pending: Option<(usize, u32)>,
        dirty: bool,
        stale: [Damage; 2],
        open: [Vec<u32>; 2],
        clock: u32,
        now: u64,
        key_win: [u8; 4096],
    }
    impl DbBoard {
        fn new() -> Self {
            let mut s1 = Damage::new();
            s1.add(SCREEN);
            Self {
                fb: [vec![0; PIXELS + TAIL_WORDS], vec![0xdead_beef; PIXELS + TAIL_WORDS]],
                front: 0,
                back: 1,
                pending: None,
                dirty: false,
                stale: [Damage::new(), s1],
                open: [vec![0; PIXELS], vec![0; PIXELS]],
                clock: 0,
                now: 0,
                key_win: [0; 4096],
            }
        }
        fn vsync(&mut self, d: &mut server::Display) -> bool {
            let Some((buf, _)) = self.pending.take() else { return false };
            self.front = buf;
            self.back = 1 - buf;
            d.comp.flips = d.comp.flips.wrapping_add(1);
            d.tick(self);
            true
        }
        fn fill_open(&mut self, buf: usize, r: Rect, px: u32) {
            for y in r.y0..r.y1 {
                let row = (y * W) as usize;
                self.open[buf][row + r.x0 as usize..row + r.x1 as usize].fill(px);
            }
        }
        fn shown(&self) -> &[u32] {
            &self.fb[self.front][..PIXELS]
        }
    }
    impl Hardware for DbBoard {
        fn classic_row(&mut self, _: u32, _: usize, out: &mut [u32; CLASSIC_W]) {
            out.fill(0);
        }
        fn scanout(&mut self) -> &mut [u32] {
            &mut self.fb[self.back]
        }
        fn ticks(&mut self) -> u32 {
            self.clock
        }
        fn ticks_per_ms(&mut self) -> u32 {
            1000
        }
        fn open_rows(&mut self, buf: usize, r: Rect) {
            for y in r.y0..r.y1 {
                let a = (y * W + r.x0) as usize;
                let b = (y * W + r.x1) as usize;
                self.fb[self.back][a..b].copy_from_slice(&self.open[buf & 1][a..b]);
            }
        }
        fn scanout_double_buffered(&self) -> bool {
            true
        }
        fn scanout_ready(&self) -> bool {
            self.pending.is_none()
        }
        fn wait_scanout_ready(&mut self) {
            if let Some((buf, _)) = self.pending.take() {
                self.front = buf;
                self.back = 1 - buf;
            }
        }
        fn scanout_poll_late(&mut self) -> bool {
            let Some((buf, since)) = self.pending else { return false };
            if self.clock.wrapping_sub(since) < display::FLIP_LATE_MS * 1000 {
                return false;
            }
            self.pending = None;
            self.front = buf;
            self.back = 1 - buf;
            true
        }
        fn scanout_wrote(&mut self, r: Rect) {
            let r = r.intersect(&SCREEN);
            if r.is_empty() {
                return;
            }
            self.stale[self.back].subtract(r);
            self.stale[self.front].add(r);
            self.dirty = true;
        }
        fn scanout_commit(&mut self) {
            if !self.dirty || self.pending.is_some() {
                return;
            }
            let sync = self.stale[self.back].take();
            for p in sync.rects() {
                for y in p.y0..p.y1 {
                    let a = (y * W + p.x0) as usize;
                    let b = (y * W + p.x1) as usize;
                    let slice = self.fb[self.front][a..b].to_vec();
                    self.fb[self.back][a..b].copy_from_slice(&slice);
                }
            }
            self.dirty = false;
            self.pending = Some((self.back, self.clock));
        }
    }
    impl server::Board for DbBoard {
        fn now_ns(&mut self) -> u64 {
            self.now
        }
        fn ring_live(&mut self) -> bool {
            false
        }
        fn ring_next(&mut self) -> Option<(i32, i32, bool)> {
            None
        }
        fn sample(&mut self) -> Option<(i32, i32, bool)> {
            None
        }
        fn key_window(&mut self) -> &mut [u8] {
            &mut self.key_win
        }
        fn key_send(&mut self, len: usize) -> u32 {
            self.key_win[..len].fill(0);
            let info = server::vfsproto::KeyInfo {
                state: server::vfsproto::OPEN,
                pin_set: false,
                alnum: false,
                formatted: false,
                seal: 0,
                failures: 0,
                iterations: 0,
                wait: 0,
                salt: [0; 16],
                usb: false, screen: false, finger: false,
            };
            info.encode(&mut self.key_win[server::vfsproto::REPLY..server::vfsproto::REPLY + server::vfsproto::KEYINFO]);
            server::vfsproto::reply(&mut self.key_win, 0, 0, server::vfsproto::OPEN, server::vfsproto::KEYINFO, false);
            protocol::OK
        }
        fn kdf_iterations(&mut self) -> u32 {
            1
        }
    }

    let mut b = DbBoard::new();
    let mut d = server::Display::new();
    let open = server::OPEN;
    let mut sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync.put_text(b"AppA");
    sync.data[24..28].copy_from_slice(&(0x8000_0000u32 | (10 * 60)).to_le_bytes());

    assert_eq!(d.call(&mut b, open, sync).op, protocol::OK);
    assert!(b.pending.is_some());
    assert!(b.vsync(&mut d));
    assert_eq!(b.front, 1);
    let band_a = b.shown()[..(trusted::BAND_H * W) as usize].to_vec();
    assert!(band_a.iter().any(|&p| p != 0), "status band drawn");

    // Frame 0: full app frame covering rows 0..1600 (band preserves 0..72 on commit).
    b.fill_open(0, SCREEN, 0xff11_2233);
    let mut show = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show.arg = (H << 16) | W;
    show.data[0] = 0;
    let r = d.call(&mut b, open, show);
    assert_eq!(r.op, protocol::OK);
    assert_eq!(r.data[4], 1, "double_buffered flag advertised in SCREEN_SHOW");
    assert_eq!(r.data[1], 1, "back surface is free for pipelined draw once copied to scanout");
    assert!(b.pending.is_some());
    assert!(b.vsync(&mut d));
    assert_eq!(b.front, 0);
    assert_eq!(&b.shown()[..(trusted::BAND_H * W) as usize], band_a.as_slice(), "trusted band carried front to back");
    assert!(b.shown()[(72 * W) as usize..PIXELS].iter().all(|&p| p == 0xff11_2233));

    // Partial update (rows 200..600): back gets 0xff44_5566, rest carried from front; front still clean until VSync.
    b.fill_open(1, Rect::new(0, 200, W, 600), 0xff44_5566);
    let mut show1 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 200 << 16);
    show1.arg = (600 << 16) | W;
    show1.data[0] = 1;
    let r1 = d.call(&mut b, open, show1);
    assert_eq!(r1.op, protocol::OK);
    assert_eq!(r1.data[1], 1, "copied partial frame leaves opposite Open surface free");
    assert!(b.pending.is_some());
    assert_eq!(b.shown()[200 * W as usize], 0xff11_2233, "front untouched while flip pending");

    // Second partial update (rows 800..1000) arriving mid-frame BEFORE VSync: deferred and throttles back surface until VSync drains it.
    b.fill_open(0, Rect::new(0, 800, W, 1000), 0xff77_8899);
    let mut show2 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 800 << 16);
    show2.arg = (1000 << 16) | W;
    show2.data[0] = 0;
    let r2 = d.call(&mut b, open, show2);
    assert_eq!(r2.op, protocol::OK);
    assert_eq!(r2.data[1], 0, "queued uncopied Open frame throttles until VSync");
    assert!(b.vsync(&mut d), "first flip completes and chains deferred 800..1000 update");
    assert_eq!(b.shown()[200 * W as usize], 0xff44_5566);
    assert_eq!(b.shown()[800 * W as usize], 0xff11_2233, "deferred rows wait for their own VSync");
    assert_eq!(b.shown()[1500 * W as usize], 0xff11_2233);
    assert!(b.pending.is_some(), "deferred damage immediately armed for next VSync");
    let back_after = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0));
    assert_eq!(back_after.data[1], 1, "VSync drained queued Open frame so back surface is immediately ready again");
    assert!(b.vsync(&mut d));
    assert_eq!(b.shown()[800 * W as usize], 0xff77_8899);
    assert_eq!(b.shown()[200 * W as usize], 0xff44_5566, "previously drawn rows carried front -> back");
    assert_eq!(b.shown()[1500 * W as usize], 0xff11_2233, "undamaged bottom rows carried front -> back");

    // Partial status band update (0..72) alone carries all app rows front -> back without tearing or starving Open's back surface.
    let mut sync2 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync2.put_text(b"Home");
    sync2.data[24..28].copy_from_slice(&(0x8000_0000u32 | (11 * 65)).to_le_bytes());
    assert_eq!(d.call(&mut b, open, sync2).op, protocol::OK);
    assert!(b.pending.is_some());
    let back_during_band = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0));
    assert_eq!(back_during_band.data[1], 1, "band-only VSync flip must never starve Open's back surface");
    assert!(b.vsync(&mut d));
    assert!(b.shown()[..(trusted::BAND_H * W) as usize] != band_a, "Home status band updated");
    assert_eq!(b.shown()[200 * W as usize], 0xff44_5566, "band flip preserved 200..600");
    assert_eq!(b.shown()[800 * W as usize], 0xff77_8899, "band flip preserved 800..1000");
    assert_eq!(b.shown()[1500 * W as usize], 0xff11_2233, "band flip preserved bottom rows");
}

#[test]
fn multi_touch_routing_gating_and_security_isolation() {
    struct MtBoard {
        fb: Vec<u32>,
        now: u64,
        key_win: [u8; 4096],
        next: server::TouchSample,
    }
    impl MtBoard {
        fn new() -> Self {
            Self {
                fb: vec![0; PIXELS + TAIL_WORDS],
                now: 1_000_000_000,
                key_win: [0; 4096],
                next: server::TouchSample::default(),
            }
        }
        fn unpack_slots(r: &protocol::Message) -> Vec<(u8, i32, i32, bool, u8, u8)> {
            let n = (r.arg as usize & 0xff).min(protocol::TOUCH_SLOTS);
            let text = r.text();
            (0..n).map(|k| {
                let b = &text[k * 6..k * 6 + 6];
                (b[4], u16::from_le_bytes([b[0], b[1]]) as i32, u16::from_le_bytes([b[2], b[3]]) as i32, b[5] & 1 != 0, (b[5] >> 1) & 7, b[5] & 0xf0)
            }).collect()
        }
    }
    impl Hardware for MtBoard {
        fn classic_row(&mut self, _: u32, _: usize, _: &mut [u32; CLASSIC_W]) {}
        fn scanout(&mut self) -> &mut [u32] { &mut self.fb }
        fn ticks(&mut self) -> u32 { (self.now / 1000) as u32 }
        fn ticks_per_ms(&mut self) -> u32 { 1000 }
        fn open_rows(&mut self, _: usize, _: Rect) {}
        fn glyph(&self, _: u8) -> Option<[u8; 5]> { None }
    }
    impl server::Board for MtBoard {
        fn now_ns(&mut self) -> u64 { self.now }
        fn ring_live(&mut self) -> bool { false }
        fn ring_next(&mut self) -> Option<(i32, i32, bool)> { None }
        fn sample(&mut self) -> Option<(i32, i32, bool)> { Some((self.next.x, self.next.y, self.next.down)) }
        fn sample_multi(&mut self) -> Option<server::TouchSample> { Some(self.next) }
        fn key_window(&mut self) -> &mut [u8] { &mut self.key_win }
        fn key_send(&mut self, len: usize) -> u32 {
            self.key_win[..len].fill(0);
            let info = server::vfsproto::KeyInfo {
                state: server::vfsproto::OPEN,
                pin_set: false,
                alnum: false,
                formatted: false,
                seal: 0,
                failures: 0,
                iterations: 0,
                wait: 0,
                salt: [0; 16],
                usb: false, screen: false, finger: false,
            };
            info.encode(&mut self.key_win[server::vfsproto::REPLY..server::vfsproto::REPLY + server::vfsproto::KEYINFO]);
            server::vfsproto::reply(&mut self.key_win, 0, 0, server::vfsproto::OPEN, server::vfsproto::KEYINFO, false);
            protocol::OK
        }
        fn kdf_iterations(&mut self) -> u32 { 1 }
    }

    let mut hw = MtBoard::new();
    let mut d = server::Display::new();
    let open = server::OPEN;
    let sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    assert_eq!(d.call(&mut hw, open, sync).op, protocol::OK);

    let touch_req = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH, protocol::TOUCH_SAMPLE);
    let slots_req = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH_SLOTS, 0);

    // 1. Single-finger touch: ST_MULTI stays 0 (zero extra IPCs), primary slot packed in byte 5.
    let mut slots = [server::TouchSlot::default(); protocol::TOUCH_SLOTS];
    slots[0] = server::TouchSlot { id: 3, x: 200, y: 600, ev: 1, p: 0x40, down: true };
    hw.next = server::TouchSample { x: 200, y: 600, down: true, any_down: true, primary_id: 3, count: 1, slots };
    let r1 = d.call(&mut hw, open, touch_req);
    assert_eq!(r1.arg, 1);
    assert_ne!(r1.value & protocol::ST_DOWN, 0);
    assert_eq!(r1.value & protocol::ST_MULTI, 0);
    assert_eq!(r1.data[5], 0x80 | 3);

    // 2. Second finger lands inside client region (and a band touch on id=4 is Dead, never leaked).
    slots[1] = server::TouchSlot { id: 5, x: 500, y: 900, ev: 1, p: 0x80, down: true };
    slots[2] = server::TouchSlot { id: 4, x: 300, y: 20, ev: 1, p: 0x20, down: true };
    hw.next = server::TouchSample { x: 200, y: 600, down: true, any_down: true, primary_id: 3, count: 3, slots };
    let r2 = d.call(&mut hw, open, touch_req);
    assert_ne!(r2.value & protocol::ST_MULTI, 0);
    let s2 = d.call(&mut hw, open, slots_req);
    assert_eq!(s2.value & protocol::ST_MULTI, 0, "SCREEN_TOUCH_SLOTS clears dirty bit");
    let got2 = MtBoard::unpack_slots(&s2);
    assert_eq!(got2, vec![(3, 200, 600, true, 1, 0x40), (5, 500, 900, true, 1, 0x80)]);

    // 3. Primary finger lifts while secondary survives (`2 -> 1`): ST_DOWN & ST_MULTI stay live for surviving slot 5.
    slots = [server::TouchSlot::default(); protocol::TOUCH_SLOTS];
    slots[0] = server::TouchSlot { id: 5, x: 540, y: 940, ev: 2, p: 0x80, down: true };
    slots[1] = server::TouchSlot { id: 3, x: 200, y: 600, ev: 4, p: 0, down: false };
    hw.next = server::TouchSample { x: 200, y: 600, down: false, any_down: true, primary_id: 0, count: 2, slots };
    let r3 = d.call(&mut hw, open, touch_req);
    assert_ne!(r3.value & protocol::ST_DOWN, 0, "any_down keeps ST_DOWN live");
    assert_ne!(r3.value & protocol::ST_MULTI, 0);
    assert_eq!(
        MtBoard::unpack_slots(&d.call(&mut hw, open, slots_req)),
        vec![(5, 540, 940, true, 2, 0x80), (3, 200, 600, false, 4, 0)]
    );

    // 4. Surviving finger moves, then lifts (`1 -> 0`): delivers clean release and resets latch.
    slots = [server::TouchSlot::default(); protocol::TOUCH_SLOTS];
    slots[0] = server::TouchSlot { id: 5, x: 580, y: 980, ev: 2, p: 0x80, down: true };
    hw.next = server::TouchSample { x: 200, y: 600, down: false, any_down: true, primary_id: 0, count: 1, slots };
    let r4 = d.call(&mut hw, open, touch_req);
    assert_ne!(r4.value & protocol::ST_MULTI, 0);
    assert_eq!(MtBoard::unpack_slots(&d.call(&mut hw, open, slots_req)), vec![(5, 580, 980, true, 2, 0x80)]);

    slots[0] = server::TouchSlot { id: 5, x: 580, y: 980, ev: 4, p: 0, down: false };
    hw.next = server::TouchSample { x: 200, y: 600, down: false, any_down: false, primary_id: 0, count: 1, slots };
    let r5 = d.call(&mut hw, open, touch_req);
    assert_eq!(r5.value & protocol::ST_DOWN, 0);
    assert_ne!(r5.value & protocol::ST_MULTI, 0);
    assert_eq!(MtBoard::unpack_slots(&d.call(&mut hw, open, slots_req)), vec![(5, 580, 980, false, 4, 0)]);

    // 5. Security: while covered by a prompt, zero contacts or flags leak to Open Runtime.
    let mut prompt = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, 1);
    prompt.arg = 42;
    prompt.put_text(b"Maps");
    assert_eq!(d.call(&mut hw, open, prompt).op, protocol::OK);
    slots[0] = server::TouchSlot { id: 0, x: 200, y: 700, ev: 1, p: 0x50, down: true };
    slots[1] = server::TouchSlot { id: 1, x: 400, y: 700, ev: 1, p: 0x50, down: true };
    hw.next = server::TouchSample { x: 200, y: 700, down: true, any_down: true, primary_id: 0, count: 2, slots };
    let rc = d.call(&mut hw, open, touch_req);
    assert_eq!(rc.arg, 0);
    assert_eq!(rc.value & (protocol::ST_DOWN | protocol::ST_MULTI), 0);
    assert_eq!(MtBoard::unpack_slots(&d.call(&mut hw, open, slots_req)), vec![]);
}

#[test]
fn fogona_irq_ring_primary_and_mt_delivery_without_polling_or_dup_down() {
    use std::collections::VecDeque;

    struct RingBoard {
        now: u64,
        screen: Vec<u32>,
        key_win: [u8; 4096],
        primary_q: VecDeque<(i32, i32, bool, u8)>,
        mt_q: VecDeque<server::TouchSample>,
        sample_calls: usize,
        liveness_sample: server::TouchSample,
    }
    impl RingBoard {
        fn new() -> Self {
            Self {
                now: 1_000_000_000,
                screen: vec![0; PIXELS + TAIL_WORDS],
                key_win: [0; 4096],
                primary_q: VecDeque::new(),
                mt_q: VecDeque::new(),
                sample_calls: 0,
                liveness_sample: server::TouchSample::default(),
            }
        }
        fn unpack_slots(m: &protocol::Message) -> Vec<(u8, i32, i32, bool)> {
            let n = (m.arg as usize & 0xff).min(protocol::TOUCH_SLOTS);
            let t = m.text();
            (0..n).map(|k| {
                let b = &t[k * 6..k * 6 + 6];
                (b[4], u16::from_le_bytes([b[0], b[1]]) as i32, u16::from_le_bytes([b[2], b[3]]) as i32, b[5] & 1 != 0)
            }).collect()
        }
    }
    impl Hardware for RingBoard {
        fn classic_row(&mut self, _: u32, _: usize, _: &mut [u32; CLASSIC_W]) {}
        fn scanout(&mut self) -> &mut [u32] { &mut self.screen }
        fn ticks(&mut self) -> u32 { 0 }
        fn ticks_per_ms(&mut self) -> u32 { 1000 }
        fn open_rows(&mut self, _: usize, _: Rect) {}
        fn glyph(&self, _: u8) -> Option<[u8; 5]> { None }
    }
    impl server::Board for RingBoard {
        fn now_ns(&mut self) -> u64 { self.now }
        fn ring_live(&mut self) -> bool { true }
        fn ring_next(&mut self) -> Option<(i32, i32, bool)> {
            self.primary_q.pop_front().map(|(x, y, d, _)| (x, y, d))
        }
        fn ring_next_meta(&mut self) -> Option<(i32, i32, bool, u8)> {
            self.primary_q.pop_front()
        }
        fn ring_mt_next(&mut self) -> Option<server::TouchSample> {
            self.mt_q.pop_front()
        }
        fn sample(&mut self) -> Option<(i32, i32, bool)> {
            self.sample_calls += 1;
            Some((self.liveness_sample.x, self.liveness_sample.y, self.liveness_sample.down))
        }
        fn sample_multi(&mut self) -> Option<server::TouchSample> {
            self.sample_calls += 1;
            Some(self.liveness_sample)
        }
        fn key_window(&mut self) -> &mut [u8] { &mut self.key_win }
        fn key_send(&mut self, len: usize) -> u32 {
            self.key_win[..len].fill(0);
            let info = server::vfsproto::KeyInfo {
                state: server::vfsproto::OPEN,
                pin_set: false, alnum: false, formatted: false, seal: 0,
                failures: 0, iterations: 0, wait: 0, salt: [0; 16], usb: false, screen: false, finger: false,
            };
            info.encode(&mut self.key_win[server::vfsproto::REPLY..server::vfsproto::REPLY + server::vfsproto::KEYINFO]);
            server::vfsproto::reply(&mut self.key_win, 0, 0, server::vfsproto::OPEN, server::vfsproto::KEYINFO, false);
            protocol::OK
        }
        fn kdf_iterations(&mut self) -> u32 { 1 }
    }

    let mut hw = RingBoard::new();
    let mut d = server::Display::new();
    let open = server::OPEN;
    let sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    let rs = d.call(&mut hw, open, sync);
    assert_eq!(rs.op, protocol::OK);
    assert_ne!(rs.value & protocol::ST_RING, 0);

    // 1. Primary quick tap + 2-finger MT snapshot arrive via IRQ ring; TOUCH_SAMPLE does NOT call sample_multi().
    let mut slots = [server::TouchSlot::default(); protocol::TOUCH_SLOTS];
    slots[0] = server::TouchSlot { id: 1, x: 240, y: 800, ev: 1, p: 0x30, down: true };
    slots[1] = server::TouchSlot { id: 2, x: 520, y: 1100, ev: 1, p: 0x40, down: true };
    let ms = server::TouchSample { x: 240, y: 800, down: true, any_down: true, primary_id: 1, count: 2, slots };
    hw.primary_q.push_back((240, 800, true, 0x80 | 1));
    hw.mt_q.push_back(ms);
    hw.liveness_sample = ms;

    let touch_poll = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH, protocol::TOUCH_SAMPLE);
    let slots_req = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH_SLOTS, 0);
    let r1 = d.call(&mut hw, open, touch_poll);
    assert_eq!(r1.arg, 1, "primary report delivered from ring");
    assert_eq!(r1.data[5], 0x80 | 1, "primary slot metadata preserved through ring");
    assert_ne!(r1.value & protocol::ST_MULTI, 0, "MT ring sets ST_MULTI");
    assert_eq!(hw.sample_calls, 0, "ring activity suppresses redundant sample_multi()");
    assert_eq!(RingBoard::unpack_slots(&d.call(&mut hw, open, slots_req)), vec![(1, 240, 800, true), (2, 520, 1100, true)]);

    // 2. Subsequent 500 ms liveness TOUCH_SAMPLE with same held contact must NOT duplicate DOWN.
    let r2 = d.call(&mut hw, open, touch_poll);
    assert_eq!(hw.sample_calls, 1);
    assert_eq!(r2.arg, 0, "self.sampled was synced from ring so liveness poll emits no dup DOWN");

    // 3. While covered by a prompt, system_touches() drains and discards MT ring entries.
    let mut prompt = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, 1);
    prompt.arg = 9;
    prompt.put_text(b"Music");
    assert_eq!(d.call(&mut hw, open, prompt).op, protocol::OK);
    hw.primary_q.push_back((300, 900, true, 0x80));
    hw.mt_q.push_back(ms);
    assert!(!d.touch_arrived(&mut hw), "covered touch stays in Display");
    assert!(hw.primary_q.is_empty() && hw.mt_q.is_empty(), "covered tick drains both rings");
}

#[test]
fn fogona_zerocopy_dual_pipe_app_band_and_covered_transitions() {
    use scene::Damage;

    struct ZcBoard {
        fb: [Vec<u32>; 2],
        open: [Vec<u32>; 2],
        fb_front: usize,
        fb_back: usize,
        fb_pending: Option<(usize, u32)>,
        fb_dirty: bool,
        fb_stale: [Damage; 2],
        zc_hw_active: bool,
        zc_vig0_buf: usize,
        zc_target: Option<(Rect, usize)>,
        zc_dirty: bool,
        zc_pending: Option<(usize, u32)>,
        zc_flips: u32,
        open_rows_calls: usize,
        blit_open_calls: usize,
        fb_copy_calls: usize,
        cleaned_open: Vec<(usize, Rect)>,
        clock: u32,
        now: u64,
        key_win: [u8; 4096],
        next_tap: Option<(i32, i32, bool)>,
    }
    impl ZcBoard {
        fn new() -> Self {
            let mut s1 = Damage::new();
            s1.add(SCREEN);
            Self {
                fb: [vec![0; PIXELS + TAIL_WORDS], vec![0; PIXELS + TAIL_WORDS]],
                open: [vec![0; PIXELS], vec![0; PIXELS]],
                fb_front: 0,
                fb_back: 1,
                fb_pending: None,
                fb_dirty: false,
                fb_stale: [Damage::new(), s1],
                zc_hw_active: false,
                zc_vig0_buf: 0,
                zc_target: None,
                zc_dirty: false,
                zc_pending: None,
                zc_flips: 0,
                open_rows_calls: 0,
                blit_open_calls: 0,
                fb_copy_calls: 0,
                cleaned_open: Vec::new(),
                clock: 0,
                now: 1_000_000_000,
                key_win: [0; 4096],
                next_tap: None,
            }
        }
        fn fill_open(&mut self, buf: usize, r: Rect, px: u32) {
            for y in r.y0..r.y1 {
                let a = (y * W + r.x0) as usize;
                let b = (y * W + r.x1) as usize;
                self.open[buf & 1][a..b].fill(px);
            }
        }
        fn shown_pixel(&self, x: u32, y: u32) -> u32 {
            if self.zc_hw_active && y >= 72 {
                self.open[self.zc_vig0_buf & 1][(y * W + x) as usize]
            } else {
                self.fb[self.fb_front & 1][(y * W + x) as usize]
            }
        }
        fn vsync(&mut self, d: &mut server::Display) -> bool {
            let fb_done = self.fb_pending.take();
            let zc_done = self.zc_pending.take();
            if fb_done.is_none() && zc_done.is_none() {
                return false;
            }
            if let Some((buf, _)) = fb_done {
                self.fb_front = buf;
                self.fb_back = 1 - buf;
            }
            let mut comp_done = false;
            if let Some((open_buf, _)) = zc_done {
                if open_buf != 0xff {
                    self.zc_vig0_buf = open_buf & 1;
                    comp_done = d.comp.latched(self, open_buf);
                }
                self.zc_flips += 1;
            }
            if !comp_done {
                d.comp.flips = d.comp.flips.wrapping_add(1);
            }
            d.tick(self);
            true
        }
    }
    impl Hardware for ZcBoard {
        fn classic_row(&mut self, _: u32, _: usize, _: &mut [u32; CLASSIC_W]) {}
        fn scanout(&mut self) -> &mut [u32] {
            &mut self.fb[self.fb_back & 1]
        }
        fn ticks(&mut self) -> u32 {
            self.clock
        }
        fn ticks_per_ms(&mut self) -> u32 {
            1000
        }
        fn open_rows(&mut self, buf: usize, r: Rect) {
            self.open_rows_calls += 1;
            let dst = self.fb_back & 1;
            for y in r.y0..r.y1 {
                let a = (y * W + r.x0) as usize;
                let b = (y * W + r.x1) as usize;
                self.fb[dst][a..b].copy_from_slice(&self.open[buf & 1][a..b]);
            }
        }
        fn blit_open(&mut self, buf: usize, r: Rect) -> bool {
            self.blit_open_calls += 1;
            let dst = self.fb_back & 1;
            for y in r.y0..r.y1 {
                let a = (y * W + r.x0) as usize;
                let b = (y * W + r.x1) as usize;
                self.fb[dst][a..b].copy_from_slice(&self.open[buf & 1][a..b]);
            }
            true
        }
        fn glyph(&self, c: u8) -> Option<[u8; 5]> {
            (c != b' ').then_some([0x7f; 5])
        }
        fn has_open_layer(&mut self) -> bool {
            true
        }
        fn open_layer_shadow_latched(&self) -> bool {
            true
        }
        fn open_layer(&mut self, rows: Option<Rect>, buf: usize) -> bool {
            match rows {
                Some(r) => {
                    let want = Some((r, buf & 1));
                    if !self.zc_hw_active || self.zc_target != want {
                        self.zc_target = want;
                        self.zc_dirty = true;
                    }
                    true
                }
                None => {
                    self.wait_scanout_ready();
                    if self.zc_hw_active || self.zc_target.is_some() {
                        self.zc_target = None;
                        self.zc_dirty = true;
                    }
                    true
                }
            }
        }
        fn clean_open(&mut self, buf: usize, r: Rect) {
            self.cleaned_open.push((buf & 1, r));
        }
        fn scanout_double_buffered(&self) -> bool {
            true
        }
        fn scanout_ready(&self) -> bool {
            self.fb_pending.is_none()
        }
        fn layer_flip_waits(&self) -> bool {
            self.zc_pending.is_some()
        }
        fn wait_scanout_ready(&mut self) {
            if let Some((buf, _)) = self.fb_pending.take() {
                self.fb_front = buf;
                self.fb_back = 1 - buf;
            }
        }
        fn scanout_wrote(&mut self, r: Rect) {
            let r = r.intersect(&SCREEN);
            if r.is_empty() {
                return;
            }
            self.fb_stale[self.fb_back & 1].subtract(r);
            self.fb_stale[self.fb_front & 1].add(r);
            self.fb_dirty = true;
        }
        fn scanout_commit(&mut self) {
            if self.fb_pending.is_some() || self.zc_pending.is_some() || (!self.fb_dirty && !self.zc_dirty) {
                return;
            }
            let (front, back) = (self.fb_front & 1, self.fb_back & 1);
            if let Some((rows, open_buf)) = self.zc_target {
                let fb_update = self.fb_dirty;
                if fb_update {
                    let band_rect = Rect::new(0, 0, W, rows.y0);
                    let mut band_sync = Damage::new();
                    for piece in self.fb_stale[back].rects() {
                        let hit = piece.intersect(&band_rect);
                        if !hit.is_empty() {
                            band_sync.add(hit);
                        }
                    }
                    self.fb_stale[back].subtract(band_rect);
                    for p in band_sync.rects() {
                        self.fb_copy_calls += 1;
                        for y in p.y0..p.y1 {
                            let a = (y * W + p.x0) as usize;
                            let b = (y * W + p.x1) as usize;
                            let slice = self.fb[front][a..b].to_vec();
                            self.fb[back][a..b].copy_from_slice(&slice);
                        }
                    }
                    self.fb_dirty = false;
                }
                let zc_update = self.zc_dirty;
                self.zc_dirty = false;
                if !self.zc_hw_active {
                    self.zc_hw_active = true;
                    self.zc_pending = Some((open_buf & 1, self.clock));
                    if fb_update {
                        self.fb_pending = Some((back, self.clock));
                    }
                } else {
                    if zc_update {
                        self.zc_pending = Some((open_buf & 1, self.clock));
                    }
                    if fb_update {
                        self.fb_pending = Some((back, self.clock));
                    }
                }
                return;
            }
            let fb_update = self.fb_dirty;
            if fb_update {
                let sync = self.fb_stale[back].take();
                for p in sync.rects() {
                    self.fb_copy_calls += 1;
                    for y in p.y0..p.y1 {
                        let a = (y * W + p.x0) as usize;
                        let b = (y * W + p.x1) as usize;
                        let slice = self.fb[front][a..b].to_vec();
                        self.fb[back][a..b].copy_from_slice(&slice);
                    }
                }
                self.fb_dirty = false;
            }
            self.zc_dirty = false;
            if self.zc_hw_active {
                self.zc_hw_active = false;
                if fb_update {
                    self.fb_pending = Some((back, self.clock));
                } else {
                    self.zc_pending = Some((0xff, self.clock));
                }
            } else if fb_update {
                self.fb_pending = Some((back, self.clock));
            }
        }
    }
    impl server::Board for ZcBoard {
        fn now_ns(&mut self) -> u64 { self.now }
        fn ring_live(&mut self) -> bool { false }
        fn ring_next(&mut self) -> Option<(i32, i32, bool)> { None }
        fn sample(&mut self) -> Option<(i32, i32, bool)> { self.next_tap }
        fn key_window(&mut self) -> &mut [u8] { &mut self.key_win }
        fn key_send(&mut self, len: usize) -> u32 {
            self.key_win[..len].fill(0);
            let info = server::vfsproto::KeyInfo {
                state: server::vfsproto::OPEN,
                pin_set: false, alnum: false, formatted: false, seal: 0,
                failures: 0, iterations: 0, wait: 0, salt: [0; 16], usb: false, screen: false, finger: false,
            };
            info.encode(&mut self.key_win[server::vfsproto::REPLY..server::vfsproto::REPLY + server::vfsproto::KEYINFO]);
            server::vfsproto::reply(&mut self.key_win, 0, 0, server::vfsproto::OPEN, server::vfsproto::KEYINFO, false);
            protocol::OK
        }
        fn kdf_iterations(&mut self) -> u32 { 1 }
    }

    let mut b = ZcBoard::new();
    let mut d = server::Display::new();
    let open = server::OPEN;
    let mut sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync.put_text(b"Scroll");
    sync.data[24..28].copy_from_slice(&(0x8000_0000u32 | (10 * 60)).to_le_bytes());
    assert_eq!(d.call(&mut b, open, sync).op, protocol::OK);
    assert!(b.vsync(&mut d));
    let band_pixel = b.shown_pixel(5, 40);

    // 1. Frame 0 enters zero-copy dual-pipe mode with ZERO GPU blits / row copies.
    b.fill_open(0, SCREEN, 0xff11_2233);
    let mut show0 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show0.arg = (H << 16) | W;
    show0.data[0] = 0;
    let r0 = d.call(&mut b, open, show0);
    assert_eq!(r0.op, protocol::OK);
    assert_eq!(r0.data[2], 1, "hardware layer advertised");
    assert_eq!(r0.data[4], 1, "double_buffered advertised");
    assert!(b.vsync(&mut d));
    assert!(b.zc_hw_active, "dual-pipe VIG0+DMA0 active");
    assert_eq!(b.open_rows_calls, 0);
    assert_eq!(b.blit_open_calls, 0);
    assert_eq!(b.shown_pixel(360, 800), 0xff11_2233);
    assert_eq!(b.shown_pixel(5, 40), band_pixel, "DMA0 keeps the trusted band intact");

    // 2. Partial scroll (rows 200..1500) on buf 1: cleans ONLY dirty rows, 0 GPU blits, 0 DMA0 flips!
    b.cleaned_open.clear();
    let fb_copies_before = b.fb_copy_calls;
    let flips_before = d.comp.flips;
    b.fill_open(1, SCREEN, 0xff11_2233);
    b.fill_open(1, Rect::new(0, 200, W, 1500), 0xff44_5566);
    let mut show1 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 200 << 16);
    show1.arg = (1500 << 16) | W;
    show1.data[0] = 1;
    let r1 = d.call(&mut b, open, show1);
    assert_eq!(r1.op, protocol::OK);
    assert_eq!(r1.data[1], 0, "buf 0 still scanned by VIG0 until VSync");
    assert!(b.zc_pending.is_some(), "VIG0 flip armed");
    assert!(b.fb_pending.is_none(), "DMA0 untouched when band 0..72 unchanged");
    assert_eq!(b.cleaned_open, vec![(1, Rect::new(0, 200, W, 1500))]);
    assert_eq!(b.open_rows_calls, 0);
    assert_eq!(b.blit_open_calls, 0);
    assert_eq!(b.fb_copy_calls, fb_copies_before);
    assert_eq!(b.shown_pixel(360, 800), 0xff11_2233, "old front intact before VSync");
    assert!(b.vsync(&mut d));
    assert_eq!(d.comp.flips, flips_before + 1, "single flip counted");
    assert_eq!(b.shown_pixel(360, 800), 0xff44_5566, "VIG0 flipped to buf 1 on VSync");
    let back1 = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0));
    assert_eq!((back1.data[0], back1.data[1]), (0, 1), "buf 0 immediately free after VSync");

    // 3. Full-screen scroll (0..1600) on buf 0: atomic VIG0 + DMA0 flip on ONE VSync, 0 GPU blits!
    b.cleaned_open.clear();
    let flips_before2 = d.comp.flips;
    b.fill_open(0, SCREEN, 0xff77_8899);
    let mut show2 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show2.arg = (H << 16) | W;
    show2.data[0] = 0;
    assert_eq!(d.call(&mut b, open, show2).op, protocol::OK);
    assert_eq!(b.cleaned_open, vec![(0, Rect::new(0, 72, W, H))]);
    assert_eq!(b.open_rows_calls, 0);
    assert_eq!(b.blit_open_calls, 0);
    assert_eq!(b.fb_copy_calls, fb_copies_before);
    assert!(b.vsync(&mut d));
    assert_eq!(d.comp.flips, flips_before2 + 1, "dual VIG0+DMA0 flip counted once");
    assert_eq!(b.shown_pixel(360, 800), 0xff77_8899);
    assert_eq!(b.shown_pixel(5, 40), band_pixel, "DMA0 keeps the trusted band intact");

    // 4. Band-only update on DMA0 never starves OpenRT's back surface, and concurrent SHOW chains cleanly.
    let mut sync2 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync2.put_text(b"Scroll2");
    sync2.data[24..28].copy_from_slice(&(0x8000_0000u32 | (11 * 65)).to_le_bytes());
    assert_eq!(d.call(&mut b, open, sync2).op, protocol::OK);
    assert!(b.fb_pending.is_some() && b.zc_pending.is_none());
    let back_during_band = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0));
    assert_eq!(back_during_band.data[1], 1, "DMA0-only band flip must not starve OpenRT");
    // Concurrent SHOW arrives before band VSync finishes: defers to next VSync cleanly.
    b.fill_open(1, SCREEN, 0xffaa_bbcc);
    let mut show3 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show3.arg = (H << 16) | W;
    show3.data[0] = 1;
    let r3 = d.call(&mut b, open, show3);
    assert_eq!(r3.op, protocol::OK);
    assert_eq!(r3.data[1], 0);
    assert!(b.vsync(&mut d), "VSync 1 completes DMA0 band flip and arms deferred buf 1");
    assert_eq!(b.shown_pixel(360, 800), 0xff77_8899, "deferred buf 1 waits for its own VSync");
    assert!(b.zc_pending.is_some(), "deferred buf 1 immediately armed for VSync 2");
    assert!(b.vsync(&mut d), "VSync 2 latches buf 1");
    assert_eq!(b.shown_pixel(360, 800), 0xffaa_bbcc);
    assert_eq!(b.blit_open_calls, 0, "entire steady-state scroll used 0 GPU blits");

    // 4b. A SHOW while an older surface's own flip is on its way (the layer has just been turned
    // on with it): that VSync puts the older one on the glass, so it is not the runtime's yet.
    b.zc_pending = Some((1, b.clock));
    b.fill_open(0, SCREEN, 0xff0a_0b0c);
    let mut show4 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show4.arg = (H << 16) | W;
    show4.data[0] = 0;
    assert_eq!(d.call(&mut b, open, show4).data[1], 0);
    assert!(b.vsync(&mut d));
    assert_eq!(b.shown_pixel(360, 800), 0xffaa_bbcc, "still buf 1");
    let held = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0));
    assert_eq!(held.data[1], 0, "buf 1 is on the glass: not free");
    assert!(b.vsync(&mut d));
    assert_eq!(b.shown_pixel(360, 800), 0xff0a_0b0c);
    let free = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0));
    assert_eq!((free.data[0], free.data[1]), (1, 1));
    b.fill_open(1, SCREEN, 0xffaa_bbcc);
    let mut show5 = show4;
    show5.data[0] = 1;
    assert_eq!(d.call(&mut b, open, show5).op, protocol::OK);
    assert!(b.vsync(&mut d));

    // 5. App -> Prompt (Covered) -> App cleanly exits and re-enters dual-pipe mode.
    let mut prompt = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, 1);
    prompt.arg = 77;
    prompt.put_text(b"Camera");
    assert_eq!(d.call(&mut b, open, prompt).op, protocol::OK);
    assert!(!b.zc_hw_active, "Covered prompt transitions back to single-pipe SCANOUT");
    assert_eq!(b.blit_open_calls, 1, "one background copy on layer->covered prompt transition");
    assert!(b.vsync(&mut d));
    assert_eq!(b.shown_pixel(10, 100), 0xffaa_bbcc, "copied app background surrounds prompt");
    assert_ne!(b.shown_pixel(360, trusted::PROMPT_Y + 40), 0xffaa_bbcc, "trusted prompt visible over app");
    // Dismiss prompt by tapping Deny (center of trusted::prompt_rect(DENY)) after QUIET_NS.
    let [bx, by, bw, bh] = trusted::prompt_rect(trusted::DENY);
    let (tx, ty) = ((bx + bw / 2) as i32, (by + bh / 2) as i32);
    b.now += 1_000_000_000;
    b.next_tap = Some((tx, ty, true));
    d.tick(&mut b);
    let _ = b.vsync(&mut d);
    b.now += 50_000_000;
    b.next_tap = Some((tx, ty, false));
    d.tick(&mut b);
    let _ = b.vsync(&mut d);
    assert!(b.zc_hw_active, "returning to Mode::App re-enables zero-copy dual-pipe mode");
    assert_eq!(b.shown_pixel(360, 800), 0xffaa_bbcc);

    // 6. Covered while a flip is on its way: the surface before it is still on the glass, and free
    // only when the layer's last flip has latched.
    // (The answered question has left the glass first, or Display takes no other: the runtime
    // collects the answer, and a few refreshes pass.)
    d.call(&mut b, open, sync2);
    for _ in 0..60 {
        b.now += 16_000_000;
        d.tick(&mut b);
        b.vsync(&mut d);
    }
    let back = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0);
    assert_eq!(b.zc_vig0_buf, 1);
    b.fill_open(0, SCREEN, 0xff0a_0b0c);
    let mut show6 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show6.arg = (H << 16) | W;
    show6.data[0] = 0;
    assert_eq!(d.call(&mut b, open, show6).op, protocol::OK);
    assert!(b.zc_pending.is_some());
    assert_eq!(d.call(&mut b, open, prompt).op, protocol::OK);
    let mut refreshes = 0;
    while b.zc_pending.is_some() {
        let r = d.call(&mut b, open, back);
        assert_eq!((r.data[0], r.data[1], r.data[2]), (1, 0, 0), "buf 1 is read until then");
        b.vsync(&mut d);
        refreshes += 1;
    }
    assert!((1..=3).contains(&refreshes), "{refreshes}");
    while b.fb_pending.is_some() {
        b.vsync(&mut d);
    }
    let r = d.call(&mut b, open, back);
    assert_eq!((r.data[0], r.data[1]), (1, 1), "and then it is free");
}

// ---- the band's status (Faceplate 7be4554: bars.js FpBand) ----

/// The band printed over white by `word` (runtime/open/trusted_ui.rs `band_status`).
fn band_over_white(word: u32, studio: bool) -> Fake {
    let mut hw = Fake::new();
    hw.screen[..(trusted::BAND_H * W) as usize].fill(0xffff_ffff);
    let ink = ui::band_ink(|_, _| 0xffff_ffff, 0);
    let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, trusted::BAND_H));
    ui::paint_over(&mut pen, word, 0, &ui::VoiceRender::ZERO, ink, studio);
    hw
}
fn band_word(wifi: bool, cell: u32, percent: u32, words: u32) -> u32 {
    (1 << 31) | 46 | (wifi as u32) << 16 | 1 << 17 | percent << 18 | (cell & 7) << 25 | words
}
/// How many pixels of x0..x1 x y0..y1 are not white.
fn inked(hw: &Fake, x0: u32, x1: u32, y0: u32, y1: u32) -> usize {
    // (rows as the line stands without a camera beside it: ui::LOWER)
    (y0 + L..(y1 + L).min(trusted::BAND_H)).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| hw.screen[(y * W + x) as usize] != 0xffff_ffff).count()
}

#[test]
fn the_band_status_bits_are_the_protocols() {
    assert_eq!((ui::ST_LTE, ui::ST_CHARGING, ui::ST_NO_SIM), (protocol::BAND_LTE, protocol::BAND_CHARGING, protocol::BAND_NO_SIM));
    // what is in the battery stands over the last minute of the day and under Wi-Fi
    assert_eq!((ui::ST_PLAIN, ui::ST_BOTH), (protocol::BAND_PLAIN, protocol::BAND_BOTH));
    assert!(1439 < ui::ST_PLAIN && ui::ST_BOTH < 1 << 16);
    // above the signal's three bits (25..28), below the valid bit
    assert_eq!((ui::ST_LTE | ui::ST_CHARGING | ui::ST_NO_SIM) & (7 << 25 | 1 << 31 | 0x7f << 18 | 3 << 16 | 0xffff), 0);
}

/// How dark pixel (x, y) is, y counted from the middle of the line (0 white, 255 black).
fn dark(hw: &Fake, x: u32, y: i32) -> u32 {
    let row = (ui::LINE_ROWS.0 + 20) as i32 + y;
    255 - (hw.screen[(row as u32 * W + x) as usize] & 0xff)
}
/// So much of the ink (Studio's, 0x0f) is `share` of it on white.
fn about(is: u32, share: f32) -> bool {
    (is as f32 - 240.0 * share).abs() <= 6.0
}
const RIGHT: u32 = W - 48;

/// (27 December, late, the owner: "having the percentage inside the bar would be better") The charge is a body, lit as far as it goes, the rest of it there but not lit, round at its corners, with its figure in it; it
/// stands at the same place whatever that is.
#[test]
fn the_charge_is_a_body_lit_as_far_as_it_goes_with_its_figure_in_it() {
    let half = band_over_white(band_word(false, 0, 50, 0), true);
    let x = ui::CHARGE_AT;
    assert_eq!(x + ui::CHARGE.0, RIGHT);
    // (11 under its middle nothing of a figure is)
    assert!(about(dark(&half, x + 14, 11), 1.0) && about(dark(&half, x + 40, 11), 0.40), "{} {}", dark(&half, x + 14, 11), dark(&half, x + 40, 11));
    assert!(about(dark(&half, x + 26, 11), 1.0) && about(dark(&half, x + 27, 11), 0.40), "half of it");
    assert!(dark(&half, x + 14, 12) > 200 && dark(&half, x + 14, 13) == 0 && dark(&half, x, -13) < 40 && dark(&half, x + 1, 0) > 200, "26 high, round");
    assert!((-28..28).all(|y| dark(&half, RIGHT, y) == 0 && dark(&half, x - 1, y) == 0), "and nothing beside it");
    // its figure is of the other ink, on both halves, and in the middle
    let figure = |pct: u32| {
        let hw = band_over_white(band_word(false, 0, pct, 0), true);
        let light: Vec<u32> = (x + 3..RIGHT - 3).filter(|&x| (-8..8).filter(|&y| dark(&hw, x, y) < 40).count() > 1).collect();
        (light[0] - x, RIGHT - 1 - light[light.len() - 1])
    };
    for pct in [7, 11, 38, 50, 74, 100] {
        let (left, right) = figure(pct);
        assert!(left.abs_diff(right) <= 3 && left >= 6, "{pct}: {left} {right}");
    }
    let full = band_over_white(band_word(false, 0, 100, 0), true);
    assert!(about(dark(&full, RIGHT - 5, 10), 1.0), "all of it is all of it");
}

/// (28 December: "all variations we liked, put them in the OS Store") Two more batteries, each the phone's own body at its own place: one without a figure (766), and one that keeps its figure while it charges, with a small
/// bolt at its right (883, 905). Nothing else of the line is another, the time least of all, whose bits these are beside. BAND_SHOTS=DIR: DIR/battery.ppm, all of them four times as large.
#[test]
fn a_battery_without_a_figure_and_one_with_its_figure_while_it_charges() {
    let (x, right) = (ui::CHARGE_AT, RIGHT);
    let mut shots = Vec::new();
    for pct in [4, 38, 62, 100] {
        let of = |words: u32| band_over_white(band_word(true, 5, pct, words), true);
        let (own, bolt) = (of(0), of(ui::ST_CHARGING));
        for (form, charging) in [(ui::ST_PLAIN, false), (ui::ST_PLAIN, true), (ui::ST_BOTH, false), (ui::ST_BOTH, true)] {
            let hw = of(form | if charging { ui::ST_CHARGING } else { 0 });
            let when = format!("{pct} %, {form:#x}, charging {charging}");
            assert!((0..trusted::BAND_H * W).all(|i| (x..right).contains(&(i % W)) || hw.screen[i as usize] == own.screen[i as usize]), "{when}: beside the battery nothing is another");
            let inside = |hw: &Fake, a: u32, b: u32| (x + a..x + b).any(|x| (-8..8).any(|y| dark(hw, x, y) < 40));
            match (form, charging) {
                (ui::ST_PLAIN, false) => assert!((-10..10).all(|y| (4..50).all(|a| { let is = dark(&hw, x + a, y); about(is, 1.0) || about(is, 0.40) || a.abs_diff(54 * pct / 100) < 2 })), "{when}: only the body"),
                (ui::ST_PLAIN, true) => assert!(hw.screen[..] == bolt.screen[..], "{when}: it says so as ever"),
                (_, false) => assert!(hw.screen[..] == own.screen[..], "{when}: the phone's own"),
                (_, true) => {
                    // all of it stands in the body, which is whole: no gap, nothing over or under it, and as much room at its left as at its right
                    assert!((-28..28).all(|y| (-13..13).contains(&y) || (x..right).all(|x| dark(&hw, x, y) == 0)) && [0, 1, 52, 53].iter().all(|&a| dark(&hw, x + a, 0) == dark(&own, x + a, 0)), "{when}");
                    let light: Vec<u32> = (x + 2..right - 2).filter(|&x| (-8..8).filter(|&y| dark(&hw, x, y) < 40).count() > 1).collect();
                    let (l, r) = (light[0] - x, right - 1 - light[light.len() - 1]);
                    assert!(l.abs_diff(r) <= 3 && l >= 3, "{when}: {l} {r}");
                    assert!(inside(&hw, 54 - r - 8, 54 - r), "{when}: the bolt is at the right");
                }
            }
            shots.push(hw);
        }
        shots.extend([own, bolt]);
    }
    if let Ok(dir) = std::env::var("BAND_SHOTS") {
        // (six beside each other: without a figure, that charging, with it always, that charging, the phone's own, that charging)
        let (w, h) = (90usize, 44usize);
        let mut out = format!("P6 {} {} 255\n", 6 * w * 4, 4 * h * 4).into_bytes();
        for py in 0..4 * h * 4 {
            for px in 0..6 * w * 4 {
                let hw = &shots[py / 4 / h * 6 + px / 4 / w];
                let p = hw.screen[((ui::LINE_ROWS.0 as usize - 2 + py / 4 % h) * W as usize) + (x as usize - 20 + px / 4 % w)];
                out.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
        }
        std::fs::write(format!("{dir}/battery.ppm"), out).unwrap();
    }
}

#[test]
fn a_low_charge_has_no_colour_and_one_that_charges_has_a_bolt_over_its_middle() {
    let x = ui::CHARGE_AT;
    // (28 December, the owner: "I don't like red design for low battery") However little there is, all of it is black, white or between the two, charging or not
    for pct in 0..=20 {
        for word in [0, ui::ST_CHARGING] {
            let hw = band_over_white(band_word(false, 0, pct, word), true);
            assert!((0..trusted::BAND_H * W).all(|i| { let p = hw.screen[i as usize]; p >> 16 & 255 == p >> 8 & 255 && p >> 8 & 255 == p & 255 }), "{pct} %: a colour");
        }
    }
    // (28 December, the owner, of the Mac's: "for charging actually this icon that the Mac uses while charging is good"; and of the body that got another width for it: "I don't like the charging battery thing expanding on being charged") The
    // body stays as it is while it charges, and says how far it is full; there is no figure in it, but a bolt in the same ink over its middle, a little higher than the body, and round the bolt a gap one sees the ground
    // through. Nothing stands beside it, and what stands before it does not move.
    let from = x;
    let middle = from + ui::CHARGE.0 / 2;
    for pct in [4, 30, 47, 88, 100] {
        let (on, off) = (band_over_white(band_word(true, 5, pct, ui::ST_CHARGING), true), band_over_white(band_word(true, 5, pct, 0), true));
        assert!(dark(&on, from + 1, 0) > 60 && dark(&on, from - 1, 0) == 0 && (-28..28).all(|y| dark(&on, RIGHT, y) == 0), "{pct}");
        // the bolt is whole and in the ink, however little there is in the body
        assert!(about(dark(&on, middle, 0), 1.0) && about(dark(&on, middle - 1, -1), 1.0), "{pct}");
        // it reaches clearly out of the body, by 3 at either end, and is whole there: no row of it is cut off (28 December: "slightly too small, so it doesn't overreach the icon slightly and looks cut off")
        let rows: Vec<i32> = (-20..20).filter(|&y| (from..RIGHT).any(|x| dark(&on, x, y) > 100)).collect();
        assert_eq!((rows[0], rows[rows.len() - 1]), (-16, 15), "{pct}");
        assert!((-28..28).all(|y| (-16..16).contains(&y) || (from..RIGHT).all(|x| dark(&on, x, y) == 0)), "{pct}: and nothing over or under it");
        assert!([-15, 14].iter().all(|&y| (from..RIGHT).filter(|&x| dark(&on, x, y) > 200).count() >= 2), "{pct}: its ends are round, not flat");
        // along the middle: the body, nothing, the bolt, nothing, the body
        let gaps = |y: i32| {
            let line: Vec<bool> = (from + 3..RIGHT - 3).map(|x| dark(&on, x, y) < 40).collect();
            (line.windows(2).filter(|w| w[1] && !w[0]).count(), line.iter().filter(|g| **g).count())
        };
        for y in [-8, -4, 4, 8] {
            let (n, wide) = gaps(y);
            assert!(n == 2 && (2..=14).contains(&wide), "{pct}, row {y}: {n} gaps, {wide} wide");
        }
        // how far it is full is seen left and right of the bolt; nothing of a figure
        let share = |at: u32| if at + 1 <= from + (54 * pct.max(4)) / 100 { 1.0 } else { 0.40 };
        assert!([8, 43].iter().all(|&at| about(dark(&on, from + at, 0), share(from + at))), "{pct}: {} {}", dark(&on, from + 8, 0), dark(&on, from + 43, 0));
        // Wi-Fi
        let last = |hw: &Fake, a: u32| (a - 60..a).rev().find(|&x| (-20..20).any(|y| dark(hw, x, y) > 60)).unwrap();
        assert_eq!(last(&on, x), last(&off, x));
        // and beside the bolt the body is the one it is without
        assert!((-13..13).all(|y| (0..8).chain(46..54).all(|k| dark(&on, x + k, y) == dark(&off, x + k, y))), "{pct}: the body is another");
        // the gap is as wide everywhere: the ground is seen from 0 to 2.6 px from the bolt, and nowhere further
        let bolt = |x: i32, y: i32| (0..54).contains(&x) && (-16..16).contains(&y) && dark(&on, from + x as u32, y) > 200;
        for (cx, cy) in (6..48).flat_map(|x| (-9..9).map(move |y| (x, y))).filter(|&(x, y)| dark(&on, from + x as u32, y) < 25) {
            let near = (-5..=5).flat_map(|a| (-5..=5).map(move |b| (a, b))).filter(|&(a, b)| bolt(cx + a, cy + b)).map(|(a, b)| a * a + b * b).min().unwrap_or(99);
            assert!(near <= 9, "{pct}: a hole at ({cx}, {cy})");
        }
    }
    // on black it is all of it in white, and over a picture that is seen in the gap
    for ground in [0xff00_0000u32, 0xff30_6090] {
        let mut hw = Fake::new();
        hw.screen[..(trusted::BAND_H * W) as usize].fill(ground);
        let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, trusted::BAND_H));
        ui::paint_over(&mut pen, band_word(true, 5, 80, ui::ST_CHARGING), 0, &ui::VoiceRender::ZERO, 0xffff_ffff, true);
        let row = |y: i32| (from + 3..RIGHT - 3).map(move |x| (((ui::LINE_ROWS.0 + 20) as i32 + y) as u32 * W + x) as usize).collect::<Vec<_>>();
        assert!(hw.screen[row(0)[24]] == 0xffff_ffff && [-6, 6].iter().all(|&y| row(y).iter().filter(|&&at| hw.screen[at] == ground).count() >= 2), "{ground:#x}");
    }
}

#[test]
fn the_signal_is_four_lines_that_stand_on_the_words_line() {
    let two = band_over_white(band_word(true, 3, 50, 0), true);
    let right = ui::CHARGE_AT - 20 - 34 - 16;
    let bar = |k: u32| right - 29 + 8 * k + 2;
    assert!(about(dark(&two, bar(0), 8), 1.0) && about(dark(&two, bar(1), 8), 1.0) && about(dark(&two, bar(2), 8), 0.24) && about(dark(&two, bar(3), 8), 0.24));
    assert!((0..4).all(|k| dark(&two, bar(k), 11) == 0), "they stand on one line");
    assert!(dark(&two, bar(3), -11) > 0 && dark(&two, bar(2), -11) == 0 && dark(&two, bar(0), 0) == 0, "each higher than the last");
    assert_eq!((dark(&two, right + 4, 8), dark(&two, bar(0) + 5, 8)), (0, 0), "room between them");
}

/// "LTE" and "No SIM" are said only where there is no Wi-Fi: beside the camera there is no room for both, and with Wi-Fi nobody asks.
#[test]
fn what_network_it_is_is_said_only_without_wifi() {
    let end = ui::CHARGE_AT - 20;
    let ink = |hw: &Fake, x0: u32, x1: u32, over: u32| (x0..x1).flat_map(|x| (-14..14).map(move |y| (x, y))).filter(|&(x, y)| dark(hw, x, y) > over).count();
    let lte = band_over_white(band_word(false, 5, 50, ui::ST_LTE), true);
    assert!(ink(&lte, end - 48, end, 200) > 150, "LTE");
    assert!(ink(&lte, end - 48 - 10 - 29, end - 48 - 9, 200) > 250, "the bars before it");
    let wifi = band_over_white(band_word(true, 5, 50, ui::ST_LTE), true);
    assert!(ink(&wifi, end - 34, end, 200) > 120 && ink(&wifi, end - 34 - 16 - 29, end - 34 - 15, 200) > 250, "Wi-Fi, and the bars before it");
    assert_eq!(ink(&wifi, W / 2, end - 34 - 16 - 30, 0), 0, "and nothing else");
    let none = band_over_white(band_word(false, 5, 50, ui::ST_NO_SIM), true);
    let words = (end - 95..end).flat_map(|x| (-14..14).map(move |y| (x, y))).map(|(x, y)| dark(&none, x, y)).max().unwrap();
    assert!((120..=145).contains(&words), "No SIM at 56 %, and no bars: {words}");
    let none = band_over_white(band_word(true, 0, 50, ui::ST_NO_SIM), true);
    assert_eq!(ink(&none, W / 2, end - 35, 0), 0, "with Wi-Fi it is not said");
}

/// BAND_SHOT=FILE.ppm: the line in its states, on white and on black, each three times as large as it is.
#[test]
fn how_the_line_looks() {
    let Ok(file) = std::env::var("BAND_SHOT") else { return };
    let states = [(true, 5, 62, 0), (true, 3, 100, 0), (false, 4, 38, ui::ST_LTE), (true, 0, 9, ui::ST_NO_SIM), (true, 5, 47, ui::ST_CHARGING), (true, 5, 100, ui::ST_CHARGING), (false, 4, 12, ui::ST_LTE | ui::ST_CHARGING), (false, 0, 74, ui::ST_NO_SIM | ui::ST_CHARGING)];
    let (w, h, k) = (W as usize, trusted::BAND_H as usize, 3);
    let mut out = vec![0x80u8; w * k * states.len() * 2 * (h * k / 2 + 6) * 3];
    for (n, (night, s)) in [false, true].into_iter().flat_map(|n| states.map(|s| (n, s))).enumerate() {
        let mut hw = Fake::new();
        hw.screen[..w * h].fill(if night { 0xff00_0000 } else { 0xffff_ffff });
        let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, trusted::BAND_H));
        ui::paint_over(&mut pen, (1 << 31 | 14 * 60 + 2) | band_word(s.0, s.1, s.2, s.3) & !46, 0, &ui::VoiceRender::ZERO, if night { 0xffff_ffff } else { ui::STUDIO_INK }, true);
        for y in 0..h * k / 2 {
            for x in 0..w * k {
                let p = hw.screen[(y / k + ui::LINE_ROWS.0 as usize + 2) * w + x / k];
                let at = ((n * (h * k / 2 + 6) + y) * w * k + x) * 3;
                out[at..at + 3].copy_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
        }
    }
    let mut all = format!("P6 {} {} 255\n", w * k, states.len() * 2 * (h * k / 2 + 6)).into_bytes();
    all.extend(out);
    std::fs::write(file, all).unwrap();
}

// ---- the system's questions (Faceplate 7be4554: os/system.js `allow`) ----

#[test]
fn every_question_is_a_sentence_as_the_design_asks_it() {
    use trusted::*;
    for (cap, words) in [
        (CAP_LOCATION, "use where you are"),
        (CAP_USB_SERIAL, "read and write the serial port"),
        (CAP_NET, "use the internet"),
        (CAP_MIC, "use the microphone"),
        (CAP_CAMERA, "use the camera"),
        (CAP_BLUETOOTH, "use Bluetooth"),
        (CAP_INSTALL_APPS, "install apps"),
        (CAP_JIT, "run code it writes"),
        (CAP_LLM, "use the Agent model"),
    ] {
        assert_eq!(cap_words(cap), Some(words));
    }
    assert_eq!(format!("Allow qaorbit to {}?", cap_words(CAP_LLM).unwrap()), "Allow qaorbit to use the Agent model?");
    // no word in capitals, in any question the trusted UI asks
    for bit in 0..32 {
        if let Some(w) = cap_words(1 << bit) {
            assert!(w.split(' ').all(|word| word.len() < 2 || word.bytes().any(|b| b.is_ascii_lowercase())), "{w}");
            assert!(w.as_bytes()[0].is_ascii_lowercase(), "{w}: it follows \"Allow Compass to\"");
        }
    }
}

/// No line of a question is one word alone under a full one: its lines are about as long as each other, and never more of them than it needs.
#[cfg(band_over_app)]
#[test]
fn the_lines_of_a_question_are_about_as_long_as_each_other() {
    for (words, lines) in [
        (&b"Allow Compass to use where you are?"[..], &[&b"Allow Compass to"[..], b"use where you are?"][..]),
        (b"Allow Maps to use where you are?", &[b"Allow Maps to use", b"where you are?"]),
        (b"Turn on USB access?", &[b"Turn on USB access?"]),
        (b"Install a system from Wilhelmina's MacBook Pro?", &[b"Install a system from", b"Wilhelmina's MacBook Pro?"]),
        (b"", &[]),
    ] {
        let (at, n) = ui::question_lines(words);
        assert_eq!(at[..n].iter().map(|&(a, b)| &words[a..b]).collect::<Vec<_>>(), lines);
    }
}

#[test]
fn credential_migration_words_fit_the_classic_prompt() {
    let words = trusted::cap_words(trusted::CAP_CREDENTIAL_MIGRATION).unwrap();
    assert_eq!(words, "keep protected data when updated");
    // Classic prompt uses 6-pixel advance at scale 3, with a 628-pixel panel.
    assert!(words.len() * 6 * 3 <= 628);
}

/// A pairing is answered as every question on the phone: Pair is tapped where Allow is, at the right of the card's foot, and Cancel where Don't allow is. Where that foot is says the card that is drawn.
#[test]
fn in_studio_a_pairing_is_answered_on_the_allow_card_s_keys() {
    use trusted::*;
    assert_eq!(studio_rect(ALLOW, 600), [368, 600, 272, 104]);
    assert_eq!(studio_rect(DENY, 600), [80, 600, 272, 104]);
    let answer = |x: i32, y: i32| {
        let mut ui = Ui::new();
        (ui.studio, ui.studio_y) = (true, 600);
        assert!(ui.ask(Ask::pair(7, b"Braun LE 1", b"482913", PAIR_NUMERIC)));
        ui.arm(0, false);
        let t = QUIET_NS + 1;
        ui.touch(x, y, true, t);
        ui.touch(x, y, false, t + 50_000_000);
        ui.answer
    };
    assert_eq!(answer(500, 650), Some((7, true)), "Pair");
    assert_eq!(answer(370, 602), Some((7, true)), "Pair, near its corner");
    assert_eq!(answer(200, 650), Some((7, false)), "Cancel");
    assert_eq!(answer(350, 702), Some((7, false)), "Cancel, near its corner");
    // beside the keys, in the card's margin
    assert_eq!(answer(70, 650), None);
    assert_eq!(answer(650, 650), None);
    assert_eq!(answer(500, 710), None);
    assert_eq!(answer(360, 650), None, "between the keys");
    // and before anything is drawn there is no key anywhere
    let mut ui = Ui::new();
    ui.studio = true;
    assert!(ui.ask(Ask::pair(7, b"Braun LE 1", b"482913", PAIR_NUMERIC)));
    ui.arm(0, false);
    for y in (0..1600).step_by(20) {
        ui.touch(500, y, true, QUIET_NS + 1);
        ui.touch(500, y, false, QUIET_NS + 50_000_000);
    }
    assert_eq!(ui.answer, None);
}

#[test]
fn in_studio_the_screenshots_keys_are_where_its_card_draws_them() {
    use trusted::*;
    for b in [ALLOW, DENY] {
        let [x, y, w, h] = studio_rect(b, 420);
        assert_eq!(snapshot_hit((x + w / 2) as i32, (y + h / 2) as i32, Some(420)), Some(b));
        let [x, y, w, h] = snapshot_rect(b);
        assert_eq!(snapshot_hit((x + w / 2) as i32, (y + h / 2) as i32, None), Some(b));
    }
    // the old look's Share is not a key of Studio's card
    let [x, y, w, h] = snapshot_rect(ALLOW);
    assert_eq!(snapshot_hit((x + w / 2) as i32, (y + h / 2) as i32, Some(420)), None);
}

#[test]
fn closing_mask_matches_the_full_painter() {
    let mut hw = Fake::new();
    let mut d = ui::Droplet::new();
    d.tone = 0xffdc_caff;
    for way in [0.0, -0.04, -0.128, -0.29, -0.51, -0.819, -0.98] {
        d.track(way, false);
        let o = d.outline();
        hw.screen[..PIXELS].fill(0);
        let mut pen = ui::Pen::new(&mut hw, SCREEN);
        ui::paint_droplet(&mut pen, &d, &o, None, false, true);
        for y in trusted::BAND_H..H {
            let mut row = [0xdead_beef; W as usize];
            ui::side_mask(&mut row, 0, y, &d, &o);
            let at = (y * W) as usize;
            assert!(row == hw.screen[at..at + W as usize], "way={way} row={y}");
        }
    }
}

#[test]
fn alpha_overlay_porter_duff() {
    let mut hw = Fake::new();
    // Transparent DMA0 canvas (`0x0000_0000` background).
    hw.screen[..PIXELS].fill(0x0000_0000);
    // White clock/status ink over dark background (status bit 31 active + 85% battery + Wi-Fi).
    let status = 0x8000_0000u32 | (1 << 16) | (1 << 17) | (85 << 18) | (10 * 60 + 25);
    let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, trusted::BAND_H));
    ui::paint_over(&mut pen, status, 0, &ui::VoiceRender::ZERO, ui::LIGHT_INK, false);
    // Background pixel between glyphs must remain fully transparent so VIG0 shows through.
    assert_eq!(hw.screen[(40 * W + 394) as usize], 0x0000_0000);
    // Notice battery soft outline and anti-aliased glyph pixels carry real alpha in bits 31:24.
    let mut saw_semi = false;
    let mut saw_opaque = false;
    for y in 16..52 {
        for x in 16..704 {
            let a = hw.screen[(y * W + x) as usize] >> 24;
            saw_semi |= a > 0 && a < 255;
            saw_opaque |= a == 255;
        }
    }
    assert!(saw_semi && saw_opaque, "expected both anti-aliased and opaque ink pixels");
}

/// Two colours no eye tells apart.
fn near(a: u32, b: u32) -> bool {
    [0, 8, 16].iter().all(|s| ((a >> s) & 255u32).abs_diff((b >> s) & 255) <= 3)
}

/// `r` of a picture as wide as the screen.
fn paint(px: &mut [u32], r: Rect, c: u32) {
    for y in r.y0..r.y1 {
        px[(y * W + r.x0) as usize..(y * W + r.x1) as usize].fill(c);
    }
}

/// Whatever the band prints lies where it says it does: only what is there says which ink it is printed in.
#[test]
fn the_band_prints_where_it_says() {
    let base = 0x8000_0000u32 | (1 << 17) | (85 << 18);
    for studio in [false, true] {
        for minute in [0u32, 9 * 60 + 41, 23 * 60 + 59] {
            for more in [0, 1 << 16, 1 << 16 | ui::ST_CHARGING, 1 << 16 | ui::ST_NO_SIM, 1 << 16 | 5 << 25, 1 << 16 | 5 << 25 | ui::ST_LTE, 3 << 25] {
                // (on the phone nothing is printed for what listens or looks: that is the server's point. Elsewhere the lamps have places of their own, beside the camera)
                for lamps in if cfg!(band_over_app) { &[0u32, 1, 2, 3, 4, 5, 7][..] } else { &[0][..] } {
                    let lamps = *lamps;
                    let status = base | minute | more;
                    let mut hw = Fake::new();
                    hw.screen.fill(0xff00_ff00);
                    let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, trusted::BAND_H));
                    ui::paint_over(&mut pen, status, lamps, &ui::VoiceRender::ZERO, 0xff19_1620, studio);
                    let at = ui::stands(status);
                    let (mut least, mut most) = ([W; 2], [0; 2]);
                    for y in 0..trusted::BAND_H {
                        for x in 0..W {
                            if hw.screen[(y * W + x) as usize] != 0xff00_ff00 {
                                let side = (x >= W / 2) as usize;
                                (least[side], most[side]) = (least[side].min(x), most[side].max(x + 1));
                            }
                        }
                    }
                    for side in 0..2 {
                        let (a, b) = at[side];
                        assert!(least[side] >= a && most[side] <= b, "{status:#x} lamps {lamps} studio {studio}: printed {}..{}, said {a}..{b}", least[side], most[side]);
                        assert!(least[side] <= a + 6 && most[side] + 8 >= b, "{status:#x} lamps {lamps} studio {studio}: printed {}..{}, said {a}..{b}", least[side], most[side]);
                    }
                }
            }
        }
    }
}

/// A pixel of the application's plane as the mixer passes it on: so much of its light, of 255, and so much white (`Hardware::page_keeps`).
fn kept(px: u32, (keep, white): (u8, u8)) -> u32 {
    if (keep, white) == (255, 0) {
        return px;
    }
    (0..3).fold(0xff00_0000, |c, s| c | (((px >> (8 * s) & 255) * keep as u32 / 255 + white as u32).min(255) << (8 * s)))
}

/// Round the camera there is the island's black or the page, and at the edge of that black what lies between the two: nothing else at all, no disk, no margin and no ring. (All of the page is of one colour.)
pub fn only_the_black_or_the_page(shown: impl Fn(u32, u32) -> u32, label: &str) {
    let page = shown(4, H - 6);
    let ch = |c: u32| [c >> 16 & 255, c >> 8 & 255, c & 255];
    for y in 0..56u32 {
        for x in 328..392u32 {
            let c = shown(x, y);
            if c == ISLAND || c == page {
                continue;
            }
            let near = |of: u32| (y.saturating_sub(3)..y + 4).any(|v| (x - 3..x + 4).any(|u| shown(u, v) == of));
            assert!(near(ISLAND) && near(page), "{label}: ({x},{y}) is {c:08x}, neither the black nor the page ({page:08x}), and no edge of the two");
            let share = ch(c).iter().sum::<u32>() as f32 / ch(page).iter().sum::<u32>().max(1) as f32;
            assert!(ch(c).iter().zip(ch(page)).all(|(&c, p)| (c as f32 - p as f32 * share).abs() < 3.0), "{label}: ({x},{y}) is {c:08x}: no black over {page:08x}");
        }
    }
}

/// The Moto G Play as Display has it: scanout is a transparent plane of two buffers (DMA0), over the plane that reads the application's surface
/// (VIG0); both are changed at the panel's refresh. What is written is counted.
#[cfg(band_over_app)]
struct ZcAlphaBoard {
    fb: [Vec<u32>; 2],
    /// The runtime's surfaces: two, or three as the phone has.
    open: Vec<Vec<u32>>,
    fb_front: usize,
    fb_back: usize,
    fb_pending: Option<(usize, u32)>,
    fb_dirty: bool,
    fb_stale: [Damage; 2],
    alpha_clean_h: [u32; 2],
    copied_pixels: u64,
    /// A game's draw is on the GPU: the service answers a copy BUSY.
    gpu_busy: bool,
    written: u64,
    /// How many pixels of the application's surfaces Display has asked for.
    page_read: u64,
    plane_switches: u32,
    zc_hw_active: bool,
    zc_vig0_rect: Option<Rect>,
    zc_vig0_buf: usize,
    zc_target: Option<(Rect, usize)>,
    zc_dirty: bool,
    zc_pending: Option<(usize, u32)>,
    zc_dma_want_h: u32,
    zc_dma_hw_h: u32,
    /// What the application's plane keeps of its light, and the white it gets: asked for, committed, and as the panel has it.
    page: [(u8, u8); 3],
    /// The plane's height as the panel has it by now.
    latched_h: u32,
    /// So many refreshes each plane misses from now on: the one with what Display prints, and the application's. (On the phone each has a flip of its own.)
    misses: [u32; 2],
    /// What waits for the panel of both was committed in one go.
    together: bool,
    open_ro_stale: [Damage; 3],
    ro_invalidations: Vec<(usize, u32, u32)>,
    open_rows_calls: usize,
    blit_open_calls: usize,
    cleaned_open: Vec<(usize, Rect)>,
    clock: u32,
    now: u64,
    key_win: [u8; 4096],
    pin: Option<([u8; 32], [u8; 16], u32)>,
    pin_failures: u32,
    next_tap: Option<(i32, i32, bool)>,
    /// Touch's reports with the controller's own times, where it has any.
    ring: std::collections::VecDeque<(i32, i32, bool, u64)>,
}
#[cfg(band_over_app)]
impl ZcAlphaBoard {
    fn new() -> Self {
        Self::of(2)
    }
    fn of(surfaces: usize) -> Self {
        let mut s1 = Damage::new();
        s1.add(SCREEN);
        Self {
            fb: [vec![0xffff_00ff; PIXELS + TAIL_WORDS], vec![0xffff_00ff; PIXELS + TAIL_WORDS]],
            open: vec![vec![0; PIXELS]; surfaces],
            fb_front: 0,
            fb_back: 1,
            fb_pending: None,
            fb_dirty: false,
            fb_stale: [Damage::new(), s1],
            alpha_clean_h: [0; 2],
            copied_pixels: 0,
            gpu_busy: false,
            written: 0,
            page_read: 0,
            plane_switches: 0,
            zc_hw_active: false,
            zc_vig0_rect: None,
            zc_vig0_buf: 0,
            zc_target: None,
            zc_dirty: false,
            zc_pending: None,
            zc_dma_want_h: trusted::BAND_H,
            zc_dma_hw_h: 0,
            page: [(255, 0); 3],
            latched_h: 0,
            misses: [0; 2],
            together: false,
            open_ro_stale: [const { Damage::new() }; 3],
            ro_invalidations: Vec::new(),
            open_rows_calls: 0,
            blit_open_calls: 0,
            cleaned_open: Vec::new(),
            clock: 0,
            now: 1_000_000_000,
            key_win: [0; 4096],
            pin: None,
            pin_failures: 0,
            next_tap: None,
            ring: Default::default(),
        }
    }
    fn fill_open_gpu(&mut self, buf: usize, r: Rect, px: u32) {
        for y in r.y0..r.y1 {
            let a = (y * W + r.x0) as usize;
            let b = (y * W + r.x1) as usize;
            self.open[buf][a..b].fill(px);
        }
    }
    fn shown_pixel(&self, x: u32, y: u32) -> u32 {
        if self.zc_hw_active {
            let bg = kept(self.open[self.zc_vig0_buf][(y * W + x) as usize], self.page[2]);
            if y < if self.fb_pending.is_some() { self.latched_h } else { self.zc_dma_hw_h } {
                let ov = self.fb[self.fb_front & 1][(y * W + x) as usize];
                ui::overlay_blend(bg, ov)
            } else {
                bg
            }
        } else {
            self.fb[self.fb_front & 1][(y * W + x) as usize]
        }
    }
    fn sync_fb_back(&mut self, max_h: u32) {
        let (front, back) = (self.fb_front & 1, self.fb_back & 1);
        let max_h = max_h.min(H);
        if self.zc_target.is_some() {
            let copy_limit = self.alpha_clean_h[front].min(max_h);
            if max_h > copy_limit {
                let y0 = planes::alpha_clear_start(trusted::BAND_H, copy_limit, self.alpha_clean_h[back], self.fb_dirty);
                if y0 < max_h {
                    let clear_r = Rect::new(0, y0, W, max_h);
                    self.fb[back][(y0 * W) as usize..(max_h * W) as usize].fill(0);
                    self.fb_stale[back].subtract(clear_r);
                    self.fb_stale[front].add(clear_r);
                }
            }
            let back_clean = self.alpha_clean_h[back];
            if back_clean < copy_limit {
                let dirty_y0 = back_clean.max(trusted::BAND_H.min(copy_limit));
                if dirty_y0 < copy_limit {
                    self.fb_stale[back].add(Rect::new(0, dirty_y0, W, copy_limit));
                }
            }
            let copy_rect = Rect::new(0, 0, W, copy_limit);
            let mut sync = Damage::new();
            for p in self.fb_stale[back].rects() {
                let hit = p.intersect(&copy_rect);
                if !hit.is_empty() {
                    sync.add(hit);
                }
            }
            self.fb_stale[back].subtract(copy_rect);
            for p in sync.rects() {
                self.copied_pixels += p.area();
                for y in p.y0..p.y1 {
                    let a = (y * W + p.x0) as usize;
                    let b = (y * W + p.x1) as usize;
                    let s = self.fb[front][a..b].to_vec();
                    self.fb[back][a..b].copy_from_slice(&s);
                }
            }
            self.alpha_clean_h[back] = max_h;
            return;
        }
        let sync = self.fb_stale[back].take();
        for p in sync.rects() {
            for y in p.y0..p.y1 {
                let a = (y * W + p.x0) as usize;
                let b = (y * W + p.x1) as usize;
                let s = self.fb[front][a..b].to_vec();
                self.fb[back][a..b].copy_from_slice(&s);
            }
        }
    }
    fn vsync(&mut self, d: &mut server::Display) -> bool {
        let some = self.latch(d);
        if some {
            d.tick(self);
        }
        some
    }
    /// The panel's refresh: it takes over what was committed. (Display's pass comes after it.)
    fn latch(&mut self, d: &mut server::Display) -> bool {
        let late = |n: &mut u32, waits: bool| waits && *n > 0 && { *n -= 1; true };
        let (mut fb_late, mut zc_late) = (late(&mut self.misses[0], self.fb_pending.is_some()), late(&mut self.misses[1], self.zc_pending.is_some()));
        // (what one write to the chip's flush register said of both comes at one refresh)
        if self.together && self.fb_pending.is_some() && self.zc_pending.is_some() {
            (fb_late, zc_late) = (fb_late || zc_late, fb_late || zc_late);
        }
        // (how high the plane is, and what the mixer does to the page under it, is written with its buffer, and taken over with that)
        if !fb_late {
            self.page[2] = self.page[1];
            self.latched_h = self.zc_dma_hw_h;
        }
        let fb_done = if fb_late { None } else { self.fb_pending.take() };
        let zc_done = if zc_late { None } else { self.zc_pending.take() };
        if fb_done.is_none() && zc_done.is_none() {
            return false;
        }
        if let Some((buf, _)) = fb_done {
            self.fb_front = buf;
            self.fb_back = 1 - buf;
        }
        let mut comp_done = false;
        if let Some((open_buf, _)) = zc_done {
            if open_buf != 0xff {
                self.zc_vig0_buf = open_buf;
                comp_done = d.comp.latched(self, open_buf);
            }
        }
        if !comp_done {
            d.comp.flips = d.comp.flips.wrapping_add(1);
        }
        true
    }
}
#[cfg(band_over_app)]
impl Hardware for ZcAlphaBoard {
    fn classic_row(&mut self, _: u32, _: usize, _: &mut [u32; CLASSIC_W]) {}
    fn scanout(&mut self) -> &mut [u32] {
        &mut self.fb[self.fb_back & 1]
    }
    fn scanout_row(&mut self, y: usize) -> &[u32] {
        let at = y * W as usize;
        &self.fb[self.fb_front & 1][at..at + W as usize]
    }
    fn ticks(&mut self) -> u32 { self.clock }
    fn ticks_per_ms(&mut self) -> u32 { 1000 }
    fn set_open_gpu_dma(&mut self, buf: usize, gpu_dma: bool) {
        if gpu_dma {
            self.open_ro_stale[buf].add(SCREEN);
        }
    }
    fn open_surface(&mut self, buf: usize) -> Option<&[u32]> {
        self.open_surface_rows(buf, 0, H)
    }
    fn open_surface_rows(&mut self, buf: usize, y0: u32, y1: u32) -> Option<&[u32]> {
        let idx = buf;
        self.page_read += (y1.saturating_sub(y0) * W) as u64;
        if y0 < y1 {
            let want = Rect::new(0, y0, W, y1.min(H));
            let mut hit = Damage::new();
            for p in self.open_ro_stale[idx].rects() {
                let sub = p.intersect(&want);
                if !sub.is_empty() {
                    hit.add(sub);
                }
            }
            for p in hit.rects() {
                self.open_ro_stale[idx].subtract(*p);
                self.ro_invalidations.push((idx, p.y0, p.y1));
            }
        }
        Some(&self.open[idx])
    }
    fn open_rows(&mut self, buf: usize, r: Rect) {
        self.open_rows_calls += 1;
        let _ = self.open_surface_rows(buf, r.y0, r.y1);
        let dst = self.fb_back & 1;
        for y in r.y0..r.y1 {
            let a = (y * W + r.x0) as usize;
            let b = (y * W + r.x1) as usize;
            self.fb[dst][a..b].copy_from_slice(&self.open[buf][a..b]);
        }
    }
    fn blit_open(&mut self, buf: usize, r: Rect) -> bool {
        self.blit_open_calls += 1;
        let _ = self.open_surface_rows(buf, r.y0, r.y1);
        let dst = self.fb_back & 1;
        for y in r.y0..r.y1 {
            let a = (y * W + r.x0) as usize;
            let b = (y * W + r.x1) as usize;
            self.fb[dst][a..b].copy_from_slice(&self.open[buf][a..b]);
        }
        true
    }
    fn glyph(&self, c: u8) -> Option<[u8; 5]> {
        (c != b' ').then_some([0x7f; 5])
    }
    fn has_open_layer(&mut self) -> bool { true }
    fn open_surfaces(&self) -> usize { self.open.len() }
    fn open_layer_shadow_latched(&self) -> bool { true }
    fn open_layer_alpha(&self) -> bool { true }
    fn set_overlay_height(&mut self, h: u32) {
        self.zc_dma_want_h = h.clamp(trusted::BAND_H, H);
    }
    fn page_keeps(&mut self, keep: u8, white: u8) {
        self.page[0] = (keep, white);
    }
    fn overlay_height(&self) -> u32 {
        if self.zc_hw_active { self.zc_dma_hw_h } else { 0 }
    }
    fn open_layer(&mut self, rows: Option<Rect>, buf: usize) -> bool {
        match rows {
            Some(r) => {
                assert_eq!(r, SCREEN, "alpha VIG0 must cover full-screen 0..1600");
                let want = Some((r, buf));
                if !self.zc_hw_active || self.zc_target != want {
                    self.zc_target = want;
                    self.zc_dirty = true;
                }
                true
            }
            None => {
                if self.zc_hw_active || self.zc_target.is_some() {
                    self.zc_target = None;
                    self.zc_dirty = true;
                }
                true
            }
        }
    }
    fn clean_open(&mut self, buf: usize, r: Rect) {
        self.cleaned_open.push((buf, r));
    }
    fn put_row(&mut self, y: u32, x0: u32, px: &[u32]) {
        self.written += px.len() as u64;
        let at = (y * W + x0) as usize;
        self.fb[self.fb_back & 1][at..at + px.len()].copy_from_slice(px);
    }
    fn scanout_double_buffered(&self) -> bool { true }
    fn scanout_back(&self) -> usize { self.fb_back & 1 }
    fn overlay_known(&self) -> u32 {
        if self.zc_hw_active && self.zc_target.is_some() { self.alpha_clean_h[self.fb_back & 1] } else { 0 }
    }
    fn scanout_ready(&self) -> bool { self.fb_pending.is_none() }
    fn scanout_wrote(&mut self, r: Rect) {
        let r = r.intersect(&SCREEN);
        if r.is_empty() {
            return;
        }
        self.fb_stale[self.fb_back & 1].subtract(r);
        self.fb_stale[self.fb_front & 1].add(r);
        if self.zc_target.is_none() && r.y1 > trusted::BAND_H {
            self.alpha_clean_h[self.fb_back & 1] = 0;
        }
        self.fb_dirty = true;
    }
    fn scanout_pair_ready(&self) -> bool {
        self.scanout_ready() && self.zc_pending.is_none()
    }
    fn layer_flip_waits(&self) -> bool { self.zc_pending.is_some() }
    fn scanout_replaced_overlay(&mut self, height: u32) {
        self.alpha_clean_h[self.fb_back & 1] = height;
        self.scanout_wrote(Rect::new(0, 0, W, height));
    }
    fn scanout_rewrites(&mut self, r: Rect) {
        if self.fb_pending.is_none() {
            self.fb_stale[self.fb_back & 1].subtract(r);
        }
    }
    // process.rs: copies wait while the GPU draws (its text runs in
    // services/display/test_fb_sync.py).
    fn scanout_presync(&mut self) {
        if !self.gpu_busy {
            self.scanout_sync_back();
        }
    }
    fn scanout_sync_back(&mut self) {
        if self.fb_pending.is_some() {
            return;
        }
        let h = if self.zc_target.is_some() { self.zc_dma_want_h } else { H };
        self.sync_fb_back(h);
    }
    fn scanout_commit(&mut self) {
        let page = self.zc_hw_active && self.zc_target.is_some() && self.page[0] != self.page[1];
        if !self.fb_dirty && !self.zc_dirty && (self.zc_target.is_none() || self.zc_dma_want_h == self.zc_dma_hw_h) && !page {
            return;
        }
        let (front, back) = (self.fb_front & 1, self.fb_back & 1);
        if let Some((rows, open_buf)) = self.zc_target {
            let dma_h = self.zc_dma_want_h.clamp(trusted::BAND_H, H);
            if !self.zc_hw_active {
                if self.fb_pending.is_some() || self.zc_pending.is_some() {
                    return;
                }
                let fb_update = self.fb_dirty;
                if fb_update {
                    self.sync_fb_back(dma_h);
                    self.fb_dirty = false;
                }
                self.zc_dirty = false;
                self.zc_hw_active = true;
                self.plane_switches += 1;
                self.zc_vig0_rect = Some(rows);
                self.zc_dma_hw_h = dma_h;
                self.page[1] = self.page[0];
                self.zc_pending = Some((open_buf, self.clock));
                if fb_update {
                    self.fb_pending = Some((back, self.clock));
                }
                return;
            }
            let dma_resize = dma_h != self.zc_dma_hw_h;
            let do_zc = self.zc_dirty && self.zc_pending.is_none();
            let do_fb = (self.fb_dirty || dma_resize) && self.fb_pending.is_none();
            let do_page = page && (do_fb || !self.fb_dirty && self.fb_pending.is_none());
            if do_page {
                self.page[1] = self.page[0];
            }
            if !do_zc && !do_fb {
                return;
            }
            self.together = do_zc && do_fb;
            if do_zc {
                self.zc_dirty = false;
                self.zc_vig0_rect = Some(rows);
                self.zc_pending = Some((open_buf, self.clock));
            }
            if do_fb {
                let target_fb = if self.fb_dirty {
                    self.sync_fb_back(dma_h);
                    self.fb_dirty = false;
                    back
                } else {
                    front
                };
                self.zc_dma_hw_h = dma_h;
                self.fb_pending = Some((target_fb, self.clock));
            }
            return;
        }
        if self.fb_pending.is_some() || (self.zc_hw_active && self.zc_pending.is_some()) {
            return;
        }
        let fb_update = self.fb_dirty;
        if fb_update {
            self.sync_fb_back(H);
            self.fb_dirty = false;
        }
        if self.zc_hw_active {
            self.zc_dirty = false;
            self.zc_hw_active = false;
            self.plane_switches += 1;
            self.zc_vig0_rect = None;
            self.zc_dma_hw_h = 0;
            self.page[1] = (255, 0);
            if fb_update {
                self.fb_pending = Some((back, self.clock));
            } else {
                self.zc_pending = Some((0xff, self.clock));
            }
        } else if fb_update {
            self.zc_dirty = false;
            self.fb_pending = Some((back, self.clock));
        } else {
            self.zc_dirty = false;
        }
    }
}
#[cfg(band_over_app)]
impl server::Board for ZcAlphaBoard {
    fn now_ns(&mut self) -> u64 { self.now }
    fn ring_live(&mut self) -> bool { false }
    fn ring_next_meta_ns(&mut self) -> Option<(i32, i32, bool, u8, u64)> { self.ring.pop_front().map(|(x, y, down, t)| (x, y, down, 0, t)) }
    fn ring_next(&mut self) -> Option<(i32, i32, bool)> { None }
    fn sample(&mut self) -> Option<(i32, i32, bool)> { self.next_tap }
    fn key_window(&mut self) -> &mut [u8] { &mut self.key_win }
    fn key_send(&mut self, len: usize) -> u32 {
        let Some((r, parts)) = server::vfsproto::decode(&self.key_win, len) else {
            return protocol::INVALID;
        };
        let (a, b) = parts[3];
        let data = self.key_win[a..b].to_vec();
        let mut state = server::vfsproto::OPEN;
        if r.op == server::vfsproto::UNLOCK {
            match (self.pin, data.get(server::vfsproto::ENTROPY..server::vfsproto::ENTROPY + 32)) {
                (Some(_), None) => state = server::vfsproto::LOCKED,
                (Some((want, _, _)), Some(secret)) => {
                    self.pin_failures += 1;
                    if secret == want {
                        self.pin_failures = 0;
                    } else {
                        state = server::vfsproto::WRONG;
                    }
                }
                (None, _) => {}
            }
        } else if r.op == server::vfsproto::SETPIN {
            let rest = &data[server::vfsproto::ENTROPY..];
            let flags = server::vfsproto::le32(rest, 0);
            if let Some((want, _, _)) = self.pin {
                if &rest[24..56] != want.as_slice() {
                    state = server::vfsproto::WRONG;
                }
            }
            if state == server::vfsproto::OPEN {
                self.pin = (flags & server::vfsproto::KEY_NEW != 0).then(|| {
                    (rest[56..88].try_into().unwrap(), rest[8..24].try_into().unwrap(), server::vfsproto::le32(rest, 4))
                });
            }
        }
        self.key_win[..len].fill(0);
        let (pin_set, salt, iterations) = match self.pin {
            Some((_, s, n)) => (true, s, n),
            None => (false, [0; 16], 0),
        };
        let info = server::vfsproto::KeyInfo {
            state, pin_set, alnum: false, formatted: false, seal: 0,
            failures: self.pin_failures, iterations, wait: 0, salt, usb: false, screen: false, finger: false,
        };
        info.encode(&mut self.key_win[server::vfsproto::REPLY..server::vfsproto::REPLY + server::vfsproto::KEYINFO]);
        server::vfsproto::reply(&mut self.key_win, 0, 0, state, server::vfsproto::KEYINFO, false);
        protocol::OK
    }
    fn kdf_iterations(&mut self) -> u32 { 1 }
}

/// A hand on the Moto G Play, the runtime behind it and the panel, for `both_buffers_hold_what_a_whole_print_gives`: every step by chance, and the
/// same for the same seed.
#[cfg(band_over_app)]
struct Play {
    d: server::Display,
    b: ZcAlphaBoard,
    /// Every print is made whole.
    whole: bool,
    chance: u64,
    voice: bool,
    /// Her page is in front, as the runtime tells; so many frames until it is, once it is asked for.
    hers: bool,
    coming: Option<u32>,
    pictures: u32,
    /// What the top edge says of the band with a frame, and what time it is; `says`: not by chance, but so.
    band: u16,
    says: Option<u16>,
    minute: u32,
    /// The liquid as it was printed into each buffer; looked at once the first pictures after the start are over.
    drawn: [ui::Droplet; 2],
    looks: bool,
    /// After every refresh, a number for each 32 rows: what is in the buffer that is shown, and in the other.
    seen: Vec<[Vec<u64>; 2]>,
    /// What was written for each picture with the body on the glass and no veil over it; and what all was copied from one buffer to the other,
    /// with it or without, once the first pictures after the start are over.
    written: Vec<u64>,
    copied: u64,
}
#[cfg(band_over_app)]
impl Play {
    fn new(seed: u64, whole: bool) -> Play {
        let mut p = Play {
            d: server::Display::new(), b: ZcAlphaBoard::of(2 + (seed / 2 % 2) as usize), whole, chance: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1, voice: seed % 3 == 0, hers: false, coming: None,
            pictures: 0, band: if seed % 2 == 0 { 3 } else { 0 }, says: None, minute: 600, drawn: [ui::Droplet::new(); 2], looks: false, seen: Vec::new(), written: Vec::new(), copied: 0,
        };
        p.sync();
        p.show();
        for _ in 0..8 {
            p.frame(None);
        }
        p.looks = true;
        p
    }
    fn of(&mut self, n: u64) -> u64 {
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 7;
        self.chance ^= self.chance << 17;
        (self.chance >> 11) % n
    }
    fn between(&mut self, a: i32, b: i32) -> i32 {
        a + self.of((b - a) as u64) as i32
    }
    fn call(&mut self, m: protocol::Message) -> protocol::Message {
        if self.whole {
            self.d.forget_prints();
        }
        let before = self.b.fb_pending;
        let r = self.d.call(&mut self.b, server::OPEN, m);
        self.printed(before);
        r
    }
    fn printed(&mut self, before: Option<(usize, u32)>) {
        if let Some((buf, _)) = self.b.fb_pending.filter(|p| Some(*p) != before) {
            self.drawn[buf & 1] = *self.d.liquid().1;
        }
    }
    fn sync(&mut self) {
        let mut m = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
        m.put_text(if self.hers { b"AGENT" } else { b"Home" });
        m.data[24..28].copy_from_slice(&(1u32 << 31 | self.minute % 1440 | 1 << 16 | 1 << 17 | 91 << 18).to_le_bytes());
        m.tail[4] = if self.voice { protocol::VOICE_ACTIVE } else { 0 };
        let r = self.call(m);
        if r.arg & protocol::EV_AGENT_OPEN != 0 {
            self.coming = Some(self.of(4) as u32);
        }
    }
    /// The next picture of what is in front, each another than the one before, into the surface Display gives.
    fn show(&mut self) {
        let back = self.d.comp.back();
        if !back.ready {
            return;
        }
        self.pictures += 1;
        let (n, hers) = (self.pictures, self.hers);
        for y in 0..H {
            // (hers is black, with keys on it; Home light, with tiles)
            let key = y / 100 % 2 == 1;
            let c = if hers { if key { 0xffd0_d0d0 } else { 0xff00_0000 } } else if key { 0xffe8_e8e8 } else { 0xffff_ffff };
            let row = &mut self.b.open[back.buf][(y * W) as usize..((y + 1) * W) as usize];
            row.fill(c);
            row[(n * 37 + y) as usize % 700] = 0xff00_0000 | n * 0x01_0305;
            // (signs that stand behind the time and the charge, or beside them: some give way, and what they stood on is laid over them)
            if (26..62).contains(&y) {
                let ink = if hers || key { 0xfff4_f4f4 } else { 0xff10_1010 };
                for x in [40 + n % 9, 76, 590 + n % 7, 640, 672] {
                    if (y - 26) / 4 % 2 == 0 { row[x as usize..x as usize + 14].fill(ink) } else { row[x as usize + 5] = ink }
                }
            }
        }
        let mut m = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
        m.arg = W | H << 16;
        (m.data[0], m.data[3]) = (back.buf as u8, if hers { 1 } else { 2 });
        [m.data[2], m.data[4]] = self.band.to_le_bytes();
        self.call(m);
    }
    fn lip(&mut self, value: u32, x: f32, under: bool, at_once: bool) -> bool {
        let mut m = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_LIP, value);
        m.arg = x.to_bits();
        (m.data[0], m.data[1]) = (under as u8, at_once as u8);
        self.call(m).op == protocol::OK
    }
    /// One of the panel's frames: its refresh, the hand's report, the runtime's pass.
    fn frame(&mut self, finger: Option<(i32, i32, bool)>) {
        let (copied, written) = (self.b.copied_pixels, self.b.written);
        self.refresh();
        if let Some((x, y, down)) = finger {
            if self.pictures % 2 == 0 {
                self.b.ring.push_back((x, y, down, self.b.now - 3_000_000));
            } else {
                self.b.next_tap = Some((x, y, down));
            }
            self.call(protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH, protocol::TOUCH_SAMPLE));
            self.b.next_tap = None;
        }
        if self.of(40) == 0 {
            self.minute += 1;
        }
        // the top edge comes and goes, a part of the band with it
        if self.of(9) == 0 {
            let [all, signal, wifi] = [self.of(16) as u16, self.of(16) as u16, self.of(16) as u16];
            self.band = [0, 3, 3, 1, 4, 2, 8 | 2 | all << 4 | 15 << 8 | 15 << 12, 8 | 1 | signal << 8, 8 | 4 | 15 << 8 | wifi << 12][self.of(9) as usize];
        }
        self.band = self.says.unwrap_or(self.band);
        match self.coming {
            Some(0) => {
                (self.coming, self.hers) = (None, true);
                // (what she says herself nobody says at the top)
                self.says = self.says.map(|_| 3);
                self.band = self.says.unwrap_or(self.band);
                // (its frame, then the word of it, or the other way round)
                if self.of(2) == 0 { self.show() } else { self.sync() }
                self.show();
            }
            Some(n) => self.coming = Some(n - 1),
            None => {}
        }
        self.sync();
        if self.of(3) != 0 {
            self.show();
        }
        let (d, spent) = (self.d.liquid().1, self.b.written - written);
        if d.body() && d.alpha() >= 1.0 && self.drawn.iter().all(|d| d.body() && d.alpha() >= 1.0) {
            self.written.push(spent);
        }
        if self.looks {
            self.copied += self.b.copied_pixels - copied;
        }
    }
    /// A frame's time later: the panel takes over what was committed (now and then that refresh is missed), what it shows is looked at, and Display
    /// makes its next picture.
    fn refresh(&mut self) {
        self.b.now += 16_700_000;
        self.b.clock = self.b.clock.wrapping_add(16_700);
        if self.of(14) != 0 {
            self.b.latch(&mut self.d);
            if self.looks {
                self.look();
            }
        }
        if self.whole {
            self.d.forget_prints();
        }
        let before = self.b.fb_pending;
        self.d.tick(&mut self.b);
        self.printed(before);
    }
    /// What is there after a refresh. And the glass is what it should be, by the liquid's own line.
    fn look(&mut self) {
        assert!(self.b.zc_hw_active);
        let (front, high) = (self.b.fb_front & 1, self.b.latched_h);
        let (over, app) = (&self.b.fb[front], &self.b.open[self.b.zc_vig0_buf]);
        let d = self.drawn[front];
        let (o, colour, dots, shown) = (d.outline(), d.colour(), ui::dots_box(&d), d.visible());
        // (some of the rows, others each time; under the band, and under the glow of her voice in the corners)
        for y in (trusted::BAND_H.max(ui::CORNER_ROWS) + self.seen.len() as u32 * 7 % 23..H).step_by(23) {
            if dots.is_some_and(|b| (b.1..b.3).contains(&y)) {
                continue;
            }
            let edge = if shown { W as f32 - o.at((y as f32 + 0.5) / 2.0) * 2.0 } else { W as f32 };
            for x in 0..W {
                let i = (y * W + x) as usize;
                let (under, is) = (app[i], if y < high { ui::overlay_blend(app[i], over[i]) } else { app[i] });
                let cover = (x as f32 + 1.0 - edge).clamp(0.0, 1.0) * d.alpha();
                let ok = (0..3).all(|c| {
                    let ch = |p: u32| (p >> (8 * c) & 255) as f32;
                    (ch(is) - (ch(under) + (ch(colour) - ch(under)) * cover)).abs() <= 6.0
                });
                assert!(ok, "refresh {}: ({x},{y}) is {is:08x} over {under:08x}, the liquid covers {cover} (phase {}, {} points in; the plane has {high} rows)", self.seen.len(), d.phase, d.tip());
            }
        }
        // over the band too: where the liquid lies there is nothing but it, beside the time and the charge. No sign of the page that gave way to
        // these is left on it, nor what was laid over that
        if shown && d.alpha() >= 1.0 && !self.voice {
            let stands = ui::stands(1 << 31 | 600 | 1 << 16 | 1 << 17 | 91 << 18);
            for y in 0..trusted::BAND_H {
                let edge = (W as f32 - o.at((y as f32 + 0.5) / 2.0) * 2.0).max(0.0).ceil() as u32;
                for x in (edge + 1..W).filter(|x| !stands.iter().any(|(a, b)| (a.saturating_sub(8)..b + 8).contains(x))) {
                    let is = over[(y * W + x) as usize];
                    assert_eq!(is, 0xff00_0000 | colour & 0x00ff_ffff, "refresh {}: ({x},{y}) on the liquid, which begins at {edge}", self.seen.len());
                }
            }
        }
        // (each pixel counts, and where it is: four sums side by side, so that it takes no time)
        let number = |s: &[u32]| {
            let mut h = [1u64, 2, 3, 4];
            for px in s.chunks_exact(4) {
                for (h, p) in h.iter_mut().zip(px) {
                    *h = h.wrapping_mul(0x100_0000_01b3) ^ *p as u64;
                }
            }
            h.iter().fold(0u64, |a, b| a.rotate_left(17) ^ b)
        };
        self.seen.push([front, 1 - front].map(|n| self.b.fb[n][..PIXELS].chunks_exact((32 * W) as usize).map(number).collect()));
    }
    fn wait(&mut self, frames: i32) {
        for _ in 0..frames {
            self.frame(None);
        }
    }
    /// A finger from the right edge (or one that lands on the body, `lands` from it), in and out by chance, and let go.
    fn pull(&mut self, lands: Option<i32>) {
        let y = self.between(200, 1500);
        let (mut x, mut at) = (W as i32 - lands.unwrap_or(8), y);
        self.frame(Some((x, at, true)));
        let (legs, mut n) = (1 + self.of(3), 0);
        for leg in 0..legs {
            let (to, speed) = (if leg == 0 { self.between(60, 640) } else { self.between(30, 700) }, self.between(6, 70));
            while (x - to).abs() > speed && n < 70 {
                x += (to - x).signum() * speed;
                at += self.between(-4, 5);
                n += 1;
                self.frame(Some((x, at, true)));
            }
            let still = self.between(0, 6);
            self.wait(still);
        }
        self.frame(Some((x, at, false)));
    }
    /// She is held by a finger from the bottom edge, and let go: the runtime's part in it (runtime/open/device.rs `lip_contact`).
    fn from_below(&mut self) {
        let (mut way, step, mut home) = (0.0f32, self.between(10, 90) as f32 / 1000.0, false);
        let frames = self.between(3, 22);
        if !self.lip(protocol::LIP_HOLD, 0.0, false, true) {
            // (the black is on its way over the glass still: nothing to hold, the runtime goes Home at once)
            assert!(self.d.liquid().1.covers());
            self.hers = false;
            self.show();
            return self.sync();
        }
        for _ in 0..frames {
            way = (way - step).max(-0.95);
            if 1.0 + way < 0.88 && !home {
                assert!(self.lip(protocol::LIP_HOLD, 0.872 - 1.0, false, true));
                while !self.d.comp.back().ready {
                    self.refresh();
                }
                (self.hers, home) = (false, true);
                self.show();
                self.hers = true;
            }
            assert!(self.lip(protocol::LIP_HOLD, way, false, false));
            self.refresh();
            self.sync();
        }
        let v = -(self.between(0, 60) as f32) / 10.0;
        self.lip(protocol::LIP_CLOSE, v, home, true);
        self.hers = false;
        self.show();
        self.sync();
    }
}
/// On the Moto G Play the liquid is printed on a transparent plane of two buffers, and only what the buffer it goes to does not have yet. Whatever
/// a hand does (in, out, let go short, caught again, all the way, sent back, from below), with the top edge over the band, and with a refresh
/// missed in between: after every refresh both buffers hold what they would hold had every print been whole, and the glass shows the application
/// with the liquid over it and nothing else. No plane is switched for it, nothing is copied from one buffer to the other, and a picture costs a
/// part of the glass. (Copied, with the liquid or without: that is device memory, and the band's rows alone took 14 ms after every frame of a page
/// that scrolled under them.)
#[cfg(band_over_app)]
#[test]
fn both_buffers_hold_what_a_whole_print_gives() {
    let run = |seed: u64, whole: bool| {
        let mut p = Play::new(seed, whole);
        for _ in 0..5 {
            match (p.hers, p.of(4)) {
                (true, 0..=1) => p.from_below(),
                (true, _) => {
                    // the power key: what is under her is shown before the word of it, or after
                    p.hers = false;
                    if p.of(2) == 0 { p.show() } else { p.sync() }
                }
                (false, _) => p.pull(None),
            }
            let n = p.between(1, 14);
            p.wait(n);
            // caught again
            if !p.hers && p.d.liquid().1.body() && p.of(2) == 0 {
                let on = (p.d.liquid().1.tip() * 2.0 * 0.6) as i32;
                let lands = (p.of(2) == 0).then_some(on.max(8));
                p.pull(lands);
            }
            let n = p.between(4, 60);
            p.wait(n);
        }
        if p.hers {
            p.hers = false;
            p.show();
        }
        p.wait(80);
        assert!(!p.d.liquid().1.body(), "seed {seed}: it is over");
        p
    };
    let one = |seed: u64| {
        let (strips, whole) = (run(seed, false), run(seed, true));
        assert_eq!(strips.seen.len(), whole.seen.len());
        for (n, (a, b)) in strips.seen.iter().zip(&whole.seen).enumerate() {
            for (k, what) in ["the buffer that is shown", "the other buffer"].iter().enumerate() {
                if let Some(at) = a[k].iter().zip(&b[k]).position(|(a, b)| a != b) {
                    panic!("seed {seed}, refresh {n}: rows {} on of {what} are not as in a whole print", at * 32);
                }
            }
        }
        assert_eq!(strips.b.plane_switches, 1, "seed {seed}: the plane of the application stays on");
        assert_eq!(strips.copied, 0, "seed {seed}: nothing is copied back");
        strips.written
    };
    // (each on a thread of its own: what is printed is kept for each. PLAYS=400 for more of them than a test has time for)
    let plays: u64 = std::env::var("PLAYS").ok().and_then(|n| n.parse().ok()).unwrap_or(8);
    let mut written = Vec::new();
    for from in (1..=plays).step_by(8) {
        let some: Vec<Vec<u64>> = std::thread::scope(|s| (from..(from + 8).min(plays + 1)).map(|seed| s.spawn(move || one(seed))).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect());
        written.extend(some.concat());
    }
    written.sort();
    let (n, sum) = (written.len(), written.iter().sum::<u64>());
    eprintln!("{n} pictures of it: {} pixels each in the mean, half of them under {}, {} over a third of the glass", sum / n as u64, written[n / 2], written.iter().filter(|w| **w > PIXELS as u64 / 3).count());
    assert!(n > 600, "{n}");
}

/// A page under the line of the time, drawn as the phone's pages are (`soft`: it goes out of sight under that line, faceplate/edges.rs; else as an application has it that knows nothing of that), a pixel further with every
/// picture, and what the panel shows of the line at each of its refreshes.
#[cfg(band_over_app)]
struct Under {
    d: server::Display,
    b: ZcAlphaBoard,
    status: u32,
    /// What the top edge says of the band.
    band: u16,
    /// The print over an empty page: which of its pixels are the ink alone, and what lies over the page at all.
    solid: Vec<usize>,
    alpha: Vec<u32>,
}
#[cfg(band_over_app)]
impl Under {
    const ROWS: usize = (trusted::BAND_H * W) as usize;
    fn new(ground: u32) -> Self {
        let mut u = Under { d: server::Display::new(), b: ZcAlphaBoard::new(), status: 1 << 31 | 600 | 1 << 16 | 1 << 17 | 91 << 18 | 5 << 25, band: 3, solid: Vec::new(), alpha: Vec::new() };
        u.sync();
        for _ in 0..40 {
            u.picture(&|_, _| ground, 0);
        }
        let ink = if ui::luma(ground) > 128 { 0xff0f_0f0f } else { ui::LIGHT_INK };
        let over = u.over().to_vec();
        u.solid = (0..Self::ROWS).filter(|i| over[*i] == ink && Self::prints(*i)).collect();
        u.alpha = over.iter().map(|p| p >> 24).collect();
        assert!(u.solid.len() > 900, "{}", u.solid.len());
        u
    }
    fn prints(i: usize) -> bool {
        let x = i as u32 % W;
        x < 200 || x > W - 260
    }
    fn over(&self) -> &[u32] {
        &self.b.fb[self.b.fb_front & 1][..Self::ROWS]
    }
    fn sync(&mut self) {
        let mut m = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
        m.put_text(b"Home");
        m.data[24..28].copy_from_slice(&self.status.to_le_bytes());
        m.tail[7] = 2;
        self.d.call(&mut self.b, server::OPEN, m);
    }
    /// The page as `at` says, handed over; `late`: so many refreshes before the panel has it.
    fn picture(&mut self, at: &dyn Fn(u32, u32) -> u32, late: u32) {
        self.picture_then(at, late, &mut |_| ());
    }
    /// And `look` at the glass after every refresh.
    fn picture_then(&mut self, at: &dyn Fn(u32, u32) -> u32, late: u32, look: &mut dyn FnMut(&ZcAlphaBoard)) {
        let back = self.d.comp.back();
        if back.ready {
            for y in 0..200 {
                for x in 0..W {
                    self.b.open[back.buf][(y * W + x) as usize] = at(x, y);
                }
            }
            let mut m = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
            m.arg = W | 200 << 16;
            (m.data[0], m.data[3]) = (back.buf as u8, 2);
            [m.data[2], m.data[4]] = self.band.to_le_bytes();
            self.d.call(&mut self.b, server::OPEN, m);
        }
        for _ in 0..=late {
            self.b.now += 16_700_000;
            self.b.clock = self.b.clock.wrapping_add(16_700);
            self.b.latch(&mut self.d);
            look(&self.b);
            self.d.tick(&mut self.b);
        }
    }
    /// The one colour the whole print has now. Panics where it has two.
    fn ink(&self, says: &str) -> u32 {
        let over = self.over();
        let ink = over[self.solid[0]];
        for i in &self.solid {
            assert_eq!(over[*i], ink, "{says}: the print is of two colours, at ({}, {})", *i as u32 % W, *i as u32 / W);
        }
        ink
    }
    fn picture_of(&self, dir: &str, name: &str) {
        let mut out = format!("P6 {W} 100 255\n").into_bytes();
        out.extend((0..100 * W).flat_map(|i| {
            let c = self.b.shown_pixel(i % W, i / W);
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        }));
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    }
}
/// How much of a page's ground lies over row `y` (0 to 1), as faceplate/edges.rs has it where only the time stands: nine tenths at the glass, nothing from 58 points on.
#[cfg(band_over_app)]
fn veil(y: u32) -> f32 {
    const BACK: [(f32, f32); 12] = [(0.0, 0.0), (0.195, 0.06), (0.336, 0.154), (0.407, 0.225), (0.478, 0.317), (0.549, 0.42), (0.619, 0.545), (0.69, 0.675), (0.761, 0.80), (0.832, 0.895), (0.903, 0.967), (1.0, 1.0)];
    let t = ((y as f32 + 0.5) / 116.0).clamp(0.0, 1.0);
    let k = BACK.partition_point(|p| p.0 <= t).clamp(1, 11);
    let (a, b) = (BACK[k - 1], BACK[k]);
    0.9 * (1.0 - a.1 - (b.1 - a.1) * (t - a.0) / (b.0 - a.0))
}
/// Two phones as pictures, side by side, their frames, a black control center with white keys in one of them, and words in the other: the page the owner had under the time.
#[cfg(band_over_app)]
fn two_phones(x: u32, y: i32, (paper, ink): (u32, u32)) -> u32 {
    if !(0..620).contains(&y) {
        return paper;
    }
    let side = |x0: u32| (x0..x0 + 324).contains(&x).then(|| x - x0);
    let (first, second) = (side(28), side(368));
    match first.or(second) {
        Some(x) if x < 8 || x >= 316 || y < 8 => ink,
        Some(x) if second.is_some() && (40..284).contains(&x) && y < 260 => if (60..92).contains(&y) && x % 60 < 34 { paper } else { ink },
        Some(x) if first.is_some() && y % 26 < 12 && x % 9 < 4 => ink,
        _ => paper,
    }
}

/// (28 December, the owner, of battery and Wi-Fi cut into a black and a white half: "when scrolling on some apps we get this light flashing weird line at the top breaking the energy button and wifi") Whatever passes under the time, a pixel
/// at a time, up and down, on a white page and on a dark one, some pictures late: on a page that goes out of sight up there the print does not change at all, and Display lays nothing on the page. On one that does not, all of
/// the print is of one colour in every picture, turns over once with what comes under it and once when that is gone, and never from one picture to the next.
#[cfg(band_over_app)]
#[test]
fn the_time_and_the_signs_are_of_one_colour_whatever_passes_under_them() {
    let film = std::env::var("STRIP_FILM").ok();
    for (name, paper, black) in [("white", 0xffff_ffffu32, 0xff00_0000u32), ("dark", 0xff00_0000, 0xffff_ffff)] {
        let mut u = Under::new(paper);
        let first = u.ink("at rest");
        for n in 0..260i32 {
            // (a pixel at a time, and back by four)
            let top = 130 - if n < 200 { n } else { 200 - 4 * (n - 200) };
            let to = (paper & 255) as f32;
            let sink = |x: u32, y: u32| {
                let c = (two_phones(x, y as i32 - top, (paper, black)) & 255) as f32;
                0xff00_0000 | (c + (to - c) * veil(y) + 0.5) as u32 * 0x01_0101
            };
            u.picture(&sink, (n % 7 == 3) as u32);
            assert_eq!(u.ink(&format!("{name}, {n}")), first, "{name}, {n}: the print stays as it is");
            assert!(u.over().iter().zip(&u.alpha).all(|(p, a)| p >> 24 == *a), "{name}, {n}: something is laid on the page");
            if let Some(dir) = film.as_ref().filter(|_| n % 6 == 0) {
                u.picture_of(dir, &format!("{name}-{n:03}"));
            }
        }
        // an application without that: a black thing 400 high goes under all of it, up and out
        let mut inks = vec![first];
        for n in 0..560i32 {
            u.picture(&|_, y| if (130 - n..530 - n).contains(&(y as i32)) { black } else { paper }, 0);
            inks.push(u.ink(&format!("{name}, bare, {n}")));
        }
        let light: Vec<i32> = inks.iter().map(|c| ui::luma(*c) as i32).collect();
        let turns: Vec<usize> = (1..light.len()).filter(|n| light[*n] != light[n - 1]).collect();
        assert!(light.windows(2).all(|w| (w[1] - w[0]).abs() < 60), "{name}: at once: {light:?}");
        let begins = turns.iter().enumerate().filter(|(k, n)| *k == 0 || **n > turns[k - 1] + 2).count();
        assert_eq!((begins, inks.last()), (2, Some(&first)), "{name}: it turns over once there and once back: {turns:?}");
        // and one side of it alone: the print is of one colour there as well
        for n in 0..30 {
            u.picture(&|x, _| if x > 360 { black } else { paper }, 0);
            u.ink(&format!("{name}, half, {n}"));
        }
    }
}

/// The black round the camera is Display's while the top edge rests, and the edge's own, in the application's plane, while it says something. The two planes of the phone have each a flip of their own, and one of them is
/// now and then a picture later than the other. Whichever that is, and whatever the edge does (a word comes and goes, a card, the control center) while a window flies under it: the black is there in every single picture.
/// (28 December, the owner: "why is always some weird bug appearing to the top liquid when opening apps or closing, it glitches at the top".)
#[cfg(band_over_app)]
#[test]
fn the_black_round_the_camera_is_there_in_every_picture_whichever_plane_is_late() {
    let black = |x: u32, y: u32, wide: u32, deep: u32| y < deep && x.abs_diff(W / 2) < wide;
    for (paper, app) in [(0xffff_ffffu32, 0xff00_00ffu32), (0xffff_ffff, 0xfff0_f0f0), (0xffd0_d0d0, 0xffff_ffff)] {
        for late in [[0, 0], [1, 0], [0, 1], [2, 0], [0, 2]] {
            // (what the edge says of the band: a word, a wide one, all of it gone little by little)
            for kind in [1u16, 4, 8 | 2 | 6 << 4 | 15 << 8 | 15 << 12] {
                let mut u = Under::new(paper);
                for n in 0..40u32 {
                    let says = (8..24).contains(&n);
                    // a window that opens, from its tile to all of the glass, and closes again
                    let grown = if n < 20 { n * 40 } else { (40 - n) * 40 };
                    let page = move |x: u32, y: u32| {
                        if says && black(x, y, 180, 90) { 0xff00_0000 } else if x.abs_diff(W / 2) < grown && y + grown > 780 { app } else { paper }
                    };
                    let band = if says { kind } else { 3 };
                    if u.band != band {
                        u.b.misses = late;
                    }
                    u.band = band;
                    u.picture_then(&page, 0, &mut |b| {
                        for y in (0..56).step_by(3) {
                            for x in (W / 2 - 26..W / 2 + 26).step_by(3) {
                                let c = b.shown_pixel(x, y);
                                assert!(ui::luma(c) < 40, "late {late:?}, kind {kind:#x}, picture {n}: {c:x} at ({x}, {y})");
                            }
                        }
                    });
                }
            }
        }
    }
}

/// Her page is left while "Listening" is to stand at the camera again, wide enough that Wi-Fi has no room beside it: the runtime says so with the first picture of what lies under her. The glass keeps hers until she has sunk into the
/// black: as long as that is what one sees, the signs are those that belong to it, and Wi-Fi does not go before its time.
#[cfg(band_over_app)]
#[test]
fn the_signs_belong_to_the_picture_that_is_seen() {
    let mut held = 0;
    for seed in [1, 5, 7, 11, 13, 17] {
        let mut p = Play::new(seed, false);
        p.says = Some(3);
        for (n, x) in (0..9).map(|n| (n, 712 - n * 64)) {
            p.frame(Some((x, 900 - n, true)));
        }
        p.frame(Some((140, 890, false)));
        p.wait(90);
        assert!(p.hers && !p.d.comp.held(), "{seed}: she is there");
        let of = |p: &Play, light: bool| {
            let over = &p.b.fb[p.b.fb_front & 1];
            (30..58).flat_map(|y| (566..598).map(move |x| (y * W + x) as usize)).filter(|i| over[*i] >> 24 > 200 && if light { ui::luma(over[*i]) > 200 } else { ui::luma(over[*i]) < 60 }).count()
        };
        let wifi = |p: &Play| of(p, true);
        let there = wifi(&p);
        assert!(there > 60, "{seed}: Wi-Fi in white on her black: {there}");
        // the power key
        (p.hers, p.says) = (false, Some(4));
        p.band = 4;
        p.show();
        for n in 0..40 {
            if p.d.comp.held() {
                held += 1;
                assert!(wifi(&p) * 10 >= there * 9, "{seed}, {n}: Wi-Fi went while her page is still what one sees: {} of {there}", wifi(&p));
            }
            p.wait(1);
        }
        assert_eq!(of(&p, false), 0, "{seed}: and then, on the light page, it has");
    }
    assert!(held > 12, "{held}: the glass was held");
}

/// A window flies past under the time and the signs, words in it: nothing is laid over it, they stay of one colour, and the plane they are in lies still.
#[cfg(band_over_app)]
#[test]
fn nothing_is_laid_over_a_page_and_the_signs_plane_lies_still_as_it_scrolls() {
    let mut u = Under::new(0xffff_ffff);
    let written = u.b.written;
    for n in 0..60u32 {
        // a page with lines of words, on its way up under the line of the time
        let page = move |x: u32, y: u32| if (y + n * 9) % 40 < 20 && x % 12 < 5 && (40..680).contains(&x) { 0xff10_1010 } else { 0xffff_ffff };
        u.b.misses = [n % 3 % 2, 0];
        u.picture(&page, 0);
        u.ink(&format!("{n}"));
        assert!(u.over().iter().zip(&u.alpha).all(|(p, a)| p >> 24 == *a), "{n}: something is laid on the window");
    }
    assert_eq!(u.b.written, written, "nothing of the print was another one, so none of it was written again");
}

/// A black page comes where a white one was, from one picture to the next (an application opens over Home or closes, her page comes and goes), whichever of the two planes is late, and also where Display had just printed something of its
/// own: in no picture on the glass are the clock and the signs black on black or white on white, and they are never of two colours. (They went over little by little: for six pictures they were not to be seen, with every way Home from a
/// dark page. And changed at once, but each plane by itself, for the one by which the planes were apart.)
#[cfg(band_over_app)]
#[test]
fn the_signs_are_read_in_every_picture_as_a_dark_page_comes_and_goes() {
    for late in [[0, 0], [1, 0], [0, 1], [2, 0], [0, 2]] {
        for own in [false, true] {
            let mut u = Under::new(0xffff_ffff);
            let solid = u.solid.clone();
            for closes in [false, true] {
                for n in 0..12u32 {
                    if n == 3 {
                        u.b.misses = late;
                        if own {
                            // (a minute goes by: Display's plane waits for its refresh as the page comes)
                            u.status += 1 << 18;
                            u.sync();
                        }
                    }
                    let black = (n >= 3) != closes;
                    u.picture_then(&move |_, _| if black { 0xff00_0000 } else { 0xffff_ffff }, 0, &mut |b| {
                        let read = solid.iter().filter(|i| ui::luma(b.shown_pixel(**i as u32 % W, **i as u32 / W)).abs_diff(ui::luma(b.shown_pixel(8, 44))) > 150).count();
                        assert!(read * 10 > solid.len() * 9, "late {late:?}, own {own}, closes {closes}, {n}: {read} of {} are to be seen", solid.len());
                    });
                }
            }
        }
    }
}

/// The bolt reaches over and under the charge's body, where nothing else is printed: on the phone's own path (a transparent plane of two buffers over the page) all of it is there from the picture the cable goes in, in both
/// buffers, on white and on black, also while all of the line goes and comes for the control center; and with the cable out nothing of it is left over or under the body.
#[cfg(band_over_app)]
#[test]
fn the_bolt_is_whole_over_and_under_the_charge_and_goes_again() {
    for ground in [0xffff_ffffu32, 0xff00_0000] {
        let mut u = Under::new(ground);
        let out = u.status;
        let page = move |_: u32, _: u32| ground;
        let middle = ui::LINE_ROWS.0 + 20;
        let (over, under) = ((middle - 16) * W..(middle - 13) * W, (middle + 13) * W..(middle + 16) * W);
        let strips = |u: &Under| over.clone().chain(under.clone()).filter(|i| (ui::CHARGE_AT..ui::CHARGE_AT + ui::CHARGE.0).contains(&(i % W))).map(|i| u.b.fb[u.b.fb_front & 1][i as usize]).collect::<Vec<_>>();
        // (the plane lies still as long as nothing of the line is another: with a minute gone by it is printed into the other buffer)
        let minute = |u: &mut Under| {
            u.status ^= 1;
            u.sync();
            (0..2).for_each(|_| u.picture(&page, 0));
        };
        let solid = |s: &[u32]| s.iter().filter(|p| **p >> 24 == 255).count();
        assert!(strips(&u).iter().all(|p| *p == 0), "nothing is there without the cable");
        for round in 0..2 {
            u.status = out | ui::ST_CHARGING;
            u.sync();
            (0..4).for_each(|_| u.picture(&page, 0));
            let there = strips(&u);
            assert!(solid(&there) >= 12, "{ground:#x}, {round}: {} px of it", solid(&there));
            for n in 0..2 {
                minute(&mut u);
                assert_eq!(strips(&u), there, "{ground:#x}, {round}: the other buffer, {n}");
            }
            // (each of its six rows out there has some of it)
            assert!(there.chunks(ui::CHARGE.0 as usize).all(|row| row.iter().any(|p| p >> 24 > 100)), "{ground:#x}: a row of it is cut off");
            // the control center comes, and goes
            for gone in (0..=15u16).chain((0..15).rev()) {
                u.band = 8 | 2 | gone << 4 | 15 << 8 | 15 << 12;
                u.picture(&page, 0);
                u.picture(&page, 0);
                let front = strips(&u);
                let much = |s: &[u32]| s.iter().map(|p| p >> 24).sum::<u32>() as f32;
                assert!((much(&front) / much(&there) - (15 - gone) as f32 / 15.0).abs() < 0.03, "{ground:#x}: {gone} of 15 gone, {} of {} there", much(&front), much(&there));
            }
            u.band = 3;
            u.status = out;
            u.sync();
            (0..4).for_each(|_| u.picture(&page, 0));
            for n in 0..3 {
                assert!(strips(&u).iter().all(|p| *p == 0), "{ground:#x}, {round}, {n}: something of it is left");
                minute(&mut u);
            }
        }
    }
}

/// As Violet comes in past the black round the camera the two flow into each other: the page has no horn between them, no notch under the camera, and
/// is nowhere thinner than a round piece of it. Only black comes to what they are by themselves, and only near both.
#[cfg(band_over_app)]
#[test]
fn the_liquid_and_the_black_round_the_camera_are_one() {
    const ROWS: usize = 120;
    let w = W as usize;
    let mut b = ZcAlphaBoard::new();
    let mut print = |d: &ui::Droplet, melted: bool| -> Vec<u8> {
        let (o, mut out, mut row) = (d.outline(), vec![0u8; ROWS * w], vec![0u32; w]);
        for y in 0..ROWS as u32 {
            row.fill(0);
            let mut pen = ui::Pen { hw: &mut b, clip: Rect::new(0, y, W, y + 1), row: Some((y, &mut row[..])) };
            ui::rest_drop(&mut pen, y);
            ui::paint_droplet(&mut pen, d, &o, None, false, true);
            if melted {
                ui::melt(&mut pen, d, &o, y);
            }
            out[y as usize * w..][..w].iter_mut().zip(&row).for_each(|(o, p)| *o = (p >> 24) as u8);
        }
        out
    };
    // the pixels of the page near the camera that no disc of it, 9 across, reaches (over the glass's edge it goes on)
    let thin = |black: &[u8]| -> usize {
        let page = |x: i32, y: i32| y < 0 || black[y as usize * w + x as usize] < 128;
        let disc = |x: i32, y: i32| (-4..=4).all(|v: i32| (-4..=4).all(|u: i32| u * u + v * v > 18 || page(x + u, y + v)));
        let whole: Vec<bool> = (-6..ROWS as i32 - 4).flat_map(|y| (230..530).map(move |x| (x, y))).map(|(x, y)| disc(x, y)).collect();
        let at = |x: i32, y: i32| (230..530).contains(&x) && (-6..ROWS as i32 - 4).contains(&y) && whole[(y + 6) as usize * 300 + (x - 230) as usize];
        (0..96).flat_map(|y| (250..510).map(move |x| (x, y))).filter(|&(x, y)| page(x, y) && !(-5..=5).any(|v: i32| (-5..=5).any(|u: i32| u * u + v * v <= 27 && at(x + u, y + v)))).count()
    };
    let (mut horns, mut met) = (0, 0);
    for p in (440..=700).step_by(4) {
        let mut d = ui::Droplet::new();
        let _ = d.track(p as f32 / 1000.0 - 1.0, true);
        let (plain, one) = (print(&d, false), print(&d, true));
        assert!(plain.iter().zip(&one).all(|(a, b)| b >= a), "at {p}: only black comes to it");
        assert!((0..w * ROWS).all(|i| plain[i] == one[i] || i / w < ui::MELTS as usize && (268..448).contains(&(i % w))), "at {p}: only near the camera");
        let (was, is) = (thin(&plain), thin(&one));
        horns = horns.max(was);
        met += usize::from(plain != one);
        assert_eq!(is, 0, "at {p}: so many pixels of the page stand in a point ({was} without it)");
    }
    assert!(horns > 40 && met > 25, "{horns} {met}");
}

#[cfg(band_over_app)]
#[test]
fn fogona_alpha_blended_dma0_full_vig0_and_decoupled_flips() {

    // When the tab grows, sync prepares the newly visible rows before
    // painting. Commit syncs again. It must preserve the fresh paint, but
    // a later shrink and regrowth must not resurrect the old tab.
    {
        let mut b = ZcAlphaBoard::new();
        b.zc_target = Some((SCREEN, 0));
        let mark = (640 * W + 710) as usize;
        for (height, paint) in [(720, true), (840, false), (128, false), (720, false)] {
            b.set_overlay_height(height);
            b.scanout_sync_back();
            if height == 720 {
                assert_eq!(b.scanout()[mark], 0, "newly exposed rows must start transparent");
            }
            if paint {
                b.scanout()[mark] = 0xff00_0000;
            }
            b.scanout_wrote(Rect::new(0, 0, W, height));
            b.scanout_commit();
            let (front, _) = b.fb_pending.take().unwrap();
            b.fb_front = front;
            b.fb_back = 1 - front;
            b.zc_pending = None;
            if height > 640 {
                let expected = if paint || height == 840 { 0xff00_0000 } else { 0 };
                assert_eq!(b.fb[front][mark], expected, "overlay height {height}");
            }
        }
    }

    // A partial fade still occupies DMA0 when the runtime submits Home.
    // At no latch may Home shine through the body, even after a delayed IRQ.
    if cfg!(band_over_app) {
        let mut b = ZcAlphaBoard::new();
        let mut d = server::Display::new();
        let mut sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
        sync.put_text(b"AGENT");
        d.call(&mut b, server::OPEN, sync);
        b.fill_open_gpu(0, SCREEN, 0xff00_0000);
        b.fill_open_gpu(1, SCREEN, 0xffee_eeec);
        let mut show = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
        show.arg = (H << 16) | W;
        assert_eq!(d.call(&mut b, server::OPEN, show).op, protocol::OK);
        b.vsync(&mut d);
        let mut lip = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_LIP, protocol::LIP_HOLD);
        lip.data[1] = 1;
        lip.arg = (-0.06f32).to_bits();
        assert_eq!(d.call(&mut b, server::OPEN, lip).op, protocol::OK);
        assert!(b.fb_pending.is_some());
        lip.arg = (-0.128f32).to_bits();
        d.call(&mut b, server::OPEN, lip);
        show.data[0] = 1;
        assert_eq!(d.call(&mut b, server::OPEN, show).op, protocol::OK);
        assert!(b.zc_pending.is_none(), "Home cannot latch with the preceding translucent mask");
        b.now += 45_000_000;
        b.clock += 45_000;
        d.tick(&mut b);
        assert!(!d.comp.back().ready, "the unsubmitted surface is still in use");
        // (drawn up so far that the round body no longer reaches the far side)
        lip.arg = (-0.5f32).to_bits();
        d.call(&mut b, server::OPEN, lip);
        assert!(b.vsync(&mut d));
        assert_eq!(b.shown_pixel(650, 640), 0xff00_0000);
        assert!(b.fb_pending.is_some() && b.zc_pending.is_some());
        assert!(b.vsync(&mut d));
        assert_eq!(b.shown_pixel(650, 640), 0xff00_0000);
        assert_eq!(b.shown_pixel(20, 640), 0xffee_eeec);
        assert!(d.comp.back().ready);

        // A header update between touch samples must not read the entire
        // previous mask back from scanout and stall the next move.
        b.copied_pixels = 0;
        b.now += 20_000_000;
        b.clock += 20_000;
        sync.data[24..28].copy_from_slice(&0x8000_0134u32.to_le_bytes());
        assert_eq!(d.call(&mut b, server::OPEN, sync).op, protocol::OK);
        assert!(b.vsync(&mut d));
        assert_eq!(b.copied_pixels, 0);
        assert_eq!(b.shown_pixel(650, 640), 0xff00_0000);

        // Conversely, the mask cannot run ahead while VIG0 is retiring.
        b.zc_pending = Some((0xff, b.clock));
        show.data[0] = 0;
        assert_eq!(d.call(&mut b, server::OPEN, show).op, protocol::OK);
        assert!(b.fb_pending.is_none());
        assert!(b.vsync(&mut d));
        assert!(b.fb_pending.is_some() && b.zc_pending.is_some());
        assert!(b.vsync(&mut d));
        assert!(d.comp.back().ready);
    }

    // Voice over a full-screen game, the liquid at rest: an update of the header
    // copies none of its rows from the other buffer and leaves both right.
    if cfg!(band_over_app) {
        let mut b = ZcAlphaBoard::new();
        let mut d = server::Display::new();
        let (mut copied, mut updates) = (0, 0);
        for n in 0..240usize {
            let mut sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
            sync.put_text(b"Game");
            if n >= 8 {
                sync.tail[4] = 1;
                sync.tail[5] = (n * 37 % 200) as u8;
                sync.tail[6] = (n * 53 % 200) as u8;
            }
            assert_eq!(d.call(&mut b, server::OPEN, sync).op, protocol::OK);
            b.fill_open_gpu(n & 1, SCREEN, 0xff22_4488);
            let mut show = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
            show.arg = (H << 16) | W;
            show.data[0] = (n & 1) as u8;
            show.data[1] = 1;
            b.gpu_busy = true;
            let before = b.copied_pixels;
            assert_eq!(d.call(&mut b, server::OPEN, show).op, protocol::OK);
            updates += (n >= 180 && b.fb_pending.is_some()) as u32;
            b.vsync(&mut d);
            // (the liquid has come to rest by then)
            if n >= 180 { copied += b.copied_pixels - before }
            b.gpu_busy = false;
            b.now += 16_700_000;
            b.clock += 16_700;
        }
        while b.fb_pending.is_some() { b.vsync(&mut d); }
        assert!(updates >= 20, "the voice header moved {updates} times");
        // (only the liquid's own patch, which the voice moves; the header's rows
        // alone are 92,160 pixels)
        assert!(copied < updates as u64 * 12_000, "copied {copied} for {updates} updates");
        b.scanout_sync_back();
        let rows = (b.zc_dma_hw_h * W) as usize;
        assert!(b.fb[0][..rows] == b.fb[1][..rows], "the two buffers differ");
    }

    // A full-screen game: its next draw is on the GPU by the VSync, so the
    // sync of the other print buffer waits there instead of being the CPU's.
    // Whatever prints next still has every row right.
    for busy in [false, true] {
        let mut b = ZcAlphaBoard::new();
        let mut d = server::Display::new();
        let mut sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
        sync.put_text(b"Game");
        assert_eq!(d.call(&mut b, server::OPEN, sync).op, protocol::OK);
        let mut at_vsync = 0;
        for n in 0..8usize {
            // The top changes its brightness, so the header's ink is printed.
            let px = if n / 2 % 2 == 0 { 0xff22_4488 } else { 0xffee_eeec };
            b.fill_open_gpu(n & 1, SCREEN, px);
            let mut show = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
            show.arg = (H << 16) | W;
            show.data[0] = (n & 1) as u8;
            show.data[1] = 1;
            assert_eq!(d.call(&mut b, server::OPEN, show).op, protocol::OK);
            b.gpu_busy = busy;
            let before = b.copied_pixels;
            b.vsync(&mut d);
            at_vsync += b.copied_pixels - before;
            b.gpu_busy = false;
            assert_eq!(b.shown_pixel(360, 800), px, "busy {busy} frame {n}");
            // Whole after a sync, whichever buffer comes next.
            if b.fb_pending.is_none() {
                b.scanout_sync_back();
                let rows = (trusted::BAND_H * W) as usize;
                assert!(b.fb[0][..rows] == b.fb[1][..rows], "busy {busy} frame {n}: a stale header row");
            }
            b.now += 17_700_000;
            b.clock += 17_700;
        }
        // (without a game nothing has to be copied either, where the whole plane is replaced: display.rs `scanout_replaced_overlay`)
        assert!(at_vsync == 0 || !busy, "copied at the VSync: {at_vsync}");
    }

    let mut b = ZcAlphaBoard::new();
    let mut d = server::Display::new();
    let open = server::OPEN;
    let status0 = 0x8000_0000u32 | (1 << 16) | (1 << 17) | (80 << 18) | (10 * 60);
    let mut sync = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync.put_text(b"Scroll");
    sync.data[24..28].copy_from_slice(&status0.to_le_bytes());
    assert_eq!(d.call(&mut b, open, sync).op, protocol::OK);

    // 1. First GPU-DMA frame (`buf 0`, bright top color `0xff22_4488`): enters full-screen `VIG0` (`0..1600`)
    //    + transparent ARGB8888 `DMA0` band, and `band_ink` invalidates ONLY the line's rows.
    b.fill_open_gpu(0, SCREEN, 0xff22_4488);
    let mut show0 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show0.arg = (H << 16) | W;
    show0.data[0] = 0;
    show0.data[1] = 1; // OPEN_GPU_DMA = true
    assert_eq!(d.call(&mut b, open, show0).op, protocol::OK);
    assert!(b.vsync(&mut d));
    assert!(b.zc_hw_active);
    assert_eq!(b.zc_vig0_rect, Some(SCREEN), "VIG0 scans 0..1600, not 72..1600");
    assert_eq!(b.zc_dma_hw_h, trusted::BAND_H, "DMA0 only scans status band rows 0..72");
    assert_eq!(b.open_rows_calls, 0);
    assert_eq!(b.blit_open_calls, 0);
    assert_eq!(b.ro_invalidations, vec![(0, ui::LINE_ROWS.0, ui::LINE_ROWS.1)], "only the rows the print stands on are invalidated");
    // Pixel under empty band area (`x=5, y=40` / `x=394, y=40`) has `alpha == 0` in `DMA0`, showing `VIG0` underneath!
    assert_eq!(b.fb[b.fb_front & 1][(40 * W + 394) as usize], 0x0000_0000);
    assert_eq!(b.shown_pixel(394, 40), 0xff22_4488, "app pixel visible through transparent DMA0 band");
    assert_eq!(b.shown_pixel(360, 800), 0xff22_4488);

    // 2. Decoupled flips: advance frame clock & dirty `DMA0` (`fb_pending = Some`, `zc_pending = None`),
    //    and verify `OpenRT` STILL gets `back_ready = 1` and arms `VIG0` (`buf 1`) concurrently!
    b.ro_invalidations.clear();
    b.now += 20_000_000;
    b.clock += 20;
    let mut sync_clk = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync_clk.put_text(b"Scroll");
    sync_clk.data[24..28].copy_from_slice(&(status0 + 1).to_le_bytes());
    assert_eq!(d.call(&mut b, open, sync_clk).op, protocol::OK);
    assert!(b.fb_pending.is_some() && b.zc_pending.is_none(), "DMA0 band update pending");

    let back_during_dma = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_BACK, 0));
    assert_eq!(back_during_dma.data[1], 1, "DMA0 band flip must NOT block OpenRT back_ready");
    b.fill_open_gpu(1, SCREEN, 0xff33_4466);
    let mut show1 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show1.arg = (H << 16) | W;
    show1.data[0] = 1;
    show1.data[1] = 1;
    assert_eq!(d.call(&mut b, open, show1).op, protocol::OK);
    assert!(b.fb_pending.is_some() && b.zc_pending.is_some(), "VIG0 & DMA0 both armed for next VSync independently");
    assert!(b.vsync(&mut d));
    assert_eq!(b.shown_pixel(394, 40), 0xff33_4466, "new app pixels visible behind alpha band immediately after VSync");
    assert_eq!(b.shown_pixel(360, 800), 0xff33_4466);
    assert_eq!(b.blit_open_calls, 0);
    assert!(b.fb_pending.is_none(), "the print is no other on it, so its plane lies still");

    // A page on which the print has the other ink goes on the glass with that: as DMA0 is in flight it waits for the refresh.
    b.now += 20_000_000;
    b.clock += 20;
    sync_clk.data[24..28].copy_from_slice(&status0.to_le_bytes());
    assert_eq!(d.call(&mut b, open, sync_clk).op, protocol::OK);
    assert!(b.fb_pending.is_some());
    b.fill_open_gpu(0, SCREEN, 0xffcc_eedd);
    show1.data[0] = 0;
    assert_eq!(d.call(&mut b, open, show1).op, protocol::OK);
    assert!(b.zc_pending.is_none(), "it waits");
    assert!(b.vsync(&mut d));
    assert_eq!(b.shown_pixel(394, 40), 0xff33_4466);
    assert!(b.zc_pending.is_some() && b.fb_pending.is_some() && b.together, "both in one go");
    assert!(b.vsync(&mut d));
    assert_eq!(b.shown_pixel(394, 40), 0xffcc_eedd);
    // 3. Conversely, when VIG0 is in flight, DMA0 can still update the clock.
    b.fill_open_gpu(1, SCREEN, 0xff11_3355);
    let mut show2 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show2.arg = (H << 16) | W;
    show2.data[0] = 1;
    show2.data[1] = 1;
    assert_eq!(d.call(&mut b, open, show2).op, protocol::OK);
    assert!(b.zc_pending.is_some() && b.fb_pending.is_some(), "changed top also updates ink");
    assert!(b.vsync(&mut d));
    // A below-header update still leaves DMA0 available to the clock.
    b.fill_open_gpu(0, SCREEN, 0xff11_3355);
    show2.value = trusted::BAND_H << 16;
    show2.data[0] = 0;
    assert_eq!(d.call(&mut b, open, show2).op, protocol::OK);
    assert!(b.zc_pending.is_some() && b.scanout_ready());
    b.now += 20_000_000;
    b.clock += 20;
    let mut sync2 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync2.put_text(b"Scroll");
    sync2.data[24..28].copy_from_slice(&(status0 + 2).to_le_bytes());
    assert_eq!(d.call(&mut b, open, sync2).op, protocol::OK);
    assert!(b.fb_pending.is_some() && b.zc_pending.is_some(), "DMA0 commits independently while VIG0 flip pending");
    assert!(b.vsync(&mut d));

    // 4. App -> Prompt (Covered) -> App clears stale opaque Prompt pixels before DMA0 re-enables!
    let mut prompt = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, 1);
    prompt.arg = 77;
    prompt.put_text(b"Camera");
    assert_eq!(d.call(&mut b, open, prompt).op, protocol::OK);
    assert!(!b.zc_hw_active);
    assert!(b.vsync(&mut d));
    assert_ne!(b.shown_pixel(360, trusted::PROMPT_Y + 40), 0xff11_3355);
    assert_eq!(b.shown_pixel(360, 8), ui::ACCENT, "classic prompt band has no software camera disk");
    // Dismiss prompt -> returns to full-screen VIG0 (0..1600) + fresh transparent DMA0 band (no Prompt/opaque leak!).
    let [bx, by, bw, bh] = trusted::prompt_rect(trusted::DENY);
    let (tx, ty) = ((bx + bw / 2) as i32, (by + bh / 2) as i32);
    b.now += 1_000_000_000;
    b.clock += 1000;
    b.next_tap = Some((tx, ty, true));
    d.tick(&mut b);
    let _ = b.vsync(&mut d);
    b.now += 50_000_000;
    b.clock += 50;
    b.next_tap = Some((tx, ty, false));
    d.tick(&mut b);
    let _ = b.vsync(&mut d);
    // The first retired frame already shows the regular header over a
    // restored copy of the app. Only then may the two alpha planes return.
    assert_ne!(b.shown_pixel(360, 8), ui::ACCENT);
    assert_eq!(b.shown_pixel(360, 800), 0xff11_3355);
    if b.fb_pending.is_some() || b.zc_pending.is_some() {
        assert!(b.vsync(&mut d));
    }
    assert!(b.zc_hw_active);
    assert_eq!(b.zc_vig0_rect, Some(SCREEN));
    assert_eq!(b.fb[b.fb_front & 1][(40 * W + 394) as usize], 0x0000_0000, "transparent background restored cleanly after Prompt");
    assert_eq!(b.shown_pixel(394, 40), 0xff11_3355);
    assert_eq!(b.shown_pixel(360, 8), 0xff11_3355, "underlying app pixel restored on alpha-over-app plane");
    assert_eq!(b.fb[b.fb_front & 1][(8 * W + 360) as usize], 0x0000_0000,
        "camera cutout center stays transparent on alpha-over-app DMA0");
    assert_eq!(b.shown_pixel(360, 800), 0xff11_3355);
    let answer = d.call(&mut b, open, sync2);
    assert_eq!(answer.arg & (protocol::EV_ANSWER | protocol::EV_ALLOW), protocol::EV_ANSWER);
    if b.fb_pending.is_some() || b.zc_pending.is_some() {
        assert!(b.vsync(&mut d));
    }

    // 5. Prompt arrives while a `VIG0` flip (`zc_pending`) is still in-flight: must NOT drop Prompt!
    let next = 1 - b.zc_vig0_buf;
    b.fill_open_gpu(next, SCREEN, 0xff11_3355);
    b.fill_open_gpu(next, Rect::new(0, trusted::BAND_H, W, H), 0xff55_6677);
    let mut show3 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, trusted::BAND_H << 16);
    show3.arg = (H << 16) | W;
    show3.data[0] = next as u8;
    show3.data[1] = 1;
    assert_eq!(d.call(&mut b, open, show3).op, protocol::OK);
    assert!(b.zc_pending.is_some() && b.fb_pending.is_none());
    let mut prompt2 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, 1);
    prompt2.arg = 88;
    prompt2.put_text(b"Mic");
    assert_eq!(d.call(&mut b, open, prompt2).op, protocol::OK);
    // A DMA0 back buffer is free, but the single-pipe trusted frame cannot
    // be shown until the VIG0 flip has retired. Even a long wait and a tap
    // at its future Allow position must not approve the unseen question.
    let [ax, ay, aw, ah] = trusted::prompt_rect(trusted::ALLOW);
    let (ax, ay) = ((ax + aw / 2) as i32, (ay + ah / 2) as i32);
    b.now += 2_000_000_000;
    b.clock += 2000;
    b.next_tap = Some((ax, ay, true));
    d.tick(&mut b);
    b.now += 50_000_000;
    b.clock += 50;
    b.next_tap = Some((ax, ay, false));
    d.tick(&mut b);
    b.next_tap = None;
    let waiting = d.call(&mut b, open, sync2);
    assert_eq!(waiting.arg & protocol::EV_ANSWER, 0, "unsubmitted question never arms");
    assert!(b.zc_pending.is_some() && b.fb_pending.is_none());
    // VSync 1 retires `VIG0` (`zc_pending`), then `d.tick` immediately commits the buffered Prompt frame.
    assert!(b.vsync(&mut d));
    assert!(!b.zc_hw_active);
    assert!(b.fb_pending.is_some(), "buffered Prompt frame must still commit after zc_pending clears");
    assert!(b.vsync(&mut d));
    assert_ne!(b.shown_pixel(360, trusted::PROMPT_Y + 40), 0xff55_6677, "Prompt frame was not dropped");
    assert_eq!(b.shown_pixel(360, 8), ui::ACCENT, "classic prompt band shows system accent after pending flip retires");
    // Dismiss `prompt2` so the UI returns to `Mode::App` before section #6.
    b.now += 1_000_000_000;
    b.clock += 1000;
    b.next_tap = Some((tx, ty, true));
    d.tick(&mut b);
    let _ = b.vsync(&mut d);
    b.now += 50_000_000;
    b.clock += 50;
    b.next_tap = Some((tx, ty, false));
    d.tick(&mut b);
    b.next_tap = None;
    let _ = b.vsync(&mut d);

    // 6. Lock -> PIN -> App(band 72) -> App(droplet 72->300) multi-flip regression:
    //    No opaque Lock/PIN pixels leak onto either buffer when DMA0 grows below BAND_H.
    let tap_key = |b: &mut ZcAlphaBoard, d: &mut server::Display, ch: usize| {
        let [x, y, w, h] = trusted::pad_rect(ch);
        b.now += 800_000_000;
        b.clock += 800;
        b.next_tap = Some(((x + w / 2) as i32, (y + h / 2) as i32, true));
        d.tick(b);
        let _ = b.vsync(d);
        b.now += 50_000_000;
        b.clock += 50;
        b.next_tap = Some(((x + w / 2) as i32, (y + h / 2) as i32, false));
        d.tick(b);
        b.next_tap = None;
        let _ = b.vsync(d);
    };
    let enter_pin = |b: &mut ZcAlphaBoard, d: &mut server::Display, code: &str| {
        for c in code.bytes() {
            tap_key(b, d, if c == b'0' { 10 } else { (c - b'1') as usize });
        }
        tap_key(b, d, 11);
        for _ in 0..20 {
            let r = d.call(b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED));
            let _ = b.vsync(d);
            if r.value & protocol::ST_CHECKING == 0 {
                break;
            }
        }
    };
    let mut pass = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PASSCODE, 1);
    pass.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
    assert_eq!(d.call(&mut b, open, pass).op, protocol::OK);
    let _ = b.vsync(&mut d);
    enter_pin(&mut b, &mut d, "1357");
    enter_pin(&mut b, &mut d, "1357");
    assert_ne!(d.state(&mut b) & protocol::ST_PIN_SET, 0);
    assert_eq!(d.call(&mut b, server::RUNTIME_BADGE, protocol::Message::new(protocol::EXECUTE, protocol::POWER, 1)).op, protocol::OK);
    let _ = b.vsync(&mut d);
    let sync_wake = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    assert_eq!(d.call(&mut b, open, sync_wake).op, protocol::OK);
    let _ = b.vsync(&mut d);
    assert!(!b.zc_hw_active && (d.state(&mut b) & protocol::ST_LOCKED) != 0);
    enter_pin(&mut b, &mut d, "0000");
    enter_pin(&mut b, &mut d, "1357");
    assert_eq!(d.state(&mut b) & protocol::ST_LOCKED, 0);
    b.fill_open_gpu(0, SCREEN, 0xff22_4488);
    let mut show4 = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show4.arg = (H << 16) | W;
    show4.data[0] = 0;
    show4.data[1] = 1;
    assert_eq!(d.call(&mut b, open, show4).op, protocol::OK);
    assert!(b.vsync(&mut d));
    assert_eq!(b.zc_dma_hw_h, trusted::BAND_H);

    // Enable active voice (`SYNC_VOICE`) so non-covering side droplet renders in rows ~200..400,
    // driving two consecutive `DMA0` flips across both `fb[0]` and `fb[1]`.
    for i in 0..4u32 {
        let mut sync_v = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED | protocol::SYNC_APP);
        sync_v.put_text(b"Scroll");
        sync_v.data[24..28].copy_from_slice(&(status0 + i).to_le_bytes());
        sync_v.tail[4] = protocol::VOICE_ACTIVE;
        b.now += 20_000_000;
        b.clock += 20;
        assert_eq!(d.call(&mut b, open, sync_v).op, protocol::OK);
        let _ = b.vsync(&mut d);
        b.now += 20_000_000;
        b.clock += 20;
        d.tick(&mut b);
        let _ = b.vsync(&mut d);
    }
    assert!(b.zc_dma_hw_h > trusted::BAND_H, "DMA0 grew below BAND_H for side droplet");
    // Across all DMA0 flips while droplet grows below BAND_H, row 120 (outside droplet, inside `72..dma_h`)
    // must be 100% transparent in `SCANOUT` (`0x0000_0000`), revealing `0xff22_4488`, never stale Lock UI!
    assert_eq!(b.fb[b.fb_front & 1][(120 * W + 360) as usize], 0x0000_0000);
    assert_eq!(b.shown_pixel(360, 120), 0xff22_4488);
    // Step another flip onto the alternate buffer and re-check transparency on row 120.
    b.now += 20_000_000;
    b.clock += 20;
    d.tick(&mut b);
    let _ = b.vsync(&mut d);
    assert_eq!(b.fb[b.fb_front & 1][(120 * W + 360) as usize], 0x0000_0000);
    assert_eq!(b.shown_pixel(360, 120), 0xff22_4488);

    // 7. Losing focus before a classic client presents must not copy
    // the app's untrusted top strip into the opaque system plane.
    let mut quiet = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC,
        protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    quiet.put_text(b"Scroll");
    quiet.data[24..28].copy_from_slice(&status0.to_le_bytes());
    d.call(&mut b, open, quiet);
    for _ in 0..10 {
        b.now += 20_000_000;
        b.clock += 20;
        d.tick(&mut b);
        let _ = b.vsync(&mut d);
    }
    let next = 1 - b.zc_vig0_buf;
    b.fill_open_gpu(next, SCREEN, ui::ACCENT);
    let mut malicious = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    malicious.arg = (H << 16) | W;
    malicious.data[0] = next as u8;
    malicious.data[1] = 1;
    assert_eq!(d.call(&mut b, open, malicious).op, protocol::OK);
    let _ = b.vsync(&mut d);
    let _ = b.vsync(&mut d);
    assert_eq!(b.shown_pixel(360, 8), if cfg!(band_over_app) { ui::ACCENT } else { ui::BAND_BG });
    let lost = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, 0);
    assert_eq!(d.call(&mut b, open, lost).op, protocol::OK);
    let _ = b.vsync(&mut d);
    let _ = b.vsync(&mut d);
    assert!(!b.zc_hw_active);
    assert_ne!(b.shown_pixel(360, 8), ui::ACCENT,
        "unfocused app pixels must never replace the system band");
}

#[test]
fn doorbell_rings_only_when_host_caught_up_and_publishes_capability() {
    struct BellFake {
        inner: Fake,
        armed: bool,
        rings: usize,
    }
    impl Hardware for BellFake {
        fn classic_row(&mut self, client: u32, y: usize, out: &mut [u32; CLASSIC_W]) {
            self.inner.classic_row(client, y, out)
        }
        fn scanout(&mut self) -> &mut [u32] {
            self.inner.scanout()
        }
        fn ticks(&mut self) -> u32 {
            self.inner.ticks()
        }
        fn ticks_per_ms(&mut self) -> u32 {
            self.inner.ticks_per_ms()
        }
        fn open_rows(&mut self, buf: usize, r: Rect) {
            self.inner.open_rows(buf, r)
        }
        fn clean(&mut self, y0: u32, y1: u32) {
            self.inner.clean(y0, y1)
        }
        fn doorbell_armed(&self) -> bool {
            self.armed
        }
        fn ring_doorbell(&mut self) {
            self.rings += 1;
        }
    }

    // Unarmed: never rings, tail[5..=6] stays 0.
    let mut c = Compositor::new();
    let mut hw = BellFake { inner: Fake::new(), armed: false, rings: 0 };
    hw.inner.screen[PIXELS..].fill(0);
    c.finish(&mut hw, 0, 100, 10, 20);
    assert_eq!(hw.rings, 0);
    assert_eq!(hw.inner.tail()[display::BELL_AT], 0);
    assert_eq!(hw.inner.tail()[display::BELL_AT + 1], 0);
    assert_eq!(hw.inner.tail()[3], 1);

    // Armed: first commit (old=0, seen=0) rings once and publishes BEL1 + protocol 1.
    let mut hw = BellFake { inner: Fake::new(), armed: true, rings: 0 };
    hw.inner.screen[PIXELS..].fill(0);
    c.finish(&mut hw, 0, 100, 10, 20);
    assert_eq!(hw.rings, 1);
    assert_eq!(hw.inner.tail()[display::BELL_AT], display::BELL_MAGIC);
    assert_eq!(hw.inner.tail()[display::BELL_AT + 1], display::BELL_PROTOCOL);
    assert_eq!(hw.inner.tail()[1], 10);
    assert_eq!(hw.inner.tail()[2], 20);
    assert_eq!(hw.inner.tail()[3], 1);

    // Host has not acked (seen=0 != seq=1): subsequent commits suppress rings and merge rows.
    c.finish(&mut hw, 0, 100, 50, 90);
    c.finish(&mut hw, 0, 100, 5, 15);
    assert_eq!(hw.rings, 1, "suppressed while host unacked");
    assert_eq!(hw.inner.tail()[1], 5);
    assert_eq!(hw.inner.tail()[2], 90);
    assert_eq!(hw.inner.tail()[3], 3);

    // Host catches up (seen=3): next commit rings once and resets row span.
    hw.inner.screen[PIXELS + 4] = 3;
    c.finish(&mut hw, 0, 100, 200, 240);
    assert_eq!(hw.rings, 2);
    assert_eq!(hw.inner.tail()[1], 200);
    assert_eq!(hw.inner.tail()[2], 240);
    assert_eq!(hw.inner.tail()[3], 4);

    // Sequence wrap u32::MAX -> 0: caught-up host still gets rung.
    hw.inner.screen[PIXELS + 3] = u32::MAX;
    hw.inner.screen[PIXELS + 4] = u32::MAX;
    c.finish(&mut hw, 0, 100, 0, 10);
    assert_eq!(hw.rings, 3);
    assert_eq!(hw.inner.tail()[3], 0);
}

#[test]
fn band_paints_active_theme_grounds_with_adaptive_ink() {
    let status = (1 << 31) | (3 * 60 + 28) | (1 << 16) | (1 << 17) | (87 << 18);
    // Check Studio Light (#FFFFFF), Studio Dark (#0F0F0F / #000000), Elfenbein (#E0DFD8), and Night (#1F1D1C).
    for (ground, studio, dark) in [
        (0xffff_ffffu32, true, false),
        (0xff0f_0f0fu32, true, true),
        (0xff00_0000u32, true, true),
        (0xffe0_dfd8u32, false, false),
        (0xff1f_1d1cu32, false, true),
    ] {
        let mut hw = Fake::new();
        {
            let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, trusted::BAND_H));
            ui::band_app_on(&mut pen, status, 0, &ui::VoiceRender::ZERO, studio, Some(ground));
        }
        assert_eq!(hw.screen[0], ground, "row 0 background for {ground:#x}");
        assert_eq!(hw.screen[(35 * W + 394) as usize], ground, "outside ring matches {ground:#x}");
        for y in 0..56u32 {
            for x in 328..392u32 {
                assert_eq!(hw.screen[(y * W + x) as usize], ground,
                    "camera cutout area ({x},{y}) matches active ground {ground:#x} with no black disk");
            }
        }
        assert_eq!(hw.screen[((trusted::BAND_H - 1) * W + 400) as usize], ground, "bottom band row matches {ground:#x}");
        // The charge and the figure are in the ink that reads on that ground.
        let row = ui::LINE_ROWS.0 + 20;
        let lum = ui::luma(hw.screen[(row * W + ui::CHARGE_AT + 6) as usize]);
        let saw_ink = if dark { lum > 220 } else { lum < 40 };
        assert!(saw_ink, "expected contrasting battery ink on ground {ground:#x}");
    }

}

#[test]
fn pixel_glow_preserves_the_camera_gap_and_blends_the_same_in_clipped_rows() {
    let mut v = ui::VoiceRender { style: ui::VoiceStyle::Glow, active: true,
        in_env: 0.92, out_env: 1., clock_s: 2.4, ..ui::VoiceRender::ZERO };
    let draw = |voice: &ui::VoiceRender, bg: u32, lamps: u32, clipped: bool| {
        let mut hw = Fake::new();
        let h = trusted::BAND_H;
        let mut band = vec![bg; (W * h) as usize];
        if clipped {
            for y in 0..h {
                let row = &mut band[(y * W) as usize..((y + 1) * W) as usize];
                for (x0, x1) in [(0, 113), (113, W)] {
                    let mut pen = ui::Pen { hw: &mut hw, clip: Rect::new(x0, y, x1, y + 1), row: Some((y, row)) };
                    ui::paint_over(&mut pen, 0, lamps, voice, ui::LIGHT_INK, true);
                }
            }
        } else {
            hw.screen[..band.len()].fill(bg);
            let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, h));
            ui::paint_over(&mut pen, 0, lamps, voice, ui::LIGHT_INK, true);
            band.copy_from_slice(&hw.screen[..(W * h) as usize]);
        }
        band
    };
    for bg in [0, 0xff000000, 0xffe0dfd8] {
        let band = draw(&v, bg, 3, false);
        assert!(band == draw(&v, bg, 3, true), "partial update changed the gradient");
        for line in band.chunks_exact(W as usize) {
            assert!(line[304..416].iter().all(|&c| c == bg));
        }
        let px = |x: usize, y: usize| band[y * W as usize + x];
        let line = (32 + L) as usize;
        if !cfg!(band_over_app) {
            assert_eq!(px(190, line), 0xffff5a14);
            assert_ne!(px(183, line), px(190, line));
        }
        assert!(px(72, 12) >> 16 & 255 > px(72, 12) & 255);
        assert!(px(648, 12) >> 16 & 255 < px(648, 12) & 255);
        if bg == 0 {
            assert!((1..255).contains(&(px(72, 12) >> 24)));
            assert!(px(72, 12) >> 24 > px(72, 60) >> 24);
        }
    }
    let black = 0xff000000;
    let solo = ui::VoiceRender { agent_mic_only: true, ..v };
    let protected = draw(&solo, black, 7, true);
    let idx = |x: usize| ((32 + L) * W) as usize + x;
    assert_eq!(protected[idx(190)], draw(&solo, black, 0, true)[idx(190)]);
    assert_eq!(protected[idx(210)] == 0xffff5a14, !cfg!(band_over_app));
    // (on the phone it is a point beside the camera, and the server's: ask_card.rs)
    assert_eq!(protected[idx(227)] == ui::SCREEN_SHARE_PILL, !cfg!(band_over_app));
    let both = draw(&v, black, 0, true);
    v.clock_s += 1.;
    let later = draw(&v, black, 0, true);
    assert!(later != both);
    v.muted = true;
    let muted = draw(&v, black, 0, true);
    for (on, off) in later.chunks_exact(W as usize).zip(muted.chunks_exact(W as usize)) {
        assert!(on[..304] == off[..304]);
        assert!(off[416..600].iter().all(|&c| c == black));
    }
    if let Ok(dir) = std::env::var("DUMP_VOICE_GLOW_DIR") {
        let mut out = format!("P6\n{W} {}\n255\n", trusted::BAND_H).into_bytes();
        for c in both { out.extend_from_slice(&c.to_be_bytes()[1..]); }
        std::fs::write(format!("{dir}/pixel-glow.ppm"), out).unwrap();
    }
}

/// The black a question of the phone's is, and that is round the camera there.
pub const ISLAND: u32 = 0xff00_0000;
/// Where the key that allows stands on the card of a question for `name`, at rest.
#[cfg(band_over_app)]
pub fn studio_key(cap: u32, name: &[u8]) -> [u32; 4] {
    let ask = trusted::Ask::new(501, cap, name, false);
    trusted::studio_rect(trusted::ALLOW, ui::Card::new(&ui::asked(Some(&ask), false), &ui::Way::OPEN, 0.0).keys_y)
}
#[cfg(not(band_over_app))]
pub fn studio_key(_cap: u32, _name: &[u8]) -> [u32; 4] {
    trusted::studio_rect(trusted::ALLOW, 0)
}

/// Full-screen 3-surface Vulkan (`VIG0` full-screen GPU DMA + `DMA0` alpha overlay)
/// permission prompt qualification across both display configurations (`default` and
/// `--cfg band_over_app`, classic and Studio sheets):
/// - round the camera there is what lies under it, before and after prompts, and during one the island's black that the question is: no disk, no margin and no ring of another colour in any picture
/// - prompt provenance & identity stay immutable under bad badges, mutations, and Vulkan floods
/// - early taps are rejected while `VIG0` flips, during Studio entrance, and during `QUIET_NS`
/// - normal tap delivers the answer, retires coverage, restores `VIG0`+`DMA0`, and resumes the game
/// - blur (focus loss) and sleep (`POWER 1`) withdraw with `EV_PROMPT_GONE` and resume the game
#[test]
fn vulkan_fullscreen_three_surface_permission_prompt_lifecycle() {
    use scene::Damage;

    struct VkThreeSurfaceBoard {
        fb: [Vec<u32>; 2],
        open: [Vec<u32>; 3],
        fb_front: usize,
        fb_back: usize,
        fb_pending: Option<(usize, u32)>,
        fb_dirty: bool,
        fb_stale: [Damage; 2],
        alpha_clean_h: [u32; 2],
        zc_hw_active: bool,
        zc_vig0_rect: Option<Rect>,
        zc_vig0_buf: usize,
        zc_target: Option<(Rect, usize)>,
        zc_dirty: bool,
        zc_pending: Option<(usize, u32)>,
        zc_dma_want_h: u32,
        zc_dma_hw_h: u32,
        /// What the game's plane keeps of its light: asked for, committed, on the glass.
        page: [(u8, u8); 3],
        clock: u32,
        now: u64,
        key_win: [u8; 4096],
        next_tap: Option<(i32, i32, bool)>,
    }

    impl VkThreeSurfaceBoard {
        fn new() -> Self {
            let mut s1 = Damage::new();
            s1.add(SCREEN);
            Self {
                fb: [vec![0xffff_00ff; PIXELS + TAIL_WORDS], vec![0xffff_00ff; PIXELS + TAIL_WORDS]],
                open: [vec![0; PIXELS], vec![0; PIXELS], vec![0; PIXELS]],
                fb_front: 0,
                fb_back: 1,
                fb_pending: None,
                fb_dirty: false,
                fb_stale: [Damage::new(), s1],
                alpha_clean_h: [0; 2],
                zc_hw_active: false,
                zc_vig0_rect: None,
                zc_vig0_buf: 0,
                zc_target: None,
                zc_dirty: false,
                zc_pending: None,
                zc_dma_want_h: trusted::BAND_H,
                zc_dma_hw_h: 0,
                page: [(255, 0); 3],
                clock: 0,
                now: 1_000_000_000,
                key_win: [0; 4096],
                next_tap: None,
            }
        }
        fn fill_open(&mut self, buf: usize, px: u32) {
            self.open[buf % 3].fill(px);
        }
        fn shown_pixel(&self, x: u32, y: u32) -> u32 {
            if self.zc_hw_active {
                let bg = kept(self.open[self.zc_vig0_buf % 3][(y * W + x) as usize], self.page[2]);
                if y < self.zc_dma_hw_h {
                    ui::overlay_blend(bg, self.fb[self.fb_front & 1][(y * W + x) as usize])
                } else {
                    bg
                }
            } else {
                self.fb[self.fb_front & 1][(y * W + x) as usize]
            }
        }
        fn assert_camera_area(&self, expected: u32, label: &str) {
            for y in 0..56u32 {
                for x in 328..392u32 {
                    assert_eq!(self.shown_pixel(x, y), expected,
                        "{label}: camera cutout area ({x},{y}) must match underlying background");
                    if self.zc_hw_active && cfg!(band_over_app) {
                        let ov = self.fb[self.fb_front & 1][(y * W + x) as usize];
                        assert!(ov != ui::BG && ov != ui::ACCENT,
                            "{label}: DMA0 camera cutout area ({x},{y}) must not paint a disk or ring (got {ov:#x})");
                    }
                }
            }
        }
        fn assert_no_software_disk_during_transition(&self, studio: bool, raw_surface: u32, label: &str) {
            // The phone's question comes out of the island and goes back into it: round the camera there is that
            // black, or the page as dark as it is by then, and nothing that is neither (no dark circle, no ring).
            if studio {
                only_the_black_or_the_page(|x, y| self.shown_pixel(x, y), label);
                return;
            }
            // Elsewhere every pixel in the former camera disk + margin is the same.
            let ref_px = self.shown_pixel(360, 24);
            for y in 0..56u32 {
                for x in 328..392u32 {
                    assert_eq!(self.shown_pixel(x, y), ref_px,
                        "{label}: camera cutout area ({x},{y}) must be uniform with no outline");
                }
            }
            if raw_surface == 0xffff_ffff {
                assert_ne!(ref_px, ui::BG, "{label}: white surface must not have dark disk");
            }
        }
        fn sync_fb_back(&mut self, max_h: u32) {
            let (front, back) = (self.fb_front & 1, self.fb_back & 1);
            let max_h = max_h.min(H);
            if self.zc_target.is_some() {
                let copy_limit = self.alpha_clean_h[front].min(max_h);
                if max_h > copy_limit {
                    let y0 = planes::alpha_clear_start(trusted::BAND_H, copy_limit, self.alpha_clean_h[back], self.fb_dirty);
                    if y0 < max_h {
                        let clear_r = Rect::new(0, y0, W, max_h);
                        self.fb[back][(y0 * W) as usize..(max_h * W) as usize].fill(0);
                        self.fb_stale[back].subtract(clear_r);
                        self.fb_stale[front].add(clear_r);
                    }
                }
                let back_clean = self.alpha_clean_h[back];
                if back_clean < copy_limit {
                    let dirty_y0 = back_clean.max(trusted::BAND_H.min(copy_limit));
                    if dirty_y0 < copy_limit {
                        self.fb_stale[back].add(Rect::new(0, dirty_y0, W, copy_limit));
                    }
                }
                let copy_rect = Rect::new(0, 0, W, copy_limit);
                let mut sync = Damage::new();
                for p in self.fb_stale[back].rects() {
                    let hit = p.intersect(&copy_rect);
                    if !hit.is_empty() {
                        sync.add(hit);
                    }
                }
                self.fb_stale[back].subtract(copy_rect);
                for p in sync.rects() {
                    for y in p.y0..p.y1 {
                        let a = (y * W + p.x0) as usize;
                        let b = (y * W + p.x1) as usize;
                        let s = self.fb[front][a..b].to_vec();
                        self.fb[back][a..b].copy_from_slice(&s);
                    }
                }
                self.alpha_clean_h[back] = max_h;
                return;
            }
            let sync = self.fb_stale[back].take();
            for p in sync.rects() {
                for y in p.y0..p.y1 {
                    let a = (y * W + p.x0) as usize;
                    let b = (y * W + p.x1) as usize;
                    let s = self.fb[front][a..b].to_vec();
                    self.fb[back][a..b].copy_from_slice(&s);
                }
            }
        }
        fn vsync(&mut self, d: &mut server::Display) -> bool {
            self.page[2] = self.page[1];
            let fb_done = self.fb_pending.take();
            let zc_done = self.zc_pending.take();
            if fb_done.is_none() && zc_done.is_none() {
                return false;
            }
            if let Some((buf, _)) = fb_done {
                self.fb_front = buf;
                self.fb_back = 1 - buf;
            }
            let mut comp_done = false;
            if let Some((open_buf, _)) = zc_done {
                if open_buf != 0xff {
                    self.zc_vig0_buf = open_buf % 3;
                    comp_done = d.comp.latched(self, open_buf);
                }
            }
            if !comp_done {
                d.comp.flips = d.comp.flips.wrapping_add(1);
            }
            d.tick(self);
            true
        }
        fn step_ms(&mut self, d: &mut server::Display, ms: u32) {
            self.now += ms as u64 * 1_000_000;
            self.clock += ms;
            d.tick(self);
            let _ = self.vsync(d);
        }
        fn tap(&mut self, d: &mut server::Display, x: i32, y: i32) {
            self.next_tap = Some((x, y, true));
            d.tick(self);
            let _ = self.vsync(d);
            self.now += 50_000_000;
            self.clock += 50;
            self.next_tap = Some((x, y, false));
            d.tick(self);
            self.next_tap = None;
            let _ = self.vsync(d);
        }
        fn drain_vsync(&mut self, d: &mut server::Display) {
            for _ in 0..8 {
                if !self.vsync(d) {
                    break;
                }
            }
        }
    }

    impl Hardware for VkThreeSurfaceBoard {
        fn classic_row(&mut self, _: u32, _: usize, _: &mut [u32; CLASSIC_W]) {}
        fn scanout(&mut self) -> &mut [u32] { &mut self.fb[self.fb_back & 1] }
        fn scanout_row(&mut self, y: usize) -> &[u32] {
            let at = y * W as usize;
            &self.fb[self.fb_front & 1][at..at + W as usize]
        }
        fn ticks(&mut self) -> u32 { self.clock }
        fn ticks_per_ms(&mut self) -> u32 { 1000 }
        fn open_surfaces(&self) -> usize { 3 }
        fn open_surface(&mut self, buf: usize) -> Option<&[u32]> { Some(&self.open[buf % 3]) }
        fn open_surface_rows(&mut self, buf: usize, _y0: u32, _y1: u32) -> Option<&[u32]> {
            Some(&self.open[buf % 3])
        }
        fn open_rows(&mut self, buf: usize, r: Rect) {
            let dst = self.fb_back & 1;
            for y in r.y0..r.y1 {
                let a = (y * W + r.x0) as usize;
                let b = (y * W + r.x1) as usize;
                self.fb[dst][a..b].copy_from_slice(&self.open[buf % 3][a..b]);
            }
        }
        fn blit_open(&mut self, buf: usize, r: Rect) -> bool {
            self.open_rows(buf, r);
            true
        }
        fn glyph(&self, c: u8) -> Option<[u8; 5]> { (c != b' ').then_some([0x7f; 5]) }
        fn has_open_layer(&mut self) -> bool { true }
        fn open_layer_shadow_latched(&self) -> bool { true }
        fn open_layer_alpha(&self) -> bool { true }
        fn page_keeps(&mut self, keep: u8, white: u8) { self.page[0] = (keep, white); }
        fn layer_flip_waits(&self) -> bool { self.zc_pending.is_some() }
        fn set_overlay_height(&mut self, h: u32) { self.zc_dma_want_h = h.clamp(trusted::BAND_H, H); }
        fn overlay_height(&self) -> u32 { if self.zc_hw_active { self.zc_dma_hw_h } else { 0 } }
        fn open_layer(&mut self, rows: Option<Rect>, buf: usize) -> bool {
            match rows {
                Some(r) => {
                    let want = Some((r, buf % 3));
                    if !self.zc_hw_active || self.zc_target != want {
                        self.zc_target = want;
                        self.zc_dirty = true;
                    }
                    true
                }
                None => {
                    if self.zc_hw_active || self.zc_target.is_some() {
                        self.zc_target = None;
                        self.zc_dirty = true;
                    }
                    true
                }
            }
        }
        fn scanout_back(&self) -> usize { self.fb_back & 1 }
        fn overlay_known(&self) -> u32 { if self.zc_hw_active && self.zc_target.is_some() { self.alpha_clean_h[self.fb_back & 1] } else { 0 } }
        fn scanout_double_buffered(&self) -> bool { true }
        fn scanout_ready(&self) -> bool { self.fb_pending.is_none() }
        fn scanout_pair_ready(&self) -> bool { self.fb_pending.is_none() && self.zc_pending.is_none() }
        fn scanout_wrote(&mut self, r: Rect) {
            let r = r.intersect(&SCREEN);
            if r.is_empty() { return; }
            self.fb_stale[self.fb_back & 1].subtract(r);
            self.fb_stale[self.fb_front & 1].add(r);
            if self.zc_target.is_none() && r.y1 > trusted::BAND_H {
                self.alpha_clean_h[self.fb_back & 1] = 0;
            }
            self.fb_dirty = true;
        }
        fn scanout_replaced_overlay(&mut self, height: u32) {
            self.alpha_clean_h[self.fb_back & 1] = height;
            self.scanout_wrote(Rect::new(0, 0, W, height));
        }
        fn scanout_rewrites(&mut self, r: Rect) {
            if self.fb_pending.is_none() {
                self.fb_stale[self.fb_back & 1].subtract(r);
            }
        }
        fn scanout_sync_back(&mut self) {
            if self.fb_pending.is_some() { return; }
            let h = if self.zc_target.is_some() { self.zc_dma_want_h } else { H };
            self.sync_fb_back(h);
        }
        fn scanout_commit(&mut self) {
            let page = self.zc_hw_active && self.zc_target.is_some() && self.page[0] != self.page[1];
            if !self.fb_dirty && !self.zc_dirty && (self.zc_target.is_none() || self.zc_dma_want_h == self.zc_dma_hw_h) && !page {
                return;
            }
            let (front, back) = (self.fb_front & 1, self.fb_back & 1);
            if let Some((rows, open_buf)) = self.zc_target {
                let dma_h = self.zc_dma_want_h.clamp(trusted::BAND_H, H);
                if !self.zc_hw_active {
                    if self.fb_pending.is_some() || self.zc_pending.is_some() { return; }
                    let fb_update = self.fb_dirty;
                    if fb_update {
                        self.sync_fb_back(dma_h);
                        self.fb_dirty = false;
                    }
                    self.zc_dirty = false;
                    self.zc_hw_active = true;
                    self.page[1] = self.page[0];
                    self.zc_vig0_rect = Some(rows);
                    self.zc_dma_hw_h = dma_h;
                    self.zc_pending = Some((open_buf % 3, self.clock));
                    if fb_update { self.fb_pending = Some((back, self.clock)); }
                    return;
                }
                let dma_resize = dma_h != self.zc_dma_hw_h;
                let do_zc = self.zc_dirty && self.zc_pending.is_none();
                let do_fb = (self.fb_dirty || dma_resize) && self.fb_pending.is_none();
                if page && (do_fb || !self.fb_dirty && self.fb_pending.is_none()) { self.page[1] = self.page[0]; }
                if !do_zc && !do_fb { return; }
                if do_zc {
                    self.zc_dirty = false;
                    self.zc_vig0_rect = Some(rows);
                    self.zc_pending = Some((open_buf % 3, self.clock));
                }
                if do_fb {
                    let target_fb = if self.fb_dirty {
                        self.sync_fb_back(dma_h);
                        self.fb_dirty = false;
                        back
                    } else {
                        front
                    };
                    self.zc_dma_hw_h = dma_h;
                    self.fb_pending = Some((target_fb, self.clock));
                }
                return;
            }
            if self.fb_pending.is_some() || self.zc_pending.is_some() { return; }
            self.sync_fb_back(H);
            self.fb_dirty = false;
            self.zc_dirty = false;
            self.zc_hw_active = false;
            self.page[1] = (255, 0);
            self.zc_vig0_rect = None;
            self.zc_dma_hw_h = 0;
            self.fb_pending = Some((back, self.clock));
        }
        fn scanout_poll_hw(&mut self) -> Option<usize> { None }
    }

    impl server::Board for VkThreeSurfaceBoard {
        fn now_ns(&mut self) -> u64 { self.now }
        fn ring_live(&mut self) -> bool { false }
        fn ring_next(&mut self) -> Option<(i32, i32, bool)> { None }
        fn sample(&mut self) -> Option<(i32, i32, bool)> { self.next_tap }
        fn key_window(&mut self) -> &mut [u8] { &mut self.key_win }
        fn key_send(&mut self, len: usize) -> u32 {
            self.key_win[..len].fill(0);
            let info = server::vfsproto::KeyInfo {
                state: server::vfsproto::OPEN, pin_set: false, alnum: false, formatted: false,
                seal: 0, failures: 0, iterations: 0, wait: 0, salt: [0; 16], usb: false, screen: false, finger: false,
            };
            info.encode(&mut self.key_win[server::vfsproto::REPLY..server::vfsproto::REPLY + server::vfsproto::KEYINFO]);
            server::vfsproto::reply(&mut self.key_win, 0, 0, server::vfsproto::OPEN, server::vfsproto::KEYINFO, false);
            protocol::OK
        }
        fn kdf_iterations(&mut self) -> u32 { 1 }
    }

    let open = server::OPEN;
    let status0: u32 = (1 << 31) | 91 | (1 << 16) | (1 << 17) | (88 << 18);

    for studio in [false, cfg!(band_over_app)] {
        let mut b = VkThreeSurfaceBoard::new();
        let mut d = server::Display::new();
        let mut sync_msg = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC,
            protocol::SYNC_FOCUSED | protocol::SYNC_APP);
        sync_msg.put_text(b"Arrakis");
        sync_msg.data[24..28].copy_from_slice(&status0.to_le_bytes());
        sync_msg.tail[7] = (studio as u8) << 1;

        assert_eq!(d.call(&mut b, open, sync_msg).op, protocol::OK);
        b.drain_vsync(&mut d);

        // 1. Cycle through all 3 full-screen Vulkan GPU-DMA surfaces (`0, 1, 2`) on
        // contrasting backgrounds (white, bright green, violet) and verify zero software disk/ring.
        for (idx, color) in [(0usize, 0xffff_ffffu32), (1, 0xff00_e040), (2, ui::ACCENT)] {
            b.fill_open(idx, color);
            let mut show = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
            show.arg = (H << 16) | W;
            show.data[0] = idx as u8;
            show.data[1] = 1; // GPU DMA
            assert_eq!(d.call(&mut b, open, show).op, protocol::OK);
            b.drain_vsync(&mut d);
            assert_eq!(b.shown_pixel(360, 800), color, "studio={studio}: Vulkan surface {idx} shown");
            let band_expected = if cfg!(band_over_app) { color } else { ui::BAND_BG };
            b.assert_camera_area(band_expected, "idle 3-surface Vulkan");
        }
        assert!(b.zc_hw_active, "studio={studio}: VIG0 active for full-screen Vulkan");
        assert_eq!(b.zc_vig0_buf, 2, "studio={studio}: third surface latched on VIG0");

        // Submit an in-flight VIG0 flip on surface 0 (pure white) while raising a permission prompt.
        let prompt_bg = 0xffff_ffffu32;
        b.fill_open(0, prompt_bg);
        let mut inflight = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
        inflight.arg = (H << 16) | W;
        inflight.data[0] = 0;
        inflight.data[1] = 1;
        assert_eq!(d.call(&mut b, open, inflight).op, protocol::OK);
        assert!(b.zc_pending.is_some(), "VIG0 flip in flight");

        // 2. Prompt provenance: untrusted badges are denied.
        let mut ask = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, trusted::CAP_CAMERA).with_arg(501);
        ask.put_text(b"Arrakis");
        for bad_badge in [0, 1, 22, 99, u32::MAX] {
            assert_eq!(d.call(&mut b, bad_badge, ask).op, protocol::DENIED);
        }
        assert_eq!(d.call(&mut b, open, ask).op, protocol::OK);

        // 3a. Early tap rejected while VIG0 flip is pending (prompt not yet painted; no vsync yet).
        // (where the key will be once the card is at its place)
        let [ax, ay, aw, ah] = if studio { studio_key(trusted::CAP_CAMERA, b"Arrakis") } else { trusted::prompt_rect(trusted::ALLOW) };
        let (tx, ty) = ((ax + aw / 2) as i32, (ay + ah / 2) as i32);
        b.now += 100_000_000;
        b.clock += 100;
        b.next_tap = Some((tx, ty, true));
        d.tick(&mut b);
        b.now += 50_000_000;
        b.clock += 50;
        b.next_tap = Some((tx, ty, false));
        d.tick(&mut b);
        b.next_tap = None;
        assert!(b.zc_pending.is_some() && b.zc_hw_active,
            "studio={studio}: single-plane prompt must not take over while VIG0 flip is pending");
        assert_eq!(d.call(&mut b, open, sync_msg).arg & protocol::EV_ANSWER, 0,
            "studio={studio}: tap before VIG0 flip retires must be rejected");

        // Retire VIG0 flip, then step prompt entrance (verify no software disk/ring + reject mid-entrance tap).
        assert!(b.vsync(&mut d));
        if studio && cfg!(band_over_app) {
            let mut painted_frames = 0u32;
            for step in 0..60 {
                b.now += 17_000_000;
                b.clock += 17;
                d.tick(&mut b);
                let flipped = b.vsync(&mut d);
                b.assert_no_software_disk_during_transition(studio, prompt_bg, "Studio prompt entrance");
                if step == 2 {
                    b.next_tap = Some((tx, ty, true));
                    d.tick(&mut b);
                    b.next_tap = Some((tx, ty, false));
                    d.tick(&mut b);
                    b.next_tap = None;
                    assert_eq!(d.call(&mut b, open, sync_msg).arg & protocol::EV_ANSWER, 0,
                        "tap during Studio prompt entrance must be rejected");
                }
                if flipped {
                    painted_frames += 1;
                } else if painted_frames > 0 {
                    break;
                }
            }
            assert!(painted_frames > 1, "Studio prompt must animate before settling ({painted_frames})");
        }
        b.drain_vsync(&mut d);
        let settled_expected = if studio { ISLAND } else { ui::ACCENT };
        b.assert_camera_area(settled_expected, "settled prompt");
        if studio {
            assert_eq!(d.ui.studio_y, ay, "the key is where it was tapped too early");
            assert!(b.zc_hw_active && b.page[2].0 < 240, "the game stays on its plane and is darker: {:?}", b.page);
        }

        // 3b. Early tap rejected during QUIET_NS (only 200 ms after paint/arm).
        b.now += 200_000_000;
        b.clock += 200;
        b.tap(&mut d, tx, ty);
        assert_eq!(d.call(&mut b, open, sync_msg).arg & protocol::EV_ANSWER, 0,
            "studio={studio}: tap during QUIET_NS must be rejected");

        // 4. Prompt identity stable & Vulkan present floods blocked while covered.
        let mut mutated = ask;
        mutated.put_text(b"Spoofed");
        assert_eq!(d.call(&mut b, open, mutated).op, protocol::DENIED);
        assert_eq!(d.ui.prompt.unwrap().title(), b"Arrakis");
        b.fill_open(1, ui::ACCENT);
        let mut flood = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
        flood.arg = (H << 16) | W;
        flood.data[0] = 1;
        flood.data[1] = 1;
        assert_eq!(d.call(&mut b, open, flood).op, protocol::BUSY);
        b.assert_camera_area(settled_expected, "settled prompt under Vulkan flood");

        // 5. Normal tap after QUIET_NS delivers ALLOW, retires overlay, and resumes 3-surface Vulkan + touches.
        b.now += 1_000_000_000;
        b.clock += 1000;
        b.tap(&mut d, tx, ty);
        let ans = d.call(&mut b, open, sync_msg);
        assert_eq!(ans.arg & (protocol::EV_ANSWER | protocol::EV_ALLOW), protocol::EV_ANSWER | protocol::EV_ALLOW);
        assert_eq!(u32::from_le_bytes(ans.data[..4].try_into().unwrap()), 501);
        for _ in 0..50 {
            b.step_ms(&mut d, 17);
            b.assert_no_software_disk_during_transition(studio, prompt_bg, "prompt close / resume");
        }
        b.drain_vsync(&mut d);
        assert_eq!(d.ui.mode(), trusted::Mode::App);
        assert!(b.zc_hw_active, "studio={studio}: VIG0 re-enabled after normal prompt tap");
        b.fill_open(2, 0xff33_7799);
        let mut resume = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
        resume.arg = (H << 16) | W;
        resume.data[0] = 2;
        resume.data[1] = 1;
        assert_eq!(d.call(&mut b, open, resume).op, protocol::OK);
        b.drain_vsync(&mut d);
        assert_eq!(b.shown_pixel(360, 800), 0xff33_7799, "studio={studio}: game resumed rendering after ALLOW");
        b.assert_camera_area(if cfg!(band_over_app) { 0xff33_7799 } else { ui::BAND_BG }, "resumed Vulkan after ALLOW");
        b.next_tap = Some((360, 800, true));
        let t = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH, protocol::TOUCH_SAMPLE));
        assert_eq!(t.op, protocol::OK);
        assert_eq!(t.arg, 1, "studio={studio}: resumed game receives touch down");
        b.next_tap = Some((360, 800, false));
        let _ = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH, protocol::TOUCH_SAMPLE));
        b.next_tap = None;

        // 6. Dismiss on blur (focus loss) withdraws with EV_PROMPT_GONE and resumes game cleanly.
        let mut ask_blur = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, trusted::CAP_MIC).with_arg(502);
        ask_blur.put_text(b"Arrakis");
        assert_eq!(d.call(&mut b, open, ask_blur).op, protocol::OK);
        for _ in 0..40 { b.step_ms(&mut d, 17); }
        b.drain_vsync(&mut d);
        let blur_expected = if studio { ISLAND } else { ui::ACCENT };
        b.assert_camera_area(blur_expected, "prompt before blur");
        let blur = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, 0));
        assert_eq!(blur.arg & (protocol::EV_PROMPT_GONE | protocol::EV_ANSWER), protocol::EV_PROMPT_GONE,
            "studio={studio}: blur withdraws prompt without allowing");
        assert!(d.ui.prompt.is_none());
        assert_eq!(d.call(&mut b, open, sync_msg).op, protocol::OK);
        for _ in 0..40 { b.step_ms(&mut d, 17); }
        b.drain_vsync(&mut d);
        b.fill_open(1, 0xff44_88aa);
        resume.data[0] = 1;
        assert_eq!(d.call(&mut b, open, resume).op, protocol::OK);
        b.drain_vsync(&mut d);
        assert_eq!(b.shown_pixel(360, 800), 0xff44_88aa, "studio={studio}: game resumed after blur");
        b.assert_camera_area(if cfg!(band_over_app) { 0xff44_88aa } else { ui::BAND_BG }, "resumed Vulkan after blur");

        // 7. Dismiss on sleep (POWER 1) withdraws with EV_PROMPT_GONE and resumes game cleanly.
        let mut ask_sleep = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, trusted::CAP_NET).with_arg(503);
        ask_sleep.put_text(b"Arrakis");
        assert_eq!(d.call(&mut b, open, ask_sleep).op, protocol::OK);
        for _ in 0..40 { b.step_ms(&mut d, 17); }
        b.drain_vsync(&mut d);
        let sleep_expected = if studio { ISLAND } else { ui::ACCENT };
        b.assert_camera_area(sleep_expected, "prompt before sleep");
        assert_eq!(d.call(&mut b, server::RUNTIME_BADGE, protocol::Message::new(protocol::EXECUTE, protocol::POWER, 1)).op, protocol::OK);
        assert!(d.ui.prompt.is_none());
        let wake = d.call(&mut b, open, sync_msg);
        assert_eq!(wake.arg & (protocol::EV_PROMPT_GONE | protocol::EV_ANSWER), protocol::EV_PROMPT_GONE,
            "studio={studio}: sleep withdraws prompt without allowing");
        for _ in 0..40 { b.step_ms(&mut d, 17); }
        b.drain_vsync(&mut d);
        b.fill_open(0, 0xff55_99bb);
        resume.data[0] = 0;
        assert_eq!(d.call(&mut b, open, resume).op, protocol::OK);
        b.drain_vsync(&mut d);
        assert_eq!(b.shown_pixel(360, 800), 0xff55_99bb, "studio={studio}: game resumed after sleep");
        b.assert_camera_area(if cfg!(band_over_app) { 0xff55_99bb } else { ui::BAND_BG }, "resumed Vulkan after sleep");
    }
}

/// Independent passcode interruption readiness in both display configurations
/// (`default` and `--cfg band_over_app`) on 3-surface full-screen Vulkan + alpha `DMA0`:
/// game -> lock (`POWER 1`) -> stale frame suppression -> wrong PIN rejected ->
/// unlock -> clean status icons & cutout (zero stale lock pixels) -> game resume ->
/// post-unlock permission prompt -> game resume.
#[test]
fn vulkan_fullscreen_passcode_lock_unlock_status_icons_and_prompt_resume() {
    use scene::Damage;

    struct LockBoard {
        fb: [Vec<u32>; 2],
        open: [Vec<u32>; 3],
        fb_front: usize,
        fb_back: usize,
        fb_pending: Option<(usize, u32)>,
        fb_dirty: bool,
        fb_stale: [Damage; 2],
        alpha_clean_h: [u32; 2],
        zc_hw_active: bool,
        zc_vig0_buf: usize,
        zc_target: Option<(Rect, usize)>,
        zc_dirty: bool,
        zc_pending: Option<(usize, u32)>,
        zc_dma_want_h: u32,
        zc_dma_hw_h: u32,
        /// What the game's plane keeps of its light: asked for, committed, on the glass.
        page: [(u8, u8); 3],
        clock: u32,
        now: u64,
        key_win: [u8; 4096],
        pin: Option<([u8; 32], [u8; 16], u32)>,
        pin_failures: u32,
        next_tap: Option<(i32, i32, bool)>,
    }

    impl LockBoard {
        fn new() -> Self {
            let mut s1 = Damage::new();
            s1.add(SCREEN);
            Self {
                fb: [vec![0xffff_00ff; PIXELS + TAIL_WORDS], vec![0xffff_00ff; PIXELS + TAIL_WORDS]],
                open: [vec![0; PIXELS], vec![0; PIXELS], vec![0; PIXELS]],
                fb_front: 0,
                fb_back: 1,
                fb_pending: None,
                fb_dirty: false,
                fb_stale: [Damage::new(), s1],
                alpha_clean_h: [0; 2],
                zc_hw_active: false,
                zc_vig0_buf: 0,
                zc_target: None,
                zc_dirty: false,
                zc_pending: None,
                zc_dma_want_h: trusted::BAND_H,
                zc_dma_hw_h: 0,
                page: [(255, 0); 3],
                clock: 0,
                now: 1_000_000_000,
                key_win: [0; 4096],
                pin: None,
                pin_failures: 0,
                next_tap: None,
            }
        }
        fn shown_pixel(&self, x: u32, y: u32) -> u32 {
            if self.zc_hw_active {
                let bg = kept(self.open[self.zc_vig0_buf % 3][(y * W + x) as usize], self.page[2]);
                if y < self.zc_dma_hw_h {
                    ui::overlay_blend(bg, self.fb[self.fb_front & 1][(y * W + x) as usize])
                } else {
                    bg
                }
            } else {
                self.fb[self.fb_front & 1][(y * W + x) as usize]
            }
        }
        fn sync_fb_back(&mut self, max_h: u32) {
            let (front, back) = (self.fb_front & 1, self.fb_back & 1);
            let max_h = max_h.min(H);
            if self.zc_target.is_some() {
                let copy_limit = self.alpha_clean_h[front].min(max_h);
                if max_h > copy_limit {
                    let y0 = planes::alpha_clear_start(trusted::BAND_H, copy_limit, self.alpha_clean_h[back], self.fb_dirty);
                    if y0 < max_h {
                        let clear_r = Rect::new(0, y0, W, max_h);
                        self.fb[back][(y0 * W) as usize..(max_h * W) as usize].fill(0);
                        self.fb_stale[back].subtract(clear_r);
                        self.fb_stale[front].add(clear_r);
                    }
                }
                let copy_rect = Rect::new(0, 0, W, copy_limit);
                let mut sync = Damage::new();
                for p in self.fb_stale[back].rects() {
                    let hit = p.intersect(&copy_rect);
                    if !hit.is_empty() { sync.add(hit); }
                }
                self.fb_stale[back].subtract(copy_rect);
                for p in sync.rects() {
                    for y in p.y0..p.y1 {
                        let a = (y * W + p.x0) as usize;
                        let b = (y * W + p.x1) as usize;
                        let s = self.fb[front][a..b].to_vec();
                        self.fb[back][a..b].copy_from_slice(&s);
                    }
                }
                self.alpha_clean_h[back] = max_h;
                return;
            }
            let sync = self.fb_stale[back].take();
            for p in sync.rects() {
                for y in p.y0..p.y1 {
                    let a = (y * W + p.x0) as usize;
                    let b = (y * W + p.x1) as usize;
                    let s = self.fb[front][a..b].to_vec();
                    self.fb[back][a..b].copy_from_slice(&s);
                }
            }
        }
        fn vsync(&mut self, d: &mut server::Display) -> bool {
            self.page[2] = self.page[1];
            let fb_done = self.fb_pending.take();
            let zc_done = self.zc_pending.take();
            if fb_done.is_none() && zc_done.is_none() { return false; }
            if let Some((buf, _)) = fb_done {
                self.fb_front = buf;
                self.fb_back = 1 - buf;
            }
            let mut comp_done = false;
            if let Some((open_buf, _)) = zc_done {
                if open_buf != 0xff {
                    self.zc_vig0_buf = open_buf % 3;
                    comp_done = d.comp.latched(self, open_buf);
                }
            }
            if !comp_done { d.comp.flips = d.comp.flips.wrapping_add(1); }
            d.tick(self);
            true
        }
        fn drain_vsync(&mut self, d: &mut server::Display) {
            for _ in 0..8 { if !self.vsync(d) { break; } }
        }
        fn tap_at(&mut self, d: &mut server::Display, x: i32, y: i32) {
            self.now += 800_000_000;
            self.clock += 800;
            self.next_tap = Some((x, y, true));
            d.tick(self);
            let _ = self.vsync(d);
            self.now += 50_000_000;
            self.clock += 50;
            self.next_tap = Some((x, y, false));
            d.tick(self);
            self.next_tap = None;
            let _ = self.vsync(d);
        }
        /// What is on its way comes to its place: a key of the pad counts from then on only.
        fn rests(&mut self, d: &mut server::Display) {
            for _ in 0..45 {
                self.now += 17_000_000;
                self.clock += 17;
                d.tick(self);
                let _ = self.vsync(d);
            }
        }
        fn enter_pin(&mut self, d: &mut server::Display, open: u32, code: &str) {
            self.rests(d);
            for c in code.bytes() {
                let idx = if c == b'0' { 10 } else { (c - b'1') as usize };
                let [x, y, w, h] = trusted::pad_rect(idx);
                self.tap_at(d, (x + w / 2) as i32, (y + h / 2) as i32);
            }
            let [x, y, w, h] = trusted::pad_rect(11);
            self.tap_at(d, (x + w / 2) as i32, (y + h / 2) as i32);
            for _ in 0..20 {
                let r = d.call(self, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC, protocol::SYNC_FOCUSED));
                let _ = self.vsync(d);
                if r.value & protocol::ST_CHECKING == 0 { break; }
            }
            self.drain_vsync(d);
        }
        fn assert_camera_area_clean(&self, expected: u32, label: &str) {
            for y in 0..56u32 {
                for x in 328..392u32 {
                    assert_eq!(self.shown_pixel(x, y), expected, "{label}: cutout ({x},{y})");
                }
            }
        }
    }

    impl Hardware for LockBoard {
        fn classic_row(&mut self, _: u32, _: usize, _: &mut [u32; CLASSIC_W]) {}
        fn scanout(&mut self) -> &mut [u32] { &mut self.fb[self.fb_back & 1] }
        fn scanout_row(&mut self, y: usize) -> &[u32] {
            let at = y * W as usize;
            &self.fb[self.fb_front & 1][at..at + W as usize]
        }
        fn ticks(&mut self) -> u32 { self.clock }
        fn ticks_per_ms(&mut self) -> u32 { 1000 }
        fn open_surfaces(&self) -> usize { 3 }
        fn open_surface(&mut self, buf: usize) -> Option<&[u32]> { Some(&self.open[buf % 3]) }
        fn open_surface_rows(&mut self, buf: usize, _: u32, _: u32) -> Option<&[u32]> { Some(&self.open[buf % 3]) }
        fn open_rows(&mut self, buf: usize, r: Rect) {
            let dst = self.fb_back & 1;
            for y in r.y0..r.y1 {
                let a = (y * W + r.x0) as usize;
                let b = (y * W + r.x1) as usize;
                self.fb[dst][a..b].copy_from_slice(&self.open[buf % 3][a..b]);
            }
        }
        fn blit_open(&mut self, buf: usize, r: Rect) -> bool { self.open_rows(buf, r); true }
        fn glyph(&self, c: u8) -> Option<[u8; 5]> { (c != b' ').then_some([0x7f; 5]) }
        fn has_open_layer(&mut self) -> bool { true }
        fn open_layer_shadow_latched(&self) -> bool { true }
        fn open_layer_alpha(&self) -> bool { true }
        fn page_keeps(&mut self, keep: u8, white: u8) { self.page[0] = (keep, white); }
        fn layer_flip_waits(&self) -> bool { self.zc_pending.is_some() }
        fn set_overlay_height(&mut self, h: u32) { self.zc_dma_want_h = h.clamp(trusted::BAND_H, H); }
        fn overlay_height(&self) -> u32 { if self.zc_hw_active { self.zc_dma_hw_h } else { 0 } }
        fn open_layer(&mut self, rows: Option<Rect>, buf: usize) -> bool {
            match rows {
                Some(r) => {
                    let want = Some((r, buf % 3));
                    if !self.zc_hw_active || self.zc_target != want {
                        self.zc_target = want;
                        self.zc_dirty = true;
                    }
                    true
                }
                None => {
                    if self.zc_hw_active || self.zc_target.is_some() {
                        self.zc_target = None;
                        self.zc_dirty = true;
                    }
                    true
                }
            }
        }
        fn scanout_back(&self) -> usize { self.fb_back & 1 }
        fn overlay_known(&self) -> u32 { if self.zc_hw_active && self.zc_target.is_some() { self.alpha_clean_h[self.fb_back & 1] } else { 0 } }
        fn scanout_double_buffered(&self) -> bool { true }
        fn scanout_ready(&self) -> bool { self.fb_pending.is_none() }
        fn scanout_pair_ready(&self) -> bool { self.fb_pending.is_none() && self.zc_pending.is_none() }
        fn scanout_wrote(&mut self, r: Rect) {
            let r = r.intersect(&SCREEN);
            if r.is_empty() { return; }
            self.fb_stale[self.fb_back & 1].subtract(r);
            self.fb_stale[self.fb_front & 1].add(r);
            if self.zc_target.is_none() && r.y1 > trusted::BAND_H {
                self.alpha_clean_h[self.fb_back & 1] = 0;
            }
            self.fb_dirty = true;
        }
        fn scanout_replaced_overlay(&mut self, height: u32) {
            self.alpha_clean_h[self.fb_back & 1] = height;
            self.scanout_wrote(Rect::new(0, 0, W, height));
        }
        fn scanout_rewrites(&mut self, r: Rect) {
            if self.fb_pending.is_none() { self.fb_stale[self.fb_back & 1].subtract(r); }
        }
        fn scanout_sync_back(&mut self) {
            if self.fb_pending.is_some() { return; }
            let h = if self.zc_target.is_some() { self.zc_dma_want_h } else { H };
            self.sync_fb_back(h);
        }
        fn scanout_commit(&mut self) {
            let page = self.zc_hw_active && self.zc_target.is_some() && self.page[0] != self.page[1];
            if !self.fb_dirty && !self.zc_dirty && (self.zc_target.is_none() || self.zc_dma_want_h == self.zc_dma_hw_h) && !page {
                return;
            }
            let (front, back) = (self.fb_front & 1, self.fb_back & 1);
            if let Some((_, open_buf)) = self.zc_target {
                let dma_h = self.zc_dma_want_h.clamp(trusted::BAND_H, H);
                if !self.zc_hw_active {
                    if self.fb_pending.is_some() || self.zc_pending.is_some() { return; }
                    let fb_update = self.fb_dirty;
                    if fb_update { self.sync_fb_back(dma_h); self.fb_dirty = false; }
                    self.zc_dirty = false;
                    self.zc_hw_active = true;
                    self.page[1] = self.page[0];
                    self.zc_dma_hw_h = dma_h;
                    self.zc_pending = Some((open_buf % 3, self.clock));
                    if fb_update { self.fb_pending = Some((back, self.clock)); }
                    return;
                }
                let do_zc = self.zc_dirty && self.zc_pending.is_none();
                let do_fb = (self.fb_dirty || dma_h != self.zc_dma_hw_h) && self.fb_pending.is_none();
                if page && (do_fb || !self.fb_dirty && self.fb_pending.is_none()) { self.page[1] = self.page[0]; }
                if do_zc {
                    self.zc_dirty = false;
                    self.zc_pending = Some((open_buf % 3, self.clock));
                }
                if do_fb {
                    let target_fb = if self.fb_dirty { self.sync_fb_back(dma_h); self.fb_dirty = false; back } else { front };
                    self.zc_dma_hw_h = dma_h;
                    self.fb_pending = Some((target_fb, self.clock));
                }
                return;
            }
            if self.fb_pending.is_some() || self.zc_pending.is_some() { return; }
            self.sync_fb_back(H);
            self.fb_dirty = false;
            self.zc_dirty = false;
            self.zc_hw_active = false;
            self.page[1] = (255, 0);
            self.zc_dma_hw_h = 0;
            self.fb_pending = Some((back, self.clock));
        }
        fn scanout_poll_hw(&mut self) -> Option<usize> { None }
    }

    impl server::Board for LockBoard {
        fn now_ns(&mut self) -> u64 { self.now }
        fn ring_live(&mut self) -> bool { false }
        fn ring_next(&mut self) -> Option<(i32, i32, bool)> { None }
        fn sample(&mut self) -> Option<(i32, i32, bool)> { self.next_tap }
        fn key_window(&mut self) -> &mut [u8] { &mut self.key_win }
        fn key_send(&mut self, len: usize) -> u32 {
            let Some((r, parts)) = server::vfsproto::decode(&self.key_win, len) else { return protocol::INVALID; };
            let (a, b) = parts[3];
            let data = self.key_win[a..b].to_vec();
            let mut state = server::vfsproto::OPEN;
            if r.op == server::vfsproto::UNLOCK {
                match (self.pin, data.get(server::vfsproto::ENTROPY..server::vfsproto::ENTROPY + 32)) {
                    (Some(_), None) => state = server::vfsproto::LOCKED,
                    (Some((want, _, _)), Some(secret)) => {
                        self.pin_failures += 1;
                        if secret == want { self.pin_failures = 0; } else { state = server::vfsproto::WRONG; }
                    }
                    (None, _) => {}
                }
            } else if r.op == server::vfsproto::SETPIN {
                let rest = &data[server::vfsproto::ENTROPY..];
                let flags = server::vfsproto::le32(rest, 0);
                self.pin = (flags & server::vfsproto::KEY_NEW != 0).then(|| {
                    (rest[56..88].try_into().unwrap(), rest[8..24].try_into().unwrap(), server::vfsproto::le32(rest, 4))
                });
            }
            self.key_win[..len].fill(0);
            let (pin_set, salt, iterations) = match self.pin {
                Some((_, s, n)) => (true, s, n),
                None => (false, [0; 16], 0),
            };
            let info = server::vfsproto::KeyInfo {
                state, pin_set, alnum: false, formatted: false, seal: 0,
                failures: self.pin_failures, iterations, wait: 0, salt, usb: false, screen: false, finger: false,
            };
            info.encode(&mut self.key_win[server::vfsproto::REPLY..server::vfsproto::REPLY + server::vfsproto::KEYINFO]);
            server::vfsproto::reply(&mut self.key_win, 0, 0, state, server::vfsproto::KEYINFO, false);
            protocol::OK
        }
        fn kdf_iterations(&mut self) -> u32 { 1 }
    }

    let open = server::OPEN;
    let status0: u32 = (1 << 31) | 91 | (1 << 16) | (1 << 17) | (88 << 18);
    let mut b = LockBoard::new();
    let mut d = server::Display::new();

    // 1. Set test passcode "1357".
    let mut sync_msg = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SYNC,
        protocol::SYNC_FOCUSED | protocol::SYNC_APP);
    sync_msg.put_text(b"Arrakis");
    sync_msg.data[24..28].copy_from_slice(&status0.to_le_bytes());
    sync_msg.tail[7] = (cfg!(band_over_app) as u8) << 1;
    assert_eq!(d.call(&mut b, open, sync_msg).op, protocol::OK);
    b.drain_vsync(&mut d);
    let mut pass = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PASSCODE, 1);
    pass.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 5 + 3));
    assert_eq!(d.call(&mut b, open, pass).op, protocol::OK);
    b.drain_vsync(&mut d);
    b.enter_pin(&mut d, open, "1357");
    b.enter_pin(&mut d, open, "1357");
    assert_ne!(d.state(&mut b) & protocol::ST_PIN_SET, 0);

    // 2. Run 3-surface full-screen Vulkan game on light surface, verify status icons & clean cutout.
    assert_eq!(d.call(&mut b, open, sync_msg).op, protocol::OK);
    b.open[2].fill(0xffff_ffff);
    let mut show = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_SHOW, 0);
    show.arg = (H << 16) | W;
    show.data[0] = 2;
    show.data[1] = 1;
    assert_eq!(d.call(&mut b, open, show).op, protocol::OK);
    b.drain_vsync(&mut d);
    assert!(b.zc_hw_active && b.zc_vig0_buf == 2);
    b.assert_camera_area_clean(if cfg!(band_over_app) { 0xffff_ffff } else { ui::BAND_BG }, "active game");
    let left_ink = (16..52).flat_map(|y| (24..140).map(move |x| (x, y)))
        .filter(|&(x, y)| ui::luma(b.shown_pixel(x, y)) < 80).count();
    let right_ink = (16..52).flat_map(|y| (580..690).map(move |x| (x, y)))
        .filter(|&(x, y)| ui::luma(b.shown_pixel(x, y)) < 80).count();
    assert!(left_ink > 40 && right_ink > 40, "status icons visible in left/right ears ({left_ink}, {right_ink})");

    // 3. Lock via POWER 1 -> wake -> verify VIG0 off, clean lock band, stale frame suppression, wrong PIN.
    assert_eq!(d.call(&mut b, server::RUNTIME_BADGE, protocol::Message::new(protocol::EXECUTE, protocol::POWER, 1)).op, protocol::OK);
    b.drain_vsync(&mut d);
    assert_eq!(d.call(&mut b, open, sync_msg).op, protocol::OK);
    b.drain_vsync(&mut d);
    assert!(!b.zc_hw_active && (d.state(&mut b) & protocol::ST_LOCKED) != 0);
    b.assert_camera_area_clean(if cfg!(band_over_app) { ISLAND } else { ui::ACCENT }, "lock screen band");
    b.open[0].fill(0xffe0_1020);
    show.data[0] = 0;
    assert_eq!(d.call(&mut b, open, show).op, protocol::BUSY, "stale game present refused while locked");
    assert_ne!(b.shown_pixel(360, 800), 0xffe0_1020);
    b.enter_pin(&mut d, open, "0000");
    assert_ne!(d.state(&mut b) & protocol::ST_LOCKED, 0, "wrong PIN keeps device locked");

    // 4. Unlock -> VIG0 + DMA0 restored cleanly, status icons & clean cutout intact, game + touch resume.
    b.enter_pin(&mut d, open, "1357");
    assert_eq!(d.state(&mut b) & protocol::ST_LOCKED, 0);
    assert_eq!(d.call(&mut b, open, sync_msg).op, protocol::OK);
    b.rests(&mut d);
    b.open[1].fill(0xff33_7799);
    show.data[0] = 1;
    assert_eq!(d.call(&mut b, open, show).op, protocol::OK);
    b.drain_vsync(&mut d);
    assert!(b.zc_hw_active && b.zc_vig0_buf == 1);
    assert_eq!(b.shown_pixel(360, 800), 0xff33_7799, "game resumed rendering after unlock");
    b.assert_camera_area_clean(if cfg!(band_over_app) { 0xff33_7799 } else { ui::BAND_BG }, "post-unlock game");
    b.next_tap = Some((360, 800, true));
    let t = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH, protocol::TOUCH_SAMPLE));
    assert_eq!(t.op, protocol::OK);
    assert_eq!(t.arg, 1, "resumed game receives touch after unlock");
    b.next_tap = Some((360, 800, false));
    let _ = d.call(&mut b, open, protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_TOUCH, protocol::TOUCH_SAMPLE));
    b.next_tap = None;

    // 5. Post-unlock permission prompt -> clean cutout, normal tap answers & resumes game cleanly.
    let mut ask = protocol::Message::new(protocol::EXECUTE, protocol::SCREEN_PROMPT, trusted::CAP_CAMERA).with_arg(601);
    ask.put_text(b"Arrakis");
    assert_eq!(d.call(&mut b, open, ask).op, protocol::OK);
    for _ in 0..45 {
        b.now += 17_000_000;
        b.clock += 17;
        d.tick(&mut b);
        let _ = b.vsync(&mut d);
    }
    b.drain_vsync(&mut d);
    let prompt_cutout = if cfg!(band_over_app) { ISLAND } else { ui::ACCENT };
    b.assert_camera_area_clean(prompt_cutout, "post-unlock prompt");
    let [ax, ay, aw, ah] = if cfg!(band_over_app) { trusted::studio_rect(trusted::ALLOW, d.ui.studio_y) } else { trusted::prompt_rect(trusted::ALLOW) };
    b.tap_at(&mut d, (ax + aw / 2) as i32, (ay + ah / 2) as i32);
    let ans = d.call(&mut b, open, sync_msg);
    assert_eq!(ans.arg & (protocol::EV_ANSWER | protocol::EV_ALLOW), protocol::EV_ANSWER | protocol::EV_ALLOW);
    for _ in 0..45 {
        b.now += 17_000_000;
        b.clock += 17;
        d.tick(&mut b);
        let _ = b.vsync(&mut d);
    }
    b.drain_vsync(&mut d);
    assert_eq!(d.ui.mode(), trusted::Mode::App);
    assert!(b.zc_hw_active, "VIG0 restored after post-unlock prompt");
    b.open[0].fill(0xff44_88aa);
    show.data[0] = 0;
    assert_eq!(d.call(&mut b, open, show).op, protocol::OK);
    b.drain_vsync(&mut d);
    assert_eq!(b.shown_pixel(360, 800), 0xff44_88aa, "game resumed after post-unlock prompt");
    b.assert_camera_area_clean(if cfg!(band_over_app) { 0xff44_88aa } else { ui::BAND_BG }, "post-prompt game");
}

/// Over the lock and the pad the point says what is on, and no more: the microphone, the camera, the seen screen, and no other bit there ever was (USB access had one until 25 December).
#[cfg(band_over_app)]
#[test]
fn over_the_lock_the_point_tells_the_truth() {
    for indicators in 0..16u32 {
        for mode in [trusted::Mode::Lock, trusted::Mode::Entry] {
            let mut hw = Fake::new();
            let mut pen = ui::Pen::new(&mut hw, Rect::new(0, 0, W, trusted::BAND_H));
            ui::band_system(&mut pen, mode, indicators, 0, true);
            let at = |x: u32| hw.screen[(44 * W + x) as usize];
            assert_eq!(at(400) == 0xffff_ffff && at(392) == 0xff00_0000, indicators & 7 != 0, "{indicators}");
        }
    }
}

/// A question, the pad and the lock over a page that stays on a plane of its own (plane.rs).
#[cfg(all(test, band_over_app))]
#[path = "on_plane.rs"]
mod on_plane;
