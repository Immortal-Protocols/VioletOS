//! Maps' own choice applies only to OpenFreeMap. The system network grant
//! is still checked separately for each new view.
use super::camera::{TOP, WIDTH};
use std::{fs, path::PathBuf};
use violet::faceplate::{
    self as fp, parts,
    tokens::{layout, size, space},
    Typography,
};
use violet::Canvas;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Ask,
    Offline,
    Online,
    Unsaved,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Review,
    Allow,
    Offline,
}

pub struct Consent {
    file: PathBuf,
    choice: Choice,
}

impl Consent {
    pub fn open(file: PathBuf) -> Self {
        let choice = match fs::read(&file).as_deref() {
            Ok(b"online") => Choice::Online,
            Ok(b"offline") => Choice::Offline,
            _ => Choice::Ask,
        };
        Self { file, choice }
    }

    pub fn allowed(&self) -> bool {
        self.choice == Choice::Online
    }

    pub fn choose(&mut self, action: Action) {
        let (choice, value) = match action {
            Action::Review => {
                self.choice = Choice::Ask;
                return;
            }
            Action::Allow => (Choice::Online, "online"),
            Action::Offline => (Choice::Offline, "offline"),
        };
        self.choice = if fs::write(&self.file, value).is_ok() {
            choice
        } else {
            // Stay offline even if storage is full. Remove any older grant.
            let _ = fs::remove_file(&self.file);
            Choice::Unsaved
        };
    }

    // One layout for drawing and hit testing. Keep revocation available even
    // after returning to installed coverage or losing the location fix.
    fn keys(&self, missing: bool) -> impl Iterator<Item = (Action, &'static str, f32, f32, f32)> {
        let single = |action, label, width| Some((action, label, X, Y, width));
        match self.choice {
            Choice::Ask if missing => [
                Some((Action::Offline, "Stay offline", X + PAD, ROW, HALF)),
                Some((Action::Allow, "Go online", X + W - PAD - HALF, ROW, HALF)),
            ],
            Choice::Online => [single(Action::Offline, "Go offline", 100.), None],
            Choice::Offline | Choice::Unsaved if missing => [single(Action::Review, "Online maps…", 124.), None],
            _ => [None, None],
        }
        .into_iter()
        .flatten()
    }

    pub fn hit(&self, missing: bool, x: f32, y: f32) -> Option<Action> {
        self.keys(missing)
            .find_map(|(action, _, left, top, w)| ((left..left + w).contains(&x) && (top..top + H).contains(&y)).then_some(action))
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography, missing: bool, status: &str, pressed: Option<Action>) {
        let (b, t) = (fp::b(), fp::t());
        let prompt = missing && self.choice == Choice::Ask;
        if prompt {
            fp::plate(cv, fp::bounds(X, Y, W, ROW + H + PAD - Y), b.key);
            f.label(cv, t.heading, "Use online maps?", X + PAD, Y + PAD, b.ink_1);
            f.label(cv, t.label, "OpenFreeMap sees your IP address", X + PAD, Y + 40., b.ink_2);
            f.label(cv, t.label, "and the area you view.", X + PAD, Y + 60., b.ink_2);
        } else if missing || self.choice == Choice::Unsaved {
            let text = match self.choice {
                Choice::Unsaved => "Couldn’t save. Offline for now.",
                _ => status,
            };
            if !text.is_empty() {
                let top = Y + H + layout::SEAM;
                fp::plate(cv, fp::bounds(X, top, f.width(t.label, text) + 2. * PAD, 32.), b.key);
                f.label(cv, t.label, text, X + PAD, top + (32. - t.label.line) / 2., b.ink_2);
            }
        }
        let tone = if prompt { parts::Tone::Well } else { parts::Tone::Key };
        for (action, label, x, y, w) in self.keys(missing) {
            parts::key(cv, f, x, y, w, H, label, None, tone, pressed == Some(action));
        }
    }
}

const X: f32 = layout::MARGIN;
const Y: f32 = TOP + space::S8;
const W: f32 = WIDTH - 2. * X - size::CONTROL_MD - space::S8;
const PAD: f32 = space::S12;
const H: f32 = size::ROW_SM;
const ROW: f32 = Y + 88.;
const HALF: f32 = (W - 2. * PAD - space::S8) / 2.;

#[test]
fn malformed_or_unwritable_choices_never_enable_downloads() {
    let path = std::env::temp_dir().join(format!("maps-bad-choice-{}", std::process::id()));
    fs::write(&path, "online?").unwrap();
    let mut consent = Consent::open(path.clone());
    assert_eq!(consent.choice, Choice::Ask);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    consent.choose(Action::Allow);
    assert!(!consent.allowed());
    fs::remove_dir(path).unwrap();
}
