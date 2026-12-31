//! The phone's own exercise library: names, aliases, what each needs, a form
//! cue and sensible defaults. Violet plans with free names; `find` matches
//! them here so the app can fill in cues, per-side and timing, check
//! equipment and limits, and offer swaps. The offline planner
//! (`planner::local`) builds only from this list.
//!
//! Cues are spoken by the coach as an exercise starts, so each is one short
//! sentence of at most 60 characters.
use crate::model::{Equipment, Limit, Profile};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pattern {
    Squat,
    Hinge,
    Lunge,
    PushHorizontal,
    PushVertical,
    PullHorizontal,
    PullVertical,
    Core,
    Carry,
    Cardio,
    Mobility,
}

impl Pattern {
    /// Squat, hinge and lunge: the patterns that load the legs.
    pub fn lower_body(self) -> bool {
        matches!(self, Pattern::Squat | Pattern::Hinge | Pattern::Lunge)
    }

    /// Patterns close enough to stand in for this one when nothing of the
    /// same pattern fits.
    fn related(self) -> &'static [Pattern] {
        use Pattern::*;
        match self {
            Squat => &[Lunge, Hinge],
            Hinge => &[Squat, Lunge],
            Lunge => &[Squat, Hinge],
            PushHorizontal => &[PushVertical],
            PushVertical => &[PushHorizontal],
            PullHorizontal => &[PullVertical],
            PullVertical => &[PullHorizontal],
            Core => &[Carry],
            Carry => &[Core],
            Cardio => &[],
            Mobility => &[],
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    /// Other names Violet or people use, lower case.
    pub aliases: &'static [&'static str],
    pub pattern: Pattern,
    /// Needs every one of these (Bodyweight = nothing).
    pub needs: &'static [Equipment],
    /// Hard on these; avoided when the profile lists them.
    pub stresses: &'static [Limit],
    /// 1 easy .. 3 hard.
    pub level: u8,
    pub timed: bool,
    pub per_side: bool,
    pub cue: &'static str,
}

/// Warm-up moves, in the order the offline planner prefers them.
pub const WARMUPS: &[&str] = &[
    "worlds_greatest_stretch",
    "cat_cow",
    "arm_circles",
    "leg_swings",
    "hip_90_90",
    "band_pull_apart",
    "inchworm",
    "glute_bridge",
    "open_book",
    "jumping_jacks",
    "march_in_place",
    "easy_bike",
];

/// Cool-down stretches, in the order the offline planner prefers them.
pub const COOLDOWNS: &[&str] = &[
    "childs_pose",
    "hamstring_stretch",
    "hip_flexor_stretch",
    "figure_four_stretch",
    "chest_stretch",
    "pigeon_stretch",
    "hip_90_90",
    "cat_cow",
    "downward_dog",
];

use Equipment as Q;
use Limit as L;
use Pattern as P;

#[allow(clippy::too_many_arguments)]
const fn e(
    id: &'static str,
    name: &'static str,
    aliases: &'static [&'static str],
    pattern: Pattern,
    needs: &'static [Equipment],
    stresses: &'static [Limit],
    level: u8,
    timed: bool,
    per_side: bool,
    cue: &'static str,
) -> Entry {
    Entry { id, name, aliases, pattern, needs, stresses, level, timed, per_side, cue }
}

const R: bool = false; // reps
const T: bool = true; // timed
const ONE: bool = false; // both sides at once
const EACH: bool = true; // per side

static ENTRIES: &[Entry] = &[
    // Squat
    e("bodyweight_squat", "Bodyweight squat", &["air squat", "squat", "bodyweight squats", "free squat"], P::Squat, &[], &[], 1, R, ONE, "Chest up, sit back, knees out over your toes"),
    e("box_squat", "Box squat", &["bench squat", "squat to bench", "squat to box", "sit to stand"], P::Squat, &[Q::Bench], &[], 1, R, ONE, "Sit back to the bench, then drive up tall"),
    e("goblet_squat", "Goblet squat", &["dumbbell goblet squat", "dumbbell squat"], P::Squat, &[Q::Dumbbells], &[], 1, R, ONE, "Hold it at your chest, sit between your heels"),
    e("kb_goblet_squat", "Kettlebell goblet squat", &["kettlebell squat"], P::Squat, &[Q::Kettlebell], &[], 1, R, ONE, "Bell at your chest, elbows inside your knees"),
    e("back_squat", "Back squat", &["barbell back squat", "barbell squat", "high bar squat", "low bar squat"], P::Squat, &[Q::Barbell], &[L::Knees, L::LowerBack], 3, R, ONE, "Brace hard, sit down between your hips, drive up"),
    e("front_squat", "Front squat", &["barbell front squat"], P::Squat, &[Q::Barbell], &[L::Knees, L::Wrists], 3, R, ONE, "Elbows high, chest proud, sit straight down"),
    e("leg_press", "Leg press", &["machine leg press", "seated leg press"], P::Squat, &[Q::Machines], &[L::Knees], 1, R, ONE, "Feet flat, lower slowly, don't lock your knees"),
    e("jump_squat", "Jump squat", &["squat jump", "jumping squat"], P::Squat, &[], &[L::Knees], 2, R, ONE, "Sit back, explode up, land soft and quiet"),
    e("wall_sit", "Wall sit", &["wall squat hold"], P::Squat, &[], &[L::Knees], 1, T, ONE, "Back flat on the wall, thighs level, breathe"),
    // Hinge
    e("glute_bridge", "Glute bridge", &["bridge", "hip bridge", "floor bridge"], P::Hinge, &[], &[], 1, R, ONE, "Drive through your heels, squeeze at the top"),
    e("single_leg_glute_bridge", "Single-leg glute bridge", &["one leg glute bridge", "single leg bridge"], P::Hinge, &[], &[], 2, R, EACH, "Hips level, push through the planted heel"),
    e("hip_thrust", "Hip thrust", &["barbell hip thrust", "bench hip thrust"], P::Hinge, &[Q::Barbell, Q::Bench], &[], 2, R, ONE, "Chin tucked, ribs down, lock out with your glutes"),
    e("db_rdl", "Dumbbell Romanian deadlift", &["dumbbell rdl", "romanian deadlift", "stiff leg deadlift"], P::Hinge, &[Q::Dumbbells], &[L::LowerBack], 2, R, ONE, "Soft knees, push your hips back, flat back"),
    e("rdl", "Barbell Romanian deadlift", &["barbell rdl", "barbell romanian deadlift"], P::Hinge, &[Q::Barbell], &[L::LowerBack], 2, R, ONE, "Bar close to your legs, hips back, flat back"),
    e("deadlift", "Deadlift", &["barbell deadlift", "conventional deadlift"], P::Hinge, &[Q::Barbell], &[L::LowerBack], 3, R, ONE, "Brace, push the floor away, bar stays close"),
    e("single_leg_rdl", "Single-leg Romanian deadlift", &["single leg rdl", "dumbbell single leg rdl", "one leg deadlift"], P::Hinge, &[Q::Dumbbells], &[], 2, R, EACH, "Hips square, reach back with the free leg"),
    e("kb_swing", "Kettlebell swing", &["swing", "russian swing", "kettlebell swings"], P::Hinge, &[Q::Kettlebell], &[L::LowerBack], 2, R, ONE, "Snap your hips, let the bell float, arms loose"),
    e("good_morning", "Good morning", &["barbell good morning"], P::Hinge, &[Q::Barbell], &[L::LowerBack], 2, R, ONE, "Soft knees, hips back, keep your back flat"),
    e("band_pull_through", "Band pull-through", &["banded pull through", "cable pull through"], P::Hinge, &[Q::Bands], &[], 1, R, ONE, "Hips back, then snap forward and squeeze"),
    e("hamstring_curl", "Hamstring curl", &["leg curl", "lying leg curl", "seated leg curl", "machine hamstring curl"], P::Hinge, &[Q::Machines], &[], 1, R, ONE, "Curl smoothly, pause, lower under control"),
    // Lunge
    e("reverse_lunge", "Reverse lunge", &["bodyweight reverse lunge", "lunge", "back lunge"], P::Lunge, &[], &[L::Knees], 1, R, EACH, "Step back long, drop the back knee, stay tall"),
    e("db_reverse_lunge", "Dumbbell reverse lunge", &["dumbbell lunge", "weighted lunge"], P::Lunge, &[Q::Dumbbells], &[L::Knees], 2, R, EACH, "Step back long, front heel down, chest up"),
    e("walking_lunge", "Walking lunge", &["dumbbell walking lunge", "walking lunges"], P::Lunge, &[Q::Dumbbells], &[L::Knees], 2, R, EACH, "Long steps, back knee kisses the floor"),
    e("split_squat", "Bulgarian split squat", &["rear foot elevated split squat", "bulgarian squat", "dumbbell bulgarian split squat"], P::Lunge, &[Q::Dumbbells, Q::Bench], &[L::Knees], 3, R, EACH, "Most weight on the front foot, drop straight down"),
    e("step_up", "Step-up", &["bench step up", "box step up", "dumbbell step up"], P::Lunge, &[Q::Bench], &[L::Knees], 1, R, EACH, "Whole foot on the bench, drive up through the heel"),
    e("lateral_lunge", "Lateral lunge", &["side lunge", "cossack lunge"], P::Lunge, &[], &[L::Knees], 2, R, EACH, "Sit into one hip, other leg straight, chest up"),
    // Horizontal push
    e("push_up", "Push-up", &["press up", "pushup", "regular push up", "standard push up"], P::PushHorizontal, &[], &[L::Wrists], 2, R, ONE, "Body in one line, chest to the floor, elbows back"),
    e("incline_push_up", "Incline push-up", &["bench push up", "elevated push up", "hands elevated push up"], P::PushHorizontal, &[Q::Bench], &[L::Wrists], 1, R, ONE, "Hands on the bench, body straight, chest down"),
    e("knee_push_up", "Knee push-up", &["kneeling push up", "modified push up"], P::PushHorizontal, &[], &[L::Wrists], 1, R, ONE, "Hips in line with your knees, chest to the floor"),
    e("db_bench_press", "Dumbbell bench press", &["dumbbell chest press", "db press"], P::PushHorizontal, &[Q::Dumbbells, Q::Bench], &[], 2, R, ONE, "Shoulder blades pinched, lower to your chest"),
    e("db_floor_press", "Dumbbell floor press", &["floor press"], P::PushHorizontal, &[Q::Dumbbells], &[], 1, R, ONE, "Elbows touch the floor softly, press up together"),
    e("incline_db_press", "Incline dumbbell press", &["incline bench press", "incline dumbbell bench press"], P::PushHorizontal, &[Q::Dumbbells, Q::Bench], &[L::Shoulders], 2, R, ONE, "Low incline, elbows at 45, press over your chin"),
    e("bench_press", "Bench press", &["barbell bench press", "flat bench", "barbell bench"], P::PushHorizontal, &[Q::Barbell, Q::Bench], &[L::Shoulders], 3, R, ONE, "Feet planted, bar to mid chest, press back up"),
    e("chest_press_machine", "Chest press machine", &["machine chest press", "seated chest press"], P::PushHorizontal, &[Q::Machines], &[], 1, R, ONE, "Handles at mid chest, press out, slow return"),
    e("band_chest_press", "Band chest press", &["banded chest press", "band push"], P::PushHorizontal, &[Q::Bands], &[], 1, R, ONE, "Band behind your back, press straight forward"),
    e("bench_dip", "Bench dip", &["triceps dip", "chair dip", "dips"], P::PushHorizontal, &[Q::Bench], &[L::Shoulders, L::Wrists], 2, R, ONE, "Hips close to the bench, elbows straight back"),
    // Vertical push
    e("overhead_press", "Overhead press", &["barbell overhead press", "military press", "standing press", "strict press"], P::PushVertical, &[Q::Barbell], &[L::Shoulders, L::LowerBack], 3, R, ONE, "Squeeze your glutes, press up, head through"),
    e("db_shoulder_press", "Dumbbell shoulder press", &["dumbbell overhead press", "seated dumbbell press", "shoulder press"], P::PushVertical, &[Q::Dumbbells], &[L::Shoulders], 2, R, ONE, "Ribs down, press up and slightly in"),
    e("kb_press", "Kettlebell press", &["single arm kettlebell press", "kettlebell overhead press"], P::PushVertical, &[Q::Kettlebell], &[L::Shoulders], 2, R, EACH, "Bell in the rack, squeeze the fist, press up"),
    e("pike_push_up", "Pike push-up", &["pike press"], P::PushVertical, &[], &[L::Shoulders, L::Wrists], 2, R, ONE, "Hips high, lower your head between your hands"),
    e("band_overhead_press", "Band overhead press", &["banded shoulder press", "band shoulder press"], P::PushVertical, &[Q::Bands], &[L::Shoulders], 1, R, ONE, "Stand on the band, press up, ribs down"),
    e("shoulder_press_machine", "Shoulder press machine", &["machine shoulder press"], P::PushVertical, &[Q::Machines], &[L::Shoulders], 1, R, ONE, "Back against the pad, press up smoothly"),
    e("lateral_raise", "Lateral raise", &["dumbbell lateral raise", "side raise", "lat raise"], P::PushVertical, &[Q::Dumbbells], &[], 1, R, ONE, "Lead with your elbows, stop at shoulder height"),
    e("triceps_extension", "Overhead triceps extension", &["dumbbell triceps extension", "triceps extension", "skull crusher"], P::PushVertical, &[Q::Dumbbells], &[L::Shoulders], 1, R, ONE, "Elbows point forward, lower behind your head"),
    // Horizontal pull
    e("db_row", "Dumbbell row", &["single arm dumbbell row", "one arm row", "bent over dumbbell row"], P::PullHorizontal, &[Q::Dumbbells], &[], 1, R, EACH, "Flat back, pull the elbow to your hip"),
    e("chest_supported_row", "Chest-supported row", &["incline dumbbell row", "chest supported dumbbell row"], P::PullHorizontal, &[Q::Dumbbells, Q::Bench], &[], 1, R, ONE, "Chest on the pad, squeeze your shoulder blades"),
    e("barbell_row", "Barbell row", &["bent over row", "barbell bent over row", "pendlay row"], P::PullHorizontal, &[Q::Barbell], &[L::LowerBack], 2, R, ONE, "Hinge over, flat back, bar to your belly button"),
    e("kb_row", "Kettlebell row", &["single arm kettlebell row"], P::PullHorizontal, &[Q::Kettlebell], &[], 1, R, EACH, "Flat back, row the bell to your hip"),
    e("inverted_row", "Inverted row", &["bodyweight row", "australian pull up", "ring row"], P::PullHorizontal, &[Q::Barbell], &[], 2, R, ONE, "Body straight, pull your chest to the bar"),
    e("band_row", "Band row", &["banded row", "seated band row"], P::PullHorizontal, &[Q::Bands], &[], 1, R, ONE, "Sit tall, pull to your ribs, squeeze"),
    e("seated_cable_row", "Seated cable row", &["cable row", "machine row", "seated row"], P::PullHorizontal, &[Q::Machines], &[], 1, R, ONE, "Sit tall, pull to your belly, pause and squeeze"),
    e("band_pull_apart", "Band pull-apart", &["pull apart", "banded pull apart"], P::PullHorizontal, &[Q::Bands], &[], 1, R, ONE, "Arms straight, pull the band to your chest"),
    e("face_pull", "Band face pull", &["face pull", "cable face pull"], P::PullHorizontal, &[Q::Bands], &[], 1, R, ONE, "Pull to your forehead, thumbs back, elbows high"),
    e("reverse_fly", "Reverse fly", &["dumbbell reverse fly", "rear delt fly", "bent over fly"], P::PullHorizontal, &[Q::Dumbbells], &[], 1, R, ONE, "Hinge over, arms wide, squeeze your back"),
    e("db_curl", "Biceps curl", &["dumbbell curl", "bicep curl", "curl", "hammer curl"], P::PullHorizontal, &[Q::Dumbbells], &[], 1, R, ONE, "Elbows pinned, curl up, lower slowly"),
    e("renegade_row", "Renegade row", &["plank row"], P::PullHorizontal, &[Q::Dumbbells], &[L::Wrists, L::LowerBack], 3, R, EACH, "Wide feet, hips still, row without twisting"),
    // Vertical pull
    e("pull_up", "Pull-up", &["pullup", "chin up", "chinup", "chin-up"], P::PullVertical, &[Q::PullupBar], &[L::Shoulders], 3, R, ONE, "Dead hang, pull your chest to the bar"),
    e("negative_pull_up", "Negative pull-up", &["eccentric pull up", "pull up negative"], P::PullVertical, &[Q::PullupBar], &[L::Shoulders], 2, R, ONE, "Jump to the top, lower for a slow count of five"),
    e("lat_pulldown", "Lat pulldown", &["pulldown", "machine pulldown", "cable pulldown"], P::PullVertical, &[Q::Machines], &[], 1, R, ONE, "Chest up, pull the bar to your collarbone"),
    e("band_pulldown", "Band lat pulldown", &["banded pulldown", "band pulldown", "band lat pull down"], P::PullVertical, &[Q::Bands], &[], 1, R, ONE, "Arms up, pull your elbows down to your ribs"),
    e("dead_hang", "Dead hang", &["bar hang", "passive hang"], P::PullVertical, &[Q::PullupBar], &[], 1, T, ONE, "Relax your shoulders, breathe, hold on tight"),
    // Core
    e("plank", "Plank", &["front plank", "forearm plank", "elbow plank"], P::Core, &[], &[], 1, T, ONE, "Elbows under shoulders, squeeze glutes, breathe"),
    e("side_plank", "Side plank", &["side bridge"], P::Core, &[], &[], 2, T, EACH, "Hips high, body in one straight line"),
    e("dead_bug", "Dead bug", &["deadbug"], P::Core, &[], &[], 1, R, ONE, "Low back pressed down, reach opposite arm and leg"),
    e("bird_dog", "Bird dog", &["birddog"], P::Core, &[], &[], 1, R, EACH, "Reach long, hips level, pause at the top"),
    e("hollow_hold", "Hollow hold", &["hollow body hold", "hollow body"], P::Core, &[], &[L::LowerBack], 2, T, ONE, "Low back glued down, arms and legs long"),
    e("russian_twist", "Russian twist", &["seated twist"], P::Core, &[], &[L::LowerBack], 2, R, ONE, "Lean back, chest tall, turn from your ribs"),
    e("crunch", "Crunch", &["sit up", "situp", "ab crunch"], P::Core, &[], &[L::Neck], 1, R, ONE, "Hands light on your head, ribs toward hips"),
    e("pallof_press", "Pallof press", &["band pallof press", "anti rotation press"], P::Core, &[Q::Bands], &[], 1, R, EACH, "Press straight out, don't let the band turn you"),
    e("hanging_knee_raise", "Hanging knee raise", &["hanging leg raise", "knee raise"], P::Core, &[Q::PullupBar], &[L::Shoulders], 2, R, ONE, "No swinging, curl your knees up to your chest"),
    e("bear_crawl", "Bear crawl", &["bear walk"], P::Core, &[], &[L::Wrists], 2, T, ONE, "Knees an inch off the floor, small quiet steps"),
    // Carry
    e("farmers_carry", "Farmer's carry", &["farmer carry", "farmers walk", "farmer walk", "dumbbell carry"], P::Carry, &[Q::Dumbbells], &[], 1, T, ONE, "Stand tall, shoulders down, quick short steps"),
    e("suitcase_carry", "Kettlebell suitcase carry", &["suitcase carry", "kettlebell carry", "suitcase walk"], P::Carry, &[Q::Kettlebell], &[], 2, T, EACH, "Don't lean, stay tall against the weight"),
    // Cardio
    e("jumping_jacks", "Jumping jacks", &["jumping jack", "star jumps"], P::Cardio, &[], &[], 1, T, ONE, "Light on your feet, arms all the way up"),
    e("march_in_place", "March in place", &["marching", "high knee march", "marching in place"], P::Cardio, &[], &[], 1, T, ONE, "Knees up to hip height, swing your arms"),
    e("shadow_boxing", "Shadow boxing", &["shadowboxing", "air punches"], P::Cardio, &[], &[], 1, T, ONE, "Stay on your toes, quick punches, breathe out"),
    e("high_knees", "High knees", &["high knee run", "running in place"], P::Cardio, &[], &[L::Knees], 2, T, ONE, "Drive your knees up, quick feet, arms pumping"),
    e("mountain_climbers", "Mountain climbers", &["mountain climber"], P::Cardio, &[], &[L::Wrists], 2, T, ONE, "Shoulders over hands, drive your knees fast"),
    e("skaters", "Skater hops", &["skater", "skater jumps", "speed skaters"], P::Cardio, &[], &[L::Knees], 2, T, ONE, "Leap side to side, land soft on one foot"),
    e("burpee", "Burpee", &["burpees", "squat thrust"], P::Cardio, &[], &[L::Knees, L::Wrists], 3, R, ONE, "Chest down, jump your feet in, stand and hop"),
    e("bike_intervals", "Bike intervals", &["bike sprints", "assault bike", "air bike", "spin bike", "cycling intervals"], P::Cardio, &[Q::Cardio], &[], 2, T, ONE, "Push hard, steady cadence, breathe"),
    e("rower", "Rowing intervals", &["row", "rowing", "rowing machine", "erg", "row erg"], P::Cardio, &[Q::Cardio], &[], 2, T, ONE, "Legs, then lean, then arms, smooth and strong"),
    e("incline_walk", "Incline walk", &["treadmill walk", "incline treadmill walk", "uphill walk"], P::Cardio, &[Q::Cardio], &[], 1, T, ONE, "Tall posture, let go of the rails, steady pace"),
    e("treadmill_run", "Treadmill run", &["run", "running", "jog", "treadmill intervals"], P::Cardio, &[Q::Cardio], &[L::Knees], 2, T, ONE, "Relaxed shoulders, quick light steps"),
    e("easy_bike", "Easy bike", &["bike warm up", "easy cycle", "bike"], P::Cardio, &[Q::Cardio], &[], 1, T, ONE, "Easy pace, just warming up"),
    // Mobility, warm-up and cool-down
    e("worlds_greatest_stretch", "World's greatest stretch", &["worlds greatest stretch", "lunge with rotation", "spiderman lunge rotation"], P::Mobility, &[], &[], 1, R, EACH, "Long lunge, elbow down, then rotate up to the sky"),
    e("cat_cow", "Cat-cow", &["cat camel", "cat and cow", "cat cow stretch"], P::Mobility, &[], &[], 1, R, ONE, "Round your back, then arch, slow with your breath"),
    e("arm_circles", "Arm circles", &["arm circle", "shoulder circles"], P::Mobility, &[], &[], 1, T, ONE, "Small circles growing big, then reverse"),
    e("leg_swings", "Leg swings", &["leg swing", "hip swings"], P::Mobility, &[], &[], 1, R, EACH, "Hold on to something, swing loose and easy"),
    e("hip_90_90", "Hip 90/90", &["90 90", "90 90 stretch", "hip switches", "90 90 hip switch"], P::Mobility, &[], &[], 1, T, ONE, "Sit tall, switch knees side to side slowly"),
    e("inchworm", "Inchworm", &["inch worm", "walkout"], P::Mobility, &[], &[L::Wrists], 1, R, ONE, "Walk your hands out to a plank, then back"),
    e("open_book", "Open book", &["thoracic rotation", "side lying rotation", "t spine rotation"], P::Mobility, &[], &[], 1, R, EACH, "Knees stacked, open your arm and follow it"),
    e("childs_pose", "Child's pose", &["child pose", "childs pose stretch"], P::Mobility, &[], &[], 1, T, ONE, "Knees wide, sink your hips back, breathe slow"),
    e("hamstring_stretch", "Hamstring stretch", &["standing hamstring stretch", "seated hamstring stretch"], P::Mobility, &[], &[], 1, T, EACH, "Long spine, hinge forward until you feel it"),
    e("hip_flexor_stretch", "Kneeling hip flexor stretch", &["hip flexor stretch", "couch stretch", "half kneeling stretch"], P::Mobility, &[], &[], 1, T, EACH, "Tuck your hips under, squeeze the back glute"),
    e("figure_four_stretch", "Figure-four stretch", &["figure four", "supine figure four", "glute stretch"], P::Mobility, &[], &[], 1, T, EACH, "Ankle over knee, pull the leg in gently"),
    e("chest_stretch", "Doorway chest stretch", &["chest stretch", "doorway stretch", "pec stretch"], P::Mobility, &[], &[], 1, T, EACH, "Forearm on the frame, step through gently"),
    e("pigeon_stretch", "Pigeon stretch", &["pigeon pose", "pigeon"], P::Mobility, &[], &[L::Knees], 1, T, EACH, "Square your hips, sink down, breathe into it"),
    e("downward_dog", "Downward dog", &["down dog", "downward facing dog"], P::Mobility, &[], &[L::Wrists, L::Shoulders], 1, T, ONE, "Hips high, press the floor away, heels down"),
    e("deep_squat_hold", "Deep squat hold", &["squat hold", "deep squat", "goblet squat hold"], P::Mobility, &[], &[L::Knees], 1, T, ONE, "Heels down, elbows push your knees out"),
];

/// Every entry (some 100).
pub fn all() -> &'static [Entry] {
    ENTRIES
}

/// The entry with this id.
pub fn get(id: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.id == id)
}

/// The entry a free name means (case, plurals, "DB"/"KB", word order tolerated), if any.
///
/// First an exact match of the normalised words against each entry's id,
/// name and aliases; then the entry whose words overlap most (Dice score at
/// least 0.6, ties to the shorter name).
pub fn find(name: &str) -> Option<&'static Entry> {
    let words = normalise(name);
    if words.is_empty() {
        return None;
    }
    let index = index();
    if let Some((_, i)) = index.iter().find(|(w, _)| *w == words) {
        return Some(&ENTRIES[*i]);
    }
    let mut best: Option<(f32, usize, usize)> = None;
    for (w, i) in index {
        let common = w.iter().filter(|t| words.contains(t)).count();
        if common == 0 {
            continue;
        }
        let score = 2.0 * common as f32 / (w.len() + words.len()) as f32;
        let better = match best {
            None => true,
            Some((s, _, len)) => score > s + 1e-6 || ((score - s).abs() <= 1e-6 && w.len() < len),
        };
        if better {
            best = Some((score, *i, w.len()));
        }
    }
    best.filter(|(s, _, _)| *s >= 0.6).map(|(_, i, _)| &ENTRIES[i])
}

/// Whether the profile can do it: equipment present, no listed limit stressed.
pub fn fits(e: &Entry, p: &Profile) -> bool {
    e.needs.iter().all(|q| p.has(*q)) && !e.stresses.iter().any(|l| p.limits.contains(l))
}

/// Up to `n` swaps for `id` that fit the profile: same pattern first, nearest level.
/// Related patterns (squat for lunge, row for pull-down) follow when the
/// same pattern runs out.
pub fn alternatives(id: &str, p: &Profile, n: usize) -> Vec<&'static Entry> {
    let Some(of) = get(id) else { return Vec::new() };
    let mut out: Vec<&'static Entry> = Vec::new();
    for pattern in std::iter::once(of.pattern).chain(of.pattern.related().iter().copied()) {
        let mut same: Vec<&'static Entry> =
            ENTRIES.iter().filter(|e| e.pattern == pattern && e.id != of.id && fits(e, p)).collect();
        // Stable: library order breaks ties.
        same.sort_by_key(|e| (e.timed != of.timed, loadable(e) != loadable(of), e.level.abs_diff(of.level)));
        out.extend(same);
        if out.len() >= n {
            break;
        }
    }
    out.truncate(n);
    out
}

/// Whether it takes a load: dumbbells, a bar, a bell or a machine.
pub fn loadable(e: &Entry) -> bool {
    e.needs.iter().any(|q| matches!(q, Equipment::Dumbbells | Equipment::Kettlebell | Equipment::Barbell | Equipment::Machines))
}

/// The words of a name, normalised: lower case, no punctuation, singular,
/// abbreviations spelled out, filler dropped, sorted.
pub fn normalise(name: &str) -> Vec<String> {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else if c == '\'' || c == '\u{2019}' { '\0' } else { ' ' })
        .filter(|c| *c != '\0')
        .collect();
    let mut out: Vec<String> = Vec::new();
    for raw in cleaned.split_whitespace() {
        for word in expand(raw) {
            let w = singular(word);
            if !FILLER.contains(&w.as_str()) && !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out.sort();
    out
}

const FILLER: &[&str] = &["a", "an", "the", "with", "and", "on", "of", "to", "x", "per", "each", "your", "in"];

/// Abbreviations and joined words, spelled out.
fn expand(word: &str) -> Vec<&str> {
    match word {
        "db" | "dbs" | "dumbell" | "dumbells" => vec!["dumbbell"],
        "kb" | "kbs" => vec!["kettlebell"],
        "bb" => vec!["barbell"],
        "bw" => vec!["bodyweight"],
        "ohp" => vec!["overhead", "press"],
        "sl" => vec!["single", "leg"],
        "one" | "1" => vec!["single"],
        "pushup" | "pushups" => vec!["push", "up"],
        "pullup" | "pullups" => vec!["pull", "up"],
        "chinup" | "chinups" => vec!["chin", "up"],
        "situp" | "situps" => vec!["sit", "up"],
        "stepup" | "stepups" => vec!["step", "up"],
        "pulldown" | "pulldowns" => vec!["pull", "down"],
        "deadbug" | "deadbugs" => vec!["dead", "bug"],
        "birddog" | "birddogs" => vec!["bird", "dog"],
        "farmer" | "farmers" => vec!["farmer"],
        "bicep" => vec!["biceps"],
        "tricep" => vec!["triceps"],
        _ => vec![word],
    }
}

/// "presses" -> "press", "flies" -> "fly", "lunges" -> "lunge"; "press",
/// "biceps" and "triceps" stay.
fn singular(word: &str) -> String {
    const KEEP: &[&str] = &["biceps", "triceps", "abs", "press", "glutes"];
    if KEEP.contains(&word) || word.len() < 3 || word.chars().all(|c| c.is_ascii_digit()) {
        return match word {
            "glutes" => "glute".into(),
            _ => word.into(),
        };
    }
    if let Some(stem) = word.strip_suffix("ies") {
        if stem.len() >= 2 {
            return format!("{stem}y");
        }
    }
    for suffix in ["sses", "ches", "shes", "xes"] {
        if word.ends_with(suffix) {
            return word[..word.len() - 2].into();
        }
    }
    if word.ends_with('s') && !word.ends_with("ss") && !word.ends_with("us") {
        return word[..word.len() - 1].into();
    }
    word.into()
}

/// Every entry's id, name and aliases, normalised once.
fn index() -> &'static [(Vec<String>, usize)] {
    static INDEX: OnceLock<Vec<(Vec<String>, usize)>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut out = Vec::new();
        for (i, e) in ENTRIES.iter().enumerate() {
            let id = e.id.replace('_', " ");
            for name in [e.name, id.as_str()].into_iter().chain(e.aliases.iter().copied()) {
                let words = normalise(name);
                if !words.is_empty() && !out.iter().any(|(w, _): &(Vec<String>, usize)| *w == words) {
                    out.push((words, i));
                }
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Profile;

    fn id(name: &str) -> Option<&'static str> {
        find(name).map(|e| e.id)
    }

    #[test]
    fn library_is_consistent() {
        let mut ids = std::collections::HashSet::new();
        for e in all() {
            assert!(ids.insert(e.id), "duplicate id {}", e.id);
            assert!(e.cue.len() <= 60, "{} cue too long", e.id);
            assert!(!e.cue.is_empty() && (1..=3).contains(&e.level), "{}", e.id);
            assert!(e.aliases.iter().all(|a| a.chars().all(|c| !c.is_uppercase())), "{} alias case", e.id);
            // Every name finds its own entry.
            assert_eq!(id(e.name), Some(e.id), "{}", e.name);
        }
        assert!(all().len() >= 70);
        for q in Equipment::ALL {
            assert!(all().iter().any(|e| e.needs.contains(&q) || q == Equipment::Bodyweight && e.needs.is_empty()), "{q:?}");
        }
        for p in [
            Pattern::Squat,
            Pattern::Hinge,
            Pattern::Lunge,
            Pattern::PushHorizontal,
            Pattern::PushVertical,
            Pattern::PullHorizontal,
            Pattern::PullVertical,
            Pattern::Core,
            Pattern::Carry,
            Pattern::Cardio,
            Pattern::Mobility,
        ] {
            assert!(all().iter().any(|e| e.pattern == p), "{p:?}");
        }
        for w in WARMUPS.iter().chain(COOLDOWNS) {
            assert!(get(w).is_some(), "{w}");
        }
    }

    #[test]
    fn finds_messy_names() {
        assert_eq!(id("DB Bench Press"), Some("db_bench_press"));
        assert_eq!(id("dumbbell bench presses"), Some("db_bench_press"));
        assert_eq!(id("Bench Press, Dumbbell"), Some("db_bench_press"));
        assert_eq!(id("Barbell bench press"), Some("bench_press"));
        assert_eq!(id("KB swings"), Some("kb_swing"));
        assert_eq!(id("Kettlebell Swings!"), Some("kb_swing"));
        assert_eq!(id("push-ups"), Some("push_up"));
        assert_eq!(id("Pushups"), Some("push_up"));
        assert_eq!(id("pull ups"), Some("pull_up"));
        assert_eq!(id("World’s Greatest Stretch"), Some("worlds_greatest_stretch"));
        assert_eq!(id("90/90 hip switches"), Some("hip_90_90"));
        assert_eq!(id("child's pose"), Some("childs_pose"));
        assert_eq!(id("Cat-Cow"), Some("cat_cow"));
        assert_eq!(id("band pull aparts"), Some("band_pull_apart"));
        assert_eq!(id("BB back squat"), Some("back_squat"));
        assert_eq!(id("RDL"), Some("rdl"));
        assert_eq!(id("DB RDLs"), Some("db_rdl"));
        assert_eq!(id("Goblet Squats (dumbbell)"), Some("goblet_squat"));
        assert_eq!(id("kettlebell goblet squat"), Some("kb_goblet_squat"));
        assert_eq!(id("Farmers walk"), Some("farmers_carry"));
        assert_eq!(id("OHP"), Some("overhead_press"));
        assert_eq!(id("Rear-delt flies"), Some("reverse_fly"));
        assert_eq!(id("Bulgarian split squats"), Some("split_squat"));
        // Close variants land on the base move.
        assert_eq!(id("Decline push-up"), Some("push_up"));
        assert_eq!(id("Paused barbell back squat"), Some("back_squat"));
        // Unknown things are not forced onto something.
        assert_eq!(id("Turkish get-up"), None);
        assert_eq!(id("Plank shoulder taps"), None);
        assert_eq!(id(""), None);
        assert_eq!(id("!!!"), None);
    }

    #[test]
    fn fits_checks_equipment_and_limits() {
        let mut p = Profile { equipment: vec![Equipment::Bodyweight, Equipment::Dumbbells], ..Profile::default() };
        assert!(fits(get("goblet_squat").unwrap(), &p));
        assert!(!fits(get("back_squat").unwrap(), &p));
        assert!(!fits(get("db_bench_press").unwrap(), &p)); // needs a bench too
        assert!(fits(get("jump_squat").unwrap(), &p));
        p.limits = vec![Limit::Knees];
        assert!(!fits(get("jump_squat").unwrap(), &p));
        p.limits = vec![Limit::Wrists];
        assert!(!fits(get("push_up").unwrap(), &p));
        // Bodyweight is always there, even when the list forgets it.
        p.equipment.clear();
        assert!(fits(get("glute_bridge").unwrap(), &p));
    }

    #[test]
    fn alternatives_prefer_same_pattern_and_fit() {
        let p = Profile {
            equipment: vec![Equipment::Dumbbells, Equipment::Bench],
            limits: vec![Limit::Knees],
            ..Profile::default()
        };
        let alts = alternatives("back_squat", &p, 3);
        assert_eq!(alts.len(), 3);
        assert!(alts.iter().all(|e| fits(e, &p) && e.id != "back_squat"));
        assert_eq!(alts[0].pattern, Pattern::Squat);
        let alts = alternatives("pull_up", &p, 2);
        assert!(alts.iter().all(|e| matches!(e.pattern, Pattern::PullVertical | Pattern::PullHorizontal)));
        assert!(!alts.is_empty());
        assert!(alternatives("no_such_thing", &p, 3).is_empty());
    }
}
