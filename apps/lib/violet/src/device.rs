//! /dev/violet/screen, events and sys.
use std::fs::File;
use std::io::Read;
use std::sync::mpsc;

#[cfg(not(all(target_os = "macos", violet_mac_host)))]
use std::fs::OpenOptions;
#[cfg(not(all(target_os = "macos", violet_mac_host)))]
use std::io::Write;
#[cfg(not(all(target_os = "macos", violet_mac_host)))]
use std::os::fd::AsRawFd;

#[cfg(not(all(target_os = "macos", violet_mac_host)))]
use crate::canvas::{Canvas, Rect};

#[cfg(all(target_os = "macos", violet_mac_host))]
#[path = "mac_host.rs"]
mod mac_host;
#[cfg(all(target_os = "macos", violet_mac_host))]
pub use mac_host::{events, sys, Screen};

pub const W: usize = 720;
pub const H: usize = 1600;

/// Snapshot returned by `SCREEN_IOC_VSYNC_INFO` (`0x5605`) or `SCREEN_IOC_WAIT_VSYNC`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VsyncInfo {
    pub seq: u32,
    pub period_us: u32,
    pub timestamp_us: u64,
}

/// Monotonic clock in microseconds (`CLOCK_MONOTONIC`, same epoch as `OpenRT` VSync timestamps).
pub fn monotonic_us() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    (ts.tv_sec.max(0) as u64) * 1_000_000 + (ts.tv_nsec.max(0) as u64) / 1000
}

/// The app's mapped BGRA8888 surface.
#[cfg(not(all(target_os = "macos", violet_mac_host)))]
pub struct Screen {
    file: File,
    pix: *mut u32,
    pacer: crate::frame::VsyncPacer,
    vsync_supported: Option<bool>,
    /// For a test: who sees what is shown.
    seen: Option<Seen>,
}
/// All of the memory, and which part of it is another.
#[cfg(not(all(target_os = "macos", violet_mac_host)))]
type Seen = Box<dyn FnMut(&[u32], Rect) + Send>;

// The mapping lasts as long as the process; the compositor thread owns the
// Screen it presents with.
#[cfg(not(all(target_os = "macos", violet_mac_host)))]
unsafe impl Send for Screen {}

#[cfg(not(all(target_os = "macos", violet_mac_host)))]
impl Screen {
    pub fn open() -> std::io::Result<Screen> {
        let file = OpenOptions::new().read(true).write(true).open("/dev/violet/screen")?;
        let mut info = [0u32; 6];
        // SCREEN_IOC_INFO: width, height, stride, format, buffers, buffer bytes.
        if unsafe { libc::ioctl(file.as_raw_fd(), 0x5601, info.as_mut_ptr()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                info[5] as usize,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        crate::frame::start_mark("screen");
        Ok(Screen { file, pix: map as *mut u32, pacer: crate::frame::VsyncPacer::new(), vsync_supported: None, seen: None })
    }

    /// For a test: a screen that is only memory, and `seen` sees what is shown on it. With `answers` an application's own loop runs on the host.
    #[doc(hidden)]
    pub fn of_memory(seen: impl FnMut(&[u32], Rect) + Send + 'static) -> std::io::Result<Screen> {
        let file = OpenOptions::new().read(true).write(true).open("/dev/null")?;
        let pix = vec![0xFF00_0000u32; W * H].leak().as_mut_ptr();
        Ok(Screen { file, pix, pacer: crate::frame::VsyncPacer::new(), vsync_supported: None, seen: Some(Box::new(seen)) })
    }

    /// A canvas that draws straight into the screen surface, so `show` has
    /// nothing to copy: only the rectangle is presented. Prefer it to
    /// `Canvas::new(W, H)` for the frame an app shows.
    pub fn canvas(&mut self) -> Canvas {
        unsafe { Canvas::from_raw(self.pix, W, H) }
    }

    /// Present a rectangle of the canvas: copied to the screen surface first
    /// unless the canvas is the surface itself (`Screen::canvas`).
    pub fn show(&mut self, c: &Canvas, r: Rect) {
        let r = r.intersect(Rect::new(0, 0, W as i32, H as i32));
        if r.is_empty() {
            return;
        }
        if c.pixels_ptr() != self.pix as *const u32 {
            for y in r.y0..r.y1 {
                let row = y as usize * W;
                let src = &c.px[row + r.x0 as usize..row + r.x1 as usize];
                unsafe {
                    std::ptr::copy_nonoverlapping(src.as_ptr(), self.pix.add(row + r.x0 as usize), src.len());
                }
            }
        }
        self.present(r);
    }

    /// Say that a rectangle of the surface is another one.
    fn present(&mut self, r: Rect) {
        if let Some(seen) = self.seen.as_mut() {
            seen(unsafe { std::slice::from_raw_parts(self.pix, W * H) }, r);
            return crate::frame::presented(None);
        }
        let before = self.vsync_info();
        let show_start_us = if before.is_some() { monotonic_us() } else { 0 };
        // PresentRect: x, y, width, height, buffer, flags.
        let words = [r.x0 as u32, r.y0 as u32, r.width() as u32, r.height() as u32, 0, 0];
        let mut bytes = [0u8; 24];
        for (i, w) in words.iter().enumerate() {
            bytes[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
        }
        self.pacer.began(crate::frame::began_us());
        let _ = self.file.write_all(&bytes);
        let mut next = None;
        if before.is_some() {
            let end_us = monotonic_us();
            if let Some(after) = self.vsync_info() {
                self.pacer.after_show(before, after, show_start_us, end_us);
                next = Some(self.pacer.next(after, monotonic_us()));
            }
        }
        crate::frame::presented(next);
        crate::frame::start_mark("first frame");
    }

    /// Non-blocking query of the current panel frame sequence, period in µs, and latest
    /// VSync start timestamp on `CLOCK_MONOTONIC` (`SCREEN_IOC_VSYNC_INFO`, `0x5605`).
    pub fn vsync_info(&mut self) -> Option<VsyncInfo> {
        if self.vsync_supported == Some(false) {
            return None;
        }
        let mut info = [0u32; 4];
        if unsafe { libc::ioctl(self.file.as_raw_fd(), 0x5605, info.as_mut_ptr()) } != 0 {
            if self.vsync_supported.is_none() {
                self.vsync_supported = Some(false);
            }
            return None;
        }
        self.vsync_supported = Some(true);
        let timestamp_us = u64::from(info[2]) | (u64::from(info[3]) << 32);
        if info[1] == 0 || timestamp_us == 0 {
            return None;
        }
        Some(VsyncInfo { seq: info[0], period_us: info[1], timestamp_us })
    }

    /// Mark the start of frame rendering so `VsyncPacer` measures total `draw + present` work.
    pub fn begin_frame(&mut self) {
        if self.vsync_supported != Some(false) {
            self.pacer.begin_draw(monotonic_us());
        }
    }

    /// Consume the currently due VSync slot when a paced frame skips `show()` (e.g. sub-pixel scroll).
    pub fn skip_frame(&mut self) {
        crate::frame::nothing_new();
        if self.vsync_supported != Some(false) {
            self.pacer.skip_frame(monotonic_us());
        }
    }

    /// Delay until the next hardware VSync minus the adaptive `draw + present` lead, or `None`
    /// when `SCREEN_IOC_VSYNC_INFO` is unavailable.
    pub fn vsync_due(&mut self) -> Option<std::time::Duration> {
        let info = self.vsync_info()?;
        Some(self.pacer.due(info, monotonic_us()))
    }

    /// Wait until the panel starts its next frame (SCREEN_IOC_WAIT_VSYNC);
    /// returns the frame's sequence number and period in microseconds.
    pub fn wait_vsync(&mut self) -> Option<(u32, u32)> {
        let mut info = [0u32; 4];
        if unsafe { libc::ioctl(self.file.as_raw_fd(), 0x5604, info.as_mut_ptr()) } != 0 {
            return None;
        }
        Some((info[0], info[1]))
    }

    pub fn show_all(&mut self, c: &Canvas) {
        self.show(c, Rect::new(0, 0, W as i32, H as i32));
    }
}

/// Event kinds from /dev/violet/events.
pub const TOUCH_DOWN: u16 = 1;
pub const TOUCH_MOVE: u16 = 2;
pub const TOUCH_UP: u16 = 3;
pub const KEY_DOWN: u16 = 4;
pub const KEY_UP: u16 = 5;
/// KEY_DOWN/KEY_UP code for the side capacitive fingerprint sensor button.
pub const KEY_FINGER: u16 = 5;
pub const JACK: u16 = 6;
pub const LIFECYCLE: u16 = 7;
/// A Bluetooth keyboard typed a character: `value` is it (runtime/open/bluetooth.rs).
pub const TEXT: u16 = 8;
/// A Bluetooth mouse moved: x and y, `code` the wheel, `value` the buttons.
pub const POINTER: u16 = 9;
/// Something was answered at the phone's top edge (`top::answers`); for the edge itself: there is news.
pub const TOP: u16 = 15;
/// Multi-touch contact slot events (`code` = tracking slot id, `x`/`y` = screen pixels,
/// `value` = active contact count in low byte).
pub const MT_DOWN: u16 = 10;
pub const MT_MOVE: u16 = 11;
pub const MT_UP: u16 = 12;
/// An advertised app operation is ready to take on the app event loop.
pub const APP_API: u16 = 13;
/// Media events go to a player that has opted in on its audio descriptor.
pub const MEDIA: u16 = 14;
pub const MEDIA_LOST: u16 = 0;
pub const MEDIA_VOLUME: u16 = 1;
pub const MEDIA_OUTPUT: u16 = 2;
pub const MEDIA_PLAY: u16 = 0x44;
pub const MEDIA_PAUSE: u16 = 0x46;
pub const MEDIA_NEXT: u16 = 0x4b;
pub const MEDIA_PREVIOUS: u16 = 0x4c;

/// Register with zero. On a deliberate resume pass MEDIA_LOST's value.
/// A stale token cannot restart playback after a second interruption.
pub fn media_controls(file: &File, token: i32) -> bool {
    use std::os::fd::AsRawFd;
    unsafe { libc::ioctl(file.as_raw_fd(), 0x5611, token as usize) == 0 }
}
/// Duck every other app's audio while this stream speaks (AUDIO_IOC_DUCK,
/// API level 2): `gain` 0..1 is the level the others are brought down to,
/// with a short ramp; 1.0 (or any value >= 1) lets them back up. The duck ends
/// by itself when the stream closes, and after 30 s unless asked again.
/// Older systems answer an error: play on without ducking.
pub fn duck(file: &File, gain: f32) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    if unsafe { libc::ioctl(file.as_raw_fd(), 0x5613, duck_arg(gain) as usize) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
/// AUDIO_IOC_DUCK's argument for `gain`: Q15, 32767 (and NaN) lets the others back up.
fn duck_arg(gain: f32) -> u32 {
    if gain < 1.0 { (gain.max(0.0) * 32767.0) as u32 } else { 32767 }
}
/// KEY_DOWN codes of a Bluetooth keyboard: KEY_HID | its HID usage.
pub const KEY_HID: u16 = 0x100;
pub const KEY_ENTER: u16 = KEY_HID | 0x28;
pub const KEY_BACKSPACE: u16 = KEY_HID | 0x2a;
/// Lifecycle values.
pub const FOCUS_GAINED: i32 = 1;
/// Its `code` for an application that is in front already: only the look is another one.
pub const LOOKS: u16 = 3;
pub const FOCUS_LOST: i32 = 2;
pub const QUIT: i32 = 3;
/// Memory is low: free caches and buffers (sent once to apps behind the front one).
pub const LOW_MEMORY: i32 = 4;
/// Refresh the installed app list after a successful installation or removal.
pub const APPS_CHANGED: i32 = 5;
/// Display has applied a new Faceplate appearance, one that another application chose. This does not change focus. Home hears it when it
/// may draw itself anew, and those behind it whose pages wear the look after that (runtime/open/turning.rs), so that they stand in the
/// new look before they are seen again.
pub const CONFIG_CHANGED: i32 = 7;
/// For Home: its search is wanted (the field in what is pulled down from the phone's top edge was touched).
pub const SEARCH: i32 = 8;

#[derive(Clone, Copy, Debug)]
pub struct Event {
    /// When the touch was sampled (the runtime's monotonic clock, microseconds): for a finger's
    /// speed, which needs the times the samples were taken, not the times they were handled.
    /// 0 for events made in the application.
    pub t_us: u64,
    pub kind: u16,
    pub code: u16,
    pub x: i32,
    pub y: i32,
    pub value: i32,
}

impl Event {
    pub fn focus_gained(&self) -> bool {
        self.kind == LIFECYCLE && self.value == FOCUS_GAINED
    }
    /// Another application is in front now.
    pub fn focus_lost(&self) -> bool {
        self.kind == LIFECYCLE && self.value == FOCUS_LOST
    }
    pub fn config_changed(&self) -> bool {
        self.kind == LIFECYCLE && self.value == CONFIG_CHANGED
    }
    /// Only the look is another one: in front (which reads as `focus_gained`, too) or behind another application. The page as it was stands on
    /// the glass until a whole one in the new look is handed over, and goes into that (runtime/open/turn.rs): there is no haste, and nothing to fade.
    pub fn look_changed(&self) -> bool {
        self.config_changed() || self.focus_gained() && self.code == LOOKS
    }
    pub fn low_memory(&self) -> bool {
        self.kind == LIFECYCLE && self.value == LOW_MEMORY
    }
}

/// Events from /dev/violet/events, read on their own thread.
pub type Events = mpsc::Receiver<Event>;

#[cfg(not(all(target_os = "macos", violet_mac_host)))]
pub fn events() -> std::io::Result<Events> {
    let mut f = File::open("/dev/violet/events")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut raw = [0u8; 24];
        while f.read_exact(&mut raw).is_ok() {
            let word = |at: usize| i32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
            let e = Event {
                t_us: u64::from_le_bytes(raw[0..8].try_into().unwrap()),
                kind: u16::from_le_bytes([raw[8], raw[9]]),
                code: u16::from_le_bytes([raw[10], raw[11]]),
                x: word(12),
                y: word(16),
                value: word(20),
            };
            let mut e = e;
            crate::faceplate::leads::heard(&e);
            glass::heard(&e);
            glass::over::moves(&mut e);
            if tx.send(e).is_err() {
                return;
            }
        }
    });
    Ok(rx)
}

/// What the glass said last of the finger, as it is read and not as the application gets round to it: one that is busy with a picture hears of a lift later than that was. Whoever counts how long a
/// finger stays (the keyboard) asks here whether there still is one.
pub(crate) mod glass {
    use super::*;
    use std::{sync::{atomic::{AtomicU64, Ordering}, OnceLock}, time::{Duration, Instant}};

    /// Microseconds from `BEGAN` on, doubled; one more: a finger is down since then. 0: nobody has read anything (a computer).
    static SAID: AtomicU64 = AtomicU64::new(0);
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    #[cfg(test)]
    thread_local!(pub static TOLD: std::cell::Cell<Option<(bool, Instant)>> = const { std::cell::Cell::new(None) });

    #[cfg_attr(all(target_os = "macos", violet_mac_host), allow(dead_code))]
    pub fn heard(e: &Event) {
        let down = match e.kind {
            TOUCH_DOWN => true,
            TOUCH_UP => false,
            // (its finger is somebody else's from now on)
            LIFECYCLE if e.value == FOCUS_LOST => false,
            _ => return,
        };
        let since = BEGAN.get_or_init(Instant::now).elapsed().as_micros() as u64 + 1;
        SAID.store(since << 1 | u64::from(down), Ordering::Release);
    }
    /// Something stands over the page and wants every touch for itself: a menu of the keyboard, which reaches over it and closes with a touch beside it. No application knows of that. What each does know is that whatever comes down on the
    /// keyboard is the keyboard's; so while such a thing stands every touch is handed on as one far down on it (`BELOW`), and the keyboard takes that off again.
    ///
    /// It has to say so again and again (`claims`): whoever forgets it, or is gone, has the glass no longer than `LASTS`.
    pub mod over {
        use super::*;
        pub const BELOW: i32 = 4096;
        pub const LASTS: Duration = Duration::from_millis(1500);
        /// Until when, in microseconds from `BEGAN` on. 0: nothing stands.
        static UNTIL: AtomicU64 = AtomicU64::new(0);
        fn micros() -> u64 {
            BEGAN.get_or_init(Instant::now).elapsed().as_micros() as u64 + 1
        }
        pub fn claims() {
            set(micros() + LASTS.as_micros() as u64);
        }
        pub fn ends() {
            set(0);
        }
        pub fn stands() -> bool {
            get() > micros()
        }
        #[cfg(not(test))]
        fn set(until: u64) {
            UNTIL.store(until, Ordering::Release);
        }
        #[cfg(not(test))]
        fn get() -> u64 {
            UNTIL.load(Ordering::Acquire)
        }
        // (many keyboards stand at once in a test)
        #[cfg(test)]
        thread_local!(static MINE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
        #[cfg(test)]
        fn set(until: u64) {
            let _ = &UNTIL;
            MINE.set(until);
        }
        #[cfg(test)]
        fn get() -> u64 {
            MINE.get()
        }
        /// An event on its way to the application. A finger is that thing's from when it comes down until it lifts, whatever happens to the thing meanwhile; one that was down before stays whose it was.
        pub fn moves(e: &mut Event) {
            thread_local!(static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
            match e.kind {
                TOUCH_DOWN => HELD.set(stands()),
                TOUCH_MOVE | TOUCH_UP => {}
                // (somebody else has the glass: whatever stands there closes)
                LIFECYCLE if e.value == FOCUS_LOST => return ends(),
                _ => return,
            }
            if HELD.get() {
                e.y += BELOW;
            }
            if e.kind == TOUCH_UP {
                HELD.set(false);
            }
        }
    }
    /// Whether a finger is down, and since when that is so.
    pub fn finger() -> Option<(bool, Instant)> {
        #[cfg(test)]
        if let Some(told) = TOLD.get() {
            return Some(told);
        }
        let said = SAID.load(Ordering::Acquire);
        Some((said & 1 == 1, *BEGAN.get().filter(|_| said > 0)? + Duration::from_micros(said >> 1)))
    }
}

/// A refusal from a direct diagnostic command. Never restrict later screen taps.
pub const TOUCH_THE_PHONE: &str = "error touch the phone";
/// Display duration for a refusal notice. Input remains available immediately.
pub const HAND_NOTICE: std::time::Duration = std::time::Duration::from_secs(3);
/// What an app says then: a title and the line under it, or both in one.
pub const A_HAND_LINES: (&str, &str) = ("A computer tapped this", "Tap on the phone");
pub const A_HAND: &str = "A computer tapped this. Tap on the phone";

/// For a test: what a phone that is not there says to a command.
type Answers = Box<dyn Fn(&str) -> String + Send + Sync>;
static ANSWERS: std::sync::RwLock<Option<Answers>> = std::sync::RwLock::new(None);
/// For a test: `answers` answers instead of the phone from now on (None: nobody, as on every computer).
#[doc(hidden)]
pub fn answers(answers: Option<Answers>) {
    *ANSWERS.write().unwrap_or_else(|e| e.into_inner()) = answers;
}
pub(crate) fn answered(line: &str) -> Option<String> {
    ANSWERS.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|a| a(line))
}

/// Send one command to /dev/violet/sys and return the answer line.
#[cfg(not(all(target_os = "macos", violet_mac_host)))]
pub fn sys(line: &str) -> String {
    if let Some(said) = answered(line) {
        return said;
    }
    let Ok(mut f) = OpenOptions::new().read(true).write(true).open("/dev/violet/sys") else {
        return String::new();
    };
    let _ = f.write_all(format!("{line}\n").as_bytes());
    let mut buf = [0u8; 4096];
    let n = f.read(&mut buf).unwrap_or(0);
    String::from_utf8_lossy(&buf[..n]).trim().to_string()
}

/// Parse a "key=value key=value" answer.
pub fn fields(answer: &str) -> std::collections::HashMap<String, String> {
    answer
        .split_whitespace()
        .filter_map(|w| w.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The lowest API level this version of the crate needs from the system
/// (runtime/open/abi.rs `API_LEVEL`). An app built with it says so in its
/// manifest (`min-api: 1`), and a system below that level does not start it.
pub const MIN_API_LEVEL: u32 = 1;

/// The system's API level: one number for everything an app may count on
/// from it, which only goes up. 0 on a system from before API levels.
pub fn api_level() -> u32 {
    api_level_in(&sys("api"))
}
fn api_level_in(answer: &str) -> u32 {
    fields(answer).get("level").and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Back to the Home screen.
pub fn home() {
    sys("home");
}

/// Opt this process into multi-touch slot events (`MT_DOWN`, `MT_MOVE`, `MT_UP`)
/// alongside primary `TOUCH_DOWN`, `TOUCH_MOVE`, and `TOUCH_UP`.
pub fn enable_multitouch() -> bool {
    sys("multitouch 1") == "ok"
}

/// Two-finger pinch and pan recognizer fed by `MT_DOWN`, `MT_MOVE`, and `MT_UP`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinchEvent {
    /// Two tracked contacts are now down (`cx`, `cy`: centroid; `span`: distance between contacts).
    Start { cx: f32, cy: f32, span: f32 },
    /// Centroid moved by `(dx, dy)` and span changed by multiplicative `scale` around `(cx, cy)`.
    Move { cx: f32, cy: f32, dx: f32, dy: f32, scale: f32, span: f32 },
    /// Pinch ended because one of the two tracked contacts lifted; `remaining` is the surviving contact `(slot_id, x, y)` if one remains down.
    End { cx: f32, cy: f32, remaining: Option<(u16, f32, f32)> },
}

/// Stateful 2-finger pinch recognizer (ignores a 3rd contact while a pair is active).
#[derive(Clone, Copy, Debug)]
pub struct Pinch {
    slots: [Option<(u16, f32, f32)>; 6],
    pair: Option<(u16, u16)>,
    min_span: f32,
    cx: f32,
    cy: f32,
    span: f32,
}

impl Default for Pinch {
    fn default() -> Self {
        Self::new()
    }
}

impl Pinch {
    /// Default recognizer using a 24 px minimum span in raw 720x1600 event coordinates.
    pub const fn new() -> Self {
        Self::with_min_span(24.0)
    }

    /// Recognizer with a caller-scaled minimum span threshold (`min_span > 0`).
    pub const fn with_min_span(min_span: f32) -> Self {
        Self {
            slots: [None; 6],
            pair: None,
            min_span,
            cx: 0.0,
            cy: 0.0,
            span: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.slots = [None; 6];
        self.pair = None;
        self.cx = 0.0;
        self.cy = 0.0;
        self.span = 0.0;
    }

    pub fn active(&self) -> bool {
        self.pair.is_some()
    }

    pub fn count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    pub fn slot(&self, id: u16) -> Option<(f32, f32)> {
        self.slots.iter().flatten().find(|s| s.0 == id).map(|s| (s.1, s.2))
    }

    /// Feed a raw `Event` in screen pixel coordinates.
    pub fn feed(&mut self, e: &Event) -> Option<PinchEvent> {
        self.touch(e.kind, e.code, e.x as f32, e.y as f32)
    }

    /// Process one `MT_DOWN`, `MT_MOVE`, or `MT_UP` event in caller coordinates.
    pub fn touch(&mut self, kind: u16, id: u16, x: f32, y: f32) -> Option<PinchEvent> {
        match kind {
            MT_DOWN => {
                self.upsert(id, x, y);
                if let Some((a, b)) = self.pair {
                    if id == a || id == b {
                        self.reanchor_pair();
                    }
                    None
                } else {
                    self.try_start()
                }
            }
            MT_MOVE => {
                self.upsert(id, x, y);
                if let Some((a, b)) = self.pair {
                    if id != a && id != b {
                        return None;
                    }
                    let ((ax, ay), (bx, by)) = (self.slot(a)?, self.slot(b)?);
                    let (cx, cy) = ((ax + bx) * 0.5, (ay + by) * 0.5);
                    let nspan = (bx - ax).hypot(by - ay);
                    let (dx, dy) = (cx - self.cx, cy - self.cy);
                    let scale = if self.span >= self.min_span && nspan >= self.min_span {
                        let s = (nspan / self.span).clamp(0.5, 2.0);
                        self.span = nspan;
                        s
                    } else {
                        if nspan >= self.min_span {
                            self.span = nspan;
                        }
                        1.0
                    };
                    self.cx = cx;
                    self.cy = cy;
                    Some(PinchEvent::Move { cx, cy, dx, dy, scale, span: nspan })
                } else if self.count() >= 2 {
                    self.try_start()
                } else {
                    None
                }
            }
            MT_UP => {
                self.remove(id);
                let (a, b) = self.pair?;
                if id != a && id != b {
                    return None;
                }
                self.pair = None;
                let other = if id == a { b } else { a };
                let remaining = self.slot(other).map(|(rx, ry)| (other, rx, ry));
                Some(PinchEvent::End { cx: self.cx, cy: self.cy, remaining })
            }
            _ => None,
        }
    }

    fn upsert(&mut self, id: u16, x: f32, y: f32) {
        for slot in self.slots.iter_mut() {
            if matches!(slot, Some((sid, _, _)) if *sid == id) {
                *slot = Some((id, x, y));
                return;
            }
        }
        if let Some(empty) = self.slots.iter_mut().find(|s| s.is_none()) {
            *empty = Some((id, x, y));
        }
    }

    fn remove(&mut self, id: u16) {
        for slot in self.slots.iter_mut() {
            if matches!(slot, Some((sid, _, _)) if *sid == id) {
                *slot = None;
            }
        }
    }

    fn reanchor_pair(&mut self) {
        if let Some((a, b)) = self.pair {
            if let (Some((ax, ay)), Some((bx, by))) = (self.slot(a), self.slot(b)) {
                self.cx = (ax + bx) * 0.5;
                self.cy = (ay + by) * 0.5;
                self.span = (bx - ax).hypot(by - ay);
            }
        }
    }

    fn try_start(&mut self) -> Option<PinchEvent> {
        let mut iter = self.slots.iter().flatten().copied();
        let (a, ax, ay) = iter.next()?;
        let (b, bx, by) = iter.next()?;
        self.pair = Some((a, b));
        self.cx = (ax + bx) * 0.5;
        self.cy = (ay + by) * 0.5;
        self.span = (bx - ax).hypot(by - ay);
        Some(PinchEvent::Start { cx: self.cx, cy: self.cy, span: self.span })
    }
}

/// A line in the system log (the USB diagnostics log on the handset).
pub fn log(line: &str) {
    sys(&format!("log {line}"));
}

/// Python apps need /bin/python3, which the handset gets as an installed package.
/// One built for the other architecture (a 32-bit package kept across the move to
/// the 64-bit system) cannot run, so it does not count: the Mac installs this one's.
pub fn has_python() -> bool {
    let mut head = [0u8; 5];
    let read = File::open("/bin/python3").and_then(|mut f| f.read_exact(&mut head));
    read.is_ok() && python_runs_here(&head)
}

/// An ELF header (its first five bytes) for this architecture's word size.
fn python_runs_here(head: &[u8; 5]) -> bool {
    let class = if cfg!(target_pointer_width = "64") { 2 } else { 1 };
    &head[..4] == b"\x7fELF" && head[4] == class
}

#[cfg(test)]
mod interpreter_tests {
    /// A Python of the other word size (the 32-bit package left on a 64-bit phone) is not Python here.
    #[test]
    fn python_of_the_other_architecture_does_not_count() {
        let (here, other) = if cfg!(target_pointer_width = "64") { (2, 1) } else { (1, 2) };
        assert!(super::python_runs_here(&[0x7f, b'E', b'L', b'F', here]));
        assert!(!super::python_runs_here(&[0x7f, b'E', b'L', b'F', other]));
        assert!(!super::python_runs_here(b"#!/bi"));
    }
}

#[cfg(test)]
mod pinch_tests {
    use super::*;

    fn evt(kind: u16, code: u16, x: i32, y: i32) -> Event {
        Event { t_us: 0, kind, code, x, y, value: 0 }
    }

    #[test]
    fn single_finger_never_activates_pinch() {
        let mut p = Pinch::new();
        assert_eq!(p.touch(MT_DOWN, 0, 100.0, 200.0), None);
        assert!(!p.active());
        assert_eq!(p.touch(MT_MOVE, 0, 150.0, 250.0), None);
        assert_eq!(p.touch(MT_UP, 0, 150.0, 250.0), None);
        assert_eq!(p.count(), 0);
    }

    #[test]
    fn two_finger_zoom_pan_ignores_third_and_returns_remaining() {
        let mut p = Pinch::new();
        assert_eq!(p.feed(&evt(MT_DOWN, 0, 100, 200)), None);
        assert_eq!(
            p.feed(&evt(MT_DOWN, 1, 200, 200)),
            Some(PinchEvent::Start { cx: 150.0, cy: 200.0, span: 100.0 })
        );
        assert!(p.active());
        // Third finger touches: stays locked to slots (0, 1).
        assert_eq!(p.feed(&evt(MT_DOWN, 2, 300, 400)), None);
        assert_eq!(p.feed(&evt(MT_MOVE, 2, 310, 410)), None);
        // Spread slot 1 from 200 -> 250 (+25 centroid dx, span 100 -> 150 = 1.5x).
        assert_eq!(
            p.feed(&evt(MT_MOVE, 1, 250, 200)),
            Some(PinchEvent::Move { cx: 175.0, cy: 200.0, dx: 25.0, dy: 0.0, scale: 1.5, span: 150.0 })
        );
        // Primary slot 0 lifts first: remaining must report surviving slot 1.
        assert_eq!(
            p.feed(&evt(MT_UP, 0, 100, 200)),
            Some(PinchEvent::End { cx: 175.0, cy: 200.0, remaining: Some((1, 250.0, 200.0)) })
        );
        assert!(!p.active());
        assert_eq!(p.feed(&evt(MT_UP, 1, 250, 200)), None);
        p.reset();
        assert_eq!(p.count(), 0);
    }

    #[test]
    fn tiny_span_does_not_spike_scale_across_threshold() {
        let mut p = Pinch::with_min_span(24.0);
        assert_eq!(p.touch(MT_DOWN, 0, 100.0, 100.0), None);
        assert!(matches!(p.touch(MT_DOWN, 1, 110.0, 100.0), Some(PinchEvent::Start { .. })));
        // 10 -> 20 (< 24): scale stays 1.0.
        assert_eq!(
            p.touch(MT_MOVE, 1, 120.0, 100.0),
            Some(PinchEvent::Move { cx: 110.0, cy: 100.0, dx: 5.0, dy: 0.0, scale: 1.0, span: 20.0 })
        );
        // Crosses threshold 20 -> 30: adopts baseline cleanly with scale 1.0 (no 30/10=3x jump!).
        assert_eq!(
            p.touch(MT_MOVE, 1, 130.0, 100.0),
            Some(PinchEvent::Move { cx: 115.0, cy: 100.0, dx: 5.0, dy: 0.0, scale: 1.0, span: 30.0 })
        );
        // Now 30 -> 45: clean 1.5x zoom.
        assert_eq!(
            p.touch(MT_MOVE, 1, 145.0, 100.0),
            Some(PinchEvent::Move { cx: 122.5, cy: 100.0, dx: 7.5, dy: 0.0, scale: 1.5, span: 45.0 })
        );
    }
}

#[cfg(test)]
mod duck_tests {
    use super::duck_arg;

    #[test]
    fn gains_become_q15_and_one_or_more_lets_go() {
        assert_eq!(duck_arg(0.0), 0);
        assert_eq!(duck_arg(-2.0), 0);
        assert_eq!(duck_arg(0.25), 8191);
        assert_eq!(duck_arg(0.9999), 32763);
        for up in [1.0, 4.0, f32::INFINITY, f32::NAN] {
            assert_eq!(duck_arg(up), 32767, "{up}");
        }
    }
}

#[cfg(test)]
mod api_level_tests {
    use super::api_level_in;

    #[test]
    fn the_level_the_system_says() {
        assert_eq!(api_level_in("level=3"), 3);
    }

    /// A system from before API levels does not know the line.
    #[test]
    fn an_older_system_is_level_zero() {
        for said in ["", "error unknown command", "level=", "level=x"] {
            assert_eq!(api_level_in(said), 0, "{said}");
        }
    }
}
