//! What Recorder's frames cost on the Mac (ignored: `cargo test --release -p recorder --
//! --ignored --nocapture frame_costs`). The phone takes about 10 to 30 times as long (diag-perf:
//! Home's pull 0.53 ms here, 5 to 18 ms there).
use super::*;
use std::time::Instant;
use violet::faceplate::look::{settings_from, wear};

fn app_with(n: usize) -> Recorder {
    crate::kit::alone();
    wear(settings_from(&[]));
    let mut book = Library::examples(1_796_000_000);
    for i in 0..n {
        let mut c = Clip::new(10 + i as u64, (5 + i) * RATE, 1_796_000_000 - (i as i64 + 6) * 86400);
        c.seed = Some(i as u32 + 11);
        book.clips.push(c);
    }
    Recorder::new(book, None)
}

fn time<F: FnMut(usize)>(label: &str, n: usize, mut f: F) -> f64 {
    f(0);
    let t = Instant::now();
    for i in 0..n {
        f(i + 1);
    }
    let ms = t.elapsed().as_secs_f64() * 1000. / n as f64;
    println!("{label:<72} {ms:7.3} ms");
    ms
}

#[test]
#[ignore]
fn frame_costs() {
    let (k, fonts) = (Kit::load(), Fonts::load());
    let mut app = app_with(14);
    let (w, h) = (violet::W, violet::H);
    let (mut cv, mut page) = (Canvas::new(w, h), Canvas::new(w, h));
    let mut held = Held::default();
    let t0 = Instant::now();
    let at = |ms: usize| t0 + Duration::from_micros(ms as u64 * 16_667);
    println!("--- Library (16 recordings)");
    let max = app.most_scroll(&k);
    time("whole frame drawn on the surface (was: page + 4.6 MB copy, 0.225)", 300, |i| {
        app.scroll.set((i as f32 * 1.37) % max.max(1.));
        app.tick(at(i));
        held = Held::default();
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
    });
    let mut rows = 0;
    time("scroll frame: the window's rows only (perf-4)", 300, |i| {
        app.scroll.set((i as f32 * 1.37) % max.max(1.));
        app.tick(at(i));
        rows = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).map_or(0, |r| r.height());
    });
    println!("  rows shown {rows} of {h}");
    time("tick at rest (nothing moving)", 5000, |i| {
        std::hint::black_box(app.tick(at(i)));
    });

    println!("--- Live (recording, 60 s heard)");
    app.page = Page::Live;
    app.levels = library::voice_peaks(&library::voice(60., 5));
    app.samples = app.levels.len() * RATE / COLUMNS;
    let base = app.samples as f64 / RATE as f64;
    held = Held::default();
    time("stage frame: wave and time only, on the clock (perf-5; was whole 0.149)", 300, |i| {
        app.readout.reset(base + i as f64 / 60.);
        app.tick(at(i));
        rows = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).map_or(0, |r| r.height());
    });
    println!("  rows shown {rows} of {h}");

    println!("--- Sheets and the menu (a recording open)");
    app.page = Page::Library;
    app.levels.clear();
    app.samples = 0;
    app.open(0);
    app.tick(at(0));
    held = Held::default();
    app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
    time("scrim alone over the whole screen (packed; was kit::tint 0.666)", 200, |i| kit::scrim(&mut cv, (i % 10) as f32 / 10.));
    time("scrim laid while the page is copied (kit::scrim_over)", 200, |i| kit::scrim_over(&mut cv, &page, (i % 10) as f32 / 10.));
    app.sheet = Sheet::Options;
    let t1 = at(100);
    app.settle(t1);
    time("sheet rising: page kept, scrim + copy, sheet (perf-6; was 0.902)", 200, |i| {
        app.sheet = Sheet::Options;
        app.rise.open(t1);
        app.tick(t1 + Duration::from_millis(1 + (i % 15) as u64 * 10));
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
    });
    app.sheet = Sheet::None;
    app.tick(at(400));
    app.tick(at(800));
    app.sheet = Sheet::More;
    let t2 = at(900);
    app.tick(t2);
    held = Held::default();
    app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
    time("menu popping: its rows only, the menu scaled from its picture (perf-6; was 1.552)", 200, |i| {
        // (from small to nearly whole, frame by frame)
        app.pop = Default::default();
        app.pop.turn(true, t2);
        app.tick(t2 + Duration::from_millis(1 + (i % 12) as u64 * 16));
        rows = app.frame(&mut cv, &mut page, &k, &fonts, &mut held).map_or(0, |r| r.height());
    });
    println!("  rows shown {rows} of {h}");
    time("  the menu scaled alone at 0.95", 300, |_| app.draw_menu(&mut cv, &k, 0.95, 0.6));
    time("  the menu scaled alone at 0.6 (was draw_menu 0.418 at 0.6)", 300, |_| app.draw_menu(&mut cv, &k, 0.6, 0.6));
}

/// What a page drawn back by a finger costs (27 December): `cargo test --release -p recorder -- --ignored what_a_swipe_costs --nocapture`
#[test]
#[ignore]
fn what_a_swipe_costs() {
    let (k, fonts) = (Kit::load(), Fonts::load());
    let mut app = app_with(14);
    crate::kit::alone();
    wear(settings_from(fp::look::PHONE_BASE));
    let mut cv = Canvas::new(violet::W, violet::H);
    let now = Instant::now();
    app.book.clips[3].deleted = true;
    for page in [Page::Deleted, Page::Detail] {
        if page == Page::Detail { app.open(0) } else { app.page = page }
        app.notice = None;
        println!("--- {page:?}");
        time("the page", 200, |_| app.draw(&mut cv, &k, &fonts));
        time("the recordings under it", 200, |_| app.draw_under(&mut cv, &k, &fonts));
        let mut turns = Turns::new(&app);
        turns.picture(&mut app, &mut cv, &k, &fonts, now);
        while turns.ahead(&mut app, &k, &fonts) {}
        app.back = Swipe::down(6., 400., 1);
        (1..5).for_each(|i| std::mem::drop(app.back.moved(6. + 30. * i as f32, 400., 1 + 16_000 * i)));
        time("a picture under the finger", 200, |_| std::mem::drop(turns.picture(&mut app, &mut cv, &k, &fonts, now)));
        app.back.none();
        app.carry.set(0.);
    }
}

/// perf-12: a frame of a scroll, once everything it uses is in place, allocates nothing (run
/// alone: `cargo test -p recorder -- --ignored --test-threads=1 allocations`).
#[test]
#[ignore]
fn a_scroll_frame_allocates_nothing() {
    let (k, fonts) = (Kit::load(), Fonts::load());
    let mut app = app_with(14);
    let (mut cv, mut page) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H));
    let mut held = Held::default();
    let max = app.most_scroll(&k);
    let t0 = Instant::now();
    let mut step = |app: &mut Recorder, i: usize| {
        app.scroll.set((i as f32 * 7.3) % max.max(1.));
        app.tick(t0 + Duration::from_micros(i as u64 * 16_667));
        app.frame(&mut cv, &mut page, &k, &fonts, &mut held);
    };
    // everything in place: every bar drawn once at every place it takes
    for i in 0..400 {
        step(&mut app, i);
    }
    let before = alloc::count();
    for i in 400..460 {
        step(&mut app, i);
    }
    let made = alloc::count() - before;
    println!("allocations in 60 scroll frames: {made}");
    assert_eq!(made, 0);
}

/// Counts the allocations made by the whole test program (the timing tests run alone).
mod alloc {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static MADE: AtomicUsize = AtomicUsize::new(0);

    struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            MADE.fetch_add(1, Ordering::Relaxed);
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            MADE.fetch_add(1, Ordering::Relaxed);
            unsafe { System.realloc(ptr, layout, size) }
        }
    }

    #[global_allocator]
    static COUNTING: Counting = Counting;

    pub fn count() -> usize {
        MADE.load(Ordering::Relaxed)
    }
}
