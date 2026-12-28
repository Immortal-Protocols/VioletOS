use crate::rules::{Move, Position};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};

const SAVE: &str = "/data/chess.hist";
const SAVE_TEMP: &str = "/data/chess.h.tmp";
const PGN: &str = "/data/chess.pgn";
const PGN_TEMP: &str = "/data/chess.pgn.tmp";
const VERSION: &str = "VCH1";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ResultMark {
    #[default]
    Open,
    White,
    Black,
    Draw,
}

impl ResultMark {
    pub fn from_position(position: &Position, legal: &[Move]) -> Self {
        if !legal.is_empty() {
            Self::Open
        } else if !position.check(position.turn) {
            Self::Draw
        } else if position.turn < 0 {
            Self::White
        } else {
            Self::Black
        }
    }

    pub fn pgn(self) -> &'static str {
        match self {
            Self::Open => "*",
            Self::White => "1-0",
            Self::Black => "0-1",
            Self::Draw => "1/2-1/2",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Unfinished",
            Self::White => "White wins",
            Self::Black => "Black wins",
            Self::Draw => "Draw",
        }
    }
}

pub struct Ply {
    coordinates: String,
    pub san: String,
}

impl Ply {
    pub fn new(position: &Position, legal: &[Move], m: Move, promotion: u8) -> Self {
        let kind = position.board[m.from].to_ascii_uppercase();
        let capture = position.board[m.to] != b'.' || m.passing.is_some();
        let mut coordinates = String::new();
        square(&mut coordinates, m.from);
        square(&mut coordinates, m.to);
        if m.promote {
            coordinates.push(promotion as char);
        }

        let mut san = String::new();
        if kind == b'K' && m.from.abs_diff(m.to) == 2 {
            san.push_str(if m.to > m.from { "O-O" } else { "O-O-O" });
            return Self { coordinates, san };
        }
        if kind == b'P' {
            if capture {
                san.push(file(m.from));
            }
        } else {
            san.push(kind as char);
            let mut ambiguous = false;
            let mut same_file = false;
            let mut same_rank = false;
            for other in legal.iter().filter(|other| {
                other.to == m.to
                    && other.from != m.from
                    && position.board[other.from] == position.board[m.from]
            }) {
                ambiguous = true;
                same_file |= other.from % 8 == m.from % 8;
                same_rank |= other.from / 8 == m.from / 8;
            }
            if ambiguous {
                if !same_file || same_rank {
                    san.push(file(m.from));
                }
                if same_file {
                    san.push(rank(m.from));
                }
            }
        }
        if capture {
            san.push('x');
        }
        square(&mut san, m.to);
        if m.promote {
            san.push('=');
            san.push(promotion.to_ascii_uppercase() as char);
        }
        Self { coordinates, san }
    }

    pub fn finish(&mut self, after: &Position, legal: &[Move]) {
        if after.check(after.turn) {
            self.san.push(if legal.is_empty() { '#' } else { '+' });
        }
    }
}

fn file(index: usize) -> char {
    (b'a' + (index % 8) as u8) as char
}

fn rank(index: usize) -> char {
    (b'8' - (index / 8) as u8) as char
}

fn square(text: &mut String, index: usize) {
    text.push(file(index));
    text.push(rank(index));
}

fn parse_square(file: u8, rank: u8) -> Option<usize> {
    if (b'a'..=b'h').contains(&file) && (b'1'..=b'8').contains(&rank) {
        Some(usize::from(b'8' - rank) * 8 + usize::from(file - b'a'))
    } else {
        None
    }
}

pub struct Record {
    pub plies: Vec<Ply>,
    pub result: ResultMark,
    pub elapsed_secs: [u64; 2],
    day: i64,
    opponents: u8,
}

impl Record {
    pub fn new() -> Self {
        Self::at_day(violet::time::now_utc().div_euclid(86_400))
    }

    fn at_day(day: i64) -> Self {
        Self {
            plies: Vec::new(),
            result: ResultMark::Open,
            elapsed_secs: [0; 2],
            day,
            opponents: 0,
        }
    }

    pub fn add(&mut self, ply: Ply, position: &Position, legal: &[Move], played_by_violet: bool) {
        if position.turn > 0 {
            self.opponents |= if played_by_violet { 2 } else { 1 };
        }
        self.plies.push(ply);
        self.result = ResultMark::from_position(position, legal);
    }

    pub fn black(&self) -> &'static str {
        match self.opponents {
            2 => "Violet",
            3 => "Violet / Friend",
            1 => "Friend",
            _ => "?",
        }
    }

    pub fn date(&self) -> String {
        let (year, month, day) = violet::time::civil(self.day);
        format!("{year:04}.{month:02}.{day:02}")
    }

    /// Its day in words.
    pub fn day_said(&self) -> String {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        match violet::time::now_utc().div_euclid(86_400) - self.day {
            0 => "Today".into(),
            1 => "Yesterday".into(),
            _ => {
                let (_, month, day) = violet::time::civil(self.day);
                format!("{day} {}", MONTHS[(month as usize).clamp(1, 12) - 1])
            }
        }
    }

    pub fn pgn(&self) -> String {
        let result = self.result.pgn();
        let mut text = format!(
            "[Event \"VioletOS Chess\"]\n[Site \"VioletOS\"]\n[Date \"{}\"]\n[Round \"?\"]\n[White \"You\"]\n[Black \"{}\"]\n[Result \"{result}\"]\n\n",
            self.date(), self.black(),
        );
        let mut line = Line {
            text: &mut text,
            width: 0,
        };
        for (index, pair) in self.plies.chunks(2).enumerate() {
            line.word(&format!("{}. {}", index + 1, pair[0].san));
            if let Some(black) = pair.get(1) {
                line.word(&black.san);
            }
        }
        line.word(result);
        text.push('\n');
        text
    }
}

struct Line<'a> {
    text: &'a mut String,
    width: usize,
}

impl Line<'_> {
    fn word(&mut self, word: &str) {
        if self.width > 0 {
            if self.width + 1 + word.len() > 79 {
                self.text.push('\n');
                self.width = 0;
            } else {
                self.text.push(' ');
                self.width += 1;
            }
        }
        self.text.push_str(word);
        self.width += word.len();
    }
}

pub struct Replay {
    pub position: Position,
    pub legal: Vec<Move>,
    pub last: Option<Move>,
    pub captured: Vec<u8>,
}

impl Default for Replay {
    fn default() -> Self {
        let position = Position::default();
        let legal = position.moves();
        Self {
            position,
            legal,
            last: None,
            captured: Vec::new(),
        }
    }
}

fn read_game(line: &str) -> Option<(Record, Replay)> {
    let mut parts = line.splitn(5, ':');
    let day = parts.next()?.parse().ok()?;
    // Bound the stored date before using it in calendar arithmetic.
    if !(0..=2_932_896).contains(&day) {
        return None;
    }
    let opponents = parts.next()?.parse().ok()?;
    if opponents > 3 {
        return None;
    }
    let mut record = Record::at_day(day);
    for elapsed in &mut record.elapsed_secs {
        *elapsed = parts.next()?.parse::<u32>().ok()?.into();
    }
    let mut replay = Replay::default();
    for uci in parts.next()?.split_ascii_whitespace() {
        let (from, to, promotion) = match uci.as_bytes() {
            [a, b, c, d] => (parse_square(*a, *b)?, parse_square(*c, *d)?, None),
            [a, b, c, d, p @ (b'q' | b'r' | b'b' | b'n')] => {
                (parse_square(*a, *b)?, parse_square(*c, *d)?, Some(*p))
            }
            _ => return None,
        };
        let m = replay
            .legal
            .iter()
            .copied()
            .find(|m| m.from == from && m.to == to && m.promote == promotion.is_some())?;
        let piece = promotion.unwrap_or(b'q');
        let mut ply = Ply::new(&replay.position, &replay.legal, m, piece);
        let captured = replay.position.board[m.passing.unwrap_or(m.to)];
        if captured != b'.' {
            replay.captured.push(captured);
        }
        replay.position = replay.position.play(m, piece);
        replay.legal = replay.position.moves();
        ply.finish(&replay.position, &replay.legal);
        record.plies.push(ply);
        replay.last = Some(m);
    }
    record.opponents = opponents;
    record.result = ResultMark::from_position(&replay.position, &replay.legal);
    replay.captured.sort_by_key(|p| -crate::rules::worth(*p));
    Some((record, replay))
}

pub struct Saved {
    pub archived: Vec<Record>,
    pub current: Record,
    pub replay: Replay,
}

fn decode(text: &str) -> Option<Saved> {
    let mut lines = text.lines();
    if lines.next()? != VERSION {
        return None;
    }
    let mut lines = lines.peekable();
    let mut archived = Vec::new();
    while let Some(line) = lines.next() {
        let (record, replay) = read_game(line)?;
        if lines.peek().is_none() {
            return Some(Saved {
                archived,
                current: record,
                replay,
            });
        }
        if record.plies.is_empty() {
            return None;
        }
        archived.push(record);
    }
    None
}

pub fn load() -> io::Result<Option<Saved>> {
    match fs::read_to_string(SAVE) {
        Ok(text) => decode(&text)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid chess history")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn encode(archived: &[Record], current: &Record) -> String {
    let mut text = format!("{VERSION}\n");
    for game in archived.iter().chain(std::iter::once(current)) {
        let [white, black] = game.elapsed_secs;
        let _ = write!(text, "{}:{}:{white}:{black}:", game.day, game.opponents);
        for ply in &game.plies {
            text.push_str(&ply.coordinates);
            text.push(' ');
        }
        text.push('\n');
    }
    text
}

fn write_atomic(temp: &str, path: &str, text: &str) -> io::Result<()> {
    let mut file = File::create(temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

pub fn save(archived: &[Record], current: &Record) -> io::Result<()> {
    write_atomic(SAVE_TEMP, SAVE, &encode(archived, current))
}

pub fn export(pgn: &str) -> io::Result<()> {
    write_atomic(PGN_TEMP, PGN, pgn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_round_trips_and_exports_the_game_result() {
        let (finished, _) = read_game("20000:2:10:5:f2f3 e7e5 g2g4 d8h4").unwrap();
        let (ongoing, _) = read_game("20001:1:20:7:e2e4 a7a6 e4e5 d7d5 e5d6").unwrap();
        let saved = decode(&encode(&[finished], &ongoing)).unwrap();

        let pgn = saved.archived[0].pgn();
        assert!(pgn.contains("[Black \"Violet\"]"));
        assert!(pgn.contains("[Result \"0-1\"]"));
        assert!(pgn.ends_with("1. f3 e5 2. g4 Qh4# 0-1\n"));
        assert!(saved
            .current
            .pgn()
            .ends_with("1. e4 a6 2. e5 d5 3. exd6 *\n"));
        assert_eq!(
            saved.replay.position.board[parse_square(b'd', b'5').unwrap()],
            b'.'
        );
        assert_eq!(saved.replay.captured, b"p");
        assert_eq!(saved.replay.position.turn, -1);
        assert_eq!(saved.current.elapsed_secs, [20, 7]);
    }

    #[test]
    fn san_handles_disambiguation_castling_and_underpromotion() {
        let notation = |position: Position, from, to, promotion| {
            let legal = position.moves();
            let m = legal
                .iter()
                .copied()
                .find(|m| m.from == from && m.to == to)
                .unwrap();
            Ply::new(&position, &legal, m, promotion).san
        };
        let position = Position::of_parts(
            "....k........................................N...........N..K...",
            1,
            "",
            None,
        );
        assert_eq!(notation(position, 57, 51, b'q'), "Nbd2");

        let position = Position::of_parts(
            "....k...................................................R...K..R",
            1,
            "KQ",
            None,
        );
        assert_eq!(notation(position.clone(), 60, 62, b'q'), "O-O");
        assert_eq!(notation(position, 60, 58, b'q'), "O-O-O");

        let position = Position::of_parts(
            "....k...P...................................................K...",
            1,
            "",
            None,
        );
        assert_eq!(notation(position, 8, 0, b'n'), "a8=N");
    }

    #[test]
    fn invalid_history_does_not_load_as_an_empty_game() {
        assert!(decode("VCH0\n1:1:0:0:e2e4\n").is_none());
        assert!(decode("VCH1\n1:1:0:0:e2e5\n").is_none());
        assert!(decode("VCH1\n1:1:0:0:e2e4q\n").is_none());
        assert!(decode("VCH1\n1:1:0:0:\n2:1:0:0:e2e4\n").is_none());
        assert!(decode("VCH1\n1:1:0:0:\n").is_some());
    }
}
