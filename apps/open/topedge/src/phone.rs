//! What the phone says of itself, asked on a thread of its own: a frame never waits for an answer. The same thread carries
//! out what the edge wants done, in order; of two volumes only the later.
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use violet::sys;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Radio {
    On,
    Off,
    Pending,
    #[default]
    Unavailable,
}

impl Radio {
    pub fn read(value: Option<&String>) -> Self {
        match value.map(String::as_str) {
            // Fogona's Bluetooth can sleep while enabled.
            Some("1" | "joined" | "auto") => Self::On,
            Some("0") => Self::Off,
            Some("pending") => Self::Pending,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Facts {
    pub known: bool,
    pub battery: i32,
    pub charging: bool,
    /// Something that could charge it is on the cable, whatever the charger makes of it at the moment.
    pub plugged: bool,
    /// "Full at 16:40", or what charges it.
    pub full_line: String,
    /// "About 50 minutes".
    pub left_line: String,
    pub wifi: Radio,
    pub bluetooth: Radio,
    pub bright: i32,
    pub volume: (i32, i32),
    pub time: String,
    pub day: String,
    /// The Mac Violet is on, and whether it is there now; None: none was ever connected.
    pub mac: Option<(String, bool)>,
    /// The night light is on, and how warm it is (0 to 100).
    pub night: bool,
    pub warm: i32,
    /// The pages are dark.
    pub dark: bool,
    /// What stands in the control center, and where (controls.rs `Layout`).
    pub controls: String,
}

/// The Moto G Play's cell, in mAh; the Pure's is a fifth smaller, and the hour that follows from it a fifth earlier.
const CELL: f32 = 5000.0;

fn number(f: &std::collections::HashMap<String, String>, k: &str) -> i32 {
    f.get(k).and_then(|v| v.parse().ok()).unwrap_or(-1)
}

/// The phone's own time as its band writes it (twelve hours, or twenty-four when that is set) and the day.
pub fn clock(city: usize, at: i64, all_day: bool) -> Option<(String, String)> {
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let l = violet::time::local(violet::time::zone(city), at)?;
    let hour = if all_day { l.hour } else { (l.hour + 11) % 12 + 1 };
    Some((format!("{hour}:{:02}", l.minute), format!("{} {} {}", DAYS[l.weekday], l.day, MONTHS[l.month as usize - 1])))
}

/// How long until full: the last fifth goes slower.
pub fn hours_to_full(level: i32, ma: i32) -> Option<f32> {
    let (level, ma) = (level.clamp(0, 100) as f32, ma as f32);
    (ma >= 100.0 && level < 100.0).then(|| ((80.0 - level).max(0.0) + (100.0 - level.max(80.0)) * 1.9) / 100.0 * CELL / ma)
}
pub fn about(minutes: f32) -> String {
    let m = minutes.max(1.0);
    match m {
        m if m < 55.0 => format!("About {} minutes", ((m / 5.0).round() * 5.0).max(5.0) as i32),
        m if m < 80.0 => "About an hour".into(),
        m => format!("About {} hours", (m / 60.0).round().max(2.0) as i32),
    }
}

/// How fast the charge goes down, from when it went down by one.
#[derive(Default)]
pub struct Drain {
    last: Option<(i32, Instant)>,
    /// Minutes a per cent lasts.
    each: Option<f32>,
}
impl Drain {
    pub fn saw(&mut self, level: i32, charging: bool, now: Instant) {
        if charging || level < 0 {
            *self = Drain::default();
            return;
        }
        match self.last {
            Some((l, _)) if l == level => {}
            Some((l, at)) if level < l => {
                let each = now.duration_since(at).as_secs_f32() / 60.0 / (l - level) as f32;
                // (the first per cent was already begun when it was first seen)
                self.each = Some(self.each.map_or(each, |e| e * 0.6 + each * 0.4));
                self.last = Some((level, now));
            }
            _ => self.last = Some((level, now)),
        }
    }
    pub fn line(&self, level: i32) -> String {
        self.each.filter(|e| *e > 0.2).map_or_else(String::new, |e| about(e * level as f32))
    }
}

pub fn look(drain: &mut Drain) -> Facts {
    let (pw, st) = (violet::fields(&sys("power")), violet::fields(&sys("status")));
    let battery = Some(number(&pw, "battery")).filter(|b| (0..=100).contains(b)).unwrap_or(number(&st, "battery"));
    let charge = pw.get("charge").map(String::as_str).unwrap_or("");
    let charging = charge == "charging";
    // (a charger that did not answer once says nothing of the cable: then its source does)
    let plugged = !matches!(charge, "" | "none" | "unplugged" | "fault") || pw.get("source").is_some_and(|s| s != "none");
    drain.saw(battery, charging || charge == "full", Instant::now());
    let city = sys("get time.city").parse().unwrap_or(0);
    let synced = violet::fields(&sys("time")).get("synced").is_some_and(|v| v == "1");
    let now = violet::time::now_utc();
    let all_day = matches!(sys("get time.24h").as_str(), "1" | "on" | "true");
    // (until a network has told the time the phone goes by its best guess, as its band does; what day it is it does not claim)
    let (time, mut day) = clock(city, now, all_day).unwrap_or_default();
    if !synced {
        day.clear();
    }
    let full_line = match (pw.get("source").map(String::as_str), hours_to_full(battery, number(&pw, "charge_ma"))) {
        (Some("usb"), _) => "Slowly, from a computer".into(),
        (_, Some(h)) if synced => clock(city, five(now + (h * 3600.0) as i64), all_day).map_or_else(String::new, |(t, _)| format!("Full around {t}")),
        (_, Some(h)) => about(h * 60.0),
        _ => String::new(),
    };
    let radios = violet::fields(&sys("radios"));
    let sound = violet::fields(&sys("audio"));
    Facts {
        known: true,
        battery,
        charging,
        plugged,
        full_line,
        left_line: drain.line(battery),
        wifi: Radio::read(radios.get("wifi")),
        bluetooth: Radio::read(radios.get("bluetooth")),
        bright: sys("brightness").trim().parse().unwrap_or(70),
        volume: (number(&sound, "volume").max(0), number(&sound, "max").max(1)),
        time: if time.is_empty() { "–:––".into() } else { time },
        day,
        mac: paired(&sys("get agent.mac"), st.get("paired").is_some_and(|v| v == "1")),
        night: matches!(sys("get fp.nightLight").trim(), "1" | "on") && sys("get fp.nightPause").trim() != "1",
        warm: sys("get fp.nightWarm").trim().parse().unwrap_or(50).clamp(0, 100),
        dark: sys("get fp.appearance").trim() == "dark",
        controls: sys("get fp.controls").trim().into(),
    }
}
/// `agent.mac` as the agent says it: "NAME|1" while the Mac is there, "NAME|0" while it is not, "-" without one; spaces are `~`.
pub fn mac(word: &str) -> Option<(String, bool)> {
    let (name, there) = word.trim().rsplit_once('|')?;
    (!name.is_empty() && matches!(there, "0" | "1")).then(|| (name.replace('~', " "), there == "1"))
}
/// Whether there is a Mac for her: as she says it, and where she has not said anything since the phone was started (she does not run yet) as the phone itself knows it.
pub fn paired(word: &str, known: bool) -> Option<(String, bool)> {
    mac(word).or_else(|| known.then(|| ("Your Mac".into(), false)))
}
/// 16:43 as one says it of something that is only about: 16:45.
fn five(at: i64) -> i64 {
    (at + 150) / 300 * 300
}

/// The thread: lines to do come in, what the phone is like goes out.
pub fn run(todo: Receiver<String>, told: impl Fn(Facts) + Send + 'static) {
    std::thread::spawn(move || {
        let mut drain = Drain::default();
        let mut was = Facts::default();
        let mut next = Instant::now();
        // (while the screen is off nothing is asked)
        let mut rests = false;
        loop {
            let wait = if rests { Duration::from_secs(86_400) } else { next.saturating_duration_since(Instant::now()) };
            let mut lines = match todo.recv_timeout(wait) {
                Ok(l) => vec![l],
                Err(RecvTimeoutError::Timeout) => Vec::new(),
                Err(RecvTimeoutError::Disconnected) => return,
            };
            lines.extend(todo.try_iter());
            // (after a rest it is told how the phone is even when nothing has changed: what comes later is then news)
            let woke = rests;
            let mut look_now = lines.is_empty();
            for l in latest(lines) {
                if l == "look" {
                    (look_now, rests) = (true, false);
                } else if l == "rest" {
                    (look_now, rests) = (false, true);
                } else if let Some(to) = l.strip_prefix("appearance ") {
                    violet::faceplate::look::refresh();
                    violet::faceplate::look::dress(to);
                } else {
                    let answer = sys(&l);
                    if answer.starts_with("error") {
                        println!("top edge: {l}: {answer}");
                    }
                }
            }
            if look_now {
                let f = look(&mut drain);
                let pending = f.wifi == Radio::Pending || f.bluetooth == Radio::Pending;
                if f != was || woke {
                    was = f.clone();
                    told(f);
                }
                next = Instant::now() + if pending { Duration::from_millis(250) } else { Duration::from_secs(3) };
            }
        }
    });
}

/// Of several volumes (or brightnesses) waiting only the last is worth setting.
pub fn latest(lines: Vec<String>) -> Vec<String> {
    let head = |l: &str| l.split(' ').next().filter(|h| matches!(*h, "volume" | "brightness" | "warm" | "haptic" | "look")).map(String::from);
    let keep: Vec<bool> = lines.iter().enumerate().map(|(i, l)| head(l).is_none_or(|h| !lines[i + 1..].iter().any(|m| head(m).as_ref() == Some(&h)))).collect();
    lines.into_iter().zip(keep).filter_map(|(l, k)| k.then_some(l)).collect()
}
