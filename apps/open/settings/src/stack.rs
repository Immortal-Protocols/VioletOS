//! What Wi-Fi, Bluetooth, the software update and Lock have in common in Studio: a first page and those that may lie over it, a
//! question over them, and what is said when something went wrong. What stands on the pages is theirs (`Sheet`), and so is what comes
//! of a touch (`Did`).
use crate::{
    faceplate::{said, Dialog, Notice},
    leaf::{still, Did, Leaf},
    sheet::Sheet,
};
use std::time::{Duration, Instant};
use violet::{
    faceplate::{self as fp, parts::Tone, Typography},
    Canvas, Rect,
};

pub struct Stack {
    pub f: Typography,
    /// The open pages, the first one at the bottom.
    leaves: Vec<Leaf>,
    slide: Option<bool>,
    asks: Option<Dialog>,
    /// When the page in view came up: what goes on by itself goes on from then.
    born: Instant,
    notice: Option<Notice>,
}

impl Stack {
    pub fn new() -> Self {
        Stack { f: Typography::load(), leaves: vec![Leaf::new(true)], slide: None, asks: None, born: Instant::now(), notice: None }
    }
    fn leaf(&self) -> &Leaf {
        self.leaves.last().expect("the first page is always there")
    }
    fn leaf_mut(&mut self) -> &mut Leaf {
        self.leaves.last_mut().expect("the first page is always there")
    }

    // ------------------------------------------------------------ one page over the other

    /// So many pages lie over the first one from now on: the new one slides in, one that is left slides away.
    pub fn go(&mut self, over: usize) {
        let was = self.leaves.len() - 1;
        if over != was {
            if over > was {
                self.leaf_mut().leads();
            }
            self.leaves.resize_with(over + 1, || Leaf::new(true));
            self.slide = Some(over > was);
            if over > was {
                self.born = Instant::now();
            }
        }
    }
    pub fn take_slide(&mut self) -> Option<bool> {
        self.slide.take()
    }
    /// A page lies over the first one, and it can be drawn away.
    pub fn over(&self) -> bool {
        self.leaves.len() > 1 && self.asks.is_none()
    }
    /// It was drawn away: so many are left, and nothing slides any more.
    pub fn left(&mut self, over: usize) {
        self.go(over);
        self.slide = None;
    }
    pub fn asks(&self) -> bool {
        self.asks.is_some()
    }
    pub fn ask(&mut self, name: impl Into<String>, line: &str, yes: &'static str) {
        self.asks = Some(Dialog::new(name, line, yes, Tone::Fault));
    }
    /// One of a few things is to be chosen, in the same box: `over` says of what.
    pub fn offer(&mut self, over: &str, rows: Vec<fp::ask::Row>) {
        self.asks = Some(Dialog::list(over, rows));
    }
    /// How that is by now.
    pub fn offers(&mut self, rows: Vec<fp::ask::Row>) {
        if let Some(asks) = &self.asks {
            asks.says(rows);
        }
    }
    /// What was looked for stands in the middle of the page in view and is lit.
    pub fn light<A>(&mut self, sheet: &Sheet<A>, name: &str) {
        self.leaf_mut().light(sheet, name);
    }
    /// Said at the phone's top edge, or, where there is none, over the page.
    pub fn say(&mut self, name: &str, line: &str) {
        self.notice = said(name, line, self.notice.take());
    }

    // ------------------------------------------------------------ a finger

    pub fn cancel(&mut self) {
        self.leaves.iter_mut().for_each(Leaf::cancel);
    }
    /// The finger that is down may still swipe the page back (leaf.rs `free`).
    pub fn free(&self) -> bool {
        self.asks.is_none() && self.leaf().free()
    }
    /// A touch at (x, y) device pixels.
    pub fn touch<A: Clone>(&mut self, sheet: &Sheet<A>, kind: u16, x: i32, y: i32, t_us: u64) -> Option<Did<A>> {
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        if self.asks.is_some() {
            return self.answer(kind, x, y, t_us);
        }
        self.leaf_mut().touch(sheet, kind, x, y, fp::scroll::stamp(t_us, Instant::now()))
    }

    /// The same while a box stands over the page, points: it takes every finger.
    pub fn answer<A>(&mut self, kind: u16, x: f32, y: f32, t_us: u64) -> Option<Did<A>> {
        let asks = self.asks.as_mut()?;
        asks.stamp = t_us;
        let yes = asks.touch(&self.f, kind, x, y)?;
        asks.close();
        match asks.chose.take() {
            Some(n) => Some(Did::Chose(n)),
            None => yes.then_some(Did::Yes),
        }
    }

    // ------------------------------------------------------------ time

    /// One turn of the loop: whether it is to be drawn again.
    pub fn tick<A: Clone>(&mut self, sheet: &Sheet<A>) -> bool {
        self.tick_over() | self.leaf_mut().tick(sheet)
    }
    /// The same of what stands over the pages.
    pub fn tick_over(&mut self) -> bool {
        let mut drawn = self.notice.as_mut().is_some_and(|n| n.step(violet::frame::time()));
        if self.notice.as_ref().is_some_and(Notice::gone) {
            self.notice = None;
            drawn = true;
        }
        if self.asks.as_ref().is_some_and(Dialog::gone) {
            self.asks = None;
            drawn = true;
        }
        drawn
    }
    pub fn moving(&self) -> bool {
        self.leaf().moving() || self.moving_over()
    }
    pub fn moving_over(&self) -> bool {
        self.asks.as_ref().is_some_and(Dialog::moving) || self.notice.as_ref().is_some_and(Notice::moving)
    }
    pub fn wait(&self) -> Option<Duration> {
        self.notice.as_ref().and_then(|n| n.due(Instant::now())).into_iter().chain(self.leaf().holds()).min()
    }
    pub fn at(&self) -> f64 {
        if still() { 0.0 } else { self.born.elapsed().as_secs_f64() + 0.001 }
    }
    /// Where something moves by itself while nothing else does.
    pub fn lively<A>(&self, sheet: &Sheet<A>) -> Vec<Rect> {
        if still() || self.moving() || self.asks.is_some() { Vec::new() } else { sheet.lively(self.leaf().off(), false) }
    }

    // ------------------------------------------------------------ how it looks

    pub fn draw<A>(&self, cv: &mut Canvas, sheet: &Sheet<A>) {
        self.leaf().draw(cv, &self.f, sheet, self.at());
    }
    /// The page under the one that is drawn away, which `sheet` is.
    pub fn draw_under<A>(&self, cv: &mut Canvas, sheet: &Sheet<A>) {
        if let Some(leaf) = self.leaves.iter().nth_back(1) {
            leaf.draw(cv, &self.f, sheet, self.at());
        }
    }
    /// The question and what is said, over everything else.
    pub fn draw_over(&self, cv: &mut Canvas) {
        if let Some(asks) = &self.asks {
            asks.draw(cv, &self.f);
        }
        if let Some(n) = &self.notice {
            n.draw(cv, &self.f);
        }
    }

    #[cfg(test)]
    pub fn off(&self) -> f32 {
        self.leaf().off()
    }
}
