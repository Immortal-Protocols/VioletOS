//! What the phone says of itself, read in one place: how long the charge lasts, how much room there is, which Mac it is paired with.
//! Settings and My Violet show the same figures, so they say the same of them.
use std::collections::HashMap;

/// Words as they travel in a shared setting, which holds no spaces.
pub fn plain(setting: &str) -> String {
    let word = setting.trim();
    if matches!(word, "" | "-" | "empty") || word.starts_with("error") { String::new() } else { word.replace('~', " ") }
}
/// What the agent says of its Mac ("agent.mac": "MacBook~Pro|1"): its name, and whether they talk now.
pub fn mac(setting: &str) -> (String, bool) {
    let word = plain(setting);
    let (name, here) = word.rsplit_once('|').unwrap_or((&word, ""));
    (name.trim().into(), here == "1")
}

/// The applications the phone calls by another name than their image does. Home, Settings, My Violet and Violet herself say the same one.
pub fn own_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "music" | "locomo" => "Music",
        "bitchat" => "Messages",
        "notes" | "faceplate-notes" => "Notes",
        "store" | "violet-repos" => "App Store",
        "osstore" => "OS Store",
        "myviolet" => "My Violet",
        "agent" => "Violet",
        "obskura" => "Camera",
        "afterglow" => "TV",
        "buzz" => "Chat",
        _ => return None,
    })
}
/// What an application is called that nobody gave another name: that, else what its image says, else its id ("tide-table": "Tide Table").
pub fn app_name(id: &str, image: &str) -> String {
    let told = || id.split(['-', '_']).filter(|w| !w.is_empty()).map(|w| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>()).collect::<Vec<_>>().join(" ");
    own_name(id).map(String::from).unwrap_or_else(|| if matches!(image.trim(), "") || image.trim() == id { told() } else { image.trim().into() })
}

/// What cannot be taken off Home: without it one would not find back. (Home keeps to it, and Settings has no switch for it.)
pub fn stays_on_home(id: &str) -> bool {
    matches!(id, "settings" | "store" | "osstore" | "violet-repos" | "recorder")
}

// ---------------------------------------------------------------- the charge

/// The Moto G Play's cell, in mAh (apps/open/topedge counts with the same).
const CELL: f32 = 5000.0;
/// So many percent have to have gone, in so many seconds, before anything follows from that.
const TOLD_AFTER: (u32, u32) = (2, 15 * 60);

/// The battery as `power` has it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Charge {
    pub percent: Option<u8>,
    /// "charging", "full", "none", "too-hot" …
    pub state: String,
    /// What goes into it now.
    pub ma: i32,
    /// So many of the last percents went, in so many seconds, while no cable brought power (runtime/open/powerctl.rs).
    pub drain: Option<(u32, u32)>,
}
impl Charge {
    /// "battery=62 charge=none drain=4 drain_s=5400 …"
    pub fn parse(power: &str) -> Charge {
        let f = crate::fields(power);
        let get = |k: &str| f.get(k).map_or("", String::as_str);
        Charge { percent: get("battery").parse().ok().filter(|p| *p <= 100), state: get("charge").into(), ma: get("charge_ma").parse().unwrap_or(0), drain: drain(&f) }
    }
    pub fn charging(&self) -> bool {
        self.state == "charging"
    }
    pub fn full(&self) -> bool {
        self.state == "full"
    }
    /// How many hours it still lasts, at the pace the last percents went. None: nobody can say (yet), or a cable is in.
    pub fn left(&self) -> Option<f32> {
        let (percent, seconds) = self.drain.filter(|d| d.0 >= TOLD_AFTER.0 && d.1 >= TOLD_AFTER.1)?;
        (!self.charging() && !self.full()).then_some(f32::from(self.percent?) * seconds as f32 / 3600.0 / percent as f32)
    }
    /// How many hours until it is full, with what goes into it now.
    pub fn until_full(&self) -> Option<f32> {
        let (level, ma) = (f32::from(self.percent?), self.ma as f32);
        // (the last fifth goes slower)
        (self.charging() && ma >= 100.0 && level < 100.0).then(|| ((80.0 - level).max(0.0) + (100.0 - level.max(80.0)) * 1.9) / 100.0 * CELL / ma)
    }
}

/// How fast the charge goes: so many of the last percents went, in so many seconds ("drain=… drain_s=…"); None while a cable is in,
/// or on a system that does not measure it.
pub fn drain(power: &HashMap<String, String>) -> Option<(u32, u32)> {
    let n = |k: &str| power.get(k).and_then(|v| v.parse::<u32>().ok()).filter(|v| *v > 0);
    Some((n("drain")?, n("drain_s")?))
}

/// "35 minutes", "an hour", "9 hours": as one says it of something that is only about.
pub fn hours(hours: f32) -> String {
    let minutes = hours * 60.0;
    match minutes {
        m if m < 55.0 => format!("{} minutes", ((m / 5.0).round() * 5.0).max(5.0) as i32),
        m if m < 80.0 => "an hour".into(),
        m => format!("{} hours", (m / 60.0).round().max(2.0) as i32),
    }
}

// ---------------------------------------------------------------- room

/// How much there is and how much of it is free, in bytes (runtime/open/device.rs `storage`): the applications that were installed
/// have a place of their own, everything the applications keep another, and the system its two slots.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Room {
    pub apps: u64,
    pub apps_free: u64,
    pub files: u64,
    pub files_free: u64,
    pub system: u64,
}
impl Room {
    pub fn parse(text: &str) -> Option<Room> {
        let f = crate::fields(text);
        let n = |k: &str| f.get(k).and_then(|v| v.parse::<u64>().ok());
        let (apps, files) = (n("apps")?, n("files")?);
        Some(Room { apps, apps_free: n("apps_free")?.min(apps), files, files_free: n("files_free")?.min(files), system: n("system").unwrap_or(0) }).filter(|r| r.all() > 0)
    }
    pub fn all(&self) -> u64 {
        self.apps + self.files + self.system
    }
    pub fn free(&self) -> u64 {
        self.apps_free + self.files_free
    }
    pub fn used(&self) -> u64 {
        self.all() - self.free()
    }
}

/// 412 KB, 3.7 MB, 128 MB, 1.2 GB, 54 GB: a thousand each, as the box of a phone counts.
pub fn size(bytes: u64) -> String {
    let (n, unit) = match bytes {
        0..=999_499 => (bytes as f64 / 1e3, "KB"),
        ..=999_499_999 => (bytes as f64 / 1e6, "MB"),
        _ => (bytes as f64 / 1e9, "GB"),
    };
    if unit == "KB" || n >= 9.95 {
        format!("{:.0} {unit}", if bytes > 0 { n.max(1.0) } else { 0.0 })
    } else {
        format!("{n:.1} {unit}")
    }
}

/// The same for figures that stand under each other and are to add up: a tenth of it is always said, but a round one (201.3 MB, 12 MB).
pub fn exact(bytes: u64) -> String {
    let (n, unit) = match bytes {
        0..=999_499 => return size(bytes),
        ..=999_949_999 => (bytes as f64 / 1e6, "MB"),
        _ => (bytes as f64 / 1e9, "GB"),
    };
    let n = format!("{n:.1}");
    format!("{} {unit}", n.strip_suffix(".0").unwrap_or(&n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is used is what is not free; and what stands under it in tenths adds up to it.
    #[test]
    fn an_application_has_one_name() {
        let names = [("bitchat", "bitchat"), ("bitchat", ""), ("store", "store"), ("rounds", "Rounds"), ("tide-table", ""), ("tide-table", "tide-table"), ("maps", "Maps")].map(|(id, image)| app_name(id, image));
        assert_eq!(names, ["Messages", "Messages", "App Store", "Rounds", "Tide Table", "Tide Table", "Maps"]);
    }

    #[test]
    fn what_is_used_and_of_what() {
        // (the owner's phone on 26 December)
        let r = Room::parse("apps=10000003072 apps_free=9916000000 files=45495857152 files_free=45494357152 system=201326592").unwrap();
        assert_eq!((size(r.used()), size(r.all()), size(r.free())), ("287 MB".into(), "56 GB".into(), "55 GB".into()));
        assert_eq!([r.system, r.apps - r.apps_free, r.files - r.files_free].map(exact), ["201.3 MB", "84 MB", "1.5 MB"]);
        assert_eq!([0, 412_000, 999_499, 999_500, 12_000_000, 999_949_999, 999_950_000, 24_800_000_000].map(exact), ["0 KB", "412 KB", "999 KB", "1 MB", "12 MB", "999.9 MB", "1 GB", "24.8 GB"]);
    }

    #[test]
    fn how_long_the_charge_lasts_is_only_said_when_it_was_measured() {
        let left = |line: &str| Charge::parse(line).left().map(hours);
        assert_eq!(left("battery=62 charge=none drain=10 drain_s=5226"), Some("9 hours".into()));
        assert_eq!(left("battery=62 charge=none drain=1 drain_s=5226"), None, "one percent says nothing");
        assert_eq!(left("battery=62 charge=none"), None);
        assert_eq!(left("battery=62 charge=charging charge_ma=1500 drain=10 drain_s=5226"), None, "a cable is in");
        assert_eq!(Charge::parse("battery=60 charge=charging charge_ma=1450").until_full().map(hours), Some("2 hours".into()));
        assert_eq!(Charge::parse("battery=60 charge=charging").until_full(), None);
        assert_eq!((Charge::parse("error").percent, Charge::parse("battery=200").percent), (None, None));
        assert_eq!([0.4, 1.0, 1.4].map(hours), ["25 minutes", "an hour", "2 hours"]);
    }

    #[test]
    fn what_travels_as_one_word_is_read_back() {
        assert_eq!(mac("MacBook~Pro|1"), ("MacBook Pro".into(), true));
        assert_eq!((mac("MacBook~Pro|0").1, mac("-").0.as_str(), mac("empty").0.as_str(), plain("error x").as_str()), (false, "", "", ""));
    }
}
