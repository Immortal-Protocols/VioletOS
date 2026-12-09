//! (9 Dec) The build on Home (Faceplate os/shell.js `drawHome`, `interactions.building`; references
//! owner-building-ring, owner-building-plant): while the Mac builds an app for the phone, Home shows
//! one black tile first, with the app's name and the stage the Mac reports.
//!
//! The stages reach the phone as the agent's `mission_build` message (PR 208: queued, building,
//! ready, installing, installed, failed). Only the agent hears them, so it tells Home through the
//! runtime's shared settings, as it tells Home its voice (`agent.ui`): `agent.build` is
//! "STAGE|TITLE", the title's spaces as `~` (a setting is one word of at most 64 bytes), or "-"
//! when there is nothing to show (installed: the app itself arrives on Home). It is kept in
//! memory only (`agent.*` settings never reach storage), so a restart shows no stale build.
use super::interactions::building;

/// The shared setting the agent writes and Home reads.
pub const KEY: &str = "agent.build";
/// Nothing is being built (or the build was installed).
pub const NONE: &str = "-";
/// The runtime's limit for a setting's value (runtime/open/device.rs `set`).
const MOST: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Queued,
    Building,
    /// built on the Mac, on its way to the phone
    Ready,
    Installing,
    Failed,
}

impl Stage {
    /// The word on the wire (the agent's `mission_build` stage); `installed` is no stage of the
    /// tile: it goes.
    pub fn wire(self) -> &'static str {
        match self {
            Stage::Queued => "queued",
            Stage::Building => "building",
            Stage::Ready => "ready",
            Stage::Installing => "installing",
            Stage::Failed => "failed",
        }
    }

    pub fn from_wire(word: &str) -> Option<Self> {
        Some(match word {
            "queued" => Stage::Queued,
            "building" => Stage::Building,
            "ready" => Stage::Ready,
            "installing" => Stage::Installing,
            "failed" => Stage::Failed,
            _ => return None,
        })
    }

    /// Which of the design's three steps it is (0, 1, 2): waiting its turn, creating the app,
    /// installing it. Built and on its way to the phone is the last step already (the design has
    /// three; delivery is part of putting it on the phone). None when it failed.
    pub fn step(self) -> Option<usize> {
        match self {
            Stage::Queued => Some(0),
            Stage::Building => Some(1),
            Stage::Ready | Stage::Installing => Some(2),
            Stage::Failed => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    pub title: String,
    pub stage: Stage,
}

impl Build {
    /// What the agent writes: "STAGE|TITLE", within the setting's 64 bytes (the title cut on a
    /// character).
    pub fn wire(&self) -> String {
        let head = format!("{}|", self.stage.wire());
        let mut out = head.clone();
        for ch in self.title.trim().chars() {
            let ch = if ch.is_whitespace() || ch == '|' { '~' } else { ch };
            if out.len() + ch.len_utf8() > MOST {
                break;
            }
            out.push(ch);
        }
        out
    }

    /// What Home reads; None for "-", an error or anything it cannot read.
    pub fn parse(value: &str) -> Option<Self> {
        let (stage, title) = value.trim().split_once('|')?;
        let stage = Stage::from_wire(stage)?;
        let title = title.replace('~', " ").trim().to_string();
        (!title.is_empty()).then_some(Build { title, stage })
    }

    /// The tile's first line: "Building Rounds".
    pub fn heading(&self) -> String {
        format!("Building {}", self.title)
    }

    /// Its second line: "Waiting its turn · 1 of 3", or why there is nothing to wait for.
    pub fn says(&self) -> String {
        match self.stage.step() {
            Some(i) => format!("{} · {} of {}", building::STEPS[i], i + 1, building::STEPS.len()),
            None => building::FAILED.to_string(),
        }
    }

    /// How far the line at the tile's foot is filled (os/shell.js: the middle of the step's
    /// share); None when it failed (no line).
    pub fn filled(&self) -> Option<f32> {
        self.stage.step().map(|i| (i as f32 + 0.5) / building::STEPS.len() as f32)
    }

    /// The picture moves while the build goes on, and stands still when it failed.
    pub fn moving(&self) -> bool {
        self.stage != Stage::Failed
    }
}

/// The build the agent last told Home of (read from the shared settings).
pub fn read() -> Option<Build> {
    Build::parse(&crate::sys(&format!("get {KEY}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stage_goes_to_the_wire_and_back() {
        let b = Build { title: "Focus Timer".into(), stage: Stage::Building };
        assert_eq!(b.wire(), "building|Focus~Timer");
        assert_eq!(Build::parse(&b.wire()), Some(b));
        assert_eq!(Build::parse("queued|Rounds\n").map(|b| b.stage), Some(Stage::Queued));
        assert_eq!(Build::parse("ready|Rounds").map(|b| b.stage), Some(Stage::Ready));
        assert_eq!(Build::parse("installing|Rounds").map(|b| b.stage), Some(Stage::Installing));
        assert_eq!(Build::parse("failed|Rounds").map(|b| b.stage), Some(Stage::Failed));
    }

    #[test]
    fn nothing_and_what_cannot_be_read_show_no_tile() {
        for v in ["", "-", "error", "installed|Rounds", "building|", "building|~~", "Rounds"] {
            assert_eq!(Build::parse(v), None, "{v:?}");
        }
    }

    #[test]
    fn a_long_title_is_cut_to_the_settings_64_bytes() {
        let b = Build { title: "A very long name for an app that somebody asked the agent for, with more".into(), stage: Stage::Installing };
        let w = b.wire();
        assert!(w.len() <= 64 && w.starts_with("installing|A~very~long"));
        assert!(!w.contains(' '));
        let b = Build { title: "Ünïcödé ".repeat(10), stage: Stage::Queued };
        assert!(b.wire().len() <= 64 && Build::parse(&b.wire()).is_some());
    }

    #[test]
    fn the_tile_says_the_design_s_words() {
        let at = |stage| Build { title: "Rounds".into(), stage };
        assert_eq!(at(Stage::Queued).heading(), "Building Rounds");
        assert_eq!(at(Stage::Queued).says(), "Waiting its turn · 1 of 3");
        assert_eq!(at(Stage::Building).says(), "Creating the app · 2 of 3");
        assert_eq!(at(Stage::Ready).says(), "Installing it · 3 of 3");
        assert_eq!(at(Stage::Installing).says(), "Installing it · 3 of 3");
        assert_eq!(at(Stage::Failed).says(), "Did not build · see Builds on your Mac");
        // the line: the middle of each step's third (owner-building-ring 50 of 296, -plant 246)
        assert_eq!(at(Stage::Queued).filled(), Some(0.5 / 3.0));
        assert_eq!(at(Stage::Installing).filled(), Some(2.5 / 3.0));
        assert_eq!(at(Stage::Failed).filled(), None);
        assert!(!at(Stage::Failed).moving() && at(Stage::Building).moving());
    }
}
