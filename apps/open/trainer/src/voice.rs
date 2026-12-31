//! The coach's voice: clips companion Violet renders from text (the same
//! voice Violet speaks with), kept on the phone so a workout never waits on
//! the network. /data/trainer/voice/ holds one file per line, named by a hash
//! of its text: 24 kHz µ-law, as `violet::agent::Speak` delivers them.
//! `Cache::fetch` renders the missing ones in batches on a thread and reports
//! progress; `Cache::clip` reads one back as 48 kHz s16 ready to play.
//! OWNER: audio agent.
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// `have` of `want` lines are ready.
    Ready { have: usize, want: usize },
    /// Violet cannot speak now (offline, no voice on the Mac, ...): its words.
    Unavailable(String),
    Done,
}

pub struct Cache {
    pub dir: PathBuf,
}

impl Cache {
    /// /data/trainer/voice (VIOLET_HOST_DATA on the Mac host).
    pub fn open() -> Cache {
        todo!()
    }
    pub fn has(&self, text: &str) -> bool {
        todo!("{text}")
    }
    /// Render every line not yet cached (in batches of at most 24), on a
    /// thread; progress comes on the receiver. Lines already cached cost nothing.
    pub fn fetch(&self, lines: Vec<String>) -> Receiver<Progress> {
        todo!("{}", lines.len())
    }
    /// The clip for a line, 48 kHz mono s16, peak-normalised; None if not cached.
    pub fn clip(&self, text: &str) -> Option<Vec<i16>> {
        todo!("{text}")
    }
    /// Remove clips not used for 30 days, keeping the total under `max_bytes`.
    pub fn tidy(&self, keep: &[String], max_bytes: u64) {
        todo!("{} {max_bytes}", keep.len())
    }
}
