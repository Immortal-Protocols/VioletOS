//! Camera TFE0's SMMU window (apps_smmu stream 0x400, the stock device
//! tree's msm_cam_smmu_tfe): one Stage-1 bank that maps IOVA 0x2000_0000 to
//! the camera's own DMA region, in 2 MiB blocks, read/write and never
//! executable. Used by the loader's map (loader/speaker_dma.rs
//! `fogona_camera_map`), by camera.rs, which checks that each frame fits, and
//! by the host test (test_camera_dma.rs).
//!
//! Only write master 7 (RDI0) is programmed, always at IOVA, one frame at a
//! time (camera.rs). The largest frame is the front OV08F10's 4080 x 2448
//! bytes (9.53 MiB), so five blocks (10 MiB) are enough. The sixth block of
//! Camera's 12 MiB DMA region (0xf0e0_0000..0xf0ff_ffff, fogona_supervisor.h)
//! stays out of the device's reach.
#![allow(dead_code)]

/// The address TFE0's write master is given.
pub const IOVA: u32 = 0x2000_0000;
/// Camera's DMA region (fogona_supervisor.h maps 12 MiB of it into Camera).
pub const PA: u64 = 0xf040_0000;
pub const REGION_BYTES: usize = 0x00c0_0000;
pub const BLOCK: usize = 0x0020_0000;
pub const BLOCKS: usize = 5;
pub const BYTES: usize = BLOCKS * BLOCK;
/// The bank's two table pages (dma_windows.h FG_DMA_CAM_L1_PA).
pub const L1: usize = 0xc690_4000;
pub const L2: usize = 0xc690_5000;

/// L2 index of the first block.
pub const fn l2_index() -> usize {
    (IOVA as usize >> 21) & 511
}

/// Level-2 block descriptor b: AF, inner shareable, AP 01 (read/write),
/// AttrIndx 0 (MAIR 0x44, non-cacheable), UXN | PXN.
pub const fn block(b: usize) -> u64 {
    (PA + (b * BLOCK) as u64) | (3u64 << 53) | 0x741
}

const _: () = assert!(BYTES <= REGION_BYTES && IOVA as usize % BLOCK == 0 && PA as usize % BLOCK == 0);
