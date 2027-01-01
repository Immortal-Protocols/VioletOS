//! The one mesh draw the GPU may be running while the service takes calls.
//! Pure: gpu_mesh.rs reads the hardware once, asks `step`, and acts on it.
//! While a flight is recorded the GPU owns the mesh's memory, tables, root and
//! ring, so `allowed` admits only calls that touch none of them.
use super::proto;

/// The limits and re-check intervals the blocking wait has (gpu.rs `wait_condition`).
const FENCE_MS: u32 = 250;
const FENCE_CHECK_MS: u32 = 16;
const IDLE_MS: u32 = 100;
const IDLE_CHECK_MS: u32 = 1;
/// The badges of the service's own notification (services/gpu/process.rs).
const IRQ: u32 = 1 << 24;
const TIMER: u32 = 1 << 25;

/// Neither is 0, so that no flight is all zeros: the service's state then
/// stays in .bss and costs the catalog nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Fence = 1,
    Idle = 2,
}
#[derive(Clone, Copy)]
pub struct Flight {
    pub client: u32,
    pub handle: u32,
    pub seq: u32,
    pub generation: u32,
    /// Ticks: the call's start, the kick, and the first sight of the fence.
    pub started: u32,
    pub kicked: u32,
    pub fence_seen: u32,
    pub phase: Phase,
    pub wakes: u32,
    pub irq_wakes: u32,
    pub timer_wakes: u32,
}
/// The hardware as read once, after the clock.
#[derive(Clone, Copy)]
pub struct Seen {
    pub generation: u32,
    pub fault: bool,
    /// FENCE_TS is this draw's sequence exactly.
    pub fence: bool,
    pub idle: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Look again after this many ticks, or at the next wake.
    Wait(u32),
    Retire,
    Fail,
}
/// The last retired draw, readable until the next one is submitted.
#[derive(Clone, Copy)]
pub struct Done {
    pub client: u32,
    pub seq: u32,
    pub sample: u32,
    /// The kick to the first sight of the fence, this service's wait for the
    /// CPU included; then that to retirement.
    pub gpu_us: u32,
    pub retire_us: u32,
}

impl Flight {
    /// What was read is judged before the time: a late wake never turns a
    /// finished draw into a timeout. A wake never moves the deadline.
    pub fn step(&mut self, now: u32, tpm: u32, seen: Seen) -> Step {
        if seen.fault || seen.generation != self.generation {
            return Step::Fail;
        }
        if self.phase == Phase::Fence && seen.fence {
            self.fence_seen = now;
            self.phase = Phase::Idle;
        }
        if self.phase == Phase::Idle && seen.idle {
            return Step::Retire;
        }
        let (since, limit, check) = match self.phase {
            Phase::Fence => (self.kicked, FENCE_MS, FENCE_CHECK_MS),
            Phase::Idle => (self.fence_seen, IDLE_MS, IDLE_CHECK_MS),
        };
        let left = limit.saturating_mul(tpm).saturating_sub(now.wrapping_sub(since));
        if left == 0 {
            return Step::Fail;
        }
        Step::Wait(left.min(check.saturating_mul(tpm)))
    }
    /// Counts a wake by the notification; a caller's message is not one.
    pub fn woke(&mut self, badge: u32) {
        self.wakes += u32::from(badge & (IRQ | TIMER) != 0);
        self.irq_wakes += u32::from(badge & IRQ != 0);
        self.timer_wakes += u32::from(badge & TIMER != 0);
    }
}
pub fn us(ticks: u32, tpm: u32) -> u32 {
    (u64::from(ticks) * 1000 / u64::from(tpm.max(1))) as u32
}
/// Calls served while a draw is out: they read the service's own state, never
/// wait, and write nothing the GPU uses. Everything else is told BUSY.
pub fn allowed(op: u32) -> bool {
    match op {
        proto::OP_GET_PARAM | proto::OP_3D_GET_CAPS | proto::OP_3D_GET_STATS => true,
        #[cfg(fogona_vulkan)]
        proto::OP_VK_POLL | proto::OP_VK_SHOWN => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TPM: u32 = 19_200;
    const SEQ: u32 = 7;
    fn flight(kicked: u32) -> Flight {
        Flight {
            client: 3,
            handle: 1,
            seq: SEQ,
            generation: 5,
            started: kicked,
            kicked,
            fence_seen: kicked,
            phase: Phase::Fence,
            wakes: 0,
            irq_wakes: 0,
            timer_wakes: 0,
        }
    }
    const RUNNING: Seen = Seen { generation: 5, fault: false, fence: false, idle: false };
    const FENCED: Seen = Seen { fence: true, ..RUNNING };
    const DONE: Seen = Seen { idle: true, ..FENCED };

    #[test]
    fn no_flight_and_no_result_are_zeros() {
        assert!(unsafe { core::mem::zeroed::<Option<Flight>>() }.is_none());
        assert!(unsafe { core::mem::zeroed::<Option<Done>>() }.is_none());
    }
    #[test]
    fn a_draw_retires_at_the_fence_and_an_idle_ring() {
        let mut f = flight(0);
        assert_eq!(f.step(0, TPM, RUNNING), Step::Wait(16 * TPM));
        assert_eq!(f.step(9 * TPM, TPM, DONE), Step::Retire);
        assert_eq!(f.fence_seen, 9 * TPM);
    }
    #[test]
    fn a_fence_without_an_idle_ring_is_checked_every_millisecond() {
        let mut f = flight(0);
        assert_eq!(f.step(5 * TPM, TPM, FENCED), Step::Wait(TPM));
        // The fence stays seen; its first sight is kept.
        assert_eq!(f.step(6 * TPM, TPM, FENCED), Step::Wait(TPM));
        assert_eq!(f.fence_seen, 5 * TPM);
        assert_eq!(f.step(7 * TPM, TPM, DONE), Step::Retire);
    }
    #[test]
    fn an_idle_ring_without_the_fence_is_not_completion() {
        let idle = Seen { idle: true, ..RUNNING };
        assert_eq!(flight(0).step(TPM, TPM, idle), Step::Wait(16 * TPM));
    }
    #[test]
    fn a_lost_interrupt_costs_one_check_interval() {
        let mut f = flight(0);
        let Step::Wait(t) = f.step(0, TPM, RUNNING) else { panic!() };
        f.woke(TIMER);
        assert_eq!(f.step(t, TPM, DONE), Step::Retire);
        assert_eq!((f.wakes, f.irq_wakes, f.timer_wakes), (1, 0, 1));
    }
    #[test]
    fn early_wakes_keep_the_deadline() {
        let mut f = flight(0);
        for ms in 0..250 {
            let left = (250 - ms) * TPM;
            assert_eq!(f.step(ms * TPM, TPM, RUNNING), Step::Wait(left.min(16 * TPM)));
        }
        assert_eq!(f.step(250 * TPM, TPM, RUNNING), Step::Fail);
    }
    #[test]
    fn a_finished_draw_first_seen_late_still_retires() {
        assert_eq!(flight(0).step(900 * TPM, TPM, DONE), Step::Retire);
        // Seen late and not idle yet: the idle limit starts at that sight.
        let mut f = flight(0);
        assert_eq!(f.step(900 * TPM, TPM, FENCED), Step::Wait(TPM));
        assert_eq!(f.step(1000 * TPM - 1, TPM, FENCED), Step::Wait(1));
        assert_eq!(f.step(1000 * TPM, TPM, FENCED), Step::Fail);
        // Idle at the limit is still idle.
        let mut f = flight(0);
        f.step(0, TPM, FENCED);
        assert_eq!(f.step(100 * TPM, TPM, DONE), Step::Retire);
    }
    #[test]
    fn a_fault_or_another_generation_beats_the_fence() {
        assert_eq!(flight(0).step(1, TPM, Seen { fault: true, ..DONE }), Step::Fail);
        assert_eq!(flight(0).step(1, TPM, Seen { generation: 6, ..DONE }), Step::Fail);
        // Also after the fence was seen.
        let mut f = flight(0);
        f.step(1, TPM, FENCED);
        assert_eq!(f.step(2, TPM, Seen { fault: true, ..DONE }), Step::Fail);
    }
    #[test]
    fn the_counter_may_wrap_in_flight() {
        let start = u32::MAX - TPM;
        let mut f = flight(start);
        assert_eq!(f.step(start.wrapping_add(249 * TPM), TPM, RUNNING), Step::Wait(TPM));
        assert_eq!(f.step(start.wrapping_add(250 * TPM), TPM, RUNNING), Step::Fail);
        assert_eq!(f.step(start.wrapping_add(251 * TPM), TPM, DONE), Step::Retire);
    }
    #[test]
    fn no_clock_rate_fails_closed() {
        assert_eq!(flight(0).step(0, 0, RUNNING), Step::Fail);
        assert_eq!(us(4_800_000, TPM), 250_000);
        assert_eq!(us(1, 0), 1000);
    }
    #[test]
    fn a_callers_message_is_not_a_notification_wake() {
        let mut f = flight(0);
        f.woke(9);
        f.woke(IRQ | TIMER);
        assert_eq!((f.wakes, f.irq_wakes, f.timer_wakes), (1, 1, 1));
    }
    /// Every op of proto.rs is named here, so a new one has to be classified.
    #[test]
    fn only_reads_of_service_state_pass_during_a_draw() {
        let ops: Vec<(&str, u32)> = include_str!("../../services/gpu/proto.rs")
            .lines()
            .filter_map(|l| l.strip_prefix("pub const OP_")?.split_once(": u32 = 0x"))
            .map(|(name, v)| (name, u32::from_str_radix(v.trim_end_matches(';'), 16).unwrap()))
            .collect();
        let refused = [
            "GEM_NEW", "GEM_CLOSE", "BO_WRITE", "BO_READ", "SUBMIT", "WAIT_FENCE", "BLIT_2D", "STAGE_SURFACE",
            "MOTION_COMPOSIT", "3D_CREATE_BUF", "3D_UPLOAD_BUF", "3D_CREATE_TEX", "3D_UPLOAD_TEX", "3D_CREATE_TARGET",
            "3D_SUBMIT_PASS", "3D_PRESENT_TARGET", "3D_DESTROY_HANDLE", "3D_DESTROY_CLIENT", "VK_PLAY",
            "VK_LOAD_PROGRAM", "VK_PAIR_KEY", "VK_MESH_DATA", "VK_RECALL",
        ];
        let served = ["GET_PARAM", "3D_GET_CAPS", "3D_GET_STATS", "VK_POLL", "VK_SHOWN"];
        assert_eq!(ops.len(), refused.len() + served.len());
        for (name, op) in &ops {
            let pass = served.contains(name);
            assert!(pass || refused.contains(name), "OP_{name} is not classified");
            assert_eq!(allowed(*op), pass && (cfg!(fogona_vulkan) || !name.starts_with("VK_")), "OP_{name}");
        }
        for op in (0..0x200).chain([u32::MAX]).filter(|o| ops.iter().all(|(_, v)| v != o)) {
            assert!(!allowed(op), "unknown op {op:x}");
        }
    }
}
