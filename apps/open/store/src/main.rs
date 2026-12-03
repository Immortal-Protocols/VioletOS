//! Store as Faceplate draws it (os/apps/store.js; HANDOFF section 0, round 15, and 7): the
//! title and the search field pinned, the list scrolling under them in a window with round
//! corners, one quiet key in every row, and the accent key that adds your own.
//!
//! The catalogue is the image's and the installed package registry's. A request for an
//! application or a Git repository is handed to the owner's paired Agent: that is what a
//! fetch is on the handset. The row shows it as the reference does (the bar fills, the key
//! turns) from the touch until the Agent has the screen, and when the application has
//! arrived the fill lets go toward the key and a check mark draws itself in the key
//! (round 17), which then shows the open mark.
mod motion;

use motion::KeyState;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::time::{Duration, Instant};
use violet::{
    device,
    faceplate::{
        self as fp, art,
        parts::{self, Tone, FULL, H},
        spring::{self as springs, Motion},
        tokens::{self, gesture, layout, size, space, spring},
        Hold, Typography,
    },
    keyboard::{self, Key, Keyboard},
    Canvas, Color, Fonts, Rect, Screen,
};

#[derive(Clone)]
struct Entry {
    id: String,
    title: String,
    picture: String,
    installed: bool,
}

fn catalog() -> Vec<Entry> {
    let mut entries = Vec::new();
    for row in fs::read_to_string("/apps/.home")
        .unwrap_or_default()
        .lines()
    {
        let Some((id, title)) = row.split_once('\t') else {
            continue;
        };
        if id.is_empty()
            || id == "home"
            || id == "store"
            || id.starts_with('.')
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            continue;
        }
        if !entries.iter().any(|entry: &Entry| entry.id == id) {
            entries.push(Entry {
                id: id.into(),
                title: title.into(),
                picture: id.into(),
                installed: true,
            })
        }
    }
    entries.sort_by_key(|e| e.title.to_lowercase());
    let mut catalog = Vec::new();
    for (title, picture, ids) in [
        ("Weather", "weather", &["weather"][..]),
        ("Browser", "browser", &["ladybird", "browser"][..]),
        ("Camera", "camera", &["obskura", "camera"][..]),
        ("Messages", "messages", &["buzz", "messages"][..]),
        ("Calendar", "calendar", &["calendar"][..]),
    ] {
        let entry = entries
            .iter()
            .position(|e| ids.contains(&e.id.as_str()) || e.title.eq_ignore_ascii_case(title));
        let mut item = entry.map(|i| entries.remove(i)).unwrap_or_else(|| Entry {
            id: picture.into(),
            title: title.into(),
            picture: picture.into(),
            installed: false,
        });
        item.title = title.into();
        item.picture = picture.into();
        catalog.push(item);
    }
    catalog.extend(entries);
    catalog
}

/// The entries a search shows: those whose name holds what is typed, the earlier it stands
/// in the name the higher (`draw` in store.js); then those found by their identifier only.
fn narrowed<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return entries.iter().collect();
    }
    let mut found: Vec<(usize, &Entry)> = entries
        .iter()
        .filter_map(|e| e.title.to_lowercase().find(&q).or_else(|| e.id.contains(&q).then_some(usize::MAX)).map(|at| (at, e)))
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, e)| e).collect()
}

/// What the owner typed as a GitHub address, as "owner/repository"; None if it is not one.
fn repository(address: &str) -> Option<String> {
    let address = address.trim().trim_end_matches('/');
    let repo = address
        .strip_prefix("https://github.com/")
        .or_else(|| address.strip_prefix("github.com/"))
        .unwrap_or(address);
    let parts: Vec<_> = repo.split('/').collect();
    let sound = |p: &&str| !p.is_empty() && *p != "." && *p != ".." && p.bytes().all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'.' | b'_'));
    (parts.len() == 2 && parts.iter().all(sound)).then(|| repo.to_string())
}

/// The tool that draws the reference's scenes on the Mac (tools/faceplate_scenes_store.py)
/// stops the Store's clocks at one moment, so that a fetch half way or the playing build
/// film can be compared with the reference's picture of it. The handset has no such switch.
#[cfg(target_os = "macos")]
fn held_ms() -> Option<f32> {
    static HELD: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *HELD.get_or_init(|| std::env::var("STORE_SCENE_MS").ok().and_then(|v| v.parse().ok()))
}

#[cfg(not(target_os = "macos"))]
fn held_ms() -> Option<f32> {
    None
}

/// Milliseconds since something began.
fn since(start: Instant) -> f32 {
    held_ms().unwrap_or_else(|| start.elapsed().as_secs_f32() * 1000.0)
}

// ---------------------------------------------------------------- measures (store.js, screen.js)

/// The square the picture and the key each stand in, and what lies between picture, name and key.
const SQUARE: f32 = space::S40;
const BETWEEN: f32 = space::S12;
/// Under the last row: the list's own foot and the display zone's.
const LIST_FOOT: f32 = space::S24 + layout::STACK_LG;
/// The sheet's grab line.
const GRAB: (f32, f32) = (space::S32, space::S4);
/// How far below its rest the sheet starts and ends, beyond its own height (sheet.js).
const SHEET_BEYOND: f32 = space::S8;
/// A dot of the build picture is as large as it is surrounded: by none, one … four lit
/// neighbours (`soft` in src/components/dots.js).
const SOFT: [f32; 5] = [0.5, 0.64, 0.8, 0.96, 1.1];

fn row_h() -> f32 {
    fp::look().control_lg
}

fn screen() -> &'static tokens::Profile {
    &tokens::device::HANDSET
}

/// Where the search field stands, and where the window of the list begins under it.
fn head() -> (f32, f32) {
    let field = parts::title_top(false) + fp::t().readout_md.line + layout::STACK_MD;
    (field, field + size::CONTROL_MD + layout::STACK_MD)
}

/// A key a module high as the reference's `fp-button size="key"` draws it: the word in the
/// large key's print, the icon at 32, before the word or after it. `parts::key` sets a
/// smaller icon and cannot put it after the word, and the Store's key keeps its print when
/// it is only a control high; so it is drawn here.
#[allow(clippy::too_many_arguments)]
fn block_key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, word: &str, glyph: Option<&str>, glyph_last: bool, tone: Tone, pressed: bool) {
    let look = fp::look();
    let (fill, ink) = parts::key_tones(tone, pressed);
    let travel = if pressed { tokens::press::TRAVEL } else { 0.0 };
    if let Some(fill) = fill {
        fp::plate(cv, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), fill);
    }
    let (style, side, gap, pad) = (look.key_text(), size::ICON_LG, space::S8, space::S24);
    let mid = y + (h - side) / 2.0;
    let top = y + (h - style.line) / 2.0;
    let Some(name) = glyph else {
        f.label_mid(cv, style, word, x, x + w, top, ink);
        return;
    };
    if word.is_empty() {
        fp::icon(cv, name, x + (w - side) / 2.0, mid, side, ink);
        return;
    }
    let text_w = f.width(style, word);
    if look.is("keys", "split") && w > 2.0 * h {
        let small = side * look.key_icon_scale;
        f.label(cv, style, word, x + pad, top, ink);
        fp::icon(cv, name, x + w - pad - side + (side - small) / 2.0, y + (h - small) / 2.0, small, ink);
        return;
    }
    let left = x + (w - side - gap - text_w) / 2.0;
    if glyph_last {
        f.label(cv, style, word, left, top, ink);
        fp::icon(cv, name, left + text_w + gap, mid, side, ink);
    } else {
        fp::icon(cv, name, left, mid, side, ink);
        f.label(cv, style, word, left + side + gap, top, ink);
    }
}

/// The system's spinner (src/components/spinner.js) in a box `side` square round (cx, cy):
/// a whole ring at a fifth of the ink and on it a quarter that turns. `under` is the flat
/// tone it stands on.
fn spinner(cv: &mut Canvas, cx: f32, cy: f32, side: f32, turn: f32, ink: Color, under: Color) {
    // the ring of the reference's drawing: radius 9 on a field of 24; its stroke does not scale
    let (r, w) = (side * 9.0 / 24.0 * fp::SCALE, size::STROKE_MARK * fp::SCALE);
    let (cx, cy) = (cx * fp::SCALE, cy * fp::SCALE);
    cv.ring(cx, cy, r, w, violet::mix(under, ink, motion::SPIN_TRACK));
    // the arc as short pieces with round ends, clockwise from three o'clock
    let steps = 12;
    let point = |i: usize| {
        let a = (turn + motion::SPIN_ARC * i as f32 / steps as f32) * std::f32::consts::TAU;
        (cx + r * a.cos(), cy + r * a.sin())
    };
    for i in 0..steps {
        let (a, b) = (point(i), point(i + 1));
        cv.line(a.0, a.1, b.0, b.1, w, ink);
    }
}

/// The build picture, playing: the film on nine dots, every dot as large as it is surrounded.
/// The shared pictures have no such dot, so the round shapes are drawn here; any other shape
/// of dot is left to the shared picture.
fn build_picture(cv: &mut Canvas, frame: usize, x: f32, y: f32, side: f32, color: Color) {
    let share = match fp::look().settings.get("dots") {
        "round" => art::DOT_ROUND,
        "bold" => art::DOT_BOLD,
        "fine" => art::DOT_FINE,
        _ => 0.0,
    };
    let Some((_, frames)) = art::small_film("build").filter(|_| share > 0.0) else {
        fp::picture(cv, "build", frame, x, y, side, (Hold::Grid, Hold::Grid), color, None);
        return;
    };
    let rows = &frames[frame % frames.len()];
    let lit = |cx: i32, cy: i32| (0..9).contains(&cx) && (0..9).contains(&cy) && rows[cy as usize] >> cx & 1 == 1;
    let pitch = side / 9.0;
    for cy in 0..9 {
        for cx in 0..9 {
            if !lit(cx, cy) {
                continue;
            }
            let near = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().filter(|(dx, dy)| lit(cx + dx, cy + dy)).count();
            let r = share * pitch / 2.0 * SOFT[near];
            cv.circle((x + (cx as f32 + 0.5) * pitch) * fp::SCALE, (y + (cy as f32 + 0.5) * pitch) * fp::SCALE, r * fp::SCALE, color);
        }
    }
}

/// The scrim under a sheet: a tone laid over what is there, weighed as the reference's
/// browser weighs it (both terms in whole 255ths, each rounded), so that what shows through
/// has the reference's exact tones. The canvas's own blend is a step off in places.
fn veil(cv: &mut Canvas, area: Rect, tone: Color, share: f32) {
    let a = (((tone >> 24) & 0xff) as f32 * share.clamp(0.0, 1.0)).round() as u32;
    if a == 0 {
        return;
    }
    let part = |v: u32, w: u32| (v * w + 127) / 255;
    let over = [16, 8, 0].map(|shift| part((tone >> shift) & 0xff, a));
    let area = area.intersect(cv.clip());
    for y in area.y0..area.y1 {
        let row = y as usize * violet::W;
        for px in &mut cv.px[row + area.x0 as usize..row + area.x1 as usize] {
            let under = *px;
            let mut out = 0xff00_0000;
            for (i, shift) in [16, 8, 0].into_iter().enumerate() {
                out |= (over[i] + part((under >> shift) & 0xff, 255 - a)).min(255) << shift;
            }
            *px = out;
        }
    }
}

// ---------------------------------------------------------------- the application

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Search,
    Address,
}

/// What a finger came down on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Nothing,
    Search,
    Clear,
    /// The window of the list, between or beside what can be touched.
    List,
    /// A row, away from its key.
    Row(usize),
    /// The key of a row, with the room round it.
    RowKey(usize),
    /// The row that offers to have it built: the whole row is the key.
    Build,
    Add,
    SheetField,
    SheetKey,
    /// The sheet, between its parts: it can be dragged down.
    Sheet,
    Scrim,
    Ask,
    Dismiss,
}

struct Down {
    target: Target,
    x: f32,
    y: f32,
    scroll: f32,
    /// Where the sheet stood.
    sheet: f32,
    dragged: bool,
    /// The last places of the finger, for its speed when it lifts.
    trail: Vec<(Instant, f32)>,
}

struct Store {
    suggestion: Option<Entry>,
    entries: Vec<Entry>,
    query: String,
    address: String,
    typing: Option<Field>,
    keyboard: Keyboard,
    /// The finger that is down came down on the keyboard.
    on_keys: bool,
    scroll: f32,
    /// The list's physics (thrown, past its ends and back): `scroll` follows it.
    list: fp::scroll::Scroller,
    /// The touch being handled was sampled at this time (`Event::t_us`).
    stamp: u64,
    message: String,
    down: Option<Down>,
    pressed: Option<Target>,
    /// The height of the key that adds an application, on its way between a module and a control.
    /// The keyboard was asked up (it rises and falls by itself; the key rides on it).
    kb_on: bool,
    /// The sheet: asked for, still to be seen, and how far below its rest it stands.
    sheet_open: bool,
    sheet_shown: bool,
    sheet: Motion,
    /// The sheet was let go with a flick: it goes on at the finger's speed.
    sheet_thrown: bool,
    /// Fetches in progress and when each began.
    fetching: HashMap<String, Instant>,
    /// What the Agent was asked for and has not arrived yet.
    asked: HashSet<String>,
    /// What has just arrived, and when.
    landed: HashMap<String, Instant>,
    /// Since when the build picture plays.
    building: Option<Instant>,
}

impl Store {
    fn new() -> Self {
        Self {
            suggestion: None,
            entries: catalog(),
            query: String::new(),
            address: String::new(),
            typing: None,
            keyboard: Keyboard::with_action("search"),
            on_keys: false,
            scroll: 0.0,
            list: fp::scroll::Scroller::new(1.0, 0.0),
            stamp: 0,
            message: String::new(),
            down: None,
            pressed: None,
            kb_on: false,
            sheet_open: false,
            sheet_shown: false,
            sheet: Motion::at(0.0),
            sheet_thrown: false,
            fetching: HashMap::new(),
            asked: HashSet::new(),
            landed: HashMap::new(),
            building: None,
        }
    }

    /// The Store has the screen again, or the applications on the handset changed.
    fn enter(&mut self) {
        self.entries = catalog();
        self.arrivals();
        let path = "/tmp/.faceplate-suggestion";
        if let Ok(id) = fs::read_to_string(path) {
            let _ = fs::remove_file(path);
            self.suggestion = self
                .entries
                .iter()
                .find(|entry| !entry.installed && entry.id == id)
                .cloned();
        }
        if self.suggestion.is_some() {
            self.typing = None;
        }
        self.mark_build();
    }

    /// What was asked for and is on the handset now has arrived: its fetch is over, and the
    /// fill lets go, the check mark draws itself and the picture takes its ink from this moment.
    fn arrivals(&mut self) {
        let here: Vec<String> = self.entries.iter().filter(|e| e.installed && self.asked.contains(&e.id)).map(|e| e.id.clone()).collect();
        for id in here {
            self.asked.remove(&id);
            self.fetching.remove(&id);
            self.landed.insert(id, Instant::now());
        }
    }

    /// Another application has the screen: a bar that was filling is back at rest. What was
    /// asked for is remembered, so its arrival is shown when the Store is seen again.
    fn leave(&mut self) {
        self.suggestion = None;
        self.fetching.clear();
        self.down = None;
        self.pressed = None;
        self.on_keys = false;
    }

    fn results(&self) -> Vec<&Entry> {
        narrowed(&self.entries, &self.query)
    }

    /// Nothing matches what is typed: the row that offers to have it built is shown.
    fn offers_build(&self) -> bool {
        !self.query.trim().is_empty() && self.results().is_empty()
    }

    fn mark_build(&mut self) {
        self.building = if self.offers_build() { self.building.or(Some(Instant::now())) } else { None };
    }

    fn state(&self, entry: &Entry) -> KeyState {
        KeyState::of(entry.installed, self.fetching.contains_key(&entry.id), self.landed.get(&entry.id).map(|at| since(*at)))
    }

    // ---------------------------------------------------------------- where things stand

    /// The foot of the screen's own parts: over the bottom safe area, or over the keyboard.
    fn foot(&self) -> f32 {
        let floor = if self.typing.is_some() { keyboard::TOP as f32 / fp::SCALE } else { H };
        floor - screen().safe_bottom
    }

    /// How far the keyboard is up, 0 to 1.
    fn up(&self) -> f32 {
        if self.typing.is_some() || self.keyboard.moving() { self.keyboard.up() } else { 0.0 }
    }

    /// The top and the height of the key that adds an application. It follows the keyboard
    /// like every key at the foot of a screen (the design's "key and keyboard, corrected", 2
    /// December): its height is a function of the keyboard's place, worked out in the same
    /// frame, and it ends 8 above the keyboard. No movement of its own.
    fn add_key(&self) -> (f32, f32) {
        let up = self.up();
        let h = keyboard::key_height(Self::key_h(), up);
        (H - keyboard::HEIGHT * up - keyboard::foot(up) - h, h)
    }

    /// Where the window of the list begins and ends.
    fn window(&self) -> (f32, f32) {
        (head().1, self.add_key().0 - layout::SEAM)
    }

    fn rows(&self) -> usize {
        if self.offers_build() { 1 } else { self.results().len() }
    }

    fn most_scroll(&self) -> f32 {
        let (top, foot) = self.window();
        let n = self.rows() as f32;
        let content = n * row_h() + (n - 1.0).max(0.0) * layout::SEAM + LIST_FOOT;
        (content - (foot - top)).max(0.0)
    }

    fn row_top(&self, i: usize) -> f32 {
        self.window().0 + i as f32 * (row_h() + layout::SEAM) - self.scroll
    }

    fn key_h() -> f32 {
        fp::look().key
    }

    /// How high the sheet's parts stand together, and how far it travels to be gone.
    fn sheet_travel(&self) -> f32 {
        let note = if self.message.is_empty() { 0.0 } else { space::S4 + fp::t().caption.line };
        let stack = GRAB.1 + space::S4 + layout::SEAM_TIGHT + size::CONTROL_LG + note + layout::SEAM_TIGHT + Self::key_h();
        stack + screen().safe_bottom.max(layout::MARGIN) + SHEET_BEYOND
    }

    /// The tops of the sheet's grab line, its field and its key, as it stands now.
    fn sheet_parts(&self) -> (f32, f32, f32) {
        let note = if self.message.is_empty() { 0.0 } else { space::S4 + fp::t().caption.line };
        let key = self.foot() + self.sheet.value - Self::key_h();
        let field = key - layout::SEAM_TIGHT - note - size::CONTROL_LG;
        (field - layout::SEAM_TIGHT - space::S4 - GRAB.1, field, key)
    }

    /// The two keys of an application that is not built yet: asking the agent across three
    /// columns, and removing the suggestion in the fourth.
    fn suggestion_keys(&self) -> (f32, f32, f32, f32) {
        let u = tokens::module(screen().width, layout::COLS_COMPACT);
        let wide = 3.0 * u + 2.0 * layout::SEAM;
        (self.foot() - Self::key_h(), layout::MARGIN, wide, layout::MARGIN + wide + layout::SEAM)
    }

    fn hit(&self, x: f32, y: f32) -> Target {
        let across = (layout::MARGIN..layout::MARGIN + FULL).contains(&x);
        if self.suggestion.is_some() {
            let (top, ask_x, ask_w, drop_x) = self.suggestion_keys();
            if !(top..top + Self::key_h()).contains(&y) {
                return Target::Nothing;
            }
            return if (ask_x..ask_x + ask_w).contains(&x) {
                Target::Ask
            } else if (drop_x..layout::MARGIN + FULL).contains(&x) {
                Target::Dismiss
            } else {
                Target::Nothing
            };
        }
        if self.sheet_open {
            let (grab, field, key) = self.sheet_parts();
            return if !across || y < grab - space::S8 || y >= key + Self::key_h() {
                Target::Scrim
            } else if (field..field + size::CONTROL_LG).contains(&y) {
                Target::SheetField
            } else if y >= key {
                Target::SheetKey
            } else {
                Target::Sheet
            };
        }
        let (field, _) = head();
        let (top, foot) = self.window();
        let (add_top, add_h) = self.add_key();
        if !across {
            return Target::Nothing;
        }
        if (field..field + size::CONTROL_MD).contains(&y) {
            return if !self.query.is_empty() && parts::search_clear_hit(x, layout::MARGIN, FULL) { Target::Clear } else { Target::Search };
        }
        if y >= add_top && y < add_top + add_h {
            return Target::Add;
        }
        if y < top || y >= foot {
            return Target::Nothing;
        }
        let pitch = row_h() + layout::SEAM;
        let within = y - top + self.scroll;
        let i = (within / pitch) as usize;
        if within - i as f32 * pitch >= row_h() || i >= self.rows() {
            return Target::List;
        }
        if self.offers_build() {
            return Target::Build;
        }
        // the key's target reaches 12 beyond it: the whole end of the row
        if x >= layout::MARGIN + FULL - SQUARE - 2.0 * BETWEEN { Target::RowKey(i) } else { Target::Row(i) }
    }

    // ---------------------------------------------------------------- what a touch does

    fn ask(&mut self, request: &str) -> bool {
        match fp::ask_agent(request) {
            Ok(()) => true,
            Err(_) => {
                self.message = "Couldn’t open the agent".into();
                false
            }
        }
    }

    fn open(&mut self, id: &str) {
        let _ = violet::sys(&format!("set home.restore {id}"));
        if fp::request_open(id).is_err() {
            self.message = "Couldn’t open this application".into()
        }
    }

    /// Fetch an application that is not on the handset: the Agent is asked to find or build it.
    fn fetch(&mut self, entry: &Entry) {
        if entry.installed || self.fetching.contains_key(&entry.id) {
            return;
        }
        self.fetching.insert(entry.id.clone(), Instant::now());
        if self.ask(&format!("Find or build the {} application for this phone", entry.title)) {
            self.asked.insert(entry.id.clone());
        } else {
            self.fetching.remove(&entry.id);
        }
    }

    fn show_sheet(&mut self) {
        self.address.clear();
        self.message.clear();
        self.sheet_open = true;
        self.sheet_shown = true;
        self.sheet_thrown = false;
        self.sheet.set(self.sheet_travel());
        self.sheet.to(0.0, 0.0);
    }

    fn hide_sheet(&mut self, velocity: f32) {
        self.sheet_open = false;
        if self.typing == Some(Field::Address) {
            self.typing = None;
        }
        self.sheet_thrown = velocity > gesture::FLICK_VELOCITY;
        self.sheet.to(self.sheet_travel(), velocity);
    }

    /// Hand what is written in the sheet to the Agent.
    fn hand_over(&mut self) {
        let Some(repo) = repository(&self.address) else {
            self.message = "Enter a GitHub owner and repository".into();
            return;
        };
        self.message.clear();
        if self.ask(&format!("Add the application at github.com/{repo}")) {
            self.address.clear();
            self.hide_sheet(0.0);
        }
    }

    fn input(&mut self, key: Key) {
        let Some(field) = self.typing else { return };
        if key == Key::Go {
            // "search" and "done" both put the keyboard away; the sheet's own key hands over
            self.typing = None;
            return;
        }
        let text = match field {
            Field::Search => &mut self.query,
            Field::Address => &mut self.address,
        };
        if self.keyboard.press(key, text, 256) && field == Field::Search {
            self.scroll = 0.0;
            self.list.set(0.0);
            self.mark_build();
        }
    }

    fn tap(&mut self, target: Target) {
        self.message.clear();
        // a touch anywhere else on the screen takes the caret out of the search field
        if self.typing == Some(Field::Search) && !matches!(target, Target::Search | Target::Clear) {
            self.typing = None;
        }
        match target {
            Target::Search | Target::Clear => {
                if target == Target::Clear {
                    self.query.clear();
                    self.scroll = 0.0;
            self.list.set(0.0);
                    self.mark_build();
                }
                if self.typing != Some(Field::Search) {
                    self.typing = Some(Field::Search);
                    self.keyboard = Keyboard::with_action("search");
                }
            }
            Target::Add => self.show_sheet(),
            Target::Build => {
                let request = format!("Build {}", self.query.trim());
                self.ask(&request);
            }
            Target::Row(i) | Target::RowKey(i) => {
                let Some(entry) = self.results().get(i).map(|e| (*e).clone()) else { return };
                if entry.installed {
                    self.open(&entry.id);
                } else if matches!(target, Target::RowKey(_)) {
                    self.fetch(&entry);
                }
            }
            Target::SheetField => {
                if self.typing != Some(Field::Address) {
                    self.typing = Some(Field::Address);
                    self.keyboard = Keyboard::with_action("done");
                }
            }
            Target::SheetKey => self.hand_over(),
            Target::Scrim => self.hide_sheet(0.0),
            Target::Ask => {
                if let Some(entry) = self.suggestion.clone() {
                    self.ask(&format!("Build a {} application", entry.title.to_lowercase()));
                }
            }
            Target::Dismiss => {
                if let Some(entry) = &self.suggestion {
                    if fs::write("/tmp/.faceplate-suggestion.dismiss", &entry.id).is_ok() {
                        violet::home();
                    }
                }
            }
            Target::Nothing | Target::List | Target::Sheet => {}
        }
    }

    /// True when the screen needs drawing.
    fn touch(&mut self, kind: u16, px: i32, py: i32) -> bool {
        use device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
        // a touch that begins on the keyboard is the keyboard's until it lifts
        if self.typing.is_some() && (self.on_keys || (kind == TOUCH_DOWN && py >= keyboard::TOP)) {
            self.on_keys = kind != TOUCH_UP;
            let context = match self.typing {
                Some(Field::Address) => self.address.clone(),
                _ => self.query.clone(),
            };
            for key in self.keyboard.touch(kind, px, py, &context) {
                self.input(key);
            }
            return true;
        }
        let (x, y) = (px as f32 / fp::SCALE, py as f32 / fp::SCALE);
        let now = Instant::now();
        match kind {
            TOUCH_DOWN => {
                let target = self.hit(x, y);
                self.pressed = matches!(target, Target::RowKey(_) | Target::Build | Target::Add | Target::SheetKey | Target::Ask | Target::Dismiss).then_some(target);
                if let Target::RowKey(i) = target {
                    // only a key that does something answers a touch
                    if self.results().get(i).is_some_and(|e| self.state(e) == KeyState::Busy) {
                        self.pressed = None;
                    }
                }
                // a list still moving is caught where it is: that touch presses nothing
                let t_us = fp::scroll::stamp(self.stamp, now);
                let (top, foot) = self.window();
                let mut caught = false;
                if matches!(target, Target::List | Target::Row(_) | Target::RowKey(_) | Target::Build) {
                    self.list.resize(foot - top, self.most_scroll());
                    if !self.list.moving() {
                        self.list.set(self.scroll);
                    }
                    caught = self.list.down(y, t_us, now);
                    if caught {
                        self.scroll = self.list.offset();
                        self.pressed = None;
                    }
                }
                self.down = Some(Down { target: if caught { Target::List } else { target }, x, y, scroll: self.scroll, sheet: self.sheet.value, dragged: caught, trail: vec![(now, y)] });
                self.pressed.is_some() || caught
            }
            TOUCH_MOVE => {
                let travel = self.sheet_travel();
                let t_us = fp::scroll::stamp(self.stamp, now);
                let Some(down) = self.down.as_mut() else { return false };
                down.trail.push((now, y));
                let window = Duration::from_millis(gesture::VELOCITY_WINDOW as u64);
                down.trail.retain(|(at, _)| now.duration_since(*at) <= window);
                if !down.dragged && (y - down.y).abs() > gesture::SLOP {
                    down.dragged = true;
                }
                let away = (x - down.x).hypot(y - down.y) > tokens::press::CANCEL_DISTANCE;
                let mut redraw = false;
                if (down.dragged || away) && self.pressed.take().is_some() {
                    redraw = true;
                }
                if !down.dragged {
                    self.list.sample(y, t_us);
                    return redraw;
                }
                match down.target {
                    Target::List | Target::Row(_) | Target::RowKey(_) | Target::Build => {
                        // the list follows the finger one to one, and gives past its ends
                        self.list.moved(y, t_us);
                        self.scroll = self.list.offset();
                        true
                    }
                    Target::Sheet | Target::SheetField | Target::SheetKey => {
                        // so does the sheet, downward; upward it resists
                        let to = down.sheet + y - down.y;
                        self.sheet.set(if to < 0.0 { springs::rubberband(to, travel) } else { to });
                        true
                    }
                    _ => redraw,
                }
            }
            TOUCH_UP => {
                let Some(down) = self.down.take() else { return false };
                self.pressed = None;
                if matches!(down.target, Target::List | Target::Row(_) | Target::RowKey(_) | Target::Build) {
                    // let go: the list goes on, or comes back from past an end
                    self.list.up(fp::scroll::stamp(self.stamp, now), now);
                }
                if !down.dragged {
                    if (x - down.x).hypot(y - down.y) <= gesture::SLOP {
                        self.tap(down.target);
                    }
                    return true;
                }
                if matches!(down.target, Target::Sheet | Target::SheetField | Target::SheetKey) {
                    // let go: it leaves if where its momentum points is past half its way
                    let velocity = down.trail.first().filter(|(at, _)| now > *at).map_or(0.0, |(at, from)| (y - from) / now.duration_since(*at).as_secs_f32());
                    let travel = self.sheet_travel();
                    if self.sheet.value + springs::project(velocity, gesture::DECELERATION_FAST) > travel * gesture::DISMISS_FRACTION {
                        self.hide_sheet(velocity);
                    } else {
                        self.sheet_thrown = velocity.abs() > gesture::FLICK_VELOCITY;
                        self.sheet.to(0.0, velocity);
                    }
                }
                true
            }
            _ => false,
        }
    }

    // ---------------------------------------------------------------- time

    /// Move what is on its way. True while anything still moves.
    fn advance(&mut self) -> bool {
        let now = Instant::now();
        let on = self.typing.is_some();
        if on != self.kb_on {
            if on { self.keyboard.show() } else { self.keyboard.hide() }
            self.kb_on = on;
        }
        self.keyboard.advance(now);
        self.sheet.advance(now, if self.sheet_thrown { &spring::THROW } else { &spring::SHEET }, 0.05);
        if self.sheet_shown && !self.sheet_open && !self.sheet.moving() {
            self.sheet_shown = false;
            self.sheet.set(0.0);
        }
        self.landed.retain(|_, at| held_ms().is_some() || since(*at) < motion::landing_ms());
        let (top, foot) = self.window();
        self.list.resize(foot - top, self.most_scroll());
        let thrown = self.list.moving();
        if thrown {
            self.list.step(now);
            self.scroll = self.list.offset();
        } else if !self.down.as_ref().is_some_and(|d| d.dragged) {
            self.scroll = self.scroll.clamp(0.0, self.most_scroll());
        }
        let clocks = held_ms().is_none() && (!self.fetching.is_empty() || !self.landed.is_empty() || self.building.is_some());
        thrown || self.keyboard.moving() || self.sheet.moving() || (clocks && self.suggestion.is_none())
    }

    /// The keyboard's own time: delete repeats while it is held, the letter above the finger goes.
    fn tick(&mut self) -> bool {
        if self.typing.is_none() {
            return false;
        }
        let (keys, redraw) = self.keyboard.tick();
        let typed = !keys.is_empty();
        for key in keys {
            self.input(key);
        }
        typed || redraw
    }

    fn wait(&self) -> Option<Duration> {
        self.keyboard.next_tick().filter(|_| self.typing.is_some()).map(|at| at.saturating_duration_since(Instant::now()))
    }

    // ---------------------------------------------------------------- drawing

    /// The key of a row: one quiet square in every state; only the picture in it changes.
    /// `drawn` is how much of that picture is drawn, from its left (the check mark draws itself).
    #[allow(clippy::too_many_arguments)]
    fn row_key(&self, cv: &mut Canvas, x: f32, y: f32, state: Option<KeyState>, drawn: f32, pressed: bool, spun: f32) {
        let bx = fp::b();
        let fill = if pressed { bx.recess } else { bx.key_well };
        fp::plate(cv, fp::bounds(x, y, SQUARE, SQUARE), fill);
        let glyph = size::ICON_SM;
        let (gx, gy) = (x + (SQUARE - glyph) / 2.0, y + (SQUARE - glyph) / 2.0);
        match state.map(KeyState::glyph) {
            // the row that builds: the arrow
            None => fp::icon(cv, "arrow-right", gx, gy, glyph, bx.ink_1),
            Some(Some(name)) => {
                let clip = cv.clip();
                cv.set_clip(clip.intersect(fp::bounds(gx, gy, glyph * drawn.clamp(0.0, 1.0), glyph)));
                fp::icon(cv, name, gx, gy, glyph, bx.ink_1);
                cv.set_clip(clip);
            }
            Some(None) => spinner(cv, x + SQUARE / 2.0, y + SQUARE / 2.0, glyph, motion::spin(spun), bx.ink_1, fill),
        }
    }

    fn draw_rows(&self, cv: &mut Canvas, f: &Typography) {
        let bx = fp::b();
        let (top, foot) = self.window();
        let x = layout::MARGIN;
        let h = row_h();
        let heading = fp::t().heading;
        let name_x = x + BETWEEN + SQUARE + BETWEEN;
        let name_w = FULL - 2.0 * (BETWEEN + SQUARE + BETWEEN);
        let key_x = x + FULL - BETWEEN - SQUARE;
        let inset = (SQUARE - size::ICON_LG) / 2.0;
        let outer = cv.clip();
        let window = outer.intersect(fp::bounds(x, top, FULL, foot - top));
        cv.set_clip(window);
        if self.offers_build() {
            let y = self.row_top(0);
            fp::plate(cv, fp::bounds(x, y, FULL, h), bx.key);
            let frame = art::small_film("build").map_or(0, |(fps, frames)| motion::film_loop(fps, frames.len(), self.building.map_or(0.0, since) as f64));
            build_picture(cv, frame, x + BETWEEN + inset, y + (h - size::ICON_LG) / 2.0, size::ICON_LG, bx.ink_1);
            let text_top = y + (h - heading.line) / 2.0;
            f.label(cv, heading, "Build", name_x, text_top, bx.ink_2);
            let lead = f.width(heading, "Build ");
            let wanted = format!("“{}”", self.query.trim());
            f.label(cv, heading, &f.fit(heading, &wanted, name_w - lead), name_x + lead, text_top, bx.ink_1);
            self.row_key(cv, key_x, y + (h - SQUARE) / 2.0, None, 1.0, self.pressed == Some(Target::Build), 0.0);
        }
        let found = if self.offers_build() { Vec::new() } else { self.results() };
        for (i, entry) in found.iter().enumerate() {
            let y = self.row_top(i);
            if y >= foot || y + h <= top {
                continue;
            }
            let row = fp::bounds(x, y, FULL, h);
            fp::plate(cv, row, bx.key);
            let state = self.state(entry);
            let landing = self.landed.get(&entry.id).map(|at| since(*at));
            // what filled the bar: growing while it is fetched, cut away toward the key when it has come
            let filled = match (self.fetching.get(&entry.id), landing.and_then(motion::wipe)) {
                (Some(began), _) => Some((0.0, motion::fill(since(*began)), 1.0)),
                (None, Some((cut, tone))) => Some((cut, 1.0, tone)),
                _ => None,
            };
            if let Some((from, to, tone)) = filled {
                cv.set_clip(window.intersect(fp::bounds(x + FULL * from, y, FULL * (to - from), h)));
                fp::plate(cv, row, violet::mix(bx.key, bx.level_soft, tone));
                cv.set_clip(window);
            }
            // what is here is told by its picture: full ink, or faint
            let ink = match (entry.installed, landing) {
                (true, Some(ms)) => violet::mix(bx.ink_3, bx.ink_1, motion::tint(ms)),
                (true, None) => bx.ink_1,
                _ => bx.ink_3,
            };
            // an application that has just come plays its picture once (at this size only a
            // picture that has a film of nine dots moves)
            let frame = match (landing, art::small_film(&entry.picture)) {
                (Some(ms), Some((fps, frames))) => motion::film_once(fps, frames.len(), ms as f64),
                _ => 0,
            };
            fp::picture(cv, &entry.picture, frame, x + BETWEEN + inset, y + (h - size::ICON_LG) / 2.0, size::ICON_LG, (Hold::Grid, Hold::Grid), ink, None);
            f.label(cv, heading, &f.fit(heading, &entry.title, name_w), name_x, y + (h - heading.line) / 2.0, bx.ink_1);
            let drawn = match (state, landing) {
                (KeyState::Done, Some(ms)) => motion::check(ms),
                _ => 1.0,
            };
            let spun = self.fetching.get(&entry.id).map_or(0.0, |began| since(*began));
            self.row_key(cv, key_x, y + (h - SQUARE) / 2.0, Some(state), drawn, self.pressed == Some(Target::RowKey(i)), spun);
        }
        cv.set_clip(outer);
        parts::round_window(cv, x, top, FULL, foot - top);
    }

    fn draw_suggestion(&self, cv: &mut Canvas, f: &Typography, entry: &Entry) {
        let g = fp::g();
        let (keys, ask_x, ask_w, drop_x) = self.suggestion_keys();
        // the display zone rests on the deck: the picture, the name over what it is, a line of help
        let body = fp::t().body;
        let lines = parts::wrap(f, body, "Ask the agent to build it: say what it should do.", screen().width - 2.0 * layout::INSET);
        let mut y = keys - layout::SEAM - layout::STACK_LG - lines.len() as f32 * body.line;
        for (i, line) in lines.iter().enumerate() {
            f.label(cv, body, line, layout::INSET, y + i as f32 * body.line, g.ink_2);
        }
        let name = fp::t().readout_sm;
        y -= layout::STACK_LG + 2.0 * name.line;
        f.label(cv, name, &entry.title, layout::INSET, y, g.ink_1);
        f.label(cv, name, "not built yet", layout::INSET, y + name.line, g.ink_3);
        y -= layout::STACK_LG + space::S96;
        fp::application_picture(cv, &entry.picture, 0, layout::INSET, y, space::S96, g.ink_1);
        let h = Self::key_h();
        block_key(cv, f, ask_x, keys, ask_w, h, "Ask the agent", Some("mic"), false, Tone::Strong, self.pressed == Some(Target::Ask));
        block_key(cv, f, drop_x, keys, layout::MARGIN + FULL - drop_x, h, "", Some("trash"), false, Tone::Accent, self.pressed == Some(Target::Dismiss));
        fp::home_indicator(cv);
    }

    fn draw_sheet(&self, cv: &mut Canvas, f: &Typography) {
        let (g, bx) = (fp::g(), fp::b());
        let travel = self.sheet_travel();
        // the scrim clears as the sheet goes down: with its place, not on a timer
        let shown = (1.0 - self.sheet.value / travel).clamp(0.0, 1.0);
        let floor = if self.typing.is_some() { keyboard::TOP as f32 / fp::SCALE } else { H };
        veil(cv, fp::bounds(0.0, 0.0, screen().width, floor), g.scrim, shown);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, 0.0, screen().width, floor)));
        let (grab, field, key) = self.sheet_parts();
        let x = layout::MARGIN;
        cv.round_rect_alpha(fp::bounds((screen().width - GRAB.0) / 2.0, grab, GRAB.0, GRAB.1), fp::look().corner.inner * fp::SCALE, bx.key, shown);
        // one field, as the system's input is built: its name at the top, what is typed at the foot
        fp::tile(cv, fp::bounds(x, field, FULL, size::CONTROL_LG), bx.key);
        f.label(cv, fp::t().caption, "GitHub", x + layout::PAD, field + layout::PAD, bx.ink_2);
        let body = fp::t().body;
        let line = field + size::CONTROL_LG - layout::PAD - body.line;
        let inner = FULL - 2.0 * layout::PAD;
        let caret = self.typing == Some(Field::Address);
        let written = f.width(body, &self.address);
        // a long address moves left so that its end and the caret stay in the field
        let shift = (written + size::STROKE_MARK - inner).max(0.0);
        let text_clip = cv.clip();
        cv.set_clip(text_clip.intersect(fp::bounds(x + layout::PAD, field, inner, size::CONTROL_LG)));
        if self.address.is_empty() {
            f.label(cv, body, "github.com/you/app", x + layout::PAD, line, bx.ink_4);
        } else {
            f.label(cv, body, &self.address, x + layout::PAD - shift, line, bx.ink_1);
        }
        if caret {
            cv.fill(fp::bounds(x + layout::PAD + written - shift, line - 1.0, size::STROKE_MARK / 2.0 + 0.5, body.line + 2.0), bx.accent);
        }
        cv.set_clip(text_clip);
        if !self.message.is_empty() {
            // the field's own note, as the system's input says what is wrong
            f.label(cv, fp::t().caption, &self.message, x + layout::PAD, field + size::CONTROL_LG + space::S4, g.fault);
        }
        block_key(cv, f, x, key, FULL, Self::key_h(), "Hand to the agent", Some("arrow-right"), true, Tone::Accent, self.pressed == Some(Target::SheetKey));
        cv.set_clip(clip);
    }

    fn draw(&self, cv: &mut Canvas, f: &Typography, old: &Fonts) {
        parts::ground(cv);
        if let Some(entry) = &self.suggestion {
            self.draw_suggestion(cv, f, entry);
            return;
        }
        let foot = parts::title(cv, f, "Store", false);
        parts::search(cv, f, layout::MARGIN, foot + layout::STACK_MD, FULL, "Search applications", &self.query, self.typing == Some(Field::Search));
        self.draw_rows(cv, f);
        // while the sheet is up the large key under it is out of sight; it is back the moment
        // the sheet starts to leave
        if !self.sheet_open {
            let (top, h) = self.add_key();
            block_key(cv, f, layout::MARGIN, top, FULL, h, "Add an app", Some("plus"), false, Tone::Accent, self.pressed == Some(Target::Add));
        }
        if !self.message.is_empty() && !self.sheet_shown {
            // something could not be done: said on the strong surface, over the foot of the list
            let (_, window_foot) = self.window();
            let (h, label) = (size::CONTROL_MD, fp::t().label);
            let y = window_foot - h;
            fp::plate(cv, fp::bounds(layout::MARGIN, y, FULL, h), fp::b().strong);
            f.label(cv, label, &f.fit(label, &self.message, FULL - 2.0 * layout::PAD_LG), layout::MARGIN + layout::PAD_LG, y + (h - label.line) / 2.0, fp::b().on_strong);
        }
        if self.typing.is_none() {
            fp::home_indicator(cv)
        }
        if self.sheet_shown {
            self.draw_sheet(cv, f);
        }
        if self.typing.is_some() || self.keyboard.moving() {
            self.keyboard.draw(cv, old)
        }
    }
}

fn main() {
    let mut scr = Screen::open().expect("display");
    let mut cv = scr.canvas();
    let events = violet::events().expect("input");
    let f = Typography::load();
    let old = Fonts::load();
    let mut app = Store::new();
    app.enter();
    let mut active = true;
    let mut dirty = true;
    println!("store: ready");
    loop {
        let moving = app.advance();
        dirty |= app.tick();
        if active && dirty {
            app.draw(&mut cv, &f, &old);
            scr.show_all(&cv);
            dirty = false;
        }
        // one frame at a time while something moves; else until the keyboard needs its time
        let timeout = if active && moving { Some(violet::frame::due()) } else { app.wait().filter(|_| active) };
        let mut next = match timeout {
            Some(wait) => match events.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    dirty |= moving;
                    None
                }
                Err(_) => return,
            },
            None => match events.recv() {
                Ok(e) => Some(e),
                Err(_) => return,
            },
        };
        // handle everything that queued up, then draw once
        while let Some(e) = next {
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                app.leave();
                active = false;
            } else if e.focus_gained() {
                active = true;
                fp::refresh();
                app.enter();
                dirty = true;
            } else if e.kind == device::LIFECYCLE && e.value == device::APPS_CHANGED {
                // (behind another application it waits: the catalogue is read again when the
                // Store is seen, so an arrival is shown then)
                if active {
                    app.enter();
                    dirty = true;
                }
            } else if matches!(e.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
                if active {
                    app.stamp = e.t_us;
                    dirty |= app.touch(e.kind, e.x, e.y);
                }
            } else if let Some(key) = keyboard::from_event(&e) {
                if active && app.typing.is_some() {
                    app.input(key);
                    dirty = true;
                }
            }
            next = events.try_recv().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    fn entry(id: &str, title: &str, installed: bool) -> Entry {
        Entry { id: id.into(), title: title.into(), picture: id.into(), installed }
    }

    fn five() -> Vec<Entry> {
        [("weather", "Weather"), ("browser", "Browser"), ("camera", "Camera"), ("messages", "Messages"), ("calendar", "Calendar")]
            .into_iter()
            .map(|(id, title)| entry(id, title, false))
            .collect()
    }

    fn store() -> Store {
        wear(settings_from(&[]));
        Store { entries: five(), ..Store::new() }
    }

    #[test]
    fn typing_narrows_the_list_the_earlier_match_first() {
        let all = five();
        let names = |q: &str| narrowed(&all, q).iter().map(|e| e.title.as_str()).collect::<Vec<_>>();
        assert_eq!(names(""), ["Weather", "Browser", "Camera", "Messages", "Calendar"]);
        assert_eq!(names("ca"), ["Camera", "Calendar"]);
        assert_eq!(names("e"), ["Weather", "Messages", "Camera", "Calendar", "Browser"]);
        assert!(names("tides").is_empty());
    }

    #[test]
    fn a_github_address_is_an_owner_and_a_repository() {
        assert_eq!(repository("github.com/you/app"), Some("you/app".into()));
        assert_eq!(repository("https://github.com/you/app/"), Some("you/app".into()));
        assert_eq!(repository("you/app"), Some("you/app".into()));
        assert_eq!(repository("you"), None);
        assert_eq!(repository("you/../app"), None);
        assert_eq!(repository("you/app name"), None);
    }

    #[test]
    fn the_parts_stand_where_the_reference_measures_them() {
        let s = store();
        // handoff/screens/store.json: the field 106, the first row 170, the key 707 × 81
        assert_eq!(head(), (106.0, 170.0));
        assert_eq!(s.add_key(), (707.0, 81.0));
        assert_eq!(s.window(), (170.0, 703.0));
        assert_eq!(s.row_top(1), 238.0);
        assert_eq!(s.most_scroll(), 0.0, "five rows fit");
        // the key's square and its target at the end of the row
        assert_eq!(s.hit(316.0, 202.0), Target::RowKey(0));
        assert_eq!(s.hit(290.0, 172.0), Target::RowKey(0));
        assert_eq!(s.hit(200.0, 202.0), Target::Row(0));
        assert_eq!(s.hit(200.0, 236.0), Target::List, "the seam between two rows");
        assert_eq!(s.hit(200.0, 130.0), Target::Search);
        assert_eq!(s.hit(200.0, 750.0), Target::Add);
    }

    #[test]
    fn the_key_that_adds_follows_the_keyboard_in_the_same_frame_and_nothing_else() {
        let mut s = store();
        assert_eq!(s.add_key(), (707.0, 81.0));
        // text in the field no longer lowers it (the design, 2 December: the Store has no rule of its own)
        s.query = "ca".into();
        assert_eq!(s.add_key(), (707.0, 81.0));
        // with the keyboard up it is a control high, 8 above the keyboard
        s.typing = Some(Field::Search);
        s.keyboard.stand();
        assert_eq!(s.add_key(), (512.0, 48.0));
    }

    #[test]
    fn a_touch_elsewhere_takes_the_caret_out_of_the_field() {
        let mut s = store();
        s.tap(Target::Search);
        assert_eq!(s.typing, Some(Field::Search));
        s.tap(Target::Search);
        assert_eq!(s.typing, Some(Field::Search), "a touch on the field keeps it");
        s.tap(Target::List);
        assert_eq!(s.typing, None);
        // the sheet opens without the keyboard; its field brings it, with "done"
        s.tap(Target::Add);
        assert!(s.sheet_open && s.typing.is_none());
        s.tap(Target::SheetField);
        assert_eq!(s.typing, Some(Field::Address));
        s.input(Key::Typed('x'));
        s.input(Key::Go);
        assert_eq!((s.typing, s.address.as_str()), (None, "x"));
        // touching outside the sheet sends it away, and with it the keyboard
        s.tap(Target::SheetField);
        s.tap(Target::Scrim);
        assert!(!s.sheet_open && s.typing.is_none());
    }

    #[test]
    fn nothing_found_makes_the_whole_row_the_key() {
        let mut s = store();
        s.query = "tides".into();
        assert!(s.offers_build());
        assert_eq!(s.rows(), 1);
        assert_eq!(s.hit(40.0, 200.0), Target::Build);
        assert_eq!(s.hit(320.0, 200.0), Target::Build);
        assert_eq!(s.hit(40.0, 300.0), Target::List);
    }

    #[test]
    fn the_sheet_stands_on_the_foot_and_rides_on_the_keyboard() {
        let mut s = store();
        s.sheet_open = true;
        // handoff/screens/store-add.json, with the keyboard up: grab 399, field 409, key 475
        s.typing = Some(Field::Address);
        assert_eq!(s.sheet_parts(), (399.0, 409.0, 475.0));
        assert_eq!(s.hit(180.0, 440.0), Target::SheetField);
        assert_eq!(s.hit(180.0, 500.0), Target::SheetKey);
        assert_eq!(s.hit(180.0, 200.0), Target::Scrim);
        s.typing = None;
        assert_eq!(s.sheet_parts().2, 707.0);
        // 4 + 4 + 2 + 64 + 2 + 81 high, 12 from the foot, 8 beyond
        assert_eq!(s.sheet_travel(), 177.0);
    }

    #[test]
    fn a_fetch_is_remembered_until_the_application_is_here() {
        let mut s = store();
        s.fetching.insert("browser".into(), Instant::now());
        s.asked.insert("browser".into());
        assert_eq!(s.state(&s.entries[1].clone()), KeyState::Busy);
        // the agent takes the screen: the bar is at rest again, the asking is kept
        s.leave();
        assert_eq!(s.state(&s.entries[1].clone()), KeyState::Get);
        assert!(s.asked.contains("browser"));
        // nothing has come yet: nothing lands
        s.arrivals();
        assert!(s.landed.is_empty());
        // the application is on the handset when the Store is seen again: it lands, once
        s.entries[1].installed = true;
        s.arrivals();
        assert!(s.landed.contains_key("browser") && s.asked.is_empty());
        assert_eq!(s.state(&s.entries[1].clone()), KeyState::Done, "for a moment the key shows the check mark");
        s.landed.clear();
        s.arrivals();
        assert!(s.landed.is_empty(), "an application that was here before does not land again");
    }
}
