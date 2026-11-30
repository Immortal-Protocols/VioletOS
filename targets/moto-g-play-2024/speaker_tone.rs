//! The RETUS speaker trial runs at 48 kHz. Both channels carry the same tone.
pub const FRAMES: usize = 16384;

pub fn sample(frame: usize) -> i16 {
    // 64 frames per cycle gives 750 Hz. Ramp the first and last 5 ms.
    let phase = (frame % 64) as i32;
    let triangle = (16 - (phase - 32).abs()) * 96;
    let ramp = frame.min(FRAMES - 1 - frame).min(240) as i32;
    (triangle * ramp / 240) as i16
}
