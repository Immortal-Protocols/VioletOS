"""Host test of how the Open Runtime parks a thread for the GPU and answers it.

mod.rs, syscall.rs and device.rs do not build for a host. This takes the text
of the functions a parked GPU ioctl passes through (`finish`, `interrupt`,
`interruptible`, `next_handled`, `wake`, `gpu_tick`, `gpu_turns`, `Wait`
itself) out of the shipped files and runs it as it is, with the shipped
signal.rs, lifecycle.rs and gpu_lane.rs.
Only the kernel calls, the GPU's answers and app memory are fakes. The rest of
the path is in tests/integration/scenarios/gpu_joined.rs."""
from pathlib import Path
import re, subprocess, sys, tempfile, unittest
ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'tools'))
from run_unit_tests import resolve_rustc


def block(name, start):
    """The item of runtime/open/`name` that starts with `start`, to its closing brace."""
    text = (ROOT / 'runtime/open' / name).read_text()
    assert text.count(start) == 1, (name, start, text.count(start))
    a = text.index(start)
    end = text.index('{', a) + 1
    depth = 1
    while depth:
        depth += {'{': 1, '}': -1}.get(text[end], 0)
        end += 1
    return text[a:end]


SOURCE = r'''
#![allow(dead_code, unused, non_snake_case)]
extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;
#[path = "ROOT/runtime/open/signal.rs"]
mod signal;
#[path = "ROOT/runtime/open/lifecycle.rs"]
mod lifecycle;
mod vma { pub type Va = u64; }
use vma::Va;
mod policy { #[derive(Clone)] pub struct Cap; }
mod trusted_ui { pub const RESTART: i32 = i32::MIN; }
mod memory { pub fn new_call() {} }
mod device { pub struct OpenFile; }
type FileRef = Rc<RefCell<device::OpenFile>>;
mod contain { pub struct S; pub static STATE: S = S; impl S { pub fn serve(&self, i: usize) { super::did(format!("serve {i}")) } pub fn done(&self) {} } }
mod syscall { pub const EFAULT: i32 = -14; }
mod gpu {
    use super::*;
    pub const DRAW_ANSWER: Va = 72;
    pub struct Finished { pub token: u64, pub result: Result<[u8; 8], i32> }
    pub enum Answer { Done(i32), Draw(u64), Turn(u64), Vsync { after: u64, deadline: u64 } }
    pub mod gpu_lifetime { #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Stamp { pub incarnation: u32, pub reset: u32 } }
    #[path = "ROOT/runtime/open/gpu_lane.rs"]
    pub mod gpu_lane;
    std::thread_local! { static LANE: RefCell<gpu_lane::Lane> = const { RefCell::new(gpu_lane::Lane::new()) }; }
    pub fn lane<R>(f: impl FnOnce(&mut gpu_lane::Lane) -> R) -> R { LANE.with(|l| f(&mut l.borrow_mut())) }
    pub fn turns() -> bool { lane(|l| l.turns()) }
    pub fn hold() { lane(|l| l.hold()) }
    pub const DRAW: u32 = 0x8a;
    /// gpu.rs's gate, and calls that only say they were made.
    pub struct GpuClient(pub u32);
    impl GpuClient {
        pub fn ioctl(&mut self, _: &mut Runtime, i: usize, cmd: u32, ptr: Va) -> Answer {
            let draw = cmd == DRAW;
            if !lane(|l| l.open(draw)) { return Answer::Turn(lane(|l| l.park(draw))) }
            did(format!("call {cmd:#x} of client {} for app {i}", self.0));
            if draw { Answer::Draw(lane(|l| l.submitted(0, self.0, 1, None))) } else { Answer::Done(cmd as i32) }
        }
    }
    std::thread_local! { pub static ENDS: std::cell::RefCell<Option<Finished>> = const { std::cell::RefCell::new(None) }; }
    pub fn collect(_: u64, _: bool) -> Option<Finished> { ENDS.with(|e| e.borrow_mut().take()) }
    pub fn retry_retirements() { did("retire") }
}
/// What was done, in order.
std::thread_local! { static DID: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) }; }
fn did(s: impl Into<String>) { DID.with(|d| d.borrow_mut().push(s.into())) }
fn done() -> Vec<String> { DID.with(|d| core::mem::take(&mut *d.borrow_mut())) }
mod sys {
    use super::did;
    pub const MR_SP: usize = 9; pub const MR_LR: usize = 10; pub const MR_SYSCALL: usize = 12;
    #[derive(Default)] pub struct Regs { pub cpsr: u32 }
    pub fn mcs() -> bool { false }
    pub fn now_ns() -> u64 { 0 }
    pub fn save_caller(r: u32) -> Result<(), ()> { did(format!("saved {r}")); Ok(()) }
    pub fn reply(m: &[u32; 9]) { did(format!("reply {}", m[0] as i32)) }
    pub fn send(r: u32, m: &[u32]) { did(match m { [] => format!("restart {r}"), m => format!("answer {r}: {}", m[0] as i32) }) }
    pub fn tcb_read(_: u32) -> Result<Regs, ()> { Ok(Regs::default()) }
    pub fn delete(_: u32) { panic!() }
    pub fn widened(_: Option<u32>, _: &[u32; 9]) -> [u64; 16] { [0; 16] }
}
const MR_CPSR: usize = 11;
const EAGAIN: i32 = -11;
const EINTR: i32 = -4;
const PAGE_RESUME: i32 = i32::MIN;
use signal::Info;
use Outcome::*;
enum Via { Saved(u32) }
fn app_siginfo(_: &Info) -> [u8; 128] { [0; 128] }
fn ctx_of(_: &sys::Regs) -> signal::Context { signal::Context { r: [0; 13], sp: 0, lr: 0, pc: 0, cpsr: 0 } }

struct Thread { alive: bool, tcb: u32, saved: [u32; 9], reply: Option<u32>, wait: Option<Wait>, deadline: Option<u64>, sig: signal::Thread<()> }
struct App { threads: Vec<Thread>, sig: signal::Proc<()>, frozen: Option<()>, life: lifecycle::Life }
struct Kernel(u32);
impl Kernel {
    fn slot(&mut self) -> u32 { self.0 += 1; self.0 }
    fn release(&mut self, _: u32) {}
    fn reply_done(&mut self, _: u32) {}
    fn refill_reply(&mut self) -> Result<(), ()> { Ok(()) }
}
struct Runtime { apps: Vec<Option<App>>, k: Kernel, writable: bool }
impl Runtime {
    fn wr(&mut self, i: usize, at: Va, b: &[u8]) -> bool { did(format!("write app {i} at {at:#x}: {b:?}")); self.writable }
    fn file_wait(&mut self, _: usize, _: usize) {}
    fn clear_motion_retry(&mut self) { did("motion") }
    fn terminate(&mut self, _: usize, _: usize, _: u32, _: bool) { panic!() }
    fn put_timespec(&mut self, _: usize, _: Va, _: u64, _: bool) {}
    fn resume(&mut self, _: usize, _: usize, ctx: signal::Context) { did(format!("handler, then {}", ctx.r[0] as i32)) }
    fn resume_via(&mut self, _: usize, _: usize, ctx: signal::Context, _: Via, _: Option<Info>, _: &signal::Trap) { did(format!("handler, then {}", ctx.r[0] as i32)) }
    /// syscall.rs `ioctl`, from the client's answer on.
    fn ioctl(client: Rc<RefCell<gpu::GpuClient>>, cmd: u32, answer: gpu::Answer, ptr: Va) -> Outcome {
        @MATCH@
    }
@METHODS@
}
#[derive(Clone)]
@WAIT@
@WAITIMPL@
@OUTCOME@

const USR1: u32 = 10;
const PTR: Va = 0x7_0000_1000;
fn phone(flags: u32) -> Runtime {
    let app = |_| {
        let mut sig = signal::Proc::new(1);
        sig.set_action(USR1, signal::Action { handler: 0x1000, flags, ..Default::default() });
        let threads = (0..3).map(|n| Thread { alive: true, tcb: n, saved: [0; 9], reply: None, wait: None, deadline: None, sig: signal::Thread::new(0) }).collect();
        Some(App { threads, sig, frozen: None, life: Default::default() })
    };
    done();
    gpu::lane(|l| *l = gpu::gpu_lane::Lane::new());
    Runtime { apps: (0..3).map(app).collect(), k: Kernel(100), writable: true }
}
impl Runtime {
    fn t(&mut self, i: usize, slot: usize) -> &mut Thread { &mut self.apps[i].as_mut().unwrap().threads[slot] }
    fn signal(&mut self, i: usize, slot: usize) { self.t(i, slot).sig.pending.push(Info { signo: USR1, code: 0, a: 0, b: 0, c: 0 }) }
    fn call(&mut self, i: usize, slot: usize, answer: gpu::Answer) {
        let mut mrs = [0; 16];
        mrs[7] = 54;
        let client = Rc::new(RefCell::new(gpu::GpuClient(i as u32 * 10 + slot as u32)));
        self.finish(i, slot, &mrs, [0, 0, 0, 0, 0, 0, 0, 54, 0x2000], Runtime::ioctl(client, 1, answer, PTR));
    }
    /// An ioctl as syscall.rs makes it.
    fn make(&mut self, i: usize, slot: usize, cmd: u32) {
        let client = Rc::new(RefCell::new(gpu::GpuClient(i as u32 * 10 + slot as u32)));
        let answer = client.borrow_mut().ioctl(self, i, cmd, PTR);
        let mut mrs = [0; 16];
        mrs[7] = 54;
        self.finish(i, slot, &mrs, [0; 9], Runtime::ioctl(client, cmd, answer, PTR));
    }
    /// The draw on the GPU ends; its thread is told.
    fn retired(&mut self) {
        let token = gpu::lane(|l| { let f = l.due(u64::MAX).unwrap(); l.finished(); f.token });
        assert!(self.ends(token, Ok([1; 8])));
    }
    /// The calls the runtime makes in one pass.
    fn pass(&mut self) -> Vec<String> {
        done();
        self.gpu_turns();
        done().into_iter().filter(|d| d.starts_with("call") || d.starts_with("answer")).collect()
    }
    fn ends(&mut self, token: u64, result: Result<[u8; 8], i32>) -> bool {
        gpu::ENDS.with(|e| *e.borrow_mut() = Some(gpu::Finished { token, result }));
        self.gpu_tick(false)
    }
}

/// With SA_RESTART or without, before the call waits or while it does.
#[test] fn a_signal_never_ends_a_gpu_wait() {
    for flags in [0, signal::SA_RESTART] {
        for early in [true, false] {
            for draw in [true, false] {
                let mut rt = phone(flags);
                if early { rt.signal(0, 1) }
                rt.call(0, 1, if draw { gpu::Answer::Draw(7) } else { gpu::Answer::Turn(9) });
                if !early { rt.signal(0, 1) }
                rt.interrupt(0, 1);
                assert_eq!(done(), ["saved 101"], "flags {flags:#x} early {early} draw {draw}");
                assert!(rt.t(0, 1).wait.as_ref().is_some_and(|w| w.on_gpu()));
                assert_eq!(rt.t(0, 1).sig.pending.len(), 1, "it is delivered after the call");
            }
        }
    }
    // The same signal does end a wait it may end.
    let mut rt = phone(0);
    rt.signal(0, 1);
    rt.finish(0, 1, &[0; 16], [0; 9], Block(Wait::Sleep, None));
    assert_eq!(done(), ["handler, then -4"]);
}

/// A vfork child may wait for its draw, which is already made.
#[test] fn a_vfork_child_waits_for_its_draw() {
    let mut rt = phone(0);
    rt.t(0, 1).sig.vfork = Some(Box::new(()));
    rt.call(0, 1, gpu::Answer::Draw(7));
    assert_eq!(done(), ["saved 101"]);
    assert!(rt.ends(7, Ok([1; 8])));
    assert!(done().contains(&"answer 101: 0".into()));
    rt.call(0, 1, gpu::Answer::Turn(9));
    assert_eq!(done(), ["saved 102"]);
    let mut rt = phone(0);
    rt.t(0, 1).sig.vfork = Some(Box::new(()));
    rt.finish(0, 1, &[0; 16], [0; 9], Block(Wait::Read { fd: 0, buf: 0, len: 0 }, None));
    assert_eq!(done(), ["reply -11"]);
}

#[test] fn the_draws_own_thread_is_answered_and_then_the_others_go_on() {
    let mut rt = phone(0);
    rt.call(1, 0, gpu::Answer::Turn(9));
    rt.call(1, 2, gpu::Answer::Draw(7));
    done();
    // A draw nobody waits for any more: another thread's token is not taken for it.
    assert!(rt.ends(6, Ok([9; 8])));
    assert_eq!(done(), ["retire", "motion"]);
    let answer = [1, 0, 0, 0, 2, 0, 0, 0];
    assert!(rt.ends(7, Ok(answer)));
    assert_eq!(done(), ["serve 1".into(), format!("write app 1 at {:#x}: {answer:?}", PTR + 72), "answer 102: 0".into(), "retire".into(), "motion".into()]);
    assert!(rt.t(1, 2).wait.is_none() && rt.t(1, 0).wait.is_some());
    assert!(!rt.gpu_tick(true), "nothing ended");
}

/// The thread whose draw ended has its next one queued already. The runtime
/// makes the parked calls itself, before it hears of that.
#[test] fn parked_calls_are_made_before_the_next_draw() {
    let mut rt = phone(0);
    rt.make(0, 0, gpu::DRAW);
    rt.make(0, 1, gpu::DRAW);
    rt.make(1, 0, 3);
    rt.make(2, 0, 4);
    assert!(rt.pass().is_empty(), "the draw still runs");
    rt.retired();
    rt.make(0, 0, gpu::DRAW);
    // The others' calls, oldest first; then the draw that waited longest.
    assert_eq!(rt.pass(), ["call 0x3 of client 10 for app 1", "answer 103: 3", "call 0x4 of client 20 for app 2", "answer 104: 4", "call 0x8a of client 1 for app 0"]);
    assert!(matches!(rt.t(0, 1).wait, Some(Wait::GpuDraw { ptr: PTR, .. })));
    assert!(rt.t(1, 0).wait.is_none() && rt.t(2, 0).wait.is_none());
    assert!(rt.pass().is_empty());
    rt.retired();
    assert!(rt.t(0, 1).wait.is_none());
    assert_eq!(rt.pass(), ["call 0x8a of client 0 for app 0"]);
    rt.retired();
    assert_eq!(gpu::lane(|l| l.next_poll()), None);
    assert!(rt.pass().is_empty());
}

/// A pass makes a few, and the loop does not sleep on the rest.
#[test] fn a_pass_makes_eight_calls() {
    let mut rt = phone(0);
    rt.make(0, 0, gpu::DRAW);
    for i in 0..3 { for slot in 1..3 { rt.make(i, slot, 3) } }
    for i in 1..3 { rt.make(i, 0, 3) }
    // (A ninth: the drawing thread's own next call.)
    gpu::lane(|l| l.finished());
    rt.t(0, 0).wait = None;
    gpu::hold();
    let client = Rc::new(RefCell::new(gpu::GpuClient(0)));
    let order = gpu::lane(|l| l.park(false));
    rt.t(0, 0).reply = Some(7);
    rt.t(0, 0).wait = Some(Wait::GpuTurn { order, client, cmd: 5, ptr: PTR });
    assert_eq!(rt.pass().iter().filter(|d| d.starts_with("call")).count(), 8);
    assert_eq!(gpu::lane(|l| l.next_poll()), Some(0));
    assert_eq!(rt.pass().iter().filter(|d| d.starts_with("call")).count(), 1);
    assert_eq!(gpu::lane(|l| l.next_poll()), None);
}

/// A frozen app's call is passed over and the others go on; it is made after
/// the thaw (`check_waiters` holds the lane for it). A thread that is gone
/// has nothing made for it.
#[test] fn frozen_and_ended_apps() {
    let mut rt = phone(0);
    rt.make(0, 0, gpu::DRAW);
    rt.make(1, 0, 3);
    rt.make(2, 0, 4);
    rt.make(2, 1, 5);
    rt.apps[1].as_mut().unwrap().life.state = lifecycle::State::Frozen;
    rt.t(2, 1).wait = None;
    rt.retired();
    assert_eq!(rt.pass().len(), 2);
    assert!(rt.pass().is_empty());
    assert_eq!(gpu::lane(|l| l.next_poll()), None, "the loop may sleep");
    assert!(rt.t(1, 0).wait.is_some());
    rt.apps[1].as_mut().unwrap().life.state = Default::default();
    gpu::hold();
    assert_eq!(rt.pass()[0], "call 0x3 of client 10 for app 1");
    rt.make(0, 0, gpu::DRAW);
    rt.make(1, 0, 3);
    rt.apps[1] = None;
    rt.retired();
    assert!(rt.pass().is_empty());
}

/// The first thread of the first app has no special place in the search.
#[test] fn a_frozen_app_in_the_first_slot() {
    let mut rt = phone(0);
    rt.make(1, 0, gpu::DRAW);
    rt.make(0, 0, 3);
    rt.apps[0].as_mut().unwrap().life.state = lifecycle::State::Frozen;
    rt.retired();
    assert!(rt.pass().is_empty());
    assert!(matches!(rt.t(0, 0).wait, Some(Wait::GpuTurn { .. })));
    rt.apps[0].as_mut().unwrap().life.state = Default::default();
    gpu::hold();
    assert_eq!(rt.pass()[0], "call 0x3 of client 0 for app 0");
}

/// The runtime faulted inside a parked call and closed its app: `turns` had
/// ended the hold, and `recover` takes it again for the others.
#[test] fn a_fault_in_a_parked_call_leaves_nobody_waiting() {
    let mut rt = phone(0);
    rt.make(0, 0, gpu::DRAW);
    rt.make(1, 0, 3);
    rt.make(2, 0, 4);
    rt.retired();
    assert!(gpu::turns());
    rt.apps[1] = None;
    assert!(rt.pass().is_empty());
    gpu::hold();
    assert_eq!(rt.pass()[0], "call 0x4 of client 20 for app 2");
}

#[test] fn a_failed_draw_a_lost_page_and_a_frozen_app() {
    let mut rt = phone(0);
    rt.call(0, 0, gpu::Answer::Draw(1));
    done();
    assert!(rt.ends(1, Err(-19)));
    assert_eq!(done(), ["serve 0", "answer 101: -19", "retire", "motion"], "nothing is written");
    rt.writable = false;
    rt.call(0, 0, gpu::Answer::Draw(2));
    assert!(rt.ends(2, Ok([0; 8])));
    assert!(done().contains(&"answer 102: -14".into()));
    rt.writable = true;
    rt.call(0, 0, gpu::Answer::Draw(3));
    rt.apps[0].as_mut().unwrap().life.state = lifecycle::State::Frozen;
    done();
    assert!(rt.ends(3, Ok([0; 8])));
    assert!(!done().iter().any(|d| d.starts_with("answer")));
    assert!(matches!(rt.t(0, 0).wait, Some(Wait::Held { result: 0 })));
}
'''


class ParkingTests(unittest.TestCase):
    def test_a_contained_fault_holds_the_lane_for_the_parked_calls(self):
        self.assertIn('gpu::hold();', block('mod.rs', '    fn recover(&mut self'))

    def test_parked_gpu_calls(self):
        methods = [('syscall.rs', '    fn ' + n + '(&') for n in ('finish', 'deliverable', 'next_handled', 'interrupted', 'interruptible', 'interrupt')]
        methods += [('syscall.rs', '    pub(crate) fn call_context('), ('mod.rs', '    pub fn wake(&mut self, index'), ('mod.rs', '    fn gpu_tick('), ('mod.rs', '    fn gpu_turns(')]
        source = SOURCE.replace('@METHODS@', '\n'.join(block(*m) for m in methods))
        source = source.replace('@MATCH@', block('syscall.rs', 'return match answer {').replace('super::gpu', 'gpu') + ';')
        source = source.replace('@WAITIMPL@', block('mod.rs', 'impl Wait {')).replace('@WAIT@', block('mod.rs', 'pub enum Wait {'))
        source = source.replace('@OUTCOME@', block('syscall.rs', 'pub enum Outcome {'))
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / 't.rs').write_text(source.replace('ROOT/', str(ROOT) + '/'))
            subprocess.run([resolve_rustc(), '--edition=2021', '--test', '--cfg', 'fogona_vulkan', p / 't.rs', '-o', p / 't'], check=True)
            subprocess.run([p / 't', '--skip', 'signal::', '--skip', 'lifecycle::', '--skip', 'gpu::'], check=True, timeout=60)

    def test_the_loop_asks_before_it_sleeps_and_motion_asks_first(self):
        """What is only a matter of where a line stands in a function that cannot be run here."""
        flat = lambda name, start: ' '.join(block(name, start).split())
        idle = flat('mod.rs', '    fn idle(')
        self.assertLess(idle.index('gpu::signalled();'), idle.index('self.gpu_tick(false);'))
        self.assertLess(idle.index('sys::receive(true)'), idle.index('gpu::signalled();'))
        run = flat('mod.rs', 'fn run(&mut self) -> !')
        self.assertLess(run.index('self.gpu_tick(handled > 0);'), run.index('self.check_waiters();'))
        self.assertLess(run.index('self.check_waiters();'), run.index('self.gpu_turns();'))
        self.assertLess(run.index('gpu::signalled();'), run.index('self.gpu_tick(handled > 0);'))
        # A parked thread is in the wait set under no key, so no pass looks at
        # it, nothing times it out and it keeps nobody awake.
        self.assertIn('Wait::GpuDraw { .. } | Wait::GpuTurn { .. } => true,', flat('mod.rs', '    fn wait_keys('))
        self.assertIn('Wait::GpuDraw { .. } | Wait::GpuTurn { .. } => None,', flat('device.rs', '    pub fn ready('))
        self.assertNotIn('Gpu', flat('mod.rs', '    fn next_wake('))
        thaw = flat('mod.rs', '    fn check_waiters(')
        self.assertIn('gpu::hold();', thaw[thaw.index('if frozen != self.frozen_seen {'):thaw.index('let due')])
        self.assertIn('if let Some(due) = gpu::next_poll() { wake = wake.min(due);', flat('mod.rs', '    fn next_wake('))
        motion = flat('device.rs', 'fn try_gpu_motion(')
        self.assertLess(motion.index('gpu::motion_waits()'), motion.index('stage_surface('))
        self.assertIn('if super::gpu::motion_waits() { return GpuMotionOutcome::Busy; }', motion)

    def test_the_gpus_badge_is_the_supervisors(self):
        sys_rs = (ROOT / 'runtime/open/sys.rs').read_text()
        supervisor = (ROOT / 'system/supervisor/supervisor.c').read_text()
        bit = re.search(r'pub const GPU_BADGE: u32 = 1 << (\d+);', sys_rs)[1]
        self.assertRegex(supervisor, r'OPEN_GPU_BADGE\s*=?\s*\(?1u?\s*<<\s*' + bit + r'\b')
        self.assertRegex(sys_rs, r'pub const NOTIFY_BADGES: u32 = [^;]*\bGPU_BADGE\b')

    def test_a_program_that_ends_gives_the_gpu_up_first(self):
        flat = lambda name, start: ' '.join(block(name, start).split())
        # Only its shared file mappings are written back before (`sync_shared`): its memory still stands.
        reap = flat('mod.rs', '    pub fn reap(')
        self.assertLess(reap.index('self.sync_shared('), reap.index('self.gpu_ended(index);'))
        self.assertLess(reap.index('self.gpu_ended(index);'), reap.index('self.apps[index].take()'))
        self.assertIn('&& !gpu::has_failed(&p["/apps/".len()..])', flat('mod.rs', '    fn warm_tick('))
        # Only an app that did start gets a clean slate (gpu.rs `gpu_started`).
        launch = flat('mod.rs', '    pub(super) fn launch_with_preset(')
        self.assertEqual(launch.count('self.gpu_started('), 1)
        self.assertRegex(launch, r'self\.gpu_started\(index, caller\); Ok\(index\) }$')
        execve = flat('syscall.rs', '    fn execve(')
        self.assertLess(execve.index('gpu::close_owner(i)'), execve.index('self.retire(i)'))


VSYNC = r'''
#![allow(dead_code, unused)]
enum Wait { Vsync { after: u64, ptr: u64, hold_motion: bool } }
#[derive(Clone, Copy)] struct Beam { frame: u64 }
struct Space; impl Space { fn write(&mut self, _: &mut (), _: &mut (), _: u64, _: &[u8]) -> bool { true } }
struct App { space: Space }
struct Runtime { foreground: Option<usize>, shown: bool, moving: bool, beam: Beam, apps: Vec<Option<App>>, k: (), pool: () }
impl Runtime {
    fn app_shown(&self) -> bool { self.shown }
    fn shell_moving(&self) -> bool { self.moving }
    fn vsync_info(&self) -> [u8; 4] { [0; 4] }
    fn ready(&mut self, i: usize, wait: &Wait) -> Option<i32> { match wait { ARM } }
}
#[test] fn t() {
    let ask = |hold_motion, ptr, front: usize, shown, moving, frame| Runtime { foreground: Some(front), shown, moving, beam: Beam { frame }, apps: vec![Some(App { space: Space })], k: (), pool: () }
        .ready(0, &Wait::Vsync { after: 10, ptr, hold_motion }).is_some();
    // A picture nobody would see waits while the shell moves, whatever the panel does.
    assert!(!ask(true, 0, 0, false, true, 10) && !ask(true, 0, 0, false, true, 38));
    // The movement over, or the app shown: at once, in the same frame.
    assert!(ask(true, 0, 0, true, false, 10) && ask(true, 0, 0, true, true, 10) && ask(true, 0, 0, false, false, 10));
    // Another app in front: at the panel's next frame.
    assert!(!ask(true, 0, 1, false, true, 10) && ask(true, 0, 1, false, true, 11));
    // An app that asked for the panel's next frame gets that.
    // Whether or not it wants the answer written (`ptr` 0 is allowed), so it never spins.
    for ptr in [0, 4096] {
        assert!(!ask(false, ptr, 0, false, true, 10) && ask(false, ptr, 0, false, true, 11));
        assert!(!ask(false, ptr, 0, true, false, 10) && !ask(false, ptr, 0, false, false, 10));
    }
}
'''


class PresentPacing(unittest.TestCase):
    def test_a_held_present_waits_by_the_shipped_rule(self):
        arm = 'Wait::Vsync { ' + block('device.rs', 'after, ptr, hold_motion } => {')
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / 't.rs').write_text(VSYNC.replace('ARM', arm))
            subprocess.run([resolve_rustc(), '--edition=2021', '--test', p / 't.rs', '-o', p / 't'], check=True)
            subprocess.run([p / 't'], check=True, timeout=60)


if __name__ == '__main__':
    unittest.main()
