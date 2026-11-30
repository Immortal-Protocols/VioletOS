//! The compositor cut-over: an open app's frames reach the screen only
//! through Display (the shipped system/compositor, crate::display), the band
//! and the lock screen are out of the Open Runtime's reach, and the lock
//! screen's touches never reach it. The Open Runtime has no mapping of
//! scanout on the phone (supervisor.c); here it can only call Display, as
//! there. targets/qemu/test_system.py checks the same on the real kernel.
use crate::display::{self, scene::H, trusted::BAND_H, ui};
use crate::kernel::{self, WIDTH};
use crate::protocol::*;
use crate::world::*;

const RED: u32 = 0xffe0_1020;

fn phone() -> World {
    World::boot(Image::new().app("probe", ""))
}
fn set_passcode(w: &mut World, pin: &str) {
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    w.enter(pin);
    w.enter(pin);
    assert_eq!(w.logged("trusted ui: passcode set"), 1, "{}", w.log());
    w.front(None);
}
fn frames() -> u32 {
    display::with(|d, _| d.comp.budget.frames)
}

#[test]
fn an_open_apps_frame_is_composed_by_display_below_the_band() {
    let mut w = phone();
    let probe = w.open_app("probe");
    let before = frames();
    assert_eq!(w.present(probe, RED), OK);
    assert!(frames() > before, "Display composed it");
    // Its rows are shown, and not one of the band's, though it drew there too.
    assert!((BAND_H as usize..H as usize).step_by(97).all(|y| w.screen.pixel(360, y) == RED));
    assert!(display::with(|_, b| b.surface[5] == RED), "the app's pixels are in the surface's band rows");
    assert!(!w.screen.any(0, BAND_H as usize, RED), "they reached the band");
    assert!(w.screen.pixel(700, 2) == ui::BAND_BG || w.screen.pixel(700, 2) == ui::INK);
    // The rows shown were timed against the frame budget and named for the viewer.
    display::with(|d, b| {
        assert!(d.comp.budget.last <= d.comp.budget.budget());
        assert_eq!(b.screen[display::display::PIXELS], 0x5452_4944);
    });
    // Behind Home it is not in front: nothing of it is shown.
    w.front(None);
    assert_eq!(w.present(probe, 0xff00_ff00), INVALID);
    assert!(!w.screen.any(BAND_H as usize, H as usize, 0xff00_ff00));
}

#[test]
fn a_rectangle_is_clipped_to_the_screen_and_never_reaches_system_rows() {
    let mut w = phone();
    w.open_app("probe");
    display::with(|_, b| b.surface.fill(RED));
    let show = |r: [u32; 4]| {
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, r[0] | r[1] << 16);
        m.arg = r[2] | r[3] << 16;
        crate::open::trusted_ui::call(m).op
    };
    // Only band rows: nothing is the app's to show (and nothing is drawn).
    assert_eq!(show([0, 0, WIDTH as u32, BAND_H]), OK);
    assert!(!w.screen.any(0, H as usize, RED));
    // Across the band: only its part below.
    assert_eq!(show([100, 10, 200, BAND_H + 28]), OK);
    let below = BAND_H as usize;
    assert!(w.screen.pixel(150, below) == RED && w.screen.pixel(150, below + 27) == RED && w.screen.pixel(250, below + 18) != RED);
    assert!(!w.screen.any(0, BAND_H as usize, RED));
    // Outside the surface, or upside down: refused whole.
    for r in [[0, 0, WIDTH as u32 + 1, 10], [0, 1590, 10, H + 1], [10, 700, 5, 800]] {
        assert_eq!(show(r), INVALID, "{r:?}");
    }
    assert_ne!(w.screen.pixel(150, 700), RED);
}

#[test]
fn the_lock_screen_is_beyond_the_open_runtimes_reach() {
    let mut w = phone();
    set_passcode(&mut w, "1357");
    let probe = w.open_app("probe");
    // The app on screen may lock the phone (sysui.rs `may`); then it presents.
    assert_eq!(w.app(probe).sys("lock"), "ok");
    w.settle();
    assert!(w.locked());
    let drawn: Vec<u32> = display::with(|_, b| b.screen[..display::display::PIXELS].to_vec());
    assert_eq!(w.present(probe, RED), BUSY, "a present over the lock screen is refused");
    assert!(!w.screen.any(0, H as usize, RED));
    assert!(display::with(|_, b| b.screen[..display::display::PIXELS] == drawn[..]), "the lock screen changed");
    assert_eq!(w.screen.pixel(2, 2), ui::ACCENT);
    // None of the pad's touches, nor any other, is handed to the Open Runtime.
    let calls = kernel::ipc::calls().len();
    for (x, y) in [(140, 870), (360, 870), (580, 1350), (360, 10), (360, 400)] {
        assert_eq!(w.tap(x, y), None, "a touch at {x},{y} on the lock screen reached the Open Runtime");
    }
    // It asked (one SCREEN_TOUCH a report and more), and was given nothing.
    assert!(kernel::ipc::calls()[calls..].iter().any(|(_, m)| m.key == SCREEN_TOUCH));
    w.enter("1357");
    assert!(!w.locked());
    // Unlocked, the app's rows come back and its touches reach it.
    assert_eq!(w.present(probe, RED), OK);
    assert_eq!(w.screen.pixel(360, 800), RED);
    assert_eq!(w.tap(360, 800), Some(probe));
}

#[test]
fn only_display_may_try_a_passcode_with_storage() {
    let mut w = phone();
    set_passcode(&mut w, "2468");
    let mut w = w.reboot();
    assert!(w.locked());
    // The Open Runtime's own request with a secret (as an older one sent
    // them) is refused by Storage, and not counted against the passcode.
    use crate::storage::writeback;
    let mut data = [0u8; 96 + 32];
    data[96..].copy_from_slice(&[7; 32]);
    assert_eq!(writeback::key_call(&mut crate::storage::Port, writeback::proto::UNLOCK, &data).err(), Some(writeback::proto::EACCES));
    let mut setpin = [0u8; writeback::proto::SETPIN_LEN];
    setpin[96] = writeback::proto::KEY_NEW as u8;
    assert_eq!(writeback::key_call(&mut crate::storage::Port, writeback::proto::SETPIN, &setpin).err(), Some(writeback::proto::EACCES));
    // Display sends nothing but the key block's requests.
    let r = writeback::proto::Req { op: writeback::proto::LIST, ..Default::default() };
    let mut win = vec![0u8; 4096];
    let n = writeback::proto::encode(&mut win, &r, b"", b"", b"", b"").unwrap();
    assert_eq!(crate::storage::serve_display(&mut win, n), DENIED);
    // The passcode typed on Display's pad still opens it.
    w.enter("2468");
    assert!(!w.locked());
    assert_eq!(w.logged("trusted ui: volume open"), 1);
}

#[test]
fn holding_the_band_goes_home_and_no_app_sees_the_press() {
    let mut w = phone();
    let probe = w.open_app("probe");
    assert_eq!(w.finger(360, 8, true), None);
    w.advance_ms(1200);
    assert_eq!(w.finger(360, 8, false), None);
    assert_eq!(w.rt.foreground, w.rt.home, "back on Home");
    assert_ne!(w.rt.foreground, Some(probe));
}

#[test]
fn the_screen_going_off_locks_in_display() {
    let mut w = phone();
    set_passcode(&mut w, "1357");
    assert!(!w.locked());
    crate::open::trusted_ui::screen_off();
    assert!(w.locked());
    crate::open::trusted_ui::screen_on();
    w.settle();
    assert_eq!(w.screen.pixel(45, 805), ui::PANEL, "the lock screen is what comes back");
}

#[test]
fn the_idle_lock_runs_on_displays_own_timer() {
    let mut w = phone();
    set_passcode(&mut w, "1357");
    let probe = w.open_app("probe");
    assert!(!w.locked());
    // Five minutes with no touch, and nothing from the Open Runtime at all:
    // Display's timer (services/display/process.rs) locks.
    crate::kernel::clock::advance_ns(display::trusted::AUTO_LOCK_NS + 1);
    let calls = kernel::ipc::calls().len();
    display::with(|d, b| d.tick(b));
    assert_eq!(kernel::ipc::calls().len(), calls, "the Open Runtime was asked for nothing");
    assert!(display::with(|d, b| d.state(b) & ST_LOCKED != 0));
    assert_eq!(w.screen.pixel(45, 805), ui::PANEL, "the lock screen is drawn");
    assert_eq!(w.present(probe, RED), BUSY);
    // The Open Runtime hears of it on its next pass, and why.
    w.settle();
    assert!(w.locked());
    assert_eq!(w.logged("trusted ui: idle"), 1, "{}", w.log());
}
