//! A game is started again while a process of its last run is still there.
//!
//! `fork` gives the helper its parent's owner, as on the phone. What it runs
//! after an execve is set by hand (`helper`): the host has no execve.
use super::*;

impl Phone {
    /// A process the game started that outlives it: it runs another program,
    /// so a tap on the game's icon does not find it (fs.rs `started_from`).
    fn helper(&mut self) -> usize {
        let i = self.w.fork(self.game.app);
        self.w.rt.apps[i].as_mut().unwrap().path = "/bin/python3".into();
        i
    }
    fn hang(&mut self) {
        let thread = self.draw();
        hw(|h| h.trouble.hang = true);
        assert_eq!(self.wait_for(thread).1, ENODEV);
        self.after(5 * MS);
    }
    fn bar(&mut self) {
        let app = self.game.app;
        self.hang();
        self.w.app(app).close(self.game.fd);
        self.game = self.player(app, &signed_mesh(), 0);
        self.hang();
        assert_eq!(self.opens(app), Err(EBUSY));
    }
    fn opens(&mut self, app: usize) -> Result<(), i32> {
        let fd = self.w.app(app).open("/dev/violet/gpu", 2)?;
        self.w.app(app).close(fd);
        Ok(())
    }
    fn plays(&mut self, app: usize) {
        self.w.front(Some(app));
        self.game = self.player(app, &signed_mesh(), 0);
        self.shows();
    }
    fn shows(&mut self) {
        self.paint(PIXEL);
        let thread = self.draw();
        assert_eq!((self.wait_for(thread).1, self.answer().1), (0, PIXEL));
    }
    /// A structured pass by descriptor `fd` of `app` that never ends.
    fn pass_hangs(&mut self, app: usize, fd: i32, at: u32) -> bool {
        let mut g = Player { app, fd, at, client: 0, target: 0 };
        self.put(g, at, &[SIDE, SIDE, 0, 0]);
        if self.ioctl(g, CREATE_TARGET, at) != 0 { return false }
        g.target = self.words(g, at + 12, 1)[0];
        self.put(g, at + 512, &[proto::PASS_MAGIC, 1, 0, 0, 0, 0, 0, 0]);
        self.put(g, at, &[g.target, 32, 0, 0, 0, 0, at + 512, 0]);
        let before = self.resets();
        hw(|h| h.trouble.hang = true);
        assert_ne!(self.ioctl(g, ioc(3, 0x86, 32), at), 0);
        hw(|h| h.trouble.hang = false);
        self.after(5 * MS);
        self.resets() > before
    }
    fn resets(&self) -> u32 { self.s.borrow().gpu.resets }
}

#[test]
fn a_game_a_person_starts_again_draws_although_its_helper_is_still_there() {
    let mut p = Phone::new();
    let other = p.other;
    let mut helpers = vec![p.helper()];
    for round in 1..=3 {
        p.bar();
        p.w.rt.end(p.game.app, 0);
        p.after(5 * MS);
        // The helper is frozen in the background, and never ends by itself.
        p.w.front(None);
        p.w.advance_ms(120_000);
        for &h in &helpers {
            assert_eq!(p.w.state(h), crate::open::lifecycle::State::Frozen);
        }
        let game = p.w.open_app("game");
        assert_eq!(p.opens(game), Ok(()), "round {round}");
        p.plays(game);
        assert_eq!(p.resets(), 2 * round, "two for each start, no more");
        // Another game is none the worse for it.
        p.w.app(game).close(p.game.fd);
        p.after(5 * MS);
        p.plays(other);
        p.w.app(other).close(p.game.fd);
        p.after(5 * MS);
        p.plays(game);
        helpers.push(p.helper());
    }
}

/// A tap on Home is `open` by Home. Settings and the Agent may, too. And an
/// `open` waits for the first picture of its movement: its caller may be gone.
#[test]
fn home_starts_it_for_the_person() {
    let mut p = Phone::new();
    let home = p.w.rt.home.unwrap();
    p.helper();
    p.bar();
    p.w.rt.end(p.game.app, 0);
    p.w.advance_ms(proto::APP_REGAIN_MS); // (its own three)
    let again = p.w.start("/apps/game", Some(home)).unwrap();
    assert_eq!(p.opens(again), Ok(()));
    p.after(5 * MS);
    p.w.front(Some(again));
    p.game = p.player(again, &signed_mesh(), 0);
    p.bar();
    let gone = p.w.start("/apps/other", None).unwrap();
    p.w.rt.end(gone, 0);
    assert!(!p.w.running(gone) && gone != again);
    p.w.rt.gpu_started(again, Some(gone));
    assert_eq!(p.opens(again), Err(EBUSY), "by nobody");
}

/// The app in front may start programs too, and an app may start itself.
#[test]
fn only_a_person_gives_a_clean_slate() {
    let mut p = Phone::new();
    let (game, other) = (p.game.app, p.other);
    let helper = p.helper();
    p.bar();
    let again = p.w.start("/apps/game", Some(game)).unwrap();
    assert_eq!(p.opens(again), Err(EBUSY), "by itself");
    p.w.rt.end(again, 0);
    p.w.rt.end(game, 0);
    let again = p.w.start("/apps/game", Some(helper)).unwrap();
    assert_eq!(p.opens(again), Err(EBUSY), "by its helper");
    p.w.rt.end(again, 0);
    // The phone's `launch` names the owner by the program's folder whoever
    // asked. The host's is also its execve, which keeps the caller's.
    let again = p.w.start("/apps/game", Some(other)).unwrap();
    p.w.rt.apps[again].as_mut().unwrap().owner = "game".into();
    p.w.rt.gpu_started(again, Some(other));
    assert_eq!(p.opens(again), Err(EBUSY), "by the app in front");
    p.w.rt.end(again, 0);
    // Nor does the start of another app, by a person.
    let more = p.w.start("/apps/other", None).unwrap();
    assert_eq!((p.opens(more), p.opens(helper)), (Ok(()), Err(EBUSY)));
    p.w.rt.end(helper, 0);
    // The last process ended: whoever starts it now.
    let again = p.w.start("/apps/other", Some(other)).unwrap();
    p.w.rt.apps[again].as_mut().unwrap().owner = "game".into();
    assert_eq!(p.opens(again), Ok(()));
}

/// Descriptors the helper opened before stay with the run they are from.
#[test]
fn what_is_left_of_the_last_run_fails_on_its_own_account() {
    let mut p = Phone::new();
    let helper = p.helper();
    p.w.app(p.game.app).close(p.game.fd);
    p.after(5 * MS);
    let at = p.w.app(helper).mmap(0, 4096, 3, 0x22, -1).unwrap();
    let fds: Vec<i32> = (0..6).map(|_| p.w.app(helper).open("/dev/violet/gpu", 2).unwrap()).collect();
    assert!(p.pass_hangs(helper, fds[0], at));
    p.w.rt.end(p.game.app, 0);

    let game = p.w.open_app("game");
    p.plays(game);
    let failed = fds[1..].iter().filter(|&&fd| p.pass_hangs(helper, fd, at)).count();
    assert_eq!(failed, 1, "two of the last run, then all its descriptors are dead");
    assert_eq!(p.opens(game), Ok(()), "none of them the new game's");
    // The new run has its own two, once the app has regained them.
    p.w.advance_ms(proto::APP_REGAIN_MS);
    p.w.app(game).close(p.game.fd);
    p.after(5 * MS);
    p.game = p.player(game, &signed_mesh(), 0);
    p.bar();
    assert_eq!(p.opens(helper), Err(EBUSY), "one app, one count");
    assert_eq!(p.opens(p.other), Ok(()));
    assert_eq!(p.resets(), 4);
}

/// The last run's draw is still on the GPU when the game is started again.
#[test]
fn a_draw_of_the_last_run_that_fails_late_is_not_the_new_ones() {
    for helper in [false, true] {
        let mut p = Phone::new();
        if helper { p.helper(); }
        p.hang();
        let old = p.game.app;
        p.w.app(old).close(p.game.fd);
        p.game = p.player(old, &signed_mesh(), 0);
        p.draw();
        hw(|h| h.trouble.hang = true);
        p.w.rt.end(old, 0);
        let game = p.w.open_app("game");
        p.after(400 * MS);
        assert_eq!(p.resets(), 2);
        p.w.advance_ms(proto::APP_REGAIN_MS);
        p.plays(game);
        p.hang();
        assert_eq!(p.opens(game), Ok(()), "helper {helper}: its first");
    }
}

/// One game that fails at every start, started again and again by a person.
/// Whatever it does, the GPU is there for the others.
#[test]
fn a_game_that_fails_at_every_start_does_not_turn_the_gpu_off_for_others() {
    for helper in [false, true] {
        let mut p = Phone::new();
        let other = p.other;
        p.w.app(p.game.app).close(p.game.fd);
        p.after(5 * MS);
        for start in 1..=12 {
            let game = p.game.app;
            // (It outlives every start, so no last process ever ends.)
            if helper && start == 1 { p.helper(); }
            for _ in 0..2 {
                if p.opens(game).is_err() { break }
                p.w.front(Some(game));
                p.game = p.player(game, &signed_mesh(), 0);
                p.hang();
                assert!(p.s.borrow().gpu.ready, "helper {helper}: off for everybody at start {start}, {} recoveries", p.resets());
                p.w.app(game).close(p.game.fd);
            }
            p.w.rt.end(game, 0);
            p.after(5 * MS);
            p.plays(other);
            p.w.app(other).close(p.game.fd);
            p.after(5 * MS);
            p.game.app = p.w.open_app("game");
        }
    }
}
