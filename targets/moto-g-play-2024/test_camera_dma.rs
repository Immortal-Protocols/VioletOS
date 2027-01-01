//! Host tests for camera_dma.rs: the camera's SMMU window covers every frame
//! camera.rs asks TFE0 to write, stays inside Camera's own DMA region, and
//! is read/write, never executable. Run from the repository root:
//! rustc --edition=2021 --test targets/moto-g-play-2024/test_camera_dma.rs -o build/tests/camera_dma
#[path = "camera_dma.rs"]
mod camera_dma;
use camera_dma as cam;

fn source(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| panic!("run from the repository root: {path}"))
}

/// `const NAME: usize = 1234;` in camera.rs.
fn usize_const(src: &str, name: &str) -> usize {
    let line = src
        .lines()
        .find(|l| l.starts_with(&format!("const {name}: usize = ")))
        .unwrap_or_else(|| panic!("{name}"));
    let v = line.split('=').nth(1).unwrap().split(';').next().unwrap().trim().replace('_', "");
    v.parse().unwrap_or_else(|_| panic!("{name}: {v}"))
}

#[test]
fn every_frame_fits() {
    let src = source("targets/moto-g-play-2024/camera.rs");
    let rear = usize_const(&src, "RAW_STRIDE") * usize_const(&src, "RAW_H");
    let front = usize_const(&src, "FRONT_RAW_STRIDE") * usize_const(&src, "FRONT_RAW_H");
    assert!(rear <= cam::BYTES && front <= cam::BYTES, "rear {rear}, front {front}");
    // Narrowest in whole blocks: one block fewer would not hold the front frame.
    assert!(front > cam::BYTES - cam::BLOCK);
    // TFE0 is given the window's start and nothing else.
    assert!(src.contains("const DMA_IOVA: u32 = camera_dma::IOVA;"));
    let writes: Vec<&str> = src.lines().filter(|l| l.contains("wr(TFE0 + 0x2304,")).collect();
    assert!(!writes.is_empty());
    assert!(writes.iter().all(|l| l.contains("wr(TFE0 + 0x2304, DMA_IOVA)")), "{writes:?}");
}

#[test]
fn blocks_map_only_cameras_region() {
    assert_eq!(cam::l2_index(), 256);
    assert_eq!(cam::BLOCKS, 5);
    for b in 0..cam::BLOCKS {
        let d = cam::block(b);
        assert_eq!(d & 3, 1, "a 2 MiB block");
        assert_eq!(d & 0x0000_ffff_ffe0_0000, cam::PA + (b * cam::BLOCK) as u64);
        assert_eq!((d >> 6) & 3, 1, "AP 01: read/write");
        assert_eq!(d & (3 << 53), 3 << 53, "UXN | PXN");
        assert_eq!((d >> 2) & 7, 0, "AttrIndx 0: non-cacheable");
        assert!(d & (1 << 10) != 0, "AF");
    }
    let end = cam::PA + cam::BYTES as u64;
    assert!(end <= cam::PA + cam::REGION_BYTES as u64 && end == 0xf0e0_0000);
}

#[test]
fn agrees_with_the_supervisor_and_the_route_report() {
    let sup = source("targets/moto-g-play-2024/fogona_supervisor.h");
    // Camera's DMA region: 12 MiB from FG_PA_CAMERA + 0x400000 (0xf0000000).
    assert!(sup.contains("FG_PA_CAMERA      = 0xf0000000u,"));
    assert!(sup.contains("for (unsigned d = 0; d < 0xc00000u; d += (1u << frame_bits)) {"));
    assert!(sup.contains("device(CAMERA, FG_PA_CAMERA + 0x400000u + d, 0x0b400000u + d, frame_bits);"));
    assert_eq!(cam::PA, 0xf000_0000 + 0x40_0000);
    assert_eq!(cam::REGION_BYTES, 0xc0_0000);
    let windows = source("targets/moto-g-play-2024/dma_windows.h");
    assert!(windows.contains(&format!("#define FG_DMA_CAM_L1_PA 0x{:08x}u", cam::L1)));
    assert_eq!(cam::L2, cam::L1 + 4096);
}
