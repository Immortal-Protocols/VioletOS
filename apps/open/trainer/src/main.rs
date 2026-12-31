//! Trainer: companion Violet plans today's workout from who you are and what
//! you did before, then coaches you through it out loud, over your music.
//!
//! - Planning asks the paired Mac's model through /dev/violet/agent
//!   (`violet::agent::Ask`, `caps: llm`); no server is involved, and when the
//!   Mac is out of reach the phone plans from its own library (planner.rs).
//! - The coach's lines are rendered by Violet's voice on the Mac before the
//!   workout starts and kept on the phone (voice.rs), so cues are instant and
//!   on time with no network during the workout.
//! - Music keeps its full Bluetooth quality: the phone's own microphone is
//!   the only one Violet uses, so headphones stay on A2DP; the coach ducks
//!   other streams while it speaks (audio.rs).
//! - Violet can drive it by voice through app_api (`status`, `done`, `skip`,
//!   `pause`, `resume`, `rest`, `plan`, `end`).
mod audio;
mod coach;
mod history;
mod library;
mod model;
mod planner;
mod progression;
mod session;
mod store;
mod ui;
mod voice;

fn main() {
    ui::run();
}
