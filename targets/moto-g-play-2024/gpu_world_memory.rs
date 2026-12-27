//! W4-only experiment. The foreground service owns a single private arena.
//! Only pages below the current signed extent are visible to the GPU.
pub const CPU: usize = 0x1400_0000;
pub const SPLIT: u32 = 32 << 20;
pub const SIZE: u32 = 160 << 20;
pub const LOW: u32 = 0xce00_0000;
pub const HIGH: u32 = 0xd800_0000;
pub const LEAVES: usize = (SIZE >> 21) as usize;
pub const TABLE_BYTES: u32 = ((3 + LEAVES) * 4096) as u32;

const _: () = assert!(LOW + SPLIT == 0xd000_0000 && HIGH + (SIZE - SPLIT) == 0xe000_0000);

/// The readback hole aliases the current client's own presentation target.
/// Never use a GPU virtual address directly as a physical address.
pub fn backing(offset: u32, size: u32, output: u32, target: u32, len: u32) -> (u32, u32) {
    assert!(offset < size && size <= SIZE && output <= size && len <= size - output);
    if offset >= output && offset - output < len {
        return (target + (offset - output), len - (offset - output));
    }
    let end = if offset < output { output } else { size };
    if offset < SPLIT {
        (LOW + offset, end.min(SPLIT) - offset)
    } else {
        (HIGH + (offset - SPLIT), end - offset)
    }
}
pub fn cpu_address(pa: u32) -> Option<usize> {
    if (LOW..LOW + SPLIT).contains(&pa) {
        Some(CPU + (pa - LOW) as usize)
    } else if (HIGH..HIGH + (SIZE - SPLIT)).contains(&pa) {
        Some(CPU + (SPLIT + (pa - HIGH)) as usize)
    } else {
        None
    }
}
// L1 slot 3 points at L2. L2 slots 392 (code) and 406..485 (data)
// each point to a distinct 4 KiB leaf table. Unused leaf entries are zero.
pub fn table_descriptor(index: usize, size: u32, root: u32) -> u64 {
    let n = (size as usize).div_ceil(1 << 21);
    let page = match index {
        3 => 1,
        904 => 2,
        i if i >= 918 && i - 918 < n && i - 918 < LEAVES => i - 918 + 3,
        _ => return 0,
    };
    u64::from(root) + page as u64 * 4096 + 3
}
