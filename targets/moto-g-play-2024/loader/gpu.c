/* Adreno 610 (SM6225 / Khaje, GMU-wrapper) Phase A Stage 1 + Stage 2 bare-metal bring-up.
 * Runs in the EL1 loader (MMU/caches off) before seL4 entry:
 *   1. GCC + GPUCC clocks, Zonda PLL0 (320 MHz SVS_LOW), CX/GX GDSCs, CBCRs
 *   2. a610_zap.{mdt,b02} TZ PAS 13 authentication (carveout 0x55615000, 8 KiB)
 *   3. qcom_scm_kgsl_set_smmu_aperture(0) + kgsl-smmu@59a0000 CB0 Stage-1 1:1 tables
 *   4. A610 HW init + a630_sqe.fw (4-byte header stripped) + Stage 1 0xCAFE0610 fence proof
 *   5. Stage 2 A2D 720x1600 BGRA8888 solid fill + copy blit + CPU-vs-GPU benchmark
 *   6. Publish struct FgGpuHandoff at 0xf103f000 and leave GPU powered, non-secure, and idle.
 *
 * Every polling loop is strictly time-bounded so a GPU failure never blocks VioletOS boot.
 */
#include <stdint.h>
#include "../gpu_handoff.h"

extern const uint8_t gpu_sqe_blob[], gpu_sqe_blob_end[];
extern const uint8_t gpu_zap_mdt_blob[], gpu_zap_mdt_blob_end[];
extern const uint8_t gpu_zap_b02_blob[], gpu_zap_b02_blob_end[];

enum {
    /* Collision-free GPU DRAM layout in 0xf1000000..0xf1ffffff (16 MiB). */
    GPU_PT_L1_PA       = 0xf1000000u,
    GPU_PT_L2_FB_PA    = 0xf1001000u, /* L1[1] -> 0x40000000..0x7fffffff (covers FB 0x5c000000) */
    GPU_PT_L2_GPU_PA   = 0xf1002000u, /* L1[3] -> 0xc0000000..0xffffffff (covers 0xf1000000..0xf1ffffff) */
    GPU_PT_L3_GPU0_PA  = 0xf1003000u, /* L2[0x188] -> 4 KiB pages for 0xf1000000..0xf11fffff (SQE RO+X) */
    GPU_SQE_PA         = 0xf1010000u, /* 64 KiB: a630_sqe.fw (header-stripped 32,500 B) */
    GPU_RB_PA          = 0xf1020000u, /* 32 KiB: RB0 (8192 dwords) */
    GPU_RB_DWORDS      = 8192u,
    GPU_MEM_PA         = 0xf1028000u, /* Shadow/fence scratch page */
    GPU_RPTR_PA        = 0xf1028000u, /* CP_WHERE_AM_I / CP_RB_RPTR_ADDR */
    GPU_FENCE_PA       = 0xf1028004u, /* Stage 1 CP_MEM_WRITE magic 0xCAFE0610 */
    GPU_TS1_PA         = 0xf1028008u, /* Stage 1 CACHE_FLUSH_TS seqno 1 */
    GPU_CCU_TS2_PA     = 0xf1028010u, /* Stage 2A PC_CCU_FLUSH_COLOR_TS seqno 2 */
    GPU_TS2_PA         = 0xf1028014u, /* Stage 2A CACHE_FLUSH_TS seqno 2 */
    GPU_CCU_TS3_PA     = 0xf1028018u, /* Stage 2B PC_CCU_FLUSH_COLOR_TS seqno 3 */
    GPU_TS3_PA         = 0xf102801cu, /* Stage 2B CACHE_FLUSH_TS seqno 3 */
    GPU_CCU_TS4_PA     = 0xf1028020u, /* Stage 3A clear PC_CCU_FLUSH_COLOR_TS seqno 4 */
    GPU_TS4_PA         = 0xf1028024u, /* Stage 3A clear CACHE_FLUSH_TS seqno 4 */
    GPU_CCU_TS5_PA     = 0xf1028028u, /* Stage 3B 3D draw PC_CCU_FLUSH_COLOR_TS seqno 5 */
    GPU_TS5_PA         = 0xf102802cu, /* Stage 3B 3D draw CACHE_FLUSH_TS seqno 5 */
    GPU_CCU_TS6_PA     = 0xf1028030u, /* Stage 3D FB blit PC_CCU_FLUSH_COLOR_TS seqno 6 */
    GPU_TS6_PA         = 0xf1028034u, /* Stage 3D FB blit CACHE_FLUSH_TS seqno 6 */
    GPU_VS_PA          = 0xf1040000u, /* Stage 3 IR3 Vertex Shader (32 B, RO+X) */
    GPU_FS_PA          = 0xf1040080u, /* Stage 3 IR3 Fragment Shader (64 B, RO+X) */
    GPU_VB_PA          = 0xf1042000u, /* Stage 3 3-vertex RGB triangle VB (96 B) */
    GPU_FB_PA          = 0x5c000000u, /* Live MDSS 720x1600 BGRA8888 scanout */
    GPU_SURF_A_PA      = 0xf1200000u, /* 6 MiB: 720x1600x4 BGRA8888 target A */
    GPU_SURF_B_PA      = 0xf1800000u, /* 6 MiB: 720x1600x4 BGRA8888 target B */

    /* ZAP shader PAS carveout & metadata scratch (clear of modem 0xc5a00000 / ADSP 0xc5a04000). */
    GPU_ZAP_PAS_ID     = 13u,
    GPU_ZAP_META_PA    = 0xc5a08000u,
    GPU_ZAP_MEM_PA     = 0x55615000u,
    GPU_ZAP_MEM_SIZE   = 0x2000u,

    /* Qualcomm SiP SCM calls (SMCCC 64-bit). */
    SCM_PAS_INIT_IMAGE     = 0x42000201u,
    SCM_PAS_MEM_SETUP      = 0x42000202u,
    SCM_PAS_AUTH_AND_RESET = 0x42000205u,
    SCM_SET_SMMU_APERTURE  = 0x42000c1bu,

    /* Surface dimensions (matches Fogona 720x1600 BGRA8888 scanout). */
    GPU_W              = 720u,
    GPU_H              = 1600u,
    GPU_PIXELS         = GPU_W * GPU_H,
};

static inline uint32_t r32(uint64_t a) {
    uint32_t v = *(volatile uint32_t *)(uintptr_t)a;
    __asm__ volatile("dsb sy" ::: "memory");
    return v;
}

static inline void w32(uint64_t a, uint32_t v) {
    __asm__ volatile("dsb sy" ::: "memory");
    *(volatile uint32_t *)(uintptr_t)a = v;
    __asm__ volatile("dsb sy" ::: "memory");
}

static inline void w64(uint64_t a, uint64_t v) {
    __asm__ volatile("dsb sy" ::: "memory");
    *(volatile uint64_t *)(uintptr_t)a = v;
    __asm__ volatile("dsb sy" ::: "memory");
}

static inline uint64_t r64(uint64_t a) {
    uint64_t v = *(volatile uint64_t *)(uintptr_t)a;
    __asm__ volatile("dsb sy" ::: "memory");
    return v;
}

static inline void rmw32(uint64_t a, uint32_t mask, uint32_t val) {
    w32(a, (r32(a) & ~mask) | (val & mask));
}

static inline uint32_t gpu_r32(uint32_t word_off) {
    return r32((uint64_t)FG_GPU_MMIO_PA + fg_gpu_reg_byte(word_off));
}

static inline void gpu_w32(uint32_t word_off, uint32_t v) {
    w32((uint64_t)FG_GPU_MMIO_PA + fg_gpu_reg_byte(word_off), v);
}

static inline void gpu_w64(uint32_t word_off, uint64_t v) {
    gpu_w32(word_off, (uint32_t)v);
    gpu_w32(word_off + 1u, (uint32_t)(v >> 32));
}

static inline uint64_t gpu_cntfrq(void) {
    uint64_t f = 0;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(f));
    return f >= 1000000ull ? f : 19200000ull;
}

/* Cortex-A73 Erratum 858921 dual-read guard on cntvct_el0. */
static inline uint64_t gpu_ticks(void) {
    uint64_t a, b;
    __asm__ volatile("isb; mrs %0, cntvct_el0; mrs %1, cntvct_el0" : "=r"(a), "=r"(b));
    return (((a ^ b) >> 32) & 1ull) ? a : b;
}

static void gpu_delay_us(uint32_t us) {
    uint64_t wait = (gpu_cntfrq() * (uint64_t)us) / 1000000ull;
    if (!wait) wait = 1;
    uint64_t start = gpu_ticks();
    while (gpu_ticks() - start < wait) {}
}

static int gpu_poll32(uint64_t addr, uint32_t mask, uint32_t want, uint32_t timeout_us) {
    uint64_t wait = (gpu_cntfrq() * (uint64_t)timeout_us) / 1000000ull;
    if (!wait) wait = 1;
    uint64_t start = gpu_ticks();
    for (;;) {
        if ((r32(addr) & mask) == want) return 1;
        if (gpu_ticks() - start >= wait) return 0;
    }
}

static uint64_t gpu_scm(uint32_t id, uint32_t args, uint64_t a, uint64_t b,
                        uint64_t c, uint64_t d, uint64_t *result) {
    register uint64_t x0 __asm__("x0") = id;
    register uint64_t x1 __asm__("x1") = args;
    register uint64_t x2 __asm__("x2") = a;
    register uint64_t x3 __asm__("x3") = b;
    register uint64_t x4 __asm__("x4") = c;
    register uint64_t x5 __asm__("x5") = d;
    register uint64_t x6 __asm__("x6") = 0;
    register uint64_t x7 __asm__("x7") = 0;
    for (unsigned i = 0; i < 64u; ++i) {
        x1 = args;
        x2 = a;
        x3 = b;
        x4 = c;
        x5 = d;
        x7 = 0;
        __asm__ volatile("dsb sy; smc #0"
                         : "+r"(x0), "+r"(x1), "+r"(x2), "+r"(x3),
                           "+r"(x4), "+r"(x5), "+r"(x6), "+r"(x7)
                         : : "memory", "cc");
        if (x0 != 1ull) break;
    }
    if (result) *result = x1;
    return x0;
}

static void mem_copy_bytes(uint64_t dst_pa, const uint8_t *src, uint64_t len) {
    volatile uint8_t *d = (volatile uint8_t *)(uintptr_t)dst_pa;
    for (uint64_t i = 0; i < len; ++i) d[i] = src[i];
    __asm__ volatile("dsb sy" ::: "memory");
}

static void mem_zero_words(uint64_t dst_pa, uint64_t bytes) {
    volatile uint64_t *d = (volatile uint64_t *)(uintptr_t)dst_pa;
    for (uint64_t i = 0; i < bytes / 8u; ++i) d[i] = 0;
    __asm__ volatile("dsb sy" ::: "memory");
}

static int cbcr_is_on(uint32_t v) {
    /* clk_branch2_check_halt: ON when CLK_OFF(31)==0, NOC_FSM[31:28]==2, or HW_CTL(1)==1. */
    if ((v & (1u << 31)) == 0u) return 1;
    if (((v >> 28) & 0xfu) == 0x2u) return 1;
    if (v & (1u << 1)) return 1;
    return 0;
}

static void enable_cbcr_delay(uint64_t cbcr) {
    rmw32(cbcr, 1u, 1u);
    gpu_delay_us(10);
}

static int enable_cbcr(uint64_t cbcr, uint32_t timeout_us) {
    rmw32(cbcr, 1u, 1u);
    uint64_t wait = (gpu_cntfrq() * (uint64_t)timeout_us) / 1000000ull;
    if (!wait) wait = 1;
    uint64_t start = gpu_ticks();
    for (;;) {
        if (cbcr_is_on(r32(cbcr))) return 1;
        if (gpu_ticks() - start >= wait) return 0;
    }
}

static int enable_gdsc_at(uint64_t gdscr, uint64_t status_reg, uint32_t timeout_us) {
    rmw32(gdscr, 1u, 0u); /* SW_COLLAPSE = 0 */
    uint64_t wait = (gpu_cntfrq() * (uint64_t)timeout_us) / 1000000ull;
    if (!wait) wait = 1;
    uint64_t start = gpu_ticks();
    for (;;) {
        if (((r32(status_reg) | r32(gdscr)) & (1u << 31)) != 0u) return 1;
        if (gpu_ticks() - start >= wait) return 0;
    }
}

static int config_rcg(uint64_t cmd_rcgr, uint32_t cfg_val, uint32_t timeout_us) {
    w32(cmd_rcgr + 4u, cfg_val);
    rmw32(cmd_rcgr, 1u, 1u); /* UPDATE = 1 */
    return gpu_poll32(cmd_rcgr, 1u, 0u, timeout_us);
}

static int enable_gpucc_pll0_320mhz(void) {
    const uint64_t pll = FG_GPU_GPUCC_PA;
    uint32_t cfa = (r32(pll + 0x1cu) >> 16) & 1u;
    uint32_t lock_bit = cfa ? (1u << 29) : (1u << 31);
    /* Locked is not enough: a reset that kept the PLL may have kept a governor's step. */
    if ((r32(pll + 0x00u) & lock_bit) == 0u || r32(pll + 0x04u) != 0x21u || r32(pll + 0x08u) != 0x5555u) {
        w32(pll + 0x04u, 0x21u);        /* L_VAL = 33 */
        w32(pll + 0x08u, 0x5555u);      /* ALPHA_VAL -> 19.2 * 33.333 = 640 MHz */
        w32(pll + 0x10u, 0x08200800u);  /* CONFIG_CTL */
        w32(pll + 0x14u, 0x05022001u);  /* CONFIG_CTL_U */
        w32(pll + 0x18u, 0x00000010u);  /* TEST_CTL */
        w32(pll + 0x0cu, 0x01000100u);  /* USER_CTL: POST_DIV=/2 (320 MHz), OUT_MAIN_EN=0 during lock */
        rmw32(pll + 0x00u, 1u << 1, 0u);
        rmw32(pll + 0x00u, 1u << 0, 0u);
        w32(pll + 0x28u, 0u);           /* OPMODE = STANDBY */
        rmw32(pll + 0x00u, 1u << 2, 1u << 2);
        rmw32(pll + 0x00u, 1u << 1, 1u << 1);
        gpu_delay_us(1);
        w32(pll + 0x28u, 1u);           /* OPMODE = RUN */
        if (!gpu_poll32(pll + 0x00u, lock_bit, lock_bit, 5000u)) return 0;
    }
    /* Keep POST_DIV bits intact, enable OUT_MAIN_EN (BIT(0)) and PLL OUTCTRL (BIT(0)). */
    rmw32(pll + 0x0cu, 1u, 1u);
    rmw32(pll + 0x00u, 1u, 1u);
    return 1;
}

static int gpu_power_and_clocks(void (*logx)(const char *, uint64_t), uint32_t *err_out, uint32_t *det_out) {
    /* 1. GCC config AHB + base votes (BEFORE touching GPUCC or MEMNOC). */
    if (!enable_cbcr(0x01436004ul, 5000u)) { *err_out = 0x0101u; *det_out = r32(0x01436004ul); return 0; }
    rmw32(0x01479004ul, (1u << 15) | (1u << 16), (1u << 15) | (1u << 16));
    gpu_delay_us(10);
    if (!enable_cbcr(0x01471154ul, 5000u)) { *err_out = 0x0102u; *det_out = r32(0x01471154ul); return 0; }
    rmw32(0x0147900cul, 1u << 4, 1u << 4);
    {
        uint64_t wait = (gpu_cntfrq() * 2000ull) / 1000000ull;
        uint64_t start = gpu_ticks();
        while (!cbcr_is_on(r32(0x01436040ul)) && gpu_ticks() - start < wait) {}
    }

    /* 2. GPUCC probe keep-alive (gpu_cc_cxo_aon_clk is BRANCH_HALT_DELAY). */
    rmw32(FG_GPU_GPUCC_PA + 0x1060ul, 0x1u, 0x1u);     /* CXO AON keep-alive */
    rmw32(FG_GPU_GPUCC_PA + 0x1098ul, 0xff0u, 0xff0u); /* GMU CBCR hysteresis */
    enable_cbcr_delay(FG_GPU_GPUCC_PA + 0x1004ul);     /* gpu_cc_cxo_aon_clk (DELAY) */

    /* 3. GDSCs FIRST (matching msm_kgsl enable_regulators() before kgsl_pwrctrl_clk()). */
    if (!enable_gdsc_at(FG_GPU_GPUCC_PA + 0x106cul, FG_GPU_GPUCC_PA + 0x106cul, 10000u)) {
        *err_out = 0x0203u;
        *det_out = r32(FG_GPU_GPUCC_PA + 0x106cul);
        return 0;
    }
    if (r32(FG_GPU_GPUCC_PA + 0x1008ul) & 1u) {
        w32(FG_GPU_GPUCC_PA + 0x1008ul, 0u);
        gpu_delay_us(2);
    }
    if (!enable_gdsc_at(FG_GPU_GPUCC_PA + 0x100cul, FG_GPU_GPUCC_PA + 0x1508ul, 10000u)) {
        *err_out = 0x0204u;
        *det_out = r32(FG_GPU_GPUCC_PA + 0x1508ul);
        return 0;
    }

    /* 4. Zonda PLL0 (320 MHz) + RCGs (GMU 200 MHz = 0x505, GFX3D 320 MHz = 0x101). */
    if (!enable_gpucc_pll0_320mhz()) {
        *err_out = 0x0205u;
        *det_out = r32(FG_GPU_GPUCC_PA + 0x00u);
        return 0;
    }
    if (!config_rcg(FG_GPU_GPUCC_PA + 0x1120ul, 0x505u, 5000u)) { *err_out = 0x0206u; *det_out = r32(FG_GPU_GPUCC_PA + 0x1120ul); return 0; }
    if (!config_rcg(FG_GPU_GPUCC_PA + 0x101cul, 0x101u, 5000u)) { *err_out = 0x0207u; *det_out = r32(FG_GPU_GPUCC_PA + 0x101cul); return 0; }

    /* 5. GPUCC branch clocks per verified gpucc-khaje halt_check flags. */
    enable_cbcr_delay(FG_GPU_GPUCC_PA + 0x1078ul); /* gpu_cc_ahb_clk (DELAY) */
    enable_cbcr_delay(FG_GPU_GPUCC_PA + 0x107cul); /* gpu_cc_crc_ahb_clk (DELAY) */
    enable_cbcr_delay(FG_GPU_GPUCC_PA + 0x108cul); /* gpu_cc_cx_snoc_dvm_clk (DELAY) */
    if (!enable_cbcr(FG_GPU_GPUCC_PA + 0x109cul, 5000u)) { *err_out = 0x0208u; *det_out = r32(FG_GPU_GPUCC_PA + 0x109cul); return 0; }
    if (!enable_cbcr(FG_GPU_GPUCC_PA + 0x1098ul, 5000u)) { *err_out = 0x0209u; *det_out = r32(FG_GPU_GPUCC_PA + 0x1098ul); return 0; }
    enable_cbcr_delay(FG_GPU_GPUCC_PA + 0x10a4ul); /* gpu_cc_cx_gfx3d_clk (DELAY) */
    enable_cbcr_delay(FG_GPU_GPUCC_PA + 0x1054ul); /* gpu_cc_gx_gfx3d_clk (SKIP) */
    if (!enable_cbcr(FG_GPU_GPUCC_PA + 0x5000ul, 5000u)) { *err_out = 0x020cu; *det_out = r32(FG_GPU_GPUCC_PA + 0x5000ul); return 0; }

    /* 6. GCC GPU NOC clocks (with CX/GX GDSCs + GPUCC AHB on). */
    if (!enable_cbcr(0x0143600cul, 5000u)) { *err_out = 0x0103u; *det_out = r32(0x0143600cul); return 0; }
    enable_cbcr_delay(0x01436018ul); /* gcc_gpu_snoc_dvm_gfx_clk (halt_reg=0) */

    logx("gpu: pll0_mode    ", r32(FG_GPU_GPUCC_PA + 0x00u));
    logx("gpu: cx/gx gdsc   ", ((uint64_t)r32(FG_GPU_GPUCC_PA + 0x106cul) << 32) | r32(FG_GPU_GPUCC_PA + 0x1508ul));
    return 1;
}

static int gpu_zap_auth_and_aperture(void (*logx)(const char *, uint64_t), uint32_t *err_out, uint32_t *det_out) {
    uint64_t mdt_len = (uint64_t)(gpu_zap_mdt_blob_end - gpu_zap_mdt_blob);
    uint64_t b02_len = (uint64_t)(gpu_zap_b02_blob_end - gpu_zap_b02_blob);
    if (mdt_len == 0 || mdt_len > 0x4000u || b02_len == 0 || b02_len > GPU_ZAP_MEM_SIZE) {
        *err_out = 0x0301u;
        *det_out = (uint32_t)((mdt_len << 16) | b02_len);
        return 0;
    }
    mem_copy_bytes(GPU_ZAP_META_PA, gpu_zap_mdt_blob, mdt_len);

    uint64_t res = 0;
    uint64_t rc = gpu_scm(SCM_PAS_INIT_IMAGE, 0x82u, GPU_ZAP_PAS_ID, GPU_ZAP_META_PA, 0, 0, &res);
    if (rc || res) { *err_out = 0x0302u; *det_out = (uint32_t)(rc ? rc : res); return 0; }

    rc = gpu_scm(SCM_PAS_MEM_SETUP, 0x3u, GPU_ZAP_PAS_ID, GPU_ZAP_MEM_PA, GPU_ZAP_MEM_SIZE, 0, &res);
    if (rc || res) { *err_out = 0x0303u; *det_out = (uint32_t)(rc ? rc : res); return 0; }

    mem_zero_words(GPU_ZAP_MEM_PA, GPU_ZAP_MEM_SIZE);
    mem_copy_bytes(GPU_ZAP_MEM_PA, gpu_zap_b02_blob, b02_len);

    rc = gpu_scm(SCM_PAS_AUTH_AND_RESET, 0x1u, GPU_ZAP_PAS_ID, 0, 0, 0, &res);
    if (rc || res) { *err_out = 0x0304u; *det_out = (uint32_t)(rc ? rc : res); return 0; }
    logx("gpu: zap_pas_ok   ", GPU_ZAP_PAS_ID);

    /* Open CP -> kgsl-smmu CB0 aperture (4 scalar args in x2..x5). */
    rc = gpu_scm(SCM_SET_SMMU_APERTURE, 0x4u, 0xffff0000ul, 0xfffffffful, 0xfffffffful, 0xfffffffful, &res);
    if (rc || res) { *err_out = 0x0305u; *det_out = (uint32_t)(rc ? rc : res); return 0; }
    logx("gpu: smmu_aper_ok ", 0);
    return 1;
}

static int gpu_smmu_cb0_init(void (*logx)(const char *, uint64_t), uint32_t *err_out, uint32_t *det_out) {
    const uint64_t smmu = FG_GPU_SMMU_PA;
    const uint64_t cb0  = FG_GPU_SMMU_CB0_PA;

    /* Diagnostic snapshot of kgsl-smmu@59a0000 GR0/GR1/CB0 before programming. */
    uint32_t cr0   = r32(smmu + 0x0000u);
    uint32_t idr0  = r32(smmu + 0x0020u);
    uint32_t smr0  = r32(smmu + 0x0800u);
    uint32_t s2cr0 = r32(smmu + 0x0c00u);
    logx("gpu: smmu_cr0/idr ", ((uint64_t)cr0 << 32) | idr0);
    logx("gpu: smmu_smr/s2  ", ((uint64_t)smr0 << 32) | s2cr0);
    logx("gpu: smmu_cb0_pre ", ((uint64_t)r32(cb0 + 0x58u) << 32) | r32(cb0 + 0x00u));

    /* Build 3-level AArch64 Stage-1 1:1 tables at 0xf1000000..0xf1003fff:
     *   T0SZ=32 (32-bit IOVA, 4 x 1 GiB L1 entries, AttrIdx 0 = 0x44 NC).
     *   L1[1] -> L2_FB   : 0x5c000000..0x5cbfffff (6 x 2 MiB = 12 MiB, covers double-buffered 720x1600x4 FB[0..1])
     *   L1[3] -> L2_GPU  : 0xf1000000..0xf11fffff via L3_GPU0 (4 KiB: SQE/shaders AP=11 RO+X,
     *                      since ARMv8 VMSAv8-64 makes EL0-writable AP=01 implicitly PXN;
     *                      RB0/fences AP=01 RW) + 0xf1200000..0xf1ffffff (7 x 2 MiB RW blocks).
     */
    mem_zero_words(GPU_PT_L1_PA, 4u * 4096u);
    volatile uint64_t *l1      = (volatile uint64_t *)(uintptr_t)GPU_PT_L1_PA;
    volatile uint64_t *l2_fb   = (volatile uint64_t *)(uintptr_t)GPU_PT_L2_FB_PA;
    volatile uint64_t *l2_gpu  = (volatile uint64_t *)(uintptr_t)GPU_PT_L2_GPU_PA;
    volatile uint64_t *l3_gpu0 = (volatile uint64_t *)(uintptr_t)GPU_PT_L3_GPU0_PA;

    l1[1] = (uint64_t)GPU_PT_L2_FB_PA  | 3ull;
    l1[3] = (uint64_t)GPU_PT_L2_GPU_PA | 3ull;

    /* 2 MiB block descriptor: bits[1:0]=01 (block), AttrIdx=0 (NC), AP=01 (RW), SH=3 (IS), AF=1. */
    /* Distinct ASIDs for system graphics and the dev game queue. */
#ifdef FOGONA_VULKAN
    const uint64_t ng = 1ull << 11;
#else
    const uint64_t ng = 0;
#endif
    const uint64_t blk_rw  = 0x741ull | ng;
    const uint64_t page_rw = 0x743ull | ng; /* L3 4 KiB page: AP=01 (RW, NC) */
    const uint64_t page_rx = 0x7c3ull | ng; /* L3 4 KiB page: AP=11 (RO+X for both PNU=1 & PNU=0) */
    const uint32_t fb_l2_idx = (0x5c000000u >> 21) & 511u; /* 0x0e0 */
    for (uint32_t b = 0; b < 6u; ++b) {
        uint64_t pa = 0x5c000000ull + ((uint64_t)b << 21);
        l2_fb[fb_l2_idx + b] = pa | (3ull << 53) | blk_rw;
    }
    const uint32_t open_surf_l2_idx = (0xd6000000u >> 21) & 511u; /* 0x0b0 = 176 */
    for (uint32_t b = 0u; b < 8u; ++b) {
        uint64_t pa = 0xd6000000ull + ((uint64_t)b << 21);
        l2_gpu[open_surf_l2_idx + b] = pa | (3ull << 53) | blk_rw;
    }
    const uint32_t gpu_l2_idx = (0xf1000000u >> 21) & 511u; /* 0x188 */
    l2_gpu[gpu_l2_idx] = (uint64_t)GPU_PT_L3_GPU0_PA | 3ull;
    /* Leave p = 0..15 (0xf1000000..0xf100ffff, CB0's own SMMU L1/L2/L3 page tables!)
     * UNMAPPED (0) so GPU DMA can never modify SMMU translation tables. */
    for (uint32_t p = 16u; p < 512u; ++p) {
        uint64_t pa = 0xf1000000ull + ((uint64_t)p << 12);
        /* 0xf1010000..0xf101ffff (SQE) and 0xf1040000..0xf11fffff (shaders + built-in RO tex) are RO+X. */
        uint64_t attr = ((p >= 16u && p < 32u) || p >= 64u) ? page_rx : page_rw;
        l3_gpu0[p] = pa | attr;
    }
    for (uint32_t b = 1u; b < 24u; ++b) {
        /* 0xf2000000..0xf2bfffff is the Fingerprint service's TA and SHMBridge
         * (fogona_supervisor.h FG_PA_FP_TA, FG_PA_FP_SHM): the GPU has no mapping of it. */
        if (b >= 8u && b < 14u) continue;
#ifdef FOGONA_VULKAN
        /* No system GPU alias to private scratch, seed pages, tables or private app code. */
        if (b >= 14u && b < 18u) continue;
#endif
        uint64_t pa = 0xf1000000ull + ((uint64_t)b << 21);
        /* Client 3D pool (0xf2c00000..0xf3ffffff, b >= 14) is strictly non-executable (UXN|PXN):
         * all shaders live in immutable RO+X 0xf1040000..0xf11fffff. */
        uint64_t xn = (b >= 14u) ? (3ull << 53) : 0ull;
        l2_gpu[gpu_l2_idx + b] = pa | xn | blk_rw;
    }
    __asm__ volatile("dsb sy" ::: "memory");

    /* Program GR1 CBA2R0 (VA64=1) and CBAR0 (S1) before touching CB0, matching speaker_dma.rs. */
    w32(smmu + 0x1800u, 1u);
    w32(smmu + 0x1000u, 0x0001f300u);

    /* Program CB0 (0x059a8000): match proven QSMMUv500 CB setup from speaker_dma.rs. */
    uint32_t stale_fsr = r32(cb0 + 0x58u);
    if (stale_fsr) w32(cb0 + 0x58u, stale_fsr);
    w32(cb0 + 0x00u, 0u);          /* SCTLR = 0 during programming */
    w32(cb0 + 0x10u, 0x00038010u); /* TCR2: SEP=7, AS=1 (16-bit ASID) */
    w32(cb0 + 0x30u, 0x00803020u); /* TCR: EPD1=1, SH0=IS, TG0=4K, T0SZ=32 */
    uint64_t ttbr0 = (0x0100ull << 48) | (uint64_t)GPU_PT_L1_PA;
    w64(cb0 + 0x20u, ttbr0);
    w64(cb0 + 0x28u, 0ull);
    w32(cb0 + 0x38u, 0x00000044u); /* MAIR0: AttrIdx 0 = Normal Non-Cacheable */
    w32(cb0 + 0x3cu, 0u);
    w32(cb0 + 0x00u, 0x00001027u); /* SCTLR: M=1, TRE=1, AFE=1, CFRE=1 */

    /* Route gfx3d_user (SID 0x00, mask 0x01 -> SIDs 0x00 & 0x01) to CB0. */
    unsigned slot = 0u;
    for (unsigned s = 0; s < 4u; ++s) {
        uint32_t e = r32(smmu + 0x0800u + 4u * s);
        if ((e >> 31) == 0u || (e & 0x7fffu) == 0u) {
            slot = s;
            break;
        }
    }
    w32(smmu + 0x0c00u + 4u * slot, 0u);           /* S2CR: TYPE=Translation, CBNDX=0 */
    w32(smmu + 0x0800u + 4u * slot, 0x80010000u);  /* SMR: VALID=1, MASK=0x01, ID=0x00 */
    if (cr0 & 1u) {
        /* Clear CLIENTPD if SMMU was left in bypass. */
        w32(smmu + 0x0000u, (cr0 & ~1u) | (1u << 10));
    }

    /* Invalidate CB0 TLB for ASID 0x100. */
    w32(cb0 + 0x610u, 0x100u);
    w32(cb0 + 0x7f0u, 0u);
    (void)gpu_poll32(cb0 + 0x7f4u, 1u, 0u, 2000u);

    uint32_t sctlr = r32(cb0 + 0x00u);
    uint64_t got_ttbr = r64(cb0 + 0x20u);
    logx("gpu: smmu_cb0_on  ", ((uint64_t)sctlr << 32) | (uint32_t)got_ttbr);
    logx("gpu: smmu_route   ", ((uint64_t)r32(smmu + 0x0800u + 4u * slot) << 32) | r32(smmu + 0x0000u));
    if ((sctlr & 1u) == 0u || got_ttbr != ttbr0) {
        *err_out = 0x0401u;
        *det_out = sctlr;
        return 0;
    }
    return 1;
}

/* Ringbuffer emitter (RB0 @ GPU_RB_PA, 8192 dwords). */
struct GpuRing {
    volatile uint32_t *buf;
    uint32_t wptr;
};

static inline void rb_emit(struct GpuRing *rb, uint32_t w) {
    rb->buf[rb->wptr] = w;
    rb->wptr = (rb->wptr + 1u) & (GPU_RB_DWORDS - 1u);
}

static inline void rb_emit_zeros(struct GpuRing *rb, uint32_t reg, uint32_t cnt) {
    rb_emit(rb, fg_pm4_pkt4(reg, cnt));
    for (uint32_t i = 0; i < cnt; ++i) rb_emit(rb, 0u);
}

static inline void rb_kick(struct GpuRing *rb) {
    __asm__ volatile("dsb sy" ::: "memory");
    gpu_w32(A6XX_CP_RB_WPTR, rb->wptr);
}

static int rb_wait_idle(struct GpuRing *rb, uint32_t timeout_us) {
    uint64_t wait = (gpu_cntfrq() * (uint64_t)timeout_us) / 1000000ull;
    if (!wait) wait = 1;
    uint64_t start = gpu_ticks();
    for (;;) {
        uint32_t rptr = gpu_r32(A6XX_CP_RB_RPTR);
        uint32_t st   = gpu_r32(A6XX_RBBM_STATUS);
        if (rptr == rb->wptr && (st & ~1u) == 0u) return 1;
        if (gpu_ticks() - start >= wait) return 0;
    }
}

static int rb_wait_mem32(uint64_t addr, uint32_t want, uint32_t timeout_us) {
    uint64_t wait = (gpu_cntfrq() * (uint64_t)timeout_us) / 1000000ull;
    if (!wait) wait = 1;
    uint64_t start = gpu_ticks();
    for (;;) {
        if (r32(addr) == want) return 1;
        if (gpu_ticks() - start >= wait) return 0;
    }
}

static void log_smmu_fault_if_any(void (*logx)(const char *, uint64_t)) {
    uint32_t fsr = r32(FG_GPU_SMMU_CB0_PA + 0x58u);
    if (fsr & 0x1feu) {
        logx("gpu: SMMU_FSR     ", fsr);
        logx("gpu: SMMU_FAR     ", r64(FG_GPU_SMMU_CB0_PA + 0x60u));
        logx("gpu: SMMU_FSYNR0  ", r32(FG_GPU_SMMU_CB0_PA + 0x68u));
        logx("gpu: SMMU_FSYNR1  ", r32(FG_GPU_SMMU_CB0_PA + 0x6cu));
    }
}

static int verify_surface_color(uint64_t surf_pa, uint32_t want, uint32_t *bad_val) {
    static const uint32_t sample_idx[] = {
        0u,
        GPU_W - 1u,
        (GPU_H / 2u) * GPU_W + (GPU_W / 2u),
        (GPU_H - 1u) * GPU_W,
        GPU_PIXELS - 1u,
    };
    volatile uint32_t *px = (volatile uint32_t *)(uintptr_t)surf_pa;
    for (unsigned i = 0; i < sizeof(sample_idx) / sizeof(sample_idx[0]); ++i) {
        uint32_t v = px[sample_idx[i]];
        if (v != want) {
            if (bad_val) *bad_val = v;
            return 0;
        }
    }
    return 1;
}

static void poison_surface_samples(uint64_t surf_pa) {
    static const uint32_t sample_idx[] = {
        0u,
        GPU_W - 1u,
        (GPU_H / 2u) * GPU_W + (GPU_W / 2u),
        (GPU_H - 1u) * GPU_W,
        GPU_PIXELS - 1u,
    };
    volatile uint32_t *px = (volatile uint32_t *)(uintptr_t)surf_pa;
    for (unsigned i = 0; i < sizeof(sample_idx) / sizeof(sample_idx[0]); ++i)
        px[sample_idx[i]] = 0xdeadbeefu;
    __asm__ volatile("dsb sy" ::: "memory");
}

#ifdef FOGONA_TURNIP_QUALIFY
#include "../../../tools/vulkan/record/qualify.h"
#endif

void fogona_gpu_init(void (*logx)(const char *, uint64_t)) {
    volatile struct FgGpuHandoff *ho = (volatile struct FgGpuHandoff *)(uintptr_t)FG_GPU_HANDOFF_PA;
    mem_zero_words(FG_GPU_HANDOFF_PA, 4096u);

    uint32_t err = 0, detail = 0;
    uint64_t sqe_len = (uint64_t)(gpu_sqe_blob_end - gpu_sqe_blob);
    if (sqe_len <= 8u || sqe_len > 65536u) {
        err = 0x0001u;
        detail = (uint32_t)sqe_len;
        goto fail;
    }
    /* First 4 bytes are header (0); dword 1 carries SQE firmware version (0x016ee206). */
    uint32_t sqe_ver = (uint32_t)gpu_sqe_blob[4]
                     | ((uint32_t)gpu_sqe_blob[5] << 8)
                     | ((uint32_t)gpu_sqe_blob[6] << 16)
                     | ((uint32_t)gpu_sqe_blob[7] << 24);
    ho->gpu_sqe_ver = sqe_ver;
    logx("gpu: sqe_ver      ", sqe_ver);

    /* 1. GCC + GPUCC clocks, Zonda PLL0 (320 MHz), CX/GX GDSCs, CBCRs. */
    if (!gpu_power_and_clocks(logx, &err, &detail)) goto fail;

    /* 2. a610_zap PAS 13 authentication + CP->SMMU CB0 aperture SMC. */
    if (!gpu_zap_auth_and_aperture(logx, &err, &detail)) goto fail;

    /* 3. Program kgsl-smmu@59a0000 CB0 Stage-1 1:1 page tables. */
    if (!gpu_smmu_cb0_init(logx, &err, &detail)) goto fail;

    /* 4. Live silicon MMIO proof: GMU always-on counter ticking + CP_SCRATCH(0) readback. */
    uint32_t aon1 = gpu_r32(A6XX_GMU_ALWAYS_ON_COUNTER_L);
    gpu_delay_us(15);
    uint32_t aon2 = gpu_r32(A6XX_GMU_ALWAYS_ON_COUNTER_L);
    gpu_w32(A6XX_CP_SCRATCH_0, FG_GPU_CHIP_ID);
    uint32_t scratch = gpu_r32(A6XX_CP_SCRATCH_0);
    logx("gpu: aon_delta    ", (uint32_t)(aon2 - aon1));
    logx("gpu: scratch_id   ", scratch);
    if (aon2 == aon1 || scratch != FG_GPU_CHIP_ID) {
        err = 0x0501u;
        detail = scratch;
        goto fail;
    }
    ho->gpu_chip_id = FG_GPU_CHIP_ID;

    /* 5. Adreno 610 HW init (matches Linux drm/msm a6xx_hw_init GMU-wrapper path). */
    gpu_w32(A6XX_RBBM_SW_RESET_CMD, 1u);
    (void)gpu_r32(A6XX_RBBM_SW_RESET_CMD);
    gpu_delay_us(100);
    gpu_w32(A6XX_RBBM_SW_RESET_CMD, 0u);
    (void)gpu_r32(A6XX_RBBM_SW_RESET_CMD);
    gpu_delay_us(2);

    gpu_w32(A6XX_GBIF_HALT, 0u);
    (void)gpu_r32(A6XX_GBIF_HALT);
    gpu_w32(A6XX_RBBM_GBIF_HALT, 0u);
    (void)gpu_r32(A6XX_RBBM_GBIF_HALT);

    /* Disable secure TSB. */
    gpu_w32(A6XX_RBBM_SECVID_TSB_CNTL, 0u);
    gpu_w64(A6XX_RBBM_SECVID_TSB_TRUSTED_BASE, 0ull);
    gpu_w32(A6XX_RBBM_SECVID_TSB_TRUSTED_SIZE, 0u);

    /* 64-bit addressing mode across all 12 GPU blocks. */
    static const uint32_t addr_mode_regs[] = {
        A6XX_CP_ADDR_MODE_CNTL, A6XX_VSC_ADDR_MODE_CNTL, A6XX_GRAS_ADDR_MODE_CNTL,
        A6XX_RB_ADDR_MODE_CNTL, A6XX_PC_ADDR_MODE_CNTL,  A6XX_HLSQ_ADDR_MODE_CNTL,
        A6XX_VFD_ADDR_MODE_CNTL, A6XX_VPC_ADDR_MODE_CNTL, A6XX_UCHE_ADDR_MODE_CNTL,
        A6XX_SP_ADDR_MODE_CNTL, A6XX_TPL1_ADDR_MODE_CNTL, A6XX_RBBM_SECVID_TSB_ADDR_MODE,
    };
    for (unsigned i = 0; i < sizeof(addr_mode_regs) / sizeof(addr_mode_regs[0]); ++i)
        gpu_w32(addr_mode_regs[i], 0x1u);

    /* Keep all GPU clocks active during bring-up. */
    gpu_w32(A6XX_RBBM_CLOCK_CNTL, 0x0u);

    /* GBIF QSB + client QoS. */
    gpu_w32(A6XX_GBIF_QSB_SIDE0, 0x00071620u);
    gpu_w32(A6XX_GBIF_QSB_SIDE1, 0x00071620u);
    gpu_w32(A6XX_GBIF_QSB_SIDE2, 0x00071620u);
    gpu_w32(A6XX_GBIF_QSB_SIDE3, 0x00071620u);
    gpu_w32(A6XX_RBBM_GBIF_CLIENT_QOS_CNTL, 0x3u);

    /* UCHE + 132 KiB GMEM range. */
    gpu_w64(A6XX_UCHE_WRITE_RANGE_MAX, 0x0001ffffffffffc0ull);
    gpu_w64(A6XX_UCHE_WRITE_THRU_BASE, 0x0001fffffffff000ull);
    gpu_w64(A6XX_UCHE_TRAP_BASE,       0x0001fffffffff000ull);
    gpu_w64(A6XX_UCHE_GMEM_RANGE_MIN,  0x0000000000100000ull);
    gpu_w64(A6XX_UCHE_GMEM_RANGE_MAX,  0x0000000000120fffull);
    gpu_w32(A6XX_UCHE_FILTER_CNTL,     0x00000804u);
    gpu_w32(A6XX_UCHE_CACHE_WAYS,      0x00000004u);
    gpu_w32(A6XX_UCHE_CLIENT_PF,       0x00000081u);

    /* A610 CP/PC tuning. */
    gpu_w32(A6XX_CP_ROQ_THRESHOLDS_2,  0x00800060u);
    gpu_w32(A6XX_CP_ROQ_THRESHOLDS_1,  0x40201b16u);
    gpu_w32(A6XX_CP_MEM_POOL_SIZE,     48u);
    gpu_w32(A6XX_CP_MEM_POOL_DBG_ADDR, 47u);
    gpu_w32(A6XX_PC_DBG_ECO_CNTL,      0x00080000u);
    gpu_w32(A6XX_CP_AHB_CNTL,          0x1u);

    /* UBWC 1.0 + HBB 14. */
    gpu_w32(A6XX_RB_NC_MODE_CNTL,      0x0000000bu);
    gpu_w32(A6XX_TPL1_NC_MODE_CNTL,    0x0000000bu);
    gpu_w32(A6XX_SP_NC_MODE_CNTL,      0x0000000bu);

    /* Perf counters + hang detector (0x401fffff Linux A6xx std) + masked IRQs (polling in loader). */
    gpu_w32(A6XX_RBBM_PERFCTR_CNTL,          0x1u);
    gpu_w32(A6XX_RBBM_PERFCTR_GPU_BUSY_MASK, 0xffffffffu);
    gpu_w32(A6XX_CP_PERFCTR_CP_SEL_0,        0x0u);
    gpu_w32(A6XX_RBBM_INTERFACE_HANG_INT_CTL, 0x401fffffu);
    gpu_w32(A6XX_RBBM_INT_0_MASK,            0x0u);

    /* 6. Stage SQE microcode (strip 4-byte file header -> 32,500 B) and initialize RB0. */
    mem_zero_words(GPU_SQE_PA, 65536u);
    mem_copy_bytes(GPU_SQE_PA, gpu_sqe_blob + 4, sqe_len - 4u);
    mem_zero_words(GPU_RB_PA, GPU_RB_DWORDS * 4u + 4096u);

    gpu_w64(A6XX_CP_SQE_INSTR_BASE, (uint64_t)GPU_SQE_PA);
    gpu_w64(A6XX_CP_RB_BASE,        (uint64_t)GPU_RB_PA);
    gpu_w32(A6XX_CP_RB_CNTL,        0x0800020cu); /* BUFSZ=12 (32 KiB), BLKSZ=2, NO_UPDATE=1 */
    gpu_w64(A6XX_CP_RB_RPTR_ADDR,   (uint64_t)GPU_RPTR_PA);
    gpu_w32(A6XX_CP_RB_RPTR,        0u);
    gpu_w32(A6XX_CP_RB_WPTR,        0u);
    gpu_w32(A6XX_CP_SQE_CNTL,       0x1u);        /* Boot SQE! */

    struct GpuRing rb = { (volatile uint32_t *)(uintptr_t)GPU_RB_PA, 0u };

    /* 7. Stage 1 Proof: CP_ME_INIT -> CP_SET_SECURE_MODE(0) -> CP_MEM_WRITE 0xCAFE0610. */
    rb_emit(&rb, fg_pm4_pkt7(CP_ME_INIT, 8u));
    rb_emit(&rb, 0x0000002fu);
    rb_emit(&rb, 0x00000003u);
    rb_emit(&rb, 0x20000000u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_kick(&rb);
    if (!rb_wait_idle(&rb, 100000u)) {
        err = 0x0601u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        log_smmu_fault_if_any(logx);
        goto fail;
    }

    rb_emit(&rb, fg_pm4_pkt7(CP_SET_SECURE_MODE, 1u));
    rb_emit(&rb, 0u);
    rb_kick(&rb);
    if (!rb_wait_idle(&rb, 100000u)) {
        err = 0x0602u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        log_smmu_fault_if_any(logx);
        goto fail;
    }

    rb_emit(&rb, fg_pm4_pkt7(CP_MEM_WRITE, 3u));
    rb_emit(&rb, GPU_FENCE_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, FG_GPU_FENCE_MAGIC);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_MEM_WRITES, 0u));
    rb_emit(&rb, fg_pm4_pkt7(CP_WHERE_AM_I, 2u));
    rb_emit(&rb, GPU_RPTR_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x00000004u); /* CACHE_FLUSH_TS */
    rb_emit(&rb, GPU_TS1_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 1u);
    rb_kick(&rb);

    if (!rb_wait_mem32(GPU_TS1_PA, 1u, 100000u) || !rb_wait_idle(&rb, 100000u)) {
        err = 0x0603u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        log_smmu_fault_if_any(logx);
        goto fail;
    }

    uint32_t fence_val = r32(GPU_FENCE_PA);
    uint32_t rptr_hw   = gpu_r32(A6XX_CP_RB_RPTR);
    uint32_t rptr_mem  = r32(GPU_RPTR_PA);
    ho->gpu_fence      = fence_val;
    ho->gpu_rptr_wptr  = (rptr_hw << 16) | (rb.wptr & 0xffffu);
    logx("gpu: stage1_fence ", fence_val);
    logx("gpu: rptr/wptr    ", ((uint64_t)rptr_mem << 32) | ho->gpu_rptr_wptr);
    if (fence_val != FG_GPU_FENCE_MAGIC || rptr_hw != rb.wptr) {
        err = 0x0604u;
        detail = fence_val;
        goto fail;
    }
    ho->gpu_sqe_ok = 1u;

    /* 8. Stage 2 Proof: Adreno 610 A2D 720x1600 BGRA8888 Solid Fill + Copy Blit + Benchmark. */
    poison_surface_samples(GPU_SURF_A_PA);
    poison_surface_samples(GPU_SURF_B_PA);

    /* One-time A610 A2D preamble. */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_UCHE_UNKNOWN_0E12, 1u));
    rb_emit(&rb, 0x10000000u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_RBP_CNTL, 1u));
    rb_emit(&rb, 0x00000001u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_DBG_ECO_CNTL, 1u));
    rb_emit(&rb, 0x04100000u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_PC_MODE_CNTL, 2u));
    rb_emit(&rb, 0x0000000fu);
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_VFD_POWER_CNTL, 1u));
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, fg_pm4_pkt7(CP_SET_MODE, 1u));
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, fg_pm4_pkt7(CP_SET_MARKER, 1u));
    rb_emit(&rb, 12u); /* RM6_BLIT2DSCALE, USES_GMEM=0 */
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_CCU_CNTL, 1u));
    rb_emit(&rb, 0x01000001u); /* A610 sysmem bypass */
    rb_kick(&rb);
    if (!rb_wait_idle(&rb, 100000u)) {
        err = 0x0701u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        goto fail;
    }

    uint64_t hz = gpu_cntfrq();

    /* Op 2A: 2D Solid Fill -> Surf A (0xf1200000, 720x1600 BGRA8888 0xFF7B4BC4). */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7u));
    rb_emit(&rb, 0x00f03080u); /* solid_color=1, fmt=0x30, mask=0xf, ifmt=0 */
    rb_emit(&rb, 0u);
    rb_emit(&rb, GPU_W - 1u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, GPU_H - 1u);
    rb_emit(&rb, 0x00000000u); /* DEST_TL */
    rb_emit(&rb, ((GPU_H - 1u) << 16) | (GPU_W - 1u)); /* DEST_BR = 0x063f02cf */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2u));
    rb_emit(&rb, 0x00f03080u);
    rb_emit(&rb, 0x00000000u); /* RB_A2D_PIXEL_CNTL */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1u));
    rb_emit(&rb, 0x0000f180u); /* fmt=0x30<<3, mask=0xf<<12 */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_CLEAR_COLOR_DW0, 4u));
    rb_emit(&rb, 0x7bu); /* R */
    rb_emit(&rb, 0x4bu); /* G */
    rb_emit(&rb, 0xc4u); /* B */
    rb_emit(&rb, 0xffu); /* A -> WXYZ writes 0xFF7B4BC4 */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4u));
    rb_emit(&rb, 0x00000430u); /* WXYZ | FMT6_8_8_8_8_UNORM | LINEAR */
    rb_emit(&rb, GPU_SURF_A_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_W * 4u) >> 6); /* pitch = 2880 >> 6 = 45 (0x2d) */
    rb_emit(&rb, fg_pm4_pkt7(CP_BLIT, 1u));
    rb_emit(&rb, 3u); /* BLIT_OP_SCALE */
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x1du); /* PC_CCU_FLUSH_COLOR_TS */
    rb_emit(&rb, GPU_CCU_TS2_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 2u);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x04u); /* CACHE_FLUSH_TS */
    rb_emit(&rb, GPU_TS2_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 2u);

    uint64_t t0 = gpu_ticks();
    rb_kick(&rb);
    if (!rb_wait_mem32(GPU_TS2_PA, 2u, 200000u) || !rb_wait_idle(&rb, 100000u)) {
        err = 0x0702u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        log_smmu_fault_if_any(logx);
        goto fail;
    }
    uint64_t t1 = gpu_ticks();
    ho->gpu_fill_us = (uint32_t)(((t1 - t0) * 1000000ull) / hz);

    uint32_t bad_px = 0;
    if (!verify_surface_color(GPU_SURF_A_PA, FG_GPU_FILL_COLOR, &bad_px)) {
        err = 0x0703u;
        detail = bad_px;
        logx("gpu: fill_bad_px  ", bad_px);
        goto fail;
    }

    /* Op 2B: 2D Copy Blit Surf A (0xf1200000) -> Surf B (0xf1800000), 720x1600. */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7u));
    rb_emit(&rb, 0x00f03000u); /* solid_color=0 */
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_W - 1u) << 8); /* GRAS_A2D_SRC_XMAX (s16.8) */
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_H - 1u) << 8); /* GRAS_A2D_SRC_YMAX (s16.8) */
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, ((GPU_H - 1u) << 16) | (GPU_W - 1u));
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2u));
    rb_emit(&rb, 0x00f03000u);
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1u));
    rb_emit(&rb, 0x0000f180u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4u));
    rb_emit(&rb, 0x00000430u);
    rb_emit(&rb, GPU_SURF_B_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_W * 4u) >> 6);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_TPL1_A2D_SRC_TEXTURE_INFO, 5u));
    rb_emit(&rb, 0x00500430u); /* unk20|unk22|WXYZ|FMT6_8_8_8_8_UNORM */
    rb_emit(&rb, (GPU_H << 15) | GPU_W); /* 0x032002d0 */
    rb_emit(&rb, GPU_SURF_A_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, ((GPU_W * 4u) >> 6) << 9); /* 45 << 9 = 0x5a00 */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_TPL1_A2D_SRC_FLAG_BASE, 3u));
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt7(CP_BLIT, 1u));
    rb_emit(&rb, 3u);
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x1du); /* PC_CCU_FLUSH_COLOR_TS */
    rb_emit(&rb, GPU_CCU_TS3_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 3u);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x04u); /* CACHE_FLUSH_TS */
    rb_emit(&rb, GPU_TS3_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 3u);

    uint64_t t2 = gpu_ticks();
    rb_kick(&rb);
    if (!rb_wait_mem32(GPU_TS3_PA, 3u, 200000u) || !rb_wait_idle(&rb, 100000u)) {
        err = 0x0704u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        log_smmu_fault_if_any(logx);
        goto fail;
    }
    uint64_t t3 = gpu_ticks();
    ho->gpu_blit_us = (uint32_t)(((t3 - t2) * 1000000ull) / hz);
    ho->gpu_rptr_wptr = (gpu_r32(A6XX_CP_RB_RPTR) << 16) | (rb.wptr & 0xffffu);

    if (!verify_surface_color(GPU_SURF_B_PA, FG_GPU_FILL_COLOR, &bad_px)) {
        err = 0x0705u;
        detail = bad_px;
        logx("gpu: blit_bad_px  ", bad_px);
        goto fail;
    }
    ho->gpu_2d_ok = 1u;

    /* CPU 64-bit fill + copy benchmark over the same 720x1600x4 surfaces for baseline reference. */
    uint64_t fill64 = ((uint64_t)FG_GPU_FILL_COLOR << 32) | FG_GPU_FILL_COLOR;
    volatile uint64_t *sa = (volatile uint64_t *)(uintptr_t)GPU_SURF_A_PA;
    volatile uint64_t *sb = (volatile uint64_t *)(uintptr_t)GPU_SURF_B_PA;
    uint64_t c0 = gpu_ticks();
    for (uint32_t i = 0; i < GPU_PIXELS / 2u; ++i) sa[i] = fill64;
    __asm__ volatile("dsb sy" ::: "memory");
    uint64_t c1 = gpu_ticks();
    for (uint32_t i = 0; i < GPU_PIXELS / 2u; ++i) sb[i] = sa[i];
    __asm__ volatile("dsb sy" ::: "memory");
    uint64_t c2 = gpu_ticks();

    ho->gpu_cpu_fill_us = (uint32_t)(((c1 - c0) * 1000000ull) / hz);
    ho->gpu_cpu_blit_us = (uint32_t)(((c2 - c1) * 1000000ull) / hz);
    logx("gpu: fill_us(g/c) ", ((uint64_t)ho->gpu_fill_us << 32) | ho->gpu_cpu_fill_us);
    logx("gpu: blit_us(g/c) ", ((uint64_t)ho->gpu_blit_us << 32) | ho->gpu_cpu_blit_us);

    /* 9. Stage 3 Proof (Phase B1): A610 3D Sysmem Smooth-Shaded RGB Triangle (IR3 VS+FS). */
    static const uint32_t ir3_vs[8] = {
        0x00000000u, 0x03000000u, /* end */
        0u, 0u, 0u, 0u, 0u, 0u,   /* nop x3 */
    };
    static const uint32_t ir3_fs[16] = {
        0x00002000u, 0x47308b04u, /* (rpt3)bary.f (ei)r1.x, (r)0, r0.x */
        0x00000000u, 0x00000500u, /* (rpt5)nop */
        0x00000000u, 0x03000000u, /* end */
        0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u, /* nop x5 */
    };
    /* 3 verts x 32 B stride: vec4 pos @ +0, vec4 col @ +16 (top Red, BL Green, BR Blue). */
    static const uint32_t tri_vb[24] = {
        0x00000000u, 0xbf400000u, 0x00000000u, 0x3f800000u, /* ( 0.00, -0.75, 0, 1) */
        0x3f800000u, 0x00000000u, 0x00000000u, 0x3f800000u, /* ( 1.00,  0.00, 0, 1) */
        0xbf400000u, 0x3f400000u, 0x00000000u, 0x3f800000u, /* (-0.75,  0.75, 0, 1) */
        0x00000000u, 0x3f800000u, 0x00000000u, 0x3f800000u, /* ( 0.00,  1.00, 0, 1) */
        0x3f400000u, 0x3f400000u, 0x00000000u, 0x3f800000u, /* ( 0.75,  0.75, 0, 1) */
        0x00000000u, 0x00000000u, 0x3f800000u, 0x3f800000u, /* ( 0.00,  0.00, 1, 1) */
    };
    mem_zero_words(GPU_VS_PA, 256u); /* zero-pad both VS (0..127) and FS (128..255) to 128 B */
    mem_copy_bytes(GPU_VS_PA, (const uint8_t *)ir3_vs, sizeof(ir3_vs));
    mem_copy_bytes(GPU_FS_PA, (const uint8_t *)ir3_fs, sizeof(ir3_fs));
    mem_copy_bytes(GPU_VB_PA, (const uint8_t *)tri_vb, sizeof(tri_vb));

    /* Stage 3A: Clear Surf A to dark slate 0xFF14151A via A2D solid fill. */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7u));
    rb_emit(&rb, 0x00f03080u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, GPU_W - 1u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, GPU_H - 1u);
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, ((GPU_H - 1u) << 16) | (GPU_W - 1u));
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2u));
    rb_emit(&rb, 0x00f03080u);
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1u));
    rb_emit(&rb, 0x0000f180u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_CLEAR_COLOR_DW0, 4u));
    rb_emit(&rb, 0x14u); /* R */
    rb_emit(&rb, 0x15u); /* G */
    rb_emit(&rb, 0x1au); /* B */
    rb_emit(&rb, 0xffu); /* A -> WXYZ writes 0xFF14151A */
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4u));
    rb_emit(&rb, 0x00000430u);
    rb_emit(&rb, GPU_SURF_A_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_W * 4u) >> 6);
    rb_emit(&rb, fg_pm4_pkt7(CP_BLIT, 1u));
    rb_emit(&rb, 3u);
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x1du);
    rb_emit(&rb, GPU_CCU_TS4_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 4u);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x04u);
    rb_emit(&rb, GPU_TS4_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 4u);
    rb_kick(&rb);
    if (!rb_wait_mem32(GPU_TS4_PA, 4u, 200000u) || !rb_wait_idle(&rb, 100000u)) {
        err = 0x0801u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        log_smmu_fault_if_any(logx);
        goto fail;
    }

    /* Stage 3B: Emit full clean A610 3D sysmem direct-render state + IR3 shaders + draw. */
    rb_emit(&rb, fg_pm4_pkt7(CP_SET_MARKER, 1u));
    rb_emit(&rb, 1u); /* RM6_DIRECT_RENDER, USES_GMEM=0 */
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt4(0x0bb08u, 1u)); /* SP_UPDATE_CNTL: enable all HLSQ/SP state updates */
    rb_emit(&rb, 0x000fffffu);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_CCU_CNTL, 1u));
    rb_emit(&rb, 0x01000001u);

    /* 1. Disable all CP Draw-State groups & clear preamble/bin/postamble pointers. */
    rb_emit(&rb, fg_pm4_pkt7(CP_SET_DRAW_STATE, 3u));
    rb_emit(&rb, 0x00040000u); /* DISABLE_ALL_GROUPS = BIT(18) */
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    for (uint32_t amble_type = 0u; amble_type < 3u; ++amble_type) {
        rb_emit(&rb, fg_pm4_pkt7(CP_SET_AMBLE, 3u));
        rb_emit(&rb, 0u);
        rb_emit(&rb, 0u);
        rb_emit(&rb, amble_type << 20);
    }
    rb_emit(&rb, fg_pm4_pkt7(CP_SKIP_IB2_ENABLE_GLOBAL, 1u));
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt7(CP_SKIP_IB2_ENABLE_LOCAL, 1u));
    rb_emit(&rb, 1u);
    rb_emit(&rb, fg_pm4_pkt7(CP_SET_VISIBILITY_OVERRIDE, 1u));
    rb_emit(&rb, 1u);

    /* Static non-context regs (Mesa A610 raw_magic_regs + fd6_emit_static_regs) + WFI. */
    rb_emit_zeros(&rb, 0x08600u, 1u);
    rb_emit_zeros(&rb, 0x09600u, 1u);
    rb_emit_zeros(&rb, 0x09602u, 1u);
    rb_emit_zeros(&rb, 0x09e72u, 1u);
    rb_emit_zeros(&rb, 0x0ae00u, 1u);
    rb_emit_zeros(&rb, 0x0ae03u, 2u); /* 0x0ae03, 0x0ae04 */
    rb_emit(&rb, fg_pm4_pkt4(0x0ae0fu, 1u)); rb_emit(&rb, 0x0000003fu);
    rb_emit_zeros(&rb, 0x0b600u, 1u);
    rb_emit(&rb, fg_pm4_pkt4(0x0b605u, 1u)); rb_emit(&rb, 0x00000044u);
    rb_emit(&rb, fg_pm4_pkt4(0x0be00u, 2u)); rb_emit(&rb, 0x00000080u); rb_emit(&rb, 0u);
    rb_emit_zeros(&rb, 0x0be04u, 1u);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));

    /* 2. Zero all unused Depth / Stencil / LRZ / Flag / Border-Color / PVT_MEM / unused stages. */
    rb_emit_zeros(&rb, 0x08094u, 1u); /* GRAS_SU_DEPTH_PLANE_CNTL */
    rb_emit_zeros(&rb, 0x08098u, 1u); /* GRAS_SU_DEPTH_BUFFER_INFO (DEPTH6_NONE) */
    rb_emit_zeros(&rb, 0x08872u, 6u); /* RB_DEPTH_BUFFER_INFO..GMEM_BASE */
    rb_emit_zeros(&rb, 0x08880u, 7u); /* RB_STENCIL_CNTL..GMEM_BASE */
    rb_emit_zeros(&rb, 0x088d5u, 1u); /* RB_RESOLVE_GMEM_BUFFER_INFO */
    rb_emit_zeros(&rb, 0x08900u, 6u); /* RB_DEPTH_FLAG_BUFFER + RB_COLOR_FLAG_BUFFER[0] */
    rb_emit_zeros(&rb, 0x08100u, 2u); /* GRAS_LRZ_CNTL, GRAS_LRZ_PS_INPUT_CNTL */
    rb_emit_zeros(&rb, 0x08103u, 5u); /* GRAS_LRZ_BUFFER_BASE..FAST_CLEAR_BASE */
    rb_emit_zeros(&rb, 0x08109u, 2u); /* GRAS_LRZ_PS_SAMPLEFREQ_CNTL, VIEW_INFO */

    rb_emit_zeros(&rb, 0x0a83bu, 1u); /* SP_HS_CONFIG */
    rb_emit_zeros(&rb, 0x0a863u, 1u); /* SP_DS_CONFIG */
    rb_emit_zeros(&rb, 0x0a894u, 1u); /* SP_GS_CONFIG */
    rb_emit_zeros(&rb, 0x0a9bbu, 1u); /* SP_CS_CONFIG */
    rb_emit_zeros(&rb, 0x0b801u, 3u); /* SP_HS/DS/GS_CONST_CONFIG */
    rb_emit_zeros(&rb, 0x0a801u, 1u); /* SP_VS_BOOLEAN_CF_MASK */
    rb_emit_zeros(&rb, 0x0a81eu, 4u); /* SP_VS_PVT_MEM_PARAM/BASE/SIZE */
    rb_emit_zeros(&rb, 0x0a825u, 1u); /* SP_VS_PVT_MEM_STACK_OFFSET */
    rb_emit_zeros(&rb, 0x0a981u, 1u); /* SP_PS_BOOLEAN_CF_MASK */
    rb_emit_zeros(&rb, 0x0a985u, 4u); /* SP_PS_PVT_MEM_PARAM/BASE/SIZE */
    rb_emit_zeros(&rb, 0x0a9a8u, 2u); /* SP_UNKNOWN_A9A8, SP_PS_PVT_MEM_STACK_OFFSET */
    rb_emit(&rb, fg_pm4_pkt4(0x0ab00u, 1u)); rb_emit(&rb, 0x00000005u); /* SP_MODE_CNTL */
    rb_emit_zeros(&rb, 0x0ab20u, 1u); /* SP_GFX_USIZE */
    rb_emit_zeros(&rb, 0x0b982u, 1u); /* SP_LB_PARAM_LIMIT */
    rb_emit_zeros(&rb, 0x0bb11u, 1u);
    rb_emit_zeros(&rb, 0x0b180u, 4u); /* TPL1_CS_BORDER_COLOR_BASE, PS_ROTATION/SWIZZLE */
    rb_emit(&rb, fg_pm4_pkt4(0x0b300u, 4u)); /* TPL1_RAS_MSAA, DEST_MSAA (MSAA_DISABLE=4), GFX_BORDER_COLOR_BASE */
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0x00000004u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt4(0x0b309u, 1u)); rb_emit(&rb, 0x000000a2u); /* TPL1_MODE_CNTL */

    /* Vertex Shader state. */
    rb_emit(&rb, fg_pm4_pkt4(0x0a800u, 1u)); /* SP_VS_CNTL_0 */
    rb_emit(&rb, 0x00100100u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a802u, 2u)); /* SP_VS_OUTPUT_CNTL, SP_VS_OUTPUT[0] */
    rb_emit(&rb, 0x00000002u);
    rb_emit(&rb, 0x0f000f04u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a813u, 1u)); /* SP_VS_VPC_DEST[0] */
    rb_emit(&rb, 0x00000400u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a81bu, 3u)); /* SP_VS_PROGRAM_COUNTER_OFFSET, SP_VS_BASE */
    rb_emit(&rb, 0u);
    rb_emit(&rb, GPU_VS_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a823u, 2u)); /* SP_VS_CONFIG, SP_VS_INSTR_SIZE */
    rb_emit(&rb, 0x00000100u);
    rb_emit(&rb, 0x00000001u);
    rb_emit(&rb, fg_pm4_pkt4(0x0b800u, 1u)); /* SP_VS_CONST_CONFIG */
    rb_emit(&rb, 0x00000100u);

    /* Fragment Shader state (incl. SP_BLEND/SRGB/OUTPUT_MASK/OUTPUT_CNTL/MRT_CNTL!). */
    rb_emit(&rb, fg_pm4_pkt4(0x0a980u, 1u)); /* SP_PS_CNTL_0 */
    rb_emit(&rb, 0x81400100u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a982u, 3u)); /* SP_PS_PROGRAM_COUNTER_OFFSET, SP_PS_BASE */
    rb_emit(&rb, 0u);
    rb_emit(&rb, GPU_FS_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a989u, 6u)); /* SP_BLEND, SP_SRGB, SP_PS_OUTPUT_MASK, OUTPUT_CNTL, MRT_CNTL, OUTPUT[0] */
    rb_emit(&rb, 0u);          /* SP_BLEND_CNTL */
    rb_emit(&rb, 0u);          /* SP_SRGB_CNTL */
    rb_emit(&rb, 0x0000000fu); /* SP_PS_OUTPUT_MASK */
    rb_emit(&rb, 0xfcfcfc00u); /* SP_PS_OUTPUT_CNTL */
    rb_emit(&rb, 0x00000001u); /* SP_PS_MRT_CNTL (1 MRT!) */
    rb_emit(&rb, 0x00000004u); /* SP_PS_OUTPUT[0] (r1.x full) */
    rb_emit(&rb, fg_pm4_pkt4(0x0a996u, 1u)); /* SP_PS_MRT[0] */
    rb_emit(&rb, 0x00000030u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a99eu, 1u)); /* SP_PS_INITIAL_TEX_LOAD_CNTL */
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt4(0x0ab04u, 2u)); /* SP_PS_CONFIG, SP_PS_INSTR_SIZE (= 1 unit = 128 B) */
    rb_emit(&rb, 0x00000100u);
    rb_emit(&rb, 0x00000001u);
    rb_emit(&rb, fg_pm4_pkt4(0x0b980u, 1u)); /* SP_PS_WAVE_CNTL */
    rb_emit(&rb, 0x00000002u);
    rb_emit(&rb, fg_pm4_pkt4(0x0b983u, 4u)); /* SP_REG_PROG_ID_0..3 */
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, 0xfcfcfc00u);
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, fg_pm4_pkt4(0x0bb10u, 1u)); /* SP_PS_CONST_CONFIG */
    rb_emit(&rb, 0x00000100u);

    /* 5. Preload VS & FS into SP instruction cache AFTER SP_VS/PS state (1 unit = 128 B each). */
    rb_emit(&rb, fg_pm4_pkt7(CP_LOAD_STATE6_GEOM, 3u));
    rb_emit(&rb, 0x00620000u); /* NUM_UNIT=1, SB6_VS_SHADER=8, SS6_INDIRECT=2 */
    rb_emit(&rb, GPU_VS_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt7(CP_LOAD_STATE6_FRAG, 3u));
    rb_emit(&rb, 0x00720000u); /* NUM_UNIT=1, SB6_FS_SHADER=12, SS6_INDIRECT=2 */
    rb_emit(&rb, GPU_FS_PA);
    rb_emit(&rb, 0u);

    /* 3. VFD (Vertex Fetch & Decode) + zero unused VB slots 1..31. */
    rb_emit(&rb, fg_pm4_pkt4(0x0a000u, 10u)); /* VFD_CNTL_0..6, RENDER_MODE, STEREO, MODE_CNTL */
    rb_emit(&rb, 0x00000202u);
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, 0xfcfcfcfcu);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);          /* VFD_RENDER_MODE */
    rb_emit(&rb, 0u);          /* VFD_STEREO_RENDERING_CNTL */
    rb_emit(&rb, 0x00000003u); /* VFD_MODE_CNTL: VERTEX | INSTANCE */
    rb_emit(&rb, fg_pm4_pkt4(0x0a00eu, 6u)); /* INDEX_OFFSET, INSTANCE_START, VERTEX_BUFFER[0] */
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, GPU_VB_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, (uint32_t)sizeof(tri_vb));
    rb_emit(&rb, 32u);
    for (uint32_t vb = 1u; vb < 32u; ++vb)
        rb_emit_zeros(&rb, 0x0a010u + vb * 4u, 4u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a090u, 4u)); /* VFD_FETCH_INSTR[0..1] */
    rb_emit(&rb, 0x88200000u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0x88200200u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt4(0x0a0d0u, 2u)); /* VFD_DEST_CNTL[0..1] */
    rb_emit(&rb, 0x0000000fu);
    rb_emit(&rb, 0x0000004fu);

    /* 4. VPC & PC (incl. PC_VS_CNTL=8 matching VPC_VS_CNTL stride=8!). */
    rb_emit(&rb, fg_pm4_pkt4(0x09101u, 1u)); rb_emit(&rb, 0x00ffff00u); /* VPC_VS_CLIP_CULL_CNTL */
    rb_emit(&rb, fg_pm4_pkt4(0x09104u, 1u)); rb_emit(&rb, 0x00ffffffu); /* VPC_VS_SIV_CNTL */
    rb_emit_zeros(&rb, 0x09107u, 2u);                                    /* VPC_RAST_STREAM_CNTL, VPC_RAST_CNTL */
    rb_emit_zeros(&rb, 0x09200u, 16u);                                   /* VPC_VARYING_INTERP/PS_REPL[0..7] */
    rb_emit_zeros(&rb, 0x09210u, 2u);
    rb_emit(&rb, fg_pm4_pkt4(0x09212u, 4u));                             /* VPC_VARYING_LM_TRANSFER_CNTL[0..3] */
    rb_emit(&rb, 0xfffffff0u);
    rb_emit(&rb, 0xffffffffu);
    rb_emit(&rb, 0xffffffffu);
    rb_emit(&rb, 0xffffffffu);
    rb_emit_zeros(&rb, 0x09236u, 1u);
    rb_emit_zeros(&rb, 0x09300u, 1u);
    rb_emit(&rb, fg_pm4_pkt4(0x09301u, 7u));                             /* VPC_VS/GS/DS/PS/SO/SO_OVR/PS_RAST */
    rb_emit(&rb, 0x00ff0408u); /* VPC_VS_CNTL (stride=8, posloc=4) */
    rb_emit(&rb, 0u);          /* VPC_GS_CNTL */
    rb_emit(&rb, 0u);          /* VPC_DS_CNTL */
    rb_emit(&rb, 0xff01ff04u); /* VPC_PS_CNTL (numnonpos=4, varying=1) */
    rb_emit(&rb, 0u);          /* VPC_SO_CNTL */
    rb_emit(&rb, 0u);          /* VPC_SO_OVERRIDE */
    rb_emit(&rb, 0u);          /* VPC_PS_RAST_CNTL */
    rb_emit(&rb, fg_pm4_pkt4(0x09311u, 1u)); rb_emit(&rb, 0x00ffff00u); /* VPC_VS_CLIP_CULL_CNTL_V2 */
    rb_emit(&rb, fg_pm4_pkt4(0x09314u, 1u)); rb_emit(&rb, 0x00ffffffu); /* VPC_VS_SIV_CNTL_V2 */
    rb_emit_zeros(&rb, 0x09806u, 1u); /* PC_PS_CNTL */
    rb_emit_zeros(&rb, 0x09808u, 1u); /* PC_DGEN_SO_CNTL */
    rb_emit_zeros(&rb, 0x0980au, 1u);
    rb_emit_zeros(&rb, 0x09980u, 2u); /* 0x09980, PC_DGEN_RAST_CNTL */
    rb_emit(&rb, fg_pm4_pkt4(0x09b00u, 5u)); /* PC_CNTL, PC_VS_CNTL=8, PC_GS/HS/DS_CNTL */
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0x00000008u); /* PC_VS_CNTL: STRIDE_IN_VPC = 8! */
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit_zeros(&rb, 0x09b06u, 2u); /* PC_PRIMITIVE_CNTL_6, PC_STEREO_RENDERING_CNTL */

    /* GRAS (Viewport 720x1600, Scissor, Rasterizer). */
    rb_emit_zeros(&rb, 0x08000u, 2u); /* GRAS_CL_CNTL, GRAS_CL_VS_CLIP_CULL_DISTANCE */
    rb_emit(&rb, fg_pm4_pkt4(0x08005u, 2u)); /* INTERP_CNTL, GUARDBAND_CLIP_ADJ */
    rb_emit(&rb, 0x00000001u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt4(0x08010u, 6u)); /* GRAS_CL_VIEWPORT[0] */
    rb_emit(&rb, 0x43b40000u); /* xscale = 360.0f */
    rb_emit(&rb, 0x43b40000u); /* xoff   = 360.0f */
    rb_emit(&rb, 0x44480000u); /* yscale = 800.0f */
    rb_emit(&rb, 0x44480000u); /* yoff   = 800.0f */
    rb_emit(&rb, 0x00000000u); /* zscale = 0.0f */
    rb_emit(&rb, 0x3f800000u); /* zoff   = 1.0f */
    rb_emit(&rb, fg_pm4_pkt4(0x08070u, 2u)); /* GRAS_CL_VIEWPORT_ZCLAMP[0] */
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, 0x3f800000u);
    rb_emit_zeros(&rb, 0x08090u, 1u); /* GRAS_SU_CNTL (no culling) */
    rb_emit_zeros(&rb, 0x08099u, 1u);
    rb_emit_zeros(&rb, 0x0809bu, 1u);
    rb_emit(&rb, fg_pm4_pkt4(0x080a0u, 4u)); /* SC_CNTL, BIN_CNTL, RAS_MSAA, DEST_MSAA (MSAA_DISABLE=4) */
    rb_emit(&rb, 0x00000002u);
    rb_emit(&rb, 0x00c00000u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0x00000004u); /* GRAS_SC_DEST_MSAA_CNTL: MSAA_DISABLE */
    rb_emit_zeros(&rb, 0x080afu, 1u);
    rb_emit(&rb, fg_pm4_pkt4(0x080b0u, 2u)); /* GRAS_SC_SCREEN_SCISSOR[0] */
    rb_emit(&rb, 0u);
    rb_emit(&rb, ((GPU_H - 1u) << 16) | (GPU_W - 1u));
    rb_emit(&rb, fg_pm4_pkt4(0x080d0u, 2u)); /* GRAS_SC_VIEWPORT_SCISSOR[0] */
    rb_emit(&rb, 0u);
    rb_emit(&rb, ((GPU_H - 1u) << 16) | (GPU_W - 1u));
    rb_emit(&rb, fg_pm4_pkt4(0x080f0u, 2u)); /* GRAS_SC_WINDOW_SCISSOR */
    rb_emit(&rb, 0u);
    rb_emit(&rb, ((GPU_H - 1u) << 16) | (GPU_W - 1u));
    rb_emit(&rb, fg_pm4_pkt4(0x08110u, 1u)); rb_emit(&rb, 0x00000002u); /* GRAS_MODE_CNTL */

    /* RB + MRT0 (720x1600 BGRA8888 @ GPU_SURF_A_PA). */
    rb_emit(&rb, fg_pm4_pkt4(0x08800u, 4u)); /* RB_CNTL, RENDER_CNTL (0x10), RAS_MSAA, DEST_MSAA (4) */
    rb_emit(&rb, 0x00c00000u);
    rb_emit(&rb, 0x00000010u); /* RB_RENDER_CNTL: CCUSINGLECACHELINESIZE=2 << 3 */
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0x00000004u); /* RB_DEST_MSAA_CNTL: MSAA_DISABLE */
    rb_emit(&rb, fg_pm4_pkt4(0x08809u, 9u)); /* INTERP..RB_MODE_CNTL (0x08809..0x08811) */
    rb_emit(&rb, 0x00000401u); /* RB_INTERP_CNTL */
    rb_emit(&rb, 0u);          /* RB_PS_INPUT_CNTL */
    rb_emit(&rb, 0u);          /* RB_PS_OUTPUT_CNTL */
    rb_emit(&rb, 0x00000001u); /* RB_PS_MRT_CNTL */
    rb_emit(&rb, 0x0000000fu); /* RB_PS_OUTPUT_MASK */
    rb_emit(&rb, 0u);          /* RB_DITHER_CNTL */
    rb_emit(&rb, 0u);          /* RB_SRGB_CNTL */
    rb_emit(&rb, 0u);          /* RB_PS_SAMPLEFREQ_CNTL */
    rb_emit(&rb, 0x00000010u); /* RB_MODE_CNTL */
    rb_emit_zeros(&rb, 0x08818u, 7u);
    rb_emit(&rb, fg_pm4_pkt4(0x08864u, 2u)); /* RB_ALPHA_TEST_CNTL, RB_BLEND_CNTL */
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0xffff0000u);
    rb_emit_zeros(&rb, 0x08870u, 2u); /* DEPTH_PLANE_CNTL, DEPTH_CNTL */
    rb_emit_zeros(&rb, 0x08890u, 1u); /* RB_WINDOW_OFFSET */
    rb_emit_zeros(&rb, 0x08898u, 1u); /* RB_LRZ_CNTL */
    rb_emit_zeros(&rb, 0x088f0u, 1u);
    rb_emit(&rb, fg_pm4_pkt4(0x08820u, 8u)); /* RB_MRT[0] */
    rb_emit(&rb, 0x00000780u); /* CONTROL: COMPONENT_ENABLE=0xf << 7 */
    rb_emit(&rb, 0u);          /* BLEND_CONTROL */
    rb_emit(&rb, 0x00002030u); /* BUF_INFO: FMT6_8_8_8_8_UNORM=0x30 | WXYZ=1<<13 */
    rb_emit(&rb, (GPU_W * 4u) >> 6);          /* PITCH = 0x2d */
    rb_emit(&rb, (GPU_PIXELS * 4u) >> 6);     /* ARRAY_PITCH = 0x11940 */
    rb_emit(&rb, GPU_SURF_A_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);          /* BASE_GMEM */

    /* Draw 3-vertex triangle + CCU color flush + cache flush. */
    rb_emit(&rb, fg_pm4_pkt7(CP_DRAW_INDX_OFFSET, 3u));
    rb_emit(&rb, 0x00000084u); /* DI_PT_TRILIST=4 | DI_SRC_SEL_AUTO_INDEX=2<<6 */
    rb_emit(&rb, 1u);          /* instances */
    rb_emit(&rb, 3u);          /* vertices */
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x1du);       /* PC_CCU_FLUSH_COLOR_TS */
    rb_emit(&rb, GPU_CCU_TS5_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 5u);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x04u);       /* CACHE_FLUSH_TS */
    rb_emit(&rb, GPU_TS5_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 5u);

    uint64_t d0 = gpu_ticks();
    rb_kick(&rb);
    if (!rb_wait_mem32(GPU_TS5_PA, 5u, 200000u) || !rb_wait_idle(&rb, 100000u)) {
        err = 0x0802u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        logx("gpu: 3d_int0      ", gpu_r32(0x00201u));
        logx("gpu: 3d_rp/wp     ", ((uint64_t)gpu_r32(A6XX_CP_RB_RPTR) << 16) | (rb.wptr & 0xffffu));
        log_smmu_fault_if_any(logx);
        goto fail;
    }
    uint64_t d1 = gpu_ticks();
    ho->gpu_3d_us = (uint32_t)(((d1 - d0) * 1000000ull) / hz);
    ho->gpu_rptr_wptr = (gpu_r32(A6XX_CP_RB_RPTR) << 16) | (rb.wptr & 0xffffu);

    /* Stage 3C: Verify rendered BGRA8888 (0xAARRGGBB) pixels in Surf A. */
    volatile uint32_t *s3 = (volatile uint32_t *)(uintptr_t)GPU_SURF_A_PA;
    uint32_t px_bg  = s3[10u * GPU_W + 10u];
    uint32_t px_c   = s3[1000u * GPU_W + 360u]; /* exact centroid (360, 1000): w=(1/3,1/3,1/3) */
    uint32_t px_800 = s3[800u * GPU_W + 360u];  /* midpoint (360, 800): w=(1/2,1/4,1/4) */
    uint32_t px_r   = s3[260u * GPU_W + 360u];  /* near top vertex (360, 200): Red */
    uint32_t px_g   = s3[1340u * GPU_W + 120u]; /* near BL vertex (90, 1400): Green */
    uint32_t px_b   = s3[1340u * GPU_W + 600u]; /* near BR vertex (630, 1400): Blue */

    ho->gpu_3d_px_c = px_c;
    ho->gpu_3d_px_r = px_r;
    ho->gpu_3d_px_g = px_g;
    ho->gpu_3d_px_b = px_b;
    logx("gpu: 3d_us/bg     ", ((uint64_t)ho->gpu_3d_us << 32) | px_bg);
    logx("gpu: 3d_c/m800    ", ((uint64_t)px_c << 32) | px_800);
    logx("gpu: 3d_r/g       ", ((uint64_t)px_r << 32) | px_g);
    logx("gpu: 3d_b         ", px_b);

    /* Stage 3D: Blit rendered 3D RGB triangle directly onto live MDSS FB 0x5c000000! */
    rb_emit(&rb, fg_pm4_pkt7(CP_SET_MARKER, 1u));
    rb_emit(&rb, 12u); /* RM6_BLIT2DSCALE */
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7u));
    rb_emit(&rb, 0x00f03000u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_W - 1u) << 8); /* GRAS_A2D_SRC_XMAX (s16.8) */
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_H - 1u) << 8); /* GRAS_A2D_SRC_YMAX (s16.8) */
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, ((GPU_H - 1u) << 16) | (GPU_W - 1u));
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2u));
    rb_emit(&rb, 0x00f03000u);
    rb_emit(&rb, 0x00000000u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1u));
    rb_emit(&rb, 0x0000f180u);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4u));
    rb_emit(&rb, 0x00000430u);
    rb_emit(&rb, GPU_FB_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, (GPU_W * 4u) >> 6);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_TPL1_A2D_SRC_TEXTURE_INFO, 5u));
    rb_emit(&rb, 0x00500430u);
    rb_emit(&rb, (GPU_H << 15) | GPU_W);
    rb_emit(&rb, GPU_SURF_A_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, ((GPU_W * 4u) >> 6) << 9);
    rb_emit(&rb, fg_pm4_pkt4(A6XX_TPL1_A2D_SRC_FLAG_BASE, 3u));
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 0u);
    rb_emit(&rb, fg_pm4_pkt7(CP_BLIT, 1u));
    rb_emit(&rb, 3u);
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x1du);
    rb_emit(&rb, GPU_CCU_TS6_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 6u);
    rb_emit(&rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0u));
    rb_emit(&rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4u));
    rb_emit(&rb, 0x04u);
    rb_emit(&rb, GPU_TS6_PA);
    rb_emit(&rb, 0u);
    rb_emit(&rb, 6u);
    rb_kick(&rb);
    (void)rb_wait_mem32(GPU_TS6_PA, 6u, 200000u);
    (void)rb_wait_idle(&rb, 100000u);
    ho->gpu_rptr_wptr = (gpu_r32(A6XX_CP_RB_RPTR) << 16) | (rb.wptr & 0xffffu);

    uint32_t c_r = (px_c >> 16) & 0xffu, c_g = (px_c >> 8) & 0xffu, c_b = px_c & 0xffu, c_a = px_c >> 24;
    uint32_t r_r = (px_r >> 16) & 0xffu, r_g = (px_r >> 8) & 0xffu, r_b = px_r & 0xffu;
    uint32_t g_r = (px_g >> 16) & 0xffu, g_g = (px_g >> 8) & 0xffu, g_b = px_g & 0xffu;
    uint32_t b_r = (px_b >> 16) & 0xffu, b_g = (px_b >> 8) & 0xffu, b_b = px_b & 0xffu;

    int tri_ok = (px_bg == FG_GPU_3D_BG_COLOR)
              && (c_a == 0xffu && c_r >= 0x35u && c_r <= 0x75u && c_g >= 0x35u && c_g <= 0x75u && c_b >= 0x35u && c_b <= 0x75u)
              && (r_r > 180u && r_g < 60u && r_b < 60u)
              && (g_g > 180u && g_r < 60u && g_b < 60u)
              && (b_b > 180u && b_r < 60u && b_g < 60u);
    if (!tri_ok) {
        err = 0x0803u;
        detail = px_c;
        goto fail;
    }

#ifdef FOGONA_TURNIP_QUALIFY
    if (!turnip_check(&rb, 0, logx) || !turnip_check(&rb, 1, logx)) {
        log_smmu_fault_if_any(logx);
        ho->gpu_sqe_ok = 0;
        err = 0x0901u;
        detail = gpu_r32(A6XX_RBBM_STATUS);
        goto fail;
    }
    ho->gpu_rptr_wptr = (gpu_r32(A6XX_CP_RB_RPTR) << 16) | (rb.wptr & 0xffffu);
#endif
#ifdef FOGONA_VULKAN
    /* Keep the four immutable programs and compact initializer images.
     * A client switch never copies another client's writable data. */
    extern const uint32_t vk_neon[], vk_neon_end[], vk_prism[], vk_prism_end[], vk_moon[], vk_moon_end[], vk_sunset[], vk_sunset_end[];
    const uint32_t *begin[] = { vk_neon, vk_prism, vk_moon, vk_sunset };
    const uint32_t *end[] = { vk_neon_end, vk_prism_end, vk_moon_end, vk_sunset_end };
    const uint32_t lengths[] = { 24744u, 23880u, 30672u, 24088u };
    err = 0x0902u;
    for (unsigned i = 0; i < 4; i++) {
        if ((uintptr_t)end[i] - (uintptr_t)begin[i] != lengths[i]) goto fail;
        mem_zero_words(0xf1100000u + i * 0x20000u, 0x20000u);
        const uint32_t seed = 0xf3160000u + i * 0x20000u;
        mem_zero_words(seed, 0x20000u);
        for (const uint32_t *p = begin[i]; (uintptr_t)p < (uintptr_t)end[i]; p += 2) {
            uint32_t addr;
            if (p[0] & 3u) goto fail;
            if (p[0] - 0xf1100000u < 0x20000u)
                addr = p[0] + i * 0x20000u;
            else if (p[0] - 0xf2c00000u < 0xc000u)
                addr = seed + (p[0] - 0xf2c00000u);
            else if (p[0] - 0xf2ca0000u < 0xc000u)
                addr = seed + 0x10000u + (p[0] - 0xf2ca0000u);
            else goto fail; /* The rest of the client image must start zero. */
            w32(addr, p[1]);
            if (r32(addr) != p[1]) goto fail;
        }
    }
    __asm__ volatile("dsb sy" ::: "memory");
    mem_zero_words(FG_GPU_HANDOFF_PA + 256u, 44u);
    logx("vk: games ready  ", 4);
#endif
    ho->gpu_3d_ok = 1u;
    ho->gpu_err = 0u;
    ho->gpu_detail = 0u;
    __asm__ volatile("dsb sy" ::: "memory");
    ho->magic = FG_GPU_HANDOFF_MAGIC;
    __asm__ volatile("dsb sy" ::: "memory");

    logx("gpu: stage1_3_ok  ", 1);
    return;

fail:
    ho->gpu_err = err;
    ho->gpu_detail = detail;
    __asm__ volatile("dsb sy" ::: "memory");
    ho->magic = FG_GPU_HANDOFF_MAGIC;
    __asm__ volatile("dsb sy" ::: "memory");
    logx("gpu: FAILED err   ", err);
    logx("gpu: FAILED det   ", detail);
}
