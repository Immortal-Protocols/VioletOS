//! Maps' own choice applies only to OpenFreeMap. The system network grant
//! is still checked separately for each new view.
use std::{fs, path::PathBuf, time::Instant};
use violet::faceplate::{
    self as fp,
    ask::{Ask, Said},
    Typography,
};
use violet::Canvas;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Offline,
    Online,
    Unsaved,
}

pub struct Consent {
    file: PathBuf,
    choice: Choice,
    sheet: Option<Ask>,
}

impl Consent {
    pub fn open(file: PathBuf) -> Self {
        let choice = match fs::read(&file).as_deref() {
            Ok(b"online") => Choice::Online,
            _ => Choice::Offline,
        };
        Self { file, choice, sheet: None }
    }

    pub fn allowed(&self) -> bool {
        // The system can open its own permission prompt. Let this sheet close first.
        self.choice == Choice::Online && self.sheet.is_none()
    }

    pub fn can_offer(&self) -> bool {
        self.choice != Choice::Online && self.sheet.is_none()
    }

    fn prompt(f: &Typography, details: bool) -> Ask {
        let notice = "OpenFreeMap receives your IP address and the map areas you view.";
        let text = if details {
            format!("{notice} Maps sends no GPS coordinates or search terms.\n\n\
                     To stop downloads, turn off Go online in Settings › Apps › Maps.\n\n\
                     openfreemap.org/privacy/")
        } else {
            notice.to_owned()
        };
        let ask = Ask::new(f, fp::look::dark(), "Use online maps?", &text, "Stay offline", "Go online");
        if details { ask } else { ask.also(f, "Privacy details") }
    }

    pub fn show(&mut self, f: &Typography) {
        self.sheet = Some(Self::prompt(f, false));
    }

    pub fn close(&mut self) {
        self.sheet = None;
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
            // Read the disclosure locally, before any provider or system request.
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
        (self.choice == Choice::Unsaved).then_some("Couldn’t save. Offline for now.")
    }

    pub fn draw_sheet(&self, cv: &mut Canvas, f: &Typography) {
        if let Some(sheet) = &self.sheet {
            cv.reset_clip();
            sheet.draw(cv, f);
        }
    }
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
