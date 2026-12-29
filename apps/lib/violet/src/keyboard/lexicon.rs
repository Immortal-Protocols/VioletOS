//! The words the keyboard knows: one file for the whole phone (`words/words.bin`, half a megabyte, made by tools/build_words.py out of tools/words/*.txt), mapped and never copied or unpacked: the runtime gives every application the
//! same pages of it, and only those that are looked at. What is in it, one part after the other, says `pack` there.
//!
//! The tree of what is typed knows a to z only: `ä` lies under a, `ß` under ss, and an apostrophe nowhere. A node stands before its children, so its first child is right behind it, and the number of a word is how many words stand before it:
//! whoever goes down the tree counts them (`Node::id`), and whoever has a number finds the way down again, and with it the letters (`text`).
use std::sync::OnceLock;

/// Not in this language.
pub const NONE: u8 = 255;
/// The end of a word, where three letters are counted; and what stands before it.
const EDGE: usize = 26;
/// Before the first word of a sentence.
pub const BEGINS: u16 = 0xFFFE;

/// The kinds of words there are (tools/build_words.py `CLASSES`, in this order).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Class { Other, NounM, NounF, NounN, NounPl, Adj, AdjE, AdjEn, AdjEr, AdjEs, AdjEm, VInf, VIch, VDu, VEr, VPart, VPast, VZu, Name, Adv }

#[derive(Clone, Copy, Debug)]
pub struct Node {
    /// Where it stands. (The first one stands at 0, and has no letter.)
    pub at: u32,
    /// Where its first child stands; 0: it has none.
    kids: u32,
    /// Where the next one beside it stands, and the number of its first word; 0: it is the last one.
    next: (u32, u16),
    /// 0 to 25.
    pub letter: u8,
    /// The first word that ends here (`ends`), or that comes after it.
    pub id: u16,
    ends: bool,
    /// The least rare word under it, in German and in English (as `Entry::rare`, to about a nat: only to go the likeliest way first).
    pub best: [u8; 2],
}
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// How rare it is in German and in English: -ln p, in tenths.
    pub rare: [u8; 2],
    pub class: u8,
    /// It is known, and never proposed.
    pub never: bool,
    last: bool,
}

pub struct Lexicon {
    nodes: &'static [u8],
    entries: &'static [u8],
    second: &'static [u8],
    dressed: &'static [u8],
    dress: &'static [u8],
    odd: &'static [u8],
    three: &'static [u8],
    groups: &'static [u8],
    follow: &'static [u8],
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    d.get(at..at + 2).map_or(0, |d| u16::from_le_bytes([d[0], d[1]]))
}
fn u32_at(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4).map_or(0, |d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]))
}
/// A number of as many bytes as it needs, and where it ends.
fn number(d: &[u8], mut at: usize) -> (u32, usize) {
    let (mut n, mut shift) = (0, 0);
    loop {
        let b = d.get(at).copied().unwrap_or(0);
        n |= u32::from(b & 127) << shift;
        at += 1;
        shift += 7;
        if b < 128 || shift > 28 {
            return (n, at);
        }
    }
}
/// The place of `id` among numbers that go up, one every `wide` bytes. None: it is not among them.
fn find(d: &[u8], wide: usize, id: u16) -> Option<usize> {
    let (mut lo, mut hi) = (0, d.len() / wide);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if u16_at(d, mid * wide) < id { lo = mid + 1 } else { hi = mid }
    }
    (lo < d.len() / wide && u16_at(d, lo * wide) == id).then_some(lo)
}

/// The words of this phone. None: there are none in its image (or an application runs somewhere else), and the keyboard writes what is typed, as ever.
pub fn get() -> Option<&'static Lexicon> {
    static ALL: OnceLock<Option<Lexicon>> = OnceLock::new();
    ALL.get_or_init(|| Lexicon::of(map(PATH)?)).as_ref()
}
#[cfg(target_env = "musl")]
const PATH: &str = "/etc/words/words.bin";
#[cfg(not(target_env = "musl"))]
const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/words/words.bin");

/// A file of the image, for as long as this program runs. (Mapped to be read and private: runtime/open/syscall.rs `file_object` gives such a file's pages out of the one cache there is, when they are first looked at.)
fn map(path: &str) -> Option<&'static [u8]> {
    use std::os::fd::AsRawFd;
    let file = std::fs::File::open(path).ok()?;
    let long = file.metadata().ok()?.len() as usize;
    if long < 64 {
        return None;
    }
    // SAFETY: a new mapping of a file nobody writes (it is part of the image), read only, and never unmapped.
    unsafe {
        let at = libc::mmap(std::ptr::null_mut(), long, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0);
        (at != libc::MAP_FAILED).then(|| std::slice::from_raw_parts(at as *const u8, long))
    }
}

impl Lexicon {
    fn of(d: &'static [u8]) -> Option<Lexicon> {
        if d.get(..8)? != b"VWORDS02" {
            return None;
        }
        let part = |n: usize| {
            let (at, long) = (u32_at(d, 16 + 8 * n) as usize, u32_at(d, 20 + 8 * n) as usize);
            d.get(at..at.checked_add(long)?)
        };
        let l = Lexicon { nodes: part(0)?, entries: part(1)?, second: part(2)?, dressed: part(3)?, dress: part(4)?, odd: part(5)?, three: part(6)?, groups: part(7)?, follow: part(8)? };
        (l.entries.len() == 2 * u32_at(d, 8) as usize && l.three.len() == 27 * 27 * 27 + 1 && l.groups.len() >= 8).then_some(l)
    }

    /// The node that stands at `at`, if its first word is `id`. (Both are what another one has said.)
    pub fn node(&self, at: u32, id: u16) -> Node {
        let i = at as usize;
        let (Some(&head), Some(&best)) = (self.nodes.get(i), self.nodes.get(i + 1)) else { return Node { at, kids: 0, next: (0, 0), letter: 31, id, ends: false, best: [NONE; 2] } };
        let (last, has, ends) = (head & 32 != 0, head & 64 != 0, head & 128 != 0);
        let mut kids = i + 2;
        let mut next = (0, 0);
        if !last {
            let mut skip = (0, 0);
            if has {
                let (bytes, words);
                (bytes, kids) = number(self.nodes, kids);
                (words, kids) = number(self.nodes, kids);
                skip = (bytes, words);
            }
            next = (kids as u32 + skip.0, id + skip.1 as u16 + if ends { self.many(id) } else { 0 });
        }
        let level = |l: u8| if l == 15 { NONE } else { 35 + 10 * l };
        Node { at, kids: if has { kids as u32 } else { 0 }, next, letter: head & 31, id, ends, best: [level(best >> 4), level(best & 15)] }
    }
    /// How many words are typed as this first one is.
    fn many(&self, id: u16) -> u16 {
        let mut n = 0;
        while !self.entry_head(id + n).2 {
            n += 1;
        }
        n + 1
    }
    /// Its children, one after the other.
    pub fn kids(&self, n: Node) -> impl Iterator<Item = Node> + '_ {
        let mut next = if n.kids == 0 { (0, 0) } else { (n.kids, n.id + if n.ends { self.many(n.id) } else { 0 }) };
        std::iter::from_fn(move || {
            if next.0 == 0 {
                return None;
            }
            let k = self.node(next.0, next.1);
            next = k.next;
            Some(k)
        })
    }
    pub fn root(&self) -> Node {
        self.node(0, 0)
    }
    pub fn child(&self, n: Node, letter: u8) -> Option<Node> {
        self.kids(n).find(|c| c.letter == letter)
    }
    /// Where these letters lead (0 to 25 each).
    pub fn walk(&self, mut letters: impl Iterator<Item = u8>) -> Option<Node> {
        letters.try_fold(self.root(), |at, l| self.child(at, l))
    }
    /// (class, never, last, both, how rare)
    fn entry_head(&self, id: u16) -> (u8, bool, bool, bool, u8) {
        let d = self.entries.get(id as usize * 2..id as usize * 2 + 2).unwrap_or(&[64, 127]);
        (d[0] & 31, d[0] & 32 != 0, d[0] & 64 != 0, d[0] & 128 != 0, d[1])
    }
    pub fn entry(&self, id: u16) -> Entry {
        let (class, never, last, both, r) = self.entry_head(id);
        let of = |r: u8| (20.0 + 1.4 * f32::from(r & 127)).round() as u8;
        let other = if both { find(self.second, 3, id).and_then(|n| self.second.get(n * 3 + 2)).map_or(NONE, |r| of(*r)) } else { NONE };
        Entry { rare: if r & 128 != 0 { [NONE, of(r)] } else { [of(r), other] }, class, never, last }
    }
    /// All words that are typed with the letters that lead here.
    pub fn words(&self, n: Node) -> impl Iterator<Item = (u16, Entry)> + '_ {
        let mut next = n.ends.then_some(n.id);
        std::iter::from_fn(move || {
            let id = next?;
            let e = self.entry(id);
            next = (!e.last).then(|| id + 1);
            Some((id, e))
        })
    }
    pub fn ends(&self, n: Node) -> bool {
        n.ends
    }
    /// How a word is written.
    pub fn text(&self, id: u16) -> String {
        // (the few that are written in no way there is a rule for: "iPhone", "don't")
        let odd = u16_at(self.odd, 0) as usize * 2;
        if let Some(n) = self.odd.get(2..2 + odd).and_then(|d| find(d, 2, id)) {
            return self.odd[2 + odd..].split(|b| *b == 0).nth(n).and_then(|t| std::str::from_utf8(t).ok()).unwrap_or("").to_string();
        }
        // down the tree: the last child that does not begin behind it
        let mut letters = [0u8; 48];
        let (mut n, mut at) = (0, self.root());
        while n < letters.len() && !(at.ends && id < at.id + self.many(at.id)) {
            let Some(k) = self.kids(at).take_while(|k| k.id <= id).last() else { break };
            letters[n] = k.letter + b'a';
            (n, at) = (n + 1, k);
        }
        let code = self.dressed(id);
        let mut out = String::with_capacity(n + 4);
        let (mut i, mut vowels, mut doubles) = (0, 0, 0);
        while i < n {
            let c = letters[i];
            if c == b's' && i + 1 < n && letters[i + 1] == b's' {
                out.push_str(if doubles < 2 && code & 32 << doubles != 0 { "ß" } else { "ss" });
                doubles += 1;
                i += 2;
                continue;
            }
            let mut c = c as char;
            if matches!(c, 'a' | 'o' | 'u') {
                if vowels < 5 && code & 1 << vowels != 0 {
                    c = match c { 'a' => 'ä', 'o' => 'ö', _ => 'ü' };
                }
                vowels += 1;
            }
            // (nouns and names have a large letter: `CLASSES` 1 to 4, and 18)
            if i == 0 && matches!(self.entry_head(id).0, 1..=4 | 18) {
                c = c.to_uppercase().next().unwrap_or(c);
            }
            out.push(c);
            i += 1;
        }
        out
    }
    /// Where its umlauts and its ß are.
    fn dressed(&self, id: u16) -> u8 {
        let block = id as usize / 256 * 34;
        let Some(d) = self.dressed.get(block..block + 34) else { return 0 };
        let (byte, bit) = (id as usize % 256 / 8, id % 8);
        if d[2 + byte] >> bit & 1 == 0 {
            return 0;
        }
        let before: u32 = d[2..2 + byte].iter().map(|b| b.count_ones()).sum::<u32>() + (d[2 + byte] & ((1u16 << bit) - 1) as u8).count_ones();
        self.dress.get(u16_at(d, 0) as usize + before as usize).copied().unwrap_or(0)
    }
    /// How unlikely it is that `c` comes after `a` and `b`, in German (0) or English (1): -ln p. (26: the edge of a word.)
    pub fn three(&self, tongue: usize, a: u8, b: u8, c: u8) -> f32 {
        let at = tongue * 27 * 27 * 27 + (a as usize).min(EDGE) * 27 * 27 + (b as usize).min(EDGE) * 27 + (c as usize).min(EDGE);
        // (each tongue has half a byte more than it needs)
        let at = at + tongue;
        let d = self.three.get(at / 2).copied().unwrap_or(255);
        f32::from(if at % 2 == 0 { d & 15 } else { d >> 4 }) * 0.55
    }
    /// What comes after a word, and how likely each is, the likeliest first.
    pub fn after(&self, id: u16) -> impl Iterator<Item = (u16, f32)> + '_ {
        let (from, to) = find(self.groups, 4, id).map_or((0, 0), |n| (u16_at(self.groups, n * 4 + 2) as usize, u16_at(self.groups, n * 4 + 6) as usize));
        (from..to).filter_map(|n| self.follow.get(n * 3..n * 3 + 3)).map(|d| (u16_at(d, 0), (-f32::from(d[2]) / 32.0).exp()))
    }
    #[cfg(test)]
    pub fn size(&self) -> usize {
        self.entries.len() / 2
    }
}

/// `c` as it is typed: a to z as 0 to 25. None: it is no letter of a word (an apostrophe is one too, and typed by nobody).
pub fn typed_as(c: char) -> Option<[Option<u8>; 2]> {
    let one = |l: u8| Some([Some(l - b'a'), None]);
    match c {
        'a'..='z' => one(c as u8),
        'A'..='Z' => one(c as u8 + 32),
        'ä' | 'Ä' | 'à' | 'á' | 'â' | 'ã' | 'å' | 'À' | 'Á' | 'Â' | 'Å' => one(b'a'),
        'ö' | 'Ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' => one(b'o'),
        'ü' | 'Ü' | 'ù' | 'ú' | 'û' | 'Ú' => one(b'u'),
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' => one(b'e'),
        'í' | 'ì' | 'î' | 'ï' | 'İ' | 'ı' => one(b'i'),
        'ç' | 'Ç' => one(b'c'),
        'ñ' => one(b'n'),
        'ş' | 'Ş' => one(b's'),
        'ğ' => one(b'g'),
        'ß' => Some([Some(b's' - b'a'), Some(b's' - b'a')]),
        '\'' | '’' => Some([None, None]),
        _ => None,
    }
}
