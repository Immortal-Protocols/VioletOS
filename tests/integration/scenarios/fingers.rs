//! Whose finger opens the phone: the shipped Display (the passcode on its own pad), Storage (the
//! key block that keeps the switch) and the Fingerprint service's rule for whose orders it takes
//! (services/fingerprint/orders.rs) joined. The sensor, and the page Display writes them on, need
//! a Moto G Play.
use crate::display::{self, server::FpState};
use crate::open::{sysui::Mode, trusted_ui};
use crate::protocol::*;
use crate::world::*;

#[path = "../../../services/fingerprint/orders.rs"]
mod orders;
use orders::{takes, From};

/// What the Open Runtime asks of Display; the answer's arg is 1 while the pad waits.
fn ask(op: u32, id: u32) -> (u32, u32) {
    let r = trusted_ui::call(Message::new(EXECUTE, SCREEN_FP, op).with_arg(id));
    (r.op, r.arg)
}
fn opens() -> bool {
    trusted_ui::word() & ST_FINGER != 0
}
fn sensor() {
    display::with(|_, b| b.fp = Some(FpState { magic: 0x3130_5046, enrolled_cnt: 1, op_kind: 0, op_status: 0, last_id: 0, event_seq: 1 }));
}
fn orders() -> Vec<(u32, u32)> {
    display::with(|_, b| std::mem::take(&mut b.fp_orders))
}

#[test]
fn the_service_adds_and_removes_fingers_on_displays_word_alone() {
    for op in 0..=0xffff {
        let whose = matches!(op, FINGER_ENROL | FINGER_REMOVE | FINGER_CLEAR);
        assert_eq!(takes(From::Others, op), !whose, "{op}");
        assert_eq!(takes(From::Display, op), whose || op == FINGER_CANCEL, "{op}");
    }
}

#[test]
fn a_finger_opens_the_phone_by_the_passcode_and_goes_with_it() {
    let mut w = World::boot(Image::new());
    sensor();
    let settings = w.open_app("settings");
    assert_eq!((ask(FINGER_ON, 0).0, ask(FINGER_ENROL, 0).0), (INVALID, INVALID), "no passcode yet");
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    w.type_code("2580");
    w.type_code("2580");

    // Not by asking, nor by the wrong passcode.
    assert_eq!(ask(FINGER_ON, 0), (OK, 1));
    assert_eq!(w.mode(), Mode::Entry);
    w.type_code("1111");
    w.advance_ms(500);
    assert!(!opens() && w.mode() == Mode::Entry);
    w.type_code("2580");
    w.advance_ms(500);
    assert!(opens() && w.mode() == Mode::App, "{}", w.log());
    assert_eq!(orders(), []);
    for (op, id) in [(FINGER_ENROL, 0), (FINGER_REMOVE, 3), (FINGER_CLEAR, 0)] {
        assert_eq!(ask(op, id), (OK, 1));
        assert_eq!(orders(), []);
        w.type_code("2580");
        w.advance_ms(500);
        assert_eq!(orders(), [(op, id)]);
    }

    // Kept over a restart, and not before /data is open.
    let mut w = w.reboot();
    sensor();
    w.advance_ms(500);
    assert!(w.locked() && !opens());
    w.enter("2580");
    w.advance_ms(500);
    assert!(opens());

    // It stood in for the passcode: without one it is off, and the next one starts without it.
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("passcode off"), "ok");
    w.settle();
    w.type_code("2580");
    w.advance_ms(500);
    assert!(!opens() && w.logged("trusted ui: passcode off") == 1, "{}", w.log());
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    w.type_code("1357");
    w.type_code("1357");
    let mut w = w.reboot();
    sensor();
    w.enter("1357");
    w.advance_ms(500);
    assert!(trusted_ui::opened() && !opens());
}
