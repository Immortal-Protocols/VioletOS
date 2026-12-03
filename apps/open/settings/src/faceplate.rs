//! Settings as Faceplate draws it (os/apps/settings.js): the pages are data, drawn by one
//! function. The first page lists what VioletOS can set; "Appearance" gathers every choice
//! of the reference's review panel (HANDOFF section 0, "Appearance on the handset"), each
//! taking effect at once and kept in the shared settings (violet::faceplate::look).
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use super::pages::{Section, Status};
use violet::{
    faceplate::{
        self as fp,
        look::{self, Settings},
        parts::{self, Row, Tone, Trail, FULL, H},
        spring::Motion,
        themes::{RAMP, THEMES},
        tokens::{layout, size, space, spring},
        Typography,
    },
    keyboard::{Key, Keyboard},
    Canvas, Fonts,
};

/// The square key that goes back, for the pages VioletOS draws itself (Wi-Fi, Bluetooth …).
pub fn back_key(cv: &mut Canvas, _ink: u32) {
    parts::back(cv, false);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    System(Section),
    OpenAgent,
    Sound,
    Brightness(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Root,
    Appearance,
    Look,
    Colours,
    Icons,
    Home,
    AgentLook,
    Parts,
    Agent,
    Display,
    Sound,
    Battery,
}

const PAGES: [Page; 11] = [
    Page::Appearance,
    Page::Look,
    Page::Colours,
    Page::Icons,
    Page::Home,
    Page::AgentLook,
    Page::Parts,
    Page::Agent,
    Page::Display,
    Page::Sound,
    Page::Battery,
];

/// What a touch on a row or a field does.
#[derive(Clone, PartialEq, Debug)]
enum Act {
    None,
    Open(Page),
    System(Section),
    Set(&'static str, String),
    UsePreset(usize),
    SavePreset,
    DropPreset(String),
    OpenAgent,
    TryAgent,
    /// Hand the search that found nothing to the agent: "Add a setting: …".
    Ask,
}

enum Part {
    Rows { label: Option<&'static str>, rows: Vec<(Row, Act)> },
    /// One of two to five, in a trough.
    Seg { key: &'static str, label: &'static str, options: &'static [&'static str], caption: Option<&'static str> },
    /// A grey ramp to choose from: the theme's own first, then its thirteen steps.
    Ramp { key: &'static str, label: &'static str },
    Presets { label: &'static str },
    Themes { label: &'static str },
    Slider { key: &'static str, glyph: &'static str },
    Note(&'static str),
    /// A search that found nothing: the bar that hands it to the agent (os.offer).
    Offer,
}

fn options(key: &str) -> &'static [&'static str] {
    look::OPTIONS.iter().find(|(k, _)| *k == key).map(|(_, o)| *o).expect("a setting of Appearance")
}

fn seg(key: &'static str, label: &'static str, caption: Option<&'static str>) -> Part {
    Part::Seg { key, label, options: options(key), caption }
}

/// One of several as a list of low rows, the chosen one checked (`pick` in the reference).
fn pick(key: &'static str, label: &'static str, names: impl Iterator<Item = String>, chosen: &str) -> Part {
    let rows = names
        .map(|name| {
            let on = name == chosen;
            (Row::new(name.clone()).small().trail(Trail::Check(on)), Act::Set(key, name))
        })
        .collect();
    Part::Rows { label: Some(label), rows }
}

fn capital(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

fn preset_name(s: &Settings) -> String {
    s.presets().iter().find(|p| s.wears(p)).map_or("your own".into(), |p| p.name.clone())
}

fn look_name(s: &Settings) -> String {
    if s.look == "own" { "your own".into() } else { s.look.clone() }
}

fn title(page: Page) -> &'static str {
    match page {
        Page::Root => "Settings",
        Page::Appearance => "Appearance",
        Page::Look => "Look",
        Page::Colours => "Colours",
        Page::Icons => "Icons",
        Page::Home => "Home",
        Page::AgentLook => "Agent",
        Page::Parts => "Parts",
        Page::Agent => "Agent",
        Page::Display => "Display",
        Page::Sound => "Sound and touch",
        Page::Battery => "Battery",
    }
}

/// The pages. Each is a function of the settings and the handset's state.
fn page(page: Page, st: &Status) -> Vec<Part> {
    let s = &fp::look().settings;
    let nav = |label: &str, icon: &'static str, value: String, to: Act| (Row::new(label).icon(icon).value(value).trail(Trail::Chevron), to);
    let info = |label: &str, value: &str| (Row::new(label).value(value), Act::None);
    match page {
        Page::Root => vec![
            Part::Rows {
                label: None,
                rows: vec![
                    nav("Wi-Fi", "wifi", st.wifi.clone(), Act::System(Section::Wifi)),
                    nav("Bluetooth", "bluetooth", if st.bt_on { "On" } else { "Off" }.into(), Act::System(Section::Bluetooth)),
                    // VioletOS has no hotspot and no flight mode yet: the rows say so and do nothing
                    (Row::new("Hotspot").icon("link").value("Unavailable"), Act::None),
                    (Row::new("Flight mode").icon("plane").value("Unavailable"), Act::None),
                ],
            },
            Part::Rows {
                label: None,
                rows: vec![
                    nav("Agent", "mic", if st.shield_linked { "Linked" } else { "Open" }.into(), Act::Open(Page::Agent)),
                    nav("Applications", "grid", st.installed.len().to_string(), Act::System(Section::AgentApps)),
                ],
            },
            Part::Rows {
                label: None,
                rows: vec![
                    nav("Appearance", "sliders", look_name(s), Act::Open(Page::Appearance)),
                    nav("Display", "sun", String::new(), Act::Open(Page::Display)),
                    nav("Sound and touch", "volume", String::new(), Act::Open(Page::Sound)),
                ],
            },
            Part::Rows {
                label: None,
                rows: vec![
                    nav("Battery", "battery", if st.battery >= 0 { format!("{}%", st.battery) } else { String::new() }, Act::Open(Page::Battery)),
                    nav("Phone Link", "link", String::new(), Act::System(Section::PhoneLink)),
                ],
            },
            Part::Rows {
                label: None,
                rows: vec![
                    nav("Passcode", "lock", String::new(), Act::System(Section::Passcode)),
                    nav("Date & Time", "clock", String::new(), Act::System(Section::Time)),
                ],
            },
            Part::Rows {
                label: None,
                rows: vec![
                    nav("Updates", "download", String::new(), Act::System(Section::Updates)),
                    nav("About", "info", String::new(), Act::System(Section::About)),
                    nav("Power", "power", String::new(), Act::System(Section::Power)),
                ],
            },
        ],
        // Every choice of the reference's review panel, in the order of the handoff's table.
        Page::Appearance => vec![Part::Rows {
            label: None,
            rows: vec![
                nav("Look", "sliders", look_name(s), Act::Open(Page::Look)),
                nav("Colours", "contrast", preset_name(s), Act::Open(Page::Colours)),
                nav("Icons", "grid", s.get("iconTheme").into(), Act::Open(Page::Icons)),
                nav("Home", "home", s.get("home").into(), Act::Open(Page::Home)),
                nav("Agent", "mic", s.get("agentForm").into(), Act::Open(Page::AgentLook)),
                nav("Parts", "keys", s.get("switchStyle").into(), Act::Open(Page::Parts)),
            ],
        }],
        Page::Look => {
            let mut names: Vec<String> = Settings::looks().map(String::from).collect();
            if s.look == "own" {
                names.push("your own".into());
            }
            vec![
                pick("look", "Look", names.into_iter(), &look_name(s)),
                seg("corner", "Corners", None),
                seg("typeScale", "Type", Some("Small: every style one step down, the name of a screen a little less. Large: very large beside very small.")),
                seg("keys", "Large keys", Some("Centre: icon and word in the middle. Split: the word at the left, the icon at the right.")),
                seg("density", "Keys and rows inside applications", Some("Compact: the large keys at the foot of a screen are a third lower. Home stays as it is.")),
                seg("fullIcon", "Picture on a full-width tile", None),
                seg("depth", "Dark", Some("Lifted: the casing one step lighter, stone instead of night.")),
            ]
        }
        Page::Colours => {
            let own = s.presets().into_iter().find(|p| !p.fixed && s.wears(p));
            let mut keep = vec![(Row::new("Keep these colours as a preset").icon("plus"), Act::SavePreset)];
            if let Some(p) = own {
                keep.push((Row::new(format!("Remove “{}”", p.name)).icon("trash"), Act::DropPreset(p.name)));
            }
            // (the first five parts stand as on the reference's own page "Colours")
            vec![
                Part::Presets { label: "Presets" },
                Part::Ramp { key: "ground", label: "Ground" },
                Part::Ramp { key: "box", label: "Boxes" },
                Part::Note("The ground is what every screen stands on. The boxes are what is set into it: tiles, keys, rows, fields, the keyboard. Each is a step of the theme’s grey, from the lightest to the darkest; the first field is the theme’s own. Print and pictures take the tone that reads on it."),
                Part::Rows { label: None, rows: keep },
                seg("tones", "First tile on Home", Some("Lead: the first tile is black.")),
                Part::Themes { label: "Theme" },
                seg("appearance", "Appearance", None),
            ]
        }
        Page::Icons => vec![
            seg("iconTheme", "Icon theme", None),
            seg("pixelGrid", "Pixel grid", Some("Fine: a grid twice as large, lines of one pixel. Coarse: the grid of the dots.")),
            pick("notesIcon", "The picture of Notes", options("notesIcon").iter().map(|o| o.to_string()), s.get("notesIcon")),
            seg("dots", "Shape of a dot", Some("Every dot of every icon. A dot always keeps a gap to its neighbours.")),
            // "Where dots sit" (grid or free) is left out: free placement is not built on the handset.
            pick("join", "Dots that melt into lines", options("join").iter().map(|o| o.to_string()), s.get("join")),
            Part::Note("Dots side by side may become one line, as thick and as round as a dot. Chosen: each icon as suits it. Slots: along rows. Slats: down columns. Strokes: only long runs. Lines: every run."),
            seg("icons", "Small icons", Some("In dots like the application icons, or drawn as lines.")),
            seg("motion", "Home icons move", Some("Always: an icon plays, comes to rest, and plays again after three seconds.")),
        ],
        Page::Home => vec![
            seg("searchBar", "The search field", Some("Pull: Home is tiles alone; pull it down and the field comes. Always: the field stands above the tiles.")),
            seg("searchMove", "How Home makes room for search", None),
            seg("home", "Layout", Some("Bento: tiles of the size you give each one (hold a tile on Home). Index: every application a row.")),
            // "Status bar" (on or off) is left out: the band is drawn by Display, not by applications.
        ],
        Page::AgentLook => vec![
            seg("agentLook", "Its voice is drawn as", Some("The agent is orange. Your own voice is ink.")),
            // (round 17: six forms, as a list, in the reference's order)
            pick("agentForm", "At the top it is", ["motes", "edge", "voices", "line", "orb", "ring", "grain"].iter().map(|o| o.to_string()), s.get("agentForm")),
            Part::Note("Motes: dust that lies along the edge in the two top corners, the agent at the left in orange, you at the right; a voice lifts it. Edge: the same two sides as rows of dots along the edge. Voices: two voices, left and right. Or one line, or one figure of fine points that a voice runs over: a sphere, a ring of dust, a ball in halftone."),
            seg("agentShade", "The tone of its screen", None),
        ],
        Page::Parts => vec![
            seg("switchStyle", "Switch", None),
            Part::Rows { label: None, rows: vec![(Row::new("Shown here").trail(Trail::Switch(1.0)), Act::None)] },
            // "Typeface" is left out: the handset carries one face.
            seg("recKeys", "Recorder keys", None),
        ],
        Page::Agent => vec![
            Part::Rows { label: None, rows: vec![(Row::new("Agent").caption("Answers when the power key is pressed twice"), Act::None)] },
            Part::Rows {
                label: Some("Summon"),
                rows: vec![info("Power key", "press twice"), info("Send it away", "press twice again"), (Row::new("Try it now"), Act::TryAgent)],
            },
            Part::Rows { label: None, rows: vec![(Row::new("Open Agent").trail(Trail::Chevron), Act::OpenAgent)] },
        ],
        Page::Display => vec![Part::Slider { key: "brightness", glyph: "sun" }],
        Page::Sound => vec![Part::Slider { key: "volume", glyph: "volume" }],
        Page::Battery => {
            let charge = if st.battery >= 0 { format!("{}%", st.battery) } else { "Unavailable".into() };
            let source = if st.charge.is_empty() || st.charge == "none" { "Battery".to_string() } else { st.charge.clone() };
            vec![Part::Rows { label: None, rows: vec![info("Charge", &charge), info("Power source", &source)] }]
        }
    }
}

/// Every name a search can find, with the page it is on (`found()` in the reference).
fn names(st: &Status) -> Vec<(String, Page)> {
    let mut out = Vec::new();
    for at in PAGES {
        out.push((title(at).to_string(), at));
        for part in page(at, st) {
            match part {
                Part::Rows { label, rows } => {
                    out.extend(label.map(|l| (l.to_string(), at)));
                    out.extend(rows.into_iter().map(|(r, _)| (r.label, at)));
                }
                Part::Seg { label, options, .. } => {
                    out.push((label.to_string(), at));
                    out.extend(options.iter().map(|o| (o.to_string(), at)));
                }
                Part::Ramp { label, .. } | Part::Presets { label } | Part::Themes { label } => out.push((label.to_string(), at)),
                Part::Slider { key, .. } => out.push((capital(key), at)),
                Part::Note(_) | Part::Offer => {}
            }
        }
    }
    out.dedup();
    out
}

const GAP: f32 = layout::STACK_LG;
const LABEL_GAP: f32 = space::S8;
const RAMP_COLS: usize = 7;
const CHIP_COLS: usize = 3;

fn ramp_cell() -> f32 {
    (FULL - (RAMP_COLS as f32 - 1.0) * layout::SEAM) / RAMP_COLS as f32
}

fn chip_size() -> (f32, f32) {
    let w = (FULL - 2.0 * layout::PAD - (CHIP_COLS as f32 - 1.0) * layout::SEAM) / CHIP_COLS as f32;
    (w, w * 3.0 / 4.0)
}

pub struct Menu {
    /// The touch being handled was sampled at this time (`Event::t_us`): for the list's speed.
    pub stamp: u64,
    fonts: Typography,
    keys: Keyboard,
    pub search: String,
    pub typing: bool,
    /// The open pages, the first page at the bottom, each with how far it is scrolled.
    stack: Vec<(Page, f32)>,
    down: Option<Down>,
    /// A page was opened (true) or left (false): the next draw slides.
    slide: Option<bool>,
    /// Thumbs and knobs on their way, by the key of their setting.
    moving: RefCell<HashMap<&'static str, Motion>>,
    pressed: Option<(usize, usize)>,
    /// The finger that is down came down on the keyboard.
    on_keys: bool,
    /// The page's list: it follows the finger, is thrown, gives past its ends and springs
    /// back (fp::scroll, as every list on the phone).
    list: fp::scroll::Scroller,
    /// The film of the bar that hands an empty search to the agent (drawing is `&self`).
    offer: RefCell<parts::OfferClock>,
    /// The key at the foot, "Add a setting", is held.
    adding_pressed: bool,
}

struct Down {
    x: f32,
    y: f32,
    scroll: f32,
    dragged: bool,
    slider: bool,
    /// The list was moving: this touch caught it, and presses nothing.
    caught: bool,
    /// It came down on the key at the foot.
    foot: bool,
}

impl Menu {
    pub fn new() -> Self {
        Self {
            stamp: 0,
            fonts: Typography::load(),
            keys: Keyboard::with_action("search"),
            search: String::new(),
            typing: false,
            stack: vec![(Page::Root, 0.0)],
            down: None,
            slide: None,
            moving: RefCell::new(HashMap::new()),
            pressed: None,
            on_keys: false,
            list: fp::scroll::Scroller::new(1.0, 0.0),
            offer: RefCell::new(parts::OfferClock::default()),
            adding_pressed: false,
        }
    }

    /// A search on the first page that found nothing: the list offers the agent, and a key at
    /// the foot says it too (Settings has no key of its own there).
    fn adding(&self, st: &Status) -> bool {
        self.page() == Page::Root && matches!(self.parts(st).as_slice(), [Part::Offer])
    }

    /// The key at the foot, "Add a setting": the rule of every key at the foot, a module high
    /// at rest, a control high and 8 above the keyboard while it is up. Its top and height.
    fn add_key(&self) -> (f32, f32) {
        let up = if self.typing { 1.0 } else { 0.0 };
        let h = violet::keyboard::key_height(fp::look().key, up);
        (H - violet::keyboard::HEIGHT * up - violet::keyboard::foot(up) - h, h)
    }

    /// The window the page's list scrolls in, and how far it scrolls at most.
    fn range(&self, st: &Status) -> (f32, f32) {
        let (top, bottom) = self.window(st);
        let list = self.parts(st);
        let (_, height) = self.place(&list);
        (bottom - top, (height - (bottom - top)).max(0.0))
    }

    pub fn reset(&mut self) {
        self.search.clear();
        self.typing = false;
        self.pressed = None;
        self.down = None;
        self.adding_pressed = false;
    }

    /// Open a page by its name, for the tools that draw the reference's scenes.
    pub fn open(&mut self, name: &str) {
        if let Some(at) = PAGES.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(name)) {
            self.stack.push((at, 0.0));
        }
    }

    pub fn animating(&self) -> bool {
        self.moving.borrow().values().any(Motion::moving) || self.list.moving() || self.offer.borrow().playing()
    }

    /// The keyboard's own time: delete repeats while held, the letter above the finger goes.
    /// True when the screen needs drawing; `wait` says how long it may sleep at most.
    pub fn tick(&mut self) -> bool {
        let thrown = self.list.moving();
        if thrown {
            self.list.step(Instant::now());
            let at = self.list.offset();
            if let Some(page) = self.stack.last_mut() {
                page.1 = at;
            }
        }
        if !self.typing {
            return thrown;
        }
        let (keys, redraw) = self.keys.tick();
        let typed = !keys.is_empty();
        for key in keys {
            self.key(key);
        }
        typed || redraw
    }

    pub fn wait(&self) -> Option<std::time::Duration> {
        self.keys.next_tick().filter(|_| self.typing).map(|at| at.saturating_duration_since(Instant::now()))
    }

    /// True once after a page was opened, false once after one was left.
    pub fn take_slide(&mut self) -> Option<bool> {
        self.slide.take()
    }

    fn page(&self) -> Page {
        self.stack.last().map_or(Page::Root, |(p, _)| *p)
    }

    fn scroll(&self) -> f32 {
        self.stack.last().map_or(0.0, |(_, s)| *s)
    }

    /// Where the window of rows begins and ends.
    fn window(&self, st: &Status) -> (f32, f32) {
        let (top, foot) = self.bare_window();
        if self.adding(st) {
            return (top, self.add_key().0 - layout::SEAM);
        }
        (top, foot)
    }

    fn bare_window(&self) -> (f32, f32) {
        let root = self.page() == Page::Root;
        let head = parts::title_top(!root) + fp::t().readout_md.line + layout::STACK_MD;
        let top = if root { head + size::CONTROL_MD + layout::STACK_MD } else { head };
        let foot = if self.typing { violet::keyboard::TOP as f32 / fp::SCALE } else { H - fp::tokens::device::HANDSET.safe_bottom };
        (top, foot)
    }

    fn parts(&self, st: &Status) -> Vec<Part> {
        let query = self.search.trim().to_lowercase();
        if self.page() == Page::Root && !query.is_empty() {
            let rows: Vec<(Row, Act)> = names(st)
                .into_iter()
                .filter(|(name, _)| name.to_lowercase().contains(&query))
                .take(12)
                .map(|(name, at)| {
                    let value = if name == title(at) { String::new() } else { title(at).to_string() };
                    (Row::new(name).value(value).trail(Trail::Chevron), Act::Open(at))
                })
                .collect();
            return if rows.is_empty() { vec![Part::Offer] } else { vec![Part::Rows { label: None, rows }] };
        }
        page(self.page(), st)
    }

    fn height(&self, part: &Part) -> f32 {
        let f = &self.fonts;
        let labelled = |inner: f32| parts::caption_style().line + LABEL_GAP + inner;
        match part {
            Part::Rows { label, rows } => {
                let rows: Vec<Row> = rows.iter().map(|(r, _)| r.clone()).collect();
                label.map_or(0.0, |_| fp::t().caption.line + LABEL_GAP) + parts::list_height(f, &rows, FULL)
            }
            Part::Seg { caption, .. } => labelled(size::CONTROL_MD) + caption.map_or(0.0, |c| LABEL_GAP + parts::note_height(f, c, FULL)),
            Part::Ramp { .. } => labelled(2.0 * ramp_cell() + layout::SEAM),
            Part::Presets { .. } => {
                let count = fp::look().settings.presets().len();
                let rows = count.div_ceil(CHIP_COLS) as f32;
                labelled(rows * (chip_size().1 + space::S8 + fp::t().caption.line) + (rows - 1.0) * space::S16)
            }
            Part::Themes { .. } => labelled(THEMES.len() as f32 * fp::look().row),
            Part::Slider { .. } => size::CONTROL_LG,
            Part::Note(text) => parts::note_height(f, text, FULL),
            Part::Offer => parts::offer_height(),
        }
    }

    /// The top of every part, in the page's own coordinates, and the page's whole height.
    fn place(&self, list: &[Part]) -> (Vec<f32>, f32) {
        let mut tops = Vec::with_capacity(list.len());
        let mut y = 0.0;
        for (i, part) in list.iter().enumerate() {
            if i > 0 {
                y += GAP;
            }
            tops.push(y);
            y += self.height(part);
        }
        (tops, y + space::S32)
    }

    fn seg_at(&self, key: &'static str, chosen: usize) -> f32 {
        let mut moving = self.moving.borrow_mut();
        let m = moving.entry(key).or_insert_with(|| Motion::at(chosen as f32));
        m.aim(chosen as f32);
        m.advance(Instant::now(), &spring::SNAP, 0.002);
        m.value
    }

    pub fn draw(&self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        let f = &self.fonts;
        let look = fp::look();
        let s = &look.settings;
        parts::ground(cv);
        let root = self.page() == Page::Root;
        if !root {
            parts::back(cv, false);
        }
        let foot = parts::title(cv, f, title(self.page()), !root);
        if root {
            parts::search(cv, f, layout::MARGIN, foot + layout::STACK_MD, FULL, "Search settings", &self.search, self.typing);
        }
        let (top, bottom) = self.window(st);
        let x = layout::MARGIN;
        let list = self.parts(st);
        let (tops, _) = self.place(&list);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(x, top, FULL, bottom - top)));
        for (n, (part, at)) in list.iter().zip(&tops).enumerate() {
            let y = top + at - self.scroll();
            if y > bottom || y + self.height(part) < top {
                continue;
            }
            match part {
                Part::Rows { label, rows } => {
                    let mut y = y;
                    if let Some(label) = label {
                        f.label(cv, fp::t().caption, label, x + layout::PAD, y, fp::g().ink_2);
                        y += fp::t().caption.line + LABEL_GAP;
                    }
                    let rows: Vec<Row> = rows.iter().map(|(r, _)| r.clone()).collect();
                    parts::list(cv, f, x, y, FULL, &rows, self.pressed.filter(|(p, _)| *p == n).map(|(_, r)| r));
                }
                Part::Seg { key, label, options, caption } => {
                    let chosen = options.iter().position(|o| *o == s.get(key)).unwrap_or(0);
                    let mut y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    parts::segmented(cv, f, x, y, FULL, options, self.seg_at(key, chosen), chosen, false);
                    y += size::CONTROL_MD + LABEL_GAP;
                    if let Some(caption) = caption {
                        parts::note(cv, f, caption, x, y, FULL);
                    }
                }
                Part::Ramp { key, label } => {
                    let y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    let chosen = if *key == "ground" { s.ground } else { s.boxes };
                    let cell = ramp_cell();
                    for i in 0..=RAMP.len() {
                        let (cx, cy) = (x + (i % RAMP_COLS) as f32 * (cell + layout::SEAM), y + (i / RAMP_COLS) as f32 * (cell + layout::SEAM));
                        // the first field is the theme's own; then one field a step
                        let (fill, ink) = match i {
                            0 => (look.ground.key, look.ground.ink_2),
                            i => (look.theme.stone[i - 1], look.theme.stone[if i > 7 { 0 } else { 11 }]),
                        };
                        let field = fp::bounds(cx, cy, cell, cell);
                        fp::inner(cv, field, fill);
                        outline(cv, field, look.corner.inner, look.ground.line);
                        if i == 0 {
                            f.label_mid(cv, fp::t().fine, "auto", cx, cx + cell, cy + (cell - fp::t().fine.line) / 2.0, ink);
                        }
                        if chosen == i.checked_sub(1) {
                            parts::lamp(cv, cx + cell / 2.0, cy + cell - space::S4 - space::S2, space::S4, ink);
                        }
                    }
                }
                Part::Presets { label } => {
                    let y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    let (w, h) = chip_size();
                    let presets = s.presets();
                    let worn = presets.iter().position(|p| s.wears(p));
                    for (i, p) in presets.iter().enumerate() {
                        let (cx, cy) = (
                            x + layout::PAD + (i % CHIP_COLS) as f32 * (w + layout::SEAM),
                            y + (i / CHIP_COLS) as f32 * (h + space::S8 + fp::t().caption.line + space::S16),
                        );
                        // a preset as a small picture of itself: its ground, and a box on it
                        let theme = p.theme.map_or(look.theme, |t| &THEMES[t]);
                        let dark = p.ground.map_or(look.dark && s.ground.is_none() || s.dark_appearance(), |g| look::is_dark(theme, g));
                        let roles = if dark { &theme.dark } else { &theme.light };
                        let chip = fp::bounds(cx, cy, w, h);
                        fp::tile(cv, chip, p.ground.map_or(roles.chassis, |g| theme.stone[g]));
                        outline(cv, chip, look.corner.plate, roles.line);
                        let (bw, bh) = (w * 0.54, h * 0.46);
                        fp::inner(cv, fp::bounds(cx + (w - bw) / 2.0, cy + (h - bh) / 2.0, bw, bh), p.boxes.map_or(roles.key, |b| theme.stone[b]));
                        let on = worn == Some(i);
                        let ink = if on { look.ground.ink_1 } else { look.ground.ink_2 };
                        let mut tx = cx + space::S4;
                        let ty = cy + h + space::S8;
                        if on {
                            parts::lamp(cv, tx + space::S2, ty + fp::t().caption.line / 2.0, space::S4, ink);
                            tx += space::S4 + space::S4;
                        }
                        f.label(cv, parts::caption_style(), &f.fit(parts::caption_style(), &p.name, w - (tx - cx)), tx, ty, ink);
                    }
                }
                Part::Themes { label } => {
                    let y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    let rows: Vec<Row> = THEMES.iter().map(|t| Row::new(capital(t.name)).trail(Trail::Check(false))).collect();
                    let tops = parts::list(cv, f, x, y, FULL, &rows, self.pressed.filter(|(p, _)| *p == n).map(|(_, r)| r));
                    for (i, theme) in THEMES.iter().enumerate() {
                        let roles = if look.dark { &theme.dark } else { &theme.light };
                        let row = look.row;
                        let right = x + FULL - layout::PAD_LG;
                        if i == s.theme {
                            fp::icon(cv, "check", right - size::ICON_SM, tops[i] + (row - size::ICON_SM) / 2.0, size::ICON_SM, look.boxes.ink_3);
                        }
                        let swatches = [roles.chassis, roles.strong, roles.accent, roles.active, roles.fault];
                        let left = right - size::ICON_SM - space::S12 - (swatches.len() as f32 * space::S12 + (swatches.len() - 1) as f32 * space::S2);
                        for (k, tone) in swatches.into_iter().enumerate() {
                            fp::inner(cv, fp::bounds(left + k as f32 * (space::S12 + space::S2), tops[i] + (row - space::S12) / 2.0, space::S12, space::S12), tone);
                        }
                    }
                }
                Part::Slider { key, glyph } => {
                    let share = slider_share(key, st);
                    let value = ((share * 100.0).round() as u32).to_string();
                    parts::slider(cv, f, x, y, FULL, share, &value, "%", glyph);
                }
                Part::Note(text) => {
                    parts::note(cv, f, text, x, y, FULL);
                }
                Part::Offer => {
                    let mut clock = self.offer.borrow_mut();
                    clock.track(Some(self.search.trim()));
                    parts::offer(cv, f, x, y, FULL, "Add", self.search.trim(), clock.frame(), false, self.pressed == Some((n, 0)));
                }
            }
        }
        if !list.iter().any(|p| matches!(p, Part::Offer)) {
            self.offer.borrow_mut().track(None);
        }
        cv.set_clip(clip);
        parts::round_window(cv, x, top, FULL, bottom - top);
        if self.adding(st) {
            // the key at the foot says it too, over the keyboard while it is up
            let (ky, kh) = self.add_key();
            parts::large_key(cv, f, (layout::MARGIN, ky, FULL, kh), "Add a setting", "plus", Tone::Accent, self.adding_pressed);
        }
        if self.typing {
            self.keys.draw(cv, old)
        } else {
            fp::home_indicator(cv)
        }
    }

    pub fn key(&mut self, key: Key) {
        if key == Key::Go {
            self.typing = false
        } else {
            self.keys.press(key, &mut self.search, 128);
        }
        if let Some(top) = self.stack.last_mut() {
            top.1 = 0.0;
        }
    }

    /// What is under a point of the window: the part, a row or field of it, and what it does.
    fn hit(&self, st: &Status, x: f32, y: f32) -> Option<(usize, usize, Act)> {
        let (top, bottom) = self.window(st);
        if y < top || y >= bottom || !(layout::MARGIN..layout::MARGIN + FULL).contains(&x) {
            return None;
        }
        let s = &fp::look().settings;
        let f = &self.fonts;
        let list = self.parts(st);
        let (tops, _) = self.place(&list);
        let cy = y - top + self.scroll();
        for (n, (part, at)) in list.iter().zip(&tops).enumerate() {
            if cy < *at || cy >= at + self.height(part) {
                continue;
            }
            let inner = cy - at;
            let under_label = inner - parts::caption_style().line - LABEL_GAP;
            return match part {
                Part::Rows { label, rows } => {
                    let mut edge = label.map_or(0.0, |_| fp::t().caption.line + LABEL_GAP);
                    for (i, (row, act)) in rows.iter().enumerate() {
                        let h = row.height(f, FULL);
                        if inner >= edge && inner < edge + h {
                            return (*act != Act::None).then(|| (n, i, act.clone()));
                        }
                        edge += h;
                    }
                    None
                }
                Part::Seg { key, options, .. } => (0.0..size::CONTROL_MD).contains(&under_label).then(|| {
                    let i = parts::segment_at(x, layout::MARGIN, FULL, options.len());
                    (n, i, Act::Set(key, options[i].to_string()))
                }),
                Part::Ramp { key, .. } => {
                    let pitch = ramp_cell() + layout::SEAM;
                    let (col, row) = (((x - layout::MARGIN) / pitch) as usize, (under_label / pitch).max(0.0) as usize);
                    let i = row * RAMP_COLS + col.min(RAMP_COLS - 1);
                    (under_label >= 0.0 && i <= RAMP.len()).then(|| (n, i, Act::Set(key, if i == 0 { "theme".into() } else { RAMP[i - 1].into() })))
                }
                Part::Presets { .. } => {
                    let (w, h) = chip_size();
                    let col = ((x - layout::MARGIN - layout::PAD) / (w + layout::SEAM)).max(0.0) as usize;
                    let row = (under_label / (h + space::S8 + fp::t().caption.line + space::S16)).max(0.0) as usize;
                    let i = row * CHIP_COLS + col.min(CHIP_COLS - 1);
                    (under_label >= 0.0 && i < s.presets().len()).then_some((n, i, Act::UsePreset(i)))
                }
                Part::Themes { .. } => {
                    let i = (under_label / fp::look().row).max(0.0) as usize;
                    (under_label >= 0.0 && i < THEMES.len()).then(|| (n, i, Act::Set("theme", THEMES[i].name.into())))
                }
                Part::Offer => Some((n, 0, Act::Ask)),
                Part::Slider { .. } | Part::Note(_) => None,
            };
        }
        None
    }

    fn slider_under(&self, st: &Status, y: f32) -> Option<&'static str> {
        let (top, _) = self.window(st);
        let list = self.parts(st);
        let (tops, _) = self.place(&list);
        let cy = y - top + self.scroll();
        list.iter().zip(&tops).find_map(|(part, at)| match part {
            Part::Slider { key, .. } if cy >= *at && cy < at + size::CONTROL_LG => Some(*key),
            _ => None,
        })
    }

    /// Leave the page in view. False on the first page: there is nothing to go back to.
    pub fn back(&mut self) -> bool {
        if self.stack.len() > 1 {
            self.stack.pop();
            self.list.set(self.scroll());
            self.slide = Some(false);
            return true;
        }
        false
    }

    pub fn touch(&mut self, st: &Status, kind: u16, x: i32, y: i32) -> Option<Action> {
        use violet::device::*;
        // a touch that begins on the keyboard is the keyboard's until it lifts
        if self.typing && (self.on_keys || (kind == TOUCH_DOWN && y >= violet::keyboard::TOP)) {
            self.on_keys = kind != TOUCH_UP;
            for key in self.keys.touch(kind, x, y, &self.search.clone()) {
                self.key(key);
            }
            return None;
        }
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        let (top, bottom) = self.window(st);
        if kind == TOUCH_DOWN && self.adding(st) {
            // the key at the foot, "Add a setting": a key, never the list's
            let (ky, kh) = self.add_key();
            if (layout::MARGIN..layout::MARGIN + FULL).contains(&x) && y >= ky && y < ky + kh {
                self.adding_pressed = true;
                self.down = Some(Down { x, y, scroll: self.scroll(), dragged: false, slider: false, caught: false, foot: true });
                return None;
            }
        }
        if kind == TOUCH_DOWN {
            let slider = y >= top && self.slider_under(st, y).is_some();
            let (view, most) = self.range(st);
            self.list.resize(view, most);
            if !self.list.moving() {
                self.list.set(self.scroll());
            }
            let caught = !slider && y >= top && self.list.down(y, fp::scroll::stamp(self.stamp, Instant::now()), Instant::now());
            self.down = Some(Down { x, y, scroll: self.scroll(), dragged: false, slider, caught, foot: false });
            if caught {
                self.pressed = None;
                return None;
            }
            self.pressed = self.hit(st, x, y).filter(|(_, _, act)| !matches!(act, Act::Set(..) | Act::UsePreset(_))).map(|(n, i, _)| (n, i));
            return if slider { self.slide_to(st, x, y) } else { None };
        }
        let Some(down) = self.down.as_mut() else { return None };
        if down.foot {
            let away = (x - down.x).hypot(y - down.y) > fp::tokens::press::CANCEL_DISTANCE;
            if kind == TOUCH_MOVE {
                self.adding_pressed &= !away;
                return None;
            }
            if kind == TOUCH_UP {
                self.down = None;
                let (ky, kh) = self.add_key();
                let inside = (layout::MARGIN..layout::MARGIN + FULL).contains(&x) && y >= ky && y < ky + kh;
                if std::mem::take(&mut self.adding_pressed) && inside {
                    self.typing = false;
                    let _ = fp::ask_agent(&format!("Add a setting: {}", self.search.trim()));
                }
            }
            return None;
        }
        if down.slider {
            let sy = down.y;
            if kind == TOUCH_UP {
                self.down = None;
            }
            return self.slide_to(st, x, sy);
        }
        if kind == TOUCH_MOVE {
            // the system's slop (10) before the list takes the finger: half of it cancelled a
            // tap after about a millimetre of a thumb's natural roll
            if !down.dragged && (y - down.y).abs() > fp::tokens::gesture::SLOP {
                down.dragged = true;
            }
            if down.dragged {
                self.pressed = None;
            }
            let (dragged, began) = (down.dragged, down.y);
            let _ = bottom;
            if dragged && began >= top {
                self.list.moved(y, fp::scroll::stamp(self.stamp, Instant::now()));
                let at = self.list.offset();
                if let Some(page) = self.stack.last_mut() {
                    page.1 = at;
                }
            }
            return None;
        }
        if kind != TOUCH_UP {
            return None;
        }
        let down = self.down.take()?;
        self.pressed = None;
        if down.dragged && down.y >= top {
            // let go: the list goes on, or springs back from past an end
            self.list.up(fp::scroll::stamp(self.stamp, Instant::now()), Instant::now());
            return None;
        }
        if down.caught || down.dragged || (x - down.x).abs() > fp::tokens::gesture::SLOP {
            return None;
        }
        if self.page() != Page::Root && parts::back_hit(x, y) {
            self.back();
            return None;
        }
        if self.page() == Page::Root && y >= top - layout::STACK_MD - size::CONTROL_MD && y < top - layout::STACK_MD {
            if !self.search.is_empty() && parts::search_clear_hit(x, layout::MARGIN, FULL) {
                self.search.clear();
            }
            self.typing = true;
            self.keys = Keyboard::with_action("search");
            return None;
        }
        let (_, _, act) = self.hit(st, x, y)?;
        self.typing = false;
        match act {
            Act::None => None,
            Act::Ask => {
                let _ = fp::ask_agent(&format!("Add a setting: {}", self.search.trim()));
                None
            }
            Act::Open(page) => {
                self.search.clear();
                self.stack.push((page, 0.0));
                self.list.set(0.0);
                self.slide = Some(true);
                None
            }
            Act::System(section) => Some(Action::System(section)),
            Act::Set(key, value) => {
                if !(key == "look" && value == "your own") {
                    look::set(key, &value);
                }
                None
            }
            Act::UsePreset(i) => {
                if let Some(preset) = fp::look().settings.presets().get(i) {
                    look::use_preset(preset);
                }
                None
            }
            Act::SavePreset => {
                look::save_preset();
                None
            }
            Act::DropPreset(name) => {
                look::drop_preset(&name);
                None
            }
            Act::OpenAgent => Some(Action::OpenAgent),
            Act::TryAgent => {
                if violet::sys("get agent.ui").starts_with("1|") {
                    let seq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
                    let _ = violet::sys(&format!("set agent.cmd settings{seq}:talk"));
                    None
                } else {
                    Some(Action::OpenAgent)
                }
            }
        }
    }

    /// A finger on a bar: the bar follows it.
    fn slide_to(&mut self, st: &Status, x: f32, y: f32) -> Option<Action> {
        let share = ((x - layout::MARGIN) / FULL).clamp(0.0, 1.0);
        match self.slider_under(st, y)? {
            "brightness" => Some(Action::Brightness((share * 100.0).round() as u8)),
            "volume" => {
                let _ = violet::sys(&format!("volume {}", (share * 15.0).round() as u32));
                Some(Action::Sound)
            }
            _ => None,
        }
    }
}

fn slider_share(key: &str, st: &Status) -> f32 {
    match key {
        "brightness" => st.brightness as f32 / 100.0,
        _ => st.volume.clamp(0, 15) as f32 / 15.0,
    }
}

/// The hairline the reference lays inside a colour field, so a field in the tone of what it
/// stands on can still be seen (`box-shadow: inset 0 0 0 1px var(--fp-line)`).
fn outline(cv: &mut Canvas, r: violet::Rect, radius: f32, line: u32) {
    let alpha = (line >> 24) as f32 / 255.0;
    let hair = fp::px(size::STROKE_HAIR).max(1);
    let k = fp::px(radius);
    if r.width() <= 2 * k || r.height() <= 2 * k {
        return;
    }
    for (x0, y0, x1, y1) in [(r.x0 + k, r.y0, r.x1 - k, r.y0 + hair), (r.x0 + k, r.y1 - hair, r.x1 - k, r.y1), (r.x0, r.y0 + k, r.x0 + hair, r.y1 - k), (r.x1 - hair, r.y0 + k, r.x1, r.y1 - k)] {
        cv.round_rect_alpha(violet::Rect::new(x0, y0, x1, y1), 0.0, line, alpha);
    }
    // the corners: a quarter ring each
    let rf = k as f32;
    let pi = std::f32::consts::PI;
    for (cx, cy, from, to) in [
        (r.x0 as f32 + rf, r.y0 as f32 + rf, pi / 2.0, pi),
        (r.x1 as f32 - rf, r.y0 as f32 + rf, 0.0, pi / 2.0),
        (r.x0 as f32 + rf, r.y1 as f32 - rf, -pi, -pi / 2.0),
        (r.x1 as f32 - rf, r.y1 as f32 - rf, -pi / 2.0, 0.0),
    ] {
        let under = cv.get(cx as i32, cy as i32);
        cv.arc(cx, cy, rf - hair as f32 / 2.0, hair as f32, from, to, violet::mix(under, line | 0xff00_0000, alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HANDOFF section 0, "Appearance on the handset": every row of the table is a setting
    /// under Appearance, with the reference's own options, except the three the handset
    /// cannot do yet, which are left out rather than shown dead.
    #[test]
    fn appearance_holds_every_choice_of_the_review_panel() {
        look::wear(Settings::default());
        let table: &[(Page, &[&str])] = &[
            (Page::Look, &["look", "corner", "typeScale", "keys", "density", "fullIcon", "depth"]),
            (Page::Colours, &["presets", "ground", "box", "tones", "theme", "appearance"]),
            (Page::Icons, &["iconTheme", "pixelGrid", "notesIcon", "dots", "join", "icons", "motion"]),
            (Page::Home, &["searchBar", "searchMove", "home"]),
            (Page::AgentLook, &["agentLook", "agentForm", "agentShade"]),
            (Page::Parts, &["switchStyle", "recKeys"]),
        ];
        let st = Status::default();
        for (at, keys) in table {
            let found: Vec<&str> = page(*at, &st)
                .iter()
                .filter_map(|part| match part {
                    Part::Seg { key, .. } | Part::Ramp { key, .. } => Some(*key),
                    Part::Presets { .. } => Some("presets"),
                    Part::Themes { .. } => Some("theme"),
                    Part::Rows { rows, .. } => rows.iter().find_map(|(_, act)| match act {
                        Act::Set(key, _) => Some(*key),
                        _ => None,
                    }),
                    _ => None,
                })
                .collect();
            assert_eq!(&found, keys, "{at:?}");
        }
        // and each of the six groups is one row of the page "Appearance"
        let Part::Rows { rows, .. } = &page(Page::Appearance, &st)[0] else { panic!() };
        assert_eq!(rows.len(), table.len());
    }

    /// How long one whole frame takes to draw on the processor (the software path), for
    /// the report on smoothness: `cargo test -p settings --release -- --ignored --nocapture frame_time`.
    #[test]
    #[ignore]
    fn frame_time() {
        look::wear(Settings::default());
        let st = Status::default();
        let fonts = Fonts::faceplate();
        let mut cv = Canvas::new(violet::W, violet::H);
        for (name, page) in [("first page", None), ("Appearance › Colours", Some("colours")), ("Appearance › Look", Some("look"))] {
            let mut menu = Menu::new();
            if let Some(page) = page {
                menu.open(page);
            }
            menu.draw(&mut cv, &st, &fonts);
            let start = Instant::now();
            let frames = 200;
            for _ in 0..frames {
                menu.draw(&mut cv, &st, &fonts);
            }
            println!("Settings, {name}: {:.2} ms a frame (whole screen)", start.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        }
    }

    #[test]
    fn a_search_finds_a_setting_by_its_name_and_says_where_it_is() {
        look::wear(Settings::default());
        let all = names(&Status::default());
        assert!(all.contains(&("Corners".into(), Page::Look)));
        assert!(all.contains(&("Shape of a dot".into(), Page::Icons)));
        assert!(all.contains(&("diamond".into(), Page::Icons)));
    }

    #[test]
    fn a_search_that_finds_nothing_offers_the_agent_and_a_key_at_the_foot() {
        look::wear(Settings::default());
        let mut menu = Menu::new();
        let st = Status::default();
        menu.search = "night shift".into();
        assert!(menu.adding(&st));
        let (top, bottom) = menu.window(&st);
        let (ky, kh) = menu.add_key();
        assert!((bottom - (ky - layout::SEAM)).abs() < 0.01, "the list stops over the key");
        assert!((kh - fp::look().key).abs() < 0.01, "a module high at rest");
        let (_, _, act) = menu.hit(&st, 100.0, top + 10.0).unwrap();
        assert_eq!(act, Act::Ask);
        menu.typing = true;
        let (ky, kh) = menu.add_key();
        let kb = H - violet::keyboard::HEIGHT;
        assert!((kb - (ky + kh) - 8.0).abs() < 0.5, "8 over the keyboard: {}", kb - (ky + kh));
        menu.search = "wi".into();
        assert!(!menu.adding(&st), "something found: no key");
    }

    #[test]
    fn a_touch_on_a_field_of_the_ramp_names_its_step() {
        look::wear(Settings::default());
        let mut menu = Menu::new();
        menu.open("colours");
        let st = Status::default();
        let (top, _) = menu.window(&st);
        // under the presets (two rows of chips) stands the ground's ramp: label (16) + 8, then two rows of seven fields
        let chips = 16.0 + 8.0 + 2.0 * (chip_size().1 + 8.0 + 16.0) + 16.0;
        let y = top + chips + 24.0 + 16.0 + 8.0 + ramp_cell() / 2.0;
        let (_, _, act) = menu.hit(&st, 12.0 + ramp_cell() / 2.0, y).unwrap();
        assert_eq!(act, Act::Set("ground", "theme".into()));
        let (_, _, act) = menu.hit(&st, 12.0 + 4.5 * (ramp_cell() + 4.0), y + ramp_cell() + 4.0).unwrap();
        assert_eq!(act, Act::Set("ground", "850".into()));
    }
}
