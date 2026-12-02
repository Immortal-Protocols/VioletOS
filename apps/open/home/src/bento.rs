//! Faceplate Home. Grid coordinates and sizes are in the reference's 360 × 800 space.
use crate::ui::{App, State, WifiStatus};
use std::collections::HashMap;
use violet::faceplate::{
    self as fp, palette,
    tokens::{device, layout, size, space, text},
    Typography,
};
use violet::{Canvas, Rect};

pub const FIELD_Y: f32 = device::HANDSET.safe_top + layout::SEAM;
pub const GRID_Y: f32 = FIELD_Y;
const RESULTS_Y: f32 = FIELD_Y + size::CONTROL_MD + layout::SEAM;
const WIDTH: f32 = device::HANDSET.width;
const DECK: f32 = WIDTH - 2.0 * layout::MARGIN;
const STEP: f32 = (DECK + layout::SEAM) / layout::COLS_COMPACT;
pub const ASK: usize = usize::MAX - 7;
pub const SEARCH: usize = usize::MAX - 6;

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
            GRID_Y + self.row as f32 * STEP - scroll,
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
        let default = if i == 0 {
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
    pub lifted: Option<(String, i32, i32)>,
    pub over_remove: bool,
    pub index: bool,
    pub scroll: f32,
    pub searching: bool,
    pub query: String,
    pub keyboard: violet::keyboard::Keyboard,
    pub motion_ms: f64,
}

impl Home {
    pub fn new() -> Self {
        Self {
            fonts: Typography::load(),
            cells: Vec::new(),
            layout: crate::edit::Layout::load(),
            editing: false,
            lifted: None,
            over_remove: false,
            index: false,
            scroll: 0.0,
            searching: false,
            query: String::new(),
            keyboard: violet::keyboard::Keyboard::with_action("search"),
            motion_ms: 0.0,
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
        (GRID_Y + STEP * rows as f32 - layout::SEAM + device::HANDSET.safe_bottom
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
        if self.searching && field().contains(x, y) {
            return Some(SEARCH);
        }
        if self.searching && mic().contains(x, y) {
            return Some(crate::ui::MIC);
        }
        if y < fp::px(GRID_Y) {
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
        canvas.fill(canvas.clip(), palette::CHASSIS);
        let visible = canvas.clip().intersect(Rect::new(
            0,
            fp::px(GRID_Y),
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
                fp::plate(canvas, r, palette::KEY);
                let top = r.y0 as f32 / fp::SCALE;
                let center = (r.x0 + r.x1) as f32 / (2.0 * fp::SCALE);
                let title = crate::ui::display_label(&state.apps[i]);
                let height = r.height() as f32 / fp::SCALE;
                fp::application_picture(
                    canvas,
                    picture(&state.apps[i].name),
                    0,
                    center - size::ICON_LG / 2.0,
                    top + (height - size::ICON_LG - layout::PAD_LG) / 2.0,
                    size::ICON_LG,
                    palette::INK_2,
                );
                canvas.set_clip(visible.intersect(r.inset(fp::px(layout::SEAM))));
                self.fonts.label(
                    canvas,
                    text::FINE,
                    title,
                    center - self.fonts.width(text::FINE, title) / 2.0,
                    top + height - space::S8 - text::FINE.line,
                    palette::INK_2,
                );
                canvas.set_clip(visible);
            }
            if !self.query.trim().is_empty() {
                let rect = self.ask(self.results(&state.apps).len());
                let y = rect.y0 as f32 / fp::SCALE;
                fp::plate(canvas, rect, palette::LEVEL);
                for (i, h) in [6., 12., 16., 9., 4.].iter().enumerate() {
                    canvas.round_rect(
                        fp::bounds(28. + 4. * i as f32, y + 32. - h / 2., 2., *h),
                        2.,
                        palette::ACCENT,
                    )
                }
                self.fonts.label(
                    canvas,
                    text::LABEL,
                    "Ask the agent",
                    58.,
                    y + 22.,
                    palette::INK_2,
                );
                canvas.set_clip(visible.intersect(rect.inset(fp::px(layout::PAD_LG))));
                self.fonts.label(
                    canvas,
                    text::LABEL,
                    &self.query,
                    64. + self.fonts.width(text::LABEL, "Ask the agent"),
                    y + 22.,
                    palette::INK_1,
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
                } else if self.editing {
                    let phase =
                        (self.motion_ms + i as f64 * 37.0) / (if i % 2 == 0 { 140. } else { 160. });
                    r = r.offset(0, (phase * std::f64::consts::PI).sin().round() as i32);
                }

                if !r.touches(visible) {
                    continue;
                }
                let pressed = state.pressed == Some(i);
                let ink = if pressed {
                    palette::INK_1
                } else {
                    palette::INK_2
                };
                fp::plate(
                    canvas,
                    if pressed {
                        r.inset(fp::px(fp::tokens::press::TRAVEL))
                    } else {
                        r
                    },
                    if pressed {
                        palette::KEY_PRESSED
                    } else {
                        palette::KEY
                    },
                );
                let x = r.x0 as f32 / fp::SCALE;
                let y = r.y0 as f32 / fp::SCALE;
                let w = r.width() as f32 / fp::SCALE;
                let h = r.height() as f32 / fp::SCALE;
                let bar = cell.height == 1;
                let style = if self.index {
                    text::READOUT_SM
                } else if !bar && cell.width == 4 {
                    text::TITLE
                } else {
                    text::HEADING
                };
                let side = if bar {
                    size::ICON_LG
                } else if cell.width == 4 {
                    space::S64
                } else {
                    space::S48
                };
                let pic_x = if bar {
                    x + w - layout::PAD_LG - side
                } else {
                    x + layout::PAD_LG
                };
                let pic_y = if bar {
                    y + (h - side) / 2.0
                } else {
                    y + h - layout::PAD_LG - side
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
                        palette::ACCENT,
                    );
                }
                let name = picture(&app.name);
                let frame = fp::film_frame(name, self.motion_ms - 60.0 * i as f64, running);
                if !(bar && self.editing && !self.index) {
                    fp::application_picture(canvas, name, frame, pic_x, pic_y, side, ink);
                }
                if self.editing && self.lifted.is_none() && !self.index {
                    let key = self.size_key(i).unwrap();
                    fp::plate(canvas, key, palette::CHASSIS);
                    let cell = self.cells[i];
                    for row in 0..2 {
                        for col in 0..4 {
                            let active = row < cell.height && col < cell.width;
                            let ink = if active {
                                palette::INK_1
                            } else {
                                violet::canvas::mix(
                                    palette::CHASSIS,
                                    palette::LINE_STRONG,
                                    (palette::LINE_STRONG >> 24) as f32 / 255.,
                                )
                            };
                            let x = key.x0 as f32 / fp::SCALE + 4. + col as f32 * 6.;
                            let y = key.y0 as f32 / fp::SCALE + 7. + row as f32 * 6.;
                            canvas.round_rect(fp::bounds(x, y, 4., 4.), fp::SCALE, ink);
                        }
                    }
                }
            }
        }
        canvas.set_clip(previous.intersect(clip));
        if let Some(time) = &state.now {
            self.fonts.label(
                canvas,
                text::CAPTION,
                &format!("{}:{:02}", time.hour, time.minute),
                layout::INSET,
                space::S8,
                palette::INK_1,
            );
        }
        if state.wifi == WifiStatus::Connected {
            fp::icon(
                canvas,
                "wifi",
                WIDTH - layout::INSET - 2.0 * size::ICON_XS - space::S8,
                space::S8,
                size::ICON_XS,
                palette::INK_1,
            );
        }
        if state.battery >= 0 {
            fp::icon(
                canvas,
                "battery",
                WIDTH - layout::INSET - size::ICON_XS,
                space::S8,
                size::ICON_XS,
                palette::INK_1,
            );
        }
        if self.searching {
            fp::plate(canvas, field(), palette::KEY);
            let placeholder = self.query.is_empty();
            self.fonts.label(
                canvas,
                text::LABEL,
                if placeholder {
                    "Search or ask"
                } else {
                    &self.query
                },
                layout::INSET,
                FIELD_Y + (size::CONTROL_MD - text::LABEL.line) / 2.0,
                if placeholder {
                    palette::INK_3
                } else {
                    palette::INK_1
                },
            );
            fp::plate(canvas, mic(), palette::ACCENT);
            fp::icon(
                canvas,
                "mic",
                WIDTH - layout::MARGIN - (size::CONTROL_MD + size::ICON_SM) / 2.0,
                FIELD_Y + (size::CONTROL_MD - size::ICON_SM) / 2.0,
                size::ICON_SM,
                palette::ON_ACCENT,
            );
        }
        if self.editing {
            let remove = self
                .lifted
                .as_ref()
                .is_some_and(|(id, _, _)| !crate::edit::protected(id));
            let caption = if remove { "Remove" } else { "Done" };
            let key = Self::done();
            fp::plate(
                canvas,
                key,
                if remove {
                    palette::FAULT
                } else {
                    palette::STRONG
                },
            );
            self.fonts.label(
                canvas,
                text::LABEL,
                caption,
                (WIDTH - self.fonts.width(text::LABEL, caption)) / 2.,
                key.y0 as f32 / fp::SCALE + (size::CONTROL_MD - text::LABEL.line) / 2.,
                palette::ON_STRONG,
            );
        }
        if let Some(sheet) = &state.sheet {
            crate::sheet::draw_sheet(canvas, legacy_fonts, sheet);
        }
        canvas.set_clip(previous);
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
        let side = fp::px(if cell.width == 4 {
            space::S64
        } else {
            space::S48
        });
        let left = r.x0 + fp::px(layout::PAD_LG);
        let bottom = r.y1 - fp::px(layout::PAD_LG);
        let area = Rect::new(left, bottom - side, left + side, bottom).intersect(Rect::new(
            0,
            fp::px(GRID_Y),
            violet::W as i32,
            violet::H as i32,
        ));
        (!area.is_empty()).then_some(area)
    }

    pub fn tile_rect(&self, i: usize) -> Option<Rect> {
        self.cells.get(i).map(|cell| cell.rect(self.scroll))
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
