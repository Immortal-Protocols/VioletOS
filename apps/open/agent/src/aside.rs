//! A picture of all of the page takes some milliseconds, and it begins with an empty page. The runtime shows an application straight out of the memory it draws in, and reads that again for each picture of its own: of
//! the phone's top edge, whose black runs over her page as she is called from there, and of her window, as she comes out of a key. A page that was read then was half drawn, and her ring
//! blinked. So for as long as something of that can go on, whole pictures are drawn on a canvas of their own and put into that memory at once, each over the one before, which differs from it by little.
//! (A small part is safe by itself: runtime/open/stage.rs `Parts`.)
use std::time::{Duration, Instant};
use violet::Canvas;

/// Her window is there after 0.4 s, the black has run down and let her page through after 1.1 (apps/open/topedge/src/edge.rs `HER_PAGE_IN`, `REVEALS`).
const LASTS: Duration = Duration::from_millis(1_400);

#[derive(Default)]
pub struct Aside {
    canvas: Option<Canvas>,
    /// It has the picture that is shown now.
    last: bool,
}

impl Aside {
    /// The canvas is there before it is needed: to get it takes as long as a picture.
    pub fn ready(&mut self, like: &Canvas) {
        self.canvas.get_or_insert_with(|| Canvas::new(like.w, like.h));
    }
    /// Where the next whole picture is drawn, `since` she came in front: aside, or in the screen's own memory `own`. Either has the picture before it, which a page that follows another one begins with.
    pub fn on<'a>(&'a mut self, own: &'a mut Canvas, since: Option<Instant>, now: Instant) -> &'a mut Canvas {
        if since.is_none_or(|at| now.saturating_duration_since(at) > LASTS) {
            self.last = false;
            return own;
        }
        self.ready(own);
        let aside = self.canvas.as_mut().unwrap();
        if !std::mem::replace(&mut self.last, true) {
            aside.copy_rows(own, 0, own.h as i32);
        }
        aside
    }
    /// Something was drawn in the screen's own memory alone.
    pub fn drawn_there(&mut self) {
        self.last = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The memory the runtime reads has one whole picture after the other, never an empty page, and whoever draws finds the picture before.
    #[test]
    fn nobody_sees_a_page_that_is_half_drawn_as_she_comes() {
        let (mut own, mut aside, t) = (Canvas::new(8, 8), Aside::default(), Instant::now());
        let at = |ms: u64| t + Duration::from_millis(ms);
        own.fill(own.bounds(), 0xff11_1111);
        for (ms, tone) in [(0, 0xff22_2222u32), (16, 0xff33_3333)] {
            let before = own.px[0];
            let on = aside.on(&mut own, Some(t), at(ms));
            assert_eq!(on.px[0], before, "the picture before");
            // (it begins with an empty page: the screen's memory does not)
            on.fill(on.bounds(), 0xff00_0000);
            on.fill(on.bounds(), tone);
            let drawn = on.px.to_vec();
            assert_eq!(own.px[0], before);
            own.px.copy_from_slice(&drawn);
        }
        // a part is drawn where it is shown; the next whole one begins with it
        own.px[9] = 0xff44_4444;
        aside.drawn_there();
        assert_eq!(aside.on(&mut own, Some(t), at(48)).px[9], 0xff44_4444);
        // later, and for whom she did not come in front, it is drawn there itself
        let its = own.px.as_ptr();
        assert_eq!(aside.on(&mut own, Some(t), at(1_500)).px.as_ptr(), its);
        assert_eq!(aside.on(&mut own, None, at(16)).px.as_ptr(), its);
    }
}
