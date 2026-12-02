//! The native catalog uses the image and installed package registry. A request
//! for an app or a Git repository is handed to the user's paired Agent.
use std::fs;
use violet::{
    device,
    faceplate::{self as fp, Typography},
    keyboard::{Key, Keyboard, TOP},
    Canvas, Fonts, Screen,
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
enum Page {
    Catalog,
    Add,
}
struct Store {
    suggestion: Option<Entry>,
    entries: Vec<Entry>,
    page: Page,
    query: String,
    address: String,
    typing: bool,
    keyboard: Keyboard,
    scroll: f32,
    message: String,
}
impl Store {
    fn enter(&mut self) {
        self.entries = catalog();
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
            self.typing = false;
        }
    }
    fn results(&self) -> Vec<&Entry> {
        let q = self.query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(|r| r.title.to_lowercase().contains(&q) || r.id.contains(&q))
            .collect()
    }
    fn submit(&mut self) {
        let draft = match self.page {
            Page::Catalog => format!("Build {}", self.query.trim()),
            Page::Add => {
                let address = self.address.trim().trim_end_matches('/');
                let repo = address
                    .strip_prefix("https://github.com/")
                    .or_else(|| address.strip_prefix("github.com/"))
                    .unwrap_or(address);
                let parts: Vec<_> = repo.split('/').collect();
                if parts.len() != 2
                    || parts.iter().any(|p| {
                        p.is_empty()
                            || *p == "."
                            || *p == ".."
                            || !p.bytes().all(|v| {
                                v.is_ascii_alphanumeric() || matches!(v, b'-' | b'.' | b'_')
                            })
                    })
                {
                    self.message = "Enter a GitHub owner and repository".into();
                    return;
                }
                format!("Add the application at github.com/{repo}")
            }
        };
        match fp::ask_agent(&draft) {
            Ok(()) => {
                self.page = Page::Catalog;
                self.address.clear();
                self.typing = false
            }
            Err(_) => self.message = "Couldn’t open the agent".into(),
        }
    }
    fn draw(&self, cv: &mut Canvas, f: &Typography, old: &Fonts) {
        cv.fill(cv.bounds(), fp::g().chassis);
        if let Some(entry) = &self.suggestion {
            fp::application_picture(cv, &entry.picture, 0, 24., 415., 96., fp::g().ink_1);
            f.label(cv, fp::t().readout_sm, &entry.title, 24., 533., fp::g().ink_1);
            f.label(cv, fp::t().readout_sm, "not built yet", 24., 569., fp::g().ink_3);
            f.label(
                cv,
                fp::t().body,
                "Ask the agent to build it: say what",
                24.,
                632.,
                fp::g().ink_2,
            );
            f.label(cv, fp::t().body, "it should do.", 24., 656., fp::g().ink_2);
            fp::plate(cv, fp::bounds(12., 707., 251., 81.), fp::g().strong);
            fp::icon(cv, "mic", 40., 731.5, 32., fp::g().on_strong);
            f.label(cv, fp::t().title, "Ask the agent", 80., 731.5, fp::g().on_strong);
            fp::plate(cv, fp::bounds(267., 707., 81., 81.), fp::g().accent);
            fp::icon(cv, "trash", 291.5, 731.5, 32., fp::g().on_accent);
            fp::home_indicator(cv);
            return;
        }
        f.label(cv, fp::t().readout_md, "Store", 24., 52., fp::g().ink_1);
        fp::plate(cv, fp::bounds(12., 116., 336., 48.), fp::b().key);
        f.label(
            cv,
            fp::t().body,
            if self.query.is_empty() {
                "Search applications"
            } else {
                &self.query
            },
            28.,
            128.,
            if self.query.is_empty() {
                fp::g().ink_3
            } else {
                fp::g().ink_1
            },
        );
        let list = fp::bounds(12., 180., 336., if self.typing { 380. } else { 515. });
        cv.set_clip(list);
        let found = self.results();
        for (i, r) in found.iter().enumerate() {
            let y = 180. + 68. * i as f32 - self.scroll;
            let row = fp::bounds(12., y, 336., 64.);
            if !list.touches(row) {
                continue;
            }
            fp::plate(cv, row, fp::b().key);
            fp::application_picture(cv, &r.picture, 0, 24., y + 16., 32., fp::g().ink_2);
            cv.set_clip(list.intersect(fp::bounds(72., y, 213., 64.)));
            f.label(cv, fp::t().heading, &r.title, 72., y + 20., fp::g().ink_1);
            cv.set_clip(list);
            fp::plate(
                cv,
                fp::bounds(292., y + 8., 48., 48.),
                if r.installed { fp::g().strong } else { fp::g().chassis },
            );
            fp::icon(
                cv,
                if r.installed { "open" } else { "download" },
                306.,
                y + 22.,
                20.,
                if r.installed { fp::g().on_strong } else { fp::g().ink_1 },
            )
        }
        if found.is_empty() && !self.query.trim().is_empty() {
            fp::plate(cv, fp::bounds(12., 180., 336., 64.), fp::b().key);
            f.label(
                cv,
                fp::t().heading,
                &format!("Build “{}”", self.query),
                24.,
                198.,
                fp::g().ink_1,
            );
            fp::plate(cv, fp::bounds(224., 188., 116., 48.), fp::g().strong);
            f.label(cv, fp::t().label, "Ask the agent", 234., 202., fp::g().on_strong)
        }
        cv.reset_clip();
        if let Page::Add = self.page {
            let y = if self.typing { 393. } else { 621. };
            cv.round_rect_alpha(cv.bounds(), 0., fp::g().scrim, ((fp::g().scrim >> 24) as f32) / 255.);
            fp::plate(cv, fp::bounds(0., y, 360., 200.), fp::g().chassis);
            fp::plate(cv, fp::bounds(164., y + 10., 32., 4.), fp::b().key);
            fp::plate(cv, fp::bounds(12., y + 20., 336., 64.), fp::b().key);
            f.label(cv, fp::t().fine, "GitHub", 24., y + 29., fp::g().ink_2);
            cv.set_clip(fp::bounds(24., y + 46., 312., 34.));
            let (address, ink) = if self.address.is_empty() {
                ("github.com/you/app", fp::g().ink_3)
            } else {
                (self.address.as_str(), fp::g().ink_1)
            };
            f.label(cv, fp::t().body, address, 24., y + 47., ink);
            cv.reset_clip();
            fp::plate(cv, fp::bounds(12., y + 86., 336., 81.), fp::g().accent);
            f.label(
                cv,
                fp::t().title,
                "Hand to the agent",
                78.,
                y + 110.,
                fp::g().on_accent,
            );
        } else if !self.typing {
            fp::plate(cv, fp::bounds(12., 707., 336., 81.), fp::g().accent);
            fp::icon(cv, "plus", 97., 731.5, 32., fp::g().on_accent);
            f.label(cv, fp::t().title, "Add an app", 137., 733.5, fp::g().on_accent)
        }
        if self.typing {
            self.keyboard.draw(cv, old)
        } else {
            fp::home_indicator(cv)
        }
        if !self.message.is_empty() {
            fp::plate(cv, fp::bounds(12., 326., 336., 40.), fp::g().recess);
            f.label(cv, fp::t().caption, &self.message, 24., 337., fp::g().ink_1)
        }
    }
    fn input(&mut self, k: Key) {
        if k == Key::Go {
            if matches!(self.page, Page::Add) {
                self.submit()
            } else {
                self.typing = false
            }
        } else {
            self.keyboard.press(
                k,
                match self.page {
                    Page::Catalog => &mut self.query,
                    Page::Add => &mut self.address,
                },
                256,
            );
            self.scroll = 0.;
        }
    }
    fn tap(&mut self, x: f32, y: f32) {
        self.message.clear();
        if let Some(entry) = &self.suggestion {
            if (707. ..788.).contains(&y) {
                if (267. ..348.).contains(&x) {
                    if fs::write("/tmp/.faceplate-suggestion.dismiss", &entry.id).is_ok() {
                        violet::home();
                    }
                } else if (12. ..263.).contains(&x) {
                    let _ = fp::ask_agent(&format!(
                        "Build a {} application",
                        entry.title.to_lowercase()
                    ));
                }
            }
            return;
        }
        if self.typing && y * 2. >= TOP as f32 {
            let q = match self.page {
                Page::Add => &self.address,
                Page::Catalog => &self.query,
            };
            if let Some(k) = self
                .keyboard
                .key_for_text((x * 2.) as i32, (y * 2.) as i32, q)
            {
                self.input(k)
            }
            return;
        }
        if matches!(self.page, Page::Add) {
            let top = if self.typing { 393. } else { 621. };
            if (top + 20. ..top + 84.).contains(&y) {
                self.typing = true
            } else if (top + 86. ..top + 167.).contains(&y) {
                self.submit()
            } else {
                self.page = Page::Catalog;
                self.typing = false
            }
            return;
        }
        if (116. ..164.).contains(&y) {
            self.typing = true;
            self.keyboard = Keyboard::with_action("search")
        } else if !self.typing && y >= 707. {
            self.page = Page::Add;
            self.typing = true;
            self.keyboard = Keyboard::with_action("go")
        } else if y >= 180. {
            let found = self.results();
            let i = ((y - 180. + self.scroll) / 68.) as usize;
            if found.is_empty() && !self.query.trim().is_empty() && y < 244. {
                self.submit()
            } else if let Some(entry) = found.get(i) {
                if entry.installed {
                    let _ = violet::sys(&format!("set home.restore {}", entry.id));
                    if fp::request_open(&entry.id).is_err() {
                        self.message = "Couldn’t open this application".into()
                    }
                } else if fp::ask_agent(&format!(
                    "Find or build the {} application for this phone",
                    entry.title
                ))
                .is_err()
                {
                    self.message = "Couldn’t open the agent".into()
                }
            }
        }
    }
}
fn main() {
    let mut scr = Screen::open().expect("display");
    let mut cv = scr.canvas();
    let events = violet::events().expect("input");
    let f = Typography::load();
    let old = Fonts::load();
    let mut app = Store {
        suggestion: None,
        entries: catalog(),
        page: Page::Catalog,
        query: String::new(),
        address: String::new(),
        typing: false,
        keyboard: Keyboard::with_action("search"),
        scroll: 0.,
        message: String::new(),
    };
    let mut down = None;
    app.enter();
    app.draw(&mut cv, &f, &old);
    scr.show_all(&cv);
    println!("store: ready");
    for e in events {
        if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
            app.suggestion = None;
            down = None;
            continue;
        }
        if e.focus_gained() || e.kind == device::LIFECYCLE && e.value == device::APPS_CHANGED {
            app.enter();
            down = None
        } else if e.kind == device::TOUCH_DOWN {
            down = Some((e.x, e.y, app.scroll));
            continue;
        } else if e.kind == device::TOUCH_MOVE {
            let Some((_, sy, start)) = down else { continue };
            if !matches!(app.page, Page::Catalog) || sy < 360 {
                continue;
            }
            let limit =
                (68. * app.results().len() as f32 - if app.typing { 380. } else { 515. }).max(0.);
            app.scroll = (start + (sy - e.y) as f32 / 2.).clamp(0., limit)
        } else if e.kind == device::TOUCH_UP {
            if down
                .take()
                .is_some_and(|(x, y, _)| (e.x - x).abs() < 12 && (e.y - y).abs() < 12)
            {
                app.tap(e.x as f32 / 2., e.y as f32 / 2.)
            } else {
                continue;
            }
        } else if let Some(k) = violet::keyboard::from_event(&e) {
            if app.typing {
                app.input(k)
            } else {
                continue;
            }
        } else {
            continue;
        }
        app.draw(&mut cv, &f, &old);
        scr.show_all(&cv)
    }
}
