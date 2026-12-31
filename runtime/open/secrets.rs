//! The system's own secrets in Storage's credential vault: the saved Wi-Fi
//! networks, the Agent's identity and the WireGuard profile.
//!
//! Each is one file only the runtime can read (a dot name in /data): a fresh
//! 32-byte key that Storage wrapped (services/storage/credential, the `System`
//! class), and the secret sealed with that key. The wrapper opens on this
//! phone's volume alone, under its own name alone, and as soon as the volume
//! is open: after a restart that is before anything is unlocked on a phone
//! with no passcode, and with the first passcode on a phone that has one
//! (/data itself is closed until then). So Wi-Fi rejoins as it always did.
//!
//! The programs that own them (`credential_runtime.rs` decides who asks) get
//! the bytes with `load` and hand them back with `save`; nothing else has them.
//!
//! **The plain file.** Phones from before this have the secret in the open
//! (`plain`). The one rule that makes every step safe to cut: *a plain copy,
//! where there is one, is the secret; the sealed one counts only without it.*
//!   - `migrate` writes the sealed file, waits for the commit, reads it back
//!     and opens it, and only then removes the plain one. Power lost anywhere
//!     before that removal leaves the plain copy in charge, and it starts over.
//!   - `restore` goes the other way for a system from before this: the plain
//!     file first, committed and read back, then the sealed one goes. Whatever
//!     the older system changes or deletes is what counts afterwards.
//!   - A system that is only being tried migrates nothing (`hold`): if the
//!     phone goes back by itself, the older system finds its files untouched.
use super::data::{self, writeback::{proto::Req, Port}};
use super::entropy::Drbg;
use super::Files;
use crate::log;
use alloc::string::String;
use alloc::vec::Vec;

#[path = "../../services/storage/credential/mod.rs"]
pub mod credential;
#[path = "../../system/sentinel/seal.rs"]
mod seal;
use credential::{binding::Binding, wire, KEY_BYTES, SEALED_BYTES};

const EIO: i32 = -5;
const ENOENT: i32 = -2;
const EINVAL: i32 = -22;
/// The most one secret may be (a network with an 802.1X certificate is 12 KB of hex).
pub const MAX: usize = 256 * 1024;
const HEADER: &str = "violet-secret 1\n";
/// How long after boot the first `tick` waits, and between tries after that.
const FIRST_NS: u64 = 20_000_000_000;
const AGAIN_NS: u64 = 60_000_000_000;
/// A build that puts the plain files back at boot and leaves them there: the
/// way back to a system from before this where the phone cannot be asked to.
const KEEP_PLAIN: bool = option_env!("VIOLET_SECRETS_PLAIN").is_some();

pub struct Secret {
    pub owner: &'static str,
    slot: &'static str,
    pub sealed: &'static str,
    pub plain: &'static str,
    /// The secret is one line of the plain file, after this word; the rest of
    /// that file is not secret and stays.
    line: Option<&'static str>,
}
pub static NETWORKS: Secret = Secret { owner: "settings", slot: "networks", sealed: "/data/.vault-networks", plain: "/data/networks", line: None };
pub static AGENT: Secret = Secret { owner: "agent", slot: "identity", sealed: "/data/.vault-agent", plain: "/data/agent", line: Some("seed ") };
pub static WIREGUARD: Secret = Secret { owner: "wireguard", slot: "profile", sealed: "/data/.vault-wireguard", plain: "/data/wireguard.conf", line: None };
pub static ALL: [&Secret; 3] = [&NETWORKS, &AGENT, &WIREGUARD];

pub fn of(owner: &str) -> Option<&'static Secret> {
    ALL.into_iter().find(|s| s.owner == owner)
}

// ---- Storage ----

/// One credential request to Storage. The answer leaves no copy in the window.
pub fn credential_call(op: u32, epoch: u32, payload: &[u8], expected: usize) -> Option<(u32, Vec<u8>)> {
    let mut port = data::Storage(0);
    let answer = port.call(&Req { op, epoch, ..Req::default() }, b"", payload);
    let bytes = port.data();
    let fits = answer.status == 0 && answer.epoch != 0 && (epoch == 0 || answer.epoch == epoch)
        && answer.value == 0 && !answer.more && bytes.len() == expected;
    let result = fits.then(|| (answer.epoch, Vec::from(bytes)));
    data::wipe_credential_window();
    result
}
fn vault(s: &Secret, op: u32, value: &[u8], expected: usize) -> Option<Vec<u8>> {
    let binding = Binding::system(s.owner, s.slot).ok()?;
    let mut packet = [0u8; wire::MAX_REQUEST];
    let n = wire::encode_request(&mut packet, 0, op, &binding, value).ok()?;
    let out = credential_call(op, 0, &packet[credential::proto::HEAD..n], expected);
    credential::wipe(&mut packet);
    out.map(|(_, bytes)| bytes)
}

// ---- the two files ----

/// A file, or None where there is none; EIO if that cannot be told now (a
/// fault in the file bridge, a volume still closed).
fn file(fs: &Files, path: &str) -> Result<Option<Vec<u8>>, i32> {
    if let Some(d) = fs.with(path, |d| Vec::from(d)) {
        return Ok(Some(d));
    }
    if absent(fs, path) { Ok(None) } else { Err(EIO) }
}
fn absent(fs: &Files, path: &str) -> bool {
    #[cfg(any(target_arch = "aarch64", not(target_os = "none")))]
    return fs.absent(path);
    // (AArch32: the runtime holds /data itself, so no answer can fail.)
    #[cfg(all(target_os = "none", not(target_arch = "aarch64")))]
    return fs.stat(path).is_none();
}
fn write(fs: &mut Files, path: &str, bytes: &[u8], now: u32) -> Result<(), i32> {
    if fs.replace(path, bytes, now) && data::sync(fs) { Ok(()) } else { Err(EIO) }
}
fn remove(fs: &mut Files, path: &str) -> Result<(), i32> {
    if absent(fs, path) {
        return Ok(());
    }
    fs.unlink(path, false)?;
    if data::sync(fs) { Ok(()) } else { Err(EIO) }
}

fn plain(fs: &Files, s: &Secret) -> Result<Option<Vec<u8>>, i32> {
    let Some(whole) = file(fs, s.plain)? else { return Ok(None) };
    let Some(word) = s.line else { return Ok(Some(whole)) };
    let found = whole.split(|&b| b == b'\n').find_map(|l| l.strip_prefix(word.as_bytes()));
    Ok(found.map(|v| v.trim_ascii()).filter(|v| !v.is_empty()).map(Vec::from))
}
/// Write the plain copy, or take it away (None).
fn set_plain(fs: &mut Files, s: &Secret, secret: Option<&[u8]>, now: u32) -> Result<(), i32> {
    let Some(word) = s.line else {
        return match secret {
            Some(d) => write(fs, s.plain, d, now),
            None => remove(fs, s.plain),
        };
    };
    let Some(whole) = file(fs, s.plain)?.or(secret.map(|_| Vec::new())) else { return Ok(()) };
    let mut next = Vec::with_capacity(whole.len() + 80);
    if let Some(d) = secret {
        next.extend_from_slice(word.as_bytes());
        next.extend_from_slice(d);
        next.push(b'\n');
    }
    for l in whole.split(|&b| b == b'\n').filter(|l| !l.is_empty() && !l.starts_with(word.as_bytes())) {
        next.extend_from_slice(l);
        next.push(b'\n');
    }
    if next == whole { Ok(()) } else { write(fs, s.plain, &next, now) }
}

fn sealed(fs: &Files, s: &Secret) -> Result<Option<Vec<u8>>, i32> {
    let Some(text) = file(fs, s.sealed)? else { return Ok(None) };
    open(s, &text).map(Some).ok_or(EIO)
}
fn open(s: &Secret, text: &[u8]) -> Option<Vec<u8>> {
    let mut lines = core::str::from_utf8(text).ok()?.strip_prefix(HEADER)?.lines();
    let mut key = vault(s, wire::VAULT_UNWRAP, lines.next()?.as_bytes(), KEY_BYTES)?;
    let out = seal::Sealer::new(key.as_slice().try_into().ok()?).open(s.slot, lines.next()?);
    credential::wipe(&mut key);
    out
}
/// Seal `secret` into its file and see that the file opens to it again.
fn set_sealed(fs: &mut Files, s: &Secret, secret: &[u8], rng: &mut Drbg, now: u32) -> Result<(), i32> {
    let mut key = [0u8; KEY_BYTES];
    if !rng.fill(&mut key) {
        return Err(EIO);
    }
    let wrapped = vault(s, wire::VAULT_WRAP, &key, SEALED_BYTES);
    let body = seal::Sealer::new(key).seal(s.slot, secret);
    credential::wipe(&mut key);
    let wrapped = wrapped.and_then(|w| String::from_utf8(w).ok()).ok_or(EIO)?;
    let text = [HEADER, &wrapped, "\n", &body, "\n"].concat();
    write(fs, s.sealed, text.as_bytes(), now)?;
    match sealed(fs, s)? {
        Some(d) if d == secret => Ok(()),
        _ => Err(EIO),
    }
}

// ---- what the runtime and the owners do with them ----

pub fn load(fs: &Files, s: &Secret) -> Result<Vec<u8>, i32> {
    match plain(fs, s)? {
        Some(d) => Ok(d),
        None => sealed(fs, s)?.ok_or(ENOENT),
    }
}
/// Whether there is anything, without opening it (an emptied list is no file).
pub fn any(fs: &Files, s: &Secret) -> bool {
    match plain(fs, s) {
        Ok(Some(d)) => !d.trim_ascii().is_empty(),
        Ok(None) => fs.stat(s.sealed).is_some(),
        Err(_) => false,
    }
}
/// The plain file is where the secret belongs now: it is there already, or
/// (`hold`) an older system may still come back and nothing was sealed yet.
pub fn is_plain(fs: &Files, s: &Secret, hold: bool) -> bool {
    !matches!(plain(fs, s), Ok(None)) || hold && absent(fs, s.sealed)
}
/// Keep `secret` instead of what was kept; nothing keeps nothing. An error
/// leaves the old one, or the new one, never neither.
pub fn save(fs: &mut Files, s: &Secret, secret: &[u8], hold: bool, rng: &mut Drbg, now: u32) -> Result<(), i32> {
    if secret.len() > MAX || s.line.is_some() && (secret.is_empty() || secret.contains(&b'\n')) {
        return Err(EINVAL);
    }
    if secret.is_empty() {
        remove(fs, s.sealed)?;
        return set_plain(fs, s, None, now);
    }
    if hold && absent(fs, s.sealed) {
        return set_plain(fs, s, Some(secret), now);
    }
    set_sealed(fs, s, secret, rng, now)?;
    set_plain(fs, s, None, now)
}
/// Move a plain secret into the vault. True: there was one, and it moved.
pub fn migrate(fs: &mut Files, s: &Secret, rng: &mut Drbg, now: u32) -> Result<bool, i32> {
    let Some(secret) = plain(fs, s)? else { return Ok(false) };
    save(fs, s, &secret, false, rng, now)?;
    Ok(true)
}
/// Put the plain file back for a system from before this.
pub fn restore(fs: &mut Files, s: &Secret, now: u32) -> Result<bool, i32> {
    if absent(fs, s.sealed) {
        return Ok(false);
    }
    if plain(fs, s)?.is_none() {
        let secret = sealed(fs, s)?.ok_or(EIO)?;
        set_plain(fs, s, Some(&secret), now)?;
        if plain(fs, s)?.as_deref() != Some(&secret[..]) {
            return Err(EIO);
        }
    }
    remove(fs, s.sealed)?;
    Ok(true)
}

// ---- when ----

struct State {
    /// The plain files were put back: they stay until the next start.
    held: bool,
    next_ns: u64,
}
#[cfg(target_os = "none")]
fn state() -> &'static mut State {
    // (The Open Runtime is one thread.)
    static mut STATE: State = State { held: false, next_ns: FIRST_NS };
    unsafe { &mut *core::ptr::addr_of_mut!(STATE) }
}
#[cfg(not(target_os = "none"))]
fn state() -> &'static mut State {
    std::thread_local!(static STATE: core::cell::UnsafeCell<State> = const { core::cell::UnsafeCell::new(State { held: false, next_ns: FIRST_NS }) });
    STATE.with(|s| unsafe { &mut *s.get() })
}
/// `trying`: whether the running system is on trial (update.rs `trying`; None: cannot be told).
pub fn hold(trying: Option<bool>) -> bool {
    state().held || trying != Some(false)
}
/// Put every plain file back and leave them until the restart (going back to
/// the system before, `update back-apply`; "@sys secrets plain" over USB).
pub fn put_back(fs: &mut Files, now: u32) -> bool {
    state().held = true;
    ALL.into_iter().fold(true, |ok, s| {
        let r = restore(fs, s, now);
        match r {
            Ok(true) => log!("secrets: {} is a plain file again", s.owner),
            Ok(false) => {}
            Err(e) => log!("secrets: {} could not be put back ({})", s.owner, e),
        }
        ok & r.is_ok()
    })
}
/// From the runtime's loop once /data is open: move what is still plain, a
/// while after boot; again later if it could not be done or is not to be yet.
/// `trying` is asked only when it is time.
pub fn tick(fs: &mut Files, rng: &mut Drbg, trying: impl FnOnce() -> Option<bool>, now_ns: u64, now: u32) {
    if now_ns < state().next_ns {
        return;
    }
    if KEEP_PLAIN {
        state().next_ns = if put_back(fs, now) { u64::MAX } else { now_ns + AGAIN_NS };
        return;
    }
    if state().held {
        state().next_ns = u64::MAX;
        return;
    }
    let mut done = trying() == Some(false);
    if done {
        for s in ALL {
            match migrate(fs, s, rng, now) {
                Ok(true) => log!("secrets: {} moved into the vault", s.owner),
                Ok(false) => {}
                Err(e) => {
                    log!("secrets: {} stays a plain file for now ({})", s.owner, e);
                    done = false;
                }
            }
        }
    }
    state().next_ns = if done { u64::MAX } else { now_ns + AGAIN_NS };
}
/// Emulator test images only (mod.rs, cfg files_fault_probe): a WireGuard
/// profile moved in, opened and put back, on the real kernel and Storage.
#[cfg(any(all(target_arch = "aarch64", files_fault_probe), not(target_os = "none")))]
pub fn probe(fs: &mut Files, rng: &mut Drbg) -> Option<bool> {
    const PROFILE: &[u8] = b"[Interface]\nPrivateKey = probe\n";
    let s = &WIREGUARD;
    if !(absent(fs, s.plain) && absent(fs, s.sealed)) {
        return None;
    }
    let ok = write(fs, s.plain, PROFILE, 0).is_ok()
        && migrate(fs, s, rng, 0) == Ok(true)
        && absent(fs, s.plain) && load(fs, s).as_deref() == Ok(PROFILE)
        && restore(fs, s, 0) == Ok(true)
        && absent(fs, s.sealed) && load(fs, s).as_deref() == Ok(PROFILE);
    Some(save(fs, s, b"", false, rng, 0).is_ok() && ok)
}
#[cfg(not(target_os = "none"))]
pub fn restarted() {
    *state() = State { held: false, next_ns: FIRST_NS };
}
