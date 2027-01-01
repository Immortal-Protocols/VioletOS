//! gpu_mesh.rs `mesh_submit`, `flight_step`, `mesh_draw_sync` and `mesh_poll`
//! as shipped, on the hardware edge of gpu_async.rs. The service loop that
//! calls them is tested in services/gpu/test_gpu_service.py.
use super::*;

const CLIENT: u32 = 11;
const IRQ: u32 = 1 << 24;
const TIMER: u32 = 1 << 25;
/// How long the service waits for a GPU that does not stop.
pub(super) const HALT_NS: u64 = 110 * MS;
const COUNT_PA: u32 = HANDOFF_PA + 256;

struct Rig {
    g: Gpu,
    target: u32,
    start: u64,
    _one: std::sync::MutexGuard<'static, ()>,
}
fn rig(trouble: Trouble) -> Rig {
    let _one = ONE_SERVICE.lock().unwrap_or_else(|e| e.into_inner());
    clock::advance_ns(MS - clock::now_ns() % MS);
    let mut g = Gpu::new();
    let target = g.create_target(CLIENT, SIDE, SIDE, 0).unwrap();
    let mesh = signed_mesh();
    g.mesh_chunk(CLIENT, target, 0, &mesh).unwrap();
    let mut open = b"VKM2A610".to_vec();
    open.extend_from_slice(&(mesh.len() as u64).to_le_bytes());
    g.mesh_open(CLIENT, target, &open, None).unwrap();
    hw(|h| h.trouble = Trouble { halt_stuck: true, ..trouble });
    Rig { g, target, start: clock::now_ns(), _one }
}
impl Rig {
    fn submit(&mut self) -> Result<u32, u32> {
        self.g.mesh_submit(CLIENT, self.target)
    }
    fn at(&self) -> u64 {
        clock::now_ns() - self.start
    }
    /// The service loop with no caller: sleep, look, until the draw ended.
    fn settle(&mut self) {
        while self.g.flight.is_some() {
            let badge = self.g.flight_wait();
            self.g.flight_step(badge);
        }
    }
    /// Everything the draw used stays owned, and the root is not touched: the
    /// GPU never said that it stopped (gpu_recovery.rs has those that do).
    fn assert_failed(&mut self) {
        assert!(!self.g.ready && self.g.flight.is_none() && self.g.last.is_none());
        assert_eq!((self.g.generation, self.g.signals, self.g.timer), (2, 1, None));
        assert_eq!((self.g.mesh.owner, self.g.res[0].owner, self.g.res[0].last_fence), (CLIENT, CLIENT, 0));
        assert_eq!(dram_r32(COUNT_PA), 0, "no frame is counted");
        assert_eq!(self.g.mesh_poll(CLIENT, 1).err(), Some(INVALID));
        assert_eq!(self.submit(), Err(BUSY));
        assert_eq!(hw(|h| (h.kicks.len(), h.reset.pulses)), (1, 0));
        hw(|h| h.untouched());
    }
}

#[test]
fn a_submit_returns_at_the_kick_and_the_interrupt_retires_it() {
    let mut r = rig(Trouble::default());
    assert_eq!(r.submit(), Ok(1));
    assert_eq!(r.at(), 0);
    assert_ne!(hw(|h| h.root), NORMAL);
    assert_eq!((r.g.signals, r.g.timer), (0, Some(r.start + 16 * MS)));

    // Nothing else starts, and nothing is emitted for it.
    assert_eq!(r.submit(), Err(BUSY));
    assert_eq!(r.g.mesh_poll(CLIENT, 1).err(), Some(BUSY));
    assert_eq!(r.g.mesh_poll(CLIENT + 1, 1).err(), Some(INVALID));
    assert_eq!(r.g.mesh_poll(CLIENT, 2).err(), Some(INVALID));
    assert_eq!((hw(|h| (h.kicks.len(), h.packets.len())), r.g.next_seqno), ((1, 0), 1));

    // A caller's message, then the thermal gate's early badge: still running.
    clock::advance_ns(3 * MS);
    r.g.flight_step(9);
    r.g.flight_step(TIMER);
    assert!(r.g.flight.is_some());

    let pixel = GEM_POOL_PA + SIDE * 4 * (SIDE / 2) + 4 * (SIDE / 2);
    hw(|h| h.paints = Some((pixel, 0xff12_3456)));
    r.settle();
    assert_eq!(r.at(), DRAW_NS);
    assert_eq!((hw(|h| h.root), r.g.signals, r.g.timer), (NORMAL, 1, None));
    let done = r.g.mesh_poll(CLIENT, 1).ok().unwrap();
    assert_eq!((done.seq, done.sample, done.gpu_us, done.retire_us), (1, 0xff12_3456, 20_000, 0));
    assert_eq!(r.g.res[0].last_fence, 1);
    let words: Vec<u32> = [0, 4, 8, 16, 20, 28].iter().map(|o| dram_r32(COUNT_PA + o)).collect();
    assert_eq!(words, [1, 6, 0xff12_3456, 1, 6, CLIENT]);

    // The result stays until the next submit. Late badges do nothing.
    r.g.flight_step(IRQ | TIMER);
    assert_eq!(r.g.signals, 1);
    assert!(r.g.mesh_poll(CLIENT, 1).is_ok());
    assert_eq!(r.submit(), Ok(2));
    assert_eq!(r.g.mesh_poll(CLIENT, 1).err(), Some(INVALID));
}
#[test]
fn any_wake_retires_a_finished_draw_even_one_seen_late() {
    let mut r = rig(Trouble { lost_irq: true, ..Default::default() });
    r.submit().unwrap();
    clock::advance_ns(900 * MS);
    r.g.flight_step(9);
    assert_eq!(r.g.mesh_poll(CLIENT, 1).ok().unwrap().gpu_us, 900_000);
    assert!(r.g.ready);
}
#[test]
fn the_synchronous_draw_waits_for_the_same_retirement() {
    let mut r = rig(Trouble::default());
    assert_eq!(r.g.mesh_draw_sync(CLIENT, r.target), Ok((1, 0)));
    assert_eq!((r.at(), r.g.signals, r.g.timer), (DRAW_NS, 1, None));
    // Without the interrupt, at the next 16 ms check.
    hw(|h| h.trouble.lost_irq = true);
    assert_eq!(r.g.mesh_draw_sync(CLIENT, r.target), Ok((2, 0)));
    assert_eq!(r.at(), DRAW_NS + 32 * MS);
    hw(|h| h.trouble.hang = true);
    assert_eq!(r.g.mesh_draw_sync(CLIENT, r.target), Err(OFFLINE));
    assert_eq!(r.at(), DRAW_NS + 282 * MS + HALT_NS);
}
#[test]
fn a_hang_fails_at_the_fence_limit_and_a_busy_ring_at_the_idle_limit() {
    let mut r = rig(Trouble { hang: true, ..Default::default() });
    r.submit().unwrap();
    r.settle();
    assert_eq!(r.at(), 250 * MS + HALT_NS);
    r.assert_failed();
    assert_ne!(hw(|h| h.root), NORMAL);
    drop(r);

    let mut r = rig(Trouble { never_idle: true, ..Default::default() });
    r.submit().unwrap();
    r.settle();
    assert_eq!(r.at(), DRAW_NS + 100 * MS + HALT_NS);
    r.assert_failed();
}
#[test]
fn a_fault_or_a_new_generation_is_never_a_finished_draw() {
    for by_fault in [true, false] {
        let mut r = rig(Trouble::default());
        r.submit().unwrap();
        clock::advance_ns(DRAW_NS);
        if by_fault {
            hw(|h| h.trouble.fault = true);
        } else {
            r.g.flight.as_mut().unwrap().generation = 0;
        }
        r.g.flight_step(IRQ);
        r.assert_failed();
    }
}
#[test]
fn a_root_that_does_not_come_back_fails_the_finished_draw() {
    let mut r = rig(Trouble { stuck_restore: true, ..Default::default() });
    r.submit().unwrap();
    r.settle();
    assert_eq!(r.at(), DRAW_NS + 10 * MS + HALT_NS);
    r.assert_failed();
}
#[test]
fn no_draw_starts_or_goes_on_without_the_timer() {
    let mut r = rig(Trouble { no_timer: true, ..Default::default() });
    assert_eq!(r.submit(), Err(OFFLINE));
    assert_eq!((hw(|h| (h.kicks.len(), h.packets.len(), h.root)), r.g.next_seqno), ((0, 0, NORMAL), 0));
    assert!(r.g.ready, "nothing was started, so nothing is lost");
    hw(|h| h.trouble.no_timer = false);
    r.submit().unwrap();
    hw(|h| h.trouble.no_timer = true);
    r.g.flight_step(TIMER);
    r.assert_failed();
}
/// A fault the GPU raises at once is found by the submit's own first look:
/// the caller is told there, and nothing the draw used is given back.
#[test]
fn a_submit_that_fails_at_its_first_look_is_told_so() {
    let mut r = rig(Trouble { fault_at_kick: true, ..Default::default() });
    assert_eq!(r.submit(), Err(OFFLINE));
    r.assert_failed();
}
#[test]
fn a_refused_submit_emits_nothing() {
    let mut r = rig(Trouble::default());
    assert_eq!(r.g.mesh_submit(CLIENT + 1, r.target), Err(DENIED));
    r.g.next_seqno = u32::MAX;
    dram_w32(FENCE_TS_PA, u32::MAX);
    assert_eq!(r.submit(), Err(OFFLINE));
    assert_eq!(hw(|h| (h.kicks.len(), h.packets.len(), h.root)), (0, 0, NORMAL));
    assert!(r.g.flight.is_none() && r.g.signals == 0);
}
