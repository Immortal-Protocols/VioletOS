//! Flagship iOS 26 Liquid Glass Home Screen for VioletOS (Moto G Pure 720x1600):
//! Twilight Ocean Horizon photographic wallpaper, 10 bespoke 3D glossy squircle
//! icons, Liquid Glass Shield pill, 4-column spacious app grid, and floating
//! frosted-glass dock — all cleanly below the 72 px front-camera notch bar.
use std::collections::HashSet;

use violet::paper::{self, sdf, CREAM, MUTED};
use violet::{mix, rgb, Canvas, Color, Fonts, Rect, H, W};

use crate::clock::Local;

const WALLPAPER_JPG: &[u8] = include_bytes!("../assets/wallpaper.jpg");
const ICON_LOCOMO: &[u8] = include_bytes!("../assets/icon_locomo.jpg");
const ICON_AGENT: &[u8] = include_bytes!("../assets/icon_agent.jpg");
const ICON_AFTERGLOW: &[u8] = include_bytes!("../assets/icon_afterglow.jpg");
const ICON_HYPERNOVA: &[u8] = include_bytes!("../assets/icon_hypernova.jpg");
const ICON_VIOLETCITY: &[u8] = include_bytes!("../assets/icon_violetcity.jpg");
const ICON_BITCHAT: &[u8] = include_bytes!("../assets/icon_bitchat.jpg");
const ICON_SKYBREAK: &[u8] = include_bytes!("../assets/icon_skybreak.jpg");
const ICON_OBSKURA: &[u8] = include_bytes!("../assets/icon_obskura.jpg");
const ICON_BUZZ: &[u8] = include_bytes!("../assets/icon_buzz.jpg");
const ICON_SETTINGS: &[u8] = include_bytes!("../assets/icon_settings.jpg");

const WHITE: Color = rgb(0xf8, 0xf8, 0xff);
const WHITE_DIM: Color = rgb(0xd0, 0xd4, 0xe4);

/// One app on the grid or dock.
#[derive(Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub title: String,
}

impl App {
    pub fn path(&self) -> String {
        format!("/apps/{}", self.name)
    }
}

/// The apps that ship with the phone, in grid order, under these names; every
/// other titled program in /apps (an app the agent installed) follows them.
pub const BUILT_IN: [(&str, &str); 4] = [
    ("ladybird", "Ladybird Browser"),
    ("bitchat", "Bitchat"),
    ("agent", "Violet Agent"),
    ("settings", "Settings"),
];

/// The grid from /apps/.home ("name<TAB>title" lines): the built-in apps that
/// are present, then the rest in the order they were installed.
pub fn apps(listing: &str) -> Vec<App> {
    let listed: Vec<(&str, &str)> = listing.lines().filter_map(|l| l.split_once('\t')).collect();
    let built_in = BUILT_IN
        .iter()
        .filter(|(n, _)| listed.iter().any(|(l, _)| l == n))
        .map(|(n, t)| App { name: n.to_string(), title: t.to_string() });
    let has_locomo = listed.iter().any(|(name, _)| *name == "locomo");
    let others = listed
        .iter()
        .filter(|(n, _)| *n != "home" && !(has_locomo && *n == "music") && !BUILT_IN.iter().any(|(b, _)| b == n))
        .map(|(n, t)| App { name: n.to_string(), title: t.to_string() });
    built_in.chain(others).take(MAX_APPS).collect()
}

/// Violet Shield as the Open Runtime reports it ("shield" in /dev/violet/sys).
#[derive(Clone, Default, PartialEq)]
pub struct Shield {
    pub known: bool,
    /// The link to the Mac is on (Settings › Phone Link; off by default).
    pub on: bool,
    pub linked: bool,
    pub warnings: u32,
}

pub struct State {
    pub now: Option<Local>,
    pub apps: Vec<App>,
    pub running: HashSet<String>,
    pub pressed: Option<usize>,
    pub launch_error: Option<String>,
    pub notice: Option<String>,
    pub can_lock: bool,
    pub shield: Shield,
    pub listening: bool,
    pub sheet: Option<crate::sheet::Sheet>,
}

pub const PILL: usize = usize::MAX;
pub const LOCK: usize = usize::MAX - 1;
pub const MAX_APPS: usize = 20;

const DOCK_RECT: Rect = Rect::new(24, 1390, 696, 1564);
const ICON_SIZE: i32 = 124;
const GRID_COLS: [i32; 4] = [106, 275, 445, 614];
const GRID_TOP: i32 = 340;
const GRID_ROW_H: i32 = 210;
const LABEL_WIDTH: i32 = 156;

/// Up to 4 core apps pinned to the floating Liquid Glass dock.
fn dock_indices(apps: &[App]) -> Vec<usize> {
    let mut out = Vec::with_capacity(4);
    let preferred = ["agent", "locomo", "bitchat", "settings"];
    for &p in &preferred {
        if out.len() >= 4 {
            break;
        }
        // If both `locomo` and built-in `music` exist, prefer `locomo` in dock.
        if p == "music" && apps.iter().any(|a| a.name == "locomo") {
            continue;
        }
        if let Some(i) = apps.iter().position(|a| a.name == p) {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    out
}

fn centre(i: usize, apps: &[App]) -> (i32, i32, bool) {
    let dock = dock_indices(apps);
    if let Some(pos) = dock.iter().position(|&idx| idx == i) {
        let n = dock.len().max(1) as i32;
        let span = DOCK_RECT.width() - 32;
        let step = span / n;
        let cx = DOCK_RECT.x0 + 16 + step * pos as i32 + step / 2;
        let cy = (DOCK_RECT.y0 + DOCK_RECT.y1) / 2;
        return (cx, cy, true);
    }
    let grid_pos = (0..i).filter(|idx| !dock.contains(idx)).count();
    let col = grid_pos % 4;
    let row = (grid_pos / 4) as i32;
    let cy = GRID_TOP + row * GRID_ROW_H;
    (GRID_COLS[col], cy, false)
}

pub fn tile_rect(i: usize, apps: &[App]) -> Rect {
    let (cx, cy, in_dock) = centre(i, apps);
    if in_dock {
        Rect::new(cx - 72, cy - 72, cx + 72, cy + 72)
    } else {
        Rect::new(cx - 76, cy - 68, cx + 76, cy + 106)
    }
}

pub fn pill_rect() -> Rect {
    Rect::new(404, 102, 686, 176)
}

pub fn lock_rect() -> Rect {
    Rect::new(556, 192, 686, 250)
}

pub fn hit(s: &State, x: i32, y: i32) -> Option<usize> {
    if s.shield.known && pill_rect().contains(x, y) {
        return Some(PILL);
    }
    if s.can_lock && lock_rect().contains(x, y) {
        return Some(LOCK);
    }
    (0..s.apps.len()).find(|&i| tile_rect(i, &s.apps).contains(x, y))
}

pub fn region(s: &State, pressed: usize) -> Rect {
    if pressed == PILL {
        pill_rect().inset(-12)
    } else if pressed == LOCK {
        lock_rect().inset(-4)
    } else {
        tile_rect(pressed, &s.apps).inset(-10)
    }
}

/// Pre-rendered rounded squircle icon (124x124 RGB + alpha mask).
struct IconImg {
    w: usize,
    h: usize,
    px: Vec<Color>,
    alpha: Vec<u8>,
}

impl IconImg {
    fn draw_centered(&self, c: &mut Canvas, cx: i32, cy: i32, dim: bool) {
        let x0 = cx - self.w as i32 / 2;
        let y0 = cy - self.h as i32 / 2;
        let clip = c.clip();
        let shadow = Rect::new(x0 + 2, y0 + 10, x0 + self.w as i32 - 2, y0 + self.h as i32 + 8);
        if !shadow.intersect(clip).is_empty() {
            c.round_rect_alpha(shadow, 30.0, rgb(0, 0, 0), 0.34);
        }
        for y in 0..self.h {
            let dy = y0 + y as i32;
            if dy < clip.y0 || dy >= clip.y1 {
                continue;
            }
            for x in 0..self.w {
                let dx = x0 + x as i32;
                if dx < clip.x0 || dx >= clip.x1 {
                    continue;
                }
                let idx = y * self.w + x;
                let a = self.alpha[idx];
                if a == 0 {
                    continue;
                }
                let mut col = self.px[idx];
                if dim {
                    col = mix(col, rgb(0, 0, 0), 0.28);
                }
                if a == 255 {
                    c.px[dy as usize * W + dx as usize] = col;
                } else {
                    c.blend8(dx, dy, col, a);
                }
            }
        }
    }
}

fn decode_rgb(jpg: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut dec = jpeg_decoder::Decoder::new(jpg);
    let data = dec.decode().ok()?;
    let info = dec.info()?;
    Some((info.width as usize, info.height as usize, data))
}

fn build_wallpaper() -> Canvas {
    let mut c = Canvas::new(W, H);
    if let Some((sw, sh, data)) = decode_rgb(WALLPAPER_JPG) {
        for y in 0..H {
            let sy = (y * sh / H).min(sh - 1);
            // Subtle top/bottom contrast scrim so status, clock, and dock pop cleanly
            let scrim = if y < 280 {
                0.26 * (1.0 - y as f32 / 280.0)
            } else if y > 1300 {
                0.28 * ((y - 1300) as f32 / 300.0)
            } else {
                0.0
            };
            for x in 0..W {
                let sx = (x * sw / W).min(sw - 1);
                let i = (sy * sw + sx) * 3;
                let col = rgb(data[i], data[i + 1], data[i + 2]);
                c.px[y * W + x] = if scrim > 0.001 { mix(col, rgb(6, 8, 18), scrim) } else { col };
            }
        }
        return c;
    }
    paper::wallpaper(W, H)
}

fn build_jpg_icon(jpg: &[u8]) -> Option<IconImg> {
    let (sw, sh, data) = decode_rgb(jpg)?;
    let size = ICON_SIZE as usize;
    let r = 29.0f32;
    let half = size as f32 * 0.5;
    let mut px = Vec::with_capacity(size * size);
    let mut alpha = Vec::with_capacity(size * size);
    for y in 0..size {
        let sy = (y * sh / size).min(sh - 1);
        for x in 0..size {
            let sx = (x * sw / size).min(sw - 1);
            let i = (sy * sw + sx) * 3;
            let mut col = rgb(data[i], data[i + 1], data[i + 2]);
            let d = sdf::rbox(x as f32 + 0.5, y as f32 + 0.5, half, half, half, half, r);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            // Subtle iOS 26 specular glass edge highlight along top/left rim
            let rim = (1.0 - (d + 1.0).abs()).max(0.0);
            let top_light = (1.0 - (y as f32 / size as f32) * 1.15).clamp(0.0, 1.0);
            if rim > 0.0 && top_light > 0.0 {
                col = mix(col, WHITE, rim * (0.14 + 0.26 * top_light));
            }
            px.push(col);
            alpha.push((cov * 255.0) as u8);
        }
    }
    Some(IconImg { w: size, h: size, px, alpha })
}

fn build_fallback_icon(fonts: &Fonts, title: &str) -> IconImg {
    let size = ICON_SIZE as usize;
    let mut tile = Canvas::new(size, size);
    // Frosted violet-blue Liquid Glass fallback squircle with crisp initial
    tile.gradient(tile.bounds(), rgb(56, 82, 178), rgb(92, 42, 152));
    let ch = title.chars().next().unwrap_or('V').to_ascii_uppercase().to_string();
    let face = fonts.bold(58.0);
    face.centered(&mut tile, &ch, 0, size as i32, size as i32 / 2 + 20, WHITE);
    let r = 29.0f32;
    let half = size as f32 * 0.5;
    let mut alpha = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let d = sdf::rbox(x as f32 + 0.5, y as f32 + 0.5, half, half, half, half, r);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            let rim = (1.0 - (d + 1.0).abs()).max(0.0);
            if rim > 0.0 {
                let idx = y * size + x;
                tile.px[idx] = mix(tile.px[idx], WHITE, rim * 0.35);
            }
            alpha.push((cov * 255.0) as u8);
        }
    }
    IconImg { w: size, h: size, px: tile.px.to_vec(), alpha }
}

fn icon_bytes(name: &str) -> Option<&'static [u8]> {
    match name {
        "locomo" | "music" => Some(ICON_LOCOMO),
        "agent" => Some(ICON_AGENT),
        "afterglow" => Some(ICON_AFTERGLOW),
        "hypernova" => Some(ICON_HYPERNOVA),
        "violetcity" => Some(ICON_VIOLETCITY),
        "bitchat" => Some(ICON_BITCHAT),
        "skybreak" => Some(ICON_SKYBREAK),
        "obskura" => Some(ICON_OBSKURA),
        "buzz" => Some(ICON_BUZZ),
        "settings" => Some(ICON_SETTINGS),
        _ => None,
    }
}

pub struct Art {
    wallpaper: Canvas,
    icons: Vec<(String, IconImg)>,
}

impl Art {
    pub fn new() -> Art {
        Art { wallpaper: build_wallpaper(), icons: Vec::new() }
    }
    pub fn prepare(&mut self, fonts: &Fonts, apps: &[App]) {
        self.icons.retain(|(n, _)| apps.iter().any(|a| a.name == *n));
        for a in apps {
            if self.icons.iter().any(|(n, _)| *n == a.name) {
                continue;
            }
            let img = icon_bytes(&a.name)
                .and_then(build_jpg_icon)
                .unwrap_or_else(|| build_fallback_icon(fonts, &a.title));
            self.icons.push((a.name.clone(), img));
        }
    }
}

pub fn draw_clipped(c: &mut Canvas, f: &Fonts, art: &Art, s: &State, r: Rect) {
    c.set_clip(r);
    draw(c, f, art, s);
    c.reset_clip();
}

pub fn draw(c: &mut Canvas, f: &Fonts, art: &Art, s: &State) {
    c.copy_rows(&art.wallpaper, 0, H as i32);
    grid(c, f, art, s);
    if let Some(sheet) = &s.sheet {
        crate::sheet::draw_sheet(c, f, sheet);
    }
}

fn glass_rect(c: &mut Canvas, r: Rect, radius: f32, tint: Color, fill_alpha: f32) {
    let clip = c.clip();
    let shadow = r.offset(0, 6);
    if !shadow.intersect(clip).is_empty() {
        c.round_rect_alpha(shadow, radius, rgb(0, 0, 0), 0.24);
    }
    let area = r.intersect(clip);
    if area.is_empty() {
        return;
    }
    c.round_rect_alpha(r, radius, tint, fill_alpha);
    // Crisp specular glass rim
    let cx = (r.x0 + r.x1) as f32 * 0.5;
    let cy = (r.y0 + r.y1) as f32 * 0.5;
    let hx = r.width() as f32 * 0.5;
    let hy = r.height() as f32 * 0.5;
    for y in area.y0..area.y1 {
        let top = (1.0 - (y - r.y0) as f32 / r.height().max(1) as f32).clamp(0.0, 1.0);
        for x in area.x0..area.x1 {
            let d = sdf::rbox(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, radius);
            let rim = (1.0 - (d + 0.75).abs()).max(0.0);
            if rim > 0.01 {
                c.blend(x, y, WHITE, rim * (0.18 + 0.28 * top * top));
            }
        }
    }
}

fn grid(c: &mut Canvas, f: &Fonts, art: &Art, s: &State) {
    // Hero Date + Clock below 72 px notch bar
    let date = s.now.as_ref().map(|t| t.date()).unwrap_or_else(|| "VioletOS".to_string());
    let date_face = f.bold(44.0);
    let max_w = pill_rect().x0 - if s.listening { 92 } else { 60 };
    let date_face = f.bold(44.0 * (max_w as f32 / date_face.width(&date).max(1) as f32).min(1.0));
    date_face.draw(c, &date, 42, 154, rgb(0, 0, 0));
    date_face.draw(c, &date, 40, 152, WHITE);

    if let Some(t) = &s.now {
        let clock_s = format!("{:02}:{:02}", t.hour, t.minute);
        let cf = f.medium(26.0);
        cf.draw(c, &clock_s, 42, 194, rgb(0, 0, 0));
        cf.draw(c, &clock_s, 40, 192, WHITE_DIM);
    }

    pill(c, f, s);

    if s.listening {
        let (mx, top) = (pill_rect().x0 as f32 - 22.0, pill_rect().y0 as f32 + 20.0);
        c.line(mx, top + 6.0, mx, top + 16.0, 12.0, paper::GOOD);
        c.circle(mx, top + 6.0, 6.0, paper::GOOD);
        c.circle(mx, top + 16.0, 6.0, paper::GOOD);
        c.arc(mx, top + 15.0, 11.0, 3.0, -std::f32::consts::PI, 0.0, paper::GOOD);
        c.line(mx, top + 26.0, mx, top + 31.0, 3.0, paper::GOOD);
    }

    // Optional notice / launch error line
    let line_w = if s.can_lock { lock_rect().x0 - 60 } else { W as i32 - 80 };
    if let Some(message) = &s.launch_error {
        let face = f.medium(24.0);
        face.draw(c, &face.fit(message, line_w), 40, 238, paper::ALERT);
    } else if let Some(notice) = &s.notice {
        let face = f.regular(24.0);
        face.draw(c, &face.fit(notice, line_w), 40, 238, WHITE_DIM);
    }

    if s.can_lock {
        let r = lock_rect();
        let pressed = s.pressed == Some(LOCK);
        glass_rect(c, r, 28.0, rgb(18, 22, 42), if pressed { 0.62 } else { 0.42 });
        let face = f.medium(25.0);
        face.centered(c, "Lock", r.x0, r.x1, r.y0 + 38, WHITE);
    }

    // Floating Liquid Glass Dock at bottom
    if !dock_indices(&s.apps).is_empty() {
        glass_rect(c, DOCK_RECT, 44.0, rgb(18, 22, 44), 0.44);
    }

    // Draw all apps (grid + dock)
    let label = f.medium(24.0);
    for (i, a) in s.apps.iter().enumerate() {
        let (cx, cy, in_dock) = centre(i, &s.apps);
        let pressed = s.pressed == Some(i);
        if let Some((_, img)) = art.icons.iter().find(|(n, _)| *n == a.name) {
            img.draw_centered(c, cx, cy + if pressed { 3 } else { 0 }, pressed);
        }
        if !in_dock {
            let text = label.fit(&a.title, LABEL_WIDTH);
            let (left, right) = (cx - LABEL_WIDTH / 2, cx + LABEL_WIDTH / 2);
            label.centered(c, &text, left + 1, right + 1, cy + 92, rgb(0, 0, 0));
            label.centered(c, &text, left, right, cy + 90, if pressed { WHITE_DIM } else { WHITE });
        }
        if s.running.contains(&a.path()) {
            let dot_y = if in_dock { cy as f32 + 72.0 } else { cy as f32 + 104.0 };
            c.circle(cx as f32, dot_y, 3.5, WHITE);
        }
    }
}

/// Liquid Glass Shield pill in the top-right.
fn pill(c: &mut Canvas, f: &Fonts, s: &State) {
    if !s.shield.known {
        return;
    }
    let r = pill_rect();
    let alert = s.shield.warnings > 0;
    let pressed = s.pressed == Some(PILL);
    let tint = if alert { rgb(120, 48, 24) } else { rgb(18, 22, 46) };
    glass_rect(c, r, 37.0, tint, if pressed { 0.65 } else { 0.46 });

    let dot_col = if alert {
        rgb(0xfb, 0x71, 0x85)
    } else if s.shield.linked {
        rgb(0x34, 0xd3, 0x99)
    } else {
        MUTED
    };
    c.circle((r.x0 + 34) as f32, (r.y0 + r.height() / 2) as f32, 7.0, dot_col);

    let text = if alert {
        let count = s.shield.warnings;
        let suffix = if count == 1 { "" } else { "s" };
        format!("Shield · {count} alert{suffix}")
    } else if s.shield.linked {
        "Shield · Linked".to_string()
    } else if !s.shield.on {
        "Shield · Off".to_string()
    } else {
        "Shield · Waiting".to_string()
    };
    let face = f.medium(25.0);
    let max_width = r.width() - 68;
    let face = f.medium(25.0 * (max_width as f32 / face.width(&text).max(1) as f32).min(1.0));
    face.draw(c, &text, r.x0 + 54, r.y0 + 46, if s.shield.linked || alert { WHITE } else { CREAM });
}
