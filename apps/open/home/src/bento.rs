//! Faceplate Home. Grid coordinates and sizes are in the reference's 360 × 800 space.
use crate::ui::{App, State, WifiStatus};
use std::collections::HashMap;
use violet::faceplate::{
    self as fp,
    tokens::{device, layout, size, space},
    Typography,
};
use violet::{Canvas, Rect};

pub const FIELD_Y: f32 = device::HANDSET.safe_top + layout::SEAM;
const RESULTS_Y: f32 = FIELD_Y + size::CONTROL_MD + layout::SEAM;

/// Is the search field always on Home (above the tiles, scrolling away with them), or does
/// it come only when Home is pulled down.
pub fn bar_always() -> bool {
    fp::look().is("searchBar", "always")
}

/// Where the tiles begin: 4 under the band, or under the search field when it is always there.
pub fn grid_y() -> f32 {
    if bar_always() { RESULTS_Y } else { FIELD_Y }
}
const WIDTH: f32 = device::HANDSET.width;
const DECK: f32 = WIDTH - 2.0 * layout::MARGIN;
const STEP: f32 = (DECK + layout::SEAM) / layout::COLS_COMPACT;
pub const ASK: usize = usize::MAX - 7;
pub const SEARCH: usize = usize::MAX - 6;
/// The quiet key at the field's right end that empties it (search stays open).
pub const CLEAR: usize = usize::MAX - 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TileSize {
    Full,
    Half,
    Quarter,
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    column: usize,
    row: usize,
    width: usize,
    height: usize,
}

impl Cell {
    fn rect(self, scroll: f32) -> Rect {
        fp::bounds(
            layout::MARGIN + self.column as f32 * STEP,
            grid_y() + self.row as f32 * STEP - scroll,
            self.width as f32 * STEP - layout::SEAM,
            self.height as f32 * STEP - layout::SEAM,
        )
    }
}

fn free(used: &[[Option<usize>; 4]], tile: Cell) -> bool {
    (tile.row..tile.row + tile.height).all(|r| {
        used.get(r).is_none_or(|row| {
            row[tile.column..tile.column + tile.width]
                .iter()
                .all(Option::is_none)
        })
    })
}

fn take(used: &mut Vec<[Option<usize>; 4]>, tile: Cell, i: usize) {
    used.resize(used.len().max(tile.row + tile.height), [None; 4]);
    for row in &mut used[tile.row..tile.row + tile.height] {
        row[tile.column..tile.column + tile.width].fill(Some(i));
    }
}

/// The phone's own Home at first (the owner, 3 December): five tiles the full width, spread
/// down the page, and of the others seven in ten half the width and two rows high, the rest a
/// quarter (in pairs, so the rows close). The design's (one full, a few halves) stays on the
/// Mac, where its scenes are drawn. A tile the owner has sized keeps its size.
pub fn phone_size(i: usize, n: usize) -> TileSize {
    let full = n.min(5);
    let at_full = |k: usize| k * n / full.max(1);
    if (0..full).any(|k| at_full(k) == i) {
        return TileSize::Full;
    }
    let rest = n - full;
    let mut half = ((rest as f32 * 0.7).round() as usize).min(rest);
    if half % 2 == 1 && half < rest {
        half += 1;
    }
    // this tile's place among the ones that are not full
    let before = i - (0..full).filter(|&k| at_full(k) < i).count();
    if before < half {
        TileSize::Half
    } else {
        TileSize::Quarter
    }
}

/// First fit, followed by the four hole-closing passes from os/shell.js.
pub fn pack(apps: &[App], sizes: &HashMap<String, TileSize>, index: bool) -> Vec<Cell> {
    let halves = if apps.len() > 9 { 2 } else { 4 };
    let mut used = Vec::new();
    let mut cells = Vec::with_capacity(apps.len());
    for (i, app) in apps.iter().enumerate() {
        if index {
            cells.push(Cell {
                column: 0,
                row: i,
                width: 4,
                height: 1,
            });
            continue;
        }
        let default = if !cfg!(target_os = "macos") {
            phone_size(i, apps.len())
        } else if i == 0 {
            TileSize::Full
        } else if i <= halves {
            TileSize::Half
        } else {
            TileSize::Quarter
        };
        let (width, height) = match sizes.get(&app.name).unwrap_or(&default) {
            TileSize::Full => (4, 2),
            TileSize::Half => (2, 2),
            TileSize::Quarter => (2, 1),
        };
        let tile = (0..)
            .find_map(|row| {
                (0..=4 - width)
                    .step_by(2)
                    .map(|column| Cell {
                        row,
                        column,
                        width,
                        height,
                    })
                    .find(|&t| free(&used, t))
            })
            .unwrap();
        take(&mut used, tile, i);
        cells.push(tile);
    }
    for _ in 0..4 {
        for row in 0..used.len() {
            for col in [0, 2] {
                if used[row][col].is_some() {
                    continue;
                }
                let above = row.checked_sub(1).and_then(|r| used[r][col]);
                if let Some(i) = above.filter(|&i| cells[i].width == 2 && cells[i].height == 1) {
                    cells[i].height = 2;
                    take(&mut used, cells[i], i);
                } else if let Some(i) = used[row][2 - col] {
                    let t = cells[i];
                    if t.width == 2 && free(&used, Cell { column: col, ..t }) {
                        cells[i].column = 0;
                        cells[i].width = 4;
                        take(&mut used, cells[i], i);
                    }
                }
            }
        }
    }
    cells
}

pub fn field() -> Rect {
    fp::bounds(
        layout::MARGIN,
        FIELD_Y,
        DECK - size::CONTROL_MD - layout::SEAM,
        size::CONTROL_MD,
    )
}

pub fn mic() -> Rect {
    fp::bounds(
        WIDTH - layout::MARGIN - size::CONTROL_MD,
        FIELD_Y,
        size::CONTROL_MD,
        size::CONTROL_MD,
    )
}

pub struct Home {
    pub fonts: Typography,
    pub cells: Vec<Cell>,
    pub layout: crate::edit::Layout,
    pub editing: bool,
    /// Draw edit mode without each tile's own movement (tremble.rs turns them afterwards).
    pub still: bool,
    pub lifted: Option<(String, i32, i32)>,
    pub over_remove: bool,
    pub index: bool,
    pub scroll: f32,
    pub searching: bool,
    pub query: String,
    pub keyboard: violet::keyboard::Keyboard,
    pub motion_ms: f64,
    /// Draw Home without its search field: the pull-down moves the field as a layer of its own.
    pub bar_hidden: bool,
    /// Tiles whose application makes or hears sound move with it (by the application's name).
    pub live: HashMap<String, fp::Live>,
}

impl Home {
    pub fn new() -> Self {
        Self {
            fonts: Typography::load(),
            cells: Vec::new(),
            layout: crate::edit::Layout::load(),
            editing: false,
            still: false,
            lifted: None,
            over_remove: false,
            index: false,
            scroll: 0.0,
            searching: false,
            query: String::new(),
            keyboard: violet::keyboard::Keyboard::with_action("search"),
            motion_ms: 0.0,
            bar_hidden: false,
            live: HashMap::new(),
        }
    }

    pub fn arrange(&mut self, apps: &[App]) {
        self.cells = pack(apps, &self.layout.sizes, self.index);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    pub fn resize(&mut self, app: &App, i: usize) {
        let c = self.cells[i];
        self.layout.sizes.insert(
            app.name.clone(),
            match (c.width, c.height) {
                (4, 2) => TileSize::Quarter,
                (2, 1) => TileSize::Half,
                _ => TileSize::Full,
            },
        );
    }
    pub fn size_key(&self, i: usize) -> Option<Rect> {
        let c = self.cells.get(i)?;
        let r = c.rect(self.scroll);
        let side = fp::px(space::S24);
        let inset = fp::px(if c.height == 1 { space::S12 } else { space::S8 });
        let top = if c.height == 1 {
            r.y0 + (r.height() - side) / 2
        } else {
            r.y0 + inset
        };
        Some(Rect::new(
            r.x1 - fp::px(space::S32 - space::S2) - inset,
            top,
            r.x1 - inset,
            top + side,
        ))
    }
    pub fn over_remove_key(x: i32, y: i32) -> bool {
        let r = Self::done();
        let extra = fp::px(20.);
        x >= r.x0 - extra && x <= r.x1 + extra && y >= r.y0 - extra
    }
    pub fn done() -> Rect {
        let w = 1.5 * (STEP - layout::SEAM);
        fp::bounds(
            (WIDTH - w) / 2.,
            device::HANDSET.height - device::HANDSET.safe_bottom - space::S8 - size::CONTROL_MD,
            w,
            size::CONTROL_MD,
        )
    }
    pub fn max_scroll(&self) -> f32 {
        let rows = self
            .cells
            .iter()
            .map(|t| t.row + t.height)
            .max()
            .unwrap_or(0);
        (grid_y() + STEP * rows as f32 - layout::SEAM + device::HANDSET.safe_bottom
            - device::HANDSET.height)
            .max(0.0)
    }

    fn results(&self, apps: &[App]) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let mut hits: Vec<_> = apps
            .iter()
            .enumerate()
            .filter_map(|(i, app)| {
                let name = crate::ui::display_label(app).to_lowercase();
                name.find(&query).map(|pos| (pos, i))
            })
            .collect();
        hits.sort();
        hits.into_iter()
            .take(if query.is_empty() { 4 } else { 8 })
            .map(|(_, i)| i)
            .collect()
    }

    fn result_rect(row: usize) -> Rect {
        fp::bounds(
            layout::MARGIN + (row % 4) as f32 * STEP,
            RESULTS_Y + (row / 4) as f32 * STEP,
            STEP - layout::SEAM,
            STEP - layout::SEAM,
        )
    }

    pub fn hit(&self, apps: &[App], x: i32, y: i32) -> Option<usize> {
        // the field: where it stands in search, or above the tiles when it is always there
        let bar = if self.searching { Some(0) } else if bar_always() && !self.editing { Some(-fp::px(self.scroll)) } else { None };
        if let Some(dy) = bar {
            let f = field().offset(0, dy);
            // the clear key: a square the field's height at its right end, shown with text
            if !self.query.is_empty() && f.contains(x, y) && x >= f.x1 - fp::px(size::CONTROL_MD) {
                return Some(CLEAR);
            }
            if f.contains(x, y) {
                return Some(SEARCH);
            }
            if mic().offset(0, dy).contains(x, y) {
                return Some(crate::ui::MIC);
            }
        }
        if y < fp::px(FIELD_Y) {
            return None;
        }
        if self.searching {
            if y >= violet::keyboard::TOP {
                return None;
            }
            let results = self.results(apps);
            if !self.query.trim().is_empty() && self.ask(results.len()).contains(x, y) {
                return Some(ASK);
            }
            return results
                .into_iter()
                .enumerate()
                .find_map(|(row, i)| Self::result_rect(row).contains(x, y).then_some(i));
        }
        self.cells
            .iter()
            .position(|t| t.rect(self.scroll).contains(x, y))
    }

    pub fn draw(
        &self,
        canvas: &mut Canvas,
        legacy_fonts: &violet::Fonts,
        state: &State,
        clip: Rect,
    ) {
        let previous = canvas.clip();
        canvas.set_clip(previous.intersect(clip));
        canvas.fill(canvas.clip(), fp::g().chassis);
        let top_of_tiles = FIELD_Y;
        let look = fp::look();
        let (ground, boxes) = (&look.ground, &look.boxes);
        // the tiles scroll up to the top of the glass, under the status band and the soft edge
        // (Round 22); the results of a search stay under the field
        let visible = canvas.clip().intersect(Rect::new(
            0,
            if self.searching { fp::px(top_of_tiles) } else { 0 },
            violet::W as i32,
            violet::H as i32,
        ));
        canvas.set_clip(visible);
        if self.searching {
            for (row, i) in self.results(&state.apps).into_iter().enumerate() {
                let r = Self::result_rect(row);
                if !r.touches(visible) {
                    continue;
                }
                let pressed = state.pressed == Some(i);
                fp::tile(canvas, r, if pressed { boxes.key_pressed } else { boxes.key });
                let top = r.y0 as f32 / fp::SCALE;
                let center = (r.x0 + r.x1) as f32 / (2.0 * fp::SCALE);
                let title = crate::ui::display_label(&state.apps[i]);
                let height = r.height() as f32 / fp::SCALE;
                fp::picture(
                    canvas,
                    picture(&state.apps[i].name),
                    0,
                    center - size::ICON_LG / 2.0,
                    top + (height - size::ICON_LG - layout::PAD_LG) / 2.0,
                    size::ICON_LG,
                    (fp::Hold::Centre, fp::Hold::Grid),
                    if pressed { boxes.ink_1 } else { boxes.ink_2 },
                    None,
                );
                canvas.set_clip(visible.intersect(r.inset(fp::px(layout::SEAM))));
                self.fonts.label(
                    canvas,
                    fp::t().fine,
                    title,
                    center - self.fonts.width(fp::t().fine, title) / 2.0,
                    top + height - space::S8 - fp::t().fine.line,
                    boxes.ink_2,
                );
                canvas.set_clip(visible);
            }
            if !self.query.trim().is_empty() {
                let rect = self.ask(self.results(&state.apps).len());
                let y = rect.y0 as f32 / fp::SCALE;
                // one bar like the tiles above it, a light grey: the agent's mark, the words, what was typed
                let asked = state.pressed == Some(ASK);
                fp::tile(canvas, rect, if asked { boxes.level_soft } else if look.settings.ground.is_some() || look.settings.boxes.is_some() { boxes.key_pressed } else { boxes.level });
                let left = layout::MARGIN + layout::PAD_LG;
                let mid = y + size::CONTROL_LG / 2.0;
                for (i, h) in [6., 12., 16., 9., 4.].iter().enumerate() {
                    canvas.round_rect(
                        fp::bounds(left + (layout::SEAM_TIGHT + space::S2) * i as f32, mid - h / 2., space::S2, *h),
                        fp::SCALE,
                        boxes.accent,
                    )
                }
                let words = "Ask the agent";
                let text_x = left + 5.0 * space::S2 + 4.0 * layout::SEAM_TIGHT + space::S12;
                let text_top = mid - fp::t().label.line / 2.0;
                self.fonts.label(canvas, fp::t().label, words, text_x, text_top, boxes.ink_2);
                canvas.set_clip(visible.intersect(rect.inset(fp::px(layout::PAD_LG))));
                self.fonts.label(
                    canvas,
                    fp::t().label,
                    &self.query,
                    text_x + self.fonts.width(fp::t().label, &format!("{words} ")),
                    text_top,
                    boxes.ink_1,
                );
                canvas.set_clip(visible);
            }
            self.keyboard.draw(canvas, legacy_fonts);
        } else {
            let lifted = self
                .lifted
                .as_ref()
                .and_then(|(id, _, _)| state.apps.iter().position(|a| a.name == *id));
            for i in (0..self.cells.len())
                .filter(|i| Some(*i) != lifted)
                .chain(lifted)
            {
                let cell = &self.cells[i];
                let app = &state.apps[i];
                let mut r = cell.rect(self.scroll);
                if lifted == Some(i) {
                    let (_, x, y) = self.lifted.as_ref().unwrap();
                    r = r.offset(x - r.x0, y - r.y0);
                } else if self.editing && !self.still {
                    let phase =
                        (self.motion_ms + i as f64 * 37.0) / (if i % 2 == 0 { 140. } else { 160. });
                    r = r.offset(0, (phase * std::f64::consts::PI).sin().round() as i32);
                }

                if !r.touches(visible) {
                    continue;
                }
                let pressed = state.pressed == Some(i);
                // the first tile may lead: the black of a strong key, with light print
                let lead = i == 0 && look.is("tones", "lead") && !self.index;
                let (fill, ink) = match (lead, pressed) {
                    (true, false) => (boxes.strong, boxes.on_strong),
                    (true, true) => (boxes.strong_pressed, boxes.on_strong),
                    (false, false) => (boxes.key, boxes.ink_2),
                    (false, true) => (boxes.key_pressed, boxes.ink_1),
                };
                fp::tile(
                    canvas,
                    if pressed {
                        r.inset(fp::px(fp::tokens::press::TRAVEL))
                    } else {
                        r
                    },
                    fill,
                );
                let x = r.x0 as f32 / fp::SCALE;
                let y = r.y0 as f32 / fp::SCALE;
                let w = r.width() as f32 / fp::SCALE;
                let h = r.height() as f32 / fp::SCALE;
                let bar = cell.height == 1;
                let style = if self.index {
                    fp::t().readout_sm
                } else if !bar && cell.width == 4 {
                    fp::t().title
                } else {
                    fp::t().heading
                };
                let side = picture_side(cell);
                // optical alignment: on a tile the picture meets the left and the bottom edge of
                // the padding box by what is lit in it; in a row the right edge and the middle
                let (pic_x, pic_y, hold) = if bar {
                    (x + w - layout::PAD_LG - side, y + ((h - side) / 2.0).round(), (fp::Hold::End, fp::Hold::Centre))
                } else {
                    (x + layout::PAD_LG, y + h - layout::PAD_LG - side, (fp::Hold::Start, fp::Hold::End))
                };
                let label_top = if bar {
                    y + (h - style.line) / 2.0
                } else {
                    y + layout::PAD_LG
                };
                let label_edge = if bar {
                    fp::px(pic_x - layout::SEAM)
                } else {
                    r.x1 - fp::px(layout::PAD_LG)
                };
                canvas.set_clip(visible.intersect(Rect::new(r.x0, r.y0, label_edge, r.y1)));
                self.fonts.label(
                    canvas,
                    style,
                    crate::ui::display_label(app),
                    x + layout::PAD_LG,
                    label_top,
                    ink,
                );
                canvas.set_clip(visible);
                let running = state.running.contains(&app.path());
                if running && !bar {
                    let lamp = size::LAMP_MD / 2.0;
                    canvas.circle(
                        (x + w - layout::PAD_LG - lamp) * fp::SCALE,
                        (y + layout::PAD_LG + layout::SEAM + lamp) * fp::SCALE,
                        lamp * fp::SCALE,
                        boxes.accent,
                    );
                }
                let name = picture(&app.name);
                let frame = fp::film_frame(name, self.motion_ms - 60.0 * i as f64, running);
                if !(bar && self.editing && !self.index) {
                    canvas.set_clip(visible.intersect(r));
                    fp::picture(canvas, name, frame, pic_x, pic_y, side, hold, ink, self.live.get(&app.name));
                    canvas.set_clip(visible);
                }
                if self.editing && self.lifted.is_none() && !self.index {
                    // one quiet key on each tile: a small picture of Home's grid, the squares
                    // this tile takes in the first ink
                    let key = self.size_key(i).unwrap();
                    fp::inner(canvas, key, ground.chassis);
                    let cell = self.cells[i];
                    for row in 0..2 {
                        for col in 0..4 {
                            let active = row < cell.height && col < cell.width;
                            let ink = if active {
                                ground.ink_1
                            } else {
                                violet::canvas::mix(
                                    ground.chassis,
                                    ground.line_strong,
                                    (ground.line_strong >> 24) as f32 / 255.,
                                )
                            };
                            let x = key.x0 as f32 / fp::SCALE + space::S4 + col as f32 * (space::S4 + space::S2);
                            let y = key.y0 as f32 / fp::SCALE + (space::S24 - 2.0 * space::S4 - space::S2) / 2.0 + row as f32 * (space::S4 + space::S2);
                            canvas.round_rect(fp::bounds(x, y, space::S4, space::S4), fp::SCALE, ink);
                        }
                    }
                }
            }
        }
        canvas.set_clip(previous.intersect(clip));
        // on the handset the system's band prints the time and the charge over Home's own rows
        let own_status = cfg!(target_os = "macos");
        if let (true, Some(time)) = (own_status, &state.now) {
            self.fonts.label(
                canvas,
                fp::t().caption,
                &format!("{}:{:02}", time.hour, time.minute),
                layout::INSET,
                space::S8,
                fp::g().ink_1,
            );
        }
        if own_status && state.wifi == WifiStatus::Connected {
            fp::icon(
                canvas,
                "wifi",
                WIDTH - layout::INSET - 2.0 * size::ICON_XS - space::S8,
                space::S8,
                size::ICON_XS,
                fp::g().ink_1,
            );
        }
        if own_status && state.battery >= 0 {
            fp::icon(
                canvas,
                "battery",
                WIDTH - layout::INSET - size::ICON_XS,
                space::S8,
                size::ICON_XS,
                fp::g().ink_1,
            );
        }
        // the field with the agent's key: in search, or above the tiles when it is always there
        let bar_at = if self.searching {
            Some(0)
        } else if bar_always() && !self.bar_hidden {
            Some(-fp::px(self.scroll))
        } else {
            None
        };
        if let Some(dy) = bar_at {
            let field = field().offset(0, dy);
            let top = field.y0 as f32 / fp::SCALE;
            canvas.set_clip(previous.intersect(clip).intersect(Rect::new(0, if self.searching { fp::px(device::HANDSET.safe_top) } else { 0 }, violet::W as i32, violet::H as i32)));
            fp::plate(canvas, field, boxes.key);
            let placeholder = self.query.is_empty();
            let dim = if self.editing { 0.35 } else { 1.0 };
            self.fonts.label(
                canvas,
                fp::t().label,
                if placeholder { "Search or ask" } else { &self.query },
                layout::MARGIN + space::S16,
                top + (size::CONTROL_MD - fp::t().label.line) / 2.0,
                violet::mix(boxes.key, if placeholder { boxes.ink_4 } else { boxes.ink_1 }, dim),
            );
            if !placeholder {
                // a quiet key that clears the field
                fp::icon(canvas, "close", field.x1 as f32 / fp::SCALE - space::S12 - size::ICON_XS, top + (size::CONTROL_MD - size::ICON_XS) / 2.0, size::ICON_XS, boxes.ink_1);
            }
            if self.searching {
                let caret = layout::MARGIN + space::S16 + if placeholder { 0.0 } else { self.fonts.width(fp::t().label, &self.query) };
                canvas.fill(fp::bounds(caret, top + (size::CONTROL_MD - fp::t().label.line) / 2.0 - 1.0, 1.5, fp::t().label.line + 2.0), boxes.accent);
            }
            let mic = mic().offset(0, dy);
            fp::plate(canvas, mic, if state.pressed == Some(crate::ui::MIC) { boxes.accent_pressed } else { boxes.accent });
            fp::icon(
                canvas,
                "mic",
                WIDTH - layout::MARGIN - (size::CONTROL_MD + size::ICON_SM) / 2.0,
                top + (size::CONTROL_MD - size::ICON_SM) / 2.0,
                size::ICON_SM,
                boxes.on_accent,
            );
            canvas.set_clip(previous.intersect(clip));
        }
        if self.editing && !self.still {
            self.draw_done(canvas);
        }
        if let Some(sheet) = &state.sheet {
            crate::sheet::draw_sheet(canvas, legacy_fonts, sheet);
        }
        canvas.set_clip(previous);
    }

    /// Edit mode's key at the foot, over the tiles: "Done", or red "Remove" for as long as a
    /// tile is carried (larger with the finger over it). It does not tremble.
    pub fn draw_done(&self, canvas: &mut Canvas) {
        let ground = &fp::look().ground;
        let remove = self
            .lifted
            .as_ref()
            .is_some_and(|(id, _, _)| !crate::edit::protected(id));
        let caption = if remove { "Remove" } else { "Done" };
        let key = Self::done();
        let grown = if remove && self.over_remove { key.inset(-fp::px(size::CONTROL_MD * 0.06)) } else { key };
        fp::plate(canvas, grown, if remove { ground.fault } else { ground.strong });
        self.fonts.label(
            canvas,
            fp::t().label,
            caption,
            (WIDTH - self.fonts.width(fp::t().label, caption)) / 2.,
            key.y0 as f32 / fp::SCALE + (size::CONTROL_MD - fp::t().label.line) / 2.,
            if remove { ground.on_fault } else { ground.on_strong },
        );
    }

    fn ask(&self, count: usize) -> Rect {
        fp::bounds(
            layout::MARGIN,
            RESULTS_Y + count.div_ceil(4) as f32 * STEP,
            DECK,
            size::CONTROL_LG,
        )
    }
    pub fn first_result(&self, apps: &[App]) -> Option<usize> {
        self.results(apps).first().copied()
    }

    pub fn changed_picture(&self, state: &State, i: usize, before: f64) -> Option<Rect> {
        let cell = self.cells.get(i)?;
        if cell.height == 1 {
            return None;
        } // Compact pictures are still 9 × 9 glyphs.
        let app = &state.apps[i];
        let name = picture(&app.name);
        let running = state.running.contains(&app.path());
        let delay = 60.0 * i as f64;
        if fp::film_frame(name, before - delay, running)
            == fp::film_frame(name, self.motion_ms - delay, running)
        {
            return None;
        }
        let r = cell.rect(self.scroll);
        let side = fp::px(picture_side(cell)) + 2;
        // (the optical move may put the picture up to a dot's air outside its box)
        let left = r.x0 + fp::px(layout::PAD_LG) - fp::px(space::S4);
        let bottom = r.y1 - fp::px(layout::PAD_LG) + fp::px(space::S4);
        let area = Rect::new(left, bottom - side - fp::px(space::S8), left + side + fp::px(space::S8), bottom).intersect(Rect::new(
            0,
            0,
            violet::W as i32,
            violet::H as i32,
        ));
        (!area.is_empty()).then_some(area)
    }

    /// Where a tile's picture is drawn (with the air a swelling dot may take), for a tile
    /// that moves with a sound.
    pub fn picture_rect(&self, i: usize) -> Option<Rect> {
        let cell = self.cells.get(i)?;
        let r = cell.rect(self.scroll);
        let side = fp::px(picture_side(cell)) + 2 * fp::px(space::S4);
        let pad = fp::px(layout::PAD_LG) - fp::px(space::S4);
        let area = if cell.height == 1 {
            Rect::new(r.x1 - pad - side, r.y0, r.x1 - pad, r.y1)
        } else {
            Rect::new(r.x0 + pad, r.y1 - pad - side, r.x0 + pad + side, r.y1 - pad)
        };
        let area = area.intersect(r).intersect(Rect::new(0, 0, violet::W as i32, violet::H as i32));
        (!area.is_empty()).then_some(area)
    }

    pub fn tile_rect(&self, i: usize) -> Option<Rect> {
        self.cells.get(i).map(|cell| cell.rect(self.scroll))
    }
}

/// The picture on a tile: 32 in a row, 48 on a tile, and on the full-width tile 48 or 64
/// by the setting `fullIcon`.
fn picture_side(cell: &Cell) -> f32 {
    if cell.height == 1 {
        size::ICON_LG
    } else if cell.width == 4 && fp::look().is("fullIcon", "large") {
        space::S64
    } else {
        space::S48
    }
}

fn picture(id: &str) -> &str {
    let id = id.strip_prefix(crate::edit::SUGGEST).unwrap_or(id);
    match id {
        "locomo" => "music",
        "ladybird" => "browser",
        "violet-repos" => "store",
        "obskura" => "camera",
        "buzz" => "messages",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cross_in_the_field_clears_it_and_the_rest_of_the_field_is_the_field() {
        let mut home = Home::new();
        home.searching = true;
        let f = field();
        let (right, left, mid) = (f.x1 - 10, f.x0 + 20, (f.y0 + f.y1) / 2);
        assert_eq!(home.hit(&[], right, mid), Some(SEARCH), "no text: no cross, the field");
        home.query = "wet".into();
        assert_eq!(home.hit(&[], right, mid), Some(CLEAR));
        assert_eq!(home.hit(&[], left, mid), Some(SEARCH));
    }
}


#[cfg(test)]
mod phone_tests {
    use super::*;

    #[test]
    fn the_phone_starts_with_five_full_seven_tenths_half_and_the_rest_quarter() {
        let n = 14;
        let sizes: Vec<TileSize> = (0..n).map(|i| phone_size(i, n)).collect();
        assert_eq!(sizes.iter().filter(|s| **s == TileSize::Full).count(), 5);
        let half = sizes.iter().filter(|s| **s == TileSize::Half).count();
        let quarter = sizes.iter().filter(|s| **s == TileSize::Quarter).count();
        assert_eq!((half, quarter), (6, 3), "{sizes:?}");
        assert_eq!(sizes[0], TileSize::Full);
    }
}
