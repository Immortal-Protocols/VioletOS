//! Wake locks and Power's governors: what targets/qemu/test_power.py checked
//! with the Power Test app and the emulated sensor, against the shipped
//! runtime/open/powerctl.rs and services/power/policy.rs joined over the
//! fake IPC endpoint. The fake board is the hardware edge: the temperature
//! sensor, the load counter, the regulator and clock, and the power switch.
//!
//! One test: powerctl.rs keeps its holders in a static, as the
//! single-threaded runtime does, so nothing else in this binary may use it.
use crate::kernel::clock;
use crate::power::{self, Board, DvfsStep, Manager, Opp, Reading, Snapshot, Zone, LEVEL_HOT, LEVEL_NORMAL, LEVEL_WARM};
use crate::protocol::*;
use crate::world::*;
use std::cell::RefCell;
use std::rc::Rc;

/// targets/qemu/power.rs
const OPPS: [Opp; 4] = [Opp { khz: 600_000, uv: 650_000 }, Opp { khz: 1_000_000, uv: 750_000 }, Opp { khz: 1_500_000, uv: 850_000 }, Opp { khz: 2_000_000, uv: 950_000 }];
const ZONE: Zone = Zone { warm: 60_000, hot: 75_000, critical: 95_000, hysteresis: 5_000 };

#[derive(Default)]
struct Hardware {
    temperature: Option<Reading>,
    load: Option<u32>,
    khz: u32,
    uv: u32,
    /// Every regulator and clock step, to check the order.
    steps: Vec<DvfsStep>,
    power: Vec<u32>,
    shown: Snapshot,
}
struct Fixture(Rc<RefCell<Hardware>>);
impl Board for Fixture {
    fn temperature(&mut self) -> Reading {
        self.0.borrow().temperature.unwrap_or(Reading::Absent)
    }
    fn load_percent(&mut self) -> Option<u32> {
        self.0.borrow().load
    }
    fn opps(&self) -> &'static [Opp] {
        &OPPS
    }
    fn apply(&mut self, step: DvfsStep) -> bool {
        let mut h = self.0.borrow_mut();
        match step {
            DvfsStep::Voltage(uv) => h.uv = uv,
            DvfsStep::Frequency(khz) => h.khz = khz,
        }
        // The safety property: never a frequency its voltage cannot carry.
        let need = OPPS.iter().find(|o| o.khz >= h.khz).map_or(u32::MAX, |o| o.uv);
        assert!(h.uv >= need || h.khz == 0, "{} kHz at {} uV", h.khz, h.uv);
        h.steps.push(step);
        true
    }
    fn power(&mut self, command: u32) -> bool {
        self.0.borrow_mut().power.push(command);
        true
    }
    fn screen_peripherals(&mut self, _: bool) {}
    fn publish(&mut self, s: &Snapshot) {
        self.0.borrow_mut().shown = *s;
    }
}

#[test]
fn wake_locks_and_governors() {
    let mut w = World::boot(Image::new().app("powertest", "").app("other", ""));
    let hw = Rc::new(RefCell::new(Hardware { khz: 2_000_000, uv: 950_000, ..Hardware::default() }));
    let service = Rc::new(RefCell::new((Manager::new(ZONE, 3), Fixture(hw.clone()))));
    // Power behind Runtime's endpoint: the lock request, as
    // services/power/process.rs `lock` answers it (LockError::reply).
    let served = service.clone();
    serve_through_runtime(move |m: Message| {
        let now = clock::now_ns() / 1_000_000;
        // The governor's mode, as services/power/process.rs answers POWER_DVFS.
        if (m.op, m.key) == (EXECUTE, POWER) && m.value & !0xff == POWER_DVFS {
            let (manager, board) = &mut *served.borrow_mut();
            return match power::DvfsMode::from_code(m.value & 0xff) {
                Some(mode) if manager.set_dvfs(board, mode, now) => Message::result(manager.dvfs.current as u32),
                _ => Message::error(INVALID),
            };
        }
        if (m.op, m.key) != (EXECUTE, POWER) || m.value & !0xff != POWER_LOCK {
            return Message::error(DENIED);
        }
        let (manager, board) = &mut *served.borrow_mut();
        let owner = power::APP_OWNER.saturating_add(m.arg);
        let (action, kind) = ((m.value >> 4) & 0xf, (m.value & 0xf) as u8);
        let result = match action {
            0 | 1 => manager.lock(board, owner, kind, action == 1, now),
            2 => {
                manager.owner_gone(board, owner, now);
                Ok(())
            }
            3 => {
                manager.session(board, Some(owner), now);
                Ok(())
            }
            4 => {
                if manager.locks.session_owner() == owner {
                    manager.session(board, None, now);
                }
                Ok(())
            }
            _ => Err(power::LockError::BadKind),
        };
        match result {
            Ok(()) => Message::result(manager.locks.blockers(now)).with_arg(if action == 1 { manager.locks.remaining(owner, kind, now) } else { 0 }),
            Err(e) => {
                let (op, arg) = e.reply();
                Message::error(op).with_arg(arg)
            }
        }
    });
    let tick = |w: &mut World, ms: u64| {
        // Power runs its governors when a request arrives; here, every 250 ms.
        for _ in 0..ms / 250 {
            w.advance_ms(250);
            let (manager, board) = &mut *service.borrow_mut();
            manager.tick(board, clock::now_ns() / 1_000_000);
        }
        hw.borrow().shown
    };
    let locks = || service.borrow().0.locks.count();

    // ---- wake locks: accounted to the app, renewed, ended with it ----
    assert_eq!(locks(), 0, "the fixture starts with no locks");
    let app = w.open_app("powertest");
    let pid = w.app(app).pid();
    assert_eq!(w.app(app).sys("wakelock 1"), "ok");
    assert_eq!(w.app(app).sys("wakelock 1"), "ok", "a renewal");
    assert_eq!(w.app(app).sys("wakelock 2"), "error", "a bad argument");
    assert_eq!(locks(), 1);
    assert_eq!(w.logged(&format!("wakelock: pid {pid} powertest took a lock")), 1, "{}", w.log());
    assert_eq!(tick(&mut w, 1000).locks, 1);
    // Another app's lock is its own.
    let other = w.open_app("other");
    assert_eq!(w.app(other).sys("wakelock 1"), "ok");
    assert_eq!(locks(), 2);
    assert_eq!(w.app(other).sys("wakelock 0"), "ok");
    assert_eq!(locks(), 1);

    // ---- no sensor: reported as absent, never as cool; no load figure: full speed ----
    let s = tick(&mut w, 1000);
    assert!(!s.sensor && s.level == LEVEL_NORMAL);
    assert_eq!((s.opp, s.khz, s.uv), (3, 2_000_000, 950_000));

    // ---- the operating point follows the load ----
    hw.borrow_mut().load = Some(0);
    let s = tick(&mut w, 2000);
    assert_eq!((s.opp, s.khz, s.uv), (0, 600_000, 650_000), "idle");
    hw.borrow_mut().load = Some(50);
    assert_eq!(tick(&mut w, 2000).khz, 1_500_000, "half load");
    hw.borrow_mut().load = Some(100);
    let s = tick(&mut w, 2000);
    assert_eq!((s.opp, s.uv), (3, 950_000), "full load");
    assert_eq!((hw.borrow().khz, hw.borrow().uv), (2_000_000, 950_000), "the board is where Power says");

    // ---- the governor's mode: only the cable or a system app may set it ----
    assert_eq!(w.app(app).sys("power dvfs 1"), "error not allowed");
    assert_eq!(w.app(app).sys("power hw"), "error not allowed", "the raw hardware too");
    // Suspend to RAM's commands (the handset): each can put the SoC down.
    for line in ["power suspend 5 1", "power suspend auto on", "power suspend stop", "power spm", "power spm 9", "power spm-firmware 1", "power spm-start", "power spm-park", "power spm-park mcdi", "power spm-park linux", "power spm-park sram", "power spm-mcdi 0"] {
        assert_eq!(w.app(app).sys(line), "error not allowed", "{line}");
    }
    let home = w.open_app("home");
    assert_eq!(w.app(home).sys("power dvfs 1"), "ok opp=1", "Home has the system capability");
    hw.borrow_mut().load = Some(100);
    assert_eq!(tick(&mut w, 1000).opp, 1, "pinned, whatever the load");
    assert_eq!(w.app(home).sys("power dvfs 9"), "error", "no such point");
    assert_eq!(w.app(home).sys("power dvfs auto"), "ok opp=3");
    w.front(Some(app));

    // ---- heat caps it at once and lets go slowly ----
    hw.borrow_mut().temperature = Some(Reading::Ok(40_000));
    let s = tick(&mut w, 1500);
    assert!(s.sensor && s.temperature_mc == 40_000 && s.level == LEVEL_NORMAL);
    hw.borrow_mut().temperature = Some(Reading::Ok(65_000));
    let s = tick(&mut w, 1500);
    assert_eq!((s.level, s.opp), (LEVEL_WARM, 2));
    hw.borrow_mut().temperature = Some(Reading::Ok(80_000));
    let s = tick(&mut w, 1500);
    assert_eq!((s.level, s.opp, s.khz), (LEVEL_HOT, 1, 1_000_000));
    hw.borrow_mut().temperature = Some(Reading::Ok(40_000));
    let cooled = clock::now_ns();
    let mut s = tick(&mut w, 250);
    while s.level != LEVEL_NORMAL {
        assert!(clock::now_ns() - cooled < 20_000_000_000, "the level never fell");
        s = tick(&mut w, 250);
    }
    let took = (clock::now_ns() - cooled) / 1_000_000;
    assert!(took >= 2 * power::DWELL_MS - 1500, "the level fell from hot to normal in {took} ms (two dwells of 5 s expected)");
    assert_eq!(tick(&mut w, 1000).opp, 3);

    // ---- a sensor that stops answering is treated as hot, says so, and powers nothing off ----
    hw.borrow_mut().temperature = Some(Reading::Failed);
    let s = tick(&mut w, 5000);
    assert!(s.sensor_failed && s.level == LEVEL_HOT && s.opp == 1);
    assert!(hw.borrow().power.is_empty(), "a failing sensor powered the machine off");
    hw.borrow_mut().temperature = Some(Reading::Ok(40_000));
    let s = tick(&mut w, 12_000);
    assert!(!s.sensor_failed && s.level < LEVEL_HOT);

    // ---- the lock ends with its app ----
    assert_eq!(locks(), 1);
    assert_eq!(w.app(app).syscall(248, [0; 6]), 0);
    assert_eq!(locks(), 0, "the lock outlived its app");
    assert_eq!(w.logged(&format!("wakelock: pid {pid} ended holding its lock")), 1);

    // ---- live voice keepalive across screen-off, hangup release, and idle suspend ----
    let agent = w.open_app("agent");
    let agent_pid = w.app(agent).pid();
    assert_eq!(w.app(agent).sys("wakelock 1"), "ok");
    {
        let now = clock::now_ns() / 1_000_000;
        let (manager, board) = &mut *service.borrow_mut();
        manager.lock(board, AUDIO_COMPONENT, power::KIND_AUDIO, true, now).unwrap();
        assert_eq!(
            manager.sleep(board, now + 10),
            Ok((1 << power::KIND_CPU) | (1 << power::KIND_AUDIO)),
            "screen-off defers suspend while voice app + Audio locks are held"
        );
    }
    assert!(hw.borrow().power.is_empty(), "active voice must not suspend on screen-off");
    assert!(crate::open::powerctl::holds(agent_pid, clock::now_ns()));
    // Explicit hangup / disconnect while screen is off releases Agent's lock and
    // Audio's KIND_AUDIO lock, immediately allowing the deferred suspend to run.
    assert_eq!(w.app(agent).sys("wakelock 0"), "ok");
    assert!(!crate::open::powerctl::holds(agent_pid, clock::now_ns()));
    assert!(hw.borrow().power.is_empty(), "Audio service lock still defers suspend until mic/playback stop");
    {
        let now = clock::now_ns() / 1_000_000;
        let (manager, board) = &mut *service.borrow_mut();
        manager.lock(board, AUDIO_COMPONENT, power::KIND_AUDIO, false, now + 20).unwrap();
        assert_eq!(hw.borrow().power, [1], "deferred suspend fires once both voice locks release");
        assert!(manager.wake(board));
        // Idle after hangup: zero wake locks -> next screen-off suspends immediately.
        assert_eq!(manager.locks.count(), 0);
        assert_eq!(manager.sleep(board, now + 100), Ok(0));
        assert_eq!(hw.borrow().power, [1, 0, 1]);
        assert!(manager.wake(board));
    }
    hw.borrow_mut().power.clear();

    // ---- an app's live session (docs/app-sessions.md): the Agent's lock outlasts the screen-off bound ----
    // (device.rs calls powerctl::session as the Agent sets `agent.session`; device.rs is not built here)
    let session_owner = || service.borrow().0.locks.session_owner();
    assert_eq!(w.app(agent).sys("wakelock 1"), "ok");
    crate::open::powerctl::session(agent_pid, true);
    assert_eq!(session_owner(), power::APP_OWNER + agent_pid);
    assert_eq!(w.logged(&format!("wakelock: pid {agent_pid} carries a live session")), 1);
    crate::open::powerctl::session(agent_pid, true);
    assert_eq!(w.logged(&format!("wakelock: pid {agent_pid} carries a live session")), 1, "said once");
    let other_pid = w.app(other).pid();
    {
        let now = clock::now_ns() / 1_000_000;
        let (manager, board) = &mut *service.borrow_mut();
        assert_eq!(manager.sleep(board, now), Ok(1 << power::KIND_CPU), "the screen goes off in a pocket");
    }
    // A 48-minute workout: the Agent renews every four minutes (apps/open/agent `sync_wakelock`).
    for minute in (4..=48).step_by(4) {
        w.advance_secs(240);
        assert_eq!(w.app(agent).sys("wakelock 1"), "ok", "minute {minute}");
        assert!(crate::open::powerctl::holds(agent_pid, clock::now_ns()));
    }
    assert!(hw.borrow().power.is_empty(), "no suspend under the call");
    assert_eq!(w.app(other).sys("wakelock 1"), "error screen-off", "any other app is bounded as always");
    assert!(!crate::open::powerctl::holds(other_pid, clock::now_ns()));
    // The session ends: the Agent is an app like any other again, and 48 minutes in the dark is past its allowance.
    crate::open::powerctl::session(agent_pid, false);
    assert_eq!(session_owner(), 0);
    assert_eq!(w.logged(&format!("wakelock: pid {agent_pid} carries no live session")), 1);
    assert_eq!(w.app(agent).sys("wakelock 1"), "error screen-off");
    assert_eq!(locks(), 0);
    {
        let (manager, board) = &mut *service.borrow_mut();
        assert!(manager.wake(board));
    }
    hw.borrow_mut().power.clear();
    // An Agent that exits takes its session with it.
    assert_eq!(w.app(agent).sys("wakelock 1"), "ok");
    crate::open::powerctl::session(agent_pid, true);
    assert_eq!(session_owner(), power::APP_OWNER + agent_pid);
    assert_eq!(w.app(agent).syscall(248, [0; 6]), 0);
    assert_eq!((session_owner(), locks()), (0, 0));

    // ---- a critical temperature powers the machine off, once ----
    hw.borrow_mut().temperature = Some(Reading::Ok(96_000));
    tick(&mut w, 3000);
    assert_eq!(hw.borrow().power, [2]);
    assert!(service.borrow().0.powering_off());
    // Every change raised the supply before the clock and lowered the clock
    // before the supply (checked at each step by the fixture).
    assert!(hw.borrow().steps.len() >= 8);
}

#[path = "../../../targets/moto-g-play-2024/restart.rs"]
mod fogona_restart;

#[test]
fn fogona_bootloader_reason_preserves_neighbor_bits_and_restores_on_failure() {
    let read = |reg| match reg { 5 => Some(4), 0x8d => Some(0xa1), 0x8f => Some(0x19), _ => None };
    let mut writes = Vec::new();
    assert!(fogona_restart::prepare(read, |r, v| { writes.push((r, v)); true }));
    assert_eq!(writes, [(0x8f, 5), (0x8d, 0xa5)]);
    writes.clear();
    assert!(!fogona_restart::prepare(read, |r, v| { writes.push((r, v)); writes.len() != 2 }));
    assert_eq!(writes, [(0x8f, 5), (0x8d, 0xa5), (0x8d, 0xa1), (0x8f, 0x19)]);
    assert!(!fogona_restart::prepare(|_| None, |_, _| panic!("unexpected PMIC write")));
}

#[test]
fn fogona_power_off_sets_ps_hold_and_restores_it_if_firmware_returns() {
    let mut writes = Vec::new();
    let mut called = false;
    fogona_restart::shutdown(|reg| match reg {
        5 => Some(4), 0x5a => Some(0x57), 0x5b => Some(0x81), _ => None,
    }, |r,v| { writes.push((r,v)); true }, || {}, || called = true);
    assert!(called);
    assert_eq!(writes, [(0x5b,1), (0x5a,0x54), (0x5b,0x81), (0x5b,1), (0x5a,0x57), (0x5b,0x81)]);
}

#[path = "../../../targets/moto-g-play-2024/telemetry.rs"]
mod fogona_telemetry;

extern "C" {
    fn violet_fogona_osm_target(lut_len: u32, level: u32, rest: u32) -> u32;
    fn violet_fogona_cpu_guard_due(last: u64, now: u64, hz: u64, rest_was: u32, rest: u32) -> i32;
}

/// The Moto G Play's clusters leave their top point while the phone rests:
/// the shipped policy's snapshot, the word Power makes of it (telemetry.rs)
/// and the supervisor's choice of point (cpu_rest.h).
#[test]
fn fogona_clusters_leave_the_top_point_while_the_phone_rests() {
    let hw = Rc::new(RefCell::new(Hardware::default()));
    let mut board = Fixture(hw.clone());
    let mut m = Manager::new(ZONE, 0);
    const LUT: u32 = 9;
    let point = |m: &mut Manager, board: &mut Fixture, now: u64| {
        m.publish(board, now);
        let s = hw.borrow().shown;
        unsafe { violet_fogona_osm_target(LUT, 0, u32::from(fogona_telemetry::rests(s.screen_on, s.locks))) }
    };
    assert_eq!(point(&mut m, &mut board, 0), LUT - 1, "awake: the top point");
    // Audio plays with the screen off: its lock keeps the clusters fast.
    m.lock(&mut board, 22, power::KIND_AUDIO, true, 100).unwrap();
    assert_eq!(m.sleep(&mut board, 200), Ok(1 << power::KIND_AUDIO));
    assert_eq!(point(&mut m, &mut board, 200), LUT - 1, "a wake lock is held");
    m.lock(&mut board, 22, power::KIND_AUDIO, false, 300).unwrap();
    assert_eq!(point(&mut m, &mut board, 300), 0, "the screen off and nothing held");
    // A lock taken while it rests (a service's: an app gets none then) ends the rest.
    m.lock(&mut board, 22, power::KIND_AUDIO, true, 400).unwrap();
    assert_eq!(point(&mut m, &mut board, 400), LUT - 1);
    m.lock(&mut board, 22, power::KIND_AUDIO, false, 500).unwrap();
    assert_eq!(point(&mut m, &mut board, 500), 0);
    assert!(m.wake(&mut board));
    assert_eq!(point(&mut m, &mut board, 600), LUT - 1, "the screen is on again");

    // Heat still wins, and a one-point table has nowhere to go.
    for rest in [0, 1] {
        unsafe {
            assert_eq!(violet_fogona_osm_target(LUT, 1, rest), if rest == 0 { LUT / 2 } else { 0 });
            assert_eq!(violet_fogona_osm_target(LUT, 2, rest), 0);
            assert_eq!(violet_fogona_osm_target(1, 0, rest), 0);
            assert_eq!(violet_fogona_osm_target(0, 0, rest), 0);
        }
    }
    // The guard looks twice a second, and at once when the rest changes
    // (the screen must not come on at the slow point).
    let hz = 19_200_000u64;
    unsafe {
        assert_eq!(violet_fogona_cpu_guard_due(0, 5, hz, 0, 0), 1, "the first look");
        assert_eq!(violet_fogona_cpu_guard_due(hz, hz + hz / 2 - 1, hz, 0, 0), 0);
        assert_eq!(violet_fogona_cpu_guard_due(hz, hz + hz / 2, hz, 1, 1), 1);
        assert_eq!(violet_fogona_cpu_guard_due(hz, hz + 1, hz, 1, 0), 1, "waking");
        assert_eq!(violet_fogona_cpu_guard_due(hz, hz + 1, hz, 0, 1), 1, "resting");
    }
}

/// The emulator's power key raises Power's wake line on every press (targets/qemu/power.rs word 13), and Power, awake,
/// asks the launcher for sleep (services/power/policy.rs `wake_sources`). With the Open Runtime installed the key is its
/// own (runtime/open/lock.rs): a hold during an app's live session only asks Violet aside, so the launcher must not put
/// the screen out under it (it did: "in front: false (focus 0)" before "power key held", the screen black until the next
/// press woke it). Power's wake after a press that ended the screen-off is still carried out.
#[test]
fn with_the_open_runtime_the_power_key_never_sleeps_the_screen_behind_its_back() {
    #[derive(Default)]
    struct Key { events: u32, last: Snapshot }
    impl Board for Key {
        fn temperature(&mut self) -> Reading { Reading::Absent }
        fn load_percent(&mut self) -> Option<u32> { None }
        fn opps(&self) -> &'static [Opp] { &OPPS }
        fn apply(&mut self, _: DvfsStep) -> bool { true }
        fn power(&mut self, _: u32) -> bool { true }
        fn screen_peripherals(&mut self, _: bool) {}
        fn publish(&mut self, s: &Snapshot) { self.last = *s; }
        const SUSPENDS: bool = true;
        fn wake_events(&mut self) -> u32 { std::mem::take(&mut self.events) }
    }
    // POWER_INFO's want bits, as services/power/process.rs `info` answers the launcher.
    let info = |b: &Key| {
        u32::from(b.last.want == power::WANT_WAKE) * POWER_INFO_WANT_WAKE | u32::from(b.last.want == power::WANT_SLEEP) * POWER_INFO_WANT_SLEEP
    };
    for open_runtime in [true, false] {
        let (mut b, mut m) = (Key::default(), Manager::new(ZONE, 0));
        // The key goes down with the screen on (the Agent's purple screen, a session live).
        b.events = power::WAKE_KEY;
        m.tick(&mut b, 10);
        assert_eq!(b.last.want, power::WANT_SLEEP, "Power's own word is unchanged");
        let asked = power_wants(OK, info(&b), open_runtime);
        assert_eq!(asked, if open_runtime { None } else { Some(1) }, "the launcher's command, open runtime {open_runtime}");
        // The Open Runtime puts the screen out itself (a double press): the next press wakes it through Power too.
        assert_eq!(m.sleep(&mut b, 20), Ok(0));
        b.events = power::WAKE_KEY;
        m.tick(&mut b, 30);
        assert_eq!(power_wants(OK, info(&b), open_runtime), Some(0), "a press that ends the screen-off wakes it");
        assert_eq!(power_wants(BUSY, POWER_INFO_WANT_WAKE, open_runtime), None, "no answer, no command");
    }
}
