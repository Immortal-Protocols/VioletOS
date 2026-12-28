//! The Bluetooth controller's UART: TOP QUP serial engine 3 (0x04a8c000),
//! GENI v4 in FIFO mode, polled. Registers and their order are Linux's
//! (drivers/tty/serial/qcom_geni_serial.c, include/linux/soc/qcom/geni-se.h).
//!
//! The loader muxes GPIO 8-11 to the engine and starts its clock
//! (loader.c, fogona_bluetooth_uart), so Radio holds this one page and no
//! clock controller or pin. The clock is fixed: 16 times 3.2 MHz as the
//! divider sees it, on an engine that samples 16 or 32 times a bit.
//!
//! Receiving takes one byte in each FIFO word. Four would hold more, but the
//! engine closes a word early whenever the line rests, and with several such
//! words waiting only the last one's length can be known. RTS holds the
//! controller while the FIFO is nearly full, so a late poll loses nothing.
use super::qca::{Port, BOOT_BAUD, PACKET};

/// Baud rate at divider 1.
const TOP_BAUD: u32 = 3_200_000;
const PROTOCOL_UART: u32 = 2;

const OUTPUT_CTRL: usize = 0x24;
const FORCE_DEFAULT: usize = 0x20;
const CGC_CTRL: usize = 0x28;
const STATUS: usize = 0x40;
const M_CLK: usize = 0x48;
const S_CLK: usize = 0x4c;
const FW_REVISION: usize = 0x68;
const CLK_SEL: usize = 0x7c;
const LOOPBACK: usize = 0x22c;
const BYTE_GRAN: usize = 0x254;
const DMA_MODE: usize = 0x258;
const TX_TRANS_CFG: usize = 0x25c;
const TX_PACKING: usize = 0x260;
const TX_WORD_LEN: usize = 0x268;
const TX_STOP_LEN: usize = 0x26c;
const TX_TRANS_LEN: usize = 0x270;
const RX_TRANS_CFG: usize = 0x280;
const RX_PACKING: usize = 0x284;
const RX_WORD_LEN: usize = 0x28c;
const RX_STALE: usize = 0x294;
const TX_PARITY: usize = 0x2a4;
const RX_PARITY: usize = 0x2a8;
const MANUAL_RFR: usize = 0x2ac;
const M_CMD: usize = 0x600;
const M_CTRL: usize = 0x604;
const M_IRQ: usize = 0x610;
const M_IRQ_EN: usize = 0x614;
const M_IRQ_CLEAR: usize = 0x618;
const S_CMD: usize = 0x630;
const S_CTRL: usize = 0x634;
const S_IRQ_EN: usize = 0x644;
const S_IRQ_CLEAR: usize = 0x648;
const TX_FIFO: usize = 0x700;
const RX_FIFO: usize = 0x780;
const TX_FIFO_STATUS: usize = 0x800;
const RX_FIFO_STATUS: usize = 0x804;
const RX_WATERMARK: usize = 0x810;
const RX_RFR_WATERMARK: usize = 0x814;
const GSI_EVENT_EN: usize = 0xe18;
const HW_PARAM_0: usize = 0xe24;
const HW_PARAM_1: usize = 0xe28;
const DMA_GENERAL: usize = 0xe30;

const M_ACTIVE: u32 = 1;
const S_ACTIVE: u32 = 1 << 12;
const CANCEL: u32 = 4;
const ABORT: u32 = 2;

/// Registers and time, for the pretend engine of test_bt_uart.rs.
pub trait Bus {
    fn read(&self, at: usize) -> u32;
    fn write(&self, at: usize, v: u32);
    fn ms(&self) -> u32;
    /// A free-running microsecond counter.
    fn us(&self) -> u32;
    fn supplies(&self) -> bool;
}

pub struct Uart<B: Bus> {
    pub bus: B,
    ready: bool,
    depth: u32,
    tx: [u8; PACKET],
    len: usize,
    at: usize,
    /// The baud rate the loopback test measured, 0 before it, 1 if the bytes
    /// did not come back.
    pub measured: u32,
}

impl<B: Bus> Uart<B> {
    pub const fn new(bus: B) -> Self {
        Uart { bus, ready: false, depth: 0, tx: [0; PACKET], len: 0, at: 0, measured: 0 }
    }
    fn wait(&self, us: u32, done: impl Fn(&B) -> bool) -> bool {
        let start = self.bus.us();
        loop {
            if done(&self.bus) {
                return true;
            }
            if self.bus.us().wrapping_sub(start) >= us {
                return false;
            }
        }
    }
    fn stop_tx(&mut self) {
        for how in [CANCEL, ABORT] {
            if self.bus.read(STATUS) & M_ACTIVE == 0 {
                break;
            }
            self.bus.write(M_CTRL, how);
            self.wait(1000, |b| b.read(STATUS) & M_ACTIVE == 0);
        }
        self.bus.write(M_IRQ_CLEAR, u32::MAX);
        (self.len, self.at) = (0, 0);
    }
    fn stop_rx(&mut self) {
        for how in [CANCEL, ABORT] {
            if self.bus.read(STATUS) & S_ACTIVE == 0 {
                break;
            }
            self.bus.write(S_CTRL, how);
            self.wait(1000, |b| b.read(STATUS) & S_ACTIVE == 0);
        }
        // The FIFO is 64 words at most: a count that never falls is no FIFO.
        for _ in 0..256 {
            if self.bus.read(RX_FIFO_STATUS) & 0x1ff_ffff == 0 {
                break;
            }
            self.bus.read(RX_FIFO);
        }
        self.bus.write(S_IRQ_CLEAR, u32::MAX);
    }
    fn start_rx(&mut self) {
        self.bus.write(S_CMD, 1 << 27);
    }
    /// The engine's protocol and its FIFO's depth, for USB's status.
    pub fn identity(&self) -> u32 {
        (self.bus.read(FW_REVISION) >> 8 & 0xff) << 16 | self.depth
    }

    /// Sets the engine up once and checks it and its clock without the chip:
    /// bytes sent in loopback must come back, in the time their rate takes.
    fn prepare(&mut self) -> bool {
        if self.ready {
            return true;
        }
        if self.bus.read(FW_REVISION) >> 8 & 0xff != PROTOCOL_UART {
            return false;
        }
        self.depth = (self.bus.read(HW_PARAM_0) >> 16 & 0x3f).max(1);
        let rx_depth = self.bus.read(HW_PARAM_1) >> 16 & 0x3f;
        if self.depth < 8 || rx_depth < 16 {
            return false;
        }
        self.stop_tx();
        self.stop_rx();
        let b = &self.bus;
        b.write(M_IRQ_EN, 0);
        b.write(S_IRQ_EN, 0);
        b.write(CGC_CTRL, b.read(CGC_CTRL) | 0x7f);
        b.write(DMA_GENERAL, b.read(DMA_GENERAL) | 0xf);
        b.write(OUTPUT_CTRL, 0x7f);
        b.write(FORCE_DEFAULT, 1);
        b.write(DMA_MODE, b.read(DMA_MODE) & !1);
        b.write(GSI_EVENT_EN, 0);
        b.write(CLK_SEL, 0);
        // Four bytes a word out, one a word in, least significant bit first.
        b.write(TX_PACKING, 0x0e | 0x10e << 10);
        b.write(TX_PACKING + 4, 0x20e | 0x30f << 10);
        b.write(RX_PACKING, 0x0f);
        b.write(RX_PACKING + 4, 0);
        b.write(BYTE_GRAN, 0);
        // 8N1.
        b.write(TX_PARITY, 0);
        b.write(RX_PARITY, 0);
        b.write(RX_TRANS_CFG, 0);
        b.write(TX_WORD_LEN, 8);
        b.write(RX_WORD_LEN, 8);
        b.write(TX_STOP_LEN, 0);
        b.write(RX_STALE, 160);
        b.write(RX_WATERMARK, 2);
        // Room for the bytes a controller still sends after RTS rises.
        b.write(RX_RFR_WATERMARK, rx_depth - 6);
        self.ready = true;
        self.measured = self.loopback();
        // 2 % either way of the nominal 114286.
        self.ready = (112_000..=116_600).contains(&self.measured);
        self.ready
    }
    fn loopback(&mut self) -> u32 {
        const N: u32 = 32;
        self.bus.write(LOOPBACK, 3);
        self.rate(BOOT_BAUD);
        self.flow(false);
        let mut back = 0;
        let start = self.bus.us();
        self.send(&[0x55; N as usize]);
        let mut took = 0;
        while took < 20_000 && back < N {
            self.fill();
            while let Some(b) = self.receive() {
                back = if b == 0x55 { back + 1 } else { N + 1 };
            }
            took = self.bus.us().wrapping_sub(start);
        }
        self.stop_tx();
        self.stop_rx();
        self.bus.write(LOOPBACK, 0);
        // Ten bits a byte.
        if back == N { N * 10 * 1_000_000 / took.max(1) } else { 1 }
    }
    fn rate(&mut self, baud: u32) {
        self.stop_rx();
        let divider = ((TOP_BAUD + baud / 2) / baud).clamp(1, 0xfff);
        self.bus.write(M_CLK, 1 | divider << 4);
        self.bus.write(S_CLK, 1 | divider << 4);
        self.start_rx();
    }
    /// Moves what fits into the send FIFO.
    fn fill(&mut self) {
        if self.at >= self.len {
            return;
        }
        let used = self.bus.read(TX_FIFO_STATUS) & 0x0fff_ffff;
        for _ in used..self.depth {
            if self.at >= self.len {
                break;
            }
            let mut w = [0u8; 4];
            let n = (self.len - self.at).min(4);
            w[..n].copy_from_slice(&self.tx[self.at..self.at + n]);
            self.bus.write(TX_FIFO, u32::from_le_bytes(w));
            self.at += n;
        }
    }
}

impl<B: Bus> Port for Uart<B> {
    fn now(&self) -> u32 {
        self.bus.ms()
    }
    fn supplies(&mut self) -> bool {
        self.bus.supplies()
    }
    fn baud(&mut self, baud: u32) -> bool {
        if !self.prepare() {
            return false;
        }
        self.rate(baud);
        true
    }
    fn flow(&mut self, on: bool) {
        // CTS_MASK, then manual RFR "not ready".
        self.bus.write(TX_TRANS_CFG, if on { 0 } else { 2 });
        self.bus.write(MANUAL_RFR, if on { 0 } else { 1 << 31 | 2 });
    }
    fn send(&mut self, p: &[u8]) -> bool {
        if !self.ready || p.is_empty() || p.len() > PACKET || !self.sent() {
            return false;
        }
        self.tx[..p.len()].copy_from_slice(p);
        (self.len, self.at) = (p.len(), 0);
        self.bus.write(M_IRQ_CLEAR, u32::MAX);
        self.bus.write(TX_TRANS_LEN, p.len() as u32);
        self.bus.write(M_CMD, 1 << 27);
        self.fill();
        true
    }
    fn sent(&mut self) -> bool {
        if self.len == 0 {
            return true;
        }
        self.fill();
        if self.at == self.len && self.bus.read(M_IRQ) & 1 != 0 {
            self.len = 0;
            self.at = 0;
            return true;
        }
        false
    }
    fn clear(&mut self) {
        if self.ready {
            self.stop_tx();
            self.stop_rx();
            self.start_rx();
        }
    }
    fn receive(&mut self) -> Option<u8> {
        if !self.ready || self.bus.read(RX_FIFO_STATUS) & 0x1ff_ffff == 0 {
            return None;
        }
        Some(self.bus.read(RX_FIFO) as u8)
    }
}
