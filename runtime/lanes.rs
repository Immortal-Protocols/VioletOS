//! Shared request cells between Runtime and its service-specific workers.
//! Release/acquire publishes a complete message across address spaces.
use crate::protocol::*;
use crate::router::{present_allowed, storage_route, StorageRoute};
use core::{
    cell::UnsafeCell,
    sync::atomic::{
        AtomicU32, AtomicU64,
        Ordering::{Acquire, Release, AcqRel},
    },
};
const BASE: usize = 0x07400000;
#[repr(C)]
struct Cell {
    state: AtomicU32,
    owner: UnsafeCell<u32>,
    message: UnsafeCell<Message>,
}
// States 3 and 4 are still owned by the worker. Only a cooperative Radio
// response to the Open Runtime's marked auto-join may enter this transition.
const AUTO_JOIN_PENDING: u32 = 3;
const AUTO_JOIN_CANCELLED: u32 = 4;

impl Cell {
    fn cancel_auto_join(&self) {
        let _ = self.state.compare_exchange(AUTO_JOIN_PENDING, AUTO_JOIN_CANCELLED, AcqRel, Acquire);
    }

    fn next_request(&self) -> Option<Message> {
        let state = self.state.load(Acquire);
        if !matches!(state, 1 | AUTO_JOIN_PENDING | AUTO_JOIN_CANCELLED) { return None; }
        let mut request = unsafe { *self.message.get() };
        if state == AUTO_JOIN_CANCELLED { request.op = RADIO_CANCEL; }
        Some(request)
    }

    fn publish(&self, lane: u32, owner: u32, request: Message, reply: Message) -> bool {
        unsafe { *self.message.get() = reply; }
        if lane == 7 && reply.op == RADIO_PENDING {
            // Never overwrite a cancellation that arrived during a continuation poll.
            if owner == OPEN_APPS && request.op == EXECUTE && request.key == PROFILE &&
                request.value != 0 && request.arg == RADIO_AUTO_JOIN {
                self.state.store(AUTO_JOIN_PENDING, Release);
            }
            true
        } else {
            self.state.store(2, Release);
            false
        }
    }
}

pub fn cancel_auto_join() { cell(7, OPEN_APPS).cancel_auto_join(); }

// 32 cells and the mark at 4080 share one 4 KiB page per lane, on either word size.
const _: () = assert!(core::mem::size_of::<Cell>() == 64 && 32 * 64 <= 4080);
fn cell(lane: u32, index: u32) -> &'static Cell {
    assert!((4..=9).contains(&lane) && index < 32);
    unsafe { &*((BASE + (lane - 4) as usize * 4096) as *const Cell).add(index as usize) }
}
extern "C" {
    fn worker_signal(slot: u32);
    fn worker_wait(slot: u32);
    fn touch_status() -> *const u8;
    fn touch_event(x: &mut u32, y: &mut u32, down: &mut bool) -> bool;
    fn app_checkpoint(region: u32, save: bool, value: &mut u32) -> bool;
}
/// The last eight bytes of the display lane, past the worker mark at 4080.
fn presenter_word() -> &'static AtomicU64 {
    unsafe { &*((BASE + 4096 + 4088) as *const AtomicU64) }
}
pub fn publish_presenter(token: u64) {
    presenter_word().store(token, Release);
}
pub fn queue(lane: u32, index: u32, owner: u32, m: Message) -> bool {
    let c = cell(lane, index);
    if c.state.load(Acquire) != 0 {
        return false;
    }
    unsafe {
        *c.owner.get() = owner;
        *c.message.get() = m;
    }
    c.state.store(1, Release);
    unsafe {
        worker_signal(9 + lane - 4);
    }
    true
}
pub fn take(lane: u32, index: u32) -> Option<Message> {
    let c = cell(lane, index);
    if c.state.load(Acquire) != 2 {
        return None;
    }
    let m = unsafe { *c.message.get() };
    c.state.store(0, Release);
    Some(m)
}
pub fn sample(lane: u32, index: u32, who: u32, m: Message) -> Message {
    if let Some(r) = take(lane, index) {
        return r;
    }
    queue(lane, index, who, m);
    Message::error(EMPTY)
}
fn execute(lane: u32, owner: u32, mut m: Message) -> Message {
    match lane {
        4 if m.key == STATUS => {
            let ptr = unsafe { touch_status() };
            let mut r = Message::result(0);
            if ptr.is_null() {
                r.put_text(b"TOUCH READY");
            } else {
                let mut bytes = [0; 40];
                for (i, b) in bytes.iter_mut().enumerate() {
                    *b = unsafe { *ptr.add(i) };
                    if *b == 0 {
                        break;
                    }
                }
                r.put_text(&bytes);
            }
            r
        }
        4 => {
            let (mut x, mut y, mut down) = (0, 0, false);
            if !unsafe { touch_event(&mut x, &mut y, &mut down) } {
                return Message::error(EMPTY);
            }
            let mut r = Message::result(x);
            r.arg = y;
            r.key = down as u32;
            r
        }
        6 => match storage_route(owner, &m) {
            StorageRoute::Diagnostic => Message::new(STORAGE_DIAGNOSTIC, 0, 0).call(3),
            StorageRoute::Checkpoint(region) => {
                let mut v = m.value;
                if unsafe { app_checkpoint(region, m.op == EXECUTE, &mut v) } {
                    Message::result(v)
                } else {
                    Message::error(OFFLINE)
                }
            }
            StorageRoute::AppStore(op) => {
                m.op = op;
                m.call(3)
            }
            StorageRoute::File(op) => {
                m.op = op;
                m.call(3)
            }
            StorageRoute::Reject => Message::error(DENIED),
        },
        // A present queued just before a focus or sleep change is dropped here.
        5 if present_allowed(owner, &m, presenter_word().load(Acquire)) => {
            m.tail = [0; 8]; // The token is private to this lane.
            m.call(4)
        }
        5 => Message::error(DENIED),
        7 => {
            if matches!(m.key, RADIO | PROFILE | RELAY) && m.op == EXECUTE { m.arg = 0; }
            let reply = m.call(5);
            if reply.arg == RADIO_RELEASE_POWER {
                let cleanup=Message::new(EXECUTE,RADIO_RAILS,0).call(6);
                if cleanup.op!=OK {return cleanup;}
                return Message::result(reply.value);
            }
            let needs_rails = m.op == EXECUTE &&
                ((m.key == RADIO && m.value == 1) || (m.key == PROFILE && m.value != 0)
                 || (m.key == RELAY && m.value == 1));
            if reply.op != RADIO_PREPARE_POWER || !needs_rails {
                return reply;
            }
            let rails = Message::new(EXECUTE,RADIO_RAILS,1).call(6);
            m.arg = if rails.op == OK {1} else {2};
            let result = m.call(5);
            if result.arg == RADIO_RETAIN_POWER {return result;}
            let cleanup = Message::new(EXECUTE,RADIO_RAILS,0).call(6);
            if cleanup.op != OK { return cleanup; }
            result
        }
        8 => {
            if m.op == EXECUTE && m.value == 1 {
                let blank = Message::new(EXECUTE, POWER, 1).call(4);
                if blank.op != OK {
                    return blank;
                }
            }
            m.call(6)
        }
        9 => m.call(8),
        _ => Message::error(INVALID),
    }
}
pub fn work(lane: u32) -> ! {
    let mut pending_radio = None;
    loop {
        unsafe {
            if pending_radio.is_some() { delay_ms(2); } else { worker_wait(14); }
        }
        for i in 0..32 {
            let c = cell(lane, i);
            let Some(request) = c.next_request() else { continue };
            if lane == 7 && pending_radio.is_some() && request.op == EXECUTE {
                continue;
            }
            let mark = (BASE + (lane - 4) as usize * 4096 + 4080) as *const AtomicU32;
            unsafe {
                (*mark).store(ticks() | 1, Release);
            }
            let owner = unsafe { *c.owner.get() };
            let reply = execute(lane, owner, request);
            unsafe { (*mark).store(0, Release); }
            if c.publish(lane, owner, request, reply) {
                pending_radio = Some(i);
            } else if pending_radio == Some(i) {
                pending_radio = None;
            }
        }
    }
}

pub fn initialize(lane: u32, owner: u32, m: Message) -> Message {
    assert!(queue(lane, 0, owner, m));
    loop {
        if let Some(r) = take(lane, 0) {
            return r;
        }
        unsafe {
            delay_ms(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_live_marked_auto_join_continuation_can_be_cancelled() {
        let cell = Cell {
            state: AtomicU32::new(1),
            owner: UnsafeCell::new(OPEN_APPS),
            message: UnsafeCell::new(Message::default()),
        };
        let auto = Message::new(EXECUTE, PROFILE, 7).with_arg(RADIO_AUTO_JOIN);
        let pending = Message::new(RADIO_PENDING, 0, 12);
        cell.cancel_auto_join(); // Submission hasn't produced a continuation yet.
        assert_eq!(cell.state.load(Acquire), 1);
        assert!(cell.publish(7, OPEN_APPS, auto, pending));
        let outstanding_poll = cell.next_request().unwrap();
        cell.cancel_auto_join();
        // The ordinary poll finishing BUSY must not lose the intervening cancellation.
        assert!(cell.publish(7, OPEN_APPS, outstanding_poll, pending));
        let cancel = cell.next_request().unwrap();
        assert_eq!((cancel.op, cancel.value), (RADIO_CANCEL, 12));
        assert!(!cell.publish(7, OPEN_APPS, cancel, Message::error(OFFLINE)));
        cell.cancel_auto_join();
        assert!(cell.next_request().is_none());

        // Reuse the cell for a foreground join. No old cancellation carries over.
        cell.state.store(1, Release);
        assert!(cell.publish(7, OPEN_APPS, auto.with_arg(0), pending));
        cell.cancel_auto_join();
        assert_eq!(cell.next_request().unwrap().op, RADIO_PENDING);
        // A legacy board completed the initial call without a continuation.
        assert!(!cell.publish(7, OPEN_APPS, auto, Message::result(7)));
        cell.cancel_auto_join();
        assert!(cell.next_request().is_none());
    }
}
