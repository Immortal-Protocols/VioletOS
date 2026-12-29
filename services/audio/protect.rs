//! Speaker-only fixed-point protection stage (48 kHz stereo):
//! 1. 2nd-order Butterworth high-pass filter at 200 Hz (Q30 TDF-II, exact DC zero)
//!    to remove sub-bass that bottoms out tiny microspeaker cones.
//! 2. Stereo-linked peak-hold envelope limiter (0.17 ms attack, 2 ms hold, 85 ms release)
//!    targeting -3.66 dBFS (21,500) with a C1 soft safety knee at -2.89 dBFS (23,500),
//!    keeping voices and quiet tracks loud at volume 13-15 without clipping the AW88261.
//!
//! Bypassed on wired headphones so headphone playback stays full-range and untouched.

// 2nd-order Butterworth HPF at fc = 200 Hz, fs = 48,000 Hz, Q = 1/sqrt(2), Q30 coefficients.
// B1 = -2 * B0 gives exact algebraic zero at DC (0 Hz).
const B0: i64 = 1_054_047_540;
const B1: i64 = -2_108_095_080;
const B2: i64 = 1_054_047_540;
const NEG_A1: i64 = 2_107_733_822;
const NEG_A2: i64 = -1_034_714_513;
const Q_SHIFT: u32 = 30;
// State precision shift (Q16 sample scale inside TDF-II delays eliminates quantization noise
// even though the 200 Hz poles sit at radius 0.982 at 48 kHz).
const S_SHIFT: u32 = 16;

/// Steady-state limiter ceiling: 21,500 / 32,768 = -3.66 dBFS.
/// Leaves volume 0..12 (max peak 18,426) 100% untouched while preventing
/// AW88261 Class-D rail & cone clipping at volume 13..15.
const CEIL: i32 = 21_500;
/// Instantaneous C1 soft-knee safety ceiling for the first ~0.17 ms of a sudden transient.
const HARD_CEIL: i32 = 23_500;
/// 2.0 ms peak-hold at 48 kHz eliminates envelope ripple on 200+ Hz fundamentals.
const HOLD_SAMPLES: u32 = 96;

/// How long what is queued takes to go silent when somebody is stopped in the middle of a word: cut off in the middle of a wave
/// it would click. 10 ms.
pub const FADE: i32 = 480;
/// A sample that is heard `at` frames from now on its way to silence: half a cosine, near enough (3x^2 - 2x^3).
pub fn fading(sample: i16, at: i32) -> i16 {
    let left = (FADE - at).clamp(0, FADE) as i64;
    let full = FADE as i64;
    let gain = (left * left * (3 * full - 2 * left) << 15) / (full * full * full);
    (i64::from(sample) * gain >> 15) as i16
}

#[derive(Default)]
struct Biquad {
    z1: i64,
    z2: i64,
}

impl Biquad {
    fn reset(&mut self) {
        self.z1 = 0;
        self.z2 = 0;
    }

    #[inline(always)]
    fn step(&mut self, x: i32) -> i32 {
        let xq = (x as i64) << S_SHIFT;
        let yq = ((B0 * xq) >> Q_SHIFT) + self.z1;
        let next_z1 = ((B1 * xq + NEG_A1 * yq) >> Q_SHIFT) + self.z2;
        let next_z2 = (B2 * xq + NEG_A2 * yq) >> Q_SHIFT;
        self.z1 = next_z1;
        self.z2 = next_z2;
        ((yq + (1 << (S_SHIFT - 1))) >> S_SHIFT) as i32
    }
}

#[inline(always)]
fn soft_catch(x: i32) -> i32 {
    let mag = x.abs();
    if mag <= CEIL {
        return x;
    }
    const HEAD: i32 = HARD_CEIL - CEIL;
    let over = mag - CEIL;
    let shaped = CEIL + ((i64::from(HEAD) * i64::from(over)) / i64::from(over + HEAD)) as i32;
    if x < 0 { -shaped } else { shaped }
}

pub struct SpeakerProtect {
    hpf_l: Biquad,
    hpf_r: Biquad,
    env_q8: i64,
    hold: u32,
}

impl SpeakerProtect {
    pub const fn new() -> Self {
        Self {
            hpf_l: Biquad { z1: 0, z2: 0 },
            hpf_r: Biquad { z1: 0, z2: 0 },
            env_q8: 0,
            hold: 0,
        }
    }

    pub fn reset(&mut self) {
        self.hpf_l.reset();
        self.hpf_r.reset();
        self.env_q8 = 0;
        self.hold = 0;
    }

    pub fn process(&mut self, frames: &mut [[i16; 2]]) {
        for frame in frames.iter_mut() {
            let mut l = self.hpf_l.step(i32::from(frame[0]));
            let mut r = self.hpf_r.step(i32::from(frame[1]));

            let peak = l.abs().max(r.abs());
            let target = i64::from(peak) << 8;
            if target >= self.env_q8 {
                // ~0.17 ms fast attack
                self.env_q8 += (target - self.env_q8 + 7) >> 3;
                self.hold = HOLD_SAMPLES;
            } else if self.hold > 0 {
                self.hold -= 1;
            } else {
                // ~85 ms smooth release
                self.env_q8 -= (self.env_q8 - target) >> 12;
            }

            let env = (self.env_q8 >> 8) as i32;
            if env > CEIL {
                let g = (i64::from(CEIL) << 15) / i64::from(env);
                l = ((i64::from(l) * g) >> 15) as i32;
                r = ((i64::from(r) * g) >> 15) as i32;
            }

            frame[0] = soft_catch(l).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            frame[1] = soft_catch(r).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::PI;

    #[test]
    fn what_was_queued_goes_silent_without_a_step() {
        // a tone of 440 Hz at half of full scale, stopped in the middle of a wave
        let tone = |n: i32| ((2.0 * PI * 440.0 * f64::from(n) / 48_000.0).sin() * 16_000.0) as i16;
        let heard: Vec<i32> = (0..2 * FADE).map(|n| i32::from(fading(tone(27 + n), n))).collect();
        assert_eq!(heard[0], i32::from(tone(27)), "it begins where the tone is");
        assert!(heard[FADE as usize..].iter().all(|s| *s == 0), "and is silent after 10 ms");
        let step = |of: &[i32]| of.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap();
        let own: Vec<i32> = (0..480).map(|n| i32::from(tone(n))).collect();
        assert!(step(&heard) <= step(&own) + 40, "no step that is larger than the tone's own: {} and {}", step(&heard), step(&own));
        // (cut off instead, it steps by all of the tone's height)
        assert_eq!((fading(i16::MIN, 0), fading(i16::MAX, -5), fading(i16::MAX, FADE)), (i16::MIN, i16::MAX, 0));
    }

    fn sine_peak(hz: f64, amp: f64) -> (i32, i32) {
        let mut p = SpeakerProtect::new();
        let mut max_early = 0i32;
        let mut max_steady = 0i32;
        let mut buf = [[0i16; 2]; 96];
        for blk in 0..100 {
            for i in 0..96 {
                let n = blk * 96 + i;
                let s = (amp * (2.0 * PI * hz * n as f64 / 48_000.0).sin()).round() as i16;
                buf[i] = [s, s];
            }
            p.process(&mut buf);
            for &[l, _] in &buf {
                let a = i32::from(l).abs();
                max_early = max_early.max(a);
                if blk >= 50 {
                    max_steady = max_steady.max(a);
                }
            }
        }
        (max_early, max_steady)
    }

    #[test]
    fn rejects_dc_and_sub_bass() {
        let mut p = SpeakerProtect::new();
        let mut buf = [[12_000i16, -12_000i16]; 96];
        for _ in 0..60 {
            buf.fill([12_000, -12_000]);
            p.process(&mut buf);
        }
        assert!(buf[95][0].abs() <= 2 && buf[95][1].abs() <= 2, "dc residue: {:?}", buf[95]);

        // 60 Hz sub-bass at 16,000 amplitude should be attenuated by ~21 dB (< 1,600)
        let (_, peak_60) = sine_peak(60.0, 16_000.0);
        assert!(peak_60 < 1_600, "60 Hz not cut enough: {peak_60}");
    }

    #[test]
    fn transparent_in_passband_below_ceiling() {
        let (_, peak_1k) = sine_peak(1000.0, 18_000.0);
        assert!((peak_1k - 18_000).abs() < 120, "1 kHz below ceiling altered: {peak_1k}");
    }

    #[test]
    fn limits_full_scale_cleanly_without_overshoot() {
        let (max_early, steady_1k) = sine_peak(1000.0, 32_767.0);
        assert!(max_early <= HARD_CEIL, "transient overshoot: {max_early}");
        assert!(steady_1k <= CEIL + 80 && steady_1k >= CEIL - 400, "steady ceiling off: {steady_1k}");

        // Also check 300 Hz low-mid loud tone stays cleanly under ceiling
        let (early_300, steady_300) = sine_peak(300.0, 32_767.0);
        assert!(early_300 <= HARD_CEIL, "300 Hz overshoot: {early_300}");
        assert!(steady_300 <= CEIL + 200, "300 Hz steady too high: {steady_300}");
    }

    #[test]
    fn preserves_stereo_balance() {
        let mut p = SpeakerProtect::new();
        let mut buf = [[0i16; 2]; 96];
        let mut max_l = 0i32;
        let mut max_r = 0i32;
        for blk in 0..80 {
            for i in 0..96 {
                let n = blk * 96 + i;
                let w = (2.0 * PI * 1000.0 * n as f64 / 48_000.0).sin();
                buf[i] = [(32_000.0 * w) as i16, (16_000.0 * w) as i16];
            }
            p.process(&mut buf);
            if blk >= 40 {
                for &[l, r] in &buf {
                    max_l = max_l.max(i32::from(l).abs());
                    max_r = max_r.max(i32::from(r).abs());
                }
            }
        }
        // Stereo linking keeps exact 2:1 L:R ratio under limiting
        let ratio = max_l as f64 / max_r.max(1) as f64;
        assert!((ratio - 2.0).abs() < 0.05, "stereo image shifted: ratio={ratio}");
    }
}
