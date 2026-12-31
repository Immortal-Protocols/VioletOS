//! Maps' own choice applies only to OpenFreeMap. The system network grant
//! is still checked separately for each new view.
use std::{fs, path::PathBuf, time::Instant};
use violet::faceplate::{
    self as fp,
    ask::{Ask, Said},
    Typography,
};
use violet::Canvas;

const DISCLOSURE: &str = "When you use online maps, OpenFreeMap receives your IP address and the area you view.";

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Network {
    Allowed,
    Pending,
    Denied,
}

pub(super) fn network() -> Network {
    match violet::sys("consent net").trim() {
        "allow" => Network::Allowed,
        "pending" => Network::Pending,
        _ => Network::Denied,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Waiting,
    Blocked,
    Offline,
    Online,
    Unsaved,
}

pub struct Consent {
    file: PathBuf,
    choice: Choice,
    sheet: Option<Ask>,
    pub(super) check: fn() -> Network,
}

impl Consent {
    pub fn open(file: PathBuf) -> Self {
        let choice = match fs::read(&file).as_deref() {
            Ok(b"online") => Choice::Online,
            _ => Choice::Offline,
        };
        Self { file, choice, sheet: None, check: network }
    }

    pub fn allowed(&self) -> bool {
        // Let the confirmation sheet close before drawing the new view.
        self.choice == Choice::Online && self.sheet.is_none()
    }

    pub fn can_offer(&self) -> bool {
        matches!(self.choice, Choice::Offline | Choice::Unsaved) && self.sheet.is_none()
    }

    fn prompt(f: &Typography, details: bool) -> Ask {
        let text = if details {
            format!("{DISCLOSURE} Maps sends no GPS coordinates or search terms.\n\n\
                     To stop downloads, turn off Go online in Settings › Apps › Maps.\n\n\
                     openfreemap.org/privacy/")
        } else {
            DISCLOSURE.to_owned()
        };
        let ask = Ask::new(f, fp::look::dark(), "Use online maps?", &text, "Stay offline", "Go online");
        if details { ask } else { ask.also(f, "Privacy details") }
    }

    /// Only a tap on the notice can start a first-use request. An immediate
    /// grant says nothing about whether the user has seen the disclosure.
    pub fn show(&mut self, f: &Typography) {
        match (self.check)() {
            Network::Allowed => self.sheet = Some(Self::prompt(f, false)),
            Network::Pending => self.choice = Choice::Waiting,
            Network::Denied => self.choice = Choice::Blocked,
        }
    }

    pub fn waiting(&self) -> bool {
        self.choice == Choice::Waiting
    }

    /// The system prompt takes focus. Keep its pending state only in memory,
    /// so a grant found after a restart still needs the in-app disclosure.
    pub fn resume(&mut self) {
        if self.waiting() {
            match (self.check)() {
                Network::Allowed => self.save(true),
                Network::Denied => self.choice = Choice::Blocked,
                Network::Pending => {}
            }
        }
    }

    pub fn close(&mut self) {
        self.sheet = None;
        if self.choice == Choice::Blocked {
            self.choice = Choice::Offline;
        }
    }

    pub fn step(&mut self, now: Instant) -> bool {
        let Some(sheet) = &mut self.sheet else { return false };
        let moving = sheet.step(now);
        if sheet.gone() {
            self.close();
            return true;
        }
        moving
    }

    /// The sheet owns the entire gesture, including taps outside it.
    pub fn touch(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64) -> bool {
        let Some(sheet) = &mut self.sheet else { return false };
        match sheet.touch(kind, x, y, t_us) {
            Some(Said::Yes) => self.save(true),
            Some(Said::No) => self.save(false),
            // Reading details never contacts OpenFreeMap.
            Some(Said::Also) => sheet.turns(Self::prompt(f, true)),
            _ => {}
        }
        true
    }

    fn save(&mut self, online: bool) {
        let (choice, value) = if online { (Choice::Online, "online") } else { (Choice::Offline, "offline") };
        self.choice = if fs::write(&self.file, value).is_ok() {
            choice
        } else {
            // Stay offline even if storage is full. Remove any older grant.
            let _ = fs::remove_file(&self.file);
            Choice::Unsaved
        };
    }

    pub fn warning(&self) -> Option<&'static str> {
        match self.choice {
            Choice::Blocked => Some("Network access is off"),
            Choice::Unsaved => Some("Couldn’t save. Offline for now."),
            _ => None,
        }
    }

    pub fn draw_sheet(&self, cv: &mut Canvas, f: &Typography) {
        if let Some(sheet) = &self.sheet {
            cv.reset_clip();
            sheet.draw(cv, f);
        }
    }
}

#[test]
fn the_system_prompt_includes_the_same_disclosure_as_the_sheet() {
    // Display uses the one manifest reason for both location and network.
    let manifest = include_str!("../../../open/maps/manifest.txt");
    let why = manifest.lines().find_map(|line| line.strip_prefix("why: ")).unwrap();
    assert!(why.is_ascii() && why.len() <= 160 && !why.contains('#'));
    assert!(why.contains("location") && why.contains(DISCLOSURE));
}

#[test]
fn only_an_answer_to_this_prompt_can_replace_the_sheet() {
    let _look = crate::worn();
    let file = std::env::temp_dir().join(format!("maps-first-use-{}", std::process::id()));
    fs::write(&file, "offline").unwrap();
    let fonts = Typography::load();
    let mut consent = Consent::open(file.clone());
    consent.check = || Network::Denied;
    consent.show(&fonts);
    assert!(!consent.allowed() && consent.sheet.is_none());
    assert_eq!(consent.warning(), Some("Network access is off"));
    consent.close();

    consent.check = || Network::Pending;
    consent.show(&fonts);
    assert!(consent.waiting() && consent.sheet.is_none());
    assert!(!consent.can_offer() && !consent.allowed());
    consent.resume();
    assert!(consent.waiting());
    consent.check = || Network::Denied;
    consent.resume();
    assert!(!consent.waiting() && !consent.allowed() && consent.sheet.is_none());
    assert_eq!(fs::read(&file).unwrap(), b"offline");

    // A restart between the OS answer and Maps saving it loses the pending
    // request. An automatic grant has exactly the same effect here.
    let mut fresh = Consent::open(file.clone());
    fresh.check = || Network::Allowed;
    fresh.resume();
    assert!(!fresh.allowed());
    fresh.show(&fonts);
    assert!(fresh.sheet.is_some() && !fresh.allowed());
    assert_eq!(fs::read(&file).unwrap(), b"offline");
    fs::remove_file(file).unwrap();
}

#[test]
fn malformed_or_unwritable_choices_never_enable_downloads() {
    let path = std::env::temp_dir().join(format!("maps-bad-choice-{}", std::process::id()));
    fs::write(&path, "online?").unwrap();
    let mut consent = Consent::open(path.clone());
    assert!(!consent.allowed());
    assert!(consent.can_offer());
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    consent.save(true);
    assert!(!consent.allowed());
    fs::remove_dir(path).unwrap();
}

#[test]
fn swiping_the_sheet_away_remembers_offline_without_prompting_again() {
    use std::time::Duration;
    use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};

    let _look = crate::worn();
    let path = std::env::temp_dir().join(format!("maps-dismiss-{}", std::process::id()));
    let mut consent = Consent::open(path.clone());
    let fonts = Typography::load();
    let start = Instant::now();
    assert!(!consent.step(start));
    assert!(consent.sheet.is_none());
    consent.check = || Network::Allowed;
    consent.show(&fonts);
    for i in 1..=40 {
        consent.step(start + Duration::from_millis(i * 16));
    }
    assert!(consent.touch(&fonts, TOUCH_DOWN, 180., 637., 100_000));
    assert!(consent.touch(&fonts, TOUCH_MOVE, 180., 746., 300_000));
    assert!(consent.touch(&fonts, TOUCH_UP, 180., 746., 320_000));
    for i in 41..=80 {
        consent.step(start + Duration::from_millis(i * 16));
    }
    assert!(consent.sheet.is_none() && !consent.allowed());
    assert_eq!(Consent::open(path.clone()).choice, Choice::Offline);
    fs::remove_file(path).unwrap();
}
