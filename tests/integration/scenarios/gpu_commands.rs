//! What a game's page tables and the failure ban let an app do.
use super::direct::Game;
use super::*;

const TABLES: u32 = 0xf330_0000;
/// (va page, pa page, descriptor) of every page the installed mesh root maps.
fn leaves() -> Vec<(u32, u32, u64)> {
    let read = |pa: u32| unsafe { (pa_to_va(pa) as *const u64).read_volatile() };
    let mut out = vec![];
    for l1 in 0..4u32 {
        let e = read(TABLES + 8 * l1);
        if e & 1 == 0 { continue }
        for l2 in 0..512u32 {
            let t = read((e as u32 & !4095) + 8 * l2);
            if t & 1 == 0 { continue }
            for l3 in 0..512u32 {
                let p = read((t as u32 & !4095) + 8 * l3);
                if p & 1 != 0 { out.push((l1 << 18 | l2 << 9 | l3, (p as u32) >> 12, p)); }
            }
        }
    }
    out
}
const NG: u64 = 1 << 11;

/// The SMMU keeps a global (nG = 0) translation when it is told to drop one
/// address space (TLBIASID, 0x610): the loader sets nG "distinct ASIDs" for that.
#[test]
fn every_page_of_a_mesh_is_tagged_with_its_own_address_space() {
    let mut g = Game::running();
    let thread = g.submit();
    let all = leaves();
    let global: Vec<_> = all.iter().filter(|l| l.2 & NG == 0).collect();
    assert_eq!(g.p.wait_for(thread).1, 0);
    eprintln!("leaves {} global {} first va {:#x} last va {:#x}", all.len(), global.len(),
        global.first().map_or(0, |l| l.0 << 12), global.last().map_or(0, |l| l.0 << 12));
    assert_eq!(global.len(), 0, "pages of one game that every other address space may hit");
}

/// The architecture's rule, applied to what the shipped code invalidates.
#[test]
fn nothing_of_a_mesh_stays_cached_after_it_retired() {
    let mut g = Game::running();
    let thread = g.submit();
    let mut tlb = leaves(); // (what the draw may have cached)
    hw(|h| h.invalidated.clear());
    assert_eq!(g.p.wait_for(thread).1, 0);
    for (off, v) in hw(|h| h.invalidated.clone()) {
        match off {
            0x610 => tlb.retain(|l| l.2 & NG == 0 || v != 0x201),
            0x618 => tlb.clear(),
            _ => {}
        }
    }
    // (The mesh's own space is dropped as the next draw starts.)
    tlb.retain(|l| l.2 & NG == 0);
    assert!(tlb.is_empty(), "{} translations of the game's outlive its address space, {:#x}..{:#x}", tlb.len(), tlb[0].0 << 12, tlb[tlb.len() - 1].0 << 12);
}

fn one_app_turns_the_gpu_off(pass: bool) -> (u32, u32) {
    let mut p = Phone::new();
    let game = p.game.app;
    p.w.app(game).close(p.game.fd);
    p.after(5 * MS);
    let mut children = 0;
    // One app in front, started once by a person. It forks by itself.
    while p.ready_now() && children < 20 {
        let child = p.w.fork(game);
        children += 1;
        let probe = p.w.app(child).open("/dev/violet/gpu", 2);
        match probe {
            Ok(fd) => { p.w.app(child).close(fd); }
            Err(e) => { // refused: the app is barred, the GPU is not lost
                assert_eq!(e, crate::open::syscall::EBUSY);
                p.w.rt.end(child, 0);
                continue;
            }
        }
        if pass {
            // An app without any signed program: the structured calls alone.
            let fd = p.w.app(child).open("/dev/violet/gpu", 2).unwrap();
            let at = p.w.app(child).mmap(0, 4096, 3, 0x22, -1).unwrap();
            let mut g = Player { app: child, fd, at, client: 0, target: 0 };
            p.put(g, at, &[SIDE, SIDE, 0, 0]);
            assert_eq!(p.ioctl(g, CREATE_TARGET, at), 0);
            g.target = p.words(g, at + 12, 1)[0];
            p.put(g, at + 512, &[proto::PASS_MAGIC, 1, 0, 0, 0, 0, 0, 0]);
            p.put(g, at, &[g.target, 32, 0, 0, 0, 0, at + 512, 0]);
            hw(|h| h.trouble.hang = true); // (stands for a pass longer than the limit)
            let r = p.ioctl(g, ioc(3, 0x86, 32), at);
            assert_ne!(r, 0);
        } else {
            p.game = p.player(child, &signed_mesh(), 0);
            let thread = p.draw();
            hw(|h| h.trouble.hang = true);
            assert_eq!(p.wait_for(thread).1, ENODEV);
        }
        p.w.rt.end(child, 0);
        p.after(5 * MS);
    }
    let resets = p.s.borrow().gpu.resets;
    assert!(p.w.running(game), "the app itself never ended");
    (children, resets)
}
impl Phone {
    fn ready_now(&self) -> bool { self.s.borrow().gpu.ready }
}
#[test]
fn one_app_cannot_use_up_everybodys_recoveries_with_children() {
    let (children, resets) = one_app_turns_the_gpu_off(false);
    assert!(children >= 20, "GPU off until a restart after {children} children, {resets} recoveries");
}
#[test]
fn an_app_without_a_signed_program_cannot_either() {
    let (children, resets) = one_app_turns_the_gpu_off(true);
    assert!(children >= 20, "GPU off until a restart after {children} children, {resets} recoveries");
}

/// Descriptors opened before the first failure are not asked again.
/// One process, no child: `barred` is looked at only where a descriptor is opened.
#[test]
fn descriptors_opened_early_do_not_get_round_the_ban() {
    let mut p = Phone::new();
    let game = p.game.app;
    p.w.app(game).close(p.game.fd);
    p.after(5 * MS);
    let mut fds = vec![];
    while fds.len() < 12 {
        match p.w.app(game).open("/dev/violet/gpu", 2) { Ok(fd) => fds.push(fd), Err(e) => { eprintln!("open {} refused {e}", fds.len()); break } }
    }
    let opened = fds.len();
    let at = p.w.app(game).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let mut hangs = 0;
    for fd in fds {
        if !p.ready_now() { break }
        let mut g = Player { app: game, fd, at, client: 0, target: 0 };
        p.put(g, at, &[SIDE, SIDE, 0, 0]);
        let r = p.ioctl(g, CREATE_TARGET, at);
        if r != 0 { eprintln!("create refused {r}"); continue }
        g.target = p.words(g, at + 12, 1)[0];
        p.put(g, at + 512, &[proto::PASS_MAGIC, 1, 0, 0, 0, 0, 0, 0]);
        p.put(g, at, &[g.target, 32, 0, 0, 0, 0, at + 512, 0]);
        hw(|h| h.trouble.hang = true);
        assert_ne!(p.ioctl(g, ioc(3, 0x86, 32), at), 0);
        hw(|h| h.trouble.hang = false);
        hangs += 1;
        p.w.app(game).close(fd);
        p.after(5 * MS);
    }
    let resets = p.s.borrow().gpu.resets;
    assert!(p.ready_now(), "opened {opened}: GPU off until a restart after {hangs} failures of one process, {resets} recoveries");
    assert!(hangs <= 2, "opened {opened}: {hangs} failures accepted from one process");
}
