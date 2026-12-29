//! Night Light settings, policy and output transform shared with Settings and
//! the Open Runtime. Callers supply local time and, where available, a dedicated
//! ambient-light reading in lux.
//! This module performs no I/O and owns no image, surface or sensor.

use core::{fmt, str::FromStr};

const DAY: u32 = 24 * 60 * 60;
const FADE: u32 = 30 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Scheduled,
    Adaptive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Run,
    Pause,
    Warm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    pub start: u32, // local seconds after midnight
    pub end: u32,
    pub percent: u8,
    pub control: Control,
}

impl Default for Settings {
    fn default() -> Self {
        Self { mode: Mode::Off, start: 20 * 3600, end: 7 * 3600, percent: 70, control: Control::Run }
    }
}

pub fn clock(hm: &str) -> Option<u32> {
    let [h, hh, b':', m, mm] = *hm.as_bytes() else { return None };
    if ![h, hh, m, mm].iter().all(u8::is_ascii_digit) { return None; }
    let hour = (h - b'0') * 10 + hh - b'0';
    let minute = (m - b'0') * 10 + mm - b'0';
    (hour < 24 && minute < 60).then_some(hour as u32 * 3600 + minute as u32 * 60)
}

/// One complete setting, e.g. `adaptive,20:00,07:00,70,run`. Pausing preserves
/// mode, schedule and strength. A malformed or absent value can default to Off.
impl FromStr for Settings {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut fields = text.split(',');
        let mode = match fields.next() {
            Some("off") => Mode::Off,
            Some("scheduled") => Mode::Scheduled,
            Some("adaptive") => Mode::Adaptive,
            _ => return Err("expected off, scheduled or adaptive"),
        };
        let start = fields.next().and_then(clock).ok_or("expected start HH:MM")?;
        let end = fields.next().and_then(clock).ok_or("expected end HH:MM")?;
        if start == end { return Err("start and end must differ"); }
        let percent = fields.next().and_then(|s| s.parse::<u8>().ok()).filter(|&n| n <= 100).ok_or("expected 0..100")?;
        let control = match fields.next() {
            Some("run") => Control::Run,
            Some("pause") => Control::Pause,
            Some("warm") if mode != Mode::Off => Control::Warm,
            _ => return Err("expected run, pause or warm"),
        };
        if fields.next().is_some() { return Err("unexpected setting"); }
        Ok(Self { mode, start, end, percent, control })
    }
}

impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = match self.mode { Mode::Off => "off", Mode::Scheduled => "scheduled", Mode::Adaptive => "adaptive" };
        write!(f, "{mode},{:02}:{:02},{:02}:{:02},{},{}", self.start / 3600, self.start / 60 % 60,
            self.end / 3600, self.end / 60 % 60, self.percent, match self.control {
                Control::Run => "run", Control::Pause => "pause", Control::Warm => "warm",
            })
    }
}

impl Settings {
    pub fn needs_ambient(self, second: u32) -> bool {
        self.mode == Mode::Adaptive && self.control == Control::Run && self.amount(second) > 0.0
    }

    /// Ease in and out *inside* the selected interval. Short evenings meet
    /// at their midpoint. Local times outside the day fail closed.
    fn amount(self, second: u32) -> f32 {
        if self.control == Control::Pause || self.mode == Mode::Off || second >= DAY { return 0.0; }
        if self.control == Control::Warm { return self.percent as f32 / 100.0; }
        let length = (self.end + DAY - self.start) % DAY;
        let elapsed = (second + DAY - self.start) % DAY;
        if elapsed >= length { return 0.0; }
        let fade = FADE.min(length / 2);
        let x = elapsed.min(length - elapsed).min(fade) as f32 / fade as f32;
        x * x * (3.0 - 2.0 * x) * (self.percent as f32 / 100.0)
    }
}

/// Smooth the brightness estimate independently of frame rate. Dark rooms get
/// the requested warmth. Above 215 lux reduce it to a quarter. Missing samples
/// ease back to the schedule, and no sensor at all is identical to Scheduled.
pub struct Ambient {
    gain: f32,
}

impl Default for Ambient {
    fn default() -> Self { Self::new() }
}

impl Ambient {
    pub const fn new() -> Self { Self { gain: 1.0 } }

    pub fn sample(&mut self, settings: Settings, second: u32, elapsed_ms: u32, lux: Option<f32>) -> Tone {
        let amount = settings.amount(second);
        if settings.mode != Mode::Adaptive || settings.control != Control::Run || amount == 0.0 {
            self.gain = 1.0;
        } else {
            let target = match lux.filter(|v| (0.0..=200_000.0).contains(v)) {
                Some(v) => 1.0 - 0.75 * ((v - 15.0) / 200.0).clamp(0.0, 1.0),
                None => 1.0,
            };
            // Bound a single reading after a long sleep. Ignore small variations
            // near equilibrium but always return to the exact scheduled value.
            let dt = elapsed_ms.min(2000) as f32;
            let change = target - self.gain;
            if change.abs() >= 0.01 || target == 1.0 {
                self.gain += change * dt / (20_000.0 + dt);
                if 1.0 - self.gain < 0.0001 { self.gain = 1.0; }
            }
        }
        Tone::new(amount * self.gain)
    }
}

/// Fixed gains applied after the app and trusted UI are combined. At maximum
/// warmth white becomes #ffd7a5. Preserve red, alpha and black exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tone {
    green: u32,
    blue: u32,
}

impl Tone {
    pub const NEUTRAL: Self = Self { green: 256, blue: 256 };

    pub fn active(self) -> bool { self != Self::NEUTRAL }

    /// RGB multipliers in units of 1/256 for a post-blend display stage.
    pub fn gains(self) -> [u32; 3] { [256, self.green, self.blue] }

    // Send only changes that actually affect output. Zero is identity. Reject
    // values outside the warm curve, including arbitrary tints of trusted UI.
    pub fn encode(self) -> u32 { (256 - self.green) << 8 | (256 - self.blue) }

    pub fn decode(word: u32) -> Option<Self> {
        let (g, b) = (word >> 8, word & 255);
        if g > 40 || b > 90 || (9 * g).abs_diff(4 * b) > 6 { return None; }
        Some(Self { green: 256 - g, blue: 256 - b })
    }

    fn new(amount: f32) -> Self {
        Self { green: 256 - (40.0 * amount + 0.5) as u32, blue: 256 - (90.0 * amount + 0.5) as u32 }
    }

    /// Whole rows from Display's private, unfiltered composition. One store
    /// per pixel, including on panels whose framebuffer is device memory.
    pub fn render(self, out: &mut [u32], source: &[u32]) {
        // Handset Display is built for minimum code size. Explicitly widen
        // and round 16 BGRA pixels at a time there. Device scanout requires
        // aligned stores. Production rows are multiples of 64 bytes.
        #[cfg(all(target_arch = "aarch64", target_feature = "neon", target_endian = "little"))]
        let done = {
            use core::arch::aarch64::*;
            #[inline]
            unsafe fn channel(c: uint8x16_t, gain: u16) -> uint8x16_t {
                let lo = vmulq_n_u16(vmovl_u8(vget_low_u8(c)), gain);
                let hi = vmulq_n_u16(vmovl_high_u8(c), gain);
                vcombine_u8(vrshrn_n_u16::<8>(lo), vrshrn_n_u16::<8>(hi))
            }
            let end = out.len().min(source.len()) / 16 * 16;
            let mut i = 0;
            if out.as_ptr() as usize & 15 == 0 {
                while i < end {
                    // SAFETY: i..i+16 is in both disjoint slices, and each
                    // store starts at a multiple of 16 bytes.
                    unsafe {
                        let mut p = vld4q_u8(source.as_ptr().add(i).cast());
                        p.0 = channel(p.0, self.blue as u16);
                        p.1 = channel(p.1, self.green as u16);
                        vst4q_u8(out.as_mut_ptr().add(i).cast(), p);
                    }
                    i += 16;
                }
            }
            i
        };
        #[cfg(not(all(target_arch = "aarch64", target_feature = "neon", target_endian = "little")))]
        let done = 0;
        for (dst, &src) in out.iter_mut().zip(source).skip(done) {
            *dst = self.pixel(src);
        }
    }

    #[inline]
    pub fn pixel(self, argb: u32) -> u32 {
        let green = (((argb >> 8) & 255) * self.green + 128) >> 8;
        let blue = ((argb & 255) * self.blue + 128) >> 8;
        (argb & 0xffff_0000) | (green << 8) | blue
    }
}
