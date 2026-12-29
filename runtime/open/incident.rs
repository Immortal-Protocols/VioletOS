//! One local symptom. Only a versioned category and repeat count may reach
//! the data volume. A program hash and linked location live in RAM until
//! cleared, replaced or restarted. Never retain raw fault words or messages.
use super::Caller;

pub const FILE: &str = "/data/.incident";

/// seL4 AArch32 traps.S saves LR - 4 for UDF even in Thumb mode. Like the
/// SIGILL frame, report the actual 16-bit instruction, never a wrapped PC.
pub fn instruction_pc(pc: u32, thumb: bool) -> u64 {
    u64::from(pc) + if thumb { 2 } else { 0 }
}

pub fn allowed(c: &Caller) -> bool {
    c.settings && c.front && !c.locked && !c.covered && !c.usb
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Incident {
    BadAccess = 1,
    IllegalInstruction,
    Abort,
    FatalSignal,
    OutOfMemory,
    RuntimeRecovered,
    Python,
    Service,
    Stall,
    Panic,
    TrialDeadline,
}

impl Incident {
    pub fn for_signal(sig: u32) -> Self {
        match sig {
            11 => Self::BadAccess,
            4 => Self::IllegalInstruction,
            6 => Self::Abort,
            _ => Self::FatalSignal,
        }
    }

    pub fn visible_code(self, c: &Caller) -> Option<&'static str> {
        if !allowed(c) {
            return None;
        }
        Some(match self {
            Self::BadAccess => "V1-A11",
            Self::IllegalInstruction => "V1-A04",
            Self::Abort => "V1-A06",
            Self::FatalSignal => "V1-A00",
            Self::OutOfMemory => "V1-M01",
            Self::RuntimeRecovered => "V1-R01",
            Self::Python => "V1-P01",
            Self::Service => "V1-S01",
            Self::Stall => "V1-S02",
            Self::Panic => "V1-S03",
            Self::TrialDeadline => "V1-B01",
        })
    }
}

/// Exact file-backed text bounds of the main ELF. Never subtract its slide
/// from a different mapping such as ld.so, a JIT, a stub, a library or BSS.
#[derive(Clone, Copy, Default)]
pub enum Program {
    #[default]
    Unknown,
    Native { bias: u64, start: u64, size: u64, digest: [u8; 32] },
    Python { line: u32, digest: [u8; 32] },
}

impl Program {
    pub fn identify(text: Option<(u64, u64, u64)>, main: bool, python: bool, digest: Option<[u8; 32]>) -> Self {
        let Some(digest) = digest else { return Self::Unknown };
        if python && !main {
            return Self::Python { line: 0, digest };
        }
        match text {
            Some((bias, start, size)) if main => Self::Native { bias, start, size, digest },
            _ => Self::Unknown,
        }
    }

    pub fn linked_pc(self, pc: u64) -> Option<u64> {
        let Self::Native { bias, start, size, .. } = self else { return None };
        let linked = pc.checked_sub(bias)?;
        (linked.checked_sub(start)? < size).then_some(linked)
    }

    /// Untrusted hint from this process alone, consumed only on a failed
    /// interpreter exit. The caller cannot name a program or forge its hash.
    pub fn traceback(&mut self, arg: &str) -> bool {
        let Self::Python { line: last, .. } = self else { return false };
        let Ok(line @ 1..=1_000_000) = arg.parse::<u32>() else { return false };
        *last = line;
        true
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Location {
    pub digest: [u8; 32],
    pub value: u64,
}

#[derive(Default)]
pub struct Book {
    pub last: Option<Incident>,
    pub count: u16,
    pub location: Option<Location>,
    pub previous: bool,
    pub service: Option<u32>,
    serial: u32,
    dirty: bool,
    saved_at: Option<u64>,
}

impl Book {
    /// Constant space, no allocation, disk I/O or symbolication on the fault path.
    pub fn note(&mut self, kind: Incident, location: Option<Location>) {
        self.count = if !self.previous && self.last == Some(kind) && self.location == location {
            self.count.saturating_add(1)
        } else {
            1
        };
        self.previous = false;
        self.service = None;
        self.last = Some(kind);
        self.location = location;
        self.dirty = true;
    }

    pub fn restore(&mut self, record: &[u8]) {
        let [b'V', 1, tag, a, b] = *record else { return };
        let count = u16::from_le_bytes([a, b]);
        if count == 0 || self.last.is_some() {
            return;
        }
        use Incident::*;
        let types = [BadAccess, IllegalInstruction, Abort, FatalSignal, OutOfMemory, RuntimeRecovered, Python, Service, Stall, Panic, TrialDeadline];
        if let Some(kind) = types.into_iter().find(|k| *k as u8 == tag) {
            self.last = Some(kind);
            self.previous = true;
            self.count = count;
        }
    }

    pub fn clear(&mut self) {
        *self = Self { serial: self.serial, ..Self::default() };
    }

    /// The supervisor owns the write side (system/supervisor/incident.h).
    /// Only a complete new record on the read-only status page counts.
    pub fn supervisor(&mut self, mut word: impl FnMut(usize) -> u32) {
        let serial = word(0);
        if serial == 0 || serial & 1 != 0 || serial == self.serial {
            return;
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
        if word(1) != 0x31524956 {
            return;
        }
        let kind = match word(2) {
            1 => Incident::Service,
            2 => Incident::Stall,
            3 => Incident::Panic,
            4 => Incident::TrialDeadline,
            _ => return,
        };
        let id = word(3);
        if id >= 32 || kind == Incident::TrialDeadline && id != 0 {
            return;
        }
        let pc = word(4);
        let location = if id != 0 && matches!(kind, Incident::Service | Incident::Panic) && (0x100000..0x1c0000).contains(&pc) {
            let mut digest = [0; 32];
            for (i, part) in digest.chunks_exact_mut(4).enumerate() {
                part.copy_from_slice(&word(5 + i).to_le_bytes());
            }
            (digest != [0; 32]).then_some(Location { digest, value: u64::from(pc) })
        } else {
            None
        };
        core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
        if word(0) != serial {
            return;
        }
        self.serial = serial;
        let service = (id != 0).then_some(id);
        if self.service != service {
            self.last = None;
        }
        self.note(kind, location);
        self.service = service;
        self.previous = id == 0;
    }

    /// The AArch64 emulator deliberately panics its bridges while booting.
    /// Consume just the matching new event, without replacing user evidence.
    #[cfg(any(test, net_fault_probe, bt_fault_probe, files_fault_probe))]
    pub fn acknowledge_probe(&mut self, before: u32, id: u32, word: impl FnMut(usize) -> u32) {
        let mut probe = Self::default();
        probe.supervisor(word);
        if probe.serial == before.wrapping_add(2) && probe.service == Some(id)
            && probe.last == Some(Incident::Panic) {
            self.serial = probe.serial;
        }
    }

    pub fn retry(&mut self) {
        self.dirty = true;
    }

    /// At most one attempt per minute, even for a crashing loop or full disk.
    pub fn save_due(&mut self, now: u64) -> Option<[u8; 5]> {
        if !self.dirty || self.saved_at.is_some_and(|t| now.wrapping_sub(t) < 60_000_000_000) {
            return None;
        }
        let tag = self.last? as u8;
        self.saved_at = Some(now);
        self.dirty = false;
        let [a, b] = self.count.to_le_bytes();
        Some([b'V', 1, tag, a, b])
    }
}
