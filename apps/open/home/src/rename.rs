//! (9 Dec) Rename, by a touch on a tile's name while the tiles can be moved (board.rs; faceplate os/appsheets.js `renameSheet`, reference
//! owner-rename): a white page from the bottom with the keyboard: "Rename <name>" and under it "Its name everywhere on this
//! phone", where every page has its name and a line; the field where a page begins (8 in, 56 high, round, #E8E8E8 while it is typed
//! in, the name 24 in, all of it chosen at first), and at the foot, 24 over the keyboard, Save
//! (black) and Cancel (grey), 63 high, 4 apart. Save (or the keyboard's done) keeps the name in
//! Home's layout (`names`); the tile shows it.
//!
//! What it costs: Home as it stood is kept under it while it rises and falls; at rest a letter
//! redraws the field alone, a key the keys alone, the keyboard its own tray.
use std::time::Instant;

use crate::dress;
use violet::faceplate::{self as fp, spring::Glide, studio as st, Typography};
use violet::keyboard::{Key, Keyboard};
use violet::select::{self, Did, Field};
use violet::{Canvas, Fonts, Rect, H, W};

const SAY: &str = "Its name everywhere on this phone";
/// (os/appsheets.js: `maxlength="24"`)
pub const MAX: usize = 24;
const FIELD_Y: f32 = st::BELOW;
const FIELD_H: f32 = st::SEARCH_H;
const SAVE_Y: f32 = 422.0;
const CANCEL_Y: f32 = 489.0;
const KEY_H: f32 = 63.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Save,
    Cancel,
}

/// What the sheet asks of Home after a touch or a key.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Done {
    Nothing,
    Saved,
    Cancelled,
}

pub struct Rename {
    pub id: String,
    /// its own name (a name equal to it is forgotten)
    pub title: String,
    /// the name shown when it opened
    pub shown: String,
    pub text: String,
    /// the caret, and what is taken of the name: all of it at first (the first letter replaces it)
    pub field: Field,
    pub keyboard: Keyboard,
    pub pressed: Option<Hit>,
    pub y: Glide,
    pub closing: bool,
    /// Home as it stood under it
    pub under: Canvas,
    pub drawn: Instant,
}

fn key(y: f32) -> Rect {
    st::rect(st::EDGE, y, 360.0 - 2.0 * st::EDGE, KEY_H)
}

fn field() -> Rect {
    st::rect(st::EDGE, FIELD_Y, 360.0 - 2.0 * st::EDGE, FIELD_H)
}

impl Rename {
    pub fn open(id: &str, title: &str, shown: &str, under: Canvas, now: Instant) -> Rename {
        let mut y = Glide::at(1.0);
        y.to(0.0, true, 0.0, now);
        let mut keyboard = Keyboard::with_action("done").leading();
        keyboard.show();
        let field = Field::new(MAX);
        field.all();
        Rename {
            id: id.to_string(),
            title: title.to_string(),
            shown: shown.to_string(),
            text: shown.to_string(),
            field,
            keyboard,
            pressed: None,
            y,
            closing: false,
            under,
            drawn: now,
        }
    }

    pub fn close(&mut self, now: Instant) {
        self.closing = true;
        self.pressed = None;
        self.y.to(1.0, false, 0.0, now);
        self.keyboard.hide();
    }

    pub fn moving(&self) -> bool {
        self.y.moving() || self.keyboard.moving()
    }

    pub fn gone(&self) -> bool {
        self.closing && !self.moving()
    }

    /// How far below its place the page is (device px).
    fn drop_px(&self) -> i32 {
        (self.y.value.clamp(0.0, 1.0) * H as f32).round() as i32
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if key(SAVE_Y).contains(x, y) {
            Some(Hit::Save)
        } else if key(CANCEL_Y).contains(x, y) {
            Some(Hit::Cancel)
        } else {
            None
        }
    }

    /// On the keyboard.
    pub fn on_keys(&self, y: i32) -> bool {
        y >= violet::keyboard::TOP
    }

    /// Keys typed: the name changes (the first replaces a name all chosen); done saves.
    pub fn typed(&mut self, keys: Vec<Key>) -> (bool, Done) {
        let mut changed = false;
        for k in keys {
            if self.keyboard.emoji_search_input(k) { changed = true; continue; }
            match k {
                Key::Go => return (changed, Done::Saved),
                k => changed |= self.field.press(&mut self.keyboard, k, &mut self.text, MAX),
            }
        }
        (changed, Done::Nothing)
    }

    /// A finger on the name. Some: it is the name's, and this is to be drawn again for it.
    pub fn name_has(&mut self, kind: u16, x: i32, y: i32) -> Option<Rect> {
        let did = self.field.touch(&mut self.text, kind, x as f32 / fp::SCALE, y as f32 / fp::SCALE)?;
        let keys = if self.pressed.take().is_some() { Self::keys_area() } else { Rect::new(0, 0, 0, 0) };
        Some(if matches!(did, Did::Put { .. }) { keys.union(Self::field_area()) } else { keys })
    }
    /// What of it moves by itself: the name's caret, and what is taken of it.
    pub fn turn(&mut self) -> Option<Rect> {
        let part = self.field.turn(&self.text, &self.keyboard);
        if self.field.took() {
            self.pressed = None;
        }
        part
    }

    /// The area a key typed redraws: the field.
    pub fn field_area() -> Rect {
        field().inset(-2)
    }

    /// The area a key pressed redraws: Save and Cancel.
    pub fn keys_area() -> Rect {
        key(SAVE_Y).union(key(CANCEL_Y))
    }

    /// The keyboard's area.
    pub fn keyboard_area() -> Rect {
        Rect::new(0, violet::keyboard::TOP - fp::px(64.0), W as i32, H as i32)
    }

    /// One frame of it, in `area`: Home as it stood above the page while it rises or falls, the
    /// page, the keyboard.
    pub fn draw(&self, c: &mut Canvas, f: &Typography, fonts: &Fonts, area: Rect) {
        let area = area.intersect(c.bounds());
        if area.is_empty() {
            return;
        }
        c.reset_clip();
        let dy = self.drop_px();
        // Home above the page
        if dy > area.y0 {
            let y1 = dy.min(area.y1);
            for y in area.y0..y1 {
                let row = y as usize * c.w;
                c.px[row + area.x0 as usize..row + area.x1 as usize].copy_from_slice(&self.under.px[row + area.x0 as usize..row + area.x1 as usize]);
            }
        }
        c.set_clip(area);
        self.field.dark(fp::look().settings.dark_appearance());
        self.field.on(dress::t().ground);
        self.field.around(c, f, &self.text, |c| {
            c.fill(Rect::new(0, dy, W as i32, H as i32), dress::t().ground);
            c.shifted(dy, |c| self.page(c, f));
        });
        if self.keyboard.in_view() {
            // (the light dress, #E8E8E8 with white keys, as the reference has it under this sheet:
            // the keyboard's `draw_dark` is that dress in Studio)
            // (Studio: the rename card is white, its keyboard the light one; the dark one is the agent's)
            if violet::faceplate::studio::on() && !fp::look().settings.dark_appearance() { self.keyboard.draw(c, fonts) } else { self.keyboard.draw_dark(c, fonts) }
        }
        c.reset_clip();
    }

    fn page(&self, c: &mut Canvas, f: &Typography) {
        // (text is given where it stands now: `Canvas::shifted`)
        let o = c.shift_y() as f32 / fp::SCALE;
        // (its name and a line under it, as at the head of every page: violet::faceplate::kit `name_and_line`)
        let style = fp::Style { size: 17.0, line: 22.0, tracking_em: -0.005, ..fp::t().title };
        let (say, room) = (st::text_style(), 360.0 - 2.0 * st::COLUMN);
        for (style, words, y, ink) in [(style, format!("Rename {}", self.shown), st::NAME_TOP - 10.0, dress::t().ink), (say, SAY.to_string(), st::NAME_TOP + 12.0, dress::t().soft)] {
            let words = f.fit(style, &words, room);
            f.label(c, style, &words, ((360.0 - f.width(style, &words)) / 2.0).round(), y + o, ink);
        }
        // the field, typed in
        let fr = field();
        c.round_rect(fr.offset(0, c.shift_y()), FIELD_H / 2.0 * fp::SCALE, dress::t().field);
        let (x, ty) = (st::EDGE + 24.0, FIELD_Y + (FIELD_H - 20.0) / 2.0);
        select::words(c, f, say, &self.text, x, ty + o, 360.0 - 2.0 * (st::EDGE + 24.0), dress::t().ink);
        let word = fp::Style { size: 15.0, line: 20.0, tracking_em: -0.0075, ..fp::t().body };
        for (y, hit, label, dark) in [(SAVE_Y, Hit::Save, "Save", true), (CANCEL_Y, Hit::Cancel, "Cancel", false)] {
            let pressed = self.pressed == Some(hit);
            let fill = match (dark, pressed) {
                (true, false) => dress::t().key,
                (true, true) => dress::t().key_pressed,
                (false, false) => dress::t().tile,
                (false, true) => dress::t().pressed,
            };
            c.round_rect(key(y).offset(0, c.shift_y()), st::KEY_RADIUS * fp::SCALE, fill);
            f.label_mid(c, word, label, st::EDGE, 360.0 - st::EDGE, y + 21.5 + o, if dark { dress::t().on_key } else { dress::t().ink });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use violet::{device::{TOUCH_DOWN, TOUCH_UP}, faceplate::look, select::Word};

    /// All of the name is taken at first and the first letter takes its place; then it is a text as any other, and Save and Cancel are keys.
    /// (SELECT_SHOTS=DIR writes what it looks like.)
    #[test]
    fn a_name_is_taken_at_first_and_then_word_by_word() {
        let _held = look::hold_worn();
        for dark in [false, true] {
            look::wear(look::settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", if dark { "dark" } else { "light" })]));
            violet::clip::own("Tide");
            let (f, fonts) = (Typography::load(), Fonts::faceplate());
            let mut r = Rename::open("notes", "Notes", "My good Notes", Canvas::new(W, H), Instant::now() - Duration::from_secs(2));
            r.keyboard.stand();
            r.y.set(0.0);
            let mut c = Canvas::new(W, H);
            let all = c.bounds();
            r.draw(&mut c, &f, &fonts, all);
            let mut runs = |r: &mut Rename, ms: u64, name: &str| {
                let end = Instant::now() + Duration::from_millis(ms);
                while Instant::now() < end {
                    if let Some(part) = r.turn() {
                        r.draw(&mut c, &f, &fonts, part);
                    }
                    std::thread::sleep(Duration::from_millis(8));
                }
                if let (Ok(dir), false) = (std::env::var("SELECT_SHOTS"), name.is_empty()) {
                    let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
                    out.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                    std::fs::write(format!("{dir}/rename-{name}{}.ppm", if dark { "-dark" } else { "" }), out).unwrap();
                }
            };
            runs(&mut r, 300, "all");
            assert_eq!(r.field.taken(&r.text), "My good Notes");
            let tap = |r: &mut Rename, x: f32, y: f32| {
                let (x, y) = ((x * fp::SCALE) as i32, (y * fp::SCALE) as i32);
                r.name_has(TOUCH_DOWN, x, y).is_some() | r.name_has(TOUCH_UP, x, y).is_some()
            };
            // a word of it, put in another
            let (x, y) = (st::EDGE + 24.0 + f.width(st::text_style(), "My ") + 10.0, FIELD_Y + FIELD_H / 2.0);
            tap(&mut r, 340.0, y);
            runs(&mut r, 500, "");
            for _ in 0..2 {
                assert!(tap(&mut r, x, y));
                runs(&mut r, 40, "");
            }
            runs(&mut r, 400, "word");
            assert_eq!(r.field.taken(&r.text), "good");
            let paste = r.field.word_at(Word::Paste).unwrap();
            assert!(tap(&mut r, paste.0, paste.1));
            assert_eq!(r.text, "My Tide Notes");
            assert!(!tap(&mut r, 180.0, SAVE_Y + 30.0) && r.hit(360, ((SAVE_Y + 30.0) * fp::SCALE) as i32) == Some(Hit::Save));
            assert_eq!((r.typed(vec![Key::Go]), r.text.len() <= MAX), ((false, Done::Saved), true));
            // the first letter takes the place of all of it, also before anybody has seen that it is taken
            let mut r = Rename::open("notes", "Notes", "Notes", Canvas::new(W, H), Instant::now());
            assert_eq!((r.typed(vec![Key::Typed('J')]), r.text.as_str()), ((true, Done::Nothing), "J"));
            let mut r = Rename::open("notes", "Notes", "Notes", Canvas::new(W, H), Instant::now());
            assert_eq!((r.typed(vec![Key::Back]), r.text.as_str()), ((true, Done::Nothing), ""));
        }
        look::wear(look::Settings::default());
    }
}
