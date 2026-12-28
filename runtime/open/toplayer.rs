//! The phone's top edge without the screen or seL4 (topedge.rs joins it to them): what it says of its
//! frames, how they are laid over the app in front, and the news that waits for it. Host tests:
//! tests/integration/scenarios/topedge.rs.
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

use super::fog::Fog;

/// Lay a row of the edge over the frame's (its pixels are multiplied by their opacity); the rest of the screen steps back.
pub use super::motion_draw::pixels::{lay_over, step_back};

const WIDTH: u32 = 720;
const HEIGHT: u32 = 1600;
const MOST_NEWS: usize = 48;

/// The time and the charge as always; beside a small shape (no fade under them, the signal steps
/// aside); not at all, a large one covers them.
pub const BAND_PLAIN: u16 = 0;
pub const BAND_EARS: u16 = 1;
pub const BAND_AWAY: u16 = 2;
/// The edge is there and at rest: Display draws its black round the camera.
pub const BAND_REST: u16 = 3;
/// Beside a small shape that is wider: Wi-Fi steps aside too, the time and the charge stay.
pub const BAND_NARROW: u16 = 4;
/// How much of it is gone is said as well, each a part of 15, so that nothing of the band goes or comes at once: all of it (from bit 4 on), the
/// signal (8), Wi-Fi (12). Without this bit each of the above says it whole.
pub const BAND_FADES: u16 = 8;
/// What it says of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub rows: u32,
    pub keep: u32,
    pub band: u16,
    pub grip: [i32; 4],
    pub all: bool,
    /// Where the page is out of focus, because Violet looks at it (fog.rs).
    pub fog: Option<Fog>,
    /// From this row on something stands at the foot of the glass as well (Violet at the thumb), and where a finger is that's. `HEIGHT`: nothing does.
    pub foot: u32,
    pub hold: [i32; 4],
}
impl Default for Place {
    fn default() -> Self {
        Place { rows: 0, keep: 256, band: BAND_PLAIN, grip: [0; 4], all: false, fog: None, foot: HEIGHT, hold: [0; 4] }
    }
}

impl Place {
    /// The words after a frame's own six (`PresentRect`): ROWS KEEP BAND X0 Y0 X1 Y1 ALL AT DEEP MILK FOOT X0 Y0 X1 Y1, little endian. KEEP: how much of its
    /// light the rest of the screen keeps, of 256. AT DEEP MILK: `Fog`. FOOT: the first row of what stands at the foot (0 or 1600: nothing), and where a finger is that's.
    pub fn read(bytes: &[u8]) -> Option<Place> {
        let bytes = bytes.get(..4 * Self::WORDS)?;
        let n = |k: usize| i32::from_le_bytes([bytes[4 * k], bytes[4 * k + 1], bytes[4 * k + 2], bytes[4 * k + 3]]);
        let grip = [n(3), n(4), n(5), n(6)];
        let foot = if (1..HEIGHT as i32).contains(&n(11)) { n(11) as u32 } else { HEIGHT };
        Some(Place { rows: n(0).clamp(0, HEIGHT as i32) as u32, keep: n(1).clamp(0, 256) as u32, band: Self::band(n(2)), grip, all: n(7) != 0, fog: Fog::read(n(8), n(9), n(10)), foot, hold: [n(12), n(13), n(14), n(15)] })
    }
    pub const WORDS: usize = 16;
    /// Nothing of it is at the head of the glass: Display draws the black round the camera then, whatever stands at the foot.
    pub fn rests(&self) -> bool {
        self.rows == 0 && self.band == BAND_PLAIN
    }
    /// What it says of the band, as Display is told it (what is at rest is the runtime's to say).
    fn band(word: i32) -> u16 {
        let kind = match word as u16 & 7 {
            k @ (BAND_PLAIN | BAND_EARS | BAND_AWAY | BAND_NARROW) if (0..=0xffff).contains(&word) => k,
            _ => return BAND_PLAIN,
        };
        if word as u16 & BAND_FADES != 0 { kind | word as u16 & 0xfff8 } else { kind }
    }
    /// The rows that must be composed again when this place takes the place of `was`, for a frame
    /// whose own change is `r`.
    pub fn touched(&self, was: &Place, r: [u32; 4]) -> [u32; 4] {
        let r = self.changed(was, r);
        if self.fog == was.fog {
            return r;
        }
        // (where the blur was and where it is)
        let empty = r[0] >= r[2] || r[1] >= r[3];
        [self.fog, was.fog].iter().flatten().map(Fog::rows).filter(|[a, b]| a < b).fold(r, |r, [a, b]| if empty && r[1] >= r[3] { [0, a, WIDTH, b] } else { [0, r[1].min(a), WIDTH, r[3].max(b)] })
    }
    fn changed(&self, was: &Place, r: [u32; 4]) -> [u32; 4] {
        if self.keep != was.keep {
            return [0, 0, WIDTH, HEIGHT];
        }
        // (a shape that grew or shrank changes its sides too, not only its foot)
        let head = if self.rows != was.rows { [0, 0, WIDTH, self.rows.max(was.rows)] } else { [r[0], r[1], r[2], r[3].min(self.rows.max(r[1]))] };
        if self.foot == HEIGHT && was.foot == HEIGHT {
            return head;
        }
        // (and what stands at the foot in the same way, from there up; between the two is the page's alone)
        let foot = if self.foot != was.foot { [0, self.foot.min(was.foot), WIDTH, HEIGHT] } else { [r[0], r[1].max(self.foot.min(r[3])), r[2], r[3]] };
        match (head[1] < head[3], foot[1] < foot[3]) {
            (true, true) => [head[0].min(foot[0]), head[1].min(foot[1]), head[2].max(foot[2]), head[3].max(foot[3])],
            (false, true) => foot,
            _ => head,
        }
    }
    /// `home`: Home is in front. What stands at the foot, or may be pulled up out of the glass's lower edge there, is for a finger on Home alone: in an application the foot is the way Home, from the moment it is in front, whatever the
    /// edge has not heard yet. `flies`: a window is on its way into Home, and a finger takes that, where nothing of the edge is seen.
    pub fn owns(&self, x: i32, y: i32, home: bool, flies: bool) -> bool {
        let on = |r: &[i32; 4]| x >= r[0] && y >= r[1] && x < r[2] && y < r[3];
        self.all || on(&self.grip) || home && (!flies || self.seen()) && on(&self.hold)
    }
    /// Something of it is on the glass. (A finger may be its own where nothing is seen of it.)
    pub fn seen(&self) -> bool {
        Place { hold: [0; 4], ..*self } != Place::default()
    }
}

/// The way of the finger that Home has: when it pulls Home down past its top the edge is told all of it, and at a flick the
/// finger is gone by the time Home has seen that it was one.
#[derive(Default)]
pub struct Trail {
    /// (microseconds, x, y), the oldest first; when it lifted.
    way: VecDeque<(u64, i32, i32)>,
    lifted: Option<u64>,
}
/// A step of that way, as the edge hears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Down(u64, i32, i32),
    Move(u64, i32, i32),
    Up(u64, i32, i32),
}
impl Trail {
    const KEPT: usize = 32;
    /// So long after it lifted (microseconds) it is still the finger that pulled.
    const FRESH: u64 = 400_000;
    pub fn down(&mut self, t: u64, x: i32, y: i32) {
        self.way.clear();
        self.lifted = None;
        self.way.push_back((t, x, y));
    }
    pub fn moved(&mut self, t: u64, x: i32, y: i32) {
        // (where it began stays)
        if self.way.len() >= Self::KEPT {
            self.way.remove(1);
        }
        self.way.push_back((t, x, y));
    }
    pub fn up(&mut self, t: u64) {
        self.lifted = Some(t);
    }
    /// The way from row `from` on, as if it had come out of the glass at the top; none: there is no such finger. Given once.
    pub fn pulled(&mut self, from: i32, now: u64) -> Vec<Step> {
        let way = core::mem::take(&mut self.way);
        let lifted = self.lifted.take();
        let Some(&(t, x, _)) = way.front().filter(|_| lifted.is_none_or(|l| now.saturating_sub(l) < Self::FRESH)) else { return Vec::new() };
        let mut out = Vec::from([Step::Down(t, x, 0)]);
        out.extend(way.iter().skip(1).filter(|p| p.2 > from).map(|&(t, x, y)| Step::Move(t, x, y - from)));
        if let (Some(l), Some(&(_, x, y))) = (lifted, way.back()) {
            out.push(Step::Up(l, x, (y - from).max(0)));
        }
        out
    }
}

/// What stands said, and by which process: it is said again to an edge that had to start anew, and taken back when whoever
/// said it is gone (`bye`; the edge lets a timer run on).
/// The second: when it was last said that something was copied. The third: whether the phone is put away.
#[derive(Default)]
pub struct Said(Vec<(u32, String, String)>, u64, bool);
const MOST_SAID: usize = 24;
/// That something was copied, in the words the agent says it in (`violet::top::copied` says why it is one line of the phone's own, and holds the
/// two together); and at most once in so long (ns), whoever says it.
const COPIED: &str = "copied {\"w\":\"Copied\",\"m\":\"check\",\"stay\":2}";
const COPIED_EVERY: u64 = 500_000_000;
/// Under this key stands what is only tried until the phone is locked (`violet::top::Say::tries`).
const TRIED: &str = "try";
impl Said {
    /// Whether the phone is put away now: its screen is off, or it is locked (a question over the page is neither). As that begins, whoever let
    /// something be tried is told so, like an answer: it knows of nothing itself while another application is in front.
    pub fn put_away(&mut self, away: bool) -> Option<&'static str> {
        let was = core::mem::replace(&mut self.2, away);
        (away && !was && self.of(TRIED).is_some()).then_some("try lock")
    }
    /// `top copied`, from process `pid`; `rest` is what came with it, and nothing may. What the edge hears of it, if anything.
    pub fn copied(&mut self, pid: u32, rest: &str, now: u64) -> Result<Option<String>, &'static str> {
        if !rest.trim().is_empty() {
            return Err("error usage: top copied\n");
        }
        Ok(self.copies(now).then(|| {
            self.say(pid, "copied", COPIED);
            String::from("say ") + COPIED
        }))
    }
    /// Whether it is said now: not if it was a moment ago.
    pub fn copies(&mut self, now: u64) -> bool {
        let fresh = self.1 == 0 || now.saturating_sub(self.1) >= COPIED_EVERY;
        if fresh {
            self.1 = now.max(1);
        }
        fresh
    }
    /// `KEY WORDS`, or `KEY` alone to take it back.
    pub fn say(&mut self, pid: u32, key: &str, line: &str) {
        self.0.retain(|s| s.1 != key);
        if line.len() > key.len() {
            if self.0.len() >= MOST_SAID {
                self.0.remove(0);
            }
            self.0.push((pid, String::from(key), String::from(line)));
        }
    }
    pub fn of(&self, key: &str) -> Option<u32> {
        self.0.iter().find(|s| s.1 == key).map(|s| s.0)
    }
    pub fn over(&mut self, key: &str) {
        self.0.retain(|s| s.1 != key);
    }
    /// What is still said by nobody that is alive, once.
    pub fn left<'a>(&'a mut self, alive: impl Fn(u32) -> bool + 'a) -> impl Iterator<Item = String> + 'a {
        self.0.iter_mut().filter_map(move |s| {
            if s.0 == 0 || alive(s.0) {
                return None;
            }
            s.0 = 0;
            Some(String::from("bye ") + &s.1)
        })
    }
    pub fn again(&self) -> impl Iterator<Item = String> + '_ {
        self.0.iter().map(|s| String::from("say ") + &s.2)
    }
}

/// What the edge hears of the volume, as Audio last had it: `volume LEVEL MAX` where a slider somewhere set it; `volume LEVEL MAX key up MS`, or `key down MS`, while one of the phone's own keys is down, for so many milliseconds
/// by now: as it is pressed, and with every step it goes on; and `volume LEVEL MAX key` once it is let go of, or where one was pressed so shortly that nobody saw it down. (So its line runs on with a key that is held, and
/// ends where that is let go of: services/audio/keys.rs.)
#[derive(Default)]
pub struct Volume(Option<Loud>);
#[derive(Clone, Copy, PartialEq)]
struct Loud {
    level: u32,
    presses: u8,
    key: i8,
    /// Nobody saw the glass since: what the keys did meanwhile is over, and is not told as theirs.
    old: bool,
}
impl Volume {
    /// `key`: which one is down (1 louder, -1 quieter), and for how long.
    pub fn hears(&mut self, level: u32, max: u32, presses: u8, key: Option<(i8, u16)>) -> Option<String> {
        let now = Loud { level, presses, key: key.map_or(0, |k| k.0), old: false };
        let was = self.0.replace(now)?;
        if now == (Loud { old: false, ..was }) {
            return None;
        }
        let say = alloc::format!("volume {} {}", level, max);
        match key {
            _ if was.old => (was.level != level).then_some(say),
            Some((way, held)) => Some(alloc::format!("{} key {} {}", say, if way > 0 { "up" } else { "down" }, held)),
            None if was.presses != presses || was.key != 0 => Some(say + " key"),
            None => Some(say),
        }
    }
    /// The glass is out of sight.
    pub fn unseen(&mut self) {
        if let Some(l) = &mut self.0 {
            l.old = true;
        }
    }
}

/// What happened since the edge last asked, the oldest first.
#[derive(Default)]
pub struct News(VecDeque<String>);
impl News {
    /// A line; what it has not read yet of the same thing is old. (Two notes are two notes.)
    pub fn add(&mut self, line: String) {
        fn head(l: &str) -> &str {
            let words = if l.starts_with("say ") { 2 } else { 1 };
            l.match_indices(' ').nth(words - 1).map_or(l, |(i, _)| &l[..i])
        }
        if !line.starts_with("note ") {
            self.0.retain(|l| head(l) != head(&line));
        }
        if self.0.len() >= MOST_NEWS {
            self.0.pop_front();
        }
        self.0.push_back(line);
    }
    pub fn take(&mut self) -> String {
        self.0.drain(..).fold(String::new(), |out, l| out + &l + "\n")
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
}
