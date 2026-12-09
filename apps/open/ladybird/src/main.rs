//! Ladybird for VioletOS: a web browser built on Ladybird's HTML tokenizer
//! and tree builder (LibWeb's Rust HTML parser), running as an open app.
//!
//! Ladybird parses each page into the Rust DOM in dom.rs; style.rs computes
//! styles from the HTML defaults, `<style>` sheets and `style` attributes;
//! layout.rs lays the page out for the 720-pixel-wide screen; this file
//! paints it, scrolls it, follows links and keeps the history. Scripts are
//! not run. Pages load over HTTPS (rustls) or HTTP in a background thread.
//!
//! (9 Dec) In Studio, the phone's design, its chrome is the design's Browser
//! (studio.rs, after faceplate os/apps/browser.js): a start page of its own
//! (the field, four favourites, the pages last opened) and, under a page that
//! fills the screen, one bar at its foot. The classic look keeps its toolbar.
mod ak_runtime;
mod dom;
mod layout;
mod net;
mod studio;
mod style;
mod url;
mod names {
    #![allow(non_upper_case_globals)]
    include!(concat!(env!("OUT_DIR"), "/names.rs"));
}

use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use layout::{Item, Layout};
use url::Url;
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::faceplate::{self as fp, Typography};
use violet::keyboard::{Key, Keyboard, TOP as KEYBOARD_TOP};
use violet::{colors, compositor, mix, rgb, Canvas, Compositor, Fonts, Rect, Screen, H, W};

const TOOLBAR: i32 = 124;
const BACK_BOX: Rect = Rect::new(200, 34, 284, 92);
const ADDRESS_BOX: Rect = Rect::new(298, 34, 694, 92);
const PROGRESS: Rect = Rect::new(0, TOOLBAR - 6, W as i32, TOOLBAR);
const START_PAGE: &str = r#"<!doctype html>
<html><head><title>Ladybird</title>
<style>
body { background: #fbf8ff; color: #241b33; }
h1 { color: #6b2fa0; margin-bottom: 4px; }
.lead { color: #5a5068; }
h2 { font-size: 1.1em; color: #6b2fa0; margin-top: 1.4em; }
li { margin-bottom: 10px; }
a { color: #1a55c4; }
.note { font-size: 0.85em; color: #7a7088; }
</style></head>
<body>
<h1>Ladybird</h1>
<p class=lead>Ladybird's HTML parser, running on VioletOS. Tap the address bar to go anywhere.</p>
<h2>Try</h2>
<ul>
<li><a href="http://info.cern.ch/hypertext/WWW/TheProject.html">The first web page</a> (HTTP)</li>
<li><a href="https://example.com/">example.com</a> (HTTPS)</li>
<li><a href="https://news.ycombinator.com/">Hacker News</a></li>
<li><a href="https://lite.cnn.com/">CNN Lite</a></li>
<li><a href="https://text.npr.org/">NPR Text</a></li>
<li><a href="https://en.m.wikipedia.org/wiki/Ladybird_(web_browser)">Ladybird on Wikipedia</a></li>
<li><a href="https://ladybird.org/">ladybird.org</a></li>
</ul>
<p class=note>Pages are parsed by Ladybird's tokenizer and tree builder from LibWeb, compiled for ARMv7 and linked into this Rust app. Scripts do not run.</p>
</body></html>"#;

#[derive(Clone, Debug, PartialEq)]
enum Location {
    Start,
    Web(Url),
}

impl Location {
    fn text(&self) -> String {
        match self {
            Location::Start => "about:home".into(),
            Location::Web(u) => u.document(),
        }
    }
}

struct Shown {
    location: Location,
    layout: Layout,
}

/// A page fetched and parsed, with its linked style sheets, ready for style and layout.
struct Fetched {
    page: net::Page,
    document: dom::Document,
    sheets: Vec<String>,
    parse_ms: u128,
}

type Loaded = (u64, Location, Result<Fetched, String>);

const MAX_SHEETS: usize = 6;
const MAX_SHEET_BYTES: usize = 512 << 10;
const MAX_SHEET_CACHE: usize = 16;

fn sheet_cache() -> &'static Mutex<Vec<(String, String)>> {
    static CACHE: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

fn cached_sheet_get(cache: &Mutex<Vec<(String, String)>>, url: &str) -> Option<String> {
    let mut entries = cache.lock().unwrap();
    let idx = entries.iter().position(|(k, _)| k == url)?;
    let entry = entries.remove(idx);
    let css = entry.1.clone();
    entries.push(entry);
    Some(css)
}

fn cached_sheet_put(cache: &Mutex<Vec<(String, String)>>, url: String, css: String) {
    let mut entries = cache.lock().unwrap();
    if let Some(idx) = entries.iter().position(|(k, _)| k == &url) {
        entries.remove(idx);
    } else if entries.len() >= MAX_SHEET_CACHE {
        entries.remove(0);
    }
    entries.push((url, css));
}

/// Parse a fetched page with Ladybird's parser and, if asked, fetch the style
/// sheets it links to. Runs on the loader thread.
fn prepare(name: &str, page: net::Page, fetch_sheets: bool) -> Fetched {
    let started = Instant::now();
    let text = net::decode(&page.body, &page.content_type);
    let html = if page.content_type.contains("html") || page.content_type.contains("xml") || text.trim_start().starts_with('<') {
        text
    } else if page.content_type.starts_with("text/") {
        format!("<pre>{}</pre>", escape(&text))
    } else {
        format!("<h1>{}</h1><p>{} bytes of {}.</p>", escape(name), page.body.len(), escape(&page.content_type))
    };
    let document = dom::parse(&html);
    let parse_ms = started.elapsed().as_millis();
    let mut sheets = Vec::new();
    if fetch_sheets {
        let links: Vec<String> = (1..=document.nodes.len())
            .filter(|&n| document.name(n) == "link")
            .filter(|&n| document.attribute(n, "rel").is_some_and(|r| r.split_whitespace().any(|w| w.eq_ignore_ascii_case("stylesheet"))))
            .filter(|&n| document.attribute(n, "media").is_none_or(style::media_applies))
            .filter_map(|n| document.attribute(n, "href").map(str::to_string))
            .take(MAX_SHEETS)
            .collect();
        let mut seen = Vec::new();
        for href in links {
            let Some(url) = page.url.join(&href) else { continue };
            let key = url.document();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            if let Some(css) = cached_sheet_get(sheet_cache(), &key) {
                println!("ladybird: style sheet {} (cached, {} bytes)", key, css.len());
                sheets.push(css);
                continue;
            }
            match net::load(&url) {
                Ok(css) if css.status == 200 && css.body.len() <= MAX_SHEET_BYTES => {
                    println!("ladybird: style sheet {} ({} bytes)", key, css.body.len());
                    let text = String::from_utf8_lossy(&css.body).into_owned();
                    cached_sheet_put(sheet_cache(), key, text.clone());
                    sheets.push(text);
                }
                Ok(css) => println!("ladybird: style sheet {} skipped (status {}, {} bytes)", key, css.status, css.body.len()),
                Err(e) => println!("ladybird: style sheet {} failed: {e}", key),
            }
        }
    }
    Fetched { page, document, sheets, parse_ms }
}

struct Browser {
    fonts: Fonts,
    c: Canvas,
    page: Option<Shown>,
    scroll: i32,
    history: Vec<(Location, i32)>,
    loading: Option<(u64, Location)>,
    generation: u64,
    status: String,
    editing: Option<String>,
    keyboard: Keyboard,
    tx: mpsc::Sender<Loaded>,
    /// Counts pages shown, so the compositor's layer is repainted for a new one.
    serial: u64,
    /// Studio (the design in use): the design's chrome round the page.
    studio: bool,
    type_: Typography,
    /// In Studio: the start page is in front (the page, if there is one, waits behind it).
    start: bool,
    /// The pages opened (studio::HISTORY), for Recent.
    visits: String,
    /// The part of the chrome under a finger.
    pressed: Option<studio::Press>,
}

fn viewport() -> i32 {
    H as i32 - TOOLBAR
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// What the address bar's text means: a URL, a host name, or a search.
fn interpret(text: &str) -> Option<Url> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(u) = Url::parse(t) {
        return Some(u);
    }
    if !t.contains(' ') && (t.contains('.') || t.contains(':') || t.starts_with("localhost")) {
        return Url::parse(&format!("https://{t}"));
    }
    let query: String = t.split_whitespace().collect::<Vec<_>>().join("+");
    Url::parse(&format!("https://lite.duckduckgo.com/lite/?q={query}"))
}

impl Browser {
    fn navigate(&mut self, to: Location, push: bool) {
        if push && let Some(page) = &self.page {
            self.history.push((page.location.clone(), self.scroll));
        }
        self.generation += 1;
        println!("ladybird: navigate {}", to.text());
        match &to {
            Location::Start => {
                let page = net::Page { url: Url::parse("http://start/").unwrap(), status: 200, content_type: "text/html".into(), body: START_PAGE.as_bytes().to_vec() };
                self.show(Location::Start, prepare("about:home", page, false));
            }
            Location::Web(url) => {
                self.start = false;
                self.loading = Some((self.generation, to.clone()));
                self.status = format!("Loading {}…", url.host());
                let (tx, generation, url, location) = (self.tx.clone(), self.generation, url.clone(), to.clone());
                std::thread::spawn(move || {
                    let result = net::load(&url).map(|page| prepare(&url.document(), page, true)).map_err(|e| e.to_string());
                    let _ = tx.send((generation, location, result));
                });
            }
        }
    }

    fn show(&mut self, location: Location, fetched: Fetched) {
        let started = Instant::now();
        let Fetched { page, document, sheets, parse_ms } = fetched;
        let sheet = style::Sheet::from_document(&document, &sheets);
        let styles = style::compute(&document, &sheet);
        let layout = layout::layout(&document, &styles, &self.fonts, W as i32);
        let title = document.title();
        let shown_as = match &location {
            Location::Web(_) => page.url.document(),
            Location::Start => location.text(),
        };
        println!(
            "ladybird: loaded {} status={} elements={} rules={} links={} height={} title={:?} parse={}ms layout={}ms",
            shown_as,
            page.status,
            document.elements(),
            sheet.rule_count(),
            layout.links.len(),
            layout.height,
            title,
            parse_ms,
            started.elapsed().as_millis()
        );
        let location = match location {
            Location::Web(_) => Location::Web(page.url.clone()),
            start => start,
        };
        // a page that came (not an error, not the classic start page) joins the history for Recent
        if let (Location::Web(u), 200..=399) = (&location, page.status) {
            self.visits = studio::remember(&self.visits, &u.document(), &title);
            let _ = std::fs::write(studio::HISTORY, &self.visits);
        }
        self.scroll = match &page.url.fragment {
            Some(f) => layout.anchors.get(f).copied().unwrap_or(0),
            None => 0,
        };
        self.page = Some(Shown { location, layout });
        self.serial += 1;
        self.status.clear();
        self.clamp_scroll();
    }

    fn loaded(&mut self, (generation, location, result): Loaded) {
        if self.loading.as_ref().is_none_or(|(g, _)| *g != generation) {
            return;
        }
        self.loading = None;
        match result {
            Ok(fetched) => self.show(location, fetched),
            Err(e) => {
                println!("ladybird: failed {} {e}", location.text());
                let html = format!(
                    "<title>Could not load</title><h1>Could not load this page</h1><p>{}</p><p style=\"color:#777\">{}</p>",
                    escape(&location.text()),
                    escape(&e)
                );
                let url = match &location {
                    Location::Web(u) => u.clone(),
                    Location::Start => Url::parse("http://start/").unwrap(),
                };
                let name = location.text();
                self.show(location, prepare(&name, net::Page { url, status: 0, content_type: "text/html".into(), body: html.into_bytes() }, false));
            }
        }
    }

    fn back(&mut self) {
        if self.studio && self.history.is_empty() {
            self.start = true;
            return;
        }
        if let Some((location, scroll)) = self.history.pop() {
            if let Location::Web(u) = &location {
                println!("ladybird: back to {}", u.document());
            }
            let same = self.page.as_ref().is_some_and(|p| match (&p.location, &location) {
                (Location::Web(a), Location::Web(b)) => a.document() == b.document(),
                (a, b) => a == b,
            });
            if same {
                self.scroll = scroll;
                self.clamp_scroll();
                return;
            }
            self.navigate(location, false);
            if self.loading.is_none() {
                self.scroll = scroll;
                self.clamp_scroll();
            }
        }
    }

    fn clamp_scroll(&mut self) {
        self.scroll = self.scroll.clamp(0, self.max_scroll());
    }

    /// Where the page is seen on the screen: under the toolbar (over the keyboard while typing),
    /// or in Studio the whole screen over the bar.
    fn page_rect(&self) -> Rect {
        if self.studio {
            studio::page_rect()
        } else {
            Rect::new(0, TOOLBAR, W as i32, if self.editing.is_some() { KEYBOARD_TOP } else { H as i32 })
        }
    }

    /// The compositor's view: the page's rect, or nothing while Studio's start page is in front.
    fn view_rect(&self) -> Rect {
        if self.studio && self.start { Rect::new(0, 0, 0, 0) } else { self.page_rect() }
    }

    /// Rows over the page's first in what scrolls (Studio: the status bar's).
    fn inset(&self) -> i32 {
        if self.studio { studio::INSET } else { 0 }
    }

    fn follow(&mut self, href: &str) {
        let base = match self.page.as_ref().map(|p| &p.location) {
            Some(Location::Web(u)) => u.clone(),
            _ => Url::parse("http://start/").unwrap(),
        };
        let Some(target) = base.join(href) else {
            self.status = "Only http and https links open here".into();
            return;
        };
        println!("ladybird: link {href} -> {}", target.document());
        if target.document() == base.document() && target.fragment.is_some() {
            let y = self.page.as_ref().and_then(|p| p.layout.anchors.get(target.fragment.as_ref().unwrap()).copied());
            if let Some(y) = y {
                self.history.push((self.page.as_ref().unwrap().location.clone(), self.scroll));
                self.scroll = y;
                self.clamp_scroll();
                return;
            }
        }
        self.navigate(Location::Web(target), true);
    }

    // Drawing.

    /// The page's items between content rows top and bottom, shifted by dy.
    fn paint_items(c: &mut Canvas, fonts: &Fonts, l: &Layout, dy: i32, top: i32, bottom: i32) {
        for item in &l.items {
            match item {
                Item::Fill { r, color } => {
                    if r.y1 >= top && r.y0 <= bottom {
                        c.fill(r.offset(0, dy), *color);
                    }
                }
                Item::Text { x, baseline, text, size, bold, color } => {
                    if *baseline >= top && *baseline <= bottom {
                        let face = if *bold { fonts.bold(*size) } else { fonts.regular(*size) };
                        face.draw(c, text, *x, baseline + dy, *color);
                    }
                }
                Item::Dot { cx, cy, radius, color } => {
                    if *cy >= top && *cy <= bottom {
                        c.circle(*cx as f32, (cy + dy) as f32, *radius, *color);
                    }
                }
            }
        }
    }

    /// The page under the toolbar at the current scroll (the Mac preview;
    /// on the phone the compositor shows the page).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn draw_page(&mut self) {
        let Some(page) = &self.page else {
            self.c.fill(Rect::new(0, TOOLBAR, W as i32, H as i32), rgb(0xff, 0xff, 0xff));
            return;
        };
        let l = &page.layout;
        self.c.set_clip(Rect::new(0, TOOLBAR, W as i32, H as i32));
        self.c.fill(Rect::new(0, TOOLBAR, W as i32, H as i32), l.background);
        Self::paint_items(&mut self.c, &self.fonts, l, TOOLBAR - self.scroll, self.scroll - 200, self.scroll + viewport() + 200);
        self.c.reset_clip();
        if l.height > viewport() {
            let track = viewport() - 20;
            let thumb = (track * viewport() / l.height).max(40);
            let at = TOOLBAR + 10 + (track - thumb) * self.scroll / (l.height - viewport() + 40).max(1);
            self.c.round_rect(Rect::new(W as i32 - 10, at, W as i32 - 4, at + thumb), 3.0, mix(l.background, rgb(0, 0, 0), 0.35));
        }
    }

    /// How far the page scrolls, with the keyboard up or not.
    fn visible_rows(&self) -> i32 {
        self.page_rect().height()
    }

    fn max_scroll(&self) -> i32 {
        let height = self.page.as_ref().map_or(0, |p| p.layout.height) + self.inset();
        (height - self.visible_rows() + 40).max(0)
    }

    /// Paint at most two viewports of the page. Reuse the old backing store
    /// when its size fits, or drop it before allocating the replacement.
    fn band(&self, around: i32, old: Option<Canvas>) -> (Canvas, i32) {
        let room = self.visible_rows();
        let content = self.max_scroll() + room;
        let band_h = (2 * room).min(content);
        let origin = (around - (band_h - room) / 2).clamp(0, content - band_h);
        let mut c = old.filter(|layer| layer.h == band_h as usize)
            .unwrap_or_else(|| Canvas::new(W, band_h as usize));
        match &self.page {
            None => c.fill(c.bounds(), rgb(0xff, 0xff, 0xff)),
            Some(page) => {
                c.fill(c.bounds(), page.layout.background);
                let inset = self.inset();
                Self::paint_items(&mut c, &self.fonts, &page.layout, inset - origin, origin - inset - 200, origin - inset + band_h + 200);
            }
        }
        (c, origin)
    }

    fn draw_toolbar(&mut self) {
        let c = &mut self.c;
        c.fill(Rect::new(0, 0, W as i32, TOOLBAR), colors::BACKGROUND);
        let medium = self.fonts.medium(24.0);
        violet::button(c, &medium, violet::HOME_BOX, "‹ Home", colors::PANEL, colors::INK);
        let back_ink = if self.history.is_empty() { colors::MUTED } else { colors::INK };
        violet::button(c, &self.fonts.bold(34.0), BACK_BOX, "‹", colors::PANEL, back_ink);
        let editing = self.editing.is_some();
        c.round_rect(ADDRESS_BOX, 22.0, if editing { colors::INK } else { colors::PANEL });
        let body = self.fonts.regular(24.0);
        let base = ADDRESS_BOX.y0 + (ADDRESS_BOX.height() + body.ascent() - body.descent()) / 2;
        let room = ADDRESS_BOX.width() - 40;
        if let Some(text) = &self.editing {
            // Show the end of what is being typed, and a caret.
            let mut shown: Vec<char> = text.chars().collect();
            while body.width(&shown.iter().collect::<String>()) > room - 10 && !shown.is_empty() {
                shown.remove(0);
            }
            let shown: String = shown.into_iter().collect();
            let end = body.draw(c, &shown, ADDRESS_BOX.x0 + 20, base, colors::BACKGROUND);
            c.fill(Rect::new(end + 2, base - body.ascent(), end + 5, base - body.descent()), colors::ACCENT);
        } else {
            let label = if !self.status.is_empty() {
                self.status.clone()
            } else {
                match self.page.as_ref().map(|p| &p.location) {
                    Some(Location::Web(u)) => format!("{}{}", u.authority, if u.path == "/" { "" } else { &u.path }),
                    _ => "Search or enter address".into(),
                }
            };
            let ink = if self.status.is_empty() && self.page.as_ref().is_some_and(|p| p.location != Location::Start) { colors::INK } else { colors::MUTED };
            body.draw(c, &body.fit(&label, room), ADDRESS_BOX.x0 + 20, base, ink);
        }
        if self.loading.is_some() {
            c.fill(PROGRESS, colors::PANEL);
            let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() % 1200) as i32;
            let x = t * (W as i32 + 240) / 1200 - 240;
            c.fill(Rect::new(x, PROGRESS.y0, x + 240, PROGRESS.y1), colors::ACCENT);
        }
    }

    fn draw_keyboard(&mut self) {
        if self.editing.is_some() {
            self.keyboard.draw(&mut self.c, &self.fonts);
        }
    }

    fn draw(&mut self) {
        self.draw_page();
        self.draw_toolbar();
        self.draw_keyboard();
    }

    /// Studio's chrome: the start page with the keyboard while it is typed in, or a page's bar.
    fn draw_studio(&self, c: &mut Canvas) -> Rect {
        if self.start {
            let favs = studio::favourites();
            let recent = studio::recent(&self.visits);
            let typed = self.editing.as_deref();
            studio::start(c, &self.type_, &studio::Start { favs: &favs, recent: &recent, typed, pressed: self.pressed });
            if self.editing.is_some() {
                self.keyboard.draw(c, &self.fonts);
            }
            return c.bounds();
        }
        // the address: where it is going while it loads, else the page's own
        let going = self.loading.as_ref().map(|(_, l)| l).or(self.page.as_ref().map(|p| &p.location));
        let (host, secure) = match going {
            Some(Location::Web(u)) => (u.host().to_string(), u.https),
            _ => (String::new(), false),
        };
        let host = if self.status.is_empty() || self.loading.is_some() { host } else { self.status.clone() };
        studio::bar(c, &self.type_, &studio::Bar { host: &host, secure, loading: self.loading.is_some(), pressed: self.pressed });
        Rect::new(0, fp::px(studio::BAR_TOP), W as i32, H as i32)
    }

    /// The toolbar and, while typing, the keyboard: drawn on the screen
    /// around the compositor's page view. Returns the area drawn.
    fn draw_chrome(&mut self, screen: &mut Canvas) -> Rect {
        if self.studio {
            return self.draw_studio(screen);
        }
        std::mem::swap(&mut self.c, screen);
        self.draw_toolbar();
        self.draw_keyboard();
        std::mem::swap(&mut self.c, screen);
        let bottom = if self.editing.is_some() { H as i32 } else { TOOLBAR };
        Rect::new(0, 0, W as i32, TOOLBAR).union(Rect::new(0, KEYBOARD_TOP, W as i32, bottom))
    }

    // Input.

    /// What a finger that comes down at (x, y) presses in Studio's chrome (it is drawn pressed).
    fn press_at(&self, x: i32, y: i32) -> Option<studio::Press> {
        let (lx, ly) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        if self.start {
            if self.editing.is_some() && y >= KEYBOARD_TOP {
                return None;
            }
            studio::start_hit(lx, ly, studio::recent(&self.visits).len())
        } else {
            studio::bar_hit(lx, ly)
        }
    }

    /// A tap in Studio: the start page (the field, a favourite, a page opened before, the
    /// keyboard while it is typed in), or a page's bar and its links.
    fn tap_studio(&mut self, x: i32, y: i32) {
        let (lx, ly) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        if self.start {
            if let Some(text) = self.editing.as_mut() {
                if y >= KEYBOARD_TOP {
                    // (a touch on the keyboard's tray never reaches a row hidden under it)
                    let Some(key) = self.keyboard.key_at(x, y) else { return };
                    if key == Key::Go {
                        let typed = std::mem::take(text);
                        self.editing = None;
                        println!("ladybird: go {typed:?}");
                        if let Some(u) = interpret(&typed) {
                            self.navigate(Location::Web(u), true);
                        }
                    } else {
                        self.keyboard.press(key, text, usize::MAX);
                    }
                    return;
                }
            }
            let recent = studio::recent(&self.visits);
            let to = match studio::start_hit(lx, ly, recent.len()) {
                Some(studio::Press::Field) => {
                    if self.editing.is_none() {
                        self.editing = Some(String::new());
                        self.keyboard = Keyboard::address();
                        println!("ladybird: editing address");
                    }
                    return;
                }
                Some(studio::Press::Fav(i)) => studio::favourites().get(i).map(|f| f.url.clone()),
                Some(studio::Press::Recent(i)) => recent.get(i).map(|v| v.url.clone()),
                _ => None,
            };
            self.editing = None;
            if let Some(u) = to.as_deref().and_then(Url::parse) {
                self.navigate(Location::Web(u), true);
            }
            return;
        }
        match studio::bar_hit(lx, ly) {
            Some(studio::Press::Back) => self.back(),
            Some(studio::Press::Address) => {
                // the address goes back into the field of the start page, to be typed over
                let host = match self.page.as_ref().map(|p| &p.location) {
                    Some(Location::Web(u)) => u.host().to_string(),
                    _ => String::new(),
                };
                self.start = true;
                self.editing = Some(host);
                self.keyboard = Keyboard::address();
            }
            Some(studio::Press::Reload) => {
                if let Some(Location::Web(u)) = self.page.as_ref().map(|p| p.location.clone()) {
                    self.navigate(Location::Web(u), false);
                }
            }
            _ => {
                let (px, py) = (x, y - self.page_rect().y0 + self.scroll - self.inset());
                self.follow_at(px, py);
            }
        }
    }

    /// The link under a tap at content (px, py), followed.
    fn follow_at(&mut self, px: i32, py: i32) {
        let href = self.page.as_ref().and_then(|p| {
            // The closest link area under the finger, with a little slack.
            p.layout.links.iter().filter(|(r, _)| r.inset(-8).contains(px, py)).min_by_key(|(r, _)| {
                let (cx, cy) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
                (cx - px).abs() / 4 + (cy - py).abs()
            })
        });
        if let Some((_, href)) = href {
            let href = href.clone();
            self.follow(&href);
        }
    }

    fn tap(&mut self, x: i32, y: i32) {
        if self.studio {
            return self.tap_studio(x, y);
        }
        if violet::HOME_BOX.contains(x, y) {
            violet::home();
            return;
        }
        if BACK_BOX.contains(x, y) {
            self.editing = None;
            self.back();
            return;
        }
        if ADDRESS_BOX.contains(x, y) {
            if self.editing.is_none() {
                self.editing = Some(String::new());
                self.keyboard = Keyboard::address();
                println!("ladybird: editing address");
            }
            return;
        }
        if let Some(text) = self.editing.as_mut() {
            if let Some(key) = self.keyboard.key_at(x, y) {
                if key == Key::Go {
                    let typed = std::mem::take(text);
                    self.editing = None;
                    println!("ladybird: go {typed:?}");
                    if let Some(u) = interpret(&typed) {
                        self.navigate(Location::Web(u), true);
                    }
                } else {
                    self.keyboard.press(key, text, usize::MAX);
                }
                return;
            }
            self.editing = None;
            return;
        }
        if y < TOOLBAR {
            return;
        }
        self.follow_at(x, y - TOOLBAR + self.scroll);
    }
}

/// Fill in the tag and attribute names the tree builder compares against.
pub fn register_names() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| names::register(&mut ak_runtime::intern_str));
}

impl Browser {
    fn new(fonts: Fonts, c: Canvas, tx: mpsc::Sender<Loaded>) -> Browser {
        let studio = fp::studio::on();
        Browser {
            fonts,
            c,
            page: None,
            scroll: 0,
            history: Vec::new(),
            loading: None,
            generation: 0,
            status: String::new(),
            editing: None,
            keyboard: Keyboard::address(),
            tx,
            serial: 0,
            studio,
            type_: Typography::load(),
            start: studio,
            visits: std::fs::read_to_string(studio::HISTORY).unwrap_or_default(),
            pressed: None,
        }
    }
}

/// On the Mac only: lay out an HTML file and write what the screen would show
/// as a PPM image, for checking layout without booting QEMU.
#[cfg(target_os = "macos")]
fn render_to_file(input: &str, output: &str, scroll: i32) {
    let (tx, _rx) = mpsc::channel::<Loaded>();
    let mut b = Browser::new(Fonts::regular_and_bold(), Canvas::new(W, H), tx);
    b.studio = false;
    b.start = false;
    let body = std::fs::read(input).expect("input");
    let url = Url::parse("http://localhost/").unwrap();
    let sheets: Vec<String> = std::env::args().skip(5).map(|p| std::fs::read_to_string(p).expect("style sheet")).collect();
    let mut fetched = prepare(input, net::Page { url: url.clone(), status: 200, content_type: "text/html".into(), body }, false);
    fetched.sheets = sheets;
    b.show(Location::Web(url), fetched);
    b.scroll = scroll;
    b.clamp_scroll();
    b.draw();
    write_ppm(&b.c, output);
}

#[cfg(target_os = "macos")]
fn write_ppm(c: &Canvas, output: &str) {
    let mut ppm = format!("P6 {W} {H} 255\n").into_bytes();
    for p in c.px.iter() {
        ppm.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    std::fs::write(output, ppm).expect("output");
}

/// On the Mac only: Studio's screens as the phone shows them, for comparing with the design's
/// pictures (tools/ladybird_owner.py). `ladybird --studio HISTORY OUT.ppm` draws the start page with
/// that history (Recent); `ladybird --studio HISTORY OUT.ppm PAGE.html ADDRESS` a page as Ladybird
/// paints it, under the bar, its soft edge drawn as the compositor draws it.
#[cfg(target_os = "macos")]
fn render_studio(history: &str, output: &str, page: Option<(&str, &str)>) {
    let (tx, _rx) = mpsc::channel::<Loaded>();
    let mut b = Browser::new(Fonts::regular_and_bold(), Canvas::new(W, H), tx);
    b.studio = true;
    b.visits = std::fs::read_to_string(history).unwrap_or_default();
    let mut c = Canvas::new(W, H);
    c.fill(c.bounds(), rgb(0xff, 0xff, 0xff));
    b.start = page.is_none();
    if let Some((html, address)) = page {
        let url = Url::parse(address).expect("address");
        let body = std::fs::read(html).expect("page");
        let visits = b.visits.clone();
        b.show(Location::Web(url.clone()), prepare(html, net::Page { url, status: 200, content_type: "text/html".into(), body }, false));
        b.visits = visits;
        b.start = false;
        // what the compositor does: the view's window of the layer, the soft edge over the bar
        let view = b.view_rect();
        let (layer, origin) = b.band(b.scroll, None);
        for row in 0..view.height() {
            let src = (b.scroll - origin + row) as usize;
            if src < layer.h {
                let dst = (view.y0 + row) as usize * W;
                c.px[dst..dst + W].copy_from_slice(&layer.px[src * W..(src + 1) * W]);
            }
        }
        c.set_clip(view);
        studio::edge(&mut c, view);
        c.reset_clip();
    }
    b.draw_studio(&mut c);
    write_ppm(&c, output);
}

fn main() {
    #[cfg(target_os = "macos")]
    {
        let args: Vec<String> = std::env::args().collect();
        if args.len() >= 4 && args[1] == "--render" {
            render_to_file(&args[2], &args[3], args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0));
            return;
        }
        if args.len() >= 4 && args[1] == "--studio" {
            let page = args.get(4).map(|p| (p.as_str(), args.get(5).map_or("https://localhost/", |a| a.as_str())));
            render_studio(&args[2], &args[3], page);
            return;
        }
    }
    let screen = Screen::open().expect("no screen");
    // The compositor (violet::compositor) owns the screen: it scrolls the page
    // at the panel's rate, from the touch stream, while this thread lays out
    // pages and paints bands of them. The toolbar and keyboard are chrome.
    let (comp, events) = Compositor::start(screen).expect("no events");
    let (tx, results) = mpsc::channel::<Loaded>();
    // (the screen canvas is swapped in while chrome is drawn)
    let mut b = Browser::new(Fonts::regular_and_bold(), Canvas::new(1, 1), tx);
    let view = comp.add_view(b.view_rect());
    comp.set_edge(view, if b.studio { Some(studio::edge) } else { None });
    println!("ladybird: starting (Ladybird HTML parser {}){}", env!("LADYBIRD_COMMIT"), if b.studio { " in Studio" } else { "" });
    if !b.studio {
        b.navigate(Location::Start, false);
    }

    // What the compositor's layer shows: page, scroll it was painted around, the view's rect.
    let mut synced: Option<(u64, i32, Rect)> = None;
    let mut press: Option<(i32, i32)> = None; // a press that may become a tap
    let mut chrome = true;
    loop {
        let wait = if b.loading.is_some() { 60 } else { 250 };
        let mut band_at = None;
        match events.recv_timeout(Duration::from_millis(wait)) {
            Ok(e) if e.focus_gained() => {
                chrome = true;
                synced = None;
                // a setting of Design may have changed while another application was in front
                if fp::refresh() && b.studio != fp::studio::on() {
                    b.studio = fp::studio::on();
                    b.start = b.studio && b.page.as_ref().is_none_or(|p| p.location == Location::Start);
                    if b.start {
                        b.page = None;
                    } else if b.page.is_none() {
                        b.navigate(Location::Start, false);
                    }
                    comp.set_edge(view, if b.studio { Some(studio::edge) } else { None });
                }
            }
            Ok(e) if e.kind == compositor::SCROLL => {
                b.scroll = e.value;
                println!("ladybird: scrolled to {}", b.scroll);
                if let Some(s) = synced.as_mut() {
                    s.1 = b.scroll;
                }
            }
            Ok(e) if e.kind == compositor::BAND => band_at = Some(e.value),
            Ok(e) if e.kind == TOUCH_DOWN => {
                press = Some((e.x, e.y));
                if b.editing.is_some() {
                    b.keyboard.pressed = b.keyboard.key_at(e.x, e.y);
                    chrome |= b.keyboard.pressed.is_some();
                }
                if b.studio {
                    b.pressed = b.press_at(e.x, e.y);
                    chrome |= b.pressed.is_some();
                }
            }
            Ok(e) if e.kind == TOUCH_MOVE && e.code == compositor::SCROLLING => {
                press = None;
                chrome |= b.pressed.take().is_some();
            }
            Ok(e) if e.kind == TOUCH_UP => {
                chrome |= b.keyboard.pressed.take().is_some();
                chrome |= b.pressed.take().is_some();
                if let Some((x, y)) = press.take().filter(|_| e.code != compositor::SCROLLING) {
                    b.scroll = comp.scroll(view);
                    b.tap(x, y);
                    chrome = true;
                }
            }
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        while let Ok(r) = results.try_recv() {
            b.loaded(r);
            chrome = true;
        }
        let rect = b.view_rect();
        if synced.is_none_or(|s| s.2 != rect) {
            // (the view first, so a page's first frame is never drawn over the start page's chrome)
            comp.set_viewport(view, rect);
            synced = None;
            chrome = true;
        }
        if chrome || b.loading.is_some() {
            comp.chrome(|c| b.draw_chrome(c));
            chrome = false;
        }
        let key = (b.serial, b.scroll, rect);
        if !rect.is_empty() && (synced != Some(key) || band_at.is_some()) {
            let around = band_at.unwrap_or(b.scroll);
            let (layer, origin) = b.band(around, comp.take_layer(view));
            comp.set_layer(view, layer, origin, b.max_scroll());
            if band_at.is_none() {
                comp.set_scroll(view, b.scroll);
            }
            let ink = b.page.as_ref().map(|p| mix(p.layout.background, rgb(0, 0, 0), 0.35));
            comp.set_indicator(view, ink);
            synced = Some(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stylesheet_cache_is_bounded_and_lru() {
        let cache = Mutex::new(Vec::new());
        for i in 0..MAX_SHEET_CACHE {
            cached_sheet_put(&cache, format!("https://example.com/{i}.css"), format!("body {{ z-index: {i}; }}"));
        }
        // Touch entry 0 so entry 1 becomes least recently used.
        assert_eq!(cached_sheet_get(&cache, "https://example.com/0.css").as_deref(), Some("body { z-index: 0; }"));
        cached_sheet_put(&cache, "https://example.com/16.css".into(), "body { z-index: 16; }".into());

        assert_eq!(cache.lock().unwrap().len(), MAX_SHEET_CACHE);
        assert!(cached_sheet_get(&cache, "https://example.com/0.css").is_some());
        assert!(cached_sheet_get(&cache, "https://example.com/1.css").is_none());
        assert!(cached_sheet_get(&cache, "https://example.com/16.css").is_some());
    }
}
