//! Words that come one at a time, softly: what Violet says and writes, and what a person says to her (25 December, the owner: "right now
//! it just randomly appears ... I want it to appear smoother, word by word").
//!
//! **There is one law for all of them, wherever they stand** (27 December, the owner, of the page one talks on: "I don't think the text is coming in smoothly, it moves too much and not
//! soft, no good custom well eased animation"; and of dictated ones, the day before: "I don't really love the up movement of the text"). A word comes where it will stand, out of focus
//! and pale, and gets clear in 280 ms. That is all that is ever seen of it: it does not rise, it does not grow, and no other word moves for it. One reads along while they come, and what
//! moves cannot be read. (Asked of 123 people, live captions whose words stand still, whose new ones fade in and whose lines scroll smoothly were the most comfortable, the easiest to read
//! and the least tiring: Liu and others, Google Research, "Modeling and Improving Text Stability in Live Captions", CHI 2023.) So every line begins at the left: one in the middle has to
//! move with each word that comes after it.
//!
//! - **One after the other.** The next begins 45 ms after one, and when many come at once they follow each other so much faster that none of them waits longer than a quarter of a second:
//!   they never fall behind the voice.
//! - **What is not sure yet** is a step paler, and gets its full light where it stands. A word that turns out to be another one gives way to it on the spot.
//! - **A line there is no room for** (`window`) lifts the others first, all together, by one line, in one soft movement; then its first word comes where that will stand. The lines that went
//!   up are drawn as long as they can be seen: how they go out of sight says whoever draws them (`edges::Page::head_ends`).
//! - **In the middle** (`set_middle`; 367 of the canvas: "one bar, words in the middle", liked by the owner on 25 December, and since 27 December for whoever has it from the OS Store): each line stands in the middle of the page. A word
//!   comes at its end as ever, and the line glides until all of it is in the middle again; nothing in it moves against anything else in it.
//! - **All of it goes as one**, only paler, in 180 ms.
//!
//! ```ignore
//! let mut words = Words::new(spoken(), 312.0).window(9);
//! words.say(&f, "all that was said so far", now);      // again and again, as it grows
//! words.hear(&f, "what is sure", "what may change", now);
//! let still = words.step(now);
//! words.draw(cv, &f, x, top, WHITE, 1.0);
//! ```
//! Whatever is asked of it, the picture of a line whose words have all come is, dot for dot, what `Typography::label` draws of that line.
use super::focus;
use super::spring::{bezier, spring, Motion};
use super::tokens::Spring;
use super::{dark, px, snap, Style, Typography, SCALE};
use crate::canvas::{Canvas, Rect};
use crate::Color;
use std::time::{Duration, Instant};

/// How long a word comes, seconds; and how far out of focus it begins: so much of the size of its type (points), and never more than this.
pub const COMES: f32 = 0.28;
const SOFT: f32 = 0.21;
const BLUR: f32 = 5.0;
const EASE: [f32; 4] = [0.25, 0.6, 0.3, 1.0];
/// From one word to the next; and none waits longer than this for its turn, unless so many come at once (a paragraph that was written, never what a voice says) that they would begin
/// closer than the last of these.
pub const EACH: f32 = 0.045;
const LATEST: f32 = 0.25;
const LEAST: f32 = 0.02;
/// How long all of it goes, and a word that turned out to be another one.
pub const GOES: f32 = 0.18;
/// How much is seen of a word that may still change (the second of the inks on black), and how long it takes to be sure of it.
const UNSURE: f32 = (dark::SECOND & 0xff) as f32 / 255.0;
const SURE: f32 = 0.2;
/// A new line lifts the others, and its first word waits until they have nearly gone.
const LIFT: Spring = spring(0.45, 1.0);
const MAKES_ROOM: f32 = 0.18;
/// A line in the middle glides there on this, by whole pixels, and brakes for that as a page does.
const GLIDES: Spring = spring(0.50, 1.0);
const PIXELS: f32 = 30.0;
/// So many words ahead two texts are looked through for where they go on alike.
const AHEAD: usize = 4;

#[derive(Clone, Debug)]
struct Word {
    text: String,
    /// It begins a line of its own: so many line breaks stand before it.
    breaks: usize,
    /// When its turn is, once it may come at all; and when it began to come.
    due: Option<Instant>,
    began: Option<Instant>,
    /// Since when it is sure; None while it may still change.
    sure: Option<Instant>,
    /// Where it begins and where it ends in its line (points).
    at: (f32, f32),
}

/// A word as it is said now: its letters, the line breaks before it, and whether it will stay as it is.
type Said<'a> = (&'a str, usize, bool);

#[derive(Clone, Debug)]
struct Row {
    /// Its words, by number, and what is written in it.
    from: usize,
    to: usize,
    text: String,
    /// How many lines under the first one there is room for it stands: less than nothing, it has gone up over that.
    y: Motion,
    /// How far in it begins (points), and whether it was seen there: nothing, but where lines stand in the middle.
    x: Motion,
    placed: bool,
}

/// A word that is not said any more, on its way out.
#[derive(Clone, Debug)]
struct Gone {
    text: String,
    /// Where it stood in its line, and how far in that began.
    x: f32,
    off: f32,
    row: usize,
    seen: f32,
    at: Instant,
}

pub struct Words {
    style: Style,
    width: f32,
    /// So many lines there is room for (0: for all of them).
    window: usize,
    middle: bool,
    words: Vec<Word>,
    rows: Vec<Row>,
    gone: Vec<Gone>,
    last: Option<Instant>,
    /// Only so many words may have begun (a voice that has not said the others yet).
    until: usize,
    /// So many lines have their place by now; and until when no word begins, because they go to it.
    opened: usize,
    holds: Option<Instant>,
    leaves: Option<Instant>,
    now: Instant,
}

impl Words {
    /// Words in `style`, in lines at most `width` points wide.
    pub fn new(style: impl Into<Style>, width: f32) -> Words {
        let now = crate::frame::time();
        Words { style: style.into(), width, window: 0, middle: false, words: Vec::new(), rows: Vec::new(), gone: Vec::new(), last: None, until: usize::MAX, opened: 0, holds: None, leaves: None, now }
    }
    /// There is room for the last `rows` lines; the ones before them go up out of it.
    pub fn window(mut self, rows: usize) -> Words {
        self.window = rows;
        self
    }
    /// There is room for more lines now, or for fewer: they come back, or go, as with a new line.
    pub fn set_window(&mut self, rows: usize) {
        self.window = rows;
    }
    /// Every line stands in the middle from now on, or all begin at the left.
    pub fn set_middle(&mut self, middle: bool) {
        if std::mem::replace(&mut self.middle, middle) != middle {
            self.rows.iter_mut().for_each(|r| (r.x, r.placed) = (Motion::at(0.0), false));
        }
    }
    /// The width changed (a field with more in it): the lines are set anew.
    pub fn set_width(&mut self, f: &Typography, width: f32) {
        if (self.width - width).abs() > 0.01 {
            self.width = width;
            self.set_rows(f);
        }
    }

    /// The whole text as far as it is known. What was there already stays as it is, what is new waits for its turn.
    pub fn say(&mut self, f: &Typography, text: &str, now: Instant) {
        self.hear(f, text, "", now)
    }
    /// The same of somebody who is still speaking: `sure` is what will not change any more, `unsure` what may.
    pub fn hear(&mut self, f: &Typography, sure: &str, unsure: &str, now: Instant) {
        self.now = self.now.max(now);
        if self.leaves.is_some() {
            self.clear();
        }
        let (mut new, mut breaks): (Vec<Said>, usize) = (Vec::new(), 0);
        for (text, is_sure) in [(sure, true), (unsure, false)] {
            for (n, line) in text.split('\n').enumerate() {
                breaks += usize::from(n > 0);
                for word in line.split_whitespace() {
                    new.push((word, std::mem::take(&mut breaks), is_sure));
                }
            }
        }
        let same = new.iter().zip(&self.words).take_while(|(n, w)| n.0 == w.text && n.1 == w.breaks).count();
        // (what was sure once stays so: a word that is white does not get pale again because one goes on speaking)
        for (_, w) in new.iter().zip(&mut self.words).take(same).filter(|(n, w)| n.2 && w.sure.is_none()) {
            w.sure = Some(now);
        }
        if same < self.words.len() {
            self.give_way(f, &new, same);
        } else if same < new.len() {
            self.words.extend(new[same..].iter().map(|n| fresh(n, now)));
            self.set_rows(f);
        }
    }

    /// Only the first `words` words may come yet: what a voice has said so far.
    pub fn until(&mut self, words: usize) {
        self.until = words;
    }
    /// All of it stands, at once: a page one comes back to.
    pub fn settle(&mut self) {
        for w in &mut self.words {
            w.began.get_or_insert(self.now);
        }
        self.still();
    }
    /// What has come of it stands, at once: for whoever does not want movement.
    pub fn still(&mut self) {
        let long_ago = self.now.checked_sub(Duration::from_secs(5)).unwrap_or(self.now);
        for w in &mut self.words {
            w.began = w.began.map(|_| long_ago);
            w.sure = w.sure.map(|_| long_ago);
        }
        self.gone.clear();
        self.holds = None;
        self.opened = self.opened.max(self.rows());
        let goal = self.goal();
        for (n, r) in self.rows.iter_mut().enumerate() {
            r.y.set(n as f32 - goal);
        }
        self.finds_its_middle(self.now);
        for r in &mut self.rows {
            let there = r.x.target;
            r.x.set(there);
        }
    }
    /// All of it goes, together.
    pub fn leave(&mut self, now: Instant) {
        if self.leaves.is_none() && !self.words.is_empty() {
            self.leaves = Some(now);
            // (what had not come yet never does)
            let begun = self.begun();
            self.words.truncate(begun);
            for r in &mut self.rows {
                r.to = r.to.min(begun);
            }
            self.rows.retain(|r| r.from < r.to);
        }
    }
    /// The words that have not come yet never do; the ones that are there stay.
    pub fn stop(&mut self, f: &Typography) {
        let begun = self.begun();
        self.words.truncate(begun);
        self.set_rows(f);
    }
    pub fn clear(&mut self) {
        (self.words, self.rows, self.gone) = (Vec::new(), Vec::new(), Vec::new());
        (self.last, self.leaves, self.holds, self.until, self.opened) = (None, None, None, usize::MAX, 0);
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// The words that are known, and how many of them have begun to come.
    pub fn count(&self) -> (usize, usize) {
        (self.words.len(), self.words.iter().filter(|w| w.began.is_some()).count())
    }
    /// The lines that are set (of all of it, whatever there is room for). A line none of whose words has come yet counts only once
    /// its first one does.
    pub fn rows(&self) -> usize {
        self.rows.iter().filter(|r| self.words[r.from].began.is_some()).count()
    }
    /// The lines in which anything is seen: those of words that are on their way out, too.
    pub fn rows_seen(&self) -> usize {
        self.gone.iter().map(|g| g.row + 1).fold(self.rows(), usize::max)
    }
    /// How far the first line has gone up over the first one there is room for (points).
    pub fn up(&self) -> f32 {
        self.rows.first().map_or(0.0, |r| (-r.y.value * self.style.line).max(0.0))
    }
    /// From which line to which something is another one with the next picture, counted from the first there is room for. None: nothing is.
    pub fn stirs(&self) -> Option<(usize, usize)> {
        if self.leaves.is_some() || self.rows.iter().any(|r| r.y.moving()) {
            // (the last one that was there goes up out of the place where the next one comes)
            let low = self.rows.iter().filter(|r| self.words[r.from].began.is_some()).map(|r| r.y.value.ceil()).fold(0.0, f32::max);
            return Some((0, (low as usize).max(self.opened.saturating_sub(self.goal() as usize + 1))));
        }
        let moves = |i: usize| match self.words[i].began {
            None => i < self.until,
            Some(at) => self.age(at) < COMES || self.words[i].sure.is_some_and(|s| self.age(s) < SURE),
        };
        let own = self.rows.iter().enumerate().filter(|(_, r)| r.x.moving() || (r.from..r.to).any(moves)).map(|(n, _)| n);
        let all = own.chain(self.gone.iter().map(|g| g.row)).map(|n| n.saturating_sub(self.goal() as usize));
        all.fold(None, |a, n| Some(a.map_or((n, n), |(from, to): (usize, usize)| (from.min(n), to.max(n)))))
    }
    pub fn line_height(&self) -> f32 {
        self.style.line
    }
    /// Where the next letter would go, from the page's left and the first line there is room for (points): behind the last word that is there.
    pub fn end(&self, f: &Typography) -> (f32, f32) {
        let begun = self.begun();
        let Some(row) = self.rows.iter().rev().find(|r| r.from < begun) else { return (0.0, 0.0) };
        let units = self.units_before(row, begun.min(row.to));
        let upto: String = row.text.chars().take(units.saturating_sub(usize::from(begun < row.to))).collect();
        (snap(row.x.value) + f.width(self.style, &upto), row.y.value * self.style.line)
    }

    /// One frame further: words whose turn it is begin. True while something moves or waits.
    pub fn step(&mut self, now: Instant) -> bool {
        self.now = self.now.max(now);
        let now = self.now;
        if let Some(at) = self.leaves {
            if now.saturating_duration_since(at).as_secs_f32() >= GOES {
                self.clear();
                return false;
            }
            self.go_on(now);
            return true;
        }
        let may = self.until.min(self.words.len());
        self.turns(may, now);
        self.holds.take_if(|until| *until <= now);
        for i in 0..may {
            let Word { began: None, due: Some(due), .. } = self.words[i] else { continue };
            let turn = self.last.map_or(due, |l| due.max(l + Duration::from_secs_f32(LEAST)));
            if turn > now || self.holds.is_some() {
                break;
            }
            // (a line that begins has its place from now on. Where there is no room for one more the others go up first)
            if let Some(n) = self.rows.iter().position(|r| r.from == i).filter(|n| *n >= self.opened) {
                self.opened = n + 1;
                if self.window > 0 && n >= self.window {
                    self.holds = Some(now + Duration::from_secs_f32(MAKES_ROOM));
                    break;
                }
            }
            // (within a frame each keeps its own instant; one that is late begins now)
            let begins = if now.saturating_duration_since(turn) > Duration::from_millis(40) { now } else { turn };
            self.words[i].began = Some(begins);
            self.last = Some(begins);
        }
        self.gone.retain(|g| now.saturating_duration_since(g.at).as_secs_f32() < GOES);
        let (goal, opened) = (self.goal(), self.opened);
        for (n, r) in self.rows.iter_mut().enumerate() {
            let y = n as f32 - goal;
            // (one that nobody has seen stands at once where it will)
            if n < opened && self.words[r.from].began.is_some() { r.y.aim_at(y, now) } else { r.y.set(y) }
        }
        self.finds_its_middle(now);
        self.go_on(now);
        self.moving()
    }
    pub fn moving(&self) -> bool {
        self.leaves.is_some()
            || self.holds.is_some()
            || !self.gone.is_empty()
            || self.rows.iter().any(|r| r.y.moving() || r.x.moving())
            || self.words.iter().enumerate().any(|(i, w)| match w.began {
                None => i < self.until,
                Some(at) => self.age(at) < COMES || w.sure.is_some_and(|s| self.age(s) < SURE),
            })
    }

    /// All of it, the first line there is room for at `top`; `ink` is an opaque colour, and `seen` how much there is of all of it.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, x: f32, top: f32, ink: Color, seen: f32) {
        let seen = seen * (1.0 - self.leaves.map_or(0.0, |at| soft(self.age(at) / GOES)));
        // (what is beside its line because it is out of focus is seen as well; nothing costs anything that is not in what is drawn now)
        let round = 3.0 * self.blur();
        for row in &self.rows {
            let y = snap(top + row.y.value * self.style.line);
            if px(y + self.style.line + round) > cv.clip().y0 && px(y - round) < cv.clip().y1 {
                self.draw_row(cv, f, row, x + snap(row.x.value), y, ink, seen);
            }
        }
        for g in &self.gone {
            let k = soft(self.age(g.at) / GOES);
            let y = self.rows.get(g.row).map_or(g.row as f32 - self.goal(), |r| r.y.value);
            self.one(cv, f, &g.text, 0..usize::MAX, x + g.off + g.x, snap(top + y * self.style.line), ink, seen * g.seen * (1.0 - k), 0.0);
        }
    }

    // ------------------------------------------------------------------------------------------------- within

    fn age(&self, at: Instant) -> f32 {
        self.now.saturating_duration_since(at).as_secs_f32()
    }
    /// So many words, from the first one on, have begun.
    fn begun(&self) -> usize {
        self.words.iter().take_while(|w| w.began.is_some()).count()
    }
    fn blur(&self) -> f32 {
        blur_of(self.style.size)
    }
    /// So many lines have gone up, or go. (One that is not needed any more leaves its room as it is: what stands does not come down again.)
    fn goal(&self) -> f32 {
        if self.window == 0 { 0.0 } else { self.opened.saturating_sub(self.window) as f32 }
    }
    /// Each word that may come has its turn: after the one before it, and so soon that none of them waits too long.
    fn turns(&mut self, may: usize, now: Instant) {
        let waits: Vec<usize> = (0..may).filter(|i| self.words[*i].began.is_none()).collect();
        if waits.iter().all(|i| self.words[*i].due.is_some()) {
            return;
        }
        let gap = EACH.min(LATEST / waits.len().saturating_sub(1).max(1) as f32);
        let from = self.last.map_or(now, |l| now.max(l + Duration::from_secs_f32(gap)));
        for (n, i) in waits.into_iter().enumerate() {
            let turn = from + Duration::from_secs_f32(gap * n as f32);
            let due = &mut self.words[i].due;
            *due = Some(due.map_or(turn, |d| d.min(turn)));
        }
    }
    /// A frame further for the lines that go up.
    fn go_on(&mut self, now: Instant) {
        for r in &mut self.rows {
            r.y.advance(now, &LIFT, 0.002);
            r.x.advance_evenly(now, &GLIDES, PIXELS);
        }
    }
    /// Each line goes to where what is there of it stands in the middle, on a whole pixel. One that nobody has seen stands there at once.
    fn finds_its_middle(&mut self, now: Instant) {
        if !self.middle {
            return;
        }
        for r in &mut self.rows {
            let Some(last) = (r.from..r.to).take_while(|i| self.words[*i].began.is_some()).last() else { continue };
            let to = snap((self.width - self.words[last].at.1) / 2.0);
            if std::mem::replace(&mut r.placed, true) { r.x.aim_at(to, now) } else { r.x.set(to) }
        }
    }
    /// How much there is of word `i`, and how far out of focus it is (points).
    fn way(&self, i: usize) -> Option<(f32, f32)> {
        let w = &self.words[i];
        let k = soft(self.age(w.began?) / COMES);
        let sure = w.sure.map_or(0.0, |s| (self.age(s) / SURE).clamp(0.0, 1.0));
        Some((k * (UNSURE + (1.0 - UNSURE) * sure), self.blur() * (1.0 - k)))
    }
    /// How many letters of a line stand before its word `word` (counted over all words).
    fn units_before(&self, row: &Row, word: usize) -> usize {
        self.words[row.from..word].iter().map(|w| w.text.chars().count() + 1).sum()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(&self, cv: &mut Canvas, f: &Typography, row: &Row, x: f32, top: f32, ink: Color, seen: f32) {
        // words beside each other that stand the same way are drawn together
        let mut i = row.from;
        let mut units = 0;
        while i < row.to {
            let Some(way) = self.way(i) else { break };
            let (mut j, mut n) = (i, 0);
            loop {
                n += self.words[j].text.chars().count() + 1;
                j += 1;
                if way.1 > 0.0 || j >= row.to || self.way(j) != Some(way) {
                    break;
                }
            }
            self.one(cv, f, &row.text, units..units + n, x, top, ink, seen * way.0, way.1);
            (i, units) = (j, units + n);
        }
    }

    /// The letters `part` of a line, each where the whole line has it.
    #[allow(clippy::too_many_arguments)]
    fn one(&self, cv: &mut Canvas, f: &Typography, line: &str, part: std::ops::Range<usize>, x: f32, top: f32, ink: Color, seen: f32, blur: f32) {
        if seen <= 0.004 {
            return;
        }
        if seen >= 0.996 && blur == 0.0 {
            return f.label_part(cv, self.style, line, part, x, top, ink);
        }
        let before: String = line.chars().take(part.start).collect();
        let (from, all) = (f.width(self.style, &before), f.width(self.style, &line.chars().take(part.end).collect::<String>()));
        let room = Rect::new(px(x + from) - 4, px(top) - 2, px(x + all) + 4, px(top + self.style.line) + 6);
        // (moved by whole pixels, as a page is that scrolls: a line on half a point would be set a pixel lower, and the word would tremble)
        let shift = cv.shift_y();
        focus::soft(cv, room, blur, seen, ink, |own, dx, dy| {
            own.shift_by(dy + shift);
            f.label_part(own, self.style, line, part, x + dx as f32 / SCALE, top + dy as f32 / SCALE, 0xFFFF_FFFF);
        });
    }

    fn lets_go(&mut self, i: usize) {
        let Some((seen, _)) = self.way(i) else { return };
        let Some(row) = self.rows.iter().position(|r| (r.from..r.to).contains(&i)) else { return };
        let gone = Gone { text: self.words[i].text.clone(), x: self.words[i].at.0, off: snap(self.rows[row].x.value), row, seen, at: self.now };
        self.gone.push(gone);
    }

    /// The text is another one now, and nothing of it moves. A word that is still said and stands where it stood is left alone; every other one goes from where it stands,
    /// and what is said comes where it belongs, both at once.
    fn give_way(&mut self, f: &Typography, new: &[Said], same: usize) {
        let now = self.now;
        let stay = self.still_said(new, same);
        let mut words: Vec<Word> = new.iter().map(|n| fresh(n, now)).collect();
        // what each of them was as it stood there: its line, its place in it, and how much of it was seen
        let mut stood: Vec<Option<Gone>> = vec![None; new.len()];
        let mut left = stay.iter().peekable();
        for i in 0..self.words.len() {
            let Some(&(_, j)) = left.next_if(|s| s.0 == i) else {
                self.lets_go(i);
                continue;
            };
            let was = &self.words[i];
            (words[j].due, words[j].began, words[j].sure) = (was.due, was.began, was.sure.or(new[j].2.then_some(now)));
            let Some((seen, _)) = self.way(i) else { continue };
            stood[j] = self.rows.iter().position(|r| (r.from..r.to).contains(&i)).map(|row| Gone { text: was.text.clone(), x: was.at.0, off: snap(self.rows[row].x.value), row, seen, at: now });
        }
        // (no word waits for its turn before one that is there already)
        let there = stood.iter().rposition(Option::is_some).map_or(0, |j| j + 1);
        for w in &mut words[..there] {
            w.began.get_or_insert(now);
        }
        self.words = words;
        self.set_rows(f);
        for (j, was) in stood.into_iter().enumerate() {
            let Some(was) = was else { continue };
            let Some(row) = self.rows.iter().position(|r| (r.from..r.to).contains(&j)) else { continue };
            if row != was.row || (self.words[j].at.0 - was.x).abs() > 0.26 {
                self.words[j].began = Some(now);
                self.gone.push(was);
            }
        }
    }

    /// Which of the words that stand there are still said, and which of the new ones each of them is. Where the two texts part, the next
    /// word they share is looked for, the nearest first; without one near, a word is another one now, and it goes on from the next.
    fn still_said(&self, new: &[Said], same: usize) -> Vec<(usize, usize)> {
        let is = |i: usize, j: usize| self.words.get(i).zip(new.get(j)).is_some_and(|(w, n)| w.breaks == n.1 && alike(&w.text, n.0));
        let mut stay: Vec<(usize, usize)> = (0..same).map(|i| (i, i)).collect();
        let (mut i, mut j) = (same, same);
        while i < self.words.len() && j < new.len() {
            let mut near = (0..=2 * AHEAD).flat_map(|far| (0..=far).map(move |x| (x, far - x)));
            match near.find(|&(x, y)| x <= AHEAD && y <= AHEAD && is(i + x, j + y)) {
                Some((x, y)) => {
                    stay.push((i + x, j + y));
                    (i, j) = (i + x + 1, j + y + 1);
                }
                None => (i, j) = (i + 1, j + 1),
            }
        }
        stay
    }

    /// Words into lines, as many as fit, and where in them each word stands. A line that was there stays where it is.
    fn set_rows(&mut self, f: &Typography) {
        let (gap, mut end) = (f.width(self.style, " "), 0.0);
        let mut rows: Vec<Row> = Vec::new();
        for (i, w) in self.words.iter_mut().enumerate() {
            if let Some(row) = rows.last_mut().filter(|_| w.breaks == 0) {
                let longer = format!("{} {}", row.text, w.text);
                let wide = f.width(self.style, &longer);
                if wide <= self.width {
                    (row.text, row.to) = (longer, i + 1);
                    w.at = (end + gap, wide);
                    end = wide;
                    continue;
                }
            }
            // (an empty line between two paragraphs is a line)
            end = f.width(self.style, &w.text);
            w.at = (0.0, end);
            let (y, x, placed) = self.rows.get(rows.len()).map_or((Motion::at(rows.len() as f32), Motion::at(0.0), false), |r| (r.y, r.x, r.placed));
            rows.push(Row { from: i, to: i + 1, text: w.text.clone(), y, x, placed });
        }
        self.rows = rows;
    }
}

/// A word nobody has seen yet. (One that is sure needs no time for it: only one that was heard gets sure.)
fn fresh(said: &Said, now: Instant) -> Word {
    Word { text: said.0.into(), breaks: said.1, due: None, began: None, sure: said.2.then_some(now - Duration::from_secs(1)), at: (0.0, 0.0) }
}
/// How far what comes this way has come, `k` of its time: for all that comes with words, or as they do.
pub fn soft(k: f32) -> f32 {
    bezier(EASE, k.clamp(0.0, 1.0))
}
/// How far out of focus words begin in type of this size: small type less, or they would be gone altogether.
fn blur_of(size: f32) -> f32 {
    (size * SOFT).min(BLUR)
}
/// One line that comes the way words do, and does not change: `k` of it is there (`soft`), and `seen` of all of this. One that stands is what `Typography::label` draws.
#[allow(clippy::too_many_arguments)]
pub fn line(cv: &mut Canvas, f: &Typography, style: impl Into<Style>, text: &str, x: f32, top: f32, ink: Color, k: f32, seen: f32) {
    let (style, seen) = (style.into(), k.max(0.0) * seen);
    if seen >= 0.996 {
        return f.label(cv, style, text, x, top, ink);
    }
    let room = Rect::new(px(x) - 4, px(top) - 2, px(x + f.width(style, text)) + 4, px(top + style.line) + 6);
    let shift = cv.shift_y();
    focus::soft(cv, room, blur_of(style.size) * (1.0 - k), seen, ink, |own, dx, dy| {
        own.shift_by(dy + shift);
        f.label(own, style, text, x + dx as f32 / SCALE, top + dy as f32 / SCALE, 0xFFFF_FFFF);
    });
}
/// The same word, maybe written another way: capitals and commas come when a sentence is understood.
pub fn alike(a: &str, b: &str) -> bool {
    fn letters(w: &str) -> impl Iterator<Item = char> + '_ {
        w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase)
    }
    a == b || letters(a).next().is_some() && letters(a).eq(letters(b))
}

#[cfg(test)]
mod tests;
