use super::*;
use crate::faceplate::{Style, Typography};

const AT: At = [254.0, 59.0, 466.0, 209.0];
const WHITE: Color = 0xFFFF_FFFF;
fn loupe() -> Loupe {
    Loupe { at: AT, on: (360.0, 134.0), of: (360.0, 270.0), times: TIMES }
}
fn paper(page: Color) -> Canvas {
    let mut cv = Canvas::new(720, 400);
    cv.fill(cv.bounds(), page);
    cv
}
fn laid(page: &Canvas, l: &Loupe, dark: bool) -> Canvas {
    let (mut under, mut cv) = (Under::default(), Canvas::new(page.w, page.h));
    cv.px.copy_from_slice(&page.px);
    under.keep(&cv, l.looks());
    l.draw(&mut cv, &under, dark);
    cv
}

/// What stands under the finger stands straight over it in the glass, wherever that is, and larger by 1.27; in the middle nothing is bent and no colour is another.
#[test]
fn what_is_under_the_finger_is_over_it_and_larger() {
    let mut page = paper(WHITE);
    for x in [309, 349, 389] { page.fill(Rect::new(x, 200, x + 2, 340), 0xFF00_0000); }
    for beside in [0.0, -30.0, 24.0] {
        let l = Loupe { at: [AT[0] + beside, AT[1], AT[2] + beside, AT[3]], on: (350.0, 134.0), of: (350.0, 270.0), ..loupe() };
        let cv = laid(&page, &l, false);
        let dark: Vec<i32> = ((AT[0] + beside) as i32 + 26..(AT[2] + beside) as i32 - 26).filter(|x| cv.get(*x, 134) & 255 < 128).collect();
        let near = |x: f32| dark.iter().any(|d| (*d as f32 + 0.5 - x).abs() < 1.6);
        assert!(near(350.0) && (near(350.0 - 40.0 * TIMES) || near(350.0 + 40.0 * TIMES)), "{beside}: {dark:?}");
        for x in dark { let c = cv.get(x, 134); assert!((c >> 16 & 255).abs_diff(c & 255) <= 2, "no colour in the middle: {c:x}"); }
    }
}

/// Going outwards one looks further and further along the page until some 6 points from the edge, and from there on back again: once, and never a jump between two pixels beyond what the very edge has.
#[test]
fn at_its_rim_the_picture_turns_round_once() {
    let bent = |deep: f32| IN * (1.0 - deep / RIM).clamp(0.0, 1.0).powf(FALLS);
    // (which place of the page, from the edge inwards)
    let place = |deep: f32| deep + bent(deep);
    let all: Vec<f32> = (0..=400).map(|n| place(n as f32 / 20.0)).collect();
    let least = (0..=400).min_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap() as f32 / 20.0;
    assert!((5.0..7.5).contains(&least), "it turns {least} from the edge");
    let turns = all.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0).count();
    assert_eq!(turns, 1);
    assert_eq!(bent(RIM), 0.0);
}

/// It is even: a page that is the same everywhere has nothing in it but the glass's own, the same at the left and at the right; it is lighter than the page by a hair and has a line round it; in the dark as well.
#[test]
fn on_an_empty_page_there_is_only_a_fine_line() {
    for (dark, page) in [(false, 0xFFF4_F4F4), (true, 0xFF00_0000)] {
        let cv = laid(&paper(page), &loupe(), dark);
        let own = cv.get(360, 134) & 255;
        assert!(own > page & 255 && own - (page & 255) < 20, "{dark}: {own}");
        for y in AT[1] as i32..AT[3] as i32 {
            for x in 0..106 {
                // (but for the light on its line)
                let (a, b) = (cv.get(254 + x, y) & 255, cv.get(465 - x, y) & 255);
                assert!(a.abs_diff(b) <= 42, "{x} {y}: {a} {b}");
            }
        }
        // the line: one pixel, all the way round, and nothing beside it outside
        let line = |x: i32, y: i32| (cv.get(x, y) & 255).abs_diff(own);
        assert!([(254, 134), (465, 134), (360, 59), (360, 208)].iter().all(|p| (20..120).contains(&line(p.0, p.1))), "{dark}: {:?}", [(254, 134), (465, 134), (360, 59), (360, 208)].map(|p| line(p.0, p.1)));
        assert!([(252, 134), (468, 134), (360, 57), (360, 211)].iter().all(|p| cv.get(p.0, p.1) == page), "nothing round it");
    }
}

/// At the side of the glass it is whole, and what would be beyond that is the page's own edge.
#[test]
fn at_the_side_of_the_page_it_is_whole() {
    let mut page = paper(0xFFE8_E8E8);
    page.fill(Rect::new(0, 250, 40, 290), 0xFF00_0000);
    let l = Loupe { at: [12.0, 60.0, 232.0, 208.0], on: (40.0, 134.0), of: (20.0, 270.0), times: TIMES };
    let cv = laid(&page, &l, false);
    assert!(cv.get(40, 134) & 255 < 60 && cv.get(150, 134) & 255 > 200);
}

/// For the eye: LOUPE_SHEET=DIR writes it over the same words by day and in the dark, over a word, at the left side, over the last line of a field and over an end of what is taken.
#[test]
fn it_beside_the_iphones() {
    let Ok(dir) = std::env::var("LOUPE_SHEET") else { return };
    let _look = crate::faceplate::look::hold_worn();
    let f = Typography::load();
    let style = Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: -0.008, uppercase: false };
    for (name, ground, field, ink, dark) in [("light", WHITE, 0xFFF0_F0F0, 0xFF00_0000, false), ("dark", 0xFF00_0000, 0xFF17_1717, WHITE, true)] {
        let mut sheet = Canvas::new(720 * 2, 520 * 2);
        for (n, (x, line)) in [(176.0, 3), (34.0, 2), (214.0, 4), (300.0, 1)].into_iter().enumerate() {
            let mut cv = Canvas::new(720, 520);
            cv.fill(cv.bounds(), ground);
            cv.soft_rect(Rect::new(16, 140, 704, 460), 56.0, field);
            for (k, text) in ["The pump behind the school", "works again. Bring the blue", "barrel and two cups. Ada has the", "key and is there from nine until", "the evening."].into_iter().enumerate() {
                f.label(&mut cv, style, text, 28.0, 84.0 + 24.0 * k as f32, ink);
            }
            let y = 84.0 + 24.0 * line as f32;
            crate::select::caret(&mut cv, &f, style, x, y, ink, 1.0);
            let mx = x.clamp(6.0 + SIZE.0 / 2.0, 354.0 - SIZE.0 / 2.0);
            let my = y + 12.0 - 68.0;
            let l = Loupe { at: [mx - SIZE.0 / 2.0, my - SIZE.1 / 2.0, mx + SIZE.0 / 2.0, my + SIZE.1 / 2.0].map(|v| v * SCALE), on: (x.clamp(mx - 45.0, mx + 45.0) * SCALE, my * SCALE), of: (x * SCALE, (y + 12.0) * SCALE), times: TIMES };
            let mut under = Under::default();
            under.keep(&cv, l.looks());
            l.draw(&mut cv, &under, dark);
            for row in 0..520 {
                sheet.px[(n / 2 * 520 + row) * 1440 + n % 2 * 720..][..720].copy_from_slice(&cv.px[row * 720..][..720]);
            }
        }
        let mut out = format!("P6 {} {} 255\n", sheet.w, sheet.h).into_bytes();
        out.extend(sheet.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        std::fs::write(format!("{dir}/loupe-{name}.ppm"), out).unwrap();
    }
}
