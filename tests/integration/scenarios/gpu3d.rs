//! Host integration tests for the hardened structured 3D GPU ABI
//! (`/dev/violet/gpu`), Sentinel lockdown of raw `/dev/dri/renderD128`,
//! per-app handle isolation, trusted-UI top-72-row protection, and clean
//! handle reclamation on fd close and process exit.
//!
//! Runs the shipped `runtime/open/gpu.rs`, `system/sentinel/decide.rs`,
//! `runtime/open/policy.rs`, `runtime/open/manifest.rs`, and
//! `system/compositor/server.rs` (Display) in memory against a fake `gpu::Link`
//! implementing the canonical `services/gpu/proto.rs` v1 wire protocol.

use crate::open::gpu::{self, proto};
use crate::protocol::{Message, BUSY, DENIED, EXECUTE, INVALID, OK, SCREEN_SHOW};
use crate::world::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Standard Linux `_IOC(dir, type, nr, size)` encoding (matches C `<sys/ioctl.h>`).
const fn ioc(dir: u32, ty: u32, nr: u32, size: u32) -> u32 {
    (dir << 30) | (size << 16) | (ty << 8) | nr
}
const IOC_W: u32 = 1;
const IOC_R: u32 = 2;
const IOC_RW: u32 = 3;

const VIOLET_GPU_IOC_GET_CAPS: u32 =
    ioc(IOC_R, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_GET_CAPS, 32);
const VIOLET_GPU_IOC_CREATE_BUF: u32 =
    ioc(IOC_RW, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_CREATE_BUF, 16);
const VIOLET_GPU_IOC_UPLOAD_BUF: u32 =
    ioc(IOC_W, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_UPLOAD_BUF, 24);
const VIOLET_GPU_IOC_CREATE_TEX: u32 =
    ioc(IOC_RW, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_CREATE_TEX, 24);
const VIOLET_GPU_IOC_UPLOAD_TEX: u32 =
    ioc(IOC_W, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_UPLOAD_TEX, 24);
const VIOLET_GPU_IOC_CREATE_TARGET: u32 =
    ioc(IOC_RW, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_CREATE_TARGET, 16);
const VIOLET_GPU_IOC_SUBMIT_PASS: u32 =
    ioc(IOC_RW, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_SUBMIT_PASS, 32);
const VIOLET_GPU_IOC_PRESENT: u32 =
    ioc(IOC_W, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_PRESENT, 16);
const VIOLET_GPU_IOC_DESTROY: u32 =
    ioc(IOC_W, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_DESTROY, 8);
const VIOLET_GPU_IOC_GET_STATS: u32 =
    ioc(IOC_R, proto::VIOLET_GPU_IOC_MAGIC, proto::VIOLET_GPU_IOC_NR_GET_STATS, 48);

/// Legacy raw drm/msm ioctls that MUST be denied to open apps.
const DRM_IOCTL_VERSION: u32 = ioc(IOC_RW, b'd' as u32, 0x00, 64);
const DRM_IOCTL_MSM_GEM_NEW: u32 = ioc(IOC_RW, b'd' as u32, 0x42, 16);
const DRM_IOCTL_MSM_GEM_SUBMIT: u32 = ioc(IOC_RW, b'd' as u32, 0x46, 32);
const DRM_IOCTL_VIOLET_PRESENT: u32 = ioc(IOC_W, b'd' as u32, 0x7f, 16);

fn as_bytes<T: Copy>(v: &T) -> &[u8] {
    unsafe { core::slice::from_raw_parts((v as *const T) as *const u8, core::mem::size_of::<T>()) }
}

fn from_bytes<T: Copy + Default>(b: &[u8]) -> T {
    assert_eq!(b.len(), core::mem::size_of::<T>());
    let mut out = T::default();
    unsafe {
        core::ptr::copy_nonoverlapping(b.as_ptr(), (&mut out as *mut T) as *mut u8, b.len());
    }
    out
}

#[derive(Clone)]
enum FakeResource {
    Buf {
        owner: u32,
        usage: u32,
        bytes: Vec<u8>,
        last_fence: u32,
    },
    Tex {
        owner: u32,
        width: u32,
        height: u32,
        pitch: u32,
        bytes: Vec<u8>,
        last_fence: u32,
    },
    Target {
        owner: u32,
        width: u32,
        height: u32,
        has_depth: bool,
        pool_bytes: u32,
        fill_color: u32,
        last_fence: u32,
    },
}

impl FakeResource {
    fn owner(&self) -> u32 {
        match self {
            FakeResource::Buf { owner, .. }
            | FakeResource::Tex { owner, .. }
            | FakeResource::Target { owner, .. } => *owner,
        }
    }
    fn pool_bytes(&self) -> u32 {
        match self {
            FakeResource::Buf { bytes, .. } => bytes.len() as u32,
            FakeResource::Tex { pitch, height, .. } => pitch * height,
            FakeResource::Target { pool_bytes, .. } => *pool_bytes,
        }
    }
    fn last_fence(&self) -> u32 {
        match self {
            FakeResource::Buf { last_fence, .. }
            | FakeResource::Tex { last_fence, .. }
            | FakeResource::Target { last_fence, .. } => *last_fence,
        }
    }
}

struct FakeGpuState {
    pool_total: u32,
    pool_used: u32,
    next_handle: u32,
    next_fence: u32,
    completed_fence: u32,
    handles: BTreeMap<u32, FakeResource>,
    stats: proto::Gpu3dStats,
    upload_buf_ipcs: u32,
    upload_tex_ipcs: u32,
    submit_pass_ipcs: u32,
    present_ipcs: u32,
    destroyed_clients: Vec<u32>,
    destroy_error: Option<u32>,
    fence_waits_before_free: u32,
    last_present_rect: Option<(u32, u32, u32, u32)>,
}

impl FakeGpuState {
    fn new() -> Self {
        let pool_total = 20 * 1024 * 1024;
        Self {
            pool_total,
            pool_used: 0,
            next_handle: 1,
            next_fence: 1,
            completed_fence: 0,
            handles: BTreeMap::new(),
            stats: proto::Gpu3dStats {
                pool_total,
                ..Default::default()
            },
            upload_buf_ipcs: 0,
            upload_tex_ipcs: 0,
            submit_pass_ipcs: 0,
            present_ipcs: 0,
            destroyed_clients: Vec::new(),
            destroy_error: None,
            fence_waits_before_free: 0,
            last_present_rect: None,
        }
    }

    fn wait_in_flight(&mut self, fence: u32) {
        if fence > self.completed_fence {
            self.completed_fence = fence;
            self.fence_waits_before_free += 1;
        }
    }

    fn alloc_pool(&mut self, bytes: u32) -> bool {
        if self.handles.len() >= proto::MAX_3D_HANDLES {
            return false;
        }
        if self.pool_used.saturating_add(bytes) > self.pool_total {
            return false;
        }
        self.pool_used += bytes;
        self.stats.pool_used = self.pool_used;
        true
    }

    fn free_pool(&mut self, bytes: u32) {
        self.pool_used = self.pool_used.saturating_sub(bytes);
        self.stats.pool_used = self.pool_used;
    }

    fn alloc_handle(&mut self) -> u32 {
        let h = self.next_handle;
        self.next_handle += 1;
        h
    }
}

struct FakeGpuLink {
    state: Rc<RefCell<FakeGpuState>>,
    window: Vec<u8>,
    wrote_rect: Option<(u32, u32, u32, u32)>,
}

impl FakeGpuLink {
    fn install() -> Rc<RefCell<FakeGpuState>> {
        let state = Rc::new(RefCell::new(FakeGpuState::new()));
        let link = FakeGpuLink {
            state: state.clone(),
            window: vec![0u8; proto::WINDOW_BYTES],
            wrote_rect: None,
        };
        assert!(gpu::host::set(Box::new(link)), "fake GPU probed active");
        state
    }
}

impl gpu::Link for FakeGpuLink {
    fn probe(&mut self) -> bool {
        true
    }

    fn window(&mut self) -> &mut [u8] {
        &mut self.window
    }

    fn target_gpu(&mut self, _y0: u32, _y1: u32) -> Option<usize> {
        Some(0)
    }

    fn wrote(&mut self, x0: u32, y0: u32, x1: u32, y1: u32) {
        self.wrote_rect = Some((x0, y0, x1, y1));
        self.state.borrow_mut().last_present_rect = Some((x0, y0, x1, y1));
    }

    fn show_gpu(&mut self) -> Option<u32> {
        let (x0, y0, x1, y1) = self.wrote_rect.take()?;
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, x0 | (y0 << 16));
        m.arg = x1 | (y1 << 16);
        m.data[0] = 0;
        m.data[1] = 1; // gpu_dma = true
        let r = crate::open::trusted_ui::call(m);
        (r.op == OK).then_some(r.arg)
    }

    fn call(&mut self, req: Message) -> Message {
        let mut st = self.state.borrow_mut();
        match req.op {
            proto::OP_GET_PARAM => match req.key {
                proto::MSM_PARAM_CHIP_ID => Message::new(OK, 0, 0x0601_0001),
                _ => Message::error(INVALID),
            },
            // Raw PM4 is permanently locked down by default.
            proto::OP_SUBMIT => Message::error(DENIED),
            proto::OP_3D_GET_CAPS => {
                let caps = proto::Gpu3dCaps {
                    abi_ver: proto::GPU3D_ABI_VERSION,
                    chip_id: 0x0601_0001,
                    max_tex_dim: proto::MAX_3D_TEX_DIM,
                    max_buf_bytes: proto::MAX_3D_BUF_BYTES,
                    pool_total_bytes: st.pool_total,
                    max_draws_per_pass: proto::MAX_3D_DRAWS_PER_PASS,
                    features: proto::GPU3D_FEAT_ALL,
                    _pad: 0,
                };
                self.window[..32].copy_from_slice(as_bytes(&caps));
                Message::new(OK, 0, 0)
            }
            proto::OP_3D_CREATE_BUF => {
                let client = req.key;
                let size = req.value;
                let usage = req.arg;
                if client == 0 || size == 0 || size > proto::MAX_3D_BUF_BYTES || (usage & !proto::BUF_USAGE_VALID_MASK) != 0 {
                    return Message::error(INVALID);
                }
                let aligned = (size + 4095) & !4095;
                if !st.alloc_pool(aligned) {
                    return Message::error(BUSY);
                }
                let handle = st.alloc_handle();
                st.handles.insert(
                    handle,
                    FakeResource::Buf {
                        owner: client,
                        usage,
                        bytes: vec![0u8; aligned as usize],
                        last_fence: 0,
                    },
                );
                Message::new(OK, handle, aligned)
            }
            proto::OP_3D_UPLOAD_BUF => {
                let client = req.key;
                let handle = req.value;
                let dst_off = req.arg as usize;
                let len = u32::from_le_bytes(req.data[0..4].try_into().unwrap()) as usize;
                if client == 0 || len == 0 || len > proto::WINDOW_BYTES {
                    return Message::error(INVALID);
                }
                let Some(res) = st.handles.get_mut(&handle) else {
                    return Message::error(INVALID);
                };
                if res.owner() != client {
                    return Message::error(DENIED);
                }
                let FakeResource::Buf { bytes, .. } = res else {
                    return Message::error(INVALID);
                };
                if dst_off.checked_add(len).map_or(true, |end| end > bytes.len()) {
                    return Message::error(INVALID);
                }
                bytes[dst_off..dst_off + len].copy_from_slice(&self.window[..len]);
                st.upload_buf_ipcs += 1;
                Message::new(OK, handle, len as u32)
            }
            proto::OP_3D_CREATE_TEX => {
                let client = req.key;
                let w = req.value >> 16;
                let h = req.value & 0xffff;
                if client == 0 || w == 0 || h == 0 || w > proto::MAX_3D_TEX_DIM || h > proto::MAX_3D_TEX_DIM {
                    return Message::error(INVALID);
                }
                let pitch = (w * 4 + 63) & !63;
                let pool_bytes = pitch * h;
                if !st.alloc_pool(pool_bytes) {
                    return Message::error(BUSY);
                }
                let handle = st.alloc_handle();
                st.handles.insert(
                    handle,
                    FakeResource::Tex {
                        owner: client,
                        width: w,
                        height: h,
                        pitch,
                        bytes: vec![0u8; pool_bytes as usize],
                        last_fence: 0,
                    },
                );
                Message::new(OK, handle, pitch)
            }
            proto::OP_3D_UPLOAD_TEX => {
                let client = req.key;
                let handle = req.value;
                let y0 = req.arg >> 16;
                let rows = req.arg & 0xffff;
                let len = u32::from_le_bytes(req.data[0..4].try_into().unwrap()) as usize;
                if client == 0 || rows == 0 || len > proto::WINDOW_BYTES {
                    return Message::error(INVALID);
                }
                let Some(res) = st.handles.get_mut(&handle) else {
                    return Message::error(INVALID);
                };
                if res.owner() != client {
                    return Message::error(DENIED);
                }
                let FakeResource::Tex { width, height, pitch, bytes, .. } = res else {
                    return Message::error(INVALID);
                };
                let row_bytes = (*width as usize) * 4;
                if y0 + rows > *height || len != (rows as usize) * row_bytes {
                    return Message::error(INVALID);
                }
                for r in 0..rows as usize {
                    let src = r * row_bytes;
                    let dst = (y0 as usize + r) * (*pitch as usize);
                    bytes[dst..dst + row_bytes].copy_from_slice(&self.window[src..src + row_bytes]);
                }
                st.upload_tex_ipcs += 1;
                Message::new(OK, handle, rows)
            }
            proto::OP_3D_CREATE_TARGET => {
                let client = req.key;
                let w = req.value >> 16;
                let h = req.value & 0xffff;
                let flags = req.arg;
                if client == 0
                    || w == 0
                    || h == 0
                    || w > proto::MAX_3D_TARGET_W
                    || h > proto::MAX_3D_TARGET_H
                    || (flags & !proto::TARGET_FLAG_DEPTH) != 0
                {
                    return Message::error(INVALID);
                }
                let color_bytes = ((w * 4 + 63) & !63) * h;
                let has_depth = (flags & proto::TARGET_FLAG_DEPTH) != 0;
                let depth_bytes = if has_depth { color_bytes } else { 0 };
                let pool_bytes = color_bytes + depth_bytes;
                if !st.alloc_pool(pool_bytes) {
                    return Message::error(BUSY);
                }
                let handle = st.alloc_handle();
                st.handles.insert(
                    handle,
                    FakeResource::Target {
                        owner: client,
                        width: w,
                        height: h,
                        has_depth,
                        pool_bytes,
                        fill_color: 0,
                        last_fence: 0,
                    },
                );
                Message::new(OK, handle, 0)
            }
            proto::OP_3D_SUBMIT_PASS => {
                let client = req.key;
                let target_handle = req.value;
                let stream_len = req.arg as usize;
                if client == 0 || stream_len < 32 || stream_len > proto::WINDOW_BYTES || (stream_len & 3) != 0 {
                    return Message::error(INVALID);
                }
                match st.handles.get(&target_handle) {
                    None => return Message::error(INVALID),
                    Some(res) if res.owner() != client => return Message::error(DENIED),
                    Some(FakeResource::Target { .. }) => {}
                    Some(_) => return Message::error(INVALID),
                }
                let hdr: proto::PassHeader = from_bytes(&self.window[..32]);
                if hdr.magic != proto::PASS_MAGIC {
                    return Message::error(INVALID);
                }
                let mut pos = 32usize;
                let mut draws = 0u32;
                let mut bound_pipe: Option<u32> = None;
                let mut bound_vb: Option<(u32, u32, u32)> = None;
                let mut bound_ib: Option<(u32, u32, u32)> = None;
                let mut touched: Vec<u32> = vec![target_handle];

                for _ in 0..hdr.cmd_count {
                    if pos + 4 > stream_len {
                        return Message::error(INVALID);
                    }
                    let ch: proto::CmdHeader = from_bytes(&self.window[pos..pos + 4]);
                    let sz = ch.size_bytes as usize;
                    if sz < 4 || (sz & 3) != 0 || pos + sz > stream_len {
                        return Message::error(INVALID);
                    }
                    let slice = &self.window[pos..pos + sz];
                    match ch.tag {
                        proto::CMD_VIEWPORT if sz == 20 => {}
                        proto::CMD_SCISSOR if sz == 20 => {}
                        proto::CMD_PIPELINE if sz == 16 => {
                            let c: proto::CmdPipeline = from_bytes(slice);
                            if proto::pipeline_stride(c.pipeline_id).is_none() {
                                return Message::error(INVALID);
                            }
                            bound_pipe = Some(c.pipeline_id);
                        }
                        proto::CMD_UNIFORMS if sz == 212 => {}
                        proto::CMD_BIND_TEX if sz == 12 => {
                            let c: proto::CmdBindTex = from_bytes(slice);
                            if c.tex_handle != 0 {
                                match st.handles.get(&c.tex_handle) {
                                    None => return Message::error(INVALID),
                                    Some(r) if r.owner() != client => return Message::error(DENIED),
                                    Some(FakeResource::Tex { .. }) => touched.push(c.tex_handle),
                                    Some(_) => return Message::error(INVALID),
                                }
                            }
                        }
                        proto::CMD_BIND_VB if sz == 16 => {
                            let c: proto::CmdBindVb = from_bytes(slice);
                            match st.handles.get(&c.buf_handle) {
                                None => return Message::error(INVALID),
                                Some(r) if r.owner() != client => return Message::error(DENIED),
                                Some(FakeResource::Buf { bytes, .. }) => {
                                    if c.offset_bytes as usize > bytes.len() {
                                        return Message::error(INVALID);
                                    }
                                    bound_vb = Some((c.buf_handle, c.offset_bytes, c.stride_bytes));
                                    touched.push(c.buf_handle);
                                }
                                Some(_) => return Message::error(INVALID),
                            }
                        }
                        proto::CMD_BIND_IB if sz == 16 => {
                            let c: proto::CmdBindIb = from_bytes(slice);
                            if c.index_type > proto::INDEX_U32 {
                                return Message::error(INVALID);
                            }
                            match st.handles.get(&c.buf_handle) {
                                None => return Message::error(INVALID),
                                Some(r) if r.owner() != client => return Message::error(DENIED),
                                Some(FakeResource::Buf { bytes, .. }) => {
                                    if c.offset_bytes as usize > bytes.len() {
                                        return Message::error(INVALID);
                                    }
                                    bound_ib = Some((c.buf_handle, c.offset_bytes, c.index_type));
                                    touched.push(c.buf_handle);
                                }
                                Some(_) => return Message::error(INVALID),
                            }
                        }
                        proto::CMD_DRAW if sz == 12 => {
                            let c: proto::CmdDraw = from_bytes(slice);
                            let Some(pipe) = bound_pipe else { return Message::error(INVALID) };
                            let Some(expected_stride) = proto::pipeline_stride(pipe) else {
                                return Message::error(INVALID);
                            };
                            let Some((vb_h, vb_off, vb_stride)) = bound_vb else {
                                return Message::error(INVALID);
                            };
                            if vb_stride != expected_stride
                                || c.vertex_count < 3
                                || c.vertex_count % 3 != 0
                                || c.vertex_count > proto::MAX_3D_VERTS_PER_DRAW
                            {
                                return Message::error(INVALID);
                            }
                            let Some(FakeResource::Buf { bytes, .. }) = st.handles.get(&vb_h) else {
                                return Message::error(INVALID);
                            };
                            let needed = (vb_off as u64)
                                + (c.first_vertex as u64 + c.vertex_count as u64) * (vb_stride as u64);
                            if needed > bytes.len() as u64 {
                                return Message::error(INVALID);
                            }
                            draws += 1;
                            if draws > proto::MAX_3D_DRAWS_PER_PASS {
                                return Message::error(INVALID);
                            }
                        }
                        proto::CMD_DRAW_INDEXED if sz == 16 => {
                            let c: proto::CmdDrawIndexed = from_bytes(slice);
                            let Some(pipe) = bound_pipe else { return Message::error(INVALID) };
                            let Some(expected_stride) = proto::pipeline_stride(pipe) else {
                                return Message::error(INVALID);
                            };
                            let Some((_, _, vb_stride)) = bound_vb else {
                                return Message::error(INVALID);
                            };
                            let Some((ib_h, ib_off, idx_ty)) = bound_ib else {
                                return Message::error(INVALID);
                            };
                            if vb_stride != expected_stride
                                || c.index_count < 3
                                || c.index_count % 3 != 0
                                || c.index_count > proto::MAX_3D_VERTS_PER_DRAW
                            {
                                return Message::error(INVALID);
                            }
                            let elem = if idx_ty == proto::INDEX_U16 { 2u64 } else { 4u64 };
                            let Some(FakeResource::Buf { bytes, .. }) = st.handles.get(&ib_h) else {
                                return Message::error(INVALID);
                            };
                            let needed = (ib_off as u64) + (c.first_index as u64 + c.index_count as u64) * elem;
                            if needed > bytes.len() as u64 {
                                return Message::error(INVALID);
                            }
                            draws += 1;
                            if draws > proto::MAX_3D_DRAWS_PER_PASS {
                                return Message::error(INVALID);
                            }
                        }
                        _ => return Message::error(INVALID),
                    }
                    pos += sz;
                }
                if pos != stream_len {
                    return Message::error(INVALID);
                }

                let fence = st.next_fence;
                st.next_fence += 1;
                if let Some(FakeResource::Target { fill_color, last_fence, .. }) = st.handles.get_mut(&target_handle) {
                    if (hdr.clear_flags & proto::CLEAR_COLOR) != 0 {
                        *fill_color = hdr.clear_color;
                    }
                    *last_fence = fence;
                }
                for h in touched {
                    if let Some(r) = st.handles.get_mut(&h) {
                        match r {
                            FakeResource::Buf { last_fence, .. }
                            | FakeResource::Tex { last_fence, .. }
                            | FakeResource::Target { last_fence, .. } => *last_fence = fence,
                        }
                    }
                }
                let gpu_us = 1250 + draws * 80;
                st.submit_pass_ipcs += 1;
                st.stats.passes += 1;
                st.stats.draws += u64::from(draws);
                st.stats.last_us = gpu_us;
                st.stats.max_us = st.stats.max_us.max(gpu_us);
                Message::new(OK, fence, gpu_us)
            }
            proto::OP_3D_PRESENT_TARGET => {
                let client = req.key;
                let target_handle = req.value;
                let surf_idx = req.arg;
                let y0 = u32::from_le_bytes(req.data[0..4].try_into().unwrap());
                let h = u32::from_le_bytes(req.data[4..8].try_into().unwrap());
                if client == 0 || surf_idx > 1 || y0 >= 1600 || h == 0 || y0 + h > 1600 {
                    return Message::error(INVALID);
                }
                let fill = match st.handles.get(&target_handle) {
                    None => return Message::error(INVALID),
                    Some(r) if r.owner() != client => return Message::error(DENIED),
                    Some(FakeResource::Target { fill_color, .. }) => *fill_color,
                    Some(_) => return Message::error(INVALID),
                };
                // Simulate A2D zero-copy blit from Target BO -> OPEN_SURFACE[surf_idx].
                crate::display::with(|_, b| {
                    let start = (y0 as usize) * crate::kernel::WIDTH;
                    let end = ((y0 + h) as usize) * crate::kernel::WIDTH;
                    b.surface[start..end].fill(fill);
                });
                let fence = st.next_fence;
                st.next_fence += 1;
                st.completed_fence = fence;
                st.present_ipcs += 1;
                Message::new(OK, fence, 0)
            }
            proto::OP_3D_DESTROY_HANDLE => {
                let client = req.key;
                let handle = req.value;
                if client == 0 || handle == 0 {
                    return Message::error(INVALID);
                }
                match st.handles.get(&handle) {
                    None => return Message::error(INVALID),
                    Some(r) if r.owner() != client => return Message::error(DENIED),
                    Some(_) => {}
                }
                let res = st.handles.remove(&handle).unwrap();
                st.wait_in_flight(res.last_fence());
                st.free_pool(res.pool_bytes());
                Message::new(OK, 0, 0)
            }
            proto::OP_3D_DESTROY_CLIENT => {
                if let Some(error)=st.destroy_error{return Message::error(error)}
                let client = req.key;
                if client == 0 {
                    return Message::error(INVALID);
                }
                let owned: Vec<u32> = st
                    .handles
                    .iter()
                    .filter_map(|(&h, r)| (r.owner() == client).then_some(h))
                    .collect();
                let mut max_fence = 0u32;
                let mut freed = 0u32;
                for h in owned {
                    if let Some(res) = st.handles.remove(&h) {
                        max_fence = max_fence.max(res.last_fence());
                        freed += res.pool_bytes();
                    }
                }
                st.wait_in_flight(max_fence);
                st.free_pool(freed);
                st.destroyed_clients.push(client);
                Message::new(OK, 0, 0)
            }
            proto::OP_3D_GET_STATS => {
                self.window[..48].copy_from_slice(as_bytes(&st.stats));
                Message::new(OK, 0, 0)
            }
            _ => Message::error(INVALID),
        }
    }
}

/// Helper: issue a typed ioctl by writing `req` into app memory, running `ioctl`,
/// and reading the updated struct back.
fn ioctl_struct<T: Copy + Default>(app: &mut AppHandle<'_>, fd: i32, cmd: u32, req: &T) -> Result<T, i32> {
    let va = app.sp() - 0x400; // writable stack slot inside scratch page
    app.write_mem(va, as_bytes(req));
    app.ioctl(fd, cmd, va)?;
    let out = app.read_mem(va, core::mem::size_of::<T>());
    Ok(from_bytes(&out))
}

fn push_cmd<T: Copy>(stream: &mut Vec<u8>, cmd: &T) {
    stream.extend_from_slice(as_bytes(cmd));
}

fn build_sample_pass(clear_color: u32, vb: u32, ib: u32, tex: u32, hud_vb: u32) -> Vec<u8> {
    let mut s = Vec::new();
    let hdr = proto::PassHeader {
        magic: proto::PASS_MAGIC,
        clear_flags: proto::CLEAR_COLOR | proto::CLEAR_DEPTH,
        clear_color,
        clear_depth: 1.0,
        cmd_count: 11,
        _reserved: [0; 3],
    };
    push_cmd(&mut s, &hdr);
    push_cmd(&mut s, &proto::CmdViewport {
        hdr: proto::CmdHeader { tag: proto::CMD_VIEWPORT, size_bytes: 20 },
        x: 0,
        y: 0,
        w: 720,
        h: 1600,
    });
    push_cmd(&mut s, &proto::CmdScissor {
        hdr: proto::CmdHeader { tag: proto::CMD_SCISSOR, size_bytes: 20 },
        x: 0,
        y: 0,
        w: 720,
        h: 1600,
    });
    push_cmd(&mut s, &proto::CmdPipeline {
        hdr: proto::CmdHeader { tag: proto::CMD_PIPELINE, size_bytes: 16 },
        pipeline_id: proto::PIPE_LIT_MESH,
        state_flags: proto::STATE_DEPTH_TEST | proto::STATE_DEPTH_WRITE | proto::STATE_CULL_BACK,
        _pad: 0,
    });
    push_cmd(&mut s, &proto::CmdUniforms {
        hdr: proto::CmdHeader { tag: proto::CMD_UNIFORMS, size_bytes: 212 },
        u: proto::Gpu3dUniforms::default(),
    });
    push_cmd(&mut s, &proto::CmdBindTex {
        hdr: proto::CmdHeader { tag: proto::CMD_BIND_TEX, size_bytes: 12 },
        tex_handle: tex,
        sampler_flags: proto::SAMPLER_LINEAR | proto::SAMPLER_REPEAT,
    });
    push_cmd(&mut s, &proto::CmdBindVb {
        hdr: proto::CmdHeader { tag: proto::CMD_BIND_VB, size_bytes: 16 },
        buf_handle: vb,
        offset_bytes: 0,
        stride_bytes: core::mem::size_of::<proto::LitVertex>() as u32,
    });
    push_cmd(&mut s, &proto::CmdBindIb {
        hdr: proto::CmdHeader { tag: proto::CMD_BIND_IB, size_bytes: 16 },
        buf_handle: ib,
        offset_bytes: 0,
        index_type: proto::INDEX_U16,
    });
    push_cmd(&mut s, &proto::CmdDraw {
        hdr: proto::CmdHeader { tag: proto::CMD_DRAW, size_bytes: 12 },
        first_vertex: 0,
        vertex_count: 6,
    });
    push_cmd(&mut s, &proto::CmdDrawIndexed {
        hdr: proto::CmdHeader { tag: proto::CMD_DRAW_INDEXED, size_bytes: 16 },
        first_index: 0,
        index_count: 6,
        base_vertex: 0,
    });
    push_cmd(&mut s, &proto::CmdPipeline {
        hdr: proto::CmdHeader { tag: proto::CMD_PIPELINE, size_bytes: 16 },
        pipeline_id: proto::PIPE_HUD_2D,
        state_flags: proto::STATE_BLEND_ALPHA,
        _pad: 0,
    });
    push_cmd(&mut s, &proto::CmdBindVb {
        hdr: proto::CmdHeader { tag: proto::CMD_BIND_VB, size_bytes: 16 },
        buf_handle: hud_vb,
        offset_bytes: 0,
        stride_bytes: core::mem::size_of::<proto::HudVertex>() as u32,
    });
    // Patch cmd_count to include the HUD draw.
    push_cmd(&mut s, &proto::CmdDraw {
        hdr: proto::CmdHeader { tag: proto::CMD_DRAW, size_bytes: 12 },
        first_vertex: 0,
        vertex_count: 3,
    });
    s[16..20].copy_from_slice(&12u32.to_le_bytes());
    s
}

#[test]
fn raw_dri_and_pm4_rejected_structured_gpu_allowed() {
    let mut w = World::boot(Image::new().app("game", ""));
    w.install("untrusted", "");
    let game = w.open_app("game");
    let untrusted = w.open_app("untrusted");

    // Before a GPU service is present, /dev/violet/gpu returns ENOENT (clean fallback).
    assert_eq!(w.app(untrusted).open("/dev/violet/gpu", O_RDWR), Err(ENOENT));
    assert_eq!(w.app(untrusted).stat("/dev/violet/gpu"), Err(ENOENT));

    // Install fake GPU service.
    let _gpu = FakeGpuLink::install();

    // Raw /dev/dri/renderD128 and /dev/dri are denied by Sentinel policy for ALL apps
    // (both O_RDONLY and O_RDWR, both untrusted installed and built-in image apps).
    for app in [untrusted, game] {
        assert_eq!(w.app(app).open("/dev/dri/renderD128", O_RDWR), Err(EACCES));
        assert_eq!(w.app(app).open("/dev/dri/renderD128", O_RDONLY), Err(EACCES));
        assert_eq!(w.app(app).open("/dev/dri", O_RDONLY), Err(EACCES));
        assert_eq!(w.app(app).stat("/dev/dri/renderD128"), Err(EACCES));
    }

    // Hardened /dev/violet/gpu opens cleanly with zero special manifest caps.
    assert_eq!(w.app(untrusted).stat("/dev/violet/gpu"), Ok(0));
    let fd = w.app(untrusted).open("/dev/violet/gpu", O_RDWR).expect("/dev/violet/gpu opens");

    // Raw drm/msm PM4 ioctls (magic 'd') are explicitly rejected with EACCES.
    let scratch = w.app(untrusted).sp() - 0x400;
    for raw_cmd in [
        DRM_IOCTL_VERSION,
        DRM_IOCTL_MSM_GEM_NEW,
        DRM_IOCTL_MSM_GEM_SUBMIT,
        DRM_IOCTL_VIOLET_PRESENT,
    ] {
        assert_eq!(w.app(untrusted).ioctl(fd, raw_cmd, scratch), Err(EACCES), "cmd {raw_cmd:#x}");
    }

    // Unknown ioctl magic or nr returns ENOTTY.
    assert_eq!(w.app(untrusted).ioctl(fd, ioc(IOC_R, b'X' as u32, 0x01, 4), scratch), Err(ENOTTY));
    assert_eq!(w.app(untrusted).ioctl(fd, ioc(IOC_R, proto::VIOLET_GPU_IOC_MAGIC, 0x99, 4), scratch), Err(ENOTTY));

    // mmap on /dev/violet/gpu is refused with ENODEV (no GEM Shm allocation).
    assert_eq!(w.app(untrusted).mmap(0, 4096, 3, 1, fd), Err(ENODEV));
}

#[test]
fn structured_3d_pass_roundtrip_and_chunked_uploads() {
    let mut w = World::boot(Image::new());
    w.install("arena3d", "");
    let gpu = FakeGpuLink::install();
    let app = w.open_app("arena3d");
    let fd = w.app(app).open("/dev/violet/gpu", O_RDWR).unwrap();

    // 1. Query capabilities.
    let caps = ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_GET_CAPS, &proto::Gpu3dCaps::default()).unwrap();
    assert_eq!(caps.abi_ver, proto::GPU3D_ABI_VERSION);
    assert_eq!(caps.chip_id, 0x0601_0001);
    assert_eq!(caps.max_tex_dim, proto::MAX_3D_TEX_DIM);
    assert_eq!(caps.max_buf_bytes, proto::MAX_3D_BUF_BYTES);
    assert_eq!(caps.max_draws_per_pass, proto::MAX_3D_DRAWS_PER_PASS);
    assert_eq!(caps.features, proto::GPU3D_FEAT_ALL);

    // 2. Create static 160 KiB VB (> 2.5x 64 KiB IPC window), IB, and HUD VB.
    let vb = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf { size: 160 * 1024, usage: proto::BUF_USAGE_VERTEX, ..Default::default() },
    )
    .unwrap();
    assert!(vb.handle_out > 0 && vb.aligned_size_out >= 160 * 1024);

    let ib = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf { size: 4096, usage: proto::BUF_USAGE_INDEX, ..Default::default() },
    )
    .unwrap();
    let hud_vb = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf { size: 4096, usage: proto::BUF_USAGE_VERTEX | proto::BUF_USAGE_DYNAMIC, ..Default::default() },
    )
    .unwrap();

    // Upload 160 KiB in ONE user ioctl; OpenRT chunks across 3 IPCs (64 + 64 + 32 KiB).
    let vb_va = w.app(app).mmap(0, 160 * 1024, 3, 0x22, -1).unwrap();
    let payload: Vec<u8> = (0..160 * 1024).map(|k| ((k * 37 + 11) & 0xff) as u8).collect();
    w.app(app).write_mem(vb_va, &payload);
    ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_UPLOAD_BUF,
        &proto::Gpu3dUploadBuf {
            handle: vb.handle_out,
            dst_off: 0,
            len: payload.len() as u32,
            _pad: 0,
            src_ptr: u64::from(vb_va),
        },
    )
    .unwrap();
    assert_eq!(gpu.borrow().upload_buf_ipcs, 3, "160 KiB split into 64+64+32 KiB IPCs");
    match gpu.borrow().handles.get(&vb.handle_out).unwrap() {
        FakeResource::Buf { bytes, .. } => assert_eq!(&bytes[..payload.len()], &payload[..]),
        _ => panic!("expected buffer"),
    }

    // 3. Create 256x128 RGBA8 texture (128 KiB > 64 KiB window) and upload tight + strided.
    let tex = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_TEX,
        &proto::Gpu3dCreateTex { width: 256, height: 128, format: proto::TEX_FMT_RGBA8888, ..Default::default() },
    )
    .unwrap();
    assert!(tex.handle_out > 0 && tex.pitch_out >= 1024);

    let tex_va = w.app(app).mmap(0, 128 * 1024, 3, 0x22, -1).unwrap();
    let tex_bytes: Vec<u8> = (0..128 * 1024).map(|k| ((k * 13 + 5) & 0xff) as u8).collect();
    w.app(app).write_mem(tex_va, &tex_bytes);
    ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_UPLOAD_TEX,
        &proto::Gpu3dUploadTex {
            handle: tex.handle_out,
            y: 0,
            rows: 128,
            src_stride: 0, // tight
            src_ptr: u64::from(tex_va),
        },
    )
    .unwrap();
    assert_eq!(gpu.borrow().upload_tex_ipcs, 2, "128 KiB texture split into 2x 64-row IPCs");

    // Strided patch upload of 2 rows at y=10 with src_stride = 1024 + 64 padding.
    let strided_va = w.app(app).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let mut strided = vec![0xEEu8; 2 * 1088];
    strided[..1024].fill(0x5A);
    strided[1088..1088 + 1024].fill(0xA5);
    w.app(app).write_mem(strided_va, &strided);
    ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_UPLOAD_TEX,
        &proto::Gpu3dUploadTex {
            handle: tex.handle_out,
            y: 10,
            rows: 2,
            src_stride: 1088,
            src_ptr: u64::from(strided_va),
        },
    )
    .unwrap();
    match gpu.borrow().handles.get(&tex.handle_out).unwrap() {
        FakeResource::Tex { pitch, bytes, .. } => {
            let p = *pitch as usize;
            assert!(bytes[10 * p..10 * p + 1024].iter().all(|&b| b == 0x5A));
            assert!(bytes[11 * p..11 * p + 1024].iter().all(|&b| b == 0xA5));
        }
        _ => panic!("expected tex"),
    }

    // 4. Create GPU-only 720x1600 render target with depth: ZERO OpenRT pool pages consumed!
    let pool_before = w.rt.pool.available();
    let target = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 720, height: 1600, flags: proto::TARGET_FLAG_DEPTH, handle_out: 0 },
    )
    .unwrap();
    assert!(target.handle_out > 0);
    assert_eq!(w.rt.pool.available(), pool_before, "GPU-only target consumes zero OpenRT pool pages");

    // 5. Submit two batched 3D passes without re-uploading static VB/Tex.
    let stream = build_sample_pass(0xFF_11_22_33, vb.handle_out, ib.handle_out, tex.handle_out, hud_vb.handle_out);
    let stream_va = w.app(app).mmap(0, 4096, 3, 0x22, -1).unwrap();
    w.app(app).write_mem(stream_va, &stream);

    let uploads_before = (gpu.borrow().upload_buf_ipcs, gpu.borrow().upload_tex_ipcs);
    let pass1 = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass {
            target: target.handle_out,
            stream_len: stream.len() as u32,
            stream_ptr: u64::from(stream_va),
            ..Default::default()
        },
    )
    .unwrap();
    let pass2 = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass {
            target: target.handle_out,
            stream_len: stream.len() as u32,
            stream_ptr: u64::from(stream_va),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(pass1.fence_out >= 1 && pass2.fence_out > pass1.fence_out);
    assert!(pass1.gpu_us_out > 0);
    assert_eq!(
        (gpu.borrow().upload_buf_ipcs, gpu.borrow().upload_tex_ipcs),
        uploads_before,
        "static BOs and textures are never re-uploaded on SubmitPass"
    );

    // 6. Stats reflect both passes and all 6 draws (3 draws/pass).
    let stats = ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_GET_STATS, &proto::Gpu3dStats::default()).unwrap();
    assert_eq!(stats.passes, 2);
    assert_eq!(stats.draws, 6);
    assert!(stats.pool_used > 0 && stats.pool_total == 20 * 1024 * 1024);
}

#[test]
fn per_app_handle_isolation() {
    let mut w = World::boot(Image::new());
    w.install("app_a", "");
    w.install("app_b", "");
    let gpu = FakeGpuLink::install();

    let a = w.open_app("app_a");
    let fd_a = w.app(a).open("/dev/violet/gpu", O_RDWR).unwrap();
    let vb_a = ioctl_struct(
        &mut w.app(a),
        fd_a,
        VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf { size: 4096, usage: proto::BUF_USAGE_VERTEX, ..Default::default() },
    )
    .unwrap()
    .handle_out;
    let tex_a = ioctl_struct(
        &mut w.app(a),
        fd_a,
        VIOLET_GPU_IOC_CREATE_TEX,
        &proto::Gpu3dCreateTex { width: 16, height: 16, format: proto::TEX_FMT_RGBA8888, ..Default::default() },
    )
    .unwrap()
    .handle_out;
    let target_a = ioctl_struct(
        &mut w.app(a),
        fd_a,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 720, height: 1600, flags: proto::TARGET_FLAG_DEPTH, handle_out: 0 },
    )
    .unwrap()
    .handle_out;

    // App B opens its own /dev/violet/gpu fd and creates its own target.
    let b = w.open_app("app_b");
    let fd_b = w.app(b).open("/dev/violet/gpu", O_RDWR).unwrap();
    let target_b = ioctl_struct(
        &mut w.app(b),
        fd_b,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 720, height: 1600, flags: 0, handle_out: 0 },
    )
    .unwrap()
    .handle_out;

    let buf_va_b = w.app(b).mmap(0, 4096, 3, 0x22, -1).unwrap();
    w.app(b).write_mem(buf_va_b, &[0xCC; 64]);

    // App B cannot upload into App A's buffer or texture.
    assert_eq!(
        ioctl_struct(
            &mut w.app(b),
            fd_b,
            VIOLET_GPU_IOC_UPLOAD_BUF,
            &proto::Gpu3dUploadBuf { handle: vb_a, dst_off: 0, len: 64, _pad: 0, src_ptr: u64::from(buf_va_b) },
        )
        .err(),
        Some(EACCES)
    );
    assert_eq!(
        ioctl_struct(
            &mut w.app(b),
            fd_b,
            VIOLET_GPU_IOC_UPLOAD_TEX,
            &proto::Gpu3dUploadTex { handle: tex_a, y: 0, rows: 1, src_stride: 64, src_ptr: u64::from(buf_va_b) },
        )
        .err(),
        Some(EACCES)
    );

    // App B cannot present or destroy App A's handles.
    assert_eq!(
        ioctl_struct(
            &mut w.app(b),
            fd_b,
            VIOLET_GPU_IOC_PRESENT,
            &proto::Gpu3dPresent { target: target_a, y: 0, h: 0, flags: 0 },
        )
        .err(),
        Some(EACCES)
    );
    assert_eq!(
        ioctl_struct(&mut w.app(b), fd_b, VIOLET_GPU_IOC_DESTROY, &proto::Gpu3dDestroy { handle: vb_a, _pad: 0 }).err(),
        Some(EACCES)
    );
    assert_eq!(
        ioctl_struct(&mut w.app(b), fd_b, VIOLET_GPU_IOC_DESTROY, &proto::Gpu3dDestroy { handle: target_a, _pad: 0 }).err(),
        Some(EACCES)
    );

    // App B cannot submit a pass targeting App A's target.
    let mut empty_pass = Vec::new();
    push_cmd(
        &mut empty_pass,
        &proto::PassHeader { magic: proto::PASS_MAGIC, clear_flags: proto::CLEAR_COLOR, clear_color: 0xFF_AA_00_00, clear_depth: 1.0, cmd_count: 0, _reserved: [0; 3] },
    );
    let pass_va = w.app(b).mmap(0, 4096, 3, 0x22, -1).unwrap();
    w.app(b).write_mem(pass_va, &empty_pass);
    assert_eq!(
        ioctl_struct(
            &mut w.app(b),
            fd_b,
            VIOLET_GPU_IOC_SUBMIT_PASS,
            &proto::Gpu3dSubmitPass { target: target_a, stream_len: empty_pass.len() as u32, stream_ptr: u64::from(pass_va), ..Default::default() },
        )
        .err(),
        Some(EACCES)
    );

    // App B cannot bind App A's VB or Tex inside a pass targeting App B's own target.
    let mut cross_vb_pass = Vec::new();
    push_cmd(
        &mut cross_vb_pass,
        &proto::PassHeader { magic: proto::PASS_MAGIC, clear_flags: 0, clear_color: 0, clear_depth: 1.0, cmd_count: 1, _reserved: [0; 3] },
    );
    push_cmd(
        &mut cross_vb_pass,
        &proto::CmdBindVb { hdr: proto::CmdHeader { tag: proto::CMD_BIND_VB, size_bytes: 16 }, buf_handle: vb_a, offset_bytes: 0, stride_bytes: 48 },
    );
    w.app(b).write_mem(pass_va, &cross_vb_pass);
    assert_eq!(
        ioctl_struct(
            &mut w.app(b),
            fd_b,
            VIOLET_GPU_IOC_SUBMIT_PASS,
            &proto::Gpu3dSubmitPass { target: target_b, stream_len: cross_vb_pass.len() as u32, stream_ptr: u64::from(pass_va), ..Default::default() },
        )
        .err(),
        Some(EACCES)
    );

    let mut cross_tex_pass = Vec::new();
    push_cmd(
        &mut cross_tex_pass,
        &proto::PassHeader { magic: proto::PASS_MAGIC, clear_flags: 0, clear_color: 0, clear_depth: 1.0, cmd_count: 1, _reserved: [0; 3] },
    );
    push_cmd(
        &mut cross_tex_pass,
        &proto::CmdBindTex { hdr: proto::CmdHeader { tag: proto::CMD_BIND_TEX, size_bytes: 12 }, tex_handle: tex_a, sampler_flags: 0 },
    );
    w.app(b).write_mem(pass_va, &cross_tex_pass);
    assert_eq!(
        ioctl_struct(
            &mut w.app(b),
            fd_b,
            VIOLET_GPU_IOC_SUBMIT_PASS,
            &proto::Gpu3dSubmitPass { target: target_b, stream_len: cross_tex_pass.len() as u32, stream_ptr: u64::from(pass_va), ..Default::default() },
        )
        .err(),
        Some(EACCES)
    );

    // App A's handles remain completely intact and zero-filled.
    assert!(gpu.borrow().handles.contains_key(&vb_a));
    assert!(gpu.borrow().handles.contains_key(&tex_a));
    assert!(gpu.borrow().handles.contains_key(&target_a));
    match gpu.borrow().handles.get(&vb_a).unwrap() {
        FakeResource::Buf { bytes, .. } => assert!(bytes.iter().all(|&x| x == 0), "App A's buffer was untouched"),
        _ => panic!("expected buf"),
    };
}

#[test]
fn trusted_ui_band_and_focus_guards() {
    let mut w = World::boot(Image::new());
    let prefs = w.open_app("settings");
    assert_eq!(w.app(prefs).sys("auto-internet off"), "ok");
    w.install("front3d", "caps: net\n");
    w.install("bg3d", "");
    let gpu = FakeGpuLink::install();

    let front = w.open_app("front3d");
    let fd_front = w.app(front).open("/dev/violet/gpu", O_RDWR).unwrap();
    let tgt_front = ioctl_struct(
        &mut w.app(front),
        fd_front,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 720, height: 1600, flags: proto::TARGET_FLAG_DEPTH, handle_out: 0 },
    )
    .unwrap()
    .handle_out;

    let bg = w.start("/apps/bg3d", None).unwrap();
    let fd_bg = w.app(bg).open("/dev/violet/gpu", O_RDWR).unwrap();
    let tgt_bg = ioctl_struct(
        &mut w.app(bg),
        fd_bg,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 720, height: 1600, flags: 0, handle_out: 0 },
    )
    .unwrap()
    .handle_out;

    // Foreground app renders bright magenta (0xFF_FF_12_34) across full 720x1600 target and presents.
    const FRONT_COLOR: u32 = 0xFF_FF_12_34;
    let pass_va = w.app(front).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let hdr = proto::PassHeader {
        magic: proto::PASS_MAGIC,
        clear_flags: proto::CLEAR_COLOR,
        clear_color: FRONT_COLOR,
        clear_depth: 1.0,
        cmd_count: 0,
        _reserved: [0; 3],
    };
    w.app(front).write_mem(pass_va, as_bytes(&hdr));
    ioctl_struct(
        &mut w.app(front),
        fd_front,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass { target: tgt_front, stream_len: 32, stream_ptr: u64::from(pass_va), ..Default::default() },
    )
    .unwrap();
    ioctl_struct(
        &mut w.app(front),
        fd_front,
        VIOLET_GPU_IOC_PRESENT,
        &proto::Gpu3dPresent { target: tgt_front, y: 0, h: 0, flags: 0 },
    )
    .unwrap();

    // Real shipped Display composited rows 72..1600 with FRONT_COLOR while keeping
    // the top 72-row trusted UI band (0..72) completely untouched!
    assert_eq!(w.screen.pixel(360, 400), FRONT_COLOR, "app area displays 3D target");
    assert!(!w.screen.any(0, 72, FRONT_COLOR), "top 72-row trusted UI band is never overwritten by 3D app");
    let presents_after_front = gpu.borrow().present_ipcs;
    assert_eq!(presents_after_front, 1);

    // Background app renders green and calls PRESENT: cleanly dropped, zero GPU present IPC!
    const BG_COLOR: u32 = 0xFF_00_EE_11;
    let bg_va = w.app(bg).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let bg_hdr = proto::PassHeader { clear_color: BG_COLOR, ..hdr };
    w.app(bg).write_mem(bg_va, as_bytes(&bg_hdr));
    ioctl_struct(
        &mut w.app(bg),
        fd_bg,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass { target: tgt_bg, stream_len: 32, stream_ptr: u64::from(bg_va), ..Default::default() },
    )
    .unwrap();
    ioctl_struct(
        &mut w.app(bg),
        fd_bg,
        VIOLET_GPU_IOC_PRESENT,
        &proto::Gpu3dPresent { target: tgt_bg, y: 0, h: 0, flags: 0 },
    )
    .unwrap();
    assert_eq!(gpu.borrow().present_ipcs, presents_after_front, "background app present dropped before GPU IPC");
    assert_eq!(w.screen.pixel(360, 400), FRONT_COLOR, "foreground frame untouched");

    // While Home's closing swipe hides the app (app_shown == false), foreground presents drop cleanly.
    const SWIPE_COLOR: u32 = 0xFF_AA_BB_CC;
    let swipe_hdr = proto::PassHeader { clear_color: SWIPE_COLOR, ..hdr };
    w.app(front).write_mem(pass_va, as_bytes(&swipe_hdr));
    ioctl_struct(
        &mut w.app(front),
        fd_front,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass { target: tgt_front, stream_len: 32, stream_ptr: u64::from(pass_va), ..Default::default() },
    )
    .unwrap();
    w.rt.app_shown = false;
    ioctl_struct(
        &mut w.app(front),
        fd_front,
        VIOLET_GPU_IOC_PRESENT,
        &proto::Gpu3dPresent { target: tgt_front, y: 0, h: 0, flags: 0 },
    )
    .unwrap();
    assert_eq!(gpu.borrow().present_ipcs, presents_after_front, "present during Home swipe dropped");
    assert_eq!(w.screen.pixel(360, 400), FRONT_COLOR);
    w.rt.app_shown = true;

    // When Display covers the screen with a consent prompt, 3D presents cannot overwrite the prompt.
    assert_eq!(w.app(front).socket(2, 1), Err(EAGAIN));
    assert_eq!(w.mode(), crate::open::sysui::Mode::Prompt);
    ioctl_struct(
        &mut w.app(front),
        fd_front,
        VIOLET_GPU_IOC_PRESENT,
        &proto::Gpu3dPresent { target: tgt_front, y: 0, h: 0, flags: 0 },
    )
    .unwrap();
    assert!(!w.screen.any(0, 1600, SWIPE_COLOR), "consent prompt covers screen against 3D presents");
}

#[test]
fn clean_handle_cleanup_on_close_and_exit() {
    let mut w = World::boot(Image::new());
    w.install("closer", "");
    w.install("crasher", "");
    let gpu = FakeGpuLink::install();

    // Case 1: explicit close(fd) destroys all handles and waits in-flight fence.
    let a = w.open_app("closer");
    let fd_a = w.app(a).open("/dev/violet/gpu", O_RDWR).unwrap();
    let _vb = ioctl_struct(
        &mut w.app(a),
        fd_a,
        VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf { size: 8192, usage: proto::BUF_USAGE_VERTEX, ..Default::default() },
    )
    .unwrap();
    let tgt = ioctl_struct(
        &mut w.app(a),
        fd_a,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 360, height: 800, flags: proto::TARGET_FLAG_DEPTH, handle_out: 0 },
    )
    .unwrap();
    let pass_va = w.app(a).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let hdr = proto::PassHeader {
        magic: proto::PASS_MAGIC,
        clear_flags: proto::CLEAR_COLOR,
        clear_color: 0xFF_12_34_56,
        clear_depth: 1.0,
        cmd_count: 0,
        _reserved: [0; 3],
    };
    w.app(a).write_mem(pass_va, as_bytes(&hdr));
    ioctl_struct(
        &mut w.app(a),
        fd_a,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass { target: tgt.handle_out, stream_len: 32, stream_ptr: u64::from(pass_va), ..Default::default() },
    )
    .unwrap();
    assert_eq!(gpu.borrow().handles.len(), 2);
    assert!(gpu.borrow().pool_used > 0);

    w.app(a).close(fd_a).unwrap();
    assert_eq!(gpu.borrow().handles.len(), 0, "all handles destroyed on close()");
    assert_eq!(gpu.borrow().pool_used, 0, "all pool bytes reclaimed on close()");
    assert_eq!(gpu.borrow().destroyed_clients.len(), 1);
    assert_eq!(gpu.borrow().fence_waits_before_free, 1, "waited in-flight fence before freeing");

    // Case 2: sudden process crash/exit without close(fd) still triggers OP_3D_DESTROY_CLIENT.
    let b = w.open_app("crasher");
    let fd_b = w.app(b).open("/dev/violet/gpu", O_RDWR).unwrap();
    let _tex = ioctl_struct(
        &mut w.app(b),
        fd_b,
        VIOLET_GPU_IOC_CREATE_TEX,
        &proto::Gpu3dCreateTex { width: 64, height: 64, format: proto::TEX_FMT_RGBA8888, ..Default::default() },
    )
    .unwrap();
    let tgt_b = ioctl_struct(
        &mut w.app(b),
        fd_b,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 360, height: 800, flags: 0, handle_out: 0 },
    )
    .unwrap();
    let pass_va_b = w.app(b).mmap(0, 4096, 3, 0x22, -1).unwrap();
    w.app(b).write_mem(pass_va_b, as_bytes(&hdr));
    ioctl_struct(
        &mut w.app(b),
        fd_b,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass { target: tgt_b.handle_out, stream_len: 32, stream_ptr: u64::from(pass_va_b), ..Default::default() },
    )
    .unwrap();
    assert_eq!(gpu.borrow().handles.len(), 2);

    w.rt.end(b, 139); // SIGSEGV exit without close()
    assert_eq!(gpu.borrow().handles.len(), 0, "all handles destroyed on app exit");
    assert_eq!(gpu.borrow().pool_used, 0, "all pool bytes reclaimed on app exit");
    assert_eq!(gpu.borrow().destroyed_clients.len(), 2);
    assert_eq!(gpu.borrow().fence_waits_before_free, 2, "waited in-flight fence on app exit");
}

#[test]
fn invalid_args_and_bounds_rejected() {
    let mut w = World::boot(Image::new());
    w.install("fuzzer", "");
    let gpu = FakeGpuLink::install();
    let app = w.open_app("fuzzer");
    let fd = w.app(app).open("/dev/violet/gpu", O_RDWR).unwrap();

    // Invalid buffer sizes & usages.
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_BUF, &proto::Gpu3dCreateBuf { size: 0, usage: proto::BUF_USAGE_VERTEX, ..Default::default() }).err(),
        Some(EINVAL)
    );
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_BUF, &proto::Gpu3dCreateBuf { size: proto::MAX_3D_BUF_BYTES + 1, usage: proto::BUF_USAGE_VERTEX, ..Default::default() }).err(),
        Some(EINVAL)
    );
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_BUF, &proto::Gpu3dCreateBuf { size: 4096, usage: 0x80, ..Default::default() }).err(),
        Some(EINVAL)
    );
    // Unmapped ioctl pointer -> EFAULT.
    assert_eq!(w.app(app).ioctl(fd, VIOLET_GPU_IOC_CREATE_BUF, 0xDEAD_BEE0), Err(EFAULT));

    // Invalid texture dims & format.
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_TEX, &proto::Gpu3dCreateTex { width: 2048, height: 64, format: 0, ..Default::default() }).err(),
        Some(EINVAL)
    );
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_TEX, &proto::Gpu3dCreateTex { width: 64, height: 64, format: 99, ..Default::default() }).err(),
        Some(EINVAL)
    );

    // Invalid target dims & flags.
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_TARGET, &proto::Gpu3dCreateTarget { width: 721, height: 1600, flags: 0, handle_out: 0 }).err(),
        Some(EINVAL)
    );
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_TARGET, &proto::Gpu3dCreateTarget { width: 720, height: 1600, flags: 0x10, handle_out: 0 }).err(),
        Some(EINVAL)
    );

    // Create a valid buffer and verify wrong-kind + OOB upload rejections.
    let vb = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf { size: 4096, usage: proto::BUF_USAGE_VERTEX, ..Default::default() },
    )
    .unwrap()
    .handle_out;
    let va = w.app(app).mmap(0, 4096, 3, 0x22, -1).unwrap();
    assert_eq!(
        ioctl_struct(
            &mut w.app(app),
            fd,
            VIOLET_GPU_IOC_UPLOAD_BUF,
            &proto::Gpu3dUploadBuf { handle: vb, dst_off: 4000, len: 256, _pad: 0, src_ptr: u64::from(va) },
        )
        .err(),
        Some(EINVAL)
    );
    // Present on a buffer handle (not a target) -> EINVAL.
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_PRESENT, &proto::Gpu3dPresent { target: vb, y: 0, h: 0, flags: 0 }).err(),
        Some(EINVAL)
    );
    // Submit pass with bad magic -> EINVAL.
    let tgt = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 360, height: 800, flags: 0, handle_out: 0 },
    )
    .unwrap()
    .handle_out;
    w.app(app).write_mem(va, &[0u8; 32]);
    assert_eq!(
        ioctl_struct(
            &mut w.app(app),
            fd,
            VIOLET_GPU_IOC_SUBMIT_PASS,
            &proto::Gpu3dSubmitPass { target: tgt, stream_len: 32, stream_ptr: u64::from(va), ..Default::default() },
        )
        .err(),
        Some(EINVAL)
    );

    // Explicit destroy works, and double-destroy returns EINVAL.
    ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_DESTROY, &proto::Gpu3dDestroy { handle: vb, _pad: 0 }).unwrap();
    assert_eq!(
        ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_DESTROY, &proto::Gpu3dDestroy { handle: vb, _pad: 0 }).err(),
        Some(EINVAL)
    );
    assert_eq!(gpu.borrow().handles.len(), 1);
}

#[test]
fn cold_opening_motion_completes_on_gpu_present() {
    use crate::open::app_motion::{Motion, Tile};

    let mut w = World::boot(Image::new());
    w.install("gpu_only", "");
    let gpu = FakeGpuLink::install();

    let app = w.open_app("gpu_only");
    let pid = w.app(app).pid();
    let fd = w.app(app).open("/dev/violet/gpu", O_RDWR).unwrap();
    let tgt = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget { width: 720, height: 1600, flags: proto::TARGET_FLAG_DEPTH, handle_out: 0 },
    )
    .unwrap()
    .handle_out;

    // Render a bright blue frame to the GPU target (never writing /dev/violet/screen).
    const GPU_COLOR: u32 = 0xFF_22_66_EE;
    let pass_va = w.app(app).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let hdr = proto::PassHeader {
        magic: proto::PASS_MAGIC,
        clear_flags: proto::CLEAR_COLOR,
        clear_color: GPU_COLOR,
        clear_depth: 1.0,
        cmd_count: 0,
        _reserved: [0; 3],
    };
    w.app(app).write_mem(pass_va, as_bytes(&hdr));
    ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_SUBMIT_PASS,
        &proto::Gpu3dSubmitPass { target: tgt, stream_len: 32, stream_ptr: u64::from(pass_va), ..Default::default() },
    )
    .unwrap();

    // 1. Start a real cold opening motion from a Home tile (no CPU surface drawn).
    let tile = Tile { x: 40, y: 200, w: 140, h: 140 };
    let mut m = Motion::opening(pid, tile, 0);
    m.surface(false);
    assert!(!m.advance(50_000_000)); // 50 ms in: spring still expanding (p < 1.0)
    assert!(!m.waiting_for_frame());
    w.rt.motion = Some(m);

    // Present while the tile is still expanding (p < 1.0): sets gpu_has_frame,
    // drops cleanly so the tile animation is not torn over.
    ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_PRESENT,
        &proto::Gpu3dPresent { target: tgt, y: 0, h: 0, flags: 0 },
    )
    .unwrap();
    assert!(w.rt.apps[app].as_ref().unwrap().gpu_has_frame);
    assert_eq!(gpu.borrow().present_ipcs, 0, "present dropped while opening tile still grows");
    assert!(w.rt.motion.is_some());

    // 2. Advance the opening spring to full size (p == 1.0) with no CPU surface:
    //    Motion::advance() stays waiting in face_only (the exact silicon deadlock).
    let mut m = w.rt.motion.unwrap();
    for step in 1..=40u64 {
        m.surface(false);
        let done = m.advance(50_000_000 + step * 32_000_000);
        assert!(!done, "without GPU hook, face_only keeps opening motion waiting forever");
    }
    assert!(m.waiting_for_frame());
    w.rt.motion = Some(m);

    // 3. Now GPU present completes the waiting opening motion cleanly and lands on screen!
    ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_PRESENT,
        &proto::Gpu3dPresent { target: tgt, y: 0, h: 0, flags: 0 },
    )
    .unwrap();
    assert!(w.rt.motion.is_none(), "opening motion completed on GPU present");
    assert!(w.rt.app_shown());
    assert_eq!(gpu.borrow().present_ipcs, 1);
    assert_eq!(w.screen.pixel(360, 400), GPU_COLOR, "3D frame landed on screen");
    assert!(!w.screen.any(0, 72, GPU_COLOR), "top 72-row trusted UI band untouched");

    // 4. A closing motion (goal == 0.0) still drops GPU presents and is never cleared.
    let mut closing = Motion::opened(pid, tile, 0);
    closing.retarget(true, false, 0);
    closing.surface(false);
    assert!(!closing.waiting_for_frame());
    w.rt.motion = Some(closing);
    ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_PRESENT,
        &proto::Gpu3dPresent { target: tgt, y: 0, h: 0, flags: 0 },
    )
    .unwrap();
    assert!(w.rt.motion.is_some(), "closing motion must NOT be cleared by GPU present");
    assert_eq!(gpu.borrow().present_ipcs, 1, "present dropped during close");
}

// Exercise the actual A610 instruction words, including multi-input shaders.
#[path = "../../../targets/moto-g-play-2024/ir3_enc.rs"]
mod ir3_enc;

#[path = "../../../targets/moto-g-play-2024/gpu_pool.rs"]
mod gpu_pool;

#[test]
fn switching_3d_apps_reuses_a_full_screen_target_after_small_uploads() {
    let pool = 0xf2c0_0000..0xf400_0000;
    // 720x1600 color and tiled 768x1600 depth. Violet 3D creates this first.
    let size = (720 + 768) * 1600 * 4;
    let target = gpu_pool::find_space(pool.clone(), size, true, std::iter::empty()).unwrap();
    let objects = 1_810_432;
    let app = gpu_pool::find_space(pool.clone(), objects, false, std::iter::once(target..target + size)).unwrap();
    // Violet 3D goes to the background and keeps its meshes. Python allocates
    // vertex and index buffers before requesting its own color/depth target.
    let retained = app..app + objects;
    let vb = gpu_pool::find_space(pool.clone(), 8192, false, std::iter::once(retained.clone())).unwrap();
    let live = [vb..vb + 8192, retained];
    let next = gpu_pool::find_space(pool.clone(), size, true, live.iter().cloned()).unwrap();
    assert_eq!(next, target);
    assert!(live.iter().all(|r| r.end <= next || r.start >= next + size));
    // A second target still fits, but no third one should overlap either.
    let both = live.into_iter().chain([next..next + size]);
    let extra = gpu_pool::find_space(pool.clone(), size, true, both.clone()).unwrap();
    assert_eq!(extra + size, next);
    assert_eq!(gpu_pool::find_space(pool, size, true, both.chain([extra..next])), None);
}

#[test]
fn gpu_pool_respects_gaps_boundaries_and_unsorted_allocations() {
    for bits in 0..256 {
        let used: Vec<_> = (0..8).rev().filter(|i| bits & (1 << i) != 0).map(|i| i..i + 1).collect();
        for size in 1..=9 {
            let fits = (0..8).filter(|&p| {
                p + size <= 8 && (p..p + size).all(|i| bits & (1 << i) == 0)
            });
            assert_eq!(gpu_pool::find_space(0..8, size, false, used.iter().cloned()), fits.clone().next());
            assert_eq!(gpu_pool::find_space(0..8, size, true, used.iter().cloned()), fits.last());
        }
    }
}


#[test]
fn gpu_client_id_exhaustion_fails_open_without_reusing_live_or_closed_identity() {
    let mut w = World::boot(Image::new());
    w.install("last-client", "");
    let gpu = FakeGpuLink::install();
    let app = w.open_app("last-client");
    gpu::host::set_next_client_id(u32::MAX);
    let fd = w.app(app).open("/dev/violet/gpu", O_RDWR).unwrap();
    for _ in 0..3 {
        assert_eq!(w.app(app).open("/dev/violet/gpu", O_RDWR), Err(EBUSY));
    }
    // Exhaustion prevents new opens, not work on the last valid descriptor.
    let vb = ioctl_struct(&mut w.app(app), fd, VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf { size:4096, usage:proto::BUF_USAGE_VERTEX, ..Default::default() })
        .unwrap();
    assert_eq!(gpu.borrow().handles.get(&vb.handle_out).unwrap().owner(),u32::MAX);
    assert!(gpu.borrow().destroyed_clients.is_empty(), "failed opens construct no client to destroy");
    w.app(app).close(fd).unwrap();
    assert_eq!(gpu.borrow().destroyed_clients,vec![u32::MAX]);
    assert!(gpu.borrow().handles.is_empty());
    assert_eq!(w.app(app).open("/dev/violet/gpu", O_RDWR),Err(EBUSY),
        "closing a client must never recycle its identity");
}

#[cfg(fogona_vulkan)]
#[path = "gpu_upload.rs"]
mod program_upload;

#[test]
fn retained_structured_descriptor_resumes_and_failed_close_is_retried(){
 let mut w=World::boot(Image::new());w.install("retained-gpu","");let state=FakeGpuLink::install();let app=w.open_app("retained-gpu");let fd=w.app(app).open("/dev/violet/gpu",O_RDWR).unwrap();
 let target=ioctl_struct(&mut w.app(app),fd,VIOLET_GPU_IOC_CREATE_TARGET,&proto::Gpu3dCreateTarget{width:360,height:800,flags:0,handle_out:0}).unwrap().handle_out;
 let pass=proto::PassHeader{magic:proto::PASS_MAGIC,clear_flags:proto::CLEAR_COLOR,clear_color:0xff123456,clear_depth:1.,cmd_count:0,_reserved:[0;3]};let ptr=w.app(app).mmap(0,4096,3,0x22,-1).unwrap();w.app(app).write_mem(ptr,as_bytes(&pass));let request=proto::Gpu3dSubmitPass{target,stream_len:32,stream_ptr:ptr as u64,..Default::default()};
 w.rt.set_foreground(None);assert!(state.borrow().handles.contains_key(&target));assert_eq!(ioctl_struct(&mut w.app(app),fd,VIOLET_GPU_IOC_SUBMIT_PASS,&request).err().unwrap(),crate::open::syscall::EAGAIN);
 w.rt.set_foreground(Some(app));assert!(ioctl_struct(&mut w.app(app),fd,VIOLET_GPU_IOC_SUBMIT_PASS,&request).is_ok());
 state.borrow_mut().destroy_error=Some(BUSY);w.app(app).close(fd).unwrap();assert!(state.borrow().handles.contains_key(&target));
 state.borrow_mut().destroy_error=None;gpu::retry_retirements();assert!(!state.borrow().handles.contains_key(&target));assert_eq!(state.borrow().destroyed_clients.len(),1);
}
