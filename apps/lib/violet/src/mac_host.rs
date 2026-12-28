//! Native macOS host backend for `violet` when `VIOLET_MAC_HOST=1` is built.
//! Shares a 720x1600 BGRA8888 mmap buffer and Unix sockets inside `VIOLET_HOST_SESSION`.
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::canvas::{Canvas, Rect};
use crate::device::{Event, Events, H, W};

fn session_dir() -> std::io::Result<PathBuf> {
    std::env::var_os("VIOLET_HOST_SESSION")
        .map(PathBuf::from)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "VIOLET_HOST_SESSION not set"))
}

pub struct Screen {
    pix: *mut u32,
    present: Option<UnixStream>,
    last_vsync: Instant,
    vsync_seq: u32,
}

unsafe impl Send for Screen {}

impl Screen {
    pub fn open() -> std::io::Result<Screen> {
        let dir = session_dir()?;
        let fb_path = dir.join("screen.bgra");
        let file = OpenOptions::new().read(true).write(true).open(&fb_path)?;
        let expected = W * H * 4;
        if file.metadata()?.len() < expected as u64 {
            file.set_len(expected as u64)?;
        }
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                expected,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        let present = UnixStream::connect(dir.join("present.sock")).ok();
        Ok(Screen {
            pix: map as *mut u32,
            present,
            last_vsync: Instant::now(),
            vsync_seq: 0,
        })
    }

    pub fn canvas(&mut self) -> Canvas {
        unsafe { Canvas::from_raw(self.pix, W, H) }
    }

    pub fn show(&mut self, c: &Canvas, r: Rect) {
        let r = r.intersect(Rect::new(0, 0, W as i32, H as i32));
        if r.is_empty() {
            return;
        }
        if c.pixels_ptr() != self.pix as *const u32 {
            for y in r.y0..r.y1 {
                let row = y as usize * W;
                let src = &c.px[row + r.x0 as usize..row + r.x1 as usize];
                unsafe {
                    std::ptr::copy_nonoverlapping(src.as_ptr(), self.pix.add(row + r.x0 as usize), src.len());
                }
            }
        }
        if let Some(sock) = &mut self.present {
            let mut msg = [0u8; 16];
            msg[0..4].copy_from_slice(&(r.x0 as u32).to_le_bytes());
            msg[4..8].copy_from_slice(&(r.y0 as u32).to_le_bytes());
            msg[8..12].copy_from_slice(&(r.width() as u32).to_le_bytes());
            msg[12..16].copy_from_slice(&(r.height() as u32).to_le_bytes());
            let _ = sock.write_all(&msg);
        }
        crate::frame::presented(None);
        crate::keyboard::mac_synth::on_present(r);
    }

    pub fn vsync_info(&mut self) -> Option<crate::device::VsyncInfo> {
        None
    }

    pub fn begin_frame(&mut self) {}

    pub fn skip_frame(&mut self) {}

    pub fn vsync_due(&mut self) -> Option<Duration> {
        None
    }

    pub fn wait_vsync(&mut self) -> Option<(u32, u32)> {
        const PERIOD: Duration = Duration::from_micros(16_667);
        let elapsed = self.last_vsync.elapsed();
        if elapsed < PERIOD {
            std::thread::sleep(PERIOD - elapsed);
        }
        self.last_vsync = Instant::now();
        self.vsync_seq = self.vsync_seq.wrapping_add(1);
        Some((self.vsync_seq, 16_667))
    }

    pub fn show_all(&mut self, c: &Canvas) {
        self.show(c, Rect::new(0, 0, W as i32, H as i32));
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.pix as *mut libc::c_void, W * H * 4);
        }
    }
}

pub fn events() -> std::io::Result<Events> {
    let dir = session_dir()?;
    let mut sock = UnixStream::connect(dir.join("events.sock"))?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut raw = [0u8; 24];
        while sock.read_exact(&mut raw).is_ok() {
            let word = |at: usize| i32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
            let e = Event {
                t_us: u64::from_le_bytes(raw[0..8].try_into().unwrap()),
                kind: u16::from_le_bytes([raw[8], raw[9]]),
                code: u16::from_le_bytes([raw[10], raw[11]]),
                x: word(12),
                y: word(16),
                value: word(20),
            };
            if let Some(taps) = crate::keyboard::mac_synth::translate(&e) {
                for (x, y) in taps {
                    if tx.send(Event { t_us: 0, kind: crate::device::TOUCH_DOWN, code: 0, x, y, value: 0 }).is_err() {
                        return;
                    }
                    if tx.send(Event { t_us: 0, kind: crate::device::TOUCH_UP, code: 0, x, y, value: 0 }).is_err() {
                        return;
                    }
                }
                continue;
            }
            crate::faceplate::leads::heard(&e);
            if tx.send(e).is_err() {
                return;
            }
        }
    });
    Ok(rx)
}

fn sys_exchange(stream: &mut UnixStream, line: &str) -> std::io::Result<String> {
    let bytes = line.as_bytes();
    let len = (bytes.len() as u32).to_le_bytes();
    stream.write_all(&len)?;
    stream.write_all(bytes)?;
    stream.flush()?;
    let mut rlen_b = [0u8; 4];
    stream.read_exact(&mut rlen_b)?;
    let rlen = u32::from_le_bytes(rlen_b) as usize;
    if rlen > 1024 * 1024 {
        return Err(std::io::Error::other("sys response too large"));
    }
    let mut buf = vec![0u8; rlen];
    stream.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).trim().to_string())
}

pub fn sys(line: &str) -> String {
    static SOCK: OnceLock<Mutex<Option<UnixStream>>> = OnceLock::new();
    let mu = SOCK.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = mu.lock() else {
        return String::new();
    };
    for attempt in 0..2 {
        if guard.is_none() {
            let Ok(dir) = session_dir() else { return String::new() };
            let Ok(s) = UnixStream::connect(dir.join("sys.sock")) else { return String::new() };
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            *guard = Some(s);
        }
        if let Some(stream) = guard.as_mut() {
            match sys_exchange(stream, line) {
                Ok(ans) => return ans,
                Err(_) if attempt == 0 => {
                    *guard = None;
                    continue;
                }
                Err(_) => {
                    *guard = None;
                    return String::new();
                }
            }
        }
    }
    String::new()
}
