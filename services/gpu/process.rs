//! Isolated EL0 GPU service (component 30): owns Adreno GPU MMIO, SMMU CB0,
//! and the 48 MiB GPU DRAM window, serving Open Runtime over one endpoint and
//! a 64 KiB shared payload window.

#[path = "proto.rs"]
pub mod proto;

use crate::gpu_backend;
#[cfg(fogona_vulkan)]
#[path="lifetime.rs"]mod lifetime;
use crate::protocol::{Message, BUSY, DENIED, INVALID, OFFLINE, OK};

/// Capability slot of the service's own endpoint (supervisor.c `grant`).
const SLOT_SERVER: u32 = 1;
/// Open Runtime's badge on this endpoint (supervisor.c OPEN_RUNTIME_BADGE).
const OPEN_RUNTIME_BADGE: u32 = 9;
/// Display service's badge on this endpoint (supervisor.c DISPLAY).
const DISPLAY_BADGE: u32 = 5;
/// Bound GPU IRQ notification badge (supervisor.c GPU_IRQ_BADGE).
const GPU_IRQ_BADGE: u32 = 1 << 24;
/// Existing timekeeper fallback on the same bound notification.
const GPU_TIMER_BADGE: u32 = 1 << 25;
/// 64 KiB shared window mapped at GPU_OPEN_WINDOW in supervisor.c.
const WINDOW_VA: usize = 0x0930_0000;

#[cfg(test)]
use gpu_backend::window;
#[cfg(not(test))]
fn window() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(WINDOW_VA as *mut u8, proto::WINDOW_BYTES) }
}

#[cfg(fogona_vulkan)]
impl lifetime::Backend for gpu_backend::Gpu{
 fn generation(&self)->u32{self.lifetime_generation()}
 fn ready(&self)->bool{self.lifetime_ready()}
 fn invalidate(&mut self){self.invalidate_lifetime();}
 fn blamed(&mut self)->u32{self.take_blamed()}
}

static mut GPU: gpu_backend::Gpu = gpu_backend::Gpu::uninit_const();
/// Starts of this thread: the supervisor starts it again at its entry after
/// a fault (supervisor.c `gpu_warm_restart`), with memory as the fault left it.
static STARTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Whether a caller is waiting in `REPLY_SLOT` when a fault hits.
static SERVING_CALLER: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn run() -> ! {
    let warm = STARTS.fetch_add(1, core::sync::atomic::Ordering::Relaxed) > 0;
    let gpu = unsafe { &mut *core::ptr::addr_of_mut!(GPU) };
    // The service before may have ended asleep, with the clock closed.
    #[cfg(fogona_gpu_governor)]
    gpu_backend::Gpu::wake();
    if warm {
        // Not by way of this thread's stack, which is smaller than two of it.
        static FRESH: gpu_backend::Gpu = gpu_backend::Gpu::uninit_const();
        unsafe { core::ptr::copy_nonoverlapping(&raw const FRESH, gpu, 1) };
        #[cfg(fogona_vulkan)]
        gpu.init_after_fault();
        #[cfg(not(fogona_vulkan))]
        {
            #[cfg(fogona_gpu_governor)]
            gpu.governor_start();
            gpu.init_in_place();
        }
        // Only unblock a waiting caller after hardware quiescence/isolation has
        // been attempted so no caller can reuse a surface under active DMA.
        if SERVING_CALLER.swap(false, core::sync::atomic::Ordering::Relaxed) {
            Message::error(OFFLINE).reply();
        }
    } else {
        #[cfg(fogona_gpu_governor)]
        gpu.governor_start();
        gpu.init_in_place();
        // The first start of this process is not always the GPU's: when the
        // supervisor has wired the system anew, the GPU is as the service before
        // left it, halted and in a dead game's address space if that one failed.
        #[cfg(fogona_vulkan)]
        if !gpu.lifetime_ready() {
            gpu.init_after_fault();
        }
    }
    let mut turns = Turns::new();
    loop {
        #[cfg(fogona_gpu_governor)]
        gpu.rest();
        let (badge, req) = Message::receive(SLOT_SERVER);
        #[cfg(fogona_gpu_governor)]
        gpu_backend::Gpu::wake();
        let notification_only = badge & !(GPU_IRQ_BADGE | GPU_TIMER_BADGE) == 0
            && badge & (GPU_IRQ_BADGE | GPU_TIMER_BADGE) != 0;
        if !notification_only {
            SERVING_CALLER.store(true, core::sync::atomic::Ordering::Relaxed);
        }
        if let Some(reply) = turns.turn(gpu, badge, &req) {
            reply.reply();
            SERVING_CALLER.store(false, core::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// What the loop keeps from one receive to the next.
pub struct Turns {
    #[cfg(fogona_vulkan)]
    lifetime: lifetime::Service,
    #[cfg(fogona_vulkan)]
    pending_key: Option<(u32, u32, [u8; 65])>,
}
impl Turns {
    pub const fn new() -> Self {
        Self {
            #[cfg(fogona_vulkan)]
            lifetime: lifetime::Service::new(),
            #[cfg(fogona_vulkan)]
            pending_key: None,
        }
    }
    /// Everything between a receive and its reply. None: only the
    /// notification woke the service, and nobody waits for an answer.
    #[inline(always)]
    pub fn turn(&mut self, gpu: &mut gpu_backend::Gpu, badge: u32, req: &Message) -> Option<Message> {
        if badge & GPU_IRQ_BADGE != 0 {
            let _ = gpu.on_irq();
        }
        // On every wake, a caller's too, and before anything that could
        // re-arm the error interrupts this reads.
        #[cfg(fogona_vulkan)]
        gpu.flight_step(badge);
        // The supervisor signals the timer's badge when its ceiling moves.
        #[cfg(fogona_gpu_governor)]
        gpu.govern();
        // Timer/IRQ notifications carry no caller reply cap. A late timer
        // after a completed call must never become a fabricated client call.
        let caller = badge & !(GPU_IRQ_BADGE | GPU_TIMER_BADGE);
        if caller == 0 && badge & (GPU_IRQ_BADGE | GPU_TIMER_BADGE) != 0 { return None; }
        #[cfg(fogona_vulkan)]
        gpu.mend();
        #[cfg(fogona_gpu_rate_diag)]
        let started = gpu_backend::gpu_meter::start();
        #[cfg(fogona_gpu_governor)]
        gpu.governor_call(caller == OPEN_RUNTIME_BADGE, req.op, req.key);
        let reply = if caller == OPEN_RUNTIME_BADGE {
            #[cfg(fogona_vulkan)]
            {
                // The app's own commands, not a copy the system makes for it.
                let own = matches!(req.op, proto::OP_VK_PLAY | proto::OP_3D_SUBMIT_PASS);
                gpu.serving(if own { req.key } else { 0 });
                // A full-sized shader fills the IPC window. Transfer the key
                // separately, consuming it even on errors or intervening calls.
                let pending = self.pending_key.take();
                let reply = self.lifetime.dispatch(gpu, req, |gpu, req| {
                    if req.op == proto::OP_VK_PAIR_KEY {
                        if gpu.refuses(req.op) { return Message::error(BUSY); }
                        let mut point = [0; 65];
                        point.copy_from_slice(&window()[..65]);
                        if point[0] != 4 || req.arg != 65 {
                            return Message::error(INVALID);
                        }
                        self.pending_key = Some((req.key, req.value, point));
                        return Message::new(OK, req.key, 0);
                    }
                    let developer = pending.as_ref().and_then(|(client, target, point)| {
                        (req.op == proto::OP_VK_LOAD_PROGRAM && req.data[0] == 1
                            && (*client, *target) == (req.key, req.value)).then_some(point)
                    });
                    dispatch_open(gpu, req, developer)
                });
                gpu.serving(0);
                reply
            }
            #[cfg(not(fogona_vulkan))]{dispatch_open(gpu,req,None)}
        } else if caller == DISPLAY_BADGE {
            dispatch_display(gpu, req)
        } else {
            Message::error(DENIED)
        };
        // A picture went to the screen: by a copy, or drawn there.
        #[cfg(fogona_gpu_rate_diag)]
        let shown = req.op == proto::OP_3D_PRESENT_TARGET || req.op == proto::OP_VK_SHOWN;
        // A mesh draw that started is counted when it retires.
        #[cfg(fogona_gpu_rate_diag)]
        if !(req.op == proto::OP_VK_PLAY && req.arg == 6 && reply.op == OK) {
            gpu_backend::gpu_meter::finish(started, req.op == proto::OP_VK_PLAY, shown);
        }
        // A synchronous fence wait can consume the same timer badge as
        // the supervisor's signal. Look after it, before sleeping.
        #[cfg(fogona_gpu_governor)]
        {
            gpu.governor_done(caller == OPEN_RUNTIME_BADGE, req.op, req.key, reply.op == OK);
            gpu.govern();
        }
        Some(reply)
    }
}

#[inline(never)]
fn dispatch_display(gpu: &mut gpu_backend::Gpu, req: &Message) -> Message {
    // Display makes the copy itself when it is told BUSY.
    #[cfg(fogona_vulkan)]
    if gpu.refuses(req.op) {
        if req.op == proto::OP_BLIT_2D {
            gpu.refused_blits = gpu.refused_blits.wrapping_add(1);
        }
        return Message::error(BUSY);
    }
    match req.op {
        proto::OP_GET_PARAM => match gpu.get_param(req.key) {
            Some(v) => Message::new(OK, req.key, v as u32).with_arg((v >> 32) as u32),
            None => Message::error(INVALID),
        },
        proto::OP_BLIT_2D => {
            // Display may ONLY blit Open surfaces (0..=2) -> scanout (0/1) or scanout[src] -> scanout[1-src].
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
fn dispatch_open(gpu: &mut gpu_backend::Gpu, req: &Message, _developer: Option<&[u8; 65]>) -> Message {
    #[cfg(fogona_vulkan)]
    if gpu.refuses(req.op) {
        return Message::error(BUSY);
    }
    match req.op {
        proto::OP_GET_PARAM => match gpu.get_param(req.key) {
            Some(v) => Message::new(OK, req.key, v as u32).with_arg((v >> 32) as u32),
            None => Message::error(INVALID),
        },
        // Nothing in the tree sends the GEM, BO and fence calls. Vulkan builds leave
        // them out to keep this service within its code pages.
        #[cfg(not(fogona_vulkan))]
        proto::OP_GEM_NEW => match gpu.gem_new(req.key, req.value) {
            Some((handle, iova, aligned_size)) => {
                let mut m = Message::new(OK, handle, iova as u32).with_arg((iova >> 32) as u32);
                m.data[0..4].copy_from_slice(&aligned_size.to_le_bytes());
                m
            }
            None => Message::error(BUSY),
        },
        #[cfg(not(fogona_vulkan))]
        proto::OP_GEM_CLOSE => {
            if gpu.gem_close(req.key) {
                Message::new(OK, req.key, 0)
            } else {
                Message::error(INVALID)
            }
        }
        #[cfg(not(fogona_vulkan))]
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
        #[cfg(not(fogona_vulkan))]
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
        #[cfg(not(fogona_vulkan))]
        proto::OP_WAIT_FENCE => {
            if !gpu.is_fence_submitted(req.key) {
                return Message::error(INVALID);
            }
            let (ok, done, status, fsr) = gpu.wait_fence(req.key, req.value);
            let op = if ok { OK } else { BUSY };
            Message::new(op, done, status).with_arg(fsr)
        }
        #[cfg(not(fogona_vulkan))]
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
        // The two that compose Home's motion on the GPU. Not in an image whose Open Runtime draws applications that open and close
        // by itself (image/packages/build.py `cpu_motion`).
        #[cfg(not(cpu_motion))]
        proto::OP_STAGE_SURFACE => {
            let y0 = req.arg >> 16;
            let h = req.arg & 0xffff;
            match gpu.stage_open_surface(req.key, req.value, y0, h) {
                Ok(seqno) => Message::new(OK, seqno, 0),
                Err(code) => Message::error(code),
            }
        }
        #[cfg(not(cpu_motion))]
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
        #[cfg(fogona_vulkan)]
        proto::OP_VK_MESH_DATA => {
            let n = req.arg as usize;
            if n == 0 || n > proto::WINDOW_BYTES - 8 {
                return Message::error(INVALID);
            }
            let w = window();
            let off = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
            let result = if off < 0x40000 {
                gpu.mesh_chunk(req.key, req.value, off, &w[8..8 + n])
            } else {
                gpu.mesh_write(req.key, req.value, off, &w[8..8 + n])
            };
            match result {
                Ok(()) => Message::new(OK, req.value, req.arg),
                Err(code) => Message::error(code),
            }
        }
        #[cfg(fogona_vulkan)]
        proto::OP_VK_PLAY if req.arg == 6 && req.data[0] == proto::VK_PLAY_ASYNC => {
            match gpu.mesh_submit_to(req.key, req.value, u32::from(req.data[1])) {
                Ok((seq, direct)) => {
                    Message::new(OK, seq, 0).with_arg(proto::VK_IN_FLIGHT | if direct { proto::VK_DIRECT } else { 0 })
                }
                Err(code) => Message::error(code),
            }
        }
        #[cfg(fogona_vulkan)]
        proto::OP_VK_RECALL => match gpu.recall_target(req.key, req.value, req.arg) {
            Ok(seq) => Message::new(OK, seq, 0),
            Err(code) => Message::error(code),
        },
        #[cfg(fogona_vulkan)]
        proto::OP_VK_PLAY if req.arg == 6 => match gpu.mesh_draw_sync(req.key, req.value) {
            Ok((seq, sample)) => Message::new(OK, seq, sample),
            Err(code) => Message::error(code),
        },
        #[cfg(fogona_vulkan)]
        proto::OP_VK_SHOWN => Message::new(OK, req.key, 0),
        #[cfg(fogona_vulkan)]
        proto::OP_VK_POLL => match gpu.mesh_poll(req.key, req.value) {
            Ok(d) => {
                let mut m = Message::new(OK, d.seq, d.sample);
                for (b, v) in m.data.chunks_exact_mut(4).zip([d.gpu_us, d.retire_us, gpu.refused_blits]) {
                    b.copy_from_slice(&v.to_le_bytes());
                }
                m
            }
            Err(code) => Message::error(code),
        },
        #[cfg(fogona_vulkan)]
        proto::OP_VK_PLAY if gpu.mesh_reserved(req.key) => Message::error(INVALID),
        #[cfg(fogona_vulkan)]
        proto::OP_VK_PLAY => match gpu.play(req.key, req.value, req.arg, &window()[..64]) {
            Ok((seq, sample)) => Message::new(OK, seq, sample),
            Err(code) => Message::error(code),
        },
        #[cfg(fogona_vulkan)]
        proto::OP_VK_LOAD_PROGRAM => {
            let len = req.arg as usize;
            if len == 0 || len > proto::WINDOW_BYTES {
                return Message::error(INVALID);
            }
            // Open Runtime owns this window and is blocked in its synchronous
            // call until reply. Apps cannot map it. Validate/copy in load_program;
            // never retain this slice after returning to the service loop.
            let data = &window()[..len];
            let result = if data.starts_with(b"VKM2A610")
                || data.starts_with(b"VKM3A610")
                || data.starts_with(b"VKM4A610")
                || data.starts_with(b"VKM5A610")
                || data.starts_with(b"VKM6A610")
            {
                gpu.mesh_open(req.key, req.value, data, _developer)
            } else if gpu.mesh_reserved(req.key) {
                Err(INVALID)
            } else {
                gpu.load_program(req.key, req.value, data, _developer)
            };
            match result {
                Ok(local) => {
                    let mut reply = Message::new(OK, req.value, len as u32);
                    reply.data[0] = u8::from(local);
                    reply
                }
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
