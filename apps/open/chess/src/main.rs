//! Chess, against a friend on one handset or against the phone, as Faceplate draws it
//! (os/apps/chess.js; HANDOFF 7, round 14 for the two bars, round 25 for the phone, round 41
//! for the figures drawn by hand and for Studio): Black's bar, the board, White's bar, centred
//! in the height that is left; in the deck who the other side is (A friend · Violet) and New
//! game. The rules are in rules.rs, how the phone plays in think.rs, the figures (the
//! browser's own pixels) in pieces.rs.
//!
//! In Studio (the owner's phone) the board is a tile with a corner of 23 and squares of two
//! greys, each side a row of 64 that is white while it waits and grey while it is to move,
//! the choice of the other side Studio's switch of 56 and New game the black key of 63
//! (chess.js, `[data-form="studio"]`; handoff/screens/owner-chess*.json).
mod history;
mod history_view;
mod motion;
mod pieces;
mod rules;
mod think;

use motion::blend;
use rules::{side, Move, Position};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use violet::{
    device,
    faceplate::{
        self as fp,
        interactions,
        parts::{self, Tone, FULL, H},
        spring::{Glide, Motion},
        tokens::{self, layout, size, space, spring},
        Style, Typography,
    },
    Canvas, Color, Rect, Screen,
};

// ---------------------------------------------------------------- measures (chess.js)

/// A dot of a figure, as a share of its pitch (the radius the reference draws).
const FIG_DOT: f32 = 0.38;
/// Dots across a figure (round 25: 13 × 13).
const GRID: usize = interactions::chess::GRID as usize;
/// The phone waits so long before it thinks, so the eye can follow your move, and its answer
/// takes at least so long from then.
const PAUSE: Duration = Duration::from_millis((interactions::chess::PAUSE * 1000.0) as u64);
const LEAST: Duration = Duration::from_millis((interactions::chess::LEAST * 1000.0) as u64);
/// One on-off cycle of a busy lamp, in two hard steps (tokens/motion.json `loop.blink`; the
/// loop durations are not among the imported tokens yet).
const BLINK_MS: u128 = 1000;
/// The shared setting that keeps who the other side is.
const PHONE_SETTING: &str = "chess.phone";
/// The last move: how much orange the square it left and the square it reached take.
const LAST_FROM: f32 = 0.20;
const LAST_TO: f32 = 0.46;
/// The name of the side to move is set a weight heavier.
const NAME_LIT: u16 = 500;
/// The bar over a piece that may be taken: this far in from either side of its square.
const TAKE_INSET: f32 = 0.22;
/// The pieces a pawn may become, in the order of the sheet.
const BECOMES: [u8; 4] = *b"qrbn";
/// The sheet's grab line, and how far beyond its own height it starts and ends (sheet.js).
const GRAB: (f32, f32) = (space::S32, space::S4);
const SHEET_BEYOND: f32 = space::S8;
/// The setting that says how the figures are drawn (round 41: `sketch`, drawn by hand, the
/// default; `dots`, the figures of before).
const PIECES_SETTING: &str = "fp.chessPieces";

/// (round 41) Studio's Chess, chess.js `[data-form="studio"]`: the board's light and dark
/// squares and the one picked, the bars white while they wait and grey while it is their move,
/// their print black at 56 % and black.
mod studio_look {
    use violet::Color;
    pub const LIGHT: Color = 0xFFF4F4F4;
    pub const DARK: Color = 0xFFDCDCDC;
    pub const PICKED: Color = 0xFFC4C4C4;
    pub const WAITS: Color = 0xFFFFFFFF;
    pub const MOVES: Color = 0xFFF0F0F0;
    /// The print of a bar that waits is black at 56 %, of the one to move black.
    pub const INK_WAITS: f32 = 0.56;
    pub const CORNER: f32 = 23.0;
    pub const BAR: f32 = 64.0;
    /// A bar's room left and right of what is in it.
    pub const PAD: (f32, f32) = (16.0, 22.0);
    /// The switch of who the other side is: Studio's fp-segmented (looks.css: 56 high, its
    /// trough #F0F0F0 with a corner of 23, the thumb white with 19, 4 in).
    pub const SWITCH: f32 = 56.0;
    pub const TROUGH: Color = 0xFFF0F0F0;
    pub const THUMB: Color = 0xFFFFFFFF;
    pub const THUMB_CORNER: f32 = 19.0;
    /// New game: `--fp-strong` black, pressed `--fp-strong-pressed`.
    pub const KEY: Color = 0xFF000000;
    pub const KEY_PRESSED: Color = 0xFF424242;
    pub const ON_KEY: Color = 0xFFFFFFFF;
    /// A busy lamp put out shows `--fp-line-strong`: ink 1 at 30 % in Studio.
    pub const LINE_STRONG: f32 = 0.30;
    /// Tabular figures of the clocks (font-variant-numeric: tabular-nums), in em: a figure and
    /// the colon, as Inter sets them (measured in the browser: 9.078 and 3.766 at 14 px).
    pub const FIGURE_EM: f32 = 9.078 / 14.0;
    pub const COLON_EM: f32 = 3.766 / 14.0;
}

/// What a move made is felt as (chess.js `make`): the game over, a king in check, a piece
/// taken, or a plain move.
fn move_feel(over: bool, check: bool, took: bool) -> &'static str {
    if over {
        "success"
    } else if check {
        "warning"
    } else if took {
        "commit"
    } else {
        "press"
    }
}

fn safe_bottom() -> f32 {
    tokens::device::HANDSET.safe_bottom
}

/// Where the parts of the screen stand: the tops of Black's bar, the board, White's bar,
/// the choice of the other side and New game.
struct Table {
    black: f32,
    board: f32,
    white: f32,
    seats: f32,
    new_game: f32,
    /// The height of a bar; the side of a square.
    bar: f32,
    cell: f32,
    /// Where the board and the bars stand across (Studio: 8 in, 344 wide; else the margin's
    /// 12 and 336).
    left: f32,
    width: f32,
    /// The heights of the choice of the other side and of New game.
    seat_h: f32,
    new_h: f32,
    /// The gap between parts (`--fp-seam`; in Studio the owner's spacing).
    gap: f32,
    studio: bool,
}

fn table() -> Table {
    let studio = fp::studio::on();
    let (left, bar, seat_h, new_h, gap) = if studio {
        (fp::studio::EDGE, studio_look::BAR, studio_look::SWITCH, fp::studio::KEY_H, fp::studio::gap())
    } else {
        (layout::MARGIN, fp::look().control_lg, size::CONTROL_MD, fp::look().control_lg, layout::SEAM)
    };
    let width = tokens::device::HANDSET.width - 2.0 * left;
    let new_game = H - safe_bottom() - new_h;
    let seats = new_game - gap - seat_h;
    // the display zone: 8 under the band, down to its own foot over the deck
    let (top, foot) = (parts::TOP + space::S8, seats - gap - layout::STACK_LG);
    let high = bar + gap + width + gap + bar;
    let black = top + (foot - top - high) / 2.0;
    let board = black + bar + gap;
    Table { black, board, white: board + width + gap, seats, new_game, bar, cell: width / 8.0, left, width, seat_h, new_h, gap, studio }
}

impl Table {
    fn square(&self, x: f32, y: f32) -> Option<usize> {
        let (left, top) = (self.left, self.board);
        ((left..left + self.width).contains(&x) && (top..top + self.width).contains(&y)).then(|| ((y - top) / self.cell) as usize * 8 + ((x - left) / self.cell) as usize)
    }

    fn center(&self, sq: usize) -> (f32, f32) {
        (self.left + ((sq % 8) as f32 + 0.5) * self.cell, self.board + ((sq / 8) as f32 + 0.5) * self.cell)
    }

    /// The top of the row of pieces a pawn may become, and the side of one of its keys.
    fn becomes(&self, offset: f32) -> (f32, f32) {
        let key = fp::look().key;
        (H - safe_bottom().max(layout::MARGIN) - key + offset, (FULL - 3.0 * self.gap) / 4.0)
    }

    /// The gap under the sheet's grab line (`--fp-seam-tight`: 2, in Studio the owner's seam).
    fn sheet_gap(&self) -> f32 {
        if self.studio { self.gap } else { layout::SEAM_TIGHT }
    }

    /// How far the sheet travels to be gone.
    fn sheet_travel(&self) -> f32 {
        GRAB.1 + space::S4 + self.sheet_gap() + fp::look().key + safe_bottom().max(layout::MARGIN) + SHEET_BEYOND
    }
}

/// The rook that moves with a king that castles: (from, to). The rules keep it to themselves.
fn rook_of(piece: u8, m: Move) -> Option<(usize, usize)> {
    (piece.to_ascii_lowercase() == b'k' && m.from.abs_diff(m.to) == 2).then(|| {
        let row = m.from / 8 * 8;
        (if m.to > m.from { row + 7 } else { row }, (m.from + m.to) / 2)
    })
}

type Rows = [&'static str; GRID];

/// A figure in dots on a 9 by 9 matrix (`FIG` in chess.js at 6c4c3f4: round 30 brings back
/// the nine-dot figures; round 25's finer ones on 13 are withdrawn), row by row from the top,
/// '#' a dot.
fn dots_of(piece: u8) -> Option<Rows> {
    Some(match piece.to_ascii_lowercase() {
        b'p' => [".........", ".........", "....#....", "...###...", "...###...", "....#....", "...###...", "..#####..", ".#######."],
        b'r' => [".........", ".#.###.#.", ".#######.", "..#####..", "..#####..", "..#####..", "..#####..", ".#######.", "#########"],
        b'n' => ["...##....", "..####...", ".######..", "###.###..", "##..####.", "...#####.", "..######.", ".#######.", "#########"],
        b'b' => ["....#....", "...###...", "..##.##..", "..#####..", "...###...", "...###...", "..#####..", ".#######.", "#########"],
        b'q' => ["#.#.#.#.#", "#.#.#.#.#", ".#######.", ".#######.", "..#####..", "..#####..", ".#######.", ".#######.", "#########"],
        b'k' => ["....#....", "...###...", "....#....", ".###.###.", "#########", ".#######.", "..#####..", ".#######.", "#########"],
        _ => return None,
    })
}

/// Is a dot of a figure drawn: black is the whole figure, white the same figure as its
/// outline only (a dot is left out when all four of its neighbours are lit).
fn dot(rows: &Rows, white: bool, x: i32, y: i32) -> bool {
    let lit = |x: i32, y: i32| {
        (0..GRID as i32).contains(&x) && (0..GRID as i32).contains(&y) && rows[y as usize].as_bytes()[x as usize] == b'#'
    };
    lit(x, y) && !(white && lit(x - 1, y) && lit(x + 1, y) && lit(x, y - 1) && lit(x, y + 1))
}

/// A disc by the area of each pixel it covers, as the reference's browser fills a circle
/// (device pixels). The canvas's own circle weighs a pixel by the distance of its middle,
/// which leaves the outermost pixels of a lamp a shade short of its tone.
fn disc(cv: &mut Canvas, cx: f32, cy: f32, r: f32, color: Color) {
    const N: i32 = 16;
    let reach = std::f32::consts::FRAC_1_SQRT_2;
    let clip = cv.clip();
    for y in ((cy - r).floor() as i32).max(clip.y0)..((cy + r).ceil() as i32).min(clip.y1) {
        for x in ((cx - r).floor() as i32).max(clip.x0)..((cx + r).ceil() as i32).min(clip.x1) {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            if d >= r + reach {
                continue;
            }
            let covered = if d <= r - reach {
                1.0
            } else {
                // the pixel is cut by the edge: count the points of a fine grid that lie inside
                let inside = (0..N * N).filter(|i| {
                    let (sx, sy) = (x as f32 + ((i % N) as f32 + 0.5) / N as f32, y as f32 + ((i / N) as f32 + 0.5) / N as f32);
                    (sx - cx).powi(2) + (sy - cy).powi(2) <= r * r
                });
                inside.count() as f32 / (N * N) as f32
            };
            cv.blend(x, y, color, covered);
        }
    }
}

/// Draw a piece in a box `side` square round (cx, cy), at `scale` of its size about its
/// middle. The box stands on whole device pixels, as the reference's browser sets a drawing;
/// the dots in it do not.
fn fig(cv: &mut Canvas, piece: u8, cx: f32, cy: f32, side: f32, scale: f32, color: Color) {
    let Some(rows) = dots_of(piece) else { return };
    let half = side * fp::SCALE / 2.0;
    let (mx, my) = ((cx * fp::SCALE - half).round() + half, (cy * fp::SCALE - half).round() + half);
    let pitch = side / GRID as f32 * scale * fp::SCALE;
    let middle = (GRID / 2) as i32;
    for y in 0..GRID as i32 {
        for x in 0..GRID as i32 {
            if dot(&rows, piece.is_ascii_uppercase(), x, y) {
                cv.circle(mx + (x - middle) as f32 * pitch, my + (y - middle) as f32 * pitch, FIG_DOT * pitch, color);
            }
        }
    }
}

/// Draw a figure with its middle at (cx, cy) in a box `side` across, at `scale` of its size
/// and `seen` of it (a taken piece going): drawn by hand, the browser's own pictures of it
/// for this place (pieces.rs), or with `chessPieces: dots` in dots in `ink`, faded into
/// `under`.
#[allow(clippy::too_many_arguments)]
fn figure(cv: &mut Canvas, dots: bool, set: pieces::Set, piece: u8, cx: f32, cy: f32, side: f32, scale: f32, ink: Color, seen: f32, under: Color) {
    if dots {
        fig(cv, piece, cx, cy, side, scale, blend(under, ink, seen));
    } else if set == pieces::Set::Took {
        // (what was taken is painted on whole pixels, as a box is: the reference's pawn under
        // White's name at 551.5 stands from 552)
        pieces::draw(cv, piece, fp::studio::on(), set, css(cx - side / 2.0), css(cy - side / 2.0), side, scale, seen);
    } else {
        pieces::draw(cv, piece, fp::studio::on(), set, cx - side / 2.0, cy - side / 2.0, side, scale, seen);
    }
}

/// Where the browser paints a box that its layout puts at `v` (logical px): on the nearest
/// whole logical pixel, a half rounded up (the reference's pictures: Studio's table centred at
/// 100.5 is painted from 101). The figures are layers of their own and stand exactly where the
/// layout puts them.
fn css(v: f32) -> f32 {
    (v + 0.5).floor()
}

/// A box as the browser paints it: its edges on whole logical pixels (`css`).
fn painted(x: f32, y: f32, w: f32, h: f32) -> Rect {
    let (x0, y0) = (css(x), css(y));
    fp::bounds(x0, y0, css(x + w) - x0, css(y + h) - y0)
}

/// The side of a figure's box on the board: 82 % of a square (as the browser lays it out, on
/// its grid of 1/64 px).
fn on_square(cell: f32) -> f32 {
    pieces::side_of(cell)
}

/// The scrim under the sheet, weighed as the reference's browser weighs it (both terms in
/// whole 255ths, each rounded), so that what shows through has the reference's exact tones.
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

/// Milliseconds since `since`, at the frame being drawn (on the panel's grid, diag-perf M1).
fn ms(since: Instant) -> f32 {
    violet::frame::time().saturating_duration_since(since).as_secs_f32() * 1000.0
}

// ---------------------------------------------------------------- the game

/// A bar on its way between put out (0) and lit (1).
#[derive(Clone, Copy)]
struct Fade {
    from: f32,
    to: f32,
    at: Instant,
}

impl Fade {
    fn at(value: f32) -> Self {
        Self { from: value, to: value, at: Instant::now() }
    }
    fn value(&self) -> f32 {
        self.from + (self.to - self.from) * motion::turn(ms(self.at))
    }
    fn aim(&mut self, to: f32) {
        if self.to != to {
            *self = Self { from: self.value(), to, at: Instant::now() };
        }
    }
    fn moving(&self) -> bool {
        self.from != self.to && ms(self.at) < motion::TURN_MS
    }
}

/// A piece on its way to the square it now stands on.
#[derive(Clone, Copy)]
struct Flight {
    sq: usize,
    from: (f32, f32),
    lift: f32,
    /// It was carried there: it only settles to its size.
    carried: bool,
    at: Instant,
}

/// A carried piece let go where it may not stand, on its way back to its square: where it is
/// (logical px) and its size, each on the spring `move` (0.35 s, 1.0), the way setting off at
/// the hand's speed (HANDOFF: a thing carried and let go goes back on `move`).
#[derive(Clone, Copy)]
struct Return {
    sq: usize,
    x: Motion,
    y: Motion,
    scale: Motion,
}

impl Return {
    /// Let go at (x, y) (where the piece is drawn) at the hand's speed, toward `to`.
    fn new(sq: usize, at: (f32, f32), speed: (f32, f32), to: (f32, f32)) -> Self {
        let (mut x, mut y, mut scale) = (Motion::at(at.0), Motion::at(at.1), Motion::at(motion::CARRY_SCALE));
        x.to(to.0, speed.0);
        y.to(to.1, speed.1);
        scale.to(1.0, 0.0);
        Return { sq, x, y, scale }
    }

    /// One step; true while it is still on its way.
    fn advance(&mut self, now: Instant) -> bool {
        self.x.advance(now, &spring::MOVE, 0.05);
        self.y.advance(now, &spring::MOVE, 0.05);
        self.scale.advance(now, &spring::MOVE, 0.001);
        self.x.moving() || self.y.moving() || self.scale.moving()
    }
}

/// A piece that was taken, for the moment it is still seen.
#[derive(Clone, Copy)]
struct Taken {
    piece: u8,
    sq: usize,
    waits: bool,
    at: Instant,
}

/// The phone's answer on its way: it waits PAUSE after your move so the eye can follow it,
/// then thinks on a thread of its own (so the frame loop is never held), and moves no sooner
/// than LEAST after it began to think.
struct Reply {
    /// Since when it is the phone's turn (its lamp blinks from here).
    asked: Instant,
    /// When it began to think, and where its move will come from.
    thinking: Option<(Instant, Receiver<Option<Move>>)>,
    answer: Option<Move>,
}

/// One on-off step of a busy lamp, `ms` into its cycle: lit for the first and last quarter,
/// put out in the middle (`steps(2, jump-none)` between the keyframes 0 %, 50 %, 100 %).
fn blink_lit(ms: u128) -> bool {
    let at = ms % BLINK_MS;
    at < BLINK_MS / 4 || at >= BLINK_MS * 3 / 4
}

/// When a busy lamp that began at `since` next changes.
fn blink_next(since: Instant, now: Instant) -> Instant {
    let ms = now.saturating_duration_since(since).as_millis();
    let (cycle, at) = (ms / BLINK_MS, ms % BLINK_MS);
    let edge = [BLINK_MS / 4, BLINK_MS * 3 / 4, BLINK_MS + BLINK_MS / 4].into_iter().find(|&e| e > at).unwrap_or(BLINK_MS);
    since + Duration::from_millis((cycle * BLINK_MS + edge) as u64)
}

/// How long the phone waits before it thinks (PAUSE). On the Mac a scene may hold it in its
/// thinking longer (CHESS_PAUSE, seconds), so that a picture of it thinking is not missed on a
/// busy machine.
fn pause() -> Duration {
    #[cfg(target_os = "macos")]
    if let Some(s) = std::env::var("CHESS_PAUSE").ok().and_then(|v| v.parse::<f32>().ok()) {
        return Duration::from_secs_f32(s);
    }
    PAUSE
}

/// A seed for the phone's chances. On the Mac a scene may fix it (CHESS_SEED), so that a
/// picture of the phone's answer can be made again; 0 holds its chances still (think.rs).
fn seed() -> u64 {
    #[cfg(target_os = "macos")]
    if let Some(seed) = std::env::var("CHESS_SEED").ok().and_then(|v| v.parse().ok()) {
        return seed;
    }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64).max(1)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Nothing,
    Board(usize),
    /// The other side: a friend (0) or the phone (1).
    Other(usize),
    NewGame,
    History,
    /// A piece a pawn may become.
    Become(usize),
    Scrim,
}

struct Game {
    pos: Position,
    legal: Vec<Move>,
    record: history::Record,
    picked: Option<usize>,
    /// Since when the points of the picked piece open.
    picked_at: Instant,
    promotion: Option<Move>,
    last: Option<Move>,
    captured: Vec<u8>,
    /// The phone plays Black.
    phone: bool,
    reply: Option<Reply>,
    /// The phone's chances, carried from game to game.
    chance: think::Chance,
    elapsed: [Duration; 2],
    turn_start: Instant,
    /// Where the finger carries the picked piece.
    carry: Option<(f32, f32)>,
    flights: Vec<Flight>,
    /// A carried piece that was let go where it may not stand: on its way back.
    back: Option<Return>,
    taken: Option<Taken>,
    /// How far each bar is lit: Black, White.
    lit: [Fade; 2],
    /// Where the thumb of the choice of the other side stands.
    seat: Motion,
    /// The sheet "The pawn becomes": seen, and how far below its rest it stands.
    sheet_shown: bool,
    /// (It opens and closes on the one movement of round 27, `spring::Glide`.)
    sheet: Glide,
    pressed: bool,
    /// How far New game has gone down: on the spring `press`, down under the finger and back
    /// after it (fp-button, gesture.js `pressable`), not in one frame.
    presses: parts::Presses,
    /// The figures in dots (`chessPieces: dots`) rather than drawn by hand.
    dots: bool,
}

impl Game {
    fn new(phone: bool) -> Self {
        let pos = Position::default();
        let legal = pos.moves();
        let mut game = Self {
            pos,
            legal,
            record: history::Record::new(),
            picked: None,
            picked_at: Instant::now(),
            promotion: None,
            last: None,
            captured: Vec::new(),
            phone,
            reply: None,
            chance: think::Chance::new(seed()),
            elapsed: [Duration::ZERO; 2],
            turn_start: Instant::now(),
            carry: None,
            flights: Vec::new(),
            back: None,
            taken: None,
            lit: [Fade::at(0.0); 2],
            seat: Motion::at(if phone { 1.0 } else { 0.0 }),
            sheet_shown: false,
            sheet: Glide::at(0.0),
            pressed: false,
            presses: parts::Presses::default(),
            dots: false,
        };
        game.lit = [Fade::at(game.lit_now(-1)), Fade::at(game.lit_now(1))];
        game
    }

    /// A new game keeps who the other side is, and the bars change over as on any move. A
    /// move the phone is still thinking of is forgotten.
    fn fresh(&mut self) {
        let (lit, seat, dots) = (self.lit, self.seat, self.dots);
        let chance = std::mem::replace(&mut self.chance, think::Chance::new(1));
        *self = Self { lit, seat, chance, dots, ..Self::new(self.phone) };
    }

    /// Is it the phone's turn: it is the other side, Black is to move and has a move.
    fn its_turn(&self) -> bool {
        self.phone && self.pos.turn < 0 && !self.over()
    }

    /// The phone's part, at `now`: it is asked when its turn comes, begins to think after
    /// PAUSE, and moves once it has its move and LEAST has passed. True when it moved.
    fn answer(&mut self, now: Instant) -> bool {
        if !self.its_turn() {
            self.reply = None;
            return false;
        }
        let reply = self.reply.get_or_insert(Reply { asked: now, thinking: None, answer: None });
        if reply.thinking.is_none() {
            if now < reply.asked + pause() {
                return false;
            }
            let (tx, rx) = mpsc::channel();
            // (the thread's own chances: held still when these are, else seeded from them)
            let seed = if self.chance.still() { 0 } else { ((f64::from(self.chance.next()) * u64::MAX as f64) as u64).max(1) };
            let pos = self.pos.clone();
            std::thread::spawn(move || {
                let mut chance = think::Chance::new(seed);
                let _ = tx.send(think::think(&pos, think::DEPTH, &mut || chance.next()));
            });
            reply.thinking = Some((now, rx));
        }
        let Some((began, rx)) = &reply.thinking else { return false };
        if reply.answer.is_none() {
            match rx.try_recv() {
                Ok(m) => reply.answer = m,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    self.reply = None;
                    return false;
                }
            }
        }
        if now < *began + LEAST {
            return false;
        }
        let Some(m) = reply.answer else { return false };
        self.reply = None;
        // its pawn on the far row becomes a queen
        self.make(m, b'q', false);
        true
    }

    /// When the phone's part next needs a look, while it is its turn: the end of the pause,
    /// the end of LEAST, the next step of its busy lamp; a frame from now while its move is
    /// still being found.
    fn reply_due(&self, now: Instant) -> Option<Instant> {
        let reply = self.reply.as_ref().filter(|_| self.its_turn())?;
        let blink = blink_next(reply.asked, now);
        let part = match &reply.thinking {
            None => reply.asked + pause(),
            Some((_, _)) if reply.answer.is_none() => now + violet::frame::due(),
            Some((began, _)) => *began + LEAST,
        };
        Some(part.min(blink))
    }

    /// What time alone changes on the screen, outside any motion: the seconds of the two
    /// clocks and the step of the phone's busy lamp. While the phone's move is being found the
    /// loop looks every frame, but draws only when this has changed.
    fn face(&self) -> (u64, u64, Option<bool>) {
        let busy = self.reply.as_ref().filter(|_| self.its_turn()).map(|r| blink_lit(r.asked.elapsed().as_millis()));
        (self.clock(1).as_secs(), self.clock(-1).as_secs(), busy)
    }

    /// Choose who the other side is. Chosen while it is Black's move, the phone answers.
    fn set_other(&mut self, phone: bool) {
        if self.phone != phone {
            self.phone = phone;
            self.reply = None;
            self.picked = None;
            self.carry = None;
            let _ = violet::sys(&format!("set {PHONE_SETTING} {}", if phone { "on" } else { "off" }));
        }
    }

    fn over(&self) -> bool {
        self.legal.is_empty()
    }

    /// Is a side's bar lit: the side to move, and at the end the winner.
    fn lit_now(&self, side_id: i8) -> f32 {
        let mine = self.pos.turn == side_id;
        let on = if self.over() { !mine && self.pos.check(self.pos.turn) } else { mine };
        if on { 1.0 } else { 0.0 }
    }

    fn clock(&self, side: i8) -> Duration {
        let running = side == self.pos.turn && self.last.is_some() && !self.over();
        self.elapsed[(side < 0) as usize] + if running { self.turn_start.elapsed() } else { Duration::ZERO }
    }

    /// The clock of the side to move, while it runs.
    fn running(&self) -> Option<Duration> {
        (self.last.is_some() && !self.over()).then(|| self.clock(self.pos.turn))
    }

    fn targets(&self) -> impl Iterator<Item = &Move> {
        self.legal.iter().filter(|m| Some(m.from) == self.picked)
    }

    fn make(&mut self, m: Move, piece: u8, carried: bool) {
        let t = table();
        let mut ply = history::Ply::new(&self.pos, &self.legal, m, piece);
        self.elapsed[(self.pos.turn < 0) as usize] = self.clock(self.pos.turn);
        self.record.elapsed_secs = self.elapsed.map(|elapsed| elapsed.as_secs());
        let moved = self.pos.board[m.from];
        let hit = m.passing.unwrap_or(m.to);
        let taken = self.pos.board[hit];
        if taken != b'.' {
            self.captured.push(taken);
            self.captured.sort_by_key(|p| -rules::worth(*p));
            // it stays a moment where it stood, goes small and is gone
            self.taken = Some(Taken { piece: taken, sq: hit, waits: !carried, at: Instant::now() });
        }
        self.flights.clear();
        self.flights.push(Flight { sq: m.to, from: t.center(m.from), lift: motion::GLIDE_LIFT, carried, at: Instant::now() });
        if let Some((from, to)) = rook_of(moved, m) {
            // in castling the rook glides too
            self.flights.push(Flight { sq: to, from: t.center(from), lift: 1.0, carried: false, at: Instant::now() });
        }
        self.pos = self.pos.play(m, piece);
        self.legal = self.pos.moves();
        ply.finish(&self.pos, &self.legal);
        self.record.add(ply, &self.pos, &self.legal, self.phone);
        self.last = Some(m);
        self.turn_start = Instant::now();
        self.picked = None;
        self.carry = None;
        self.back = None;
        self.promotion = None;
        // a move is felt (chess.js `make`): the end of the game, a check, a piece taken, a move
        fp::feel::haptic(move_feel(self.over(), self.pos.check(self.pos.turn), taken != b'.'));
    }

    fn choose(&mut self, sq: usize) {
        self.picked = Some(sq);
        self.picked_at = Instant::now();
        // a piece lifted
        fp::feel::haptic("tick");
    }

    /// A pawn that reaches the far row becomes the piece that is chosen.
    fn go(&mut self, m: Move, carried: bool) {
        if m.promote {
            self.promotion = Some(m);
            self.carry = None;
            self.sheet_shown = true;
            self.sheet.set(table().sheet_travel());
            self.sheet.to(0.0, true, 0.0, Instant::now());
        } else {
            self.make(m, b'q', carried)
        }
    }

    /// A touch on a square: the piece's point, a piece of the side to move, or nothing.
    fn select(&mut self, sq: usize) {
        let point = self.targets().copied().find(|m| m.to == sq);
        if let Some(m) = point {
            self.go(m, false)
        } else if side(self.pos.board[sq]) == self.pos.turn {
            self.choose(sq)
        } else {
            self.picked = None;
        }
    }

    fn close_sheet(&mut self) {
        self.promotion = None;
        self.sheet.to(table().sheet_travel(), false, 0.0, Instant::now());
    }

    fn hit(&self, x: f32, y: f32) -> Target {
        let t = table();
        let across = (layout::MARGIN..layout::MARGIN + FULL).contains(&x);
        if self.promotion.is_some() {
            let (top, key) = t.becomes(self.sheet.value);
            let i = ((x - layout::MARGIN) / (key + t.gap)) as usize;
            return if across && (top..top + fp::look().key).contains(&y) && i < BECOMES.len() { Target::Become(i) } else { Target::Scrim };
        }
        if let Some(sq) = t.square(x, y) {
            // while the phone thinks the board takes no touch
            if self.its_turn() { Target::Nothing } else { Target::Board(sq) }
        } else if across && (t.seats..t.seats + t.seat_h).contains(&y) {
            Target::Other(parts::segment_at(x, layout::MARGIN, FULL, 2))
        } else if across && (t.new_game..t.new_game + t.new_h).contains(&y) {
            Target::NewGame
        } else if across && (history_view::entry_top(t.seats)..history_view::entry_top(t.seats) + history_view::KEY_HEIGHT).contains(&y) {
            Target::History
        } else {
            Target::Nothing
        }
    }

    fn tap(&mut self, target: Target) {
        match target {
            Target::Become(i) => {
                if let Some(m) = self.promotion {
                    self.close_sheet();
                    self.make(m, BECOMES[i], false);
                }
            }
            Target::Scrim => self.close_sheet(),
            Target::Board(sq) => self.select(sq),
            Target::Other(i) => {
                // a choice in the segmented control is felt when it changes
                if self.phone != (i == 1) {
                    fp::feel::haptic("tick");
                }
                self.set_other(i == 1);
                let velocity = self.seat.velocity;
                self.seat.to(i as f32, velocity);
            }
            Target::NewGame => {
                fp::feel::haptic("commit");
                self.fresh()
            }
            Target::Nothing | Target::History => {}
        }
    }

    /// Move what is on its way, and let the phone answer. True while anything still moves.
    fn advance(&mut self) -> bool {
        // (the phone answers on the clock; what moves, at the frame's instant: diag-perf M1)
        self.answer(Instant::now());
        let now = violet::frame::time();
        self.seat.advance(now, &spring::SNAP, 0.002);
        self.sheet.advance(now);
        if self.sheet_shown && self.promotion.is_none() && !self.sheet.moving() {
            self.sheet_shown = false;
        }
        self.flights.retain(|f| if f.carried { motion::settle(ms(f.at)).is_some() } else { motion::glide(ms(f.at), f.lift).is_some() });
        if self.back.as_mut().is_some_and(|b| !b.advance(now)) {
            self.back = None;
        }
        if self.taken.is_some_and(|g| motion::taken(ms(g.at), g.waits).is_none()) {
            self.taken = None;
        }
        self.lit[0].aim(self.lit_now(-1));
        self.lit[1].aim(self.lit_now(1));
        let opening = self.picked.is_some_and(|from| {
            let farthest = self.targets().map(|m| motion::far(from, m.to)).max();
            farthest.is_some_and(|far| ms(self.picked_at) < motion::pop_ms(far))
        });
        // (New game on its way down or back, drawn where its spring has it)
        let pressing = self.presses.moving();
        pressing || self.seat.moving() || self.sheet.moving() || !self.flights.is_empty() || self.back.is_some() || self.taken.is_some() || self.lit.iter().any(Fade::moving) || opening
    }

    fn app_api_fen(&self) -> String {
        let mut fen = String::with_capacity(72);
        for rank in 0..8 {
            if rank > 0 {
                fen.push('/');
            }
            let mut empty = 0u8;
            for file in 0..8 {
                let c = self.pos.board[rank * 8 + file];
                if c == b'.' {
                    empty += 1;
                } else {
                    if empty > 0 {
                        fen.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    fen.push(c as char);
                }
            }
            if empty > 0 {
                fen.push((b'0' + empty) as char);
            }
        }
        fen.push(' ');
        fen.push(if self.pos.turn > 0 { 'w' } else { 'b' });
        fen
    }

    fn app_api_state_json(&self) -> String {
        let turn = if self.pos.turn > 0 { "white" } else { "black" };
        let opponent = if self.phone { "violet" } else { "friend" };
        let status = match history::ResultMark::from_position(&self.pos, &self.legal) {
            history::ResultMark::Open => "open",
            history::ResultMark::White => "white_wins",
            history::ResultMark::Black => "black_wins",
            history::ResultMark::Draw => "draw",
        };
        let check = self.pos.check(self.pos.turn);
        let plies = self.record.plies.len();
        let thinking = self.its_turn();
        let last = match self.last {
            Some(m) => {
                let sq = |i: usize| [b'a' + (i % 8) as u8, b'8' - (i / 8) as u8];
                let f = sq(m.from);
                let t = sq(m.to);
                format!("\"{}{}{}{}\"", f[0] as char, f[1] as char, t[0] as char, t[1] as char)
            }
            None => "null".into(),
        };
        format!(
            "{{\"fen\":\"{}\",\"turn\":\"{turn}\",\"opponent\":\"{opponent}\",\"status\":\"{status}\",\"check\":{check},\"plies\":{plies},\"thinking\":{thinking},\"last\":{last}}}",
            self.app_api_fen()
        )
    }

    /// Handle one `violet::app_api` request on the event loop. Returns `(response, dirty)`.
    fn handle_app_api(
        &mut self,
        archived: &mut Vec<history::Record>,
        busy: bool,
        method: &str,
        payload: &[u8],
    ) -> (String, bool) {
        let parse_sq = |b: &[u8]| -> Option<usize> {
            (b.len() == 2 && (b'a'..=b'h').contains(&b[0]) && (b'1'..=b'8').contains(&b[1]))
                .then(|| (b'8' - b[1]) as usize * 8 + (b[0] - b'a') as usize)
        };
        match method {
            "state" => {
                if busy || !payload.is_empty() {
                    ("busy_or_invalid".into(), false)
                } else {
                    (self.app_api_state_json(), false)
                }
            }
            "move" => {
                if busy || self.its_turn() || self.over() {
                    return ("busy_or_invalid".into(), false);
                }
                let Ok(text) = std::str::from_utf8(payload) else {
                    return ("busy_or_invalid".into(), false);
                };
                let uci = text.trim();
                let b = uci.as_bytes();
                if !(b.len() == 4 || b.len() == 5) {
                    return ("busy_or_invalid".into(), false);
                }
                let (Some(from), Some(to)) = (parse_sq(&b[0..2]), parse_sq(&b[2..4])) else {
                    return ("busy_or_invalid".into(), false);
                };
                let req_promo = if b.len() == 5 {
                    let p = b[4].to_ascii_lowercase();
                    if !BECOMES.contains(&p) {
                        return ("busy_or_invalid".into(), false);
                    }
                    Some(p)
                } else {
                    None
                };
                let Some(&m) = self.legal.iter().find(|m| m.from == from && m.to == to) else {
                    return ("illegal".into(), false);
                };
                if !m.promote && req_promo.is_some() {
                    return ("busy_or_invalid".into(), false);
                }
                let piece = if m.promote { req_promo.unwrap_or(b'q') } else { b'q' };
                self.make(m, piece, false);
                (self.app_api_state_json(), true)
            }
            "new_game" => {
                if busy || !payload.is_empty() {
                    return ("busy_or_invalid".into(), false);
                }
                if !self.record.plies.is_empty() {
                    archived.push(std::mem::replace(&mut self.record, history::Record::new()));
                }
                self.fresh();
                (self.app_api_state_json(), true)
            }
            _ => ("unsupported".into(), false),
        }
    }
}

// ---------------------------------------------------------------- drawing

/// What a side is called: White and Black between friends; against the phone, You and Violet
/// (round 41: the phone is Violet).
fn name(phone: bool, side_id: i8) -> &'static str {
    match (phone, side_id > 0) {
        (false, true) => "White",
        (false, false) => "Black",
        (true, true) => "You",
        (true, false) => "Violet",
    }
}

/// Who the other side may be, in the deck (chess.js: `options="A friend,Violet"`).
const OTHERS: [&str; 2] = ["A friend", "Violet"];

/// The word at the right of a side's bar, before its clock.
fn word(g: &Game, side_id: i8) -> &'static str {
    let mine = g.pos.turn == side_id;
    match (g.over(), g.pos.check(g.pos.turn), mine) {
        (true, true, true) => "mate",
        (true, true, false) => "wins",
        (true, false, _) => "no move left",
        (false, true, true) => "check",
        // the phone, while it is its move
        (false, false, true) if g.phone && side_id < 0 => "thinking",
        _ => "",
    }
}

/// The lamp of a side's bar: the side to move `now` (busy while the phone thinks: ink, put out
/// in the middle of each second), the winner `on`, else off. `fill` is the bar's tone under it.
fn lamp_tone(g: &Game, side_id: i8, fill: Color) -> Color {
    let bx = fp::b();
    let mine = g.pos.turn == side_id;
    let (over, check) = (g.over(), g.pos.check(g.pos.turn));
    let on = if over { !mine && check } else { mine };
    let busy = g.reply.as_ref().filter(|_| on && !over && g.its_turn() && side_id < 0);
    // what a busy lamp shows put out: `--fp-line-strong` over the bar
    let out = if fp::studio::on() { blend(fill, bx.ink_1, studio_look::LINE_STRONG) } else { blend(fill, bx.line_strong | 0xff00_0000, ((bx.line_strong >> 24) & 0xff) as f32 / 255.0) };
    match (on, over, busy) {
        (true, false, Some(reply)) if !blink_lit(reply.asked.elapsed().as_millis()) => out,
        (true, false, Some(_)) => bx.ink_1,
        (true, true, _) => bx.active,
        (true, false, None) => bx.accent,
        _ => bx.lamp_off,
    }
}

/// A lamp of 10 whose box's top-left the layout puts at (x, y): painted on whole pixels.
fn draw_lamp(cv: &mut Canvas, x: f32, y: f32, tone: Color) {
    let r = size::LAMP_MD / 2.0;
    disc(cv, (css(x) + r) * fp::SCALE, (css(y) + r) * fp::SCALE, r * fp::SCALE, tone);
}

/// What a side has taken, the heaviest first, and by how much it leads.
fn took(g: &Game, side_id: i8) -> (Vec<u8>, i32) {
    let took: Vec<u8> = g.captured.iter().copied().filter(|p| side(*p) == -side_id).collect();
    let lead: i32 = g.captured.iter().map(|p| -i32::from(side(*p) * side_id) * ((rules::worth(*p) as f32 / 100.0).round() as i32)).sum();
    (took, lead)
}

fn clock_text(g: &Game, side_id: i8) -> String {
    let seconds = g.clock(side_id).as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn draw_bar(g: &Game, cv: &mut Canvas, f: &Typography, side_id: i8, t: &Table, y: f32) {
    if t.studio {
        return draw_bar_studio(g, cv, f, side_id, t, y);
    }
    let bx = fp::b();
    let fade = g.lit[(side_id > 0) as usize];
    // both players have a box: the one who waits lies in a recess, the one to move is lit
    let lit = fade.value();
    let ink = blend(bx.ink_2, bx.ink_1, lit);
    let fill = blend(bx.recess, bx.key, lit);
    fp::plate(cv, painted(t.left, y, t.width, t.bar), fill);
    let king = if side_id > 0 { b'K' } else { b'k' };
    let left = t.left + layout::PAD;
    figure(cv, g.dots, pieces::Set::Bar, king, left + space::S32 / 2.0, y + t.bar / 2.0, space::S32, 1.0, ink, 1.0, fill);
    // the name over what the side has taken, the heaviest first, and by how much it leads
    let label = fp::t().label;
    let name = Style { weight: if fade.to > 0.0 { NAME_LIT } else { label.weight }, ..label };
    let text = left + space::S32 + space::S12;
    let top = y + (t.bar - (label.line + space::S2 + space::S16)) / 2.0;
    f.label(cv, name, self::name(g.phone, side_id), text, top, ink);
    let (took, lead) = took(g, side_id);
    let row = top + label.line + space::S2;
    let step = space::S16 - space::S4;
    for (i, p) in took.iter().enumerate() {
        figure(cv, g.dots, pieces::Set::Took, *p, text + space::S16 / 2.0 + step * i as f32, row + space::S16 / 2.0, space::S16, 1.0, bx.ink_2, 1.0, fill);
    }
    let fine = fp::t().fine;
    if lead > 0 {
        f.label(cv, fine, &format!("+{lead}"), text + step * took.len() as f32 + space::S12, row + (space::S16 - fine.line) / 2.0, bx.ink_2);
    }
    // at the right: a word when there is one, the clock, the lamp
    let lamp = t.left + t.width - layout::PAD_LG - size::LAMP_MD;
    draw_lamp(cv, lamp, y + (t.bar - size::LAMP_MD) / 2.0, lamp_tone(g, side_id, fill));
    let clock = clock_text(g, side_id);
    let data = fp::t().data;
    let clock_x = lamp - space::S8 - f.width(data, &clock);
    f.label(cv, data, &clock, clock_x, y + (t.bar - data.line) / 2.0, ink);
    f.label_end(cv, fine, word(g, side_id), clock_x - space::S12, y + (t.bar - fine.line) / 2.0, bx.ink_2);
}

/// Figures set in tabular figures (`font-variant-numeric: tabular-nums`): each figure, and the
/// colon, in a cell of its own width, the glyph in its middle, as Inter's tabular forms are.
/// Its width.
fn tabular_width(style: Style, text: &str) -> f32 {
    text.chars().map(|c| if c.is_ascii_digit() { studio_look::FIGURE_EM } else { studio_look::COLON_EM } * style.size).sum()
}

fn tabular(cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, top: f32, ink: Color) {
    let mut at = x;
    let mut one = [0u8; 4];
    for c in text.chars() {
        let cell = if c.is_ascii_digit() { studio_look::FIGURE_EM } else { studio_look::COLON_EM } * style.size;
        let glyph = c.encode_utf8(&mut one);
        f.label(cv, style, glyph, at + (cell - f.width(style, glyph)) / 2.0, top, ink);
        at += cell;
    }
}

/// (round 41) A side's bar in Studio: a row of 64 with a corner of 23, white while it waits and
/// #F0F0F0 while it is to move (the change over the base duration, as before), its print black
/// at 56 % and black; the king 32, the name, under it what was taken (16) and the lead, at the
/// right the word, the clock in tabular figures and the lamp, 22 from its end.
fn draw_bar_studio(g: &Game, cv: &mut Canvas, f: &Typography, side_id: i8, t: &Table, y: f32) {
    let bx = fp::b();
    let lit = g.lit[(side_id > 0) as usize].value();
    let fill = blend(studio_look::WAITS, studio_look::MOVES, lit);
    let alpha = studio_look::INK_WAITS + (1.0 - studio_look::INK_WAITS) * lit;
    let ink = (((alpha * 255.0).round() as u32) << 24) | (fp::studio::INK & 0x00ff_ffff);
    cv.round_rect(painted(t.left, y, t.width, t.bar), studio_look::CORNER * fp::SCALE, fill);
    let king = if side_id > 0 { b'K' } else { b'k' };
    let left = t.left + studio_look::PAD.0;
    figure(cv, g.dots, pieces::Set::Bar, king, left + space::S32 / 2.0, y + t.bar / 2.0, space::S32, 1.0, blend(fill, fp::studio::INK, alpha), 1.0, fill);
    let label = fp::t().label;
    let text = left + space::S32 + space::S12;
    let top = y + (t.bar - (label.line + space::S2 + space::S16)) / 2.0;
    f.label(cv, label, self::name(g.phone, side_id), text, top, ink);
    let (took, lead) = took(g, side_id);
    let row = top + label.line + space::S2;
    let step = space::S16 - space::S4;
    for (i, p) in took.iter().enumerate() {
        figure(cv, g.dots, pieces::Set::Took, *p, text + space::S16 / 2.0 + step * i as f32, row + space::S16 / 2.0, space::S16, 1.0, bx.ink_2, 1.0, fill);
    }
    let fine = fp::t().fine;
    if lead > 0 {
        f.label(cv, fine, &format!("+{lead}"), text + step * took.len() as f32 + space::S12, row + (space::S16 - fine.line) / 2.0, bx.ink_2);
    }
    let lamp = t.left + t.width - studio_look::PAD.1 - size::LAMP_MD;
    draw_lamp(cv, lamp, y + (t.bar - size::LAMP_MD) / 2.0, lamp_tone(g, side_id, fill));
    let clock = clock_text(g, side_id);
    let style = Style { tracking_em: 0.0, ..label };
    let clock_x = lamp - space::S8 - tabular_width(style, &clock);
    tabular(cv, f, style, &clock, clock_x, y + (t.bar - style.line) / 2.0, ink);
    f.label_end(cv, fine, word(g, side_id), clock_x - space::S12, y + (t.bar - fine.line) / 2.0, bx.ink_2);
}

/// The tone of a square as it is now.
fn square_tone(g: &Game, sq: usize, king: Option<usize>) -> Color {
    let bx = fp::b();
    let studio = fp::studio::on();
    let dark_square = (sq % 8 + sq / 8) % 2 == 1;
    if studio {
        // (9 Dec, the owner: "I don't like that when you move a piece the last move gets
        // greyish; I don't want that"; faceplate 3c69650, `[data-form="studio"] .ch-sq[data-last]`)
        // in Studio the last move leaves no mark: its squares keep their own grey; only the
        // square of a piece picked up darkens
        return if g.picked == Some(sq) {
            studio_look::PICKED
        } else if dark_square {
            studio_look::DARK
        } else {
            studio_look::LIGHT
        };
    }
    let (light, dark, picked) = (bx.key, bx.level_soft, bx.level);
    // (a king in check keeps its square; the last move comes before the piece that is picked)
    match g.last.filter(|_| king != Some(sq)) {
        Some(m) if m.to == sq => blend(bx.key, bx.accent, LAST_TO),
        Some(m) if m.from == sq => blend(bx.key, bx.accent, LAST_FROM),
        _ if g.picked == Some(sq) => picked,
        _ if dark_square => dark,
        _ => light,
    }
}

/// Studio's board is a tile with a corner of 23 (`overflow: hidden`): what stands outside its
/// corners is the page again, cut as a rounded rectangle is.
fn round_board(cv: &mut Canvas, t: &Table, page: Color) {
    let s = fp::SCALE;
    let r = studio_look::CORNER * s;
    let (x0, y0) = (css(t.left) * s, css(t.board) * s);
    let (x1, y1) = (css(t.left + t.width) * s, css(t.board + t.width) * s);
    let ri = r.ceil() as i32;
    for (cx, cy, xs, ys) in [(x0 + r, y0 + r, x0 as i32, y0 as i32), (x1 - r, y0 + r, x1 as i32 - ri, y0 as i32), (x0 + r, y1 - r, x0 as i32, y1 as i32 - ri), (x1 - r, y1 - r, x1 as i32 - ri, y1 as i32 - ri)] {
        for y in ys..ys + ri {
            for x in xs..xs + ri {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                // the share of the pixel outside the corner's arc
                cv.blend(x, y, page, (d + 0.5).clamp(0.0, 1.0));
            }
        }
    }
}

fn draw_board(g: &Game, cv: &mut Canvas, t: &Table) {
    let bx = fp::b();
    let piece_side = on_square(t.cell);
    let king = g.pos.check(g.pos.turn).then(|| g.pos.board.iter().position(|&p| p.to_ascii_lowercase() == b'k' && side(p) == g.pos.turn)).flatten();
    // the square under the finger while a piece is carried
    let under = g.carry.and_then(|(x, y)| t.square(x, y));
    let opened = ms(g.picked_at);
    for (sq, &piece) in g.pos.board.iter().enumerate() {
        let (cx, cy) = t.center(sq);
        let (x, y) = (cx - t.cell / 2.0, cy - t.cell / 2.0);
        let tone = square_tone(g, sq, king);
        cv.fill(painted(x, y, t.cell, t.cell), tone);
        // where the picked piece may go: a point, or a bar over a piece that would be taken
        if let (Some(from), true) = (g.picked, g.targets().any(|m| m.to == sq)) {
            let last = g.last.is_some_and(|m| m.from == sq || m.to == sq) && king != Some(sq);
            let point = if last { bx.ink_1 } else { bx.accent };
            let k = motion::pop(opened, motion::far(from, sq)) * if under == Some(sq) { motion::POP_UNDER } else { 1.0 };
            if piece == b'.' {
                // a disc of 8 in the middle of its square, painted on whole pixels, grown round its middle
                let (px, py) = (css(cx - space::S4) + space::S4, css(cy - space::S4) + space::S4);
                disc(cv, px * fp::SCALE, py * fp::SCALE, space::S8 / 2.0 * k * fp::SCALE, point);
            } else if k > 0.0 {
                // a bar of 4 over the piece, 2 under the square's top, 22 % in from either side
                let full = painted(x + t.cell * TAKE_INSET, y + space::S2, t.cell * (1.0 - 2.0 * TAKE_INSET), space::S4);
                let (mx, my) = ((full.x0 + full.x1) as f32 / 2.0, (full.y0 + full.y1) as f32 / 2.0);
                let (w, h) = ((full.x1 - full.x0) as f32 * k, (full.y1 - full.y0) as f32 * k);
                let bar = Rect::new((mx - w / 2.0).round() as i32, (my - h / 2.0).round() as i32, (mx + w / 2.0).round() as i32, (my + h / 2.0).round() as i32);
                cv.round_rect(bar, fp::look().corner.inner * fp::SCALE, point);
            }
        }
        let afloat = (g.carry.is_some() && g.picked == Some(sq)) || g.flights.iter().any(|f| f.sq == sq) || g.back.is_some_and(|f| f.sq == sq);
        if !afloat {
            figure(cv, g.dots, pieces::Set::Board, piece, cx, cy, piece_side, 1.0, bx.ink_1, 1.0, tone);
        }
        if king == Some(sq) {
            // a king in check: an accent mark across the foot of its square
            cv.round_rect(painted(x + space::S4, y + t.cell - space::S2 - space::S2, t.cell - 2.0 * space::S4, space::S2), fp::look().corner.inner * fp::SCALE, bx.accent);
        }
    }
    // what is on its way stands over the board
    for flight in &g.flights {
        let piece = g.pos.board[flight.sq];
        let (cx, cy) = t.center(flight.sq);
        let (to_go, scale) = if flight.carried {
            // set down on its point: it stands there already and only settles to its size
            motion::settle(ms(flight.at)).map_or((0.0, 1.0), |(_, scale)| (0.0, scale))
        } else {
            motion::glide(ms(flight.at), flight.lift).unwrap_or((0.0, 1.0))
        };
        figure(cv, g.dots, pieces::Set::Board, piece, cx + (flight.from.0 - cx) * to_go, cy + (flight.from.1 - cy) * to_go, piece_side, scale, bx.ink_1, 1.0, bx.ink_1);
    }
    // let go elsewhere: back to its square on `move`, from the hand's speed
    if let Some(b) = g.back {
        figure(cv, g.dots, pieces::Set::Board, g.pos.board[b.sq], b.x.value, b.y.value, piece_side, b.scale.value, bx.ink_1, 1.0, bx.ink_1);
    }
    if let Some(gone) = g.taken {
        if let Some((scale, seen)) = motion::taken(ms(gone.at), gone.waits) {
            let (cx, cy) = t.center(gone.sq);
            figure(cv, g.dots, pieces::Set::Board, gone.piece, cx, cy, piece_side, scale, bx.ink_1, seen, square_tone(g, gone.sq, king));
        }
    }
    if let (Some(sq), Some((x, y))) = (g.picked, g.carry) {
        let piece = g.pos.board[sq];
        figure(cv, g.dots, pieces::Set::Board, piece, x, y - motion::CARRY_LIFT, piece_side, motion::CARRY_SCALE, bx.ink_1, 1.0, bx.ink_1);
    }
    if t.studio {
        round_board(cv, t, fp::g().chassis);
    }
}

/// The sheet "The pawn becomes": four keys, one for each piece.
fn draw_sheet(g: &Game, cv: &mut Canvas, t: &Table) {
    let (gr, bx) = (fp::g(), fp::b());
    let shown = (1.0 - g.sheet.value / t.sheet_travel()).clamp(0.0, 1.0);
    veil(cv, cv.bounds(), gr.scrim, shown);
    let (top, key) = t.becomes(g.sheet.value);
    let high = fp::look().key;
    let grab = top - t.sheet_gap() - space::S4 - GRAB.1;
    cv.round_rect_alpha(fp::bounds((tokens::device::HANDSET.width - GRAB.0) / 2.0, grab, GRAB.0, GRAB.1), fp::look().corner.inner * fp::SCALE, bx.key, shown);
    // (the side that moved is the one whose pawn it is; after the choice the turn has passed)
    let white = g.promotion.map_or(g.pos.turn < 0, |_| g.pos.turn > 0);
    for (i, piece) in BECOMES.iter().enumerate() {
        let x = layout::MARGIN + i as f32 * (key + t.gap);
        fp::plate(cv, fp::bounds(x, top, key, high), bx.key);
        figure(cv, g.dots, pieces::Set::Pick, if white { piece.to_ascii_uppercase() } else { *piece }, x + key / 2.0, top + high / 2.0, size::CONTROL_MD, 1.0, bx.ink_1, 1.0, bx.key);
    }
}

/// (round 41) The deck in Studio: who the other side is as Studio's switch (a trough of 56,
/// #F0F0F0, corner 23; the thumb white, 19, 4 in, gliding; the word chosen ink 1, the other
/// ink 2), and New game the black key of 63 with a corner of 19, its word 14/20 in white.
fn draw_deck_studio(g: &Game, cv: &mut Canvas, f: &Typography, t: &Table) {
    let bx = fp::b();
    let (x, w, h) = (layout::MARGIN, FULL, t.seat_h);
    cv.round_rect(fp::studio::rect(x, t.seats, w, h), studio_look::CORNER * fp::SCALE, studio_look::TROUGH);
    let cell = (w - 2.0 * space::S4) / OTHERS.len() as f32;
    cv.round_rect(fp::studio::rect(x + space::S4 + g.seat.value * cell, t.seats + space::S4, cell, h - 2.0 * space::S4), studio_look::THUMB_CORNER * fp::SCALE, studio_look::THUMB);
    let label = fp::t().label;
    for (i, word) in OTHERS.iter().enumerate() {
        let left = x + space::S4 + i as f32 * cell;
        f.label_mid(cv, label, word, left, left + cell, t.seats + (h - label.line) / 2.0, if i == g.phone as usize { bx.ink_1 } else { bx.ink_2 });
    }
    // New game, gone down `travel` on the spring `press`, its word with it
    let travel = g.presses.travel(0, g.pressed);
    let (y, hk) = (t.new_game, t.new_h);
    let fill = if g.pressed { studio_look::KEY_PRESSED } else { studio_look::KEY };
    cv.round_rect(fp::studio::rect(x + travel, y + travel, w - 2.0 * travel, hk - 2.0 * travel), fp::studio::KEY_RADIUS * fp::SCALE, fill);
    let k = (hk - 2.0 * travel) / hk;
    let style = Style { size: label.size * k, line: label.line * k, ..label };
    f.label_mid(cv, style, "New game", x, x + w, y + (hk - style.line) / 2.0, studio_look::ON_KEY);
}

fn draw(g: &Game, cv: &mut Canvas, f: &Typography) {
    let t = table();
    parts::ground(cv);
    draw_bar(g, cv, f, -1, &t, t.black);
    draw_board(g, cv, &t);
    draw_bar(g, cv, f, 1, &t, t.white);
    if t.studio {
        draw_deck_studio(g, cv, f, &t);
    } else {
        parts::segmented(cv, f, layout::MARGIN, t.seats, FULL, &OTHERS, g.seat.value, g.phone as usize, false);
        parts::key_moving(cv, f, layout::MARGIN, t.new_game, FULL, t.new_h, "New game", None, Tone::Strong, g.pressed, g.presses.travel(0, g.pressed));
    }
    history_view::draw_entry(cv, f, t.seats);
    fp::home_indicator(cv);
    if g.sheet_shown {
        draw_sheet(g, cv, &t);
    }
}

fn main() {
    let mut screen = Screen::open().expect("display");
    let events = violet::events().expect("touch");
    let fonts = Typography::load();
    // who the other side is, as it was chosen last; how the figures are drawn
    let mut game = Game::new(violet::sys(&format!("get {PHONE_SETTING}")).trim() == "on");
    let (mut archived, can_save) = match history::load() {
        Ok(Some(saved)) => {
            game.pos = saved.replay.position;
            game.legal = saved.replay.legal;
            game.last = saved.replay.last;
            game.captured = saved.replay.captured;
            game.elapsed = saved.current.elapsed_secs.map(Duration::from_secs);
            game.record = saved.current;
            game.lit = [Fade::at(game.lit_now(-1)), Fade::at(game.lit_now(1))];
            (saved.archived, true)
        }
        Ok(None) => (Vec::new(), true),
        Err(error) => {
            eprintln!("chess: cannot load history: {error}");
            (Vec::new(), false)
        }
    };
    let mut last_save = (archived.len(), game.record.plies.len());
    let mut save_failed = !can_save;
    let mut history_view: Option<history_view::View> = None;
    let dots = || violet::sys(&format!("get {PIECES_SETTING}")).trim() == "dots";
    game.dots = dots();
    let mut cv = screen.canvas();
    let mut active = true;
    let mut down: Option<(f32, f32, Target)> = None;
    // the finger's samples by the touch's own times, for the speed a piece is let go with
    let mut trail = fp::spring::Tracker::default();
    let mut dirty = true;
    // woken by the timer, not by a touch; whether the last frame was still moving; what the
    // clocks and the lamp showed when the screen was last drawn
    let (mut woke, mut was_moving, mut drawn) = (false, false, None);
    let _ = violet::app_api::advertise(&["state", "move", "new_game"]);
    println!("chess: ready");
    loop {
        let moving = game.advance();
        // a timer's wake draws only when something moves (or has just come to rest) or what
        // time shows has changed: not on every look for the phone's move
        if std::mem::take(&mut woke) && (moving || was_moving || drawn != Some(game.face())) {
            dirty = true;
        }
        was_moving = moving;
        if active && dirty {
            if let Some(view) = &history_view {
                view.draw(&mut cv, &fonts, &archived, &game.record, save_failed);
            } else {
                draw(&game, &mut cv, &fonts);
            }
            screen.show_all(&cv);
            drawn = Some(game.face());
            dirty = false;
        }
        let revision = (archived.len(), game.record.plies.len());
        if can_save && revision != last_save {
            last_save = revision;
            save_failed = history::save(&archived, &game.record).is_err();
            dirty |= history_view.is_some();
        }
        // New game is turned on its spring as it is drawn (let go, or the finger slid off it
        // while it stood all the way down): it moves from this frame on, so the next frame is
        // asked for now, not on the next touch
        let moving = moving || game.presses.moving();
        // one frame at a time while something moves; else until the running clock shows its
        // next second, or the phone's part (its pause, its answer, its lamp) needs a look
        let wait = if moving {
            Some(violet::frame::due())
        } else {
            let now = Instant::now();
            let clock = game.running().map(|used| Duration::from_nanos(1_000_000_000 - u64::from(used.subsec_nanos())) + Duration::from_millis(1));
            let reply = game.reply_due(now).map(|at| at.saturating_duration_since(now) + Duration::from_millis(1));
            clock.into_iter().chain(reply).min()
        };
        let event = if let Some(wait) = wait.filter(|_| active) {
            match events.recv_timeout(wait) {
                Ok(e) => e,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    woke = true;
                    continue;
                }
                Err(_) => return,
            }
        } else {
            let Ok(e) = events.recv() else { return };
            e
        };
        if event.kind == device::LIFECYCLE {
            if event.focus_gained() {
                active = true;
                fp::refresh();
                game.dots = dots();
                dirty = true;
            } else if event.value == device::FOCUS_LOST {
                active = false;
            }
            game.carry = None;
            game.pressed = false;
            // (New game, held as the game went behind, is at rest when it is seen again)
            game.presses.clear();
            down = None;
            if let Some(view) = &mut history_view {
                view.cancel_touch();
            }
            continue;
        }
        if !active {
            continue;
        }
        if event.kind == device::APP_API {
            if let Ok(Some(request)) = violet::app_api::take() {
                let busy = down.is_some()
                    || game.carry.is_some()
                    || game.promotion.is_some()
                    || history_view.is_some();
                let (response, changed) =
                    game.handle_app_api(&mut archived, busy, &request.method, &request.payload);
                dirty |= changed;
                let _ = request.respond(response.as_bytes());
            }
            continue;
        }
        let (x, y) = (event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE);
        if let Some(view) = &mut history_view {
            if view.touch(event.kind, x, y, &archived, &game.record) {
                history_view = None;
            }
            dirty = true;
            continue;
        }
        match event.kind {
            device::TOUCH_DOWN => {
                let target = game.hit(x, y);
                game.pressed = target == Target::NewGame;
                dirty |= game.pressed;
                if game.pressed {
                    // New game is a strong key: felt as it goes down
                    fp::feel::key_down(Tone::Strong, false);
                }
                down = Some((x, y, target));
                trail.start(fp::scroll::stamp(event.t_us, Instant::now()), x, y);
            }
            device::TOUCH_MOVE => {
                let Some((sx, sy, target)) = down else { continue };
                trail.add(fp::scroll::stamp(event.t_us, Instant::now()), x, y);
                let gone = (x - sx).hypot(y - sy);
                if game.pressed && gone > tokens::press::CANCEL_DISTANCE {
                    game.pressed = false;
                    dirty = true;
                }
                // a piece of the side to move can be picked up and carried
                if let Target::Board(sq) = target {
                    if game.carry.is_some() || (gone > motion::CARRY_SLOP && side(game.pos.board[sq]) == game.pos.turn) {
                        if game.picked != Some(sq) {
                            game.choose(sq);
                        }
                        game.carry = Some((x, y));
                        dirty = true;
                    }
                }
            }
            device::TOUCH_UP => {
                let Some((sx, sy, target)) = down.take() else { continue };
                let pressed = std::mem::take(&mut game.pressed);
                if let (Some(from), Some(_)) = (game.picked, game.carry) {
                    // set down on a point, or let go and back to its square
                    let t = table();
                    let point = t.square(x, y).and_then(|sq| game.targets().copied().find(|m| m.to == sq));
                    match point {
                        Some(m) => game.go(m, true),
                        None => {
                            trail.add(fp::scroll::stamp(event.t_us, Instant::now()), x, y);
                            game.back = Some(Return::new(from, (x, y - motion::CARRY_LIFT), trail.velocity(), t.center(from)));
                        }
                    }
                    game.carry = None;
                } else if (x - sx).hypot(y - sy) < motion::CARRY_SLOP || (target == Target::NewGame && pressed) {
                    if target == Target::History {
                        history_view = Some(history_view::View::new(&archived, &game.record));
                    } else {
                        if target == Target::NewGame && !game.record.plies.is_empty() {
                            archived.push(std::mem::replace(&mut game.record, history::Record::new()));
                        }
                        game.tap(target);
                    }
                }
                dirty = true;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{hold_worn, settings_from, wear, PHONE_BASE};

    /// The look is one for the whole process: a test holds it while it runs (`hold_worn`), so
    /// one that wears Studio and one that wears Faceplate's own form never meet. A test that
    /// starts a second game already holds it.
    struct Worn(Option<std::sync::MutexGuard<'static, ()>>);

    thread_local! {
        static HOLDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    impl Drop for Worn {
        fn drop(&mut self) {
            if self.0.is_some() {
                HOLDING.with(|h| h.set(false));
            }
        }
    }

    fn worn(pairs: &[(&str, &str)]) -> Worn {
        let held = (!HOLDING.with(|h| h.get())).then(|| {
            let guard = hold_worn();
            HOLDING.with(|h| h.set(true));
            guard
        });
        wear(settings_from(pairs));
        Worn(held)
    }

    fn game() -> (Game, Worn) {
        let held = worn(&[]);
        (Game::new(false), held)
    }

    /// A game on the owner's phone: Studio (look.rs PHONE_BASE).
    fn studio_game() -> (Game, Worn) {
        let held = worn(PHONE_BASE);
        (Game::new(false), held)
    }

    fn at(name: &str) -> usize {
        let b = name.as_bytes();
        (b'8' - b[1]) as usize * 8 + (b[0] - b'a') as usize
    }

    /// A position with only these pieces on the board.
    fn set(g: &mut Game, pieces: &[(&str, u8)]) {
        g.pos.board = [b'.'; 64];
        for (square, piece) in pieces {
            g.pos.board[at(square)] = *piece;
        }
        g.legal = g.pos.moves();
    }

    /// New game goes down on the spring `press` (not 2 px in one frame) and comes back on it:
    /// frames run while it moves, none once it rests.
    #[test]
    fn new_game_goes_down_and_back_on_the_press_spring_and_then_rests() {
        let (mut g, _worn) = game();
        let f = Typography::load();
        let mut cv = Canvas::new(violet::W, violet::H);
        draw(&g, &mut cv, &f);
        assert!(!g.advance(), "nothing moves before the touch");
        g.pressed = true;
        draw(&g, &mut cv, &f);
        assert!(g.advance(), "frames while it goes down");
        std::thread::sleep(Duration::from_millis(30));
        let part = g.presses.travel(0, true);
        assert!(part > 0.0 && part < tokens::press::TRAVEL, "part of the way down: {part}");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!g.advance(), "held down, at rest");
        g.pressed = false;
        // (the loop looks at what moves before it draws: let go from all the way down the key
        // is turned only as it is drawn, so the loop asks again after drawing, `main`)
        assert!(!g.advance(), "not turned before it is drawn");
        draw(&g, &mut cv, &f);
        assert!(g.presses.moving(), "turned as it is drawn: the loop asks for the next frame");
        assert!(g.advance(), "frames while it comes back");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!g.advance() && g.presses.travel(0, false) == 0.0, "at rest it asks for no frames");
    }

    /// A carried piece let go off a point goes back on the spring `move` from where it was
    /// let go, setting off with the hand's speed (no fixed tween), and settles to its size.
    #[test]
    fn a_piece_let_go_off_a_point_goes_back_on_move_with_the_hands_speed() {
        let t0 = Instant::now();
        let mut b = Return::new(3, (200.0, 300.0), (900.0, -400.0), (60.0, 500.0));
        assert_eq!((b.x.velocity, b.y.velocity), (900.0, -400.0));
        assert_eq!(b.scale.value, motion::CARRY_SCALE);
        // a moment on it has gone on the way the hand threw it before it turns back
        let mut x = b.x;
        x.step(0.016, &spring::MOVE, 0.05);
        assert!(x.value > 200.0, "{}", x.value);
        // and in the end it stands on its square at its size
        let mut going = true;
        for ms in (16..3000).step_by(16) {
            going = b.advance(t0 + Duration::from_millis(ms));
            if !going {
                break;
            }
        }
        assert!(!going && b.x.value == 60.0 && b.y.value == 500.0 && b.scale.value == 1.0);
    }

    #[test]
    fn the_table_stands_where_the_reference_measures_it() {
        let _worn = worn(&[]);
        // handoff/screens/chess.json: Black's bar 108, the board 176, White's bar 516, the deck 672 and 724
        let t = table();
        assert_eq!((t.black, t.board, t.white, t.seats, t.new_game), (108.0, 176.0, 516.0, 672.0, 724.0));
        assert_eq!((t.bar, t.cell), (64.0, 42.0));
        assert_eq!(t.square(201.0, 449.0), Some(at("e2")));
        assert_eq!(t.square(12.0, 176.0), Some(at("a8")));
        assert_eq!(t.square(347.9, 511.9), Some(at("h1")));
        assert_eq!(t.square(180.0, 175.0), None);
        assert_eq!(t.center(at("e2")), (201.0, 449.0));
    }

    #[test]
    fn the_bar_of_the_side_to_move_is_lit_and_at_the_end_the_winners() {
        let (mut g, _worn) = game();
        assert_eq!((g.lit_now(1), g.lit_now(-1)), (1.0, 0.0));
        g.select(at("e2"));
        g.select(at("e4"));
        assert_eq!((g.lit_now(1), g.lit_now(-1)), (0.0, 1.0));
        // the fool's mate: f3 e5 g4 Qh4
        let (mut g, _worn) = game();
        for (from, to) in [("f2", "f3"), ("e7", "e5"), ("g2", "g4"), ("d8", "h4")] {
            g.select(at(from));
            g.select(at(to));
        }
        assert!(g.over() && g.pos.check(g.pos.turn));
        assert_eq!((g.lit_now(1), g.lit_now(-1)), (0.0, 1.0), "Black has won: its bar is lit");
    }

    #[test]
    fn a_touch_picks_a_piece_and_a_second_moves_it() {
        let (mut g, _worn) = game();
        g.select(at("e2"));
        assert_eq!(g.picked, Some(at("e2")));
        assert_eq!(g.targets().map(|m| m.to).collect::<Vec<_>>(), vec![at("e3"), at("e4")]);
        // a square it may not go to puts it down again; a piece of the other side cannot be picked
        g.select(at("e6"));
        assert_eq!(g.picked, None);
        g.select(at("e7"));
        assert_eq!(g.picked, None);
        g.select(at("e2"));
        g.select(at("e4"));
        assert_eq!(g.pos.board[at("e4")], b'P');
        assert_eq!(g.flights.len(), 1);
        assert!(g.last.is_some_and(|m| m.from == at("e2") && m.to == at("e4")));
    }

    #[test]
    fn a_piece_lifted_ticks_and_a_move_is_felt_by_what_it_does() {
        use violet::faceplate::feel;
        feel::record(true);
        let (mut g, _worn) = game();
        g.select(at("e2"));
        assert_eq!(feel::take(), ["tick"]);
        g.select(at("e4"));
        assert_eq!(feel::take(), ["press"]);
        let mut felt = Vec::new();
        for (from, to) in [("d7", "d5"), ("e4", "d5")] {
            g.select(at(from));
            felt.extend(feel::take());
            g.select(at(to));
            felt.extend(feel::take());
        }
        assert_eq!(felt, ["tick", "press", "tick", "commit"]);
        // the fool's mate ends in success
        let (mut g, _worn) = game();
        for (from, to) in [("f2", "f3"), ("e7", "e5"), ("g2", "g4"), ("d8", "h4")] {
            g.select(at(from));
            g.select(at(to));
        }
        assert_eq!(feel::take().last(), Some(&"success"));
        assert_eq!(move_feel(false, true, true), "warning");
        // the other side: a tick only when the choice changes; New game commits
        g.tap(Target::Other(0));
        assert_eq!(feel::take(), Vec::<&str>::new());
        g.tap(Target::Other(1));
        g.tap(Target::NewGame);
        assert_eq!(feel::take(), ["tick", "commit"]);
        feel::record(false);
    }

    #[test]
    fn what_is_taken_is_kept_and_glides_away() {
        let (mut g, _worn) = game();
        for (from, to) in [("e2", "e4"), ("d7", "d5"), ("e4", "d5")] {
            g.select(at(from));
            g.select(at(to));
        }
        assert_eq!(g.captured, vec![b'p']);
        assert!(g.taken.is_some_and(|t| t.piece == b'p' && t.sq == at("d5") && t.waits));
        // the square it left 20 % orange, the square it reached 46 %
        let bx = fp::b();
        assert_eq!(square_tone(&g, at("e4"), None), blend(bx.key, bx.accent, LAST_FROM));
        assert_eq!(square_tone(&g, at("d5"), None), blend(bx.key, bx.accent, LAST_TO));
    }

    #[test]
    fn in_castling_the_rook_glides_too() {
        let king = |from: &str, to: &str| {
            let (mut g, _worn) = game();
            set(&mut g, &[("a8", b'r'), ("e8", b'k'), ("h8", b'r'), ("a1", b'R'), ("e1", b'K'), ("h1", b'R')]);
            let m = g.legal.iter().copied().find(|m| m.from == at(from) && m.to == at(to)).expect("castling is legal");
            (rook_of(g.pos.board[m.from], m), m)
        };
        assert_eq!(king("e1", "g1").0, Some((at("h1"), at("f1"))));
        assert_eq!(king("e1", "c1").0, Some((at("a1"), at("d1"))));
        // a king's single step and any other piece's move bring no rook
        let (none, m) = king("e1", "e2");
        assert_eq!(none, None);
        assert_eq!(rook_of(b'R', m), None);
    }

    #[test]
    fn white_is_the_outline_of_the_black_figure() {
        let rook = dots_of(b'r').unwrap();
        // the middle of the rook's body is lit all round: black draws it, white leaves it out
        assert!(dot(&rook, false, 4, 7));
        assert!(!dot(&rook, true, 4, 7));
        // its edge is drawn by both
        assert!(dot(&rook, false, 1, 7) && dot(&rook, true, 1, 7));
        assert!(!dot(&rook, false, 0, 0));
    }

    #[test]
    fn the_pieces_are_nine_dots_square() {
        // round 30: the nine-dot figures again (round 25's thirteen are withdrawn)
        assert_eq!(GRID, 9);
        for piece in *b"prnbqk" {
            let rows = dots_of(piece).unwrap();
            assert!(rows.iter().all(|r| r.len() == GRID), "{}", piece as char);
            // every figure stands on its foot: the last row is lit
            assert!(rows[GRID - 1].contains('#'));
        }
        // the king's cross: one dot at the top, in the middle
        assert_eq!(dots_of(b'k').unwrap()[0], "....#....");
        assert!(dots_of(b'x').is_none());
    }

    /// Make a move by two touches, as a player does.
    fn touch(g: &mut Game, from: &str, to: &str) {
        g.select(at(from));
        g.select(at(to));
    }

    /// Let the phone think, from `asked`, until it has its move (the thread is waited for).
    fn thought(g: &mut Game, asked: Instant) -> Instant {
        g.answer(asked);
        let began = asked + PAUSE;
        g.answer(began);
        let until = Instant::now() + Duration::from_secs(60);
        while g.reply.as_ref().is_some_and(|r| r.answer.is_none()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
            g.answer(began);
        }
        began
    }

    #[test]
    fn the_other_side_is_a_friend_or_the_phone() {
        let (mut g, _worn) = game();
        assert_eq!((name(false, 1), name(false, -1)), ("White", "Black"));
        assert_eq!((name(true, 1), name(true, -1)), ("You", "Violet"));
        // the deck: A friend at the left, Violet at the right (handoff/screens/chess-phone.json)
        let t = table();
        assert_eq!(g.hit(96.0, t.seats + 24.0), Target::Other(0));
        assert_eq!(g.hit(262.0, t.seats + 24.0), Target::Other(1));
        g.tap(Target::Other(1));
        assert!(g.phone);
        // a new game keeps it
        g.fresh();
        assert!(g.phone && g.pos.turn == 1);
    }

    #[test]
    fn the_phone_waits_thinks_and_answers_no_sooner_than_it_should() {
        let (mut g, _worn) = game();
        g.phone = true;
        touch(&mut g, "e2", "e4");
        assert!(g.its_turn());
        assert_eq!(word(&g, -1), "thinking");
        assert_eq!(word(&g, 1), "");
        // the board takes no touch while it is the phone's move
        assert_eq!(g.hit(201.0, 260.0), Target::Nothing);
        let asked = Instant::now();
        // in the pause it has not begun to think
        assert!(!g.answer(asked));
        assert!(!g.answer(asked + PAUSE - Duration::from_millis(1)));
        assert!(g.reply.as_ref().is_some_and(|r| r.thinking.is_none()));
        assert_eq!(g.reply_due(asked), Some(asked + Duration::from_millis(250)), "first its lamp steps");
        let began = thought(&mut g, asked);
        assert!(g.reply.as_ref().is_some_and(|r| r.answer.is_some()), "it has found its move");
        // found, it still waits until LEAST from when it began to think
        assert_eq!(g.reply_due(began), Some((began + LEAST).min(blink_next(asked, began))));
        assert!(!g.answer(began + LEAST - Duration::from_millis(1)));
        assert_eq!(g.pos.turn, -1);
        assert!(g.answer(began + LEAST));
        assert_eq!(g.pos.turn, 1, "it has moved; it is your move");
        assert!(!g.its_turn() && g.reply.is_none());
        assert!(g.last.is_some_and(|m| side(g.pos.board[m.to]) < 0), "it moved a piece of Black's");
        assert_eq!(word(&g, -1), "");
        // the board is yours again
        assert_eq!(g.hit(201.0, 449.0 - 42.0), Target::Board(at("e3")));
    }

    #[test]
    fn a_new_game_or_a_friend_forgets_the_move_the_phone_was_finding() {
        let (mut g, _worn) = game();
        g.phone = true;
        touch(&mut g, "e2", "e4");
        let asked = Instant::now();
        thought(&mut g, asked);
        g.set_other(false);
        assert!(!g.answer(asked + Duration::from_secs(5)));
        assert_eq!(g.pos.turn, -1, "Black is a friend now: nothing moved");
        assert_eq!(g.hit(201.0, 260.0), Target::Board(at("e6")));
        // chosen again while it is Black's move, the phone answers
        g.set_other(true);
        let asked = Instant::now();
        let began = thought(&mut g, asked);
        assert!(g.answer(began + LEAST));
        assert_eq!(g.pos.turn, 1);
        // and a new game in the middle of its thinking starts clean
        touch(&mut g, "d2", "d4");
        let asked = Instant::now();
        thought(&mut g, asked);
        g.fresh();
        assert!(!g.answer(asked + Duration::from_secs(5)));
        assert_eq!(g.pos.board, Position::default().board);
    }

    #[test]
    fn the_phones_lamp_blinks_in_two_hard_steps() {
        // lit for the first quarter of a second, put out for half, lit again
        assert!(blink_lit(0) && blink_lit(249));
        assert!(!blink_lit(250) && !blink_lit(749));
        assert!(blink_lit(750) && blink_lit(1000) && !blink_lit(1300));
        let t = Instant::now();
        assert_eq!(blink_next(t, t), t + Duration::from_millis(250));
        assert_eq!(blink_next(t, t + Duration::from_millis(250)), t + Duration::from_millis(750));
        assert_eq!(blink_next(t, t + Duration::from_millis(900)), t + Duration::from_millis(1250));
        assert_eq!(blink_next(t, t + Duration::from_millis(1800)), t + Duration::from_millis(2250));
    }

    #[test]
    fn while_the_phone_thinks_only_its_lamp_and_the_clocks_ask_for_a_drawing() {
        let (mut g, _worn) = game();
        assert_eq!(g.face(), (0, 0, None), "between friends there is no busy lamp");
        g.phone = true;
        touch(&mut g, "e2", "e4");
        g.answer(Instant::now());
        // lit for the first quarter of a second: nothing new to draw until it is put out
        assert_eq!(g.face().2, Some(true));
        assert_eq!(g.face(), g.face());
        g.reply.as_mut().unwrap().asked = Instant::now() - Duration::from_millis(300);
        assert_eq!(g.face().2, Some(false), "its step has changed");
        // its clock's seconds count too
        g.turn_start = Instant::now() - Duration::from_millis(1100);
        assert_eq!(g.face().1, 1);
    }

    #[test]
    fn the_phone_waits_the_handoffs_times() {
        assert_eq!(PAUSE, Duration::from_millis(260));
        assert_eq!(LEAST, Duration::from_millis(520));
    }

    #[test]
    fn a_pawn_on_the_far_row_asks_what_it_becomes() {
        let (mut g, _worn) = game();
        set(&mut g, &[("e8", b'k'), ("a7", b'P'), ("e1", b'K')]);
        g.select(at("a7"));
        g.select(at("a8"));
        assert!(g.promotion.is_some() && g.sheet_shown);
        assert_eq!(g.pos.board[at("a7")], b'P', "nothing has moved yet");
        // the second key of the sheet, where the sheet stands now (it is still rising): a rook
        let (top, key) = table().becomes(g.sheet.value);
        assert_eq!(g.hit(12.0 + key + 4.0 + 10.0, top + 10.0), Target::Become(1));
        g.tap(Target::Become(1));
        assert_eq!(g.pos.board[at("a8")], b'R');
        assert!(g.promotion.is_none());
        // the sheet goes down on the closing glide from where it stands, never past its place
        // (turned back in the first instant of its rise it can stand a rounding, a hundred
        // thousandth of a point, under the foot)
        let travel = table().sheet_travel();
        assert!(g.sheet.target == travel && g.sheet.moving());
        let t0 = Instant::now();
        let mut most: f32 = 0.0;
        for ms in (0..1000).step_by(8) {
            most = most.max(g.sheet.advance(t0 + Duration::from_millis(ms)));
        }
        assert!(most <= travel + 1e-3 && !g.sheet.moving(), "{most}");
    }

    #[test]
    fn the_sheet_rises_on_the_opening_glide() {
        let (mut g, _worn) = game();
        set(&mut g, &[("e8", b'k'), ("a7", b'P'), ("e1", b'K')]);
        g.select(at("a7"));
        let before = Instant::now();
        g.select(at("a8"));
        let t0 = Instant::now();
        let travel = table().sheet_travel();
        assert!(g.sheet.target == 0.0 && g.sheet.moving());
        // from rest under the foot: under a tenth of the way at the first frame, nine tenths or
        // more after one response, at rest within two, never past its place
        assert!(g.sheet.advance(before + Duration::from_millis(16)) > 0.9 * travel);
        assert!(g.sheet.advance(t0 + Duration::from_secs_f32(violet::faceplate::spring::GLIDE_OPEN)) <= 0.1 * travel);
        let (mut least, mut last) = (f32::MAX, travel);
        for ms in (0..700).step_by(8) {
            let v = g.sheet.advance(t0 + Duration::from_millis(ms));
            // (at its very start a rounding may put it a hundred thousandth of a point back)
            assert!(v <= last + 1e-3, "{v} after {last}");
            least = least.min(v);
            last = v;
        }
        assert!(least >= 0.0 && g.sheet.value == 0.0 && !g.sheet.moving());
    }

    /// The design's own rules and play on 176 positions (tools/chess_reference.mjs runs chess.js:
    /// games at random, castling both ways, taking in passing, a pawn about to become a queen,
    /// check, mate, stalemate).
    fn reference() -> Vec<(Position, bool, Vec<String>, String)> {
        include_str!("reference.txt")
            .lines()
            .map(|line| {
                let f: Vec<&str> = line.split(' ').collect();
                let pos = Position::of_parts(f[0], if f[1] == "w" { 1 } else { -1 }, f[2], f[3].parse().ok());
                let list = if f[5] == "-" { Vec::new() } else { f[5].split(',').map(String::from).collect() };
                (pos, f[4] == "1", list, f[6].to_string())
            })
            .collect()
    }

    fn named(m: &Move) -> String {
        format!("{}-{}{}", m.from, m.to, if m.promote { "q" } else { "" })
    }

    #[test]
    fn the_rules_are_the_designs() {
        let all = reference();
        assert_eq!(all.len(), 176);
        let (mut checks, mut mates, mut stalemates, mut queens, mut castles, mut passing) = (0, 0, 0, 0, 0, 0);
        for (pos, check, list, _) in &all {
            let moves: Vec<String> = pos.moves().iter().map(named).collect();
            // every legal move, in the order chess.js lists them (the phone searches them in it)
            assert_eq!(&moves, list, "{}", String::from_utf8_lossy(&pos.board));
            assert_eq!(pos.check(pos.turn), *check);
            checks += *check as usize;
            mates += (*check && list.is_empty()) as usize;
            stalemates += (!*check && list.is_empty()) as usize;
            queens += moves.iter().filter(|m| m.ends_with('q')).count();
            castles += pos.moves().iter().filter(|m| pos.board[m.from].eq_ignore_ascii_case(&b'k') && m.from.abs_diff(m.to) == 2).count();
            passing += pos.moves().iter().filter(|m| m.passing.is_some()).count();
        }
        assert!(checks >= 5 && mates >= 2 && stalemates >= 1 && queens >= 1 && castles >= 2 && passing >= 1, "{checks} {mates} {stalemates} {queens} {castles} {passing}");
    }

    #[test]
    fn violet_answers_as_the_design_does() {
        // depth 3, its chances held still: the first of its best, as chess.js with Math.random at 0
        for (pos, _, _, best) in reference() {
            let answer = think::think(&pos, think::DEPTH, &mut || 0.0).map_or("-".to_string(), |m| named(&m));
            assert_eq!(answer, best, "{}", String::from_utf8_lossy(&pos.board));
        }
    }

    #[test]
    fn the_words_say_check_mate_wins_and_no_move_left() {
        let (mut g, _worn) = game();
        assert_eq!((word(&g, 1), word(&g, -1)), ("", ""));
        // 1. e4 f6 2. Qh5+: Black is in check
        for (from, to) in [("e2", "e4"), ("f7", "f6"), ("d1", "h5")] {
            touch(&mut g, from, to);
        }
        assert!(g.pos.check(-1) && !g.over());
        assert_eq!((word(&g, -1), word(&g, 1)), ("check", ""));
        // the fool's mate: White is mated, Black wins; the clocks stop
        let (mut g, _worn) = game();
        for (from, to) in [("f2", "f3"), ("e7", "e5"), ("g2", "g4"), ("d8", "h4")] {
            touch(&mut g, from, to);
        }
        assert!(g.over());
        assert_eq!((word(&g, 1), word(&g, -1)), ("mate", "wins"));
        assert_eq!(g.running(), None);
        // stalemate: Black has no move and is not in check
        let (mut g, _worn) = game();
        let mut board = [b'.'; 64];
        for (square, piece) in [("a8", b'k'), ("c7", b'Q'), ("b6", b'K')] {
            board[at(square)] = piece;
        }
        g.pos = Position::of(std::str::from_utf8(&board).unwrap(), -1);
        g.legal = g.pos.moves();
        assert!(g.over() && !g.pos.check(-1));
        assert_eq!((word(&g, 1), word(&g, -1)), ("no move left", "no move left"));
        assert_eq!((g.lit_now(1), g.lit_now(-1)), (0.0, 0.0), "nobody has won: both bars are put out");
    }

    #[test]
    fn a_pawn_takes_in_passing_and_a_king_castles() {
        let (mut g, _worn) = game();
        for (from, to) in [("e2", "e4"), ("a7", "a6"), ("e4", "e5"), ("d7", "d5")] {
            touch(&mut g, from, to);
        }
        // e5 takes d5 in passing: the pawn on d5 is gone, White's pawn stands on d6
        touch(&mut g, "e5", "d6");
        assert_eq!((g.pos.board[at("d6")], g.pos.board[at("d5")]), (b'P', b'.'));
        assert_eq!(g.captured, vec![b'p']);
        // castling on the king's side once the squares between are empty
        let (mut g, _worn) = game();
        for (from, to) in [("e2", "e4"), ("e7", "e5"), ("g1", "f3"), ("b8", "c6"), ("f1", "c4"), ("g8", "f6")] {
            touch(&mut g, from, to);
        }
        touch(&mut g, "e1", "g1");
        assert_eq!((g.pos.board[at("g1")], g.pos.board[at("f1")], g.pos.board[at("h1")]), (b'K', b'R', b'.'));
        assert_eq!(g.flights.len(), 2, "the rook glides with the king");
    }

    #[test]
    fn studio_stands_where_the_owners_reference_measures_it() {
        // handoff/screens/owner-chess.json: Black's bar at 100.5, the board at 168.5 (344 from 8),
        // White's bar at 516.5, the switch at 665 (56 from 12), New game at 725 (63)
        let (g, _worn) = studio_game();
        let t = table();
        assert!(t.studio);
        assert_eq!((t.black, t.board, t.white, t.seats, t.new_game), (100.5, 168.5, 516.5, 665.0, 725.0));
        assert_eq!((t.left, t.width, t.cell, t.bar, t.seat_h, t.new_h), (8.0, 344.0, 43.0, 64.0, 56.0, 63.0));
        // the figures' boxes: 35.25 at 3.875 in each square (the browser's grid of 1/64 px)
        assert_eq!(on_square(t.cell), 35.25);
        assert_eq!(t.center(at("a8")), (29.5, 190.0));
        assert_eq!(t.square(8.0, 168.5), Some(at("a8")));
        assert_eq!(t.square(351.9, 512.4), Some(at("h1")));
        assert_eq!(t.square(7.9, 300.0), None);
        // what the browser paints: the bars and the board on whole pixels, a half rounded up
        assert_eq!((css(t.black), css(t.board), css(t.white)), (101.0, 169.0, 517.0));
        // the deck: A friend at the left, Violet at the right, New game under them
        assert_eq!(g.hit(96.0, 690.0), Target::Other(0));
        assert_eq!(g.hit(262.0, 690.0), Target::Other(1));
        assert_eq!(g.hit(180.0, 760.0), Target::NewGame);
        assert_eq!(g.hit(180.0, 723.0), Target::Nothing);
        // the sheet's keys: 81 square, 4 apart, their tops at 707, the grab line at 695
        let (top, key) = t.becomes(0.0);
        assert_eq!((top, key, top - t.sheet_gap() - space::S4 - GRAB.1), (707.0, 81.0, 695.0));
    }

    #[test]
    fn studio_squares_are_two_greys_and_the_last_move_leaves_no_mark() {
        // chess.js in Studio: the light squares #F4F4F4, the dark #DCDCDC, the picked #C4C4C4;
        // (9 Dec, faceplate 3c69650) the last move's squares keep their own grey, light or dark
        let (mut g, _worn) = studio_game();
        let tone = |g: &Game, name: &str| square_tone(g, at(name), None) & 0xffffff;
        assert_eq!((tone(&g, "a8"), tone(&g, "b8")), (0xF4F4F4, 0xDCDCDC));
        g.select(at("e2"));
        assert_eq!(tone(&g, "e2"), 0xC4C4C4);
        g.select(at("e4"));
        assert!(g.last.is_some());
        // e2 and e4 are light squares: both as they were
        assert_eq!((tone(&g, "e2"), tone(&g, "e4")), (0xF4F4F4, 0xF4F4F4));
        g.select(at("g8"));
        g.select(at("f6"));
        // g8 is light, f6 is dark
        assert_eq!((tone(&g, "g8"), tone(&g, "f6")), (0xF4F4F4, 0xDCDCDC));
        // the knight picked again on its dark square is the picked grey
        g.select(at("g1"));
        assert_eq!(tone(&g, "g1"), 0xC4C4C4);
    }

    #[test]
    fn studio_paints_the_bars_board_and_deck_as_the_reference() {
        // pixels of handoff/screens/owner-chess.png (device px): Black's bar waits (white, so the
        // page), White's is to move (#F0F0F0, rows 1034 to 1161), the board from 338 to 1025 with a
        // corner of 23 (its first pixel inside at 16, 338 is the page), the lamp of the side to move
        // black and the one that waits #0F0F0F, the switch's trough and thumb, New game black
        let (g, _worn) = studio_game();
        let f = Typography::load();
        let mut cv = Canvas::new(violet::W, violet::H);
        draw(&g, &mut cv, &f);
        let at = |x: i32, y: i32| cv.get(x, y) & 0xffffff;
        assert_eq!((at(400, 1033), at(400, 1034), at(400, 1161), at(400, 1162)), (0xFFFFFF, 0xF0F0F0, 0xF0F0F0, 0xFFFFFF));
        assert_eq!((at(400, 337), at(400, 338), at(400, 423), at(400, 424)), (0xFFFFFF, 0xF4F4F4, 0xF4F4F4, 0xDCDCDC));
        assert_eq!((at(16, 338), at(300, 1024)), (0xFFFFFF, 0xF4F4F4));
        assert_eq!((at(650, 1098), at(650, 266)), (0x000000, 0x0F0F0F));
        assert_eq!((at(30, 1360), at(100, 1360), at(600, 1360)), (0xF0F0F0, 0xFFFFFF, 0xF0F0F0));
        assert_eq!((at(100, 1460), at(100, 1560)), (0x000000, 0x000000));
    }

    #[test]
    fn app_api_reports_state_validates_moves_and_resets_games() {
        let (mut g, _worn) = game();
        let mut archived = Vec::new();

        // Initial state reports starting FEN and stays well inside MAX_PAYLOAD.
        let (state, dirty) = g.handle_app_api(&mut archived, false, "state", b"");
        assert!(!dirty && state.len() <= violet::app_api::MAX_PAYLOAD);
        assert!(state.contains("\"fen\":\"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w\""));
        assert!(state.contains("\"turn\":\"white\""));
        assert!(state.contains("\"opponent\":\"friend\""));
        assert!(state.contains("\"status\":\"open\""));
        assert!(state.contains("\"plies\":0"));
        assert!(state.contains("\"last\":null"));

        // Illegal move is rejected without changing state.
        let (bad, dirty) = g.handle_app_api(&mut archived, false, "move", b"e2e5");
        assert_eq!((bad.as_str(), dirty), ("illegal", false));
        assert_eq!(g.record.plies.len(), 0);

        // Legal UCI moves advance board, turn, last move, and ply count.
        let (after_w, dirty) = g.handle_app_api(&mut archived, false, "move", b"e2e4");
        assert!(dirty && after_w.contains("\"turn\":\"black\"") && after_w.contains("\"last\":\"e2e4\"") && after_w.contains("\"plies\":1"));
        let (after_b, dirty) = g.handle_app_api(&mut archived, false, "move", b"e7e5");
        assert!(dirty && after_b.contains("\"turn\":\"white\"") && after_b.contains("\"last\":\"e7e5\"") && after_b.contains("\"plies\":2"));

        // Busy, extra promotion piece on non-promotion move, or malformed payloads fail closed.
        assert_eq!(g.handle_app_api(&mut archived, true, "move", b"g1f3"), ("busy_or_invalid".into(), false));
        assert_eq!(g.handle_app_api(&mut archived, false, "move", b"g1f3q"), ("busy_or_invalid".into(), false));
        assert_eq!(g.handle_app_api(&mut archived, false, "state", b"extra"), ("busy_or_invalid".into(), false));
        assert_eq!(g.handle_app_api(&mut archived, false, "unknown", b""), ("unsupported".into(), false));

        // Explicit pawn underpromotion works via 5-char UCI.
        set(&mut g, &[("e7", b'P'), ("a1", b'K'), ("h8", b'k')]);
        let (promo, dirty) = g.handle_app_api(&mut archived, false, "move", b"e7e8n");
        assert!(dirty && g.pos.board[at("e8")] == b'N' && promo.contains("\"last\":\"e7e8\""));

        // new_game archives the finished/in-progress record and resets to start.
        let (reset, dirty) = g.handle_app_api(&mut archived, false, "new_game", b"");
        assert!(dirty && archived.len() == 1 && reset.contains("\"plies\":0") && reset.contains("\"last\":null"));

        // When Violet plays Black, move is refused on Black's turn.
        g.phone = true;
        let (_, moved) = g.handle_app_api(&mut archived, false, "move", b"e2e4");
        assert!(moved && g.its_turn());
        assert_eq!(g.handle_app_api(&mut archived, false, "move", b"e7e5"), ("busy_or_invalid".into(), false));
    }
}
