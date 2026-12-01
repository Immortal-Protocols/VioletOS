//! Home screen: Swiss Editorial Light categorized grid + Pixel-style bottom Agent mic.
use std::collections::HashSet;
use std::f32::consts::PI;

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

pub fn swiss_card(c: &mut Canvas, r: Rect, radius: f32) {
    c.round_rect(r, radius, CARD_BORDER);
    c.round_rect(r.inset(1), (radius - 1.0).max(1.0), CARD_WHITE);
}

pub fn center_baseline(face: &violet::Face, r: Rect) -> i32 {
    r.y0 + r.height() / 2 + (face.size() * 0.35) as i32
}

// Special hit indices (above apps.len())
pub const PILL: usize = usize::MAX;
pub const LOCK: usize = usize::MAX - 1;
pub const MIC: usize = usize::MAX - 2;
pub const MIC_END: usize = usize::MAX - 3;
pub const MIC_OPEN: usize = usize::MAX - 4;
pub const WIFI: usize = usize::MAX - 5;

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
    Loading,
    Connected,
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
    pub listening: bool,
    pub agent: AgentUi,
    pub anim_tick: u32,
    pub sheet: Option<crate::sheet::Sheet>,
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
        "hypernova" => "Hypernova",
        "moonlander" => "Moon Lander",
        "orbit" => "Orbit",
        "stack" => "Stack",
        "violet-repos" => "App Store",
        "agent" => "Agent",
        "obskura" => "Camera",
        "buzz" => "Chat",
        "settings" => "Settings",
        "skybreak" => "Skybreak",
        "violetcity" => "Violet City",
        _ => &a.title,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Entertainment,
    Games,
    Apps,
}

fn category_of(name: &str) -> Category {
    match name {
        "locomo" | "music" | "afterglow" => Category::Entertainment,
        "hypernova" | "moonlander" | "orbit" | "stack" | "skybreak" | "violetcity" => Category::Games,
        _ => Category::Apps,
    }
}

fn rank_in_category(name: &str) -> usize {
    match name {
        "locomo" | "music" => 0,
        "afterglow" => 1,
        "hypernova" => 0,
        "moonlander" => 1,
        "orbit" => 2,
        "stack" => 3,
        "skybreak" => 4,
        "violetcity" => 5,
        "violet-repos" => 0,
        "agent" => 1,
        "obskura" => 2,
        "buzz" => 3,
        "settings" => 4,
        _ => 10,
    }
}

struct Section {
    label: &'static str,
    header_y: i32,
    items: Vec<(usize, Rect)>, // (index into state.apps, icon rect)
}

const PAD_X: i32 = 34;
const COLS: i32 = 4;
const TILE_SZ: i32 = 136;
const COL_GAP: i32 = 36; // 34 + 4*136 + 3*36 + 34 = 720!
const ROW_STEP: i32 = 196;
const SEC_HEADER_H: i32 = 44;
const SEC_GAP: i32 = 24;

pub fn wifi_rect() -> Rect {
    Rect::new(430, 16, 472, 56)
}

pub fn pill_rect() -> Rect {
    Rect::new(480, 16, W as i32 - 32, 56)
}

pub fn lock_rect() -> Rect {
    Rect::new(W as i32 - 28 - 104, 66, W as i32 - 28, 94)
}

pub fn mic_center() -> (i32, i32) {
    (W as i32 / 2, 1368)
}

pub fn mic_rect() -> Rect {
    let (cx, cy) = mic_center();
    Rect::new(cx - 108, cy - 108, cx + 108, cy + 108)
}

pub fn mic_end_rect() -> Rect {
    let (cx, cy) = mic_center();
    Rect::new(cx + 132, cy - 42, cx + 216, cy + 42)
}

pub fn transcript_rect() -> Rect {
    Rect::new(42, 1144, W as i32 - 42, 1224)
}

pub fn mic_open_rect() -> Rect {
    let tr = transcript_rect();
    Rect::new(tr.x1 - 114, tr.y0 + 16, tr.x1 - 16, tr.y1 - 16)
}

fn layout(apps: &[App]) -> Vec<Section> {
    let defs = [
        (Category::Entertainment, "LISTEN & WATCH"),
        (Category::Games, "PLAY"),
        (Category::Apps, "APPS"),
    ];
    let mut y = 112;
    let mut sections = Vec::new();
    for (cat, label) in defs {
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
        let header_y = y;
        y += SEC_HEADER_H;
        let mut items = Vec::with_capacity(idxs.len());
        for (slot, app_idx) in idxs.into_iter().enumerate() {
            let col = (slot as i32) % COLS;
            let row = (slot as i32) / COLS;
            let x0 = PAD_X + col * (TILE_SZ + COL_GAP);
            let y0 = y + row * ROW_STEP;
            items.push((app_idx, Rect::new(x0, y0, x0 + TILE_SZ, y0 + TILE_SZ)));
        }
        let rows = ((items.len() as i32) + COLS - 1) / COLS;
        y += rows * ROW_STEP + SEC_GAP;
        sections.push(Section { label, header_y, items });
    }
    sections
}

pub fn tile_rect(i: usize, apps: &[App]) -> Rect {
    for sec in layout(apps) {
        for (idx, r) in sec.items {
            if idx == i {
                return r;
            }
        }
    }
    Rect::new(PAD_X, 240, PAD_X + TILE_SZ, 240 + TILE_SZ)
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
    if mic_rect().contains(x, y) {
        return Some(MIC);
    }
    if s.agent.active() && mic_end_rect().contains(x, y) {
        return Some(MIC_END);
    }
    if s.agent.active() && mic_open_rect().contains(x, y) {
        return Some(MIC_OPEN);
    }
    for sec in layout(&s.apps) {
        for (idx, r) in sec.items {
            // Include the label area below the squircle for generous touch target
            let tap = Rect::new(r.x0 - 8, r.y0 - 4, r.x1 + 8, r.y1 + 42);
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
    if i == MIC || i == MIC_END || i == MIC_OPEN {
        return Rect::new(0, 1128, W as i32, H as i32);
    }
    let r = tile_rect(i, &s.apps);
    Rect::new((r.x0 - 14).max(0), (r.y0 - 10).max(0), (r.x1 + 14).min(W as i32), (r.y1 + 52).min(H as i32))
}

pub struct Art;
impl Art {
    pub fn new() -> Self {
        Self
    }
    pub fn prepare(&mut self, _fonts: &Fonts, _apps: &[App]) {}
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
        // Fallback geometric Swiss monogram
        _ => {
            let letter = title.chars().next().unwrap_or('V').to_uppercase().to_string();
            c.circle(cx, cy, 30.0, OPEN_BG);
            f.bold(38.0).centered(c, &letter, r.x0, r.x1, cy as i32 + 14, COBALT);
        }
    }
}

fn draw_mic_glyph(c: &mut Canvas, cx: f32, cy: f32, ink: Color, slashed: bool) {
    // 2x bold mic capsule
    c.round_rect(Rect::new(cx as i32 - 18, cy as i32 - 42, cx as i32 + 18, cy as i32 + 8), 18.0, ink);
    // U-cradle arc around bottom of capsule (Canvas::arc uses math Y-up angles, so PI..2*PI is bottom!)
    c.arc(cx, cy - 5.0, 33.0, 7.2, PI + 0.14, 2.0 * PI - 0.14, ink);
    // Stem + base bar
    c.line(cx, cy + 28.0, cx, cy + 45.0, 7.2, ink);
    c.line(cx - 22.0, cy + 45.0, cx + 22.0, cy + 45.0, 7.2, ink);
    if slashed {
        c.line(cx - 40.0, cy - 38.0, cx + 40.0, cy + 42.0, 8.0, CARD_WHITE);
    }
}

fn draw_agent_dock(c: &mut Canvas, f: &Fonts, s: &State) {
    let (cx, cy) = mic_center();
    let fcx = cx as f32;
    let fcy = cy as f32;
    let phase = s.agent.phase;
    let tick = s.anim_tick as f32;

    // 1. Subtle screen-edge glow when actively Listening or Speaking
    if matches!(phase, AgentPhase::Listening | AgentPhase::Speaking) {
        let glow = if phase == AgentPhase::Listening { GOOD } else { COBALT };
        c.round_rect_alpha(Rect::new(0, H as i32 - 18, W as i32, H as i32), 0.0, glow, 0.22);
        c.round_rect_alpha(Rect::new(0, H as i32 - 6, W as i32, H as i32), 0.0, glow, 0.45);
    }

    // 2. Compact white live transcript pill above the mic button when active
    if s.agent.active() {
        let tr = transcript_rect();
        c.round_rect(tr, 22.0, CARD_BORDER);
        c.round_rect(tr.inset(1), 21.0, CARD_WHITE);

        let dot_col = match phase {
            AgentPhase::Listening => GOOD,
            AgentPhase::Speaking => COBALT,
            AgentPhase::Muted => DANGER,
            AgentPhase::Connecting => AMBER,
            AgentPhase::Idle => DIM,
        };
        c.circle((tr.x0 + 26) as f32, (tr.y0 + tr.y1) as f32 * 0.5, 5.5, dot_col);

        let default_line = match phase {
            AgentPhase::Connecting => "Connecting to Violet Agent...",
            AgentPhase::Listening => "Listening...",
            AgentPhase::Muted => "Microphone muted",
            AgentPhase::Speaking => "Speaking...",
            AgentPhase::Idle => "",
        };
        let shown = if s.agent.line.is_empty() { default_line } else { &s.agent.line };
        let clipped: String = shown.chars().take(34).collect();
        f.regular(23.0).draw(c, &clipped, tr.x0 + 44, tr.y0 + 49, INK);

        // Open pill on right of transcript bar
        let ob = mic_open_rect();
        let ob_bg = if s.pressed == Some(MIC_OPEN) { DIVIDER } else { OPEN_BG };
        c.round_rect(ob, 16.0, ob_bg);
        f.bold(20.0).centered(c, "Open", ob.x0, ob.x1, ob.y0 + 31, INK);
    }

    // 3. Animated waveform bars flanking the mic when Listening / Speaking
    if matches!(phase, AgentPhase::Listening | AgentPhase::Speaking) {
        let bar_col = if phase == AgentPhase::Listening { GOOD } else { COBALT };
        let amp = (s.agent.level as f32 / 100.0).max(0.28);
        for side in [-1.0f32, 1.0f32] {
            for k in 0..4 {
                let bx = fcx + side * (126.0 + k as f32 * 18.0);
                let wave = (tick * 0.32 + k as f32 * 1.15 + if side > 0.0 { 0.7 } else { 0.0 }).sin() * 0.5 + 0.5;
                let half_h = (10.0 + wave * 34.0 * amp) as i32;
                c.round_rect(Rect::new(bx as i32 - 3, cy - half_h, bx as i32 + 3, cy + half_h), 3.0, bar_col);
            }
        }
    }

    // 4. Pulsing soft halo behind the main mic button when active
    if matches!(phase, AgentPhase::Listening | AgentPhase::Speaking) {
        let halo_col = if phase == AgentPhase::Listening { GOOD } else { COBALT };
        let pulse = (tick * 0.2).sin() * 0.5 + 0.5;
        c.circle(fcx, fcy, 108.0 + pulse * 16.0, mix(BG_ALABASTER, halo_col, 0.16));
    }

    // 5. Outer tactile white ring + soft elevation shadow
    let pressed = s.pressed == Some(MIC);
    let dy = if pressed { 3.0 } else { 0.0 };
    c.circle(fcx, fcy + 9.0, 104.0, mix(BG_ALABASTER, INK, 0.07));
    c.circle(fcx, fcy + dy, 102.0, CARD_BORDER);
    c.circle(fcx, fcy + dy, 100.0, CARD_WHITE);

    // 6. Spinning amber arc when Connecting
    if phase == AgentPhase::Connecting {
        let start = (tick * 0.25) % (2.0 * PI);
        c.arc(fcx, fcy + dy, 94.0, 5.5, start, start + 1.8, AMBER);
    }

    // 7. Inner hardware dial core (Obsidian Idle, Emerald Listening, Coral Muted, Cobalt Speaking)
    let core_col = match phase {
        AgentPhase::Idle | AgentPhase::Connecting => HERO_DARK,
        AgentPhase::Listening => GOOD,
        AgentPhase::Muted => DANGER,
        AgentPhase::Speaking => COBALT,
    };
    let core_col = if pressed { mix(core_col, INK, 0.22) } else { core_col };
    c.circle(fcx, fcy + dy, 84.0, core_col);
    draw_mic_glyph(c, fcx, fcy + dy, CARD_WHITE, phase == AgentPhase::Muted);

    // 8. Circular coral `×` End button to the right of mic when active
    if s.agent.active() {
        let er = mic_end_rect();
        let ex = (er.x0 + er.x1) as f32 * 0.5;
        let ey = (er.y0 + er.y1) as f32 * 0.5;
        let ebg = if s.pressed == Some(MIC_END) { DANGER } else { mix(CARD_WHITE, DANGER, 0.14) };
        let ef = if s.pressed == Some(MIC_END) { CARD_WHITE } else { DANGER };
        c.circle(ex, ey, 36.0, CARD_BORDER);
        c.circle(ex, ey, 34.5, ebg);
        c.line(ex - 11.0, ey - 11.0, ex + 11.0, ey + 11.0, 4.0, ef);
        c.line(ex + 11.0, ey - 11.0, ex - 11.0, ey + 11.0, 4.0, ef);
    }

    // 9. Clean tracked label beneath button
    let label = match phase {
        AgentPhase::Idle => "TAP TO TALK",
        AgentPhase::Connecting => "CONNECTING...",
        AgentPhase::Listening => "LISTENING  ·  TAP TO MUTE",
        AgentPhase::Muted => "MUTED  ·  TAP TO UNMUTE",
        AgentPhase::Speaking => "SPEAKING  ·  TAP TO INTERRUPT",
    };
    f.bold(19.0).centered(c, label, 40, W as i32 - 40, cy + 138, MUTED);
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

fn draw_wifi_badge(c: &mut Canvas, s: &State) {
    let wr = wifi_rect();
    let wbg = if s.pressed == Some(WIFI) { OPEN_BG } else { CARD_WHITE };
    c.round_rect(wr, 20.0, CARD_BORDER);
    c.round_rect(wr.inset(1), 19.0, wbg);

    let cx = (wr.x0 + wr.x1) as f32 * 0.5;
    let cy = (wr.y0 + wr.y1) as f32 * 0.5 + 7.5;
    let a0 = PI * 0.25;
    let a1 = PI * 0.75;

    match s.wifi {
        WifiStatus::Connected => {
            c.circle(cx, cy, 2.4, GOOD);
            c.arc(cx, cy, 7.2, 2.5, a0, a1, GOOD);
            c.arc(cx, cy, 12.2, 2.5, a0, a1, GOOD);
            c.arc(cx, cy, 17.2, 2.5, a0, a1, GOOD);
        }
        WifiStatus::Loading => {
            let step = (s.anim_tick / 2) % 4;
            let c0 = COBALT;
            let c1 = if step >= 1 { COBALT } else { DIVIDER };
            let c2 = if step >= 2 { COBALT } else { DIVIDER };
            let c3 = if step >= 3 { COBALT } else { DIVIDER };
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

fn draw_inner(c: &mut Canvas, f: &Fonts, _art: &Art, s: &State) {
    c.fill(c.bounds(), BG_ALABASTER);

    // 1. Top status header flanking the center teardrop camera (x ≈ 310..410, y = 0..72)
    // Left ear: blank until live time & date arrive, centered between corner and camera (cx = 172).
    if let Some(t) = &s.now {
        let left_cx = 172;
        let hm = format!("{:02}:{:02}", t.hour, t.minute);
        let d = t.date();
        let hm_w = f.bold(24.0).width(&hm);
        let d_w = f.regular(22.0).width(&d);
        let total = hm_w + 10 + d_w;
        let x0 = (left_cx - total / 2).max(48);
        f.bold(24.0).draw(c, &hm, x0, 44, INK);
        f.regular(22.0).draw(c, &d, x0 + hm_w + 10, 44, MUTED);
    }

    // Right of camera: Wi-Fi status badge + Shield hairline white pill
    draw_wifi_badge(c, s);
    let pr = pill_rect();
    let pbg = if s.pressed == Some(PILL) { OPEN_BG } else { CARD_WHITE };
    c.round_rect(pr, 20.0, CARD_BORDER);
    c.round_rect(pr.inset(1), 19.0, pbg);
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
    f.regular(19.0).draw(c, &text, pr.x0 + 30, pr.y0 + 27, INK_BODY);

    // Optional Lock pill when passcode is set
    if s.can_lock {
        let lr = lock_rect();
        let lbg = if s.pressed == Some(LOCK) { DIVIDER } else { OPEN_BG };
        c.round_rect(lr, 16.0, lbg);
        f.bold(19.0).centered(c, "Lock", lr.x0, lr.x1, lr.y0 + 22, INK_BODY);
    }

    // 2. Categorized 4-column Swiss grid
    let sections = layout(&s.apps);
    for sec in &sections {
        f.bold(18.0).draw(c, sec.label, PAD_X, sec.header_y + 18, MUTED);
        c.fill(Rect::new(PAD_X, sec.header_y + 28, W as i32 - PAD_X, sec.header_y + 29), DIVIDER);

        for &(idx, r) in &sec.items {
            let a = &s.apps[idx];
            let pressed = s.pressed == Some(idx);
            let tr = if pressed { r.offset(0, 2) } else { r };

            // Soft elevation shadow + 1px hairline white squircle
            if !pressed {
                c.round_rect_alpha(r.offset(0, 5), 32.0, INK, 0.05);
            }
            c.round_rect(tr, 32.0, CARD_BORDER);
            c.round_rect(tr.inset(1), 31.0, if pressed { OPEN_BG } else { CARD_WHITE });

            // Crisp vector icon inside the white squircle
            draw_vector_icon(c, f, &a.name, &a.title, tr);

            // Clean centered label
            let lbl = display_label(a);
            f.regular(22.0).centered(c, lbl, tr.x0 - 12, tr.x1 + 12, tr.y1 + 28, INK);

            // Crisp cobalt bar under active running app
            if s.running.contains(&a.path()) {
                let cx = (tr.x0 + tr.x1) / 2;
                c.round_rect(Rect::new(cx - 12, tr.y1 + 38, cx + 12, tr.y1 + 42), 2.0, COBALT);
            }
        }
    }

    // Optional error banner above Agent dock
    if let Some(err) = &s.launch_error {
        let er = Rect::new(42, 1152, W as i32 - 42, 1208);
        c.round_rect(er, 16.0, DANGER);
        c.round_rect(er.inset(1), 15.0, CARD_WHITE);
        f.regular(21.0).centered(c, err, er.x0 + 14, er.x1 - 14, er.y0 + 36, DANGER);
    }

    // 3. Pixel-style bottom Agent voice control
    draw_agent_dock(c, f, s);

    // 4. Power sheet overlay
    if let Some(sheet) = &s.sheet {
        crate::sheet::draw_sheet(c, f, sheet);
    }
}
