//! Home screen: Swiss Editorial Light categorized grid + Pixel-style bottom Agent mic.
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;

use violet::canvas::mix_w;
use violet::{mix, rgb, Canvas, Color, Fonts, Rect, H, W};

use crate::clock::Local;

// Swiss Editorial Light design tokens (matching violet-repos/src/style.rs)
pub const BG_ALABASTER: Color = rgb(246, 245, 241);
pub const CARD_WHITE: Color = rgb(255, 255, 255);
pub const CARD_BORDER: Color = rgb(231, 229, 222);
pub const DIVIDER: Color = rgb(228, 226, 218);
pub const HERO_DARK: Color = rgb(28, 29, 34);
pub const INK: Color = rgb(21, 21, 20);
pub const INK_BODY: Color = rgb(71, 70, 66);
pub const MUTED: Color = rgb(109, 107, 100);
pub const DIM: Color = rgb(172, 170, 162);
pub const OPEN_BG: Color = rgb(234, 232, 225);
pub const COBALT: Color = rgb(43, 80, 216);
pub const GOOD: Color = rgb(31, 122, 76);
pub const AMBER: Color = rgb(224, 122, 22);
pub const DANGER: Color = rgb(200, 56, 56);
pub const VERMILION: Color = rgb(217, 83, 47);
/// Pixel V10 dual-ear voice colors (left ear: Bro warm orange, right ear: user mic cobalt-cyan).
pub const VOICE_ORANGE: Color = rgb(242, 102, 22);
pub const VOICE_BLUE: Color = rgb(18, 134, 245);

pub fn swiss_card(c: &mut Canvas, r: Rect, radius: f32) {
    c.round_rect(r, radius, CARD_BORDER);
    c.round_rect(r.inset(1), (radius - 1.0).max(1.0), CARD_WHITE);
}

pub fn center_baseline(face: &violet::Face, r: Rect) -> i32 {
    r.y0 + r.height() / 2 + (face.size() * 0.35) as i32
}

fn fit_text(face: &violet::Face, text: &str, max_w: i32) -> String {
    if face.width(text) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        let probe = format!("{out}…");
        if face.width(&probe) > max_w {
            out.pop();
            break;
        }
    }
    let trimmed = out.trim_end();
    format!("{trimmed}…")
}

// Special hit indices (above apps.len())
pub const PILL: usize = usize::MAX;
pub const LOCK: usize = usize::MAX - 1;
pub const MIC: usize = usize::MAX - 2;
pub const MIC_END: usize = usize::MAX - 3;
pub const MIC_OPEN: usize = usize::MAX - 4;
pub const WIFI: usize = usize::MAX - 5;
pub const SETUP: usize = usize::MAX - 6;

/// Apps that ship in /apps (kept for test compatibility).
pub const BUILT_IN: [(&str, &str); 5] = [
    ("ladybird", "Ladybird"),
    ("agent", "Agent"),
    ("music", "Music"),
    ("bitchat", "Bitchat"),
    ("settings", "Settings"),
];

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

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum WifiStatus {
    #[default]
    Off,
    Connecting,
    Reconnecting,
    Connected(u32),
}

impl WifiStatus {
    pub fn from_radio(state: &violet::wifi::State) -> Self {
        match state.link.as_str() {
            "unavailable" | "off" => Self::Off,
            "reconnecting" => Self::Reconnecting,
            "connecting" => Self::Connecting,
            _ if state.busy.as_deref() == Some("joining") => Self::Connecting,
            _ if state.connected != 0 => Self::Connected(violet::wifi::signal_bars(state.rssi)),
            _ if state.busy.is_some() => Self::Connecting,
            _ => Self::Off,
        }
    }

    pub fn animating(self) -> bool {
        matches!(self, Self::Connecting | Self::Reconnecting)
    }
}

/// What the phone still needs before the Agent can work: Home shows a big
/// button for it in place of the Agent dock.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Setup {
    #[default]
    Ready,
    /// Not on Wi-Fi: the button opens Settings › Wi-Fi.
    Wifi,
    /// On Wi-Fi, but the Agent has no Mac: the button opens the Agent's pairing code.
    Pair,
}

impl Setup {
    /// `paired` is the runtime's `status` field (None when it does not say).
    /// A phone with no Wi-Fi radio answering, or one hosting Phone Internet,
    /// is not asked to join a network.
    pub fn needed(radio: &violet::wifi::State, paired: Option<bool>) -> Self {
        let radio_present = !radio.link.is_empty() && radio.link != "unavailable";
        if radio_present && radio.connected == 0 && !radio.hosting {
            Self::Wifi
        } else if paired == Some(false) {
            Self::Pair
        } else {
            Self::Ready
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Shield {
    pub known: bool,
    /// The link to the Mac is on (Settings › Phone Link; off by default).
    pub on: bool,
    pub linked: bool,
    pub warnings: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AgentPhase {
    #[default]
    Idle,
    Connecting,
    Listening,
    Muted,
    Speaking,
}

#[derive(Clone, Default, PartialEq)]
pub struct AgentUi {
    pub paired: bool,
    pub phase: AgentPhase,
    pub level: u8,
    pub line: String,
}

impl AgentUi {
    pub fn active(&self) -> bool {
        self.phase != AgentPhase::Idle
    }
    pub fn animating(&self) -> bool {
        matches!(self.phase, AgentPhase::Connecting | AgentPhase::Listening | AgentPhase::Speaking)
    }
    pub fn parse(ui_val: &str, line_val: &str, linked_fallback: bool) -> Self {
        let mut parts = ui_val.trim().split('|');
        let paired_s = parts.next().unwrap_or("");
        let phase_s = parts.next().unwrap_or("");
        let level_s = parts.next().unwrap_or("0");
        let paired = match paired_s {
            "1" => true,
            "0" => false,
            _ => linked_fallback,
        };
        let phase = match phase_s {
            "connecting" => AgentPhase::Connecting,
            "listening" => AgentPhase::Listening,
            "muted" => AgentPhase::Muted,
            "speaking" => AgentPhase::Speaking,
            _ => AgentPhase::Idle,
        };
        let level = level_s.parse::<u8>().unwrap_or(0).min(100);
        let line = line_val.trim().replace('~', " ");
        Self { paired, phase, level, line }
    }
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
    pub wifi: WifiStatus,
    pub battery: i32,
    pub charging: bool,
    pub listening: bool,
    pub agent: AgentUi,
    pub setup: Setup,
    pub anim_tick: u32,
    pub row_scroll: [i32; CATEGORY_COUNT],
    pub sheet: Option<crate::sheet::Sheet>,
}

impl State {
    /// The setup button replaces the Agent dock, except during a conversation.
    pub fn setup_shown(&self) -> bool {
        self.setup != Setup::Ready && !self.agent.active()
    }
}

/// Parse `/apps/.home` lines ("name<TAB>title"), hiding internal/dock-removed apps.
pub fn apps(listing: &str) -> Vec<App> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for line in listing.lines() {
        let Some((name, title)) = line.split_once('\t') else { continue };
        let name = name.trim();
        let title = title.trim();
        if name.is_empty() || name == "home" || name == "bitchat" || !seen.insert(name.to_string()) {
            continue;
        }
        found.push(App { name: name.to_string(), title: title.to_string() });
    }
    // Prefer `locomo` over built-in `music` when both are present.
    if found.iter().any(|a| a.name == "locomo") {
        found.retain(|a| a.name != "music");
    }
    // Keep canonical order: built-ins in BUILT_IN order, then installed apps.
    let mut out = Vec::with_capacity(found.len());
    for &(bname, _) in &BUILT_IN {
        if let Some(pos) = found.iter().position(|a| a.name == bname) {
            out.push(found.remove(pos));
        }
    }
    out.extend(found);
    out
}

/// Editorial display label for known apps.
fn display_label(a: &App) -> &str {
    match a.name.as_str() {
        "locomo" | "music" => "Music",
        "afterglow" => "TV",
        "kino" => "Kino",
        "podcasts" => "Podcasts",
        "books" => "Books",
        "hypernova" => "Hypernova",
        "moonlander" => "Moon Lander",
        "orbit" => "Orbit",
        "stack" => "Stack",
        "meld" => "Meld",
        "bastion" => "Bastion",
        "skybreak" => "Skybreak",
        "violetcity" => "Violet City",
        "violet-repos" => "App Store",
        "agent" => "Agent",
        "obskura" => "Camera",
        "buzz" => "Chat",
        "settings" => "Settings",
        _ => &a.title,
    }
}

pub const CATEGORY_COUNT: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    ListenWatchLearn = 0,
    Play = 1,
    Work = 2,
    Personal = 3,
    People = 4,
}

impl Category {
    pub const ALL: [(Category, &'static str); CATEGORY_COUNT] = [
        (Category::ListenWatchLearn, "LISTEN, WATCH & LEARN"),
        (Category::Play, "PLAY"),
        (Category::Work, "WORK"),
        (Category::Personal, "PERSONAL"),
        (Category::People, "PEOPLE"),
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

pub fn category_of(name: &str) -> Category {
    match name {
        "locomo" | "music" | "afterglow" | "kino" | "podcasts" | "books" | "ladybird" | "news"
        | "radio" | "wiki" | "reader" => Category::ListenWatchLearn,
        "hypernova" | "moonlander" | "orbit" | "stack" | "meld" | "bastion" | "skybreak"
        | "violetcity" | "dice" | "scorekeeper" => Category::Play,
        "agent" | "violet-repos" | "notes" | "calendar" | "mail" | "tasks" | "docs" | "terminal"
        | "files" | "calculator" | "tips" | "wifispeed" | "example" => Category::Work,
        "buzz" | "phone" | "contacts" | "messages" | "signal" | "social" | "chat" => Category::People,
        _ => Category::Personal,
    }
}

fn rank_in_category(name: &str) -> usize {
    match name {
        // LISTEN, WATCH & LEARN
        "locomo" | "music" => 0,
        "afterglow" => 1,
        "kino" => 2,
        "podcasts" => 3,
        "books" => 4,
        "ladybird" => 5,
        // PLAY
        "hypernova" => 0,
        "moonlander" => 1,
        "orbit" => 2,
        "stack" => 3,
        "meld" => 4,
        "bastion" => 5,
        "skybreak" => 6,
        "violetcity" => 7,
        // WORK
        "agent" => 0,
        "violet-repos" => 1,
        "notes" => 2,
        // PERSONAL
        "obskura" => 0,
        "settings" => 1,
        "photosync" => 2,
        "themes" => 3,
        "sounds" => 4,
        // PEOPLE
        "buzz" => 0,
        "phone" => 1,
        "contacts" => 2,
        _ => 20,
    }
}

pub struct Section {
    pub category: Category,
    pub label: &'static str,
    pub header_y: i32,
    pub band: Rect,
    pub max_scroll: i32,
    pub scroll: i32,
    pub items: Vec<(usize, Rect)>, // (index into state.apps, scrolled icon rect)
}

const PAD_X: i32 = 30;
const TILE_SZ: i32 = 128;
const COL_GAP: i32 = 28;
const TILE_STEP: i32 = TILE_SZ + COL_GAP; // 156 px; 4 tiles = 30..626, 5th peeks 66 px at right edge!
const SEC_HEADER_H: i32 = 30;
const ROW_STRIDE: i32 = 210;
const FIRST_ROW_Y: i32 = 128;

pub fn battery_rect() -> Rect {
    Rect::new(330, 76, 422, 110)
}

pub fn wifi_rect() -> Rect {
    Rect::new(430, 76, 472, 110)
}

pub fn pill_rect() -> Rect {
    Rect::new(480, 76, W as i32 - 32, 110)
}

pub fn lock_rect() -> Rect {
    Rect::new(W as i32 - 28 - 104, 114, W as i32 - 28, 140)
}

pub fn mic_center() -> (i32, i32) {
    (W as i32 / 2, 1418)
}

pub fn mic_rect() -> Rect {
    let (cx, cy) = mic_center();
    Rect::new(cx - 94, cy - 94, cx + 94, cy + 94)
}

/// Tight bounding box around just the animated big mic dial & halo (5x smaller than the full dock).
pub fn mic_halo_region() -> Rect {
    let (cx, cy) = mic_center();
    Rect::new(cx - 120, cy - 120, cx + 120, cy + 120)
}

pub fn mic_end_rect() -> Rect {
    let (cx, cy) = mic_center();
    Rect::new(cx + 114, cy - 38, cx + 190, cy + 38)
}

/// Dedicated status strip directly above the mic button for status & messages from the Agent.
pub fn transcript_rect() -> Rect {
    Rect::new(32, 1192, W as i32 - 32, 1276)
}

pub fn mic_open_rect() -> Rect {
    let tr = transcript_rect();
    Rect::new(tr.x1 - 110, tr.y0 + 20, tr.x1 - 14, tr.y1 - 20)
}

/// The big setup card (Connect to Wi-Fi / Pair your Agent), where the Agent dock is.
pub fn setup_rect() -> Rect {
    Rect::new(32, 1196, W as i32 - 32, 1524)
}

/// The cobalt button along the bottom of the setup card (the whole card is tappable).
pub fn setup_button_rect() -> Rect {
    let r = setup_rect();
    Rect::new(r.x0 + 24, r.y1 - 24 - 104, r.x1 - 24, r.y1 - 24)
}

fn max_scroll_for(count: usize) -> i32 {
    if count == 0 {
        return 0;
    }
    let n = count as i32;
    let content_w = PAD_X + n * TILE_SZ + (n - 1) * COL_GAP + PAD_X;
    (content_w - W as i32).max(0)
}

pub fn layout(apps: &[App], row_scroll: &[i32; CATEGORY_COUNT]) -> Vec<Section> {
    let mut y = FIRST_ROW_Y;
    let mut sections = Vec::with_capacity(CATEGORY_COUNT);
    for (cat, label) in Category::ALL {
        let mut idxs: Vec<usize> = apps
            .iter()
            .enumerate()
            .filter(|(_, a)| category_of(&a.name) == cat)
            .map(|(i, _)| i)
            .collect();
        if idxs.is_empty() {
            continue;
        }
        idxs.sort_by_key(|&i| (rank_in_category(&apps[i].name), i));
        let max_scroll = max_scroll_for(idxs.len());
        let scroll = row_scroll[cat.index()].clamp(0, max_scroll);
        let header_y = y;
        let tile_y0 = header_y + SEC_HEADER_H;
        let mut items = Vec::with_capacity(idxs.len());
        for (slot, app_idx) in idxs.into_iter().enumerate() {
            let x0 = PAD_X + (slot as i32) * TILE_STEP - scroll;
            items.push((app_idx, Rect::new(x0, tile_y0, x0 + TILE_SZ, tile_y0 + TILE_SZ)));
        }
        let band = Rect::new(0, header_y, W as i32, header_y + ROW_STRIDE);
        y += ROW_STRIDE;
        sections.push(Section { category: cat, label, header_y, band, max_scroll, scroll, items });
    }
    sections
}

/// Look up which scrollable horizontal category row contains screen coordinate `y`.
pub fn row_at(s: &State, y: i32) -> Option<(usize, i32, Rect)> {
    for sec in layout(&s.apps, &s.row_scroll) {
        if y >= sec.band.y0 && y < sec.band.y1 {
            return Some((sec.category.index(), sec.max_scroll, sec.band));
        }
    }
    None
}

#[cfg(test)]
pub fn tile_rect(i: usize, apps: &[App]) -> Rect {
    tile_rect_scrolled(i, apps, &[0; CATEGORY_COUNT])
}

pub fn tile_rect_scrolled(i: usize, apps: &[App], row_scroll: &[i32; CATEGORY_COUNT]) -> Rect {
    for sec in layout(apps, row_scroll) {
        for (idx, r) in sec.items {
            if idx == i {
                return r;
            }
        }
    }
    Rect::new(PAD_X, FIRST_ROW_Y + SEC_HEADER_H, PAD_X + TILE_SZ, FIRST_ROW_Y + SEC_HEADER_H + TILE_SZ)
}

pub fn hit(s: &State, x: i32, y: i32) -> Option<usize> {
    if wifi_rect().contains(x, y) {
        return Some(WIFI);
    }
    if pill_rect().contains(x, y) {
        return Some(PILL);
    }
    if s.can_lock && lock_rect().contains(x, y) {
        return Some(LOCK);
    }
    if s.setup_shown() {
        if setup_rect().contains(x, y) {
            return Some(SETUP);
        }
    } else if s.agent.active() && mic_end_rect().contains(x, y) {
        return Some(MIC_END);
    }
    if !s.setup_shown() && (mic_open_rect().contains(x, y) || transcript_rect().contains(x, y)) {
        return Some(MIC_OPEN);
    }
    if !s.setup_shown() && mic_rect().contains(x, y) {
        return Some(MIC);
    }
    for sec in layout(&s.apps, &s.row_scroll) {
        if y < sec.band.y0 || y >= sec.band.y1 {
            continue;
        }
        for (idx, r) in sec.items {
            // Only tiles visible within the horizontal screen bounds can be tapped.
            let visible_x0 = (r.x0 - 8).max(0);
            let visible_x1 = (r.x1 + 8).min(W as i32);
            if visible_x1 <= visible_x0 {
                continue;
            }
            let tap = Rect::new(visible_x0, r.y0 - 4, visible_x1, r.y1 + 34);
            if tap.contains(x, y) {
                return Some(idx);
            }
        }
    }
    None
}

pub fn region(s: &State, i: usize) -> Rect {
    if i == WIFI {
        return wifi_rect().inset(-6);
    }
    if i == PILL {
        return pill_rect().inset(-6);
    }
    if i == LOCK {
        return lock_rect().inset(-6);
    }
    if i == MIC || i == MIC_END || i == MIC_OPEN || i == SETUP {
        return Rect::new(0, 1184, W as i32, H as i32);
    }
    let r = tile_rect_scrolled(i, &s.apps, &s.row_scroll);
    Rect::new((r.x0 - 14).max(0), (r.y0 - 10).max(0), (r.x1 + 14).min(W as i32), (r.y1 + 52).min(H as i32))
}

pub struct PhotoIcon {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Color>,
}

pub struct Art {
    photos: HashMap<String, PhotoIcon>,
}

fn decode_icon_jpeg(bytes: &[u8]) -> Option<PhotoIcon> {
    let mut dec = jpeg_decoder::Decoder::new(bytes);
    let raw = dec.decode().ok()?;
    let info = dec.info()?;
    let w = info.width as usize;
    let h = info.height as usize;
    if w == 0 || h == 0 {
        return None;
    }
    let mut px = Vec::with_capacity(w * h);
    match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            for c in raw.chunks_exact(3) {
                px.push(rgb(c[0], c[1], c[2]));
            }
        }
        jpeg_decoder::PixelFormat::L8 => {
            for &g in &raw {
                px.push(rgb(g, g, g));
            }
        }
        _ => return None,
    }
    Some(PhotoIcon { w, h, px })
}

impl Art {
    pub fn new() -> Self {
        Self { photos: HashMap::new() }
    }

    pub fn prepare(&mut self, _fonts: &Fonts, apps: &[App]) {
        for a in apps {
            if self.photos.contains_key(&a.name) {
                continue;
            }
            let path = format!("/apps/.icons/{}.jpg", a.name);
            if let Ok(bytes) = std::fs::read(&path) {
                if let Some(img) = decode_icon_jpeg(&bytes) {
                    self.photos.insert(a.name.clone(), img);
                }
            }
        }
    }

    pub fn photo(&self, name: &str) -> Option<&PhotoIcon> {
        self.photos.get(name)
    }
}

/// Blit a full-bleed Person-App portrait icon into a rounded squircle tile with SDF anti-aliasing.
fn draw_photo_tile(c: &mut Canvas, img: &PhotoIcon, r: Rect, radius: f32, pressed: bool) {
    let vis = r.intersect(c.clip());
    if vis.is_empty() || img.w == 0 || img.h == 0 {
        return;
    }
    let dw = r.width().max(1) as f32;
    let dh = r.height().max(1) as f32;
    let rad = radius.min(dw * 0.5).min(dh * 0.5);
    let ri = rad.ceil() as i32;
    let cw = c.w;

    for y in vis.y0..vis.y1 {
        let sy = (((y - r.y0) as f32 + 0.5) * img.h as f32 / dh) as usize;
        let srow = &img.px[sy.min(img.h - 1) * img.w..(sy.min(img.h - 1) + 1) * img.w];
        let in_cy = y < r.y0 + ri || y >= r.y1 - ri;
        let drow = y as usize * cw;
        for x in vis.x0..vis.x1 {
            let sx = (((x - r.x0) as f32 + 0.5) * img.w as f32 / dw) as usize;
            let mut col = srow[sx.min(img.w - 1)];
            if pressed {
                col = mix_w(col, INK, 34);
            }
            if !in_cy || (x >= r.x0 + ri && x < r.x1 - ri) {
                c.px[drow + x as usize] = col;
                continue;
            }
            let cx = if x < r.x0 + ri { r.x0 as f32 + rad } else { r.x1 as f32 - rad };
            let cy = if y < r.y0 + ri { r.y0 as f32 + rad } else { r.y1 as f32 - rad };
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - rad;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov >= 1.0 {
                c.px[drow + x as usize] = col;
            } else if cov > 0.0 {
                let idx = drow + x as usize;
                c.px[idx] = mix_w(c.px[idx], col, (cov * 256.0) as u32);
            }
        }
    }
    // Subtle live emerald presence dot in bottom-right corner of Person-App portrait tile
    let dx = r.x1 as f32 - 15.0;
    let dy = r.y1 as f32 - 15.0;
    c.circle(dx, dy, 8.5, CARD_WHITE);
    c.circle(dx, dy, 5.6, rgb(34, 197, 94));
}

fn draw_vector_icon(c: &mut Canvas, f: &Fonts, name: &str, title: &str, r: Rect) {
    let cx = (r.x0 + r.x1) as f32 * 0.5;
    let cy = (r.y0 + r.y1) as f32 * 0.5;
    match name {
        // Music — bold vermilion beamed eighth-note
        "locomo" | "music" => {
            c.circle(cx - 20.0, cy + 22.0, 13.5, VERMILION);
            c.circle(cx + 16.0, cy + 16.0, 13.5, VERMILION);
            c.line(cx - 8.5, cy + 20.0, cx - 8.5, cy - 26.0, 8.0, VERMILION);
            c.line(cx + 27.5, cy + 14.0, cx + 27.5, cy - 34.0, 8.0, VERMILION);
            // Slanted top beam
            c.line(cx - 11.0, cy - 25.0, cx + 30.0, cy - 33.0, 13.0, VERMILION);
        }
        // TV — bold amber TV lettermark
        "afterglow" => {
            f.bold(54.0).centered(c, "TV", r.x0, r.x1, cy as i32 + 19, AMBER);
        }
        // Kino — crisp bold vermilion play icon
        "kino" => {
            let x = cx as i32;
            let y = cy as i32;
            c.round_rect(Rect::new(x - 38, y - 27, x + 38, y + 27), 15.0, VERMILION);
            c.triangle(
                [
                    [cx - 9.0, cy - 14.0],
                    [cx - 9.0, cy + 14.0],
                    [cx + 15.0, cy],
                ],
                CARD_WHITE,
            );
        }
        // Hypernova — flat cobalt chevron + vermilion thrust triangle
        "hypernova" => {
            // Outer cobalt delta wing
            c.triangle([[cx, cy - 38.0], [cx - 32.0, cy + 26.0], [cx, cy + 10.0]], COBALT);
            c.triangle([[cx, cy - 38.0], [cx + 32.0, cy + 26.0], [cx, cy + 10.0]], COBALT);
            // Vermilion thrust diamond below notch
            c.triangle([[cx, cy + 16.0], [cx - 11.0, cy + 27.0], [cx, cy + 40.0]], VERMILION);
            c.triangle([[cx, cy + 16.0], [cx + 11.0, cy + 27.0], [cx, cy + 40.0]], VERMILION);
        }
        // Moon Lander — flat gold dome + dark chassis/legs + vermilion thrust dot
        "moonlander" => {
            // Gold dome cabin
            c.circle(cx, cy - 10.0, 24.0, AMBER);
            c.fill(Rect::new(cx as i32 - 26, cy as i32 - 4, cx as i32 + 26, cy as i32 + 16), CARD_WHITE);
            // Dark descent collar
            c.round_rect(Rect::new(cx as i32 - 26, cy as i32 - 4, cx as i32 + 26, cy as i32 + 9), 5.0, HERO_DARK);
            // Angled landing legs + footpads
            c.line(cx - 16.0, cy + 7.0, cx - 28.0, cy + 30.0, 6.0, HERO_DARK);
            c.line(cx + 16.0, cy + 7.0, cx + 28.0, cy + 30.0, 6.0, HERO_DARK);
            c.line(cx - 35.0, cy + 30.0, cx - 21.0, cy + 30.0, 5.5, HERO_DARK);
            c.line(cx + 21.0, cy + 30.0, cx + 35.0, cy + 30.0, 5.5, HERO_DARK);
            // Vermilion thrust dot
            c.circle(cx, cy + 24.0, 6.5, VERMILION);
        }
        // Orbit — cobalt planet + concentric orbital ring + vermilion comet
        "orbit" => {
            c.arc(cx, cy, 34.0, 4.5, 0.35, 2.0 * PI - 0.55, HERO_DARK);
            c.circle(cx, cy, 18.0, COBALT);
            c.circle(cx - 5.0, cy - 5.0, 6.0, mix(COBALT, CARD_WHITE, 0.45));
            // Orbiting comet dot on upper-right of ring
            c.circle(cx + 26.0, cy - 22.0, 8.0, VERMILION);
        }
        // Stack — 4 crisp Swiss architectural slabs rising in color
        "stack" => {
            let b = cy as i32;
            let x = cx as i32;
            c.round_rect(Rect::new(x - 36, b + 16, x + 36, b + 30), 4.0, HERO_DARK);
            c.round_rect(Rect::new(x - 30, b - 1, x + 30, b + 13), 4.0, COBALT);
            c.round_rect(Rect::new(x - 24, b - 18, x + 24, b - 4), 4.0, AMBER);
            c.round_rect(Rect::new(x - 14, b - 35, x + 22, b - 21), 4.0, VERMILION);
        }
        // Agent (Rose) — Swiss obsidian halo + cobalt 4-point spark
        "agent" => {
            c.circle(cx, cy, 34.0, HERO_DARK);
            // Crisp 4-point spark star in white + cobalt core
            c.triangle([[cx, cy - 22.0], [cx - 7.0, cy], [cx + 7.0, cy]], CARD_WHITE);
            c.triangle([[cx, cy + 22.0], [cx - 7.0, cy], [cx + 7.0, cy]], CARD_WHITE);
            c.triangle([[cx - 22.0, cy], [cx, cy - 7.0], [cx, cy + 7.0]], CARD_WHITE);
            c.triangle([[cx + 22.0, cy], [cx, cy - 7.0], [cx, cy + 7.0]], CARD_WHITE);
            c.circle(cx, cy, 6.5, COBALT);
        }
        // App Store — clean 3-bar geometric cobalt A
        "violet-repos" => {
            c.line(cx, cy - 32.0, cx - 28.0, cy + 30.0, 10.0, COBALT);
            c.line(cx, cy - 32.0, cx + 28.0, cy + 30.0, 10.0, COBALT);
            c.line(cx - 26.0, cy + 12.0, cx + 26.0, cy + 12.0, 9.5, COBALT);
        }
        // Camera — classic minimalist obsidian camera silhouette + white ring + cobalt lens
        "obskura" => {
            // Top viewfinder bump
            c.round_rect(Rect::new(cx as i32 - 18, cy as i32 - 30, cx as i32 + 18, cy as i32 - 14), 6.0, HERO_DARK);
            // Camera body
            c.round_rect(Rect::new(cx as i32 - 38, cy as i32 - 20, cx as i32 + 38, cy as i32 + 30), 12.0, HERO_DARK);
            // Crisp white lens ring + cobalt glass center
            c.circle(cx, cy + 5.0, 17.5, CARD_WHITE);
            c.circle(cx, cy + 5.0, 11.5, COBALT);
            // Tiny shutter dot
            c.circle(cx + 25.0, cy - 9.0, 3.2, CARD_WHITE);
        }
        // Chat — two offset conversation pills (emerald top-left + cobalt bottom-right)
        "buzz" => {
            c.round_rect(Rect::new(cx as i32 - 34, cy as i32 - 22, cx as i32 + 12, cy as i32 + 2), 12.0, GOOD);
            c.round_rect(Rect::new(cx as i32 - 12, cy as i32 + 2, cx as i32 + 34, cy as i32 + 26), 12.0, COBALT);
        }
        // Finger ID — Swiss concentric biometric ridge arcs + vermilion core
        "fingerid" => {
            c.arc(cx, cy + 4.0, 31.0, 4.4, PI * 0.92, PI * 2.08, HERO_DARK);
            c.arc(cx, cy + 4.0, 21.5, 4.4, PI * 0.85, PI * 2.15, COBALT);
            c.arc(cx, cy + 4.0, 12.0, 4.4, PI * 0.78, PI * 2.22, VERMILION);
            c.circle(cx, cy + 4.0, 4.5, VERMILION);
        }
        // Settings — two bold Swiss slider tracks (obsidian top + vermilion bottom)
        "settings" => {
            // Top track + obsidian knob right
            c.round_rect(Rect::new(cx as i32 - 34, cy as i32 - 19, cx as i32 + 34, cy as i32 - 11), 4.0, DIVIDER);
            c.round_rect(Rect::new(cx as i32 - 34, cy as i32 - 19, cx as i32 + 10, cy as i32 - 11), 4.0, HERO_DARK);
            c.circle(cx + 12.0, cy - 15.0, 11.5, HERO_DARK);
            // Bottom track + vermilion knob left
            c.round_rect(Rect::new(cx as i32 - 34, cy as i32 + 11, cx as i32 + 34, cy as i32 + 19), 4.0, DIVIDER);
            c.round_rect(Rect::new(cx as i32 - 12, cy as i32 + 11, cx as i32 + 34, cy as i32 + 19), 4.0, VERMILION);
            c.circle(cx - 12.0, cy + 15.0, 11.5, VERMILION);
        }
        // Podcasts — vermilion broadcast center + concentric cobalt/obsidian upper broadcast waves
        "podcasts" => {
            c.arc(cx, cy - 2.0, 32.0, 4.4, PI * 0.08, PI * 0.92, HERO_DARK);
            c.arc(cx, cy - 2.0, 21.0, 4.4, PI * 0.14, PI * 0.86, COBALT);
            c.circle(cx, cy - 2.0, 9.5, VERMILION);
            c.round_rect(Rect::new(cx as i32 - 6, cy as i32 + 11, cx as i32 + 6, cy as i32 + 32), 5.0, VERMILION);
        }
        // Books — crisp cobalt spine + twin alabaster pages + vermilion bookmark
        "books" => {
            let x = cx as i32;
            let y = cy as i32;
            c.round_rect(Rect::new(x - 32, y - 30, x + 32, y + 30), 8.0, COBALT);
            c.round_rect(Rect::new(x - 24, y - 24, x - 2, y + 22), 3.0, CARD_WHITE);
            c.round_rect(Rect::new(x + 2, y - 24, x + 24, y + 22), 3.0, CARD_WHITE);
            c.fill(Rect::new(x + 11, y - 24, x + 19, y - 2), VERMILION);
        }
        // Meld — twin overlapping ceramic & blown-glass spheres (amber + cobalt)
        "meld" => {
            c.circle(cx - 14.0, cy + 6.0, 23.0, AMBER);
            c.circle(cx + 14.0, cy - 6.0, 23.0, COBALT);
            c.circle(cx - 21.0, cy - 1.0, 6.0, mix(AMBER, CARD_WHITE, 0.55));
            c.circle(cx + 8.0, cy - 13.0, 6.0, mix(COBALT, CARD_WHITE, 0.50));
        }
        // Bastion — Swiss geometric citadel tower with 3 battlements + cobalt laser core
        "bastion" => {
            let x = cx as i32;
            let y = cy as i32;
            c.round_rect(Rect::new(x - 28, y - 14, x + 28, y + 32), 6.0, HERO_DARK);
            c.round_rect(Rect::new(x - 28, y - 30, x - 13, y - 10), 3.0, HERO_DARK);
            c.round_rect(Rect::new(x - 7, y - 30, x + 7, y - 10), 3.0, HERO_DARK);
            c.round_rect(Rect::new(x + 13, y - 30, x + 28, y - 10), 3.0, HERO_DARK);
            c.circle(cx, cy + 9.0, 10.0, COBALT);
            c.circle(cx, cy + 9.0, 4.5, CARD_WHITE);
        }
        // Skybreak — cobalt fighter delta + amber horizon arc
        "skybreak" => {
            c.arc(cx, cy + 4.0, 32.0, 5.0, PI * 0.12, PI * 0.88, AMBER);
            c.triangle([[cx, cy - 30.0], [cx - 28.0, cy + 22.0], [cx + 28.0, cy + 22.0]], COBALT);
            c.triangle([[cx, cy + 2.0], [cx - 12.0, cy + 24.0], [cx + 12.0, cy + 24.0]], CARD_WHITE);
        }
        // Violet City — 3-tower Swiss architectural skyline
        "violetcity" => {
            let x = cx as i32;
            let y = cy as i32;
            c.round_rect(Rect::new(x - 32, y - 8, x - 12, y + 30), 4.0, AMBER);
            c.round_rect(Rect::new(x - 10, y - 30, x + 12, y + 30), 4.0, COBALT);
            c.round_rect(Rect::new(x + 14, y - 16, x + 32, y + 30), 4.0, HERO_DARK);
        }
        // Fallback geometric Swiss monogram
        _ => {
            let letter = title.chars().next().unwrap_or('V').to_uppercase().to_string();
            c.circle(cx, cy, 30.0, OPEN_BG);
            f.bold(38.0).centered(c, &letter, r.x0, r.x1, cy as i32 + 14, COBALT);
        }
    }
}

fn draw_mic_glyph(c: &mut Canvas, cx: f32, cy: f32, ink: Color, slashed: bool) {
    // Crisp bold mic capsule scaled cleanly for the 78px tactile dial core
    c.round_rect(Rect::new(cx as i32 - 16, cy as i32 - 38, cx as i32 + 16, cy as i32 + 7), 16.0, ink);
    c.arc(cx, cy - 5.0, 30.0, 6.6, PI + 0.14, 2.0 * PI - 0.14, ink);
    c.line(cx, cy + 25.0, cx, cy + 41.0, 6.6, ink);
    c.line(cx - 20.0, cy + 41.0, cx + 20.0, cy + 41.0, 6.6, ink);
    if slashed {
        c.line(cx - 36.0, cy - 34.0, cx + 36.0, cy + 38.0, 7.5, CARD_WHITE);
    }
}

fn draw_agent_dock(c: &mut Canvas, f: &Fonts, s: &State) {
    let (cx, cy) = mic_center();
    let fcx = cx as f32;
    let fcy = cy as f32;
    let phase = s.agent.phase;
    let tick = s.anim_tick as f32;
    let lvl = (s.agent.level as f32 / 100.0).clamp(0.0, 1.0);

    // 1. Dedicated Agent status card directly above the mic button (always reserved — zero layout jump)
    let tr = transcript_rect();
    let border_col = if s.launch_error.is_some() {
        DANGER
    } else if s.agent.active() {
        match phase {
            AgentPhase::Listening => mix(CARD_BORDER, VOICE_BLUE, 0.45),
            AgentPhase::Speaking => mix(CARD_BORDER, VOICE_ORANGE, 0.45),
            AgentPhase::Muted => mix(CARD_BORDER, DANGER, 0.45),
            _ => CARD_BORDER,
        }
    } else {
        CARD_BORDER
    };
    c.round_rect_alpha(tr.offset(0, 3), 22.0, INK, 0.04);
    c.round_rect(tr, 22.0, border_col);
    c.round_rect(tr.inset(1), 21.0, CARD_WHITE);

    let (dot_col, eyebrow, line_col, shown) = if let Some(err) = &s.launch_error {
        (DANGER, "NOTICE", DANGER, err.as_str())
    } else {
        let dot = match phase {
            AgentPhase::Listening => VOICE_BLUE,
            AgentPhase::Speaking => VOICE_ORANGE,
            AgentPhase::Muted => DANGER,
            AgentPhase::Connecting => AMBER,
            AgentPhase::Idle => {
                if s.agent.paired || s.shield.linked {
                    GOOD
                } else {
                    DIM
                }
            }
        };
        let tag = match phase {
            AgentPhase::Connecting => "AGENT · CONNECTING",
            AgentPhase::Listening => "BRO · LISTENING",
            AgentPhase::Muted => "BRO · MUTED",
            AgentPhase::Speaking => "BRO · SPEAKING",
            AgentPhase::Idle => "AGENT",
        };
        let default_line = match phase {
            AgentPhase::Connecting => "Connecting to Bro...",
            AgentPhase::Listening => "Listening...",
            AgentPhase::Muted => "Microphone muted",
            AgentPhase::Speaking => "Bro is speaking...",
            AgentPhase::Idle => {
                if let Some(n) = &s.notice {
                    n.as_str()
                } else if s.agent.paired || s.shield.linked {
                    "Ready · Tap mic to talk"
                } else {
                    "Open Agent to connect"
                }
            }
        };
        let msg = if s.agent.line.is_empty() { default_line } else { s.agent.line.as_str() };
        (dot, tag, if s.agent.active() || !s.agent.line.is_empty() { INK } else { INK_BODY }, msg)
    };

    c.circle((tr.x0 + 24) as f32, (tr.y0 + 24) as f32, 4.8, dot_col);
    f.bold(14.5).draw(c, eyebrow, tr.x0 + 38, tr.y0 + 29, MUTED);

    // Crisp Open pill on right of the Agent status card
    let ob = mic_open_rect();
    let max_text_w = (ob.x0 - 14 - (tr.x0 + 20)).max(80);
    let face = f.regular(22.0);
    let fitted = fit_text(&face, shown, max_text_w);
    face.draw(c, &fitted, tr.x0 + 20, tr.y0 + 62, line_col);

    let ob_bg = if s.pressed == Some(MIC_OPEN) { DIVIDER } else { OPEN_BG };
    c.round_rect(ob, 16.0, ob_bg);
    f.bold(18.5).centered(c, "Open", ob.x0, ob.x1, ob.y0 + 29, INK);

    // 2. Live audio-reactive pulsing halo synced to the active top ear color
    if matches!(phase, AgentPhase::Listening | AgentPhase::Speaking) {
        let halo_col = if phase == AgentPhase::Speaking { VOICE_ORANGE } else { VOICE_BLUE };
        let pulse = (tick * 0.22).sin() * 0.5 + 0.5;
        let outer_r = 96.0 + pulse * 8.0 + lvl * 16.0;
        c.circle(fcx, fcy, outer_r, mix(BG_ALABASTER, halo_col, 0.14 + lvl * 0.10));
        c.circle(fcx, fcy, 92.0 + lvl * 9.0, mix(BG_ALABASTER, halo_col, 0.22));
    }

    // 3. Outer tactile white bezel + soft elevation shadow
    let pressed = s.pressed == Some(MIC);
    let dy = if pressed { 3.0 } else { 0.0 };
    c.circle(fcx, fcy + 7.0, 92.0, mix(BG_ALABASTER, INK, 0.07));
    c.circle(fcx, fcy + dy, 91.0, CARD_BORDER);
    c.circle(fcx, fcy + dy, 89.0, CARD_WHITE);

    // 4. Spinning warm orange arc when Connecting
    if phase == AgentPhase::Connecting {
        let start = (tick * 0.26) % (2.0 * PI);
        c.arc(fcx, fcy + dy, 83.0, 5.0, start, start + 1.85, VOICE_ORANGE);
    }

    // 5. Inner hardware dial core (Obsidian Idle, Cobalt-Cyan Listening, Warm Orange Speaking, Coral Muted)
    let core_col = match phase {
        AgentPhase::Idle | AgentPhase::Connecting => HERO_DARK,
        AgentPhase::Listening => VOICE_BLUE,
        AgentPhase::Speaking => VOICE_ORANGE,
        AgentPhase::Muted => DANGER,
    };
    let core_col = if pressed { mix(core_col, INK, 0.20) } else { core_col };
    c.circle(fcx, fcy + dy, 75.0, core_col);
    draw_mic_glyph(c, fcx, fcy + dy, CARD_WHITE, phase == AgentPhase::Muted);

    // 6. Circular tactile coral `×` End button to the right when active (mirrors top-left ear Stop)
    if s.agent.active() {
        let er = mic_end_rect();
        let ex = (er.x0 + er.x1) as f32 * 0.5;
        let ey = (er.y0 + er.y1) as f32 * 0.5;
        let ebg = if s.pressed == Some(MIC_END) { DANGER } else { mix(CARD_WHITE, DANGER, 0.12) };
        let ef = if s.pressed == Some(MIC_END) { CARD_WHITE } else { DANGER };
        c.circle(ex, ey + 3.0, 34.0, mix(BG_ALABASTER, INK, 0.05));
        c.circle(ex, ey, 34.0, CARD_BORDER);
        c.circle(ex, ey, 32.5, ebg);
        c.line(ex - 10.0, ey - 10.0, ex + 10.0, ey + 10.0, 3.8, ef);
        c.line(ex + 10.0, ey - 10.0, ex - 10.0, ey + 10.0, 3.8, ef);
    }

    // 7. Clean tracked status label beneath the big dial
    let label = match phase {
        AgentPhase::Idle => "TAP TO TALK",
        AgentPhase::Connecting => "CONNECTING...",
        AgentPhase::Listening => "LISTENING  ·  TAP TO MUTE",
        AgentPhase::Muted => "MUTED  ·  TAP TO UNMUTE",
        AgentPhase::Speaking => "BRO SPEAKING  ·  TAP TO INTERRUPT",
    };
    f.bold(18.0).centered(c, label, 36, W as i32 - 36, cy + 132, MUTED);
}

/// Wi-Fi fan (dot and three arcs), centred on (cx, cy).
fn wifi_glyph(c: &mut Canvas, cx: f32, cy: f32, scale: f32, ink: Color) {
    let (a0, a1) = (PI * 0.25, PI * 0.75);
    let w = 2.6 * scale;
    c.circle(cx, cy, 2.6 * scale, ink);
    c.arc(cx, cy, 7.4 * scale, w, a0, a1, ink);
    c.arc(cx, cy, 12.6 * scale, w, a0, a1, ink);
    c.arc(cx, cy, 17.8 * scale, w, a0, a1, ink);
}

/// The big setup card: what to do next and one button that does it.
fn draw_setup(c: &mut Canvas, f: &Fonts, s: &State) {
    let r = setup_rect();
    let pressed = s.pressed == Some(SETUP);
    c.round_rect_alpha(r.offset(0, 4), 32.0, INK, 0.06);
    swiss_card(c, r, 32.0);

    let connecting = s.wifi.animating();
    let (eyebrow, title, body, button) = match s.setup {
        Setup::Wifi if connecting => (
            "STEP 1 OF 2 · WI-FI",
            "Connecting to Wi-Fi…",
            "Tap to pick a different network.",
            "Wi-Fi settings  ›",
        ),
        Setup::Wifi => (
            "STEP 1 OF 2 · WI-FI",
            "Connect to Wi-Fi",
            "Your Agent and new apps need the internet.",
            "Connect Wi-Fi  ›",
        ),
        _ => (
            "STEP 2 OF 2 · AGENT",
            "Pair your Agent",
            "Scan a code with Violet Agent on your Mac.",
            "Pair Agent  ›",
        ),
    };

    // Icon: a cobalt disc with the Wi-Fi fan or the Agent's spark.
    let (icx, icy) = ((r.x0 + 76) as f32, (r.y0 + 92) as f32);
    c.circle(icx, icy, 46.0, COBALT);
    if s.setup == Setup::Wifi {
        wifi_glyph(c, icx, icy + 14.0, 1.6, CARD_WHITE);
    } else {
        c.triangle([[icx, icy - 24.0], [icx - 7.5, icy], [icx + 7.5, icy]], CARD_WHITE);
        c.triangle([[icx, icy + 24.0], [icx - 7.5, icy], [icx + 7.5, icy]], CARD_WHITE);
        c.triangle([[icx - 24.0, icy], [icx, icy - 7.5], [icx, icy + 7.5]], CARD_WHITE);
        c.triangle([[icx + 24.0, icy], [icx, icy - 7.5], [icx, icy + 7.5]], CARD_WHITE);
    }

    let tx = r.x0 + 144;
    let tw = r.x1 - 24 - tx;
    f.bold(15.5).draw(c, eyebrow, tx, r.y0 + 62, MUTED);
    let tface = f.bold(36.0);
    tface.draw(c, &fit_text(&tface, title, tw), tx, r.y0 + 108, INK);
    let (body, body_col) = match &s.launch_error {
        Some(err) => (err.as_str(), DANGER),
        None => (body, INK_BODY),
    };
    let bface = f.regular(21.0);
    bface.draw(c, &fit_text(&bface, body, tw), tx, r.y0 + 146, body_col);

    let b = setup_button_rect();
    let b = if pressed { b.offset(0, 2) } else { b };
    c.round_rect(b, 30.0, if pressed { mix(COBALT, INK, 0.25) } else { COBALT });
    f.bold(30.0).centered(c, button, b.x0, b.x1, center_baseline(&f.bold(30.0), b), CARD_WHITE);
}

pub fn draw(c: &mut Canvas, f: &Fonts, art: &Art, s: &State) {
    c.reset_clip();
    draw_inner(c, f, art, s);
}

pub fn draw_clipped(c: &mut Canvas, f: &Fonts, art: &Art, s: &State, clip: Rect) {
    c.set_clip(clip);
    draw_inner(c, f, art, s);
    c.reset_clip();
}

fn draw_battery_badge(c: &mut Canvas, f: &Fonts, s: &State) {
    if !(0..=100).contains(&s.battery) {
        return;
    }
    let br = battery_rect();
    c.round_rect(br, 18.0, CARD_BORDER);
    c.round_rect(br.inset(1), 17.0, CARD_WHITE);

    let fill_col = if s.charging {
        GOOD
    } else if s.battery <= 15 {
        DANGER
    } else {
        INK_BODY
    };

    // Battery body (22x12) + right terminal nub (2x6)
    let bx0 = br.x0 + 10;
    let by0 = br.y0 + 11;
    let body = Rect::new(bx0, by0, bx0 + 22, by0 + 12);
    c.round_rect(body, 3.0, fill_col);
    c.round_rect(body.inset(1), 2.0, CARD_WHITE);
    c.fill(Rect::new(body.x1, by0 + 3, body.x1 + 2, by0 + 9), fill_col);

    let inner_w = ((s.battery.clamp(0, 100) * 18) + 50) / 100;
    if inner_w > 0 {
        c.round_rect(Rect::new(bx0 + 2, by0 + 2, bx0 + 2 + inner_w.min(18), by0 + 10), 1.5, fill_col);
    }

    // Crisp percentage text (with tiny '+' prefix when charging if room permits, or emerald tint)
    let txt = format!("{}%", s.battery);
    let txt_col = if s.charging { GOOD } else if s.battery <= 15 { DANGER } else { INK_BODY };
    f.bold(18.0).centered(c, &txt, bx0 + 26, br.x1 - 4, br.y0 + 24, txt_col);
}

fn draw_wifi_badge(c: &mut Canvas, s: &State) {
    let wr = wifi_rect();
    let wbg = if s.pressed == Some(WIFI) { OPEN_BG } else { CARD_WHITE };
    c.round_rect(wr, 18.0, CARD_BORDER);
    c.round_rect(wr.inset(1), 17.0, wbg);

    let cx = (wr.x0 + wr.x1) as f32 * 0.5;
    let cy = (wr.y0 + wr.y1) as f32 * 0.5 + 7.5;
    let a0 = PI * 0.25;
    let a1 = PI * 0.75;

    match s.wifi {
        WifiStatus::Connected(bars) => {
            c.circle(cx, cy, 2.4, GOOD);
            c.arc(cx, cy, 7.2, 2.5, a0, a1, if bars >= 1 { GOOD } else { DIVIDER });
            c.arc(cx, cy, 12.2, 2.5, a0, a1, if bars >= 2 { GOOD } else { DIVIDER });
            c.arc(cx, cy, 17.2, 2.5, a0, a1, if bars >= 3 { GOOD } else { DIVIDER });
        }
        WifiStatus::Connecting | WifiStatus::Reconnecting => {
            let step = (s.anim_tick / 2) % 4;
            let c0 = if s.wifi == WifiStatus::Reconnecting { AMBER } else { COBALT };
            let c1 = if step >= 1 { c0 } else { DIVIDER };
            let c2 = if step >= 2 { c0 } else { DIVIDER };
            let c3 = if step >= 3 { c0 } else { DIVIDER };
            c.circle(cx, cy, 2.4, c0);
            c.arc(cx, cy, 7.2, 2.5, a0, a1, c1);
            c.arc(cx, cy, 12.2, 2.5, a0, a1, c2);
            c.arc(cx, cy, 17.2, 2.5, a0, a1, c3);
        }
        WifiStatus::Off => {
            c.circle(cx, cy, 2.3, DIM);
            c.arc(cx, cy, 7.2, 2.3, a0, a1, DIM);
            c.arc(cx, cy, 12.2, 2.3, a0, a1, DIM);
            c.arc(cx, cy, 17.2, 2.3, a0, a1, DIM);
            c.line(cx - 9.5, cy - 14.5, cx + 9.5, cy + 2.5, 2.5, MUTED);
        }
    }
}

fn draw_inner(c: &mut Canvas, f: &Fonts, art: &Art, s: &State) {
    c.fill(c.bounds(), BG_ALABASTER);

    // 1. Sub-band status bar directly beneath Display's 72px Pixel V10 voice glow band
    // Left side: live time & date once fetched.
    if let Some(t) = &s.now {
        let hm = format!("{:02}:{:02}", t.hour, t.minute);
        let d = t.date();
        let hm_w = f.bold(24.0).width(&hm);
        f.bold(24.0).draw(c, &hm, PAD_X, 102, INK);
        f.regular(22.0).draw(c, &d, PAD_X + hm_w + 10, 102, MUTED);
    }

    // Right side: Battery pill + Wi-Fi status badge + Shield hairline white pill
    draw_battery_badge(c, f, s);
    draw_wifi_badge(c, s);
    let pr = pill_rect();
    let pbg = if s.pressed == Some(PILL) { OPEN_BG } else { CARD_WHITE };
    c.round_rect(pr, 18.0, CARD_BORDER);
    c.round_rect(pr.inset(1), 17.0, pbg);
    let (dot_col, text) = if s.shield.warnings > 0 {
        (DANGER, format!("Shield · {} alert{}", s.shield.warnings, if s.shield.warnings == 1 { "" } else { "s" }))
    } else if s.shield.linked {
        (GOOD, "Shield · Linked".to_string())
    } else if s.shield.known && !s.shield.on {
        (DIM, "Shield · Off".to_string())
    } else {
        (DIM, "Shield · Waiting".to_string())
    };
    c.circle((pr.x0 + 18) as f32, (pr.y0 + pr.y1) as f32 * 0.5, 4.8, dot_col);
    f.regular(19.0).draw(c, &text, pr.x0 + 30, pr.y0 + 25, INK_BODY);

    // Optional Lock pill when passcode is set
    if s.can_lock {
        let lr = lock_rect();
        let lbg = if s.pressed == Some(LOCK) { DIVIDER } else { OPEN_BG };
        c.round_rect(lr, 16.0, lbg);
        f.bold(19.0).centered(c, "Lock", lr.x0, lr.x1, lr.y0 + 22, INK_BODY);
    }

    // 2. Five horizontally scrollable Swiss category shelves
    let prev_clip = c.clip();
    let sections = layout(&s.apps, &s.row_scroll);
    for sec in &sections {
        if sec.band.intersect(prev_clip).is_empty() {
            continue;
        }
        f.bold(16.5).draw(c, sec.label, PAD_X, sec.header_y + 15, MUTED);
        if sec.max_scroll > 0 {
            let hint = if sec.scroll <= 2 {
                format!("{} ›", sec.items.len())
            } else if sec.scroll >= sec.max_scroll - 2 {
                format!("‹ {}", sec.items.len())
            } else {
                format!("‹ {} ›", sec.items.len())
            };
            let hw = f.bold(15.5).width(&hint);
            f.bold(15.5).draw(c, &hint, W as i32 - PAD_X - hw, sec.header_y + 15, DIM);
        }
        c.fill(Rect::new(PAD_X, sec.header_y + 22, W as i32 - PAD_X, sec.header_y + 23), DIVIDER);

        let row_clip = Rect::new(0, sec.header_y + 23, W as i32, sec.band.y1);
        c.set_clip(prev_clip.intersect(row_clip));
        for &(idx, r) in &sec.items {
            if r.x1 < -16 || r.x0 > W as i32 + 16 {
                continue;
            }
            let a = &s.apps[idx];
            let pressed = s.pressed == Some(idx);
            let tr = if pressed { r.offset(0, 2) } else { r };

            // Soft elevation shadow + either full-bleed Person photo squircle or Swiss vector icon tile
            if !pressed {
                c.round_rect_alpha(r.offset(0, 4), 30.0, INK, 0.06);
            }
            if let Some(photo) = art.photo(&a.name) {
                c.round_rect(tr, 30.0, CARD_BORDER);
                draw_photo_tile(c, photo, tr.inset(1), 29.0, pressed);
            } else {
                c.round_rect(tr, 30.0, CARD_BORDER);
                c.round_rect(tr.inset(1), 29.0, if pressed { OPEN_BG } else { CARD_WHITE });
                draw_vector_icon(c, f, &a.name, &a.title, tr);
            }

            // Clean centered label
            let lbl = display_label(a);
            f.regular(20.5).centered(c, lbl, tr.x0 - 12, tr.x1 + 12, tr.y1 + 24, INK);

            // Crisp cobalt bar under active running app
            if s.running.contains(&a.path()) {
                let cx = (tr.x0 + tr.x1) / 2;
                c.round_rect(Rect::new(cx - 11, tr.y1 + 31, cx + 11, tr.y1 + 35), 2.0, COBALT);
            }
        }
        c.set_clip(prev_clip);
    }

    // 3. The setup button until Wi-Fi and the Agent are ready, then the Agent
    // status card + Pixel-style bottom Agent voice control.
    if s.setup_shown() {
        draw_setup(c, f, s);
    } else {
        draw_agent_dock(c, f, s);
    }

    // 4. Power sheet overlay
    if let Some(sheet) = &s.sheet {
        crate::sheet::draw_sheet(c, f, sheet);
    }
}
