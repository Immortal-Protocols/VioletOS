//! Shared wire protocol between Open Runtime (`runtime/open/gpu.rs`) and the
//! isolated EL0 GPU service (`services/gpu/process.rs`, component 30).

/// Shared 64 KiB payload window (16 x 4 KiB pages).
pub const WINDOW_BYTES: usize = 65536;

/// Opcodes in `Message.op`.
pub const OP_GET_PARAM: u32 = 0x01;
pub const OP_GEM_NEW: u32 = 0x02;
pub const OP_GEM_CLOSE: u32 = 0x03;
pub const OP_BO_WRITE: u32 = 0x04;
pub const OP_BO_READ: u32 = 0x05;
pub const OP_SUBMIT: u32 = 0x06;
pub const OP_WAIT_FENCE: u32 = 0x07;
pub const OP_BLIT_2D: u32 = 0x10;
pub const OP_STAGE_SURFACE: u32 = 0x11;
pub const OP_MOTION_COMPOSIT: u32 = 0x12;

/// Compositor staging slots inside `services/gpu` private GPU DRAM (`0xf120_0000..0xf1ff_ffff`).
pub const STAGE_SLOTS: usize = 3;
pub const STAGE_HOME: u32 = 0;
pub const STAGE_APP: u32 = 1;
pub const STAGE_CLOSING: u32 = 2;

/// Source selector (`req.value` for `OP_STAGE_SURFACE`): `OPEN_SURF_PA[0/1]`.
pub const STAGE_SRC_OPEN0: u32 = 0;
pub const STAGE_SRC_OPEN1: u32 = 1;

/// VioletOS GPU diagnostic / benchmark stats (`OP_GET_PARAM`, disjoint from `MSM_PARAM_*`).
pub const VIOLET_PARAM_IRQ_COUNT: u32 = 0x100;
pub const VIOLET_PARAM_ERR_IRQ_COUNT: u32 = 0x101;
pub const VIOLET_PARAM_COMP_COUNT: u32 = 0x102;
pub const VIOLET_PARAM_STAGE_COUNT: u32 = 0x103;
pub const VIOLET_PARAM_COMP_US_LAST: u32 = 0x104;
pub const VIOLET_PARAM_COMP_US_MAX: u32 = 0x105;
pub const VIOLET_PARAM_CP_ERR: u32 = 0x106;
pub const VIOLET_PARAM_CP_IB1_REM: u32 = 0x107;

/// Validated target/source selectors for `OP_BLIT_2D` (callers never pass raw PAs).
pub const BLIT_OPEN_SURF0: u32 = 0;
pub const BLIT_OPEN_SURF1: u32 = 1;
pub const BLIT_SCANOUT: u32 = 2;
pub const BLIT_SCANOUT_1: u32 = 3;
pub const BLIT_SCANOUT_COPY: u32 = 4;

/// Maximum IB1 command buffers in a single SUBMIT call.
pub const MAX_SUBMIT_CMDS: usize = 16;

/// Maximum size of a single GEM BO (16 MiB so `mmap_offset = handle << 24` fits in u32).
pub const MAX_BO_BYTES: u32 = 16 * 1024 * 1024;

/// Stride of each `SUBMIT` command entry written into the shared window:
/// `[iova_lo: u32, iova_hi: u32, dwords: u32, cmd_type: u32]`.
pub const SUBMIT_CMD_BYTES: usize = 16;

/// Linux `uapi/drm/msm_drm.h` `MSM_PARAM_*` identifiers.
pub const MSM_PARAM_GPU_ID: u32 = 0x01;
pub const MSM_PARAM_GMEM_SIZE: u32 = 0x02;
pub const MSM_PARAM_CHIP_ID: u32 = 0x03;
pub const MSM_PARAM_MAX_FREQ: u32 = 0x04;
pub const MSM_PARAM_TIMESTAMP: u32 = 0x05;
pub const MSM_PARAM_GMEM_BASE: u32 = 0x06;
pub const MSM_PARAM_NR_RINGS: u32 = 0x07;
pub const MSM_PARAM_PP_PGTABLE: u32 = 0x08;
pub const MSM_PARAM_FAULTS: u32 = 0x09;
pub const MSM_PARAM_SUSPENDS: u32 = 0x0a;
pub const MSM_PARAM_SYSPROF: u32 = 0x0b;
pub const MSM_PARAM_COMM: u32 = 0x0c;
pub const MSM_PARAM_CMDLINE: u32 = 0x0d;
pub const MSM_PARAM_VA_START: u32 = 0x0e;
pub const MSM_PARAM_VA_SIZE: u32 = 0x0f;
pub const MSM_PARAM_HIGHEST_BANK_BIT: u32 = 0x10;
pub const MSM_PARAM_RAYTRACING: u32 = 0x11;
pub const MSM_PARAM_UBWC_SWIZZLE: u32 = 0x12;
pub const MSM_PARAM_MACROTILE_MODE: u32 = 0x13;

/// Maximum quads emitted into `COMP_VB_PA` per `OP_MOTION_COMPOSIT` frame.
pub const COMP_MAX_QUADS: u32 = 64;

/// Returns `true` iff fence `seqno` has already been submitted (`0` is always retired).
#[inline]
pub const fn fence_is_submitted(seqno: u32, submitted_max: u32) -> bool {
    seqno <= submitted_max
}

/// One foreground/closing window layer for `OP_MOTION_COMPOSIT`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MotionGpuLayer {
    pub rect_x: i32,
    pub rect_y: i32,
    pub rect_w: i32,
    pub rect_h: i32,
    pub tile_x: i32,
    pub tile_y: i32,
    pub tile_w: i32,
    pub tile_h: i32,
    pub corner: i32,
    pub cover: u32,
    pub plain: u32,
    pub face_keep: u32,
    pub tone: u32,
    pub ground: u32,
    pub fy0: i32,
    pub fy_end: i32,
    pub has_app: u8,
    pub in_place: u8,
    pub over: u8,
    pub clean_ground: u8,
    pub app_slot: u8,
    pub home_slot: u8,
    pub _pad: [u8; 2],
}

/// Complete motion frame compositing command written at offset 0 of `GPU_OPEN_WINDOW`
/// (`OP_MOTION_COMPOSIT` carries `dst_surf` in `req.key` and `flags` in `req.value`).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MotionGpuCmd {
    pub dst_surf: u32,
    pub clip_x0: i32,
    pub clip_y0: i32,
    pub clip_x1: i32,
    pub clip_y1: i32,
    pub home_slot: u32,
    pub zoom: u32,
    pub keep: u32,
    pub ground: u32,
    pub has_hole: u32,
    pub hole_x: i32,
    pub hole_y: i32,
    pub hole_w: i32,
    pub hole_h: i32,
    pub hole_ground: u32,
    pub layer_count: u32,
    pub layers: [MotionGpuLayer; 2],
}

const _: () = assert!(core::mem::size_of::<MotionGpuCmd>() <= WINDOW_BYTES);
const _: () = assert!(core::mem::align_of::<MotionGpuCmd>() == 4);
