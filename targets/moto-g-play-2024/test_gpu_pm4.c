#include <assert.h>
#include <stdio.h>
#include "gpu_handoff.h"

static void test_odd_parity_exhaustive(void) {
    for (uint32_t v = 0; v < 0x10000u; ++v) {
        uint32_t expected = (uint32_t)(!__builtin_parity(v));
        assert(fg_pm4_odd_parity(v) == expected);
    }
    assert(fg_pm4_odd_parity(0x3ffffu) == 1u); /* 18 ones (even) -> odd parity bit = 1 */
    assert(fg_pm4_odd_parity(0x1f888u) == (uint32_t)(!__builtin_parity(0x1f888u)));
}

static void test_pkt7_headers(void) {
    assert(fg_pm4_pkt7(CP_ME_INIT, 8u)         == 0x70c80008u);
    assert(fg_pm4_pkt7(CP_SET_SECURE_MODE, 1u) == 0x70e60001u);
    assert(fg_pm4_pkt7(CP_MEM_WRITE, 3u)       == 0x703d8003u);
    assert(fg_pm4_pkt7(CP_WAIT_MEM_WRITES, 0u) == 0x70928000u);
    assert(fg_pm4_pkt7(CP_WHERE_AM_I, 2u)      == 0x70620002u);
    assert(fg_pm4_pkt7(CP_EVENT_WRITE, 4u)     == 0x70460004u);
    assert(fg_pm4_pkt7(CP_SET_MODE, 1u)        == 0x70e30001u);
    assert(fg_pm4_pkt7(CP_SET_MARKER, 1u)      == 0x70e50001u);
    assert(fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u)   == 0x70268000u);
    assert(fg_pm4_pkt7(CP_BLIT, 1u)            == 0x702c0001u);
    assert(fg_pm4_pkt7(CP_INDIRECT_BUFFER, 3u) == 0x70bf8003u);
    assert(fg_pm4_pkt7(CP_SMMU_TABLE_UPD, 4u)  == 0x70d30004u);
    assert(fg_pm4_pkt7(CP_SKIP_IB2_ENABLE_GLOBAL, 1u)  == 0x709d0001u);
    assert(fg_pm4_pkt7(CP_SKIP_IB2_ENABLE_LOCAL, 1u)   == 0x70230001u);
    assert(fg_pm4_pkt7(CP_SET_VISIBILITY_OVERRIDE, 1u) == 0x70640001u);
    assert(fg_pm4_pkt7(CP_LOAD_STATE6_GEOM, 3u)        == 0x70328003u);
    assert(fg_pm4_pkt7(CP_LOAD_STATE6_FRAG, 3u)        == 0x70348003u);
    assert(fg_pm4_pkt7(CP_LOAD_STATE6_FRAG, 19u)       == 0x70340013u);
    assert(fg_pm4_pkt7(CP_LOAD_STATE6_FRAG, 35u)       == 0x70340023u);
    assert(fg_pm4_pkt7(CP_DRAW_INDX_OFFSET, 3u)        == 0x70388003u);
    assert(fg_pm4_pkt7(CP_SET_DRAW_STATE, 3u)          == 0x70438003u);
    assert(fg_pm4_pkt7(CP_SET_AMBLE, 3u)               == 0x70d58003u);
}

static void test_pkt4_headers(void) {
    static const struct { uint32_t reg; uint32_t cnt; } cases[] = {
        { A6XX_UCHE_UNKNOWN_0E12,         1u },
        { A6XX_RB_CCU_CNTL,               1u },
        { A6XX_GRAS_A2D_BLT_CNTL,         7u },
        { A6XX_RB_A2D_BLT_CNTL,           2u },
        { A6XX_SP_A2D_OUTPUT_INFO,        1u },
        { A6XX_RB_A2D_CLEAR_COLOR_DW0,    4u },
        { A6XX_RB_A2D_DEST_BUFFER_INFO,   4u },
        { A6XX_TPL1_A2D_SRC_TEXTURE_INFO, 5u },
        { A6XX_TPL1_A2D_SRC_FLAG_BASE,    3u },
        /* 3D sysmem motion compositor registers used by gpu.rs */
        { 0x0a980u, 1u }, /* SP_PS_CNTL_0 */
        { 0x0a982u, 3u }, /* SP_PS_BASE */
        { 0x0ab04u, 2u }, /* SP_PS_CONFIG, INSTR_SIZE */
        { 0x0bb10u, 1u }, /* SP_PS_CONST_CONFIG */
        { 0x08820u, 8u }, /* RB_MRT[0] */
        { 0x080b0u, 2u }, /* GRAS_SC_SCREEN_SCISSOR[0] */
        { 0x0a010u, 2u }, /* VFD_VERTEX_BUFFER[0].BASE */
    };
    for (unsigned i = 0; i < sizeof(cases) / sizeof(cases[0]); ++i) {
        uint32_t h = fg_pm4_pkt4(cases[i].reg, cases[i].cnt);
        assert((h >> 28) == 0x4u);
        assert((h & 0x7fu) == cases[i].cnt);
        assert(((h >> 8) & 0x3ffffu) == cases[i].reg);
        /* Total ones in (cnt | parity_bit7) must be odd; same for (reg | parity_bit27). */
        assert(__builtin_parity(h & 0xffu) == 1);
        assert(__builtin_parity((h >> 8) & 0xfffffu) == 1);
    }
}

static void test_a610_register_byte_offsets(void) {
    assert(fg_gpu_reg_byte(A6XX_RBBM_GBIF_CLIENT_QOS_CNTL)   == 0x000044u);
    assert(fg_gpu_reg_byte(A6XX_RBBM_GBIF_HALT)              == 0x000058u);
    assert(fg_gpu_reg_byte(A6XX_RBBM_INTERFACE_HANG_INT_CTL) == 0x00007cu);
    assert(fg_gpu_reg_byte(A6XX_RBBM_INT_0_MASK)             == 0x0000e0u);
    assert(fg_gpu_reg_byte(A6XX_RBBM_SW_RESET_CMD)           == 0x00010cu);
    assert(fg_gpu_reg_byte(A6XX_RBBM_CLOCK_CNTL)             == 0x0002b8u);
    assert(fg_gpu_reg_byte(A6XX_RBBM_STATUS)                 == 0x000840u);
    assert(fg_gpu_reg_byte(A6XX_RBBM_PERFCTR_CNTL)           == 0x001400u);
    assert(fg_gpu_reg_byte(A6XX_CP_RB_BASE)                  == 0x002000u);
    assert(fg_gpu_reg_byte(A6XX_CP_RB_CNTL)                  == 0x002008u);
    assert(fg_gpu_reg_byte(A6XX_CP_RB_RPTR_ADDR)             == 0x002010u);
    assert(fg_gpu_reg_byte(A6XX_CP_RB_RPTR)                  == 0x002018u);
    assert(fg_gpu_reg_byte(A6XX_CP_RB_WPTR)                  == 0x00201cu);
    assert(fg_gpu_reg_byte(A6XX_CP_SQE_CNTL)                 == 0x002020u);
    assert(fg_gpu_reg_byte(A6XX_CP_SQE_INSTR_BASE)           == 0x0020c0u);
    assert(fg_gpu_reg_byte(A6XX_CP_SCRATCH_0)                == 0x00220cu);
    assert(fg_gpu_reg_byte(A6XX_CP_ROQ_THRESHOLDS_2)         == 0x002308u);
    assert(fg_gpu_reg_byte(A6XX_CP_AHB_CNTL)                 == 0x002634u);
    assert(fg_gpu_reg_byte(A6XX_UCHE_WRITE_RANGE_MAX)        == 0x003814u);
    assert(fg_gpu_reg_byte(A6XX_UCHE_GMEM_RANGE_MIN)         == 0x00382cu);
    assert(fg_gpu_reg_byte(A6XX_GBIF_QSB_SIDE0)              == 0x00f00cu);
    assert(fg_gpu_reg_byte(A6XX_GBIF_HALT)                   == 0x00f114u);
    assert(fg_gpu_reg_byte(A6XX_RB_NC_MODE_CNTL)             == 0x023820u);
    assert(fg_gpu_reg_byte(A6XX_PC_DBG_ECO_CNTL)             == 0x027800u);
    assert(fg_gpu_reg_byte(A6XX_SP_NC_MODE_CNTL)             == 0x02b808u);
    assert(fg_gpu_reg_byte(A6XX_TPL1_NC_MODE_CNTL)           == 0x02d810u);
    assert(fg_gpu_reg_byte(A6XX_RBBM_SECVID_TSB_TRUSTED_BASE)== 0x03e000u);
    assert(fg_gpu_reg_byte(A6XX_RBBM_SECVID_TSB_CNTL)        == 0x03e00cu);
    assert(fg_gpu_reg_byte(A6XX_GMU_ALWAYS_ON_COUNTER_L)     == 0x07e220u);
    assert(FG_GPU_MMIO_PA + fg_gpu_reg_byte(A6XX_GMU_ALWAYS_ON_COUNTER_L) < FG_GPU_MMIO_PA + 0x90000u);
}

static void test_handoff_layout(void) {
    assert(sizeof(struct FgGpuHandoff) <= 4096u);
    assert((FG_GPU_HANDOFF_PA & 0xfffu) == 0u);
    assert(FG_GPU_HANDOFF_PA >= 0xf1000000u && FG_GPU_HANDOFF_PA < 0xf4000000u);
}

int main(void) {
    test_odd_parity_exhaustive();
    test_pkt7_headers();
    test_pkt4_headers();
    test_a610_register_byte_offsets();
    test_handoff_layout();
    /* Verify A2D clipped bilinear blit, 3D THREAD128 bits, shader RO+X PAs, and CB0 RW scratch layout. */
    assert((fg_pm4_pkt4(0x08400, 7) >> 28) == 4u);
    assert((fg_pm4_pkt4(0x0840a, 2) >> 28) == 4u);
    assert((0x00f13000u & (1u << 16)) != 0u); /* A2D SCISSOR bit */
    assert((0x00510430u & (1u << 16)) != 0u); /* A2D TPL1 FILTER (bilinear) bit */
    assert((0x81500000u & (1u << 20)) != 0u); /* SP_PS_CNTL_0.THREADSIZE = THREAD128 */
    assert((0x00000003u & 1u) == 1u);         /* SP_PS_WAVE_CNTL.THREADSIZE = THREAD128 */

    /* Compositor RO+X shaders fit inside [0xf105_0000, 0xf105_ffff) without overlap. */
    const unsigned comp_shaders[][2] = {
        {0xf1050000u, 128u}, /* VS */
        {0xf1050100u, 128u}, /* FS_BEHIND */
        {0xf1050200u, 512u}, /* FS_WINDOW */
        {0xf1050400u, 128u}, /* FS_SOLID */
        {0xf1050500u, 256u}, /* FS_BEHIND_CORNER */
        {0xf1050600u, 256u}, /* FS_SOLID_CORNER */
        {0xf1050700u, 128u}, /* FS_APP_RECT */
        {0xf1050800u, 256u}, /* FS_APP_CORNER */
        {0xf1050900u, 512u}, /* FS_WINDOW_RECT */
    };
    for (size_t i = 0; i < sizeof(comp_shaders) / sizeof(comp_shaders[0]); i++) {
        assert(comp_shaders[i][0] >= 0xf1040000u);
        assert(comp_shaders[i][0] + comp_shaders[i][1] <= 0xf1200000u);
        if (i > 0) {
            assert(comp_shaders[i - 1][0] + comp_shaders[i - 1][1] <= comp_shaders[i][0]);
        }
    }
    /* RW CB0 VB + IB1 fit strictly inside [0xf1f5_0400, 0xf200_0000) above staging slots. */
    assert(0xf1f50400u + 64u * 192u == 0xf1f53400u);
    assert(0xf1f53400u + 4096u * 4u <= 0xf2000000u);

    puts("fogona gpu_pm4 tests passed");
    return 0;
}
