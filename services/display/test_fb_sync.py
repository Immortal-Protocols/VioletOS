"""Host test of how Display brings its other print buffer up to date.

process.rs does not build for a host. This takes the text of the functions that
copy between the two buffers out of it and runs it as it is, with the shipped
scene.rs and planes.rs. Only the buffers, the GPU service and the panel's flips
are fakes."""
from pathlib import Path
import subprocess, sys, tempfile, unittest
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
from run_unit_tests import resolve_rustc


def block(start):
    """The item of process.rs that starts with `start`, to its closing brace."""
    text = (ROOT / 'services/display/process.rs').read_text()
    assert text.count(start) == 1, (start, text.count(start))
    a = text.index(start)
    end = text.index('{', a) + 1
    depth = 1
    while depth:
        depth += {'{': 1, '}': -1}.get(text[end], 0)
        end += 1
    return text[a:end]


SOURCE = r'''
#![allow(dead_code, unused)]
#[path = "ROOT/system/compositor/scene.rs"]
mod scene;
#[path = "ROOT/system/compositor/planes.rs"]
mod planes;
mod trusted { pub const BAND_H: u32 = 72; }
use scene::{Damage, Rect, SCREEN, W};
use std::cell::Cell;
const PIXELS: usize = (W * scene::H) as usize;
const OK: u32 = 0;
const BUSY: u32 = 5;
const INVALID: u32 = 7;
const SLOT_GPU: usize = 0;
std::thread_local! {
    static FB: [usize; 2] = [0u32, 0].map(|v| Box::leak(vec![v; PIXELS].into_boxed_slice()).as_mut_ptr() as usize);
    /// What the GPU service answers, after how many more copies it does do.
    static GPU: Cell<(u32, u32)> = const { Cell::new((OK, 0)) };
    static CPU: Cell<u64> = const { Cell::new(0) };
}
struct Buffers;
static SCANOUT_BUFFERS: Buffers = Buffers;
impl core::ops::Index<usize> for Buffers {
    type Output = usize;
    fn index(&self, i: usize) -> &usize { FB.with(|f| if i == 0 { Box::leak(Box::new(f[0])) } else { Box::leak(Box::new(f[1])) }) }
}
fn fb(i: usize) -> &'static mut [u32] { unsafe { core::slice::from_raw_parts_mut(SCANOUT_BUFFERS[i] as *mut u32, PIXELS) } }
mod blit { pub fn fill(d: &mut [u32], v: u32) { d.fill(v) } pub fn copy(d: &mut [u32], s: &[u32]) { super::copied(d.len()); d.copy_from_slice(s) } }
fn copied(n: usize) { CPU.with(|c| c.set(c.get() + n as u64)) }
unsafe fn copy64(d: *mut u32, s: *const u32, n: usize) { copied(n); core::ptr::copy_nonoverlapping(s, d, n) }
struct Message { op: u32, key: u32, value: u32, arg: u32 }
impl Message {
    fn new(op: u32, key: u32, value: u32) -> Self { Message { op, key, value, arg: 0 } }
    fn with_arg(mut self, arg: u32) -> Self { self.arg = arg; self }
    fn call(self, _: usize) -> Message {
        assert_eq!((self.op, self.value), (0x10, 4));
        let (answer, first) = GPU.get();
        if answer != OK && first == 0 { return Message::new(answer, 0, 0) }
        GPU.set((answer, first.saturating_sub(1)));
        let (y, h, src) = ((self.arg >> 16) as usize, (self.arg & 0xffff) as usize, self.key as usize);
        let (a, b) = (y * W as usize, (y + h) * W as usize);
        fb(1 - src)[a..b].copy_from_slice(&fb(src)[a..b]);
        Message::new(OK, 0, 0)
    }
}
@ENUM@
struct Board {
    fb_front: usize, fb_back: usize, fb_pending: Option<(usize, u32, u32, u32)>, fb_dirty: bool,
    fb_stale: [Damage; 2], alpha_clean_h: [u32; 2], presync: Presync,
    zc_target: Option<(Rect, usize)>, zc_dma_want_h: u32, gpu_blits: u32, flip_done: bool,
}
impl Board {
    fn ensure_gpu_active(&mut self) -> bool { true }
    fn scanout_double_buffered(&self) -> bool { true }
    fn retire_fb_flip(&mut self, _: bool) -> bool {
        if !self.flip_done { return false }
        let Some((buf, ..)) = self.fb_pending.take() else { return false };
        (self.fb_front, self.fb_back) = (buf, 1 - buf);
        true
    }
@METHODS@
}
/// Two buffers alike but for what was just printed on the front one.
fn board(game: bool, printed: &[Rect]) -> Board {
    let mut b = Board {
        fb_front: 0, fb_back: 1, fb_pending: None, fb_dirty: false, fb_stale: [Damage::new(), Damage::new()],
        alpha_clean_h: [scene::H; 2], presync: Presync::No, zc_target: game.then_some((scene::SCREEN, 0)),
        zc_dma_want_h: 72, gpu_blits: 0, flip_done: true,
    };
    fb(0).fill(7);
    fb(1).fill(7);
    for r in printed {
        for y in r.y0..r.y1 { fb(0)[(y * W + r.x0) as usize..(y * W + r.x1) as usize].fill(9) }
        b.fb_stale[1].add(*r);
    }
    CPU.set(0);
    b
}
const HEADER: Rect = Rect { x0: 0, y0: 0, x1: W, y1: 72 };

#[test] fn while_the_gpu_draws_the_early_sync_copies_nothing_and_forgets_nothing() {
    let part = Rect::new(20, 16, 200, 48);
    for printed in [vec![HEADER], vec![Rect::new(0, 0, W, 24), Rect::new(0, 48, W, 72)]] {
        // The first copies may still be done, and the draw start between two.
        for first in 0..printed.len() as u32 {
            let mut b = board(true, &printed);
            GPU.set((BUSY, first));
            b.scanout_presync();
            assert_eq!(CPU.get(), 0, "no copy by the CPU");
            assert!(b.presync == Presync::No);
            // The commit's own sync must have the rows, by the CPU if need be.
            b.scanout_sync_back();
            assert!(CPU.get() > 0 && fb(0) == fb(1));
            assert!(b.fb_stale[1].rects().is_empty());
        }
    }
    // With the GPU free it is done early, as before.
    let mut b = board(true, &[HEADER]);
    GPU.set((OK, 0));
    b.scanout_presync();
    assert!((CPU.get(), b.gpu_blits) == (0, 1) && fb(0) == fb(1));
    // No GPU at all: waiting would not help.
    let mut b = board(true, &[HEADER]);
    GPU.set((INVALID, 0));
    b.scanout_presync();
    assert!(CPU.get() == 72 * W as u64 && fb(0) == fb(1));
    // Part of a row is never the GPU's: the few pixels are copied.
    let mut b = board(true, &[part]);
    GPU.set((BUSY, 0));
    b.scanout_presync();
    assert!(CPU.get() == part.area() && fb(0) == fb(1));
}

/// Without a layer of its own the game's rows are in the print buffers too. The
/// early sync is then not put off: a print narrower than the stale rows (the
/// permission prompt's box) would be lost under the next sync.
#[test] fn a_narrow_print_over_copied_rows_survives() {
    for answer in [OK, BUSY] {
        let mut b = board(false, &[SCREEN]);
        GPU.set((answer, 0));
        b.scanout_presync();
        assert!(fb(0) == fb(1) && b.fb_stale[1].rects().is_empty());
        let r = Rect::new(40, 520, 680, 1080);
        for y in r.y0..r.y1 { fb(1)[(y * W + r.x0) as usize..(y * W + r.x1) as usize].fill(5) }
        b.scanout_wrote(r);
        b.scanout_sync_back();
        assert_eq!(fb(1)[(800 * W + 360) as usize], 5, "GPU answered {answer}");
    }
}

/// Rows about to be written whole are not copied; the rest still is.
#[test] fn rewritten_rows_are_not_copied() {
    let below = Rect::new(600, 500, 720, 520);
    let mut b = board(true, &[HEADER, below]);
    b.zc_dma_want_h = 600;
    GPU.set((BUSY, 0));
    b.scanout_rewrites(HEADER);
    b.scanout_sync_back();
    assert_eq!(CPU.get(), below.area());
    fb(1)[..(72 * W) as usize].fill(9);
    b.scanout_wrote(HEADER);
    assert!(fb(0) == fb(1) && b.fb_stale[1].rects().is_empty());
    // While the flip is still waiting nothing is said of either buffer.
    let mut b = board(true, &[HEADER]);
    (b.fb_pending, b.flip_done) = (Some((0, 0, 0, 0)), false);
    b.scanout_rewrites(HEADER);
    assert_eq!(b.fb_stale[1].area(), HEADER.area());
}

/// The buffers change places in the same call that puts the copy off.
#[test] fn a_flip_that_ends_there_keeps_its_place() {
    let mut b = board(true, &[]);
    (b.fb_front, b.fb_back) = (1, 0);
    b.fb_pending = Some((0, 0, 0, 0));
    fb(0)[..(72 * W) as usize].fill(9);
    b.fb_stale[1].add(HEADER);
    GPU.set((BUSY, 0));
    b.scanout_presync();
    assert_eq!((CPU.get(), b.fb_front, b.fb_pending.is_none()), (0, 0, true));
    b.scanout_sync_back();
    assert!(fb(0) == fb(1) && fb(1)[0] == 9);
}
'''


class FbSyncTests(unittest.TestCase):
    def test_the_early_sync(self):
        names = ('zero_fb_rows', 'sync_fb_back', 'copy_fb_rect', 'scanout_sync_back', 'scanout_presync', 'scanout_wrote', 'scanout_rewrites')
        source = SOURCE.replace('@METHODS@', '\n'.join(block('    fn ' + n + '(') for n in names))
        source = source.replace('@ENUM@', '#[derive(Clone, Copy, PartialEq)]\n' + block('enum Presync {'))
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / 't.rs').write_text(source.replace('ROOT/', str(ROOT) + '/'))
            subprocess.run([resolve_rustc(), '--edition=2021', '--test', '-O', p / 't.rs', '-o', p / 't'], check=True)
            subprocess.run([p / 't'], check=True, timeout=60)


if __name__ == '__main__':
    unittest.main()
