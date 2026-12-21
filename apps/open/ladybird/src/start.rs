//! Native Faceplate Start Page (`about:home`).
//! Drawn directly with `violet::faceplate` tokens, typography, and tactile tiles
//! so it adapts seamlessly to Elfenbein (light) and Night (dark) themes.
use crate::storage::{host_label, Store};
use violet::faceplate::{
    self as fp,
    parts::{self, FULL, W},
    tokens::{layout, size, space},
    Hold, Typography,
};
use violet::{Canvas, Rect};

#[derive(Clone, Debug)]
pub enum StartTarget {
    Bookmark(String),
    History(String),
    ShieldInfo,
}

#[derive(Clone, Debug)]
pub struct StartHit {
    pub rect: Rect,
    pub target: StartTarget,
    pub press_id: u64,
}

pub struct StartLayout {
    pub height: f32,
    pub hits: Vec<StartHit>,
}

const TILE_H: f32 = 64.0;
const RECENT_LIMIT: usize = 6;
const ROW_H: f32 = 54.0;

/// Draw the native Faceplate Start Page inside `viewport` (logical y from `top` to `bottom`)
/// scrolled by `scroll` logical pixels. Returns total content height and interactive hit boxes
/// in device pixels (clipped to viewport).
#[allow(clippy::too_many_arguments)]
pub fn draw(
    cv: &mut Canvas,
    fonts: &Typography,
    store: &Store,
    blocked_total: u64,
    view_top: f32,
    view_bottom: f32,
    scroll: f32,
    pressed: Option<u64>,
    presses: &parts::Presses,
    globe_frame: usize,
    selected: Option<u64>,
) -> StartLayout {
    let g = fp::g();
    let b = fp::b();
    let t = fp::t();

    let clip = cv.clip();
    let vp_rect = fp::bounds(0.0, view_top, W, view_bottom - view_top);
    cv.set_clip(clip.intersect(vp_rect));
    cv.fill(vp_rect, g.chassis);

    let snapped = fp::snap(scroll);
    let shift_dy = -fp::px(snapped);
    let mut hits = Vec::new();

    let origin_y = view_top + space::S12;
    let mut y = origin_y - snapped;

    // ------------------------------------------------------------ Hero header
    let hero_h = 44.0;
    let globe_side = size::ICON_LG;
    cv.shifted(shift_dy, |cv| {
        fp::picture(
            cv,
            "browser",
            globe_frame,
            layout::INSET,
            y + (hero_h - globe_side) / 2.0,
            globe_side,
            (Hold::Centre, Hold::Centre),
            g.ink_1,
            None,
        );
        let title_x = layout::INSET + globe_side + space::S12;
        fonts.label(
            cv,
            t.readout_md,
            "Ladybird",
            title_x,
            y + (hero_h - t.readout_md.line) / 2.0,
            g.ink_1,
        );

        // Subtle Privacy Shield pill on the right of the header.
        let shield_text = if blocked_total == 0 {
            "Protected".to_string()
        } else {
            format!("{blocked_total} blocked")
        };
        let pill_text_w = fonts.width(t.micro, &shield_text);
        let pill_w = (space::S12 + size::ICON_XS + space::S4 + pill_text_w + space::S12).min(132.0);
        let pill_h = 30.0;
        let pill_x = W - layout::MARGIN - pill_w;
        let pill_y = y + (hero_h - pill_h) / 2.0;
        let pid = 10_000u64;
        let tr = presses.travel(pid, pressed == Some(pid));
        let pill_rect = fp::bounds(pill_x + tr, pill_y + tr, pill_w - 2.0 * tr, pill_h - 2.0 * tr);
        fp::plate(cv, pill_rect, if pressed == Some(pid) { b.key_pressed } else { b.key });
        fp::icon(
            cv,
            "shield",
            pill_x + space::S8,
            pill_y + (pill_h - size::ICON_XS) / 2.0,
            size::ICON_XS,
            b.active,
        );
        parts::clip(
            cv,
            fonts,
            t.micro,
            &shield_text,
            pill_x + space::S8 + size::ICON_XS + space::S4,
            pill_y + (pill_h - t.micro.line) / 2.0,
            pill_w - space::S16 - size::ICON_XS - space::S4,
            b.ink_2,
        );
        if pill_y + pill_h > view_top && pill_y < view_bottom {
            hits.push(StartHit {
                rect: fp::bounds(pill_x, pill_y, pill_w, pill_h).intersect(vp_rect),
                target: StartTarget::ShieldInfo,
                press_id: pid,
            });
        }
    });

    y += hero_h + space::S4;
    cv.shifted(shift_dy, |cv| {
        // Leave the subtitle line clear where the first row's menu opens.
        // Reserve its height so the bookmark stays under the finger.
        if matches!(selected, Some(1000 | 1001)) { return; }
        fonts.label(
            cv,
            t.caption,
            "Private web browser · No scripts · Fast & light",
            layout::INSET,
            y,
            g.ink_2,
        );
    });
    y += t.caption.line + layout::STACK_MD;

    // ------------------------------------------------------------ Quick Access Grid
    cv.shifted(shift_dy, |cv| {
        y = parts::group_label(cv, fonts, "Quick Access", layout::MARGIN, y, FULL);
    });

    let col_w = (FULL - layout::SEAM) / 2.0;
    let shown_bookmarks = store.bookmarks.len().min(12);
    for (i, bm) in store.bookmarks.iter().take(shown_bookmarks).enumerate() {
        let col = i % 2;
        let row = i / 2;
        let tx = layout::MARGIN + col as f32 * (col_w + layout::SEAM);
        let ty = y + row as f32 * (TILE_H + layout::SEAM);
        let pid = 1000 + i as u64;
        let is_pressed = pressed == Some(pid);
        let tr = presses.travel(pid, is_pressed);

        if ty + TILE_H > view_top - 40.0 && ty < view_bottom + 40.0 {
            let tile_r = fp::bounds(tx + tr, ty + tr, col_w - 2.0 * tr, TILE_H - 2.0 * tr);
            fp::tile(cv, tile_r, if is_pressed { b.key_pressed } else { b.key });

            let https = bm.url.starts_with("https://");
            let host = host_label(&bm.url);
            let badge_bg = if https { b.key_well } else { b.recess };
            let badge_size = 24.0;
            let bx = tx + layout::PAD;
            let by = ty + layout::PAD;
            fp::inner(cv, fp::bounds(bx + tr, by + tr, badge_size, badge_size), badge_bg);
            fp::icon(
                cv,
                if https { "globe" } else { "link" },
                bx + tr + (badge_size - size::ICON_XS) / 2.0,
                by + tr + (badge_size - size::ICON_XS) / 2.0,
                size::ICON_XS,
                if https { b.ink_1 } else { b.caution },
            );

            cv.shifted(shift_dy, |cv| {
                let text_x = bx + badge_size + space::S8;
                let text_w = (col_w - layout::PAD * 2.0 - badge_size - space::S8).max(20.0);
                parts::clip(
                    cv,
                    fonts,
                    t.label,
                    &bm.title,
                    text_x,
                    by + (badge_size - t.label.line) / 2.0,
                    text_w,
                    b.ink_1,
                );
                parts::clip(
                    cv,
                    fonts,
                    t.micro,
                    &host,
                    bx,
                    ty + TILE_H - layout::PAD - t.micro.line,
                    col_w - layout::PAD * 2.0,
                    b.ink_3,
                );
            });

            if ty + TILE_H > view_top && ty < view_bottom {
                hits.push(StartHit {
                    rect: fp::bounds(tx, ty, col_w, TILE_H).intersect(vp_rect),
                    target: StartTarget::Bookmark(bm.url.clone()),
                    press_id: pid,
                });
            }
        }
    }

    let rows = shown_bookmarks.div_ceil(2);
    if rows > 0 {
        y += rows as f32 * TILE_H + (rows.saturating_sub(1)) as f32 * layout::SEAM;
    }
    y += parts::GROUP_GAP;

    // ------------------------------------------------------------ Recent History
    if !store.history.is_empty() {
        cv.shifted(shift_dy, |cv| {
            y = parts::group_label(cv, fonts, "Recent", layout::MARGIN, y, FULL);
        });
        let recent_count = store.history.len().min(RECENT_LIMIT);
        let plate_h = recent_count as f32 * ROW_H;
        let plate_top = y;
        if plate_top + plate_h > view_top - 40.0 && plate_top < view_bottom + 40.0 {
            fp::tile(cv, fp::bounds(layout::MARGIN, plate_top, FULL, plate_h), b.key);
            for (i, entry) in store.history.iter().take(recent_count).enumerate() {
                let ry = plate_top + i as f32 * ROW_H;
                let pid = 2000 + i as u64;
                if pressed == Some(pid) {
                    let row_clip = cv.clip().intersect(fp::bounds(layout::MARGIN, ry, FULL, ROW_H));
                    let prev = cv.clip();
                    cv.set_clip(row_clip);
                    fp::tile(cv, fp::bounds(layout::MARGIN, plate_top, FULL, plate_h), b.key_pressed);
                    cv.set_clip(prev);
                }
                let host = host_label(&entry.url);
                let left = layout::MARGIN + layout::PAD_LG;
                let text_w = FULL - 2.0 * layout::PAD_LG - size::ICON_XS - space::S12;
                let block_h = t.label.line + t.micro.line + 2.0;
                let text_y = ry + (ROW_H - block_h) / 2.0;
                cv.shifted(shift_dy, |cv| {
                    parts::clip(cv, fonts, t.label, &entry.title, left, text_y, text_w, b.ink_1);
                    parts::clip(cv, fonts, t.micro, &host, left, text_y + t.label.line + 2.0, text_w, b.ink_3);
                });
                fp::icon(
                    cv,
                    "chevron-right",
                    layout::MARGIN + FULL - layout::PAD_LG - size::ICON_XS,
                    ry + (ROW_H - size::ICON_XS) / 2.0,
                    size::ICON_XS,
                    b.ink_3,
                );
                if i + 1 < recent_count {
                    parts::hairline(cv, layout::MARGIN + layout::PAD_LG, ry + ROW_H, FULL - 2.0 * layout::PAD_LG, b);
                }
                if ry + ROW_H > view_top && ry < view_bottom {
                    hits.push(StartHit {
                        rect: fp::bounds(layout::MARGIN, ry, FULL, ROW_H).intersect(vp_rect),
                        target: StartTarget::History(entry.url.clone()),
                        press_id: pid,
                    });
                }
            }
        }
        y += plate_h + layout::STACK_MD;
    }

    // ------------------------------------------------------------ Footer Note
    cv.shifted(shift_dy, |cv| {
        let note_h = parts::note(
            cv,
            fonts,
            "Powered by Ladybird's LibWeb HTML parser on VioletOS. Tap the address bar to search or enter any URL.",
            layout::MARGIN,
            y,
            FULL,
        );
        y += note_h;
    });
    y += space::S24;

    cv.set_clip(clip);

    let total_height = (y + snapped - origin_y).max(0.0);
    StartLayout { height: total_height, hits }
}
