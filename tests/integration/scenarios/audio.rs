#[path = "../../../services/audio/keys.rs"]
mod volume_keys;

#[test]
fn local_routes_survive_unplug_and_restart_independently() {
    use crate::{open::sysui::AUDIO_ROUTE_FILE, protocol::AudioRoute, world::*};
    // The same four-pole headset is plugged in for all of these.
    for (input, output, wired_mic, wired_out) in [
        (0, 0, false, true), // Auto still uses the phone mic with headphones.
        (1, 1, false, false),
        (1, 2, false, true),
        (2, 1, true, false),
        (2, 2, true, true),
    ] {
        let route = AudioRoute { input, output };
        assert_eq!(AudioRoute::from_wire(route.wire()), Some(route));
        assert_eq!(route.headset_mic(true), wired_mic);
        assert_eq!(route.headphones(true), wired_out);
        assert!(!route.headset_mic(false)); // Unplug, or headphones without a mic.
        assert!(!route.headphones(false));
    }
    // A lapel mic to the speaker. The jack can be empty when the phone starts.
    let mut phone = World::boot(Image::new());
    let saved = AudioRoute { input: 2, output: 1 };
    assert!(phone.rt.fs.replace(AUDIO_ROUTE_FILE, &saved.bytes(), 0));
    let phone = phone.reboot();
    let restored = phone.rt.fs.with(AUDIO_ROUTE_FILE, AudioRoute::decode).flatten().unwrap();
    assert_eq!(saved, restored);
    assert!(!restored.headset_mic(false));
    assert!(restored.headset_mic(true) && !restored.headphones(true));
    for bad in [&[][..], &[1], &[1, 3], &[255, 0], &[0, 1, 2]] {
        assert!(AudioRoute::decode(bad).is_none());
    }
    assert!(AudioRoute::from_wire(0x1_0000).is_none());
}

#[test]
fn audio_routes_are_public_to_read_but_only_settings_in_front_can_choose() {
    use crate::world::*;
    let mut phone = World::boot(Image::new().app("player", "caps: audio-out mic\n"));
    let choose = "audio-route 1 2";
    let player = phone.open_app("player");
    assert!(phone.rt.ui_may_line(player, "audio").is_ok());
    assert!(phone.rt.ui_may_line(player, choose).is_err());
    let settings = phone.open_app("settings");
    assert!(phone.rt.ui_may_line(settings, choose).is_ok());
    assert!(phone.rt.ui_may_line(player, "audio").is_ok());
    phone.front(None);
    assert!(phone.rt.ui_may_line(settings, choose).is_err());
    phone.front(Some(settings));
    assert_eq!(phone.app(settings).sys("passcode set"), "ok");
    phone.settle();
    assert!(phone.rt.ui_may_line(settings, choose).is_err());
}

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

/// The Open Runtime's mix with AUDIO_IOC_DUCK (device.rs `audio_duck`, `audio_write`): the ring, the ducks, and Audio playing it.
struct Mixer {
    ring: Ring,
    ducks: pcmmix::Ducks,
}

/// An open /dev/violet/audio descriptor: dropping it is its last close, which ends its duck (device.rs `AudioStream`).
struct Descriptor<'a> {
    mix: &'a std::cell::RefCell<Mixer>,
    id: u32,
    s: Stream,
}

impl Descriptor<'_> {
    fn write(&mut self, samples: &[i16]) -> usize {
        let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut m = self.mix.borrow_mut();
        let Mixer { ring, ducks } = &mut *m;
        ducks.settle(ring.played);
        pcmmix::write_ducked(&mut ring.frames, &mut ring.written, ring.played, &mut self.s.at, self.s.channels, &mut self.s.pending, &bytes, ducks, self.id)
    }
    fn duck(&self, gain: u32) -> bool {
        let mut m = self.mix.borrow_mut();
        let Mixer { ring, ducks } = &mut *m;
        ducks.duck(&mut ring.frames, ring.written, ring.played, self.id, self.s.at, gain)
    }
}

impl Drop for Descriptor<'_> {
    fn drop(&mut self) {
        let mut m = self.mix.borrow_mut();
        let written = m.ring.written;
        m.ducks.release(self.id, written);
    }
}

/// Music plays on while another app's voice (a workout coach) speaks: the music under the voice
/// is a quarter as loud from where the voice begins (also what was already
/// queued), the voice is not touched, and when the coach's descriptor closes
/// the music comes back to full level and the duck is forgotten.
#[test]
fn music_dips_under_a_ducking_voice_and_comes_back_when_its_descriptor_closes() {
    let mix = std::cell::RefCell::new(Mixer { ring: Ring::new(16384), ducks: pcmmix::Ducks::new() });
    let mut music = Descriptor { mix: &mix, id: 1, s: stream(2) };
    let tune = vec![8000i16; 2 * 16384];
    assert_eq!(music.write(&tune), tune.len() * 2, "music fills the ring");
    let mut heard = mix.borrow_mut().ring.play(4800);
    {
        let mut coach = Descriptor { mix: &mix, id: 2, s: stream(1) };
        assert!(coach.duck(8192), "the coach ducks the others to a quarter");
        let words = vec![3000i16; 4800];
        assert_eq!(coach.write(&words), words.len() * 2);
        // Audio plays on, music keeps the ring full.
        for _ in 0..8 {
            heard.extend(mix.borrow_mut().ring.play(4800));
            let room = { let m = mix.borrow(); pcmmix::room(music.s.at, m.ring.written, m.ring.played, 16384) };
            music.write(&vec![8000i16; 2 * room as usize]);
        }
        assert!(coach.duck(32767) && coach.duck(8192), "it may let go and duck again");
    }
    // The coach closed; music writes on and plays.
    for _ in 0..12 {
        heard.extend(mix.borrow_mut().ring.play(4800));
        let room = { let m = mix.borrow(); pcmmix::room(music.s.at, m.ring.written, m.ring.played, 16384) };
        music.write(&vec![8000i16; 2 * room as usize]);
    }
    let level = |k: usize| heard[k][0];
    let from = 4800 + pcmmix::LEAD as usize;
    assert!(heard[..from].iter().all(|f| *f == [8000, 8000]), "music alone before the voice");
    assert_eq!(level(from + pcmmix::DOWN as usize / 2), 5000 + 3000, "halfway down at the voice's middle");
    assert!(heard[from + pcmmix::DOWN as usize..from + 4800].iter().all(|f| *f == [2000 + 3000; 2]), "a quarter of the music under the whole voice");
    assert!(heard[from + 4800..from + 9000].iter().all(|f| *f == [2000, 2000]), "music stays down while the coach holds its duck");
    let last = heard.len() - 1;
    assert_eq!(level(last), 8000, "back at full level");
    assert!((from + 4800..last).all(|k| level(k + 1) >= level(k)), "it only ever comes back up, never in a step down");
    assert!(heard[from + 4800..].windows(2).all(|w| (w[1][0] - w[0][0]).abs() <= 2000), "no jumps once the voice ended: ramps all the way");
    assert!(mix.borrow().ducks.is_empty(), "the closed descriptor's duck is forgotten");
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


#[test]
fn bluetooth_routes_and_volume_keys_use_distinct_bits() {
    use crate::protocol::*;
    let caps = AUDIO_HEADPHONES | AUDIO_SPEAKER_OUT | AUDIO_HEADPHONE_OUT | AUDIO_BUTTONS | AUDIO_JACK | AUDIO_MIC;
    assert_eq!(caps & AUDIO_BLUETOOTH, 0);
    assert_eq!((caps | AUDIO_BLUETOOTH) & (AUDIO_KEY_UP | AUDIO_KEY_DOWN), 0,
        "connecting headphones cannot look like a held volume key");
    assert_eq!(AUDIO_KEY_UP & AUDIO_KEY_DOWN, 0);
    assert_eq!(crate::open::abi::EVENT_MEDIA, 14);
    assert_eq!(crate::open::abi::EVENT_TOP, 15);
}

#[test]
fn speech_cutoff_and_bluetooth_routing_do_not_share_pcm_control_words() {
    use crate::protocol::{PCM_DROP_TO, PCM_DROP_GENERATION};
    let (mut pages, _relay, link) = wireless_phone();
    link.select(true, false);
    let request = link.requested();
    pages[PCM_DROP_TO] = 12345;
    pages[PCM_DROP_GENERATION] = 9;
    assert_eq!(link.requested(), request);
    assert_ne!(link.acknowledged(), request, "cutoff cannot acknowledge a route change");
    link.acknowledge(request);
    link.set_remote(11);
    link.publish(11, 15000);
    link.plug(true);
    assert_eq!((pages[PCM_DROP_TO], pages[PCM_DROP_GENERATION]), (12345, 9));
    link.select(false, true);
    link.acknowledge(link.requested());
    assert_eq!((pages[PCM_DROP_TO], pages[PCM_DROP_GENERATION]), (12345, 9));
}
