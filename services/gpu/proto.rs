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

/// Structured 3D GPU ABI v1 opcodes (`client_id >= 1`; `0` rejected as `INVALID`).
pub const OP_3D_GET_CAPS: u32 = 0x20;
pub const OP_3D_CREATE_BUF: u32 = 0x21;
pub const OP_3D_UPLOAD_BUF: u32 = 0x22;
pub const OP_3D_CREATE_TEX: u32 = 0x23;
pub const OP_3D_UPLOAD_TEX: u32 = 0x24;
pub const OP_3D_CREATE_TARGET: u32 = 0x25;
pub const OP_3D_SUBMIT_PASS: u32 = 0x26;
pub const OP_3D_PRESENT_TARGET: u32 = 0x27;
pub const OP_3D_DESTROY_HANDLE: u32 = 0x28;
pub const OP_3D_DESTROY_CLIENT: u32 = 0x29;
pub const OP_3D_GET_STATS: u32 = 0x2a;
#[cfg(fogona_vulkan)]
pub const OP_VK_PLAY: u32 = 0x2b;
#[cfg(fogona_vulkan)]
pub const OP_VK_LOAD_PROGRAM: u32 = 0x2c;
/// Open Runtime only. Stage one approved P-256 point for the immediately
/// following load on this client and target. Never an application ioctl.
#[cfg(fogona_vulkan)]
pub const OP_VK_PAIR_KEY: u32 = 0x31;
#[cfg(fogona_vulkan)]
pub const OP_VK_MESH_DATA: u32 = 0x2d;
/// Collect a mesh draw submitted with `VK_PLAY_ASYNC` (Open Runtime only).
/// Key is the client, value the sequence. Never waits for the GPU: BUSY while it
/// runs, OK with (seq, sample) once retired, INVALID for any other sequence.
#[cfg(fogona_vulkan)]
pub const OP_VK_POLL: u32 = 0x2e;
/// `data[0]` of OP_VK_PLAY (pipeline 6): reply at the kick, not at retirement.
#[cfg(fogona_vulkan)]
pub const VK_PLAY_ASYNC: u8 = 1;
/// `arg` of an OK reply to OP_VK_PLAY: the draw is on the GPU, collect it later.
#[cfg(fogona_vulkan)]
pub const VK_IN_FLIGHT: u32 = 1;
/// `data[1]` of an asynchronous OP_VK_PLAY: 1 to 3 asks for the picture in that
/// screen surface (`vk_direct_top`). `arg` of the reply then says so, or
/// the picture went to the target as with 0.
#[cfg(fogona_vulkan)]
pub const VK_DIRECT: u32 = 2;
/// Copy such a picture from the surface (`arg`, 0 to 2) back to the target
/// (Open Runtime only): the surface is wanted for something else. Key is the
/// client, value the target. OK with the fence.
#[cfg(fogona_vulkan)]
pub const OP_VK_RECALL: u32 = 0x2f;
/// Such a picture was handed to Display (Open Runtime only): a frame of the
/// client in `key`, which no present tells the service of. No GPU work.
pub const OP_VK_SHOWN: u32 = 0x30;
/// The first row of the screen that such a picture covers, by its height: the
/// whole screen, or all below the band. None: it always goes to the target.
#[cfg(fogona_vulkan)]
pub const fn vk_direct_top(rows: u32) -> Option<u32> {
    match rows {
        MAX_3D_TARGET_H => Some(0),
        1528 => Some(72),
        _ => None,
    }
}

/// Compositor staging slots inside `services/gpu` private GPU DRAM (`0xf120_0000..0xf1ff_ffff`).
pub const STAGE_SLOTS: usize = 3;
pub const STAGE_HOME: u32 = 0;
pub const STAGE_APP: u32 = 1;
pub const STAGE_CLOSING: u32 = 2;

/// Source selector (`req.value` for `OP_STAGE_SURFACE`): `OPEN_SURF_PA[0..3]`.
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

// =============================================================================
// VioletOS 3D GPU ABI v1 (`/dev/violet/gpu` C-ABI + `OP_3D_*` IPC structures)
// =============================================================================

pub const GPU3D_ABI_VERSION: u32 = 1;
pub const PASS_MAGIC: u32 = 0x5633_4431; // "V3D1"

/// User-space `/dev/violet/gpu` ioctl magic `'V'` (`0x56`) & numbers `0x80..=0x89`.
pub const VIOLET_GPU_IOC_MAGIC: u32 = b'V' as u32;
pub const VIOLET_GPU_IOC_NR_GET_CAPS: u32 = 0x80;
pub const VIOLET_GPU_IOC_NR_CREATE_BUF: u32 = 0x81;
pub const VIOLET_GPU_IOC_NR_UPLOAD_BUF: u32 = 0x82;
pub const VIOLET_GPU_IOC_NR_CREATE_TEX: u32 = 0x83;
pub const VIOLET_GPU_IOC_NR_UPLOAD_TEX: u32 = 0x84;
pub const VIOLET_GPU_IOC_NR_CREATE_TARGET: u32 = 0x85;
pub const VIOLET_GPU_IOC_NR_SUBMIT_PASS: u32 = 0x86;
pub const VIOLET_GPU_IOC_NR_PRESENT: u32 = 0x87;
pub const VIOLET_GPU_IOC_NR_DESTROY: u32 = 0x88;
pub const VIOLET_GPU_IOC_NR_GET_STATS: u32 = 0x89;

/// The service brings the GPU back after so many failures in a row, and one more
/// for every `GPU_REGAIN_MS` that passes (gpu_recover.rs). They are everybody's.
pub const GPU_LIVES: u64 = 8;
pub const GPU_REGAIN_MS: u64 = 30_000;
/// The same for the failures of one app, over all its starts (ownership.rs).
/// Past them only that app gets no GPU, until the next is regained.
pub const APP_LIVES: u64 = 3;
pub const APP_REGAIN_MS: u64 = 60_000;
/// Two apps that fail as fast as they may do not use up the service's, and two
/// are left for failures that are no app's: a copy of the system's, a start of
/// the service after a fault of its own.
const _: () = assert!(2 * APP_LIVES + 2 <= GPU_LIVES && 2 * GPU_REGAIN_MS <= APP_REGAIN_MS);

/// Hard security & resource bounds enforced by `services/gpu` and Open Runtime.
pub const MAX_3D_CLIENTS: usize = 8;
pub const MAX_3D_HANDLES: usize = 128;
pub const MAX_3D_BUF_BYTES: u32 = 8 * 1024 * 1024;
pub const MAX_3D_TEX_DIM: u32 = 1024;
pub const MAX_3D_TARGET_W: u32 = 720;
pub const MAX_3D_TARGET_H: u32 = 1600;
pub const MAX_3D_DRAWS_PER_PASS: u32 = 512;
pub const MAX_3D_VERTS_PER_DRAW: u32 = 196_605;
pub const MAX_3D_PASS_STREAM: usize = WINDOW_BYTES;

/// `Gpu3dCaps.features` bits.
pub const GPU3D_FEAT_DEPTH: u32 = 1 << 0;
pub const GPU3D_FEAT_TEX2D: u32 = 1 << 1;
pub const GPU3D_FEAT_INDEXED: u32 = 1 << 2;
pub const GPU3D_FEAT_BLEND: u32 = 1 << 3;
pub const GPU3D_FEAT_A2D_SCALE_PRESENT: u32 = 1 << 4;
/// A 720 x 1600 picture of a signed program can go to the screen without a copy.
pub const GPU3D_FEAT_VK_FULL_DIRECT: u32 = 1 << 5;
pub const GPU3D_FEAT_ALL: u32 =
    GPU3D_FEAT_DEPTH | GPU3D_FEAT_TEX2D | GPU3D_FEAT_INDEXED | GPU3D_FEAT_BLEND | GPU3D_FEAT_A2D_SCALE_PRESENT;

/// Buffer usage flags (`Gpu3dCreateBuf.usage`).
pub const BUF_USAGE_VERTEX: u32 = 1 << 0;
pub const BUF_USAGE_INDEX: u32 = 1 << 1;
pub const BUF_USAGE_DYNAMIC: u32 = 1 << 2;
pub const BUF_USAGE_VALID_MASK: u32 = BUF_USAGE_VERTEX | BUF_USAGE_INDEX | BUF_USAGE_DYNAMIC;

/// Texture formats (`Gpu3dCreateTex.format`).
pub const TEX_FMT_RGBA8888: u32 = 0;

/// Render target flags (`Gpu3dCreateTarget.flags`).
pub const TARGET_FLAG_DEPTH: u32 = 1 << 0;
#[cfg(fogona_vulkan)]
pub const TARGET_FLAG_LINEAR: u32 = 1 << 1;
#[cfg(fogona_vulkan)]
pub const TARGET_FLAGS: u32 = TARGET_FLAG_DEPTH | TARGET_FLAG_LINEAR;
#[cfg(not(fogona_vulkan))]
pub const TARGET_FLAGS: u32 = TARGET_FLAG_DEPTH;

/// Pass clear flags (`PassHeader.clear_flags`).
pub const CLEAR_COLOR: u32 = 1 << 0;
pub const CLEAR_DEPTH: u32 = 1 << 1;

/// Built-in verified shader pipelines (`CmdPipeline.pipeline_id`).
pub const PIPE_LIT_MESH: u32 = 0;
pub const PIPE_UNLIT_COLOR: u32 = 1;
pub const PIPE_HUD_2D: u32 = 2;

/// Pipeline state flags (`CmdPipeline.state_flags`).
pub const STATE_DEPTH_TEST: u32 = 1 << 0;
pub const STATE_DEPTH_WRITE: u32 = 1 << 1;
pub const STATE_CULL_BACK: u32 = 1 << 2;
pub const STATE_CULL_FRONT: u32 = 1 << 3;
pub const STATE_BLEND_ALPHA: u32 = 1 << 4;
pub const STATE_BLEND_ADD: u32 = 1 << 5;
pub const STATE_DEPTH_LEQUAL: u32 = 1 << 6;

/// Texture sampler flags (`CmdBindTex.sampler_flags`).
pub const SAMPLER_LINEAR: u32 = 1 << 0;
pub const SAMPLER_REPEAT: u32 = 1 << 1;

/// Index buffer element type (`CmdBindIb.index_type`).
pub const INDEX_U16: u32 = 0;
pub const INDEX_U32: u32 = 1;

/// Pass command stream TLV tags (`CmdHeader.tag`).
pub const CMD_VIEWPORT: u16 = 1;
pub const CMD_SCISSOR: u16 = 2;
pub const CMD_PIPELINE: u16 = 3;
pub const CMD_UNIFORMS: u16 = 4;
pub const CMD_BIND_TEX: u16 = 5;
pub const CMD_BIND_VB: u16 = 6;
pub const CMD_BIND_IB: u16 = 7;
pub const CMD_DRAW: u16 = 8;
pub const CMD_DRAW_INDEXED: u16 = 9;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dCaps {
    pub abi_ver: u32,
    pub chip_id: u32,
    pub max_tex_dim: u32,
    pub max_buf_bytes: u32,
    pub pool_total_bytes: u32,
    pub max_draws_per_pass: u32,
    pub features: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dCreateBuf {
    pub size: u32,
    pub usage: u32,
    pub handle_out: u32,
    pub aligned_size_out: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dUploadBuf {
    pub handle: u32,
    pub dst_off: u32,
    pub len: u32,
    pub _pad: u32,
    pub src_ptr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dCreateTex {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub flags: u32,
    pub handle_out: u32,
    pub pitch_out: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dUploadTex {
    pub handle: u32,
    pub y: u32,
    pub rows: u32,
    pub src_stride: u32,
    pub src_ptr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dCreateTarget {
    pub width: u32,
    pub height: u32,
    pub flags: u32,
    pub handle_out: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dSubmitPass {
    pub target: u32,
    pub stream_len: u32,
    pub flags: u32,
    pub fence_out: u32,
    pub gpu_us_out: u32,
    pub _pad: u32,
    pub stream_ptr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dPresent {
    pub target: u32,
    pub y: u32,
    pub h: u32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dDestroy {
    pub handle: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dStats {
    pub passes: u64,
    pub draws: u64,
    pub resets: u32,
    pub faults: u32,
    pub last_us: u32,
    pub max_us: u32,
    pub pool_used: u32,
    pub pool_total: u32,
    pub _pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PassHeader {
    pub magic: u32,
    pub clear_flags: u32,
    pub clear_color: u32,
    pub clear_depth: f32,
    pub cmd_count: u32,
    pub _reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdHeader {
    pub tag: u16,
    pub size_bytes: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdViewport {
    pub hdr: CmdHeader,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdScissor {
    pub hdr: CmdHeader,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdPipeline {
    pub hdr: CmdHeader,
    pub pipeline_id: u32,
    pub state_flags: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Gpu3dUniforms {
    pub mvp: [[f32; 4]; 4],
    pub model: [[f32; 4]; 4],
    pub light_dir: [f32; 4],
    pub light_color: [f32; 4],
    pub ambient_color: [f32; 4],
    pub fog_color: [f32; 4],
    pub fog_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdUniforms {
    pub hdr: CmdHeader,
    pub u: Gpu3dUniforms,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdBindTex {
    pub hdr: CmdHeader,
    pub tex_handle: u32,
    pub sampler_flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdBindVb {
    pub hdr: CmdHeader,
    pub buf_handle: u32,
    pub offset_bytes: u32,
    pub stride_bytes: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdBindIb {
    pub hdr: CmdHeader,
    pub buf_handle: u32,
    pub offset_bytes: u32,
    pub index_type: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdDraw {
    pub hdr: CmdHeader,
    pub first_vertex: u32,
    pub vertex_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CmdDrawIndexed {
    pub hdr: CmdHeader,
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LitVertex {
    pub pos: [f32; 3],
    pub norm: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ColorVertex {
    pub pos: [f32; 3],
    pub _pad: f32,
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct HudVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Expected vertex stride in bytes for a given built-in pipeline ID.
#[inline]
pub const fn pipeline_stride(pipeline_id: u32) -> Option<u32> {
    match pipeline_id {
        PIPE_LIT_MESH => Some(core::mem::size_of::<LitVertex>() as u32),
        PIPE_UNLIT_COLOR => Some(core::mem::size_of::<ColorVertex>() as u32),
        PIPE_HUD_2D => Some(core::mem::size_of::<HudVertex>() as u32),
        _ => None,
    }
}

const _: () = assert!(core::mem::size_of::<Gpu3dCaps>() == 32);
const _: () = assert!(core::mem::size_of::<Gpu3dCreateBuf>() == 16);
const _: () = assert!(core::mem::size_of::<Gpu3dUploadBuf>() == 24);
const _: () = assert!(core::mem::size_of::<Gpu3dCreateTex>() == 24);
const _: () = assert!(core::mem::size_of::<Gpu3dUploadTex>() == 24);
const _: () = assert!(core::mem::size_of::<Gpu3dCreateTarget>() == 16);
const _: () = assert!(core::mem::size_of::<Gpu3dSubmitPass>() == 32);
const _: () = assert!(core::mem::size_of::<Gpu3dPresent>() == 16);
const _: () = assert!(core::mem::size_of::<Gpu3dDestroy>() == 8);
const _: () = assert!(core::mem::size_of::<Gpu3dStats>() == 48);
const _: () = assert!(core::mem::size_of::<PassHeader>() == 32);
const _: () = assert!(core::mem::size_of::<CmdHeader>() == 4);
const _: () = assert!(core::mem::size_of::<CmdViewport>() == 20);
const _: () = assert!(core::mem::size_of::<CmdScissor>() == 20);
const _: () = assert!(core::mem::size_of::<CmdPipeline>() == 16);
const _: () = assert!(core::mem::size_of::<Gpu3dUniforms>() == 208);
const _: () = assert!(core::mem::size_of::<CmdUniforms>() == 212);
const _: () = assert!(core::mem::size_of::<CmdBindTex>() == 12);
const _: () = assert!(core::mem::size_of::<CmdBindVb>() == 16);
const _: () = assert!(core::mem::size_of::<CmdBindIb>() == 16);
const _: () = assert!(core::mem::size_of::<CmdDraw>() == 12);
const _: () = assert!(core::mem::size_of::<CmdDrawIndexed>() == 16);
const _: () = assert!(core::mem::size_of::<LitVertex>() == 48);
const _: () = assert!(core::mem::size_of::<ColorVertex>() == 32);
const _: () = assert!(core::mem::size_of::<HudVertex>() == 32);
