//! Publish only live work. Never copy conversation text into the island.
//! Home owns system upgrades, trials and the detailed offer sheet.
use super::{Activity, Agent, StagedOffer};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Publisher {
    activity: violet::LiveActivity,
    offer: Option<(String, String, String)>,
    generation: u64,
    renewed: Option<Instant>,
}

fn choice(a: &Agent) -> Option<&StagedOffer> {
    a.staged_offer.as_ref().filter(|o| {
        o.raw_kind == "app" && o.state == "ready" && !o.accepted && !o.requires_restart
            && !o.can_try && o.title.chars().count() <= 48 && !o.title.chars().any(char::is_control)
    })
}

fn status(a: &Agent) -> Option<(u64, &'static str)> {
    if let Some(o) = &a.staged_offer {
        match o.state.as_str() {
            "building" => return Some((2, "Building")),
            "installing" => return Some((2, "Installing")),
            _ => {}
        }
    }
    if a.header_voice_active() {
        if a.session.is_none() { return Some((1, "Connecting")); }
        if a.speaking || a.activity == Activity::Speaking { return Some((1, "Speaking")); }
        if a.activity == Activity::Thinking { return Some((1, "Thinking")); }
        if !a.muted { return Some((1, "Listening")); }
    }
    if a.session.is_some() && (a.activity == Activity::Thinking || !a.chat.pending.is_empty()) {
        return Some((1, "Thinking"));
    }
    None
}

impl Publisher {
    fn matches(&self, o: &StagedOffer) -> bool {
        self.offer.as_ref().is_some_and(|(id, target, title)|
            *id == o.offer_id && *target == o.target_name && *title == o.title)
    }

    pub(super) fn publish(&mut self, agent: &Agent) {
        if let Some(o) = choice(agent) {
            self.activity = violet::LiveActivity::default();
            if !self.matches(o) {
                self.generation = self.generation.wrapping_add(1).max(1);
                self.offer = Some((o.offer_id.clone(), o.target_name.clone(), o.title.clone()));
            } else if self.renewed.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
                return;
            }
            self.renewed = Some(Instant::now());
            violet::sys(&format!("agent-offer {} Install {}?", self.generation, o.title));
        } else {
            if self.offer.take().is_some() { violet::sys("activity-end"); }
            self.activity.update(if agent.focused { None } else { status(agent) });
        }
    }

    // Only the dedicated key carries code 1. Recheck the exact offer when
    // consuming the event, even if the Mac replaced it during a press.
    pub(super) fn choose(&mut self, agent: &mut Agent, token: u64) {
        if token == self.generation && choice(agent).is_some_and(|o| self.matches(o)) {
            self.offer = None;
            agent.accept_staged_offer(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn phases_follow_actual_work_and_never_advertise_a_stale_call() {
        let mut a = crate::test_agent();
        a.activity = Activity::Speaking;
        assert_eq!(status(&a), None);
        let (mut a, ..) = crate::tests::connected_agent();
        a.home_session = true;
        a.muted = false;
        for (phase, label) in [(Activity::Listening, "Listening"), (Activity::Thinking, "Thinking"), (Activity::Speaking, "Speaking")] {
            a.activity = phase;
            assert_eq!(status(&a), Some((1, label)));
        }
        a.staged_offer = StagedOffer::from_json(&json!({"offer_id":"build", "kind":"app", "state":"building"}), "");
        assert_eq!(status(&a), Some((2, "Building")));
        assert!(choice(&a).is_none());
        a.staged_offer = StagedOffer::from_json(&json!({"offer_id":"os", "kind":"os_full"}), "");
        assert!(choice(&a).is_none());
    }

    #[test]
    fn a_display_confirmation_is_for_one_exact_app_offer() {
        let (mut a, _rx, ..) = crate::tests::connected_agent();
        let mut ui = Publisher::default();
        a.on_json(json!({"t":"staged_offer", "kind":"app","offer_id":"a","target_name":"field","title":"Field Notes"}));
        ui.publish(&a);
        let first = ui.generation;
        assert_ne!(first, 0);
        a.staged_offer.as_mut().unwrap().offer_id = "b".into();
        ui.choose(&mut a, first);
        assert!(choice(&a).is_some());
        ui.publish(&a);
        ui.choose(&mut a, first);
        assert!(choice(&a).is_some());
        ui.choose(&mut a, ui.generation);
        assert!(choice(&a).is_none());
        let o = a.staged_offer.as_ref().unwrap();
        assert!(o.accepted);
        assert_eq!(o.state, "installing");
        assert_eq!(status(&a), Some((2, "Installing")));
    }
}
