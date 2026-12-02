#pragma once

#include <stdint.h>

/* Shared Adreno 610 (SM6225 / Khaje) loader -> supervisor handoff & PM4 helpers. */
enum {
    FG_GPU_HANDOFF_PA    = 0xf103f000u,
    FG_GPU_HANDOFF_MAGIC = 0x47505531u, /* "GPU1" */
    FG_GPU_CHIP_ID       = 0x06010001u, /* Adreno610v2 */
    FG_GPU_FENCE_MAGIC   = 0xcafe0610u,
    FG_GPU_FILL_COLOR    = 0xff7b4bc4u, /* Violet BGRA8888 (R=7b, G=4b, B=c4, A=ff) */
    FG_GPU_3D_BG_COLOR   = 0xff14151au, /* Dark slate BGRA8888 (R=14, G=15, B=1a, A=ff) */

    /* Adreno 610 MMIO base (spans GPU 0x05900000..0x0593ffff + GMU wrapper 0x0596a000..0x0598ffff). */
    FG_GPU_MMIO_PA       = 0x05900000u,
    FG_GPU_GPUCC_PA      = 0x05990000u,
    FG_GPU_SMMU_PA       = 0x059a0000u,
    FG_GPU_SMMU_CB0_PA   = 0x059a8000u,
};

/* Adreno 6xx word-addressed register offsets (byte offset = word << 2). */
enum {
    A6XX_RBBM_GBIF_CLIENT_QOS_CNTL   = 0x00011u,
    A6XX_RBBM_GBIF_HALT              = 0x00016u,
    A6XX_RBBM_INTERFACE_HANG_INT_CTL = 0x0001fu,
    A6XX_RBBM_INT_0_MASK             = 0x00038u,
    A6XX_RBBM_SW_RESET_CMD           = 0x00043u,
    A6XX_RBBM_CLOCK_CNTL             = 0x000aeu,
    A6XX_RBBM_STATUS                 = 0x00210u,
    A6XX_RBBM_PERFCTR_CNTL           = 0x00500u,
    A6XX_RBBM_PERFCTR_GPU_BUSY_MASK  = 0x0050bu,

    A6XX_CP_RB_BASE                  = 0x00800u,
    A6XX_CP_RB_CNTL                  = 0x00802u,
    A6XX_CP_RB_RPTR_ADDR             = 0x00804u,
    A6XX_CP_RB_RPTR                  = 0x00806u,
    A6XX_CP_RB_WPTR                  = 0x00807u,
    A6XX_CP_SQE_CNTL                 = 0x00808u,
    A6XX_CP_SQE_INSTR_BASE           = 0x00830u,
    A6XX_CP_ADDR_MODE_CNTL           = 0x00842u,
    A6XX_CP_SCRATCH_0                = 0x00883u,
    A6XX_CP_ROQ_THRESHOLDS_1         = 0x008c1u,
    A6XX_CP_ROQ_THRESHOLDS_2         = 0x008c2u,
    A6XX_CP_MEM_POOL_SIZE            = 0x008c3u,
    A6XX_CP_PERFCTR_CP_SEL_0         = 0x008d0u,
    A6XX_CP_MEM_POOL_DBG_ADDR        = 0x0090eu,
    A6XX_CP_AHB_CNTL                 = 0x0098du,

    A6XX_VSC_ADDR_MODE_CNTL          = 0x00c01u,

    A6XX_UCHE_ADDR_MODE_CNTL         = 0x00e00u,
    A6XX_UCHE_WRITE_RANGE_MAX        = 0x00e05u,
    A6XX_UCHE_WRITE_THRU_BASE        = 0x00e07u,
    A6XX_UCHE_TRAP_BASE              = 0x00e09u,
    A6XX_UCHE_GMEM_RANGE_MIN         = 0x00e0bu,
    A6XX_UCHE_GMEM_RANGE_MAX         = 0x00e0du,
    A6XX_UCHE_UNKNOWN_0E12           = 0x00e12u,
    A6XX_UCHE_CACHE_WAYS             = 0x00e17u,
    A6XX_UCHE_FILTER_CNTL            = 0x00e18u,
    A6XX_UCHE_CLIENT_PF              = 0x00e19u,

    A6XX_GBIF_QSB_SIDE0              = 0x03c03u,
    A6XX_GBIF_QSB_SIDE1              = 0x03c04u,
    A6XX_GBIF_QSB_SIDE2              = 0x03c05u,
    A6XX_GBIF_QSB_SIDE3              = 0x03c06u,
    A6XX_GBIF_HALT                   = 0x03c45u,

    A6XX_GRAS_A2D_BLT_CNTL           = 0x08400u,
    A6XX_GRAS_ADDR_MODE_CNTL         = 0x08601u,

    A6XX_RB_A2D_BLT_CNTL             = 0x08c00u,
    A6XX_RB_A2D_DEST_BUFFER_INFO     = 0x08c17u,
    A6XX_RB_A2D_CLEAR_COLOR_DW0      = 0x08c2cu,
    A6XX_RB_RBP_CNTL                 = 0x08e01u,
    A6XX_RB_DBG_ECO_CNTL             = 0x08e04u,
    A6XX_RB_ADDR_MODE_CNTL           = 0x08e05u,
    A6XX_RB_CCU_CNTL                 = 0x08e07u,
    A6XX_RB_NC_MODE_CNTL             = 0x08e08u,

    A6XX_VPC_ADDR_MODE_CNTL          = 0x09601u,
    A6XX_PC_MODE_CNTL                = 0x09804u,
    A6XX_PC_POWER_CNTL               = 0x09805u,
    A6XX_PC_DBG_ECO_CNTL             = 0x09e00u,
    A6XX_PC_ADDR_MODE_CNTL           = 0x09e01u,

    A6XX_VFD_POWER_CNTL              = 0x0a0f8u,
    A6XX_VFD_ADDR_MODE_CNTL          = 0x0a601u,

    A6XX_SP_A2D_OUTPUT_INFO          = 0x0acc0u,
    A6XX_SP_ADDR_MODE_CNTL           = 0x0ae01u,
    A6XX_SP_NC_MODE_CNTL             = 0x0ae02u,

    A6XX_TPL1_A2D_SRC_TEXTURE_INFO   = 0x0b4c0u,
    A6XX_TPL1_A2D_SRC_FLAG_BASE      = 0x0b4cau,
    A6XX_TPL1_ADDR_MODE_CNTL         = 0x0b601u,
    A6XX_TPL1_NC_MODE_CNTL           = 0x0b604u,

    A6XX_HLSQ_ADDR_MODE_CNTL         = 0x0be05u,

    A6XX_RBBM_SECVID_TSB_TRUSTED_BASE = 0x0f800u,
    A6XX_RBBM_SECVID_TSB_TRUSTED_SIZE = 0x0f802u,
    A6XX_RBBM_SECVID_TSB_CNTL         = 0x0f803u,
    A6XX_RBBM_SECVID_TSB_ADDR_MODE    = 0x0f810u,

    A6XX_GMU_ALWAYS_ON_COUNTER_L     = 0x1f888u,
    A6XX_GMU_ALWAYS_ON_COUNTER_H     = 0x1f889u,
};

/* PM4 Type-7 opcodes used in Stage 1 + Stage 2 + Stage 3 bring-up. */
enum {
    CP_WAIT_MEM_WRITES         = 0x12u,
    CP_SKIP_IB2_ENABLE_GLOBAL  = 0x1du,
    CP_SKIP_IB2_ENABLE_LOCAL   = 0x23u,
    CP_WAIT_FOR_IDLE           = 0x26u,
    CP_BLIT                    = 0x2cu,
    CP_LOAD_STATE6_GEOM        = 0x32u,
    CP_LOAD_STATE6_FRAG        = 0x34u,
    CP_DRAW_INDX_OFFSET        = 0x38u,
    CP_MEM_WRITE               = 0x3du,
    CP_INDIRECT_BUFFER         = 0x3fu,
    CP_SET_DRAW_STATE          = 0x43u,
    CP_EVENT_WRITE             = 0x46u,
    CP_ME_INIT                 = 0x48u,
    CP_SMMU_TABLE_UPD          = 0x53u,
    CP_SET_AMBLE               = 0x55u,
    CP_WHERE_AM_I              = 0x62u,
    CP_SET_MODE                = 0x63u,
    CP_SET_VISIBILITY_OVERRIDE = 0x64u,
    CP_SET_MARKER              = 0x65u,
    CP_SET_SECURE_MODE         = 0x66u,
};

static inline uint32_t fg_gpu_reg_byte(uint32_t word_off) {
    return word_off << 2;
}

static inline uint32_t fg_pm4_odd_parity(uint32_t v) {
    v ^= (v >> 4) ^ (v >> 8) ^ (v >> 12) ^ (v >> 16) ^ (v >> 20) ^ (v >> 24) ^ (v >> 28);
    return (0x9669u >> (v & 0xfu)) & 1u;
}

static inline uint32_t fg_pm4_pkt4(uint32_t reg, uint32_t cnt) {
    return 0x40000000u
         | (cnt & 0x7fu)
         | (fg_pm4_odd_parity(cnt & 0x7fu) << 7)
         | ((reg & 0x3ffffu) << 8)
         | (fg_pm4_odd_parity(reg & 0x3ffffu) << 27);
}

static inline uint32_t fg_pm4_pkt7(uint32_t op, uint32_t cnt) {
    return 0x70000000u
         | (cnt & 0x7fffu)
         | (fg_pm4_odd_parity(cnt & 0x7fffu) << 15)
         | ((op & 0x7fu) << 16)
         | (fg_pm4_odd_parity(op & 0x7fu) << 23);
}

struct FgGpuHandoff {
    uint32_t magic;
    uint32_t gpu_chip_id;
    uint32_t gpu_sqe_ver;
    uint32_t gpu_sqe_ok;
    uint32_t gpu_fence;
    uint32_t gpu_rptr_wptr;
    uint32_t gpu_2d_ok;
    uint32_t gpu_fill_us;
    uint32_t gpu_blit_us;
    uint32_t gpu_cpu_fill_us;
    uint32_t gpu_cpu_blit_us;
    uint32_t gpu_3d_ok;
    uint32_t gpu_3d_us;
    uint32_t gpu_3d_px_c;
    uint32_t gpu_3d_px_r;
    uint32_t gpu_3d_px_g;
    uint32_t gpu_3d_px_b;
    uint32_t gpu_err;
    uint32_t gpu_detail;
};
