//! The process manager (component 27, system/procmgr) holds every app's
//! memory; the Open Runtime asks it (runtime/open/memory.rs). These tests
//! join the two shipped sides through an in-memory link and check what the
//! split is for: the runtime maps no frame it was not given, sees no app's
//! pages but the screen surfaces it shares on purpose, a request names one
//! app's memory only, a running app is never loaded into again, an app's
//! regions are bounded, and a fault of the runtime in the middle of a
//! request sequence leaves nothing behind (contain.rs).
use crate::kernel::{self, sys::HW};
use crate::open::contain;
use crate::open::memory::{self, proto, Link, Space};
use crate::open::vma::MAX_REGIONS;
use crate::open::pool::{Kernel, Pool, PAGES};
use crate::open::procmgr::{self, frames, Access, Layout, PROT_EXEC, PROT_READ, PROT_WRITE};
use crate::open::server::Server;
use crate::protocol::Message;
use crate::world::program;
use std::cell::RefCell;
use std::rc::Rc;

struct Phone {
    server: Server,
    window: Vec<u8>,
    status: Vec<u32>,
}
struct Wire(Rc<RefCell<Phone>>);
impl Link for Wire {
    fn call(&mut self, m: Message) -> Message {
        let mut p = self.0.borrow_mut();
        let Phone { server, window, status } = &mut *p;
        let r = server.handle(&m, window);
        server.status(status);
        r
    }
    fn window(&mut self) -> &mut [u8] {
        // The link is borrowed for one copy at a time.
        let p = unsafe { &mut *self.0.as_ptr() };
        &mut p.window
    }
    fn status(&self, word: usize) -> u32 {
        self.0.borrow().status[word]
    }
}

/// A process manager with `pages` pool pages and four app slots, linked to this thread's runtime side.
fn manager(pages: usize) -> Rc<RefCell<Phone>> {
    kernel::reset();
    *procmgr::ledger() = frames::Frames::new(0, u32::MAX);
    let server = Server::new(Kernel::new(), Pool::with_pages(pages), vec![501, 502, 503, 504], pages);
    let phone = Rc::new(RefCell::new(Phone { server, window: vec![0; proto::WINDOW], status: vec![0; proto::ST_WORDS] }));
    {
        let mut p = phone.borrow_mut();
        let Phone { server, status, .. } = &mut *p;
        server.status(status);
    }
    memory::host::set(Box::new(Wire(phone.clone())));
    phone
}

/// A raw request, as a runtime that ignores memory.rs could send it.
fn ask(op: u32, slot: usize, value: u32, w: &[u64]) -> Message {
    memory::host::with(|l| l.call(proto::request(op, slot, value, 0, w)))
}

/// THREAD for thread `n` of slot `j`, its TCB copied to the runtime's slot `rt`, with the badge it must have.
fn thread(j: usize, n: u32, rt: u64) -> Message {
    memory::host::with(|l| l.call(proto::request(proto::THREAD, j, n, proto::fault_badge(j, n as usize), &[rt, 0])))
}

/// A program loaded in slot `j` at the fixed layout, with one thread.
fn started(j: usize, tag: &str) -> Space {
    let mut k = Kernel::new();
    let mut s = Space::new(&mut k, j as u32).expect("a new space");
    let mut nothing = ();
    let image = program(tag);
    let l = memory::load(&mut s, &mut k, &mut nothing, &image, None, &["/apps/x".to_string()], &[], [7; 16], Layout::fixed()).expect("loaded");
    s.add(s.layout.stubs, s.layout.stubs + memory::WINDOW, PROT_READ | PROT_EXEC);
    assert!(s.resolve(&mut k, &mut nothing, s.layout.stubs).is_some());
    assert!(s.sp_ok(l.sp));
    s
}

trait SpOk {
    fn sp_ok(&self, sp: u64) -> bool;
}
impl SpOk for Space {
    fn sp_ok(&self, sp: u64) -> bool {
        self.find(sp).is_some_and(|v| v.prot & PROT_WRITE != 0)
    }
}

#[test]
fn the_runtime_sees_no_app_page_only_the_surfaces_it_shares() {
    let phone = manager(PAGES);
    let mut a = started(0, "a");
    let mut b = started(1, "b");
    let (mut k, mut p) = (Kernel::new(), ());
    let sp = a.layout.stack_top - 4096;
    assert!(a.write(&mut k, &mut p, sp, b"secret of app a"));
    assert!(b.fault(&mut k, &mut p, sp, Access::Write));
    // Loading, faulting and copying showed the runtime no page.
    assert!(HW.with(|h| h.borrow().runtime_view.is_empty()), "the runtime sees an app page");
    // A screen surface is the one window: exactly its pages, and only while the app holds it.
    let pages = memory::surface(0, 8).expect("a surface");
    assert_eq!(HW.with(|h| h.borrow().runtime_view.iter().copied().collect::<Vec<_>>()), {
        let mut v = pages.clone();
        v.sort();
        v
    });
    memory::drop_slot(0);
    assert!(HW.with(|h| h.borrow().runtime_view.is_empty()), "a closed app's surface stays visible");
    drop(phone);
}

#[test]
fn the_runtime_cannot_map_a_frame_it_was_not_given() {
    let phone = manager(PAGES);
    let mut a = started(0, "a");
    let _b = started(1, "b");
    let (mut k, mut p) = (Kernel::new(), ());
    let sp = a.layout.stack_top - 4096;
    assert!(a.write(&mut k, &mut p, sp, b"secret"));
    // The pool page behind app a's stack, which a compromised runtime might name.
    let pd_a = phone.borrow().server.spaces[0].as_ref().unwrap().pd;
    let a_page = (0..PAGES as u32).find(|&i| procmgr::ledger().owner(i) == pd_a).expect("a page of a's");
    let free_page = (0..PAGES as u32).rev().find(|&i| procmgr::ledger().owner(i) == 0).unwrap();
    let mmap = 0x3000_0000;
    assert_eq!(ask(proto::ADD, 1, PROT_READ | PROT_WRITE, &[mmap, mmap + 0x10000]).op, 0);
    for page in [a_page, free_page] {
        let r = ask(proto::MAP, 1, page, &[mmap]);
        assert_eq!(r.op as i32, -13, "page {page} mapped into app b");
    }
    // Not even app a's own surface page goes to app b, and a's goes to a once.
    let surface = memory::surface(0, 4).unwrap();
    assert_eq!(ask(proto::MAP, 1, surface[0], &[mmap]).op as i32, -13);
    assert_eq!(ask(proto::ADD, 0, PROT_READ | PROT_WRITE, &[mmap, mmap + 0x10000]).op, 0);
    assert_eq!(ask(proto::MAP, 0, surface[0], &[mmap]).op, 0);
    assert_ne!(ask(proto::MAP, 0, surface[0], &[mmap + 0x1000]).op, 0, "a page mapped twice");
    // Threads go only into the runtime's own dynamic slots, never over one in use.
    assert_ne!(thread(0, 0, 8).op, 0, "a TCB copied over a supervisor slot");
    assert_eq!(thread(0, 0, 100).op, 0);
    assert_ne!(thread(0, 1, 100).op, 0, "a TCB copied over another");
    assert_ne!(thread(0, 300, 101).op, 0, "a thread past the app's CNode");
}

#[test]
fn a_request_reads_and_writes_one_apps_own_memory_only() {
    let _phone = manager(PAGES);
    let mut a = started(0, "a");
    let mut b = started(1, "b");
    let (mut k, mut p) = (Kernel::new(), ());
    let sp = a.layout.stack_top - 4096;
    assert!(a.write(&mut k, &mut p, sp, b"secret of app a"));
    // The same address in app b is app b's memory.
    let mut got = [0u8; 15];
    assert!(b.read(&mut k, &mut p, sp, &mut got));
    assert_ne!(&got, b"secret of app a");
    assert!(a.read(&mut k, &mut p, sp, &mut got));
    assert_eq!(&got, b"secret of app a");
    // Outside an app's regions, or into its code, nothing moves, whoever asks.
    for (op, va) in [(proto::READ, 0x1000u64), (proto::WRITE, 0x20d90)] {
        let r = ask(op, 0, 0, &[va, 4, 0, 4]);
        assert_eq!(r.op as i32, proto::EFAULT, "op {op} at {va:#x}");
    }
    // A piece of a range is checked against the whole range.
    let r = ask(proto::WRITE, 0, 0, &[sp, 0x0100_0000, 0, 4]);
    assert_eq!(r.op as i32, proto::EFAULT, "a write whose range runs off the stack");
    // No executable memory from the runtime: data cannot become code.
    assert_ne!(ask(proto::ADD, 0, PROT_READ | PROT_EXEC, &[0x3000_0000, 0x3001_0000]).op, 0);
    assert_ne!(ask(proto::PROTECT, 0, PROT_READ | PROT_EXEC, &[sp & !0xffff, (sp & !0xffff) + 0x10000]).op, 0);
    // Nor a second trampoline region.
    let stubs = a.layout.stubs;
    assert_ne!(ask(proto::ADD, 0, PROT_READ | PROT_EXEC, &[stubs, stubs + 0x10000]).op, 0);
}

#[test]
fn the_runtimes_copy_of_the_regions_follows_the_process_manager() {
    let phone = manager(PAGES);
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let at = a.free_range(0x40000).unwrap();
    a.add(at, at + 0x40000, PROT_READ | PROT_WRITE);
    a.remove(&mut k, &mut p, at + 0x10000, at + 0x20000);
    assert!(a.protect(at + 0x20000, at + 0x30000, PROT_READ).is_ok());
    let brk = a.brk;
    assert_eq!(a.set_brk(&mut k, &mut p, brk + 0x5000), brk + 0x5000);
    assert_eq!(a.set_brk(&mut k, &mut p, brk + 0x1000), brk + 0x1000);
    // munmap over the trampoline keeps it, on both sides.
    a.remove(&mut k, &mut p, a.layout.stubs - 0x10000, a.layout.stubs + 0x20000);
    let server_vmas = phone.borrow().server.spaces[0].as_ref().unwrap().vmas.clone();
    assert_eq!(a.vmas, server_vmas);
    let mut fresh = Space { near: Default::default(), index: 0, vmas: Vec::new(), brk_start: 0, brk: 0, layout: Layout::native(), object_slots: Vec::new() };
    assert!(fresh.refresh());
    assert_eq!((fresh.vmas, fresh.brk), (server_vmas, a.brk));
}

#[test]
fn fork_copies_and_drop_gives_everything_back() {
    let phone = manager(PAGES);
    let free = phone.borrow().server.pool.available();
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let sp = a.layout.stack_top - 4096;
    assert!(a.write(&mut k, &mut p, sp, b"parent"));
    let mut child = Space::new(&mut k, 2).unwrap();
    assert!(a.fork_into(&mut child, &mut k, &mut p).is_ok());
    let mut got = [0u8; 6];
    assert!(child.read(&mut k, &mut p, sp, &mut got));
    assert_eq!(&got, b"parent");
    assert!(child.write(&mut k, &mut p, sp, b"child!"));
    assert!(a.read(&mut k, &mut p, sp, &mut got));
    assert_eq!(&got, b"parent", "fork shared a page");
    let _ = memory::surface(0, 8).unwrap();
    for j in [0, 2] {
        memory::drop_slot(j);
    }
    assert_eq!(phone.borrow().server.pool.available(), free, "pages kept after the apps went");
    assert!(HW.with(|h| h.borrow().revoked.contains(&501) && h.borrow().revoked.contains(&503)));
    // The slot is free for the next app.
    assert!(Space::new(&mut k, 0).is_ok());
}

#[test]
fn a_running_app_is_never_loaded_into_again() {
    let _phone = manager(PAGES);
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let sp = a.layout.stack_top - 4096;
    assert!(a.write(&mut k, &mut p, sp, b"kept"));
    let (code, layout) = (a.find(a.layout.pie_base).copied(), a.layout);
    // Another program, its code planned over app a's: refused at its first step.
    let other = program("evil");
    let r = memory::load(&mut a, &mut k, &mut p, &other, None, &["/apps/x".to_string()], &[], [1; 16], Layout::fixed());
    assert!(r.is_err(), "a program loaded into a running app");
    for step in [proto::LOAD_BEGIN, proto::LOAD_DATA, proto::LOAD_ARGS, proto::LOAD_FINISH] {
        assert_ne!(ask(proto::LOAD, 0, step, &[0, 16]).op, 0, "LOAD step {step} taken by a running app");
    }
    assert!(a.refresh());
    assert_eq!((a.find(a.layout.pie_base).copied(), a.layout), (code, layout), "its code or layout changed");
    let mut got = [0u8; 4];
    assert!(a.read(&mut k, &mut p, sp, &mut got));
    assert_eq!(&got, b"kept");
    // Nor is a forked child (its memory is the copy), nor a space given regions first.
    let mut child = Space::new(&mut k, 2).unwrap();
    assert!(a.fork_into(&mut child, &mut k, &mut p).is_ok());
    assert!(memory::load(&mut child, &mut k, &mut p, &other, None, &[], &[], [1; 16], Layout::fixed()).is_err());
    let mut fresh = Space::new(&mut k, 3).unwrap();
    assert_eq!(ask(proto::FORK, 0, 3, &[]).op, 0, "fork into a new space");
    assert_ne!(ask(proto::FORK, 0, 3, &[]).op, 0, "a second fork over the first copy");
    fresh.index = 3;
    memory::drop_slot(3);
    let mut used = Space::new(&mut k, 3).unwrap();
    used.add(0x3000_0000, 0x3001_0000, PROT_READ | PROT_WRITE);
    assert!(memory::load(&mut used, &mut k, &mut p, &other, None, &[], &[], [1; 16], Layout::fixed()).is_err(), "a load over regions added first");
    // A new space takes one program, and its trampoline once that is loaded.
    memory::drop_slot(3);
    let mut new = Space::new(&mut k, 3).unwrap();
    let stubs = Layout::fixed().stubs;
    assert_ne!(ask(proto::ADD, 3, PROT_READ | PROT_EXEC, &[stubs, stubs + memory::WINDOW]).op, 0, "a trampoline before any program");
    assert!(memory::load(&mut new, &mut k, &mut p, &other, None, &["/apps/x".to_string()], &[], [1; 16], Layout::fixed()).is_ok());
}

#[test]
fn a_runtime_fault_in_the_middle_of_a_load_leaves_nothing_behind() {
    let phone = manager(PAGES);
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let sp = a.layout.stack_top - 4096;
    assert!(a.write(&mut k, &mut p, sp, b"app a goes on"));
    let free = phone.borrow().server.pool.available();
    // The runtime (contain.rs) starts work for slot 1 and loads a program
    // there part way: its headers, its plan, one piece of a segment.
    let state = contain::State::new();
    assert_eq!(state.enter(), contain::Entry::Cold);
    state.settle(0x1000_0000);
    state.serve(1);
    let _b = Space::new(&mut k, 1).unwrap();
    let image = program("b");
    let n = image.len().min(proto::WINDOW);
    memory::host::with(|l| l.window()[..n].copy_from_slice(&image[..n]));
    assert_eq!(ask(proto::LOAD, 1, proto::LOAD_HEAD, &[image.len() as u64, n as u64]).op, 0);
    memory::host::with(|l| proto::encode_layout(&Layout::fixed(), &mut l.window()[..proto::LAYOUT_BYTES]));
    assert_eq!(ask(proto::LOAD, 1, proto::LOAD_BEGIN, &[]).op, 0);
    let plan = memory::elf::plan(&image).unwrap();
    let seg = &plan.segs[0];
    let len = (seg.filesz as usize).min(proto::WINDOW);
    memory::host::with(|l| l.window()[..len].copy_from_slice(&image[seg.offset as usize..seg.offset as usize + len]));
    assert_eq!(ask(proto::LOAD, 1, proto::LOAD_DATA, &[seg.offset, len as u64]).op, 0);
    assert!(phone.borrow().server.pool.available() < free, "the load placed pages");
    // Here the runtime faults. The supervisor starts it again; it finds the
    // slot it was working for empty in its table and gives it back.
    let served = match state.enter() {
        contain::Entry::Warm { served, .. } => served,
        e => panic!("not a warm start: {e:?}"),
    };
    struct Table {
        present: [bool; 4],
        revoked: Vec<usize>,
        home: Option<usize>,
        front: Option<usize>,
    }
    impl contain::Host for Table {
        fn slots(&self) -> usize {
            4
        }
        fn present(&self, i: usize) -> bool {
            self.present[i]
        }
        fn close(&mut self, i: usize) {
            self.present[i] = false;
            memory::drop_slot(i);
        }
        fn revoke(&mut self, i: usize) {
            self.revoked.push(i);
            memory::drop_slot(i); // mod.rs `revoke`
        }
        fn home(&mut self) -> &mut Option<usize> {
            &mut self.home
        }
        fn front(&mut self) -> &mut Option<usize> {
            &mut self.front
        }
        fn home_tried(&self) -> bool {
            false
        }
        fn start_home(&mut self) {}
        fn show_home(&mut self) {}
    }
    let mut table = Table { present: [true, false, false, false], revoked: Vec::new(), home: Some(0), front: Some(0) };
    assert_eq!(contain::recover(&mut table, served), contain::Verdict::Reclaim(1));
    assert!(table.revoked.contains(&1));
    // Every page of the half-made program is back, its load is gone, its kernel memory revoked.
    assert_eq!(phone.borrow().server.pool.available(), free, "pages kept by the half-made load");
    assert_ne!(ask(proto::LOAD, 1, proto::LOAD_DATA, &[seg.offset, len as u64]).op, 0, "the old load goes on");
    assert!(HW.with(|h| h.borrow().revoked.contains(&502)));
    // The slot takes the next app, and app a never noticed.
    let mut b = started(1, "b");
    let mut got = [0u8; 13];
    assert!(a.read(&mut k, &mut p, sp, &mut got));
    assert_eq!(&got, b"app a goes on");
    assert!(b.read(&mut k, &mut p, sp, &mut got));
    assert_ne!(&got, b"app a goes on");
}

#[test]
fn an_apps_regions_are_bounded_and_all_reach_the_runtime() {
    let phone = manager(PAGES);
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let base = 0x3000_0000u64;
    let mut added = 0;
    loop {
        let at = base + added * 0x2000;
        let r = ask(proto::ADD, 0, PROT_READ | PROT_WRITE, &[at, at + 0x1000]);
        if r.op != 0 {
            assert_eq!(r.op as i32, -12, "refused with ENOMEM");
            break;
        }
        added += 1;
        assert!(added as usize <= MAX_REGIONS, "no bound on an app's regions");
    }
    let count = phone.borrow().server.spaces[0].as_ref().unwrap().vmas.len();
    assert!(count <= MAX_REGIONS && count + 1 >= MAX_REGIONS, "{count} regions");
    // At the bound: a split is ENOMEM too, a whole region still goes.
    assert_eq!(ask(proto::REMOVE, 0, 0, &[base + 0x400, base + 0x800]).op as i32, -12);
    assert_eq!(ask(proto::PROTECT, 0, PROT_READ, &[base + 0x400, base + 0x800]).op as i32, -12);
    assert_eq!(ask(proto::REMOVE, 0, 0, &[base, base + 0x1000]).op, 0);
    // The runtime's copy is every region, more than one window holds.
    assert!(count > proto::max_regions());
    assert!(a.refresh());
    assert_eq!(a.vmas, phone.borrow().server.spaces[0].as_ref().unwrap().vmas);
    // And fork's child has them all.
    let mut child = Space::new(&mut k, 2).unwrap();
    assert!(a.fork_into(&mut child, &mut k, &mut p).is_ok());
    assert_eq!(child.vmas.len(), count - 1);
    assert!(!a.room(base + 0x2400, base + 0x2800, 1), "the runtime's own check agrees");
}

#[test]
fn an_apps_fault_endpoint_cannot_receive_and_names_its_own_threads_only() {
    use crate::open::sender;
    let _phone = manager(PAGES);
    let _a = started(0, "a");
    let _b = started(1, "b");
    // Each thread's fault endpoint may send (and grant-reply, for the
    // kernel's fault) but neither receive nor grant: an app that held a
    // receiving copy could take other apps' calls off the Open Runtime's
    // endpoint and answer them with registers of its choosing.
    assert_eq!(thread(0, 0, 100).op, 0);
    assert_eq!(thread(1, 0, 101).op, 0);
    assert_eq!(thread(1, 1, 102).op, 0);
    let rights = HW.with(|h| h.borrow().fault_rights.clone());
    assert_eq!(rights.len(), 3);
    for r in rights {
        assert_eq!(r & 1, 1, "a fault endpoint that cannot send");
        assert_eq!(r & 8, 8, "a fault endpoint without grant-reply (the kernel would not deliver faults)");
        assert_eq!(r & 2, 0, "an app may receive on the Open Runtime's fault endpoint");
        assert_eq!(r & 4, 0, "an app may grant the Open Runtime capabilities");
    }
    // The badge minted is the slot's and the thread's: a runtime asking for
    // another app's badge, or none, is refused.
    let badges: Vec<u32> = HW.with(|h| h.borrow().threads.iter().map(|t| t.2).collect());
    assert_eq!(badges, [proto::fault_badge(0, 0), proto::fault_badge(1, 0), proto::fault_badge(1, 1)]);
    for (j, n, badge) in [(0, 1, proto::fault_badge(1, 1)), (0, 1, 0), (1, 2, proto::fault_badge(1, 3))] {
        let r = memory::host::with(|l| l.call(proto::request(proto::THREAD, j, n, badge, &[110, 0])));
        assert_ne!(r.op, 0, "slot {j} thread {n} minted badge {badge:#x}");
    }
    // Every badge decodes to the app and thread it was made for; the
    // notification bits and 0 name no app.
    for j in 0..proto::SLOTS {
        for n in [0, 1, 200] {
            assert_eq!(sender::fault_sender(proto::fault_badge(j, n)), Some((j, n)));
        }
    }
    for badge in [0, 1 << 26, 1 << 27, (1 << 27) | (1 << 26), 5 << 12] {
        assert_eq!(sender::fault_sender(badge), None, "badge {badge:#x}");
    }
    // A thread's own message on the endpoint is served like its call; one
    // naming a sibling that ended or waits in a saved call cannot be the
    // kernel's (it would overwrite the saved call, leaking a slot of the
    // runtime's CSpace each time): mod.rs closes the app.
    assert_eq!(sender::forged(true, false), None);
    assert!(sender::forged(false, false).is_some());
    assert!(sender::forged(true, true).is_some());
    assert!(sender::forged(false, true).is_some());
}

#[test]
fn add_code_maps_ro_exec_shared_library_and_enforces_wx() {
    let _phone = manager(PAGES);
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let base = a.free_range(0x1_0000).unwrap();
    // ADD_CODE maps read+exec (never writable) and POKE_CODE writes the bytes.
    assert!(a.add_code(base, base + 0x1_0000).is_ok());
    let code = [0xd65f_03c0u32.to_le_bytes()].concat(); // AArch64 `ret`
    assert!(a.poke_code(&mut k, &mut p, base, &code));
    a.sync_code(base, base + 0x1_0000);
    // Writable write to the RO+exec region is refused.
    assert!(!a.write(&mut k, &mut p, base, &code));
    // POKE_CODE into a writable region is refused.
    let rw = a.free_range(0x1_0000).unwrap();
    a.add(rw, rw + 0x1_0000, PROT_READ | PROT_WRITE);
    assert!(!a.poke_code(&mut k, &mut p, rw, &code));
    // Ordinary ADD with PROT_WRITE | PROT_EXEC is still refused.
    let wx = a.free_range(0x1_0000).unwrap();
    assert_ne!(ask(proto::ADD, 0, PROT_READ | PROT_WRITE | PROT_EXEC, &[wx, wx + 0x1_0000]).op, 0);
}

/// An AArch64 app's vDSO (runtime/arch/vdso64.rs): GATE64 writes the image
/// and its clock data into the trampoline window beside the signal gate,
/// where AT_SYSINFO_EHDR points; the app cannot change, unmap or remap it;
/// CLOCK64 brings a new wall clock under the sequence word; fork copies it
/// and each process's data then goes its own way.
#[test]
fn an_aarch64_apps_vdso_is_in_its_trampoline_window_and_follows_the_wall_clock() {
    use crate::open::{signal64, vdso64};
    let phone = manager(PAGES);
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let stubs = a.layout.stubs;
    let (hz, wall) = (19_200_000u64, 1_795_000_000 * 1_000_000_000u64);
    assert!(memory::install_gate(&mut a, &mut k, &mut p, hz, wall));
    let read = |s: &mut Space, k: &mut Kernel, at: u64, n: usize| {
        let mut b = vec![0u8; n];
        assert!(s.read(k, &mut (), stubs + at, &mut b), "reading the window at {at:#x}");
        b
    };
    assert_eq!(read(&mut a, &mut k, vdso64::OFFSET, vdso64::LEN), vdso64::IMAGE, "the image at AT_SYSINFO_EHDR");
    assert_eq!(read(&mut a, &mut k, vdso64::VVAR, vdso64::VVAR_BYTES), vdso64::vvar(2, hz, wall), "its clock data");
    assert_eq!(read(&mut a, &mut k, signal64::GATE_OFFSET, 4), signal64::GATE[0].to_le_bytes(), "the gate is still there");
    assert_eq!(procmgr::vdso_ehdr(&a.layout, true), Some(stubs + vdso64::OFFSET), "AArch64: AT_SYSINFO_EHDR");
    assert_eq!(procmgr::vdso_ehdr(&a.layout, false), None, "AArch32: none");
    // Read-execute and the runtime's: no write, no other protection, no unmapping.
    assert_eq!(a.find(stubs + vdso64::VVAR).map(|v| v.prot), Some(PROT_READ | PROT_EXEC));
    assert!(!a.write(&mut k, &mut p, stubs + vdso64::VVAR, b"x"));
    assert!(a.refuses(stubs + vdso64::VVAR, stubs + vdso64::VVAR + 0x1000, PROT_READ));
    a.remove(&mut k, &mut p, stubs, stubs + memory::WINDOW);
    assert!(a.find(stubs + vdso64::OFFSET).is_some(), "munmap kept the window");
    // The wall clock is set: the new base, the sequence two on.
    assert!(a.clock64(hz, wall + 5));
    assert_eq!(read(&mut a, &mut k, vdso64::VVAR, vdso64::VVAR_BYTES), vdso64::vvar(4, hz, wall + 5));
    // fork: the child has the parent's data, then its own.
    let mut child = Space::new(&mut k, 2).unwrap();
    assert!(a.fork_into(&mut child, &mut k, &mut p).is_ok());
    assert_eq!(read(&mut child, &mut k, vdso64::OFFSET, vdso64::LEN), vdso64::IMAGE);
    assert!(child.clock64(hz, wall + 9));
    assert_eq!(read(&mut child, &mut k, vdso64::VVAR, vdso64::VVAR_BYTES), vdso64::vvar(6, hz, wall + 9));
    assert_eq!(read(&mut a, &mut k, vdso64::VVAR, vdso64::VVAR_BYTES), vdso64::vvar(4, hz, wall + 5), "the parent's own");
    // An app without the gate's page (AArch32) takes no page for it, and an empty slot none.
    let b = started(1, "b");
    let free = phone.borrow().server.pool.available();
    if !cfg!(page64) {
        assert!(!b.clock64(hz, wall), "no vDSO page: refused");
    }
    assert_eq!(phone.borrow().server.pool.available(), free);
    assert_ne!(ask(proto::CLOCK64, 3, 0, &[hz, wall]).op, 0, "an empty slot");
}

/// A small read fetches the bytes around it for the rest of the call
/// (memory.rs `Near`): reads beside it see what the app holds, and a write,
/// a change of regions or the next call never leaves an old byte behind.
#[test]
fn bytes_read_near_a_small_read_are_never_stale() {
    let _phone = manager(PAGES);
    let mut a = started(0, "a");
    let (mut k, mut p) = (Kernel::new(), ());
    let at = a.free_range(0x1_0000).unwrap();
    a.add(at, at + 0x1_0000, PROT_READ | PROT_WRITE);
    assert!(a.write(&mut k, &mut p, at + 0x100, b"msghdr..iovec..."));
    memory::new_call();
    let mut got = [0u8; 6];
    assert!(a.read(&mut k, &mut p, at + 0x100, &mut got));
    assert_eq!(&got, b"msghdr");
    // Beside it, in the same call: the same bytes as the app has.
    assert!(a.read(&mut k, &mut p, at + 0x108, &mut got[..5]));
    assert_eq!(&got[..5], b"iovec");
    // A write in this call is seen by the next read.
    assert!(a.write(&mut k, &mut p, at + 0x108, b"IOVEC"));
    assert!(a.read(&mut k, &mut p, at + 0x108, &mut got[..5]));
    assert_eq!(&got[..5], b"IOVEC");
    // Unmapped in this call: refused, never answered from what was read.
    assert!(a.read(&mut k, &mut p, at + 0x100, &mut got));
    a.remove(&mut k, &mut p, at, at + 0x1_0000);
    assert!(!a.read(&mut k, &mut p, at + 0x100, &mut got));
    // Mapped again: fresh zeroed memory, not the old bytes.
    a.add(at, at + 0x1_0000, PROT_READ | PROT_WRITE);
    assert!(a.read(&mut k, &mut p, at + 0x100, &mut got));
    assert_eq!(got, [0u8; 6]);
    // A read next to a region the app cannot read still works (only the read's own bytes are asked for).
    let guard = a.free_range(0x2_0000).unwrap();
    a.add(guard, guard + 0x1_0000, 0);
    a.add(guard + 0x1_0000, guard + 0x2_0000, PROT_READ | PROT_WRITE);
    assert!(a.write(&mut k, &mut p, guard + 0x1_0000, b"edge"));
    memory::new_call();
    assert!(a.read(&mut k, &mut p, guard + 0x1_0000, &mut got[..4]));
    assert_eq!(&got[..4], b"edge");
    memory::drop_slot(0);
}
