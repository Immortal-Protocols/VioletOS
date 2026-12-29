//! Faceplate Home. Grid coordinates and sizes are in the reference's 360 × 800 space.
use crate::dress;
use crate::ui::{App, State, WifiStatus};
use std::cell::RefCell;
use std::collections::HashMap;
use violet::faceplate::{
    self as fp,
    interactions::first_run,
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

/// What is said at the top of the glass is 44 deep (version 14 of the canvas, 401; apps/open/topedge/src/card.rs `BEAD`): Home begins 4 under
/// it, so that a word up there never lies on a tile.
const UNDER_TOP: f32 = 48.0;

/// Where Home's first thing begins: under what stands at the top, or under the search field when it is always there.
pub fn top_y() -> f32 {
    if bar_always() { RESULTS_Y } else { UNDER_TOP }
}

/// Where the tiles begin: at Home's top, or under the update / build banners while they are there.
pub fn grid_y() -> f32 {
    top_y() + crate::update_card::room() + crate::mac_offer::room() + crate::build::room()
}
const WIDTH: f32 = device::HANDSET.width;
const DECK: f32 = WIDTH - 2.0 * layout::MARGIN;
const STEP: f32 = (DECK + layout::SEAM) / layout::COLS_COMPACT;
/// (9 Dec, the owner: "redesign the top bar to search stuff with the suggested apps, cleaner and in our
/// style"; faceplate 735a42b os/looks.css `.os-sgroup`, `.os-sugg`, `.os-srow`, `.os-saskkey`) search in
/// Studio: 20 under the 52 field the group's line (14/20, 44 % ink), 12 under it (its margin 8 and the
/// page's gap 4) one card of four applications (picture over name) or the rows that match (64 high, 4
/// apart), and the agent's black key 20 under them (the gap 4 and its margin 16; 63 high, corner 19).
/// (9 Dec, measured in the page: the card 144 to 260, 18 8 14 in; each application a key 80 by 84, 4 in,
/// its picture's box 44 high with the 32 picture in its middle, the name 10 under the box)
const S_LABEL_Y: f32 = FIELD_Y + STUDIO_FIELD_H + 20.0;
const S_BODY_Y: f32 = S_LABEL_Y + 32.0;
const S_CARD_H: f32 = 116.0;
/// An application in the card: its key's top in the card, its height, its picture's and its name's tops
/// in the key.
const S_APP_TOP: f32 = 18.0;
const S_APP_H: f32 = 84.0;
const S_APP_PICTURE: f32 = 10.0;
const S_APP_NAME: f32 = 58.0;
const S_ROW_H: f32 = 64.0;
/// So many of them that the agent's key stands clear of the keyboard under them. (There were five, and most of it was under that: since notes are found as well there are as many quite often.)
const S_ROWS: usize = 4;
const S_KEY_H: f32 = 63.0;
pub const FOOT_ROOM: f32 = 92.0;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub column: usize,
    pub row: usize,
    pub width: usize,
    pub height: usize,
}

impl TileSize {
    /// The next one, by a tap on a tile that is held (board.rs): whole, half, a quarter, and whole again.
    pub fn next(self) -> TileSize {
        match self {
            TileSize::Full => TileSize::Half,
            TileSize::Half => TileSize::Quarter,
            TileSize::Quarter => TileSize::Full,
        }
    }
    /// The three, from the smallest on: what the corner of a tile is pulled through (board.rs).
    pub const ALL: [TileSize; 3] = [TileSize::Quarter, TileSize::Half, TileSize::Full];
    /// Columns of four and rows of one module: half the glass wide and as high as that, twice as wide, or half as high. (The owner, 28 December: "for the quarter apps, they are not quarter in width but half in height and half in width,
    /// remember". For a day a quarter was a strip as high as the others.)
    pub fn modules(self) -> (usize, usize) {
        match self {
            TileSize::Full => (4, 2),
            TileSize::Half => (2, 2),
            TileSize::Quarter => (2, 1),
        }
    }
    /// So wide and high (points).
    pub fn large(self) -> [f32; 2] {
        let (w, h) = self.modules();
        [w, h].map(|n| STEP * n as f32 - layout::SEAM)
    }
}

impl Cell {
    /// The columns and rows it takes.
    pub fn dims(self) -> (usize, usize) {
        (self.width, self.height)
    }
    /// Its inner side, at whose lower corner a finger can pull it (board.rs): the right one (1), and of one that stands at the glass's right edge the left one (-1), for only there is room for it to get wider.
    pub fn inner(self) -> f32 {
        if self.column >= 2 { -1.0 } else { 1.0 }
    }
    /// Which comes before which for somebody who reads Home: row after row, and of two that stand over each other in the place of one the upper one first.
    pub fn read(self) -> (usize, usize, usize) {
        (self.row / 2, self.column, self.row)
    }
    /// Where the tile stands with Home scrolled by `scroll`: its place at rest moved up by the
    /// whole device pixels of the scroll. (Rounded together, `round(2y − 2s)`, a tie rounded
    /// another way than `2y − round(2s)` and a whole row of tiles stood a pixel off the rows
    /// moved into place beside it: diag-perf perf-3.)
    pub fn rect(self, scroll: f32) -> Rect {
        self.rest().offset(0, -fp::px(scroll))
    }

    /// Where the tile stands with Home at rest.
    pub fn rest(self) -> Rect {
        fp::bounds(
            layout::MARGIN + self.column as f32 * STEP,
            grid_y() + self.row as f32 * STEP,
            self.width as f32 * STEP - layout::SEAM,
            self.height as f32 * STEP - layout::SEAM,
        )
    }
}

/// A scroll on the nearest whole device pixel: Home is always drawn at one, so everything on
/// it moves by whole device pixels together and a strip drawn as it scrolls is the picture
/// Home drawn whole would be (diag-perf perf-3).
pub fn snap(scroll: f32) -> f32 {
    (scroll * fp::SCALE).round() / fp::SCALE
}

/// `scroll` between 0 and `max` on a whole device pixel (never past `max`).
pub fn snap_within(scroll: f32, max: f32) -> f32 {
    let max = max.max(0.0);
    let s = snap(scroll.clamp(0.0, max));
    if s > max { (max * fp::SCALE).floor() / fp::SCALE } else { s }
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

/// The first place for a tile of so many columns and rows, from this pair of rows on, in one of these columns.
fn place(used: &[[Option<usize>; 4]], (width, height): (usize, usize), from: usize, columns: &[usize]) -> Cell {
    let mut all = (from..).flat_map(|pair| columns.iter().flat_map(move |&column| (0..=2 - height).map(move |low| Cell { row: 2 * pair + low, column, width, height })));
    all.find(|&t| free(used, t)).unwrap()
}
/// The order of the tiles, which stand in `cells`, once tile `i` stands in `own` (None: nowhere any more): all others keep their column and go up or down in it as far as they have to, so nobody passes another one. (What is free at the end of
/// a column is closed by whoever fits there first, as everywhere: `pack`.)
pub fn around(cells: &[Cell], i: usize, own: Option<Cell>) -> Vec<usize> {
    let mut used = Vec::new();
    let mut stand: Vec<(Cell, usize)> = own.map(|c| (c, i)).into_iter().collect();
    if let Some(own) = own {
        take(&mut used, own, i);
    }
    let mut read: Vec<usize> = (0..cells.len()).filter(|&k| k != i).collect();
    read.sort_by_key(|&k| cells[k].read());
    for k in read {
        let at = place(&used, cells[k].dims(), 0, &[cells[k].column]);
        take(&mut used, at, k);
        stand.push((at, k));
    }
    stand.sort_by_key(|s| s.0.read());
    stand.into_iter().map(|s| s.1).collect()
}

/// The phone's own Home at first (the owner, 3 December): five tiles the full width, spread
/// down the page, and of the others seven in ten half the width and two rows high, the rest a
/// quarter (in pairs, so the rows close). The design's (one full, a few halves) stays on the
/// Mac, where its scenes are drawn. A tile the owner has sized keeps its size.
pub fn size_of(app: &App, sizes: &HashMap<String, TileSize>) -> TileSize {
    sizes.get(&app.name).copied().unwrap_or(TileSize::Half)
}

/// Pack tiles into the 4-column bento grid (or `4×1` index rows when `index == true`).
/// A tile is half the glass wide (`2×2`) unless its owner has made it another size, and takes the first place that is large enough: so what is small closes the rows. What is two rows high begins with a pair of rows, so names stand on one
/// line across all of it; two quarters stand over each other in the place of one half, and one alone leaves the room under it free only until there is another.
pub fn pack(apps: &[App], sizes: &HashMap<String, TileSize>, index: bool) -> Vec<Cell> {
    pack_from(apps, sizes, index, None)
}
/// The same, but the one of that name is in no row before that one.
fn pack_from(apps: &[App], sizes: &HashMap<String, TileSize>, index: bool, stays: Option<&(String, usize)>) -> Vec<Cell> {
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
        let (width, height) = size_of(app, sizes).modules();
        let first = stays.filter(|s| s.0 == app.name).map_or(0, |s| s.1 / 2);
        let tile = place(&used, (width, height), first, if width == 4 { &[0] } else { &[0, 2] });
        take(&mut used, tile, i);
        cells.push(tile);
    }
    cells
}

pub fn field() -> Rect {
    if fp::studio::on() {
        // (the field of every application and of both stores: violet::faceplate::kit `field`)
        return fp::bounds(layout::MARGIN, FIELD_Y, DECK, STUDIO_FIELD_H);
    }
    fp::bounds(
        layout::MARGIN,
        FIELD_Y,
        DECK - size::CONTROL_MD - layout::SEAM,
        size::CONTROL_MD,
    )
}

pub fn mic() -> Rect {
    if fp::studio::on() {
        // (9 Dec, the owner: "for the search function I want to remove the dictate icon up top") no
        // microphone key in Studio's field: nowhere to touch
        return Rect::new(0, 0, 0, 0);
    }
    fp::bounds(
        WIDTH - layout::MARGIN - size::CONTROL_MD,
        FIELD_Y,
        size::CONTROL_MD,
        size::CONTROL_MD,
    )
}

/// Studio's search field, in the measures of every field of the phone (kit.rs): its height, where its words begin and how much room they have, and the middle of the cross that clears it with half
/// its size. (27 December: it was 52 high with a grey disc round its cross, and no other field was.)
const STUDIO_FIELD_H: f32 = fp::studio::SEARCH_H;
const STUDIO_WORDS_X: f32 = layout::MARGIN + 8.0 + fp::kit::SIGN_IN + fp::kit::SIGN;
/// (so far before the cross that a finger on that is not on the words)
const STUDIO_ROOM: f32 = STUDIO_CLEAR.0 - 24.0 - STUDIO_WORDS_X;
const STUDIO_CLEAR: (f32, f32) = (WIDTH - layout::MARGIN - fp::kit::SIGN_IN - fp::kit::SIGN / 2.0, fp::kit::SIGN / 2.0);
/// The applications search offers before anything is typed, after the ones used last
/// (os/shell.js `CORE`).
const CORE: [&str; 15] = ["music", "recorder", "calculator", "compass", "notes", "maps", "arcade", "chess", "meld", "health", "pixels", "missions", "myviolet", "store", "settings"];

/// Cached rasterized static tile sprite (frame == 0, unpressed, no live motion).
struct CachedTile {
    key: TileKey,
    canvas: Canvas,
}

#[derive(Clone, PartialEq, Eq)]
struct TileKey {
    look_id: usize,
    name: String,
    picture: String,
    label: String,
    dims: (usize, usize),
    w: i32,
    h: i32,
    lead: bool,
    running: bool,
    new_install: bool,
    index: bool,
}

#[derive(Default)]
#[derive(Clone, PartialEq, Eq)]
struct SetupKey {
    look_id: usize,
    setup: crate::ui::Setup,
    joining: bool,
    pressed: bool,
    ring_frame: i64,
    name: String,
}

#[derive(Default)]
struct TileCache {
    look_id: usize,
    names_gen: u64,
    names: HashMap<String, String>,
    entries: HashMap<String, CachedTile>,
    setup: Option<(SetupKey, Canvas)>,
}

impl TileCache {
    fn sync_names(&mut self) {
        let gen = crate::edit::names_gen();
        if self.names_gen != gen {
            self.names_gen = crate::edit::snapshot_names(&mut self.names);
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.setup = None;
    }
}

/// True when `/apps/{name}` is in `running`, without heap-allocating `format!("/apps/{name}")`.
#[inline]
fn has_running_app(running: &std::collections::HashSet<String>, name: &str) -> bool {
    if running.is_empty() {
        return false;
    }
    running.iter().any(|p| p.strip_prefix("/apps/") == Some(name))
}

pub struct Home {
    pub fonts: Typography,
    pub cells: Vec<Cell>,
    pub layout: crate::edit::Layout,
    /// Its tiles can be moved (board.rs, which draws them then).
    pub editing: bool,
    /// So much more room is under the last tiles while they can be moved: they can stand clear of what is at the foot then.
    pub foot_room: f32,
    /// Draw Home without its tiles.
    pub bare: bool,
    pub index: bool,
    pub scroll: f32,
    pub searching: bool,
    /// Search did itself what was typed (a timer): it closes.
    pub wished: bool,
    pub query: String,
    pub notes: crate::search::NoteIndex,
    pub keyboard: violet::keyboard::Keyboard,
    /// The caret of what is typed in search, and what is taken of it; and a finger beside that has just let go of it.
    pub field: violet::select::Field,
    pub let_go: bool,
    /// Something was put into the words or taken out of them by a finger: what is found is another.
    pub put: bool,
    pub motion_ms: f64,
    /// When Home came to the front once more, and which tile a finger touched last and when (`motion_ms`): the pictures of the marker
    /// set play from there, for a moment (marks.rs `plays`).
    pub shown_ms: Option<f64>,
    pub touched: Option<(String, f64)>,
    /// Draw Home without its search field: the pull-down moves the field as a layer of its own.
    pub bar_hidden: bool,
    /// Draw search's field without its caret: the picture a pull moves (the field is focused
    /// only once search has come to rest open; a caret riding a moving field, diag-look look-6).
    pub no_caret: bool,
    /// Draw Home without any pressed highlight (used by pull.rs without cloning `State`).
    pub unpressed: bool,
    /// Tiles whose application makes or hears sound move with it (by the application's name).
    pub live: HashMap<String, fp::Live>,
    /// What waits at the foot of the glass while the tiles can be moved, and as long as the trash keeps something (bins.rs).
    pub bins: crate::bins::Bins,
    /// (9 Dec) When the build on Home appeared (`motion_ms`): its picture draws itself from there.
    pub build_began: f64,
    /// The app that has just come, whose build the agent still says goes on (its title).
    pub come: Option<String>,
    /// The app that was only tried while it is being made (its title): `main.rs` `shown_once`.
    pub tried: Option<String>,
    /// Where the app that is being made stands among the tiles.
    making: Option<Cell>,
    /// The tile whose side is in the hand, and the row it stays in as long as it is (board.rs `pulls`).
    pub stays: Option<(String, usize)>,
    /// (9 Dec) How the agent's key moves (key.rs `Motion`): told what the agent does and each
    /// press; drawn as it stands at the frame's time.
    pub key_motion: crate::key::Motion,
    tile_cache: RefCell<TileCache>,
}

impl Home {
    pub fn new() -> Self {
        Self {
            fonts: Typography::load(),
            cells: Vec::new(),
            layout: crate::edit::Layout::load(),
            editing: false,
            foot_room: FOOT_ROOM,
            bare: false,
            index: false,
            scroll: 0.0,
            searching: false,
            wished: false,
            query: String::new(),
            notes: Default::default(),
            keyboard: violet::keyboard::Keyboard::with_action("search").leading(),
            field: violet::select::Field::new(256),
            let_go: false,
            put: false,
            motion_ms: 0.0,
            shown_ms: None,
            touched: None,
            bar_hidden: false,
            no_caret: false,
            unpressed: false,
            live: HashMap::new(),
            bins: Default::default(),
            build_began: 0.0,
            come: None,
            tried: None,
            making: None,
            stays: None,
            key_motion: Default::default(),
            tile_cache: RefCell::new(TileCache::default()),
        }
    }

    /// Drop cached static tile bitmaps (e.g. under memory pressure).
    pub fn clear_tile_cache(&self) {
        self.tile_cache.borrow_mut().clear();
    }

    /// Where every tile stands now, on the glass, by name.
    pub fn rects(&self, apps: &[App]) -> HashMap<String, Rect> {
        apps.iter()
            .zip(&self.cells)
            .map(|(a, c)| (a.name.clone(), c.rect(self.scroll)))
            .collect()
    }

    pub fn cell(&self, i: usize) -> Option<Cell> {
        self.cells.get(i).copied()
    }

    #[allow(dead_code)]
    pub fn arrange(&mut self, apps: &[App]) {
        self.pack(apps);
        self.scroll = snap_within(self.scroll, self.max_scroll());
    }

    pub fn arrange_for(&mut self, apps: &[App], state: &State) {
        self.pack(apps);
        self.scroll = snap_within(self.scroll, self.max_scroll_for(state));
    }

    /// The tiles' places; the app that is being made has one among them, behind Missions, where a new app comes in: it lands
    /// in its own place.
    fn pack(&mut self, apps: &[App]) {
        if !crate::build::among() {
            self.making = None;
            self.cells = pack_from(apps, &self.layout.sizes, self.index, self.stays.as_ref());
            return;
        }
        let at = usize::from(apps.first().is_some_and(|a| a.name == "missions"));
        let mut all = apps.to_vec();
        all.insert(at, App { name: String::from(".making"), title: String::new() });
        self.cells = pack_from(&all, &self.layout.sizes, self.index, self.stays.as_ref());
        self.making = Some(self.cells.remove(at));
    }

    /// Whether (x, y) of tile `i` (points, from its upper left corner) is on its name.
    pub fn on_name(&self, state: &State, i: usize, [x, y]: [f32; 2]) -> bool {
        let (Some(cell), Some(app)) = (self.cells.get(i), state.apps.get(i)) else { return false };
        let name = crate::edit::renamed(&app.name).unwrap_or_else(|| crate::ui::display_label(app).to_string());
        crate::tile::on_name(&self.fonts, &name, cell.dims(), [cell.rest().width() as f32 / fp::SCALE, cell.rest().height() as f32 / fp::SCALE], [x, y])
    }
    /// How large the tile of `id` is; and it is as large as that from now on.
    pub fn size(&self, id: &str) -> TileSize {
        self.layout.sizes.get(id).copied().unwrap_or(TileSize::Half)
    }
    pub fn sized(&mut self, id: &str, size: TileSize) {
        if size == TileSize::Half {
            self.layout.sizes.remove(id);
        } else {
            self.layout.sizes.insert(id.to_string(), size);
        }
    }
    /// Home's foot (Rounds 21 and 22): the tiles run to the bottom edge of the glass, with no
    /// strip and no soft edge there; at the end the last row rests `safe-bottom + 16` above the
    /// edge (os.css: the tiles' `safe-bottom + 8` and the display's 8 under them), 28 on the
    /// handset.
    pub fn foot() -> f32 {
        device::HANDSET.safe_bottom + space::S8 + space::S8
    }

    pub fn max_scroll(&self) -> f32 {
        self.max_scroll_extra(crate::key::room().max(crate::sits::room()).max(if self.editing { self.foot_room } else { 0.0 }), 0.0)
    }

    pub fn max_scroll_for(&self, state: &State) -> f32 {
        if !self.searching && !self.editing && state.setup_shown() {
            // Setup footer replaces the agent's key while visible; do not double-count `key::room()`.
            self.max_scroll_extra(0.0, Self::setup_clearance())
        } else {
            self.max_scroll()
        }
    }

    fn max_scroll_extra(&self, key_room: f32, extra: f32) -> f32 {
        let rows = self
            .cells
            .iter()
            .chain(&self.making)
            .map(|t| t.row + t.height)
            .max()
            .unwrap_or(0);
        (grid_y() + STEP * rows as f32 - layout::SEAM + Self::foot() + Self::room() + key_room + extra - device::HANDSET.height)
            .max(0.0)
    }

    /// Logical vertical room added below the bento grid while the onboarding card is up (in
    /// Studio `firstRun.room`: Home keeps 104 free under its last tile).
    pub fn setup_clearance() -> f32 {
        if fp::studio::on() { first_run::ROOM } else { 178.0 }
    }

    /// (9 Dec, faceplate e5e53c9 `firstRun`, os/looks.css `.os-setup`) In Studio the first run
    /// stands at Home's foot as every foot does: no card; from the top of its 16 of fade (the
    /// tiles go into the page there) to the bottom of the glass: 16 of padding, the line 14/20,
    /// 12, the key 63 high, 24 under it.
    const SETUP_KEY_H: f32 = 63.0;
    const SETUP_UNDER: f32 = 12.0; // (9 Dec, interactions.foot: 12 under, as at its sides)
    const SETUP_GAP: f32 = 12.0;
    pub const SETUP_FADE: f32 = 16.0;
    /// In Studio the tiles go out of sight before it over so much: what stands there has the page's own ground.
    const SETUP_SOFT: f32 = 20.0;

    /// Onboarding card bounds at the foot of Home (Faceplate logical grid -> px); in Studio the
    /// whole foot (its fade, the line and the key).
    pub fn setup_card_rect() -> Rect {
        if fp::studio::on() {
            let top = device::HANDSET.height - Self::SETUP_UNDER - Self::SETUP_KEY_H - Self::SETUP_GAP - 20.0 - Self::SETUP_SOFT;
            return fp::bounds(0.0, top, WIDTH, device::HANDSET.height - top);
        }
        let w = WIDTH - 2.0 * layout::MARGIN;
        let h = 154.0;
        let y = device::HANDSET.height - 16.0 - h;
        fp::bounds(layout::MARGIN, y, w, h)
    }

    /// Accent button inside the onboarding card; in Studio the black key at the foot (Home's
    /// padding from each side, 63 high, 24 over the bottom of the glass).
    pub fn setup_button_rect() -> Rect {
        if fp::studio::on() {
            let pad = layout::MARGIN;
            return fp::bounds(pad, device::HANDSET.height - Self::SETUP_UNDER - Self::SETUP_KEY_H, WIDTH - 2.0 * pad, Self::SETUP_KEY_H);
        }
        let card = Self::setup_card_rect();
        let pad = layout::PAD_LG;
        let btn_h = 48.0;
        let x = card.x0 as f32 / fp::SCALE + pad;
        let w = card.width() as f32 / fp::SCALE - 2.0 * pad;
        let y = card.y1 as f32 / fp::SCALE - pad - btn_h;
        fp::bounds(x, y, w, btn_h)
    }

    pub fn hit_with(&self, state: &State, x: i32, y: i32) -> Option<usize> {
        if let Some(changed) = state.changed.as_ref().filter(|_| self.key_stands(state)) {
            if changed.undo_rect(&self.fonts).contains(x, y) {
                return Some(crate::ui::CHANGED_UNDO);
            }
            if crate::changed::Changed::rect().contains(x, y) {
                return Some(crate::ui::CHANGED);
            }
        }
        // (9 Dec) the agent's key over Home's foot: the bar's microphone, the key
        if let Some(l) = self.key_layout(state) {
            if l.mic_rect().is_some_and(|r| r.contains(x, y)) {
                return Some(crate::ui::AGENT_MIC);
            }
            if l.key_rect().contains(x, y) {
                return Some(crate::ui::AGENT_KEY);
            }
        }
        if !self.searching
            && !self.editing
            && state.setup_shown()
            && Self::setup_card_rect().contains(x, y)
        {
            // (in Studio only the key: the plain page round it takes the touch, as the foot's
            // own box does, and nothing under it)
            if fp::studio::on() && !Self::setup_button_rect().contains(x, y) {
                return None;
            }
            return Some(crate::ui::SETUP);
        }
        self.hit(&state.apps, x, y)
    }

    /// Room given at Home's foot for the pictures of the top edge (`VIOLET_HOME_ROOM`, logical;
    /// none on the phone): the reference's pictures of a scrolled Home give the grid 500 at its
    /// foot (tools/export-handoff.mjs `paddingBottom`) so that it can be scrolled by 96 or 215.
    fn room() -> f32 {
        static ROOM: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
        *ROOM.get_or_init(|| std::env::var("VIOLET_HOME_ROOM").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0))
    }

    fn results(&self, apps: &[App]) -> Vec<usize> {
        if !self.query.trim().is_empty() {
            let mut cache = self.tile_cache.borrow_mut();
            cache.sync_names();
            return crate::search::rank(apps, &cache.names, &self.notes, &self.query, if fp::studio::on() { S_ROWS } else { 8 });
        }
        let mut all: Vec<_> = (0..apps.len()).filter(|&i| crate::search::installed(&apps[i])).collect();
        if fp::studio::on() {
            // (os/shell.js: the four used last, then the system's own in its order)
            let alias = |n: &str| match n { "locomo" => "music", "faceplate-notes" => "notes", "violet-repos" => "store", o => o }.to_string();
            let rank = |a: &App| {
                let n = alias(&a.name);
                match self.layout.recent.iter().position(|r| alias(r) == n) {
                    Some(k) => k,
                    None => 100 + CORE.iter().position(|c| *c == n).unwrap_or(100),
                }
            };
            all.sort_by_key(|&i| (rank(&apps[i]), i));
        }
        all.truncate(4);
        all
    }

    /// Where result `row` stands: in Studio a column of the card (nothing written) or a row.
    fn result_at(&self, row: usize) -> Rect {
        if fp::studio::on() {
            return if self.query.trim().is_empty() {
                fp::bounds(layout::MARGIN + 8.0 + row as f32 * (DECK - 16.0) / 4.0, S_BODY_Y + S_APP_TOP, (DECK - 16.0) / 4.0, S_APP_H)
            } else {
                fp::bounds(layout::MARGIN, S_BODY_Y + row as f32 * (S_ROW_H + 4.0), DECK, S_ROW_H)
            };
        }
        Self::result_rect(row)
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
            if fp::studio::on() {
                if mic().offset(0, dy).contains(x, y) {
                    return Some(crate::ui::MIC);
                }
                let c = fp::px(STUDIO_CLEAR.0);
                if !self.query.is_empty() && f.contains(x, y) && (c - fp::px(26.0)..f.x1).contains(&x) {
                    return Some(CLEAR);
                }
            } else if !self.query.is_empty() && f.contains(x, y) && x >= f.x1 - fp::px(size::CONTROL_MD) {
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
                .find_map(|(row, i)| self.result_at(row).contains(x, y).then_some(i));
        }
        // Compact Studio update card right under the header (not in edit mode)
        if !self.editing && self.update_rect().is_some_and(|r| r.contains(x, y)) {
            return Some(crate::ui::UPDATE);
        }
        // Personal "From your Mac" staged offer card right below update_card (not in edit mode)
        if !self.editing {
            if let Some(r) = self.mac_offer_rect() {
                if crate::mac_offer::dismiss_rect(r).contains(x, y) {
                    return Some(crate::ui::MAC_OFFER_DISMISS);
                }
                if r.contains(x, y) {
                    return Some(crate::ui::MAC_OFFER);
                }
            }
        }
        // (9 Dec) the build on Home, first (not in edit mode, where only the tiles are moved)
        if !self.editing && self.build_rect().is_some_and(|r| r.contains(x, y)) {
            return Some(crate::ui::BUILD);
        }
        self.cells
            .iter()
            .enumerate()
            .position(|(_, t)| t.rect(self.scroll).contains(x, y))
    }

    /// (9 Dec) Whether the agent's key stands at Home's foot (key.rs): the look has one, and
    /// Home is at rest (not searching, not in edit mode, no first-run card there).
    pub fn key_stands(&self, state: &State) -> bool {
        (crate::key::form().is_some() || state.changed.is_some()) && !self.searching && !self.editing && !state.setup_shown()
    }

    /// The agent's key as it stands now, saying what the agent does.
    pub fn key_layout(&self, state: &State) -> Option<crate::key::Layout> {
        // (what the OS Store changed takes its place for a while: changed.rs)
        let form = crate::key::form().filter(|_| self.key_stands(state) && state.changed.is_none())?;
        Some(crate::key::layout(form, &crate::key::doing(state, std::time::Instant::now()), &self.fonts))
    }

    /// The key over what is drawn in `canvas` within its clip (its fade blended over it once):
    /// after something drew over Home's foot by itself (a tile pressed or landing there).
    pub fn draw_agent_key(&self, canvas: &mut Canvas, state: &State) {
        if let Some(changed) = state.changed.as_ref().filter(|_| self.key_stands(state)) {
            return changed.draw(canvas, &self.fonts, self.is_pressed(state, crate::ui::CHANGED_UNDO));
        }
        if let Some(l) = self.key_layout(state) {
            // (a press shows as the key's pulse, key.rs `Motion::press`, told by main.rs)
            let doing = crate::key::doing(state, std::time::Instant::now());
            crate::key::draw(canvas, &self.fonts, &l, &doing, &self.key_motion, violet::frame::time(), self.motion_ms / 1000.0);
        }
    }

    /// (9 Dec) Where the agent's key is drawn while it moves (its width, words, line or pulse):
    /// the rows it stands in, across the screen, with room for its pulse.
    pub fn key_moving(&self, state: &State) -> Option<Rect> {
        self.key_row(state).filter(|_| self.key_motion.moving(violet::frame::time()))
    }

    /// The same, moving or not.
    pub fn key_row(&self, state: &State) -> Option<Rect> {
        let (_, y, _, h) = self.key_layout(state)?.key;
        Some(fp::bounds(0.0, y - 14.0, crate::key::SCREEN_W, h + 28.0).intersect(crate::key::area()))
    }

    /// Where the key's ring shows another frame than it did at `before` (ms): every
    /// `key::RING_EVERY` while it moves (not with reduced motion: it stands then).
    pub fn changed_key(&self, state: &State, before: f64) -> Option<Rect> {
        let l = self.key_layout(state)?;
        if fp::look().settings.is("reduce", "on") || (before / crate::key::RING_EVERY).floor() == (self.motion_ms / crate::key::RING_EVERY).floor() {
            return None;
        }
        Some(l.ring_rect())
    }

    /// Compact Studio update card box on the glass, while it is there (update_card.rs).
    pub fn update_rect(&self) -> Option<Rect> {
        crate::update_card::shown().then(|| crate::update_card::rest(top_y()).offset(0, -fp::px(self.scroll)))
    }

    /// Where the update card's squiggly icon shows another boil frame than it did at `before` (ms).
    pub fn changed_update(&self, state: &State, before: f64) -> Option<Rect> {
        state.update.as_ref()?;
        let r = self.update_rect()?;
        if crate::update_card::frame(self.since_shown(before)) == crate::update_card::frame(self.since_shown(self.motion_ms)) {
            return None;
        }
        let area = crate::update_card::icon_area(r).intersect(r).intersect(Rect::new(0, 0, violet::W as i32, violet::H as i32));
        (!area.is_empty()).then_some(area)
    }

    /// (9 Dec) The build on Home's box on the glass, while it is there (build.rs).
    /// Personal "From your Mac" staged offer card right below `update_card` (`mac_offer.rs`).
    pub fn mac_offer_rect(&self) -> Option<Rect> {
        crate::mac_offer::shown().then(|| crate::mac_offer::rest(top_y() + crate::update_card::room()).offset(0, -fp::px(self.scroll)))
    }

    pub fn build_rect(&self) -> Option<Rect> {
        if let Some(cell) = self.making {
            return Some(cell.rect(self.scroll));
        }
        crate::build::shown().then(|| crate::build::rest(top_y() + crate::update_card::room() + crate::mac_offer::room()).offset(0, -fp::px(self.scroll)))
    }

    /// Where the build on Home's picture shows another frame than it did at `before` (ms).
    pub fn changed_build(&self, state: &State, before: f64) -> Option<Rect> {
        let b = state.build.as_ref()?;
        let r = self.build_rect()?;
        if crate::build::frame(b, before - self.build_began) == crate::build::frame(b, self.motion_ms - self.build_began) {
            return None;
        }
        let area = crate::build::picture_area(r, self.making.map(|cell| cell.dims())).intersect(r).intersect(Rect::new(0, 0, violet::W as i32, violet::H as i32));
        (!area.is_empty()).then_some(area)
    }

    #[inline]
    fn is_pressed(&self, state: &State, id: usize) -> bool {
        !self.unpressed && state.pressed == Some(id)
    }

    /// Home, or its search, within `clip`; and over the words of the search their caret and what is taken of them.
    pub fn draw(&self, canvas: &mut Canvas, legacy_fonts: &violet::Fonts, state: &State, clip: Rect) {
        if !self.searching {
            return self.draw_page(canvas, legacy_fonts, state, clip);
        }
        if self.no_caret {
            return self.field.bare(&self.query, || self.draw_page(canvas, legacy_fonts, state, clip));
        }
        let previous = canvas.clip();
        canvas.set_clip(previous.intersect(clip));
        self.field.dark(fp::look().settings.dark_appearance());
        self.field.on(fp::g().chassis);
        self.field.around(canvas, &self.fonts, &self.query, |canvas| self.draw_page(canvas, legacy_fonts, state, clip));
        canvas.set_clip(previous);
    }
    fn draw_page(&self, canvas: &mut Canvas, legacy_fonts: &violet::Fonts, state: &State, clip: Rect) {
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
        if self.searching && fp::studio::on() {
            self.draw_studio_found(canvas, state, visible);
            self.draw_keys(canvas, legacy_fonts);
        } else if self.searching {
            let results = self.results(&state.apps);
            for (row, i) in results.iter().copied().enumerate() {
                let r = Self::result_rect(row);
                if !r.touches(visible) {
                    continue;
                }
                let pressed = self.is_pressed(state, i);
                fp::tile(canvas, r, if pressed { boxes.key_pressed } else { boxes.key });
                let top = r.y0 as f32 / fp::SCALE;
                let center = (r.x0 + r.x1) as f32 / (2.0 * fp::SCALE);
                let (title, name) = crate::search::label(&state.apps, &self.notes, i, false);
                let title = title.as_str();
                let height = r.height() as f32 / fp::SCALE;
                crate::tile::draw_picture(
                    canvas,
                    title,
                    picture(name),
                    0,
                    center - size::ICON_LG / 2.0,
                    top + (height - size::ICON_LG - layout::PAD_LG) / 2.0,
                    size::ICON_LG,
                    (fp::Hold::Centre, fp::Hold::Grid),
                    if pressed { boxes.ink_1 } else { boxes.ink_2 },
                    None,
                );
                canvas.set_clip(visible.intersect(r.inset(fp::px(layout::SEAM))));
                fp::parts::one_line_mid(
                    canvas, &self.fonts, fp::t().fine, title,
                    r.x0 as f32 / fp::SCALE + 4.0, r.x1 as f32 / fp::SCALE - 4.0,
                    top + height - space::S8 - fp::t().fine.line, boxes.ink_2,
                );
                canvas.set_clip(visible);
            }
            if !self.query.trim().is_empty() {
                let rect = self.ask(results.len());
                let y = rect.y0 as f32 / fp::SCALE;
                // one bar like the tiles above it, a light grey: the agent's mark, the words, what was typed
                let asked = self.is_pressed(state, ASK);
                fp::tile(canvas, rect, if asked { boxes.level_soft } else if look.settings.dressed() { boxes.key_pressed } else { boxes.level });
                let left = layout::MARGIN + layout::PAD_LG;
                let mid = y + size::CONTROL_LG / 2.0;
                for (i, h) in [6., 12., 16., 9., 4.].iter().enumerate() {
                    canvas.round_rect(
                        fp::bounds(left + (layout::SEAM_TIGHT + space::S2) * i as f32, mid - h / 2., space::S2, *h),
                        fp::SCALE,
                        boxes.accent,
                    )
                }
                let words = "Ask Violet";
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
            self.draw_keys(canvas, legacy_fonts);
        } else {
            // Compact Studio update card right under the header, scrolling with the tiles
            if let (Some(u), Some(r)) = (&state.update, self.update_rect()) {
                if r.touches(visible) {
                    crate::update_card::draw(canvas, &self.fonts, u, r, visible, self.is_pressed(state, crate::ui::UPDATE), self.since_shown(self.motion_ms),
                        state.mac_offer.as_ref().and_then(crate::mac_offer::Offer::update_waits));
                    canvas.set_clip(visible);
                }
            }
            // Personal "From your Mac" staged offer card right below update_card
            if let (Some(o), Some(r)) = (&state.mac_offer, self.mac_offer_rect()) {
                if r.touches(visible) {
                    crate::mac_offer::draw(
                        canvas,
                        &self.fonts,
                        o,
                        r,
                        visible,
                        self.is_pressed(state, crate::ui::MAC_OFFER),
                        self.is_pressed(state, crate::ui::MAC_OFFER_DISMISS),
                    );
                    canvas.set_clip(visible);
                }
            }
            // (9 Dec) the build on Home, first, scrolling with the tiles
            if let (Some(b), Some(r)) = (&state.build, self.build_rect()) {
                if r.touches(visible) {
                    let (pressed, ms) = (self.is_pressed(state, crate::ui::BUILD), self.motion_ms - self.build_began);
                    match self.making {
                        Some(cell) => crate::build::draw_among(canvas, &self.fonts, b, r, cell.dims(), visible, pressed, self.index, ms),
                        None => crate::build::draw(canvas, &self.fonts, b, r, visible, pressed, ms),
                    }
                    canvas.set_clip(visible);
                }
            }
            for (i, &cell) in self.cells.iter().enumerate().filter(|_| !self.bare) {
                let r = cell.rect(self.scroll);
                if !r.touches(visible) {
                    continue;
                }
                self.draw_tile_cached(canvas, state, i, r, cell, visible, 1.0);
            }
        }
        canvas.set_clip(previous.intersect(clip));
        self.draw_own_status(canvas, state);
        // (9 Dec) the agent's key over Home's foot, under the field and the sheet
        self.draw_agent_key(canvas, state);
        canvas.set_clip(previous.intersect(clip));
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
            if fp::studio::on() {
                // (above the tiles it goes with them: its words are set where they stand at rest)
                canvas.shifted(dy, |canvas| self.draw_studio_field(canvas, state, field));
                canvas.set_clip(previous.intersect(clip));
                if !self.searching && !self.editing && state.setup_shown() {
                    self.draw_setup(canvas, state);
                }
                if let Some(sheet) = &state.offer_sheet {
                    sheet.draw(canvas, &self.fonts);
                }
                canvas.set_clip(previous);
                return;
            }
            // Home's field in the tiles' own tone (the owner, 3 December: "search bar should
            // have same colour as the widgets"; round 23's key-field stays for the fields set
            // among other boxes in the applications)
            fp::plate(canvas, field, field_fill());
            let placeholder = self.query.is_empty();
            let dim = if self.editing { 0.35 } else { 1.0 };
            self.fonts.label(
                canvas,
                fp::t().label,
                if placeholder { "Search or ask" } else { &self.query },
                layout::MARGIN + space::S16,
                top + (size::CONTROL_MD - fp::t().label.line) / 2.0,
                // (round 24: the words that say what is searched are the third ink)
                violet::mix(boxes.key, if placeholder { boxes.ink_3 } else { boxes.ink_1 }, dim),
            );
            if !placeholder {
                // the key that clears the field, always in its box (round 24): a square of 32
                // in the well's tone, 8 from the field's right, top and bottom edges; pressed,
                // a step deeper
                let key = fp::bounds(field.x1 as f32 / fp::SCALE - space::S8 - size::CONTROL_SM, top + space::S8, size::CONTROL_SM, size::CONTROL_SM);
                // (a well on the field, which is a box: the boxes' well; os/input.js variant "well",
                // pressed `line-strong`)
                let well = fp::parts::well(true);
                let deeper = violet::mix(field_fill(), ground.line_strong, (ground.line_strong >> 24) as f32 / 255.);
                fp::plate(canvas, key, if self.is_pressed(state, CLEAR) { deeper } else { well });
                fp::icon(canvas, "close", key.x0 as f32 / fp::SCALE + (size::CONTROL_SM - size::ICON_XS) / 2.0, top + (size::CONTROL_MD - size::ICON_XS) / 2.0, size::ICON_XS, boxes.ink_1);
            }
            if self.searching && !self.no_caret {
                self.caret_behind(canvas, dy);
            }
            let mic = mic().offset(0, dy);
            // the accent key, lit and grained as the look has it (round 25 `accentKey`)
            fp::parts::key_plate(canvas, mic, fp::parts::Tone::Accent, self.is_pressed(state, crate::ui::MIC));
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
        if !self.searching && !self.editing && state.setup_shown() {
            self.draw_setup(canvas, state);
        }
        if let Some(sheet) = &state.offer_sheet {
            sheet.draw(canvas, &self.fonts);
        }
        canvas.set_clip(previous);
    }

    /// Home's own status at the top (the time, the wifi, the charge): on the Mac only. On the
    /// handset the system's band prints them over Home's own rows (and over a pull's frames,
    /// which lay it here too on the Mac, as the band does on the phone).
    pub fn draw_own_status(&self, canvas: &mut Canvas, state: &State) {
        let own_status = cfg!(not(target_env = "musl"));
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
    }

    /// Tile `i` as Home at rest has it, its box at `r`.
    pub fn draw_tile_at_rest(&self, canvas: &mut Canvas, state: &State, i: usize, r: Rect, cell: Cell) {
        self.draw_tile_cached(canvas, state, i, r, cell, r, 1.0);
    }

    /// Draw tile `i` in `Home::draw` using a cached static sprite when unpressed and at frame 0.
    #[allow(clippy::too_many_arguments)]
    fn draw_tile_cached(&self, canvas: &mut Canvas, state: &State, i: usize, r: Rect, cell: Cell, visible: Rect, key_scale: f32) {
        let pressed = self.is_pressed(state, i);
        let app = &state.apps[i];
        let bar = crate::tile::bar(cell.dims());
        let running = has_running_app(&state.running, &app.name);
        let name = picture(&app.name);
        let frame = if bar && !fp::is_drawn(name) {
            0
        } else {
            self.film(i, &app.name, running, self.motion_ms).0
        };
        let live = self.live.get(&app.name);
        if pressed || frame != 0 || live.is_some() || canvas.shift_y() != 0 || r.width() <= 0 || r.height() <= 0 || self.lands(state, i) {
            self.tile_in(canvas, state, i, r, cell, visible, key_scale, pressed, true);
            return;
        }
        let look = fp::look();
        let look_id = look as *const fp::Look as usize;
        let lead = i == 0 && look.is("tones", "lead") && !self.index;
        let new_install = self.layout.new_apps.contains(&app.name);
        let (rw, rh) = (r.width(), r.height());
        let dst = r.intersect(visible).intersect(canvas.clip());
        if dst.is_empty() {
            return;
        }
        {
            let mut cache = self.tile_cache.borrow_mut();
            if cache.look_id != look_id {
                cache.look_id = look_id;
                cache.clear();
            }
            cache.sync_names();
            let label = cache
                .names
                .get(&app.name)
                .map(|s| s.as_str())
                .unwrap_or_else(|| crate::ui::display_label(app));
            let hit = cache.entries.get(&app.name).is_some_and(|e| {
                e.key.look_id == look_id
                    && e.key.picture == name
                    && e.key.label == label
                    && e.key.dims == cell.dims()
                    && e.key.w == rw
                    && e.key.h == rh
                    && e.key.lead == lead
                    && e.key.running == running
                    && e.key.new_install == new_install
                    && e.key.index == self.index
                });
            if !hit {
                let mut sprite = Canvas::new(rw as usize, rh as usize);
                let local = sprite.bounds();
                sprite.fill(local, look.ground.chassis);
                let face = crate::tile::Face {
                    label,
                    picture: name,
                    frame: 0,
                    live: None,
                    pressed: false,
                    lead,
                    running,
                    new_install,
                    index: self.index,
                    bare: false,
                };
                crate::tile::draw_moved(&mut sprite, &self.fonts, local, cell.dims(), &face, local, false);
                let key = TileKey {
                    look_id,
                    name: app.name.clone(),
                    picture: name.to_string(),
                    label: label.to_string(),
                    dims: cell.dims(),
                    w: rw,
                    h: rh,
                    lead,
                    running,
                    new_install,
                    index: self.index,
                };
                if cache.entries.len() >= 32 {
                    cache.entries.clear();
                }
                cache.entries.insert(app.name.clone(), CachedTile { key, canvas: sprite });
            }
            let sprite = &cache.entries[&app.name].canvas;
            let (sx0, sy0, len) = ((dst.x0 - r.x0) as usize, (dst.y0 - r.y0) as usize, dst.width() as usize);
            for yy in dst.y0..dst.y1 {
                let s = (sy0 + (yy - dst.y0) as usize) * sprite.w + sx0;
                let d = yy as usize * canvas.w + dst.x0 as usize;
                violet::canvas::copy_u32(&mut canvas.px[d..d + len], &sprite.px[s..s + len]);
            }
        }
    }

    /// The tile in its full box, in its pressed tones or not (press.rs draws it smaller).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_tile_with(&self, canvas: &mut Canvas, state: &State, i: usize, r: Rect, cell: Cell, visible: Rect, pressed: bool) {
        self.tile_in(canvas, state, i, r, cell, visible, 1.0, pressed, false)
    }

    /// The app of tile `i` was made until now, and what it was made of comes to rest in it (build.rs).
    fn lands(&self, state: &State, i: usize) -> bool {
        !self.editing && !self.searching && crate::build::lands(&state.apps[i].title)
    }

    /// What tile `i` shows, called `label`.
    fn face<'a>(&'a self, state: &'a State, i: usize, label: &'a str, pressed: bool) -> crate::tile::Face<'a> {
        let app = &state.apps[i];
        let running = has_running_app(&state.running, &app.name);
        crate::tile::Face {
            label,
            picture: picture(&app.name),
            frame: self.film(i, &app.name, running, self.motion_ms).0,
            live: self.live.get(&app.name),
            pressed,
            // the first tile may lead: the black of a strong key, with light print
            lead: i == 0 && fp::look().is("tones", "lead") && !self.index,
            running,
            new_install: self.layout.new_apps.contains(&app.name),
            index: self.index,
            bare: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tile_in(&self, canvas: &mut Canvas, state: &State, i: usize, r: Rect, cell: Cell, visible: Rect, _key_scale: f32, pressed: bool, shrink: bool) {
        let ground = &fp::look().ground;
        let app = &state.apps[i];
        // the box, the name, the lamp and the picture are the tile's own (tile.rs, which the
        // Arcade draws its tiles with too)
        // (a name its owner gave it: rename.rs)
        let renamed = crate::edit::renamed(&app.name);
        let face = self.face(state, i, renamed.as_deref().unwrap_or_else(|| crate::ui::display_label(app)), pressed);
        if self.lands(state, i) {
            // (under a finger it is the app at once)
            if pressed {
                crate::build::landed();
            } else if crate::build::draw_lands(canvas, &self.fonts, r, cell.dims(), &face, visible, self.motion_ms - self.build_began) {
                return;
            }
        }
        if pressed && shrink && r.width() > 0 && r.height() > 0 {
            // pressed, the whole tile is smaller about its middle (the press spring's rest,
            // press.rs), its box in the pressed tones
            let mut sprite = Canvas::new(r.width() as usize, r.height() as usize);
            let local = sprite.bounds();
            sprite.fill(local, ground.chassis);
            crate::tile::draw_moved(&mut sprite, &self.fonts, local, cell.dims(), &face, local, false);
            let clip = visible.intersect(canvas.clip());
            crate::land::scaled_in(canvas, &sprite, r, crate::press::rest(r), ground.chassis, clip);
            canvas.set_clip(visible);
        } else {
            crate::tile::draw_moved(canvas, &self.fonts, r, cell.dims(), &face, visible, false);
        }
    }

    /// First-run onboarding card at the foot of Home (Faceplate tokens: Elfenbein/dark/etc.).
    pub fn draw_setup(&self, canvas: &mut Canvas, state: &State) {
        let look = fp::look();
        let (ground, boxes) = (&look.ground, &look.boxes);
        let card = Self::setup_card_rect();
        let btn = Self::setup_button_rect();
        let pressed = self.is_pressed(state, crate::ui::SETUP);
        if fp::studio::on() {
            if state.setup != crate::ui::Setup::Ready {
                self.draw_studio_setup(canvas, state, pressed);
            }
            return;
        }

        // Soft 16 pt top fade matching the active theme's `ground.chassis`, then solid backdrop
        // behind the setup card so scrolling tiles never cut abruptly against the card edge.
        let clip = canvas.clip();
        let fade_top = card.y0 - fp::px(Self::SETUP_FADE);
        let span = (card.y0 - fade_top).max(1) as f32;
        for y in fade_top.max(clip.y0)..card.y0.min(clip.y1) {
            let t = ((y - fade_top) as f32 + 0.5) / span;
            let w = (t * t * (3.0 - 2.0 * t) * 256.0).round() as u32;
            if w >= 256 {
                canvas.fill(Rect::new(clip.x0, y, clip.x1, y + 1), ground.chassis);
            } else if w > 0 {
                canvas.blend_span_weight(y, clip.x0, clip.x1, ground.chassis, w);
            }
        }
        let scrim = Rect::new(0, card.y0, violet::W as i32, violet::H as i32).intersect(clip);
        if !scrim.is_empty() {
            canvas.fill(scrim, ground.chassis);
        }
        fp::tile(canvas, card, boxes.key);
        // Subtle 1-unit hairline frame so the card separates crisply on every Faceplate theme.
        let x = card.x0 as f32 / fp::SCALE;
        let y = card.y0 as f32 / fp::SCALE;
        let w = card.width() as f32 / fp::SCALE;
        let pad = layout::PAD_LG;

        let (eyebrow, heading, detail, action, icon_name) = match state.setup {
            crate::ui::Setup::Wifi if state.wifi == crate::ui::WifiStatus::Loading => (
                "STEP 1 OF 2 · WI-FI",
                "Connecting to Wi-Fi...",
                "Tap to pick a different network",
                "Wi-Fi settings",
                "wifi",
            ),
            crate::ui::Setup::Wifi => (
                "STEP 1 OF 2 · WI-FI",
                "Connect to Wi-Fi",
                "Join a network to get online and pair",
                "Connect Wi-Fi",
                "wifi",
            ),
            crate::ui::Setup::Pair => (
                "STEP 2 OF 2 · PAIR MAC",
                "Pair your Mac",
                "Open Violet Agent on Mac and scan the code",
                "Pair Agent",
                "link",
            ),
            crate::ui::Setup::Ready => return,
        };
        // Left icon well inside the card header.
        let well_sz = 40.0;
        let well = fp::bounds(x + pad, y + pad + 4.0, well_sz, well_sz);
        fp::plate(canvas, well, fp::parts::well(true));
        fp::icon(
            canvas,
            icon_name,
            x + pad + (well_sz - size::ICON_MD) / 2.0,
            y + pad + 4.0 + (well_sz - size::ICON_MD) / 2.0,
            size::ICON_MD,
            boxes.accent,
        );

        let text_x = x + pad + well_sz + space::S12;
        let max_text_w = (x + w - pad) - text_x;
        let _ = max_text_w;
        self.fonts.label(canvas, fp::t().fine, eyebrow, text_x, y + pad, boxes.ink_3);
        self.fonts.label(canvas, fp::t().label, heading, text_x, y + pad + fp::t().fine.line + 3.0, boxes.ink_1);
        self.fonts.label(
            canvas,
            fp::t().fine,
            detail,
            text_x,
            y + pad + fp::t().fine.line + fp::t().label.line + 6.0,
            boxes.ink_2,
        );

        // Full-width Faceplate Accent CTA key.
        fp::parts::key_plate(canvas, btn, fp::parts::Tone::Accent, pressed);
        let btn_cx = (btn.x0 + btn.x1) as f32 / (2.0 * fp::SCALE);
        let btn_cy = (btn.y0 + btn.y1) as f32 / (2.0 * fp::SCALE);
        let label_w = self.fonts.width(fp::t().label, action);
        let gap = 6.0;
        let icon_s = size::ICON_XS;
        let start_x = btn_cx - (label_w + gap + icon_s) / 2.0;
        self.fonts.label(
            canvas,
            fp::t().label,
            action,
            start_x,
            btn_cy - fp::t().label.line / 2.0,
            boxes.on_accent,
        );
        fp::icon(
            canvas,
            "chevron-right",
            start_x + label_w + gap,
            btn_cy - icon_s / 2.0,
            icon_s,
            boxes.on_accent,
        );
    }

    /// (9 Dec, faceplate e5e53c9 `firstRun`, os/shell.js `setupFoot`, os/looks.css `.os-setup`)
    /// The first run in Studio, at Home's foot as every foot is: no card; the tiles go into the
    /// page over 16, then the plain page; one line centred in the soft ink, 12 over the key
    /// (where you are of the two steps); the key, black, 63 high, 19 round, Home's padding from
    /// each side and 24 over the bottom: the Wi-Fi picture and "Connect to Wi-Fi"; while it
    /// joins, grey, the ring turning and the network's name; then a QR picture and "Pair with
    /// your Mac". Its touch is the whole key.
    fn draw_studio_setup(&self, canvas: &mut Canvas, state: &State, pressed: bool) {
        use fp::studio as st;
        let foot = Self::setup_card_rect();
        let key = Self::setup_button_rect();
        let joining = Self::setup_joining(state);
        let name = if state.wifi_name.is_empty() { "Wi-Fi" } else { state.wifi_name.as_str() };
        let (line, word) = match state.setup {
            crate::ui::Setup::Pair => (first_run::lines::PAIR, first_run::keys::PAIR),
            _ if joining => (first_run::lines::JOINING, name),
            _ => (first_run::lines::WIFI, first_run::keys::WIFI),
        };
        // (24 Dec) the page is the theme's, as under the tiles above it; on a dark one the key is white, as the agent's are
        let look = fp::look();
        let (page, dark) = (look.ground.chassis, look.dark);
        // the page: from nothing to whole over the first of it, whole under that
        let clip = canvas.clip();
        let solid = foot.y0 + fp::px(Self::SETUP_SOFT);
        let span = (solid - foot.y0).max(1) as f32;
        for y in foot.y0.max(clip.y0)..solid.min(clip.y1) {
            let a = (fp::spring::smoothstep(0.0, 1.0, ((y - foot.y0) as f32 + 0.5) / span) * 255.0).round() as u8;
            canvas.blend_span8(y, clip.x0, clip.x1, page, a);
        }
        let dst_solid = Rect::new(0, solid, violet::W as i32, foot.y1).intersect(clip);
        if dst_solid.is_empty() {
            return;
        }
        let reduce = fp::look().settings.is("reduce", "on");
        let ring_frame = if joining && !reduce {
            (self.motion_ms / crate::key::RING_EVERY).floor() as i64
        } else {
            0
        };
        let setup_key = SetupKey {
            look_id: fp::look() as *const fp::Look as usize,
            setup: state.setup,
            joining,
            pressed,
            ring_frame,
            name: name.to_string(),
        };
        let mut cache = self.tile_cache.borrow_mut();
        let hit = cache.setup.as_ref().is_some_and(|(k, _)| *k == setup_key);
        if !hit {
            let sh = (foot.y1 - solid) as usize;
            let mut sprite = Canvas::new(violet::W, sh);
            sprite.fill(sprite.bounds(), page);
            let local_key = key.offset(0, -solid);
            let (kx, ky) = (local_key.x0 as f32 / fp::SCALE, local_key.y0 as f32 / fp::SCALE);
            let (kw, kh) = (local_key.width() as f32 / fp::SCALE, local_key.height() as f32 / fp::SCALE);
            // the line: 14/20, black at 56 %, centred, 12 over the key
            let small = fp::Style { size: 14.0, line: 20.0, tracking_em: -0.112 / 14.0, ..st::text_style() };
            let lw = self.fonts.width(small, line);
            self.fonts.label(&mut sprite, small, line, half_px((WIDTH - lw) / 2.0), ky - Self::SETUP_GAP - small.line, if dark { 0x99FF_FFFF } else { st::SOFT });
            // the key
            let (fill, ink) = match (joining, pressed) {
                (true, _) if dark => (fp::dark::KEY, st::ON_KEY),
                (false, false) if dark => (st::ON_KEY, st::KEY),
                (false, true) if dark => (fp::dark::WHITE_DOWN, st::KEY),
                (true, false) => (dress::t().tile, st::INK),
                (true, true) => (dress::t().pressed, st::INK),
                (false, false) => (st::KEY, st::ON_KEY),
                (false, true) => (st::KEY_PRESSED, st::ON_KEY),
            };
            // (9 Dec, item 52; the owner: "some of the buttons at the bottom don't have consistent rounded
            // corners") every key at a foot has the key's corner, 19 (interactions.foot.keyCorner), not
            // the row's 23
            sprite.round_rect(local_key, st::KEY_RADIUS * fp::SCALE, fill);
            let words = fp::Style { size: 15.0, line: 20.0, tracking_em: -0.112 / 15.0, ..st::text_style() };
            let tw = self.fonts.width(words, word);
            let mark = if joining { 24.0 } else { 20.0 };
            let left = half_px(kx + (kw - tw - mark - 10.0) / 2.0);
            let top = ky + (kh - mark) / 2.0;
            if joining {
                let (cx, cy) = (left + mark / 2.0, top + mark / 2.0);
                let previous = sprite.clip();
                sprite.set_clip(previous.intersect(fp::bounds(left, top, mark, mark)));
                if reduce {
                    fp::ring::Ring::settled(fp::ring::POINTS, fp::ring::Mode::Load, 0.0).draw(&mut sprite, cx, cy, mark, ink);
                } else {
                    fp::ring::draw(&mut sprite, cx, cy, mark, fp::ring::Mode::Load, self.motion_ms / 1000.0, ink);
                }
                sprite.set_clip(previous);
            } else if state.setup == crate::ui::Setup::Pair {
                qr_mark(&mut sprite, left, top, mark, ink);
            } else {
                fp::line::wifi_in(&mut sprite, left, top, mark, ink, fp::line::Wifi::On(3));
            }
            self.fonts.label(&mut sprite, words, word, left + mark + 10.0, ky + (kh - words.line) / 2.0, ink);
            cache.setup = Some((setup_key, sprite));
        }
        let sprite = &cache.setup.as_ref().unwrap().1;
        if dst_solid.x0 == 0 && dst_solid.x1 == violet::W as i32 && canvas.w == violet::W {
            let sy = (dst_solid.y0 - solid) as usize * violet::W;
            let ey = (dst_solid.y1 - solid) as usize * violet::W;
            let dy = dst_solid.y0 as usize * violet::W;
            let len = ey - sy;
            violet::canvas::copy_u32(&mut canvas.px[dy..dy + len], &sprite.px[sy..ey]);
        } else {
            let len = dst_solid.width() as usize;
            let x0 = dst_solid.x0 as usize;
            for yy in dst_solid.y0..dst_solid.y1 {
                let s = (yy - solid) as usize * violet::W + x0;
                let d = yy as usize * canvas.w + x0;
                violet::canvas::copy_u32(&mut canvas.px[d..d + len], &sprite.px[s..s + len]);
            }
        }
    }

    /// The first run waits for the network the radio joins (the key turns its ring).
    pub fn setup_joining(state: &State) -> bool {
        state.setup == crate::ui::Setup::Wifi && state.wifi_joining
    }

    /// (9 Dec) Where the first run's ring shows another frame than it did at `before` (ms):
    /// while it joins, in Studio, at the ring's pace.
    pub fn changed_setup(&self, state: &State, before: f64) -> Option<Rect> {
        if !fp::studio::on() || self.searching || self.editing || !state.setup_shown() || !Self::setup_joining(state) {
            return None;
        }
        if fp::look().settings.is("reduce", "on") || (before / crate::key::RING_EVERY).floor() == (self.motion_ms / crate::key::RING_EVERY).floor() {
            return None;
        }
        Some(Self::setup_button_rect())
    }

    /// Studio's field (owner-keyboard): the grey field, a magnifier, the words (the name grey
    /// before anything is typed), the clear disc with something typed, the round black key.
    fn draw_studio_field(&self, canvas: &mut Canvas, state: &State, field: Rect) {
        use fp::studio as st;
        let (top, sign) = (field.y0 as f32 / fp::SCALE, fp::kit::SIGN);
        let signs = top + (STUDIO_FIELD_H - sign) / 2.0;
        canvas.round_rect(field, STUDIO_FIELD_H / 2.0 * fp::SCALE, dress::t().tile);
        violet::shop::parts::icon(canvas, "search", layout::MARGIN + fp::kit::SIGN_IN, signs, sign, 1.6, dress::t().tile_ink);
        let placeholder = self.query.is_empty();
        let words_top = top + (STUDIO_FIELD_H - st::text_style().line) / 2.0;
        if placeholder {
            violet::select::hint(canvas, &self.fonts, st::text_style(), "Search or ask", STUDIO_WORDS_X, words_top, STUDIO_ROOM, dress::t().tile_ink);
        }
        violet::select::words(canvas, &self.fonts, st::text_style(), &self.query, STUDIO_WORDS_X, words_top, STUDIO_ROOM, dress::t().ink);
        if !placeholder {
            let ink = if self.is_pressed(state, CLEAR) { dress::t().tile_ink } else { dress::t().ink };
            violet::shop::parts::icon(canvas, "x", STUDIO_CLEAR.0 - sign / 2.0, signs, sign, 1.6, ink);
        }
    }
    /// A finger while search stands open. True: it is the words' of its field, and Home lets go of it.
    pub fn words_have(&mut self, kind: u16, x: i32, y: i32) -> bool {
        let had = self.field.any();
        let did = self.field.touch(&mut self.query, kind, x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        self.let_go = had && did.is_none() && !self.field.any();
        self.put |= matches!(did, Some(violet::select::Did::Put { .. }));
        did.is_some()
    }
    /// What stands before the caret: by that the keyboard weighs a touch.
    pub fn before(&self) -> String {
        self.field.before(&self.query).to_string()
    }

    /// In the look before Studio: the phone's caret behind what is written in the field, which stands `dy` pixels from its place.
    fn caret_behind(&self, canvas: &mut Canvas, dy: i32) {
        let top = field().offset(0, dy).y0 as f32 / fp::SCALE + (size::CONTROL_MD - fp::t().label.line) / 2.0;
        violet::select::behind(canvas, &self.fonts, fp::t().label, &self.query, layout::MARGIN + space::S16, top, fp::look().boxes.accent);
    }

    fn draw_keys(&self, canvas: &mut Canvas, fonts: &violet::Fonts) {
        if fp::look().settings.dark_appearance() { self.keyboard.draw_dark(canvas, fonts) } else { self.keyboard.draw_grey(canvas, fonts) }
    }

    /// The caret alone, laid over search's field as Home draws it (a pull that came to rest
    /// open: its last frame is search without the caret). Returns where it was drawn.
    pub fn draw_caret(&self, canvas: &mut Canvas) -> Rect {
        if fp::studio::on() {
            self.field.dark(fp::look().settings.dark_appearance());
            self.field.around(canvas, &self.fonts, &self.query, |_| {
                // (its words are there already)
                if self.query.is_empty() {
                    violet::select::hinted();
                }
                let style = fp::studio::text_style();
                violet::select::here(&self.fonts, style, &self.query, STUDIO_WORDS_X, field().y0 as f32 / fp::SCALE + (STUDIO_FIELD_H - style.line) / 2.0, STUDIO_ROOM)
            });
            return self.field.covers(&self.query).unwrap_or(field());
        }
        self.caret_behind(canvas, 0);
        field()
    }

    /// Search's page in Studio (faceplate 735a42b): Suggested and the card of four, or the rows that
    /// match and the agent's black key.
    fn draw_studio_found(&self, canvas: &mut Canvas, state: &State, visible: Rect) {
        use fp::studio as st;
        let d = dress::t();
        let body = fp::Style { mono: false, size: 14.0, line: 20.0, weight: 400, tracking_em: 0.0, uppercase: false };
        let results = self.results(&state.apps);
        let written = !self.query.trim().is_empty();
        let label = if !written { "Suggested" } else if !results.is_empty() { "Results" } else { "No results" };
        if !self.only_does(results.len()) {
            self.fonts.label(canvas, body, label, layout::MARGIN + st::IN, S_LABEL_Y, d.soft);
        }
        if written && !results.is_empty() {
            let n = results.len().to_string();
            self.fonts.label(canvas, body, &n, WIDTH - layout::MARGIN - st::IN - self.fonts.width(body, &n), S_LABEL_Y, d.soft);
        }
        if !written {
            canvas.round_rect(fp::bounds(layout::MARGIN, S_BODY_Y, DECK, S_CARD_H), 23.0 * fp::SCALE, d.tile);
        }
        for (row, i) in results.iter().copied().enumerate() {
            let r = self.result_at(row);
            if !r.touches(visible) {
                continue;
            }
            let pressed = state.pressed == Some(i);
            let (title, name) = crate::search::label(&state.apps, &self.notes, i, false);
            let (x, y, w) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.width() as f32 / fp::SCALE);
            if !written {
                if pressed {
                    canvas.round_rect(r, 16.0 * fp::SCALE, d.pressed);
                }
                crate::tile::draw_picture(canvas, &title, picture(name), 0, x + (w - 32.0) / 2.0, y + S_APP_PICTURE, 32.0, (fp::Hold::Centre, fp::Hold::Grid), d.ink, None);
                // (9 Dec, the owner: "long names … add … at the end") one line, cut with "…"
                fp::parts::one_line_mid(canvas, &self.fonts, body, &title, x + 4.0, x + w - 4.0, y + S_APP_NAME, d.ink);
            } else {
                canvas.round_rect(r, st::ROW_RADIUS * fp::SCALE, if pressed { d.pressed } else { d.tile });
                crate::tile::draw_picture(canvas, &title, picture(name), 0, x + st::IN, y + (S_ROW_H - 32.0) / 2.0, 32.0, (fp::Hold::Centre, fp::Hold::Grid), d.ink, None);
                // (one line, cut with "…" before the arrow)
                let (words, end) = (st::IN + 32.0 + st::BESIDE, w - st::IN - 8.0 - st::BESIDE);
                // (a note, a page of Settings: that stands at its end, as what is set does in every row, and the name is cut before it)
                let of = crate::search::of(&self.notes, i).unwrap_or("");
                let own = if of.is_empty() { 0.0 } else { self.fonts.width(body, of) };
                fp::parts::one_line(canvas, &self.fonts, body, &title, x + words, y + (S_ROW_H - 20.0) / 2.0, end - words - if own > 0.0 { own + st::BESIDE } else { 0.0 }, d.ink);
                self.fonts.label(canvas, body, of, x + end - own, y + (S_ROW_H - 20.0) / 2.0, d.soft);
                violet::shop::parts::icon(canvas, "right", x + w - st::IN - 12.0, y + S_ROW_H / 2.0 - 9.0, 18.0, 1.6, d.ink);
            }
        }
        if written {
            let k = self.ask(results.len());
            let asked = state.pressed == Some(ASK);
            canvas.round_rect(k, st::KEY_RADIUS * fp::SCALE, if asked { d.key_pressed } else { d.key });
            let (x, y) = (k.x0 as f32 / fp::SCALE, k.y0 as f32 / fp::SCALE);
            let key_style = fp::Style { mono: false, size: 15.0, line: 20.0, weight: 400, tracking_em: 0.0, uppercase: false };
            // (24 Dec) what the phone does itself it says: a timer needs no agent
            let does = match violet::top::wish(&self.query, true) {
                Some(violet::top::Wish::Timer(s)) => format!("Timer, {}", violet::top::in_words(s)),
                Some(violet::top::Wish::StopTimer) => "Stop the timer".into(),
                None => format!("Ask Violet: {}", self.query.trim()),
            };
            let words = fp::parts::one_line_text(&self.fonts, key_style, &does, DECK - 48.0 - fp::ring::KEY_AHEAD);
            let (ring, left) = fp::ring::in_key(x, DECK, self.fonts.width(key_style, &words));
            fp::ring::draw_in_key(canvas, ring, y + S_KEY_H / 2.0, self.motion_ms / 1000.0, d.on_key);
            canvas.set_clip(visible.intersect(k.inset(fp::px(20.0))));
            self.fonts.label(canvas, key_style, &words, left, y + (S_KEY_H - 20.0) / 2.0, d.on_key);
            canvas.set_clip(visible);
        }
    }

    /// (24 Dec) Search has understood something the phone does itself (a timer), and no application is called that:
    /// nothing was looked for in vain, so the key stands right under the field.
    fn only_does(&self, count: usize) -> bool {
        count == 0 && violet::top::wish(&self.query, true).is_some()
    }

    fn ask(&self, count: usize) -> Rect {
        if fp::studio::on() {
            let top = if self.only_does(count) { FIELD_Y + STUDIO_FIELD_H } else { S_BODY_Y + count as f32 * (S_ROW_H + 4.0) } + 16.0;
            return fp::bounds(layout::MARGIN, top, DECK, S_KEY_H);
        }
        fp::bounds(
            layout::MARGIN,
            RESULTS_Y + count.div_ceil(4) as f32 * STEP,
            DECK,
            size::CONTROL_LG,
        )
    }
    /// (9 Dec, night) The Ask Violet key as search shows it now (device px): the agent opens out of it.
    pub fn ask_key(&self, apps: &[App]) -> Rect {
        self.ask(self.results(apps).len())
    }
    pub fn first_result(&self, apps: &[App]) -> Option<usize> {
        if self.query.trim().is_empty() { return None; }
        self.results(apps).first().copied()
    }

    pub fn changed_picture(&self, state: &State, i: usize, before: f64) -> Option<Rect> {
        let cell = self.cells.get(i)?;
        let app = &state.apps[i];
        if self.lands(state, i) {
            let frame = |ms: f64| crate::build::made_frame(ms - self.build_began);
            // (its dots stand where its letter would, and its sign under its name)
            let area = crate::build::picture_area(cell.rect(self.scroll), Some(cell.dims()));
            let area = self.picture_rect(i, picture(&app.name)).map_or(area, |own| area.union(own)).intersect(Rect::new(0, 0, violet::W as i32, violet::H as i32));
            return (frame(before) != frame(self.motion_ms) && !area.is_empty()).then_some(area);
        }
        let name = picture(&app.name);
        if crate::tile::bar(cell.dims()) && !fp::is_drawn(name) {
            return None;
        } // Compact pictures are still 9 × 9 glyphs (a marker set's play there too: dots.js).
        let running = state.running.contains(&app.path());
        if self.film(i, &app.name, running, before).0 == self.film(i, &app.name, running, self.motion_ms).0 {
            return None;
        }
        self.film_area(i, name)
    }

    /// Home is in front once more, at `ms`: its pictures play. (The first time they draw themselves.)
    pub fn shown(&mut self, ms: f64) {
        if ms > 3000.0 {
            self.shown_ms = Some(ms);
        }
    }
    fn since_shown(&self, ms: f64) -> f64 {
        ms - self.shown_ms.unwrap_or(0.0)
    }
    /// The frame of tile `i`'s picture at `ms` (`motion_ms`), and how long (ms) until it shows another one: None, it stands still from
    /// here. One after the other, sixty milliseconds apart.
    fn film(&self, i: usize, app: &str, running: bool, ms: f64) -> (usize, Option<f64>) {
        let name = picture(app);
        let (first, shown) = (ms - 60.0 * i as f64, self.shown_ms.unwrap_or(0.0));
        // (under a finger at once; a tap is over before the first step)
        let touched = self.touched.as_ref().filter(|(n, at)| n == app && *at >= shown).map(|(_, at)| ms - at + fp::marks::APPEAR_MS);
        // (that an application is open behind Home is told by its lamp, not by its picture)
        match fp::mark_film(name, touched.unwrap_or(first - shown), false, touched.is_some() || self.shown_ms.is_some()) {
            Some(film) => film,
            None => (fp::film_frame(name, first, running), film_next(name, first, running)),
        }
    }

    /// How long (ms) until a picture in sight shows another frame of its film than it does at
    /// `motion_ms` (what `changed_picture` asks): None when none will. Home sleeps till then
    /// (diag-perf perf-10: it woke sixty times a second to ask).
    pub fn next_film(&self, state: &State, motion_ms: f64) -> Option<f64> {
        let screen = Rect::new(0, 0, violet::W as i32, violet::H as i32);
        let mut next: Option<f64> = None;
        for (i, app) in state.apps.iter().enumerate() {
            let Some(cell) = self.cells.get(i) else { continue };
            if self.lands(state, i) {
                if let Some(ms) = crate::build::made_next(motion_ms - self.build_began).filter(|_| cell.rect(self.scroll).touches(screen)) {
                    next = Some(next.map_or(ms, |n: f64| n.min(ms)));
                }
                continue;
            }
            if (crate::tile::bar(cell.dims()) && !fp::is_drawn(picture(&app.name))) || self.live.contains_key(&app.name) || !cell.rect(self.scroll).touches(screen) {
                continue;
            }
            let running = state.running.contains(&app.path());
            if let Some(ms) = self.film(i, &app.name, running, motion_ms).1.map(|ms| ms.max(0.5)) {
                next = Some(next.map_or(ms, |n: f64| n.min(ms)));
            }
        }
        // (9 Dec) the agent's key's ring, while it moves; every frame while the key itself moves
        if self.key_stands(state) && !fp::look().settings.is("reduce", "on") {
            let every = if self.key_motion.moving(violet::frame::time()) { crate::key::FRAME_EVERY } else { crate::key::RING_EVERY };
            let ms = every - motion_ms.rem_euclid(every);
            next = Some(next.map_or(ms, |n: f64| n.min(ms)));
        }
        // (9 Dec) the first run's ring while the phone joins a network
        if fp::studio::on() && state.setup_shown() && Self::setup_joining(state) && !self.searching && !self.editing && !fp::look().settings.is("reduce", "on") {
            let ms = crate::key::RING_EVERY - motion_ms.rem_euclid(crate::key::RING_EVERY);
            next = Some(next.map_or(ms, |n: f64| n.min(ms)));
        }
        // Update card's subtle squiggly boil while in sight
        if let (Some(_), Some(r)) = (&state.update, self.update_rect()) {
            if let Some(ms) = crate::update_card::next(self.since_shown(motion_ms)).filter(|_| r.touches(screen)) {
                next = Some(next.map_or(ms, |n: f64| n.min(ms)));
            }
        }
        // (9 Dec) the build on Home's picture, while it is in sight
        if let (Some(b), Some(r)) = (&state.build, self.build_rect()) {
            if let Some(ms) = crate::build::next(b, motion_ms - self.build_began).filter(|_| r.touches(screen)) {
                next = Some(next.map_or(ms, |n: f64| n.min(ms)));
            }
        }
        next
    }

    /// Where the sign of an app is on a tile of so many columns and rows, `h` high (points): the box it is drawn in, with what a pen may be beside that (device px, from the tile's own corner).
    pub fn sign_box(app: &App, dims: (usize, usize), h: f32) -> Rect {
        let (name, side) = (picture(&app.name), crate::tile::picture_side(dims));
        let (x, y) = crate::tile::stands(name, dims, side, h);
        fp::bounds(x - 3.0, y - 3.0, side + 6.0, side + 6.0)
    }

    /// Where the picture of tile `i` begins in its box (tile.rs `stands`), device px.
    fn sign_at(&self, i: usize, name: &str) -> (i32, i32) {
        let Some(cell) = self.cells.get(i) else { return (0, 0) };
        let r = cell.rest();
        let (x, y) = crate::tile::stands(name, cell.dims(), picture_side(cell), r.height() as f32 / fp::SCALE);
        (fp::px(x), fp::px(y))
    }

    /// Where the film of tile `i`, `name` its picture, is drawn (not a row's: its picture is still).
    pub fn film_area(&self, i: usize, name: &str) -> Option<Rect> {
        let cell = self.cells.get(i)?;
        if crate::tile::bar(cell.dims()) {
            // (a row's picture in a marker set, at its right, with the air its strokes take)
            return self.picture_rect(i, name);
        }
        let r = cell.rect(self.scroll);
        // the picture's box where tile.rs puts it (Studio 24 in, else PAD_LG: 9 Dec, the top of
        // Missions' flag was left out of the area in Studio, its last frame standing there), and
        // round it the air the optical move or a stroke's torn edge may take
        let ((dx, dy), side, air) = (self.sign_at(i, name), fp::px(picture_side(cell)), fp::px(space::S8));
        let area = Rect::new(r.x0 + dx - air, r.y0 + dy - air, r.x0 + dx + side + air, r.y0 + dy + side + air)
            .intersect(r)
            .intersect(Rect::new(0, 0, violet::W as i32, violet::H as i32));
        (!area.is_empty()).then_some(area)
    }

    /// Where a tile's picture is drawn (with the air a swelling dot may take), for a tile
    /// that moves with a sound.
    pub fn picture_rect(&self, i: usize, name: &str) -> Option<Rect> {
        let cell = self.cells.get(i)?;
        let (r, air) = (cell.rect(self.scroll), fp::px(space::S4));
        let side = fp::px(picture_side(cell)) + 2 * air;
        let area = if crate::tile::bar(cell.dims()) {
            let pad = fp::px(crate::tile::pad()) - air;
            Rect::new(r.x1 - pad - side, r.y0, r.x1 - pad, r.y1)
        } else {
            let (x, y) = self.sign_at(i, name);
            Rect::new(r.x0 + x - air, r.y0 + y - air, r.x0 + x - air + side, r.y0 + y - air + side)
        };
        let area = area.intersect(r).intersect(Rect::new(0, 0, violet::W as i32, violet::H as i32));
        (!area.is_empty()).then_some(area)
    }

    /// Where the picture of tile `i` may show another frame than it did a moment ago: a film's
    /// (its own picture's or the art's), or one that moves with a sound; none for a still
    /// picture.
    pub fn moving_picture(&self, state: &State, i: usize) -> Option<Rect> {
        let app = state.apps.get(i)?;
        let name = picture(&app.name);
        if crate::tile::bar(self.cells.get(i)?.dims()) && !fp::is_drawn(name) {
            return None;
        }
        if self.live.contains_key(&app.name) {
            return self.picture_rect(i, name);
        }
        let film = fp::look().own_icon(name).is_some() || fp::is_drawn(name) || fp::art::film(&fp::picture_name(name)).is_some();
        if film { self.film_area(i, name) } else { None }
    }

    /// There is more on its page than the tiles: a field, an update, what the Mac offers, a build.
    pub fn has_more_than_tiles(&self) -> bool {
        (bar_always() && !self.bar_hidden) || self.update_rect().is_some() || self.mac_offer_rect().is_some() || self.build_rect().is_some()
    }

    pub fn tile_rect(&self, i: usize) -> Option<Rect> {
        if i == crate::ui::SETUP {
            return Some(Self::setup_card_rect());
        }
        if i == crate::ui::UPDATE {
            return self.update_rect();
        }
        if i == crate::ui::MAC_OFFER {
            return self.mac_offer_rect();
        }
        if i == crate::ui::MAC_OFFER_DISMISS {
            return self.mac_offer_rect().map(crate::mac_offer::dismiss_rect);
        }
        if i == crate::ui::BUILD {
            return self.build_rect();
        }
        if matches!(i, crate::ui::AGENT_KEY | crate::ui::AGENT_MIC | crate::ui::CHANGED | crate::ui::CHANGED_UNDO) {
            return Some(crate::key::area());
        }
        self.cells.get(i).map(|cell| cell.rect(self.scroll))
    }
}

/// How long (ms) until the film of the picture `name` shows another frame than it does
/// `elapsed_ms` into it, by `fp::film_frame`'s own timing: None when it never will (a film
/// played once and at rest, a still picture, reduced motion).
pub fn film_next(name: &str, elapsed_ms: f64, running: bool) -> Option<f64> {
    if let Some((_, next)) = fp::mark_film(name, elapsed_ms, running, false) {
        return next.map(|ms| ms.max(0.5));
    }
    let look = fp::look();
    let own = look.own_icon(name).is_some();
    let name = fp::picture_name(name);
    let (fps, count) = if own {
        (fp::OWN_FPS, fp::OWN_STEPS + 1)
    } else {
        let (fps, frames) = fp::art::film(&name)?;
        (fps, frames.len())
    };
    if count < 2 || look.settings.is("reduce", "on") {
        return None;
    }
    if elapsed_ms < 0.0 {
        return Some(-elapsed_ms);
    }
    let interval = 1000.0 / fps;
    // (two films never stop: the browser's globe and the picture of Notes; a wake a hair
    // before a frame's end, in rounding, waits for the end)
    if running || (!own && (name.starts_with("notes") || name == "browser")) {
        return Some((interval - elapsed_ms % interval).max(0.5));
    }
    let duration = |i: usize| interval * (1.0 + 2.2 * (i as f64 / count as f64).powi(3));
    let once: f64 = (1..count).map(duration).sum();
    let rest = if look.settings.is("motion", "always") { 3000.0 } else { 0.0 };
    let t = if rest > 0.0 { elapsed_ms % (once + rest) } else { elapsed_ms };
    let mut at = 0.0;
    for i in 1..count {
        at += duration(i);
        if t < at {
            return Some((at - t).max(0.5));
        }
    }
    (rest > 0.0).then(|| (once + rest - t).max(0.5))
}

/// The fill of Home's search field: the tiles' own (`boxes.key`, as tile.rs fills a tile).
pub fn field_fill() -> violet::Color {
    fp::look().boxes.key
}

/// The picture on a tile (tile.rs).
fn picture_side(cell: &Cell) -> f32 {
    crate::tile::picture_side(cell.dims())
}

pub fn picture(id: &str) -> &str {
    let id = id.strip_prefix(crate::edit::SUGGEST).unwrap_or(id);
    match id {
        "locomo" => "music",
        "ladybird" => "browser",
        "violet-repos" => "store",
        "obskura" => "camera",
        "buzz" | "bitchat" => "messages",
        other => other,
    }
}

#[cfg(test)]
mod quarter;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_results_render_and_open_the_same_title_by_tap_and_return() {
        let _look = fp::look::hold_worn();
        let dark = [("form", "faceplate"), ("theme", "anthracite"), ("appearance", "dark")];
        let night = [fp::look::PHONE_BASE, &[("appearance", "dark")]].concat();
        for (theme, settings) in [("ivory", fp::look::CLASSIC_PHONE_BASE), ("dark", &dark), ("studio", fp::look::PHONE_BASE), ("studio-dark", &night)] {
            fp::look::wear(fp::look::settings_from(settings));
            let mut state = crate::pull::tests::state();
            state.apps.push(App { name: "notes".into(), title: "Notes".into() });
            let mut home = Home::new();
            home.arrange_for(&state.apps, &state);
            home.searching = true;
            home.notes = crate::search::NoteIndex::from((7, vec![
                (4, "Radio stations on the coast road".into()), (8, "Radio".into()),
                (1, "Car radio".into()),
            ]));
            assert!(home.results(&state.apps).iter().all(|&id| id < state.apps.len()));
            home.query = "radio".into();
            let first = home.first_result(&state.apps).unwrap();
            let r = home.result_at(0);
            assert_eq!(home.hit_with(&state, (r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2), Some(first));
            assert_eq!(crate::search::label(&state.apps, &home.notes, first, false).0, "Radio");
            assert_eq!(crate::search::Target::resolve(&state.apps, &home.notes, first).unwrap().name, "notes");
            let mut cv = Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            home.draw(&mut cv, &violet::Fonts::faceplate(), &state, all);
            for row in 0..3 {
                let r = home.result_at(row).inset(fp::px(12.0));
                let bg = cv.get(r.x0, r.y0);
                assert!((r.y0..r.y1).any(|y| (r.x0..r.x1).any(|x| cv.get(x, y) != bg)));
            }
            if let Ok(dir) = std::env::var("HOME_SEARCH_PPM_DIR") {
                let write = |cv: &Canvas, name: &str| {
                    let mut ppm = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
                    for &p in &cv.px {
                        ppm.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
                    }
                    std::fs::write(format!("{dir}/{name}-{theme}.ppm"), ppm).unwrap();
                };
                write(&cv, "search");
                // (and an app, a page of Settings and notes in one list)
                home.notes = crate::search::NoteIndex::from((7, vec![(4, "Update the map of the wells".into()), (8, "Up at six".into())]));
                home.query = "up".into();
                state.apps.push(App { name: "upriver".into(), title: "Upriver".into() });
                home.arrange_for(&state.apps, &state);
                home.draw(&mut cv, &violet::Fonts::faceplate(), &state, all);
                write(&cv, "search-all");
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    #[test]
    fn note_taps_and_return_follow_the_refreshed_catalog() {
        let _look = fp::look::hold_worn();
        for (form, theme) in [("faceplate", "ivory"), ("studio", "studio")] {
            let wear = |scale| fp::look::wear(fp::look::settings_from(&[("form", form), ("theme", theme), ("typeScale", scale)]));
            wear("100%");
            let mut state = crate::pull::tests::state();
            state.apps.push(App { name: "notes".into(), title: "Notes".into() });
            let mut home = Home::new();
            home.arrange_for(&state.apps, &state);
            home.searching = true;
            home.notes = crate::search::NoteIndex::from((7, vec![(4, "Radio log".into()), (8, "Radio".into())]));
            home.query = "radio".into();
            let note = home.first_result(&state.apps).unwrap();
            let r = home.result_at(0);
            let (x, y) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
            state.pressed = home.hit_with(&state, x, y);
            assert_eq!(state.pressed, Some(note));

            // An exact app match takes the first row under a held finger.
            let was = state.apps.clone();
            state.apps.insert(0, App { name: "radio".into(), title: "Radio".into() });
            state.pressed = state.pressed.and_then(|i| crate::still_the_tile(i, &was, &state.apps));
            wear("125%");
            home.clear_tile_cache();
            home.arrange_for(&state.apps, &state);
            let mut cv = Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            home.draw(&mut cv, &violet::Fonts::faceplate(), &state, all);
            let up = home.hit_with(&state, x, y);
            assert_eq!(state.pressed, Some(note));
            assert_ne!(state.pressed, up, "release must not open the replacement");
            assert_eq!(up, Some(0));
            assert_eq!(home.first_result(&state.apps), up);
            let r = home.result_at(1);
            assert_eq!(home.hit_with(&state, (r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2), Some(note));
            assert_eq!(crate::search::label(&state.apps, &home.notes, note, false), ("Radio".into(), "notes"));

            state.apps.remove(0);
            home.arrange_for(&state.apps, &state);
            assert_eq!(home.hit_with(&state, x, y), Some(note));
            assert_eq!(home.first_result(&state.apps), Some(note));
        }
        fp::look::wear(fp::look::Settings::default());
    }

    #[test]
    fn search_pages_render_and_tap_the_same_result_as_return_in_both_looks() {
        let _look = fp::look::hold_worn();
        for form in ["faceplate", "studio"] {
            fp::look::wear(fp::look::settings_from(&[("form", form), ("theme", if form == "studio" { "studio" } else { "ivory" })]));
            let state = crate::pull::tests::state();
            let mut home = Home::new();
            home.arrange_for(&state.apps, &state);
            home.searching = true;
            home.query = "  ".into();
            assert_eq!(home.results(&state.apps).len(), 4);
            assert_eq!(home.first_result(&state.apps), None);
            home.query = "wifi".into();
            let id = home.first_result(&state.apps).unwrap();
            assert_eq!(id, crate::ui::FIXED);
            let r = home.result_at(0);
            assert_eq!(home.hit_with(&state, (r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2), Some(id));
            home.query = "settings".into();
            let results = home.results(&state.apps);
            let count = (crate::search::PAGE_COUNT + 1).min(if fp::studio::on() { S_ROWS } else { 8 });
            assert_eq!(results.len(), count);
            for (row, id) in results.into_iter().enumerate() {
                let rect = home.result_at(row);
                assert_eq!(home.hit_with(&state, (rect.x0 + rect.x1) / 2, (rect.y0 + rect.y1) / 2), Some(id));
            }
            let mut cv = Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            home.draw(&mut cv, &violet::Fonts::faceplate(), &state, all);
            for row in 0..count {
                let r = home.result_at(row).inset(fp::px(12.0));
                let bg = cv.get(r.x0, r.y0);
                assert!((r.y0..r.y1).any(|y| (r.x0..r.x1).any(|x| cv.get(x, y) != bg)), "{form} row {row} blank");
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// (9 Dec, owner-setup-wifi.json) In Studio the first run is Home's foot: the key 12, 713,
    /// 336 × 63, the line 12 over it, the foot's soft edge from 673; only the key takes a touch, and
    /// Home keeps 104 free under its last tile.
    #[test]
    fn studio_s_first_run_stands_at_home_s_foot() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(violet::faceplate::look::PHONE_BASE));
        assert!(fp::studio::on());
        // (9 Dec, interactions.foot: the key 12 over the foot, as at its sides; it stood 24 over it)
        assert_eq!(Home::setup_button_rect(), fp::bounds(12.0, 725.0, 336.0, 63.0));
        assert_eq!(Home::setup_card_rect(), fp::bounds(0.0, 673.0, 360.0, 127.0));
        assert_eq!(Home::setup_clearance(), 104.0);
        let mut s = crate::pull::tests::state();
        s.setup = crate::ui::Setup::Wifi;
        let mut home = Home::new();
        home.arrange(&s.apps);
        assert_eq!(home.hit_with(&s, fp::px(180.0), fp::px(740.0)), Some(crate::ui::SETUP));
        assert_eq!(home.hit_with(&s, fp::px(180.0), fp::px(690.0)), None, "the line is no key, nor a tile under it");
        s.wifi_joining = true;
        assert!(Home::setup_joining(&s));
        s.setup = crate::ui::Setup::Pair;
        assert!(!Home::setup_joining(&s));
    }

    #[test]
    fn the_cross_in_the_field_clears_it_and_the_rest_of_the_field_is_the_field() {
        let _look = violet::faceplate::look::hold_worn();
        let mut home = Home::new();
        home.searching = true;
        let f = field();
        let (right, left, mid) = (f.x1 - 10, f.x0 + 20, (f.y0 + f.y1) / 2);
        assert_eq!(home.hit(&[], right, mid), Some(SEARCH), "no text: no cross, the field");
        home.query = "wet".into();
        assert_eq!(home.hit(&[], right, mid), Some(CLEAR));
        assert_eq!(home.hit(&[], left, mid), Some(SEARCH));
    }

    /// A tile scrolled by a whole device pixel stands where it stands at rest moved by it;
    /// a scroll is kept on whole device pixels, never past the end (diag-perf perf-3).
    #[test]
    fn a_scrolled_tile_is_its_place_moved_by_whole_device_pixels() {
        let _look = violet::faceplate::look::hold_worn();
        let cell = Cell { column: 2, row: 3, width: 2, height: 2 };
        for scroll in [0.0f32, 0.5, 7.5, 12.0, 100.5] {
            assert_eq!(cell.rect(scroll), cell.rest().offset(0, -fp::px(scroll)));
        }
        // every row of the grid begins on an even device row (tile.rs `draw_moved`)
        for row in 0..30 {
            assert_eq!(Cell { row, ..cell }.rest().y0 % 2, 0);
        }
        assert_eq!(snap(3.3), 3.5);
        assert_eq!(snap(3.2), 3.0);
        assert_eq!(snap_within(500.4, 500.4), 500.0);
        assert_eq!(snap_within(-3.0, 10.0), 0.0);
        assert_eq!(snap_within(9.9, 10.0), 10.0);
    }

    /// Home sleeps until a film in sight shows another frame (`next_film`): the time it says
    /// is the time `film_frame` changes, for every kind of film, and None means it never does.
    #[test]
    fn a_films_next_frame_is_when_film_frame_changes() {
        let _look = violet::faceplate::look::hold_worn();
        // (and the marker set's pictures: marks::plays)
        for settings in [
            fp::look::settings_from(&[]),
            fp::look::settings_from(&[("motion", "always")]),
            fp::look::settings_from(&[("iconTheme", "rough")]),
            fp::look::settings_from(&[("iconTheme", "rough"), ("motion", "always")]),
        ] {
            fp::look::wear(settings);
            for name in ["compass", "music", "notes", "browser", "maps", "recorder", "calculator", "health", "store", "settings", "arcade", "missions", "myviolet"] {
                for running in [false, true] {
                    for start in [-40.3f64, 0.3, 13.3, 140.3, 400.3, 1234.7, 5000.3] {
                        let frame = |t: f64| fp::film_frame(name, t, running);
                        match film_next(name, start, running) {
                            Some(ms) => {
                                assert!(ms > 0.0, "{name} {running} {start}: {ms}");
                                let before = start + ms - 0.05;
                                assert_eq!(frame(start), frame(before), "{name} {running} at {start}: changed before {ms} ms");
                                assert_ne!(frame(start), frame(start + ms + 0.05), "{name} {running} at {start}: not changed {ms} ms on");
                            }
                            None => {
                                for k in 0..200 {
                                    assert_eq!(frame(start), frame(start + k as f64 * 50.0), "{name} {running} at {start}: it changes");
                                }
                            }
                        }
                    }
                }
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// The owner, 25 December: "some wiggle too fast and too strong". Home's pictures play when it comes to the front and under a finger,
    /// for two seconds, and then nothing on Home moves and nothing wakes it.
    #[test]
    fn home_s_pictures_play_for_a_moment_when_it_is_seen_or_touched() {
        let _look = violet::faceplate::look::hold_worn();
        for icons in ["rough", "loop", "crayon"] {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("iconTheme", icons), ("agentKey", "off")]));
            let mut s = crate::pull::tests::state();
            s.apps = crate::carrysim::apps();
            s.running = s.apps.iter().map(|a| a.path()).collect();
            let mut home = Home::new();
            home.layout = Default::default();
            home.arrange(&s.apps);
            let frames = |home: &Home, ms: f64| s.apps.iter().enumerate().map(|(i, a)| home.film(i, &a.name, true, ms).0).collect::<Vec<_>>();
            let still = |home: &Home, ms: f64| frames(home, ms).iter().all(|f| *f == 0) && home.next_film(&s, ms).is_none();
            assert!(!still(&home, 900.0), "{icons}: they draw themselves");
            assert!(still(&home, 4000.0) && still(&home, 60_000.0), "{icons}: and stand, whatever runs behind Home");
            // in front once more: not from nothing, but their films, one after the other
            home.shown(60_000.0);
            assert!(frames(&home, 60_100.0).iter().all(|f| *f == 0) && frames(&home, 61_500.0).iter().all(|f| *f == 0 || *f >= 7), "{icons}");
            assert!(!still(&home, 61_500.0) && still(&home, 64_000.0));
            // a tap changes nothing, a finger that stays moves the one it is on
            home.touched = Some((s.apps[2].name.clone(), 70_000.0));
            assert!(frames(&home, 70_120.0).iter().all(|f| *f == 0));
            assert!((0..12).any(|k| { let f = frames(&home, 70_200.0 + 170.0 * k as f64); f[2] != 0 && f.iter().enumerate().all(|(i, f)| i == 2 || *f == 0) }), "{icons}");
            assert!(still(&home, 72_400.0));
        }
        fp::look::wear(fp::look::Settings::default());
    }

    #[test]
    fn at_the_end_the_last_row_rests_twenty_eight_above_the_edge() {
        let _look = violet::faceplate::look::hold_worn();
        fp::look::wear(fp::look::Settings::default());
        assert_eq!(Home::foot(), 28.0);
        let mut home = Home::new();
        home.cells = (0..24).map(|i| Cell { column: (i % 2) * 2, row: i / 2, width: 2, height: 1 }).collect();
        home.scroll = home.max_scroll();
        assert!(home.scroll > 0.0, "twenty-four quarters overflow the glass");
        let last = home.cells.iter().map(|c| c.rect(home.scroll).y1).max().unwrap_or(0);
        assert_eq!(fp::px(device::HANDSET.height) - last, fp::px(28.0));
    }

    #[test]
    fn max_scroll_with_agent_key_clears_bottom_fade_and_setup_does_not_double_count() {
        let _look = violet::faceplate::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("agentKey", "bar")]));
        let mut s = crate::pull::tests::state();
        s.apps = crate::carrysim::apps();
        let mut home = Home::new();
        home.layout = Default::default();
        home.arrange_for(&s.apps, &s);
        home.scroll = home.max_scroll_for(&s);
        let last = home.cells.iter().map(|c| c.rect(home.scroll).y1).max().unwrap();
        assert_eq!(last, fp::px(crate::key::AREA_TOP - 12.0));
        assert!(last < fp::px(716.0), "last row at max scroll clears Ask Violet Bar.y0=716");

        // When onboarding setup is shown, `key::room()` is NOT double-counted on top of `setup_clearance()`.
        let with_key = home.max_scroll_for(&s);
        s.setup = crate::ui::Setup::Wifi;
        let with_setup_and_key = home.max_scroll_for(&s);
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("agentKey", "off")]));
        let with_setup_alone = home.max_scroll_for(&s);
        assert_eq!(with_setup_and_key, with_setup_alone);
        assert_ne!(with_key, with_setup_and_key);
    }
}


#[cfg(all(test, target_os = "macos"))]
mod resize_tests {
    use super::*;

    fn apps(order: &[String]) -> Vec<App> {
        let mut list: Vec<App> = "music recorder calculator compass notes maps chess health pixels store settings"
            .split(' ')
            .map(|n| App { name: n.into(), title: n.into() })
            .collect();
        list.sort_by_key(|a| order.iter().position(|n| *n == a.name).unwrap_or(usize::MAX));
        list
    }

    /// Whole, half, a quarter, and whole again: the key on a tile goes to the next one, and the order stays what it was.
    #[test]
    fn a_tile_goes_from_one_size_to_the_next() {
        let _look = violet::faceplate::look::hold_worn();
        let mut home = Home::new();
        home.layout = Default::default();
        let list = apps(&[]);
        home.arrange(&list);
        let at = list.iter().position(|a| a.name == "notes").unwrap();
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(home.tile_rect(at).map(|r| (r.width(), r.height())).unwrap());
            home.sized("notes", home.size("notes").next());
            home.arrange(&list);
            assert_eq!((home.cells.len(), home.layout.order.len()), (list.len(), 0));
        }
        assert_eq!(seen, [(332, 332), (332, 162), (672, 332), (332, 332)], "a half, a quarter, the whole of it: 4 between two, as between all of them");
    }
}

#[cfg(test)]
mod phone_tests {
    use super::*;

    #[test]
    fn studio_search_shows_insertion_point_before_typing_and_after_clear() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio")]));
        let state = crate::pull::tests::state();
        let mut home = Home::new();
        let mut cv = Canvas::new(violet::W, violet::H);
        let (fonts, all) = (violet::Fonts::faceplate(), cv.bounds());
        home.searching = true;
        for query in ["", "maps", &"w".repeat(60), ""] {
            home.query = query.to_owned();
            home.no_caret = true;
            home.draw(&mut cv, &fonts, &state, all);
            // laid over the picture that moved, and drawn with all of it, it is the same; and it stands before the key that clears
            let differs = |a: &Canvas, b: &Canvas| (0..a.px.len()).filter(|i| a.px[*i] != b.px[*i]).map(|i| ((i % violet::W) as i32, (i / violet::W) as i32)).collect::<Vec<_>>();
            let mut laid = Canvas::new(violet::W, violet::H);
            laid.copy_rows(&cv, 0, violet::H as i32);
            home.draw_caret(&mut laid);
            home.no_caret = false;
            let mut whole = Canvas::new(violet::W, violet::H);
            home.draw(&mut whole, &fonts, &state, all);
            let caret = differs(&cv, &whole);
            assert!(!caret.is_empty() && caret.iter().all(|(x, y)| *x < fp::px(STUDIO_CLEAR.0 - STUDIO_CLEAR.1) && field().contains(*x, *y)), "{query}");
            assert!(caret.iter().map(|p| p.0).max().unwrap() - caret.iter().map(|p| p.0).min().unwrap() <= 4, "nothing but the caret");
            assert_eq!(differs(&laid, &whole), [], "{query}");
        }
    }

    /// The words one looks for are taken as any others: two taps, an end in the hand, typed over, put in; and beside them search is what it was.
    /// (SELECT_SHOTS=DIR writes what it looks like.)
    #[test]
    fn what_one_looks_for_is_taken_typed_over_and_let_go_of() {
        use violet::{device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP}, keyboard::Key, select::Word};
        let _look = fp::look::hold_worn();
        let fonts = violet::Fonts::faceplate();
        for dark in [false, true] {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", if dark { "dark" } else { "light" })]));
            violet::clip::own("music");
            let state = crate::pull::tests::state();
            let mut home = Home::new();
            home.arrange(&state.apps);
            home.searching = true;
            let mut cv = Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            for c in "dark maps".chars() {
                home.field.press(&mut home.keyboard, Key::Typed(c), &mut home.query, 256);
            }
            home.draw(&mut cv, &fonts, &state, all);
            // as the loop does it: only what a turn says is drawn again
            let mut runs = |home: &mut Home, ms: u64, name: &str| {
                let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
                while std::time::Instant::now() < end {
                    if let Some(part) = home.field.turn(&home.query, &home.keyboard) {
                        home.draw(&mut cv, &fonts, &state, part);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
                if let (Ok(dir), false) = (std::env::var("SELECT_SHOTS"), name.is_empty()) {
                    let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
                    out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                    std::fs::write(format!("{dir}/home-{name}{}.ppm", if dark { "-dark" } else { "" }), out).unwrap();
                }
            };
            let at = |x: f32, y: f32| ((x * fp::SCALE) as i32, (y * fp::SCALE) as i32);
            let tap = |home: &mut Home, x: f32, y: f32| {
                let (x, y) = at(x, y);
                home.words_have(TOUCH_DOWN, x, y) | home.words_have(TOUCH_UP, x, y)
            };
            let style = fp::studio::text_style();
            let word = STUDIO_WORDS_X + home.fonts.width(style, "dark ");
            let line = FIELD_Y + STUDIO_FIELD_H / 2.0;
            for _ in 0..2 {
                assert!(tap(&mut home, word + 12.0, line));
                runs(&mut home, 40, "");
            }
            runs(&mut home, 400, "word");
            assert_eq!(home.field.taken(&home.query), "maps");
            // an end in the hand: the letter over it stands under the clock
            let end = word + home.fonts.width(style, "maps") + 2.0;
            let (x, y) = at(end, line + 16.0);
            assert!(home.words_have(TOUCH_DOWN, x, y));
            for n in 1..=20 {
                assert!(home.words_have(TOUCH_MOVE, x - n * 3, y));
                runs(&mut home, 8, "");
            }
            runs(&mut home, 300, "end");
            assert!(home.words_have(TOUCH_UP, x - 60, y));
            assert_eq!(home.field.taken(&home.query), "m", "letter by letter");
            runs(&mut home, 300, "");
            // beside it: it is let go of, and that tap is not one that closes search
            assert!(!tap(&mut home, 180.0, 480.0) && home.let_go && !home.field.any());
            runs(&mut home, 300, "");
            assert!(!tap(&mut home, 180.0, 480.0) && !home.let_go, "the next one is Home's");
            // put in by its menu, what is found is looked for anew
            for _ in 0..2 {
                tap(&mut home, word + 12.0, line);
                runs(&mut home, 40, "");
            }
            runs(&mut home, 300, "");
            let (x, y) = home.field.word_at(Word::Paste).unwrap();
            assert!(tap(&mut home, x, y) && std::mem::take(&mut home.put));
            assert_eq!((home.query.as_str(), home.before().as_str()), ("dark music", "dark music"));
            // the key that clears the field, and one of what is found, are still Home's own
            assert!(!tap(&mut home, STUDIO_CLEAR.0, line) && home.hit(&state.apps, fp::px(STUDIO_CLEAR.0), fp::px(line)) == Some(CLEAR));
            // before search moves as a picture nothing is taken any more, and that is drawn
            for _ in 0..2 {
                tap(&mut home, word + 12.0, line);
                runs(&mut home, 40, "");
            }
            assert!(home.field.goes(&home.query) && !home.field.any() && home.before() == "dark music");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    #[test]
    fn bar_always_studio_still_draws_setup_and_non_studio_setup_has_soft_top_fade() {
        let _look = violet::faceplate::look::hold_worn();
        let fonts = violet::Fonts::faceplate();
        let mut s = crate::pull::tests::state();
        s.setup = crate::ui::Setup::Wifi;
        let mut home = Home::new();
        home.arrange_for(&s.apps, &s);

        // Studio + searchBar=always still renders the onboarding foot button.
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("searchBar", "always")]));
        let mut cv = Canvas::new(violet::W, violet::H);
        let all = cv.bounds();
        home.draw(&mut cv, &fonts, &s, all);
        let btn = Home::setup_button_rect();
        let fill_px = cv.get(btn.x0 + fp::px(8.0), btn.y0 + fp::px(8.0));
        assert_eq!(fill_px, fp::studio::KEY, "setup key must render when searchBar=always in Studio");

        // (24 Dec, seen on the owner's phone: a white foot under a warm page) it stands on the theme's own page
        for (theme, dark) in [("studio", "light"), ("elfenbein", "light"), ("studio", "dark")] {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", theme), ("appearance", dark)]));
            let mut cv = Canvas::new(violet::W, violet::H);
            home.draw(&mut cv, &fonts, &s, all);
            let (page, key) = (fp::g().chassis, cv.get(btn.x0 + fp::px(8.0), btn.y0 + fp::px(8.0)));
            assert_eq!(cv.get(4, Home::setup_card_rect().y1 - 4), page, "{theme}, {dark}");
            assert_ne!(key, page, "{theme}, {dark}: the key is seen on it");
        }

        // Non-Studio draw_setup applies a 16 pt gradient fade above card.y0 instead of a hard cut.
        fp::look::wear(fp::look::Settings::default());
        let mut cv = Canvas::new(violet::W, violet::H);
        let marker = 0xFF12_3456;
        cv.fill(cv.bounds(), marker);
        home.draw_setup(&mut cv, &s);
        let card = Home::setup_card_rect();
        assert_eq!(cv.get(10, card.y0 - fp::px(Home::SETUP_FADE) - 1), marker);
        let mid_fade = cv.get(10, card.y0 - fp::px(Home::SETUP_FADE / 2.0));
        assert_ne!(mid_fade, marker);
        assert_ne!(mid_fade, fp::g().chassis);
        assert_eq!(cv.get(10, card.y0 - 1), fp::g().chassis);
    }

    #[test]
    fn ask_violet_bar_has_clean_ground_separation_above_and_below_across_themes() {
        struct OfferReset;
        impl Drop for OfferReset {
            fn drop(&mut self) {
                let _ = crate::mac_offer::show(None);
            }
        }
        let _reset = OfferReset;
        let _look = violet::faceplate::look::hold_worn();
        let fonts = violet::Fonts::faceplate();
        let mut s = crate::pull::tests::state();
        s.apps = crate::carrysim::apps();
        s.mac_offer = crate::mac_offer::Offer::parse_setting("app|ready|0|Timer");
        let _ = crate::mac_offer::show(s.mac_offer.as_ref());

        let studio_light = &[("look", "Studio"), ("form", "studio"), ("theme", "studio"), ("appearance", "light"), ("agentKey", "bar")];
        let studio_dark = &[("look", "Studio"), ("form", "studio"), ("theme", "studio"), ("appearance", "dark"), ("agentKey", "bar")];
        let elfenbein = &[("agentKey", "bar")];

        for (label, settings) in [("studio_light", &studio_light[..]), ("studio_dark", &studio_dark[..]), ("elfenbein", &elfenbein[..])] {
            fp::look::wear(fp::look::settings_from(settings));
            let ground = fp::g().chassis;
            let mut home = Home::new();
            home.layout = Default::default();
            home.arrange_for(&s.apps, &s);
            let bar = home.key_layout(&s).expect("bar key layout").key_rect();
            assert_eq!(bar, fp::bounds(12.0, 716.0, 336.0, 56.0));

            for scroll in [0.0f32, 60.0] {
                home.scroll = scroll;
                let mut cv = Canvas::new(violet::W, violet::H);
                let all = cv.bounds();
                home.draw(&mut cv, &fonts, &s, all);

                // Above bar: 16 pt solid buffer [700.0 .. 716.0) pt must be pure chassis ground.
                for y in fp::px(crate::key::SOLID_Y)..bar.y0 {
                    for x in 0..violet::W as i32 {
                        assert_eq!(cv.get(x, y), ground, "{label} scroll={scroll}: tile bleed at ({x}, {y}) above bar");
                    }
                }
                // Below bar: 28 pt safe margin [772.0 .. 800.0) pt must be pure chassis ground.
                for y in bar.y1..violet::H as i32 {
                    for x in 0..violet::W as i32 {
                        assert_eq!(cv.get(x, y), ground, "{label} scroll={scroll}: artifact at ({x}, {y}) below bar");
                    }
                }
                // Black bar itself renders cleanly inside [bar.y0 .. bar.y1).
                assert_eq!(cv.get((bar.x0 + bar.x1) / 2, bar.y0 + fp::px(4.0)), 0xFF00_0000);
            }
        }
    }

    #[test]
    fn tile_cache_matches_uncached_draw_pixel_exact() {
        let _look = violet::faceplate::look::hold_worn();
        for studio in [false, true] {
            let settings = if studio {
                violet::faceplate::look::settings_from(violet::faceplate::look::PHONE_BASE)
            } else {
                violet::faceplate::look::Settings::default()
            };
            violet::faceplate::look::wear(settings);
            let _fonts = violet::Fonts::faceplate();
            let mut s = State {
                now: None,
                apps: crate::ui::apps(""),
                running: ["/apps/music", "/apps/settings"].into_iter().map(str::to_string).collect(),
                pressed: None,
                notice: None,
                changed: None,
                can_lock: false,
                shield: Default::default(),
                wifi: WifiStatus::Connected,
                wifi_name: String::new(),
                wifi_joining: false,
                battery: 90,
                charging: false,
                listening: false,
                agent: Default::default(),
                setup: crate::ui::Setup::Ready,
                anim_tick: 0,
                row_scroll: [0; crate::ui::CATEGORY_COUNT],
                build: None,
                built: None,
                update: None,
                mac_offer: None,
                offer_sheet: None,
            };
            if s.apps.len() < 15 {
                for k in s.apps.len()..16 {
                    s.apps.push(App { name: format!("extra{k}"), title: format!("App {k}") });
                }
            }
            let mut home = Home::new();
            home.layout.new_apps.insert(s.apps[2].name.clone());
            home.arrange(&s.apps);
            let all = Rect::new(0, 0, violet::W as i32, violet::H as i32);
            for scroll in [0.0f32, 3.5, 48.0, 127.5] {
                home.scroll = snap_within(scroll, home.max_scroll());
                let mut uncached = Canvas::new(violet::W, violet::H);
                uncached.fill(all, fp::g().chassis);
                for (i, &cell) in home.cells.iter().enumerate() {
                    let r = cell.rect(home.scroll);
                    if r.touches(all) {
                        home.draw_tile_with(&mut uncached, &s, i, r, cell, all, false);
                    }
                }
                let mut cached = Canvas::new(violet::W, violet::H);
                cached.fill(all, fp::g().chassis);
                for (i, &cell) in home.cells.iter().enumerate() {
                    let r = cell.rect(home.scroll);
                    if r.touches(all) {
                        home.draw_tile_cached(&mut cached, &s, i, r, cell, all, 1.0);
                    }
                }
                // Same tolerance (<= 2 per channel) as strip-by-strip scroll
                // (`a_coast_drawn_strip_by_strip_is_home_drawn_whole`): rasterizing
                // dot-matrix circles at `(0, 0)` in sprite space vs `(r.x0, r.y0)`
                // can shift float rounding by 1-2 LSBs along dot edges.
                for idx in 0..cached.px.len() {
                    let (a, b) = (cached.px[idx], uncached.px[idx]);
                    if a != b {
                        let mut max_d = 0u8;
                        for sh in [0, 8, 16, 24] {
                            let da = ((a >> sh) & 0xff) as u8;
                            let db = ((b >> sh) & 0xff) as u8;
                            max_d = max_d.max(da.abs_diff(db));
                        }
                        assert!(
                            max_d <= 2,
                            "studio={studio} scroll={scroll} pixel ({}, {}) delta {max_d} > 2: cached={a:#x} uncached={b:#x}",
                            idx % violet::W,
                            idx / violet::W
                        );
                    }
                }
            }
        }
    }
}

/// A length on the device's pixel grid (logical, halves of a point on the handset).
fn half_px(v: f32) -> f32 {
    (v * fp::SCALE).round() / fp::SCALE
}

/// A stroked path of the 24-unit box (os/shell.js's key pictures: a line 1.6 wide, round ends
/// and joins) drawn `side` across at (x, y): the segments given.
fn stroke(canvas: &mut Canvas, x: f32, y: f32, side: f32, ink: u32, segs: &[((f32, f32), (f32, f32))]) {
    let k = side / 24.0 * fp::SCALE;
    let w = 1.6 * k;
    for &((x0, y0), (x1, y1)) in segs {
        canvas.line(x * fp::SCALE + x0 * k, y * fp::SCALE + y0 * k, x * fp::SCALE + x1 * k, y * fp::SCALE + y1 * k, w, ink);
    }
}

/// The QR picture (`firstRun.pairPath`): three squares of 6, two of 2 and a dash.
fn qr_mark(canvas: &mut Canvas, x: f32, y: f32, side: f32, ink: u32) {
    let mut segs = Vec::new();
    for (sx, sy, s) in [(4.0f32, 4.0f32, 6.0f32), (14.0, 4.0, 6.0), (4.0, 14.0, 6.0), (14.0, 14.0, 2.0), (18.0, 18.0, 2.0)] {
        segs.extend([((sx, sy), (sx + s, sy)), ((sx + s, sy), (sx + s, sy + s)), ((sx + s, sy + s), (sx, sy + s)), ((sx, sy + s), (sx, sy))]);
    }
    segs.push(((14.0, 18.0), (16.0, 18.0)));
    stroke(canvas, x, y, side, ink, &segs);
}
