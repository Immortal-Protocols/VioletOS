//! Chess in the phone's own look (Studio): what stands round the board, what a pawn becomes, and the page with the moves, all of it made of the parts every application has
//! (violet::faceplate::kit). The board and its figures are the game's own (main.rs, pieces.rs).
//!
//! - **The table**: each side is a row, white while it waits and grey while it is to move, with its king, its name and how things stand for it, what it has taken and its time. Under them who the
//!   other side is, and two keys at the foot. (There was a lamp for who is to move: in this look both were black.)
//! - **Moves**: a page that comes from the right and goes back with a finger, as every page on the phone; the games before this one are there as well. A game can be taken along as a code another
//!   phone looks at.
use super::*;
use qrcodegen::{QrCode, QrCodeEcc};
use std::hash::{Hash, Hasher};
use violet::{
    faceplate::{kit, scroll::Scroller, studio as st, touch::Pressed},
    shop::{
        pages::{Pages, Swipe},
        parts::{self as p, Look, Says},
    },
    top,
};

pub fn on() -> bool {
    st::on()
}

// ---------------------------------------------------------------- the table

const SWITCH_TOP: f32 = kit::FOOT_KEY[1] - st::UNDER - st::PLACES_H;
/// The king in a side's row, and its words beside it.
const KING: f32 = 32.0;
const WORDS: f32 = st::COLUMN + KING + st::BESIDE;
/// What a side has taken: each so large, and at most so far from the one before; from where on there is room for them (behind "No move left").
const TOOK: f32 = 16.0;
const TOOK_STEP: f32 = 12.0;
const TOOK_FROM: f32 = WORDS + 80.0;

pub fn table() -> Table {
    let (bar, width) = (st::ROW_H, kit::W);
    let high = 2.0 * (bar + st::GAP) + width;
    // in the middle between the name and who the other side is
    let black = (st::HEAD_END + (SWITCH_TOP - st::BESIDE - st::HEAD_END - high) / 2.0).round();
    let board = black + bar + st::GAP;
    Table { black, board, white: board + width + st::GAP, seats: SWITCH_TOP, new_game: kit::FOOT_KEY[1], bar, cell: width / 8.0, left: st::EDGE, width, seat_h: st::PLACES_H, new_h: st::KEY_H, gap: st::GAP, studio: true }
}

/// How things stand for a side.
fn state(g: &Game, side_id: i8) -> &'static str {
    let mine = g.pos.turn == side_id;
    match (g.over(), g.pos.check(g.pos.turn), mine) {
        (true, true, true) => "Checkmate",
        (true, true, false) => "Wins",
        (true, false, _) => "No move left",
        (false, true, true) => "In check",
        (false, false, true) if g.phone && side_id < 0 => "Thinking",
        (false, _, true) => "To move",
        _ => "Waits",
    }
}

/// How a key stands under the finger, as every key of the phone.
fn stands(g: &Game, target: Target) -> Pressed {
    g.fades.see(g.held);
    g.fades.of(target)
}

fn row(g: &Game, cv: &mut Canvas, f: &Typography, side_id: i8, t: &Table, y: f32) {
    let lit = g.lit[(side_id > 0) as usize].value();
    let fill = blend(st::GROUND, st::TILE, lit);
    kit::tile(cv, [t.left, y, t.width, t.bar], fill);
    let king = if side_id > 0 { b'K' } else { b'k' };
    figure(cv, g.dots, pieces::Set::Bar, king, st::COLUMN + KING / 2.0, y + t.bar / 2.0, KING, 1.0, p::INK, 1.0, fill);
    kit::lines(cv, f, [y, t.bar], WORDS, 100.0, &[(name(g.phone, side_id), p::INK), (state(g, side_id), p::SOFT_TILE)]);
    // at the end the time, and before it what was taken, the heaviest first, and by how much it leads
    let top = y + (t.bar - 20.0) / 2.0;
    let clock = clock_text(g, side_id);
    let wide = f.width(p::body(), "00:00").max(f.width(p::body(), &clock));
    kit::steady_end(cv, f, p::body(), &clock, kit::LINE_END, top, p::INK);
    let mut end = kit::LINE_END - wide - st::UNDER;
    let (took, lead) = took(g, side_id);
    if lead > 0 {
        let says = format!("+{lead}");
        f.label_end(cv, p::body(), &says, end, top, p::SOFT_TILE);
        end -= f.width(p::body(), &says) + 6.0;
    }
    let step = TOOK_STEP.min((end - TOOK_FROM - TOOK) / (took.len().max(2) - 1) as f32);
    let from = end - TOOK - step * took.len().saturating_sub(1) as f32;
    for (i, piece) in took.iter().enumerate() {
        figure(cv, g.dots, pieces::Set::Took, *piece, from + step * i as f32 + TOOK / 2.0, y + t.bar / 2.0, TOOK, 1.0, p::INK, 1.0, fill);
    }
}

pub fn draw(g: &Game, cv: &mut Canvas, f: &Typography) {
    cv.in_the_dark(fp::look::exchanged());
    let t = table();
    st::page(cv);
    kit::name(cv, f, "Chess", 0.0, st::NAME_TOP);
    row(g, cv, f, -1, &t, t.black);
    row(g, cv, f, 1, &t, t.white);
    draw_board(g, cv, &t);
    p::bar(cv, f, kit::FOOT_KEY[0], t.seats, kit::FOOT_KEY[2], &OTHERS, g.seat.value);
    p::key(cv, f, kit::half(0), st::FOOT_CORNER, &Says::word("Moves"), Look::LIGHT, stands(g, Target::History), 0.0);
    p::key(cv, f, kit::half(1), st::FOOT_CORNER, &Says::word("New game"), Look::DARK, stands(g, Target::NewGame), 0.0);
    if g.sheet_shown {
        becomes(g, cv, f);
    }
}

// ---------------------------------------------------------------- what a pawn becomes

const PICK: f32 = 76.0;
const PICK_TOP: f32 = 70.0;
const PAWN_H: f32 = PICK_TOP + PICK + st::POP_IN;
/// So far below its place it is gone.
pub const PAWN_TRAVEL: f32 = PAWN_H + st::POP_IN;

fn pick_at(i: usize, off: f32) -> [f32; 2] {
    [2.0 * st::POP_IN + i as f32 * (PICK + st::KEYS_APART), 800.0 - PAWN_TRAVEL + PICK_TOP + off]
}
fn becomes(g: &Game, cv: &mut Canvas, f: &Typography) {
    let there = (1.0 - g.sheet.value / PAWN_TRAVEL).clamp(0.0, 1.0);
    fp::afar::over(cv, there);
    // (the side that moved is the one whose pawn it is; after the choice the turn has passed)
    let white = g.promotion.map_or(g.pos.turn < 0, |_| g.pos.turn > 0);
    cv.above(|cv| {
        let y = st::pop(cv, PAWN_H, there, st::GROUND);
        p::mid(cv, f, p::title(), "The pawn becomes", 180.0, y + 28.0, p::INK);
        for (i, piece) in BECOMES.iter().enumerate() {
            let [x, _] = pick_at(i, 0.0);
            let (kx, ky, kw, kh) = stands(g, Target::Become(i)).rect(x, y + PICK_TOP, PICK, PICK);
            let fill = st::pressed_fill(st::TILE, st::CHOSEN, stands(g, Target::Become(i)).tone);
            st::soft(cv, kx, ky, kw, kh, st::POP_KEY_CORNER, fill);
            figure(cv, g.dots, pieces::Set::Pick, if white { piece.to_ascii_uppercase() } else { *piece }, x + PICK / 2.0, y + PICK_TOP + PICK / 2.0, size::CONTROL_MD, 1.0, p::INK, 1.0, fill);
        }
    });
}

pub fn hit(g: &Game, x: f32, y: f32) -> Target {
    if g.promotion.is_some() {
        let on = |i: &usize| {
            let [kx, ky] = pick_at(*i, g.sheet.value);
            (kx - 4.0..kx + PICK + 4.0).contains(&x) && (ky - 4.0..ky + PICK + 8.0).contains(&y)
        };
        let beside = y < 800.0 - PAWN_TRAVEL + g.sheet.value;
        return (0..BECOMES.len()).find(on).map_or(if beside { Target::Scrim } else { Target::Nothing }, Target::Become);
    }
    let t = table();
    if let Some(sq) = t.square(x, y) {
        // while the phone thinks the board takes no touch
        return if g.its_turn() { Target::Nothing } else { Target::Board(sq) };
    }
    if (t.seats - 6.0..t.seats + t.seat_h + 6.0).contains(&y) {
        return Target::Other(usize::from(x >= 180.0));
    }
    match (0..2).find(|n| kit::on_key(kit::half(*n), x, y)) {
        Some(0) => Target::History,
        Some(_) => Target::NewGame,
        None => Target::Nothing,
    }
}

// ---------------------------------------------------------------- the moves

const LIST_TOP: f32 = st::BELOW + kit::UNDER_NAME;
const LINE: f32 = 40.0;
const LIST_IN: f32 = 12.0;
const COLUMNS: [f32; 2] = [88.0, 208.0];
const PAGE_END: f32 = 24.0;
/// The box with the code: its words, the code, its key.
const CODE_TOP: f32 = 108.0;
const CODE: f32 = 240.0;
const CODE_H: f32 = CODE_TOP + CODE + 20.0 + st::KEY_H + st::POP_IN;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Back,
    Take,
    Older,
    Newer,
    Done,
    Beside,
}

struct Code {
    qr: QrCode,
    rise: Motion,
    last: Instant,
}

pub struct Moves {
    selected: usize,
    scroll: Scroller,
    down: Option<(f32, f32, bool)>,
    held: Option<Hit>,
    fades: parts::Fading<Hit>,
    code: Option<Code>,
}

fn record_of<'a>(selected: usize, archived: &'a [history::Record], current: &'a history::Record) -> Option<&'a history::Record> {
    archived.get(selected).or_else(|| (!current.plies.is_empty()).then_some(current))
}
fn count(archived: &[history::Record], current: &history::Record) -> usize {
    archived.len() + usize::from(!current.plies.is_empty())
}
/// Which game it is, with whom, and how it ended.
fn about(record: &history::Record, current: bool) -> String {
    let with = match record.black() {
        "Violet" => "with Violet",
        "Friend" => "with a friend",
        _ => "with a friend and Violet",
    };
    let when = if current { "This game".to_string() } else { record.day_said() };
    let ends = match record.result {
        history::ResultMark::Open if current => "",
        history::ResultMark::Open => ", not finished",
        history::ResultMark::White => ", White won",
        history::ResultMark::Black => ", Black won",
        history::ResultMark::Draw => ", a draw",
    };
    format!("{when}, {with}{ends}")
}

impl Moves {
    pub fn new(archived: &[history::Record], current: &history::Record) -> Moves {
        let mut m = Moves { selected: count(archived, current).saturating_sub(1), scroll: Scroller::new(1.0, 0.0), down: None, held: None, fades: parts::Fading::default(), code: None };
        m.fits(archived, current);
        m
    }
    fn view(&self, all: usize) -> f32 {
        if all > 1 { kit::FOOT_KEY[1] - st::GAP } else { 800.0 }
    }
    fn most(&self, archived: &[history::Record], current: &history::Record) -> f32 {
        let lines = record_of(self.selected, archived, current).map_or(0, |r| r.plies.len().div_ceil(2));
        (LIST_TOP + 2.0 * LIST_IN + lines as f32 * LINE + PAGE_END - self.view(count(archived, current))).max(0.0)
    }
    /// Another game, from its first move on.
    fn fits(&mut self, archived: &[history::Record], current: &history::Record) {
        let view = self.view(count(archived, current));
        self.scroll.resize(view, self.most(archived, current));
    }
    pub fn moving(&self) -> bool {
        self.scroll.moving() || self.fades.moving() || self.code.as_ref().is_some_and(|c| c.rise.moving())
    }
    pub fn step(&mut self, now: Instant) {
        if self.scroll.moving() {
            self.scroll.step(now);
        }
        if let Some(c) = &mut self.code {
            let dt = now.saturating_duration_since(c.last).as_secs_f32().min(0.05);
            c.last = now;
            if c.rise.moving() {
                c.rise.step(if fp::look().is("reduce", "on") { 1.0 } else { dt }, &fp::spring::spring(0.32, 1.0), 0.002);
            }
            if !c.rise.moving() && c.rise.value == 0.0 {
                self.code = None;
            }
        }
    }
    fn stands(&self, hit: Hit) -> Pressed {
        self.fades.see(self.held);
        self.fades.of(hit)
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography, archived: &[history::Record], current: &history::Record) {
        cv.in_the_dark(fp::look::exchanged());
        let off = fp::snap(self.scroll.offset());
        let all = count(archived, current);
        let edges = fp::edges::Page::new().head(st::HEAD_END, off);
        let soft = if all > 1 { edges.foot(kit::FOOT_KEY[1], self.most(archived, current) - off) } else { edges }.under(cv);
        st::page(cv);
        let seen = cv.clip();
        let record = record_of(self.selected, archived, current);
        cv.shifted(-fp::px(off), |cv| {
            let Some(record) = record else {
                kit::name(cv, f, "Moves", 0.0, st::NAME_TOP);
                return kit::empty(cv, f, "No moves yet. They are written here as you play.", 0.0, LIST_TOP);
            };
            kit::name_and_line(cv, f, "Moves", &p::short(f, &about(record, self.selected == archived.len()), 228.0), st::NAME_TOP - off);
            for (n, side) in ["White", "Black"].into_iter().enumerate() {
                f.label(cv, p::body(), side, COLUMNS[n], st::BELOW - off, p::SOFT);
            }
            let lines = record.plies.len().div_ceil(2);
            kit::tile(cv, [st::EDGE, LIST_TOP - off, kit::W, lines as f32 * LINE + 2.0 * LIST_IN], st::TILE);
            for (i, pair) in record.plies.chunks(2).enumerate() {
                let y = LIST_TOP + LIST_IN + i as f32 * LINE + 10.0 - off;
                if !fp::bounds(st::EDGE, y, kit::W, 20.0).touches(seen) {
                    continue;
                }
                f.label(cv, p::body(), &(i + 1).to_string(), st::COLUMN, y, p::SOFT_TILE);
                for (n, ply) in pair.iter().enumerate() {
                    f.label(cv, p::body(), &ply.san, COLUMNS[n], y, p::INK);
                }
            }
        });
        soft.lay(cv);
        kit::head_key(cv, kit::KEY_LEFT, "left", self.stands(Hit::Back));
        if record.is_some() {
            kit::head_key(cv, kit::KEY_RIGHT, "put", self.stands(Hit::Take));
        }
        if all > 1 {
            for (n, word, hit, there) in [(0, "Older", Hit::Older, self.selected > 0), (1, "Newer", Hit::Newer, self.selected + 1 < all)] {
                p::key(cv, f, kit::half(n), st::FOOT_CORNER, &Says::word(word), if there { Look::LIGHT } else { Look::OFF }, self.stands(hit), 0.0);
            }
        }
        if let Some(code) = &self.code {
            fp::afar::over(cv, code.rise.value);
            cv.above(|cv| {
                let y = st::pop(cv, CODE_H, code.rise.value, st::GROUND);
                p::mid(cv, f, p::title(), "Take this game along", 180.0, y + 28.0, p::INK);
                for (n, line) in p::balanced(f, "Another phone that looks at this has the whole game as text.", 280.0).iter().enumerate() {
                    p::mid(cv, f, p::body(), line, 180.0, y + 54.0 + 20.0 * n as f32, p::SOFT);
                }
                draw_code(cv, &code.qr, [180.0 - CODE / 2.0, y + CODE_TOP, CODE]);
                p::key(cv, f, [2.0 * st::POP_IN, y + CODE_TOP + CODE + 20.0, 360.0 - 4.0 * st::POP_IN], st::POP_KEY_CORNER, &Says::word("Done"), Look::DARK, self.stands(Hit::Done), 0.0);
            });
        }
    }

    fn hit(&self, x: f32, y: f32, all: usize, some: bool) -> Option<Hit> {
        if self.code.is_some() {
            let top = 800.0 - st::POP_IN - CODE_H;
            return if y < top { Some(Hit::Beside) } else { (y >= top + CODE_TOP + CODE + 12.0).then_some(Hit::Done) };
        }
        if kit::head_hit(kit::KEY_LEFT, x, y) {
            return Some(Hit::Back);
        }
        if some && kit::head_hit(kit::KEY_RIGHT, x, y) {
            return Some(Hit::Take);
        }
        let key = |n: usize| all > 1 && kit::on_key(kit::half(n), x, y);
        if key(0) {
            return (self.selected > 0).then_some(Hit::Older);
        }
        (key(1) && self.selected + 1 < all).then_some(Hit::Newer)
    }

    /// A finger on the page. True: back to the table.
    fn touch(&mut self, kind: u16, x: f32, y: f32, t_us: u64, archived: &[history::Record], current: &history::Record) -> bool {
        let (all, now) = (count(archived, current), Instant::now());
        let some = record_of(self.selected, archived, current).is_some();
        match kind {
            device::TOUCH_DOWN => {
                self.fits(archived, current);
                self.held = self.hit(x, y, all, some);
                let caught = self.code.is_none() && self.scroll.down(y, t_us, now);
                if caught {
                    self.held = None;
                }
                if self.held.is_some_and(|h| h != Hit::Beside) {
                    fp::feel::haptic("press");
                }
                self.down = Some((x, y, caught));
            }
            device::TOUCH_MOVE => {
                let Some((x0, y0, drags)) = self.down else { return false };
                if drags || (y - y0).hypot(x - x0) > tokens::gesture::SLOP {
                    self.down = Some((x0, y0, true));
                    self.held = None;
                    if self.code.is_none() {
                        self.scroll.moved(y, t_us);
                    }
                } else {
                    self.scroll.sample(y, t_us);
                }
            }
            device::TOUCH_UP => {
                let Some((_, _, drags)) = self.down.take() else { return false };
                let held = self.held.take();
                if drags {
                    if self.code.is_none() {
                        self.scroll.up(t_us, now);
                    }
                    return false;
                }
                self.scroll.cancel(now);
                let Some(hit) = held.filter(|h| self.hit(x, y, all, some) == Some(*h)) else { return false };
                match hit {
                    Hit::Back => return true,
                    Hit::Older | Hit::Newer => {
                        fp::feel::haptic("tick");
                        self.selected = if hit == Hit::Older { self.selected - 1 } else { self.selected + 1 };
                        self.scroll.set(0.0);
                        self.fits(archived, current);
                    }
                    Hit::Take => self.take(record_of(self.selected, archived, current)),
                    Hit::Done | Hit::Beside => {
                        if let Some(c) = &mut self.code {
                            c.last = violet::frame::time();
                            c.rise.aim(0.0);
                        }
                    }
                }
            }
            _ => {}
        }
        false
    }
    fn take(&mut self, record: Option<&history::Record>) {
        let Some(record) = record else { return };
        let text = record.pgn();
        // (it is kept in the phone as well)
        let _ = history::export(&text);
        match QrCode::encode_text(&text, QrCodeEcc::Low) {
            Ok(qr) => {
                let mut rise = Motion::at(0.0);
                rise.aim(1.0);
                self.code = Some(Code { qr, rise, last: violet::frame::time() });
            }
            Err(_) => drop(top::say("chess", &top::Say::note("This game is too long for a code", "It is kept on this phone.").sign("app:chess"))),
        }
    }
}

/// A code to look at: black on white in the dark as well, with the room round it that a camera needs.
fn draw_code(cv: &mut Canvas, qr: &QrCode, [x, y, side]: [f32; 3]) {
    let own = violet::dusk::own;
    let all = qr.size() + 6;
    let cell = (side * fp::SCALE) as i32 / all;
    let place = fp::bounds(x, y, side, side);
    cv.round_rect(place, st::POP_KEY_CORNER * fp::SCALE, own(0xFFFF_FFFF));
    let (left, top) = (place.x0 + (place.width() - cell * qr.size()) / 2, place.y0 + (place.height() - cell * qr.size()) / 2);
    for (cy, cx) in (0..qr.size()).flat_map(|cy| (0..qr.size()).map(move |cx| (cy, cx))).filter(|&(cy, cx)| qr.get_module(cx, cy)) {
        cv.fill(Rect::new(left + cx * cell, top + cy * cell, left + (cx + 1) * cell, top + (cy + 1) * cell), own(0xFF00_0000));
    }
}

// ---------------------------------------------------------------- the page on its way

/// The page with the moves as it comes and goes over the table. Both are pictures meanwhile; the table is drawn under the page before a finger wants it.
pub struct Shell {
    pages: Pages<u64>,
    /// The finger that has the page rested in the last picture of it.
    rests: bool,
    pub moves: Option<Moves>,
}

impl Shell {
    pub fn new() -> Shell {
        Shell { pages: Pages::begin(), rests: false, moves: None }
    }
    pub fn wants(&self) -> bool {
        self.pages.moving() || self.pages.held() && !self.rests || self.moves.as_ref().is_some_and(Moves::moving)
    }
    pub fn on_its_way(&self) -> bool {
        self.pages.on_its_way()
    }
    /// How far its left edge is from the glass's (device px).
    #[cfg(test)]
    pub fn at(&self) -> f32 {
        self.pages.at()
    }
    pub fn opens(&mut self, g: &Game, archived: &[history::Record], f: &Typography, glass: &Canvas) {
        let moves = Moves::new(archived, &g.record);
        self.pages.opens(glass, violet::frame::time(), |c| moves.draw(c, f, archived, &g.record));
        self.moves = Some(moves);
    }
    fn takes(&mut self, g: &Game, archived: &[history::Record], f: &Typography, glass: &Canvas) {
        let Some(m) = &mut self.moves else { return };
        let held = m.held.take().is_some();
        m.down = None;
        m.scroll.cancel(Instant::now());
        m.fades.clear();
        let m = &*m;
        self.pages.takes(Some(glass), |c| if held { m.draw(c, f, archived, &g.record) }, looks(g), |c| draw(g, c, f), violet::frame::time());
    }
    /// The picture of `at` while the page is on its way. False: it is not (any more), and what is in front is drawn as it is.
    pub fn picture(&mut self, cv: &mut Canvas, at: Instant) -> bool {
        if self.pages.comes().is_none() {
            if let Some(m) = &mut self.moves {
                m.step(at);
            }
            return false;
        }
        let there = self.pages.step(at).is_some();
        self.rests = self.pages.held() && !self.pages.wants(at);
        self.pages.draw(cv);
        !there
    }
    /// While nothing moves: a part of the table, under the page. True: there may be more of it.
    pub fn ahead(&mut self, g: &Game, f: &Typography) -> bool {
        self.moves.is_some() && self.pages.ahead(looks(g), |c| draw(g, c, f))
    }
    /// Behind another application: a page that a finger had is in its place.
    pub fn lets_go(&mut self) {
        self.pages.cancel();
        self.pages.stop();
        if let Some(m) = &mut self.moves {
            (m.down, m.held) = (None, None);
            m.fades.clear();
        }
    }

    /// A finger while the page is there or on its way. False: it is the table's.
    #[allow(clippy::too_many_arguments)]
    pub fn touch(&mut self, kind: u16, x: f32, y: f32, t_us: u64, g: &Game, archived: &[history::Record], f: &Typography, glass: &Canvas) -> bool {
        // (nothing goes back while something is asked over the page)
        let may = self.moves.as_ref().is_some_and(|m| m.code.is_none());
        match kind {
            device::TOUCH_DOWN => {
                self.rests = false;
                if self.pages.down(x, y, t_us, may) {
                    return true;
                }
            }
            device::TOUCH_MOVE => match self.pages.moved(x, y, t_us) {
                Swipe::Not => {}
                Swipe::Begins(at) => {
                    self.takes(g, archived, f, glass);
                    self.pages.hold(at);
                    return true;
                }
                Swipe::Goes => {
                    self.rests = false;
                    return true;
                }
            },
            _ => {
                if let Some((leaves, speed)) = self.pages.up(x, y, t_us) {
                    let at = violet::frame::time();
                    if leaves {
                        self.moves = None;
                        self.pages.leaves(speed, at);
                    } else {
                        self.pages.stays(speed, at);
                    }
                    return true;
                }
            }
        }
        // what is on a page that is still on its way takes no touch
        if self.pages.on_its_way() {
            return true;
        }
        let Some(m) = &mut self.moves else { return false };
        if m.touch(kind, x, y, t_us, archived, &g.record) {
            self.takes(g, archived, f, glass);
            self.moves = None;
            self.pages.leaves(0.0, violet::frame::time());
        }
        true
    }
}

/// All that says how the table looks.
fn looks(g: &Game) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (g.record.plies.len(), g.phone, g.seat.value.to_bits(), g.face(), g.picked, g.captured.len()).hash(&mut h);
    (g.lit[0].value().to_bits(), g.lit[1].value().to_bits(), fp::look::exchanged()).hash(&mut h);
    h.finish()
}
