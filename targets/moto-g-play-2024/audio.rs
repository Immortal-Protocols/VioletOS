//! Stereo s16 at 48 kHz. Audio produces four 16 KiB blocks; the DSP returns
//! each block through Radio's GLINK transport before Audio can reuse it.
use crate::protocol::*;

pub const INITIAL_VOLUME: u32 = 12;

const CONTROL: *mut u32 = 0x09000000 as _;
const PCM: *mut u32 = 0x09010000 as _;
const BLOCK: usize = 4096;
const SLOTS: u32 = 4;
static mut PEAK: u32 = 0;
static mut AMPS_ON: bool = false;
static mut USED: usize = 0;
fn read(i: usize) -> u32 {
    unsafe { CONTROL.add(i).read_volatile() }
}
fn write_word(i: usize, n: u32) {
    unsafe { CONTROL.add(i).write_volatile(n) }
}
fn barrier() {
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) }
}
fn flush() {
    unsafe {
        if USED == 0 {
            return;
        }
        let head = read(1);
        write_word(4 + (head % SLOTS) as usize, USED as u32);
        write_word(9 + (head % SLOTS) as usize, PEAK);
        PEAK = 0;
        barrier();
        write_word(1, head.wrapping_add(1));
        USED = 0;
    }
}
pub struct Inputs {
    pub up: bool,
    pub down: bool,
    pub headphones: bool,
}
pub fn init() -> u32 {
    if read(0) == 0x31414746 {
        AUDIO_SPEAKER_OUT | AUDIO_BUTTONS
    } else {
        0
    }
}
pub fn inputs() -> Inputs {
    let keys = unsafe { (0x0902_0004 as *const u32).read_volatile() };
    Inputs {
        up: keys & 5 == 5,
        down: keys & 6 == 6,
        headphones: false,
    }
}
pub fn set_volume(level: u32, _: bool) { write_word(13, level); }
pub fn route(headphones: bool) -> bool {
    !headphones
}
pub fn start(headphones: bool) -> bool {
    let enabled = !headphones
        && init() != 0
        && read(3) == 0
        && Message::new(EXECUTE, AUDIO_SPEAKERS, 1).call(6).op == OK;
    unsafe { AMPS_ON = enabled };
    enabled
}
pub fn stop() {
    unsafe {
        USED = 0;
        PEAK = 0;
        AMPS_ON = false;
    }
    write_word(8, read(1));
    barrier();
    Message::new(EXECUTE, AUDIO_SPEAKERS, 0).call(6);
}
pub fn writable() -> usize {
    let queued = read(1).wrapping_sub(read(2));
    barrier();
    if read(3) != 0 && unsafe { AMPS_ON } {
        stop();
    }
    if queued >= SLOTS || read(3) != 0 {
        return 0;
    }
    (SLOTS - queued) as usize * BLOCK - unsafe { USED }
}
pub fn write(frames: &[[i16; 2]]) {
    for sample in frames.iter().take(writable()) {
        unsafe {
            let offset = (read(1) % SLOTS) as usize * BLOCK + USED;
            // Audio has already applied the selected volume to the stereo PCM.
            let [l, r] = *sample;
            PEAK = PEAK
                .max(l.unsigned_abs() as u32)
                .max(r.unsigned_abs() as u32);
            PCM.add(offset)
                .write_volatile(u32::from(l as u16) | u32::from(r as u16) << 16);
            USED += 1;
            if USED == BLOCK {
                flush()
            }
        }
    }
}
pub fn drained() -> bool {
    flush();
    read(1) == read(2) || read(3) != 0
}
pub fn publish(_: u32, _: u32, _: u32, _: u32) {}
pub fn mic_start() -> bool {
    false
}
pub fn mic_stop() {}
pub fn mic_read(_: &mut [i16]) -> usize {
    0
}
pub fn publish_mic(_: u32, _: u32) {}
pub fn request() -> Option<u32> {
    None
}
pub fn debug(_: u32, _: u32) {}
