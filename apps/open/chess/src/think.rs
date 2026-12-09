//! The phone as the other side (round 25; `think` in Faceplate's chess.js, rule for rule).
//!
//! It looks `DEPTH` moves ahead (its own, yours, its own), each side taking the best it can
//! find (alpha-beta, the taking of pieces first: the most valuable victim by the least
//! valuable taker), and where the last of them takes a piece it looks on, up to four more,
//! until the taking is done, so it does not stop in the middle of an exchange. A position is
//! worth its pieces and a little for where they stand. Among the moves it thinks as good it
//! does not always play the same one. A pawn of its own that reaches the far row becomes a
//! queen. Nothing here draws or reads a clock: the frame loop runs it on a thread.
use crate::rules::{worth, Move, Position};
use violet::faceplate::interactions;

/// How many moves ahead it looks.
pub const DEPTH: i32 = interactions::chess::DEPTH as i32;
/// Where a move takes a piece it looks on this many more (chess.js: `quiet(pos, …, 4)`).
const QUIET: i32 = 4;
/// Moves it thinks as good: each root move gets up to this much at random (`Math.random() * 6`).
const NOISE: f32 = 6.0;
/// A king that could be taken: the move before was no move (chess.js 30000).
const KING_TAKEN: i32 = 30000;
/// Mated: with no move of its own that keeps the king, the sooner the worse (chess.js 29000).
const MATED: i32 = 29000;
/// A knight, bishop or queen toward the middle (chess.js `MID`).
const MID: [i32; 8] = [0, 1, 2, 3, 3, 2, 1, 0];

/// What a position is worth to the side to move (`worthOf`): its pieces, each a little more
/// where it stands well, minus the other side's.
pub fn worth_of(pos: &Position) -> i32 {
    let mut v = 0;
    for (i, &c) in pos.board.iter().enumerate() {
        if c == b'.' {
            continue;
        }
        let s = if c.is_ascii_uppercase() { 1 } else { -1 };
        let (x, y) = (i % 8, (i / 8) as i32);
        let ahead = if s == 1 { 7 - y } else { y };
        let kind = c.to_ascii_lowercase();
        let place = match kind {
            // a pawn the further it has come, more in the middle files
            b'p' => ahead * ahead * 2 + if (2..6).contains(&x) { ahead * 3 } else { 0 },
            // a knight or bishop toward the middle and off its first row
            b'n' | b'b' => (MID[x] + MID[y as usize]) * 6 - if ahead == 0 { 12 } else { 0 },
            b'q' => (MID[x] + MID[y as usize]) * 2,
            // a rook on the seventh
            b'r' => if ahead == 6 { 14 } else { 0 },
            // a king at home behind its pawns, and not out in the field
            b'k' => if ahead == 0 { if !(3..=5).contains(&x) { 22 } else { 0 } } else { -18 * ahead.min(3) },
            _ => 0,
        };
        v += s * (worth(c) + place);
    }
    v * i32::from(pos.turn)
}

/// The piece a move takes, or '.'.
fn victim(pos: &Position, m: &Move) -> u8 {
    pos.board[m.passing.unwrap_or(m.to)]
}

/// The moves in the order they are looked at (`order`): the taking of pieces first, the most
/// valuable victim by the least valuable taker; a pawn that becomes a queen after them.
fn order(pos: &Position, mut list: Vec<Move>) -> Vec<Move> {
    // (a stable sort, as the browser's)
    list.sort_by_key(|m| {
        let hit = victim(pos, m);
        std::cmp::Reverse(if hit == b'.' { if m.promote { 800 } else { 0 } } else { 10 * worth(hit) - worth(pos.board[m.from]) / 10 })
    });
    list
}

/// Only the taking of pieces, until there is none or it is no use (`quiet`).
fn quiet(pos: &Position, mut alpha: i32, beta: i32, left: i32) -> i32 {
    let stand = worth_of(pos);
    if stand >= beta || left == 0 {
        return stand;
    }
    alpha = alpha.max(stand);
    let takes: Vec<Move> = pos.pseudo().into_iter().filter(|m| pos.board[m.to] != b'.' || m.passing.is_some() || m.promote).collect();
    for m in order(pos, takes) {
        if pos.board[m.to].eq_ignore_ascii_case(&b'k') {
            return KING_TAKEN;
        }
        let v = -quiet(&pos.play(m, b'q'), -beta, -alpha, left - 1);
        if v >= beta {
            return v;
        }
        alpha = alpha.max(v);
    }
    alpha
}

/// Alpha-beta, `depth` moves ahead, then the taking of pieces (`search`).
fn search(pos: &Position, depth: i32, mut alpha: i32, beta: i32) -> i32 {
    if depth == 0 {
        return quiet(pos, alpha, beta, QUIET);
    }
    let (mut best, mut any) = (-MATED - depth, false);
    for m in order(pos, pos.pseudo()) {
        if pos.board[m.to].eq_ignore_ascii_case(&b'k') {
            return KING_TAKEN;
        }
        let v = -search(&pos.play(m, b'q'), depth - 1, -beta, -alpha);
        any |= v > -MATED;
        best = best.max(v);
        alpha = alpha.max(best);
        if alpha >= beta {
            break;
        }
    }
    // no move and not in check: stalemate
    if any || pos.check(pos.turn) { best } else { 0 }
}

/// The move the phone makes in this position (`think`): the best it finds; among moves it
/// thinks as good, not always the same one. `chance` gives a number in [0, 1) for each move.
/// A pawn it moves to the far row is played as a queen (`Position::play(m, b'q')`).
pub fn think(pos: &Position, depth: i32, chance: &mut impl FnMut() -> f32) -> Option<Move> {
    let mut best = None;
    let mut top = f32::NEG_INFINITY;
    for m in order(pos, pos.moves()) {
        let v = -search(&pos.play(m, b'q'), depth - 1, -KING_TAKEN - 1, KING_TAKEN + 1) as f32 + chance() * NOISE;
        if v > top {
            top = v;
            best = Some(m);
        }
    }
    best
}

/// A small generator of chances (xorshift64*), enough for choosing among equal moves. Seeded
/// with nought it is held still: every chance is nought, and among moves it thinks as good it
/// plays the first it looked at, as the reference does with `Math.random` held at 0 (the
/// owner-chess-violet scenes of tools/export-handoff.mjs; CHESS_SEED=0 on the Mac).
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    /// Held still: every chance nought.
    pub fn still(&self) -> bool {
        self.0 == 0
    }
    pub fn next(&mut self) -> f32 {
        if self.0 == 0 {
            return 0.0;
        }
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn at(name: &str) -> usize {
        let b = name.as_bytes();
        (b'8' - b[1]) as usize * 8 + (b[0] - b'a') as usize
    }

    /// A position from its pieces: ("e1", b'K') …
    fn board(pieces: &[(&str, u8)], turn: i8) -> Position {
        let mut b = [b'.'; 64];
        for (sq, p) in pieces {
            b[at(sq)] = *p;
        }
        Position::of(std::str::from_utf8(&b).unwrap(), turn)
    }

    fn answer(pos: &Position, seed: u64) -> Move {
        let mut chance = Chance::new(seed);
        think(pos, DEPTH, &mut || chance.next()).expect("a move")
    }

    #[test]
    fn the_numbers_are_the_handoffs() {
        assert_eq!(DEPTH, 3);
        assert_eq!(worth_of(&Position::default()), 0, "the opening is even");
        // a pawn more for White is worth about a pawn to White, and as much less to Black
        let mut pos = Position::default();
        pos.board[at("d7")] = b'.';
        assert!(worth_of(&pos) > 90);
        pos.turn = -1;
        assert!(worth_of(&pos) < -90);
    }

    #[test]
    fn the_chances_lie_between_nought_and_one() {
        let mut chance = Chance::new(7);
        let all: Vec<f32> = (0..2000).map(|_| chance.next()).collect();
        assert!(all.iter().all(|c| (0.0..1.0).contains(c)));
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        assert!((mean - 0.5).abs() < 0.05, "{mean}");
    }

    #[test]
    fn among_moves_it_thinks_as_good_it_does_not_always_play_the_same() {
        // as White in the opening the knights' moves to the middle are worth the same
        let pos = Position::default();
        let mut seen: Vec<(usize, usize)> = (1..40).map(|seed| answer(&pos, seed)).map(|m| (m.from, m.to)).collect();
        seen.sort();
        seen.dedup();
        assert!(seen.len() > 1, "{seen:?}");
    }

    #[test]
    fn it_takes_a_queen_that_is_left_hanging() {
        // Black's queen stands on d5 with nothing to guard it; White's rook looks at it down the file
        let pos = board(&[("e1", b'K'), ("d1", b'R'), ("a2", b'P'), ("e8", b'k'), ("d5", b'q'), ("h7", b'p')], 1);
        for seed in 1..6 {
            let m = answer(&pos, seed);
            assert_eq!((m.from, m.to), (at("d1"), at("d5")));
        }
        // and as Black, a queen left to its knight
        let pos = board(&[("g1", b'K'), ("e4", b'Q'), ("a2", b'P'), ("d8", b'k'), ("f6", b'n'), ("h7", b'p')], -1);
        let m = answer(&pos, 3);
        assert_eq!((m.from, m.to), (at("f6"), at("e4")));
    }

    #[test]
    fn it_does_not_take_a_pawn_that_loses_its_queen() {
        // the pawn on d5 is guarded by the pawn on e6: Qxd5 would lose the queen (the taking is followed to its end)
        let pos = board(&[("g1", b'K'), ("d1", b'Q'), ("e8", b'k'), ("d5", b'p'), ("e6", b'p'), ("h7", b'p')], 1);
        for seed in 1..6 {
            let m = answer(&pos, seed);
            assert!(!(m.from == at("d1") && m.to == at("d5")));
        }
    }

    #[test]
    fn it_finds_mate_in_one() {
        // the back row: Ra8 is mate
        let pos = board(&[("g1", b'K'), ("a1", b'R'), ("f2", b'P'), ("g2", b'P'), ("h2", b'P'), ("g8", b'k'), ("f7", b'p'), ("g7", b'p'), ("h7", b'p')], 1);
        for seed in 1..8 {
            let m = answer(&pos, seed);
            assert_eq!((m.from, m.to), (at("a1"), at("a8")));
            let after = pos.play(m, b'q');
            assert!(after.moves().is_empty() && after.check(after.turn));
        }
        // the fool's mate, found by Black: Qh4
        let mut pos = Position::default();
        for (from, to) in [("f2", "f3"), ("e7", "e5"), ("g2", "g4")] {
            let m = pos.moves().into_iter().find(|m| m.from == at(from) && m.to == at(to)).unwrap();
            pos = pos.play(m, b'q');
        }
        let m = answer(&pos, 11);
        assert_eq!((m.from, m.to), (at("d8"), at("h4")));
    }

    #[test]
    fn its_pawn_on_the_far_row_becomes_a_queen() {
        let pos = board(&[("h3", b'K'), ("a8", b'k'), ("b2", b'p')], -1);
        let m = answer(&pos, 5);
        assert!(m.promote, "it pushes the pawn");
        assert_eq!(pos.play(m, b'q').board[m.to], b'q');
    }

    #[test]
    fn it_never_plays_an_illegal_move() {
        // random games from the opening; at many of their positions the phone is asked
        let mut chance = Chance::new(2025);
        let mut asked = 0;
        for game in 0..12 {
            let mut pos = Position::default();
            for ply in 0..60 {
                let legal = pos.moves();
                if legal.is_empty() {
                    assert!(think(&pos, 1, &mut || chance.next()).is_none(), "no move: no answer");
                    break;
                }
                if (ply + game) % 6 == 0 {
                    // the full depth now and then, one move ahead elsewhere: both must be legal
                    let depth = if ply % 18 == 0 { DEPTH } else { 1 };
                    let m = think(&pos, depth, &mut || chance.next()).expect("a move while there is one");
                    assert!(legal.iter().any(|l| l.from == m.from && l.to == m.to), "game {game} ply {ply}: {m:?}");
                    asked += 1;
                }
                let pick = legal[(chance.next() * legal.len() as f32) as usize % legal.len()];
                pos = pos.play(pick, b'q');
            }
        }
        assert!(asked > 80, "{asked}");
    }

    #[test]
    fn it_answers_in_a_sane_time() {
        // the opening and a middle game (the Italian, both sides out); a debug build on the Mac
        let mut pos = Position::default();
        let t = Instant::now();
        answer(&pos, 1);
        let opening = t.elapsed();
        for (from, to) in [("e2", "e4"), ("e7", "e5"), ("g1", "f3"), ("b8", "c6"), ("f1", "c4"), ("f8", "c5"), ("d2", "d3"), ("g8", "f6"), ("c2", "c3"), ("d7", "d6")] {
            let m = pos.moves().into_iter().find(|m| m.from == at(from) && m.to == at(to)).unwrap();
            pos = pos.play(m, b'q');
        }
        let t = Instant::now();
        answer(&pos, 1);
        let middle = t.elapsed();
        // and a sharp middle game where much can be taken ("Kiwipete"), for either side: the
        // taking is followed to its end, so this is where it thinks longest
        let sharp = "r...k..rp.ppqpb.bn..pnp....PN....p..P.....N..Q.pPPPBBPPPR...K..R";
        let t = Instant::now();
        answer(&Position::of(sharp, 1), 1);
        answer(&Position::of(sharp, -1), 1);
        let tactics = t.elapsed() / 2;
        eprintln!("the phone thinks: opening {opening:?}, middle game {middle:?}, sharp {tactics:?}");
        let limit = if cfg!(debug_assertions) { Duration::from_secs(20) } else { Duration::from_secs(2) };
        assert!(opening < limit && middle < limit && tactics < limit, "opening {opening:?}, middle game {middle:?}, sharp {tactics:?}");
    }
}
