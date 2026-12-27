//! The runtime's half of an asynchronous mesh draw: the shipped gpu.rs,
//! gpu_lane.rs, gpu_generation.rs and ownership.rs against a stand-in GPU
//! service that keeps to the protocol (one draw, everything but four reads
//! BUSY while it runs, services/gpu/lifetime.rs's own stamps). Parking and
//! waking are front.rs's copy of mod.rs `gpu_tick` and `gpu_turns`.
//! Built with `--cfg fogona_vulkan` only, as the 0x8a ioctl is.
use crate::kernel::clock;
use crate::open::front::PARKED;
use crate::open::gpu::{self, proto};
use crate::open::lifecycle::State;
use crate::open::syscall::{EINVAL, ENODEV};
use crate::protocol::{Message, BUSY, INVALID, OFFLINE, OK};
use crate::world::*;
use std::cell::RefCell;
use std::rc::Rc;

#[path = "../../../services/gpu/lifetime.rs"]
mod lifetime;

const MS: u64 = 1_000_000;
const DRAW_NS: u64 = 20 * MS;
const PIXEL: u32 = 0x11_22_33;

struct Service {
    generation: u32,
    ready: bool,
    /// The draw on the GPU: client, sequence, when its fence comes.
    flight: Option<(u32, u32, u64)>,
    last: Option<(u32, u32)>,
    seq: u32,
    /// The runtime's notification.
    signal: bool,
    /// As the shipped service before asynchronous draws.
    old: bool,
    /// Every call that was carried out, and every one refused for the draw.
    done: Vec<(u64, u32, u32)>,
    refused: Vec<u32>,
    polls: usize,
    kicks: Vec<u64>,
}
impl lifetime::Backend for Service {
    fn generation(&self) -> u32 {
        self.generation
    }
    fn ready(&self) -> bool {
        self.ready
    }
    fn invalidate(&mut self) {
        self.generation += 1;
    }
}
impl Service {
    fn step(&mut self) {
        if let Some((client, seq, end)) = self.flight {
            if clock::now_ns() >= end {
                (self.flight, self.last, self.signal) = (None, Some((client, seq)), true);
            }
        }
    }
    /// stop_play: the draw failed, the GPU is offline.
    fn fail(&mut self) {
        (self.flight, self.ready, self.signal) = (None, false, true);
        self.generation += 1;
    }
    fn serve(&mut self, m: &Message) -> Message {
        let reads = [proto::OP_GET_PARAM, proto::OP_3D_GET_CAPS, proto::OP_3D_GET_STATS, proto::OP_VK_POLL];
        if self.flight.is_some() && !reads.contains(&m.op) {
            self.refused.push(m.op);
            return Message::error(BUSY);
        }
        if m.op == proto::OP_VK_POLL {
            self.polls += 1;
            return match (self.flight, self.last) {
                (Some((c, s, _)), _) if (c, s) == (m.key, m.value) => Message::error(BUSY),
                (_, Some(l)) if l == (m.key, m.value) => Message::new(OK, m.value, PIXEL),
                _ => Message::error(INVALID),
            };
        }
        self.done.push((clock::now_ns(), m.op, m.key));
        match m.op {
            proto::OP_GET_PARAM => Message::new(OK, 0, 0x0601_0001),
            proto::OP_3D_CREATE_TARGET | proto::OP_3D_CREATE_BUF => Message::new(OK, self.done.len() as u32, m.value),
            proto::OP_VK_PLAY => {
                assert_eq!(m.arg, 6);
                self.seq += 1;
                self.last = None;
                self.kicks.push(clock::now_ns());
                if self.old || m.data[0] != proto::VK_PLAY_ASYNC {
                    clock::advance_ns(DRAW_NS);
                    self.last = Some((m.key, self.seq));
                    return Message::new(OK, self.seq, PIXEL);
                }
                self.flight = Some((m.key, self.seq, clock::now_ns() + DRAW_NS));
                Message::new(OK, self.seq, 0).with_arg(proto::VK_IN_FLIGHT)
            }
            _ => Message::new(OK, 0, 0),
        }
    }
}
struct Link {
    service: Rc<RefCell<Service>>,
    lifetime: lifetime::Service,
    window: Vec<u8>,
}
impl gpu::Link for Link {
    fn lifetime_protocol(&self) -> bool {
        true
    }
    fn probe(&mut self) -> bool {
        true
    }
    fn window(&mut self) -> &mut [u8] {
        &mut self.window
    }
    fn target_gpu(&mut self, _: u32, _: u32) -> Option<usize> {
        Some(0)
    }
    fn wrote(&mut self, _: u32, _: u32, _: u32, _: u32) {}
    fn show_gpu(&mut self) -> Option<u32> {
        Some(0)
    }
    fn call(&mut self, m: Message) -> Message {
        let s = &mut *self.service.borrow_mut();
        s.step();
        self.lifetime.dispatch(s, &m, |s, m| s.serve(m))
    }
}

const fn ioc(dir: u32, nr: u32, size: u32) -> u32 {
    (dir << 30) | (size << 16) | (proto::VIOLET_GPU_IOC_MAGIC << 8) | nr
}
const DRAW: u32 = ioc(3, 0x8a, 80);

struct Game {
    w: World,
    s: Rc<RefCell<Service>>,
    app: usize,
    fd: i32,
    /// A page of the app's: the draw's structure, others from +256 on.
    at: u32,
    client: u32,
    target: u32,
}
impl Game {
    fn new() -> Game {
        let mut w = World::boot(Image::new());
        // A phone that has been up for a while: a time of 0 is long ago.
        clock::set_ns(300_000 * MS);
        w.install("game", "");
        w.install("other", "");
        let s = Rc::new(RefCell::new(Service {
            generation: 1, ready: true, flight: None, last: None, seq: 0, signal: false, old: false,
            done: vec![], refused: vec![], polls: 0, kicks: vec![],
        }));
        assert!(gpu::host::set(Box::new(Link { service: s.clone(), lifetime: lifetime::Service::new(), window: vec![0; proto::WINDOW_BYTES] })));
        let app = w.open_app("game");
        let (fd, at, target) = open_gpu(&mut w, app);
        let client = s.borrow().done.last().unwrap().2;
        Game { w, s, app, fd, at, client, target }
    }
    fn ioctl(&mut self, cmd: u32, at: u32) -> i32 {
        self.w.rt.syscall(self.app, 54, [self.fd as u32, cmd, at, 0, 0, 0])
    }
    fn draw(&mut self) -> i32 {
        self.ioctl(DRAW, self.at)
    }
    fn put(&mut self, at: u32, words: &[u32]) {
        let b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        self.w.app(self.app).write_mem(at, &b);
    }
    fn answer(&mut self) -> (u32, u32) {
        let b = self.w.app(self.app).read_mem(self.at + 72, 8);
        (u32::from_le_bytes(b[..4].try_into().unwrap()), u32::from_le_bytes(b[4..].try_into().unwrap()))
    }
    /// The service's timer or interrupt, and the badge if it reaches the runtime.
    fn tick(&mut self, badge: bool) -> Option<(u32, i32)> {
        self.s.borrow_mut().step();
        if std::mem::take(&mut self.s.borrow_mut().signal) && badge {
            gpu::signalled();
        }
        self.w.rt.gpu_tick(false)
    }
    fn ops(&self, op: u32) -> usize {
        self.s.borrow().done.iter().filter(|d| d.1 == op).count()
    }
}
/// The app opens the GPU and makes a target, its draw ready at the address returned.
fn open_gpu(w: &mut World, app: usize) -> (i32, u32, u32) {
    let fd = w.app(app).open("/dev/violet/gpu", 2).unwrap();
    let at = w.app(app).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let words = |v: &[u32]| v.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
    w.app(app).write_mem(at, &words(&[192, 384, 0, 0]));
    w.app(app).ioctl(fd, ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_TARGET, 16), at).unwrap();
    let target = u32::from_le_bytes(w.app(app).read_mem(at + 12, 4).try_into().unwrap());
    w.app(app).write_mem(at, &words(&[target, 6, 0, 0]));
    (fd, at, target)
}

#[test]
fn the_draws_thread_waits_and_everyone_else_is_served() {
    let mut g = Game::new();
    let t0 = clock::now_ns();
    assert_eq!(g.draw(), PARKED);
    assert_eq!(clock::now_ns(), t0, "answered at the kick");
    let pid = g.w.app(g.app).pid() as i32;
    for ms in 1..20 {
        clock::advance_ns(MS);
        assert_eq!(g.tick(true), None, "{ms} ms");
        assert_eq!(g.w.rt.syscall(g.app, 20, [0; 6]), pid);
        assert_eq!(g.answer(), (0, 0), "nothing is written before the fence");
    }
    assert!(g.s.borrow().polls <= 6, "a poll every 4 ms: {}", g.s.borrow().polls);
    clock::advance_ns(MS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0), "the badge collects at once");
    assert_eq!(clock::now_ns(), t0 + DRAW_NS);
    assert_eq!(g.answer(), (1, PIXEL));
    assert!(g.w.rt.gpu_parked.is_empty());
    assert_eq!(g.s.borrow().kicks.len(), 1);
    // With no draw there is nothing to ask, whatever badge comes.
    let polls = g.s.borrow().polls;
    gpu::signalled();
    clock::advance_ns(100 * MS);
    assert_eq!(g.tick(true), None);
    assert_eq!((g.s.borrow().polls, gpu::next_poll()), (polls, None));
}

#[test]
fn a_lost_badge_costs_one_poll_interval() {
    let mut g = Game::new();
    let t0 = clock::now_ns();
    assert_eq!(g.draw(), PARKED);
    loop {
        clock::set_ns(gpu::next_poll().unwrap());
        if let Some((_, r)) = g.tick(false) {
            assert_eq!(r, 0);
            break;
        }
    }
    assert!(clock::now_ns() - t0 <= DRAW_NS + 4 * MS);
    assert_eq!(g.answer(), (1, PIXEL));
}

/// Nothing of a call made during a draw reaches the service before it ends;
/// each then runs once, the draw after the others.
#[test]
fn calls_made_during_a_draw_run_once_it_ends() {
    let mut g = Game::new();
    let other = g.at + 256;
    assert_eq!(g.draw(), PARKED);
    let before = g.s.borrow().done.len();
    assert_eq!(g.draw(), PARKED); // a second thread's draw
    g.put(other, &[g.target, 0, 0, 0, 0, 0, 0, 0]);
    let calls = [
        ioc(1, proto::VIOLET_GPU_IOC_NR_PRESENT, 32),
        ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16),
        0xc018_568c,
        0xc010_568b,
    ];
    for c in calls {
        assert_eq!(g.ioctl(c, other), PARKED, "{c:#x}");
    }
    // The two reads go through.
    assert_eq!(g.ioctl(ioc(2, proto::VIOLET_GPU_IOC_NR_GET_CAPS, 64), other + 128), 0);
    assert_eq!(g.ioctl(ioc(2, proto::VIOLET_GPU_IOC_NR_GET_STATS, 64), other + 128), 0);
    clock::advance_ns(10 * MS);
    assert!(g.w.rt.gpu_pass().is_empty(), "the draw still runs");
    assert_eq!(g.s.borrow().done.len(), before + 2);

    clock::advance_ns(10 * MS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    // The thread just woken draws again at once: the parked calls go first.
    assert_eq!(g.draw(), PARKED);
    assert_eq!(g.s.borrow().kicks.len(), 1);
    let ran = g.w.rt.gpu_pass();
    // (The structures are each other's here: only that they ran, once, matters.)
    assert_eq!(ran.iter().map(|r| r.1 == PARKED).collect::<Vec<_>>(), [false, false, false, false, true]);
    // The second thread's draw went; the one asked for last still waits.
    assert_eq!((g.ops(proto::OP_VK_PLAY), g.w.rt.gpu_parked.len()), (2, 2));
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    assert_eq!(g.w.rt.gpu_pass().len(), 1);
    assert_eq!(g.ops(proto::OP_VK_PLAY), 3);
    assert!(g.s.borrow().refused.is_empty(), "the runtime never asks for what would be refused");
}

/// The app ends, or closes the GPU, in the middle of its draw: its client is
/// destroyed when the draw has retired, not before, and the result goes to nobody.
#[test]
fn a_client_that_goes_mid_draw_is_destroyed_at_retirement() {
    for exit in [true, false] {
        let mut g = Game::new();
        assert_eq!(g.draw(), PARKED);
        clock::advance_ns(5 * MS);
        if exit {
            g.w.rt.end(g.app, 137);
            // Its slot goes to another app, which draws nothing yet.
            let next = g.w.open_app("other");
            assert_eq!(next, g.app, "the slot is used again");
        } else {
            assert_eq!(g.w.rt.syscall(g.app, 6, [g.fd as u32, 0, 0, 0, 0, 0]), 0);
        }
        gpu::retry_retirements();
        assert_eq!((g.ops(proto::OP_3D_DESTROY_CLIENT), g.s.borrow().refused.len()), (0, 0));
        clock::advance_ns(15 * MS);
        let woke = g.tick(true);
        assert_eq!(woke.map(|r| r.1), (!exit).then_some(0));
        let last = *g.s.borrow().done.last().unwrap();
        assert_eq!(last, (clock::now_ns(), proto::OP_3D_DESTROY_CLIENT, g.client));
        assert!(!gpu::lane_busy());
    }
}

/// A new app in the slot of one that ended mid-draw waits for its own draw.
#[test]
fn a_reused_slot_never_takes_the_old_draws_result() {
    let mut g = Game::new();
    assert_eq!(g.draw(), PARKED);
    g.w.rt.end(g.app, 137);
    let next = g.w.open_app("other");
    assert_eq!(next, g.app);
    // Its first GPU call waits for the old draw.
    let fd = g.w.app(next).open("/dev/violet/gpu", 2).unwrap();
    let at = g.w.app(next).mmap(0, 4096, 3, 0x22, -1).unwrap();
    g.w.app(next).write_mem(at, &[0xaa; 256]);
    assert_eq!(g.w.rt.syscall(next, 54, [fd as u32, DRAW, at, 0, 0, 0]), PARKED);
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true), None, "nobody waits for it");
    assert_eq!(g.w.app(next).read_mem(at, 256), [0xaa; 256]);
    let ran = g.w.rt.gpu_pass();
    assert!(g.w.rt.gpu_parked.is_empty() && ran.len() == 1 && ran[0].1 != 0);
}

#[test]
fn losing_the_front_keeps_the_true_result_and_retires_the_client() {
    let mut g = Game::new();
    // (Only a Vulkan lease retires with the front: load a program first.)
    let lib = g.at + 256;
    g.put(lib, &[g.target, 16, lib + 64, 0]);
    assert_eq!(g.ioctl(0xc010_568b, lib), 0);
    assert_eq!(g.draw(), PARKED);
    g.w.rt.set_foreground(None);
    assert_eq!((g.ops(proto::OP_3D_DESTROY_CLIENT), g.s.borrow().refused.len()), (0, 0));
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    assert_eq!(g.answer(), (1, PIXEL));
    assert_eq!(g.ops(proto::OP_3D_DESTROY_CLIENT), 1);
    assert_eq!(g.draw(), ENODEV);
}

#[test]
fn a_frozen_apps_draw_is_answered_when_it_thaws() {
    let mut g = Game::new();
    assert_eq!(g.draw(), PARKED);
    g.w.rt.apps[g.app].as_mut().unwrap().life.state = State::Frozen;
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true), None);
    assert!(!gpu::lane_busy() && g.w.rt.gpu_pass().is_empty());
    g.w.rt.apps[g.app].as_mut().unwrap().life.state = State::Foreground;
    assert_eq!(g.w.rt.gpu_pass().iter().map(|r| r.1).collect::<Vec<_>>(), [0]);
    assert_eq!(g.answer(), (1, PIXEL));
}

/// A hang takes the GPU offline: ENODEV, never a success, whoever hears of
/// it first, and no call is made to the old client again.
#[test]
fn a_failed_draw_and_a_new_generation_answer_enodev() {
    for seen_by_another_call in [false, true] {
        let mut g = Game::new();
        assert_eq!(g.draw(), PARKED);
        clock::advance_ns(5 * MS);
        g.s.borrow_mut().fail();
        if seen_by_another_call {
            assert_eq!(g.ioctl(ioc(2, proto::VIOLET_GPU_IOC_NR_GET_STATS, 64), g.at + 256), ENODEV);
        }
        assert_eq!(g.tick(true).map(|r| r.1), Some(ENODEV));
        assert_eq!(g.answer(), (0, 0));
        assert!(!gpu::lane_busy());
        assert_eq!(g.draw(), ENODEV);
        assert_eq!(g.s.borrow().kicks.len(), 1);
    }
    // The GPU was started over while the draw's result stood ready.
    let mut g = Game::new();
    assert_eq!(g.draw(), PARKED);
    clock::advance_ns(DRAW_NS);
    g.s.borrow_mut().step();
    g.s.borrow_mut().generation += 1;
    assert_eq!(g.ioctl(ioc(2, proto::VIOLET_GPU_IOC_NR_GET_STATS, 64), g.at + 256), ENODEV);
    assert_eq!(g.tick(true).map(|r| r.1), Some(ENODEV));
}

#[test]
fn a_draw_the_service_never_ends_lets_its_thread_go() {
    let mut g = Game::new();
    assert_eq!(g.draw(), PARKED);
    g.s.borrow_mut().flight.as_mut().unwrap().2 = u64::MAX;
    clock::advance_ns(1_999 * MS);
    assert_eq!(g.tick(true), None);
    clock::advance_ns(5 * MS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(ENODEV));
    assert_eq!(g.draw(), ENODEV);
}

/// Home's motion asked for the GPU during a draw: it has a pass with the GPU
/// free before the game's next draw.
#[test]
fn motion_has_its_turn_before_the_next_draw() {
    let mut g = Game::new();
    assert!(!gpu::motion_waits());
    assert_eq!(g.draw(), PARKED);
    assert!(gpu::motion_waits());
    g.w.rt.gpu_pass();
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    assert_eq!(g.draw(), PARKED);
    assert_eq!(g.s.borrow().kicks.len(), 1, "not yet");
    assert!(!gpu::motion_waits(), "the GPU is free for it");
    // (Its place in the pass is before this.)
    assert_eq!(g.w.rt.gpu_pass().len(), 1);
    assert_eq!(g.s.borrow().kicks.len(), 2);
}

/// A service that answers at retirement (as shipped before, or asked to):
/// the call answers as it always did.
#[test]
fn a_synchronous_answer_ends_the_call() {
    let mut g = Game::new();
    g.s.borrow_mut().old = true;
    let t0 = clock::now_ns();
    assert_eq!(g.draw(), 0);
    assert_eq!((clock::now_ns() - t0, g.answer()), (DRAW_NS, (1, PIXEL)));
    assert!(!gpu::lane_busy());
    g.put(g.at, &[g.target, 7]);
    assert_eq!(g.draw(), EINVAL);
    let _ = OFFLINE;
}

/// The game's thread draws again and again without another call; another
/// thread's or app's GPU call, its first draw included, goes in after one draw.
/// The next draw is always there first: it is queued while the pass runs.
#[test]
fn a_parked_call_gets_in_between_back_to_back_draws() {
    for (cmd, op) in [(ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16), proto::OP_3D_CREATE_BUF), (DRAW, proto::OP_VK_PLAY)] {
        let mut g = Game::new();
        let other = g.at + 256;
        let words = if cmd == DRAW { [g.target, 6, 0, 0] } else { [64, 1, 0, 0] };
        g.put(other, &words);
        assert_eq!(g.draw(), PARKED);
        let mut waits = std::collections::VecDeque::new();
        for _ in 0..50 {
            assert_eq!(g.ioctl(cmd, other), PARKED);
            waits.push_back(g.w.rt.gpu_parked.last().unwrap().thread);
            let before = g.ops(op);
            clock::advance_ns(DRAW_NS);
            assert_eq!(g.tick(true).map(|r| r.1), Some(0));
            assert_eq!(g.draw(), PARKED);
            let ran = g.w.rt.gpu_pass();
            assert_eq!(ran[0].0, waits.pop_front().unwrap(), "the oldest first");
            assert_eq!(g.ops(op), before + 1);
            assert!(gpu::lane_busy(), "and a draw is on the GPU again in the same pass");
            if cmd == DRAW {
                // Both threads draw in turn.
                clock::advance_ns(DRAW_NS);
                assert_eq!(g.tick(true).map(|r| r.1), Some(0));
                assert_eq!(g.w.rt.gpu_pass().len(), 1);
            }
        }
    }
}

/// More calls than one pass makes: the loop does not sleep before the last.
#[test]
fn many_parked_calls_are_made_over_several_passes() {
    let mut g = Game::new();
    let other = g.at + 256;
    g.put(other, &[64, 1, 0, 0]);
    assert_eq!(g.draw(), PARKED);
    for _ in 0..20 {
        assert_eq!(g.ioctl(ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16), other), PARKED);
    }
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    for ran in [8, 8, 4] {
        assert!(gpu::next_poll().is_some_and(|t| t <= clock::now_ns()));
        assert_eq!(g.w.rt.gpu_pass().len(), ran);
    }
    assert_eq!(gpu::next_poll(), None);
}

/// A frozen app's call is passed over, holds nobody up, and runs after the thaw.
#[test]
fn a_frozen_apps_parked_call_waits_for_the_thaw() {
    let mut g = Game::new();
    let other = g.at + 256;
    g.put(other, &[64, 1, 0, 0]);
    assert_eq!(g.draw(), PARKED);
    assert_eq!(g.ioctl(ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16), other), PARKED);
    g.w.rt.apps[g.app].as_mut().unwrap().life.state = State::Frozen;
    clock::advance_ns(DRAW_NS);
    g.tick(true);
    assert!(g.w.rt.gpu_pass().is_empty());
    assert_eq!(gpu::next_poll(), None, "the loop may sleep");
    g.w.rt.apps[g.app].as_mut().unwrap().life.state = State::Foreground;
    assert_eq!(g.w.rt.gpu_pass().iter().map(|r| r.1).collect::<Vec<_>>(), [0, 0]);
    assert!(g.w.rt.gpu_parked.is_empty());
}

/// The descriptor closed while a call on it waits: the call still runs, and
/// the client goes with it.
#[test]
fn a_parked_call_keeps_its_client_until_it_is_made() {
    let mut g = Game::new();
    let other = g.at + 256;
    g.put(other, &[64, 1, 0, 0]);
    assert_eq!(g.draw(), PARKED);
    assert_eq!(g.ioctl(ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16), other), PARKED);
    assert_eq!(g.w.rt.syscall(g.app, 6, [g.fd as u32, 0, 0, 0, 0, 0]), 0);
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    assert_eq!(g.ops(proto::OP_3D_DESTROY_CLIENT), 0);
    assert_eq!(g.w.rt.gpu_pass().iter().map(|r| r.1).collect::<Vec<_>>(), [0]);
    assert_eq!(g.s.borrow().done.last().unwrap().1, proto::OP_3D_DESTROY_CLIENT);
}

/// A forked child has the same client: its call parks behind its parent's
/// draw as a thread's does.
#[test]
fn a_shared_descriptor_parks_too() {
    let mut g = Game::new();
    let child = g.w.open_app("other");
    let shared = match &g.w.rt.apps[g.app].as_ref().unwrap().fds[g.fd as usize] {
        Some(crate::open::File::Gpu(c)) => c.clone(),
        _ => panic!(),
    };
    let fds = &mut g.w.rt.apps[child].as_mut().unwrap().fds;
    fds.push(Some(crate::open::File::Gpu(shared)));
    let fd = fds.len() as u32 - 1;
    let at = g.w.app(child).mmap(0, 4096, 3, 0x22, -1).unwrap();
    g.w.app(child).write_mem(at, &[64, 0, 0, 0, 1, 0, 0, 0]);
    g.w.front(Some(g.app));
    assert_eq!(g.draw(), PARKED);
    assert_eq!(g.w.rt.syscall(child, 54, [fd, ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16), at, 0, 0, 0]), PARKED);
    clock::advance_ns(DRAW_NS);
    assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    assert_eq!(g.w.rt.gpu_pass().iter().map(|r| r.1).collect::<Vec<_>>(), [0]);
    assert_eq!(g.s.borrow().done.last().unwrap().2, g.client);
}

/// Descriptors opened and closed during draws leave nothing behind, and do
/// not keep the mesh lease of a game that closed from the next one.
#[test]
fn closed_descriptors_do_not_delay_the_games_own_client() {
    let mut g = Game::new();
    let other = g.w.open_app("other");
    g.w.front(Some(g.app));
    let lib = g.at + 256;
    g.put(lib, &[g.target, 16, lib + 64, 0]);
    assert_eq!(g.ioctl(0xc010_568b, lib), 0);
    for _ in 0..10 {
        assert_eq!(g.draw(), PARKED);
        for _ in 0..500 {
            let fd = g.w.app(other).open("/dev/violet/gpu", 2).unwrap();
            assert_eq!(g.w.rt.syscall(other, 6, [fd as u32, 0, 0, 0, 0, 0]), 0);
        }
        clock::advance_ns(DRAW_NS);
        assert_eq!(g.tick(true).map(|r| r.1), Some(0));
    }
    let before = g.ops(proto::OP_3D_DESTROY_CLIENT);
    assert!(before <= 20, "{before}");
    assert_eq!(g.w.rt.syscall(g.app, 6, [g.fd as u32, 0, 0, 0, 0, 0]), 0);
    let gone: Vec<u32> = g.s.borrow().done.iter().filter(|d| d.1 == proto::OP_3D_DESTROY_CLIENT).map(|d| d.2).collect();
    assert!(gone[before..].contains(&g.client), "at its close");
}
