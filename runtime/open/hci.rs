//! /dev/violet/hci: the Bluetooth controller's HCI, shared by up to four open
//! apps at once (hcimux.rs decides who sees and may do what), through two
//! pages shared with Radio on the handset (targets/moto-g-pure/bt.rs); in
//! QEMU the pages are plain guest memory and the controller is never on.
//! The layout is described in bt.rs. On AArch64 this runs in the Bluetooth
//! service (component 23, services/bluetooth/process.rs), which maps the
//! pages; on AArch32 in the Open Runtime.
//!
//! Each write is one H4 packet, type byte first: a command (0x01) or ACL
//! data (0x02). Each read returns one H4 packet for this app: an event
//! (0x04) or ACL data (0x02). Both give ENETDOWN while the controller is not
//! on (on the handset it runs while Radio runs the connectivity chip).
use core::sync::atomic::{fence, Ordering};

#[path = "hcimux.rs"]
pub mod mux;

/// Where the pages are mapped (supervisor.c BT_HCI; tools/test_net_layout.py reads it).
const BASE: usize = 0x0944_0000;
#[cfg(target_os = "none")]
fn base() -> usize {
    BASE
}
/// On a host (tests/integration): the two pages in this thread's memory.
#[cfg(not(target_os = "none"))]
pub mod pages {
    use core::cell::UnsafeCell;
    std::thread_local!(static PAGES: UnsafeCell<[u32; 2048]> = const { UnsafeCell::new([0; 2048]) });
    pub fn base() -> usize {
        PAGES.with(|p| p.get() as usize)
    }
}
#[cfg(not(target_os = "none"))]
use pages::base;
fn tx() -> usize {
    base() + 2048
}
fn rx() -> usize {
    base() + 4096
}
const TX_SIZE: u32 = 2048;
const RX_SIZE: u32 = 4096;
const MAGIC: u32 = 0x3149_4348;
const ON: u32 = 2;

fn get(i: usize) -> u32 {
    unsafe { (base() as *const u32).add(i).read_volatile() }
}
fn set(i: usize, v: u32) {
    unsafe { (base() as *mut u32).add(i).write_volatile(v) }
}
fn rx_byte(at: u32) -> u8 {
    unsafe { ((rx() + (at % RX_SIZE) as usize) as *const u8).read_volatile() }
}
fn now_ms() -> u64 {
    super::sys::now_ns() / 1_000_000
}

/// The multiplexer while any app has the device open; whether the controller
/// was on when last looked at. The Open Runtime's event loop is one thread.
static mut STATE: Option<alloc::boxed::Box<(mux::Mux, bool)>> = None;
fn state() -> &'static mut Option<alloc::boxed::Box<(mux::Mux, bool)>> {
    unsafe { &mut *core::ptr::addr_of_mut!(STATE) }
}

/// The controller's reset after a fault (`restart`): none outstanding, to
/// be written once the command ring has room, or written at RESET_AT (ms)
/// and not answered yet.
const IDLE: u8 = 0;
const DUE: u8 = 1;
const SENT: u8 = 2;
static mut RESET: u8 = IDLE;
static mut RESET_AT: u64 = 0;
/// How long an unanswered reset holds back the next multiplexer.
const RESET_WAIT_MS: u64 = 1000;

/// The Bluetooth service started again after a fault with a fresh heap
/// (services/bluetooth/process.rs): the multiplexer it had is gone (not
/// dropped: its memory is), and so is its power request. The controller is
/// reset now, not when something next opens it, so none of the old one's
/// links, scanning or advertising goes on with no owner; and no new
/// multiplexer opens until the reset is answered (`settle`).
pub fn restart() {
    unsafe {
        core::ptr::write(core::ptr::addr_of_mut!(STATE), None);
        RESET = DUE;
    }
    set(3, 0);
    settle();
}

/// The reset `restart` asked for, one step: written once the command ring
/// has room (what arrived before it has no reader and is dropped), then
/// done when its Command Complete arrives, the controller goes off (Radio
/// resets it when it starts it again, bt.rs `power_on`), or RESET_WAIT_MS
/// passes. True when no reset is outstanding.
fn settle() -> bool {
    let (state, at) = unsafe { (RESET, RESET_AT) };
    if state == IDLE {
        return true;
    }
    if !up() {
        unsafe { RESET = IDLE };
        return true;
    }
    if state == DUE {
        if space() < 4 {
            return false;
        }
        set(7, get(6));
        write(&[1, 0x03, 0x0c, 0]);
        unsafe {
            RESET = SENT;
            RESET_AT = now_ms();
        }
        return false;
    }
    loop {
        match next() {
            Ok(Some(n)) => {
                let tail = get(7);
                // Command Complete (0x0e) for HCI Reset (0x0c03).
                let done = n >= 6 && rx_byte(tail) == 4 && rx_byte(tail + 1) == 0x0e && rx_byte(tail + 4) == 0x03 && rx_byte(tail + 5) == 0x0c;
                set(7, tail.wrapping_add(n));
                if done {
                    unsafe { RESET = IDLE };
                    return true;
                }
            }
            Ok(None) => break,
            Err(()) => {
                unsafe { RESET = IDLE };
                return true;
            }
        }
    }
    if now_ms().wrapping_sub(at) >= RESET_WAIT_MS {
        unsafe { RESET = IDLE };
        return true;
    }
    false
}

pub fn up() -> bool {
    get(0) == MAGIC && get(1) == ON
}
/// Asks Radio for the controller, or lets it go, while no multiplexer is
/// open; an open one asks by itself. A board may keep the controller off
/// until then, and nothing opens a multiplexer to one that is off.
pub fn power(on: bool) {
    if state().is_none() && get(3) != on as u32 {
        set(3, on as u32);
    }
}
/// The multiplexer's clients (the Bluetooth host's own place among them).
pub fn clients() -> usize {
    state().as_ref().map_or(0, |b| b.0.clients())
}
/// Whether any app has /dev/violet/hci open.
pub fn is_open() -> bool {
    state().as_ref().map_or(false, |b| b.0.clients() > 0)
}

/// A client for process `pid` of app `app` (its Shield owner name; `system`:
/// a core app from the boot image), or None when this process or another of
/// the same app already has one or no place is left (hcimux.rs `open`). The
/// first client powers the controller and drops what arrived before.
pub fn open(pid: u32, app: &[u8], system: bool) -> Option<u8> {
    let s = state();
    if s.is_none() {
        // Not while a reset after a fault is outstanding (`restart`).
        if !settle() {
            return None;
        }
        set(3, 1);
        set(7, get(6));
        *s = Some(alloc::boxed::Box::new((mux::Mux::new(now_ms()), up())));
    }
    s.as_mut().unwrap().0.open(pid, app, system)
}
/// Ends client `c`: the multiplexer disconnects its links and stops what it
/// ran (tick finishes that after the last client is gone).
pub fn close(c: u8) {
    let Some(b) = state().as_mut() else { return };
    b.0.close(c, now_ms());
    pump();
    tick();
}
/// Called from the runtime's poll: keeps the multiplexer's own commands going
/// while no app reads, and lets it go once the last client's clean-up is done
/// (or the controller is off, which ends everything anyway).
pub fn tick() {
    if state().is_none() {
        settle();
        return;
    }
    pump();
    if state().as_ref().map_or(false, |b| b.0.clients() == 0 && (b.0.idle() || !up())) {
        set(3, 0);
        *state() = None;
    }
}

/// The length of the complete packet at the front of the event ring, if any.
/// A byte that starts no packet is skipped, so the stream resynchronizes.
/// Err: Radio restarted the controller.
fn next() -> Result<Option<u32>, ()> {
    loop {
        let head = get(6);
        let tail = get(7);
        let have = head.wrapping_sub(tail);
        if have > RX_SIZE {
            set(7, head);
            return Err(());
        }
        if have == 0 {
            return Ok(None);
        }
        let need = match rx_byte(tail) {
            4 if have >= 3 => 3 + rx_byte(tail + 2) as u32,
            2 if have >= 5 => 5 + u32::from(u16::from_le_bytes([rx_byte(tail + 3), rx_byte(tail + 4)])),
            4 | 2 => return Ok(None),
            _ => {
                set(7, tail.wrapping_add(1));
                continue;
            }
        };
        return Ok((have >= need).then_some(need));
    }
}
fn space() -> u32 {
    TX_SIZE - get(4).wrapping_sub(get(5)).min(TX_SIZE)
}
/// Moves the controller's packets into the multiplexer and its packets
/// into the command ring, as far as there is room.
fn pump() {
    let Some(b) = state().as_mut() else { return };
    let (m, was_up) = &mut **b;
    let now = now_ms();
    let on = up();
    if on && !*was_up {
        set(7, get(6));
        m.restarted(now);
    }
    *was_up = on;
    if !on {
        return;
    }
    loop {
        match next() {
            Err(()) => m.restarted(now),
            Ok(Some(n)) => {
                fence(Ordering::Acquire);
                let tail = get(7);
                let p: alloc::vec::Vec<u8> = (0..n).map(|k| rx_byte(tail.wrapping_add(k))).collect();
                set(7, tail.wrapping_add(n));
                m.receive(&p, now);
            }
            Ok(None) => break,
        }
    }
    m.poll(now);
    while let Some(p) = m.out.first() {
        if space() < p.len() as u32 {
            break;
        }
        write(p);
        m.out.remove(0);
    }
}
/// One packet into the command ring (the caller checked there is room).
fn write(p: &[u8]) {
    let mut head = get(4);
    for &b in p {
        unsafe { ((tx() + (head % TX_SIZE) as usize) as *mut u8).write_volatile(b) };
        head = head.wrapping_add(1);
    }
    fence(Ordering::Release);
    set(4, head);
}

pub fn readable(c: u8) -> bool {
    pump();
    up() && state().as_ref().map_or(false, |b| b.0.readable(c))
}
pub fn writable(c: u8) -> bool {
    pump();
    up() && state().as_ref().map_or(false, |b| b.0.writable(c))
}
/// One packet for client `c`, cut to `max` bytes, if one is waiting.
pub fn take(c: u8, max: usize) -> Option<alloc::vec::Vec<u8>> {
    pump();
    let mut p = state().as_mut()?.0.take(c)?;
    p.truncate(max);
    Some(p)
}
/// One packet from client `c`.
pub fn send(c: u8, p: &[u8]) -> Result<(), mux::Refusal> {
    let Some(b) = state().as_mut() else { return Err(mux::Refusal::Invalid) };
    let r = b.0.write(c, p, now_ms());
    pump();
    r
}
