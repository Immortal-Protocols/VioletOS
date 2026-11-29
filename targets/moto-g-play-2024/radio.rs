//! Inspect the Qualcomm SMEM partition table that firmware leaves at the end
//! of the 2 MiB SMEM region. The modem hosts the WLFW QMI service on this board.
use crate::protocol::*;

const SMEM_BYTES: u32 = 0x20_0000;
const TABLE_BYTES: u32 = 4096;

fn modem_partition(read: impl Fn(usize) -> u32) -> Option<(u32, u32)> {
    if read(0) != u32::from_le_bytes(*b"$TOC") || read(1) != 1 {
        return None;
    }
    let count = read(2) as usize;
    // 32-byte header followed by 48-byte entries.
    if count > (TABLE_BYTES as usize - 32) / 48 {
        return None;
    }
    for index in 0..count {
        let base = 8 + 12 * index;
        let hosts = read(base + 3);
        if hosts == 0x0001_0000 || hosts == 1 {
            // application processor 0, modem 1
            let offset = read(base);
            let size = read(base + 1);
            if offset % 4 == 0
                && size >= 32
                && offset.checked_add(size)? <= SMEM_BYTES - TABLE_BYTES
            {
                return Some((offset, size));
            }
        }
    }
    None
}

pub fn run() -> ! {
    let region =
        modem_partition(|word| unsafe { (0x0900_0000 as *const u32).add(word).read_volatile() });
    serve(|m| match (m.op, m.key) {
        (GET, RADIO) => {
            let mut reply = Message::result(0);
            reply.arg = RADIO_DIAGNOSTIC;
            if region.is_some() {
                reply.put_text(b"MODEM SMEM FOUND; WLAN OFFLINE");
            } else {
                reply.put_text(b"MODEM SMEM UNAVAILABLE");
            }
            reply
        }
        (GET, PROFILE | NETWORK) => Message::result(0),
        _ => Message::error(OFFLINE),
    })
}
