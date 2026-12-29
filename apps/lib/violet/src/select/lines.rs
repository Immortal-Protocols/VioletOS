//! A text as it stands on the glass: which part of it each line is, and where in it a letter stands. The application sets its lines
//! itself and says where they are (`Text`); nothing here lays them out again.
use super::letters;
use crate::faceplate::{Style, Typography};
use std::{ops::Range, rc::Rc};

/// A line: the part of the text it shows, and the upper left corner of its box on the glass (points).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub x: f32,
    pub y: f32,
}

/// What can be done with a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    /// It is only read.
    #[default]
    Read,
    /// One writes in it.
    Write,
    /// A password: dots on the glass. It can be put in, and never taken out.
    Secret,
    /// One that is shown as it is. It cannot be taken out either.
    Shown,
}
impl Kind {
    /// Nothing of it leaves the field.
    pub fn is_secret(self) -> bool {
        matches!(self, Kind::Secret | Kind::Shown)
    }
}

/// A text of the page, as it was drawn last.
#[derive(Clone, Copy, Debug)]
pub struct Text<'a> {
    /// The same text has the same name in every frame, and no other one has it.
    pub id: u64,
    pub text: &'a str,
    pub lines: &'a [Line],
    pub style: Style,
    /// Where on the glass it can be seen: left, top, right, bottom.
    pub seen: [f32; 4],
    pub kind: Kind,
    /// Where the next letter goes, if the application keeps that itself.
    pub caret: Option<usize>,
    /// It takes no more than so many bytes.
    pub most: usize,
    /// One writes in it now: the keyboard is up for it, and its caret can be seen.
    pub awake: bool,
    /// It has one line, whatever is put in.
    pub one: bool,
    /// Violet can be asked about what is taken of it.
    pub ring: bool,
    /// Nothing is written there yet, and what could be stands in its place.
    pub hint: bool,
}

impl<'a> Text<'a> {
    /// A text that is only read.
    pub fn read(id: u64, text: &'a str, lines: &'a [Line], style: impl Into<Style>, seen: [f32; 4]) -> Text<'a> {
        Text { id, text, lines, style: style.into(), seen, kind: Kind::Read, caret: None, most: usize::MAX, awake: false, one: false, ring: true, hint: false }
    }
    /// What one writes, `most` bytes of it at most.
    pub fn write(id: u64, text: &'a str, lines: &'a [Line], style: impl Into<Style>, seen: [f32; 4], most: usize) -> Text<'a> {
        Text { kind: Kind::Write, most, awake: true, ..Text::read(id, text, lines, style, seen) }
    }
    /// A password.
    pub fn secret(self) -> Text<'a> {
        Text { kind: Kind::Secret, ..self }
    }
    /// A field of one line: a search, a name.
    pub fn one_line(self) -> Text<'a> {
        Text { one: true, ..self }
    }
    /// Without Violet's ring among its words: what is written there goes to her anyway.
    pub fn without_ring(self) -> Text<'a> {
        Text { ring: false, ..self }
    }
    /// While it is empty a hint stands where its words will begin: the caret keeps clear of it.
    pub fn hinted(self, yes: bool) -> Text<'a> {
        Text { hint: yes, ..self }
    }
    /// Nobody writes in it now unless `yes`.
    pub fn awake_if(self, yes: bool) -> Text<'a> {
        Text { awake: yes, ..self }
    }
    /// The application keeps the caret itself, and draws it: it is there.
    pub fn with_caret(self, at: usize) -> Text<'a> {
        Text { caret: Some(at), ..self }
    }
    pub(super) fn awake(&self) -> bool {
        self.awake
    }
    pub fn writes(&self) -> bool {
        self.kind != Kind::Read
    }
    /// How high its lines are.
    pub fn high(&self) -> f32 {
        self.style.line
    }

    /// The line the place `at` is in. `end`: it is the end of something that was taken, which belongs to the line before it.
    pub fn line_of(&self, at: usize, end: bool) -> usize {
        let last = self.lines.len().saturating_sub(1);
        let n = self.lines.partition_point(|l| l.from <= at).saturating_sub(1).min(last);
        if end && n > 0 && self.lines[n].from == at && at > self.lines[n - 1].from { n - 1 } else { n }
    }
    /// The line a height on the glass means: the one whose middle is nearest.
    pub fn line_at(&self, y: f32) -> usize {
        let far = |n: usize| (self.lines[n].y + self.high() / 2.0 - y).abs();
        (0..self.lines.len()).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0)
    }
    /// What is written in a line, as it stands there: of a password its dots.
    pub fn shown(&self, n: usize) -> std::borrow::Cow<'a, str> {
        let line = &self.text[self.part(n)];
        if self.kind == Kind::Secret { "•".repeat(letters_in(line)).into() } else { line.into() }
    }
    pub fn part(&self, n: usize) -> Range<usize> {
        let (l, all) = (self.lines.get(n).copied().unwrap_or_default(), self.text.len());
        letters::place(self.text, l.from.min(all))..letters::place(self.text, l.to.min(all)).max(letters::place(self.text, l.from.min(all)))
    }
}
fn letters_in(text: &str) -> usize {
    let (mut n, mut at) = (0, 0);
    while at < text.len() {
        at = letters::next(text, at);
        n += 1;
    }
    n
}

/// Where the letters of one line stand: each place between two of them, and how far along the line it is.
type Steps = Rc<Vec<(usize, f32)>>;

/// The lines that were looked at lately. A finger is in one line at a time, so a frame under it measures none, or one.
#[derive(Default)]
pub struct Rule(Vec<(u64, Steps)>, pub(super) usize);

impl Rule {
    pub fn steps(&mut self, f: &Typography, t: &Text, n: usize) -> Steps {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let part = t.part(n);
        let mut h = DefaultHasher::new();
        (&t.text[part.clone()], part.start, t.style.size.to_bits(), t.style.weight, t.kind == Kind::Secret).hash(&mut h);
        let key = h.finish();
        if let Some(i) = self.0.iter().position(|k| k.0 == key) {
            let hit = self.0.remove(i);
            self.0.push(hit);
        } else {
            if self.0.len() >= 12 {
                self.0.remove(0);
            }
            self.1 += 1;
            self.0.push((key, Rc::new(steps(f, t, part))));
        }
        self.0[self.0.len() - 1].1.clone()
    }
    /// How far along its line the place `at` is.
    pub fn x(&mut self, f: &Typography, t: &Text, n: usize, at: usize) -> f32 {
        let steps = self.steps(f, t, n);
        steps.iter().rev().find(|s| s.0 <= at).map_or(0.0, |s| s.1)
    }
    /// The place in line `n` that is nearest to `x` (points along the line).
    pub fn near(&mut self, f: &Typography, t: &Text, n: usize, x: f32) -> usize {
        let steps = self.steps(f, t, n);
        // (behind the space a line ends with, the next one begins)
        let turns = t.lines.get(n + 1).is_some_and(|l| l.from == t.part(n).end);
        let all = if turns && steps.len() > 1 { &steps[..steps.len() - 1] } else { &steps[..] };
        all.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map_or(t.part(n).start, |s| s.0)
    }
    /// Where the letter begins that lies at `x`; beyond an end of the line its first or its last one.
    pub fn letter(&mut self, f: &Typography, t: &Text, n: usize, x: f32) -> usize {
        let steps = self.steps(f, t, n);
        let last = steps.len().saturating_sub(2);
        steps[..=last].iter().rev().find(|s| s.1 <= x).map_or(steps[0].0, |s| s.0)
    }
}
/// What is measured here is what is drawn: letters that are one stand on one place.
fn steps(f: &Typography, t: &Text, part: Range<usize>) -> Vec<(usize, f32)> {
    let line = &t.text[part.clone()];
    let mut out = vec![(part.start, 0.0)];
    if t.kind == Kind::Secret {
        let dot = f.width(t.style, "•");
        let mut at = 0;
        while at < line.len() {
            at = letters::next(line, at);
            out.push((part.start + at, dot * out.len() as f32));
        }
        return out;
    }
    let mut end = letters::next(line, 0);
    f.steps(t.style, line, |at, wide| {
        if at >= end {
            out.push((part.start + at, wide));
            end = letters::next(line, at);
        }
    });
    // (what is not drawn at all, a joiner at the very end, belongs to the last one)
    if out.last().is_some_and(|l| l.0 < part.end) {
        let wide = out[out.len() - 1].1;
        out.push((part.end, wide));
    }
    out
}

/// A text set in lines no wider than `w`, the first one's box beginning at (x, y): words whole, one that is too long for any line broken.
/// For an application that has no lines of its own; it is worth keeping what comes out as long as the text stays.
pub fn set(f: &Typography, style: impl Into<Style>, text: &str, x: f32, y: f32, w: f32) -> Vec<Line> {
    let style = style.into();
    let mut out: Vec<Line> = Vec::new();
    let mut add = |from: usize, to: usize| {
        let y = y + style.line * out.len() as f32;
        out.push(Line { from, to, x, y });
    };
    let mut start = 0;
    loop {
        let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let (mut from, mut begun, mut space) = (start, 0.0, None);
        let line = &text[start..end];
        f.steps(style, line, |at, wide| {
            let (at, letter) = (start + at, letters::prev(text, start + at));
            if &text[letter..at] == " " {
                space = Some((at, wide));
            } else if wide - begun > w && letter > from {
                // at the last space; or, in a word no line has room for, before this letter
                let (cut, x) = space.take().filter(|s| s.0 > from).unwrap_or((letter, wide - f.width(style, &text[letter..at])));
                add(from, cut);
                (from, begun) = (cut, x);
            }
        });
        add(from, end);
        if end == text.len() {
            return out;
        }
        start = end + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: Style = Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: -0.008, uppercase: false };
    const ALL: [f32; 4] = [0.0, 0.0, 360.0, 800.0];

    #[test]
    fn lines_hold_all_of_the_text_and_no_word_is_cut() {
        let f = Typography::load();
        let text = "Maps was open for two hours and used a tenth of your battery.\n\nIt doesn’t need to be open now 👨‍👩‍👧‍👦👍🏽.\n";
        let lines = set(&f, SAID, text, 24.0, 100.0, 200.0);
        let parts: Vec<&str> = lines.iter().map(|l| &text[l.from..l.to]).collect();
        assert_eq!((parts[0], parts[parts.len() - 1]), ("Maps was open for two ", ""), "{parts:?}");
        assert!(parts.contains(&""), "an empty line is one: {parts:?}");
        assert_eq!(parts.iter().map(|p| p.len()).sum::<usize>() + 3, text.len(), "only the ends of lines are not in one");
        for (n, l) in lines.iter().enumerate() {
            assert!(f.width(SAID, text[l.from..l.to].trim_end()) <= 200.0 && l.y == 100.0 + 24.0 * n as f32);
        }
        // a word no line has room for is broken between two letters
        let long = "a 👨‍👩‍👧‍👦👨‍👩‍👧‍👦👨‍👩‍👧‍👦👨‍👩‍👧‍👦👨‍👩‍👧‍👦 b";
        let lines = set(&f, SAID, long, 0.0, 0.0, 40.0);
        assert!(lines.len() >= 3 && lines.iter().all(|l| letters::place(long, l.from) == l.from), "{lines:?}");
        assert_eq!(set(&f, SAID, "", 3.0, 4.0, 100.0), [Line { from: 0, to: 0, x: 3.0, y: 4.0 }]);
    }

    #[test]
    fn a_place_is_where_its_letter_is_drawn() {
        let f = Typography::load();
        let text = "Tea e\u{301} 👨‍👩‍👧‍👦👍🏽! AVATAR";
        let lines = set(&f, SAID, text, 10.0, 0.0, 400.0);
        let t = Text::read(1, text, &lines, SAID, ALL);
        let mut rule = Rule::default();
        let steps = rule.steps(&f, &t, 0);
        assert_eq!(steps.iter().map(|s| s.0).collect::<Vec<_>>(), {
            let (mut all, mut at) = (vec![0], 0);
            while at < text.len() {
                at = letters::next(text, at);
                all.push(at);
            }
            all
        });
        for (at, x) in steps.iter() {
            assert!((x - f.width(SAID, &text[..*at])).abs() < 0.01, "{at}: {x}");
            assert_eq!(rule.near(&f, &t, 0, *x), *at, "a finger on it means it");
        }
        assert!((rule.x(&f, &t, 0, text.len()) - f.width(SAID, text)).abs() < 0.01);
    }

    #[test]
    fn the_end_of_a_line_and_the_beginning_of_the_next_are_one_place_on_two_lines() {
        let f = Typography::load();
        let text = "one two three four five six seven";
        let lines = set(&f, SAID, text, 0.0, 0.0, 80.0);
        let t = Text::write(1, text, &lines, SAID, ALL, 100);
        let turn = lines[1].from;
        assert_eq!((t.line_of(turn, false), t.line_of(turn, true), t.line_of(0, true), t.line_of(text.len(), false)), (1, 0, 0, lines.len() - 1));
        // a finger far right of a line means its last letter, not the first one of the next line
        let mut rule = Rule::default();
        assert_eq!(&text[..rule.near(&f, &t, 0, 300.0)], text[..turn].trim_end());
        assert_eq!(rule.near(&f, &t, lines.len() - 1, 300.0), text.len());
        assert_eq!((t.line_at(-50.0), t.line_at(30.0), t.line_at(900.0)), (0, 1, lines.len() - 1));
    }

    #[test]
    fn a_password_is_dots_with_the_places_of_its_letters() {
        let f = Typography::load();
        let lines = [Line { from: 0, to: 13, x: 0.0, y: 0.0 }];
        let t = Text::write(1, "lämp👍🏽", &lines, SAID, ALL, 100).secret();
        let mut rule = Rule::default();
        let steps = rule.steps(&f, &t, 0);
        let dot = f.width(SAID, "•");
        assert_eq!((t.shown(0).as_ref(), steps.len()), ("•••••", 6));
        assert!(steps.iter().enumerate().all(|(n, s)| (s.1 - dot * n as f32).abs() < 0.01), "{steps:?}");
    }
}
