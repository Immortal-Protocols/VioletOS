//! What the loop of a store stood still for. Nothing on a page moves while the loop waits, so whatever it calls has to be over within
//! a frame. The frame meter of the toolkit counts the frames that were drawn, not the time in which none was: a download looked fine
//! there and stood still on the glass for a second (the owner, 25 December: "the animation while it loads is not looking super smooth
//! yet"). Each turn of the loop that takes longer than two frames is told in the log, with what took it.
use std::cell::RefCell;
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_millis(34);

thread_local! {
    static PARTS: RefCell<Vec<(&'static str, Duration)>> = const { RefCell::new(Vec::new()) };
}

thread_local!(static COMPOSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
/// So many times each pixel in `of` is written: said by what a movement of a store is made of, for the test that holds it to what a phone can do (a clock on a computer that others use says nothing).
pub fn composed(of: crate::Rect, times: usize) {
    let many = of.width().max(0) as usize * of.height().max(0) as usize * times;
    COMPOSED.with(|c| c.set(c.get() + many));
}
/// How many since this was asked last.
pub fn since() -> usize {
    COMPOSED.with(|c| c.replace(0))
}

/// Does `what` and remembers how long it took, under this name.
pub fn part<R>(name: &'static str, what: impl FnOnce() -> R) -> R {
    let begin = Instant::now();
    let out = what();
    let took = begin.elapsed();
    if took >= Duration::from_millis(2) {
        PARTS.with(|p| p.borrow_mut().push((name, took)));
    }
    out
}

/// A turn of the loop of `who` that began then is over (the time it waited for something to happen is none of it).
pub fn turn(who: &str, begin: Instant) {
    let took = begin.elapsed();
    PARTS.with(|p| {
        let parts = std::mem::take(&mut *p.borrow_mut());
        if took >= LONG {
            let of: Vec<String> = parts.iter().map(|(name, t)| format!("{name} {}", t.as_millis())).collect();
            println!("{who}: the loop stood {} ms ({})", took.as_millis(), of.join(", "));
        }
    });
}
