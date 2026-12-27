//! Each live GPU client owns one table and its writable pages. The shader
//! selector changes only which reviewed code and initial state are used.
pub const QUEUES: usize = 8;
pub const PIPELINES: usize = 4;
pub const DATA: u32 = 0xf2c0_0000;
pub const STRIDE: u32 = 0xac000;
pub const SEEDS: u32 = 0xf316_0000;
pub const ROOT: u32 = 0xf31e_0000;
pub const APP: u32 = PIPELINES as u32 + 1;
const CODE: u32 = 0xf320_0000;
pub const LIMIT: u32 = 0xf340_0000;
pub const fn code(q: usize) -> u32 {
    CODE + q as u32 * 0x20000
}
const _: () = assert!(code(QUEUES) <= LIMIT);
const _: () = assert!(DATA + QUEUES as u32 * STRIDE <= SEEDS);
const _: () = assert!(SEEDS + PIPELINES as u32 * 0x20000 == ROOT);
pub const WORDS: usize = 4 * 512;
pub const NORMAL: u64 = 0x0100_0000_f100_0000;
pub const fn private(q: usize) -> u64 {
    ((0x101 + q as u64) << 48) | (ROOT as u64 + (q * WORDS * 8) as u64)
}
pub const fn data_offset(q: usize) -> u32 {
    q as u32 * STRIDE
}
const _: () = assert!(ROOT as usize + QUEUES * WORDS * 8 == CODE as usize);
pub const SAMPLE: u32 = 0xf2c5_8000;
pub const SIZE: u32 = 192 * 384 * 4;
pub const PUSH: u32 = 0xf2ca_82a0;
const RX: u64 = 0x7c3 | 0x800;
const R: u64 = RX | (3 << 53);
const RW: u64 = 0x743 | 0x800 | (3 << 53);

pub fn entry(q: usize, program: usize, i: usize) -> u64 {
    if q >= QUEUES || program > PIPELINES {
        return 0;
    }
    let table = (private(q) as u32) as u64;
    let page = (i % 512) as u64 * 4096;
    match i {
        3 => table + 0x1003,
        904 => table + 0x2003, // L2 index 392
        918 => table + 0x3003, // L2 index 406
        1024..=1535 => {
            let addr = 0xf100_0000 + page;
            addr | match addr {
                0xf101_0000..=0xf101_ffff => RX, // SQE
                0xf102_0000..=0xf102_7fff => R,  // ring
                0xf102_8000 => RW,               // read pointer and timestamps
                0xf110_0000..=0xf111_ffff if program == PIPELINES => {
                    return (code(q) as u64 + addr - 0xf110_0000) | RX
                }
                0xf110_0000..=0xf111_ffff => return (addr + program as u64 * 0x2_0000) | RX, // fixed Turnip pipeline
                _ => return 0,
            }
        }
        1536..=2047 => {
            let addr = 0xf2c0_0000 + page;
            (addr + data_offset(q) as u64)
                | match addr {
                    0xf2c0_0000..=0xf2c0_7fff => RW, // Turnip globals
                    0xf2c0_8000..=0xf2c0_bfff => R,  // device initialization
                    0xf2c0_c000..=0xf2c9_ffff => RW, // tile image and linear output
                    0xf2ca_0000..=0xf2ca_bfff => R,  // command buffers
                    _ => return 0,
                }
        }
        _ => 0,
    }
}

// Use integer bit comparisons in the kernel-facing service. Reject NaNs, infinities,
// and numbers beyond the useful game range before copying anything to the draw.
pub fn accepted(pipeline: u32, push: &[u8]) -> bool {
    (1..=APP).contains(&pipeline)
        && push.len() == 64
        && push[..8] == [0, 0, 64, 67, 0, 0, 192, 67]
        && push
            .chunks_exact(4)
            .all(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]]) & 0x7fff_ffff <= 0x4980_0000)
}
