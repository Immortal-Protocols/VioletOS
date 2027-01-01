//! Both halves of an asynchronous mesh draw, joined: apps make ioctls, the
//! shipped runtime/open/gpu.rs and gpu_lane.rs submit, park and collect, and
//! the shipped services/gpu/process.rs `Turns::turn`, gpu_flight.rs,
//! gpu_mesh.rs, gpu_play.rs and lifetime.rs serve and retire.
//!
//! Faked: MMIO, device memory, the clock, the timer and interrupt (gpu_async.rs
//! `Hardware`, `Gpu`), and how a thread waits (front.rs, a copy of mod.rs and
//! syscall.rs, whose own text runtime/open/tests/test_gpu_parking.py runs).
//! The backend's calls that are not a mesh draw's are stand-ins that touch
//! the same memory, ring and root as gpu.rs's do.
//!
//! Every draw here is watched: `Hardware` fails the test if a byte of the
//! arena, page tables, code or target is written, a packet emitted or the
//! root switched between the kick and the end of the draw.
use super::*;
use crate::open::flip::Area;
use crate::open::front::{Touched, PARKED};
use crate::open::lifecycle::State;
use crate::open::syscall::{EACCES, ENODEV};

#[path = "../../../services/gpu/process.rs"]
mod process;
/// Pictures drawn straight into the screen's surfaces.
#[path = "gpu_direct.rs"]
pub(super) mod direct;
/// The GPU brought back after a failed draw.
#[path = "gpu_recovery.rs"]
mod recovery;
#[path = "gpu_commands.rs"]
mod commands;
/// A game started again while a process of its last run is still there.
#[path = "gpu_relaunch.rs"]
mod relaunch;

const OPEN: u32 = 9;
const DISPLAY: u32 = 5;
const IRQ: u32 = 1 << 24;
const TIMER: u32 = 1 << 25;
const BLIT_NS: u64 = MS;
const PIXEL: u32 = 0xff12_3456;
/// signed_mesh's one upload span.
const VERTICES: u32 = DATA_PA + 0x2000;

// ---- the backend's other calls ----

thread_local! {
    /// The 64 KiB both processes map.
    static WINDOW: *mut [u8] = Box::leak(vec![0u8; proto::WINDOW_BYTES].into_boxed_slice());
}
pub(super) fn window() -> &'static mut [u8] {
    WINDOW.with(|w| unsafe { &mut **w })
}

impl Gpu {
    fn init_in_place(&mut self) {
        (self.ready, self.generation) = (true, 1);
    }
    pub(super) fn lifetime_ready(&self) -> bool {
        self.ready
    }
    fn on_irq(&mut self) -> u32 {
        0
    }
    /// gpu.rs, as written there (`the_stand_ins_match_the_shipped_glue`).
    fn refuses(&self, op: u32) -> bool {
        self.flight.is_some() && !gpu_flight::allowed(op)
    }
    /// The shape every other GPU job has: a fence, packets, a kick, a wait.
    fn blit(&mut self) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        let seq = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;
        self.rb_emit(pm4_pkt7(0x2c, 1));
        hw(|h| {
            assert!(h.pending.is_none() && h.root == NORMAL, "a blit runs alone, under the presentation root");
            h.packets.clear();
            h.pending = Some((seq, clock::now_ns() + BLIT_NS));
        });
        if self.wait_fence_blocking(seq, 500, false) {
            return Ok(seq);
        }
        let _ = self.stop_play(); // (gpu.rs `wait_fence`)
        Err(BUSY)
    }
    fn get_param(&mut self, _: u32) -> Option<u64> {
        self.ready.then_some(0x0601_0001)
    }
    fn blit_surface_to_scanout(&mut self, _: u32, _: u32, _: u32, _: u32) -> Result<u32, u32> {
        self.blit()
    }
    fn blit_scanout_to_scanout(&mut self, _: u32, _: u32, _: u32) -> Result<u32, u32> {
        self.blit()
    }
    fn stage_open_surface(&mut self, _: u32, _: u32, _: u32, _: u32) -> Result<u32, u32> {
        self.blit()
    }
    fn motion_composite(&mut self, _: &process::proto::MotionGpuCmd) -> Result<u32, u32> {
        self.blit()
    }
    fn submit_pass(&mut self, _: u32, _: u32, _: &[u8]) -> Result<(u32, u32), u32> {
        self.blit().map(|seq| (seq, 0))
    }
    fn present_target(&mut self, client: u32, handle: u32, surface: u32, y: u32, h: u32) -> Result<u32, u32> {
        let r = self.get_res(client, handle)?;
        let seq = self.blit()?;
        direct::copied(&r, surface, y, h, false);
        self.res[handle as usize - 1].last_fence = seq;
        Ok(seq)
    }
    fn recall_target(&mut self, client: u32, handle: u32, surface: u32) -> Result<u32, u32> {
        let r = self.get_res(client, handle)?;
        let seq = self.blit()?;
        direct::copied(&r, surface, proto::vk_direct_top(r.h as u32).unwrap(), r.h as u32, true);
        self.res[handle as usize - 1].last_fence = seq;
        Ok(seq)
    }
    fn get_3d_caps(&self) -> Result<process::proto::Gpu3dCaps, u32> {
        Ok(unsafe { core::mem::zeroed() })
    }
    fn get_3d_stats(&self) -> Result<process::proto::Gpu3dStats, u32> {
        Ok(unsafe { core::mem::zeroed() })
    }
    fn create_buf(&mut self, client: u32, size: u32, _: u32) -> Result<(u32, u32), u32> {
        let size = (size + 4095) & !4095;
        Ok((self.place(client, size, ResSlot { kind: RES_BUF, ..ResSlot::EMPTY })?, size))
    }
    fn upload_buf(&self, client: u32, handle: u32, at: u32, data: &[u8]) -> Result<(), u32> {
        copy_to_device(pa_to_va(self.get_res(client, handle)?.pa + at), data);
        Ok(())
    }
    fn create_tex(&mut self, client: u32, w: u32, h: u32, _: u32) -> Result<(u32, u32), u32> {
        let slot = ResSlot { kind: RES_TEX, w_or_usage: w as u16, h: h as u16, ..ResSlot::EMPTY };
        Ok((self.place(client, (w * h * 4 + 4095) & !4095, slot)?, w * 4))
    }
    fn upload_tex(&mut self, client: u32, handle: u32, y: u32, _: u32, data: &[u8]) -> Result<(), u32> {
        let r = self.get_res(client, handle)?;
        copy_to_device(pa_to_va(r.pa + y * u32::from(r.w_or_usage) * 4), data);
        Ok(())
    }
    // gpu.rs `destroy_handle` and `destroy_client`, in their order.
    fn destroy_handle(&mut self, client: u32, handle: u32) -> Result<(), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        let slot = self.get_res(client, handle)?;
        if dram_r32(FENCE_TS_PA) < slot.last_fence && !self.wait_fence_blocking(slot.last_fence, 500, false) {
            return Err(BUSY);
        }
        if self.mesh.owner == client && handle == self.mesh.handle {
            self.mesh_close()?;
        }
        self.res[handle as usize - 1] = ResSlot::EMPTY;
        Ok(())
    }
    fn destroy_client(&mut self, client: u32) -> Result<(), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if self.mesh.owner == client {
            self.mesh_close()?;
        }
        self.release_play(client)?;
        self.res.iter_mut().filter(|r| r.owner == client).for_each(|r| *r = ResSlot::EMPTY);
        self.clients.iter_mut().filter(|c| **c == client).for_each(|c| *c = 0);
        Ok(())
    }
}

// ---- the service's thread ----

#[derive(Clone, Copy, Debug)]
struct Call {
    at: u64,
    op: u32,
    key: u32,
    reply: u32,
}
struct Service {
    gpu: Gpu,
    turns: process::Turns,
    /// Its signals to the runtime: seen, pending, and whether they get lost.
    signals: u32,
    badge: bool,
    lose_badges: bool,
    /// Every draw is asked for as an old runtime does.
    synchronous: bool,
    /// A poll is answered with another draw's fence.
    strange: bool,
    calls: Vec<Call>,
}
impl Service {
    fn turn(&mut self, badge: u32, m: &Message) -> Option<Message> {
        // As process.rs `run` does around its receive. The 5 us a wake takes
        // are kept out of the times these tests compare.
        #[cfg(fogona_gpu_governor)]
        {
            let now = clock::now_ns();
            Gpu::wake();
            clock::set_ns(now);
        }
        let reply = self.turns.turn(&mut self.gpu, badge, m);
        #[cfg(fogona_gpu_governor)]
        self.gpu.rest();
        if self.gpu.signals != self.signals {
            self.signals = self.gpu.signals;
            self.badge |= !self.lose_badges;
        }
        reply
    }
    /// The notification's next signal: the interrupt, or the armed timer.
    fn next(&self) -> Option<(u64, u32)> {
        let irq = hw(|h| h.irq_at()).map(|at| (at, IRQ));
        irq.into_iter().chain(self.gpu.timer.map(|at| (at, TIMER))).min_by_key(|e| e.0)
    }
    /// Asleep in its receive until `until`, woken by the notification alone.
    fn run(&mut self, until: u64) {
        while let Some((at, badge)) = self.next().filter(|e| e.0 <= until) {
            clock::set_ns(at.max(clock::now_ns()));
            // Each comes once.
            if badge == TIMER {
                self.gpu.timer = None;
            } else {
                hw(|h| h.progress());
            }
            // The registers of such a wake are stale: here, a destroy of everything.
            let stale = Message::new(proto::OP_3D_DESTROY_CLIENT, 1, 0);
            assert!(self.turn(badge, &stale).is_none(), "nobody asked");
        }
        clock::set_ns(until.max(clock::now_ns()));
    }
    /// A call: the receive gives a waiting signal before a waiting caller.
    fn call(&mut self, who: u32, m: Message) -> Message {
        self.run(clock::now_ns());
        let at = clock::now_ns();
        let reply = self.turn(who, &m).expect("a caller is answered");
        self.calls.push(Call { at, op: m.op, key: m.key, reply: reply.op });
        reply
    }
}
thread_local! { static CRASH: std::cell::Cell<(u32, bool)> = const { std::cell::Cell::new((0, false)) }; }
struct Wire(Rc<RefCell<Service>>);
impl gpu::Link for Wire {
    fn lifetime_protocol(&self) -> bool {
        true
    }
    fn probe(&mut self) -> bool {
        true
    }
    fn window(&mut self) -> &mut [u8] {
        window()
    }
    // (Without a screen of its own, as most tests here: one surface, always free.)
    fn target_gpu(&mut self, y0: u32, y1: u32) -> Option<usize> {
        direct::screen(|s| s.target(y0, y1)).unwrap_or(Some(0))
    }
    fn wrote(&mut self, x0: u32, y0: u32, x1: u32, y1: u32) {
        direct::screen(|s| s.flip.wrote(Area::new(x0, y0, x1, y1)));
    }
    fn show_gpu(&mut self) -> Option<u32> {
        direct::screen(|s| s.show());
        Some(0)
    }
    fn free(&mut self) -> Option<usize> {
        direct::screen(|s| s.free()).flatten()
    }
    fn target_early(&mut self, y0: u32, y1: u32) -> Option<usize> {
        direct::screen(|s| s.target_early(y0, y1)).flatten()
    }
    fn may_show(&mut self) -> bool {
        direct::screen(|s| s.may_show()).unwrap_or(true)
    }
    fn spare(&mut self) -> Option<usize> {
        direct::screen(|s| s.spare()).flatten()
    }
    fn take_spare(&mut self) {
        direct::screen(|s| s.flip.take_spare());
    }
    fn failed(&mut self, failed: bool) {
        direct::screen(|s| if failed { s.flip.lose() } else { s.flip.found() });
    }
    fn back(&mut self) -> usize {
        direct::screen(|s| s.flip.back).unwrap_or(0)
    }
    fn abandon(&mut self, y0: u32, y1: u32) {
        direct::screen(|s| s.flip.abandon(Area::new(0, y0, 720, y1)));
    }
    fn pixel(&mut self, surface: usize, x: u32, y: u32) -> u32 {
        word(OPEN_SURF_PA[surface] + (y * 720 + x) * 4)
    }
    fn clear_edges(&mut self, surface: usize) {
        direct::clear_edges(surface);
    }
    fn call(&mut self, mut m: Message) -> Message {
        let mut s = self.0.borrow_mut();
        if s.synchronous && m.op == proto::OP_VK_PLAY {
            m.data[0] = 0;
        }
        let (op, after) = CRASH.with(|c| c.get());
        if op != 0 && op == m.op && !(op == proto::OP_GET_PARAM && m.key != 0x5647_4c01) {
            CRASH.with(|c| c.set((0, false)));
            if after { s.call(OPEN, m); } // done, but never answered
            s.crash_and_warm_restart();
            return Message::error(OFFLINE); // process.rs `run`
        }
        let mut r = s.call(OPEN, m);
        if s.strange && m.op == proto::OP_VK_POLL && r.op == OK {
            r.key += 1;
        }
        r
    }
}

// ---- the phone ----

const DRAW: u32 = ioc(3, 0x8a, 80);
const LOAD: u32 = ioc(3, 0x8b, 16);
const DATA: u32 = ioc(3, 0x8c, 24);
const PRESENT: u32 = ioc(1, proto::VIOLET_GPU_IOC_NR_PRESENT, 32);
const DESTROY: u32 = ioc(1, proto::VIOLET_GPU_IOC_NR_DESTROY, 8);
const CREATE_TARGET: u32 = ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_TARGET, 16);
const CREATE_BUF: u32 = ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16);

/// An app with the GPU open. `at` is a page of its own: the draw's structure,
/// other calls' from +256 on, and 512 KiB for payloads behind it.
#[derive(Clone, Copy)]
struct Player {
    app: usize,
    fd: i32,
    at: u32,
    client: u32,
    target: u32,
}
struct Phone {
    w: World,
    s: Rc<RefCell<Service>>,
    game: Player,
    other: usize,
    /// Each parked call that was answered: when, whose, what.
    answers: Vec<(u64, u32, i32)>,
    _one: std::sync::MutexGuard<'static, ()>,
}
impl Phone {
    fn new() -> Phone {
        Phone::with(signed_mesh(), 0)
    }
    fn with(mesh: Vec<u8>, flags: u32) -> Phone {
        let _one = ONE_SERVICE.lock().unwrap_or_else(|e| e.into_inner());
        let mut w = World::boot(Image::new());
        // Up for a while: the service's 32-bit tick of a microsecond wraps
        // within the first draws of these tests, 4,295 s after the boot.
        clock::set_ns((u64::from(u32::MAX) - 10_000) * 1000);
        w.install("game", "");
        w.install("other", "");
        let mut gpu = Gpu::new();
        gpu.init_in_place();
        let s = Rc::new(RefCell::new(Service {
            gpu, turns: process::Turns::new(), signals: 0, badge: false, lose_badges: false, synchronous: false, strange: false, calls: vec![],
        }));
        assert!(gpu::host::set(Box::new(Wire(s.clone()))));
        let other = w.open_app("other");
        let app = w.open_app("game");
        let game = Player { app, fd: 0, at: 0, client: 0, target: 0 };
        let mut p = Phone { w, s, game, other, answers: vec![], _one };
        p.game = p.player(app, &mesh, flags);
        clock::advance_ns(MS - clock::now_ns() % MS);
        p.s.borrow_mut().calls.clear();
        p
    }
    /// The app opens the GPU and installs `mesh`, by ioctls alone.
    fn player(&mut self, app: usize, mesh: &[u8], flags: u32) -> Player {
        let fd = self.w.app(app).open("/dev/violet/gpu", 2).unwrap();
        let at = self.w.app(app).mmap(0, 0x9_0000, 3, 0x22, -1).unwrap();
        let mut g = Player { app, fd, at, client: 0, target: 0 };
        self.put(g, at, &[SIDE, SIDE, flags, 0]);
        assert_eq!(self.ioctl(g, CREATE_TARGET, at), 0);
        g.target = self.words(g, at + 12, 1)[0];
        g.client = self.s.borrow().calls.last().unwrap().key;
        assert_eq!(self.data(g, 0, mesh), 0);
        self.w.app(app).write_mem(at + 0x1_0000, &[&mesh[..8], &(mesh.len() as u64).to_le_bytes()[..]].concat());
        self.put(g, at + 256, &[g.target, 16, at + 0x1_0000, 0]);
        assert_eq!(self.ioctl(g, LOAD, at + 256), 0);
        self.put(g, at, &[g.target, 6]);
        g
    }
    fn put(&mut self, g: Player, at: u32, words: &[u32]) {
        let b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        self.w.app(g.app).write_mem(at, &b);
    }
    fn words(&mut self, g: Player, at: u32, n: usize) -> Vec<u32> {
        let b = self.w.app(g.app).read_mem(at, n * 4);
        b.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect()
    }
    /// The fence and pixel in the draw's structure.
    fn answer(&mut self) -> (u32, u32) {
        let w = self.words(self.game, self.game.at + 72, 2);
        (w[0], w[1])
    }
    /// 0x8c: `bytes` to `va` of the arena (or the staging area).
    fn data(&mut self, g: Player, va: u32, bytes: &[u8]) -> i32 {
        self.w.app(g.app).write_mem(g.at + 0x1_0000, bytes);
        self.put(g, g.at + 512, &[g.target, va, bytes.len() as u32, 0, g.at + 0x1_0000, 0]);
        self.ioctl(g, DATA, g.at + 512)
    }

    // The runtime's loop.
    /// One message handled to its end, and the rest of the pass.
    fn ioctl(&mut self, g: Player, cmd: u32, at: u32) -> i32 {
        self.pass(false); // a signal is received before a call
        let r = self.w.rt.syscall(g.app, 54, [g.fd as u32, cmd, at, 0, 0, 0]);
        if r != PARKED {
            self.pass(true);
        }
        r
    }
    /// An ioctl that has to wait: its thread.
    fn park(&mut self, g: Player, cmd: u32, at: u32) -> u32 {
        assert_eq!(self.ioctl(g, cmd, at), PARKED, "{cmd:#x}");
        let thread = self.w.rt.gpu_parked.last().unwrap().thread;
        self.pass(true);
        thread
    }
    fn draw(&mut self) -> u32 {
        self.park(self.game, DRAW, self.game.at)
    }
    fn answered(&mut self, thread: u32, r: i32) {
        self.answers.push((clock::now_ns(), thread, r));
    }
    fn tick(&mut self, serving: bool) {
        if std::mem::take(&mut self.s.borrow_mut().badge) {
            gpu::signalled();
        }
        if let Some((thread, r)) = self.w.rt.gpu_tick(serving) {
            self.answered(thread, r);
        }
    }
    fn waiters(&mut self) {
        for (thread, r) in self.w.rt.gpu_pass() {
            if r != PARKED {
                self.answered(thread, r);
            }
        }
    }
    /// Passes until none is due at once (mod.rs `next_wake`).
    fn pass(&mut self, serving: bool) {
        loop {
            self.tick(serving);
            self.waiters();
            if !self.s.borrow().badge && gpu::next_poll().map_or(true, |t| t > clock::now_ns()) {
                return;
            }
        }
    }
    /// Both threads until `until`: each asleep until its next event.
    fn run(&mut self, until: u64) {
        loop {
            self.pass(false);
            let next = [self.s.borrow().next().map(|e| e.0), gpu::next_poll()].into_iter().flatten().min();
            let Some(next) = next.filter(|&n| n <= until) else { break };
            self.s.borrow_mut().run(next);
        }
        self.s.borrow_mut().run(until);
        self.pass(false);
    }
    fn after(&mut self, ns: u64) {
        self.run(clock::now_ns() + ns);
    }
    /// Until `thread` is answered: when, and what.
    fn wait_for(&mut self, thread: u32) -> (u64, i32) {
        for _ in 0..4_000 {
            if let Some(a) = self.answers.iter().find(|a| a.1 == thread) {
                return (a.0, a.2);
            }
            self.after(MS);
        }
        panic!("never answered");
    }

    fn count(&self, op: u32) -> usize {
        self.s.borrow().calls.iter().filter(|c| c.op == op).count()
    }
    /// The ops that ran, without the polls.
    fn ran(&self) -> Vec<u32> {
        self.s.borrow().calls.iter().filter(|c| c.op != proto::OP_VK_POLL).map(|c| c.op).collect()
    }
    /// A draw is out; the hardware has been told nothing else since its kick.
    fn assert_running(&self, kicks: usize) {
        assert!(self.s.borrow().gpu.flight.is_some() && gpu::lane_busy());
        hw(|h| {
            assert_eq!((h.kicks.len(), h.packets.len()), (kicks, 0));
            assert_ne!(h.root, NORMAL);
            assert!(h.guard.is_some());
            h.untouched();
        });
    }
    fn assert_idle(&self) {
        assert!(self.s.borrow().gpu.flight.is_none() && !gpu::lane_busy());
        assert!(self.w.rt.gpu_parked.is_empty());
        assert_eq!(hw(|h| h.root), NORMAL);
        let refused: Vec<u32> = self.s.borrow().calls.iter().filter(|c| c.op != proto::OP_VK_POLL && c.reply == BUSY).map(|c| c.op).collect();
        assert!(refused.is_empty(), "the runtime asked for what is refused: {refused:x?}");
    }
    /// Offline, with everything the draw used still owned and as it was.
    fn assert_dead(&mut self) {
        {
            let s = self.s.borrow();
            assert!(!s.gpu.ready && s.gpu.flight.is_none() && !gpu::lane_busy());
            assert_eq!((s.gpu.mesh.owner, s.gpu.res[0].owner), (self.game.client, self.game.client));
            assert!(s.gpu.mesh_poll(self.game.client, 1).is_err());
        }
        hw(|h| h.untouched());
        assert_eq!(self.answer(), (0, 0), "nothing is reported as drawn");
        assert_eq!(self.ioctl(self.game, DRAW, self.game.at), ENODEV);
        assert_eq!(hw(|h| (h.kicks.len(), h.reset.pulses)), (1, 0));
    }
    /// A pixel the GPU draws at the middle of the game's target.
    fn paint(&self, pixel: u32) {
        let r = self.s.borrow().gpu.res[self.game.target as usize - 1];
        let at = r.pa + r.pitch() * (SIDE / 2) + 4 * (SIDE / 2);
        hw(|h| h.paints = Some((at, pixel)));
    }
}
fn word(pa: u32) -> u32 {
    unsafe { (pa_to_va(pa) as *const u32).read_volatile() }
}

/// The baseline of gpu_async.rs, flipped: the calls that waited for the whole
/// draw are served as they come. The draw's own ioctl takes as long as ever.
#[test]
fn a_call_made_during_a_draw_does_not_wait() {
    let mut p = Phone::new();
    p.paint(PIXEL);
    let page = p.w.app(p.other).mmap(0, 4 * PAGE, 3, 0x22, -1).unwrap();
    let start = clock::now_ns();
    let thread = p.draw();
    assert_eq!(clock::now_ns(), start);
    for ms in 1..DRAW_NS / MS {
        p.after(MS);
        let now = start + ms * MS;
        for app in [p.game.app, p.other] {
            assert_eq!(p.w.rt.syscall(app, 20, [0; 6]), p.w.app(app).pid() as i32);
        }
        if ms == 1 {
            assert!(matches!(p.w.rt.touch(p.other, page, Access::Write), Touched::Ok));
        }
        p.pass(true);
        assert_eq!(clock::now_ns(), now, "nobody waited");
        assert_eq!(p.answer(), (0, 0));
        p.assert_running(1);
    }
    p.after(MS);
    assert_eq!(p.answers, [(start + DRAW_NS, thread, 0)]);
    assert_eq!(p.answer(), (1, PIXEL));
    p.assert_idle();
}

/// The same service asked as before: the loop is held for the whole draw.
#[test]
fn a_synchronous_draw_still_holds_the_loop() {
    let mut p = Phone::new();
    p.paint(PIXEL);
    p.s.borrow_mut().synchronous = true;
    let start = clock::now_ns();
    assert_eq!(p.ioctl(p.game, DRAW, p.game.at), 0);
    // A call that came 1 ms after the draw is received only now.
    assert_eq!(clock::now_ns() - (start + MS), DRAW_NS - MS);
    assert_eq!(p.answer(), (1, PIXEL));
    p.assert_idle();
}

/// Fences count draws and presents in one sequence, each ioctl kicks once,
/// and each draw is told its own fence.
#[test]
fn every_ioctl_kicks_once_and_fences_stay_in_order() {
    let mut p = Phone::new();
    p.put(p.game, p.game.at + 256, &[p.game.target, 0, 0, 0]);
    for n in 0..6 {
        p.paint(PIXEL + n);
        let thread = p.draw();
        assert_eq!(p.wait_for(thread).1, 0);
        assert_eq!(p.answer(), (2 * n + 1, PIXEL + n));
        assert_eq!(p.ioctl(p.game, PRESENT, p.game.at + 256), 0);
        assert_eq!(p.s.borrow().gpu.res[p.game.target as usize - 1].last_fence, 2 * n + 2);
        assert_eq!(hw(|h| h.kicks.len()), n as usize + 1);
    }
    assert_eq!((p.count(proto::OP_VK_PLAY), p.count(proto::OP_3D_PRESENT_TARGET)), (6, 6));
    p.assert_idle();
}

#[test]
fn a_lost_interrupt_or_badge_costs_at_most_one_poll() {
    for (irq, badge) in [(true, false), (false, true), (true, true)] {
        let mut p = Phone::new();
        hw(|h| h.trouble.lost_irq = irq);
        p.s.borrow_mut().lose_badges = badge;
        let start = clock::now_ns();
        let thread = p.draw();
        let (at, r) = p.wait_for(thread);
        assert_eq!((r, p.answer().0), (0, 1));
        assert!(at - start >= DRAW_NS && at - start <= DRAW_NS + 4 * MS, "irq {irq} badge {badge}: {}", at - start);
        p.assert_idle();
    }
}

/// None of these is a finished draw. This GPU never says that it stopped: it
/// goes offline with all of the draw's memory owned and untouched, and the
/// thread is told ENODEV.
#[test]
fn a_draw_that_fails_is_never_a_success_and_frees_nothing() {
    let cases: [(&str, u64, fn(&mut Phone)); 6] = [
        ("hang", 250 * MS, |_| hw(|h| h.trouble.hang = true)),
        ("never idle", DRAW_NS + 100 * MS, |_| hw(|h| h.trouble.never_idle = true)),
        ("root not restored", DRAW_NS + 10 * MS, |_| hw(|h| h.trouble.stuck_restore = true)),
        ("fault", MS, |_| hw(|h| h.trouble.fault = true)),
        ("fault with the fence", DRAW_NS, |p| {
            // Seen for the first time when the draw has also finished.
            hw(|h| (h.trouble.fault, h.trouble.lost_irq) = (true, true));
            clock::advance_ns(DRAW_NS);
            p.s.borrow_mut().gpu.timer = None;
        }),
        ("new generation", MS, |p| p.s.borrow_mut().gpu.generation += 1),
    ];
    for (what, limit, break_it) in cases {
        let mut p = Phone::new();
        p.data(p.game, VERTICES, &[7; 0x80]);
        hw(|h| h.trouble.halt_stuck = true);
        let limit = limit + retire::HALT_NS;
        let start = clock::now_ns();
        let thread = p.draw();
        break_it(&mut p);
        let (at, r) = p.wait_for(thread);
        assert_eq!(r, ENODEV, "{what}");
        assert!(at - start >= limit && at - start <= limit + 4 * MS, "{what}: {}", at - start);
        assert_eq!(word(VERTICES), 0x0707_0707, "{what}");
        p.assert_dead();
        // The app goes: its memory stays the GPU's.
        p.w.rt.end(p.game.app, 0);
        p.after(50 * MS);
        assert_eq!(word(VERTICES), 0x0707_0707, "{what}");
    }
}

/// However the drawing app goes, the draw retires first; then its client is
/// destroyed, at once, and nothing is written for a thread that is gone.
#[test]
fn a_client_that_goes_mid_draw_keeps_its_memory_until_retirement() {
    for how in ["exit", "SIGKILL", "execve", "close", "focus"] {
        let mut p = Phone::new();
        p.data(p.game, VERTICES, &[7; 0x80]);
        p.paint(PIXEL);
        p.s.borrow_mut().calls.clear();
        let start = clock::now_ns();
        let thread = p.draw();
        p.after(5 * MS);
        let g = p.game;
        match how {
            "exit" => p.w.rt.end(g.app, 0),
            "SIGKILL" => {
                let pid = p.w.app(g.app).pid() as i32;
                p.w.app(g.app).kill(pid, 9).unwrap();
                assert!(!p.w.running(g.app));
            }
            "execve" => p.w.rt.exec(g.app, &[]),
            "close" => assert_eq!(p.w.rt.syscall(g.app, 6, [g.fd as u32, 0, 0, 0, 0, 0]), 0),
            _ => p.w.front(Some(p.other)),
        }
        p.after(14 * MS);
        p.assert_running(1);
        assert_eq!(p.ran(), [proto::OP_VK_PLAY], "{how}: no destroy yet");
        p.after(MS);
        let destroyed = *p.s.borrow().calls.last().unwrap();
        assert_eq!((destroyed.at, destroyed.op, destroyed.key, destroyed.reply), (start + DRAW_NS, proto::OP_3D_DESTROY_CLIENT, g.client, OK), "{how}");
        assert_eq!((word(VERTICES), p.s.borrow().gpu.mesh.owner), (0, 0), "{how}: wiped");
        // Only a thread that is still there hears of it, and hears the truth.
        let there = matches!(how, "close" | "focus");
        assert_eq!(p.answers, if there { vec![(start + DRAW_NS, thread, 0)] } else { vec![] }, "{how}");
        if how == "execve" {
            // The descriptor went on to the new program, its client did not.
            assert_eq!(p.ioctl(g, DRAW, g.at), ENODEV);
        }
        if p.w.running(g.app) {
            assert_eq!(p.answer(), if there { (1, PIXEL) } else { (0, 0) }, "{how}");
        }
        p.assert_idle();
    }
}

#[test]
fn a_frozen_app_is_answered_when_it_thaws_and_a_signal_never_repeats_a_draw() {
    let mut p = Phone::new();
    p.w.app(p.game.app).sigaction(10, 0x20d90, 0).unwrap();
    let thread = p.draw();
    let pid = p.w.app(p.game.app).pid() as i32;
    p.w.app(p.game.app).kill(pid, 10).unwrap();
    p.w.rt.apps[p.game.app].as_mut().unwrap().life.state = State::Frozen;
    p.after(2 * DRAW_NS);
    assert!(p.answers.is_empty() && !gpu::lane_busy());
    p.w.rt.apps[p.game.app].as_mut().unwrap().life.state = State::Foreground;
    p.after(0);
    assert_eq!(p.answers.iter().map(|a| (a.1, a.2)).collect::<Vec<_>>(), [(thread, 0)]);
    assert_eq!((p.answer().0, hw(|h| h.kicks.len())), (1, 1));
    p.assert_idle();
}

/// The slot of an app killed mid-draw goes to another, which opens the GPU
/// and draws: its calls wait, the old draw's result reaches nobody.
#[test]
fn a_reused_slot_gets_its_own_draw() {
    let mut p = Phone::new();
    p.paint(PIXEL);
    p.s.borrow_mut().calls.clear();
    p.draw();
    p.w.rt.end(p.game.app, 137);
    let next = p.w.open_app("game");
    assert_eq!(next, p.game.app);
    let fd = p.w.app(next).open("/dev/violet/gpu", 2).unwrap();
    let at = p.w.app(next).mmap(0, 0x9_0000, 3, 0x22, -1).unwrap();
    p.w.app(next).write_mem(at, &[0xaa; 256]);
    let g = Player { app: next, fd, at, client: 0, target: 1 };
    p.put(g, at + 256, &[SIDE, SIDE, 0, 0]);
    let thread = p.park(g, CREATE_TARGET, at + 256);
    p.assert_running(1);
    p.after(DRAW_NS);
    assert_eq!(p.ran(), [proto::OP_VK_PLAY, proto::OP_3D_DESTROY_CLIENT, proto::OP_3D_CREATE_TARGET]);
    assert_eq!(p.answers.iter().map(|a| (a.1, a.2)).collect::<Vec<_>>(), [(thread, 0)]);
    assert_eq!(p.w.app(next).read_mem(at, 256), [0xaa; 256]);
    p.assert_idle();
}

/// Two games in turn, each left with a draw on the GPU: every time the old
/// one's lease is gone before the new one's calls run, and none is refused.
#[test]
fn switching_between_games_with_work_outstanding() {
    let mut p = Phone::new();
    let (a, b) = (p.game.app, p.other);
    let mut kicks = 0;
    for turn in 0..12 {
        let old = p.game;
        let thread = p.draw();
        kicks += 1;
        p.after((turn % 5) * 4 * MS);
        let next = if old.app == a { b } else { a };
        p.w.front(Some(next));
        // The next game opens the GPU at once. Its first call waits; the
        // rest of its start runs as soon as it is answered.
        let fd = p.w.app(next).open("/dev/violet/gpu", 2).unwrap();
        let at = p.w.app(next).mmap(0, 4096, 3, 0x22, -1).unwrap();
        let g = Player { app: next, fd, at, client: 0, target: 0 };
        p.put(g, at, &[SIDE, SIDE, 0, 0]);
        let first = p.park(g, CREATE_TARGET, at);
        p.assert_running(kicks);
        p.s.borrow_mut().calls.clear();
        assert_eq!(p.wait_for(first).1, 0);
        assert_eq!(p.wait_for(thread).1, 0, "the old game's draw is reported as it ended");
        assert_eq!(p.ran(), [proto::OP_3D_DESTROY_CLIENT, proto::OP_3D_CREATE_TARGET]);
        assert_eq!(p.w.rt.syscall(next, 6, [fd as u32, 0, 0, 0, 0, 0]), 0);
        // The old descriptor is of a retired client.
        assert_eq!(p.ioctl(old, DRAW, old.at), ENODEV);
        assert_eq!(p.w.rt.syscall(old.app, 6, [old.fd as u32, 0, 0, 0, 0, 0]), 0);
        p.game = p.player(next, &signed_mesh(), 0);
        p.assert_idle();
        let s = p.s.borrow();
        assert_eq!(s.gpu.clients.iter().filter(|c| **c != 0).count(), 1);
        assert_eq!(s.gpu.mesh.owner, p.game.client);
    }
}

/// Everything a second thread may ask for mid-draw waits, untouched, and
/// runs once after it, before the next draw.
#[test]
fn calls_of_a_second_thread_run_once_after_the_draw() {
    let mut p = Phone::new();
    p.paint(PIXEL);
    let g = p.game;
    p.data(g, VERTICES, &[7; 0x80]);
    p.w.app(g.app).write_mem(g.at + 0x1_0000, &[9; 0x80]);
    p.put(g, g.at + 256, &[g.target, 0, 0, 0]);
    p.put(g, g.at + 1024, &[64, proto::BUF_USAGE_VERTEX, 0, 0]);
    p.put(g, g.at + 1280, &[g.target, 6]);
    p.s.borrow_mut().calls.clear();
    let first = p.draw();
    let mut threads = vec![];
    for (cmd, at) in [(DRAW, 1280), (DATA, 512), (PRESENT, 256), (CREATE_BUF, 1024)] {
        threads.push(p.park(g, cmd, g.at + at));
        p.after(MS);
        p.assert_running(1);
    }
    assert_eq!((p.ran(), word(VERTICES)), (vec![proto::OP_VK_PLAY], 0x0707_0707));
    p.after(100 * MS);
    let ran = [proto::OP_VK_PLAY, proto::OP_VK_MESH_DATA, proto::OP_3D_PRESENT_TARGET, proto::OP_3D_CREATE_BUF, proto::OP_VK_PLAY];
    assert_eq!(p.ran(), ran);
    let mut done: Vec<_> = p.answers.iter().map(|a| (a.1, a.2)).collect();
    done.sort();
    assert_eq!(done, [first, threads[0], threads[1], threads[2], threads[3]].map(|t| (t, 0)));
    assert_eq!((word(VERTICES), hw(|h| h.kicks.len())), (0x0909_0909, 2));
    assert_eq!(p.answer(), (1, PIXEL));
    assert_eq!(p.words(g, g.at + 1280 + 72, 2), [3, PIXEL], "the present came between");
    p.assert_idle();
}

/// The target destroyed mid-draw: the draw ends well, then the lease is
/// wiped. The old handle, client and fence say nothing of a later draw.
#[test]
fn a_destroyed_target_and_stale_handles() {
    let mut p = Phone::new();
    p.paint(PIXEL);
    let g = p.game;
    p.data(g, VERTICES, &[7; 0x80]);
    p.put(g, g.at + 256, &[g.target, 0]);
    let draw = p.draw();
    let destroy = p.park(g, DESTROY, g.at + 256);
    p.after(DRAW_NS - MS);
    p.assert_running(1);
    assert_eq!(p.count(proto::OP_3D_DESTROY_HANDLE), 0);
    p.after(MS);
    assert_eq!(p.answers, [(clock::now_ns(), draw, 0), (clock::now_ns(), destroy, 0)]);
    assert_eq!((p.answer(), word(VERTICES), p.s.borrow().gpu.mesh.owner), ((1, PIXEL), 0, 0));
    assert_eq!(p.ioctl(g, DRAW, g.at), EACCES);

    // The other app gets the same handle number and draws.
    p.w.front(Some(p.other));
    let new = p.player(p.other, &signed_mesh(), 0);
    assert_eq!(new.target, g.target);
    p.game = new;
    let thread = p.draw();
    for (client, seq, want) in [(g.client, 1, INVALID), (g.client, 2, INVALID), (new.client, 1, INVALID), (new.client, 2, BUSY)] {
        assert_eq!(p.s.borrow().gpu.mesh_poll(client, seq).err(), Some(want));
    }
    assert_eq!(p.s.borrow_mut().gpu.mesh_submit(g.client, g.target), Err(BUSY));
    assert_eq!(p.wait_for(thread).1, 0);
    assert_eq!(p.answer(), (2, PIXEL));
    assert_eq!(p.s.borrow().gpu.mesh_poll(g.client, 2).err(), Some(INVALID));
    assert_eq!(p.s.borrow_mut().gpu.mesh_submit(g.client, g.target), Err(DENIED));
    p.assert_idle();
}

/// A new atlas sent while a draw samples the old one. Were it let through,
/// the draw's end would mark it as uploaded and the next draw would skip the
/// commands that copy it (gpu_atlas.rs).
#[test]
fn a_new_atlas_waits_for_the_draw_and_is_then_drawn_with() {
    let mut p = Phone::with(signed_world(), proto::TARGET_FLAG_LINEAR);
    let g = p.game;
    let (upload, plain) = (DATA_PA + 0x1000, DATA_PA + 0x2000);
    let used = |n: usize| {
        let k = hw(|h| h.kicked[n].clone());
        (k.contains(&upload), k.contains(&plain))
    };
    assert_eq!(p.data(g, ATLAS, &vec![1; ATLAS_BYTES as usize]), 0);
    for want in [(true, true), (false, true)] {
        let thread = p.draw();
        assert_eq!(p.wait_for(thread).1, 0);
        assert_eq!(used(hw(|h| h.kicks.len()) - 1), want);
    }
    let atlas = WORLD_PA + (ATLAS - DATA_PA);
    let draw = p.draw();
    p.w.app(g.app).write_mem(g.at + 0x1_0000, &vec![2; ATLAS_BYTES as usize]);
    let new = p.park(g, DATA, g.at + 512);
    p.after(DRAW_NS - MS);
    p.assert_running(3);
    assert_eq!([word(atlas), word(atlas + ATLAS_BYTES - 4)], [0x0101_0101; 2]);
    assert_eq!((p.wait_for(draw).1, p.wait_for(new).1), (0, 0));
    assert_eq!([word(atlas), word(atlas + ATLAS_BYTES - 4)], [0x0202_0202; 2]);
    let thread = p.draw();
    assert_eq!(p.wait_for(thread).1, 0);
    assert_eq!(used(3), (true, true), "the new atlas is copied before it is sampled");
    p.assert_idle();
}

/// Display is never made to wait: its probe is answered, its copies refused
/// at once and counted.
#[test]
fn display_is_answered_at_once_during_a_draw() {
    let mut p = Phone::new();
    let ask = |p: &Phone, op, value| p.s.borrow_mut().call(DISPLAY, Message::new(op, proto::MSM_PARAM_CHIP_ID, value).with_arg(16));
    let thread = p.draw();
    p.after(3 * MS);
    let now = clock::now_ns();
    assert_eq!(ask(&p, proto::OP_GET_PARAM, 0).op, OK, "its first probe decides for good");
    for target in [proto::BLIT_SCANOUT, proto::BLIT_SCANOUT_1, proto::BLIT_SCANOUT_COPY] {
        assert_eq!(ask(&p, proto::OP_BLIT_2D, target).op, BUSY);
    }
    assert_eq!(clock::now_ns(), now);
    p.assert_running(1);
    assert_eq!(p.wait_for(thread).1, 0);
    assert_eq!(p.s.borrow().gpu.refused_blits, 3);
    assert_eq!(ask(&p, proto::OP_BLIT_2D, proto::BLIT_SCANOUT).op, OK);
    assert_eq!(p.s.borrow().gpu.next_seqno, 2);
}

/// The service alone, whatever a runtime might ask: only the four reads run.
#[test]
fn the_service_itself_refuses_everything_that_could_touch_a_draw() {
    let mut p = Phone::new();
    p.data(p.game, VERTICES, &[7; 0x80]);
    let g = p.game;
    let thread = p.draw();
    let now = clock::now_ns();
    window()[..8].copy_from_slice(&[VERTICES.to_le_bytes(), [0; 4]].concat());
    for op in (0..0x40).filter(|op| !gpu_flight::allowed(*op)) {
        for (value, arg) in [(g.target, 0x80), (g.target, 6), (SIDE << 16 | SIDE, 0), (0, 16)] {
            let mut m = Message::new(op, g.client, value).with_arg(arg);
            m.data[0] = 1;
            (m.tail[0], m.tail[4]) = (1, 1);
            assert_eq!(p.s.borrow_mut().call(OPEN, m).op, BUSY, "op {op:#x}");
        }
    }
    assert_eq!(clock::now_ns(), now);
    p.assert_running(1);
    assert_eq!(p.wait_for(thread).1, 0);
    assert_eq!(p.s.borrow().gpu.mesh.owner, g.client);
}

/// Home's motion during a draw is told to come back (device.rs
/// `try_gpu_motion`), and has the GPU before a game that draws without pause.
#[test]
fn motion_has_its_turn_between_two_draws() {
    let mut p = Phone::new();
    let mut thread = p.draw();
    let mut composed = vec![];
    // As mod.rs: collect, motion, then the waiters.
    let mut motion = |p: &mut Phone| {
        if gpu::motion_waits() {
            return false;
        }
        // Any of the surfaces may be the one on the glass after a game.
        for surface in 0..crate::open::flip::SURFACES as u32 {
            assert!(gpu::stage_surface(proto::STAGE_HOME, surface, 0, 16));
        }
        assert!(!gpu::stage_surface(proto::STAGE_HOME, crate::open::flip::SURFACES as u32, 0, 16));
        assert!(gpu::motion_composite(&unsafe { core::mem::zeroed() }));
        composed.push(hw(|h| h.kicks.len()));
        let _ = p;
        true
    };
    p.after(5 * MS);
    assert!(!motion(&mut p));
    p.assert_running(1);
    for n in 1..4 {
        // The draw ends; its thread draws again in the same batch of calls.
        p.s.borrow_mut().run(clock::now_ns() + DRAW_NS);
        p.tick(true);
        assert_eq!(p.answers.last().map(|a| (a.1, a.2)), Some((thread, 0)));
        assert_eq!(p.w.rt.syscall(p.game.app, 54, [p.game.fd as u32, DRAW, p.game.at, 0, 0, 0]), PARKED);
        thread = p.w.rt.gpu_parked.last().unwrap().thread;
        assert_eq!(hw(|h| h.kicks.len()), n, "not before motion");
        assert!(motion(&mut p));
        p.waiters();
        assert_eq!(hw(|h| h.kicks.len()), n + 1, "and not much later");
        assert!(!motion(&mut p));
    }
    assert_eq!(composed, [1, 2, 3]);
    assert_eq!(p.wait_for(thread).1, 0);
    p.assert_idle();
}

/// The supervisor's page (gpu_ceiling.h) as it writes it now, for `step`.
#[cfg(fogona_gpu_governor)]
fn allow(step: u32) {
    let now = counter();
    let mut c = [2, 0x4743_4c31, step, 0, 45_000, 1 << 21 | 450, 1, now as u32, (now >> 32) as u32, 19_200_000, 16_667, 0, 1500, 0, 0, 1];
    c[0] += now as u32 & !1;
    hw(|h| h.ceiling = c);
}
/// The step the clock controller really runs, and the one the service says.
#[cfg(fogona_gpu_governor)]
fn steps() -> (u32, u32) {
    let khz = hw(|h| h.clocks.khz());
    (match khz { 0..=320_100 => 0, 600_000 => 1, _ => 2 }, word(HANDOFF_PA + 0x480))
}
#[cfg(fogona_gpu_governor)]
impl Phone {
    /// `n` whole frames of the game: a draw, then its present.
    fn frames(&mut self, n: usize, step: u32) {
        for _ in 0..n {
            allow(step);
            let thread = self.draw();
            assert_eq!(self.wait_for(thread).1, 0);
            self.put(self.game, self.game.at + 256, &[self.game.target, 0, 0, 16]);
            assert_eq!(self.ioctl(self.game, PRESENT, self.game.at + 256), 0);
            // Paced by the display.
            let next = clock::now_ns().next_multiple_of(16_667_000);
            self.after(next - clock::now_ns());
        }
    }
    /// The supervisor's signal, which the service gets without a caller.
    fn poke(&mut self) {
        self.s.borrow_mut().turn(TIMER, &Message::default());
    }
}
/// A game that says nothing about clocks gets the one it needs, and only as
/// long as it needs it and the supervisor allows it.
#[cfg(fogona_gpu_governor)]
#[test]
fn a_heavy_game_is_given_the_clock_it_needs_and_no_longer() {
    let mut p = Phone::new();
    let (seen, asks) = (HANDOFF_PA + 0x480, HANDOFF_PA + 0x484);
    // Light: 4 ms of work at 320 MHz.
    hw(|h| h.work = Some((1_000, 3_000)));
    p.frames(200, 2);
    assert_eq!((steps(), word(asks) & 1), ((0, 0), 0), "and no supply is asked for");
    // Heavy: 24 ms. Without a ceiling it is only asked for.
    hw(|h| h.work = Some((4_000, 20_000)));
    p.frames(30, 0);
    assert_eq!((steps(), word(asks) & 1), ((0, 0), 1));
    p.frames(10, 2);
    assert_eq!(steps(), (2, 2));
    p.frames(300, 2);
    assert_eq!(steps(), (2, 2));

    // The ceiling closes during a draw: nothing moves until it has retired.
    allow(2);
    let thread = p.draw();
    allow(0);
    p.after(2 * MS);
    p.poke();
    assert_eq!(steps().0, 2);
    p.assert_running(hw(|h| h.kicks.len()));
    assert_eq!(p.wait_for(thread).1, 0);
    assert_eq!(steps(), (0, 0));
    p.assert_idle();

    // A page nobody renews is a closed one.
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    hw(|h| h.ceiling[8] = 0);
    hw(|h| h.ceiling[7] = 1);
    p.after(1600 * MS);
    p.poke();
    assert_eq!(steps(), (0, 0));

    // A pause: the supervisor's signal finds it.
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    p.after(260 * MS);
    allow(2);
    p.poke();
    assert_eq!(steps(), (0, 0));

    // A hang that ends the GPU's service. The clock does not stay behind.
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    allow(2);
    hw(|h| (h.trouble.hang, h.trouble.halt_stuck) = (true, true));
    let thread = p.draw();
    assert_eq!(p.wait_for(thread).1, ENODEV);
    p.poke();
    assert_eq!(steps(), (0, 0));
    assert_eq!(word(seen), 0);
}
/// Another app's work, uploads and Display's copies earn nobody a clock; and a
/// new service starts at the base wherever the last one died.
#[cfg(fogona_gpu_governor)]
#[test]
fn a_closed_game_and_a_new_service_are_at_the_base() {
    let mut p = Phone::new();
    hw(|h| h.work = Some((4_000, 20_000)));
    // Draws that are never shown.
    for _ in 0..100 {
        allow(2);
        let thread = p.draw();
        assert_eq!(p.wait_for(thread).1, 0);
    }
    assert_eq!((steps(), word(HANDOFF_PA + 0x484) & 1), ((0, 0), 0));
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    // The service dies here, and its successor has read no ceiling yet.
    hw(|h| h.ceiling = [0; 16]);
    p.s.borrow_mut().gpu.governor = gpu_governor::Board::new();
    Gpu::wake();
    p.s.borrow_mut().gpu.governor_start();
    assert_eq!(steps(), (0, 0));
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    // Closed: at the base in the same turn.
    p.w.app(p.game.app).close(p.game.fd);
    assert_eq!(p.count(proto::OP_3D_DESTROY_CLIENT), 1);
    assert_eq!(steps(), (0, 0));
}
/// The core's clock is closed while the service sleeps with nothing to do, and
/// never while a draw is out or a game holds a faster step. (That nothing is
/// read of the GPU meanwhile, the model checks in every test here.)
#[cfg(fogona_gpu_governor)]
#[test]
fn an_idle_gpu_has_its_clock_closed() {
    let fed = || hw(|h| h.clocks.fed == [1; 2]);
    let mut p = Phone::new();
    let thread = p.draw();
    assert!(fed(), "a draw is out");
    assert_eq!(p.wait_for(thread).1, 0);
    p.poke();
    assert!(!fed(), "nothing left to do");
    hw(|h| h.work = Some((4_000, 20_000)));
    p.frames(40, 2);
    assert_eq!((steps(), fed()), ((2, 2), true));
    p.w.app(p.game.app).close(p.game.fd);
    assert_eq!((steps(), fed()), ((0, 0), false));
}
/// An error interrupt with no draw out: the clock comes down although the GPU
/// is idle and well again by the time anyone looks.
#[cfg(fogona_gpu_governor)]
#[test]
fn an_error_costs_the_game_its_step() {
    let mut p = Phone::new();
    hw(|h| h.work = Some((4_000, 20_000)));
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    allow(2);
    p.s.borrow_mut().gpu.err_irq_count += 1;
    p.poke();
    assert_eq!(steps(), (0, 0));
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
}
/// A game that needs half of each refresh at the base asks for the supply, and
/// one signal of the supervisor's after it stops it no longer does.
#[cfg(fogona_gpu_governor)]
#[test]
fn a_paused_game_gives_up_the_supply() {
    let mut p = Phone::new();
    let asks = HANDOFF_PA + 0x484;
    hw(|h| h.work = Some((4_000, 7_000)));
    p.frames(40, 2);
    assert_eq!((steps(), word(asks) & 1), ((0, 0), 1));
    p.after(1100 * MS);
    p.poke();
    assert_eq!((steps(), word(asks) & 1), ((0, 0), 0));
}

/// The meter's own words for a draw: the kick to the sight of the fence, and
/// that to the result here. What the submit cost is in neither.
#[cfg(gpu_async_meter)]
#[test]
fn the_meter_counts_from_the_kick_and_from_the_fence() {
    let mut p = Phone::new();
    let first = p.draw();
    assert_eq!(p.wait_for(first).1, 0);
    gpu::draw_meter::with(|m| m.report());
    hw(|h| h.switch_ns = 2 * MS);
    let start = clock::now_ns();
    let thread = p.draw();
    let kick = hw(|h| *h.kicks.last().unwrap());
    assert_eq!(kick, start + 2 * MS);
    let (end, r) = p.wait_for(thread);
    assert_eq!(r, 0);
    let report = gpu::draw_meter::with(|m| m.report());
    let words: Vec<u64> = report.split_whitespace().skip(3).take(5).map(|w| w.parse().unwrap()).collect();
    let (seen, lag) = (DRAW_NS / 1000, (end - kick - DRAW_NS) / 1000);
    assert!(lag >= 2000, "the retirement is in it");
    assert_eq!((words, report.lines().count()), (vec![1, seen, seen, lag, lag], 1), "{report}");
}
