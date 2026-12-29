//! Starting Qualcomm's WCN39xx Bluetooth controller over a UART, and framing
//! its H4 stream. No hardware here: the UART, the supplies and the clock are
//! behind `Port`, so test_bt_qca.rs runs the whole of it against a pretend
//! controller. bt.rs joins it to the UART (bt_uart.rs) and to the HCI pages.
//!
//! The order is Linux's (drivers/bluetooth/hci_qca.c, btqca.c). The firmware
//! chosen for a chip, and the bytes changed in its NVM, are the stock phone's
//! (android.hardware.bluetooth@1.0-impl-qti.so: LoadPatchMaptable and
//! ReadTlvInfo with in-band sleep off).
//!
//! 1. Supplies on. The chip listens on its receive line for a pulse, not for
//!    HCI: 0xC0 at 2400 baud is off, 0xFC at 115200 is on.
//! 2. Ask its version. It names the patch and the NVM (firmware pack).
//! 3. Both sides to 3.2 Mbaud, then the patch and the NVM in 243-byte pieces.
//! 4. HCI Reset. It is an ordinary controller from here.
//!
//! In-band sleep (IBS) stays off: the controller then never sleeps while it
//! is powered, so bt.rs powers it off when nothing uses it.

/// Keep the Bluetooth off/on pulses out of WLAN firmware startup on
/// the shared WCN39xx. No scan or association is required. Retain the
/// independent Bluetooth fallback if WLAN never becomes ready.
pub fn can_power_on(wlan_mac: [u8; 6], waited_ms: u32) -> bool {
    (wlan_mac != [0; 6] && wlan_mac != [0xff; 6]) || waited_ms >= 30_000
}

pub const RESET: u16 = 0x0c03;
const READ_ADDR: u16 = 0x1009;
const READ_VERSION: u16 = 0x1001;
const EDL: u16 = 0xfc00;
const SET_BAUD: u16 = 0xfc48;
const EDL_VERSION: u8 = 0x19;
const EDL_TLV: u8 = 0x1e;
const SEGMENT: usize = 243;
const IBS_WAKE_ACK: u8 = 0xfc;
const IBS_WAKE: u8 = 0xfd;
const IBS_SLEEP: u8 = 0xfe;

pub const BOOT_BAUD: u32 = 115_200;
const PULSE_BAUD: u32 = 2400;
/// The controller's code and the rate, the fastest first. The last start of
/// a series uses the slower one, for a board whose lines do not carry 3.2 M.
const RATES: [(u8, u32); 2] = [(17, 3_200_000), (16, 1_600_000)];

/// The longest packet either way: ACL data of 1021 bytes and its header.
pub const PACKET: usize = 1028;

/// Why a start or a running controller failed (`Chip::error`), below the step
/// in the high half: hci.rs's error word, and `bt_error` over USB.
pub mod error {
    pub const SUPPLY: u32 = 0x10;
    pub const UART: u32 = 0x11;
    pub const TIMEOUT: u32 = 0x12;
    pub const SEND: u32 = 0x13;
    pub const NO_FIRMWARE: u32 = 0x14;
    pub const BAD_FIRMWARE: u32 = 0x15;
    pub const REFUSED: u32 = 0x100;
    pub const HARDWARE: u32 = 0x20;
    pub const SILENT: u32 = 0x21;
    pub const GARBAGE: u32 = 0x22;
}

pub trait Port {
    fn now(&self) -> u32;
    /// The chip's supplies. They are shared with Wi-Fi and are only ever voted on.
    fn supplies(&mut self) -> bool;
    /// Both directions, with nothing being sent. False if the UART is not usable.
    fn baud(&mut self, baud: u32) -> bool;
    /// On: RTS follows the receive FIFO and CTS holds the sender. Off: the
    /// chip is told to wait (RTS) and its CTS is ignored.
    fn flow(&mut self, on: bool);
    /// Takes the packet to send, or refuses while the last one is going out.
    fn send(&mut self, p: &[u8]) -> bool;
    /// Nothing left to send, the last bit included.
    fn sent(&mut self) -> bool;
    /// Stops what is being sent and drops what was received.
    fn clear(&mut self);
    fn receive(&mut self) -> Option<u8>;
}

/// The firmware pack build.py makes (bt_firmware.py): "BTP1", a count, then
/// SoC, product, patch offset and length, NVM offset and length for each chip.
#[derive(Clone, Copy)]
pub struct Pack<'a>(pub &'a [u8]);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Files {
    patch: (usize, usize),
    nvm: (usize, usize),
}
impl<'a> Pack<'a> {
    pub const MAGIC: u32 = 0x3150_5442;
    fn word(&self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.0.get(at..at + 4)?.try_into().ok()?))
    }
    fn span(&self, at: usize) -> Option<(usize, usize)> {
        let (start, len) = (self.word(at)? as usize, self.word(at + 4)? as usize);
        (len >= 28 && start.checked_add(len)? <= self.0.len()).then_some((start, len))
    }
    pub fn find(&self, soc: u32, product: u32) -> Option<Files> {
        if self.word(0)? != Self::MAGIC {
            return None;
        }
        (0..self.word(4)?.min(32) as usize).map(|k| 8 + k * 24).find_map(|at| {
            (self.word(at)? == soc && self.word(at + 4)? == product)
                .then(|| Some(Files { patch: self.span(at + 8)?, nvm: self.span(at + 16)? }))?
        })
    }
    fn bytes(&self, span: (usize, usize)) -> &'a [u8] {
        &self.0[span.0..span.0 + span.1]
    }
}

/// Where in the NVM file the bytes to change are (0: the tag is absent).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Tags {
    address: usize,
    transport: usize,
    sleep: usize,
}
impl Tags {
    /// The first set of tags only, as Linux and the stock phone read it: a
    /// type 4 header may enclose it, and a signature may follow it.
    pub fn read(nvm: &[u8]) -> Option<Tags> {
        let head = |at: usize| Some(u32::from_le_bytes(nvm.get(at..at + 4)?.try_into().ok()?));
        let (mut at, mut h) = (4usize, head(0)?);
        if h & 0xff == 4 {
            h = head(4)?;
            at = 8;
        }
        if h & 0xff != 2 {
            return None;
        }
        let end = at.checked_add((h >> 8) as usize)?;
        if end > nvm.len() {
            return None;
        }
        let mut t = Tags::default();
        while at + 12 <= end {
            let id = u16::from_le_bytes([nvm[at], nvm[at + 1]]);
            let len = u16::from_le_bytes([nvm[at + 2], nvm[at + 3]]) as usize;
            let data = at + 12;
            if data + len > end {
                return None;
            }
            match id {
                2 if len == 6 => t.address = data,
                17 if len >= 3 => t.transport = data,
                27 if len >= 1 => t.sleep = data,
                _ => {}
            }
            at = data + len;
        }
        // Without this one the controller would answer at a rate of its own.
        (t.transport != 0).then_some(t)
    }
    /// Changes the bytes of the file from `from` on that `piece` holds.
    fn apply(&self, piece: &mut [u8], from: usize, baud: u8, address: Option<[u8; 6]>) {
        let mut put = |at: usize, f: &dyn Fn(u8) -> u8| {
            if at != 0 && at >= from && at < from + piece.len() {
                piece[at - from] = f(piece[at - from]);
            }
        };
        if self.transport != 0 {
            put(self.transport, &|b| b & 0x7f); // no in-band sleep
            put(self.transport + 2, &|_| baud);
        }
        put(self.sleep, &|b| b & 0xfe); // no deep sleep without it
        if let (Some(a), true) = (address, self.address != 0) {
            // Most significant byte first here, least in the file.
            for k in 0..6 {
                put(self.address + k, &|_| a[5 - k]);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Step {
    Off = 0,
    PulseOff = 1,
    PulseOn = 2,
    Boot = 3,
    Version = 4,
    Baud = 5,
    Settle = 6,
    Patch = 7,
    PatchDone = 8,
    Nvm = 9,
    Reset = 10,
    Address = 11,
    Local = 12,
    On = 13,
    Failed = 14,
}

/// Pieces of the H4 stream.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Frame {
    None,
    Packet,
    Bad,
}

pub struct Chip {
    pub step: Step,
    /// The step in bits 16.., the reason below (`error`).
    pub error: u32,
    pub soc: u32,
    pub product: u32,
    pub rom: u16,
    pub patch: u16,
    /// Read from the controller, most significant byte first.
    pub address: [u8; 6],
    /// Read Local Version Information after its status byte.
    pub local: [u8; 8],
    /// Starts since it last ran or was asked for.
    pub tries: u32,
    pub restarts: u32,
    pub bad: u32,
    pub received: u32,
    pub sent: u32,
    since: u32,
    /// The step's bytes are on the wire (its wait starts there).
    away: bool,
    files: Files,
    tags: Tags,
    at: usize,
    /// The last piece sent must be answered before the next.
    waiting: bool,
    rate: usize,
    frame: [u8; PACKET],
    have: usize,
    junk: u32,
    /// A command of the host's has had no answer since then.
    asked: Option<u32>,
}

/// How long a start waits for an answer, and how long a running controller
/// may leave a command unanswered (a page or an inquiry is answered at once
/// with a Command Status).
const ANSWER_MS: u32 = 2000;
const SILENT_MS: u32 = 5000;
const TRIES: u32 = 3;
const RETRY_MS: u32 = 30_000;

impl Chip {
    pub const fn new() -> Chip {
        Chip {
            step: Step::Off, error: 0, soc: 0, product: 0, rom: 0, patch: 0, address: [0; 6], local: [0; 8],
            tries: 0, restarts: 0, bad: 0, received: 0, sent: 0, since: 0, away: false,
            files: Files { patch: (0, 0), nvm: (0, 0) }, tags: Tags { address: 0, transport: 0, sleep: 0 },
            at: 0, waiting: false, rate: 0, frame: [0; PACKET], have: 0, junk: 0, asked: None,
        }
    }
    pub fn on(&self) -> bool {
        self.step == Step::On
    }
    pub fn starting(&self) -> bool {
        !matches!(self.step, Step::Off | Step::On | Step::Failed)
    }
    fn go(&mut self, step: Step, now: u32) {
        self.step = step;
        self.since = now;
        self.away = false;
    }
    fn after(&self, now: u32, ms: u32) -> bool {
        // `since` may be later than `now`: a pass reads the clock once, and
        // `download` notes when a piece went. That is no time, not 49 days.
        now.wrapping_sub(self.since) as i32 >= ms as i32
    }
    fn fail(&mut self, p: &mut impl Port, reason: u32) {
        self.error = (self.step as u32) << 16 | reason;
        p.clear();
        self.have = 0;
        let now = p.now();
        if self.tries >= TRIES {
            Self::pulse_off(p);
            self.go(Step::Failed, now);
        } else {
            self.begin(p);
        }
    }
    /// Asks for the controller. After a failed series it is tried again when
    /// it is asked for anew (`power_off` between), or half a minute later.
    pub fn power_on(&mut self, p: &mut impl Port) {
        match self.step {
            Step::Off => {}
            Step::Failed if self.after(p.now(), RETRY_MS) => {}
            _ => return,
        }
        self.tries = 0;
        self.error = 0;
        self.begin(p);
    }
    fn begin(&mut self, p: &mut impl Port) {
        self.tries += 1;
        self.rate = (self.tries == TRIES) as usize;
        self.asked = None;
        self.waiting = false;
        self.junk = 0;
        self.have = 0;
        let now = p.now();
        self.go(Step::PulseOff, now);
        if !p.supplies() {
            self.error = (self.step as u32) << 16 | error::SUPPLY;
            self.go(Step::Failed, now);
            return;
        }
        p.clear();
        // Off first: a controller left running by an earlier start of Radio
        // is at a rate and in a state nobody here knows.
        if !p.baud(PULSE_BAUD) {
            self.error = (self.step as u32) << 16 | error::UART;
            self.go(Step::Failed, now);
            return;
        }
        p.flow(false);
        p.send(&[0xc0]);
    }
    /// Lets the controller go. Its links end with it.
    pub fn power_off(&mut self, p: &mut impl Port) {
        if self.step == Step::Off {
            return;
        }
        if self.step != Step::Failed {
            p.clear();
            Self::pulse_off(p);
        }
        let now = p.now();
        self.go(Step::Off, now);
    }
    fn pulse_off(p: &mut impl Port) {
        if p.baud(PULSE_BAUD) {
            p.flow(false);
            p.send(&[0xc0]);
        }
    }
    /// The running controller is of no use any more: start it again.
    fn restart(&mut self, p: &mut impl Port, reason: u32) {
        self.restarts += 1;
        self.tries = 0;
        self.error = (Step::On as u32) << 16 | reason;
        self.begin(p);
    }

    fn command(&mut self, p: &mut impl Port, opcode: u16, params: &[u8]) -> bool {
        let mut c = [0u8; 4 + 2 + SEGMENT];
        let [lo, hi] = opcode.to_le_bytes();
        c[..4].copy_from_slice(&[1, lo, hi, params.len() as u8]);
        c[4..4 + params.len()].copy_from_slice(params);
        p.send(&c[..4 + params.len()])
    }

    /// The length of the packet being received, once its header is there.
    fn need(&self) -> Option<usize> {
        let f = &self.frame;
        match f[0] {
            4 if self.have >= 3 => Some(3 + f[2] as usize),
            3 if self.have >= 4 => Some(4 + f[3] as usize),
            2 if self.have >= 5 => Some(5 + u16::from_le_bytes([f[3], f[4]]) as usize),
            _ => None,
        }
    }
    fn whole(&self) -> bool {
        self.need() == Some(self.have)
    }

    /// The next whole packet, into `frame[..have]`. In-band sleep's bytes come
    /// between packets; it is off, so one is answered or dropped. A packet
    /// stays the next one until its reader sets `have` to 0.
    fn next(&mut self, p: &mut impl Port) -> Frame {
        if self.whole() {
            return Frame::Packet;
        }
        while let Some(b) = p.receive() {
            if self.have == 0 && !matches!(b, 2 | 3 | 4) {
                match b {
                    IBS_WAKE => {
                        p.send(&[IBS_WAKE_ACK]);
                    }
                    IBS_SLEEP | IBS_WAKE_ACK => {}
                    _ => {
                        self.bad = self.bad.wrapping_add(1);
                        self.junk += 1;
                        if self.junk > 64 {
                            return Frame::Bad;
                        }
                    }
                }
                continue;
            }
            self.frame[self.have] = b;
            self.have += 1;
            if self.need().is_some_and(|n| n > PACKET) {
                self.bad = self.bad.wrapping_add(1);
                return Frame::Bad;
            }
            if self.whole() {
                self.junk = 0;
                self.received = self.received.wrapping_add(1);
                return Frame::Packet;
            }
        }
        Frame::None
    }

    /// Whether the packet answers `opcode`: its status and what follows it.
    /// The vendor's answers come as a vendor event or a Command Complete
    /// (wcn3991 and later); both say 0 for success, then the request.
    fn answer(&self, opcode: u16) -> Option<(u8, &[u8])> {
        let e = &self.frame[..self.have];
        if e[0] != 4 {
            return None;
        }
        let q = &e[3..];
        match e[1] {
            0x0e if q.len() >= 4 && u16::from_le_bytes([q[1], q[2]]) == opcode => Some((q[3], &q[4..])),
            0x0f if q.len() >= 4 && u16::from_le_bytes([q[2], q[3]]) == opcode && q[0] != 0 => Some((q[0], &[])),
            0xff if opcode == EDL && q.len() >= 2 => Some((q[0], &q[1..])),
            _ => None,
        }
    }

    fn read_version(&mut self) -> Option<Result<(), u32>> {
        let (status, r) = self.answer(EDL)?;
        if status != 0 {
            return Some(Err(error::REFUSED | u32::from(status)));
        }
        // Vendor event: 0x02 and the version. Command Complete: the request,
        // one byte more, and the version.
        let v: [u8; 12] = match (r.first()?, r.len()) {
            (0x02, 13) => r[1..13].try_into().ok()?,
            (&EDL_VERSION, 14) => r[2..14].try_into().ok()?,
            _ => return None,
        };
        self.product = u32::from_le_bytes([v[0], v[1], v[2], v[3]]);
        self.patch = u16::from_le_bytes([v[4], v[5]]);
        self.rom = u16::from_le_bytes([v[6], v[7]]);
        self.soc = u32::from_le_bytes([v[8], v[9], v[10], v[11]]);
        Some(Ok(()))
    }

    /// The next piece of a file. Ok(true) when all of it is there and answered.
    fn download(&mut self, p: &mut impl Port, file: &[u8], quiet: bool, address: Option<[u8; 6]>) -> Result<bool, u32> {
        loop {
            if self.waiting {
                match self.next(p) {
                    Frame::Packet => {
                        let r = self.answer(EDL).map(|(status, _)| status);
                        self.have = 0;
                        match r {
                            Some(0) => {
                                self.waiting = false;
                                self.since = p.now();
                                if self.at == file.len() {
                                    return Ok(true);
                                }
                            }
                            Some(status) => return Err(error::REFUSED | u32::from(status)),
                            None => {}
                        }
                        continue;
                    }
                    Frame::Bad => return Err(error::GARBAGE),
                    Frame::None => return Ok(false),
                }
            }
            let n = SEGMENT.min(file.len() - self.at);
            let mut c = [0u8; 2 + SEGMENT];
            c[0] = EDL_TLV;
            c[1] = n as u8;
            c[2..2 + n].copy_from_slice(&file[self.at..self.at + n]);
            if self.step == Step::Nvm {
                self.tags.apply(&mut c[2..2 + n], self.at, RATES[self.rate].0, address);
            }
            if !self.command(p, EDL, &c[..2 + n]) {
                return Ok(false);
            }
            self.at += n;
            self.since = p.now();
            // The patch says whether each piece is answered; the last always is.
            self.waiting = !quiet || self.at == file.len();
        }
    }

    /// One pass. True while there is more to do at once (a start in progress).
    /// `address` is what the controller is to be called, if anything.
    pub fn poll(&mut self, p: &mut impl Port, pack: Pack, address: Option<[u8; 6]>) -> bool {
        let now = p.now();
        if !self.starting() {
            return false;
        }
        if !self.away {
            if !p.sent() {
                // A chip that is off or wedged holds CTS: do not wait for ever.
                if self.after(now, ANSWER_MS) {
                    self.fail(p, error::SEND);
                }
                return true;
            }
            if !matches!(self.step, Step::Patch | Step::Nvm) {
                self.away = true;
                self.since = now;
            }
        }
        match self.step {
            Step::PulseOff if self.after(now, 10) => {
                p.baud(BOOT_BAUD);
                self.go(Step::PulseOn, now);
                p.send(&[0xfc]);
            }
            Step::PulseOn if self.after(now, 100) => {
                // It has started. Its line was floating until now.
                p.clear();
                p.flow(true);
                self.go(Step::Version, now);
                self.command(p, EDL, &[EDL_VERSION]);
            }
            Step::Version => match self.next(p) {
                Frame::Packet => {
                    let r = self.read_version();
                    self.have = 0;
                    match r {
                        None => {}
                        Some(Err(e)) => self.fail(p, e),
                        Some(Ok(())) => {
                            let found = pack.find(self.soc, self.product).ok_or(error::NO_FIRMWARE).and_then(|f| {
                                let tags = Tags::read(pack.bytes(f.nvm)).ok_or(error::BAD_FIRMWARE)?;
                                Ok((f, tags))
                            });
                            match found {
                                Ok((files, tags)) => {
                                    (self.files, self.tags) = (files, tags);
                                    p.flow(false);
                                    self.go(Step::Baud, now);
                                    self.command(p, SET_BAUD, &[RATES[self.rate].0]);
                                }
                                Err(e) => {
                                    // Trying again would find the same chip.
                                    self.tries = TRIES;
                                    self.fail(p, e);
                                }
                            }
                        }
                    }
                }
                Frame::Bad => self.fail(p, error::GARBAGE),
                Frame::None if self.after(now, ANSWER_MS) => self.fail(p, error::TIMEOUT),
                Frame::None => {}
            },
            Step::Baud if self.after(now, 10) => {
                p.baud(RATES[self.rate].1);
                p.clear();
                p.flow(true);
                self.go(Step::Settle, now);
            }
            // Some of these chips answer the change at the new rate, some do
            // not; whatever comes is not for anybody.
            Step::Settle if self.after(now, 50) => {
                p.clear();
                self.have = 0;
                self.at = 0;
                self.waiting = false;
                self.go(Step::Patch, now);
            }
            Step::Patch | Step::Nvm => {
                let nvm = self.step == Step::Nvm;
                let file = pack.bytes(if nvm { self.files.nvm } else { self.files.patch });
                // tlv_type_patch download_mode: 1 and 3 leave the pieces unanswered.
                let quiet = !nvm && matches!(file[14], 1 | 3);
                match self.download(p, file, quiet, address) {
                    Err(e) => self.fail(p, e),
                    Ok(true) if nvm => {
                        self.go(Step::Reset, now);
                        self.command(p, RESET, &[]);
                    }
                    Ok(true) => self.go(Step::PatchDone, now),
                    Ok(false) if self.after(now, ANSWER_MS) => self.fail(p, error::TIMEOUT),
                    Ok(false) => {}
                }
            }
            Step::PatchDone if self.after(now, 10) => {
                self.at = 0;
                self.waiting = false;
                self.go(Step::Nvm, now);
            }
            Step::Reset | Step::Address | Step::Local => {
                let opcode = match self.step {
                    Step::Reset => RESET,
                    Step::Address => READ_ADDR,
                    _ => READ_VERSION,
                };
                match self.next(p) {
                    Frame::Packet => {
                        let mut data = [0u8; 8];
                        let r = self.answer(opcode).map(|(status, r)| {
                            let n = r.len().min(8);
                            data[..n].copy_from_slice(&r[..n]);
                            status
                        });
                        self.have = 0;
                        match (r, self.step) {
                            (None, _) => {}
                            (Some(0), Step::Reset) => {
                                self.go(Step::Address, now);
                                self.command(p, READ_ADDR, &[]);
                            }
                            (Some(0), Step::Address) => {
                                for k in 0..6 {
                                    self.address[k] = data[5 - k];
                                }
                                self.go(Step::Local, now);
                                self.command(p, READ_VERSION, &[]);
                            }
                            (Some(0), _) => {
                                self.local = data;
                                self.tries = 0;
                                self.error = 0;
                                self.go(Step::On, now);
                                return false;
                            }
                            (Some(status), _) => self.fail(p, error::REFUSED | u32::from(status)),
                        }
                    }
                    Frame::Bad => self.fail(p, error::GARBAGE),
                    Frame::None if self.after(now, ANSWER_MS) => self.fail(p, error::TIMEOUT),
                    Frame::None => {}
                }
            }
            _ => {}
        }
        true
    }

    /// The running controller's next packet for the host. None when there is
    /// none, or when the controller had to be started again (`on` is false).
    /// The packet is the caller's until it calls `taken`.
    pub fn packet(&mut self, p: &mut impl Port) -> Option<&[u8]> {
        if !self.on() {
            return None;
        }
        loop {
            match self.next(p) {
                Frame::None => break,
                Frame::Bad => {
                    self.restart(p, error::GARBAGE);
                    return None;
                }
                Frame::Packet => {
                    let f = &self.frame;
                    match (f[0], f[1]) {
                        // Hardware Error: the controller has stopped.
                        (4, 0x10) => {
                            self.restart(p, error::HARDWARE);
                            return None;
                        }
                        // The vendor's own events, and its log as ACL data
                        // on a handle that is no link: not HCI's.
                        (4, 0xff) => self.have = 0,
                        (2, _) if u16::from_le_bytes([f[1], f[2]]) == 0x2edc => self.have = 0,
                        (2 | 4, _) => {
                            if f[0] == 4 && matches!(f[1], 0x0e | 0x0f) {
                                self.asked = None;
                            }
                            return Some(&self.frame[..self.have]);
                        }
                        _ => self.have = 0,
                    }
                }
            }
        }
        if self.asked.is_some_and(|t| p.now().wrapping_sub(t) >= SILENT_MS) {
            self.restart(p, error::SILENT);
        }
        None
    }
    pub fn taken(&mut self) {
        self.have = 0;
    }
    /// One packet of the host's. False while the last is still going out.
    pub fn write(&mut self, p: &mut impl Port, packet: &[u8]) -> bool {
        if !self.on() || !p.send(packet) {
            return false;
        }
        self.sent = self.sent.wrapping_add(1);
        // Host Number Of Completed Packets has no answer.
        if packet[0] == 1 && packet[1..3] != [0x35, 0x0c] && self.asked.is_none() {
            self.asked = Some(p.now());
        }
        true
    }
}
