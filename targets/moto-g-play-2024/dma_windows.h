/* Device DMA windows on the G Play's apps_smmu (0x0c600000): which physical
 * memory each device may reach, 1:1, read/write and never executable. The
 * loader builds the tables (loader/dma_smmu.h); the supervisor reads every
 * stream's route back from the SMMU and reports it (fogona_supervisor.h
 * fg_report_dma). Shared by both and by the host test, so plain defines. */
#pragma once

/* Stream IDs from the stock device tree (vendor_boot, Khaje):
 * ufshc@4804000 iommus <0x100>; dwc3@4e00000 iommus <0x120>;
 * msm_cam_smmu_tfe iommus <0x400>. All with mask 0. */
#define FG_DMA_SID_UFS 0x100u
#define FG_DMA_SID_USB 0x120u
#define FG_DMA_SID_CAM 0x400u

/* UFS (Storage, ufs.rs): the transfer and command descriptors with the one
 * native block (0xc5008000, 8 KiB, uncached) and the 64 KiB run buffer
 * (0xc5100000). Nothing else: ufs.rs hands the controller no other address,
 * and the loader's own UFS reads (ufs_fw.c, fp_probe.c) are over before it
 * confines the stream. */
#define FG_DMA_UFS_DESC_PA    0xc5008000u
#define FG_DMA_UFS_DESC_BYTES 0x00002000u
#define FG_DMA_UFS_RUN_PA     0xc5100000u
#define FG_DMA_UFS_RUN_BYTES  0x00010000u

/* Page-table pages the SMMU alone reads: in the reserved gap after Radio's
 * handoff page (0xc6802000) that no one maps (clear of the loader's UFS
 * staging at 0xc6600000..0xc664ffff and the IPA tables at 0xc690c000). */
#define FG_DMA_UFS_L1_PA 0xc6803000u
#define FG_DMA_UFS_L2_PA 0xc6804000u
#define FG_DMA_UFS_L3_PA 0xc6805000u

/* Camera TFE0: its window is in camera_dma.rs (2 MiB blocks from IOVA
 * 0x20000000); this is its L1 table, for the route report. */
#define FG_DMA_CAM_L1_PA 0xc6904000u
