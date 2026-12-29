//! Home for the tests: its tiles, a finger on them and the frames of the panel, as main.rs has them, and no phone.
use crate::app_remove::Throws;
use crate::bento::Home;
use crate::board::{Board, Out};
use crate::hold::Knows;
use crate::ui::{App, State};
use std::time::{Duration, Instant};
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::faceplate::look;
use violet::{Canvas, Fonts, H, W};

/// The tiles of the owner's phone, in their order: for pictures.
pub const LIST: [(&str, &str); 12] = [("missions", "Missions"), ("store", "App Store"), ("osstore", "OS Store"), ("arcade", "Arcade"), ("settings", "Settings"), ("music", "Music"), ("recorder", "Recorder"), ("compass", "Compass"), ("calculator", "Calculator"), ("notes", "Notes"), ("maps", "Maps"), ("health", "Health")];
pub fn apps() -> Vec<App> {
    "music recorder calculator compass notes maps chess health pixels store settings arcade agent community bitchat"
        .split(' ')
        .map(|n| App { name: n.into(), title: n.into() })
        .collect()
}
/// Home as the phone has it, with ten tiles; "weather" (Tide Table) is somebody's own. `looks`: what of its look is another.
pub fn home(looks: &[(&str, &str)]) -> (Home, State, Fonts) {
    let mut dress = look::PHONE_BASE.to_vec();
    dress.extend(looks);
    // (as Settings puts the dark on: look.rs `dress`)
    if looks.contains(&("appearance", "dark")) {
        dress.extend([("theme", "studio"), ("ground", "950"), ("box", "850")]);
    }
    look::wear(look::settings_from(&dress));
    let mut s = crate::preview::state(0);
    let list = [("missions", "Missions"), ("music", "Music"), ("weather", "Tide Table"), ("compass", "Compass"), ("notes", "Notes"), ("calculator", "Calculator"), ("store", "App Store"), ("settings", "Settings"), ("health", "Health"), ("maps", "Maps")];
    s.apps = list.iter().map(|(n, t)| App { name: n.to_string(), title: t.to_string() }).collect();
    let mut home = Home::new();
    home.index = look::look().is("home", "index");
    home.layout = Default::default();
    // (the Mac offers what is not there)
    home.layout.hidden = ["weather", "browser", "camera", "messages", "calendar"].map(|n| format!("{}{n}", crate::edit::SUGGEST)).into();
    home.arrange_for(&s.apps, &s);
    (home, s, Fonts::faceplate())
}
pub fn knows() -> Knows {
    Knows { mine: vec!["weather".into()], given: Vec::new(), installed: "weather\t12\tTide Table\n".into(), manifests: String::new() }
}
/// A colour nothing on the phone has.
pub const LOUD: violet::Color = 0xFFFF_00FF;
/// How many pixels of `LOUD` are still seen in the part `on` of `c` and cannot be reached from its sides through others: holes in what was laid over it. `foot`: what lies over it stands on the lower side, and that is none to
/// come from.
pub fn shut_in(c: &Canvas, on: violet::Rect, foot: bool) -> usize {
    let (w, h) = (on.width() as usize, on.height() as usize);
    let mut seen: Vec<bool> = (on.y0..on.y1).flat_map(|y| (on.x0..on.x1).map(move |x| c.get(x, y))).map(|p| (p >> 16 & 255) as i32 - (p >> 8 & 255) as i32 > 24).collect();
    let mut go: Vec<usize> = (0..w).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).chain((0..w).filter(|_| !foot).map(|x| (h - 1) * w + x)).collect();
    while let Some(i) = go.pop() {
        if !std::mem::take(&mut seen[i]) {
            continue;
        }
        let (x, y) = (i % w, i / w);
        go.extend([(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)].into_iter().flatten());
    }
    seen.iter().filter(|s| **s).count()
}
/// For the eye: `to` is the variable that says into which folder.
pub fn shot(c: &Canvas, to: &str, name: &str) {
    let Ok(dir) = std::env::var(to) else { return };
    let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
    out.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
}

/// Home while its tiles can be moved.
pub struct Sim {
    pub home: Home,
    pub s: State,
    pub fonts: Fonts,
    pub board: Board,
    pub throws: Throws,
    pub installed: Vec<App>,
    pub c: Canvas,
    pub now: Instant,
    /// The touch's own time (µs).
    t_us: u64,
    pub did: Vec<Out>,
    /// Nobody looks at the pictures: all goes on as if they were drawn, and none is.
    pub blind: bool,
    /// Every picture is written there, into one film without loss: the variable that says into which folder, and how it is called.
    pub film: Option<(&'static str, String, u32)>,
    reel: Option<(String, std::process::Child)>,
}
/// One more picture of the film `name` in the folder the variable `to` says: ffmpeg packs them as they come. (One by one they took gigabytes.)
fn reel(c: &Canvas, to: &str, name: &str, on: &mut Option<(String, std::process::Child)>) {
    use std::io::Write;
    let Ok(dir) = std::env::var(to) else { return };
    if on.as_ref().is_none_or(|r| r.0 != name) {
        let size = format!("{}x{}", c.w, c.h);
        let args = ["-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size, "-r", "60", "-i", "-", "-c:v", "libx264rgb", "-qp", "0", "-preset", "ultrafast"];
        let film = std::process::Command::new("ffmpeg").args(args).arg(format!("{dir}/{name}.mkv")).stdin(std::process::Stdio::piped()).spawn();
        *on = Some((name.into(), film.expect("ffmpeg packs the film")));
    }
    let all: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    if let Some(to) = on.as_mut().and_then(|r| r.1.stdin.as_mut()) {
        to.write_all(&all).unwrap();
    }
}
impl Sim {
    /// It begins at once. `calm`: it is over once everything stands.
    pub fn new(looks: &[(&str, &str)], calm: bool) -> Sim {
        let (home, s, fonts) = home(looks);
        let mut sim = Sim { installed: s.apps.clone(), home, s, fonts, board: Board::default(), throws: Throws::default(), c: Canvas::new(W, H), now: Instant::now(), t_us: 1_000_000, did: Vec::new(), blind: false, film: None, reel: None };
        sim.home.editing = true;
        sim.board.begins(&mut sim.home, &sim.s, calm);
        sim.board.learns(knows(), &mut sim.home, &sim.s, sim.now);
        sim
    }
    /// So many frames of the panel, sixty a second; `each` sees every one.
    pub fn frames(&mut self, n: u32, mut each: impl FnMut(&mut Sim)) {
        for _ in 0..n {
            self.now += Duration::from_micros(16_667);
            self.t_us += 16_667;
            if self.blind && std::env::var_os("HOLD_SHOTS").is_none() {
                self.board.step(&mut self.home, &mut self.s, self.now);
                self.home.bins.step(self.now);
            } else {
                self.board.frame(&mut self.c, &mut self.home, &mut self.s, &self.fonts, self.now);
            }
            if let Some((to, name, k)) = self.film.as_mut() {
                *k += 1;
                reel(&self.c, to, name, &mut self.reel);
            }
            each(self);
        }
    }
    /// A finger at (x, y) (points).
    pub fn finger(&mut self, kind: u16, x: f32, y: f32) {
        let at = ((x * 2.0).round() as i32, (y * 2.0).round() as i32);
        if let Some(out) = self.board.touch(kind, at, self.t_us, &mut self.home, &mut self.s, self.now) {
            self.did.push(out.clone());
            self.board.does(out, &mut self.home, &mut self.s, &mut self.throws, &self.installed, 0, self.now);
        }
    }
    /// Finger `id` of several, as the phone says it: how many there are with it.
    pub fn finger_of(&mut self, kind: u16, id: u16, x: f32, y: f32, there: i32) {
        let e = violet::Event { t_us: self.t_us, kind, code: id, x: (x * 2.0).round() as i32, y: (y * 2.0).round() as i32, value: there };
        if let Some(out) = self.board.fingers(&e, self.t_us, &mut self.home, &self.s, self.now) {
            self.did.push(out.clone());
            self.board.does(out, &mut self.home, &mut self.s, &mut self.throws, &self.installed, 0, self.now);
        }
    }
    pub fn tap(&mut self, x: f32, y: f32) {
        self.finger(TOUCH_DOWN, x, y);
        self.frames(4, |_| {});
        self.finger(TOUCH_UP, x, y);
    }
    /// A finger comes down at the first of `way`, stays there for a moment (or Home would be pushed on) and goes through all of it, so many frames from each to the next; it does not let go.
    pub fn drags(&mut self, way: &[(f32, f32)], frames: u32, mut each: impl FnMut(&mut Sim)) {
        self.finger(TOUCH_DOWN, way[0].0, way[0].1);
        self.frames(10, &mut each);
        for w in way.windows(2) {
            for k in 1..=frames {
                let part = violet::faceplate::branch::smooth(0.0, 1.0, k as f32 / frames as f32);
                self.finger(TOUCH_MOVE, w[0].0 + (w[1].0 - w[0].0) * part, w[0].1 + (w[1].1 - w[0].1) * part);
                self.frames(1, &mut each);
            }
        }
    }
    /// The finger rests where it is, trembling a little.
    pub fn rests(&mut self, (x, y): (f32, f32), frames: u32, mut each: impl FnMut(&mut Sim)) {
        for k in 0..frames {
            self.finger(TOUCH_MOVE, x + (k % 2) as f32, y);
            self.frames(1, &mut each);
        }
    }
    pub fn names(&self) -> Vec<&str> {
        self.s.apps.iter().map(|a| a.name.as_str()).collect()
    }
    /// The middle of tile `i` in its place (points).
    pub fn middle(&self, i: usize) -> (f32, f32) {
        let r = self.home.tile_rect(i).unwrap();
        ((r.x0 + r.x1) as f32 / 4.0, (r.y0 + r.y1) as f32 / 4.0)
    }
}

mod tests {
    use super::*;
    use violet::faceplate as fp;

    /// Home at rest with each icon set, for the eye and for the OS Store's pages (tools/osstore_pictures.py): HOME_ICONS=dir writes
    /// dir/NAME.ppm.
    #[test]
    fn home_with_each_icon_set() {
        let Ok(dir) = std::env::var("HOME_ICONS") else { return };
        let _look = violet::faceplate::look::hold_worn();
        for icons in ["rough", "ivory"].into_iter().chain(violet::faceplate::sets::NAMES) {
            for look in ["light", "dark"] {
                let mut dress = violet::faceplate::look::PHONE_BASE.to_vec();
                // (ivory: the pages of that name, with the phone's own signs)
                dress.extend([("iconTheme", if icons == "ivory" { "rough" } else { icons }), ("appearance", look)]);
                if icons == "ivory" {
                    dress.extend([("pages", "ivory"), ("theme", "ivory"), ("ground", "100"), ("box", "0")]);
                }
                violet::faceplate::look::wear(violet::faceplate::look::settings_from(&dress));
                let list = LIST;
                let mut s = crate::preview::state(0);
                s.apps = list.iter().map(|(n, t)| App { name: n.to_string(), title: t.to_string() }).collect();
                let mut home = Home::new();
                home.layout = Default::default();
                home.arrange(&s.apps);
                let mut cv = Canvas::new(W, H);
                let all = cv.bounds();
                home.draw(&mut cv, &Fonts::faceplate(), &s, all);
                let mut out = format!("P6 {W} {H} 255\n").into_bytes();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/{icons}{}.ppm", if look == "dark" { "-dark" } else { "" }), out).unwrap();
            }
        }
        // and while an app is made: her ring, and what one can have instead
        for work in ["ring", "dots", "flower", "blossom"] {
            let mut dress = violet::faceplate::look::PHONE_BASE.to_vec();
            dress.extend([("iconTheme", "rough"), ("appearance", "light"), ("work", work)]);
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&dress));
            let list = [("missions", "Missions"), ("store", "App Store"), ("osstore", "OS Store"), ("arcade", "Arcade"), ("settings", "Settings"), ("music", "Music"), ("notes", "Notes")];
            let mut s = crate::preview::state(0);
            s.apps = list.iter().map(|(n, t)| App { name: n.to_string(), title: t.to_string() }).collect();
            s.build = Some(violet::faceplate::building::Build { title: "Tide table".into(), stage: violet::faceplate::building::Stage::Building, share: Some(if work == "flower" { 100 } else { 88 }) });
            crate::build::at_the_edge(true);
            crate::build::show(s.build.as_ref());
            let mut home = Home::new();
            home.layout = Default::default();
            home.arrange(&s.apps);
            let mut cv = Canvas::new(W, H);
            let all = cv.bounds();
            for n in 0..60 {
                home.motion_ms = n as f64 * 50.0;
                home.draw(&mut cv, &Fonts::faceplate(), &s, all);
                if n == 40 && work == "flower" {
                    // (the one that acts opens only when the app is done, and that is what one wants to see of it)
                    crate::build::is_done(home.motion_ms, 5000.0);
                }
            }
            let mut out = format!("P6 {W} {H} 255\n").into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/{work}.ppm"), out).unwrap();
            crate::build::show(None);
            crate::build::at_the_edge(false);
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// Search, Rename, an update and what the Mac offers, light and dark: for the eye, and that nothing light is left in the dark.
    #[test]
    fn homes_other_pages_wear_the_dark_too() {
        let _held = fp::look::hold_worn();
        for look in ["light", "dark"] {
            let (mut home, mut s, fonts) = home(&[("appearance", look)]);
            let mut c = Canvas::new(violet::W, violet::H);
            let all = c.bounds();
            let bright = |c: &Canvas| c.px.iter().filter(|p| **p >> 8 & 255 > 0xD8).count() as f32 / c.px.len() as f32;
            let mut look_at = |c: &Canvas, name: &str| {
                shot(c, "HOME_SHOTS", &format!("{name}-{look}"));
                if look == "dark" {
                    assert!(bright(c) < 0.12, "{name}: {} of it is bright", bright(c));
                }
            };
            let mut r = crate::rename::Rename::open("compass", "Compass", "Compass", Canvas::new(violet::W, violet::H), Instant::now() - Duration::from_secs(2));
            r.keyboard.stand();
            r.draw(&mut c, &home.fonts, &fonts, all);
            look_at(&c, "rename");
            for (n, query) in ["", "no", "timer 5 minutes"].into_iter().enumerate() {
                home.searching = true;
                home.query = query.into();
                home.keyboard.stand();
                home.arrange(&s.apps);
                home.draw(&mut c, &fonts, &s, all);
                look_at(&c, &format!("search-{n}"));
            }
            home.searching = false;
            home.query.clear();
            s.update = Some(crate::update_card::Banner::Downloading { version: 32, pct: 40 });
            home.arrange_for(&s.apps, &s);
            home.draw(&mut c, &fonts, &s, all);
            look_at(&c, "update");
        }
        fp::look::wear(fp::look::Settings::default());
    }
}
