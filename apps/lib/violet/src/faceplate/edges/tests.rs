use super::*;

/// A page nobody could draw: every pixel is another colour, the same ones each time.
fn noise(w: usize, h: usize) -> Canvas {
    let mut cv = Canvas::new(w, h);
    let mut n = 0x9E37_79B9u32;
    for p in cv.px.iter_mut() {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *p = 0xFF00_0000 | (n >> 8);
    }
    cv
}
fn copy(of: &Canvas) -> Canvas {
    let mut cv = Canvas::new(of.w, of.h);
    cv.px.copy_from_slice(&of.px);
    cv
}

/// The ground at the head gets less in the iPhone's course: how much of what was missing is there again, row by row, read off a picture of iOS 27 (what is left of black on white from its 42nd to its 155th point). It is half as long, and
/// there is more of it: from the glass to 58 where only the time stands, and to 13 under a head's keys.
#[test]
fn the_head_goes_as_the_iphone_s_does() {
    const BLACK: [(f32, f32); 14] = [(44.0, 149.0), (52.0, 148.0), (60.0, 145.0), (68.0, 140.0), (76.0, 133.0), (84.0, 124.0), (92.0, 111.0), (100.0, 96.0), (108.0, 77.0), (116.0, 58.0), (124.0, 39.0), (132.0, 22.0), (140.0, 10.0), (148.0, 2.0)];
    for (bar, clear) in [(TIME, 58.0), (88.0, 101.0), (134.0, 147.0)] {
        let mut cv = Canvas::new(40, 400);
        cv.fill(cv.bounds(), 0xFF00_0000);
        Page::new().head(bar, 40.0).on(0xFFFF_FFFF).over(&mut cv);
        let row = |y: f32| (cv.get(20, (y * SCALE) as i32) & 255) as f32;
        let most = 255.0 * THERE;
        for (at, is) in BLACK {
            let y = clear - 58.0 + ((at - 42.0) / 113.0f32).powf(1.0 / 1.13) * 58.0;
            assert!((row(y) / most - is / 152.0).abs() <= 0.06, "bar {bar}: {} at {y}, the iPhone has {is} at {at}", row(y));
        }
        assert!((most - 4.0..=most + 1.0).contains(&row(0.0)) && row(clear) == 0.0, "bar {bar}: {} at the glass, nothing from {clear} on", row(0.0));
    }
}

/// The time and the signs stand from 17 to 28 on a page that only has them: whatever scrolls there, what is behind them stays so near to the page's ground that their one ink reads on it, on a light page and on a dark one.
#[test]
fn the_time_reads_on_whatever_passes_under_it() {
    for (page, ground) in [(0xFF00_0000u32, 0xFFFF_FFFFu32), (0xFFFF_FFFF, 0xFF00_0000)] {
        let mut cv = Canvas::new(40, 400);
        cv.fill(cv.bounds(), page);
        Page::new().head(TIME, 40.0).on(ground).over(&mut cv);
        let off: Vec<u32> = (34..56).map(|y| (cv.get(20, y) & 255).abs_diff(ground & 255)).collect();
        assert!(off[..11].iter().all(|o| *o <= 66) && off.iter().all(|o| *o <= 90), "on {ground:08x}: {off:?}");
    }
}

/// What scrolls is never all gone under an edge, light or dark, at any step of a scroll and under every kind of it, and from the glass on there is more of it in every row. And there is no line: no row differs from its neighbour by more
/// than a few, nor does that step change at once. ("Too harsh and brutal", of one that hid everything down to a line.)
#[test]
fn it_has_no_line_and_is_no_wall() {
    for (ground, ink) in [(0xFFFF_FFFFu32, 0xFF00_0000u32), (0xFF00_0000, 0xFFFF_FFFF), (0xFFF4_F4F6, 0xFF10_1010)] {
        for bar in [TIME, 52.0, 88.0] {
            let mut first: Option<Vec<Color>> = None;
            for off in 0..160 {
                let mut cv = Canvas::new(40, 400);
                cv.fill(cv.bounds(), ground);
                let white = cv.px[0];
                // (what begins the page stands 8 under its bar, and is all of one colour from there on)
                let top = ((bar + 8.0) * SCALE) as i32 - off * 2;
                cv.fill(Rect::new(0, top, 40, 400), ink);
                Page::new().head(bar, off as f32).on(white).over(&mut cv);
                let rows: Vec<i32> = (0..300).map(|y| (cv.get(20, y) & 255) as i32).collect();
                if top <= 0 {
                    // (it goes nowhere now, so it is the same picture each time)
                    assert_eq!(first.get_or_insert_with(|| cv.px.to_vec()), &cv.px.to_vec(), "bar {bar}, {off} scrolled");
                    let left = |y: usize| (rows[y] - (white & 255) as i32).abs() as f32 / ((white & 255) as i32 - (ink & 255) as i32).abs() as f32;
                    assert!((0.05..0.2).contains(&left(0)) && (0..299).all(|y| left(y) <= left(y + 1) + 0.006) && left(299) == 1.0, "bar {bar}: {}", left(0));
                    let steps: Vec<i32> = rows.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
                    assert!(steps.iter().all(|s| *s <= 5), "{:?}", steps.iter().max());
                    assert!(steps.windows(2).all(|s| (s[1] - s[0]).abs() <= 2), "bar {bar}: a step in {steps:?}");
                }
            }
            assert!(first.is_some());
        }
    }
}

/// At the foot it is the same, seen from below; and a page that lies still at its top has neither.
#[test]
fn the_foot_is_the_head_seen_from_below() {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), 0xFF00_0000);
    head(&mut cv, 88.0, 0.0);
    foot(&mut cv, 732.0, 0.0);
    assert!(cv.px.iter().all(|p| *p == 0xFF00_0000));
    head(&mut cv, 88.0, 40.0);
    foot(&mut cv, 732.0, 400.0);
    let row = |y: f32| (cv.px[(y * SCALE) as usize * crate::W + 300] & 255) as i32;
    // (its last row is as far from where it begins as that row of the head is)
    for d in 1..=57 {
        let (a, b) = (row(101.0 - d as f32), row(720.0 + d as f32 - 0.5));
        assert!((a - b).abs() <= 3, "{d} points in: {a} at the head, {b} at the foot");
    }
    assert!(row(101.0) == 0 && row(719.5) == 0 && row(400.0) == 0);
    assert!((30..=60).contains(&row(88.0)) && (30..=60).contains(&row(732.0)), "where a bar begins the page is a fifth paler: {} {}", row(88.0), row(732.0));
}

/// Under something that hides nothing it is all gone where that ends, and over it nothing is touched.
#[test]
fn in_the_middle_of_a_page_it_ends_by_itself() {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), 0xFFFF_FFFF);
    let page = Page::new().head_ends(384.0, 30.0).on(0xFF00_0000);
    page.over(&mut cv);
    let row = |y: usize| (cv.px[y * crate::W + 300] & 255) as i32;
    assert!((0..768).all(|y| row(y) == 255) && (848..1600).all(|y| row(y) == 255), "only the {ENDS} points before it are another");
    assert!(row(768) <= 4 && row(847) >= 254 && (60..140).contains(&row(808)), "{} {} {}", row(768), row(847), row(808));
    assert!((768..847).all(|y| (0..=12).contains(&(row(y + 1) - row(y)))), "{:?}", (768..847).map(|y| row(y + 1) - row(y)).max());
    // (and a part of it is the whole there)
    let sharp = noise(crate::W, crate::H);
    let mut whole = copy(&sharp);
    page.over(&mut whole);
    let part = Rect::new(80, 800, 333, 812);
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.set_clip(part);
    let soft = page.under(&mut cv);
    let clip = cv.clip();
    cv.copy_rows(&sharp, clip.y0, clip.y1);
    soft.lay(&mut cv);
    assert!((part.y0..part.y1).all(|y| (part.x0..part.x1).all(|x| cv.get(x, y) == whole.get(x, y))));
}

/// The ground of a page is exactly the same in it, whatever it is.
#[test]
fn a_ground_stays_what_it_is() {
    for ground in [0xFFFF_FFFFu32, 0xFF00_0000, 0xFFF4_F4F6, 0xFF12_3457] {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), ground);
        let ground = cv.px[0];
        Page::new().head(88.0, 40.0).foot(732.0, 400.0).on(ground).over(&mut cv);
        assert_eq!(cv.px.iter().find(|p| **p != ground), None);
    }
}

/// Any part of a page drawn alone is what it is on the page drawn whole, and nothing round it is touched.
#[test]
fn a_part_drawn_alone_is_the_whole_page_there() {
    for (w, h) in [(720, 1600), (360, 460), (101, 330)] {
        let sharp = noise(w, h);
        let draw = |cv: &mut Canvas| {
            let clip = cv.clip();
            cv.copy_rows(&sharp, clip.y0, clip.y1);
        };
        let high = h as f32 / 2.0;
        for (off, left) in [(40.0, 400.0), (5.0, 9.0)] {
            let page = Page::new().head((high / 8.0).min(60.0), off).foot(high - (high / 8.0).min(50.0), left);
            let mut whole = Canvas::new(w, h);
            let soft = page.under(&mut whole);
            draw(&mut whole);
            soft.lay(&mut whole);
            let (w, h) = (w as i32, h as i32);
            for part in [Rect::new(0, 0, w, 77), Rect::new(0, 77, w, h), Rect::new(13, 9, 14, 10), Rect::new(33, 60, 90, 171), Rect::new(w - 41, h - 90, w, h), Rect::new(3, 150, w - 2, h - 100), Rect::new(0, h - 1, 5, h)] {
                let mut cv = Canvas::new(w as usize, h as usize);
                cv.fill(cv.bounds(), 0xFF12_AB34);
                cv.set_clip(part);
                let soft = page.under(&mut cv);
                draw(&mut cv);
                soft.lay(&mut cv);
                assert_eq!(cv.clip(), part);
                for y in 0..h {
                    for x in 0..w {
                        let want = if part.contains(x, y) { whole.get(x, y) } else { 0xFF12_AB34 };
                        assert_eq!(cv.get(x, y), want, "{w}x{h}, {off} scrolled, part {part:?}, at {x}, {y}");
                    }
                }
            }
        }
    }
}

/// "This should be a universal thing, so I don't have to do that individually for every single app": an application of the system that has something to scroll has the
/// edges (its own, or those of a store's page), or it is named here with the reason.
#[test]
fn every_application_that_scrolls_has_them() {
    // (an application that scrolls and has none, and why)
    const NOT: [(&str, &str); 4] = [
        ("agent", "chat styling is deferred until after shared chat verification"),
        ("community", "existing app, pending the built-in app visual pass"),
        ("pixels", "existing app, pending the built-in app visual pass"),
        ("ladybird", "its page begins under its own bar, which has a ground: nothing of it passes behind the time")];
    let open = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../open");
    let Ok(all) = std::fs::read_dir(&open) else { return };
    fn sources(dir: &std::path::Path, to: &mut String) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                sources(&p, to);
            } else if p.extension().is_some_and(|x| x == "rs") {
                to.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
            }
        }
    }
    let mut without = Vec::new();
    for app in all.flatten() {
        let (name, mut text) = (app.file_name().to_string_lossy().into_owned(), String::new());
        sources(&app.path().join("src"), &mut text);
        let scrolls = text.contains("scroll::Scroller") || text.contains("Scroller::new");
        let legacy_fade = text.contains("::head_edge") && text.contains("::foot_edge");
        if scrolls && !legacy_fade && !["edges::", ".edges(", "shop::page", "page::Pen"].iter().any(|w| text.contains(w)) && !NOT.iter().any(|(n, _)| *n == name) {
            without.push(name);
        }
    }
    assert!(without.is_empty(), "these scroll and have no soft edges (faceplate/edges.rs says how): {without:?}");
}

/// `CLOCK=1 cargo test --release -p violet how_long_the_edges_take -- --ignored --nocapture`. A phone takes 10 to 15 times as long.
#[test]
#[ignore = "a measurement, not a check"]
fn how_long_the_edges_take() {
    let mut cv = noise(crate::W, crate::H);
    for (name, page) in [("time", Page::new().head(TIME, 40.0)), ("head", Page::new().head(88.0, 40.0)), ("foot", Page::new().foot(732.0, 400.0)), ("both", Page::new().head(88.0, 40.0).foot(732.0, 400.0))] {
        // (the least of many: other things run on a Mac as well)
        let least = (0..400).map(|_| {
            let t = std::time::Instant::now();
            page.over(&mut cv);
            t.elapsed()
        }).min().unwrap();
        println!("{name}: {:.3} ms", least.as_secs_f64() * 1000.0);
    }
}
