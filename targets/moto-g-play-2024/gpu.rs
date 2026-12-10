//! Fogona (Moto G Play 2024 / SM6225 Adreno 610) hardware backend for the
//! isolated EL0 GPU service (`services/gpu/process.rs`).
//!
//! Takes over the active SQE + RB0 + kgsl-smmu CB0 initialized by the boot
//! loader (`targets/moto-g-play-2024/loader/gpu.c`) via `FgGpuHandoff` at
//! `0xf103_f000`, manages a 20 MiB 1:1 IOVA GEM BO pool (`0xf2c0_0000..0xf400_0000`),
//! validates IB1 bounds against allocated BOs, submits PM4 indirect buffers
//! through RB0, and synchronizes fences via `CACHE_FLUSH_TS` + GIC SPI 209.

use crate::process::proto;
use crate::protocol::{ticks, ticks_per_ms, BUSY, INVALID, OFFLINE};

extern "C" {
    fn irq_ack(cap: u32) -> i32;
    fn worker_wait(cap: u32);
    fn yield_cpu();
}

/// Supervisor-mapped VAs in `services/gpu` (supervisor.c).
const MMIO_BASE: usize = 0x0a00_0000;
const DRAM_BASE: usize = 0x1000_0000;
const GPU_SLOT_IRQ: u32 = 2;
const GPU_SLOT_NOTE: u32 = 3;

/// Physical address layout shared 1:1 with kgsl-smmu CB0.
const DRAM_PA_BASE: u32 = 0xf100_0000;
const DRAM_SIZE: u32 = 0x0300_0000; // 48 MiB (0xf100_0000..0xf400_0000), less Fingerprint's 0xf200_0000..0xf2c0_0000
const RB_PA: u32 = 0xf102_0000;
const RB_DWORDS: u32 = 8192;
const RB_MASK: u32 = RB_DWORDS - 1;
const FENCE_TS_PA: u32 = 0xf102_8040;
const CCU_TS_PA: u32 = 0xf102_8048;
const HANDOFF_PA: u32 = 0xf103_f000;
const HANDOFF_MAGIC: u32 = 0x4750_5531; // "GPU1"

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
const GEM_POOL_PA: u32 = 0xf2c0_0000;
const GEM_POOL_END: u32 = 0xf400_0000;
const PAGE_SIZE: u32 = 4096;
const MAX_BOS: usize = 64;

/// Adreno 610 MMIO register dword offsets (from `0x0590_0000`).
const A6XX_RBBM_INT_CLEAR_CMD: usize = 0x00037;
const A6XX_RBBM_INT_0_MASK: usize = 0x00038;
const A6XX_RBBM_INT_0_STATUS: usize = 0x00201;
const A6XX_RBBM_STATUS: usize = 0x00210;
const A6XX_RBBM_STATUS_BUSY_MASK: u32 = 0x00ff_ffff;
const A6XX_CP_RB_RPTR: usize = 0x00806;
const A6XX_CP_RB_WPTR: usize = 0x00807;
const A6XX_CP_HW_FAULT: usize = 0x00821;
const A6XX_CP_INTERRUPT_STATUS: usize = 0x00823;
const A6XX_CP_IB1_REM_SIZE: usize = 0x0092a;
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
const CP_SET_AMBLE: u32 = 0x55;
const CP_SET_MODE: u32 = 0x63;
const CP_SET_VISIBILITY_OVERRIDE: u32 = 0x64;
const CP_SET_MARKER: u32 = 0x65;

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
const OPEN_SURF_PA: [u32; 2] = [0xd600_0000, 0xd680_0000];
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
fn mmio_byte_r32(byte_off: usize) -> u32 {
    let v = unsafe { ((MMIO_BASE + byte_off) as *const u32).read_volatile() };
    dsb_sy();
    v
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
            let w = u64::from_le_bytes([
                src[i], src[i + 1], src[i + 2], src[i + 3],
                src[i + 4], src[i + 5], src[i + 6], src[i + 7],
            ]);
            unsafe { ((dst_va + i) as *mut u64).write_volatile(w) };
            i += 8;
        }
    }
    if ((dst_va + i) & 3) == 0 && ((src.as_ptr() as usize + i) & 3) == 0 {
        while i + 4 <= len {
            let w = u32::from_le_bytes([src[i], src[i + 1], src[i + 2], src[i + 3]]);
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
    in_use: bool,
    pa: u32,
    size: u32,
}

impl BoSlot {
    const EMPTY: Self = Self { in_use: false, pa: 0, size: 0 };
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
    bos: [BoSlot; MAX_BOS],
}

impl Gpu {
    pub fn init() -> Self {
        let magic = dram_r32(HANDOFF_PA);
        let sqe_ok = dram_r32(HANDOFF_PA + 12);
        let ready = magic == HANDOFF_MAGIC && sqe_ok == 1;
        let mut wptr = 0u32;
        if ready {
            wptr = mmio_r32(A6XX_CP_RB_WPTR) & RB_MASK;
            dram_w32(FENCE_TS_PA, 0);
            dram_w32(CCU_TS_PA, 0);
            mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, 0xffff_ffff);
            let _ = mmio_r32(A6XX_RBBM_INT_0_STATUS);
            // Enable SPI 209 fence completion (`CP_CACHE_FLUSH_TS`) + error/hang interrupts.
            mmio_w32(A6XX_RBBM_INT_0_MASK, RBBM_INT_ENABLE_MASK);
            unsafe { irq_ack(GPU_SLOT_IRQ) };
        }
        Self {
            ready,
            wptr,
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
            bos: [BoSlot::EMPTY; MAX_BOS],
        }
    }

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

    fn is_wedged(&mut self) -> bool {
        self.rearm_err_irqs_if_idle();
        self.err_masked != 0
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

    pub fn gem_new(&mut self, req_size: u32, _flags: u32) -> Option<(u32, u64, u32)> {
        if !self.ready || req_size == 0 || req_size > proto::MAX_BO_BYTES {
            return None;
        }
        let size = req_size.checked_add(PAGE_SIZE - 1)? & !(PAGE_SIZE - 1);
        if size == 0 || size > proto::MAX_BO_BYTES {
            return None;
        }
        let slot_idx = self.bos.iter().position(|b| !b.in_use)?;

        // First-fit interval search in [GEM_POOL_PA, GEM_POOL_END).
        let mut cand = GEM_POOL_PA;
        loop {
            let end = cand.checked_add(size)?;
            if end > GEM_POOL_END {
                return None;
            }
            let mut bumped = false;
            for b in &self.bos {
                if !b.in_use {
                    continue;
                }
                let b_end = b.pa + b.size;
                if cand < b_end && end > b.pa {
                    cand = b_end;
                    bumped = true;
                    break;
                }
            }
            if !bumped {
                break;
            }
        }

        zero_device_words(pa_to_va(cand), size);
        self.bos[slot_idx] = BoSlot { in_use: true, pa: cand, size };
        let handle = (slot_idx as u32) + 1;
        Some((handle, cand as u64, size))
    }

    fn find_bo(&self, handle: u32) -> Option<BoSlot> {
        if handle == 0 || (handle as usize) > MAX_BOS {
            return None;
        }
        let b = self.bos[(handle - 1) as usize];
        if b.in_use { Some(b) } else { None }
    }

    pub fn gem_close(&mut self, handle: u32) -> bool {
        if handle == 0 || (handle as usize) > MAX_BOS {
            return false;
        }
        let slot = &mut self.bos[(handle - 1) as usize];
        if !slot.in_use {
            return false;
        }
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
        self.bos.iter().any(|b| b.in_use && iova >= b.pa && end <= b.pa + b.size)
    }

    #[inline(always)]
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
        let start = unsafe { ticks() };
        let wait_ticks = 200u32.saturating_mul(unsafe { ticks_per_ms }.max(1));
        while self.rb_free_dwords() < needed {
            if unsafe { ticks() }.wrapping_sub(start) >= wait_ticks {
                return Err(BUSY);
            }
            unsafe { yield_cpu() };
        }

        self.comp_3d_static_ready = false;
        self.next_seqno = self.next_seqno.wrapping_add(1).max(1);
        let seqno = self.next_seqno;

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
        if !self.ready {
            return (false, 0, 0, 0);
        }
        if !self.is_fence_submitted(seqno) || self.is_wedged() {
            return (false, dram_r32(FENCE_TS_PA), mmio_r32(A6XX_RBBM_STATUS), self.smmu_fsr());
        }
        let clamp_ms = timeout_ms.clamp(1, 5000);
        let tpm = unsafe { ticks_per_ms }.max(1);
        let max_ticks = clamp_ms.saturating_mul(tpm);
        let start = unsafe { ticks() };

        // Fast path: fence already retired in DRAM before IPC arrived.
        let mut done = dram_r32(FENCE_TS_PA);
        if done >= seqno {
            let st = mmio_r32(A6XX_RBBM_INT_0_STATUS);
            if st != 0 {
                mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, st);
                let _ = mmio_r32(A6XX_RBBM_INT_0_STATUS);
                unsafe { irq_ack(GPU_SLOT_IRQ) };
            }
            self.rearm_err_irqs_if_idle();
            let fsr = self.smmu_fsr();
            return (true, done, mmio_r32(A6XX_RBBM_STATUS), fsr);
        }

        // Sleep on GIC SPI 209 (`GPU_SLOT_NOTE`) with caller reply cap preserved (`seL4_Wait`).
        loop {
            unsafe { worker_wait(GPU_SLOT_NOTE) };
            let st = self.on_irq();
            done = dram_r32(FENCE_TS_PA);
            if done >= seqno {
                self.rearm_err_irqs_if_idle();
                let fsr = self.smmu_fsr();
                return (true, done, mmio_r32(A6XX_RBBM_STATUS), fsr);
            }
            let fsr = self.smmu_fsr();
            if (st & RBBM_INT_ERR_MASK) != 0 || self.err_masked != 0 || fsr != 0 {
                return (false, done, mmio_r32(A6XX_RBBM_STATUS), fsr);
            }
            if unsafe { ticks() }.wrapping_sub(start) >= max_ticks {
                return (false, done, mmio_r32(A6XX_RBBM_STATUS), fsr);
            }
        }
    }

    /// Blit rows `[y0, y0 + h)` from a validated GEM BO (`bo.pa`) -> Open compositor surface `0` or `1`.
    pub fn blit_bo_to_surface(&mut self, handle: u32, surf_idx: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if surf_idx > 1 || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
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

    /// Blit rows `[y0, y0 + h)` from Open compositor surface `0` or `1` -> MDSS scanout FB (`0x5c00_0000`).
    pub fn blit_surface_to_scanout(&mut self, surf_idx: u32, fb_idx: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if surf_idx > 1 || fb_idx > 1 || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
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

        let start = unsafe { ticks() };
        let wait_ticks = 200u32.saturating_mul(unsafe { ticks_per_ms }.max(1));
        while self.rb_free_dwords() < 64 {
            if unsafe { ticks() }.wrapping_sub(start) >= wait_ticks {
                return Err(BUSY);
            }
            unsafe { yield_cpu() };
        }

        self.comp_3d_static_ready = false;
        self.next_seqno = self.next_seqno.wrapping_add(1).max(1);
        let seqno = self.next_seqno;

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
            || src_surf > proto::STAGE_SRC_OPEN1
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
    pub fn motion_composite(&mut self, cmd: &proto::MotionGpuCmd) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if self.is_wedged() {
            return Err(BUSY);
        }
        if cmd.dst_surf > 1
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
            let start = unsafe { ticks() };
            let wait_ticks = 200u32.saturating_mul(unsafe { ticks_per_ms }.max(1));
            while self.rb_free_dwords() < 64 {
                if unsafe { ticks() }.wrapping_sub(start) >= wait_ticks {
                    return Err(BUSY);
                }
                unsafe { yield_cpu() };
            }
            self.next_seqno = self.next_seqno.wrapping_add(1).max(1);
            let seqno = self.next_seqno;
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

        let start = unsafe { ticks() };
        let wait_ticks = 200u32.saturating_mul(unsafe { ticks_per_ms }.max(1));
        while self.rb_free_dwords() < 128 {
            if unsafe { ticks() }.wrapping_sub(start) >= wait_ticks {
                return Err(BUSY);
            }
            unsafe { yield_cpu() };
        }

        self.comp_3d_static_ready = false;
        self.next_seqno = self.next_seqno.wrapping_add(1).max(1);
        let seqno = self.next_seqno;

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

    #[inline(always)]
    fn emit(&mut self, w: u32) {
        if (self.len as usize) < COMP_IB1_MAX_DWORDS {
            dram_w32_raw(self.base_pa + self.len * 4, w);
            self.len += 1;
        }
    }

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
