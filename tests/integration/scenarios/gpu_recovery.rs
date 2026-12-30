//! gpu_recover.rs behind the whole of gpu_joined.rs: a draw fails, the GPU is
//! stopped, reset and proven, and the next game draws. Or it is not, and then
//! nothing of the failed draw's is ever used again.
//!
//! `Hardware` (gpu_async.rs) fails the test itself if a byte of the draw's
//! memory changes, the root is switched or the halt is lifted before the GPU
//! has said that it stopped, and if a reset finds it mapped to anything.
use super::direct::{row, screen, Game};
use super::*;

const FAILURES: [(&str, fn(&mut Phone)); 5] = [
    ("hang", |_| hw(|h| h.trouble.hang = true)),
    ("never idle", |_| hw(|h| h.trouble.never_idle = true)),
    ("fault", |_| hw(|h| h.trouble.fault = true)),
    ("hang and fault", |_| hw(|h| (h.trouble.hang, h.trouble.fault) = (true, true))),
    ("given up although it runs", |p| p.s.borrow_mut().gpu.flight.as_mut().unwrap().generation = 0),
];
impl Phone {
    /// The game's draw fails: its thread hears of it, and of nothing else.
    fn fail(&mut self, break_it: fn(&mut Phone)) {
        let before = self.answer();
        let thread = self.draw();
        break_it(self);
        assert_eq!(self.wait_for(thread).1, ENODEV);
        assert_eq!(self.answer(), before, "nothing is reported as drawn");
    }
    /// A copy of Display's hangs: a failure that is no app's.
    fn copy_hangs(&mut self) {
        hw(|h| h.trouble.hang = true);
        let blit = Message::new(proto::OP_BLIT_2D, 0, proto::BLIT_SCANOUT).with_arg(64);
        assert_ne!(self.s.borrow_mut().call(DISPLAY, blit).op, OK);
        self.s.borrow_mut().calls.clear();
    }
    fn ready(&self) -> bool {
        self.s.borrow().gpu.ready
    }
    fn draws(&mut self, pixel: u32) {
        self.paint(pixel);
        let thread = self.draw();
        assert_eq!((self.wait_for(thread).1, self.answer().1), (0, pixel));
        self.assert_idle();
    }
    /// The game opens the GPU anew, on another descriptor.
    fn reopen(&mut self, app: usize) {
        self.game = self.player(app, &signed_mesh(), 0);
    }
}

#[test]
fn after_a_failed_draw_another_game_draws_and_the_old_handles_are_dead() {
    for (what, break_it) in FAILURES {
        let mut p = Phone::new();
        p.data(p.game, VERTICES, &[7; 0x80]);
        let old = p.game;
        let start = clock::now_ns();
        p.fail(break_it);
        assert!(p.ready(), "{what}");
        assert!(clock::now_ns() - start < 400 * MS, "{what}: well before the runtime gives up");
        assert_eq!((p.s.borrow().gpu.resets, hw(|h| h.reset.pulses)), (1, 1), "{what}");
        p.after(5 * MS);

        // Wiped and given back by the ordinary destroy, not by the reset.
        assert_eq!(p.count(proto::OP_3D_DESTROY_CLIENT), 1, "{what}");
        assert_eq!((word(VERTICES), p.s.borrow().gpu.mesh.owner), (0, 0), "{what}");
        assert!(p.s.borrow().gpu.res.iter().all(|r| r.owner == 0) && p.s.borrow().gpu.clients == [0; 8]);

        // Everything of the old client's, by the old descriptor.
        for (cmd, at) in [(DRAW, 0), (DATA, 512), (PRESENT, 256), (CREATE_TARGET, 1024), (LOAD, 256)] {
            assert_eq!(p.ioctl(old, cmd, old.at + at), ENODEV, "{what}: {cmd:#x}");
        }
        p.w.front(Some(p.other));
        p.reopen(p.other);
        assert_ne!(p.game.client, old.client);
        for n in 0..3 {
            p.draws(PIXEL + n);
        }
        assert_eq!(p.ioctl(old, DRAW, old.at), ENODEV, "{what}");
        // And the first game again.
        p.w.app(p.game.app).close(p.game.fd);
        p.w.front(Some(old.app));
        p.reopen(old.app);
        p.draws(PIXEL);
    }
}

/// The service's own half: whoever asks with the old client gets nothing done.
#[test]
fn a_failed_context_can_only_be_destroyed() {
    let mut p = Phone::new();
    let g = p.game;
    // (The runtime has not destroyed it yet.)
    let thread = p.draw();
    hw(|h| h.trouble.hang = true);
    p.s.borrow_mut().run(clock::now_ns() + 300 * MS);
    let s = &mut *p.s.borrow_mut();
    assert!(s.gpu.ready && s.gpu.mesh.owner == g.client);
    assert_eq!(s.gpu.mesh_submit(g.client, g.target), Err(DENIED));
    assert_eq!(s.gpu.mesh_write(g.client, g.target, VERTICES, &[1; 8]), Err(DENIED));
    assert_eq!(hw(|h| h.kicks.len()), 1);
    s.gpu.destroy_client(g.client).unwrap();
    assert_eq!(s.gpu.mesh.owner, 0);
    let _ = thread;
}

/// Twenty in one start of the phone, of every kind, between two games.
#[test]
fn it_works_again_and_again() {
    let mut p = Phone::new();
    let apps = [p.game.app, p.other];
    for n in 0..20 {
        let (what, break_it) = FAILURES[n % FAILURES.len()];
        for k in 0..4 {
            p.draws(PIXEL + k);
        }
        p.after((n as u64 % 7) * MS);
        p.fail(break_it);
        assert!(p.ready(), "{n}: {what}");
        assert_eq!(p.s.borrow().gpu.resets as usize, n + 1);
        // Closed as a player does it, sometimes by the system.
        let app = p.game.app;
        p.w.rt.end(app, if n % 2 == 0 { 0 } else { 137 });
        p.after(5 * MS);
        let next = apps[(n + 1) % 2];
        let next = if p.w.running(next) { next } else { p.w.open_app(if next == apps[0] { "game" } else { "other" }) };
        p.w.front(Some(next));
        p.reopen(next);
        // The games in between: good draws, and the time in which each game
        // regains its own failures (and the service one).
        p.w.advance_ms(proto::APP_REGAIN_MS / 2);
        let g = &mut p.s.borrow_mut().gpu;
        g.next_seqno += 600;
        dram_w32(FENCE_TS_PA, g.next_seqno);
    }
    p.draws(PIXEL);
    let s = p.s.borrow();
    assert_eq!(s.gpu.clients.iter().filter(|c| **c != 0).count(), 1);
    assert_eq!(s.gpu.mesh.owner, p.game.client);
}

/// The next game opens the GPU while the old one's draw is failing.
#[test]
fn a_switch_during_the_failure_loses_the_new_game_nothing() {
    for (what, break_it) in FAILURES {
        let mut p = Phone::new();
        let old = p.game;
        let thread = p.draw();
        p.after(3 * MS);
        p.w.front(Some(p.other));
        let fd = p.w.app(p.other).open("/dev/violet/gpu", 2).unwrap();
        let at = p.w.app(p.other).mmap(0, 4096, 3, 0x22, -1).unwrap();
        let g = Player { app: p.other, fd, at, client: 0, target: 0 };
        p.put(g, at, &[SIDE, SIDE, 0, 0]);
        let first = p.park(g, CREATE_TARGET, at);
        break_it(&mut p);
        assert_eq!(p.wait_for(first).1, 0, "{what}");
        assert_eq!(p.wait_for(thread).1, ENODEV, "{what}");
        assert!(p.ready());
        assert_eq!(p.w.rt.syscall(p.other, 6, [fd as u32, 0, 0, 0, 0, 0]), 0);
        p.reopen(p.other);
        p.draws(PIXEL);
        assert_eq!(p.ioctl(old, DRAW, old.at), ENODEV);
    }
}

/// Every step that can go wrong. None of them gives anything away: offline
/// until the phone restarts, whatever is asked, with the draw's memory as it
/// was and still its own.
#[test]
fn a_recovery_that_fails_anywhere_is_offline_for_good() {
    let cases: [(&str, u32, fn(&mut Trouble)); 12] = [
        ("the units do not stop", 0, |t| t.halt_stuck = true),
        ("the bus does not", 0, |t| t.arbiter_stuck = true),
        ("the MMU holds accesses back", 0, |t| t.stalls = true),
        ("the fault does not clear", 0, |t| (t.fault, t.fault_stays) = (true, true)),
        ("no timer to wait with", 1, |t| t.no_timer = true),
        ("still busy after the reset", 1, |t| t.reset_dead = true),
        ("it reaches for memory after the reset", 1, |t| t.restless = true),
        ("the reset does not reach it", 1, |t| t.reset_deaf = true),
        ("the root does not come back", 1, |t| t.stuck_restore = true),
        ("it does not start", 1, |t| t.no_start = true),
        ("the proof job does not end", 1, |t| t.proof_lost = true),
        ("the proof job draws something else", 1, |t| t.proof_wrong = true),
    ];
    for (what, pulses, more) in cases {
        let mut p = Phone::new();
        p.data(p.game, VERTICES, &[7; 0x80]);
        let old = p.game;
        let start = clock::now_ns();
        let thread = p.draw();
        hw(|h| {
            h.trouble.hang = true;
            more(&mut h.trouble);
        });
        assert_eq!(p.wait_for(thread).1, ENODEV, "{what}");
        assert!(clock::now_ns() - start < 1_000 * MS, "{what}");
        assert_eq!((p.ready(), p.s.borrow().gpu.resets, hw(|h| h.reset.pulses)), (false, 0, pulses), "{what}");
        // Stopped as far as it can be told to, and mapped to nothing if it
        // ever stopped at all.
        hw(|h| {
            assert_eq!((h.reset.units, h.reset.bus), (1, 1), "{what}");
            assert!([0, 3].contains(&h.reset.sqe) && !h.reset.astray, "{what}");
            assert!(!h.reset.halted || h.root == EMPTY || h.trouble.stalls, "{what}: {:#x}", h.root);
        });
        p.after(100 * MS);
        assert_eq!(word(VERTICES), 0x0707_0707, "{what}");
        assert_eq!((p.s.borrow().gpu.mesh.owner, p.s.borrow().gpu.res[0].owner), (old.client, old.client), "{what}");
        assert_eq!(p.ioctl(old, DRAW, old.at), ENODEV);

        // Another game may ask. It is told so and gets nothing.
        p.w.rt.end(old.app, 0);
        p.w.front(Some(p.other));
        let fd = p.w.app(p.other).open("/dev/violet/gpu", 2).unwrap();
        let at = p.w.app(p.other).mmap(0, 4096, 3, 0x22, -1).unwrap();
        let g = Player { app: p.other, fd, at, client: 0, target: 0 };
        p.put(g, at, &[SIDE, SIDE, 0, 0]);
        assert_eq!(p.ioctl(g, CREATE_TARGET, at), ENODEV, "{what}");
        // Nor does time bring it back, as it does an app's failures.
        p.w.advance_ms(2 * proto::GPU_LIVES * proto::GPU_REGAIN_MS);
        assert_eq!(p.ioctl(g, CREATE_TARGET, at), ENODEV, "{what}");
        assert_eq!((word(VERTICES), hw(|h| (h.kicks.len(), h.reset.pulses))), (0x0707_0707, (1, pulses)), "{what}");
    }
}

#[test]
fn a_game_that_keeps_failing_is_barred_and_the_others_keep_the_gpu() {
    let mut p = Phone::new();
    let game = p.game.app;
    let hang = FAILURES[0].1;
    p.fail(hang);
    p.reopen(game);
    p.fail(hang);
    // Twice: no GPU for it until it starts again. For others there is.
    assert!(p.w.app(game).open("/dev/violet/gpu", 2).is_err());
    p.w.front(Some(p.other));
    p.reopen(p.other);
    p.draws(PIXEL);
    p.w.app(p.other).close(p.game.fd);
    p.w.rt.end(game, 0);
    // Started again it has one more, then one a minute, in however many starts.
    for (minutes, resets) in [(0, 3), (0, 3), (1, 4), (1, 5), (0, 5), (60, 8)] {
        p.w.advance_ms(minutes * proto::APP_REGAIN_MS);
        for _ in 0..6 {
            let app = p.w.open_app("game");
            if let Ok(fd) = p.w.app(app).open("/dev/violet/gpu", 2) {
                p.w.app(app).close(fd);
                p.reopen(app);
                p.fail(hang);
            }
            p.w.rt.end(app, 0);
            p.after(5 * MS);
            assert!(p.ready());
        }
        assert_eq!(p.s.borrow().gpu.resets, resets, "after {minutes} more");
        p.w.front(Some(p.other));
        p.reopen(p.other);
        p.draws(PIXEL);
        p.w.app(p.other).close(p.game.fd);
        p.after(5 * MS);
    }
}

/// Two such games at once are not enough either, also when the GPU has just
/// failed twice without them.
#[test]
fn two_games_that_keep_failing_do_not_turn_the_gpu_off() {
    let mut p = Phone::new();
    p.copy_hangs();
    p.copy_hangs();
    p.w.install("third", "");
    let third = p.w.open_app("third");
    p.w.rt.end(p.game.app, 0);
    p.w.rt.end(p.other, 0);
    p.after(5 * MS);
    for turn in 0..400 {
        let app = p.w.open_app(["game", "other"][turn % 2]);
        if let Ok(fd) = p.w.app(app).open("/dev/violet/gpu", 2) {
            p.w.app(app).close(fd);
            p.reopen(app);
            p.fail(FAILURES[0].1);
        }
        p.w.rt.end(app, 0);
        p.after(1_000 * MS);
        assert!(p.ready(), "turn {turn}, {} recoveries", p.s.borrow().gpu.resets);
    }
    // Three each at once, and one a minute for each from then on.
    let resets = p.s.borrow().gpu.resets - 2;
    assert!((6 + 2 * 6..=6 + 2 * 7).contains(&resets), "{resets}");
    p.w.front(Some(third));
    p.reopen(third);
    p.draws(PIXEL);
}

/// Failures that are no app's: the GPU itself is not to be trusted. Eight in
/// a row, then off for everybody and for good. Time gives them back only to a
/// GPU that still works.
#[test]
fn a_gpu_that_fails_without_an_app_is_turned_off() {
    let mut p = Phone::new();
    for n in 0..20 { // now and then: always back
        p.copy_hangs();
        assert!(p.ready(), "{n}");
        p.w.advance_ms(proto::GPU_REGAIN_MS);
    }
    p.w.advance_ms(proto::GPU_LIVES * proto::GPU_REGAIN_MS);
    for n in 1..=proto::GPU_LIVES {
        p.copy_hangs();
        assert!(p.ready(), "{n}");
    }
    let pulses = hw(|h| h.reset.pulses);
    p.copy_hangs();
    assert_eq!((p.ready(), hw(|h| (h.root, h.reset.pulses))), (false, (EMPTY, pulses)));
    p.w.advance_ms(3_600_000);
    p.w.front(Some(p.other));
    let fd = p.w.app(p.other).open("/dev/violet/gpu", 2).unwrap();
    let at = p.w.app(p.other).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let g = Player { app: p.other, fd, at, client: 0, target: 0 };
    p.put(g, at, &[SIDE, SIDE, 0, 0]);
    assert_eq!(p.ioctl(g, CREATE_TARGET, at), ENODEV);
    assert!(!p.ready());
}

/// 600 good draws between two failures start the count again, in no time.
#[test]
fn good_draws_give_every_recovery_back() {
    for (between, all) in [(600, true), (400, false)] {
        let mut p = Phone::new();
        let start = clock::now_ns();
        for _ in 0..2 * proto::GPU_LIVES {
            p.copy_hangs();
            let g = &mut p.s.borrow_mut().gpu;
            g.next_seqno += between;
            dram_w32(FENCE_TS_PA, g.next_seqno);
        }
        assert!(clock::now_ns() - start < proto::GPU_REGAIN_MS * MS, "time is not what gave them back");
        assert_eq!(p.ready(), all, "{between}");
    }
}

/// The app dies, its draw does not fail: not a failure of the GPU's. Nothing
/// is reset, nothing is counted, however often.
#[test]
fn an_app_that_crashes_while_it_draws_costs_nobody_anything() {
    let mut p = Phone::new();
    for n in 0..20 {
        let app = p.game.app;
        p.draw();
        p.w.rt.end(app, 139);
        p.after(50 * MS);
        assert_eq!((p.ready(), p.s.borrow().gpu.resets, p.s.borrow().gpu.mesh.owner), (true, 0, 0), "{n}");
        p.w.front(Some(p.other));
        p.reopen(p.other);
        p.draws(PIXEL + n);
        p.w.app(p.other).close(p.game.fd);
        p.after(5 * MS);
        let app = p.w.open_app("game");
        p.w.front(Some(app));
        p.reopen(app); // (never refused)
    }
}

/// Whose failure it is. A copy of the system's, or a fault between two jobs,
/// is nobody's, though the game's next call is the one told of it. A job the
/// game sends any other way than a mesh draw is the game's.
#[test]
fn only_its_own_jobs_count_against_an_app() {
    let mut p = Phone::new();
    let app = p.game.app;
    let blit = Message::new(proto::OP_BLIT_2D, 0, proto::BLIT_SCANOUT).with_arg(64);
    for n in 0..6 {
        if n % 2 == 0 {
            hw(|h| h.trouble.hang = true);
            assert_ne!(p.s.borrow_mut().call(DISPLAY, blit).op, OK);
            assert_eq!(p.s.borrow().gpu.resets, n + 1);
            p.s.borrow_mut().calls.clear(); // (a copy that failed is BUSY to Display)
        } else {
            hw(|h| h.trouble.fault = true);
        }
        assert_eq!(p.ioctl(p.game, DRAW, p.game.at), ENODEV);
        p.after(5 * MS);
        p.reopen(app); // (never refused)
        p.draws(PIXEL);
        p.s.borrow_mut().gpu.next_seqno += 600;
        let seq = p.s.borrow().gpu.next_seqno;
        dram_w32(FENCE_TS_PA, seq);
    }
    // Its own, however sent: an answer names the client once.
    let client = p.game.client;
    let mut s = p.s.borrow_mut();
    #[cfg(fogona_gpu_governor)]
    Gpu::wake(); // (straight to the GPU, not in a turn)
    s.gpu.recovery.serving = client;
    let _ = s.gpu.stop_play();
    s.gpu.recovery.serving = 0;
    assert_eq!((s.gpu.take_blamed(), s.gpu.take_blamed()), (client, 0));
}

/// Half a picture is in a screen surface when the draw fails.
#[test]
fn a_failed_picture_is_never_shown_and_home_and_the_next_game_go_on() {
    for (what, break_it) in FAILURES {
        let mut g = Game::running();
        let bands = [0, 1, 2].map(|s| row(s, 10).to_vec());
        let shows = screen(|s| s.shown.len()).unwrap();
        let thread = g.submit();
        hw(|h| h.draw_rows(0..900));
        break_it(&mut g.p);
        assert_eq!(g.p.wait_for(thread).1, ENODEV, "{what}");
        assert!(g.p.ready(), "{what}");
        g.assert_cut();
        assert_eq!(screen(|s| s.shown.len()).unwrap(), shows, "{what}: the half picture");
        assert!([0, 1, 2].map(|s| row(s, 10).to_vec()) == bands, "{what}: the status band");
        // Home takes over, in every surface in turn.
        for n in 0..4 {
            g.system_draws(100, 110, 7 + n);
            let front = screen(|s| s.front.unwrap()).unwrap();
            assert!(row(front, 105).iter().all(|&p| p == 7 + n), "{what}");
        }
        g.p.after(5 * MS);
        assert_eq!(g.p.s.borrow().gpu.mesh.owner, 0, "{what}");
        assert!(gpu::picture_for_test().is_none());
        g.p.s.borrow_mut().gpu.mend();
        assert!(g.p.ready());
    }
}

/// A copy for Display hangs. The game's client is lost with the generation,
/// and the next copy works.
#[test]
fn a_copy_that_hangs_brings_the_gpu_back_too() {
    let mut p = Phone::new();
    let old = p.game;
    hw(|h| h.trouble.hang = true);
    let blit = Message::new(proto::OP_BLIT_2D, 0, proto::BLIT_SCANOUT).with_arg(64);
    assert_ne!(p.s.borrow_mut().call(DISPLAY, blit).op, OK);
    assert!(p.ready());
    p.s.borrow_mut().calls.clear();
    assert_eq!(p.s.borrow_mut().call(DISPLAY, blit).op, OK);
    assert_eq!(p.ioctl(old, DRAW, old.at), ENODEV);
    p.after(5 * MS);
    p.reopen(old.app);
    p.draws(PIXEL);
}

/// A fault that nobody's job reported must not leave every call at BUSY.
#[test]
fn a_fault_between_jobs_is_mended_before_the_next_call() {
    let mut p = Phone::new();
    let old = p.game;
    hw(|h| h.trouble.fault = true);
    assert_eq!(p.ioctl(old, DRAW, old.at), ENODEV);
    assert!(p.ready() && !hw(|h| h.trouble.fault));
    p.after(5 * MS);
    p.reopen(old.app);
    p.draws(PIXEL);
}

/// From the top step the clock goes down before the reset, and the next game
/// earns it again.
#[cfg(fogona_gpu_governor)]
#[test]
fn the_reset_is_at_the_base_clock_and_the_next_game_earns_its_own() {
    let mut p = Phone::new();
    hw(|h| h.work = Some((4_000, 20_000)));
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    allow(2);
    p.fail(FAILURES[0].1);
    assert!(p.ready());
    p.poke();
    assert_eq!(steps(), (0, 0));
    p.after(5 * MS);
    p.reopen(p.game.app);
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
}

/// What a test image does to a phone (gpu_fault.rs): once per request.
#[cfg(gpu_fault_test)]
#[test]
fn a_draw_fails_as_asked_from_the_cable_and_only_that_one() {
    use super::super::gpu_fault::*;
    let ask = |serial: u32, mode: u32, delay: u32| hw(|h| h.asked = serial << 16 | mode << 12 | delay);
    let mut p = Phone::new();
    let app = p.game.app;
    let sent = |packet| hw(|h| h.kicked.last().unwrap().contains(&packet));
    for (serial, delay) in [(1, 5), (2, 35), (3, 120)] {
        p.draws(PIXEL);
        ask(serial, CUT, delay);
        let start = clock::now_ns();
        p.fail(|_| {});
        assert!(p.ready() && clock::now_ns() - start < (u64::from(delay) / 10 + 40) * MS);
        p.w.rt.end(app, 0);
        p.w.advance_ms(proto::APP_REGAIN_MS); // (or the third is its last for a minute)
        p.after(5 * MS);
        p.game.app = p.w.open_app("game");
        p.reopen(p.game.app);
        p.draws(PIXEL);
        p.draws(PIXEL);
    }
    for (serial, mode, packet) in [(4, HANG, 0x3c), (5, HANG_LATE, 0x3c), (6, FAULT, 0x3d), (7, BAD_PACKET, 0x7e)] {
        ask(serial, mode, 0);
        p.draws(PIXEL); // (this hardware does not read them)
        assert!(sent(pm4_pkt7(packet, [6, 3, 0][[0x3c, 0x3d, 0x7e].iter().position(|&x| x == packet).unwrap()])));
        p.draws(PIXEL);
        assert!(!sent(pm4_pkt7(packet, 6)) && !sent(pm4_pkt7(packet, 3)) && !sent(pm4_pkt7(packet, 0)));
    }
    ask(8, NO_PROOF, 20);
    p.fail(|_| {});
    assert!(!p.ready() && hw(|h| h.reset.pulses == 4 && h.root == EMPTY));
}

// ---- full GPU service crash + warm-restart lifecycle tests ----

impl Service {
    /// Simulate an EL0 crash of `services/gpu` followed by supervisor warm
    /// restart (`supervisor.c:gpu_warm_restart`, `services/gpu/process.rs:run`):
    /// static `GPU` is reset to `uninit_const()` while process-global monotonic
    /// `GENERATION` survives, `init_after_fault()` quiesces/isolates/recovers
    /// hardware and signals `GPU_SLOT_OPEN_WAKE`, and `Turns::new()` starts
    /// unbound (`incarnation = 0`).
    pub(super) fn crash_and_warm_restart(&mut self) {
        let gen = self.gpu.generation;
        self.gpu = Gpu::uninit_const();
        self.gpu.generation = gen;
        self.turns = process::Turns::new();
        self.signals = self.gpu.signals; // only a signal of the new start counts
        #[cfg(fogona_gpu_governor)]
        Gpu::wake();
        self.gpu.init_after_fault();
        if self.gpu.signals != self.signals {
            self.signals = self.gpu.signals;
            self.badge |= !self.lose_badges;
        }
    }
}

/// The program's own tables (PRIVATE in gpu_mesh.rs).
fn private_tables() -> Vec<u32> {
    (0..0x3000).step_by(4).map(|at| word(0xf330_0000 + at)).collect()
}

#[test]
fn service_crash_mid_async_direct_scanout_recovers_and_does_not_bar_game() {
    let mut g = Game::running();
    let app = g.p.game.app;
    let bands = [0, 1, 2].map(|s| row(s, 10).to_vec());
    let shows = screen(|s| s.shown.len()).unwrap();

    // Crash the service 3 times mid-draw on the SAME app: game is never barred
    // (blamed == 0), half-drawn surface is never shown, private tables are wiped.
    for round in 0..3 {
        let thread = if round == 0 {
            let t = g.submit();
            hw(|h| h.draw_rows(0..900));
            t
        } else {
            g.p.draw()
        };
        assert!(private_tables().iter().any(|&w| w != 0), "round {round}: the draw's tables are in use");
        // Service crashes mid-flight while GPU is active on MESH_ROOT.
        g.p.s.borrow_mut().crash_and_warm_restart();
        assert!(g.p.ready(), "round {round}: GPU recovered after service crash");
        assert!(g.p.s.borrow().badge, "round {round}: GPU_SLOT_OPEN_WAKE signaled");
        // Stale private SMMU tables were wiped after proof.
        assert!(private_tables().iter().all(|&w| w == 0), "round {round}: MESH_ROOT tables wiped");

        assert_eq!(g.p.wait_for(thread).1, ENODEV, "round {round}");
        if round == 0 {
            assert_eq!(screen(|s| s.shown.len()).unwrap(), shows, "half picture never shown");
            assert!([0, 1, 2].map(|s| row(s, 10).to_vec()) == bands, "status band intact");
            // Home can draw cleanly over all surfaces.
            for n in 0..3 {
                g.system_draws(100, 110, 11 + n);
                let front = screen(|s| s.front.unwrap()).unwrap();
                assert!(row(front, 105).iter().all(|&p| p == 11 + n));
            }
        }
        g.p.after(5 * MS);
        assert!(gpu::picture_for_test().is_none(), "round {round}: picture released");

        // Same game is NOT barred and reopens + draws cleanly under a fresh incarnation.
        hw(|h| h.draws = None);
        g.p.reopen(app);
        g.p.draws(PIXEL + round);
    }
}

#[test]
fn service_crash_between_synchronous_calls_recovers_and_rebinds() {
    let mut g = Game::running();
    let app = g.p.game.app;
    let old = g.p.game;

    // 1. Finish a direct-scanout draw so a Stage::Drawn picture is held,
    //    then crash and warm-restart the GPU service before the next sync call.
    let thread = g.submit();
    assert_eq!(g.p.wait_for(thread).1, 0);
    assert!(gpu::picture_for_test().is_some(), "Stage::Drawn picture held before crash");

    g.p.s.borrow_mut().crash_and_warm_restart();
    assert!(g.p.ready());

    // The next synchronous OPEN_RT call sees the restarted unbound service
    // (OFFLINE, stamp 0,0), invalidates without blaming, and immediately
    // releases the held Stage::Drawn direct-scanout surface.
    assert_eq!(g.p.ioctl(old, DRAW, old.at), ENODEV);
    assert!(gpu::picture_for_test().is_none(), "Stage::Drawn surface released immediately on backend loss");

    // Reopen and draw cleanly under a fresh incarnation nonce.
    g.p.after(5 * MS);
    hw(|h| h.draws = None);
    g.p.reopen(app);
    g.p.draws(PIXEL);

    // 2. Crash before a DISPLAY blit: the next one succeeds once restarted. (A
    //    caller that waits gets OFFLINE: tools/test_gpu_service.py.)
    g.p.s.borrow_mut().crash_and_warm_restart();
    assert!(g.p.ready());
    let blit = Message::new(proto::OP_BLIT_2D, 0, proto::BLIT_SCANOUT).with_arg(64);
    assert_eq!(g.p.s.borrow_mut().call(DISPLAY, blit).op, OK);
}

#[test]
fn service_crash_with_unproven_recovery_stays_offline_and_cuts_direct_surface() {
    // Case A: GPU refuses to halt while drawing directly into a screen surface on MESH_ROOT.
    {
        let mut g = Game::running();
        let thread = g.submit();
        hw(|h| {
            h.draw_rows(0..400);
            h.trouble.hang = true;
            h.trouble.halt_stuck = true;
        });
        g.p.s.borrow_mut().crash_and_warm_restart();
        assert!(!g.p.ready(), "unproven halt must leave GPU offline");
        // Even though Gpu::uninit_const() zeroed mesh.surface, mesh_cut() unlinked
        // MESH_ROOT surface PTEs and invalidated MESH_ROOT TLB.
        g.assert_cut();
        assert_eq!(g.p.wait_for(thread).1, ENODEV);
        // Subsequent calls fail cleanly with OFFLINE / ENODEV (no deadlock).
        let blit = Message::new(proto::OP_BLIT_2D, 0, proto::BLIT_SCANOUT).with_arg(64);
        assert_eq!(g.p.s.borrow_mut().call(DISPLAY, blit).op, OFFLINE);
    }

    // Case B: GPU refuses to halt on a signed mesh draw — failed draw memory stays untouched.
    {
        let mut p = Phone::new();
        p.data(p.game, VERTICES, &[9; 0x80]);
        let thread = p.draw();
        hw(|h| {
            h.trouble.hang = true;
            h.trouble.halt_stuck = true;
        });
        let tables = private_tables();
        assert!(tables.iter().any(|&w| w != 0));
        p.s.borrow_mut().crash_and_warm_restart();
        assert!(!p.ready(), "unproven halt must leave GPU offline");
        assert!(private_tables() == tables, "a GPU that may still run keeps its tables");
        assert_eq!(word(VERTICES), 0x0909_0909, "failed draw memory untouched");
        assert_eq!(p.wait_for(thread).1, ENODEV);
    }

    // Case B: GPU halts and resets, but 16x16 A2D proof draws wrong pixels.
    {
        let mut p = Phone::new();
        p.data(p.game, VERTICES, &[5; 0x80]);
        let thread = p.draw();
        hw(|h| {
            h.trouble.hang = true;
            h.trouble.proof_wrong = true;
        });
        p.s.borrow_mut().crash_and_warm_restart();
        assert!(!p.ready(), "failed proof must leave GPU offline");
        assert_eq!(hw(|h| h.root), EMPTY, "isolated to EMPTY_ROOT");
        assert_eq!(word(VERTICES), 0x0505_0505, "failed draw memory untouched");
        assert_eq!(p.wait_for(thread).1, ENODEV);
    }
}

#[cfg(fogona_gpu_governor)]
#[test]
fn service_crash_at_top_clock_settles_to_base_and_reearns_step() {
    let mut p = Phone::new();
    hw(|h| h.work = Some((4_000, 20_000)));
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
    allow(2);

    let thread = p.draw();
    // Hardware asserts h.clocks.khz() <= 320_000 at RBBM_SW_RESET_CMD.
    p.s.borrow_mut().crash_and_warm_restart();
    assert!(p.ready());
    assert_eq!(steps(), (0, 0));
    assert_eq!(p.wait_for(thread).1, ENODEV);
    p.after(5 * MS);
    p.reopen(p.game.app);
    p.frames(40, 2);
    assert_eq!(steps(), (2, 2));
}

#[test]
fn service_crash_with_exhausted_generation_or_missing_handoff_fails_closed() {
    // Missing handoff magic: fails closed without touching hardware.
    {
        let p = Phone::new();
        dram_w32(HANDOFF_PA, 0);
        p.s.borrow_mut().crash_and_warm_restart();
        assert!(!p.ready());
    }
    // Exhausted generation (0 after advance): still halts and isolates GPU to EMPTY_ROOT,
    // then holds offline without reviving.
    {
        let mut p = Phone::new();
        let thread = p.draw();
        {
            let mut s = p.s.borrow_mut();
            s.gpu = Gpu::uninit_const();
            s.gpu.generation = u32::MAX; // wrapping/saturating to 0 in invalidate_lifetime -> test 0 directly
            s.gpu.generation = 0;
            // Call recover() path with generation == 0 via init_after_fault-equivalent check:
            // On target, gpu_lifetime::advance() returns None leaving generation == 0.
            s.gpu.ready = false;
            assert!(!s.gpu.recover());
            s.gpu.clear_private_state(false);
        }
        assert!(!p.ready());
        assert_eq!(hw(|h| (h.root, h.reset.pulses)), (EMPTY, 0), "halted and isolated without reset");
        let _ = thread;
    }
}

/// A picture is held (drawn, not shown) and the next draw goes over it. That
/// draw fails at the kick and the GPU never says that it stopped.
#[test]
fn a_held_surface_is_lost_when_the_draw_over_it_ends_with_a_running_gpu() {
    for exit in [true, false] {
        let mut g = Game::running();
        let t = g.submit();
        assert_eq!(g.p.wait_for(t).1, 0);
        let held = gpu::picture_for_test().expect("held").surface;
        if exit {
            // The service itself faults after the kick, in the same call.
            hw(|h| h.trouble.halt_stuck = true);
            CRASH.with(|c| c.set((proto::OP_VK_PLAY, true)));
        } else {
            hw(|h| (h.trouble.fault_at_kick, h.trouble.halt_stuck) = (true, true));
        }
        let kicks = hw(|h| h.kicks.len());
        let at = g.p.game.at;
        assert_eq!(g.p.ioctl(g.p.game, DRAW, at), ENODEV);
        assert_eq!(hw(|h| h.kicks.len()), kicks + 1, "the GPU had begun");
        assert!(!g.p.ready());
        assert!(gpu::picture_for_test().is_none());
        for n in 0..4 {
            let back = screen(|s| { s.free(); s.flip.back }).unwrap();
            assert_ne!(back, held, "exit {exit}, round {n}: the runtime reuses the surface a GPU that never stopped was drawing into");
            g.system_draws(100, 110, 7 + n);
        }
    }
}

/// Crash in, before or after, each call of a whole life of a game. Whatever it
/// was, the next life works, nothing is left behind, nobody is barred.
#[test]
fn the_service_may_end_in_any_call_of_a_game() {
    for after in [false, true] {
        for op in [proto::OP_3D_CREATE_TARGET, proto::OP_VK_MESH_DATA, proto::OP_VK_LOAD_PROGRAM, proto::OP_VK_PLAY,
                   proto::OP_VK_POLL, proto::OP_3D_DESTROY_CLIENT, proto::OP_GET_PARAM] {
            let mut p = Phone::new();
            let app = p.game.app;
            p.w.app(app).close(p.game.fd);
            p.after(5 * MS);
            if op == proto::OP_GET_PARAM { p.s.borrow_mut().crash_and_warm_restart(); } // (so that it binds again)
            CRASH.with(|c| c.set((op, after)));
            for _ in 0..3 {
                // A life by hand; anything may fail.
                let fd = p.w.app(app).open("/dev/violet/gpu", 2).unwrap();
                let at = p.w.app(app).mmap(0, 0x9_0000, 3, 0x22, -1).unwrap();
                let mut g = Player { app, fd, at, client: 0, target: 0 };
                p.put(g, at, &[SIDE, SIDE, 0, 0]);
                if p.ioctl(g, CREATE_TARGET, at) == 0 {
                    g.target = p.words(g, at + 12, 1)[0];
                    let mesh = signed_mesh();
                    p.data(g, 0, &mesh);
                    p.w.app(app).write_mem(at + 0x1_0000, &[&mesh[..8], &(mesh.len() as u64).to_le_bytes()[..]].concat());
                    p.put(g, at + 256, &[g.target, 16, at + 0x1_0000, 0]);
                    p.ioctl(g, LOAD, at + 256);
                    p.put(g, at, &[g.target, 6]);
                    p.ioctl(g, DRAW, at);
                    p.after(50 * MS);
                }
                p.w.app(app).close(fd);
                p.after(5 * MS);
            }
            assert_eq!(CRASH.with(|c| c.get().0), 0, "{op:#x} {after}: it did crash");
            assert!(p.ready());
            p.reopen(app);
            p.draws(PIXEL);
            let s = p.s.borrow();
            assert_eq!(s.gpu.clients.iter().filter(|c| **c != 0).count(), 1, "{op:#x} {after}");
            assert_eq!(s.gpu.mesh.owner, p.game.client, "{op:#x} {after}");
            assert_eq!(gpu::has_failed("game"), op == proto::OP_VK_PLAY, "a draw it was serving counts once");
        }
    }
}

/// A game whose every draw takes the service down does not use up the restarts.
#[test]
fn a_game_whose_draws_end_the_service_is_barred() {
    let mut p = Phone::new();
    let app = p.game.app;
    let start = clock::now_ns();
    let mut exits = 0;
    while exits < 9 {
        CRASH.with(|c| c.set((proto::OP_VK_PLAY, true)));
        let at = p.game.at;
        assert_eq!(p.ioctl(p.game, DRAW, at), ENODEV);
        exits += 1;
        p.after(5 * MS);
        if p.w.app(app).open("/dev/violet/gpu", 2).is_err() { break }
        p.reopen(app);
    }
    let ms = (clock::now_ns() - start) / MS;
    assert!(exits <= 3, "{exits} exits in {ms} ms by one app that never closed; has_failed {}", gpu::has_failed("game"));
}

/// Controlled failure, then an exit before the runtime heard of the first.
#[test]
fn an_exit_after_an_untold_failure_bars_nobody() {
    let mut p = Phone::new();
    let (app, old) = (p.game.app, p.game);
    for _ in 0..3 {
        let t = p.draw();
        hw(|h| h.trouble.hang = true);
        p.s.borrow_mut().run(clock::now_ns() + 300 * MS); // failed, not told
        p.s.borrow_mut().crash_and_warm_restart();
        assert_eq!(p.wait_for(t).1, ENODEV);
        p.after(5 * MS);
        p.reopen(app);
        p.draws(PIXEL);
    }
    assert!(!gpu::has_failed("game"));
    assert_eq!(p.ioctl(old, DRAW, old.at), ENODEV);
}

/// A request from the cable that was used before the service ended is not used again.
#[cfg(gpu_fault_test)]
#[test]
fn a_consumed_cable_request_is_not_repeated_after_a_service_restart() {
    use super::super::gpu_fault::*;
    let mut p = Phone::new();
    let app = p.game.app;
    hw(|h| h.asked = 1 << 16 | CUT << 12 | 5);
    p.fail(|_| {});
    assert!(p.ready());
    p.after(5 * MS);
    p.reopen(app);
    p.draws(PIXEL); // consumed: the same service does not repeat it
    p.s.borrow_mut().crash_and_warm_restart();
    assert!(p.ready());
    assert_eq!(p.ioctl(p.game, DRAW, p.game.at), ENODEV);
    p.after(5 * MS);
    // Another app, so that nothing of the first one's bookkeeping matters.
    p.w.front(Some(p.other));
    p.reopen(p.other);
    let thread = p.draw();
    assert_eq!(p.wait_for(thread).1, 0, "no new request was made, yet the draw was failed");
}
/// Run until the service ends by itself: the address it faulted at.
#[cfg(gpu_fault_test)]
fn exit_of(what: impl FnOnce()) -> u32 {
    let e = std::panic::catch_unwind(std::panic::AssertUnwindSafe(what)).expect_err("the service ends");
    *e.downcast::<u32>().expect("by the fault asked for")
}
#[cfg(gpu_fault_test)]
#[test]
fn the_service_ends_as_asked_from_the_cable_and_only_then() {
    use super::super::gpu_fault::*;
    let ask = |serial: u32, mode: u32, delay: u32| hw(|h| h.asked = serial << 16 | mode << 12 | delay);
    for (n, (mode, faults)) in [(EXIT_WAITING, 1), (EXIT_FLYING, 1), (EXIT_RECOVERING, 2), (EXIT_ALWAYS, 4)].into_iter().enumerate() {
        exits().store(0, std::sync::atomic::Ordering::Relaxed);
        let mut p = Phone::new();
        p.draws(PIXEL);
        ask(n as u32 + 1, mode, 20);
        let (client, target) = (p.game.client, p.game.target);
        // The service's own half: the submit, then its timer.
        let first = exit_of(|| {
            let mut s = p.s.borrow_mut();
            s.gpu.mesh_submit(client, target).unwrap();
            assert_eq!(mode, EXIT_FLYING);
            loop {
                let badge = s.gpu.flight_wait();
                s.gpu.flight_step(badge);
                assert!(s.gpu.flight.is_some(), "it is still drawing");
            }
        });
        assert_eq!(first, 0x7f50_0000 | mode << 12 | 1 << 4);
        for nth in 2..=faults {
            let again = exit_of(|| p.s.borrow_mut().crash_and_warm_restart());
            assert_eq!(again, 0x7f50_0000 | EXIT_RECOVERING << 12 | nth << 4);
            assert!(hw(|h| h.reset.halted), "with the GPU halted");
        }
        if mode == EXIT_ALWAYS { continue; } // the supervisor wires the system anew here
        p.s.borrow_mut().crash_and_warm_restart();
        assert!(p.ready());
        assert_eq!(p.ioctl(p.game, DRAW, p.game.at), ENODEV);
        p.after(5 * MS);
        p.reopen(p.game.app);
        p.draws(PIXEL + 1); // the request is not repeated
        p.draws(PIXEL + 2);
    }
}

/// The supervisor's half, which only a phone runs: the GPU's own thread, stack
/// and limit, and before a fault wires the whole system anew.
#[test]
fn the_supervisor_starts_the_gpu_service_again_within_its_own_limit() {
    let c = include_str!("../../../system/supervisor/supervisor.c");
    let body = c.split_once("static bool gpu_warm_restart(void) {").expect("gpu_warm_restart").1.split_once("\n}").unwrap().0;
    for part in ["!procs[GPU].task.thread", "!open_warm_allowed(&gpu_warm, ticks64(), (unsigned long long)OPEN_WARM_QUIET_MS * ticks_per_ms)",
                 "return false;", ".pc = BASE, .sp = stack_top(GPU), .VM_ARG0 = GPU}", "seL4_TCB_WriteRegisters(procs[GPU].task.thread, 1, 0,"] {
        assert!(body.contains(part), "gpu_warm_restart lacks {part}");
    }
    let dispatch = c.find("if (badge == 16 + GPU && gpu_warm_restart()) continue;").expect("a GPU fault is not dispatched");
    let last = c.find("last_fault[0] = (unsigned)badge - 16;").unwrap();
    assert!(last < dispatch && dispatch - last < 3000, "the fault is recorded first, then only the GPU starts again");
}

/// Each draw of a game ends the whole service, at every start of the game. That
/// costs the game its own failures (`APP_LIVES`), over its starts as within one,
/// and nobody else anything. It keeps the supervisor's limit in a row
/// (open_recover.h) out of reach, but not the one for a whole boot.
#[test]
fn a_game_whose_draws_end_the_service_at_every_start_costs_only_itself() {
    let header = include_str!("../../../system/supervisor/open_recover.h");
    assert!(header.contains("OPEN_WARM_LIMIT = 3, OPEN_WARM_QUIET_MS = 10000, OPEN_WARM_TOTAL = 8"));
    let mut p = Phone::new();
    p.w.rt.end(p.game.app, 0);
    p.w.rt.end(p.other, 0);
    p.after(5 * MS);
    let (mut exits, mut last, mut row) = (vec![], None, 0);
    for second in 0..240u64 {
        let app = p.w.open_app("game");
        if let Ok(fd) = p.w.app(app).open("/dev/violet/gpu", 2) {
            p.w.app(app).close(fd);
            p.reopen(app);
            CRASH.with(|c| c.set((proto::OP_VK_PLAY, true)));
            let g = p.game;
            assert_eq!(p.ioctl(g, DRAW, g.at), ENODEV);
            assert_eq!(CRASH.with(|c| c.get().0), 0, "the service ended");
            let now = clock::now_ns();
            row = if last.is_some_and(|l| now - l <= 10_000 * MS) { row + 1 } else { 1 };
            assert!(row <= 3, "a fourth in a row at {second} s: the whole system would be wired anew");
            last = Some(now);
            exits.push(second);
        }
        p.w.rt.end(app, 0);
        p.after(5 * MS);
        // The other game: before, between and after.
        let other = p.w.open_app("other");
        p.reopen(other);
        p.draws(PIXEL + second as u32);
        assert!(!gpu::has_failed("other"));
        p.w.rt.end(other, 0);
        p.after(1_000 * MS);
        assert!(p.ready(), "{second}");
    }
    // Three at once, then one a minute: 8 in a boot after five minutes or more.
    assert_eq!(exits.iter().filter(|s| **s < 30).count(), 3, "{exits:?}");
    assert!((5..=7).contains(&exits.len()), "{exits:?}");
}

/// Failed draws and ended services are one account: of an app that has both,
/// each counts once.
#[test]
fn a_failed_draw_and_an_ended_service_count_once_each_against_one_app() {
    for order in [[true, false, false], [false, true, false], [false, false, true], [true, true, false]] {
        let mut p = Phone::new();
        let mut app = p.game.app;
        for (n, ends) in order.into_iter().enumerate() {
            if ends {
                CRASH.with(|c| c.set((proto::OP_VK_PLAY, true)));
                let g = p.game;
                assert_eq!(p.ioctl(g, DRAW, g.at), ENODEV);
            } else {
                p.fail(FAILURES[0].1);
            }
            assert!(p.ready());
            p.w.rt.end(app, 0);
            p.after(5 * MS);
            app = p.w.open_app("game");
            let open = p.w.app(app).open("/dev/violet/gpu", 2);
            assert_eq!(open.is_ok(), n < 2, "{order:?}, after {}", n + 1);
            if let Ok(fd) = open {
                p.w.app(app).close(fd);
                p.reopen(app);
            }
        }
        p.w.front(Some(p.other));
        p.reopen(p.other);
        p.draws(PIXEL);
    }
}

/// The service's own count starts anew with it. A GPU that was turned off after
/// too many failures may then come back, but only by the same proof as always.
#[test]
fn a_new_service_brings_a_gpu_that_was_turned_off_back_only_with_proof() {
    for proof in [true, false] {
        let mut p = Phone::new();
        for _ in 0..=proto::GPU_LIVES { p.copy_hangs(); }
        assert!(!p.ready() && hw(|h| h.root) == EMPTY);
        hw(|h| h.trouble.proof_wrong = !proof);
        p.s.borrow_mut().crash_and_warm_restart();
        assert_eq!(p.ready(), proof);
        if !proof {
            assert_eq!(hw(|h| h.root), EMPTY);
            continue;
        }
        p.w.front(Some(p.other));
        p.reopen(p.other);
        p.draws(PIXEL);
    }
}
