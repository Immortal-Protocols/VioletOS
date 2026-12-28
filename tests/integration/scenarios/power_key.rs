//! The power key on a busy phone: the shipped rules (runtime/open/power.rs `power_tick` and lock.rs)
//! over a Power that says what the key is when it reads it. The loop asks on one pass and takes the
//! answer on a later one, so a pass that takes long leaves an answer lying. A press is as long as
//! the key was down, whenever the loop gets to the answers.
//!
//! Here instead of open/mod.rs because power.rs needs little of the Open Runtime: what it calls is
//! below, and only notes that it was called. `key_ask`, `key_pending` and `key_answer` stand in for
//! mod.rs's, as the ticket on Power's lane works.
use crate::kernel::clock;
use crate::open::{abi, fs, sys};
use crate::protocol::*;
use std::cell::RefCell;

#[path = "../../../runtime/open/lock.rs"]
mod lock;
#[path = "../../../runtime/open/power.rs"]
#[allow(dead_code)]
mod power;

const MS: u64 = 1_000_000;

// ---- Power, and the question on its lane ----

#[derive(Default)]
struct Key {
    /// When the finger puts the key down and lets it go.
    down: Vec<(u64, u64)>,
    /// Power reads the key this long after it was asked.
    late: u64,
    asked: Option<u64>,
}
thread_local! {
    static KEY: RefCell<Key> = RefCell::default();
}
fn key_ask() -> Result<(), u32> {
    KEY.with(|k| k.borrow_mut().asked = Some(clock::now_ns()));
    Ok(())
}
fn key_pending() -> bool {
    KEY.with(|k| k.borrow().asked.is_some())
}
fn key_answer() -> Option<Message> {
    KEY.with(|k| {
        let mut k = k.borrow_mut();
        let read = k.asked? + k.late;
        if clock::now_ns() < read {
            return None;
        }
        k.asked = None;
        let held = k.down.iter().any(|&(from, to)| (from..to).contains(&read));
        Some(Message::result(held as u32).with_key_time(read / 1000))
    })
}

// ---- what power.rs calls ----

const MAX_APPS: usize = 1;
const HOME_APP: &str = "/apps/home";
mod appstore {
    pub const INSTALLER: &str = "/apps/agent";
}
mod wifi {
    pub const SETTINGS_APP: &str = "/apps/settings";
}
mod data {
    pub fn sync(_: &mut super::fs::Fs) -> bool {
        true
    }
    pub fn kept() -> bool {
        false
    }
}
mod trusted_ui {
    pub fn locked() -> bool {
        false
    }
    pub fn covers() -> bool {
        false
    }
    pub fn fp_armed() -> bool {
        false
    }
    pub fn screen_off() {}
    pub fn screen_on() {}
}
mod device {
    pub const WIDTH: usize = 720;
    pub const HEIGHT: usize = 1600;
    pub fn fill(_: usize, _: usize, _: usize, _: usize, _: u32) {}
    pub mod fp {
        pub fn sync_lock_sensor(_: bool, _: bool, _: bool, _: bool, _: bool) {}
        pub fn present(_: bool) -> bool {
            false
        }
        pub fn touch_seq() -> u32 {
            0
        }
        pub fn touch_down() -> bool {
            false
        }
        pub fn gesture() -> (u32, u32) {
            (0, 0)
        }
    }
}
fn request(_: u32, _: u32, _: u32) -> Message {
    Message::result(0)
}
struct App {
    path: String,
}
pub struct Runtime {
    power: power::Power,
    fs: fs::Fs,
    apps: [Option<App>; MAX_APPS],
    home: Option<usize>,
    foreground: Option<usize>,
    focused: bool,
    fp: bool,
    fp_touch_seen: u32,
    /// The agent came, and when.
    agent: Vec<u64>,
}
impl Runtime {
    fn agent_paired(&self) -> bool {
        true
    }
    fn agent_on(&self) -> bool {
        false
    }
    fn toggle_agent_voice_call(&mut self, _: u64) -> &'static str {
        ""
    }
    fn summon_agent_voice_call(&mut self, _: u64) {
        self.agent.push(clock::now_ns());
    }
    fn set_foreground(&mut self, _: Option<usize>) {}
    fn refresh(&mut self, _: usize) {}
    fn lifecycle(&mut self, _: usize, _: i32) {}
    fn event(&mut self, _: usize, _: abi::InputEvent) {}
    fn start_home(&mut self, _: bool) {}
    fn launch(&mut self, _: &str, _: &[String], _: Option<usize>) -> Result<usize, String> {
        Err(String::new())
    }
    fn launch_ground(&mut self) -> u32 {
        0
    }

    /// The serve loop, 4 ms a pass, until `until`. The first pass from `at` on takes 480 ms
    /// longer than that (more than a long press): before it gets to the power key, polling
    /// Runtime, or after, serving the apps.
    fn run(&mut self, until: u64, mut slow: Option<(u64, Slow)>) {
        while clock::now_ns() < until * MS {
            let now = clock::now_ns();
            let slow = slow.take_if(|s| now >= s.0 * MS).map(|s| s.1);
            if slow == Some(Slow::Before) {
                clock::advance_ns(480 * MS);
            }
            self.power_tick(now);
            if slow == Some(Slow::After) {
                clock::advance_ns(480 * MS);
            }
            clock::advance_ns(4 * MS);
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Slow {
    Before,
    After,
}
const SLOW: [Slow; 2] = [Slow::Before, Slow::After];

/// A phone with its screen on, whose key will be down as `down` says (ms).
fn phone(down: &[(u64, u64)], late: u64) -> Runtime {
    KEY.with(|k| *k.borrow_mut() = Key { down: down.iter().map(|d| (d.0 * MS, d.1 * MS)).collect(), late: late * MS, asked: None });
    clock::set_ns(0);
    Runtime {
        power: Default::default(),
        fs: fs::Fs::new(&[]),
        apps: [None],
        home: None,
        foreground: None,
        focused: false,
        fp: false,
        fp_touch_seen: 0,
        agent: Vec::new(),
    }
}

#[test]
fn a_short_press_stays_short_whenever_the_loop_stands_still() {
    // Down for 150 ms (targets/qemu/test_system.py `power`), and Power reads the key at once or,
    // behind the other services on its core, later: also in the middle of a slow pass.
    for late in [0, 1, 30, 90] {
        for slow in SLOW {
            for at in 900..1200 {
                let mut p = phone(&[(1000, 1150)], late);
                p.run(3000, Some((at, slow)));
                assert!(p.agent.is_empty(), "a press of 150 ms brought the agent: slow {slow:?} the key at {at} ms, Power {late} ms late");
            }
        }
    }
}

#[test]
fn a_short_press_puts_the_screen_off() {
    let mut p = phone(&[(1000, 1150)], 0);
    p.run(3000, None);
    assert!(p.power.asleep && p.agent.is_empty());
    // Seen before a slow pass and over after it.
    for slow in SLOW {
        for at in 1050..1150 {
            let mut p = phone(&[(1000, 1150)], 0);
            p.run(3000, Some((at, slow)));
            assert!(p.power.asleep, "slow {slow:?} the key at {at} ms: the screen stayed on");
        }
    }
}

#[test]
fn a_long_press_still_brings_the_agent_once() {
    let mut p = phone(&[(1000, 2500)], 0);
    p.run(4000, None);
    assert_eq!(p.agent.len(), 1);
    let after = p.agent[0] / MS - 1000;
    assert!((420..=520).contains(&after), "the agent came after {after} ms");
    assert!(!p.power.asleep);
}

#[test]
fn a_press_still_held_after_the_loop_stood_still_is_long() {
    // It began before the slow pass, or in it, and goes on after it.
    for late in [0, 1, 30, 90] {
        for slow in SLOW {
            for at in 900..1450 {
                let mut p = phone(&[(1000, 2500)], late);
                p.run(4000, Some((at, slow)));
                assert_eq!(p.agent.len(), 1, "slow {slow:?} the key at {at} ms, Power {late} ms late");
                let after = p.agent[0] / MS - 1000;
                assert!((420..=1100).contains(&after), "slow {slow:?} the key at {at} ms, Power {late} ms late: the agent came after {after} ms");
                assert!(!p.power.asleep);
            }
        }
    }
}

#[test]
fn the_keys_time_is_right_across_the_wrap_of_its_32_bits() {
    let wrap = 1u64 << 32;
    for (read, now) in [(wrap - 300_000, wrap + 200_000), (wrap + 5, wrap - 5), (7, 7)] {
        let m = Message::result(1).with_key_time(read);
        assert_eq!((m.value & 1, m.key_time_ns(now * 1000)), (1, read * 1000));
    }
    assert_eq!(Message::result(1).key_time_ns(5), 5, "a Power that does not say");
    assert_eq!(Message::error(OFFLINE).with_key_time(9).value, 0);
}
