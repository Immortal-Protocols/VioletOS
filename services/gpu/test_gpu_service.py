"""Host test of the shipped GPU service loop (process.rs `run`) around a draw in flight.

The shipped process.rs, proto.rs, lifetime.rs and protocol.rs run on a scripted
endpoint, with the shipped gate (gpu_flight.rs) and meter (gpu_meter.rs). Only
the hardware backend and the IPC calls are fakes; no device access."""
from pathlib import Path
import subprocess, sys, tempfile, unittest
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
from run_unit_tests import resolve_rustc

SOURCE = r'''
#![allow(dead_code, unused_variables, unused_unsafe, non_upper_case_globals, static_mut_refs)]
use std::sync::{Mutex, mpsc};
#[path = "ROOT/runtime/protocol.rs"]
mod protocol;
#[path = "ROOT/services/gpu/process.rs"]
mod process;
use process::proto;
use protocol::{Message, BUSY, DENIED, INVALID, OFFLINE, OK};

const OPEN: u32 = 9;
const DISPLAY: u32 = 5;
const IRQ: u32 = 1 << 24;
const TIMER: u32 = 1 << 25;

/// What the loop did, in order. The endpoint hands out one message per step.
static LOG: Mutex<Vec<String>> = Mutex::new(vec![]);
static NEXT: Mutex<Option<mpsc::Receiver<(u32, Message)>>> = Mutex::new(None);
static IDLE: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);
static REPLY: Mutex<Option<Message>> = Mutex::new(None);
fn log(s: impl Into<String>) { LOG.lock().unwrap().push(s.into()) }

#[no_mangle] extern "C" fn ipc_receive(slot: u32, m: &mut Message) -> u32 {
    assert_eq!(slot, 1);
    IDLE.lock().unwrap().as_ref().unwrap().send(()).unwrap();
    let next = NEXT.lock().unwrap();
    let (badge, message) = match next.as_ref().unwrap().recv() { Ok(v) => v, Err(_) => loop { std::thread::park() } };
    // The registers of a notification wake are stale, not a request.
    *m = message;
    badge
}
#[no_mangle] extern "C" fn ipc_reply(m: &mut Message) { log("reply"); *REPLY.lock().unwrap() = Some(*m); }
#[no_mangle] extern "C" fn ipc_call(_: u32, _: &mut Message) { panic!("the service calls nobody") }
#[no_mangle] extern "C" fn delay_ms(_: u32) { panic!("the service never sleeps here") }
/// Moves only while the backend works, and starts just before it wraps.
static NOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX - 700);
fn work(t: u32) { NOW.fetch_add(t, std::sync::atomic::Ordering::SeqCst); }
#[no_mangle] extern "C" fn ticks() -> u32 { NOW.load(std::sync::atomic::Ordering::SeqCst) }
#[no_mangle] static ticks_per_ms: u32 = 19200;

mod gpu_backend {
    use super::*;
    #[path = "ROOT/targets/moto-g-play-2024/gpu_flight.rs"]
    pub mod gpu_flight;
    #[path = "ROOT/targets/moto-g-play-2024/gpu_meter.rs"]
    pub mod gpu_meter;
    mod gpu_rate { pub const OFFSET: u32 = 0x300; pub const WORDS: usize = 12; }
    const HANDOFF_PA: u32 = 0;
    const GPU_IRQ_BADGE: u32 = IRQ;
    use super::ticks;
    unsafe fn worker_wait_badge(_: u32) -> u32 { panic!("the loop waits only in receive") }
    pub static mut METER: [u32; 1024] = [0; 1024];
    fn dram_w32_raw(pa: u32, v: u32) { unsafe { METER[pa as usize / 4] = v } }
    fn dram_w32(pa: u32, v: u32) { dram_w32_raw(pa, v) }
    fn dsb_sy() {}

    pub fn window() -> &'static mut [u8] { panic!("no call of these tests has a payload") }

    pub struct Gpu { ready: bool, generation: u32, seq: u32, flight: bool, last: Option<gpu_flight::Done>, pub refused_blits: u32 }
    /// What the hardware will show at the next look.
    static CALL: Mutex<Option<(bool, u32)>> = Mutex::new(None);
    pub static DONE: Mutex<Vec<(bool, u32, bool)>> = Mutex::new(vec![]);
    static FED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    fn fed() { if cfg!(fogona_gpu_governor) { assert!(FED.load(std::sync::atomic::Ordering::SeqCst), "the GPU is touched with its clock closed") } }
    pub static ENDS: Mutex<Option<bool>> = Mutex::new(None);
    type R<T> = Result<T, u32>;
    impl Gpu {
        pub const fn uninit_const() -> Self { Self { ready: false, generation: 0, seq: 0, flight: false, last: None, refused_blits: 0 } }
        pub fn init_in_place(&mut self) { self.ready = true; self.generation = 1; }
        pub fn init_after_fault(&mut self) { self.ready = true; self.generation += 1; }
        pub fn on_irq(&mut self) -> u32 { log("irq"); 0 }
        /// (gpu_recovery.rs has it with faults to mend.)
        pub fn mend(&mut self) {}
        pub fn serving(&mut self, _client: u32) {}
        pub fn take_blamed(&mut self) -> u32 { 0 }
        pub fn flight_step(&mut self, badge: u32) {
            fed();
            log("step");
            if !self.flight { return }
            match ENDS.lock().unwrap().take() {
                Some(true) => { self.last = Some(gpu_flight::Done { client: 3, seq: self.seq, sample: 0xabcd, gpu_us: 14_000, retire_us: 90 }); self.flight = false; gpu_meter::flight(100, 90, [1, 1, 0]); }
                Some(false) => { self.flight = false; self.invalidate_lifetime() }
                None => {}
            }
        }
        // gpu_governor.rs's calls, in the order the loop makes them.
        /// Closed until the first `wake`, as a service that died asleep leaves it.
        pub fn rest(&mut self) { FED.store(false, std::sync::atomic::Ordering::SeqCst); }
        pub fn wake() { FED.store(true, std::sync::atomic::Ordering::SeqCst); }
        pub fn governor_start(&mut self) { fed(); assert!(!self.ready, "before the GPU is used"); log("start") }
        pub fn govern(&mut self) { log(if self.flight { "govern skipped" } else { "govern" }) }
        pub fn governor_call(&mut self, open: bool, op: u32, _: u32) { *CALL.lock().unwrap() = Some((open, op)); }
        pub fn governor_done(&mut self, open: bool, op: u32, _: u32, ok: bool) { assert_eq!(CALL.lock().unwrap().take(), Some((open, op))); DONE.lock().unwrap().push((open, op, ok)); }
        pub fn refuses(&self, op: u32) -> bool { self.flight && !gpu_flight::allowed(op) }
        /// (This program goes straight to a surface when asked.)
        pub fn mesh_submit_to(&mut self, client: u32, _: u32, surface: u32) -> R<(u32, bool)> {
            log("submit"); work(40); if client != 3 { return Err(DENIED) }
            self.flight = true; self.last = None; self.seq += 1; Ok((self.seq, surface != 0))
        }
        pub fn recall_target(&mut self, client: u32, target: u32, surface: u32) -> R<u32> { log(&format!("recall {client} {target} {surface}")); Ok(9) }
        pub fn mesh_draw_sync(&mut self, _: u32, _: u32) -> R<(u32, u32)> { log("sync"); work(500); self.seq += 1; gpu_meter::flight(100, 90, [1, 1, 0]); Ok((self.seq, 7)) }
        pub fn mesh_poll(&self, client: u32, seq: u32) -> R<gpu_flight::Done> {
            if self.flight { return Err(if seq == self.seq { BUSY } else { INVALID }) }
            self.last.filter(|d| d.client == client && d.seq == seq).ok_or(INVALID)
        }
        pub fn lifetime_generation(&self) -> u32 { self.generation }
        pub fn lifetime_ready(&self) -> bool { self.ready }
        pub fn invalidate_lifetime(&mut self) { self.ready = false; self.generation += 1 }
        pub fn get_param(&mut self, _: u32) -> Option<u64> { log("param"); Some(0x0601_0001) }
        pub fn blit_surface_to_scanout(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<u32> { log("blit"); work(25); Ok(1) }
        pub fn blit_scanout_to_scanout(&mut self, _: u32, _: u32, _: u32) -> R<u32> { log("blit"); Ok(1) }
        pub fn destroy_client(&mut self, _: u32) -> R<()> { log("destroy"); Ok(()) }
        pub fn mesh_reserved(&self, _: u32) -> bool { false }
        // Behind the gate, or not part of these tests.
        pub fn get_3d_caps(&self) -> R<proto::Gpu3dCaps> { log("caps"); Err(OFFLINE) }
        pub fn get_3d_stats(&self) -> R<proto::Gpu3dStats> { log("stats"); Err(OFFLINE) }
        pub fn stage_open_surface(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<u32> { panic!() }
        pub fn motion_composite(&mut self, _: &proto::MotionGpuCmd) -> R<u32> { panic!() }
        pub fn create_buf(&mut self, _: u32, _: u32, _: u32) -> R<(u32, u32)> { panic!() }
        pub fn upload_buf(&self, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { panic!() }
        pub fn create_tex(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<(u32, u32)> { panic!() }
        pub fn upload_tex(&mut self, _: u32, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { panic!() }
        pub fn create_target(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<u32> { panic!() }
        pub fn mesh_chunk(&mut self, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { panic!() }
        pub fn mesh_write(&mut self, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { panic!() }
        pub fn mesh_open(&mut self, _: u32, _: u32, _: &[u8], _: Option<&[u8; 65]>) -> R<bool> { panic!() }
        pub fn play(&mut self, _: u32, _: u32, _: u32, _: &[u8]) -> R<(u32, u32)> { panic!() }
        pub fn load_program(&mut self, _: u32, _: u32, _: &[u8], _: Option<&[u8; 65]>) -> R<bool> { panic!() }
        pub fn submit_pass(&mut self, _: u32, _: u32, _: &[u8]) -> R<(u32, u32)> { panic!() }
        pub fn present_target(&mut self, _: u32, _: u32, _: u32, _: u32, _: u32) -> R<u32> { panic!() }
        pub fn destroy_handle(&mut self, _: u32, _: u32) -> R<()> { panic!() }
    }
}

struct Loop { send: mpsc::Sender<(u32, Message)>, idle: mpsc::Receiver<()>, stamp: [u8; 8] }
impl Loop {
    /// One pass of the shipped loop: what it did, and its reply if it made one.
    fn pass(&mut self, badge: u32, m: Message) -> (Vec<String>, Option<Message>) {
        LOG.lock().unwrap().clear();
        *REPLY.lock().unwrap() = None;
        self.send.send((badge, m)).unwrap();
        self.idle.recv().expect("the service loop died");
        (LOG.lock().unwrap().clone(), REPLY.lock().unwrap().take())
    }
    fn open(&mut self, op: u32, key: u32, value: u32, arg: u32, data: u8) -> (Vec<String>, Message) {
        let mut m = Message::new(op, key, value).with_arg(arg);
        m.data[0] = data;
        m.tail = self.stamp;
        let (log, reply) = self.pass(OPEN, m);
        (log, reply.expect("a caller is always answered"))
    }
    fn ends(&self, well: bool) { *gpu_backend::ENDS.lock().unwrap() = Some(well) }
}
fn meter() -> [u32; 7] { unsafe { gpu_backend::METER[0x344 / 4..0x360 / 4].try_into().unwrap() } }

// One loop, one story: the service's state is a static of its process.
#[test] fn the_loop_serves_calls_around_a_draw_in_flight() {
    let (send, next) = mpsc::channel();
    let (tell, idle) = mpsc::channel();
    *NEXT.lock().unwrap() = Some(next);
    *IDLE.lock().unwrap() = Some(tell);
    std::thread::spawn(|| process::run());
    idle.recv().unwrap();
    let mut l = Loop { send, idle, stamp: [0; 8] };
    const BIND: u32 = 0x5647_4c01;
    assert_eq!(l.open(proto::OP_GET_PARAM, BIND, 77, 0, 0).1.op, OK);
    l.stamp[0] = 77;
    l.stamp[4] = 1;

    // The old request, data[0] = 0, is answered with the finished draw.
    let (log, r) = l.open(proto::OP_VK_PLAY, 3, 1, 6, 0);
    assert_eq!((r.op, r.key, r.value, r.arg), (OK, 1, 7, 0));
    assert_eq!(log, ["step", "govern", "sync", "govern", "reply"]);
    let calls = meter()[0];
    // Calls, ticks in them, ticks in draws: as `flight` counted it, not again by the call.
    assert_eq!([meter()[1], meter()[6]], [100, 100], "the draw is counted once");

    // A refused draw leaves nothing in flight.
    assert_eq!(l.open(proto::OP_VK_PLAY, 4, 1, 6, 1).1.op, DENIED);
    assert_eq!([meter()[1], meter()[6]], [140, 140], "a refused draw is a call like any other");
    assert!(l.open(proto::OP_GET_PARAM, 3, 0, 0, 0).0.contains(&"govern".into()));

    // The new one is answered at the kick. The governor stays out of it.
    let (log, r) = l.open(proto::OP_VK_PLAY, 3, 1, 6, proto::VK_PLAY_ASYNC);
    assert_eq!((r.op, r.key, r.value, r.arg), (OK, 2, 0, proto::VK_IN_FLIGHT));
    assert_eq!(log, ["step", "govern", "submit", "govern skipped", "reply"]);
    assert_eq!(r.tail, l.stamp, "the reply carries the service's lifetime");

    // Every call that could touch the draw is refused without running.
    for op in (0..0x31).filter(|op| !gpu_backend::gpu_flight::allowed(*op)) {
        for arg in [6, 1] {
            let (log, r) = l.open(op, 3, 1, arg, 1);
            assert_eq!(r.op, BUSY, "op {op:#x}");
            assert_eq!(log, ["step", "govern skipped", "govern skipped", "reply"], "op {op:#x}");
        }
    }
    for (op, name) in [(proto::OP_GET_PARAM, "param"), (proto::OP_3D_GET_CAPS, "caps"), (proto::OP_3D_GET_STATS, "stats")] {
        assert!(l.open(op, 3, 0, 0, 0).0.contains(&name.into()));
    }
    // Display: its probe is answered, its copies are its own to make.
    let (log, r) = l.pass(DISPLAY, Message::new(proto::OP_GET_PARAM, 3, 0));
    assert_eq!((r.unwrap().value, log.contains(&"param".into())), (0x0601_0001, true));
    for target in [proto::BLIT_SCANOUT, proto::BLIT_SCANOUT_COPY] {
        let (log, r) = l.pass(DISPLAY, Message::new(proto::OP_BLIT_2D, 0, target).with_arg(8));
        assert_eq!((r.unwrap().op, log.contains(&"blit".into())), (BUSY, false));
    }
    assert_eq!(l.pass(DISPLAY, Message::new(proto::OP_VK_POLL, 3, 2)).1.unwrap().op, DENIED);
    // The governor hears who asked and how it went, never the app's word.
    let done = std::mem::take(&mut *gpu_backend::DONE.lock().unwrap());
    assert!(done.contains(&(true, proto::OP_VK_PLAY, true)) && done.contains(&(true, proto::OP_3D_PRESENT_TARGET, false)));
    assert!(done.contains(&(false, proto::OP_BLIT_2D, false)));

    // The poll never waits. A wake that shows nothing answers nobody.
    assert_eq!(l.open(proto::OP_VK_POLL, 3, 2, 0, 0).1.op, BUSY);
    let stale = Message::new(proto::OP_3D_DESTROY_CLIENT, 3, 0);
    let (log, r) = l.pass(TIMER, stale);
    assert!(r.is_none());
    assert_eq!(log, ["step", "govern skipped"]);

    // The interrupt: acknowledged, then looked at, then the thermal check.
    l.ends(true);
    let (log, r) = l.pass(IRQ | TIMER, stale);
    assert!(r.is_none());
    assert_eq!(log, ["irq", "step", "govern"]);
    let (_, r) = l.open(proto::OP_VK_POLL, 3, 2, 0, 0);
    assert_eq!((r.op, r.key, r.value), (OK, 2, 0xabcd));
    let word = |n: usize| u32::from_le_bytes(r.data[4 * n..4 * n + 4].try_into().unwrap());
    assert_eq!([word(0), word(1), word(2)], [14_000, 90, 2], "two copies of Display were refused");
    assert_eq!(l.open(proto::OP_VK_POLL, 3, 1, 0, 0).1.op, INVALID);
    assert_eq!([meter()[1], meter()[6]], [240, 240], "the submit itself is not a second draw");
    assert!(meter()[0] > calls);
    let (log, r) = l.pass(DISPLAY, Message::new(proto::OP_BLIT_2D, 0, proto::BLIT_SCANOUT).with_arg(8));
    assert_eq!((r.unwrap().op, log.contains(&"blit".into())), (OK, true));

    // A caller that comes before the interrupt retires the draw first, so its
    // own call runs at once.
    l.open(proto::OP_VK_PLAY, 3, 1, 6, 1);
    l.ends(true);
    let (log, r) = l.open(proto::OP_3D_DESTROY_CLIENT, 3, 0, 0, 0);
    assert_eq!((r.op, log), (OK, ["step", "govern", "destroy", "govern", "reply"].map(String::from).to_vec()));

    // A picture put straight into a surface is said to be, and can be called back.
    let mut to = Message::new(proto::OP_VK_PLAY, 3, 1).with_arg(6);
    to.data[0] = proto::VK_PLAY_ASYNC;
    to.data[1] = 2;
    to.tail = l.stamp;
    assert_eq!(l.pass(OPEN, to).1.unwrap().arg, proto::VK_IN_FLIGHT | proto::VK_DIRECT);
    l.ends(true);
    l.pass(IRQ, stale);
    let (log, r) = l.open(proto::OP_VK_RECALL, 3, 1, 1, 0);
    assert_eq!((r.op, r.key, log.contains(&"recall 3 1 1".into())), (OK, 9, true));
    assert_eq!(l.pass(DISPLAY, Message::new(proto::OP_VK_RECALL, 3, 1)).1.unwrap().op, DENIED);

    // That it was shown is a frame for the governor, also over the next draw.
    l.open(proto::OP_VK_PLAY, 3, 1, 6, 1);
    gpu_backend::DONE.lock().unwrap().clear();
    let (log, r) = l.open(proto::OP_VK_SHOWN, 3, 0, 0, 0);
    assert_eq!((r.op, log), (OK, ["step", "govern skipped", "govern skipped", "reply"].map(String::from).to_vec()));
    assert_eq!(l.pass(DISPLAY, Message::new(proto::OP_VK_SHOWN, 3, 0)).1.unwrap().op, DENIED);
    assert_eq!(gpu_backend::DONE.lock().unwrap()[..], [(true, proto::OP_VK_SHOWN, true), (false, proto::OP_VK_SHOWN, false)]);
    l.ends(true);
    l.pass(IRQ, stale);

    // A failed draw: the next poll says OFFLINE under a new lifetime.
    l.open(proto::OP_VK_PLAY, 3, 1, 6, 1);
    l.ends(false);
    l.pass(TIMER, stale);
    let (_, r) = l.open(proto::OP_VK_POLL, 3, 5, 0, 0);
    assert_eq!((r.op, r.tail[4]), (OFFLINE, 2));
}
'''

def block(text, start):
    assert text.count(start) == 1, start
    a = text.index(start)
    end = text.index('{', a) + 1
    depth = 1
    while depth:
        depth += {'{': 1, '}': -1}.get(text[end], 0)
        end += 1
    return text[a:end]


# gpu.rs's own allocation, over a slot table and a pool that can be full.
ALLOC = r'''
#![allow(dead_code, unused)]
mod proto { pub const MAX_3D_CLIENTS: usize = 8; pub const MAX_3D_HANDLES: usize = 16; }
const OFFLINE: u32 = 1; const BUSY: u32 = 2; const INVALID: u32 = 3;
const RES_BUF: u8 = 1; const RES_TEX: u8 = 2; const RES_TARGET: u8 = 3;
#[derive(Clone, Copy)] struct ResSlot { kind: u8, owner: u32, pa: u32, size: u32, last_fence: u32 }
impl ResSlot { const EMPTY: Self = Self { kind: 0, owner: 0, pa: 0, size: 0, last_fence: 0 }; fn in_use(&self) -> bool { self.kind != 0 } }
struct Gpu { ready: bool, clients: [u32; 8], res: [ResSlot; 16], legacy_map: u32, pool_used: u32, room: bool }
fn pa_to_va(pa: u32) -> usize { pa as usize }
fn zero_device_words(_: usize, _: u32) {}
impl Gpu {
    fn legacy_space(&mut self, _: u32) -> Option<u32> { None }
    fn alloc_pool_range(&self, _: u32, _: bool) -> Option<u32> { self.room.then_some(4096) }
    fn check_private_staging(&mut self, _: u32) -> Result<(), u32> { panic!() }
@METHODS@
}
fn gpu() -> Gpu { Gpu { ready: true, clients: [0; 8], res: [ResSlot::EMPTY; 16], legacy_map: 0, pool_used: 0, room: true } }
const BUF: ResSlot = ResSlot { kind: RES_BUF, ..ResSlot::EMPTY };

/// The runtime forgets a closed client that never got anything, so the
/// service must not keep one of its eight places for it.
#[test] fn a_refused_create_registers_no_client() {
    let mut g = gpu();
    g.room = false;
    for id in 1..100 { assert_eq!(g.alloc_res(id, 64, BUF), Err(BUSY)); }
    assert_eq!(g.clients, [0; 8]);
    let mut g = gpu();
    g.res = [ResSlot { owner: 1, ..BUF }; 16];
    assert_eq!(g.alloc_res(2, 64, BUF), Err(BUSY));
    assert_eq!(g.clients, [0; 8]);
}
#[test] fn a_ninth_client_gets_nothing() {
    let mut g = gpu();
    for id in 1..9 { assert_eq!(g.alloc_res(id, 64, BUF).unwrap().0, id); }
    assert_eq!(g.alloc_res(9, 64, BUF), Err(BUSY));
    assert_eq!((g.res.iter().filter(|r| r.in_use()).count(), g.pool_used), (8, 512));
    assert_eq!(g.alloc_res(0, 64, BUF), Err(INVALID));
}
'''


class ServiceTests(unittest.TestCase):
    def test_a_client_is_registered_with_what_it_got(self):
        gpu = (ROOT / 'targets/moto-g-play-2024/gpu.rs').read_text()
        methods = '\n'.join(block(gpu, '    fn ' + n + '(') for n in ('ensure_client', 'alloc_res'))
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / 't.rs').write_text(ALLOC.replace('@METHODS@', methods))
            subprocess.run([resolve_rustc(), '--edition=2021', '--test', '--cfg', 'fogona_vulkan', p / 't.rs', '-o', p / 't'], check=True)
            subprocess.run([p / 't'], check=True, timeout=60)

    def test_loop_gate_and_replies_with_a_draw_in_flight(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / 't.rs').write_text(SOURCE.replace('ROOT/', str(ROOT) + '/'))
            cfgs = [x for c in ('fogona_vulkan', 'fogona_gpu_rate_diag', 'fogona_gpu_governor') for x in ('--cfg', c)]
            subprocess.run([resolve_rustc(), '--edition=2021', '--test', *cfgs, p / 't.rs', '-o', p / 't'], check=True)
            subprocess.run([p / 't'], check=True, timeout=60)

    def test_warm_restart_after_service_exit(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / 't.rs').write_text(WARM_RESTART.replace('ROOT/', str(ROOT) + '/'))
            cfgs = [x for c in ('fogona_vulkan', 'fogona_gpu_rate_diag', 'fogona_gpu_governor') for x in ('--cfg', c)]
            subprocess.run([resolve_rustc(), '--edition=2021', '--test', *cfgs, p / 't.rs', '-o', p / 't'], check=True)
            # Each has a first start, so each has a process.
            for name in ('warm_restart_after_actual_thread_exit_gates_replies_and_recovers',
                         'a_first_start_recovers_a_gpu_that_was_left_halted'):
                out = subprocess.run([p / 't', '--exact', name], check=True, timeout=60, capture_output=True, text=True).stdout
                self.assertIn('1 passed', out)

WARM_RESTART = r'''
#![allow(dead_code, unused_variables, unused_unsafe, non_upper_case_globals, static_mut_refs)]
use std::sync::{Mutex, mpsc};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
#[path = "ROOT/runtime/protocol.rs"]
mod protocol;
#[path = "ROOT/services/gpu/process.rs"]
mod process;
use process::proto;
use protocol::{Message, OFFLINE, OK};

const OPEN: u32 = 9;
const DISPLAY: u32 = 5;
const IRQ: u32 = 1 << 24;
const TIMER: u32 = 1 << 25;

static LOG: Mutex<Vec<String>> = Mutex::new(vec![]);
static NEXT: Mutex<Option<mpsc::Receiver<(u32, Message)>>> = Mutex::new(None);
static IDLE: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);
static REPLIES: Mutex<Vec<Message>> = Mutex::new(vec![]);
static CRASH_ON_IRQ: AtomicBool = AtomicBool::new(false);
static CRASH_ON_PARAM: AtomicBool = AtomicBool::new(false);
static RECOVER_OK: AtomicBool = AtomicBool::new(true);
static GEN: AtomicU32 = AtomicU32::new(0);
fn log(s: impl Into<String>) { LOG.lock().unwrap().push(s.into()) }

#[no_mangle] extern "C" fn ipc_receive(slot: u32, m: &mut Message) -> u32 {
    assert_eq!(slot, 1);
    if let Some(tx) = IDLE.lock().unwrap().as_ref() {
        let _ = tx.send(());
    }
    let rx = NEXT.lock().unwrap();
    let (badge, message) = match rx.as_ref().unwrap().recv() {
        Ok(v) => v,
        Err(_) => loop { std::thread::park() },
    };
    *m = message;
    badge
}
#[no_mangle] extern "C" fn ipc_reply(m: &mut Message) {
    log(format!("reply:{}", m.op));
    REPLIES.lock().unwrap().push(*m);
}
#[no_mangle] extern "C" fn ipc_call(_: u32, _: &mut Message) { panic!("unexpected ipc_call") }
#[no_mangle] extern "C" fn delay_ms(_: u32) { panic!("unexpected delay_ms") }
#[no_mangle] extern "C" fn ticks() -> u32 { 1000 }
#[no_mangle] static ticks_per_ms: u32 = 19200;

mod gpu_backend {
    use super::*;
    #[path = "ROOT/targets/moto-g-play-2024/gpu_flight.rs"]
    pub mod gpu_flight;
    #[path = "ROOT/targets/moto-g-play-2024/gpu_meter.rs"]
    pub mod gpu_meter;
    mod gpu_rate { pub const OFFSET: u32 = 0x300; pub const WORDS: usize = 12; }
    const HANDOFF_PA: u32 = 0;
    const GPU_IRQ_BADGE: u32 = IRQ;
    use super::ticks;
    unsafe fn worker_wait_badge(_: u32) -> u32 { panic!("unexpected wait") }
    pub static mut METER: [u32; 1024] = [0; 1024];
    fn dram_w32_raw(pa: u32, v: u32) { unsafe { METER[pa as usize / 4] = v } }
    fn dram_w32(pa: u32, v: u32) { dram_w32_raw(pa, v) }
    fn dsb_sy() {}
    pub fn window() -> &'static mut [u8] { panic!("no payload") }

    static FED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    pub struct Gpu { pub ready: bool, pub dirty: bool, pub refused_blits: u32 }
    type R<T> = Result<T, u32>;
    impl Gpu {
        pub const fn uninit_const() -> Self { Self { ready: false, dirty: false, refused_blits: 0 } }
        pub fn init_in_place(&mut self) {
            assert!(!self.dirty, "fresh GPU");
            GEN.fetch_add(1, Ordering::SeqCst);
            self.ready = !LEFT_HALTED.load(Ordering::SeqCst);
            log("init_in_place");
        }
        pub fn init_after_fault(&mut self) {
            assert!(!self.dirty && !self.ready, "static GPU must be reset to uninit_const before init_after_fault");
            GEN.fetch_add(1, Ordering::SeqCst);
            self.ready = RECOVER_OK.load(Ordering::SeqCst);
            log(if self.ready { "init_after_fault:ok" } else { "init_after_fault:fail" });
        }
        pub fn on_irq(&mut self) -> u32 {
            log("irq");
            if CRASH_ON_IRQ.swap(false, Ordering::SeqCst) {
                panic!("simulated EL0 fault in IRQ");
            }
            0
        }
        pub fn mend(&mut self) {}
        pub fn serving(&mut self, _: u32) {}
        pub fn take_blamed(&mut self) -> u32 { 0 }
        pub fn flight_step(&mut self, _: u32) {}
        pub fn rest(&mut self) { FED.store(false, Ordering::SeqCst); }
        pub fn wake() { FED.store(true, Ordering::SeqCst); }
        pub fn governor_start(&mut self) { assert!(FED.load(Ordering::SeqCst), "the clock is open first"); log("governor_start"); }
        pub fn govern(&mut self) {}
        pub fn governor_call(&mut self, _: bool, _: u32, _: u32) {}
        pub fn governor_done(&mut self, _: bool, _: u32, _: u32, _: bool) {}
        pub fn refuses(&self, _: u32) -> bool { false }
        pub fn lifetime_generation(&self) -> u32 { GEN.load(Ordering::SeqCst) }
        pub fn lifetime_ready(&self) -> bool { self.ready && GEN.load(Ordering::SeqCst) != 0 }
        pub fn invalidate_lifetime(&mut self) { self.ready = false; GEN.fetch_add(1, Ordering::SeqCst); }
        pub fn get_param(&mut self, _: u32) -> Option<u64> {
            self.dirty = true;
            if CRASH_ON_PARAM.swap(false, Ordering::SeqCst) {
                panic!("simulated EL0 fault in caller IPC");
            }
            self.ready.then_some(0x0601_0001)
        }
        pub fn blit_surface_to_scanout(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<u32> { Err(OFFLINE) }
        pub fn blit_scanout_to_scanout(&mut self, _: u32, _: u32, _: u32) -> R<u32> { Err(OFFLINE) }
        pub fn stage_open_surface(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<u32> { Err(OFFLINE) }
        pub fn motion_composite(&mut self, _: &proto::MotionGpuCmd) -> R<u32> { Err(OFFLINE) }
        pub fn get_3d_caps(&self) -> R<proto::Gpu3dCaps> { Err(OFFLINE) }
        pub fn get_3d_stats(&self) -> R<proto::Gpu3dStats> { Err(OFFLINE) }
        pub fn create_buf(&mut self, _: u32, _: u32, _: u32) -> R<(u32, u32)> { Err(OFFLINE) }
        pub fn upload_buf(&mut self, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { Err(OFFLINE) }
        pub fn create_tex(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<(u32, u32)> { Err(OFFLINE) }
        pub fn upload_tex(&mut self, _: u32, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { Err(OFFLINE) }
        pub fn create_target(&mut self, _: u32, _: u32, _: u32, _: u32) -> R<u32> { Err(OFFLINE) }
        pub fn mesh_chunk(&mut self, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { Err(OFFLINE) }
        pub fn mesh_write(&mut self, _: u32, _: u32, _: u32, _: &[u8]) -> R<()> { Err(OFFLINE) }
        pub fn mesh_submit_to(&mut self, _: u32, _: u32, _: u32) -> R<(u32, bool)> { Err(OFFLINE) }
        pub fn recall_target(&mut self, _: u32, _: u32, _: u32) -> R<u32> { Err(OFFLINE) }
        pub fn mesh_draw_sync(&mut self, _: u32, _: u32) -> R<(u32, u32)> { Err(OFFLINE) }
        pub fn mesh_poll(&self, _: u32, _: u32) -> R<gpu_flight::Done> { Err(OFFLINE) }
        pub fn mesh_reserved(&self, _: u32) -> bool { false }
        pub fn play(&mut self, _: u32, _: u32, _: u32, _: &[u8]) -> R<(u32, u32)> { Err(OFFLINE) }
        pub fn mesh_open(&mut self, _: u32, _: u32, _: &[u8], _: Option<&[u8; 65]>) -> R<bool> { Err(OFFLINE) }
        pub fn load_program(&mut self, _: u32, _: u32, _: &[u8], _: Option<&[u8; 65]>) -> R<bool> { Err(OFFLINE) }
        pub fn submit_pass(&mut self, _: u32, _: u32, _: &[u8]) -> R<(u32, u32)> { Err(OFFLINE) }
        pub fn present_target(&mut self, _: u32, _: u32, _: u32, _: u32, _: u32) -> R<u32> { Err(OFFLINE) }
        pub fn destroy_handle(&mut self, _: u32, _: u32) -> R<()> { Err(OFFLINE) }
        pub fn destroy_client(&mut self, _: u32) -> R<()> { Err(OFFLINE) }
    }
}

fn spawn_service() -> (mpsc::Sender<(u32, Message)>, mpsc::Receiver<()>, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let (itx, irx) = mpsc::channel();
    *NEXT.lock().unwrap() = Some(rx);
    *IDLE.lock().unwrap() = Some(itx);
    let h = std::thread::spawn(|| process::run());
    irx.recv().unwrap();
    (tx, irx, h)
}

static LEFT_HALTED: AtomicBool = AtomicBool::new(false);

#[test]
fn warm_restart_after_actual_thread_exit_gates_replies_and_recovers() {
    // 1. Cold start and bind with nonce 1.
    let (tx, irx, h1) = spawn_service();
    assert_eq!(LOG.lock().unwrap().clone(), vec!["governor_start", "init_in_place"]);
    LOG.lock().unwrap().clear();

    tx.send((OPEN, Message::new(proto::OP_GET_PARAM, 0x5647_4c01, 1))).unwrap();
    irx.recv().unwrap();
    let bind1 = REPLIES.lock().unwrap().pop().unwrap();
    assert_eq!(bind1.op, OK);
    let stamp1 = bind1.tail;

    // 2. Crash during a synchronous OPEN caller IPC: thread exits!
    LOG.lock().unwrap().clear();
    REPLIES.lock().unwrap().clear();
    CRASH_ON_PARAM.store(true, Ordering::SeqCst);
    let mut call = Message::new(proto::OP_GET_PARAM, proto::MSM_PARAM_CHIP_ID, 0);
    call.tail = stamp1;
    tx.send((OPEN, call)).unwrap();
    assert!(h1.join().is_err(), "service thread exited on fault");
    assert!(REPLIES.lock().unwrap().is_empty(), "crashed before replying");

    // 3. Supervisor warm-restarts process::run() on the same static .data/.bss.
    let (tx, irx, h2) = spawn_service();
    // Quiescence/recovery ran BEFORE unblocking the caller with OFFLINE (stamp 0,0).
    assert_eq!(LOG.lock().unwrap().clone(), vec!["init_after_fault:ok".to_string(), format!("reply:{OFFLINE}")]);
    let r = REPLIES.lock().unwrap().pop().unwrap();
    assert_eq!((r.op, r.tail), (OFFLINE, [0; 8]));

    // 4. Fresh Turns::new() accepts a new incarnation nonce (2) and serves calls.
    tx.send((OPEN, Message::new(proto::OP_GET_PARAM, 0x5647_4c01, 2))).unwrap();
    irx.recv().unwrap();
    let bind2 = REPLIES.lock().unwrap().pop().unwrap();
    assert_eq!((bind2.op, u32::from_le_bytes(bind2.tail[..4].try_into().unwrap())), (OK, 2));
    assert_eq!(u32::from_le_bytes(bind2.tail[4..].try_into().unwrap()), 2);

    // 5. Crash during a notification-only IRQ wake (caller == 0): NO spurious reply!
    LOG.lock().unwrap().clear();
    REPLIES.lock().unwrap().clear();
    CRASH_ON_IRQ.store(true, Ordering::SeqCst);
    tx.send((IRQ, Message::new(proto::OP_GET_PARAM, 0, 0))).unwrap();
    assert!(h2.join().is_err(), "service thread exited in IRQ");

    let (tx, irx, h3) = spawn_service();
    assert_eq!(LOG.lock().unwrap().clone(), vec!["irq", "init_after_fault:ok"]);
    assert!(REPLIES.lock().unwrap().is_empty(), "notification-only crash must not send a reply");

    // 6. Crash when BOTH caller and IRQ arrive together (OPEN | IRQ), and recovery FAILS (ready == false):
    //    caller MUST still get OFFLINE, and loop MUST keep answering OFFLINE without deadlock.
    LOG.lock().unwrap().clear();
    REPLIES.lock().unwrap().clear();
    RECOVER_OK.store(false, Ordering::SeqCst);
    CRASH_ON_IRQ.store(true, Ordering::SeqCst);
    tx.send((DISPLAY | IRQ, Message::new(proto::OP_GET_PARAM, proto::MSM_PARAM_CHIP_ID, 0))).unwrap();
    assert!(h3.join().is_err(), "service thread exited in caller+IRQ");

    let (tx, irx, _h4) = spawn_service();
    assert_eq!(LOG.lock().unwrap().clone(), vec!["irq".to_string(), "init_after_fault:fail".to_string(), format!("reply:{OFFLINE}")]);
    assert_eq!(REPLIES.lock().unwrap().pop().unwrap().op, OFFLINE);

    // Subsequent calls get OFFLINE (never deadlock).
    REPLIES.lock().unwrap().clear();
    tx.send((OPEN, Message::new(proto::OP_GET_PARAM, 0x5647_4c01, 3))).unwrap();
    irx.recv().unwrap();
    assert_eq!(REPLIES.lock().unwrap().pop().unwrap().op, OFFLINE);
}

#[test]
fn a_first_start_recovers_a_gpu_that_was_left_halted() {
    // The supervisor wired the system anew after the service before failed.
    LEFT_HALTED.store(true, Ordering::SeqCst);
    let (tx, irx, _h) = spawn_service();
    assert_eq!(LOG.lock().unwrap().clone(), vec!["governor_start", "init_in_place", "init_after_fault:ok"]);
    assert!(REPLIES.lock().unwrap().is_empty(), "nobody was waiting");
    tx.send((OPEN, Message::new(proto::OP_GET_PARAM, 0x5647_4c01, 1))).unwrap();
    irx.recv().unwrap();
    assert_eq!(REPLIES.lock().unwrap().pop().unwrap().op, OK);
}
'''

if __name__ == '__main__':
    unittest.main()
