//! Stereo s16 at 48 kHz. Audio produces eight 4 KiB (21.3 ms) blocks inside
//! the 64 KiB DMA pool; Radio pipelines up to 3 in flight to the ADSP over GLINK
//! so playback stays continuous with low start/barge-in latency.
use crate::protocol::*;

pub const INITIAL_VOLUME: u32 = 12;

/// Perceptual Q15 volume curve for Fogona's AW88261 stereo amps (-2.375 dB RETUS preset)
/// and WCD937x headphones (-6 dB digital): clearly audible from step 1, fuller default at 12 (-5 dB).
pub const GAIN: [i32; 16] = [
    0, 654, 924, 1305, 1843, 2603, 3471, 4629,
    6173, 8231, 10976, 14637, 18426, 22668, 27571, 32767,
];

const CONTROL: *mut u32 = 0x09000000 as _;
const PCM: *mut u32 = 0x09010000 as _;
const BLOCK: usize = 1024;
const SLOTS: u32 = 8;
const SLOT_FRAMES_BASE: usize = 32;
const SLOT_PEAK_BASE: usize = 40;
static mut PEAK: u32 = 0;
static mut AMPS_ON: bool = false;
static mut USED: usize = 0;
/// The block the DSP plays, and since when as far as Audio has looked (it looks every millisecond while there is sound).
static mut PLAYS: (u32, u32) = (0, 0);
fn plays() -> u32 {
    let tail = read(2);
    unsafe {
        if PLAYS.0 != tail {
            PLAYS = (tail, ticks());
        }
    }
    tail
}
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
        let slot = (head % SLOTS) as usize;
        write_word(SLOT_FRAMES_BASE + slot, USED as u32);
        write_word(SLOT_PEAK_BASE + slot, PEAK);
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
    pub headset_mic: bool,
}
// Radio sets this bit in the jack sample. Audio sets it in the same word
// as the capture generation so a switch cannot race the source selection.
const HEADSET_MIC: u32 = 1 << 31;
pub fn init() -> u32 {
    if read(0) == 0x31414746 {
        let codec = read(16);
        let mic = if codec & 1 != 0 { AUDIO_MIC } else { 0 };
        let wired = if codec & 2 != 0 { AUDIO_JACK | AUDIO_HEADPHONE_OUT } else { 0 };
        AUDIO_SPEAKER_OUT | AUDIO_BUTTONS | mic | wired
    } else {
        0
    }
}
pub fn inputs() -> Inputs {
    let keys = unsafe { (0x0902_0004 as *const u32).read_volatile() };
    let jack = read(14);
    let headphones = read(16) & 2 != 0 && jack & 0x110 == 0x100;
    Inputs {
        up: keys & 5 == 5,
        down: keys & 6 == 6,
        headphones,
        headset_mic: headphones && jack & HEADSET_MIC != 0,
    }
}
pub fn set_volume(level: u32, _: bool) { write_word(13, level); }
pub fn route(headphones: bool) -> bool {
    let headphones = headphones && read(16) & 2 != 0;
    Message::new(EXECUTE, AUDIO_SPEAKERS, 0).call(6);
    write_word(15, headphones as u32);
    headphones || Message::new(EXECUTE, AUDIO_SPEAKERS, 1).call(6).op == OK
}
pub fn start(headphones: bool) -> bool {
    let enabled = init() != 0
        && read(3) == 0
        && route(headphones);
    unsafe {
        AMPS_ON = enabled;
        PLAYS = (read(2), ticks());
    }
    enabled
}
/// What is queued and not heard yet, as `to` has it of a sample and of how many frames from now it is heard. Where in its block
/// the DSP is, is known by the time since that block began.
pub fn fade(to: fn(i16, i32) -> i16) {
    flush();
    let (tail, head) = (plays(), read(1));
    if head.wrapping_sub(tail) > SLOTS {
        return;
    }
    barrier();
    let mut at = -((unsafe { ticks().wrapping_sub(PLAYS.1) / (ticks_per_ms / 48).max(1) }).min(BLOCK as u32) as i32);
    for block in 0..head.wrapping_sub(tail) {
        let slot = (tail.wrapping_add(block) % SLOTS) as usize;
        for i in 0..(read(SLOT_FRAMES_BASE + slot) as usize).min(BLOCK) {
            if at >= 0 {
                unsafe {
                    let sample = PCM.add(slot * BLOCK + i);
                    let old = sample.read_volatile();
                    let (l, r) = (to(old as i16, at), to((old >> 16) as i16, at));
                    sample.write_volatile(u32::from(l as u16) | u32::from(r as u16) << 16);
                }
            }
            at += 1;
        }
    }
    barrier();
}
pub fn stop() {
    unsafe {
        USED = 0;
        PEAK = 0;
        AMPS_ON = false;
    }
    write_word(15, 0);
    write_word(8, read(1));
    barrier();
    Message::new(EXECUTE, AUDIO_SPEAKERS, 0).call(6);
}
pub fn writable() -> usize {
    let tail = plays();
    completed(tail);
    let queued = read(1).wrapping_sub(tail);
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
    read(1) == plays() || read(3) != 0
}
pub fn publish(_: u32, _: u32, _: u32, _: u32) {}
static mut MIC_GENERATION: u32 = 0;
static mut MIC_OFFSET: usize = 0;
// Narrow-band levels for the bench fixture, updated every 100 ms of capture.
static mut TONE_PHASE: [usize; 4] = [0; 4];
static mut TONE_SUM: [[i32; 2]; 4] = [[0; 2]; 4];
static mut TONE_COUNT: u32 = 0;
const REFERENCE: [i32; 64] = [0, 12, 25, 37, 49, 60, 71, 81, 90, 98, 106, 112, 117, 122, 125, 126, 127, 126, 125, 122, 117, 112, 106, 98, 90, 81, 71, 60, 49, 37, 25, 12, 0, -12, -25, -37, -49, -60, -71, -81, -90, -98, -106, -112, -117, -122, -125, -126, -127, -126, -125, -122, -117, -112, -106, -98, -90, -81, -71, -60, -49, -37, -25, -12];
static mut WINDOW: [i16; 512] = [0; 512];
fn dominant_tone() {
    let mut best = (0, 0);
    unsafe {
        for k in 3..125 {
            let mut x = 0i32;
            let mut y = 0i32;
            for i in 0..512 {
                let phase = (i*k/8) % 64;
                let sample = (WINDOW[i] as i32) * (256 - (i as i32 - 256).abs()) / 256;
                x += sample * REFERENCE[phase] / 128;
                y += sample * REFERENCE[(phase+16)%64] / 128;
            }
            let magnitude = x.unsigned_abs() + y.unsigned_abs();
            if magnitude > best.1 { best = (k, magnitude); }
        }
    }
    write_word(30, best.0 as u32 * 16000 / 512);
    write_word(31, best.1 / 128);
}
fn observe_sample(sample: i16) {
    unsafe {
        if TONE_COUNT < 512 { WINDOW[TONE_COUNT as usize] = sample; }
        for (i, hz) in [330, 440, 500, 1000].iter().enumerate() {
            let phase = TONE_PHASE[i] * 64 / 16000;
            TONE_SUM[i][0] += (sample as i32 * REFERENCE[phase]) / 128;
            TONE_SUM[i][1] += (sample as i32 * REFERENCE[(phase + 16) % 64]) / 128;
            TONE_PHASE[i] = (TONE_PHASE[i] + hz) % 16000;
        }
        TONE_COUNT += 1;
        if TONE_COUNT == 1600 {
            for i in 0..4 {
                write_word(26+i, (TONE_SUM[i][0].unsigned_abs() + TONE_SUM[i][1].unsigned_abs()) / 800);
                TONE_SUM[i] = [0; 2];
            }
            dominant_tone();
            TONE_COUNT = 0;
        }
    }
}
pub fn mic_start(headset: bool) -> bool {
    if read(16) & 1 == 0 || (headset && !inputs().headset_mic) { return false; }
    unsafe {
        TONE_PHASE = [0; 4];
        TONE_SUM = [[0; 2]; 4];
        TONE_COUNT = 0;
        MIC_GENERATION = (MIC_GENERATION.wrapping_add(1) & !HEADSET_MIC).max(1);
        MIC_OFFSET = 0;
        TRACK.reset(read(2));
        write_word(23, 0);
        write_word(19, read(18));
        barrier();
        write_word(17, MIC_GENERATION | if headset { HEADSET_MIC } else { 0 });
    }
    true
}
pub fn mic_stop() { write_word(17, 0); }
pub fn mic_read(samples: &mut [i16]) -> usize {
    let tail = read(19);
    if tail == read(18) { return 0; }
    barrier();
    let slot = (tail % 2) as usize;
    // An old DMA completion can race the queue reset in mic_start. Radio
    // versions predating source selection leave the generation word zero.
    let generation = read(66 + slot);
    if generation != 0 && generation != read(17) {
        write_word(19, tail.wrapping_add(1));
        return 0;
    }
    let size = read(20 + slot).min(1024) as usize;
    unsafe {
        let n = samples.len().min(size.saturating_sub(MIC_OFFSET));
        if MIC_OFFSET == 0 {
            completed(read(2));
            let t = &mut *core::ptr::addr_of_mut!(TRACK);
            let edge = read(56 + slot).wrapping_sub(size as u32);
            if !t.listening {
                t.next = edge;
                t.pos = edge.wrapping_sub(512);
                t.listening = true;
                t.mic_settle_cnt = 1;
                t.mic_settle_sum = 0;
                t.mic_gap_streak = 0;
                t.mic_sign_streak = 0;
            } else {
                // Smooth jitter-immune tracking: settle initial jitter over 4 blocks, then
                // keep 01b's +/-25 ms GLINK jitter-immune EMA while tracking sustained monotonic
                // mic DMA capture slips (single-buffer-in-flight turnaround) and >56 ms stalls
                // so t.pos never drifts behind t.end or wraps the 4096-sample reference ring.
                // 512-sample (32 ms) lookback is the measured sweet spot between 21.3 ms playback
                // DMA quantization + GLINK jitter and causal headroom across ADSP pipeline drops.
                let err = edge.wrapping_sub(t.next) as i32;
                if t.mic_settle_cnt > 0 {
                    if err.abs() > 896 {
                        t.next = edge;
                        t.mic_settle_cnt = 1;
                        t.mic_settle_sum = 0;
                        t.mic_err_ema = 0;
                        t.mic_gap_streak = 0;
                        t.mic_sign_streak = 0;
                    } else {
                        t.mic_settle_sum += err;
                        t.mic_settle_cnt += 1;
                        if t.mic_settle_cnt > 4 {
                            let avg = (t.mic_settle_sum / 4).clamp(-320, 320);
                            if avg.abs() > 16 {
                                t.next = t.next.wrapping_add(avg as u32);
                            }
                            t.mic_settle_cnt = 0;
                            t.mic_settle_sum = 0;
                            t.mic_err_ema = 0;
                        }
                    }
                } else {
                    if err > 400 {
                        t.mic_gap_streak = if t.mic_gap_streak > 0 { t.mic_gap_streak.saturating_add(1) } else { 1 };
                    } else if err < -400 {
                        t.mic_gap_streak = if t.mic_gap_streak < 0 { t.mic_gap_streak.saturating_sub(1) } else { -1 };
                    } else {
                        t.mic_gap_streak = 0;
                    }
                    if err > 128 {
                        t.mic_sign_streak = if t.mic_sign_streak > 0 { t.mic_sign_streak.saturating_add(1) } else { 1 };
                    } else if err < -128 {
                        t.mic_sign_streak = if t.mic_sign_streak < 0 { t.mic_sign_streak.saturating_sub(1) } else { -1 };
                    } else {
                        t.mic_sign_streak = 0;
                    }
                    if err.abs() > 896 || t.mic_gap_streak.abs() >= 3 {
                        t.next = edge;
                        t.mic_err_ema = 0;
                        t.mic_gap_streak = 0;
                        t.mic_sign_streak = 0;
                        t.mic_settle_cnt = 1;
                        t.mic_settle_sum = 0;
                    } else if t.mic_sign_streak.abs() >= 6 {
                        let step = (err / 2).clamp(-64, 64);
                        t.next = t.next.wrapping_add(step as u32);
                        t.mic_sign_streak = 0;
                        t.mic_err_ema = 0;
                    } else {
                        let clamped = err.clamp(-48, 48);
                        t.mic_err_ema = (t.mic_err_ema * 63 + clamped * 64) / 64;
                        if t.mic_err_ema > 1536 {
                            t.next = t.next.wrapping_add(1);
                            t.mic_err_ema -= 64;
                        } else if t.mic_err_ema < -1536 {
                            t.next = t.next.wrapping_sub(1);
                            t.mic_err_ema += 64;
                        }
                    }
                }
                t.pos = t.next.wrapping_sub(512);
            }
            t.next = t.next.wrapping_add(size as u32);
        }
        let pcm = (0x09030000 as *const i16).add(slot * 1024 + MIC_OFFSET);
        let analyze = (read(22) & 0xf) == MIC_RECORD;
        for (i, sample) in samples[..n].iter_mut().enumerate() {
            *sample = pcm.add(i).read_volatile();
            if analyze {
                observe_sample(*sample);
            }
            let peak = sample.unsigned_abs() as u32;
            if peak > read(23) { write_word(23, peak); }
        }
        MIC_OFFSET += n;
        if MIC_OFFSET == size {
            MIC_OFFSET = 0;
            barrier();
            write_word(19, tail.wrapping_add(1));
        }
        n
    }
}
pub fn publish_mic(state: u32, _: u32) { write_word(22, state); }
pub fn request() -> Option<u32> {
    static mut SEEN: u32 = 0;
    unsafe {
        let serial = read(24);
        if serial == SEEN { return None; }
        SEEN = serial;
    }
    barrier();
    Some(read(25))
}
pub fn debug(_: u32, _: u32) {}

pub fn full_range() -> bool {
    false
}

// 35-tap symmetric Q15 Kaiser LPF (fc=7350 Hz, beta=5.5) for 48->16 kHz anti-aliased decimation.
// Passband ripple <0.9 dB to 6 kHz, >50 dB stopband rejection, 18 MACs/16k sample, zero float math.
const AA_FIR35_Q15: [i32; 35] = [
    -9, 10, 55, 74, -8, -179, -272, -80, 381, 720, 419, -617,
    -1666, -1472, 812, 4724, 8479, 10026, 8479, 4724, 812, -1472,
    -1666, -617, 419, 720, 381, -80, -272, -179, -8, 74, 55, 10, -9,
];

// Place returned post-gain speaker buffers and captured mic packets on a continuous 16 kHz clock
// without jitter-induced hard resets (>192/>480) or destructive valid[at] zero-holes.
struct Track {
    tail: u32,
    end: u32,
    phase: u32,
    started: bool,
    listening: bool,
    next: u32,
    pos: u32,
    play_err_ema: i32,
    mic_err_ema: i32,
    gap_streak: i8,
    mic_gap_streak: i8,
    mic_sign_streak: i8,
    settle_cnt: u8,
    settle_sum: i32,
    settle_prev: i32,
    mic_settle_cnt: u8,
    mic_settle_sum: i32,
    fir_hist: [i16; 35],
    fir_pos: usize,
    samples: [i16; 4096],
    stamp: [u32; 4096],
}
impl Track {
    fn reset(&mut self, tail: u32) {
        self.tail = tail;
        self.started = false;
        self.listening = false;
        self.phase = 0;
        self.play_err_ema = 0;
        self.mic_err_ema = 0;
        self.gap_streak = 0;
        self.mic_gap_streak = 0;
        self.mic_sign_streak = 0;
        self.settle_cnt = 0;
        self.settle_sum = 0;
        self.settle_prev = 0;
        self.mic_settle_cnt = 0;
        self.mic_settle_sum = 0;
        self.fir_hist.fill(0);
        self.fir_pos = 0;
        self.samples.fill(0);
        self.stamp.fill(0);
    }
    #[inline]
    fn push_48k(&mut self, mono: i16) {
        self.fir_hist[self.fir_pos] = mono;
        self.fir_pos = (self.fir_pos + 1) % 35;
        if self.phase == 0 {
            // Symmetric FIR centered 17 samples back (0.35 ms constant group delay)
            let mut acc: i32 = 0;
            let mut idx = self.fir_pos;
            for &coeff in &AA_FIR35_Q15 {
                acc += (self.fir_hist[idx] as i32) * coeff;
                idx += 1;
                if idx == 35 { idx = 0; }
            }
            let dec = ((acc + 16384) >> 15).clamp(-32768, 32767) as i16;
            let at = (self.end % 4096) as usize;
            self.samples[at] = dec;
            self.stamp[at] = self.end;
            self.end = self.end.wrapping_add(1);
        }
        self.phase = (self.phase + 1) % 3;
    }
}
static mut TRACK: Track = Track {
    tail: 0, end: 0, phase: 0, started: false, listening: false, next: 0, pos: 0,
    play_err_ema: 0, mic_err_ema: 0, gap_streak: 0, mic_gap_streak: 0, mic_sign_streak: 0,
    settle_cnt: 0, settle_sum: 0, settle_prev: 0,
    mic_settle_cnt: 0, mic_settle_sum: 0, fir_hist: [0; 35], fir_pos: 0,
    samples: [0; 4096], stamp: [0; 4096],
};
fn completed(tail: u32) {
    barrier();
    let t = unsafe { &mut *core::ptr::addr_of_mut!(TRACK) };
    if tail.wrapping_sub(t.tail) > SLOTS {
        t.tail = tail;
        t.started = false;
    }
    while t.tail != tail {
        let slot = (t.tail % SLOTS) as usize;
        t.tail = t.tail.wrapping_add(1);
        if read(58 + slot) != t.tail || read(17) == 0 {
            t.started = false;
            t.gap_streak = 0;
            t.settle_cnt = 0;
            t.settle_sum = 0;
            t.settle_prev = 0;
            t.play_err_ema = 0;
            continue;
        }
        let n = read(32 + slot).min(BLOCK as u32);
        let first = read(48 + slot).wrapping_sub(n / 3);
        if !t.started {
            t.end = first;
            t.phase = 0;
            t.play_err_ema = 0;
            t.fir_hist.fill(0);
            t.gap_streak = 0;
            t.settle_cnt = 1;
            t.settle_sum = 0;
            t.settle_prev = 0;
            t.started = true;
        } else {
            let gap = first.wrapping_sub(t.end) as i32;
            if t.settle_cnt > 0 {
                let step_jump = t.settle_cnt > 1 && (gap - t.settle_prev).abs() > 512;
                if gap > 896 || gap < -896 || step_jump {
                    // Genuine pause or short 40-90 ms gap occurred during post-resync settle.
                    if gap > 0 && gap <= 1600 {
                        for _ in 0..gap {
                            let at = (t.end % 4096) as usize;
                            t.samples[at] = 0;
                            t.stamp[at] = t.end;
                            t.end = t.end.wrapping_add(1);
                        }
                    } else {
                        t.end = first;
                    }
                    t.phase = 0;
                    t.play_err_ema = 0;
                    t.fir_hist.fill(0);
                    t.gap_streak = 0;
                    t.settle_cnt = 1;
                    t.settle_sum = 0;
                    t.settle_prev = 0;
                } else {
                    // Average 6 blocks (~128 ms) after resync to cancel single-shot GLINK jitter.
                    t.settle_sum += gap;
                    t.settle_prev = gap;
                    t.settle_cnt += 1;
                    if t.settle_cnt > 6 {
                        let avg = (t.settle_sum / 6).clamp(-320, 320);
                        if avg > 16 {
                            for _ in 0..avg {
                                let at = (t.end % 4096) as usize;
                                t.samples[at] = 0;
                                t.stamp[at] = t.end;
                                t.end = t.end.wrapping_add(1);
                            }
                        } else if avg < -16 {
                            let headroom = if t.listening {
                                (t.end.wrapping_sub(t.pos) as i32).saturating_sub(64).max(0)
                            } else {
                                320
                            };
                            let back = (-avg).min(headroom);
                            t.end = t.end.wrapping_sub(back as u32);
                        }
                        t.settle_cnt = 0;
                        t.settle_sum = 0;
                        t.settle_prev = 0;
                        t.play_err_ema = 0;
                    }
                }
            } else {
                // Immune to +/-25 ms (+/-400 sample) GLINK jitter: resync immediately on
                // |gap| > 896 (56 ms) or sustained same-sign |gap| > 400 (25 ms) for 3 slots.
                if gap > 400 {
                    t.gap_streak = if t.gap_streak > 0 { t.gap_streak.saturating_add(1) } else { 1 };
                } else if gap < -400 {
                    t.gap_streak = if t.gap_streak < 0 { t.gap_streak.saturating_sub(1) } else { -1 };
                } else {
                    t.gap_streak = 0;
                }
                if gap > 896 || gap < -896 || t.gap_streak.abs() >= 3 {
                    // Genuine inter-sentence pause/jump: stamp-fill short gaps cleanly and
                    // resync to prevent t.end < t.pos reference blackouts.
                    if gap > 0 && gap <= 2048 {
                        for _ in 0..gap {
                            let at = (t.end % 4096) as usize;
                            t.samples[at] = 0;
                            t.stamp[at] = t.end;
                            t.end = t.end.wrapping_add(1);
                        }
                    } else {
                        t.end = first;
                    }
                    t.phase = 0;
                    t.play_err_ema = 0;
                    t.fir_hist.fill(0);
                    t.gap_streak = 0;
                    t.settle_cnt = 1;
                    t.settle_sum = 0;
                    t.settle_prev = 0;
                } else {
                    // Smooth jitter-immune drift adjustment (deadzone 1536 = 24 samples).
                    let clamped = gap.clamp(-48, 48);
                    t.play_err_ema = (t.play_err_ema * 63 + clamped * 64) / 64;
                    if t.play_err_ema > 1536 {
                        let at = (t.end % 4096) as usize;
                        t.samples[at] = 0;
                        t.stamp[at] = t.end;
                        t.end = t.end.wrapping_add(1);
                        t.play_err_ema -= 64;
                    } else if t.play_err_ema < -1536 {
                        t.end = t.end.wrapping_sub(1);
                        t.play_err_ema += 64;
                    }
                }
            }
        }
        for i in 0..n as usize {
            let pair = unsafe { PCM.add(slot * BLOCK + i).read_volatile() };
            let mono = ((pair as i16 as i32 + (pair >> 16) as i16 as i32) / 2) as i16;
            t.push_48k(mono);
        }
    }
}
pub fn reference() -> i16 {
    let t = unsafe { &mut *core::ptr::addr_of_mut!(TRACK) };
    let idx = t.pos;
    let at = (idx % 4096) as usize;
    t.pos = t.pos.wrapping_add(1);
    // Non-destructive timestamp match: eliminates valid[at] zero-holes on minor slip.
    if t.stamp[at] == idx { t.samples[at] } else { 0 }
}
