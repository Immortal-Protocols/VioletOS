//! The edge's surface: two pictures of the screen's size, one shown while the other is drawn, so what the runtime lays over
//! the app in front (runtime/open/topedge.rs) is always a whole one.
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::fd::AsRawFd,
};
use violet::{Color, Rect};

pub struct Glass {
    file: File,
    pix: *mut Color,
    /// From one picture to the other, in pixels.
    next: usize,
    back: usize,
    /// What each does not have yet.
    behind: [Rect; 2],
}

/// The words of a place (runtime/open/toplayer.rs `Place::WORDS`).
pub const PLACE: usize = 17;

const NONE: Rect = Rect::new(0, 0, 0, 0);
fn both(a: Rect, b: Rect) -> Rect {
    if a.is_empty() { b } else if b.is_empty() { a } else { a.union(b) }
}

impl Glass {
    pub fn open() -> std::io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open("/dev/violet/screen")?;
        let mut info = [0u32; 6];
        if unsafe { libc::ioctl(file.as_raw_fd(), 0x5601, info.as_mut_ptr()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if info[0] != 720 || info[1] != 1600 || info[4] < 2 {
            return Err(std::io::Error::other("another screen than 720 x 1600 with two pictures"));
        }
        let map = unsafe { libc::mmap(std::ptr::null_mut(), 2 * info[5] as usize, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, file.as_raw_fd(), 0) };
        if map == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Glass { file, pix: map as *mut Color, next: info[5] as usize / 4, back: 0, behind: [NONE; 2] })
    }

    /// Show a frame in which `changed` is another than in the last one: `paint` draws what the picture behind lacks.
    /// `place` is what the runtime goes by (`Place` there): how many rows hold anything, how much of its light the rest keeps (of 256), what
    /// the band does, where a finger is the edge's, where the page is out of focus, and from which row on something stands at the foot of the glass, with where a finger is that's.
    /// Milliseconds the drawing took, and the handing over.
    pub fn show(&mut self, changed: Rect, place: [i32; PLACE], paint: impl FnOnce(&mut [Color], Rect)) -> [f64; 2] {
        let began = std::time::Instant::now();
        let ms = || began.elapsed().as_secs_f64() * 1000.0;
        for b in &mut self.behind {
            *b = both(*b, changed);
        }
        let all = std::mem::replace(&mut self.behind[self.back], NONE);
        if !all.is_empty() {
            let px = unsafe { std::slice::from_raw_parts_mut(self.pix.add(self.back * self.next), 720 * 1600) };
            paint(px, all);
        }
        let painted = ms();
        let mut words = [0u8; 4 * (6 + PLACE)];
        for (i, w) in [changed.x0, changed.y0, changed.width(), changed.height(), self.back as i32, 0].into_iter().chain(place).enumerate() {
            words[4 * i..4 * i + 4].copy_from_slice(&(w as u32).to_le_bytes());
        }
        let _ = self.file.write_all(&words);
        self.back ^= 1;
        [painted, ms() - painted]
    }

    /// Its memory is there before the first frame needs it.
    pub fn warm(&mut self) {
        for b in 0..2 {
            unsafe { std::slice::from_raw_parts_mut(self.pix.add(b * self.next), 720 * 1200) }.fill(0);
        }
    }

    /// Until the panel begins its next frame.
    pub fn wait(&mut self) {
        let mut info = [0u32; 4];
        if unsafe { libc::ioctl(self.file.as_raw_fd(), 0x5604, info.as_mut_ptr()) } != 0 {
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }
}
