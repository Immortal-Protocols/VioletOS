//! The Bluetooth controller of Moto G Play 2024: a WCN39xx on its own UART
//! (bt_uart.rs), started by bt_qca.rs. Radio runs it because Radio already
//! votes the supplies it shares with Wi-Fi; it does not need Wi-Fi joined.
//!
//! The Bluetooth service (services/bluetooth) reaches it through the two
//! pages of runtime/open/hci.rs, at 0x0b040000 here. The layout is
//! targets/moto-g-pure/bt.rs's. Two things differ. The controller is powered
//! only while the service asks for it (word 3), and LINGER_MS longer, since
//! it does not sleep by itself (bt_qca.rs). And nothing is dropped when the
//! event ring is full: bytes stay in the UART and RTS holds the controller.
//!
//! Radio's own third page, 0x0b042000, is what USB's status shows
//! (`bt_...`, fogona_supervisor.h). It has counts, versions and the last
//! error, and never a byte of HCI traffic: that carries link keys.
#[path = "bt_qca.rs"]
mod qca;
#[path = "bt_uart.rs"]
mod uart;
use core::ptr::addr_of_mut;
use core::sync::atomic::{fence, Ordering};
use qca::{Chip, Pack, Step, PACKET};

const BASE: usize = 0x0b04_0000;
const TX: usize = BASE + 2048;
const TX_SIZE: u32 = 2048;
const RX: usize = BASE + 4096;
const RX_SIZE: u32 = 4096;
const MAGIC: u32 = 0x3149_4348; // "HCI1"
const OFF: u32 = 0;
const STARTING: u32 = 1;
const ON: u32 = 2;
const FAILED: u32 = 3;

const DIAG: usize = 0x0b04_2000;
const DIAG_MAGIC: u32 = 0x3144_5442; // "BTD1"
/// Serial engine 3, and the chip's SW_CTRL pin (GPIO 87, read-only).
const ENGINE: usize = 0x0c01_0000;
const SW_CTRL: usize = 0x0c01_1004;
/// The firmware pack, where the loader left it (wlan/memory.h FG_BT_PACK).
const PACK: usize = 0xc778_0000;
const PACK_SIZE: usize = 0x8_0000;

const LINGER_MS: u32 = 15_000;

extern "C" {
    /// Votes the I/O supply only Bluetooth needs (wlan/power.inc). The other
    /// three are Wi-Fi's too, at the same voltages. 0: the power processor's
    /// link is not open, or it refused.
    fn fg_bt_supply() -> i32;
    fn fg_driver_mac(mac: *mut u8);
}

struct Engine;
impl uart::Bus for Engine {
    fn read(&self, at: usize) -> u32 {
        unsafe { ((ENGINE + at) as *const u32).read_volatile() }
    }
    fn write(&self, at: usize, v: u32) {
        unsafe { ((ENGINE + at) as *mut u32).write_volatile(v) }
    }
    fn ms(&self) -> u32 {
        clock(1000) as u32
    }
    fn us(&self) -> u32 {
        clock(1_000_000) as u32
    }
    fn supplies(&self) -> bool {
        unsafe { fg_bt_supply() != 0 }
    }
}
/// The counter in units of 1/`hz` s. ticks() wraps every few minutes at
/// 19.2 MHz, which a linger or a retry could span: this reads all 64 bits.
fn clock(hz: u64) -> u64 {
    extern "C" {
        fn read_counter() -> u64;
        fn read_cntfrq() -> u64;
    }
    unsafe { read_counter() / (read_cntfrq() / hz).max(1) }
}

struct State {
    chip: Chip,
    uart: uart::Uart<Engine>,
    /// Since when nobody has asked for the controller.
    idle: Option<u32>,
    /// Since when it has been asked for.
    asked: Option<u32>,
    open: bool,
}
static mut STATE: State = State { chip: Chip::new(), uart: uart::Uart::new(Engine), idle: None, asked: None, open: false };

fn get(i: usize) -> u32 {
    unsafe { (BASE as *const u32).add(i).read_volatile() }
}
fn set(i: usize, v: u32) {
    unsafe { (BASE as *mut u32).add(i).write_volatile(v) }
}
fn tx_byte(at: u32) -> u8 {
    unsafe { ((TX + (at % TX_SIZE) as usize) as *const u8).read_volatile() }
}

fn wlan_mac() -> [u8; 6] {
    let mut mac = [0; 6];
    unsafe { fg_driver_mac(mac.as_mut_ptr()) };
    mac
}

/// The controller's address: the one Motorola gave this unit, which the
/// bootloader states (wlan/bt_address.h). The NVM's is the same on every
/// phone, and a headset would take two phones for one. Without it, Wi-Fi's
/// with the last byte one higher and marked as locally given; that is known
/// only once the modem runs, so a start waits for it (`service`): bonds hold
/// for one address.
fn address() -> Option<[u8; 6]> {
    let given = unsafe { &*((PACK + PACK_SIZE - 16) as *const [u8; 16]) };
    if given[..4] == *b"BTA1" {
        return given[4..10].try_into().ok();
    }
    let mut mac = wlan_mac();
    if mac == [0; 6] || mac == [0xff; 6] {
        return None;
    }
    mac[0] = mac[0] & 0xfe | 2;
    mac[5] = mac[5].wrapping_add(1);
    Some(mac)
}

fn pack() -> Pack<'static> {
    Pack(unsafe { core::slice::from_raw_parts(PACK as *const u8, PACK_SIZE) })
}

impl State {
    /// Whole packets from the controller, while the ring has room for them.
    fn receive(&mut self) -> bool {
        let mut moved = false;
        let mut head = get(6);
        while let Some(p) = self.chip.packet(&mut self.uart) {
            if RX_SIZE - head.wrapping_sub(get(7)).min(RX_SIZE) < p.len() as u32 {
                break;
            }
            for &b in p {
                unsafe { ((RX + (head % RX_SIZE) as usize) as *mut u8).write_volatile(b) };
                head = head.wrapping_add(1);
            }
            fence(Ordering::Release);
            set(6, head);
            self.chip.taken();
            moved = true;
        }
        moved
    }
    /// The service's packets, one at a time: the UART holds one.
    fn send(&mut self) -> bool {
        let mut moved = false;
        loop {
            let (head, tail) = (get(4), get(5));
            fence(Ordering::Acquire);
            let queued = head.wrapping_sub(tail);
            if queued < 4 {
                return moved;
            }
            let len = match tx_byte(tail) {
                1 => 4 + u32::from(tx_byte(tail + 3)),
                2 if queued >= 5 => 5 + u32::from(u16::from_le_bytes([tx_byte(tail + 3), tx_byte(tail + 4)])),
                2 => return moved,
                _ => PACKET as u32 + 1,
            };
            if len > PACKET as u32 || queued > TX_SIZE {
                // Not a packet a controller takes: drop everything queued.
                set(2, 0x30);
                set(5, head);
                return moved;
            }
            if queued < len {
                return moved;
            }
            let mut p = [0u8; PACKET];
            for (i, b) in p[..len as usize].iter_mut().enumerate() {
                *b = tx_byte(tail.wrapping_add(i as u32));
            }
            if !self.chip.write(&mut self.uart, &p[..len as usize]) {
                // Still sending: Radio's loop should come back at once.
                return true;
            }
            set(5, tail.wrapping_add(len));
            moved = true;
        }
    }
    fn publish(&self, state: u32) {
        let c = &self.chip;
        let a = c.address;
        let words = [
            DIAG_MAGIC,
            (c.step as u32) << 24 | state << 16 | c.tries << 8 | c.restarts & 0xff,
            c.error,
            c.soc,
            u32::from(c.rom) << 16 | u32::from(c.patch),
            c.product,
            self.uart.measured,
            if self.uart.measured == 0 { 0 } else { self.uart.identity() },
            unsafe { (SW_CTRL as *const u32).read_volatile() } & 1,
            c.received,
            c.sent,
            c.bad,
            u32::from_be_bytes([0, 0, a[0], a[1]]),
            u32::from_be_bytes([a[2], a[3], a[4], a[5]]),
            u32::from_le_bytes([c.local[0], c.local[1], c.local[2], c.local[3]]),
        ];
        for (i, w) in words.into_iter().enumerate() {
            unsafe { (DIAG as *mut u32).add(i).write_volatile(w) };
        }
    }
    fn service(&mut self, enabled: bool) -> bool {
        if !self.open {
            for i in [1, 2, 8, 9, 10, 11, 12, 13, 14, 15] {
                set(i, 0);
            }
            fence(Ordering::Release);
            set(0, MAGIC);
            self.open = true;
        }
        let now = clock(1000) as u32;
        // Word 3 belongs to the Bluetooth service. An explicit off overrides
        // its request without consuming it or waiting for the idle timeout.
        if !enabled {
            self.asked = None;
            self.idle = None;
            self.chip.power_off(&mut self.uart);
        } else if get(3) != 0 {
            self.idle = None;
            let since = *self.asked.get_or_insert(now);
            // A factory Bluetooth address is available before the shared
            // chip is ready. WMI publishes its MAC on successful init.
            if qca::can_power_on(wlan_mac(), now.wrapping_sub(since)) {
                self.chip.power_on(&mut self.uart);
            }
        } else {
            self.asked = None;
            let since = *self.idle.get_or_insert(now);
            // A failure is over once nobody asks: the next to ask tries anew.
            if self.chip.step == Step::Failed || !self.chip.starting() && now.wrapping_sub(since) >= LINGER_MS {
                self.chip.power_off(&mut self.uart);
            }
        }
        let was = get(1);
        let mut busy = self.chip.poll(&mut self.uart, pack(), address());
        if self.chip.on() {
            if was != ON {
                // Nothing written for an earlier controller goes to this one.
                set(5, get(4));
                let a = self.chip.address;
                set(12, u32::from_le_bytes([a[5], a[4], a[3], a[2]]));
                set(13, u32::from(u16::from_le_bytes([a[1], a[0]])));
                set(14, u32::from_le_bytes(self.chip.local[..4].try_into().unwrap()));
                set(15, u32::from_le_bytes(self.chip.local[4..].try_into().unwrap()));
                fence(Ordering::Release);
                set(1, ON);
            }
            busy |= self.receive();
            // `receive` may have found the controller stopped.
            if self.chip.on() {
                busy |= self.send();
            }
        }
        let state = match self.chip.step {
            Step::Off => OFF,
            Step::On => ON,
            Step::Failed => FAILED,
            _ => STARTING,
        };
        if get(1) != state {
            set(1, state);
        }
        if self.chip.error != 0 {
            set(2, self.chip.error);
        }
        set(9, self.chip.received);
        set(10, self.chip.sent);
        set(11, self.chip.bad);
        self.publish(state);
        busy
    }
}

/// Radio's loop calls this on every pass. True when it should come back
/// without resting: something moved, or is still going out.
pub fn service(enabled: bool) -> bool {
    unsafe { (*addr_of_mut!(STATE)).service(enabled) }
}
/// Whether the controller runs or is wanted: its UART is then read every millisecond.
pub fn on() -> bool {
    let s = unsafe { &*addr_of_mut!(STATE) };
    s.chip.on() || s.chip.starting() || get(3) != 0
}
