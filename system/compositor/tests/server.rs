//! Display's requests (server.rs) over a fake board: the Open Runtime's
//! surface reaching the screen only below the band, never under system UI;
//! the band and the lock screen out of its reach; touches routed to the lock
//! screen, the pad and the prompts before the Open Runtime sees any; the
//! passcode checked against a model of Storage's key block through the
//! window. tests/integration runs the same server against the shipped Storage.
use crate::display::{Hardware, CLASSIC_W, PIXELS, TAIL_WORDS};
use crate::protocol::*;
use crate::scene::{Rect, H, W};
use crate::server::{self, vfsproto, Board, Display, OPEN, RUNTIME_BADGE};
use crate::trusted::{self, kdf, Mode, BAND_H};
use crate::ui;
use std::collections::VecDeque;

const N: u32 = 1000;

/// Storage's key block as a model, answering through the window as
/// mount.rs does (vfsproto.rs requests, a KeyInfo in the reply).
#[derive(Default)]
struct KeyBlock {
    pin: Option<([u8; 32], [u8; 16], u32, bool)>,
    failures: u32,
    requests: Vec<(u32, usize)>,
}

struct Phone {
    screen: Vec<u32>,
    surface: Vec<u32>,
    now: u64,
    ring: VecDeque<(i32, i32, bool)>,
    ring_live: bool,
    /// The controller's state, as Touch would sample it.
    finger: Option<(i32, i32)>,
    window: Vec<u8>,
    keys: KeyBlock,
    /// Storage has no disk at all.
    no_disk: bool,
    /// The board has the hardware layer (planes.rs), and the rows it shows
    /// the surface on now; the surface's rows cleaned for it.
    layer_capable: bool,
    layer: Option<Rect>,
    cleaned_open: Vec<Rect>,
    layer_switches: u32,
}

impl Phone {
    fn new() -> Phone {
        Phone { screen: vec![0; PIXELS + TAIL_WORDS], surface: vec![0; PIXELS], now: 1_000_000_000, ring: VecDeque::new(), ring_live: false, finger: None, window: vec![0; 4096], keys: KeyBlock::default(), no_disk: false, layer_capable: false, layer: None, cleaned_open: Vec::new(), layer_switches: 0 }
    }
    /// What the panel shows at (x, y): scanout, or the surface where the
    /// hardware layer is on.
    fn pixel(&self, x: u32, y: u32) -> u32 {
        match self.layer {
            Some(r) if r.contains(x as i32, y as i32) => self.surface[(y * W + x) as usize],
            _ => self.screen[(y * W + x) as usize],
        }
    }
    /// Every pixel the panel shows.
    fn panel(&self) -> Vec<u32> {
        (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).map(|(x, y)| self.pixel(x, y)).collect()
    }
}

impl Hardware for Phone {
    fn classic_row(&mut self, _client: u32, _y: usize, out: &mut [u32; CLASSIC_W]) {
        out.fill(0xff00_ff00);
    }
    fn scanout(&mut self) -> &mut [u32] {
        &mut self.screen
    }
    fn ticks(&mut self) -> u32 {
        (self.now / 1000) as u32
    }
    fn ticks_per_ms(&mut self) -> u32 {
        1000
    }
    fn open_rows(&mut self, r: Rect) {
        for y in r.y0..r.y1 {
            let (a, b) = ((y * W + r.x0) as usize, (y * W + r.x1) as usize);
            self.screen[a..b].copy_from_slice(&self.surface[a..b]);
        }
    }
    fn glyph(&self, c: u8) -> Option<[u8; 5]> {
        // Every character a solid block: text shows where it is drawn.
        (c != b' ').then_some([0x7f; 5])
    }
    fn has_open_layer(&mut self) -> bool {
        self.layer_capable
    }
    fn open_layer(&mut self, rows: Option<Rect>) -> bool {
        assert!(self.layer_capable, "a layer asked of a board without one");
        self.layer = rows;
        self.layer_switches += 1;
        true
    }
    fn clean_open(&mut self, r: Rect) {
        self.cleaned_open.push(r);
    }
}

impl Board for Phone {
    fn now_ns(&mut self) -> u64 {
        self.now
    }
    fn ring_next(&mut self) -> Option<(i32, i32, bool)> {
        self.ring.pop_front()
    }
    fn ring_live(&mut self) -> bool {
        self.ring_live
    }
    fn sample(&mut self) -> Option<(i32, i32, bool)> {
        Some(match self.finger {
            Some((x, y)) => (x, y, true),
            None => (0, 0, false),
        })
    }
    fn key_window(&mut self) -> &mut [u8] {
        &mut self.window
    }
    fn key_send(&mut self, len: usize) -> u32 {
        if self.no_disk {
            return OFFLINE;
        }
        let Some((r, parts)) = vfsproto::decode(&self.window, len) else { return INVALID };
        let (a, b) = parts[3];
        let data = self.window[a..b].to_vec();
        self.keys.requests.push((r.op, b - a));
        let k = &mut self.keys;
        let mut state = vfsproto::OPEN;
        if r.op == vfsproto::UNLOCK {
            match (k.pin, data.get(vfsproto::ENTROPY..vfsproto::ENTROPY + 32)) {
                (Some(_), None) => state = vfsproto::LOCKED,
                (Some((want, ..)), Some(secret)) => {
                    k.failures += 1;
                    if secret == want {
                        k.failures = 0;
                    } else {
                        state = vfsproto::WRONG;
                    }
                }
                (None, _) => {}
            }
        } else if r.op == vfsproto::SETPIN {
            let rest = &data[vfsproto::ENTROPY..];
            let flags = vfsproto::le32(rest, 0);
            if let Some((want, ..)) = k.pin {
                if &rest[24..56] != want.as_slice() {
                    state = vfsproto::WRONG;
                }
            }
            if state == vfsproto::OPEN {
                k.pin = (flags & vfsproto::KEY_NEW != 0).then(|| {
                    (rest[56..88].try_into().unwrap(), rest[8..24].try_into().unwrap(), vfsproto::le32(rest, 4), flags & vfsproto::KEY_ALNUM != 0)
                });
            }
        }
        self.window[..len].fill(0);
        let (pin_set, salt, iterations, alnum) = match k.pin {
            Some((_, salt, n, a)) => (true, salt, n, a),
            None => (false, [0; 16], 0, false),
        };
        let info = vfsproto::KeyInfo { state, pin_set, alnum, formatted: false, seal: 0, failures: k.failures, iterations, wait: trusted::backoff_secs(k.failures) as u32, salt };
        info.encode(&mut self.window[vfsproto::REPLY..vfsproto::REPLY + vfsproto::KEYINFO]);
        vfsproto::reply(&mut self.window, 0, 0, state, vfsproto::KEYINFO, false);
        OK
    }
    fn kdf_iterations(&mut self) -> u32 {
        N
    }
}

fn sync(d: &mut Display, p: &mut Phone, flags: u32, title: &str) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, flags);
    m.put_text(title.as_bytes());
    d.call(p, OPEN, m)
}
fn show(d: &mut Display, p: &mut Phone, r: Rect) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, r.x0 | r.y0 << 16);
    m.arg = r.x1 | r.y1 << 16;
    d.call(p, OPEN, m)
}
/// The touches Display hands the Open Runtime after the controller says (x, y, down).
fn finger(d: &mut Display, p: &mut Phone, x: i32, y: i32, down: bool) -> Vec<(i32, i32, bool)> {
    p.finger = down.then_some((x, y));
    let r = d.call(p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, TOUCH_SAMPLE));
    let t = r.text();
    (0..r.arg as usize).map(|k| (u16::from_le_bytes([t[k * 6], t[k * 6 + 1]]) as i32, u16::from_le_bytes([t[k * 6 + 2], t[k * 6 + 3]]) as i32, t[k * 6 + 4] != 0)).collect()
}
fn tap(d: &mut Display, p: &mut Phone, x: i32, y: i32) -> Vec<(i32, i32, bool)> {
    p.now += 800_000_000;
    let mut got = finger(d, p, x, y, true);
    p.now += 100_000_000;
    got.extend(finger(d, p, x, y, false));
    got
}
fn key(d: &mut Display, p: &mut Phone, n: usize) {
    let [x, y, w, h] = trusted::pad_rect(n);
    assert!(tap(d, p, (x + w / 2) as i32, (y + h / 2) as i32).is_empty(), "a key of the pad reached the Open Runtime");
}
/// Digits on the pad, then OK, then the check runs (each SYNC a slice).
fn enter(d: &mut Display, p: &mut Phone, code: &str) -> u32 {
    for c in code.bytes() {
        key(d, p, if c == b'0' { 10 } else { (c - b'1') as usize });
    }
    key(d, p, 11);
    let mut events = 0;
    for _ in 0..100 {
        let r = sync(d, p, SYNC_FOCUSED, "");
        events |= r.arg;
        if r.value & ST_CHECKING == 0 {
            break;
        }
    }
    events
}
fn mode(d: &mut Display, p: &mut Phone) -> Mode {
    Mode::from(d.state(p) & SCREEN_MODE)
}
/// A phone whose key block has `pin`, its Display up and the Open Runtime in front.
fn phone(pin: Option<&str>) -> (Display, Phone) {
    phone_with(pin, false)
}
/// The same, on a board with the hardware layer (`layer`) or without.
fn phone_with(pin: Option<&str>, layer: bool) -> (Display, Phone) {
    let mut p = Phone::new();
    p.layer_capable = layer;
    if let Some(pin) = pin {
        let salt = [9u8; 16];
        p.keys.pin = Some((kdf::pbkdf2(pin.as_bytes(), &salt, N), salt, N, false));
    }
    p.surface.iter_mut().enumerate().for_each(|(i, px)| *px = 0xff10_0000 | i as u32 & 0xffff);
    let mut d = Display::new();
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "NOTES");
    (d, p)
}

#[test]
fn the_open_runtimes_surface_is_shown_below_the_band_only() {
    the_open_runtimes_surface_is_shown_below_the_band_only_on(false)
}
#[test]
fn the_open_runtimes_surface_is_shown_below_the_band_only_with_the_hardware_layer() {
    the_open_runtimes_surface_is_shown_below_the_band_only_on(true)
}
fn the_open_runtimes_surface_is_shown_below_the_band_only_on(layer: bool) {
    let (mut d, mut p) = phone_with(None, layer);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // Coming to the front composed its surface below the band, and the band is Display's.
    assert_eq!(p.pixel(360, 800), p.surface[(800 * W + 360) as usize]);
    assert!((0..BAND_H).all(|y| (0..W).all(|x| p.pixel(x, y) == ui::BAND_BG || p.pixel(x, y) == ui::INK)));
    // It draws everywhere, the band rows included, and names them all.
    p.surface.fill(0xffe0_1020);
    for r in [Rect::new(0, 0, W, H), Rect::new(0, 0, W, BAND_H), Rect::new(100, 10, 300, 200), Rect::new(0, 1599, 720, 1600)] {
        let a = show(&mut d, &mut p, r);
        assert_eq!(a.op, OK);
    }
    assert!((BAND_H..H).all(|y| p.pixel(5, y) == 0xffe0_1020), "its rows are shown");
    assert!(!(0..BAND_H).any(|y| (0..W).any(|x| p.pixel(x, y) == 0xffe0_1020)), "its pixels reached the band");
    // Out of the surface, it is refused whole; not in front, nothing is shown.
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, 721, 10)).op, INVALID);
    sync(&mut d, &mut p, 0, "");
    p.surface.fill(0xff33_3333);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, DENIED);
    assert_eq!(p.pixel(5, 800), 0xffe0_1020);
}

#[test]
fn the_rows_shown_are_cleaned_and_timed() {
    let (mut d, mut p) = phone(None);
    let frames = d.comp.budget.frames;
    p.now += 5;
    let a = show(&mut d, &mut p, Rect::new(0, 600, W, 700));
    assert_eq!(a.op, OK);
    assert_eq!(d.comp.budget.frames, frames + 1);
    assert_eq!(p.screen[PIXELS], 0x5452_4944, "the viewer is told which rows changed");
    assert_eq!(p.screen[PIXELS + crate::display::STATS_AT], crate::scene::STATS_MAGIC);
}

#[test]
fn the_lock_screen_is_displays_and_takes_every_touch() {
    the_lock_screen_is_displays_and_takes_every_touch_on(false)
}
#[test]
fn the_lock_screen_is_displays_and_takes_every_touch_with_the_hardware_layer() {
    the_lock_screen_is_displays_and_takes_every_touch_on(true)
}
fn the_lock_screen_is_displays_and_takes_every_touch_on(layer: bool) {
    let (mut d, mut p) = phone_with(Some("1357"), layer);
    // Display read the key block at the first call: locked before anything shows.
    assert_eq!(p.keys.requests[0], (vfsproto::UNLOCK, vfsproto::ENTROPY), "the boot's UNLOCK, with no secret");
    let st = d.state(&mut p);
    assert!(st & ST_LOCKED != 0 && st & ST_OPENED == 0 && mode(&mut d, &mut p) == Mode::Lock);
    // The band says VIOLET SYSTEM, the pad is drawn, and the surface is nowhere.
    assert_eq!(p.pixel(2, 2), ui::ACCENT);
    assert_eq!(p.pixel(45, 805), ui::PANEL);
    let secret_px = 0xffe0_1020;
    p.surface.fill(secret_px);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
    assert!(!p.panel().contains(&secret_px), "the Open Runtime drew over the lock screen");
    // Wherever the finger lands, the Open Runtime gets nothing.
    for (x, y) in [(360, 10), (360, 400), (140, 870), (700, 1590)] {
        assert!(tap(&mut d, &mut p, x, y).is_empty(), "a touch at {x},{y} reached the Open Runtime");
    }
    // A wrong passcode is checked by the key block and counted there.
    assert_eq!(enter(&mut d, &mut p, "0000") & EV_WRONG, EV_WRONG);
    assert!(d.state(&mut p) & ST_LOCKED != 0);
    assert_eq!(p.keys.failures, 1);
    // The passcode went to Storage as a secret (never the digits), from Display.
    assert!(p.keys.requests.iter().any(|&(op, n)| op == vfsproto::UNLOCK && n == vfsproto::ENTROPY + 32));
    // The right one opens the volume: the Open Runtime is told to load /data.
    assert_eq!(enter(&mut d, &mut p, "1357") & EV_OPENED, EV_OPENED);
    let st = d.state(&mut p);
    assert!(st & ST_LOCKED == 0 && st & ST_OPENED != 0 && mode(&mut d, &mut p) == Mode::App);
    // Uncovered, its rows come back from the surface, and touches reach it again.
    assert_eq!(p.pixel(360, 800), secret_px);
    assert_eq!(p.pixel(2, 2), ui::BAND_BG);
    assert_eq!(tap(&mut d, &mut p, 360, 800), vec![(360, 800, true), (360, 800, false)]);
}

#[test]
fn touches_on_the_band_never_reach_the_open_runtime_and_holding_it_goes_home() {
    let (mut d, mut p) = phone(None);
    assert!(tap(&mut d, &mut p, 360, 10).is_empty());
    assert_eq!(tap(&mut d, &mut p, 360, BAND_H as i32), vec![(360, BAND_H as i32, true), (360, BAND_H as i32, false)]);
    // A gesture that starts on the band is the band's to the end, even on the app's rows.
    finger(&mut d, &mut p, 360, 5, true);
    assert!(finger(&mut d, &mut p, 360, 900, true).is_empty());
    p.now += 1_200_000_000;
    assert!(finger(&mut d, &mut p, 360, 900, false).is_empty());
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_HOME, EV_HOME);
    // A short press does not.
    finger(&mut d, &mut p, 360, 5, true);
    p.now += 100_000_000;
    finger(&mut d, &mut p, 360, 5, false);
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_HOME, 0);
}

#[test]
fn the_interrupt_ring_is_routed_too() {
    let (mut d, mut p) = phone(Some("2468"));
    p.ring_live = true;
    p.ring.extend([(140, 870, true), (140, 870, false)]);
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, 0));
    assert_eq!(r.arg, 0, "the lock screen's touches went to the Open Runtime");
    assert!(r.value & ST_RING != 0);
    assert!(p.ring.is_empty());
}

#[test]
fn a_prompt_owns_the_screen_and_only_the_users_answer_comes_back() {
    a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_on(false)
}
#[test]
fn a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_with_the_hardware_layer() {
    a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_on(true)
}
fn a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_on(layer: bool) {
    let (mut d, mut p) = phone_with(None, layer);
    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(321);
    m.put_text(b"RECORDER");
    m.tail[0] = 1;
    assert_eq!(d.call(&mut p, OPEN, m).op, OK);
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert_eq!(p.pixel(2, 2), ui::ACCENT);
    assert_eq!(p.pixel(50, trusted::PROMPT_Y + 20), ui::PANEL);
    // A capability no prompt asks for, or another app's while one is up, is refused.
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PROMPT, 1 << 3).with_arg(5)).op, DENIED);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_NET).with_arg(5)).op, DENIED);
    p.surface.fill(0xffe0_1020);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
    // A tap the instant it appears answers nothing (the quiet interval).
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    let (ax, ay) = ((x + w / 2) as i32, (y + h / 2) as i32);
    assert!(finger(&mut d, &mut p, ax, ay, true).is_empty());
    assert!(finger(&mut d, &mut p, ax, ay, false).is_empty());
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_ANSWER, 0);
    // After it, the user's tap is the answer, with the pid it was for.
    assert!(tap(&mut d, &mut p, ax, ay).is_empty());
    let r = sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert_eq!(r.arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER | EV_ALLOW);
    assert_eq!(u32::from_le_bytes(r.data[..4].try_into().unwrap()), 321);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // No prompt while locked.
    let (mut d, mut p) = phone_with(Some("1111"), layer);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(3)).op, DENIED);
}

#[test]
fn settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks() {
    settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_on(false)
}
#[test]
fn settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_with_the_hardware_layer() {
    settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_on(true)
}
fn settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_on(layer: bool) {
    let (mut d, mut p) = phone_with(None, layer);
    let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
    m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
    let r = d.call(&mut p, OPEN, m);
    assert_eq!((r.op, r.arg), (OK, N));
    assert_eq!(mode(&mut d, &mut p), Mode::Entry);
    enter(&mut d, &mut p, "4826");
    let ev = enter(&mut d, &mut p, "4826");
    assert_eq!(ev & EV_CHANGED, EV_CHANGED);
    assert!(d.state(&mut p) & ST_PIN_SET != 0 && p.keys.pin.is_some());
    // Runtime's worker blanks the screen before sleep: that locks.
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
    assert!(d.state(&mut p) & ST_LOCKED != 0);
    assert!(p.panel().iter().all(|&px| px == 0), "the blank");
    // Back on, the lock screen is what shows.
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "NOTES");
    assert_eq!(p.pixel(45, 805), ui::PANEL);
    // An all-zero salt (no random generator) is refused.
    let (mut d, mut p) = phone_with(None, layer);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PASSCODE, 1)).op, INVALID);
}

#[test]
fn nobody_else_may_call_display_as_the_open_runtime() {
    let (mut d, mut p) = phone(Some("1357"));
    // Built-in apps reach Display only through Runtime's worker, whose
    // badge never carries the Open Runtime's requests.
    for badge in [0, 1, 9, 22, 25] {
        assert_eq!(d.call(&mut p, badge, Message::new(EXECUTE, SCREEN_LOCK, 0)).op, DENIED);
    }
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, SCREEN_SHOW, 0)).op, INVALID);
}

#[test]
fn no_disk_means_nothing_was_kept() {
    let mut p = Phone::new();
    p.no_disk = true;
    let mut d = Display::new();
    let st = sync(&mut d, &mut p, SYNC_FOCUSED, "").value;
    assert!(st & ST_OPENED != 0 && st & ST_LOCKED == 0);
    let _ = server::key_call(&mut p, vfsproto::UNLOCK, &[0; vfsproto::ENTROPY]);
}

/// A key of the pad pressed and lifted through Touch's ring, with nothing
/// from the Open Runtime: Display reads it on Touch's signal.
fn ring_key(d: &mut Display, p: &mut Phone, n: usize) {
    let [x, y, w, h] = trusted::pad_rect(n);
    let (x, y) = ((x + w / 2) as i32, (y + h / 2) as i32);
    p.now += 800_000_000;
    p.ring.push_back((x, y, true));
    assert!(!d.touch_arrived(p), "the Open Runtime was woken for a key of the lock screen");
    assert_eq!(d.state(p) & ST_DOWN, 0, "the Open Runtime was told a key is held");
    p.now += 100_000_000;
    p.ring.push_back((x, y, false));
    assert!(!d.touch_arrived(p));
}

#[test]
fn the_lock_screen_works_with_no_call_from_the_open_runtime() {
    let (mut d, mut p) = phone(Some("2468"));
    p.ring_live = true;
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    // Display passes on its own while the lock screen is up.
    assert_eq!(d.next_tick_ms(p.now, true), Some(250));
    assert_eq!(d.next_tick_ms(p.now, false), Some(16));
    for c in "2468".bytes() {
        ring_key(&mut d, &mut p, (c - b'1') as usize);
    }
    ring_key(&mut d, &mut p, 11);
    // The check runs in slices on Display's own passes (this clock stands
    // still within one, so the first may finish it).
    for _ in 0..100 {
        if d.state(&mut p) & ST_CHECKING == 0 {
            break;
        }
        assert_eq!(d.next_tick_ms(p.now, true), Some(8));
        p.now += 8_000_000;
        d.tick(&mut p);
    }
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // Open, a report is the Open Runtime's to ask for: it is woken, and
    // while its finger is down it is told so.
    p.ring.push_back((360, 800, true));
    assert!(d.touch_arrived(&mut p));
    assert_eq!(p.ring.len(), 1, "Display read the Open Runtime's touch itself");
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, 0));
    assert_eq!(r.arg, 1);
    assert!(r.value & ST_DOWN != 0);
}

#[test]
fn the_open_runtime_never_sees_a_finger_on_the_lock_screen() {
    let (mut d, mut p) = phone(Some("1357"));
    // Sampled the way QEMU's Touch is, and through the Open Runtime's own calls.
    p.finger = Some((140, 870));
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, TOUCH_SAMPLE));
    assert_eq!(r.arg, 0);
    assert_eq!(r.value & ST_DOWN, 0, "a key held on the lock screen showed in the state word");
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").value & ST_DOWN, 0);
    p.finger = None;
    d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, TOUCH_SAMPLE));
    // Display's own pass samples too, and says nothing either.
    p.now += 1_000_000_000;
    p.finger = Some((140, 870));
    d.tick(&mut p);
    assert_eq!(d.state(&mut p) & ST_DOWN, 0);
}

#[test]
fn the_idle_lock_does_not_wait_for_the_open_runtime() {
    let (mut d, mut p) = phone(Some("1357"));
    assert_eq!(enter(&mut d, &mut p, "1357") & EV_OPENED, EV_OPENED);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // Unlocked, Display's timer is set for the idle lock (a minute at most
    // at a time), and for just after it once it is near.
    assert_eq!(d.next_tick_ms(p.now, true), Some(60_001));
    let at = d.touched_ns + trusted::AUTO_LOCK_NS;
    assert_eq!(d.next_tick_ms(at - 2_000_000_000, true), Some(2_001));
    // A client that only presents, and never syncs, still meets it.
    p.now += trusted::AUTO_LOCK_NS + 1;
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 600, W, 700)).op, BUSY);
    assert!(d.state(&mut p) & ST_LOCKED != 0 && mode(&mut d, &mut p) == Mode::Lock);
    // And one that calls nothing at all: Display's own pass locks.
    let (mut d, mut p) = phone(Some("1357"));
    enter(&mut d, &mut p, "1357");
    assert!(d.state(&mut p) & ST_LOCKED == 0);
    p.now += trusted::AUTO_LOCK_NS + 1;
    d.tick(&mut p);
    assert!(d.state(&mut p) & ST_LOCKED != 0);
    assert_eq!(p.pixel(45, 805), ui::PANEL, "the lock screen is drawn");
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_IDLE, EV_IDLE, "the Open Runtime is told why");
}

#[test]
fn the_hardware_layer_shows_the_surface_below_the_band_without_a_copy() {
    let (mut d, mut p) = phone_with(None, true);
    assert_eq!(p.layer, Some(Rect::new(0, BAND_H, W, H)), "the layer is the client's rows, never the band's");
    assert_eq!(d.comp.layer, p.layer);
    p.surface.fill(0xffe0_1020);
    let before = p.screen.clone();
    p.cleaned_open.clear();
    let frames = d.comp.layer_frames;
    for r in [Rect::new(0, 0, W, H), Rect::new(100, 600, 300, 700)] {
        assert_eq!(show(&mut d, &mut p, r).op, OK);
    }
    assert_eq!(p.screen[..PIXELS], before[..PIXELS], "scanout was written for the client's rows");
    assert_eq!(d.comp.layer_frames, frames + 2);
    // Only the client's rows were cleaned for the panel, each one it named.
    assert_eq!(p.cleaned_open, vec![Rect::new(0, BAND_H, W, H), Rect::new(100, 600, 300, 700)]);
    assert!((BAND_H..H).all(|y| p.pixel(7, y) == 0xffe0_1020), "its rows are shown");
    assert!(!(0..BAND_H).any(|y| (0..W).any(|x| p.pixel(x, y) == 0xffe0_1020)), "its pixels reached the band");
}

#[test]
fn the_hardware_layer_goes_before_system_ui_is_shown_and_comes_back_after() {
    let (mut d, mut p) = phone_with(Some("1357"), true);
    let secret_px = 0xffe0_1020;
    p.surface.fill(secret_px);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    assert_eq!(p.layer, None, "the layer is on over the lock screen");
    for (x, y) in [(360, 10), (700, 1590)] {
        tap(&mut d, &mut p, x, y);
        assert_eq!(p.layer, None);
    }
    assert!(!p.panel().contains(&secret_px));
    assert_eq!(enter(&mut d, &mut p, "1357") & EV_OPENED, EV_OPENED);
    assert_eq!(p.layer, Some(Rect::new(0, BAND_H, W, H)));
    assert!(p.cleaned_open.contains(&Rect::new(0, BAND_H, W, H)), "the surface was not cleaned before the layer came on");
    assert_eq!(p.pixel(360, 800), secret_px);
    // A prompt: off while it is up, back after the answer.
    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(9);
    m.put_text(b"RECORDER");
    assert_eq!(d.call(&mut p, OPEN, m).op, OK);
    assert_eq!(p.layer, None);
    assert_eq!(p.pixel(50, trusted::PROMPT_Y + 20), ui::PANEL);
    // Around the box, the app's last frame, as without the layer: not what
    // scanout held from before the layer came on (the lock screen).
    for y in [BAND_H, trusted::PROMPT_Y - 40, trusted::PROMPT_Y + trusted::PROMPT_H + 10, H - 1] {
        assert_eq!(p.pixel(360, y), secret_px, "row {y} around the prompt");
    }
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    p.now += 2_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert_eq!(p.layer, Some(Rect::new(0, BAND_H, W, H)));
    // The screen going off: off, and the blank is what the panel shows.
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
    assert_eq!(p.layer, None);
    assert!(p.panel().iter().all(|&px| px == 0));
}

#[test]
fn around_a_prompt_the_panel_shows_the_same_with_the_hardware_layer_as_without() {
    let panel = |layer: bool| {
        let (mut d, mut p) = phone_with(Some("1357"), layer);
        enter(&mut d, &mut p, "1357");
        p.surface.fill(0xff11_2233);
        assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
        let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(9);
        m.put_text(b"RECORDER");
        assert_eq!(d.call(&mut p, OPEN, m).op, OK);
        assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
        assert_eq!(p.layer, None);
        p.panel()
    };
    let (copied, layered) = (panel(false), panel(true));
    assert_eq!(copied[(800 * W + 10) as usize], 0xff11_2233);
    assert!(copied == layered, "the prompt over an app looks different with the layer");
}

#[test]
fn the_idle_lock_hides_the_app_with_the_hardware_layer() {
    let (mut d, mut p) = phone_with(Some("1357"), true);
    let secret_px = 0xffe0_1020;
    p.surface.fill(secret_px);
    enter(&mut d, &mut p, "1357");
    assert!(p.layer.is_some());
    p.now += trusted::AUTO_LOCK_NS + 1;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    assert_eq!(p.layer, None);
    assert!(!p.panel().contains(&secret_px), "the app shows through the lock screen");
}

#[test]
fn a_built_in_app_turns_the_hardware_layer_off_before_it_is_drawn() {
    let (mut d, mut p) = phone_with(None, true);
    assert!(p.layer.is_some());
    // The launcher's present (app 1, rows 0..400 of its surface), through Runtime's worker.
    let r = d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, PRESENT, 1).with_arg(400));
    assert_eq!(r.op, OK);
    assert_eq!(p.layer, None);
    assert!(p.panel().iter().all(|&px| px == 0xff00_ff00), "the built-in app is not what the panel shows");
    // The Open Runtime no longer in front: its live surface is not shown either.
    let (mut d, mut p) = phone_with(None, true);
    p.surface.fill(0xff12_3456);
    sync(&mut d, &mut p, 0, "");
    assert_eq!(p.layer, None);
    p.surface.fill(0xff65_4321);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, DENIED);
    assert_eq!(p.pixel(5, 800), 0xff12_3456, "what it showed last stays, as without the layer");
}
