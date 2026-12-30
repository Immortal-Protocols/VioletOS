//! Bounded AF_UNIX record socketpairs, separate from loopback byte streams.
//! One send is one record. Rights passing is explicitly unsupported by the
//! syscall adapter; these queues contain bytes only, never file descriptions.
use super::loopback::{Budget, Lease, CAP, WAKE_NS};
use alloc::{collections::VecDeque, rc::Rc, vec::Vec};
use core::cell::RefCell;

/// Bounds empty records as well as data. Payload uses the existing pipe byte cap.
pub const MAX_RECORDS: usize = 64;
const EAGAIN: i32 = -11;
const EPIPE: i32 = -32;
const EMSGSIZE: i32 = -90;
const ENOBUFS: i32 = -105;
const POLLIN: u32 = 1;
const POLLOUT: u32 = 4;
const POLLHUP: u32 = 0x10;
const POLLRDHUP: u32 = 0x2000;

struct Pipe {
    to: [VecDeque<Vec<u8>>; 2],
    bytes: [usize; 2],
    open: [bool; 2],
    read_shut: [bool; 2],
    write_shut: [bool; 2],
    fed: [u64; 2],
    _lease: Lease,
}

/// A receive distinguishes an empty record from end-of-file using `record`.
pub struct Received {
    pub data: Vec<u8>,
    pub length: usize,
    pub record: bool,
}
impl Received {
    pub fn truncated(&self) -> bool {
        self.data.len() < self.length
    }
}

pub struct End {
    pipe: Rc<RefCell<Pipe>>,
    side: usize,
}

pub fn pair(budget: &Budget, owner: &str, front: bool) -> Result<(End, End), i32> {
    let lease = budget.reserve_for(owner, front)?;
    let pipe = Rc::new(RefCell::new(Pipe {
        to: [VecDeque::new(), VecDeque::new()],
        bytes: [0; 2],
        open: [true; 2],
        read_shut: [false; 2],
        write_shut: [false; 2],
        fed: [0; 2],
        _lease: lease,
    }));
    Ok((
        End {
            pipe: pipe.clone(),
            side: 0,
        },
        End { pipe, side: 1 },
    ))
}

impl End {
    /// Atomic: neither a partial record nor any prefix is queued on failure.
    pub fn send(&self, data: &[u8], now: u64) -> Result<usize, i32> {
        let mut p = self.pipe.borrow_mut();
        let peer = 1 - self.side;
        if p.write_shut[self.side] || !p.open[peer] || p.read_shut[peer] {
            return Err(EPIPE);
        }
        if data.len() > CAP {
            return Err(EMSGSIZE);
        }
        if p.to[peer].len() >= MAX_RECORDS || data.len() > CAP - p.bytes[peer] {
            return Err(EAGAIN);
        }
        let mut record = Vec::new();
        record.try_reserve_exact(data.len()).map_err(|_| ENOBUFS)?;
        p.to[peer].try_reserve(1).map_err(|_| ENOBUFS)?;
        record.extend_from_slice(data);
        p.to[peer].push_back(record);
        p.bytes[peer] += data.len();
        p.fed[peer] = now;
        Ok(data.len())
    }
    /// One record, discarding its unreturned tail unless peeking. A zero-sized
    /// receive still observes/consumes one record; an empty queue only ends on EOF.
    pub fn recv(&self, max: usize, peek: bool) -> Result<Received, i32> {
        let mut p = self.pipe.borrow_mut();
        let side = self.side;
        let peer = 1 - side;
        if let Some(record) = p.to[side].front() {
            let length = record.len();
            let n = max.min(length);
            let mut data = Vec::new();
            data.try_reserve_exact(n).map_err(|_| ENOBUFS)?;
            data.extend_from_slice(&record[..n]);
            if !peek {
                p.to[side].pop_front();
                p.bytes[side] -= length;
            }
            return Ok(Received {
                data,
                length,
                record: true,
            });
        }
        if p.read_shut[side] || !p.open[peer] || p.write_shut[peer] {
            Ok(Received {
                data: Vec::new(),
                length: 0,
                record: false,
            })
        } else {
            Err(EAGAIN)
        }
    }
    pub fn pending(&self) -> usize {
        self.pipe.borrow().to[self.side].front().map_or(0, Vec::len)
    }
    pub fn shutdown(&self, how: u32) -> Result<(), i32> {
        if how > 2 {
            return Err(-22);
        }
        let mut p = self.pipe.borrow_mut();
        if how == 0 || how == 2 {
            p.read_shut[self.side] = true;
            p.to[self.side].clear();
            p.bytes[self.side] = 0;
        }
        if how == 1 || how == 2 {
            p.write_shut[self.side] = true;
        }
        Ok(())
    }
    pub fn key(&self) -> u64 {
        Rc::as_ptr(&self.pipe) as usize as u64
    }
    pub fn wakes(&self, now: u64) -> bool {
        let p = self.pipe.borrow();
        !p.to[self.side].is_empty() && now.saturating_sub(p.fed[self.side]) < WAKE_NS
    }
    pub fn poll(&self) -> u32 {
        let p = self.pipe.borrow();
        let peer = 1 - self.side;
        let mut flags = 0;
        if !p.to[self.side].is_empty()
            || p.read_shut[self.side]
            || !p.open[peer]
            || p.write_shut[peer]
        {
            flags |= POLLIN;
        }
        if !p.open[peer] {
            flags |= POLLHUP | POLLOUT;
        } else if !p.write_shut[self.side]
            && !p.read_shut[peer]
            && p.to[peer].len() < MAX_RECORDS
            && p.bytes[peer] < CAP
        {
            flags |= POLLOUT;
        }
        if !p.open[peer] || p.write_shut[peer] {
            flags |= POLLRDHUP;
        }
        flags
    }
}
impl Drop for End {
    fn drop(&mut self) {
        if let Ok(mut p) = self.pipe.try_borrow_mut() {
            p.open[self.side] = false;
            p.to[self.side].clear();
            p.bytes[self.side] = 0;
        }
    }
}

pub const MSG_PEEK: u32 = 2;
pub const MSG_TRUNC: u32 = 0x20;
pub const MSG_DONTWAIT: u32 = 0x40;
pub const MSG_EOR: u32 = 0x80;
const MSG_WAITALL: u32 = 0x100;
const MSG_NOSIGNAL: u32 = 0x4000;
const MSG_CMSG_CLOEXEC: u32 = 0x4000_0000;
pub const IOV_MAX: usize = 1024;
#[derive(Clone, Copy)]
pub struct Buffer {
    pub address: u64,
    pub length: usize,
}
pub trait Memory {
    fn read(&mut self, address: u64, bytes: &mut [u8]) -> bool;
    fn write(&mut self, address: u64, bytes: &[u8]) -> bool;
}
pub struct Transfer {
    pub value: usize,
    pub flags: u32,
}
/// One vectored operation is one record. No record is consumed on a failed copy;
/// no send prefix is queued on a bad pointer or oversized message.
pub fn transfer(
    end: &End,
    buffers: &[Buffer],
    memory: &mut impl Memory,
    send: bool,
    flags: u32,
    now: u64,
) -> Result<Transfer, i32> {
    let allowed = if send {
        MSG_DONTWAIT | MSG_NOSIGNAL | MSG_EOR
    } else {
        MSG_PEEK | MSG_TRUNC | MSG_DONTWAIT | MSG_WAITALL | MSG_CMSG_CLOEXEC
    };
    if flags & !allowed != 0 {
        return Err(-95);
    }
    if buffers.len() > IOV_MAX {
        return Err(-22);
    }
    let total = buffers
        .iter()
        .try_fold(0usize, |sum, b| sum.checked_add(b.length))
        .ok_or(-22)?;
    if send {
        if total > CAP {
            return Err(EMSGSIZE);
        }
        let mut data = Vec::new();
        data.try_reserve_exact(total).map_err(|_| ENOBUFS)?;
        data.resize(total, 0);
        let mut at = 0;
        for b in buffers {
            if b.length != 0 && !memory.read(b.address, &mut data[at..at + b.length]) {
                return Err(-14);
            }
            at += b.length;
        }
        return end
            .send(&data, now)
            .map(|value| Transfer { value, flags: 0 });
    }
    let received = end.recv(total, true)?;
    let mut at = 0;
    for b in buffers {
        let count = b.length.min(received.data.len() - at);
        if count != 0 && !memory.write(b.address, &received.data[at..at + count]) {
            return Err(-14);
        }
        at += count;
    }
    if flags & MSG_PEEK == 0 && received.record {
        end.recv(0, false)?;
    }
    let out_flags = if received.record { MSG_EOR } else { 0 }
        | if received.truncated() { MSG_TRUNC } else { 0 };
    Ok(Transfer {
        value: if flags & MSG_TRUNC != 0 {
            received.length
        } else {
            received.data.len()
        },
        flags: out_flags,
    })
}
