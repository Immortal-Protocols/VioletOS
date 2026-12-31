//! The audio engine: one thread owns the app's /dev/violet/audio stream and
//! plays the coach's clips and tones over whatever music is playing (Music,
//! or any app: the Open Runtime mixes streams). Before a line plays it asks
//! the system to duck other streams (`violet::device::duck`, API level 2),
//! waits ~250 ms for the music to dip, plays, and lets go after it. Writes
//! go in 20 ms pieces so an urgent line can cut in at once
//! (`AUDIO_IOC_DROP`). While a workout runs the stream stays open (keeping
//! Trainer running with the screen off) and silence is not written.
//!
//! The scheduling lives in `Player`, a pure state machine driven by a clock
//! the caller passes in and a `Device` trait for the stream, so the tests
//! cover duck timing, cut-ins, a full ring and a lost route without a phone.
//! OWNER: audio agent.
use crate::coach::Tone;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Play a clip (48 kHz mono s16) and/or a tone; `urgent` cuts what plays.
    Play { clip: Option<Vec<i16>>, tone: Option<Tone>, urgent: bool },
    /// Stop everything now.
    Stop,
    /// Keep the stream open (a workout is on) or close it when idle.
    Hold(bool),
}

pub struct Engine {
    tx: Sender<Cmd>,
}

impl Engine {
    pub fn start() -> Engine {
        let (tx, rx) = mpsc::channel::<Cmd>();
        // Without a thread the coach is silent; the workout still runs.
        let _ = std::thread::Builder::new().name("trainer-audio".into()).spawn(move || {
            let epoch = Instant::now();
            let mut player = Player::new();
            let mut stream = Stream::default();
            loop {
                let wait = player.step(&mut stream, epoch.elapsed());
                let cmd = match wait {
                    Some(d) => match rx.recv_timeout(d) {
                        Ok(c) => Some(c),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                    None => match rx.recv() {
                        Ok(c) => Some(c),
                        Err(_) => break,
                    },
                };
                // Take everything sent so far before writing again: an urgent
                // line queued behind other commands still cuts in at once.
                for c in cmd.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
                    player.command(&mut stream, c, epoch.elapsed());
                }
            }
            player.command(&mut stream, Cmd::Stop, epoch.elapsed());
            stream.close();
        });
        Engine { tx }
    }
    pub fn send(&self, cmd: Cmd) {
        // A dead thread means a silent coach; the workout runs on.
        let _ = self.tx.send(cmd);
    }
}

/// Samples per second of everything the engine plays.
const RATE: u32 = 48_000;
/// One write: 20 ms.
const PIECE: usize = 960;
/// How far ahead of the ear the stream is filled. More only delays a cut-in.
const AHEAD: Duration = Duration::from_millis(80);
/// From the duck to the first word: the music's ramp down.
const DUCK_LEAD: Duration = Duration::from_millis(250);
/// From the last word to letting the music back up.
const DUCK_TAIL: Duration = Duration::from_millis(150);
/// The level other streams duck to.
const DUCK_GAIN: f32 = 0.3;
/// A duck lapses after 30 s; a long run of lines renews it.
const DUCK_RENEW: Duration = Duration::from_secs(10);
/// A full ring: try again after this.
const RETRY: Duration = Duration::from_millis(10);
/// A held stream that would not open: try again after this.
const REOPEN: Duration = Duration::from_secs(2);

/// The app's audio stream, as the player sees it.
trait Device {
    /// Open and configure for 48 kHz mono s16.
    fn open(&mut self) -> io::Result<()>;
    fn close(&mut self);
    fn is_open(&self) -> bool;
    /// Write what fits now; how many samples were taken. A full ring is
    /// `Ok(0)` or `WouldBlock`.
    fn write(&mut self, pcm: &[i16]) -> io::Result<usize>;
    /// AUDIO_IOC_DROP: what was written and not heard is not to be heard.
    fn drop_queued(&mut self);
    /// Duck other streams to `gain` (1.0 lets them back up).
    fn duck(&mut self, gain: f32) -> io::Result<()>;
}

/// One sound in the queue.
struct Item {
    pcm: Vec<i16>,
    /// Speech ducks the music; tones do not.
    voice: bool,
}

/// The engine's schedule. Times are the caller's clock, from any epoch.
struct Player {
    queue: VecDeque<Item>,
    /// Samples of the front item already written.
    pos: usize,
    /// When everything written so far will have been heard.
    heard_until: Duration,
    /// When the last speech written so far will have been heard.
    voice_until: Duration,
    /// Since when other streams are ducked, and when the duck was last renewed.
    ducked: Option<(Duration, Duration)>,
    /// Ducking works on this stream (it is tried again after each open).
    can_duck: bool,
    hold: bool,
    /// The current write error came after a reopen: give up instead.
    reopened: bool,
    /// The last time a held stream failed to open.
    open_failed: Option<Duration>,
}

impl Player {
    fn new() -> Player {
        Player {
            queue: VecDeque::new(),
            pos: 0,
            heard_until: Duration::ZERO,
            voice_until: Duration::ZERO,
            ducked: None,
            can_duck: true,
            hold: false,
            reopened: false,
            open_failed: None,
        }
    }

    /// Something is queued or not heard yet.
    fn sounding(&self, now: Duration) -> bool {
        !self.queue.is_empty() || self.heard_until > now
    }

    fn command(&mut self, dev: &mut impl Device, cmd: Cmd, now: Duration) {
        match cmd {
            Cmd::Play { clip, tone: t, urgent } => {
                if urgent && self.sounding(now) {
                    self.cut(dev, now);
                }
                // A tone leads its line: it plays while the music ramps down.
                if let Some(t) = t {
                    self.queue.push_back(Item { pcm: tone(t), voice: false });
                }
                if let Some(pcm) = clip.filter(|c| !c.is_empty()) {
                    self.queue.push_back(Item { pcm, voice: true });
                }
            }
            Cmd::Stop => {
                self.cut(dev, now);
                self.release(dev);
            }
            Cmd::Hold(on) => {
                self.hold = on;
                self.open_failed = None;
            }
        }
    }

    /// End what plays and what is queued.
    fn cut(&mut self, dev: &mut impl Device, now: Duration) {
        if dev.is_open() && self.heard_until > now {
            dev.drop_queued();
        }
        self.queue.clear();
        self.pos = 0;
        self.heard_until = self.heard_until.min(now);
        self.voice_until = self.voice_until.min(now);
    }

    /// Let the music back up.
    fn release(&mut self, dev: &mut impl Device) {
        if self.ducked.take().is_some() && dev.is_open() {
            let _ = dev.duck(1.0);
        }
    }

    fn open(&mut self, dev: &mut impl Device) -> bool {
        if dev.open().is_err() {
            return false;
        }
        // A new stream starts with nothing ducked.
        self.ducked = None;
        self.can_duck = true;
        true
    }

    /// Do what is due at `now`; how long until something else is due (None:
    /// nothing until the next command).
    fn step(&mut self, dev: &mut impl Device, now: Duration) -> Option<Duration> {
        let mut due: Option<Duration> = None;
        let mut at = |d: Duration| due = Some(due.map_or(d, |e: Duration| e.min(d)));

        if !dev.is_open() && (!self.queue.is_empty() || self.hold) {
            if !self.queue.is_empty() || self.open_failed.map_or(true, |t| now >= t + REOPEN) {
                if self.open(dev) {
                    self.open_failed = None;
                } else {
                    // No stream (no audio-out, no device): this sound is lost.
                    self.queue.clear();
                    self.pos = 0;
                    self.open_failed = Some(now);
                }
            }
            if !dev.is_open() {
                if self.hold {
                    at(REOPEN);
                }
                return due;
            }
        }

        // Duck as soon as speech is queued, so the music is down when it starts.
        let speech_queued = self.queue.iter().any(|i| i.voice);
        if speech_queued && self.can_duck {
            match self.ducked {
                None => match dev.duck(DUCK_GAIN) {
                    Ok(()) => self.ducked = Some((now, now)),
                    Err(_) => self.can_duck = false,
                },
                Some((since, renewed)) if now >= renewed + DUCK_RENEW => {
                    if dev.duck(DUCK_GAIN).is_ok() {
                        self.ducked = Some((since, now));
                    }
                }
                Some(_) => {}
            }
        }

        while let Some(item) = self.queue.front() {
            if item.voice {
                if let Some((since, _)) = self.ducked {
                    if now < since + DUCK_LEAD {
                        at(since + DUCK_LEAD - now);
                        break;
                    }
                }
            }
            let ahead = self.heard_until.saturating_sub(now);
            if ahead >= AHEAD {
                at((ahead - AHEAD).max(Duration::from_millis(5)));
                break;
            }
            let end = (self.pos + PIECE).min(item.pcm.len());
            let piece = item.pcm[self.pos..end].to_vec();
            let voice = item.voice;
            match dev.write(&piece) {
                Ok(0) => {
                    at(RETRY);
                    break;
                }
                Ok(n) => {
                    let n = n.min(piece.len());
                    self.reopened = false;
                    self.pos += n;
                    self.heard_until = self.heard_until.max(now) + samples(n);
                    if voice {
                        self.voice_until = self.heard_until;
                    }
                    if self.pos >= item.pcm.len() {
                        self.queue.pop_front();
                        self.pos = 0;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    at(RETRY);
                    break;
                }
                Err(_) => {
                    // The route changed under the stream (EPIPE): reopen once
                    // and go on from the piece that failed.
                    dev.close();
                    self.heard_until = self.heard_until.min(now);
                    if !self.reopened && self.open(dev) {
                        self.reopened = true;
                        return Some(Duration::ZERO);
                    }
                    self.reopened = false;
                    self.queue.clear();
                    self.pos = 0;
                    self.ducked = None;
                    break;
                }
            }
        }

        if let Some((_, renewed)) = self.ducked {
            if !self.queue.iter().any(|i| i.voice) {
                let back = self.voice_until + DUCK_TAIL;
                if now >= back {
                    self.release(dev);
                } else {
                    at(back - now);
                }
            } else {
                at((renewed + DUCK_RENEW).saturating_sub(now));
            }
        }

        if self.queue.is_empty() && self.ducked.is_none() && !self.hold && dev.is_open() {
            // Close once the last sound is heard: closing sooner could clip it.
            let idle = self.heard_until + DUCK_TAIL;
            if now >= idle {
                dev.close();
            } else {
                at(idle - now);
            }
        }
        due
    }
}

fn samples(n: usize) -> Duration {
    Duration::from_micros(n as u64 * 1_000_000 / RATE as u64)
}

/// /dev/violet/audio, opened non-blocking.
#[derive(Default)]
struct Stream {
    file: Option<File>,
    /// The system ducks (API level 2): asked once, on the first open.
    ducks: Option<bool>,
}

#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x4;
#[cfg(not(target_os = "macos"))]
const O_NONBLOCK: i32 = 0o4000;
const AUDIO_IOC_CONFIG: std::ffi::c_ulong = 0x5610;
const AUDIO_IOC_DROP: std::ffi::c_ulong = 0x5612;
const AUDIO_FMT_S16LE: u32 = 1;

extern "C" {
    fn ioctl(fd: std::ffi::c_int, request: std::ffi::c_ulong, ...) -> std::ffi::c_int;
}

impl Device for Stream {
    fn open(&mut self) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::OpenOptionsExt;
        let f = std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open("/dev/violet/audio")?;
        // AudioConfig: rate, channels, format, keep_in_bg.
        let config: [u32; 4] = [RATE, 1, AUDIO_FMT_S16LE, 0];
        if unsafe { ioctl(f.as_raw_fd(), AUDIO_IOC_CONFIG, config.as_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        self.file = Some(f);
        Ok(())
    }
    fn close(&mut self) {
        self.file = None;
    }
    fn is_open(&self) -> bool {
        self.file.is_some()
    }
    fn write(&mut self, pcm: &[i16]) -> io::Result<usize> {
        let Some(f) = self.file.as_mut() else { return Err(io::ErrorKind::NotConnected.into()) };
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        Ok(f.write(&bytes)? / 2)
    }
    fn drop_queued(&mut self) {
        use std::os::fd::AsRawFd;
        if let Some(f) = &self.file {
            unsafe { ioctl(f.as_raw_fd(), AUDIO_IOC_DROP, 0usize) };
        }
    }
    fn duck(&mut self, gain: f32) -> io::Result<()> {
        let ducks = *self.ducks.get_or_insert_with(|| violet::api_level() >= 2);
        match &self.file {
            Some(f) if ducks => violet::device::duck(f, gain),
            _ => Err(io::ErrorKind::Unsupported.into()),
        }
    }
}

/// A tone, synthesised: 48 kHz mono s16 (short, soft-edged, not harsh).
pub fn tone(t: Tone) -> Vec<i16> {
    // (Hz, start ms, length ms) of each note.
    let notes: &[(f32, f32, f32)] = match t {
        Tone::Tick => &[(880.0, 0.0, 70.0)],
        Tone::Go => &[(659.25, 0.0, 90.0), (987.77, 100.0, 180.0)],
        Tone::Done => &[(783.99, 0.0, 120.0), (523.25, 130.0, 240.0)],
        Tone::Finish => &[(523.25, 0.0, 120.0), (659.25, 130.0, 120.0), (783.99, 260.0, 380.0)],
    };
    let ms = |m: f32| (m * RATE as f32 / 1000.0) as usize;
    let len = notes.iter().map(|&(_, s, d)| ms(s) + ms(d)).max().unwrap_or(0);
    let mut out = vec![0f32; len];
    for &(hz, start, dur) in notes {
        let (start, n) = (ms(start), ms(dur));
        // A 6 ms raised-cosine attack, then a raised-cosine fall over the
        // rest: it starts and ends at zero, so nothing clicks.
        let attack = ms(6.0).min(n / 2);
        for i in 0..n {
            let env = if i < attack {
                0.5 - 0.5 * (std::f32::consts::PI * i as f32 / attack as f32).cos()
            } else {
                0.5 + 0.5 * (std::f32::consts::PI * (i - attack) as f32 / (n - attack) as f32).cos()
            };
            let ph = std::f32::consts::TAU * hz * i as f32 / RATE as f32;
            // A touch of the octave makes it round rather than a bare beep.
            out[start + i] += env * (ph.sin() + 0.15 * (2.0 * ph).sin());
        }
    }
    let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
    // About -6 dBFS at the loudest point.
    let gain = if peak > 0.0 { 16384.0 / peak } else { 0.0 };
    out.iter().map(|v| (v * gain).round() as i16).collect()
}

/// Taps of the half-band interpolator: odd taps of a 63-tap Blackman-windowed
/// sinc at a quarter of the output rate (the even ones are 0 but the centre).
/// `h[k]` weighs input `n - k + HALF - 1` for output `2n + 1`.
const HALF: usize = 16;

fn halfband() -> [f32; 2 * HALF] {
    let l = (2 * HALF - 1) as f32; // the outermost tap, m = ±31
    let mut h = [0f32; 2 * HALF];
    for (k, tap) in h.iter_mut().enumerate() {
        let m = 2.0 * k as f32 - l; // -31, -29, ..., 31
        let x = std::f32::consts::FRAC_PI_2 * m;
        let w = 0.42 + 0.5 * (std::f32::consts::PI * m / (l + 1.0)).cos() + 0.08 * (std::f32::consts::TAU * m / (l + 1.0)).cos();
        *tap = x.sin() / x * w;
    }
    // Unity gain at DC for the odd phase, as the even phase has.
    let sum: f32 = h.iter().sum();
    h.iter_mut().for_each(|t| *t /= sum);
    h
}

/// 24 kHz → 48 kHz (good half-band interpolation, not linear).
pub fn upsample(input: &[i16]) -> Vec<i16> {
    let h = halfband();
    let x = |i: isize| if i >= 0 && (i as usize) < input.len() { input[i as usize] as f32 } else { 0.0 };
    let mut out = Vec::with_capacity(input.len() * 2);
    for n in 0..input.len() as isize {
        out.push(input[n as usize]);
        // Output 2n+1 sits between inputs n and n+1; taps reach HALF each way.
        let mut acc = 0f32;
        for (k, tap) in h.iter().enumerate() {
            acc += tap * x(n + HALF as isize - k as isize);
        }
        out.push(acc.round().clamp(-32768.0, 32767.0) as i16);
    }
    out
}

/// G.711 µ-law byte → s16.
pub fn mulaw(b: u8) -> i16 {
    let u = !b;
    let exponent = (u >> 4) & 7;
    let magnitude = ((((u & 0x0f) as i32) << 3) + 0x84) << exponent;
    let v = (magnitude - 0x84) as i16;
    if u & 0x80 != 0 {
        -v
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream that records what happens to it.
    #[derive(Default)]
    struct Fake {
        open: bool,
        opens: usize,
        fail_open: bool,
        /// Samples taken per write before the ring is full (None: all).
        room: Option<usize>,
        /// Fail this many writes with EPIPE.
        broken: usize,
        written: Vec<i16>,
        drops: usize,
        ducks: Vec<f32>,
        no_duck: bool,
    }

    impl Device for Fake {
        fn open(&mut self) -> io::Result<()> {
            if self.fail_open {
                return Err(io::ErrorKind::NotFound.into());
            }
            self.open = true;
            self.opens += 1;
            Ok(())
        }
        fn close(&mut self) {
            self.open = false;
        }
        fn is_open(&self) -> bool {
            self.open
        }
        fn write(&mut self, pcm: &[i16]) -> io::Result<usize> {
            assert!(self.open);
            assert!(pcm.len() <= PIECE);
            if self.broken > 0 {
                self.broken -= 1;
                return Err(io::Error::from_raw_os_error(32));
            }
            let n = match self.room {
                Some(0) => return Err(io::ErrorKind::WouldBlock.into()),
                Some(r) => r.min(pcm.len()),
                None => pcm.len(),
            };
            self.written.extend_from_slice(&pcm[..n]);
            Ok(n)
        }
        fn drop_queued(&mut self) {
            self.drops += 1;
        }
        fn duck(&mut self, gain: f32) -> io::Result<()> {
            if self.no_duck {
                return Err(io::ErrorKind::Unsupported.into());
            }
            self.ducks.push(gain);
            Ok(())
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn play(clip: usize, tone: Option<Tone>, urgent: bool) -> Cmd {
        Cmd::Play { clip: (clip > 0).then(|| vec![1000; clip]), tone, urgent }
    }

    /// Step every millisecond from `from` to `to`.
    fn run(p: &mut Player, dev: &mut Fake, from: u64, to: u64) {
        for t in from..to {
            p.step(dev, ms(t));
        }
    }

    #[test]
    fn speech_waits_for_the_duck_and_releases_after() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(4800, None, false), ms(0)); // 100 ms
        assert_eq!(p.step(&mut dev, ms(0)), Some(DUCK_LEAD));
        assert!(dev.open);
        assert_eq!(dev.ducks, [DUCK_GAIN]);
        assert!(dev.written.is_empty(), "no pre-roll is written");
        run(&mut p, &mut dev, 1, 250);
        assert!(dev.written.is_empty());
        p.step(&mut dev, ms(250));
        assert!(!dev.written.is_empty());
        run(&mut p, &mut dev, 251, 340);
        assert_eq!(dev.written.len(), 4800);
        // Heard by 350 ms; the music comes back 150 ms later, then the stream closes.
        run(&mut p, &mut dev, 340, 499);
        assert_eq!(dev.ducks, [DUCK_GAIN]);
        run(&mut p, &mut dev, 499, 502);
        assert_eq!(dev.ducks, [DUCK_GAIN, 1.0]);
        assert!(!dev.open, "idle and not held: closed");
        assert!(!p.sounding(ms(502)));
        assert_eq!(p.step(&mut dev, ms(502)), None);
    }

    #[test]
    fn back_to_back_lines_keep_one_duck() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(4800, None, false), ms(0));
        run(&mut p, &mut dev, 0, 400);
        // Within the tail: still ducked, so it plays at once.
        p.command(&mut dev, play(4800, None, false), ms(400));
        p.step(&mut dev, ms(400));
        assert_eq!(dev.written.len(), 4800 + 4 * PIECE, "80 ms ahead at once");
        run(&mut p, &mut dev, 401, 800);
        assert_eq!(dev.ducks, [DUCK_GAIN, 1.0]);
    }

    #[test]
    fn tones_play_at_once_and_never_duck() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(0, Some(Tone::Tick), false), ms(0));
        p.step(&mut dev, ms(0));
        assert!(!dev.written.is_empty());
        run(&mut p, &mut dev, 1, 400);
        assert!(dev.ducks.is_empty());
        assert_eq!(dev.written, tone(Tone::Tick));
        assert!(!dev.open);
    }

    #[test]
    fn a_tone_leads_its_line_while_the_music_dips() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(960, Some(Tone::Go), false), ms(0));
        p.step(&mut dev, ms(0));
        assert_eq!(dev.ducks, [DUCK_GAIN]);
        assert!(!dev.written.is_empty(), "the tone does not wait");
        run(&mut p, &mut dev, 1, 600);
        let t = tone(Tone::Go);
        assert_eq!(&dev.written[..t.len()], &t[..]);
        assert_eq!(dev.written.len(), t.len() + 960);
    }

    #[test]
    fn urgent_cuts_in() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(48_000, None, false), ms(0));
        run(&mut p, &mut dev, 0, 300);
        assert_eq!(dev.drops, 0);
        p.command(&mut dev, Cmd::Play { clip: Some(vec![-7; 960]), tone: None, urgent: true }, ms(300));
        assert_eq!(dev.drops, 1);
        // Already ducked: the new line starts on the next step.
        p.step(&mut dev, ms(300));
        assert_eq!(dev.written.last(), Some(&-7));
        run(&mut p, &mut dev, 301, 700);
        assert!(!dev.written[..dev.written.len() - 960].contains(&-7));
        assert_eq!(dev.written.iter().filter(|&&s| s == -7).count(), 960);
        // Not urgent and nothing playing: nothing is dropped.
        p.command(&mut dev, Cmd::Play { clip: None, tone: Some(Tone::Tick), urgent: true }, ms(1000));
        assert_eq!(dev.drops, 1);
    }

    #[test]
    fn stop_drops_and_releases_at_once() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(48_000, None, false), ms(0));
        run(&mut p, &mut dev, 0, 300);
        p.command(&mut dev, Cmd::Stop, ms(300));
        assert_eq!((dev.drops, dev.ducks.as_slice()), (1, &[DUCK_GAIN, 1.0][..]));
        assert!(!p.sounding(ms(300)));
        p.step(&mut dev, ms(450));
        assert!(!dev.open);
    }

    #[test]
    fn a_full_ring_is_retried() {
        let (mut p, mut dev) = (Player::new(), Fake { room: Some(0), no_duck: true, ..Fake::default() });
        p.command(&mut dev, play(1920, None, false), ms(0));
        assert_eq!(p.step(&mut dev, ms(0)), Some(RETRY));
        dev.room = Some(100); // partial writes
        run(&mut p, &mut dev, 10, 200);
        assert_eq!(dev.written.len(), 1920);
        assert_eq!(dev.written, vec![1000; 1920]);
    }

    #[test]
    fn keeps_only_a_little_ahead() {
        let (mut p, mut dev) = (Player::new(), Fake { no_duck: true, ..Fake::default() });
        p.command(&mut dev, play(48_000, None, false), ms(0));
        let wait = p.step(&mut dev, ms(0));
        assert_eq!(dev.written.len(), 4 * PIECE, "80 ms ahead");
        assert_eq!(wait, Some(ms(5)));
        run(&mut p, &mut dev, 1, 500);
        assert!(dev.written.len() <= 48 * 600);
        run(&mut p, &mut dev, 500, 1200);
        assert_eq!(dev.written.len(), 48_000);
    }

    #[test]
    fn a_lost_route_reopens_once() {
        let (mut p, mut dev) = (Player::new(), Fake { broken: 1, no_duck: true, ..Fake::default() });
        p.command(&mut dev, play(1920, None, false), ms(0));
        assert_eq!(p.step(&mut dev, ms(0)), Some(Duration::ZERO));
        assert_eq!(dev.opens, 2);
        run(&mut p, &mut dev, 0, 100);
        assert_eq!(dev.written.len(), 1920, "nothing lost");
        // Broken again right after reopening: give up on what is queued.
        dev.broken = 2;
        p.command(&mut dev, play(1920, None, false), ms(500));
        run(&mut p, &mut dev, 500, 600);
        assert_eq!(dev.written.len(), 1920);
        assert!(!dev.open);
        assert!(!p.sounding(ms(600)));
        // The next line opens afresh.
        p.command(&mut dev, play(960, None, false), ms(700));
        run(&mut p, &mut dev, 700, 800);
        assert_eq!(dev.written.len(), 1920 + 960);
    }

    #[test]
    fn a_reopened_stream_ducks_again() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(48_000, None, false), ms(0));
        run(&mut p, &mut dev, 0, 300);
        dev.broken = 1;
        run(&mut p, &mut dev, 300, 320);
        assert_eq!(dev.ducks, [DUCK_GAIN, DUCK_GAIN]);
    }

    #[test]
    fn hold_keeps_the_stream_open() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, Cmd::Hold(true), ms(0));
        assert_eq!(p.step(&mut dev, ms(0)), None);
        assert!(dev.open);
        p.command(&mut dev, play(960, None, false), ms(10));
        run(&mut p, &mut dev, 10, 2000);
        assert!(dev.open);
        assert_eq!(dev.opens, 1);
        p.command(&mut dev, Cmd::Hold(false), ms(2000));
        p.step(&mut dev, ms(2000));
        assert!(!dev.open);
    }

    #[test]
    fn a_held_stream_that_cannot_open_is_retried() {
        let (mut p, mut dev) = (Player::new(), Fake { fail_open: true, ..Fake::default() });
        p.command(&mut dev, Cmd::Hold(true), ms(0));
        assert_eq!(p.step(&mut dev, ms(0)), Some(REOPEN));
        p.command(&mut dev, play(960, None, false), ms(10));
        p.step(&mut dev, ms(10));
        assert!(!p.sounding(ms(10)), "a sound with no stream is dropped");
        dev.fail_open = false;
        p.step(&mut dev, ms(1000));
        assert!(!dev.open, "not before the retry time");
        p.step(&mut dev, ms(2010));
        assert!(dev.open);
    }

    #[test]
    fn without_ducking_speech_plays_at_once() {
        let (mut p, mut dev) = (Player::new(), Fake { no_duck: true, ..Fake::default() });
        p.command(&mut dev, play(960, None, false), ms(0));
        p.step(&mut dev, ms(0));
        assert_eq!(dev.written.len(), 960);
    }

    #[test]
    fn a_long_run_of_speech_renews_the_duck() {
        let (mut p, mut dev) = (Player::new(), Fake::default());
        p.command(&mut dev, play(48_000 * 12, None, false), ms(0));
        let mut t = 0;
        while t < 13_000 {
            t += p.step(&mut dev, ms(t)).unwrap_or(ms(1)).as_millis().max(1) as u64;
        }
        assert_eq!(dev.ducks.iter().filter(|&&g| g == DUCK_GAIN).count(), 2);
        assert_eq!(dev.written.len(), 48_000 * 12);
    }

    #[test]
    fn tones_are_soft_edged_and_at_minus_6_dbfs() {
        for t in [Tone::Tick, Tone::Go, Tone::Done, Tone::Finish] {
            let pcm = tone(t);
            let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((16000..=16384).contains(&peak), "{t:?} {peak}");
            assert!(pcm[0].abs() < 50 && pcm[pcm.len() - 1].abs() < 50, "{t:?}");
            // No jump between neighbouring samples bigger than a 1 kHz sine's.
            let jump = pcm.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
            assert!(jump < 3000, "{t:?} {jump}");
        }
        assert_eq!(tone(Tone::Tick).len(), 48 * 70);
        assert!(tone(Tone::Finish).len() > tone(Tone::Go).len());
    }

    #[test]
    fn mulaw_decodes_g711() {
        assert_eq!(mulaw(0xff), 0);
        assert_eq!(mulaw(0x7f), 0);
        assert_eq!(mulaw(0x80), 32124);
        assert_eq!(mulaw(0x00), -32124);
        assert_eq!(mulaw(0xfe), 8);
        assert_eq!(mulaw(0x7e), -8);
        assert_eq!(mulaw(0xef), 132);
        // Monotonic over the positive half.
        assert!((0x80u8..=0xff).rev().map(mulaw).collect::<Vec<_>>().windows(2).all(|w| w[0] <= w[1]));
    }

    /// Magnitude of `pcm` at `hz` (48 kHz), normalised so a sine of amplitude A gives A.
    fn level_at(pcm: &[i16], hz: f64) -> f64 {
        let (mut re, mut im) = (0f64, 0f64);
        for (i, &s) in pcm.iter().enumerate() {
            let ph = std::f64::consts::TAU * hz * i as f64 / 48_000.0;
            re += s as f64 * ph.cos();
            im += s as f64 * ph.sin();
        }
        2.0 * (re * re + im * im).sqrt() / pcm.len() as f64
    }

    #[test]
    fn upsample_keeps_a_sine_and_removes_its_image() {
        assert!(upsample(&[]).is_empty());
        assert_eq!(upsample(&[5, -5, 9]).len(), 6);
        for hz in [440.0, 1000.0, 6000.0] {
            let input: Vec<i16> = (0..24_000).map(|i| (10_000.0 * (std::f64::consts::TAU * hz * i as f64 / 24_000.0).sin()) as i16).collect();
            let out = upsample(&input);
            assert_eq!(out.len(), 48_000);
            let mid = &out[4800..43_200]; // a whole number of cycles, away from the edges
            let a = level_at(mid, hz);
            assert!((a - 10_000.0).abs() < 150.0, "{hz} Hz came out at {a}");
            let image = level_at(mid, 24_000.0 - hz);
            assert!(image < 10.0, "{hz} Hz left an image of {image}");
        }
        // DC passes unchanged and the edges fade, not ring.
        let out = upsample(&vec![1000; 200]);
        assert!(out[100..300].iter().all(|&s| (s - 1000).abs() <= 2));
        assert!(out[399].abs() < 1000);
    }
}
