//! The Recorder in the phone's own look (Studio), made of the parts every application has (violet::faceplate::kit; the distances: faceplate/studio.rs).
//!
//! - **The recordings**: how long all of them are as the figure, a search, each as a row (its name and its day, how long it is under them), Record at the foot. A row pushed to the left goes
//!   under the edge of the glass (faceplate/taken.rs). What was deleted has a row of its own under them.
//! - **While it records**, and **a recording**: its name and a line in the head, the sound on its way under a fixed line, the time as the figure, one row of keys at the foot. What else can be done with
//!   a recording comes out of the round key at its right.
//! - **What is asked** stands in the box of every question of the phone; a new name is typed in one over the keyboard; what is said comes out of the phone's top edge.
//!
//! (Until 27 December only the first page was drawn so. The others had keys 81 high, a menu with lines, boxes that lay loose on a dark page, and notices that dropped onto the name.)
use super::*;
use violet::{
    faceplate::{ask::{Ask, Said}, kit as page, pours::{Pour, Shape}, slider::{self, Slider}, studio as st, touch::Pressed},
    shop::parts::{self as p, Look, Says},
    top, Color,
};

/// Studio is the design in use.
pub fn on() -> bool {
    st::on()
}

const FIELD_TOP: f32 = st::FIGURE_END;
const ROWS_TOP: f32 = FIELD_TOP + st::SEARCH_H + st::UNDER;
/// What was deleted: a line that says how long it stays, then its rows.
const GONE_TOP: f32 = st::BELOW + page::UNDER_NAME;
const KEY_TOP: f32 = page::FOOT_KEY[1];
/// The strip of all of a recording while it is cut, its handles, and the times under it.
pub const STRIP: [f32; 3] = [st::COLUMN, 48.0, page::LINE_END - st::COLUMN];
const TIMES: f32 = 20.0;
/// The menu, under the key it comes out of.
const MENU_TOP: f32 = st::HEAD_END + 8.0;
const MENU: [&str; 5] = ["Rename", "Trim", "Speed and sound", "Duplicate", "Delete"];

/// The time recorded, minutes and seconds of two figures each (os/pane.js `mmss`).
pub fn mmss(seconds: f32) -> String {
    let s = seconds.max(0.0).round() as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}
/// What the figure counts.
pub fn counts(n: usize) -> String {
    match n {
        0 => "nothing recorded yet".into(),
        1 => "in 1 recording".into(),
        n => format!("in {n} recordings"),
    }
}

/// Where the sound and the time under it stand between the head and the keys.
pub fn stage(trimming: bool) -> Stage {
    let deck = if trimming { page::FOOT_UPPER } else { KEY_TOP };
    let times = deck - 24.0 - TIMES;
    let strip = times - 8.0 - STRIP[1];
    let clock = if trimming { strip - 16.0 - 64.0 } else { deck - st::APART - 64.0 };
    let (top, foot) = (st::BELOW, clock - 24.0);
    let height = (foot - top).min(364.0);
    Stage { wave: top + (foot - top - height) / 2.0, height, clock, overview: trimming.then_some(strip) }
}
pub fn clock_style() -> fp::Style {
    p::thin(64.0, 64.0)
}

/// One of the boxes that come up from the foot: its top at rest and its height.
struct Card {
    top: f32,
    h: f32,
}
/// The box with the speed and the two switches: its name, the slider, two rows, its keys; 8 in from the box, 20 between what belongs together.
const LOUD_ROWS: f32 = 70.0 + slider::ROW.h + st::GAP;
const LOUD: [f32; 4] = [70.0, LOUD_ROWS, LOUD_ROWS + st::ROW_H + st::GAP, LOUD_ROWS + 2.0 * st::ROW_H + st::GAP + 20.0];
const LOUD_H: f32 = LOUD[3] + st::KEY_H + st::POP_IN;
const IN_CARD: f32 = st::POP_IN + st::POP_IN;
const CARD_W: f32 = 360.0 - 2.0 * IN_CARD;
/// Where the field for a name begins, and how wide it is.
pub const NAME_AT: (f32, f32) = (IN_CARD, CARD_W);
/// The box with the field for a name.
pub const NAME_FIELD: f32 = 70.0;
const NAME_H: f32 = NAME_FIELD + st::SEARCH_H + st::POP_IN;

/// The slider for the speed: from half as fast to twice, a quarter each step.
pub fn speeds() -> Slider {
    Slider::new(slider::ROW, CARD_W, 6, 0.0)
}
fn speed_of(level: f32) -> f32 {
    0.5 + (level * 6.0).round() / 4.0
}

/// The signs of the menu, 20 across.
fn sign(cv: &mut Canvas, n: usize, x: f32, y: f32, ink: Color) {
    match n {
        0 => fp::icon(cv, "edit", x, y, 20.0, ink),
        1 => fp::icon(cv, "expand", x, y, 20.0, ink),
        2 => fp::icon(cv, "sliders", x, y, 20.0, ink),
        3 => fp::icon(cv, "copy", x, y, 20.0, ink),
        _ => p::icon(cv, "bin", x, y, 20.0, 1.6, ink),
    }
}

impl Recorder {
    /// How a key stands under the finger, as every key of the phone.
    fn stands(&self, hit: Hit) -> Pressed {
        Pressed { tone: self.tone(hit), grow: self.travel(hit) / press::TRAVEL }
    }

    /// What there is to say comes out of the phone's top edge.
    pub fn s_say(&self, heading: &str, message: &str) {
        top::say("recorder", &top::Say::note(heading, message).sign("app:recorder"));
    }

    pub fn s_window(&self) -> (f32, f32) {
        match self.page {
            Page::Deleted => (GONE_TOP, if self.deleted_count() > 0 { KEY_TOP - st::GAP } else { H }),
            // (the key stays at the foot, and the keyboard of the search comes up over it)
            _ => (ROWS_TOP, (KEY_TOP - st::GAP).min(H - violet::keyboard::HEIGHT * self.lifted())),
        }
    }
    pub fn s_field(&self) -> f32 {
        FIELD_TOP
    }

    /// Lay the page's own ground and what is on it.
    pub fn s_page(&self, cv: &mut Canvas, k: &Kit) {
        cv.in_the_dark(fp::look::exchanged());
        match self.page {
            Page::Library => self.s_library(cv, k),
            Page::Deleted => self.s_deleted(cv, k),
            Page::Live => self.s_live(cv, k),
            Page::Detail => self.s_detail(cv, k),
        }
    }

    /// The words of a row, fitted once for as long as the recording stays (perf-12): its name, its day, how long it is.
    fn s_words(&self, k: &Kit, index: usize) -> (String, String, String) {
        let (f, clip) = (&k.f, &self.book.clips[index]);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&clip.title, clip.created, clip.duration().to_bits(), "studio").hash(&mut h);
        let print = h.finish();
        let mut words = self.bar_words.borrow_mut();
        if words.len() <= index {
            words.resize_with(self.book.clips.len().max(index + 1), || (0, String::new(), String::new(), String::new()));
        }
        let kept = &mut words[index];
        if kept.0 != print || print == 0 {
            let date = day(clip.created);
            let room = page::LINE_END - st::COLUMN - st::BESIDE - f.width(p::body(), &date);
            *kept = (print, f.fit(p::body(), &clip.title, room), date, short(clip.duration()));
        }
        (kept.1.clone(), kept.2.clone(), kept.3.clone())
    }

    fn s_library(&self, cv: &mut Canvas, k: &Kit) {
        let f = &k.f;
        // (on whole device pixels, its words moved with it)
        let off = fp::snap(self.scroll.offset());
        let (top, bottom) = self.s_window();
        let up = violet::keyboard::HEIGHT * self.lifted();
        // what scrolls goes softly out of sight under the time, and over Record or the keyboard
        let (bar, low) = (KEY_TOP.min(H - up), if up > 0.0 { H - up } else { H });
        let left = (self.layout(k).2 - (bottom - top)).max(0.0) - off;
        let soft = fp::edges::Page::new().head(fp::edges::TIME, off).foot_to(bar, low, left).under(cv);
        st::page(cv);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, 0.0, W, low)));
        let (count, deleted, _) = self.layout(k);
        let origin = top - off;
        self.swipe.between(fp::edges::TIME, bottom);
        self.swipe.scrolled(off);
        cv.shifted(-fp::px(off), |cv| {
            let all = self.list(false);
            page::name(cv, f, "Recorder", 0.0, st::NAME_TOP - off);
            page::figure(cv, f, [&mmss(all.iter().map(|&i| self.book.clips[i].duration()).sum()), ""], &counts(all.len()), 0.0, st::BELOW - off);
            page::field(cv, f, [st::EDGE, FIELD_TOP - off, page::W], "search", "Search recordings", &self.search, if self.typing { page::Writes::Field } else { page::Writes::NO });
            // (the words that say so come as the last one goes)
            let there = match &self.shown_ref()[..] { [] => 1.0, [one] => self.swipe.clears(*one), _ => 0.0 };
            if there > 0.0 {
                page::empty_comes(cv, f, if self.searching() { "Nothing found" } else { "No recordings yet" }, 0.0, origin, there);
            }
            // only the rows in what is drawn now
            let (shown, seen) = (self.shown_ref(), cv.clip());
            for (n, &i) in shown.iter().enumerate() {
                let y = origin + self.bar_top(n);
                let place = [st::EDGE, y, page::W, st::ROW_H];
                if self.swipe.row(i, page::place(place), self.pitch()).0 && page::place(place).touches(seen) {
                    let (title, date, time) = self.s_words(k, i);
                    // (what has come up has its words with it)
                    cv.shifted(-fp::px(self.up(n)), |cv| {
                        page::tile(cv, place, st::pressed_fill(st::TILE, st::PRESSED, self.tone(Hit::Bar(i))));
                        page::lines(cv, f, [y, st::ROW_H], st::COLUMN, page::W, &[(&title, p::INK), (&time, p::SOFT_TILE)]);
                        f.label_end(cv, p::body(), &date, page::LINE_END, y + 20.0, p::SOFT_TILE);
                    });
                }
            }
            cv.set_shift_y(-fp::px(off) - fp::px(self.up(count)));
            if let Some(at) = deleted {
                let y = origin + at;
                page::tile(cv, [st::EDGE, y, page::W, st::LINE_H], st::pressed_fill(st::TILE, st::PRESSED, self.tone(Hit::Deleted)));
                page::lines(cv, f, [y, st::LINE_H], st::COLUMN, 220.0, &[("Recently deleted", p::INK)]);
                f.label_end(cv, p::body(), &self.deleted_count().to_string(), page::LINE_END, y + 22.0, p::SOFT_TILE);
            }
        });
        self.swipe.draw(cv);
        cv.set_clip(clip);
        soft.lay(cv);
        self.swipe.edge(cv);
        if up < H - KEY_TOP {
            page::key(cv, f, page::FOOT_KEY, "Record", Look::DARK, self.stands(Hit::Record), |cv, x, y, side, ink| {
                cv.circle((x + side / 2.0) * fp::SCALE, (y + side / 2.0) * fp::SCALE, 6.5 * fp::SCALE, ink);
            });
        }
    }

    fn s_deleted(&self, cv: &mut Canvas, k: &Kit) {
        let f = &k.f;
        let off = fp::snap(self.scroll.offset());
        let list = self.list(true);
        let edges = fp::edges::Page::new().head(st::HEAD_END, off);
        let soft = if list.is_empty() { edges } else { edges.foot(KEY_TOP, self.most_scroll(k) - off) }.under(cv);
        st::page(cv);
        cv.shifted(-fp::px(off), |cv| {
            page::name(cv, f, "Recently deleted", 0.0, st::NAME_TOP - off);
            if list.is_empty() {
                return page::empty(cv, f, "Nothing here", 0.0, st::BELOW - off);
            }
            page::group(cv, f, "Kept until you delete them", 0.0, st::BELOW - off);
            for (n, &i) in list.iter().enumerate() {
                let (y, clip) = (GONE_TOP - off + n as f32 * (st::ROW_H + st::GAP), &self.book.clips[i]);
                page::tile(cv, [st::EDGE, y, page::W, st::ROW_H], st::TILE);
                // each ends in a key that brings it back
                let right = page::RIGHT - st::END;
                let w = p::pill(cv, f, right, y + st::END, "Put back", self.stands(Hit::Recover(i)));
                page::lines(cv, f, [y, st::ROW_H], st::COLUMN, right - w - st::BESIDE - st::COLUMN, &[(&clip.title, p::INK), (&format!("{}, {}", day(clip.created), short(clip.duration())), p::SOFT_TILE)]);
            }
        });
        soft.lay(cv);
        page::head_key(cv, page::KEY_LEFT, "left", self.stands(Hit::Back));
        if !list.is_empty() {
            p::key(cv, f, page::FOOT_KEY, st::FOOT_CORNER, &Says::word("Delete all"), Look::LIGHT, self.stands(Hit::Erase), 0.0);
        }
    }

    fn s_live(&self, cv: &mut Canvas, k: &Kit) {
        st::page(cv);
        page::name_and_line(cv, &k.f, &format!("Recording {}", self.book.next), if self.paused { "Paused" } else { "Today" }, st::NAME_TOP);
        self.s_sound(cv, k);
        let key = |cv: &mut Canvas, n: usize, word: &str, look, hit| p::key(cv, &k.f, page::half(n), st::FOOT_CORNER, &Says::word(word), look, self.stands(hit), 0.0);
        key(cv, 0, if self.paused { "Go on" } else { "Pause" }, Look::LIGHT, Hit::Pause);
        key(cv, 1, "Done", Look::DARK, Hit::Finish);
    }

    /// The sound where the clock locked to the frames has it (perf-5), and the time.
    fn s_sound(&self, cv: &mut Canvas, k: &Kit) {
        let (stage, t) = (self.stage(), self.wave_t);
        wave(cv, k, &self.levels, t, stage.wave, stage.height);
        self.clock(cv, k, (f64::from(t) * RATE as f64).round() as usize, stage.clock);
    }

    fn s_detail(&self, cv: &mut Canvas, k: &Kit) {
        let (f, r, t) = (&k.f, &self.book.clips[self.index], self.wave_t);
        st::page(cv);
        page::name_and_line(cv, f, &r.title, &format!("{}, {}", day(r.created), short(r.duration())), st::NAME_TOP);
        page::head_key(cv, page::KEY_LEFT, "left", self.stands(Hit::Back));
        self.s_sound(cv, k);
        let playing = self.player.is_some();
        let glyph = if playing { "pause" } else { "play" };
        let play = |cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color| fp::icon(cv, glyph, x, y, side, ink);
        let (Some(y), Some((a, b))) = (self.stage().overview, self.trim) else {
            // what else can be done with it
            self.s_more(cv);
            self.menu_wide.set(page::menu::width(f, MENU.into_iter()));
            return page::key(cv, f, page::FOOT_KEY, if playing { "Pause" } else { "Play" }, Look::DARK, self.stands(Hit::Play), play);
        };
        let [x, h, w] = STRIP;
        let seconds = |n: usize| n as f32 / RATE as f32;
        overview(cv, &self.levels, r.duration(), t, Some((seconds(a), seconds(b))), x, y, w);
        for at in [a, b] {
            let hx = x + w * at as f32 / self.pcm.len().max(1) as f32;
            cv.round_rect(fp::bounds(hx - 6.0, y, 12.0, h), 6.0 * fp::SCALE, st::KEY);
        }
        // (each time under its handle, and never into the other)
        let says = [a, b].map(|at| short(seconds(at)));
        let wide = [&says[0], &says[1]].map(|s| f.width(p::body(), s));
        let mut left = [a, b].map(|at| x + w * at as f32 / self.pcm.len().max(1) as f32);
        left[0] = (left[0] - wide[0] / 2.0).clamp(x, x + w - wide[0] - 8.0 - wide[1]);
        left[1] = (left[1] - wide[1] / 2.0).clamp(left[0] + wide[0] + 8.0, x + w - wide[1]);
        for n in 0..2 {
            f.label(cv, p::body(), &says[n], fp::snap(left[n]), y + h + 8.0, p::SOFT);
        }
        page::key(cv, f, [page::FOOT_KEY[0], page::FOOT_UPPER, page::FOOT_KEY[2]], if playing { "Pause" } else { "Play what stays" }, Look::LIGHT, self.stands(Hit::Play), play);
        p::key(cv, f, page::half(0), st::FOOT_CORNER, &Says::word("Cancel"), Look::LIGHT, self.stands(Hit::CancelTrim), 0.0);
        p::key(cv, f, page::half(1), st::FOOT_CORNER, &Says::word("Trim"), Look::DARK, self.stands(Hit::ApplyTrim), 0.0);
    }

    // ------------------------------------------------------------ over the page

    /// The menu's frame, and the corner it comes out of.
    pub fn s_menu(&self, k: &Kit) -> (f32, f32, f32, f32) {
        let w = page::menu::width(&k.f, MENU.into_iter());
        (page::KEY_RIGHT + st::HEAD_KEY - w, MENU_TOP, w, page::menu::height(MENU.len()))
    }
    /// One picture further of the menu: it sets off as soon as it is asked for, and turns round wherever it is. True: that is another picture.
    pub fn s_pours(&mut self, now: Instant) -> bool {
        let open = self.sheet == Sheet::More;
        let dt = self.poured.replace(now).map_or(0.0, |was| now.saturating_duration_since(was).as_secs_f32()).min(0.05);
        if open && self.pour.is_none() {
            let (wide, dark) = (self.menu_wide.get().max(200.0), fp::look::exchanged());
            let card = Shape { at: [page::KEY_RIGHT + st::HEAD_KEY - wide, MENU_TOP, wide, page::menu::height(MENU.len())], corner: page::menu::CORNER, tone: page::menu::ground(dark) };
            self.pour = Some(Pour::new(Shape::round([page::KEY_RIGHT, st::HEAD_TOP, st::HEAD_KEY, st::HEAD_KEY], st::TILE), card));
        }
        let Some(pour) = self.pour.as_mut() else { return false };
        if pour.goes() == open {
            if open { pour.opens() } else { pour.closes() }
        }
        let moves = pour.step(dt);
        if pour.gone() {
            self.pour = None;
            return true;
        }
        moves
    }
    /// The menu as far as it is, and its key over that: the sign on it stands where it stands in every picture.
    pub fn s_draw_menu(&self, cv: &mut Canvas, k: &Kit) {
        let Some(pour) = &self.pour else { return };
        let pressed = match self.pressed {
            Some(Hit::Item(i)) if self.sheet == Sheet::More => Some(i),
            _ => None,
        };
        let [x, y, w, _] = pour.card.at;
        let what = pressed.map_or(0, |n| n as u64 + 1) << 1 | u64::from(fp::look::exchanged());
        pour.toned(st::pressed_fill(st::TILE, st::CHOSEN, self.stands(Hit::More).tone), pour.card.tone).draw(cv, [0, 0], what, |cv, dx, dy| {
            cv.shifted(dy, |cv| page::menu::rows(cv, &k.f, [x + dx as f32 / fp::SCALE, y + dy as f32 / fp::SCALE, w], &MENU, pressed, sign));
        });
        self.s_more(cv);
    }
    /// The key with three dots.
    fn s_more(&self, cv: &mut Canvas) {
        let stands = self.stands(Hit::More);
        page::head_key(cv, page::KEY_RIGHT, "", stands);
        for n in [-1.0, 0.0, 1.0] {
            cv.circle((page::KEY_RIGHT + 22.0 + 6.5 * n * stands.scale(44.0, 44.0)) * fp::SCALE, 66.0 * fp::SCALE, 1.7 * fp::SCALE, p::INK);
        }
    }

    /// The phone's box that asks, over the page as it stands: before a recording is cut, and before what was deleted is gone for good.
    pub fn s_ask(&mut self, k: &Kit) {
        let (f, dark) = (&k.f, fp::look::dark());
        let ask = if self.sheet == Sheet::Trim {
            let (a, b) = self.trim.unwrap_or((0, self.pcm.len()));
            let at = |n: usize| short(n as f32 / RATE as f32);
            Ask::new(f, dark, "Trim this recording?", &format!("{} to {} stay. The rest is gone for good.", at(a), at(b)), "Cancel", "Trim").also(f, "Save as a new recording")
        } else {
            let n = self.deleted_count();
            let what = if n == 1 { "It is".to_string() } else { format!("All {n} are") };
            Ask::new(f, dark, "Delete for good?", &format!("{what} erased from this phone and cannot be had back."), "Keep", "Delete")
        };
        self.ask = Some((std::mem::replace(&mut self.sheet, Sheet::None), ask));
        self.asks = true;
    }
    /// A finger while something is asked: it is the box's.
    pub fn s_answer(&mut self, kind: u16, x: f32, y: f32, t_us: u64) {
        let Some((what, ask)) = &mut self.ask else { return };
        self.asks = true;
        let what = *what;
        let n = match ask.touch(kind, x, y, t_us) {
            Some(Said::Yes) => 1,
            Some(Said::Also) => 2,
            _ => return,
        };
        // (what is under the box is as it was until that goes)
        self.sheet = what;
        self.choose(n);
        self.sheet = Sheet::None;
    }

    fn s_card(&self, sheet: Sheet) -> Card {
        let (h, foot) = match sheet {
            Sheet::Options => (LOUD_H, H),
            _ => (NAME_H, violet::keyboard::TOP as f32 / fp::SCALE),
        };
        Card { top: foot - st::POP_IN - h, h }
    }
    /// Where it stands.
    pub fn s_sheet_place(&self, sheet: Sheet) -> [f32; 4] {
        let card = self.s_card(sheet);
        [st::POP_IN, card.top, W - 2.0 * st::POP_IN, card.h]
    }
    /// The top of the box that is asked for, and how far it goes to be out of sight.
    pub fn s_sheet_top(&self, sheet: Sheet) -> f32 {
        self.s_card(sheet).top
    }

    /// A box on its way: `share` of it still to come.
    pub fn s_sheet(&self, cv: &mut Canvas, k: &Kit, sheet: Sheet, share: f32) {
        let f = &k.f;
        let card = self.s_card(sheet);
        let way = fp::snap(share * (H - card.top));
        let y = card.top + way;
        cv.above(|cv| {
            cv.shifted(fp::px(way), |cv| {
                st::soft(cv, st::POP_IN, y, W - 2.0 * st::POP_IN, card.h, st::POP_CORNER, st::GROUND);
                p::mid(cv, f, p::title(), if sheet == Sheet::Rename { "Name" } else { "Speed and sound" }, 180.0, y + 28.0, p::INK);
                if sheet == Sheet::Rename {
                    return page::field(cv, f, [IN_CARD, y + NAME_FIELD, CARD_W], "", "Name", &self.name, if self.sheet == sheet { page::Writes::Field } else { page::Writes::NO });
                }
                let r = &self.book.clips[self.index];
                self.speed.draw(cv, f, IN_CARD, y + LOUD[0], &slider::PAGE, slider::Head::Name("Speed"), &format!("{}\u{d7}", speed_of(self.speed.level())));
                for (n, (name, line)) in [("Skip silence", "Jumps over the pauses"), ("Clearer", "Less rumble, a louder voice")].into_iter().enumerate() {
                    let top = y + LOUD[1 + n];
                    st::soft(cv, IN_CARD, top, CARD_W, st::ROW_H, st::POP_KEY_CORNER, st::pressed_fill(st::TILE, st::PRESSED, self.tone(Hit::Row(n))));
                    page::lines(cv, f, [top, st::ROW_H], IN_CARD + st::IN, 200.0, &[(name, p::INK), (line, p::SOFT_TILE)]);
                    page::switch(cv, IN_CARD + CARD_W - st::IN, top + st::ROW_H / 2.0, self.switches[n].value, self.tone(Hit::Row(n)));
                }
                let plain = r.speed == 1.0 && !r.skip && !r.enhance;
                let w = (CARD_W - st::KEYS_APART) / 2.0;
                for (n, (word, look)) in [(2usize, ("Reset", if plain { Look::OFF } else { Look::LIGHT })), (3, ("Done", Look::DARK))] {
                    let x = IN_CARD + (n - 2) as f32 * (w + st::KEYS_APART);
                    p::key(cv, f, [x, y + LOUD[3], w], st::POP_KEY_CORNER, &Says::word(word), look, self.stands(Hit::Part(n)), 0.0);
                }
            });
        });
    }

    /// What is under a finger while one of them is there. (Outside: beside it.)
    fn s_sheet_hit(&self, x: f32, y: f32) -> Option<Hit> {
        let card = self.s_card(self.sheet);
        if y < card.top || y >= card.top + card.h || !(st::POP_IN..W - st::POP_IN).contains(&x) {
            return Some(Hit::Outside);
        }
        match self.sheet {
            Sheet::Options => {
                let at = y - card.top;
                let w = CARD_W / 2.0;
                [(1, st::ROW_H, Hit::Row(0)), (2, st::ROW_H, Hit::Row(1)), (3, st::KEY_H, Hit::Part(if x < IN_CARD + w { 2 } else { 3 }))].into_iter().find(|(n, h, _)| (LOUD[*n]..LOUD[*n] + h).contains(&at)).map(|t| t.2)
            }
            _ => None,
        }
    }
    /// Whether a finger that comes down here takes the slider of the speed.
    pub fn s_on_speed(&self, y: f32) -> bool {
        let top = self.s_card(Sheet::Options).top + LOUD[0];
        self.sheet == Sheet::Options && (top..top + slider::ROW.h).contains(&y)
    }
    /// The slider under a finger: where it comes down, goes, and is let go of.
    pub fn s_speed(&mut self, x: f32, kind: SpeedTouch) {
        let x = x - IN_CARD;
        match kind {
            SpeedTouch::Down => self.speed.down(x),
            SpeedTouch::Begins(from) => self.speed.begins(from - IN_CARD),
            SpeedTouch::Goes => drop(self.speed.pull(x).map(fp::feel::haptic)),
            SpeedTouch::Up(speed) => drop(self.speed.up(speed).map(fp::feel::haptic)),
            SpeedTouch::Tap => drop(self.speed.tap(x).map(fp::feel::haptic)),
        }
        let speed = speed_of(self.speed.level());
        let r = &mut self.book.clips[self.index];
        if r.speed != speed {
            r.speed = speed;
            if self.player.take().is_some() {
                self.play()
            }
        }
    }
    /// The slider and the switches go to where the recording has them.
    pub fn s_settle(&mut self, dt: f32) -> bool {
        let Some(r) = self.book.clips.get(self.index).filter(|_| self.drawn == Sheet::Options || self.sheet == Sheet::Options) else { return false };
        if !self.speed.held() {
            self.speed.set((r.speed - 0.5) / 1.5);
        }
        let still = fp::look().is("reduce", "on");
        let mut moves = self.speed.moving();
        if moves {
            self.speed.step(dt, still).map(fp::feel::haptic);
        }
        for (m, on) in self.switches.iter_mut().zip([r.skip, r.enhance]) {
            let to = f32::from(u8::from(on));
            if m.target != to {
                m.aim(to);
            }
            if m.moving() {
                m.step(if still { 1.0 } else { dt }, &fp::tokens::spring::MOVE, 0.004);
                moves = true;
            }
        }
        moves
    }
    /// The box is about to come: everything in it stands where it is.
    pub fn s_options(&mut self) {
        let r = &self.book.clips[self.index];
        self.speed.put((r.speed - 0.5) / 1.5);
        self.switches = [r.skip, r.enhance].map(|on| fp::spring::Motion::at(f32::from(u8::from(on))));
    }

    // ------------------------------------------------------------ what is under a point

    pub fn s_hit(&self, k: &Kit, x: f32, y: f32) -> Option<Hit> {
        match self.sheet {
            Sheet::None => {}
            Sheet::More => {
                let (mx, my, mw, _) = self.s_menu(k);
                return Some(page::menu::at([mx, my, mw], MENU.len(), x, y).map_or(Hit::Outside, Hit::Item));
            }
            _ => return self.s_sheet_hit(x, y),
        }
        let across = (st::EDGE..W - st::EDGE).contains(&x);
        let (top, bottom) = self.s_window();
        let at = y - top + self.scroll.offset();
        match self.page {
            Page::Library => {
                if page::on_key(page::FOOT_KEY, x, y) {
                    return Some(Hit::Record);
                }
                let field = FIELD_TOP - fp::snap(self.scroll.offset());
                if across && (field..field + st::SEARCH_H).contains(&y) {
                    return Some(if !self.search.is_empty() && page::clears(st::EDGE, page::W, x) { Hit::Clear } else { Hit::Search });
                }
                if !across || y >= bottom {
                    return None;
                }
                let (tops, deleted, _) = self.place(k);
                if let Some(row) = tops.iter().position(|t| (*t..t + st::ROW_H).contains(&at)) {
                    return self.shown().get(row).map(|&i| Hit::Bar(i));
                }
                deleted.filter(|t| (*t..t + st::LINE_H).contains(&at)).map(|_| Hit::Deleted)
            }
            Page::Deleted => {
                if page::head_hit(page::KEY_LEFT, x, y) {
                    return Some(Hit::Back);
                }
                let list = self.list(true);
                if !list.is_empty() && page::on_key(page::FOOT_KEY, x, y) {
                    return Some(Hit::Erase);
                }
                if y >= bottom || at < 0.0 {
                    return None;
                }
                // (the pill, and all there is beside it)
                let (n, within) = ((at / (st::ROW_H + st::GAP)) as usize, at % (st::ROW_H + st::GAP) < st::ROW_H);
                let from = page::RIGHT - st::END - p::pill_width(&k.f, "Put back") - 12.0;
                list.get(n).filter(|_| within && x >= from).map(|&i| Hit::Recover(i))
            }
            Page::Live => [(0, Hit::Pause), (1, Hit::Finish)].into_iter().find(|(n, _)| page::on_key(page::half(*n), x, y)).map(|h| h.1),
            Page::Detail => {
                if page::head_hit(page::KEY_LEFT, x, y) {
                    return Some(Hit::Back);
                }
                if self.trim.is_none() {
                    return if page::head_hit(page::KEY_RIGHT, x, y) { Some(Hit::More) } else { page::on_key(page::FOOT_KEY, x, y).then_some(Hit::Play) };
                }
                if page::on_key([page::FOOT_KEY[0], page::FOOT_UPPER, page::FOOT_KEY[2]], x, y) {
                    return Some(Hit::Play);
                }
                [(0, Hit::CancelTrim), (1, Hit::ApplyTrim)].into_iter().find(|(n, _)| page::on_key(page::half(*n), x, y)).map(|h| h.1)
            }
        }
    }
}

/// What a finger does with the slider of the speed.
#[derive(Clone, Copy)]
pub enum SpeedTouch {
    Down,
    /// It goes along it, from there on.
    Begins(f32),
    Goes,
    Up(f32),
    Tap,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_says_the_time_recorded_and_in_how_many() {
        assert_eq!((mmss(46.0), mmss(0.0), mmss(754.4)), ("00:46".to_string(), "00:00".to_string(), "12:34".to_string()));
        assert_eq!([0, 1, 2].map(counts), ["nothing recorded yet", "in 1 recording", "in 2 recordings"]);
    }

    /// The sound, the time and the keys have room between them, whether a recording is played or cut.
    #[test]
    fn nothing_on_a_recording_s_page_stands_in_the_way_of_something_else() {
        for trimming in [false, true] {
            let s = stage(trimming);
            assert!(s.wave >= st::BELOW && s.wave + s.height + 24.0 <= s.clock + 0.01 && s.height >= 200.0, "{s:?}");
            let foot = s.overview.map_or(s.clock + 64.0, |y| y + STRIP[1] + 8.0 + TIMES);
            assert!(foot + 24.0 <= if trimming { page::FOOT_UPPER } else { KEY_TOP } + 0.01, "{s:?}");
            assert!(s.overview.is_none_or(|y| y >= s.clock + 64.0 + 16.0 - 0.01));
        }
        assert_eq!((speed_of(0.0), speed_of(1.0 / 3.0), speed_of(1.0)), (0.5, 1.0, 2.0));
    }
}
