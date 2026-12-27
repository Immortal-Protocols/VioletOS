//! The Open Runtime's screen surfaces, two or, on the Moto G Play 2024, three
//! (sys.rs FRAMEBUFFER to FRAMEBUFFER2): which one it draws into, and what it must carry over into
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
//! With a third surface there is always one that Display neither reads nor
//! has waiting: a game's next picture may be drawn there at once (`begin_early`)
//! though it may only be handed over once `ready`. Everything else waits for
//! `ready` as with two, and goes on using the same two in turn.
//!
//! Each surface must hold the whole latest frame when it is shown, though
//! the runtime redraws only what changed. What each surface lacks is kept
//! (`stale`: what was drawn into the other since); before the first write of
//! a frame it is copied over from the surface with the latest frame, all but the part the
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

/// The most surfaces there are.
pub const SURFACES: usize = 3;

/// What Display says of the surfaces (its `Back`): the one to draw into,
/// whether a frame may be handed over, whether it may be drawn before that,
/// and another free one.
#[derive(Clone, Copy, Debug)]
pub struct Told {
    pub back: usize,
    pub ready: bool,
    pub early: bool,
    pub spare: Option<usize>,
}
impl Told {
    /// From the data of Display's answer (protocol.rs SCREEN_SHOW).
    pub fn read(data: &[u8]) -> Told {
        Told {
            back: data[0] as usize,
            ready: data[1] != 0,
            early: data[5] != 0,
            spare: (data[6] as usize).checked_sub(1),
        }
    }
}

pub struct Flip {
    /// The surface drawn into now, or next.
    pub back: usize,
    /// Display reads `back` in no way now: it may be written.
    pub ready: bool,
    /// `back` may be drawn into before it may be handed over (`ready`).
    early: bool,
    /// Another free surface, once `ready`.
    spare: Option<usize>,
    /// There are three (Display has said so).
    three: bool,
    /// The GPU may still be writing here after a failure (`lose`).
    lost: Option<usize>,
    /// Display's last answer, kept while a frame is open.
    told: Told,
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
    stale: [Area; SURFACES],
    /// The surface with the latest frame handed over (screenshots read it).
    pub latest: Option<usize>,
}

impl Flip {
    pub const fn new() -> Flip {
        Flip {
            back: 0,
            ready: true,
            early: false,
            spare: None,
            three: false,
            lost: None,
            told: Told { back: 0, ready: true, early: false, spare: None },
            layer: false,
            open: false,
            written: Area::EMPTY,
            drawn: Area::EMPTY,
            stale: [Area::EMPTY; SURFACES],
            latest: None,
        }
    }

    /// Before writing `about` (and perhaps more) into the back surface:
    /// Some(surface) once its frame is open; None while Display still reads
    /// it. The first write of a frame first copies, with `carry(from, to,
    /// area)`, what the surface lacks of the latest frame outside `about`,
    /// which the caller is about to write whole.
    pub fn begin(&mut self, about: Area, carry: impl FnMut(usize, usize, Area)) -> Option<usize> {
        if self.ready { self.start(about, carry) } else { None }
    }
    /// The same, also into a surface that may not be handed over yet: the
    /// caller asks for `ready` before `commit`.
    #[cfg(any(fogona_vulkan, test))]
    pub fn begin_early(&mut self, about: Area, carry: impl FnMut(usize, usize, Area)) -> Option<usize> {
        if self.ready || self.early { self.start(about, carry) } else { None }
    }
    fn start(&mut self, about: Area, mut carry: impl FnMut(usize, usize, Area)) -> Option<usize> {
        if !self.open {
            self.open = true;
            let stale = core::mem::replace(&mut self.stale[self.back], Area::EMPTY);
            // (The latest frame is never in `back`, but after a restart of Display.)
            let from = self.latest.filter(|&l| l != self.back).unwrap_or(usize::from(self.back == 0));
            for a in stale.outside(about) {
                if !a.is_empty() {
                    carry(from, self.back, a);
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

    /// The back surface, if a whole new frame may be started in it now.
    #[cfg(any(fogona_vulkan, test))]
    pub fn free(&self) -> Option<usize> {
        ((self.ready || self.early) && !self.open).then_some(self.back)
    }
    /// Another free surface, if the next frame may as well go there.
    #[cfg(any(fogona_vulkan, test))]
    pub fn spare(&self) -> Option<usize> {
        self.spare.filter(|_| self.ready && !self.open)
    }
    /// Draw the next frame into `spare` instead of `back`.
    #[cfg(any(fogona_vulkan, test))]
    pub fn take_spare(&mut self) {
        if let Some(s) = self.spare() {
            self.spare = Some(core::mem::replace(&mut self.back, s));
        }
    }
    /// The open frame's surface may still be written by a GPU that failed. The
    /// caller gives the frame up (`abandon`), and with a third surface this one
    /// is then left alone until `found`.
    #[cfg(any(fogona_vulkan, test))]
    pub fn lose(&mut self) {
        if self.open && self.three {
            self.lost = Some(self.back);
        }
    }
    /// The GPU finished a later draw, so the failed one is over.
    #[cfg(any(fogona_vulkan, test))]
    pub fn found(&mut self) {
        self.lost = None;
    }

    /// The open frame is given up: `about`, the area `begin` was told of, may
    /// hold anything. It is never handed over, and the next frame here takes
    /// those rows from the other surface or writes them all.
    #[cfg(any(fogona_vulkan, test))]
    pub fn abandon(&mut self, about: Area) {
        if self.open {
            self.open = false;
            let drawn = core::mem::replace(&mut self.drawn, Area::EMPTY);
            self.written = Area::EMPTY;
            let stale = &mut self.stale[self.back];
            *stale = stale.union(drawn).union(about);
            if self.lost == Some(self.back) {
                self.pick();
            }
        }
    }

    /// Whether a frame is currently open in `back`.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// What was written into the open frame so far (empty when none is open).
    pub fn written(&self) -> Area {
        if self.open { self.written } else { Area::EMPTY }
    }

    /// The frame to hand over (SCREEN_SHOW): its surface and every area of
    /// it written this frame, carried rows included. None: no frame is open.
    /// The others now lack what was drawn; the carried rows are already
    /// counted for those that lack them.
    pub fn commit(&mut self) -> Option<(usize, Area)> {
        if !self.open {
            return None;
        }
        self.open = false;
        let w = core::mem::replace(&mut self.written, Area::EMPTY);
        let drawn = core::mem::replace(&mut self.drawn, Area::EMPTY);
        for (n, stale) in self.stale.iter_mut().enumerate() {
            if n != self.back {
                *stale = stale.union(drawn);
            }
        }
        self.latest = Some(self.back);
        Some((self.back, w))
    }

    /// Display's answer: the surface to draw into next, whether it may be
    /// written now, and whether the front surface is the hardware layer. A
    /// frame being drawn keeps its surface.
    pub fn answered(&mut self, told: Told, layer: bool) {
        self.layer = layer;
        if told.back >= SURFACES || told.spare.is_some_and(|s| s >= SURFACES) {
            return;
        }
        self.told = told;
        self.three |= told.early || told.spare.is_some();
        if self.open {
            // (A frame begun early may be handed over from now on.)
            self.ready |= told.ready;
        } else {
            self.pick();
        }
    }
    /// The surfaces for the next frame, by Display's last answer.
    fn pick(&mut self) {
        let Told { back, ready, early, spare } = self.told;
        (self.back, self.ready, self.early, self.spare) = (back, ready, early, spare);
        if self.lost == Some(back) {
            self.early = false;
            // (Ready without a spare: a Display that has shown nothing yet.)
            self.back = spare.unwrap_or(if ready { (back + 1) % SURFACES } else { back });
            self.spare = None;
        } else if self.lost == spare {
            self.spare = None;
        }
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

    /// Two or three surfaces of one pixel per row (enough to follow rows), the
    /// runtime's Flip over them, and Display's side as a model: the front
    /// surface, one waiting for the panel, and what the panel reads.
    struct Screen {
        s: Vec<Vec<u32>>,
        f: Flip,
        front: Option<usize>,
        waiting: Option<usize>,
        layer: bool,
        spare: Option<usize>,
    }
    /// How many surfaces, and whether on the layer.
    const BOARDS: [(usize, bool); 4] = [(2, false), (2, true), (3, false), (3, true)];
    fn told(back: usize) -> Told {
        Told { back, ready: true, early: false, spare: None }
    }
    impl Screen {
        fn new(surfaces: usize, layer: bool) -> Screen {
            Screen { s: vec![vec![0; H as usize]; surfaces], f: Flip::new(), front: None, waiting: None, layer, spare: None }
        }
        /// Display's answer (system/compositor/display.rs `back`).
        fn answer(&mut self) {
            let shown = self.waiting.or(self.front).unwrap_or(1);
            let ready = self.waiting.is_none();
            let told = match self.spare {
                None => Told { back: 1 - shown, ready, early: false, spare: None },
                Some(back) if !ready => Told { back, ready, early: true, spare: None },
                Some(s) => Told { back: 3 - shown - s, ready, early: false, spare: Some(s) },
            };
            self.f.answered(told, self.layer);
        }
        /// The frame in `buf` is handed over.
        fn take(&mut self, buf: usize) {
            assert!(self.waiting.is_none(), "two frames wait");
            let front = self.front.unwrap_or((buf + 1) % 3);
            if self.s.len() == 3 && front != buf {
                self.spare = Some(3 - front - buf);
            }
            if self.layer && self.front.is_some() && self.front != Some(buf) {
                self.waiting = Some(buf);
            } else {
                self.front = Some(buf);
            }
            self.answer();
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
            self.take(buf);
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
        for (count, layer) in BOARDS {
            let mut sc = Screen::new(count, layer);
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
            f.answered(told(1 - b), true);
        }
        assert!(carried.is_empty(), "{carried:?}");
        // A small frame after a full one carries the rest of the screen, not its own rows.
        f.begin(Area::new(0, 100, W, 200), |_, _, a| carried.push(a)).unwrap();
        assert_eq!(carried, vec![Area::new(0, 0, W, 100), Area::new(0, 200, W, H)]);
        assert_eq!(f.written(), Area::new(0, 0, W, H), "carried rows are handed over too, to be cleaned for the panel");
    }

    #[test]
    fn once_both_surfaces_agree_a_small_frame_carries_and_hands_over_only_its_own_rows() {
        for (count, layer) in BOARDS {
            let mut sc = Screen::new(count, layer);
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
                sc.take(buf);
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
        for count in [2, 3] {
            let mut sc = Screen::new(count, true);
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
    }

    fn begin_early(sc: &mut Screen, about: Area) -> Option<usize> {
        let s = &mut sc.s;
        sc.f.begin_early(about, |from, to, a| for y in a.y0..a.y1 { s[to][y as usize] = s[from][y as usize] })
    }

    #[test]
    fn with_a_third_surface_the_next_picture_is_begun_while_one_waits() {
        let mut two = Screen::new(2, true);
        assert!(two.frame(0, H, 1));
        two.frame_done();
        assert!(two.frame(0, H, 2));
        assert_eq!((two.f.free(), begin_early(&mut two, Area::new(0, 72, W, H))), (None, None));

        let mut sc = Screen::new(3, true);
        assert!(sc.frame(0, H, 1));
        sc.frame_done();
        assert!(sc.frame(0, 50, 2));
        for n in 0..9 {
            let (front, waiting) = (sc.front, sc.waiting);
            let about = Area::new(0, 72, W, H);
            let b = sc.f.free().expect("the third");
            assert_eq!(begin_early(&mut sc, about), Some(b));
            assert!(front != Some(b) && waiting != Some(b));
            assert_eq!(sc.f.free(), None, "taken");
            sc.s[b][72..].fill(10 + n);
            sc.f.wrote(about);
            // Not handed over before the panel took the one that waits.
            sc.answer();
            assert!(!sc.f.ready && sc.f.back == b);
            sc.frame_done();
            assert!(sc.f.ready && sc.f.back == b, "an open frame keeps its surface");
            let (buf, _) = sc.f.commit().unwrap();
            sc.take(buf);
            assert_eq!((sc.waiting, sc.s[b][0], sc.s[b][49]), (Some(b), 2, 2), "the rows it lacked");
        }
        sc.frame_done();
        // Nobody else gets in before `ready`; and the system goes on with two.
        assert!(sc.frame(0, 50, 3));
        assert!(!sc.frame(0, 50, 4));
        sc.frame_done();
        let spare = sc.f.spare().unwrap();
        for n in 0..4 {
            assert!(sc.frame(0, 50, 5 + n));
            sc.frame_done();
            assert_eq!(sc.f.spare(), Some(spare));
        }
        let back = sc.f.back;
        sc.f.take_spare();
        assert_eq!((sc.f.back, sc.f.spare()), (spare, Some(back)));
        assert!(sc.frame(60, 70, 9));
        sc.frame_done();
        assert_eq!((sc.shown()[0], sc.shown()[65], sc.shown()[1000]), (8, 9, 18));
    }

    #[test]
    fn a_lost_surface_is_not_used_until_it_is_found() {
        for early in [false, true] {
            let mut sc = Screen::new(3, true);
            for n in 1..4 {
                assert!(sc.frame(0, H, n));
                sc.frame_done();
            }
            if early {
                assert!(sc.frame(0, H, 3));
            }
            let about = Area::new(0, 72, W, H);
            let bad = begin_early(&mut sc, about).unwrap();
            sc.f.lose();
            sc.f.abandon(about);
            for n in 4..12 {
                sc.frame_done();
                assert!(sc.f.back != bad && sc.f.spare().is_none() && sc.f.ready, "early {early}");
                // The GPU may still write there (gpu_direct.rs: the app's rows alone).
                sc.s[bad][72..].fill(0xdead);
                assert!(sc.frame(n, n + 1, n), "the system goes on");
                assert!(sc.f.free().is_none(), "but not before the panel is ready");
                sc.frame_done();
                assert!(sc.shown().iter().all(|&p| p != 0xdead));
            }
            sc.f.found();
            sc.answer();
            assert_eq!(sc.f.spare(), Some(bad));
            sc.f.take_spare();
            assert!(sc.frame(0, 1, 99));
            sc.frame_done();
            assert!(sc.front == Some(bad) && sc.shown().iter().skip(1).all(|&p| p < 12), "whole again");
        }
        // With two there is no other.
        let mut sc = Screen::new(2, true);
        assert!(sc.frame(0, H, 1));
        sc.frame_done();
        let b = begin_early(&mut sc, Area::new(0, 0, W, H));
        sc.f.lose();
        sc.f.abandon(Area::new(0, 0, W, H));
        assert_eq!(sc.f.free(), b);
    }

    #[test]
    fn answers_that_name_no_surface_are_not_taken() {
        let mut f = Flip::new();
        f.answered(told(3), true);
        f.answered(Told { spare: Some(3), ..told(1) }, true);
        assert_eq!((f.back, f.spare()), (0, None));
    }

    #[test]
    fn an_abandoned_frame_is_never_shown_and_its_rows_come_from_the_front() {
        for (count, layer) in BOARDS {
            let mut sc = Screen::new(count, layer);
            assert!(sc.frame(0, H, 1));
            sc.frame_done();
            assert!(sc.frame(10, 20, 2));
            sc.frame_done();
            // A frame of rows 72.. is begun, half written, and given up.
            let about = Area::new(0, 72, W, H);
            assert_eq!(sc.f.free(), Some(sc.f.back));
            let s = &mut sc.s;
            let b = sc.f.begin(about, |from, to, a| for y in a.y0..a.y1 { s[to][y as usize] = s[from][y as usize] }).unwrap();
            assert_eq!(sc.f.free(), None, "taken");
            for y in 72..900 {
                sc.s[b][y] = 0xdead;
            }
            let latest = sc.f.latest;
            sc.f.abandon(about);
            assert!(sc.f.commit().is_none() && sc.f.written().is_empty());
            assert_eq!((sc.f.latest, sc.f.free()), (latest, Some(b)));
            // The next small frame, there and in the other one.
            for n in 0..2 {
                assert!(sc.frame(100, 110, 3 + n));
                sc.frame_done();
                let want = |y: u32| if (100..110).contains(&y) { 3 + n } else if (10..20).contains(&y) { 2 } else { 1 };
                assert!((0..H).all(|y| sc.shown()[y as usize] == want(y)), "layer {layer}: frame {n}");
            }
        }
        let mut f = Flip::new();
        f.abandon(Area::new(0, 0, W, H));
        assert!(f.stale[0].is_empty(), "no frame was open");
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
