//! A foreground location client. Radio runs asynchronously so modem discovery
//! or a concurrent Wi-Fi association cannot block touch processing.
use super::services::{self, Service};
use crate::protocol::*;
use alloc::{format, string::String};

#[derive(Default)]
pub struct Location {
    owner: Option<usize>,
    epoch: u32,
    ticket: Option<(u32, u32)>,
    stop: bool,
    last_request: u64,
    received: u64,
    answer: Option<Message>,
}

impl Location {
    pub fn cancel(&mut self) {
        if self.owner.take().is_some() {
            self.answer = None;
            self.stop = true;
        }
    }

    fn submit(&mut self, epoch: u32) -> bool {
        let r = services::call(Service::Runtime, Message::new(GET, LOCATION_FIX, epoch));
        if r.op == OK {
            self.ticket = Some((r.value, epoch));
            true
        } else {
            false
        }
    }

    pub fn tick(&mut self, front: Option<usize>, now: u64) {
        if self.owner.is_some()
            && (self.owner != front || now.saturating_sub(self.last_request) > 5_000_000_000)
        {
            self.cancel();
        }
        if let Some((ticket, epoch)) = self.ticket {
            let reply = services::call(Service::Runtime, Message::new(POLL, 0, ticket));
            if reply.op == BUSY {
                return;
            }
            self.ticket = None;
            if self.owner.is_some() && self.epoch == epoch {
                self.answer = Some(reply);
                self.received = now;
            }
        }
        if self.stop && self.submit(0) {
            self.stop = false;
        }
    }

    pub fn read(&mut self, caller: usize, now: u64) -> String {
        self.tick(Some(caller), now);
        if self.owner != Some(caller) {
            self.epoch = self.epoch.wrapping_add(1).max(1);
            self.owner = Some(caller);
            self.answer = None;
        }
        self.last_request = now;
        if self.ticket.is_none()
            && !self.stop
            && (self.answer.is_none() || now.saturating_sub(self.received) >= 500_000_000)
        {
            self.submit(self.epoch);
        }
        match self.answer {
            Some(r) if r.op != OK => String::from("unavailable\n"),
            Some(r) if r.value == 1 && now.saturating_sub(self.received) < 5_000_000_000 => {
                let lat = u64::from_le_bytes(r.data[..8].try_into().unwrap());
                let lon = u64::from_le_bytes(r.data[8..16].try_into().unwrap());
                format!(
                    "{} {lat:016x} {lon:016x}\n",
                    if r.arg == 1 { "test-fix" } else { "fix" }
                )
            }
            _ => String::from("acquiring\n"),
        }
    }
}
