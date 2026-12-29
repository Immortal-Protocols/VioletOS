//! Edit: what is yours on the page of something you made, and nothing else (companion/mac/taste/os-store, version 8, 170 to
//! 172): the pictures, the name, one line, the category and the description. Everything else on that page the store
//! writes itself. Done keeps what was changed, the cross leaves all as it was.
use crate::app::{El, Hit, Own, Page};
use crate::data::CATEGORIES;
use crate::job::{Mine, Shot};
use violet::{
    faceplate::{spring::Motion, studio as st, tokens::spring, touch::Pressed, Typography, SCALE},
    keyboard::{self, Key, Keyboard},
    select::{self, Field},
    shop::{page, parts as p, pics},
    Canvas,
};
use std::time::Instant;

/// The fields of the page, one under the other; the category is chosen, the others are written.
pub const NAME: u8 = 0;
pub const LINE: u8 = 1;
pub const KIND: u8 = 2;
pub const TEXT: u8 = 3;
const FIELDS: [(u8, &str); 4] = [(NAME, "Name"), (LINE, "One line"), (KIND, "Category"), (TEXT, "Description")];
/// How many letters each may have (tools/os_store.py `LIMITS`).
const MOST: [usize; 4] = [24, 28, 0, 400];
/// As many pictures as a change shows (tools/os_store.py `PICTURES`).
pub const PICTURES: usize = 3;
/// What a picture can be taken of: how it is said, and the application the test phone opens for it ("" is Home).
pub const PLACES: [(&str, &str); 4] = [("Home", ""), ("Music", "music"), ("Settings", "settings"), ("Notes", "notes")];

/// The pictures, small: how wide, and where the first stands.
const SMALL: f32 = 78.0;
const STEP: f32 = SMALL + 14.0;
const FIRST: (f32, f32) = (20.0, 104.0);
/// Where the categories begin under their name, in its tile.
const KINDS: f32 = p::OVER + 20.0 + 12.0;
/// How much of a field is left while another is open.
const PALE: f32 = 1.0 - 0.36;

/// What is yours on a page.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Sheet {
    pub name: String,
    pub line: String,
    pub category: String,
    pub text: String,
    pub shots: Vec<Shot>,
}

impl Sheet {
    pub fn of(m: &Mine) -> Sheet {
        Sheet { name: m.name.clone(), line: m.line.clone(), category: m.category.clone(), text: m.text.clone(), shots: m.shots.clone() }
    }
    fn field(&mut self, n: u8) -> &mut String {
        match n {
            NAME => &mut self.name,
            LINE => &mut self.line,
            KIND => &mut self.category,
            _ => &mut self.text,
        }
    }
    fn read(&self, n: u8) -> &str {
        match n {
            NAME => &self.name,
            LINE => &self.line,
            KIND => &self.category,
            _ => &self.text,
        }
    }
    /// The same, without the spaces somebody left at the ends.
    pub fn tidy(&self) -> Sheet {
        let t = |s: &String| s.split_whitespace().collect::<Vec<_>>().join(" ");
        Sheet { name: t(&self.name), line: t(&self.line), text: t(&self.text), ..self.clone() }
    }
    /// A page has a name and a line.
    pub fn whole(&self) -> bool {
        !self.name.trim().is_empty() && !self.line.trim().is_empty()
    }
}

pub struct Edit {
    pub sheet: Sheet,
    /// The field that is open, and the one that was until just now.
    pub on: Option<u8>,
    was: Option<u8>,
    /// How pale the others are, 0 to 1.
    pub pale: Motion,
    /// There while something is written, and on its way up or down.
    pub keyboard: Option<Keyboard>,
    /// The page makes room for it, on its movement; and where that has it now.
    pub room: keyboard::Rides,
    pub went: Option<f32>,
    /// The caret of the open field, and what is taken of its words.
    pub field: Field,
    /// The question which application to take a picture of, 0 away to 1 up.
    pub ask: Motion,
    /// The page under it, out of focus.
    /// A picture is on its way: of what.
    pub taking: Option<String>,
    /// Why the last one did not come.
    pub why: String,
    /// A whole system has no category to choose.
    system: bool,
}

impl Default for Edit {
    fn default() -> Edit {
        Edit { sheet: Sheet::default(), on: None, was: None, pale: Motion::at(0.0), keyboard: None, room: keyboard::Rides::default(), went: None, field: Field::default(), ask: Motion::at(0.0), taking: None, why: String::new(), system: false }
    }
}

impl Edit {
    pub fn begin(sheet: Sheet, system: bool) -> Edit {
        Edit { sheet, system, ..Edit::default() }
    }

    /// A field is written into.
    pub fn typing(&self) -> bool {
        self.on.is_some_and(|n| n != KIND)
    }

    pub fn open(&mut self, field: Option<u8>) {
        if self.on.is_some() {
            self.was = self.on;
        }
        self.on = field;
        self.field.clear();
        self.pale.aim(if field.is_some() { 1.0 } else { 0.0 });
        match field {
            Some(n) if n != KIND => {
                let says = if n == TEXT { "return" } else { "next" };
                match self.keyboard.as_mut().filter(|k| k.moving()) {
                    // (on its way already it goes on, or turns round where it is)
                    Some(keys) => {
                        keys.cancel();
                        keys.acts(says);
                        keys.show();
                    }
                    None => {
                        let mut keys = Keyboard::with_action(says).without_emoji().leading();
                        // (from one field to the next it stays where it is)
                        if self.keyboard.is_some() { keys.stand() } else { keys.show() }
                        self.keyboard = Some(keys);
                    }
                }
            }
            _ => {
                if let Some(keys) = &mut self.keyboard {
                    keys.hide();
                }
            }
        }
    }

    /// One frame of what moves here.
    pub fn advance(&mut self, now: Instant) {
        self.pale.advance(now, &spring::MOVE, 0.004);
        self.ask.advance(now, &spring::MOVE, 0.002);
        if self.ask.value <= 0.001 {
        }
        if let Some(keys) = &mut self.keyboard {
            keys.advance(now);
            self.went = self.room.now(keys);
        }
        if self.on.is_none_or(|n| n == KIND) && self.keyboard.as_ref().is_some_and(|k| !k.moving() && !k.in_view()) {
            self.keyboard = None;
        }
    }

    pub fn choose(&mut self, kind: usize) {
        if let Some((name, _)) = CATEGORIES.get(kind) {
            self.sheet.category = name.to_string();
        }
        self.open(None);
    }

    /// Take a picture away: never the last one.
    pub fn away(&mut self, n: usize) {
        if self.sheet.shots.len() > 1 && n < self.sheet.shots.len() {
            self.sheet.shots.remove(n);
        }
    }

    /// The Mac took it: it stands behind the others.
    pub fn came(&mut self, shot: Shot) {
        self.taking = None;
        self.why.clear();
        if self.sheet.shots.len() < PICTURES && !self.sheet.shots.iter().any(|s| s.name == shot.name) {
            self.sheet.shots.push(shot);
        }
    }

    /// A key of the keyboard: "next" goes on to the next field that is written, "return" ends it.
    pub fn key(&mut self, key: Key) {
        let Some(n) = self.on.filter(|n| *n != KIND) else { return };
        if key == Key::Go {
            self.open(match n {
                NAME => Some(LINE),
                LINE => Some(TEXT),
                _ => None,
            });
            return;
        }
        let most = MOST[n as usize];
        let Some(keys) = &mut self.keyboard else { return };
        let text = self.sheet.field(n);
        let more = matches!(key, Key::Char(_) | Key::Typed(_) | Key::Space);
        if !more || self.field.any() || text.chars().count() < most {
            self.field.press(keys, key, text, 4 * most);
        }
    }
    /// A finger on the words of the open field. True: they have it.
    pub fn touch(&mut self, kind: u16, x: f32, y: f32) -> bool {
        let Some(n) = self.on.filter(|n| *n != KIND && self.ask.target == 0.0) else { return false };
        let text = self.sheet.field(n);
        let did = self.field.touch(text, kind, x, y);
        // (what was put in ends where there is no more room)
        if let Some((at, _)) = text.char_indices().nth(MOST[n as usize]) {
            text.truncate(at);
        }
        did.is_some()
    }
    pub fn context(&self) -> &str {
        self.on.map_or("", |n| self.sheet.read(n))
    }

    pub fn moving(&self) -> bool {
        self.pale.moving() || self.ask.moving() || self.keyboard.as_ref().is_some_and(Keyboard::moving)
    }

    /// The page goes from `off` to `to` with the keyboard, which is on its way. False: that stands.
    pub fn rides(&mut self, off: f32, to: f32) -> bool {
        let Some(keys) = self.keyboard.as_ref().filter(|k| k.moving()) else { return false };
        self.room.sends(off, to, keys);
        true
    }
    /// The keyboard goes, and the page has its place again with it.
    pub fn goes_down(&self) -> bool {
        !self.typing() && self.keyboard.as_ref().is_some_and(Keyboard::moving)
    }

    /// Where the page ends for what stands on it: over the keyboard while that is up.
    pub fn view(&self) -> f32 {
        if self.typing() { 800.0 - keyboard::HEIGHT } else { 800.0 }
    }

    pub fn page(&self, f: &Typography) -> Page {
        let mut page = Page { fixed: page::HEAD, close: true, ..Page::new(self.view(), true) };
        page.head("Edit", "");
        page.word = Some(page::Word { text: "Done", dark: true, off: !self.sheet.whole() || self.taking.is_some(), hit: Hit::Done, there: 1.0 });
        let shots = &self.sheet.shots;
        for (n, shot) in shots.iter().enumerate() {
            let x = FIRST.0 + STEP * n as f32;
            page.at(x, FIRST.1, SMALL, pics::tall(SMALL), El::Phone { pic: shot.at.clone(), sign: String::new(), first: String::new(), second: String::new(), focus: Default::default() }, None);
        }
        if shots.len() > 1 {
            for n in 0..shots.len() {
                // (a finger is wider than what it means)
                page.at(FIRST.0 + STEP * n as f32 + SMALL - 27.0, FIRST.1 - 17.0, 44.0, 44.0, El::Own(Own::Cross), Some(Hit::Away(n as u8)));
            }
        }
        if shots.len() < PICTURES {
            page.at(FIRST.0 + STEP * shots.len() as f32, FIRST.1, SMALL, pics::tall(SMALL), El::Own(Own::More(self.taking.is_some())), self.taking.is_none().then_some(Hit::More));
        }
        // (what is opened stays as it is, all else goes pale)
        let stays = |n: u8| if self.on.is_some() { self.on == Some(n) } else { self.was == Some(n) };
        let mut pale = vec![(p::TX, 92.0, p::TW, 206.0, 0.0)];
        page.height = 297.33;
        if !self.why.is_empty() {
            page.text(f, 0.0, &self.why);
            page.height += 12.0;
        }
        for (n, label) in FIELDS.into_iter().filter(|(n, _)| *n != KIND || !self.system) {
            let on = self.on == Some(n);
            let y = page.height + p::GAP;
            let h = if n == KIND {
                let kinds = kinds(f);
                let h = if on { KINDS + kinds.last().map_or(0.0, |k| k.1) + 38.0 + p::OVER } else { p::ROW_H };
                page.at(p::TX, y, p::TW, h, El::Own(Own::Kinds(on, self.sheet.category.clone())), Some(Hit::Field(n)));
                for (i, (x, down, w)) in kinds.into_iter().enumerate().filter(|_| on) {
                    page.at(x, y + KINDS + down, w, 38.0, El::Own(Own::Kind(i, self.sheet.category == CATEGORIES[i].0)), Some(Hit::Kind(i as u8)));
                }
                h
            } else {
                let lines = select::wrap(f, p::body(), self.sheet.read(n), p::TW - 2.0 * st::IN);
                let h = page::field_height(lines.len());
                page.at(p::TX, y, p::TW, h, El::Box(label, lines, on), Some(Hit::Field(n)));
                h
            };
            if !stays(n) {
                pale.push((p::TX, y, p::TW, h, st::ROW_RADIUS));
            }
            page.height = y + h;
        }
        if self.pale.value > 0.0 {
            for (x, y, w, h, corner) in pale {
                page.at(x, y, w, h, El::Own(Own::Pale(corner, PALE * self.pale.value)), None);
            }
        }
        page.height += 24.0;
        page
    }

    /// How far the page has to stand up so that the line that is written can be seen over the keyboard.
    pub fn reach(&self, f: &Typography, off: f32) -> f32 {
        let page = self.page(f);
        let Some(put) = page.put.iter().find(|q| matches!(q.el, El::Box(_, _, true))) else { return off.min(page.max()) };
        let (top, foot) = (put.y - p::BELOW, put.y + put.h + st::FOOT_EDGE + 4.0 - page.view);
        off.max(foot).min(top.max(foot)).clamp(0.0, page.max())
    }

    /// The keyboard, and over it what of the page goes on under it, going into the white.
    pub fn draw_keys(&self, cv: &mut Canvas, fonts: &violet::Fonts) {
        let Some(keys) = self.keyboard.as_ref().filter(|k| k.in_view()) else { return };
        let top = keys.top();
        st::foot_edge_between(cv, top - st::FOOT_EDGE, top, 1.0);
        cv.fill(st::rect(0.0, top, 360.0, keyboard::TRAY_CORNER as f32 / SCALE), st::GROUND);
        keys.draw_grey(cv, fonts);
    }
}

/// Where each category stands in its field while that is open: from the left, how far down, how wide.
fn kinds(f: &Typography) -> Vec<(f32, f32, f32)> {
    let (left, right) = (p::IN - 6.0, p::TX + p::TW - st::IN + 6.0);
    let (mut x, mut y, mut out) = (left, 0.0, Vec::new());
    for (name, _) in CATEGORIES {
        let w = p::pill_width(f, name);
        if x + w > right {
            (x, y) = (left, y + 44.0);
        }
        out.push((x, y, w));
        x += w + 6.0;
    }
    out
}

/// What only this page draws.
#[allow(clippy::too_many_arguments)]
pub fn draw(cv: &mut Canvas, f: &Typography, what: &Own, [x, y, w, h]: [f32; 4], down: f32, pressed: Pressed, t: f64) {
    match what {
        Own::Cross => {
            let (cx, cy, r) = pressed.circle(x + w / 2.0, y + h / 2.0, 13.0);
            cv.circle(cx * SCALE, cy * SCALE, (r + 3.0) * SCALE, st::GROUND);
            cv.circle(cx * SCALE, cy * SCALE, r * SCALE, st::pressed_fill(st::KEY, st::KEY_PRESSED, pressed.tone));
            p::icon(cv, "x", cx - 7.0, cy - 7.0, 14.0, 2.0, st::ON_KEY);
        }
        Own::More(taking) => {
            let (gx, gy, gw, gh) = pressed.rect(x, y, w, h);
            st::soft(cv, gx, gy, gw, gh, st::GLASS * w / 360.0, st::pressed_fill(st::TILE, 0xFFE0E0E0, pressed.tone));
            if *taking { p::going(cv, x + w / 2.0 - 12.0, y + h / 2.0 - 12.0, t) } else { p::icon(cv, "plus", x + w / 2.0 - 11.0, y + h / 2.0 - 11.0, 22.0, 1.6, p::INK) }
        }
        Own::Kinds(on, chosen) => {
            st::tile(cv, x, y, w, h, if *on { st::FIELD } else { st::pressed_fill(st::TILE, st::PRESSED, down) });
            page::field(cv, f, [x, y, w], "Category", if *on { &[] } else { std::slice::from_ref(chosen) }, false);
            if !on {
                p::icon(cv, "down", x + w - 39.0, y + (h - 18.0) / 2.0, 18.0, 1.7, p::INK);
            }
        }
        Own::Kind(n, on) => {
            let (rest, held, ink) = if *on { (st::KEY, st::KEY_PRESSED, st::ON_KEY) } else if cv.is_dark() { (0xFFCF_CFCF, 0xFFDF_DFDF, p::INK) } else { (st::GROUND, 0xFFF4F4F4, p::INK) };
            let (gx, gy, gw, gh) = pressed.rect(x, y, w, h);
            cv.round_rect(st::rect(gx, gy, gw, gh), gh / 2.0 * SCALE, st::pressed_fill(rest, held, pressed.tone));
            f.label(cv, p::body(), CATEGORIES[*n].0, x + 16.0, y + 9.0, ink);
        }
        Own::Pale(corner, share) => p::pale(cv, st::rect(x, y, w, h), *corner, *share),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{hold_worn, settings_from, wear};

    fn some() -> Edit {
        let shot = |n: &str| Shot { name: n.into(), at: format!("/tmp/{n}") };
        Edit::begin(Sheet { name: "Snowfall".into(), line: "It snows on Home".into(), category: "Fun".into(), text: "Snow falls behind your tiles, slowly. It rests when the phone does.".into(), shots: vec![shot("phone.png"), shot("phone-2.png")] }, false)
    }
    fn hits(e: &Edit, f: &Typography) -> Vec<Hit> {
        e.page(f).put.iter().filter_map(|q| q.hit).collect()
    }

    #[test]
    fn five_things_are_yours_and_each_stands_where_it_is_drawn() {
        let _look = hold_worn();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let f = Typography::load();
        let mut e = some();
        assert_eq!(hits(&e, &f), [Hit::Away(0), Hit::Away(1), Hit::More, Hit::Field(NAME), Hit::Field(LINE), Hit::Field(KIND), Hit::Field(TEXT)]);
        let page = e.page(&f);
        let tops: Vec<(f32, f32)> = page.put.iter().filter(|q| matches!(q.hit, Some(Hit::Field(_)))).map(|q| (q.y.round(), q.h)).collect();
        assert_eq!(tops, [(301.0, 80.0), (385.0, 80.0), (469.0, 80.0), (553.0, 100.0)], "as high as any row, and 20 a line more");
        assert_eq!(page.hit(180.0, 340.0, 0.0, Hit::Back), Some((Hit::Field(NAME), true)));
        assert_eq!(page.hit(93.0, 109.0, 0.0, Hit::Back), Some((Hit::Away(0), true)));
        // a system has no category
        e = Edit::begin(e.sheet.clone(), true);
        assert!(!hits(&e, &f).contains(&Hit::Field(KIND)));
    }

    #[test]
    fn the_category_opens_in_its_own_tile_and_closes_with_the_choice() {
        let _look = hold_worn();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let f = Typography::load();
        let mut e = some();
        e.open(Some(KIND));
        assert!(!e.typing() && e.keyboard.is_none(), "nothing is written there");
        let page = e.page(&f);
        let tile = page.put.iter().find(|q| q.hit == Some(Hit::Field(KIND))).unwrap();
        assert_eq!((tile.y.round(), tile.h), (469.0, 154.0), "two lines of them, with room over and under them");
        let other = page.put.iter().find(|q| q.hit == Some(Hit::Kind(4))).unwrap();
        assert_eq!(page.hit(other.x + 5.0, other.y + 5.0, 0.0, Hit::Back), Some((Hit::Kind(4), true)));
        e.choose(4);
        assert_eq!((e.sheet.category.as_str(), e.on), ("Other", None));
    }

    #[test]
    fn a_field_takes_as_many_letters_as_the_page_has_room_for() {
        let mut e = some();
        e.open(Some(NAME));
        assert!(e.typing());
        for _ in 0..40 {
            e.key(Key::Char('w'));
        }
        assert_eq!(e.sheet.name.chars().count(), 24);
        for _ in 0..30 {
            e.key(Key::Back);
        }
        assert!(e.sheet.name.is_empty() && !e.sheet.whole(), "a page without a name cannot be kept");
        e.key(Key::Go);
        assert_eq!(e.on, Some(LINE));
        e.key(Key::Go);
        assert_eq!(e.on, Some(TEXT), "the category is chosen, not written");
        e.key(Key::Go);
        assert_eq!((e.on, e.typing()), (None, false));
        e.sheet.name = "  Two   words ".into();
        assert_eq!(e.sheet.tidy().name, "Two words");
    }

    #[test]
    fn a_picture_can_be_added_and_taken_away_but_never_the_last() {
        let _look = hold_worn();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let f = Typography::load();
        let mut e = some();
        e.taking = Some("Music".into());
        assert!(!hits(&e, &f).contains(&Hit::More), "one at a time");
        e.came(Shot { name: "shot-7.png".into(), at: "/tmp/7".into() });
        assert_eq!((e.sheet.shots.len(), e.taking.is_none(), hits(&e, &f).contains(&Hit::More)), (3, true, false), "three are enough");
        e.came(Shot { name: "shot-8.png".into(), at: "/tmp/8".into() });
        assert_eq!(e.sheet.shots.len(), 3);
        e.away(0);
        e.away(0);
        assert_eq!(e.sheet.shots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["shot-7.png"]);
        assert!(!hits(&e, &f).iter().any(|h| matches!(h, Hit::Away(_))), "no cross on the last one");
        e.away(0);
        assert_eq!(e.sheet.shots.len(), 1);
    }

    #[test]
    fn what_is_written_stays_over_the_keyboard() {
        let _look = hold_worn();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let f = Typography::load();
        let mut e = some();
        e.open(Some(NAME));
        assert_eq!(e.reach(&f, 0.0), 0.0, "the name is in sight already");
        e.sheet.text = "Snow falls behind your tiles, slowly. ".repeat(9);
        e.open(Some(TEXT));
        let off = e.reach(&f, 0.0);
        let page = e.page(&f);
        let put = page.put.iter().find(|q| q.hit == Some(Hit::Field(TEXT))).unwrap();
        assert!(off > 0.0 && put.y + put.h - off <= page.view, "its last line: {} of {}", put.y + put.h - off, page.view);
    }
}
