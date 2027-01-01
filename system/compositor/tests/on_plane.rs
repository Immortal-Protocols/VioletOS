//! A question, the lock and the pad on a board with two planes (the Moto G Play 2024's, `ZcAlphaBoard`), with two surfaces of the runtime's and with the three that phone has: the page stays on its own, and the display engine makes it darker (compositor/plane.rs). What the glass shows is what it showed when all of it was drawn by the processor, but each picture costs a tenth.
use super::*;
use protocol::*;
use server::{Board, Display, OPEN, RUNTIME_BADGE};
use trusted::{Ask, Mode};

/// A phone with a passcode or none, in Studio's look, whose application has drawn a page of colours; Display on it as `planes` says: with its two, or with one surface that it draws all of.
struct Glass {
    d: Display,
    b: ZcAlphaBoard,
    /// What the application has handed over last, and how many pictures of its own that were.
    drew: u32,
}
const TWO_O_CLOCK: u32 = 1 << 31 | (14 * 60) | 1 << 17 | 91 << 18;
fn page(n: u32, x: u32, y: u32) -> u32 {
    // (no black, no white and no grey: what the page is, and what Display draws, are never taken for each other)
    0xff00_0000 | (150 + (x / 40 % 4) * 20) << 16 | (40 + (y / 50 % 4) * 14) << 8 | (90 + n * 30 % 120)
}
impl Glass {
    /// `surfaces`: how many the application's runtime has to draw into: two, or three as the phone has (one is spare while another waits for the panel).
    fn new(surfaces: usize) -> Glass {
        let mut g = Glass { d: Display::new(), b: ZcAlphaBoard::of(surfaces), drew: 0 };
        g.says();
        g.draws();
        g.frames(30, |_, _| ());
        assert!(g.b.zc_hw_active && g.b.zc_dma_hw_h == trusted::BAND_H, "the page is on its own plane");
        g
    }
    fn says(&mut self) -> Message {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Notes");
        m.data[24..28].copy_from_slice(&TWO_O_CLOCK.to_le_bytes());
        m.tail[7] = 2;
        self.d.call(&mut self.b, OPEN, m)
    }
    /// The application's next picture; whether its other surface is free at once.
    fn draws(&mut self) -> bool {
        self.drew += 1;
        let back = self.d.comp.back();
        assert!(back.ready);
        let n = self.drew;
        for y in 0..H {
            for x in 0..W {
                self.b.open[back.buf][(y * W + x) as usize] = page(n, x, y);
            }
        }
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
        (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 3);
        self.d.call(&mut self.b, OPEN, m).data[1] != 0
    }
    /// So many refreshes of the panel: it takes over what was committed, `look` at that, and then Display's pass.
    fn frames(&mut self, n: usize, mut look: impl FnMut(&ZcAlphaBoard, usize)) {
        for i in 0..n {
            self.b.now += 16_700_000;
            self.b.clock = self.b.clock.wrapping_add(16_700);
            self.b.latch(&mut self.d);
            look(&self.b, i);
            self.d.tick(&mut self.b);
        }
    }
    fn asks(&mut self) {
        let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_LOCATION).with_arg(321);
        m.put_text(b"Notes");
        assert_eq!(self.d.call(&mut self.b, OPEN, m).op, OK);
    }
    fn wants_a_code(&mut self) {
        let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
        m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
        assert_eq!(self.d.call(&mut self.b, OPEN, m).op, OK);
    }
    fn tap(&mut self, [x, y, w, h]: [u32; 4]) {
        let at = ((x + w / 2) as i32, (y + h / 2) as i32);
        // (a key counts only for a finger that was up before)
        self.b.next_tap = Some((at.0, at.1, false));
        self.frames(2, |_, _| ());
        self.b.next_tap = Some((at.0, at.1, true));
        self.frames(4, |_, _| ());
        self.b.next_tap = Some((at.0, at.1, false));
        self.frames(1, |_, _| ());
        self.b.next_tap = None;
    }
    fn mode(&mut self) -> Mode {
        Mode::from(self.d.state(&mut self.b) & SCREEN_MODE)
    }
}
/// How much of an application is on the glass, however dark.
fn of_the_page(b: &ZcAlphaBoard) -> usize {
    (0..H).step_by(4).flat_map(|y| (0..W).step_by(4).map(move |x| (x, y))).filter(|&(x, y)| {
        let c = b.shown_pixel(x, y);
        let (r, g) = (c >> 16 & 255, c >> 8 & 255);
        r > 30 && g * 2 < r
    }).count()
}
/// Each picture of the whole way: what was written of Display's plane, copied in it, and asked of the page.
fn costs(g: &mut Glass, n: usize) -> Vec<[u64; 3]> {
    let mut all = Vec::new();
    for _ in 0..n {
        let was = [g.b.written, g.b.copied_pixels, g.b.page_read];
        g.frames(1, |_, _| ());
        all.push([g.b.written - was[0], g.b.copied_pixels - was[1], g.b.page_read - was[2]]);
    }
    all
}

/// **Nothing of the page is read, nothing of it is written and nothing is copied back** while a question or the pad comes, rests and goes, but once the rows the time stands in, for its ink. Of the glass's 1,152,000 pixels a question writes a seventh at the most and the pad half. (Each picture was all of them read, made darker and written:
/// 58 ms on the phone, of the 16 there are.)
#[test]
fn a_picture_of_a_question_costs_what_the_question_is() {
    [2, 3].map(a_picture_of_a_question_costs_what_the_question_is_on);
}
fn a_picture_of_a_question_costs_what_the_question_is_on(surfaces: usize) {
    for (what, most, mean) in [("a question", 200_000, 130_000), ("the pad", 600_000, 420_000)] {
        let mut g = Glass::new(surfaces);
        if what == "the pad" { g.wants_a_code() } else { g.asks() }
        let mut all = costs(&mut g, 110);
        let Some(first) = all.iter().position(|c| c[0] > 100_000) else { panic!("{all:?}") };
        assert!(first < 14, "{all:?}");
        if what == "the pad" {
            g.tap(trusted::pad_rect(12));
        } else {
            let y = g.d.ui.studio_y;
            g.tap(trusted::studio_rect(trusted::DENY, y));
        }
        all.extend(costs(&mut g, 40));
        let moved: Vec<u64> = all.iter().map(|c| c[0]).filter(|n| *n > 0).collect();
        let average = moved.iter().sum::<u64>() / moved.len() as u64;
        println!("{what}: {} pictures, {average} pixels written in the mean and {} at the most; before, 1152000 read and as many written", moved.len(), moved.iter().max().unwrap());
        assert!(moved.len() > 40 && moved.iter().all(|n| *n <= most) && average <= mean, "{what}: {moved:?}");
        assert_eq!(all.iter().map(|c| c[1]).sum::<u64>(), 0, "{what}: nothing is copied from one buffer into the other");
        let read = all.iter().map(|c| c[2]).filter(|n| *n > 0).collect::<Vec<_>>();
        assert!(read.iter().sum::<u64>() <= 6 * (ui::LINE_ROWS.1 - ui::LINE_ROWS.0) as u64 * W as u64, "{what}: {read:?} of the page were asked for");
        assert_eq!(g.mode(), Mode::App);
    }
}

/// The glass shows what it showed when the processor drew all of it: every picture of a question and of the pad, coming, at rest and going, beside one that is put together from the page, the shade and the card.
#[test]
fn it_looks_as_it_did_when_all_of_it_was_drawn() {
    [2, 3].map(it_looks_as_it_did_when_all_of_it_was_drawn_on);
}
fn it_looks_as_it_did_when_all_of_it_was_drawn_on(surfaces: usize) {
    for pad in [false, true] {
        let mut g = Glass::new(surfaces);
        if pad { g.wants_a_code() } else { g.asks() }
        let (mut worst, mut seen) = (0, 0);
        for i in 0..160 {
            if i == 110 {
                if pad { g.tap(trusted::pad_rect(12)) } else { let y = g.d.ui.studio_y; g.tap(trusted::studio_rect(trusted::DENY, y)) }
            }
            // what Display has just drawn, and the panel takes over with the next refresh
            g.frames(1, |_, _| ());
            let Some(want) = g.d.drawn_by_the_processor(&mut g.b) else { continue };
            g.b.latch(&mut g.d);
            seen += 1;
            for y in (0..H).step_by(3) {
                for x in (0..W).step_by(3) {
                    let (a, b) = (g.b.shown_pixel(x, y), want[(y * W + x) as usize]);
                    let far = (0..3).map(|c| (a >> (8 * c) & 255).abs_diff(b >> (8 * c) & 255)).max().unwrap();
                    // (the time on its way out is laid on in fifteenths, over the page here and before it there)
                    assert!(far <= if y < trusted::BAND_H { 16 } else { 3 }, "pad {pad}, picture {i}: ({x}, {y}) is {a:08x} and was {b:08x}");
                    worst = worst.max(if y < trusted::BAND_H { 0 } else { far });
                }
            }
        }
        assert!(seen > 30, "{seen}");
        println!("pad {pad}: {seen} pictures, {worst} of 255 apart at the most");
    }
}

/// The page stays as it was as long as something of the system's stands over it, whatever the application draws meanwhile, and it never waits; then its last picture is there, in all its light, with the time over it, and Display's plane is as low as ever.
#[test]
fn the_page_under_it_is_held_and_then_goes_on() {
    [2, 3].map(the_page_under_it_is_held_and_then_goes_on_on);
}
fn the_page_under_it_is_held_and_then_goes_on_on(surfaces: usize) {
    let mut g = Glass::new(surfaces);
    let was = g.drew;
    g.asks();
    g.frames(3, |_, _| ());
    for i in 0..110 {
        assert!(g.draws(), "it waits for Display, in picture {i}");
        g.frames(1, |b, _| {
            let c = b.open[b.zc_vig0_buf][(1500 * W + 360) as usize];
            assert_eq!(c, page(was, 360, 1500), "picture {i}: the page on the glass is another one");
        });
    }
    assert!(g.b.page[2].0 < 240, "and it is darker: {:?}", g.b.page);
    let y = g.d.ui.studio_y;
    g.tap(trusted::studio_rect(trusted::DENY, y));
    g.frames(40, |_, _| ());
    assert_eq!((g.mode(), g.b.page[2], g.b.zc_dma_hw_h), (Mode::App, (255, 0), trusted::BAND_H));
    assert_eq!(g.b.shown_pixel(360, 1500), page(g.drew, 360, 1500), "what it drew last");
    assert_ne!(g.b.shown_pixel(56, 44), 0, "the time");
    let time = (40..130).filter(|x| of_ink(g.b.shown_pixel(*x, 44))).count();
    assert!(time > 8, "the time stands over it: {time}");
    g.draws();
    g.frames(3, |_, _| ());
    assert_eq!(g.b.shown_pixel(360, 1500), page(g.drew, 360, 1500), "and it goes on");
}
fn of_ink(c: u32) -> bool {
    let (r, g) = (c >> 16 & 255, c >> 8 & 255);
    r.abs_diff(g) < 12
}

/// **Nothing of an application is on the glass under a lock**, on this board neither: not one pixel in one picture, from the first after the dark until the right passcode, and its plane is off all the while. And one that is locked while the pad or a question is on its way: with the very next picture that is drawn nothing of the page is there any more.
#[test]
fn nothing_of_a_page_is_under_the_lock() {
    [2, 3].map(nothing_of_a_page_is_under_the_lock_on);
}
fn nothing_of_a_page_is_under_the_lock_on(surfaces: usize) {
    let mut g = Glass::new(surfaces);
    // a passcode is set
    g.wants_a_code();
    g.frames(70, |_, _| ());
    let code = |g: &mut Glass, code: &[usize]| {
        for k in code.iter().chain(&[11]) {
            g.tap(trusted::pad_rect(*k));
        }
        for _ in 0..20 {
            g.says();
            g.frames(2, |_, _| ());
        }
    };
    code(&mut g, &[0, 2, 4, 6]);
    code(&mut g, &[0, 2, 4, 6]);
    g.frames(40, |_, _| ());
    assert!(g.d.ui.pass.is_set() && g.mode() == Mode::App && of_the_page(&g.b) > 10_000);
    for at in ["at rest", "a question comes", "the pad comes", "a question goes"] {
        match at {
            "a question comes" => { g.asks(); g.frames(8, |_, _| ()) }
            "the pad comes" => { g.wants_a_code(); g.frames(8, |_, _| ()) }
            "a question goes" => { g.asks(); g.frames(110, |_, _| ()); let y = g.d.ui.studio_y; g.tap(trusted::studio_rect(trusted::DENY, y)); g.frames(2, |_, _| ()) }
            _ => {}
        }
        assert!(of_the_page(&g.b) > 2000, "{at}: the page is seen");
        // the side key: the screen goes dark and the phone is locked; and on again
        assert_eq!(g.d.call(&mut g.b, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
        assert!(g.d.ui.pass.locked);
        g.d.call(&mut g.b, OPEN, Message::new(EXECUTE, SCREEN_SYNC, SYNC_ASLEEP));
        g.frames(4, |_, _| ());
        assert_eq!(of_the_page(&g.b), 0, "{at}: in the dark");
        g.says();
        g.frames(40, |b, i| {
            assert_eq!(of_the_page(b), 0, "{at}: picture {i} after the dark");
            assert!(i < 2 || !b.zc_hw_active, "{at}: picture {i}: the page's plane is on");
        });
        assert_eq!(g.mode(), Mode::Lock);
        code(&mut g, &[1, 3, 5, 7]);
        g.frames(40, |b, i| assert!(of_the_page(b) == 0 && !b.zc_hw_active, "{at}: a wrong one, picture {i}"));
        // and open: the page is there by and by
        for k in [0, 2, 4, 6, 11] {
            g.tap(trusted::pad_rect(k));
        }
        let mut seen = Vec::new();
        for _ in 0..60 {
            g.says();
            g.frames(1, |b, _| seen.push(of_the_page(b)));
        }
        let from = seen.iter().position(|n| *n > 0).expect("it opens");
        assert!(seen[from..].windows(2).all(|w| w[1] + 40 >= w[0]) && *seen.last().unwrap() > 10_000, "{at}: {seen:?}");
        assert_eq!((g.mode(), g.b.zc_dma_hw_h), (Mode::App, trusted::BAND_H), "{at}");
    }
}

/// At rest the pad is all of the glass, and the page's plane under it has no light at all: were there a hole in what is drawn, it would be black.
#[test]
fn under_the_pad_at_rest_the_page_has_no_light() {
    [2, 3].map(under_the_pad_at_rest_the_page_has_no_light_on);
}
fn under_the_pad_at_rest_the_page_has_no_light_on(surfaces: usize) {
    let mut g = Glass::new(surfaces);
    g.wants_a_code();
    g.frames(70, |b, i| if i % 6 == 0 && std::env::var_os("SAY").is_some() { println!("{i}: page {:?} plane {} high {}", b.page, b.zc_hw_active, b.zc_dma_hw_h) });
    assert_eq!(g.b.page[2].0, 0);
    assert_eq!(of_the_page(&g.b), 0);
    let over = &g.b.fb[g.b.fb_front & 1];
    assert!(over.iter().take(PIXELS).all(|c| c >> 24 == 255), "and nothing in it is clear");
    let _ = (Ask::new(1, 5, b"", false), g.b.now_ns());
}

/// The lock has no page under it, and no plane; but a wrong passcode shakes its dots, and only the rows those stand in are written, not the glass, and nothing is copied. What is there afterwards is what is there when all of it is drawn anew.
#[test]
fn a_wrong_passcode_writes_the_rows_of_its_dots() {
    [2, 3].map(a_wrong_passcode_writes_the_rows_of_its_dots_on);
}
fn a_wrong_passcode_writes_the_rows_of_its_dots_on(surfaces: usize) {
    let mut g = Glass::new(surfaces);
    g.wants_a_code();
    g.frames(70, |_, _| ());
    for _ in 0..2 {
        for k in [0, 2, 4, 6, 11] {
            g.tap(trusted::pad_rect(k));
        }
        for _ in 0..20 {
            g.says();
            g.frames(2, |_, _| ());
        }
    }
    assert_eq!(g.d.call(&mut g.b, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
    g.frames(10, |_, _| ());
    g.says();
    g.frames(70, |_, _| ());
    assert_eq!(g.mode(), Mode::Lock);
    for k in [1, 3, 5, 7] {
        g.tap(trusted::pad_rect(k));
    }
    g.tap(trusted::pad_rect(11));
    let mut all = Vec::new();
    for _ in 0..70 {
        g.says();
        all.extend(costs(&mut g, 1));
    }
    let shaken: Vec<u64> = all.iter().map(|c| c[0]).filter(|n| *n > 0).collect();
    println!("the shake: {} pictures, {} pixels written at the most", shaken.len(), shaken.iter().max().unwrap());
    assert!(shaken.len() >= 20 && shaken.iter().all(|n| *n < 110_000), "{shaken:?}");
    assert_eq!(all.iter().map(|c| c[1] + c[2]).sum::<u64>(), 0);
    let have: Vec<u32> = g.b.fb[g.b.fb_front & 1][..PIXELS].iter().map(|c| c & 0xff_ffff).collect();
    ui::plane::plane().forget();
    g.d.dirty_for_test();
    g.frames(3, |_, _| ());
    let anew: Vec<u32> = g.b.fb[g.b.fb_front & 1][..PIXELS].iter().map(|c| c & 0xff_ffff).collect();
    assert!(have == anew, "{:?}", have.iter().zip(&anew).position(|(a, b)| a != b).map(|i| (i % 720, i / 720)));
}

/// Where the panel misses refreshes, one of the planes or both, each picture there is on the glass is still one of the way: the black over a page that is as dark as belongs to it, never a buffer that is half of another picture.
#[test]
fn a_missed_refresh_shows_no_half_picture() {
    [2, 3].map(a_missed_refresh_shows_no_half_picture_on);
}
fn a_missed_refresh_shows_no_half_picture_on(surfaces: usize) {
    for (n, misses) in [[1u32, 0], [0, 1], [2, 2], [3, 0]].into_iter().enumerate() {
        let mut g = Glass::new(surfaces);
        g.asks();
        let mut was: Option<Vec<u32>> = None;
        for i in 0..150 {
            if i % 7 == n {
                g.b.misses = misses;
            }
            if i == 110 {
                let y = g.d.ui.studio_y;
                g.tap(trusted::studio_rect(trusted::DENY, y));
            }
            // what is drawn, and is on the glass once the panel has taken it over
            let drawn = g.d.drawn_by_the_processor(&mut g.b);
            let (front, pending) = (g.b.fb_front, g.b.fb_pending);
            g.b.now += 16_700_000;
            g.b.clock = g.b.clock.wrapping_add(16_700);
            g.b.latch(&mut g.d);
            if pending.is_some() && g.b.fb_front != front {
                was = drawn;
            }
            if let Some(want) = was.as_ref().filter(|_| g.d.drawn_by_the_processor(&mut g.b).is_some()) {
                for y in (trusted::BAND_H..H).step_by(7) {
                    for x in (0..W).step_by(5) {
                        let (a, b) = (g.b.shown_pixel(x, y), want[(y * W + x) as usize]);
                        assert!((0..3).all(|c| (a >> (8 * c) & 255).abs_diff(b >> (8 * c) & 255) <= 3), "{misses:?} missed, picture {i}: ({x}, {y}) is {a:08x} and not {b:08x}");
                    }
                }
            }
            g.d.tick(&mut g.b);
        }
        assert_eq!(g.b.page[2], (255, 0));
    }
}

/// What Violet is given of the screen while a question stands on it (she may see it: one setting says so, and nothing is asked) is what the glass shows: the card, and the page as dark as the mixer makes it.
#[test]
fn a_picture_of_a_question_is_what_the_glass_shows() {
    [2, 3].map(a_picture_of_a_question_is_what_the_glass_shows_on);
}
fn a_picture_of_a_question_is_what_the_glass_shows_on(surfaces: usize) {
    let mut g = Glass::new(surfaces);
    g.asks();
    g.frames(8, |_, _| ());
    g.d.ui.pass.screen = true;
    let ask = |g: &mut Glass, what: u32, id: u32| {
        let mut m = Message::new(EXECUTE, SCREEN_SNAPSHOT, what).with_arg(id);
        m.data[..4].copy_from_slice(&7u32.to_le_bytes());
        g.d.call(&mut g.b, OPEN, m)
    };
    assert_eq!(ask(&mut g, SNAPSHOT_BEGIN_GRANTED, 0).op, BUSY, "not while it is on its way");
    g.frames(70, |_, _| ());
    let r = ask(&mut g, SNAPSHOT_BEGIN_GRANTED, 0);
    assert_eq!(r.op, OK);
    let mut rgb = Vec::new();
    while rgb.len() < SNAPSHOT_BYTES {
        let part = ask(&mut g, SNAPSHOT_READ, r.arg);
        assert_eq!(part.op, OK);
        rgb.extend_from_slice(&part.text()[..part.arg as usize]);
    }
    assert!(g.b.page[2].0 < 240);
    for (i, px) in rgb.chunks_exact(3).enumerate() {
        let (x, y) = ((i % SNAPSHOT_W) as u32 * 2, (i / SNAPSHOT_W) as u32 * 2);
        let c = g.b.shown_pixel(x, y);
        assert!((0..3).all(|k| px[k].abs_diff((c >> (16 - 8 * k)) as u8) <= 3), "({x}, {y}) is {c:08x}, and in the picture {px:02x?}");
    }
}

/// `PAD_COST=1`: how long Display is at work for each picture, all of its pass, on this machine (compiled as the phone does it; there it is eight times as much).
#[test]
fn what_a_pass_costs() {
    if std::env::var_os("PAD_COST").is_none() {
        return;
    }
    for what in ["a question", "the pad"] {
        let mut best: Vec<(f64, u64)> = Vec::new();
        for _ in 0..8 {
            let mut g = Glass::new(3);
            if what == "the pad" { g.wants_a_code() } else { g.asks() }
            let mut n = 0;
            for i in 0..150 {
                if i == 110 {
                    if what == "the pad" { g.tap(trusted::pad_rect(12)) } else { let y = g.d.ui.studio_y; g.tap(trusted::studio_rect(trusted::DENY, y)) }
                }
                g.b.now += 16_700_000;
                g.b.clock = g.b.clock.wrapping_add(16_700);
                g.b.latch(&mut g.d);
                let (t, was) = (std::time::Instant::now(), g.b.written);
                g.d.tick(&mut g.b);
                let (t, px) = (t.elapsed().as_secs_f64() * 1000.0, g.b.written - was);
                if px > 0 {
                    if best.len() <= n { best.push((f64::MAX, px)) }
                    best[n].0 = best[n].0.min(t);
                    n += 1;
                }
            }
        }
        println!("{what}: {:.2} ms a picture, {:.2} at the most; ms and thousands of pixels: {}", best.iter().map(|b| b.0).sum::<f64>() / best.len() as f64, best.iter().map(|b| b.0).fold(0.0, f64::max), best.iter().map(|b| format!("{:.2}/{}", b.0, b.1 / 1000)).collect::<Vec<_>>().join(" "));
    }
}

/// `PLANE_FILM=DIR`: each picture of a question's and of the pad's way as the glass shows it, over the page in `DISPLAY_PAGE` (720 by 1600, BGRA), for whoever looks at them.
#[test]
fn films_on_the_plane() {
    let Ok(dir) = std::env::var("PLANE_FILM") else { return };
    let raw = std::env::var("DISPLAY_PAGE").ok().and_then(|f| std::fs::read(f).ok());
    for what in ["ask", "pad"] {
        let mut g = Glass::new(3);
        if let Some(raw) = &raw {
            for open in &mut g.b.open {
                open.iter_mut().zip(raw.chunks_exact(4)).for_each(|(p, c)| *p = u32::from_le_bytes([c[0], c[1], c[2], 255]));
            }
        }
        if what == "pad" { g.wants_a_code() } else { g.asks() }
        for i in 0..150 {
            if i == 110 {
                if what == "pad" { g.tap(trusted::pad_rect(12)) } else { let y = g.d.ui.studio_y; g.tap(trusted::studio_rect(trusted::DENY, y)) }
            }
            g.frames(1, |b, _| {
                let mut out = format!("P6 {W} {H} 255\n").into_bytes();
                out.extend((0..W * H).flat_map(|i| { let c = b.shown_pixel(i % W, i / W); [(c >> 16) as u8, (c >> 8) as u8, c as u8] }));
                if i < 40 || i >= 108 { std::fs::write(format!("{dir}/{what}-{i:03}.ppm"), out).unwrap() }
            });
        }
    }
}
