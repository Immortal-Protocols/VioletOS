//! The process manager (component 27): every open app's memory, outside the
//! Open Runtime. See README.md beside this file.
//!
//! One thread, one endpoint, which only the Open Runtime holds. The
//! supervisor gives this process the app pool's untypeds, the ASID pool,
//! the kernel memory the apps' objects are made from, the Open Runtime's
//! fault endpoint (each app thread faults to a badged copy), the Open
//! Runtime's CSpace (to place its copies of app threads) and VSpace (to map
//! its heap, its image and the screen surfaces), a window shared with the
//! Open Runtime and a status page only this process writes.
//!
//! At its first request (BOOT) it cuts the pool into pages: the first
//! HEAP_PAGES are mapped into the Open Runtime as its heap, the next
//! MANAGER_HEAP_PAGES are this process's heap, the next FILES_HEAP_PAGES
//! (AArch64) are mapped into the file bridge (services/files) as its heap,
//! and every other page is mapped here only, at POOL_VA + index * PAGE.
//! server.rs answers the rest.
#[path = "../../runtime/open/vma.rs"]
pub mod vma;
#[path = "../../runtime/open/signal.rs"]
pub mod signal;
#[path = "../../runtime/arch/signal64.rs"]
pub mod signal64;
#[path = "../../runtime/arch/vdso64.rs"]
pub mod vdso64;
#[path = "../../runtime/open/lifecycle.rs"]
pub mod lifecycle;
#[path = "../../runtime/open/heap.rs"]
pub mod heap;
#[path = "../../runtime/open/small.rs"]
pub mod small;
#[path = "../../runtime/open/pool.rs"]
pub mod pool;
#[path = "sys.rs"]
pub mod sys;
#[path = "procmgr.rs"]
pub mod procmgr;
#[path = "proto.rs"]
pub mod proto;
#[path = "server.rs"]
pub mod server;
/// The errno values procmgr.rs answers with.
pub mod syscall {
    pub const EACCES: i32 = -13;
    pub const EEXIST: i32 = -17;
    pub const ENOMEM: i32 = -12;
}

use crate::protocol::Message;
#[allow(unused_imports)]
use vma::{Layout, Vma};
use pool::{page_va, Kernel, Pool};
use proto::*;
use sys::{Object, PAGE, PAGE_OBJECT, POOL_BITS, POOL_PAGES};

pub const HEAP_PAGES: usize = sys::HEAP_PAGES;
/// The Open Runtime's badge on this endpoint (supervisor.c OPEN_RUNTIME_BADGE).
const OPEN_RUNTIME: u32 = 9;
/// 512 KiB of kernel objects per app (the slices the Open Runtime made before);
/// 4 MiB on the 64-bit handset, whose apps may map up to about 2 GiB (an
/// app's page tables alone take 4 KiB per 2 MiB; supervisor.c
/// OPEN_KERNEL_BITS); 2 MiB on 64-bit QEMU (`large_slices`: about 1 GiB
/// mapped, for twelve apps from the 32 MiB its kernel memory gives).
/// (Not 2 MiB there for more processes: with it a browser's render process
/// ran out of page tables at 250 MiB resident, its layout being sparse.)
const APP_KERNEL_BITS: u32 = if cfg!(all(any(moto_board, fogona_board, measure_pure, measure_play), target_arch = "aarch64")) {
    22
} else if cfg!(all(large_slices, target_arch = "aarch64")) {
    21
} else {
    19
};
/// The page tables of the runtime's view of the pool. On AArch64 a 4 KiB table
/// covers 2 MiB, so the 1888 MiB of Fogona's Vulkan image need 4 MiB of them;
/// SLOT_TABLES has the room. Elsewhere they share the apps' kernel memory and get 1 MiB. That is
/// enough for QEMU and on 32 bits; the 64-bit Moto G Pure's 2 GiB pool can
/// still use it up after many starts of large apps.
const VULKAN: bool = cfg!(all(fogona_board, fogona_vulkan));
/// (4 MiB in measurement images: every extra runtime's heap and surfaces
/// take about 170 KiB of tables here.)
const VIEW_TABLE_BITS: u32 = if VULKAN || cfg!(measure_rt) { 22 } else { 20 };
/// One for every 2 MiB, one more where the pool begins inside one, and eight
/// for the two levels above.
const _: () = assert!(!VULKAN || (1usize << VIEW_TABLE_BITS) / 4096 >= (POOL_PAGES * PAGE).div_ceil(2 << 20) + 9);
/// Its own boot heap, before the pool is cut: nothing is allocated until
/// its pool heap is there, but a failed step may log or free a slot.
static mut BOOT_HEAP: [u64; 128] = [0; 128];

/// The log line the shipped code writes: none here (this process has no log page).
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        let _ = format_args!($($arg)*);
    }};
}

/// The panic handler (image/packages/build.py PROCMGR_PANIC): the return
/// addresses on the stack (words pointing just past a call into this
/// program's code), innermost first, eight at most, go to the status page
/// (proto.rs ST_PANIC), where the supervisor finds them when it records the
/// fault that follows. `llvm-addr2line -f -e .../packages/procmgr.elf` names
/// them: past the panic machinery's own (core::panicking, alloc's error
/// handler), the first is where it panicked.
pub fn panicked() -> ! {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        extern "C" {
            static image_end: u8;
        }
        // The code's start (component.ld) and the stack's top (supervisor.c OPEN_STACK_TOP).
        const CODE: usize = 0x10_0000;
        const STACK_TOP: usize = 0x02c0_0000;
        let end = core::ptr::addr_of!(image_end) as usize;
        let st = sys::STATUS_VA as *mut u32;
        let mut sp: usize;
        core::arch::asm!("mov {}, sp", out(reg) sp);
        let mut words = [0u32; 4];
        let mut n = 0;
        while sp + 8 <= STACK_TOP && n < 8 {
            let v = (sp as *const usize).read_volatile();
            // After a BL or a BLR.
            if v > CODE && v < end && v & 3 == 0 {
                let i = ((v - 4) as *const u32).read_volatile();
                if i >> 26 == 0b10_0101 || i & 0xffff_fc1f == 0xd63f_0000 {
                    words[n / 2] |= (((v - CODE) >> 2) as u32 & 0xffff) << (16 * (n % 2));
                    n += 1;
                }
            }
            sp += 8;
        }
        for (k, w) in words.iter().enumerate() {
            st.add(ST_PANIC + 1 + k).write_volatile(*w);
        }
        st.add(ST_PANIC).write_volatile(PANIC_MAGIC);
    }
    unsafe { core::arch::asm!("udf #86", options(noreturn)) }
}

fn status_page() -> &'static mut [u32] {
    unsafe { core::slice::from_raw_parts_mut(sys::STATUS_VA as *mut u32, ST_WORDS) }
}
fn window() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(sys::WINDOW_VA as *mut u8, WINDOW) }
}

/// Cut the pool into pages and map them: the runtime's heap into the
/// runtime, this process's heap and every app page here.
fn cut(k: &mut Kernel) -> Result<Pool, i32> {
    let first = k.slot_run(POOL_PAGES as u32);
    // Page tables for the runtime's view (heap, image, surfaces), apart
    // from the apps' slices. A table is never given back, and in time every
    // part of the pool has held a surface.
    // Prefer dedicated SLOT_TABLES when provided so SLOT_KERNEL remains aligned
    // and unfragmented for app slices.
    let mut table_ut = sys::SLOT_TABLES;
    let views = match k.object(table_ut, Object::Untyped, VIEW_TABLE_BITS) {
        Ok(u) => u,
        Err(_) => {
            table_ut = sys::SLOT_KERNEL;
            k.object(table_ut, Object::Untyped, VIEW_TABLE_BITS)?
        }
    };
    sys::set_view_tables(views);
    let kept = sys::KEPT_PAGES;
    let files = HEAP_PAGES + sys::MANAGER_HEAP_PAGES..kept;
    let mut index = 0u32;
    // Pieces the supervisor did not give (an empty slot: on the 64-bit
    // handset, a piece a reservation touches on this unit, moto_pool.h).
    // The first holds the heaps and the last the /apps image: both needed.
    let mut absent = [(0u32, 0u32); 32];
    let mut absent_n = 0;
    for (u, &bits) in POOL_BITS.iter().enumerate() {
        let pages = 1u32 << (bits - sys::PAGE_BITS);
        // Fogona gives all six pieces unconditionally. Its Vulkan image
        // must fail closed if even the first page of a piece is absent.
        if !VULKAN && u != 0 && u + 1 != POOL_BITS.len() && sys::retype(sys::SLOT_POOL + u as u32, PAGE_OBJECT, sys::PAGE_BITS, first + index).is_err() {
            absent[absent_n] = (index, index + pages);
            absent_n += 1;
            index += pages;
            continue;
        }
        for n in 0..pages {
            let cap = first + index;
            if VULKAN || n != 0 || u == 0 || u + 1 == POOL_BITS.len() {
                sys::retype(sys::SLOT_POOL + u as u32, PAGE_OBJECT, sys::PAGE_BITS, cap)?;
            }
            let va = page_va(index) as u64;
            if (index as usize) < HEAP_PAGES {
                sys::map_making_tables(k, views, cap, sys::SLOT_RT_PD, va)?;
            } else if files.contains(&(index as usize)) && sys::map_making_tables(k, views, cap, sys::SLOT_FILES_PD, va).is_ok() {
                // The file bridge's heap (services/files), at the same
                // address there. Without a bridge to map it in, the pages
                // stay here, unused.
            } else {
                if let Err(e) = sys::map_making_tables(k, table_ut, cap, sys::SLOT_PD, va) {
                    if table_ut == sys::SLOT_KERNEL {
                        return Err(e);
                    }
                    table_ut = sys::SLOT_KERNEL;
                    sys::map_making_tables(k, table_ut, cap, sys::SLOT_PD, va)?;
                }
            }
            index += 1;
        }
    }
    unsafe { heap::HEAP.add(page_va(HEAP_PAGES as u32), sys::MANAGER_HEAP_PAGES * PAGE) };
    Ok(Pool::from_cut_without(first, kept, &absent[..absent_n]))
}

pub fn run() -> ! {
    #[cfg(measure_rt)]
    clients::run();
    unsafe { heap::HEAP.add(core::ptr::addr_of_mut!(BOOT_HEAP) as usize, 128 * 8) };
    let mut k = Kernel::new();
    let mut server: Option<server::Server> = None;
    let mut sealed = false;
    let mut image_va = 0usize;
    loop {
        let (badge, m) = Message::receive(sys::SLOT_SERVER);
        if badge != OPEN_RUNTIME {
            continue;
        }
        let reply = match (m.op, server.as_mut()) {
            (BOOT, None) => match cut(&mut k) {
                Ok(pool) => {
                    // The apps' kernel memory, as many slices (APP_KERNEL_BITS) as the
                    // primary and optional extra untypeds hold (retyping an empty slot
                    // fails like an exhausted one).
                    let mut slices = alloc::vec::Vec::new();
                    for from in [sys::SLOT_KERNEL, sys::SLOT_KERNEL2, sys::SLOT_KERNEL3, sys::SLOT_KERNEL4] {
                        while slices.len() < SLOTS {
                            match k.object(from, Object::Untyped, APP_KERNEL_BITS) {
                                Ok(u) => slices.push(u),
                                Err(_) => break,
                            }
                        }
                    }
                    let n = slices.len() as u32;
                    let app_pages = pool.app_pages;
                    // Every structure that would otherwise grow with use
                    // takes its size now, in the fresh heap (pages.rs
                    // `manager_heap_bytes`; frames.rs `limit` at SEAL).
                    k.reserve_slots();
                    let s = server::Server::new(core::mem::replace(&mut k, Kernel::new()), pool, slices, app_pages);
                    let r = with_words(Message::new(0, 0, n), &[HEAP_PAGES as u64, app_pages as u64, POOL_PAGES as u64]);
                    server = Some(s);
                    r
                }
                Err(e) => answer(Err(-(e.abs()))),
            },
            // The unpacked /apps image: the pool's top pages, the runtime's to read.
            (IMAGE, Some(s)) if !sealed && image_va == 0 => match s.pool.take_top_index(m.value as usize) {
                Some(first) => {
                    let mut ok = true;
                    for i in first..first + m.value {
                        ok &= sys::runtime_show(&mut s.k, &s.pool, i);
                    }
                    image_va = page_va(first);
                    if ok { with_words(Message::new(0, 0, 0), &[image_va as u64]) } else { answer(Err(ENOMEM)) }
                }
                None => answer(Err(ENOMEM)),
            },
            (SEAL, Some(s)) => {
                sealed = true;
                // The pages apps may map (frames.rs): the pool less the heaps
                // below and the image above.
                let lo = sys::KEPT_PAGES as u32;
                procmgr::ledger().limit(lo, lo + s.pool.app_pages as u32);
                answer(Ok(()))
            }
            (_, Some(s)) if sealed && m.op > SEAL => s.handle(&m, window()),
            _ => answer(Err(EINVAL)),
        };
        if let Some(s) = server.as_ref() {
            let st = status_page();
            s.status(st);
            st[ST_TOTAL] = POOL_PAGES as u32;
            st[ST_APP_PAGES] = s.pool.app_pages as u32;
            st[ST_REFUSED] = s.pool.refused;
            st[ST_HEAP_FREE] = (heap::HEAP.free() >> 10) as u32;
        }
        reply.reply();
    }
}

/// Measurement images only (cfg measure_rt; docs/open-runtime-instances.md):
/// one process manager for several Open Runtimes, each a client with its own
/// badge, window, status page, CSpace, VSpace and fault endpoint. App slots
/// stay one set: a runtime CLAIMs a free one and uses the slot's number as
/// its app index, so no request is translated. Runtime 0 boots as before;
/// another runtime's BOOT takes its heap and two screen surfaces from the
/// pool (mapped at the addresses runtime 0 has them) and its SEAL changes
/// nothing. Not enforced, as the split would: which runtime may use which
/// slot beyond NEW's owner check, rights, the empty owner.
#[cfg(measure_rt)]
mod clients {
    use super::*;
    use alloc::vec::Vec;

    const NONE: u8 = 0xff;
    /// supervisor.c OPEN_SURFACE_VA and SURFACE_STEP; its surfaces' bytes
    /// (720 x 1600 x 4 and a page), whole pages.
    const SURFACE_VA: u64 = 0x0800_0000;
    const SURFACE_STEP: u64 = 0x0080_0000;
    const SURFACE_PAGES: usize = (720 * 1600 * 4 + 4096 + PAGE - 1) / PAGE;

    #[derive(Default)]
    struct Client {
        booted: bool,
        sealed: bool,
        heap: Vec<u32>,
        surfaces: Vec<u32>,
        tables: u32,
    }

    fn window_va(c: usize) -> usize {
        if c == 0 { sys::WINDOW_VA } else { 0x0c00_0000 + c * 0x2_0000 }
    }
    fn status_va(c: usize) -> usize {
        if c == 0 { sys::STATUS_VA } else { window_va(c) + 0x1_0000 }
    }
    fn client(badge: u32) -> Option<usize> {
        if badge == OPEN_RUNTIME {
            Some(0)
        } else if badge > CLIENT_BADGE && badge < CLIENT_BADGE + CLIENTS as u32 {
            Some((badge - CLIENT_BADGE) as usize)
        } else {
            None
        }
    }

    /// Count the tables a mapping makes (map_making_tables makes up to three).
    fn map_counting(k: &mut Kernel, tables: u32, cap: u32, pd: u32, va: u64, made: &mut u32) -> Result<(), i32> {
        let mut levels = 0;
        loop {
            match sys::page_map(cap, pd, va, true, false) {
                Err(e) if e == sys::FAILED_LOOKUP && levels < 3 => {
                    let pt = k.object(tables, Object::PageTable, 0)?;
                    sys::pt_map(pt, pd, va)?;
                    levels += 1;
                    *made += 1;
                }
                r => return r,
            }
        }
    }

    /// A page of the pool, out of this process's view, into the client's at `va`.
    fn give(s: &mut server::Server, cl: &mut Client, va: u64) -> Result<u32, i32> {
        let index = s.pool.take().ok_or(ENOMEM)?;
        let cap = s.pool.cap(index);
        sys::page_unmap(cap);
        let mut made = 0;
        let r = map_counting(&mut s.k, sys::view_tables(), cap, sys::rt_pd(), va, &mut made);
        cl.tables += made;
        if r.is_err() {
            let _ = sys::page_map(cap, sys::SLOT_PD, page_va(index) as u64, true, false);
            s.pool.give_back(index);
            return Err(ENOMEM);
        }
        Ok(index)
    }

    fn take_back(s: &mut server::Server, pages: &mut Vec<u32>) -> u32 {
        let n = pages.len() as u32;
        for index in pages.drain(..) {
            let cap = s.pool.cap(index);
            sys::page_unmap(cap);
            let _ = sys::page_map(cap, sys::SLOT_PD, page_va(index) as u64, true, false);
            s.pool.give_back(index);
        }
        n
    }

    fn boot_client(s: &mut server::Server, cl: &mut Client) -> Message {
        for i in 0..HEAP_PAGES {
            match give(s, cl, (sys::POOL_VA + i * PAGE) as u64) {
                Ok(index) => cl.heap.push(index),
                Err(e) => {
                    take_back(s, &mut cl.heap);
                    return answer(Err(e));
                }
            }
        }
        for n in 0..2u64 {
            for p in 0..SURFACE_PAGES {
                match give(s, cl, SURFACE_VA + n * SURFACE_STEP + (p * PAGE) as u64) {
                    Ok(index) => cl.surfaces.push(index),
                    Err(e) => {
                        take_back(s, &mut cl.heap);
                        take_back(s, &mut cl.surfaces);
                        return answer(Err(e));
                    }
                }
            }
        }
        cl.booted = true;
        with_words(Message::new(0, 0, s.slices.len() as u32), &[HEAP_PAGES as u64, s.pool.app_pages as u64, POOL_PAGES as u64])
    }

    pub fn run() -> ! {
        unsafe { heap::HEAP.add(core::ptr::addr_of_mut!(BOOT_HEAP) as usize, 128 * 8) };
        let mut k = Kernel::new();
        let mut server: Option<server::Server> = None;
        let mut image_va = 0usize;
        let mut cls: Vec<Client> = Vec::new();
        let mut owner = [NONE; SLOTS];
        let mut pool_owner = 0usize;
        loop {
            let (badge, m) = Message::receive(sys::SLOT_SERVER);
            // The supervisor: a runtime has stopped (or asks what one holds).
            if badge == CLIENT_BADGE + 0xff {
                let c = m.key as usize;
                let reply = match (m.op, server.as_mut()) {
                    (CLIENT_END, Some(s)) if c > 0 && c < cls.len() => {
                        sys::set_client(c);
                        let mut back = 0u32;
                        for j in 0..SLOTS {
                            if owner[j] as usize == c {
                                let before = s.pool.available();
                                let _ = s.handle(&Message::new(DROP, j as u32, 0), window(0));
                                back += (s.pool.available() - before) as u32;
                                owner[j] = NONE;
                            }
                        }
                        // Its drops left their surfaces prepared in its own space: back too.
                        let before = s.pool.available();
                        s.drain_surface_pool(usize::MAX);
                        back += (s.pool.available() - before) as u32;
                        if pool_owner == c {
                            pool_owner = 0;
                        }
                        let cl = &mut cls[c];
                        back += take_back(s, &mut cl.heap) + take_back(s, &mut cl.surfaces);
                        let tables = cl.tables;
                        *cl = Client { tables, ..Client::default() };
                        sys::set_client(0);
                        Message::new(0, 0, back).with_arg(tables)
                    }
                    (CLIENT_INFO, Some(s)) if c < cls.len() => {
                        let cl = &cls[c];
                        let held = (cl.heap.len() + cl.surfaces.len()) as u32;
                        with_words(Message::new(0, 0, held), &[cl.heap.len() as u64, cl.surfaces.len() as u64, cl.tables as u64, s.pool.available() as u64])
                    }
                    _ => answer(Err(EINVAL)),
                };
                reply.reply();
                continue;
            }
            let Some(c) = client(badge) else { continue };
            while cls.len() <= c {
                cls.push(Client::default());
            }
            sys::set_client(c);
            let sealed = cls[c].sealed;
            let reply = match (m.op, server.as_mut()) {
                (BOOT, None) if c == 0 => match cut(&mut k) {
                    Ok(pool) => {
                        let mut slices = alloc::vec::Vec::new();
                        for from in [sys::SLOT_KERNEL, sys::SLOT_KERNEL2, sys::SLOT_KERNEL3, sys::SLOT_KERNEL4] {
                            while slices.len() < SLOTS {
                                match k.object(from, Object::Untyped, APP_KERNEL_BITS) {
                                    Ok(u) => slices.push(u),
                                    Err(_) => break,
                                }
                            }
                        }
                        let n = slices.len() as u32;
                        let app_pages = pool.app_pages;
                        k.reserve_slots();
                        let s = server::Server::new(core::mem::replace(&mut k, Kernel::new()), pool, slices, app_pages);
                        let r = with_words(Message::new(0, 0, n), &[HEAP_PAGES as u64, app_pages as u64, POOL_PAGES as u64]);
                        server = Some(s);
                        cls[0].booted = true;
                        r
                    }
                    Err(e) => answer(Err(-(e.abs()))),
                },
                // Another runtime before runtime 0 has cut the pool: it asks again.
                (BOOT, None) => answer(Err(EBUSY)),
                (BOOT, Some(s)) if c > 0 && !cls[c].booted => boot_client(s, &mut cls[c]),
                (IMAGE, Some(s)) if c == 0 && !sealed && image_va == 0 => match s.pool.take_top_index(m.value as usize) {
                    Some(first) => {
                        let mut ok = true;
                        for i in first..first + m.value {
                            ok &= sys::runtime_show(&mut s.k, &s.pool, i);
                        }
                        image_va = page_va(first);
                        if ok { with_words(Message::new(0, 0, 0), &[image_va as u64]) } else { answer(Err(ENOMEM)) }
                    }
                    None => answer(Err(ENOMEM)),
                },
                (SEAL, Some(s)) if !sealed => {
                    if c == 0 {
                        let lo = sys::KEPT_PAGES as u32;
                        procmgr::ledger().limit(lo, lo + s.pool.app_pages as u32);
                    }
                    cls[c].sealed = true;
                    answer(Ok(()))
                }
                // A free slot, or one this runtime claimed and never used
                // (a launch that failed before NEW).
                (CLAIM, Some(s)) if sealed => match (0..s.spaces.len())
                    .find(|&j| owner[j] == NONE && s.spaces[j].is_none())
                    .or_else(|| (0..s.spaces.len()).find(|&j| owner[j] as usize == c && s.spaces[j].is_none()))
                {
                    Some(j) => {
                        owner[j] = c as u8;
                        Message::new(0, 0, j as u32)
                    }
                    None => answer(Err(ENOMEM)),
                },
                (NEW, Some(s)) if sealed && (m.key as usize) < SLOTS && owner[m.key as usize] != NONE && owner[m.key as usize] as usize != c => {
                    let _ = s;
                    answer(Err(EBUSY))
                }
                (_, Some(s)) if sealed && m.op > SEAL => {
                    let j = m.key as usize;
                    if m.op == NEW && j < SLOTS {
                        owner[j] = c as u8;
                    }
                    // The prepared surfaces (server.rs surface_pool) are mapped in
                    // the runtime that left them: another's takes them back first.
                    if matches!(m.op, SURFACE | SURFACE_PREWARM | DROP | DESTROY) && pool_owner != c {
                        sys::set_client(pool_owner);
                        s.drain_surface_pool(usize::MAX);
                        sys::set_client(c);
                        pool_owner = c;
                    }
                    let r = s.handle(&m, window(c));
                    if m.op == DROP && j < SLOTS && owner[j] as usize == c {
                        owner[j] = NONE;
                    }
                    r
                }
                _ => answer(Err(EINVAL)),
            };
            if let Some(s) = server.as_ref() {
                let st = status(c);
                s.status(st);
                st[ST_TOTAL] = POOL_PAGES as u32;
                st[ST_APP_PAGES] = s.pool.app_pages as u32;
                st[ST_REFUSED] = s.pool.refused;
                st[ST_HEAP_FREE] = (heap::HEAP.free() >> 10) as u32;
            }
            reply.reply();
        }
    }

    fn window(c: usize) -> &'static mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(window_va(c) as *mut u8, WINDOW) }
    }
    fn status(c: usize) -> &'static mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(status_va(c) as *mut u32, ST_WORDS) }
    }
}
