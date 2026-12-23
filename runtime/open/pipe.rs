//! A pipe and the open files on it. pipe(2) makes one that reads and one that
//! writes; a name in /dev/fd opens the same pipe once more (names below
//! /proc/self/fd, links.rs), so each side is counted. Plain data: a host test
//! builds it. How much a pipe holds is lifecycle.rs's `pipe_room`.
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[derive(Default)]
pub struct Pipe {
    pub data: VecDeque<u8>,
    readers: u32,
    writers: u32,
    /// Its number, by which fstat and readlink tell two pipes apart.
    pub number: u32,
}
pub type PipeRef = Rc<RefCell<Pipe>>;

/// A pipe nobody has open yet.
pub fn new() -> PipeRef {
    static LAST: AtomicU32 = AtomicU32::new(0);
    Rc::new(RefCell::new(Pipe { number: LAST.fetch_add(1, Relaxed).wrapping_add(1), ..Pipe::default() }))
}

/// What one open file has of a pipe: it reads, writes, or does both.
pub struct End {
    pub pipe: PipeRef,
    pub reads: bool,
    pub writes: bool,
}
impl End {
    /// An open for `mode` (the O_ACCMODE bits).
    pub fn open(pipe: &PipeRef, mode: u32) -> End {
        let end = End { pipe: pipe.clone(), reads: mode != 1, writes: matches!(mode, 1 | 2) };
        let mut p = pipe.borrow_mut();
        p.readers += end.reads as u32;
        p.writers += end.writes as u32;
        drop(p);
        end
    }
    pub fn held(&self) -> usize {
        self.pipe.borrow().data.len()
    }
    /// The last writer closed it: once it is empty, that is its end.
    pub fn ended(&self) -> bool {
        self.pipe.borrow().writers == 0
    }
    /// The last reader closed it: nobody will take what is written.
    pub fn broken(&self) -> bool {
        self.pipe.borrow().readers == 0
    }
}
impl Drop for End {
    fn drop(&mut self) {
        if let Ok(mut p) = self.pipe.try_borrow_mut() {
            p.readers -= self.reads as u32;
            p.writers -= self.writes as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_ends_with_its_last_writer_and_breaks_with_its_last_reader() {
        let pipe = new();
        let (reader, writer) = (End::open(&pipe, 0), End::open(&pipe, 1));
        assert!(!reader.ended() && !writer.broken());
        // /dev/fd/N opened again: another file, which holds that side open.
        let again = End::open(&pipe, 1);
        drop(writer);
        assert!(!reader.ended());
        drop(again);
        assert!(reader.ended());
        let writer = End::open(&pipe, 1);
        assert!(!reader.ended() && !writer.broken());
        drop(reader);
        assert!(writer.broken());
    }

    #[test]
    fn a_file_that_does_both_holds_both_sides() {
        let pipe = new();
        let both = End::open(&pipe, 2);
        assert!(both.reads && both.writes && !both.ended() && !both.broken());
        let reader = End::open(&pipe, 0);
        drop(both);
        assert!(reader.ended() && !reader.broken());
        assert_ne!(new().borrow().number, pipe.borrow().number);
    }
}
