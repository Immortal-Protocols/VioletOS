//! Per-source decoded layers. The owner resets these on source revision,
//! projection changes or permission revocation. No knowledge of transport or vector encoding.
use super::Tile;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

pub(super) struct Layer<T> {
    entries: VecDeque<(Tile, Arc<T>, usize)>,
    limit: usize,
    used: usize,
}

impl<T> Layer<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            limit,
            used: 0,
        }
    }

    pub fn forget(&mut self, tile: Tile) {
        if let Some(i) = self.entries.iter().position(|e| e.0 == tile) {
            self.used -= self.entries.remove(i).unwrap().2;
        }
    }

    pub fn get(
        &mut self,
        tile: Tile,
        decode: impl FnOnce() -> Option<(T, usize)>,
    ) -> Option<(Arc<T>, usize)> {
        if let Some(i) = self.entries.iter().position(|e| e.0 == tile) {
            let entry = self.entries.remove(i).unwrap();
            let result = (entry.1.clone(), entry.2);
            self.entries.push_back(entry);
            return Some(result);
        }
        let (value, bytes) = decode()?;
        let value = Arc::new(value);
        if bytes <= self.limit {
            while self.used + bytes > self.limit || self.entries.len() >= 32 {
                self.used -= self.entries.pop_front().unwrap().2;
            }
            self.used += bytes;
            self.entries.push_back((tile, value.clone(), bytes));
        }
        Some((value, bytes))
    }
}

// One worker. Pause only between tiles. Changing the view must release
// a waiting decoder even when the finger never leaves the screen.
#[derive(Default)]
pub(super) struct Idle {
    ready: Mutex<bool>,
    wake: Condvar,
}
impl Idle {
    pub fn set(&self, ready: bool) {
        let mut state = self.ready.lock().unwrap();
        *state = ready;
        self.wake.notify_one();
    }
    pub fn wait(&self, current: impl Fn() -> bool) -> bool {
        let mut ready = self.ready.lock().unwrap();
        while !*ready && current() {
            ready = self.wake.wait(ready).unwrap();
        }
        current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layers_reuse_and_evict_independently() {
        let mut a = Layer::new(8);
        let mut b = Layer::new(4);
        let tile = |x| Tile(14, x, 1);
        for x in 0..2 {
            a.get(tile(x), || Some((x, 4))).unwrap();
        }
        b.get(tile(0), || Some((99, 4))).unwrap();
        assert_eq!(*a.get(tile(0), || panic!()).unwrap().0, 0);
        a.get(tile(2), || Some((2, 4))).unwrap();
        assert!(a.get(tile(1), || None).is_none());
        a.forget(tile(0));
        assert!(a.get(tile(0), || None).is_none());
        assert_eq!(*b.get(tile(0), || panic!()).unwrap().0, 99);
    }
    #[test]
    fn paused_work_can_resume_or_be_superseded() {
        let gate = Arc::new(Idle::default());
        let other = gate.clone();
        let task = std::thread::spawn(move || other.wait(|| true));
        gate.set(true);
        assert!(task.join().unwrap());
        gate.set(false);
        assert!(!gate.wait(|| false));
    }
}
