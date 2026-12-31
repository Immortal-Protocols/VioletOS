//! What Trainer keeps and passes around: who you are (`Profile`), what you
//! asked for today (`Ask`), the workout Violet planned (`Plan`), and what you
//! actually did (`SessionLog`). Everything here is plain data with serde, so
//! it goes to /data as JSON and is easy to test.
//!
//! Loads are always in the profile's units (`Units`); `None` means bodyweight.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    #[default]
    Lb,
    Kg,
}

impl Units {
    pub fn word(self) -> &'static str {
        match self {
            Units::Lb => "lb",
            Units::Kg => "kg",
        }
    }
    /// Spoken: "pounds" / "kilos".
    pub fn spoken(self) -> &'static str {
        match self {
            Units::Lb => "pounds",
            Units::Kg => "kilos",
        }
    }
    /// The smallest load step worth suggesting (a plate pair / dumbbell jump).
    pub fn step(self) -> f32 {
        match self {
            Units::Lb => 5.0,
            Units::Kg => 2.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    Strength,
    Muscle,
    Endurance,
    FatLoss,
    Mobility,
    #[default]
    General,
}

impl Goal {
    pub const ALL: [Goal; 6] = [Goal::Strength, Goal::Muscle, Goal::Endurance, Goal::FatLoss, Goal::Mobility, Goal::General];
    pub fn label(self) -> &'static str {
        match self {
            Goal::Strength => "Get stronger",
            Goal::Muscle => "Build muscle",
            Goal::Endurance => "Endurance",
            Goal::FatLoss => "Lose fat",
            Goal::Mobility => "Move better",
            Goal::General => "Stay fit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Experience {
    New,
    #[default]
    Some,
    Experienced,
}

impl Experience {
    pub const ALL: [Experience; 3] = [Experience::New, Experience::Some, Experience::Experienced];
    pub fn label(self) -> &'static str {
        match self {
            Experience::New => "New to this",
            Experience::Some => "Some training",
            Experience::Experienced => "Experienced",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Equipment {
    Bodyweight,
    Dumbbells,
    Kettlebell,
    Barbell,
    Bench,
    PullupBar,
    Bands,
    Machines,
    Cardio,
}

impl Equipment {
    pub const ALL: [Equipment; 9] = [
        Equipment::Bodyweight,
        Equipment::Dumbbells,
        Equipment::Kettlebell,
        Equipment::Barbell,
        Equipment::Bench,
        Equipment::PullupBar,
        Equipment::Bands,
        Equipment::Machines,
        Equipment::Cardio,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Equipment::Bodyweight => "Bodyweight",
            Equipment::Dumbbells => "Dumbbells",
            Equipment::Kettlebell => "Kettlebell",
            Equipment::Barbell => "Barbell & rack",
            Equipment::Bench => "Bench",
            Equipment::PullupBar => "Pull-up bar",
            Equipment::Bands => "Bands",
            Equipment::Machines => "Gym machines",
            Equipment::Cardio => "Bike, rower or treadmill",
        }
    }
}

/// Body parts to go easy on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Limit {
    Knees,
    LowerBack,
    Shoulders,
    Wrists,
    Neck,
}

impl Limit {
    pub const ALL: [Limit; 5] = [Limit::Knees, Limit::LowerBack, Limit::Shoulders, Limit::Wrists, Limit::Neck];
    pub fn label(self) -> &'static str {
        match self {
            Limit::Knees => "Knees",
            Limit::LowerBack => "Lower back",
            Limit::Shoulders => "Shoulders",
            Limit::Wrists => "Wrists",
            Limit::Neck => "Neck",
        }
    }
}

/// Who the workouts are for. Asked once (Setup), editable in Settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub goal: Goal,
    pub experience: Experience,
    pub equipment: Vec<Equipment>,
    /// The usual session length, minutes.
    pub minutes: u16,
    pub days_per_week: u8,
    pub limits: Vec<Limit>,
    pub units: Units,
    /// Anything else the user told Violet ("training for a 10k in March").
    pub notes: String,
    /// Speak cues (the coach's voice). Off: tones and the screen only.
    pub voice: bool,
    /// Headphone play/pause finishes a set (and starts the next); next skips.
    pub headset_controls: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            goal: Goal::General,
            experience: Experience::Some,
            equipment: vec![Equipment::Bodyweight],
            minutes: 30,
            days_per_week: 3,
            limits: Vec::new(),
            units: Units::Lb,
            notes: String::new(),
            voice: true,
            headset_controls: true,
        }
    }
}

impl Profile {
    pub fn has(&self, e: Equipment) -> bool {
        e == Equipment::Bodyweight || self.equipment.contains(&e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Focus {
    /// Violet picks from what you did lately.
    #[default]
    Auto,
    Full,
    Upper,
    Lower,
    Push,
    Pull,
    Core,
    Cardio,
    Mobility,
}

impl Focus {
    pub const ALL: [Focus; 9] =
        [Focus::Auto, Focus::Full, Focus::Upper, Focus::Lower, Focus::Push, Focus::Pull, Focus::Core, Focus::Cardio, Focus::Mobility];
    pub fn label(self) -> &'static str {
        match self {
            Focus::Auto => "Violet picks",
            Focus::Full => "Full body",
            Focus::Upper => "Upper body",
            Focus::Lower => "Legs",
            Focus::Push => "Push",
            Focus::Pull => "Pull",
            Focus::Core => "Core",
            Focus::Cardio => "Cardio",
            Focus::Mobility => "Mobility",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Energy {
    Low,
    #[default]
    Normal,
    High,
}

impl Energy {
    pub const ALL: [Energy; 3] = [Energy::Low, Energy::Normal, Energy::High];
    pub fn label(self) -> &'static str {
        match self {
            Energy::Low => "Low",
            Energy::Normal => "Normal",
            Energy::High => "Fired up",
        }
    }
}

/// Today's request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Ask {
    pub focus: Focus,
    pub minutes: u16,
    pub energy: Energy,
    /// Free words, e.g. from Violet by voice: "30 minutes, legs, no jumping".
    pub note: String,
    /// When re-asking: what to change ("easier", "swap X", "shorter").
    pub change: String,
}

/// What one set asks for.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Work {
    /// A rep range; `min == max` for a fixed count.
    Reps { min: u16, max: u16 },
    /// A timed effort (plank, intervals, carries), seconds.
    Time { secs: u16 },
}

impl Work {
    /// "8–10 reps", "10 reps", "45 s".
    pub fn label(&self) -> String {
        match *self {
            Work::Reps { min, max } if min == max => format!("{min} reps"),
            Work::Reps { min, max } => format!("{min}\u{2013}{max} reps"),
            Work::Time { secs } if secs >= 120 && secs % 60 == 0 => format!("{} min", secs / 60),
            Work::Time { secs } => format!("{secs} s"),
        }
    }
    pub fn is_timed(&self) -> bool {
        matches!(self, Work::Time { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exercise {
    pub name: String,
    /// The library's id when the name matched one (library.rs).
    #[serde(default)]
    pub key: Option<String>,
    /// Straight sets. In a superset or circuit block the block's `rounds` count instead.
    pub sets: u8,
    pub work: Work,
    /// Per set, in the profile's units; None = bodyweight.
    #[serde(default)]
    pub load: Option<f32>,
    /// Each side counts separately (lunges, single-arm rows).
    #[serde(default)]
    pub per_side: bool,
    /// Rest after each set (or after this exercise in a round), seconds.
    pub rest_secs: u16,
    /// One short form cue, spoken when the exercise starts ("Chest up, sit back").
    #[serde(default)]
    pub cue: String,
    /// Target effort, RPE 1-10.
    #[serde(default)]
    pub rpe: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Warmup,
    /// Straight sets: every set of A, then every set of B.
    Straight,
    /// A then B (then C), `rounds` times.
    Superset,
    /// A, B, C, D ... `rounds` times, little rest inside a round.
    Circuit,
    Cooldown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub name: String,
    pub kind: BlockKind,
    /// Superset and circuit: rounds; warmup, straight and cooldown: 1.
    pub rounds: u8,
    /// Superset and circuit: rest after each round, seconds.
    #[serde(default)]
    pub round_rest_secs: u16,
    pub exercises: Vec<Exercise>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// Planned by companion Violet; `model` as the Mac named it.
    Violet { model: String },
    /// Built on the phone (Violet unreachable), from the library.
    Local,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub title: String,
    /// Violet's one or two sentences: why this workout today.
    pub summary: String,
    /// Estimated minutes, computed by `planner::estimate_minutes`.
    pub minutes: u16,
    /// 1 (easy) to 5 (max).
    pub intensity: u8,
    pub blocks: Vec<Block>,
    pub source: Source,
    pub created_ms: u64,
    pub ask: Ask,
}

/// How a finished exercise felt, asked once after its last set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Easy,
    Good,
    Hard,
    Max,
}

impl Effort {
    pub const ALL: [Effort; 4] = [Effort::Easy, Effort::Good, Effort::Hard, Effort::Max];
    pub fn label(self) -> &'static str {
        match self {
            Effort::Easy => "Easy",
            Effort::Good => "Good",
            Effort::Hard => "Hard",
            Effort::Max => "All out",
        }
    }
    /// Roughly the RPE it stands for.
    pub fn rpe(self) -> f32 {
        match self {
            Effort::Easy => 6.0,
            Effort::Good => 7.5,
            Effort::Hard => 9.0,
            Effort::Max => 10.0,
        }
    }
}

/// One set as done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetLog {
    pub block: usize,
    pub exercise: usize,
    pub name: String,
    /// 1-based set (or round) number.
    pub set: u8,
    pub target: Work,
    /// Reps done (reps work); None when skipped or timed.
    #[serde(default)]
    pub reps: Option<u16>,
    /// Seconds worked (timed work).
    #[serde(default)]
    pub secs: Option<u16>,
    #[serde(default)]
    pub load: Option<f32>,
    #[serde(default)]
    pub skipped: bool,
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionLog {
    pub plan_id: String,
    pub title: String,
    pub focus: Focus,
    pub started_ms: u64,
    pub ended_ms: u64,
    pub sets: Vec<SetLog>,
    /// (exercise name, effort).
    #[serde(default)]
    pub efforts: Vec<(String, Effort)>,
    /// Every set done or skipped (not ended early).
    pub completed: bool,
    #[serde(default)]
    pub units: Units,
    /// Violet's few words afterwards, when it answered.
    #[serde(default)]
    pub debrief: Option<String>,
}
