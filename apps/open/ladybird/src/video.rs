//! Seekable HTTP-Range MP4 (H.264 + AAC) streaming video player for Ladybird on
//! VioletOS, backed by pre-built AArch64 static FFmpeg (`ffshim.c`, NEON
//! YUV420P->BGRA + 48 kHz stereo `swresample`) when `cfg(ladybird_video)` is
//! active, and a clean compile-safe stub on host builds without FFmpeg.
//!
//! Safety & resource discipline:
//! - Zero external crates (`std::ffi::{c_int, c_void}`, `violet::http` via `crate::net`).
//! - Opens `/dev/violet/audio` ONLY inside the active playback audio thread and
//!   closes it immediately on `stop()` / `Drop` so background music is untouched.
//! - Uses 1..=2 decode threads, 256 KiB read-ahead window, and 512 KiB pinned
//!   `moov` header cache.
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;

use violet::{Canvas, Rect};

use crate::url::Url;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum VideoSource {
    YouTube { id: String, title: String, author: String },
    DirectMp4 { url: Url, title: String },
}

#[derive(Clone)]
pub struct VideoFrame {
    pub w: usize,
    pub h: usize,
    pub px: Arc<Vec<u32>>,
}

#[derive(Clone)]
pub struct PlayerSnapshot {
    pub title: String,
    pub author: String,
    pub status: String,
    pub error: Option<String>,
    pub quality: String,
    pub frame: Option<VideoFrame>,
    pub frame_seq: u64,
    pub fps_x10: u32,
    pub position_ms: u32,
    pub duration_ms: u32,
    pub buffered_ms: u32,
    pub paused: bool,
    pub ended: bool,
}

struct SharedMeta {
    title: String,
    author: String,
    status: String,
    error: Option<String>,
    quality: String,
    frame: Option<VideoFrame>,
    frame_seq: u64,
    fps_x10: u32,
}

pub struct VideoPlayer {
    meta: Arc<Mutex<SharedMeta>>,
    paused: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    position_ms: Arc<AtomicU32>,
    duration_ms: Arc<AtomicU32>,
    buffered_ms: Arc<AtomicU32>,
    seek_target_ms: Arc<AtomicI64>,
    audio_gen: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

impl VideoPlayer {
    /// True on AArch64 VioletOS builds linked with static FFmpeg (`ffshim.c`).
    #[allow(dead_code)]
    pub fn is_supported() -> bool {
        cfg!(ladybird_video)
    }

    pub fn start(source: VideoSource) -> Self {
        let (title, author) = match &source {
            VideoSource::YouTube { title, author, .. } => (title.clone(), author.clone()),
            VideoSource::DirectMp4 { title, .. } => (title.clone(), String::new()),
        };

        let meta = Arc::new(Mutex::new(SharedMeta {
            title,
            author,
            status: "Connecting…".into(),
            error: None,
            quality: "360p".into(),
            frame: None,
            frame_seq: 0,
            fps_x10: 0,
        }));
        let paused = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let position_ms = Arc::new(AtomicU32::new(0));
        let duration_ms = Arc::new(AtomicU32::new(0));
        let buffered_ms = Arc::new(AtomicU32::new(0));
        let seek_target_ms = Arc::new(AtomicI64::new(-1));
        let audio_gen = Arc::new(AtomicU32::new(1));
        let stop = Arc::new(AtomicBool::new(false));

        let player = Self {
            meta: meta.clone(),
            paused: paused.clone(),
            ended: ended.clone(),
            position_ms: position_ms.clone(),
            duration_ms: duration_ms.clone(),
            buffered_ms: buffered_ms.clone(),
            seek_target_ms: seek_target_ms.clone(),
            audio_gen: audio_gen.clone(),
            stop: stop.clone(),
        };

        #[cfg(ladybird_video)]
        {
            thread::spawn(move || {
                ffmpeg_impl::run_session(
                    source,
                    meta,
                    paused,
                    ended,
                    position_ms,
                    duration_ms,
                    buffered_ms,
                    seek_target_ms,
                    audio_gen,
                    stop,
                );
            });
        }

        #[cfg(not(ladybird_video))]
        {
            let _ = (&paused, &ended, &position_ms, &duration_ms, &buffered_ms, &seek_target_ms, &audio_gen, &stop);
            thread::spawn(move || {
                let mut m = meta.lock().unwrap();
                match source {
                    VideoSource::YouTube { id, .. } => match crate::net::resolve_youtube_stream(&id) {
                        Ok(stream) => {
                            if stream.height > 0 {
                                m.quality = format!("{}p", stream.height);
                            }
                            m.status.clear();
                            m.error = Some("Video decode is enabled on AArch64 VioletOS builds (FFmpeg linked).".into());
                        }
                        Err(e) => {
                            m.status.clear();
                            m.error = Some(format!("Stream resolve failed: {e}"));
                        }
                    },
                    VideoSource::DirectMp4 { .. } => {
                        m.status.clear();
                        m.error = Some("Video decode is enabled on AArch64 VioletOS builds (FFmpeg linked).".into());
                    }
                }
            });
        }

        player
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        let m = self.meta.lock().unwrap();
        PlayerSnapshot {
            title: m.title.clone(),
            author: m.author.clone(),
            status: m.status.clone(),
            error: m.error.clone(),
            quality: m.quality.clone(),
            frame: m.frame.clone(),
            frame_seq: m.frame_seq,
            fps_x10: m.fps_x10,
            position_ms: self.position_ms.load(Relaxed),
            duration_ms: self.duration_ms.load(Relaxed),
            buffered_ms: self.buffered_ms.load(Relaxed),
            paused: self.paused.load(Relaxed),
            ended: self.ended.load(Relaxed),
        }
    }

    pub fn toggle_pause(&self) {
        let was_paused = self.paused.load(Relaxed);
        self.set_paused(!was_paused);
    }

    pub fn set_paused(&self, pause: bool) {
        self.paused.store(pause, Relaxed);
        if pause {
            // Drop any queued tail PCM immediately so pause feels instant.
            self.audio_gen.fetch_add(1, Relaxed);
        } else if self.ended.load(Relaxed) {
            self.ended.store(false, Relaxed);
            self.seek_ms(0);
        }
    }

    pub fn seek_ms(&self, ms: u32) {
        let dur = self.duration_ms.load(Relaxed);
        if dur == 0 {
            return;
        }
        let clamped = if dur > 1000 { ms.min(dur - 500) } else { ms.min(dur) };
        self.ended.store(false, Relaxed);
        self.position_ms.store(clamped, Relaxed);
        self.audio_gen.fetch_add(1, Relaxed);
        self.seek_target_ms.store(clamped as i64, Relaxed);
    }

    pub fn seek_rel_ms(&self, delta: i64) {
        let cur = self.position_ms.load(Relaxed) as i64;
        let next = (cur + delta).max(0) as u32;
        self.seek_ms(next);
    }

    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
        self.audio_gen.fetch_add(1, Relaxed);
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---------------------------------------------------------------------------
// Fast clipped Portrait & 90° CW Landscape video frame blitters
// ---------------------------------------------------------------------------

/// Aspect-preserving portrait video blit into `dst` (zero per-pixel divisions, clipped).
pub fn blit_portrait(c: &mut Canvas, frame: &VideoFrame, dst: Rect) {
    c.fill(dst, 0xFF00_0000);
    if frame.w == 0 || frame.h == 0 || dst.is_empty() || frame.px.len() < frame.w * frame.h {
        return;
    }
    let dw = dst.width() as usize;
    let dh = dst.height() as usize;
    let (fit_w, fit_h) = if frame.w * dh >= frame.h * dw {
        (dw, ((frame.h * dw) / frame.w).max(1).min(dh))
    } else {
        (((frame.w * dh) / frame.h).max(1).min(dw), dh)
    };
    let ox = dst.x0 + ((dw - fit_w) / 2) as i32;
    let oy = dst.y0 + ((dh - fit_h) / 2) as i32;
    let clip = c.clip();
    let vis = Rect::new(ox, oy, ox + fit_w as i32, oy + fit_h as i32).intersect(clip);
    if vis.is_empty() {
        return;
    }
    let mut sx_lut = vec![0usize; fit_w];
    for x in 0..fit_w {
        sx_lut[x] = ((x * frame.w) / fit_w).min(frame.w - 1);
    }
    let cw = c.w;
    let x_start = (vis.x0 - ox) as usize;
    let x_end = (vis.x1 - ox) as usize;
    for dy in vis.y0..vis.y1 {
        let y = (dy - oy) as usize;
        let sy = ((y * frame.h) / fit_h).min(frame.h - 1);
        let src = &frame.px[sy * frame.w..(sy + 1) * frame.w];
        let row_off = dy as usize * cw + vis.x0 as usize;
        let dst_row = &mut c.px[row_off..row_off + (x_end - x_start)];
        for (px, &sx) in dst_row.iter_mut().zip(&sx_lut[x_start..x_end]) {
            *px = src[sx];
        }
    }
}

/// Fast L1-tiled 90-degree CW widescreen landscape blit into `bounds` (clipped).
pub fn blit_landscape(c: &mut Canvas, frame: &VideoFrame, bounds: Rect) -> Rect {
    c.fill(bounds, 0xFF00_0000);
    if frame.w == 0 || frame.h == 0 || bounds.is_empty() || frame.px.len() < frame.w * frame.h {
        return bounds;
    }
    let avail_w = bounds.width() as usize;
    let avail_h = bounds.height() as usize;
    let (rot_w, rot_h) = if frame.w * avail_w >= frame.h * avail_h {
        (((frame.h * avail_h) / frame.w).max(1).min(avail_w), avail_h)
    } else {
        (avail_w, ((frame.w * avail_w) / frame.h).max(1).min(avail_h))
    };
    let ox = bounds.x0 + ((avail_w - rot_w) / 2) as i32;
    let oy = bounds.y0 + ((avail_h - rot_h) / 2) as i32;
    let dst_rect = Rect::new(ox, oy, ox + rot_w as i32, oy + rot_h as i32);
    let vis = dst_rect.intersect(c.clip());
    if vis.is_empty() {
        return dst_rect;
    }

    let mut sy_lut = vec![0usize; rot_w];
    for dx in 0..rot_w {
        sy_lut[dx] = frame.h - 1 - ((dx * frame.h) / rot_w).min(frame.h - 1);
    }
    let mut sx_lut = vec![0usize; rot_h];
    for dy in 0..rot_h {
        sx_lut[dy] = ((dy * frame.w) / rot_h).min(frame.w - 1);
    }

    let cw = c.w;
    let fw = frame.w;
    let fpx = &frame.px;
    let x0 = (vis.x0 - ox) as usize;
    let x1 = (vis.x1 - ox) as usize;
    let y0 = (vis.y0 - oy) as usize;
    let y1 = (vis.y1 - oy) as usize;
    const T: usize = 16;
    let mut ty = y0;
    while ty < y1 {
        let ty_end = (ty + T).min(y1);
        let mut tx = x0;
        while tx < x1 {
            let tx_end = (tx + T).min(x1);
            for dy in ty..ty_end {
                let sx = sx_lut[dy];
                let dst_y = (oy as usize) + dy;
                let dst_row = &mut c.px[dst_y * cw + (ox as usize) + tx..dst_y * cw + (ox as usize) + tx_end];
                for (k, px) in dst_row.iter_mut().enumerate() {
                    let sy = sy_lut[tx + k];
                    *px = fpx[sy * fw + sx];
                }
            }
            tx += T;
        }
        ty += T;
    }
    dst_rect
}

// ---------------------------------------------------------------------------
// Seekable HTTP-Range reader (shared logic + unit-tested even on host!)
// ---------------------------------------------------------------------------

#[cfg(any(ladybird_video, test))]
mod range_io {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    pub const AVSEEK_SIZE: i32 = 0x10000;
    pub const AVERROR_EOF: i32 = -(('E' as i32) | (('O' as i32) << 8) | (('F' as i32) << 16) | ((' ' as i32) << 24));
    pub const READ_CHUNK: u64 = 256 * 1024;
    pub const HEADER_CACHE_CAP: u64 = 512 * 1024;

    pub trait RangeFetcher {
        fn fetch(&mut self, start: u64, end_inclusive: u64) -> Result<(Vec<u8>, Option<u64>), String>;
    }

    pub struct HttpRangeReader<F: RangeFetcher> {
        fetcher: F,
        pub total_size: u64,
        pos: u64,
        header_cache: Vec<u8>,
        win_start: u64,
        win_buf: Vec<u8>,
        stop: Arc<AtomicBool>,
        pub last_err: Option<String>,
    }

    impl<F: RangeFetcher> HttpRangeReader<F> {
        pub fn new(mut fetcher: F, known_len: u64, stop: Arc<AtomicBool>) -> Result<Self, String> {
            let end = if known_len > 0 {
                (READ_CHUNK - 1).min(known_len - 1)
            } else {
                READ_CHUNK - 1
            };
            let (first, probed_total) = fetcher.fetch(0, end)?;
            let total_size = probed_total
                .or((known_len > 0).then_some(known_len))
                .unwrap_or(first.len() as u64);
            if first.is_empty() || total_size == 0 {
                return Err("Empty video response".into());
            }
            Ok(Self {
                fetcher,
                total_size,
                pos: 0,
                header_cache: first.clone(),
                win_start: 0,
                win_buf: first,
                stop,
                last_err: None,
            })
        }

        pub fn read_bytes(&mut self, dst: &mut [u8]) -> i32 {
            if self.stop.load(Relaxed) || self.pos >= self.total_size {
                return AVERROR_EOF;
            }
            let want = dst.len().min((self.total_size - self.pos) as usize);
            if want == 0 {
                return AVERROR_EOF;
            }

            // 1. Pinned moov header cache (0..header_cache.len()).
            if (self.pos as usize) < self.header_cache.len() {
                let off = self.pos as usize;
                let n = want.min(self.header_cache.len() - off);
                dst[..n].copy_from_slice(&self.header_cache[off..off + n]);
                self.pos += n as u64;
                return n as i32;
            }

            // 2. Sliding 256 KiB read-ahead window.
            let win_end = self.win_start + self.win_buf.len() as u64;
            if self.pos >= self.win_start && self.pos < win_end {
                let off = (self.pos - self.win_start) as usize;
                let n = want.min(self.win_buf.len() - off);
                dst[..n].copy_from_slice(&self.win_buf[off..off + n]);
                self.pos += n as u64;
                return n as i32;
            }

            // 3. Fetch next 256 KiB chunk with up to 3 retries.
            let fetch_start = self.pos;
            let fetch_end = (fetch_start + READ_CHUNK - 1).min(self.total_size - 1);
            for attempt in 0..3 {
                if self.stop.load(Relaxed) {
                    return AVERROR_EOF;
                }
                match self.fetcher.fetch(fetch_start, fetch_end) {
                    Ok((data, tot)) if !data.is_empty() => {
                        if let Some(t) = tot
                            && t > self.total_size
                        {
                            self.total_size = t;
                        }
                        if fetch_start == self.header_cache.len() as u64
                            && (self.header_cache.len() as u64 + data.len() as u64) <= HEADER_CACHE_CAP
                        {
                            self.header_cache.extend_from_slice(&data);
                        }
                        self.win_start = fetch_start;
                        self.win_buf = data;
                        self.last_err = None;
                        let n = want.min(self.win_buf.len());
                        dst[..n].copy_from_slice(&self.win_buf[..n]);
                        self.pos += n as u64;
                        return n as i32;
                    }
                    Ok(_) => return AVERROR_EOF,
                    Err(e) => {
                        self.last_err = Some(e);
                        if attempt < 2 {
                            thread::sleep(Duration::from_millis(120));
                        }
                    }
                }
            }
            AVERROR_EOF
        }

        pub fn seek_pos(&mut self, offset: i64, whence: i32) -> i64 {
            let base_whence = whence & !0x20000; // mask AVSEEK_FORCE
            if base_whence == AVSEEK_SIZE {
                return self.total_size as i64;
            }
            let target = match base_whence {
                0 => offset,
                1 => self.pos as i64 + offset,
                2 => self.total_size as i64 + offset,
                _ => return -1,
            };
            if target < 0 || (target as u64) > self.total_size {
                return -1;
            }
            self.pos = target as u64;
            target
        }

        #[allow(dead_code)]
        pub fn buffered_fraction_ms(&self, dur_ms: u32) -> u32 {
            if self.total_size == 0 || dur_ms == 0 {
                return 0;
            }
            let hi = (self.win_start + self.win_buf.len() as u64).max(self.pos).min(self.total_size);
            ((hi as u128 * dur_ms as u128) / self.total_size as u128) as u32
        }
    }
}

// ---------------------------------------------------------------------------
// AArch64 FFmpeg streaming backend (`cfg(ladybird_video)`)
// ---------------------------------------------------------------------------

#[cfg(ladybird_video)]
mod ffmpeg_impl {
    use std::ffi::{c_int, c_void};
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::Relaxed};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::range_io::{HttpRangeReader, RangeFetcher, AVERROR_EOF};
    use super::{SharedMeta, VideoFrame, VideoSource};
    use crate::net;
    use crate::url::Url;

    type IoReadFn = extern "C" fn(*mut c_void, *mut u8, c_int) -> c_int;
    type IoSeekFn = extern "C" fn(*mut c_void, i64, c_int) -> i64;

    #[repr(C)]
    struct FfStream {
        _priv: [u8; 0],
    }

    unsafe extern "C" {
        fn ff_init_once();
        fn ff_open_stream(
            opaque: *mut c_void,
            read_fn: IoReadFn,
            seek_fn: Option<IoSeekFn>,
            max_w: c_int,
            max_h: c_int,
            threads: c_int,
        ) -> *mut FfStream;
        fn ff_duration_ms(s: *mut FfStream) -> i64;
        fn ff_video_width(s: *mut FfStream) -> c_int;
        fn ff_video_height(s: *mut FfStream) -> c_int;
        fn ff_seek_ms(s: *mut FfStream, target_ms: i64) -> c_int;
        fn ff_set_skip_nonref(s: *mut FfStream, enable: c_int);
        fn ff_next_ex(
            s: *mut FfStream,
            out_ptr: *mut *const u8,
            out_len: *mut c_int,
            out_w: *mut c_int,
            out_h: *mut c_int,
            out_pts_ms: *mut i64,
            skip_video_convert: c_int,
            audio_only: c_int,
        ) -> c_int;
        fn ff_close(s: *mut FfStream);
    }

    struct NetRangeFetcher {
        url: Url,
        ua: String,
    }

    impl RangeFetcher for NetRangeFetcher {
        fn fetch(&mut self, start: u64, end_inclusive: u64) -> Result<(Vec<u8>, Option<u64>), String> {
            net::fetch_range(&self.url, &self.ua, start, end_inclusive).map_err(|e| e.to_string())
        }
    }

    extern "C" fn cb_read(opaque: *mut c_void, buf: *mut u8, buf_size: c_int) -> c_int {
        if opaque.is_null() || buf.is_null() || buf_size <= 0 {
            return AVERROR_EOF;
        }
        let reader = unsafe { &mut *(opaque as *mut HttpRangeReader<NetRangeFetcher>) };
        let dst = unsafe { std::slice::from_raw_parts_mut(buf, buf_size as usize) };
        reader.read_bytes(dst)
    }

    extern "C" fn cb_seek(opaque: *mut c_void, offset: i64, whence: c_int) -> i64 {
        if opaque.is_null() {
            return -1;
        }
        let reader = unsafe { &mut *(opaque as *mut HttpRangeReader<NetRangeFetcher>) };
        reader.seek_pos(offset, whence)
    }

    struct AudioPacket {
        gen_id: u32,
        pcm: Vec<u8>,
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_session(
        source: VideoSource,
        meta: Arc<Mutex<SharedMeta>>,
        paused: Arc<AtomicBool>,
        ended: Arc<AtomicBool>,
        position_ms: Arc<AtomicU32>,
        duration_ms: Arc<AtomicU32>,
        buffered_ms: Arc<AtomicU32>,
        seek_target_ms: Arc<AtomicI64>,
        audio_gen: Arc<AtomicU32>,
        stop: Arc<AtomicBool>,
    ) {
        unsafe { ff_init_once() };

        let (stream_url, ua, known_len, label) = match source {
            VideoSource::YouTube { id, .. } => {
                {
                    meta.lock().unwrap().status = "Resolving YouTube stream…".into();
                }
                match net::resolve_youtube_stream(&id) {
                    Ok(r) => {
                        let q = if r.height > 0 { format!("{}p", r.height) } else { "360p".into() };
                        (r.url, r.user_agent, r.content_length.unwrap_or(0), q)
                    }
                    Err(e) => {
                        let mut m = meta.lock().unwrap();
                        m.status.clear();
                        m.error = Some(format!("Could not resolve video: {e}"));
                        return;
                    }
                }
            }
            VideoSource::DirectMp4 { url, .. } => {
                let ua = "Mozilla/5.0 (Linux; Android 14; Mobile) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36".to_string();
                (url, ua, 0, "MP4".into())
            }
        };

        if stop.load(Relaxed) {
            return;
        }

        {
            let mut m = meta.lock().unwrap();
            m.quality = label;
            m.status = "Buffering…".into();
        }

        let mut reader = Box::new(match HttpRangeReader::new(NetRangeFetcher { url: stream_url, ua }, known_len, stop.clone()) {
            Ok(r) => r,
            Err(e) => {
                let mut m = meta.lock().unwrap();
                m.status.clear();
                m.error = Some(format!("Stream open failed: {e}"));
                return;
            }
        });

        // Cap decode threads at 2 on Fogona to keep RAM & thread count lean.
        let cores = thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let ff_threads = cores.clamp(1, 2) as c_int;
        let opaque = (&mut *reader as *mut HttpRangeReader<NetRangeFetcher>) as *mut c_void;
        let ff = unsafe { ff_open_stream(opaque, cb_read, Some(cb_seek), 640, 360, ff_threads) };
        if ff.is_null() {
            let mut m = meta.lock().unwrap();
            m.status.clear();
            m.error = Some("Could not decode MP4 stream".into());
            return;
        }

        let ff_dur = unsafe { ff_duration_ms(ff) };
        let total_dur_ms = if ff_dur > 0 { ff_dur as u32 } else { 0 };
        duration_ms.store(total_dur_ms, Relaxed);
        let vw = unsafe { ff_video_width(ff) };
        let vh = unsafe { ff_video_height(ff) };
        println!("ladybird: video opened {}x{} dur={}ms bytes={} threads={}", vw, vh, total_dur_ms, reader.total_size, ff_threads);
        {
            let mut m = meta.lock().unwrap();
            if vh > 0 {
                m.quality = format!("{vh}p");
            }
            m.status.clear();
            m.error = None;
        }

        // Open `/dev/violet/audio` ONLY inside this active playback thread; drops immediately on exit!
        let (aud_tx, aud_rx) = mpsc::sync_channel::<AudioPacket>(24);
        let a_stop = stop.clone();
        let a_paused = paused.clone();
        let a_gen = audio_gen.clone();
        let audio_thread = thread::spawn(move || {
            let mut dev = OpenOptions::new().write(true).open("/dev/violet/audio").ok();
            while !a_stop.load(Relaxed) {
                let pkt = match aud_rx.recv_timeout(Duration::from_millis(30)) {
                    Ok(p) => p,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if pkt.gen_id != a_gen.load(Relaxed) {
                    continue;
                }
                let mut off = 0usize;
                while off < pkt.pcm.len() && !a_stop.load(Relaxed) && pkt.gen_id == a_gen.load(Relaxed) {
                    while a_paused.load(Relaxed) && !a_stop.load(Relaxed) && pkt.gen_id == a_gen.load(Relaxed) {
                        thread::sleep(Duration::from_millis(15));
                    }
                    if a_stop.load(Relaxed) || pkt.gen_id != a_gen.load(Relaxed) {
                        break;
                    }
                    let end = (off + 7680).min(pkt.pcm.len()); // ~40 ms @ 48 kHz stereo s16
                    if let Some(ref mut f) = dev {
                        if f.write_all(&pkt.pcm[off..end]).is_err() {
                            dev = None;
                        }
                    } else {
                        thread::sleep(Duration::from_millis(36));
                    }
                    off = end;
                }
            }
            // Explicit drop closes `/dev/violet/audio` immediately.
            drop(dev);
        });

        let mut ptr: *const u8 = std::ptr::null();
        let mut len: c_int = 0;
        let mut fw: c_int = 0;
        let mut fh: c_int = 0;
        let mut pts_ms: i64 = 0;

        let mut clock_anchor: Option<(Instant, i64)> = None;
        let mut seek_floor_ms: i64 = -1;
        let mut preview_one_frame = false;
        let mut skip_nonref = false;
        let mut fps_start = Instant::now();
        let mut fps_frames: u32 = 0;
        let mut cur_gen = audio_gen.load(Relaxed);

        while !stop.load(Relaxed) {
            let req_seek = seek_target_ms.swap(-1, Relaxed);
            if req_seek >= 0 {
                let ret = unsafe { ff_seek_ms(ff, req_seek) };
                cur_gen = audio_gen.load(Relaxed);
                clock_anchor = None;
                skip_nonref = false;
                unsafe { ff_set_skip_nonref(ff, 0) };
                if ret >= 0 {
                    seek_floor_ms = req_seek;
                    preview_one_frame = paused.load(Relaxed);
                    position_ms.store(req_seek as u32, Relaxed);
                    ended.store(false, Relaxed);
                    let mut m = meta.lock().unwrap();
                    m.status.clear();
                    m.error = None;
                } else {
                    preview_one_frame = false;
                }
                continue;
            }

            if paused.load(Relaxed) && !preview_one_frame {
                let p0 = Instant::now();
                while paused.load(Relaxed) && !stop.load(Relaxed) && seek_target_ms.load(Relaxed) < 0 {
                    thread::sleep(Duration::from_millis(20));
                }
                if let Some((ref mut t0, _)) = clock_anchor {
                    *t0 += p0.elapsed();
                }
                cur_gen = audio_gen.load(Relaxed);
                continue;
            }

            let skip_convert = if seek_floor_ms >= 0 { 1 } else { 0 };
            let kind = unsafe { ff_next_ex(ff, &mut ptr, &mut len, &mut fw, &mut fh, &mut pts_ms, skip_convert, 0) };
            buffered_ms.store(reader.buffered_fraction_ms(total_dur_ms), Relaxed);

            if kind == 2 && !ptr.is_null() && len > 0 {
                if preview_one_frame || (seek_floor_ms >= 0 && pts_ms + 40 < seek_floor_ms) {
                    continue;
                }
                let slice = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
                let mut pending = Some(AudioPacket { gen_id: cur_gen, pcm: slice.to_vec() });
                while let Some(p) = pending.take() {
                    if stop.load(Relaxed) || seek_target_ms.load(Relaxed) >= 0 || paused.load(Relaxed) {
                        break;
                    }
                    match aud_tx.try_send(p) {
                        Ok(()) => break,
                        Err(mpsc::TrySendError::Full(back)) => {
                            pending = Some(back);
                            thread::sleep(Duration::from_millis(8));
                        }
                        Err(mpsc::TrySendError::Disconnected(_)) => break,
                    }
                }
                continue;
            }

            if kind == 1 && !ptr.is_null() && fw > 0 && fh > 0 {
                if seek_floor_ms >= 0 && pts_ms + 60 < seek_floor_ms {
                    continue;
                }
                if seek_floor_ms >= 0 {
                    seek_floor_ms = -1;
                    clock_anchor = Some((Instant::now(), pts_ms));
                }
                if !preview_one_frame {
                    let (t0, m0) = *clock_anchor.get_or_insert((Instant::now(), pts_ms));
                    let elapsed_ms = m0 + t0.elapsed().as_millis() as i64;
                    if pts_ms > elapsed_ms + 4 {
                        let mut rem = (pts_ms - elapsed_ms).min(250);
                        while rem > 0 && !stop.load(Relaxed) && seek_target_ms.load(Relaxed) < 0 && !paused.load(Relaxed) {
                            let step = rem.min(15);
                            thread::sleep(Duration::from_millis(step as u64));
                            rem -= step;
                        }
                        if skip_nonref {
                            skip_nonref = false;
                            unsafe { ff_set_skip_nonref(ff, 0) };
                        }
                    } else if elapsed_ms > pts_ms + 140 {
                        if !skip_nonref {
                            skip_nonref = true;
                            unsafe { ff_set_skip_nonref(ff, 1) };
                        }
                        if elapsed_ms > pts_ms + 600 {
                            clock_anchor = Some((Instant::now(), pts_ms));
                        }
                    }
                }
                if stop.load(Relaxed) || seek_target_ms.load(Relaxed) >= 0 {
                    continue;
                }

                let npx = (fw as usize) * (fh as usize);
                let slice = unsafe { std::slice::from_raw_parts(ptr as *const u32, npx) };
                let frame = VideoFrame { w: fw as usize, h: fh as usize, px: Arc::new(slice.to_vec()) };
                fps_frames += 1;
                let dt = fps_start.elapsed().as_millis() as u32;
                let fps_x10 = if dt >= 600 {
                    let v = (fps_frames * 10_000) / dt.max(1);
                    fps_frames = 0;
                    fps_start = Instant::now();
                    Some(v)
                } else {
                    None
                };
                position_ms.store(pts_ms.max(0) as u32, Relaxed);
                {
                    let mut m = meta.lock().unwrap();
                    m.frame = Some(frame);
                    m.frame_seq = m.frame_seq.wrapping_add(1);
                    if let Some(v) = fps_x10 {
                        m.fps_x10 = v;
                    }
                }
                if preview_one_frame {
                    preview_one_frame = false;
                    clock_anchor = None;
                }
                continue;
            }

            if kind == 3 {
                if seek_floor_ms >= 0 && pts_ms + 120 >= seek_floor_ms {
                    seek_floor_ms = -1;
                    clock_anchor = Some((Instant::now(), pts_ms));
                }
                continue;
            }

            // EOF or interrupted network stream
            preview_one_frame = false;
            if let Some(err) = reader.last_err.take() {
                let mut m = meta.lock().unwrap();
                m.error = Some(format!("Network interrupted: {err}"));
                paused.store(true, Relaxed);
            } else {
                ended.store(true, Relaxed);
                paused.store(true, Relaxed);
                let mut m = meta.lock().unwrap();
                m.status = "Ended".into();
            }

            while !stop.load(Relaxed) {
                if seek_target_ms.load(Relaxed) >= 0 {
                    paused.store(false, Relaxed);
                    break;
                }
                if !paused.load(Relaxed) {
                    let cur = position_ms.load(Relaxed);
                    let target = if ended.swap(false, Relaxed) || (total_dur_ms > 2000 && cur + 2000 >= total_dur_ms) {
                        0
                    } else {
                        cur
                    };
                    seek_target_ms.store(target as i64, Relaxed);
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
        }

        drop(aud_tx);
        let _ = audio_thread.join();
        unsafe { ff_close(ff) };
        drop(reader);
    }
}

/// Low-latency Annex-B H.264 stream decoder for VioletGlass Canvas mode, backed by
/// statically linked ARM NEON `ff_h264_decoder` + `yuv420_to_bgra_scaled` on AArch64
/// VioletOS (`cfg(ladybird_video)`) and cleanly unavailable on host builds.
#[cfg(ladybird_video)]
pub struct H264StreamDecoder {
    raw: *mut std::ffi::c_void,
}

#[cfg(ladybird_video)]
unsafe impl Send for H264StreamDecoder {}

#[cfg(ladybird_video)]
mod h264_ffi {
    use std::ffi::{c_int, c_void};

    unsafe extern "C" {
        pub fn ff_h264_stream_open(max_w: c_int, max_h: c_int) -> *mut c_void;
        pub fn ff_h264_stream_reset(s: *mut c_void);
        pub fn ff_h264_stream_decode(
            s: *mut c_void,
            data: *const u8,
            len: c_int,
            out_ptr: *mut *const u8,
            out_w: *mut c_int,
            out_h: *mut c_int,
        ) -> c_int;
        pub fn ff_h264_stream_close(s: *mut c_void);
    }
}

#[cfg(ladybird_video)]
impl H264StreamDecoder {
    pub fn open(max_w: u32, max_h: u32) -> Option<Self> {
        let raw = unsafe { h264_ffi::ff_h264_stream_open(max_w as i32, max_h as i32) };
        if raw.is_null() {
            None
        } else {
            Some(Self { raw })
        }
    }

    pub fn reset(&mut self) {
        if !self.raw.is_null() {
            unsafe { h264_ffi::ff_h264_stream_reset(self.raw) };
        }
    }

    pub fn decode(&mut self, annex_b: &[u8]) -> Option<crate::image::DecodedImage> {
        if self.raw.is_null() || annex_b.is_empty() || annex_b.len() > (4 << 20) {
            return None;
        }
        let mut ptr: *const u8 = std::ptr::null();
        let mut w: std::ffi::c_int = 0;
        let mut h: std::ffi::c_int = 0;
        let rc = unsafe {
            h264_ffi::ff_h264_stream_decode(
                self.raw,
                annex_b.as_ptr(),
                annex_b.len() as std::ffi::c_int,
                &mut ptr,
                &mut w,
                &mut h,
            )
        };
        if rc != 1 || ptr.is_null() || w <= 0 || h <= 0 {
            return None;
        }
        let count = (w as usize).checked_mul(h as usize)?;
        if count > 4_000_000 {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr as *const u32, count) };
        Some(crate::image::DecodedImage {
            width: w as u32,
            height: h as u32,
            pixels: slice.to_vec(),
        })
    }
}

#[cfg(ladybird_video)]
impl Drop for H264StreamDecoder {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { h264_ffi::ff_h264_stream_close(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }
}

#[cfg(not(ladybird_video))]
pub struct H264StreamDecoder;

#[cfg(not(ladybird_video))]
impl H264StreamDecoder {
    pub fn open(_max_w: u32, _max_h: u32) -> Option<Self> {
        None
    }

    pub fn reset(&mut self) {}

    pub fn decode(&mut self, _annex_b: &[u8]) -> Option<crate::image::DecodedImage> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::range_io::{HttpRangeReader, RangeFetcher, AVSEEK_SIZE};
    use super::*;

    struct MemFetcher {
        data: Vec<u8>,
        fetches: usize,
    }

    impl RangeFetcher for MemFetcher {
        fn fetch(&mut self, start: u64, end_inclusive: u64) -> Result<(Vec<u8>, Option<u64>), String> {
            self.fetches += 1;
            let s = start as usize;
            let e = ((end_inclusive as usize) + 1).min(self.data.len());
            if s >= self.data.len() {
                return Ok((Vec::new(), Some(self.data.len() as u64)));
            }
            Ok((self.data[s..e].to_vec(), Some(self.data.len() as u64)))
        }
    }

    #[test]
    fn range_reader_caches_header_and_seeks_cleanly() {
        let payload: Vec<u8> = (0..(400 * 1024)).map(|i| (i % 251) as u8).collect();
        let stop = Arc::new(AtomicBool::new(false));
        let mut r = HttpRangeReader::new(MemFetcher { data: payload.clone(), fetches: 0 }, 0, stop).unwrap();
        assert_eq!(r.seek_pos(0, AVSEEK_SIZE), payload.len() as i64);

        let mut buf = [0u8; 64];
        assert_eq!(r.read_bytes(&mut buf), 64);
        assert_eq!(&buf[..], &payload[..64]);

        // Seek near end (triggers 1 more chunk fetch)
        let target = 350 * 1024;
        assert_eq!(r.seek_pos(target as i64, 0), target as i64);
        assert_eq!(r.read_bytes(&mut buf), 64);
        assert_eq!(&buf[..], &payload[target..target + 64]);

        // Seek back to header (served from pinned header cache!)
        assert_eq!(r.seek_pos(128, 0), 128);
        assert_eq!(r.read_bytes(&mut buf), 64);
        assert_eq!(&buf[..], &payload[128..192]);
    }

    #[test]
    fn portrait_and_landscape_blit_respect_clip_and_aspect() {
        let mut c = Canvas::new(100, 200);
        let frame = VideoFrame {
            w: 16,
            h: 9,
            px: Arc::new(vec![0xffff_0000; 16 * 9]),
        };
        blit_portrait(&mut c, &frame, Rect::new(0, 20, 100, 120));
        // Center pixel must be red, top letterbox bar black.
        assert_eq!(c.get(50, 70), 0xffff_0000);
        assert_eq!(c.get(50, 21), 0xff00_0000);

        let rot = blit_landscape(&mut c, &frame, Rect::new(0, 0, 100, 200));
        assert!(!rot.is_empty());
        assert_eq!(c.get(50, 100), 0xffff_0000);
    }
}
