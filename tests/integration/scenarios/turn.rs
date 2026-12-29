//! Light turns into dark on all of the glass (runtime/open/turn.rs): the page as it was stands until the application in front has a whole one in the new look, and the one goes into the other. How that is joined to the screen
//! (turning.rs) only the phone and QEMU show.
use crate::open::motion_draw::{Flat, Rect, H, W};
use crate::open::turn::{Step, Turn, SECONDS};

const WHITE: u32 = 0xffff_ffff;
const DARK: u32 = 0xff17_1717;
const MS: u64 = 1_000_000;
const ALL: Rect = Rect::GLASS;

/// What the glass would show: every pixel of it, or the first that is another than the rest.
fn glass(t: &Turn, page: &[u32]) -> Vec<u32> {
    let mut out = vec![0; W * H];
    out.chunks_exact_mut(W).enumerate().for_each(|(y, row)| t.row(y, 0, &Flat { px: page, w: W }, row));
    out
}
fn one(px: &[u32]) -> u32 {
    assert!(px.iter().all(|p| *p == px[0]), "one tone all over the glass");
    px[0]
}
/// The turn as the runtime's loop has it: each step as it is due, up to `until`; what was seen, and when.
fn runs(t: &mut Turn, page: &[u32], now: &mut u64, until: u64) -> (Vec<(u64, u32)>, bool) {
    let mut seen = Vec::new();
    while *now < until {
        match t.step(*now) {
            Step::Over => return (seen, true),
            Step::Softens => t.softened(),
            Step::Frame { .. } => seen.push((*now, one(&glass(t, page)) & 255)),
            Step::Nothing => {}
        }
        *now = (*now + 1).max(t.deadline().min(until));
    }
    (seen, false)
}

/// The application draws the dark page into the memory that is shown, a part at a time: none of that is seen. Once it hands it over the glass goes from the one to the other, a picture with every refresh, only ever darker, in 0.3 s;
/// and it is one tone all over in every one of them.
#[test]
fn the_page_stands_until_the_new_one_is_whole_and_goes_into_that() {
    let mut page = vec![WHITE; W * H];
    let mut now = 5_000 * MS;
    let mut t = Turn::of(7, &Flat { px: &page, w: W }, false, false, now).unwrap();
    // (a picture it was at already as the look changed, whole or not, is the old one)
    t.handed(ALL);
    assert_eq!(runs(&mut t, &page, &mut now, 5_030 * MS), (vec![], false));
    (t.reads(3), t.handed(ALL));
    assert_eq!(t.step(now), Step::Nothing, "somebody else read it");
    t.reads(7);
    for part in 1..=8 {
        page[..part * W * H / 8].fill(DARK);
        now += 12 * MS;
        assert_eq!((t.step(now), one(&glass(&t, &page))), (Step::Nothing, WHITE), "half drawn, and not seen");
        t.handed(Rect { x: 0, y: 0, w: W as i32, h: 300 });
    }
    t.handed(ALL);
    let handed = now;
    let until = now + 900 * MS;
    let (seen, over) = runs(&mut t, &page, &mut now, until);
    assert!(over && seen[0].0 - handed < MS && seen[0].1 > 245, "at once, and softly: {:?}", seen[0]);
    assert!(seen.windows(2).all(|w| w[1].1 < w[0].1 && w[1].0 - w[0].0 <= 17 * MS), "{seen:?}");
    let steps: Vec<u32> = seen.windows(2).map(|w| w[0].1 - w[1].1).collect();
    assert!(*steps.iter().max().unwrap() <= 26, "no step in it: {steps:?}");
    assert!((seen.len() as f32 - SECONDS * 60.0).abs() <= 2.0 && now - handed <= (SECONDS * 1000.0) as u64 * MS, "{} pictures", seen.len());
}

/// Whoever changed the look itself is drawn in it with its next picture; for somebody who wants nothing to move the new page is there at once, whole.
#[test]
fn settings_knows_and_reduced_motion_is_one_step() {
    let page = vec![WHITE; W * H];
    let mut t = Turn::of(7, &Flat { px: &page, w: W }, true, false, 0).unwrap();
    t.handed(ALL);
    assert_eq!(t.step(MS), Step::Softens);
    assert_eq!(t.step(2 * MS), Step::Softens, "as long as that takes");
    t.softened();
    assert_eq!(t.step(3 * MS), Step::Frame { begins: true });
    for k in 0..40 {
        assert_ne!(t.step(3 * MS + k * 16_666_667), Step::Frame { begins: true }, "it begins once");
    }
    let mut t = Turn::of(7, &Flat { px: &page, w: W }, true, true, 0).unwrap();
    assert_eq!(t.step(MS), Step::Nothing);
    t.handed(ALL);
    assert_eq!(t.step(2 * MS), Step::Over);
}

/// One that does not wear the look has nothing else to show, and is not held for long; one that says nothing more is not waited for for ever.
#[test]
fn nobody_is_waited_for_for_ever() {
    let page = vec![WHITE; W * H];
    let of = || Turn::of(7, &Flat { px: &page, w: W }, false, false, 0).unwrap();
    let (mut t, mut now) = (of(), 0);
    assert_eq!(runs(&mut t, &page, &mut now, 900 * MS), (vec![], true));
    assert_eq!(now / MS, 250);
    let (mut t, mut now) = (of(), 0);
    t.reads(7);
    let (seen, over) = runs(&mut t, &page, &mut now, 2_000 * MS);
    assert!(over && seen[0].0 / MS == 1_200);
}

/// Dark, and light again before it was dark: it turns from where it is.
#[test]
fn it_turns_back_from_where_it_is() {
    let mut page = vec![WHITE; W * H];
    let mut now = 0;
    let mut t = Turn::of(7, &Flat { px: &page, w: W }, true, false, now).unwrap();
    page.fill(DARK);
    t.handed(ALL);
    let (seen, _) = runs(&mut t, &page, &mut now, 160 * MS);
    let at = seen.last().unwrap().1;
    assert!((60..200).contains(&at), "{at}");
    t.again(&Flat { px: &page, w: W }, true, now);
    page.fill(WHITE);
    assert_eq!(one(&glass(&t, &page)) & 255, at);
    t.handed(ALL);
    let until = now + 900 * MS;
    let (seen, over) = runs(&mut t, &page, &mut now, until);
    assert!(over && seen[0].1.abs_diff(at) <= 3 && seen.windows(2).all(|w| w[1].1 >= w[0].1), "{at}: {seen:?}");
}
