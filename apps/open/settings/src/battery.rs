//! Settings › Battery. Use the status and power replies Settings already reads.
//! Keep just the recent levels in this process, with gaps across lost readings.
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use super::{pages, studio};
use violet::{
    faceplate::{self as fp, parts, tokens::layout, Typography, SCALE},
    Canvas,
};

mod course;
pub use course::{Course, H as COURSE_H};

type Fields = HashMap<String, String>;

pub fn level(status: &Fields, power: &Fields) -> i32 {
    [status, power].iter().find_map(|src| {
        src.get("battery")?.parse().ok().filter(|p| (0..=100).contains(p))
    }).unwrap_or(-1)
}

#[derive(Clone, Default, PartialEq)]
pub struct Readings {
    mv: Option<i32>,
    ma: Option<i32>,
    temp_mc: Option<i32>,
    source: Option<&'static str>,
    simulated: bool,
}

impl Readings {
    pub fn parse(status: &Fields, power: &Fields) -> Self {
        // input_ma, charge_ma and vreg_mv are limits set on the charger.
        // Only the signed battery_ma and measured battery_mv describe the cell.
        let mv = status.get("battery_mv").and_then(|v| v.parse().ok()).filter(|v| (2500..=5000).contains(v));
        let ma = status.get("battery_ma").and_then(|v| v.parse().ok()).filter(|v| (-10_485..=10_485).contains(v));
        // Power reports sensor=0 for absent, 2 for failed. Either can carry
        // a numeric temperature left over from an earlier sample.
        let temp_mc = power.get("temp_mc").and_then(|v| v.parse().ok())
            .filter(|v| power.get("sensor").is_some_and(|s| s == "1") && (-40_000..=100_000).contains(v));
        let source = match power.get("source").map(String::as_str) {
            Some("usb") => Some("USB"),
            Some("adapter") => Some("Power adapter"),
            Some("detecting") => Some("Detecting"),
            _ => None,
        };
        let simulated = status.get("emulator").is_some_and(|s| s == "1");
        Self { mv, ma, temp_mc, source, simulated }
    }

    pub fn caption(&self, charge: &str) -> String {
        let state = pages::charge_label(charge).unwrap_or(match charge {
            "unplugged" | "discharging" => "on battery",
            _ if self.simulated => "simulated reading",
            _ => "charging status unavailable",
        });
        match self.source {
            Some(source) if matches!(charge, "charging" | "full" | "not-charging") => format!("{state} · {source}"),
            _ => state.into(),
        }
    }

    pub fn rows(&self) -> [(&'static str, String); 3] {
        let current = match self.ma {
            Some(ma) if ma < 0 => "Current out",
            Some(ma) if ma > 0 => "Current in",
            _ => "Current",
        };
        let missing = || "Unavailable".to_owned();
        [
            ("Voltage", self.mv.map_or_else(missing, |mv| format!("{:.3} V", mv as f64 / 1000.0))),
            (current, self.ma.map_or_else(missing, |ma| format!("{} mA", ma.abs()))),
            ("Temperature", self.temp_mc.map_or_else(missing, |mc| format!("{:.1} °C", mc as f64 / 1000.0))),
        ]
    }
}

const INTERVAL: Duration = Duration::from_secs(30);
const WINDOW: Duration = Duration::from_secs(30 * 60);
const LIMIT: usize = (WINDOW.as_secs() / INTERVAL.as_secs()) as usize + 1;

#[derive(Clone, Copy, PartialEq)]
struct Sample {
    at: Instant,
    percent: i32,
    gap: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct History {
    samples: VecDeque<Sample>,
    paused: bool,
    behind: bool,
}

impl History {
    /// A trusted prompt can cover Settings while status still says focused=1.
    /// Only the matching lifecycle event can resume sampling. Keep the gap
    /// even if the prompt closed before the next refresh.
    pub fn set_behind(&mut self, behind: bool) {
        self.behind = behind;
        self.paused |= behind;
    }

    /// Take a point every 30 seconds and on changes. Bound both the age and
    /// count, including on a noisy gauge. Never interpolate across a pause.
    pub fn record(&mut self, now: Instant, percent: i32) {
        while self.samples.front().is_some_and(|s| now.duration_since(s.at) > WINDOW) {
            self.samples.pop_front();
        }
        if self.behind || !(0..=100).contains(&percent) {
            self.paused = true;
            return;
        }
        let mut gap = self.paused;
        self.paused = false;
        if let Some(last) = self.samples.back() {
            let elapsed = now.duration_since(last.at);
            if !gap && percent == last.percent && elapsed < INTERVAL {
                return;
            }
            gap |= elapsed > INTERVAL * 2;
        }
        if self.samples.len() == LIMIT {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { at: now, percent, gap });
    }

    /// A labelled, expanded y axis makes a one-point change visible without
    /// magnifying it to the full height of the plot.
    fn bounds(&self) -> (i32, i32) {
        let low = self.samples.iter().map(|s| s.percent).min().unwrap_or(0);
        let high = self.samples.iter().map(|s| s.percent).max().unwrap_or(100);
        let bottom = ((low - 1).max(0) / 5 * 5).min(90);
        let top = ((high + 5) / 5 * 5).clamp(bottom + 10, 100);
        (bottom, top)
    }
}

pub const HEIGHT: f32 = 164.0;

pub fn draw(cv: &mut Canvas, f: &Typography, y: f32, history: &History) {
    let b = fp::b();
    let (x, w, pad) = if studio::on() {
        fp::studio::tile(cv, studio::X, y, studio::W, HEIGHT, b.key);
        (studio::X, studio::W, studio::IN)
    } else {
        fp::plate(cv, fp::bounds(layout::MARGIN, y, parts::FULL, HEIGHT), b.key);
        (layout::MARGIN, parts::FULL, layout::PAD)
    };
    let left = x + pad;
    let right = x + w - pad;
    let title = fp::t().label;
    let small = parts::caption_style();
    let header = y + 16.0;
    let footer = y + HEIGHT - 14.0 - small.line;
    f.label(cv, title, "Charge history", left, header, b.ink_1);

    let samples = &history.samples;
    let Some((first, last)) = samples.front().zip(samples.back()).filter(|_| !history.paused) else {
        parts::one_line_mid(cv, f, small, "Battery level unavailable", left, right, header + 68.0, b.ink_2);
        return;
    };
    let span = last.at.duration_since(first.at);
    let change = last.percent - first.percent;
    let trend = match change {
        _ if span.is_zero() => "First sample".to_string(),
        0 if samples.iter().any(|s| s.percent != first.percent) => "No net change".to_string(),
        0 => "Steady".to_string(),
        1 => "Up 1 point".to_string(),
        -1 => "Down 1 point".to_string(),
        n if n > 0 => format!("Up {n} points"),
        n => format!("Down {} points", -n),
    };
    f.label_end(cv, small, &trend, right, header + (title.line - small.line) / 2.0, b.ink_2);

    let (low, high) = history.bounds();
    let top = header + title.line + 18.0;
    let bottom = footer - 17.0;
    let start = left + f.width(small, "100%") + 10.0;
    let end = right - 5.0;
    let grid = violet::mix(b.key, b.ink_1, 0.15);
    for (value, y) in [(high, top), (low, bottom)] {
        f.label(cv, small, &format!("{value}%"), left, y - small.line / 2.0, b.ink_2);
        cv.line(start * SCALE, y * SCALE, end * SCALE, y * SCALE, SCALE, grid);
    }

    let mut prev = None;
    for s in samples {
        let age = last.at.duration_since(s.at).as_secs_f32();
        let fraction = age / span.as_secs_f32().max(f32::EPSILON);
        let x = (end - (end - start) * fraction) * SCALE;
        let y = (bottom - (bottom - top) * (s.percent - low) as f32 / (high - low) as f32) * SCALE;
        if let Some((px, py)) = prev.filter(|_| !s.gap) {
            cv.line(px, py, x, y, 2.0 * SCALE, b.ink_1);
        }
        cv.circle(x, y, 1.5 * SCALE, b.ink_1);
        prev = Some((x, y));
    }
    if let Some((x, y)) = prev {
        cv.circle(x, y, 6.0 * SCALE, b.key);
        cv.circle(x, y, 4.0 * SCALE, b.ink_1);
    }
    let ago = match span.as_secs() {
        _ if span.is_zero() => "Sampling every 30 seconds".to_owned(),
        0 => "Just now".to_owned(),
        n if n < 60 => format!("{n} s ago"),
        n => format!("{} min ago", n / 60),
    };
    f.label(cv, small, &ago, left, footer, b.ink_2);
    f.label_end(cv, small, "Now", right, footer, b.ink_2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::fields;

    #[test]
    fn valid_levels_include_empty_and_full_and_fall_back_to_power() {
        let power = fields("battery=83");
        assert_eq!(level(&fields("battery=0"), &power), 0);
        assert_eq!(level(&fields("battery=100"), &power), 100);
        for st in ["", "battery=101", "battery=-1", "battery=n/a"] {
            assert_eq!(level(&fields(st), &power), 83);
            assert_eq!(level(&fields(st), &fields("battery=-1")), -1);
        }
    }

    #[test]
    fn measured_values_distinguish_direction_zero_and_missing() {
        let readings = |ma| Readings::parse(
            &fields(&format!("battery_mv=3910 battery_ma={ma}")),
            &fields("source=usb sensor=1 temp_mc=28700 charge_ma=1500 input_ma=1800 vreg_mv=4400"),
        );
        assert_eq!(readings(478).caption("charging"), "charging · USB");
        assert_eq!(readings(478).rows(), [
            ("Voltage", "3.910 V".into()), ("Current in", "478 mA".into()), ("Temperature", "28.7 °C".into()),
        ]);
        assert_eq!(readings(-152).rows()[1], ("Current out", "152 mA".into()));
        assert_eq!(readings(0).rows()[1], ("Current", "0 mA".into()));
        assert_eq!(readings(0).caption("unplugged"), "on battery");
        assert_eq!(readings(0).caption("too-hot"), "paused · too warm");
        assert_eq!(readings(0).caption("no-temperature"), "paused · no sensor");
        assert_eq!(readings(0).caption("fault"), "charger fault");
    }

    #[test]
    fn missing_sensors_do_not_show_charger_limits_or_a_stale_temperature() {
        let limits = "source=none charge_ma=1500 input_ma=1800 vreg_mv=4400";
        for status in ["", "emulator=1 battery=82", "battery_mv=2499 battery_ma=-2147483648", "battery_mv=5001 battery_ma=10486"] {
            for thermal in ["", "sensor=0 temp_mc=0", "sensor=2 temp_mc=30500", "sensor=1 temp_mc=-2147483648"] {
                let r = Readings::parse(&fields(status), &fields(&format!("{limits} {thermal}")));
                assert!(r.rows().iter().all(|(_, value)| value == "Unavailable"));
            }
        }
        assert_eq!(Readings::parse(&fields("emulator=1"), &fields(limits)).caption("none"), "simulated reading");
        assert_eq!(Readings::default().caption(""), "charging status unavailable");
        let r = Readings::parse(&fields("battery_mv=3729"), &fields("sensor=1 temp_mc=0"));
        assert_eq!(r.rows()[1].1, "Unavailable");
        assert_eq!(r.rows()[2].1, "0.0 °C");
    }

    #[test]
    fn samples_obey_time_level_interruptions_and_expiry() {
        let mut h = History::default();
        let now = Instant::now();
        let sample = |h: &mut History, seconds, level| h.record(now + Duration::from_secs(seconds), level);
        sample(&mut h, 0, 94);
        sample(&mut h, 3, 94);
        assert_eq!(h.samples.len(), 1);
        sample(&mut h, 30, 94);
        sample(&mut h, 33, 93);
        assert_eq!(h.samples.len(), 3);
        assert!(!h.samples.back().unwrap().gap);
        sample(&mut h, 36, -1);
        assert!(h.paused);
        sample(&mut h, 39, 93);
        assert!(h.samples.back().unwrap().gap);
        sample(&mut h, 180, 91);
        assert!(h.samples.back().unwrap().gap);
        assert_eq!(h.samples.len(), 5);
        h.record(now + WINDOW * 2, 64);
        assert_eq!(h.samples.len(), 1);
        assert_eq!(h.samples.back().unwrap().percent, 64);
    }

    #[test]
    fn a_trusted_prompt_blocks_valid_readings_until_focus_returns() {
        let mut history = History::default();
        let now = Instant::now();
        history.record(now, 84);
        history.set_behind(true);
        // The screen is on and the runtime can still report focused=1.
        // Each status refresh carries the existing history into the next one.
        for secs in [3, 6, 33] {
            let mut next = std::mem::take(&mut history);
            next.record(now + Duration::from_secs(secs), 83);
            assert!(next.paused);
            assert_eq!(next.samples.len(), 1);
            history = next;
        }
        history.set_behind(false);
        history.record(now + Duration::from_secs(36), 82);
        assert_eq!(history.samples.len(), 2);
        assert!(history.samples.back().unwrap().gap);
        assert!(!history.paused);
        history.record(now + Duration::from_secs(39), 81);
        assert!(!history.samples.back().unwrap().gap);
        history.set_behind(true);
        history.set_behind(false);
        history.record(now + Duration::from_secs(40), 81);
        assert!(history.samples.back().unwrap().gap);
    }

    #[test]
    fn noisy_gauge_is_bounded_and_axis_includes_all_levels() {
        let mut h = History::default();
        let now = Instant::now();
        for i in 0..=200 {
            let percent = i % 101;
            h.record(now + Duration::from_secs(i as u64), percent);
            let (low, high) = h.bounds();
            assert!(low >= 0 && high <= 100 && high - low >= 10);
            assert!(h.samples.iter().all(|s| (low..=high).contains(&s.percent)));
        }
        assert_eq!(h.samples.len(), LIMIT);
    }
}
