//! Non-reused hardware generations, preserved across Gpu reinitialization.
use core::sync::atomic::{AtomicU32, Ordering};
static GENERATION: AtomicU32 = AtomicU32::new(1);
pub fn current() -> u32 {
    GENERATION.load(Ordering::Acquire)
}
pub fn advance() -> Option<u32> {
    advance_counter(&GENERATION)
}
fn advance_counter(counter: &AtomicU32) -> Option<u32> {
    let mut old = counter.load(Ordering::Acquire);
    loop {
        if old == 0 {
            return None;
        }
        let next = old.checked_add(1).unwrap_or(0);
        match counter.compare_exchange_weak(old, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return (next != 0).then_some(next),
            Err(value) => old = value,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nonwrap_and_no_revival() {
        let c = AtomicU32::new(u32::MAX - 1);
        assert_eq!(advance_counter(&c), Some(u32::MAX));
        assert_eq!(advance_counter(&c), None);
        assert_eq!(advance_counter(&c), None);
        assert_eq!(c.load(Ordering::Relaxed), 0);
    }
}
