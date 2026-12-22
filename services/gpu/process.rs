//! Isolated EL0 GPU service (component 30): owns Adreno GPU MMIO, SMMU CB0,
//! and the 48 MiB GPU DRAM window, serving Open Runtime over one endpoint and
//! a 64 KiB shared payload window.

#[path = "proto.rs"]
pub mod proto;

use crate::gpu_backend;
use crate::protocol::{Message, BUSY, DENIED, INVALID, OK};

/// Capability slot of the service's own endpoint (supervisor.c `grant`).
const SLOT_SERVER: u32 = 1;
/// Open Runtime's badge on this endpoint (supervisor.c OPEN_RUNTIME_BADGE).
const OPEN_RUNTIME_BADGE: u32 = 9;
/// Display service's badge on this endpoint (supervisor.c DISPLAY).
const DISPLAY_BADGE: u32 = 5;
/// Bound GPU IRQ notification badge (supervisor.c GPU_IRQ_BADGE).
const GPU_IRQ_BADGE: u32 = 1 << 24;
/// 64 KiB shared window mapped at GPU_OPEN_WINDOW in supervisor.c.
const WINDOW_VA: usize = 0x0930_0000;

fn window() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(WINDOW_VA as *mut u8, proto::WINDOW_BYTES) }
}

static mut GPU: gpu_backend::Gpu = gpu_backend::Gpu::uninit_const();

pub fn run() -> ! {
    let gpu = unsafe { &mut *core::ptr::addr_of_mut!(GPU) };
    gpu.init_in_place();
    loop {
        let (badge, req) = Message::receive(SLOT_SERVER);
        if badge & GPU_IRQ_BADGE != 0 {
            let _ = gpu.on_irq();
            // A notification wakeup carries no caller reply cap.
            if badge == GPU_IRQ_BADGE {
                continue;
            }
        }
        let caller = badge & !GPU_IRQ_BADGE;
        let reply = if caller == OPEN_RUNTIME_BADGE {
            dispatch_open(gpu, &req)
        } else if caller == DISPLAY_BADGE {
            dispatch_display(gpu, &req)
        } else {
            Message::error(DENIED)
        };
        reply.reply();
    }
}

#[inline(never)]
fn dispatch_display(gpu: &mut gpu_backend::Gpu, req: &Message) -> Message {
    match req.op {
        proto::OP_GET_PARAM => match gpu.get_param(req.key) {
            Some(v) => Message::new(OK, req.key, v as u32).with_arg((v >> 32) as u32),
            None => Message::error(INVALID),
        },
        proto::OP_BLIT_2D => {
            // Display may ONLY blit Open surfaces (0/1) -> scanout (0/1) or scanout[src] -> scanout[1-src].
            let y0 = req.arg >> 16;
            let h = req.arg & 0xffff;
            let res = match req.value {
                proto::BLIT_SCANOUT | proto::BLIT_SCANOUT_1 => {
                    let fb_idx = req.value - proto::BLIT_SCANOUT;
                    gpu.blit_surface_to_scanout(req.key, fb_idx, y0, h)
                }
                proto::BLIT_SCANOUT_COPY => gpu.blit_scanout_to_scanout(req.key, y0, h),
                _ => return Message::error(DENIED),
            };
            match res {
                Ok(seqno) => Message::new(OK, seqno, 0),
                Err(code) => Message::error(code),
            }
        }
        _ => Message::error(DENIED),
    }
}

#[inline(never)]
fn dispatch_open(gpu: &mut gpu_backend::Gpu, req: &Message) -> Message {
    match req.op {
        proto::OP_GET_PARAM => match gpu.get_param(req.key) {
            Some(v) => Message::new(OK, req.key, v as u32).with_arg((v >> 32) as u32),
            None => Message::error(INVALID),
        },
        proto::OP_GEM_NEW => match gpu.gem_new(req.key, req.value) {
            Some((handle, iova, aligned_size)) => {
                let mut m = Message::new(OK, handle, iova as u32).with_arg((iova >> 32) as u32);
                m.data[0..4].copy_from_slice(&aligned_size.to_le_bytes());
                m
            }
            None => Message::error(BUSY),
        },
        proto::OP_GEM_CLOSE => {
            if gpu.gem_close(req.key) {
                Message::new(OK, req.key, 0)
            } else {
                Message::error(INVALID)
            }
        }
        proto::OP_BO_WRITE => {
            let len = req.arg as usize;
            if len > proto::WINDOW_BYTES {
                return Message::error(INVALID);
            }
            let win = window();
            if gpu.bo_write(req.key, req.value, &win[..len]) {
                Message::new(OK, req.key, req.arg)
            } else {
                Message::error(INVALID)
            }
        }
        proto::OP_BO_READ => {
            let len = req.arg as usize;
            if len > proto::WINDOW_BYTES {
                return Message::error(INVALID);
            }
            let win = window();
            if gpu.bo_read(req.key, req.value, &mut win[..len]) {
                Message::new(OK, req.key, req.arg)
            } else {
                Message::error(INVALID)
            }
        }
        proto::OP_SUBMIT => {
            #[cfg(gpu_raw_pm4_debug)]
            {
                let nr_cmds = req.key as usize;
                if nr_cmds == 0 || nr_cmds > proto::MAX_SUBMIT_CMDS {
                    return Message::error(INVALID);
                }
                let win = window();
                match gpu.submit(&win[..nr_cmds * proto::SUBMIT_CMD_BYTES], nr_cmds) {
                    Ok((seqno, rptr_wptr, fsr)) => Message::new(OK, seqno, rptr_wptr).with_arg(fsr),
                    Err(code) => Message::error(code),
                }
            }
            #[cfg(not(gpu_raw_pm4_debug))]
            {
                Message::error(DENIED)
            }
        }
        proto::OP_WAIT_FENCE => {
            if !gpu.is_fence_submitted(req.key) {
                return Message::error(INVALID);
            }
            let (ok, done, status, fsr) = gpu.wait_fence(req.key, req.value);
            let op = if ok { OK } else { BUSY };
            Message::new(op, done, status).with_arg(fsr)
        }
        proto::OP_BLIT_2D => {
            // Open Runtime may ONLY blit a validated GEM BO -> Open surface 0 or 1.
            let y0 = req.arg >> 16;
            let h = req.arg & 0xffff;
            if req.value > proto::BLIT_OPEN_SURF1 {
                return Message::error(DENIED);
            }
            match gpu.blit_bo_to_surface(req.key, req.value, y0, h) {
                Ok(seqno) => Message::new(OK, seqno, 0),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_STAGE_SURFACE => {
            let y0 = req.arg >> 16;
            let h = req.arg & 0xffff;
            match gpu.stage_open_surface(req.key, req.value, y0, h) {
                Ok(seqno) => Message::new(OK, seqno, 0),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_MOTION_COMPOSIT => {
            let cmd = unsafe {
                core::ptr::read_unaligned(window().as_ptr() as *const proto::MotionGpuCmd)
            };
            match gpu.motion_composite(&cmd) {
                Ok(seqno) => Message::new(OK, seqno, 0),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_GET_CAPS => {
            match gpu.get_3d_caps() {
                Ok(caps) => {
                    let win = window();
                    unsafe {
                        core::ptr::write_unaligned(win.as_mut_ptr() as *mut proto::Gpu3dCaps, caps);
                    }
                    Message::new(OK, 0, 0)
                }
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_CREATE_BUF => {
            match gpu.create_buf(req.key, req.value, req.arg) {
                Ok((handle, aligned)) => Message::new(OK, handle, aligned),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_UPLOAD_BUF => {
            let len = u32::from_le_bytes([req.data[0], req.data[1], req.data[2], req.data[3]]) as usize;
            if len > proto::WINDOW_BYTES {
                return Message::error(INVALID);
            }
            let win = window();
            match gpu.upload_buf(req.key, req.value, req.arg, &win[..len]) {
                Ok(()) => Message::new(OK, req.value, len as u32),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_CREATE_TEX => {
            let w = req.value >> 16;
            let h = req.value & 0xffff;
            match gpu.create_tex(req.key, w, h, req.arg) {
                Ok((handle, pitch)) => Message::new(OK, handle, pitch),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_UPLOAD_TEX => {
            let y0 = req.arg >> 16;
            let rows = req.arg & 0xffff;
            let len = u32::from_le_bytes([req.data[0], req.data[1], req.data[2], req.data[3]]) as usize;
            if len > proto::WINDOW_BYTES {
                return Message::error(INVALID);
            }
            let win = window();
            match gpu.upload_tex(req.key, req.value, y0, rows, &win[..len]) {
                Ok(()) => Message::new(OK, req.value, rows),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_CREATE_TARGET => {
            let w = req.value >> 16;
            let h = req.value & 0xffff;
            match gpu.create_target(req.key, w, h, req.arg) {
                Ok(handle) => Message::new(OK, handle, 0),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_SUBMIT_PASS => {
            let len = req.arg as usize;
            if len > proto::WINDOW_BYTES {
                return Message::error(INVALID);
            }
            let win = window();
            match gpu.submit_pass(req.key, req.value, &win[..len]) {
                Ok((seqno, gpu_us)) => Message::new(OK, seqno, gpu_us),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_PRESENT_TARGET => {
            let y0 = u32::from_le_bytes([req.data[0], req.data[1], req.data[2], req.data[3]]);
            let h = u32::from_le_bytes([req.data[4], req.data[5], req.data[6], req.data[7]]);
            match gpu.present_target(req.key, req.value, req.arg, y0, h) {
                Ok(seqno) => Message::new(OK, seqno, 0),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_DESTROY_HANDLE => {
            match gpu.destroy_handle(req.key, req.value) {
                Ok(()) => Message::new(OK, req.value, 0),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_DESTROY_CLIENT => {
            match gpu.destroy_client(req.key) {
                Ok(()) => Message::new(OK, req.key, 0),
                Err(code) => Message::error(code),
            }
        }
        proto::OP_3D_GET_STATS => {
            match gpu.get_3d_stats() {
                Ok(stats) => {
                    let win = window();
                    unsafe {
                        core::ptr::write_unaligned(win.as_mut_ptr() as *mut proto::Gpu3dStats, stats);
                    }
                    Message::new(OK, 0, 0)
                }
                Err(code) => Message::error(code),
            }
        }
        _ => Message::error(INVALID),
    }
}
