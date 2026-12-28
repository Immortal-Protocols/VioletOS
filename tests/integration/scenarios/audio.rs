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

use crate::btservice::btremote::{media::{Relay, wireless::{self, Link}}, proto as bt};

fn wireless_phone() -> (Vec<u32>, Relay, Link) {
    // The same 29-page allocation and producer/consumer as the supervisor.
    let mut pages = vec![0u32; 29 * 1024];
    let link = unsafe { Link::new(pages.as_mut_ptr()) };
    let mut relay = Relay::new();
    relay.link = Some(link);
    link.publish(8, 2920);
    (pages, relay, link)
}

#[test]
fn audio_takes_only_selected_stereo_at_clock_rate_and_respects_backpressure() {
    let (_pages, mut relay, link) = wireless_phone();
    let tick = || bt::request(bt::TICK, 0, 0, 0);
    let mut window = [0u8; 4096];
    assert_eq!(relay.offer(tick(), 1_000_000, &mut window).arg, 0);
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    relay.dispatch(|_, _| {});
    let initial = relay.offer(tick(), 2_000_000, &mut window);
    assert_eq!(initial.key, 9, "publish the default volume once");
    assert_eq!(bt::word(&initial, 0), 2920);
    assert_eq!(initial.arg, 0, "no reads until Audio stops hardware");
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    link.acknowledge(link.requested());
    let mut sample = 0i16;
    assert_eq!(link.write(5000, || { sample += 1; [sample, -sample] }), wireless::FRAMES);
    assert_eq!(link.write(1, || panic!("ring is full")), 0);
    let frame = |bytes: &[u8]| [i16::from_le_bytes([bytes[0], bytes[1]]), i16::from_le_bytes([bytes[2], bytes[3]])];
    let a = relay.offer(tick(), 12_000_000, &mut window);
    assert_eq!((a.key, a.arg), (0, 480 * 4));
    assert_eq!(frame(&window), [1, -1]);
    assert_eq!(frame(&window[479 * 4..]), [480, -480]);
    relay.answer(bt::AUDIO_ACTIVE, 80, 0);
    assert_eq!(link.queued(), wireless::FRAMES - 80);
    assert_eq!(link.write(81, || [100, -100]), 80, "only accepted frames retire");
    let b = relay.offer(tick(), 22_000_000, &mut window);
    assert_eq!(b.arg, 880 * 4, "unaccepted tail plus 10 ms");
    assert_eq!(frame(&window), [81, -81]);
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    let c = relay.offer(tick(), 1_000_000_000, &mut window);
    assert_eq!(c.arg, bt::AUDIO_FRAMES * 4, "bounded catch-up");
    assert_eq!(frame(&window), [81, -81]);
}

/// AUDIO_IOC_DROP over Bluetooth: Audio says up to where nothing is to be heard any more, whatever the reader does with the frames it has offered just then, and what comes next goes right behind it.
#[test]
fn what_was_queued_for_the_headset_is_not_sent_once_it_was_dropped() {
    let (_pages, mut relay, link) = wireless_phone();
    let tick = || bt::request(bt::TICK, 0, 0, 0);
    let first = |window: &[u8]| i16::from_le_bytes([window[0], window[1]]);
    let mut window = [0u8; 4096];
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    relay.dispatch(|_, _| {});
    link.acknowledge(link.requested());
    let mut now = 10_000_000;
    relay.offer(tick(), now, &mut window);
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    // (often enough for the counters to have gone round what a drop of long ago named)
    for round in 0..12i16 {
        assert_eq!(link.write(3000, || [700, 700]), 3000);
        now += 10_000_000;
        assert!(relay.offer(tick(), now, &mut window).arg >= 480 * 4 && first(&window) == 700);
        // it is dropped while some hundred of them are on their way to the service, of which that takes some
        link.drop_queued();
        assert_eq!(link.write(480, || [round, round]), 480, "there is room for the new ones");
        relay.answer(bt::AUDIO_ACTIVE, 40 * round as u32, 0);
        now += 10_000_000;
        assert_eq!((relay.offer(tick(), now, &mut window).arg, first(&window)), (480 * 4, round), "only the new ones");
        assert!(window[..480 * 4].chunks_exact(2).all(|b| i16::from_le_bytes([b[0], b[1]]) == round));
        relay.answer(bt::AUDIO_ACTIVE, 480, 0);
        assert_eq!(link.queued(), 0);
        // nothing more is lost of what comes after them
        for _ in 0..4 {
            assert_eq!(link.write(480, || [5, 5]), 480);
            now += 10_000_000;
            assert_eq!(relay.offer(tick(), now, &mut window).arg, 480 * 4);
            relay.answer(bt::AUDIO_ACTIVE, 480, 0);
        }
    }
    // dropped just before the output changes: the queue begins anew, and is not longer than it is
    link.write(960, || [9, 9]);
    link.drop_queued();
    relay.answer(bt::AUDIO_LOCAL, 0, 0);
    relay.dispatch(|_, _| {});
    link.acknowledge(link.requested());
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    relay.dispatch(|_, _| {});
    link.acknowledge(link.requested());
    assert_eq!((link.queued(), link.write(480, || [6, 6])), (0, 480));
    now += 40_000_000;
    assert_eq!((relay.offer(tick(), now, &mut window).arg, first(&window)), (480 * 4, 6));
}

/// Each number an application says or hears has one meaning, and so has each word of the page Audio and the Open Runtime share. (Two branches had taken the same ones by 28 December 2026: the
/// next ioctl, event, flag and words. Nothing that is compiled finds that.)
#[test]
fn no_number_is_given_twice() {
    let consts = |src: &str, kind: &str, is: &dyn Fn(&str, &str) -> bool| -> Vec<(String, String)> {
        let of = |l: &str| {
            let (name, rest) = l.trim().strip_prefix("pub ").unwrap_or(l.trim()).strip_prefix("const ")?.split_once(": ")?;
            let value = rest.strip_prefix(kind)?.strip_prefix(" = ")?.split(';').next()?;
            is(name, value).then(|| (name.to_string(), value.to_string()))
        };
        src.lines().filter_map(of).collect()
    };
    let abi = include_str!("../../../runtime/open/abi.rs");
    let protocol = include_str!("../../../runtime/protocol.rs");
    let small = |_: &str, v: &str| v.parse::<u32>().is_ok_and(|v| v < 64);
    let mut words = consts(include_str!("../../../services/audio/wireless.rs"), "usize", &small);
    words.extend(consts(include_str!("../../../services/audio/process.rs"), "usize", &|n, v| small(n, v) && (n.starts_with("DROP") || n.starts_with("CAPTURE"))));
    for (what, all, least) in [
        ("events", consts(abi, "u16", &|n, _| n.starts_with("EVENT_")), 15),
        ("ioctls", consts(abi, "u32", &|n, _| n.contains("_IOC_")), 6),
        ("the volume's flags", consts(protocol, "u32", &|n, v| n.starts_with("AUDIO_") && v.starts_with("1 << ")), 9),
        ("the band's bits", consts(protocol, "u32", &|n, v| n.starts_with("BAND_") && v.starts_with("1 << ")), 5),
        ("Display's calls", consts(protocol, "u32", &|n, v| n.starts_with("SCREEN_") && v.starts_with("0x5c")), 15),
        ("words of the PCM page", words, 13),
    ] {
        assert!(all.len() >= least, "{what}: {all:?}");
        for (n, a) in all.iter().enumerate() {
            assert!(all[..n].iter().all(|b| b.1 != a.1), "{what}: {} is {}, and so is another one", a.0, a.1);
        }
    }
}

#[test]
fn disconnect_interrupts_before_local_playback_and_fast_rejoin_cannot_resurrect_private_samples() {
    let (_pages, mut relay, link) = wireless_phone();
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    relay.dispatch(|_, _| {});
    let old = link.requested();
    link.acknowledge(old);
    link.write(48, || [900, -900]);
    let mut paused = 0;
    relay.answer(0, 0, 0x44);
    relay.dispatch(|code, value| {
        if code == 0 {
            assert_eq!(link.requested(), old, "no fallback before interruption");
            paused = value;
        }
        assert_ne!(code, 0x44, "no stale play on loss");
    });
    assert_eq!(paused, old);
    let discard = link.requested();
    assert_eq!(discard & 3, wireless::DISCARD);
    relay.answer(bt::AUDIO_ACTIVE, 0, 0);
    relay.dispatch(|_, _| {});
    assert_eq!(link.requested(), discard);
    assert_eq!(link.copy(&mut [0; 400], 48), 0);
    link.acknowledge(discard);
    relay.dispatch(|_, _| {});
    assert_ne!(link.requested(), old);
    link.acknowledge(link.requested());
    assert_eq!(link.queued(), 0);
    relay.answer(bt::AUDIO_LOCAL, 0, 0);
    relay.dispatch(|code, _| assert_ne!(code, 0, "deliberate local selection is not link loss"));
    assert_eq!(link.requested() & 3, wireless::LOCAL);
}

#[test]
fn headset_transport_and_volume_follow_the_active_sink_without_feedback() {
    let (_pages, mut relay, link) = wireless_phone();
    let flags = bt::AUDIO_ACTIVE | bt::AUDIO_ABSOLUTE;
    let mut events = Vec::new();
    for op in [0x44, 0x46, 0x4b, 0x4c] {
        relay.answer(flags, 0, op);
        relay.dispatch(|code, _| if code >= 0x40 { events.push(code) });
        relay.dispatch(|code, _| assert!(code < 0x40, "one event per press"));
    }
    assert_eq!(events, [0x44, 0x46, 0x4b, 0x4c]);
    let offer = |r: &mut Relay| r.offer(bt::request(bt::TICK, 0, 0, 0), 0, &mut []).key;
    assert_eq!(offer(&mut relay), 9);
    relay.answer(flags, 0, 0x80 | 100);
    relay.dispatch(|_, _| {});
    assert_eq!(link.remote() & 15, 12);
    link.publish(12, 11626);
    assert_eq!(offer(&mut relay), 0, "do not echo quantized absolute volume");
    relay.answer(flags, 0, 0x42);
    relay.dispatch(|_, _| {});
    assert_eq!(link.remote() & 15, 11);
    link.publish(11, 8231);
    assert_eq!(offer(&mut relay), 12);
    for level in 0..=15 {
        assert_eq!(bt::from_remote(bt::to_remote(level)), level);
    }
    assert_eq!((bt::to_remote(0), bt::to_remote(15)), (0, 127));
}
