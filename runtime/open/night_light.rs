//! Sample on the existing status clock. The Open Runtime owns preferences and
//! wall time. Display receives only a bounded pair of channel attenuations.

#[allow(dead_code)]
#[path = "../../system/compositor/night_light.rs"]
pub mod policy;
use policy::{Ambient, Control, Mode, Settings, Tone};

pub const KEY: &str = "display.night";
const SECOND: u64 = 1_000_000_000;

/// Neither handset nor Preview currently exports illuminance to VioletOS.
/// A future dedicated ambient-light driver can supply lux here. A missing
/// sample deliberately follows the schedule. No camera or app sensor access.
pub fn ambient_lux() -> Option<f32> { None }

pub struct Controller {
    settings: Option<Settings>,
    ambient: Ambient,
    checked: Option<u64>,
    sent: Tone,
}

impl Default for Controller {
    fn default() -> Self {
        Self { settings: None, ambient: Ambient::default(), checked: None, sent: Tone::NEUTRAL }
    }
}

impl Controller {
    pub fn unloaded(&self) -> bool { self.settings.is_none() }

    pub fn invalidate(&mut self) {
        self.settings = None;
        self.checked = None;
        self.ambient = Ambient::default();
    }

    pub fn load(&mut self, value: &str) {
        self.settings = Some(value.parse().unwrap_or_default());
    }

    pub fn accepted(&mut self, tone: Tone) { self.sent = tone; }

    /// Sleep, clock corrections and city changes never accumulate local time.
    /// The ambient filter alone needs elapsed time, from the monotonic clock.
    pub fn tick(&mut self, now: u64, utc: i64, city: usize, lux: impl FnOnce() -> Option<f32>) -> Option<Tone> {
        let settings = self.settings?;
        let inactive = settings.mode == Mode::Off || settings.control == Control::Pause || settings.percent == 0;
        if inactive && !self.sent.active() { return None; }
        let elapsed = self.checked.map_or(SECOND, |t| now.saturating_sub(t));
        if elapsed < SECOND { return None; }
        self.checked = Some(now);
        let tone = if inactive {
            Tone::NEUTRAL
        } else {
            let second = (utc + super::tz::offset_secs(city, utc)).rem_euclid(86_400) as u32;
            let reading = if settings.needs_ambient(second) { lux() } else { None };
            self.ambient.sample(settings, second, (elapsed / 1_000_000).min(u32::MAX as u64) as u32, reading)
        };
        (tone != self.sent).then_some(tone)
    }
}
