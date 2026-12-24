//! Linux `drm/msm` `/dev/dri/renderD128` (+ `/dev/violet/gpu`) driver in the
//! Open Runtime, forwarding hardware GEM/submit/fence operations over IPC to
//! the isolated EL0 GPU service (`services/gpu`, component 30, `SLOT_GPU`).
//!
//! Each GEM BO is backed by a `memory::Shm` object for `mmap()` into the app
//! and a matching 1:1 IOVA allocation inside `services/gpu`'s 32 MiB GEM pool.
//! Zero `page_map` or `pool.cap` calls occur here (`test_open_contain.py`).

use super::syscall::{EAGAIN, EFAULT, EINVAL, ENODEV, ENOMEM, ENOTTY, ETIMEDOUT};
use super::memory::Shm;
use super::sys;
use super::vma::Va;
use super::Runtime;
use alloc::rc::Rc;
use alloc::vec::Vec;
#[cfg(not(small_catalog))]
use core::sync::atomic::{AtomicBool, Ordering};

#[path = "../../services/gpu/proto.rs"]
pub mod proto;

#[cfg(not(small_catalog))]
static PRESENT: AtomicBool = AtomicBool::new(false);

/// Probe `SLOT_GPU` once at Open Runtime startup. Returns true only when the
/// optional GPU service (component 30) is wired and reports an active GPU.
pub fn probe() -> bool {
    #[cfg(all(target_os = "none", not(small_catalog)))]
    {
        if !sys::gpu_probe() {
            PRESENT.store(false, Ordering::Relaxed);
            return false;
        }
        let rep = ipc_call(crate::protocol::Message::new(
            proto::OP_GET_PARAM,
            proto::MSM_PARAM_CHIP_ID,
            0,
        ));
        let ok = rep.op == crate::protocol::OK && rep.value != 0;
        PRESENT.store(ok, Ordering::Relaxed);
        ok
    }
    #[cfg(any(not(target_os = "none"), small_catalog))]
    {
        false
    }
}

#[inline(always)]
pub fn present() -> bool {
    #[cfg(small_catalog)]
    {
        false
    }
    #[cfg(not(small_catalog))]
    {
        PRESENT.load(Ordering::Relaxed)
    }
}

#[cfg(target_os = "none")]
fn ipc_call(m: crate::protocol::Message) -> crate::protocol::Message {
    m.call(sys::SLOT_GPU)
}

#[cfg(target_os = "none")]
fn window_mut() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(sys::GPU_WINDOW as *mut u8, proto::WINDOW_BYTES) }
}

#[cfg(not(target_os = "none"))]
fn ipc_call(_m: crate::protocol::Message) -> crate::protocol::Message {
    crate::protocol::Message::error(crate::protocol::OFFLINE)
}

#[cfg(not(target_os = "none"))]
fn window_mut() -> &'static mut [u8] {
    &mut []
}

/// Linux `uapi/drm/drm.h` & `uapi/drm/msm_drm.h` ioctl command numbers (nr = cmd & 0xff, type = 'd').
const DRM_IOCTL_BASE: u32 = b'd' as u32;
const NR_VERSION: u32 = 0x00;
const NR_GEM_CLOSE: u32 = 0x09;
const NR_MSM_GET_PARAM: u32 = 0x40;
const NR_MSM_SET_PARAM: u32 = 0x41;
const NR_MSM_GEM_NEW: u32 = 0x42;
const NR_MSM_GEM_INFO: u32 = 0x43;
const NR_MSM_GEM_CPU_PREP: u32 = 0x44;
const NR_MSM_GEM_CPU_FINI: u32 = 0x45;
const NR_MSM_GEM_SUBMIT: u32 = 0x46;
const NR_MSM_WAIT_FENCE: u32 = 0x47;
const NR_MSM_SUBMITQUEUE_NEW: u32 = 0x4a;
const NR_MSM_SUBMITQUEUE_CLOSE: u32 = 0x4b;
/// VioletOS zero-copy present extension (`DRM_IOCTL_VIOLET_PRESENT = 0x4010647f`).
const NR_VIOLET_PRESENT: u32 = 0x7f;

const MSM_INFO_GET_OFFSET: u32 = 0;
const MSM_INFO_GET_IOVA: u32 = 1;
const MSM_INFO_SET_NAME: u32 = 2;
const MSM_INFO_GET_FLAGS: u32 = 5;

const MSM_PREP_READ: u32 = 0x01;
const MSM_PREP_NOSYNC: u32 = 0x04;

const MSM_SUBMIT_BO_READ: u32 = 0x0001;
const MSM_SUBMIT_BO_WRITE: u32 = 0x0002;

struct GemBo {
    handle: u32,
    size: u32,
    iova: u64,
    flags: u32,
    mmap_offset: u64,
    shm: Rc<Shm>,
    last_fence: u32,
    gpu_dirty: bool,
}

pub struct GpuClient {
    app_idx: usize,
    bos: Vec<GemBo>,
    next_queue: u32,
    submitted_fence: u32,
    completed_fence: u32,
}

impl GpuClient {
    pub fn new(app_idx: usize) -> Self {
        Self {
            app_idx,
            bos: Vec::new(),
            next_queue: 1,
            submitted_fence: 0,
            completed_fence: 0,
        }
    }

    /// Match an `mmap()` byte offset against a BO's synthetic offset (`handle << 24`).
    pub fn find_bo_by_offset(&self, offset: u64) -> Option<(Rc<Shm>, u64)> {
        for bo in &self.bos {
            let end = bo.mmap_offset.checked_add(u64::from(bo.size))?;
            if offset >= bo.mmap_offset && offset < end {
                return Some((bo.shm.clone(), offset - bo.mmap_offset));
            }
        }
        None
    }

    fn upload_bo(bo: &GemBo, byte_off: u32, byte_len: u32) -> Result<(), i32> {
        let mut off = byte_off as usize;
        let end = (byte_off as usize).saturating_add(byte_len as usize).min(bo.size as usize);
        while off < end {
            let chunk = (end - off).min(proto::WINDOW_BYTES);
            let data = bo.shm.read(off as u64, chunk).ok_or(super::syscall::ENOMEM)?;
            let win = window_mut();
            if win.len() < chunk {
                return Err(ENODEV);
            }
            let copy_len = data.len().min(chunk);
            win[..copy_len].copy_from_slice(&data[..copy_len]);
            if copy_len < chunk {
                win[copy_len..chunk].fill(0);
            }
            let rep = ipc_call(
                crate::protocol::Message::new(proto::OP_BO_WRITE, bo.handle, off as u32)
                    .with_arg(chunk as u32),
            );
            if rep.op != crate::protocol::OK {
                return Err(EINVAL);
            }
            off += chunk;
        }
        Ok(())
    }

    fn download_bo(bo: &GemBo) -> Result<(), i32> {
        let mut off = 0usize;
        let total = bo.size as usize;
        while off < total {
            let chunk = (total - off).min(proto::WINDOW_BYTES);
            let rep = ipc_call(
                crate::protocol::Message::new(proto::OP_BO_READ, bo.handle, off as u32)
                    .with_arg(chunk as u32),
            );
            if rep.op != crate::protocol::OK {
                return Err(EINVAL);
            }
            let win = window_mut();
            if win.len() < chunk {
                return Err(ENODEV);
            }
            bo.shm.write(off as u64, &win[..chunk])?;
            off += chunk;
        }
        Ok(())
    }

    fn wait_fence_hw(&mut self, seqno: u32, timeout_ms: u32) -> i32 {
        if seqno == 0 || seqno <= self.completed_fence {
            return 0;
        }
        if !proto::fence_is_submitted(seqno, self.submitted_fence) {
            return EINVAL;
        }
        let rep = ipc_call(crate::protocol::Message::new(
            proto::OP_WAIT_FENCE,
            seqno,
            timeout_ms.clamp(1, 5000),
        ));
        if rep.key > self.submitted_fence {
            self.submitted_fence = rep.key;
        }
        if rep.key > self.completed_fence {
            self.completed_fence = rep.key;
        }
        if rep.op == crate::protocol::OK {
            0
        } else if rep.op == crate::protocol::BUSY {
            ETIMEDOUT
        } else {
            EINVAL
        }
    }

    fn timeout_ms_from_timespec(sec: i64, nsec: i64) -> u32 {
        if sec <= 0 && nsec <= 0 {
            return 1;
        }
        let target_ns = (sec as u64)
            .saturating_mul(1_000_000_000)
            .saturating_add((nsec.max(0) as u64).min(999_999_999));
        let now_ns = sys::now_ns();
        if target_ns > now_ns {
            let diff_ms = (target_ns - now_ns) / 1_000_000;
            (diff_ms.clamp(1, 5000)) as u32
        } else {
            // Also tolerate small relative timeouts from simple test clients.
            let rel_ms = target_ns / 1_000_000;
            (rel_ms.clamp(1, 5000)) as u32
        }
    }

    pub fn ioctl(&mut self, rt: &mut Runtime, i: usize, cmd: u32, ptr: Va) -> i32 {
        if !present() {
            return ENODEV;
        }
        if ((cmd >> 8) & 0xff) != DRM_IOCTL_BASE {
            return ENOTTY;
        }
        let nr = cmd & 0xff;
        match nr {
            NR_VERSION => self.ioctl_version(rt, i, ptr),
            NR_GEM_CLOSE => self.ioctl_gem_close(rt, i, ptr),
            NR_MSM_GET_PARAM => self.ioctl_get_param(rt, i, ptr),
            NR_MSM_SET_PARAM => 0,
            NR_MSM_GEM_NEW => self.ioctl_gem_new(rt, i, ptr),
            NR_MSM_GEM_INFO => self.ioctl_gem_info(rt, i, ptr),
            NR_MSM_GEM_CPU_PREP => self.ioctl_cpu_prep(rt, i, ptr),
            NR_MSM_GEM_CPU_FINI => self.ioctl_cpu_fini(rt, i, ptr),
            NR_MSM_GEM_SUBMIT => self.ioctl_gem_submit(rt, i, ptr),
            NR_MSM_WAIT_FENCE => self.ioctl_wait_fence(rt, i, ptr),
            NR_MSM_SUBMITQUEUE_NEW => self.ioctl_submitqueue_new(rt, i, ptr),
            NR_MSM_SUBMITQUEUE_CLOSE => 0,
            NR_VIOLET_PRESENT => self.ioctl_violet_present(rt, i, ptr),
            _ => ENOTTY,
        }
    }

    fn ioctl_version(&self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(mut buf) = rt.rd(i, ptr, 64) else { return EFAULT };
        let rd_u64 = |b: &[u8], o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let name = b"msm";
        let date = b"20130625";
        let desc = b"MSM DRM";

        let copy_field = |rt: &mut Runtime, cap: u64, dst_ptr: u64, src: &[u8]| -> bool {
            if dst_ptr != 0 && cap > 0 {
                let n = (cap as usize).min(src.len());
                if !rt.wr(i, dst_ptr as Va, &src[..n]) {
                    return false;
                }
            }
            true
        };

        let name_cap = rd_u64(&buf, 16);
        let name_ptr = rd_u64(&buf, 24);
        let date_cap = rd_u64(&buf, 32);
        let date_ptr = rd_u64(&buf, 40);
        let desc_cap = rd_u64(&buf, 48);
        let desc_ptr = rd_u64(&buf, 56);

        if !copy_field(rt, name_cap, name_ptr, name)
            || !copy_field(rt, date_cap, date_ptr, date)
            || !copy_field(rt, desc_cap, desc_ptr, desc)
        {
            return EFAULT;
        }

        buf[0..4].copy_from_slice(&1i32.to_le_bytes());
        buf[4..8].copy_from_slice(&12i32.to_le_bytes());
        buf[8..12].copy_from_slice(&0i32.to_le_bytes());
        buf[16..24].copy_from_slice(&(name.len() as u64).to_le_bytes());
        buf[32..40].copy_from_slice(&(date.len() as u64).to_le_bytes());
        buf[48..56].copy_from_slice(&(desc.len() as u64).to_le_bytes());
        if rt.wr(i, ptr, &buf) { 0 } else { EFAULT }
    }

    fn ioctl_get_param(&self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(mut buf) = rt.rd(i, ptr, 16) else { return EFAULT };
        let param = u32::from_le_bytes(buf[4..8].try_into().unwrap());
        let rep = ipc_call(crate::protocol::Message::new(proto::OP_GET_PARAM, param, 0));
        if rep.op != crate::protocol::OK {
            return EINVAL;
        }
        let val = (u64::from(rep.arg) << 32) | u64::from(rep.value);
        buf[8..16].copy_from_slice(&val.to_le_bytes());
        if rt.wr(i, ptr, &buf) { 0 } else { EFAULT }
    }

    fn ioctl_gem_new(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(mut buf) = rt.rd(i, ptr, 16) else { return EFAULT };
        let req_size = u64::from_le_bytes(buf[0..8].try_into().unwrap());
        let flags = u32::from_le_bytes(buf[8..12].try_into().unwrap());
        if req_size == 0 || req_size > u64::from(proto::MAX_BO_BYTES) {
            return EINVAL;
        }
        let rep = ipc_call(crate::protocol::Message::new(proto::OP_GEM_NEW, req_size as u32, flags));
        if rep.op != crate::protocol::OK {
            return ENOMEM;
        }
        let handle = rep.key;
        let iova = (u64::from(rep.arg) << 32) | u64::from(rep.value);
        let aligned_size = u32::from_le_bytes(rep.data[0..4].try_into().unwrap());

        let shm = match Shm::made_by(Some(self.app_idx)) {
            Ok(s) => Rc::new(s),
            Err(e) => {
                let _ = ipc_call(crate::protocol::Message::new(proto::OP_GEM_CLOSE, handle, 0));
                return e;
            }
        };
        if let Err(e) = shm.resize(u64::from(aligned_size)) {
            let _ = ipc_call(crate::protocol::Message::new(proto::OP_GEM_CLOSE, handle, 0));
            return e;
        }
        let mmap_offset = u64::from(handle) << 24;
        self.bos.push(GemBo {
            handle,
            size: aligned_size,
            iova,
            flags,
            mmap_offset,
            shm,
            last_fence: 0,
            gpu_dirty: false,
        });
        buf[12..16].copy_from_slice(&handle.to_le_bytes());
        if rt.wr(i, ptr, &buf) { 0 } else { EFAULT }
    }

    fn ioctl_gem_close(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(buf) = rt.rd(i, ptr, 4) else { return EFAULT };
        let handle = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        let Some(pos) = self.bos.iter().position(|b| b.handle == handle) else {
            return EINVAL;
        };
        self.bos.remove(pos);
        let _ = ipc_call(crate::protocol::Message::new(proto::OP_GEM_CLOSE, handle, 0));
        0
    }

    fn ioctl_gem_info(&self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(mut buf) = rt.rd(i, ptr, 16) else { return EFAULT };
        let handle = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        let info = u32::from_le_bytes(buf[4..8].try_into().unwrap());
        let Some(bo) = self.bos.iter().find(|b| b.handle == handle) else {
            return EINVAL;
        };
        let val = match info {
            MSM_INFO_GET_OFFSET => bo.mmap_offset,
            MSM_INFO_GET_IOVA => bo.iova,
            MSM_INFO_GET_FLAGS => u64::from(bo.flags),
            MSM_INFO_SET_NAME => return 0,
            _ => return EINVAL,
        };
        buf[8..16].copy_from_slice(&val.to_le_bytes());
        if rt.wr(i, ptr, &buf) { 0 } else { EFAULT }
    }

    fn ioctl_cpu_prep(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(buf) = rt.rd(i, ptr, 24) else { return EFAULT };
        let handle = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        let op = u32::from_le_bytes(buf[4..8].try_into().unwrap());
        let sec = i64::from_le_bytes(buf[8..16].try_into().unwrap());
        let nsec = i64::from_le_bytes(buf[16..24].try_into().unwrap());

        let Some(pos) = self.bos.iter().position(|b| b.handle == handle) else {
            return EINVAL;
        };
        let fence = self.bos[pos].last_fence;
        if fence > self.completed_fence {
            if op & MSM_PREP_NOSYNC != 0 {
                return EAGAIN;
            }
            let timeout_ms = Self::timeout_ms_from_timespec(sec, nsec);
            let rc = self.wait_fence_hw(fence, timeout_ms);
            if rc != 0 {
                return rc;
            }
        }
        if (op & MSM_PREP_READ) != 0 && self.bos[pos].gpu_dirty {
            if let Err(e) = Self::download_bo(&self.bos[pos]) {
                return e;
            }
            self.bos[pos].gpu_dirty = false;
        }
        0
    }

    fn ioctl_cpu_fini(&self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(buf) = rt.rd(i, ptr, 4) else { return EFAULT };
        let handle = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if self.bos.iter().any(|b| b.handle == handle) { 0 } else { EINVAL }
    }

    fn ioctl_gem_submit(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(mut hdr) = rt.rd(i, ptr, 32) else { return EFAULT };
        let nr_bos = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
        let nr_cmds = u32::from_le_bytes(hdr[12..16].try_into().unwrap()) as usize;
        let bos_ptr = u64::from_le_bytes(hdr[16..24].try_into().unwrap()) as Va;
        let cmds_ptr = u64::from_le_bytes(hdr[24..32].try_into().unwrap()) as Va;

        if nr_bos == 0 || nr_bos > 64 || nr_cmds == 0 || nr_cmds > proto::MAX_SUBMIT_CMDS {
            return EINVAL;
        }
        let Some(bos_raw) = rt.rd(i, bos_ptr, nr_bos * 16) else { return EFAULT };
        let Some(cmds_raw) = rt.rd(i, cmds_ptr, nr_cmds * 32) else { return EFAULT };

        // Resolve submit BO table: [(client_bo_idx, submit_flags)].
        let mut submit_bos: Vec<(usize, u32)> = Vec::with_capacity(nr_bos);
        for k in 0..nr_bos {
            let off = k * 16;
            let bflags = u32::from_le_bytes(bos_raw[off..off + 4].try_into().unwrap());
            let handle = u32::from_le_bytes(bos_raw[off + 4..off + 8].try_into().unwrap());
            let Some(pos) = self.bos.iter().position(|b| b.handle == handle) else {
                return EINVAL;
            };
            submit_bos.push((pos, bflags));
        }

        // Parse commands and collect IB1 descriptors.
        let mut ibs = [(0u64, 0u32, 0u32, 0usize, 0u32); proto::MAX_SUBMIT_CMDS];
        for k in 0..nr_cmds {
            let off = k * 32;
            let cmd_type = u32::from_le_bytes(cmds_raw[off..off + 4].try_into().unwrap());
            let submit_idx = u32::from_le_bytes(cmds_raw[off + 4..off + 8].try_into().unwrap()) as usize;
            let submit_off = u32::from_le_bytes(cmds_raw[off + 8..off + 12].try_into().unwrap());
            let size_bytes = u32::from_le_bytes(cmds_raw[off + 12..off + 16].try_into().unwrap());
            if submit_idx >= submit_bos.len() || size_bytes == 0 || (size_bytes & 3) != 0 || (submit_off & 3) != 0 {
                return EINVAL;
            }
            let bo_pos = submit_bos[submit_idx].0;
            let bo = &self.bos[bo_pos];
            let Some(end) = submit_off.checked_add(size_bytes) else { return EINVAL };
            if end > bo.size {
                return EINVAL;
            }
            ibs[k] = (bo.iova + u64::from(submit_off), size_bytes / 4, cmd_type, bo_pos, submit_off);
        }

        // Sync CPU-written BOs (MSM_SUBMIT_BO_READ or flags==0) to GPU DRAM before kicking RB0.
        let mut uploaded = [false; 64];
        for &(bo_pos, bflags) in &submit_bos {
            if bflags == 0 || (bflags & MSM_SUBMIT_BO_READ) != 0 {
                if bo_pos < 64 && uploaded[bo_pos] {
                    continue;
                }
                if let Err(e) = Self::upload_bo(&self.bos[bo_pos], 0, self.bos[bo_pos].size) {
                    return e;
                }
                if bo_pos < 64 {
                    uploaded[bo_pos] = true;
                }
            }
        }
        // Always ensure IB1 command slices themselves are uploaded even if caller omitted READ flag.
        for &(.., dwords, _, bo_pos, submit_off) in &ibs[..nr_cmds] {
            if bo_pos < 64 && uploaded[bo_pos] {
                continue;
            }
            if let Err(e) = Self::upload_bo(&self.bos[bo_pos], submit_off, dwords * 4) {
                return e;
            }
        }

        // Pack IB1 descriptors into shared 64 KiB window and invoke GPU service.
        let win = window_mut();
        if win.len() < nr_cmds * proto::SUBMIT_CMD_BYTES {
            return ENODEV;
        }
        for (k, &(iova, dwords, cmd_type, _, _)) in ibs[..nr_cmds].iter().enumerate() {
            let o = k * proto::SUBMIT_CMD_BYTES;
            win[o..o + 4].copy_from_slice(&(iova as u32).to_le_bytes());
            win[o + 4..o + 8].copy_from_slice(&((iova >> 32) as u32).to_le_bytes());
            win[o + 8..o + 12].copy_from_slice(&dwords.to_le_bytes());
            win[o + 12..o + 16].copy_from_slice(&cmd_type.to_le_bytes());
        }
        let rep = ipc_call(crate::protocol::Message::new(
            proto::OP_SUBMIT,
            nr_cmds as u32,
            0,
        ));
        if rep.op != crate::protocol::OK {
            return EINVAL;
        }
        let fence = rep.key;
        if fence > self.submitted_fence {
            self.submitted_fence = fence;
        }

        for &(bo_pos, bflags) in &submit_bos {
            self.bos[bo_pos].last_fence = fence;
            if bflags == 0 || (bflags & MSM_SUBMIT_BO_WRITE) != 0 {
                self.bos[bo_pos].gpu_dirty = true;
            }
        }

        hdr[4..8].copy_from_slice(&fence.to_le_bytes());
        if rt.wr(i, ptr, &hdr) { 0 } else { EFAULT }
    }

    fn ioctl_wait_fence(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(buf) = rt.rd(i, ptr, 24) else { return EFAULT };
        let fence = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        let sec = i64::from_le_bytes(buf[8..16].try_into().unwrap());
        let nsec = i64::from_le_bytes(buf[16..24].try_into().unwrap());
        let timeout_ms = Self::timeout_ms_from_timespec(sec, nsec);
        self.wait_fence_hw(fence, timeout_ms)
    }

    fn ioctl_submitqueue_new(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(mut buf) = rt.rd(i, ptr, 16) else { return EFAULT };
        let id = self.next_queue;
        self.next_queue = self.next_queue.wrapping_add(1).max(1);
        buf[8..12].copy_from_slice(&id.to_le_bytes());
        if rt.wr(i, ptr, &buf) { 0 } else { EFAULT }
    }

    fn ioctl_violet_present(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        let Some(buf) = rt.rd(i, ptr, 16) else { return EFAULT };
        let handle = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        let y_req = u32::from_le_bytes(buf[4..8].try_into().unwrap());
        let h_req = u32::from_le_bytes(buf[8..12].try_into().unwrap());

        let Some(bo) = self.bos.iter().find(|b| b.handle == handle) else {
            return EINVAL;
        };
        if y_req >= 1600 {
            return EINVAL;
        }
        let h = if h_req == 0 { 1600 - y_req } else { h_req.min(1600 - y_req) };
        if h == 0 {
            return EINVAL;
        }
        let needed = (y_req + h).saturating_mul(720 * 4);
        if bo.size < needed {
            return EINVAL;
        }
        // Drop off-screen presents cleanly (matching /dev/violet/screen present()).
        // (and while Home's swipe moves the app away, as `present` in device.rs: a GPU app that
        // drew every frame over the movement could not be closed)
        if !(rt.focused && rt.foreground == Some(i)) || !rt.app_shown() {
            return 0;
        }
        let Some(surf_idx) = super::scanout::target_gpu(y_req, y_req + h) else {
            return EAGAIN;
        };
        let rep = ipc_call(
            crate::protocol::Message::new(proto::OP_BLIT_2D, bo.handle, surf_idx as u32)
                .with_arg((y_req << 16) | h),
        );
        if rep.op != crate::protocol::OK {
            return EINVAL;
        }
        if rep.key > self.submitted_fence {
            self.submitted_fence = rep.key;
        }
        if rep.key > self.completed_fence {
            self.completed_fence = rep.key;
        }
        super::scanout::wrote(0, y_req, 720, y_req + h);
        let _ = super::scanout::show_gpu();
        0
    }
}

impl Drop for GpuClient {
    fn drop(&mut self) {
        if !present() {
            return;
        }
        for bo in &self.bos {
            let _ = ipc_call(crate::protocol::Message::new(proto::OP_GEM_CLOSE, bo.handle, 0));
        }
        self.bos.clear();
    }
}

/// Cached `(pid, presents, shown)` tags currently held in GPU staging slots
/// (`STAGE_HOME`, `STAGE_APP`, `STAGE_CLOSING`).
static mut STAGE_CACHE: [Option<(u32, u32, u32)>; proto::STAGE_SLOTS] =
    [None; proto::STAGE_SLOTS];

/// True when GPU staging slot `slot` already holds `(pid, presents, shown)`.
pub fn is_staged(slot: u32, pid: u32, presents: u32, shown: u32) -> bool {
    let idx = slot as usize;
    idx < proto::STAGE_SLOTS
        && unsafe { (*core::ptr::addr_of!(STAGE_CACHE))[idx] } == Some((pid, presents, shown))
}

/// Record `(pid, presents, shown)` in GPU staging slot `slot` after a
/// successful `stage_surface`.
pub fn note_staged(slot: u32, pid: u32, presents: u32, shown: u32) {
    let idx = slot as usize;
    if idx < proto::STAGE_SLOTS {
        unsafe { (*core::ptr::addr_of_mut!(STAGE_CACHE))[idx] = Some((pid, presents, shown)) };
    }
}

/// Drop cached staging entries belonging to `pid` (e.g. when a process exits).
pub fn invalidate_pid(pid: u32) {
    let cache = unsafe { &mut *core::ptr::addr_of_mut!(STAGE_CACHE) };
    for entry in cache.iter_mut() {
        if matches!(*entry, Some((p, _, _)) if p == pid) {
            *entry = None;
        }
    }
}

/// Clear all GPU staging cache entries.
pub fn clear_stage_cache() {
    unsafe { *core::ptr::addr_of_mut!(STAGE_CACHE) = [None; proto::STAGE_SLOTS] };
}

/// Stage rows `y0..y0+h` from `OPEN_SURFACE[src_surf]` (`0`/`1`) into GPU-private
/// staging slot `slot` (`STAGE_HOME`, `STAGE_APP`, `STAGE_CLOSING`).
pub fn stage_surface(slot: u32, src_surf: u32, y0: u32, h: u32) -> bool {
    if !present() || slot as usize >= proto::STAGE_SLOTS || src_surf > 1 {
        return false;
    }
    let rep = ipc_call(
        crate::protocol::Message::new(proto::OP_STAGE_SURFACE, slot, src_surf)
            .with_arg((y0 << 16) | (h & 0xffff)),
    );
    if rep.op != crate::protocol::OK {
        unsafe { (*core::ptr::addr_of_mut!(STAGE_CACHE))[slot as usize] = None };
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
    let win = window_mut();
    unsafe {
        core::ptr::write_unaligned(win.as_mut_ptr() as *mut proto::MotionGpuCmd, *cmd);
    }
    let rep = ipc_call(crate::protocol::Message::new(proto::OP_MOTION_COMPOSIT, cmd.dst_surf, 0));
    rep.op == crate::protocol::OK
}
