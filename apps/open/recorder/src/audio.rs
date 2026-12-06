use super::library::{path, Clip, RATE};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{channel, Receiver},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
pub enum Update {
    /// The samples written so far, the peak of the last buffer, and when that buffer was read:
    /// the waveform's clock is locked to these reports (perf-5), not to when they are handled.
    Samples(usize, f32, Instant),
    Stopped(io::Result<usize>, Option<usize>),
}
pub struct Capture {
    pause: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    pub updates: Receiver<Update>,
}
impl Capture {
    pub fn start(id: u64) -> Self {
        let pause = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (paused, stopped) = (pause.clone(), stop.clone());
        let (tx, updates) = channel();
        std::thread::spawn(move || {
            let mut saved = None;
            let result = (|| -> io::Result<usize> {
                let mut mic = Some(File::open("/dev/violet/mic")?);
                saved = Some(
                    OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(path(id))?,
                );
                let save = saved.as_mut().unwrap();
                let mut total = 0;
                let mut buffer = [0; 1600];
                let mut filled = 0;
                while !stopped.load(Ordering::Acquire) {
                    if paused.load(Ordering::Acquire) {
                        mic = None;
                        std::thread::sleep(Duration::from_millis(20));
                        continue;
                    }
                    if mic.is_none() {
                        mic = Some(File::open("/dev/violet/mic")?)
                    }
                    let input = mic.as_mut().unwrap();
                    let mut poll = libc::pollfd {
                        fd: input.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    // A quiet or disconnected input must still release the microphone on Done.
                    let ready = unsafe { libc::poll(&mut poll, 1, 35) };
                    if ready < 0 {
                        let error = io::Error::last_os_error();
                        if error.kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        return Err(error);
                    }
                    if ready == 0 {
                        continue;
                    }
                    let read = input.read(&mut buffer[filled..])?;
                    if read == 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "Microphone disconnected",
                        ));
                    }
                    save.write_all(&buffer[filled..filled + read])?;
                    total += read / 2;
                    filled += read;
                    if filled < buffer.len() {
                        continue;
                    }
                    filled = 0;
                    let peak = buffer
                        .chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
                        .max()
                        .unwrap_or(0);
                    if tx
                        .send(Update::Samples(total, (peak as f32 * 1.6 / 32768.).min(1.), Instant::now()))
                        .is_err()
                    {
                        break;
                    }
                }
                save.flush()?;
                Ok(total)
            })();
            let length = saved
                .as_ref()
                .and_then(|file| file.metadata().ok())
                .map(|m| (m.len() / 2) as usize);
            let _ = tx.send(Update::Stopped(result, length));
        });
        Self {
            pause,
            stop,
            updates,
        }
    }
    pub fn pause(&self, on: bool) {
        self.pause.store(on, Ordering::Release)
    }
    pub fn finish(&self) {
        self.stop.store(true, Ordering::Release)
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.finish()
    }
}
pub struct Player {
    cancel: Arc<AtomicBool>,
    pub pos: Arc<AtomicUsize>,
    /// Where it was and when, as it last told (after each chunk of 20 ms has been handed to
    /// the output and waited for): the waveform's clock is locked to these reports (perf-5).
    pub heard: Arc<Mutex<(usize, Instant)>>,
    pub done: Receiver<io::Result<()>>,
    /// The output's samples per second of the recording's: its speed.
    pub speed: f32,
}
impl Player {
    pub fn start(clip: &Clip, pcm: Arc<Vec<i16>>, start: usize, end: usize) -> Self {
        let pos = Arc::new(AtomicUsize::new(start));
        let heard = Arc::new(Mutex::new((start, Instant::now())));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, done) = channel();
        let (here, cancelled, told) = (pos.clone(), cancel.clone(), heard.clone());
        let (speed, skip, enhance) = (clip.speed, clip.skip, clip.enhance);
        std::thread::spawn(move || {
            let result = (|| -> io::Result<()> {
                let mut out = OpenOptions::new().write(true).open("/dev/violet/audio")?;
                let cfg = [48000u32, 1, 1, 0];
                if unsafe { libc::ioctl(out.as_raw_fd(), 0x5610, cfg.as_ptr()) } < 0 {
                    return Err(io::Error::last_os_error());
                }
                let mut at = start as f32;
                let end = end.min(pcm.len());
                let stride = speed / 3.;
                let mut last = 0.;
                let mut filtered = 0.;
                let mut expected = Instant::now();
                while (at as usize) < end && !cancelled.load(Ordering::Acquire) {
                    if skip && (at as usize) % (RATE / 20) < RATE / 40 {
                        let begin = at as usize;
                        let first = pcm[begin..end]
                            .iter()
                            .position(|s| s.unsigned_abs() > 1170)
                            .unwrap_or(end - begin);
                        if first >= RATE * 4 / 10 {
                            at = (begin + first - RATE * 8 / 100) as f32;
                        }
                    }
                    let mut buf = [0; 1920];
                    let mut n = 0;
                    while n < buf.len() && (at as usize) < end {
                        let i = at as usize;
                        let a = pcm[i] as f32;
                        let b = pcm[(i + 1).min(end - 1)] as f32;
                        let mut sample = a + (b - a) * at.fract();
                        if enhance {
                            filtered = 0.9833 * (filtered + sample - last);
                            last = sample;
                            let db = filtered.abs().max(1.);
                            sample = filtered.signum()
                                * if db > 1036. {
                                    1036. * (db / 1036.).powf(1. / 6.)
                                } else {
                                    db
                                };
                            sample *= 1.7;
                        }
                        buf[n..n + 2]
                            .copy_from_slice(&(sample.clamp(-32768., 32767.) as i16).to_le_bytes());
                        n += 2;
                        at += stride;
                    }
                    out.write_all(&buf[..n])?;
                    expected += Duration::from_secs_f64(n as f64 / 96000.);
                    std::thread::sleep(expected.saturating_duration_since(Instant::now()));
                    here.store((at as usize).min(end), Ordering::Release);
                    if let Ok(mut told) = told.lock() {
                        *told = ((at as usize).min(end), Instant::now());
                    }
                }
                Ok(())
            })();
            let _ = tx.send(result);
        });
        Self { cancel, pos, heard, done, speed }
    }

    /// Where it was and when, as it last told.
    pub fn heard(&self) -> (usize, Instant) {
        self.heard.lock().map_or((self.pos.load(Ordering::Acquire), Instant::now()), |h| *h)
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release)
    }
}
