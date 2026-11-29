//! The Bluetooth host's place in the running Open Runtime: the one
//! `bluetooth::Service`, its `Edge` over hci.rs and the file system, the
//! loop's pass, HID input for the app in front, and /dev/violet/bluetooth.
//! Not built by the host tests (it reaches the shared HCI pages through
//! hci.rs); tests/integration drives bluetooth.rs's `Service` over a fake
//! controller instead.
//!
//! /dev/violet/bluetooth: each write is one or more command lines, each
//! read one event line (services/bluetooth/README.md lists both). Reads
//! give EAGAIN while nothing waits; poll says when something does.
use super::bluetooth::{self, Edge, Service, BONDS_FILE};
use super::{hci, sys, Runtime};
use alloc::vec::Vec;

static mut SERVICE: Option<Service> = None;
static mut DATA: bool = false;

/// The runtime is one thread; this is touched only from its loop.
pub fn service() -> &'static mut Service {
    unsafe { (*core::ptr::addr_of_mut!(SERVICE)).get_or_insert_with(Service::new) }
}
/// /data is read (mod.rs at boot, or `open_data` after the passcode).
pub fn data_ready() {
    unsafe { DATA = true };
}

fn now_ms() -> u64 {
    sys::now_ns() / 1_000_000
}

struct OrEdge<'a> {
    fs: &'a mut super::fs::Fs,
    entropy: &'a mut super::entropy::Drbg,
}
impl Edge for OrEdge<'_> {
    fn up(&self) -> bool {
        hci::up()
    }
    fn open(&mut self) -> Option<u8> {
        // The host is a system client of the multiplexer, as pid 0 (no app has it).
        hci::open(0, b"bluetooth", true)
    }
    fn close(&mut self, c: u8) {
        hci::close(c);
    }
    fn send(&mut self, c: u8, p: &[u8]) -> bool {
        hci::send(c, p).is_ok()
    }
    fn take(&mut self, c: u8) -> Option<Vec<u8>> {
        hci::take(c, 1100)
    }
    fn random(&mut self, out: &mut [u8]) -> bool {
        self.entropy.fill(out)
    }
    fn load(&mut self) -> Option<Vec<u8>> {
        if !unsafe { DATA } || !super::trusted_ui::opened() {
            return None;
        }
        Some(self.fs.contents(BONDS_FILE).map(|b| b.to_vec()).unwrap_or_default())
    }
    fn store(&mut self, bytes: &[u8]) {
        let now = (sys::now_ns() / 1_000_000_000) as u32;
        if let Some(f) = self.fs.writable(BONDS_FILE, true, true, now) {
            f.clear();
            f.extend_from_slice(bytes);
        }
    }
    fn log(&mut self, line: &str) {
        crate::log!("{}", line);
    }
}

/// One pass of the runtime's loop (mod.rs `poll_runtime`).
pub fn tick(rt: &mut Runtime) {
    let s = service();
    let mut e = OrEdge { fs: &mut rt.fs, entropy: &mut rt.entropy };
    s.poll(&mut e, now_ms());
    usb_log();
    if s.host.keys.is_empty() && s.host.motion.is_empty() {
        return;
    }
    let keys = core::mem::take(&mut s.host.keys);
    let motion = core::mem::take(&mut s.host.motion);
    // Only the app on screen, and never under system UI (the lock screen,
    // the passcode pad, a prompt): there the keys are dropped.
    if let Some(f) = bluetooth::recipient(rt.focused, super::trusted_ui::covers(), rt.foreground) {
        for ev in bluetooth::input_events(&keys, &motion, sys::now_ns() / 1000) {
            rt.event(f, ev);
        }
    }
}

// ---- the developer's client over USB ("@sys bt LINE") ----

static mut USB: Option<u8> = None;
/// A line from the Mac (sysui.rs lets only USB give `bt`): a system client
/// of its own, opened on first use; what it hears is logged (`usb_log`).
pub fn usb(line: &str) -> bool {
    let c = match unsafe { USB } {
        Some(c) => c,
        None => match open(true) {
            Some(c) => {
                unsafe { USB = Some(c) };
                c
            }
            None => return false,
        },
    };
    if line == "close" {
        close(c);
        unsafe { USB = None };
        return true;
    }
    write(c, line.as_bytes());
    true
}
fn usb_log() {
    if let Some(c) = unsafe { USB } {
        while let Some(l) = service().host.take(c) {
            crate::log!("bt-usb: {}", l);
        }
    }
}

// ---- /dev/violet/bluetooth ----

/// A client for an app (`system`: it holds the system capability). None
/// before /data is read or when every place is taken.
pub fn open(system: bool) -> Option<u8> {
    let s = service();
    if !s.loaded() {
        return None;
    }
    s.host.open(system)
}
pub fn close(c: u8) {
    service().host.close(c);
}
pub fn readable(c: u8) -> bool {
    service().host.readable(c)
}
/// The next line for client `c`, newline ended, cut to `max` bytes.
pub fn read(c: u8, max: usize) -> Option<Vec<u8>> {
    let mut b = bluetooth::line_bytes(service().host.take(c)?);
    b.truncate(max);
    Some(b)
}
/// Command lines from client `c`.
pub fn write(c: u8, data: &[u8]) {
    let s = service();
    let now = now_ms();
    for line in data.split(|&b| b == b'\n') {
        if let Ok(t) = core::str::from_utf8(line) {
            if !t.trim().is_empty() {
                s.host.line_in(c, t.trim(), now);
            }
        }
    }
}
