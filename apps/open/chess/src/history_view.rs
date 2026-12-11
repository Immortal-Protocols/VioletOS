use crate::history::{self, Record};
use qrcodegen::{QrCode, QrCodeEcc};
use violet::{
    device,
    faceplate::{
        self as fp,
        parts::{self, Tone, FULL, H},
        tokens::{device::HANDSET, layout},
        Typography,
    },
    Canvas, Rect,
};

pub const KEY_HEIGHT: f32 = 40.0;
const BACK_TOP: f32 = parts::TOP + 8.0;
const NAV_TOP: f32 = BACK_TOP + 100.0;
const LIST_TOP: f32 = NAV_TOP + KEY_HEIGHT + 12.0;
const MOVES_TOP: f32 = LIST_TOP + 36.0;
const EXPORT_TOP: f32 = H - HANDSET.safe_bottom - 48.0;
const LIST_BOTTOM: f32 = EXPORT_TOP - 42.0;
const ROW_HEIGHT: f32 = 38.0;
const NAV_WIDTH: f32 = 90.0;
const BACK_WIDTH: f32 = 90.0;
const LEFT: f32 = layout::MARGIN;
const RIGHT: f32 = LEFT + FULL;

pub fn entry_top(seats: f32) -> f32 {
    seats - KEY_HEIGHT - 8.0
}

fn key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, label: &str, strong: bool) {
    if fp::studio::on() {
        fp::studio::key(
            cv,
            f,
            x,
            y,
            w,
            KEY_HEIGHT,
            label,
            strong,
            false,
            0.0,
            |_, _, _, _, _| {},
        );
    } else {
        parts::key(
            cv,
            f,
            x,
            y,
            w,
            KEY_HEIGHT,
            label,
            None,
            if strong { Tone::Strong } else { Tone::Key },
            false,
        );
    }
}

pub fn draw_entry(cv: &mut Canvas, f: &Typography, seats: f32) {
    key(cv, f, LEFT, entry_top(seats), FULL, "Move history", false);
}

pub struct View {
    selected: usize,
    scroll: f32,
    touch: Option<(f32, f32, f32)>,
    status: Option<&'static str>,
    qr: Option<QrCode>,
}

impl View {
    pub fn new(archived: &[Record], current: &Record) -> Self {
        Self {
            selected: count(archived, current).saturating_sub(1),
            scroll: 0.0,
            touch: None,
            status: None,
            qr: None,
        }
    }

    fn selected<'a>(&self, archived: &'a [Record], current: &'a Record) -> Option<&'a Record> {
        archived
            .get(self.selected)
            .or_else(|| (!current.plies.is_empty()).then_some(current))
    }

    pub fn cancel_touch(&mut self) {
        self.touch = None;
    }

    /// True when Back closes the history page.
    pub fn touch(
        &mut self,
        kind: u16,
        x: f32,
        y: f32,
        archived: &[Record],
        current: &Record,
    ) -> bool {
        let record = self.selected(archived, current);
        match kind {
            device::TOUCH_DOWN => self.touch = Some((x, y, self.scroll)),
            device::TOUCH_MOVE => {
                if let Some((_, start, scroll)) = self.touch {
                    if self.qr.is_none() && (MOVES_TOP..LIST_BOTTOM).contains(&start) {
                        let content =
                            record.map_or(0.0, |r| r.plies.len().div_ceil(2) as f32 * ROW_HEIGHT);
                        self.scroll = (scroll + start - y)
                            .clamp(0.0, (content - (LIST_BOTTOM - MOVES_TOP)).max(0.0));
                    }
                }
            }
            device::TOUCH_UP => {
                let Some((sx, sy, _)) = self.touch.take() else {
                    return false;
                };
                if (sx - x).hypot(sy - y) > 8.0 || !(LEFT..RIGHT).contains(&x) {
                    return false;
                }
                if (LEFT..LEFT + BACK_WIDTH).contains(&x)
                    && (BACK_TOP..BACK_TOP + KEY_HEIGHT).contains(&y)
                {
                    return self.qr.take().is_none();
                }
                if self.qr.is_some() {
                    return false;
                }
                if (NAV_TOP..NAV_TOP + KEY_HEIGHT).contains(&y) {
                    let previous = self.selected;
                    if x < LEFT + NAV_WIDTH {
                        self.selected = self.selected.saturating_sub(1);
                    } else if x >= RIGHT - NAV_WIDTH && self.selected + 1 < count(archived, current)
                    {
                        self.selected += 1;
                    }
                    if previous != self.selected {
                        self.scroll = 0.0;
                        self.status = None;
                    }
                } else if (EXPORT_TOP..EXPORT_TOP + KEY_HEIGHT).contains(&y) {
                    if let Some(record) = record {
                        let pgn = record.pgn();
                        self.status = Some(if history::export(&pgn).is_ok() {
                            "Saved to /data/chess.pgn"
                        } else {
                            "Couldn't save the PGN file"
                        });
                        self.qr = QrCode::encode_text(&pgn, QrCodeEcc::Low).ok();
                    }
                }
            }
            _ => {}
        }
        false
    }

    pub fn draw(
        &self,
        cv: &mut Canvas,
        f: &Typography,
        archived: &[Record],
        current: &Record,
        save_failed: bool,
    ) {
        parts::ground(cv);
        key(cv, f, LEFT, BACK_TOP, BACK_WIDTH, "Back", false);
        let label = fp::t().label;
        let ink = fp::b();
        if let Some(qr) = &self.qr {
            parts::title(cv, f, "Export PGN", true);
            f.label(
                cv,
                label,
                "Scan to copy the game as PGN",
                LEFT + 4.0,
                NAV_TOP,
                ink.ink_1,
            );
            draw_qr(cv, qr);
            if let Some(status) = self.status {
                f.label(cv, label, status, LEFT + 4.0, LIST_BOTTOM, ink.ink_2);
            }
            fp::home_indicator(cv);
            return;
        }

        parts::title(cv, f, "Move history", true);
        if let Some(record) = self.selected(archived, current) {
            let total = count(archived, current);
            if self.selected > 0 {
                key(cv, f, LEFT, NAV_TOP, NAV_WIDTH, "Older", false);
            }
            if self.selected + 1 < total {
                key(cv, f, RIGHT - NAV_WIDTH, NAV_TOP, NAV_WIDTH, "Newer", false);
            }
            let game_label = if self.selected == archived.len() {
                "Current game".to_owned()
            } else {
                format!("Game {} of {total}", self.selected + 1)
            };
            f.label_mid(
                cv,
                label,
                &game_label,
                LEFT + NAV_WIDTH,
                RIGHT - NAV_WIDTH,
                NAV_TOP + 9.0,
                ink.ink_1,
            );
            let detail = format!(
                "{} · {} · {}",
                record.date(),
                record.black(),
                record.result.label()
            );
            f.label(cv, label, &detail, LEFT + 4.0, LIST_TOP, ink.ink_2);
            self.draw_moves(cv, f, record);
            key(cv, f, LEFT, EXPORT_TOP, FULL, "Export PGN", true);
        } else {
            f.label(
                cv,
                label,
                "Moves will appear here as you play.",
                LEFT + 4.0,
                LIST_TOP,
                ink.ink_2,
            );
        }
        if let Some(status) = self
            .status
            .or(save_failed.then_some("Chess history could not be saved."))
        {
            f.label(
                cv,
                label,
                status,
                LEFT + 4.0,
                EXPORT_TOP - label.line - 8.0,
                ink.ink_2,
            );
        }
        fp::home_indicator(cv);
    }

    fn draw_moves(&self, cv: &mut Canvas, f: &Typography, record: &Record) {
        let clip = cv.clip();
        cv.set_clip(
            fp::studio::rect(LEFT, MOVES_TOP, FULL, LIST_BOTTOM - MOVES_TOP).intersect(clip),
        );
        let first = (self.scroll / ROW_HEIGHT) as usize;
        let visible = ((LIST_BOTTOM - MOVES_TOP) / ROW_HEIGHT).ceil() as usize + 1;
        let ink = fp::b();
        let label = fp::t().label;
        for (i, pair) in record.plies.chunks(2).enumerate().skip(first).take(visible) {
            let y = MOVES_TOP + i as f32 * ROW_HEIGHT - self.scroll;
            if i % 2 == 0 {
                cv.round_rect(
                    fp::studio::rect(LEFT, y, FULL, ROW_HEIGHT - 2.0),
                    7.0 * fp::SCALE,
                    ink.key,
                );
            }
            let y = y + (ROW_HEIGHT - label.line) / 2.0;
            f.label(cv, label, &format!("{}.", i + 1), LEFT + 10.0, y, ink.ink_2);
            f.label(cv, label, &pair[0].san, LEFT + 62.0, y, ink.ink_1);
            if let Some(black) = pair.get(1) {
                f.label(
                    cv,
                    label,
                    &black.san,
                    LEFT + FULL / 2.0 + 12.0,
                    y,
                    ink.ink_1,
                );
            }
        }
        cv.set_clip(clip);
    }
}

fn count(archived: &[Record], current: &Record) -> usize {
    archived.len() + usize::from(!current.plies.is_empty())
}

fn draw_qr(cv: &mut Canvas, qr: &QrCode) {
    let size = qr.size();
    let cell = (FULL * fp::SCALE) as i32 / (size + 8);
    let width = (size + 8) * cell;
    let left = ((LEFT + FULL / 2.0) * fp::SCALE) as i32 - width / 2;
    let top = (LIST_TOP * fp::SCALE) as i32;
    cv.fill(Rect::new(left, top, left + width, top + width), 0xFFFFFFFF);
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                let x = left + (x + 4) * cell;
                let y = top + (y + 4) * cell;
                cv.fill(Rect::new(x, y, x + cell, y + cell), 0xFF000000);
            }
        }
    }
}
