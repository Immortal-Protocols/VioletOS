//! Mixing open apps' PCM streams into the one ring Audio plays
//! (services/audio/process.rs `pump_stream`).
//!
//! Audio plays the ring in order and knows nothing of streams. Each
//! /dev/violet/audio stream therefore keeps its own position in the ring
//! (`at`, in frames, counted like the ring's `written` and `played`): its
//! frames are added into frames already queued by other streams and written
//! fresh past the end, which moves `written`. Two apps playing at once (music
//! and the agent's voice) are heard together, instead of taking turns in
//! pieces and, with the ring full of one of them, the other starting late.
//!
//! A stream that speaks may duck the others (AUDIO_IOC_DUCK, [`Ducks`]):
//! their frames are brought down along an envelope over ring positions, so
//! the music dips under a voice at the frame the voice begins, whoever
//! writes first.

/// How far ahead of Audio a stream joins frames already queued (20 ms at
/// 48 kHz): Audio copies frames from `played` on, so frames right there may
/// already be on their way to the speaker.
pub const LEAD: u32 = 960;

/// Where the stream's next frame goes. A new stream, or one that fell behind
/// what Audio has played, joins `LEAD` frames after `played`, or at the end of
/// the queue when less than that is queued.
pub fn position(at: Option<u32>, written: u32, played: u32) -> u32 {
    let queued = written.wrapping_sub(played);
    let join = if queued > LEAD { played.wrapping_add(LEAD) } else { written };
    let Some(at) = at else { return join };
    // Behind Audio (or about to be): it lost those frames; join afresh.
    if (at.wrapping_sub(played) as i32) < LEAD as i32 {
        return join;
    }
    // Never beyond the end of the queue.
    if at.wrapping_sub(played) > queued {
        return written;
    }
    at
}

/// Frames this stream may still queue in a ring of `frames`.
pub fn room(at: Option<u32>, written: u32, played: u32, frames: u32) -> u32 {
    let at = position(at, written, played);
    frames.saturating_sub(at.wrapping_sub(played))
}

/// How much the board can hold of what Audio took from the ring (services/audio, targets/*/audio.rs: 171 ms at most).
const BOARD: u32 = 8 * 1024 + LEAD;

/// Something of the stream at `at` is still to be heard: in the ring, or on its way to the speaker.
pub fn to_be_heard(at: Option<u32>, played: u32) -> bool {
    at.is_some_and(|at| (at.wrapping_sub(played) as i32) > -(BOARD as i32))
}

/// C1-smooth soft-limiting sample mix: bit-exact linear sum below 75% full scale,
/// smooth rational knee compression above 75% so overlapping Music + Agent voice
/// never flat-top hard-clips.
pub fn soft_mix(a: i16, b: i16) -> i16 {
    let sum = i32::from(a) + i32::from(b);
    let mag = sum.abs();
    const KNEE: i32 = 24_576;
    const HEAD: i32 = 32_767 - KNEE;
    if mag <= KNEE {
        return sum as i16;
    }
    let over = mag - KNEE;
    let shaped = KNEE + (HEAD * over) / (over + HEAD);
    if sum < 0 { -shaped as i16 } else { shaped as i16 }
}

/// Full level in the envelope's Q15: a sample times `ONE`, shifted down 15, is itself.
pub const ONE: u32 = 1 << 15;
/// An AUDIO_IOC_DUCK argument this high or higher lets the others back up.
pub const RELEASE: u32 = 32_767;
/// The others go down over 40 ms...
pub const DOWN: u32 = 1_920;
/// ...and back up over 250 ms.
pub const UP: u32 = 12_000;
/// A duck not asked for again ends after 30 s of sound, so an app that hangs cannot keep the music down.
pub const HOLD: u32 = 30 * 48_000;
/// How many streams may duck at once.
pub const DUCKERS: usize = 4;

/// `a` comes before `b` in the ring (positions wrap).
fn before(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

/// From `a` to `b` in `len` frames, `t` of them gone.
fn ramp(a: u32, b: u32, t: u32, len: u32) -> u32 {
    (a as i32 + (b as i32 - a as i32) * t as i32 / len as i32) as u32
}

/// `s` at `gain` (Q15, at most `ONE`).
fn scale(s: i16, gain: u32) -> i16 {
    ((i32::from(s) * gain as i32) >> 15) as i16
}

/// One stream's duck: from `start` at ring position `from` to `gain`, held,
/// and from `until` back up to `ONE`.
#[derive(Clone, Copy, Debug)]
struct Duck {
    stream: u32,
    from: u32,
    start: u32,
    gain: u32,
    until: u32,
}

impl Duck {
    /// The level at `k` as if it were never released.
    fn held(&self, k: u32) -> u32 {
        let t = k.wrapping_sub(self.from);
        if (t as i32) <= 0 {
            return self.start;
        }
        let len = if self.gain < self.start { DOWN } else { UP };
        if t >= len { self.gain } else { ramp(self.start, self.gain, t, len) }
    }
    /// The level at ring position `k`.
    fn level(&self, k: u32) -> u32 {
        let t = k.wrapping_sub(self.until);
        if (t as i32) <= 0 {
            return self.held(k);
        }
        if t >= UP { ONE } else { ramp(self.held(self.until), ONE, t, UP) }
    }
}

/// The streams that duck the others, by the stream's own number (the
/// runtime gives each audio descriptor one). A frame another stream writes
/// at ring position `k` is scaled by the lowest level any of them has there
/// ([`Ducks::gain`]); a ducker's own frames never are. No allocation: the
/// table is fixed and the write path only reads it.
#[derive(Clone, Copy, Debug)]
pub struct Ducks {
    held: [Option<Duck>; DUCKERS],
}

impl Default for Ducks {
    fn default() -> Ducks {
        Ducks::new()
    }
}

impl Ducks {
    pub const fn new() -> Ducks {
        Ducks { held: [None; DUCKERS] }
    }

    /// Nobody ducks: frames pass as they are.
    pub fn is_empty(&self) -> bool {
        self.held.iter().all(Option::is_none)
    }

    /// The level (Q15, `ONE` is full) for a frame of `stream` at ring position `k`.
    pub fn gain(&self, k: u32, stream: u32) -> u32 {
        self.held.iter().flatten().filter(|d| d.stream != stream).map(|d| d.level(k)).fold(ONE, u32::min)
    }

    /// The level at `k` for frames of every stream: what the ring holds there.
    fn all(&self, k: u32) -> u32 {
        self.held.iter().flatten().map(|d| d.level(k)).fold(ONE, u32::min)
    }

    /// Forget ducks that are over: back up at full level before what Audio plays.
    pub fn settle(&mut self, played: u32) {
        for slot in &mut self.held {
            if slot.is_some_and(|d| !before(played, d.until.wrapping_add(UP))) {
                *slot = None;
            }
        }
    }

    /// AUDIO_IOC_DUCK from `stream`, whose next frame goes at `at`: the others
    /// down to `gain` (Q15), or back up when `gain` is `RELEASE` or more. Going
    /// down begins where the stream's next frame goes, and what other streams
    /// already queued from there on is brought down in the ring at once;
    /// going up begins at the end of the queue, after what was written down.
    /// Asking again renews the 30 s. False when `DUCKERS` streams already duck.
    pub fn duck(&mut self, ring: &mut [[i16; 2]], written: u32, played: u32, stream: u32, at: Option<u32>, gain: u32) -> bool {
        self.settle(played);
        if gain >= RELEASE {
            self.release(stream, written);
            return true;
        }
        let mine = self.held.iter().position(|d| d.is_some_and(|d| d.stream == stream));
        let Some(index) = mine.or_else(|| self.held.iter().position(Option::is_none)) else { return false };
        let down_from = position(at, written, played);
        let old = self.held[index];
        let start_at = |k: u32| old.map_or(ONE, |d| d.level(k));
        let from = if gain < start_at(down_from) { down_from } else { written };
        let before_change = *self;
        self.held[index] = Some(Duck { stream, from, start: start_at(from), gain, until: written.wrapping_add(HOLD) });
        // Frames already queued past `from` belong to the other streams: bring them down too.
        // The ring holds their sum, so the whole sum is scaled by the change in the combined
        // level (`all`). That is exact for streams no duck exempts; with a second ducker, its
        // own queued voice (which its duck leaves at full) gets the music's factor, `all` after
        // over `all` before, rather than this duck's level: for at most the queue's length that
        // voice stays louder (less ducked) than it would be if written after this call.
        let frames = ring.len() as u32;
        let mut k = from;
        while before(k, written) {
            let (was, now) = (before_change.all(k), self.all(k));
            if now < was && was > 0 {
                let slot = &mut ring[(k % frames) as usize];
                let f = now * ONE / was;
                *slot = [scale(slot[0], f), scale(slot[1], f)];
            }
            k = k.wrapping_add(1);
        }
        true
    }

    /// `stream` lets the others back up from the end of the queue (`written`) on.
    pub fn release(&mut self, stream: u32, written: u32) {
        for d in self.held.iter_mut().flatten().filter(|d| d.stream == stream) {
            if before(written, d.until) {
                d.until = written;
            }
        }
    }

    /// Every duck ends (the route was lost).
    pub fn release_all(&mut self, written: u32) {
        for d in self.held.iter_mut().flatten() {
            if before(written, d.until) {
                d.until = written;
            }
        }
    }
}

/// Queue whole frames from `data` (after any partial frame left over in
/// `pending`) for a stream of `channels` (1 or 2). Returns the bytes taken,
/// which may be fewer than given when the stream's room runs out, and 0 when
/// it took nothing. `ring.len()` is the ring's size in frames.
pub fn write(
    ring: &mut [[i16; 2]],
    written: &mut u32,
    played: u32,
    at: &mut Option<u32>,
    channels: u32,
    pending: &mut alloc::vec::Vec<u8>,
    data: &[u8],
) -> usize {
    write_ducked(ring, written, played, at, channels, pending, data, &Ducks::new(), 0)
}

/// [`write`] for `stream`, its frames brought down where others duck it.
#[allow(clippy::too_many_arguments)]
pub fn write_ducked(
    ring: &mut [[i16; 2]],
    written: &mut u32,
    played: u32,
    at: &mut Option<u32>,
    channels: u32,
    pending: &mut alloc::vec::Vec<u8>,
    data: &[u8],
    ducks: &Ducks,
    stream: u32,
) -> usize {
    let frames = ring.len() as u32;
    let frame_bytes = 2 * channels as usize;
    let room = room(*at, *written, played, frames) as usize * frame_bytes;
    let take = data.len().min(room.saturating_sub(pending.len()));
    if take == 0 {
        return 0;
    }
    pending.extend_from_slice(&data[..take]);
    let whole = pending.len() / frame_bytes;
    let ducked = !ducks.is_empty();
    let mut k = position(*at, *written, played);
    for f in 0..whole {
        let b = f * frame_bytes;
        let mut l = i16::from_le_bytes([pending[b], pending[b + 1]]);
        let mut r = if channels == 2 { i16::from_le_bytes([pending[b + 2], pending[b + 3]]) } else { l };
        if ducked {
            let g = ducks.gain(k, stream);
            if g < ONE {
                (l, r) = (scale(l, g), scale(r, g));
            }
        }
        let slot = &mut ring[(k % frames) as usize];
        if k == *written {
            *slot = [l, r];
            *written = written.wrapping_add(1);
        } else {
            *slot = [soft_mix(slot[0], l), soft_mix(slot[1], r)];
        }
        k = k.wrapping_add(1);
    }
    *at = Some(k);
    pending.drain(..whole * frame_bytes);
    take
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn soft_mix_is_linear_below_knee_and_smooth_above() {
        assert_eq!(soft_mix(10_000, 10_000), 20_000);
        assert_eq!(soft_mix(-12_000, -12_000), -24_000);
        // Full-scale + full-scale stays cleanly below 32767 without flat-top clipping.
        let hi = soft_mix(32_767, 32_767);
        assert!(hi > 30_000 && hi < 32_767, "hi={hi}");
        assert_eq!(soft_mix(-32_767, -32_767), -hi);
        // Strictly monotonic through and past the knee.
        let a = soft_mix(24_576, 0);
        let b = soft_mix(24_576, 2_000);
        let c = soft_mix(24_576, 8_000);
        let d = soft_mix(32_767, 32_767);
        assert!(a < b && b < c && c < d, "{a} < {b} < {c} < {d}");
    }

    const QUARTER: u32 = 8_192;

    /// A ring of `frames` with Audio at `start`, and a stream writing to it.
    struct Mix {
        ring: Vec<[i16; 2]>,
        written: u32,
        played: u32,
        ducks: Ducks,
    }

    struct Stream {
        id: u32,
        at: Option<u32>,
        pending: Vec<u8>,
    }

    impl Mix {
        fn new(frames: usize, start: u32) -> Mix {
            Mix { ring: alloc::vec![[0; 2]; frames], written: start, played: start, ducks: Ducks::new() }
        }
        /// `n` mono frames of `v` from `s`; the frames taken.
        fn write(&mut self, s: &mut Stream, v: i16, n: usize) -> usize {
            let data: Vec<u8> = (0..n).flat_map(|_| v.to_le_bytes()).collect();
            write_ducked(&mut self.ring, &mut self.written, self.played, &mut s.at, 1, &mut s.pending, &data, &self.ducks, s.id) / 2
        }
        fn duck(&mut self, s: &Stream, gain: u32) -> bool {
            self.ducks.duck(&mut self.ring, self.written, self.played, s.id, s.at, gain)
        }
        fn at(&self, k: u32) -> i16 {
            self.ring[(k % self.ring.len() as u32) as usize][0]
        }
        /// Audio plays everything queued.
        fn play(&mut self) {
            self.played = self.written;
            self.ducks.settle(self.played);
        }
    }

    fn stream(id: u32) -> Stream {
        Stream { id, at: None, pending: Vec::new() }
    }

    #[test]
    fn the_others_ramp_down_over_40_ms_and_hold() {
        let mut mix = Mix::new(16_384, 0);
        let (mut music, coach) = (stream(1), stream(2));
        assert!(mix.duck(&coach, QUARTER));
        // Nothing was queued: the duck begins at the end of the queue, position 0.
        assert_eq!(mix.write(&mut music, 16_000, 4_000), 4_000);
        assert_eq!(mix.at(0), 16_000);
        assert_eq!(mix.at(DOWN / 2), 10_000, "halfway down");
        assert_eq!(mix.at(DOWN), 4_000);
        assert_eq!(mix.at(3_999), 4_000, "held at a quarter");
        // Monotonic on the way down.
        assert!((1..DOWN).all(|k| mix.at(k) <= mix.at(k - 1)));
    }

    #[test]
    fn the_ducking_streams_own_frames_are_never_scaled() {
        let mut mix = Mix::new(16_384, 0);
        let (mut music, mut coach) = (stream(1), stream(2));
        assert!(mix.duck(&coach, 0));
        assert_eq!(mix.write(&mut coach, 5_000, 3_000), 3_000);
        assert!((0..3_000).all(|k| mix.at(k) == 5_000), "the voice at full level");
        // Music mixed into the voice is silenced after the ramp, the voice is not.
        // (It joins 20 ms ahead of Audio, halfway down the ramp.)
        mix.write(&mut music, 1_000, 3_000);
        assert_eq!(mix.at(LEAD), 5_500);
        assert_eq!(mix.at(2_500), 5_000);
    }

    #[test]
    fn what_was_queued_is_brought_down_from_where_the_voice_begins() {
        let mut mix = Mix::new(16_384, 0);
        let (mut music, coach) = (stream(1), stream(2));
        mix.write(&mut music, 16_000, 16_384);
        mix.played = 4_000;
        assert!(mix.duck(&coach, QUARTER));
        let from = 4_000 + LEAD;
        assert_eq!(mix.at(from - 1), 16_000, "what may be on its way to the speaker is left alone");
        assert_eq!(mix.at(from), 16_000);
        assert_eq!(mix.at(from + DOWN / 2), 10_000);
        assert_eq!(mix.at(from + DOWN), 4_000);
        assert_eq!(mix.at(16_383), 4_000);
        // Music keeps writing past the end, still down.
        mix.play();
        mix.write(&mut music, 16_000, 100);
        assert_eq!(mix.at(16_384 + 50), 4_000);
    }

    #[test]
    fn released_the_others_come_back_up_over_250_ms_from_the_end_of_the_queue() {
        let mut mix = Mix::new(16_384, 0);
        let (mut music, coach) = (stream(1), stream(2));
        assert!(mix.duck(&coach, QUARTER));
        mix.write(&mut music, 16_000, 8_000);
        mix.played = 2_000;
        assert!(mix.duck(&coach, RELEASE));
        assert_eq!(mix.at(7_999), 4_000, "what was written down stays down");
        mix.play();
        assert_eq!(mix.write(&mut music, 16_000, (UP + 100) as usize), (UP + 100) as usize);
        assert_eq!(mix.at(8_000), 4_000);
        assert_eq!(mix.at(8_000 + UP / 2), 10_000, "halfway up");
        assert_eq!(mix.at(8_000 + UP), 16_000);
        assert!((8_001..8_000 + UP).all(|k| mix.at(k) >= mix.at(k - 1)), "monotonic on the way up");
        mix.play();
        assert!(mix.ducks.is_empty(), "forgotten once played");
    }

    #[test]
    fn with_two_duckers_the_lowest_wins_and_each_ducks_the_other() {
        let mut mix = Mix::new(16_384, 0);
        let (mut music, mut coach, mut agent) = (stream(1), stream(2), stream(3));
        assert!(mix.duck(&coach, QUARTER));
        assert!(mix.duck(&agent, QUARTER / 2));
        mix.write(&mut music, 16_000, 4_000);
        assert_eq!(mix.at(3_000), 2_000, "an eighth: the lower of the two");
        mix.play();
        let from = mix.written;
        mix.write(&mut coach, 8_000, 3_000);
        mix.write(&mut agent, 0, 3_000);
        assert_eq!(mix.at(from + 2_500), 1_000, "the coach under the agent's duck");
        // The agent lets go: the coach's own duck still holds the music down.
        mix.play();
        assert!(mix.duck(&agent, RELEASE));
        let end = mix.written;
        mix.write(&mut music, 16_000, (UP + 1_000) as usize);
        assert_eq!(mix.at(end + UP + 500), 4_000);
    }

    #[test]
    fn positions_wrap_around_u32() {
        let start = u32::MAX - 1_000;
        let mut mix = Mix::new(16_384, start);
        let (mut music, coach) = (stream(1), stream(2));
        assert!(mix.duck(&coach, QUARTER));
        mix.write(&mut music, 16_000, 4_000);
        assert_eq!(mix.at(start), 16_000);
        assert_eq!(mix.at(start.wrapping_add(DOWN / 2)), 10_000);
        assert_eq!(mix.at(start.wrapping_add(3_000)), 4_000, "past zero");
        mix.play();
        assert!(mix.duck(&coach, RELEASE));
        let end = mix.written;
        mix.write(&mut music, 16_000, (UP + 10) as usize);
        assert_eq!(mix.at(end.wrapping_add(UP / 2)), 10_000);
        mix.play();
        assert!(mix.ducks.is_empty());
    }

    #[test]
    fn a_duck_not_renewed_ends_after_30_s_of_sound() {
        let mut mix = Mix::new(16_384, 0);
        let (mut music, coach) = (stream(1), stream(2));
        assert!(mix.duck(&coach, QUARTER));
        let mut heard = Vec::new();
        while mix.written < HOLD + UP + 4_800 {
            mix.write(&mut music, 16_000, 4_800);
            heard.push((mix.played, mix.at(mix.played)));
            heard.push((mix.written - 1, mix.at(mix.written - 1)));
            mix.play();
        }
        assert!(heard.iter().filter(|(k, _)| (DOWN..HOLD).contains(k)).all(|(_, v)| *v == 4_000));
        assert!(heard.iter().filter(|(k, _)| *k >= HOLD + UP).all(|(_, v)| *v == 16_000));
        assert!(mix.ducks.is_empty());
    }

    #[test]
    fn asking_again_moves_the_level_without_a_step() {
        let mut mix = Mix::new(16_384, 0);
        let (mut music, coach) = (stream(1), stream(2));
        assert!(mix.duck(&coach, QUARTER));
        mix.write(&mut music, 16_000, 4_000);
        // Deeper: from where the coach's next frame goes, retroactively.
        mix.played = 1_000;
        assert!(mix.duck(&coach, 0));
        assert_eq!(mix.at(1_000 + LEAD - 1), 4_000);
        assert_eq!(mix.at(1_000 + LEAD + DOWN), 0);
        // Higher again: from the end of the queue up.
        mix.play();
        assert!(mix.duck(&coach, QUARTER));
        mix.write(&mut music, 16_000, (UP + 100) as usize);
        assert_eq!(mix.at(4_000), 0);
        assert_eq!(mix.at(4_000 + UP / 2), 2_000);
        assert_eq!(mix.at(4_000 + UP + 50), 4_000);
    }

    #[test]
    fn only_so_many_streams_may_duck() {
        let mut mix = Mix::new(16_384, 0);
        for id in 0..DUCKERS as u32 {
            assert!(mix.duck(&stream(id + 10), QUARTER));
        }
        assert!(!mix.duck(&stream(99), QUARTER));
        assert!(mix.duck(&stream(10), QUARTER / 2), "one already ducking may ask again");
        mix.ducks.release_all(mix.written);
        mix.written += UP;
        mix.play();
        assert!(mix.duck(&stream(99), QUARTER));
    }

    #[test]
    fn without_a_duck_frames_pass_unchanged() {
        let mut ring = alloc::vec![[0i16; 2]; 64];
        let (mut written, mut at, mut pending) = (0, None, Vec::new());
        let data: Vec<u8> = [i16::MIN, i16::MAX].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(write(&mut ring, &mut written, 0, &mut at, 2, &mut pending, &data), 4);
        assert_eq!(ring[0], [i16::MIN, i16::MAX]);
    }
}
