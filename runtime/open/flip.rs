//! The Open Runtime's two screen surfaces (sys.rs FRAMEBUFFER and
//! FRAMEBUFFER1): which one it draws into, and what it must carry over into
//! it first. No hardware here: scanout.rs keeps one `Flip` and calls Display;
//! the host tests run it alone and against the shipped Display.
//!
//! Display (system/compositor/display.rs) shows one surface, the front, by
//! copying its rows into scanout or, on the handset, as a hardware layer the
//! display engine reads itself. The runtime draws its next frame into the
//! other, the back surface, and hands it over with SCREEN_SHOW. Display's
//! every answer says which surface to draw into next and whether it may be
//! written yet: with the layer on, a surface handed over waits for the end of
//! the panel's frame, and until then the old front is still read (not
//! `ready`; SCREEN_BACK asks again). So the panel never reads a surface while
//! the runtime writes it.
//!
//! Each surface must hold the whole latest frame when it is shown, though
//! the runtime redraws only what changed. What each surface lacks is kept
//! (`stale`: what was drawn into the other since); before the first write of
//! a frame it is copied over from the other surface, all but the part the
//! frame is about to cover (`begin`'s `about`): a full-screen frame carries
//! nothing over.

/// A rectangle of the surface: columns x0..x1 of rows y0..y1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Area {
    pub const EMPTY: Area = Area { x0: 0, y0: 0, x1: 0, y1: 0 };
    pub const fn new(x0: u32, y0: u32, x1: u32, y1: u32) -> Area {
        Area { x0, y0, x1, y1 }
    }
    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
    /// The smallest area holding both.
    pub fn union(self, o: Area) -> Area {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        Area::new(self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1))
    }
    /// The parts of `self` outside `cut`: up to four areas (above, below,
    /// left of and right of it), empty ones included.
    pub fn outside(self, cut: Area) -> [Area; 4] {
        let (y0, y1) = (cut.y0.clamp(self.y0, self.y1), cut.y1.clamp(self.y0, self.y1));
        let (x0, x1) = (cut.x0.clamp(self.x0, self.x1), cut.x1.clamp(self.x0, self.x1));
        if cut.is_empty() || y0 >= y1 || x0 >= x1 {
            return [self, Area::EMPTY, Area::EMPTY, Area::EMPTY];
        }
        [
            Area::new(self.x0, self.y0, self.x1, y0),
            Area::new(self.x0, y1, self.x1, self.y1),
            Area::new(self.x0, y0, x0, y1),
            Area::new(x1, y0, self.x1, y1),
        ]
    }
}

pub struct Flip {
    /// The surface drawn into now, or next.
    pub back: usize,
    /// Display reads `back` in no way now: it may be written.
    pub ready: bool,
    /// The front surface is the hardware layer: a SHOW need not wait for
    /// the beam (Display changes surfaces between the panel's frames).
    pub layer: bool,
    /// A frame is open in `back` (what it lacked carried over), everything
    /// written into it since (carried rows included, for Display to clean
    /// and copy), and what of that was drawn rather than carried (what the
    /// other surface then lacks).
    open: bool,
    written: Area,
    drawn: Area,
    /// What each surface lacks of the latest frame.
    stale: [Area; 2],
    /// The surface with the latest frame handed over (screenshots read it).
    pub latest: Option<usize>,
}

impl Flip {
    pub const fn new() -> Flip {
        Flip {
            back: 0,
            ready: true,
            layer: false,
            open: false,
            written: Area::EMPTY,
            drawn: Area::EMPTY,
            stale: [Area::EMPTY; 2],
            latest: None,
        }
    }

    /// Before writing `about` (and perhaps more) into the back surface:
    /// Some(surface) once its frame is open; None while Display still reads
    /// it. The first write of a frame first copies, with `carry(from, to,
    /// area)`, what the surface lacks of the latest frame outside `about`,
    /// which the caller is about to write whole.
    pub fn begin(&mut self, about: Area, mut carry: impl FnMut(usize, usize, Area)) -> Option<usize> {
        if !self.ready {
            return None;
        }
        if !self.open {
            self.open = true;
            let stale = core::mem::replace(&mut self.stale[self.back], Area::EMPTY);
            for a in stale.outside(about) {
                if !a.is_empty() {
                    carry(1 - self.back, self.back, a);
                    self.written = self.written.union(a);
                }
            }
        }
        Some(self.back)
    }

    /// `a` of the back surface was written (after `begin`).
    pub fn wrote(&mut self, a: Area) {
        if self.open {
            self.written = self.written.union(a);
            self.drawn = self.drawn.union(a);
        }
    }

    /// What was written into the open frame so far (empty when none is open).
    pub fn written(&self) -> Area {
        if self.open { self.written } else { Area::EMPTY }
    }

    /// The frame to hand over (SCREEN_SHOW): its surface and every area of
    /// it written this frame, carried rows included. None: no frame is open.
    /// The other surface now lacks only what was drawn: the carried rows it
    /// already holds.
    pub fn commit(&mut self) -> Option<(usize, Area)> {
        if !self.open {
            return None;
        }
        self.open = false;
        let w = core::mem::replace(&mut self.written, Area::EMPTY);
        let drawn = core::mem::replace(&mut self.drawn, Area::EMPTY);
        let other = 1 - self.back;
        self.stale[other] = self.stale[other].union(drawn);
        self.latest = Some(self.back);
        Some((self.back, w))
    }

    /// Display's answer: the surface to draw into next, whether it may be
    /// written now, and whether the front surface is the hardware layer. A
    /// frame being drawn keeps its surface.
    pub fn answered(&mut self, back: usize, ready: bool, layer: bool) {
        self.layer = layer;
        if self.open || back > 1 {
            return;
        }
        self.back = back;
        self.ready = ready;
    }

    /// No answer said `ready` for too long (no Display, or one that never
    /// sees the panel's frame end): draw into the back surface anyway.
    pub fn force(&mut self) {
        self.ready = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: u32 = 720;
    const H: u32 = 1600;

    /// Two surfaces of one pixel per row (enough to follow rows), the
    /// runtime's Flip over them, and Display's side as a model: the front
    /// surface, one waiting for the panel, and what the panel reads.
    struct Screen {
        s: [Vec<u32>; 2],
        f: Flip,
        front: Option<usize>,
        waiting: Option<usize>,
        layer: bool,
    }
    impl Screen {
        fn new(layer: bool) -> Screen {
            Screen { s: [vec![0; H as usize], vec![0; H as usize]], f: Flip::new(), front: None, waiting: None, layer }
        }
        /// Display's answer (system/compositor/display.rs `back`).
        fn answer(&mut self) {
            let shown = self.waiting.or(self.front).unwrap_or(1);
            self.f.answered(1 - shown, self.waiting.is_none(), self.layer);
        }
        /// Draw `color` on rows y0..y1, then hand the frame over.
        fn frame(&mut self, y0: u32, y1: u32, color: u32) -> bool {
            let s = &mut self.s;
            let Some(b) = self.f.begin(Area::new(0, y0, W, y1), |from, to, a| {
                for y in a.y0..a.y1 {
                    s[to][y as usize] = s[from][y as usize];
                }
            }) else {
                return false;
            };
            assert!(!self.layer || self.front != Some(b), "drawing into the surface on the layer");
            for y in y0..y1 {
                self.s[b][y as usize] = color;
            }
            self.f.wrote(Area::new(0, y0, W, y1));
            let (buf, _) = self.f.commit().unwrap();
            if self.layer && self.front.is_some() && self.front != Some(buf) {
                self.waiting = Some(buf);
            } else {
                self.front = Some(buf);
            }
            self.answer();
            true
        }
        /// The panel's frame ends.
        fn frame_done(&mut self) {
            if let Some(b) = self.waiting.take() {
                self.front = Some(b);
            }
            self.answer();
        }
        fn shown(&self) -> &[u32] {
            &self.s[self.front.unwrap()]
        }
    }

    #[test]
    fn each_frame_goes_into_the_other_surface_with_the_rows_it_lacked_carried_over() {
        for layer in [false, true] {
            let mut sc = Screen::new(layer);
            let mut want = vec![0u32; H as usize];
            for (n, (y0, y1)) in [(0, H), (100, 200), (150, 400), (0, 10), (1590, 1600), (0, H), (700, 701)].into_iter().enumerate() {
                let color = n as u32 + 1;
                assert!(sc.frame(y0, y1, color), "frame {n}");
                for y in y0..y1 {
                    want[y as usize] = color;
                }
                sc.frame_done();
                assert!(sc.shown() == &want[..], "layer {layer}: frame {n} is not the whole latest frame");
                assert_eq!(sc.f.latest, sc.front);
            }
        }
    }

    #[test]
    fn a_full_frame_carries_nothing_over() {
        let mut f = Flip::new();
        let mut carried = Vec::new();
        for _ in 0..3 {
            f.begin(Area::new(0, 0, W, H), |_, _, a| carried.push(a)).unwrap();
            f.wrote(Area::new(0, 0, W, H));
            let (b, _) = f.commit().unwrap();
            f.answered(1 - b, true, true);
        }
        assert!(carried.is_empty(), "{carried:?}");
        // A small frame after a full one carries the rest of the screen, not its own rows.
        f.begin(Area::new(0, 100, W, 200), |_, _, a| carried.push(a)).unwrap();
        assert_eq!(carried, vec![Area::new(0, 0, W, 100), Area::new(0, 200, W, H)]);
        assert_eq!(f.written(), Area::new(0, 0, W, H), "carried rows are handed over too, to be cleaned for the panel");
    }

    #[test]
    fn once_both_surfaces_agree_a_small_frame_carries_and_hands_over_only_its_own_rows() {
        for layer in [false, true] {
            let mut sc = Screen::new(layer);
            assert!(sc.frame(0, H, 1));
            sc.frame_done();
            let mut carried = Vec::new();
            for n in 0..6u32 {
                let s = &mut sc.s;
                let about = Area::new(0, 100, W, 110);
                let b = sc.f.begin(about, |from, to, a| {
                    carried.push((n, a));
                    for y in a.y0..a.y1 {
                        s[to][y as usize] = s[from][y as usize];
                    }
                });
                let b = b.expect("ready");
                for y in 100..110 {
                    sc.s[b][y] = n + 2;
                }
                sc.f.wrote(about);
                let (buf, shown) = sc.f.commit().unwrap();
                if n >= 1 {
                    assert_eq!(shown, about, "layer {layer}: frame {n} hands over more than it drew");
                }
                if layer && sc.front.is_some() && sc.front != Some(buf) {
                    sc.waiting = Some(buf);
                } else {
                    sc.front = Some(buf);
                }
                sc.answer();
                sc.frame_done();
                assert_eq!(sc.shown()[0], 1, "layer {layer}: frame {n} lost the full frame's rows");
                assert_eq!(sc.shown()[105], n + 2);
            }
            // Only the first small frame, into the surface that missed the full one.
            assert!(carried.iter().all(|&(n, _)| n == 0), "layer {layer}: {carried:?}");
            assert!(!carried.is_empty());
        }
    }

    #[test]
    fn nothing_is_drawn_while_display_still_reads_the_back_surface() {
        let mut sc = Screen::new(true);
        assert!(sc.frame(0, H, 1));
        sc.frame_done();
        assert!(sc.frame(0, H, 2));
        // Handed over, not yet on the layer: the next frame waits.
        assert!(!sc.f.ready);
        assert!(!sc.frame(0, 50, 3), "drew into the surface the panel reads");
        sc.frame_done();
        assert!(sc.frame(0, 50, 3));
        sc.frame_done();
        assert_eq!(sc.shown()[10], 3);
        assert_eq!(sc.shown()[100], 2);
    }

    #[test]
    fn the_parts_of_an_area_outside_another() {
        let a = Area::new(0, 0, W, H);
        let cut = Area::new(100, 200, 300, 400);
        let parts = a.outside(cut);
        let area: u32 = parts.iter().filter(|p| !p.is_empty()).map(|p| (p.x1 - p.x0) * (p.y1 - p.y0)).sum();
        assert_eq!(area, W * H - 200 * 200);
        assert_eq!(a.outside(Area::EMPTY)[0], a);
        assert_eq!(Area::new(0, 0, 10, 10).outside(Area::new(20, 20, 30, 30))[0], Area::new(0, 0, 10, 10), "apart: all of it");
        assert!(Area::new(5, 5, 10, 10).outside(a).iter().all(|p| p.is_empty()), "inside: none of it");
    }
}
