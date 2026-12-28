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
    pub group: usize,
    pub does: Does,
}
const fn of(letter: u8, sign: &'static str, title: &'static str, group: usize, does: Does) -> Control {
    Control { letter, sign, title, group, does }
}

/// They stand in these where one is chosen.
pub const GROUPS: [&str; 4] = ["Phone", "Light and sound", "Violet", "Apps"];
/// All there are. (A letter is for good: it is what a phone has written down.)
pub const ALL: [Control; 17] = [
    of(b'w', "wifi", "Wi-Fi", 0, Does::Wifi),
    of(b'b', "blue", "Bluetooth", 0, Does::Bluetooth),
    of(b'n', "night", "Night light", 1, Does::Night),
    of(b'd', "dark", "Dark pages", 1, Does::Dark),
    of(b'L', "sun", "Brightness", 1, Does::Line(0)),
    of(b'S', "mute", "Volume", 1, Does::Line(1)),
    of(b'm', "mute", "Silent", 1, Does::Silent),
    of(b't', "mic", "Talk", 2, Does::Violet("talk")),
    of(b'c', "build", "Build", 2, Does::Violet("build")),
    of(b'p', "pen", "Mod", 2, Does::Violet("mod")),
    of(b'o', "keys", "Write", 2, Does::Violet("write")),
    of(b'k', "lock", "Lock", 0, Does::Lock),
    of(b'i', "timer", "5 minutes", 0, Does::Timer(300)),
    of(b'r', "voice", "Recorder", 3, Does::Opens("/apps/recorder")),
    of(b'q', "sums", "Calculator", 3, Does::Opens("/apps/calculator")),
    of(b'e', "page", "Notes", 3, Does::Opens("/apps/notes")),
    of(b'a', "needle", "Compass", 3, Does::Opens("/apps/compass")),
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
    /// A key takes so many places from now on: to the right of where it is, or from its place to the left at the row's end. What stands there gives way.
    pub fn sized(&self, what: usize, takes: usize) -> Option<Layout> {
        let p = self.of(what).filter(|_| !ALL[what].is_line())?;
        self.moved(what, Place { col: p.col.min(COLS - takes), takes, ..p })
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
mod tests {
    use super::*;

    fn at(row: usize, col: usize, takes: usize) -> Place {
        Place { row, col, takes }
    }
    fn there(l: &Layout) {
        for (i, (w, p)) in l.0.iter().enumerate() {
            assert!(p.row < ROWS && p.col + p.takes <= COLS && (p.takes == ALL[*w].takes() || p.takes == WIDE && !ALL[*w].is_line()), "{l:?}");
            assert!(l.0[i + 1..].iter().all(|(o, q)| o != w && !q.touches(p)), "two in one place: {}", l.write());
        }
        assert_eq!(Layout::read(&l.write()).map(|r| r.write()), Some(l.write()), "it is read as it was written");
        assert!(violet::faceplate::look::is_controls(&l.write()), "a setting is one word, and Time Machine takes it: {}", l.write());
    }

    #[test]
    fn it_is_written_as_one_word_and_read_again() {
        for text in ["wbnd-L-S", "-", "w..d", ".b-L--S", "wbnd-mtcp-L-S-okir-q", "w+b+-n.d+-L", ".w+"] {
            assert_eq!(Layout::read(text).unwrap().write(), text);
        }
        // (what is no arrangement: the phone is as it comes)
        for text in ["usual", "wbndm", "w+bn+", "+w", "w++", "wLbn", "ww", "w-x", "error", "", "w-b-n-d-m-t-c"] {
            assert_eq!(Layout::read(text), None, "{text}");
            assert_eq!(violet::faceplate::look::USUAL, "usual");
        }
        there(&Layout::default());
        // every letter is another's, and none is one of the two that say something else
        let letters: std::collections::BTreeSet<u8> = ALL.iter().map(|c| c.letter).collect();
        assert!(letters.len() == ALL.len() && !letters.contains(&b'.') && !letters.contains(&b'-'));
        assert!(ALL.iter().all(|c| c.group < GROUPS.len()) && (ALL[NIGHT].does, ALL[LIGHT].does, ALL[SOUND].does) == (Does::Night, Does::Line(0), Does::Line(1)));
    }

    #[test]
    fn others_give_way_and_no_more_than_they_have_to() {
        let usual = Layout::default();
        // two keys change places, the others stay
        assert_eq!(usual.moved(0, at(0, 3, 1)).unwrap().write(), "dbnw-L-S");
        assert_eq!(usual.moved(3, at(0, 1, 1)).unwrap().write(), "wdnb-L-S");
        // a line and the row of keys change places
        assert_eq!(usual.moved(SOUND, at(0, 0, 4)).unwrap().write(), "S-L-wbnd");
        assert_eq!(usual.moved(LIGHT, at(2, 0, 4)).unwrap().write(), "wbnd-S-L");
        // into a free place nobody moves
        assert_eq!(usual.moved(1, at(3, 0, 1)).unwrap().write(), "w.nd-L-S-b");
        // whatever is moved wherever: nothing is lost, and nothing stands on anything
        for text in ["wbnd-L-S", "w..d-L-S-mt", "wbnd-mtcp-L-S-okir-qea", "L-S", ".b.d-L-..m"] {
            let l = Layout::read(text).unwrap();
            for (what, _) in l.all() {
                for to in places(ALL[*what].takes()) {
                    let Some(m) = l.moved(*what, to) else { continue };
                    there(&m);
                    assert!(m.all().len() == l.all().len() && m.of(*what) == Some(to), "{text}: {what} to {to:?}");
                }
                assert_eq!(l.moved(*what, l.of(*what).unwrap()).unwrap().write(), l.write(), "to its own place: nothing");
            }
        }
    }

    #[test]
    fn put_back_as_it_was_it_is_the_same() {
        let usual = Layout::default();
        let there_and_back = usual.moved(0, at(0, 3, 1)).unwrap().moved(0, at(0, 0, 1)).unwrap();
        assert!(there_and_back.write() == usual.write() && there_and_back == usual && usual.without(3) != usual);
    }

    #[test]
    fn one_gets_wide_and_the_next_gives_way() {
        let usual = Layout::default();
        // to the right of where it is, what stood there goes to the nearest place there is
        assert_eq!(usual.sized(0, WIDE).unwrap().write(), "w+nd-L-S-.b");
        assert_eq!(usual.without(1).sized(0, WIDE).unwrap().write(), "w+nd-L-S");
        // at the row's end it grows to the left
        assert_eq!(usual.without(2).sized(3, WIDE).unwrap().write(), "wbd+-L-S");
        assert_eq!(usual.without(2).sized(3, WIDE).unwrap().sized(3, 1).unwrap().write(), "wbd-L-S");
        assert_eq!(usual.sized(LIGHT, WIDE), None);
        // all of them wide, wherever one is moved: nothing is lost
        let mut l = Layout::read("wbnd-L-mtcp").unwrap();
        for what in [0, 1, 2, 3, 6, 7] {
            l = l.sized(what, WIDE).unwrap();
            there(&l);
        }
        assert_eq!(l.all().len(), 9);
        for to in places(WIDE) {
            if let Some(m) = l.moved(0, to) {
                there(&m);
                assert_eq!(m.all().len(), 9);
            }
        }
    }

    #[test]
    fn one_more_finds_a_place_and_all_of_them_do() {
        assert_eq!(Layout::read("w..d-L").unwrap().with(6).unwrap().write(), "wm.d-L");
        assert_eq!(Layout::read("-").unwrap().with(LIGHT).unwrap().write(), "L");
        let mut l = Layout::read("-").unwrap();
        for what in 0..ALL.len() {
            l = l.with(what).unwrap_or_else(|| panic!("no room for {}", ALL[what].title));
            there(&l);
        }
        assert_eq!(l.all().len(), ALL.len());
        // (gaps everywhere, and a line that needs a row for itself)
        let l = Layout::read("w...-b...-n...-d...-m...-t...").unwrap().with(LIGHT).unwrap();
        assert_eq!(l.write(), "wbnd-mt-L");
        there(&l);
    }
}
