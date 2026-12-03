//! Touches, from Display. Display reads the touch controller first (Touch's
//! interrupt ring on the handset, which only Display maps; Touch itself when
//! asked to sample) and routes every report (system/compositor/server.rs):
//! the lock screen, the passcode pad, the prompts and the band keep theirs,
//! and this process is handed only those on its own rows. Touch signals
//! Display for each report it puts in the ring, and Display passes the
//! signal on to this process's notification (sys::TOUCH_BADGE) while nothing
//! of the system covers its rows, so a touch reaches the app in front
//! without a poll. Under the lock screen, the pad or a prompt it is not
//! woken, and `down` stays false.
use super::sys;
use crate::protocol::*;

/// A report as Display hands it over: x, y, down, and `cancel`: a lift Display owes this process
/// for a contact it took away under it (the agent's liquid covering its rows: server.rs
/// `lift_owed`). That is not the finger's release, and nothing is decided by it (device.rs
/// `touch_lost`): a window held from the bottom edge goes back, never home.
pub type Report = (i32, i32, bool, bool);

#[derive(Default)]
pub struct Ring {
    /// Display says Touch's interrupt ring runs (handset).
    live: bool,
    /// A finger is on the glass (as Display last said).
    pub down: bool,
    /// When the last report arrived.
    pub last_ns: u64,
    /// When Touch was last asked to sample (the watchdog's liveness poll).
    pub polled_ns: u64,
    /// Touch signalled since the reports were last asked for.
    pub signalled: bool,
}

impl Ring {
    pub fn live(&self) -> bool {
        self.live
    }

    /// The reports Display has for this process (`sample`: and the
    /// controller's state now), in order: x, y, down, cancel (`Report`).
    pub fn take(&mut self, sample: bool) -> ([Report; TOUCH_REPORTS], usize) {
        let mut out = [(0, 0, false, false); TOUCH_REPORTS];
        let r = Message::new(EXECUTE, SCREEN_TOUCH, sample as u32 * TOUCH_SAMPLE).call(sys::SLOT_DISPLAY);
        super::trusted_ui::note_word(r.value);
        self.signalled = false;
        self.live = r.value & ST_RING != 0;
        self.down = r.value & ST_DOWN != 0;
        if sample {
            self.polled_ns = sys::now_ns();
        }
        if r.op != OK {
            return (out, 0);
        }
        let text = r.text();
        let n = (r.arg as usize).min(TOUCH_REPORTS);
        for (k, o) in out.iter_mut().enumerate().take(n) {
            let b = &text[k * 6..k * 6 + 6];
            // (b[5]: 1 on a lift Display owes for a contact it cancelled; 0 from older Displays)
            *o = (u16::from_le_bytes([b[0], b[1]]) as i32, u16::from_le_bytes([b[2], b[3]]) as i32, b[4] != 0, b[4] == 0 && b[5] != 0);
        }
        if n > 0 {
            self.last_ns = sys::now_ns();
        }
        (out, n)
    }
}

/// "ring=live" (or "ring=off"), for the frames report.
pub fn describe(ring: &Ring) -> alloc::string::String {
    alloc::string::String::from(if ring.live() { "ring=live" } else { "ring=off" })
}
