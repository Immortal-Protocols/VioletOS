//! (9 Dec) The Browser in Studio: Ladybird's chrome as the design draws it (faceplate 93a3fda
//! os/apps/browser.js, os/looks.css `.bw-*`, interactions.browser; the reference pictures
//! handoff/screens/owner-browser and owner-browser-page). Ladybird still paints the page; this is
//! what stands round it.
//!
//! The start page is a first page like the others: the name, the field "Search or type an address"
//! under it, Favourites as one card of four (a letter on a white tile, the site's name under it),
//! Recent as rows of the list's size (the pages last opened, from Ladybird's own history). A page
//! fills the screen; its foot is one bar, as every foot is (12 from the sides and the bottom): the
//! round back key, the address (the site's host with its lock, in the middle), the round reload
//! key, 4 apart, with the iPhone's soft edge over it.
//!
//! Every length is a logical point (360 × 800) measured on the reference; the canvas is in device
//! pixels (× SCALE).
use violet::faceplate::{self as fp, studio as st, Style, Typography};
use violet::{Canvas, Color, Rect};

// ---------------------------------------------------------------- interactions.browser

/// The bar: round keys 52, the address between them 52 high (corner 19), 4 apart.
pub const BAR: f32 = 52.0;
pub const ROUND: f32 = 52.0;
const ADDRESS_CORNER: f32 = 19.0;
const BAR_GAP: f32 = 4.0;

// ---------------------------------------------------------------- the start page

/// The page and the foot stand 12 in from the screen's sides (fp::studio::FOOT_SIDE).
pub const SIDE: f32 = st::FOOT_SIDE;
pub const WIDE: f32 = 360.0 - 2.0 * SIDE;
/// The name's line top (interactions.studioTitle), 17/22; the field 24 under it.
pub const NAME_TOP: f32 = 60.0;
pub const FIELD_TOP: f32 = NAME_TOP + 22.0 + 24.0;
pub const FIELD: f32 = 52.0;
const FIELD_CORNER: f32 = 19.0;
/// The magnifier 18 in, 20 across; the words 12 after it (and the input's own 2).
const MAG_IN: f32 = 18.0;
const MAG: f32 = 20.0;
const WORDS_IN: f32 = MAG_IN + MAG + 12.0 + 2.0;
/// A group's name: 28 over it, 8 under it, 20 in from the card's side.
const GROUP_OVER: f32 = 28.0;
const GROUP_UNDER: f32 = 8.0;
const GROUP_IN: f32 = 20.0;
pub const FAVS_GROUP_TOP: f32 = FIELD_TOP + FIELD + GROUP_OVER;
pub const FAVS_TOP: f32 = FAVS_GROUP_TOP + 20.0 + GROUP_UNDER;
/// The card of favourites: 18 over and 14 under its four, 8 at its sides, corner 23; each a
/// button with 4 round it: the letter's white tile 52 (corner 16), the name 10 under it.
const FAVS_PAD: (f32, f32, f32) = (18.0, 14.0, 8.0);
const FAV_PAD: f32 = 4.0;
const TILE: f32 = 52.0;
const TILE_CORNER: f32 = 16.0;
const TILE_UNDER: f32 = 10.0;
pub const FAVS_H: f32 = FAVS_PAD.0 + FAV_PAD + TILE + TILE_UNDER + 20.0 + FAV_PAD + FAVS_PAD.1;
pub const RECENT_GROUP_TOP: f32 = FAVS_TOP + FAVS_H + GROUP_OVER;
pub const ROWS_TOP: f32 = RECENT_GROUP_TOP + 20.0 + GROUP_UNDER;
/// Recent: rows 64 (corner 23) 4 apart; their words 20 in, the chevron 22 from their end.
pub const ROW: f32 = 64.0;
const ROW_GAP: f32 = 4.0;
const ROW_IN: f32 = 20.0;
const ROW_END: f32 = 22.0;
const CHEVRON: (f32, f32) = (10.0, 16.0);
/// At most this many recent pages: they all stand above the foot, nothing scrolls.
pub const RECENT: usize = 5;

/// A pressed favourite's grey, and a row's or key's.
const FAV_PRESSED: Color = 0xFFE4E4E4;
/// The chevron (black at 32 %, on the row's grey).
const CHEVRON_INK: Color = 0x52000000;
/// The magnifier (black at 56 %).
const MAG_INK: Color = 0x8F000000;

pub const PLACEHOLDER: &str = "Search or type an address";

// ---------------------------------------------------------------- type

/// The page's one size: 14/20 (the reference's -0.112 px on its variable Inter: -0.008 em here).
pub fn body() -> Style {
    Style { mono: false, size: 14.0, line: 20.0, weight: 400, tracking_em: -0.008, uppercase: false }
}
/// The name: 17/22 ("Browser" 64.6 wide, as the reference's).
pub fn name_style() -> Style {
    Style { size: 17.0, line: 22.0, tracking_em: -0.019, ..body() }
}
/// The field's words: 15/20.
pub fn field_style() -> Style {
    Style { size: 15.0, line: 20.0, tracking_em: -0.0075, ..body() }
}
/// A favourite's letter: the thin figures' face at 24.
pub fn letter_style() -> Style {
    Style { size: 24.0, line: 24.0, weight: 300, tracking_em: -0.0047, ..body() }
}

// ---------------------------------------------------------------- what the page shows

/// A favourite: its name and where it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Fav {
    pub name: String,
    pub url: String,
}

/// The four favourites (the design's: Wikipedia, Ladybird, Violet and the weather), each a real
/// address Ladybird can open.
pub fn favourites() -> Vec<Fav> {
    [
        ("Wikipedia", "https://en.m.wikipedia.org/"),
        ("Ladybird", "https://ladybird.org/"),
        ("Violet", "https://github.com/Immortal-Protocols/VioletOS"),
        ("Weather", "https://wttr.in/"),
    ]
    .iter()
    .map(|(n, u)| Fav { name: n.to_string(), url: u.to_string() })
    .collect()
}

/// A page opened before: its title, its host, its address.
#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    pub title: String,
    pub host: String,
    pub url: String,
}

/// Ladybird's history on the phone: one line a page opened, oldest first, "url<TAB>title".
pub const HISTORY: &str = "/data/ladybird.history";
/// The lines kept.
const KEPT: usize = 200;

/// The pages last opened, newest first, each once, at most `RECENT`.
pub fn recent(history: &str) -> Vec<Visit> {
    let mut out: Vec<Visit> = Vec::new();
    for line in history.lines().rev() {
        let Some((url, title)) = line.split_once('\t') else { continue };
        if url.is_empty() || out.iter().any(|v| v.url == url) {
            continue;
        }
        let host = host_of(url);
        let title = if title.trim().is_empty() { host.clone() } else { title.trim().to_string() };
        out.push(Visit { title, host, url: url.to_string() });
        if out.len() == RECENT {
            break;
        }
    }
    out
}

/// The history with one more page opened (the oldest lines let go past `KEPT`).
pub fn remember(history: &str, url: &str, title: &str) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let mut lines: Vec<&str> = history.lines().filter(|l| !l.is_empty()).collect();
    let line = format!("{}\t{}", clean(url), clean(title));
    lines.push(&line);
    let from = lines.len().saturating_sub(KEPT);
    let mut out = lines[from..].join("\n");
    out.push('\n');
    out
}

/// The host of an address ("https://en.wikipedia.org/wiki/Seed_bank" → "en.wikipedia.org").
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    host.split(':').next().unwrap_or(host).to_string()
}

// ---------------------------------------------------------------- where things stand

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Field,
    Fav(usize),
    Recent(usize),
    Back,
    Address,
    Reload,
}

/// A favourite's button (x, y, w, h): four columns in the card, 4 round each.
pub fn fav_frame(i: usize) -> (f32, f32, f32, f32) {
    let col = (WIDE - 2.0 * FAVS_PAD.2) / 4.0;
    (SIDE + FAVS_PAD.2 + col * i as f32, FAVS_TOP + FAVS_PAD.0, col, FAV_PAD + TILE + TILE_UNDER + 20.0 + FAV_PAD)
}

/// A recent page's row top.
pub fn row_top(i: usize) -> f32 {
    ROWS_TOP + (ROW + ROW_GAP) * i as f32
}

/// What a touch at (x, y) on the start page is on, with `rows` recent rows.
pub fn start_hit(x: f32, y: f32, rows: usize) -> Option<Press> {
    if !(SIDE..360.0 - SIDE).contains(&x) {
        return None;
    }
    if (FIELD_TOP..FIELD_TOP + FIELD).contains(&y) {
        return Some(Press::Field);
    }
    for i in 0..4 {
        let (fx, fy, fw, fh) = fav_frame(i);
        if (fx..fx + fw).contains(&x) && (fy..fy + fh).contains(&y) {
            return Some(Press::Fav(i));
        }
    }
    (0..rows).find(|&i| (row_top(i)..row_top(i) + ROW).contains(&y)).map(Press::Recent)
}

/// The bar's top when the room ends at the bottom edge.
pub const BAR_TOP: f32 = 800.0 - st::FOOT_BOTTOM - BAR;
/// The bar's three parts: back, the address, reload (x, w).
pub fn bar_parts() -> [(f32, f32); 3] {
    let address = WIDE - 2.0 * ROUND - 2.0 * BAR_GAP;
    [(SIDE, ROUND), (SIDE + ROUND + BAR_GAP, address), (360.0 - SIDE - ROUND, ROUND)]
}

/// What a touch at (x, y) on a page's bar is on.
pub fn bar_hit(x: f32, y: f32) -> Option<Press> {
    if y < BAR_TOP - 4.0 {
        return None;
    }
    let [back, address, _] = bar_parts();
    Some(if x < back.0 + back.1 + BAR_GAP / 2.0 {
        Press::Back
    } else if x < address.0 + address.1 + BAR_GAP / 2.0 {
        Press::Address
    } else {
        Press::Reload
    })
}

/// Where Ladybird's page is seen: the whole screen over the bar (device px); its first row
/// stands under the status bar (`INSET`), and what scrolls passes under it.
pub fn page_rect() -> Rect {
    Rect::new(0, 0, violet::W as i32, fp::px(BAR_TOP))
}
/// The status bar's rows over the page's first (device px).
pub const INSET: i32 = 72;

/// The scroll edge over the bar, drawn by the compositor over the page's view `r` each frame it
/// shows it (faceplate 3b48da0 interactions.scrollEdge): the page cannot run on under the bar, so
/// the ground comes in along the foot's profile over the 96 over the view's foot, full there (the
/// span the edge has over the places: 28 over them to the screen's bottom edge).
pub fn edge(c: &mut Canvas, r: Rect) {
    let foot = r.y1 as f32 / fp::SCALE;
    st::foot_edge_between(c, foot - (st::FOOT_EDGE + st::FOOT_BOTTOM + st::PLACES_H), foot, 1.0);
}

// ---------------------------------------------------------------- drawing

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    st::rect(x, y, w, h)
}

/// A drawing of the design's 24 box set at `side` with its top left at (x, y): a polyline.
fn path(cv: &mut Canvas, x: f32, y: f32, side: f32, points: &[(f32, f32)], stroke: f32, ink: Color) {
    let u = side / 24.0;
    let s = fp::SCALE;
    for p in points.windows(2) {
        let (a, b) = (p[0], p[1]);
        cv.line((x + a.0 * u) * s, (y + a.1 * u) * s, (x + b.0 * u) * s, (y + b.1 * u) * s, stroke * u * s, ink);
    }
}

pub struct Start<'a> {
    pub favs: &'a [Fav],
    pub recent: &'a [Visit],
    /// What is typed in the field, while it is typed in.
    pub typed: Option<&'a str>,
    pub pressed: Option<Press>,
}

pub fn start(cv: &mut Canvas, f: &Typography, p: &Start) {
    st::page(cv);
    f.label_mid(cv, name_style(), "Browser", 0.0, 360.0, NAME_TOP, st::INK);
    // the field: the magnifier, then the words
    let typing = p.typed.is_some();
    cv.round_rect(r(SIDE, FIELD_TOP, WIDE, FIELD), FIELD_CORNER * fp::SCALE, if typing || p.pressed == Some(Press::Field) { st::PRESSED } else { st::TILE });
    let (mx, my) = (SIDE + MAG_IN, FIELD_TOP + (FIELD - MAG) / 2.0);
    let (u, s) = (MAG / 24.0, fp::SCALE);
    cv.ring((mx + 10.5 * u) * s, (my + 10.5 * u) * s, 6.5 * u * s, 1.6 * u * s, MAG_INK);
    path(cv, mx, my, MAG, &[(15.5, 15.5), (20.0, 20.0)], 1.6, MAG_INK);
    let (x, top, room) = (SIDE + WORDS_IN, FIELD_TOP + (FIELD - 20.0) / 2.0, WIDE - WORDS_IN - 20.0);
    match p.typed {
        Some(t) => {
            let shown = end_of(f, field_style(), t, room - 4.0);
            let w = if shown.is_empty() { 0.0 } else { f.width(field_style(), &shown) + 1.0 };
            if shown.is_empty() {
                fp::parts::one_line(cv, f, field_style(), PLACEHOLDER, x, top, room, st::SOFT);
            } else {
                f.label(cv, field_style(), &shown, x, top, st::INK);
            }
            cv.fill(r(x + w, FIELD_TOP + 15.0, 1.5, 22.0), st::INK);
        }
        None => {
            fp::parts::one_line(cv, f, field_style(), PLACEHOLDER, x, top, room, st::SOFT);
        }
    }
    // Favourites: one card of four
    fp::parts::one_line(cv, f, body(), "Favourites", SIDE + GROUP_IN, FAVS_GROUP_TOP, WIDE - 2.0 * GROUP_IN, st::FAINT);
    cv.round_rect(r(SIDE, FAVS_TOP, WIDE, FAVS_H), st::ROW_RADIUS * fp::SCALE, st::TILE);
    for (i, fav) in p.favs.iter().take(4).enumerate() {
        let (fx, fy, fw, fh) = fav_frame(i);
        if p.pressed == Some(Press::Fav(i)) {
            cv.round_rect(r(fx, fy, fw, fh), TILE_CORNER * fp::SCALE, FAV_PRESSED);
        }
        let tx = fx + (fw - TILE) / 2.0;
        let ty = fy + FAV_PAD;
        cv.round_rect(r(tx, ty, TILE, TILE), TILE_CORNER * fp::SCALE, st::GROUND);
        let letter: String = fav.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        f.label_mid(cv, letter_style(), &letter, tx, tx + TILE, ty + (TILE - 24.0) / 2.0, st::INK);
        fp::parts::one_line_mid(cv, f, body(), &fav.name, fx + FAV_PAD, fx + fw - FAV_PAD, ty + TILE + TILE_UNDER, st::INK);
    }
    // Recent: rows of the pages last opened
    if !p.recent.is_empty() {
        fp::parts::one_line(cv, f, body(), "Recent", SIDE + GROUP_IN, RECENT_GROUP_TOP, WIDE - 2.0 * GROUP_IN, st::FAINT);
    }
    for (i, v) in p.recent.iter().enumerate() {
        let y = row_top(i);
        cv.round_rect(r(SIDE, y, WIDE, ROW), st::ROW_RADIUS * fp::SCALE, if p.pressed == Some(Press::Recent(i)) { st::PRESSED } else { st::TILE });
        let room = WIDE - ROW_IN - ROW_END - CHEVRON.0 - 14.0;
        let top = y + (ROW - 40.0) / 2.0;
        fp::parts::one_line(cv, f, body(), &v.title, SIDE + ROW_IN, top, room, st::INK);
        fp::parts::one_line(cv, f, body(), &v.host, SIDE + ROW_IN, top + 20.0, room, st::SOFT);
        let (cx, cy) = (SIDE + WIDE - ROW_END - CHEVRON.0, y + (ROW - CHEVRON.1) / 2.0);
        let sc = fp::SCALE;
        let w = 1.6 * sc;
        cv.line((cx + 2.0) * sc, (cy + 2.0) * sc, (cx + 8.0) * sc, (cy + 8.0) * sc, w, CHEVRON_INK);
        cv.line((cx + 8.0) * sc, (cy + 8.0) * sc, (cx + 2.0) * sc, (cy + 14.0) * sc, w, CHEVRON_INK);
    }
}

pub struct Bar<'a> {
    pub host: &'a str,
    pub secure: bool,
    /// Still loading: the address in the soft ink.
    pub loading: bool,
    pub pressed: Option<Press>,
}

/// The foot of a page: the round back key, the address, the round reload key, on the page's white.
pub fn bar(cv: &mut Canvas, f: &Typography, b: &Bar) {
    let top = BAR_TOP;
    cv.fill(r(0.0, top, 360.0, 800.0 - top), st::GROUND);
    let [back, address, reload] = bar_parts();
    let fill = |p: Press| if b.pressed == Some(p) { st::PRESSED } else { st::TILE };
    let s = fp::SCALE;
    // back: a round key, its chevron 22 across
    cv.circle((back.0 + ROUND / 2.0) * s, (top + ROUND / 2.0) * s, ROUND / 2.0 * s, fill(Press::Back));
    let icon = |x0: f32| (x0 + (ROUND - 22.0) / 2.0, top + (ROUND - 22.0) / 2.0);
    let (ix, iy) = icon(back.0);
    path(cv, ix, iy, 22.0, &[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)], 1.6, st::INK);
    // the address: the lock and the host, centred together
    cv.round_rect(r(address.0, top, address.1, BAR), ADDRESS_CORNER * s, fill(Press::Address));
    let style = body();
    let lock = if b.secure { 16.0 + 6.0 } else { 0.0 };
    let room = address.1 - 32.0 - lock;
    let shown = fp::parts::one_line_text(f, style, b.host, room);
    let tw = f.width(style, &shown);
    let left = address.0 + (address.1 - lock - tw) / 2.0;
    if b.secure {
        let (lx, ly, u) = (left, top + (BAR - 16.0) / 2.0, 16.0 / 24.0);
        let ink = st::INK;
        let w = 1.6 * u * s;
        // the body: a rounded rect 11 × 8 at (6.5, 11), corner 2, as a line round it
        let (x0, y0, x1, y1) = ((lx + 6.5 * u) * s, (ly + 11.0 * u) * s, (lx + 17.5 * u) * s, (ly + 19.0 * u) * s);
        outline(cv, (x0, y0, x1, y1), 2.0 * u * s, w, ink);
        // the shackle: up from (9, 11) to 8.5, round over 3, down to (15, 11)
        cv.line((lx + 9.0 * u) * s, (ly + 11.0 * u) * s, (lx + 9.0 * u) * s, (ly + 8.5 * u) * s, w, ink);
        cv.line((lx + 15.0 * u) * s, (ly + 11.0 * u) * s, (lx + 15.0 * u) * s, (ly + 8.5 * u) * s, w, ink);
        cv.arc((lx + 12.0 * u) * s, (ly + 8.5 * u) * s, 3.0 * u * s, w, 0.0, std::f32::consts::PI, ink);
    }
    f.label(cv, style, &shown, left + lock, top + (BAR - 20.0) / 2.0, if b.loading { st::SOFT } else { st::INK });
    // reload: a round key, the arc and its hook 22 across
    cv.circle((reload.0 + ROUND / 2.0) * s, (top + ROUND / 2.0) * s, ROUND / 2.0 * s, fill(Press::Reload));
    let (ix, iy) = icon(reload.0);
    let u = 22.0 / 24.0;
    // the arc from the right round the bottom, the left and the top to the upper right (−45° on the
    // screen): all of the ring but the eighth between the right and the upper right (`arc` takes
    // angles up from the right, within ±π)
    let (acx, acy, ar, aw) = ((ix + 12.0 * u) * s, (iy + 12.0 * u) * s, 6.5 * u * s, 1.6 * u * s);
    cv.arc(acx, acy, ar, aw, std::f32::consts::FRAC_PI_4, std::f32::consts::PI, st::INK);
    cv.arc(acx, acy, ar, aw, -std::f32::consts::PI, 0.0, st::INK);
    path(cv, ix, iy, 22.0, &[(18.5, 5.0), (18.5, 9.0), (14.5, 9.0)], 1.6, st::INK);
}

/// A rounded rect's outline (device px): its four sides and four quarter rings, `width` thick.
fn outline(cv: &mut Canvas, (x0, y0, x1, y1): (f32, f32, f32, f32), radius: f32, width: f32, ink: Color) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = radius;
    cv.line(x0 + r, y0, x1 - r, y0, width, ink);
    cv.line(x0 + r, y1, x1 - r, y1, width, ink);
    cv.line(x0, y0 + r, x0, y1 - r, width, ink);
    cv.line(x1, y0 + r, x1, y1 - r, width, ink);
    cv.arc(x0 + r, y0 + r, r, width, FRAC_PI_2, PI, ink);
    cv.arc(x1 - r, y0 + r, r, width, 0.0, FRAC_PI_2, ink);
    cv.arc(x1 - r, y1 - r, r, width, -FRAC_PI_2, 0.0, ink);
    cv.arc(x0 + r, y1 - r, r, width, -PI, -FRAC_PI_2, ink);
}

/// The end of `text` that fits in `w` (what is typed scrolls to its end).
fn end_of(f: &Typography, style: Style, text: &str, w: f32) -> String {
    if f.width(style, text) <= w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut k = 0;
    while k < chars.len() && f.width(style, &chars[k..].iter().collect::<String>()) > w {
        k += 1;
    }
    chars[k..].iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// owner-browser.json: the name's line at 60, the field at 12/106 336 × 52, Favourites' name
    /// at 186 and its card at 214 (122 high), the letters' tiles at 34, 114, 194, 274 / 236, the
    /// names' lines at 298, Recent's name at 364, its rows at 392, 460, 528 (64 high).
    #[test]
    fn the_start_page_stands_where_owner_browser_has_it() {
        assert_eq!((SIDE, FIELD_TOP, WIDE, FIELD), (12.0, 106.0, 336.0, 52.0));
        assert_eq!((FAVS_GROUP_TOP, FAVS_TOP, FAVS_H), (186.0, 214.0, 122.0));
        for (i, x) in [34.0, 114.0, 194.0, 274.0].into_iter().enumerate() {
            let (fx, fy, fw, _) = fav_frame(i);
            assert_eq!((fx + (fw - TILE) / 2.0, fy + FAV_PAD), (x, 236.0), "favourite {i}'s tile");
            assert_eq!(fy + FAV_PAD + TILE + TILE_UNDER, 298.0);
        }
        assert_eq!(RECENT_GROUP_TOP, 364.0);
        assert_eq!([row_top(0), row_top(1), row_top(2)], [392.0, 460.0, 528.0]);
        // the rows' words 20 in (x 32) and 12 under the row's top (the reference's text boxes 405, 425)
        assert_eq!((SIDE + ROW_IN, row_top(0) + (ROW - 40.0) / 2.0), (32.0, 404.0));
        // five rows still end over the foot's room
        assert!(row_top(RECENT - 1) + ROW <= 800.0 - 24.0);
    }

    /// owner-browser-page.json: back at 12/736 52 round, the address at 68 224 × 52, reload at 296.
    #[test]
    fn the_bar_stands_where_owner_browser_page_has_it() {
        assert_eq!(BAR_TOP, 736.0);
        assert_eq!(bar_parts(), [(12.0, 52.0), (68.0, 224.0), (296.0, 52.0)]);
        assert_eq!(page_rect(), Rect::new(0, 0, 720, 1472));
        assert_eq!(bar_hit(30.0, 760.0), Some(Press::Back));
        assert_eq!(bar_hit(180.0, 760.0), Some(Press::Address));
        assert_eq!(bar_hit(330.0, 760.0), Some(Press::Reload));
        assert_eq!(bar_hit(180.0, 600.0), None);
    }

    #[test]
    fn touches_on_the_start_page_find_their_part() {
        assert_eq!(start_hit(180.0, 130.0, 3), Some(Press::Field));
        assert_eq!(start_hit(60.0, 260.0, 3), Some(Press::Fav(0)));
        assert_eq!(start_hit(300.0, 320.0, 3), Some(Press::Fav(3)));
        assert_eq!(start_hit(180.0, 470.0, 3), Some(Press::Recent(1)));
        assert_eq!(start_hit(180.0, 620.0, 3), None);
        assert_eq!(start_hit(180.0, 200.0, 3), None);
    }

    /// Recent is the history newest first, each page once, at most five; the history keeps its last
    /// 200 lines and a title with tabs or line breaks stays on its line.
    #[test]
    fn recent_comes_from_the_history() {
        let mut h = String::new();
        for (u, t) in [("https://ladybird.org/", "Ladybird"), ("https://en.m.wikipedia.org/wiki/Seed_bank", "Seed bank - Wikipedia"), ("https://wttr.in/Berlin", ""), ("https://ladybird.org/", "Ladybird")] {
            h = remember(&h, u, t);
        }
        let r = recent(&h);
        assert_eq!(r.iter().map(|v| (v.title.as_str(), v.host.as_str())).collect::<Vec<_>>(),
                   [("Ladybird", "ladybird.org"), ("wttr.in", "wttr.in"), ("Seed bank - Wikipedia", "en.m.wikipedia.org")]);
        for i in 0..300 {
            h = remember(&h, &format!("https://example.com/{i}"), "a\ttitle\nwith breaks");
        }
        assert_eq!(h.lines().count(), 200);
        assert_eq!(recent(&h).len(), RECENT);
        assert_eq!(recent(&h)[0].title, "a title with breaks");
        assert_eq!(host_of("http://user@host.test:8080/x?y"), "host.test");
    }
}
