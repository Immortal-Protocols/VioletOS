//! An installed app's live session through the Agent (docs/app-sessions.md), the phone's side: who may name it
//! (`agent.voice` = `app`, `agent.session`), what the Agent may ask of who is in front, what the power key does
//! during it (lock.rs), the top edge's tile (toplayer.rs `session_say`), and that the app keeps running with the
//! screen off, holding its sound or only named by `agent.session`. Power's wake-lock exemption is in scenarios/power.rs, the one scenario that
//! may use powerctl.rs.
use crate::open::lock::{self, KeyAction, KeyContext, Press};
use crate::open::sysui::{self, Caller};
use crate::open::lifecycle::State;
use crate::world::*;

/// sysui.rs `may`, asked with a command's first two words.
fn may(verb: &str, arg: Option<&str>, c: &Caller) -> Result<(), &'static str> {
    sysui::may(&sysui::Command { verb, arg, third: None, line: verb }, c).map(|_| ())
}

#[test]
fn only_the_agent_names_an_app_session() {
    let covered = false;
    for (owner, ok) in [("/apps/agent", true), ("/apps/home", false), ("/apps/topedge", false), ("/apps/trainer", false), ("/apps/settings", false)] {
        assert_eq!(sysui::phone_voice_setting_allowed(owner, "agent.voice", "app", covered), ok, "{owner}");
        assert_eq!(sysui::phone_voice_setting_allowed(owner, "agent.session", "trainer", covered), ok, "{owner}");
        assert_eq!(sysui::phone_voice_setting_allowed(owner, "agent.session", "-", covered), ok, "{owner}");
    }
    // What it may name: an app's folder, or nobody; never the Agent itself, nor a path or words.
    for value in ["trainer", "-", "my-app_2"] {
        assert!(sysui::phone_voice_value_allowed("agent.session", value, covered), "{value}");
    }
    for value in ["", "agent", "../home", "/apps/trainer", "a b", "x".repeat(33).as_str(), "trainer:end"] {
        assert!(!sysui::phone_voice_value_allowed("agent.session", value, covered), "{value}");
    }
    assert!(sysui::phone_voice_value_allowed("agent.voice", "app", covered));
    assert!(!sysui::phone_voice_value_allowed("agent.voice", "apps", covered));
    // The Agent may ask who is in front and whether the phone is open while it is locked; nobody else may.
    let agent = Caller { system: true, opener: true, sys: true, own: sysui::own("agent"), locked: true, covered: true, ..Default::default() };
    assert_eq!(may("front", Some("session"), &agent), Ok(()));
    assert_eq!(may("front", Some("phone_call"), &agent), Ok(()));
    assert_eq!(may("front", None, &agent), Err("error locked\n"), "bare `front` still names the app only on an open phone");
    let trainer = Caller { front: true, ..Default::default() };
    assert!(may("front", Some("session"), &trainer).is_err());
    assert!(may("front", Some("phone_call"), &trainer).is_err());
    // An app cannot steer the Agent's call itself.
    assert!(may("set", Some("agent.cmd"), &trainer).is_err());
    assert!(may("set", Some("agent.session"), &trainer).is_err());
    assert!(may("set", Some("agent.surface"), &trainer).is_err());
}

/// Whose screen shows the session (docs/app-sessions.md §5): `agent.surface`, the Agent's alone to say, `agent` or `app`.
#[test]
fn only_the_agent_says_whose_screen_shows_the_session() {
    let covered = false;
    for (owner, ok) in [("/apps/agent", true), ("/apps/home", false), ("/apps/topedge", false), ("/apps/trainer", false), ("/apps/settings", false)] {
        for value in ["agent", "app"] {
            assert_eq!(sysui::phone_voice_setting_allowed(owner, "agent.surface", value, covered), ok, "{owner} {value}");
        }
    }
    for value in ["agent", "app"] {
        assert!(sysui::phone_voice_value_allowed("agent.surface", value, covered), "{value}");
    }
    for value in ["", "-", "apps", "trainer", "/apps/agent", "agent app", "Agent"] {
        assert!(!sysui::phone_voice_value_allowed("agent.surface", value, covered), "{value}");
        assert!(!sysui::phone_voice_setting_allowed("/apps/agent", "agent.surface", value, covered), "{value}");
    }
    // Under a prompt too the Agent may change it (a rejoin keeps its screen); nobody else, under one or not.
    assert!(sysui::phone_voice_setting_allowed("/apps/agent", "agent.surface", "app", true));
    assert!(!sysui::phone_voice_setting_allowed("/apps/trainer", "agent.surface", "agent", true));
}

fn session() -> KeyContext {
    KeyContext { awake: true, covered: false, shortcut: true, mac: lock::mac_controls(Some("app"), None, false), voice_on: true, waking: false, session: true }
}

#[test]
fn during_an_app_session_the_power_key_mutes_and_sleeps_but_never_ends() {
    assert!(lock::mac_controls(Some("app"), Some("text"), true), "the session is the Mac's");
    // A pocket: the screen goes off, the lock comes, taps wake and mute.
    let steps = [
        (Press::Short, session(), KeyAction::Mute),
        (Press::Double, session(), KeyAction::Sleep),
        (Press::Short, KeyContext { awake: false, covered: true, ..session() }, KeyAction::Wake),
        (Press::Short, KeyContext { covered: true, ..session() }, KeyAction::Mute),
        (Press::Double, KeyContext { covered: true, ..session() }, KeyAction::Sleep),
        (Press::Long, session(), KeyAction::Talk),
        (Press::Short, KeyContext { shortcut: false, ..session() }, KeyAction::Mute),
    ];
    for (press, c, want) in steps {
        assert_eq!(lock::action(press, c), want, "{press:?}");
        assert!(!matches!(lock::action(press, c), KeyAction::EndAndSleep | KeyAction::ToggleVoice));
    }
    // It waits for a second press also under the lock, so a double press is not read as two mutes.
    let mut taps = lock::Taps::default();
    let c = KeyContext { covered: true, ..session() };
    const MS: u64 = 1_000_000;
    assert_eq!(taps.update(Some(Press::Short), false, 0, lock::waits_for_double(&c)), None);
    assert_eq!(taps.update(Some(Press::Short), false, 200 * MS, lock::waits_for_double(&c)), Some(Press::Double));
    assert_eq!(taps.update(Some(Press::Short), false, 1000 * MS, lock::waits_for_double(&c)), None);
    assert_eq!(taps.update(None, false, 1300 * MS, lock::waits_for_double(&c)), Some(Press::Short));
    // In the dark the first press wakes at once (power.rs marks it `woke` as it comes up): a second inside the window is
    // the double press that puts the screen out again, and no second press is nothing more, never a mute.
    taps.woke(2000 * MS);
    assert_eq!(taps.update(None, true, 2150 * MS, lock::waits_for_double(&c)), None);
    assert_eq!(taps.update(Some(Press::Short), false, 2250 * MS, lock::waits_for_double(&c)), Some(Press::Double));
    taps.woke(3000 * MS);
    assert_eq!(taps.update(None, false, 3400 * MS, lock::waits_for_double(&c)), None);
    assert!(!taps.waiting());
    // Violet's own Mac call is as it was: the screen going out ends it, and holding the key is a hold.
    assert_eq!(lock::action(Press::Long, KeyContext { session: false, ..session() }), KeyAction::Hold);
    let violet = KeyContext { session: false, mac: lock::mac_controls(Some("live"), None, false), ..session() };
    assert_eq!(lock::action(Press::Double, violet), KeyAction::EndAndSleep);
}

/// Holding the key during a session asks Violet aside (docs/app-sessions.md §5): it reaches the Agent as `aside` (the header keeps its `talk` bookkeeping), never
/// swallowed as a summons of a call that is on already, never an end; where the hold does not call Violet it is as it was.
#[test]
fn holding_the_power_key_in_a_session_reaches_the_agent_as_talk() {
    assert_eq!(lock::action(Press::Long, session()), KeyAction::Talk);
    // With the lock or a prompt over it, with the press that woke the screen, or with the key's Violet shortcut off, as always.
    assert_eq!(lock::action(Press::Long, KeyContext { covered: true, ..session() }), KeyAction::Nothing);
    assert_eq!(lock::action(Press::Long, KeyContext { waking: true, ..session() }), KeyAction::Nothing);
    assert_eq!(lock::action(Press::Long, KeyContext { shortcut: false, ..session() }), KeyAction::Sleep);
    // The call not on (yet): the hold starts Violet's call as always.
    assert_eq!(lock::action(Press::Long, KeyContext { voice_on: false, ..session() }), KeyAction::Hold);
    // A short press still mutes, a double press still blanks the screen and keeps the call.
    assert_eq!(lock::action(Press::Short, session()), KeyAction::Mute);
    assert_eq!(lock::action(Press::Double, session()), KeyAction::Sleep);
    // What power.rs then writes (trusted_ui.rs `session_talk`): `agent.cmd TOKEN:aside`, the header's command with the talk
    // verb and the microphone as it was; the Agent's report, acknowledging the token, settles it. A mute set before stays.
    use super::voice_header::voice_header::VoiceUi;
    let mut v = VoiceUi::default();
    assert!(v.command("t1", "talk", 0));
    assert!(v.command("t2", "mute", 1));
    let muted = v.muted;
    assert!(v.command("t3", "talk", 2), "`talk` is a verb the header takes");
    v.muted = muted;
    assert!(v.active && v.muted);
    assert!(!v.report(true, false, 0, 0, Some("t2"), false, 3), "a report of the command before does not undo it");
    assert!(v.report(true, true, 0, 0, Some("t3"), false, 4) && v.muted, "the Agent says the mute stays");
}

#[test]
fn the_session_tile_is_said_as_the_edge_reads_it() {
    use crate::open::toplayer::session_say;
    // (apps/lib/violet/src/top.rs `an_app_cannot_show_a_call_or_the_agent_s_sign` reads this line)
    assert_eq!(session_say("trainer", "Trainer", true, false), r#"{"c":"Trainer","l":"Muted","mu":true,"s":"app:trainer","open":"/apps/trainer"}"#);
    assert_eq!(session_say("trainer", "Trainer", false, false), r#"{"c":"Trainer","l":"Live","mu":false,"s":"app:trainer","open":"/apps/trainer"}"#);
    // A title that would pass for Violet's is the app's folder name; quotes cannot break out of it.
    assert!(session_say("coach", "Violet Coach", false, false).starts_with(r#"{"c":"coach","#));
    assert!(session_say("coach", "", false, false).starts_with(r#"{"c":"coach","#));
    assert!(session_say("coach", r#"A"B\"#, false, false).starts_with(r#"{"c":"A\"B\\","#));
    // Shown on the Agent's purple screen (`agent.surface` = `agent`): the tile opens the Agent, with the app's title over
    // the app's sign on purple; Mute and End are the same.
    assert_eq!(session_say("trainer", "Trainer", false, true), r#"{"c":"Trainer","l":"Live","mu":false,"s":"live:trainer","open":"/apps/agent"}"#);
    assert_eq!(session_say("trainer", "Trainer", true, true), r#"{"c":"Trainer","l":"Muted","mu":true,"s":"live:trainer","open":"/apps/agent"}"#);
    assert!(session_say("coach", "Violet Coach", false, true).starts_with(r#"{"c":"coach","#), "its title is never hers on her screen either");
}

/// The Agent exits in the middle of a purple session: the runtime says for it that no session is live and that the app's
/// screen shows it (lifecycle.rs `AGENT_GONE`), so the tile goes and nothing leads to an Agent that is gone.
#[test]
fn the_agent_exiting_clears_whose_screen_shows_the_session() {
    use crate::open::lifecycle;
    assert!(lifecycle::AGENT_GONE.contains(&("agent.session", "-")));
    assert!(lifecycle::AGENT_GONE.contains(&("agent.surface", "app")));
    for (key, value) in lifecycle::AGENT_GONE {
        assert!(sysui::phone_voice_value_allowed(key, value, false), "{key} {value}");
    }
    let mut w = World::boot(Image::new().app("coach", "caps: llm mic\n"));
    let agent = w.open_app("agent");
    let _coach = w.open_app("coach");
    // (device.rs: the Agent's `set agent.session coach` and `set agent.surface agent`)
    w.rt.session = Some(String::from("coach"));
    w.rt.surface = Some(String::from("agent"));
    w.rt.end(agent, 0);
    assert_eq!((w.rt.session.as_deref(), w.rt.surface.as_deref()), (Some("-"), Some("app")));
}

/// Trainer holds its sound for the whole session (docs/app-sessions.md): in front with the screen off, and behind
/// another app, it is not frozen, however long the workout. The Agent, which carries the microphone, is never frozen.
#[test]
fn a_session_app_with_its_sound_open_runs_on_with_the_screen_off() {
    use crate::open::trusted_ui;
    let mut w = World::boot(Image::new().app("trainer", "caps: llm mic audio-out\n").app("music", "caps: audio-out\n").app("notes", ""));
    let agent = w.open_app("agent");
    assert!(w.app(agent).open("/dev/violet/mic", O_RDONLY).is_ok());
    let trainer = w.open_app("trainer");
    assert!(w.app(trainer).open("/dev/violet/audio", O_RDWR).is_ok());
    // In front, the screen goes off in a pocket.
    trusted_ui::screen_off();
    w.rt.apps[trainer].as_mut().unwrap().used_ns = crate::kernel::clock::now_ns();
    for _ in 0..45 {
        w.advance_secs(60);
        assert_eq!(w.state(trainer), State::Visible);
        assert_eq!(w.state(agent), State::Visible);
    }
    trusted_ui::screen_on();
    w.settle();
    assert_eq!(w.state(trainer), State::Foreground);
    // Behind music and another app, the screen off again.
    let music = w.open_app("music");
    assert!(w.app(music).open("/dev/violet/audio", O_RDWR).is_ok());
    let notes = w.open_app("notes");
    trusted_ui::screen_off();
    w.rt.apps[notes].as_mut().unwrap().used_ns = crate::kernel::clock::now_ns();
    w.advance_secs(20 * 60);
    assert_eq!((w.state(trainer), w.state(music), w.state(agent)), (State::Visible, State::Visible, State::Visible));
    assert_eq!(w.state(notes), State::Frozen, "an app without a reason freezes as always");
    trusted_ui::screen_on();
}

/// A coach with only `llm mic` holds no device of its own (the Agent carries the microphone): while `agent.session`
/// names it, that is its reason to run with the screen off, as a sound open is, so it keeps its heartbeats and timers
/// through a pocket's hour. The reason ends when the Agent says `-`, and when the Agent exits.
#[test]
fn a_session_app_with_only_llm_and_mic_runs_on_with_the_screen_off() {
    use crate::open::{lifecycle, trusted_ui};
    assert!(lifecycle::carries_session(Some("coach"), "/apps/coach"));
    for (session, path) in [(None, "/apps/coach"), (Some("-"), "/apps/coach"), (Some("coach"), "/apps/coach2"), (Some("coach"), "/apps/agent"), (Some(""), "/apps/")] {
        assert!(!lifecycle::carries_session(session, path), "{session:?} {path}");
    }
    let mut w = World::boot(Image::new().app("coach", "caps: llm mic\n").app("notes", ""));
    let agent = w.open_app("agent");
    assert!(w.app(agent).open("/dev/violet/mic", O_RDONLY).is_ok());
    let coach = w.open_app("coach");
    // (device.rs: the Agent's `set agent.session coach`)
    w.rt.session = Some(String::from("coach"));
    trusted_ui::screen_off();
    w.rt.apps[coach].as_mut().unwrap().used_ns = crate::kernel::clock::now_ns();
    for _ in 0..45 {
        w.advance_secs(60);
        assert_eq!(w.state(coach), State::Visible, "the session is its reason");
    }
    // The session ends: it is an app without a reason again, and freezes as always.
    w.rt.session = Some(String::from("-"));
    w.rt.apps[coach].as_mut().unwrap().used_ns = crate::kernel::clock::now_ns();
    w.advance_secs(60);
    assert_eq!(w.state(coach), State::Frozen);
    trusted_ui::screen_on();
    w.settle();
    // A new session, then the Agent exits: the runtime says `-` for it, and the app freezes once the screen is off.
    let coach = w.open_app("coach");
    w.rt.session = Some(String::from("coach"));
    trusted_ui::screen_off();
    w.rt.apps[coach].as_mut().unwrap().used_ns = crate::kernel::clock::now_ns();
    w.advance_secs(5 * 60);
    assert_eq!(w.state(coach), State::Visible);
    w.rt.end(agent, 0);
    assert_eq!(w.rt.session.as_deref(), Some("-"));
    w.rt.apps[coach].as_mut().unwrap().used_ns = crate::kernel::clock::now_ns();
    w.advance_secs(60);
    assert_eq!(w.state(coach), State::Frozen);
    trusted_ui::screen_on();
}
