//! The audio engine: one thread owns the app's /dev/violet/audio stream and
//! plays the coach's clips and tones over whatever music is playing (Music,
//! or any app: the Open Runtime mixes streams). Before a line plays it asks
//! the system to duck other streams (`violet::device::duck`, API level 2),
//! waits ~250 ms for the music to dip, plays, and lets go after it. Writes
//! go in 20 ms pieces so an urgent line can cut in at once
//! (`AUDIO_IOC_DROP`). While a workout runs the stream stays open (keeping
//! Trainer running with the screen off) and silence is not written.
//! OWNER: audio agent.
use crate::coach::Tone;

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Play a clip (48 kHz mono s16) and/or a tone; `urgent` cuts what plays.
    Play { clip: Option<Vec<i16>>, tone: Option<Tone>, urgent: bool },
    /// Stop everything now.
    Stop,
    /// Keep the stream open (a workout is on) or close it when idle.
    Hold(bool),
    /// 0..1, the coach's level relative to full scale.
    Level(f32),
}

pub struct Engine {
    // private: the command sender, the thread
}

impl Engine {
    pub fn start() -> Engine {
        todo!()
    }
    pub fn send(&self, cmd: Cmd) {
        todo!("{cmd:?}")
    }
    /// Something is still playing or queued.
    pub fn busy(&self) -> bool {
        todo!()
    }
}

/// A tone, synthesised: 48 kHz mono s16 (short, soft-edged, not harsh).
pub fn tone(t: Tone) -> Vec<i16> {
    todo!("{t:?}")
}

/// 24 kHz → 48 kHz (good half-band interpolation, not linear).
pub fn upsample(input: &[i16]) -> Vec<i16> {
    todo!("{}", input.len())
}

/// G.711 µ-law byte → s16.
pub fn mulaw(b: u8) -> i16 {
    todo!("{b}")
}
