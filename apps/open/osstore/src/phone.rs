//! The store's own loop (main.rs `run`) in a test: the store with what comes with the phone in it, a finger, and how many pictures were shown. It goes in real time, and nobody is asked for anything: neither GitHub nor a Mac.
use super::*;
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, mpsc, Arc};
use violet::{device::Event, Screen};

struct Phone {
    /// How many pictures were shown.
    shown: Arc<AtomicUsize>,
    tell: Option<mpsc::Sender<Event>>,
    store: Option<std::thread::JoinHandle<()>>,
    began: Instant,
    _look: std::sync::MutexGuard<'static, ()>,
}
impl Phone {
    fn on() -> Phone {
        let look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough")]));
        let shown = Arc::new(AtomicUsize::new(0));
        let sees = Arc::clone(&shown);
        let screen = Screen::of_memory(move |_, _| _ = sees.fetch_add(1, Relaxed));
        let (tell, events) = mpsc::channel();
        let store = std::thread::Builder::new().name("store-loop".into()).stack_size(16 << 20).spawn(move || {
            let (f, fonts, mut scr) = (Typography::load(), Fonts::faceplate(), screen.unwrap());
            let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
            app.bring(ships::items());
            (app.now, app.loading) = (90_000_000, false);
            app.time.learn(&Installed::default(), 100, 100);
            let said = job::Said::now();
            let mut live = Live { net: Net::start(), watch: job::Watch::start(&said), said, heard: true, opened: Instant::now(), asked: Some(Instant::now()), failed: None, left: Instant::now(), late: Vec::new(), pictured: false, wants: Wants::default() };
            app.fit(&f);
            run(&mut scr, &events, &f, &fonts, &mut app, &mut live);
        });
        Phone { shown, tell: Some(tell), store: Some(store.unwrap()), began: Instant::now(), _look: look }
    }
    fn touch(&self, kind: u16, x: f32, y: f32) {
        let e = Event { t_us: 1_000_000 + self.began.elapsed().as_micros() as u64, kind, code: 0, x: (x * SCALE) as i32, y: (y * SCALE) as i32, value: 0 };
        self.tell.as_ref().unwrap().send(e).expect("the store lives");
    }
    fn waits(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
        assert!(self.store.as_ref().is_some_and(|s| !s.is_finished()), "the store lives");
    }
    fn tap(&self, x: f32, y: f32) {
        self.touch(TOUCH_DOWN, x, y);
        self.waits(80);
        self.touch(TOUCH_UP, x, y);
    }
    fn shown(&self) -> usize {
        self.shown.load(Relaxed)
    }
}
impl Drop for Phone {
    fn drop(&mut self) {
        self.tell.take();
        if let Some(store) = self.store.take() {
            let _ = store.join();
        }
        fp::look::wear(fp::look::Settings::default());
    }
}

/// (The log of the owner's phone, 28 December, as a look was opened out of its phone: "osstore: movement 30 frames in 589 ms, … over 20 ms 2 (at 1:86 29:51)".) The page is drawn a part a turn from the touch on, and where it stands nothing is
/// drawn again: from the finger's lifting on no turn of the loop is much longer than those in which the page is on its way. (turns/tests.rs holds what is drawn when.)
#[test]
fn the_loop_never_stands_as_a_page_opens() {
    if meter::alone() {
        return;
    }
    let p = Phone::on();
    // (the store has stood there for a moment, and the large pictures of what is in sight have been read)
    p.waits(1300);
    let mut best = (f64::MAX, 1.0f64);
    // (a computer that others use as well gives somebody else its turn now and then: the best of some)
    for n in 0..6 {
        let (x, was) = ([90.0, 270.0][n % 2], p.shown());
        p.touch(TOUCH_DOWN, x, 300.0);
        p.waits(80);
        meter::kept(true);
        p.touch(TOUCH_UP, x, 300.0);
        p.waits(640);
        let mut turns: Vec<f64> = meter::kept(false).iter().map(|t| t.as_secs_f64() * 1000.0).filter(|t| *t > 0.1).collect();
        assert!(p.shown() - was > 15, "it came in: {}", p.shown() - was);
        println!("a page opens in turns of {:.2?} ms", turns);
        p.tap(34.0, 66.0);
        p.waits(500);
        turns.sort_by(f64::total_cmp);
        let (longest, usual) = (turns[turns.len() - 1], turns[turns.len() / 2]);
        if longest / usual < best.0 / best.1 {
            best = (longest, usual);
        }
        if longest < 3.0 * usual + 0.5 {
            return;
        }
    }
    panic!("a turn of {:.1} ms, where {:.1} is usual", best.0, best.1);
}
