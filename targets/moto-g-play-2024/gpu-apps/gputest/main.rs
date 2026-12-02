//! Live spinning 3D smooth-shaded RGB triangle rendered on Adreno 610 through
//! the standard Linux `drm/msm` ABI (`/dev/dri/renderD128`) and presented to
//! `/dev/violet/screen`.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::Instant;

const W: usize = 720;
const H: usize = 1600;
const PIXELS: usize = W * H;
const RT_BYTES: usize = (PIXELS * 4 + 4095) & !4095;

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_SHARED: i32 = 1;
const O_NONBLOCK: i32 = 0o4000;
const CLOCK_MONOTONIC: i32 = 1;

const SCREEN_IOC_GET_INFO: u64 = 0x5601;

// Linux _IOC(dir, type, nr, size): dir=3 (RW), 1 (W), 2 (R); type='d'=0x64.
const fn ioc(dir: u64, ty: u64, nr: u64, size: u64) -> u64 {
    (dir << 30) | (size << 16) | (ty << 8) | nr
}
const DRM_IOCTL_VERSION: u64 = ioc(3, b'd' as u64, 0x00, 64);
const DRM_IOCTL_GEM_CLOSE: u64 = ioc(1, b'd' as u64, 0x09, 8);
const DRM_IOCTL_MSM_GET_PARAM: u64 = ioc(3, b'd' as u64, 0x40, 16);
const DRM_IOCTL_MSM_GEM_NEW: u64 = ioc(3, b'd' as u64, 0x42, 16);
const DRM_IOCTL_MSM_GEM_INFO: u64 = ioc(3, b'd' as u64, 0x43, 16);
const DRM_IOCTL_MSM_GEM_CPU_PREP: u64 = ioc(1, b'd' as u64, 0x44, 24);
const DRM_IOCTL_MSM_GEM_CPU_FINI: u64 = ioc(1, b'd' as u64, 0x45, 4);
const DRM_IOCTL_MSM_GEM_SUBMIT: u64 = ioc(3, b'd' as u64, 0x46, 40);
const DRM_IOCTL_MSM_WAIT_FENCE: u64 = ioc(1, b'd' as u64, 0x47, 32);
const DRM_IOCTL_MSM_SUBMITQUEUE_NEW: u64 = ioc(3, b'd' as u64, 0x4a, 16);

const MSM_PIPE_3D0: u32 = 1;
const MSM_PARAM_GPU_ID: u32 = 0x01;
const MSM_PARAM_GMEM_SIZE: u32 = 0x02;
const MSM_PARAM_CHIP_ID: u32 = 0x03;
const MSM_PARAM_MAX_FREQ: u32 = 0x04;
const MSM_PARAM_TIMESTAMP: u32 = 0x05;

const MSM_INFO_GET_OFFSET: u32 = 0;
const MSM_INFO_GET_IOVA: u32 = 1;

const MSM_PREP_READ: u32 = 0x01;
const MSM_SUBMIT_BO_READ: u32 = 0x0001;
const MSM_SUBMIT_BO_WRITE: u32 = 0x0002;
const MSM_SUBMIT_CMD_BUF: u32 = 0x0001;

// PM4 Type-4 / Type-7 opcodes & A610 registers (verified in loader/gpu.c).
const CP_WAIT_FOR_IDLE: u32 = 0x26;
const CP_DRAW_INDX_OFFSET: u32 = 0x38;
const CP_BLIT: u32 = 0x2c;
const CP_SET_DRAW_STATE: u32 = 0x43;
const CP_EVENT_WRITE: u32 = 0x46;
const CP_SET_AMBLE: u32 = 0x55;
const CP_SET_MARKER: u32 = 0x65;
const CP_SET_MODE: u32 = 0x63;
const CP_SET_VISIBILITY_OVERRIDE: u32 = 0x64;
const CP_LOAD_STATE6_GEOM: u32 = 0x32;
const CP_LOAD_STATE6_FRAG: u32 = 0x34;
const CP_SKIP_IB2_ENABLE_GLOBAL: u32 = 0x1d;
const CP_SKIP_IB2_ENABLE_LOCAL: u32 = 0x23;

const A6XX_GRAS_A2D_BLT_CNTL: u32 = 0x08400;
const A6XX_RB_A2D_BLT_CNTL: u32 = 0x08c00;
const A6XX_RB_A2D_DEST_BUFFER_INFO: u32 = 0x08c1c;
const A6XX_RB_A2D_CLEAR_COLOR_DW0: u32 = 0x08c2c;
const A6XX_RB_CCU_CNTL: u32 = 0x08e07;
const A6XX_SP_A2D_OUTPUT_INFO: u32 = 0x0ab40;

#[repr(C)]
#[derive(Default)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
#[derive(Default)]
struct DrmVersion {
    version_major: i32,
    version_minor: i32,
    version_patchlevel: i32,
    _pad: u32,
    name_len: u64,
    name: u64,
    date_len: u64,
    date: u64,
    desc_len: u64,
    desc: u64,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmParam {
    pipe: u32,
    param: u32,
    value: u64,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmGemNew {
    size: u64,
    flags: u32,
    handle: u32,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmGemInfo {
    handle: u32,
    info: u32,
    value: u64,
}

#[repr(C)]
#[derive(Default)]
struct DrmGemClose {
    handle: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmGemCpuPrep {
    handle: u32,
    op: u32,
    timeout: Timespec,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmGemCpuFini {
    handle: u32,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmGemSubmitBo {
    flags: u32,
    handle: u32,
    presumed: u64,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmGemSubmitCmd {
    cmd_type: u32,
    submit_idx: u32,
    submit_offset: u32,
    size: u32,
    pad: u32,
    nr_relocs: u32,
    relocs: u64,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmGemSubmit {
    flags: u32,
    fence: u32,
    nr_bos: u32,
    nr_cmds: u32,
    bos: u64,
    cmds: u64,
    fence_fd: i32,
    queueid: u32,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmWaitFence {
    fence: u32,
    flags: u32,
    timeout: Timespec,
    queueid: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct DrmMsmSubmitqueue {
    flags: u32,
    prio: u32,
    id: u32,
    pad: u32,
}

extern "C" {
    fn ioctl(fd: i32, req: u64, ...) -> i32;
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn clock_gettime(clk_id: i32, tp: *mut Timespec) -> i32;
}

const fn pm4_parity(v: u32) -> u32 {
    (v.count_ones() ^ 1) & 1
}

const fn pkt4(reg: u32, cnt: u32) -> u32 {
    (4u32 << 28)
        | (pm4_parity(reg) << 27)
        | ((reg & 0x3ffff) << 8)
        | (pm4_parity(cnt) << 7)
        | (cnt & 0x7f)
}

const fn pkt7(op: u32, cnt: u32) -> u32 {
    (7u32 << 28)
        | (pm4_parity(op) << 23)
        | ((op & 0x7f) << 16)
        | (pm4_parity(cnt) << 15)
        | (cnt & 0x7fff)
}

fn emit_zeros(ib: &mut Vec<u32>, reg: u32, cnt: u32) {
    ib.push(pkt4(reg, cnt));
    for _ in 0..cnt {
        ib.push(0);
    }
}

fn monotonic_plus_secs(secs: i64) -> Timespec {
    let mut ts = Timespec::default();
    unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec += secs;
    ts
}

struct Bo {
    handle: u32,
    iova: u64,
    size: usize,
    ptr: *mut u8,
}

impl Bo {
    fn alloc(fd: i32, size: usize) -> Self {
        let mut req = DrmMsmGemNew { size: size as u64, flags: 0, handle: 0 };
        let r = unsafe { ioctl(fd, DRM_IOCTL_MSM_GEM_NEW, &mut req) };
        assert_eq!(r, 0, "DRM_IOCTL_MSM_GEM_NEW({}) failed", size);

        let mut info_iova = DrmMsmGemInfo { handle: req.handle, info: MSM_INFO_GET_IOVA, value: 0 };
        assert_eq!(unsafe { ioctl(fd, DRM_IOCTL_MSM_GEM_INFO, &mut info_iova) }, 0);

        let mut info_off = DrmMsmGemInfo { handle: req.handle, info: MSM_INFO_GET_OFFSET, value: 0 };
        assert_eq!(unsafe { ioctl(fd, DRM_IOCTL_MSM_GEM_INFO, &mut info_off) }, 0);

        let ptr = unsafe {
            mmap(std::ptr::null_mut(), size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, info_off.value as i64)
        };
        assert!(!ptr.is_null() && (ptr as isize) != -1, "mmap GEM BO failed");

        Self { handle: req.handle, iova: info_iova.value, size, ptr }
    }
}

/// Build the complete A610 IB1 command stream: A2D clear -> 3D sysmem RGB triangle draw.
fn build_ib1(vs_iova: u32, fs_iova: u32, vb_iova: u32, ccu_ts_iova: u32, rt_iova: u32) -> Vec<u32> {
    let mut ib = Vec::with_capacity(512);

    // 1. A2D clear RT to dark slate 0xFF14151A.
    ib.push(pkt7(CP_SET_MODE, 1));
    ib.push(0);
    ib.push(pkt7(CP_SET_MARKER, 1));
    ib.push(12); // RM6_BLIT2DSCALE
    ib.push(pkt7(CP_WAIT_FOR_IDLE, 0));
    ib.push(pkt4(A6XX_RB_CCU_CNTL, 1));
    ib.push(0x0100_0001);

    ib.push(pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7));
    ib.push(0x00f0_3080); // solid_color=1, fmt=0x30, mask=0xf
    ib.push(0);
    ib.push((W - 1) as u32);
    ib.push(0);
    ib.push((H - 1) as u32);
    ib.push(0);
    ib.push((((H - 1) as u32) << 16) | ((W - 1) as u32));

    ib.push(pkt4(A6XX_RB_A2D_BLT_CNTL, 2));
    ib.push(0x00f0_3080);
    ib.push(0);
    ib.push(pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1));
    ib.push(0x0000_f180);
    ib.push(pkt4(A6XX_RB_A2D_CLEAR_COLOR_DW0, 4));
    ib.push(0x14);
    ib.push(0x15);
    ib.push(0x1a);
    ib.push(0xff);
    ib.push(pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4));
    ib.push(0x0000_0430);
    ib.push(rt_iova);
    ib.push(0);
    ib.push(((W * 4) >> 6) as u32);
    ib.push(pkt7(CP_BLIT, 1));
    ib.push(3); // BLIT_OP_SCALE
    ib.push(pkt7(CP_EVENT_WRITE, 4));
    ib.push(0x1d); // PC_CCU_FLUSH_COLOR_TS
    ib.push(ccu_ts_iova);
    ib.push(0);
    ib.push(1);
    ib.push(pkt7(CP_WAIT_FOR_IDLE, 0));

    // 2. A610 3D sysmem direct-render state (byte-exact with verified Phase B1).
    ib.push(pkt7(CP_SET_MARKER, 1));
    ib.push(1); // RM6_DIRECT_RENDER, USES_GMEM=0
    ib.push(pkt7(CP_WAIT_FOR_IDLE, 0));
    ib.push(pkt4(0x0bb08, 1)); // SP_UPDATE_CNTL
    ib.push(0x000f_ffff);
    ib.push(pkt7(CP_WAIT_FOR_IDLE, 0));
    ib.push(pkt4(A6XX_RB_CCU_CNTL, 1));
    ib.push(0x0100_0001);

    ib.push(pkt7(CP_SET_DRAW_STATE, 3));
    ib.push(0x0004_0000); // DISABLE_ALL_GROUPS
    ib.push(0);
    ib.push(0);
    for amble_type in 0u32..3 {
        ib.push(pkt7(CP_SET_AMBLE, 3));
        ib.push(0);
        ib.push(0);
        ib.push(amble_type << 20);
    }
    ib.push(pkt7(CP_SKIP_IB2_ENABLE_GLOBAL, 1));
    ib.push(0);
    ib.push(pkt7(CP_SKIP_IB2_ENABLE_LOCAL, 1));
    ib.push(1);
    ib.push(pkt7(CP_SET_VISIBILITY_OVERRIDE, 1));
    ib.push(1);

    // Static non-context regs + WFI.
    emit_zeros(&mut ib, 0x08600, 1);
    emit_zeros(&mut ib, 0x09600, 1);
    emit_zeros(&mut ib, 0x09602, 1);
    emit_zeros(&mut ib, 0x09e72, 1);
    emit_zeros(&mut ib, 0x0ae00, 1);
    emit_zeros(&mut ib, 0x0ae03, 2);
    ib.push(pkt4(0x0ae0f, 1)); ib.push(0x3f);
    emit_zeros(&mut ib, 0x0b600, 1);
    ib.push(pkt4(0x0b605, 1)); ib.push(0x44);
    ib.push(pkt4(0x0be00, 2)); ib.push(0x80); ib.push(0);
    emit_zeros(&mut ib, 0x0be04, 1);
    ib.push(pkt7(CP_WAIT_FOR_IDLE, 0));

    // Zero depth / stencil / LRZ / flags / unused shader stages.
    emit_zeros(&mut ib, 0x08094, 1);
    emit_zeros(&mut ib, 0x08098, 1);
    emit_zeros(&mut ib, 0x08872, 6);
    emit_zeros(&mut ib, 0x08880, 7);
    emit_zeros(&mut ib, 0x088d5, 1);
    emit_zeros(&mut ib, 0x08900, 6);
    emit_zeros(&mut ib, 0x08100, 2);
    emit_zeros(&mut ib, 0x08103, 5);
    emit_zeros(&mut ib, 0x08109, 2);

    emit_zeros(&mut ib, 0x0a83b, 1);
    emit_zeros(&mut ib, 0x0a863, 1);
    emit_zeros(&mut ib, 0x0a894, 1);
    emit_zeros(&mut ib, 0x0a9bb, 1);
    emit_zeros(&mut ib, 0x0b801, 3);
    emit_zeros(&mut ib, 0x0a801, 1);
    emit_zeros(&mut ib, 0x0a81e, 4);
    emit_zeros(&mut ib, 0x0a825, 1);
    emit_zeros(&mut ib, 0x0a981, 1);
    emit_zeros(&mut ib, 0x0a985, 4);
    emit_zeros(&mut ib, 0x0a9a8, 2);
    ib.push(pkt4(0x0ab00, 1)); ib.push(0x5);
    emit_zeros(&mut ib, 0x0ab20, 1);
    emit_zeros(&mut ib, 0x0b982, 1);
    emit_zeros(&mut ib, 0x0bb11, 1);
    emit_zeros(&mut ib, 0x0b180, 4);
    ib.push(pkt4(0x0b300, 4));
    ib.push(0); ib.push(0x4); ib.push(0); ib.push(0);
    ib.push(pkt4(0x0b309, 1)); ib.push(0xa2);

    // Vertex Shader state.
    ib.push(pkt4(0x0a800, 1)); ib.push(0x0010_0100);
    ib.push(pkt4(0x0a802, 2)); ib.push(0x2); ib.push(0x0f00_0f04);
    ib.push(pkt4(0x0a813, 1)); ib.push(0x0400);
    ib.push(pkt4(0x0a81b, 3)); ib.push(0); ib.push(vs_iova); ib.push(0);
    ib.push(pkt4(0x0a823, 2)); ib.push(0x100); ib.push(0x1);
    ib.push(pkt4(0x0b800, 1)); ib.push(0x100);

    // Fragment Shader state.
    ib.push(pkt4(0x0a980, 1)); ib.push(0x8140_0100);
    ib.push(pkt4(0x0a982, 3)); ib.push(0); ib.push(fs_iova); ib.push(0);
    ib.push(pkt4(0x0a989, 6));
    ib.push(0); ib.push(0); ib.push(0xf); ib.push(0xfcfc_fc00); ib.push(0x1); ib.push(0x4);
    ib.push(pkt4(0x0a996, 1)); ib.push(0x30);
    ib.push(pkt4(0x0a99e, 1)); ib.push(0);
    ib.push(pkt4(0x0ab04, 2)); ib.push(0x100); ib.push(0x1);
    ib.push(pkt4(0x0b980, 1)); ib.push(0x2);
    ib.push(pkt4(0x0b983, 4));
    ib.push(0xfcfc_fcfc); ib.push(0xfcfc_fc00); ib.push(0xfcfc_fcfc); ib.push(0xfcfc_fcfc);
    ib.push(pkt4(0x0bb10, 1)); ib.push(0x100);

    // Preload VS & FS into SP instruction cache (1 unit = 128 B each).
    ib.push(pkt7(CP_LOAD_STATE6_GEOM, 3));
    ib.push(0x0062_0000); ib.push(vs_iova); ib.push(0);
    ib.push(pkt7(CP_LOAD_STATE6_FRAG, 3));
    ib.push(0x0072_0000); ib.push(fs_iova); ib.push(0);

    // VFD (Vertex Buffer 0: 3 verts x 32 B = 96 B).
    ib.push(pkt4(0x0a000, 10));
    ib.push(0x0000_0202);
    ib.push(0xfcfc_fcfc); ib.push(0xfcfc_fcfc); ib.push(0xfcfc_fcfc);
    ib.push(0xfcfc_fcfc); ib.push(0xfcfc_fcfc);
    ib.push(0); ib.push(0); ib.push(0); ib.push(0x3);
    ib.push(pkt4(0x0a00e, 6));
    ib.push(0); ib.push(0); ib.push(vb_iova); ib.push(0); ib.push(96); ib.push(32);
    for vb in 1u32..32 {
        emit_zeros(&mut ib, 0x0a010 + vb * 4, 4);
    }
    ib.push(pkt4(0x0a090, 4));
    ib.push(0x8820_0000); ib.push(0); ib.push(0x8820_0200); ib.push(0);
    ib.push(pkt4(0x0a0d0, 2));
    ib.push(0x0f); ib.push(0x4f);

    // VPC & PC.
    ib.push(pkt4(0x09101, 1)); ib.push(0x00ff_ff00);
    ib.push(pkt4(0x09104, 1)); ib.push(0x00ff_ffff);
    emit_zeros(&mut ib, 0x09107, 2);
    emit_zeros(&mut ib, 0x09200, 16);
    emit_zeros(&mut ib, 0x09210, 2);
    ib.push(pkt4(0x09212, 4));
    ib.push(0xffff_fff0); ib.push(0xffff_ffff); ib.push(0xffff_ffff); ib.push(0xffff_ffff);
    emit_zeros(&mut ib, 0x09236, 1);
    emit_zeros(&mut ib, 0x09300, 1);
    ib.push(pkt4(0x09301, 7));
    ib.push(0x00ff_0408); ib.push(0); ib.push(0); ib.push(0xff01_ff04);
    ib.push(0); ib.push(0); ib.push(0);
    ib.push(pkt4(0x09311, 1)); ib.push(0x00ff_ff00);
    ib.push(pkt4(0x09314, 1)); ib.push(0x00ff_ffff);
    emit_zeros(&mut ib, 0x09806, 1);
    emit_zeros(&mut ib, 0x09808, 1);
    emit_zeros(&mut ib, 0x0980a, 1);
    emit_zeros(&mut ib, 0x09980, 2);
    ib.push(pkt4(0x09b00, 5));
    ib.push(0); ib.push(0x8); ib.push(0); ib.push(0); ib.push(0);
    emit_zeros(&mut ib, 0x09b06, 2);

    // GRAS Viewport (720x1600) + Scissors.
    emit_zeros(&mut ib, 0x08000, 2);
    ib.push(pkt4(0x08005, 2)); ib.push(1); ib.push(0);
    ib.push(pkt4(0x08010, 6));
    ib.push(360.0f32.to_bits());
    ib.push(360.0f32.to_bits());
    ib.push(800.0f32.to_bits());
    ib.push(800.0f32.to_bits());
    ib.push(0.0f32.to_bits());
    ib.push(1.0f32.to_bits());
    ib.push(pkt4(0x08070, 2)); ib.push(0.0f32.to_bits()); ib.push(1.0f32.to_bits());
    emit_zeros(&mut ib, 0x08090, 1);
    emit_zeros(&mut ib, 0x08099, 1);
    emit_zeros(&mut ib, 0x0809b, 1);
    ib.push(pkt4(0x080a0, 4));
    ib.push(0x2); ib.push(0x00c0_0000); ib.push(0); ib.push(0x4);
    emit_zeros(&mut ib, 0x080af, 1);
    let br = (((H - 1) as u32) << 16) | ((W - 1) as u32);
    ib.push(pkt4(0x080b0, 2)); ib.push(0); ib.push(br);
    ib.push(pkt4(0x080d0, 2)); ib.push(0); ib.push(br);
    ib.push(pkt4(0x080f0, 2)); ib.push(0); ib.push(br);
    ib.push(pkt4(0x08110, 1)); ib.push(0x2);

    // RB + MRT0 (720x1600 BGRA8888 @ rt_iova).
    ib.push(pkt4(0x08800, 4));
    ib.push(0x00c0_0000); ib.push(0x10); ib.push(0); ib.push(0x4);
    ib.push(pkt4(0x08809, 9));
    ib.push(0x0401); ib.push(0); ib.push(0); ib.push(1); ib.push(0xf);
    ib.push(0); ib.push(0); ib.push(0); ib.push(0x10);
    emit_zeros(&mut ib, 0x08818, 7);
    ib.push(pkt4(0x08864, 2)); ib.push(0); ib.push(0xffff_0000);
    emit_zeros(&mut ib, 0x08870, 2);
    emit_zeros(&mut ib, 0x08890, 1);
    emit_zeros(&mut ib, 0x08898, 1);
    emit_zeros(&mut ib, 0x088f0, 1);
    ib.push(pkt4(0x08820, 8));
    ib.push(0x0780);
    ib.push(0);
    ib.push(0x2030); // FMT6_8_8_8_8_UNORM | WXYZ
    ib.push(((W * 4) >> 6) as u32);
    ib.push(((PIXELS * 4) >> 6) as u32);
    ib.push(rt_iova);
    ib.push(0);
    ib.push(0);

    // Draw 3-vertex RGB triangle!
    ib.push(pkt7(CP_DRAW_INDX_OFFSET, 3));
    ib.push(0x84); // DI_PT_TRILIST | AUTO_INDEX
    ib.push(1);
    ib.push(3);

    ib
}

fn write_triangle_vb(dst: *mut u8, theta: f32) {
    // Aspect-corrected equilateral triangle rotating around screen center (360, 800).
    let rx = 0.78f32;
    let ry = rx * (W as f32 / H as f32);
    let colors: [[f32; 4]; 3] = [
        [1.0, 0.0, 0.0, 1.0], // Red
        [0.0, 1.0, 0.0, 1.0], // Green
        [0.0, 0.0, 1.0, 1.0], // Blue
    ];
    let mut words = [0u32; 24];
    for v in 0..3 {
        let a = theta + (v as f32) * (2.0 * core::f32::consts::PI / 3.0) - core::f32::consts::FRAC_PI_2;
        let x = rx * a.cos();
        let y = ry * a.sin();
        let o = v * 8;
        words[o] = x.to_bits();
        words[o + 1] = y.to_bits();
        words[o + 2] = 0.0f32.to_bits();
        words[o + 3] = 1.0f32.to_bits();
        words[o + 4] = colors[v][0].to_bits();
        words[o + 5] = colors[v][1].to_bits();
        words[o + 6] = colors[v][2].to_bits();
        words[o + 7] = colors[v][3].to_bits();
    }
    unsafe {
        std::ptr::copy_nonoverlapping(words.as_ptr() as *const u8, dst, 96);
    }
}

fn present(screen: &mut std::fs::File, buffer: u32) {
    let rect: [u32; 6] = [0, 0, W as u32, H as u32, buffer, 0];
    let mut bytes = [0u8; 24];
    for (k, w) in rect.iter().enumerate() {
        bytes[k * 4..k * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    let _ = screen.write_all(&bytes);
}

fn main() {
    let gpu = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/dri/renderD128")
        .expect("gputest: failed to open /dev/dri/renderD128");
    let gfd = gpu.as_raw_fd();

    // 1. DRM_IOCTL_VERSION
    let mut name_buf = [0u8; 16];
    let mut date_buf = [0u8; 16];
    let mut desc_buf = [0u8; 32];
    let mut ver = DrmVersion {
        name_len: name_buf.len() as u64,
        name: name_buf.as_mut_ptr() as u64,
        date_len: date_buf.len() as u64,
        date: date_buf.as_mut_ptr() as u64,
        desc_len: desc_buf.len() as u64,
        desc: desc_buf.as_mut_ptr() as u64,
        ..Default::default()
    };
    assert_eq!(unsafe { ioctl(gfd, DRM_IOCTL_VERSION, &mut ver) }, 0);
    let drv = std::str::from_utf8(&name_buf[..(ver.name_len as usize).min(name_buf.len())]).unwrap_or("?");
    println!("gputest: drm driver='{}' v{}.{}.{}", drv, ver.version_major, ver.version_minor, ver.version_patchlevel);

    // 2. DRM_IOCTL_MSM_GET_PARAM
    let get_param = |p: u32| -> u64 {
        let mut req = DrmMsmParam { pipe: MSM_PIPE_3D0, param: p, value: 0 };
        assert_eq!(unsafe { ioctl(gfd, DRM_IOCTL_MSM_GET_PARAM, &mut req) }, 0);
        req.value
    };
    let chip_id = get_param(MSM_PARAM_CHIP_ID);
    let gpu_id = get_param(MSM_PARAM_GPU_ID);
    let gmem_sz = get_param(MSM_PARAM_GMEM_SIZE);
    let max_freq = get_param(MSM_PARAM_MAX_FREQ);
    let ts0 = get_param(MSM_PARAM_TIMESTAMP);
    println!(
        "gputest: chip_id={:#x} gpu_id={} gmem={} KiB max_freq={} MHz ts={:#x}",
        chip_id, gpu_id, gmem_sz / 1024, max_freq / 1_000_000, ts0
    );
    assert_eq!(chip_id, 0x0601_0001, "expected Adreno 610 chip_id 0x06010001");

    // 3. Submitqueue
    let mut sq = DrmMsmSubmitqueue { flags: 0, prio: 0, id: 0, pad: 0 };
    assert_eq!(unsafe { ioctl(gfd, DRM_IOCTL_MSM_SUBMITQUEUE_NEW, &mut sq) }, 0);

    // 4. Open /dev/violet/screen + double-buffer mmap
    let mut screen = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/violet/screen")
        .expect("gputest: failed to open /dev/violet/screen");
    let mut sinfo = [0u32; 6];
    assert_eq!(unsafe { ioctl(screen.as_raw_fd(), SCREEN_IOC_GET_INFO, sinfo.as_mut_ptr()) }, 0);
    let buf_bytes = sinfo[5] as usize;
    let fb_ptr = unsafe {
        mmap(std::ptr::null_mut(), buf_bytes * 2, PROT_READ | PROT_WRITE, MAP_SHARED, screen.as_raw_fd(), 0)
    };
    assert!(!fb_ptr.is_null() && (fb_ptr as isize) != -1, "mmap /dev/violet/screen failed");

    let mut events = OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open("/dev/violet/events")
        .ok();

    // 5. Allocate & mmap GEM BOs (shader_vb_bo, ib1_bo, rt_bo).
    let shader_vb_bo = Bo::alloc(gfd, 4096);
    let ib1_bo = Bo::alloc(gfd, 16384);
    let rt_bo = Bo::alloc(gfd, RT_BYTES);
    println!(
        "gputest: BOs shader_vb={:#x} ib1={:#x} rt={:#x} ({} KiB)",
        shader_vb_bo.iova, ib1_bo.iova, rt_bo.iova, RT_BYTES / 1024
    );

    // Populate verified Phase B1 IR3 VS (+0x000) & FS (+0x080), zero-padded to 128 B each.
    let ir3_vs: [u32; 8] = [0x0000_0000, 0x0300_0000, 0, 0, 0, 0, 0, 0];
    let ir3_fs: [u32; 16] = [
        0x0000_2000, 0x4730_8b04, // (rpt3)bary.f (ei)r1.x, (r)0, r0.x
        0x0000_0000, 0x0000_0500, // (rpt5)nop
        0x0000_0000, 0x0300_0000, // end
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    unsafe {
        std::ptr::write_bytes(shader_vb_bo.ptr, 0, 512);
        std::ptr::copy_nonoverlapping(ir3_vs.as_ptr() as *const u8, shader_vb_bo.ptr, ir3_vs.len() * 4);
        std::ptr::copy_nonoverlapping(ir3_fs.as_ptr() as *const u8, shader_vb_bo.ptr.add(0x80), ir3_fs.len() * 4);
    }

    // Build reusable IB1 command stream once.
    let ib_words = build_ib1(
        shader_vb_bo.iova as u32,
        (shader_vb_bo.iova + 0x80) as u32,
        (shader_vb_bo.iova + 0x100) as u32,
        (shader_vb_bo.iova + 0x200) as u32,
        rt_bo.iova as u32,
    );
    let ib_bytes = ib_words.len() * 4;
    assert!(ib_bytes <= ib1_bo.size);
    unsafe {
        std::ptr::copy_nonoverlapping(ib_words.as_ptr() as *const u8, ib1_bo.ptr, ib_bytes);
    }

    let submit_bos = [
        DrmMsmGemSubmitBo { flags: MSM_SUBMIT_BO_READ, handle: shader_vb_bo.handle, presumed: shader_vb_bo.iova },
        DrmMsmGemSubmitBo { flags: MSM_SUBMIT_BO_READ, handle: ib1_bo.handle, presumed: ib1_bo.iova },
        DrmMsmGemSubmitBo { flags: MSM_SUBMIT_BO_WRITE, handle: rt_bo.handle, presumed: rt_bo.iova },
    ];
    let submit_cmds = [DrmMsmGemSubmitCmd {
        cmd_type: MSM_SUBMIT_CMD_BUF,
        submit_idx: 1,
        submit_offset: 0,
        size: ib_bytes as u32,
        pad: 0,
        nr_relocs: 0,
        relocs: 0,
    }];

    // 6. Live spinning 3D render loop!
    let mut theta: f32 = 0.0;
    let mut frame: u64 = 0;
    let mut window_t0 = Instant::now();
    let mut window_frames: u64 = 0;
    let mut window_gpu_us: u64 = 0;

    loop {
        let f_t0 = Instant::now();
        write_triangle_vb(unsafe { shader_vb_bo.ptr.add(0x100) }, theta);

        let mut fini = DrmMsmGemCpuFini { handle: shader_vb_bo.handle };
        let _ = unsafe { ioctl(gfd, DRM_IOCTL_MSM_GEM_CPU_FINI, &mut fini) };

        let mut submit = DrmMsmGemSubmit {
            flags: MSM_PIPE_3D0,
            fence: 0,
            nr_bos: submit_bos.len() as u32,
            nr_cmds: submit_cmds.len() as u32,
            bos: submit_bos.as_ptr() as u64,
            cmds: submit_cmds.as_ptr() as u64,
            fence_fd: -1,
            queueid: sq.id,
        };
        let gpu_t0 = Instant::now();
        assert_eq!(unsafe { ioctl(gfd, DRM_IOCTL_MSM_GEM_SUBMIT, &mut submit) }, 0, "GEM_SUBMIT failed");

        let mut wf = DrmMsmWaitFence {
            fence: submit.fence,
            flags: 0,
            timeout: monotonic_plus_secs(2),
            queueid: sq.id,
            pad: 0,
        };
        assert_eq!(unsafe { ioctl(gfd, DRM_IOCTL_MSM_WAIT_FENCE, &mut wf) }, 0, "WAIT_FENCE failed");
        let gpu_us = gpu_t0.elapsed().as_micros() as u64;

        let mut prep = DrmMsmGemCpuPrep {
            handle: rt_bo.handle,
            op: MSM_PREP_READ,
            timeout: monotonic_plus_secs(2),
        };
        assert_eq!(unsafe { ioctl(gfd, DRM_IOCTL_MSM_GEM_CPU_PREP, &mut prep) }, 0, "GEM_CPU_PREP failed");

        let buf_idx = (frame & 1) as u32;
        unsafe {
            let dst = fb_ptr.add((buf_idx as usize) * buf_bytes);
            std::ptr::copy_nonoverlapping(rt_bo.ptr, dst, PIXELS * 4);
        }
        present(&mut screen, buf_idx);

        let center_px = unsafe { *(rt_bo.ptr as *const u32).add(800 * W + 360) };
        let bg_px = unsafe { *(rt_bo.ptr as *const u32).add(10 * W + 10) };

        window_frames += 1;
        window_gpu_us += gpu_us;

        if frame == 0 || frame == 1 || frame == 10 || window_frames >= 30 {
            let elapsed_s = window_t0.elapsed().as_secs_f64().max(0.000_001);
            let fps = (window_frames as f64) / elapsed_s;
            let avg_gpu_us = window_gpu_us / window_frames;
            let frame_ms = f_t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "gputest: frame={} fence={} gpu_us={} frame_ms={:.1} fps={:.1} center={:#010x} bg={:#010x}",
                frame, submit.fence, avg_gpu_us, frame_ms, fps, center_px, bg_px
            );
            if window_frames >= 30 {
                window_t0 = Instant::now();
                window_frames = 0;
                window_gpu_us = 0;
            }
        }

        // Poll touch/lifecycle events non-blocking.
        if let Some(ev) = events.as_mut() {
            let mut raw = [0u8; 24];
            while ev.read_exact(&mut raw).is_ok() {
                let kind = u16::from_le_bytes([raw[8], raw[9]]);
                let y = i32::from_le_bytes(raw[16..20].try_into().unwrap());
                if kind == 1 && y < 160 {
                    if let Ok(mut sys) = OpenOptions::new().read(true).write(true).open("/dev/violet/sys") {
                        let _ = sys.write_all(b"home\n");
                    }
                }
            }
        }

        frame += 1;
        theta += 0.045;
        if theta >= 2.0 * core::f32::consts::PI {
            theta -= 2.0 * core::f32::consts::PI;
        }
    }

    #[allow(unreachable_code)]
    {
        for h in [rt_bo.handle, ib1_bo.handle, shader_vb_bo.handle] {
            let mut c = DrmGemClose { handle: h, pad: 0 };
            let _ = unsafe { ioctl(gfd, DRM_IOCTL_GEM_CLOSE, &mut c) };
        }
    }
}
