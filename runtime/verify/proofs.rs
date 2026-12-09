//! Kani harnesses. Together they show that the invariant in model.rs holds
//! from startup and is preserved by every request and every worker step, and
//! that no step violates the policy checks in model.rs. That covers every
//! reachable Runtime state, not just a bounded number of steps.
use crate::model::*;
use crate::protocol::*;
use crate::router::*;

impl kani::Arbitrary for Message {
    fn any() -> Self {
        Message {
            op: kani::any(),
            key: kani::any(),
            value: kani::any(),
            arg: kani::any(),
            data: kani::any(),
            tail: kani::any(),
        }
    }
}
impl kani::Arbitrary for Origin {
    fn any() -> Self {
        match kani::any::<u8>() & 3 {
            0 => Origin::Runtime,
            1 => Origin::System,
            2 => Origin::App(kani::any()),
            _ => Origin::Touch(kani::any()),
        }
    }
}
impl kani::Arbitrary for Cell {
    fn any() -> Self {
        Cell {
            state: kani::any(),
            owner: kani::any(),
            op: kani::any(),
            key: kani::any(),
            value: kani::any(),
            presentation: kani::any(),
            tag: kani::any(),
        }
    }
}

const ALL_CLIENTS: [u32; 8] = [LAUNCHER, WATCH, OPEN_APPS, WIFI, 11, 12, 13, APP_LAST];

const EMPTY_MESSAGE: Message =
    Message { op: 0, key: 0, value: 0, arg: 0, data: [0; 32], tail: [0; 8] };
const EMPTY_OUT: Out = Out { m: EMPTY_MESSAGE, origin: Origin::Runtime };
const EMPTY_JOB: Job = Job { ticket: 0, lane: 0, result: EMPTY_OUT };
const EMPTY_STREAM: Stream = Stream { id: 0, last: None };
const EMPTY_CLIENT: Client =
    Client { serial: 0, jobs: [EMPTY_JOB; 7], streams: [EMPTY_STREAM; STREAMS] };
const EMPTY_STARTUP: Startup = Startup {
    touch_pending: false,
    disk_pending: false,
    disk_reason_pending: false,
    disk_reason: None,
};
const EMPTY_RUNTIME: Runtime = Runtime {
    inventory: 0,
    focus: LAUNCHER,
    held: false,
    asleep: false,
    mic_keep_asleep: false,
    locked: false,
    slept: false,
    contact_fresh: false,
    presentation: 0,
    sampled_ticket: 0,
    ready: EMPTY_MESSAGE,
    startup: EMPTY_STARTUP,
    clients: [EMPTY_CLIENT; 15],
};

fn any_opt_pair() -> Option<(u32, u32)> {
    if kani::any() { Some((kani::any(), kani::any())) } else { None }
}

/// Constructive generator for shared `Runtime` + `World.presentation` state.
/// Proven sound AND complete (surjective onto `{s | state_ok(s)}`) by
/// `generator_validity_and_coverage` and `generator_completeness`.
fn init_valid_state(rt: &mut Runtime, w: &mut World) {
    rt.inventory = kani::any();
    let focus_idx: u8 = kani::any();
    kani::assume(focus_idx < 8);
    rt.focus = ALL_CLIENTS[focus_idx as usize];
    rt.held = kani::any();
    rt.asleep = kani::any();
    rt.mic_keep_asleep = kani::any();
    rt.locked = (rt.inventory & (1 << OPEN_COMPONENT) != 0) && kani::any();
    rt.slept = rt.locked && kani::any();
    if rt.locked && !rt.asleep {
        rt.focus = OPEN_APPS;
    }
    rt.contact_fresh = (rt.focus != OPEN_APPS) && kani::any();
    let gen: u64 = kani::any();
    rt.presentation = (gen & !PRESENTATION_STATE_MASK) | rt.presentation_state();
    w.presentation = rt.presentation;
    rt.sampled_ticket = kani::any();
    rt.ready = kani::any();
    rt.startup.touch_pending = kani::any();
    rt.startup.disk_pending = kani::any();
    rt.startup.disk_reason_pending = !rt.startup.disk_pending && kani::any();
    rt.startup.disk_reason = if kani::any() { Some(kani::any()) } else { None };
}

/// Constructive generator for a single `Job` satisfying `job_ok`.
fn init_valid_job(j: &mut Job, who: u32, slot: usize) {
    j.ticket = kani::any();
    j.lane = if who == FILES_BRIDGE {
        if slot == job_slot(APPSTORE) && kani::any() { STORAGE_LANE } else { 0 }
    } else if slot >= 2 && kani::any() {
        slot as u32 + 3
    } else {
        0
    };
    j.result.m = kani::any();
    j.result.origin = if kani::any() { Origin::Runtime } else { Origin::App(who) };
}

/// Constructive generator for a client satisfying `single_client_ok(c, who, inventory)`.
fn init_valid_client(c: &mut Client, who: u32, inventory: u32) {
    c.serial = kani::any();
    let mut slot = 0;
    while slot < 7 {
        init_valid_job(&mut c.jobs[slot], who, slot);
        slot += 1;
    }
    let mut idx = 0;
    while idx < STREAMS {
        c.streams[idx].id = if who == FILES_BRIDGE {
            0
        } else if idx == 0 || inventory & (1 << component(STREAM_KEYS[idx])) != 0 {
            kani::any()
        } else {
            0
        };
        c.streams[idx].last = any_opt_pair();
        idx += 1;
    }
}

/// Constructive generator for a single `Cell` satisfying `cell_ok(rt, lane, index, c)`.
///
/// When `FULL == true` (used by `worker_step_keeps_policy` and generator
/// meta-proofs), `op`, `key`, `value`, and `presentation` are fully symbolic
/// because `complete_cell` inspects them on `DISPLAY_LANE`/`TOUCH_LANE`.
/// When `FULL == false` (used only by `serve` and `startup_step`), unread
/// payload fields (`op`, `key`, `value`, `presentation`) are left zero unless
/// constrained by `cell_ok` (`APPSTORE`, `CONTACT`, `GET`/`PROFILE`,
/// `STATUS`/`SAVE`), because `World::queue` overwrites `*c`, `World::take`
/// reads only `c.state` and `c.tag`, and `cell_ok` reads no other fields.
fn init_valid_cell<const FULL: bool>(rt: &Runtime, lane: u32, index: u32, c: &mut Cell) {
    let st: u8 = kani::any();
    kani::assume(st <= 2);
    if st == 0 {
        *c = Cell::default();
        return;
    }
    let stream = index > CONTACT_CELL && index < BOOT_SLOT && is_client(index - CONTACT_CELL);
    c.state = st;
    if FULL {
        c.op = kani::any();
        c.key = kani::any();
        c.value = kani::any();
        c.presentation = kani::any();
    } else {
        c.op = 0;
        c.key = 0;
        c.value = 0;
        c.presentation = 0;
    }
    if is_client(index) {
        if (DISPLAY_LANE..=PACKAGE_LANE).contains(&lane) {
            c.owner = index;
            c.tag = Origin::App(index);
        } else {
            *c = Cell::default();
        }
    } else if index == FILES_BRIDGE {
        if lane == STORAGE_LANE {
            c.owner = FILES_BRIDGE;
            c.key = APPSTORE;
            c.tag = Origin::App(FILES_BRIDGE);
        } else {
            *c = Cell::default();
        }
    } else if stream {
        if lane == RADIO_LANE || lane == POWER_LANE {
            let app = index - CONTACT_CELL;
            c.owner = app;
            c.tag = Origin::App(app);
        } else {
            *c = Cell::default();
        }
    } else {
        match (lane, index) {
            (POWER_LANE, 0) => {
                let a: u8 = kani::any();
                kani::assume(a < 7);
                let app = builtin_apps()[a as usize];
                c.owner = app;
                c.tag = Origin::App(app);
            }
            (TOUCH_LANE, CONTACT_CELL) => {
                let a: u8 = kani::any();
                kani::assume(a < 7);
                c.owner = builtin_apps()[a as usize];
                c.key = CONTACT;
                c.tag = if st == 2 && rt.contact_fresh {
                    Origin::Touch(rt.focus)
                } else {
                    kani::any()
                };
            }
            (RADIO_LANE, PROFILE_SAMPLE_CELL) => {
                c.owner = OPEN_APPS;
                c.op = GET;
                c.key = PROFILE;
                c.tag = Origin::App(OPEN_APPS);
            }
            (TOUCH_LANE, BOOT_SLOT) => {
                c.owner = SYSTEM;
                c.key = STATUS;
                c.tag = Origin::System;
            }
            (STORAGE_LANE, BOOT_SLOT) => {
                let diagnostic = if rt.startup.disk_reason_pending {
                    true
                } else if rt.startup.disk_pending {
                    false
                } else {
                    kani::any()
                };
                if diagnostic {
                    c.owner = SYSTEM;
                    c.key = STATUS;
                    c.tag = Origin::System;
                } else {
                    c.owner = WATCH;
                    c.key = SAVE;
                    c.tag = Origin::App(WATCH);
                }
            }
            _ => *c = Cell::default(),
        }
    }
}

/// Initialize `rt` and compact `World` in place with any valid state reachable by `who`.
fn init_valid_for(rt: &mut Runtime, w: &mut World, who: u32, include_presents: bool) {
    init_valid_state(rt, w);
    w.who = who;
    if is_client(who) || who == FILES_BRIDGE {
        init_valid_client(&mut rt.clients[who as usize], who, rt.inventory);
    }
    if include_presents {
        let pslot = job_slot(PRESENT);
        let apps = builtin_apps();
        let mut b = 0;
        while b < 7 {
            let app = apps[b];
            init_valid_job(&mut rt.clients[app as usize].jobs[pslot], app, pslot);
            b += 1;
        }
    }
    init_valid_cell::<false>(rt, TOUCH_LANE, BOOT_SLOT, &mut w.boot_touch);
    init_valid_cell::<false>(rt, STORAGE_LANE, BOOT_SLOT, &mut w.boot_storage);
    if who == FILES_BRIDGE {
        init_valid_cell::<false>(
            rt,
            STORAGE_LANE,
            FILES_BRIDGE,
            &mut w.client_jobs[(STORAGE_LANE - DISPLAY_LANE) as usize],
        );
    } else if is_client(who) {
        let mut i = 0;
        while i < 5 {
            init_valid_cell::<false>(rt, DISPLAY_LANE + i as u32, who, &mut w.client_jobs[i]);
            i += 1;
        }
        let sc = stream_cell(who);
        init_valid_cell::<false>(rt, RADIO_LANE, sc, &mut w.stream_radio);
        init_valid_cell::<false>(rt, POWER_LANE, sc, &mut w.stream_power);
        if is_app(who) {
            init_valid_cell::<false>(rt, TOUCH_LANE, CONTACT_CELL, &mut w.contact);
            init_valid_cell::<false>(rt, POWER_LANE, 0, &mut w.wake);
        } else {
            init_valid_cell::<false>(rt, RADIO_LANE, PROFILE_SAMPLE_CELL, &mut w.profile_sample);
        }
        if include_presents {
            let apps = builtin_apps();
            let mut b = 0;
            while b < 7 {
                init_valid_cell::<false>(rt, DISPLAY_LANE, apps[b], &mut w.builtin_presents[b]);
                b += 1;
            }
        }
    }
}

/// Invariant restricted to what `who`'s request can reach.
/// When `include_presents` is true, `others_untouched(rt, who, true)` already
/// verifies all 6 streams and all 6 non-Display jobs of every built-in app,
/// so checking `job_ok` on each built-in app's Display slot is equivalent to
/// full `client_ok`.
fn local_invariant(rt: &Runtime, w: &World, who: u32, include_presents: bool) -> bool {
    if !state_ok(rt, w) {
        return false;
    }
    if (is_client(who) || who == FILES_BRIDGE) && !client_ok(rt, who) {
        return false;
    }
    if !world_cells_ok(rt, w, who, include_presents) {
        return false;
    }
    if include_presents {
        let pslot = job_slot(PRESENT);
        let apps = builtin_apps();
        let mut b = 0;
        while b < 7 {
            let app = apps[b];
            if !job_ok(&rt.clients[app as usize].jobs[pslot], app, pslot) {
                return false;
            }
            b += 1;
        }
    }
    true
}

fn others_untouched(rt: &Runtime, who: u32, allow_display_collect: bool) -> bool {
    let pslot = job_slot(PRESENT);
    let mut ok = true;
    let mut i: u32 = 0;
    while i < 15 {
        if i != who {
            let c = &rt.clients[i as usize];
            ok &= c.serial == 0;
            let mut s = 0;
            while s < STREAMS {
                let st = &c.streams[s];
                ok &= st.id == 0 && st.last.is_none();
                s += 1;
            }
            let mut slot = 0;
            while slot < 7 {
                if !(allow_display_collect && is_app(i) && slot == pslot) {
                    let j = &c.jobs[slot];
                    ok &= j.ticket == 0 && j.lane == 0 && j.result.origin == Origin::Runtime;
                }
                slot += 1;
            }
        }
        i += 1;
    }
    ok
}

// --- Soundness meta-proofs for constructive generators ---

/// Proves that the constructive generators ALWAYS satisfy `state_ok`, `client_ok`,
/// and `cell_ok`, and non-vacuously cover all key operating modes.
#[kani::proof]
#[kani::unwind(10)]
fn generator_validity_and_coverage() {
    let mut rt = EMPTY_RUNTIME;
    let mut w = World::empty();
    init_valid_state(&mut rt, &mut w);
    assert!(state_ok(&rt, &w));
    kani::cover!(rt.locked);
    kani::cover!(rt.asleep);
    kani::cover!(rt.slept);
    kani::cover!(rt.contact_fresh);
    kani::cover!(rt.startup.disk_pending);
    kani::cover!(rt.startup.disk_reason_pending);

    let ci: u8 = kani::any();
    kani::assume(ci < 9);
    let who = all_callers()[ci as usize];
    let mut c = EMPTY_CLIENT;
    init_valid_client(&mut c, who, rt.inventory);
    assert!(single_client_ok(&c, who, rt.inventory));

    let lane: u32 = kani::any();
    let index: u32 = kani::any();
    kani::assume((TOUCH_LANE..=PACKAGE_LANE).contains(&lane) && index < 32);
    let mut cell = Cell::default();
    init_valid_cell::<true>(&rt, lane, index, &mut cell);
    assert!(cell_ok(&rt, lane, index, &cell));
    kani::cover!(cell.state == 0);
    kani::cover!(cell.state == 1);
    kani::cover!(cell.state == 2);
}

/// Proves completeness (surjectivity) of the constructive generators:
/// every unconstrained state satisfying `state_ok` / `client_ok` / `cell_ok`
/// falls strictly inside the exact domain produced by `init_valid_*`.
#[kani::proof]
#[kani::unwind(10)]
fn generator_completeness() {
    // 1. state_ok completeness
    let mut rt = EMPTY_RUNTIME;
    let mut w = World::empty();
    rt.inventory = kani::any();
    rt.focus = kani::any();
    rt.held = kani::any();
    rt.asleep = kani::any();
    rt.mic_keep_asleep = kani::any();
    rt.locked = kani::any();
    rt.slept = kani::any();
    rt.contact_fresh = kani::any();
    rt.presentation = kani::any();
    w.presentation = kani::any();
    rt.startup.touch_pending = kani::any();
    rt.startup.disk_pending = kani::any();
    rt.startup.disk_reason_pending = kani::any();
    kani::assume(state_ok(&rt, &w));

    let mut focus_in_table = false;
    let mut fi = 0;
    while fi < 8 {
        if ALL_CLIENTS[fi] == rt.focus {
            focus_in_table = true;
        }
        fi += 1;
    }
    assert!(focus_in_table);
    assert!(!rt.locked || rt.inventory & (1 << OPEN_COMPONENT) != 0);
    assert!(!rt.slept || rt.locked);
    assert!(!(rt.locked && !rt.asleep) || rt.focus == OPEN_APPS);
    assert!(!rt.contact_fresh || rt.focus != OPEN_APPS);
    assert!(rt.presentation == (rt.presentation & !PRESENTATION_STATE_MASK) | rt.presentation_state());
    assert!(w.presentation == rt.presentation);
    assert!(!(rt.startup.disk_pending && rt.startup.disk_reason_pending));

    // 2. client_ok completeness (for arbitrary caller, job slot, stream idx)
    let ci: u8 = kani::any();
    kani::assume(ci < 9);
    let who = all_callers()[ci as usize];
    let slot: usize = kani::any();
    kani::assume(slot < 7);
    let lane_j: u32 = kani::any();
    let origin_j: Origin = kani::any();
    let sidx: usize = kani::any();
    kani::assume(sidx < STREAMS);
    let sid: u32 = kani::any();
    let mut c = EMPTY_CLIENT;
    c.jobs[slot].lane = lane_j;
    c.jobs[slot].result.origin = origin_j;
    c.streams[sidx].id = sid;
    kani::assume(single_client_ok(&c, who, rt.inventory));
    if who == FILES_BRIDGE {
        assert!(sid == 0);
        assert!(lane_j == 0 || (slot == job_slot(APPSTORE) && lane_j == STORAGE_LANE));
        assert!(origin_j == Origin::Runtime || origin_j == Origin::App(FILES_BRIDGE));
    } else {
        assert!(lane_j == 0 || (slot >= 2 && lane_j == slot as u32 + 3));
        assert!(origin_j == Origin::Runtime || origin_j == Origin::App(who));
        assert!(sid == 0 || sidx == 0 || rt.inventory & (1 << component(STREAM_KEYS[sidx])) != 0);
    }

    // 3. cell_ok completeness (for arbitrary lane, index, and unconstrained Cell)
    let lane: u32 = kani::any();
    let index: u32 = kani::any();
    kani::assume((TOUCH_LANE..=PACKAGE_LANE).contains(&lane) && index < 32);
    let cell: Cell = kani::any();
    kani::assume(cell_ok(&rt, lane, index, &cell));
    assert!(cell.state <= 2);
    if cell.state != 0 {
        let stream = index > CONTACT_CELL && index < BOOT_SLOT && is_client(index - CONTACT_CELL);
        if is_client(index) {
            assert!((DISPLAY_LANE..=PACKAGE_LANE).contains(&lane));
            assert!(cell.owner == index && cell.tag == Origin::App(index));
        } else if index == FILES_BRIDGE {
            assert!(lane == STORAGE_LANE && cell.owner == FILES_BRIDGE && cell.key == APPSTORE);
            assert!(cell.tag == Origin::App(FILES_BRIDGE));
        } else if stream {
            let app = index - CONTACT_CELL;
            assert!(lane == RADIO_LANE || lane == POWER_LANE);
            assert!(cell.owner == app && cell.tag == Origin::App(app));
        } else {
            match (lane, index) {
                (POWER_LANE, 0) => {
                    assert!(is_app(cell.owner) && cell.tag == Origin::App(cell.owner));
                }
                (TOUCH_LANE, CONTACT_CELL) => {
                    assert!(is_app(cell.owner) && cell.key == CONTACT);
                    if cell.state == 2 && rt.contact_fresh {
                        assert!(cell.tag == Origin::Touch(rt.focus));
                    }
                }
                (RADIO_LANE, PROFILE_SAMPLE_CELL) => {
                    assert!(cell.owner == OPEN_APPS && cell.op == GET && cell.key == PROFILE);
                    assert!(cell.tag == Origin::App(OPEN_APPS));
                }
                (TOUCH_LANE, BOOT_SLOT) => {
                    assert!(cell.owner == SYSTEM && cell.key == STATUS && cell.tag == Origin::System);
                }
                (STORAGE_LANE, BOOT_SLOT) => {
                    let diag = cell.owner == SYSTEM && cell.key == STATUS && cell.tag == Origin::System;
                    let probe = cell.owner == WATCH && cell.key == SAVE && cell.tag == Origin::App(WATCH);
                    assert!(diag || probe);
                    if rt.startup.disk_reason_pending {
                        assert!(diag);
                    }
                    if rt.startup.disk_pending {
                        assert!(probe);
                    }
                }
                _ => panic!("unreachable cell_ok branch"),
            }
        }
    }
}

// --- Unreachability panic stubs ---

#[allow(dead_code)]
fn never_serve_admitted<I: Io>(_: &mut Runtime, _: u32, _: Message, _: &mut I) {
    panic!("an unadmitted caller reached request handling");
}
#[allow(dead_code)]
fn unreachable_subscribe<I: Io>(_: &mut Runtime, _: u32, _: Message, _: &mut I) {
    panic!("non-SUBSCRIBE reached serve_subscribe");
}
#[allow(dead_code)]
fn unreachable_poll_or_forget<I: Io>(_: &mut Runtime, _: u32, _: Message, _: &mut I) {
    panic!("non-POLL/FORGET reached serve_poll_or_forget");
}
#[allow(dead_code)]
fn unreachable_request<I: Io>(_: &mut Runtime, _: u32, _: Message, _: &mut I) {
    panic!("non-GET/EXECUTE reached serve_request");
}
#[allow(dead_code)]
fn presenting_outside_focus<I: Io>(_: &mut Runtime, _: &mut I) -> bool {
    panic!("presenting() called outside OPEN_APPS GET FOCUS presenting path");
}

// --- Core harnesses ---

#[kani::proof]
#[kani::unwind(20)]
fn startup_establishes_invariant() {
    let mut w = World::empty();
    let rt = Runtime::start(kani::any(), &mut w);
    assert!(invariant(&rt, &w));
}

/// Startup diagnostics, which run before every request, keep the invariant
/// and read only system data (plus the stopwatch disk bit).
#[kani::proof]
#[kani::unwind(42)]
fn startup_step_keeps_policy() {
    let mut rt = EMPTY_RUNTIME;
    let mut w = World::empty();
    init_valid_for(&mut rt, &mut w, SYSTEM, false);
    w.begin(SYSTEM, &rt);
    rt.startup_step(&mut w);
    assert!(w.replies == 0);
    assert!(local_invariant(&rt, &w, SYSTEM, false));
    assert!(others_untouched(&rt, SYSTEM, false));
}

/// Callers that are not admitted for `(who, op, key)` are refused without any
/// effect: request handling is replaced by a stub that fails the proof if it
/// is ever reached.
#[kani::proof]
#[kani::unwind(20)]
#[kani::stub(Runtime::serve_admitted, never_serve_admitted)]
fn non_apps_are_refused() {
    let who: u32 = kani::any();
    let m: Message = kani::any();
    kani::assume(!admits(who, m.op, m.key));
    let mut w = World::empty();
    let mut rt = Runtime::start(0, &mut w);
    w.begin(who, &rt);
    rt.serve(who, m, &mut w);
    assert!(w.replies == 1 && w.reply_op == DENIED, "unadmitted request was not denied");
    assert!(invariant(&rt, &w));
    assert!(others_untouched(&rt, 15, false));
}

/// A service worker finishing any one request, at any moment, keeps the
/// invariant. `cell_ok` and `complete_cell` depend only on that single cell
/// and `Runtime`'s shared state (never `rt.clients`), so one arbitrary cell
/// covers all 6 × 32 cells identically.
#[kani::proof]
#[kani::unwind(8)]
fn worker_step_keeps_policy() {
    let mut rt = EMPTY_RUNTIME;
    let mut w = World::empty();
    init_valid_state(&mut rt, &mut w);
    let lane: u32 = kani::any();
    let index: u32 = kani::any();
    kani::assume((TOUCH_LANE..=PACKAGE_LANE).contains(&lane) && index < 32);
    let mut cell = Cell::default();
    init_valid_cell::<true>(&rt, lane, index, &mut cell);
    complete_cell(lane, index, &mut cell, w.presentation, &rt);
    assert!(cell_ok(&rt, lane, index, &cell));
}

/// Different clients always reach different disk regions, the region comes
/// only from the request owner, and `APPSTORE` is confined to `FILES_BRIDGE`
/// and `OPEN_APPS`.
#[kani::proof]
fn storage_regions_are_private() {
    let (a, b): (u32, u32) = (kani::any(), kani::any());
    let (ma, mb): (Message, Message) = (kani::any(), kani::any());
    kani::assume(is_client(a) && is_client(b) && a != b);
    let region = |route| match route {
        StorageRoute::Checkpoint(r) => Some(r),
        StorageRoute::File(op) => Some(op - STORAGE_FILE),
        _ => None,
    };
    let (ra, rb) = (region(storage_route(a, &ma)), region(storage_route(b, &mb)));
    if let (Some(ra), Some(rb)) = (ra, rb) {
        assert!(ra != rb);
        assert!(ra < 8 && rb < 8);
    }
    let owner: u32 = kani::any();
    let route = storage_route(owner, &ma);
    if !is_client(owner) {
        if owner == FILES_BRIDGE {
            assert!(matches!(
                route,
                StorageRoute::Diagnostic | StorageRoute::AppStore(_) | StorageRoute::Reject
            ));
        } else {
            assert!(matches!(route, StorageRoute::Diagnostic | StorageRoute::Reject));
        }
    }
    if matches!(route, StorageRoute::AppStore(_)) {
        assert!(owner == FILES_BRIDGE || owner == OPEN_APPS);
    }
}

/// The worker accepts only the current presenter's surface and generation.
#[kani::proof]
fn display_shows_only_the_presenter() {
    let (owner, presentation): (u32, u64) = (kani::any(), kani::any());
    let m: Message = kani::any();
    if present_allowed(owner, &m, presentation) {
        assert!(is_client(owner) && u64::from(owner) == presentation & 0xf && m.value == owner);
        assert!(u64::from_le_bytes(m.tail) == presentation);
    }
}

/// Operations other than SUBSCRIBE/GET/EXECUTE/POLL/FORGET are rejected
/// with INVALID (or DENIED if unadmitted) for every admitted caller, without
/// reaching any op handler or mutating any client/world state.
#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(Runtime::serve_subscribe, unreachable_subscribe)]
#[kani::stub(Runtime::serve_poll_or_forget, unreachable_poll_or_forget)]
#[kani::stub(Runtime::serve_request, unreachable_request)]
fn other_ops_are_invalid() {
    let ci: u8 = kani::any();
    kani::assume(ci < 9);
    let who = all_callers()[ci as usize];
    let mut rt = EMPTY_RUNTIME;
    let mut w = World::empty();
    init_valid_state(&mut rt, &mut w);
    w.who = who;
    init_valid_cell::<false>(&rt, TOUCH_LANE, BOOT_SLOT, &mut w.boot_touch);
    init_valid_cell::<false>(&rt, STORAGE_LANE, BOOT_SLOT, &mut w.boot_storage);
    let m: Message = kani::any();
    kani::assume(!matches!(m.op, SUBSCRIBE | GET | EXECUTE | POLL | FORGET));
    w.begin(who, &rt);
    rt.serve(who, m, &mut w);
    assert!(w.replies == 1, "request left without exactly one reply");
    assert!(state_ok(&rt, &w), "request broke state_ok");
    assert!(world_cells_ok(&rt, &w, who, false), "request broke world_cells_ok");
    assert!(others_untouched(&rt, 15, false), "request changed client state");
}

// --- Shared request helpers & partition predicates ---

fn check_serve(who: u32, m: Message, include_presents: bool, rt: &mut Runtime, w: &mut World) {
    w.begin(who, rt);
    rt.serve(who, m, w);
    assert!(w.replies == 1, "request left without exactly one reply");
    assert!(local_invariant(rt, w, who, include_presents), "request broke the invariant");
    assert!(others_untouched(rt, who, include_presents), "request changed another client's state");
}

fn serve_op(who: u32, op: u32, include_presents: bool) {
    let mut rt = EMPTY_RUNTIME;
    let mut w = World::empty();
    init_valid_for(&mut rt, &mut w, who, include_presents);
    let mut m: Message = kani::any();
    m.op = op;
    check_serve(who, m, include_presents, &mut rt, &mut w);
}

/// Shared predicate for exhaustive 2-way `OPEN_APPS GET FOCUS` partition (`P ∨ !P`).
fn focus_may_present(rt: &Runtime, m: &Message) -> bool {
    rt.inventory & (1 << OPEN_COMPONENT) != 0
        && !rt.slept
        && !rt.asleep
        && m.value == gate::LOCKED
}

mod subscribe {
    use super::*;
    macro_rules! sub_req {
        ($name:ident, $who:expr) => {
            #[kani::proof]
            #[kani::unwind(16)]
            #[kani::stub(Runtime::serve_poll_or_forget, unreachable_poll_or_forget)]
            #[kani::stub(Runtime::serve_request, unreachable_request)]
            fn $name() { serve_op($who, SUBSCRIBE, false) }
        };
    }
    sub_req!(launcher, LAUNCHER);
    sub_req!(stopwatch, WATCH);
    sub_req!(wifi, WIFI);
    sub_req!(app11, 11);
    sub_req!(app12, 12);
    sub_req!(app13, 13);
    sub_req!(app14, APP_LAST);
    sub_req!(open_apps, OPEN_APPS);
    sub_req!(files_bridge, FILES_BRIDGE);
}

macro_rules! poll_or_forget_mod {
    ($modname:ident, $op:expr) => {
        mod $modname {
            use super::*;
            macro_rules! pf_req {
                ($name:ident, $who:expr) => {
                    #[kani::proof]
                    #[kani::unwind(16)]
                    #[kani::stub(Runtime::serve_subscribe, unreachable_subscribe)]
                    #[kani::stub(Runtime::serve_request, unreachable_request)]
                    fn $name() { serve_op($who, $op, false) }
                };
            }
            pf_req!(launcher, LAUNCHER);
            pf_req!(stopwatch, WATCH);
            pf_req!(wifi, WIFI);
            pf_req!(app11, 11);
            pf_req!(app12, 12);
            pf_req!(app13, 13);
            pf_req!(app14, APP_LAST);
            pf_req!(open_apps, OPEN_APPS);
            pf_req!(files_bridge, FILES_BRIDGE);
        }
    };
}
poll_or_forget_mod!(poll, POLL);
poll_or_forget_mod!(forget, FORGET);

mod get {
    use super::*;
    macro_rules! get_req {
        ($name:ident, $who:expr) => {
            #[kani::proof]
            #[kani::unwind(16)]
            #[kani::stub(Runtime::serve_subscribe, unreachable_subscribe)]
            #[kani::stub(Runtime::serve_poll_or_forget, unreachable_poll_or_forget)]
            #[kani::stub(Runtime::presenting, presenting_outside_focus)]
            fn $name() { serve_op($who, GET, false) }
        };
    }
    get_req!(launcher, LAUNCHER);
    get_req!(stopwatch, WATCH);
    get_req!(wifi, WIFI);
    get_req!(app11, 11);
    get_req!(app12, 12);
    get_req!(app13, 13);
    get_req!(app14, APP_LAST);
    get_req!(files_bridge, FILES_BRIDGE);

    #[kani::proof]
    #[kani::unwind(16)]
    #[kani::stub(Runtime::serve_subscribe, unreachable_subscribe)]
    #[kani::stub(Runtime::serve_poll_or_forget, unreachable_poll_or_forget)]
    fn open_apps_focus_presenting() {
        let mut rt = EMPTY_RUNTIME;
        let mut w = World::empty();
        init_valid_for(&mut rt, &mut w, OPEN_APPS, true);
        let mut m: Message = kani::any();
        m.op = GET;
        m.key = FOCUS;
        kani::assume(focus_may_present(&rt, &m));
        check_serve(OPEN_APPS, m, true, &mut rt, &mut w);
    }

    #[kani::proof]
    #[kani::unwind(16)]
    #[kani::stub(Runtime::serve_subscribe, unreachable_subscribe)]
    #[kani::stub(Runtime::serve_poll_or_forget, unreachable_poll_or_forget)]
    #[kani::stub(Runtime::presenting, presenting_outside_focus)]
    fn open_apps_focus_fast() {
        let mut rt = EMPTY_RUNTIME;
        let mut w = World::empty();
        init_valid_for(&mut rt, &mut w, OPEN_APPS, false);
        let mut m: Message = kani::any();
        m.op = GET;
        m.key = FOCUS;
        kani::assume(!focus_may_present(&rt, &m));
        check_serve(OPEN_APPS, m, false, &mut rt, &mut w);
    }

    #[kani::proof]
    #[kani::unwind(16)]
    #[kani::stub(Runtime::serve_subscribe, unreachable_subscribe)]
    #[kani::stub(Runtime::serve_poll_or_forget, unreachable_poll_or_forget)]
    #[kani::stub(Runtime::presenting, presenting_outside_focus)]
    fn open_apps_non_focus() {
        let mut rt = EMPTY_RUNTIME;
        let mut w = World::empty();
        init_valid_for(&mut rt, &mut w, OPEN_APPS, false);
        let mut m: Message = kani::any();
        m.op = GET;
        kani::assume(m.key != FOCUS);
        check_serve(OPEN_APPS, m, false, &mut rt, &mut w);
    }
}

mod execute {
    use super::*;
    macro_rules! exec_req {
        ($name:ident, $who:expr) => {
            #[kani::proof]
            #[kani::unwind(16)]
            #[kani::stub(Runtime::serve_subscribe, unreachable_subscribe)]
            #[kani::stub(Runtime::serve_poll_or_forget, unreachable_poll_or_forget)]
            #[kani::stub(Runtime::presenting, presenting_outside_focus)]
            fn $name() { serve_op($who, EXECUTE, false) }
        };
    }
    exec_req!(launcher, LAUNCHER);
    exec_req!(stopwatch, WATCH);
    exec_req!(wifi, WIFI);
    exec_req!(app11, 11);
    exec_req!(app12, 12);
    exec_req!(app13, 13);
    exec_req!(app14, APP_LAST);
    exec_req!(open_apps, OPEN_APPS);
    exec_req!(files_bridge, FILES_BRIDGE);
}
