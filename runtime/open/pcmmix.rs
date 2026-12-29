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
    let frames = ring.len() as u32;
    let frame_bytes = 2 * channels as usize;
    let room = room(*at, *written, played, frames) as usize * frame_bytes;
    let take = data.len().min(room.saturating_sub(pending.len()));
    if take == 0 {
        return 0;
    }
    pending.extend_from_slice(&data[..take]);
    let whole = pending.len() / frame_bytes;
    let mut k = position(*at, *written, played);
    for f in 0..whole {
        let b = f * frame_bytes;
        let l = i16::from_le_bytes([pending[b], pending[b + 1]]);
        let r = if channels == 2 { i16::from_le_bytes([pending[b + 2], pending[b + 3]]) } else { l };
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
}
