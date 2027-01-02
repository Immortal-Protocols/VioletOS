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
//!   Exhausting the boot's identity space makes new GPU opens fail with EBUSY;
//!   closing descriptors never recycles an identity.
//! - Buffers and textures are uploaded explicitly via chunked `<= 64 KiB` IPCs
//!   (upload once; never re-uploaded per frame). Render targets live purely in
//!   GPU DRAM with zero Open Runtime `Shm` allocation.
//! - Zero `page_map` or `pool.cap` calls occur here (`test_open_contain.py`).

use super::syscall::{EACCES, EAGAIN, EBUSY, EFAULT, EINVAL, ENODEV, ENOMEM, ENOTTY};
use super::vma::Va;
use super::Runtime;
use alloc::vec::Vec;
#[cfg(all(target_os = "none", not(any(small_catalog, moto_board))))]
use core::sync::atomic::AtomicBool;
use core::sync::atomic::{AtomicU32, Ordering};

#[path = "../../services/gpu/proto.rs"]
pub mod proto;
#[path = "../../services/gpu/ownership.rs"]
pub mod ownership;
#[path="../../services/gpu/lifetime.rs"]mod gpu_lifetime;
#[path="gpu_generation.rs"]mod gpu_generation;
#[cfg(any(fogona_vulkan, test))]
#[path = "gpu_lane.rs"]
pub mod gpu_lane;

use super::services::{gfx as q, Call, Req};

/// Narrow kernel/hardware edge for GPU IPC and scanout handoff:
/// `SLOT_GPU` + `GPU_WINDOW` + `scanout` on the phone, an in-memory fake GPU
/// service + Display handoff on the host (`tests/integration`).
pub trait Link {
    fn lifetime_protocol(&self)->bool{false}
    fn probe(&mut self) -> bool;
    #[cfg(target_os = "none")]
    fn call(&mut self, m: Call) -> crate::protocol::Message;
    /// On a host, a link takes the message itself (`raw`), and the tests that
    /// play a runtime that ignores services.rs send through that.
    #[cfg(not(target_os = "none"))]
    fn call(&mut self, m: Call) -> crate::protocol::Message {
        self.raw(m.m())
    }
    #[cfg(not(target_os = "none"))]
    fn raw(&mut self, m: crate::protocol::Message) -> crate::protocol::Message;

    fn window(&mut self) -> &mut [u8];
    fn target_gpu(&mut self, y0: u32, y1: u32) -> Option<usize>;
    fn wrote(&mut self, x0: u32, y0: u32, x1: u32, y1: u32);
    fn show_gpu(&mut self) -> Option<u32>;
    // For a picture drawn straight into a surface (scanout.rs says what each does).
    fn free(&mut self) -> Option<usize> { None }
    fn target_early(&mut self, _y0: u32, _y1: u32) -> Option<usize> { None }
    fn may_show(&mut self) -> bool { true }
    fn spare(&mut self) -> Option<usize> { None }
    fn take_spare(&mut self) {}
    fn failed(&mut self, _failed: bool) {}
    fn back(&mut self) -> usize { 0 }
    fn abandon(&mut self, _y0: u32, _y1: u32) {}
    fn pixel(&mut self, _surface: usize, _x: u32, _y: u32) -> u32 { 0 }
    fn clear_edges(&mut self, _surface: usize) {}
}

#[cfg(target_os = "none")]
mod wire {
    use super::super::services;
    use super::super::{scanout, sys};
    use super::{proto, Link};

    pub struct Wire;

    impl Link for Wire {
        fn lifetime_protocol(&self)->bool{cfg!(fogona_vulkan)}
        fn probe(&mut self) -> bool {
            #[cfg(not(any(small_catalog, moto_board)))]
            {
                sys::gpu_probe()
            }
            #[cfg(any(small_catalog, moto_board))]
            {
                false
            }
        }
        fn call(&mut self, m: super::Call) -> crate::protocol::Message {
            services::call(m)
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
        #[cfg(fogona_vulkan)]
        fn free(&mut self) -> Option<usize> {
            scanout::free()
        }
        #[cfg(fogona_vulkan)]
        fn target_early(&mut self, y0: u32, y1: u32) -> Option<usize> {
            scanout::target_early(y0, y1)
        }
        #[cfg(fogona_vulkan)]
        fn may_show(&mut self) -> bool {
            scanout::may_show()
        }
        #[cfg(fogona_vulkan)]
        fn spare(&mut self) -> Option<usize> {
            scanout::spare()
        }
        #[cfg(fogona_vulkan)]
        fn take_spare(&mut self) {
            scanout::take_spare()
        }
        #[cfg(fogona_vulkan)]
        fn failed(&mut self, failed: bool) {
            scanout::failed(failed)
        }
        #[cfg(fogona_vulkan)]
        fn back(&mut self) -> usize {
            scanout::back()
        }
        #[cfg(fogona_vulkan)]
        fn abandon(&mut self, y0: u32, y1: u32) {
            scanout::abandon(y0, y1)
        }
        #[cfg(fogona_vulkan)]
        fn pixel(&mut self, surface: usize, x: u32, y: u32) -> u32 {
            scanout::pixel(surface, x, y)
        }
        #[cfg(fogona_vulkan)]
        fn clear_edges(&mut self, surface: usize) {
            scanout::clear_edges(surface)
        }
    }

    pub fn with<R>(f: impl FnOnce(&mut dyn Link) -> R) -> R {
        f(&mut Wire)
    }
}

#[cfg(not(target_os = "none"))]
pub mod host {
    use super::{proto, Link, AtomicU32, Ordering};
    use std::cell::{Cell, RefCell};

    struct Offline;
    impl Link for Offline {
        fn probe(&mut self) -> bool {
            false
        }
        fn raw(&mut self, _m: crate::protocol::Message) -> crate::protocol::Message {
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
        static OWNERSHIP: RefCell<super::ownership::Registry> = const { RefCell::new(super::ownership::Registry::new()) };
        #[cfg(fogona_vulkan)]
        static LANE: RefCell<super::gpu_lane::Lane> = const { RefCell::new(super::gpu_lane::Lane::new()) };
        static PRESENT: Cell<bool> = const { Cell::new(false) };
        static NEXT_CLIENT_ID: AtomicU32 = const { AtomicU32::new(1) };
        static STAGE: RefCell<[Option<(u32, u32, u32)>; proto::STAGE_SLOTS]> =
            const { RefCell::new([None; proto::STAGE_SLOTS]) };
    }

    /// Install a fake GPU service for this test thread and probe it.
    pub fn set(link: Box<dyn Link>) -> bool {
        LINK.with(|l| *l.borrow_mut() = Some(link));
        OWNERSHIP.with(|o| *o.borrow_mut()=super::ownership::Registry::new());
        super::gpu_generation::clear();
        #[cfg(fogona_vulkan)]
        LANE.with(|l| *l.borrow_mut() = super::gpu_lane::Lane::new());
        NEXT_CLIENT_ID.with(|n| n.store(1, Ordering::Relaxed));
        STAGE.with(|s| *s.borrow_mut() = [None; proto::STAGE_SLOTS]);
        super::probe()
    }

    /// Remove any fake GPU service on this test thread (used by `World::boot`).
    pub fn clear() {
        LINK.with(|l| *l.borrow_mut() = None);
        OWNERSHIP.with(|o| *o.borrow_mut()=super::ownership::Registry::new());
        super::gpu_generation::clear();
        #[cfg(fogona_vulkan)]
        LANE.with(|l| *l.borrow_mut() = super::gpu_lane::Lane::new());
        PRESENT.with(|p| p.set(false));
        NEXT_CLIENT_ID.with(|n| n.store(1, Ordering::Relaxed));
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

    pub(super) fn ownership<R>(f:impl FnOnce(&mut super::ownership::Registry)->R)->R{OWNERSHIP.with(|o|f(&mut o.borrow_mut()))}

    #[cfg(fogona_vulkan)]
    pub(super) fn lane<R>(f: impl FnOnce(&mut super::gpu_lane::Lane) -> R) -> R {
        LANE.with(|l| f(&mut l.borrow_mut()))
    }

    pub(super) fn set_present(v: bool) {
        PRESENT.with(|p| p.set(v));
    }

    pub(super) fn get_present() -> bool {
        PRESENT.with(|p| p.get())
    }

    pub(super) fn alloc_client_id() -> Option<u32> {
        NEXT_CLIENT_ID.with(super::take_client_id)
    }

    /// Boundary injection for exhaustion tests; never part of the phone build.
    #[cfg(test)]
    pub fn set_next_client_id(next: u32) {
        NEXT_CLIENT_ID.with(|n| n.store(next, Ordering::Relaxed));
    }

    pub(super) fn with_stage<R>(f: impl FnOnce(&mut [Option<(u32, u32, u32)>; proto::STAGE_SLOTS]) -> R) -> R {
        STAGE.with(|s| f(&mut s.borrow_mut()))
    }
}

#[cfg(target_os = "none")]
use wire::with as raw_with_link;
#[cfg(not(target_os = "none"))]
use host::with as raw_with_link;

struct LifetimeLink<'a>{inner:&'a mut dyn Link}
impl Link for LifetimeLink<'_>{
 fn lifetime_protocol(&self)->bool{true}
 fn probe(&mut self)->bool{self.inner.probe()}
 fn call(&mut self,request:Call)->crate::protocol::Message{
  // What goes out is this request, or the exchange's own question about the service's generation.
  let result=gpu_generation::with_client(|state|state.exchange(request.m(),|binding,m|self.inner.call(if binding{q::OP_GET_PARAM.over(m)}else{request.req().over(m)})));
  if result.invalidate{
   backend_lost();
   // Only what the service says: a call can be refused for a copy of Display's.
   #[cfg(fogona_vulkan)]
   if result.blamed!=0{with_ownership(|r|r.failed(result.blamed,super::sys::now_ns()));}
   // Release any held Stage::Drawn direct-scanout surface immediately using
   // self.inner (avoiding re-entering with_link). Stage::Drawing is left for
   // poll_flight -> lose_picture so its surface is spoiled first.
   #[cfg(fogona_vulkan)]
   if let Some(p) = with_lane(|l| {
    let drop = l.picture.is_some_and(|p| p.stage != gpu_lane::Stage::Drawing && !live(p.client));
    if drop { l.picture.take() } else { None }
   }) {
    if p.stage != gpu_lane::Stage::Shown {
     self.inner.abandon(p.top, LINES);
    }
   }
  }
  result.reply
 }
 #[cfg(not(target_os="none"))]
 fn raw(&mut self,m:crate::protocol::Message)->crate::protocol::Message{self.inner.raw(m)}
 fn window(&mut self)->&mut[u8]{self.inner.window()}
 fn target_gpu(&mut self,y0:u32,y1:u32)->Option<usize>{self.inner.target_gpu(y0,y1)}
 fn wrote(&mut self,x0:u32,y0:u32,x1:u32,y1:u32){self.inner.wrote(x0,y0,x1,y1)}
 fn show_gpu(&mut self)->Option<u32>{self.inner.show_gpu()}
 fn free(&mut self)->Option<usize>{self.inner.free()}
 fn target_early(&mut self,y0:u32,y1:u32)->Option<usize>{self.inner.target_early(y0,y1)}
 fn may_show(&mut self)->bool{self.inner.may_show()}
 fn spare(&mut self)->Option<usize>{self.inner.spare()}
 fn take_spare(&mut self){self.inner.take_spare()}
 fn failed(&mut self,failed:bool){self.inner.failed(failed)}
 fn back(&mut self)->usize{self.inner.back()}
 fn abandon(&mut self,y0:u32,y1:u32){self.inner.abandon(y0,y1)}
 fn pixel(&mut self,surface:usize,x:u32,y:u32)->u32{self.inner.pixel(surface,x,y)}
 fn clear_edges(&mut self,surface:usize){self.inner.clear_edges(surface)}
}
fn with_link<R>(f:impl FnOnce(&mut dyn Link)->R)->R{raw_with_link(|inner|{if inner.lifetime_protocol(){f(&mut LifetimeLink{inner})}else{f(inner)}})}

/// Bytes for the next call, into the window. False: it has no room.
#[inline(never)]
fn to_window(bytes: &[u8]) -> bool {
    with_link(|l| l.window().get_mut(..bytes.len()).map(|w| w.copy_from_slice(bytes)).is_some())
}
/// One call without data. (Kept out of line: it is made in many places.)
#[inline(never)]
fn ask(op: Req, key: u32, value: u32, arg: u32) -> crate::protocol::Message {
    with_link(|l| l.call(op.with(key, value).with_arg(arg)))
}

#[cfg(all(target_os = "none", not(any(small_catalog, moto_board))))]
static PRESENT: AtomicBool = AtomicBool::new(false);

/// Probe `SLOT_GPU` once at Open Runtime startup. Returns true only when the
/// optional GPU service (component 30) is wired and reports an active GPU.
pub fn probe() -> bool {
    #[cfg(any(small_catalog, moto_board))]
    {
        false
    }
    #[cfg(not(any(small_catalog, moto_board)))]
    {
        let ok = with_link(|l| {
            if !l.probe() {
                return false;
            }
            let rep = l.call(q::OP_GET_PARAM.with(proto::MSM_PARAM_CHIP_ID,
                0,
            ));
            rep.op == crate::protocol::OK && rep.value != 0
        });
        if !ok{backend_lost();}
        #[cfg(target_os = "none")]
        PRESENT.store(ok, Ordering::Relaxed);
        #[cfg(not(target_os = "none"))]
        host::set_present(ok);
        ok
    }
}

#[inline(always)]
pub fn present() -> bool {
    #[cfg(any(small_catalog, moto_board))]
    {
        false
    }
    #[cfg(all(target_os = "none", not(any(small_catalog, moto_board))))]
    {
        PRESENT.load(Ordering::Relaxed)
    }
    #[cfg(all(not(target_os = "none"), not(any(small_catalog, moto_board))))]
    {
        host::get_present()
    }
}

/// Zero means permanently exhausted. Once issued, an identity is never reused
/// during this runtime boot, even if service-side cleanup fails.
fn take_client_id(next: &AtomicU32) -> Option<u32> {
    let mut id = next.load(Ordering::Relaxed);
    loop {
        if id == 0 { return None; }
        let following = id.checked_add(1).unwrap_or(0);
        match next.compare_exchange_weak(id, following, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Some(id),
            Err(current) => id = current,
        }
    }
}

fn alloc_client_id() -> Option<u32> {
    #[cfg(all(target_os = "none", not(any(small_catalog, moto_board))))]
    {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        take_client_id(&NEXT)
    }
    #[cfg(all(target_os = "none", any(small_catalog, moto_board)))]
    {
        // No GPU service here (the 32-bit QEMU image, the Moto G Pure): nothing opens this device.
        None
    }
    #[cfg(not(target_os = "none"))]
    {
        host::alloc_client_id()
    }
}

#[cfg(target_os="none")]
static mut OWNERSHIP:ownership::Registry=ownership::Registry::new();
fn with_ownership<R>(f:impl FnOnce(&mut ownership::Registry)->R)->R{
 #[cfg(target_os="none")] {unsafe{f(&mut *core::ptr::addr_of_mut!(OWNERSHIP))}}
 #[cfg(not(target_os="none"))] {host::ownership(f)}
}
/// Called before delivering focus-loss or parking threads. Legacy structured
/// resources remain owned for descriptor-retaining apps; Vulkan leases retire.
pub fn suspend_owner(owner:usize){with_ownership(|r|r.suspend(owner));#[cfg(fogona_vulkan)]sweep();}
pub fn backend_lost(){with_ownership(|r|r.backend_lost());clear_stage_cache();}
pub fn resume_owner(owner:usize){with_ownership(|r|r.resume(owner));}
impl Runtime {
    /// App `i` was just started (`launch`), by app `caller` or by the system.
    /// A person starts it again with a clean slate, also when a process of its
    /// last run is still there: through Home, Settings or the Agent, or the
    /// system itself. No other app gives one, to itself or to another.
    pub fn gpu_started(&self, i: usize, caller: Option<usize>) {
        let person = caller.is_none_or(|c| self.apps[c].is_some() && self.subject(c).role & super::shield::ROLE_CORE != 0);
        if let Some(a) = self.apps[i].as_ref().filter(|_| person) {
            with_ownership(|r| r.forgive(&a.owner));
        }
    }
    /// App `i` ends (`reap`). The last process of an app takes its failures along.
    pub fn gpu_ended(&self, i: usize) {
        close_owner(i);
        let Some(a) = self.apps[i].as_ref() else { return };
        if !self.apps.iter().enumerate().any(|(n, b)| n != i && b.as_ref().is_some_and(|b| b.owner == a.owner)) {
            with_ownership(|r| r.forgive(&a.owner));
        }
    }
}
/// Nobody asked for an app that is started ahead (mod.rs `warm_tick`): one
/// whose draw failed, and that left a process, waits for a person.
pub fn has_failed(account:&str)->bool{with_ownership(|r|r.has_failed(account))}
#[cfg(fogona_vulkan)]
pub(super) fn revoke_developer_games() {
    with_ownership(|r| r.retire_developer_games());
    retry_retirements();
}
pub fn close_owner(owner:usize){with_ownership(|r|r.close_owner(owner));retry_retirements();}
/// Never infer successful cleanup from timeout/OFFLINE. Keep failed IDs pinned.
pub fn retry_retirements(){
 #[cfg(fogona_vulkan)]
 sweep();
 // (While a draw is out the service refuses a destroy: `gpu_tick` comes back here.)
 if !present()||lane_busy(){return}
 let pending=with_ownership(|r|r.retry_batch());
 for id in pending{if id==0{break}let ok=ask(q::OP_3D_DESTROY_CLIENT,id,0,0).op==crate::protocol::OK;with_ownership(|r|r.acknowledge(id,ok));}
}
fn retire_client(id:u32){with_ownership(|r|r.retire(id));retry_retirements();}

// ---- the mesh draw on the GPU (gpu_lane.rs) ----

#[cfg(all(target_os = "none", fogona_vulkan))]
static mut LANE: gpu_lane::Lane = gpu_lane::Lane::new();
#[cfg(fogona_vulkan)]
fn with_lane<R>(f: impl FnOnce(&mut gpu_lane::Lane) -> R) -> R {
    #[cfg(target_os = "none")]
    unsafe {
        f(&mut *core::ptr::addr_of_mut!(LANE))
    }
    #[cfg(not(target_os = "none"))]
    host::lane(f)
}

// ---- a picture drawn straight into a screen surface ----
//
// A mesh draw's picture may skip its target: the GPU stores it into the back
// surface, held for it from the submit (scanout.rs `target_gpu`), and the
// present hands that over without a copy. `Lane::picture` says where it is.
// The target is then out of date, so before the surface is drawn into by
// anybody else the picture is copied to it (`settle`), if its client lives.

#[cfg(fogona_vulkan)]
const LINES: u32 = proto::MAX_3D_TARGET_H;
#[cfg(fogona_vulkan)]
const _: () = assert!(gpu_lane::SURFACES == super::flip::SURFACES);
#[cfg(fogona_vulkan)]
fn picture() -> Option<gpu_lane::Picture> {
    with_lane(|l| l.picture)
}
#[cfg(all(fogona_vulkan, test))]
pub fn picture_for_test() -> Option<gpu_lane::Picture> {
    picture()
}
/// The picture is no longer needed: a surface held for it is free again, and
/// what is in it is never shown.
#[cfg(fogona_vulkan)]
fn drop_picture() {
    if let Some(p) = with_lane(|l| l.picture.take()).filter(|p| p.stage != gpu_lane::Stage::Shown) {
        with_link(|l| l.abandon(p.top, LINES));
    }
}
/// The draw of the held surface failed: the GPU may not have stopped. So the
/// surface is given up and not drawn into by anybody until a later draw ended.
#[cfg(fogona_vulkan)]
fn lose_picture() {
    if let Some(p) = picture() {
        with_lane(|l| l.spoil(p.surface));
    }
    with_link(|l| l.failed(true));
    drop_picture();
}
#[cfg(fogona_vulkan)]
fn live(client: u32) -> bool {
    matches!(with_ownership(|r| r.phase(client)), Some(ownership::Phase::Live | ownership::Phase::Paused))
}
/// App `i`'s. No other app gets it, also not in the same slot.
#[cfg(fogona_vulkan)]
fn pid(rt: &Runtime, i: usize) -> u32 {
    rt.apps[i].as_ref().map_or(0, |a| a.pid)
}
/// Whether the screen surface shown last has nothing but a picture of app
/// `i`'s in it.
#[cfg(fogona_vulkan)]
pub fn still_shows(rt: &Runtime, i: usize, latest: Option<usize>) -> bool {
    let pid = pid(rt, i);
    pid != 0 && latest.is_some_and(|s| with_lane(|l| l.whose[s]) == pid)
}
/// Its client is gone or retires, and no draw writes it.
#[cfg(fogona_vulkan)]
fn sweep() {
    if picture().is_some_and(|p| p.stage != gpu_lane::Stage::Drawing && !live(p.client)) {
        drop_picture();
    }
}
/// The pixel a draw's caller is told: the middle of the picture.
#[cfg(fogona_vulkan)]
fn middle(p: &gpu_lane::Picture) -> u32 {
    with_link(|l| l.pixel(p.surface, proto::MAX_3D_TARGET_W / 2, (p.top + LINES) / 2))
}
/// Surface `surface` is about to be drawn into: a picture there goes back to
/// its target first. If the GPU still draws it, wait for that: at most the
/// service's own limits (350 ms). Every way to write a surface comes by here
/// (scanout.rs `target`, `target_gpu_rect`).
#[cfg(fogona_vulkan)]
pub fn settle(surface: usize) {
    with_lane(|l| l.spoil(surface));
    let Some(p) = picture().filter(|p| p.surface == surface) else { return };
    let mut whole = p.stage != gpu_lane::Stage::Drawing;
    while let Some(f) = with_lane(|l| l.flight()) {
        // (The service keeps the answer for `collect`.)
        let rep = ask(q::OP_VK_POLL, f.client, f.seq, 0);
        if rep.op == crate::protocol::BUSY && super::sys::now_ns().saturating_sub(f.since) < gpu_lane::GIVE_UP_NS {
            super::sys::pause();
            continue;
        }
        if !whole && rep.op == crate::protocol::OK && rep.key == p.seq {
            whole = true;
            let pixel = middle(&p);
            with_lane(|l| l.pixel = Some(pixel));
        }
        break;
    }
    if whole && live(p.client) {
        ask(q::OP_VK_RECALL, p.client, p.target, p.surface as u32);
        #[cfg(gpu_async_meter)]
        draw_meter::with(|m| m.count(super::meter::draws::RECALLED));
    }
    if whole { drop_picture() } else { lose_picture() }
}
#[cfg(not(fogona_vulkan))]
#[inline(always)]
pub fn settle(_surface: usize) {}
/// The draw of a picture ended, `well` or not. Its pixel, if it was one.
#[cfg(fogona_vulkan)]
fn drawn(seq: u32, well: bool) -> Option<u32> {
    if well {
        with_link(|l| l.failed(false));
    }
    let Some(p) = picture().filter(|p| p.seq == seq && p.stage == gpu_lane::Stage::Drawing) else {
        return with_lane(|l| l.pixel);
    };
    let pixel = well.then(|| middle(&p));
    if well && live(p.client) {
        with_lane(|l| l.picture = Some(gpu_lane::Picture { stage: gpu_lane::Stage::Drawn, ..p }));
    } else if well {
        drop_picture();
    } else {
        lose_picture();
    }
    pixel
}

/// A draw is on the GPU: the service answers BUSY to all but a few calls.
pub fn lane_busy() -> bool {
    #[cfg(fogona_vulkan)]
    return with_lane(|l| l.busy());
    #[cfg(not(fogona_vulkan))]
    false
}
/// Whether a motion that is composed by the GPU must wait for the draw on it; it is then next. (Applications open and close without the GPU: moving.rs.)
pub fn motion_waits() -> bool {
    #[cfg(fogona_vulkan)]
    if lane_busy() {
        hold();
        return true;
    }
    false
}

/// What an ioctl came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Done(i32),
    /// The draw is on the GPU: the thread waits for `collect` to finish it.
    #[cfg(fogona_vulkan)]
    Draw(u64),
    /// Nothing was read or sent: mod.rs `gpu_turns` makes the call again, in
    /// this order among the parked ones.
    #[cfg(fogona_vulkan)]
    Turn(u64),
    /// Off-screen `ioctl_present` during an active shell motion: pace caller
    /// on `Wait::Vsync` so active 3D apps don't spin starving `SLOT_GPU`.
    Vsync { after: u64, deadline: u64 },
}

/// A draw that ended: its token, and the fence and pixel for its thread or an errno.
#[cfg(fogona_vulkan)]
pub struct Finished {
    pub token: u64,
    pub result: Result<[u8; 8], i32>,
}

/// Whether the next mesh draw is answered at the kick. Always, but in the
/// developer images built with VIOLET_GPU_SUBMIT (image/packages/build.py)
/// to compare: both ways use the same submit and retire code in the service.
#[cfg(fogona_vulkan)]
fn asynchronous() -> bool {
    #[cfg(gpu_submit_ab)]
    return with_lane(|l| l.alternate());
    #[cfg(not(gpu_submit_ab))]
    !cfg!(gpu_submit_sync)
}

/// GPU_BADGE arrived: the draw retired or failed.
#[cfg(fogona_vulkan)]
pub fn signalled() {
    with_lane(|l| l.signal());
}
/// When `collect` has something to ask next.
#[cfg(fogona_vulkan)]
pub fn next_poll() -> Option<u64> {
    with_lane(|l| l.next_poll())
}
/// Whether the GPU is free with calls parked for it, perhaps (gpu_lane.rs).
#[cfg(fogona_vulkan)]
pub fn turns() -> bool {
    with_lane(|l| l.turns())
}
/// Calls are still parked, or may be: their app thawed.
#[cfg(fogona_vulkan)]
pub fn hold() {
    with_lane(|l| l.hold());
}

/// What mesh draws cost the loop (meter.rs `draws`), in measuring images.
#[cfg(gpu_async_meter)]
pub mod draw_meter {
    use super::super::{meter::draws, sys};
    #[cfg(target_os = "none")]
    // (On the heap: static data counts in the package.)
    static mut METER: Option<alloc::boxed::Box<draws::Meter>> = None;
    #[cfg(not(target_os = "none"))]
    std::thread_local!(static METER: std::cell::RefCell<draws::Meter> = const { std::cell::RefCell::new(draws::Meter::new()) });
    static DUE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    pub fn with<R>(f: impl FnOnce(&mut draws::Meter) -> R) -> R {
        #[cfg(target_os = "none")]
        unsafe {
            f((*core::ptr::addr_of_mut!(METER)).get_or_insert_with(|| alloc::boxed::Box::new(draws::Meter::new())))
        }
        #[cfg(not(target_os = "none"))]
        METER.with(|m| f(&mut m.borrow_mut()))
    }
    /// Around the loop's receives; `call`: it got a system call or a fault.
    pub fn receiving() {
        with(|m| m.receiving(sys::now_ns()));
    }
    pub fn received(call: bool) {
        let busy = super::lane_busy();
        with(|m| {
            m.received(sys::now_ns(), busy);
            if call && busy {
                m.count(draws::CALLS);
            }
        });
    }
    /// A client closed: a report at the end of the pass.
    pub fn ask() {
        DUE.store(true, super::Ordering::Relaxed);
    }
    pub fn log(now: bool) {
        if DUE.swap(false, super::Ordering::Relaxed) || now {
            let r = with(|m| m.report());
            if !r.is_empty() {
                crate::log!("{}", r.trim_end());
            }
        }
    }
}

/// Ask for the draw on the GPU if it is time to; never waits for the GPU.
/// `serving`: the loop is busy with calls (gpu_lane.rs `running`).
#[cfg(fogona_vulkan)]
pub fn collect(now: u64, serving: bool) -> Option<Finished> {
    let f = with_lane(|l| l.due(now))?;
    let rep = ask(q::OP_VK_POLL, f.client, f.seq, 0);
    #[cfg(gpu_async_meter)]
    draw_meter::with(|m| {
        m.count(super::meter::draws::POLLS);
        if rep.op == crate::protocol::OK {
            m.ended(Some(super::sys::now_ns().saturating_sub(f.since) / 1000), &rep.data);
        }
    });
    let result = if gpu_generation::with_client(|c| c.bound()) != f.stamp {
        // The service or the GPU started over since the submit (this call or
        // another one saw it, `LifetimeLink`): never a success.
        Err(ENODEV)
    } else if rep.op == crate::protocol::BUSY {
        if with_lane(|l| l.running(now, serving)) {
            return None;
        }
        crate::log!("gpu: draw {} never ended", f.seq);
        with_ownership(|r| r.failed(f.client, now));
        backend_lost();
        Err(ENODEV)
    } else if rep.op == crate::protocol::OK && rep.key == f.seq {
        Ok(draw_answer(rep.key, rep.value))
    } else {
        Err(ENODEV)
    };
    let pixel = drawn(f.seq, result.is_ok());
    let result = result.map(|r| pixel.map_or(r, |p| draw_answer(f.seq, p)));
    with_lane(|l| l.finished());
    Some(Finished { token: f.token, result })
}
/// The last two words of the 0x8a structure: fence and pixel.
#[cfg(fogona_vulkan)]
fn draw_answer(fence: u32, pixel: u32) -> [u8; 8] {
    (u64::from(pixel) << 32 | u64::from(fence)).to_le_bytes()
}
/// Where in the 0x8a structure they are.
#[cfg(fogona_vulkan)]
pub const DRAW_ANSWER: Va = 72;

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
    /// A target whose program the service does not draw straight into a
    /// surface; 0: none.
    #[cfg(fogona_vulkan)]
    indirect: u32,
}

impl GpuClient {
    pub fn new(app_idx: usize, account: &str) -> Result<Self, i32> {
        retry_retirements();
        if with_ownership(|r| r.barred(app_idx) || r.barred_app(account, super::sys::now_ns())) {
            return Err(EBUSY);
        }
        let client_id=alloc_client_id().ok_or(EBUSY)?;
        if !with_ownership(|r|r.register_as(app_idx,client_id,account)){return Err(EBUSY)}
        Ok(Self {
            app_idx,
            client_id,
            handles: Vec::new(),
            last_fence: 0,
            #[cfg(fogona_vulkan)]
            indirect: 0,
        })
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

    /// Make a buffer, texture or target. From the first one on the service
    /// holds something for this client, until it has destroyed it.
    #[inline(never)]
    fn create(&self, op: Req, value: u32, arg: u32) -> Result<(u32, u32), i32> {
        let rep = ask(op, self.client_id, value, arg);
        if rep.op != crate::protocol::OK {
            return Err(map_ipc_err(rep.op, ENOMEM));
        }
        with_ownership(|r| r.mark_used(self.client_id));
        Ok((rep.key, rep.value))
    }
    /// Send `data` of an upload through the window.
    #[inline(never)]
    fn send(&self, op: Req, handle: u32, arg: u32, data: &[u8]) -> i32 {
        if !to_window(data) {
            return ENODEV;
        }
        let mut req = op.with(self.client_id, handle).with_arg(arg);
        req.data_mut()[0..4].copy_from_slice(&(data.len() as u32).to_le_bytes());
        match with_link(|l| l.call(req)).op {
            crate::protocol::OK => 0,
            op => map_ipc_err(op, EBUSY),
        }
    }
    /// The app cannot be told of what was just made for it.
    #[inline(never)]
    fn unmake(&self, handle: u32) -> i32 {
        ask(q::OP_3D_DESTROY_HANDLE, self.client_id, handle, 0);
        EFAULT
    }

    pub fn ioctl(&mut self, rt: &mut Runtime, i: usize, cmd: u32, ptr: Va) -> Answer {
        if !present() {
            return Answer::Done(ENODEV);
        }
        let magic = (cmd >> 8) & 0xff;
        if magic == DRM_IOCTL_BASE {
            // Raw drm/msm PM4 ioctls are permanently denied for open apps.
            return Answer::Done(EACCES);
        }
        if magic != proto::VIOLET_GPU_IOC_MAGIC {
            return Answer::Done(ENOTTY);
        }
        let nr = cmd & 0xff;
        let phase=with_ownership(|r|r.phase(self.client_id));
        if !matches!(phase,Some(ownership::Phase::Live|ownership::Phase::Paused)){
            // Closing an already revoked target is an idempotent local cleanup;
            // never send its numeric ID into another/new backend generation.
            if nr==proto::VIOLET_GPU_IOC_NR_DESTROY{
                let Some(buf)=rt.rd(i,ptr,8)else{return Answer::Done(EFAULT)};
                return Answer::Done(if self.handles.iter().any(|h|h.handle==rd_u32(&buf,0)){0}else{EACCES});
            }
            return Answer::Done(ENODEV);
        }
        if phase==Some(ownership::Phase::Paused)&&matches!(nr,0x86|0x8a|0x8b|0x8c){return Answer::Done(EAGAIN);}
        // One draw at a time: until it ends the service refuses all but these two.
        #[cfg(fogona_vulkan)]
        if !matches!(nr, proto::VIOLET_GPU_IOC_NR_GET_CAPS | proto::VIOLET_GPU_IOC_NR_GET_STATS) {
            let draw = nr == 0x8a;
            if !with_lane(|l| l.open(draw)) {
                #[cfg(gpu_async_meter)]
                draw_meter::with(|m| m.count(super::meter::draws::TURNS));
                return Answer::Turn(with_lane(|l| l.park(draw)));
            }
        }
        Answer::Done(match nr {
            proto::VIOLET_GPU_IOC_NR_GET_CAPS => self.ioctl_read(rt, i, ptr, q::OP_3D_GET_CAPS, core::mem::size_of::<proto::Gpu3dCaps>()),
            proto::VIOLET_GPU_IOC_NR_CREATE_BUF => self.ioctl_create_buf(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_UPLOAD_BUF => self.ioctl_upload_buf(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_CREATE_TEX => self.ioctl_create_tex(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_UPLOAD_TEX => self.ioctl_upload_tex(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_CREATE_TARGET => self.ioctl_create_target(rt, i, ptr),
            #[cfg(fogona_vulkan)]
            0x8a if cmd == 0xc050_568a => return self.ioctl_play(rt, i, ptr),
            #[cfg(fogona_vulkan)]
            0x8b if cmd == 0xc010_568b => self.ioctl_load_program(rt, i, ptr),
            #[cfg(fogona_vulkan)]
            0x8c if cmd == 0xc018_568c => self.ioctl_mesh_data(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_SUBMIT_PASS => self.ioctl_submit_pass(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_PRESENT => return self.ioctl_present(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_DESTROY => self.ioctl_destroy(rt, i, ptr),
            proto::VIOLET_GPU_IOC_NR_GET_STATS => self.ioctl_read(rt, i, ptr, q::OP_3D_GET_STATS, core::mem::size_of::<proto::Gpu3dStats>()),
            _ => ENOTTY,
        })
    }

    /// What the service puts in the window for a read, to the app.
    #[inline(never)]
    fn ioctl_read(&self, rt: &mut Runtime, i: usize, ptr: Va, op: Req, bytes: usize) -> i32 {
        let rep = ask(op, 0, 0, 0);
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, EBUSY);
        }
        let mut out = [0u8; 64];
        let n = bytes.min(out.len());
        if !with_link(|l| l.window().get(..n).map(|w| out[..n].copy_from_slice(w)).is_some()) {
            return ENODEV;
        }
        if rt.wr(i, ptr, &out[..n]) { 0 } else { EFAULT }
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
        let (handle, aligned_size) = match self.create(q::OP_3D_CREATE_BUF, size, usage) { Ok(v) => v, Err(e) => return e };
        buf[8..12].copy_from_slice(&handle.to_le_bytes());
        buf[12..16].copy_from_slice(&aligned_size.to_le_bytes());
        if !rt.wr(i, ptr, &buf) {
            return self.unmake(handle);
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
            let rc = self.send(q::OP_3D_UPLOAD_BUF, handle, dst_off + off as u32, &data);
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
        let (handle, pitch) = match self.create(q::OP_3D_CREATE_TEX, (width << 16) | height, flags) { Ok(v) => v, Err(e) => return e };
        buf[16..20].copy_from_slice(&handle.to_le_bytes());
        buf[20..24].copy_from_slice(&pitch.to_le_bytes());
        if !rt.wr(i, ptr, &buf) {
            return self.unmake(handle);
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
            // Rows that lie together are read at once.
            let (reads, bytes) = if stride == row_bytes { (1, chunk_rows * row_bytes) } else { (chunk_rows, row_bytes) };
            let mut data = Vec::new();
            for r in 0..reads {
                let Some(off) = ((done + r) as u64).checked_mul(stride as u64) else { return EFAULT };
                let Some(va) = src_ptr.checked_add(off) else { return EFAULT };
                let Some(part) = rt.rd(i, va, bytes) else { return EFAULT };
                if r == 0 { data = part } else { data.extend_from_slice(&part) }
            }

            let y_cur = y + done as u32;
            let rc = self.send(q::OP_3D_UPLOAD_TEX, handle, (y_cur << 16) | (chunk_rows as u32), &data);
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
            || (flags & !proto::TARGET_FLAGS) != 0
        {
            return EINVAL;
        }
        let (handle, _) = match self.create(q::OP_3D_CREATE_TARGET, (width << 16) | height, flags) { Ok(v) => v, Err(e) => return e };
        buf[12..16].copy_from_slice(&handle.to_le_bytes());
        if !rt.wr(i, ptr, &buf) {
            return self.unmake(handle);
        }
        // Render targets reside solely in GPU DRAM: zero Open Runtime Shm allocated.
        self.handles.push(OwnedHandle {
            handle,
            kind: HandleKind::Target { width, height },
        });
        0
    }

    #[cfg(fogona_vulkan)]
    fn ioctl_mesh_data(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        // A background app can open a fresh fd without ever seeing focus loss.
        if !rt.focused || !rt.foreground.is_some_and(|f| f == i || rt.root(f) == rt.root(i)) {
            return EAGAIN;
        }
        let Some(buf) = rt.rd(i, ptr, 24) else {
            return EFAULT;
        };
        let (target, offset, len) = (rd_u32(&buf, 0), rd_u32(&buf, 4), rd_u32(&buf, 8) as usize);
        let source = rd_u64(&buf, 16);
        if !matches!(self.find_handle(target), Some(HandleKind::Target { .. })) {
            return EACCES;
        }
        if len == 0
            || len > 8 * 1024 * 1024
            || (len | offset as usize) & 3 != 0
            || offset.checked_add(len as u32).is_none()
            || source.checked_add(len as u64).is_none()
            || rd_u32(&buf, 12) != 0
        {
            return EINVAL;
        }
        let mut done = 0;
        while done < len {
            let count = (len - done).min((proto::WINDOW_BYTES - 8) & !127);
            let result = with_link(|l| {
                let w = l.window();
                if w.len() < 8 + count {
                    return ENODEV;
                }
                w[..4].copy_from_slice(&(offset + done as u32).to_le_bytes());
                // Space::read validates the app range before copying. Snapshot
                // into the private IPC window once, before calling the GPU.
                let Some(app) = rt.apps[i].as_mut() else { return EFAULT };
                if !app.space.read(&mut rt.k, &mut rt.pool, source + done as u64, &mut w[8..8 + count]) {
                    return EFAULT;
                }
                0
            });
            if result != 0 {
                return result;
            }
            let rep = ask(q::OP_VK_MESH_DATA, self.client_id, target, count as u32);
            if rep.op != crate::protocol::OK {
                return map_ipc_err(rep.op, EBUSY);
            }
            done += count;
        }
        0
    }

    #[cfg(fogona_vulkan)]
    fn ioctl_load_program(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        if !rt.focused||!rt.foreground.is_some_and(|front|front==i||rt.root(front)==rt.root(i)){return EAGAIN}
        let Some(buf) = rt.rd(i, ptr, 16) else { return EFAULT };
        let target = rd_u32(&buf, 0);
        let len = rd_u32(&buf, 4) as usize;
        if len == 0 || len > proto::WINDOW_BYTES { return EINVAL; }
        match self.find_handle(target) {
            Some(HandleKind::Target {
                width: 192,
                height: 384,
            }) => {}
            Some(HandleKind::Target { width, height })
                if len == 16 && width != 0 && height != 0 => {}
            Some(_) => return EINVAL,
            None => return EACCES,
        }
        // Snapshot once into runtime-owned memory. A concurrently running app
        // thread may change its source, but cannot change this snapshot while
        // the trusted GPU service validates and copies the submitted bytes.
        let Some(bytes) = rt.rd(i, rd_u64(&buf, 8), len) else { return EFAULT };
        let lease=with_ownership(|r|r.ticket(self.client_id)).ok_or(ENODEV);
        let Ok(lease)=lease else{return ENODEV};
        let mut request = q::OP_VK_LOAD_PROGRAM.with(self.client_id, target).with_arg(len as u32);
        if let Some(key) = rt.developer_game_key() {
            if !to_window(&key) { return ENODEV; }
            let reply = ask(q::OP_VK_PAIR_KEY, self.client_id, target, key.len() as u32);
            if reply.op != crate::protocol::OK { return map_ipc_err(reply.op, EBUSY); }
            request.data_mut()[0] = 1;
        }
        if !to_window(&bytes) { return ENODEV; }
        let rep = with_link(|l| l.call(request));
        if rep.op != crate::protocol::OK { return map_ipc_err(rep.op, EBUSY); }
        if !with_ownership(|r|r.accepts(lease)){with_ownership(|r|r.retire(self.client_id));return EAGAIN}
        if !with_ownership(|r|r.mark_program(self.client_id, rep.data[0] == 1)){return ENODEV}
        0
    }

    /// The first row of the screen that pictures of `target` cover, if they may
    /// be drawn straight into a surface.
    #[cfg(fogona_vulkan)]
    fn direct_top(&self, target: u32) -> Option<u32> {
        match self.find_handle(target) {
            Some(HandleKind::Target { width: proto::MAX_3D_TARGET_W, height }) => proto::vk_direct_top(height),
            _ => None,
        }
    }

    /// The surface for the next picture of `target`, and whether it was held
    /// already. None: the picture goes to the target, and the present copies
    /// it. That is so while a present would not land, while no surface is free
    /// (with three of them one always is, though it may only be shown after the
    /// panel's next frame: the present waits for that as it does with a copy),
    /// and into a surface with anything but pictures of this target in it: a
    /// tile in which the app draws nothing stays as it was (gpu_direct.rs).
    #[cfg(fogona_vulkan)]
    fn place(&self, rt: &Runtime, i: usize, target: u32) -> Option<(usize, bool)> {
        let top = self.direct_top(target)?;
        if target == self.indirect || !rt.gpu_direct_ready(i) {
            return None;
        }
        if let Some(p) = picture() {
            if (p.client, p.target) != (self.client_id, target) {
                settle(p.surface);
            } else if p.stage == gpu_lane::Stage::Drawn {
                // Never presented: the new picture takes its place.
                return Some((p.surface, true));
            }
        }
        let me = (self.client_id, target);
        let back = with_link(|l| l.free()).filter(|&b| with_lane(|l| l.filled[b] == me))?;
        settle(back);
        let back = with_link(|l| l.target_early(top, LINES))?;
        with_lane(|l| l.fill(back, me, pid(rt, i)));
        Some((back, false))
    }

    #[cfg(fogona_vulkan)]
    fn ioctl_play(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> Answer {
        let Some(mut buf) = rt.rd(i, ptr, 80) else { return Answer::Done(EFAULT) };
        let target = rd_u32(&buf, 0);
        let pipeline = rd_u32(&buf, 4);
        if !(1..=6).contains(&pipeline) {
            return Answer::Done(EINVAL);
        }
        match self.find_handle(target) {
            Some(HandleKind::Target {
                width: 192,
                height: 384,
            }) => {}
            Some(HandleKind::Target { width, height })
                if pipeline == 6 && width != 0 && height != 0 => {}
            Some(_) => return Answer::Done(EINVAL),
            None => return Answer::Done(EACCES),
        }
        // A mesh draw is answered at the kick; the runtime serves on and
        // `collect` finishes it.
        let later = pipeline == 6 && asynchronous();
        let place = if later { self.place(rt, i, target) } else { None };
        // From here the GPU may write over a picture that is held: if the call
        // loses the service, the surface is given up below, as lost (`LifetimeLink`).
        let held = |stage| with_lane(|l| if let Some(p) = l.picture.as_mut().filter(|_| place.is_some_and(|p| p.1)) { p.stage = stage });
        held(gpu_lane::Stage::Drawing);
        let reply = with_link(|l| {
            l.window()[..64].copy_from_slice(&buf[8..72]);
            let mut req = q::OP_VK_PLAY.with(self.client_id, target)
                .with_arg(pipeline);
            if later {
                req.data_mut()[0] = proto::VK_PLAY_ASYNC;
                req.data_mut()[1] = place.map_or(0, |(s, _)| s as u8 + 1);
            }
            let rep = l.call(req);
            if rep.op != crate::protocol::OK {
                return Err((map_ipc_err(rep.op, EBUSY), rep.op == crate::protocol::OFFLINE));
            }
            Ok((rep.key, rep.value, later && rep.arg & proto::VK_IN_FLIGHT != 0, rep.arg & proto::VK_DIRECT != 0))
        });
        let new = place.is_some_and(|(_, held)| !held);
        let top = self.direct_top(target).unwrap_or(0);
        let (fence, pixel, in_flight, direct) = match reply {
            Ok(v) => v,
            Err((e, failed)) => {
                if failed && place.is_some() {
                    // The GPU may have begun (gpu_mesh.rs `mesh_submit_to`),
                    // also over a picture that was held.
                    with_link(|l| l.failed(true));
                    with_lane(|l| place.iter().for_each(|p| l.spoil(p.0)));
                    if !new {
                        drop_picture();
                    }
                }
                else {
                    held(gpu_lane::Stage::Drawn);
                }
                // Else nothing was drawn: what was held stays. What was taken goes back.
                if new {
                    with_link(|l| l.abandon(top, LINES));
                }
                return Answer::Done(e);
            }
        };
        if let Some((surface, _)) = place.filter(|_| direct) {
            let stage = gpu_lane::Stage::Drawing;
            with_lane(|l| l.picture = Some(gpu_lane::Picture { client: self.client_id, target, surface, top, seq: fence, stage }));
        } else {
            if picture().is_some_and(|p| (p.client, p.target) == (self.client_id, target)) {
                drop_picture();
            }
            if new {
                with_link(|l| l.abandon(top, LINES));
            }
            if place.is_some() {
                self.indirect = target;
            }
        }
        self.last_fence = self.last_fence.max(fence);
        #[cfg(gpu_async_meter)]
        if pipeline == 6 {
            draw_meter::with(|m| {
                m.submitted(!in_flight);
                if direct {
                    m.count(super::meter::draws::DIRECT);
                }
            });
            #[cfg(any(gpu_submit_ab, gpu_submit_sync))]
            if !in_flight {
                // The service keeps the last draw's times. It answered at retirement.
                let rep = ask(q::OP_VK_POLL, self.client_id, fence, 0);
                if rep.op == crate::protocol::OK {
                    draw_meter::with(|m| m.ended(None, &rep.data));
                }
            }
        }
        if in_flight {
            let (now, stamp) = (super::sys::now_ns(), gpu_generation::with_client(|c| c.bound()));
            return Answer::Draw(with_lane(|l| l.submitted(now, self.client_id, fence, stamp)));
        }
        buf[72..80].copy_from_slice(&draw_answer(fence, pixel));
        Answer::Done(if rt.wr(i, ptr, &buf) { 0 } else { EFAULT })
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

        #[cfg(fogona_vulkan)]
        if let Some(p) = self.picture_of(target) {
            settle(p.surface); // (the pass may draw over it)
        }
        if !to_window(&stream) {
            return ENODEV;
        }
        let rep = ask(q::OP_3D_SUBMIT_PASS, self.client_id, target, stream_len);
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, EBUSY);
        }
        let (fence, gpu_us) = (rep.key, rep.value);
        if fence > self.last_fence {
            self.last_fence = fence;
        }
        buf[12..16].copy_from_slice(&fence.to_le_bytes());
        buf[16..20].copy_from_slice(&gpu_us.to_le_bytes());
        if rt.wr(i, ptr, &buf) { 0 } else { EFAULT }
    }

    #[cfg(fogona_vulkan)]
    fn picture_of(&self, target: u32) -> Option<gpu_lane::Picture> {
        picture().filter(|p| (p.client, p.target) == (self.client_id, target))
    }

    fn ioctl_present(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> Answer {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dPresent>();
        let Some(buf) = rt.rd(i, ptr, REQ_BYTES) else { return Answer::Done(EFAULT) };
        let target = rd_u32(&buf, 0);
        let y_req = rd_u32(&buf, 4);
        let h_req = rd_u32(&buf, 8);

        if target == 0 {
            return Answer::Done(EINVAL);
        }
        match self.find_handle(target) {
            Some(HandleKind::Target { .. }) => {}
            Some(_) => return Answer::Done(EINVAL),
            None => return Answer::Done(EACCES),
        }
        if y_req >= proto::MAX_3D_TARGET_H {
            return Answer::Done(EINVAL);
        }
        let h = if h_req == 0 {
            proto::MAX_3D_TARGET_H - y_req
        } else {
            h_req.min(proto::MAX_3D_TARGET_H - y_req)
        };
        if h == 0 {
            return Answer::Done(EINVAL);
        }
        if with_ownership(|r|r.phase(self.client_id))==Some(ownership::Phase::Paused){return Answer::Done(0);}
        // Drop off-screen presents cleanly (matching /dev/violet/screen present()).
        // (nor while a movement of Home's draws, or the top edge over another: a 3D application that drew every
        // frame over them could not be closed. Its first frame ends an opening that waits for it)
        // While such a movement goes on (`!rt.app_shown() && rt.shell_moving()`) the caller is
        // paced on `Wait::Vsync` instead of returning 0 unthrottled, so active 3D apps don't spin
        // submitting frames and starving `SLOT_GPU`.
        if !rt.gpu_present_ready(i) {
            if !rt.app_shown() && rt.shell_moving() {
                return Answer::Vsync {
                    after: rt.beam_frame(),
                    deadline: super::sys::now_ns() + 600_000_000,
                };
            }
            return Answer::Done(0);
        }
        // All of a picture that could have gone straight there, at its place. (Under the top edge or the
        // night light none can: those are laid over it on the surface, and never twice over one pixel.)
        #[cfg(fogona_vulkan)]
        let here = rt.gpu_direct_ready(i) && self.direct_top(target) == Some(y_req) && y_req + h == LINES;
        #[cfg(fogona_vulkan)]
        {
            if let Some(p) = self.picture_of(target) {
                if here && p.stage == gpu_lane::Stage::Drawn {
                    // The frame before this one waits for the panel: ask again
                    // after it, as with both surfaces busy.
                    if !with_link(|l| l.may_show()) {
                        return Answer::Done(EAGAIN);
                    }
                    with_lane(|l| l.picture = Some(gpu_lane::Picture { stage: gpu_lane::Stage::Shown, ..p }));
                    let shown = with_link(|l| {
                        l.wrote(0, y_req, proto::MAX_3D_TARGET_W, y_req + h);
                        l.show_gpu()
                    });
                    if shown.is_some() { rt.replacement_presented(i); }
                    // The copy would have told the service of this frame.
                    ask(q::OP_VK_SHOWN, self.client_id, 0, 0);
                    return Answer::Done(0);
                }
                settle(p.surface);
            }
            // Of two free surfaces, rather the one without a picture of this
            // target yet: then the next ones can go straight to either.
            let me = (self.client_id, target);
            if here && with_link(|l| l.spare()).is_some_and(|s| with_lane(|l| l.filled[s] != me)) {
                let back = with_link(|l| l.back());
                if with_lane(|l| l.filled[back] == me) {
                    with_link(|l| l.take_spare());
                }
            }
            settle(with_link(|l| l.back()));
        }
        let Some(surf_idx) = with_link(|l| l.target_gpu(y_req, y_req + h)) else {
            return Answer::Done(EAGAIN);
        };
        let lease=with_ownership(|r|r.ticket(self.client_id));
        let rep = with_link(|l| {
            let mut req = q::OP_3D_PRESENT_TARGET.with(self.client_id,
                target,
            )
            .with_arg(surf_idx as u32);
            req.data_mut()[0..4].copy_from_slice(&y_req.to_le_bytes());
            req.data_mut()[4..8].copy_from_slice(&h.to_le_bytes());
            l.call(req)
        });
        if rep.op != crate::protocol::OK || !lease.is_some_and(|t|with_ownership(|r|r.accepts(t))) {
            // The rows may hold anything: never shown, and filled anew.
            #[cfg(fogona_vulkan)]
            with_link(|l| l.abandon(y_req, y_req + h));
            return Answer::Done(if rep.op != crate::protocol::OK { map_ipc_err(rep.op, EBUSY) } else { EAGAIN });
        }
        if rep.key > self.last_fence {
            self.last_fence = rep.key;
        }
        let shown = with_link(|l| {
            l.wrote(0, y_req, proto::MAX_3D_TARGET_W, y_req + h);
            l.show_gpu()
        });
        if shown.is_some() { rt.replacement_presented(i); }
        #[cfg(fogona_vulkan)]
        {
            if here {
                // From here on the GPU may get its pages.
                with_link(|l| l.clear_edges(surf_idx));
                with_lane(|l| l.fill(surf_idx, (self.client_id, target), pid(rt, i)));
            }
        }
        Answer::Done(0)
    }

    fn ioctl_destroy(&mut self, rt: &mut Runtime, i: usize, ptr: Va) -> i32 {
        const REQ_BYTES: usize = core::mem::size_of::<proto::Gpu3dDestroy>();
        let Some(buf) = rt.rd(i, ptr, REQ_BYTES) else { return EFAULT };
        let handle = rd_u32(&buf, 0);
        if handle == 0 {
            return EINVAL;
        }
        let rep = ask(q::OP_3D_DESTROY_HANDLE, self.client_id, handle, 0);
        if rep.op != crate::protocol::OK {
            return map_ipc_err(rep.op, EBUSY);
        }
        self.handles.retain(|h| h.handle != handle);
        #[cfg(fogona_vulkan)]
        {
            if self.picture_of(handle).is_some() {
                drop_picture();
            }
            // (The number may come again for another target.)
            if self.indirect == handle {
                self.indirect = 0;
            }
            with_lane(|l| l.filled.iter_mut().filter(|f| **f == (self.client_id, handle)).for_each(|f| *f = (0, 0)));
        }
        0
    }
}

impl Drop for GpuClient {
    fn drop(&mut self){
        retire_client(self.client_id);
        self.handles.clear();
        #[cfg(gpu_async_meter)]
        draw_meter::ask();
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

/// Stage rows `y0..y0+h` from `OPEN_SURFACE[src_surf]` into GPU-private
/// staging slot `slot` (`STAGE_HOME`, `STAGE_APP`, `STAGE_CLOSING`).
pub fn stage_surface(slot: u32, src_surf: u32, y0: u32, h: u32) -> bool {
    if !present() || slot as usize >= proto::STAGE_SLOTS || src_surf as usize >= super::flip::SURFACES {
        return false;
    }
    let rep = ask(q::OP_STAGE_SURFACE, slot, src_surf, (y0 << 16) | (h & 0xffff));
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
        let rep = l.call(q::OP_MOTION_COMPOSIT.with(cmd.dst_surf,
            0,
        ));
        rep.op == crate::protocol::OK
    })
}

#[cfg(test)]
mod client_id_tests {
    use super::{take_client_id, AtomicU32, Ordering};

    #[test]
    fn client_id_zero_is_permanent_exhaustion() {
        let next = AtomicU32::new(0);
        for _ in 0..8 {
            assert_eq!(take_client_id(&next), None);
            assert_eq!(next.load(Ordering::Relaxed), 0);
        }
    }

    #[test]
    fn client_id_final_range_is_unique_under_contention() {
        let next = std::sync::Arc::new(AtomicU32::new(u32::MAX - 31));
        let threads = (0..8).map(|_| {
            let next = next.clone();
            std::thread::spawn(move || {
                (0..16).filter_map(|_| take_client_id(&next)).collect::<Vec<_>>()
            })
        }).collect::<Vec<_>>();
        let mut ids = threads.into_iter().flat_map(|t| t.join().unwrap()).collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, (u32::MAX - 31..=u32::MAX).collect::<Vec<_>>());
        assert_eq!(next.load(Ordering::Relaxed), 0);
        assert_eq!(take_client_id(&next), None);
    }
}
