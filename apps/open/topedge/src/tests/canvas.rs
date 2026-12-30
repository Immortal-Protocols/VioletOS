//! What the design canvas draws the pull from (companion/mac/taste/os-store/v28/top28.js): `PULL_OUT=FILE` writes it, out of what the phone draws.
use super::*;

/// The control center pulled down by a hand that rests at each place: how deep it is there, how much of what stands in it is seen, and how far down its black reaches at every fourth point across; and beside it (`FILE.rgb`, 720 pixels a row) all that stands in
/// it once it is open.
#[test]
fn the_pull_for_the_canvas() {
    let Ok(file) = std::env::var("PULL_OUT") else { return };
    let _look = worn();
    let mut p = Phone::new();
    p.news("front /apps/home");
    p.run(2.0);
    let reaches = |p: &Phone| (0..=90).map(|i| (0..1600).take_while(|y| p.out[y * 720 + (8 * i).min(719)] >> 24 > 127).count().to_string()).collect::<Vec<_>>().join(",");
    let row = |p: &Phone| format!("[{:.3},{:.3},[{}]]", p.e.depth(), p.e.stands(), reaches(p));
    let mut rows = vec![row(&p)];
    p.event(TOUCH_DOWN, 180.0, 6.0, 1);
    for y in (10..340).step_by(6) {
        p.event(TOUCH_MOVE, 180.0, y as f32, 0);
        p.run(0.5);
        rows.push(row(&p));
    }
    p.event(TOUCH_MOVE, 180.0, 290.0, 0);
    p.run(0.5);
    p.event(TOUCH_UP, 180.0, 290.0, 0);
    p.run(2.0);
    std::fs::write(&file, format!("{{\"open\":{},\"way\":[{}]}}", row(&p), rows.join(","))).unwrap();
    let rgb: Vec<u8> = p.out[..720 * 800].iter().flat_map(|c| if c >> 24 == 255 { [(c >> 16) as u8, (c >> 8) as u8, *c as u8] } else { [0; 3] }).collect();
    std::fs::write(format!("{file}.rgb"), rgb).unwrap();
}
