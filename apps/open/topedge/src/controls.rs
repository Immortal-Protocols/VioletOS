//! What can stand in the control center, and where it does (28 December 2026, the owner: "I want to have the option to customize this bar by adding or removing controls from it").
//!
//! Four places in a row, six rows at the most. A round key takes one, or two with its name in it; the lines of the light and the sound take a row. Where nothing stands there is a gap, and a row with nothing in it is none while one only uses it (panel.rs `plan_of`).
//! Everything here does something on this phone at once, or opens what it is called by; what does not is not in the list.
//!
//! All of it is one setting, `fp.controls`: a letter for each place (`+` behind it: it takes two), a point for a gap, `-` between two rows ("wbnd-L-S" is how the phone comes). One that cannot be read is none, and the phone is as it comes.

pub const COLS: usize = 4;
pub const ROWS: usize = 6;
/// So many places a key takes with its name in it.
pub const WIDE: usize = 2;

/// What a touch on it does (edge.rs `uses`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Does {
    Wifi,
    Bluetooth,
    Night,
    Dark,
    /// The light (0) or the sound (1): a line.
    Line(usize),
    Silent,
    /// Violet, told what for (`ui.agent`).
    Violet(&'static str),
    Lock,
    /// A timer of so many seconds; and once it runs it ends.
    Timer(u32),
    Opens(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct Control {
    letter: u8,
    pub sign: &'static str,
    pub title: &'static str,
    pub does: Does,
}
const fn of(letter: u8, sign: &'static str, title: &'static str, does: Does) -> Control {
    Control { letter, sign, title, does }
}

/// All there are, by how often one reaches for them: so they stand where one is chosen. (A letter is for good: it is what a phone has written down.)
pub const ALL: [Control; 17] = [
    of(b'w', "wifi", "Wi-Fi", Does::Wifi),
    of(b'b', "blue", "Bluetooth", Does::Bluetooth),
    of(b'n', "night", "Night light", Does::Night),
    of(b'd', "dark", "Dark pages", Does::Dark),
    of(b'L', "sun", "Brightness", Does::Line(0)),
    of(b'S', "mute", "Volume", Does::Line(1)),
    of(b'm', "mute", "Silent", Does::Silent),
    of(b't', "mic", "Talk", Does::Violet("talk")),
    of(b'i', "timer", "5 minutes", Does::Timer(300)),
    of(b'q', "sums", "Calculator", Does::Opens("/apps/calculator")),
    of(b'e', "page", "Notes", Does::Opens("/apps/notes")),
    of(b'r', "voice", "Recorder", Does::Opens("/apps/recorder")),
    of(b'c', "build", "Build", Does::Violet("build")),
    of(b'k', "lock", "Lock", Does::Lock),
    of(b'p', "fork", "Mod", Does::Violet("mod")),
    of(b'o', "keys", "Write", Does::Violet("write")),
    of(b'a', "needle", "Compass", Does::Opens("/apps/compass")),
];
pub const NIGHT: usize = 2;
pub const LIGHT: usize = 4;
pub const SOUND: usize = 5;

impl Control {
    /// What stands in it where it takes two places, `wide` of which there are for that: its name, or the first word of that.
    pub fn name(&self, fits: impl Fn(&str) -> bool) -> &'static str {
        if fits(self.title) { self.title } else { self.title.split(' ').next().unwrap_or(self.title) }
    }
    /// How many places it takes at first.
    pub const fn takes(&self) -> usize {
        if matches!(self.does, Does::Line(_)) { COLS } else { 1 }
    }
    pub const fn is_line(&self) -> bool {
        self.takes() == COLS
    }
}

/// Where something stands: its row, its first place in that, and how many it takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub row: usize,
    pub col: usize,
    pub takes: usize,
}
impl Place {
    /// It is the last of its row: it grows to the left.
    pub fn ends_row(&self) -> bool {
        self.col + self.takes == COLS
    }
    pub fn touches(&self, o: &Place) -> bool {
        self.row == o.row && self.col < o.col + o.takes && o.col < self.col + self.takes
    }
    fn far(&self, o: &Place) -> f32 {
        1.4 * self.row.abs_diff(o.row) as f32 + self.col.abs_diff(o.col) as f32
    }
}
/// Every place something of that size may have, row by row.
fn places(takes: usize) -> impl Iterator<Item = Place> {
    (0..ROWS).flat_map(move |row| (0..=COLS - takes).map(move |col| Place { row, col, takes }))
}

/// Which stand there, each once, and where.
#[derive(Clone, Debug)]
pub struct Layout(Vec<(usize, Place)>);

/// (In whatever order they came there.)
impl PartialEq for Layout {
    fn eq(&self, o: &Layout) -> bool {
        self.0.len() == o.0.len() && self.0.iter().all(|one| o.0.contains(one))
    }
}

impl Default for Layout {
    fn default() -> Self {
        Layout::read(Self::USUAL).unwrap_or(Layout(Vec::new()))
    }
}
impl Layout {
    /// As the phone comes.
    pub const USUAL: &'static str = "wbnd-L-S";

    /// None: nothing was written down, or nothing one can read.
    pub fn read(text: &str) -> Option<Layout> {
        if text.trim().is_empty() {
            return None;
        }
        let mut all: Vec<(usize, Place)> = Vec::new();
        for (row, line) in text.trim().split('-').enumerate() {
            let mut col = 0;
            let mut letters = line.bytes().peekable();
            while let Some(letter) = letters.next() {
                if letter == b'.' {
                    col += 1;
                    continue;
                }
                let what = ALL.iter().position(|c| c.letter == letter).filter(|w| all.iter().all(|(o, _)| o != w))?;
                let wide = letters.next_if_eq(&b'+').is_some();
                let takes = if ALL[what].is_line() { COLS } else if wide { WIDE } else { 1 };
                if row >= ROWS || col + takes > COLS {
                    return None;
                }
                all.push((what, Place { row, col, takes }));
                col += takes;
            }
            if col > COLS {
                return None;
            }
        }
        Some(Layout(all))
    }
    /// One word, always. (With nothing in it, it is "-".)
    pub fn write(&self) -> String {
        let mut rows = Vec::new();
        for row in 0..self.rows() {
            let (mut line, mut col) = (String::new(), 0);
            let mut there: Vec<_> = self.0.iter().filter(|(_, p)| p.row == row).collect();
            there.sort_by_key(|(_, p)| p.col);
            for (what, p) in there {
                (col..p.col).for_each(|_| line.push('.'));
                line.push(ALL[*what].letter as char);
                if p.takes == WIDE {
                    line.push('+');
                }
                col = p.col + p.takes;
            }
            rows.push(line);
        }
        let all = rows.join("-");
        if all.is_empty() { "-".into() } else { all }
    }

    pub fn all(&self) -> &[(usize, Place)] {
        &self.0
    }
    pub fn of(&self, what: usize) -> Option<Place> {
        self.0.iter().find(|(w, _)| *w == what).map(|(_, p)| *p)
    }
    /// The row under the last one that has something in it.
    pub fn rows(&self) -> usize {
        self.0.iter().map(|(_, p)| p.row + 1).max().unwrap_or(0)
    }
    pub fn is_free(&self, p: &Place) -> bool {
        self.0.iter().all(|(_, o)| !o.touches(p))
    }
    pub fn without(&self, what: usize) -> Layout {
        Layout(self.0.iter().copied().filter(|(w, _)| *w != what).collect())
    }
    /// One more, in the first place that is free. (If there is none for a line, what is there closes up: a line needs a row for itself.)
    pub fn with(&self, what: usize) -> Option<Layout> {
        let takes = ALL.get(what)?.takes();
        let put = |l: &Layout| {
            let p = places(takes).find(|p| l.is_free(p))?;
            let mut all = l.without(what).0;
            all.push((what, p));
            Some(Layout(all))
        };
        put(self).or_else(|| put(&self.closed_up()))
    }
    /// A key takes so many places from now on: to the right of where it is, or, where it ends at the row's end, to the left of that. What stands there gives way.
    pub fn sized(&self, what: usize, takes: usize) -> Option<Layout> {
        let p = self.of(what).filter(|_| !ALL[what].is_line())?;
        self.moved(what, Place { col: if p.ends_row() { COLS - takes } else { p.col }, takes, ..p })
    }
    /// Without a gap: in the order in which one reads them.
    fn closed_up(&self) -> Layout {
        let mut there = self.0.clone();
        there.sort_by_key(|(_, p)| (p.row, p.col));
        let mut all = Layout(Vec::new());
        for (what, p) in there {
            if let Some(at) = places(p.takes).find(|at| all.is_free(at)) {
                all.0.push((what, at));
            }
        }
        all
    }
    /// `what` comes to stand at `to`, and what stands there gives way: each to the place nearest to its own, that which was left first. Nothing else moves. None: there is no room for that.
    pub fn moved(&self, what: usize, to: Place) -> Option<Layout> {
        let was = self.of(what);
        if to.col + to.takes > COLS || to.row >= ROWS {
            return None;
        }
        let (mut stays, mut gives): (Vec<_>, Vec<_>) = self.without(what).0.into_iter().partition(|(_, p)| !p.touches(&to));
        stays.push((what, to));
        let mut all = Layout(stays);
        gives.sort_by_key(|(_, p)| (p.row, p.col));
        for (other, p) in gives {
            let left = |at: &Place| if was.is_some_and(|w| w.touches(at)) { -0.6 } else { 0.0 };
            let at = places(p.takes).filter(|at| all.is_free(at)).min_by(|a, b| (a.far(&p) + left(a)).total_cmp(&(b.far(&p) + left(b))))?;
            all.0.push((other, at));
        }
        Some(all)
    }
}

#[cfg(test)]
mod tests;
