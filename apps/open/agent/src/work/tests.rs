use super::*;
use serde_json::json;

fn at(t: Instant, s: u64) -> Instant {
    t + Duration::from_secs(s)
}
fn shown(s: &Steps, now: Instant) -> Vec<String> {
    s.rows(now).map(|(text, d, done)| format!("{text} {}{}", took(d, !done), if done { "" } else { " …" })).collect()
}

#[test]
fn the_macs_steps_keep_their_times() {
    let t = at(Instant::now(), 100);
    let rows = json!([{"text": "Reading the code", "s": 9}, {"text": "Writing  main.rs\n", "s": 80, "diff": ["- a", "+ b"]}, {"text": "Building it", "s": 12}, {"s": 3}]);
    let s = Steps::read(&rows, true, t).unwrap();
    assert_eq!(shown(&s, at(t, 3)), ["Reading the code 9 s", "Writing main.rs 1:20", "Building it 0:15 …"]);
    assert_eq!((s.doing(), s.len(), s.total(t).as_secs()), (Some("Building it"), 3, 101));
    assert_eq!((s.lines(0).len(), s.lines(1), s.lines(9).len()), (0, &["- a".to_string(), "+ b".into()][..], 0));
    let ended = Steps::read(&rows, false, t).unwrap();
    assert_eq!((ended.doing(), shown(&ended, at(t, 500)).pop().unwrap().as_str()), (None, "Building it 12 s"));
    assert!(Steps::read(&Value::Null, true, t).is_none(), "an older Mac");
}

#[test]
fn what_is_heard_is_timed_here() {
    let t = Instant::now();
    let mut s = Steps::default();
    s.now("Reading the code", t);
    s.now("Reading the code", at(t, 4));
    s.now("Building it", at(t, 9));
    assert_eq!(shown(&s, at(t, 21)), ["Reading the code 9 s", "Building it 0:12 …"]);
    s.end(at(t, 30));
    assert_eq!((s.doing(), long(s.total(at(t, 999)))), (None, "30 seconds".into()));
    // after its end it can begin again, with the same words
    s.now("Building it", at(t, 40));
    assert_eq!(s.len(), 3);
    for n in 0..60 {
        s.now(&format!("step {n}"), at(t, 41 + n));
    }
    assert_eq!(s.len(), MOST);
}

/// Everything the Mac says by itself (BuildStep.plain), and what others wrote of their work.
#[test]
fn a_step_says_whether_something_is_being_made() {
    for step in ["Waiting its turn", "Starting", "Reading the code", "Looking something up", "Fetching it from GitHub", "Opening the change", "Thinking", "Planning the page", "I'm looking at how the drops are drawn", "I’ll read the files first", "Let me check what is there", "Now exploring the project", "Searching for the tides", "Analysing the picture", "Read three files", "Found the place", "Queued", "Preparing", "Comparing both"] {
        assert_eq!(does(step, false), Does::Looks, "{step}");
        assert_eq!(does(step, true), Does::Makes, "{step}, and it changed something by that");
    }
    for step in ["Working on it", "Using get photos", "Making it", "Continuing", "Building it", "Building it again", "Testing it", "Trying it on a test phone", "Running the tests", "…", ""] {
        assert_eq!(does(step, false), Does::Works, "{step}");
    }
    for step in ["Writing main.rs", "Writing main.rs and lib.rs", "Writing 4 files", "Writing it", "Building the page", "Saving the change", "Handing it over", "Putting its server online", "Putting it on your phone", "Drawing the timer", "Putting the drops on the left", "Making the drops larger", "Planting the seeds", "Seeding the garden", "Listening to the tap", "I'm drawing the curve", "Fixing what the check found", "Ready to install"] {
        assert_eq!(does(step, false), Does::Makes, "{step}");
    }
}

/// The Mac tells the last twelve steps; all of it took longer. (A real build of 26 December: "Worked for 28 seconds", and it was a minute and a half.)
#[test]
fn what_took_its_time_counts_when_it_is_not_told_any_more() {
    let t = Instant::now();
    let told = |all: &[(&str, u64)]| Steps::read(&json!(all.iter().map(|(text, s)| json!({"text": text, "s": s})).collect::<Vec<_>>()), false, t).unwrap();
    let mut a = told(&[("Starting", 5), ("Reading the code", 50), ("Writing main.rs", 10)]);
    assert_eq!(a.total(t).as_secs(), 65);
    let mut b = told(&[("Reading the code", 50), ("Writing main.rs", 12), ("Building it", 8)]);
    b.follow(&a);
    assert_eq!(b.total(t).as_secs(), 75, "the first is not in the list any more");
    let mut c = told(&[("Building it", 9), ("Testing it", 20)]);
    c.follow(&b);
    assert_eq!(c.total(t).as_secs(), 5 + 50 + 12 + 9 + 20);
    // told once more it stays so; and a list that has nothing of the one before comes after all of that
    let mut d = told(&[("Building it", 9), ("Testing it", 20)]);
    d.follow(&c);
    assert_eq!(d.total(t), c.total(t));
    a = told(&[("Putting it on your phone", 3)]);
    a.follow(&d);
    assert_eq!(a.total(t).as_secs(), 99);
}

/// Nobody who only wants an app reads the name of a file; whoever looks for more finds it in the list of the steps.
#[test]
fn no_step_names_a_file() {
    for (step, says) in [
        ("Writing main.rs", "Writing the code"),
        ("Writing main.rs and lib.rs", "Writing the code"),
        ("Writing 4 files", "Writing the code"),
        ("Using emulator apps install", "Trying it on a test phone"),
        ("Using emulator screenshot", "Trying it on a test phone"),
        ("Using get photos", "Getting photos"),
        ("Using workspace status", "Working on it"),
        ("Using Tea Timer to see how it rings", "Using Tea Timer to see how it rings"),
        ("Writing it", "Writing it"),
        ("Editing `apps/open/coin/src/main.rs`", "Editing the code"),
        ("Updating the Cargo.toml file", "Updating the code"),
        ("Fixing the edge in src/coin.rs, src/draw.rs and 3 others", "Fixing the edge in the code"),
        ("Reading apps/open/agent/src", "Reading the code"),
        ("Looking at Makefile, then building", "Looking at the code, then building"),
        ("Drawing heads.png and tails.png", "Drawing the pictures"),
        ("Drawing the icon.svg file", "Drawing the picture"),
        ("Adding flip.wav", "Adding the sound"),
        ("Reading README.md", "Reading the text"),
        // what is no file stays as it is
        ("Fetching github.com/Leanderlorenzo/violet-droplet-volume", "Fetching github.com/Leanderlorenzo/violet-droplet-volume"),
        ("Moving to version 1.2", "Moving to version 1.2"),
        ("Drawing heads and/or tails 24/7", "Drawing heads and/or tails 24/7"),
        ("Trying it on a test phone", "Trying it on a test phone"),
        ("Putting the drops on the left, e.g. below", "Putting the drops on the left, e.g. below"),
    ] {
        assert_eq!(plainly(step), says, "{step}");
    }
    let t = Instant::now();
    let s = Steps::read(&json!([{"text": "Reading main.rs", "s": 3}, {"text": "Writing main.rs", "s": 9}, {"text": "Writing lib.rs", "s": 2}]), true, t).unwrap();
    assert_eq!((s.doing(), s.said().collect::<Vec<_>>()), (Some("Writing the code"), vec![("Reading the code", true), ("Writing the code", true), ("Writing the code", false)]));
    assert_eq!(s.rows(t).map(|r| r.0.to_string()).collect::<Vec<_>>(), ["Reading main.rs", "Writing main.rs", "Writing lib.rs"], "the list has them");
}

#[test]
fn it_is_made_from_the_first_step_that_makes_something() {
    let t = Instant::now();
    let mut s = Steps::default();
    assert_eq!(s.makes_from(t), None);
    for (n, step) in ["Starting", "Reading the code", "Looking something up"].into_iter().enumerate() {
        s.now(step, at(t, n as u64 * 40));
    }
    assert_eq!((s.makes_from(at(t, 500)), far(&s, at(t, 81)) < 0.1), (None, true), "however long it reads");
    s.now("Writing main.rs", at(t, 500));
    assert_eq!(s.makes_from(at(t, 500)), Some(3));
    assert!((far(&s, at(t, 500)) - 0.06).abs() < 0.001 && far(&s, at(t, 520)) > 0.1, "and only from there on it grows");
    // (a real build of 26 December: it was built before a line was written, and that is not yet making it)
    let mut s = Steps::default();
    for (n, step) in ["Starting", "Building it", "Reading the code", "Building it", "Reading the code", "Writing main.rs"].into_iter().enumerate() {
        assert_eq!(s.makes_from(at(t, n as u64 * 6)), None, "before {step}");
        s.now(step, at(t, n as u64 * 6));
    }
    assert_eq!((s.makes_from(at(t, 31)), s.doing()), (Some(5), Some("Writing the code")));
    // a Mac that says nothing more than that it is at work: after a while that is taken for it
    let mut s = Steps::default();
    s.now("Waiting its turn", t);
    s.now("Making it", at(t, 100));
    assert_eq!([100, 119, 120, 900].map(|n| s.makes_from(at(t, n))), [None, None, Some(1), Some(1)]);
}

#[test]
fn it_goes_on_with_every_step_and_is_never_finished_by_itself() {
    // (told: a step every ten seconds; not told: one step for as long as it takes)
    let begun = Instant::now();
    let (mut told, mut one) = (Steps::default(), Steps::default());
    one.now("Creating the app", begun);
    let mut all: Vec<(f32, f32)> = Vec::new();
    for n in 0..200 {
        let now = at(begun, n * 10);
        told.now(&format!("step {n}"), now);
        all.push((far(&told, now), far(&one, now)));
    }
    assert!(all[0].0 < 0.1 && all.windows(2).all(|w| w[1].0 >= w[0].0 && w[1].1 > w[0].1), "{all:?}");
    assert!(all[199].0 < 0.75 && all[199].1 < 0.75 && all[6].1 > 0.2 && all[30].1 > 0.5, "{all:?}");
    assert_eq!([1, 3, 12, 25].map(about), ["About a minute.", "About three minutes.", "About twelve minutes.", "About 25 minutes."]);
    assert_eq!([0, 59, 62, 90, 200, 3600, 7200].map(|s| long(Duration::from_secs(s))), ["1 second", "59 seconds", "1 minute", "2 minutes", "3 minutes", "60 minutes", "2 hours"]);
}
