//! Background lifecycle and the low-memory killer: what
//! targets/qemu/test_lifecycle.py checked with the Ticker, Jobs, Cache and
//! Pressure apps, against the shipped lifecycle.rs and procmgr.rs with the
//! fake clock and a 16 MiB page pool. No test here waits: 20 s pass in
//! microseconds.
use crate::open::front::Touched;
use crate::open::lifecycle::{Pressure, State, EXIT_CLOSED};
use crate::open::vma::Access::Write;
use crate::world::*;

const RW: u32 = 3;
const ANON: u32 = 0x22;
const PAGE: u32 = crate::kernel::sys::PAGE as u32;

fn phone() -> World {
    World::boot(Image::new().app("ticker", "").app("jobs", "").app("cache", "").app("pressure", ""))
}
/// The app maps `pages` pages and writes to each: resident memory.
fn allocate(w: &mut World, i: usize, pages: u32) -> Result<u32, Touched> {
    let base = w.app(i).mmap(0, pages * PAGE, RW, ANON, -1).expect("address space");
    for n in 0..pages {
        match w.app(i).touch(base + n * PAGE, Write) {
            Touched::Ok => {}
            other => return Err(other),
        }
    }
    Ok(base)
}

#[test]
fn an_app_left_behind_home_runs_through_its_grace_then_freezes() {
    let mut w = phone();
    let ticker = w.open_app("ticker");
    assert_eq!(w.state(ticker), State::Foreground);
    assert_eq!(w.app(ticker).sys("home"), "ok");
    // 5 s of grace, 10 s cached, then frozen: about 15 s (the QEMU test allowed 10 to 25).
    w.advance_secs(4);
    assert_eq!(w.state(ticker), State::Visible);
    w.advance_secs(2);
    assert_eq!(w.state(ticker), State::Cached, "still running: it ticks while cached");
    w.advance_secs(8);
    assert_eq!(w.state(ticker), State::Cached);
    w.advance_secs(2);
    assert_eq!(w.state(ticker), State::Frozen);
    assert_eq!(w.logged("lifecycle: froze ticker"), 1);
    w.advance_secs(60);
    assert_eq!(w.state(ticker), State::Frozen);
    assert_eq!(w.logged("lifecycle: froze ticker"), 1);
    // Opened again it runs at once.
    w.front(Some(ticker));
    assert_eq!(w.state(ticker), State::Foreground);
    // Home itself never freezes, however long it is behind.
    let home = w.rt.home.unwrap();
    w.advance_secs(120);
    assert_eq!(w.state(home), State::Visible);
}

/// The screen off: the app in front left the screen then (power.rs
/// `screen_off` stamps it), so it freezes like one behind Home, with its
/// other processes, and runs again the moment the screen is on. Before, it
/// ran all night with the screen off.
#[test]
fn the_app_in_front_freezes_while_the_screen_is_off() {
    use crate::open::trusted_ui;
    let mut w = World::boot(Image::new().app("ticker", "").app("jobs", "").app("music", "caps: audio-out\n"));
    let jobs = w.open_app("jobs");
    let child = w.fork(jobs);
    w.advance_secs(120);
    assert_eq!((w.state(jobs), w.state(child)), (State::Foreground, State::Visible), "the screen on: never");
    let off = |w: &mut World, i: usize| {
        trusted_ui::screen_off();
        w.rt.apps[i].as_mut().unwrap().used_ns = crate::kernel::clock::now_ns();
    };
    off(&mut w, jobs);
    w.advance_secs(4);
    assert_eq!((w.state(jobs), w.state(child)), (State::Visible, State::Visible), "its grace, to save state");
    w.advance_secs(8);
    assert_eq!(w.state(jobs), State::Cached);
    w.advance_secs(5);
    assert_eq!((w.state(jobs), w.state(child)), (State::Frozen, State::Frozen));
    w.advance_secs(3600);
    assert_eq!((w.state(jobs), w.state(child)), (State::Frozen, State::Frozen));
    assert_eq!(w.rt.foreground, Some(jobs), "still the app the screen comes back to");
    trusted_ui::screen_on();
    w.settle();
    assert_eq!(w.state(jobs), State::Foreground, "at once");
    w.advance_secs(1);
    assert_eq!(w.state(child), State::Visible);

    // Home in front, and an app with a reason to run (music playing), are not frozen by it.
    w.front(None);
    let home = w.rt.home.unwrap();
    off(&mut w, home);
    w.advance_secs(600);
    assert_eq!(w.state(home), State::Visible);
    trusted_ui::screen_on();
    let music = w.open_app("music");
    assert!(w.app(music).open("/dev/violet/audio", O_RDWR).is_ok());
    off(&mut w, music);
    w.advance_secs(600);
    assert_eq!(w.state(music), State::Visible, "it plays on with the screen off");
    trusted_ui::screen_on();
    w.settle();
    assert_eq!(w.state(music), State::Foreground);
}

/// With the screen off the loop looks after its timeouts on shared moments (waitset.rs `doze`):
/// never early, at most 20 ms late, and what is due close together on one pass.
#[test]
fn a_dozing_loop_rounds_deadlines_up_to_shared_moments() {
    use crate::open::waitset::doze;
    const MS: u64 = 1_000_000;
    for due in [1, 19 * MS, 20 * MS, 20 * MS + 1, 1_234_567_891] {
        assert!(doze(due) >= due && doze(due) - due < 20 * MS);
    }
    assert_eq!((doze(41 * MS), doze(59 * MS), doze(60 * MS)), (60 * MS, 60 * MS, 60 * MS));
    assert_eq!(doze(u64::MAX) / MS, u64::MAX / MS, "no deadline stays none");
}

#[test]
fn the_child_of_the_app_in_front_is_never_frozen() {
    let mut w = phone();
    let jobs = w.open_app("jobs");
    let child = w.fork(jobs);
    w.advance_secs(20);
    assert_ne!(w.state(child), State::Frozen, "the parent's waitpid would never end");
    assert_eq!(w.state(child), State::Visible);
    assert_eq!(w.logged("lifecycle: froze jobs"), 0);
    // Once its parent is behind Home, the child is cached and frozen with it.
    w.front(None);
    w.advance_secs(16);
    assert_eq!((w.state(jobs), w.state(child)), (State::Frozen, State::Frozen));
}

#[test]
fn an_app_with_a_reason_to_run_stays_visible() {
    // Audio open (lifecycle.rs `Facts::reason`): music keeps playing behind Home.
    let mut w = World::boot(Image::new().app("music", "caps: audio-out\n").app("ticker", ""));
    let music = w.open_app("music");
    assert!(w.app(music).open("/dev/violet/audio", O_RDWR).is_ok());
    let ticker = w.open_app("ticker");
    w.front(None);
    w.advance_secs(30);
    assert_eq!(w.state(music), State::Visible);
    assert_eq!(w.state(ticker), State::Frozen);
}

#[test]
fn closing_mic_drops_background_reason_while_agent_with_mic_stays_visible() {
    let mut w = World::boot(Image::new().app("recorder", "caps: mic\n"));
    let agent = w.open_app("agent");
    assert!(w.app(agent).open("/dev/violet/mic", O_RDONLY).is_ok());
    let rec = w.open_app("recorder");
    let fd = w.app(rec).open("/dev/violet/mic", O_RDONLY).expect("recorder opens mic");
    w.front(None);
    w.advance_secs(30);
    assert_eq!(w.state(agent), State::Visible);
    assert_eq!(w.state(rec), State::Visible, "active mic keeps app visible");
    // Closing the mic drops the reason so an idle app freezes normally.
    assert_eq!(w.app(rec).syscall(6, [fd as u32, 0, 0, 0, 0, 0]), 0);
    w.advance_secs(20);
    assert_eq!(w.state(rec), State::Frozen, "closing mic allows normal freeze");
    assert_eq!(w.state(agent), State::Visible);
}

#[test]
fn low_memory_closes_the_frozen_app_not_the_one_in_front_or_home() {
    let mut w = phone();
    let home = w.rt.home.unwrap();
    // Cache holds memory and freezes behind Home.
    let cache = w.open_app("cache");
    allocate(&mut w, cache, 96).expect("cache resident");
    w.front(None);
    w.advance_secs(16);
    assert_eq!(w.state(cache), State::Frozen);
    let ticker = w.open_app("ticker");
    w.front(None);
    // Pressure, in front, allocates past the free pool.
    let pressure = w.open_app("pressure");
    let free = w.rt.pool.available() as u32;
    let mark = w.mark();
    allocate(&mut w, pressure, free + 40).expect("the foreground allocation survives");
    let log = w.since(mark);
    let (low, closed) = (log.find("lifecycle: app memory low").expect("background apps are told"), log.find("closed cache in the background").expect("cache is closed"));
    assert!(low < closed, "told before anything is closed:\n{log}");
    assert!(log.contains(&format!("cache (pid {}) exited with status {EXIT_CLOSED}", 101)), "{log}");
    assert!(!w.running(cache));
    assert!(w.running(pressure) && w.running(home), "Home and the app in front survive");
    assert!(!log.contains("home (pid") && !log.contains("pressure (pid"));
    // The apps behind were asked to free memory; the app in front was not.
    assert_eq!(w.rt.apps[ticker].as_ref().unwrap().low_memory, 1);
    assert_eq!(w.rt.apps[home].as_ref().unwrap().low_memory, 1);
    assert_eq!(w.rt.apps[pressure].as_ref().unwrap().low_memory, 0);
    assert_ne!(w.rt.life.pressure, Pressure::Normal);
    assert_eq!(w.rt.life.total_closed, 1);
    // Pressure ends; Cache opens again from scratch.
    assert_eq!(w.app(pressure).syscall(248, [0; 6]), 0);
    w.front(None);
    w.advance_secs(2);
    assert_eq!(w.rt.life.pressure, Pressure::Normal);
    let again = w.open_app("cache");
    assert_ne!(w.app(again).pid(), 101, "a new process");
    assert!(allocate(&mut w, again, 96).is_ok(), "cache resident again");
}

#[test]
fn an_app_behind_that_runs_out_of_memory_is_closed_itself() {
    // lifecycle.rs `fault_victim`: an app that is not in front may close
    // only frozen and cached apps; with none, it gets no page.
    let mut w = phone();
    let hog = w.open_app("pressure");
    let front = w.open_app("ticker");
    let free = w.rt.pool.available() as u32;
    assert_eq!(allocate(&mut w, hog, free + 8), Err(Touched::Ended(EXIT_CLOSED)));
    assert!(!w.running(hog) && w.running(front) && w.running(w.rt.home.unwrap()));
    assert_eq!(w.logged("closed pressure in the background"), 1);
}

#[test]
fn a_closed_apps_memory_and_sockets_come_back() {
    let mut w = World::boot(Image::new().app("cache", "caps: net\n"));
    let before = w.rt.pool.available();
    let cache = w.open_app("cache");
    allocate(&mut w, cache, 64).unwrap();
    let pid = w.app(cache).pid();
    for _ in 0..3 {
        w.app(cache).socket(2, 1).unwrap();
    }
    assert_eq!(w.rt.slots.held(pid), 3);
    assert!(w.rt.pool.available() < before - 64);
    w.rt.close_for_memory(cache);
    assert_eq!(w.rt.pool.available(), before, "every page is back in the pool");
    assert_eq!(w.rt.slots.held(pid), 0);
}

#[test]
fn memory_report_names_owning_app_and_restricts_non_system_callers() {
    let mut w = World::boot(Image::new().app("settings", "caps: system\n").app("cache", ""));
    // A multi-process bundle (like Ladybird) whose helper binary has a distinct
    // program name keeps the owning app name on every process entry.
    w.install_bundle(
        "ladybird",
        "",
        "Ladybird",
        &[("Ladybird", program("ladybird-main")), ("WebContent", program("ladybird-web"))],
    );
    let browser = w.open_app("ladybird");
    let web = w.start("/apps/ladybird/WebContent", Some(browser)).expect("helper starts");
    let cache = w.open_app("cache");
    allocate(&mut w, cache, 32).expect("cache resident");
    w.rt.close_for_memory(cache);

    let settings = w.open_app("settings");
    let full = w.app(settings).sys("memory");
    assert!(full.contains("free=") && full.contains("apps_pool="), "{full}");
    assert!(full.split_whitespace().any(|t| t.starts_with("ladybird=") && t.ends_with(",ladybird)")), "main browser entry with owner: {full}");
    assert!(full.split_whitespace().any(|t| t.starts_with("WebContent=") && t.ends_with(",ladybird)")), "helper keeps owning app: {full}");
    assert!(full.split_whitespace().any(|t| t.starts_with("settings=") && t.ends_with(",fg,settings)")), "foreground settings entry: {full}");
    assert!(full.contains("pressure=") && full.contains("closed=1") && full.contains("last=cache:low_memory:"), "system caller sees closings: {full}");

    // A non-system app sees only its own entry (with its owner) and pressure,
    // never other running apps or closing history.
    let own = w.app(web).sys("memory");
    assert!(own.split_whitespace().any(|t| t.starts_with("WebContent=") && t.ends_with(",ladybird)")), "{own}");
    assert!(!own.contains("settings=") && !own.contains("ladybird=") && !own.contains("home="), "other apps hidden: {own}");
    assert!(own.contains("pressure=") && !own.contains("closed=") && !own.contains("last="), "closings hidden: {own}");
}

#[test]
fn replacing_a_frozen_bundle_starts_new_code_and_keeps_neighbor_apps() {
    let mut w = phone();
    w.install_bundle("refresh", "", "main", &[("main", program("old"))]);
    w.install_bundle("refresh2", "", "main", &[("main", program("neighbor"))]);
    let neighbor = w.open_app("refresh2");
    let old = w.open_app("refresh");
    let old_pid = w.rt.apps[old].as_ref().unwrap().pid;
    let home = w.rt.home.unwrap();
    let home_pid = w.rt.apps[home].as_ref().unwrap().pid;
    w.front(Some(home));
    w.advance_secs(20);
    assert_eq!(w.state(old), State::Frozen);
    let neighbor_pid = w.rt.apps[neighbor].as_ref().unwrap().pid;
    w.install_bundle("refresh", "", "main", &[("main", program("new"))]);
    assert!(w.rt.apps[old].is_none(), "the cached process must not be resumed by Home");
    assert_eq!(w.rt.apps[neighbor].as_ref().unwrap().pid, neighbor_pid);
    assert_eq!(w.rt.apps[home].as_ref().unwrap().pid, home_pid);
    let new = w.open_app("refresh");
    assert_ne!(w.rt.apps[new].as_ref().unwrap().pid, old_pid);
    assert_eq!(w.rt.apps[new].as_ref().unwrap().digest, crate::open::sha256(&program("new")));
}

#[test]
fn replacing_a_bundle_with_a_new_entrypoint_closes_all_old_processes() {
    let mut w = phone();
    w.install_bundle("refresh", "", "old/main", &[("old/main", program("old"))]);
    let old = w.open_app("refresh");
    let child = w.fork(old);
    w.front(w.rt.home);
    w.advance_secs(20);
    w.install_bundle("refresh", "", "new/main", &[("new/main", program("new"))]);
    assert!(w.rt.apps[old].is_none());
    assert!(w.rt.apps[child].is_none());
    let new = w.open_app("refresh");
    assert_eq!(w.rt.apps[new].as_ref().unwrap().path, "/apps/refresh/new/main");
}

#[test]
fn an_uncommitted_or_failed_replacement_keeps_the_frozen_process() {
    let mut w = phone();
    w.install_bundle("refresh", "", "main", &[("main", program("old"))]);
    let old = w.open_app("refresh");
    let pid = w.rt.apps[old].as_ref().unwrap().pid;
    w.front(w.rt.home);
    w.advance_secs(20);
    w.committed_replacement("refresh", false);
    assert_eq!(w.rt.apps[old].as_ref().unwrap().pid, pid);
    assert_eq!(w.state(old), State::Frozen);
    w.front(Some(old));
    assert_eq!(w.state(old), State::Foreground);
}

#[test]
fn committed_replacement_matches_only_exact_app_roots() {
    let paths = [(0, "/apps/game"), (1, "/apps/game/main"), (2, "/apps/game/lib/worker"),
        (3, "/apps/game2/main"), (4, "/apps/home"), (5, "/bin/game"), (6, "/apps/gam")];
    assert_eq!(crate::open::lifecycle::replaced_processes(true, "game", paths.into_iter()), [0,1,2]);
    assert!(crate::open::lifecycle::replaced_processes(false, "game", paths.into_iter()).is_empty());
}

#[test]
fn configured_standalone_and_paired_agent_start_once_without_inspecting_auth() {
    use crate::open::lifecycle::start_agent;
    assert!(start_agent(true, false, true, false), "unpaired standalone trial starts behind Home");
    assert!(start_agent(true, true, false, false), "existing paired startup remains");
    assert!(start_agent(true, true, true, false), "combined configuration still needs one Agent");
    assert!(!start_agent(false, false, true, false), "explicit startup suppression wins");
    assert!(!start_agent(false, true, false, false), "paired recovery/resume also stays suppressed");
    assert!(!start_agent(true, false, false, false), "no backend configuration does not start Agent");
    assert!(!start_agent(true, false, true, true), "standalone restart does not create a duplicate");
    assert!(!start_agent(true, true, false, true), "paired restart does not create a duplicate");
}
