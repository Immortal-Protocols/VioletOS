//! A Mac offers a public point. Only Settings can authorize the exact
//! pairing and point displayed when the user opened the confirmation.
use super::{gpu, sha256, snapshot::Pairing, Runtime};
use alloc::{format, string::String, vec::Vec};

const FILE: &str = "/data/.game-key";
const SIZE: usize = 96 + 65;

#[derive(Default)]
pub(crate) struct Trust {
    offer: Option<[u8; SIZE]>,
    blocked: bool,
    pub(super) local_touch: Option<(u32, u64)>,
}

impl Trust {
    pub(super) fn take_touch(&mut self, pid: u32, now: u64) -> bool {
        self.local_touch.take().is_some_and(|(owner, at)| {
            owner == pid && now.checked_sub(at).is_some_and(|age| age <= 5_000_000_000)
        })
    }
}

fn parse_offer(pair: Pairing, id: &str, hex: &str) -> Option<[u8; SIZE]> {
    if id.as_bytes() != pair.0
        || hex.len() != 130
        || !hex.starts_with("04")
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut record = [0; SIZE];
    record[..96].copy_from_slice(&pair.0);
    for (i, byte) in record[96..].iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(record)
}

fn token(record: &[u8]) -> String {
    use core::fmt::Write;
    let mut out = String::new();
    // Show the same public-key fingerprint as the compiler, and bind
    // the rest of the response to the pairing generation as well.
    for b in sha256(&record[96..])[..6]
        .iter()
        .chain(&sha256(record)[..26])
    {
        let _ = write!(out, "{b:02x}");
    }
    out
}

impl Runtime {
    fn game_grant(&self, pair: Pairing) -> Option<Vec<u8>> {
        if self.game_trust.blocked {
            return None;
        }
        let data = self.screen_record(FILE, SIZE as u64).ok()??;
        if let Some(offered) = self.game_trust.offer {
            if offered[..96] == pair.0 && data != offered {
                return None;
            }
        }
        (data.len() == SIZE && data[..96] == pair.0 && data[96] == 4).then_some(data)
    }

    pub(super) fn developer_game_key(&self) -> Option<[u8; 65]> {
        let grant = self.game_grant(self.screenshot_pairing()?)?;
        grant[96..].try_into().ok()
    }

    fn disable_game_key(&mut self) -> bool {
        self.game_trust.blocked = true;
        gpu::revoke_developer_games();
        self.save_pairing_record(FILE, b"off")
    }

    pub(super) fn forget_game_key(&mut self) {
        self.game_trust.offer = None;
        if !self.game_trust.blocked {
            self.disable_game_key();
        }
    }

    pub(super) fn game_trust_command(&mut self, words: core::str::SplitWhitespace<'_>) -> String {
        let args = words.collect::<Vec<_>>();
        match args.as_slice() {
            ["forget"] => {
                self.forget_game_key();
                return "ok\n".into();
            }
            ["off"] => {
                return if self.disable_game_key() {
                    "ok\n"
                } else {
                    "error saving\n"
                }
                .into()
            }
            _ => {}
        }
        let Some(pair) = self.screenshot_pairing() else {
            return "unpaired\n".into();
        };
        let offer = self.game_trust.offer.filter(|r| r[..96] == pair.0);
        match args.as_slice() {
            ["offer", id, point] => {
                let Some(new) = parse_offer(pair, id, point) else {
                    return "error key\n".into();
                };
                let changed = match self.screen_record(FILE, SIZE as u64) {
                    Ok(Some(old)) => old.len() == SIZE && old != new,
                    Ok(None) => false,
                    Err(_) => true,
                };
                self.game_trust.offer = Some(new);
                if changed && !self.disable_game_key() {
                    return "error saving\n".into();
                }
                "ok\n".into()
            }
            ["status"] => {
                if self.game_grant(pair).is_some() {
                    return "on\n".into();
                }
                offer.map_or_else(
                    || "unavailable\n".into(),
                    |r| format!("offer {}\n", token(&r)),
                )
            }
            ["allow", expected] => {
                let Some(record) = offer.filter(|r| token(r) == *expected) else {
                    return "error changed\n".into();
                };
                self.game_trust.blocked = true;
                if !self.save_pairing_record(FILE, &record) {
                    return "error saving\n".into();
                }
                self.game_trust.blocked = false;
                "ok\n".into()
            }
            _ => "error usage\n".into(),
        }
    }
}

#[cfg(test)]
#[test]
fn only_a_recent_local_touch_in_the_same_settings_process_can_confirm() {
    let mut t = Trust::default();
    assert!(!t.take_touch(1, 0));
    t.local_touch = Some((1, 10));
    assert!(!t.take_touch(2, 11));
    t.local_touch = Some((1, 10));
    assert!(!t.take_touch(1, 6_000_000_000));
    t.local_touch = Some((1, 10));
    assert!(t.take_touch(1, 101));
    assert!(!t.take_touch(1, 102));
}
