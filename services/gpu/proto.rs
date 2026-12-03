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
