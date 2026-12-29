//! Private GPU IPC lifetime envelope. App ioctl layouts remain unchanged.
//! The tail is reserved by GPU IPC; callers still need the existing trusted badge.
use crate::protocol::{Message, DENIED, INVALID, OFFLINE, OK};
pub const BIND_PARAM: u32 = 0x5647_4c01;
pub const VERSION: u32 = 1;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub incarnation: u32,
    pub reset: u32,
}
impl Stamp {
    pub fn valid(self) -> bool {
        self.incarnation != 0 && self.reset != 0
    }
    pub fn read(m: &Message) -> Self {
        Self {
            incarnation: u32::from_le_bytes(m.tail[..4].try_into().unwrap()),
            reset: u32::from_le_bytes(m.tail[4..].try_into().unwrap()),
        }
    }
    pub fn write(self, m: &mut Message) {
        m.tail[..4].copy_from_slice(&self.incarnation.to_le_bytes());
        m.tail[4..].copy_from_slice(&self.reset.to_le_bytes());
    }
}
pub enum Decision {
    Reply(Message),
    Dispatch,
}
pub trait Backend {
    fn generation(&self) -> u32;
    fn ready(&self) -> bool;
    fn invalidate(&mut self);
    /// The client whose own job ended a generation, told once. 0: none did.
    fn blamed(&mut self) -> u32 {
        0
    }
}
pub struct Service {
    incarnation: u32,
}
impl Service {
    pub const fn new() -> Self {
        Self { incarnation: 0 }
    }
    pub fn stamp(&self, generation: u32, mut reply: Message) -> Message {
        Stamp {
            incarnation: self.incarnation,
            reset: generation,
        }
        .write(&mut reply);
        reply
    }
    pub fn authorize(&mut self, request: &Message, generation: u32, ready: bool) -> Decision {
        if request.op == super::proto::OP_GET_PARAM
            && request.key == BIND_PARAM
            && request.value == 0
            && Stamp::read(request) == Stamp::default()
        {
            return Decision::Reply(self.stamp(
                generation,
                Message::new(OK, BIND_PARAM, VERSION).with_arg(u32::from(ready && generation != 0)),
            ));
        }
        if !ready || generation == 0 {
            return Decision::Reply(self.stamp(generation, Message::error(OFFLINE)));
        }
        if request.op == super::proto::OP_GET_PARAM && request.key == BIND_PARAM {
            if request.value == 0 || Stamp::read(request) != Stamp::default() {
                return Decision::Reply(self.stamp(generation, Message::error(INVALID)));
            }
            if self.incarnation != 0 && self.incarnation != request.value {
                return Decision::Reply(self.stamp(generation, Message::error(DENIED)));
            }
            self.incarnation = request.value;
            return Decision::Reply(self.stamp(generation, Message::new(OK, BIND_PARAM, VERSION)));
        }
        if Stamp::read(request)
            != (Stamp {
                incarnation: self.incarnation,
                reset: generation,
            })
            || self.incarnation == 0
        {
            return Decision::Reply(self.stamp(generation, Message::error(OFFLINE)));
        }
        Decision::Dispatch
    }
    /// Called after dispatch, so a reset during the operation cannot echo its old epoch.
    pub fn dispatch<B: Backend>(
        &mut self,
        backend: &mut B,
        request: &Message,
        run: impl FnOnce(&mut B, &Message) -> Message,
    ) -> Message {
        let before = backend.generation();
        let ready = backend.ready();
        let mut reply = match self.authorize(request, before, ready) {
            Decision::Reply(reply) => reply,
            Decision::Dispatch => {
                let reply = run(backend, request);
                if ready && !backend.ready() && before == backend.generation() {
                    backend.invalidate();
                }
                self.stamp(backend.generation(), reply)
            }
        };
        // The caller takes nothing else from an answer of another generation.
        let asked = Stamp::read(request);
        if asked.valid() && asked.reset != backend.generation() {
            reply.arg = backend.blamed();
        }
        reply
    }
}
