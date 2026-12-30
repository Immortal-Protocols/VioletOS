//! Fogona (Moto G Play 2024 / SM6225 Adreno 610) hardware backend for the
//! isolated EL0 GPU service (`services/gpu/process.rs`).
//!
//! Takes over the active SQE + RB0 + kgsl-smmu CB0 initialized by the boot
//! loader (`targets/moto-g-play-2024/loader/gpu.c`) via `FgGpuHandoff` at
//! `0xf103_f000`, manages a 20 MiB 1:1 IOVA GEM BO pool (`0xf2c0_0000..0xf400_0000`),
//! validates IB1 bounds against allocated BOs, submits PM4 indirect buffers
//! through RB0, and synchronizes fences via `CACHE_FLUSH_TS` + GIC SPI 209.

#[path="gpu_lifetime.rs"]mod gpu_lifetime;

#[path = "ir3_enc.rs"]
pub mod ir3_enc;
#[path = "gpu_pool.rs"]
mod gpu_pool;
#[path = "gpu_wait.rs"]
mod gpu_wait;
#[path = "gpu_address_space.rs"]
mod gpu_address_space;
#[cfg(fogona_vulkan)]
#[path = "gpu_play.rs"]
mod gpu_play;
#[cfg(fogona_vulkan)]
#[path = "gpu_flight.rs"]
mod gpu_flight;
#[cfg(fogona_vulkan)]
#[path = "gpu_mesh.rs"]
mod gpu_mesh;
#[cfg(fogona_vulkan)]
#[path = "gpu_recover.rs"]
mod gpu_recover;
#[cfg(gpu_fault_test)]
mod gpu_fault;
#[cfg(all(fogona_gpu_rate_diag, not(fogona_vulkan)))]
compile_error!("GPU rate telemetry requires the development Vulkan backend");
#[cfg(all(fogona_gpu_governor, not(fogona_vulkan)))]
compile_error!("The GPU governor is in the development Vulkan backend only");
#[cfg(any(fogona_gpu_rate_diag, fogona_gpu_governor))]
#[path = "gpu_rate.rs"]
mod gpu_rate;
#[cfg(fogona_gpu_rate_diag)]
#[path = "gpu_meter.rs"]
pub(crate) mod gpu_meter;
/// Which clock a game needs (policy), what it is and may be, and how it moves.
#[cfg(fogona_gpu_governor)]
#[path = "../../services/gpu/governor.rs"]
mod governor;
#[cfg(fogona_gpu_governor)]
#[path = "gpu_ceiling.rs"]
mod gpu_ceiling;
#[cfg(fogona_gpu_governor)]
#[path = "gpu_governor.rs"]
mod gpu_governor;
#[cfg(fogona_gpu_governor)]
#[path = "gpu_clock.rs"]
mod gpu_clock;

use crate::process::proto;
use crate::protocol::{ticks, ticks_per_ms, BUSY, DENIED, INVALID, OFFLINE};

extern "C" {
    fn irq_ack(cap: u32) -> i32;
    fn worker_wait_badge(cap: u32) -> u32;
    fn timekeeper_live() -> u32;
    fn timekeeper_arm_ticks(ticks: u32);
    #[cfg(fogona_vulkan)]
    fn worker_signal(cap: u32);
}

/// Supervisor-mapped VAs in `services/gpu` (supervisor.c).
const MMIO_BASE: usize = 0x0a00_0000;
const DRAM_BASE: usize = 0x1000_0000;
const GPU_SLOT_IRQ: u32 = 2;
const GPU_SLOT_NOTE: u32 = 3;
/// The Open Runtime's notification, write only (badge OPEN_GPU_BADGE).
#[cfg(fogona_vulkan)]
const GPU_SLOT_OPEN_WAKE: u32 = 4;
const GPU_IRQ_BADGE: u32 = 1 << 24;
const TK_LIVE: u32 = 0x314b4954;

/// Physical address layout shared 1:1 with kgsl-smmu CB0.
const DRAM_PA_BASE: u32 = 0xf100_0000;
const DRAM_SIZE: u32 = 0x0300_0000; // 48 MiB (0xf100_0000..0xf400_0000), less Fingerprint's 0xf200_0000..0xf2c0_0000
const RB_PA: u32 = 0xf102_0000;
const RB_DWORDS: u32 = 8192;
const RB_MASK: u32 = RB_DWORDS - 1;
const SQE_PA: u32 = 0xf101_0000;
const RPTR_PA: u32 = 0xf102_8000;
const FENCE_TS_PA: u32 = 0xf102_8040;
const CCU_TS_PA: u32 = 0xf102_8048;
const CCU_DEPTH_TS_PA: u32 = 0xf102_8050;
const HANDOFF_PA: u32 = 0xf103_f000;
const HANDOFF_MAGIC: u32 = 0x4750_5531; // "GPU1"

/// Built-in verified 3D ABI v1 shaders, 1x1 white fallback texture, 4 samplers,
/// and zero border color inside CB0 `RO+X` (`0xf106_0000..0xf106_1fff`).
const SH3D_LIT_VS_PA: u32 = 0xf106_0000;    // 512 B (<= 4 units)
const SH3D_LIT_FS_PA: u32 = 0xf106_0200;    // 512 B (<= 4 units)
const SH3D_UNLIT_VS_PA: u32 = 0xf106_0400;  // 256 B (<= 2 units)
const SH3D_UNLIT_FS_PA: u32 = 0xf106_0500;  // 256 B (<= 2 units)
const SH3D_HUD_VS_PA: u32 = 0xf106_0600;    // 256 B (<= 2 units)
const SH3D_HUD_FS_PA: u32 = 0xf106_0700;    // 256 B (<= 2 units)
const SH3D_WHITE_TEX_PA: u32 = 0xf106_1000; // 64 B (1x1 RGBA8888 white)
const SH3D_SAMPLERS_PA: u32 = 0xf106_1100;  // 4 x 64 B aligned samplers (256 B)
const SH3D_BORDER_PA: u32 = 0xf106_1200;    // 128 B zero border color

/// Service-private 3D pass scratch in CB0 `RW` (`0xf1f6_0000..0xf1ff_ffff`, 640 KiB),
/// strictly above the compositor scratch (`0xf1f5_0000..0xf1f5_73ff`) and below
/// Fingerprint (`0xf200_0000`) and client pool (`0xf2c0_0000`).
const PASS3D_TEXDESC_PA: u32 = 0xf1f6_0000;   // 64 KiB = 1024 x 64 B TPL1 descriptors
const PASS3D_TEXDESC_MAX: u32 = 1024;
const PASS3D_IB1_PA: u32 = 0xf1f7_0000;       // 576 KiB = 147,456 dwords per-pass IB1
const PASS3D_IB1_MAX_DWORDS: u32 = 147_456;

/// Immutable compositor IR3 shaders live inside CB0 `RO+X` (`0xf104_0000..0xf11f_ffff`),
/// while per-frame mutable descriptors/VBs/IB1 sit above the 3 staging slots in CB0 `RW`
/// (`0xf1f5_0000..0xf1ff_ffff`), isolated from untrusted GEM BOs (`0xf2c0_0000..0xf400_0000`).
const COMP_VS_PA: u32 = 0xf105_0000;            // 128 B (RO+X)
const COMP_FS_BEHIND_PA: u32 = 0xf105_0100;     // 128 B (RO+X)
const COMP_FS_WINDOW_PA: u32 = 0xf105_0200;     // 512 B (RO+X)
const COMP_FS_SOLID_PA: u32 = 0xf105_0400;      // 128 B (RO+X)
const COMP_FS_BEHIND_CORNER_PA: u32 = 0xf105_0500; // 256 B (RO+X)
const COMP_FS_SOLID_CORNER_PA: u32 = 0xf105_0600;  // 256 B (RO+X)
const COMP_FS_APP_RECT_PA: u32 = 0xf105_0700;   // 128 B (RO+X)
const COMP_FS_APP_CORNER_PA: u32 = 0xf105_0800; // 256 B (RO+X)
const COMP_FS_WINDOW_RECT_PA: u32 = 0xf105_0900; // 512 B (RO+X)
const COMP_BORDER_PA: u32 = 0xf1f5_0000;        // 128 B (RW)
const COMP_SAMPLERS_PA: u32 = 0xf1f5_0100;      // 32 B (RW, s#0 LINEAR, s#1 NEAREST)
const COMP_TEXMEMOBJ_PA: u32 = 0xf1f5_0200;     // 3 * 128 B (RW, Behind, Layer0, Layer1 pairs)
const COMP_VB_PA: u32 = 0xf1f5_0400;            // up to 64 quads * 192 B = 12288 B (RW)
const COMP_IB1_PA: u32 = 0xf1f5_3400;           // up to 16 KiB compositor IB1 (RW)
const COMP_IB1_MAX_DWORDS: usize = 4096;

/// Private compositor staging arena in post-boot unused CB0 RW DRAM (`0xf120_0000..0xf1ff_ffff`, 14 MiB).
const STAGE_PA_BASE: u32 = 0xf120_0000;
const STAGE_SLOT_STRIDE: u32 = 0x0047_0000; // >= 720*1600*4 (0x465000), 64 KiB aligned; 3 slots = 13.3 MiB < 14 MiB

/// 20 MiB GEM BO pool mapped 1:1 in CB0 (`0xf2c0_0000..0xf3ff_ffff`). The
/// 12 MiB below it (`0xf200_0000..0xf2bf_ffff`) is the Fingerprint service's
/// TA and SHMBridge (fogona_supervisor.h): neither this service nor CB0 maps it.
#[cfg(not(fogona_vulkan))]
const GEM_POOL_PA: u32 = 0xf2c0_0000;
// Three 2 MiB blocks are private to the developer Vulkan path.
#[cfg(fogona_vulkan)]
const GEM_POOL_PA: u32 = gpu_play::map::LIMIT;
#[cfg(fogona_vulkan)]
const _: () = assert!(proto::MAX_3D_CLIENTS == gpu_play::map::QUEUES);
const GEM_POOL_END: u32 = 0xf400_0000;
const _: () = assert!(GEM_POOL_END == DRAM_PA_BASE + DRAM_SIZE);
const PAGE_SIZE: u32 = 4096;
const MAX_BOS: usize = 64;

/// Adreno 610 MMIO register dword offsets (from `0x0590_0000`).
const A6XX_RBBM_GBIF_CLIENT_QOS_CNTL: usize = 0x00011;
const A6XX_RBBM_GBIF_HALT: usize = 0x00016;
const A6XX_RBBM_GBIF_HALT_ACK: usize = 0x00017;
const A6XX_RBBM_INTERFACE_HANG_INT_CTL: usize = 0x0001f;
const A6XX_RBBM_INT_CLEAR_CMD: usize = 0x00037;
const A6XX_RBBM_INT_0_MASK: usize = 0x00038;
const A6XX_RBBM_SW_RESET_CMD: usize = 0x00043;
const A6XX_RBBM_CLOCK_CNTL: usize = 0x000ae;
const A6XX_RBBM_INT_0_STATUS: usize = 0x00201;
const A6XX_RBBM_STATUS: usize = 0x00210;
const A6XX_RBBM_STATUS_BUSY_MASK: u32 = 0x00ff_ffff;
const A6XX_RBBM_PERFCTR_CNTL: usize = 0x00500;
const A6XX_RBBM_PERFCTR_GPU_BUSY_MASK: usize = 0x0050b;
const A6XX_CP_RB_BASE: usize = 0x00800;
const A6XX_CP_RB_CNTL: usize = 0x00802;
const A6XX_CP_RB_RPTR_ADDR: usize = 0x00804;
const A6XX_CP_RB_RPTR: usize = 0x00806;
const A6XX_CP_RB_WPTR: usize = 0x00807;
const A6XX_CP_SQE_CNTL: usize = 0x00808;
const A6XX_CP_HW_FAULT: usize = 0x00821;
const A6XX_CP_INTERRUPT_STATUS: usize = 0x00823;
const A6XX_CP_SQE_INSTR_BASE: usize = 0x00830;
const A6XX_CP_ADDR_MODE_CNTL: usize = 0x00842;
const A6XX_CP_ROQ_THRESHOLDS_1: usize = 0x008c1;
const A6XX_CP_ROQ_THRESHOLDS_2: usize = 0x008c2;
const A6XX_CP_MEM_POOL_SIZE: usize = 0x008c3;
const A6XX_CP_PERFCTR_CP_SEL_0: usize = 0x008d0;
const A6XX_CP_MEM_POOL_DBG_ADDR: usize = 0x0090e;
const A6XX_CP_IB1_REM_SIZE: usize = 0x0092a;
const A6XX_CP_AHB_CNTL: usize = 0x0098d;
const A6XX_VSC_ADDR_MODE_CNTL: usize = 0x00c01;
const A6XX_UCHE_ADDR_MODE_CNTL: usize = 0x00e00;
const A6XX_UCHE_WRITE_RANGE_MAX: usize = 0x00e05;
const A6XX_UCHE_WRITE_THRU_BASE: usize = 0x00e07;
const A6XX_UCHE_TRAP_BASE: usize = 0x00e09;
const A6XX_UCHE_GMEM_RANGE_MIN: usize = 0x00e0b;
const A6XX_UCHE_GMEM_RANGE_MAX: usize = 0x00e0d;
const A6XX_UCHE_UNKNOWN_0E12: u32 = 0x00e12;
const A6XX_UCHE_CACHE_WAYS: usize = 0x00e17;
const A6XX_UCHE_FILTER_CNTL: usize = 0x00e18;
const A6XX_UCHE_CLIENT_PF: usize = 0x00e19;
const A6XX_GBIF_QSB_SIDE0: usize = 0x03c03;
const A6XX_GBIF_QSB_SIDE1: usize = 0x03c04;
const A6XX_GBIF_QSB_SIDE2: usize = 0x03c05;
const A6XX_GBIF_QSB_SIDE3: usize = 0x03c06;
const A6XX_GBIF_HALT: usize = 0x03c45;
const A6XX_GBIF_HALT_ACK: usize = 0x03c46;
const A6XX_GRAS_ADDR_MODE_CNTL: usize = 0x08601;
const A6XX_RB_A2D_CLEAR_COLOR_DW0: u32 = 0x08c2c;
const A6XX_RB_RBP_CNTL: u32 = 0x08e01;
const A6XX_RB_DBG_ECO_CNTL: u32 = 0x08e04;
const A6XX_RB_ADDR_MODE_CNTL: usize = 0x08e05;
const A6XX_RB_NC_MODE_CNTL: usize = 0x08e08;
const A6XX_VPC_ADDR_MODE_CNTL: usize = 0x09601;
const A6XX_PC_MODE_CNTL: u32 = 0x09804;
const A6XX_PC_DBG_ECO_CNTL: usize = 0x09e00;
const A6XX_PC_ADDR_MODE_CNTL: usize = 0x09e01;
const A6XX_VFD_POWER_CNTL: u32 = 0x0a0f8;
const A6XX_VFD_ADDR_MODE_CNTL: usize = 0x0a601;
const A6XX_SP_ADDR_MODE_CNTL: usize = 0x0ae01;
const A6XX_SP_NC_MODE_CNTL: usize = 0x0ae02;
const A6XX_TPL1_ADDR_MODE_CNTL: usize = 0x0b601;
const A6XX_TPL1_NC_MODE_CNTL: usize = 0x0b604;
const A6XX_HLSQ_ADDR_MODE_CNTL: usize = 0x0be05;
const A6XX_RBBM_SECVID_TSB_TRUSTED_BASE: usize = 0x0f800;
const A6XX_RBBM_SECVID_TSB_TRUSTED_SIZE: usize = 0x0f802;
const A6XX_RBBM_SECVID_TSB_CNTL: usize = 0x0f803;
const A6XX_RBBM_SECVID_TSB_ADDR_MODE: usize = 0x0f810;
const A6XX_GMU_AO_COUNTER_L: usize = 0x1f888;
const A6XX_GMU_AO_COUNTER_H: usize = 0x1f889;

/// `kgsl-smmu@59a0000` CB0 fault status register byte offset from `0x0590_0000`.
const SMMU_CB0_FSR_OFF: usize = 0x000a_8058;
const SMMU_FSR_FAULT_MASK: u32 = 0x0000_01fe;

/// `RBBM_INT_0` bits (`a6xx.xml`): `CP_CACHE_FLUSH_TS` + fatal/hang error interrupts.
const RBBM_INT_CP_AHB_ERR: u32 = 1 << 1;
const RBBM_INT_GPC_ERR: u32 = 1 << 7;
const RBBM_INT_CP_HW_ERR: u32 = 1 << 9;
const RBBM_INT_CP_CACHE_FLUSH_TS: u32 = 1 << 20;
const RBBM_INT_HANG_DETECT: u32 = 1 << 23;
const RBBM_INT_UCHE_OOB: u32 = 1 << 24;
const RBBM_INT_ERR_MASK: u32 =
    RBBM_INT_CP_AHB_ERR | RBBM_INT_GPC_ERR | RBBM_INT_CP_HW_ERR | RBBM_INT_HANG_DETECT | RBBM_INT_UCHE_OOB;
const RBBM_INT_ENABLE_MASK: u32 = RBBM_INT_CP_CACHE_FLUSH_TS | RBBM_INT_ERR_MASK;

/// PM4 Type-7 packet opcodes (`gpu_handoff.h` / Mesa `adreno_pm4.xml`).
const CP_SKIP_IB2_ENABLE_GLOBAL: u32 = 0x1d;
const CP_SKIP_IB2_ENABLE_LOCAL: u32 = 0x23;
const CP_WAIT_FOR_IDLE: u32 = 0x26;
const CP_BLIT: u32 = 0x2c;
const CP_LOAD_STATE6_GEOM: u32 = 0x32;
const CP_LOAD_STATE6_FRAG: u32 = 0x34;
const CP_DRAW_INDX_OFFSET: u32 = 0x38;
const CP_INDIRECT_BUFFER: u32 = 0x3f;
const CP_SET_DRAW_STATE: u32 = 0x43;
const CP_EVENT_WRITE: u32 = 0x46;
const CP_ME_INIT: u32 = 0x48;
const CP_SET_AMBLE: u32 = 0x55;
const CP_SET_MODE: u32 = 0x63;
const CP_SET_VISIBILITY_OVERRIDE: u32 = 0x64;
const CP_SET_MARKER: u32 = 0x65;
const CP_SET_SECURE_MODE: u32 = 0x66;

/// Verified Adreno 610 IR3 shader binaries (encoded against Mesa `ir3-*.xml` rules).
const IR3_VS: [u32; 2] = [0x0000_0000, 0x0300_0000]; // end

const IR3_FS_BEHIND: [u32; 18] = [
    0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
    0x0000_0000, 0x0000_0300, // (rpt3)nop
    0x0020_0009, 0xa0c0_1f08, // sam (f32)(xyzw)r2.x, r1.x, s#1, t#0
    0x1004_1000, 0x7384_0004, // (sy)mad.f32 r1.x, c0.x, r2.x, c1.x
    0x1005_1001, 0x6384_8005, // mad.f32 r1.y, c0.y, r2.y, c1.y
    0x1006_1002, 0x6385_0006, // mad.f32 r1.z, c0.z, r2.z, c1.z
    0x1007_1003, 0x6385_8007, // mad.f32 r1.w, c0.w, r2.w, c1.w
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

const IR3_FS_WINDOW: [u32; 116] = [
    0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
    0x0000_0004, 0x4130_0014, // floor.f r5.x, r1.x
    0x0000_0005, 0x4130_0015, // floor.f r5.y, r1.y
    0x1000_0004, 0x4070_000c, // mul.f r3.x, r1.x, c0.x
    0x1001_0005, 0x4070_000d, // mul.f r3.y, r1.y, c0.y
    0x1006_1004, 0x638a_0010, // mad.f32 r4.x, c1.x, r5.x, c1.z
    0x1007_1005, 0x638a_8011, // mad.f32 r4.y, c1.y, r5.y, c1.w
    0x4014_1002, 0x4010_000a, // add.f r2.z, c0.z, -r5.x
    0x4015_1003, 0x4010_000b, // add.f r2.w, c0.w, -r5.y
    0x0000_0010, 0x4130_0010, // floor.f r4.x, r4.x
    0x0000_0011, 0x4130_0011, // floor.f r4.y, r4.y
    0x000a_0014, 0x4030_0008, // min.f r2.x, r5.x, r2.z
    0x000b_0015, 0x4030_0009, // min.f r2.y, r5.y, r2.w
    0x101a_0010, 0x4010_0010, // add.f r4.x, r4.x, c6.z
    0x101a_0011, 0x4010_0011, // add.f r4.y, r4.y, c6.z
    0x4008_1008, 0x4010_0008, // add.f r2.x, c2.x, -r2.x
    0x4009_1008, 0x4010_0009, // add.f r2.y, c2.x, -r2.y
    0x1018_0010, 0x4070_0010, // mul.f r4.x, r4.x, c6.x
    0x1019_0011, 0x4070_0011, // mul.f r4.y, r4.y, c6.y
    0x2800_0008, 0x4050_0008, // max.f r2.x, r2.x, (0.0)
    0x2800_0009, 0x4050_0009, // max.f r2.y, r2.y, (0.0)
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x0008_0008, 0x4070_0008, // mul.f r2.x, r2.x, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x0008_0009, 0x6384_800a, // mad.f32 r2.z, r2.y, r2.y, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x1009_000a, 0x40b2_00f8, // cmps.f.gt p0.x, r2.z, c2.y
    0x100a_0011, 0x40b0_0018, // cmps.f.lt r6.x, r4.y, c2.z
    0x100b_0011, 0x40b3_0019, // cmps.f.ge r6.y, r4.y, c2.w
    0x0000_0000, 0x0000_0300, // (rpt3)nop
    0x0000_0000, 0x0280_0000, // kill p0.x
    0x0000_0019, 0xa0c0_1f08, // sam (f32)(xyzw)r2.x, r3.x, s#0, t#0
    0x0220_0021, 0xa0c0_1f20, // sam (f32)(xyzw)r8.x, r4.x, s#1, t#1
    0x5010_0020, 0x5010_001c, // (sy)add.f r7.x, r8.x, -c4.x
    0x5011_0021, 0x4010_001d, // add.f r7.y, r8.y, -c4.y
    0x5012_0022, 0x4010_001e, // add.f r7.z, r8.z, -c4.z
    0x0019_0018, 0x43b0_001b, // or.b r6.w, r6.x, r6.y
    0x0000_0000, 0x0000_0000, // nop
    0x801d_801c, 0x4050_001a, // max.f r6.z, |r7.x|, |r7.y|
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x801e_001a, 0x4050_001a, // max.f r6.z, r6.z, |r7.z|
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x100f_001a, 0x40b0_001a, // cmps.f.lt r6.z, r6.z, c3.w
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x001a_001b, 0x43b0_001b, // or.b r6.w, r6.w, r6.z
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x0020_100c, 0x648d_8020, // sel.b32 r8.x, c3.x, r6.w, r8.x
    0x0021_100d, 0x648d_8021, // sel.b32 r8.y, c3.y, r6.w, r8.y
    0x0022_100e, 0x648d_8022, // sel.b32 r8.z, c3.z, r6.w, r8.z
    0x1014_1013, 0x6384_0004, // mad.f32 r1.x, c4.w, r2.x, c5.x
    0x1015_1013, 0x6384_8005, // mad.f32 r1.y, c4.w, r2.y, c5.y
    0x1016_1013, 0x6385_0006, // mad.f32 r1.z, c4.w, r2.z, c5.z
    0x0000_001b, 0x2024_4007, // mov.f32f32 r1.w, c6.w
    0x0004_1017, 0x6390_0004, // mad.f32 r1.x, c5.w, r8.x, r1.x
    0x0005_1017, 0x6390_8005, // mad.f32 r1.y, c5.w, r8.y, r1.y
    0x0006_1017, 0x6391_0006, // mad.f32 r1.z, c5.w, r8.z, r1.z
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

/// Pass 1 solid fill (`Ground` / `Hole`): outputs `c1.xyzw`, zero texture fetches.
const IR3_FS_SOLID: [u32; 14] = [
    0x0000_2000, 0x4730_8b08, // (rpt3)bary.f (ei)r2.x, (r)0, r0.x
    0x0000_0004, 0x2024_4004, // mov.f32f32 r1.x, c1.x
    0x0000_0005, 0x2024_4005, // mov.f32f32 r1.y, c1.y
    0x0000_0006, 0x2024_4006, // mov.f32f32 r1.z, c1.z
    0x0000_0007, 0x2024_4007, // mov.f32f32 r1.w, c1.w
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

/// Pass 1 corner cutout (`Home`): kills `u^2 + v^2 <= r^2` (A2D App kept), shades outside `Home`.
const IR3_FS_BEHIND_CORNER: [u32; 62] = [
    0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x0000_0006, 0x4130_0008, // floor.f r2.x, r1.z
    0x0000_0007, 0x4130_0009, // floor.f r2.y, r1.w
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x4008_100a, 0x4010_000a, // add.f r2.z, c2.z, -r2.x
    0x4009_100b, 0x4010_000b, // add.f r2.w, c2.w, -r2.y
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x000a_0008, 0x4030_0008, // min.f r2.x, r2.x, r2.z
    0x000b_0009, 0x4030_0009, // min.f r2.y, r2.y, r2.w
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x4008_1008, 0x4010_0008, // add.f r2.x, c2.x, -r2.x
    0x4009_1008, 0x4010_0009, // add.f r2.y, c2.x, -r2.y
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x2800_0008, 0x4050_0008, // max.f r2.x, r2.x, (0.0)
    0x2800_0009, 0x4050_0009, // max.f r2.y, r2.y, (0.0)
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x0008_0008, 0x4070_0008, // mul.f r2.x, r2.x, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x0008_0009, 0x6384_800a, // mad.f32 r2.z, r2.y, r2.y, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x1009_000a, 0x40b1_00f8, // cmps.f.le p0.x, r2.z, c2.y
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0280_0000, // kill p0.x
    0x0020_0009, 0xa0c0_1f08, // sam (f32)(xyzw)r2.x, r1.x, s#1, t#0
    0x1004_1000, 0x7384_0004, // (sy)mad.f32 r1.x, c0.x, r2.x, c1.x
    0x1005_1001, 0x6384_8005, // mad.f32 r1.y, c0.y, r2.y, c1.y
    0x1006_1002, 0x6385_0006, // mad.f32 r1.z, c0.z, r2.z, c1.z
    0x1007_1003, 0x6385_8007, // mad.f32 r1.w, c0.w, r2.w, c1.w
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

/// Pass 1 solid corner cutout (`Ground` / `Hole`): kills `u^2 + v^2 <= r^2`, outputs `c1.xyzw`.
const IR3_FS_SOLID_CORNER: [u32; 60] = [
    0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x0000_0006, 0x4130_0008, // floor.f r2.x, r1.z
    0x0000_0007, 0x4130_0009, // floor.f r2.y, r1.w
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x4008_100a, 0x4010_000a, // add.f r2.z, c2.z, -r2.x
    0x4009_100b, 0x4010_000b, // add.f r2.w, c2.w, -r2.y
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x000a_0008, 0x4030_0008, // min.f r2.x, r2.x, r2.z
    0x000b_0009, 0x4030_0009, // min.f r2.y, r2.y, r2.w
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x4008_1008, 0x4010_0008, // add.f r2.x, c2.x, -r2.x
    0x4009_1008, 0x4010_0009, // add.f r2.y, c2.x, -r2.y
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x2800_0008, 0x4050_0008, // max.f r2.x, r2.x, (0.0)
    0x2800_0009, 0x4050_0009, // max.f r2.y, r2.y, (0.0)
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x0008_0008, 0x4070_0008, // mul.f r2.x, r2.x, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x0008_0009, 0x6384_800a, // mad.f32 r2.z, r2.y, r2.y, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x1009_000a, 0x40b1_00f8, // cmps.f.le p0.x, r2.z, c2.y
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0280_0000, // kill p0.x
    0x0000_0004, 0x2024_4004, // mov.f32f32 r1.x, c1.x
    0x0000_0005, 0x2024_4005, // mov.f32f32 r1.y, c1.y
    0x0000_0006, 0x2024_4006, // mov.f32f32 r1.z, c1.z
    0x0000_0007, 0x2024_4007, // mov.f32f32 r1.w, c1.w
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

/// Pass 2 fast 3D App interior (`cover==0 && plain==0`): bilinear `t#0` only, no SDF, no `t#1`.
const IR3_FS_APP_RECT: [u32; 16] = [
    0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
    0x1000_0004, 0x4070_0004, // mul.f r1.x, r1.x, c0.x
    0x1001_0005, 0x4070_0005, // mul.f r1.y, r1.y, c0.y
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0009, 0xa0c0_1f04, // sam (f32)(xyzw)r1.x, r1.x, s#0, t#0
    0x0000_0004, 0x3004_4004, // (sy)mov.f32f32 r1.x, r1.x
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

/// Pass 2 fast 3D App rounded corner (`cover==0 && plain==0`): SDF `kill` + bilinear `t#0`, no `t#1`.
const IR3_FS_APP_CORNER: [u32; 56] = [
    0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
    0x0000_0004, 0x4130_0014, // floor.f r5.x, r1.x
    0x0000_0005, 0x4130_0015, // floor.f r5.y, r1.y
    0x1000_0004, 0x4070_000c, // mul.f r3.x, r1.x, c0.x
    0x1001_0005, 0x4070_000d, // mul.f r3.y, r1.y, c0.y
    0x4014_1002, 0x4010_000a, // add.f r2.z, c0.z, -r5.x
    0x4015_1003, 0x4010_000b, // add.f r2.w, c0.w, -r5.y
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x000a_0014, 0x4030_0008, // min.f r2.x, r5.x, r2.z
    0x000b_0015, 0x4030_0009, // min.f r2.y, r5.y, r2.w
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x4008_1008, 0x4010_0008, // add.f r2.x, c2.x, -r2.x
    0x4009_1008, 0x4010_0009, // add.f r2.y, c2.x, -r2.y
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x2800_0008, 0x4050_0008, // max.f r2.x, r2.x, (0.0)
    0x2800_0009, 0x4050_0009, // max.f r2.y, r2.y, (0.0)
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x0008_0008, 0x4070_0008, // mul.f r2.x, r2.x, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x0008_0009, 0x6384_800a, // mad.f32 r2.z, r2.y, r2.y, r2.x
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x1009_000a, 0x40b2_00f8, // cmps.f.gt p0.x, r2.z, c2.y
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0280_0000, // kill p0.x
    0x0000_0019, 0xa0c0_1f04, // sam (f32)(xyzw)r1.x, r3.x, s#0, t#0
    0x0000_0004, 0x3004_4004, // (sy)mov.f32f32 r1.x, r1.x
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

/// Pass 2 Window interior (`cover > 0 || plain > 0`): App + Face/Tone blend without SDF/`kill`.
const IR3_FS_WINDOW_RECT: [u32; 92] = [
    0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
    0x0000_0004, 0x4130_0014, // floor.f r5.x, r1.x
    0x0000_0005, 0x4130_0015, // floor.f r5.y, r1.y
    0x1000_0004, 0x4070_000c, // mul.f r3.x, r1.x, c0.x
    0x1001_0005, 0x4070_000d, // mul.f r3.y, r1.y, c0.y
    0x1006_1004, 0x638a_0010, // mad.f32 r4.x, c1.x, r5.x, c1.z
    0x1007_1005, 0x638a_8011, // mad.f32 r4.y, c1.y, r5.y, c1.w
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x0000_0010, 0x4130_0010, // floor.f r4.x, r4.x
    0x0000_0011, 0x4130_0011, // floor.f r4.y, r4.y
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x101a_0010, 0x4010_0010, // add.f r4.x, r4.x, c6.z
    0x101a_0011, 0x4010_0011, // add.f r4.y, r4.y, c6.z
    0x0000_0000, 0x0000_0100, // (rpt1)nop
    0x1018_0010, 0x4070_0010, // mul.f r4.x, r4.x, c6.x
    0x1019_0011, 0x4070_0011, // mul.f r4.y, r4.y, c6.y
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x100a_0011, 0x40b0_0018, // cmps.f.lt r6.x, r4.y, c2.z
    0x100b_0011, 0x40b3_0019, // cmps.f.ge r6.y, r4.y, c2.w
    0x0000_0019, 0xa0c0_1f08, // sam (f32)(xyzw)r2.x, r3.x, s#0, t#0
    0x0220_0021, 0xa0c0_1f20, // sam (f32)(xyzw)r8.x, r4.x, s#1, t#1
    0x5010_0020, 0x5010_001c, // (sy)add.f r7.x, r8.x, -c4.x
    0x5011_0021, 0x4010_001d, // add.f r7.y, r8.y, -c4.y
    0x5012_0022, 0x4010_001e, // add.f r7.z, r8.z, -c4.z
    0x0019_0018, 0x43b0_001b, // or.b r6.w, r6.x, r6.y
    0x0000_0000, 0x0000_0000, // nop
    0x801d_801c, 0x4050_001a, // max.f r6.z, |r7.x|, |r7.y|
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x801e_001a, 0x4050_001a, // max.f r6.z, r6.z, |r7.z|
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x100f_001a, 0x40b0_001a, // cmps.f.lt r6.z, r6.z, c3.w
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x001a_001b, 0x43b0_001b, // or.b r6.w, r6.w, r6.z
    0x0000_0000, 0x0000_0200, // (rpt2)nop
    0x0020_100c, 0x648d_8020, // sel.b32 r8.x, c3.x, r6.w, r8.x
    0x0021_100d, 0x648d_8021, // sel.b32 r8.y, c3.y, r6.w, r8.y
    0x0022_100e, 0x648d_8022, // sel.b32 r8.z, c3.z, r6.w, r8.z
    0x1014_1013, 0x6384_0004, // mad.f32 r1.x, c4.w, r2.x, c5.x
    0x1015_1013, 0x6384_8005, // mad.f32 r1.y, c4.w, r2.y, c5.y
    0x1016_1013, 0x6385_0006, // mad.f32 r1.z, c4.w, r2.z, c5.z
    0x0000_001b, 0x2024_4007, // mov.f32f32 r1.w, c6.w
    0x0004_1017, 0x6390_0004, // mad.f32 r1.x, c5.w, r8.x, r1.x
    0x0005_1017, 0x6390_8005, // mad.f32 r1.y, c5.w, r8.y, r1.y
    0x0006_1017, 0x6391_0006, // mad.f32 r1.z, c5.w, r8.z, r1.z
    0x0000_0000, 0x0000_0500, // (rpt5)nop
    0x0000_0000, 0x0300_0000, // end
];

/// Verified A610 A2D register dword offsets.
const A6XX_GRAS_A2D_BLT_CNTL: u32 = 0x08400;
const A6XX_GRAS_A2D_SCISSOR_TL: u32 = 0x0840a;
const A6XX_RB_A2D_BLT_CNTL: u32 = 0x08c00;
const A6XX_RB_A2D_DEST_BUFFER_INFO: u32 = 0x08c17;
const A6XX_RB_CCU_CNTL: u32 = 0x08e07;
const A6XX_SP_A2D_OUTPUT_INFO: u32 = 0x0acc0;
const A6XX_TPL1_A2D_SRC_TEXTURE_INFO: u32 = 0x0b4c0;
const A6XX_TPL1_A2D_SRC_FLAG_BASE: u32 = 0x0b4ca;

/// Fogona display & Open Runtime compositor surface physical addresses (mapped 1:1 in CB0).
const SCREEN_W: u32 = 720;
const SCREEN_H: u32 = 1600;
const SCREEN_STRIDE: u32 = SCREEN_W * 4; // 2880 B = 45 * 64 B (64-byte aligned per row!)
/// Three surfaces in the 16 MiB that the loader maps for the GPU (loader/gpu.c).
// (each `START` into its first page: gpu_direct.rs)
const OPEN_SURF_PA: [u32; 3] = [0xd600_0600, 0xd660_0600, 0xd6b0_0600];
const SCANOUT_FB_PA: [u32; 2] = [0x5c00_0000, 0x5c60_0000];

/// Adreno 610 hardware parameters reported via `DRM_IOCTL_MSM_GET_PARAM`.
const A610_CHIP_ID: u64 = 0x0601_0001;
const A610_GPU_ID: u64 = 610;
const A610_GMEM_SIZE: u64 = 132 * 1024;
const A610_GMEM_BASE: u64 = 0x0010_0000;
const A610_MAX_FREQ: u64 = 320_000_000;

#[inline(always)]
fn dsb_sy() {
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) };
}

#[inline(always)]
fn mmio_r32(reg_dw: usize) -> u32 {
    let v = unsafe { ((MMIO_BASE + reg_dw * 4) as *const u32).read_volatile() };
    dsb_sy();
    v
}

#[inline(always)]
fn mmio_w32(reg_dw: usize, val: u32) {
    dsb_sy();
    unsafe { ((MMIO_BASE + reg_dw * 4) as *mut u32).write_volatile(val) };
    dsb_sy();
}

#[inline(always)]
fn mmio_w64(reg_dw: usize, val: u64) {
    mmio_w32(reg_dw, val as u32);
    mmio_w32(reg_dw + 1, (val >> 32) as u32);
}

// Keep the volatile 64-bit TTBR access in the hardware edge so the exact
// queue state machine can run against an owned-memory host backend.
#[cfg(fogona_vulkan)]
#[inline(always)]
fn mmio_byte_r64(byte_off: usize) -> u64 {
    unsafe { ((MMIO_BASE + byte_off) as *const u64).read_volatile() }
}
#[cfg(fogona_vulkan)]
#[inline(always)]
fn mmio_byte_w64(byte_off: usize, value: u64) {
    unsafe { ((MMIO_BASE + byte_off) as *mut u64).write_volatile(value) }
}

#[inline(always)]
fn mmio_byte_r32(byte_off: usize) -> u32 {
    let v = unsafe { ((MMIO_BASE + byte_off) as *const u32).read_volatile() };
    dsb_sy();
    v
}

#[inline(always)]
fn mmio_byte_w32(byte_off: usize, val: u32) {
    dsb_sy();
    unsafe { ((MMIO_BASE + byte_off) as *mut u32).write_volatile(val) };
    dsb_sy();
}

#[inline]
const fn align_up(v: u32, a: u32) -> Option<u32> {
    match v.checked_add(a - 1) {
        Some(x) => Some(x & !(a - 1)),
        None => None,
    }
}

/// Adreno A6xx `DEPTH6_32` (`RB_DEPTH_BUFFER_INFO = 4`) is ALWAYS macro-tiled (`TILE6_3`),
/// never linear (`Mesa fdl/fd6_layout.c:81,164,215`): pitch alignment = 256 B (64 px),
/// height alignment = 16 px, base alignment = 4096 B.
#[inline]
const fn depth_tiled_dims(w: u32, h: u32) -> (u32, u32, u32) {
    let dw = (w + 63) & !63;
    let dh = (h + 15) & !15;
    (dw, dh, dw * 4)
}

#[inline(always)]
fn pa_to_va(pa: u32) -> usize {
    DRAM_BASE + (pa - DRAM_PA_BASE) as usize
}

#[inline(always)]
fn dram_r32(pa: u32) -> u32 {
    dsb_sy();
    unsafe { (pa_to_va(pa) as *const u32).read_volatile() }
}

#[inline(always)]
fn dram_w32_raw(pa: u32, val: u32) {
    unsafe { (pa_to_va(pa) as *mut u32).write_volatile(val) };
}

#[inline(always)]
fn dram_w32(pa: u32, val: u32) {
    dram_w32_raw(pa, val);
    dsb_sy();
}

/// Even-parity helper matching `fg_pm4_pkt7` in `targets/moto-g-play-2024/gpu_handoff.h`.
#[inline(always)]
const fn pm4_parity(v: u32) -> u32 {
    (v.count_ones() ^ 1) & 1
}

#[inline(always)]
const fn pm4_pkt4(reg: u32, cnt: u32) -> u32 {
    (4u32 << 28)
        | (pm4_parity(reg) << 27)
        | ((reg & 0x3_ffff) << 8)
        | (pm4_parity(cnt) << 7)
        | (cnt & 0x7f)
}

#[inline(always)]
const fn pm4_pkt7(opcode: u32, cnt: u32) -> u32 {
    (7u32 << 28)
        | (pm4_parity(opcode) << 23)
        | ((opcode & 0x7f) << 16)
        | (pm4_parity(cnt) << 15)
        | (cnt & 0x7fff)
}

/// Safe aligned copy to uncached Device-nGnRnE GPU DRAM (no unaligned accesses!).
fn copy_to_device(dst_va: usize, src: &[u8]) {
    let len = src.len();
    let mut i = 0usize;
    if (dst_va & 7) == 0 && (src.as_ptr() as usize & 7) == 0 {
        while i + 8 <= len {
            // Both pointers are 8-byte aligned in this branch, i advances
            // by 8, and the loop proves this entire source word is in bounds.
            // Read the trusted IPC snapshot with one aligned load; retain
            // volatile device stores and the completion barrier below.
            let w = unsafe { u64::from_le((src.as_ptr().add(i) as *const u64).read()) };
            unsafe { ((dst_va + i) as *mut u64).write_volatile(w) };
            i += 8;
        }
    }
    if ((dst_va + i) & 3) == 0 && ((src.as_ptr() as usize + i) & 3) == 0 {
        while i + 4 <= len {
            // As above, the alignment check and loop bound prove this load.
            let w = unsafe { u32::from_le((src.as_ptr().add(i) as *const u32).read()) };
            unsafe { ((dst_va + i) as *mut u32).write_volatile(w) };
            i += 4;
        }
    }
    while i < len {
        unsafe { ((dst_va + i) as *mut u8).write_volatile(src[i]) };
        i += 1;
    }
    dsb_sy();
}

/// Safe aligned copy from uncached Device-nGnRnE GPU DRAM (no unaligned accesses!).
fn copy_from_device(dst: &mut [u8], src_va: usize) {
    dsb_sy();
    let len = dst.len();
    let mut i = 0usize;
    if (src_va & 7) == 0 && (dst.as_mut_ptr() as usize & 7) == 0 {
        while i + 8 <= len {
            let w = unsafe { ((src_va + i) as *const u64).read_volatile() };
            dst[i..i + 8].copy_from_slice(&w.to_le_bytes());
            i += 8;
        }
    }
    if ((src_va + i) & 3) == 0 && ((dst.as_mut_ptr() as usize + i) & 3) == 0 {
        while i + 4 <= len {
            let w = unsafe { ((src_va + i) as *const u32).read_volatile() };
            dst[i..i + 4].copy_from_slice(&w.to_le_bytes());
            i += 4;
        }
    }
    while i < len {
        dst[i] = unsafe { ((src_va + i) as *const u8).read_volatile() };
        i += 1;
    }
}

/// Zero a 4-byte-aligned range in uncached GPU DRAM without barrier.
fn zero_device_words_raw(dst_va: usize, bytes: u32) {
    let words = (bytes / 4) as usize;
    let p = dst_va as *mut u32;
    for i in 0..words {
        unsafe { p.add(i).write_volatile(0) };
    }
}

/// Zero a 4-byte-aligned range in uncached GPU DRAM.
fn zero_device_words(dst_va: usize, bytes: u32) {
    zero_device_words_raw(dst_va, bytes);
    dsb_sy();
}

#[derive(Clone, Copy)]
struct BoSlot {
    pa: u32,
    size: u32,
}

impl BoSlot {
    const EMPTY: Self = Self { pa: 0, size: 0 };

    #[inline]
    fn in_use(&self) -> bool {
        self.pa != 0
    }
}

const RES_EMPTY: u8 = 0;
const RES_BUF: u8 = 1;
const RES_TEX: u8 = 2;
const RES_TARGET: u8 = 3;

#[repr(C)]
#[derive(Clone, Copy)]
struct ResSlot {
    owner: u32,
    pa: u32,
    size: u32,
    last_fence: u32,
    w_or_usage: u16,
    h: u16,
    pitch_u64: u16,
    kind: u8,
    has_depth: u8,
}

const _: () = assert!(core::mem::size_of::<ResSlot>() == 24);

impl ResSlot {
    const EMPTY: Self = Self {
        owner: 0,
        pa: 0,
        size: 0,
        last_fence: 0,
        w_or_usage: 0,
        h: 0,
        pitch_u64: 0,
        kind: RES_EMPTY,
        has_depth: 0,
    };

    #[inline]
    fn in_use(&self) -> bool {
        self.owner != 0 && self.kind != RES_EMPTY
    }

    #[inline]
    fn pitch(&self) -> u32 {
        (self.pitch_u64 as u32) << 6
    }

    #[inline]
    fn depth_pa(&self) -> u32 {
        if self.has_depth != 0 {
            let color_bytes = (self.pitch() * (self.h as u32) + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
            self.pa + color_bytes
        } else {
            0
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Assets3d {
    ready: bool,
    lit_vs_units: u32,
    lit_fs_units: u32,
    unlit_vs_units: u32,
    unlit_fs_units: u32,
    hud_vs_units: u32,
    hud_fs_units: u32,
}

pub struct Gpu {
    ready: bool,
    wptr: u32,
    next_seqno: u32,
    faults: u64,
    irq_count: u64,
    err_irq_count: u64,
    err_masked: u32,
    last_cp_err: u64,
    last_ib1_rem: u32,
    comp_count: u64,
    stage_count: u64,
    comp_us_last: u32,
    comp_us_max: u32,
    comp_assets_ready: bool,
    comp_3d_static_ready: bool,
    assets_3d: Assets3d,
    passes_3d: u64,
    draws_3d: u64,
    resets: u32,
    last_3d_us: u32,
    max_3d_us: u32,
    pool_used: u32,
    #[cfg(fogona_vulkan)]
    play_tags: [u32; proto::MAX_3D_CLIENTS],
    #[cfg(fogona_vulkan)]
    play_programs: [u32; proto::MAX_3D_CLIENTS],
    #[cfg(fogona_vulkan)]
    mesh: gpu_mesh::Context,
    /// The mesh draw on the GPU. While it is there nothing else may touch the
    /// ring, the root, the mesh's memory or the notification (gpu_flight.rs).
    #[cfg(fogona_vulkan)]
    flight: Option<gpu_flight::Flight>,
    #[cfg(fogona_vulkan)]
    last: Option<gpu_flight::Done>,
    /// Display's copies refused during a draw, since boot.
    #[cfg(fogona_vulkan)]
    pub refused_blits: u32,
    #[cfg(fogona_vulkan)]
    legacy_map: u32,
    #[cfg(fogona_vulkan)]
    recovery: gpu_recover::Recovery,
    #[cfg(gpu_fault_test)]
    injected: gpu_fault::Injected,
    #[cfg(fogona_gpu_governor)]
    governor: gpu_governor::Board,
    clients: [u32; proto::MAX_3D_CLIENTS],
    res: [ResSlot; proto::MAX_3D_HANDLES],
    bos: [BoSlot; MAX_BOS],
}

static mut SHADER_SCRATCH: ir3_enc::Ir3Builder = ir3_enc::Ir3Builder::new();
static mut UNIFORMS_3D: [f32; 64] = [0.0; 64];

impl Gpu {
    pub const fn uninit_const() -> Self {
        Self {
            ready: false,
            wptr: 0,
            next_seqno: 0,
            faults: 0,
            irq_count: 0,
            err_irq_count: 0,
            err_masked: 0,
            last_cp_err: 0,
            last_ib1_rem: 0,
            comp_count: 0,
            stage_count: 0,
            comp_us_last: 0,
            comp_us_max: 0,
            comp_assets_ready: false,
            comp_3d_static_ready: false,
            assets_3d: Assets3d {
                ready: false,
                lit_vs_units: 0,
                lit_fs_units: 0,
                unlit_vs_units: 0,
                unlit_fs_units: 0,
                hud_vs_units: 0,
                hud_fs_units: 0,
            },
            passes_3d: 0,
            draws_3d: 0,
            resets: 0,
            last_3d_us: 0,
            max_3d_us: 0,
            pool_used: 0,
            #[cfg(fogona_vulkan)]
            play_tags: [0; proto::MAX_3D_CLIENTS],
            #[cfg(fogona_vulkan)]
            play_programs: [0; proto::MAX_3D_CLIENTS],
            #[cfg(fogona_vulkan)]
            mesh: gpu_mesh::Context::EMPTY,
            #[cfg(fogona_vulkan)]
            flight: None,
            #[cfg(fogona_vulkan)]
            last: None,
            #[cfg(fogona_vulkan)]
            refused_blits: 0,
            #[cfg(fogona_vulkan)]
            legacy_map: 0,
            #[cfg(fogona_vulkan)]
            recovery: gpu_recover::Recovery::NEW,
            #[cfg(gpu_fault_test)]
            injected: gpu_fault::Injected::NEW,
            #[cfg(fogona_gpu_governor)]
            governor: gpu_governor::Board::new(),
            clients: [0; proto::MAX_3D_CLIENTS],
            res: [ResSlot::EMPTY; proto::MAX_3D_HANDLES],
            bos: [BoSlot::EMPTY; MAX_BOS],
        }
    }

    #[inline(never)]
    pub fn init_in_place(&mut self) {
        if gpu_lifetime::advance().is_none(){self.ready=false;return}
        let magic = dram_r32(HANDOFF_PA);
        let sqe_ok = dram_r32(HANDOFF_PA + 12);
        self.ready = magic == HANDOFF_MAGIC && sqe_ok == 1;
        self.wptr = 0;
        if self.ready {
            self.wptr = mmio_r32(A6XX_CP_RB_WPTR) & RB_MASK;
            #[cfg(fogona_vulkan)]
            if !loader_root_verified()||self.smmu_fsr()!=0||!self.poll_rb_idle_ms(100)||!self.soft_reset(){
                // A restarted service must not reuse its lost predecessor's
                // resources under an unproven private root or active DMA.
                self.ready=false;return;
            }
            dram_w32(FENCE_TS_PA, 0);
            dram_w32(CCU_TS_PA, 0);
            dram_w32(CCU_DEPTH_TS_PA, 0);
            mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, 0xffff_ffff);
            let _ = mmio_r32(A6XX_RBBM_INT_0_STATUS);
            // Enable SPI 209 fence completion (`CP_CACHE_FLUSH_TS`) + error/hang interrupts.
            mmio_w32(A6XX_RBBM_INT_0_MASK, RBBM_INT_ENABLE_MASK);
            unsafe { irq_ack(GPU_SLOT_IRQ) };
        }
    }

    pub fn lifetime_generation(&self)->u32{gpu_lifetime::current()}
    pub fn lifetime_ready(&self)->bool{self.ready&&gpu_lifetime::current()!=0}
    pub fn invalidate_lifetime(&mut self){self.ready=false;let _=gpu_lifetime::advance();}

    pub fn is_fence_submitted(&self, seqno: u32) -> bool {
        proto::fence_is_submitted(seqno, self.next_seqno)
    }

    fn rearm_err_irqs_if_idle(&mut self) {
        if self.err_masked != 0 && (mmio_r32(A6XX_RBBM_STATUS) & A6XX_RBBM_STATUS_BUSY_MASK) == 0 {
            mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, self.err_masked);
            let _ = mmio_r32(A6XX_RBBM_INT_0_STATUS);
            self.err_masked = 0;
            mmio_w32(A6XX_RBBM_INT_0_MASK, RBBM_INT_ENABLE_MASK);
        }
    }

    /// Everything submitted has been read and no unit has work: asked once,
    /// with nothing waited for (gpu_governor.rs `rest`).
    #[cfg(fogona_gpu_governor)]
    fn at_rest(&self) -> bool {
        mmio_r32(A6XX_CP_RB_RPTR) & RB_MASK == self.wptr && mmio_r32(A6XX_RBBM_STATUS) & !1 == 0
    }
    fn is_wedged(&mut self) -> bool {
        self.rearm_err_irqs_if_idle();
        self.err_masked != 0
    }

    fn wait_condition(&mut self, condition: WaitCondition, timeout_ms: u32) -> bool {
        let tpm = unsafe { ticks_per_ms };
        if tpm == 0 { return false; }
        let timeout = timeout_ms.clamp(1, 5000).saturating_mul(tpm);
        // Fence writes carry a completion IRQ. Sleep until that IRQ, with one
        // frame as the lost-IRQ check interval; retain the absolute timeout.
        // TLB sync has no IRQ: use 100 us timer checks, never a busy wait.
        // Other conditions retain their existing 1 ms blocking quantum.
        let quantum = match condition {
            WaitCondition::Fence(..) => tpm.saturating_mul(16),
            WaitCondition::Register(_, false) => (tpm / 10).max(1),
            _ => tpm,
        };
        gpu_wait::until(&mut WaitHardware { gpu: self, condition, failed: false }, timeout, quantum)
    }
    fn poll_rb_idle_ms(&mut self, timeout_ms: u32) -> bool {
        self.wait_condition(WaitCondition::Idle, timeout_ms)
    }
    fn wait_ring_dwords(&mut self, needed: u32) -> bool {
        self.wait_condition(WaitCondition::Ring(needed), 200)
    }
    fn wait_fence_blocking(&mut self, seq: u32, timeout_ms: u32, exact: bool) -> bool {
        #[cfg(fogona_gpu_governor)]
        let start = { self.governor.guessed = false; unsafe { ticks() } };
        let done = self.wait_condition(WaitCondition::Fence(seq, exact), timeout_ms);
        #[cfg(fogona_gpu_governor)]
        self.governor_waited(unsafe { ticks() }.wrapping_sub(start), unsafe { ticks_per_ms });
        done
    }
    fn wait_tlb_idle(&mut self, register: usize) -> bool {
        self.wait_condition(WaitCondition::Register(register, false), 10)
    }
    fn recovery_delay_us(&mut self, _us: u32) -> bool {
        // One urgent timer quantum covers both reset's100/10us minimums.
        let span = unsafe { ticks_per_ms }.max(1);
        self.wait_condition(WaitCondition::Delay(unsafe { ticks() }, span), 5)
    }

    /// Bounded Adreno 610 soft-reset recovery after a hang, CP fault, or SMMU fault.
    /// SQE microcode remains intact in CB0 `RO+X` (`0xf101_0000`), and clocks/GDSCs/SMMU
    /// stay live, so `services/gpu` can recover cleanly without rebooting or touching TZ.
    #[inline(never)]
    pub fn soft_reset(&mut self) -> bool {
        // The service refuses every call that leads here during a draw. Were
        // one to come, a reset would write this draw's fence for it.
        #[cfg(fogona_vulkan)]
        if self.flight.is_some() { self.invalidate_lifetime(); return false; }
        #[cfg(fogona_vulkan)]
        self.mesh.invalidate();
        if gpu_lifetime::advance().is_none(){self.ready=false;return false}
        if !self.ready {
            return false;
        }
        mmio_w32(A6XX_RBBM_INT_0_MASK, 0);

        // 1. Halt GBIF + RBBM GBIF with bounded 10 ms waits.
        mmio_w32(A6XX_GBIF_HALT, 1);
        let gbif_halted = self.wait_condition(WaitCondition::Register(A6XX_GBIF_HALT_ACK, true), 10);
        mmio_w32(A6XX_RBBM_GBIF_HALT, 1);
        let rbbm_halted = self.wait_condition(WaitCondition::Register(A6XX_RBBM_GBIF_HALT_ACK, true), 10);
        if !gbif_halted || !rbbm_halted {
            // DMA retirement is unproven. Keep every allocation and fence
            // owned; never fabricate completion after a failed reset.
            self.ready = false;
            return false;
        }

        // 2. Pulse RBBM_SW_RESET_CMD (mirrors loader/gpu.c).
        mmio_w32(A6XX_RBBM_SW_RESET_CMD, 1);
        let _ = mmio_r32(A6XX_RBBM_SW_RESET_CMD);
        if !self.recovery_delay_us(100) { self.ready = false; return false; }
        mmio_w32(A6XX_RBBM_SW_RESET_CMD, 0);
        let _ = mmio_r32(A6XX_RBBM_SW_RESET_CMD);
        if !self.recovery_delay_us(10) { self.ready = false; return false; }

        mmio_w32(A6XX_GBIF_HALT, 0);
        let _ = mmio_r32(A6XX_GBIF_HALT);
        mmio_w32(A6XX_RBBM_GBIF_HALT, 0);
        let _ = mmio_r32(A6XX_RBBM_GBIF_HALT);

        // Clear any latched SMMU CB0 fault bits (write-1-to-clear).
        let fsr = mmio_byte_r32(SMMU_CB0_FSR_OFF);
        if fsr != 0 {
            mmio_byte_w32(SMMU_CB0_FSR_OFF, fsr);
        }

        if !self.restart() { self.ready = false; return false; }

        // Advance DRAM timestamps past already-issued fences so subsequent waits stay monotonic.
        dram_w32(FENCE_TS_PA, self.next_seqno);
        dram_w32(CCU_TS_PA, self.next_seqno);
        dram_w32(CCU_DEPTH_TS_PA, self.next_seqno);
        self.serve_again()
    }

    /// Everything a reset lost is as after a reset: errors, state, interrupts.
    fn serve_again(&mut self) -> bool {
        mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, 0xffff_ffff);
        let _ = mmio_r32(A6XX_RBBM_INT_0_STATUS);
        self.err_masked = 0;
        self.comp_3d_static_ready = false;
        self.resets = self.resets.saturating_add(1);
        mmio_w32(A6XX_RBBM_INT_0_MASK, RBBM_INT_ENABLE_MASK);
        unsafe { irq_ack(GPU_SLOT_IRQ) };
        true
    }

    /// The GPU after a reset, at rest and on the loader's root: configured and
    /// started, its queue empty, its interrupts still masked.
    #[inline(never)]
    fn restart(&mut self) -> bool {
        // 3. Re-program static A610 block configuration (identical to loader/gpu.c).
        mmio_w32(A6XX_RBBM_SECVID_TSB_CNTL, 0);
        mmio_w64(A6XX_RBBM_SECVID_TSB_TRUSTED_BASE, 0);
        mmio_w32(A6XX_RBBM_SECVID_TSB_TRUSTED_SIZE, 0);

        const ADDR_MODE_REGS: [usize; 12] = [
            A6XX_CP_ADDR_MODE_CNTL, A6XX_VSC_ADDR_MODE_CNTL, A6XX_GRAS_ADDR_MODE_CNTL,
            A6XX_RB_ADDR_MODE_CNTL, A6XX_PC_ADDR_MODE_CNTL, A6XX_HLSQ_ADDR_MODE_CNTL,
            A6XX_VFD_ADDR_MODE_CNTL, A6XX_VPC_ADDR_MODE_CNTL, A6XX_UCHE_ADDR_MODE_CNTL,
            A6XX_SP_ADDR_MODE_CNTL, A6XX_TPL1_ADDR_MODE_CNTL, A6XX_RBBM_SECVID_TSB_ADDR_MODE,
        ];
        for &reg in &ADDR_MODE_REGS {
            mmio_w32(reg, 1);
        }
        mmio_w32(A6XX_RBBM_CLOCK_CNTL, 0);
        mmio_w32(A6XX_GBIF_QSB_SIDE0, 0x0007_1620);
        mmio_w32(A6XX_GBIF_QSB_SIDE1, 0x0007_1620);
        mmio_w32(A6XX_GBIF_QSB_SIDE2, 0x0007_1620);
        mmio_w32(A6XX_GBIF_QSB_SIDE3, 0x0007_1620);
        mmio_w32(A6XX_RBBM_GBIF_CLIENT_QOS_CNTL, 3);

        mmio_w64(A6XX_UCHE_WRITE_RANGE_MAX, 0x0001_ffff_ffff_ffc0);
        mmio_w64(A6XX_UCHE_WRITE_THRU_BASE, 0x0001_ffff_ffff_f000);
        mmio_w64(A6XX_UCHE_TRAP_BASE, 0x0001_ffff_ffff_f000);
        mmio_w64(A6XX_UCHE_GMEM_RANGE_MIN, 0x0000_0000_0010_0000);
        mmio_w64(A6XX_UCHE_GMEM_RANGE_MAX, 0x0000_0000_0012_0fff);
        mmio_w32(A6XX_UCHE_FILTER_CNTL, 0x0000_0804);
        mmio_w32(A6XX_UCHE_CACHE_WAYS, 4);
        mmio_w32(A6XX_UCHE_CLIENT_PF, 0x0000_0081);

        mmio_w32(A6XX_CP_ROQ_THRESHOLDS_2, 0x0080_0060);
        mmio_w32(A6XX_CP_ROQ_THRESHOLDS_1, 0x4020_1b16);
        mmio_w32(A6XX_CP_MEM_POOL_SIZE, 48);
        mmio_w32(A6XX_CP_MEM_POOL_DBG_ADDR, 47);
        mmio_w32(A6XX_PC_DBG_ECO_CNTL, 0x0008_0000);
        mmio_w32(A6XX_CP_AHB_CNTL, 1);

        mmio_w32(A6XX_RB_NC_MODE_CNTL, 0x0b);
        mmio_w32(A6XX_TPL1_NC_MODE_CNTL, 0x0b);
        mmio_w32(A6XX_SP_NC_MODE_CNTL, 0x0b);

        mmio_w32(A6XX_RBBM_PERFCTR_CNTL, 1);
        mmio_w32(A6XX_RBBM_PERFCTR_GPU_BUSY_MASK, 0xffff_ffff);
        mmio_w32(A6XX_CP_PERFCTR_CP_SEL_0, 0);
        mmio_w32(A6XX_RBBM_INTERFACE_HANG_INT_CTL, 0x401f_ffff);
        mmio_w32(A6XX_RBBM_INT_0_MASK, 0);

        // 4. Reset RB0 and re-boot SQE from intact RO+X SQE microcode.
        zero_device_words(pa_to_va(RB_PA), RB_DWORDS * 4);
        dram_w32(RPTR_PA, 0);
        self.wptr = 0;

        mmio_w64(A6XX_CP_SQE_INSTR_BASE, SQE_PA as u64);
        mmio_w64(A6XX_CP_RB_BASE, RB_PA as u64);
        mmio_w32(A6XX_CP_RB_CNTL, 0x0800_020c);
        mmio_w64(A6XX_CP_RB_RPTR_ADDR, RPTR_PA as u64);
        mmio_w32(A6XX_CP_RB_RPTR, 0);
        mmio_w32(A6XX_CP_RB_WPTR, 0);
        mmio_w32(A6XX_CP_SQE_CNTL, 1);

        // 5. CP_ME_INIT -> CP_SET_SECURE_MODE(0) -> A610 A2D/sysmem preamble.
        self.rb_emit(pm4_pkt7(CP_ME_INIT, 8));
        self.rb_emit(0x0000_002f);
        self.rb_emit(0x0000_0003);
        self.rb_emit(0x2000_0000);
        self.rb_emit(0);
        self.rb_emit(0);
        self.rb_emit(0);
        self.rb_emit(0);
        self.rb_emit(0);
        dsb_sy();
        mmio_w32(A6XX_CP_RB_WPTR, self.wptr);
        let mut ok = self.poll_rb_idle_ms(100);

        if ok {
            self.rb_emit(pm4_pkt7(CP_SET_SECURE_MODE, 1));
            self.rb_emit(0);
            dsb_sy();
            mmio_w32(A6XX_CP_RB_WPTR, self.wptr);
            ok = self.poll_rb_idle_ms(100);
        }

        if ok {
            self.rb_emit(pm4_pkt4(A6XX_UCHE_UNKNOWN_0E12, 1));
            self.rb_emit(0x1000_0000);
            self.rb_emit(pm4_pkt4(A6XX_RB_RBP_CNTL, 1));
            self.rb_emit(1);
            self.rb_emit(pm4_pkt4(A6XX_RB_DBG_ECO_CNTL, 1));
            self.rb_emit(0x0410_0000);
            self.rb_emit(pm4_pkt4(A6XX_PC_MODE_CNTL, 2));
            self.rb_emit(0x0000_000f);
            self.rb_emit(0);
            self.rb_emit(pm4_pkt4(A6XX_VFD_POWER_CNTL, 1));
            self.rb_emit(0);
            self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
            self.rb_emit(0);
            self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
            self.rb_emit(12);
            self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
            self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
            self.rb_emit(0x0100_0001);
            dsb_sy();
            mmio_w32(A6XX_CP_RB_WPTR, self.wptr);
            ok = self.poll_rb_idle_ms(100);
        }

        ok
    }

    pub fn on_irq(&mut self) -> u32 {
        if !self.ready {
            return 0;
        }
        let st = mmio_r32(A6XX_RBBM_INT_0_STATUS);
        let err_bits = st & RBBM_INT_ERR_MASK;
        if err_bits != 0 {
            self.err_irq_count = self.err_irq_count.wrapping_add(1);
            let cp_int = mmio_r32(A6XX_CP_INTERRUPT_STATUS) as u64;
            let cp_fault = mmio_r32(A6XX_CP_HW_FAULT) as u64;
            self.last_cp_err = cp_int | (cp_fault << 32);
            self.last_ib1_rem = mmio_r32(A6XX_CP_IB1_REM_SIZE);
            // Mask any asserted error/hang bits until RBBM returns idle so level IRQs never storm.
            self.err_masked |= err_bits;
            mmio_w32(A6XX_RBBM_INT_0_MASK, RBBM_INT_ENABLE_MASK & !self.err_masked);
        }
        if st != 0 {
            // Clear RBBM status and flush posted AHB write before re-enabling level-sensitive SPI 209.
            mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, st);
            let _ = mmio_r32(A6XX_RBBM_INT_0_STATUS);
        }
        self.irq_count = self.irq_count.wrapping_add(1);
        unsafe { irq_ack(GPU_SLOT_IRQ) };
        st
    }

    fn smmu_fsr(&mut self) -> u32 {
        let fsr = mmio_byte_r32(SMMU_CB0_FSR_OFF) & SMMU_FSR_FAULT_MASK;
        if fsr != 0 {
            self.faults = self.faults.saturating_add(1);
        }
        fsr
    }

    pub fn get_param(&mut self, param: u32) -> Option<u64> {
        if !self.ready {
            return None;
        }
        match param {
            proto::MSM_PARAM_GPU_ID => Some(A610_GPU_ID),
            proto::MSM_PARAM_GMEM_SIZE => Some(A610_GMEM_SIZE),
            proto::MSM_PARAM_CHIP_ID => Some(A610_CHIP_ID),
            proto::MSM_PARAM_MAX_FREQ => Some(A610_MAX_FREQ),
            proto::MSM_PARAM_TIMESTAMP => {
                let lo = mmio_r32(A6XX_GMU_AO_COUNTER_L) as u64;
                let hi = mmio_r32(A6XX_GMU_AO_COUNTER_H) as u64;
                Some((hi << 32) | lo)
            }
            proto::MSM_PARAM_GMEM_BASE => Some(A610_GMEM_BASE),
            proto::MSM_PARAM_NR_RINGS => Some(1),
            proto::MSM_PARAM_PP_PGTABLE => Some(0),
            proto::MSM_PARAM_FAULTS => Some(self.faults),
            proto::MSM_PARAM_SUSPENDS => Some(0),
            proto::MSM_PARAM_SYSPROF => Some(0),
            proto::MSM_PARAM_VA_START => Some(GEM_POOL_PA as u64),
            proto::MSM_PARAM_VA_SIZE => Some((GEM_POOL_END - GEM_POOL_PA) as u64),
            proto::MSM_PARAM_HIGHEST_BANK_BIT => Some(14),
            proto::MSM_PARAM_RAYTRACING => Some(0),
            proto::MSM_PARAM_UBWC_SWIZZLE => Some(0),
            proto::MSM_PARAM_MACROTILE_MODE => Some(0),
            proto::VIOLET_PARAM_IRQ_COUNT => Some(self.irq_count),
            proto::VIOLET_PARAM_ERR_IRQ_COUNT => Some(self.err_irq_count),
            proto::VIOLET_PARAM_COMP_COUNT => Some(self.comp_count),
            proto::VIOLET_PARAM_STAGE_COUNT => Some(self.stage_count),
            proto::VIOLET_PARAM_COMP_US_LAST => Some(self.comp_us_last as u64),
            proto::VIOLET_PARAM_COMP_US_MAX => Some(self.comp_us_max as u64),
            proto::VIOLET_PARAM_CP_ERR => Some(self.last_cp_err),
            proto::VIOLET_PARAM_CP_IB1_REM => Some(self.last_ib1_rem as u64),
            _ => None,
        }
    }

    /// First-fit 4 KiB-aligned interval allocator across BOTH legacy GEM BOs and 3D handles.
    fn alloc_pool_range(&self, size: u32, target: bool) -> Option<u32> {
        let bos = self.bos.iter().filter(|b| b.in_use()).map(|b| b.pa..b.pa + b.size);
        let resources = self.res.iter().filter(|r| r.in_use()).map(|r| r.pa..r.pa + r.size);
        gpu_pool::find_space(GEM_POOL_PA..GEM_POOL_END, size, target, bos.chain(resources))
    }

    pub fn gem_new(&mut self, req_size: u32, _flags: u32) -> Option<(u32, u64, u32)> {
        if !self.ready || req_size == 0 || req_size > proto::MAX_BO_BYTES {
            return None;
        }
        let size = align_up(req_size, PAGE_SIZE)?;
        if size == 0 || size > proto::MAX_BO_BYTES {
            return None;
        }
        let slot_idx = self.bos.iter().position(|b| !b.in_use())?;
        let cand = self.alloc_pool_range(size, false)?;

        zero_device_words(pa_to_va(cand), size);
        self.bos[slot_idx] = BoSlot { pa: cand, size };
        self.pool_used = self.pool_used.saturating_add(size);
        let handle = (slot_idx as u32) + 1;
        Some((handle, cand as u64, size))
    }

    fn find_bo(&self, handle: u32) -> Option<BoSlot> {
        if handle == 0 || (handle as usize) > MAX_BOS {
            return None;
        }
        let b = self.bos[(handle - 1) as usize];
        if b.in_use() { Some(b) } else { None }
    }

    pub fn gem_close(&mut self, handle: u32) -> bool {
        if !self.ready { return false; }
        if handle == 0 || (handle as usize) > MAX_BOS {
            return false;
        }
        let slot = &mut self.bos[(handle - 1) as usize];
        if !slot.in_use() {
            return false;
        }
        #[cfg(fogona_vulkan)]
        {
            self.legacy_map = 0;
        }
        self.pool_used = self.pool_used.saturating_sub(slot.size);
        *slot = BoSlot::EMPTY;
        true
    }

    pub fn bo_write(&self, handle: u32, offset: u32, data: &[u8]) -> bool {
        if !self.ready {
            return false;
        }
        let Some(bo) = self.find_bo(handle) else { return false };
        let Some(end) = offset.checked_add(data.len() as u32) else { return false };
        if end > bo.size {
            return false;
        }
        copy_to_device(pa_to_va(bo.pa + offset), data);
        true
    }

    pub fn bo_read(&self, handle: u32, offset: u32, out: &mut [u8]) -> bool {
        if !self.ready {
            return false;
        }
        let Some(bo) = self.find_bo(handle) else { return false };
        let Some(end) = offset.checked_add(out.len() as u32) else { return false };
        if end > bo.size {
            return false;
        }
        copy_from_device(out, pa_to_va(bo.pa + offset));
        true
    }

    fn range_in_allocated_bo(&self, iova: u32, byte_len: u32) -> bool {
        let Some(end) = iova.checked_add(byte_len) else { return false };
        if iova < GEM_POOL_PA || end > GEM_POOL_END {
            return false;
        }
        self.bos.iter().any(|b| b.in_use() && iova >= b.pa && end <= b.pa + b.size)
    }

    #[inline(never)]
    fn rb_emit(&mut self, word: u32) {
        let va = pa_to_va(RB_PA) + (self.wptr as usize) * 4;
        unsafe { (va as *mut u32).write_volatile(word) };
        self.wptr = (self.wptr + 1) & RB_MASK;
    }

    fn rb_free_dwords(&self) -> u32 {
        let rptr = mmio_r32(A6XX_CP_RB_RPTR) & RB_MASK;
        let used = self.wptr.wrapping_sub(rptr) & RB_MASK;
        RB_DWORDS - 1 - used
    }

    /// Flush CCU color -> WFI -> `CACHE_FLUSH_TS | IRQ` (SPI 209) and kick `WPTR`.
    fn emit_fence_and_kick(&mut self, seqno: u32) {
        self.rearm_err_irqs_if_idle();
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 4));
        self.rb_emit(0x1d); // PC_CCU_FLUSH_COLOR_TS
        self.rb_emit(CCU_TS_PA);
        self.rb_emit(0);
        self.rb_emit(seqno);
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 4));
        self.rb_emit(0x8000_0004); // CACHE_FLUSH_TS | IRQ (SPI 209)
        self.rb_emit(FENCE_TS_PA);
        self.rb_emit(0);
        self.rb_emit(seqno);

        dsb_sy();
        mmio_w32(A6XX_CP_RB_WPTR, self.wptr);
    }

    pub fn submit(&mut self, cmd_bytes: &[u8], nr_cmds: usize) -> Result<(u32, u32, u32), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if self.is_wedged() {
            return Err(BUSY);
        }
        if nr_cmds == 0 || nr_cmds > proto::MAX_SUBMIT_CMDS {
            return Err(INVALID);
        }

        // Validate every IB1 buffer before touching RB0.
        let mut cmds = [(0u32, 0u32); proto::MAX_SUBMIT_CMDS];
        for i in 0..nr_cmds {
            let off = i * proto::SUBMIT_CMD_BYTES;
            let iova_lo = u32::from_le_bytes(cmd_bytes[off..off + 4].try_into().unwrap());
            let iova_hi = u32::from_le_bytes(cmd_bytes[off + 4..off + 8].try_into().unwrap());
            let dwords = u32::from_le_bytes(cmd_bytes[off + 8..off + 12].try_into().unwrap());
            if iova_hi != 0 || dwords == 0 || (iova_lo & 3) != 0 {
                return Err(INVALID);
            }
            let Some(byte_len) = dwords.checked_mul(4) else { return Err(INVALID) };
            if !self.range_in_allocated_bo(iova_lo, byte_len) {
                return Err(INVALID);
            }
            cmds[i] = (iova_lo, dwords);
        }

        // Wait briefly if ring is nearly full.
        let needed = (nr_cmds as u32) * 4 + 24;
        if !self.wait_ring_dwords(needed) { return Err(BUSY); }

        self.comp_3d_static_ready = false;
        let seqno = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;

        // Invalidate UCHE L2 (0x31 = CACHE_INVALIDATE) + CCU color/depth before user IB1s
        // so VFD/SP/TPL1 always see fresh CPU-written vertex, uniform, and shader BO data.
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31); // CACHE_INVALIDATE (UCHE L2)
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x18); // PC_CCU_INVALIDATE_DEPTH
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));

        // Execute each validated IB1.
        for &(iova, dwords) in &cmds[..nr_cmds] {
            self.rb_emit(pm4_pkt7(CP_INDIRECT_BUFFER, 3));
            self.rb_emit(iova);
            self.rb_emit(0);
            self.rb_emit(dwords);
        }

        self.emit_fence_and_kick(seqno);

        let rptr = mmio_r32(A6XX_CP_RB_RPTR) & RB_MASK;
        let fsr = self.smmu_fsr();
        Ok((seqno, (rptr << 16) | self.wptr, fsr))
    }

    pub fn wait_fence(&mut self, seqno: u32, timeout_ms: u32) -> (bool, u32, u32, u32) {
        if !self.ready { return (false, 0, 0, 0); }
        if !self.is_fence_submitted(seqno) {
            return (false, dram_r32(FENCE_TS_PA), mmio_r32(A6XX_RBBM_STATUS), self.smmu_fsr());
        }
        let ok = self.wait_fence_blocking(seqno, timeout_ms, false);
        let done = dram_r32(FENCE_TS_PA);
        let status = mmio_r32(A6XX_RBBM_STATUS);
        let fsr = self.smmu_fsr();
        #[cfg(fogona_vulkan)]
        if !ok { let _ = self.stop_play(); }
        #[cfg(not(fogona_vulkan))]
        if !ok { let _ = self.soft_reset(); }
        (ok, done, status, fsr)
    }

    /// Blit rows `[y0, y0 + h)` from a validated GEM BO (`bo.pa`) -> Open compositor surface.
    pub fn blit_bo_to_surface(&mut self, handle: u32, surf_idx: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if surf_idx as usize >= OPEN_SURF_PA.len() || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
            return Err(INVALID);
        }
        let Some(bo) = self.find_bo(handle) else {
            return Err(INVALID);
        };
        let needed_bytes = (y0 + h).saturating_mul(SCREEN_STRIDE);
        if bo.size < needed_bytes {
            return Err(INVALID);
        }
        self.blit_a2d(bo.pa, OPEN_SURF_PA[surf_idx as usize], y0, h)
    }

    /// Blit rows `[y0, y0 + h)` from Open compositor surface -> MDSS scanout FB (`0x5c00_0000`).
    pub fn blit_surface_to_scanout(&mut self, surf_idx: u32, fb_idx: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if surf_idx as usize >= OPEN_SURF_PA.len() || fb_idx > 1 || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
            return Err(INVALID);
        }
        self.blit_a2d(OPEN_SURF_PA[surf_idx as usize], SCANOUT_FB_PA[fb_idx as usize], y0, h)
    }

    pub fn blit_scanout_to_scanout(&mut self, src_fb: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if src_fb > 1 || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
            return Err(INVALID);
        }
        let dst_fb = 1 - src_fb;
        self.blit_a2d(SCANOUT_FB_PA[src_fb as usize], SCANOUT_FB_PA[dst_fb as usize], y0, h)
    }

    /// Hardware A2D linear BGRA8888 copy of `720 x h` starting at row `y0` (every row is 64-byte aligned).
    fn blit_a2d(&mut self, src_base_pa: u32, dst_base_pa: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if self.is_wedged() {
            return Err(BUSY);
        }
        let row_off = y0 * SCREEN_STRIDE;
        let src_pa = src_base_pa + row_off;
        let dst_pa = dst_base_pa + row_off;
        let pitch_units = SCREEN_STRIDE >> 6; // 2880 >> 6 = 45

        if !self.wait_ring_dwords(64) { return Err(BUSY); }

        self.comp_3d_static_ready = false;
        let seqno = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;

        // Invalidate UCHE L2 + CCU so A2D always reads fresh source pixels.
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31); // CACHE_INVALIDATE
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
        self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
        self.rb_emit(0);
        self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
        self.rb_emit(12); // RM6_BLIT2DSCALE
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
        self.rb_emit(0x0100_0001);

        self.rb_emit(pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7));
        self.rb_emit(0x00f0_3000); // solid_color=0, fmt=0x30, mask=0xf
        self.rb_emit(0);
        self.rb_emit((SCREEN_W - 1) << 8); // GRAS_A2D_SRC_XMAX (s16.8 fixed point)
        self.rb_emit(0);
        self.rb_emit((h - 1) << 8);        // GRAS_A2D_SRC_YMAX (s16.8 fixed point)
        self.rb_emit(0);
        self.rb_emit(((h - 1) << 16) | (SCREEN_W - 1));

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2));
        self.rb_emit(0x00f0_3000);
        self.rb_emit(0);
        self.rb_emit(pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1));
        self.rb_emit(0x0000_f180);

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4));
        self.rb_emit(0x0000_0430); // WXYZ | FMT6_8_8_8_8_UNORM | LINEAR
        self.rb_emit(dst_pa);
        self.rb_emit(0);
        self.rb_emit(pitch_units);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_TEXTURE_INFO, 5));
        self.rb_emit(0x0050_0430);
        self.rb_emit((h << 15) | SCREEN_W);
        self.rb_emit(src_pa);
        self.rb_emit(0);
        self.rb_emit(pitch_units << 9);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_FLAG_BASE, 3));
        self.rb_emit(0);
        self.rb_emit(0);
        self.rb_emit(0);

        self.rb_emit(pm4_pkt7(CP_BLIT, 1));
        self.rb_emit(3); // BLIT_OP_SCALE

        self.emit_fence_and_kick(seqno);

        let (ok, ..) = self.wait_fence(seqno, 500);
        if ok { Ok(seqno) } else { Err(BUSY) }
    }

    /// Stage rows `[y0, y0 + h)` from `OPEN_SURF_PA[src_surf]` into private compositor slot `0..=2`.
    pub fn stage_open_surface(&mut self, slot: u32, src_surf: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if slot >= proto::STAGE_SLOTS as u32
            || src_surf as usize >= OPEN_SURF_PA.len()
            || y0 >= SCREEN_H
            || h == 0
            || y0.saturating_add(h) > SCREEN_H
        {
            return Err(INVALID);
        }
        let src_pa = OPEN_SURF_PA[src_surf as usize];
        let dst_pa = STAGE_PA_BASE + slot * STAGE_SLOT_STRIDE;
        let res = self.blit_a2d(src_pa, dst_pa, y0, h);
        if res.is_ok() {
            self.stage_count = self.stage_count.wrapping_add(1);
        }
        res
    }

    fn ensure_comp_assets(&mut self) {
        if self.comp_assets_ready {
            return;
        }
        let shaders: &[(u32, u32, &[u32])] = &[
            (COMP_VS_PA, 128, &IR3_VS),
            (COMP_FS_BEHIND_PA, 128, &IR3_FS_BEHIND),
            (COMP_FS_WINDOW_PA, 512, &IR3_FS_WINDOW),
            (COMP_FS_SOLID_PA, 128, &IR3_FS_SOLID),
            (COMP_FS_BEHIND_CORNER_PA, 256, &IR3_FS_BEHIND_CORNER),
            (COMP_FS_SOLID_CORNER_PA, 256, &IR3_FS_SOLID_CORNER),
            (COMP_FS_APP_RECT_PA, 128, &IR3_FS_APP_RECT),
            (COMP_FS_APP_CORNER_PA, 256, &IR3_FS_APP_CORNER),
            (COMP_FS_WINDOW_RECT_PA, 512, &IR3_FS_WINDOW_RECT),
        ];
        for &(pa, bytes, words) in shaders {
            zero_device_words_raw(pa_to_va(pa), bytes);
            for (i, &w) in words.iter().enumerate() {
                dram_w32_raw(pa + (i as u32) * 4, w);
            }
        }
        zero_device_words_raw(pa_to_va(COMP_BORDER_PA), 128);
        // Sampler 0: bilinear + clamp-to-edge; Sampler 1: nearest + clamp-to-edge.
        let s0 = [0x0000_092au32, 0x0000_0010, 0, 0];
        let s1 = [0x0000_0920u32, 0x0000_0010, 0, 0];
        for (i, &w) in s0.iter().enumerate() {
            dram_w32_raw(COMP_SAMPLERS_PA + (i as u32) * 4, w);
        }
        for (i, &w) in s1.iter().enumerate() {
            dram_w32_raw(COMP_SAMPLERS_PA + 16 + (i as u32) * 4, w);
        }
        dsb_sy();
        self.comp_assets_ready = true;
    }

    /// Hardware A2D `BLIT_OP_SCALE` with bilinear filter + hardware scissor onto `dst_pa`.
    fn emit_a2d_scaled_clipped(
        &mut self,
        src_pa: u32,
        dst_pa: u32,
        dest: RectI,
        src_q8: [u32; 4],
    ) {
        let pitch_units = SCREEN_STRIDE >> 6;
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31); // CACHE_INVALIDATE
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
        self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
        self.rb_emit(0);
        self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
        self.rb_emit(12); // RM6_BLIT2DSCALE
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
        self.rb_emit(0x0100_0001);

        self.rb_emit(pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7));
        self.rb_emit(0x00f1_3000); // SCISSOR=1 | MASK=0xf | FMT6_8_8_8_8_UNORM
        self.rb_emit(src_q8[0]);
        self.rb_emit(src_q8[1]);
        self.rb_emit(src_q8[2]);
        self.rb_emit(src_q8[3]);
        let tl = ((dest[1] as u32) << 16) | (dest[0] as u32);
        let br = (((dest[3] - 1) as u32) << 16) | ((dest[2] - 1) as u32);
        self.rb_emit(tl);
        self.rb_emit(br);

        self.rb_emit(pm4_pkt4(A6XX_GRAS_A2D_SCISSOR_TL, 2));
        self.rb_emit(tl);
        self.rb_emit(br);

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2));
        self.rb_emit(0x00f1_3000);
        self.rb_emit(0);
        self.rb_emit(pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1));
        self.rb_emit(0x0000_f180);

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4));
        self.rb_emit(0x0000_0430); // WXYZ | FMT6_8_8_8_8_UNORM | LINEAR
        self.rb_emit(dst_pa);
        self.rb_emit(0);
        self.rb_emit(pitch_units);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_TEXTURE_INFO, 5));
        self.rb_emit(0x0051_0430); // FILTER=1 (bilinear) | WXYZ | FMT6_8_8_8_8_UNORM | LINEAR
        self.rb_emit((SCREEN_H << 15) | SCREEN_W);
        self.rb_emit(src_pa);
        self.rb_emit(0);
        self.rb_emit(pitch_units << 9);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_FLAG_BASE, 3));
        self.rb_emit(0);
        self.rb_emit(0);
        self.rb_emit(0);

        self.rb_emit(pm4_pkt7(CP_BLIT, 1));
        self.rb_emit(3); // BLIT_OP_SCALE
    }

    /// Composite one full-res motion frame directly onto `OPEN_SURF_PA[cmd.dst_surf]` on Adreno 610.
    #[inline(never)]
    pub fn motion_composite(&mut self, cmd: &proto::MotionGpuCmd) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if self.is_wedged() {
            return Err(BUSY);
        }
        if cmd.dst_surf as usize >= OPEN_SURF_PA.len()
            || cmd.home_slot >= proto::STAGE_SLOTS as u32
            || cmd.layer_count == 0
            || cmd.layer_count > 2
            || cmd.clip_x0 < 0
            || cmd.clip_y0 < 0
            || cmd.clip_x1 > SCREEN_W as i32
            || cmd.clip_y1 > SCREEN_H as i32
            || cmd.clip_x0 >= cmd.clip_x1
            || cmd.clip_y0 >= cmd.clip_y1
        {
            return Err(INVALID);
        }
        for i in 0..cmd.layer_count as usize {
            let l = &cmd.layers[i];
            if l.app_slot as u32 >= proto::STAGE_SLOTS as u32 || l.home_slot as u32 >= proto::STAGE_SLOTS as u32 {
                return Err(INVALID);
            }
        }

        let t0 = unsafe { ticks() };
        let clip: RectI = [cmd.clip_x0, cmd.clip_y0, cmd.clip_x1, cmd.clip_y1];
        let l0 = &cmd.layers[0];
        let l0_rw = l0.rect_w;
        let l0_rh = l0.rect_h;
        let l0_rect: RectI = [l0.rect_x, l0.rect_y, l0.rect_x + l0_rw, l0.rect_y + l0_rh];
        let l0_clipped = rect_isect(clip, l0_rect);
        let r0 = l0.corner.max(0);
        let can_cutout_l0 = l0.over == 0 && l0_clipped.is_some();
        let can_split_l0 = can_cutout_l0 && (r0 == 0 || (l0_rw >= 2 * r0 && l0_rh >= 2 * r0));
        let a2d_src_q8 = if can_split_l0
            && l0.has_app != 0
            && l0.cover == 0
            && l0.plain == 0
            && l0.in_place == 0
            && l0_rw > 0
            && (l0_rh as i64 * SCREEN_W as i64) <= (l0_rw as i64 * SCREEN_H as i64)
        {
            let cr = l0_clipped.unwrap();
            let rw64 = l0_rw as i64;
            let sx_min = ((cr[0] - l0.rect_x) as i64 * SCREEN_W as i64 * 256) / rw64;
            let sx_max = (((cr[2] - l0.rect_x) as i64 * SCREEN_W as i64 * 256) / rw64) - 256;
            let sy_min = ((cr[1] - l0.rect_y) as i64 * SCREEN_W as i64 * 256) / rw64;
            let sy_max = (((cr[3] - l0.rect_y) as i64 * SCREEN_W as i64 * 256) / rw64) - 256;
            let max_x = ((SCREEN_W - 1) as i64) << 8;
            let max_y = ((SCREEN_H - 1) as i64) << 8;
            if sx_min >= 0 && sx_max >= sx_min && sx_max <= max_x
                && sy_min >= 0 && sy_max >= sy_min && sy_max <= max_y
            {
                Some([sx_min as u32, sx_max as u32, sy_min as u32, sy_max as u32])
            } else {
                None
            }
        } else {
            None
        };
        let can_a2d_app = a2d_src_q8.is_some();
        let l0_covers_clip_square = l0_clipped == Some(clip) && r0 == 0 && l0.over == 0;
        let dst_pa = OPEN_SURF_PA[cmd.dst_surf as usize];

        // Pure A2D fast-path when un-rounded Layer 0 covers the entire clip with no second layer.
        if let (Some(src_q8), true, 1) = (a2d_src_q8, l0_covers_clip_square, cmd.layer_count) {
            if !self.wait_ring_dwords(64) { return Err(BUSY); }
            let seqno = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;
            self.emit_a2d_scaled_clipped(stage_pa(l0.app_slot as u32), dst_pa, clip, src_q8);
            self.emit_fence_and_kick(seqno);

            let (ok, ..) = self.wait_fence(seqno, 500);
            if ok {
                let dt_ticks = unsafe { ticks() }.wrapping_sub(t0) as u64;
                let tpm = unsafe { ticks_per_ms }.max(1) as u64;
                let dt_us = ((dt_ticks * 1000) / tpm) as u32;
                self.comp_count = self.comp_count.wrapping_add(1);
                self.comp_us_last = dt_us;
                if dt_us > self.comp_us_max {
                    self.comp_us_max = dt_us;
                }
                return Ok(seqno);
            } else {
                return Err(BUSY);
            }
        }

        self.ensure_comp_assets();

        fn next_vb_pa(vb_idx: &mut u32) -> Result<u32, u32> {
            if *vb_idx >= proto::COMP_MAX_QUADS {
                return Err(INVALID);
            }
            let pa = COMP_VB_PA + *vb_idx * 192;
            *vb_idx += 1;
            Ok(pa)
        }

        let mut vb_idx = 0u32;
        let mut ib = IbWriter::new(COMP_IB1_PA);

        if !self.comp_3d_static_ready {
            // Full initial 3D pipeline state + VFD[1..31] clearing + non-context WFI.
            ib.emit(pm4_pkt7(CP_SET_DRAW_STATE, 3));
            ib.emit(0x0004_0000); // DISABLE_ALL_GROUPS
            ib.emit(0);
            ib.emit(0);
            for amble_type in 0..3u32 {
                ib.emit(pm4_pkt7(CP_SET_AMBLE, 3));
                ib.emit(0);
                ib.emit(0);
                ib.emit(amble_type << 20);
            }
            ib.emit(pm4_pkt7(CP_SKIP_IB2_ENABLE_GLOBAL, 1));
            ib.emit(0);
            ib.emit(pm4_pkt7(CP_SKIP_IB2_ENABLE_LOCAL, 1));
            ib.emit(1);
            ib.emit(pm4_pkt7(CP_SET_VISIBILITY_OVERRIDE, 1));
            ib.emit(1);

            ib.zeros(0x08600, 1);
            ib.zeros(0x09600, 1);
            ib.zeros(0x09602, 1);
            ib.zeros(0x09e72, 1);
            ib.zeros(0x0ae00, 1);
            ib.zeros(0x0ae03, 2);
            ib.emit(pm4_pkt4(0x0ae0f, 1));
            ib.emit(0x0000_003f);
            ib.zeros(0x0b600, 1);
            ib.emit(pm4_pkt4(0x0b605, 1));
            ib.emit(0x0000_0044);
            ib.emit(pm4_pkt4(0x0be00, 2));
            ib.emit(0x0000_0080);
            ib.emit(0);
            ib.zeros(0x0be04, 1);
            ib.emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));

            ib.zeros(0x08094, 1);
            ib.zeros(0x08098, 1);
            ib.zeros(0x08872, 6);
            ib.zeros(0x08880, 7);
            ib.zeros(0x088d5, 1);
            ib.zeros(0x08900, 6);
            ib.zeros(0x08100, 2);
            ib.zeros(0x08103, 5);
            ib.zeros(0x08109, 2);
            ib.zeros(0x0a83b, 1);
            ib.zeros(0x0a863, 1);
            ib.zeros(0x0a894, 1);
            ib.zeros(0x0a9bb, 1);
            ib.zeros(0x0b801, 3);
            ib.zeros(0x0a801, 1);
            ib.zeros(0x0a81e, 4);
            ib.zeros(0x0a825, 1);
            ib.zeros(0x0a981, 1);
            ib.zeros(0x0a985, 4);
            ib.zeros(0x0a9a8, 2);
            ib.emit(pm4_pkt4(0x0ab00, 1));
            ib.emit(0x0000_0005); // SP_MODE_CNTL
            ib.zeros(0x0ab20, 1);
            ib.zeros(0x0b982, 1);
            ib.zeros(0x0bb11, 1);
            ib.zeros(0x0b180, 4);
            ib.emit(pm4_pkt4(0x0b300, 4));
            ib.emit(0);
            ib.emit(0x0000_0004);
            ib.emit(COMP_BORDER_PA);
            ib.emit(0);
            ib.emit(pm4_pkt4(0x0b309, 1));
            ib.emit(0x0000_00a2);

            ib.emit(pm4_pkt4(0x0a800, 1));
            ib.emit(0x0010_0100);
            ib.emit(pm4_pkt4(0x0a802, 2));
            ib.emit(0x0000_0002);
            ib.emit(0x0f00_0f04);
            ib.emit(pm4_pkt4(0x0a813, 1));
            ib.emit(0x0000_0400);
            ib.emit(pm4_pkt4(0x0a81b, 3));
            ib.emit(0);
            ib.emit(COMP_VS_PA);
            ib.emit(0);
            ib.emit(pm4_pkt4(0x0a823, 2));
            ib.emit(0x0000_0100);
            ib.emit(0x0000_0001);
            ib.emit(pm4_pkt4(0x0b800, 1));
            ib.emit(0x0000_0100);

            ib.emit(pm4_pkt4(0x0a989, 6));
            ib.emit(0);
            ib.emit(0);
            ib.emit(0x0000_000f);
            ib.emit(0xfcfc_fc00);
            ib.emit(0x0000_0001);
            ib.emit(0x0000_0004);
            ib.emit(pm4_pkt4(0x0a996, 1));
            ib.emit(0x0000_0030);
            ib.emit(pm4_pkt4(0x0a99e, 1));
            ib.emit(0);
            ib.emit(pm4_pkt4(0x0b980, 1));
            ib.emit(0x0000_0003); // SP_PS_WAVE_CNTL: THREAD128 | VARYINGS
            ib.emit(pm4_pkt4(0x0b983, 4));
            ib.emit(0xfcfc_fcfc);
            ib.emit(0xfcfc_fc00);
            ib.emit(0xfcfc_fcfc);
            ib.emit(0xfcfc_fcfc);

            ib.emit(pm4_pkt4(0x0a9e0, 2));
            ib.emit(COMP_SAMPLERS_PA);
            ib.emit(0);

            ib.emit(pm4_pkt4(0x0a000, 10));
            ib.emit(0x0000_0202);
            ib.emit(0xfcfc_fcfc);
            ib.emit(0xfcfc_fcfc);
            ib.emit(0xfcfc_fcfc);
            ib.emit(0xfcfc_fcfc);
            ib.emit(0xfcfc_fcfc);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0x0000_0003);
            ib.emit(pm4_pkt4(0x0a00e, 6));
            ib.emit(0);
            ib.emit(0);
            ib.emit(COMP_VB_PA);
            ib.emit(0);
            ib.emit(192);
            ib.emit(32);
            for vb in 1..32u32 {
                ib.zeros(0x0a010 + vb * 4, 4);
            }
            ib.emit(pm4_pkt4(0x0a090, 4));
            ib.emit(0x8820_0000);
            ib.emit(0);
            ib.emit(0x8820_0200);
            ib.emit(0);
            ib.emit(pm4_pkt4(0x0a0d0, 2));
            ib.emit(0x0000_000f);
            ib.emit(0x0000_004f);

            ib.emit(pm4_pkt4(0x09101, 1));
            ib.emit(0x00ff_ff00);
            ib.emit(pm4_pkt4(0x09104, 1));
            ib.emit(0x00ff_ffff);
            ib.zeros(0x09107, 2);
            ib.zeros(0x09200, 16);
            ib.zeros(0x09210, 2);
            ib.emit(pm4_pkt4(0x09212, 4));
            ib.emit(0xffff_fff0);
            ib.emit(0xffff_ffff);
            ib.emit(0xffff_ffff);
            ib.emit(0xffff_ffff);
            ib.zeros(0x09236, 1);
            ib.zeros(0x09300, 1);
            ib.emit(pm4_pkt4(0x09301, 7));
            ib.emit(0x00ff_0408);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0xff01_ff04);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0);
            ib.emit(pm4_pkt4(0x09311, 1));
            ib.emit(0x00ff_ff00);
            ib.emit(pm4_pkt4(0x09314, 1));
            ib.emit(0x00ff_ffff);
            ib.zeros(0x09806, 1);
            ib.zeros(0x09808, 1);
            ib.zeros(0x0980a, 1);
            ib.zeros(0x09980, 2);
            ib.emit(pm4_pkt4(0x09b00, 5));
            ib.emit(0);
            ib.emit(0x0000_0008);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0);
            ib.zeros(0x09b06, 2);

            ib.zeros(0x08000, 2);
            ib.emit(pm4_pkt4(0x08005, 2));
            ib.emit(0x0000_0001);
            ib.emit(0);
            ib.emit(pm4_pkt4(0x08010, 6));
            ib.emit(360.0f32.to_bits());
            ib.emit(360.0f32.to_bits());
            ib.emit(800.0f32.to_bits());
            ib.emit(800.0f32.to_bits());
            ib.emit(0.0f32.to_bits());
            ib.emit(1.0f32.to_bits());
            ib.emit(pm4_pkt4(0x08070, 2));
            ib.emit(0);
            ib.emit(1.0f32.to_bits());
            ib.zeros(0x08090, 1);
            ib.zeros(0x08099, 1);
            ib.zeros(0x0809b, 1);
            ib.emit(pm4_pkt4(0x080a0, 4));
            ib.emit(0x0000_0002);
            ib.emit(0x00c0_0000);
            ib.emit(0);
            ib.emit(0x0000_0004);
            ib.zeros(0x080af, 1);
            ib.emit(pm4_pkt4(0x08110, 1));
            ib.emit(0x0000_0002);
            ib.zeros(0x08114, 1); // GRAS_SU_DEPTH_CNTL = 0 (clean after 3D passes)

            ib.emit(pm4_pkt4(0x08800, 4));
            ib.emit(0x00c0_0000);
            ib.emit(0x0000_0010);
            ib.emit(0);
            ib.emit(0x0000_0004);
            ib.emit(pm4_pkt4(0x08809, 9));
            ib.emit(0x0000_0401);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0x0000_0001);
            ib.emit(0x0000_000f);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0);
            ib.emit(0x0000_0010);
            ib.zeros(0x08818, 7);
            ib.emit(pm4_pkt4(0x08864, 2));
            ib.emit(0);
            ib.emit(0xffff_0000);
            ib.zeros(0x08870, 2);
            ib.zeros(0x08890, 1);
            ib.zeros(0x08898, 1);
            ib.emit(pm4_pkt4(0x088c0, 2)); // RB_VIEWPORT_ZCLAMP_MIN/MAX
            ib.emit(0);
            ib.emit(1.0f32.to_bits());
            ib.zeros(0x088f0, 1);
        }

        // Per-frame dynamic preload + scissor + RB_MRT[0] surface (clean across A2D <-> 3D transitions).
        ib.emit(pm4_pkt7(CP_LOAD_STATE6_GEOM, 3));
        ib.emit(0x0062_0000);
        ib.emit(COMP_VS_PA);
        ib.emit(0);
        ib.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3));
        ib.emit((2 << 22) | (4 << 18) | (2 << 16));
        ib.emit(COMP_SAMPLERS_PA);
        ib.emit(0);
        ib.emit(pm4_pkt4(0x0a012, 2)); // VFD_VERTEX_BUFFER[0].SIZE, STRIDE
        ib.emit(192);
        ib.emit(32);

        let sc_min = ((cmd.clip_y0 as u32) << 16) | (cmd.clip_x0 as u32);
        let sc_max = (((cmd.clip_y1 as u32) - 1) << 16) | ((cmd.clip_x1 as u32) - 1);
        ib.emit(pm4_pkt4(0x080b0, 2));
        ib.emit(sc_min);
        ib.emit(sc_max);
        ib.emit(pm4_pkt4(0x080d0, 2));
        ib.emit(sc_min);
        ib.emit(sc_max);
        ib.emit(pm4_pkt4(0x080f0, 2));
        ib.emit(sc_min);
        ib.emit(sc_max);

        ib.emit(pm4_pkt4(0x08865, 1));
        ib.emit(0xffff_0000); // RB_BLEND_CNTL (blend off)
        ib.emit(pm4_pkt4(0x0a989, 1));
        ib.emit(0);           // SP_BLEND_CNTL
        ib.emit(pm4_pkt4(0x08820, 8));
        ib.emit(0x0000_0780); // COMPONENT_ENABLE = 0xf << 7
        ib.emit(0);
        ib.emit(0x0000_2030); // FMT6_8_8_8_8_UNORM | WXYZ
        ib.emit(SCREEN_STRIDE >> 6);
        ib.emit((SCREEN_W * SCREEN_H * 4) >> 6);
        ib.emit(dst_pa);
        ib.emit(0);
        ib.emit(0);

        let mut draws = 0u32;
        let home_pa = stage_pa(cmd.home_slot);
        let mut behind_tex_written = false;
        let zoom = cmd.zoom.clamp(512, 1024);
        let k = zoom as f32 / 1024.0;
        let home_uv = |r: RectI| -> [f32; 4] {
            if zoom >= 1024 {
                [
                    r[0] as f32 / SCREEN_W as f32,
                    r[1] as f32 / SCREEN_H as f32,
                    r[2] as f32 / SCREEN_W as f32,
                    r[3] as f32 / SCREEN_H as f32,
                ]
            } else {
                [
                    (360.0 + (r[0] as f32 - 360.0) / k) / SCREEN_W as f32,
                    (800.0 + (r[1] as f32 - 800.0) / k) / SCREEN_H as f32,
                    (360.0 + (r[2] as f32 - 360.0) / k) / SCREEN_W as f32,
                    (800.0 + (r[3] as f32 - 800.0) / k) / SCREEN_H as f32,
                ]
            }
        };

        // Pass 1: Background (`Behind`: Ground / Zoomed+Dimmed Home / Hole) outside Layer 0's opaque interior.
        if l0.over == 0 && !l0_covers_clip_square {
            let mut norm_regs = [[0i32; 4]; 8];
            let mut n_norm = 0usize;
            let mut corn_regs = [[0i32; 4]; 4];
            let mut n_corn = 0usize;
            if can_split_l0 {
                let l0_bbox = l0_clipped.unwrap();
                let mut sub = [[0i32; 4]; 4];
                let sn = push_subtract(clip, l0_bbox, &mut sub);
                for s in 0..sn {
                    norm_regs[n_norm] = sub[s];
                    n_norm += 1;
                }
                if r0 > 0 {
                    let cs = [
                        [l0.rect_x, l0.rect_y, l0.rect_x + r0, l0.rect_y + r0],
                        [l0.rect_x + l0_rw - r0, l0.rect_y, l0.rect_x + l0_rw, l0.rect_y + r0],
                        [l0.rect_x, l0.rect_y + l0_rh - r0, l0.rect_x + r0, l0.rect_y + l0_rh],
                        [l0.rect_x + l0_rw - r0, l0.rect_y + l0_rh - r0, l0.rect_x + l0_rw, l0.rect_y + l0_rh],
                    ];
                    for &c in &cs {
                        if let Some(cr) = rect_isect(clip, c) {
                            if can_a2d_app {
                                corn_regs[n_corn] = cr;
                                n_corn += 1;
                            } else {
                                norm_regs[n_norm] = cr;
                                n_norm += 1;
                            }
                        }
                    }
                }
            } else {
                norm_regs[0] = clip;
                n_norm = 1;
            }

            let keep = cmd.keep.min(32);
            let (hx0, hx1, hy0, hy1) = if zoom >= 1024 {
                (cmd.clip_x0, cmd.clip_x1, cmd.clip_y0, cmd.clip_y1)
            } else {
                let mut x0 = cmd.clip_x1;
                let mut x1 = cmd.clip_x0;
                for x in cmd.clip_x0..cmd.clip_x1 {
                    let sx = 360.0 + (x as f32 + 0.5 - 360.0) / k;
                    if sx >= 0.0 && sx < SCREEN_W as f32 {
                        if x < x0 { x0 = x; }
                        if x + 1 > x1 { x1 = x + 1; }
                    }
                }
                let mut y0 = cmd.clip_y1;
                let mut y1 = cmd.clip_y0;
                for y in cmd.clip_y0..cmd.clip_y1 {
                    let sy = 800.0 + (y as f32 + 0.5 - 800.0) / k;
                    if sy >= 0.0 && sy < SCREEN_H as f32 {
                        if y < y0 { y0 = y; }
                        if y + 1 > y1 { y1 = y + 1; }
                    }
                }
                (x0, x1, y0, y1)
            };

            let home_empty = hx0 >= hx1 || hy0 >= hy1;
            let home_rect: RectI = [hx0, hy0, hx1, hy1];
            let mut g_margins = [[0i32; 4]; 4];
            let n_g = if home_empty {
                g_margins[0] = clip;
                1
            } else {
                push_subtract(clip, home_rect, &mut g_margins)
            };

            let hole_rect: Option<RectI> = if !home_empty && cmd.has_hole != 0 && cmd.hole_w > 0 && cmd.hole_h > 0 {
                let (gx0, gx1, gy0, gy1) = if zoom >= 1024 {
                    (
                        cmd.hole_x.max(hx0),
                        (cmd.hole_x + cmd.hole_w).min(hx1),
                        cmd.hole_y.max(hy0),
                        (cmd.hole_y + cmd.hole_h).min(hy1),
                    )
                } else {
                    let mut x0 = hx1;
                    let mut x1 = hx0;
                    for x in hx0..hx1 {
                        let sx = (360.0 + (x as f32 + 0.5 - 360.0) / k) as i32;
                        if sx >= cmd.hole_x && sx < cmd.hole_x + cmd.hole_w {
                            if x < x0 { x0 = x; }
                            if x + 1 > x1 { x1 = x + 1; }
                        }
                    }
                    let mut y0 = hy1;
                    let mut y1 = hy0;
                    for y in hy0..hy1 {
                        let sy = (800.0 + (y as f32 + 0.5 - 800.0) / k) as i32;
                        if sy >= cmd.hole_y && sy < cmd.hole_y + cmd.hole_h {
                            if y < y0 { y0 = y; }
                            if y + 1 > y1 { y1 = y + 1; }
                        }
                    }
                    (x0, x1, y0, y1)
                };
                if gx0 < gx1 && gy0 < gy1 { Some([gx0, gy0, gx1, gy1]) } else { None }
            } else {
                None
            };

            let g = dim_argb_to_rgba_f32(cmd.ground, keep);
            let hg = if hole_rect.is_some() { dim_argb_to_rgba_f32(cmd.hole_ground, keep) } else { [0.0; 4] };
            let mul = keep as f32 / 32.0;
            let corner_c2 = [r0 as f32, (r0 * r0) as f32, (l0_rw - 1) as f32, (l0_rh - 1) as f32];

            // 1a. Normal Solid regions (`Ground` margins + `Hole`) via `IR3_FS_SOLID` (0 tex reads).
            let mut g_sent = false;
            for &reg in &norm_regs[..n_norm] {
                for &gm in &g_margins[..n_g] {
                    if let Some(q) = rect_isect(reg, gm) {
                        ib.bind_fs_program(COMP_FS_SOLID_PA, 1, 3, 4);
                        if !g_sent {
                            let consts = [
                                0.0, 0.0, 0.0, 0.0,
                                g[0], g[1], g[2], 1.0,
                                0.0, 0.0, 0.0, 0.0,
                                0.0, 0.0, 0.0, 0.0,
                            ];
                            ib.emit_fs_consts(4, &consts);
                            g_sent = true;
                        }
                        let vb_pa = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(vb_pa, q[0], q[1], q[2], q[3], 0.0, 0.0, 1.0, 1.0);
                        ib.emit_draw_quad(vb_pa);
                        draws += 1;
                    }
                }
            }
            if let Some(hr) = hole_rect {
                let mut hg_sent = false;
                for &reg in &norm_regs[..n_norm] {
                    if let Some(q) = rect_isect(reg, hr) {
                        ib.bind_fs_program(COMP_FS_SOLID_PA, 1, 3, 4);
                        if !hg_sent {
                            let consts = [
                                0.0, 0.0, 0.0, 0.0,
                                hg[0], hg[1], hg[2], 1.0,
                                0.0, 0.0, 0.0, 0.0,
                                0.0, 0.0, 0.0, 0.0,
                            ];
                            ib.emit_fs_consts(4, &consts);
                            hg_sent = true;
                        }
                        let vb_pa = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(vb_pa, q[0], q[1], q[2], q[3], 0.0, 0.0, 1.0, 1.0);
                        ib.emit_draw_quad(vb_pa);
                        draws += 1;
                    }
                }
            }

            // 1b. Normal `Home` regions (subtracting `Hole`) via `IR3_FS_BEHIND`.
            if !home_empty {
                let mut h_sent = false;
                for &reg in &norm_regs[..n_norm] {
                    if let Some(hsub) = rect_isect(reg, home_rect) {
                        let mut pieces = [[0i32; 4]; 4];
                        let pn = if let Some(hr) = hole_rect {
                            push_subtract(hsub, hr, &mut pieces)
                        } else {
                            pieces[0] = hsub;
                            1
                        };
                        for &q in &pieces[..pn] {
                            if !behind_tex_written {
                                write_tex_pair(COMP_TEXMEMOBJ_PA, home_pa, home_pa);
                                behind_tex_written = true;
                            }
                            ib.bind_fs_program(COMP_FS_BEHIND_PA, 1, 3, 4);
                            ib.bind_fs_textures(COMP_TEXMEMOBJ_PA);
                            if !h_sent {
                                let consts = [
                                    mul, mul, mul, 0.0,
                                    0.0, 0.0, 0.0, 1.0,
                                    0.0, 0.0, 0.0, 0.0,
                                    0.0, 0.0, 0.0, 0.0,
                                ];
                                ib.emit_fs_consts(4, &consts);
                                h_sent = true;
                            }
                            let uv = home_uv(q);
                            let vb_pa = next_vb_pa(&mut vb_idx)?;
                            emit_quad_vb(vb_pa, q[0], q[1], q[2], q[3], uv[0], uv[1], uv[2], uv[3]);
                            ib.emit_draw_quad(vb_pa);
                            draws += 1;
                        }
                    }
                }
            }

            // 1c. Corner Solid cutouts (`Ground` / `Hole` in `corn_regs`, only when A2D drew `l0`).
            if n_corn > 0 {
                let mut gc_sent = false;
                for &reg in &corn_regs[..n_corn] {
                    for &gm in &g_margins[..n_g] {
                        if let Some(q) = rect_isect(reg, gm) {
                            ib.bind_fs_program(COMP_FS_SOLID_CORNER_PA, 2, 3, 4);
                            if !gc_sent {
                                let consts = [
                                    0.0, 0.0, 0.0, 0.0,
                                    g[0], g[1], g[2], 1.0,
                                    corner_c2[0], corner_c2[1], corner_c2[2], corner_c2[3],
                                    0.0, 0.0, 0.0, 0.0,
                                ];
                                ib.emit_fs_consts(4, &consts);
                                gc_sent = true;
                            }
                            let vb_pa = next_vb_pa(&mut vb_idx)?;
                            emit_quad_vb_uv4(
                                vb_pa, q[0], q[1], q[2], q[3],
                                0.0, 0.0, 1.0, 1.0,
                                (q[0] - l0.rect_x) as f32, (q[1] - l0.rect_y) as f32,
                                (q[2] - l0.rect_x) as f32, (q[3] - l0.rect_y) as f32,
                            );
                            ib.emit_draw_quad(vb_pa);
                            draws += 1;
                        }
                    }
                }
                if let Some(hr) = hole_rect {
                    let mut hc_sent = false;
                    for &reg in &corn_regs[..n_corn] {
                        if let Some(q) = rect_isect(reg, hr) {
                            ib.bind_fs_program(COMP_FS_SOLID_CORNER_PA, 2, 3, 4);
                            if !hc_sent {
                                let consts = [
                                    0.0, 0.0, 0.0, 0.0,
                                    hg[0], hg[1], hg[2], 1.0,
                                    corner_c2[0], corner_c2[1], corner_c2[2], corner_c2[3],
                                    0.0, 0.0, 0.0, 0.0,
                                ];
                                ib.emit_fs_consts(4, &consts);
                                hc_sent = true;
                            }
                            let vb_pa = next_vb_pa(&mut vb_idx)?;
                            emit_quad_vb_uv4(
                                vb_pa, q[0], q[1], q[2], q[3],
                                0.0, 0.0, 1.0, 1.0,
                                (q[0] - l0.rect_x) as f32, (q[1] - l0.rect_y) as f32,
                                (q[2] - l0.rect_x) as f32, (q[3] - l0.rect_y) as f32,
                            );
                            ib.emit_draw_quad(vb_pa);
                            draws += 1;
                        }
                    }
                }

                // 1d. Corner `Home` cutouts (`IR3_FS_BEHIND_CORNER`).
                if !home_empty {
                    let mut bhc_sent = false;
                    for &reg in &corn_regs[..n_corn] {
                        if let Some(hsub) = rect_isect(reg, home_rect) {
                            let mut pieces = [[0i32; 4]; 4];
                            let pn = if let Some(hr) = hole_rect {
                                push_subtract(hsub, hr, &mut pieces)
                            } else {
                                pieces[0] = hsub;
                                1
                            };
                            for &q in &pieces[..pn] {
                                if !behind_tex_written {
                                    write_tex_pair(COMP_TEXMEMOBJ_PA, home_pa, home_pa);
                                    behind_tex_written = true;
                                }
                                ib.bind_fs_program(COMP_FS_BEHIND_CORNER_PA, 2, 3, 4);
                                ib.bind_fs_textures(COMP_TEXMEMOBJ_PA);
                                if !bhc_sent {
                                    let consts = [
                                        mul, mul, mul, 0.0,
                                        0.0, 0.0, 0.0, 1.0,
                                        corner_c2[0], corner_c2[1], corner_c2[2], corner_c2[3],
                                        0.0, 0.0, 0.0, 0.0,
                                    ];
                                    ib.emit_fs_consts(4, &consts);
                                    bhc_sent = true;
                                }
                                let uv = home_uv(q);
                                let vb_pa = next_vb_pa(&mut vb_idx)?;
                                emit_quad_vb_uv4(
                                    vb_pa, q[0], q[1], q[2], q[3],
                                    uv[0], uv[1], uv[2], uv[3],
                                    (q[0] - l0.rect_x) as f32, (q[1] - l0.rect_y) as f32,
                                    (q[2] - l0.rect_x) as f32, (q[3] - l0.rect_y) as f32,
                                );
                                ib.emit_draw_quad(vb_pa);
                                draws += 1;
                            }
                        }
                    }
                }
            }
        }

        // Pass 2: Window layers (Layer 0 skipped when A2D already rendered it; Layer 1 when dual-closing).
        let mut blend_enabled = false;
        let start_layer = if can_a2d_app { 1 } else { 0 };
        for i in start_layer..cmd.layer_count as usize {
            let l = &cmd.layers[i];
            if l.rect_w <= 0 || l.rect_h <= 0 {
                continue;
            }
            let l_rect: RectI = [l.rect_x, l.rect_y, l.rect_x + l.rect_w, l.rect_y + l.rect_h];
            let Some(l_clipped) = rect_isect(clip, l_rect) else {
                continue;
            };

            let plain = l.plain.min(256);
            let cover = if l.has_app == 0 {
                256 - plain
            } else {
                l.cover.min(256 - plain)
            };
            let inv = 256 - cover - plain;
            let use_rb_blend = l.in_place != 0 && l.over != 0 && cover > 0;
            if use_rb_blend != blend_enabled {
                ib.emit_blend(use_rb_blend);
                blend_enabled = use_rb_blend;
            }

            let tex_pa = COMP_TEXMEMOBJ_PA + ((i as u32) + 1) * 128;
            let t0_pa = stage_pa(if l.has_app != 0 { l.app_slot as u32 } else { l.home_slot as u32 });
            let t1_pa = stage_pa(l.home_slot as u32);
            write_tex_pair(tex_pa, t0_pa, t1_pa);
            ib.bind_fs_textures(tex_pa);

            let rw = l.rect_w as f32;
            let rh = l.rect_h as f32;
            let lr = l.corner.max(0);
            let r = lr as f32;
            let is_app_only = l.has_app != 0 && cover == 0 && plain == 0;

            let mut rect_list = [[0i32; 4]; 3];
            let mut n_rects = 0usize;
            let mut corn_list = [[0i32; 4]; 4];
            let mut n_corns = 0usize;

            if lr == 0 {
                rect_list[0] = l_clipped;
                n_rects = 1;
            } else if l.rect_w >= 2 * lr && l.rect_h >= 2 * lr {
                let raw_rects = [
                    [l.rect_x + lr, l.rect_y, l.rect_x + l.rect_w - lr, l.rect_y + lr],
                    [l.rect_x, l.rect_y + lr, l.rect_x + l.rect_w, l.rect_y + l.rect_h - lr],
                    [l.rect_x + lr, l.rect_y + l.rect_h - lr, l.rect_x + l.rect_w - lr, l.rect_y + l.rect_h],
                ];
                for &rc in &raw_rects {
                    if let Some(q) = rect_isect(clip, rc) {
                        rect_list[n_rects] = q;
                        n_rects += 1;
                    }
                }
                let raw_corns = [
                    [l.rect_x, l.rect_y, l.rect_x + lr, l.rect_y + lr],
                    [l.rect_x + l.rect_w - lr, l.rect_y, l.rect_x + l.rect_w, l.rect_y + lr],
                    [l.rect_x, l.rect_y + l.rect_h - lr, l.rect_x + lr, l.rect_y + l.rect_h],
                    [l.rect_x + l.rect_w - lr, l.rect_y + l.rect_h - lr, l.rect_x + l.rect_w, l.rect_y + l.rect_h],
                ];
                for &cc in &raw_corns {
                    if let Some(q) = rect_isect(clip, cc) {
                        corn_list[n_corns] = q;
                        n_corns += 1;
                    }
                }
            } else {
                corn_list[0] = l_clipped;
                n_corns = 1;
            }

            if is_app_only {
                let app_consts: [f32; 16] = [
                    1.0 / rw, (SCREEN_W as f32) / (rw * SCREEN_H as f32), rw - 1.0, rh - 1.0,
                    0.0, 0.0, 0.0, 0.0,
                    r, r * r, 0.0, 0.0,
                    0.0, 0.0, 0.0, 0.0,
                ];
                if n_rects > 0 {
                    ib.bind_fs_program(COMP_FS_APP_RECT_PA, 1, 2, 4);
                    ib.emit_fs_consts(4, &app_consts);
                    for &q in &rect_list[..n_rects] {
                        let vb_pa = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(
                            vb_pa, q[0], q[1], q[2], q[3],
                            (q[0] - l.rect_x) as f32, (q[1] - l.rect_y) as f32,
                            (q[2] - l.rect_x) as f32, (q[3] - l.rect_y) as f32,
                        );
                        ib.emit_draw_quad(vb_pa);
                        draws += 1;
                    }
                }
                if n_corns > 0 {
                    ib.bind_fs_program(COMP_FS_APP_CORNER_PA, 2, 6, 4);
                    ib.emit_fs_consts(4, &app_consts);
                    for &q in &corn_list[..n_corns] {
                        let vb_pa = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(
                            vb_pa, q[0], q[1], q[2], q[3],
                            (q[0] - l.rect_x) as f32, (q[1] - l.rect_y) as f32,
                            (q[2] - l.rect_x) as f32, (q[3] - l.rect_y) as f32,
                        );
                        ib.emit_draw_quad(vb_pa);
                        draws += 1;
                    }
                }
                continue;
            }

            let clean = l.clean_ground != 0 && l.tile_w > 0 && l.tile_h > 0 && cover > 0 && l.in_place == 0;
            let tile_v_lo = if clean { l.tile_y as f32 / SCREEN_H as f32 } else { -1e9f32 };
            let tile_v_hi = if clean { (l.tile_y + l.tile_h) as f32 / SCREEN_H as f32 } else { 1e9f32 };
            let tone = argb_to_rgba_f32(l.tone);
            let ground = argb_to_rgba_f32(l.ground);
            let app_w = if l.has_app != 0 { inv as f32 / 256.0 } else { 0.0 };
            let plain_k = plain as f32 / 256.0;
            let face_w = if use_rb_blend {
                0.0
            } else {
                (cover * l.face_keep.min(32)) as f32 / (256.0 * 32.0)
            };
            let out_alpha = if use_rb_blend { 1.0 - (cover as f32 / 256.0) } else { 1.0 };
            let (fx_step, fy_step, fx_off) = if l.in_place != 0 {
                (1.0f32, 1.0f32, l.rect_x as f32 + 1e-4)
            } else {
                let s = l.tile_w.max(0) as f32 / rw;
                (s, s, l.tile_x as f32 + 1e-4)
            };
            let height_i = (l.rect_h * l.tile_w.max(0) / l.rect_w.max(1)).max(1);
            let piece_split = l.in_place == 0 && cover > 0 && l.tile_w > 0 && (l.fy_end - l.fy0) != height_i;
            let split_dy = if piece_split {
                (((height_i / 2) * l.rect_w + l.tile_w - 1) / l.tile_w).clamp(0, l.rect_h)
            } else {
                l.rect_h
            };
            let split_y = l.rect_y + split_dy;
            let fy_off_top = if l.in_place != 0 { l.rect_y as f32 + 1e-4 } else { l.fy0 as f32 + 1e-4 };
            let fy_off_bot = l.fy_end as f32 - rh * fy_step + 1e-4;
            let make_win_consts = |fy_off: f32| -> [f32; 32] {
                [
                    1.0 / rw, (SCREEN_W as f32) / (rw * SCREEN_H as f32), rw - 1.0, rh - 1.0,
                    fx_step, fy_step, fx_off, fy_off,
                    r, r * r, tile_v_lo, tile_v_hi,
                    tone[0], tone[1], tone[2], if clean { 1.0 / 512.0 } else { -1.0 },
                    ground[0], ground[1], ground[2], app_w,
                    tone[0] * plain_k, tone[1] * plain_k, tone[2] * plain_k, face_w,
                    1.0 / SCREEN_W as f32, 1.0 / SCREEN_H as f32, 0.5, out_alpha,
                    0.0, 0.0, 0.0, 0.0,
                ]
            };

            let mut emit_win_group = |fs_pa: u32, instrlen: u32, footprint: u32, group: &[RectI]| -> Result<(), u32> {
                if group.is_empty() {
                    return Ok(());
                }
                ib.bind_fs_program(fs_pa, instrlen, footprint, 8);
                let mut sent_band = 0u8; // 1 = top, 2 = bot
                let top_c = make_win_consts(fy_off_top);
                let bot_c = if piece_split { make_win_consts(fy_off_bot) } else { top_c };
                for &q in group {
                    if !piece_split || q[3] <= split_y {
                        if sent_band != 1 {
                            ib.emit_fs_consts(8, &top_c);
                            sent_band = 1;
                        }
                        let vb_pa = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(
                            vb_pa, q[0], q[1], q[2], q[3],
                            (q[0] - l.rect_x) as f32, (q[1] - l.rect_y) as f32,
                            (q[2] - l.rect_x) as f32, (q[3] - l.rect_y) as f32,
                        );
                        ib.emit_draw_quad(vb_pa);
                        draws += 1;
                    } else if q[1] >= split_y {
                        if sent_band != 2 {
                            ib.emit_fs_consts(8, &bot_c);
                            sent_band = 2;
                        }
                        let vb_pa = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(
                            vb_pa, q[0], q[1], q[2], q[3],
                            (q[0] - l.rect_x) as f32, (q[1] - l.rect_y) as f32,
                            (q[2] - l.rect_x) as f32, (q[3] - l.rect_y) as f32,
                        );
                        ib.emit_draw_quad(vb_pa);
                        draws += 1;
                    } else {
                        if sent_band != 1 {
                            ib.emit_fs_consts(8, &top_c);
                        }
                        let vb_pa = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(
                            vb_pa, q[0], q[1], q[2], split_y,
                            (q[0] - l.rect_x) as f32, (q[1] - l.rect_y) as f32,
                            (q[2] - l.rect_x) as f32, (split_y - l.rect_y) as f32,
                        );
                        ib.emit_draw_quad(vb_pa);
                        draws += 1;

                        ib.emit_fs_consts(8, &bot_c);
                        sent_band = 2;
                        let vb_pa2 = next_vb_pa(&mut vb_idx)?;
                        emit_quad_vb(
                            vb_pa2, q[0], split_y, q[2], q[3],
                            (q[0] - l.rect_x) as f32, (split_y - l.rect_y) as f32,
                            (q[2] - l.rect_x) as f32, (q[3] - l.rect_y) as f32,
                        );
                        ib.emit_draw_quad(vb_pa2);
                        draws += 1;
                    }
                }
                Ok(())
            };

            emit_win_group(COMP_FS_WINDOW_RECT_PA, 3, 9, &rect_list[..n_rects])?;
            emit_win_group(COMP_FS_WINDOW_PA, 4, 9, &corn_list[..n_corns])?;
        }

        if draws == 0 && !can_a2d_app {
            return Ok(0);
        }

        dsb_sy();

        if !self.wait_ring_dwords(128) { return Err(BUSY); }

        self.comp_3d_static_ready = false;
        let seqno = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;

        if let Some(src_q8) = a2d_src_q8 {
            self.emit_a2d_scaled_clipped(
                stage_pa(l0.app_slot as u32),
                dst_pa,
                l0_clipped.unwrap(),
                src_q8,
            );
            if draws > 0 {
                self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 4));
                self.rb_emit(0x1d); // PC_CCU_FLUSH_COLOR_TS
                self.rb_emit(CCU_TS_PA);
                self.rb_emit(0);
                self.rb_emit(seqno);
                self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
            }
        }

        if draws > 0 {
            // Transition RB0 to direct-render 3D mode + single WFI after SP/CCU invalidates.
            self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
            self.rb_emit(0);
            self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
            self.rb_emit(1); // RM6_DIRECT_RENDER (USES_GMEM = 0)
            self.rb_emit(pm4_pkt4(0x0bb08, 1)); // SP_UPDATE_CNTL
            self.rb_emit(0x000f_ffff);
            self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
            self.rb_emit(0x0100_0001);
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x31); // CACHE_INVALIDATE
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x18); // PC_CCU_INVALIDATE_DEPTH
            self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
            self.rb_emit(pm4_pkt7(CP_INDIRECT_BUFFER, 3));
            self.rb_emit(COMP_IB1_PA);
            self.rb_emit(0);
            self.rb_emit(ib.len);
            self.comp_3d_static_ready = true;
        }

        self.emit_fence_and_kick(seqno);

        let (ok, ..) = self.wait_fence(seqno, 500);
        if ok {
            let dt_ticks = unsafe { ticks() }.wrapping_sub(t0) as u64;
            let tpm = unsafe { ticks_per_ms }.max(1) as u64;
            let dt_us = ((dt_ticks * 1000) / tpm) as u32;
            self.comp_count = self.comp_count.wrapping_add(1);
            self.comp_us_last = dt_us;
            if dt_us > self.comp_us_max {
                self.comp_us_max = dt_us;
            }
            Ok(seqno)
        } else {
            Err(BUSY)
        }
    }

    // =========================================================================
    // VioletOS 3D GPU ABI v1 (Structured, Hardened Direct-Render Engine)
    // =========================================================================

    #[inline(never)]
    fn ensure_3d_assets(&mut self) {
        if self.assets_3d.ready {
            return;
        }
        let scratch = unsafe { &mut *core::ptr::addr_of_mut!(SHADER_SCRATCH) };
        let mut upload_one = |pa: u32, bytes: u32, build_fn: fn(&mut ir3_enc::Ir3Builder)| -> u32 {
            build_fn(scratch);
            zero_device_words_raw(pa_to_va(pa), bytes);
            for (i, &w) in scratch.as_slice().iter().enumerate() {
                dram_w32_raw(pa + (i as u32) * 4, w);
            }
            scratch.instr_units()
        };

        let lit_vs_units = upload_one(SH3D_LIT_VS_PA, 512, ir3_enc::build_lit_mesh_vs_into);
        let lit_fs_units = upload_one(SH3D_LIT_FS_PA, 512, ir3_enc::build_lit_mesh_fs_into);
        let unlit_vs_units = upload_one(SH3D_UNLIT_VS_PA, 256, ir3_enc::build_unlit_color_vs_into);
        let unlit_fs_units = upload_one(SH3D_UNLIT_FS_PA, 256, ir3_enc::build_unlit_color_fs_into);
        let hud_vs_units = upload_one(SH3D_HUD_VS_PA, 256, ir3_enc::build_hud_2d_vs_into);
        let hud_fs_units = upload_one(SH3D_HUD_FS_PA, 256, ir3_enc::build_hud_2d_fs_into);

        // 1x1 RGBA8888 white fallback texture (64-byte row pitch).
        zero_device_words_raw(pa_to_va(SH3D_WHITE_TEX_PA), 64);
        dram_w32_raw(SH3D_WHITE_TEX_PA, 0xffff_ffff);

        // 4 x 64B-aligned TPL1 samplers:
        //   0: NEAREST + CLAMP  (0x920)
        //   1: LINEAR  + CLAMP  (0x92a)
        //   2: NEAREST + REPEAT (0x800)
        //   3: LINEAR  + REPEAT (0x80a)
        let samp_w0 = [0x0000_0920u32, 0x0000_092au32, 0x0000_0800u32, 0x0000_080au32];
        for (i, &w0) in samp_w0.iter().enumerate() {
            let base = SH3D_SAMPLERS_PA + (i as u32) * 64;
            zero_device_words_raw(pa_to_va(base), 64);
            dram_w32_raw(base, w0);
            dram_w32_raw(base + 4, 0x0000_0010);
        }

        zero_device_words_raw(pa_to_va(SH3D_BORDER_PA), 128);
        dsb_sy();

        self.assets_3d = Assets3d {
            ready: true,
            lit_vs_units,
            lit_fs_units,
            unlit_vs_units,
            unlit_fs_units,
            hud_vs_units,
            hud_fs_units,
        };
    }

    fn ensure_client(&mut self, client_id: u32) -> Result<(), u32> {
        if client_id == 0 {
            return Err(INVALID);
        }
        if self.clients.iter().any(|&c| c == client_id) {
            return Ok(());
        }
        for c in &mut self.clients {
            if *c == 0 {
                *c = client_id;
                return Ok(());
            }
        }
        Err(BUSY)
    }

    fn get_res(&self, client_id: u32, handle: u32) -> Result<ResSlot, u32> {
        if client_id == 0 || handle == 0 || (handle as usize) > proto::MAX_3D_HANDLES {
            return Err(INVALID);
        }
        let slot = self.res[(handle - 1) as usize];
        if !slot.in_use() {
            return Err(INVALID);
        }
        if slot.owner != client_id {
            return Err(DENIED);
        }
        Ok(slot)
    }

    fn alloc_res(&mut self, client_id: u32, size: u32, mut proto_slot: ResSlot) -> Result<(u32, u32), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        let Some(slot_idx) = self.res.iter().position(|r| !r.in_use()) else {
            return Err(BUSY);
        };
        #[cfg(fogona_vulkan)]
        let loan = if matches!(proto_slot.kind, RES_BUF | RES_TEX) {
            self.legacy_space(size)
        } else {
            None
        };
        #[cfg(not(fogona_vulkan))]
        let loan: Option<u32> = None;
        let Some(pa) = loan.or_else(|| self.alloc_pool_range(size, proto_slot.kind == RES_TARGET))
        else {
            return Err(BUSY);
        };
        // Last: a client that got nothing has no place here to give back, and
        // the runtime does not ask for it to be destroyed (ownership.rs `used`).
        self.ensure_client(client_id)?;
        zero_device_words(pa_to_va(pa), size);
        #[cfg(fogona_vulkan)]
        {
            self.legacy_map = 0;
        }
        proto_slot.owner = client_id;
        proto_slot.pa = pa;
        proto_slot.size = size;
        proto_slot.last_fence = 0;
        self.res[slot_idx] = proto_slot;
        // Compile this additional readback only into the private qualification image.
        if option_env!("VIOLET_GPU_CHECK_STAGING") == Some("1") {
            if let Err(e) = self.check_private_staging(client_id) {
                self.res[slot_idx] = ResSlot::EMPTY;
                return Err(e);
            }
        }
        self.pool_used = self.pool_used.saturating_add(size);
        Ok(((slot_idx as u32) + 1, pa))
    }

    fn retired_client_ledger(&mut self, client_id: u32)
        -> Result<gpu_address_space::Ledger<{proto::MAX_3D_HANDLES}>, u32>
    {
        if !self.ready { return Err(OFFLINE); }
        if client_id == 0 || !self.clients.contains(&client_id) { return Err(DENIED); }
        // The one hardware queue also carries compositor work; retire all of
        // it, not merely this client's last resource fence.
        let pending = self.next_seqno;
        if !gpu_address_space::retired(pending, dram_r32(FENCE_TS_PA), || {
            self.wait_fence(pending, 500).0
        }) { return Err(BUSY); }
        let mut ledger = gpu_address_space::Ledger::<{proto::MAX_3D_HANDLES}>::new();
        for r in &self.res {
            if r.in_use() {
                ledger.grant(r.owner, r.pa, r.size, gpu_address_space::Access::Write)
                    .map_err(|_| INVALID)?;
            }
        }
        Ok(ledger)
    }

    pub fn prepare_client_page_map(&mut self, client_id: u32, entries: &mut [u64]) -> Result<(), u32> {
        entries.fill(0);
        if entries.len() != gpu_address_space::POOL_PAGES { return Err(INVALID); }
        self.retired_client_ledger(client_id)?.describe(client_id, entries).map_err(|_| INVALID)
    }

    pub fn prepare_client_tables(&mut self, client_id: u32, words: &mut [u64]) -> Result<(), u32> {
        words.fill(0);
        if words.len() != gpu_address_space::PRIVATE_TABLE_WORDS { return Err(INVALID); }
        self.retired_client_ledger(client_id)?.tables(client_id, words).map_err(|_| INVALID)
    }

    /// Development-only allocator self-check. Never write MMIO here, never
    /// accept physical addresses from clients, never change the active root.
    #[inline(never)]
    fn check_private_staging(&mut self, client_id: u32) -> Result<(), u32> {
        let ledger = self.retired_client_ledger(client_id)?;
        if self.is_wedged() || !self.poll_rb_idle_ms(100) || self.smmu_fsr() != 0 {
            return Err(BUSY);
        }
        if !loader_root_verified() { return Err(OFFLINE); }
        if !gpu_address_space::check_staging(&mut Staging, &ledger, client_id)
            || !loader_root_verified() || self.smmu_fsr() != 0 {
            return Err(OFFLINE);
        }
        Ok(())
    }

    pub fn get_3d_caps(&self) -> Result<proto::Gpu3dCaps, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        Ok(proto::Gpu3dCaps {
            abi_ver: proto::GPU3D_ABI_VERSION,
            chip_id: A610_CHIP_ID as u32,
            max_tex_dim: proto::MAX_3D_TEX_DIM,
            max_buf_bytes: proto::MAX_3D_BUF_BYTES,
            pool_total_bytes: GEM_POOL_END - GEM_POOL_PA,
            max_draws_per_pass: proto::MAX_3D_DRAWS_PER_PASS,
            features: proto::GPU3D_FEAT_ALL | if cfg!(fogona_vulkan) { proto::GPU3D_FEAT_VK_FULL_DIRECT } else { 0 },
            _pad: 0,
        })
    }

    pub fn get_3d_stats(&self) -> Result<proto::Gpu3dStats, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        Ok(proto::Gpu3dStats {
            passes: self.passes_3d,
            draws: self.draws_3d,
            resets: self.resets,
            faults: self.faults.min(u32::MAX as u64) as u32,
            last_us: self.last_3d_us,
            max_us: self.max_3d_us,
            pool_used: self.pool_used,
            pool_total: GEM_POOL_END - GEM_POOL_PA,
            _pad: [0; 2],
        })
    }

    pub fn create_buf(&mut self, client_id: u32, size: u32, usage: u32) -> Result<(u32, u32), u32> {
        if client_id == 0 || size == 0 || size > proto::MAX_3D_BUF_BYTES {
            return Err(INVALID);
        }
        if usage == 0 || (usage & !proto::BUF_USAGE_VALID_MASK) != 0 {
            return Err(INVALID);
        }
        let Some(aligned) = align_up(size, PAGE_SIZE) else {
            return Err(INVALID);
        };
        if aligned == 0 || aligned > proto::MAX_3D_BUF_BYTES {
            return Err(INVALID);
        }
        let (handle, _pa) = self.alloc_res(
            client_id,
            aligned,
            ResSlot { w_or_usage: usage as u16, kind: RES_BUF, ..ResSlot::EMPTY },
        )?;
        Ok((handle, aligned))
    }

    pub fn upload_buf(&self, client_id: u32, handle: u32, dst_off: u32, data: &[u8]) -> Result<(), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        let slot = self.get_res(client_id, handle)?;
        if slot.kind != RES_BUF {
            return Err(INVALID);
        }
        let Some(end) = dst_off.checked_add(data.len() as u32) else {
            return Err(INVALID);
        };
        if end > slot.size {
            return Err(INVALID);
        }
        if !data.is_empty() {
            copy_to_device(pa_to_va(slot.pa + dst_off), data);
        }
        Ok(())
    }

    pub fn create_tex(&mut self, client_id: u32, w: u32, h: u32, flags: u32) -> Result<(u32, u32), u32> {
        if client_id == 0 || w == 0 || w > proto::MAX_3D_TEX_DIM || h == 0 || h > proto::MAX_3D_TEX_DIM {
            return Err(INVALID);
        }
        let fmt = flags & 0xff;
        let tex_flags = flags >> 8;
        if fmt != proto::TEX_FMT_RGBA8888 || tex_flags != 0 {
            return Err(INVALID);
        }
        let Some(pitch) = align_up(w * 4, 64) else {
            return Err(INVALID);
        };
        let Some(raw_bytes) = pitch.checked_mul(h) else {
            return Err(INVALID);
        };
        let Some(size) = align_up(raw_bytes, PAGE_SIZE) else {
            return Err(INVALID);
        };
        let (handle, _pa) = self.alloc_res(
            client_id,
            size,
            ResSlot {
                w_or_usage: w as u16,
                h: h as u16,
                pitch_u64: (pitch >> 6) as u16,
                kind: RES_TEX,
                ..ResSlot::EMPTY
            },
        )?;
        Ok((handle, pitch))
    }

    pub fn upload_tex(
        &self,
        client_id: u32,
        handle: u32,
        y0: u32,
        rows: u32,
        data: &[u8],
    ) -> Result<(), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        let slot = self.get_res(client_id, handle)?;
        if slot.kind != RES_TEX {
            return Err(INVALID);
        }
        let (w, h, pitch) = (slot.w_or_usage as u32, slot.h as u32, slot.pitch());
        if rows == 0 || y0 >= h || y0.checked_add(rows).map_or(true, |e| e > h) {
            return Err(INVALID);
        }
        let row_bytes = (w * 4) as usize;
        let Some(expected) = row_bytes.checked_mul(rows as usize) else {
            return Err(INVALID);
        };
        if data.len() != expected {
            return Err(INVALID);
        }
        if pitch as usize == row_bytes {
            copy_to_device(pa_to_va(slot.pa + y0 * pitch), data);
        } else {
            for r in 0..rows {
                let src_off = (r as usize) * row_bytes;
                let dst_pa = slot.pa + (y0 + r) * pitch;
                copy_to_device(pa_to_va(dst_pa), &data[src_off..src_off + row_bytes]);
            }
        }
        Ok(())
    }

    pub fn create_target(&mut self, client_id: u32, w: u32, h: u32, flags: u32) -> Result<u32, u32> {
        if client_id == 0
            || w < 16
            || w > proto::MAX_3D_TARGET_W
            || h < 16
            || h > proto::MAX_3D_TARGET_H
            || (flags & !proto::TARGET_FLAGS) != 0
        {
            return Err(INVALID);
        }
        let alignment = 64;
        #[cfg(fogona_vulkan)]
        let alignment = if flags & proto::TARGET_FLAG_LINEAR != 0 {
            256
        } else {
            alignment
        };
        let Some(pitch) = align_up(w * 4, alignment) else {
            return Err(INVALID);
        };
        let Some(color_raw) = pitch.checked_mul(h) else {
            return Err(INVALID);
        };
        let Some(color_bytes) = align_up(color_raw, PAGE_SIZE) else {
            return Err(INVALID);
        };
        let has_depth = (flags & proto::TARGET_FLAG_DEPTH) != 0;
        let total = if has_depth {
            let (_dw, dh, depth_pitch) = depth_tiled_dims(w, h);
            let Some(depth_raw) = depth_pitch.checked_mul(dh) else {
                return Err(INVALID);
            };
            let Some(depth_bytes) = align_up(depth_raw, PAGE_SIZE) else {
                return Err(INVALID);
            };
            let Some(t) = color_bytes.checked_add(depth_bytes) else {
                return Err(INVALID);
            };
            t
        } else {
            color_bytes
        };
        let (handle, _pa) = self.alloc_res(
            client_id,
            total,
            ResSlot {
                w_or_usage: w as u16,
                h: h as u16,
                pitch_u64: (pitch >> 6) as u16,
                kind: RES_TARGET,
                has_depth: u8::from(has_depth),
                ..ResSlot::EMPTY
            },
        )?;
        Ok(handle)
    }

    pub fn destroy_handle(&mut self, client_id: u32, handle: u32) -> Result<(), u32> {
        if !self.ready { return Err(OFFLINE); }
        let slot = self.get_res(client_id, handle)?;
        if !gpu_address_space::retired(slot.last_fence, dram_r32(FENCE_TS_PA), || {
            self.wait_fence(slot.last_fence, 500).0
        }) {
            return Err(BUSY);
        }
        #[cfg(fogona_vulkan)]
        if self.mesh.owner == client_id {
            if handle == self.mesh.hidden {
                return Err(DENIED);
            }
            if handle == self.mesh.handle {
                self.mesh_close()?;
            }
        }
        #[cfg(fogona_vulkan)]
        {
            self.legacy_map = 0;
        }
        self.pool_used = self.pool_used.saturating_sub(slot.size);
        self.res[(handle - 1) as usize] = ResSlot::EMPTY;
        Ok(())
    }

    pub fn destroy_client(&mut self, client_id: u32) -> Result<(), u32> {
        if !self.ready { return Err(OFFLINE); }
        if client_id == 0 {
            return Err(INVALID);
        }
        let mut max_fence = 0u32;
        for r in &self.res {
            if r.in_use() && r.owner == client_id && r.last_fence > max_fence {
                max_fence = r.last_fence;
            }
        }
        if !gpu_address_space::retired(max_fence, dram_r32(FENCE_TS_PA), || {
            self.wait_fence(max_fence, 500).0
        }) {
            return Err(BUSY);
        }
        #[cfg(fogona_vulkan)]
        if self.mesh.owner == client_id {
            self.mesh_close()?;
        }
        #[cfg(fogona_vulkan)]
        self.release_play(client_id)?;
        #[cfg(fogona_vulkan)]
        {
            self.legacy_map = 0;
        }
        for r in &mut self.res {
            if r.in_use() && r.owner == client_id {
                self.pool_used = self.pool_used.saturating_sub(r.size);
                *r = ResSlot::EMPTY;
            }
        }
        for c in &mut self.clients {
            if *c == client_id {
                *c = 0;
            }
        }
        Ok(())
    }

    /// Emit A2D solid fill writing exact 32-bit pattern `bits` (`0xAARRGGBB` / IEEE-754 f32)
    /// into linear surface `(dst_pa, w, h, pitch)`. Caller must already be in `RM6_BLIT2DSCALE`.
    fn rb_emit_a2d_solid_fill(&mut self, dst_pa: u32, w: u32, h: u32, pitch: u32, bits: u32) {
        self.rb_emit(pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7));
        self.rb_emit(0x00f0_3080); // solid_color=1, fmt=0x30, mask=0xf
        self.rb_emit(0);
        self.rb_emit(w - 1);
        self.rb_emit(0);
        self.rb_emit(h - 1);
        self.rb_emit(0);
        self.rb_emit(((h - 1) << 16) | (w - 1));

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2));
        self.rb_emit(0x00f0_3080);
        self.rb_emit(0);

        self.rb_emit(pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1));
        self.rb_emit(0x0000_f180);

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_CLEAR_COLOR_DW0, 4));
        self.rb_emit((bits >> 16) & 0xff); // R (byte 2 under WXYZ)
        self.rb_emit((bits >> 8) & 0xff);  // G (byte 1 under WXYZ)
        self.rb_emit(bits & 0xff);         // B (byte 0 under WXYZ)
        self.rb_emit((bits >> 24) & 0xff); // A (byte 3 under WXYZ)

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4));
        self.rb_emit(0x0000_0430); // WXYZ | FMT6_8_8_8_8_UNORM | LINEAR
        self.rb_emit(dst_pa);
        self.rb_emit(0);
        self.rb_emit(pitch >> 6);

        self.rb_emit(pm4_pkt7(CP_BLIT, 1));
        self.rb_emit(3); // BLIT_OP_SCALE
    }

    /// Execute one validated structured 3D render pass into `target_handle` and wait for completion.
    #[inline(never)]
    pub fn submit_pass(
        &mut self,
        client_id: u32,
        target_handle: u32,
        stream: &[u8],
    ) -> Result<(u32, u32), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        #[cfg(fogona_vulkan)]
        if self.is_wedged() {
            return Err(BUSY);
        }
        #[cfg(not(fogona_vulkan))]
        if self.is_wedged() && !self.soft_reset() {
            return Err(BUSY);
        }
        let target = self.get_res(client_id, target_handle)?;
        if target.kind != RES_TARGET {
            return Err(INVALID);
        }
        let (tw, th, pitch, depth_pa) =
            (target.w_or_usage as u32, target.h as u32, target.pitch(), target.depth_pa());
        let has_depth = depth_pa != 0;

        let hdr_size = core::mem::size_of::<proto::PassHeader>();
        if stream.len() < hdr_size || stream.len() > proto::MAX_3D_PASS_STREAM {
            return Err(INVALID);
        }
        let hdr = unsafe { core::ptr::read_unaligned(stream.as_ptr() as *const proto::PassHeader) };
        if hdr.magic != proto::PASS_MAGIC
            || (hdr.clear_flags & !(proto::CLEAR_COLOR | proto::CLEAR_DEPTH)) != 0
        {
            return Err(INVALID);
        }
        let do_clear_color = (hdr.clear_flags & proto::CLEAR_COLOR) != 0;
        let do_clear_depth = has_depth && (hdr.clear_flags & proto::CLEAR_DEPTH) != 0;
        if do_clear_depth && !hdr.clear_depth.is_finite() {
            return Err(INVALID);
        }

        self.ensure_3d_assets();
        let assets = self.assets_3d;

        // Parse & validate entire TLV stream into private PASS3D_IB1_PA BEFORE touching RB0.
        let mut ib = Pass3dIb::new(PASS3D_IB1_PA);
        let mut static_emitted = false;

        let mut vp = [0u32, 0, tw, th];
        let mut sc = [0u32, 0, tw, th];
        let mut dirty_vp = true;
        let mut dirty_sc = true;

        let mut cur_pipe: Option<u32> = None;
        let mut cur_state: u32 = 0;
        let mut dirty_pipe = false;
        let mut dirty_state = true;

        // Default uniforms in .bss (zero stack footprint): identity MVP/model, white light/ambient, alpha_mul=1, fog off, c13 helper.
        let uniforms = unsafe { &mut *core::ptr::addr_of_mut!(UNIFORMS_3D) };
        uniforms.fill(0.0);
        uniforms[0] = 1.0; uniforms[5] = 1.0; uniforms[10] = 1.0; uniforms[15] = 1.0; // mvp = I
        uniforms[16] = 1.0; uniforms[21] = 1.0; uniforms[26] = 1.0; uniforms[31] = 1.0; // model = I
        uniforms[33] = 1.0; // light_dir = (0, 1, 0, 0)
        uniforms[36] = 1.0; uniforms[37] = 1.0; uniforms[38] = 1.0; // light_color = white
        uniforms[40] = 0.25; uniforms[41] = 0.25; uniforms[42] = 0.25; uniforms[43] = 1.0; // ambient + alpha_mul=1
        uniforms[52] = 1.0; uniforms[53] = 0.0; uniforms[54] = 1e-6; uniforms[55] = 0.0; // c13 helper
        let mut dirty_uniforms = true;

        let mut cur_tex = (SH3D_WHITE_TEX_PA, 1u32, 1u32, 64u32);
        let mut cur_sampler: u32 = 0;
        let mut dirty_tex = true;
        let mut dirty_sampler = true;

        let mut bound_vb: Option<(u32, u32, u32, u32)> = None; // (pa, buf_size, offset, stride)
        let mut dirty_vb = false;
        let mut bound_ib: Option<(u32, u32, u32, u32)> = None; // (pa, buf_size, offset, index_type)

        let mut draws: u32 = 0;
        let mut off = hdr_size;

        for _ in 0..hdr.cmd_count {
            if off + 4 > stream.len() {
                return Err(INVALID);
            }
            let ch = unsafe {
                core::ptr::read_unaligned(stream.as_ptr().add(off) as *const proto::CmdHeader)
            };
            let sz = ch.size_bytes as usize;
            if sz < 4 || (sz & 3) != 0 || off + sz > stream.len() {
                return Err(INVALID);
            }
            let ptr = unsafe { stream.as_ptr().add(off) };
            match ch.tag {
                proto::CMD_VIEWPORT => {
                    if sz != core::mem::size_of::<proto::CmdViewport>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdViewport) };
                    if c.w == 0
                        || c.h == 0
                        || c.x.checked_add(c.w).map_or(true, |e| e > tw)
                        || c.y.checked_add(c.h).map_or(true, |e| e > th)
                    {
                        return Err(INVALID);
                    }
                    let next = [c.x, c.y, c.w, c.h];
                    if next != vp {
                        vp = next;
                        dirty_vp = true;
                    }
                }
                proto::CMD_SCISSOR => {
                    if sz != core::mem::size_of::<proto::CmdScissor>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdScissor) };
                    if c.w == 0
                        || c.h == 0
                        || c.x.checked_add(c.w).map_or(true, |e| e > tw)
                        || c.y.checked_add(c.h).map_or(true, |e| e > th)
                    {
                        return Err(INVALID);
                    }
                    let next = [c.x, c.y, c.w, c.h];
                    if next != sc {
                        sc = next;
                        dirty_sc = true;
                    }
                }
                proto::CMD_PIPELINE => {
                    if sz != core::mem::size_of::<proto::CmdPipeline>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdPipeline) };
                    if c.pipeline_id > proto::PIPE_HUD_2D || (c.state_flags & !0x7f) != 0 {
                        return Err(INVALID);
                    }
                    if (c.state_flags & proto::STATE_BLEND_ALPHA) != 0
                        && (c.state_flags & proto::STATE_BLEND_ADD) != 0
                    {
                        return Err(INVALID);
                    }
                    if cur_pipe != Some(c.pipeline_id) {
                        cur_pipe = Some(c.pipeline_id);
                        dirty_pipe = true;
                        dirty_uniforms = true;
                    }
                    if cur_state != c.state_flags || !static_emitted {
                        cur_state = c.state_flags;
                        dirty_state = true;
                    }
                }
                proto::CMD_UNIFORMS => {
                    if sz != core::mem::size_of::<proto::CmdUniforms>() {
                        return Err(INVALID);
                    }
                    // Copy 52 floats straight from stream into .bss `uniforms` (no 212 B stack copy).
                    let fptr = unsafe { ptr.add(4) };
                    for k in 0..52 {
                        let bits = unsafe {
                            core::ptr::read_unaligned(fptr.add(k * 4) as *const u32)
                        };
                        uniforms[k] = f32::from_bits(bits);
                    }
                    // c13 helper stays pinned to [1.0, 0.0, 1e-6, 0.0].
                    uniforms[52] = 1.0;
                    uniforms[53] = 0.0;
                    uniforms[54] = 1e-6;
                    uniforms[55] = 0.0;
                    dirty_uniforms = true;
                }
                proto::CMD_BIND_TEX => {
                    if sz != core::mem::size_of::<proto::CmdBindTex>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdBindTex) };
                    if (c.sampler_flags & !(proto::SAMPLER_LINEAR | proto::SAMPLER_REPEAT)) != 0 {
                        return Err(INVALID);
                    }
                    let next_tex = if c.tex_handle == 0 {
                        (SH3D_WHITE_TEX_PA, 1u32, 1u32, 64u32)
                    } else {
                        let ts = self.get_res(client_id, c.tex_handle)?;
                        if ts.kind != RES_TEX {
                            return Err(INVALID);
                        }
                        (ts.pa, ts.w_or_usage as u32, ts.h as u32, ts.pitch())
                    };
                    if next_tex != cur_tex {
                        cur_tex = next_tex;
                        dirty_tex = true;
                    }
                    let samp_idx = (c.sampler_flags & 1) | ((c.sampler_flags & 2));
                    if samp_idx != cur_sampler {
                        cur_sampler = samp_idx;
                        dirty_sampler = true;
                    }
                }
                proto::CMD_BIND_VB => {
                    if sz != core::mem::size_of::<proto::CmdBindVb>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdBindVb) };
                    let bs = self.get_res(client_id, c.buf_handle)?;
                    if bs.kind != RES_BUF {
                        return Err(INVALID);
                    }
                    let usage = bs.w_or_usage as u32;
                    if (usage & proto::BUF_USAGE_VERTEX) == 0
                        || (c.offset_bytes & 3) != 0
                        || c.offset_bytes >= bs.size
                        || c.stride_bytes < 16
                        || c.stride_bytes > 256
                        || (c.stride_bytes & 3) != 0
                    {
                        return Err(INVALID);
                    }
                    let next_vb = Some((bs.pa, bs.size, c.offset_bytes, c.stride_bytes));
                    if next_vb != bound_vb {
                        bound_vb = next_vb;
                        dirty_vb = true;
                    }
                }
                proto::CMD_BIND_IB => {
                    if sz != core::mem::size_of::<proto::CmdBindIb>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdBindIb) };
                    let bs = self.get_res(client_id, c.buf_handle)?;
                    if bs.kind != RES_BUF {
                        return Err(INVALID);
                    }
                    let usage = bs.w_or_usage as u32;
                    if (usage & proto::BUF_USAGE_INDEX) == 0
                        || c.index_type > proto::INDEX_U32
                        || (c.offset_bytes & 3) != 0
                        || c.offset_bytes >= bs.size
                    {
                        return Err(INVALID);
                    }
                    bound_ib = Some((bs.pa, bs.size, c.offset_bytes, c.index_type));
                }
                proto::CMD_DRAW => {
                    if sz != core::mem::size_of::<proto::CmdDraw>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdDraw) };
                    if draws >= proto::MAX_3D_DRAWS_PER_PASS
                        || c.vertex_count == 0
                        || c.vertex_count > proto::MAX_3D_VERTS_PER_DRAW
                        || (c.vertex_count % 3) != 0
                    {
                        return Err(INVALID);
                    }
                    let Some(pid) = cur_pipe else {
                        return Err(INVALID);
                    };
                    let Some((vb_pa, vb_size, vb_off, vb_stride)) = bound_vb else {
                        return Err(INVALID);
                    };
                    if proto::pipeline_stride(pid) != Some(vb_stride) {
                        return Err(INVALID);
                    }
                    let end_v = (c.first_vertex as u64) + (c.vertex_count as u64);
                    let needed = end_v.saturating_mul(vb_stride as u64);
                    if needed > (vb_size - vb_off) as u64 {
                        return Err(INVALID);
                    }

                    if !static_emitted {
                        ib.emit_static_init(tw, th, target.pa, pitch, depth_pa);
                        static_emitted = true;
                    }
                    if dirty_vp {
                        ib.emit_viewport(vp[0], vp[1], vp[2], vp[3]);
                        dirty_vp = false;
                    }
                    if dirty_sc {
                        ib.emit_scissor(sc[0], sc[1], sc[2], sc[3]);
                        dirty_sc = false;
                    }
                    if dirty_pipe {
                        ib.emit_pipeline(pid, &assets);
                        dirty_pipe = false;
                    }
                    if dirty_state {
                        ib.emit_state(cur_state, has_depth);
                        dirty_state = false;
                    }
                    if dirty_sampler {
                        ib.emit_sampler(cur_sampler);
                        dirty_sampler = false;
                    }
                    if dirty_tex {
                        ib.emit_texture(cur_tex.0, cur_tex.1, cur_tex.2, cur_tex.3)?;
                        dirty_tex = false;
                    }
                    if dirty_uniforms {
                        ib.emit_uniforms(&uniforms);
                        dirty_uniforms = false;
                    }
                    if dirty_vb {
                        ib.emit_vb(vb_pa + vb_off, vb_size - vb_off, vb_stride);
                        dirty_vb = false;
                    }
                    ib.emit_draw(c.first_vertex, c.vertex_count);
                    draws += 1;
                }
                proto::CMD_DRAW_INDEXED => {
                    if sz != core::mem::size_of::<proto::CmdDrawIndexed>() {
                        return Err(INVALID);
                    }
                    let c = unsafe { core::ptr::read_unaligned(ptr as *const proto::CmdDrawIndexed) };
                    if draws >= proto::MAX_3D_DRAWS_PER_PASS
                        || c.index_count == 0
                        || c.index_count > proto::MAX_3D_VERTS_PER_DRAW
                        || (c.index_count % 3) != 0
                    {
                        return Err(INVALID);
                    }
                    let Some(pid) = cur_pipe else {
                        return Err(INVALID);
                    };
                    let Some((vb_pa, vb_size, vb_off, vb_stride)) = bound_vb else {
                        return Err(INVALID);
                    };
                    if proto::pipeline_stride(pid) != Some(vb_stride) {
                        return Err(INVALID);
                    }
                    let Some((ib_pa, ib_size, ib_off, ib_type)) = bound_ib else {
                        return Err(INVALID);
                    };
                    let elem_bytes = if ib_type == proto::INDEX_U16 { 2u64 } else { 4u64 };
                    let avail_ib = (ib_size - ib_off) as u64;
                    let end_i = (c.first_index as u64) + (c.index_count as u64);
                    if end_i.saturating_mul(elem_bytes) > avail_ib {
                        return Err(INVALID);
                    }
                    let max_indices = (avail_ib / elem_bytes) as u32;

                    if !static_emitted {
                        ib.emit_static_init(tw, th, target.pa, pitch, depth_pa);
                        static_emitted = true;
                    }
                    if dirty_vp {
                        ib.emit_viewport(vp[0], vp[1], vp[2], vp[3]);
                        dirty_vp = false;
                    }
                    if dirty_sc {
                        ib.emit_scissor(sc[0], sc[1], sc[2], sc[3]);
                        dirty_sc = false;
                    }
                    if dirty_pipe {
                        ib.emit_pipeline(pid, &assets);
                        dirty_pipe = false;
                    }
                    if dirty_state {
                        ib.emit_state(cur_state, has_depth);
                        dirty_state = false;
                    }
                    if dirty_sampler {
                        ib.emit_sampler(cur_sampler);
                        dirty_sampler = false;
                    }
                    if dirty_tex {
                        ib.emit_texture(cur_tex.0, cur_tex.1, cur_tex.2, cur_tex.3)?;
                        dirty_tex = false;
                    }
                    if dirty_uniforms {
                        ib.emit_uniforms(&uniforms);
                        dirty_uniforms = false;
                    }
                    if dirty_vb {
                        ib.emit_vb(vb_pa + vb_off, vb_size - vb_off, vb_stride);
                        dirty_vb = false;
                    }
                    ib.emit_draw_indexed(
                        ib_pa + ib_off,
                        ib_type,
                        c.index_count,
                        c.first_index,
                        c.base_vertex,
                        max_indices,
                    );
                    draws += 1;
                }
                _ => return Err(INVALID),
            }
            off += sz;
        }
        if off != stream.len() || ib.overflowed {
            return Err(INVALID);
        }

        if !do_clear_color && !do_clear_depth && draws == 0 {
            return Ok((0, 0));
        }

        dsb_sy();
        let t0 = unsafe { ticks() };

        if !self.wait_ring_dwords(192) { return Err(BUSY); }

        self.comp_3d_static_ready = false;
        #[cfg(fogona_vulkan)]
        let private = self.enter_legacy(client_id)?;
        let seqno = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;

        // 1. Hardware A2D clears (color and/or D32F depth) before 3D draws.
        if do_clear_color || do_clear_depth {
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x31); // CACHE_INVALIDATE
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
            self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
            self.rb_emit(0);
            self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
            self.rb_emit(12); // RM6_BLIT2DSCALE
            self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
            self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
            self.rb_emit(0x0100_0001);

            if do_clear_color {
                self.rb_emit_a2d_solid_fill(target.pa, tw, th, pitch, hdr.clear_color);
            }
            if do_clear_depth {
                let (dw, dh, depth_pitch) = depth_tiled_dims(tw, th);
                let z_bits = hdr.clear_depth.clamp(0.0, 1.0).to_bits();
                self.rb_emit_a2d_solid_fill(depth_pa, dw, dh, depth_pitch, z_bits);
            }
            if draws > 0 {
                // Flush A2D color-path clear writes to DRAM before 3D reads color/depth.
                self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 4));
                self.rb_emit(0x1d); // PC_CCU_FLUSH_COLOR_TS
                self.rb_emit(CCU_TS_PA);
                self.rb_emit(0);
                self.rb_emit(seqno);
                self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
            }
        }

        // 2. Direct-render 3D IB1 execution.
        if draws > 0 {
            self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
            self.rb_emit(0);
            self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
            self.rb_emit(1); // RM6_DIRECT_RENDER (USES_GMEM = 0)
            self.rb_emit(pm4_pkt4(0x0bb08, 1)); // SP_UPDATE_CNTL
            self.rb_emit(0x000f_ffff);
            self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
            self.rb_emit(0x0100_0001);
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x31); // CACHE_INVALIDATE
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
            self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
            self.rb_emit(0x18); // PC_CCU_INVALIDATE_DEPTH
            self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
            self.rb_emit(pm4_pkt7(CP_INDIRECT_BUFFER, 3));
            self.rb_emit(PASS3D_IB1_PA);
            self.rb_emit(0);
            self.rb_emit(ib.len);

            if has_depth {
                self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 4));
                self.rb_emit(0x1c); // PC_CCU_FLUSH_DEPTH_TS
                self.rb_emit(CCU_DEPTH_TS_PA);
                self.rb_emit(0);
                self.rb_emit(seqno);
            }
        }

        self.emit_fence_and_kick(seqno);
        self.res[(target_handle - 1) as usize].last_fence = seqno;

        let (ok, ..) = self.wait_fence(seqno, 1000);
        #[cfg(fogona_vulkan)]
        if private && ok && !self.leave_legacy() {
            return self.stop_play();
        }
        if !ok {
            return Err(BUSY);
        }

        let dt_ticks = unsafe { ticks() }.wrapping_sub(t0) as u64;
        let tpm = unsafe { ticks_per_ms }.max(1) as u64;
        let gpu_us = ((dt_ticks * 1000) / tpm) as u32;
        self.passes_3d = self.passes_3d.wrapping_add(1);
        self.draws_3d = self.draws_3d.wrapping_add(draws as u64);
        self.last_3d_us = gpu_us;
        if gpu_us > self.max_3d_us {
            self.max_3d_us = gpu_us;
        }
        Ok((seqno, gpu_us))
    }

    /// Hardware A2D copy or bilinear upscale from `target_handle` -> `OPEN_SURF_PA[surf_idx]`
    /// rows `[y0, y0 + h)` (Display overlays the trusted top band in hardware over `OPEN_SURF_PA`).
    #[inline(never)]
    pub fn present_target(
        &mut self,
        client_id: u32,
        target_handle: u32,
        surf_idx: u32,
        y0: u32,
        h: u32,
    ) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        #[cfg(fogona_vulkan)]
        if self.is_wedged() {
            return Err(BUSY);
        }
        #[cfg(not(fogona_vulkan))]
        if self.is_wedged() && !self.soft_reset() {
            return Err(BUSY);
        }
        if surf_idx as usize >= OPEN_SURF_PA.len() || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
            return Err(INVALID);
        }
        let target = self.get_res(client_id, target_handle)?;
        if target.kind != RES_TARGET {
            return Err(INVALID);
        }
        let (tw, th) = (target.w_or_usage as u32, target.h as u32);
        let seq = self.copy_a2d(
            Plane { pa: target.pa, pitch: target.pitch(), w: tw, h: th },
            Plane { pa: OPEN_SURF_PA[surf_idx as usize] + y0 * SCREEN_STRIDE, pitch: SCREEN_STRIDE, w: SCREEN_W, h },
        )?;
        self.res[(target_handle - 1) as usize].last_fence = seq;
        if self.wait_fence(seq, 500).0 { Ok(seq) } else { Err(BUSY) }
    }

    /// A picture that a mesh draw put straight into `surf_idx` (gpu_direct.rs), back to its target.
    #[cfg(fogona_vulkan)]
    #[inline(never)]
    pub fn recall_target(&mut self, client_id: u32, target_handle: u32, surf_idx: u32) -> Result<u32, u32> {
        use gpu_mesh::direct;
        if !self.ready || self.is_wedged() {
            return Err(OFFLINE);
        }
        let target = self.get_res(client_id, target_handle)?;
        if surf_idx as usize >= OPEN_SURF_PA.len()
            || target.kind != RES_TARGET
            || (target.w_or_usage as u32, target.pitch()) != (direct::WIDTH, direct::PITCH)
        {
            return Err(INVALID);
        }
        let h = target.h as u32;
        let top = direct::top(h).ok_or(INVALID)?;
        let seq = self.copy_a2d(
            Plane { pa: OPEN_SURF_PA[surf_idx as usize] + top * SCREEN_STRIDE, pitch: SCREEN_STRIDE, w: SCREEN_W, h },
            Plane { pa: target.pa, pitch: target.pitch(), w: SCREEN_W, h },
        )?;
        self.res[(target_handle - 1) as usize].last_fence = seq;
        if self.wait_fence(seq, 500).0 { Ok(seq) } else { Err(BUSY) }
    }

    /// Start a copy between two linear BGRA8888 planes, scaled if their sizes differ.
    fn copy_a2d(&mut self, src: Plane, dst: Plane) -> Result<u32, u32> {
        if !self.wait_ring_dwords(64) { return Err(BUSY); }

        self.comp_3d_static_ready = false;
        let seqno = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;

        let scaled = src.w != dst.w || src.h != dst.h;
        let src_info0 = if scaled { 0x0051_0430u32 } else { 0x0050_0430u32 };

        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31); // CACHE_INVALIDATE
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
        self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
        self.rb_emit(0);
        self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
        self.rb_emit(12); // RM6_BLIT2DSCALE
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
        self.rb_emit(0x0100_0001);

        self.rb_emit(pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7));
        self.rb_emit(0x00f0_3000);
        self.rb_emit(0);
        self.rb_emit((src.w - 1) << 8);
        self.rb_emit(0);
        self.rb_emit((src.h - 1) << 8);
        self.rb_emit(0);
        self.rb_emit(((dst.h - 1) << 16) | (dst.w - 1));

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2));
        self.rb_emit(0x00f0_3000);
        self.rb_emit(0);
        self.rb_emit(pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1));
        self.rb_emit(0x0000_f180);

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4));
        self.rb_emit(0x0000_0430); // WXYZ | FMT6_8_8_8_8_UNORM | LINEAR
        self.rb_emit(dst.pa);
        self.rb_emit(0);
        self.rb_emit(dst.pitch >> 6);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_TEXTURE_INFO, 5));
        self.rb_emit(src_info0);
        self.rb_emit((src.h << 15) | src.w);
        self.rb_emit(src.pa);
        self.rb_emit(0);
        self.rb_emit((src.pitch >> 6) << 9);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_FLAG_BASE, 3));
        self.rb_emit(0);
        self.rb_emit(0);
        self.rb_emit(0);

        self.rb_emit(pm4_pkt7(CP_BLIT, 1));
        self.rb_emit(3); // BLIT_OP_SCALE

        self.emit_fence_and_kick(seqno);
        Ok(seqno)
    }
}

/// One side of `copy_a2d`.
#[derive(Clone, Copy)]
struct Plane {
    pa: u32,
    pitch: u32,
    w: u32,
    h: u32,
}

struct Pass3dIb {
    base_pa: u32,
    len: u32,
    tex_desc_idx: u32,
    overflowed: bool,
}

impl Pass3dIb {
    fn new(base_pa: u32) -> Self {
        Self { base_pa, len: 0, tex_desc_idx: 0, overflowed: false }
    }

    #[inline(never)]
    fn emit(&mut self, w: u32) {
        if self.len < PASS3D_IB1_MAX_DWORDS {
            dram_w32_raw(self.base_pa + self.len * 4, w);
            self.len += 1;
        } else {
            self.overflowed = true;
        }
    }

    #[inline(never)]
    fn zeros(&mut self, reg: u32, cnt: u32) {
        self.emit(pm4_pkt4(reg, cnt));
        for _ in 0..cnt {
            self.emit(0);
        }
    }

    fn emit_static_init(&mut self, tw: u32, th: u32, color_pa: u32, pitch: u32, depth_pa: u32) {
        self.emit(pm4_pkt7(CP_SET_DRAW_STATE, 3));
        self.emit(0x0004_0000); // DISABLE_ALL_GROUPS
        self.emit(0);
        self.emit(0);
        for amble_type in 0..3u32 {
            self.emit(pm4_pkt7(CP_SET_AMBLE, 3));
            self.emit(0);
            self.emit(0);
            self.emit(amble_type << 20);
        }
        self.emit(pm4_pkt7(CP_SKIP_IB2_ENABLE_GLOBAL, 1));
        self.emit(0);
        self.emit(pm4_pkt7(CP_SKIP_IB2_ENABLE_LOCAL, 1));
        self.emit(1);
        self.emit(pm4_pkt7(CP_SET_VISIBILITY_OVERRIDE, 1));
        self.emit(1);

        // Static non-context regs + WFI (matches silicon-verified A610 init).
        self.zeros(0x08600, 1);
        self.zeros(0x09600, 1);
        self.zeros(0x09602, 1);
        self.zeros(0x09e72, 1);
        self.zeros(0x0ae00, 1);
        self.zeros(0x0ae03, 2);
        self.emit(pm4_pkt4(0x0ae0f, 1));
        self.emit(0x0000_003f);
        self.zeros(0x0b600, 1);
        self.emit(pm4_pkt4(0x0b605, 1));
        self.emit(0x0000_0044);
        self.emit(pm4_pkt4(0x0be00, 2));
        self.emit(0x0000_0080);
        self.emit(0);
        self.zeros(0x0be04, 1);
        self.emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));

        // Depth/Stencil/LRZ/Flag setup (`DEPTH6_32 = 4`, always TILE6_3 64x16 aligned per Mesa fd6_layout.c).
        self.zeros(0x08094, 1); // GRAS_SU_DEPTH_PLANE_CNTL = EARLY_Z
        self.emit(pm4_pkt4(0x08098, 1)); // GRAS_SU_DEPTH_BUFFER_INFO
        self.emit(if depth_pa != 0 { 4 } else { 0 });
        self.emit(pm4_pkt4(0x08872, 6)); // RB_DEPTH_BUFFER_INFO..GMEM
        if depth_pa != 0 {
            let (_dw, dh, depth_pitch) = depth_tiled_dims(tw, th);
            self.emit(4); // DEPTH6_32 (TILE6_3)
            self.emit(depth_pitch >> 6);
            self.emit((depth_pitch * dh) >> 6);
            self.emit(depth_pa);
            self.emit(0);
            self.emit(0);
        } else {
            for _ in 0..6 {
                self.emit(0);
            }
        }
        self.zeros(0x08880, 7); // Stencil off
        self.zeros(0x088d5, 1);
        self.zeros(0x08900, 6); // Flag buffers off
        self.zeros(0x08100, 2); // LRZ off
        self.zeros(0x08103, 5);
        self.zeros(0x08109, 2);

        // Unused shader stages & TPL1 border color.
        self.zeros(0x0a83b, 1);
        self.zeros(0x0a863, 1);
        self.zeros(0x0a894, 1);
        self.zeros(0x0a9bb, 1);
        self.zeros(0x0b801, 3);
        self.zeros(0x0a801, 1);
        self.zeros(0x0a81e, 4);
        self.zeros(0x0a825, 1);
        self.zeros(0x0a981, 1);
        self.zeros(0x0a985, 4);
        self.zeros(0x0a9a8, 2);
        self.emit(pm4_pkt4(0x0ab00, 1));
        self.emit(0x0000_0005); // SP_MODE_CNTL
        self.zeros(0x0ab20, 1);
        self.zeros(0x0b982, 1);
        self.zeros(0x0bb11, 1);
        self.zeros(0x0b180, 4);
        self.emit(pm4_pkt4(0x0b300, 4));
        self.emit(0);
        self.emit(0x0000_0004);
        self.emit(SH3D_BORDER_PA);
        self.emit(0);
        self.emit(pm4_pkt4(0x0b309, 1));
        self.emit(0x0000_00a2);

        // Constant buffer size = 16 vec4s (`0x0104`) for both VS and FS.
        self.emit(pm4_pkt4(0x0b800, 1)); // SP_VS_CONST_CONFIG
        self.emit(0x0000_0104);
        self.emit(pm4_pkt4(0x0bb10, 1)); // SP_PS_CONST_CONFIG
        self.emit(0x0000_0104);

        // Fixed PS output state (`r1.xyzw` -> MRT0 BGRA8888).
        self.emit(pm4_pkt4(0x0a989, 6));
        self.emit(0);           // SP_BLEND_CNTL
        self.emit(0);           // SP_SRGB_CNTL
        self.emit(0x0000_000f); // SP_PS_OUTPUT_MASK
        self.emit(0xfcfc_fc00); // SP_PS_OUTPUT_CNTL
        self.emit(0x0000_0001); // SP_PS_MRT_CNTL
        self.emit(0x0000_0004); // SP_PS_OUTPUT[0] = r1.x full
        self.emit(pm4_pkt4(0x0a996, 1));
        self.emit(0x0000_0030); // SP_PS_MRT[0]
        self.emit(pm4_pkt4(0x0a99e, 1));
        self.emit(0);
        self.emit(pm4_pkt4(0x0b980, 1));
        self.emit(0x0000_0003); // SP_PS_WAVE_CNTL: THREAD128 | VARYINGS
        self.emit(pm4_pkt4(0x0b983, 4));
        self.emit(0xfcfc_fcfc);
        self.emit(0xfcfc_fc00);
        self.emit(0xfcfc_fcfc);
        self.emit(0xfcfc_fcfc);

        // VFD static setup (all 3 vec4 attributes pre-programmed; pipeline switches VFD_CNTL_0).
        self.emit(pm4_pkt4(0x0a001, 9));
        self.emit(0xfcfc_fcfc);
        self.emit(0xfcfc_fcfc);
        self.emit(0xfcfc_fcfc);
        self.emit(0xfcfc_fcfc);
        self.emit(0xfcfc_fcfc);
        self.emit(0);
        self.emit(0);
        self.emit(0);
        self.emit(0x0000_0003); // VFD_MODE_CNTL: VERTEX | INSTANCE
        self.emit(pm4_pkt4(0x0a00e, 2)); // INDEX_OFFSET, INSTANCE_START
        self.emit(0);
        self.emit(0);
        for vb in 1..32u32 {
            self.zeros(0x0a010 + vb * 4, 4);
        }
        self.emit(pm4_pkt4(0x0a090, 6)); // VFD_DECODE_INSTR[0..2]: 3x FMT6_32_32_32_32_FLOAT
        self.emit(0x8820_0000); // attr 0 @ +0
        self.emit(0);
        self.emit(0x8820_0200); // attr 1 @ +16
        self.emit(0);
        self.emit(0x8820_0400); // attr 2 @ +32
        self.emit(0);
        self.emit(pm4_pkt4(0x0a0d0, 3)); // VFD_DEST_CNTL[0..2]: r0, r1, r2
        self.emit(0x0000_000f);
        self.emit(0x0000_004f);
        self.emit(0x0000_008f);

        // VPC / PC static state.
        self.emit(pm4_pkt4(0x09101, 1));
        self.emit(0x00ff_ff00);
        self.emit(pm4_pkt4(0x09104, 1));
        self.emit(0x00ff_ffff);
        self.zeros(0x09107, 2);
        self.zeros(0x09200, 16); // smooth perspective-correct interpolation for all varyings
        self.zeros(0x09210, 2);
        self.emit(pm4_pkt4(0x09213, 3)); // VPC_VARYING_LM_TRANSFER_CNTL[1..3]
        self.emit(0xffff_ffff);
        self.emit(0xffff_ffff);
        self.emit(0xffff_ffff);
        self.zeros(0x09236, 1);
        self.zeros(0x09300, 1);
        self.emit(pm4_pkt4(0x09311, 1));
        self.emit(0x00ff_ff00);
        self.emit(pm4_pkt4(0x09314, 1));
        self.emit(0x00ff_ffff);
        self.zeros(0x09806, 1);
        self.zeros(0x09808, 1);
        self.zeros(0x0980a, 1);
        self.zeros(0x09980, 2);
        self.zeros(0x09b00, 1);
        self.zeros(0x09b02, 3);
        self.zeros(0x09b06, 2);

        // GRAS static state (OpenGL NDC Z [-1, 1]: GRAS_CL_CNTL = 0, ZCLAMP = [0.0, 1.0]).
        self.zeros(0x08000, 2);
        self.emit(pm4_pkt4(0x08005, 1));
        self.emit(0x0000_0001); // GRAS_CL_INTERP_CNTL: IJ_PERSP_PIXEL
        self.emit(pm4_pkt4(0x08070, 2)); // GRAS_CL_VIEWPORT_ZCLAMP[0]
        self.emit(0.0f32.to_bits());
        self.emit(1.0f32.to_bits());
        self.emit(pm4_pkt4(0x080f0, 2)); // GRAS_SC_WINDOW_SCISSOR_TL/BR (full target bounds)
        self.emit(0);
        self.emit(((th - 1) << 16) | (tw - 1));
        self.zeros(0x08099, 1);
        self.zeros(0x0809b, 1);
        self.emit(pm4_pkt4(0x080a0, 4));
        self.emit(0x0000_0002);
        self.emit(0x00c0_0000);
        self.emit(0);
        self.emit(0x0000_0004);
        self.zeros(0x080af, 1);
        self.emit(pm4_pkt4(0x08110, 1));
        self.emit(0x0000_0002);

        // RB static state + MRT[0] render target (linear BGRA8888, WXYZ).
        self.emit(pm4_pkt4(0x08800, 4));
        self.emit(0x00c0_0000);
        self.emit(0x0000_0010);
        self.emit(0);
        self.emit(0x0000_0004);
        self.emit(pm4_pkt4(0x08809, 9));
        self.emit(0x0000_0401);
        self.emit(0);
        self.emit(0);
        self.emit(0x0000_0001);
        self.emit(0x0000_000f);
        self.emit(0);
        self.emit(0);
        self.emit(0);
        self.emit(0x0000_0010);
        self.zeros(0x08818, 7);
        self.emit(pm4_pkt4(0x08864, 1));
        self.emit(0);
        self.zeros(0x08870, 1); // RB_DEPTH_PLANE_CNTL = EARLY_Z
        self.zeros(0x08890, 1);
        self.zeros(0x08898, 1);
        self.emit(pm4_pkt4(0x088c0, 2)); // RB_VIEWPORT_ZCLAMP_MIN/MAX
        self.emit(0.0f32.to_bits());
        self.emit(1.0f32.to_bits());
        self.zeros(0x088f0, 1);

        self.emit(pm4_pkt4(0x08822, 6)); // RB_MRT[0].BUF_INFO..GMEM
        self.emit(0x0000_2030); // FMT6_8_8_8_8_UNORM | WXYZ
        self.emit(pitch >> 6);
        self.emit((pitch * th) >> 6);
        self.emit(color_pa);
        self.emit(0);
        self.emit(0);
    }

    fn emit_viewport(&mut self, x: u32, y: u32, w: u32, h: u32) {
        let xs = (w as f32) * 0.5;
        let xo = (x as f32) + xs;
        let ys = (h as f32) * 0.5;
        let yo = (y as f32) + ys;
        // GRAS_CL_VIEWPORT[0] order per Mesa a6xx.xml: XOFFSET, XSCALE, YOFFSET, YSCALE, ZOFFSET, ZSCALE.
        self.emit(pm4_pkt4(0x08010, 6));
        self.emit(xo.to_bits());
        self.emit(xs.to_bits());
        self.emit(yo.to_bits());
        self.emit(ys.to_bits());
        self.emit(0.5f32.to_bits()); // OpenGL NDC [-1, 1] -> [0, 1]
        self.emit(0.5f32.to_bits());
        // Program A6xx guardband (Mesa freedreno_guardband.h) so off-screen triangles up to
        // +-32767 px bypass the XY clipper and clip cleanly via GRAS_SC_*_SCISSOR.
        let gb_h = calc_guardband(xo, xs);
        let gb_v = calc_guardband(yo, ys);
        self.emit(pm4_pkt4(0x08006, 1)); // GRAS_CL_GUARDBAND_CLIP_ADJ
        self.emit(gb_h | (gb_v << 10));
        // Restrict GRAS_SC_VIEWPORT_SCISSOR[0] to the active viewport rectangle.
        self.emit(pm4_pkt4(0x080d0, 2));
        self.emit((y << 16) | x);
        self.emit(((y + h - 1) << 16) | (x + w - 1));
    }

    fn emit_scissor(&mut self, x: u32, y: u32, w: u32, h: u32) {
        self.emit(pm4_pkt4(0x080b0, 2)); // GRAS_SC_SCREEN_SCISSOR[0]
        self.emit((y << 16) | x);
        self.emit(((y + h - 1) << 16) | (x + w - 1));
    }

    fn emit_pipeline(&mut self, pid: u32, assets: &Assets3d) {
        match pid {
            proto::PIPE_LIT_MESH => {
                self.emit(pm4_pkt4(0x0a000, 1)); // VFD_CNTL_0: 3 attrs
                self.emit(0x0000_0303);
                self.emit(pm4_pkt4(0x0a800, 1)); // SP_VS_CNTL_0: footprint=7
                self.emit(0x0010_0000 | (7 << 7));
                self.emit(pm4_pkt4(0x0a802, 3)); // OUTPUT_CNTL=4, OUTPUT[0]=(r2,r4), OUTPUT[1]=(r5,r3)
                self.emit(4);
                self.emit(0x0f10_0f08);
                self.emit(0x0f0c_0f14);
                self.emit(pm4_pkt4(0x0a813, 1)); // SP_VS_VPC_DEST[0]: 0,4,8,12
                self.emit(0x0c08_0400);
                self.emit(pm4_pkt4(0x0a81b, 3));
                self.emit(0);
                self.emit(SH3D_LIT_VS_PA);
                self.emit(0);
                self.emit(pm4_pkt4(0x0a823, 2));
                self.emit(0x0000_0100);
                self.emit(assets.lit_vs_units);
                self.emit(pm4_pkt7(CP_LOAD_STATE6_GEOM, 3));
                self.emit((assets.lit_vs_units << 22) | (8 << 18) | (2 << 16));
                self.emit(SH3D_LIT_VS_PA);
                self.emit(0);

                self.emit(pm4_pkt4(0x09212, 1)); // VPC_VARYING_LM_TRANSFER_CNTL[0]
                self.emit(0xffff_f000);
                self.emit(pm4_pkt4(0x09301, 7)); // VPC_VS=16/pos12, VPC_PS=12
                self.emit(0x00ff_0c10);
                self.emit(0);
                self.emit(0);
                self.emit(0xff01_ff0c);
                self.emit(0);
                self.emit(0);
                self.emit(0);
                self.emit(pm4_pkt4(0x09b01, 1)); // PC_VS_CNTL=16
                self.emit(16);

                self.emit(pm4_pkt4(0x0a980, 1)); // SP_PS_CNTL_0: footprint=7
                self.emit(0x8150_0000 | (7 << 7));
                self.emit(pm4_pkt4(0x0a982, 3));
                self.emit(0);
                self.emit(SH3D_LIT_FS_PA);
                self.emit(0);
                self.emit(pm4_pkt4(0x0ab04, 2)); // ENABLED | NTEX=1 | NSAMP=1
                self.emit((1 << 8) | (1 << 9) | (1 << 17));
                self.emit(assets.lit_fs_units);
                self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3));
                self.emit((assets.lit_fs_units << 22) | (12 << 18) | (2 << 16));
                self.emit(SH3D_LIT_FS_PA);
                self.emit(0);
            }
            _ => {
                let (vs_pa, vs_units, fs_pa, fs_units, ps_cfg) = if pid == proto::PIPE_UNLIT_COLOR {
                    (SH3D_UNLIT_VS_PA, assets.unlit_vs_units, SH3D_UNLIT_FS_PA, assets.unlit_fs_units, 1u32 << 8)
                } else {
                    (SH3D_HUD_VS_PA, assets.hud_vs_units, SH3D_HUD_FS_PA, assets.hud_fs_units, (1u32 << 8) | (1 << 9) | (1 << 17))
                };
                self.emit(pm4_pkt4(0x0a000, 1)); // VFD_CNTL_0: 2 attrs
                self.emit(0x0000_0202);
                self.emit(pm4_pkt4(0x0a800, 1)); // SP_VS_CNTL_0: footprint=4
                self.emit(0x0010_0000 | (4 << 7));
                self.emit(pm4_pkt4(0x0a802, 3)); // OUTPUT_CNTL=3, OUTPUT[0]=(r1,r3), OUTPUT[1]=(r2)
                self.emit(3);
                self.emit(0x0f0c_0f04);
                self.emit(0x0000_0f08);
                self.emit(pm4_pkt4(0x0a813, 1)); // SP_VS_VPC_DEST[0]: 0,4,8
                self.emit(0x0008_0400);
                self.emit(pm4_pkt4(0x0a81b, 3));
                self.emit(0);
                self.emit(vs_pa);
                self.emit(0);
                self.emit(pm4_pkt4(0x0a823, 2));
                self.emit(0x0000_0100);
                self.emit(vs_units);
                self.emit(pm4_pkt7(CP_LOAD_STATE6_GEOM, 3));
                self.emit((vs_units << 22) | (8 << 18) | (2 << 16));
                self.emit(vs_pa);
                self.emit(0);

                self.emit(pm4_pkt4(0x09212, 1)); // VPC_VARYING_LM_TRANSFER_CNTL[0]
                self.emit(0xffff_ff00);
                self.emit(pm4_pkt4(0x09301, 7)); // VPC_VS=12/pos8, VPC_PS=8
                self.emit(0x00ff_080c);
                self.emit(0);
                self.emit(0);
                self.emit(0xff01_ff08);
                self.emit(0);
                self.emit(0);
                self.emit(0);
                self.emit(pm4_pkt4(0x09b01, 1)); // PC_VS_CNTL=12
                self.emit(12);

                self.emit(pm4_pkt4(0x0a980, 1)); // SP_PS_CNTL_0: footprint=4
                self.emit(0x8150_0000 | (4 << 7));
                self.emit(pm4_pkt4(0x0a982, 3));
                self.emit(0);
                self.emit(fs_pa);
                self.emit(0);
                self.emit(pm4_pkt4(0x0ab04, 2));
                self.emit(ps_cfg);
                self.emit(fs_units);
                self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3));
                self.emit((fs_units << 22) | (12 << 18) | (2 << 16));
                self.emit(fs_pa);
                self.emit(0);
            }
        }
    }

    fn emit_state(&mut self, flags: u32, has_depth: bool) {
        // Culling (`GRAS_SU_CNTL`: FRONT_CW=0 -> CCW front face; bit0=CULL_FRONT, bit1=CULL_BACK).
        let cull = u32::from((flags & proto::STATE_CULL_FRONT) != 0)
            | (u32::from((flags & proto::STATE_CULL_BACK) != 0) << 1);
        self.emit(pm4_pkt4(0x08090, 1));
        self.emit(cull);

        // Depth (`GRAS_SU_DEPTH_CNTL = 0x8114`, `RB_DEPTH_CNTL = 0x8871`).
        let z_test = has_depth && (flags & proto::STATE_DEPTH_TEST) != 0;
        let z_write = has_depth && (flags & proto::STATE_DEPTH_WRITE) != 0;
        let z_active = z_test || z_write;
        let rb_depth = if z_active {
            let zfunc = if z_test {
                if (flags & proto::STATE_DEPTH_LEQUAL) != 0 { 3u32 } else { 1u32 }
            } else {
                7u32 // FUNC_ALWAYS when writing depth without test
            };
            1u32 // Z_TEST_ENABLE (bit 0)
                | (u32::from(z_write) << 1) // Z_WRITE_ENABLE (bit 1)
                | (zfunc << 2)              // ZFUNC (bits [4:2])
                | (1 << 5)                  // Z_CLAMP_ENABLE (bit 5)
                | (u32::from(z_test) << 6)  // Z_READ_ENABLE (bit 6, set for LESS/LEQUAL)
        } else {
            0u32
        };
        self.emit(pm4_pkt4(0x08114, 1)); // GRAS_SU_DEPTH_CNTL
        self.emit(u32::from(z_active));
        self.emit(pm4_pkt4(0x08871, 1)); // RB_DEPTH_CNTL
        self.emit(rb_depth);

        // Blending.
        let alpha_blend = (flags & proto::STATE_BLEND_ALPHA) != 0;
        let add_blend = (flags & proto::STATE_BLEND_ADD) != 0;
        let blend_en = alpha_blend || add_blend;
        self.emit(pm4_pkt4(0x0a989, 1)); // SP_BLEND_CNTL
        self.emit(u32::from(blend_en));
        self.emit(pm4_pkt4(0x08865, 1)); // RB_BLEND_CNTL
        self.emit(if blend_en { 0xffff_0001 } else { 0xffff_0000 });
        self.emit(pm4_pkt4(0x08820, 2)); // RB_MRT[0].CONTROL, BLEND_CONTROL
        if alpha_blend {
            self.emit(0x0000_0783);
            self.emit(0x0100_0706); // SRC_ALPHA, 1-SRC_ALPHA; alpha: 0*SRC + 1*DST
        } else if add_blend {
            self.emit(0x0000_0783);
            self.emit(0x0100_0106); // SRC_ALPHA, ONE; alpha: 0*SRC + 1*DST
        } else {
            self.emit(0x0000_0780);
            self.emit(0);
        }
    }

    fn emit_sampler(&mut self, samp_idx: u32) {
        let pa = SH3D_SAMPLERS_PA + (samp_idx & 3) * 64;
        self.emit(pm4_pkt4(0x0a9e0, 2)); // SP_PS_SAMPLER_BASE
        self.emit(pa);
        self.emit(0);
        self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3));
        self.emit((1 << 22) | (4 << 18) | (2 << 16)); // 1 sampler, SB6_FS_TEX, SS6_INDIRECT
        self.emit(pa);
        self.emit(0);
    }

    fn emit_texture(&mut self, tex_pa: u32, w: u32, h: u32, pitch: u32) -> Result<(), u32> {
        if self.tex_desc_idx >= PASS3D_TEXDESC_MAX {
            return Err(INVALID);
        }
        let desc_pa = PASS3D_TEXDESC_PA + self.tex_desc_idx * 64;
        self.tex_desc_idx += 1;

        zero_device_words_raw(pa_to_va(desc_pa), 64);
        // TILE_LINEAR | SWIZ(X,Y,Z,W) | FMT6_8_8_8_8_UNORM(0x30) | SWAP=WZYX(0) -> RGBA8888
        dram_w32_raw(desc_pa, 0x0c00_6880);
        dram_w32_raw(desc_pa + 4, w | (h << 15));
        dram_w32_raw(desc_pa + 8, (pitch << 7) | (1 << 29)); // PITCH | A6XX_TEX_2D
        dram_w32_raw(desc_pa + 12, (pitch * h + 4095) >> 12);
        dram_w32_raw(desc_pa + 16, tex_pa);
        dram_w32_raw(desc_pa + 20, 1 << 17); // DEPTH = 1

        self.emit(pm4_pkt4(0x0a9e4, 2)); // SP_PS_TEXMEMOBJ_BASE
        self.emit(desc_pa);
        self.emit(0);
        self.emit(pm4_pkt4(0x0a9a7, 1)); // SP_PS_TSIZE
        self.emit(1);
        self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3));
        self.emit((1 << 22) | (4 << 18) | (2 << 16) | (1 << 14)); // 1 tex, SB6_FS_TEX, SS6_INDIRECT, ST6_CONSTANTS
        self.emit(desc_pa);
        self.emit(0);
        Ok(())
    }

    fn emit_uniforms(&mut self, data: &[f32; 64]) {
        // Load 16 vec4s (64 dwords) into BOTH VS (`SB6_VS_SHADER=8`) and FS (`SB6_FS_SHADER=12`).
        self.emit(pm4_pkt7(CP_LOAD_STATE6_GEOM, 3 + 64));
        self.emit((16 << 22) | (8 << 18) | (0 << 16) | (1 << 14));
        self.emit(0);
        self.emit(0);
        for &f in data {
            self.emit(f.to_bits());
        }

        self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3 + 64));
        self.emit((16 << 22) | (12 << 18) | (0 << 16) | (1 << 14));
        self.emit(0);
        self.emit(0);
        for &f in data {
            self.emit(f.to_bits());
        }
    }

    fn emit_vb(&mut self, base_pa: u32, size_bytes: u32, stride_bytes: u32) {
        self.emit(pm4_pkt4(0x0a010, 4)); // VFD_VERTEX_BUFFER[0].BASE, SIZE, STRIDE
        self.emit(base_pa);
        self.emit(0);
        self.emit(size_bytes);
        self.emit(stride_bytes);
    }

    fn emit_draw(&mut self, first_vertex: u32, vertex_count: u32) {
        self.emit(pm4_pkt4(0x0a00e, 1)); // VFD_INDEX_OFFSET
        self.emit(first_vertex);
        self.emit(pm4_pkt7(CP_DRAW_INDX_OFFSET, 3));
        self.emit(0x0000_0084); // DI_PT_TRILIST | DI_SRC_SEL_AUTO_INDEX
        self.emit(1);
        self.emit(vertex_count);
    }

    fn emit_draw_indexed(
        &mut self,
        ib_pa: u32,
        index_type: u32,
        index_count: u32,
        first_index: u32,
        base_vertex: i32,
        max_indices: u32,
    ) {
        let idx_size = if index_type == proto::INDEX_U16 { 1u32 } else { 2u32 };
        self.emit(pm4_pkt4(0x0a00e, 1)); // VFD_INDEX_OFFSET = base_vertex
        self.emit(base_vertex as u32);
        self.emit(pm4_pkt7(CP_DRAW_INDX_OFFSET, 7));
        self.emit(0x0000_0004 | (idx_size << 10)); // DI_PT_TRILIST | DI_SRC_SEL_DMA | INDEX4_SIZE_*
        self.emit(1);
        self.emit(index_count);
        self.emit(first_index);
        self.emit(ib_pa);
        self.emit(0);
        self.emit(max_indices);
    }
}

/// Compute Adreno A4xx-A7xx 3.6 unsigned floating-point guardband adjustment
/// (bit-exact `no_std` port of Mesa `freedreno_guardband.h:fd_calc_guardband`).
fn calc_guardband(offset: f32, scale: f32) -> u32 {
    const MAX_GB: u32 = 0x1ff;
    let abs_scale = if scale < 0.0 { -scale } else { scale };
    if abs_scale == 0.0 {
        return MAX_GB;
    }
    let gb_min_ndc = (-32768.0f32 - offset) / abs_scale;
    let gb_max_ndc = (32767.0f32 - offset) / abs_scale;
    let neg_min = -gb_min_ndc;
    let gb_adj = if neg_min < gb_max_ndc { neg_min } else { gb_max_ndc };
    if gb_adj < 1.0 || !gb_adj.is_finite() {
        return MAX_GB;
    }
    let bits = gb_adj.to_bits();
    let e = ((bits >> 23) & 0xff) as i32 - 127;
    if e < 0 || e > 7 {
        return MAX_GB;
    }
    let frac6 = (bits >> 17) & 0x3f;
    ((e as u32) << 6) | frac6
}

type RectI = [i32; 4];

#[inline]
fn rect_isect(a: RectI, b: RectI) -> Option<RectI> {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = a[2].min(b[2]);
    let y1 = a[3].min(b[3]);
    if x0 < x1 && y0 < y1 { Some([x0, y0, x1, y1]) } else { None }
}

#[inline]
fn push_subtract(outer: RectI, hole: RectI, out: &mut [RectI; 4]) -> usize {
    let Some(ic) = rect_isect(outer, hole) else {
        out[0] = outer;
        return 1;
    };
    let mut n = 0usize;
    if outer[0] < ic[0] { out[n] = [outer[0], outer[1], ic[0], outer[3]]; n += 1; }
    if ic[2] < outer[2] { out[n] = [ic[2], outer[1], outer[2], outer[3]]; n += 1; }
    if outer[1] < ic[1] { out[n] = [ic[0], outer[1], ic[2], ic[1]]; n += 1; }
    if ic[3] < outer[3] { out[n] = [ic[0], ic[3], ic[2], outer[3]]; n += 1; }
    n
}

fn stage_pa(slot: u32) -> u32 {
    STAGE_PA_BASE + slot * STAGE_SLOT_STRIDE
}

fn argb_to_rgba_f32(px: u32) -> [f32; 4] {
    [
        ((px >> 16) & 0xff) as f32 / 255.0,
        ((px >> 8) & 0xff) as f32 / 255.0,
        (px & 0xff) as f32 / 255.0,
        ((px >> 24) & 0xff) as f32 / 255.0,
    ]
}

fn dim_argb_to_rgba_f32(px: u32, keep: u32) -> [f32; 4] {
    let k = keep.min(32);
    let d = if k < 32 {
        0xff00_0000
            | ((((px & 0x00ff_00ff) * k) >> 5) & 0x00ff_00ff)
            | ((((px & 0x0000_ff00) * k) >> 5) & 0x0000_ff00)
    } else {
        px | 0xff00_0000
    };
    argb_to_rgba_f32(d)
}

fn write_tex_pair(desc_pa: u32, t0_pa: u32, t1_pa: u32) {
    for (idx, tex_pa) in [t0_pa, t1_pa].iter().enumerate() {
        let base = desc_pa + (idx as u32) * 64;
        zero_device_words_raw(pa_to_va(base), 64);
        // TILE_LINEAR | SWIZ(X,Y,Z,W) | FMT6_8_8_8_8_UNORM(0x30) | SWAP=WXYZ(1)
        dram_w32_raw(base, 0x4c00_6880);
        dram_w32_raw(base + 4, SCREEN_W | (SCREEN_H << 15));
        dram_w32_raw(base + 8, (SCREEN_STRIDE << 7) | (1 << 29)); // PITCH=2880 | A6XX_TEX_2D
        dram_w32_raw(base + 12, (SCREEN_W * SCREEN_H * 4) >> 12);
        dram_w32_raw(base + 16, *tex_pa);
        dram_w32_raw(base + 20, 1 << 17); // DEPTH = 1
    }
}

fn emit_quad_vb(vb_pa: u32, x0: i32, y0: i32, x1: i32, y1: i32, u0: f32, v0: f32, u1: f32, v1: f32) {
    emit_quad_vb_uv4(vb_pa, x0, y0, x1, y1, u0, v0, u1, v1, 0.0, 0.0, 0.0, 0.0);
}

#[allow(clippy::too_many_arguments)]
fn emit_quad_vb_uv4(
    vb_pa: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    z0: f32,
    w0: f32,
    z1: f32,
    w1: f32,
) {
    let nx0 = x0 as f32 * (2.0 / SCREEN_W as f32) - 1.0;
    let nx1 = x1 as f32 * (2.0 / SCREEN_W as f32) - 1.0;
    let ny0 = y0 as f32 * (2.0 / SCREEN_H as f32) - 1.0;
    let ny1 = y1 as f32 * (2.0 / SCREEN_H as f32) - 1.0;
    let verts = [
        [nx0, ny0, u0, v0, z0, w0],
        [nx1, ny0, u1, v0, z1, w0],
        [nx0, ny1, u0, v1, z0, w1],
        [nx0, ny1, u0, v1, z0, w1],
        [nx1, ny0, u1, v0, z1, w0],
        [nx1, ny1, u1, v1, z1, w1],
    ];
    for (vi, v) in verts.iter().enumerate() {
        let off = vb_pa + (vi as u32) * 32;
        dram_w32_raw(off, v[0].to_bits());
        dram_w32_raw(off + 4, v[1].to_bits());
        dram_w32_raw(off + 8, 0);
        dram_w32_raw(off + 12, 1.0f32.to_bits());
        dram_w32_raw(off + 16, v[2].to_bits());
        dram_w32_raw(off + 20, v[3].to_bits());
        dram_w32_raw(off + 24, v[4].to_bits());
        dram_w32_raw(off + 28, v[5].to_bits());
    }
}

struct IbWriter {
    base_pa: u32,
    len: u32,
    cur_fs_pa: u32,
    cur_tex_pa: u32,
}

impl IbWriter {
    fn new(base_pa: u32) -> Self {
        Self { base_pa, len: 0, cur_fs_pa: 0, cur_tex_pa: 0 }
    }

    #[inline(never)]
    fn emit(&mut self, w: u32) {
        if (self.len as usize) < COMP_IB1_MAX_DWORDS {
            dram_w32_raw(self.base_pa + self.len * 4, w);
            self.len += 1;
        }
    }

    #[inline(never)]
    fn zeros(&mut self, reg: u32, cnt: u32) {
        self.emit(pm4_pkt4(reg, cnt));
        for _ in 0..cnt {
            self.emit(0);
        }
    }

    fn bind_fs_program(&mut self, fs_pa: u32, instrlen: u32, footprint: u32, const_vec4s: u32) {
        if self.cur_fs_pa == fs_pa {
            return;
        }
        self.cur_fs_pa = fs_pa;
        self.emit(pm4_pkt4(0x0a980, 1)); // SP_PS_CNTL_0: THREAD128 | VARYING | INOUTREGOVERLAP | MERGEDREGS
        self.emit(0x8150_0000 | ((footprint & 0x3f) << 7));
        self.emit(pm4_pkt4(0x0a982, 3)); // SP_PS_PROGRAM_COUNTER_OFFSET, SP_PS_BASE
        self.emit(0);
        self.emit(fs_pa);
        self.emit(0);
        self.emit(pm4_pkt4(0x0ab04, 2)); // SP_PS_CONFIG, SP_PS_INSTR_SIZE
        self.emit((1 << 8) | (2 << 9) | (2 << 17)); // ENABLED | NTEX=2 | NSAMP=2
        self.emit(instrlen);
        self.emit(pm4_pkt4(0x0bb10, 1)); // SP_PS_CONST_CONFIG
        self.emit(0x0000_0100 | (const_vec4s >> 2));
        self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3));
        self.emit((instrlen << 22) | (12 << 18) | (2 << 16)); // SB6_FS_SHADER, SS6_INDIRECT, ST6_SHADER
        self.emit(fs_pa);
        self.emit(0);
    }

    fn bind_fs_textures(&mut self, tex_pa: u32) {
        if self.cur_tex_pa == tex_pa {
            return;
        }
        self.cur_tex_pa = tex_pa;
        self.emit(pm4_pkt4(0x0a9e4, 2)); // SP_PS_TEXMEMOBJ_BASE
        self.emit(tex_pa);
        self.emit(0);
        self.emit(pm4_pkt4(0x0a9a7, 1)); // SP_PS_TSIZE
        self.emit(2);
        self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3));
        self.emit((2 << 22) | (4 << 18) | (2 << 16) | (1 << 14)); // SB6_FS_TEX, SS6_INDIRECT, ST6_CONSTANTS
        self.emit(tex_pa);
        self.emit(0);
    }

    fn emit_fs_consts(&mut self, vec4s: u32, data: &[f32]) {
        let n_dw = data.len() as u32;
        self.emit(pm4_pkt7(CP_LOAD_STATE6_FRAG, 3 + n_dw));
        self.emit((vec4s << 22) | (12 << 18) | (0 << 16) | (1 << 14)); // SB6_FS_SHADER, SS6_DIRECT, ST6_CONSTANTS
        self.emit(0);
        self.emit(0);
        for &f in data {
            self.emit(f.to_bits());
        }
    }

    fn emit_blend(&mut self, enable: bool) {
        self.emit(pm4_pkt4(0x0a989, 1)); // SP_BLEND_CNTL
        self.emit(u32::from(enable));
        self.emit(pm4_pkt4(0x08865, 1)); // RB_BLEND_CNTL
        self.emit(if enable { 0xffff_0001 } else { 0xffff_0000 });
        self.emit(pm4_pkt4(0x08820, 2)); // RB_MRT[0].CONTROL, BLEND_CONTROL
        if enable {
            self.emit(0x0000_0783); // COLOR_BLEND_EN | ALPHA_BLEND_EN | COMPONENT_ENABLE=0xf<<7
            // RGB: 1*SRC + (1-SRC_A)*DST; ALPHA: 0*SRC + 1*DST (preserve opaque 0xff alpha)
            self.emit(0x0100_0701);
        } else {
            self.emit(0x0000_0780);
            self.emit(0);
        }
    }

    fn emit_draw_quad(&mut self, vb_pa: u32) {
        self.emit(pm4_pkt4(0x0a010, 2)); // VFD_VERTEX_BUFFER[0].BASE
        self.emit(vb_pa);
        self.emit(0);
        self.emit(pm4_pkt7(CP_DRAW_INDX_OFFSET, 3));
        self.emit(0x0000_0084); // DI_PT_TRILIST | DI_SRC_SEL_AUTO_INDEX
        self.emit(1);           // 1 instance
        self.emit(6);           // 6 vertices (2 triangles)
    }
}

/// What the draw in flight (gpu_mesh.rs) asks of the hardware, the timer and
/// the Open Runtime.
#[cfg(fogona_vulkan)]
impl Gpu {
    /// Whether a draw is out and this call must not run beside it.
    pub fn refuses(&self, op: u32) -> bool {
        self.flight.is_some() && !gpu_flight::allowed(op)
    }
    /// The blocking waits' own tests, each made once. The fault is read last:
    /// one the draw raised is latched before its fence is written.
    fn flight_seen(&mut self, seq: u32) -> gpu_flight::Seen {
        use gpu_wait::{Edge, State};
        let mut look = |condition| WaitHardware { gpu: &mut *self, condition, failed: false }.poll();
        let fence = dram_r32(FENCE_TS_PA) == seq;
        let idle = look(WaitCondition::Idle) == State::Ready;
        let fault = look(WaitCondition::Fence(seq, true)) == State::Failed;
        gpu_flight::Seen { generation: gpu_lifetime::current(), fault, fence, idle }
    }
    fn flight_timer_live(&self) -> bool { unsafe { timekeeper_live() == TK_LIVE } }
    /// The one timer slot: the waits above and this share it, never at once.
    fn flight_timer(&mut self, ticks: u32) -> bool {
        let live = self.flight_timer_live();
        if live { unsafe { timekeeper_arm_ticks(ticks) }; }
        live
    }
    fn flight_wait(&mut self) -> u32 {
        let badge = unsafe { worker_wait_badge(GPU_SLOT_NOTE) };
        if badge & GPU_IRQ_BADGE != 0 { self.on_irq(); }
        badge
    }
    fn flight_signal(&mut self) { unsafe { worker_signal(GPU_SLOT_OPEN_WAKE) } }
}

/// The supervisor's page (gpu_ceiling.h), read whole or not at all.
#[cfg(fogona_gpu_governor)]
fn ceiling_page() -> [u32; 16] {
    let page = 0x0942_0000 as *const u32;
    for _ in 0..3 {
        let mut p = [0; 16];
        for (i, v) in p.iter_mut().enumerate() {
            *v = unsafe { page.add(i).read_volatile() };
            if i == 0 { dsb_sy(); }
        }
        dsb_sy();
        if p[0] & 1 == 0 && unsafe { page.read_volatile() } == p[0] { return p; }
    }
    [0; 16]
}
/// The supervisor's request to fail a draw, behind the ceiling (gpu_fault.rs).
#[cfg(gpu_fault_test)]
fn fault_word() -> u32 { unsafe { (0x0942_0000 as *const u32).add(32).read_volatile() } }
/// What a service that ends on purpose leaves its next start (gpu_fault.rs).
#[cfg(gpu_fault_test)]
fn exits() -> &'static core::sync::atomic::AtomicU32 { static EXITS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0); &EXITS }
#[cfg(gpu_fault_test)]
fn exit_at(address: u32) -> ! { loop { unsafe { (address as usize as *mut u32).write_volatile(0) } } }
/// The 64-bit virtual counter: `ticks` wraps within minutes.
#[cfg(any(fogona_vulkan, fogona_gpu_governor))]
fn counter() -> u64 {
    // Read twice: Cortex-A73 erratum 858921, as in ufs.rs. One wrong by 2^32
    // (224 s) would spend or give back every recovery there is.
    let (a, b): (u64, u64);
    unsafe { core::arch::asm!("isb; mrs {}, cntvct_el0; mrs {}, cntvct_el0", out(reg) a, out(reg) b, options(nostack)) };
    if (a ^ b) >> 32 & 1 != 0 { a } else { b }
}
#[cfg(fogona_gpu_governor)]
fn relax() { core::hint::spin_loop() }

fn loader_root_verified() -> bool {
    const CB: usize = SMMU_CB0_FSR_OFF - 0x58;
    dsb_sy();
    let ttbr = unsafe { ((MMIO_BASE + CB + 0x20) as *const u64).read_volatile() };
    (mmio_byte_r32(CB) & 1) != 0
        && mmio_byte_r32(CB + 0x30) == 0x0080_3020
        && gpu_address_space::loader_matches(ttbr, |i| unsafe {
            ((DRAM_BASE + 8*i) as *const u64).read_volatile()
        })
}

struct Staging;
impl Staging {
    fn word(&self, i: usize) -> *mut u64 {
        assert!(i < gpu_address_space::PRIVATE_TABLE_WORDS);
        (pa_to_va(gpu_address_space::PRIVATE_ROOT_PA as u32) + 8*i) as *mut u64
    }
}
impl gpu_address_space::InactiveStore for Staging {
    fn read(&self, i: usize) -> u64 { unsafe { self.word(i).read_volatile() } }
    fn write(&mut self, i: usize, value: u64) { unsafe { self.word(i).write_volatile(value) } }
    fn sync(&mut self) { dsb_sy(); }
}


#[derive(Clone, Copy)]
enum WaitCondition {
    Idle, Ring(u32), Fence(u32, bool), Register(usize, bool), Delay(u32, u32),
    /// A bit that answers a request (gpu_recover.rs).
    #[cfg(fogona_vulkan)]
    Answer(usize, u32),
    /// No unit has work, whatever the queue's pointers say.
    #[cfg(fogona_vulkan)]
    Rest,
}
struct WaitHardware<'a> { gpu: &'a mut Gpu, condition: WaitCondition, failed: bool }
impl gpu_wait::Edge for WaitHardware<'_> {
    fn now(&mut self) -> u32 { unsafe { ticks() } }
    fn poll(&mut self) -> gpu_wait::State {
        use gpu_wait::State::*;
        #[cfg(fogona_vulkan)]
        let usable = self.gpu.ready || self.gpu.recovery.active;
        #[cfg(not(fogona_vulkan))]
        let usable = self.gpu.ready;
        if !usable || self.failed { return Failed; }
        let ready = match self.condition {
            WaitCondition::Idle => (mmio_r32(A6XX_CP_RB_RPTR) & RB_MASK) == self.gpu.wptr
                && (mmio_r32(A6XX_RBBM_STATUS) & !1u32) == 0,
            WaitCondition::Ring(n) => {
                if self.gpu.err_masked != 0 || mmio_r32(A6XX_RBBM_INT_0_STATUS) & RBBM_INT_ERR_MASK != 0 { return Failed; }
                self.gpu.rb_free_dwords() >= n
            }
            WaitCondition::Register(reg, recovery) => {
                if recovery { mmio_r32(reg) & 1 != 0 } else { mmio_byte_r32(reg) & 1 == 0 }
            }
            WaitCondition::Delay(start, span) => unsafe { ticks() }.wrapping_sub(start) >= span,
            #[cfg(fogona_vulkan)]
            WaitCondition::Answer(reg, bit) => mmio_r32(reg) & bit != 0,
            #[cfg(fogona_vulkan)]
            WaitCondition::Rest => mmio_r32(A6XX_RBBM_STATUS) & !1 == 0,
            WaitCondition::Fence(seq, exact) => {
                if self.gpu.err_masked != 0 || mmio_r32(A6XX_RBBM_INT_0_STATUS) & RBBM_INT_ERR_MASK != 0 || self.gpu.smmu_fsr() != 0 { return Failed; }
                let done = dram_r32(FENCE_TS_PA);
                if exact { done == seq } else { done >= seq }
            }
        };
        if ready { Ready } else { Pending }
    }
    fn arm(&mut self, ticks: u32) -> bool {
        if unsafe { timekeeper_live() } != TK_LIVE { return false; }
        unsafe { timekeeper_arm_ticks(ticks) }; true
    }
    fn cancel(&mut self) {
        if unsafe { timekeeper_live() } == TK_LIVE { unsafe { timekeeper_arm_ticks(0) }; }
    }
    fn wait(&mut self) -> u32 {
        #[cfg(fogona_gpu_rate_diag)]
        { gpu_meter::wait(GPU_SLOT_NOTE, match self.condition {
            WaitCondition::Fence(..) => 0, WaitCondition::Register(_, false) => 1,
            WaitCondition::Idle => 2, WaitCondition::Ring(_) => 3,
            WaitCondition::Register(_, true) => 4, WaitCondition::Delay(..) => 5,
            #[cfg(fogona_vulkan)]
            WaitCondition::Answer(..) => 4,
            #[cfg(fogona_vulkan)]
            WaitCondition::Rest => 2,
        }) }
        #[cfg(not(fogona_gpu_rate_diag))]
        unsafe { worker_wait_badge(GPU_SLOT_NOTE) }
    }
    fn woke(&mut self, badge: u32) {
        #[cfg(fogona_gpu_governor)]
        if matches!(self.condition, WaitCondition::Fence(..)) { self.gpu.governor.guessed = badge & GPU_IRQ_BADGE == 0; }
        if badge & GPU_IRQ_BADGE != 0 && !matches!(self.condition, WaitCondition::Register(_, true) | WaitCondition::Delay(_, _)) {
            let status = self.gpu.on_irq();
            self.failed |= status & RBBM_INT_ERR_MASK != 0;
        }
    }
}
