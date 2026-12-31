//! Whose word the Fingerprint service takes for what. Pure, so the host tests
//! (tests/integration/scenarios/fingers.rs) call it too.
use crate::protocol::{FINGER_CANCEL, FINGER_CLEAR, FINGER_ENROL, FINGER_REMOVE};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    /// The page only Display writes (supervisor.c `FP_ORDER_VA`).
    Display,
    /// The command page: the Open Runtime's words, and the cable's.
    Others,
}

/// Whether command `op` counts when it comes from `who`. Whose fingers the
/// phone knows changes only on Display's order, which it gives once the
/// passcode was typed on its own pad (system/compositor/server.rs `finger`).
/// Ending an enrolment is anybody's; the sensor's modes are the others'.
pub fn takes(who: From, op: u32) -> bool {
    match op {
        FINGER_ENROL | FINGER_REMOVE | FINGER_CLEAR => who == From::Display,
        FINGER_CANCEL => true,
        _ => who == From::Others,
    }
}
