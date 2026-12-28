use super::super::tests::{picture, sent, with_mac, Hand};
use super::*;
use crate::{faceplate::studio, tests::drain_json};
use serde_json::json;

const STEPS: [&str; 4] = ["Listen with the microphone", "Tell one bird from another", "Show it on a quiet page", "Keep the birds you heard"];

fn planned() -> (Hand, std::sync::mpsc::Receiver<Vec<u8>>, crate::secure::Session) {
    let (mut h, rx, mut mac) = with_mac();
    h.a.lines = vec![(true, "I want to know which bird is singing".into())];
    h.a.on_json(json!({"t": "transcript", "who": "agent", "final": true, "text": "An app that listens and tells you. I would build it like this:", "plan": {"id": 80, "title": "Birdsong", "steps": STEPS, "minutes": 6}}));
    h.look();
    drain_json(&rx, &mut mac);
    (h, rx, mac)
}
fn builds(n: u64, stage: &str, doing: &str, done: Option<u64>) -> serde_json::Value {
    let mut row = json!({"id": 80, "title": "Birdsong", "stage": stage, "app": "birdsong", "steps": [{"text": "Starting", "s": 1.0}, {"text": "Reading the code", "s": 9.0}, {"text": doing, "s": 9.0}]});
    if let Some(done) = done {
        (row["done"], row["of"]) = (json!(done), json!(4));
    }
    json!({"t": "builds", "sequence": n, "builds": [row]})
}
fn steps_of(h: &Hand) -> (Vec<Stands>, String) {
    talk::what(&h.a, &Scene::Talk, h.now).items.iter().find_map(|i| if let super::super::items::Item::Works { steps, count, .. } = i { Some((steps.iter().map(|s| s.1).collect(), count.clone())) } else { None }).expect("the line of the build")
}
/// The boxes it draws in: what changed between two pictures, as rows of the glass.
fn changed(a: &[u32], b: &[u32]) -> Option<(usize, usize)> {
    let rows = |r: &mut dyn Iterator<Item = usize>| r.next();
    let differs = |y: &usize| a[y * 720..(y + 1) * 720] != b[y * 720..(y + 1) * 720];
    Some((rows(&mut (0..1600).filter(differs))?, rows(&mut (0..1600).rev().filter(differs))?))
}

/// The plan is asked about as a list; built, it is one line with how far it is, which opens to its steps and closes again; they are ticked off as the Mac says.
#[test]
fn a_plan_that_is_built_is_one_line_that_opens() {
    let _look = studio();
    let (mut h, rx, mut mac) = planned();
    picture(&h.cv, "plan-asks");
    h.tap(Hit::BuildIt);
    assert_eq!(sent(&rx, &mut mac, "build_plan"), [json!({"t": "build_plan", "id": 80})]);
    picture(&h.cv, "plan-starts");
    h.a.on_json(builds(1, "building", "Writing main.rs", Some(1)));
    h.look();
    assert_eq!(steps_of(&h), (vec![Stands::Done, Stands::Now, Stands::Next, Stands::Next], "2 of 4".into()));
    picture(&h.cv, "plan-line");
    let line = h.a.composer.view.target(&Hit::Works(80)).unwrap();
    assert_eq!((line.0, line.2, line.3), (0., 360., LINE));
    h.tap(Hit::Works(80));
    assert!(h.a.composer.view.works.borrow().open() && !h.a.composer.view.works.borrow().moves());
    picture(&h.cv, "plan-open");
    h.a.on_json(builds(2, "building", "Drawing the page", Some(2)));
    for n in 0..24 {
        h.now += Duration::from_micros(16_667);
        super::super::draw(&h.a, &mut h.cv, &h.f, h.now);
        if n % 6 == 0 {
            picture(&h.cv, &format!("plan-tick-{n:02}"));
        }
    }
    h.look();
    assert_eq!(steps_of(&h).0, [Stands::Done, Stands::Done, Stands::Now, Stands::Next]);
    // what is open leads to the build's own page
    h.tap(Hit::Build(80));
    assert_eq!(h.a.composer.view.page, Page::Build(80));
    h.tap(Hit::Back);
    h.tap(Hit::Works(80));
    assert!(!h.a.composer.view.works.borrow().open());
    h.a.on_json(builds(3, "installed", "Drawing the page", Some(4)));
    h.look();
    assert!(h.there(&Hit::Different));
    picture(&h.cv, "plan-done");
}

/// It opens as one thing: the line stands still, no step ever stands anywhere but in its place, each picture shows as much or more of them than the one before, and the last one is the one at rest.
#[test]
fn nothing_shifts_and_nothing_is_late_as_it_opens() {
    let _look = studio();
    let (mut h, ..) = planned();
    h.tap(Hit::BuildIt);
    h.a.on_json(builds(1, "building", "Writing main.rs", Some(1)));
    h.look();
    let ring_free = |cv: &Canvas, y: f32| -> Vec<u32> { (fp::px(y)..fp::px(y + LINE)).flat_map(|y| (fp::px(280.)..720).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect() };
    let mut last_room = 0.;
    for open in [true, false] {
        violet::frame::stands_at(Some(h.now));
        h.a.chosen(Hit::Works(80));
        violet::frame::stands_at(None);
        for n in 0..60 {
            h.now += Duration::from_micros(16_667);
            super::super::draw(&h.a, &mut h.cv, &h.f, h.now);
            let k = h.a.composer.view.works.borrow().k.as_ref().unwrap().value;
            assert!(if open { k >= last_room } else { k <= last_room }, "picture {n}: it goes one way");
            assert!((k - last_room).abs() < 0.14, "picture {n}: no jump, {last_room} to {k}");
            last_room = k;
            if n % 4 == 0 {
                picture(&h.cv, &format!("plan-{}-{n:02}", if open { "opens" } else { "closes" }));
            }
        }
        assert!(!h.a.composer.view.works.borrow().moves());
        // (at rest it is the same picture again, beside what lives: her ring and the light in the words)
        let y = h.a.composer.view.target(&Hit::Works(80)).unwrap().1;
        let was = (h.cv.px.to_vec(), ring_free(&h.cv, y));
        h.now += Duration::from_micros(16_667);
        super::super::draw(&h.a, &mut h.cv, &h.f, h.now);
        assert_eq!(ring_free(&h.cv, y), was.1, "what stands at the end of the line");
        if let Some((from, to)) = changed(&was.0, &h.cv.px) {
            assert!(from as i32 >= fp::px(y) - 8 && to as i32 <= fp::px(y + LINE) + 8, "{from} to {to}: only the line lives");
        }
    }
}

/// A Mac that says nothing of a plan's steps: the line has what was done so far, and how far it is.
#[test]
fn without_a_plan_it_has_what_was_done() {
    let _look = studio();
    let (mut h, ..) = planned();
    h.tap(Hit::BuildIt);
    h.a.on_json(builds(1, "building", "Writing main.rs", None));
    h.look();
    let (steps, count) = steps_of(&h);
    assert_eq!(steps, [Stands::Done, Stands::Done, Stands::Now]);
    assert_eq!(count, "");
}
