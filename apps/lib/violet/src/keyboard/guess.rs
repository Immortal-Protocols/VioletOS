//! What somebody means who types fast with two thumbs. The keyboard hands over what stands before the caret and where each finger came down; it gets back what a space will write, and two more words (`Thought`).
//!
//! How it is found: a word is as likely as it is to be written here (how frequent it is in German and in English, which of the two is being written, what stood before it), times how likely it is that whoever
//! means it touches the glass just so. The second of these is worked out letter by letter along the tree of all words, with the best few ways through it kept (`Beam`): each finger that comes down only adds one step
//! to that. What was typed is weighed against the best word in the same way; a word nobody knows is as likely as its letters are to follow each other. So a name typed with care stays, and "hajsd" does not.
//!
//! Costs are -ln p everywhere: what is likelier is smaller.
use super::learned::Learned;
use super::lexicon::{self, typed_as, Class, Lexicon, Node, BEGINS, NONE};

/// Where a finger came down for a letter (points of the glass), if it was a finger.
pub type At = Option<(f32, f32)>;

/// What is being written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum For {
    /// What people say to each other: sentences, with all that belongs to them.
    Talk,
    /// What one looks for, or a name: only a plain mistake is mended, and nothing is dressed.
    Careful,
}

/// Where the letters are: the middle of each, and from one to the next.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub at: [(f32, f32); 26],
    pub wide: f32,
    pub high: f32,
}

// ---- how fingers miss (all of these are tried on the bench: guess_tests.rs)
/// How far beside the middle of a key a thumb comes down (points, one part in three further than this), across and along.
const WIDE: f32 = 11.0;
const HIGH: f32 = 11.5;
/// However far a finger is from a key, it is never less likely than this that it was meant.
const NEVER: f32 = 9.2;
/// A letter left out, the second of two; a letter too much, the same one twice; two letters in the other order.
const LEFT_OUT: f32 = 5.0;
const LEFT_DOUBLE: f32 = 2.5;
const TOO_MUCH: f32 = 7.8;
const TWICE: f32 = 3.8;
const SWAPPED: f32 = 4.6;
/// The first letter of a word is seldom left out.
const FIRST: f32 = 1.6;
/// Between two words no space, or a finger on a letter over the space bar instead of it.
const NO_SPACE: f32 = 4.5;
const FOR_SPACE: f32 = 3.4;
/// How much what is likely to be written counts against where the fingers were.
const TELLS: f32 = 0.80;
/// A word that is not in the lists: how rare such words are, before its letters are looked at. And one made of two that are.
const UNKNOWN: f32 = 5.4;
const JOINED: f32 = 4.0;
/// A word written with a small letter that has a large one, where there is one with a small letter as well.
const LARGE: f32 = 1.0;
/// So much better than what was typed has a word to be: where nobody knows what was typed; where that is a word as well; where only a large letter, an accent or an apostrophe is missing, and where it is a word without that too ("schon").
const SURE: f32 = 2.0;
const SURER: f32 = 3.2;
const DRESS: f32 = 0.6;
const DRESSED: f32 = 1.2;
/// And so much more where names are written that nobody can know: in a search, in the name of a thing.
const CAREFUL: f32 = 3.0;
/// How many ways are kept.
const KEPT: usize = 48;
/// How seldom somebody goes from one language to the other between two words.
const TURNS: f32 = 0.07;
/// So many words before the caret are looked at.
const LOOKS_BACK: usize = 6;
/// Longer words are left alone.
const MOST: usize = 28;

/// One way through the tree.
#[derive(Clone, Copy, Debug)]
struct Way {
    node: Node,
    /// What the fingers have cost so far.
    cost: f32,
    /// The word before this one, if a space is missing (`Beam::cuts`; 0: none).
    cut: u16,
    /// How often it went another way than the fingers.
    slips: u8,
    last: u8,
}
/// A word that ended where no space was typed.
#[derive(Clone, Copy, Debug)]
struct Cut {
    node: Node,
    /// The letter that joins it to the next one in a German compound ("Vorrat-s-schrank"); 31: none, and then it may be two words as well.
    link: u8,
    /// What a missing space and this word put on top of what the fingers cost.
    put: f32,
}
/// All that is still possible after so many letters.
#[derive(Default)]
struct Beam {
    /// The letters it stands for, and where they were typed.
    typed: Vec<(u8, At)>,
    steps: Vec<Vec<Way>>,
    cuts: Vec<Cut>,
    lean: f32,
}

/// What the keyboard thinks of the word that is being written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thought {
    /// What was typed of it.
    pub typed: String,
    /// What a space writes for it, if that is another word.
    pub swaps: Option<Swap>,
    /// What else it may be, or become; or what may come next.
    pub more: Vec<Swap>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swap {
    pub word: String,
    /// So many bytes before the caret make room for it.
    pub back: usize,
}

/// How much German there is in what is being written, 0 to 1; and what stood right before.
#[derive(Clone, Debug)]
struct Said {
    german: f32,
    /// The word before (`BEGINS`: a sentence begins here). None: one nobody knows.
    before: Option<u16>,
    class: Option<u8>,
    written: String,
    begins: bool,
}

pub struct Mind {
    beam: Beam,
    grid: Grid,
    /// How much German whoever writes here writes.
    pub lean: f32,
    /// Only German (or only English) is written: words of the other one are none.
    pub only: Option<bool>,
}

/// The word at the end of `text` that is being written, and whether it is one the keyboard may think about: not a number, an address, a link, code, or a name with an @.
pub fn last_word(text: &str) -> (&str, bool) {
    let start = text.char_indices().rev().take_while(|(_, c)| c.is_alphabetic() || matches!(c, '\'' | '’')).last().map_or(text.len(), |(i, _)| i);
    let word = text[start..].trim_start_matches(['\'', '’']);
    let start = text.len() - word.len();
    // (what stands right before it, without a space between)
    let glued = text[..start].chars().next_back();
    let plain = glued.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '"' | '\'' | ',' | '!' | '?') || !c.is_ascii());
    // (a word with a large letter in the middle is written as it is: "iPhone")
    let inner = word.chars().skip(1).any(char::is_uppercase) && !word.chars().all(|c| c.is_uppercase() || !c.is_alphabetic());
    (word, plain && !inner && word.chars().all(|c| typed_as(c).is_some()))
}

/// Whether what comes after `text` begins a sentence.
pub fn begins(text: &str) -> bool {
    let kept = text.trim_end_matches([' ', '"', '„', '“', '(', '\'']);
    if kept.is_empty() || kept.ends_with('\n') {
        return true;
    }
    match kept.chars().next_back() {
        Some('!' | '?' | '…') => kept.len() < text.len(),
        // (an abbreviation has a point too: "z.B.", "ca.", "bzw.")
        Some('.') if kept.len() < text.len() => {
            let word = kept[..kept.len() - 1].rsplit(char::is_whitespace).next().unwrap_or("");
            !(word.contains('.') || word.chars().count() < 2 || SHORT.contains(&word.to_lowercase().as_str()) || word.chars().all(|c| c.is_ascii_digit()))
        }
        _ => false,
    }
}
const SHORT: [&str; 22] = ["ca", "bzw", "usw", "evtl", "ggf", "inkl", "etc", "vs", "dr", "mr", "mrs", "nr", "tel", "str", "std", "min", "max", "bspw", "vgl", "zzgl", "abzgl", "st"];

fn large(word: &str) -> String {
    let mut c = word.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + c.as_str())
}
/// Its letters as they are typed.
fn letters_of(word: &str) -> Vec<u8> {
    word.chars().filter_map(typed_as).flatten().flatten().collect()
}

impl Grid {
    /// What it costs that a finger at `at` meant each letter; `key` is the one the keyboard took it for.
    fn costs(&self, key: u8, at: At) -> [f32; 26] {
        let mut out = [NEVER; 26];
        match at {
            Some((x, y)) => {
                for (c, m) in out.iter_mut().zip(&self.at) {
                    let (dx, dy) = ((x - m.0) / WIDE, (y - m.1) / HIGH);
                    let far = (dx * dx + dy * dy) / 2.0;
                    // (a finger that was somewhere else altogether is possible as well)
                    *c = if far > 2.0 * NEVER { NEVER } else { -((-far).exp() + (-NEVER).exp()).ln() };
                }
            }
            None => {
                let here = self.at[key as usize];
                for (l, (c, m)) in out.iter_mut().zip(&self.at).enumerate() {
                    let (dx, dy) = (((m.0 - here.0) / self.wide).abs(), ((m.1 - here.1) / self.high).abs());
                    *c = if l == key as usize {
                        0.1
                    } else if dy < 0.5 && dx < 1.2 {
                        3.9
                    } else if dy < 1.2 && dx < 0.8 {
                        4.5
                    } else if dy < 1.2 && dx < 1.2 {
                        5.6
                    } else {
                        NEVER
                    };
                }
            }
        }
        out
    }
}

/// -ln(e^-a + e^-b)
fn plus(a: f32, b: f32) -> f32 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    if hi - lo > 12.0 { lo } else { lo - (lo - hi).exp().ln_1p() }
}
/// How rare that is for one who writes `german` of all words in German.
fn rare(german: f32, of: [u8; 2]) -> f32 {
    let one = |p: f32, r: u8| if r == NONE { 60.0 } else { f32::from(r) / 10.0 - p.max(1e-4).ln() };
    plus(one(german, of[0]), one(1.0 - german, of[1]))
}

impl Beam {
    fn clear(&mut self) {
        self.typed.clear();
        self.steps.clear();
        self.cuts.clear();
    }

    /// Follow the fingers: what is the same as the last time is there already.
    fn follow(&mut self, lex: &Lexicon, grid: &Grid, typed: &[(u8, At)], german: f32) {
        let same = self.typed.iter().zip(typed).take_while(|(a, b)| a == b).count();
        if self.steps.is_empty() || (german - self.lean).abs() > 0.02 {
            self.clear();
            self.lean = german;
            self.cuts.push(Cut { node: lex.root(), link: 31, put: 0.0 });
            let mut first = vec![Way { node: lex.root(), cost: 0.0, cut: 0, slips: 0, last: 31 }];
            self.left_out(lex, &mut first, german);
            self.steps.push(first);
        } else {
            self.typed.truncate(same);
            self.steps.truncate(same + 1);
        }
        for t in &typed[self.typed.len()..] {
            self.step(lex, grid, *t, german);
        }
    }

    /// From each of these ways on without a finger: a letter was left out.
    fn left_out(&self, lex: &Lexicon, ways: &mut Vec<Way>, german: f32) {
        let mut from = 0;
        for _ in 0..2 {
            let end = ways.len();
            for i in from..end.min(from + 28) {
                let w = ways[i];
                if w.slips >= 3 {
                    continue;
                }
                for k in lex.kids(w.node) {
                    if rare(german, k.best) > 40.0 {
                        continue;
                    }
                    let cost = if k.letter == w.last { LEFT_DOUBLE } else { LEFT_OUT } + if w.last == 31 { FIRST } else { 0.0 };
                    ways.push(Way { node: k, cost: w.cost + cost, slips: w.slips + 1, last: k.letter, ..w });
                }
            }
            from = end;
        }
    }

    fn step(&mut self, lex: &Lexicon, grid: &Grid, (key, at): (u8, At), german: f32) {
        let here = grid.costs(key, at);
        let long = self.steps.len();
        let mut next: Vec<Way> = Vec::with_capacity(512);
        for w in &self.steps[long - 1] {
            for k in lex.kids(w.node) {
                let Some(&cost) = here.get(k.letter as usize) else { continue };
                let slip = u8::from(cost > 3.0);
                if w.slips + slip <= 4 {
                    next.push(Way { node: k, cost: w.cost + cost, slips: w.slips + slip, last: k.letter, ..*w });
                }
            }
            // a finger too much
            if w.slips < 3 {
                let cost = if w.last == key { TWICE } else { TOO_MUCH } + if w.last == 31 { FIRST } else { 0.0 };
                next.push(Way { cost: w.cost + cost, slips: w.slips + 1, ..*w });
            }
        }
        // this one and the one before in the other order
        if long > 1 {
            let (was_key, was_at) = self.typed[long - 2];
            let was = grid.costs(was_key, was_at);
            for w in self.steps[long - 2].iter().take(30).filter(|w| w.slips < 3 && key != was_key) {
                let Some(first) = lex.child(w.node, key) else { continue };
                if let Some(k) = lex.child(first, was_key) {
                    next.push(Way { node: k, cost: w.cost + SWAPPED + here[key as usize] + was[was_key as usize], slips: w.slips + 1, last: k.letter, ..*w });
                }
            }
        }
        // a word ends here, and no space was typed; or this finger was one for the space bar
        if long > 1 {
            let low = |t: (u8, At)| matches!(t.0 + b'a', b'x' | b'c' | b'v' | b'b' | b'n' | b'm') && t.1.is_none_or(|a| a.1 > grid.at[25].1 + 4.0);
            let mut ends: Vec<(f32, Cut)> = Vec::new();
            for (n, more) in [(long, NO_SPACE), (long - 1, FOR_SPACE)] {
                if n < 2 || n == long - 1 && !low((key, at)) {
                    continue;
                }
                // (`next` holds the ways through this letter, the last step those before it)
                let ways: &[Way] = if n == long { &next } else { &self.steps[n] };
                for w in ways.iter().filter(|w| w.cut == 0 && w.slips < 3 && w.node.at != 0) {
                    let k = w.node;
                    if !lex.ends(k) {
                        continue;
                    }
                    let word = lex.words(k).filter(|w| !w.1.never).map(|w| rare(german, w.1.rare)).fold(60.0, f32::min);
                    // (a rare word that ends in the middle of another is chance; but a German noun may be the first part of a longer one)
                    let put = more + TELLS * word;
                    if word <= 9.5 || word <= 13.0 && long > 3 && n == long && german > 0.3 && first_part(lex, k).is_some() {
                        ends.push((w.cost + put, Cut { node: w.node, link: 31, put }));
                    }
                }
            }
            if german > 0.3 && long > 3 && matches!(key + b'a', b's' | b'n') {
                for w in self.steps[long - 1].iter().filter(|w| w.cut == 0 && w.slips < 3 && w.node.at != 0) {
                    if let Some(c) = first_part(lex, w.node).filter(|c| c.0 < 13.0) {
                        let put = here[key as usize] + JOINED + TELLS * c.0;
                        ends.push((w.cost + put, Cut { node: w.node, link: key, put: put - here[key as usize] }));
                    }
                }
            }
            order(&mut ends, |e| e.0);
            for (cost, cut) in ends.into_iter().take(6) {
                self.cuts.push(cut);
                next.push(Way { node: lex.root(), cost, cut: (self.cuts.len() - 1) as u16, slips: 1, last: 31 });
            }
        }
        keep(&mut next, german, KEPT);
        self.left_out(lex, &mut next, german);
        keep(&mut next, german, KEPT);
        self.typed.push((key, at));
        // (as many as are kept, and no room for the hundreds there were on the way)
        next.shrink_to_fit();
        self.steps.push(next);
    }
}

/// A German word that can be the first part of a longer one: what it costs, and which it is.
fn first_part(lex: &Lexicon, n: Node) -> Option<(f32, u16)> {
    part(lex, n, false).map(|p| (p.0, p.2))
}
/// The most frequent word here that can be a part of a German compound, the first or the last: what it costs, whether it is a noun, which it is.
fn part(lex: &Lexicon, n: Node, last: bool) -> Option<(f32, bool, u16)> {
    lex.words(n).filter(|w| w.1.rare[0] != NONE && !w.1.never).filter_map(|(id, e)| {
        let is = |c: Class| e.class == c as u8;
        let noun = (Class::NounM as u8..=Class::NounPl as u8).contains(&e.class);
        (noun || is(Class::Adj) || is(if last { Class::VPart } else { Class::VIch })).then(|| (f32::from(e.rare[0]) / 10.0, noun, id))
    }).min_by(|a, b| a.0.total_cmp(&b.0))
}
/// Two parts and what joins them as one word.
fn glue(lex: &Lexicon, first: u16, link: &str, second: u16, noun: bool) -> String {
    let whole = lex.text(first).to_lowercase() + link + &lex.text(second).to_lowercase();
    if noun { large(&whole) } else { whole }
}
/// How rare a compound of these two is.
fn compound(one: f32, two: f32) -> f32 {
    JOINED + 0.62 * (one + two)
}

/// The best of these ways, each place once: the cheapest first, with the most frequent word that can still come of it.
fn keep(ways: &mut Vec<Way>, german: f32, most: usize) {
    // (which of them is at a place already: a table with room for twice as many as there can be)
    const ROOM: usize = 4096;
    let mut seen = [0u16; ROOM];
    let mut best: Vec<(f32, Way)> = Vec::with_capacity(most + 1);
    let mut all = 0usize;
    for i in 0..ways.len().min(ROOM / 2) {
        let w = ways[i];
        let mut at = (w.node.at.wrapping_mul(0x9E37_79B1) >> 20) as usize ^ (usize::from(w.cut) * 61) & (ROOM - 1);
        loop {
            match seen[at] {
                0 => {
                    ways[all] = w;
                    all += 1;
                    seen[at] = all as u16;
                    break;
                }
                n => {
                    let was = &mut ways[usize::from(n) - 1];
                    if was.node.at == w.node.at && was.cut == w.cut {
                        if w.cost < was.cost {
                            *was = w;
                        }
                        break;
                    }
                    at = (at + 1) & (ROOM - 1);
                }
            }
        }
    }
    for w in &ways[..all] {
        let p = w.cost + TELLS * if w.node.at == 0 { 5.0 } else { rare(german, w.node.best) };
        if best.len() < most || p < best[best.len() - 1].0 {
            let at = best.partition_point(|b| b.0 <= p);
            best.insert(at, (p, *w));
            best.truncate(most);
        }
    }
    ways.clear();
    ways.extend(best.into_iter().map(|w| w.1));
}
/// The cheapest first. (Short lists all of them: this is a fifth of the code of the one that is good for long ones, and every application has it.)
fn order<T>(all: &mut [T], cost: impl Fn(&T) -> f32) {
    for i in 1..all.len() {
        let mut j = i;
        while j > 0 && cost(&all[j - 1]) > cost(&all[j]) {
            all.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// A word that is possible here.
#[derive(Clone, Debug)]
struct Maybe {
    text: String,
    /// All that speaks against it.
    cost: f32,
    /// The same if it is all there, and does not go on after what was typed.
    whole: f32,
    /// How much of that is what the fingers would have missed.
    missed: f32,
    /// Only how it is dressed is another than what was typed: a large letter, an accent, an apostrophe.
    dress: bool,
    /// It goes on after what was typed.
    longer: bool,
    /// It is what was typed.
    same: bool,
}

impl Mind {
    pub fn new(grid: Grid) -> Mind {
        Mind { beam: Beam::default(), grid, lean: 0.6, only: None }
    }
    /// One of the two languages alone, or both at once (None).
    pub fn writes(mut self, only: Option<bool>) -> Mind {
        self.only = only;
        self.lean = only.map_or(self.lean, |german| if german { 1.0 } else { 0.0 });
        self
    }
    /// It is a word of what is written.
    fn here(&self, e: lexicon::Entry) -> bool {
        self.only.is_none_or(|german| e.rare[usize::from(!german)] != NONE)
    }

    /// What was said right before, and in which language.
    fn said(&self, lex: &Lexicon, learned: &Learned, text: &str) -> Said {
        // (from the end back, a few words)
        let words: Vec<&str> = text.rsplit(char::is_whitespace).filter(|p| !p.is_empty()).take(LOOKS_BACK).collect();
        let mut german = self.lean.clamp(0.08, 0.92);
        for part in words.iter().rev() {
            let word = part.trim_matches(|c: char| !c.is_alphanumeric());
            german = german * (1.0 - TURNS) + (1.0 - german) * TURNS;
            if let Some(rare) = self.known(lex, word).map(|k| k.1.rare).filter(|_| learned.count(word) == 0) {
                // (no single word says everything)
                let of = |r: u8| (-f32::from(r.min(170)) / 10.0).exp();
                let (d, e) = (german * of(rare[0]), (1.0 - german) * of(rare[1]));
                if d + e > 0.0 {
                    german = (d / (d + e)).clamp(0.02, 0.98);
                }
            } else if word.contains(['ä', 'ö', 'ü', 'ß', 'Ä', 'Ö', 'Ü']) {
                german = german.max(0.9);
            }
        }
        let german = if self.only.is_some() { self.lean } else { german };
        let begins = begins(text);
        let written = words.first().map_or("", |w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''));
        let clean = words.first().is_some_and(|w| w.ends_with(|c: char| c.is_alphanumeric() || c == '\'' || c == ')'));
        let before = if begins { Some(BEGINS) } else if clean { self.known(lex, written).map(|k| self.speaks(lex, written, k.0)) } else { None };
        let class = before.filter(|b| *b != BEGINS).map(|b| lex.entry(b).class);
        Said { german, before, class, written: if begins || !clean { String::new() } else { written.to_string() }, begins }
    }

    /// A word as the lists have it: written so, or with another first letter.
    fn known(&self, lex: &Lexicon, word: &str) -> Option<(u16, lexicon::Entry)> {
        if word.is_empty() || word.chars().any(|c| typed_as(c).is_none()) {
            return None;
        }
        let node = lex.walk(letters_of(word).into_iter())?;
        let small = word.to_lowercase();
        let mut found = None;
        for (id, e) in lex.words(node).filter(|w| self.here(w.1)) {
            let text = lex.text(id);
            if text == word {
                return Some((id, e));
            }
            if found.is_none() && text.to_lowercase() == small {
                found = Some((id, e));
            }
        }
        found
    }

    /// The same word with another first letter, if that is the one something is known to come after ("Guten", at the beginning of a sentence).
    fn speaks(&self, lex: &Lexicon, word: &str, id: u16) -> u16 {
        if lex.after(id).next().is_some() {
            return id;
        }
        let small = word.to_lowercase();
        let node = lex.walk(letters_of(word).into_iter());
        node.and_then(|n| lex.words(n).map(|w| w.0).find(|w| *w != id && lex.text(*w).to_lowercase() == small && lex.after(*w).next().is_some())).unwrap_or(id)
    }
    /// Whether a word is in the lists; and how much more German than English it is (0 to 1), if that is plain.
    pub fn knows(&self, lex: &Lexicon, word: &str) -> bool {
        self.known(lex, word).is_some()
    }
    pub fn tongue(&self, lex: &Lexicon, word: &str) -> Option<f32> {
        let rare = self.known(lex, word)?.1.rare;
        let of = |r: u8| (-f32::from(r.min(170)) / 10.0).exp();
        let german = of(rare[0]) / (of(rare[0]) + of(rare[1]));
        (!(0.2..0.8).contains(&german)).then_some(german)
    }

    /// How likely a word is to be written here, whatever the fingers did.
    fn says(&self, lex: &Lexicon, learned: &Learned, said: &Said, id: u16, text: &str, e: lexicon::Entry) -> f32 {
        let alone = rare(said.german, e.rare);
        let (mut p, mut rest) = (0.0, 1.0);
        if let Some(b) = said.before {
            for (after, share) in lex.after(b) {
                rest -= share;
                if after == id {
                    p = share;
                }
            }
        }
        let kind = said.class.filter(|_| e.rare[0] != NONE).map_or(0.0, |c| said.german * fits(c, &said.written, e.class));
        let mut cost = plus(if p > 0.0 { -p.ln() } else { 60.0 }, alone - rest.max(0.05).ln() + kind);
        let seen = learned.pair(&said.written, text);
        if seen > 0 {
            cost = plus(cost, 4.2 - (1.0 + f32::from(seen)).ln());
        }
        let often = learned.count(text);
        if often > 0 {
            cost = plus(cost, 8.4 - f32::from(often).ln());
        }
        cost
    }

    /// How likely it is that somebody writes a word nobody knows, with these letters.
    fn unknown(&self, lex: &Lexicon, german: f32, letters: &[u8]) -> f32 {
        let mut both = [0.0f32; 2];
        for (tongue, sum) in both.iter_mut().enumerate() {
            let (mut a, mut b) = (26, 26);
            for &c in letters.iter().chain([&26]) {
                *sum += lex.three(tongue, a, b, c);
                (a, b) = (b, c);
            }
        }
        // (names and rare words are seldom shorter than four letters)
        UNKNOWN + 1.6 * 4usize.saturating_sub(letters.len()) as f32 + plus(both[0] - german.max(1e-3).ln(), both[1] - (1.0 - german).max(1e-3).ln())
    }

    /// A German word made of two that are known: "Haustürschlüssel". What it costs, and how it is written.
    fn joined(&self, lex: &Lexicon, letters: &[u8], german: f32) -> Option<(f32, String)> {
        if letters.len() < 7 || german < 0.25 {
            return None;
        }
        // the first part, what joins them, and the rest
        let mut best: Option<(f32, u16, &str, u16, bool)> = None;
        let mut at = lex.root();
        for n in 0..letters.len() - 2 {
            let Some(next) = lex.child(at, letters[n]) else { break };
            at = next;
            if n < 2 || !lex.ends(at) {
                continue;
            }
            let Some((one, first)) = first_part(lex, at) else { continue };
            for link in ["", "s", "n", "en", "es", "er"] {
                let rest = &letters[n + 1..];
                if rest.len() < link.len() + 3 || !link.bytes().zip(rest).all(|(l, r)| l - b'a' == *r) {
                    continue;
                }
                if let Some((two, noun, second)) = lex.walk(rest[link.len()..].iter().copied()).and_then(|n| part(lex, n, true)) {
                    let c = compound(one, two);
                    if best.is_none_or(|b| c < b.0) {
                        best = Some((c, first, link, second, noun));
                    }
                }
            }
        }
        best.map(|(c, first, link, second, noun)| (c, glue(lex, first, link, second, noun)))
    }

    /// What is meant by the end of `text`, if the fingers were at `trail` for its last letters. (`trail` may be shorter than the word, or empty: then only which keys they are counts.)
    pub fn think(&mut self, lex: &Lexicon, learned: &Learned, text: &str, trail: &[At], how: For) -> Thought {
        let (word, plain) = last_word(text);
        let mut said = self.said(lex, learned, &text[..text.len() - word.len()]);
        // (in a search nothing begins with a large letter that has none)
        said.begins &= how == For::Talk;
        if word.is_empty() {
            return if text.chars().next_back().is_none_or(char::is_whitespace) { self.next(lex, learned, &said) } else { Thought::default() };
        }
        let mut typed: Vec<(u8, At)> = Vec::new();
        let long = word.chars().count();
        for (n, c) in word.chars().enumerate() {
            let at = (trail.len() + n).checked_sub(long).and_then(|i| trail.get(i).copied()).flatten();
            for l in typed_as(c).into_iter().flatten().flatten() {
                typed.push((l, at));
            }
        }
        if !plain || typed.is_empty() || typed.len() > MOST {
            return Thought { typed: word.into(), ..Thought::default() };
        }
        self.beam.follow(lex, &self.grid, &typed, said.german);
        let all = self.maybes(lex, learned, &said, word, &typed);
        self.choose(lex, learned, word, all, how)
    }

    /// All it weighs for the end of `text`, for whoever sets the numbers above.
    #[cfg(any(test, not(target_env = "musl")))]
    pub fn weighs(&mut self, lex: &Lexicon, text: &str, trail: &[At]) -> String {
        let learned = Learned::default();
        self.think(lex, &learned, text, trail, For::Talk);
        let (word, _) = last_word(text);
        let said = self.said(lex, &learned, &text[..text.len() - word.len()]);
        let typed = self.beam.typed.clone();
        let mut out = format!("{:.2} German, after {:?}\n", said.german, said.written);
        for m in self.maybes(lex, &learned, &said, word, &typed).iter().take(12) {
            out += &format!("  {:6.2} {}{}{}{}\n", m.cost, m.text, if m.same { "  (typed)" } else { "" }, if m.longer { "  .." } else { "" }, if m.dress { "  ~" } else { "" });
        }
        out
    }

    fn maybes(&self, lex: &Lexicon, learned: &Learned, said: &Said, word: &str, typed: &[(u8, At)]) -> Vec<Maybe> {
        let letters: Vec<u8> = typed.iter().map(|t| t.0).collect();
        // what the fingers cost, had they meant just this
        let own: f32 = typed.iter().map(|t| self.grid.costs(t.0, t.1)[t.0 as usize]).sum();
        let small = word.to_lowercase();
        let shout = word.chars().count() > 2 && word.chars().all(|c| !c.is_lowercase());
        let first_large = word.starts_with(char::is_uppercase);
        let dressed = |text: &str| if shout { text.chars().flat_map(char::to_uppercase).collect() } else if first_large || said.begins { large(text) } else { text.to_string() };
        let mut out: Vec<Maybe> = Vec::new();
        let mut put = |m: Maybe| match out.iter_mut().find(|o| o.text == m.text) {
            Some(o) => {
                if m.whole < o.whole {
                    (o.whole, o.missed) = (m.whole, m.missed);
                }
                (o.same, o.dress) = (o.same || m.same, o.dress || m.dress);
                if m.cost < o.cost {
                    (o.cost, o.longer) = (m.cost, m.longer);
                }
            }
            None => out.push(m),
        };
        let ways = self.beam.steps.last().map_or(&[][..], |s| &s[..]);
        let exact = lex.walk(letters.iter().copied()).map(|w| w.at);
        let mut end = |n: Node, cost: f32, cut: u16, more: usize| {
            let node = n.at;
            let small_too = lex.words(n).any(|w| lex.text(w.0).starts_with(char::is_lowercase));
            for (id, e) in lex.words(n) {
                let text = lex.text(id);
                let same = cut == 0 && more == 0 && exact == Some(node) && text.to_lowercase() == small;
                if e.never && !same || !self.here(e) {
                    continue;
                }
                let mut c = cost + TELLS * if cut == 0 { self.says(lex, learned, said, id, &text, e) } else { rare(said.german, e.rare) };
                if small_too && !first_large && !said.begins && text.starts_with(char::is_uppercase) {
                    c += LARGE;
                }
                if cut == 0 {
                    put(Maybe { text: dressed(&text), cost: c, whole: if more > 0 { f32::MAX } else { c }, missed: cost - own, dress: more == 0 && exact == Some(node), longer: more > 0, same });
                    continue;
                }
                let at = self.beam.cuts[cut as usize];
                let before = at.node;
                if more == 0 {
                    // (one word: "Vorratsschrank")
                    if let (Some((one, first)), Some((two, noun, second))) = (first_part(lex, before), part(lex, n, true)) {
                        let link = if at.link == 31 { String::new() } else { ((at.link + b'a') as char).to_string() };
                        if second == id && letters.len() > 6 {
                            put(Maybe { text: dressed(&glue(lex, first, &link, second, noun)), cost: cost - at.put + TELLS * compound(one, two), whole: cost - at.put + TELLS * compound(one, two), missed: 0.0, dress: false, longer: false, same: false });
                        }
                    }
                }
                if at.link != 31 {
                    continue;
                }
                let b = lex.words(before).filter(|w| !w.1.never && self.here(w.1)).min_by(|a, b| rare(said.german, a.1.rare).total_cmp(&rare(said.german, b.1.rare)));
                if let Some((b, _)) = b {
                    // (that the two go together speaks for them)
                    let go = lex.after(b).find(|a| a.0 == id).map_or(0.0, |a| (rare(said.german, e.rare) + a.1.ln()).max(0.0) * TELLS);
                    put(Maybe { text: format!("{} {}", dressed(&lex.text(b)), text), cost: c - go, whole: if more > 0 { f32::MAX } else { c - go }, missed: 0.0, dress: false, longer: more > 0, same: false });
                }
            }
        };
        for w in ways.iter().filter(|w| w.node.at != 0) {
            if lex.ends(w.node) {
                end(w.node, w.cost, w.cut, 0);
            }
        }
        // how it may go on
        let mut open: Vec<(f32, Node, f32, u16, usize)> = ways.iter().take(10).filter(|w| w.node.at != 0).map(|w| (w.cost + TELLS * rare(said.german, w.node.best), w.node, w.cost, w.cut, 0)).collect();
        for _ in 0..70 {
            let Some(i) = (0..open.len()).min_by(|a, b| open[*a].0.total_cmp(&open[*b].0)) else { break };
            let (_, node, cost, cut, more) = open.swap_remove(i);
            if more > 0 && lex.ends(node) {
                end(node, cost, cut, more);
            }
            for c in lex.kids(node) {
                open.push((cost + TELLS * rare(said.german, c.best) + 0.02 * (more + 1) as f32, c, cost, cut, more + 1));
            }
        }
        // (what goes with the word before, and begins so)
        if let Some(b) = said.before {
            for (id, _) in lex.after(b).take(40) {
                let (text, e) = (lex.text(id), lex.entry(id));
                let l = letters_of(&text);
                if !e.never && self.here(e) && l.len() > letters.len() && l.starts_with(&letters) {
                    put(Maybe { text: dressed(&text), cost: own + TELLS * self.says(lex, learned, said, id, &text, e), whole: f32::MAX, missed: 0.0, dress: false, longer: true, same: false });
                }
            }
        }
        // what whoever writes here has taught it
        for (text, often, l) in learned.words() {
            let (cost, longer) = if l == letters {
                (own, false)
            } else if l.len() > letters.len() && l.starts_with(&letters) {
                (own, true)
            } else if l.len().abs_diff(letters.len()) <= 2 {
                (self.beside(typed, l), false)
            } else {
                continue;
            };
            if cost < own + 14.0 {
                let says = 8.4 - f32::from(often).ln() - if learned.pair(&said.written, text) > 0 { 2.5 } else { 0.0 };
                let same = text.to_lowercase() == small;
                put(Maybe { text: dressed(text), cost: cost + TELLS * says, whole: if longer { f32::MAX } else { cost + TELLS * says }, missed: cost - own, dress: l == letters && !same, longer, same });
            }
        }
        // and what was typed, if nobody knows it
        if !out.iter().any(|m| m.same) {
            let mut says = self.unknown(lex, said.german, &letters);
            let mut text = dressed(word);
            if let Some((c, whole)) = self.joined(lex, &letters, said.german).filter(|j| j.0 < says) {
                (says, text) = (c, dressed(&whole));
            }
            out.push(Maybe { text, cost: own + TELLS * says, whole: own + TELLS * says, missed: 0.0, dress: false, longer: false, same: true });
        }
        order(&mut out, |m| m.cost);
        out
    }

    /// What the fingers cost had they meant `word`: letter by letter, with one left out, too much, or in the other order.
    fn beside(&self, typed: &[(u8, At)], word: &[u8]) -> f32 {
        let (n, m) = (typed.len(), word.len());
        let mut rows = vec![vec![1e9f32; m + 1]; n + 1];
        rows[0][0] = 0.0;
        for i in 0..=n {
            let costs = (i < n).then(|| self.grid.costs(typed[i].0, typed[i].1));
            for j in 0..=m {
                let at = rows[i][j];
                if at > 1e6 {
                    continue;
                }
                if let Some(c) = costs.filter(|_| j < m) {
                    rows[i + 1][j + 1] = rows[i + 1][j + 1].min(at + c[word[j] as usize]);
                }
                if i < n {
                    rows[i + 1][j] = rows[i + 1][j].min(at + if j > 0 && typed[i].0 == word[j - 1] { TWICE } else { TOO_MUCH });
                }
                if j < m {
                    rows[i][j + 1] = rows[i][j + 1].min(at + if j > 0 && word[j] == word[j - 1] { LEFT_DOUBLE } else { LEFT_OUT });
                }
                if i + 1 < n && j + 1 < m && typed[i].0 == word[j + 1] && typed[i + 1].0 == word[j] {
                    rows[i + 2][j + 2] = rows[i + 2][j + 2].min(at + SWAPPED);
                }
            }
        }
        rows[n][m]
    }

    /// Which of them a space writes, and which are shown.
    fn choose(&self, lex: &Lexicon, learned: &Learned, word: &str, all: Vec<Maybe>, how: For) -> Thought {
        let back = word.len();
        let (own, own_text) = all.iter().find(|m| m.same).map_or((f32::MAX, word.to_string()), |m| (m.whole, m.text.clone()));
        let known = learned.count(word) > 0 || self.known(lex, word).is_some();
        let best = all.iter().filter(|m| m.whole < f32::MAX && !m.same && !learned.undone(word, &m.text)).min_by(|a, b| a.whole.total_cmp(&b.whole));
        let sure = |m: &Maybe| match (m.dress, known) {
            // (whoever searches finds "schon" as well, and a name is written as its owner likes)
            _ if how == For::Careful && m.dress => f32::MAX,
            // (whoever writes "schön" with its own key, or holds the letter, does not mean "schon")
            (true, _) if word.chars().any(|c| !c.is_ascii() && c.is_alphabetic()) => f32::MAX,
            (true, false) => DRESS,
            (true, true) => DRESSED,
            (false, false) => SURE + if how == For::Careful { CAREFUL } else { 0.0 },
            (false, true) => SURER + if how == For::Careful { CAREFUL } else { 0.0 },
        };
        // (in a short word one mistake is as much as there can be, and one letter is what it is: "i" alone gets large)
        let long = word.chars().count();
        let near = |m: &Maybe| m.dress || long > 1 && m.missed < if long < 4 { 7.0 } else { 99.0 };
        // (and what somebody has brought back once stands from then on, whatever else it could be)
        let stands = learned.stands(word);
        let mut swaps = best.filter(|m| !stands && near(m) && own - m.whole > sure(m)).map(|m| m.text.clone());
        // (the word itself, with the large letter it has or a sentence begins with)
        if swaps.is_none() && own_text != word && !stands && how == For::Talk {
            swaps = Some(own_text);
        }
        let more = all.iter().filter(|m| !m.same && Some(&m.text) != swaps.as_ref() && m.text != word && !learned.undone(word, &m.text)).take(3).map(|m| Swap { word: m.text.clone(), back }).collect();
        Thought { typed: word.into(), swaps: swaps.map(|word| Swap { word, back }), more }
    }

    /// What may come next.
    fn next(&self, lex: &Lexicon, learned: &Learned, said: &Said) -> Thought {
        let mut all: Vec<(f32, String)> = Vec::new();
        let mut put = |cost: f32, text: &str| match all.iter_mut().find(|a| a.1 == text) {
            Some(a) => a.0 = a.0.min(cost),
            None => all.push((cost, text.to_string())),
        };
        for (text, often) in learned.after(&said.written) {
            if often > 1 || said.before.is_none() {
                put(3.4 - f32::from(often).ln(), text);
            }
        }
        if let Some(b) = said.before {
            for (id, share) in lex.after(b).take(24) {
                let e = lex.entry(id);
                // (a word both languages have before it goes on in the one that is being written)
                let of = |r: u8| if r == NONE { 0.0 } else { 1.0 };
                let mine = said.german * of(e.rare[0]) + (1.0 - said.german) * of(e.rare[1]);
                if !e.never && mine > 0.02 {
                    put(-share.ln() - mine.ln(), &lex.text(id));
                }
            }
        }
        // (nothing is known to come after it: what comes after any word)
        for (n, (german, english)) in [("und", "and"), ("ist", "is"), ("mit", "to"), ("ich", "I")].into_iter().enumerate() {
            put(6.0 + n as f32, if said.german > 0.5 { german } else { english });
        }
        order(&mut all, |a| a.0);
        let more = all.into_iter().take(3).map(|(_, w)| Swap { word: if said.begins { large(&w) } else { w }, back: 0 }).collect();
        Thought { more, ..Thought::default() }
    }

    /// How likely each letter is to come next, for the touch itself (all of them together: 1). None: nothing begins so.
    pub fn letters(&self, lex: &Lexicon, text: &str) -> Option<[f32; 26]> {
        let (word, plain) = last_word(text);
        if !plain {
            return None;
        }
        let german = if self.beam.steps.is_empty() || self.only.is_some() { self.lean } else { self.beam.lean };
        let german = if self.only.is_some() { german } else { german.clamp(0.1, 0.9) };
        let node = lex.walk(letters_of(word).into_iter())?;
        let mut out = [0.0; 26];
        for k in lex.kids(node) {
            if let Some(o) = out.get_mut(k.letter as usize) {
                *o = (-0.7 * rare(german, k.best)).exp();
            }
        }
        let all: f32 = out.iter().sum();
        (all > 0.0).then(|| out.map(|p| p / all))
    }
}

/// How well a kind of word goes after a German word: less than nothing where it does, more where it does not. ("du" is followed by "gehst", "den" by a noun of its kind, "sehr" by "schön" and not by "schon".) These are guesses by
/// ear, in steps of a half, and the bench says that they help.
fn fits(before: u8, written: &str, class: u8) -> f32 {
    use Class::*;
    // (safe: only compared)
    let is = |all: &[Class]| all.iter().any(|c| *c as u8 == class);
    let (noun, verb) = (is(&[NounM, NounF, NounN, NounPl]), is(&[VInf, VIch, VDu, VEr, VPast]));
    let mut row: &[(&[Class], f32)] = &[];
    let mut small = [0u8; 12];
    let low = if written.len() <= small.len() {
        small[..written.len()].copy_from_slice(written.as_bytes());
        small[..written.len()].make_ascii_lowercase();
        std::str::from_utf8(&small[..written.len()]).unwrap_or("")
    } else {
        ""
    };
    match low {
        "ich" => row = &[(&[VIch], -1.5), (&[VPast], -0.5), (&[VInf, NounM, NounF, NounN, NounPl], 2.0), (&[VDu, VEr], 3.0)],
        "du" => row = &[(&[VDu], -2.5), (&[VIch, VInf, VEr], 2.5), (&[NounM, NounF, NounN, NounPl], 2.0)],
        "er" | "man" | "wer" | "jemand" | "niemand" => row = &[(&[VEr], -1.5), (&[VPast], -0.7), (&[VDu, VIch], 3.0), (&[VInf], 2.0), (&[NounM, NounF, NounN, NounPl], 2.0)],
        "es" => row = &[(&[VEr], -1.5), (&[VPast], -0.5), (&[VDu, VIch], 2.0)],
        "wir" => row = &[(&[VInf], -1.5), (&[VPast], -0.3), (&[VDu, VIch, VEr], 2.5), (&[NounM, NounF, NounN, NounPl], 2.0)],
        "sie" => row = &[(&[VInf, VEr], -0.7), (&[VPast], -0.5), (&[VDu, VIch], 2.5)],
        "ihr" => row = &[(&[VEr], -0.5), (&[NounM, NounN], -0.3), (&[VDu, VIch], 2.5)],
        "der" => row = &[(&[NounM], -1.0), (&[NounF, NounPl], -0.3), (&[NounN], 2.0), (&[AdjE], -1.0), (&[AdjEn], -0.3), (&[AdjEr, AdjEs, AdjEm, Adj], 1.0)],
        "den" => row = &[(&[NounM], -1.2), (&[NounPl], -0.3), (&[NounF, NounN], 2.0), (&[AdjEn], -1.5), (&[AdjE, AdjEr, AdjEs, AdjEm, Adj], 1.5)],
        "dem" => row = &[(&[NounM, NounN], -1.0), (&[NounF, NounPl], 2.5), (&[AdjEn], -1.2), (&[AdjE, AdjEr, AdjEs, AdjEm, Adj], 1.5)],
        "die" => row = &[(&[NounF, NounPl], -1.0), (&[NounM, NounN], 2.0), (&[AdjE], -1.0), (&[AdjEn], -0.5), (&[AdjEr, AdjEs, AdjEm, Adj], 1.0)],
        "das" => row = &[(&[NounN], -1.0), (&[NounM, NounF], 1.5), (&[AdjE], -0.7), (&[VEr], -0.3), (&[AdjEn, AdjEr, AdjEm], 1.0)],
        "ein" | "kein" | "mein" | "dein" | "sein" | "unser" | "euer" => row = &[(&[NounM, NounN], -1.0), (&[NounF, NounPl], 2.5), (&[AdjEr, AdjEs], -1.0), (&[AdjE, AdjEn, AdjEm], 1.5)],
        "eine" | "keine" | "meine" | "deine" | "seine" | "ihre" | "unsere" | "eure" | "diese" | "jede" | "welche" | "alle" => row = &[(&[NounF], -1.0), (&[NounPl], -0.7), (&[NounM, NounN], 2.5), (&[AdjE, AdjEn], -1.0), (&[AdjEr, AdjEs, AdjEm, Adj], 1.0)],
        "einen" | "keinen" | "meinen" | "deinen" | "seinen" | "ihren" | "unseren" | "diesen" | "jeden" => row = &[(&[NounM], -1.2), (&[NounPl], 0.3), (&[NounF, NounN], 2.0), (&[AdjEn], -1.5), (&[AdjE, AdjEr, AdjEs, AdjEm, Adj], 1.5)],
        "einem" | "keinem" | "meinem" | "deinem" | "seinem" | "ihrem" | "unserem" | "diesem" | "jedem" => row = &[(&[NounM, NounN], -1.0), (&[NounF, NounPl], 2.5), (&[AdjEn], -1.2), (&[AdjE, AdjEr, AdjEs, AdjEm, Adj], 1.5)],
        "einer" | "keiner" | "meiner" | "deiner" | "seiner" | "ihrer" | "unserer" | "dieser" | "jeder" => row = &[(&[NounF], -1.0), (&[NounN], 1.5), (&[AdjEn], -1.0), (&[AdjEr, AdjEs, AdjEm, Adj], 1.0)],
        "im" | "am" | "vom" | "zum" | "beim" => row = &[(&[NounM, NounN], -1.2), (&[NounF, NounPl], 2.0), (&[AdjEn], -1.0), (&[VInf], 0.5), (&[VIch, VDu, VEr, VPast, VPart], 2.0)],
        "ins" => row = &[(&[NounN], -1.5), (&[NounM, NounF, NounPl], 1.5), (&[VIch, VDu, VEr, VPast, VPart], 2.0)],
        "zur" => row = &[(&[NounF], -1.5), (&[NounM, NounN, NounPl], 2.0), (&[VIch, VDu, VEr, VPast, VPart], 2.0)],
        "zu" => row = &[(&[VInf], -1.2), (&[Adj], -0.7), (&[VIch, VDu, VEr, VPast], 2.0)],
        "mit" | "nach" | "von" | "bei" | "aus" | "auf" | "für" | "an" | "um" | "über" | "unter" | "vor" | "ohne" | "gegen" | "seit" | "bis" | "wegen" => row = &[(&[NounM, NounF, NounN, NounPl, Name], -0.4), (&[VIch, VDu, VEr, VPast], 1.5)],
        "sehr" | "total" | "echt" | "mega" | "ziemlich" | "besonders" | "extrem" => row = &[(&[Adj], -1.5), (&[Other, VIch, VDu, VEr, VInf, VPast], 1.0)],
        "so" | "ganz" | "richtig" | "wirklich" | "voll" | "etwas" | "viel" => row = &[(&[Adj], -1.5)],
        "ist" | "war" | "sind" | "bin" | "bist" | "waren" | "wäre" | "wird" | "seid" => row = &[(&[Adj], -0.5), (&[VPart], -0.3), (&[VIch, VDu, VEr], 1.5)],
        "habe" | "hast" | "hat" | "haben" | "habt" | "hab" | "hatte" | "hatten" => row = &[(&[VIch, VDu, VEr], 1.5)],
        "und" | "oder" | "in" | "als" | "wie" | "" => {}
        _ if (AdjE as u8..=AdjEm as u8).contains(&before) => return if noun { -0.9 } else if verb { 0.8 } else { 0.0 },
        _ if (NounM as u8..=NounPl as u8).contains(&before) => return if noun { 0.7 } else { 0.0 },
        _ => {}
    }
    row.iter().find(|r| is(r.0)).map_or(0.0, |r| r.1)
}
