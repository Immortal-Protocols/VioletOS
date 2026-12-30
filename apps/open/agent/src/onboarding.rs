//! First-run presentation only. Agent still owns authentication, QR exchange and camera.
use super::{rgb, Agent, Canvas, Fonts, Rect};
use std::time::{Duration, Instant};
use violet::{device, faceplate::flower};

const MARKER: &str = "/data/agent.setup";
const MAIN: Rect = Rect::new(32, 1306, 688, 1412);
const SKIP: Rect = Rect::new(32, 1416, 688, 1532);
const BACK: Rect = Rect::new(16, 82, 206, 190);
const SOLO: Rect = Rect::new(32, 244, 688, 686);
const MAC: Rect = Rect::new(32, 710, 688, 1248);
const INFO: Rect = Rect::new(328, 1094, 416, 1190);
const CONTINUE: Rect = Rect::new(32, 1416, 688, 1524);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Choices,
    Shield,
    SignIn,
    Pair,
    Wifi,
    Done,
}
pub(super) struct Setup {
    page: Page,
    mac: Option<bool>,
    down: Option<(i32, i32)>,
    busy: bool,
    notice: &'static str,
    last_check: Instant,
    network: bool,
}
impl Setup {
    pub fn new(active: bool) -> Self {
        Self {
            page: if active { Page::Choices } else { Page::Done },
            mac: None,
            down: None,
            busy: false,
            notice: "",
            last_check: Instant::now(),
            network: false,
        }
    }
    pub fn active(&self) -> bool {
        self.page != Page::Done
    }
    pub fn start(fresh: bool, enabled: bool, a: &Agent, phone: Option<&Agent>) -> Self {
        let run = enabled
            && !a.emulator
            && !a.paired()
            && !phone.is_some_and(Agent::phone_voice_ready)
            && (fresh || std::fs::read(MARKER).is_ok_and(|m| m == b"pending"));
        if run {
            let _ = std::fs::write(MARKER, b"pending");
        }
        Self::new(run)
    }
    fn finish(&mut self, a: &mut Agent) {
        a.stop_scan();
        if a.invitation.take().is_some() && !a.paired() {
            a.connect();
        }
        if let Err(e) = std::fs::write(MARKER, b"done") {
            println!("agent: setup completion unavailable: {e}");
        }
        self.page = Page::Done;
        a.dirty = true;
        violet::sys("home");
    }
    pub fn tick(&mut self, a: &mut Agent) {
        if !self.active() {
            return;
        }
        if self.page == Page::Pair && a.paired() {
            self.finish(a);
            return;
        }
        if self.busy {
            let (busy, notice) = a.setup_login_state();
            if !busy {
                self.busy = false;
                if a.phone_voice_ready() {
                    self.finish(a);
                    return;
                }
                self.notice = if notice == "Sign-in cancelled." {
                    ""
                } else {
                    notice
                };
                a.dirty = true;
            }
        }
        if self.page == Page::Wifi && self.last_check.elapsed() > Duration::from_secs(1) {
            self.last_check = Instant::now();
            if violet::wifi::state().connected != 0 {
                self.advance(a);
                if !a.focused {
                    violet::sys("open /apps/agent");
                }
            }
        }
    }
    fn advance(&mut self, a: &mut Agent) {
        let Some(mac) = self.mac else { return };
        self.page = if mac { Page::Pair } else { Page::SignIn };
        a.change_route = mac != a.phone.is_none();
        a.dirty = true;
    }
    pub fn event(&mut self, a: &mut Agent, e: &violet::Event) {
        if e.kind == device::TOUCH_DOWN {
            self.down = Some((e.x, e.y));
        }
        if e.kind == device::TOUCH_UP {
            if let Some((x, y)) = self.down.take() {
                if (x - e.x).abs().max((y - e.y).abs()) < 28 {
                    self.tap(a, x, y);
                }
            }
        }
    }
    pub fn blur(&mut self, a: &mut Agent) {
        self.down = None;
        if self.page == Page::Pair {
            a.stop_scan();
        }
    }
    fn tap(&mut self, a: &mut Agent, x: i32, y: i32) {
        let hit = |r: Rect| r.contains(x, y);
        a.dirty = true;
        if self.busy {
            if hit(BACK) {
                a.cancel_setup_login();
            }
            return;
        }
        self.notice = "";
        match self.page {
            Page::Choices => {
                if hit(INFO) {
                    self.page = Page::Shield
                } else if hit(SOLO) {
                    self.mac = Some(false)
                } else if hit(MAC) {
                    self.mac = Some(true)
                } else if hit(CONTINUE) && self.mac.is_some() {
                    self.network = violet::wifi::state().connected != 0;
                    if self.network {
                        self.advance(a)
                    } else {
                        self.page = Page::Wifi
                    }
                }
            }
            Page::Shield => self.page = Page::Choices,
            Page::Done => {}
            _ if hit(BACK) => {
                a.stop_scan();
                if a.invitation.take().is_some() && !a.paired() {
                    a.connect();
                }
                self.page = Page::Choices;
            }
            _ if hit(SKIP) => self.finish(a),
            Page::Wifi if hit(MAIN) => {
                if violet::wifi::state().connected != 0 {
                    self.advance(a)
                } else {
                    violet::sys("set ui.settings wifi");
                    violet::sys("open /apps/settings");
                }
            }
            Page::SignIn if hit(MAIN) => {
                if a.phone_voice_ready() {
                    self.finish(a)
                } else {
                    self.busy = a.start_setup_login();
                }
            }
            Page::Pair if hit(MAIN) => {
                if a.scanning.is_some() || a.invitation.is_some() {
                    a.stop_scan();
                    a.invitation = None;
                    a.connect();
                } else {
                    a.start_scan();
                }
            }
            _ => {}
        }
    }
}

const INK: u32 = 0xff1f1d1c;
const WHITE: u32 = 0xffffffff;
const GREY: u32 = 0xff65645d;
fn text(c: &mut Canvas, f: &Fonts, t: &str, x: i32, y: i32, size: f32, color: u32) {
    let face = f.medium(size);
    if x < 0 {
        face.centered(c, t, 0, 720, y, color);
    } else {
        face.draw(c, t, x, y, color);
    }
}
fn pill(c: &mut Canvas, f: &Fonts, r: Rect, t: &str, on: bool) {
    c.round_rect(r, 52., if on { INK } else { 0xffe0dfd8 });
    text(c, f, t, -1, r.y0 + 65, 30., if on { WHITE } else { GREY });
}
fn bloom(c: &mut Canvas, x: f32, y: f32, size: f32) {
    let film = flower::Film::Seed;
    flower::draw(
        c,
        film,
        flower::Moment {
            t: film.bloom(),
            lives: 0.,
            sways: 0.,
            much: 0.,
        },
        (x / 2., y / 2.),
        size / 2.,
        INK,
        1.,
    );
}
fn device_art(c: &mut Canvas, y: i32, mac: bool) {
    if mac {
        c.round_rect(Rect::new(78, y - 34, 194, y + 36), 6., INK);
        c.fill(Rect::new(81, y - 31, 191, y + 32), WHITE);
        bloom(c, 134., y as f32, 54.);
        c.round_rect(Rect::new(68, y + 35, 205, y + 40), 2., GREY);
    }
    let (x, y, w) = if mac { (186, y + 14, 15) } else { (137, y, 25) };
    c.round_rect(Rect::new(x - w, y - 2 * w, x + w, y + 2 * w), 8., INK);
    c.round_rect(
        Rect::new(x - w + 2, y - 2 * w + 2, x + w - 2, y + 2 * w - 2),
        6.,
        WHITE,
    );
    c.circle(x as f32, (y - 2 * w + 2) as f32, 3., INK);
    bloom(c, x as f32, y as f32, w as f32 * 1.7);
}
fn row(c: &mut Canvas, f: &Fonts, y: i32, k: usize, title: &str, body: &str) {
    let mut line = |x: i32, z: i32, u: i32, v: i32| {
        c.line(x as f32, (y + z) as f32, u as f32, (y + v) as f32, 3., INK)
    };
    match k {
        0 => {
            for (i, h) in [4, 11, 18, 9, 5].into_iter().enumerate() {
                let x = 79 + i as i32 * 8;
                line(x, 10 - h, x, 10 + h);
            }
        }
        1 => {
            for (x, z) in [(91, 2), (99, 2), (86, 12), (104, 12), (91, 22), (99, 22)] {
                c.circle(x as f32, (y + z) as f32, 9., INK);
            }
            for (x, z) in [(91, 2), (99, 2), (86, 12), (104, 12), (91, 22), (99, 22)] {
                c.circle(x as f32, (y + z) as f32, 6., WHITE);
            }
            c.line(95., (y - 4) as f32, 95., (y + 28) as f32, 2.7, INK);
        }
        _ => {
            line(78, -1, 95, -8);
            line(95, -8, 112, -1);
            line(78, -1, 80, 18);
            line(112, -1, 110, 18);
            line(80, 18, 95, 30);
            line(95, 30, 110, 18);
            line(87, 10, 93, 16);
            line(93, 16, 104, 5);
        }
    }
    text(c, f, title, 140, y + 18, 28., INK);
    f.regular(27.).draw(c, body, 140, y + 54, GREY);
}
impl Setup {
    pub fn draw(&self, a: &Agent, c: &mut Canvas, f: &Fonts) {
        c.fill(c.bounds(), rgb(243, 242, 237));
        if matches!(self.page, Page::Choices | Page::Shield) {
            text(c, f, "Set Up Violet", -1, 178, 57., INK);
            for (mac, r, name) in [(false, SOLO, "Violet"), (true, MAC, "Violet + Mac")] {
                c.round_rect(r, 52., WHITE);
                if self.mac == Some(mac) {
                    c.round_rect(r, 52., INK);
                    c.round_rect(
                        Rect::new(r.x0 + 4, r.y0 + 4, r.x1 - 4, r.y1 - 4),
                        48.,
                        WHITE,
                    );
                }
                let y = r.y0 + 110;
                device_art(c, y, mac);
                text(c, f, name, 232, y + 15, 43., INK);
                c.circle(630., y as f32, 19., 0xffcecdc7);
                c.circle(630., y as f32, 16., WHITE);
                if self.mac == Some(mac) {
                    c.circle(630., y as f32, 19., INK);
                    c.line(621., y as f32, 628., (y + 6) as f32, 3., WHITE);
                    c.line(628., (y + 6) as f32, 639., (y - 7) as f32, 3., WHITE);
                }
                row(
                    c,
                    f,
                    y + 101,
                    0,
                    "Voice + Ears",
                    if mac {
                        "Local on Mac"
                    } else {
                        "Local on Violet"
                    },
                );
                row(
                    c,
                    f,
                    y + 199,
                    1,
                    "Brain",
                    if mac {
                        "Local on Mac (Inkling 2 Mini) or ChatGPT"
                    } else {
                        "ChatGPT"
                    },
                );
            }
            row(c, f, 1117, 2, "Violet Shield", "Active AI defense");
            c.circle(372., 1142., 16., GREY);
            c.circle(372., 1142., 14., WHITE);
            text(c, f, "i", 369, 1150, 23., GREY);
            text(c, f, "You can switch anytime.", -1, 1365, 26., GREY);
            pill(c, f, CONTINUE, "Continue", self.mac.is_some());
            if self.page == Page::Shield {
                c.round_rect_alpha(c.bounds(), 0., rgb(0, 0, 0), 0.4);
                c.round_rect(Rect::new(42, 336, 678, 1258), 50., WHITE);
                text(c, f, "Violet Shield", 86, 452, 48., INK);
                let face = f.regular(29.);
                let mut y = 535;
                for para in [
                    "Violet for Mac securely connects and monitors your Violet phone with a local AI.",
                    "If an app does something unusual, Violet Shield can freeze it in as little as one second.",
                    "Turn Violet Shield on or off in Violet for Mac settings.",
                ] {
                    for line in super::wrap(&face, para, 549) {
                        face.draw(c, &line, 86, y, INK);
                        y += 42;
                    }
                    y += 24;
                }
                c.fill(Rect::new(86, 988, 634, 990), 0xffddddda);
                text(c, f, "Current Violet Shield local model", 86, 1036, 25., GREY);
                text(c, f, "EmbeddingGemma 2", 86, 1080, 27., INK);
                pill(c, f, Rect::new(86, 1120, 634, 1224), "Got it", true);
            }
            return;
        }
        text(c, f, "‹  Back", 54, 146, 30., INK);
        match self.page {
            Page::SignIn => {
                bloom(c, 229., 574., 158.);
                text(c, f, "+", 333, 594, 54., GREY);
                let badge = include_bytes!("models/openai.alpha");
                for y in 0..132 {
                    for x in 0..132 {
                        c.blend8(422 + x, 508 + y, INK, badge[(y / 3 * 44 + x / 3) as usize]);
                    }
                }
                text(c, f, "Sign in to ChatGPT", -1, 775, 58., INK);
                pill(
                    c,
                    f,
                    MAIN,
                    if self.busy {
                        "Signing in…"
                    } else {
                        "Continue with ChatGPT"
                    },
                    true,
                );
            }
            Page::Wifi => {
                text(c, f, "Connect to Wi-Fi", -1, 613, 58., INK);
                text(
                    c,
                    f,
                    "Violet needs Wi-Fi to finish setup.",
                    -1,
                    707,
                    30.,
                    GREY,
                );
                pill(c, f, MAIN, "Connect to Wi-Fi", true);
            }
            Page::Pair => {
                let scan = a.scanning.is_some();
                text(
                    c,
                    f,
                    if scan {
                        "Scan your Mac’s code"
                    } else {
                        "Pair your Mac"
                    },
                    -1,
                    284,
                    54.,
                    INK,
                );
                if scan {
                    text(
                        c,
                        f,
                        "Point Violet’s camera at the code in",
                        -1,
                        367,
                        30.,
                        GREY,
                    );
                    text(c, f, "Violet for Mac.", -1, 409, 30., GREY);
                    super::draw_preview(c, a.preview.as_ref(), Rect::new(55, 477, 665, 1197));
                    if a.camera_failed {
                        text(c, f, "Camera unavailable", -1, 814, 30., WHITE);
                    }
                } else if a.invitation.is_some() {
                    text(c, f, "Pairing…", -1, 787, 36., INK);
                } else {
                    text(
                        c,
                        f,
                        "Open Violet for Mac and",
                        -1,
                        366,
                        30.,
                        GREY,
                    );
                    text(c, f, "show this code to its camera.", -1, 408, 30., GREY);
                    if a.secret.is_some() {
                        super::draw_qr(c, &a.pairing_url(), Rect::new(108, 474, 612, 978));
                    }
                    c.round_rect(Rect::new(32, 1040, 688, 1220), 42., WHITE);
                    device_art(c, 1130, true);
                    text(c, f, "Get Violet for Mac", 242, 1116, 28., GREY);
                    text(c, f, "tellviolet.com/download", 242, 1162, 30., INK);
                }
                pill(
                    c,
                    f,
                    MAIN,
                    if scan || a.invitation.is_some() {
                        "Show my phone’s code"
                    } else {
                        "Scan the Mac’s code instead"
                    },
                    true,
                );
            }
            _ => {}
        }
        if !self.notice.is_empty() {
            let face = f.regular(25.);
            face.centered(c, &face.fit(self.notice, 640), 0, 720, 1258, GREY);
        }
        if !self.busy {
            text(c, f, "Skip for now", -1, 1484, 30., INK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shield_does_not_switch_or_commit_a_choice() {
        let mut a = crate::test_agent();
        let mut s = Setup::new(true);
        s.tap(&mut a, 362, 1460);
        assert_eq!(s.page, Page::Choices);
        s.tap(&mut a, 200, 302);
        s.tap(&mut a, 372, 1142);
        assert_eq!(s.page, Page::Shield);
        s.tap(&mut a, 214, 1169);
        assert_eq!(s.mac, Some(false));
        assert_eq!(s.page, Page::Choices);
        assert!(!a.change_route);
    }
    #[test]
    fn mac_and_phone_route_through_their_own_views() {
        let mut a = crate::test_agent();
        let mut s = Setup::new(true);
        s.tap(&mut a, 224, 881);
        s.advance(&mut a);
        assert_eq!(s.page, Page::Pair);
        assert!(!a.change_route);
        s.tap(&mut a, 90, 122);
        s.tap(&mut a, 200, 321);
        s.advance(&mut a);
        assert_eq!(s.page, Page::SignIn);
        assert!(a.change_route);
    }
    #[test]
    fn render_setup_pages() {
        let a = crate::test_agent();
        let mut s = Setup::new(true);
        let f = Fonts::load();
        for page in [
            Page::Choices,
            Page::Shield,
            Page::SignIn,
            Page::Pair,
            Page::Wifi,
        ] {
            s.page = page;
            let mut c = Canvas::new(720, 1600);
            s.draw(&a, &mut c, &f);
            assert!(c.px.iter().filter(|x| **x == INK).count() > 500);
            if let Some(dir) = std::env::var_os("VIOLET_SETUP_SHOTS") {
                let mut bytes = b"P6\n720 1600\n255\n".to_vec();
                for color in c.px.iter() {
                    bytes.extend_from_slice(&color.to_be_bytes()[1..]);
                }
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("{page:?}.ppm")),
                    bytes,
                )
                .unwrap();
            }
        }
    }
}
