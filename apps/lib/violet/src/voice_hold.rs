//! A held Phone-voice control. All built-in entry points share one turn.
//! `agent.hold` is transient. A matching token owns its release, so another
//! surface cannot accidentally send or cancel a newer recording.
#[derive(Default)]
pub struct Hold { token: Option<String> }

pub fn enabled() -> bool { matches!(crate::sys("get agent.voice").trim(),"ptt"|"phone-live") }
impl Hold {
    pub fn active(&self) -> bool { self.token.is_some() }
    pub fn begin(&mut self, source: &str) -> bool {
        if self.active() || !enabled() { return false; }
        let token = format!("{}-{}-{}", source, std::process::id(), crate::device::monotonic_us());
        if !crate::sys(&format!("set agent.hold {token}:down")).starts_with("ok") { return false; }
        self.token = Some(token);
        true
    }
    pub fn finish(&mut self, cancel: bool) {
        let Some(token) = self.token.take() else { return };
        let current = crate::sys("get agent.hold");
        if current.trim().split_once(':').is_some_and(|(owner, _)| owner == token) {
            crate::sys(&format!("set agent.hold {token}:{}", if cancel { "cancel" } else { "send" }));
        }
    }
}
impl Drop for Hold { fn drop(&mut self) { self.finish(true); } }

/// An unacknowledged release must never begin a recording. Repeated snapshots
/// do nothing, and a late release from a different surface cannot end a turn.
#[derive(Default)]
pub struct Receiver { seen: String, owner: Option<String> }
#[derive(Debug, PartialEq, Eq)]
pub enum Action { Begin(String), Send, Cancel }
impl Receiver {
    pub fn read(&mut self, value: &str) -> Option<Action> {
        if value == self.seen { return None; }
        self.seen = value.into();
        let (token, action) = value.split_once(':')?;
        if token.is_empty() { return None; }
        match action {
            "down" => { self.owner = Some(token.into()); Some(Action::Begin(token.into())) }
            "send" | "cancel" if self.owner.as_deref() == Some(token) => {
                self.owner = None;
                Some(if action == "send" { Action::Send } else { Action::Cancel })
            }
            _ => None,
        }
    }
    pub fn clear(&mut self) { self.owner = None; }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn a_turn_has_one_owner_and_repeated_polls_do_nothing() {
        let mut r=Receiver::default();
        assert_eq!(r.read("home:down"),Some(Action::Begin("home".into())));
        assert_eq!(r.read("home:down"),None);
        assert_eq!(r.read("power:send"),None);
        assert_eq!(r.read("home:send"),Some(Action::Send));
        assert_eq!(r.read("home:send"),None);
        assert_eq!(r.read("home:cancel"),None);
    }
    #[test] fn missing_down_and_old_releases_never_start_or_end_another_turn() {
        let mut r=Receiver::default();
        assert_eq!(r.read("home:send"),None);
        r.read("home:down");r.read("power:down");
        assert_eq!(r.read("home:cancel"),None);
        assert_eq!(r.read("power:cancel"),Some(Action::Cancel));
        r.read("chat:down");r.clear();assert_eq!(r.read("chat:send"),None);
    }
}
