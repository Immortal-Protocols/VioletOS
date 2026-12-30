//! TEST IMAGES ONLY (build.py VIOLET_TEST_USB_PROMPTS, refused in a release): one
//! draw of the game's is made to fail in a chosen way, so that gpu_recover.rs can
//! be seen to work on a phone. A computer on the cable asks for it (fogona-host
//! `gpu-fault MODE DELAY`), the supervisor puts the request behind the clock
//! ceiling in its page, which this service can only read, and the next draw
//! submitted has it. A new request each time: nothing repeats by itself.
use super::*;
use core::sync::atomic::Ordering::Relaxed;

/// The draw is given up `delay` tenths of a millisecond after its start,
/// although nothing is wrong with it.
pub const CUT: u32 = 1;
/// The command processor waits for something that never comes, before the
/// draw's own commands or after them.
pub const HANG: u32 = 2;
pub const HANG_LATE: u32 = 3;
/// The command processor writes where nothing is mapped.
pub const FAULT: u32 = 4;
/// The command processor is given a packet that does not exist.
pub const BAD_PACKET: u32 = 5;
/// As CUT, and then the GPU is taken not to have stopped, or the proof not to
/// have been drawn: offline until the phone restarts.
pub const NO_HALT: u32 = 6;
pub const NO_PROOF: u32 = 7;
/// The service itself ends by an address fault, and the supervisor starts it
/// again (supervisor.c `gpu_warm_restart`). Right after the kick, with the
/// game's thread still waiting for its answer; or `delay` later, on the timer,
/// when nobody waits.
pub const EXIT_WAITING: u32 = 8;
pub const EXIT_FLYING: u32 = 9;
/// As EXIT_WAITING, and the next start ends once more, with the GPU just
/// halted; or every start does, until the supervisor wires the system anew.
pub const EXIT_RECOVERING: u32 = 10;
pub const EXIT_ALWAYS: u32 = 11;
/// Where nothing is mapped. The fault address in the supervisor's status has
/// the mode, and in its last but one digit the number of exits asked for so
/// far, since the system was wired.
const NOWHERE: u32 = 0x7f50_0000;

pub struct Injected {
    seen: u32,
    mode: u32,
    delay: u32,
}
impl Injected {
    pub const NEW: Self = Self { seen: 0, mode: 0, delay: 0 };
    /// serial << 16 | mode << 12 | delay
    fn read(&mut self, word: u32) {
        self.mode = 0;
        if word >> 16 != self.seen {
            self.seen = word >> 16;
            self.mode = word >> 12 & 15;
            self.delay = word & 0xfff;
        }
    }
    /// A service that starts again has not seen what its predecessor did.
    pub fn skip(&mut self, word: u32) {
        *self = Self { seen: word >> 16, ..Self::NEW };
    }
    pub fn done(&mut self) {
        self.mode = 0;
    }
    pub fn is(&self, mode: u32) -> bool {
        self.mode == mode
    }
}
impl Gpu {
    /// In front of the draw's own commands.
    pub(super) fn inject_first(&mut self) {
        self.injected.read(fault_word());
        if self.injected.is(HANG) {
            self.inject_wait();
        }
    }
    /// Behind them, in front of its fence.
    pub(super) fn inject_last(&mut self) {
        match self.injected.mode {
            HANG_LATE => self.inject_wait(),
            FAULT => {
                self.rb_emit(pm4_pkt7(0x3d, 3)); // CP_MEM_WRITE
                self.rb_emit(0x1000_0000);
                self.rb_emit(0);
                self.rb_emit(0x5649_4f4c);
            }
            BAD_PACKET => self.rb_emit(pm4_pkt7(0x7e, 0)),
            _ => {}
        }
    }
    fn inject_wait(&mut self) {
        self.rb_emit(pm4_pkt7(0x3c, 6)); // CP_WAIT_REG_MEM: memory equals
        self.rb_emit(1 << 4 | 3);
        self.rb_emit(FENCE_TS_PA);
        self.rb_emit(0);
        self.rb_emit(u32::MAX);
        self.rb_emit(u32::MAX);
        self.rb_emit(16);
    }
    /// Ticks left until the draw is given up. None: nobody asked for that.
    pub(super) fn inject_cut(&self, ran: u32, tpm: u32) -> Option<u32> {
        matches!(self.injected.mode, CUT | NO_HALT | NO_PROOF | EXIT_FLYING)
            .then(|| (self.injected.delay * (tpm / 10)).saturating_sub(ran))
    }
    /// Behind the kick.
    pub(super) fn inject_exit(&self) {
        let more = match self.injected.mode {
            EXIT_WAITING => 0,
            EXIT_RECOVERING => 1,
            EXIT_ALWAYS => 15,
            _ => return,
        };
        exit(self.injected.mode, more);
    }
    /// On each look at the draw, `ran` ticks after its kick.
    pub(super) fn inject_exit_later(&self, ran: u32, tpm: u32) {
        if self.injected.is(EXIT_FLYING) && ran >= self.injected.delay * (tpm / 10) {
            exit(EXIT_FLYING, 0);
        }
    }
    /// In a recovery, the GPU halted and its address space still the draw's.
    pub(super) fn inject_exit_again(&self) {
        let left = exits().load(Relaxed) >> 16;
        if left != 0 {
            exit(EXIT_RECOVERING, left - 1);
        }
    }
}
/// `more`: how many recoveries after this one end like it. The word survives
/// the restart, as all memory does, and not a new wiring.
fn exit(mode: u32, more: u32) -> ! {
    let nth = (exits().load(Relaxed) & 0xffff) + 1;
    exits().store(more << 16 | nth, Relaxed);
    exit_at(NOWHERE | mode << 12 | nth.min(15) << 4)
}
