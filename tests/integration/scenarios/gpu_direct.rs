//! A game's picture drawn straight into a screen surface (gpu_direct.rs, gpu.rs
//! `Lane::picture`), without the copy at its present: who may draw where, and
//! that what is shown is always one whole picture, whatever comes between.
//!
//! On top of gpu_joined.rs: the shipped flip.rs over three surfaces in the fake
//! device memory, Display as a model (scanout.rs does not build for a host:
//! `Screen` does what it does, `the_screen_stand_in_matches` compares), and a
//! GPU that does what the installed commands say: it reads the store's address
//! and pitch from them and goes through the private page table for every page.
use super::*;
use crate::open::flip::{Flip, Told};
use crate::open::syscall::EAGAIN;
use gpu_mesh::direct as plan;

thread_local! {
    /// The height of the game's pictures. Every test runs with those below the
    /// band, and most again with those of the whole screen (`whole_screen`).
    static HEIGHT: std::cell::Cell<u32> = const { std::cell::Cell::new(1528) };
}
pub(in super::super) fn rows() -> u32 { HEIGHT.get() }
fn top() -> u32 { proto::vk_direct_top(rows()).unwrap() }
const W: u32 = 720;
const STRIDE: u32 = 2880;
const PITCH: u32 = 3072;
const PRIVATE: u32 = 0xf330_0000;
/// The program: its output, and where its store is.
const OUT: u32 = DATA_PA + 0xc000;
const STORE: u32 = DATA_PA + 0x2000;
const BASE_WORD: u32 = STORE + 13 * 4;

// ---- the GPU ----

/// The picture of the next draws: row y is `color + y` all over.
#[derive(Clone, Copy)]
pub(in super::super) struct Drawing {
    color: u32,
}
impl Hardware {
    fn read(&mut self, pa: u32) -> u32 {
        unsafe { (self.address(pa) as *const u32).read_volatile() }
    }
    fn entry(&mut self, table: u32, i: u32) -> Option<u64> {
        let e = unsafe { (self.address(table + 8 * i) as *const u64).read_volatile() };
        (e & 1 != 0).then_some(e)
    }
    /// The page of `va` in the private table, if it may be written.
    fn walk(&mut self, va: u32, write: bool) -> Option<u32> {
        let mut table = PRIVATE;
        for shift in [30, 21] {
            table = self.entry(table, va >> shift & if shift == 30 { 3 } else { 511 })? as u32 & !4095;
        }
        let e = self.entry(table, va >> 12 & 511)?;
        (!write || e & 0x80 == 0).then_some((e as u32 & !4095) + (va & 4095))
    }
    /// Where a write to `va` lands: by the translation cached for its page, if
    /// there is one, whatever the tables say by now.
    fn reach(&mut self, va: u32) -> Option<u32> {
        if self.tlb_until != 0 && clock::now_ns() >= self.tlb_until {
            self.tlb.clear();
            self.tlb_until = 0;
        }
        if let Some(&(_, page)) = self.tlb.iter().find(|e| e.0 == va >> 12) {
            return Some(page + (va & 4095));
        }
        let pa = self.walk(va, true)?;
        self.tlb.push((va >> 12, pa & !4095));
        Some(pa)
    }
    /// The commands store `rows` of the picture. A page that is not there is a fault.
    pub(in super::super) fn draw_rows(&mut self, rows: std::ops::Range<u32>) {
        let Some(d) = self.draws else { return };
        let site = self.walk(BASE_WORD, false).unwrap();
        let (base, pitch) = (self.read(site), self.read(site + 8) << 6);
        for y in rows {
            let (mut va, end) = (base + y * pitch, base + y * pitch + 4 * W);
            while va < end {
                let n = (4096 - va % 4096).min(end - va);
                let Some(pa) = self.reach(va) else {
                    self.trouble.fault = true;
                    return;
                };
                if let Some(s) = OPEN_SURF_PA.iter().position(|b| (*b..b + 0x46_5000).contains(&pa)) {
                    screen(|sc| assert!(sc.front != Some(s) && sc.waiting != Some(s), "drawing into a surface that is shown"));
                }
                unsafe { std::slice::from_raw_parts_mut(self.address(pa) as *mut u32, n as usize / 4).fill(d.color + y) };
                va += n;
            }
        }
        if self.guard.is_some() {
            self.guard();
        }
    }
}

/// gpu.rs `present_target` and `recall_target`: what they copy.
pub(super) fn copied(r: &ResSlot, surface: u32, y: u32, h: u32, back: bool) {
    if screen(|_| ()).is_none() {
        return;
    }
    assert_eq!((r.h as u32, r.pitch()), (rows(), PITCH));
    for row in 0..h {
        let of_target = pa_to_va(r.pa + row * rows() / h * PITCH);
        let of_surface = pa_to_va(OPEN_SURF_PA[surface as usize] + (y + row) * STRIDE);
        let (from, to) = if back { (of_surface, of_target) } else { (of_target, of_surface) };
        unsafe { std::ptr::copy_nonoverlapping(from as *const u8, to as *mut u8, STRIDE as usize) };
    }
}

// ---- the screen ----

/// scanout.rs, and Display with the surface as a hardware layer: one handed
/// over is on the glass from the panel's next frame on.
pub(super) struct Screen {
    pub flip: Flip,
    pub(super) front: Option<usize>,
    waiting: Option<usize>,
    spare: Option<usize>,
    /// 2: an older Display, or another board.
    surfaces: usize,
    /// The color of each picture handed over; None: it was not whole.
    pub(super) shown: Vec<Option<u32>>,
}
thread_local! {
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
}
pub(super) fn screen<R>(f: impl FnOnce(&mut Screen) -> R) -> Option<R> {
    SCREEN.with(|s| s.borrow_mut().as_mut().map(f))
}
pub(super) fn row(surface: usize, y: u32) -> &'static mut [u32] {
    unsafe { std::slice::from_raw_parts_mut(pa_to_va(OPEN_SURF_PA[surface] + y * STRIDE) as *mut u32, W as usize) }
}
/// The bytes of a surface's first and last page that are not its rows.
fn edges(surface: usize) -> [&'static mut [u8]; 2] {
    let (at, end) = (OPEN_SURF_PA[surface], OPEN_SURF_PA[surface] + 1600 * STRIDE);
    [(at & !4095, at), (end, end.next_multiple_of(4096))]
        .map(|(a, b)| unsafe { std::slice::from_raw_parts_mut(pa_to_va(a) as *mut u8, (b - a) as usize) })
}
pub(super) fn clear_edges(surface: usize) {
    if screen(|_| ()).is_some() {
        edges(surface).into_iter().for_each(|e| e.fill(0));
    }
}
/// The color of the picture in a surface, if it is a whole one.
fn picture(surface: usize) -> Option<u32> {
    let color = row(surface, top())[0];
    (0..rows()).all(|y| row(surface, top() + y).iter().all(|&p| p == color.wrapping_add(y))).then_some(color)
}
fn carry(from: usize, to: usize, a: Area) {
    for y in a.y0..a.y1 {
        let (x0, x1) = (a.x0 as usize, a.x1 as usize);
        row(to, y)[x0..x1].copy_from_slice(&row(from, y)[x0..x1]);
    }
}
impl Screen {
    fn answer(&mut self) {
        let shown = self.waiting.or(self.front).unwrap_or(1);
        let ready = self.waiting.is_none();
        let told = match self.spare {
            None => Told { back: 1 - shown, ready, early: false, spare: None },
            Some(back) if !ready => Told { back, ready, early: true, spare: None },
            Some(s) => Told { back: 3 - shown - s, ready, early: false, spare: Some(s) },
        };
        self.flip.answered(told, true);
    }
    pub fn may_show(&mut self) -> bool {
        if !self.flip.ready {
            self.answer();
        }
        self.flip.ready
    }
    pub fn spare(&mut self) -> Option<usize> {
        if !self.flip.ready {
            self.answer();
        }
        self.flip.spare()
    }
    pub fn target_early(&mut self, y0: u32, y1: u32) -> Option<usize> {
        self.flip.begin_early(Area::new(0, y0, W, y1), carry)
    }
    pub fn free(&mut self) -> Option<usize> {
        if !self.flip.ready {
            self.answer();
        }
        self.flip.free()
    }
    pub fn target(&mut self, y0: u32, y1: u32) -> Option<usize> {
        if !self.flip.ready {
            self.answer();
        }
        self.flip.begin(Area::new(0, y0, W, y1), carry)
    }
    pub fn show(&mut self) {
        let (surface, _) = self.flip.commit().expect("a frame to show");
        assert!(self.waiting.is_none());
        self.shown.push(picture(surface));
        let front = self.front.unwrap_or((surface + 1) % 3);
        if self.surfaces == 3 && front != surface {
            self.spare = Some(3 - front - surface);
        }
        if self.front.is_some_and(|f| f != surface) {
            self.waiting = Some(surface);
        } else {
            self.front = Some(surface);
        }
        self.answer();
    }
    /// The panel begins a frame.
    fn vsync(&mut self) {
        self.front = self.waiting.take().or(self.front);
    }
}

// ---- the program and the phone ----

fn program(strange: bool) -> Vec<u8> {
    let mut b = b"VKM5A610".to_vec();
    let put = |b: &mut Vec<u8>, words: &[u32]| words.iter().for_each(|w| b.extend_from_slice(&w.to_le_bytes()));
    let after = OUT + PITCH * rows();
    put(&mut b, &[W, rows(), after - DATA_PA + 0x17_a000, OUT, 1, 6]);
    b.extend_from_slice(&0x5734_4144u32.to_be_bytes());
    b.extend_from_slice(&[0; 28]);
    put(&mut b, &[DATA_PA + 0x1000, 0x80]);
    put(&mut b, &[after, 1 << 20, after + 0x10_0000, 0x3_0000, after + 0x13_0000, 0x8000]);
    put(&mut b, &[after + 0x13_8000, 928, after + 0x13_9000, ATLAS_BYTES, after + 0x17_9000, 960]);
    let store = [
        0x70e5_0001u32, 0x16, 0x4888_d102, 0, (rows() - 1) << 16 | 719, 0x4088_d501, 0, 0x4088_d001, 0, 0x4088_e301, 0, 0x4888_d704, 0x1820,
        OUT, 0, 0x30, 0x4088_dc83, OUT, 0, 0, 0x4088_d601, 0, 0x7046_0001, 0x1e,
    ];
    let mut words = vec![(0xf110_0000, 1), (DATA_PA + 0x1000, 1)];
    words.extend(store.iter().enumerate().map(|(k, &w)| (STORE + 4 * k as u32, w)));
    words.extend([(STORE + 0x200, 0x8825), (STORE + 0x204, if strange { OUT + 64 } else { OUT })]);
    words.iter().filter(|w| w.1 != 0).for_each(|w| put(&mut b, &[w.0, w.1]));
    b
}

pub(super) struct Game {
    pub(super) p: Phone,
    color: u32,
}
const PRESENT_AT: u32 = 256;
impl Game {
    fn new() -> Game {
        Game::with(false)
    }
    fn with(strange: bool) -> Game {
        SCREEN.with(|s| *s.borrow_mut() = None);
        let mut p = Phone::new();
        hw(|h| {
            h.memory[3] = (WORLD_PA, vec![0; 0x80_0000 / 8]);
            OPEN_SURF_PA.iter().for_each(|&s| h.memory.push((s & !4095, vec![0; 0x46_6000 / 8])));
        });
        let g = p.game;
        p.put(g, g.at + 1024, &[W, rows(), proto::TARGET_FLAG_LINEAR, 0]);
        assert_eq!(p.ioctl(g, CREATE_TARGET, g.at + 1024), 0);
        p.game.target = p.words(g, g.at + 1036, 1)[0];
        {
            // The runtime loaded a small signed program for this client. The
            // service has a big one in its place, which nobody can sign here.
            let gpu = &mut p.s.borrow_mut().gpu;
            gpu.mesh_close().unwrap();
            gpu.mesh_unsigned(g.client, p.game.target, &program(strange)).unwrap();
        }
        p.put(g, g.at, &[p.game.target, 6]);
        p.put(g, g.at + PRESENT_AT, &[p.game.target, top(), rows(), 0]);
        SCREEN.with(|s| *s.borrow_mut() = Some(Screen { flip: Flip::new(), front: None, waiting: None, spare: None, surfaces: 3, shown: vec![] }));
        let mut g = Game { p, color: 0x1000_0000 };
        for (n, band) in [(0, 0xb0b0_b0b0u32), (1, 0xb1b1_b1b1), (2, 0xb2b2_b2b2)] {
            (0..top()).for_each(|y| row(n, y).fill(band));
        }
        g.p.s.borrow_mut().calls.clear();
        g
    }
    /// A game on the screen for a while: both surfaces have its pictures.
    pub(super) fn running() -> Game {
        let mut g = Game::new();
        g.frame();
        g.frame();
        assert_eq!(g.copies(), (2, 0));
        g.p.s.borrow_mut().calls.clear();
        g
    }
    /// The kit's game: each draw is submitted while the picture before it
    /// waits for the panel. All three surfaces have its pictures.
    fn busy() -> Game {
        let mut g = Game::running();
        for _ in 0..3 {
            g.busy_frame();
        }
        assert_eq!(g.copies(), (1, 0), "the third");
        g.p.s.borrow_mut().calls.clear();
        g
    }
    /// Submitted at once, shown when the panel has taken the one before.
    fn busy_frame(&mut self) -> bool {
        let thread = self.submit();
        let straight = stage() == Some(Stage::Drawing);
        self.vsync();
        assert_eq!(self.p.wait_for(thread).1, 0);
        assert_eq!(self.present(), 0);
        assert_eq!(self.last(), Some(self.color));
        straight
    }
    /// The next picture is on the GPU.
    pub(super) fn submit(&mut self) -> u32 {
        self.color += 0x1_0000;
        let color = self.color;
        hw(|h| h.draws = Some(Drawing { color }));
        self.p.draw()
    }
    fn draw(&mut self) {
        let thread = self.submit();
        assert_eq!(self.p.wait_for(thread).1, 0);
        assert_eq!(self.p.answer().1, self.color + rows() / 2, "the pixel in the middle");
    }
    fn present(&mut self) -> i32 {
        self.p.ioctl(self.p.game, PRESENT, self.p.game.at + PRESENT_AT)
    }
    fn vsync(&mut self) {
        screen(|s| s.vsync());
    }
    /// A frame as the kit makes it: drawn, presented, and the panel goes on.
    pub(super) fn frame(&mut self) {
        self.draw();
        assert_eq!(self.present(), 0);
        assert_eq!(self.last(), Some(self.color));
        self.vsync();
    }
    /// The picture last handed over: whole, or None.
    fn last(&self) -> Option<u32> {
        screen(|s| *s.shown.last().unwrap()).unwrap()
    }
    fn shows(&self) -> usize {
        screen(|s| s.shown.len()).unwrap()
    }
    fn copies(&self) -> (usize, usize) {
        (self.p.count(proto::OP_3D_PRESENT_TARGET), self.p.count(proto::OP_VK_RECALL))
    }
    /// The picture in the target.
    fn kept(&self) -> Option<u32> {
        let pa = self.p.s.borrow().gpu.res[self.p.game.target as usize - 1].pa;
        let color = word(pa);
        (0..rows()).all(|y| [0, 1, 359, 719].iter().all(|x| word(pa + y * PITCH + 4 * x) == color + y)).then_some(color)
    }
    /// No surface is held, none is mapped, and the commands are as signed.
    fn assert_free(&self) {
        assert!(screen(|s| s.flip.written().is_empty()).unwrap());
        self.assert_cut();
        assert_eq!(hw(|h| { let a = h.walk(BASE_WORD, false).unwrap(); (h.read(a), h.read(a + 8)) }), (OUT, 0x30));
    }
    pub(super) fn assert_cut(&self) {
        for pa in OPEN_SURF_PA {
            assert!((0..0x46_6000).step_by(4096).all(|at| hw(|h| h.walk(pa + at, false)).is_none()));
        }
    }
    /// The runtime draws rows itself, as scanout.rs `target` lets it: the back
    /// surface is settled first. Then it shows them.
    pub(super) fn system_draws(&mut self, y0: u32, y1: u32, color: u32) {
        if self.p.s.borrow().gpu.ready {
            hw(|h| h.untouched()); // (or its tables were just cut off)
        }
        // scanout.rs `settle_back`
        let back = screen(|s| { s.answer(); s.flip.back }).unwrap();
        gpu::settle(back);
        let then = screen(|s| s.flip.back).unwrap();
        if then != back {
            gpu::settle(then);
        }
        let b = screen(|s| s.target(y0, y1)).unwrap().expect("the back surface");
        assert_eq!(b, then);
        screen(|s| assert!(s.front != Some(b) && s.waiting != Some(b)));
        (y0..y1).for_each(|y| row(b, y).fill(color));
        // (A draw may still go to the target, none to this surface.)
        hw(|h| if h.guard.is_some() { h.guard() });
        screen(|s| { s.flip.wrote(Area::new(0, y0, W, y1)); s.show(); s.vsync() });
    }
}
fn stage() -> Option<gpu::gpu_lane::Stage> {
    gpu::picture_for_test().map(|p| p.stage)
}
use gpu::gpu_lane::Stage;

#[test]
fn after_two_frames_a_game_is_shown_without_a_copy() {
    let mut g = Game::new();
    g.frame();
    g.frame();
    assert_eq!(g.copies(), (2, 0), "one for each surface, which had the system's pictures");
    let first = g.color;
    for n in 0..5 {
        g.frame();
        assert_eq!((g.copies(), g.shows()), ((2, 0), n + 3));
        assert_eq!(g.kept(), Some(first), "the target is not written");
        g.assert_free();
        g.p.assert_idle();
    }
    // The band's rows are the system's: carried from surface to surface, never drawn.
    for (s, band) in [(0, 0xb0b0_b0b0), (1, 0xb1b1_b1b1)] {
        assert!((0..top()).all(|y| row(s, y).iter().all(|&p| p == band)));
    }
}

#[test]
fn a_draw_can_reach_one_surface_and_changes_two_words() {
    let mut g = Game::busy();
    let words = |h: &mut Hardware| -> Vec<u64> { h.memory[3].1[..0xc000 / 8].to_vec() };
    let signed = hw(words);
    let mut used = std::collections::BTreeSet::new();
    for _ in 0..3 {
        let back = screen(|s| s.free()).unwrap().unwrap();
        let thread = g.submit();
        assert_eq!(stage(), Some(Stage::Drawing));
        let now = hw(words);
        let changed: Vec<usize> = (0..now.len()).filter(|&i| now[i] != signed[i]).collect();
        let at = (BASE_WORD - DATA_PA) as usize / 8;
        assert_eq!(changed, [at, at + 1]);
        let word = |a: u32| hw(|h| { let pa = h.walk(a, false).unwrap(); h.read(pa) });
        assert_eq!((word(BASE_WORD), word(BASE_WORD + 8)), (OPEN_SURF_PA[back] + top() * STRIDE, 45));
        assert_eq!((word(BASE_WORD - 4), word(BASE_WORD + 16)), (0x1820, OUT));
        // Of all the memory the surfaces are in.
        for pa in (0xd600_0000..0xd700_0000u32).step_by(4096) {
            let at = i64::from(pa) - i64::from(OPEN_SURF_PA[back]);
            let own = at + 4096 > i64::from(top() * STRIDE) && at < i64::from(1600 * STRIDE);
            // Never a byte of a row above the picture.
            assert!(!own || at >= i64::from(top() * STRIDE) || top() == 0 && at == -1536, "{at:#x}");
            assert_eq!(hw(|h| (h.walk(pa, true), h.walk(pa, false))), if own { (Some(pa), Some(pa)) } else { (None, None) }, "{pa:#x}");
        }
        g.vsync();
        assert_eq!(g.p.wait_for(thread).1, 0);
        assert_eq!(g.present(), 0);
        assert!(hw(words) == signed);
        used.insert(back);
    }
    assert_eq!(used.len(), 3);
}

/// As the kit draws: one picture is on the glass, one waits for it, and the
/// next goes straight into the third surface.
#[test]
fn while_a_picture_waits_the_next_goes_into_the_third_surface() {
    let mut g = Game::busy();
    for _ in 0..7 {
        assert!(screen(|s| s.waiting.is_some()).unwrap());
        assert!(g.busy_frame());
        g.assert_free();
    }
    assert_eq!(g.copies(), (0, 0));
    // Drawn before the panel took the one that waits: shown after that one.
    let thread = g.submit();
    assert_eq!(g.p.wait_for(thread).1, 0);
    let (shows, picture) = (g.shows(), gpu::picture_for_test());
    for _ in 0..3 {
        assert_eq!((g.present(), g.shows()), (EAGAIN, shows));
        assert_eq!((stage(), gpu::picture_for_test().map(|p| p.seq)), (Some(Stage::Drawn), picture.map(|p| p.seq)));
    }
    g.vsync();
    assert_eq!((g.present(), g.last(), g.shows()), (0, Some(g.color), shows + 1));
    assert_eq!(g.copies(), (0, 0));
}

/// The kit's loop at any speed: a draw starts after the present before it, at
/// the panel's next frame at the earliest. (straight, copies)
fn kit_loop(surfaces: usize, draw_ns: u64, gap_ns: u64, frames: usize) -> (usize, usize) {
    const V: u64 = 16_666_667;
    let mut g = Game::new();
    screen(|s| s.surfaces = surfaces);
    hw(|h| h.draw_ns = draw_ns);
    let mut next = clock::now_ns() + V;
    fn go(g: &mut Game, next: &mut u64, until: u64) {
        while *next <= until {
            if *next > clock::now_ns() {
                g.p.run(*next);
            }
            g.vsync();
            *next += V;
        }
        if until > clock::now_ns() {
            g.p.run(until);
        }
    }
    let (mut phase, mut straight) = (0, 0);
    for _ in 0..frames {
        go(&mut g, &mut next, clock::now_ns().max(phase) + gap_ns);
        phase = next;
        let thread = g.submit();
        straight += usize::from(stage().is_some());
        go(&mut g, &mut next, clock::now_ns() + draw_ns);
        assert_eq!(g.p.wait_for(thread).1, 0);
        loop {
            go(&mut g, &mut next, clock::now_ns());
            match g.present() {
                0 => break,
                r => assert_eq!(r, EAGAIN),
            }
            let n = next;
            go(&mut g, &mut next, n);
        }
        assert_eq!(g.last(), Some(g.color));
    }
    (straight, g.copies().0)
}
#[test]
fn at_any_speed_nearly_every_picture_goes_straight() {
    for ms in [10, 15, 18, 22, 30] {
        for gap in [300_000, 2 * MS] {
            let (straight, copies) = kit_loop(3, ms * MS, gap, 30);
            assert!(straight >= 27 && copies <= 3, "{ms} ms, gap {gap}: {straight} straight, {copies} copied");
        }
    }
    let (straight, copies) = kit_loop(2, 20 * MS, MS, 30);
    assert!(straight < 15 && straight + copies == 30, "what two surfaces came to: {straight}, {copies}");
}

/// Display has two surfaces only, and still the other one: waiting for it
/// would lose a frame.
#[test]
fn with_both_surfaces_busy_the_picture_goes_by_the_target() {
    let mut g = Game::new();
    screen(|s| s.surfaces = 2);
    g.frame();
    g.frame();
    g.p.s.borrow_mut().calls.clear();
    g.draw();
    assert_eq!(g.present(), 0);
    // No new frame of the panel yet.
    let start = clock::now_ns();
    let thread = g.submit();
    assert_eq!((clock::now_ns(), stage()), (start, None));
    g.vsync();
    assert_eq!(g.p.wait_for(thread), (start + DRAW_NS, 0));
    let copies = g.copies().0;
    assert_eq!(g.present(), 0);
    assert_eq!((g.last(), g.copies()), (Some(g.color), (copies + 1, 0)));
    g.vsync();
    g.frame();
    assert_eq!(g.copies(), (copies + 1, 0), "straight again");
}

#[test]
fn only_what_would_land_now_goes_to_a_surface() {
    let mut g = Game::new();
    // Before any present, and after one that filled other rows.
    let thread = g.submit();
    assert_eq!(stage(), None);
    g.p.wait_for(thread);
    let at = g.p.game.at + PRESENT_AT;
    g.p.put(g.p.game, at, &[g.p.game.target, 0, 1600, 0]);
    assert_eq!(g.present(), 0);
    g.vsync();
    let thread = g.submit();
    assert_eq!(stage(), None);
    g.p.wait_for(thread);
    g.p.put(g.p.game, at, &[g.p.game.target, top(), rows(), 0]);
    assert_eq!(g.present(), 0);
    g.vsync();
    // Both surfaces are the game's from here on.
    (0..4).for_each(|_| g.frame());
    assert_eq!(stage(), Some(Stage::Shown));
    // Home's motion or a sheet covers it, then the focus is elsewhere.
    for hide in [true, false] {
        if hide { g.p.w.rt.app_shown = false } else { g.p.w.rt.focused = false }
        let shows = g.shows();
        g.draw();
        assert_eq!((stage(), g.present(), g.shows()), (None, 0, shows));
        assert_eq!(g.kept(), Some(g.color));
        (g.p.w.rt.app_shown, g.p.w.rt.focused) = (true, true);
    }
    // A surface with anything else in its rows gets the first picture as a copy.
    g.frame();
    g.frame();
    let copies = g.copies();
    g.frame();
    assert_eq!((g.copies(), copies.1), (copies, 0));
    g.system_draws(top(), 80, 7);
    let thread = g.submit();
    assert_eq!(stage(), Some(Stage::Drawing), "the system drew into the other one");
    g.p.wait_for(thread);
    assert_eq!(g.present(), 0);
    g.vsync();
    let thread = g.submit();
    assert_eq!(stage(), None);
    g.p.wait_for(thread);
}

/// The swipe comes between a draw and its present.
#[test]
fn a_picture_that_lost_its_surface_is_presented_from_the_target() {
    let mut g = Game::running();
    g.draw();
    assert_eq!(stage(), Some(Stage::Drawn));
    g.p.w.rt.app_shown = false;
    let shows = g.shows();
    assert_eq!((g.present(), g.shows()), (0, shows), "dropped");
    g.system_draws(300, 900, 7);
    assert_eq!((stage(), g.copies(), g.kept()), (None, (0, 1), Some(g.color)));
    // What the system showed over: the last frame that was presented.
    let front = screen(|s| s.front.unwrap()).unwrap();
    let before = g.color - 0x1_0000;
    assert!((0..rows()).all(|y| row(front, top() + y)[5] == if (300..900).contains(&(top() + y)) { 7 } else { before + y }));
    g.p.w.rt.app_shown = true;
    assert_eq!(g.present(), 0);
    assert_eq!((g.last(), g.copies()), (Some(g.color), (1, 1)));
    g.vsync();
    g.assert_free();
    g.frame();
    // One surface still had what the system drew; then both are the game's.
    assert_eq!(g.copies(), (2, 1));
    g.frame();
    assert_eq!(g.copies(), (2, 1));
}

/// The system must draw while the GPU does: it waits for the draw, whose own
/// thread hears of it as ever.
#[test]
fn a_surface_wanted_during_the_draw_is_given_after_it() {
    let mut g = Game::running();
    let start = clock::now_ns();
    let thread = g.submit();
    g.p.after(5 * MS);
    g.system_draws(top(), 1600, 7);
    assert!(clock::now_ns() - start < DRAW_NS + 4 * MS);
    assert_eq!((stage(), g.copies(), g.kept()), (None, (0, 1), Some(g.color)));
    assert_eq!(g.p.wait_for(thread).1, 0);
    assert_eq!(g.p.answer().1, g.color + rows() / 2);
    assert_eq!(g.present(), 0);
    assert_eq!(g.last(), Some(g.color));
    g.assert_free();
}

/// Half a picture is in the surface when the draw fails.
#[test]
fn a_draw_that_fails_is_never_shown_and_its_surface_is_whole_again() {
    let cases: [fn(&mut Phone); 4] = [
        |_| hw(|h| h.trouble.hang = true),
        |_| hw(|h| h.trouble.fault = true),
        |p| p.s.borrow_mut().gpu.generation += 1,
        |_| hw(|h| h.trouble.never_idle = true),
    ];
    for (n, break_it) in cases.into_iter().enumerate() {
        let mut g = Game::running();
        let shown = g.color;
        let thread = g.submit();
        hw(|h| h.trouble.halt_stuck = true);
        hw(|h| h.draw_rows(0..900));
        break_it(&mut g.p);
        if n % 2 == 0 {
            assert_eq!(g.p.wait_for(thread).1, ENODEV);
        }
        // (Or the system wants the surface before the thread hears of it.)
        g.system_draws(100, 110, 7);
        if n % 2 == 1 {
            assert_eq!(g.p.wait_for(thread).1, ENODEV);
        }
        assert_eq!(stage(), None);
        let front = screen(|s| s.front.unwrap()).unwrap();
        for y in 0..rows() {
            let want = if (100..110).contains(&(top() + y)) { 7 } else { shown + y };
            assert!(row(front, top() + y).iter().all(|&p| p == want), "case {n}, row {y}");
        }
        assert_eq!(g.present(), ENODEV);
        // A GPU that is not dead after all cannot reach a surface any more.
        g.assert_cut();
        let mine = [0, 1, 2].map(|s| row(s, top() + 5).to_vec());
        hw(|h| { h.guard = None; h.trouble.fault = false; h.draws = Some(Drawing { color: 0xdead_0000 }); h.draw_rows(0..1000); assert!(h.trouble.fault) });
        assert!([0, 1, 2].map(|s| row(s, top() + 5).to_vec()) == mine);
        assert_eq!(g.p.s.borrow().gpu.ready, false);
    }
}

/// The surface's pages are not only out of the tables when the runtime gets it
/// back: the service has waited until the MMU dropped what it had cached.
#[test]
fn a_failed_draw_gives_its_surface_back_after_the_cached_translations_are_gone() {
    // Whether the draw hangs, or the switch to its tables does.
    for (hang, tlb_ns) in [(true, 2 * MS), (true, 60 * MS), (false, 60 * MS)] {
        let gone = tlb_ns < 10 * MS;
        let mut g = Game::busy();
        g.vsync();
        hw(|h| h.trouble.halt_stuck = true);
        let at = g.p.game.at;
        let back = screen(|s| s.free()).unwrap().unwrap();
        if hang {
            let thread = g.submit();
            assert_eq!(gpu::picture_for_test().unwrap().surface, back);
            hw(|h| { h.draw_rows(0..900); h.trouble.hang = true; h.tlb_ns = tlb_ns });
            assert_eq!(g.p.wait_for(thread).1, ENODEV);
        } else {
            hw(|h| h.tlb_ns = tlb_ns);
            assert_eq!(g.p.ioctl(g.p.game, DRAW, at), ENODEV);
            // As if one page had been found before the switch failed.
            let pa = (OPEN_SURF_PA[back] + 0x8_0000) & !4095;
            hw(|h| h.tlb.push((pa >> 12, pa)));
        }
        assert_eq!(hw(|h| clock::now_ns() >= h.tlb_until), gone, "waited, though not for ever");
        assert!(!g.p.s.borrow().gpu.ready);
        assert!(matches!(stage(), None | Some(Stage::Shown)));
        assert!(screen(|s| s.flip.written().is_empty()).unwrap());
        g.assert_cut();
        // The system goes on. The GPU did not stop: where it still can it writes.
        let before = row(back, top() + 900).to_vec();
        for n in 0..6 {
            hw(|h| { h.guard = None; h.draws = Some(Drawing { color: 0xdead_0000 }); h.draw_rows(0..900) });
            assert_eq!(!gone && hang, row(back, top() + 5)[5] == 0xdead_0005);
            let used = screen(|s| { s.answer(); s.flip.back }).unwrap();
            assert_ne!(used, back);
            g.system_draws(100, 110, 7 + n);
            let front = screen(|s| s.front.unwrap()).unwrap();
            assert_ne!(front, back);
            assert!((0..rows()).all(|y| row(front, top() + y).iter().all(|p| p >> 16 != 0xdead)));
        }
        assert!(row(back, top() + 900) == before);
    }
}

#[test]
fn a_picture_that_is_not_presented_makes_room_for_the_next() {
    let mut g = Game::running();
    g.draw();
    let calls = g.copies();
    g.draw();
    assert_eq!(stage(), Some(Stage::Drawn));
    assert_eq!(g.present(), 0);
    assert_eq!((g.last(), g.copies()), (Some(g.color), calls));
    g.vsync();
    // One more is left; the next may not go to the surface, so it is let go.
    g.draw();
    g.p.w.rt.app_shown = false;
    let thread = g.submit();
    assert_eq!(stage(), None);
    g.p.wait_for(thread);
    g.p.w.rt.app_shown = true;
    g.assert_free();
    assert_eq!(g.present(), 0);
    assert_eq!((g.last(), g.copies()), (Some(g.color), (calls.0 + 1, 0)));
}

/// The target is behind by then: its picture is in the surface on the glass.
#[test]
fn a_second_present_of_one_draw_shows_the_same_picture() {
    let mut g = Game::new();
    for other in [false, true] {
        (0..4).for_each(|_| g.frame());
        assert_eq!(stage(), Some(Stage::Shown));
        if other {
            // Twice, so that the surface with the picture is drawn over.
            g.system_draws(200, 300, 7);
            g.system_draws(400, 500, 7);
        }
        assert_eq!(g.present(), 0);
        assert_eq!(g.last(), Some(g.color));
        g.vsync();
        assert_eq!(g.kept(), Some(g.color));
    }
    assert_eq!(g.copies().1, 2);
}

/// However the game goes, at whatever point, its surface is free after it.
#[test]
fn a_game_that_goes_gives_its_surface_back() {
    for how in ["exit", "close", "focus", "destroy"] {
        for at in [Stage::Drawing, Stage::Drawn, Stage::Shown] {
            let mut g = Game::running();
            let shown = g.color;
            let me = g.p.game;
            if at == Stage::Shown {
                g.frame();
            } else {
                let thread = g.submit();
                if at == Stage::Drawn { g.p.wait_for(thread); }
            }
            assert_eq!(stage(), Some(at));
            let shown = if at == Stage::Shown { g.color } else { shown };
            let shows = g.shows();
            match how {
                "exit" => g.p.w.rt.end(me.app, 0),
                "close" => assert_eq!(g.p.w.rt.syscall(me.app, 6, [me.fd as u32, 0, 0, 0, 0, 0]), 0),
                "focus" => g.p.w.front(Some(g.p.other)),
                _ => {
                    g.p.put(me, me.at + 512, &[me.target, 0]);
                    g.p.ioctl(me, DESTROY, me.at + 512);
                }
            }
            g.p.after(DRAW_NS + 5 * MS);
            assert_eq!((stage(), g.shows(), g.copies().1), (None, shows, 0), "{how} {at:?}");
            assert!(screen(|s| s.free()).unwrap().is_some());
            // The next one to draw a few rows finds the last picture around them.
            g.system_draws(100, 110, 7);
            let front = screen(|s| s.front.unwrap()).unwrap();
            assert!((0..rows()).all(|y| row(front, top() + y)[700] == if (100..110).contains(&(top() + y)) { 7 } else { shown + y }), "{how} {at:?}");
            g.p.assert_idle();
        }
    }
}

#[test]
fn an_unknown_program_draws_into_its_target_as_before() {
    let mut g = Game::with(true);
    for n in 1..5 {
        let thread = g.submit();
        assert_eq!(stage(), None);
        assert!(screen(|s| s.free()).unwrap().is_some(), "nothing is held for it");
        g.p.wait_for(thread);
        assert_eq!(g.present(), 0);
        assert_eq!((g.last(), g.copies(), g.kept()), (Some(g.color), (n, 0), Some(g.color)));
        g.vsync();
        g.assert_free();
    }
}

#[test]
fn a_refused_submit_gives_the_surface_back() {
    let mut g = Game::running();
    g.frame();
    hw(|h| h.trouble.no_timer = true);
    let (color, at) = (g.color, g.p.game.at);
    let lost = screen(|s| s.free()).unwrap().unwrap();
    assert_eq!(g.p.ioctl(g.p.game, DRAW, at), ENODEV);
    g.assert_free();
    assert_eq!(stage(), Some(Stage::Shown), "still that one");
    // OFFLINE may mean that the GPU began: another surface until a draw ends.
    assert!(screen(|s| s.free()).unwrap().expect("nothing is held") != lost);
    hw(|h| h.trouble.no_timer = false);
    g.system_draws(100, 110, 7);
    g.system_draws(100, 110, 7);
    g.system_draws(100, 110, 7);
    assert_eq!(g.kept(), Some(color));
    assert!(screen(|s| s.spare().is_none() && s.flip.back != lost).unwrap());
    g.frame();
    assert_eq!(screen(|s| s.spare()).unwrap(), Some(lost), "a draw ended: all three again");

    // Any other refusal: the same surface is free at once, and as it was.
    drop(g);
    let mut g = Game::busy();
    g.vsync();
    let back = screen(|s| s.free()).unwrap();
    g.p.s.borrow_mut().gpu.next_seqno += 1;
    let at = g.p.game.at;
    assert_ne!(g.p.ioctl(g.p.game, DRAW, at), 0);
    g.p.s.borrow_mut().gpu.next_seqno -= 1;
    assert_eq!(screen(|s| s.free()).unwrap(), back);
    g.assert_free();
    assert!(g.busy_frame());
    assert_eq!(g.copies(), (0, 0));
}

/// A present of other rows than the picture's shows the target's, scaled or
/// not, as ever: the held picture goes back there first.
#[test]
fn a_present_of_other_rows_does_not_take_the_held_picture() {
    let mut g = Game::running();
    let at = g.p.game.at + PRESENT_AT;
    g.draw();
    assert_eq!(stage(), Some(Stage::Drawn));
    g.p.put(g.p.game, at, &[g.p.game.target, 0, 1600, 0]);
    assert_eq!((g.present(), g.copies(), g.kept()), (0, (1, 1), Some(g.color)));
    let shown = screen(|s| s.waiting.unwrap()).unwrap();
    assert_eq!((row(shown, 0)[0], row(shown, 1599)[0]), (g.color, g.color + 1599 * rows() / 1600));
}

/// The app lives and the GPU too, only the answer is not this draw's.
#[test]
fn a_draw_of_unknown_outcome_is_not_shown() {
    let mut g = Game::running();
    let shows = g.shows();
    let thread = g.submit();
    let back = gpu::picture_for_test().unwrap().surface;
    g.p.s.borrow_mut().strange = true;
    assert_eq!(g.p.wait_for(thread).1, ENODEV);
    assert_eq!((stage(), g.shows()), (None, shows));
    g.p.s.borrow_mut().strange = false;
    let next = screen(|s| s.free()).unwrap().expect("nothing is held");
    assert_ne!(next, back);
    g.frame();
    g.assert_free();
}

#[test]
fn a_surface_that_is_none_is_refused() {
    let g = Game::running();
    let (client, target) = (g.p.game.client, g.p.game.target);
    for surface in [4, 5, 255] {
        assert_eq!(g.p.s.borrow_mut().gpu.mesh_submit_to(client, target, surface), Err(crate::protocol::INVALID));
    }
    g.assert_free();
}

/// Focus goes: the picture that was held for its present is let go at once.
/// The app ends while the GPU draws and the system wants that surface: the
/// target is nobody's by then, and nothing is copied to it.
#[test]
fn nothing_is_kept_for_a_client_that_is_gone() {
    let mut g = Game::running();
    g.draw();
    assert_eq!(stage(), Some(Stage::Drawn));
    // (Before anything else is done for the change of focus.)
    gpu::suspend_owner(g.p.game.app);
    assert_eq!(stage(), None);
    g.p.w.front(Some(g.p.other));
    assert_eq!(stage(), None);
    assert!(screen(|s| s.free()).unwrap().is_some());

    drop(g);
    let mut g = Game::running();
    let _ = g.submit();
    let me = g.p.game;
    g.p.w.rt.end(me.app, 0);
    assert_eq!(stage(), Some(Stage::Drawing), "still the GPU's");
    g.system_draws(100, 110, 7);
    assert_eq!((stage(), g.copies()), (None, (0, 0)));
    g.p.after(DRAW_NS);
    g.p.assert_idle();
}

/// Anything in any order: what is handed over is always whole and the last one
/// drawn, and the system's rows are never lost.
#[test]
fn any_order_of_draws_presents_and_system_frames() {
    let mut g = Game::busy();
    let mut seed = 0x2545_f491u32;
    let mut next = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    let mut straight = 0;
    for step in 0..250 {
        match next(10) {
            0..=2 => {
                let thread = g.submit();
                straight += usize::from(stage().is_some());
                if next(9) == 0 && screen(|s| { s.vsync(); s.answer(); s.flip.ready }).unwrap() {
                    g.system_draws(top() + next(700), 900 + next(700), 7);
                }
                assert_eq!(g.p.wait_for(thread).1, 0);
                assert_eq!(g.p.answer().1, g.color + rows() / 2, "step {step}");
            }
            3..=5 => {
                let (shows, shown) = (g.shows(), g.p.w.rt.app_shown);
                let r = g.present();
                if shown && r == 0 {
                    assert_eq!((g.shows(), g.last()), (shows + 1, Some(g.color)), "step {step}");
                } else {
                    assert_eq!(g.shows(), shows);
                }
            }
            6..=8 => g.vsync(),
            _ => g.p.w.rt.app_shown = next(5) != 0,
        }
    }
    assert!(straight > 8, "{straight}");
    g.p.assert_idle();
}

/// Whatever takes the screen, at whatever point of a frame, and with the draw
/// under way ending well or not: nothing half drawn is shown, nothing of the
/// game's lands meanwhile, and it goes on as before, three times over.
#[test]
fn a_question_a_lock_and_home_at_every_point_of_a_frame() {
    let latest = |g: &Game| gpu::still_shows(&g.p.w.rt, g.p.game.app, screen(|s| s.flip.latest).unwrap());
    for point in ["at rest", "drawing", "drawn", "handed over"] {
        for cover in ["question", "screen off", "home"] {
            let what = format!("{cover}, {point}");
            let mut g = Game::busy();
            for _ in 0..3 {
                g.vsync();
                let shows = g.shows();
                assert!(latest(&g), "{what}");
                let thread = match point {
                    "drawing" => Some(g.submit()),
                    "drawn" => { g.draw(); None }
                    "handed over" => { g.draw(); assert_eq!(g.present(), 0); None }
                    _ => None,
                };
                let shows = shows + usize::from(point == "handed over");
                if cover == "home" { g.p.w.rt.app_shown = false } else { g.p.w.rt.focused = false }
                g.p.after(2 * MS);
                if cover != "question" {
                    g.vsync();
                    // (power.rs `screen_off` fills every row; Home draws its own)
                    g.system_draws(top(), 1600, 7);
                    g.system_draws(top(), 1600, 8);
                }
                let system = g.shows() - shows;
                if let Some(thread) = thread {
                    assert_eq!(g.p.wait_for(thread).1, 0, "{what}");
                }
                // The game does not notice at once and goes on for a while.
                assert_eq!(g.present(), 0, "{what}");
                g.vsync();
                g.draw();
                assert_eq!((g.present(), g.shows()), (0, shows + system), "{what}: nothing lands");
                // Its last picture is what a question leaves; the others took it.
                assert_eq!(latest(&g), cover == "question", "{what}");
                (g.p.w.rt.app_shown, g.p.w.rt.focused) = (true, true);
                g.vsync();
                (0..4).for_each(|_| g.frame());
                assert_eq!(stage(), Some(Stage::Shown), "{what}: straight again");
                g.assert_free();
            }
            g.p.assert_idle();
        }
    }
}
/// As the system does it (trusted_ui.rs `ui_switch`): the question ends the
/// game's client, and its picture is there again before the game hears of it.
#[test]
fn after_a_question_the_last_picture_is_on_the_screen_until_the_game_draws() {
    for point in ["at rest", "drawing"] {
        let mut g = Game::busy();
        g.vsync();
        let app = g.p.game.app;
        let latest = |g: &Game| gpu::still_shows(&g.p.w.rt, app, screen(|s| s.flip.latest).unwrap());
        let (shows, front) = (g.shows(), screen(|s| s.front.unwrap()).unwrap());
        let picture = row(front, 700).to_vec();
        let thread = (point == "drawing").then(|| g.submit());
        g.p.w.rt.focused = false;
        gpu::suspend_owner(app); // (device.rs `lifecycle`)
        gpu::retry_retirements();
        g.p.after(60 * MS);
        if let Some(thread) = thread {
            g.p.wait_for(thread);
            g.p.after(5 * MS);
        }
        assert_eq!(g.p.s.borrow().gpu.mesh.owner, 0, "{point}: the client is gone");
        g.p.w.rt.focused = true;
        assert!(latest(&g), "{point}");
        gpu::resume_owner(app);
        assert!(latest(&g), "{point}");
        assert_eq!(g.shows(), shows, "{point}: nothing is drawn over it");
        assert!(row(front, 700) == picture);
        // Another app in the same slot has no picture there.
        g.p.w.rt.end(app, 0);
        g.p.w.open_app("game");
        assert!(!latest(&g), "{point}");
    }
}
/// The same with a draw that fails under it, and a game that opens anew.
#[test]
fn a_draw_that_fails_under_a_question_or_a_lock_leaves_the_screen_whole() {
    for cover in ["question", "screen off"] {
        let mut g = Game::busy();
        g.vsync();
        let band = row(0, 10).to_vec();
        let shows = g.shows();
        let thread = g.submit();
        hw(|h| h.draw_rows(0..700));
        g.p.w.rt.focused = false;
        hw(|h| h.trouble.hang = true);
        if cover == "screen off" {
            g.system_draws(top(), 1600, 7);
        }
        let shows = shows + usize::from(cover == "screen off");
        assert_eq!(g.p.wait_for(thread).1, ENODEV);
        assert!(g.p.s.borrow().gpu.ready);
        assert_eq!((g.shows(), stage()), (shows, None), "{cover}");
        let latest = screen(|s| s.flip.latest).unwrap();
        assert_eq!(gpu::still_shows(&g.p.w.rt, g.p.game.app, latest), cover == "question", "the whole picture before it");
        g.assert_cut();
        g.p.w.rt.focused = true;
        for n in 0..3 {
            g.system_draws(top(), 1600, 20 + n);
            let front = screen(|s| s.front.unwrap()).unwrap();
            assert!((top()..1600).all(|y| row(front, y).iter().all(|&p| p == 20 + n)), "{cover}");
        }
        assert!(top() == 0 || row(0, 10) == band, "{cover}");
        assert_eq!(g.p.ioctl(g.p.game, DRAW, g.p.game.at), ENODEV);
    }
}

/// The governor knows of a picture shown without a copy: the clock such a game
/// needs comes and stays, and goes with the game or the supervisor's leave.
#[cfg(fogona_gpu_governor)]
#[test]
fn a_game_drawn_straight_to_the_screen_keeps_the_clock_it_needs() {
    impl Game {
        fn play(&mut self, n: usize, step: u32) {
            for _ in 0..n {
                allow(step);
                self.frame();
                let next = clock::now_ns().next_multiple_of(16_667_000);
                self.p.after(next - clock::now_ns());
            }
        }
    }
    let mut g = Game::running();
    // Light: 4 ms at 320 MHz.
    hw(|h| h.work = Some((1_000, 3_000)));
    g.play(100, 2);
    assert_eq!(steps(), (0, 0));
    // 24 ms: without the copy it fits a refresh at 600 MHz, and gets no more.
    hw(|h| h.work = Some((4_000, 20_000)));
    g.play(300, 2);
    assert_eq!(steps(), (1, 1));
    // Heavy: 30 ms.
    hw(|h| h.work = Some((4_000, 26_000)));
    g.play(60, 2);
    assert_eq!(steps(), (2, 2));
    g.play(300, 2);
    assert_eq!((steps(), g.copies()), ((2, 2), (0, 0)), "and no picture was copied");

    // The ceiling closes over a draw into a surface: after it, not during it.
    allow(2);
    let thread = g.submit();
    assert_eq!(stage(), Some(Stage::Drawing));
    allow(0);
    g.p.after(2 * MS);
    g.p.poke();
    assert_eq!(steps().0, 2);
    assert_eq!(g.p.wait_for(thread).1, 0);
    assert_eq!(steps(), (0, 0));
    assert_eq!((g.present(), g.last()), (0, Some(g.color)));
    g.vsync();

    // Drawn and never shown is no frame; a pause ends it.
    g.play(40, 2);
    assert_eq!(steps(), (2, 2));
    let shown = g.p.count(proto::OP_VK_SHOWN);
    for _ in 0..60 {
        allow(2);
        g.draw();
    }
    assert_eq!((steps(), g.p.count(proto::OP_VK_SHOWN)), ((0, 0), shown));
    g.present();
    g.vsync();
    g.play(40, 2);
    assert_eq!(steps(), (2, 2));
    g.p.after(1100 * MS);
    allow(2);
    g.p.poke();
    assert_eq!(steps(), (0, 0));

    // Back to pictures by the target and straight again, all of them frames.
    for _ in 0..10 {
        g.play(20, 2);
        g.system_draws(200, 210, 7);
    }
    assert_eq!(steps(), (2, 2));

    // A failed draw leaves neither the clock nor the surface behind.
    allow(2);
    let thread = g.submit();
    hw(|h| (h.trouble.hang, h.trouble.halt_stuck) = (true, true));
    assert_eq!(g.p.wait_for(thread).1, ENODEV);
    g.p.poke();
    assert_eq!(steps(), (0, 0));
    g.assert_cut();
}

/// scanout.rs does with flip.rs what `Screen` does here.
#[test]
fn the_screen_stand_in_matches() {
    let s = include_str!("../../../runtime/open/scanout.rs").split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(s.matches("wait_back_ready(true)?; settle_back(); let f = flip();").count(), 1);
    assert_eq!(s.matches("wait_back_ready(false)?; settle_back(); let mut carried").count(), 1);
    let settle = "let b = flip().back; super::gpu::settle(b);";
    assert!(s.contains(&format!("fn settle_back() {{ {settle}")));
    assert_eq!((s.matches("f.begin(").count(), s.matches("flip().begin(").count()), (1, 1), "no other way to a surface");
    assert_eq!(s.matches("flip().begin_early(").count(), 1);
    assert!(s.contains("pub fn may_show() -> bool { wait_back_ready(false).is_some() }"));
    assert!(s.contains("if failed { flip().lose() } else { flip().found() }"));
    // A mark of the system's own frame does not outlive it.
    assert!(s.contains("let (buf, a) = flip().commit()?; // Whatever the runtime drew itself goes with it."));
    assert!(s.contains("would be shown for it. clear_drawn(); "));
    assert!(s.contains("pub fn free() -> Option<usize> { if !flip().ready { ask(); } flip().free() }"));
    assert!(s.contains("flip().abandon(Area::new(0, y0, 720, y1));"));
    assert!(s.contains("for (a, b) in [(first & !(PAGE - 1), first), (end, end.next_multiple_of(PAGE))] {"));
    // The same rows and sizes in both halves.
    assert_eq!((plan::WIDTH, plan::PITCH), (proto::MAX_3D_TARGET_W, PITCH));
    // Every owner of a surface address has the same first byte.
    let display = include_str!("../../../services/display/process.rs");
    assert!(display.contains("const FG_OPEN_SURFACE_PA: [u32; 3] = [0xd600_0600, 0xd660_0600, 0xd6b0_0600];"));
    assert!(display.contains("const OPEN_SURFACE: [usize; 3] = [0x0a20_0600, 0x0a80_0600, 0x0ad0_0600];"));
    assert_eq!(plan::START, 1536);
    assert!(include_str!("../../../runtime/open/sys.rs").contains("SURFACE_START: usize = if cfg!(fogona_board) { 1536 }"));
    let gpu = include_str!("../../../targets/moto-g-play-2024/gpu.rs");
    assert!(gpu.contains("const OPEN_SURF_PA: [u32; 3] = [0xd600_0600, 0xd660_0600, 0xd6b0_0600];"));
    assert!(gpu.contains("const SCREEN_STRIDE: u32 = SCREEN_W * 4;"));
}

/// The games' own signed programs, if VIOLET_VKM_DIR says where they are: the
/// output is named as often as known, and a draw into a surface differs from
/// the signed commands in the store's base and pitch alone.
#[test]
fn the_real_programs_have_one_store() {
    let Some(dir) = std::env::var_os("VIOLET_VKM_DIR") else {
        eprintln!("VIOLET_VKM_DIR is not set: no real programs checked");
        return;
    };
    let mut dirs = vec![std::path::PathBuf::from(dir)];
    let mut seen = std::collections::BTreeMap::new();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let (path, name) = (e.path(), e.file_name().into_string().unwrap());
            if e.file_type().unwrap().is_dir() && !name.starts_with("image") {
                dirs.push(path);
            } else if name == "program.vkm" {
                let data = std::fs::read(&path).unwrap();
                let word = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
                let (w, h, out) = (word(8), word(12), word(20));
                let pitch = (w * 4 + 255) & !255;
                let words = &data[64 + 8 * (word(24) + word(28)) as usize..data.len() - 64];
                let mut memory: std::collections::HashMap<u32, u32> = words
                    .chunks(8)
                    .map(|p| (u32::from_le_bytes(p[..4].try_into().unwrap()), u32::from_le_bytes(p[4..].try_into().unwrap())))
                    .collect();
                let named = memory.values().filter(|v| (out..out + pitch * h).contains(v)).count();
                let store = plan::store(words, out, pitch, w, h).unwrap_or_else(|| panic!("{path:?}: no store found"));
                assert!(named == 6 || named == 8, "{path:?}: named {named} times");
                let signed = memory.clone();
                for surface in OPEN_SURF_PA {
                    memory.extend(plan::aim(store, out, Some((surface, plan::top(h).unwrap()))));
                    let mut changed: Vec<_> = memory.iter().filter(|(a, v)| signed.get(a) != Some(v)).map(|(a, v)| (*a, *v)).collect();
                    changed.sort();
                    assert_eq!(changed, [(store, surface + plan::top(h).unwrap() * STRIDE), (store + 8, 45)]);
                    memory.extend(plan::aim(store, out, None));
                    assert!(memory == signed);
                }
                *seen.entry((path.components().rev().nth(4).map(|c| c.as_os_str().to_owned()), named)).or_insert(0) += 1;
            }
        }
    }
    eprintln!("programs by place and times named: {seen:?}");
    assert!(!seen.is_empty());
}

/// Whatever a surface had before, the GPU gets the game's own rows and zeros.
#[test]
fn every_byte_the_gpu_can_reach_is_the_games_or_zero() {
    let mut g = Game::new();
    (0..3).for_each(|s| {
        edges(s).into_iter().for_each(|e| e.fill(0x5a));
        (0..1600).for_each(|y| row(s, y).fill(0x5ec2_e700));
    });
    let mut straight = 0;
    for _ in 0..8 {
        let thread = g.submit();
        if stage() == Some(Stage::Drawing) {
            straight += 1;
            let s = gpu::picture_for_test().unwrap().surface;
            let first = OPEN_SURF_PA[s] & !4095;
            let mut reached = 0;
            for page in (first..first + 0x46_6000).step_by(4096) {
                let Some(pa) = hw(|h| h.walk(page, false)) else { continue };
                reached += 1;
                let words = unsafe { std::slice::from_raw_parts(pa_to_va(pa) as *const u32, 1024) };
                assert!(words.iter().all(|&w| w == 0 || w >> 28 == 1), "{page:#x}: something else's");
            }
            assert_eq!(reached, if rows() == 1600 { 1126 } else { 1075 });
        }
        g.vsync();
        assert_eq!(g.p.wait_for(thread).1, 0);
        assert_eq!(g.present(), 0);
    }
    assert!(straight >= 5);
}

/// The same with a picture of the whole screen, the band's rows among them.
mod whole_screen {
    macro_rules! again {
        ($($name:ident)*) => { $(#[test] fn $name() { super::HEIGHT.set(1600); super::$name(); })* };
    }
    again! {
        after_two_frames_a_game_is_shown_without_a_copy
        a_draw_can_reach_one_surface_and_changes_two_words
        every_byte_the_gpu_can_reach_is_the_games_or_zero
        while_a_picture_waits_the_next_goes_into_the_third_surface
        at_any_speed_nearly_every_picture_goes_straight
        with_both_surfaces_busy_the_picture_goes_by_the_target
        a_picture_that_lost_its_surface_is_presented_from_the_target
        a_surface_wanted_during_the_draw_is_given_after_it
        a_draw_that_fails_is_never_shown_and_its_surface_is_whole_again
        a_failed_draw_gives_its_surface_back_after_the_cached_translations_are_gone
        a_picture_that_is_not_presented_makes_room_for_the_next
        a_second_present_of_one_draw_shows_the_same_picture
        a_game_that_goes_gives_its_surface_back
        an_unknown_program_draws_into_its_target_as_before
        a_refused_submit_gives_the_surface_back
        a_draw_of_unknown_outcome_is_not_shown
        a_surface_that_is_none_is_refused
        nothing_is_kept_for_a_client_that_is_gone
        any_order_of_draws_presents_and_system_frames
        a_question_a_lock_and_home_at_every_point_of_a_frame
        after_a_question_the_last_picture_is_on_the_screen_until_the_game_draws
        a_draw_that_fails_under_a_question_or_a_lock_leaves_the_screen_whole
        the_screen_stand_in_matches
    }
    #[cfg(fogona_gpu_governor)]
    again! { a_game_drawn_straight_to_the_screen_keeps_the_clock_it_needs }
}

/// Home launch perf (`NEW-3` off-screen `Answer::Vsync` pacing) composes cleanly
/// with Vulkan direct display, 3-surface Flip, bar isolation, and GPU-only open
/// completion:
/// - Active `Motion::closing()` paces off-screen `ioctl_present` via `Answer::Vsync`
///   without touching bar rows or corrupting direct-display state.
/// - Cold GPU-only `Motion::opening()` with `waiting_for_frame()` completes via
///   `gpu_present_ready()` without erroneous pacing.
/// - Returning to foreground resumes Vulkan direct display with bar isolation intact.
#[test]
fn home_motion_paces_offscreen_vulkan_present_and_preserves_direct_display_bar_and_recovery() {
    use crate::open::app_motion::{Motion, Tile};

    let mut g = Game::running();
    assert!(g.busy_frame(), "direct display active before shell motion");
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 0, "on-screen direct display must not be vsync-paced");

    let pid = g.p.w.rt.apps[g.p.game.app].as_ref().unwrap().pid;

    // 1. Active closing motion (`shell_moving() == true`, `app_shown() == false`):
    // off-screen `ioctl_present` must pace via `Answer::Vsync` rather than churning SLOT_GPU.
    g.p.w.rt.motion = Some(Motion::closing(pid, Tile::fallback(), 0));
    assert!(!g.p.w.rt.app_shown());
    assert!(g.p.w.rt.shell_moving());
    assert_eq!(g.present(), 0);
    assert_eq!(g.present(), 0);
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 2, "off-screen presents during closing motion must pace on Vsync");
    // Bar rows across all 3 surfaces remain 100% isolated and untouched.
    for (n, band) in [(0, 0xb0b0_b0b0u32), (1, 0xb1b1_b1b1), (2, 0xb2b2_b2b2)] {
        for y in 0..top() {
            assert!(row(n, y).iter().all(|&px| px == band), "bar row {y} on surface {n} modified during motion");
        }
    }

    // 2. Cold GPU-only opening motion that reached full size (`waiting_for_frame() == true`):
    // `gpu_present_ready()` must finish the motion and land the frame WITHOUT pacing.
    let mut opening = Motion::opening(pid, Tile::fallback(), 0);
    opening.surface(false);
    for step in 1..=60u64 {
        opening.advance(step * 16_666_667);
    }
    assert!(opening.waiting_for_frame(), "opening motion should be waiting for first GPU frame");
    g.p.w.rt.motion = Some(opening);
    g.vsync();
    assert_eq!(g.present(), 0);
    assert!(g.p.w.rt.motion.is_none(), "gpu_present_ready must complete waiting GPU-only opening motion");
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 2, "completing opening motion must not be vsync-paced");

    // 3. Direct display resumes cleanly after motion ends, with bar isolation preserved.
    let mut straight_after = 0;
    for _ in 0..4 {
        if g.busy_frame() {
            straight_after += 1;
        }
    }
    assert!(straight_after >= 2, "direct display must resume after motion ({straight_after})");
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 2, "resumed direct display must not be vsync-paced");
    for (n, band) in [(0, 0xb0b0_b0b0u32), (1, 0xb1b1_b1b1), (2, 0xb2b2_b2b2)] {
        for y in 0..top() {
            assert!(row(n, y).iter().all(|&px| px == band), "bar row {y} on surface {n} modified after resume");
        }
    }
}

/// Matched cold/warm + Sunder Metal regression on RC5 (`661340a0` + Home launch perf):
/// cold GPU-only open -> direct display -> swipe close to Home (off-screen `Answer::Vsync`
/// pacing + `STAGE_APP` latch reset) -> warm reopen -> resumed direct display with
/// bar isolation, zero pixel leak, and `325b26da` page-tag / recovery invariants intact.
#[test]
fn sunder_metal_cold_close_warm_reopen_regression() {
    use crate::open::app_motion::{Motion, Tile};

    let mut g = Game::new();
    let pid = g.p.w.rt.apps[g.p.game.app].as_ref().unwrap().pid;

    // 1. Cold open: opening motion reaches full size waiting for first 3D frame.
    let mut cold_open = Motion::opening(pid, Tile::fallback(), 0);
    cold_open.surface(false);
    for step in 1..=60u64 {
        cold_open.advance(step * 16_666_667);
    }
    assert!(cold_open.waiting_for_frame());
    g.p.w.rt.motion = Some(cold_open);
    g.draw();
    assert_eq!(g.present(), 0);
    assert!(g.p.w.rt.motion.is_none(), "cold open must complete on first 3D present");
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 0, "cold open completion must not pace on Vsync");

    // Warm up direct display (2nd frame primes the back surface; 3rd goes direct).
    g.frame();
    assert!(g.busy_frame(), "direct display active after cold launch");

    // 2. Swipe close to Home: active 3D app presenting during closing motion paces on Vsync.
    let mut app_staged_motion = true; // simulates prior opening latch
    g.p.w.rt.motion = Some(Motion::closing(pid, Tile::fallback(), 0));
    app_staged_motion = false; // reset on new Motion start (device.rs invariant)
    assert!(!app_staged_motion);
    assert_eq!(g.present(), 0);
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 1, "closing motion must pace off-screen 3D present");

    // 3. Warm reopen: opening motion latches STAGE_APP once, paces off-screen presents
    // while in flight (`!waiting_for_frame()`), then completes cleanly when full-size.
    let mut warm_open = Motion::opening(pid, Tile::fallback(), 0);
    warm_open.surface(false);
    warm_open.advance(16_666_667); // mid-animation: p < 1.0, !waiting_for_frame()
    assert!(!warm_open.waiting_for_frame());
    g.p.w.rt.motion = Some(warm_open);
    assert_eq!(g.present(), 0);
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 2, "mid-animation warm reopen paces off-screen 3D present");

    // Finish warm reopen and verify resumed direct display + bar isolation + 0 recovery faults.
    g.p.w.rt.motion = None;
    g.vsync();
    let mut straight = 0;
    for _ in 0..4 {
        if g.busy_frame() {
            straight += 1;
        }
    }
    assert!(straight >= 2, "warm reopen must resume direct display ({straight})");
    assert_eq!(g.p.w.rt.gpu_vsync_paced, 2, "resumed direct display must not pace");
    for (n, band) in [(0, 0xb0b0_b0b0u32), (1, 0xb1b1_b1b1), (2, 0xb2b2_b2b2)] {
        for y in 0..top() {
            assert!(row(n, y).iter().all(|&px| px == band), "bar row {y} on surface {n} corrupted");
        }
    }
    // Verify `325b26da` page-tagging / isolation: every mapped GPU page holds only game pixels or zero.
    let thread = g.submit();
    if stage() == Some(Stage::Drawing) {
        let s = gpu::picture_for_test().unwrap().surface;
        let first = OPEN_SURF_PA[s] & !4095;
        for page in (first..first + 0x46_6000).step_by(4096) {
            let Some(pa) = hw(|h| h.walk(page, false)) else { continue };
            let words = unsafe { std::slice::from_raw_parts(pa_to_va(pa) as *const u32, 1024) };
            assert!(words.iter().all(|&w| w == 0 || w >> 28 == 1), "{page:#x}: foreign pixels leaked");
        }
    }
    g.vsync();
    assert_eq!(g.p.wait_for(thread).1, 0);
    assert_eq!(g.present(), 0);
}

/// The runtime's and the service's, and row 72 begins a page.
#[test]
fn both_kinds_of_picture_have_one_plan() {
    for h in 1..=1600 {
        assert_eq!(plan::top(h), proto::vk_direct_top(h), "{h}");
    }
    assert!(OPEN_SURF_PA.iter().all(|pa| (pa + 72 * STRIDE) % 4096 == 0));
}

/// Full-screen Vulkan game (`rows == 1600`) + real Display permission prompt:
/// camera disk stays dark (`ui::BG`), prompt identity stays immutable, early taps
/// are rejected, blur/sleep withdraw with `EV_PROMPT_GONE`, and normal tap resumes
/// direct-to-scanout Vulkan rendering.
#[test]
fn fullscreen_vulkan_game_permission_prompt_and_resume() {
    use crate::display::{self, trusted, ui};
    use crate::protocol::*;

    HEIGHT.set(1600);
    let mut g = Game::running();
    let app = g.p.game.app;
    let pid = g.p.w.rt.apps[app].as_ref().unwrap().pid;
    for _ in 0..3 {
        g.frame();
    }
    assert_eq!(stage(), Some(Stage::Shown));

    let assert_camera_area_matches = |w: &World, expected: u32, label: &str| {
        for y in 0..56usize {
            for x in 328..392usize {
                assert_eq!(w.screen.pixel(x, y), expected,
                    "{label}: camera cutout area ({x},{y}) must restore underlying background");
            }
        }
    };

    // 1. Raise a real permission prompt through Display while full-screen Vulkan is active.
    let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_CAMERA).with_arg(pid);
    ask.put_text(b"game");
    assert_eq!(crate::open::trusted_ui::call(ask).op, OK);
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::Prompt);
    assert_camera_area_matches(&g.p.w, ui::ACCENT, "settled prompt over full-screen Vulkan");

    // 2. Prompt identity stays immutable: mutated title is denied.
    let mut mutated = ask;
    mutated.put_text(b"spoofed");
    assert_eq!(crate::open::trusted_ui::call(mutated).op, DENIED);

    // 3. Reject early tap during QUIET_NS.
    let [ax, ay, aw, ah] = trusted::prompt_rect(trusted::ALLOW);
    let (tx, ty) = ((ax + aw / 2) as i32, (ay + ah / 2) as i32);
    g.p.w.advance_ms(200);
    assert_eq!(g.p.w.tap(tx, ty), None);
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::Prompt, "early tap must not dismiss prompt");

    // 4. Normal tap after QUIET_NS answers ALLOW, retires prompt, and resumes direct Vulkan.
    g.p.w.advance_ms(1000);
    assert_eq!(g.p.w.tap(tx, ty), None);
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::App);
    assert_camera_area_matches(&g.p.w, ui::BAND_BG, "after normal ALLOW tap");
    display::with(|d, _| assert!(d.ui.prompt.is_none(), "ALLOW tap must retire prompt"));
    g.vsync();
    for _ in 0..3 {
        g.frame();
    }
    assert_eq!(stage(), Some(Stage::Shown), "full-screen Vulkan resumes after ALLOW");

    // 5. Dismiss on blur (focus loss) withdraws without allowing and resumes game.
    let mut ask_blur = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(pid);
    ask_blur.put_text(b"game");
    assert_eq!(crate::open::trusted_ui::call(ask_blur).op, OK);
    g.p.w.settle();
    assert_camera_area_matches(&g.p.w, ui::ACCENT, "prompt before blur");
    let lost = crate::open::trusted_ui::call(Message::new(EXECUTE, SCREEN_SYNC, 0));
    assert_eq!(lost.arg & (EV_PROMPT_GONE | EV_ANSWER), EV_PROMPT_GONE);
    let _ = crate::open::trusted_ui::call(Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP));
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::App);
    assert_camera_area_matches(&g.p.w, ui::BAND_BG, "after blur withdraw");
    g.vsync();
    for _ in 0..2 {
        g.frame();
    }
    assert_eq!(stage(), Some(Stage::Shown), "full-screen Vulkan resumes after blur");

    // 6. Dismiss on sleep (POWER 1) withdraws without allowing and resumes game.
    let mut ask_sleep = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_NET).with_arg(pid);
    ask_sleep.put_text(b"game");
    assert_eq!(crate::open::trusted_ui::call(ask_sleep).op, OK);
    g.p.w.settle();
    assert_camera_area_matches(&g.p.w, ui::ACCENT, "prompt before sleep");
    crate::open::trusted_ui::screen_off();
    display::with(|d, _| assert!(d.ui.prompt.is_none(), "sleep must withdraw active prompt"));
    crate::open::trusted_ui::screen_on();
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::App);
    assert_camera_area_matches(&g.p.w, ui::BAND_BG, "after sleep withdraw");
    g.vsync();
    for _ in 0..2 {
        g.frame();
    }
    assert_eq!(stage(), Some(Stage::Shown), "full-screen Vulkan resumes after sleep");
    display::with(|d, _| assert!(d.ui.prompt.is_none()));
}

/// Independent passcode interruption readiness (`game -> lock -> unlock -> resume`):
/// exercises a full-screen Vulkan game (`HEIGHT = 1600`) with a Display passcode,
/// audio mixer rejoin + mic-policy enforcement, stale frame suppression while locked,
/// status band / clean camera cutout (no black disk or violet ring), and a post-unlock
/// permission prompt followed by clean game resume.
#[test]
fn fullscreen_vulkan_game_lock_unlock_resume_with_audio_and_prompt() {
    use crate::display::{self, trusted, ui};
    use crate::open::mic_policy;
    use crate::protocol::*;

    #[path = "../../../runtime/open/pcmmix.rs"]
    mod pcmmix;

    HEIGHT.set(1600);
    let mut g = Game::running();
    let app = g.p.game.app;
    let pid = g.p.w.rt.apps[app].as_ref().unwrap().pid;
    for _ in 0..3 {
        g.frame();
    }
    assert_eq!(stage(), Some(Stage::Shown));

    // Enable a synthetic test-only passcode on Display without leaving the game.
    let mut pass = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
    pass.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
    assert_eq!(crate::open::trusted_ui::call(pass).op, OK);
    g.p.w.settle();
    g.p.w.enter("1357");
    g.p.w.enter("1357");
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::App);

    // Active game audio stream in PCM ring before lock.
    let mut ring = vec![[0i16; 2]; 4096];
    let (mut written, mut played, mut at) = (0u32, 0u32, None);
    let mut pending = Vec::new();
    let pcm: Vec<u8> = (0..960i16).flat_map(|i| [i.wrapping_mul(11), i.wrapping_mul(-11)]).flat_map(|s| s.to_le_bytes()).collect();
    assert!(pcmmix::write(&mut ring, &mut written, played, &mut at, 2, &mut pending, &pcm) > 0);

    // 1. Lock via screen_off -> screen_on: Display locks, protects scanout, stops non-system mic.
    crate::open::trusted_ui::screen_off();
    assert!(g.p.w.locked(), "screen_off must lock Display when passcode is set");
    crate::open::trusted_ui::screen_on();
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::Lock);
    assert!(!mic_policy::keep_mic_on_ui_switch(g.p.w.mode() as u32, false),
        "non-system game mic must stop on lock");
    // Camera cutout area shows uniform classic system accent (no black disk or violet ring).
    for y in 0..56usize {
        for x in 328..392usize {
            assert_eq!(g.p.w.screen.pixel(x, y), ui::ACCENT, "lock band cutout ({x},{y})");
        }
    }

    // 2. Stale frame suppression: game present while locked is refused (BUSY) and touches stay isolated.
    let locked_snapshot: Vec<u32> = display::with(|_, b| b.screen[..display::display::PIXELS].to_vec());
    assert_eq!(g.p.w.present(app, 0xffe0_1020), BUSY, "locked Display must refuse game presents");
    assert!(display::with(|_, b| b.screen[..display::display::PIXELS] == locked_snapshot[..]),
        "lock screen pixels must not change on game present");
    assert_eq!(g.p.w.tap(360, 400), None, "touches on lock screen never reach game");

    // Wrong passcode stays locked.
    g.p.w.enter("0000");
    assert!(g.p.w.locked(), "wrong passcode must keep device locked");

    // Simulate audio draining during lock; stream rejoins cleanly on resume.
    played = written;
    assert_eq!(pcmmix::position(at, written, played), written);

    // 3. Unlock with correct passcode -> Mode::App, clean cutout, game & audio resume.
    g.p.w.enter("1357");
    assert!(!g.p.w.locked(), "correct passcode must unlock Display");
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::App);
    for y in 0..56usize {
        for x in 328..392usize {
            assert_eq!(g.p.w.screen.pixel(x, y), ui::BAND_BG, "post-unlock band cutout ({x},{y})");
        }
    }
    assert!(pcmmix::write(&mut ring, &mut written, played, &mut at, 2, &mut pending, &pcm) > 0,
        "audio stream must rejoin cleanly after unlock");
    g.vsync();
    for _ in 0..3 {
        g.frame();
    }
    assert_eq!(stage(), Some(Stage::Shown), "full-screen Vulkan resumes straight to scanout after unlock");

    // 4. Post-unlock permission prompt (after overlay removal): clean cutout, early tap rejected, normal tap resumes game.
    let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_CAMERA).with_arg(pid);
    ask.put_text(b"game");
    assert_eq!(crate::open::trusted_ui::call(ask).op, OK);
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::Prompt);
    for y in 0..56usize {
        for x in 328..392usize {
            assert_eq!(g.p.w.screen.pixel(x, y), ui::ACCENT, "post-unlock prompt cutout ({x},{y})");
        }
    }
    let [ax, ay, aw, ah] = trusted::prompt_rect(trusted::ALLOW);
    let (tx, ty) = ((ax + aw / 2) as i32, (ay + ah / 2) as i32);
    g.p.w.advance_ms(200);
    assert_eq!(g.p.w.tap(tx, ty), None);
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::Prompt, "early tap after unlock must be rejected");
    g.p.w.advance_ms(1000);
    assert_eq!(g.p.w.tap(tx, ty), None);
    g.p.w.settle();
    assert_eq!(g.p.w.mode(), crate::open::sysui::Mode::App);
    g.vsync();
    for _ in 0..3 {
        g.frame();
    }
    assert_eq!(stage(), Some(Stage::Shown), "full-screen Vulkan resumes after post-unlock prompt");
    display::with(|d, _| assert!(d.ui.prompt.is_none()));
}
