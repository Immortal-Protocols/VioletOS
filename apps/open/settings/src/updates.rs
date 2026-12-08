//! Settings › Updates: download a signed system update over HTTPS and stage
//! it in the phone's other boot slot.
//!
//! The bundle (tools/ota_bundle.py) is a 512-byte signed manifest and the
//! system image. Settings sends the manifest first and the supervisor checks
//! it (signature, this phone's target, not older than the running system)
//! before any of the image is downloaded; then each 64 KiB goes to the
//! inactive slot through the Open Runtime's `update` commands
//! (runtime/open/update.rs), Storage reads it all back and hashes it, and
//! the supervisor switches the slot only if that read-back digest is the
//! signed one. Settings itself decides nothing: a bundle it got wrong is
//! refused. The next start tries the new system; it is kept once it has run
//! healthy, and otherwise the phone goes back to this one by itself.
//!
//! The server is set when the image is built (VIOLET_UPDATE_URL); a build
//! without one says so.
use std::sync::{Arc, Mutex};

use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::faceplate::{
    self as fp,
    parts::{self, Row, Tone, FULL},
    tokens::{layout, space},
    Typography,
};
use violet::{Canvas, Fonts};

use super::studio;

pub const URL: Option<&str> = option_env!("VIOLET_UPDATE_URL");
const PIECE: usize = 64 << 10;
const HASH_STEP: u32 = 2048;
/// Settings' own file, which no other app can write or read (runtime/open/update.rs `staging`).
const STAGING: &str = "/data/settings.ota-staging";

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Checking,
    Downloading { done: u64, total: u64 },
    Verifying { done: u32, total: u32 },
    /// Staged: the next start runs this version.
    Ready(u32),
    Failed(String),
}

/// What the supervisor's refusal codes mean (supervisor.c, ota_request).
pub fn refusal(code: u32) -> &'static str {
    match code {
        1 => "The update is damaged",
        2 => "The update is for another kind of phone",
        3 => "The update is not signed by a key this phone trusts",
        4 => "The update's signature is not valid",
        5 => "The update is older than this system",
        6 => "The update does not fit this phone",
        7 => "The downloaded system does not match its signature",
        8 => "Storage could not stage the update",
        10 => "Finish starting this system first: it can be updated once it has run without trouble for a moment",
        _ => "The phone could not switch to the update",
    }
}

/// Where the bundle comes from: the download, or a test's bytes.
pub trait Source {
    fn length(&self) -> u64;
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize>;
}
impl Source for crate::fetch::Download {
    fn length(&self) -> u64 {
        self.length
    }
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        crate::fetch::Download::read(self, buf)
    }
}

fn field(answer: &str, key: &str) -> Option<u32> {
    violet::fields(answer).get(key).and_then(|v| v.parse().ok())
}

/// The whole install: `sys` is /dev/violet/sys, `stage` writes the next piece
/// where the runtime takes it from. Returns the staged version.
pub fn install(src: &mut dyn Source, sys: &mut dyn FnMut(&str) -> String, stage: &mut dyn FnMut(&[u8]) -> std::io::Result<()>,
               progress: &mut dyn FnMut(Phase)) -> Result<u32, String> {
    let info = sys("update info");
    let slot = field(&info, "slot").unwrap_or(0);
    if slot < 2 {
        return Err("This phone has no second system slot".into());
    }
    // While this system is itself a trial, the other slot is the only one
    // known to start: Storage refuses to touch it.
    if field(&info, "trial") != Some(0) {
        return Err(refusal(10).into());
    }
    let mut manifest = [0u8; 512];
    if src.length() < 1024 || src.read(&mut manifest).map_err(|e| format!("Download failed: {e}"))? != 512 {
        return Err("The update is damaged".into());
    }
    let image_len = u32::from_le_bytes([manifest[20], manifest[21], manifest[22], manifest[23]]);
    let sectors = image_len.div_ceil(512);
    if image_len == 0 || src.length() != 512 + 512 * u64::from(sectors) || sectors + 1 > slot {
        return Err("The update does not fit this phone".into());
    }
    // The supervisor checks the manifest before anything else is fetched.
    stage(&manifest).map_err(|e| format!("Couldn't stage: {e}"))?;
    if !sys("update manifest").starts_with("ok") {
        return Err(refusal(8).into());
    }
    let checked = sys("update check");
    if !checked.starts_with("ok") {
        return Err(refusal(field(&checked, "refused").unwrap_or(8)).into());
    }
    let mut piece = vec![0u8; PIECE];
    let mut sector = 0u32;
    while sector < sectors {
        progress(Phase::Downloading { done: 512 * u64::from(sector), total: 512 * u64::from(sectors) });
        let n = src.read(&mut piece).map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 || n % 512 != 0 {
            return Err("The download was cut off".into());
        }
        stage(&piece[..n]).map_err(|e| format!("Couldn't stage: {e}"))?;
        if !sys(&format!("update write {sector}")).starts_with("ok") {
            return Err(refusal(8).into());
        }
        sector += (n / 512) as u32;
    }
    let mut hashed = 0;
    while hashed < sectors {
        progress(Phase::Verifying { done: hashed, total: sectors });
        let n = (sectors - hashed).min(HASH_STEP);
        let answer = sys(&format!("update hash {hashed} {n}"));
        if answer.strip_prefix("ok ").and_then(|v| v.trim().parse::<u32>().ok()) != Some(hashed + n) {
            return Err(refusal(8).into());
        }
        hashed += n;
    }
    let applied = sys("update apply");
    if !applied.starts_with("ok") {
        return Err(refusal(field(&applied, "refused").unwrap_or(9)).into());
    }
    Ok(field(&applied, "version").unwrap_or(0))
}

pub struct App {
    pub exit: bool,
    phase: Arc<Mutex<Phase>>,
    /// The running system's version, once the supervisor has said.
    system: Option<u32>,
    /// Which slot runs ("Running from slot A", or that there is no second one), and whether
    /// it is still on trial.
    slot: String,
    trial: bool,
    pressed: bool,
    back: bool,
    /// How far its two keys have gone down: on the spring `press`, not in one frame. 0 the
    /// back key, 1 Download and install.
    presses: parts::Presses,
    fonts: Typography,
}

impl App {
    pub fn new() -> App {
        App { exit: false, phase: Arc::new(Mutex::new(Phase::Idle)), system: None, slot: String::new(), trial: false, pressed: false, back: false, presses: parts::Presses::default(), fonts: Typography::load() }
    }
    /// An update is staged: the next start runs it.
    pub fn ready(&self) -> bool {
        matches!(self.phase(), Phase::Ready(_))
    }
    fn phase(&self) -> Phase {
        self.phase.lock().unwrap().clone()
    }
    fn busy(&self) -> bool {
        matches!(self.phase(), Phase::Checking | Phase::Downloading { .. } | Phase::Verifying { .. })
    }
    pub fn enter(&mut self) {
        self.exit = false;
        self.pressed = false;
        // (the page is seen anew: a key held as it went is at rest)
        self.presses.clear();
        let info = violet::sys("update info");
        let fields = violet::fields(&info);
        self.slot = match (fields.get("slot").map(String::as_str), fields.get("running")) {
            (Some("0") | None, _) => "No second system slot on this phone".into(),
            (_, Some(r)) => format!("Running from slot {}", r.to_uppercase()),
            _ => String::new(),
        };
        self.trial = fields.get("trial").map(String::as_str) == Some("1");
        // A check with no update staged still says which version runs.
        self.system = field(&violet::sys("update check"), "system");
        println!("settings: updates, system={:?} {}", self.system, self.slot);
    }
    pub fn animating(&self) -> bool {
        self.busy()
    }
    /// A key on its way down or back: it needs every frame until it rests.
    pub fn moving(&self) -> bool {
        self.presses.moving()
    }
    fn start(&mut self) {
        let Some(url) = URL else { return };
        if self.busy() {
            return;
        }
        *self.phase.lock().unwrap() = Phase::Checking;
        let phase = self.phase.clone();
        std::thread::spawn(move || {
            println!("settings: update from {url}");
            let set = |p: Phase| *phase.lock().unwrap() = p;
            let result = match crate::fetch::Download::open(url) {
                Ok(mut d) => install(&mut d, &mut |line| violet::sys(line), &mut |bytes| std::fs::write(STAGING, bytes),
                                     &mut |p| set(p)),
                Err(e) => Err(format!("Couldn't download: {e}")),
            };
            let _ = std::fs::remove_file(STAGING);
            match result {
                Ok(v) => {
                    println!("settings: update staged version={v}");
                    set(Phase::Ready(v));
                    // the update is ready (handset.js `update`)
                    violet::faceplate::feel::haptic("success");
                }
                Err(e) => {
                    println!("settings: update failed: {e}");
                    set(Phase::Failed(e));
                }
            }
        });
    }
    /// The page from its top: the list, the progress and its line, the note, and the key
    /// the page is for at the end of its body (handset.js `updates`). Logical pixels: the
    /// tops of the list, the progress, the line, the note and the key.
    fn plan(&self, phase: &Phase) -> (f32, Option<f32>, f32, f32, Option<f32>) {
        let f = &self.fonts;
        let gap = layout::STACK_LG;
        let mut y = if studio::on() { studio::PAGE_TOP } else { parts::title_top(true) + fp::t().readout_md.line + layout::STACK_MD };
        let list = y + studio::label_top() + parts::caption_style().line + layout::STACK_SM;
        y = list + studio::list_height_any(f, &self.rows()) + gap;
        let bar = matches!(phase, Phase::Checking | Phase::Downloading { .. } | Phase::Verifying { .. } | Phase::Ready(_)).then_some(y);
        if bar.is_some() {
            y += BAR + layout::STACK_MD;
        }
        let line = y;
        y += parts::wrap(f, fp::t().label, &line_of(phase).0, FULL - 2.0 * layout::PAD).len() as f32 * fp::t().label.line + gap;
        let note = y;
        y += parts::note_height(f, NOTE, FULL) + gap;
        let key = (URL.is_some() && !matches!(phase, Phase::Ready(_))).then_some(y);
        (list, bar, line, note, key)
    }

    fn rows(&self) -> Vec<Row> {
        let version = Row::new("VioletOS").value(self.system.map_or(String::new(), |v| format!("version {v}")));
        let slot = if self.trial { Row::new(self.slot.clone()).caption("still on trial") } else { Row::new(self.slot.clone()) };
        if self.slot.is_empty() { vec![version] } else { vec![version, slot] }
    }

    fn on_key(&self, x: f32, y: f32) -> bool {
        let Some(top) = self.plan(&self.phase()).4 else { return false };
        (layout::MARGIN..layout::MARGIN + FULL).contains(&x) && y >= top && y < top + key_h()
    }

    pub fn touch(&mut self, kind: u16, x: i32, y: i32) {
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        match kind {
            TOUCH_DOWN => {
                self.pressed = self.on_key(x, y) && !self.busy();
                self.back = studio::back_hit_any(x, y);
                // Download and install (strong) and the back key (square) are felt as they go down
                if self.pressed || self.back {
                    violet::faceplate::feel::haptic("press");
                }
            }
            TOUCH_MOVE => {
                self.pressed &= self.on_key(x, y);
                self.back &= studio::back_hit_any(x, y);
            }
            TOUCH_UP => {
                if self.back && studio::back_hit_any(x, y) && !self.busy() {
                    self.exit = true;
                } else if self.pressed && self.on_key(x, y) {
                    self.start();
                }
                self.pressed = false;
                self.back = false;
            }
            _ => {}
        }
    }

    pub fn draw(&self, c: &mut Canvas, _old: &Fonts) {
        let f = &self.fonts;
        let phase = self.phase();
        parts::ground(c);
        studio::head(c, f, "Updates", self.back, self.presses.travel(0, self.back));
        let x = layout::MARGIN;
        let (list, bar, line, note, key) = self.plan(&phase);
        studio::label_any(c, f, "This system", x, list - parts::caption_style().line - layout::STACK_SM);
        studio::list_any(c, f, x, list, &self.rows(), None);
        let g = fp::g();
        if let Some(y) = bar {
            // fp-progress lg: level while it downloads (to 80) and verifies (80 to 100), full and
            // active when ready
            let (share, tone) = match &phase {
                Phase::Downloading { done, total } => (*done as f32 / (*total).max(1) as f32 * 0.8, fp::b().level),
                Phase::Verifying { done, total } => (0.8 + *done as f32 / (*total).max(1) as f32 * 0.2, fp::b().level),
                Phase::Ready(_) => (1.0, fp::b().active),
                _ => (0.0, fp::b().level),
            };
            let (bx, w) = (x + layout::PAD, FULL - 2.0 * layout::PAD);
            let trough = fp::bounds(bx, y, w, BAR);
            fp::inner(c, trough, parts::well(false));
            let clip = c.clip();
            c.set_clip(clip.intersect(fp::bounds(bx, y, w * share.clamp(0.0, 1.0), BAR)));
            fp::inner(c, trough, tone);
            c.set_clip(clip);
        }
        let (words, fault) = line_of(&phase);
        for (i, l) in parts::wrap(f, fp::t().label, &words, FULL - 2.0 * layout::PAD).iter().enumerate() {
            f.label(c, fp::t().label, l, x + layout::PAD, line + i as f32 * fp::t().label.line, if fault { g.fault } else { g.ink_2 });
        }
        parts::note(c, f, NOTE, x, note, FULL);
        if let (Some(y), true) = (key, studio::on()) {
            // (Studio: the key at the end of the body is the black one, 63 high, its picture before its word)
            let h = key_h();
            let busy = self.busy();
            fp::studio::key(c, f, x, y, FULL, h, if busy { "" } else { "Download and install" }, true, self.pressed, if busy { 0.0 } else { 20.0 }, |c, mx, my, side, ink| fp::icon(c, "download", mx, my, side, ink));
            if busy {
                super::faceplate::spinner(c, x + FULL / 2.0, y + h / 2.0, fp::tokens::size::ICON_MD, fp::studio::ON_KEY, fp::studio::KEY);
            }
        } else if let Some(y) = key {
            let h = fp::look().key;
            if self.busy() {
                // loading: the key keeps its tone and shows only the spinner
                parts::key_moving(c, f, x, y, FULL, h, "", None, Tone::Strong, false, self.presses.travel(1, false));
                let b = fp::b();
                super::faceplate::spinner(c, x + FULL / 2.0, y + h / 2.0, fp::tokens::size::ICON_MD, b.on_strong, b.strong);
            } else {
                parts::large_key_moving(c, f, (x, y, FULL, h), "Download and install", "download", Tone::Strong, self.pressed, self.presses.travel(1, self.pressed));
            }
        }
        fp::home_indicator(c);
    }
}

/// The height of the key the page is for (in Studio the black key of 63).
fn key_h() -> f32 {
    if studio::on() {
        studio::KEY_H
    } else {
        fp::look().key
    }
}

/// fp-progress size lg: 12 high (handoff/screens/updates-downloading.json).
const BAR: f32 = space::S12;
const NOTE: &str = "The new system starts as a trial. It is kept once it has run without trouble; if it does not start properly, the phone goes back to this one by itself.";

/// The line under the progress, and whether it reports a fault.
fn line_of(phase: &Phase) -> (String, bool) {
    match phase {
        Phase::Idle if URL.is_none() => ("This build has no update server".into(), false),
        Phase::Idle => ("Updates come signed by the system\u{2019}s own key".into(), false),
        Phase::Checking => ("Checking the update\u{2026}".into(), false),
        Phase::Downloading { done, total } => (format!("Downloading\u{2026} {}%", done * 100 / (*total).max(1)), false),
        Phase::Verifying { done, total } => (format!("Verifying\u{2026} {}%", u64::from(*done) * 100 / u64::from(*total).max(1)), false),
        // (the phone has no restart and is to have none: it is powered off and on)
        Phase::Ready(v) => (format!("Version {v} is ready. Power the phone off and on to start it."), false),
        Phase::Failed(e) => (e.clone(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bytes(Vec<u8>, usize);
    impl Source for Bytes {
        fn length(&self) -> u64 {
            self.0.len() as u64
        }
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(self.0.len() - self.1);
            buf[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
            self.1 += n;
            Ok(n)
        }
    }
    /// A bundle of `sectors` image sectors (the manifest's signature is the
    /// supervisor's business; here only the layout matters).
    fn bundle(sectors: u32) -> Vec<u8> {
        let mut b = vec![0u8; 512 + 512 * sectors as usize];
        b[..4].copy_from_slice(b"VOT1");
        b[20..24].copy_from_slice(&(sectors * 512 - 100).to_le_bytes());
        for (i, x) in b[512..].iter_mut().enumerate() {
            *x = i as u8;
        }
        b
    }
    /// A model of the runtime's `update` commands, recording what was written.
    struct Phone {
        log: Vec<String>,
        staged: Vec<u8>,
        slot: Vec<u8>,
        manifest: Vec<u8>,
        check: &'static str,
        apply: &'static str,
        trial: bool,
    }
    impl Phone {
        fn new() -> Phone {
            Phone { log: vec![], staged: vec![], slot: vec![0; 4096 * 512], manifest: vec![], check: "ok version=3 system=2", apply: "ok version=3 system=2", trial: false }
        }
        fn sys(&mut self, line: &str) -> String {
            self.log.push(line.to_string());
            let w: Vec<&str> = line.split_whitespace().collect();
            match w[1] {
                "info" => format!("slot=4096 running=a trial={}", self.trial as u8),
                "manifest" => { self.manifest = std::mem::take(&mut self.staged); "ok 1".into() }
                "check" => self.check.into(),
                "write" => {
                    let at: usize = w[2].parse().unwrap();
                    let data = std::mem::take(&mut self.staged);
                    self.slot[at * 512..at * 512 + data.len()].copy_from_slice(&data);
                    format!("ok {}", data.len() / 512)
                }
                "hash" => format!("ok {}", w[2].parse::<u32>().unwrap() + w[3].parse::<u32>().unwrap()),
                "apply" => self.apply.into(),
                _ => "error".into(),
            }
        }
    }
    fn run(phone: &mut Phone, b: Vec<u8>) -> Result<u32, String> {
        let cell = std::cell::RefCell::new(phone);
        let mut phases = vec![];
        let r = install(&mut Bytes(b, 0), &mut |l| cell.borrow_mut().sys(l), &mut |d| { cell.borrow_mut().staged = d.to_vec(); Ok(()) }, &mut |p| phases.push(p));
        assert!(phases.iter().all(|p| matches!(p, Phase::Downloading { .. } | Phase::Verifying { .. })));
        r
    }

    #[test]
    fn a_bundle_is_checked_first_then_written_hashed_and_applied() {
        let mut phone = Phone::new();
        let b = bundle(300);
        assert_eq!(run(&mut phone, b.clone()), Ok(3));
        assert_eq!(phone.manifest, b[..512].to_vec());
        assert_eq!(&phone.slot[..300 * 512], &b[512..]);
        let verbs: Vec<&str> = phone.log.iter().map(|l| l.split_whitespace().nth(1).unwrap()).collect();
        assert_eq!(&verbs[..4], ["info", "manifest", "check", "write"]);
        assert_eq!(verbs.last(), Some(&"apply"));
        assert_eq!(phone.log.iter().filter(|l| l.contains("write")).count(), 3, "64 KiB pieces: 128 + 128 + 44 sectors");
        assert!(phone.log.contains(&"update hash 0 300".to_string()));
    }

    #[test]
    fn refusals_stop_before_the_image_is_sent() {
        let mut phone = Phone::new();
        phone.check = "error refused=5 system=4";
        assert_eq!(run(&mut phone, bundle(10)), Err(refusal(5).into()));
        assert!(!phone.log.iter().any(|l| l.contains("write")));
        let mut phone = Phone::new();
        phone.apply = "error refused=7 system=2";
        assert_eq!(run(&mut phone, bundle(10)), Err(refusal(7).into()));
    }

    #[test]
    fn damaged_or_oversized_bundles_are_not_sent() {
        let mut phone = Phone::new();
        let mut b = bundle(10);
        b.truncate(b.len() - 512);
        assert!(run(&mut phone, b).is_err());
        assert_eq!(phone.log, ["update info"]);
        let mut phone = Phone::new();
        assert!(run(&mut phone, bundle(4096)).is_err(), "the slot's last sector holds the manifest");
        assert_eq!(phone.log, ["update info"]);
    }

    #[test]
    fn nothing_is_sent_while_this_system_is_a_trial() {
        let mut phone = Phone::new();
        phone.trial = true;
        assert_eq!(run(&mut phone, bundle(10)), Err(refusal(10).into()));
        assert_eq!(phone.log, ["update info"]);
        // A runtime that does not say counts as a trial too.
        let mut phone = Phone::new();
        let r = install(&mut Bytes(bundle(10), 0), &mut |l| { phone.log.push(l.into()); "slot=4096 running=a".into() },
                        &mut |_| Ok(()), &mut |_| {});
        assert_eq!(r, Err(refusal(10).into()));
    }

    /// SETTINGS_PREVIEW=dir also writes the Updates page in three states.
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("SETTINGS_PREVIEW") else { return };
        let fonts = Fonts::load();
        let mut c = Canvas::new(violet::W, violet::H);
        let mut app = App::new();
        app.system = Some(2);
        app.slot = "Running from slot A".into();
        for (name, phase) in [("updates", Phase::Idle), ("updates-progress", Phase::Downloading { done: 6 << 20, total: 20 << 20 }),
                              ("updates-ready", Phase::Ready(3))] {
            *app.phase.lock().unwrap() = phase;
            app.draw(&mut c, &fonts);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
    }
}
