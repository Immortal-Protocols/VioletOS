//! Executes the shipped queue state machine, not a scheduler reimplementation.
//! Only its parent hardware edge is mocked. All raw pointers returned below
//! address aligned, owned host allocations; no physical MMIO address is mapped.
//! This does not emulate GPU execution, SMMU enforcement or cache coherency.
#![allow(dead_code, non_upper_case_globals, unused_unsafe)]
use std::cell::RefCell;
#[path = "../../../targets/moto-g-play-2024/gpu_play.rs"]
mod shipped;
#[path = "../../../targets/moto-g-play-2024/gpu_wait.rs"]
mod gpu_wait;
use super::map as gpu_address_space;
const SMMU_CB0_FSR_OFF: usize = 0x58;
const HANDOFF_PA: u32 = 0xf103_f000;
const FENCE_TS_PA: u32 = 0xf102_8040;
const GEM_POOL_PA: u32 = 0xf340_0000;
const GEM_POOL_END: u32 = 0xf400_0000;
const RES_TARGET: u32 = 1;
const INVALID: u32 = 1;
const OFFLINE: u32 = 2;
const BUSY: u32 = 3;
const DENIED: u32 = 4;
const CP_EVENT_WRITE: u32 = 0x46;
const CP_WAIT_FOR_IDLE: u32 = 0x26;
const CP_INDIRECT_BUFFER: u32 = 0x3f;
const SIZE: u32 = 192 * 384 * 4;
const NORMAL: u64 = 0x0100_0000_f100_0000;
const ticks_per_ms: u32 = 1;

struct Memory {
    base: u32,
    words: Vec<u64>,
}
impl Memory {
    fn new(base: u32, bytes: usize) -> Self {
        Self {
            base,
            words: vec![0; bytes / 8],
        }
    }
}
struct Hardware {
    memory: Vec<Memory>,
    root: u64,
    roots: Vec<u64>,
    invalidations: Vec<u32>,
    tick: u32,
    enabled: bool,
    loader_ok: bool,
    tlb_stuck: bool,
    stuck_restore: bool,
    drop_root_write: bool,
    fence_delivery: bool,
    draw: bool,
    alpha: u32,
    fault: u32,
    fault_after_draw: u32,
    idle: bool,
    idle_after_draw: bool,
    kicks: usize,
    packets: Vec<u32>,
}
impl Hardware {
    fn new() -> Self {
        Self {
            memory: vec![
                Memory::new(0xf100_4000, 0xc000),
                Memory::new(0xf102_8000, 0x1000),
                Memory::new(HANDOFF_PA, 0x1000),
                Memory::new(0xf2c0_0000, 0x80_0000),
                Memory::new(GEM_POOL_PA, (SIZE * 2) as usize),
            ],
            root: NORMAL,
            roots: vec![],
            invalidations: vec![],
            tick: 0,
            enabled: true,
            loader_ok: true,
            tlb_stuck: false,
            stuck_restore: false,
            drop_root_write: false,
            fence_delivery: true,
            draw: true,
            alpha: 255,
            fault: 0,
            fault_after_draw: 0,
            idle: true,
            idle_after_draw: true,
            kicks: 0,
            packets: vec![],
        }
    }
    fn ptr(&mut self, pa: u32) -> usize {
        assert_eq!(pa & 3, 0);
        for m in &mut self.memory {
            if pa >= m.base && ((pa - m.base) as usize) < m.words.len() * 8 {
                return m.words.as_mut_ptr() as usize + (pa - m.base) as usize;
            }
        }
        panic!("unexpected device address {pa:x}");
    }
}
thread_local! { static HW:RefCell<Hardware> = RefCell::new(Hardware::new()); }
fn with<T>(f: impl FnOnce(&mut Hardware) -> T) -> T {
    HW.with(|h| f(&mut h.borrow_mut()))
}
fn pa_to_va(pa: u32) -> usize {
    with(|h| h.ptr(pa))
}
fn dram_r32(pa: u32) -> u32 {
    unsafe { (pa_to_va(pa) as *const u32).read_volatile() }
}
fn dram_w32(pa: u32, v: u32) {
    unsafe { (pa_to_va(pa) as *mut u32).write_volatile(v) }
}
fn dram_w32_raw(pa: u32, v: u32) {
    dram_w32(pa, v)
}
fn dsb_sy() {}
fn ticks() -> u32 {
    with(|h| {
        h.tick = h.tick.wrapping_add(1);
        h.tick
    })
}
fn mmio_byte_r64(off: usize) -> u64 {
    assert_eq!(off, 0x20);
    with(|h| h.root)
}
fn mmio_byte_w64(off: usize, v: u64) {
    assert_eq!(off, 0x20);
    with(|h| {
        h.roots.push(v);
        if !h.drop_root_write {
            h.root = v;
        }
    })
}
fn mmio_byte_r32(off: usize) -> u32 {
    with(|h| match off {
        0 => h.enabled as u32,
        0x58 => h.fault,
        0x7f4 => (h.tlb_stuck || (h.stuck_restore && h.root == NORMAL)) as u32,
        _ => panic!("unexpected MMIO read {off:x}"),
    })
}
fn mmio_byte_w32(off: usize, v: u32) {
    with(|h| match off {
        0x610 => h.invalidations.push(v),
        0x7f0 => assert_eq!(v, 0),
        _ => panic!("unexpected MMIO write {off:x}"),
    })
}
fn loader_root_verified() -> bool {
    with(|h| h.loader_ok && h.root == NORMAL)
}
fn pm4_pkt7(op: u32, count: u32) -> u32 {
    0x7000_0000 | (op << 16) | count
}
#[derive(Clone, Copy)]
struct Res {
    owner: u32,
    kind: u32,
    w_or_usage: u32,
    h: u32,
    has_depth: u32,
    size: u32,
    pa: u32,
    last_fence: u32,
    stride: u32,
}
impl Res {
    fn pitch(&self) -> u32 {
        self.stride
    }
}
struct Gpu {
    ready: bool,
    generation:u32,
    next_seqno: u32,
    comp_3d_static_ready: bool,
    clients: [u32; 8],
    play_tags: [u32; 8],
    play_programs: [u32; 8],
    res: [Res; 2],
    wedged: bool,
}
impl Gpu {
    /// A GPU that does not come back (gpu_async.rs has the other).
    fn recover(&mut self)->bool{false}
    fn invalidate_lifetime(&mut self){self.ready=false;self.generation=self.generation.checked_add(1).unwrap_or(0);}

    fn new() -> Self {
        with(|h| *h = Hardware::new());
        let r = Res {
            owner: 11,
            kind: RES_TARGET,
            w_or_usage: 192,
            h: 384,
            has_depth: 0,
            size: SIZE,
            pa: GEM_POOL_PA,
            last_fence: 0,
            stride: 768,
        };
        let mut other = r;
        other.owner = 22;
        other.pa += SIZE;
        Self {
            ready: true,
            generation:1,
            next_seqno: 0,
            comp_3d_static_ready: true,
            clients: [11, 22, 0, 0, 0, 0, 0, 0],
            play_tags: [0; 8],
            play_programs: [0; 8],
            res: [r, other],
            wedged: false,
        }
    }
    fn get_res(&self, c: u32, handle: u32) -> Result<Res, u32> {
        let r = self
            .res
            .get(handle.wrapping_sub(1) as usize)
            .ok_or(INVALID)?;
        if r.owner != c || c == 0 {
            Err(DENIED)
        } else {
            Ok(*r)
        }
    }
    fn is_wedged(&mut self) -> bool {
        self.wedged
    }
    fn poll_rb_idle_ms(&self, _ms: u32) -> bool {
        with(|h| {
            if h.kicks == 0 {
                h.idle
            } else {
                h.idle_after_draw
            }
        })
    }
    fn wait_fence_blocking(&mut self, seq:u32, timeout:u32, exact:bool)->bool {
        fake_wait(timeout, || { let n=dram_r32(FENCE_TS_PA); if exact {n==seq}else{n>=seq} })
    }
    fn wait_tlb_idle(&mut self, reg:usize)->bool { fake_wait(10, || mmio_byte_r32(reg)&1==0) }
    fn blame(&mut self) {}
    fn smmu_fsr(&mut self) -> u32 {
        with(|h| h.fault)
    }
    fn rb_emit(&mut self, v: u32) {
        with(|h| h.packets.push(v))
    }
    fn emit_fence_and_kick(&mut self, seq: u32) {
        let (q, draw, alpha, deliver) = with(|h| {
            assert_eq!(
                h.packets,
                vec![
                    pm4_pkt7(CP_EVENT_WRITE, 1),
                    0x31,
                    pm4_pkt7(CP_WAIT_FOR_IDLE, 0),
                    pm4_pkt7(CP_INDIRECT_BUFFER, 3),
                    0xf2ca_0000,
                    0,
                    248
                ]
            );
            h.packets.clear();
            h.kicks += 1;
            let q = ((h.root >> 48) - 0x101) as u32;
            assert!(q < 8);
            h.fault = h.fault_after_draw;
            (q, h.draw, h.alpha, h.fence_delivery)
        });
        let sample = 0xf2c5_8000 + q * 0xac000;
        // Verify the real state machine poisoned every byte before submission.
        for p in (sample..sample + SIZE).step_by(4) {
            assert_eq!(dram_r32(p), 0);
        }
        if draw {
            for p in (sample..sample + SIZE).step_by(4) {
                dram_w32(p, (alpha << 24) | 0x0033_2211);
            }
        }
        if deliver {
            dram_w32(FENCE_TS_PA, seq);
        }
    }
}
fn push() -> [u8; 64] {
    let mut p = [0; 64];
    p[..4].copy_from_slice(&192f32.to_le_bytes());
    p[4..8].copy_from_slice(&384f32.to_le_bytes());
    p
}
fn fill(pa: u32, value: u32) {
    for p in (pa..pa + SIZE).step_by(4) {
        dram_w32(p, value);
    }
}
fn assert_filled(pa: u32, value: u32) {
    for p in (pa..pa + SIZE).step_by(4) {
        assert_eq!(dram_r32(p), value, "pixel {p:x}");
    }
}
fn assert_failed_closed(g: &mut Gpu) {
    assert!(!g.ready);
    let before = with(|h| (h.kicks, h.roots.clone()));
    assert_eq!(g.play(11, 1, 1, &push()), Err(OFFLINE));
    assert_eq!(before, with(|h| (h.kicks, h.roots.clone())));
}

#[test]
fn shipped_queue_rejects_wrong_owner_and_invalid_requests_before_writes() {
    let mut g = Gpu::new();
    assert_eq!(g.play(22, 1, 1, &push()), Err(DENIED));
    assert_eq!(g.play(11, 0, 1, &push()), Err(INVALID));
    for n in [0, 6, u32::MAX] {
        assert_eq!(g.play(11, 1, n, &push()), Err(INVALID));
    }
    assert_eq!(g.play(11, 1, 1, &push()[..63]), Err(INVALID));
    let good = g.res[0];
    let bad = [
        Res { kind: 0, ..good },
        Res {
            w_or_usage: 193,
            ..good
        },
        Res { h: 385, ..good },
        Res {
            stride: 769,
            ..good
        },
        Res {
            has_depth: 1,
            ..good
        },
        Res {
            size: SIZE + 8,
            ..good
        },
        Res {
            pa: GEM_POOL_PA - 8,
            ..good
        },
        Res {
            pa: GEM_POOL_END - SIZE + 8,
            ..good
        },
    ];
    for r in bad {
        g.res[0] = r;
        assert_eq!(g.play(11, 1, 1, &push()), Err(INVALID));
    }
    with(|h| {
        assert_eq!(h.kicks, 0);
        assert!(h.roots.is_empty());
        assert_eq!(h.tick, 0);
    });
}
#[test]
fn same_program_has_private_globals_commands_output_and_asid() {
    let mut g = Gpu::new();
    let mut requests = [push(); 2];
    requests[0][8..12].copy_from_slice(&10f32.to_le_bytes());
    requests[1][8..12].copy_from_slice(&20f32.to_le_bytes());
    for n in 0..4u32 {
        dram_w32(0xf316_0000 + 0x20000 * n, 10 + n);
        dram_w32(0xf317_0000 + 0x20000 * n, 20 + n);
    }
    for (idx, (q, p)) in [(0, 1), (1, 1), (0, 2), (1, 2), (1, 4), (0, 4), (1, 1)]
        .into_iter()
        .enumerate()
    {
        let seq = idx as u32 + 1;
        let other = 1 - q;
        let old = g.res[other].last_fence;
        let other_push = dram_r32(0xf2ca_82a8 + other as u32 * 0xac000);
        fill(g.res[other].pa, 0x12345678);
        assert_eq!(
            g.play(g.clients[q], q as u32 + 1, p, &requests[q]),
            Ok((seq, 0xff332211))
        );
        assert_eq!(dram_r32(0xf2ca_82a8 + other as u32 * 0xac000), other_push);
        let offset = q as u32 * 0xac000;
        assert_eq!(dram_r32(0xf2c0_0000 + offset), 9 + p);
        assert_eq!(dram_r32(0xf2ca_0000 + offset), 19 + p);
        assert_eq!(
            dram_r32(0xf2ca_82a8 + offset),
            u32::from_le_bytes(requests[q][8..12].try_into().unwrap())
        );
        assert_filled(g.res[q].pa, 0xff112233);
        assert_filled(g.res[other].pa, 0x12345678);
        assert_eq!(g.res[other].last_fence, old);
        assert_eq!(g.res[q].last_fence, seq);
        assert_eq!(dram_r32(HANDOFF_PA + 256), seq);
        assert_eq!(dram_r32(HANDOFF_PA + 280), 0x101 + q as u32);
        assert_eq!(dram_r32(HANDOFF_PA + 284), g.clients[q]);
        with(|h| {
            assert_eq!(h.root, NORMAL);
            assert_eq!(h.roots[h.roots.len() - 2] >> 48, 0x101 + q as u64);
            assert!(h.invalidations.ends_with(&[0x101 + q as u32, 0x100]));
        });
    }
}

#[test]
fn last_client_close_unlinks_scrubs_and_reseeds_even_for_same_program() {
    let mut g = Gpu::new();
    g.clients.swap(0, 7);
    let region = 0xf2c0_0000 + 7 * 0xac000;
    let table = 0xf31e_0000 + 7 * 0x4000;
    dram_w32(0xf316_0000, 0xaabb);
    assert!(g.play(11, 1, 1, &push()).is_ok());
    assert_eq!(dram_r32(region), 0xaabb);
    dram_w32(region, 42);
    dram_w32(region + 0x8000, 123);
    dram_w32(region + 0x40000, 321);
    assert!(g.play(11, 1, 1, &push()).is_ok());
    assert_eq!(dram_r32(region), 42);
    assert!(g.release_play(22).is_ok());
    assert_ne!(dram_r32(table + 24), 0);
    assert!(g.release_play(11).is_ok());
    assert_eq!(dram_r32(table + 24), 0);
    assert!((region..region + 0xac000)
        .step_by(4)
        .all(|p| dram_r32(p) == 0));
    g.clients[7] = 33;
    g.res[0].owner = 33;
    assert!(g.play(33, 1, 1, &push()).is_ok());
    assert_eq!(dram_r32(region), 0xaabb);
    assert_eq!(dram_r32(region + 0x8000), 0);
    assert_eq!(dram_r32(region + 0x40000), 0);
    assert_eq!(g.play(11, 1, 1, &push()), Err(DENIED));
}

#[test]
fn missed_retirement_and_failed_restore_cannot_recycle_memory() {
    for mode in 0..6 {
        let mut g = Gpu::new();
        assert!(g.play(11, 1, 1, &push()).is_ok());
        match mode {
            0 => g.ready = false,
            1 => with(|h| h.idle_after_draw = false),
            2 => with(|h| h.fault = 1),
            3 => with(|h| h.root = 0),
            4 => g.next_seqno += 1,
            _ => g.wedged = true,
        }
        assert_eq!(g.release_play(11), Err(BUSY));
        assert_eq!(g.play_programs[0], 1);
        assert_eq!(dram_r32(0xf2c5_8000), 0xff332211);
    }
}
#[test]
fn unregistered_owner_and_unretired_switch_are_rejected() {
    let mut g = Gpu::new();
    g.clients[0] = 0;
    assert_eq!(g.play(11, 1, 1, &push()), Err(DENIED));
    g.clients[0] = 11;
    assert!(g.play(11, 1, 1, &push()).is_ok());
    g.next_seqno += 1;
    assert_eq!(g.play(11, 1, 2, &push()), Err(BUSY));
    assert_eq!(g.play_programs[0], 1);
    with(|h| assert_eq!(h.kicks, 1));
}

#[test]
fn shipped_queue_busy_preconditions_never_switch_or_submit() {
    for mode in 0..3 {
        let mut g = Gpu::new();
        match mode {
            0 => g.wedged = true,
            1 => with(|h| h.idle = false),
            _ => with(|h| h.fault = 8),
        };
        assert_eq!(g.play(11, 1, 1, &push()), Err(BUSY));
        with(|h| {
            assert_eq!(h.kicks, 0);
            assert!(h.roots.is_empty());
        });
    }
}
#[test]
fn shipped_queue_bad_baseline_and_tlb_failures_stop_before_submission() {
    for mode in 0..4 {
        let mut g = Gpu::new();
        with(|h| match mode {
            0 => h.loader_ok = false,
            1 => h.tlb_stuck = true,
            2 => h.drop_root_write = true,
            _ => h.enabled = false,
        });
        assert_eq!(g.play(11, 1, 1, &push()), Err(OFFLINE));
        with(|h| assert_eq!(h.kicks, 0));
        assert_failed_closed(&mut g);
    }
}
#[test]
fn shipped_queue_fence_timeout_does_not_restore_or_copy_uncertain_frame() {
    let mut g = Gpu::new();
    fill(g.res[0].pa, 0x1234_5678);
    with(|h| h.fence_delivery = false);
    assert_eq!(g.play(11, 1, 1, &push()), Err(OFFLINE));
    assert_failed_closed(&mut g);
    assert_filled(g.res[0].pa, 0x1234_5678);
    with(|h| {
        assert_eq!(h.roots.len(), 1);
        assert_ne!(h.root, NORMAL);
        assert!(h.tick >= 250);
    });
    assert_eq!(g.res[0].last_fence, 0);
}
#[test]
fn shipped_queue_retirement_fault_idle_and_restore_failures_are_closed() {
    for mode in 0..3 {
        let mut g = Gpu::new();
        fill(g.res[0].pa, 0x1234_5678);
        with(|h| match mode {
            0 => h.fault_after_draw = 8,
            1 => h.idle_after_draw = false,
            _ => h.stuck_restore = true,
        });
        assert_eq!(g.play(11, 1, 2, &push()), Err(OFFLINE));
        assert_failed_closed(&mut g);
        assert_filled(g.res[0].pa, 0x1234_5678);
        assert_eq!(g.res[0].last_fence, 0);
        assert_eq!(dram_r32(HANDOFF_PA + 256), 0);
    }
}
#[test]
fn shipped_queue_empty_draw_is_poisoned_and_never_published() {
    let mut g = Gpu::new();
    fill(g.res[0].pa, 0x1234_5678);
    fill(0xf2c5_8000, 0xffff_ffff);
    with(|h| h.draw = false);
    assert_eq!(g.play(11, 1, 1, &push()), Err(OFFLINE));
    assert_failed_closed(&mut g);
    assert_filled(g.res[0].pa, 0x1234_5678);
    assert_filled(0xf2c5_8000, 0);
    with(|h| assert_eq!(h.root, NORMAL));
}
#[test]
fn shipped_queue_exhausted_fence_never_kicks_or_changes_root() {
    let mut g = Gpu::new();
    g.next_seqno = u32::MAX;
    assert_eq!(g.play(11, 1, 1, &push()), Err(OFFLINE));
    with(|h| {
        assert_eq!(h.kicks, 0);
        assert!(h.roots.is_empty());
    });
    assert_eq!(g.next_seqno, u32::MAX);
}

#[test]
fn shipped_queue_timeout_is_bounded_across_clock_wrap() {
    let mut g = Gpu::new();
    let start = u32::MAX - 50;
    with(|h| {
        h.tick = start;
        h.fence_delivery = false;
    });
    assert_eq!(g.play(11, 1, 3, &push()), Err(OFFLINE));
    assert_failed_closed(&mut g);
    let elapsed = with(|h| h.tick.wrapping_sub(start));
    assert!((250..260).contains(&elapsed));
}
#[test]
fn shipped_queue_checks_active_root_again_on_later_frames() {
    let mut g = Gpu::new();
    assert!(g.play(11, 1, 1, &push()).is_ok());
    let before = with(|h| h.kicks);
    with(|h| h.root = 0x0102_0000_f100_8000);
    assert_eq!(g.play(11, 1, 2, &push()), Err(OFFLINE));
    assert_failed_closed(&mut g);
    with(|h| assert_eq!(h.kicks, before));
    assert_eq!(g.res[0].last_fence, 1);
    assert_filled(g.res[0].pa, 0xff11_2233);
}

// Synthetic layout signed with a discarded test key. Never submitted to hardware.
const TEST_PUBLIC: [u8; 65] = [
    4, 50, 140, 86, 1, 27, 185, 204, 108, 168, 5, 255, 149, 106, 93, 35, 57, 38, 25, 100, 29, 161,
    59, 6, 120, 124, 201, 128, 78, 181, 220, 92, 31, 20, 230, 155, 50, 118, 151, 176, 245, 136, 65,
    118, 107, 135, 54, 61, 133, 18, 237, 241, 104, 80, 75, 245, 24, 26, 247, 67, 18, 134, 14, 145,
    179,
];
const TEST_BLOB: [u8; 168] = [
    86, 75, 83, 49, 65, 54, 49, 48, 1, 0, 0, 0, 40, 0, 0, 0, 192, 0, 0, 0, 128, 1, 0, 0, 224, 3, 0,
    0, 160, 130, 202, 242, 49, 50, 51, 52, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 16, 241, 16, 0, 0, 0, 4, 0, 192, 242, 20, 0, 0, 0, 0, 0, 202,
    242, 24, 0, 0, 0, 144, 130, 202, 242, 19, 0, 182, 112, 148, 130, 202, 242, 0, 64, 56, 4, 43,
    105, 236, 121, 206, 13, 110, 101, 98, 70, 2, 214, 225, 87, 159, 194, 118, 196, 62, 251, 231,
    95, 223, 13, 71, 236, 106, 223, 220, 149, 52, 122, 38, 214, 88, 189, 222, 27, 79, 232, 131,
    190, 253, 178, 122, 217, 116, 131, 24, 210, 48, 173, 47, 101, 10, 110, 2, 246, 93, 77, 71, 235,
    76, 141,
];

#[test]
fn a_signature_must_match_the_production_key_or_the_approved_key() {
    let other = &crate::scenarios::gpu_async::TEST_PUBLIC;
    let check = |key: &[u8; 65]| shipped::program::Program::parse(&TEST_BLOB, key);
    assert!(shipped::authenticate(other, None, check).is_none());
    assert!(shipped::authenticate(other, Some(other), check).is_none());
    assert!(shipped::authenticate(other, Some(&TEST_PUBLIC), check).unwrap().1);
    assert!(!shipped::authenticate(&TEST_PUBLIC, Some(other), check).unwrap().1);
    let mut changed = TEST_BLOB;
    changed[100] ^= 1;
    assert!(shipped::authenticate(other, Some(&TEST_PUBLIC),
        |key| shipped::program::Program::parse(&changed, key)).is_none());
}

#[test]
fn compiler_signature_binds_header_code_and_data_before_gpu_write() {
    let mut g = Gpu::new();
    assert_eq!(g.play(11, 1, 5, &push()), Err(DENIED));
    assert_eq!(g.load_program(22, 1, &TEST_BLOB, None), Err(DENIED));
    assert_eq!(g.load_program(11, 1, &TEST_BLOB, None), Ok(false));
    for i in [0, 8, 12, 16, 20, 24, 28, 32, 63, 64, 68, 76, 100, 104, 167] {
        let mut altered = TEST_BLOB;
        altered[i] ^= 1;
        assert_eq!(g.load_program(11, 1, &altered, None), Err(DENIED));
    }
    for n in 0..TEST_BLOB.len() {
        assert_eq!(g.load_program(11, 1, &TEST_BLOB[..n], None), Err(DENIED));
    }
    assert_eq!(g.load_program(11, 1, &vec![0; 65544], None), Err(DENIED));
    assert_eq!(with(|h| h.kicks), 0);
    assert_eq!(dram_r32(0xf3200004), 16);
    assert_eq!(dram_r32(0xf2c00004), 20);
    assert_eq!(dram_r32(0xf2ca0000), 24);
    assert_eq!(dram_r32(HANDOFF_PA + 296), 1);
    assert_eq!(g.play(22, 2, 5, &push()), Err(DENIED));
    assert!(g.play(11, 1, 5, &push()).is_ok());
    assert_eq!(dram_r32(HANDOFF_PA + 288), 0x31323334);
    assert_eq!(g.load_program(22, 2, &TEST_BLOB, None), Ok(false));
    assert_eq!(dram_r32(0xf3220004), 16);
    assert!(g.play(22, 2, 5, &push()).is_ok());
    assert!(g.release_play(11).is_ok());
    assert_eq!(dram_r32(0xf3200004), 0);
    assert_eq!(dram_r32(0xf3220004), 16);
    assert_eq!(g.play(11, 1, 5, &push()), Err(DENIED));
    assert!(g.play(22, 2, 5, &push()).is_ok());
    assert!(g.play(22, 2, 1, &push()).is_ok());
    assert_eq!(dram_r32(0xf3220004), 0);
    assert_eq!(g.play(22, 2, 5, &push()), Err(DENIED));
}

#[test]
fn compiler_layout_rejects_aliases_duplicates_and_push_writes() {
    use shipped::program::Program;
    let words = &TEST_BLOB[64..104];
    assert!(Program::layout(words, 0).is_some());
    for a in [
        0u32,
        0xf1100001,
        0xf1120000,
        0xf2c00004,
        0xf2c0c000,
        0xf2c58000,
        0xf2ca82a0,
        0xf2cac000,
        0xf31e0000,
        0xf3200000,
        u32::MAX,
    ] {
        let mut bad = words.to_vec();
        bad.extend_from_slice(&a.to_le_bytes());
        bad.extend_from_slice(&1u32.to_le_bytes());
        assert!(Program::layout(&bad, 0).is_none());
    }
    let mut bad = words.to_vec();
    bad[28] ^= 1;
    assert!(Program::layout(&bad, 0).is_none());
}

// Only the clock/timer edge is simulated; the blocking policy is shipped code.
fn fake_wait(timeout:u32, mut condition:impl FnMut()->bool)->bool {
    struct E<F:FnMut()->bool>{condition:F,armed:u32}
    impl<F:FnMut()->bool>gpu_wait::Edge for E<F>{
        fn now(&mut self)->u32{with(|h|h.tick)}
        fn poll(&mut self)->gpu_wait::State{if(self.condition)(){gpu_wait::State::Ready}else{gpu_wait::State::Pending}}
        fn arm(&mut self,t:u32)->bool{self.armed=t;true}
        fn cancel(&mut self){}
        fn wait(&mut self)->u32{with(|h|h.tick=h.tick.wrapping_add(self.armed));1}
        fn woke(&mut self,_:u32){}
    }
    gpu_wait::until(&mut E{condition:&mut condition,armed:0},timeout,1)
}
