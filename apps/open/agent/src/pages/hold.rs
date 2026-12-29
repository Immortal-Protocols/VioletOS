//! What is written on her pages can be taken hold of (`violet::select`): her answers, your own words, and the field. A page that is drawn
//! whole notes where its texts stand (`stands`, `field`), as it notes its keys; a finger that takes hold of one is that text's from then
//! on, and what came of it is done here.
use super::*;
use std::rc::Rc;
use violet::select::{Did as Came, Ground, Line, Take, Text};

/// The field's name, and that of the first thing in the talk.
const WRITTEN: u64 = 1;
/// What is looked for over the chats and the apps (28 December: until then its caret stood behind it, whatever one did).
const SOUGHT: u64 = 2;
/// So much of it (bytes).
pub const SOUGHT_MOST: usize = 80;
const SAID: u64 = 16;

/// Words that were set, as one text again: its lines in it, and where they stand in their block.
pub struct Plain {
    text: Rc<str>,
    lines: Vec<Line>,
}

/// One of them as it was drawn last.
struct Stands {
    id: u64,
    text: Rc<str>,
    lines: Vec<Line>,
    style: fp::Style,
    seen: [f32; 4],
    /// Of the field: where the next letter goes, and whether the keyboard is up.
    caret: Option<(usize, bool)>,
}
impl Stands {
    fn text(&self) -> Text<'_> {
        match self.caret {
            Some((_, up)) if self.id == SOUGHT => Text::write(self.id, &self.text, &self.lines, self.style, self.seen, SOUGHT_MOST).one_line().awake_if(up).hinted(true).without_ring(),
            Some((at, up)) => Text::write(self.id, &self.text, &self.lines, self.style, self.seen, crate::chat::MOST_WRITTEN).with_caret(at).awake_if(up).without_ring(),
            None => Text::read(self.id, &self.text, &self.lines, self.style, self.seen),
        }
    }
}

#[derive(Default)]
pub struct Hold {
    take: Take,
    /// Those of the page that is seen, and those of the one that is being drawn.
    texts: Vec<Stands>,
    drawn: Vec<Stands>,
    fonts: std::cell::OnceCell<Typography>,
    /// The finger became a text's while a frame was made.
    took: bool,
    /// The field is another one than it was drawn: nothing is asked of it until it is drawn again.
    waits: bool,
    /// What is taken lies on the words of this picture already (`under_edges`).
    laid: bool,
    /// The latest moment that was made a picture of, and that of the last pass of the loop.
    last: Option<Instant>,
    at: Option<Instant>,
}

impl Hold {
    /// A page begins to be drawn, as it stands at `now`.
    pub fn begin(&mut self, now: Instant) {
        self.drawn.clear();
        self.step(now);
    }
    /// The moment of a touch: never before the picture it answers to, which may be made for a moment to come.
    fn now(&self, now: Instant) -> Instant {
        self.last.map_or(now, |last| last.max(now))
    }
    /// Something of it is on its way: the page is drawn whole.
    pub fn moves(&self) -> bool {
        self.take.moving()
    }
    /// The number of the thing of the talk whose lines stand there.
    pub fn said_at(&self, x: f32, y: f32) -> Option<usize> {
        let has = |t: &&Stands| t.lines.first().zip(t.lines.last()).is_some_and(|(a, b)| x >= 0. && y >= a.y - 4. && y < b.y + t.style.line + 4.);
        self.texts.iter().filter(|t| t.id >= SAID && t.seen[1] <= y && y < t.seen[3]).find(has).map(|t| (t.id - SAID) as usize)
    }
    /// The field draws no caret of its own: something of it is taken, or a finger leads the caret.
    pub fn has_caret(&self) -> bool {
        self.take.draws_caret(WRITTEN)
    }
    fn with<R>(&mut self, act: impl FnOnce(&mut Take, &Typography, &[Text]) -> R) -> R {
        let texts: Vec<Text> = self.texts.iter().map(Stands::text).collect();
        act(&mut self.take, self.fonts.get_or_init(Typography::load), &texts)
    }
    fn step(&mut self, now: Instant) -> bool {
        if self.waits {
            return false;
        }
        self.last = Some(now);
        let step = self.with(|take, f, texts| take.step(f, texts, now));
        self.took |= step.took;
        step.moves
    }
}

/// Words of an answer or your own as one text. `said`: a paragraph or a line of a list each, with what stands before it and the rows it was
/// set in. A row that ends in a word (an address no line has room for) goes on in the next one without a space.
pub fn plain<'a>(said: impl Iterator<Item = (String, &'a str, Vec<(f32, f32, &'a str)>)>) -> Plain {
    let (mut text, mut lines) = (String::new(), Vec::new());
    for (before, words, rows) in said {
        text.push_str(&before);
        // (how many letters of the words the rows so far have taken)
        let mut left = words.chars().filter(|c| !c.is_whitespace()).count();
        let mut rest = words.trim_start();
        for (n, (x, y, row)) in rows.iter().enumerate() {
            let from = text.len();
            text.push_str(row);
            let mut own = row.chars().filter(|c| !c.is_whitespace()).count();
            left = left.saturating_sub(own);
            while own > 0 {
                let Some(c) = rest.chars().next() else { break };
                own -= usize::from(!c.is_whitespace());
                rest = &rest[c.len_utf8()..];
            }
            if n + 1 < rows.len() && left > 0 && rest.starts_with(char::is_whitespace) && !text.ends_with(' ') {
                text.push(' ');
            }
            rest = rest.trim_start();
            lines.push(Line { from, to: text.len(), x: *x, y: *y });
        }
    }
    Plain { text: text.into(), lines }
}

fn shown(p: &Pen) -> [f32; 4] {
    let c = p.cv.clip();
    [c.x0, c.y0, c.x1, c.y1].map(|v| v as f32 / fp::SCALE)
}
/// Of the talk a finger finds what stands between the head and the field: it runs on under both, but only to be seen.
fn between(p: &Pen) -> [f32; 4] {
    let [l, top, r, foot] = shown(p);
    [l, top.max(HEAD_END), r, foot.min(p.view.field_top.get())]
}
/// The thing `n` of the talk stands here: its block begins at (x, y).
pub fn stands(p: &Pen, n: usize, words: &Plain, x: f32, y: f32) {
    if p.whole && p.seen > 0.9 && !words.lines.is_empty() {
        let lines = words.lines.iter().map(|l| Line { x: x + l.x, y: y + l.y + p.down, ..*l }).collect();
        p.view.hold.borrow_mut().drawn.push(Stands { id: SAID + n as u64, text: words.text.clone(), lines, style: said(), seen: between(p), caret: None });
    }
}
/// And here what one writes: where each of its lines begins in the text, and stands.
pub fn field(p: &Pen, a: &Agent, lines: Vec<Line>) {
    let edit = &a.composer;
    if p.whole && p.seen > 0.9 && edit.dictation.is_none() {
        p.view.hold.borrow_mut().drawn.push(Stands { id: WRITTEN, text: edit.whole().into(), lines, style: written(), seen: shown(p), caret: Some((edit.draft.len(), edit.typing)) });
    }
}

/// What is looked for stands here, in one line that begins at (x, y); a finger finds it as far as `right`, where the cross has its room.
pub fn sought(p: &Pen, x: f32, y: f32, right: f32) {
    let v = p.view;
    if p.whole && p.seen > 0.9 {
        let line = Line { from: 0, to: v.search.len(), x, y: y + p.down };
        v.hold.borrow_mut().drawn.push(Stands { id: SOUGHT, text: v.search.as_str().into(), lines: vec![line], style: super::pen::small(), seen: [x - 4., y + p.down - 14., right, y + p.down + 34.], caret: Some((0, v.seeking)) });
    }
}

/// Over the page that has just been drawn: what is taken, and its words.
pub fn over(p: &mut Pen) {
    let v = p.view;
    let mut h = v.hold.borrow_mut();
    let h = &mut *h;
    h.texts = std::mem::take(&mut h.drawn);
    // (the words stand over what one writes, whatever is taken)
    let foot = if h.take.at(WRITTEN).or(h.take.at(SOUGHT)).is_some() { v.field_top.get() + 200. } else { v.field_top.get() - 6. };
    h.take.room = (HEAD_END + 12., foot);
    if std::mem::take(&mut h.waits) {
        h.step(p.now);
    }
    lay(p.cv, h, v.clear.get());
    for r in h.with(|take, _, texts| take.lives(texts)) {
        let s = fp::SCALE;
        p.lives(r.x0 as f32 / s, r.y0 as f32 / s, r.width() as f32 / s, r.height() as f32 / s, 33);
    }
}
/// The same in a part of the page that was drawn again.
pub fn again(p: &mut Pen) {
    lay(p.cv, &mut p.view.hold.borrow_mut(), p.view.clear.get());
}
/// What is taken of the talk goes out of sight with its words: it is laid on them before the soft edges are, over all of the page. What lies over the page comes in the end, where nothing is soft.
pub fn under_edges(p: &mut Pen) {
    let mut h = p.view.hold.borrow_mut();
    if !h.take.on_words() || h.take.at(WRITTEN).or(h.take.at(SOUGHT)).is_some() {
        return;
    }
    // (a page that is drawn whole has its texts where they stand now, not where they stood)
    let h = &mut *h;
    if p.whole {
        std::mem::swap(&mut h.texts, &mut h.drawn);
    }
    let clear = p.view.clear.get();
    at_rest(p.cv, |cv| h.with(|take, f, texts| take.on_page(cv, f, &seen(texts, (0., 800.)), Ground::Dark, clear)));
    if p.whole {
        std::mem::swap(&mut h.texts, &mut h.drawn);
    }
    h.laid = true;
}
fn lay(cv: &mut Canvas, h: &mut Hold, clear: (f32, f32)) {
    let laid = std::mem::take(&mut h.laid);
    at_rest(cv, |cv| h.with(|take, f, texts| {
        let texts = seen(texts, clear);
        if laid { take.over_page(cv, f, &texts, Ground::Dark) } else { take.draw(cv, f, &texts, Ground::Dark) }
    }));
}
/// The texts of the talk as far as they are seen between these heights.
fn seen<'t>(texts: &[Text<'t>], (top, foot): (f32, f32)) -> Vec<Text<'t>> {
    texts.iter().map(|t| if t.id < SAID { *t } else { Text { seen: [0., top, 360., foot], ..*t } }).collect()
}
/// (where a text stands is said for the glass, however far what is drawn there is moved)
fn at_rest(cv: &mut Canvas, draw: impl FnOnce(&mut Canvas)) {
    let was = cv.shift_y();
    cv.set_shift_y(0);
    draw(cv);
    cv.set_shift_y(was);
}

impl Agent {
    /// A finger came down where nothing stands over the page. True: it is a text's, and nobody else has it.
    pub(super) fn hold_down(&mut self, at: (f32, f32), now: Instant) -> bool {
        let v = &mut self.composer.view;
        if v.over() || v.hold.get_mut().waits || v.under(at.0, at.1).is_some_and(|t| t.hit == Hit::Keys) {
            return false;
        }
        let h = v.hold.get_mut();
        let own = { let now = h.now(now); h.with(|take, f, texts| take.down(f, texts, at.0, at.1, now)) };
        if own {
            self.page_drops(now);
        }
        own
    }
    pub(super) fn hold_move(&mut self, at: (f32, f32), now: Instant) -> bool {
        let h = self.composer.view.hold.get_mut();
        let own = { let now = h.now(now); h.with(|take, f, texts| take.moved(f, texts, at.0, at.1, now)) };
        if own {
            self.page_drops(now);
            self.follow();
        }
        own
    }
    /// The field has the line in sight in which something moves.
    fn follow(&mut self) {
        let h = self.composer.view.hold.get_mut();
        if let Some(at) = h.take.at(WRITTEN).filter(|_| h.take.has_finger()) {
            self.composer.place(at);
        }
        self.dirty = true;
    }
    /// It lifted. True: that was all of it.
    pub(super) fn hold_up(&mut self, now: Instant) -> bool {
        let h = self.composer.view.hold.get_mut();
        let came = { let now = h.now(now); h.with(|take, f, texts| take.up(f, texts, now)) };
        self.dirty = true;
        match came {
            Came::Not => return false,
            // (beside what was taken: a key that is there does what it does, and the keyboard stays)
            Came::Gone => return self.composer.view.finger.as_ref().is_none_or(|f| f.on.is_none()),
            // (a tap on the caret brings its words; it is a tap on the field all the same)
            Came::Yes => {
                if self.composer.view.finger.as_ref().and_then(|f| f.on.as_ref()).is_some_and(|t| t.hit == Hit::Field) {
                    self.chosen(Hit::Field);
                } else if self.composer.view.finger.as_ref().and_then(|f| f.on.as_ref()).is_some_and(|t| t.hit == Hit::Search) {
                    self.chosen(Hit::Search);
                }
            }
            Came::Caret(_) if self.composer.view.hold.get_mut().take.at(SOUGHT).is_some() => {
                self.page_drops(now);
                self.chosen(Hit::Search);
            }
            Came::Put { .. } if self.composer.view.hold.get_mut().take.at(SOUGHT).is_some() => {
                came.put(&mut self.composer.view.search);
                self.composer.view.hold.get_mut().waits = true;
                self.searches();
            }
            Came::Caret(at) => {
                self.page_drops(now);
                self.composer.place(at);
                self.chosen(Hit::Field);
            }
            Came::Put { .. } => {
                let mut whole = self.composer.whole();
                came.put(&mut whole);
                let at = self.composer.view.hold.get_mut().take.caret_in(WRITTEN, &whole);
                (self.composer.draft, self.composer.rest) = (whole, String::new());
                self.composer.place(at);
                self.type_here();
                self.composer.view.hold.get_mut().waits = true;
            }
            // (a light has run through it: one thing answers, and the top edge says nothing)
            Came::Copied => {}
            Came::Lost => self.composer.message = "Could not copy it.".into(),
            // (she is asked about it: it stands in the field, and one goes on writing behind it)
            Came::Violet(said) => {
                let said = format!("“{}” ", said.split_whitespace().collect::<Vec<_>>().join(" "));
                self.composer.gather();
                self.composer.draft.push_str(&said);
                self.type_here();
            }
        }
        self.page_drops(now);
        true
    }
    /// A key for what is looked for, the same way.
    pub(super) fn sought_key(&mut self, key: Key) {
        let v = &mut self.composer.view;
        let h = v.hold.get_mut();
        h.waits = true;
        h.take.press(SOUGHT, &mut v.search_keys, key, &mut v.search, SOUGHT_MOST);
        self.searches();
    }
    /// It is another one: what is found is, too, and its list begins at its top.
    fn searches(&mut self) {
        let v = &mut self.composer.view;
        v.taken.get_mut().forgets();
        v.list.borrow_mut().set(0.);
        self.dirty = true;
    }
    /// What stands before its caret: by that the keyboard weighs a touch.
    pub(super) fn sought_before(&self) -> String {
        let v = &self.composer.view;
        v.hold.borrow().take.before(SOUGHT, &v.search).to_string()
    }
    /// A key for the field: at the caret, in the place of what is taken.
    pub(crate) fn hold_key(&mut self, key: Key) {
        let c = &mut self.composer;
        let h = c.view.hold.get_mut();
        h.waits = true;
        h.take.press_parts(WRITTEN, &mut c.keys, key, &mut c.draft, &mut c.rest, crate::chat::MOST_WRITTEN);
    }
    /// Once a pass of the loop.
    pub(super) fn hold_step(&mut self, now: Instant) {
        let v = &mut self.composer.view;
        let away = v.over() || v.pulled() || v.on_its_way() || self.composer.dictation.is_some();
        let h = v.hold.get_mut();
        let now = h.now(now);
        if away && h.take.any() {
            h.take.let_go();
        }
        let dt = h.at.replace(now).map_or(0., |at| now.saturating_duration_since(at).as_secs_f32().min(0.05));
        // the held space bar leads the caret
        let (by, typing) = (self.composer.keys.lead(), self.composer.typing);
        if typing && !h.take.any() {
            // (what the words over the keys are about)
            self.composer.keys.sees(&self.composer.draft, self.composer.rest.chars().next());
        }
        if !h.waits && typing {
            let led = h.with(|take, f, texts| take.lead(f, texts, WRITTEN, by, now));
            if let Some(at) = led {
                self.composer.place(at);
                self.dirty = true;
            }
        }
        let v = &mut self.composer.view;
        if v.seeking {
            let by = v.search_keys.lead();
            let h = v.hold.get_mut();
            if !h.waits && h.with(|take, f, texts| take.lead(f, texts, SOUGHT, by, now)).is_some() {
                self.dirty = true;
            }
        }
        // at the edge of what is seen the talk runs on under the finger
        let h = self.composer.view.hold.get_mut();
        let runs = h.take.runs();
        if runs != 0. && h.take.at(WRITTEN).or(h.take.at(SOUGHT)).is_none() {
            let mut log = self.composer.log.borrow_mut();
            if log.scroll.run(runs * dt) {
                log.at_end = false;
                h.with(|take, f, texts| take.again(f, texts, now));
                self.dirty = true;
            }
        }
        let moves = h.step(now);
        self.dirty |= moves;
        if std::mem::take(&mut self.composer.view.hold.get_mut().took) {
            self.page_drops(now);
            self.follow();
        }
    }
    /// The finger was taken away.
    pub(super) fn hold_let_go(&mut self) {
        self.composer.view.hold.get_mut().take.cancel();
    }
}

#[cfg(test)]
mod tests;
