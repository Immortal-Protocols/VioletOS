//! Position, legal moves and material search from Faceplate's chess.js. a8 is square zero.
const START: &[u8; 64] = b"rnbqkbnrpppppppp................................PPPPPPPPRNBQKBNR";
const KNIGHT: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];
const KING: [(i8, i8); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
const DIAGONAL: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
const STRAIGHT: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
pub fn side(c: u8) -> i8 {
    if c == b'.' {
        0
    } else if c.is_ascii_uppercase() {
        1
    } else {
        -1
    }
}
pub fn worth(c: u8) -> i32 {
    match c.to_ascii_lowercase() {
        b'p' => 100,
        b'n' => 320,
        b'b' => 330,
        b'r' => 500,
        b'q' => 900,
        b'k' => 20000,
        _ => 0,
    }
}
fn square(x: i8, y: i8) -> Option<usize> {
    ((0..8).contains(&x) && (0..8).contains(&y)).then(|| (y * 8 + x) as usize)
}
#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub from: usize,
    pub to: usize,
    pub promote: bool,
    rook: Option<(usize, usize)>,
    pub passing: Option<usize>,
    double: bool,
}
impl Move {
    fn new(from: usize, to: usize) -> Self {
        Self {
            from,
            to,
            promote: false,
            rook: None,
            passing: None,
            double: false,
        }
    }
}
#[derive(Clone)]
pub struct Position {
    pub board: [u8; 64],
    pub turn: i8,
    castle: u8,
    ep: Option<usize>,
}
impl Default for Position {
    fn default() -> Self {
        Self {
            board: *START,
            turn: 1,
            castle: 15,
            ep: None,
        }
    }
}
impl Position {
    fn attacked(&self, from: usize, by: i8) -> bool {
        let (x, y) = ((from % 8) as i8, (from / 8) as i8);
        let is = |i, j, t| {
            square(i, j).is_some_and(|sq| {
                side(self.board[sq]) == by && self.board[sq].to_ascii_lowercase() == t
            })
        };
        if is(x - 1, y + by, b'p') || is(x + 1, y + by, b'p') {
            return true;
        }
        for (steps, t) in [(&KNIGHT, b'n'), (&KING, b'k')] {
            if steps.iter().any(|&(dx, dy)| is(x + dx, y + dy, t)) {
                return true;
            }
        }
        for (lines, t) in [(&DIAGONAL, b'b'), (&STRAIGHT, b'r')] {
            for &(dx, dy) in lines {
                let (mut i, mut j) = (x + dx, y + dy);
                while let Some(sq) = square(i, j) {
                    let c = self.board[sq];
                    if c != b'.' {
                        if side(c) == by
                            && (c.to_ascii_lowercase() == t || c.to_ascii_lowercase() == b'q')
                        {
                            return true;
                        }
                        break;
                    }
                    i += dx;
                    j += dy;
                }
            }
        }
        false
    }
    pub fn check(&self, colour: i8) -> bool {
        let king = if colour > 0 { b'K' } else { b'k' };
        self.board
            .iter()
            .position(|&piece| piece == king)
            .is_none_or(|sq| self.attacked(sq, -colour))
    }
    /// Every move the side to play may make.
    pub fn moves(&self) -> Vec<Move> {
        let mut out = self.pseudo();
        out.retain(|m| !self.play(*m, b'q').check(self.turn));
        out
    }
    /// The moves before it is asked whether they leave the king to be taken (`moves(pos,
    /// false)` in chess.js): what the phone searches, as the reference's think() does.
    pub fn pseudo(&self) -> Vec<Move> {
        let mut out = Vec::new();
        for (from, &c) in self.board.iter().enumerate() {
            if side(c) != self.turn {
                continue;
            }
            let (x, y) = ((from % 8) as i8, (from / 8) as i8);
            let kind = c.to_ascii_lowercase();
            if kind == b'p' {
                let dy = -self.turn;
                let promo = y + dy == 0 || y + dy == 7;
                if let Some(to) = square(x, y + dy).filter(|&n| self.board[n] == b'.') {
                    out.push(Move {
                        promote: promo,
                        ..Move::new(from, to)
                    });
                    if (y == 6 && self.turn == 1) || (y == 1 && self.turn == -1) {
                        if let Some(two) = square(x, y + 2 * dy).filter(|&n| self.board[n] == b'.')
                        {
                            out.push(Move {
                                double: true,
                                ..Move::new(from, two)
                            })
                        }
                    }
                }
                for dx in [-1, 1] {
                    if let Some(to) = square(x + dx, y + dy) {
                        if side(self.board[to]) == -self.turn {
                            out.push(Move {
                                promote: promo,
                                ..Move::new(from, to)
                            })
                        } else if self.ep == Some(to) {
                            out.push(Move {
                                passing: Some((to as isize + 8 * self.turn as isize) as usize),
                                ..Move::new(from, to)
                            })
                        }
                    }
                }
            } else if kind == b'n' || kind == b'k' {
                for &(dx, dy) in if kind == b'n' { &KNIGHT } else { &KING } {
                    if let Some(to) =
                        square(x + dx, y + dy).filter(|&n| side(self.board[n]) != self.turn)
                    {
                        out.push(Move::new(from, to))
                    }
                }
                if kind == b'k' && !self.attacked(from, -self.turn) {
                    let (row, ks, qs) = if self.turn > 0 { (56, 1, 2) } else { (0, 4, 8) };
                    if self.castle & ks != 0
                        && self.board[row + 5..row + 7] == *b".."
                        && !self.attacked(row + 5, -self.turn)
                    {
                        out.push(Move {
                            rook: Some((row + 7, row + 5)),
                            ..Move::new(from, row + 6)
                        })
                    }
                    if self.castle & qs != 0
                        && self.board[row + 1..row + 4] == *b"..."
                        && !self.attacked(row + 3, -self.turn)
                    {
                        out.push(Move {
                            rook: Some((row, row + 3)),
                            ..Move::new(from, row + 2)
                        })
                    }
                }
            } else {
                for (lines, t) in [(&DIAGONAL, b'b'), (&STRAIGHT, b'r')] {
                    if kind != t && kind != b'q' {
                        continue;
                    }
                    for &(dx, dy) in lines {
                        let (mut i, mut j) = (x + dx, y + dy);
                        while let Some(to) = square(i, j) {
                            if side(self.board[to]) == self.turn {
                                break;
                            }
                            out.push(Move::new(from, to));
                            if self.board[to] != b'.' {
                                break;
                            }
                            i += dx;
                            j += dy;
                        }
                    }
                }
            }
        }
        out
    }
    /// A position with only these pieces, `board` written from a8 to h1 as in chess.js
    /// (capitals are White), no castling and nothing to take in passing.
    #[cfg(test)]
    pub fn of(board: &str, turn: i8) -> Self {
        Self { board: board.as_bytes().try_into().expect("64 squares"), turn, castle: 0, ep: None }
    }

    /// A position as chess.js keeps one: the board, the side to move, castling as `KQkq` (any
    /// of them), the square that may be taken in passing.
    #[cfg(test)]
    pub fn of_parts(board: &str, turn: i8, castle: &str, ep: Option<usize>) -> Self {
        let castle = castle.bytes().map(|c| match c { b'K' => 1, b'Q' => 2, b'k' => 4, b'q' => 8, _ => 0 }).sum();
        Self { board: board.as_bytes().try_into().expect("64 squares"), turn, castle, ep }
    }
    pub fn play(&self, m: Move, promotion: u8) -> Self {
        let mut next = self.clone();
        let c = next.board[m.from];
        next.board[m.to] = if m.promote {
            if self.turn > 0 {
                promotion.to_ascii_uppercase()
            } else {
                promotion
            }
        } else {
            c
        };
        next.board[m.from] = b'.';
        if let Some(taken) = m.passing {
            next.board[taken] = b'.';
        }
        if let Some((a, b)) = m.rook {
            next.board[b] = next.board[a];
            next.board[a] = b'.';
        }
        next.castle &= match c {
            b'K' => !3,
            b'k' => !12,
            _ => 255,
        };
        for (sq, bit) in [(56, 2), (63, 1), (0, 8), (7, 4)] {
            if m.from == sq || m.to == sq {
                next.castle &= !bit;
            }
        }
        next.turn = -self.turn;
        next.ep = m.double.then_some((m.from + m.to) / 2);
        next
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn count(p: &Position, depth: usize) -> usize {
        if depth == 0 {
            return 1;
        }
        p.moves()
            .iter()
            .map(|&m| count(&p.play(m, b'q'), depth - 1))
            .sum()
    }
    #[test]
    fn opening_positions_match_the_handoff() {
        let initial = Position::default();
        assert_eq!(
            (count(&initial, 1), count(&initial, 2), count(&initial, 3)),
            (20, 400, 8902)
        );
    }
    #[test]
    fn a_position_with_castling_and_taking_in_passing_counts_as_known() {
        // "Kiwipete" (r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq -):
        // 48, 2039 and 97862 positions one, two and three moves on (none of them promote)
        let p = Position {
            board: *b"r...k..rp.ppqpb.bn..pnp....PN....p..P.....N..Q.pPPPBBPPPR...K..R",
            turn: 1,
            castle: 15,
            ep: None,
        };
        assert_eq!((count(&p, 1), count(&p, 2), count(&p, 3)), (48, 2039, 97862));
    }
    #[test]
    fn the_moves_are_the_searched_moves_that_keep_the_king() {
        let p = Position::default();
        let pseudo = p.pseudo();
        assert_eq!(pseudo.len(), 20);
        let mut q = Position::default();
        for m in [(52, 36), (12, 28), (59, 31), (11, 19)] {
            let m = q.moves().into_iter().find(|x| (x.from, x.to) == m).unwrap();
            q = q.play(m, b'q');
        }
        // Qh5 pins f7; every legal move is among the searched ones
        assert!(q.moves().iter().all(|m| q.pseudo().iter().any(|s| (s.from, s.to) == (m.from, m.to))));
    }
}
