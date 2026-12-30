//! A few lines in the middle of the page, then the next ones: what one says to Violet and what she says while one talks to her. (28 December, the owner: "I think it makes most sense to have it appear in the center, to be center aligned, and then
//! have like a minimum amount of lines before like it all erases and it starts the next line, like 3 lines or something".)
//!
//! - **A word comes at the end of its line**, as everywhere (words.rs): out of focus, pale, clear in 280 ms. The line is pushed apart by it evenly to both sides, on one spring, and it comes with the line: nothing in a line ever moves against
//!   anything else in it. Of several words that are said at once the line goes once, to where all of them will have room, and none comes before it has some (`BESIDE`). Where a line ends is settled before: one begins when the last is full, and no word goes from one to the other.
//! - **All lines there are stand about the middle.** One more, and those over it make half of its room, all of them as one body with the new one under them.
//! - **When they are full** and the next word comes, all of them go, together: up by half a line and gone in a quarter of a second; and the first of the next ones begins in the middle. So they do where a sentence has ended in the last line: a new
//!   one is not begun in what is left of it.
//! - What is written and not said (a long answer that is there at once) stands long enough to be read before the next lines come.
//! - What stands is not on whole pixels while it glides, but between them (`carried::Mask`): no letter takes a pixel at once, and where it rests it is, dot for dot, what a label draws there.
use super::*;

/// One word more, or one line: all of it goes to its new place on this, and brakes for it as a page does (points a second).
const GLIDES: Spring = spring(0.45, 1.0);
const PACE: f32 = 30.0;
/// A word that comes may reach so far over the end of the longest line (points): the line is still on its way, and the word hardly there.
const BESIDE: f32 = 16.0;
/// So long the lines go that are full, so far up (lines), and so much later the next word begins.
pub const TURNS: f32 = 0.25;
const UP: f32 = 0.5;
const THEN: f32 = 0.16;
/// So long a word goes to its place when one before it got longer or shorter.
pub(super) const CLOSES_UP: f32 = 0.25;
/// Nobody reads a word faster than this (and no voice says one): what is there all at once stands as long as that takes.
const READS: f32 = 0.2;

/// Lines that went.
pub(super) struct Old {
    words: Vec<Word>,
    rows: Vec<Row>,
    rise: f32,
    at: Instant,
}

impl Words {
    /// Up to `lines` lines stand in the middle of the page from now on, then the next; with none all of them begin at the left.
    pub fn set_centred(&mut self, lines: usize) {
        if std::mem::replace(&mut self.centred, lines) != lines {
            let until = self.until;
            self.clear();
            self.until = until;
        }
    }

    /// So many lines stand there with all that is known, those that have not come yet too.
    pub fn lines(&self) -> usize {
        if self.rows.iter().any(|r| r.turn > 0) { self.centred } else { self.rows.len() }
    }
    /// Words into lines, from the first on that stands there now, and which lines are there in how many turns.
    pub(super) fn set_centred_rows(&mut self, f: &Typography) {
        let (gap, mut end) = (f.width(self.style, " "), 0.0);
        let mut rows: Vec<Row> = Vec::new();
        let (mut turn, mut line, mut ended) = (0, 0, false);
        for i in self.turned..self.words.len() {
            let w = &self.words[i];
            // (one that stands in the last line stays there, whatever the one before it is said to be by now)
            let opens = i > self.turned && w.opens.unwrap_or(ended && line + 1 == self.centred);
            ended = ends(&w.text);
            if let Some(row) = rows.last_mut().filter(|_| w.breaks == 0 && !w.part && !opens) {
                let longer = format!("{} {}", row.text, w.text);
                let wide = f.width(self.style, &longer);
                if wide <= self.width {
                    (row.text, row.to) = (longer, i + 1);
                    self.words[i].at = (end + gap, wide);
                    end = wide;
                    continue;
                }
            }
            if !rows.is_empty() {
                (turn, line) = if opens || line + 1 == self.centred { (turn + 1, 0) } else { (turn, line + 1) };
            }
            end = f.width(self.style, &w.text);
            let (x, placed) = self.rows.get(rows.len()).filter(|r| turn == 0 && r.turn == 0).map_or((Motion::at(0.0), false), |r| (r.x, r.placed));
            rows.push(Row { from: i, to: i + 1, text: w.text.clone(), y: Motion::at(line as f32), x, placed, turn });
            self.words[i].at = (0.0, end);
        }
        self.rows = rows;
    }

    /// The first `rows` lines go.
    pub(super) fn goes_up(&mut self, rows: usize) {
        let mut rows: Vec<Row> = self.rows.drain(..rows.min(self.rows.len())).collect();
        rows.retain(|r| self.words[r.from].began.is_some());
        self.opened = 0;
        let Some(from) = rows.first().map(|r| r.from) else { return };
        let to = rows.last().map_or(from, |r| r.to);
        rows.iter_mut().for_each(|r| (r.from, r.to) = (r.from - from, r.to - from));
        self.old.push(Old { words: self.words[from..to].to_vec(), rows, rise: self.rise.value, at: self.now });
        self.gone.clear();
        self.holds = Some(self.now + Duration::from_secs_f32(THEN));
    }
    /// Whether there was time to read what stands there.
    pub(super) fn was_read(&self) -> bool {
        let came = self.words[self.turned].began.map_or(0.0, |at| self.age(at));
        came >= READS * self.words[self.turned..].iter().filter(|w| w.began.is_some()).count() as f32
    }
    /// Those that stand there go, and the next ones have their place.
    pub(super) fn turns_over(&mut self) {
        self.goes_up(self.rows.iter().take_while(|r| r.turn == 0).count());
        self.turned = self.rows.first().map_or(self.words.len(), |r| r.from);
        self.rows.iter_mut().for_each(|r| r.turn -= 1);
    }
    /// What has come already stands in lines that are not there yet (it is all said at once, or what was understood got longer): they are. `softly`: their words come there anew.
    pub(super) fn catches_up(&mut self, softly: bool) {
        if self.centred == 0 {
            return;
        }
        while self.rows.iter().any(|r| r.turn > 0 && self.words[r.from].began.is_some()) {
            self.turns_over();
            if softly {
                let now = self.now;
                self.words[self.turned..].iter_mut().for_each(|w| w.began = w.began.map(|_| now));
            }
        }
        // (there may be fewer lines now, too)
        self.opened = self.rows();
    }
    /// The text is another one now, `len` words of it, and these of the old ones are still said; `was` was the first that stood there: which of them is it now?
    pub(super) fn turned_in(&self, was: usize, stay: &[(usize, usize)], len: usize) -> usize {
        match stay.iter().find(|s| s.0 >= was) {
            _ if was == 0 => 0,
            Some((i, j)) => j.saturating_sub(i - was),
            // (nothing of what stood there is said any more; or it is much less than before: then all of it)
            None if was < len => was,
            None => 0,
        }
    }

    /// Each line goes to where what is there of it stands in the middle, on a whole pixel, and all of them to where they stand about it. What nobody has seen stands there at once.
    pub(super) fn finds_its_middle(&mut self) {
        if self.centred == 0 {
            return;
        }
        let (now, width, may) = (self.now, self.width, self.may());
        for r in self.rows.iter_mut().filter(|r| r.turn == 0) {
            let Some(last) = (r.from..r.to.min(may)).last().filter(|_| self.words[r.from].began.is_some()) else { continue };
            let to = snap((width - self.words[last].at.1) / 2.0);
            if std::mem::replace(&mut r.placed, true) { r.x.aim_at(to, now) } else { r.x.set(to) }
        }
        let rise = self.opened as f32 / 2.0;
        if self.opened > 1 { self.rise.aim_at(rise, now) } else { self.rise.set(rise) }
    }
    /// The line that word `i` comes at the end of has not made room for it yet.
    pub(super) fn has_no_room(&self, i: usize) -> bool {
        let row = self.rows.iter().find(|r| self.centred > 0 && r.placed && r.from < i && i < r.to);
        row.is_some_and(|r| r.x.value + self.words[i].at.1 > self.width + BESIDE)
    }
    pub(super) fn stands(&mut self) {
        self.old.clear();
        self.finds_its_middle();
        for m in self.rows.iter_mut().map(|r| &mut r.x).chain([&mut self.rise]) {
            m.set(m.target);
        }
    }
    pub(super) fn glides(&mut self, now: Instant) {
        if self.centred == 0 {
            return;
        }
        // (one that goes comes to where it was going)
        self.rows.iter_mut().chain(self.old.iter_mut().flat_map(|o| &mut o.rows)).for_each(|r| r.x.advance_evenly(now, &GLIDES, PACE));
        self.rise.advance_evenly(now, &GLIDES, PACE / self.style.line);
        self.old.retain(|o| now.saturating_duration_since(o.at).as_secs_f32() < TURNS);
    }

    pub(super) fn draw_centred(&self, cv: &mut Canvas, f: &Typography, x: f32, middle: f32, ink: Color, seen: f32) {
        for o in &self.old {
            let k = self.age(o.at) / TURNS;
            // (it sets off softly, and is gone before it would come to rest)
            self.draw_lines(cv, f, (&o.words, &o.rows), [x, middle], o.rise + UP * k * k * (3.0 - 2.0 * k), ink, seen * (1.0 - soft(k)));
        }
        let here = self.rows.iter().take_while(|r| r.turn == 0).count();
        self.draw_lines(cv, f, (&self.words, &self.rows[..here]), [x, middle], self.rise.value, ink, seen);
        for g in self.gone.iter().filter(|g| g.row < here) {
            let (row, k) = (&self.rows[g.row], soft(self.age(g.at) / GOES));
            let at = [x + row.x.value + g.x, middle + (row.y.value - self.rise.value) * self.style.line];
            self.lay(cv, &self.mask(f, &g.text, 0..usize::MAX, 0.0), at, 0.0, ink, seen * g.seen * (1.0 - k));
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_lines(&self, cv: &mut Canvas, f: &Typography, (words, rows): (&[Word], &[Row]), [x, middle]: [f32; 2], rise: f32, ink: Color, seen: f32) {
        for row in rows {
            let at = [x + row.x.value, middle + (row.y.value - rise) * self.style.line];
            let mut units = 0;
            for w in &words[row.from..row.to] {
                let Some((there, blur)) = self.way_of(w) else { break };
                let n = w.text.chars().count() + 1;
                let mut drawn = w.drawn.borrow_mut();
                drawn.take_if(|d| d.0 != w.at.0);
                let (_, mask) = drawn.get_or_insert_with(|| (w.at.0, Rc::new(self.mask(f, &row.text, units..units + n, w.at.0))));
                // (written another way now, with a capital or a stop: the new one comes over the old one, and that goes then. What both have is there all the while)
                let at = [at[0] + w.stood.map_or(0.0, |s| s.0 * (1.0 - super::super::spring::ease((self.age(s.1) / CLOSES_UP).min(1.0)))), at[1]];
                match w.was.as_ref().map(|was| (&was.0, self.age(was.1) / GOES)).filter(|was| was.1 < 1.0) {
                    Some((was, k)) => {
                        self.lay(cv, was, at, blur, ink, seen * there * (2.0 - 2.0 * k).min(1.0));
                        self.lay(cv, mask, at, blur, ink, seen * there * (2.0 * k).min(1.0));
                    }
                    None => self.lay(cv, mask, at, blur, ink, seen * there),
                }
                units += n;
            }
        }
    }
    /// These letters of a line, as they stand where it begins at nothing.
    fn mask(&self, f: &Typography, line: &str, part: std::ops::Range<usize>, from: f32) -> Mask {
        let text: String = line.chars().skip(part.start).take(part.len()).collect();
        let room = Rect::new(px(from) - 4, -2, px(from + f.width(self.style, text.trim_end())) + 6, px(self.style.line) + 6);
        Mask::of(room, |own, dx, dy| f.label_part(own, self.style, line, part, dx as f32 / SCALE, dy as f32 / SCALE, 0xFFFF_FFFF))
    }
    fn lay(&self, cv: &mut Canvas, mask: &Mask, at: [f32; 2], blur: f32, ink: Color, seen: f32) {
        let by = at.map(|v| v * SCALE);
        if blur == 0.0 {
            return mask.lay(cv, by, seen, ink);
        }
        focus::soft(cv, mask.reach(by), blur, seen, ink, |own, dx, dy| mask.lay(own, [by[0] + dx as f32, by[1] + dy as f32], 1.0, 0xFFFF_FFFF));
    }
}

/// A sentence ends with it. (Not with a number in a list, and not with a word that is written short: z.B., Dr.)
fn ends(word: &str) -> bool {
    let word = word.trim_end_matches(['"', '\'', '\u{201D}', '\u{201C}', '\u{2019}', '\u{00BB}', '\u{00AB}', ')', ']']);
    let Some(before) = word.strip_suffix('.') else { return word.ends_with(['!', '?', '\u{2026}']) };
    let short = before.contains('.') || before.chars().next().is_some_and(char::is_uppercase) && before.chars().count() < 4;
    before.ends_with('.') || !short && before.chars().any(char::is_alphabetic)
}

#[cfg(test)]
mod tests;
