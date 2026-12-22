//! Hardened structured 3D GPU ABI (`/dev/violet/gpu`) in the Open Runtime,
//! forwarding validated 3D resource/pass/present operations over IPC to the
//! isolated EL0 GPU service (`services/gpu`, component 30, `SLOT_GPU`).
//!
//! Security & performance invariants:
//! - Untrusted apps never submit raw PM4 command buffers (`drm/msm` ioctls on
//!   magic `'d'` are rejected with `EACCES`, and `/dev/dri/renderD128` is closed
//!   in Sentinel + `syscall.rs`).
//! - Every open `/dev/violet/gpu` fd receives a unique non-zero `client_id`
//!   passed on every `OP_3D_*` IPC; `services/gpu` enforces per-client handle
//!   ownership and `Drop` sends `OP_3D_DESTROY_CLIENT` (fence-wait before free).
//! - Buffers and textures are uploaded explicitly via chunked `<= 64 KiB` IPCs
//!   (upload once; never re-uploaded per frame). Render targets live purely in
//!   GPU DRAM with zero Open Runtime `Shm` allocation.
//! - Zero `page_map` or `pool.cap` calls occur here (`test_open_contain.py`).

use super::syscall::{EACCES, EAGAIN, EBUSY, EFAULT, EINVAL, ENODEV, ENOMEM, ENOTTY};
use super::vma::Va;
use super::Runtime;
use alloc::vec::Vec;
#[cfg(all(target_os = "none", not(small_catalog)))]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[path = "../../services/gpu/proto.rs"]
pub mod proto;

/// Narrow kernel/hardware edge for GPU IPC and scanout handoff:
/// `SLOT_GPU` + `GPU_WINDOW` + `scanout` on the phone, an in-memory fake GPU
/// service + Display handoff on the host (`tests/integration`).
pub trait Link {
    fn probe(&mut self) -> bool;
    fn call(&mut self, m: crate::protocol::Message) -> crate::protocol::Message;
    fn window(&mut self) -> &mut [u8];
    fn target_gpu(&mut self, y0: u32, y1: u32) -> Option<usize>;
    fn wrote(&mut self, x0: u32, y0: u32, x1: u32, y1: u32);
    fn show_gpu(&mut self) -> Option<u32>;
}

#[cfg(target_os = "none")]
mod wire {
    use super::super::{scanout, sys};
    use super::{proto, Link};

    pub struct Wire;

    impl Link for Wire {
        fn probe(&mut self) -> bool {
            #[cfg(not(small_catalog))]
            {
                sys::gpu_probe()
            }
            #[cfg(small_catalog)]
            {
                false
            }
        }
        fn call(&mut self, m: crate::protocol::Message) -> crate::protocol::Message {
            m.call(sys::SLOT_GPU)
        }
        fn window(&mut self) -> &mut [u8] {
            unsafe { core::slice::from_raw_parts_mut(sys::GPU_WINDOW as *mut u8, proto::WINDOW_BYTES) }
        }
        fn target_gpu(&mut self, y0: u32, y1: u32) -> Option<usize> {
            scanout::target_gpu(y0, y1)
        }
        fn wrote(&mut self, x0: u32, y0: u32, x1: u32, y1: u32) {
            scanout::wrote(x0, y0, x1, y1);
        }
        fn show_gpu(&mut self) -> Option<u32> {
            scanout::show_gpu()
        }
    }

    pub fn with<R>(f: impl FnOnce(&mut dyn Link) -> R) -> R {
        f(&mut Wire)
    }
}

#[cfg(not(target_os = "none"))]
pub mod host {
    use super::{proto, Link};
    use std::cell::{Cell, RefCell};

    struct Offline;
    impl Link for Offline {
        fn probe(&mut self) -> bool {
            false
        }
        fn call(&mut self, _m: crate::protocol::Message) -> crate::protocol::Message {
            crate::protocol::Message::error(crate::protocol::OFFLINE)
        }
        fn window(&mut self) -> &mut [u8] {
            &mut []
        }
        fn target_gpu(&mut self, _y0: u32, _y1: u32) -> Option<usize> {
            None
        }
        fn wrote(&mut self, _x0: u32, _y0: u32, _x1: u32, _y1: u32) {}
        fn show_gpu(&mut self) -> Option<u32> {
            None
        }
    }

    std::thread_local! {
        static LINK: RefCell<Option<Box<dyn Link>>> = RefCell::new(None);
        static PRESENT: Cell<bool> = const { Cell::new(false) };
        static NEXT_CLIENT_ID: Cell<u32> = const { Cell::new(1) };
        static STAGE: RefCell<[Option<(u32, u32, u32)>; proto::STAGE_SLOTS]> =
            const { RefCell::new([None; proto::STAGE_SLOTS]) };
    }

    /// Install a fake GPU service for this test thread and probe it.
    pub fn set(link: Box<dyn Link>) -> bool {
        LINK.with(|l| *l.borrow_mut() = Some(link));
        NEXT_CLIENT_ID.with(|n| n.set(1));
        STAGE.with(|s| *s.borrow_mut() = [None; proto::STAGE_SLOTS]);
        super::probe()
    }

    /// Remove any fake GPU service on this test thread (used by `World::boot`).
    pub fn clear() {
        LINK.with(|l| *l.borrow_mut() = None);
        PRESENT.with(|p| p.set(false));
        NEXT_CLIENT_ID.with(|n| n.set(1));
        STAGE.with(|s| *s.borrow_mut() = [None; proto::STAGE_SLOTS]);
    }

    pub fn with<R>(f: impl FnOnce(&mut dyn Link) -> R) -> R {
        LINK.with(|l| {
            let mut slot = l.borrow_mut();
            match slot.as_mut() {
                Some(link) => f(link.as_mut()),
                None => f(&mut Offline),
            }
        })
    }

    pub(super) fn set_present(v: bool) {
        PRESENT.with(|p| p.set(v));
    }

    pub(super) fn get_present() -> bool {
        PRESENT.with(|p| p.get())
    }

    pub(super) fn alloc_client_id() -> u32 {
        NEXT_CLIENT_ID.with(|n| {
            let mut id = n.get();
            if id == 0 {
                id = 1;
            }
            let next = id.wrapping_add(1);
            n.set(if next == 0 { 1 } else { next });
            id
        })
    }

    pub(super) fn with_stage<R>(f: impl FnOnce(&mut [Option<(u32, u32, u32)>; proto::STAGE_SLOTS]) -> R) -> R {
        STAGE.with(|s| f(&mut s.borrow_mut()))
    }
}

#[cfg(target_os = "none")]
use wire::with as with_link;
#[cfg(not(target_os = "none"))]
use host::with as with_link;

#[cfg(all(target_os = "none", not(small_catalog)))]
static PRESENT: AtomicBool = AtomicBool::new(false);

/// Probe `SLOT_GPU` once at Open Runtime startup. Returns true only when the
/// optional GPU service (component 30) is wired and reports an active GPU.
pub fn probe() -> bool {
    #[cfg(small_catalog)]
    {
        false
    }
    #[cfg(not(small_catalog))]
    {
        let ok = with_link(|l| {
            if !l.probe() {
                return false;
            }
            let rep = l.call(crate::protocol::Message::new(
                proto::OP_GET_PARAM,
                proto::MSM_PARAM_CHIP_ID,
                0,
            ));
            rep.op == crate::protocol::OK && rep.value != 0
        });
        #[cfg(target_os = "none")]
        PRESENT.store(ok, Ordering::Relaxed);
        #[cfg(not(target_os = "none"))]
        host::set_present(ok);
        ok
    }
}

#[inline(always)]
pub fn present() -> bool {
    #[cfg(small_catalog)]
    {
        false
    }
    #[cfg(all(target_os = "none", not(small_catalog)))]
    {
        PRESENT.load(Ordering::Relaxed)
    }
    #[cfg(all(not(target_os = "none"), not(small_catalog)))]
    {
        host::get_present()
    }
}

fn alloc_client_id() -> u32 {
    #[cfg(all(target_os = "none", not(small_catalog)))]
    {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            if id != 0 {
                return id;
            }
        }
    }
    #[cfg(all(target_os = "none", small_catalog))]
    {
        1
    }
    #[cfg(not(target_os = "none"))]
    {
        host::alloc_client_id()
    }
}

/// Legacy Linux DRM ioctl type `'d'` (`0x64`): explicitly rejected on `/dev/violet/gpu`
/// so untrusted apps cannot submit raw `drm/msm` PM4 command buffers.
const DRM_IOCTL_BASE: u32 = b'd' as u32;

#[inline]
fn map_ipc_err(op: u32, busy_errno: i32) -> i32 {
    match op {
        crate::protocol::DENIED => EACCES,
        crate::protocol::INVALID => EINVAL,
        crate::protocol::OFFLINE => ENODEV,
        crate::protocol::BUSY => busy_errno,
        _ => EINVAL,
    }
}

#[inline]
fn rd_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

#[inline]
fn rd_u64(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(buf[off..off + 8].try_into().unwrap())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HandleKind {
    Buffer { size: u32 },
    Texture { width: u32, height: u32 },
    Target { width: u32, height: u32 },
}

#[derive(Clone, Copy)]
struct OwnedHandle {
    handle: u32,
    kind: HandleKind,
}

pub struct GpuClient {
    app_idx: usize,
    client_id: u32,
    handles: Vec<OwnedHandle>,
    last_fence: u32,
}

impl GpuClient {
    pub fn new(app_idx: usize) -> Self {
        Self {
            app_idx,
            client_id: alloc_client_id(),
            handles: Vec::new(),
            last_fence: 0,
        }
    }

    pub fn client_id(&self) -> u32 {
        self.client_id
    }

    pub fn app_idx(&self) -> usize {
        self.app_idx
    }

    fn find_handle(&self, handle: u32) -> Option<HandleKind> {
        self.handles.iter().find(|h| h.handle == handle).map(|h| h.kind)
    }

    pub fn ioctl(&mut self, rt: &mut Runtime, i: usize, cmd: u32, ptr: Va) -> i32 {
        if !present() {
            return ENODEV;
        }
        let magic = (cmd >> 8) & 0xff;
        if magic == DRM_IOCTL_BASE {
            // Raw drm/msm PM4 ioctls are permanently denied for open apps.
            return EACCES;
        }
        if magic != proto::VIOLET_GPU_IOC_MAGIC {
            return ENOTTY;
        }
        let nr = cmd & 0xff;
        match nr {
            proto::VIOLET_GPU_IOC_NR_GET_CAPS => self.ioctl_get_caps(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_CREATE_BUF => self.ioctl_create_buf(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_UPLOAD_BUF => self.ioctl_upload_buf(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_CREATE_TEX => self.ioctl_create_tex(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_UPLOAD_TEX => self.ioctl_upload_tex(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_CREATE_TARGET => self.ioctl_create_target(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_SUBMIT_PASS => self.ioctl_submit_pass(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_PRESENT => self.ioctl_present(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_DESTROY => self.ioctl_destroy(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_GET_STATS => self.ioctl_get_stats(rt, i, ptr),
            _ => ENOTTY,
        }
    }

    fn ioctl_get_caps(&self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const CAPS_BYTES: usize = core::mem::size_of::<proto::Gpu3dCaps>();
        let mut out = [0u8; CAPS_BYTES];
        let rc = with_link(|l| {
            let rep = l.call(crate::protocol::Message::new(proto::OP_3D_GET_CAPS, 0, 0));
            if rep.op != crate::protocol::OK {
                return map_ipc_err(rep.op, EBUSY);
            }
            let win = l.window();
            if win.len() < CAPS_BYTES {
                return ENODEV;
            }
            out.copy_from_slice(&win[..CAPS_BYTES]);
            0
        });
        if rc != 0 {
            return rc;
        }
        if rt.wr(i, ptr, &out) { 0 } else { EFAULT }
    }

    fn ioctl_create_buf(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dCreateBuf>();
        let Some(mut buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let size = rd_u32(&buf, 0);
        let usage = rd_u32(&buf, 4);
        if size == 0 || size > proto::MAX_3D_BUF_BYTES {
            return EINVAL;
        }
        if usage == 0 || (usage & !proto::BUF_USAGE_VALID_MASK) != 0 {
            return EINVAL;
        }
        let rep = with_link(|l| {
            l.call(
                crate::protocol::Message::new(proto::OP_3D_CREATE_BUF, self.client_id, size)
                    .with_arg(usage),
            )
        });
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, ENOMEM);
        }
        let handle = rep.key;
        let aligned_size = rep.value;
        buf[8..12].copy_from_slice(&handle.to_le_bytes());
        buf[12..16].copy_from_slice(&aligned_size.to_le_bytes());
        if !rt.wr(i, ptr, &buf) {
            let _ = with_link(|l| {
                l.call(crate::protocol::Message::new(
                    proto::OP_3D_DESTROY_HANDLE,
                    self.client_id,
                    handle,
                ))
            });
            return EFAULT;
        }
        self.handles.push(OwnedHandle {
            handle,
            kind: HandleKind::Buffer {
                size: if aligned_size != 0 { aligned_size } else { size },
            },
        });
        0
    }

    fn ioctl_upload_buf(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dUploadBuf>();
        let Some(buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let handle = rd_u32(&buf, 0);
        let dst_off = rd_u32(&buf, 4);
        let len = rd_u32(&buf, 8);
        let src_ptr = rd_u64(&buf, 16);

        if handle == 0 || len == 0 || len > proto::MAX_3D_BUF_BYTES {
            return EINVAL;
        }
        let buf_size = match self.find_handle(handle) {
            Some(HandleKind::Buffer { size }) => size,
            Some(_) => return EINVAL,
            None => return EACCES,
        };
        let Some(end) = dst_off.checked_add(len) else { return EINVAL };
        if end > buf_size {
            return EINVAL;
        }

        let mut off = 0usize;
        let total = len as usize;
        while off < total {
            let chunk = (total - off).min(proto::WINDOW_BYTES);
            let Some(src_va) = src_ptr.checked_add(off as u64) else { return EFAULT };
            let Some(data) = rt.rd(i, src_va, chunk) else { return EFAULT };
            let rc = with_link(|l| {
                let win = l.window();
                if win.len() < chunk {
                    return ENODEV;
                }
                win[..chunk].copy_from_slice(&data);
                let mut req = crate::protocol::Message::new(
                    proto::OP_3D_UPLOAD_BUF,
                    self.client_id,
                    handle,
                )
                .with_arg(dst_off + off as u32);
                req.data[0..4].copy_from_slice(&(chunk as u32).to_le_bytes());
                let rep = l.call(req);
                if rep.op == crate::protocol::OK {
                    0
                } else {
                    map_ipc_err(rep.op, EBUSY)
                }
            });
            if rc != 0 {
                return rc;
            }
            off += chunk;
        }
        0
    }

    fn ioctl_create_tex(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dCreateTex>();
        let Some(mut buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let width = rd_u32(&buf, 0);
        let height = rd_u32(&buf, 4);
        let format = rd_u32(&buf, 8);
        let flags = rd_u32(&buf, 12);

        if width == 0
            || height == 0
            || width > proto::MAX_3D_TEX_DIM
            || height > proto::MAX_3D_TEX_DIM
            || format != proto::TEX_FMT_RGBA8888
        {
            return EINVAL;
        }
        let rep = with_link(|l| {
            l.call(
                crate::protocol::Message::new(
                    proto::OP_3D_CREATE_TEX,
                    self.client_id,
                    (width << 16) | height,
                )
                .with_arg(flags),
            )
        });
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, ENOMEM);
        }
        let handle = rep.key;
        let pitch = rep.value;
        buf[16..20].copy_from_slice(&handle.to_le_bytes());
        buf[20..24].copy_from_slice(&pitch.to_le_bytes());
        if !rt.wr(i, ptr, &buf) {
            let _ = with_link(|l| {
                l.call(crate::protocol::Message::new(
                    proto::OP_3D_DESTROY_HANDLE,
                    self.client_id,
                    handle,
                ))
            });
            return EFAULT;
        }
        self.handles.push(OwnedHandle {
            handle,
            kind: HandleKind::Texture { width, height },
        });
        0
    }

    fn ioctl_upload_tex(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dUploadTex>();
        let Some(buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let handle = rd_u32(&buf, 0);
        let y = rd_u32(&buf, 4);
        let rows = rd_u32(&buf, 8);
        let src_stride = rd_u32(&buf, 12);
        let src_ptr = rd_u64(&buf, 16);

        if handle == 0 || rows == 0 {
            return EINVAL;
        }
        let (width, height) = match self.find_handle(handle) {
            Some(HandleKind::Texture { width, height }) => (width, height),
            Some(_) => return EINVAL,
            None => return EACCES,
        };
        let Some(y_end) = y.checked_add(rows) else { return EINVAL };
        if y_end > height {
            return EINVAL;
        }
        let row_bytes = (width as usize) * 4;
        let stride = if src_stride == 0 { row_bytes } else { src_stride as usize };
        if stride < row_bytes {
            return EINVAL;
        }

        let max_rows_per_chunk = (proto::WINDOW_BYTES / row_bytes).max(1);
        let mut done = 0usize;
        let total_rows = rows as usize;
        while done < total_rows {
            let chunk_rows = (total_rows - done).min(max_rows_per_chunk);
            let packed_bytes = chunk_rows * row_bytes;
            if stride == row_bytes {
                let Some(byte_off) = (done as u64).checked_mul(stride as u64) else { return EFAULT };
                let Some(src_va) = src_ptr.checked_add(byte_off) else { return EFAULT };
                let Some(data) = rt.rd(i, src_va, packed_bytes) else { return EFAULT };
                let ok = with_link(|l| {
                    let win = l.window();
                    if win.len() < packed_bytes {
                        return false;
                    }
                    win[..packed_bytes].copy_from_slice(&data);
                    true
                });
                if !ok {
                    return ENODEV;
                }
            } else {
                for r in 0..chunk_rows {
                    let Some(row_off) = ((done + r) as u64).checked_mul(stride as u64) else {
                        return EFAULT;
                    };
                    let Some(row_va) = src_ptr.checked_add(row_off) else { return EFAULT };
                    let Some(row) = rt.rd(i, row_va, row_bytes) else { return EFAULT };
                    let dst = r * row_bytes;
                    let ok = with_link(|l| {
                        let win = l.window();
                        if win.len() < dst + row_bytes {
                            return false;
                        }
                        win[dst..dst + row_bytes].copy_from_slice(&row);
                        true
                    });
                    if !ok {
                        return ENODEV;
                    }
                }
            }

            let y_cur = y + done as u32;
            let rc = with_link(|l| {
                let mut req = crate::protocol::Message::new(
                    proto::OP_3D_UPLOAD_TEX,
                    self.client_id,
                    handle,
                )
                .with_arg((y_cur << 16) | (chunk_rows as u32));
                req.data[0..4].copy_from_slice(&(packed_bytes as u32).to_le_bytes());
                let rep = l.call(req);
                if rep.op == crate::protocol::OK {
                    0
                } else {
                    map_ipc_err(rep.op, EBUSY)
                }
            });
            if rc != 0 {
                return rc;
            }
            done += chunk_rows;
        }
        0
    }

    fn ioctl_create_target(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dCreateTarget>();
        let Some(mut buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let width = rd_u32(&buf, 0);
        let height = rd_u32(&buf, 4);
        let flags = rd_u32(&buf, 8);

        if width == 0
            || height == 0
            || width > proto::MAX_3D_TARGET_W
            || height > proto::MAX_3D_TARGET_H
            || (flags & !proto::TARGET_FLAG_DEPTH) != 0
        {
            return EINVAL;
        }
        let rep = with_link(|l| {
            l.call(
                crate::protocol::Message::new(
                    proto::OP_3D_CREATE_TARGET,
                    self.client_id,
                    (width << 16) | height,
                )
                .with_arg(flags),
            )
        });
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, ENOMEM);
        }
        let handle = rep.key;
        buf[12..16].copy_from_slice(&handle.to_le_bytes());
        if !rt.wr(i, ptr, &buf) {
            let _ = with_link(|l| {
                l.call(crate::protocol::Message::new(
                    proto::OP_3D_DESTROY_HANDLE,
                    self.client_id,
                    handle,
                ))
            });
            return EFAULT;
        }
        // Render targets reside solely in GPU DRAM: zero Open Runtime Shm allocated.
        self.handles.push(OwnedHandle {
            handle,
            kind: HandleKind::Target { width, height },
        });
        0
    }

    fn ioctl_submit_pass(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dSubmitPass>();
        const HDR_BYTES: usize = core::mem::size_of::<proto::PassHeader>();
        let Some(mut buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let target = rd_u32(&buf, 0);
        let stream_len = rd_u32(&buf, 4);
        let stream_ptr = rd_u64(&buf, 24);

        if target == 0
            || (stream_len as usize) < HDR_BYTES
            || (stream_len as usize) > proto::MAX_3D_PASS_STREAM
            || (stream_len & 3) != 0
        {
            return EINVAL;
        }
        if let Some(kind) = self.find_handle(target) {
            if !matches!(kind, HandleKind::Target { .. }) {
                return EINVAL;
            }
        }
        let Some(stream) = rt.rd(i, stream_ptr, stream_len as usize) else { return EFAULT };
        if rd_u32(&stream, 0) != proto::PASS_MAGIC {
            return EINVAL;
        }

        let res = with_link(|l| {
            let win = l.window();
            if win.len() < stream.len() {
                return Err(ENODEV);
            }
            win[..stream.len()].copy_from_slice(&stream);
            let rep = l.call(
                crate::protocol::Message::new(proto::OP_3D_SUBMIT_PASS, self.client_id, target)
                    .with_arg(stream_len),
            );
            if rep.op != crate::protocol::OK {
                return Err(map_ipc_err(rep.op, EBUSY));
            }
            Ok((rep.key, rep.value))
        });
        let (fence, gpu_us) = match res {
            Ok(v) => v,
            Err(e) => return e,
        };
        if fence > self.last_fence {
            self.last_fence = fence;
        }
        buf[12..16].copy_from_slice(&fence.to_le_bytes());
        buf[16..20].copy_from_slice(&gpu_us.to_le_bytes());
        if rt.wr(i, ptr, &buf) { 0 } else { EFAULT }
    }

    fn ioctl_present(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dPresent>();
        let Some(buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let target = rd_u32(&buf, 0);
        let y_req = rd_u32(&buf, 4);
        let h_req = rd_u32(&buf, 8);

        if target == 0 {
            return EINVAL;
        }
        match self.find_handle(target) {
            Some(HandleKind::Target { .. }) => {}
            Some(_) => return EINVAL,
            None => return EACCES,
        }
        if y_req >= proto::MAX_3D_TARGET_H {
            return EINVAL;
        }
        let h = if h_req == 0 {
            proto::MAX_3D_TARGET_H - y_req
        } else {
            h_req.min(proto::MAX_3D_TARGET_H - y_req)
        };
        if h == 0 {
            return EINVAL;
        }
        // Drop off-screen presents cleanly (matching /dev/violet/screen present()).
        // Also drop while Home's swipe moves the app away so a 3D app cannot
        // draw over the closing gesture; finish a waiting GPU-only opening motion
        // once it reaches full size (`p >= 1.0`).
        if !rt.gpu_present_ready(i) {
            return 0;
        }
        let Some(surf_idx) = with_link(|l| l.target_gpu(y_req, y_req + h)) else {
            return EAGAIN;
        };
        let rep = with_link(|l| {
            let mut req = crate::protocol::Message::new(
                proto::OP_3D_PRESENT_TARGET,
                self.client_id,
                target,
            )
            .with_arg(surf_idx as u32);
            req.data[0..4].copy_from_slice(&y_req.to_le_bytes());
            req.data[4..8].copy_from_slice(&h.to_le_bytes());
            l.call(req)
        });
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, EBUSY);
        }
        if rep.key > self.last_fence {
            self.last_fence = rep.key;
        }
        with_link(|l| {
            l.wrote(0, y_req, proto::MAX_3D_TARGET_W, y_req + h);
            let _ = l.show_gpu();
        });
        0
    }

    fn ioctl_destroy(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dDestroy>();
        let Some(buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let handle = rd_u32(&buf, 0);
        if handle == 0 {
            return EINVAL;
        }
        let rep = with_link(|l| {
            l.call(crate::protocol::Message::new(
                proto::OP_3D_DESTROY_HANDLE,
                self.client_id,
                handle,
            ))
        });
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, EBUSY);
        }
        self.handles.retain(|h| h.handle != handle);
        0
    }

    fn ioctl_get_stats(&self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const STATS_BYTES: usize = core::mem::size_of::<proto::Gpu3dStats>();
        let mut out = [0u8; STATS_BYTES];
        let rc = with_link(|l| {
            let rep = l.call(crate::protocol::Message::new(proto::OP_3D_GET_STATS, 0, 0));
            if rep.op != crate::protocol::OK {
                return map_ipc_err(rep.op, EBUSY);
            }
            let win = l.window();
            if win.len() < STATS_BYTES {
                return ENODEV;
            }
            out.copy_from_slice(&win[..STATS_BYTES]);
            0
        });
        if rc != 0 {
            return rc;
        }
        if rt.wr(i, ptr, &out) { 0 } else { EFAULT }
    }
}

impl Drop for GpuClient {
    fn drop(&mut self) {
        if !present() {
            return;
        }
        let _ = with_link(|l| {
            l.call(crate::protocol::Message::new(
                proto::OP_3D_DESTROY_CLIENT,
                self.client_id,
                0,
            ))
        });
        self.handles.clear();
    }
}

/// Cached `(pid, presents, shown)` tags currently held in GPU staging slots
/// (`STAGE_HOME`, `STAGE_APP`, `STAGE_CLOSING`).
#[cfg(target_os = "none")]
static mut STAGE_CACHE: [Option<(u32, u32, u32)>; proto::STAGE_SLOTS] =
    [None; proto::STAGE_SLOTS];

fn with_stage_cache<R>(
    f: impl FnOnce(&mut [Option<(u32, u32, u32)>; proto::STAGE_SLOTS]) -> R,
) -> R {
    #[cfg(target_os = "none")]
    {
        f(unsafe { &mut *core::ptr::addr_of_mut!(STAGE_CACHE) })
    }
    #[cfg(not(target_os = "none"))]
    {
        host::with_stage(f)
    }
}

/// True when GPU staging slot `slot` already holds `(pid, presents, shown)`.
pub fn is_staged(slot: u32, pid: u32, presents: u32, shown: u32) -> bool {
    let idx = slot as usize;
    idx < proto::STAGE_SLOTS && with_stage_cache(|c| c[idx] == Some((pid, presents, shown)))
}

/// Record `(pid, presents, shown)` in GPU staging slot `slot` after a
/// successful `stage_surface`.
pub fn note_staged(slot: u32, pid: u32, presents: u32, shown: u32) {
    let idx = slot as usize;
    if idx < proto::STAGE_SLOTS {
        with_stage_cache(|c| c[idx] = Some((pid, presents, shown)));
    }
}

/// Drop cached staging entries belonging to `pid` (e.g. when a process exits).
pub fn invalidate_pid(pid: u32) {
    with_stage_cache(|cache| {
        for entry in cache.iter_mut() {
            if matches!(*entry, Some((p, _, _)) if p == pid) {
                *entry = None;
            }
        }
    });
}

/// Clear all GPU staging cache entries.
pub fn clear_stage_cache() {
    with_stage_cache(|c| *c = [None; proto::STAGE_SLOTS]);
}

/// Stage rows `y0..y0+h` from `OPEN_SURFACE[src_surf]` (`0`/`1`) into GPU-private
/// staging slot `slot` (`STAGE_HOME`, `STAGE_APP`, `STAGE_CLOSING`).
pub fn stage_surface(slot: u32, src_surf: u32, y0: u32, h: u32) -> bool {
    if !present() || slot as usize >= proto::STAGE_SLOTS || src_surf > 1 {
        return false;
    }
    let rep = with_link(|l| {
        l.call(
            crate::protocol::Message::new(proto::OP_STAGE_SURFACE, slot, src_surf)
                .with_arg((y0 << 16) | (h & 0xffff)),
        )
    });
    if rep.op != crate::protocol::OK {
        with_stage_cache(|c| c[slot as usize] = None);
        return false;
    }
    true
}

/// Dispatch one hardware motion compositing frame (`OP_MOTION_COMPOSIT`) writing
/// directly into `OPEN_SURF_PA[cmd.dst_surf]`.
pub fn motion_composite(cmd: &proto::MotionGpuCmd) -> bool {
    if !present() {
        return false;
    }
    with_link(|l| {
        let win = l.window();
        if win.len() < core::mem::size_of::<proto::MotionGpuCmd>() {
            return false;
        }
        unsafe {
            core::ptr::write_unaligned(win.as_mut_ptr() as *mut proto::MotionGpuCmd, *cmd);
        }
        let rep = l.call(crate::protocol::Message::new(
            proto::OP_MOTION_COMPOSIT,
            cmd.dst_surf,
            0,
        ));
        rep.op == crate::protocol::OK
    })
}
