//! The video decoder's own process.
//!
//! FFmpeg takes apart bytes a website chose, in C. It runs in a second copy
//! of this program (`ladybird --video-decoder`), never in the browser: that
//! process tells the system `confine` (runtime/open/confine.rs) before it
//! reads the first of them, and from then on it has no network, no files, no
//! devices and no other process: its memory, one socket to the browser and
//! one piece of memory the two share.
//!
//!   socket (descriptor 0)   fixed messages (`Msg`), one request at a time.
//!                           While the decoder works on one it may ask the
//!                           browser for the next bytes of the stream (NEED)
//!                           or to go elsewhere in it (SEEK_IN).
//!   memory (descriptor 1)   `cap_in` bytes the browser fills with compressed
//!                           data, then `cap_out` the decoder fills with one
//!                           picture or one piece of sound.
//!
//! The browser believes nothing it reads: a size is checked against the
//! memory there is, a picture is copied out of it before it is used, and a
//! decoder that ends, sends nonsense or stops answering is killed and
//! reported (`Lost`), which the player shows as an error on the video while
//! the page stays as it was.
#![cfg_attr(not(ladybird_video), allow(dead_code))]
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// The argument that makes this program the decoder; the two sizes follow.
pub const ARG: &str = "--video-decoder";

/// The compressed bytes one NEED may bring (ffshim.c's read buffer).
pub const STREAM_IN: usize = 64 * 1024;
/// The largest access unit of a VioletGlass Canvas stream.
pub const UNIT_IN: usize = 4 << 20;

// Requests, browser to decoder.
/// a, b: the largest picture wanted; c: threads. Answers RESULT with a, b:
/// the video's size, d: its length in ms.
const OPEN: u32 = 1;
/// a: 1 to skip the picture's conversion. Answers RESULT with a: the kind
/// (`Next`), b, c: the picture's size, d: when it is due (ms), e: bytes.
const NEXT: u32 = 2;
/// d: where to, in ms. Answers a: < 0 if it could not.
const SEEK: u32 = 3;
/// a: 1 to leave out pictures no other needs.
const SKIP: u32 = 4;
/// a, b: the largest picture wanted.
const UNIT_OPEN: u32 = 5;
const UNIT_RESET: u32 = 6;
/// e: bytes of one access unit. Answers as NEXT.
const UNIT: u32 = 7;
/// What NEED and SEEK_IN are answered with: a, or d.
const HERE: u32 = 8;

// Decoder to browser.
/// It gave up its powers and waits.
const READY: u32 = 64;
const RESULT: u32 = 65;
/// a: how many bytes of the stream it wants.
const NEED: u32 = 66;
/// d: the offset, a: whence, as FFmpeg's seek callback.
const SEEK_IN: u32 = 67;

const MSG: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Msg {
    op: u32,
    a: i32,
    b: i32,
    c: i32,
    d: i64,
    e: i64,
}

impl Msg {
    fn new(op: u32) -> Msg {
        Msg { op, ..Msg::default() }
    }
    fn bytes(&self) -> [u8; MSG] {
        let mut out = [0u8; MSG];
        out[..4].copy_from_slice(&self.op.to_le_bytes());
        out[4..8].copy_from_slice(&self.a.to_le_bytes());
        out[8..12].copy_from_slice(&self.b.to_le_bytes());
        out[12..16].copy_from_slice(&self.c.to_le_bytes());
        out[16..24].copy_from_slice(&self.d.to_le_bytes());
        out[24..].copy_from_slice(&self.e.to_le_bytes());
        out
    }
    fn parse(b: &[u8; MSG]) -> Msg {
        let word = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let long = |at: usize| i64::from_le_bytes(b[at..at + 8].try_into().unwrap());
        Msg { op: word(0) as u32, a: word(4), b: word(8), c: word(12), d: long(16), e: long(24) }
    }
}

mod sys {
    use std::ffi::{c_int, c_long, c_short, c_void};
    #[repr(C)]
    pub struct PollFd {
        pub fd: c_int,
        pub events: c_short,
        pub revents: c_short,
    }
    #[cfg(target_os = "linux")]
    type Count = std::ffi::c_ulong;
    #[cfg(not(target_os = "linux"))]
    type Count = std::ffi::c_uint;
    unsafe extern "C" {
        pub fn mmap(at: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: c_long) -> *mut c_void;
        pub fn munmap(at: *mut c_void, len: usize) -> c_int;
        pub fn poll(fds: *mut PollFd, n: Count, ms: c_int) -> c_int;
        #[cfg(target_os = "linux")]
        pub fn memfd_create(name: *const std::ffi::c_char, flags: std::ffi::c_uint) -> c_int;
    }
    pub const READ_WRITE: c_int = 3;
    pub const SHARED: c_int = 1;
    pub const IN: c_short = 1;
}

/// The memory both processes map. Only ever read and written through copies:
/// the other side may change it at any time.
struct Shared {
    at: *mut u8,
    cap_in: usize,
    cap_out: usize,
}

// The mapping belongs to whoever holds this value.
unsafe impl Send for Shared {}

impl Shared {
    fn map(file: &File, cap_in: usize, cap_out: usize) -> io::Result<Shared> {
        let at = unsafe { sys::mmap(std::ptr::null_mut(), cap_in + cap_out, sys::READ_WRITE, sys::SHARED, file.as_raw_fd(), 0) };
        if at as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(Shared { at: at.cast(), cap_in, cap_out })
    }
    fn put_in(&self, data: &[u8]) {
        assert!(data.len() <= self.cap_in);
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.at, data.len()) }
    }
    fn take_in(&self, into: &mut [u8]) {
        assert!(into.len() <= self.cap_in);
        unsafe { std::ptr::copy_nonoverlapping(self.at, into.as_mut_ptr(), into.len()) }
    }
    fn out(&self) -> *mut u8 {
        unsafe { self.at.add(self.cap_in) }
    }
    /// `n` values of what the decoder wrote, copied out.
    fn take_out<T: Copy + Default>(&self, n: usize) -> Vec<T> {
        assert!(n.checked_mul(size_of::<T>()).is_some_and(|b| b <= self.cap_out));
        let mut v = Vec::<T>::with_capacity(n);
        unsafe {
            std::ptr::copy_nonoverlapping(self.out(), v.as_mut_ptr().cast::<u8>(), n * size_of::<T>());
            v.set_len(n);
        }
        v
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        unsafe { sys::munmap(self.at.cast(), self.cap_in + self.cap_out) };
    }
}

/// Memory with no name in any file system.
fn nameless(len: usize) -> io::Result<File> {
    #[cfg(target_os = "linux")]
    let file = {
        use std::os::fd::FromRawFd;
        // MFD_CLOEXEC: the child gets it as descriptor 1 alone.
        let fd = unsafe { sys::memfd_create(c"video".as_ptr(), 1) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        unsafe { File::from_raw_fd(fd) }
    };
    // (the host tests' stand-in)
    #[cfg(not(target_os = "linux"))]
    let file = {
        use std::sync::atomic::AtomicU32;
        static N: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("ladybird-video-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        let f = File::options().read(true).write(true).create_new(true).open(&path)?;
        std::fs::remove_file(&path)?;
        f
    };
    file.set_len(len as u64)?;
    Ok(file)
}

// ---------------------------------------------------------------------------
// The browser's side
// ---------------------------------------------------------------------------

/// Where the compressed stream comes from (video.rs `HttpRangeReader`).
pub trait Source {
    /// Bytes read, or FFmpeg's error.
    fn read(&mut self, into: &mut [u8]) -> i32;
    fn seek(&mut self, offset: i64, whence: i32) -> i64;
}

/// The decoder is gone, and why, for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lost(pub String);

/// What a stream holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub width: i32,
    pub height: i32,
    pub duration_ms: u32,
}

/// The next thing out of the stream.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Picture { w: usize, h: usize, px: Vec<u32>, ms: i64 },
    /// 48 kHz s16 stereo.
    Sound { pcm: Vec<u8>, ms: i64 },
    /// A picture that was decoded and not converted.
    Skipped { ms: i64 },
    /// The stream ended, or cannot be read on.
    End,
}

/// How long a decoder may take over one answer, in tenths of a second it was
/// waited for. Counted in waits, not by the clock: while the phone sleeps or
/// the browser is frozen behind another app nothing is counted.
const PATIENCE: u32 = 150;
/// The largest side of a picture.
const SIDE: i32 = 2048;

pub struct Decoder {
    child: Option<Child>,
    link: File,
    shared: Shared,
    stop: Arc<AtomicBool>,
    /// `PATIENCE`, or less in a test.
    patience: u32,
}

impl Decoder {
    /// Start one, for pictures of at most `out` bytes. `stop` ends any wait.
    #[cfg(ladybird_video)]
    pub fn start(cap_in: usize, cap_out: usize, stop: Arc<AtomicBool>) -> Result<Decoder, Lost> {
        let me = std::env::current_exe().map_err(|e| Lost(format!("The video decoder could not start: {e}")))?;
        let mut program = Command::new(me);
        program.args([ARG, &cap_in.to_string(), &cap_out.to_string()]);
        Decoder::launch(program, cap_in, cap_out, stop)
    }

    fn launch(mut program: Command, cap_in: usize, cap_out: usize, stop: Arc<AtomicBool>) -> Result<Decoder, Lost> {
        let failed = |e: io::Error| Lost(format!("The video decoder could not start: {e}"));
        let (ours, theirs) = UnixStream::pair().map_err(failed)?;
        let memory = nameless(cap_in + cap_out).map_err(failed)?;
        let shared = Shared::map(&memory, cap_in, cap_out).map_err(failed)?;
        // Nothing of the browser's goes along: every other descriptor is
        // closed on exec, and again by `confine`.
        let child = program
            .env_clear()
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::from(memory))
            .spawn()
            .map_err(failed)?;
        // It holds this process's copy of the decoder's end: with it open the
        // decoder's end would never be seen.
        drop(program);
        let mut d = Decoder { child: Some(child), link: File::from(OwnedFd::from(ours)), shared, stop, patience: PATIENCE };
        match d.receive() {
            Ok(m) if m.op == READY => Ok(d),
            Ok(_) => Err(d.lost("sent something else first")),
            Err(e) => Err(e),
        }
    }

    /// Kill it and say what happened to it.
    fn lost(&mut self, why: &str) -> Lost {
        let mut said = why.to_string();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            // (Killed only after it ended by itself: its own end is what is reported.)
            if let Ok(status) = child.wait() {
                match (status.signal(), status.code()) {
                    (Some(9), _) => {}
                    (Some(s), _) => said = format!("crashed, signal {s}"),
                    (_, Some(c)) => said = format!("ended with status {c}"),
                    _ => {}
                }
            }
        }
        if !self.stop.load(Relaxed) {
            println!("ladybird: video decoder lost: {said}");
        }
        Lost(format!("The video decoder stopped ({said}). Press play to try again."))
    }

    fn receive(&mut self) -> Result<Msg, Lost> {
        let mut buf = [0u8; MSG];
        let mut have = 0;
        let mut waits = 0;
        while have < MSG {
            if self.stop.load(Relaxed) {
                return Err(self.lost("closed"));
            }
            let mut p = sys::PollFd { fd: self.link.as_raw_fd(), events: sys::IN, revents: 0 };
            match unsafe { sys::poll(&mut p, 1, 100) } {
                0 => {
                    waits += 1;
                    if waits >= self.patience {
                        return Err(self.lost("no answer"));
                    }
                    continue;
                }
                n if n < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted => return Err(self.lost("no link")),
                n if n < 0 => continue,
                _ => {}
            }
            match self.link.read(&mut buf[have..]) {
                Ok(0) => return Err(self.lost("ended")),
                Ok(n) => have += n,
                Err(e) if matches!(e.kind(), io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock) => {}
                Err(_) => return Err(self.lost("no link")),
            }
        }
        Ok(Msg::parse(&buf))
    }

    fn send(&mut self, m: Msg) -> Result<(), Lost> {
        self.link.write_all(&m.bytes()).map_err(|_| self.lost("ended"))
    }

    /// One request and its answer; what the decoder wants of the stream in
    /// between comes from `source`.
    fn ask(&mut self, m: Msg, source: &mut dyn Source) -> Result<Msg, Lost> {
        if self.child.is_none() {
            return Err(Lost("The video decoder is not running.".into()));
        }
        self.send(m)?;
        loop {
            let m = self.receive()?;
            let answer = match m.op {
                RESULT => return Ok(m),
                NEED if m.a > 0 => {
                    let mut data = vec![0u8; (m.a as usize).min(self.shared.cap_in)];
                    let n = source.read(&mut data);
                    self.shared.put_in(&data[..(n.max(0) as usize).min(data.len())]);
                    Msg { a: n, ..Msg::new(HERE) }
                }
                SEEK_IN => Msg { d: source.seek(m.d, m.a), ..Msg::new(HERE) },
                _ => return Err(self.lost("sent nonsense")),
            };
            self.send(answer)?;
        }
    }

    pub fn open(&mut self, source: &mut dyn Source, max_w: i32, max_h: i32, threads: i32) -> Result<Option<Info>, Lost> {
        let r = self.ask(Msg { a: max_w, b: max_h, c: threads, ..Msg::new(OPEN) }, source)?;
        Ok((r.e == 1).then(|| Info { width: r.a.clamp(0, 1 << 16), height: r.b.clamp(0, 1 << 16), duration_ms: r.d.clamp(0, i64::from(i32::MAX)) as u32 }))
    }
    pub fn next(&mut self, source: &mut dyn Source, skip: bool) -> Result<Next, Lost> {
        let r = self.ask(Msg { a: skip.into(), ..Msg::new(NEXT) }, source)?;
        self.taken(r)
    }
    pub fn seek(&mut self, source: &mut dyn Source, ms: i64) -> Result<bool, Lost> {
        Ok(self.ask(Msg { d: ms, ..Msg::new(SEEK) }, source)?.a >= 0)
    }
    pub fn skip_unneeded(&mut self, on: bool) -> Result<(), Lost> {
        self.ask(Msg { a: on.into(), ..Msg::new(SKIP) }, &mut Nothing).map(|_| ())
    }
    pub fn unit_open(&mut self, max_w: i32, max_h: i32) -> Result<bool, Lost> {
        Ok(self.ask(Msg { a: max_w, b: max_h, ..Msg::new(UNIT_OPEN) }, &mut Nothing)?.e == 1)
    }
    pub fn unit_reset(&mut self) -> Result<(), Lost> {
        self.ask(Msg::new(UNIT_RESET), &mut Nothing).map(|_| ())
    }
    /// One access unit in, its picture out.
    pub fn unit(&mut self, data: &[u8]) -> Result<Next, Lost> {
        if data.is_empty() || data.len() > self.shared.cap_in {
            return Ok(Next::End);
        }
        self.shared.put_in(data);
        let r = self.ask(Msg { e: data.len() as i64, ..Msg::new(UNIT) }, &mut Nothing)?;
        self.taken(r)
    }

    fn taken(&mut self, r: Msg) -> Result<Next, Lost> {
        // (A time a day-long video would not have is the decoder's nonsense, not the clock's.)
        let ms = r.d.clamp(-(1 << 40), 1 << 40);
        match r.a {
            1 if (1..=SIDE).contains(&r.b) && (1..=SIDE).contains(&r.c) => {
                let n = r.b as usize * r.c as usize;
                if r.e != n as i64 * 4 || n * 4 > self.shared.cap_out {
                    return Err(self.lost("sent nonsense"));
                }
                Ok(Next::Picture { w: r.b as usize, h: r.c as usize, px: self.shared.take_out(n), ms })
            }
            2 if r.e >= 0 && r.e % 4 == 0 && r.e as u64 <= self.shared.cap_out as u64 => Ok(Next::Sound { pcm: self.shared.take_out(r.e as usize), ms }),
            3 => Ok(Next::Skipped { ms }),
            0 | -1 => Ok(Next::End),
            _ => Err(self.lost("sent nonsense")),
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// For the requests that read no stream.
struct Nothing;
impl Source for Nothing {
    fn read(&mut self, _: &mut [u8]) -> i32 {
        -1
    }
    fn seek(&mut self, _: i64, _: i32) -> i64 {
        -1
    }
}

// ---------------------------------------------------------------------------
// The decoder's side
// ---------------------------------------------------------------------------

/// What the C decoder's callbacks and the loop share.
struct Room {
    link: File,
    shared: Shared,
}

impl Room {
    fn send(&mut self, m: Msg) -> Option<()> {
        self.link.write_all(&m.bytes()).ok()
    }
    /// None: the browser is gone.
    fn receive(&mut self) -> Option<Msg> {
        let mut buf = [0u8; MSG];
        self.link.read_exact(&mut buf).ok()?;
        Some(Msg::parse(&buf))
    }
    /// The next bytes of the stream.
    fn need(&mut self, into: &mut [u8]) -> i32 {
        let want = into.len().min(self.shared.cap_in);
        let Some(m) = self.send(Msg { a: want as i32, ..Msg::new(NEED) }).and_then(|()| self.receive()) else { return -1 };
        if m.a > 0 {
            let n = (m.a as usize).min(want);
            self.shared.take_in(&mut into[..n]);
            return n as i32;
        }
        m.a
    }
    fn seek(&mut self, offset: i64, whence: i32) -> i64 {
        self.send(Msg { a: whence, d: offset, ..Msg::new(SEEK_IN) }).and_then(|()| self.receive()).map_or(-1, |m| m.d)
    }
}

/// What answers the requests: FFmpeg (`codec`), or a test's stand-in.
trait Codec {
    fn answer(&mut self, m: Msg, room: &mut Room) -> Msg;
}

fn serve(mut room: Room, codec: &mut dyn Codec) {
    if room.send(Msg::new(READY)).is_none() {
        return;
    }
    while let Some(m) = room.receive() {
        let r = codec.answer(m, &mut room);
        if room.send(Msg { op: RESULT, ..r }).is_none() {
            return;
        }
    }
}

/// `ladybird --video-decoder IN OUT`: this process is the decoder. Never
/// returns to the browser's own code.
#[cfg(ladybird_video)]
pub fn main(args: &[String]) -> ! {
    use std::os::fd::FromRawFd;
    let size = |k: usize| args.get(k).and_then(|a| a.parse::<usize>().ok()).filter(|n| (1..=64 << 20).contains(n));
    let (Some(cap_in), Some(cap_out)) = (size(0), size(1)) else { std::process::exit(2) };
    // 0 and 1 are what the browser gave (`Decoder::start`).
    let (link, memory) = unsafe { (File::from_raw_fd(0), File::from_raw_fd(1)) };
    let Ok(shared) = Shared::map(&memory, cap_in, cap_out) else { std::process::exit(2) };
    // From here on nothing but the socket, the shared memory and this
    // process's own. A system that does not know how leaves no decoder.
    if violet::sys("confine") != "ok" {
        eprintln!("ladybird: the video decoder could not give up its powers");
        std::process::exit(3);
    }
    serve(Room { link, shared }, &mut codec::Ffmpeg::default());
    std::process::exit(0)
}

#[cfg(ladybird_video)]
mod codec {
    use super::*;
    use std::ffi::{c_int, c_void};

    type IoReadFn = extern "C" fn(*mut c_void, *mut u8, c_int) -> c_int;
    type IoSeekFn = extern "C" fn(*mut c_void, i64, c_int) -> i64;

    unsafe extern "C" {
        fn ff_init_once();
        fn ff_open_stream(opaque: *mut c_void, read_fn: IoReadFn, seek_fn: Option<IoSeekFn>, max_w: c_int, max_h: c_int, threads: c_int) -> *mut c_void;
        fn ff_set_output(s: *mut c_void, out: *mut u8, cap: c_int);
        fn ff_duration_ms(s: *mut c_void) -> i64;
        fn ff_video_width(s: *mut c_void) -> c_int;
        fn ff_video_height(s: *mut c_void) -> c_int;
        fn ff_seek_ms(s: *mut c_void, target_ms: i64) -> c_int;
        fn ff_set_skip_nonref(s: *mut c_void, enable: c_int);
        fn ff_next_ex(
            s: *mut c_void,
            out_ptr: *mut *const u8,
            out_len: *mut c_int,
            out_w: *mut c_int,
            out_h: *mut c_int,
            out_pts_ms: *mut i64,
            skip_video_convert: c_int,
            audio_only: c_int,
        ) -> c_int;
        fn ff_h264_stream_open(max_w: c_int, max_h: c_int) -> *mut c_void;
        fn ff_h264_stream_set_output(s: *mut c_void, out: *mut u8, cap: c_int);
        fn ff_h264_stream_reset(s: *mut c_void);
        fn ff_h264_stream_decode(s: *mut c_void, data: *const u8, len: c_int, out_ptr: *mut *const u8, out_w: *mut c_int, out_h: *mut c_int) -> c_int;
    }

    extern "C" fn read(room: *mut c_void, buf: *mut u8, len: c_int) -> c_int {
        if buf.is_null() || len <= 0 {
            return -1;
        }
        // `room` is `answer`'s, which waits for the C call this came from.
        let (room, into) = unsafe { (&mut *room.cast::<Room>(), std::slice::from_raw_parts_mut(buf, len as usize)) };
        room.need(into)
    }
    extern "C" fn seek(room: *mut c_void, offset: i64, whence: c_int) -> i64 {
        unsafe { &mut *room.cast::<Room>() }.seek(offset, whence)
    }

    /// One stream or one series of access units, for this process's life.
    pub struct Ffmpeg {
        stream: *mut c_void,
        units: *mut c_void,
    }
    impl Default for Ffmpeg {
        fn default() -> Self {
            unsafe { ff_init_once() };
            Ffmpeg { stream: std::ptr::null_mut(), units: std::ptr::null_mut() }
        }
    }

    impl Codec for Ffmpeg {
        // (`room` stays where it is for as long as `serve` runs: FFmpeg keeps its address.)
        fn answer(&mut self, m: Msg, room: &mut Room) -> Msg {
            let mut r = Msg::new(RESULT);
            let (mut ptr, mut len, mut ms) = (std::ptr::null(), 0, 0);
            let (out, cap) = (room.shared.out(), room.shared.cap_out);
            match m.op {
                OPEN if self.stream.is_null() => unsafe {
                    self.stream = ff_open_stream((room as *mut Room).cast(), read, Some(seek), m.a, m.b, m.c);
                    if !self.stream.is_null() {
                        ff_set_output(self.stream, out, cap as c_int);
                        (r.a, r.b, r.d, r.e) = (ff_video_width(self.stream), ff_video_height(self.stream), ff_duration_ms(self.stream), 1);
                    }
                },
                NEXT if !self.stream.is_null() => {
                    r.a = unsafe { ff_next_ex(self.stream, &mut ptr, &mut len, &mut r.b, &mut r.c, &mut ms, m.a, 0) };
                    (r.d, r.e) = (ms, i64::from(len));
                    // Pictures are written where the browser reads them; sound is small.
                    if r.a == 2 && !ptr.is_null() && len > 0 && len as usize <= cap {
                        unsafe { std::ptr::copy_nonoverlapping(ptr, out, len as usize) };
                    }
                }
                SEEK if !self.stream.is_null() => r.a = unsafe { ff_seek_ms(self.stream, m.d) },
                SKIP if !self.stream.is_null() => unsafe { ff_set_skip_nonref(self.stream, m.a) },
                UNIT_OPEN if self.units.is_null() => unsafe {
                    self.units = ff_h264_stream_open(m.a, m.b);
                    if !self.units.is_null() {
                        ff_h264_stream_set_output(self.units, out, cap as c_int);
                        r.e = 1;
                    }
                },
                UNIT_RESET if !self.units.is_null() => unsafe { ff_h264_stream_reset(self.units) },
                UNIT if !self.units.is_null() && m.e > 0 && m.e as u64 <= room.shared.cap_in as u64 => {
                    // (FFmpeg copies the unit before it reads it.)
                    r.a = unsafe { ff_h264_stream_decode(self.units, room.shared.at, m.e as c_int, &mut ptr, &mut r.b, &mut r.c) };
                    r.e = i64::from(r.b) * i64::from(r.c) * 4;
                }
                _ => r.a = -1,
            }
            r
        }
    }
}

#[cfg(test)]
mod tests {
    //! A second process of this test binary is the decoder (the ignored tests
    //! below, started by name), with a stand-in for FFmpeg.
    use super::*;
    const IN: usize = 4096;
    const OUT: usize = 64 * 64 * 4;

    fn start(child: &str) -> Result<Decoder, Lost> {
        let mut program = Command::new(std::env::current_exe().unwrap());
        program.args(["--ignored", "--exact", &format!("decoder::tests::{child}"), "--nocapture", "--test-threads=1"]).stderr(Stdio::null());
        Decoder::launch(program, IN, OUT, Arc::default())
    }
    fn be(codec: &mut dyn Codec) -> ! {
        use std::os::fd::FromRawFd;
        // (Not a decoder's child when someone runs the ignored tests by hand.)
        let (link, memory) = unsafe { (File::from_raw_fd(0), File::from_raw_fd(1)) };
        let Ok(shared) = Shared::map(&memory, IN, OUT) else { std::process::exit(0) };
        serve(Room { link, shared }, codec);
        std::process::exit(0)
    }
    struct Fake(fn(Msg, &mut Room) -> Msg);
    impl Codec for Fake {
        fn answer(&mut self, m: Msg, room: &mut Room) -> Msg {
            (self.0)(m, room)
        }
    }
    /// A picture of what it read from the stream, after a seek.
    fn picture(m: Msg, room: &mut Room) -> Msg {
        match m.op {
            OPEN => Msg { a: 640, b: 360, d: 5000, e: 1, ..Msg::new(RESULT) },
            NEXT => {
                assert_eq!(room.seek(100, 0), 100);
                let mut data = [0u8; 8];
                let n = room.need(&mut data);
                if n <= 0 {
                    return Msg::new(RESULT);
                }
                unsafe { std::ptr::write_bytes(room.shared.out(), data[7], 4 * 2 * 4) };
                Msg { a: 1, b: 4, c: 2, d: 40, e: 32, ..Msg::new(RESULT) }
            }
            _ => Msg::new(RESULT),
        }
    }

    #[test]
    #[ignore]
    fn child_good() {
        be(&mut Fake(picture))
    }
    #[test]
    #[ignore]
    fn child_crashes() {
        be(&mut Fake(|m, room| if m.op == NEXT { std::process::abort() } else { picture(m, room) }))
    }
    #[test]
    #[ignore]
    fn child_lies() {
        // Sizes past the memory, and a message that is none.
        be(&mut Fake(|m, room| match m.op {
            NEXT if m.a == 0 => Msg { a: 1, b: 2000, c: 2000, e: 16_000_000, ..Msg::new(RESULT) },
            NEXT => Msg { a: 2, e: i64::MAX - 3, ..Msg::new(RESULT) },
            SEEK => {
                room.send(Msg::new(77));
                Msg::new(RESULT)
            }
            _ => picture(m, room),
        }))
    }
    #[test]
    #[ignore]
    fn child_hangs() {
        be(&mut Fake(|m, room| {
            if m.op == NEXT {
                std::thread::sleep(std::time::Duration::from_secs(600));
            }
            picture(m, room)
        }))
    }

    struct Bytes(Vec<u8>, usize);
    impl Source for Bytes {
        fn read(&mut self, into: &mut [u8]) -> i32 {
            let n = into.len().min(self.0.len() - self.1);
            into[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
            self.1 += n;
            n as i32
        }
        fn seek(&mut self, offset: i64, _: i32) -> i64 {
            self.1 = offset as usize;
            offset
        }
    }
    fn stream() -> Bytes {
        Bytes((0..200).collect(), 0)
    }

    #[test]
    fn compressed_bytes_go_in_and_a_picture_comes_back() {
        let (mut d, mut s) = (start("child_good").unwrap(), stream());
        assert_eq!(d.open(&mut s, 640, 360, 1).unwrap(), Some(Info { width: 640, height: 360, duration_ms: 5000 }));
        assert_eq!(d.next(&mut s, false).unwrap(), Next::Picture { w: 4, h: 2, px: vec![0x6b6b_6b6b; 8], ms: 40 });
        s.0.truncate(100);
        assert_eq!(d.next(&mut s, false).unwrap(), Next::End);
    }

    #[test]
    fn a_crash_is_an_error_and_the_next_decoder_works() {
        let (mut d, mut s) = (start("child_crashes").unwrap(), stream());
        d.open(&mut s, 640, 360, 1).unwrap();
        d.patience = u32::MAX; // (seen by its end, not by its silence)
        let Lost(why) = d.next(&mut s, false).unwrap_err();
        assert!(why.contains("crashed, signal 6"), "{why}");
        // Asked again it says so; it does not start by itself, or block.
        assert!(d.next(&mut s, false).is_err() && d.seek(&mut s, 0).is_err());
        assert!(start("child_good").unwrap().open(&mut s, 640, 360, 1).unwrap().is_some());
    }

    #[test]
    fn what_a_decoder_says_is_not_believed() {
        for ask in [|d: &mut Decoder| d.next(&mut Nothing, false).map(|_| ()), |d: &mut Decoder| d.next(&mut Nothing, true).map(|_| ()), |d: &mut Decoder| d.seek(&mut Nothing, 1).map(|_| ())] {
            let Lost(why) = ask(&mut start("child_lies").unwrap()).unwrap_err();
            assert!(why.contains("nonsense"), "{why}");
        }
        // It read the stream past what there is room for: only the room is used.
        assert_eq!(Msg::parse(&Msg { op: 1, a: -2, b: 3, c: -4, d: i64::MIN, e: 6 }.bytes()), Msg { op: 1, a: -2, b: 3, c: -4, d: i64::MIN, e: 6 });
    }

    #[test]
    fn a_decoder_that_hangs_is_given_up_when_the_player_closes_and_after_a_while() {
        let mut d = start("child_hangs").unwrap();
        let stop = d.stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            stop.store(true, Relaxed);
        });
        assert!(d.next(&mut Nothing, false).is_err());
        let mut d = start("child_hangs").unwrap();
        d.patience = 3;
        let Lost(why) = d.next(&mut Nothing, false).unwrap_err();
        assert!(why.contains("no answer"), "{why}");
    }

    #[test]
    fn a_program_that_is_no_decoder_is_an_error() {
        let Err(Lost(why)) = Decoder::launch(Command::new("/usr/bin/true"), IN, OUT, Arc::default()) else { panic!() };
        assert!(why.contains("stopped"), "{why}");
        assert!(Decoder::launch(Command::new("/no/such/program"), IN, OUT, Arc::default()).is_err());
    }
}
