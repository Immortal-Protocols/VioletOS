//! Who a message on the Open Runtime's fault endpoint is from, and whether
//! the kernel could have sent it.
//!
//! The kernel delivers an app thread's faults (its Linux calls among them)
//! under the badge the process manager minted for that thread
//! (proto.rs `fault_badge`). The app holds those capabilities in its CNode,
//! one per thread, with the send and grant-reply rights the kernel needs to
//! deliver a fault and nothing more (proto.rs `FAULT_EP_RIGHTS`: it cannot
//! receive there, so it never sees another app's calls). So a thread can
//! still send a message of its own there (a native `svc` with the seL4
//! call number in x7/r7), under its own badge or a sibling thread's, with
//! any label and registers it likes.
//!
//! Such a message gets no more than a call of the app's own would: the
//! badge names this app's threads only, every address in it is checked
//! against this app's regions (procmgr.rs), and the answer goes to the
//! thread that sent it. The one thing it could do beyond that is name a
//! thread that cannot be faulting: one that ended, or one waiting for the
//! runtime's answer (its call saved, `Thread::reply`). Serving that would
//! write over the saved call, leaking a slot of the runtime's own CSpace
//! each time (2^14 of them, shared by every app), and leave the thread
//! waiting forever. The kernel never sends such a message, so the app is
//! closed instead.
pub use super::memory::proto::{fault_badge, fault_sender};

/// Why a message naming a thread in this state was not the kernel's, or
/// None if the kernel could have sent it: a thread that is alive and not
/// waiting in a call the runtime has saved.
pub fn forged(alive: bool, in_call: bool) -> Option<&'static str> {
    if !alive {
        Some("a thread that ended")
    } else if in_call {
        Some("a thread waiting in a call")
    } else {
        None
    }
}
