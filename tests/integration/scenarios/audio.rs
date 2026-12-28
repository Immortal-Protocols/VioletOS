#[path = "../../../targets/moto-g-play-2024/speaker_tone.rs"]
mod speaker_tone;

#[test]
fn fogona_trial_tone_starts_and_ends_silently_and_matches_the_feedback_frequency() {
    let samples: Vec<i16> = (0..speaker_tone::FRAMES).map(speaker_tone::sample).collect();
    assert_eq!(samples.first(), Some(&0));
    assert_eq!(samples.last(), Some(&0));
    assert_eq!(samples.iter().map(|v| v.unsigned_abs()).max(), Some(1536));
    let steady = &samples[256..256 + 4800];
    let cycles = steady.windows(2).filter(|pair| pair[0] <= 0 && pair[1] > 0).count();
    assert_eq!(cycles, 75); // 100 ms at 48 kHz
}

#[path = "../../../runtime/open/pcmmix.rs"]
mod pcmmix;

/// The ring Audio plays and a stream writing to it, as the Open Runtime keeps them.
struct Ring {
    frames: Vec<[i16; 2]>,
    written: u32,
    played: u32,
}

struct Stream {
    channels: u32,
    pending: Vec<u8>,
    at: Option<u32>,
}

impl Ring {
    fn new(frames: usize) -> Ring {
        Ring { frames: vec![[0; 2]; frames], written: 0, played: 0 }
    }
    fn write(&mut self, s: &mut Stream, samples: &[i16]) -> usize {
        let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
        pcmmix::write(&mut self.frames, &mut self.written, self.played, &mut s.at, s.channels, &mut s.pending, &bytes)
    }
    /// Audio plays `n` frames.
    fn play(&mut self, n: u32) -> Vec<[i16; 2]> {
        let len = self.frames.len() as u32;
        let out = (0..n.min(self.written - self.played)).map(|k| self.frames[((self.played + k) % len) as usize]).collect();
        self.played += n.min(self.written - self.played);
        out
    }
}

fn stream(channels: u32) -> Stream {
    Stream { channels, pending: Vec::new(), at: None }
}

#[test]
fn a_voice_over_music_is_mixed_into_it_rather_than_queued_after_it() {
    let mut ring = Ring::new(16384);
    let (mut music, mut voice) = (stream(2), stream(1));
    // Music fills the whole ring (it writes as fast as Audio takes frames).
    let tune: Vec<i16> = (0..16384 * 2).map(|k| if k % 2 == 0 { 1000 } else { -1000 }).collect();
    assert_eq!(ring.write(&mut music, &tune), tune.len() * 2);
    assert_eq!(ring.write(&mut music, &[5, 5]), 0, "the ring is full for music");
    ring.play(4800);
    // The agent starts talking: its mono samples join 20 ms after what Audio
    // has played, not after the 240 ms of music still queued.
    let words = vec![300i16; 1920];
    assert_eq!(ring.write(&mut voice, &words), words.len() * 2);
    assert_eq!(ring.written, 16384, "the voice took no frames of its own");
    // Its next chunk follows on without a gap.
    assert_eq!(ring.write(&mut voice, &words), words.len() * 2);
    assert_eq!(voice.at, Some(4800 + 960 + 2 * 1920));
    let heard = ring.play(960 + 2 * 1920 + 10);
    assert!(heard[..960].iter().all(|f| *f == [1000, -1000]), "music alone until the voice joins");
    assert!(heard[960..960 + 2 * 1920].iter().all(|f| *f == [1300, -700]), "music and voice together");
    assert!(heard[960 + 2 * 1920..].iter().all(|f| *f == [1000, -1000]), "music alone after it");
    // Music keeps appending where it left off.
    assert_eq!(music.at, Some(16384));
    assert_eq!(ring.write(&mut music, &[2000; 2 * 4000]), 16000);
    assert_eq!(ring.written, 16384 + 4000);
}

#[test]
fn a_voice_alone_plays_in_order_and_music_joining_it_is_mixed_in() {
    let mut ring = Ring::new(16384);
    let (mut voice, mut music) = (stream(1), stream(2));
    // Alone, a stream simply appends.
    assert_eq!(ring.write(&mut voice, &[100; 4800]), 9600);
    assert_eq!(ring.write(&mut voice, &[200; 4800]), 9600);
    assert_eq!(ring.written, 9600);
    ring.play(2000);
    // Music started while the voice plays joins it 20 ms ahead of Audio and
    // runs on past its end.
    assert_eq!(ring.write(&mut music, &[10; 2 * 10000]), 40000);
    assert_eq!(ring.written, 2000 + 960 + 10000);
    let heard = ring.play(20000);
    assert!(heard[..960].iter().all(|f| *f == [100, 100]));
    assert!(heard[960..2800].iter().all(|f| *f == [110, 110]));
    assert!(heard[2800..7600].iter().all(|f| *f == [210, 210]));
    assert!(heard[7600..].iter().all(|f| *f == [10, 10]));
}

/// AUDIO_IOC_DROP as the runtime (device.rs `audio_drop`) and Audio (process.rs `drop_queued`) do it: nothing that was queued is
/// played, and what is written next begins behind it, whether Audio has looked by then or not.
#[test]
fn what_a_stopped_voice_had_queued_is_not_played() {
    for audio_first in [true, false] {
        let mut ring = Ring::new(16384);
        let mut voice = stream(1);
        assert_eq!(ring.write(&mut voice, &[700; 6720]), 13440);
        ring.play(1000);
        assert!(pcmmix::to_be_heard(voice.at, ring.played));
        let to = ring.written;
        voice.at = Some(to);
        if audio_first {
            ring.played = to;
        }
        assert_eq!(ring.write(&mut voice, &[90; 480]), 960);
        ring.played = to;
        assert_eq!(ring.play(9600), vec![[90, 90]; 480], "only the new words are heard ({audio_first})");
    }
    // one that ended long ago has nothing to drop: who else plays goes on
    let mut ring = Ring::new(16384);
    let (mut voice, mut music) = (stream(1), stream(2));
    ring.write(&mut voice, &[1; 480]);
    ring.play(480);
    ring.write(&mut music, &[10; 2 * 12000]);
    ring.play(9600);
    assert!(!pcmmix::to_be_heard(voice.at, ring.played) && !pcmmix::to_be_heard(None, ring.played));
    assert!(pcmmix::to_be_heard(music.at, ring.played));
}

#[test]
fn a_stream_that_fell_behind_rejoins_ahead_of_audio_and_loud_sums_saturate() {
    let mut ring = Ring::new(16384);
    let (mut a, mut b) = (stream(1), stream(1));
    assert_eq!(ring.write(&mut a, &[30000; 100]), 200);
    ring.play(100);
    // `a` ran dry; Audio played everything. With nothing queued it appends.
    assert_eq!(ring.write(&mut b, &[30000; 5000]), 10000);
    assert_eq!(ring.write(&mut a, &[30000; 100]), 200);
    let mixed = pcmmix::soft_mix(30000, 30000);
    assert!(mixed > 30000 && mixed <= i16::MAX, "soft-limited above knee without wrapping");
    assert_eq!(ring.frames[(100 + 960) as usize], [mixed, mixed], "summed, soft-limited, not wrapped");
    assert_eq!(a.at, Some(100 + 960 + 100));
    // Audio dropped the queue (no output): both rejoin at its new place.
    ring.played = ring.written;
    assert_eq!(pcmmix::position(a.at, ring.written, ring.played), ring.written);
    assert_eq!(pcmmix::room(a.at, ring.written, ring.played, 16384), 16384);
}
