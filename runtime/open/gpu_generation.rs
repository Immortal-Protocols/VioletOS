//! Runtime-side GPU service restart/reset detector. No hardware or allocation.
use super::gpu_lifetime::{Stamp, BIND_PARAM, VERSION};
use crate::protocol::{Message, OK};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    stamp: Stamp,
    serial: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    Changed,
    Stale,
}
pub struct Client {
    bound: Option<Stamp>,
    pending: Option<u32>,
    pending_reset: u32,
    last_incarnation: u32,
    next_call: u64,
    completed: u64,
    exhausted: bool,
}
impl Client {
    pub const fn new() -> Self {
        Self {
            bound: None,
            pending: None,
            pending_reset: 0,
            last_incarnation: 0,
            next_call: 0,
            completed: 0,
            exhausted: false,
        }
    }
    pub fn bound(&self) -> Option<Stamp> {
        self.bound
    }
    pub fn bind_request(&mut self) -> Option<Message> {
        if self.exhausted {
            return None;
        }
        let nonce = match self.pending {
            Some(v) => v,
            None => {
                let Some(v) = self.last_incarnation.checked_add(1) else {
                    self.exhausted = true;
                    return None;
                };
                self.last_incarnation = v;
                self.pending = Some(v);
                self.pending_reset = 0;
                v
            }
        };
        Some(Message::new(super::proto::OP_GET_PARAM, BIND_PARAM, nonce))
    }
    pub fn bind_reply(&mut self, reply: &Message) -> bool {
        let stamp = Stamp::read(reply);
        if reply.op != OK
            || reply.key != BIND_PARAM
            || reply.value != VERSION
            || !stamp.valid()
            || stamp.reset < self.pending_reset
            || Some(stamp.incarnation) != self.pending
        {
            return false;
        }
        self.bound = Some(stamp);
        self.pending = None;
        true
    }
    pub fn request(&mut self, m: &mut Message) -> Option<Ticket> {
        let stamp = self.bound?;
        let Some(serial) = self.next_call.checked_add(1) else {
            self.exhausted = true;
            self.bound = None;
            return None;
        };
        self.next_call = serial;
        stamp.write(m);
        Some(Ticket { stamp, serial })
    }
    pub fn reply(&mut self, ticket: Ticket, reply: &Message) -> Verdict {
        if self.bound != Some(ticket.stamp) || ticket.serial <= self.completed {
            return Verdict::Stale;
        }
        self.completed = ticket.serial;
        let observed = Stamp::read(reply);
        if observed == ticket.stamp {
            return Verdict::Accepted;
        }
        self.bound = None;
        // Same process, newer hardware reset: re-confirm its existing binding.
        // A restarted service is unbound (incarnation0), requiring a fresh nonce.
        self.pending = if observed.incarnation == ticket.stamp.incarnation
            && observed.reset > ticket.stamp.reset
        {
            self.pending_reset = observed.reset;
            Some(observed.incarnation)
        } else {
            self.pending_reset = 0;
            None
        };
        Verdict::Changed
    }
}

pub struct Exchange {
    pub reply: Message,
    pub invalidate: bool,
    /// With `invalidate`: the client whose job ended the generation, or 0.
    pub blamed: u32,
}
impl Client {
    /// Exactly this exchange path is used by the runtime Link wrapper. `raw`
    /// sends: its first word is true for this exchange's own question about
    /// the service's generation (OP_GET_PARAM), false for `request`.
    pub fn exchange(
        &mut self,
        mut request: Message,
        mut raw: impl FnMut(bool, Message) -> Message,
    ) -> Exchange {
        if self.exhausted {
            return Exchange {
                reply: Message::error(crate::protocol::OFFLINE),
                invalidate: false,
                blamed: 0,
            };
        }
        if self.bound.is_none() {
            // Inspect before binding: never adopt an already-bound service after a
            // fresh runtime restart, or reuse a prior process nonce after GPU restart.
            let probe = raw(true, Message::new(super::proto::OP_GET_PARAM, BIND_PARAM, 0));
            if probe.op != OK || probe.key != BIND_PARAM || probe.value != VERSION {
                return Exchange {
                    reply: Message::error(crate::protocol::OFFLINE),
                    invalidate: false,
                    blamed: 0,
                };
            }
            let observed = Stamp::read(&probe);
            if observed.incarnation == 0 && self.pending_reset != 0 {
                self.pending = None;
                self.pending_reset = 0;
            }
            if observed.incarnation != 0 && self.pending != Some(observed.incarnation) {
                return Exchange {
                    reply: Message::error(crate::protocol::OFFLINE),
                    invalidate: false,
                    blamed: 0,
                };
            }
            if probe.arg != 1 || observed.reset == 0 {
                return Exchange {
                    reply: Message::error(crate::protocol::OFFLINE),
                    invalidate: false,
                    blamed: 0,
                };
            }
            let Some(bind) = self.bind_request() else {
                return Exchange {
                    reply: Message::error(crate::protocol::OFFLINE),
                    invalidate: false,
                    blamed: 0,
                };
            };
            let reply = raw(true, bind);
            if !self.bind_reply(&reply) {
                return Exchange {
                    reply: Message::error(crate::protocol::OFFLINE),
                    invalidate: false,
                    blamed: 0,
                };
            }
        }
        let Some(ticket) = self.request(&mut request) else {
            return Exchange {
                reply: Message::error(crate::protocol::OFFLINE),
                invalidate: true,
                blamed: 0,
            };
        };
        let own = request.op == super::proto::OP_3D_SUBMIT_PASS;
        #[cfg(fogona_vulkan)]
        let own = own || request.op == super::proto::OP_VK_PLAY;
        let served = if own { request.key } else { 0 };
        let reply = raw(false, request);
        match self.reply(ticket, &reply) {
            Verdict::Accepted => Exchange {
                reply,
                invalidate: false,
                blamed: 0,
            },
            Verdict::Changed => Exchange {
                blamed: if Stamp::read(&reply).incarnation == ticket.stamp.incarnation {
                    reply.arg
                } else if Stamp::read(&reply) == Stamp::default() {
                    // Only a service that starts again after a fault answers without
                    // a stamp (process.rs `run`), and only the call it was serving.
                    served
                } else {
                    0
                },
                reply: Message::error(crate::protocol::OFFLINE),
                invalidate: true,
            },
            Verdict::Stale => Exchange {
                reply: Message::error(crate::protocol::OFFLINE),
                invalidate: false,
                blamed: 0,
            },
        }
    }
}
#[cfg(target_os = "none")]
static mut CLIENT: Client = Client::new();
#[cfg(not(target_os = "none"))]
std::thread_local! {static CLIENT:std::cell::RefCell<Client>=const{std::cell::RefCell::new(Client::new())};}
pub fn with_client<R>(f: impl FnOnce(&mut Client) -> R) -> R {
    #[cfg(target_os = "none")]
    {
        unsafe { f(&mut *core::ptr::addr_of_mut!(CLIENT)) }
    }
    #[cfg(not(target_os = "none"))]
    {
        CLIENT.with(|c| f(&mut c.borrow_mut()))
    }
}
#[cfg(not(target_os = "none"))]
pub fn clear() {
    with_client(|c| *c = Client::new());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incarnation_exhaustion_does_not_wrap() {
        let mut c = Client::new();
        c.last_incarnation = u32::MAX;
        assert!(c.bind_request().is_none());
        assert!(c.bind_request().is_none());
    }
    #[test]
    fn request_exhaustion_invalidates_once_and_never_forwards() {
        let mut c = Client::new();
        c.bound = Some(Stamp {
            incarnation: 1,
            reset: 1,
        });
        c.next_call = u64::MAX;
        let first = c.exchange(Message::new(1, 1, 1), |_, _| panic!("must not forward"));
        assert!(first.invalidate);
        assert!(c.bound().is_none());
        let next = c.exchange(Message::new(1, 1, 1), |_, _| {
            panic!("must not probe after exhaustion")
        });
        assert!(!next.invalidate);
        assert_eq!(next.reply.op, crate::protocol::OFFLINE);
    }
}
