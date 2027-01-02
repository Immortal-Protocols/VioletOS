//! G5 (the prompt cannot be faked), G6 (sensors follow consent and focus)
//! and G7 (locked means locked) of docs/open-runtime-provable.md, over the
//! shipped state machines that build on a host as they are (named by
//! `#[path]` in tests/formal/src/rules_states.rs, nothing copied):
//!
//! 1. `Consent` (runtime/open/sysui.rs): every state, every event.
//! 2. `SystemAsk` (sysui.rs): every state, every event.
//! 3. `Pass` (system/compositor/trusted.rs, which sysui.rs includes): the
//!    lock and the passcode, against a model of Storage's key block.
//! 4. `Ui` (trusted.rs): which overlay is up and how a prompt is answered,
//!    every sequence of events up to a depth.
//! 5. The small rules without state: `usb_install`, `Notes::summary`,
//!    lock.rs `action`, mic_policy.rs.
//! 6. What did not hold before the fixes: a denial kept for the boot, and
//!    `Ui` alone with a prompt raised in place of another or under the
//!    sheet for a screen capture.
//!
//! None of the four types is `Clone`, and each has private fields, so a
//! state is reached again by replaying the events that led to it. The Kani
//! harnesses for the single step rules are in rules_states.rs.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use violetos_formal::rules_states::lock::{action, KeyAction, KeyContext, Press};
use violetos_formal::rules_states::mic_policy;
use violetos_formal::rules_states::sysui::trusted::{
    self, backoff_secs, kdf, Info, Mode, NewSecret, Pass, State, Step, Stored, Ui, Vault, What, ALLOW, APPROVED, AUTO_LOCK_NS, CANCEL, CAP_CAMERA,
    CAP_MIC, CHANGED, DEL, DENY, OK, QUIET_NS, UNLOCKED,
};
use violetos_formal::rules_states::sysui::{usb_install, Cap, Consent, Decision, Notes, System, SystemAsk, UsbState};

// ---------------------------------------------------------------------
// 1. Consent: which app may be asked about, and the answers this boot.
// ---------------------------------------------------------------------

/// Three processes of two apps: 1 and 2 are app "a", 3 is app "b".
const WHO: [(u32, &str); 3] = [(1, "a"), (2, "a"), (3, "b")];
const OWNERS: [&str; 2] = ["a", "b"];
/// Two capabilities a prompt may ask for, and one bit no prompt words.
const CAPS: [Cap; 3] = [Cap::MIC, Cap::CAMERA, Cap(1 << 1)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CE {
    Request { who: usize, cap: usize, front: bool, blocked: bool },
    Answer(bool),
    Forget(usize),
    Cancel(usize),
}

fn consent_events() -> Vec<CE> {
    let mut v = Vec::new();
    for who in 0..WHO.len() {
        for cap in 0..CAPS.len() {
            for front in [false, true] {
                for blocked in [false, true] {
                    v.push(CE::Request { who, cap, front, blocked });
                }
            }
        }
    }
    v.extend([CE::Answer(false), CE::Answer(true)]);
    v.extend((0..OWNERS.len()).map(CE::Forget));
    v.extend((0..WHO.len()).map(CE::Cancel));
    v
}

/// All of a `Consent` that can be told from outside: the prompt, and what
/// was answered for each app and capability. It is the whole state while no
/// answer is pushed out of the list of 32 (four pairs can be answered here).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CKey {
    prompt: Option<(u32, String, u32)>,
    decided: [[Option<bool>; 3]; 2],
}

fn ckey(c: &Consent) -> CKey {
    let mut decided = [[None; 3]; 2];
    for (o, owner) in OWNERS.iter().enumerate() {
        for (k, cap) in CAPS.iter().enumerate() {
            decided[o][k] = c.decided(owner, *cap);
        }
    }
    CKey { prompt: c.prompt.as_ref().map(|p| (p.pid, p.owner.clone(), p.cap.0)), decided }
}

/// What an event gave back: a decision, or whether a prompt went.
#[derive(Debug, PartialEq, Eq)]
enum COut {
    Decision(Decision),
    Gone(bool),
    Nothing,
}

fn capply(c: &mut Consent, e: CE) -> COut {
    match e {
        CE::Request { who, cap, front, blocked } => COut::Decision(c.request(WHO[who].0, WHO[who].1, CAPS[cap], front, blocked)),
        CE::Answer(allow) => {
            c.answer(allow);
            COut::Nothing
        }
        CE::Forget(o) => {
            c.forget(OWNERS[o]);
            COut::Nothing
        }
        CE::Cancel(who) => COut::Gone(c.cancel(WHO[who].0)),
    }
}

fn owner_index(owner: &str) -> usize {
    OWNERS.iter().position(|o| *o == owner).unwrap()
}
fn cap_index(bit: u32) -> usize {
    CAPS.iter().position(|c| c.0 == bit).unwrap()
}

/// One step of `Consent`, judged from the state before and the state after.
fn consent_step_holds(pre: &CKey, e: CE, out: &COut, post: &CKey) {
    let ctx = || format!("{pre:?} --{e:?}--> {post:?} ({out:?})");
    // A prompt is only ever up for something not yet answered, and only for
    // a capability a prompt has words for.
    if let Some((_, owner, bit)) = &post.prompt {
        assert_eq!(post.decided[owner_index(owner)][cap_index(*bit)], None, "{}", ctx());
        assert!(Cap(*bit).words().is_some(), "{}", ctx());
    }
    match e {
        CE::Request { who, cap, front, blocked } => {
            let (pid, owner) = WHO[who];
            let was = pre.decided[owner_index(owner)][cap];
            let COut::Decision(d) = out else { panic!() };
            // Asking never changes an answer.
            assert_eq!(pre.decided, post.decided, "{}", ctx());
            // Allow is the user's yes and nothing else. A no stays a no.
            assert_eq!(*d == Decision::Allow, was == Some(true), "{}", ctx());
            if was == Some(false) {
                assert_eq!(*d, Decision::Deny, "{}", ctx());
            }
            // A prompt only for the app in front, on a phone that is not
            // locked and has no passcode pad up, and it is that app's own.
            if *d == Decision::Prompt {
                assert!(front && !blocked && was.is_none() && CAPS[cap].words().is_some(), "{}", ctx());
                assert_eq!(post.prompt, Some((pid, owner.to_string(), CAPS[cap].0)), "{}", ctx());
            }
            // Asking raises a prompt or leaves the one that is up alone: it
            // never replaces or removes another app's.
            if pre.prompt != post.prompt {
                assert!(pre.prompt.is_none() && *d == Decision::Prompt, "{}", ctx());
            }
        }
        CE::Answer(allow) => match &pre.prompt {
            // The answer is kept for the app and capability the prompt was
            // for, and for nothing else.
            Some((_, owner, bit)) => {
                let mut want = pre.decided;
                want[owner_index(owner)][cap_index(*bit)] = Some(allow);
                assert_eq!(post.decided, want, "{}", ctx());
                assert_eq!(post.prompt, None, "{}", ctx());
            }
            // An answer with no prompt up is no answer.
            None => assert_eq!(pre, post, "{}", ctx()),
        },
        CE::Forget(o) => {
            for (k, row) in post.decided.iter().enumerate() {
                if k == o {
                    assert_eq!(*row, [None; 3], "{}", ctx());
                } else {
                    assert_eq!(*row, pre.decided[k], "{}", ctx());
                }
            }
            let its = pre.prompt.as_ref().is_some_and(|p| p.1 == OWNERS[o]);
            assert_eq!(post.prompt, if its { None } else { pre.prompt.clone() }, "{}", ctx());
        }
        CE::Cancel(who) => {
            assert_eq!(pre.decided, post.decided, "{}", ctx());
            let its = pre.prompt.as_ref().is_some_and(|p| p.0 == WHO[who].0);
            assert_eq!(*out, COut::Gone(its), "{}", ctx());
            assert_eq!(post.prompt, if its { None } else { pre.prompt.clone() }, "{}", ctx());
        }
    }
}

/// Every state of `Consent` two apps and three capabilities can reach, and
/// every event from each. It follows by induction from the steps checked:
/// an Allow was answered yes on a prompt for that very app and capability,
/// raised while the app was in front and the phone not locked; a no is not
/// turned into a yes except by `forget` (the program under that name was
/// installed or removed) and a new prompt answered yes.
#[test]
fn consent_every_state_every_event() {
    let events = consent_events();
    let mut seen: BTreeMap<CKey, Vec<CE>> = BTreeMap::new();
    let mut queue = VecDeque::new();
    seen.insert(ckey(&Consent::default()), Vec::new());
    queue.push_back(Vec::new());
    let mut steps = 0u64;
    while let Some(path) = queue.pop_front() {
        for &e in &events {
            let mut c = Consent::default();
            for &p in &path {
                capply(&mut c, p);
            }
            let pre = ckey(&c);
            let out = capply(&mut c, e);
            let post = ckey(&c);
            consent_step_holds(&pre, e, &out, &post);
            steps += 1;
            let mut next = path.clone();
            next.push(e);
            if !seen.contains_key(&post) {
                seen.insert(post, next.clone());
                queue.push_back(next);
            }
        }
    }
    // 3^4 answers for the four pairs that can be asked (81 states with no
    // prompt), and a prompt for each pair not answered yet: two processes
    // can have raised app "a"'s, one app "b"'s (27 * 6 states).
    assert_eq!(seen.len(), 243);
    assert!(seen.keys().all(|k| k.decided.iter().all(|row| row[2].is_none())), "a capability no prompt words was answered");
    assert!(steps > 10_000);
}

/// A no is not turned into a yes by anything but `forget` and a new answer:
/// on every path of the walk above the step from Some(false) goes to None
/// by Forget only. Said once more on its own, over every event.
#[test]
fn consent_denied_stays_denied_under_every_event_but_forget() {
    for &e in &consent_events() {
        let mut c = Consent::default();
        assert_eq!(c.request(1, "a", Cap::MIC, true, false), Decision::Prompt);
        c.answer(false);
        assert_eq!(c.decided("a", Cap::MIC), Some(false));
        capply(&mut c, e);
        if e == CE::Forget(0) {
            assert_eq!(c.decided("a", Cap::MIC), None);
        } else {
            assert_eq!(c.decided("a", Cap::MIC), Some(false), "{e:?}");
            // Whoever of the app asks, in front or not: refused, no prompt.
            for who in 0..2 {
                assert_eq!(c.request(WHO[who].0, "a", Cap::MIC, true, false), Decision::Deny, "{e:?}");
            }
        }
    }
    // The one way from a no to a yes: the program under the name was
    // installed or removed, the app asks again in front, the person says yes.
    let mut c = Consent::default();
    assert_eq!(c.request(1, "a", Cap::MIC, true, false), Decision::Prompt);
    c.answer(false);
    c.forget("a");
    assert_eq!(c.request(1, "a", Cap::MIC, false, false), Decision::Deny);
    assert_eq!(c.request(1, "a", Cap::MIC, true, true), Decision::Deny);
    assert_eq!(c.request(1, "a", Cap::MIC, true, false), Decision::Prompt);
    assert_eq!(c.decided("a", Cap::MIC), None);
    c.answer(true);
    assert_eq!(c.request(2, "a", Cap::MIC, false, true), Decision::Allow);
}

// ---------------------------------------------------------------------
// 2. SystemAsk: the prompt about a whole system.
// ---------------------------------------------------------------------

const BY: [&str; 2] = ["/apps/settings", "/apps/other"];
const WHAT: [System; 4] = [System::Install, System::Try, System::Keep, System::Back];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SE {
    Raised(usize, usize),
    Closed(bool),
    Replaced,
    Used,
}

/// All that can be told of a `SystemAsk` from outside. Its private `yes`
/// holding a yes to a try reads the same as holding none: only a yes to an
/// install is ever asked for (`may_install`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SKey {
    up: bool,
    asking: [[bool; 4]; 2],
    may_install: bool,
    kept: bool,
    may_go_back: [bool; 2],
    answer: [&'static str; 2],
}

fn skey(s: &SystemAsk) -> SKey {
    let mut asking = [[false; 4]; 2];
    for (b, by) in BY.iter().enumerate() {
        for (w, what) in WHAT.iter().enumerate() {
            asking[b][w] = s.asking(by, *what);
        }
    }
    SKey { up: s.up(), asking, may_install: s.may_install(), kept: s.kept(), may_go_back: [s.may_go_back(BY[0]), s.may_go_back(BY[1])], answer: [s.answer(BY[0]), s.answer(BY[1])] }
}

fn sapply(s: &mut SystemAsk, e: SE) {
    match e {
        SE::Raised(b, w) => s.raised(BY[b], WHAT[w]),
        SE::Closed(allow) => s.closed(allow),
        SE::Replaced => {
            s.replaced();
        }
        SE::Used => s.used(),
    }
}

/// Every state of `SystemAsk` and every event from each. A yes is there
/// only after the prompt for that very thing was closed with a yes: asking
/// never grants, a yes to a try is none to an install, and a yes to one
/// app's question is none to another app.
#[test]
fn system_ask_every_state_every_event() {
    let mut events = vec![SE::Closed(false), SE::Closed(true), SE::Replaced, SE::Used];
    for b in 0..2 {
        for w in 0..4 {
            events.push(SE::Raised(b, w));
        }
    }
    let mut seen: BTreeSet<SKey> = BTreeSet::new();
    let mut queue: VecDeque<Vec<SE>> = VecDeque::new();
    seen.insert(skey(&SystemAsk::default()));
    queue.push_back(Vec::new());
    let (mut saw_install, mut saw_back, mut saw_kept) = (false, false, false);
    while let Some(path) = queue.pop_front() {
        for &e in &events {
            let mut s = SystemAsk::default();
            for &p in &path {
                sapply(&mut s, p);
            }
            let pre = skey(&s);
            sapply(&mut s, e);
            let post = skey(&s);
            let ctx = || format!("{pre:?} --{e:?}--> {post:?}");
            let yes = e == SE::Closed(true);
            let asked = |w: usize| pre.asking[0][w] || pre.asking[1][w];
            // One prompt at most, and it is one app's for one thing.
            assert!(post.asking.iter().flatten().filter(|a| **a).count() <= 1, "{}", ctx());
            assert_eq!(post.up, post.asking.iter().flatten().any(|a| *a), "{}", ctx());
            // The yes to an install: only from a yes to the install prompt.
            if post.may_install && !pre.may_install {
                assert!(yes && asked(0), "{}", ctx());
                saw_install = true;
            }
            // Another manifest in its place, or the yes used: it is gone.
            if matches!(e, SE::Replaced | SE::Used) {
                assert!(!post.may_install, "{}", ctx());
            }
            // Asking about what waits anew drops the yes there was.
            if let SE::Raised(_, w) = e {
                assert!(!post.kept && post.may_go_back == [false; 2], "{}", ctx());
                assert_eq!(post.may_install, pre.may_install && w >= 2, "{}", ctx());
            }
            if post.kept && !pre.kept {
                assert!(yes && asked(2), "{}", ctx());
                saw_kept = true;
            }
            for b in 0..2 {
                // Going back: only for the app that asked, after a yes.
                if post.may_go_back[b] && !pre.may_go_back[b] {
                    assert!(yes && pre.asking[b][3], "{}", ctx());
                    saw_back = true;
                }
                if post.answer[b] == "allowed" && pre.answer[b] != "allowed" {
                    assert!(yes && pre.answer[b] == "pending", "{}", ctx());
                }
                // Only the app that raised the prompt hears of it.
                if post.answer[b] == "pending" {
                    assert!(post.asking[b].iter().any(|a| *a), "{}", ctx());
                }
            }
            // A no, and a close with nothing up, grant nothing.
            if e == SE::Closed(false) || (yes && !pre.up) {
                assert!(post.may_install <= pre.may_install && post.kept <= pre.kept, "{}", ctx());
                assert!(post.may_go_back[0] <= pre.may_go_back[0] && post.may_go_back[1] <= pre.may_go_back[1], "{}", ctx());
            }
            if seen.insert(post) {
                let mut next = path.clone();
                next.push(e);
                queue.push_back(next);
            }
        }
    }
    assert!(seen.len() > 20, "only {} states", seen.len());
    assert!(saw_install && saw_back && saw_kept);
}

// ---------------------------------------------------------------------
// 3. Pass: the lock and the passcode.
// ---------------------------------------------------------------------

const SALT0: [u8; 16] = [7; 16];
const SALT1: [u8; 16] = [9; 16];
/// Two passcodes a person types. Which of them is right is the key
/// block's to say, and changes when the passcode is changed.
const CODES: [[u8; 4]; 2] = [[1, 1, 1, 1], [2, 2, 2, 2]];
const T0: u64 = 1_000_000_000_000;
/// Later than any delay the key block gives (an hour at most).
const T1: u64 = T0 + 10_000_000_000_000;

/// Storage's key block, as little of it as `Pass` can tell: the secret that
/// opens it, the failures it has counted, and whether it can be read.
struct Block {
    secret: Option<[u8; 32]>,
    salt: [u8; 16],
    failures: u32,
    damaged: bool,
    /// It cannot keep a change (a disk that does not write).
    set_fails: bool,
    /// During the event being judged: an unlock said Open.
    said_open: bool,
    unlocks: u32,
    sets: u32,
    /// `set` was called without the secret that is in effect.
    bad_set: bool,
}

impl Block {
    fn info(&self, state: State, wait: u64) -> Info {
        Info { state, pin_set: self.secret.is_some(), alnum: false, failures: self.failures, iterations: 1, wait, salt: self.salt, usb: true, screen: true, finger: true }
    }
}

impl Vault for Block {
    fn unlock(&mut self, secret: &[u8; 32]) -> Info {
        self.unlocks += 1;
        if self.damaged {
            return self.info(State::Closed, 0);
        }
        match self.secret {
            Some(k) if k != *secret => {
                // (five is where the delay begins: counting further adds
                // longer delays and no other behaviour of `Pass`)
                self.failures = (self.failures + 1).min(5);
                let wait = backoff_secs(self.failures);
                self.info(if wait > 0 { State::Wait } else { State::Wrong }, wait)
            }
            _ => {
                self.failures = 0;
                self.said_open = true;
                self.info(State::Open, 0)
            }
        }
    }
    fn set(&mut self, old: Option<&[u8; 32]>, new: Option<&NewSecret>) -> Info {
        self.sets += 1;
        if self.secret.is_some() && old != self.secret.as_ref() {
            self.bad_set = true;
            return self.info(State::Wrong, 0);
        }
        if self.damaged || self.set_fails {
            return self.info(State::Closed, 0);
        }
        self.secret = new.map(|n| n.secret);
        if let Some(n) = new {
            self.salt = n.salt;
        }
        self.info(State::Open, 0)
    }
    // Moves the secret in effect to a new stretch of it. Like `set`, it is
    // refused without the secret in effect.
    fn upgrade(&mut self, current: &[u8; 32], new: &NewSecret) -> Info {
        self.sets += 1;
        if self.secret.as_ref() != Some(current) {
            self.bad_set = true;
            return self.info(State::Wrong, 0);
        }
        if self.damaged || self.set_fails {
            return self.info(State::Closed, 0);
        }
        self.secret = Some(new.secret);
        self.salt = new.salt;
        self.info(State::Open, 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boot {
    NoDisk,
    NoPasscode,
    Locked,
    LockedCannotSave,
    LockedWaiting,
    Closed,
    Unsure,
}
const BOOTS: [Boot; 7] = [Boot::NoDisk, Boot::NoPasscode, Boot::Locked, Boot::LockedCannotSave, Boot::LockedWaiting, Boot::Closed, Boot::Unsure];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PE {
    /// The four digits of a passcode, then OK.
    Type(usize),
    /// Two digits, then OK, then the two taken back.
    Short,
    Cancel,
    /// The check that runs is finished and the key block asked.
    Work,
    Lock,
    Idle,
    Finger,
    BeginSet,
    BeginOff,
    Approve,
    ApproveOff,
    Later,
}
const PASS_EVENTS: [PE; 13] =
    [PE::Type(0), PE::Type(1), PE::Short, PE::Cancel, PE::Work, PE::Lock, PE::Idle, PE::Finger, PE::BeginSet, PE::BeginOff, PE::Approve, PE::ApproveOff, PE::Later];

struct World {
    pass: Pass,
    block: Block,
    now: u64,
    /// The passcodes typed since the pad came up, the last two: what the
    /// private fields of `Pass` hold (the first of two for a new passcode,
    /// the check that runs) follows from them. The secret kept while a
    /// passcode is changed is the one the key block holds.
    typed: Vec<usize>,
}

fn boot(b: Boot) -> World {
    let set = matches!(b, Boot::Locked | Boot::LockedCannotSave | Boot::LockedWaiting);
    let mut block = Block {
        secret: set.then(|| kdf::pbkdf2(&[b'1'; 4], &SALT0, 1)),
        salt: SALT0,
        failures: if b == Boot::LockedWaiting { 5 } else { 0 },
        damaged: matches!(b, Boot::Closed | Boot::Unsure),
        set_fails: b == Boot::LockedCannotSave,
        said_open: false,
        unlocks: 0,
        sets: 0,
        bad_set: false,
    };
    let mut pass = Pass::new();
    // (one round: the walk asks the real PBKDF2 and SHA-256, not for long)
    pass.new_iterations = 1;
    let info = match b {
        Boot::NoDisk => None,
        Boot::NoPasscode => Some(block.info(State::Open, 0)),
        Boot::Locked | Boot::LockedCannotSave => Some(block.info(State::Locked, 0)),
        Boot::LockedWaiting => Some(block.info(State::Wait, 30)),
        Boot::Closed => Some(block.info(State::Closed, 0)),
        Boot::Unsure => Some(block.info(State::Unsure, 0)),
    };
    pass.boot(info, T0);
    block.said_open = false;
    World { pass, block, now: T0, typed: Vec::new() }
}

/// What an event gave back: the bits of `key` or `work`, or a yes or no.
#[derive(Default)]
struct POut {
    acts: u8,
    said: Option<bool>,
}

fn papply(w: &mut World, e: PE) -> POut {
    w.block.said_open = false;
    let mut out = POut::default();
    let pad = w.pass.step.is_some() && !w.pass.busy();
    match e {
        PE::Type(c) => {
            for d in CODES[c] {
                w.pass.key(d, w.now);
            }
            out.acts = w.pass.key(OK, w.now);
            if pad {
                w.typed.push(c);
                if w.typed.len() > 2 {
                    w.typed.remove(0);
                }
            }
        }
        PE::Short => {
            w.pass.key(1, w.now);
            w.pass.key(2, w.now);
            out.acts = w.pass.key(OK, w.now);
            if pad {
                assert_eq!(w.pass.note, "AT LEAST 4");
            }
            w.pass.key(DEL, w.now);
            w.pass.key(DEL, w.now);
        }
        PE::Cancel => out.acts = w.pass.key(CANCEL, w.now),
        PE::Work => out.acts = w.pass.work(16, w.now, &mut w.block),
        PE::Lock => out.said = Some(w.pass.lock()),
        PE::Idle => out.said = Some(w.pass.idle(w.now + AUTO_LOCK_NS, w.now)),
        PE::Finger => out.said = Some(w.pass.biometric_unlock()),
        PE::BeginSet => out.said = Some(w.pass.begin(Some(SALT1))),
        PE::BeginOff => out.said = Some(w.pass.begin(None)),
        PE::Approve => out.said = Some(w.pass.approve(What::Allowed)),
        PE::ApproveOff => w.pass.approve_off(),
        PE::Later => w.now = T1,
    }
    if w.pass.step.is_none() {
        w.typed.clear();
    }
    out
}

/// What is read of a `Pass` and its key block before and after a step.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PKey {
    stored: String,
    locked: bool,
    opened: bool,
    switches: [bool; 3],
    not_before: u64,
    step: String,
    digits: usize,
    keyboard: bool,
    shift: bool,
    note: &'static str,
    busy: bool,
    salt: bool,
    secret: Option<[u8; 4]>,
    block_salt: u8,
    failures: u32,
    now: u64,
    typed: Vec<usize>,
}

fn pkey(w: &World) -> PKey {
    let p = &w.pass;
    PKey {
        stored: format!("{:?}", p.stored),
        locked: p.locked,
        opened: p.opened,
        switches: [p.usb, p.screen, p.finger],
        not_before: p.not_before,
        step: format!("{:?}", p.step),
        digits: p.digits.len,
        keyboard: p.keyboard,
        shift: p.shift,
        note: p.note,
        busy: p.busy(),
        salt: p.salt.is_some(),
        secret: w.block.secret.map(|s| [s[0], s[1], s[2], s[3]]),
        block_salt: w.block.salt[0],
        failures: w.block.failures,
        now: w.now,
        typed: w.typed.clone(),
    }
}

#[derive(Default)]
struct PassSeen {
    by_passcode: bool,
    by_finger: bool,
    changed: bool,
    removed: bool,
    set_first: bool,
    waited: bool,
    wrong: bool,
    approved: bool,
    could_not_save: bool,
    states: usize,
    steps: u64,
}

fn pass_walk(b: Boot, seen_all: &mut PassSeen) {
    let mut seen: BTreeSet<PKey> = BTreeSet::new();
    let mut queue: VecDeque<Vec<PE>> = VecDeque::new();
    seen.insert(pkey(&boot(b)));
    queue.push_back(Vec::new());
    while let Some(path) = queue.pop_front() {
        for &e in &PASS_EVENTS {
            let mut w = boot(b);
            for &p in &path {
                papply(&mut w, p);
            }
            let pre = pkey(&w);
            let (unlocks, sets) = (w.block.unlocks, w.block.sets);
            let out = papply(&mut w, e);
            let post = pkey(&w);
            let said_open = w.block.said_open;
            let ctx = || format!("{b:?} {path:?}\n{pre:?}\n--{e:?}-->\n{post:?}");
            seen_all.steps += 1;

            // Locked means the pad asks for the passcode and nothing else:
            // no key takes it away (CANCEL is not one of its keys).
            if post.locked {
                assert_eq!(post.step, "Some(Unlock)", "{}", ctx());
            }
            // The lock opens in two ways only: the key block said the
            // passcode typed was right, or a finger on a volume that the
            // passcode already opened, with no passcode check running.
            if pre.locked && !post.locked {
                let by_passcode = e == PE::Work && said_open && pre.busy;
                let by_finger = e == PE::Finger && pre.opened && pre.step == "Some(Unlock)" && !pre.busy && out.said == Some(true);
                assert!(by_passcode || by_finger, "{}", ctx());
                seen_all.by_passcode |= by_passcode;
                seen_all.by_finger |= by_finger;
            }
            if out.acts & UNLOCKED != 0 {
                assert!(e == PE::Work && said_open && pre.locked && !post.locked, "{}", ctx());
            }
            // The volume opens only when the key block says so, and stays
            // open. What it switched on is off until then.
            if !pre.opened && post.opened {
                assert!(e == PE::Work && said_open, "{}", ctx());
            }
            assert!(post.opened || !pre.opened, "{}", ctx());
            if !post.opened {
                assert_eq!(post.switches, [false; 3], "{}", ctx());
            }
            // A key block that cannot be read: locked for good.
            if matches!(b, Boot::Closed | Boot::Unsure) {
                assert!(post.locked && !post.opened && post.stored == "Damaged", "{}", ctx());
            }
            // With a passcode, lock locks.
            if e == PE::Lock {
                assert_eq!(out.said, Some(post.stored != "None"), "{}", ctx());
                assert_eq!(post.locked, post.stored != "None", "{}", ctx());
            }
            if e == PE::Idle && out.said == Some(true) {
                assert!(post.locked, "{}", ctx());
            }
            // While locked nothing else is begun: no change of the
            // passcode, nothing approved.
            if pre.locked && matches!(e, PE::BeginSet | PE::BeginOff | PE::Approve) {
                assert_eq!(out.said, Some(false), "{}", ctx());
                assert_eq!(pre, post, "{}", ctx());
            }
            // The key block is asked only when a check is finished.
            if w.block.unlocks != unlocks || w.block.sets != sets {
                assert!(e == PE::Work && pre.busy, "{}", ctx());
            }
            // The passcode is set, changed or removed only with the one in
            // effect (the block refuses and marks any other), on a phone
            // that is not locked.
            assert!(!w.block.bad_set, "{}", ctx());
            if pre.secret != post.secret || pre.block_salt != post.block_salt {
                assert!(e == PE::Work && !pre.locked && out.acts & CHANGED != 0, "{}", ctx());
                match (pre.secret, post.secret) {
                    (None, Some(_)) => seen_all.set_first = true,
                    (Some(_), None) => {
                        // (gone with the passcode)
                        assert!(!post.switches[2], "{}", ctx());
                        seen_all.removed = true;
                    }
                    _ => seen_all.changed = true,
                }
            }
            if out.acts & CHANGED != 0 {
                assert!(e == PE::Work && w.block.sets > sets, "{}", ctx());
            }
            // What was asked to be approved is approved by the right
            // passcode alone.
            if out.acts & APPROVED != 0 {
                assert!(e == PE::Work && said_open && pre.step.starts_with("Some(Approve"), "{}", ctx());
                seen_all.approved = true;
            }
            // Before the delay is over nothing typed is checked.
            let checks = matches!(pre.step.as_str(), "Some(Unlock)" | "Some(Current(true))" | "Some(Current(false))") || pre.step.starts_with("Some(Approve");
            if matches!(e, PE::Type(_)) && checks && !pre.busy {
                assert_eq!(post.busy, pre.now >= pre.not_before && pre.stored.starts_with("Set"), "{}", ctx());
                if pre.now < pre.not_before {
                    assert_eq!(post.note, "WAIT", "{}", ctx());
                    seen_all.waited = true;
                }
            }
            // What is typed is gone from the pad once it is given.
            assert_eq!(post.digits, 0, "{}", ctx());
            seen_all.wrong |= post.note == "WRONG PASSCODE";
            seen_all.could_not_save |= post.note == "CANNOT SAVE - TRY AGAIN";

            if seen.insert(post) {
                let mut next = path.clone();
                next.push(e);
                queue.push_back(next);
            }
        }
    }
    seen_all.states += seen.len();
}

/// Every state `Pass` reaches from each way a phone starts, with two
/// passcodes typed whole, one typed short, and the key block answering as
/// Storage's does. Bound: the passcodes are these two of four digits, time
/// is one of two moments (now, and later than any delay), and the block
/// counts at most five failures (the first delay).
#[test]
fn pass_every_state_every_event() {
    let mut seen = PassSeen::default();
    for b in BOOTS {
        pass_walk(b, &mut seen);
    }
    assert!(seen.by_passcode && seen.by_finger, "the walk never unlocked");
    assert!(seen.changed && seen.removed && seen.set_first, "the walk never changed the passcode");
    assert!(seen.waited && seen.wrong && seen.approved && seen.could_not_save);
    assert!(seen.states > 200, "only {} states", seen.states);
    println!("pass: {} states, {} steps", seen.states, seen.steps);
}

// ---------------------------------------------------------------------
// 4. Ui: which overlay is up, and how a prompt is answered.
// ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UE {
    /// The runtime asks for app 5's microphone prompt, or app 6's camera.
    AskA,
    AskB,
    /// The runtime withdraws app 5's prompt, or whichever is up.
    Withdraw5,
    WithdrawAny,
    Lock,
    /// The overlay now up was drawn (server.rs calls `arm` then).
    Arm,
    /// QUIET_NS go by with no touch.
    Wait,
    /// A touch sample a millisecond on: finger down or up, on DENY (0), on
    /// ALLOW (1) or beside both (2).
    Touch(bool, u8),
}
const UI_EVENTS: [UE; 13] = [
    UE::AskA,
    UE::AskB,
    UE::Withdraw5,
    UE::WithdrawAny,
    UE::Lock,
    UE::Arm,
    UE::Wait,
    UE::Touch(true, 0),
    UE::Touch(true, 1),
    UE::Touch(true, 2),
    UE::Touch(false, 0),
    UE::Touch(false, 1),
    UE::Touch(false, 2),
];

fn shown(e: UE) -> trusted::Ask {
    match e {
        UE::AskA => trusted::Ask::new(5, CAP_MIC, b"compass", true),
        _ => trusted::Ask::new(6, CAP_CAMERA, b"lens", true),
    }
}

/// Where the finger is: the middle of a prompt's button, or the top left.
fn point(target: u8) -> (i32, i32) {
    if target > 1 {
        return (10, 300);
    }
    let r = trusted::prompt_rect(target);
    ((r[0] + r[2] / 2) as i32, (r[1] + r[3] / 2) as i32)
}

/// The screen and the finger, with what a person watching would know: is
/// the prompt that is up one that was drawn, since when has nothing touched
/// the glass, and which of its buttons is the finger on since it came down
/// after that wait.
struct Glass {
    ui: Ui,
    now: u64,
    held: bool,
    /// The overlay Display last saw (server.rs `shown`).
    seen: Mode,
    /// The prompt that is up was painted whole (server.rs `prompt_armed`).
    drawn: bool,
    since: u64,
    press: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    NoPasscode,
    Unlocked,
    Locked,
}

fn glass(start: Start) -> Glass {
    let mut ui = Ui::new();
    if start != Start::NoPasscode {
        ui.pass.stored = Stored::Set { salt: SALT0, iterations: 1, alnum: false };
    }
    if start == Start::Locked {
        assert!(ui.pass.lock());
    }
    let seen = ui.mode();
    Glass { ui, now: T0, held: false, seen, drawn: false, since: T0, press: None }
}

#[derive(Default)]
struct UiSeen {
    allowed: bool,
    denied: bool,
    paths: u64,
}

/// One event. With `judge`, the step is held against the rules; without,
/// it is only replayed. True: the event changed nothing at all, so what
/// follows it was walked already from the state before.
fn uapply(g: &mut Glass, e: UE, judge: bool, seen: &mut UiSeen, path: &[UE]) -> bool {
    let mode = g.ui.mode();
    let (prompt, answer, locked, step) = (g.ui.prompt, g.ui.answer, g.ui.pass.locked, g.ui.pass.step);
    let ctx = |g: &Glass| format!("{path:?} then {e:?}: mode {mode:?} -> {:?}, prompt {:?} -> {:?}, answer {answer:?} -> {:?}", g.ui.mode(), prompt.map(|p| p.pid), g.ui.prompt.map(|p| p.pid), g.ui.answer);
    // The button a touch may fire, by what was watched.
    let mut may_fire: Option<u8> = None;
    let mut same = false;
    match e {
        UE::AskA | UE::AskB => {
            let a = shown(e);
            let took = g.ui.ask(a);
            if judge {
                match prompt {
                    // A prompt that is up is not replaced, and not changed.
                    Some(p) => {
                        assert_eq!(g.ui.prompt, Some(p), "{}", ctx(g));
                        assert_eq!(took, p == a && !locked && step.is_none(), "{}", ctx(g));
                    }
                    // None is raised on a locked phone or over the pad.
                    None => {
                        assert_eq!(took, !locked && step.is_none(), "{}", ctx(g));
                        assert_eq!(g.ui.prompt, took.then_some(a), "{}", ctx(g));
                    }
                }
            }
            same = g.ui.prompt == prompt;
        }
        UE::Withdraw5 | UE::WithdrawAny => {
            let gone = g.ui.withdraw(if e == UE::Withdraw5 { 5 } else { 0 });
            if judge {
                assert_eq!(gone, prompt.is_some_and(|p| e == UE::WithdrawAny || p.pid == 5), "{}", ctx(g));
                assert_eq!(g.ui.prompt, if gone { None } else { prompt }, "{}", ctx(g));
            }
            same = !gone;
        }
        UE::Lock => {
            let was = g.ui.pass.locked;
            let has = g.ui.pass.lock();
            if judge {
                assert_eq!(g.ui.pass.locked, has, "{}", ctx(g));
            }
            same = was == g.ui.pass.locked;
        }
        // server.rs `arm_painted_prompt`: once, when the prompt is painted.
        UE::Arm => {
            if mode == Mode::Prompt && !g.drawn {
                g.ui.arm(g.now, g.held);
                g.drawn = true;
                g.since = g.now;
                g.press = None;
            } else {
                same = true;
            }
        }
        UE::Wait => g.now += QUIET_NS,
        UE::Touch(down, target) => {
            g.now += 1_000_000;
            let button = (target <= 1).then_some(target);
            if mode == Mode::Prompt && g.drawn {
                match (down, g.held) {
                    (true, false) => {
                        g.press = button.filter(|_| g.now - g.since >= QUIET_NS);
                        g.since = g.now;
                    }
                    (true, true) => {
                        if button != g.press {
                            g.press = None;
                        }
                    }
                    (false, true) => {
                        may_fire = g.press.take().filter(|p| Some(*p) == button);
                        g.since = g.now;
                    }
                    (false, false) => {}
                }
            } else {
                g.press = None;
            }
            g.held = down;
            let (x, y) = point(target);
            // server.rs `system_touch`: a prompt not painted yet gets no touch.
            let acts = if mode == Mode::Prompt && !g.drawn { 0 } else { g.ui.touch(x, y, down, g.now) };
            if judge && mode == Mode::App {
                // With no overlay up the touch is not the trusted UI's.
                assert_eq!(acts, 0, "{}", ctx(g));
                assert!(g.ui.prompt == prompt && g.ui.pass.step == step, "{}", ctx(g));
            }
        }
    }
    // server.rs `settle`, which runs after every request and every touch:
    // another overlay than the one last seen is armed afresh, and a prompt
    // among them counts as not painted.
    if g.ui.mode() != g.seen {
        g.seen = g.ui.mode();
        g.ui.arm(g.now, g.held || g.ui.taps.held);
        g.drawn = false;
        g.press = None;
    }
    // A prompt that went is not on the glass.
    if g.ui.prompt != prompt {
        assert!(!g.drawn, "{}", ctx(g));
    }
    if judge {
        // G5. An answer is made only by a finger lifting on a button of the
        // prompt that is up and was drawn, having come down on that button
        // after QUIET_NS without a touch, and it is the answer of that
        // button for that prompt's app.
        if g.ui.answer != answer {
            let Some(b) = may_fire else { panic!("an answer no finger gave: {}", ctx(g)) };
            let p = prompt.expect("an answer with no prompt up");
            assert!(mode == Mode::Prompt && !locked && step.is_none(), "{}", ctx(g));
            assert_eq!(g.ui.answer, Some((p.pid, b == ALLOW)), "{}", ctx(g));
            assert_eq!(g.ui.answer_cap, p.cap, "{}", ctx(g));
            assert_eq!(g.ui.prompt, None, "{}", ctx(g));
            seen.allowed |= b == ALLOW;
            seen.denied |= b == DENY;
        }
        // A prompt goes by its answer or by the runtime withdrawing it.
        if prompt.is_some() && g.ui.prompt != prompt {
            assert!(g.ui.prompt.is_none(), "{}", ctx(g));
            assert!(g.ui.answer != answer || matches!(e, UE::Withdraw5 | UE::WithdrawAny), "{}", ctx(g));
        }
        // G7. Locked: the lock screen is what is up, whatever was asked
        // before, nothing is answered, and nothing here unlocks (the key
        // block is never asked in this walk).
        if locked {
            assert!(g.ui.pass.locked, "{}", ctx(g));
            assert_eq!(g.ui.mode(), Mode::Lock, "{}", ctx(g));
            assert_eq!(g.ui.answer, answer, "{}", ctx(g));
            assert_eq!(g.ui.pass.step, Some(Step::Unlock), "{}", ctx(g));
        }
        seen.paths += 1;
    }
    same
}

fn ui_walk(start: Start, path: &mut Vec<UE>, depth: usize, seen: &mut UiSeen) {
    if depth == 0 {
        return;
    }
    for &e in &UI_EVENTS {
        // Twice as long without a touch is the same as once: the waits are
        // only ever compared from below.
        if e == UE::Wait && path.last() == Some(&e) {
            continue;
        }
        let mut g = glass(start);
        for (n, &p) in path.iter().enumerate() {
            uapply(&mut g, p, false, seen, &path[..n]);
        }
        let same = uapply(&mut g, e, true, seen, path);
        if same {
            continue;
        }
        path.push(e);
        ui_walk(start, path, depth - 1, seen);
        path.pop();
    }
}

/// Every sequence of `UI_DEPTH` events on a phone with a passcode that is
/// not locked, and of one fewer on a locked phone and on one with no
/// passcode. Bound: two apps' prompts, three places for the finger, time
/// moving by a millisecond a touch or by QUIET_NS.
///
/// `Ui` is driven as system/compositor/server.rs drives it, and three of
/// its lines are modelled here, not proved (they are not in a file that
/// builds alone): `settle` arms afresh whenever the overlay is another one
/// than it last saw, and runs after every request and touch; `system_touch`
/// hands a prompt no touch before `arm_painted_prompt` armed it; and the
/// sheet for a screen capture (`snapshot_prompt`) is judged by server.rs
/// itself, which returns before `Ui::touch`. The tests at the end of this
/// file show that `Ui` alone no longer needs the first or the third: a new
/// prompt is not armed until `arm`, and no touch under the sheet answers.
const UI_DEPTH: usize = 7;
#[test]
fn ui_prompt_answer_and_lock_every_sequence() {
    let mut seen = UiSeen::default();
    ui_walk(Start::Unlocked, &mut Vec::new(), UI_DEPTH, &mut seen);
    assert!(seen.allowed && seen.denied, "the walk never answered a prompt");
    ui_walk(Start::NoPasscode, &mut Vec::new(), UI_DEPTH - 1, &mut seen);
    ui_walk(Start::Locked, &mut Vec::new(), UI_DEPTH - 1, &mut seen);
    println!("ui: {} sequences judged", seen.paths);
}

/// What `Ui::ask` takes: only a capability a prompt has words for (or a
/// pairing, or one of the system's own questions), never for pid 0.
#[test]
fn ui_ask_takes_only_known_questions() {
    for bit in 0..32 {
        let cap = 1u32 << bit;
        let known = trusted::cap_words(cap).is_some() || cap == trusted::CAP_PAIR || trusted::is_system_cap(cap);
        let mut ui = Ui::new();
        assert_eq!(ui.ask(trusted::Ask::new(5, cap, b"x", true)), known, "bit {bit}");
        assert_eq!(ui.prompt.is_some(), known);
        let mut ui = Ui::new();
        assert!(!ui.ask(trusted::Ask::new(0, cap, b"x", true)), "pid 0, bit {bit}");
        // Two bits at once are no capability.
        let mut ui = Ui::new();
        assert!(!ui.ask(trusted::Ask::new(5, cap | 1 << ((bit + 1) % 32), b"x", true)), "bit {bit} and the next");
    }
}

// ---------------------------------------------------------------------
// 5. The rules without state.
// ---------------------------------------------------------------------

/// With USB access off, a phone that was set up (a passcode, or a paired
/// Mac) or whose /data is not open takes nothing from the cable, and one
/// nobody set up takes only its two publishing keys, each whole and once.
#[test]
fn usb_install_off_takes_only_the_first_keys_of_a_new_phone() {
    let names = ["data/.publish-key", "data/.publish-code", "data/.grants", "data/agent", "apps/home", "data/.publish-key2", ""];
    let spans = [(0, 65), (65, 0), (0, 64), (0, 66), (1, 65), (0, 0), (65, 1), (64, 1), (130, 0)];
    for name in names {
        for (offset, len) in spans {
            for bits in 0u8..64 {
                let s = UsbState { on: bits & 1 != 0, pin_set: bits & 2 != 0, opened: bits & 4 != 0, paired: bits & 8 != 0, key_there: bits & 16 != 0, same_key: bits & 32 != 0 };
                let took = usb_install(name, offset, len, s);
                if s.on {
                    assert!(took);
                    continue;
                }
                let key = matches!(name, "data/.publish-key" | "data/.publish-code");
                if s.pin_set || s.paired || !s.opened || !key {
                    assert!(!took, "{name} {offset} {len} {bits:06b}");
                }
                if took {
                    // The whole key, where none is or the same one, or the
                    // empty block that ends it.
                    assert!((offset, len) == (65, 0) || (offset, len) == (0, 65) && (!s.key_there || s.same_key), "{name} {offset} {len} {bits:06b}");
                }
            }
        }
    }
}

/// The lock screen's line about notifications is their count and nothing of
/// what they say or who sent them.
#[test]
fn notes_summary_is_the_count_alone() {
    for n in 0..=10usize {
        let (mut a, mut b) = (Notes::default(), Notes::default());
        for k in 0..n {
            a.post("Bank", false, &format!("code {k}"));
            b.post("Mail\tx", true, "something\nelse");
        }
        assert_eq!(a.summary(), b.summary());
        let kept = n.min(8);
        assert_eq!(a.list.len(), kept);
        match kept {
            0 => assert_eq!(a.summary(), ""),
            1 => assert_eq!(a.summary(), "1 NOTIFICATION"),
            k => assert_eq!(a.summary(), format!("{k} NOTIFICATIONS")),
        }
        // An installed app's line is marked, and is one line of two fields.
        for line in &b.list {
            assert!(line.starts_with("INSTALLED "));
            assert_eq!(line.matches('\t').count(), 1);
            assert_eq!(line.matches('\n').count(), 1);
        }
    }
}

/// The power key under system UI: every press in every context (the Kani
/// harness kani_states_power_key_covered_never_voice_or_hold says the same).
#[test]
fn power_key_covered_never_voice_or_hold() {
    for press in [Press::Short, Press::Double, Press::Long] {
        for bits in 0u8..128 {
            let c = KeyContext { awake: bits & 1 != 0, covered: bits & 2 != 0, shortcut: bits & 4 != 0, mac: bits & 8 != 0, voice_on: bits & 16 != 0, waking: bits & 32 != 0, session: bits & 64 != 0 };
            let a = action(press, c);
            // An app's live session: no press ends it, and only it mutes (docs/app-sessions.md).
            if c.session && c.voice_on {
                assert!(a != KeyAction::EndAndSleep && a != KeyAction::ToggleVoice, "{press:?} {bits:07b}");
            }
            if a == KeyAction::Mute {
                assert!(c.session && c.voice_on && c.awake, "{press:?} {bits:07b}");
            }
            if c.covered {
                assert!(a != KeyAction::ToggleVoice && a != KeyAction::Hold, "{press:?} {bits:06b}");
            }
            if press == Press::Short && !c.awake {
                assert_eq!(a, KeyAction::Wake);
            }
        }
    }
}

/// The microphone under each overlay, for a few reader counts (Kani has
/// every count: kani_states_mic_resume_needs_reader_and_app_or_lock_listener).
#[test]
fn mic_resumes_only_with_a_reader_and_no_overlay_or_a_lock_listener() {
    for readers in [0u32, 1, 2, u32::MAX] {
        for word in 0u32..16 {
            for listener in [false, true] {
                let mode = Mode::from(word);
                let resume = mic_policy::may_resume_mic(readers, mode as u32, listener);
                assert_eq!(resume, readers > 0 && (mode == Mode::App || mode == Mode::Lock && listener), "{readers} {mode:?} {listener}");
                assert_eq!(mic_policy::keep_mic_on_ui_switch(mode as u32, listener), mode == Mode::Lock && listener);
            }
        }
    }
    for bits in 0u8..4 {
        let (system, mic) = (bits & 1 != 0, bits & 2 != 0);
        assert_eq!(mic_policy::allow_background_mic(system, mic), system && mic);
        assert_eq!(mic_policy::mic_fd_revoked(system, mic), system || !mic);
    }
}

// ---------------------------------------------------------------------
// 6. What did not hold before the fixes, and holds now.
// ---------------------------------------------------------------------

/// `Consent`'s list is a cache of 32 answers (sysui.rs). The 33rd takes the
/// place of the oldest grant while one is held, not of a denial, so the
/// first no is still there after 32 more answers for other apps.
#[test]
fn consent_answer_is_kept_for_the_boot() {
    let mut c = Consent::default();
    assert_eq!(c.request(1, "first", Cap::MIC, true, false), Decision::Prompt);
    c.answer(false);
    for n in 0..32u32 {
        let owner = format!("app{n}");
        assert_eq!(c.request(100 + n, &owner, Cap::NET, true, false), Decision::Prompt);
        c.answer(true);
    }
    assert_eq!(c.decided("first", Cap::MIC), Some(false), "the first answer was dropped");
    assert_eq!(c.request(1, "first", Cap::MIC, true, false), Decision::Deny);
    // The grant that made room was the oldest one, and the newest are held.
    assert_eq!(c.decided("app0", Cap::NET), None);
    assert_eq!(c.decided("app1", Cap::NET), Some(true));
    assert_eq!(c.decided("app31", Cap::NET), Some(true));
}

/// Grants and denials mixed, many more than the list holds, and fewer than
/// 32 denials: everybody is asked, every denial given is still held at the
/// end, whatever came after it, and only grants were given up, oldest first.
#[test]
fn consent_gives_up_grants_before_a_denial() {
    let mut c = Consent::default();
    let mut denied = Vec::new();
    let mut granted = Vec::new();
    for n in 0..200u32 {
        let owner = format!("app{n}");
        let allow = n % 7 != 0;
        assert_eq!(c.request(n + 1, &owner, Cap::MIC, true, false), Decision::Prompt, "app{n} was not asked");
        c.answer(allow);
        if allow { granted.push(owner) } else { denied.push(owner) }
        for d in &denied {
            assert_eq!(c.decided(d, Cap::MIC), Some(false), "after app{n}: the no to {d} was dropped");
        }
        // The grants held are the newest ones.
        let room = 32 - denied.len();
        for (k, g) in granted.iter().rev().enumerate() {
            assert_eq!(c.decided(g, Cap::MIC), (k < room).then_some(true), "after app{n}: {g}");
        }
    }
    assert_eq!(denied.len(), 29);
}

/// 32 denials are held. The 33rd app is asked as any is, with no silent
/// refusal, and its answer takes the place of the oldest denial. So
/// `Consent` alone forgets that denial, and asked alone it would raise the
/// prompt for that app again. On the phone it is not asked alone: the
/// grants book holds the denial and is asked first (manifest.rs
/// `app_decision` and `record_consent`), which the host test
/// `policy::a_denial_consent_no_longer_holds_is_still_the_grants_books`
/// states.
#[test]
fn consent_full_of_denials_gives_up_the_oldest_denial() {
    let mut c = Consent::default();
    for n in 0..32u32 {
        assert_eq!(c.request(n + 1, &format!("app{n}"), Cap::MIC, true, false), Decision::Prompt);
        c.answer(false);
    }
    // Asked as normal, and nothing is lost before the answer.
    assert_eq!(c.request(99, "late", Cap::CAMERA, true, false), Decision::Prompt);
    assert!(c.prompt.is_some());
    assert!((0..32u32).all(|n| c.decided(&format!("app{n}"), Cap::MIC) == Some(false)));
    c.answer(false);
    assert_eq!(c.decided("late", Cap::CAMERA), Some(false));
    // The oldest denial went, and only that one.
    assert_eq!(c.decided("app0", Cap::MIC), None);
    assert!((1..32u32).all(|n| c.decided(&format!("app{n}"), Cap::MIC) == Some(false)));
    // A grant among them is the next to go, before any denial.
    assert_eq!(c.request(98, "later", Cap::CAMERA, true, false), Decision::Prompt);
    c.answer(true);
    assert_eq!((c.decided("app1", Cap::MIC), c.decided("later", Cap::CAMERA)), (None, Some(true)));
    assert_eq!(c.request(97, "last", Cap::CAMERA, true, false), Decision::Prompt);
    c.answer(false);
    assert_eq!((c.decided("later", Cap::CAMERA), c.decided("app2", Cap::MIC), c.decided("last", Cap::CAMERA)), (None, Some(false), Some(false)));
    // `Consent` alone would ask app0 again: its list no longer holds that no.
    assert_eq!(c.request(1, "app0", Cap::MIC, true, false), Decision::Prompt);
}

/// `Ui` alone, with no `arm` between two prompts: the first is drawn and
/// armed, the runtime withdraws it and raises another app's, and a finger
/// comes down at once. The second was never drawn and has no quiet time of
/// its own, so the touch answers nothing: `ask` takes the arming away with
/// the prompt it puts up. Armed itself, the second is answered as any is.
#[test]
fn ui_alone_a_prompt_raised_in_place_of_another_is_armed_afresh() {
    let mut ui = Ui::new();
    assert!(ui.ask(trusted::Ask::new(5, CAP_MIC, b"compass", true)));
    ui.arm(T0, false);
    let t = T0 + QUIET_NS;
    assert!(ui.withdraw(5));
    assert!(ui.ask(trusted::Ask::new(6, CAP_CAMERA, b"lens", true)));
    let (x, y) = point(ALLOW);
    ui.touch(x, y, true, t);
    ui.touch(x, y, false, t + 1_000_000);
    assert_eq!(ui.answer, None, "answered a prompt never armed");
    assert!(ui.prompt.is_some());
    // Asking for the same prompt again is no new prompt and takes no arming away.
    ui.arm(t + 2_000_000, false);
    assert!(ui.ask(trusted::Ask::new(6, CAP_CAMERA, b"lens", true)));
    let t = t + 2_000_000 + QUIET_NS;
    ui.touch(x, y, true, t);
    ui.touch(x, y, false, t + 1_000_000);
    assert_eq!(ui.answer, Some((6, true)));
}

/// A prompt raised while the sheet for a screen capture is up, armed for
/// the sheet: when the sheet goes, the sheet's arming is not the prompt's.
#[test]
fn ui_alone_a_prompt_raised_under_the_capture_sheet_is_not_armed_by_the_sheet() {
    let mut ui = Ui::new();
    ui.snapshot_prompt = true;
    ui.arm(T0, false);
    assert!(ui.ask(trusted::Ask::new(5, CAP_MIC, b"compass", true)));
    ui.snapshot_prompt = false;
    let (x, y) = point(ALLOW);
    let t = T0 + QUIET_NS;
    ui.touch(x, y, true, t);
    ui.touch(x, y, false, t + 1_000_000);
    assert_eq!(ui.answer, None);
    assert!(ui.prompt.is_some());
}

/// `Ui::touch` under the sheet for a screen capture, with an app's prompt
/// beneath it: nothing is answered and nothing is a key, whatever the
/// finger does and wherever. The sheet is judged by server.rs itself.
#[test]
fn ui_touch_under_the_capture_sheet_answers_no_app_prompt() {
    let mut ui = Ui::new();
    assert!(ui.ask(trusted::Ask::new(5, CAP_MIC, b"compass", true)));
    ui.snapshot_prompt = true;
    ui.arm(T0, false);
    let t = T0 + QUIET_NS;
    for target in [ALLOW, DENY, 2] {
        let (x, y) = point(target);
        assert_eq!(ui.touch(x, y, true, t), 0);
        assert_eq!(ui.touch(x, y, false, t + 1_000_000), 0);
        assert_eq!(ui.answer, None, "answered beneath the sheet");
        assert!(ui.prompt.is_some());
    }
    // The sheet gone and the prompt armed for itself, it is answered.
    ui.snapshot_prompt = false;
    ui.arm(t + 2_000_000, false);
    let (x, y) = point(DENY);
    let t = t + 2_000_000 + QUIET_NS;
    ui.touch(x, y, true, t);
    ui.touch(x, y, false, t + 1_000_000);
    assert_eq!(ui.answer, Some((5, false)));
}
