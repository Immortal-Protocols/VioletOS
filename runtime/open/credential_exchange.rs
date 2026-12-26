//! Credential exchange policy, independent of the syscall and UI.
#[path = "../../apps/lib/violet/src/credentials/wire.rs"]
pub mod wire;
use self::wire::*;
use alloc::{string::String, vec::Vec};

#[derive(Clone, PartialEq, Eq)]
pub struct Id {
    pub name: String,
    pub digest: [u8; 32],
}
impl Id {
    pub fn stamp(&self, b: &mut [u8]) {
        put(&mut b[OWNER], &self.name).unwrap();
        b[HASH].copy_from_slice(&self.digest)
    }
    pub fn read(b: &[u8]) -> Option<Self> {
        Some(Self {
            name: get(&b[OWNER])?.into(),
            digest: b[HASH].try_into().ok()?,
        })
    }
}
#[derive(Clone)]
pub struct Candidate {
    pub role: u8,
    pub id: Id,
    pub enabled: bool,
}
#[derive(Default, Clone)]
pub struct Roles(pub Vec<Candidate>);
impl Roles {
    pub fn advertise(&mut self, id: Id, role: u8) -> Option<()> {
        if !matches!(role, PROVIDER | BROWSER) {
            return None;
        }
        if let Some(c) = self
            .0
            .iter_mut()
            .find(|c| c.id.name == id.name && c.role == role)
        {
            if c.id != id {
                c.id = id;
                c.enabled = false
            }
            return Some(());
        }
        if self.0.len() >= 32 {
            return None;
        }
        self.0.push(Candidate {
            id,
            role,
            enabled: false,
        });
        Some(())
    }
    pub fn set(&mut self, id: &Id, role: u8, enabled: bool) -> Option<()> {
        let n = self.0.iter().position(|c| &c.id == id && c.role == role)?;
        if enabled && role == PROVIDER {
            for c in &mut self.0 {
                if c.role == PROVIDER {
                    c.enabled = false
                }
            }
        }
        self.0[n].enabled = enabled;
        Some(())
    }
    pub fn provider_status(&self, id: &Id) -> Option<bool> {
        self.0
            .iter()
            .find(|c| c.role == PROVIDER && &c.id == id)
            .map(|c| c.enabled)
    }
    pub fn manager(&self, caller: &Id, site: &str) -> Option<&Id> {
        if !site.is_empty()
            && (!web_origin(site)
                || !self
                    .0
                    .iter()
                    .any(|c| c.enabled && c.role == BROWSER && &c.id == caller))
        {
            return None;
        }
        self.0
            .iter()
            .find(|c| c.enabled && c.role == PROVIDER && c.id.name != caller.name)
            .map(|c| &c.id)
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for c in self.0.iter().filter(|c| c.enabled) {
            out.push(c.role);
            out.push(c.id.name.len() as u8);
            out.extend_from_slice(c.id.name.as_bytes());
            out.extend_from_slice(&c.id.digest)
        }
        out
    }
    pub fn decode(mut b: &[u8]) -> Option<Self> {
        let mut roles = Self::default();
        while !b.is_empty() {
            let role = b[0];
            let n = *b.get(1)? as usize;
            if !(1..=64).contains(&n) {
                return None;
            }
            let id = Id {
                name: core::str::from_utf8(b.get(2..2 + n)?).ok()?.into(),
                digest: b.get(2 + n..34 + n)?.try_into().ok()?,
            };
            roles.advertise(id.clone(), role)?;
            roles.set(&id, role, true)?;
            b = &b[34 + n..]
        }
        Some(roles)
    }
}

#[derive(PartialEq, Eq)]
pub struct Party {
    pub slot: usize,
    pub pid: u32,
    pub id: Id,
}
pub struct Exchange {
    pub caller: Party,
    pub provider: Party,
    pub token: u64,
    pub deadline: u64,
    pub kind: u8,
    pub payload: Vec<u8>,
}
impl Drop for Exchange {
    fn drop(&mut self) {
        wipe(&mut self.payload)
    }
}
impl Exchange {
    pub fn waiting(&self) -> bool {
        matches!(self.kind, FILL | SAVE | CHOOSE_PROVIDER)
    }
    pub fn matches(&self, who: &Party, token: u64, provider: bool) -> bool {
        self.token == token
            && self.waiting() == provider
            && if provider {
                &self.provider == who
            } else {
                &self.caller == who
            }
    }
    /// A default-manager prompt cannot carry a password or grant a browser role.
    /// The runtime also checks the Settings image and the live caller on every call.
    pub fn default_decision(
        &self,
        settings: &Party,
        token: u64,
        approve: u8,
        roles: &Roles,
    ) -> Option<Option<Roles>> {
        if self.kind != CHOOSE_PROVIDER
            || !self.matches(settings, token, true)
            || roles.provider_status(&self.caller.id) != Some(false)
        {
            return None;
        }
        match approve {
            0 => Some(None),
            1 => {
                let mut next = roles.clone();
                next.set(&self.caller.id, PROVIDER, true)?;
                Some(Some(next))
            }
            _ => None,
        }
    }
    pub fn respond(&mut self, frame: &[u8], now: u64) -> Option<()> {
        match (self.kind, frame[2]) {
            (FILL, FILLED) => valid_login(frame)?,
            (SAVE, SAVED) | (SAVE | FILL, DECLINED) => (),
            _ => return None,
        }
        wipe(&mut self.payload);
        self.kind = frame[2];
        if self.kind == FILLED {
            self.payload[USER.start..].copy_from_slice(&frame[USER.start..]);
        }
        self.deadline = now.saturating_add(10_000_000_000);
        Some(())
    }
}
pub fn valid_login(b: &[u8]) -> Option<()> {
    (!get(&b[SECRET])?.is_empty() && !get(&b[USER])?.chars().any(char::is_control)).then_some(())
}

#[derive(Default)]
pub struct Broker {
    pub roles: Roles,
    pub loaded: bool,
    pub serial: u64,
    pub generation: u64,
    pub locked: bool,
    pub live: Option<Exchange>,
}
impl Broker {
    pub fn device_state(&mut self, locked: bool) {
        if locked && !self.locked {
            self.live = None;
            self.generation = self.generation.wrapping_add(1);
        }
        self.locked = locked;
    }
    pub fn expire(&mut self, now: u64) {
        if self.live.as_ref().is_some_and(|e| now >= e.deadline) {
            self.live = None
        }
    }
    pub fn exit(&mut self, slot: usize) {
        if self
            .live
            .as_ref()
            .is_some_and(|e| e.caller.slot == slot || e.provider.slot == slot)
        {
            self.live = None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn id(n: &str, d: u8) -> Id {
        Id {
            name: n.into(),
            digest: [d; 32],
        }
    }
    fn party(slot: usize, pid: u32) -> Party {
        Party {
            slot,
            pid,
            id: id("app", slot as u8),
        }
    }
    fn txn(kind: u8) -> Exchange {
        Exchange {
            caller: party(1, 100),
            provider: party(2, 200),
            kind,
            deadline: 1000,
            token: 37,
            payload: alloc::vec![0;SIZE],
        }
    }
    #[test]
    fn default_change_requires_the_original_prompt_and_exact_advertised_build() {
        let mut r = Roles::default();
        let old = id("old", 3);
        let mut e = txn(CHOOSE_PROVIDER);
        r.advertise(old.clone(), PROVIDER).unwrap();
        r.set(&old, PROVIDER, true).unwrap();
        r.advertise(e.caller.id.clone(), BROWSER).unwrap();
        assert!(e.default_decision(&e.provider, 37, 1, &r).is_none());
        r.advertise(e.caller.id.clone(), PROVIDER).unwrap();
        assert!(e.default_decision(&e.caller, 37, 1, &r).is_none());
        assert!(e.default_decision(&party(2, 201), 37, 1, &r).is_none());
        assert!(e.default_decision(&e.provider, 38, 1, &r).is_none());
        assert!(e.default_decision(&e.provider, 37, 2, &r).is_none());
        assert!(e
            .default_decision(&e.provider, 37, 0, &r)
            .unwrap()
            .is_none());
        assert_eq!(r.provider_status(&old), Some(true));
        let next = e.default_decision(&e.provider, 37, 1, &r).unwrap().unwrap();
        assert_eq!(next.provider_status(&old), Some(false));
        assert_eq!(next.provider_status(&e.caller.id), Some(true));
        assert!(!next.0.iter().any(|c| c.role == BROWSER && c.enabled));
        assert!(e.default_decision(&e.provider, 37, 1, &next).is_none());
        assert!(e.respond(&[0, 0, SAVED], 0).is_none());
        assert!(!e.matches(&e.caller, 37, false));
        r.advertise(id("app", 9), PROVIDER).unwrap();
        assert!(e.default_decision(&e.provider, 37, 1, &r).is_none());
        assert!(txn(FILL)
            .default_decision(&e.provider, 37, 1, &next)
            .is_none());
    }
    #[test]
    fn device_lock_invalidates_session_and_exchange() {
        let mut b = Broker {
            live: Some(txn(SAVE)),
            ..Default::default()
        };
        b.device_state(false);
        assert!(b.live.is_some());
        b.device_state(true);
        assert!(b.live.is_none());
        b.device_state(false);
        assert_eq!(b.generation, 1);
    }
    #[test]
    fn only_granted_browsers_can_assert_sites() {
        let mut r = Roles::default();
        let browser = id("web", 1);
        let vault = id("vault", 2);
        r.advertise(browser.clone(), BROWSER).unwrap();
        r.advertise(vault.clone(), PROVIDER).unwrap();
        assert!(r.manager(&browser, "").is_none());
        r.set(&vault, PROVIDER, true).unwrap();
        assert!(r.manager(&browser, "").is_some());
        assert!(r.manager(&browser, "https://example.org").is_none());
        r.set(&browser, BROWSER, true).unwrap();
        let mut r = Roles::decode(&r.encode()).unwrap();
        assert!(r.manager(&browser, "https://example.org:8443") == Some(&vault));
        assert!(r.manager(&id("web", 9), "https://example.org").is_none());
        assert!(r.manager(&vault, "").is_none());
        r.advertise(id("vault", 7), PROVIDER).unwrap();
        assert!(r.manager(&browser, "").is_none());
    }
    #[test]
    fn manager_selection_is_exclusive_and_revocable() {
        let mut r = Roles::default();
        for i in 1..=2 {
            let app = id(if i == 1 { "one" } else { "two" }, i);
            r.advertise(app.clone(), PROVIDER).unwrap();
            r.set(&app, PROVIDER, true).unwrap();
        }
        assert_eq!(r.manager(&id("test", 1), "").unwrap().name, "two");
        r.set(&id("two", 2), PROVIDER, false).unwrap();
        assert!(r.manager(&id("test", 1), "").is_none());
        assert!(Roles::decode(&[1, 65]).is_none());
    }
    #[test]
    fn scope_and_frame_validation() {
        for s in [
            "http://example.org",
            "https://user@example.org",
            "https://example.org/",
            "https://example.org?x",
            "https://example.org#x",
            "https://example.org:0",
            "https://example.org:443",
            "https://example.org:65536",
            "https://EXAMPLE.org",
            "https://a..b",
            "https://x\\host",
            "https://x\n",
        ] {
            assert!(!web_origin(s), "{s}")
        }
        let mut b = alloc::vec![0;SIZE];
        assert!(valid_login(&b).is_none());
        put(&mut b[SECRET], "made up").unwrap();
        assert!(valid_login(&b).is_some());
        b[SIZE - 1] = 42;
        assert!(valid_login(&b).is_none());
        assert!(put(&mut b[USER], "a\0b").is_none());
    }
    #[test]
    fn answer_cannot_change_kind_or_recipient() {
        let mut e = txn(SAVE);
        let mut b = alloc::vec![0;SIZE];
        put(&mut e.payload[SECRET], "sample").unwrap();
        b[2] = FILLED;
        assert!(e.respond(&b, 0).is_none());
        b[2] = SAVED;
        assert!(e.respond(&b, 0).is_some());
        assert!(e.payload.iter().all(|b| *b == 0));
        assert!(e.matches(&party(1, 100), 37, false));
        assert!(!e.matches(&party(1, 101), 37, false));
        assert!(!e.matches(&party(1, 100), 36, false));
        assert!(!e.matches(&party(2, 200), 37, true));
        assert!(e.respond(&b, 0).is_none());
    }
    #[test]
    fn timeout_exit_and_decline_destroy_payload() {
        let mut s = Broker {
            live: Some(txn(FILL)),
            ..Default::default()
        };
        s.exit(3);
        assert!(s.live.is_some());
        s.exit(1);
        assert!(s.live.is_none());
        s.live = Some(txn(SAVE));
        s.expire(1000);
        assert!(s.live.is_none());
        let mut e = txn(SAVE);
        let mut b = alloc::vec![0;SIZE];
        put(&mut e.payload[SECRET], "example").unwrap();
        b[2] = DECLINED;
        e.respond(&b, 1).unwrap();
        assert!(e.payload.iter().all(|b| *b == 0));
        let mut e = txn(FILL);
        b[2] = FILLED;
        put(&mut b[SECRET], "example").unwrap();
        e.respond(&b, 10).unwrap();
        assert_eq!(get(&e.payload[SECRET]), Some("example"));
        assert_eq!(e.deadline, 10_000_000_010);
    }
}
