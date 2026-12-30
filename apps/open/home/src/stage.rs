//! The canvases Home draws something apart in, kept for the next: a tile that is pressed or lands, the whole glass while an application opens or closes over it. (A new one is fresh memory, written page by page as it is first
//! drawn into: on the phone up to a few milliseconds for the glass.)
use crate::bento::Home;
use crate::ui::State;
use violet::Canvas;

#[derive(Default)]
pub struct Stage {
    tiles: Vec<Canvas>,
    screens: Vec<Canvas>,
}
/// So many of each are kept.
const TILES: usize = 4;
const SCREENS: usize = 2;

impl Stage {
    /// A canvas of the screen's size: one kept, or a new one (what it holds is not cleared).
    pub fn screen(&mut self) -> Canvas {
        let mut c = self.screens.pop().unwrap_or_else(|| Canvas::new(violet::W, violet::H));
        c.reset_clip();
        c
    }
    /// A canvas of the screen's size no longer needed.
    pub fn keep_screen(&mut self, c: Canvas) {
        if (c.w, c.h) == (violet::W, violet::H) && self.screens.len() < SCREENS {
            self.screens.push(c);
        }
    }
    /// A canvas of `w` × `h` for a tile: one kept, or a new one (what it holds is not cleared).
    pub fn canvas(&mut self, w: usize, h: usize) -> Canvas {
        match self.tiles.iter().rposition(|c| (c.w, c.h) == (w, h)) {
            Some(k) => self.tiles.swap_remove(k),
            None => Canvas::new(w, h),
        }
    }
    /// A tile's canvas no longer needed.
    pub fn keep(&mut self, mut c: Canvas) {
        if self.tiles.len() >= TILES {
            self.tiles.remove(0);
        }
        c.reset_clip();
        self.tiles.push(c);
    }
    /// Make the next canvas Home will want, for a tile of the size `tile`: one a call; true once all are there.
    pub fn prepare(&mut self, tile: (usize, usize)) -> bool {
        if self.screens.is_empty() {
            self.screens.push(Canvas::new(violet::W, violet::H));
            return false;
        }
        if !self.tiles.iter().any(|c| (c.w, c.h) == tile) {
            self.keep(Canvas::new(tile.0, tile.1));
            return false;
        }
        true
    }
}

/// A tile drawn on its own into `sprite` (a canvas of its size, whatever it held).
pub fn draw_alone_in(home: &Home, s: &State, i: usize, mut sprite: Canvas) -> Option<Canvas> {
    let cell = home.cell(i)?;
    sprite.reset_clip();
    let all = sprite.bounds();
    sprite.fill(all, violet::faceplate::g().chassis);
    home.draw_tile_with(&mut sprite, s, i, all, cell, all, false);
    Some(sprite)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// They are made ahead one a call, and taken again instead of new ones.
    #[test]
    fn canvases_are_made_ahead_and_used_again() {
        let mut s = Stage::default();
        assert_eq!([s.prepare((332, 332)), s.prepare((332, 332)), s.prepare((332, 332))], [false, false, true]);
        let (screen, tile) = (s.screens[0].px.as_ptr(), s.tiles[0].px.as_ptr());
        let (a, b) = (s.screen(), s.canvas(332, 332));
        assert_eq!((a.px.as_ptr(), b.px.as_ptr()), (screen, tile));
        (s.keep_screen(a), s.keep(b));
        for _ in 0..9 {
            s.keep(Canvas::new(20, 20));
        }
        assert_eq!(s.tiles.len(), TILES);
        s.keep_screen(Canvas::new(20, 20));
        assert_eq!(s.screens.len(), 1);
    }
}
