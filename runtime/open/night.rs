//! The night light: the whole screen gets warmer, every picture and every app (25 December 2026, the owner: "the night button doesn't do
//! anything. If we have that button there it should turn the full phone into night shift mode, a blue light blocker").
//!
//! What is set, in the phone's own settings: `fp.nightLight` ("1": on), `fp.nightWarm` (0 to 100, 50 when nobody said), `fp.nightWhen`
//! ("" nobody but a finger, "sun" from sunset to sunrise in the city the clock goes by, "HH:MM-HH:MM"). The hours only turn the switch
//! at their two ends, so a finger always has the last word until the next one.
//!
//! `fp.nightPause` masks the result while the schedule runs. `fp.nightAdaptive` lets a dedicated sensor reduce warmth during those hours.
//! Display does it (SCREEN_NIGHT): on the Moto G Play 2024 its display engine multiplies the three colours of every pixel on the way
//! to the glass (DSPP_0's colour matrix, services/display/process.rs), at no cost. Where Display says that it cannot, the frames are
//! multiplied here as the last thing done to them (scanout.rs `compose_top`).
//!
//! Pure arithmetic, without the system: the host tests run it.
#[cfg(not(test))]
#[path = "../../system/compositor/motion_math.rs"]
#[allow(dead_code)]
mod motion_math;
#[cfg(not(test))]
use motion_math::{sinf, sqrtf};
#[cfg(test)]
fn sinf(x: f32) -> f32 {
    x.sin()
}
#[cfg(test)]
fn sqrtf(x: f32) -> f32 {
    x.sqrt()
}

/// How much of red, green and blue is left, of 255 each.
pub type Gains = [u8; 3];
pub const DAY: Gains = [255; 3];
/// White at the least warm end, in the middle and at the warmest: about 5600, 4100 and 2500 kelvin, as sRGB has them. (The same factor
/// of an encoded value is the same factor of its light at every brightness, so greys keep their one tint.)
const WARMS: [[f32; 3]; 3] = [[1.0, 0.935, 0.885], [1.0, 0.822, 0.655], [1.0, 0.632, 0.282]];

/// White under a night light `warm` (0 to 100), with `there` of it (0 none, 1 all).
pub fn gains(warm: u32, there: f32) -> Gains {
    let w = warm.min(100) as f32 / 50.0;
    let (from, k) = if w < 1.0 { (0, w) } else { (1, w - 1.0) };
    let there = there.clamp(0.0, 1.0);
    core::array::from_fn(|i| {
        let g = WARMS[from][i] + (WARMS[from + 1][i] - WARMS[from][i]) * k;
        ((1.0 - (1.0 - g) * there) * 255.0 + 0.5) as u8
    })
}
/// Red lowest, as SCREEN_NIGHT carries them.
pub fn packed(g: Gains) -> u32 {
    g[0] as u32 | (g[1] as u32) << 8 | (g[2] as u32) << 16
}
/// A row of the screen through them.
pub fn tint(row: &mut [u32], g: Gains) {
    // (255 is all of it: 256 parts)
    let k = |v: u8| v as u32 + (v >> 7) as u32;
    let (r, gg, b) = (k(g[0]), k(g[1]), k(g[2]));
    for p in row.iter_mut() {
        let v = *p;
        *p = 0xff00_0000 | ((v >> 16 & 255) * r >> 8) << 16 | ((v >> 8 & 255) * gg >> 8) << 8 | (v & 255) * b >> 8;
    }
}

const RAD: f32 = 0.017_453_29;

fn acosf(x: f32) -> f32 {
    let x = x.clamp(-1.0, 1.0);
    let a = if x < 0.0 { -x } else { x };
    let v = sqrtf(1.0 - a) * (1.570_728_8 + a * (-0.212_114_4 + a * (0.074_261 - 0.018_729_3 * a)));
    if x < 0.0 { 3.141_592_7 - v } else { v }
}
/// Sunset and sunrise there on the `day`-th day of the year (from 1), as minutes of the city's own day; `offset` its clock's minutes
/// before UTC. None: the sun does not set, or does not rise. Good to about three minutes.
pub fn sun(city: usize, day: u32, offset: i32) -> Option<(u32, u32)> {
    let (.., north, east) = *super::tz::TOWNS.get(city)?;
    let turn = 6.283_185_3 * (day as f32 - 81.0) / 365.0;
    let tilt = 23.45 * sinf(turn);
    // (how far the sun's noon is off the clock's)
    let late = 9.87 * sinf(2.0 * turn) - 7.53 * sinf(turn + 1.570_796_3) - 1.5 * sinf(turn);
    let (s, c) = (|d: f32| sinf(d * RAD), |d: f32| sinf((90.0 - d) * RAD));
    // it sets when its middle is 0.83 degrees under the horizon
    let cos = (s(-0.83) - s(north) * s(tilt)) / (c(north) * c(tilt));
    if !(-1.0..=1.0).contains(&cos) {
        return None;
    }
    let half = acosf(cos) / RAD * 4.0;
    let noon = 720.0 - 4.0 * east - late + offset as f32;
    let at = |m: f32| (m as i32).rem_euclid(1440) as u32;
    Some((at(noon + half), at(noon - half)))
}

/// From when to when it is on, as minutes of the day: what `fp.nightWhen` says, None when nobody but a finger turns it.
pub fn hours(when: &str, sun: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let time = |t: &str| {
        let (h, m) = t.split_once(':')?;
        let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    match when {
        // (where the sun does not set today: the usual hours)
        "sun" => Some(sun.unwrap_or((22 * 60, 7 * 60))),
        _ => {
            let (from, to) = when.split_once('-')?;
            let (from, to) = (time(from)?, time(to)?);
            (from != to).then_some((from, to))
        }
    }
}
/// Is it on at that minute, by its hours? They may go over midnight.
pub fn within((from, to): (u32, u32), minute: u32) -> bool {
    if from < to { (from..to).contains(&minute) } else { minute >= from || minute < to }
}

/// How long the screen takes to get warm or cool, and how often it takes a step on the way.
const FADE_NS: u64 = 900_000_000;
const STEP_NS: u64 = 33_000_000;
/// The hours are looked at so often.
const LOOK_NS: u64 = 20_000_000_000;

/// No current board supplies illuminance. Only a dedicated light sensor belongs here.
pub fn ambient_lux() -> Option<f32> { None }

/// Adapted from padresb's Night Light policy in VioletOS #420. Filter light
/// independently of the screen fade. A missing sensor leaves the schedule alone.
struct Ambient {
    gain: f32,
    last: Option<u64>,
}

impl Default for Ambient {
    fn default() -> Self { Self { gain: 1.0, last: None } }
}

impl Ambient {
    fn sample(&mut self, now: u64, lux: Option<f32>) {
        let dt = self.last.map_or(1.0, |last| now.saturating_sub(last).min(2_000_000_000) as f32 / 1e9);
        self.last = Some(now);
        let target = match lux.filter(|v| (0.0..=200_000.0).contains(v)) {
            Some(v) => 1.0 - 0.75 * ((v - 15.0) / 200.0).clamp(0.0, 1.0),
            None => 1.0,
        };
        let change = target - self.gain;
        if change.abs() >= 0.01 || target == 1.0 {
            self.gain += change * dt / (20.0 + dt);
            if 1.0 - self.gain < 0.0001 { self.gain = 1.0; }
        }
    }
}

/// Where the light is and where it goes.
#[derive(Default)]
pub struct Night {
    pub on: bool,
    pub warm: u32,
    /// What there is of it now, where that began and since when it goes to `on`.
    there: f32,
    from: f32,
    since: u64,
    goes: bool,
    next: u64,
    /// By its hours it was on when they were last looked at; and when they are next.
    inside: Option<bool>,
    look: u64,
    /// What Display was told last.
    said: Option<Gains>,
    /// The display engine does it.
    pub hardware: bool,
    paused: bool,
    adaptive: bool,
    ambient: Ambient,
}

impl Night {
    /// Pause masks the output only. The existing clock keeps the desired
    /// switch up to date, including across a midnight or a reboot.
    pub fn configure(&mut self, on: bool, warm: u32, paused: bool, adaptive: bool, now: u64) {
        self.paused = paused;
        self.adaptive = adaptive;
        self.set(on && !paused, warm, now);
    }

    /// What is set. True when something of it changes on the screen.
    pub fn set(&mut self, on: bool, warm: u32, now: u64) {
        let warm = warm.min(100);
        if on != self.on {
            (self.on, self.from, self.since, self.goes, self.next) = (on, self.there, now, true, now);
        }
        if warm != self.warm {
            self.warm = warm;
            self.next = now;
            self.goes |= self.there > 0.0;
        }
    }
    /// While a finger moves how warm it is: at once, and on.
    pub fn show(&mut self, warm: u32, now: u64) {
        if self.paused { return; }
        (self.on, self.warm, self.next) = (true, warm.min(100), now);
        if self.there < 1.0 && !self.goes {
            (self.from, self.since) = (self.there, now);
        }
        self.goes = true;
    }
    /// Its hours, at `minute` of the day: what the switch has to be turned to, when one of their ends was passed. `was`: whether
    /// they had been on when somebody last looked, also before the phone was off.
    pub fn hour(&mut self, hours: Option<(u32, u32)>, minute: u32, was: Option<bool>, now: u64) -> Option<bool> {
        self.look = now + LOOK_NS;
        let inside = hours.map(|h| within(h, minute));
        let before = self.inside.or(was);
        let turned = match (before, inside) {
            // (no hours any more: they had turned it on, so it goes off; nobody ever set any: nothing)
            (Some(true), None) => Some(false),
            (_, None) => None,
            (b, Some(i)) => (b.unwrap_or(false) != i).then_some(i),
        };
        self.inside = inside;
        turned
    }
    pub fn inside(&self) -> Option<bool> {
        self.inside
    }
    pub fn looks(&self, now: u64) -> bool {
        now >= self.look
    }
    /// The hours were set anew: look at once.
    pub fn look_now(&mut self) {
        self.look = 0;
    }
    /// One step on its way: what to tell Display, if that is something new.
    pub fn step(&mut self, now: u64) -> Option<Gains> {
        if self.goes && now >= self.next {
            let t = (now.saturating_sub(self.since) as f32 / FADE_NS as f32).min(1.0);
            // (slowly, fast, slowly: a change of light one does not notice begin)
            let k = t * t * (3.0 - 2.0 * t);
            self.there = self.from + (if self.on { 1.0 } else { 0.0 } - self.from) * k;
            self.goes = t < 1.0;
            self.next = now + STEP_NS;
        }
        if self.adaptive && self.on && self.inside == Some(true) {
            // Use the existing display tick. No extra wakeup on a board without a sensor.
            if self.ambient.last.is_none_or(|t| now.saturating_sub(t) >= 1_000_000_000) {
                self.ambient.sample(now, ambient_lux());
            }
        } else {
            self.ambient = Ambient::default();
        }
        let g = gains(self.warm, self.there * self.ambient.gain);
        (self.said != Some(g) && !(self.said.is_none() && g == DAY)).then(|| {
            self.said = Some(g);
            g
        })
    }
    /// Display may have forgotten it (it was started anew, the screen was off).
    pub fn again(&mut self) {
        self.said = None;
    }
    pub fn deadline(&self) -> u64 {
        if self.goes { self.next } else { self.look }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    #[test]
    fn night_light_pause_schedule_resume_and_wake() {
        let mut n = Night::default();
        let hours = Some((1320, 420));
        n.configure(true, 72, false, true, 0);
        assert_eq!(n.hour(hours, 1370, Some(true), 0), None);
        assert_eq!(n.step(1000 * MS), Some(gains(72, 1.0)));
        n.configure(true, 72, true, true, 1100 * MS);
        n.show(95, 1200 * MS);
        assert_eq!(n.step(2200 * MS), Some(DAY));
        assert_eq!(n.hour(hours, 430, Some(true), 2300 * MS), Some(false));
        assert_eq!(n.hour(hours, 1330, Some(false), 2400 * MS), Some(true));
        assert_eq!(n.step(3500 * MS), None);
        n.configure(true, 72, false, true, 3600 * MS);
        assert_eq!(n.step(4700 * MS), Some(gains(72, 1.0)));
        n.again();
        assert_eq!(n.step(4800 * MS), Some(gains(72, 1.0)));
    }

    #[test]
    fn night_light_lux_is_bounded_smooth_and_optional() {
        let mut a = Ambient::default();
        for lux in [None, Some(f32::NAN), Some(-1.0), Some(300_000.0)] {
            a.sample(0, lux);
            assert_eq!(a.gain, 1.0);
        }
        a.sample(3600_000 * MS, Some(500.0));
        assert!((0.93..1.0).contains(&a.gain));
        for i in 1..=200 { a.sample((3600 + i) * 1000 * MS, Some(100.0)); }
        let before = a.gain;
        for i in 1..=30 {
            a.sample((3800 + i) * 1000 * MS, Some(if i % 2 == 0 { 99.0 } else { 101.0 }));
            assert!((before - a.gain).abs() < 0.01);
        }
        for i in 1..=200 { a.sample((3830 + i) * 1000 * MS, None); }
        assert_eq!(a.gain, 1.0);
    }

    #[test]
    fn white_gets_warmer_and_black_stays_black() {
        assert_eq!(gains(50, 0.0), DAY);
        let mut last = [256u32; 3];
        for warm in 0..=100 {
            let g = gains(warm, 1.0);
            assert_eq!(g[0], 255, "red is never less: the screen does not get dark");
            assert!(g[1] >= g[2] && u32::from(g[1]) <= last[1] && u32::from(g[2]) <= last[2], "{warm}: {g:?}");
            last = g.map(u32::from);
        }
        assert!(gains(100, 1.0)[2] < 80 && gains(0, 1.0)[2] > 220);
        let mut row = [0xffff_ffff, 0xff00_0000, 0xff80_8080, 0x0012_3456];
        tint(&mut row, gains(50, 1.0));
        assert_eq!(row[1], 0xff00_0000);
        assert_eq!(row[0] >> 16 & 255, 255);
        let same = |p: u32| ((p >> 8 & 255) as f32 / (p >> 16 & 255) as f32, (p & 255) as f32 / (p >> 16 & 255) as f32);
        let (white, grey) = (same(row[0]), same(row[2]));
        assert!((white.0 - grey.0).abs() < 0.02 && (white.1 - grey.1).abs() < 0.02, "one tint for every grey: {white:?} {grey:?}");
        let mut row = [0xff12_3456];
        tint(&mut row, DAY);
        assert_eq!(row[0], 0xff12_3456, "by day nothing is changed");
    }

    #[test]
    fn it_comes_and_goes_softly_and_can_be_turned_round() {
        let mut n = Night { warm: 50, ..Night::default() };
        assert_eq!(n.step(0), None, "nothing to say by day");
        n.set(true, 50, 1000 * MS);
        let (mut last, mut said) = (255, 0);
        for ms in 1000..2100 {
            if let Some(g) = n.step(ms * MS) {
                assert!(g[2] <= last && last - g[2] < 12, "in small steps: {last} -> {}", g[2]);
                (last, said) = (g[2], said + 1);
            }
        }
        assert!((15..=30).contains(&said) && last == gains(50, 1.0)[2]);
        assert!(n.step(3000 * MS).is_none() && n.deadline() == 0);
        // off, and on again half way: it goes on from where it is
        n.set(false, 50, 3000 * MS);
        for ms in 3000..3450 {
            n.step(ms * MS);
        }
        let half = n.there;
        assert!((0.2..0.8).contains(&half));
        n.set(true, 50, 3450 * MS);
        n.step(3451 * MS);
        assert!((n.there - half).abs() < 0.01);
        // Display started anew: it is told again
        n.step(9000 * MS);
        assert!(n.step(9001 * MS).is_none());
        n.again();
        assert_eq!(n.step(9002 * MS), Some(gains(50, 1.0)));
    }

    #[test]
    fn a_finger_sees_at_once_how_warm_it_is() {
        let mut n = Night { warm: 50, ..Night::default() };
        n.show(80, 0);
        for ms in 0..1000 {
            n.step(ms * MS);
        }
        assert_eq!(n.step(1000 * MS), None);
        n.show(81, 1001 * MS);
        assert_eq!(n.step(1001 * MS), Some(gains(81, 1.0)), "without a fade");
        n.set(true, 30, 1002 * MS);
        assert_eq!(n.step(1040 * MS), Some(gains(30, 1.0)));
    }

    #[test]
    fn its_hours_turn_the_switch_at_their_ends_only() {
        assert_eq!(hours("", None), None);
        assert_eq!(hours("22:00-07:30", None), Some((1320, 450)));
        assert_eq!(hours("sun", Some((1000, 400))), Some((1000, 400)));
        for bad in ["24:00-07:00", "7-8", "sun-", "22:00-22:00", "x"] {
            assert_eq!(hours(bad, None), None, "{bad}");
        }
        let h = hours("22:00-07:30", None);
        let mut n = Night::default();
        assert_eq!(n.hour(h, 1319, None, 0), None);
        assert_eq!(n.hour(h, 1320, None, 1), Some(true));
        assert_eq!(n.hour(h, 1400, None, 2), None, "somebody may have turned it off since: that holds");
        assert_eq!(n.hour(h, 10, None, 3), None);
        assert_eq!(n.hour(h, 450, None, 4), Some(false));
        // the phone was off while it should have come on, and it had not been on before
        assert_eq!(Night::default().hour(h, 1430, Some(false), 0), Some(true));
        // it was on already, and somebody had turned it off before the restart
        assert_eq!(Night::default().hour(h, 1430, Some(true), 0), None);
        // no hours any more
        let mut n = Night::default();
        assert_eq!((n.hour(h, 1430, None, 0), n.hour(None, 1431, None, 1), n.hour(None, 1432, None, 2)), (Some(true), Some(false), None));
        assert_eq!(Night::default().hour(None, 5, None, 0), None);
    }

    #[test]
    fn the_sun_sets_when_it_does() {
        // (sunset and sunrise as almanacs have them, to a few minutes)
        let near = |got: Option<(u32, u32)>, set: u32, rise: u32| {
            let (s, r) = got.unwrap();
            assert!(s.abs_diff(set) <= 6 && r.abs_diff(rise) <= 6, "set {}:{:02} rise {}:{:02}", s / 60, s % 60, r / 60, r % 60);
        };
        near(sun(15, 355, 60), 15 * 60 + 54, 8 * 60 + 15); // Berlin, 21 December
        near(sun(15, 172, 120), 21 * 60 + 33, 4 * 60 + 43); // Berlin, 21 June
        near(sun(4, 172, -240), 20 * 60 + 31, 5 * 60 + 25); // New York, 21 June
        near(sun(17, 355, 660), 20 * 60 + 5, 5 * 60 + 41); // Sydney, 21 December
        near(sun(0, 79, -420), 19 * 60 + 21, 7 * 60 + 14); // San Francisco, 20 March
        assert!(sun(super::super::tz::TOWNS.len(), 1, 0).is_none());
        // everywhere at the equinox it sets about six in the evening by the clock there: no city lies where another does
        for (i, town) in super::super::tz::TOWNS.iter().enumerate() {
            let ahead = super::super::tz::offset_secs(i, 1_800_014_400) / 60;
            let (set, rise) = sun(i, 80, ahead as i32).unwrap();
            assert!((16 * 60 + 50..20 * 60 + 40).contains(&set) && (4 * 60 + 40..8 * 60 + 40).contains(&rise), "{}: {}:{:02}", town.0, set / 60, set % 60);
        }
        assert!(within(hours("sun", sun(15, 359, 60)).unwrap(), 17 * 60));
    }
}
