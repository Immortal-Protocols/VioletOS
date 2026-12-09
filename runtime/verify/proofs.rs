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
        match kani::any::<u8>() % 4 {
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
fn any_job() -> Job {
    Job { ticket: kani::any(), lane: kani::any(), result: Out { m: kani::any(), origin: kani::any() } }
}
fn any_stream() -> Stream {
    Stream { id: kani::any(), last: if kani::any() { Some((kani::any(), kani::any())) } else { None } }
}
fn any_client() -> Client {
    Client {
        serial: kani::any(),
        jobs: [any_job(), any_job(), any_job(), any_job(), any_job(), any_job(), any_job()],
        streams: [any_stream(), any_stream(), any_stream(), any_stream(), any_stream(), any_stream()],
    }
}

/// A Runtime with arbitrary state for `who`'s client and the shared fields.
/// Other clients start empty (except when `include_presents` is true for
/// `OPEN_APPS`'s `GET FOCUS` lock-screen `presenting()` sweep, where every
/// built-in app's Display job slot is also arbitrary).
fn any_runtime_for(who: u32, include_presents: bool) -> Runtime {
    let mut clients = [Client::default(); 15];
    if who < 15 {
        clients[who as usize] = any_client();
    }
    if include_presents {
        let pslot = job_slot(PRESENT);
        for app in builtin_apps() {
            clients[app as usize].jobs[pslot] = any_job();
        }
    }
    Runtime {
        inventory: kani::any(),
        focus: kani::any(),
        held: kani::any(),
        asleep: kani::any(),
        mic_keep_asleep: kani::any(),
        locked: kani::any(),
        slept: kani::any(),
        contact_fresh: kani::any(),
        presentation: kani::any(),
        sampled_ticket: kani::any(),
        ready: kani::any(),
        startup: Startup {
            touch_pending: kani::any(),
            disk_pending: kani::any(),
            disk_reason_pending: kani::any(),
            disk_reason: if kani::any() { Some(kani::any()) } else { None },
        },
        clients,
    }
}

/// Cells with arbitrary contents wherever `who` may reach; free elsewhere.
fn any_world_for(who: u32, include_presents: bool) -> World {
    let mut w = World::empty();
    w.presentation = kani::any();
    for lane in TOUCH_LANE..=PACKAGE_LANE {
        for index in reachable_cells(who) {
            if index < 32 {
                *w.cell(lane, index) = kani::any();
            }
        }
    }
    if include_presents {
        for app in builtin_apps() {
            *w.cell(DISPLAY_LANE, app) = kani::any();
        }
    }
    w
}

/// Invariant restricted to what `who`'s request can reach.
///
/// This is enough for the full invariant: `cell_ok` depends only on its own
/// cell, except the touch and startup cells, which also read focus and the
/// startup flags. Those cells are always in the reachable set. `World` fails
/// the proof if the router touches any other cell, and `others_untouched`
/// fails it if any other client changes (except Display job collection during
/// `OPEN_APPS`'s `GET FOCUS`, which is explicitly checked by `client_ok` and
/// `cell_at` for every built-in app).
fn local_invariant(rt: &Runtime, w: &World, who: u32, include_presents: bool) -> bool {
    let self_ok = who >= 15 || (!is_client(who) && who != FILES_BRIDGE) || client_ok(rt, who);
    let cells_ok = (TOUCH_LANE..=PACKAGE_LANE)
        .all(|lane| reachable_cells(who).iter().all(|&i| i >= 32 || cell_at(rt, w, lane, i)));
    let presents_ok = !include_presents
        || builtin_apps()
            .iter()
            .all(|&app| client_ok(rt, app) && cell_at(rt, w, DISPLAY_LANE, app));
    state_ok(rt, w) && self_ok && cells_ok && presents_ok
}

fn others_untouched(rt: &Runtime, who: u32, allow_display_collect: bool) -> bool {
    let pslot = job_slot(PRESENT);
    (0..15u32).filter(|&i| i != who).all(|i| {
        let c = &rt.clients[i as usize];
        let streams_clean = c.streams.iter().all(|s| s.id == 0 && s.last.is_none());
        let jobs_clean = c.jobs.iter().enumerate().all(|(slot, j)| {
            if allow_display_collect && is_app(i) && slot == pslot {
                // `presenting()` may collect `i`'s completed Display reply into `i`'s own slot;
                // `client_ok(rt, i)` already checks its lane and origin belong exclusively to `i`.
                true
            } else {
                j.ticket == 0 && j.lane == 0 && j.result.origin == Origin::Runtime
            }
        });
        c.serial == 0 && streams_clean && jobs_clean
    })
}

/// One request from caller `who` with the given operation, from any state.
fn serve(who: u32, op: Option<u32>) {
    let include_presents = who == OPEN_APPS && op == Some(GET);
    let mut rt = any_runtime_for(who, include_presents);
    let mut w = any_world_for(who, include_presents);
    kani::assume(local_invariant(&rt, &w, who, include_presents));
    let mut m: Message = kani::any();
    match op {
        Some(op) => m.op = op,
        None => kani::assume(!matches!(m.op, SUBSCRIBE | GET | EXECUTE | POLL | FORGET)),
    }
    w.begin(who, &rt);
    rt.serve(who, m, &mut w);
    assert!(w.replies == 1, "request left without exactly one reply");
    assert!(local_invariant(&rt, &w, who, include_presents), "request broke the invariant");
    assert!(others_untouched(&rt, who, include_presents), "request changed another client's state");
}

#[kani::proof]
#[kani::unwind(42)]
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
    let mut rt = any_runtime_for(SYSTEM, false);
    let mut w = any_world_for(SYSTEM, false);
    kani::assume(local_invariant(&rt, &w, SYSTEM, false));
    w.begin(SYSTEM, &rt);
    rt.startup_step(&mut w);
    assert!(w.replies == 0);
    assert!(local_invariant(&rt, &w, SYSTEM, false));
    assert!(others_untouched(&rt, SYSTEM, false));
}

/// Callers that are not admitted for `(who, op, key)` are refused without any
/// effect: request handling is replaced by a stub that fails the proof if it
/// is ever reached.
#[allow(dead_code)]
fn never_serve_admitted<I: Io>(_: &mut Runtime, _: u32, _: Message, _: &mut I) {
    panic!("an unadmitted caller reached request handling");
}
#[kani::proof]
#[kani::unwind(42)]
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

/// Only GET and EXECUTE may enter dispatch. The stub also asserts that a
/// different operation never reaches it, without expanding all of its
/// service paths in those harnesses.
#[allow(dead_code)]
fn dispatch_outside_request<I: Io>(_: &mut Runtime, _: u32, _: Message, _: &mut I) -> Message {
    panic!("a non-GET/EXECUTE request reached dispatch");
}

macro_rules! request {
    ($name:ident, $who:expr, $op:expr, $unwind:literal $(, $stub:ident)?) => {
        #[kani::proof]
        #[kani::unwind($unwind)]
        $(#[kani::stub(Runtime::dispatch, $stub)])?
        fn $name() { serve($who, $op) }
    };
}

/// One harness per admitted caller and operation keeps each solver run small.
macro_rules! requests {
    ($($name:ident: $op:expr, $unwind:literal $(, $stub:ident)?;)*) => {
        $(mod $name {
            use super::*;
            request!(launcher, LAUNCHER, $op, $unwind $(, $stub)?);
            request!(stopwatch, WATCH, $op, $unwind $(, $stub)?);
            request!(wifi, WIFI, $op, $unwind $(, $stub)?);
            request!(app11, 11, $op, $unwind $(, $stub)?);
            request!(app12, 12, $op, $unwind $(, $stub)?);
            request!(app13, 13, $op, $unwind $(, $stub)?);
            request!(app14, APP_LAST, $op, $unwind $(, $stub)?);
            request!(open_apps, OPEN_APPS, $op, $unwind $(, $stub)?);
            request!(files_bridge, FILES_BRIDGE, $op, $unwind $(, $stub)?);
        })*
    };
}
requests! {
    subscribe: Some(SUBSCRIBE), 42;
    poll: Some(POLL), 20, dispatch_outside_request;
    forget: Some(FORGET), 42;
    get: Some(GET), 42;
    execute: Some(EXECUTE), 42;
    other: None, 20, dispatch_outside_request;
}

/// A service worker finishing any one request, at any moment, keeps the
/// invariant. `cell_ok` is per cell, so one arbitrary cell covers them all.
#[kani::proof]
#[kani::unwind(42)]
fn worker_step_keeps_policy() {
    let rt = any_runtime_for(SYSTEM, false);
    let mut w = World::empty();
    w.presentation = kani::any();
    let lane: u32 = kani::any();
    let index: u32 = kani::any();
    kani::assume((TOUCH_LANE..=PACKAGE_LANE).contains(&lane) && index < 32);
    *w.cell(lane, index) = kani::any();
    kani::assume(state_ok(&rt, &w) && cell_at(&rt, &w, lane, index));
    w.complete(lane, index, &rt);
    assert!(cell_at(&rt, &w, lane, index));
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
