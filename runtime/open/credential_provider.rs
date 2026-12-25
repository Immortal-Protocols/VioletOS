//! Single foreground handoff. Role grants are Sentinel-sealed. No credential
//! or site is written to disk, passed as an argument or placed on a clipboard.
use super::credential_exchange::{wire::*, *};
use super::{
    abi, policy, sys,
    syscall::{EACCES, EFAULT, EINVAL},
    trusted_ui,
    vma::Va,
    Runtime,
};
use alloc::{vec, vec::Vec};
const PATH: &str = "/data/.credential-roles";
const LABEL: &str = "credential-roles";
impl Runtime {
    fn load_roles(&mut self) {
        if !self.credentials.loaded {
            let sealed = self.fs.with(PATH, |d| d.to_vec());
            self.credentials.roles = sealed
                .and_then(|s| policy::unseal_state(LABEL, &s))
                .and_then(|v| Roles::decode(&v))
                .unwrap_or_default();
            self.credentials.loaded = true;
        }
    }
    fn write_roles(&mut self, roles: Roles) -> Option<()> {
        let text = policy::seal_state(LABEL, &roles.encode())?;
        if !self.fs.replace(PATH, text.as_bytes(), 0) {
            return None;
        }
        self.credentials.roles = roles;
        self.credentials.live = None;
        Some(())
    }
    pub(super) fn forget_role(&mut self, name: &str) {
        self.load_roles();
        let mut roles = self.credentials.roles.clone();
        roles.0.retain(|c| c.id.name != name);
        if roles.0.len() != self.credentials.roles.0.len()
            && self.write_roles(roles.clone()).is_none()
        {
            self.credentials.roles = roles;
            self.credentials.live = None;
        }
    }
    fn party(&self, i: usize) -> Option<Party> {
        let app = self.apps[i].as_ref()?;
        if self.started_as(&app.path).strip_prefix("/apps/") != Some(app.owner.as_str())
            || self.profile(i).origin == policy::Origin::Other
        {
            return None;
        }
        Some(Party {
            slot: i,
            pid: app.pid,
            id: Id {
                name: app.owner.clone(),
                digest: app.digest,
            },
        })
    }
    fn focus_party(&mut self, to: usize) {
        self.set_foreground(Some(to));
        self.refresh(to);
        self.lifecycle(to, abi::LIFECYCLE_FOCUS_GAINED);
    }
    fn exchange_focus(&mut self, to: usize, e: Exchange) {
        // Normal focus loss clears any previous exchange. Publish the new one
        // only once the handoff is complete.
        self.focus_party(to);
        self.credentials.live = Some(e);
    }
    pub(super) fn provider_ioctl(&mut self, i: usize, ptr: Va) -> i32 {
        let Some(mut b) = self.rd(i, ptr, SIZE) else {
            return EFAULT;
        };
        let result = if b[0] != VERSION {
            EINVAL
        } else if self.provider_op(i, &mut b).is_none() {
            EACCES
        } else {
            0
        };
        if result != 0 {
            wipe(&mut b)
        }
        let wrote = self.wr(i, ptr, &b);
        wipe(&mut b);
        if !wrote {
            self.credentials.exit(i);
            return EFAULT;
        }
        result
    }
    fn provider_op(&mut self, i: usize, b: &mut [u8]) -> Option<()> {
        let binding = self.credential_binding(i, "exchange")?;
        let who = self.party(i)?;
        if binding.owner() != who.id.name || binding.digest() != &who.id.digest {
            return None;
        }
        self.load_roles();
        let now = sys::now_ns();
        self.credentials.expire(now);
        let manager = self.credentials.roles.provider_status(&who.id) == Some(true);
        let settings = who.id.name == "settings" && self.profile(i).origin == policy::Origin::Image;
        match b[1] {
            SESSION => {
                b.fill(0);
                b[8..16].copy_from_slice(&self.credentials.generation.to_le_bytes());
                b[16..24].copy_from_slice(&(now / 1_000_000).to_le_bytes());
            }
            ADVERTISE => {
                let mut roles = self.credentials.roles.clone();
                roles.advertise(who.id, b[2])?;
                if roles.encode() != self.credentials.roles.encode() {
                    self.write_roles(roles)?
                } else {
                    self.credentials.roles = roles
                }
            }
            LIST if settings => {
                let c = self.credentials.roles.0.get(b[4] as usize);
                b.fill(0);
                if let Some(c) = c {
                    b[2] = c.role;
                    b[3] = c.enabled as u8;
                    c.id.stamp(b)
                }
            }
            SET if settings => {
                let mut roles = self.credentials.roles.clone();
                roles.set(&Id::read(b)?, b[2], b[3] == 1)?;
                self.write_roles(roles)?;
            }
            IS_DEFAULT => {
                b.fill(0);
                b[3] = manager as u8;
            }
            DEFAULT_DECIDE if settings => {
                let e = self.credentials.live.as_ref()?;
                if self.party(e.caller.slot)? != e.caller {
                    return None;
                }
                let change = e.default_decision(&who, ticket(b), b[3], &self.credentials.roles)?;
                let caller = e.caller.slot;
                if self.quarantined(caller) {
                    return None;
                }
                self.credentials.live = None;
                let result = change.map_or(Some(()), |roles| self.write_roles(roles));
                self.focus_party(caller);
                result?;
            }
            BEGIN | REQUEST_DEFAULT => {
                if self.credentials.live.is_some() {
                    return None;
                }
                let mut payload = vec![0; SIZE];
                let (kind, id, path) = if b[1] == REQUEST_DEFAULT {
                    if settings {
                        return None;
                    }
                    if self.credentials.roles.provider_status(&who.id)? {
                        return Some(());
                    }
                    (
                        CHOOSE_PROVIDER,
                        None,
                        alloc::string::String::from("/apps/settings"),
                    )
                } else {
                    let site = get(&b[SITE])?;
                    let id = self.credentials.roles.manager(&who.id, site)?.clone();
                    put(&mut payload[SITE], site)?;
                    match b[2] {
                        SAVE => valid_login(b)?,
                        FILL => (),
                        _ => return None,
                    }
                    let path = alloc::format!("/apps/{}", id.name);
                    (b[2], Some(id), path)
                };
                let target = (0..super::MAX_APPS)
                    .find(|&n| self.started_from(n, &path))
                    .or_else(|| self.launch(&path, &[], None).ok())?;
                let provider = self.party(target)?;
                let expected = match id {
                    Some(id) => provider.id == id,
                    None => {
                        provider.id.name == "settings"
                            && self.profile(target).origin == policy::Origin::Image
                    }
                };
                if !expected
                    || self.quarantined(target)
                    || self.credential_binding(i, "exchange")? != binding
                {
                    return None;
                }
                self.credentials.serial = self.credentials.serial.checked_add(1)?;
                let token = self.credentials.serial;
                if kind == SAVE {
                    payload[USER.start..].copy_from_slice(&b[USER.start..])
                }
                wipe(b);
                b[8..16].copy_from_slice(&token.to_le_bytes());
                let e = Exchange {
                    caller: who,
                    provider,
                    token,
                    deadline: sys::now_ns().saturating_add(120_000_000_000),
                    kind,
                    payload,
                };
                self.exchange_focus(target, e);
            }
            PENDING | DEFAULT_PENDING => {
                let prompt = b[1] == DEFAULT_PENDING;
                if prompt && !settings {
                    return None;
                }
                b.fill(0);
                if let Some(e) = self.credentials.live.as_ref().filter(|e| {
                    e.waiting()
                        && e.provider == who
                        && (e.kind == CHOOSE_PROVIDER) == prompt
                        && (prompt || manager)
                }) {
                    if self.party(e.caller.slot)?.ne(&e.caller) {
                        return None;
                    }
                    b.copy_from_slice(&e.payload);
                    b[2] = e.kind;
                    b[8..16].copy_from_slice(&e.token.to_le_bytes());
                    e.caller.id.stamp(b);
                }
            }
            FINISH if manager => {
                let e = self.credentials.live.as_ref()?;
                if e.kind == CHOOSE_PROVIDER
                    || !e.matches(&who, ticket(b), true)
                    || self.party(e.caller.slot)?.ne(&e.caller)
                {
                    return None;
                }
                let mut e = self.credentials.live.take()?;
                e.respond(b, now)?;
                wipe(b);
                self.exchange_focus(e.caller.slot, e);
            }
            TAKE => {
                if !self
                    .credentials
                    .live
                    .as_ref()?
                    .matches(&who, ticket(b), false)
                {
                    return None;
                }
                let e = self.credentials.live.take()?;
                b.copy_from_slice(&e.payload);
                b[2] = e.kind;
            }
            CANCEL => {
                let e = self.credentials.live.as_ref()?;
                if e.token != ticket(b) || e.caller != who {
                    return None;
                }
                self.credentials.live = None;
            }
            _ => return None,
        }
        Some(())
    }
}
