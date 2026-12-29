//! Locomo Music UI for VioletOS (720x1600):
//! Modeled after Mac & iPad Locomo Music (Acid Yellow Light & Ink Dark themes,
//! Favorites hero card, 2-col Station grid, smooth momentum-scrolling Playlists,
//! persistent Mini-Player, Full-Screen Now Playing with rotating vinyl & spectrum,
//! and Mac Generate Studio).
use crate::{
    library::{Track, STATIONS},
    player::BANDS,
    style::{self, fmt_time, Theme},
    sync::LinkMode,
};
use std::collections::HashSet;
use violet::{keyboard::Keyboard, Canvas, Fonts, Rect, H, W};

pub const NAV_TOP: i32 = 1484;
pub const MINI_TOP: i32 = 1364;
pub const CONTENT_TOP: i32 = 166;

pub const HOME_BTN: Rect = Rect::new(24, 80, 138, 146);
pub const THEME_BTN: Rect = Rect::new(560, 80, 624, 146);
pub const SEARCH_BTN: Rect = Rect::new(634, 80, 696, 146);

pub const NAV_TABS: [Rect; 3] = [
    Rect::new(24, 1498, 240, 1578),
    Rect::new(252, 1498, 468, 1578),
    Rect::new(480, 1498, 696, 1578),
];

// Playlist header buttons (below sticky header)
pub const PL_PLAY_BTN: Rect = Rect::new(24, 174, 224, 240);
pub const PL_SHUFFLE_BTN: Rect = Rect::new(238, 174, 444, 240);
pub const PL_ACTION_BTN: Rect = Rect::new(458, 174, 696, 240); // "Save All" or "+ Generate"
pub const PL_LIST_TOP: i32 = 256;
pub const PL_ROW_H: i32 = 114;

// Search bar inside playlist (when active)
pub const SEARCH_BAR: Rect = Rect::new(24, 174, 520, 240);
pub const SEARCH_DONE: Rect = Rect::new(534, 174, 696, 240);

// Mini-player hit targets
pub const MINI_BAR: Rect = Rect::new(16, MINI_TOP, 704, MINI_TOP + 108);
pub const MINI_HEART: Rect = Rect::new(488, MINI_TOP + 14, 554, MINI_TOP + 94);
pub const MINI_PLAY: Rect = Rect::new(560, MINI_TOP + 14, 628, MINI_TOP + 94);
pub const MINI_NEXT: Rect = Rect::new(634, MINI_TOP + 14, 698, MINI_TOP + 94);

// Now Playing controls
pub const NP_COLLAPSE: Rect = Rect::new(24, 80, 152, 146);
pub const NP_HEART: Rect = Rect::new(612, 868, 696, 952);
pub const NP_SHUFFLE: Rect = Rect::new(36, 1110, 136, 1210);
pub const NP_PREV: Rect = Rect::new(152, 1102, 266, 1218);
pub const NP_PLAY: Rect = Rect::new(284, 1084, 436, 1236);
pub const NP_NEXT: Rect = Rect::new(454, 1102, 568, 1218);
pub const NP_REPEAT: Rect = Rect::new(584, 1110, 684, 1210);
pub const NP_VOL_MINUS: Rect = Rect::new(36, 1296, 112, 1368);
pub const NP_VOL_BAR: Rect = Rect::new(126, 1304, 594, 1360);
pub const NP_VOL_PLUS: Rect = Rect::new(608, 1296, 684, 1368);

// Generate page controls
pub const GEN_MODES: [Rect; 3] = [
    Rect::new(24, 214, 240, 294),
    Rect::new(252, 214, 468, 294),
    Rect::new(480, 214, 696, 294),
];
pub const GEN_STATION: Rect = Rect::new(24, 360, 696, 462);
pub const GEN_LENGTH: Rect = Rect::new(24, 526, 696, 628);
pub const GEN_COUNT: [Rect; 4] = [
    Rect::new(24, 692, 152, 774),
    Rect::new(164, 692, 268, 774),
    Rect::new(452, 692, 556, 774),
    Rect::new(568, 692, 696, 774),
];
pub const GEN_SUBMIT: Rect = Rect::new(24, 830, 696, 932);
pub const GEN_STOP: Rect = Rect::new(24, 954, 696, 1038);

pub const LENGTHS: [Option<u32>; 12] = [
    None,
    Some(0),
    Some(60),
    Some(90),
    Some(120),
    Some(150),
    Some(180),
    Some(240),
    Some(300),
    Some(360),
    Some(480),
    Some(600),
];

pub fn length_label(length: Option<u32>) -> String {
    match length {
        None => "Mac setting".into(),
        Some(0) => "Auto".into(),
        Some(s) if s % 60 == 0 => format!("{} min", s / 60),
        Some(s) => format!("{}.5 min", s / 60),
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum View {
    Stations,
    Playlist(PlaylistKind),
    Generate,
    NowPlaying,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum PlaylistKind {
    Favorites,
    AllSongs,
    Station(usize),
    /// A genre of the feed: its mixtapes (Round 23).
    Genre(String),
    /// A mixtape: its genre and its name.
    Tape(String, String),
}

impl PlaylistKind {
    pub fn title(&self) -> &str {
        match self {
            Self::Tape(_, name) | Self::Genre(name) => name,
            Self::Favorites => "Favorites",
            Self::AllSongs => "All Songs",
            Self::Station(i) => STATIONS.get(*i).copied().unwrap_or("Station"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Picker {
    Station,
    Length,
}

pub struct UiState<'a> {
    pub view: &'a View,
    pub theme: Theme,
    pub tracks: &'a [Track],
    pub local_ids: &'a HashSet<String>,
    pub filtered: &'a [usize],
    pub scroll: f32,
    pub max_scroll: f32,
    pub link: &'a LinkMode,
    pub sync_msg: &'a str,
    pub mac_status: &'a str,
    pub current_track: Option<&'a Track>,
    pub downloading_id: Option<&'a str>,
    pub is_playing: bool,
    pub pos_ms: u64,
    pub bands: [f32; BANDS],
    pub vinyl_angle: f32,
    pub eq_phase: u32,
    pub shuffle: bool,
    pub repeat: u8,
    pub volume: u32,
    pub search_active: bool,
    pub query: &'a str,
    pub keyboard: Option<&'a Keyboard>,
    // Generate state
    pub gen_mode: usize,
    pub gen_station: usize,
    pub gen_length: usize,
    pub gen_count: u32,
    pub gen_picker: Option<Picker>,
    pub picker_scroll: f32,
}

pub fn has_mini_player(s: &UiState) -> bool {
    *s.view != View::NowPlaying
        && s.keyboard.is_none()
        && (s.current_track.is_some() || s.downloading_id.is_some())
}

pub fn list_bottom(has_mini: bool, has_kb: bool) -> i32 {
    if has_kb {
        980
    } else if has_mini {
        MINI_TOP - 10
    } else {
        NAV_TOP - 8
    }
}

/// Geometry of Stations grid content (in virtual scroll coordinates starting at y=0).
pub const FAV_HERO_Y: i32 = 10;
pub const FAV_HERO_H: i32 = 176;
pub const ALL_ROW_Y: i32 = 202;
pub const ALL_ROW_H: i32 = 84;
pub const GRID_TOP_Y: i32 = 340;
pub const CARD_W: i32 = 326;
pub const CARD_H: i32 = 172;
pub const CARD_GAP: i32 = 20;

pub fn stations_content_height() -> i32 {
    let rows = (STATIONS.len() + 1) / 2;
    GRID_TOP_Y + (rows as i32) * (CARD_H + CARD_GAP) + 28
}

pub fn station_card_rect(index: usize, scroll: i32) -> Rect {
    let col = (index % 2) as i32;
    let row = (index / 2) as i32;
    let x0 = 24 + col * (CARD_W + CARD_GAP);
    let y0 = CONTENT_TOP + GRID_TOP_Y + row * (CARD_H + CARD_GAP) - scroll;
    Rect::new(x0, y0, x0 + CARD_W, y0 + CARD_H)
}

pub fn fav_hero_rect(scroll: i32) -> Rect {
    let y0 = CONTENT_TOP + FAV_HERO_Y - scroll;
    Rect::new(24, y0, 696, y0 + FAV_HERO_H)
}

pub fn fav_hero_play_rect(scroll: i32) -> Rect {
    let r = fav_hero_rect(scroll);
    Rect::new(r.x1 - 156, r.y0 + 96, r.x1 - 22, r.y1 - 22)
}

pub fn fav_hero_sync_rect(scroll: i32) -> Rect {
    let r = fav_hero_rect(scroll);
    Rect::new(r.x1 - 314, r.y0 + 96, r.x1 - 168, r.y1 - 22)
}

pub fn all_songs_rect(scroll: i32) -> Rect {
    let y0 = CONTENT_TOP + ALL_ROW_Y - scroll;
    Rect::new(24, y0, 696, y0 + ALL_ROW_H)
}

pub fn playlist_row_rect(idx: usize, scroll: i32) -> Rect {
    let y0 = PL_LIST_TOP + (idx as i32) * PL_ROW_H - scroll;
    Rect::new(24, y0, 696, y0 + PL_ROW_H - 6)
}

pub fn playlist_heart_rect(row: Rect) -> Rect {
    Rect::new(row.x1 - 82, row.y0 + 10, row.x1 - 4, row.y1 - 10)
}

pub fn draw(c: &mut Canvas, f: &Fonts, s: &UiState) {
    let t = &s.theme;
    c.reset_clip();
    c.fill(c.bounds(), t.surface);

    match s.view {
        View::Stations => draw_stations(c, f, s),
        View::Playlist(kind) => draw_playlist(c, f, s, kind),
        View::Generate => draw_generate(c, f, s),
        View::NowPlaying => {
            draw_now_playing(c, f, s);
            return;
        }
    }

    if has_mini_player(s) {
        draw_mini_player(c, f, s);
    }
    if let Some(kb) = s.keyboard {
        kb.draw(c, f);
    } else {
        draw_nav(c, f, s);
    }
}

fn draw_header(c: &mut Canvas, f: &Fonts, s: &UiState, left_label: &str, title: &str, show_search: bool) {
    let t = &s.theme;
    c.fill(Rect::new(0, 0, W as i32, CONTENT_TOP), t.surface);
    style::outline(c, HOME_BTN, 20.0, t.border, t.surface);
    let lf = f.medium(22.0);
    lf.centered(c, left_label, HOME_BTN.x0, HOME_BTN.x1, HOME_BTN.y0 + 42, t.ink);

    let tf = f.bold(34.0);
    let max_w = if show_search { 386 } else { 446 };
    tf.draw(c, &tf.fit(title, max_w), 156, 122, t.ink);

    // Subtle link indicator dot + label under title
    let (dot_col, link_txt) = match s.link {
        LinkMode::Lan => (t.ok, "Mac Wi-Fi"),
        LinkMode::Relay => (t.ink, "Mac Relay"),
        LinkMode::Offline => (t.muted, "Offline"),
    };
    c.circle(164.0, 146.0, 5.5, dot_col);
    let sf = f.regular(19.0);
    let sub = if !s.sync_msg.is_empty() { s.sync_msg } else { link_txt };
    sf.draw(c, &sf.fit(sub, max_w - 18), 178, 153, t.muted);

    // Theme toggle button
    style::outline(c, THEME_BTN, 18.0, t.border, t.surface);
    style::theme_icon(
        c,
        (THEME_BTN.x0 + THEME_BTN.x1) as f32 * 0.5,
        (THEME_BTN.y0 + THEME_BTN.y1) as f32 * 0.5,
        t.dark,
        t.ink,
        t.surface,
    );

    if show_search {
        style::outline(c, SEARCH_BTN, 18.0, t.border, t.surface);
        style::search_icon(
            c,
            (SEARCH_BTN.x0 + SEARCH_BTN.x1) as f32 * 0.5,
            (SEARCH_BTN.y0 + SEARCH_BTN.y1) as f32 * 0.5,
            t.ink,
        );
    }
    c.fill(Rect::new(24, CONTENT_TOP - 2, W as i32 - 24, CONTENT_TOP), t.line);
}

fn draw_scrollbar(c: &mut Canvas, top: i32, bottom: i32, scroll: f32, max_scroll: f32, t: &Theme) {
    if max_scroll <= 1.0 {
        return;
    }
    let track_h = (bottom - top - 24).max(40) as f32;
    let thumb_h = (track_h * (track_h / (track_h + max_scroll))).clamp(44.0, track_h * 0.55);
    let frac = (scroll / max_scroll).clamp(0.0, 1.0);
    let y0 = top + 12 + (frac * (track_h - thumb_h)) as i32;
    c.round_rect(Rect::new(W as i32 - 12, y0, W as i32 - 5, y0 + thumb_h as i32), 3.5, t.border);
}

fn draw_stations(c: &mut Canvas, f: &Fonts, s: &UiState) {
    let t = &s.theme;
    let bottom = list_bottom(has_mini_player(s), false);
    let sc = s.scroll.round() as i32;

    c.set_clip(Rect::new(0, CONTENT_TOP, W as i32, bottom));

    // 1. Favorites Hero Card (bold inverted signature card!)
    let hero = fav_hero_rect(sc);
    if hero.y1 > CONTENT_TOP && hero.y0 < bottom {
        c.round_rect(hero, 24.0, t.active_bg);
        style::heart(c, (hero.x0 + 54) as f32, (hero.y0 + 56) as f32, 22.0, true, t.active_fg, t.active_bg);
        f.bold(38.0).draw(c, "Favorites", hero.x0 + 92, hero.y0 + 68, t.active_fg);

        let fav_total = s.tracks.iter().filter(|tr| tr.favorite).count();
        let fav_local = s.tracks.iter().filter(|tr| tr.favorite && s.local_ids.contains(&tr.id)).count();
        let sub = if fav_total == 0 {
            "Connecting to your Mac…".to_string()
        } else if fav_local == fav_total {
            format!("{fav_total} songs · All on Violet")
        } else {
            format!("{fav_total} songs · {fav_local} on Violet")
        };
        f.regular(23.0).draw(c, &sub, hero.x0 + 30, hero.y0 + 132, t.active_fg);

        // Save All pill (when uncached favorites exist)
        if fav_total > fav_local {
            let sr = fav_hero_sync_rect(sc);
            style::outline(c, sr, 18.0, t.active_fg, t.active_bg);
            f.medium(22.0).centered(c, "Save All", sr.x0, sr.x1, sr.y0 + 37, t.active_fg);
        }

        // Play pill
        let pr = fav_hero_play_rect(sc);
        c.round_rect(pr, 18.0, t.active_fg);
        style::play_icon(c, (pr.x0 + 36) as f32, (pr.y0 + pr.y1) as f32 * 0.5, 11.0, t.active_bg);
        f.bold(23.0).draw(c, "Play", pr.x0 + 58, pr.y0 + 37, t.active_bg);
    }

    // 2. All Songs quick row
    let all_r = all_songs_rect(sc);
    if all_r.y1 > CONTENT_TOP && all_r.y0 < bottom {
        style::outline(c, all_r, 20.0, t.border, t.card);
        f.bold(27.0).draw(c, "All Songs", all_r.x0 + 26, all_r.y0 + 52, t.ink);
        let total = s.tracks.len();
        let local = s.local_ids.len();
        let meta = format!("{total} tracks · {local} on Violet  ›");
        let mf = f.regular(22.0);
        mf.draw(c, &meta, all_r.x1 - 24 - mf.width(&meta), all_r.y0 + 51, t.muted);
    }

    // Section heading
    let sec_y = CONTENT_TOP + GRID_TOP_Y - 18 - sc;
    if sec_y > CONTENT_TOP - 30 && sec_y < bottom + 30 {
        f.bold(26.0).draw(c, "STATIONS", 26, sec_y, t.muted);
    }

    // 3. 2-Column Station Cards Grid
    for (i, &name) in STATIONS.iter().enumerate() {
        let r = station_card_rect(i, sc);
        if r.y1 < CONTENT_TOP || r.y0 > bottom {
            continue;
        }
        style::outline(c, r, 22.0, t.border, t.card);
        style::station_emblem(c, i, (r.x0 + 48) as f32, (r.y0 + 52) as f32, 24.0, t.ink, t.card);

        let count = s.tracks.iter().filter(|tr| tr.station == name).count();
        let unplayed = s.tracks.iter().filter(|tr| tr.station == name && !tr.played).count();

        if unplayed > 0 {
            let badge = Rect::new(r.x1 - 80, r.y0 + 16, r.x1 - 16, r.y0 + 48);
            c.round_rect(badge, 14.0, t.active_bg);
            f.bold(17.0).centered(c, "NEW", badge.x0, badge.x1, badge.y0 + 22, t.active_fg);
        }

        let nf = f.bold(25.0);
        nf.draw(c, &nf.fit(name, r.width() - 36), r.x0 + 20, r.y1 - 48, t.ink);
        let cf = f.regular(20.0);
        let sub = if count == 1 {
            "1 song".to_string()
        } else {
            format!("{count} songs")
        };
        cf.draw(c, &sub, r.x0 + 20, r.y1 - 18, t.muted);
    }

    draw_scrollbar(c, CONTENT_TOP, bottom, s.scroll, s.max_scroll, t);
    c.reset_clip();

    draw_header(c, f, s, "‹ Home", "Locomo Music", true);
}

fn draw_playlist(c: &mut Canvas, f: &Fonts, s: &UiState, kind: &PlaylistKind) {
    let t = &s.theme;
    let bottom = list_bottom(has_mini_player(s), s.keyboard.is_some());
    let sc = s.scroll.round() as i32;

    c.set_clip(Rect::new(0, PL_LIST_TOP, W as i32, bottom));

    if s.filtered.is_empty() {
        let msg = if s.tracks.is_empty() {
            "Syncing library from your Mac…"
        } else if !s.query.is_empty() {
            "No matching songs."
        } else {
            "No songs here yet. Tap + Generate!"
        };
        f.regular(26.0).centered(c, msg, 36, W as i32 - 36, PL_LIST_TOP + 120, t.muted);
    } else {
        let first = ((sc - 20).max(0) / PL_ROW_H) as usize;
        let visible = ((bottom - PL_LIST_TOP) / PL_ROW_H + 3) as usize;
        let end = (first + visible).min(s.filtered.len());

        for idx in first..end {
            let ti = s.filtered[idx];
            let tr = &s.tracks[ti];
            let r = playlist_row_rect(idx, sc);
            if r.y1 < PL_LIST_TOP || r.y0 > bottom {
                continue;
            }
            let is_active = s.current_track.is_some_and(|ct| ct.id == tr.id);
            let is_dl = s.downloading_id == Some(tr.id.as_str());
            let is_cached = s.local_ids.contains(&tr.id);

            let row_bg = if is_active { t.card_alt } else { t.surface };
            if is_active {
                c.round_rect(r, 18.0, row_bg);
            }
            c.fill(Rect::new(r.x0 + 10, r.y1 + 2, r.x1 - 10, r.y1 + 4), t.line);

            // Left play/eq indicator
            let icx = r.x0 + 38;
            let icy = (r.y0 + r.y1) / 2;
            if is_active {
                style::eq_bars(c, icx, icy, s.eq_phase, s.is_playing, t.ink);
            } else {
                c.ring(icx as f32, icy as f32, 22.0, 2.0, t.border);
                style::play_icon(c, (icx + 2) as f32, icy as f32, 9.0, t.ink);
                if !tr.played {
                    c.circle((r.x0 + 10) as f32, icy as f32, 4.5, t.ink);
                }
            }

            // Title & subtitle
            let title_x = r.x0 + 78;
            let title_w = r.width() - 170;
            let tf = if is_active { f.bold(27.0) } else { f.medium(27.0) };
            tf.draw(c, &tf.fit(&tr.title, title_w), title_x, r.y0 + 44, t.ink);

            let dur = fmt_time(tr.duration_ms);
            let status_tag = if is_dl {
                "Downloading…"
            } else if is_cached {
                "On Violet"
            } else {
                "Mac"
            };
            let sub = match kind {
                PlaylistKind::Station(_) => format!("{dur}  ·  {status_tag}"),
                _ => format!("{}  ·  {dur}  ·  {status_tag}", tr.station),
            };
            let sf = f.regular(21.0);
            sf.draw(c, &sf.fit(&sub, title_w), title_x, r.y0 + 80, if is_dl { t.ink } else { t.muted });

            // Heart button
            let hr = playlist_heart_rect(r);
            style::heart(
                c,
                (hr.x0 + hr.x1) as f32 * 0.5,
                (hr.y0 + hr.y1) as f32 * 0.5,
                14.0,
                tr.favorite,
                if tr.favorite { t.ink } else { t.border },
                row_bg,
            );
        }
    }

    draw_scrollbar(c, PL_LIST_TOP, bottom, s.scroll, s.max_scroll, t);
    c.reset_clip();

    // Sticky top action bar
    c.fill(Rect::new(0, CONTENT_TOP, W as i32, PL_LIST_TOP), t.surface);
    if s.search_active {
        style::outline(c, SEARCH_BAR, 18.0, t.ink, t.card);
        let q = if s.query.is_empty() { "Type to filter songs…" } else { s.query };
        let qf = f.medium(24.0);
        qf.draw(
            c,
            &qf.fit(q, SEARCH_BAR.width() - 32),
            SEARCH_BAR.x0 + 18,
            SEARCH_BAR.y0 + 44,
            if s.query.is_empty() { t.muted } else { t.ink },
        );
        c.round_rect(SEARCH_DONE, 18.0, t.active_bg);
        f.bold(23.0).centered(c, "Done", SEARCH_DONE.x0, SEARCH_DONE.x1, SEARCH_DONE.y0 + 44, t.active_fg);
    } else {
        // Play button
        c.round_rect(PL_PLAY_BTN, 20.0, t.active_bg);
        style::play_icon(c, (PL_PLAY_BTN.x0 + 44) as f32, (PL_PLAY_BTN.y0 + PL_PLAY_BTN.y1) as f32 * 0.5, 11.0, t.active_fg);
        f.bold(24.0).draw(c, "Play", PL_PLAY_BTN.x0 + 68, PL_PLAY_BTN.y0 + 44, t.active_fg);

        // Shuffle button
        style::pill(c, PL_SHUFFLE_BTN, 20.0, s.shuffle, t);
        f.bold(23.0).centered(
            c,
            if s.shuffle { "Shuffle On" } else { "Shuffle" },
            PL_SHUFFLE_BTN.x0,
            PL_SHUFFLE_BTN.x1,
            PL_SHUFFLE_BTN.y0 + 44,
            if s.shuffle { t.active_fg } else { t.ink },
        );

        // Right action: "Save All" for Favorites, "+ Generate" for Station, "Refresh" for All Songs
        let right_label = match kind {
            PlaylistKind::Favorites => "Save All",
            PlaylistKind::Station(_) => "+ Generate",
            PlaylistKind::Tape(..) | PlaylistKind::Genre(_) | PlaylistKind::AllSongs => "Refresh",
        };
        style::outline(c, PL_ACTION_BTN, 20.0, t.border, t.card);
        f.bold(23.0).centered(c, right_label, PL_ACTION_BTN.x0, PL_ACTION_BTN.x1, PL_ACTION_BTN.y0 + 44, t.ink);
    }
    c.fill(Rect::new(24, PL_LIST_TOP - 2, W as i32 - 24, PL_LIST_TOP), t.line);

    let title = format!("{} ({})", kind.title(), s.filtered.len());
    draw_header(c, f, s, "‹ Back", &title, true);
}

fn draw_generate(c: &mut Canvas, f: &Fonts, s: &UiState) {
    let t = &s.theme;
    let bottom = list_bottom(has_mini_player(s), false);

    if let Some(picker) = s.gen_picker {
        let sc = s.picker_scroll.round() as i32;
        c.set_clip(Rect::new(0, CONTENT_TOP, W as i32, bottom));
        let count = if picker == Picker::Station { STATIONS.len() } else { LENGTHS.len() };
        for i in 0..count {
            let y0 = CONTENT_TOP + 16 + (i as i32) * 98 - sc;
            let r = Rect::new(24, y0, 696, y0 + 86);
            if r.y1 < CONTENT_TOP || r.y0 > bottom {
                continue;
            }
            let selected = if picker == Picker::Station { s.gen_station == i } else { s.gen_length == i };
            let label = if picker == Picker::Station {
                STATIONS[i].to_string()
            } else {
                length_label(LENGTHS[i])
            };
            style::pill(c, r, 18.0, selected, t);
            f.medium(26.0).draw(c, &label, r.x0 + 26, r.y0 + 52, if selected { t.active_fg } else { t.ink });
        }
        draw_scrollbar(c, CONTENT_TOP, bottom, s.picker_scroll, s.max_scroll, t);
        c.reset_clip();
        let hdr = if picker == Picker::Station { "Choose Station" } else { "Song Length" };
        draw_header(c, f, s, "‹ Back", hdr, false);
        return;
    }

    f.regular(24.0).draw(c, "Generates on your Mac's Locomo Music & saves to Violet.", 26, 174, t.muted);

    for (i, title) in ["One Song", "Continuous", "Overnight"].iter().enumerate() {
        style::pill(c, GEN_MODES[i], 18.0, s.gen_mode == i, t);
        f.bold(23.0).centered(
            c,
            title,
            GEN_MODES[i].x0,
            GEN_MODES[i].x1,
            GEN_MODES[i].y0 + 48,
            if s.gen_mode == i { t.active_fg } else { t.ink },
        );
    }

    if s.gen_mode == 2 {
        let info = Rect::new(24, 340, 696, 520);
        style::outline(c, info, 22.0, t.border, t.card);
        f.bold(28.0).draw(c, "Overnight Batch on Mac", info.x0 + 28, info.y0 + 60, t.ink);
        f.regular(23.0).draw(c, "Creates 5 new songs per station while", info.x0 + 28, info.y0 + 106, t.muted);
        f.regular(23.0).draw(c, "your Mac is idle and plugged in.", info.x0 + 28, info.y0 + 140, t.muted);
    } else {
        f.bold(21.0).draw(c, "STATION", 28, 344, t.muted);
        style::outline(c, GEN_STATION, 20.0, t.border, t.card);
        f.bold(28.0).draw(c, STATIONS[s.gen_station], GEN_STATION.x0 + 24, GEN_STATION.y0 + 62, t.ink);
        f.bold(28.0).draw(c, "›", GEN_STATION.x1 - 36, GEN_STATION.y0 + 62, t.muted);

        f.bold(21.0).draw(c, "SONG LENGTH", 28, 510, t.muted);
        style::outline(c, GEN_LENGTH, 20.0, t.border, t.card);
        f.bold(28.0).draw(c, &length_label(LENGTHS[s.gen_length]), GEN_LENGTH.x0 + 24, GEN_LENGTH.y0 + 62, t.ink);
        f.bold(28.0).draw(c, "›", GEN_LENGTH.x1 - 36, GEN_LENGTH.y0 + 62, t.muted);

        if s.gen_mode == 1 {
            f.bold(21.0).draw(c, "AUTOMATIC SONGS", 28, 676, t.muted);
            for (i, lbl) in ["−10", "−1", "+1", "+10"].iter().enumerate() {
                style::outline(c, GEN_COUNT[i], 18.0, t.border, t.card);
                f.bold(24.0).centered(c, lbl, GEN_COUNT[i].x0, GEN_COUNT[i].x1, GEN_COUNT[i].y0 + 50, t.ink);
            }
            f.bold(40.0).centered(c, &s.gen_count.to_string(), 274, 446, 748, t.ink);
        }
    }

    let submit_label = match s.gen_mode {
        0 => "Make a Song on Mac",
        1 => "Start Continuous Generation",
        _ => "Arm Overnight Batch",
    };
    c.round_rect(GEN_SUBMIT, 24.0, t.active_bg);
    f.bold(28.0).centered(c, submit_label, GEN_SUBMIT.x0, GEN_SUBMIT.x1, GEN_SUBMIT.y0 + 60, t.active_fg);

    if s.gen_mode != 0 {
        style::outline(c, GEN_STOP, 20.0, t.danger, t.surface);
        let stop_lbl = if s.gen_mode == 1 { "Stop Generation on Mac" } else { "Disarm Overnight Batch" };
        f.bold(24.0).centered(c, stop_lbl, GEN_STOP.x0, GEN_STOP.x1, GEN_STOP.y0 + 50, t.danger);
    }

    // Live Mac status card
    let st_box = Rect::new(24, 1076, 696, 1210);
    style::outline(c, st_box, 20.0, t.line, t.card);
    f.bold(20.0).draw(c, "MAC STATUS", st_box.x0 + 22, st_box.y0 + 38, t.muted);
    let msg = if s.mac_status.is_empty() {
        "Ready — your Mac's Locomo Music is standing by."
    } else {
        s.mac_status
    };
    let mf = f.regular(23.0);
    mf.draw(c, &mf.fit(msg, st_box.width() - 44), st_box.x0 + 22, st_box.y0 + 82, t.ink);

    draw_header(c, f, s, "‹ Home", "Mac Studio", false);
}

fn draw_mini_player(c: &mut Canvas, f: &Fonts, s: &UiState) {
    let t = &s.theme;
    let r = MINI_BAR;
    c.round_rect(r, 22.0, t.active_bg);

    // Progress hairline along top inside mini-player
    if let Some(tr) = s.current_track {
        let frac = if tr.duration_ms > 0 {
            (s.pos_ms as f32 / tr.duration_ms as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pw = ((r.width() - 44) as f32 * frac) as i32;
        if pw > 2 {
            c.fill(Rect::new(r.x0 + 22, r.y0 + 4, r.x0 + 22 + pw, r.y0 + 8), t.active_fg);
        }
    }

    let (title, sub, fav) = if let Some(tr) = s.current_track {
        let st = if s.downloading_id.is_some() {
            "Downloading…".to_string()
        } else {
            tr.station.clone()
        };
        (tr.title.as_str(), st, tr.favorite)
    } else {
        ("Downloading track…", "Saving to Violet".to_string(), false)
    };

    let tf = f.bold(25.0);
    tf.draw(c, &tf.fit(title, 446), r.x0 + 24, r.y0 + 46, t.active_fg);
    let sf = f.regular(20.0);
    sf.draw(c, &sf.fit(&sub, 446), r.x0 + 24, r.y0 + 80, t.active_fg);

    // Heart
    style::heart(
        c,
        (MINI_HEART.x0 + MINI_HEART.x1) as f32 * 0.5,
        (MINI_HEART.y0 + MINI_HEART.y1) as f32 * 0.5,
        14.0,
        fav,
        t.active_fg,
        t.active_bg,
    );
    // Play / Pause
    let pcx = (MINI_PLAY.x0 + MINI_PLAY.x1) as f32 * 0.5;
    let pcy = (MINI_PLAY.y0 + MINI_PLAY.y1) as f32 * 0.5;
    if s.is_playing {
        style::pause_icon(c, pcx, pcy, 15.0, t.active_fg);
    } else {
        style::play_icon(c, pcx + 2.0, pcy, 15.0, t.active_fg);
    }
    // Next
    style::next_icon(
        c,
        (MINI_NEXT.x0 + MINI_NEXT.x1) as f32 * 0.5,
        (MINI_NEXT.y0 + MINI_NEXT.y1) as f32 * 0.5,
        14.0,
        t.active_fg,
    );
}

fn draw_nav(c: &mut Canvas, f: &Fonts, s: &UiState) {
    let t = &s.theme;
    c.fill(Rect::new(0, NAV_TOP, W as i32, H as i32), t.surface);
    c.fill(Rect::new(24, NAV_TOP, W as i32 - 24, NAV_TOP + 2), t.line);
    let active_tab = match s.view {
        View::Stations | View::Playlist(_) => 0,
        View::Generate => 1,
        View::NowPlaying => 2,
    };
    for (i, label) in ["Stations", "Generate", "Playing"].iter().enumerate() {
        style::pill(c, NAV_TABS[i], 20.0, active_tab == i, t);
        f.bold(24.0).centered(
            c,
            label,
            NAV_TABS[i].x0,
            NAV_TABS[i].x1,
            NAV_TABS[i].y0 + 48,
            if active_tab == i { t.active_fg } else { t.ink },
        );
    }
}

fn draw_now_playing(c: &mut Canvas, f: &Fonts, s: &UiState) {
    let t = &s.theme;

    // Header
    style::outline(c, NP_COLLAPSE, 20.0, t.border, t.surface);
    f.medium(22.0).centered(c, "⌄ Back", NP_COLLAPSE.x0, NP_COLLAPSE.x1, NP_COLLAPSE.y0 + 42, t.ink);

    let station_hdr = s.current_track.map(|tr| tr.station.as_str()).unwrap_or("Locomo Music");
    f.bold(22.0).centered(c, "NOW PLAYING", 160, 550, 62, t.muted);
    let sf = f.medium(24.0);
    sf.centered(c, &sf.fit(station_hdr, 380), 160, 550, 94, t.ink);

    style::outline(c, THEME_BTN, 18.0, t.border, t.surface);
    style::theme_icon(
        c,
        (THEME_BTN.x0 + THEME_BTN.x1) as f32 * 0.5,
        (THEME_BTN.y0 + THEME_BTN.y1) as f32 * 0.5,
        t.dark,
        t.ink,
        t.surface,
    );

    // Centerpiece: Large spinning Locomo vinyl record
    style::record(c, 360.0, 420.0, 232.0, s.vinyl_angle, t);

    // 16-band live spectrum visualizer
    let spec_y = 816;
    let bar_w = 28;
    let gap = 12;
    let total_w = BANDS as i32 * bar_w + (BANDS as i32 - 1) * gap;
    let x_start = (W as i32 - total_w) / 2;
    for i in 0..BANDS {
        let h = ((s.bands[i] * 116.0) as i32).max(8);
        let x0 = x_start + i as i32 * (bar_w + gap);
        c.round_rect(Rect::new(x0, spec_y - h, x0 + bar_w, spec_y), 6.0, t.ink);
    }

    // Track title, subtitle & Heart toggle
    if let Some(tr) = s.current_track {
        let tf = f.bold(38.0);
        tf.draw(c, &tf.fit(&tr.title, 560), 36, 906, t.ink);
        let cached_txt = if s.local_ids.contains(&tr.id) { "Saved on Violet" } else { "Downloading…" };
        let sub = format!("{}  ·  {}", tr.station, cached_txt);
        f.regular(24.0).draw(c, &sub, 36, 946, t.muted);

        style::heart(
            c,
            (NP_HEART.x0 + NP_HEART.x1) as f32 * 0.5,
            (NP_HEART.y0 + NP_HEART.y1) as f32 * 0.5,
            20.0,
            tr.favorite,
            if tr.favorite { t.ink } else { t.border },
            t.surface,
        );
    } else {
        f.bold(36.0).centered(c, "Nothing Playing", 36, W as i32 - 36, 906, t.ink);
        f.regular(24.0).centered(c, "Pick a song from Favorites or a Station", 36, W as i32 - 36, 948, t.muted);
    }

    // Progress bar & timestamps
    let dur_ms = s.current_track.map(|tr| tr.duration_ms).unwrap_or(0);
    let frac = if dur_ms > 0 { (s.pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0) } else { 0.0 };
    let bar = Rect::new(36, 996, W as i32 - 36, 1008);
    c.round_rect(bar, 6.0, t.line);
    let fill_w = (bar.width() as f32 * frac) as i32;
    if fill_w > 4 {
        c.round_rect(Rect::new(bar.x0, bar.y0, bar.x0 + fill_w, bar.y1), 6.0, t.ink);
    }
    c.circle((bar.x0 + fill_w) as f32, (bar.y0 + bar.y1) as f32 * 0.5, 11.0, t.ink);

    let elapsed = fmt_time(s.pos_ms);
    let total = fmt_time(dur_ms);
    let tf = f.regular(22.0);
    tf.draw(c, &elapsed, bar.x0, 1044, t.muted);
    tf.draw(c, &total, bar.x1 - tf.width(&total), 1044, t.muted);

    // Transport controls
    style::pill(c, NP_SHUFFLE, 20.0, s.shuffle, t);
    f.bold(20.0).centered(c, "SHF", NP_SHUFFLE.x0, NP_SHUFFLE.x1, NP_SHUFFLE.y0 + 58, if s.shuffle { t.active_fg } else { t.ink });

    style::outline(c, NP_PREV, 24.0, t.border, t.card);
    style::prev_icon(c, (NP_PREV.x0 + NP_PREV.x1) as f32 * 0.5, (NP_PREV.y0 + NP_PREV.y1) as f32 * 0.5, 22.0, t.ink);

    c.circle(360.0, 1160.0, 74.0, t.active_bg);
    if s.is_playing {
        style::pause_icon(c, 360.0, 1160.0, 28.0, t.active_fg);
    } else {
        style::play_icon(c, 365.0, 1160.0, 28.0, t.active_fg);
    }

    style::outline(c, NP_NEXT, 24.0, t.border, t.card);
    style::next_icon(c, (NP_NEXT.x0 + NP_NEXT.x1) as f32 * 0.5, (NP_NEXT.y0 + NP_NEXT.y1) as f32 * 0.5, 22.0, t.ink);

    let rep_active = s.repeat > 0;
    let rep_lbl = match s.repeat {
        2 => "REP 1",
        1 => "REP",
        _ => "REP",
    };
    style::pill(c, NP_REPEAT, 20.0, rep_active, t);
    f.bold(20.0).centered(c, rep_lbl, NP_REPEAT.x0, NP_REPEAT.x1, NP_REPEAT.y0 + 58, if rep_active { t.active_fg } else { t.ink });

    // Volume bar (0..15)
    style::outline(c, NP_VOL_MINUS, 18.0, t.border, t.card);
    f.bold(30.0).centered(c, "−", NP_VOL_MINUS.x0, NP_VOL_MINUS.x1, NP_VOL_MINUS.y0 + 46, t.ink);

    let vtrack = Rect::new(NP_VOL_BAR.x0, 1326, NP_VOL_BAR.x1, 1338);
    c.round_rect(vtrack, 6.0, t.line);
    let vfill = (vtrack.width() as f32 * (s.volume as f32 / 15.0).clamp(0.0, 1.0)) as i32;
    if vfill > 4 {
        c.round_rect(Rect::new(vtrack.x0, vtrack.y0, vtrack.x0 + vfill, vtrack.y1), 6.0, t.ink);
    }
    c.circle((vtrack.x0 + vfill) as f32, 1332.0, 13.0, t.ink);

    style::outline(c, NP_VOL_PLUS, 18.0, t.border, t.card);
    f.bold(30.0).centered(c, "+", NP_VOL_PLUS.x0, NP_VOL_PLUS.x1, NP_VOL_PLUS.y0 + 46, t.ink);

    // Sync / status footer
    if !s.sync_msg.is_empty() {
        f.regular(22.0).centered(c, s.sync_msg, 36, W as i32 - 36, 1438, t.muted);
    }
}
