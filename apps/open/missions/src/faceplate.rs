//! Streamlined Faceplate Round 5 UI for VioletOS Missions:
//! - Clean single-feed home: compact Top 3 Leaderboard card with "See all" link at the top,
//!   followed by decluttered mission rows (title + one-line hook, no tab bar or badge clutter)
//! - Full Leaderboard pane (slide-in with left-edge swipe back + tap any builder for Profile)
//! - Clean Mission Detail screen (goal, criteria, hints, pinned orange Start Mission key)
//! - Step 2 "Add Instructions" Launch screen (native keyboard + optional notes + Send to Agent)
//! - Contributor Profile screen (5x5 dot-matrix avatar, stats, Passport stamps, recent shipped)
use crate::icons;
use crate::model::{self, Category, Contributor, Mission};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{
        self as fp,
        parts::{self, Tone, FULL, H, W},
        list::{Height, List},
        spring::Glide,
        swipe::{Moved, Swipe},
        tokens::{self, gesture, layout, size, space},
        Style, Typography,
    },
    keyboard::{self, Key, Keyboard},
    shop::ready::Ready,
    Canvas, Color, Fonts,
};

/// Which top-level view is currently interactive.
#[cfg(test)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ScreenKind {
    Feed,
    Board,
    Detail(u64),
    Launch(u64),
    Profile(String),
}

/// Shared application state drawn by `Face`.
#[derive(Clone, Debug, Default)]
pub struct AppState {
    pub missions: Vec<Mission>,
    pub started: BTreeSet<u64>,
    pub loading: bool,
    pub error: Option<String>,
    pub contributors: Vec<Contributor>,
    pub board_loading: bool,
    pub board_error: Option<String>,
    pub notice: Option<String>,
}

impl AppState {
    pub fn open_mission(&self, number: u64) -> Option<&Mission> {
        self.missions.iter().find(|m| m.number == number && !m.closed)
    }

    pub fn refresh_label(&self) -> &'static str {
        match (self.loading, self.error.is_some(), self.missions.is_empty()) {
            (true, _, _) => "Checking GitHub…",
            (_, true, true) => "Missions unavailable · Retry",
            (_, true, _) => "List may be outdated · Retry",
            _ => "Refresh missions",
        }
    }
}

/// Side-effect requested by user interaction.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Refresh,
    RefreshBoard,
    SendToAgent { number: u64, prompt: String },
}

// ---------------------------------------------------------------- layout constants

const TOP3_ROW_H: f32 = 52.0;
const SEE_ALL_W: f32 = 120.0;
const BOARD_ROW_H: f32 = 68.0;
const ROW_GAP: f32 = 6.0;
const SECTION_H: f32 = 24.0;
const MISSION_TITLE_LINES: usize = 2;
const LIST_FOOT: f32 = 28.0;
const DETAIL_DECK_H: f32 = size::CONTROL_LG;
const MAX_NOTES_BYTES: usize = 600;
const MAX_QUERY_BYTES: usize = 64;
const SPIN_TRACK: f32 = 0.2;
const SPIN_ARC: f32 = 0.25;

fn screen_profile() -> &'static tokens::Profile {
    &tokens::device::HANDSET
}

fn search_top(category: Option<Category>) -> f32 {
    parts::head_follows(category.is_some())
}

fn search_key_frame(category: Option<Category>) -> (f32, f32, f32) {
    let side = size::CONTROL_SM;
    let x = W - layout::MARGIN - side;
    let y = parts::title_top(category.is_some()) + (fp::t().readout_md.line - side) / 2.0;
    (x, y, side)
}

fn detail_deck_top() -> f32 {
    H - screen_profile().safe_bottom - DETAIL_DECK_H
}

fn detail_window() -> (f32, f32) {
    (parts::page_top(), detail_deck_top() - space::S8)
}

fn board_window() -> (f32, f32) {
    (parts::page_top(), H - screen_profile().safe_bottom - space::S8)
}

fn profile_window() -> (f32, f32) {
    (parts::page_top(), H - screen_profile().safe_bottom - space::S8)
}

#[derive(Clone, Copy, Debug)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl RectF {
    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

// ---------------------------------------------------------------- text & formatting helpers

pub fn format_points(points: u32) -> String {
    format!("{} pt", model::format_points(points))
}

fn mission_hook(m: &Mission) -> &str {
    if !m.summary.trim().is_empty() {
        m.summary.trim()
    } else if !m.goal.trim().is_empty() {
        m.goal.trim().lines().next().unwrap_or("").trim()
    } else {
        "Open mission on VioletOS"
    }
}

fn mission_goal_text(m: &Mission) -> &str {
    if !m.goal.trim().is_empty() {
        m.goal.trim()
    } else {
        mission_hook(m)
    }
}

fn mission_matches(m: &Mission, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let clean = needle.trim_start_matches('#');
    if !clean.is_empty() && m.number.to_string().contains(clean) {
        return true;
    }
    m.title.to_ascii_lowercase().contains(needle)
        || m.summary.to_ascii_lowercase().contains(needle)
        || m.goal.to_ascii_lowercase().contains(needle)
        || m.category.label().to_ascii_lowercase().contains(needle)
        || m.tier.label().to_ascii_lowercase().contains(needle)
}

/// Wrap text cleanly within `max_w`, breaking overly long tokens (e.g. file paths or URLs)
/// at `/`, `-`, `_`, or character boundaries so nothing ever clips horizontally.
pub fn wrap_safe(f: &Typography, style: Style, text: &str, max_w: f32) -> Vec<String> {
    let mut out = Vec::new();
    let max_w = max_w.max(24.0);
    for paragraph in text.split('\n') {
        let trimmed = paragraph.trim();
        if trimmed.is_empty() {
            if !out.is_empty() {
                out.push(String::new());
            }
            continue;
        }
        let mut line = String::new();
        for word in trimmed.split_whitespace() {
            let trial = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if f.width(style, &trial) <= max_w {
                line = trial;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if f.width(style, word) <= max_w {
                line = word.to_string();
            } else {
                let mut rest = word;
                while !rest.is_empty() && f.width(style, rest) > max_w {
                    let sep = rest
                        .char_indices()
                        .filter(|&(_, c)| matches!(c, '/' | '-' | '_' | '.'))
                        .map(|(i, c)| i + c.len_utf8())
                        .filter(|&end| end < rest.len() && f.width(style, &rest[..end]) <= max_w)
                        .last();
                    let split_at = sep.unwrap_or_else(|| {
                        let mut end = 0;
                        for (i, c) in rest.char_indices() {
                            let next = i + c.len_utf8();
                            if f.width(style, &rest[..next]) > max_w {
                                break;
                            }
                            end = next;
                        }
                        if end == 0 {
                            rest.chars().next().map_or(0, char::len_utf8)
                        } else {
                            end
                        }
                    });
                    if split_at == 0 || split_at >= rest.len() {
                        break;
                    }
                    out.push(rest[..split_at].to_string());
                    rest = &rest[split_at..];
                }
                line = rest.to_string();
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Wrap text into at most `max_lines` lines, ellipsizing the last line if truncated.
fn wrap_clamped(f: &Typography, style: Style, text: &str, max_w: f32, max_lines: usize) -> Vec<String> {
    let mut lines = wrap_safe(f, style, text, max_w);
    lines.retain(|l| !l.is_empty());
    if lines.is_empty() {
        return vec![String::new()];
    }
    if lines.len() > max_lines {
        let mut tail = lines[max_lines - 1].clone();
        tail.push('…');
        lines.truncate(max_lines);
        lines[max_lines - 1] = f.fit(style, &tail, max_w);
    }
    lines
}

/// Faceplate ring spinner (matching `store/src/main.rs`).
fn draw_spinner(cv: &mut Canvas, cx: f32, cy: f32, side: f32, turn: f32, ink: Color, under: Color) {
    let (r, w) = (side * 9.0 / 24.0 * fp::SCALE, size::STROKE_MARK * fp::SCALE);
    let (cx, cy) = (cx * fp::SCALE, cy * fp::SCALE);
    cv.ring(cx, cy, r, w, violet::mix(under, ink, SPIN_TRACK));
    let steps = 12;
    let point = |i: usize| {
        let a = (turn + SPIN_ARC * i as f32 / steps as f32) * std::f32::consts::TAU;
        (cx + r * a.cos(), cy + r * a.sin())
    };
    for i in 0..steps {
        let (a, b) = (point(i), point(i + 1));
        cv.line(a.0, a.1, b.0, b.1, w, ink);
    }
}

/// Vertical hairline divider used in the 3-column metadata strips.
fn v_hairline(cv: &mut Canvas, x: f32, y: f32, h: f32, tone: Color) {
    let alpha = ((tone >> 24) & 0xff) as f32 / 255.0;
    cv.round_rect_alpha(fp::bounds(x, y, size::STROKE_HAIR, h), 0.0, tone, alpha);
}

/// Draw a Faceplate pill badge with optional leading status dot.
#[allow(clippy::too_many_arguments)]
fn draw_pill(
    cv: &mut Canvas,
    f: &Typography,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill: Color,
    dot: Option<Color>,
    text: &str,
    style: Style,
    ink: Color,
) {
    cv.round_rect(fp::bounds(x, y, w, h), (h / 2.0) * fp::SCALE, fill);
    let text_y = y + (h - style.line) / 2.0;
    if let Some(dot_color) = dot {
        let r = 2.5;
        let tw = f.width(style, text);
        let total = 2.0 * r + 5.0 + tw;
        let start = x + (w - total) / 2.0;
        cv.circle(
            (start + r) * fp::SCALE,
            (y + h / 2.0) * fp::SCALE,
            r * fp::SCALE,
            dot_color,
        );
        f.label(cv, style, text, start + 2.0 * r + 5.0, text_y, ink);
    } else {
        f.label_mid(cv, style, text, x, x + w, text_y, ink);
    }
}

// ---------------------------------------------------------------- feed layout engine (O(1) indexed)

enum FeedBlock {
    BoardHeader { see_all: RectF },
    TopBoardCard { count: usize, rect: RectF },
    Section { title: String, category: Option<Category>, see_all: Option<RectF>, y: f32 },
    MissionRow { index: usize, number: u64, rect: RectF },
    LoadingCard { title: String, subtitle: String, rect: RectF },
    OfflineCard { title: String, message: String, card: RectF, retry: RectF },
    EmptyCard { title: String, subtitle: String, rect: RectF },
    Refresh(RectF),
}

struct FeedLayout {
    blocks: Vec<FeedBlock>,
    total_h: f32,
}

fn draw_github_avatar(cv: &mut Canvas, handle: &str, x: f32, y: f32, side: f32) -> bool {
    const SIDE: usize = 60;
    let avatar: &[u8; SIDE * SIDE * 4] = match handle.to_ascii_lowercase().as_str() {
        "nskpaun" => include_bytes!("../assets/nskpaun.rgba"),
        "wonderdawg" => include_bytes!("../assets/wonderdawg.rgba"),
        "leanderlorenzo" => include_bytes!("../assets/leanderlorenzo.rgba"),
        _ => return false,
    };
    let tile = fp::bounds(x, y, side, side);
    for py in 0..tile.height() {
        let row = py as usize * SIDE / tile.height() as usize;
        for px in 0..tile.width() {
            let col = px as usize * SIDE / tile.width() as usize;
            let offset = (row * SIDE + col) * 4;
            let [r, g, b, alpha] = [avatar[offset], avatar[offset + 1], avatar[offset + 2], avatar[offset + 3]];
            let rgb = 0xff00_0000 | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
            cv.blend8(tile.x0 + px, tile.y0 + py, rgb, alpha);
        }
    }
    true
}

fn mission_row_text_width(started: bool) -> f32 {
    let right_reserve = if started { 14.0 + 18.0 } else { 14.0 + 8.0 };
    (FULL - 2.0 * space::S12 - right_reserve).max(80.0)
}

fn mission_topic(m: &Mission) -> &str {
    match m.number {
        178 | 179 => "Utilities",
        180 => "Battery",
        181 => "Keyboard",
        182 => "File Access",
        183 => "App Permissions",
        188..=192 => "Creative",
        193..=195 => "Audio",
        196 | 197 => "Outdoors",
        198..=202 => "Interface",
        203 => "Diagnostics",
        204 | 205 => "Input Safety",
        206 | 207 => "Privacy",
        _ => m.category.label(),
    }
}

fn mission_row_height() -> f32 {
    let t = fp::t();
    space::S12 + MISSION_TITLE_LINES as f32 * t.heading.line + space::S4
        + t.caption.line + space::S4 + space::S12 - 5.0 / fp::SCALE
}

fn build_feed_layout(query: &str, category: Option<Category>, state: &AppState) -> FeedLayout {
    let row_height = mission_row_height();
    let mut blocks = Vec::new();
    let x = layout::MARGIN;
    let mut y = 0.0f32;
    let needle = query.trim().to_ascii_lowercase();
    let searching = !needle.is_empty();

    // A failed refresh should be visible even when a saved list is available.
    if state.error.is_some() && !state.missions.is_empty() {
        blocks.push(FeedBlock::Refresh(RectF { x, y, w: FULL, h: 48.0 }));
        y += 48.0 + layout::STACK_MD;
    }

    // Compact Top 3 Leaderboard at the top of the home feed (hidden while searching)
    if !searching && category.is_none() && !state.contributors.is_empty() {
        let see_all = RectF {
            x: x + FULL - SEE_ALL_W,
            y,
            w: SEE_ALL_W,
            h: SECTION_H + space::S12,
        };
        blocks.push(FeedBlock::BoardHeader { see_all });
        y += see_all.h;

        let count = state.contributors.len().min(3);
        let card_h = count as f32 * TOP3_ROW_H;
        blocks.push(FeedBlock::TopBoardCard {
            count,
            rect: RectF { x, y, w: FULL, h: card_h },
        });
        y += card_h + layout::STACK_MD;
    }

    // Missions: Loading / Offline / Empty
    if state.missions.is_empty() {
        if state.loading {
            blocks.push(FeedBlock::LoadingCard {
                title: "Loading missions…".into(),
                subtitle: "Connecting to GitHub".into(),
                rect: RectF { x, y: y + 8.0, w: FULL, h: 180.0 },
            });
            y += 196.0;
        } else if let Some(err) = &state.error {
            let card = RectF { x, y: y + 8.0, w: FULL, h: 244.0 };
            let retry = RectF {
                x: x + layout::PAD_LG,
                y: card.y + card.h - layout::PAD_LG - 48.0,
                w: FULL - 2.0 * layout::PAD_LG,
                h: 48.0,
            };
            blocks.push(FeedBlock::OfflineCard {
                title: "Missions unavailable".into(),
                message: err.clone(),
                card,
                retry,
            });
            y = card.y + card.h + 16.0;
        } else {
            blocks.push(FeedBlock::EmptyCard {
                title: "No missions yet".into(),
                subtitle: "Check back soon for new VioletOS quests.".into(),
                rect: RectF { x, y: y + 8.0, w: FULL, h: 172.0 },
            });
            y += 188.0;
            blocks.push(FeedBlock::Refresh(RectF { x, y, w: FULL, h: 48.0 }));
            y += 48.0;
        }
        return FeedLayout { blocks, total_h: y + LIST_FOOT };
    }

    // Search results across all open missions
    if searching || category.is_some() {
        let matched: Vec<usize> = state
            .missions
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.closed && category.is_none_or(|cat| m.category == cat) && mission_matches(m, &needle))
            .map(|(i, _)| i)
            .collect();

        if matched.is_empty() {
            blocks.push(FeedBlock::EmptyCard {
                title: "No matches".into(),
                subtitle: "Try another keyword or category.".into(),
                rect: RectF { x, y: y + 8.0, w: FULL, h: 172.0 },
            });
            return FeedLayout { blocks, total_h: y + 188.0 + LIST_FOOT };
        }

        blocks.push(FeedBlock::Section {
            title: if searching { format!("RESULTS · {}", matched.len()) } else { format!("{} MISSIONS", matched.len()) },
            category: None,
            see_all: None,
            y,
        });
        y += SECTION_H;
        for idx in matched {
            let m = &state.missions[idx];
            blocks.push(FeedBlock::MissionRow {
                index: idx,
                number: m.number,
                rect: RectF { x, y, w: FULL, h: row_height },
            });
            y += row_height + ROW_GAP;
        }
        return FeedLayout { blocks, total_h: y + LIST_FOOT };
    }

    // Clean grouped open missions (Apps, OS, Security) — zero featured banner or badge clutter
    let mut any_open = false;
    for cat in [Category::App, Category::Os, Category::Security] {
        let items: Vec<usize> = state
            .missions
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.closed && m.category == cat)
            .map(|(i, _)| i)
            .collect();
        if items.is_empty() {
            continue;
        }
        any_open = true;
        blocks.push(FeedBlock::Section {
            title: cat.label().to_uppercase(),
            category: Some(cat),
            see_all: (items.len() > 2).then_some(RectF {
                x: x + FULL - SEE_ALL_W, y, w: SEE_ALL_W, h: SECTION_H,
            }),
            y,
        });
        y += SECTION_H;
        for idx in items.into_iter().take(2) {
            let m = &state.missions[idx];
            blocks.push(FeedBlock::MissionRow {
                index: idx,
                number: m.number,
                rect: RectF { x, y, w: FULL, h: row_height },
            });
            y += row_height + ROW_GAP;
        }
        y += space::S12;
    }

    if !any_open {
        blocks.push(FeedBlock::EmptyCard {
            title: "All missions completed".into(),
            subtitle: "Refresh to check for open missions.".into(),
            rect: RectF { x, y: y + 8.0, w: FULL, h: 172.0 },
        });
        y += 188.0;
    }

    if state.error.is_none() {
        blocks.push(FeedBlock::Refresh(RectF { x, y, w: FULL, h: 48.0 }));
        y += 48.0;
    }

    FeedLayout {
        blocks,
        total_h: y + LIST_FOOT,
    }
}

/// What stands in the leaderboard, one under the other. People go by their place in it: as they pass each other the list lies still.
#[derive(Clone, Copy, PartialEq, Debug)]
enum BoardRow {
    Person(usize),
    You,
    Loading,
    Offline,
    Empty,
    FootNote,
}

/// Room over the "you?" row and over the note under it, more than between two rows.
const YOU_TOP: f32 = 6.0;
const NOTE_TOP: f32 = 4.0;
/// Room over a card that stands there instead of people.
const CARD_TOP: f32 = 12.0;
const OFFLINE_CARD_H: f32 = 244.0;

/// All that says which rows there are, and how high.
#[derive(Clone, Copy, PartialEq, Debug)]
struct BoardShape {
    people: usize,
    loading: bool,
    offline: bool,
}

impl BoardShape {
    fn of(state: &AppState) -> Self {
        Self { people: state.contributors.len(), loading: state.board_loading, offline: state.board_error.is_some() }
    }

    /// (A card's row is as high as the room it is given, with what is under it.)
    fn rows(self) -> impl Iterator<Item = (BoardRow, Height)> {
        let card = match self {
            Self { people: 1.., .. } => None,
            Self { loading: true, .. } => Some((BoardRow::Loading, 200.0)),
            Self { offline: true, .. } => Some((BoardRow::Offline, CARD_TOP + OFFLINE_CARD_H + 16.0)),
            _ => Some((BoardRow::Empty, 192.0)),
        };
        let some = self.people > 0;
        (0..self.people)
            .map(|i| (BoardRow::Person(i), BOARD_ROW_H))
            .chain(some.then_some((BoardRow::You, YOU_TOP + 72.0)))
            .chain((some && self.offline).then_some((BoardRow::FootNote, NOTE_TOP + 20.0)))
            .chain(card)
            .map(|(row, h)| (row, Height::Exact(h)))
    }
}

/// The key on the card that says there is no network, in that card's row.
fn board_retry() -> RectF {
    RectF { x: layout::MARGIN + layout::PAD_LG, y: CARD_TOP + OFFLINE_CARD_H - layout::PAD_LG - 48.0, w: FULL - 2.0 * layout::PAD_LG, h: 48.0 }
}

// ---------------------------------------------------------------- sliding panes

/// A pane goes off the glass, over its edge at a pace, or to its place, at `speed` (points a second to the right), as of `since`.
fn send(at: &mut Glide, leaves: bool, speed: f32, since: Instant) {
    if leaves {
        at.leave(W, speed, since)
    } else {
        at.release(0.0, true, speed, since)
    }
}

/// The feed and the panes over it: what is on the glass is one of them, or one on its way over another.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Layer {
    Feed,
    Board,
    Detail,
    Profile,
    Launch,
}

/// While a pane is on its way it and what is under it are pictures, drawn again only when they show something else (`Face::looks`); what is under a pane is drawn
/// ahead while nothing moves, so that a finger that draws the pane back does not wait for it.
struct Pictures {
    pane: Canvas,
    print: Option<u64>,
    under: Canvas,
    ready: Ready<u64>,
    /// Two of what is under it are on their way themselves (another pane was opened, or closed, before they were there).
    low: Option<Box<[Canvas; 2]>>,
}

impl Pictures {
    fn new() -> Box<Self> {
        let new = || Canvas::new(violet::W, violet::H);
        Box::new(Self { pane: new(), print: None, under: new(), ready: Ready::default(), low: None })
    }
}

struct BoardPane {
    at: Glide,
    leaving: bool,
    list: List<BoardRow>,
    shape: Option<BoardShape>,
}

impl BoardPane {
    fn open(from: f32) -> Self {
        let mut at = Glide::at(from);
        if from > 0.0 {
            at.to(0.0, true, 0.0, Instant::now());
        }
        Self {
            at,
            leaving: false,
            list: List::new(ROW_GAP).pad(0.0, LIST_FOOT + layout::STACK_LG),
            shape: None,
        }
    }

    /// The list has the rows there are now.
    fn sync(&mut self, state: &AppState) {
        let shape = Some(BoardShape::of(state));
        if self.shape != shape {
            self.shape = shape;
            let (top, foot) = board_window();
            self.list.window(layout::MARGIN, top, FULL, foot - top);
            self.list.rows(shape.into_iter().flat_map(BoardShape::rows));
        }
    }

    /// It goes off the glass, by a key.
    fn goes(&mut self) {
        self.leaving = true;
        send(&mut self.at, true, 0.0, violet::frame::time());
    }
}

struct DetailPane {
    number: u64,
    at: Glide,
    leaving: bool,
    scroll: f32,
    scroller: fp::scroll::Scroller,
    content_h: f32,
}

impl DetailPane {
    fn open(number: u64, from: f32) -> Self {
        let mut at = Glide::at(from);
        if from > 0.0 {
            at.to(0.0, true, 0.0, Instant::now());
        }
        Self {
            number,
            at,
            leaving: false,
            scroll: 0.0,
            scroller: fp::scroll::Scroller::new(1.0, 0.0),
            content_h: 0.0,
        }
    }

    /// It goes off the glass, by a key.
    fn goes(&mut self) {
        self.leaving = true;
        send(&mut self.at, true, 0.0, violet::frame::time());
    }
}

struct LaunchPane {
    number: u64,
    at: Glide,
    leaving: bool,
    notes: String,
    typing: bool,
}

impl LaunchPane {
    fn open(number: u64, from: f32, notes: String, typing: bool) -> Self {
        let mut at = Glide::at(from);
        if from > 0.0 {
            at.to(0.0, true, 0.0, Instant::now());
        }
        Self {
            number,
            at,
            leaving: false,
            notes,
            typing,
        }
    }

    /// It goes off the glass, by a key.
    fn goes(&mut self) {
        self.leaving = true;
        send(&mut self.at, true, 0.0, violet::frame::time());
    }
}

struct ProfilePane {
    handle: String,
    at: Glide,
    leaving: bool,
    scroll: f32,
    scroller: fp::scroll::Scroller,
    content_h: f32,
}

impl ProfilePane {
    fn open(handle: String, from: f32) -> Self {
        let mut at = Glide::at(from);
        if from > 0.0 {
            at.to(0.0, true, 0.0, Instant::now());
        }
        Self {
            handle,
            at,
            leaving: false,
            scroll: 0.0,
            scroller: fp::scroll::Scroller::new(1.0, 0.0),
            content_h: 0.0,
        }
    }

    /// It goes off the glass, by a key.
    fn goes(&mut self) {
        self.leaving = true;
        send(&mut self.at, true, 0.0, violet::frame::time());
    }
}

// ---------------------------------------------------------------- touch targets

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Target {
    Nothing,
    SearchToggle,
    SearchField,
    SearchClear,
    SeeAllBoard,
    SeeAllCategory(Category),
    CategoryBack,
    List,
    MissionRow(u64),
    BoardRow(String),
    YouSlot,
    Retry,
    BoardBack,
    BoardBody,
    BoardRetry,
    DetailBack,
    DetailStart,
    DetailBody,
    LaunchBack,
    LaunchCard,
    LaunchField,
    LaunchClear,
    LaunchSend,
    ProfileBack,
    ProfileBody,
}

fn target_feel(t: &Target) -> Option<&'static str> {
    match t {
        Target::SearchToggle
        | Target::SearchClear
        | Target::SeeAllBoard
        | Target::SeeAllCategory(_)
        | Target::CategoryBack
        | Target::Retry
        | Target::BoardRetry
        | Target::BoardBack
        | Target::DetailBack
        | Target::DetailStart
        | Target::LaunchBack
        | Target::LaunchClear
        | Target::LaunchSend
        | Target::ProfileBack => Some("press"),
        _ => None,
    }
}

struct Down {
    target: Target,
    x: f32,
    y: f32,
    dragged: bool,
}


// ---------------------------------------------------------------- Faceplate UI controller

pub struct Face {
    category: Option<Category>,
    overview_scroll: f32,
    search_open: bool,
    search_typing: bool,
    query: String,
    scroll: f32,
    scroller: fp::scroll::Scroller,
    feed_content_h: f32,
    board: Option<BoardPane>,
    detail: Option<DetailPane>,
    launch: Option<LaunchPane>,
    profile: Option<ProfilePane>,
    keyboard: Keyboard,
    kb_on: bool,
    on_keys: bool,
    down: Option<Down>,
    /// The pane that a finger has by its left edge (violet::faceplate::swipe: every picture says where it is).
    back: Swipe,
    pressed: Option<Target>,
    presses: parts::Presses,
    spin_epoch: Instant,
    /// (none before a pane was open)
    pictures: Option<Box<Pictures>>,
}

impl Default for Face {
    fn default() -> Self {
        Self::new()
    }
}

impl Face {
    pub fn new() -> Self {
        Self {
            category: None,
            overview_scroll: 0.0,
            search_open: false,
            search_typing: false,
            query: String::new(),
            scroll: 0.0,
            scroller: fp::scroll::Scroller::new(1.0, 0.0),
            feed_content_h: 0.0,
            board: None,
            detail: None,
            launch: None,
            profile: None,
            keyboard: Keyboard::with_action("done").travels(violet::keyboard::FOOT_WAY),
            kb_on: false,
            on_keys: false,
            down: None,
            back: Swipe::default(),
            pressed: None,
            presses: parts::Presses::default(),
            spin_epoch: Instant::now(),
            pictures: None,
        }
    }

    #[cfg(test)]
    pub fn query(&self) -> &str {
        &self.query
    }

    #[cfg(test)]
    pub fn search_open(&self) -> bool {
        self.search_open
    }

    #[cfg(test)]
    pub fn screen(&self) -> ScreenKind {
        if let Some(l) = self.launch.as_ref().filter(|p| !p.leaving) {
            return ScreenKind::Launch(l.number);
        }
        if let Some(p) = self.profile.as_ref().filter(|p| !p.leaving) {
            return ScreenKind::Profile(p.handle.clone());
        }
        if let Some(d) = self.detail.as_ref().filter(|p| !p.leaving) {
            return ScreenKind::Detail(d.number);
        }
        if self.board.as_ref().is_some_and(|p| !p.leaving) {
            return ScreenKind::Board;
        }
        ScreenKind::Feed
    }

    #[cfg(test)]
    pub fn notes(&self) -> &str {
        self.launch.as_ref().map_or("", |l| l.notes.as_str())
    }

    /// True whenever the native Faceplate keyboard should be visible (either Launch notes or Feed search).
    pub fn typing(&self) -> bool {
        if let Some(l) = self.launch.as_ref().filter(|p| !p.leaving) {
            return l.typing;
        }
        if self.detail.as_ref().is_some_and(|p| !p.leaving)
            || self.profile.as_ref().is_some_and(|p| !p.leaving)
            || self.board.as_ref().is_some_and(|p| !p.leaving)
        {
            return false;
        }
        self.search_open && self.search_typing
    }

    /// Open Full Leaderboard pane immediately at rest (ideal for host scenes and tests).
    #[cfg(any(test, target_os = "macos"))]
    pub fn open_board_immediate(&mut self) {
        self.search_typing = false;
        self.detail = None;
        self.launch = None;
        self.profile = None;
        self.board = Some(BoardPane::open(0.0));
    }

    /// Open Search immediately with an optional query (ideal for host scenes and tests).
    #[cfg(any(test, target_os = "macos"))]
    pub fn open_search_immediate(&mut self, query: &str, keyboard_up: bool) {
        self.board = None;
        self.detail = None;
        self.launch = None;
        self.profile = None;
        self.search_open = true;
        self.search_typing = keyboard_up;
        self.query = query.into();
        self.scroll = 0.0;
        if keyboard_up {
            self.keyboard.stand();
            self.kb_on = true;
        } else {
            self.keyboard.hide();
            self.kb_on = false;
        }
    }

    /// Open Mission Detail immediately at rest (ideal for host scenes and tests).
    #[cfg(any(test, target_os = "macos"))]
    pub fn open_detail_immediate(&mut self, number: u64) {
        self.launch = None;
        self.profile = None;
        self.board = None;
        self.search_typing = false;
        self.detail = Some(DetailPane::open(number, 0.0));
    }

    /// Open Step 2 Launch screen immediately at rest with optional notes & keyboard state.
    #[cfg(any(test, target_os = "macos"))]
    pub fn open_launch_immediate(&mut self, number: u64, notes: &str, keyboard_up: bool) {
        self.profile = None;
        self.board = None;
        self.search_typing = false;
        self.detail = Some(DetailPane::open(number, 0.0));
        self.launch = Some(LaunchPane::open(number, 0.0, notes.into(), keyboard_up));
        if keyboard_up {
            self.keyboard.stand();
            self.kb_on = true;
        } else {
            self.keyboard.hide();
            self.kb_on = false;
        }
    }

    /// Open Contributor Profile immediately at rest (ideal for host scenes and tests).
    #[cfg(any(test, target_os = "macos"))]
    pub fn open_profile_immediate(&mut self, handle: &str) {
        self.search_typing = false;
        self.detail = None;
        self.launch = None;
        self.profile = Some(ProfilePane::open(handle.into(), 0.0));
    }

    /// A refresh can retire a mission while its page or launch form is open.
    pub fn sync(&mut self, state: &AppState) {
        if self.detail.as_ref().is_some_and(|d| state.open_mission(d.number).is_none())
            || self.launch.as_ref().is_some_and(|l| state.open_mission(l.number).is_none())
        {
            self.leave();
            self.detail = None;
            self.launch = None;
        }
    }

    pub fn leave(&mut self) {
        // (a pane that a finger had is in its place)
        if self.back.has() {
            if let Some((at, _)) = self.front() {
                at.set(0.0);
            }
        }
        self.back.none();
        self.down = None;
        self.pressed = None;
        self.presses.clear();
        self.on_keys = false;
        self.keyboard.cancel_emoji_touch();
    }

    /// The missions, the leaderboard or the look are others: no picture counts any more.
    pub fn forget(&mut self) {
        self.keys_changed();
        if let Some(p) = &mut self.pictures {
            p.ready.gone();
        }
    }
    /// The keyboard on the pane on top is another: its picture is drawn again.
    fn keys_changed(&mut self) {
        if let Some(p) = &mut self.pictures {
            p.print = None;
        }
    }

    /// The pane in front, which a finger may draw back from anywhere on it: where it stands, and whether it goes for good.
    fn front(&mut self) -> Option<(&mut Glide, &mut bool)> {
        if let Some(p) = self.launch.as_mut().filter(|p| !p.leaving) {
            return Some((&mut p.at, &mut p.leaving));
        }
        if let Some(p) = self.profile.as_mut().filter(|p| !p.leaving) {
            return Some((&mut p.at, &mut p.leaving));
        }
        if let Some(p) = self.detail.as_mut().filter(|p| !p.leaving) {
            return Some((&mut p.at, &mut p.leaving));
        }
        self.board.as_mut().filter(|p| !p.leaving).map(|p| (&mut p.at, &mut p.leaving))
    }

    fn spin_turn(&self) -> f32 {
        (self.spin_epoch.elapsed().as_secs_f32() / 0.85).fract()
    }

    fn travel(&self, key: &Target) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        self.presses.travel(h.finish(), self.pressed.as_ref() == Some(key))
    }

    fn kb_up(&self) -> f32 {
        if self.typing() || self.keyboard.moving() {
            self.keyboard.up()
        } else {
            0.0
        }
    }

    fn list_window(&self) -> (f32, f32) {
        let top = if self.search_open {
            search_top(self.category) + size::CONTROL_MD + space::S12
        } else {
            parts::head_follows(self.category.is_some())
        };
        let up = if self.search_open && (self.search_typing || self.keyboard.moving()) {
            self.keyboard.up()
        } else {
            0.0
        };
        let foot = if up > 0.0 {
            H - keyboard::HEIGHT * up - space::S8
        } else {
            H - screen_profile().safe_bottom - space::S8
        };
        (top, foot)
    }

    /// Pinned orange "Send to Agent" key frame on the Launch screen: rides smoothly on top
    /// of the native keyboard (matching `store/src/main.rs` `add_key`).
    fn launch_send_frame(&self) -> (f32, f32) {
        let up = self.kb_up();
        let h = keyboard::key_height(DETAIL_DECK_H, up);
        let y = H - keyboard::HEIGHT * up - keyboard::foot(up) - h;
        (y, h)
    }

    /// Multi-line instructions text field frame on the Launch screen.
    fn launch_field_rect(&self) -> RectF {
        let (send_y, _) = self.launch_send_frame();
        let top = 192.0;
        let h = (send_y - space::S12 - top).clamp(124.0, 260.0);
        RectF {
            x: layout::MARGIN,
            y: top,
            w: FULL,
            h,
        }
    }

    fn launch_clear_rect(&self) -> RectF {
        let field = self.launch_field_rect();
        let side = 28.0;
        RectF {
            x: field.x + field.w - space::S8 - side,
            y: field.y + space::S8,
            w: side,
            h: side,
        }
    }

    fn feed_most_scroll(&self) -> f32 {
        let (top, foot) = self.list_window();
        (self.feed_content_h - (foot - top)).max(0.0)
    }

    fn detail_most_scroll(&self) -> f32 {
        let (top, foot) = detail_window();
        self.detail
            .as_ref()
            .map_or(0.0, |d| (d.content_h + layout::STACK_LG - (foot - top)).max(0.0))
    }

    fn profile_most_scroll(&self) -> f32 {
        let (top, foot) = profile_window();
        self.profile
            .as_ref()
            .map_or(0.0, |p| (p.content_h + layout::STACK_LG - (foot - top)).max(0.0))
    }

    // ---------------------------------------------------------------- hit-testing

    fn hit(&self, x: f32, y: f32, state: &AppState) -> Target {
        if let Some(launch) = self.launch.as_ref().filter(|p| !p.leaving) {
            if parts::back_hit(x, y) {
                return Target::LaunchBack;
            }
            let (send_y, send_h) = self.launch_send_frame();
            if y >= send_y && y < send_y + send_h && x >= layout::MARGIN && x < layout::MARGIN + FULL {
                return Target::LaunchSend;
            }
            let field = self.launch_field_rect();
            if !launch.notes.is_empty() {
                let clr = self.launch_clear_rect();
                if x >= clr.x - 8.0 && x < field.x + field.w && y >= field.y && y < clr.y + clr.h + 8.0 {
                    return Target::LaunchClear;
                }
            }
            if field.contains(x, y) {
                return Target::LaunchField;
            }
            return Target::LaunchCard;
        }

        if self.profile.as_ref().is_some_and(|p| !p.leaving) {
            if parts::back_hit(x, y) {
                return Target::ProfileBack;
            }
            return Target::ProfileBody;
        }

        if let Some(detail) = self.detail.as_ref().filter(|p| !p.leaving) {
            if parts::back_hit(x, y) {
                return Target::DetailBack;
            }
            let can_start = state.open_mission(detail.number).is_some_and(|m| !m.url.is_empty());
            let deck = detail_deck_top();
            if can_start && y >= deck && y < deck + DETAIL_DECK_H && x >= layout::MARGIN && x < layout::MARGIN + FULL {
                return Target::DetailStart;
            }
            return Target::DetailBody;
        }

        if let Some(board) = self.board.as_ref().filter(|p| !p.leaving) {
            if parts::back_hit(x, y) {
                return Target::BoardBack;
            }
            match board.list.hit(x, y) {
                Some((BoardRow::Person(i), _)) => {
                    if let Some(c) = state.contributors.get(i) {
                        return Target::BoardRow(c.handle.clone());
                    }
                }
                Some((BoardRow::You, under)) if under >= YOU_TOP => return Target::YouSlot,
                Some((BoardRow::Offline, under)) if board_retry().contains(x, under) => return Target::BoardRetry,
                _ => {}
            }
            return Target::BoardBody;
        }

        if self.category.is_some() && parts::back_hit(x, y) {
            return Target::CategoryBack;
        }

        // Top bar right: single quiet Search toggle
        let (sx, sy, ss) = search_key_frame(self.category);
        if x >= sx - 8.0 && x <= sx + ss + 8.0 && y >= sy - 8.0 && y <= sy + ss + 8.0 {
            return Target::SearchToggle;
        }

        // Search field when open
        if self.search_open {
            let sy_field = search_top(self.category);
            if y >= sy_field && y < sy_field + size::CONTROL_MD && x >= layout::MARGIN && x < layout::MARGIN + FULL {
                if !self.query.is_empty() && parts::search_clear_hit(x, layout::MARGIN, FULL) {
                    return Target::SearchClear;
                }
                return Target::SearchField;
            }
        }

        // Scrollable list area
        let (top, foot) = self.list_window();
        if y < top || y >= foot || x < layout::MARGIN || x >= layout::MARGIN + FULL {
            return Target::Nothing;
        }
        let local_y = y - top + fp::snap(self.scroll);
        let layout = build_feed_layout(&self.query, self.category, state);
        for block in layout.blocks {
            match block {
                FeedBlock::BoardHeader { see_all } if see_all.contains(x, local_y) => {
                    return Target::SeeAllBoard;
                }
                FeedBlock::Section { category: Some(cat), see_all: Some(link), .. } if link.contains(x, local_y) => {
                    return Target::SeeAllCategory(cat);
                }
                FeedBlock::TopBoardCard { count, rect } if rect.contains(x, local_y) => {
                    let row_idx = ((local_y - rect.y) / TOP3_ROW_H).floor() as usize;
                    if row_idx < count {
                        if let Some(c) = state.contributors.get(row_idx) {
                            return Target::BoardRow(c.handle.clone());
                        }
                    }
                }
                FeedBlock::MissionRow { number, rect, .. } if rect.contains(x, local_y) => {
                    return Target::MissionRow(number);
                }
                FeedBlock::OfflineCard { retry, .. } | FeedBlock::Refresh(retry)
                    if !state.loading && retry.contains(x, local_y) => {
                    return Target::Retry;
                }
                _ => {}
            }
        }
        Target::List
    }

    // ---------------------------------------------------------------- input & gestures

    pub fn input(&mut self, key: Key) -> bool {
        self.keys_changed();
        if self.keyboard.emoji_search_input(key) { return true; }
        if let Some(launch) = self.launch.as_mut().filter(|p| !p.leaving) {
            if matches!(key, Key::Go) {
                launch.typing = false;
                return true;
            }
            return self.keyboard.press(key, &mut launch.notes, MAX_NOTES_BYTES);
        }
        if self.search_open && self.search_typing {
            if matches!(key, Key::Go) {
                self.search_typing = false;
                return true;
            }
            let changed = self.keyboard.press(key, &mut self.query, MAX_QUERY_BYTES);
            if changed {
                self.scroll = 0.0;
                self.scroller = fp::scroll::Scroller::new(1.0, 0.0);
            }
            return changed;
        }
        false
    }

    pub fn tick(&mut self) -> bool {
        if !self.typing() {
            return false;
        }
        let (keys, redraw) = self.keyboard.tick();
        if redraw {
            self.keys_changed();
        }
        let mut typed = false;
        for key in keys {
            typed |= self.input(key);
        }
        // (and the caret goes and comes)
        typed || redraw || violet::select::behind_turns().1.is_some()
    }

    pub fn wait(&self) -> Option<Duration> {
        if !self.typing() {
            return None;
        }
        let now = Instant::now();
        self.keyboard.next_tick().map(|at| at.saturating_duration_since(now)).into_iter().chain([violet::select::behind_turns().0]).min()
    }

    fn tap(&mut self, target: Target, state: &AppState) -> Option<Action> {
        match target {
            Target::SearchToggle => {
                if self.search_open {
                    self.search_open = false;
                    self.search_typing = false;
                    self.query.clear();
                    self.scroll = 0.0;
                } else {
                    self.search_open = true;
                    self.search_typing = true;
                    self.scroll = 0.0;
                }
                None
            }
            Target::SearchField => {
                self.search_typing = true;
                None
            }
            Target::SearchClear => {
                self.query.clear();
                self.scroll = 0.0;
                None
            }
            Target::Retry => Some(Action::Refresh),
            Target::BoardRetry => Some(Action::RefreshBoard),
            Target::SeeAllBoard => {
                self.search_typing = false;
                fp::feel::haptic("tick");
                self.board = Some(BoardPane::open(W));
                if state.contributors.is_empty() && !state.board_loading {
                    return Some(Action::RefreshBoard);
                }
                None
            }
            Target::SeeAllCategory(category) => {
                self.overview_scroll = self.scroll;
                self.category = Some(category);
                self.search_open = false;
                self.search_typing = false;
                self.query.clear();
                self.scroll = 0.0;
                self.scroller = fp::scroll::Scroller::new(1.0, 0.0);
                None
            }
            Target::CategoryBack => {
                self.category = None;
                self.search_open = false;
                self.search_typing = false;
                self.query.clear();
                self.scroll = self.overview_scroll;
                self.scroller = fp::scroll::Scroller::new(1.0, 0.0);
                None
            }
            Target::BoardBack => {
                if let Some(b) = self.board.as_mut() {
                    b.goes();
                }
                None
            }
            Target::List => {
                self.search_typing = false;
                None
            }
            Target::MissionRow(number) => {
                state.open_mission(number)?;
                self.search_typing = false;
                fp::feel::haptic("tick");
                self.detail = Some(DetailPane::open(number, W));
                None
            }
            Target::BoardRow(handle) => {
                self.search_typing = false;
                fp::feel::haptic("tick");
                self.profile = Some(ProfilePane::open(handle, W));
                None
            }
            Target::YouSlot => {
                self.search_typing = false;
                fp::feel::haptic("tick");
                if let Some(b) = self.board.as_mut() {
                    b.goes();
                }
                None
            }
            Target::DetailBack => {
                if let Some(d) = self.detail.as_mut() {
                    d.goes();
                }
                None
            }
            Target::DetailStart => {
                let mission = state.open_mission(self.detail.as_ref()?.number)?;
                self.launch = Some(LaunchPane::open(mission.number, W, String::new(), true));
                None
            }
            Target::LaunchBack => {
                if let Some(l) = self.launch.as_mut() {
                    l.typing = false;
                    l.goes();
                }
                None
            }
            Target::LaunchField => {
                if let Some(l) = self.launch.as_mut() {
                    l.typing = true;
                }
                None
            }
            Target::LaunchCard => {
                if let Some(l) = self.launch.as_mut() {
                    l.typing = false;
                }
                None
            }
            Target::LaunchClear => {
                if let Some(l) = self.launch.as_mut() {
                    l.notes.clear();
                }
                None
            }
            Target::LaunchSend => {
                let (number, notes) = self
                    .launch
                    .as_ref()
                    .map(|l| (l.number, l.notes.clone()))?;
                let mission = state.open_mission(number)?;
                let prompt = model::compose_agent_prompt(mission, &notes);
                if let Some(l) = self.launch.as_mut() {
                    l.typing = false;
                    l.goes();
                }
                fp::feel::haptic("commit");
                Some(Action::SendToAgent { number, prompt })
            }
            Target::ProfileBack => {
                if let Some(p) = self.profile.as_mut() {
                    p.goes();
                }
                None
            }
            _ => None,
        }
    }

    pub fn touch(
        &mut self,
        kind: u16,
        x_px: i32,
        y_px: i32,
        stamp: u64,
        state: &AppState,
    ) -> (bool, Option<Action>) {
        // Native keyboard owns touches in the tray while typing (Launch notes OR Feed search).
        if self.typing() && (self.on_keys || (kind == TOUCH_DOWN && y_px >= keyboard::TOP)) {
            if kind == TOUCH_DOWN {
                self.on_keys = true;
                self.down = None;
                self.pressed = None;
            } else if kind == TOUCH_UP {
                self.on_keys = false;
            }
            self.keys_changed();
            let ctx = if let Some(l) = self.launch.as_ref().filter(|p| !p.leaving) {
                l.notes.clone()
            } else {
                self.query.clone()
            };
            let keys = self.keyboard.touch(kind, x_px, y_px, &ctx);
            for key in keys {
                self.input(key);
            }
            return (true, None);
        }

        let (x, y) = (x_px as f32 / fp::SCALE, y_px as f32 / fp::SCALE);
        let now = Instant::now();
        let t_us = fp::scroll::stamp(stamp, now);

        match kind {
            TOUCH_DOWN => {
                if let Some(b) = self.board.as_mut() {
                    b.sync(state);
                }
                let target = self.hit(x, y, state);
                if let Some(h) = target_feel(&target) {
                    fp::feel::haptic(h);
                }
                self.pressed = Some(target.clone());
                match target {
                    Target::List | Target::MissionRow(_) => {
                        let (top, foot) = self.list_window();
                        self.scroller.resize(foot - top, self.feed_most_scroll());
                        self.scroller.down(y, t_us, now);
                    }
                    Target::BoardRow(_) if self.board.as_ref().is_none_or(|b| b.leaving) => {
                        let (top, foot) = self.list_window();
                        self.scroller.resize(foot - top, self.feed_most_scroll());
                        self.scroller.down(y, t_us, now);
                    }
                    Target::BoardBody | Target::BoardRow(_) | Target::YouSlot => {
                        if let Some(b) = self.board.as_mut() {
                            b.list.scroll.down(y, t_us, now);
                        }
                    }
                    Target::DetailBody => {
                        let (top, foot) = detail_window();
                        let most = self.detail_most_scroll();
                        if let Some(d) = self.detail.as_mut() {
                            d.scroller.resize(foot - top, most);
                            d.scroller.down(y, t_us, now);
                        }
                    }
                    Target::ProfileBody => {
                        let (top, foot) = profile_window();
                        let most = self.profile_most_scroll();
                        if let Some(p) = self.profile.as_mut() {
                            p.scroller.resize(foot - top, most);
                            p.scroller.down(y, t_us, now);
                        }
                    }
                    _ => {}
                }
                // (words that are written into are not drawn sideways; a pane on its way in is caught by its
                // edge where it is)
                let writes = target == Target::LaunchField && self.typing();
                self.down = Some(Down { target, x, y, dragged: false });
                self.back = match self.front().filter(|_| !writes) {
                    Some((at, _)) if at.moving() && x >= at.value && x < at.value + fp::back::edge() => {
                        at.set(at.value);
                        Swipe::caught(x, y, t_us, at.value * fp::SCALE)
                    }
                    Some(_) => Swipe::down(x, y, t_us),
                    None => Swipe::default(),
                };
                (true, None)
            }
            TOUCH_MOVE => {
                let Some(down) = self.down.as_mut() else {
                    return (false, None);
                };
                // (where the pane is, the next picture says: `advance`)
                let moved = self.back.moved(x, y, t_us);
                if moved != Moved::Not {
                    down.dragged = true;
                    self.pressed = None;
                    if moved == Moved::Begins {
                        // (on its way in, it waits for the finger where it is)
                        if let Some((at, _)) = self.front() {
                            let here = at.value;
                            at.set(here);
                            self.back.begins_at(here * fp::SCALE);
                        }
                        // (it is no list's any more)
                        self.board.iter_mut().for_each(|p| p.list.scroll.cancel(now));
                        self.detail.iter_mut().for_each(|p| p.scroller.cancel(now));
                        self.profile.iter_mut().for_each(|p| p.scroller.cancel(now));
                    }
                    return (true, None);
                }
                let is_scroll = matches!(
                    down.target,
                    Target::List
                        | Target::MissionRow(_)
                        | Target::BoardRow(_)
                        | Target::YouSlot
                        | Target::BoardBody
                        | Target::DetailBody
                        | Target::ProfileBody
                );
                if !down.dragged && is_scroll && (y - down.y).abs() > gesture::SLOP {
                    down.dragged = true;
                    self.search_typing = false;
                }
                let away = (x - down.x).hypot(y - down.y) > tokens::press::CANCEL_DISTANCE;
                let mut redraw = false;
                if (down.dragged || away) && self.pressed.take().is_some() {
                    redraw = true;
                }
                let board_up = self.board.as_ref().is_some_and(|b| !b.leaving);
                if !down.dragged {
                    match down.target {
                        Target::List | Target::MissionRow(_) => self.scroller.sample(y, t_us),
                        Target::BoardRow(_) if !board_up => self.scroller.sample(y, t_us),
                        Target::BoardBody | Target::BoardRow(_) | Target::YouSlot => {
                            if let Some(b) = self.board.as_mut() {
                                b.list.scroll.sample(y, t_us);
                            }
                        }
                        Target::DetailBody => {
                            if let Some(d) = self.detail.as_mut() {
                                d.scroller.sample(y, t_us);
                            }
                        }
                        Target::ProfileBody => {
                            if let Some(p) = self.profile.as_mut() {
                                p.scroller.sample(y, t_us);
                            }
                        }
                        _ => {}
                    }
                    return (redraw, None);
                }
                match down.target {
                    Target::List | Target::MissionRow(_) => {
                        self.scroller.moved(y, t_us);
                        self.scroll = self.scroller.offset();
                        (true, None)
                    }
                    Target::BoardRow(_) if !board_up => {
                        self.scroller.moved(y, t_us);
                        self.scroll = self.scroller.offset();
                        (true, None)
                    }
                    Target::BoardBody | Target::BoardRow(_) | Target::YouSlot => {
                        if let Some(b) = self.board.as_mut() {
                            b.list.scroll.moved(y, t_us);
                        }
                        (true, None)
                    }
                    Target::DetailBody => {
                        if let Some(d) = self.detail.as_mut() {
                            d.scroller.moved(y, t_us);
                            d.scroll = d.scroller.offset();
                        }
                        (true, None)
                    }
                    Target::ProfileBody => {
                        if let Some(p) = self.profile.as_mut() {
                            p.scroller.moved(y, t_us);
                            p.scroll = p.scroller.offset();
                        }
                        (true, None)
                    }
                    _ => (redraw, None),
                }
            }
            TOUCH_UP => {
                self.pressed = None;
                if let Some(go) = self.back.up(x, y, t_us, violet::frame::time()) {
                    // (9 Dec) iOS's rule (faceplate interactions.swipeBack, fp::back); it goes on from where it was seen last
                    if let Some((at, leaving)) = self.front() {
                        *leaving = go.leaves;
                        at.set(go.at / fp::SCALE);
                        send(at, go.leaves, if go.tapped { 0.0 } else { go.speed }, go.since);
                    }
                    if let Some(l) = self.launch.as_mut().filter(|l| l.leaving) {
                        l.typing = false;
                    }
                    self.down = None;
                    return (true, None);
                }
                self.back.none();
                let Some(down) = self.down.take() else {
                    return (false, None);
                };
                let board_up = self.board.as_ref().is_some_and(|b| !b.leaving);
                // (it goes on by itself, or it is where the finger left it)
                let up = |scroller: &mut fp::scroll::Scroller, scroll: &mut f32| {
                    let led = scroller.tracking();
                    scroller.up(t_us, now);
                    if led {
                        *scroll = scroller.offset();
                    }
                };
                match down.target {
                    Target::BoardRow(_) if !board_up => up(&mut self.scroller, &mut self.scroll),
                    Target::List | Target::MissionRow(_) => up(&mut self.scroller, &mut self.scroll),
                    Target::BoardBody | Target::BoardRow(_) | Target::YouSlot => {
                        if let Some(b) = self.board.as_mut() {
                            b.list.scroll.up(t_us, now);
                        }
                    }
                    Target::DetailBody => {
                        if let Some(d) = self.detail.as_mut() {
                            up(&mut d.scroller, &mut d.scroll);
                        }
                    }
                    Target::ProfileBody => {
                        if let Some(p) = self.profile.as_mut() {
                            up(&mut p.scroller, &mut p.scroll);
                        }
                    }
                    _ => {}
                }
                if !down.dragged {
                    if (x - down.x).hypot(y - down.y) <= gesture::SLOP {
                        let action = self.tap(down.target, state);
                        return (true, action);
                    }
                    return (true, None);
                }
                (true, None)
            }
            _ => (false, None),
        }
    }

    // ---------------------------------------------------------------- motion step

    /// On to the picture of `now`, which is about to be drawn; true: the next one will be another.
    pub fn advance(&mut self, state: &AppState, now: Instant) -> bool {
        if let Some(x) = self.back.picture(now) {
            if let Some((at, _)) = self.front() {
                at.set(x / fp::SCALE);
            }
        }
        let on = self.typing();
        if on != self.kb_on {
            if on {
                self.keyboard.show();
            } else {
                self.keyboard.hide();
            }
            self.kb_on = on;
        }
        self.keyboard.advance(now);

        let dragging = self.down.as_ref().is_some_and(|d| d.dragged);
        let (top, foot) = self.list_window();
        let layout = build_feed_layout(&self.query, self.category, state);
        self.feed_content_h = layout.total_h;
        self.scroller.resize(foot - top, self.feed_most_scroll());
        let mut moving = self.scroller.moving();
        if self.scroller.moving() {
            self.scroller.step(now);
            self.scroll = self.scroller.offset();
        } else if !dragging {
            self.scroll = self.scroll.clamp(0.0, self.feed_most_scroll());
        }

        if let Some(b) = self.board.as_mut() {
            b.at.advance(now);
            b.sync(state);
            if b.list.moving() {
                b.list.step(now);
            }
            moving |= b.at.moving() || b.list.moving();
        }
        if self.board.as_ref().is_some_and(|b| b.leaving && !b.at.moving()) {
            self.board = None;
        }

        let (d_top, d_foot) = detail_window();
        let d_most = self.detail_most_scroll();
        if let Some(d) = self.detail.as_mut() {
            d.at.advance(now);
            d.scroller.resize(d_foot - d_top, d_most);
            if d.scroller.moving() {
                d.scroller.step(now);
                d.scroll = d.scroller.offset();
            } else if !dragging {
                d.scroll = d.scroll.clamp(0.0, d_most);
            }
            moving |= d.at.moving() || d.scroller.moving();
        }
        if self.detail.as_ref().is_some_and(|d| d.leaving && !d.at.moving()) {
            self.detail = None;
        }

        if let Some(l) = self.launch.as_mut() {
            l.at.advance(now);
            moving |= l.at.moving();
        }
        if self.launch.as_ref().is_some_and(|l| l.leaving && !l.at.moving()) {
            self.launch = None;
        }

        let (p_top, p_foot) = profile_window();
        let p_most = self.profile_most_scroll();
        if let Some(p) = self.profile.as_mut() {
            p.at.advance(now);
            p.scroller.resize(p_foot - p_top, p_most);
            if p.scroller.moving() {
                p.scroller.step(now);
                p.scroll = p.scroller.offset();
            } else if !dragging {
                p.scroll = p.scroll.clamp(0.0, p_most);
            }
            moving |= p.at.moving() || p.scroller.moving();
        }
        if self.profile.as_ref().is_some_and(|p| p.leaving && !p.at.moving()) {
            self.profile = None;
        }

        let spinning = state.loading || (self.board.is_some() && state.board_loading);
        moving
            || self.back.wants()
            || self.keyboard.moving()
            || self.presses.moving()
            || spinning
    }

    // ---------------------------------------------------------------- drawing

    /// The picture as it is to be: the pane on top in its place, or on its way over what is under it.
    pub fn draw(&mut self, cv: &mut Canvas, f: &Typography, old: &Fonts, state: &AppState) {
        if self.pressed.is_none() {
            self.presses.let_go();
        }
        let top = self.top(state);
        let at = self.at(top);
        if at == 0.0 {
            self.keys_changed();
            return self.draw_layer(top, cv, f, old, state);
        }
        let below = self.below(top, state);
        let (print, under) = (self.looks(top), self.looks_down(below, state));
        let mut p = self.pictures.take().unwrap_or_else(Pictures::new);
        if p.print != Some(print) {
            self.draw_layer(top, &mut p.pane, f, old, state);
            p.print = Some(print);
        }
        p.ready.whole(&mut p.under, under, |c| self.draw_down(below, c, &mut p.low, f, old, state));
        fp::back::lay(&mut cv.px, &p.pane.px, &p.under.px, at * fp::SCALE);
        self.pictures = Some(p);
    }

    /// While nothing moves: a part of what is under the pane on top. True: there may be more of it.
    pub fn ahead(&mut self, f: &Typography, old: &Fonts, state: &AppState) -> bool {
        let top = self.top(state);
        if top == Layer::Feed || self.down.is_some() || self.at(top) != 0.0 {
            return false;
        }
        let below = self.below(top, state);
        let under = self.looks_down(below, state);
        let mut p = self.pictures.take().unwrap_or_else(Pictures::new);
        let more = p.ready.more(&mut p.under, under, |c| self.draw_down(below, c, &mut p.low, f, old, state));
        self.pictures = Some(p);
        more
    }

    /// The highest there is of the panes; the feed when there is none.
    fn top(&self, state: &AppState) -> Layer {
        if self.launch.is_some() {
            Layer::Launch
        } else if self.contributor(state).is_some() {
            Layer::Profile
        } else {
            self.below(Layer::Launch, state)
        }
    }

    /// What lies under one.
    fn below(&self, layer: Layer, state: &AppState) -> Layer {
        match layer {
            Layer::Launch if self.mission(state).is_some() => Layer::Detail,
            Layer::Launch | Layer::Profile if self.board.is_some() => Layer::Board,
            _ => Layer::Feed,
        }
    }

    fn mission<'a>(&self, state: &'a AppState) -> Option<&'a Mission> {
        let number = self.detail.as_ref()?.number;
        state.missions.iter().find(|m| m.number == number)
    }

    fn contributor<'a>(&self, state: &'a AppState) -> Option<&'a Contributor> {
        let handle = &self.profile.as_ref()?.handle;
        state.contributors.iter().find(|c| c.handle == *handle)
    }

    /// How far one stands from its place (points).
    fn at(&self, layer: Layer) -> f32 {
        match layer {
            Layer::Feed => None,
            Layer::Board => self.board.as_ref().map(|p| p.at.value),
            Layer::Detail => self.detail.as_ref().map(|p| p.at.value),
            Layer::Profile => self.profile.as_ref().map(|p| p.at.value),
            Layer::Launch => self.launch.as_ref().map(|p| p.at.value),
        }
        .unwrap_or(0.0)
    }

    /// All that says how one looks, but for where it stands and for what there is to show (`forget`).
    fn looks(&self, layer: Layer) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (layer, &self.pressed).hash(&mut h);
        let px = |scroll: Option<f32>| scroll.map(fp::px);
        match layer {
            Layer::Feed => (self.category, self.search_open, self.search_typing, &self.query, fp::px(self.scroll)).hash(&mut h),
            Layer::Board => px(self.board.as_ref().map(|p| p.list.scroll.offset())).hash(&mut h),
            Layer::Detail => (self.detail.as_ref().map(|p| p.number), px(self.detail.as_ref().map(|p| p.scroll))).hash(&mut h),
            Layer::Profile => (self.profile.as_ref().map(|p| &p.handle), px(self.profile.as_ref().map(|p| p.scroll))).hash(&mut h),
            Layer::Launch => self.launch.as_ref().map(|p| (p.number, &p.notes, p.typing)).hash(&mut h),
        }
        // (a key on its way back up, the keyboard on its way: every picture is another)
        let keys = layer == Layer::Launch || layer == Layer::Feed && self.search_open;
        if self.presses.moving() || keys && self.keyboard.moving() {
            violet::frame::time().hash(&mut h);
        }
        h.finish()
    }

    /// The same of one and all that is seen under it.
    fn looks_down(&self, layer: Layer, state: &AppState) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.looks(layer), self.at(layer).to_bits()).hash(&mut h);
        if self.at(layer) != 0.0 {
            self.looks_down(self.below(layer, state), state).hash(&mut h);
        }
        h.finish()
    }

    /// One in its place.
    fn draw_layer(&mut self, layer: Layer, cv: &mut Canvas, f: &Typography, old: &Fonts, state: &AppState) {
        match layer {
            Layer::Feed => self.draw_feed(cv, f, old, state),
            Layer::Launch => self.draw_launch(cv, f, old, state),
            Layer::Board => {
                if let Some(p) = self.board.as_mut() {
                    p.sync(state);
                }
                self.draw_board_pane(cv, f, state);
            }
            Layer::Detail => {
                let Some(mission) = self.mission(state) else { return };
                let reach = self.draw_detail(cv, f, mission, state);
                if let Some(p) = self.detail.as_mut() {
                    p.content_h = reach;
                }
            }
            Layer::Profile => {
                let Some(contributor) = self.contributor(state) else { return };
                let reach = self.draw_profile(cv, f, contributor, self.profile.as_ref().map_or(0.0, |p| p.scroll));
                if let Some(p) = self.profile.as_mut() {
                    p.content_h = reach;
                }
            }
        }
    }

    /// One where it stands, with what is seen under it.
    fn draw_down(&mut self, layer: Layer, cv: &mut Canvas, low: &mut Option<Box<[Canvas; 2]>>, f: &Typography, old: &Fonts, state: &AppState) {
        let at = self.at(layer);
        if at == 0.0 {
            return self.draw_layer(layer, cv, f, old, state);
        }
        // (under one that is on its way itself what is there is in its place: more than two are never on their way)
        let [pane, under] = &mut **low.get_or_insert_with(|| Box::new([Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H)]));
        self.draw_layer(layer, pane, f, old, state);
        self.draw_layer(self.below(layer, state), under, f, old, state);
        fp::back::lay(&mut cv.px, &pane.px, &under.px, at * fp::SCALE);
    }

    // ---------------------------------------------------------------- Screen 1: Clean Home Feed

    fn draw_feed(&mut self, cv: &mut Canvas, f: &Typography, old: &Fonts, state: &AppState) {
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        parts::ground(cv);

        // Header: "Missions" + single quiet Search toggle key
        if self.category.is_some() {
            parts::back_moving(cv, self.pressed == Some(Target::CategoryBack), self.travel(&Target::CategoryBack));
        }
        parts::title(cv, f, self.category.map_or("Missions", Category::label), self.category.is_some());
        let (sx, sy, ss) = search_key_frame(self.category);
        let search_pressed = self.pressed == Some(Target::SearchToggle);
        let search_icon = if self.search_open { "close" } else { "search" };
        if self.search_open && !search_pressed {
            fp::plate(cv, fp::bounds(sx, sy, ss, ss), bx.strong);
            fp::icon(
                cv,
                search_icon,
                sx + (ss - size::ICON_XS) / 2.0,
                sy + (ss - size::ICON_XS) / 2.0,
                size::ICON_XS,
                bx.on_strong,
            );
        } else {
            parts::square_key_moving(
                cv,
                sx,
                sy,
                search_icon,
                search_pressed,
                self.travel(&Target::SearchToggle),
            );
        }

        // Optional expandable Faceplate search field
        if self.search_open {
            parts::search(
                cv,
                f,
                layout::MARGIN,
                search_top(self.category),
                FULL,
                "Search missions",
                &self.query,
                self.search_typing,
            );
        }

        // Scrollable content window (viewport-culled for 300-500+ missions at 60fps)
        let (top, foot) = self.list_window();
        let layout = build_feed_layout(&self.query, self.category, state);
        self.feed_content_h = layout.total_h;
        let scroll = fp::snap(self.scroll);
        let outer = cv.clip();
        cv.set_clip(outer.intersect(fp::bounds(layout::MARGIN, top, FULL, foot - top)));
        let shift = cv.shift_by(-fp::px(scroll));

        for block in &layout.blocks {
            match block {
                FeedBlock::BoardHeader { see_all } => {
                    let y = top + see_all.y - scroll;
                    let h = see_all.h;
                    if y >= foot || y + h <= top {
                        continue;
                    }
                    let stamp_y = y + (h - t.stamp.line) / 2.0;
                    f.label(cv, t.stamp, "LEADERBOARD", layout::MARGIN + layout::PAD, stamp_y, g.ink_2);
                    let link_label = "See all";
                    let chev = 12.0;
                    let lw = f.width(t.caption, link_label);
                    let right = see_all.x + see_all.w - layout::PAD;
                    let link_ink = if self.pressed == Some(Target::SeeAllBoard) {
                        bx.ink_1
                    } else {
                        bx.accent
                    };
                    let ly = y + (h - t.caption.line) / 2.0;
                    f.label(cv, t.caption, link_label, right - chev - 2.0 - lw, ly, link_ink);
                    fp::icon(cv, "chevron-right", right - chev, y + (h - chev) / 2.0, chev, link_ink);
                }
                FeedBlock::TopBoardCard { count, rect } => {
                    let y = top + rect.y - scroll;
                    if y >= foot || y + rect.h <= top {
                        continue;
                    }
                    self.draw_top3_card(cv, f, rect.x, y, rect.w, rect.h, *count, state);
                }
                FeedBlock::Section { title, category, see_all, y: by } => {
                    let y = top + *by - scroll;
                    if y >= foot || y + SECTION_H <= top {
                        continue;
                    }
                    let x = layout::MARGIN + layout::PAD;
                    let title_x = if let Some(category) = category {
                        let side = 14.0;
                        icons::draw_category(cv, *category, x, y + (SECTION_H - side) / 2.0, side, g.ink_2);
                        x + side + space::S8
                    } else {
                        x
                    };
                    f.label(cv, t.stamp, title, title_x, y + (SECTION_H - t.stamp.line) / 2.0, g.ink_2);
                    if let (Some(cat), Some(link)) = (category, see_all) {
                        let link_ink = if self.pressed == Some(Target::SeeAllCategory(*cat)) { bx.ink_1 } else { bx.accent };
                        let right = link.x + link.w - layout::PAD;
                        let chev = 12.0;
                        f.label_end(cv, t.caption, "See all", right - chev - 2.0, y + (SECTION_H - t.caption.line) / 2.0, link_ink);
                        fp::icon(cv, "chevron-right", right - chev, y + (SECTION_H - chev) / 2.0, chev, link_ink);
                    }
                }
                FeedBlock::MissionRow { index, rect, .. } => {
                    let y = top + rect.y - scroll;
                    if y >= foot || y + rect.h <= top {
                        continue;
                    }
                    if let Some(m) = state.missions.get(*index) {
                        self.draw_mission_row(cv, f, rect.x, y, rect.w, rect.h, m, state);
                    }
                }
                FeedBlock::LoadingCard { title, subtitle, rect } => {
                    let y = top + rect.y - scroll;
                    if y < foot && y + rect.h > top {
                        self.draw_loading_card(cv, f, rect.x, y, rect.w, rect.h, title, subtitle);
                    }
                }
                FeedBlock::OfflineCard { title, message, card, retry } => {
                    let cy = top + card.y - scroll;
                    let ry = top + retry.y - scroll;
                    if cy < foot && cy + card.h > top {
                        self.draw_offline_card(
                            cv,
                            f,
                            card.x,
                            cy,
                            card.w,
                            card.h,
                            title,
                            message,
                            RectF { x: retry.x, y: ry, w: retry.w, h: retry.h },
                            Target::Retry,
                        );
                    }
                }
                FeedBlock::EmptyCard { title, subtitle, rect } => {
                    let y = top + rect.y - scroll;
                    if y < foot && y + rect.h > top {
                        self.draw_empty_card(cv, f, rect.x, y, rect.w, rect.h, title, subtitle);
                    }
                }
                FeedBlock::Refresh(rect) => {
                    let y = top + rect.y - scroll;
                    if y < foot && y + rect.h > top {
                        parts::key_moving(
                            cv, f, rect.x, y, rect.w, rect.h, state.refresh_label(), Some("refresh"),
                            Tone::Key, self.pressed == Some(Target::Retry), self.travel(&Target::Retry),
                        );
                    }
                }
            }
        }

        cv.set_shift_y(shift);
        cv.set_clip(outer);
        parts::round_window(cv, layout::MARGIN, top, FULL, foot - top);

        if let Some(msg) = &state.notice {
            let h = size::CONTROL_MD;
            let y = foot - h - space::S4;
            fp::plate(cv, fp::bounds(layout::MARGIN, y, FULL, h), bx.strong);
            f.label(
                cv,
                t.label,
                &f.fit(t.label, msg, FULL - 2.0 * layout::PAD_LG),
                layout::MARGIN + layout::PAD_LG,
                y + (h - t.label.line) / 2.0,
                bx.on_strong,
            );
        }

        if self.search_open && (self.search_typing || self.keyboard.moving()) {
            self.keyboard.draw(cv, old);
        } else {
            fp::home_indicator(cv);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_top3_card(
        &self,
        cv: &mut Canvas,
        f: &Typography,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        count: usize,
        state: &AppState,
    ) {
        let (bx, t) = (fp::b(), fp::t());
        fp::tile(cv, fp::bounds(x, y, w, h), bx.key);

        for i in 0..count {
            let Some(c) = state.contributors.get(i) else {
                continue;
            };
            let ry = y + i as f32 * TOP3_ROW_H;
            if i > 0 {
                parts::hairline(cv, x + 56.0, ry, w - 56.0 - layout::PAD, bx);
            }
            if self.pressed.as_ref() == Some(&Target::BoardRow(c.handle.clone())) {
                fp::plate(cv, fp::bounds(x + 2.0, ry + 2.0, w - 4.0, TOP3_ROW_H - 4.0), bx.key_pressed);
            }

            let is_first = c.rank == 1;
            let rank_ink = if is_first { bx.accent } else { bx.ink_3 };
            f.label_mid(
                cv,
                t.data,
                &c.rank.to_string(),
                x + 6.0,
                x + 26.0,
                ry + (TOP3_ROW_H - t.data.line) / 2.0,
                rank_ink,
            );

            let well = 30.0;
            let wx = x + 30.0;
            let wy = ry + (TOP3_ROW_H - well) / 2.0;
            let (wfill, aink) = if is_first {
                (bx.strong, bx.on_strong)
            } else {
                (bx.key_well, bx.ink_1)
            };
            fp::inner(cv, fp::bounds(wx, wy, well, well), wfill);
            if !draw_github_avatar(cv, &c.handle, wx, wy, well) {
                icons::draw_avatar(
                    cv, model::dot_avatar_bits(&c.handle), wx + 6.0, wy + 6.0, 18.0, aink,
                );
            }

            let right_edge = x + w - layout::PAD_LG;
            let pts = format_points(c.points);
            let pts_w = f.width(t.data, &pts);
            f.label_end(
                cv,
                t.data,
                &pts,
                right_edge,
                ry + (TOP3_ROW_H - t.data.line) / 2.0,
                if is_first { bx.accent } else { bx.ink_2 },
            );

            let mid_x = wx + well + space::S12;
            let mid_w = (right_edge - pts_w - 12.0 - mid_x).max(60.0);
            parts::clip(
                cv,
                f,
                t.heading,
                &format!("@{}", c.handle),
                mid_x,
                ry + (TOP3_ROW_H - t.heading.line) / 2.0,
                mid_w,
                bx.ink_1,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_mission_row(
        &self,
        cv: &mut Canvas,
        f: &Typography,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        m: &Mission,
        state: &AppState,
    ) {
        let (bx, t) = (fp::b(), fp::t());
        let key = Target::MissionRow(m.number);
        let pressed = self.pressed.as_ref() == Some(&key);
        fp::plate(cv, fp::bounds(x, y, w, h), if pressed { bx.key_pressed } else { bx.key });

        let right_edge = x + w - space::S12;
        let chev = 14.0;
        let chev_x = right_edge - chev;
        let started = state.started.contains(&m.number);
        let mid_x = x + space::S12;
        let mid_w = mission_row_text_width(started);
        let reward = m.points.map(|points| format!("+{}", format_points(points)));
        let reward_w = reward.as_ref().map_or(0.0, |text| f.width(t.caption, text) + 2.0 * space::S8);
        let title_w = if reward.is_some() { mid_w - reward_w - space::S8 } else { mid_w };
        let title_lines = wrap_clamped(f, t.heading, &m.title, title_w, MISSION_TITLE_LINES);
        let title_height = title_lines.len() as f32 * t.heading.line;
        let text_height = title_height + space::S4 + t.caption.line;
        let title_y = y + (h - text_height) / 2.0;

        let center_y = y + h / 2.0;
        fp::icon(cv, "chevron-right", chev_x, center_y - chev / 2.0, chev, bx.ink_3);
        if started {
            cv.circle((chev_x - 8.0) * fp::SCALE, center_y * fp::SCALE, 3.0 * fp::SCALE, bx.accent);
        }
        if let Some(reward) = reward {
            let badge_h = t.caption.line + 2.0 * space::S4;
            draw_pill(
                cv, f, mid_x + mid_w - reward_w, center_y - badge_h / 2.0,
                reward_w, badge_h, bx.accent_soft, None, &reward, t.caption, bx.ink_1,
            );
        }
        for (index, line) in title_lines.iter().enumerate() {
            f.label(
                cv,
                t.heading,
                line,
                mid_x,
                title_y + index as f32 * t.heading.line,
                if m.closed { bx.ink_2 } else { bx.ink_1 },
            );
        }
        let size = if m.tier == model::Tier::Boss { "Large" } else { m.tier.label() };
        let metadata = format!("{size} · {}", mission_topic(m));
        parts::clip(cv, f, t.caption, &metadata, mid_x, title_y + title_height + space::S4, title_w, bx.ink_2);
    }

    // ---------------------------------------------------------------- Screen 1B: Full Leaderboard Pane

    fn draw_board_pane(&self, cv: &mut Canvas, f: &Typography, state: &AppState) {
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        parts::ground(cv);

        let (top, foot) = board_window();
        if let Some(board) = &self.board {
            board.list.draw(cv, |cv, row| {
                let (x, y, w, h) = (row.x, row.y, row.w, row.h);
                match row.key {
                    BoardRow::Person(i) => {
                        if let Some(c) = state.contributors.get(i) {
                            self.draw_board_row(cv, f, x, y, w, h, c);
                        }
                    }
                    BoardRow::You => self.draw_you_slot(cv, f, x, y + YOU_TOP, w, h - YOU_TOP),
                    BoardRow::Loading => self.draw_loading_card(cv, f, x, y + CARD_TOP, w, 180.0, "Loading leaderboard…", "Fetching GitHub contributors"),
                    BoardRow::Offline => {
                        let (retry, message) = (board_retry(), state.board_error.as_deref().unwrap_or_default());
                        self.draw_offline_card(cv, f, x, y + CARD_TOP, w, OFFLINE_CARD_H, "Offline", message, RectF { y: y + retry.y, ..retry }, Target::BoardRetry);
                    }
                    BoardRow::Empty => {
                        self.draw_empty_card(cv, f, x, y + CARD_TOP, w, 172.0, "No contributors yet", "Ship a mission PR on GitHub to claim #1.")
                    }
                    BoardRow::FootNote => f.label_mid(cv, t.caption, "Offline · showing cached leaderboard", x, x + w, y + NOTE_TOP, bx.ink_3),
                }
            });
        }
        parts::round_window(cv, layout::MARGIN, top, FULL, foot - top);

        parts::back_moving(
            cv,
            self.pressed == Some(Target::BoardBack),
            self.travel(&Target::BoardBack),
        );
        f.label(
            cv,
            t.title,
            "Leaderboard",
            parts::BACK.0 + parts::BACK.2 + space::S12,
            parts::BACK.1 + (parts::BACK.2 - t.title.line) / 2.0,
            g.ink_1,
        );

        fp::home_indicator(cv);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_board_row(
        &self,
        cv: &mut Canvas,
        f: &Typography,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        c: &Contributor,
    ) {
        let (bx, t) = (fp::b(), fp::t());
        let key = Target::BoardRow(c.handle.clone());
        let pressed = self.pressed.as_ref() == Some(&key);
        fp::plate(cv, fp::bounds(x, y, w, h), if pressed { bx.key_pressed } else { bx.key });

        let is_first = c.rank == 1;
        let rank_str = c.rank.to_string();
        let rank_ink = if is_first {
            bx.accent
        } else if c.rank <= 3 {
            bx.ink_2
        } else {
            bx.ink_3
        };
        f.label_mid(
            cv,
            t.heading,
            &rank_str,
            x + 8.0,
            x + 34.0,
            y + (h - t.heading.line) / 2.0,
            rank_ink,
        );

        let well = 44.0;
        let well_x = x + 36.0;
        let well_y = y + (h - well) / 2.0;
        let (well_fill, avatar_ink) = if is_first {
            (bx.strong, bx.on_strong)
        } else {
            (bx.key_well, bx.ink_1)
        };
        fp::inner(cv, fp::bounds(well_x, well_y, well, well), well_fill);
        let icon_s = 26.0;
        icons::draw_avatar(
            cv,
            model::dot_avatar_bits(&c.handle),
            well_x + (well - icon_s) / 2.0,
            well_y + (well - icon_s) / 2.0,
            icon_s,
            avatar_ink,
        );

        let right_edge = x + w - space::S12;
        let pts = format_points(c.points);
        f.label_end(
            cv,
            t.data,
            &pts,
            right_edge,
            y + 18.0,
            if is_first { bx.accent } else { bx.ink_1 },
        );
        let sub_right = if c.pr_count > 0 {
            format!("{} PRs", c.pr_count)
        } else if !c.made.is_empty() {
            format!("{} shipped", c.made.len())
        } else {
            format!("{} commits", c.contributions)
        };
        f.label_end(cv, t.fine, &sub_right, right_edge, y + 42.0, bx.ink_3);
        let right_w = f.width(t.data, &pts).max(f.width(t.fine, &sub_right));

        let mid_x = well_x + well + space::S12;
        let mid_w = (right_edge - right_w - 10.0 - mid_x).max(60.0);
        let handle_label = format!("@{}", c.handle);
        parts::clip(cv, f, t.heading, &handle_label, mid_x, y + 15.0, mid_w, bx.ink_1);

        let subtitle = if !c.areas.is_empty() {
            c.areas.join(" · ")
        } else if !c.display_name.is_empty() && !c.display_name.eq_ignore_ascii_case(&c.handle) {
            c.display_name.clone()
        } else {
            "VioletOS contributor".into()
        };
        parts::clip(cv, f, t.caption, &subtitle, mid_x, y + 40.0, mid_w, bx.ink_2);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_you_slot(&self, cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32) {
        let (bx, t) = (fp::b(), fp::t());
        let pressed = self.pressed == Some(Target::YouSlot);
        fp::plate(
            cv,
            fp::bounds(x, y, w, h),
            if pressed { bx.key_pressed } else { parts::well(false) },
        );

        f.label_mid(cv, t.heading, "?", x + 8.0, x + 34.0, y + (h - t.heading.line) / 2.0, bx.ink_3);

        let well = 44.0;
        let well_x = x + 36.0;
        let well_y = y + (h - well) / 2.0;
        fp::inner(cv, fp::bounds(well_x, well_y, well, well), bx.key);
        icons::draw_target(cv, well_x + 9.0, well_y + 9.0, 26.0, bx.ink_3);

        let mid_x = well_x + well + space::S12;
        let mid_w = x + w - space::S12 - mid_x;
        f.label(cv, t.heading, "you?", mid_x, y + 11.0, bx.ink_1);
        let lines = wrap_clamped(
            f,
            t.caption,
            "Ship a mission on GitHub to appear here (no account needed)",
            mid_w,
            2,
        );
        for (i, line) in lines.iter().enumerate() {
            f.label(cv, t.caption, line, mid_x, y + 34.0 + i as f32 * t.caption.line, bx.ink_2);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_loading_card(
        &self,
        cv: &mut Canvas,
        f: &Typography,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        title: &str,
        subtitle: &str,
    ) {
        let (bx, t) = (fp::b(), fp::t());
        fp::tile(cv, fp::bounds(x, y, w, h), bx.key);
        let well = 52.0;
        let wx = x + (w - well) / 2.0;
        let wy = y + 32.0;
        fp::inner(cv, fp::bounds(wx, wy, well, well), bx.key_well);
        draw_spinner(
            cv,
            wx + well / 2.0,
            wy + well / 2.0,
            size::ICON_MD,
            self.spin_turn(),
            bx.accent,
            bx.key_well,
        );
        f.label_mid(cv, t.heading, title, x + layout::PAD_LG, x + w - layout::PAD_LG, wy + well + 18.0, bx.ink_1);
        let lines = wrap_clamped(f, t.caption, subtitle, w - 2.0 * layout::PAD_LG, 2);
        for (i, line) in lines.iter().enumerate() {
            f.label_mid(
                cv,
                t.caption,
                line,
                x + layout::PAD_LG,
                x + w - layout::PAD_LG,
                wy + well + 46.0 + i as f32 * t.caption.line,
                bx.ink_2,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_offline_card(
        &self,
        cv: &mut Canvas,
        f: &Typography,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        title: &str,
        message: &str,
        retry: RectF,
        retry_target: Target,
    ) {
        let (bx, t) = (fp::b(), fp::t());
        fp::tile(cv, fp::bounds(x, y, w, h), bx.key);
        let well = 52.0;
        let wx = x + (w - well) / 2.0;
        let wy = y + 24.0;
        fp::inner(cv, fp::bounds(wx, wy, well, well), bx.key_well);
        icons::draw_target(cv, wx + 10.0, wy + 10.0, 32.0, bx.ink_3);

        f.label_mid(
            cv,
            t.title,
            title,
            x + layout::PAD_LG,
            x + w - layout::PAD_LG,
            wy + well + 14.0,
            bx.ink_1,
        );
        let lines = wrap_clamped(f, t.caption, message, w - 2.0 * layout::PAD_LG, 2);
        for (i, line) in lines.iter().enumerate() {
            f.label_mid(
                cv,
                t.caption,
                line,
                x + layout::PAD_LG,
                x + w - layout::PAD_LG,
                wy + well + 44.0 + i as f32 * t.caption.line,
                bx.ink_2,
            );
        }

        let pressed = self.pressed.as_ref() == Some(&retry_target);
        parts::key_moving(
            cv,
            f,
            retry.x,
            retry.y,
            retry.w,
            retry.h,
            "Retry",
            Some("refresh"),
            Tone::Accent,
            pressed,
            self.travel(&retry_target),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_empty_card(
        &self,
        cv: &mut Canvas,
        f: &Typography,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        title: &str,
        subtitle: &str,
    ) {
        let (bx, t) = (fp::b(), fp::t());
        fp::tile(cv, fp::bounds(x, y, w, h), bx.key);
        let well = 48.0;
        let wx = x + (w - well) / 2.0;
        let wy = y + 28.0;
        fp::inner(cv, fp::bounds(wx, wy, well, well), bx.key_well);
        icons::draw_target(cv, wx + 10.0, wy + 10.0, 28.0, bx.ink_3);
        f.label_mid(
            cv,
            t.heading,
            title,
            x + layout::PAD_LG,
            x + w - layout::PAD_LG,
            wy + well + 16.0,
            bx.ink_1,
        );
        let lines = wrap_clamped(f, t.caption, subtitle, w - 2.0 * layout::PAD_LG, 2);
        for (i, line) in lines.iter().enumerate() {
            f.label_mid(
                cv,
                t.caption,
                line,
                x + layout::PAD_LG,
                x + w - layout::PAD_LG,
                wy + well + 44.0 + i as f32 * t.caption.line,
                bx.ink_2,
            );
        }
    }

    // ---------------------------------------------------------------- Screen 2: Editorial Detail

    fn draw_detail(&self, cv: &mut Canvas, f: &Typography, m: &Mission, state: &AppState) -> f32 {
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        parts::ground(cv);

        let (top, foot) = detail_window();
        let scroll = fp::snap(self.detail.as_ref().map_or(0.0, |d| d.scroll));
        let outer = cv.clip();
        cv.set_clip(outer.intersect(fp::bounds(0.0, top, W, foot - top)));
        let shift = cv.shift_by(-fp::px(scroll));

        let x = layout::MARGIN;
        let mut y = top + space::S4 - scroll;

        let reward = m.points.map(|points| format!("+{}", format_points(points)));
        let title_w = reward.as_ref().map_or(FULL, |text| {
            FULL - f.width(t.caption, text) - space::S12
        });
        let title_lines = wrap_clamped(f, t.readout_sm, &m.title, title_w, 2);
        if let Some(reward) = reward {
            let reward_y = y + (t.readout_sm.line - t.caption.line) / 2.0;
            f.label_end(cv, t.caption, &reward, x + FULL, reward_y, bx.accent);
        }
        for line in &title_lines {
            f.label(cv, t.readout_sm, line, x, y, g.ink_1);
            y += t.readout_sm.line;
        }
        y += layout::STACK_MD;

        let briefing = (!m.problem.trim().is_empty()).then_some((m.problem.trim(), mission_goal_text(m)));
        let sections = [
            ("THE PROBLEM", briefing.map(|(problem, _)| problem), bx.accent_soft),
            ("THE MISSION", Some(mission_goal_text(m)),
                if briefing.is_some() { bx.active_soft } else { bx.key }),
        ];
        for (heading, text, fill) in sections {
            let Some(text) = text else { continue };
            f.label(cv, t.stamp, heading, x + layout::PAD, y, g.ink_2);
            y += t.stamp.line + space::S8;

            let vertical_pad = if briefing.is_some() { space::S12 } else { layout::PAD_LG };
            let lines = wrap_safe(f, t.body, text, FULL - 2.0 * layout::PAD_LG);
            let card_h = 2.0 * vertical_pad + lines.len() as f32 * t.body.line;
            fp::tile(cv, fp::bounds(x, y, FULL, card_h), fill);
            for (i, line) in lines.iter().enumerate() {
                f.label(
                    cv, t.body, line, x + layout::PAD_LG,
                    y + vertical_pad + i as f32 * t.body.line, bx.ink_1,
                );
            }
            y += card_h + layout::STACK_MD;
        }

        // Section 2: ACCEPTANCE CRITERIA
        if !m.criteria.is_empty() {
            f.label(cv, t.stamp, "ACCEPTANCE CRITERIA", x + layout::PAD, y, g.ink_2);
            y += t.stamp.line + space::S8;
            let text_w = FULL - 2.0 * layout::PAD_LG - 20.0;
            let wrapped: Vec<Vec<String>> = m
                .criteria
                .iter()
                .map(|c| wrap_safe(f, t.body, c, text_w))
                .collect();
            let item_gap = 12.0;
            let total_lines: usize = wrapped.iter().map(Vec::len).sum();
            let card_h = 2.0 * layout::PAD_LG
                + total_lines as f32 * t.body.line
                + (wrapped.len().saturating_sub(1) as f32) * item_gap;
            fp::tile(cv, fp::bounds(x, y, FULL, card_h), bx.key);
            let mut cy = y + layout::PAD_LG;
            for (idx, lines) in wrapped.iter().enumerate() {
                if m.closed {
                    fp::icon(cv, "check", x + layout::PAD_LG - 2.0, cy + 2.0, 14.0, bx.active);
                } else {
                    cv.circle(
                        (x + layout::PAD_LG + 4.0) * fp::SCALE,
                        (cy + t.body.line / 2.0) * fp::SCALE,
                        3.0 * fp::SCALE,
                        bx.accent,
                    );
                }
                for (li, line) in lines.iter().enumerate() {
                    f.label(
                        cv,
                        t.body,
                        line,
                        x + layout::PAD_LG + 20.0,
                        cy + li as f32 * t.body.line,
                        bx.ink_1,
                    );
                }
                cy += lines.len() as f32 * t.body.line;
                if idx + 1 < wrapped.len() {
                    parts::hairline(
                        cv,
                        x + layout::PAD_LG + 20.0,
                        cy + item_gap / 2.0,
                        FULL - 2.0 * layout::PAD_LG - 20.0,
                        bx,
                    );
                    cy += item_gap;
                }
            }
            y += card_h + layout::STACK_MD;
        }

        // Section 3: STARTING HINTS (only when non-empty)
        if !m.hints.is_empty() {
            f.label(cv, t.stamp, "STARTING HINTS", x + layout::PAD, y, g.ink_2);
            y += t.stamp.line + space::S8;
            let text_w = FULL - 2.0 * layout::PAD_LG - 16.0;
            let wrapped: Vec<Vec<String>> = m
                .hints
                .iter()
                .map(|h| wrap_safe(f, t.caption, h, text_w))
                .collect();
            let item_gap = 10.0;
            let total_lines: usize = wrapped.iter().map(Vec::len).sum();
            let card_h = 2.0 * layout::PAD_LG
                + total_lines as f32 * t.caption.line
                + (wrapped.len().saturating_sub(1) as f32) * item_gap;
            fp::tile(cv, fp::bounds(x, y, FULL, card_h), bx.key);
            let mut cy = y + layout::PAD_LG;
            for (idx, lines) in wrapped.iter().enumerate() {
                cv.circle(
                    (x + layout::PAD_LG + 3.0) * fp::SCALE,
                    (cy + t.caption.line / 2.0) * fp::SCALE,
                    2.2 * fp::SCALE,
                    bx.ink_3,
                );
                for (li, line) in lines.iter().enumerate() {
                    f.label(
                        cv,
                        t.caption,
                        line,
                        x + layout::PAD_LG + 16.0,
                        cy + li as f32 * t.caption.line,
                        bx.ink_2,
                    );
                }
                cy += lines.len() as f32 * t.caption.line;
                if idx + 1 < wrapped.len() {
                    cy += item_gap;
                }
            }
            y += card_h + layout::STACK_MD;
        }

        let reach = y + scroll - top;
        cv.set_shift_y(shift);
        cv.set_clip(outer);
        parts::round_window(cv, x, top, FULL, foot - top);

        // Top bar: Back key (clean, no #issue clutter)
        parts::back_moving(
            cv,
            self.pressed == Some(Target::DetailBack),
            self.travel(&Target::DetailBack),
        );

        // Unpublished cards are available to read without an active issue.
        if m.url.is_empty() {
            f.label_mid(cv, t.caption, "Draft mission", x, x + FULL,
                detail_deck_top() + (DETAIL_DECK_H - t.caption.line) / 2.0, g.ink_2);
            fp::home_indicator(cv);
            return reach;
        }

        // Pinned bottom action key
        let deck_y = detail_deck_top();
        let (word, glyph, tone) = if m.closed {
            ("Completed · Run Again", "check", Tone::Key)
        } else if state.started.contains(&m.number) {
            ("Run Again", "refresh", Tone::Accent)
        } else {
            ("Start Mission", "arrow-right", Tone::Accent)
        };
        parts::key_moving(
            cv,
            f,
            x,
            deck_y,
            FULL,
            DETAIL_DECK_H,
            word,
            Some(glyph),
            tone,
            self.pressed == Some(Target::DetailStart),
            self.travel(&Target::DetailStart),
        );

        fp::home_indicator(cv);
        reach
    }

    // ---------------------------------------------------------------- Screen 3: Launch (Add Instructions)

    fn draw_launch(&self, cv: &mut Canvas, f: &Typography, old: &Fonts, state: &AppState) {
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        parts::ground(cv);

        let Some(launch) = self.launch.as_ref() else {
            return;
        };
        let Some(m) = state.missions.iter().find(|m| m.number == launch.number) else {
            return;
        };

        // Top bar: Back key + "Start Mission" title aligned cleanly beside it
        parts::back_moving(
            cv,
            self.pressed == Some(Target::LaunchBack),
            self.travel(&Target::LaunchBack),
        );
        f.label(
            cv,
            t.title,
            "Start Mission",
            parts::BACK.0 + parts::BACK.2 + space::S12,
            parts::BACK.1 + (parts::BACK.2 - t.title.line) / 2.0,
            g.ink_1,
        );

        // Compact mission summary card
        let x = layout::MARGIN;
        let card_y = 92.0;
        let card_h = 66.0;
        fp::plate(cv, fp::bounds(x, card_y, FULL, card_h), bx.key);
        let well = 40.0;
        fp::inner(cv, fp::bounds(x + 12.0, card_y + 13.0, well, well), bx.key_well);
        icons::draw_category(cv, m.category, x + 20.0, card_y + 21.0, 24.0, bx.ink_1);
        let tx = x + 12.0 + well + 12.0;
        let tw = FULL - 12.0 - well - 24.0;
        parts::clip(cv, f, t.heading, &m.title, tx, card_y + 12.0, tw, bx.ink_1);
        let meta = format!("{} · {} · #{}", m.category.label(), m.tier.label(), m.number);
        parts::clip(cv, f, t.caption, &meta, tx, card_y + 37.0, tw, bx.ink_2);

        // Extra instructions label + multi-line Faceplate input box
        f.label(
            cv,
            t.stamp,
            "EXTRA INSTRUCTIONS (OPTIONAL)",
            x + layout::PAD,
            174.0,
            g.ink_2,
        );

        let field = self.launch_field_rect();
        fp::tile(cv, fp::bounds(field.x, field.y, field.w, field.h), parts::field_tone());
        let pad = layout::PAD_LG;
        let right_reserve = if launch.notes.is_empty() { 0.0 } else { 32.0 };
        let inner_w = field.w - 2.0 * pad - right_reserve;
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(field.x + pad, field.y + 8.0, inner_w + 4.0, field.h - 16.0)));

        if launch.notes.is_empty() {
            let ph_lines = wrap_safe(
                f,
                t.body,
                "Add extra instructions for your agent… (optional)",
                inner_w,
            );
            for (i, line) in ph_lines.iter().enumerate() {
                f.label(
                    cv,
                    t.body,
                    line,
                    field.x + pad,
                    field.y + pad + i as f32 * t.body.line,
                    bx.ink_3,
                );
            }
            if launch.typing {
                violet::select::behind(cv, f, t.body, "", field.x + pad, field.y + pad, bx.accent);
            }
        } else {
            let lines = wrap_safe(f, t.body, &launch.notes, inner_w);
            let max_visible = ((field.h - 2.0 * pad) / t.body.line).floor().max(1.0) as usize;
            let start_idx = lines.len().saturating_sub(max_visible);
            let visible = &lines[start_idx..];
            for (i, line) in visible.iter().enumerate() {
                f.label(
                    cv,
                    t.body,
                    line,
                    field.x + pad,
                    field.y + pad + i as f32 * t.body.line,
                    bx.ink_1,
                );
            }
            if launch.typing {
                let last = visible.last().map_or("", String::as_str);
                let cy = field.y + pad + (visible.len().saturating_sub(1)) as f32 * t.body.line;
                violet::select::behind(cv, f, t.body, last, field.x + pad, cy, bx.accent);
            }
        }
        cv.set_clip(clip);

        // Clear button inside top-right of input field when notes are non-empty
        if !launch.notes.is_empty() {
            let clr = self.launch_clear_rect();
            let clr_pressed = self.pressed == Some(Target::LaunchClear);
            fp::plate(
                cv,
                fp::bounds(clr.x, clr.y, clr.w, clr.h),
                if clr_pressed { parts::sunk() } else { parts::well(true) },
            );
            fp::icon(
                cv,
                "close",
                clr.x + (clr.w - 14.0) / 2.0,
                clr.y + (clr.h - 14.0) / 2.0,
                14.0,
                bx.ink_1,
            );
        }

        // Helper hint below input box when keyboard is down and space permits
        let (send_y, send_h) = self.launch_send_frame();
        if send_y - (field.y + field.h) >= 44.0 {
            let hint_lines = wrap_safe(
                f,
                t.caption,
                "Mission brief, acceptance criteria, and hints are included automatically.",
                FULL - 2.0 * layout::PAD,
            );
            for (i, line) in hint_lines.iter().enumerate() {
                f.label(
                    cv,
                    t.caption,
                    line,
                    x + layout::PAD,
                    field.y + field.h + 12.0 + i as f32 * t.caption.line,
                    g.ink_3,
                );
            }
        }

        // Pinned orange "Send to Agent" key above keyboard / bottom edge
        parts::key_moving(
            cv,
            f,
            x,
            send_y,
            FULL,
            send_h,
            "Send to Agent",
            Some("arrow-up-right"),
            Tone::Accent,
            self.pressed == Some(Target::LaunchSend),
            self.travel(&Target::LaunchSend),
        );

        if !self.typing() && !self.keyboard.moving() {
            fp::home_indicator(cv);
        } else {
            self.keyboard.draw(cv, old);
        }
    }

    // ---------------------------------------------------------------- Screen 4: Contributor Profile

    fn draw_profile(&self, cv: &mut Canvas, f: &Typography, c: &Contributor, scroll: f32) -> f32 {
        let (g, bx, t) = (fp::g(), fp::b(), fp::t());
        parts::ground(cv);

        let (top, foot) = profile_window();
        let scroll = fp::snap(scroll);
        let outer = cv.clip();
        cv.set_clip(outer.intersect(fp::bounds(0.0, top, W, foot - top)));
        let shift = cv.shift_by(-fp::px(scroll));

        let x = layout::MARGIN;
        let mut y = top + space::S4 - scroll;

        // Hero Header: large 68x68 dot-matrix avatar + @handle + display name
        let avatar_box = 68.0;
        let is_first = c.rank == 1;
        fp::tile(
            cv,
            fp::bounds(x, y, avatar_box, avatar_box),
            if is_first { bx.strong } else { bx.key },
        );
        icons::draw_avatar(
            cv,
            model::dot_avatar_bits(&c.handle),
            x + 12.0,
            y + 12.0,
            44.0,
            if is_first { bx.on_strong } else { bx.ink_1 },
        );

        let hx = x + avatar_box + 14.0;
        let hw = FULL - avatar_box - 14.0;
        let since_eyebrow = if !c.first.is_empty() {
            format!("CONTRIBUTOR · SINCE {}", c.first.to_uppercase())
        } else {
            "VIOLETOS CONTRIBUTOR".into()
        };
        parts::clip(cv, f, t.stamp, &since_eyebrow, hx, y + 4.0, hw, g.ink_2);
        parts::clip(
            cv,
            f,
            t.readout_sm,
            &format!("@{}", c.handle),
            hx,
            y + 20.0,
            hw,
            g.ink_1,
        );
        if !c.display_name.is_empty() && !c.display_name.eq_ignore_ascii_case(&c.handle) {
            parts::clip(cv, f, t.body, &c.display_name, hx, y + 48.0, hw, g.ink_2);
        } else if !c.areas.is_empty() {
            parts::clip(cv, f, t.caption, &c.areas.join(" · "), hx, y + 50.0, hw, g.ink_2);
        }
        y += avatar_box + layout::STACK_MD;

        // 3-Column Metadata Strip: RANK | POINTS | SHIPPED
        let strip_h = 66.0;
        fp::plate(cv, fp::bounds(x, y, FULL, strip_h), parts::well(false));
        let col_w = FULL / 3.0;
        let rank_val = format!("#{}", c.rank);
        let pts_val = model::format_points(c.points);
        let shipped_n = if c.pr_count > 0 {
            c.pr_count
        } else if !c.made.is_empty() {
            c.made.len() as u32
        } else {
            c.contributions
        };
        let shipped_val = model::format_points(shipped_n);
        let cols = [
            ("RANK", rank_val.as_str(), if is_first { bx.accent } else { bx.ink_1 }),
            ("POINTS", pts_val.as_str(), bx.ink_1),
            ("SHIPPED", shipped_val.as_str(), bx.ink_1),
        ];
        for (i, (label, val, ink)) in cols.iter().enumerate() {
            let cx = x + i as f32 * col_w;
            if i > 0 {
                v_hairline(cv, cx, y + 14.0, strip_h - 28.0, bx.line);
            }
            f.label_mid(cv, t.fine, label, cx + 4.0, cx + col_w - 4.0, y + 13.0, bx.ink_2);
            f.label_mid(
                cv,
                t.heading,
                &f.fit(t.heading, val, col_w - 12.0),
                cx + 4.0,
                cx + col_w - 4.0,
                y + 32.0,
                *ink,
            );
        }
        y += strip_h + layout::STACK_MD;

        // Passport Stamps badges (auto-wrapping rows)
        if !c.stamps.is_empty() {
            f.label(cv, t.stamp, "PASSPORT STAMPS", x + layout::PAD, y, g.ink_2);
            y += t.stamp.line + space::S8;

            let pad = 14.0;
            let pill_h = 28.0;
            let gap_x = 8.0;
            let gap_y = 8.0;
            let max_row_w = FULL - 2.0 * pad;
            let mut placements: Vec<(f32, f32, f32, &str)> = Vec::new();
            let mut rx = 0.0f32;
            let mut ry = 0.0f32;
            for stamp in &c.stamps {
                let pw = (f.width(t.caption, stamp) + 28.0).min(max_row_w);
                if rx > 0.0 && rx + pw > max_row_w {
                    rx = 0.0;
                    ry += pill_h + gap_y;
                }
                placements.push((rx, ry, pw, stamp.as_str()));
                rx += pw + gap_x;
            }
            let card_h = 2.0 * pad + ry + pill_h;
            fp::tile(cv, fp::bounds(x, y, FULL, card_h), bx.key);
            for (idx, (px, py, pw, label)) in placements.into_iter().enumerate() {
                let (fill, dot) = if idx == 0 {
                    (bx.accent_soft, Some(bx.accent))
                } else {
                    (bx.key_well, Some(bx.ink_2))
                };
                draw_pill(
                    cv,
                    f,
                    x + pad + px,
                    y + pad + py,
                    pw,
                    pill_h,
                    fill,
                    dot,
                    label,
                    t.caption,
                    bx.ink_1,
                );
            }
            y += card_h + layout::STACK_MD;
        }

        // Focus Areas (when present)
        if !c.areas.is_empty() {
            f.label(cv, t.stamp, "AREAS", x + layout::PAD, y, g.ink_2);
            y += t.stamp.line + space::S8;
            let joined = c.areas.join("  ·  ");
            let lines = wrap_safe(f, t.body, &joined, FULL - 2.0 * layout::PAD_LG);
            let card_h = 2.0 * 14.0 + lines.len() as f32 * t.body.line;
            fp::tile(cv, fp::bounds(x, y, FULL, card_h), bx.key);
            for (i, line) in lines.iter().enumerate() {
                f.label(
                    cv,
                    t.body,
                    line,
                    x + layout::PAD_LG,
                    y + 14.0 + i as f32 * t.body.line,
                    bx.ink_1,
                );
            }
            y += card_h + layout::STACK_MD;
        }

        // Recent Shipped list
        if !c.made.is_empty() {
            f.label(cv, t.stamp, "RECENT SHIPPED", x + layout::PAD, y, g.ink_2);
            y += t.stamp.line + space::S8;
            let text_w = FULL - 2.0 * layout::PAD_LG - 20.0;
            let wrapped: Vec<Vec<String>> = c
                .made
                .iter()
                .map(|item| wrap_safe(f, t.body, item, text_w))
                .collect();
            let item_gap = 12.0;
            let total_lines: usize = wrapped.iter().map(Vec::len).sum();
            let card_h = 2.0 * layout::PAD_LG
                + total_lines as f32 * t.body.line
                + (wrapped.len().saturating_sub(1) as f32) * item_gap;
            fp::tile(cv, fp::bounds(x, y, FULL, card_h), bx.key);
            let mut cy = y + layout::PAD_LG;
            for (idx, lines) in wrapped.iter().enumerate() {
                fp::icon(cv, "check", x + layout::PAD_LG - 2.0, cy + 2.0, 14.0, bx.active);
                for (li, line) in lines.iter().enumerate() {
                    f.label(
                        cv,
                        t.body,
                        line,
                        x + layout::PAD_LG + 20.0,
                        cy + li as f32 * t.body.line,
                        bx.ink_1,
                    );
                }
                cy += lines.len() as f32 * t.body.line;
                if idx + 1 < wrapped.len() {
                    parts::hairline(
                        cv,
                        x + layout::PAD_LG + 20.0,
                        cy + item_gap / 2.0,
                        FULL - 2.0 * layout::PAD_LG - 20.0,
                        bx,
                    );
                    cy += item_gap;
                }
            }
            y += card_h + layout::STACK_MD;
        }

        let reach = y + scroll - top;
        cv.set_shift_y(shift);
        cv.set_clip(outer);
        parts::round_window(cv, x, top, FULL, foot - top);

        // Top bar: Back key + rank readout
        parts::back_moving(
            cv,
            self.pressed == Some(Target::ProfileBack),
            self.travel(&Target::ProfileBack),
        );
        f.label_end(
            cv,
            t.stamp,
            &format!("RANK #{}", c.rank),
            W - layout::INSET,
            parts::BACK.1 + (parts::BACK.2 - t.stamp.line) / 2.0,
            g.ink_3,
        );

        fp::home_indicator(cv);
        reach
    }
}

// ---------------------------------------------------------------- sample data for host scenes & tests

#[cfg(any(test, target_os = "macos"))]
pub fn sample_state() -> AppState {
    use crate::model::Tier;
    let missions = vec![
        Mission {
            number: 184,
            points: Some(220),
            title: "Build a Minimal Pomodoro Timer".into(),
            category: Category::App,
            tier: Tier::Medium,
            featured: true,
            closed: false,
            summary: "Tactile 25/5 focus timer with Faceplate dot-matrix dial and haptics.".into(),
            problem: String::new(),
            goal: "Create a standalone VioletOS Faceplate Pomodoro timer app with crisp start/pause/reset controls, a dot-matrix progress ring, and gentle completion haptics.".into(),
            criteria: vec![
                "Renders cleanly in both Elfenbein Light and Dark Faceplate looks".into(),
                "Includes tactile 25m focus / 5m break presets with live countdown".into(),
                "Ships with unit tests and compiles for aarch64-unknown-linux-musl".into(),
            ],
            hints: vec![
                "Inspect apps/open/recorder/src/faceplate.rs for timer layout tokens".into(),
                "Use violet::faceplate::feel::haptic(\"commit\") on interval end".into(),
            ],
            url: "https://github.com/Immortal-Protocols/VioletOS/issues/184".into(),
            updated_at: "2026-12-05T18:00:00Z".into(),
        },
        Mission {
            number: 183,
            points: None,
            title: "Unit Converter Utility".into(),
            category: Category::App,
            tier: Tier::Small,
            featured: false,
            closed: false,
            summary: "Instant length, weight, and temperature converter with tactile keypad.".into(),
            problem: String::new(),
            goal: "Build a crisp one-handed converter app for everyday travel units.".into(),
            criteria: vec![
                "Supports Length, Weight, and Temperature modes".into(),
                "Zero external crates; pure violet Faceplate components".into(),
            ],
            hints: vec!["Check apps/open/calculator/ for Faceplate keypad ergonomics".into()],
            url: "https://github.com/Immortal-Protocols/VioletOS/issues/183".into(),
            updated_at: "2026-12-05T17:00:00Z".into(),
        },
        Mission {
            number: 182,
            points: None,
            title: "Smooth Edge-Swipe Spring Tuning".into(),
            category: Category::Os,
            tier: Tier::Medium,
            featured: false,
            closed: false,
            summary: "Match velocity projection across all built-in Faceplate detail panes.".into(),
            problem: String::new(),
            goal: "Unify left-edge back swipe projection and haptic thresholds in lib/violet so every OS pane feels identical.".into(),
            criteria: vec![
                "Shared helper in apps/lib/violet/src/faceplate/swipe.rs".into(),
                "Unit tests verify slow release returns and fast flick dismisses".into(),
            ],
            hints: vec!["See apps/lib/violet/src/faceplate/spring.rs".into()],
            url: "https://github.com/Immortal-Protocols/VioletOS/issues/182".into(),
            updated_at: "2026-12-05T16:00:00Z".into(),
        },
        Mission {
            number: 181,
            points: None,
            title: "Audit Open Runtime tmp: Manifest Boundaries".into(),
            category: Category::Security,
            tier: Tier::Boss,
            featured: false,
            closed: false,
            summary: "Verify untrusted third-party apps cannot read or spoof system /tmp sockets.".into(),
            problem: String::new(),
            goal: "Write adversarial policy tests validating that installed community apps cannot access image-only dot-tmp channels like .faceplate-send or .faceplate-open.".into(),
            criteria: vec![
                "Add regression tests in runtime/open/policy.rs".into(),
                "Verify path traversal and symlink escapes are blocked".into(),
            ],
            hints: vec!["Read runtime/open/policy.rs and manifest parser tests".into()],
            url: "https://github.com/Immortal-Protocols/VioletOS/issues/181".into(),
            updated_at: "2026-12-05T15:00:00Z".into(),
        },
        Mission {
            number: 170,
            points: None,
            title: "Native Dark Mode for Weather".into(),
            category: Category::App,
            tier: Tier::Small,
            featured: false,
            closed: true,
            summary: "Adapted forecast cards and radar dots to Elfenbein dark tokens.".into(),
            problem: String::new(),
            goal: "Ensure every surface uses fp::g() and fp::b() roles in dark mode.".into(),
            criteria: vec!["Zero hardcoded light colors remain".into()],
            hints: vec![],
            url: "https://github.com/Immortal-Protocols/VioletOS/issues/170".into(),
            updated_at: "2026-12-01T12:00:00Z".into(),
        },
    ];
    let mut started = BTreeSet::new();
    started.insert(182);

    let contributors = vec![
        Contributor {
            rank: 1,
            handle: "nskpaun".into(),
            display_name: "Nikola Paun".into(),
            points: 26176,
            contributions: 412,
            pr_count: 68,
            areas: vec!["OS".into(), "Faceplate".into(), "Kernel".into()],
            made: vec![
                "Faceplate Round 5 Elfenbein design system".into(),
                "Sentinel Open Runtime capability sandbox".into(),
                "Direct GitHub ELF Store installer".into(),
            ],
            stamps: vec!["Founder".into(), "First PR".into(), "Shipped".into(), "Core OS".into()],
            first: "2025-09".into(),
        },
        Contributor {
            rank: 2,
            handle: "wonderdawg".into(),
            display_name: "Wonderdawg".into(),
            points: 8686,
            contributions: 124,
            pr_count: 22,
            areas: vec!["Apps".into(), "Games".into(), "Audio".into()],
            made: vec![
                "Hypernova Arcade Space Shooter".into(),
                "Moon Lander physics & dot art".into(),
            ],
            stamps: vec!["First PR".into(), "Shipped".into(), "Arcade".into()],
            first: "2025-11".into(),
        },
        Contributor {
            rank: 3,
            handle: "Leanderlorenzo".into(),
            display_name: "Leander Lorenzo".into(),
            points: 630,
            contributions: 18,
            pr_count: 4,
            areas: vec!["Security".into(), "Apps".into()],
            made: vec!["Open Runtime manifest boundary audit".into()],
            stamps: vec!["First PR".into(), "Red Team".into()],
            first: "2026-02".into(),
        },
    ];

    AppState {
        missions,
        started,
        loading: false,
        error: None,
        contributors,
        board_loading: false,
        board_error: None,
        notice: None,
    }
}

// ---------------------------------------------------------------- unit tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Tier;
    use violet::faceplate::look::{settings_from, wear};

    fn tap_logical(face: &mut Face, x: f32, y: f32, state: &AppState) -> Option<Action> {
        let (px, py) = (fp::px(x), fp::px(y));
        let (_, _) = face.touch(TOUCH_DOWN, px, py, 1_000, state);
        let (_, action) = face.touch(TOUCH_UP, px, py, 20_000, state);
        action
    }

    #[test]
    fn top3_board_see_all_and_mission_row_navigation() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let f = Typography::load();
        let state = sample_state();
        let mut face = Face::new();
        let (top, _) = face.list_window();
        let layout = build_feed_layout("", None, &state);

        // Two-line wrapping shows full titles without ellipsis truncation
        let wrapped_lines = wrap_clamped(
            &f, fp::t().heading, "Keyboard Word-Delete & Smart Period Shortcuts",
            mission_row_text_width(false), MISSION_TITLE_LINES,
        );
        let row_heights: Vec<_> = layout.blocks.iter().filter_map(|block| match block {
            FeedBlock::MissionRow { rect, .. } => Some(rect.h),
            _ => None,
        }).collect();
        assert!(row_heights.len() > 1);
        assert!(row_heights.iter().all(|&height| height == mission_row_height()));
        assert_eq!(wrapped_lines.len(), 2);
        assert!(!wrapped_lines.last().unwrap().ends_with('…'));

        // Tap #1 contributor in Top 3 card -> opens @nskpaun profile
        let card = layout
            .blocks
            .iter()
            .find_map(|b| match b {
                FeedBlock::TopBoardCard { rect, .. } => Some(*rect),
                _ => None,
            })
            .expect("top 3 board card");
        tap_logical(&mut face, card.x + 80.0, top + card.y + TOP3_ROW_H / 2.0, &state);
        assert_eq!(face.screen(), ScreenKind::Profile("nskpaun".into()));

        // Back -> returns to Feed
        tap_logical(&mut face, parts::BACK.0 + 16.0, parts::BACK.1 + 16.0, &state);
        assert_eq!(face.screen(), ScreenKind::Feed);

        // Tap the lower-left padding of "See all" -> opens full Board pane
        let see_all = layout
            .blocks
            .iter()
            .find_map(|b| match b {
                FeedBlock::BoardHeader { see_all } => Some(*see_all),
                _ => None,
            })
            .expect("see all header");
        tap_logical(
            &mut face,
            see_all.x + space::S4,
            top + see_all.y + see_all.h - 2.0,
            &state,
        );
        assert_eq!(face.screen(), ScreenKind::Board);

        // Tap #2 contributor in full Board pane -> opens Profile over Board
        let (b_top, _) = board_window();
        tap_logical(&mut face, 180.0, b_top + BOARD_ROW_H + ROW_GAP + 30.0, &state);
        assert_eq!(face.screen(), ScreenKind::Profile("wonderdawg".into()));

        // Back from Profile -> returns to Board
        tap_logical(&mut face, parts::BACK.0 + 16.0, parts::BACK.1 + 16.0, &state);
        assert_eq!(face.screen(), ScreenKind::Board);

        // Tap "you?" slot -> dismisses Board back to Feed
        let you = state.contributors.len() as f32 * (BOARD_ROW_H + ROW_GAP) + YOU_TOP + 36.0;
        tap_logical(&mut face, 180.0, b_top + you, &state);
        assert_eq!(face.screen(), ScreenKind::Feed);

        // Tap first mission row -> opens Detail
        let (m_num, m_rect) = layout
            .blocks
            .iter()
            .find_map(|b| match b {
                FeedBlock::MissionRow { number, rect, .. } => Some((*number, *rect)),
                _ => None,
            })
            .expect("first mission row");
        tap_logical(&mut face, m_rect.x + m_rect.w / 2.0, top + m_rect.y + m_rect.h / 2.0, &state);
        assert_eq!(face.screen(), ScreenKind::Detail(m_num));

        // Back -> returns to Feed
        tap_logical(&mut face, parts::BACK.0 + 16.0, parts::BACK.1 + 16.0, &state);
        assert_eq!(face.screen(), ScreenKind::Feed);
    }

    #[test]
    fn the_caret_of_the_notes_goes_and_comes() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let (state, f, old) = (sample_state(), Typography::load(), Fonts::load());
        let mut face = Face::new();
        face.open_launch_immediate(184, "Add sound", true);
        let mut cv = Canvas::new(violet::W, violet::H);
        let mut frame = |face: &mut Face, cv: &mut Canvas| {
            face.advance(&state, violet::frame::time());
            face.draw(cv, &f, &old, &state);
        };
        frame(&mut face, &mut cv);
        violet::still::only_the_caret_moves(&mut cv, |cv| {
            let draws = face.tick();
            if draws {
                frame(&mut face, cv);
            }
            draws
        });
    }

    #[test]
    fn detail_start_mission_to_launch_typing_and_send_to_agent() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let state = sample_state();
        let mut face = Face::new();
        face.open_detail_immediate(184);

        // Tap Start Mission pinned orange key
        tap_logical(&mut face, 180.0, detail_deck_top() + 30.0, &state);
        assert_eq!(face.screen(), ScreenKind::Launch(184));
        assert!(face.typing(), "keyboard opens ready for optional notes");

        // Type extra instructions + backspace + verify
        for ch in "Add sound!".chars() {
            assert!(face.input(Key::Typed(ch)));
        }
        assert!(face.input(Key::Back));
        assert_eq!(face.notes(), "Add sound");

        // Tap Send to Agent -> emits SendToAgent with composed prompt including extra notes
        let (send_y, send_h) = face.launch_send_frame();
        let action = tap_logical(&mut face, 180.0, send_y + send_h / 2.0, &state);
        match action {
            Some(Action::SendToAgent { number, prompt }) => {
                assert_eq!(number, 184);
                assert!(prompt.contains("Minimal Pomodoro Timer"));
                assert!(prompt.contains("Add sound"));
            }
            other => panic!("expected SendToAgent, got {other:?}"),
        }
    }

    #[test]
    fn refresh_retires_open_details_and_pending_launches() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        for removed in [false, true] {
            let mut app = crate::MissionsApp::new();
            app.state = sample_state();
            app.face.open_launch_immediate(184, "Use haptics", true);
            app.face.sync(&app.state);
            assert_eq!(app.face.notes(), "Use haptics");
            let (y, h) = app.face.launch_send_frame();
            let (x, y) = (fp::px(180.0), fp::px(y + h / 2.0));
            app.face.touch(TOUCH_DOWN, x, y, 1_000, &app.state);
            assert_eq!(app.face.pressed, Some(Target::LaunchSend));

            let mut missions = app.state.missions.clone();
            if removed {
                missions.retain(|m| m.number != 184);
            } else {
                missions.iter_mut().find(|m| m.number == 184).unwrap().closed = true;
            }
            app.tx.send(crate::FetchMsg::Loaded(Ok(missions))).unwrap();
            assert!(app.poll_worker());
            assert_eq!(app.face.screen(), ScreenKind::Feed);
            assert!(!app.face.typing());
            assert!(app.face.touch(TOUCH_UP, x, y, 20_000, &app.state).1.is_none());
            app.face.tap(Target::MissionRow(184), &app.state);
            assert_eq!(app.face.screen(), ScreenKind::Feed);
            app.face.open_detail_immediate(184);
            app.face.sync(&app.state);
            assert_eq!(app.face.screen(), ScreenKind::Feed);
            app.face.open_launch_immediate(184, "", false);
            assert!(app.face.tap(Target::LaunchSend, &app.state).is_none());
        }
    }

    #[test]
    fn launch_clear_button_empties_notes_and_summary_dismisses_keyboard() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let state = sample_state();
        let mut face = Face::new();
        face.open_launch_immediate(184, "Use dark accent", true);
        assert_eq!(face.notes(), "Use dark accent");
        assert!(face.typing());

        let clr = face.launch_clear_rect();
        tap_logical(&mut face, clr.x + clr.w / 2.0, clr.y + clr.h / 2.0, &state);
        assert_eq!(face.notes(), "");

        // Tap summary card above field -> dismisses keyboard
        tap_logical(&mut face, 180.0, 120.0, &state);
        assert!(!face.typing());
    }

    #[test]
    fn search_button_opens_field_filters_missions_and_clears() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let state = sample_state();
        let mut face = Face::new();
        let (sx, sy, ss) = search_key_frame(None);

        // Open search
        tap_logical(&mut face, sx + ss / 2.0, sy + ss / 2.0, &state);
        assert!(face.search_open());
        assert!(face.typing());

        for ch in "#181".chars() {
            assert!(face.input(Key::Typed(ch)));
        }
        assert_eq!(face.query(), "#181");
        let layout = build_feed_layout(face.query(), None, &state);
        let matched: Vec<u64> = layout
            .blocks
            .iter()
            .filter_map(|b| match b {
                FeedBlock::MissionRow { number, .. } => Some(*number),
                _ => None,
            })
            .collect();
        assert_eq!(matched, vec![181]);
        let mut refreshed = state.clone();
        refreshed.missions.iter_mut().find(|m| m.number == 181).unwrap().closed = true;
        let results = build_feed_layout(face.query(), None, &refreshed);
        assert!(!results.blocks.iter().any(|b| matches!(b, FeedBlock::MissionRow { .. })));

        // Clear search text via inline clear button
        tap_logical(&mut face, layout::MARGIN + FULL - 16.0, search_top(None) + 24.0, &state);
        assert_eq!(face.query(), "");

        // Close search bar via top-bar toggle
        tap_logical(&mut face, sx + ss / 2.0, sy + ss / 2.0, &state);
        assert!(!face.search_open());
        assert!(!face.typing());
    }

    #[test]
    fn category_overview_and_full_list_navigation() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let mut state = sample_state();
        let mut extra = state.missions[0].clone();
        extra.number = 99;
        state.missions.push(extra);
        let mut face = Face::new();
        let overview = build_feed_layout("", None, &state);
        for cat in [Category::App, Category::Os, Category::Security] {
            let layout = build_feed_layout("", Some(cat), &state);
            let count = |layout: &FeedLayout| layout.blocks.iter()
                .filter(|b| matches!(b, FeedBlock::MissionRow { index, .. } if state.missions[*index].category == cat)).count();
            assert_eq!(count(&overview), count(&layout).min(2));
            face.tap(Target::SeeAllCategory(cat), &state);
            assert_eq!(face.category, Some(cat));
            face.tap(Target::CategoryBack, &state);
            assert_eq!(face.category, None);
        }
    }

    #[test]
    fn saved_missions_stay_visible_with_a_working_retry_above_them() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let mut state = sample_state();
        state.error = Some("GitHub rate limit reached".into());
        let mut face = Face::new();
        let layout = build_feed_layout("", None, &state);
        let FeedBlock::Refresh(button) = layout.blocks[0] else { panic!("missing retry") };
        assert!(layout.blocks.iter().any(|b| matches!(b, FeedBlock::MissionRow { .. })));
        let (top, _) = face.list_window();
        let y = top + button.y + button.h / 2.0;
        assert_eq!(tap_logical(&mut face, 180.0, y, &state), Some(Action::Refresh));
        state.loading = true;
        assert_eq!(tap_logical(&mut face, 180.0, y, &state), None);
    }

    #[test]
    fn a_board_with_no_open_missions_can_refresh() {
        let _look = fp::look::hold_worn();
        let mut state = sample_state();
        for m in &mut state.missions {
            m.closed = true;
        }
        for state in [state, AppState::default()] {
            let layout = build_feed_layout("", None, &state);
            assert!(!layout.blocks.iter().any(|b| matches!(b, FeedBlock::MissionRow { .. })));
            assert!(matches!(layout.blocks.last(), Some(FeedBlock::Refresh(_))));
        }
    }

    #[test]
    fn offline_state_retry_button_triggers_refresh() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let state = AppState {
            missions: Vec::new(),
            loading: false,
            error: Some("No internet connection. Connect to Wi-Fi and retry.".into()),
            ..AppState::default()
        };
        let mut face = Face::new();
        let layout = build_feed_layout("", None, &state);
        let retry = layout
            .blocks
            .iter()
            .find_map(|b| match b {
                FeedBlock::OfflineCard { retry, .. } => Some(*retry),
                _ => None,
            })
            .expect("offline retry button");
        let (top, _) = face.list_window();
        let action = tap_logical(
            &mut face,
            retry.x + retry.w / 2.0,
            top + retry.y + retry.h / 2.0,
            &state,
        );
        assert_eq!(action, Some(Action::Refresh));
    }

    #[test]
    fn board_pane_left_edge_swipe_back_dismisses() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let state = sample_state();
        let mut face = Face::new();
        face.open_board_immediate();

        face.touch(TOUCH_DOWN, fp::px(6.0), fp::px(400.0), 1_000, &state);
        face.touch(TOUCH_MOVE, fp::px(140.0), fp::px(400.0), 15_000, &state);
        face.touch(TOUCH_MOVE, fp::px(240.0), fp::px(400.0), 30_000, &state);
        face.touch(TOUCH_UP, fp::px(240.0), fp::px(400.0), 40_000, &state);
        assert!(face.board.as_ref().is_some_and(|b| b.leaving));
    }

    #[test]
    fn detail_left_edge_swipe_back_dismisses_pane() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let state = sample_state();
        let mut face = Face::new();
        face.open_detail_immediate(184);

        face.touch(TOUCH_DOWN, fp::px(6.0), fp::px(400.0), 1_000, &state);
        face.touch(TOUCH_MOVE, fp::px(140.0), fp::px(400.0), 15_000, &state);
        face.touch(TOUCH_MOVE, fp::px(240.0), fp::px(400.0), 30_000, &state);
        face.touch(TOUCH_UP, fp::px(240.0), fp::px(400.0), 40_000, &state);
        assert!(face.detail.as_ref().is_some_and(|d| d.leaving));
    }

    /// The board with panes open, as its loop runs it (violet::faceplate::swiped).
    struct Runs {
        face: Face,
        state: AppState,
        fonts: (Typography, Fonts),
        cv: Canvas,
        dirty: bool,
        moving: bool,
    }
    impl Runs {
        fn new(open: &[Layer]) -> Runs {
            let mut face = Face::new();
            for layer in open {
                match layer {
                    Layer::Board => face.board = Some(BoardPane::open(0.0)),
                    Layer::Detail => face.detail = Some(DetailPane::open(184, 0.0)),
                    Layer::Profile => face.profile = Some(ProfilePane::open("nskpaun".into(), 0.0)),
                    Layer::Launch => face.launch = Some(LaunchPane::open(184, 0.0, "Use subtle haptics".into(), false)),
                    Layer::Feed => {}
                }
            }
            let mut p = Runs { face, state: sample_state(), fonts: (Typography::load(), Fonts::load()), cv: Canvas::new(violet::W, violet::H), dirty: true, moving: false };
            p.look(Instant::now());
            while p.face.ahead(&p.fonts.0, &p.fonts.1, &p.state) {}
            p
        }
        fn look(&mut self, now: Instant) {
            self.moving = self.face.advance(&self.state, now);
            self.face.draw(&mut self.cv, &self.fonts.0, &self.fonts.1, &self.state);
            self.dirty = false;
        }
    }
    impl fp::swiped::Page for Runs {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, _: Instant) {
            let (redraw, asked) = self.face.touch(kind, x, y, t_us, &self.state);
            assert!(asked.is_none());
            self.dirty |= redraw;
        }
        fn picture(&mut self, now: Instant) -> Option<f32> {
            self.look(now);
            let at = self.face.at(self.face.top(&self.state));
            (at != 0.0 || self.face.back.has()).then_some(at * fp::SCALE)
        }
        fn wants(&self) -> bool {
            self.dirty || self.moving
        }
        fn glass(&self) -> &Canvas {
            &self.cv
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            let top = self.face.top(&self.state);
            self.face.draw_layer(top, &mut c, &self.fonts.0, &self.fonts.1, &self.state);
            c
        }
    }

    /// 27 December: a pane goes with the finger as even as the pictures come, rests where it rests and is drawn no more meanwhile, goes on as it went when it is let go, is
    /// gone soon, and nothing of it is seen after that. (SWIPES=DIR: as pictures.)
    #[test]
    fn a_pane_goes_with_the_finger_as_even_as_the_pictures_come() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        for open in [&[Layer::Board][..], &[Layer::Detail], &[Layer::Board, Layer::Profile], &[Layer::Detail, Layer::Launch]] {
            let name = format!("missions-board-{:?}", open.last().unwrap()).to_lowercase();
            fp::swiped::goes_back(|| Runs::new(open), &name, 6.0, 420.0);
            fp::swiped::comes_back(|| Runs::new(open), &format!("{name}-stays"), 6.0, 420.0);
        }
    }

    /// A pane goes back from anywhere on it, from a row as from between two; but not from the words that are being written, and not from the keyboard. And a finger that goes across a row of
    /// the feed opens nothing.
    #[test]
    fn a_pane_goes_back_from_anywhere_and_a_finger_across_a_row_opens_nothing() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        for open in [&[Layer::Board][..], &[Layer::Detail], &[Layer::Board, Layer::Profile], &[Layer::Detail, Layer::Launch]] {
            let name = format!("missions-board-{:?}", open.last().unwrap());
            fp::swiped::from_anywhere(|| Runs::new(open), &name, &[(6.0, 420.0), (100.0, 160.0), (150.0, 330.0), (200.0, 720.0)]);
        }
        let writes = || {
            let mut p = Runs::new(&[Layer::Detail, Layer::Launch]);
            p.face.open_launch_immediate(184, "Use subtle haptics", true);
            p
        };
        fp::swiped::from_anywhere(writes, "missions-board-writes", &[(100.0, 120.0)]);
        fp::swiped::but_not_from(writes, "missions-board-writes", &[(120.0, 260.0), (150.0, 700.0)]);
        let mut p = Runs::new(&[]);
        let (top, _) = p.face.list_window();
        let row = build_feed_layout("", None, &p.state).blocks.iter().find_map(|b| if let FeedBlock::MissionRow { rect, .. } = b { Some(*rect) } else { None }).unwrap();
        for by in [130.0, -45.0] {
            for i in 0..=10 {
                let kind = if i == 0 { TOUCH_DOWN } else if i == 10 { TOUCH_UP } else { TOUCH_MOVE };
                p.face.touch(kind, fp::px(180.0 + by * i as f32 / 10.0), fp::px(top + row.y + 20.0), 1_000 + 16_000 * i as u64, &p.state);
            }
            assert_eq!(p.face.screen(), ScreenKind::Feed, "by {by}");
        }
    }

    /// What is under a pane is drawn before anybody touches it, a part a turn, and is what is there when the pane has gone; and one that is opened while the one under it is
    /// still on its way finds that where it is.
    #[test]
    fn what_is_under_a_pane_is_there_before_a_finger_wants_it() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let mut p = Runs::new(&[Layer::Board, Layer::Profile]);
        let ahead = |p: &mut Runs| (0..20).take_while(|_| p.face.ahead(&p.fonts.0, &p.fonts.1, &p.state)).count();
        assert_eq!(ahead(&mut p), 0, "it is there");
        let board = |p: &mut Runs| {
            let mut c = Canvas::new(violet::W, violet::H);
            p.face.draw_layer(Layer::Board, &mut c, &p.fonts.0, &p.fonts.1, &p.state);
            c
        };
        let there = board(&mut p);
        assert!(p.face.pictures.as_ref().unwrap().under.px[..] == there.px[..]);
        p.face.forget();
        assert_eq!(ahead(&mut p), 8);
        // the profile opens as the board is half way there: under it is the board, over the feed
        let mut p = Runs::new(&[Layer::Board, Layer::Profile]);
        p.face.board.as_mut().unwrap().at.set(100.0);
        p.face.profile.as_mut().unwrap().at.set(200.0);
        p.look(Instant::now());
        let (feed, there) = (Runs::new(&[]).cv, board(&mut p));
        let mut under = Canvas::new(violet::W, violet::H);
        fp::back::lay(&mut under.px, &there.px, &feed.px, 200.0);
        assert!(p.face.pictures.as_ref().unwrap().under.px[..] == under.px[..]);
    }

    /// What the pictures of a swipe cost: `cargo test --release -p missions -- --ignored what_a_pane_costs --nocapture`
    #[test]
    #[ignore]
    fn what_a_pane_costs() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        for open in [&[Layer::Board][..], &[Layer::Detail], &[Layer::Board, Layer::Profile], &[Layer::Detail, Layer::Launch]] {
            let mut p = Runs::new(open);
            let (top, mut c) = (*open.last().unwrap(), Canvas::new(violet::W, violet::H));
            let below = p.face.below(top, &p.state);
            let mut ms = |draw: &mut dyn FnMut(&mut Canvas)| {
                (0..3).for_each(|_| draw(&mut c));
                let t = Instant::now();
                (0..20).for_each(|_| draw(&mut c));
                t.elapsed().as_secs_f64() * 1000.0 / 20.0
            };
            let pane = ms(&mut |c| p.face.draw_layer(top, c, &p.fonts.0, &p.fonts.1, &p.state));
            let under = ms(&mut |c| p.face.draw_layer(below, c, &p.fonts.0, &p.fonts.1, &p.state));
            println!("{top:?}: the pane {pane:.2} ms, what is under it {under:.2} ms");
        }
    }

    #[test]
    fn wrap_safe_splits_long_paths_within_width() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let f = Typography::load();
        let style = fp::t().caption;
        let long = "Check apps/open/missions/src/faceplate.rs/very/long/unbroken/path_identifier_name";
        let lines = wrap_safe(&f, style, long, 180.0);
        assert!(lines.len() >= 2);
        for line in lines {
            assert!(f.width(style, &line) <= 185.0, "line overflowed: {line}");
        }
    }

    #[test]
    fn renders_500_missions_smoothly_with_viewport_culling() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let (f, old) = (Typography::load(), Fonts::load());
        let missions: Vec<Mission> = (1..=500u64)
            .map(|n| Mission {
                number: n,
                points: None,
                title: format!("Mission #{n} Build Feature"),
                category: match n % 3 {
                    0 => Category::Security,
                    1 => Category::App,
                    _ => Category::Os,
                },
                tier: Tier::Small,
                featured: n == 500,
                closed: false,
                summary: format!("Concise mission hook for issue #{n}."),
                problem: String::new(),
            goal: "Ship clean Rust code.".into(),
                criteria: vec!["Compiles cleanly".into()],
                hints: vec![],
                url: format!("https://github.com/Immortal-Protocols/VioletOS/issues/{n}"),
                updated_at: String::new(),
            })
            .collect();
        let state = AppState {
            missions,
            ..AppState::default()
        };
        let mut face = Face::new();
        let mut cv = Canvas::new(violet::W, violet::H);
        face.search_open = true;
        face.query = "mission".into();
        face.scroll = 12_000.0;
        face.draw(&mut cv, &f, &old, &state);
        assert!(face.feed_most_scroll() > 30_000.0);
    }

    /// Hundreds of builders: a picture draws the few that are seen, and a tap opens who is under the finger, wherever the list stands.
    #[test]
    fn a_long_leaderboard_draws_what_is_seen_and_a_tap_opens_who_is_there() {
        let _look = fp::look::hold_worn();
        wear(settings_from(&[]));
        let (f, old) = (Typography::load(), Fonts::load());
        let mut state = sample_state();
        let one = state.contributors[1].clone();
        state.contributors = (1..=500).map(|rank| Contributor { rank, handle: format!("builder{rank}"), ..one.clone() }).collect();
        let mut face = Face::new();
        face.open_board_immediate();
        let mut cv = Canvas::new(violet::W, violet::H);
        face.draw(&mut cv, &f, &old, &state);
        let (top, foot) = board_window();
        let (row, list) = (BOARD_ROW_H + ROW_GAP, |face: &mut Face| std::mem::replace(&mut face.board.as_mut().unwrap().list, List::new(0.0)));
        let mut l = list(&mut face);
        assert_eq!(l.len(), 501);
        assert!(l.seen().len() <= ((foot - top) / row) as usize + 2);
        l.scroll.set(300.0 * row);
        face.board.as_mut().unwrap().list = l;
        // somebody passes somebody: the list lies where it lay
        state.contributors.swap(10, 11);
        state.contributors.push(Contributor { rank: 501, handle: "last".into(), ..one });
        face.advance(&state, Instant::now());
        assert_eq!(face.board.as_ref().unwrap().list.scroll.offset(), 300.0 * row);
        tap_logical(&mut face, 180.0, top + 2.0 * row + 30.0, &state);
        assert_eq!(face.screen(), ScreenKind::Profile("builder303".into()));
    }

    fn maybe_dump_ppm(cv: &Canvas, name: &str) {
        let Ok(dir) = std::env::var("MISSIONS_DUMP_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join(format!("{name}.ppm"));
        let mut buf = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
        buf.reserve(cv.w * cv.h * 3);
        for &px in &cv.px {
            buf.push(((px >> 16) & 0xff) as u8);
            buf.push(((px >> 8) & 0xff) as u8);
            buf.push((px & 0xff) as u8);
        }
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(path, buf);
    }

    #[test]
    fn smoke_renders_all_screens_in_light_and_dark_themes() {
        let _look = fp::look::hold_worn();
        let (f, old) = (Typography::load(), Fonts::load());
        let state = sample_state();

        for (name, settings) in [
            ("light", settings_from(&[])),
            ("dark", settings_from(&[("appearance", "dark")])),
        ] {
            wear(settings);
            let mut cv = Canvas::new(violet::W, violet::H);

            // 1. Streamlined Feed (Top 3 Leaderboard + grouped missions)
            let mut face = Face::new();
            face.draw(&mut cv, &f, &old, &state);
            assert!(cv.px.iter().any(|&p| p != fp::g().chassis), "{name} feed drew pixels");
            maybe_dump_ppm(&cv, &format!("missions_feed_{name}"));

            // 2. Search active
            face.open_search_immediate("timer", true);
            face.draw(&mut cv, &f, &old, &state);
            face.open_search_immediate("", false);
            face.search_open = false;

            // 3. Full Board pane
            face.open_board_immediate();
            face.draw(&mut cv, &f, &old, &state);
            if name == "light" {
                maybe_dump_ppm(&cv, "missions_board_light");
            }

            // 4. Contributor Profile
            face.open_profile_immediate("nskpaun");
            face.draw(&mut cv, &f, &old, &state);
            if name == "light" {
                maybe_dump_ppm(&cv, "missions_profile_light");
            }

            // 5. Mission Detail
            face.open_detail_immediate(184);
            face.draw(&mut cv, &f, &old, &state);
            if name == "light" {
                maybe_dump_ppm(&cv, "missions_detail_light");
            }

            // 6. Launch (Add Instructions, keyboard up & down)
            face.open_launch_immediate(184, "Use subtle haptic tick on minute change", true);
            face.draw(&mut cv, &f, &old, &state);
            if name == "light" {
                maybe_dump_ppm(&cv, "missions_launch_light");
            }
            face.open_launch_immediate(184, "", false);
            face.draw(&mut cv, &f, &old, &state);

            // 7. Offline + Retry
            let offline = AppState {
                error: Some("No network connection. Connect to Wi-Fi and try again.".into()),
                ..AppState::default()
            };
            let mut off_face = Face::new();
            off_face.draw(&mut cv, &f, &old, &offline);
        }
    }
}
