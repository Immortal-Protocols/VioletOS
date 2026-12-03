//! The note of a meld (interactions.meld.sound): a sine that falls from `FROM` times its pitch to
//! its pitch in `FALLS` s and dies away in `TIME` s; `HIGH` Hz for Seed, an octave lower for
//! Solaris, and every step of a chain a step higher (`STEPS` semitones). Notes that overlap are
//! heard together. The output is opened for the notes and closed when they have died away, so
//! the speaker does not run while nothing sounds.
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use violet::faceplate::interactions::meld::sound as S;

use crate::game::TOP;

const RATE: u32 = 48_000;
/// What is written at a time: 20 ms.
const CHUNK: usize = RATE as usize / 50;
/// AUDIO_IOC_CONFIG (runtime/open/abi.rs): 48 kHz, mono, s16le.
const CONFIG: u32 = 0x5610;
/// The gain rises from this to its height in `RISE` s (an exponential ramp cannot start at 0).
const SILENT: f32 = 0.0001;
const RISE: f32 = 0.006;

/// The pitch of a meld into `tier` that is step `chain` of a chain.
pub fn pitch(tier: usize, chain: u32) -> f32 {
    let step = S::STEPS[(chain.max(1) as usize).min(S::STEPS.len()) - 1];
    S::HIGH * 2f32.powf(-(tier.min(TOP) as f32) / TOP as f32) * 2f32.powf(step / 12.0)
}

/// The note's samples, -1 to 1.
pub fn note(tier: usize, chain: u32) -> Vec<f32> {
    let f = pitch(tier, chain);
    let n = ((S::TIME + 0.02) * RATE as f32) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        // the pitch falls exponentially to its own, the gain rises and then dies away
        let hz = if t < S::FALLS { f * S::FROM.powf(1.0 - t / S::FALLS) } else { f };
        let gain = if t < RISE {
            SILENT * (S::GAIN / SILENT).powf(t / RISE)
        } else if t < S::TIME {
            S::GAIN * (SILENT / S::GAIN).powf((t - RISE) / (S::TIME - RISE))
        } else {
            0.0
        };
        phase = (phase + hz / RATE as f32).fract();
        out.push((phase * std::f32::consts::TAU).sin() * gain);
    }
    out
}

pub struct Notes(Option<Sender<(usize, u32)>>);

impl Notes {
    pub fn new(on: bool) -> Self {
        if !on {
            return Notes(None);
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || play(rx));
        Notes(Some(tx))
    }

    pub fn sound(&self, tier: usize, chain: u32) {
        if let Some(tx) = &self.0 {
            let _ = tx.send((tier, chain));
        }
    }
}

fn open() -> Option<File> {
    let f = OpenOptions::new().write(true).open("/dev/violet/audio").ok()?;
    let config: [u32; 4] = [RATE, 1, 1, 0];
    if unsafe { libc::ioctl(f.as_raw_fd(), CONFIG as _, config.as_ptr()) } < 0 {
        return None;
    }
    Some(f)
}

fn play(rx: Receiver<(usize, u32)>) {
    while let Ok(first) = rx.recv() {
        let Some(mut out) = open() else { continue };
        // what is still to be heard, every note that comes meanwhile added in
        let mut ahead: Vec<f32> = note(first.0, first.1);
        let mut at = 0usize;
        let mut due = Instant::now();
        while at < ahead.len() {
            while let Ok((tier, chain)) = rx.try_recv() {
                let n = note(tier, chain);
                if ahead.len() < at + n.len() {
                    ahead.resize(at + n.len(), 0.0);
                }
                for (i, s) in n.iter().enumerate() {
                    ahead[at + i] += s;
                }
            }
            let end = (at + CHUNK).min(ahead.len());
            let bytes: Vec<u8> = ahead[at..end].iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
            if out.write_all(&bytes).is_err() {
                break;
            }
            due += Duration::from_secs_f64((end - at) as f64 / RATE as f64);
            at = end;
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_is_high_and_solaris_an_octave_lower_and_a_chain_climbs() {
        assert!((pitch(0, 1) - S::HIGH).abs() < 0.01);
        assert!((pitch(TOP, 1) - S::HIGH / 2.0).abs() < 0.01);
        assert!((pitch(0, 2) / pitch(0, 1) - 2f32.powf(2.0 / 12.0)).abs() < 1e-4);
        assert!((pitch(0, 9) / pitch(0, 1) - 2.0).abs() < 1e-4, "at most an octave higher");
    }

    #[test]
    fn a_note_dies_away_in_its_time() {
        let n = note(3, 1);
        let at = |t: f32| n[(t * RATE as f32) as usize].abs();
        let loud = n[..(0.03 * RATE as f32) as usize].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(loud > S::GAIN * 0.7 && loud <= S::GAIN + 1e-3);
        assert!(at(S::TIME + 0.01) == 0.0);
    }
}
