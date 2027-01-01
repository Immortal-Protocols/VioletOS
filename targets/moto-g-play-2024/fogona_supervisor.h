#pragma once
#include "reset_trace.h"
#include "gpu_handoff.h"
#include "usb_schedule.h"
#include "cpu_rest.h"
#include "usb_access.h"
#include "dma_windows.h"
#include "smmu_route.h"
#ifdef FOGONA_WLAN_LOADER
#include "wlan/memory.h"
#ifdef FOGONA_WLAN_LOADER
#include "wlan/qmi_cellular.h"
#endif
#endif
/* Moto G Play 2024 (fogona / Qualcomm SM6225) board wiring and live EL0 DWC3 USB
 * diagnostics for the VioletOS AArch64 supervisor.
 *
 * Included by system/supervisor/supervisor.c only when -DVIOLET_FOGONA is defined.
 * All physical addresses are consumed in strictly ascending order within each seL4
 * device-untyped range:
 *   Low MMIO  [0x00000000, 0x0f200000): TLMM GPIO80, QUPv3 SPI0, DWC3, QSCRATCH, IMEM
 *   Mid       [0x0f400000, 0xc0000000): MDSS Display FB (0x5c000000),
 *                                       Open Runtime pool piece 1 (0x80000000 512M),
 *                                       pstore log (0xaf000000)
 *   High DRAM [0xc4000000, 0xf4000000): open apps' sockets (0xc4000000..0xc4a42fff),
 *                                       virtual devices + catalogs (0xc5000000..0xc58fffff),
 *                                       WLAN/ADSP/FastRPC windows (0xc5c01000..0xc77fffff),
 *                                       Open Runtime pool piece 2 (0xc8000000 128M),
 *                                       /apps initfs + surfaces (0xd0000000..0xd6ffffff),
 *                                       Open Runtime pool pieces 3 & 0 (0xd8000000 128M, 0xe0000000 256M),
 *                                       (a Vulkan image: pieces 2 & 3 are 0xc8000000 64M and 0xcc000000 32M,
 *                                       and the GPU's mesh lease 0xce000000 32M and 0xd8000000 128M)
 *                                       Camera frames + DMA (0xf0000000..0xf0ffffff),
 *                                       Fingerprint TA + SHM (0xf2000000..0xf2bfffff)
 *   Bank C Hi [0x100000000, 0x140000000): Open Runtime pool pieces 4 & 5 (2 x 512M).
 */

#ifndef VIOLET_FOGONA_TIMEOUT_SEC
#define VIOLET_FOGONA_TIMEOUT_SEC 0
#endif

enum {
  FG_PA_TLMM_GPIO80 = 0x00550000u,
  FG_PA_BT_SW_CTRL  = 0x00d57000u,
  FG_PA_TSENS_SROT  = 0x04410000u,
  FG_PA_TSENS_TM    = 0x04411000u,
  FG_PA_QUP_SPI0    = 0x04a80000u,
  FG_PA_DWC3_C000   = 0x04e0c000u,
  FG_PA_DWC3_D000   = 0x04e0d000u,
  FG_PA_QSCRATCH    = 0x04ef8000u,
  FG_PA_IMEM        = 0x0c125000u,
  FG_PA_MDSS_SMMU_CB3 = 0x0c643000u,
  FG_PA_SMMU_GR0    = 0x0c600000u, /* apps_smmu global registers, read-only: every stream's route */
  FG_PA_SMMU_CB0    = 0x0c640000u, /* apps_smmu context bank 0; banks 0..2 and 4..47 mapped read-only */
  FG_PA_OSM_LITTLE  = 0x0f521000u,
  FG_PA_OSM_BIG     = 0x0f523000u,
  FG_PA_FB          = 0x5c000000u,
  FG_PA_FB1         = 0x5c600000u,
  FG_PA_LOG         = 0xaf000000u,
  FG_PA_NET         = 0xc4000000u,
  FG_PA_BT_DIAG     = 0xc4042000u,
  FG_PA_TOUCH_MBOX  = 0xc5006000u,
  FG_PA_ROOT_KEY    = 0xc5013000u,
  FG_PA_OPEN_LOG    = 0xc5220000u,
  FG_PA_APPS        = 0xd0000000u,
  FG_PA_CAMERA      = 0xf0000000u,
  FG_PA_FP_TA       = 0xf2000000u,
  FG_PA_FP_SHM      = 0xf2400000u,
  FG_PA_GPU_HANDOFF = FG_GPU_HANDOFF_PA,

  /* Supervisor-private VAs (clear of 0x00100000..0x0c100000). */
  FG_VA_DWC3_C000   = 0x0e000000u,
  FG_VA_DWC3_D000   = 0x0e001000u,
  FG_VA_QSCRATCH    = 0x0e002000u,
  FG_VA_IMEM        = 0x0e003000u,
  FG_VA_DMA_EVT     = 0x0e004000u,
  FG_VA_DMA_EP0     = 0x0e005000u,
  FG_VA_USB_GCC     = 0x0e006000u,
  FG_VA_PHY_RESET   = 0x0e008000u,
  FG_VA_PHY_BUS     = 0x0e009000u,
  FG_VA_PHY_REF     = 0x0e00a000u,
  FG_VA_USB_PHY     = 0x0e00b000u,
  FG_VA_FP_STATUS   = 0x0e00e000u,
  FG_VA_FP_CMD      = 0x0e00f000u,
  FG_VA_OPEN_LOG    = 0x0e010000u,
  FG_VA_BT_DIAG     = 0x0e012000u,
  FG_VA_TOUCH_MBOX  = 0x0e011000u,
  FG_VA_LOG         = 0x0e020000u,
  FG_VA_OSM_LITTLE  = 0x0e070000u,
  FG_VA_OSM_BIG     = 0x0e071000u,
  FG_VA_TSENS_SROT  = 0x0e072000u,
  FG_VA_TSENS_TM    = 0x0e073000u,
  FG_VA_INSTALL     = 0x0e100000u, /* 17 pages: install control + 64 KiB data */
  FG_VA_GPU_HANDOFF  = 0x0e074000u,
  FG_VA_MDSS_MDP_TOP = 0x0e075000u,
  FG_VA_MDSS_CTL0    = 0x0e076000u,
  FG_VA_MDSS_VIG0    = 0x0e077000u,
  FG_VA_MDSS_HW_RO   = 0x0e078000u,
  FG_VA_MDSS_INTF1_RO = 0x0e079000u,
  FG_VA_MDSS_SMMU_CB3_RO = 0x0e07a000u,
  FG_VA_DISPLAY_STATUS = 0x0e07b000u,
  FG_VA_TOUCH_RING   = 0x0e07c000u,
  FG_VA_TLMM_GPIO80  = 0x0e07d000u,
  FG_VA_MDSS_DMA0_RO = 0x0e07e000u,
  FG_VA_SMMU_GR0_RO  = 0x0e07f000u,
  /* apps_smmu context banks read-only, bank n at FG_VA_SMMU_CB_RO + n pages
   * (0..2 and 4..47; CB3 is FG_VA_MDSS_SMMU_CB3_RO): the streams' fault
   * registers (fg_report_dma, fg_report_ipa_smmu). */
  FG_VA_SMMU_CB_RO   = 0x0e0c0000u,
  FG_VA_FB1_TOP      = 0x0e200000u,
  FG_VA_FB_TOP       = 0x0e800000u,
  FG_DISPLAY_MDSS_VA = 0x09830000u,
  FG_OPEN_INTF_VA    = 0x09804000u,
};

#ifndef FOGONA_WLAN_LOADER
static seL4_CPtr fg_modem_toc;
#endif
static seL4_CPtr fg_fb_first;
static unsigned fg_fb_count, fg_fb_step;
static volatile unsigned fg_fb_top_mapped;

static void fg_bar(unsigned slot, unsigned color) {
  if (!fg_fb_top_mapped || slot >= 16u) return;
  volatile unsigned *px = (volatile unsigned *)FG_VA_FB_TOP;
  for (unsigned y = 16u; y < 22u; y++)
    for (unsigned x = 16u + slot * 40u; x < 16u + slot * 40u + 28u; x++)
      px[y * 720u + x] = color;
  __asm__ volatile("dsb sy" ::: "memory");
}

static struct device_page fg_low_devices[] = {
    /* Power SE1 (GPIO 4/5 charger I2C) & SE2 (GPIO 6/7 fuel gauge + speaker amps). */
    {POWER, 0x00504000u, 0x09017000u, 0},
    {POWER, 0x00505000u, 0x09018000u, 0},
    {POWER, 0x00506000u, 0x09010000u, 0},
    {POWER, 0x00507000u, 0x09011000u, 0},
    {CAMERA, 0x00541000u, 0x09000000u, 0}, /* GPIO 65: camera_ldo_50m_dvdd */
    {CAMERA, 0x00544000u, 0x0901b000u, 0}, /* GPIO 68: camera_ldo_8m_avdd (front) */
    {TOUCH, FG_PA_TLMM_GPIO80,        0x09003000u, 0},
#ifdef FOGONA_FP_SERVICE
    {FINGERPRINT, 0x00553000u,        0x09000000u, 0}, /* GPIO 83: FP IRQ */
    {FINGERPRINT, 0x00968000u,        0x09001000u, 0}, /* GPIO 104: FP RST */
    {FINGERPRINT, 0x0096c000u,        0x09002000u, 0}, /* GPIO 108: FP LDO_EN */
#endif
    {CAMERA, 0x00d12000u, 0x09001000u, 0}, /* GPIO 18: CAM_RESET0 */
    {CAMERA, 0x00d13000u, 0x0901c000u, 0}, /* GPIO 19: CAM_RESET1 (front) */
    {CAMERA, 0x00d14000u, 0x09002000u, 0}, /* GPIO 20: CAMIF_MCLK0 */
    {CAMERA, 0x00d15000u, 0x0901d000u, 0}, /* GPIO 21: CAMIF_MCLK1 (front) */
    {CAMERA, 0x00d16000u, 0x09003000u, 0}, /* GPIO 22: CCI_I2C_DATA0 */
    {CAMERA, 0x00d17000u, 0x09004000u, 0}, /* GPIO 23: CCI_I2C_CLK0 */
    {CAMERA, 0x00d19000u, 0x09005000u, 0}, /* GPIO 25: camera_ldo_iovdd */
    {CAMERA, 0x00d1a000u, 0x0900e000u, 0}, /* GPIO 26: camera_ldo_50m_afvdd */
    {CAMERA, 0x00d1d000u, 0x0901e000u, 0}, /* GPIO 29: CCI_I2C_DATA1 (front) */
    {CAMERA, 0x00d1e000u, 0x0901f000u, 0}, /* GPIO 30: CCI_I2C_CLK1 (front) */
    {CAMERA, 0x00d24000u, 0x09006000u, 0}, /* GPIO 36: camera_ldo_50m_avdd */
#ifdef FOGONA_WLAN_LOADER
    {RADIO, FG_PA_BT_SW_CTRL, FG_RADIO_BT_SW_CTRL_VA, 0}, /* GPIO 87: the Bluetooth chip's SW_CTRL, read-only */
#endif
    {CAMERA, 0x01409000u, 0x09007000u, 0}, /* GCC GPLL9 */
    {CAMERA, 0x01417000u, 0x0900d000u, 0}, /* GCC_CAMERA_AHB_CLK (0x17008) */
    /* SPMI v5 observer, EE0. PON (SID 0, peripheral 8) is APID 0x8e. */
    {POWER, 0x0141f000u, 0x09012000u, 0},
    {CAMERA, 0x01451000u, 0x09008000u, 0}, /* GCC MCLK0 + MCLK1 */
    {CAMERA, 0x01452000u, 0x09009000u, 0}, /* GCC TFE0 / CSID0 / CPHY0..2 */
    {CAMERA, 0x01456000u, 0x0900a000u, 0}, /* GCC CCI0 */
    {CAMERA, 0x01458000u, 0x0900b000u, 0}, /* GCC CAMSS GDSC + AHB + AXI */
    {CAMERA, 0x01459000u, 0x0900c000u, 0}, /* GCC CSI0..2PHYTIMER */
    {POWER, 0x01479000u, 0x09013000u, 0},
    /* SPMI arbiter v5 "core" (stock dt reg 0x1c40000+0x1100): its version, its
     * APID count and the APID-to-PPID table at +0x900. Power searches it for
     * PM6125 GPIO9 before the motor's first write (services/power/motor.rs);
     * mapped read-only (below). */
    {POWER, 0x01c40000u,             0x0901c000u, 0},
    /* PM6125 GPIO9 (PPID 0x0c8) is APID 0x2f (the stock bootloader's SPMI
     * channel table; Power checks the live table): its write channel,
     * 0x01e00000 + 0x10000 * 0x2f, the vibrator's LDO, written only once
     * verified (services/power/motor.rs). */
    {POWER, 0x020f0000u,             0x0901b000u, 0},
    {POWER, 0x026e0000u,             0x09001000u, 0}, /* PON write channel */
    /* PM6125 GPIO1 (PPID 0x0c0) is APID 0x95: its write channel, 0x01e00000 +
     * 0x10000 * 0x95, the front camera's DVDD enable (camera_ldo_8m_dvdd).
     * Power switches it for Camera (protocol.rs CAMERA_DVDD) once the live
     * table gives GPIO1 APID 0x95 alone (services/power/motor.rs DVDD_PIN).
     * Until 9 December Camera had APID 0x94's channel here, which is PPID
     * 0x062, not GPIO1. */
    {POWER, 0x02750000u,             0x0901e000u, 0},
    /* SPMI observer, EE0, APIDs 0x20..0x3f (0x03e00000 + 0x80 n): GPIO9's
     * reads (APID 0x2f at +0x780). An observer channel only reads the PMIC,
     * but a read is begun by writing its command register. */
    {POWER, 0x03e01000u,             0x0901d000u, 0},
    {POWER, 0x03e04000u,             0x09000000u, 0},
    {POWER, 0x0440b000u,             0x09016000u, 0}, /* PS_HOLD */
    {STORAGE, 0x04804000u,           0x0a004000u, 0}, /* UFSHCI */
    {TOUCH, FG_PA_QUP_SPI0,           0x09008000u, 0},
    {TOUCH, FG_PA_QUP_SPI0 + 0x1000u, 0x09009000u, 0},
    {TOUCH, FG_PA_QUP_SPI0 + 0x2000u, 0x0900a000u, 0},
    {TOUCH, FG_PA_QUP_SPI0 + 0x3000u, 0x0900b000u, 0},
    {POWER, 0x04a84000u, 0x09019000u, 0}, /* GENI SE1: battery charger I2C */
    {POWER, 0x04a88000u, 0x09014000u, 0}, /* GENI SE2: fuel gauge + speaker amps */
#ifdef FOGONA_WLAN_LOADER
    {RADIO, 0x04a8c000u, FG_RADIO_BT_UART_VA, 0}, /* GENI SE3: the Bluetooth controller's UART */
#endif
    {CAMERA, 0x05c1b000u, 0x09010000u, 0}, /* CCI0 */
    {CAMERA, 0x05c52000u, 0x09012000u, 0}, /* CSIPHY0 page 0 */
    {CAMERA, 0x05c53000u, 0x09013000u, 0}, /* CSIPHY0 page 1 */
    {CAMERA, 0x05c56000u, 0x09020000u, 0}, /* CSIPHY2 page 0 (front) */
    {CAMERA, 0x05c57000u, 0x09021000u, 0}, /* CSIPHY2 page 1 (front) */
    {CAMERA, 0x05c6e000u, 0x09014000u, 0}, /* TFE_CSID0 */
    {CAMERA, 0x05c6f000u, 0x09015000u, 0}, /* TFE0 core + RDI0 */
    {CAMERA, 0x05c70000u, 0x09016000u, 0}, /* TFE0 Bus WM (0x2300 = RDI0) */
    {CAMERA, 0x05c71000u, 0x09017000u, 0}, /* TFE0 page 3 */
    {CAMERA, 0x05c72000u, 0x09018000u, 0}, /* TFE0 page 4 */
    {CAMERA, 0x05cb3000u, 0x09019000u, 0}, /* PPI0 bridge (CSIPHY0 -> TFE_CSID0) */
};

#ifdef FOGONA_GPU
/* Adreno 610 MMIO (A610 core + GMU wrapper + kgsl-smmu CB0), strictly ascending
 * between FG_PA_QSCRATCH (0x04ef8000) and CAMERA CCI0 (0x05c1b000). */
static struct device_page fg_gpu_low_devices[] = {
    {GPU, 0x05900000u, GPU_MMIO_VA + 0x00000u, 0, 16},
    {GPU, 0x05910000u, GPU_MMIO_VA + 0x10000u, 0, 16},
    {GPU, 0x05920000u, GPU_MMIO_VA + 0x20000u, 0, 16},
    {GPU, 0x05930000u, GPU_MMIO_VA + 0x30000u, 0, 16},
    {GPU, 0x0597e000u, GPU_MMIO_VA + 0x7e000u, 0},
    {GPU, 0x0598e000u, GPU_MMIO_VA + 0x8e000u, 0},
#ifdef FOGONA_GPU_GOVERNOR
    /* The GPU's clock controller, for the GPU service's governor only. It is
     * mapped in no other component, and supplies are not in it. */
    {GPU, 0x05990000u, GPU_MMIO_VA + 0x90000u, 0},
    {GPU, 0x05991000u, GPU_MMIO_VA + 0x91000u, 0},
#endif
    {GPU, 0x059a8000u, GPU_MMIO_VA + 0xa8000u, 0},
};
#endif

/* Virtual RAM-backed device pages (mirroring QEMU's devices[], mapped as Normal Cacheable
 * except the two UFS DMA pages). */
static struct device_page fg_ram_devices[] = {
    /* Open apps' sockets (runtime/open/net.rs, fogona_wide_sockets: 256 KiB
       receive rings), NET_EXTENT bytes of clean DRAM below the scratch region,
       which the loader zeroes (FG_PA_NET). Lowest addresses first: in 2 MiB /
       64 KiB frames except beside the Bluetooth pages (+0x40000, +0x41000;
       +0x42000 is Radio's own) and in the tail (tools/test_net_layout.py). */
    {OPEN_RT, 0xc4000000u, 0x09400000u, 0, 16},
    {OPEN_RT, 0xc4010000u, 0x09410000u, 0, 16},
    {OPEN_RT, 0xc4020000u, 0x09420000u, 0, 16},
    {OPEN_RT, 0xc4030000u, 0x09430000u, 0, 16},
    {OPEN_RT, 0xc4040000u, 0x09440000u, 0},
    {OPEN_RT, 0xc4041000u, 0x09441000u, 0},
    {RADIO,   FG_PA_BT_DIAG, 0x0b042000u, 0}, /* Radio's Bluetooth counts (bt.rs), shown over USB */
    {OPEN_RT, 0xc4043000u, 0x09443000u, 0},
    {OPEN_RT, 0xc4044000u, 0x09444000u, 0},
    {OPEN_RT, 0xc4045000u, 0x09445000u, 0},
    {OPEN_RT, 0xc4046000u, 0x09446000u, 0},
    {OPEN_RT, 0xc4047000u, 0x09447000u, 0},
    {OPEN_RT, 0xc4048000u, 0x09448000u, 0},
    {OPEN_RT, 0xc4049000u, 0x09449000u, 0},
    {OPEN_RT, 0xc404a000u, 0x0944a000u, 0},
    {OPEN_RT, 0xc404b000u, 0x0944b000u, 0},
    {OPEN_RT, 0xc404c000u, 0x0944c000u, 0},
    {OPEN_RT, 0xc404d000u, 0x0944d000u, 0},
    {OPEN_RT, 0xc404e000u, 0x0944e000u, 0},
    {OPEN_RT, 0xc404f000u, 0x0944f000u, 0},
    {OPEN_RT, 0xc4050000u, 0x09450000u, 0, 16},
    {OPEN_RT, 0xc4060000u, 0x09460000u, 0, 16},
    {OPEN_RT, 0xc4070000u, 0x09470000u, 0, 16},
    {OPEN_RT, 0xc4080000u, 0x09480000u, 0, 16},
    {OPEN_RT, 0xc4090000u, 0x09490000u, 0, 16},
    {OPEN_RT, 0xc40a0000u, 0x094a0000u, 0, 16},
    {OPEN_RT, 0xc40b0000u, 0x094b0000u, 0, 16},
    {OPEN_RT, 0xc40c0000u, 0x094c0000u, 0, 16},
    {OPEN_RT, 0xc40d0000u, 0x094d0000u, 0, 16},
    {OPEN_RT, 0xc40e0000u, 0x094e0000u, 0, 16},
    {OPEN_RT, 0xc40f0000u, 0x094f0000u, 0, 16},
    {OPEN_RT, 0xc4100000u, 0x09500000u, 0, 16},
    {OPEN_RT, 0xc4110000u, 0x09510000u, 0, 16},
    {OPEN_RT, 0xc4120000u, 0x09520000u, 0, 16},
    {OPEN_RT, 0xc4130000u, 0x09530000u, 0, 16},
    {OPEN_RT, 0xc4140000u, 0x09540000u, 0, 16},
    {OPEN_RT, 0xc4150000u, 0x09550000u, 0, 16},
    {OPEN_RT, 0xc4160000u, 0x09560000u, 0, 16},
    {OPEN_RT, 0xc4170000u, 0x09570000u, 0, 16},
    {OPEN_RT, 0xc4180000u, 0x09580000u, 0, 16},
    {OPEN_RT, 0xc4190000u, 0x09590000u, 0, 16},
    {OPEN_RT, 0xc41a0000u, 0x095a0000u, 0, 16},
    {OPEN_RT, 0xc41b0000u, 0x095b0000u, 0, 16},
    {OPEN_RT, 0xc41c0000u, 0x095c0000u, 0, 16},
    {OPEN_RT, 0xc41d0000u, 0x095d0000u, 0, 16},
    {OPEN_RT, 0xc41e0000u, 0x095e0000u, 0, 16},
    {OPEN_RT, 0xc41f0000u, 0x095f0000u, 0, 16},
    {OPEN_RT, 0xc4200000u, 0x09600000u, 0, 21},
    {OPEN_RT, 0xc4400000u, 0x09800000u, 0, 21},
    {OPEN_RT, 0xc4600000u, 0x09a00000u, 0, 21},
    {OPEN_RT, 0xc4800000u, 0x09c00000u, 0, 21},
    {OPEN_RT, 0xc4a00000u, 0x09e00000u, 0, 16},
    {OPEN_RT, 0xc4a10000u, 0x09e10000u, 0, 16},
    {OPEN_RT, 0xc4a20000u, 0x09e20000u, 0, 16},
    {OPEN_RT, 0xc4a30000u, 0x09e30000u, 0, 16},
    {OPEN_RT, 0xc4a40000u, 0x09e40000u, 0},
    {OPEN_RT, 0xc4a41000u, 0x09e41000u, 0},
    {OPEN_RT, 0xc4a42000u, 0x09e42000u, 0},
    {0,       0xc5005000u, 0x0a003000u, 0},
    {TOUCH,   FG_PA_TOUCH_MBOX, 0x09006000u, 0}, /* Touch inject/debug mailbox */
    {STORAGE, 0xc5008000u, 0x0a008000u, 0}, /* UFS transfer and command descriptors */
    {STORAGE, 0xc5009000u, 0x0a009000u, 0}, /* UFS 4 KiB native block */
    {TOUCH,   0xc5010000u, 0x09005000u, 0},
    {STORAGE, FG_PA_ROOT_KEY, 0x0b004000u, 0},   /* The root key every G Play shared (RO): only mount.rs `settle` uses it */
    {STORAGE, 0xc5100000u, 0x0a010000u, 0, 16},  /* UFS runs: 64 KiB, cached (ufs.rs RUN, `civac`) */
    {STORAGE, 0xc5200000u, 0x0b000000u, 0},
    {0,       0xc5203000u, 0x0b003000u, 0},
    {AUDIO,   0xc5204000u, 0x09000000u, 0}, {AUDIO, 0xc5205000u, 0x09001000u, 0},
    {AUDIO,   0xc5206000u, 0x09002000u, 0}, {AUDIO, 0xc5207000u, 0x09003000u, 0},
    {AUDIO,   0xc5208000u, 0x09004000u, 0}, {AUDIO, 0xc5209000u, 0x09005000u, 0},
    {AUDIO,   0xc520a000u, 0x09006000u, 0}, {AUDIO, 0xc520b000u, 0x09007000u, 0},
    {AUDIO,   0xc520c000u, 0x09008000u, 0},
    {AUDIO,   0xc520d000u, 0x09009000u, 0}, {AUDIO, 0xc520e000u, 0x0900a000u, 0},
#ifdef FOGONA_DAILY_AUDIO
    {AUDIO,   0xc5210000u, 0x09010000u, 0, 16},
#endif
    {OPEN_RT, FG_PA_OPEN_LOG, 0x09000000u, 0},   /* Open Runtime log ring */
#ifdef FOGONA_DAILY_AUDIO
    {AUDIO, 0xc5221000u, 0x09030000u, 0},
#endif
};

/* --- EL0 DWC3 USB Diagnostics (1209:0001) ---------------------------------- */
struct fg_dwc3_trb { unsigned bpl, bph, status, ctrl; };

static volatile unsigned fg_usb_ready, fg_log_mapped, fg_open_log_mapped, fg_touch_mbox_mapped, fg_bt_diag_mapped;
static volatile unsigned fg_osm_mapped, fg_tsens_mapped, fg_gpu_mapped;
static volatile unsigned fg_fb1_top_mapped, fg_mdss_root_mapped, fg_mdss_ro_mapped, fg_mdss_cb3_mapped, fg_disp_status_mapped;
static volatile unsigned fg_touch_gpio80_mapped, fg_touch_ring_mapped;
static volatile seL4_CPtr fg_touch_inject_note;
static volatile const unsigned *fg_disp_status;
static seL4_CPtr fg_mdss_caps[8], fg_mdss_pcc_cap, fg_mdss_cb3_cap;
static unsigned fg_mdss_boot_layer0;
static const unsigned fg_mdss_pas[8] = {
    0x05e00000u, 0x05e01000u, 0x05e02000u, 0x05e05000u,
    0x05e25000u, 0x05e45000u, 0x05e6b000u, 0x05e94000u,
};
static volatile unsigned fg_therm_little, fg_therm_big;
static unsigned fg_osm_lut_little, fg_osm_lut_big;
static unsigned long long fg_therm_last_tick;
static volatile unsigned fg_wire_stage, fg_tk_ticks, fg_started_mask;
#if FG_USB_TEST_IMAGE
/* Test images only: `gpu-fault 12 MASK` has the supervisor wire the system
 * anew although nothing failed, and leave the services in MASK unstarted.
 * From then on the reset trace's idle words say what the supervisor and
 * Radio were last doing: the installed system prints them after a hang. */
enum { FG_TEST_REWIRE = 12, FG_TEST_REWIRE_NOW = 1u << 31 };
static volatile unsigned fg_test_rewire, fg_test_note;
static bool fg_test_skips(unsigned id) {
  unsigned bit = id == RADIO ? 1u : id == GPU ? 2u : id == AUDIO ? 4u : id == FINGERPRINT ? 8u : id == CAMERA ? 16u : 0;
  return generation > 1 && fg_test_rewire & bit;
}
#endif
#ifdef FOGONA_WLAN_LOADER
static volatile struct FgWlanHandoff *fg_wlan_status;
#endif
/* The AP watchdog, armed by the loader: RESET at word 1, ENABLE at 2. */
#include "trial_watchdog.h"
static volatile unsigned *fg_wdt;
static struct trial_watchdog fg_trial;
#if VIOLET_FOGONA_TIMEOUT_SEC > 0
static unsigned long long fg_trial_pet;
#endif
static seL4_CPtr fg_usb_thread, fg_usb_notify;
/* IPC buffers for the USB worker (offset 0) and the timekeeper, which may both
 * restart the phone: the kernel takes a secure-monitor call of eight message
 * registers only from a thread that has one. Nobody maps the page. */
static seL4_CPtr fg_reset_ipc;
enum { FG_TK_IPC = 1u << seL4_IPCBufferSizeBits };
static volatile unsigned fg_resetting;
static volatile unsigned fg_usb_polls;
static volatile unsigned long long fg_usb_event; /* when the controller last had one (usb_schedule.h) */
static unsigned long long fg_usb_woken;
static struct fg_trace fg_previous;
static volatile struct fg_trace *const fg_trace =
    (volatile struct fg_trace *)(FG_VA_LOG + FG_TRACE_OFFSET);
static volatile struct fg_reset_note *const fg_pending =
    (volatile struct fg_reset_note *)(FG_VA_LOG + FG_NOTE_OFFSET);
static void fg_note_fault(unsigned kind) {
  if (fg_log_mapped && kind) fg_note_store(fg_pending, fg_trace->epoch, kind);
}
#ifdef FOGONA_USB_HOST
static unsigned fg_scratch[4];
static char fg_usb_stack[16384] __attribute__((aligned(16)));
#else
static char fg_usb_stack[4096] __attribute__((aligned(16)));
#endif
static unsigned long fg_pa_evt, fg_pa_ep0;
static volatile unsigned *fg_evt_buf;
static volatile struct fg_dwc3_trb *fg_ep0_trbs;
static volatile unsigned char *fg_setup_buf, *fg_ep0_data_buf;
static unsigned fg_evt_pos, fg_ep0_state, fg_ep0_tx_len, fg_ep0_asked;
static unsigned long long fg_ep0_busy_since;
static volatile unsigned fg_usb_ep0_err, fg_usb_erratic, fg_usb_reinit_count;
enum fg_usb_phase {
  FG_USB_UNSTARTED, FG_USB_HALTING, FG_USB_CORE_RESET, FG_USB_ENDPOINTS,
  FG_USB_RUNNING, FG_USB_POWER, FG_USB_CLOCKS, FG_USB_PHY,
};
static unsigned fg_reset_error;
static volatile unsigned fg_mark_attempts, fg_mark_result, fg_wdt_on;
static volatile unsigned *fg_power_sample;
static volatile const unsigned *fg_accel_sample;
static volatile const unsigned *fg_fp_status;
static volatile unsigned *fg_fp_cmd;
static unsigned fg_fp_usb_seq;
static unsigned fg_usb_configured;
static volatile unsigned fg_reset_mode; /* 1 = normal reboot, 2 = bootloader */
/* The install window (fogona_open_memory): its data pages' addresses for
 * endpoint 0's DMA, and the request a control write's data stage is for. */
static unsigned long fg_install_pa[16];
static seL4_CPtr fg_usb_install_frames; /* 16 frames of FG_DMA_USB_INSTALL_PA */
static volatile unsigned fg_install_mapped;
static unsigned fg_out_req, fg_out_len, fg_out_at;
/* Clean and invalidate [a, end) to memory around DMA: the Open Runtime reads
 * the same pages through its own mapping. */
static void fg_dcache_flush(unsigned long a, unsigned long end) {
  for (a &= ~63ul; a < end; a += 64) __asm__ volatile("dc civac, %0" ::"r"(a) : "memory");
  __asm__ volatile("dsb sy" ::: "memory");
}

static inline unsigned fg_rd32(unsigned long a) {
  unsigned v = *(volatile unsigned *)a;
  __asm__ volatile("dsb sy" ::: "memory");
  return v;
}
static inline void fg_wr32(unsigned long a, unsigned v) {
  __asm__ volatile("dsb sy" ::: "memory");
  *(volatile unsigned *)a = v;
  __asm__ volatile("dsb sy" ::: "memory");
}

#define FG_R_GCTL          (FG_VA_DWC3_C000 + 0x110ul)
#define FG_R_GUSB2PHYCFG   (FG_VA_DWC3_C000 + 0x200ul)
#define FG_R_GUSB3PIPECTL  (FG_VA_DWC3_C000 + 0x2c0ul)
#define FG_R_GEVNTADRLO    (FG_VA_DWC3_C000 + 0x400ul)
#define FG_R_GEVNTADRHI    (FG_VA_DWC3_C000 + 0x404ul)
#define FG_R_GEVNTSIZ      (FG_VA_DWC3_C000 + 0x408ul)
#define FG_R_GEVNTCOUNT    (FG_VA_DWC3_C000 + 0x40cul)
#define FG_R_DCFG          (FG_VA_DWC3_C000 + 0x700ul)
#define FG_R_DCTL          (FG_VA_DWC3_C000 + 0x704ul)
#define FG_R_DEVTEN        (FG_VA_DWC3_C000 + 0x708ul)
#define FG_R_DSTS          (FG_VA_DWC3_C000 + 0x70cul)
#define FG_R_DALEPENA      (FG_VA_DWC3_C000 + 0x720ul)
#define FG_R_DEPCMDPAR2(n) (FG_VA_DWC3_C000 + 0x800ul + (unsigned long)(n) * 0x10ul)
#define FG_R_DEPCMDPAR1(n) (FG_VA_DWC3_C000 + 0x804ul + (unsigned long)(n) * 0x10ul)
#define FG_R_DEPCMDPAR0(n) (FG_VA_DWC3_C000 + 0x808ul + (unsigned long)(n) * 0x10ul)
#define FG_R_DEPCMD(n)     (FG_VA_DWC3_C000 + 0x80cul + (unsigned long)(n) * 0x10ul)
#define FG_DEPCMD_FAILED  ((0xfu << 12) | (1u << 10))
#define FG_R_QSCRATCH_HS   (FG_VA_QSCRATCH  + 0x810ul)
#define FG_R_QSCRATCH_SS   (FG_VA_QSCRATCH  + 0x830ul)

static unsigned fg_depcmd(unsigned ep, unsigned cmd, unsigned p0, unsigned p1, unsigned p2) {
  fg_wr32(FG_R_DEPCMDPAR2(ep), p2);
  fg_wr32(FG_R_DEPCMDPAR1(ep), p1);
  fg_wr32(FG_R_DEPCMDPAR0(ep), p0);
  fg_wr32(FG_R_DEPCMD(ep), cmd | (1u << 10));
  unsigned result;
  for (unsigned i = 0; i < 200000u; i++) {
    result = fg_rd32(FG_R_DEPCMD(ep));
    if (!(result & (1u << 10))) break;
  }
  // Keep the first failure: EP, command, then the raw command status/busy bits.
  unsigned status = result & FG_DEPCMD_FAILED;
  if (status && !fg_trace->usb_cmd_error) {
    fg_trace->usb_cmd_error = (ep << 24) | ((cmd & 0xfu) << 16) | status;
    __asm__ volatile("dsb sy" ::: "memory");
  }
  return result;
}
static void fg_usb_delay_us(unsigned us);
static void fg_ep0_cfg(unsigned mps, unsigned action) {
  unsigned p0 = (mps << 3) | (action << 30);
  fg_depcmd(0, 1, p0, (0u << 25) | (1u << 8) | (1u << 10), 0);
  fg_depcmd(1, 1, p0, (1u << 25) | (1u << 8) | (1u << 10), 0);
}
#include "usb_ep0.h"
static void fg_ep0_trb(unsigned ep, unsigned long buf_pa, unsigned len, unsigned type) {
  volatile struct fg_dwc3_trb *t = &fg_ep0_trbs[ep];
  t->bpl = (unsigned)buf_pa;
  t->bph = (unsigned)(buf_pa >> 32);
  t->status = len & 0xffffffu;
  t->ctrl = (type << 4) | (1u << 11) | (1u << 10) | (1u << 1) | 1u;
  __asm__ volatile("dsb sy" ::: "memory");
  unsigned long trb_pa = fg_pa_ep0 + (unsigned long)ep * sizeof(struct fg_dwc3_trb);
  fg_ep0_start(ep, (unsigned)(trb_pa >> 32), (unsigned)trb_pa);
}
static void fg_ep0_arm_setup(void) {
  fg_ep0_state = 0;
  fg_ep0_busy_since = 0;
  fg_ep0_trb(0, fg_pa_ep0 + 128, 8, 2);
}
static void fg_ep0_stall_and_restart(void) {
  fg_ep0_end(1);
  fg_ep0_end(0);
  fg_depcmd(0, 4, 0, 0, 0);
  fg_ep0_arm_setup();
}

/* EP1 OUT (DWC3 physical endpoint 2), bulk: one transfer of up to 64 KiB into
 * the install window, as sixteen chained TRBs (one per window page: the pages
 * are not contiguous) at the end of the EP0 DMA page. A short packet ends it. */
enum { FG_BULK_EP = 2, FG_BULK_TRBS = 0xf00 };
_Static_assert(256u + 720u * 3u <= FG_BULK_TRBS,
               "full screenshot row must fit before the EP0 bulk TRBs");
static unsigned fg_bulk_ready, fg_bulk_active, fg_bulk_rsc, fg_commit_waiting;
/* Set by the supervisor: its health check passed for this whole generation's
 * first period (supervisor.c `settled`); it is stopping (fogona_on_stop). */
static volatile unsigned fg_healthy, fg_stopping;
/* What Display says a computer may do now (usb_access.h), read for each
 * request and again after what was copied for it. */
static unsigned fg_usb_word(void) {
  __asm__ volatile("dsb sy" ::: "memory");
  if (fg_stopping || !fg_disp_status_mapped || !fg_disp_status) return 0;
  unsigned word = __atomic_load_n((const unsigned *)&fg_disp_status[FG_USB_WORD], __ATOMIC_ACQUIRE);
  __asm__ volatile("dsb sy" ::: "memory");
  return word;
}
static bool fg_usb_allows(unsigned bmReq, unsigned bReq, unsigned wVal, unsigned word) {
  return fg_usb_may(bmReq, bReq, wVal, word, FG_USB_TEST_IMAGE) == FG_USB_YES;
}
/* The one writer of the Touch mailbox. A touch, and the end of one, is counted
 * before it is there to act on (trusted_ui.rs `cable_touched`). */
static void fg_usb_finger(unsigned sample) {
  if (!fg_touch_mbox_mapped) return;
  unsigned *mailbox = (unsigned *)FG_VA_TOUCH_MBOX;
  if (fg_install_mapped && fg_usb_touched(__atomic_load_n(mailbox, __ATOMIC_ACQUIRE), sample, FG_USB_TEST_IMAGE))
    __atomic_add_fetch((unsigned *)FG_VA_INSTALL + FG_USB_TOUCHES, 1u, __ATOMIC_SEQ_CST);
  __atomic_store_n(mailbox, sample, __ATOMIC_RELEASE);
  seL4_CPtr note = fg_touch_inject_note;
  if (note) seL4_Signal(note);
}
/* The key held from the cable goes up when the cable or the leave to hold it
 * goes: held for good, it would hide the real one (power.rs). */
static void fg_usb_lift_key(unsigned word) {
#if FG_USB_TEST_IMAGE
  if (!fg_install_mapped || fg_usb_allows(0x40, 0x53, 0, word)) return;
  unsigned *key = (unsigned *)FG_VA_INSTALL + FG_USB_KEY;
  if (__atomic_load_n(key, __ATOMIC_RELAXED)) __atomic_store_n(key, 0u, __ATOMIC_SEQ_CST);
#else
  (void)word;
#endif
}
static void fg_bulk_end(void) {
  if (fg_bulk_active && fg_bulk_rsc)
    fg_depcmd(FG_BULK_EP, 8 | (1u << 11) | (fg_bulk_rsc << 16), 0, 0, 0);
  fg_bulk_active = 0;
  fg_bulk_rsc = 0;
}
static void fg_bulk_config(void) {
  fg_bulk_end();
  fg_bulk_ready = 0;
  /* Transfer resources from 2 up (EP0's are 0 and 1), then the endpoint:
   * bulk, 512-byte packets, completion and in-progress events. */
  fg_depcmd(0, 9 | (2u << 16), 0, 0, 0);
  unsigned r = fg_depcmd(FG_BULK_EP, 1, (2u << 1) | (512u << 3), (1u << 8) | (1u << 9) | ((unsigned)FG_BULK_EP << 25), 0);
  if (r & FG_DEPCMD_FAILED) return;
  r = fg_depcmd(FG_BULK_EP, 2, 1, 0, 0);
  if (r & FG_DEPCMD_FAILED) return;
  fg_wr32(FG_R_DALEPENA, fg_rd32(FG_R_DALEPENA) | (1u << FG_BULK_EP));
  fg_bulk_ready = 1;
}
static bool fg_bulk_arm(void) {
  if (!fg_bulk_ready || !fg_install_mapped) return false;
  fg_bulk_end();
  fg_dcache_flush(FG_VA_INSTALL + PAGE, FG_VA_INSTALL + 17u * PAGE);
  volatile struct fg_dwc3_trb *t = (volatile struct fg_dwc3_trb *)(FG_VA_DMA_EP0 + FG_BULK_TRBS);
  for (unsigned i = 0; i < 16u; i++) {
    t[i].bpl = (unsigned)fg_install_pa[i];
    t[i].bph = (unsigned)(fg_install_pa[i] >> 32);
    t[i].status = PAGE;
    /* Normal TRB, HWO, interrupt on short packet; chained but the last, which
     * is last-of-transfer and interrupts on completion. */
    t[i].ctrl = (1u << 4) | (1u << 10) | 1u | (i < 15u ? 1u << 2 : (1u << 1) | (1u << 11));
  }
  __asm__ volatile("dsb sy" ::: "memory");
  unsigned long pa = fg_pa_ep0 + FG_BULK_TRBS;
  unsigned r = fg_depcmd(FG_BULK_EP, 6, (unsigned)(pa >> 32), (unsigned)pa, 0);
  if (r & FG_DEPCMD_FAILED) return false;
  fg_bulk_rsc = (r >> 16) & 0x7fu;
  fg_bulk_active = 1;
  return true;
}

static unsigned fg_append_ascii(unsigned char *dst, unsigned pos, unsigned cap,
                                const char *k, const volatile void *raw, unsigned max_len,
                                int dash_if_empty) {
  const volatile unsigned char *src = (const volatile unsigned char *)raw;
  if (!src[0] && !dash_if_empty) return pos;
  pos = fg_append_str(dst, pos, cap, k);
  if (!src[0]) {
    if (pos < cap) dst[pos++] = '-';
  } else {
    for (unsigned j = 0; j < max_len && pos < cap; ++j) {
      unsigned char c = src[j];
      if (!c) break;
      dst[pos++] = (c >= 0x20u && c < 0x7fu) ? c : '.';
    }
  }
  if (pos < cap) dst[pos++] = '\n';
  return pos;
}
static unsigned fg_append_u64(unsigned char *dst, unsigned pos, unsigned cap, unsigned long v) {
  char tmp[24];
  unsigned n = 0;
  do {
    tmp[n++] = (char)('0' + (v % 10ul));
    v /= 10ul;
  } while (v && n < sizeof(tmp));
  while (n > 0u && pos < cap) dst[pos++] = (unsigned char)tmp[--n];
  return pos;
}
static unsigned fg_append_i32(unsigned char *dst, unsigned pos, unsigned cap, int v) {
  unsigned long mag = v < 0 ? (0ul - (unsigned long)(long)v) : (unsigned long)(long)v;
  if (v < 0 && pos < cap) dst[pos++] = '-';
  return fg_append_u64(dst, pos, cap, mag);
}
static unsigned fg_append_tenths(unsigned char *dst, unsigned pos, unsigned cap, int tenths) {
  unsigned long mag = tenths < 0 ? (0ul - (unsigned long)(long)tenths) : (unsigned long)(long)tenths;
  if (tenths < 0 && pos < cap) dst[pos++] = '-';
  pos = fg_append_u64(dst, pos, cap, mag / 10ul);
  if (pos < cap) dst[pos++] = '.';
  if (pos < cap) dst[pos++] = (unsigned char)('0' + (mag % 10ul));
  return pos;
}

/* The kernel has no console (KernelPrinting=OFF), so the supervisor continues
 * the loader's text in the RAM console itself. Called while wiring and then
 * by the timekeeper alone. */
static void fg_log_putc(char c) {
  if (!fg_log_mapped) return;
  fg_ring_putc((volatile unsigned *)FG_VA_LOG, (unsigned char)c);
}
static void fg_log_puts(const char *s) {
  while (*s) fg_log_putc(*s++);
}

static void fg_log_hex(unsigned v) {
  static const char hex[] = "0123456789abcdef";
  fg_log_puts("0x");
  unsigned started = 0;
  for (int sh = 28; sh >= 0; sh -= 4) {
    unsigned d = (v >> sh) & 0xfu;
    if (d || started || sh == 0) {
      fg_log_putc(hex[d]);
      started = 1;
    }
  }
}

static void fg_log_osm(const char *tag, unsigned idx, unsigned vote, unsigned mhz) {
  fg_log_puts("osm: ");
  fg_log_puts(tag);
  fg_log_puts(" idx=");  fg_log_hex(idx);
  fg_log_puts(" vote="); fg_log_hex(vote);
  fg_log_puts(" mhz=");  fg_log_hex(mhz);
  fg_log_putc('\n');
}

static unsigned fg_osm_lut_len(unsigned long base) {
  unsigned prev_l = 0u, lut_len = 0u;
  for (unsigned i = 0; i < 12u; i++) {
    unsigned l = fg_rd32(base + 0x110ul + 0x20ul * i) & 0xffu;
    if (!l || (i > 0u && l == prev_l)) break;
    prev_l = l;
    lut_len++;
  }
  return lut_len;
}

static unsigned fg_osm_read(unsigned long base, unsigned *opp_out) {
  unsigned en = fg_rd32(base + 0x000ul) & 1u;
  unsigned idx = fg_rd32(base + 0x920ul) & 0xffu;
  unsigned vote = fg_rd32(base + 0x704ul);
  unsigned cur_l = 0u, prev_l = 0u;
  for (unsigned i = 0; i < 12u; i++) {
    unsigned l = fg_rd32(base + 0x110ul + 0x20ul * i) & 0xffu;
    if (!l || (i > 0u && l == prev_l)) break;
    if (i == idx) cur_l = l;
    prev_l = l;
  }
  if (!cur_l && idx < 12u)
    cur_l = fg_rd32(base + 0x110ul + 0x20ul * idx) & 0xffu;
  if (opp_out) *opp_out = (en << 24) | ((idx & 0xffu) << 16) | (vote & 0xffffu);
  return en ? (cur_l * 192u) / 10u : 0u;
}

static unsigned fogona_osm_set_opp(unsigned long base, unsigned target_idx, unsigned *opp_out) {
  unsigned en = fg_rd32(base + 0x000ul) & 1u;
  if (!en) {
    if (opp_out) *opp_out = 0u;
    return 0u;
  }
  unsigned lut_len = fg_osm_lut_len(base);
  if (!lut_len) {
    if (opp_out) *opp_out = 0u;
    return 0u;
  }
  if (target_idx >= lut_len) target_idx = lut_len - 1u;
  fg_wr32(base + 0x920ul, target_idx);
  return fg_osm_read(base, opp_out);
}

static bool fg_tsens_read_mc(unsigned sensor, int *out_mc) {
  for (unsigned tries = 0; tries < 16u; tries++) {
    unsigned v = fg_rd32(FG_VA_TSENS_TM + 0xa0ul + 4ul * sensor);
    if (v & (1u << 21)) {
      /* LAST_TEMP is bits 11:0, signed, in tenths of a degree. */
      int raw = (int)(v & 0xfffu);
      if (raw & 0x800) raw -= 0x1000;
      *out_mc = raw * 100;
      return true;
    }
  }
  return false;
}

static bool fg_tsens_big_max_mc(int *out_mc) {
  int big_max = -273000;
  bool big_ok = false;
  for (unsigned s = 6u; s <= 9u; s++) {
    int mc = 0;
    if (fg_tsens_read_mc(s, &mc)) {
      if (!big_ok || mc > big_max) big_max = mc;
      big_ok = true;
    }
  }
  if (big_ok && out_mc) *out_mc = big_max;
  return big_ok;
}


#if defined(FOGONA_GPU_RATE_DIAG) || defined(FOGONA_GPU_GOVERNOR)
/* Developer-only GPU sensor15, fresh read per status request. No sensor writes.
 * Status fields use existing hex kv convention; mc is signed32 two's complement. */
struct fg_gpu_thermal_sample { unsigned valid,raw,reads; int mc; };
static struct fg_gpu_thermal_sample fg_gpu_thermal_sample_now(void) {
  struct fg_gpu_thermal_sample s = {0};
  if (!fg_tsens_mapped) return s;
  for (unsigned n=0;n<16u;n++) {
    s.raw=fg_rd32(FG_VA_TSENS_TM + 0xdcul); s.reads++;
    if (s.raw & (1u<<21)) {
      int raw=(int)(s.raw & 0xfffu); if (raw & 0x800) raw-=0x1000;
      s.mc=raw*100; s.valid=1; break;
    }
  }
  return s;
}
#endif


/* Of Power's page (telemetry.rs). */
#define FG_POWER_SAMPLES 17u
#define FG_POWER_MAH 19u
#define FG_POWER_ON_BATTERY 20u
#define FG_POWER_ON_BATTERY_LEFT 21u
#ifdef FOGONA_GPU_GOVERNOR
#ifndef FOGONA_VULKAN
#error The GPU governor is in the Vulkan build
#endif
#include "gpu_ceiling.h"
/* The ceiling's page: read-only in the GPU service, and here. */
#define FG_GC_GPU_VA 0x09420000u
#define FG_GC_SUP_VA 0x0e090000u
/* The GPU service's words (gpu_governor.rs WORDS), and the speed grade the
 * loader read (loader/gpu.c). */
#define FG_GG_STATE (FG_VA_GPU_HANDOFF + 0x480u)
#define FG_GG_GRADE (FG_VA_GPU_HANDOFF + 0x4c0u)
static volatile unsigned *fg_gc_page;
static struct fg_gc fg_gc_state;
static struct fg_gv fg_gv_state;
static unsigned fg_gc_top, fg_gv_status;
static unsigned long long fg_gc_poked;
#ifdef FOGONA_WLAN_LOADER
/* wlan/gpu_votes.h: the request word, then Radio's 128-byte answer. */
struct fg_gv_answer { unsigned magic, version, size, serial, status, tries; unsigned long long frequency;
                      struct { unsigned seq, status; unsigned long long begin, end; } sent[4]; };
_Static_assert(sizeof(struct fg_gv_answer) == 128, "GPU votes answer");
static volatile unsigned *fg_gv_request(void) { return (volatile unsigned *)((unsigned long)fg_wlan_status + 2172u); }
/* All four votes acknowledged, by a Radio that is running, and unbroken since.
 * The page is zeroed whenever Radio is (re)wired, so an old answer is gone. */
static int fg_gv_acked(unsigned long long now, unsigned hz) {
  volatile const struct fg_gv_answer *p = (volatile const void *)((unsigned long)fg_wlan_status + 2176u);
  unsigned serial = p->serial;
  __atomic_thread_fence(__ATOMIC_ACQUIRE);
  int ok = procs[RADIO].running && serial && !(serial & 1u) && p->magic == 0x33565447u && p->version == 3 &&
           p->size == 128 && p->frequency == hz;
  fg_gv_status = p->status | p->tries << 8;
  ok = ok && (p->status & 7u) == 3u;
  for (unsigned n = 0; n < 4; n++) {
    unsigned long long begin = p->sent[n].begin, end = p->sent[n].end;
    ok = ok && p->sent[n].status == 1u && p->sent[n].seq == p->sent[0].seq + n && begin && end >= begin &&
         end <= now && end - begin <= hz;
  }
  __atomic_thread_fence(__ATOMIC_ACQUIRE);
  return ok && p->serial == serial;
}
#endif
/* The hottest big core, only if all four sensors say something possible: the
 * one that does not answer may be the hot one. */
static int fg_gc_cpu(int *out) {
  *out = 0;
  for (unsigned s = 6u; s <= 9u; s++) {
    int mc = 0;
    if (!fg_tsens_read_mc(s, &mc) || mc <= 0 || mc > 125000) return 0;
    if (mc > *out) *out = mc;
  }
  return 1;
}
/* Every timekeeper pass (5 ms at most). The page is renewed twice a second, or
 * at once when the supply answer changes. */
static void fg_gc_tick(void) {
  volatile unsigned *page = __atomic_load_n(&fg_gc_page, __ATOMIC_ACQUIRE);
  if (!page || !fg_gpu_mapped) return;
  unsigned long long now = vm_counter();
  unsigned hz = vm_counter_frequency();
  if (!fg_gc_top) {
    unsigned grade = fg_rd32(FG_GG_GRADE);
    fg_gc_top = 1u + (grade >> 16 == 0xfee1u ? fg_gc_grade(grade & 0xffffu) : 0u);
  }
  unsigned state = fg_rd32(FG_GG_STATE), said = fg_rd32(FG_GG_STATE + 4u), supply = 0;
#ifdef FOGONA_WLAN_LOADER
  if (fg_wlan_status) {
    struct fg_gv_in v = {.now = now, .hz = hz, .interest = (said & 1u) && fg_gc_top > 1u, .state = state,
#ifdef FOGONA_GPU_VOTE_RELEASE
                         .release = 1,
#endif
                         .acked = fg_gv_acked(now, hz)};
    supply = fg_gv_step(&fg_gv_state, &v);
    *fg_gv_request() = fg_gv_state.request;
  }
#endif
  if (gpu_timer_note && now - fg_gc_poked >= hz / 8u && fg_gc_wake(state, said)) {
    fg_gc_poked = now;
    tk_signal(gpu_timer_note);
  }
  unsigned long long last = page[7] | (unsigned long long)page[8] << 32;
  if (last && now >= last && now - last < hz / 2u && supply == page[15]) return;
  struct fg_gpu_thermal_sample s = fg_gpu_thermal_sample_now();
  int cpu_mc = 0, cpu_valid = fg_tsens_mapped && fg_gc_cpu(&cpu_mc);
  struct fg_gc_in in = {.now = now, .hz = hz, .healthy = fg_healthy, .valid = s.valid, .raw = s.raw, .mc = s.mc,
                        .cpu_valid = cpu_valid, .cpu_mc = cpu_mc, .supply = supply, .grade_top = fg_gc_top - 1u,
                        .battery_mc = fg_power_sample ? (int)fg_power_sample[2] : 0,
                        .battery_seq = fg_power_sample ? fg_power_sample[FG_POWER_SAMPLES] : 0, .period_us = 16667u,
#ifdef FOGONA_GPU_TRIP_REHEARSAL
                        .rehearse_mc = FOGONA_GPU_TRIP_REHEARSAL,
#endif
  };
  unsigned before = page[2];
  fg_gc_step(&fg_gc_state, page, &in);
  if (gpu_timer_note && page[2] != before) tk_signal(gpu_timer_note);
}
#endif

/* Power's word (cpu_rest.h): the screen is off and no wake lock is held. */
static unsigned fg_cpu_rest;
static unsigned fg_osm_target_for_level(unsigned lut_len, unsigned level) {
  return fg_osm_target(lut_len, level, fg_cpu_rest);
}

static void fg_thermal_update_domain(const char *tag, unsigned long base, unsigned lut_len,
                                     int temp_mc, volatile unsigned *level_io) {
  if (!lut_len) return;
  unsigned prev = *level_io;
  unsigned lvl = prev;
  if (temp_mc >= 95000) {
    lvl = 2u;
  } else if (temp_mc >= 85000) {
    if (lvl < 1u) lvl = 1u;
  } else if (temp_mc <= 75000) {
    lvl = 0u;
  } else if (lvl == 2u && temp_mc <= 80000) {
    lvl = 1u;
  }
  unsigned want = fg_osm_target_for_level(lut_len, lvl);
  unsigned cur_idx = fg_rd32(base + 0x920ul) & 0xffu;
  if (lvl != prev || cur_idx != want) {
    unsigned opp = 0;
    *level_io = lvl;
    unsigned mhz = fogona_osm_set_opp(base, want, &opp);
    if (lvl != prev) fg_log_osm(tag, (opp >> 16) & 0xffu, opp & 0xffffu, mhz);
  }
}

static void fogona_osm_init(void) {
  fg_therm_little = 0;
  fg_therm_big = 0;
  fg_therm_last_tick = 0;
  fg_cpu_rest = 0;
  fg_osm_lut_little = fg_osm_lut_len(FG_VA_OSM_LITTLE);
  fg_osm_lut_big = fg_osm_lut_len(FG_VA_OSM_BIG);

  int little_mc = 0, big_mc = 0;
  if (fg_tsens_mapped && fg_tsens_read_mc(12u, &little_mc)) {
    if (little_mc >= 95000) fg_therm_little = 2u;
    else if (little_mc >= 85000) fg_therm_little = 1u;
  }
  if (fg_tsens_mapped && fg_tsens_big_max_mc(&big_mc)) {
    if (big_mc >= 95000) fg_therm_big = 2u;
    else if (big_mc >= 85000) fg_therm_big = 1u;
  }

  unsigned opp_l = 0, opp_b = 0;
  unsigned mhz_l = fogona_osm_set_opp(
      FG_VA_OSM_LITTLE, fg_osm_target_for_level(fg_osm_lut_little, fg_therm_little), &opp_l);
  unsigned mhz_b = fogona_osm_set_opp(
      FG_VA_OSM_BIG, fg_osm_target_for_level(fg_osm_lut_big, fg_therm_big), &opp_b);
  fg_log_osm("little_set", (opp_l >> 16) & 0xffu, opp_l & 0xffffu, mhz_l);
  fg_log_osm("big_set   ", (opp_b >> 16) & 0xffu, opp_b & 0xffffu, mhz_b);
}

static void fogona_thermal_guard(void) {
#ifdef FOGONA_GPU_GOVERNOR
  fg_gc_tick();
#endif
  if (!fg_osm_mapped || !fg_tsens_mapped) return;
  unsigned long long hz = vm_counter_frequency();
  if (!hz) hz = 19200000ull;
  unsigned long long now = vm_counter();
  unsigned rest = fg_power_sample && fg_power_sample[FG_POWER_REST] == 1u;
  if (!fg_cpu_guard_due(fg_therm_last_tick, now, hz, fg_cpu_rest, rest)) return;
  fg_therm_last_tick = now;
  fg_cpu_rest = rest;
#ifdef FOGONA_WLAN_LOADER
  if (fg_wlan_status) fg_rest_handoff(fg_wlan_status)->rest = rest; /* for Radio, which has no page of Power's */
#endif

  int big_mc = 0, little_mc = 0;
  if (fg_tsens_big_max_mc(&big_mc))
    fg_thermal_update_domain("big_therm ", FG_VA_OSM_BIG, fg_osm_lut_big, big_mc, &fg_therm_big);
  if (fg_tsens_read_mc(12u, &little_mc))
    fg_thermal_update_domain("lit_therm ", FG_VA_OSM_LITTLE, fg_osm_lut_little, little_mc, &fg_therm_little);
}

#ifdef FOGONA_WLAN_LOADER
static unsigned fg_wifi_health(unsigned char *dst, unsigned cap) {
    if (!fg_wlan_status) return 0;
    unsigned p = 0;
    p = fg_append_kv(dst, p, cap, "wifi_stage ", fg_wlan_status->stage);
    p = fg_append_kv(dst, p, cap, "wifi_rekeys ", fg_wlan_status->wifi_rekeys);
    p = fg_append_kv(dst, p, cap, "wifi_gtk_install_seen ", fg_wifi_totals(fg_wlan_status)->gtk_install_seen);
    p = fg_append_kv(dst, p, cap, "wifi_reason ", fg_wlan_status->wifi_reason);
    p = fg_append_kv(dst, p, cap, "wifi_stop_timeouts ", fg_wlan_status->wifi_stop_failures);
    volatile const struct FgWifiTotals *totals = fg_wifi_totals(fg_wlan_status);
    union FgScanSample scan = { .word = __atomic_load_n(&totals->last_scan_sample, __ATOMIC_RELAXED) };
    p = fg_append_kv(dst, p, cap, "wifi_scan_time_valid ", scan.values.valid);
    p = fg_append_kv(dst, p, cap, "wifi_scan_results ", scan.values.result_count);
    p = fg_append_kv(dst, p, cap, "wifi_scan_ms ", scan.values.duration_ms);
    p = fg_append_kv(dst, p, cap, "wifi_scan_visit_samples ", scan.values.visits);
    p = fg_append_kv(dst, p, cap, "wifi_scan_visit_max_ms ", scan.values.max_visit_ms);
    p = fg_append_kv(dst, p, cap, "wifi_scan_ok ", totals->scan_ok);
    p = fg_append_kv(dst, p, cap, "wifi_scan_fail ", totals->scan_fail);
    p = fg_append_kv(dst, p, cap, "wifi_link_lost ", totals->link_lost);
    p = fg_append_kv(dst, p, cap, "wifi_auth_fail ", totals->auth_fail);
    p = fg_append_kv(dst, p, cap, "wifi_dhcp_ok ", totals->dhcp_ok);
    p = fg_append_kv(dst, p, cap, "wifi_dhcp_fail ", totals->dhcp_fail);
    p = fg_append_kv(dst, p, cap, "wifi_transport_lost ", totals->transport_lost);
    p = fg_append_kv(dst, p, cap, "wifi_beacons ", totals->beacons);
    p = fg_append_kv(dst, p, cap, "wifi_tx_submitted ", totals->tx_submitted);
    p = fg_append_kv(dst, p, cap, "wifi_tx_busy ", totals->tx_busy);
    p = fg_append_kv(dst, p, cap, "wifi_tx_no_ack ", totals->tx_no_ack);
    p = fg_append_kv(dst, p, cap, "wifi_rx_delivered ", totals->rx_delivered);
    p = fg_append_kv(dst, p, cap, "wifi_rx_wpa2_ccmp_confirmed ", totals->rx_wpa2_ccmp_confirmed);
    p = fg_append_kv(dst, p, cap, "wifi_rx_wpa2_unclassified ", totals->rx_wpa2_unclassified);
    p = fg_append_kv(dst, p, cap, "wifi_rx_wpa2_rejected ", totals->rx_wpa2_rejected);
    p = fg_append_kv(dst, p, cap, "wifi_rx_queue_full ", totals->rx_queue_full);
    p = fg_append_kv(dst, p, cap, "wifi_tx_slots ", totals->tx_slots);
    p = fg_append_kv(dst, p, cap, "wifi_assoc_fail ", totals->assoc_fail);
    p = fg_append_kv(dst, p, cap, "wifi_eapol_m1 ", totals->eapol_m1);
    p = fg_append_kv(dst, p, cap, "wifi_eapol_ok ", totals->eapol_ok);
    p = fg_append_kv(dst, p, cap, "wifi_eapol_fail ", totals->eapol_fail);
    p = fg_append_kv(dst, p, cap, "wifi_peer_disconnect ", totals->peer_disconnect);
    p = fg_append_kv(dst, p, cap, "wifi_kickout ", totals->kickout);
    p = fg_append_kv(dst, p, cap, "wifi_key_install_fail ", totals->key_install_fail);
    unsigned link_sample = totals->link_sample;
    p = fg_append_kv(dst, p, cap, "wifi_channel ", link_sample & 255);
    p = fg_append_kv(dst, p, cap, "wifi_signal_dbm_magnitude ", (link_sample >> 8) & 255);
    p = fg_append_kv(dst, p, cap, "wifi_keepalive_capability ", totals->keepalive_capability);
    p = fg_append_kv(dst, p, cap, "wifi_keepalive_submissions ", totals->keepalive_submissions);
    p = fg_append_kv(dst, p, cap, "wifi_keepalive_interval ", totals->keepalive_interval);
    p = fg_append_kv(dst, p, cap, "modem_state_changes ", fg_wlan_status->modem_changes);
    unsigned head = fg_wlan_status->wifi_head;
    for (unsigned n = head < 16 ? head : 16; n; --n) {
      volatile const struct FgWifiEventRecord *e = &fg_wlan_status->wifi_events[(head - n) % 16];
      p = fg_append_kv(dst, p, cap, "wifi_event_ms ", e->ms);
      p = fg_append_kv(dst, p, cap, "wifi_event_code_detail ", ((unsigned long)e->code << 32) | e->detail);
    }
    return p;
}
#endif

static unsigned fg_build_health(unsigned char *dst, unsigned cap, unsigned word) {
  struct fg_usb_health h = {
      .word = word, .healthy = fg_healthy,
      .mark_attempts = fg_mark_attempts, .mark_result = fg_mark_result,
      .watchdog_on = fg_wdt_on, .slot_trial = fg_trial.trial,
      .reboot_error = fg_reset_error, .wire_stage = fg_wire_stage, .tk_ready = tk_ready,
      .usb_phase = fg_trace->usb_phase, .usb_reset = fg_trace->usb_reset,
      .usb_connect = fg_trace->usb_connect, .usb_setup = fg_trace->usb_setup,
      .usb_cmd_error = fg_trace->usb_cmd_error,
      .usb_reinit = ((unsigned long)fg_usb_reinit_count << 16) | (fg_usb_erratic & 0xffffu),
      .started_mask = fg_started_mask, .generation = generation,
      .check_line = check_failed[0], .check_err = check_failed[1], .stop_caller = stop_caller,
      .last_fault0 = last_fault[0], .open_fault0 = open_fault[0],
      .last_fault = FG_USB_TEST_IMAGE ? last_fault : 0, .open_fault = FG_USB_TEST_IMAGE ? open_fault : 0,
  };
  if (fg_previous.magic == FG_TRACE_MAGIC) {
    h.has_previous = 1;
    h.prev_epoch = fg_previous.epoch;
    h.prev_usb = fg_previous.usb;
    h.prev_stage = fg_previous.stage;
    if (fg_previous.version == FG_TRACE_VERSION) {
      h.has_previous_usb = 1;
      h.prev_wire = fg_previous.wire_stage;
      h.prev_usb_phase = fg_previous.usb_phase;
      h.prev_usb_reset = fg_previous.usb_reset;
      h.prev_usb_connect = fg_previous.usb_connect;
      h.prev_usb_setup = fg_previous.usb_setup;
      h.prev_usb_cmd_error = fg_previous.usb_cmd_error;
    }
  }
  if (fg_power_sample) {
    h.has_battery = 1;
    h.battery_sample = fg_power_sample[0];
    h.battery_temp = fg_power_sample[2];
    h.battery_ma = fg_power_sample[3];
    h.battery_mah = fg_power_sample[FG_POWER_MAH];
    h.on_battery_s = fg_power_sample[FG_POWER_ON_BATTERY_LEFT];
  }
  int big = 0, little = 0;
  if (fg_tsens_mapped && fg_tsens_big_max_mc(&big) && fg_tsens_read_mc(12u, &little)) {
    h.has_heat = 1;
    h.tsens_big_mc = (unsigned)big;
    h.tsens_little_mc = (unsigned)little;
  }

#ifdef FOGONA_GPU_RATE_DIAG
  {
    struct fg_gpu_thermal_sample gpu_heat=fg_gpu_thermal_sample_now();
    h.tsens_gpu_valid=gpu_heat.valid;
    h.tsens_gpu_mc=(unsigned)gpu_heat.mc;
  }
#endif
  return fg_usb_health_text(dst, cap, &h);
}

#ifdef FOGONA_GPU_RATE_DIAG
#if !defined(FOGONA_VULKAN) || !defined(FOGONA_GPU_RATE_DIAG_DEV_ONLY)
#error "CP rate diagnostics require an explicitly opted-in development Vulkan build"
#endif
static bool fg_gpu_rate_snapshot(const volatile uint32_t *src, uint32_t out[12]) {
  for (unsigned attempt = 0; attempt < 4; ++attempt) {
    unsigned seq = src[0];
    if (!seq || (seq & 1u)) continue;
    __sync_synchronize();
    for (unsigned i = 0; i < 12; ++i) out[i] = src[i];
    __sync_synchronize();
    if (src[0] == seq && out[1] == 0x43505231u) return true;
  }
  for (unsigned i = 0; i < 12; ++i) out[i] = 0;
  return false;
}
#endif

/* Who asks the timekeeper to wake: each client's kicks (its bit in the badge). */
static unsigned fg_tk_kicks[TK_CLIENTS];

static volatile unsigned fg_smmu_cb_mapped, fg_smmu_gr0_mapped;

/* Device DMA routes, read from the SMMU itself (smmu_route.h):
 *   dma_ufs / dma_usb / dma_cam
 *                 route << 60 | shared << 59 | bank << 48 | entry << 40 |
 *                 FSR fault bits (FG_FSR_FAULTS: 0 is no fault)
 *                 route (enum FgSmmuRoute): 0 unmatched, 1 confined to our
 *                 table (dma_windows.h), 2 another table, 3 a bank that is
 *                 off, 4 bypass, 5 fault, 6 a bank not readable here, 7
 *                 several entries; shared: the entry also matches others
 *   dma_far_ufs.. the first faulting address, only while FSR shows a fault
 *   smmu_bypass   entries routed untranslated << 48 | unreadable << 32 |
 *                 the first of those entries' SMR: 0 means no stream can
 *                 reach memory without translation. */
static unsigned fg_smmu_gr0_read(void *ctx, unsigned off) {
  (void)ctx;
  return *(volatile unsigned *)((unsigned long)FG_VA_SMMU_GR0_RO + off);
}
static int fg_smmu_cb_read(void *ctx, unsigned bank, unsigned off, unsigned *value) {
  (void)ctx;
  unsigned long base;
  if (bank == 3u && fg_mdss_cb3_mapped) base = FG_VA_MDSS_SMMU_CB3_RO;
  else if (bank != 3u && bank <= 47u && fg_smmu_cb_mapped) base = FG_VA_SMMU_CB_RO + bank * PAGE;
  else return 0;
  *value = *(volatile unsigned *)(base + off);
  return 1;
}
static unsigned fg_report_dma(unsigned char *dst, unsigned p, unsigned cap) {
  static const struct { const char *key, *far; unsigned sid; unsigned long long l1; } streams[] = {
    {"dma_ufs      ", "dma_far_ufs  ", FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA},
    {"dma_usb      ", "dma_far_usb  ", FG_DMA_SID_USB, FG_DMA_USB_L1_PA},
    {"dma_cam      ", "dma_far_cam  ", FG_DMA_SID_CAM, FG_DMA_CAM_L1_PA},
  };
  if (!fg_smmu_gr0_mapped) return p;
  const struct FgSmmuView view = {0, fg_smmu_gr0_read, fg_smmu_cb_read};
  for (unsigned i = 0; i < sizeof(streams) / sizeof(*streams); i++) {
    struct FgStreamRoute r;
    fg_stream_route(&view, streams[i].sid, streams[i].l1, &r);
    p = fg_append_kv(dst, p, cap, streams[i].key,
                     ((unsigned long)r.route << 60) | ((unsigned long)r.shared << 59) |
                     ((unsigned long)(r.bank & 0xffu) << 48) | ((unsigned long)(r.slot & 0xffu) << 40) | r.fsr);
    if (r.fsr) p = fg_append_kv(dst, p, cap, streams[i].far, r.far);
  }
  struct FgBypassAudit a;
  fg_smmu_audit(&view, &a);
  p = fg_append_kv(dst, p, cap, "smmu_bypass  ",
                   ((unsigned long)a.bypass << 48) | ((unsigned long)a.unknown << 32) | a.first);
  return p;
}

#ifdef FOGONA_WLAN_LOADER
/* The loader's IPA SMMU record and, per stream, its bank's fault registers:
 *   ipa_smmu      banks (0x140 | 0x141 << 8 | 0x142 << 16) << 32 | status
 *                 (wlan/memory.h FgIpaSmmuStatus: 1 confined, else the IPA is off)
 *   ipa_cb_14N    bank << 56 | FSR fault bits << 32 | FSYNR0
 *   ipa_far_14N   the first faulting IOVA, only while FSR shows a fault.
 * A fault in 0x141 or 0x142 is any access at all; in 0x140, one outside IMEM
 * and the DMA window (loader/ipa_smmu.h). */
static unsigned fg_report_ipa_smmu(unsigned char *dst, unsigned p, unsigned cap) {
  static const char *const cb_keys[3] = {"ipa_cb_140   ", "ipa_cb_141   ", "ipa_cb_142   "};
  static const char *const far_keys[3] = {"ipa_far_140  ", "ipa_far_141  ", "ipa_far_142  "};
  const volatile struct FgIpaSmmuHandoff *sm =
      (const volatile struct FgIpaSmmuHandoff *)((uintptr_t)fg_wlan_status + FG_IPA_SMMU_HANDOFF_OFFSET);
  unsigned status = sm->magic == FG_IPA_SMMU_HANDOFF_MAGIC ? sm->status : FG_IPA_SMMU_NOT_RUN;
  unsigned banks = sm->magic == FG_IPA_SMMU_HANDOFF_MAGIC ? sm->banks : 0u;
  p = fg_append_kv(dst, p, cap, "ipa_smmu     ", ((unsigned long)banks << 32) | status);
  if (status != FG_IPA_SMMU_CONFINED || !fg_smmu_cb_mapped) return p;
  for (unsigned i = 0; i < 3; i++) {
    unsigned bank = (banks >> (8u * i)) & 0xffu;
    if (bank < 4u || bank > 47u) continue;
    unsigned long cb = FG_VA_SMMU_CB_RO + bank * PAGE;
    unsigned fsr = *(volatile unsigned *)(cb + 0x58u) & FG_FSR_FAULTS; /* not FORMAT (0x400) */
    unsigned fsynr0 = *(volatile unsigned *)(cb + 0x68u);
    p = fg_append_kv(dst, p, cap, cb_keys[i], ((unsigned long)bank << 56) | ((unsigned long)fsr << 32) | fsynr0);
    if (fsr) p = fg_append_kv(dst, p, cap, far_keys[i], *(volatile unsigned long *)(cb + 0x60u));
  }
  return p;
}
#endif

static unsigned fg_build_status(unsigned char *dst, unsigned cap, unsigned word) {
  unsigned p = 0;
  /* Not while the passcode pad or a question is up: taps on the glass can be
   * counted (each one draws a frame), or their places guessed, from these. */
  bool glass = fg_usb_allows(0xc0, 0x55, 0, word);
  p = fg_append_str(dst, p, cap, "=== VioletOS AArch64 (fogona) ===\n");
  if (fg_previous.magic == FG_TRACE_MAGIC) {
    p = fg_append_kv(dst, p, cap, "prev_epoch   ", fg_previous.epoch);
    p = fg_append_kv(dst, p, cap, "prev_ticks   ", fg_previous.tk);
    p = fg_append_kv(dst, p, cap, "prev_usb     ", fg_previous.usb);
    p = fg_append_kv(dst, p, cap, "prev_enter   ", fg_previous.enter);
    p = fg_append_kv(dst, p, cap, "prev_exit    ", fg_previous.exit);
    p = fg_append_kv(dst, p, cap, "prev_stage   ", fg_previous.stage);
    p = fg_append_kv(dst, p, cap, "prev_modem   ", fg_previous.modem);
    p = fg_append_kv(dst, p, cap, "prev_console ", fg_previous.console_bytes);
    if (fg_previous.version == FG_TRACE_VERSION) {
      p = fg_append_kv(dst, p, cap, "prev_wire    ", fg_previous.wire_stage);
      p = fg_append_kv(dst, p, cap, "prev_usb_phase ", fg_previous.usb_phase);
      p = fg_append_kv(dst, p, cap, "prev_usb_reset ", fg_previous.usb_reset);
      p = fg_append_kv(dst, p, cap, "prev_usb_connect ", fg_previous.usb_connect);
      p = fg_append_kv(dst, p, cap, "prev_usb_setup ", fg_previous.usb_setup);
      p = fg_append_kv(dst, p, cap, "prev_usb_cmd_error ", fg_previous.usb_cmd_error);
    }
  }
  p = fg_usb_lines(dst, p, cap, word, fg_healthy);
  p = fg_append_kv(dst, p, cap, "mark_attempts ", fg_mark_attempts);
  p = fg_append_kv(dst, p, cap, "mark_result ", fg_mark_result);
  p = fg_append_kv(dst, p, cap, "watchdog_on ", fg_wdt_on);
  p = fg_append_kv(dst, p, cap, "slot_trial ", fg_trial.trial);
  if (fg_power_sample) {
    p = fg_append_kv(dst, p, cap, "battery_sample ", fg_power_sample[0]);
    p = fg_append_kv(dst, p, cap, "battery_temp ", fg_power_sample[2]);
    p = fg_append_kv(dst, p, cap, "battery_ma   ", fg_power_sample[3]);
    p = fg_append_kv(dst, p, cap, "battery_mah  ", fg_power_sample[FG_POWER_MAH]);
    p = fg_append_kv(dst, p, cap, "on_battery_s ", fg_power_sample[FG_POWER_ON_BATTERY_LEFT]);
    p = fg_append_kv(dst, p, cap, "gauge_vendor ", fg_power_sample[4]);
    p = fg_append_kv(dst, p, cap, "charger_w0   ", fg_power_sample[5]);
    p = fg_append_kv(dst, p, cap, "charger_w1   ", fg_power_sample[6]);
    p = fg_append_kv(dst, p, cap, "charger_id   ", fg_power_sample[7]);
    p = fg_append_kv(dst, p, cap, "se1_branch   ", fg_power_sample[8]);
    p = fg_append_kv(dst, p, cap, "se1_proto    ", fg_power_sample[9]);
    p = fg_append_kv(dst, p, cap, "se1_ios      ", fg_power_sample[10]);
    p = fg_append_kv(dst, p, cap, "se1_gpio     ", fg_power_sample[11]);
    p = fg_append_kv(dst, p, cap, "se1_irq      ", fg_power_sample[12]);
    p = fg_append_kv(dst, p, cap, "typec_id     ", fg_power_sample[13]);
    p = fg_append_kv(dst, p, cap, "typec_ma     ", fg_power_sample[14]);
    p = fg_append_kv(dst, p, cap, "usb_host_cfg ", fg_power_sample[16]);
  }
  if (glass && fg_accel_sample) {
    p = fg_append_kv(dst, p, cap, "accel_state  ", fg_accel_sample[1]);
    p = fg_append_kv(dst, p, cap, "accel_id     ", fg_accel_sample[2]);
    p = fg_append_kv(dst, p, cap, "accel_seq    ", fg_accel_sample[3]);
    p = fg_append_kv(dst, p, cap, "accel_x      ", fg_accel_sample[4]);
    p = fg_append_kv(dst, p, cap, "accel_y      ", fg_accel_sample[5]);
    p = fg_append_kv(dst, p, cap, "accel_z      ", fg_accel_sample[6]);
    p = fg_append_kv(dst, p, cap, "accel_diag   ", fg_accel_sample[7]);
    static const char *const dkeys[9] = {
      "accel_d7     ", "accel_d8     ", "accel_d9     ",
      "accel_d10    ", "accel_d11    ", "accel_d12    ",
      "accel_d13    ", "accel_d14    ", "accel_d15    ",
    };
    for (unsigned i = 0; i < 7 && fg_accel_sample[8 + i]; i++)
      p = fg_append_kv(dst, p, cap, "adsp_qrtr    ", fg_accel_sample[8 + i]);
    for (unsigned i = 0; i < 9; i++)
      if (fg_accel_sample[15 + i])
        p = fg_append_kv(dst, p, cap, dkeys[i], fg_accel_sample[15 + i]);
  }
  p = fg_append_kv(dst, p, cap, "reboot_error ", fg_reset_error);
  p = fg_append_kv(dst, p, cap, "num_nodes    ", boot ? boot->numNodes : 0);
  if (fg_osm_mapped) {
    unsigned opp_l = 0, opp_b = 0;
    p = fg_append_kv(dst, p, cap, "cpu_little_mhz ", fg_osm_read(FG_VA_OSM_LITTLE, &opp_l));
    p = fg_append_kv(dst, p, cap, "cpu_little_opp ", opp_l);
    p = fg_append_kv(dst, p, cap, "cpu_big_mhz    ", fg_osm_read(FG_VA_OSM_BIG, &opp_b));
    p = fg_append_kv(dst, p, cap, "cpu_big_opp    ", opp_b);
  }

#if defined(FOGONA_GPU_RATE_DIAG) || defined(FOGONA_GPU_GOVERNOR)
  {
    struct fg_gpu_thermal_sample gpu_heat=fg_gpu_thermal_sample_now();

#ifdef FOGONA_GPU_GOVERNOR
    volatile unsigned *gc = __atomic_load_n(&fg_gc_page, __ATOMIC_ACQUIRE);
    if (gc && fg_gpu_mapped) {
      static const char *const names[] = {"gov_step ", "gov_said ", "gov_khz ", "gov_ups ", "gov_downs ", "gov_reverts ",
        "gov_moves ", "gov_failed ", "gov_ms320 ", "gov_ms600 ", "gov_mstop ", "gov_frames ", "gov_mode ", "gov_miss "};
      p=fg_append_kv(dst,p,cap,"gc_top ",gc[2]);
      p=fg_append_kv(dst,p,cap,"gc_why ",gc[3]);
      p=fg_append_kv(dst,p,cap,"gc_seq ",gc[0]);
      p=fg_append_kv(dst,p,cap,"gc_trips ",gc[14]);
      p=fg_append_kv(dst,p,cap,"gc_votes ",fg_gv_status);
      p=fg_append_kv(dst,p,cap,"gc_asked ",fg_gv_state.request);
      p=fg_append_kv(dst,p,cap,"gc_grade ",fg_rd32(FG_GG_GRADE));
      for (unsigned n = 0; n < sizeof names / sizeof *names; n++) p=fg_append_kv(dst,p,cap,names[n],fg_rd32(FG_GG_STATE+4u*n));
    }
#endif
    p=fg_append_kv(dst,p,cap,"tsens_gpu_valid ",gpu_heat.valid);
    p=fg_append_kv(dst,p,cap,"tsens_gpu_raw   ",gpu_heat.raw);
    p=fg_append_kv(dst,p,cap,"tsens_gpu_reads ",gpu_heat.reads);
    if (gpu_heat.valid) p=fg_append_kv(dst,p,cap,"tsens_gpu_mc    ",(unsigned)gpu_heat.mc);
  }
#endif
  if (fg_tsens_mapped) {
    int big_max = 0, little_mc = 0;
    if (fg_tsens_big_max_mc(&big_max))
      p = fg_append_kv(dst, p, cap, "tsens_big_mc   ", (unsigned)big_max);
    if (fg_tsens_read_mc(12u, &little_mc))
      p = fg_append_kv(dst, p, cap, "tsens_little_mc ", (unsigned)little_mc);
    p = fg_append_kv(dst, p, cap, "therm_state    ", (fg_therm_big << 8) | fg_therm_little);
    p = fg_append_kv(dst, p, cap, "cpu_rest       ", fg_cpu_rest);
  }
#ifdef FOGONA_GPU
  if (fg_gpu_mapped) {
    const volatile struct FgGpuHandoff *gh = (const volatile struct FgGpuHandoff *)FG_VA_GPU_HANDOFF;
    if (gh->magic == FG_GPU_HANDOFF_MAGIC) {
#ifdef FOGONA_VULKAN
      const volatile uint32_t *vk = (const volatile uint32_t *)(FG_VA_GPU_HANDOFF + 256u);
      p = fg_append_kv(dst, p, cap, "vk_frames    ", vk[0]);
      p = fg_append_kv(dst, p, cap, "vk_stage     ", vk[1]);
      p = fg_append_kv(dst, p, cap, "vk_pixel     ", vk[2]);
      p = fg_append_kv(dst, p, cap, "vk_fsr       ", vk[3]);
      p = fg_append_kv(dst, p, cap, "vk_fence     ", vk[4]);
      p = fg_append_kv(dst, p, cap, "vk_pipeline  ", vk[5]);
      p = fg_append_kv(dst, p, cap, "vk_asid      ", vk[6]);
      p = fg_append_kv(dst, p, cap, "vk_client    ", vk[7]);
      p = fg_append_kv(dst, p, cap, "vk_shader    ", vk[8]);
      p = fg_append_kv(dst, p, cap, "vk_refused   ", vk[9]);
      p = fg_append_kv(dst, p, cap, "vk_loads     ", vk[10]);
      /* The last recovery of the GPU (gpu_recover.rs WORDS). */
      const volatile uint32_t *vr = (const volatile uint32_t *)(FG_VA_GPU_HANDOFF + 0x600u);
      static const char *const recovery[] = {"vr_step ", "vr_tried ", "vr_done ", "vr_ticks ", "vr_status ", "vr_status3 ",
        "vr_int0 ", "vr_fsr ", "vr_far ", "vr_fsynr ", "vr_root ", "vr_rptr ", "vr_wptr ", "vr_scratch ",
        "vh_status ", "vh_status3 ", "vh_int0 ", "vh_fsr ", "vh_far ", "vh_fsynr ", "vh_root ", "vh_halts "};
      if (vr[1])
        for (unsigned j = 0; j < sizeof(recovery) / sizeof(*recovery); j++) p = fg_append_kv(dst, p, cap, recovery[j], vr[j]);
#ifdef FOGONA_GPU_RATE_DIAG
      p = fg_append_kv(dst, p, cap, "vk_cp_diag   ", 1);
      if (glass) {
        const volatile uint32_t *m = (const volatile uint32_t *)(FG_VA_GPU_HANDOFF + 0x340u);
        unsigned seq = __atomic_load_n(m, __ATOMIC_ACQUIRE);
        if (seq && !(seq & 1u)) {
          unsigned v[33];
          for (unsigned j = 0; j < 33; j++) v[j] = m[j+1];
          __atomic_thread_fence(__ATOMIC_ACQUIRE);
          if (seq == m[0]) {
            static const char *const keys[] = {
              "svc_calls ", "svc_ticks ", "svc_sleep ", "svc_waits ", "svc_irq ",
              "svc_timer ", "svc_draw ", "svc_present ", "svc_tpm ",
              "wait_fence ", "sleep_fence ", "irq_fence ", "timer_fence ",
              "wait_tlb ", "sleep_tlb ", "irq_tlb ", "timer_tlb ",
              "wait_idle ", "sleep_idle ", "irq_idle ", "timer_idle ",
              "wait_ring ", "sleep_ring ", "irq_ring ", "timer_ring ",
              "wait_halt ", "sleep_halt ", "irq_halt ", "timer_halt ",
              "wait_delay ", "sleep_delay ", "irq_delay ", "timer_delay "
            };
            for (unsigned j = 0; j < 33; j++) p = fg_append_kv(dst, p, cap, keys[j], v[j]);
          }
        }
      }
      uint32_t cp[12];
      if (glass && fg_gpu_rate_snapshot((const volatile uint32_t *)(FG_VA_GPU_HANDOFF + 0x300u), cp)) {
        p = fg_append_kv(dst, p, cap, "vk_cp_status ", cp[2]);
        p = fg_append_kv(dst, p, cap, "vk_cp_fence  ", cp[3]);
        p = fg_append_kv(dst, p, cap, "vk_cp_cycles_lo ", cp[4]);
        p = fg_append_kv(dst, p, cap, "vk_cp_cycles_hi ", cp[5]);
        p = fg_append_kv(dst, p, cap, "vk_cp_ticks  ", cp[6]);
        p = fg_append_kv(dst, p, cap, "vk_cp_tpm    ", cp[7]);
        p = fg_append_kv(dst, p, cap, "vk_cp_khz    ", cp[8]);
        p = fg_append_kv(dst, p, cap, "vk_cp_samples ", cp[9]);
        p = fg_append_kv(dst, p, cap, "vk_cp_rejects ", cp[10]);
      }
#endif
#endif
      p = fg_append_kv(dst, p, cap, "gpu_chip_id  ", gh->gpu_chip_id);
      p = fg_append_kv(dst, p, cap, "gpu_sqe_ver  ", gh->gpu_sqe_ver);
      p = fg_append_kv(dst, p, cap, "gpu_sqe_ok   ", gh->gpu_sqe_ok);
      p = fg_append_kv(dst, p, cap, "gpu_fence    ", gh->gpu_fence);
      p = fg_append_kv(dst, p, cap, "gpu_rptr_wptr ", gh->gpu_rptr_wptr);
      p = fg_append_kv(dst, p, cap, "gpu_2d_ok    ", gh->gpu_2d_ok);
      p = fg_append_kv(dst, p, cap, "gpu_fill_us  ", gh->gpu_fill_us);
      p = fg_append_kv(dst, p, cap, "gpu_blit_us  ", gh->gpu_blit_us);
      p = fg_append_kv(dst, p, cap, "gpu_cpu_fill_us ", gh->gpu_cpu_fill_us);
      p = fg_append_kv(dst, p, cap, "gpu_cpu_blit_us ", gh->gpu_cpu_blit_us);
      p = fg_append_kv(dst, p, cap, "gpu_3d_ok    ", gh->gpu_3d_ok);
      p = fg_append_kv(dst, p, cap, "gpu_3d_us    ", gh->gpu_3d_us);
      p = fg_append_kv(dst, p, cap, "gpu_3d_px_c  ", gh->gpu_3d_px_c);
      p = fg_append_kv(dst, p, cap, "gpu_3d_px_r  ", gh->gpu_3d_px_r);
      p = fg_append_kv(dst, p, cap, "gpu_3d_px_g  ", gh->gpu_3d_px_g);
      p = fg_append_kv(dst, p, cap, "gpu_3d_px_b  ", gh->gpu_3d_px_b);
      p = fg_append_kv(dst, p, cap, "gpu_err      ", gh->gpu_err);
      if (gh->gpu_err)
        p = fg_append_kv(dst, p, cap, "gpu_detail   ", gh->gpu_detail);
    }
  }
#endif
  p = fg_append_kv(dst, p, cap, "wire_stage   ", fg_wire_stage);
  p = fg_append_kv(dst, p, cap, "tk_ready     ", tk_ready);
  p = fg_append_kv(dst, p, cap, "tk_ticks     ", fg_tk_ticks);
  for (unsigned i = 0; i < TK_CLIENTS; i++) {
    if (!fg_tk_kicks[i]) continue;
    char key[] = "tk_kicks_00 "; /* timekeeper client i (system/runtime/ids) */
    key[9] = (char)('0' + i / 10u), key[10] = (char)('0' + i % 10u);
    p = fg_append_kv(dst, p, cap, key, fg_tk_kicks[i]);
  }
  p = fg_append_kv(dst, p, cap, "usb_polls    ", fg_usb_polls);
  p = fg_append_kv(dst, p, cap, "usb_phase    ", fg_trace->usb_phase);
  p = fg_append_kv(dst, p, cap, "usb_reset    ", fg_trace->usb_reset);
  p = fg_append_kv(dst, p, cap, "usb_connect  ", fg_trace->usb_connect);
  p = fg_append_kv(dst, p, cap, "usb_setup    ", fg_trace->usb_setup);
  p = fg_append_kv(dst, p, cap, "usb_cmd_error ", fg_trace->usb_cmd_error);
  if (fg_usb_ready) {
    p = fg_append_kv(dst, p, cap, "usb_dsts     ", fg_rd32(FG_R_DSTS));
    p = fg_append_kv(dst, p, cap, "usb_dctl     ", fg_rd32(FG_R_DCTL));
    p = fg_append_kv(dst, p, cap, "usb_gusb2    ", fg_rd32(FG_R_GUSB2PHYCFG));
    p = fg_append_kv(dst, p, cap, "usb_ep0      ",
                     ((unsigned long)fg_ep0_rsc[1] << 28) |
                     ((unsigned long)fg_ep0_rsc[0] << 20) |
                     ((unsigned long)fg_ep0_state << 16) |
                     ((unsigned long)fg_ep0_active[1] << 9) |
                     ((unsigned long)fg_ep0_active[0] << 8) |
                     (fg_usb_ep0_err & 0xffu));
    p = fg_append_kv(dst, p, cap, "usb_reinit   ",
                     ((unsigned long)fg_usb_reinit_count << 16) | (fg_usb_erratic & 0xffffu));
  }
  p = fg_append_kv(dst, p, cap, "started_mask ", fg_started_mask);
  p = fg_append_kv(dst, p, cap, "generation   ", generation);
  p = fg_append_kv(dst, p, cap, "source       ", source);
  p = fg_append_kv(dst, p, cap, "next_slot    ", next_slot);
  p = fg_append_kv(dst, p, cap, "check_line   ", check_failed[0]);
  p = fg_append_kv(dst, p, cap, "check_err    ", check_failed[1]);
  p = fg_append_kv(dst, p, cap, "stop_caller  ", stop_caller);
  p = fg_append_kv(dst, p, cap, "last_fault0  ", last_fault[0]);
  p = fg_append_kv(dst, p, cap, "last_fault1  ", last_fault[1]);
  p = fg_append_kv(dst, p, cap, "last_fault2  ", last_fault[2]);
  p = fg_append_kv(dst, p, cap, "last_fault3  ", last_fault[3]);
  p = fg_append_kv(dst, p, cap, "open_fault0  ", open_fault[0]);
  p = fg_append_kv(dst, p, cap, "open_fault1  ", open_fault[1]);
  p = fg_append_kv(dst, p, cap, "open_fault2  ", open_fault[2]);
  p = fg_append_kv(dst, p, cap, "open_fault3  ", open_fault[3]);
  p = fg_append_kv(dst, p, cap, "open_fault4  ", open_fault[4]);
  p = fg_append_kv(dst, p, cap, "open_fault5  ", open_fault[5]);
#ifdef FOGONA_WLAN_LOADER
  if (fg_wlan_status) {
    p = fg_append_kv(dst, p, cap, "radio_enter  ", fg_wlan_status->poll_enter);
    p = fg_append_kv(dst, p, cap, "radio_exit   ", fg_wlan_status->poll_exit);
    p = fg_append_kv(dst, p, cap, "modem_seen   ", fg_wlan_status->modem_sampled);
    p = fg_append_kv(dst, p, cap, "modem_state  ", fg_wlan_status->modem_state);
    p = fg_append_kv(dst, p, cap, "modem_changes ", fg_wlan_status->modem_changes);
    p = fg_append_kv(dst, p, cap, "wifi_rekeys ", fg_wlan_status->wifi_rekeys);
    p = fg_append_kv(dst, p, cap, "wifi_gtk_install_seen ", fg_wifi_totals(fg_wlan_status)->gtk_install_seen);
    p = fg_append_kv(dst, p, cap, "wifi_reason ", fg_wlan_status->wifi_reason);
    p = fg_append_kv(dst, p, cap, "wifi_stop_timeouts ", fg_wlan_status->wifi_stop_failures);
    p = fg_append_kv(dst, p, cap, "wifi_ready   ", fg_wlan_status->ready);
#ifdef FOGONA_DAILY_AUDIO
    p = fg_append_kv(dst, p, cap, "hp_wcd_irq ", fg_wlan_status->hp_wcd_irq);
    if (glass) {
    p = fg_append_kv(dst, p, cap, "mic_frames ", fg_wlan_status->mic_frames);
    p = fg_append_kv(dst, p, cap, "mic_lane ", fg_wlan_status->mic_lane);
    p = fg_append_kv(dst, p, cap, "mic_hz330 ", fg_wlan_status->mic_band[0]);
    p = fg_append_kv(dst, p, cap, "mic_hz440 ", fg_wlan_status->mic_band[1]);
    p = fg_append_kv(dst, p, cap, "mic_hz500 ", fg_wlan_status->mic_band[2]);
    p = fg_append_kv(dst, p, cap, "mic_hz1000 ", fg_wlan_status->mic_band[3]);
    p = fg_append_kv(dst, p, cap, "dominant_hz ", fg_wlan_status->mic_band[4]);
    p = fg_append_kv(dst, p, cap, "dominant_level ", fg_wlan_status->mic_band[5]);
    p = fg_append_kv(dst, p, cap, "mic_peak ", fg_wlan_status->mic_peak);
    p = fg_append_kv(dst, p, cap, "mic_mode ", fg_wlan_status->mic_mode);
    p = fg_append_kv(dst, p, cap, "mic_error ", fg_wlan_status->mic_error);
    }
    p = fg_append_kv(dst, p, cap, "hp_lane ", fg_wlan_status->hp_lane);
    p = fg_append_kv(dst, p, cap, "headphone_on ", fg_wlan_status->headphone_on);
    p = fg_append_kv(dst, p, cap, "jack_sample ", fg_wlan_status->jack_sample);
    p = fg_append_kv(dst, p, cap, "audio_volume ", fg_wlan_status->audio_volume);
    if (fg_power_sample) p = fg_append_kv(dst, p, cap, "volume_keys  ", fg_power_sample[1]);
    p = fg_append_kv(dst, p, cap, "audio_blocks ", fg_wlan_status->audio_blocks);
    p = fg_append_kv(dst, p, cap, "audio_frames ", fg_wlan_status->audio_frames);
    p = fg_append_kv(dst, p, cap, "voice_ack_tick ", fg_wifi_totals(fg_wlan_status)->voice_ack & 0xfffffu);
    p = fg_append_kv(dst, p, cap, "voice_ack_frames ", fg_wifi_totals(fg_wlan_status)->voice_ack >> 20);
    p = fg_append_kv(dst, p, cap, "audio_peak   ", fg_wlan_status->audio_peak);
    p = fg_append_kv(dst, p, cap, "audio_errors ", fg_wlan_status->audio_errors);
#endif
    p = fg_append_kv(dst, p, cap, "wifi_stage   ", fg_wlan_status->stage);
    p = fg_append_kv(dst, p, cap, "wifi_power_save ", fg_rest_handoff(fg_wlan_status)->power_save);
    p = fg_append_kv(dst, p, cap, "wifi_detail  ", fg_wlan_status->detail);
    p = fg_append_str(dst, p, cap, "wifi_event    ");
    for (unsigned i = 0; i < sizeof(fg_wlan_status->last_event) && p < cap; i++) {
      unsigned char c = fg_wlan_status->last_event[i];
      if (!c) break;
      dst[p++] = c;
    }
    if (p < cap) dst[p++] = '\n';
    const volatile struct FgCellHandoff *ch =
        (const volatile struct FgCellHandoff *)((uintptr_t)fg_wlan_status + FG_CELL_HANDOFF_OFFSET);
    if (ch->magic == FG_CELL_HANDOFF_MAGIC) {
      p = fg_append_kv(dst, p, cap, "cell_state   ", ch->state);
      p = fg_append_kv(dst, p, cap, "cell_sim     ", ch->sim_state);
      p = fg_append_kv(dst, p, cap, "cell_dms     ", ch->dms_mode);
      p = fg_append_kv(dst, p, cap, "cell_nas     ",
                       ((unsigned long)ch->nas_reg << 32) |
                       ((unsigned long)(ch->rat & 0xffffu) << 16) |
                       (ch->signal_bars & 0xffffu));
      p = fg_append_kv(dst, p, cap, "cell_wds     ",
                       ((unsigned long)ch->wds_up << 32) | ch->ipv4_addr);
      p = fg_append_kv(dst, p, cap, "cell_mtu     ", ch->mtu);
      {
        int rsrp = (int)(int32_t)ch->rsrp_dbm;
        int rsrq = (int)(int8_t)((ch->rf_qual_diag >> 8) & 0xffu);
        int rssi = (int)(int8_t)(ch->rf_qual_diag & 0xffu);
        int snr10 = (int)(int16_t)((ch->rf_qual_diag >> 16) & 0xffffu);
        unsigned b_lte = ch->lte_band_info & 0xffffu;
        unsigned b_raw = (ch->lte_band_info >> 16) & 0xffffu;
        unsigned bw10 = ch->lte_bw_flags & 0xffu;
        p = fg_append_str(dst, p, cap, "cell_rf      rsrp=");
        p = fg_append_i32(dst, p, cap, rsrp);
        p = fg_append_str(dst, p, cap, " rsrq=");
        p = fg_append_i32(dst, p, cap, rsrq);
        p = fg_append_str(dst, p, cap, " snr=");
        p = fg_append_tenths(dst, p, cap, snr10);
        p = fg_append_str(dst, p, cap, " rssi=");
        p = fg_append_i32(dst, p, cap, rssi);
        p = fg_append_str(dst, p, cap, " b=");
        p = fg_append_u64(dst, p, cap, b_lte);
        p = fg_append_str(dst, p, cap, " earfcn=");
        p = fg_append_u64(dst, p, cap, ch->lte_earfcn);
        p = fg_append_str(dst, p, cap, " bw=");
        p = fg_append_tenths(dst, p, cap, (int)bw10);
        if (!b_lte && b_raw) {
          p = fg_append_str(dst, p, cap, " raw=");
          p = fg_append_u64(dst, p, cap, b_raw);
        }
        if (p < cap) dst[p++] = '\n';
        p = fg_append_str(dst, p, cap, "cell_rate    tx=");
        p = fg_append_u64(dst, p, cap, ch->wds_cur_tx_bps);
        p = fg_append_str(dst, p, cap, " rx=");
        p = fg_append_u64(dst, p, cap, ch->wds_cur_rx_bps);
        p = fg_append_str(dst, p, cap, " max_tx=");
        p = fg_append_u64(dst, p, cap, ch->wds_max_tx_bps);
        p = fg_append_str(dst, p, cap, " max_rx=");
        p = fg_append_u64(dst, p, cap, ch->wds_max_rx_bps);
        if (p < cap) dst[p++] = '\n';
      }
      p = fg_append_kv(dst, p, cap, "cell_flags   ", ch->flags);
      p = fg_append_kv(dst, p, cap, "cell_tx_rx   ", ch->tx_rx);
      p = fg_append_kv(dst, p, cap, "cell_qrtr    ",
                       ((unsigned long)ch->qrtr_services_seen << 32) |
                       ((unsigned long)(ch->qrtr_del_seen & 0xffffu) << 16) |
                       (ch->glink_cont_frames & 0xffffu));
      p = fg_append_kv(dst, p, cap, "cell_tftp    ",
                       ((unsigned long)ch->tftp_rw_files << 32) | ch->tftp_rw_bytes);
      p = fg_append_kv(dst, p, cap, "cell_memshare ", ch->memshare_non1);
      p = fg_append_kv(dst, p, cap, "cell_mshare2 ",
                       ((unsigned long)ch->memshare_diag << 32) | ch->memshare_last_bytes);
      p = fg_append_kv(dst, p, cap, "cell_rmtfs   ", ch->rmtfs_diag);
      p = fg_append_kv(dst, p, cap, "cell_svc_lo  ", ch->qrtr_svc_mask_lo);
      p = fg_append_kv(dst, p, cap, "cell_svc_hi  ",
                       ((unsigned long)ch->qrtr_extra_svcs[3] << 48) |
                       ((unsigned long)ch->qrtr_extra_svcs[2] << 32) |
                       ((unsigned long)ch->qrtr_extra_svcs[1] << 16) |
                       (unsigned long)ch->qrtr_extra_svcs[0]);
      if (ch->qrtr_extra_svcs[4] || ch->qrtr_extra_svcs[5]) {
        p = fg_append_kv(dst, p, cap, "cell_svc_hi2 ",
                         ((unsigned long)ch->qrtr_extra_svcs[5] << 16) |
                         (unsigned long)ch->qrtr_extra_svcs[4]);
      }
      p = fg_append_kv(dst, p, cap, "cell_qrtr2   ",
                       ((unsigned long)ch->qrtr_lookup_diag << 32) | ch->qrtr_drop_diag);
      p = fg_append_kv(dst, p, cap, "cell_dms_cap ", ch->dms_cap_diag);
      p = fg_append_kv(dst, p, cap, "cell_pdc     ", ch->pdc_info);
      p = fg_append_kv(dst, p, cap, "cell_pdc2    ", ch->pdc_diag2);
      if (ch->dms_band_cap || ch->dms_lte_bands) {
        p = fg_append_kv(dst, p, cap, "cell_band_gw ", ch->dms_band_cap);
        p = fg_append_kv(dst, p, cap, "cell_band_lte", ch->dms_lte_bands);
      }
      static const char *const cell_str_keys[6] = {
        "cell_imei    ", "cell_iccid   ", "cell_mcc     ", "cell_mnc     ",
        "cell_glink   ", "cell_pdc_lbl ",
      };
      const volatile char *cell_strs[6] = {
        ch->imei, ch->iccid, ch->mcc, ch->mnc, ch->glink_other_ch, ch->pdc_label
      };
      unsigned cell_lens[6] = {
        sizeof(ch->imei), sizeof(ch->iccid), sizeof(ch->mcc), sizeof(ch->mnc),
        sizeof(ch->glink_other_ch), sizeof(ch->pdc_label)
      };
      for (unsigned k = 0; k < 6u; k++) {
        p = fg_append_str(dst, p, cap, cell_str_keys[k]);
        if (!cell_strs[k][0]) {
          if (p < cap) dst[p++] = '-';
        } else {
          for (unsigned i = 0; i < cell_lens[k] && p < cap; i++) {
            unsigned char c = (unsigned char)cell_strs[k][i];
            if (!c) break;
            dst[p++] = (c >= 0x20u && c < 0x7fu) ? c : '.';
          }
        }
        if (p < cap) dst[p++] = '\n';
      }
      {
        const volatile struct FgRfsPreseedHandoff *rh =
            (const volatile struct FgRfsPreseedHandoff *)((uintptr_t)fg_wlan_status + FG_RFS_PRESEED_HANDOFF_OFFSET);
        if (rh->magic == FG_RFS_PRESEED_HANDOFF_MAGIC) {
          unsigned hob_kib = rh->hob_part_bytes
              ? ((rh->hob_part_bytes >> 10) ? (rh->hob_part_bytes >> 10) : 1u) : 0u;
          unsigned dhob_kib = rh->dhob_part_bytes
              ? ((rh->dhob_part_bytes >> 10) ? (rh->dhob_part_bytes >> 10) : 1u) : 0u;
          if (hob_kib > 0xfffu) hob_kib = 0xfffu;
          if (dhob_kib > 0xfffu) dhob_kib = 0xfffu;
          p = fg_append_kv(dst, p, cap, "cell_rfs_pre ",
                           ((unsigned long)rh->flags << 48) |
                           ((unsigned long)(rh->file_count & 0xffu) << 40) |
                           ((unsigned long)(rh->runtime_hits & 0xffu) << 32) |
                           (unsigned long)rh->total_bytes);
          p = fg_append_kv(dst, p, cap, "cell_rfs_src ",
                           ((unsigned long)rh->found_mask << 32) |
                           ((unsigned long)((uint32_t)rh->persist_err & 0xffu) << 24) |
                           ((unsigned long)hob_kib << 12) |
                           (unsigned long)dhob_kib);
          if (rh->runtime_hits || rh->runtime_hit_mask) {
            p = fg_append_kv(dst, p, cap, "cell_rfs_hit ",
                             ((unsigned long)rh->runtime_hits << 32) |
                             (unsigned long)rh->runtime_hit_mask);
          }
        }
      }
      {
        const volatile struct FgCellDiagHandoff *cd =
            (const volatile struct FgCellDiagHandoff *)((uintptr_t)fg_wlan_status + FG_CELL_DIAG_HANDOFF_OFFSET);
        if (cd->magic == FG_CELL_DIAG_HANDOFF_MAGIC) {
          p = fg_append_kv(dst, p, cap, "cell_dms_ext ",
                           ((unsigned long)cd->imei_valid << 48) |
                           ((unsigned long)cd->hw_restricted_valid << 44) |
                           ((unsigned long)(cd->hw_restricted_mode & 0xfu) << 40) |
                           ((unsigned long)cd->offline_reason_valid << 36) |
                           ((unsigned long)(cd->dms_set_mask & 0xfu) << 32) |
                           ((unsigned long)cd->offline_reason << 16) |
                           (unsigned long)(cd->miss_total & 0xffffu));
          unsigned mc = cd->miss_count <= FG_CELL_DIAG_MISS_MAX
              ? cd->miss_count : FG_CELL_DIAG_MISS_MAX;
          for (unsigned i = 0; i < mc; ++i) {
            char key[16] = "cell_miss_0  ";
            key[10] = (char)('0' + i);
            p = fg_append_str(dst, p, cap, key);
            if (p < cap) dst[p++] = cd->misses[i].is_write ? 'W' : 'R';
            if (p < cap) dst[p++] = ' ';
            for (unsigned j = 0; j < FG_CELL_DIAG_MISS_PATH_LEN && p < cap; ++j) {
              unsigned char c = (unsigned char)cd->misses[i].path[j];
              if (!c) break;
              dst[p++] = (c >= 0x20u && c < 0x7fu) ? c : '.';
            }
            if (p + 4u < cap) {
              dst[p++] = ' ';
              dst[p++] = 'x';
              unsigned cnt = cd->misses[i].count;
              if (cnt >= 100u) cnt = 99u;
              if (cnt >= 10u) dst[p++] = (unsigned char)('0' + (cnt / 10u));
              dst[p++] = (unsigned char)('0' + (cnt % 10u));
            }
            if (p < cap) dst[p++] = '\n';
          }
          unsigned wc = cd->wr_count <= FG_CELL_DIAG_WR_MAX
              ? cd->wr_count : FG_CELL_DIAG_WR_MAX;
          for (unsigned i = 0; i < wc; ++i) {
            char key[16] = "cell_wr_0    ";
            key[8] = (char)('0' + i);
            p = fg_append_str(dst, p, cap, key);
            for (unsigned j = 0; j < FG_CELL_DIAG_WR_NAME_LEN && p < cap; ++j) {
              unsigned char c = (unsigned char)cd->writes[i].name[j];
              if (!c) break;
              dst[p++] = (c >= 0x20u && c < 0x7fu) ? c : '.';
            }
            if (p + 8u < cap) {
              dst[p++] = '(';
              unsigned sz = cd->writes[i].size;
              unsigned div = 1u;
              while (sz / div >= 10u) div *= 10u;
              while (div && p + 4u < cap) {
                dst[p++] = (unsigned char)('0' + ((sz / div) % 10u));
                div /= 10u;
              }
              dst[p++] = ')';
              dst[p++] = ':';
              dst[p++] = ' ';
            }
            for (unsigned j = 0; j < FG_CELL_DIAG_WR_SNIPPET_LEN && p < cap; ++j) {
              unsigned char c = (unsigned char)cd->writes[i].snippet[j];
              if (!c) break;
              dst[p++] = (c >= 0x20u && c < 0x7fu) ? c : '.';
            }
            if (p < cap) dst[p++] = '\n';
          }
        }
      }
    }
    {
      const volatile struct FgCellDiagHandoff *mcd =
          (const volatile struct FgCellDiagHandoff *)((uintptr_t)fg_wlan_status + FG_CELL_DIAG_HANDOFF_OFFSET);
      if (mcd->magic == FG_CELL_DIAG_HANDOFF_MAGIC &&
          (mcd->mmi_smem_status || mcd->mmi_smem_rev || mcd->mmi_smem_radio || mcd->mmi_smem_dev[0])) {
        p = fg_append_kv(dst, p, cap, "cell_mmi_smem ",
                         ((unsigned long)mcd->mmi_smem_status << 32) |
                         ((unsigned long)(mcd->mmi_smem_rev & 0xffffu) << 16) |
                         (unsigned long)(mcd->mmi_smem_radio & 0xffffu));
        p = fg_append_ascii(dst, p, cap, "cell_mmi_dev ", mcd->mmi_smem_dev,
                            sizeof(mcd->mmi_smem_dev), 1);
      }
    }
    {
      const volatile struct FgFwInfoHandoff *fwi =
          (const volatile struct FgFwInfoHandoff *)((uintptr_t)fg_wlan_status + FG_FW_INFO_HANDOFF_OFFSET);
      if (fwi->magic == FG_FW_INFO_HANDOFF_MAGIC) {
        p = fg_append_kv(dst, p, cap, "fw_src       ",
                         ((unsigned long)fwi->fw_source << 24) |
                         ((unsigned long)(uint8_t)fwi->matched_entry << 16) |
                         ((unsigned long)fwi->allow_any_signed << 8) |
                         ((unsigned long)fwi->used_fallback_slot << 4) |
                         (fwi->loaded_lun & 0xfu));
        p = fg_append_kv(dst, p, cap, "fw_m_mdt     ", fwi->modem_mdt_sha32);
        p = fg_append_kv(dst, p, cap, "fw_modem_sha ", fwi->modem_sha32);
        p = fg_append_kv(dst, p, cap, "fw_wlan_sha  ", fwi->wlanmdsp_sha32);
        p = fg_append_ascii(dst, p, cap, "fw_label     ", fwi->label, sizeof(fwi->label), 1);
      }
      const volatile struct FgCrashDiagHandoff *cr =
          (const volatile struct FgCrashDiagHandoff *)((uintptr_t)fg_wlan_status + FG_CRASH_DIAG_HANDOFF_OFFSET);
      if (cr->magic == FG_CRASH_DIAG_HANDOFF_MAGIC && cr->flags) {
        p = fg_append_kv(dst, p, cap, "cell_crash_fl ",
                         ((unsigned long)cr->crash_uptime_ms << 32) |
                         ((unsigned long)(cr->smem611_len & 0xffffu) << 16) |
                         (cr->flags & 0xffffu));
        p = fg_append_ascii(dst, p, cap, "cell_crash_421 ", cr->smem421, sizeof(cr->smem421), 0);
        p = fg_append_ascii(dst, p, cap, "cell_crash_611 ", cr->smem611, sizeof(cr->smem611), 0);
      }
    }
    p = fg_report_ipa_smmu(dst, p, cap);
    const volatile struct FgIpaHandoff *ih =
        (const volatile struct FgIpaHandoff *)((uintptr_t)fg_wlan_status + FG_IPA_HANDOFF_OFFSET);
    if (ih->magic == FG_IPA_HANDOFF_MAGIC) {
      p = fg_append_kv(dst, p, cap, "ipa_state    ", ih->state);
      p = fg_append_kv(dst, p, cap, "ipa_clk      ", ih->clock_active);
      p = fg_append_kv(dst, p, cap, "ipa_reset    ", ih->modem_resetting);
      p = fg_append_kv(dst, p, cap, "ipa_wda_qmi  ",
                       ((unsigned long)ih->wda_done << 32) | ih->ipa_qmi_done);
      p = fg_append_kv(dst, p, cap, "ipa_gsi      ", ih->gsi_ready);
      p = fg_append_kv(dst, p, cap, "ipa_tx_ok    ", ih->tx_ok);
      p = fg_append_kv(dst, p, cap, "ipa_rx_ok    ", ih->rx_ok);
      p = fg_append_kv(dst, p, cap, "ipa_errors   ", ih->errors);
      p = fg_append_kv(dst, p, cap, "ipa_qmi_err  ", ih->last_qmi_err);
      p = fg_append_kv(dst, p, cap, "ipa_wda_ep   ", ih->wda_mode);
      p = fg_append_kv(dst, p, cap, "ipa_rpm_diag ", ih->rpm_diag);
      p = fg_append_kv(dst, p, cap, "ipa_smem_reg ", ih->smem_reg);
      p = fg_append_kv(dst, p, cap, "ipa_bcr      ", ih->bcr_val);
      p = fg_append_kv(dst, p, cap, "ipa_loader   ", ih->loader_diag);
      p = fg_append_kv(dst, p, cap, "ipa_qmi_diag ", ih->qmi_diag);
      p = fg_append_kv(dst, p, cap, "ipa_hw_diag  ", ih->hw_diag);
      p = fg_append_kv(dst, p, cap, "ipa_smp2p    ", ih->smp2p_diag);
      p = fg_append_kv(dst, p, cap, "ipa_qmi_rx   ", ih->qmi_rx_diag);
      p = fg_append_kv(dst, p, cap, "ipa_ch_rp    ", ih->gsi_ch_rp);
      p = fg_append_kv(dst, p, cap, "ipa_ch_wp    ", ih->gsi_ch_wp);
      p = fg_append_kv(dst, p, cap, "ipa_ev_rp    ", ih->gsi_ev_rp);
      p = fg_append_kv(dst, p, cap, "ipa_ev_wp    ", ih->gsi_ev_wp);
      p = fg_append_kv(dst, p, cap, "ipa_ch_state ", ih->gsi_ch_state);
      p = fg_append_kv(dst, p, cap, "ipa_rx_diag  ", ih->gsi_rx_diag);
    }
  }
#endif
  if (fg_bt_diag_mapped) {
    /* bt.rs publish: counts and versions, never HCI traffic. */
    const volatile unsigned *bt = (const volatile unsigned *)FG_VA_BT_DIAG;
    if (bt[0] == 0x31445442u) {
      p = fg_append_kv(dst, p, cap, "bt_state     ", bt[1]); /* step, HCI1 state, tries, restarts */
      p = fg_append_kv(dst, p, cap, "bt_error     ", bt[2]); /* step, reason (bt_qca.rs error) */
      p = fg_append_kv(dst, p, cap, "bt_chip      ", ((unsigned long)bt[3] << 32) | bt[4]); /* SoC, ROM, patch */
      p = fg_append_kv(dst, p, cap, "bt_product   ", ((unsigned long)bt[5] << 32) | bt[14]);
      p = fg_append_kv(dst, p, cap, "bt_uart_baud ", bt[6]); /* the loopback test's, 1c000 or so */
      p = fg_append_kv(dst, p, cap, "bt_uart      ", ((unsigned long)bt[8] << 32) | bt[7]); /* SW_CTRL, protocol, FIFO */
      p = fg_append_kv(dst, p, cap, "bt_packets   ", ((unsigned long)bt[9] << 32) | bt[10]); /* in, out */
      p = fg_append_kv(dst, p, cap, "bt_bad       ", bt[11]);
      p = fg_append_kv(dst, p, cap, "bt_address   ", ((unsigned long)bt[12] << 32) | bt[13]);
    }
  }
  if (glass && fg_touch_mbox_mapped) {
    volatile unsigned *tm = (volatile unsigned *)(FG_VA_TOUCH_MBOX + 0x40ul);
    p = fg_append_kv(dst, p, cap, "touch_fwid   ", tm[0]);
    p = fg_append_kv(dst, p, cap, "touch_fwver  ", tm[1]);
    p = fg_append_kv(dst, p, cap, "touch_ok     ", tm[2]);
    p = fg_append_kv(dst, p, cap, "touch_err    ", tm[3]);
    p = fg_append_kv(dst, p, cap, "touch_irq_lo ", tm[4]);
    p = fg_append_kv(dst, p, cap, "touch_xy     ", ((unsigned long)tm[5] << 16) | (tm[6] & 0xffffu));
    p = fg_append_kv(dst, p, cap, "touch_down   ", tm[7]);
  }
  if (glass && fg_touch_ring_mapped) {
    volatile const unsigned *tr = (volatile const unsigned *)FG_VA_TOUCH_RING;
    p = fg_append_kv(dst, p, cap, "touch_ring   ", ((unsigned long)tr[3] << 32) | (unsigned long)tr[2]);
    p = fg_append_kv(dst, p, cap, "touch_ring_st ",
                     ((unsigned long)(tr[1] == 0x4556494cu) << 32) | (unsigned long)tr[261]);
  }
  if (fg_fp_status && fg_fp_status[0] == 0x31305046u) {
    p = fg_append_kv(dst, p, cap, "fp_state     ", fg_fp_status[1]);
    p = fg_append_kv(dst, p, cap, "fp_hwid      ", fg_fp_status[2]);
    p = fg_append_kv(dst, p, cap, "fp_gpio83    ", fg_fp_status[3]);
    p = fg_append_kv(dst, p, cap, "fp_touch_dn  ", fg_fp_status[4]);
    p = fg_append_kv(dst, p, cap, "fp_touch_seq ", fg_fp_status[5]);
    p = fg_append_kv(dst, p, cap, "fp_gesture   ", ((unsigned long)fg_fp_status[6] << 32) | fg_fp_status[7]);
    p = fg_append_kv(dst, p, cap, "fp_enrolled  ", fg_fp_status[8]);
    p = fg_append_kv(dst, p, cap, "fp_op_stat   ", ((unsigned long)fg_fp_status[15] << 32) | fg_fp_status[16]);
    p = fg_append_kv(dst, p, cap, "fp_enrol_rem ", ((unsigned long)fg_fp_status[18] << 32) | fg_fp_status[17]);
    p = fg_append_kv(dst, p, cap, "fp_last_id   ", fg_fp_status[19]);
    p = fg_append_kv(dst, p, cap, "fp_db_bytes  ", ((unsigned long)fg_fp_status[22] << 32) | fg_fp_status[21]);
    p = fg_append_kv(dst, p, cap, "fp_err       ", fg_fp_status[23]);
    p = fg_append_kv(dst, p, cap, "fp_km_hat    ", ((unsigned long)fg_fp_status[25] << 16) | fg_fp_status[26]);
  }
  if (report) {
    p = fg_append_kv(dst, p, cap, "report[0]    ", report[0]);
    p = fg_append_kv(dst, p, cap, "report[1]    ", report[1]);
    p = fg_append_kv(dst, p, cap, "report[4]    ", report[4]);
  }
  p = fg_append_kv(dst, p, cap, "cntvct       ", vm_counter());
  /* Storage's runs (storage.rs `rate`, in its ready page): sectors and ms. */
  if (storage_ready) {
    p = fg_append_kv(dst, p, cap, "disk_rd_sect ", storage_ready[1]);
    p = fg_append_kv(dst, p, cap, "disk_rd_ms   ", storage_ready[2]);
    p = fg_append_kv(dst, p, cap, "disk_wr_sect ", storage_ready[3]);
    p = fg_append_kv(dst, p, cap, "disk_wr_ms   ", storage_ready[4]);
    /* ufs.rs `link`: RX gear, TX gear, RX lanes, TX lanes; power mode,
       HS series, one 4 KiB and one 64 KiB read (10 us units). */
    p = fg_append_kv(dst, p, cap, "ufs_link     ", storage_ready[5]);
    p = fg_append_kv(dst, p, cap, "ufs_mode_lat ", storage_ready[6]);
    /* mount.rs `root_state`: 0 /data is not open, 1 under the root key every
       G Play shared, 2 under this phone's with something sealed left to
       move, 3 all under this phone's. */
    p = fg_append_kv(dst, p, cap, "root_key     ", storage_ready[8]);
  }
  if (glass && fg_mdss_root_mapped) {
    unsigned vig0 = *(volatile unsigned *)(FG_VA_MDSS_VIG0 + 0x014u);
    p = fg_append_kv(dst, p, cap, "mdss_vig0    ", vig0);
  }
  if (glass && fg_mdss_ro_mapped) {
    unsigned hw_st = *(volatile unsigned *)(FG_VA_MDSS_HW_RO + 0x010u);
    if (fg_mdss_root_mapped) {
      unsigned pipes = *(volatile unsigned *)(FG_VA_MDSS_CTL0 + 0xfcu);
      unsigned dma_h = *(volatile unsigned *)(FG_VA_MDSS_DMA0_RO + 0x0cu) >> 16;
      unsigned dma_addr = *(volatile unsigned *)(FG_VA_MDSS_DMA0_RO + 0x14u);
      p = fg_append_kv(dst, p, cap, "mdss_header  ", ((unsigned long)pipes << 32) | (dma_h << 8) | (dma_addr == FG_PA_FB1 ? 2u : dma_addr == FG_PA_FB ? 1u : 0u));
    }
    unsigned fc = *(volatile unsigned *)(FG_VA_MDSS_INTF1_RO + 0x8acu);
    p = fg_append_kv(dst, p, cap, "mdss_hw_fc   ", ((unsigned long)hw_st << 32) | fc);
  }
  if (fg_mdss_cb3_mapped) {
    unsigned sctlr = *(volatile unsigned *)(FG_VA_MDSS_SMMU_CB3_RO + 0x00u);
    unsigned fsr = *(volatile unsigned *)(FG_VA_MDSS_SMMU_CB3_RO + 0x58u);
    p = fg_append_kv(dst, p, cap, "mdss_cb3     ", ((unsigned long)sctlr << 32) | fsr);
  }
  p = fg_report_dma(dst, p, cap);
  if (glass && fg_disp_status_mapped && fg_disp_status) {
    p = fg_append_kv(dst, p, cap, "disp_flips   ", fg_disp_status[13]);
    p = fg_append_kv(dst, p, cap, "disp_irqs    ", fg_disp_status[14]);
    p = fg_append_kv(dst, p, cap, "disp_bl      ",
                     ((unsigned long)fg_disp_status[443] << 32) | fg_disp_status[444]);
    p = fg_append_kv(dst, p, cap, "disp_panel   ", fg_disp_status[450]);
    p = fg_append_kv(dst, p, cap, "mdss_zc      ",
                     ((unsigned long)fg_disp_status[441] << 32) | fg_disp_status[442]);
    /* (9 Dec, night) the beam: writes with none to read (high), waits for it that ran out (middle), prints
       let go while it was on their rows (low), 16 bits each */
    p = fg_append_kv(dst, p, cap, "disp_beam    ",
                     ((unsigned long)(fg_disp_status[445] & 0xffffu) << 32) | ((fg_disp_status[446] & 0xffffu) << 16) | (fg_disp_status[447] & 0xffffu));
    p = fg_append_kv(dst, p, cap, "disp_scan    ", fg_disp_status[448]);
    p = fg_append_kv(dst, p, cap, "disp_cnt_en  ", fg_disp_status[449]);
#ifdef FOGONA_GPU_RATE_DIAG
    // Consistent diagnostic sample, entirely behind the existing glass gate.
    unsigned seq = __atomic_load_n(fg_disp_status + 452, __ATOMIC_ACQUIRE);
    if (seq && !(seq & 1u)) {
      unsigned v[14];
      for (unsigned j = 0; j < 14; j++) v[j] = fg_disp_status[453+j];
      __atomic_thread_fence(__ATOMIC_ACQUIRE);
      if (seq == fg_disp_status[452]) {
        static const char *const keys[] = {
          "flip_panel ", "flip_done ", "flip_irq ", "flip_one ", "flip_two ",
          "flip_many ", "flip_gap ", "flip_missed ", "flip_wait_us ", "flip_timed ",
          "flip_early ", "flip_normal ", "flip_late ", "flip_stall "
        };
        for (unsigned j = 0; j < 14; j++) p = fg_append_kv(dst, p, cap, keys[j], v[j]);
      }
    }
#endif
  }
  if (fg_open_log_mapped) {
    volatile unsigned *ring = (volatile unsigned *)FG_VA_OPEN_LOG;
    volatile unsigned char *txt = (volatile unsigned char *)(FG_VA_OPEN_LOG + 8);
    unsigned magic = ring[0], wr = ring[1];
    p = fg_append_kv(dst, p, cap, "open_log_mag ", magic);
    p = fg_append_kv(dst, p, cap, "open_log_wr  ", wr);
    if (magic == 0x474f4c4fu && wr > 0) {
      p = fg_append_str(dst, p, cap, "--- open log ---\n");
      unsigned ring_sz = 4096u - 8u;
      unsigned avail = wr < ring_sz ? wr : ring_sz;
      /* The status fields share this reply. Keep the newest log bytes
         when the whole ring no longer fits beside them. */
      if (avail > cap - p) avail = cap - p;
      unsigned start = wr - avail;
      for (unsigned i = 0; i < avail && p < cap; i++) {
        unsigned char c = txt[(start + i) % ring_sz];
        dst[p++] = (c >= 0x20 && c < 0x7f) || c == '\n' ? c : '.';
      }
      if (p < cap) dst[p++] = '\n';
    }
  }
  return p;
}

/* Request 0x51: the whole status, or the short one anyone may read. */
static unsigned fg_status_text(unsigned char *dst, unsigned cap, unsigned word) {
  if (!fg_usb_allows(0xc0, 0x51, 0, word)) return fg_build_health(dst, cap, word);
  unsigned total = fg_build_status(dst, cap, word);
  unsigned now = fg_usb_word();
  if (now == word) return total;
  if (!fg_usb_allows(0xc0, 0x51, 0, now)) return fg_build_health(dst, cap, now);
  return fg_build_status(dst, cap, now & ~(unsigned)FG_USB_CLEAR);
}

static const unsigned char fg_dev_desc[18] = {
    18, 1, 0x00, 0x02, 0xff, 0, 0, 64,
    0x09, 0x12, 0x01, 0x00, 0x00, 0x02, 1, 2, 3, 1
};
/* One vendor interface with a high-speed bulk OUT endpoint (EP1 OUT, 512-byte
 * packets) for install data, as on the G Pure: hosts that find it send each
 * 64 KiB block as one bulk transfer after request 0x4b. */
static const unsigned char fg_cfg_desc[25] = {
    9, 2, 25, 0, 1, 1, 0, 0xc0, 50,
    9, 4, 0, 0, 1, 0xff, 0, 0, 0,
    7, 5, 0x01, 0x02, 0x00, 0x02, 0
};
static const unsigned char fg_qual_desc[10] = { 10, 6, 0x00, 0x02, 0xff, 0, 0, 64, 1, 0 };
static const unsigned char fg_str0[4] = { 4, 3, 0x09, 0x04 };
static unsigned fg_make_str(const char *s, volatile unsigned char *dst) {
  unsigned n = 0;
  while (s[n]) { dst[2 + 2 * n] = (unsigned char)s[n]; dst[3 + 2 * n] = 0; n++; }
  dst[0] = (unsigned char)(2 + 2 * n); dst[1] = 3;
  return 2 + 2 * n;
}

static void fg_handle_setup(void) {
  fg_ep0_busy_since = vm_counter();
  unsigned char bmReq = fg_setup_buf[0], bReq = fg_setup_buf[1];
  unsigned short wVal = (unsigned short)(fg_setup_buf[2] | (fg_setup_buf[3] << 8));
  unsigned short wIdx = (unsigned short)(fg_setup_buf[4] | (fg_setup_buf[5] << 8));
  unsigned short wLen = (unsigned short)(fg_setup_buf[6] | (fg_setup_buf[7] << 8));
  fg_ep0_tx_len = 0;
  fg_ep0_asked = wLen;

  if ((bmReq & 0x60) == 0) {
    if (bReq == 5) {
      fg_wr32(FG_R_DCFG, (fg_rd32(FG_R_DCFG) & ~(0x7fu << 3)) | (((unsigned)wVal & 0x7fu) << 3));
      fg_usb_configured = (wVal != 0) ? 1u : 0u;
      if (fg_power_sample) {
        fg_power_sample[16] = fg_usb_configured;
        __asm__ volatile("dsb sy" ::: "memory");
      }
      fg_ep0_state = 2; return;
    }
    if (bReq == 9 || bReq == 11) {
      if (bReq == 9) {
        if (wVal) fg_bulk_config();
        else { fg_bulk_end(); fg_bulk_ready = 0; }
        fg_usb_configured = (wVal != 0) ? 1u : 0u;
        if (fg_power_sample) {
          fg_power_sample[16] = fg_usb_configured;
          __asm__ volatile("dsb sy" ::: "memory");
        }
      }
      fg_ep0_state = 2; return;
    }
    if (bReq == 6) {
      unsigned dt = wVal >> 8, di = wVal & 0xff, len = 0;
      if (dt == 1) { len = sizeof(fg_dev_desc); for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = fg_dev_desc[i]; }
      else if (dt == 2) { len = sizeof(fg_cfg_desc); for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = fg_cfg_desc[i]; }
      else if (dt == 6) { len = sizeof(fg_qual_desc); for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = fg_qual_desc[i]; }
      else if (dt == 3) {
        if (di == 0) { len = sizeof(fg_str0); for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = fg_str0[i]; }
        else if (di == 1) len = fg_make_str("VioletOS", fg_ep0_data_buf);
        else if (di == 2) len = fg_make_str("VioletOS Fogona", fg_ep0_data_buf);
        else if (di == 3) len = fg_make_str("VIOLETFOGONA", fg_ep0_data_buf);
      }
      if (len > 0) {
        if (len > wLen) len = wLen;
        fg_ep0_tx_len = len; fg_ep0_state = 1;
        fg_ep0_trb(1, fg_pa_ep0 + 256, len, 5);
        return;
      }
    }
    if (bReq == 0 && wLen == 2) {
      fg_ep0_data_buf[0] = 1; fg_ep0_data_buf[1] = 0;
      fg_ep0_tx_len = 2; fg_ep0_state = 1;
      fg_ep0_trb(1, fg_pa_ep0 + 256, 2, 5);
      return;
    }
  } else if ((bmReq & 0x60) == 0x40) {
    /* The one check of what the cable may ask (usb_access.h). */
    unsigned word = fg_usb_word();
    if (fg_usb_may(bmReq, bReq, wVal, word, FG_USB_TEST_IMAGE) == FG_USB_REFUSE) {
      fg_ep0_stall_and_restart();
      return;
    }
#ifdef FOGONA_WLAN_LOADER
    if (bmReq == 0xc0 && bReq == 0x57) {
      static unsigned char health[3072];
      unsigned len = fg_wifi_health(health, wLen < sizeof(health) ? wLen : sizeof(health));
      for (unsigned i = 0; i < len; ++i) fg_ep0_data_buf[i] = health[i];
      fg_ep0_tx_len = len; fg_ep0_state = 1;
      fg_ep0_trb(1, fg_pa_ep0 + 256, len, 5);
      return;
    }
#endif
    if (bReq == 0x51) {
      /* Status + Open Runtime log summary (chunked by wVal * 256), or the
       * short health text while USB access is off. */
      static unsigned char status_buf[8192];
      unsigned total = fg_status_text(status_buf, sizeof(status_buf), word);
      unsigned off = (unsigned)wVal * 256u;
      unsigned len = off < total ? total - off : 0;
      if (len > wLen) len = wLen;
      if (len > 3584u) len = 3584u;
      for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = status_buf[off + i];
      fg_ep0_tx_len = len; fg_ep0_state = 1;
      fg_ep0_trb(1, fg_pa_ep0 + 256, len, 5);
      return;
    }
    if (bReq == 0x52) {
      /* Loader and supervisor RAM console log (0xaf000000). */
      unsigned len = 0;
      if (fg_log_mapped) {
        volatile unsigned *hdr = (volatile unsigned *)FG_VA_LOG;
        volatile unsigned char *data = (volatile unsigned char *)(FG_VA_LOG + 12);
        unsigned total = (hdr[0] == FG_RING_SIG && hdr[2] <= FG_RING_LIMIT) ? hdr[2] : 0;
        unsigned off = (unsigned)wVal * 256u;
        len = off < total ? total - off : 0;
        if (len > wLen) len = wLen;
        if (len > 3584u) len = 3584u;
        for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = data[off + i];
      }
      fg_ep0_tx_len = len; fg_ep0_state = 1;
      fg_ep0_trb(1, fg_pa_ep0 + 256, len, 5);
      return;
    }
#ifdef FOGONA_AUDIO_BENCH
    if (bmReq == 0x40 && bReq == 0x4e && !wLen && fg_wlan_status) {
      unsigned request = ((unsigned)wIdx << 16) | wVal;
      if (request == 0x04000000 || request == 0x04000001 || request == 0x06000002 || request == 0x06000000 || request == 0x07000000) {
        fg_wlan_status->audio_request = request;
        __asm__ volatile("dsb sy" ::: "memory");
        fg_wlan_status->audio_serial = fg_wlan_status->audio_serial + 1u;
        __asm__ volatile("dsb sy" ::: "memory");
        fg_ep0_state = 2;
        return;
      }
    }
#endif
    if (bReq == 0x5d && !wLen && fg_power_sample) {
      /* The charger's input off for wVal seconds, 0 on again: Power's
       * (telemetry.rs ON_BATTERY; the count makes the same request new). */
      static unsigned count;
      count = (count + 1u) & 0xffffu;
      fg_power_sample[FG_POWER_ON_BATTERY] = count << 16 | wVal;
      __asm__ volatile("dsb sy" ::: "memory");
      fg_ep0_state = 2; return;
    }
    if (bReq == 0x54) {
      /* Synthetic touch inject: wVal = x | (down<<15), wIdx = y. */
      fg_usb_finger((1u << 31) | ((wVal >> 15) << 30) | ((wIdx & 0x7fffu) << 15) | (wVal & 0x7fffu));
      fg_ep0_state = 2; return;
    }
    if (bReq == 0x55) {
      /* Same glass permission and post-copy check for both formats. Legacy
       * wIdx=0 samples every second column; full wIdx=1 requires one exact RGB
       * row (2160 bytes). wVal is the physical row y (0..1599). */
      if (wIdx > 1u || (wIdx == 1u && wLen != 2160u)) {
        fg_ep0_stall_and_restart();
        return;
      }
      unsigned column_step = wIdx == 1u ? 1u : 2u;
      unsigned len = 0;
      if (fg_fb_top_mapped && wVal < 1600u) {
        unsigned long row_va = 0;
        unsigned long overlay_va = 0;
        if (fg_mdss_root_mapped) {
          unsigned vig0_addr = *(volatile unsigned *)(FG_VA_MDSS_VIG0 + 0x14u);
          unsigned vig0_out_y = (*(volatile unsigned *)(FG_VA_MDSS_VIG0 + 0x10u) >> 16) & 0xffffu;
          unsigned pipe_act = *(volatile unsigned *)(FG_VA_MDSS_CTL0 + 0xfcu);
          if ((vig0_addr & 0xff000000u) == 0xd6000000u && wVal >= vig0_out_y) {
            /* One of the three surfaces in these 16 MiB, both halves mapped. */
            unsigned off = vig0_addr & 0x00ffffffu;
            if (fg_open_surf_mapped == 3u && (off == 0x00000600u || off == 0x00600600u || off == 0x00b00600u)) {
              row_va = (unsigned long)FG_VA_OPEN_SURF_BASE + off + (unsigned long)wVal * 720ul * 4ul;
            }
            /* CTL_FETCH_PIPE_ACTIVE can read zero while the app plane and
             * DMA0 header are live (fogona). Display publishes the active
             * dual-plane state separately. Only accept known scanout buffers. */
            unsigned dual = fg_disp_status_mapped && fg_disp_status && (fg_disp_status[2] & 128u);
            if (((pipe_act & 1u) || dual) && fg_mdss_ro_mapped) {
              unsigned dma0_out_y = (*(volatile unsigned *)(FG_VA_MDSS_DMA0_RO + 0x10u) >> 16) & 0xffffu;
              unsigned dma0_out_h = (*(volatile unsigned *)(FG_VA_MDSS_DMA0_RO + 0x0cu) >> 16) & 0xffffu;
              if (wVal >= dma0_out_y && wVal < dma0_out_y + dma0_out_h) {
                unsigned dma0_addr = *(volatile unsigned *)(FG_VA_MDSS_DMA0_RO + 0x14u);
                unsigned fb_va = (fg_fb1_top_mapped && dma0_addr == FG_PA_FB1) ? FG_VA_FB1_TOP : FG_VA_FB_TOP;
                if (dma0_addr == FG_PA_FB || (fg_fb1_top_mapped && dma0_addr == FG_PA_FB1))
                  overlay_va = (unsigned long)fb_va + (unsigned long)(wVal - dma0_out_y) * 720ul * 4ul;
              }
            }
          } else if ((vig0_addr & 0xff000000u) == 0xd6000000u && wVal < vig0_out_y &&
                     (pipe_act & 1u) && fg_mdss_ro_mapped) {
            unsigned dma0_addr = *(volatile unsigned *)(FG_VA_MDSS_DMA0_RO + 0x14u);
            unsigned fb_va = (fg_fb1_top_mapped && dma0_addr == FG_PA_FB1) ? FG_VA_FB1_TOP : FG_VA_FB_TOP;
            row_va = (unsigned long)fb_va + (unsigned long)wVal * 720ul * 4ul;
          } else if (fg_fb1_top_mapped && vig0_addr == FG_PA_FB1) {
            row_va = (unsigned long)FG_VA_FB1_TOP + (unsigned long)wVal * 720ul * 4ul;
          }
        }
        if (!row_va) {
          row_va = (unsigned long)FG_VA_FB_TOP + (unsigned long)wVal * 720ul * 4ul;
        }
        volatile unsigned *row = (volatile unsigned *)row_va;
        volatile unsigned *ov = (volatile unsigned *)overlay_va;
        len = (720u / column_step) * 3u;
        if (len > wLen) len = wLen;
        for (unsigned i = 0; i < len / 3u; i++) {
          unsigned px = row[i * column_step];
          if (ov) {
            unsigned opx = ov[i * column_step];
            unsigned a = (opx >> 24) & 0xffu;
            if (a == 255u) {
              px = opx;
            } else if (a > 0u) {
              unsigned ia = 255u - a;
              unsigned r = (((opx >> 16) & 0xffu) * a + ((px >> 16) & 0xffu) * ia + 127u) / 255u;
              unsigned g = (((opx >> 8) & 0xffu) * a + ((px >> 8) & 0xffu) * ia + 127u) / 255u;
              unsigned b = ((opx & 0xffu) * a + (px & 0xffu) * ia + 127u) / 255u;
              px = (r << 16) | (g << 8) | b;
            }
          }
          fg_ep0_data_buf[i * 3u + 0u] = (unsigned char)((px >> 16) & 0xffu);
          fg_ep0_data_buf[i * 3u + 1u] = (unsigned char)((px >> 8) & 0xffu);
          fg_ep0_data_buf[i * 3u + 2u] = (unsigned char)(px & 0xffu);
        }
        /* Display changes the word before it draws the pad or a question: the
         * same word after the copy means none of it is in this row. */
        unsigned now = fg_usb_word();
        if (now != word && !(FG_USB_TEST_IMAGE && fg_usb_allows(0xc0, 0x55, 0, now))) {
          for (unsigned i = 0; i < len; i++) fg_ep0_data_buf[i] = 0;
          fg_ep0_stall_and_restart();
          return;
        }
      }
      fg_ep0_tx_len = len; fg_ep0_state = 1;
      fg_ep0_trb(1, fg_pa_ep0 + 256, len, 5);
      return;
    }
    /* Installs, as on the G Pure (services/usb-diagnostics/process.rs):
     * 0x48 reads the commit serial, done serial and result; 0x4a writes up to
     * 4 KiB of data at window offset wVal|wIdx<<16 (page aligned); 0x49 commits
     * file offset, length and name (9..200 bytes) and bumps the serial. */
    if (bmReq == 0xc0 && bReq == 0x48 && fg_install_mapped) {
      volatile unsigned *ctl = (volatile unsigned *)FG_VA_INSTALL;
      bool digest = wVal == 1u && ctl[3] == 0x56444947u && ctl[0] == ctl[1];
      unsigned cap = digest ? 108u : 12u;
      unsigned len = wLen < cap ? wLen : cap;
      for (unsigned i = 0; i < len; i++) {
        unsigned at = i < 12u ? i : 24u + i - 12u;
        fg_ep0_data_buf[i] = (unsigned char)(ctl[at / 4u] >> (8u * (at % 4u)));
      }
      fg_ep0_tx_len = len; fg_ep0_state = 1;
      fg_ep0_trb(1, fg_pa_ep0 + 256, len, 5);
      return;
    }
    /* 0x4b: the next block comes as one bulk transfer on EP1 OUT. */
    if (bmReq == 0x40 && bReq == 0x4b && !wLen && fg_bulk_arm()) { fg_ep0_state = 2; return; }
    if (bmReq == 0x40 && (bReq == 0x4a || bReq == 0x49) && fg_install_mapped) {
      unsigned at = (unsigned)wVal | ((unsigned)wIdx << 16);
      bool data = bReq == 0x4a;
      bool ok = data ? wLen >= 1u && wLen <= 4096u && !(at & 0xfffu) && at + wLen <= 65536u
                     : !at && wLen >= 9u && wLen <= 200u;
      if (ok) {
        /* An OUT data stage fills whole packets: round up to 64 bytes. */
        unsigned space = (wLen + 63u) & ~63u;
        unsigned long va = data ? FG_VA_INSTALL + PAGE + at : FG_VA_DMA_EP0 + 256u;
        fg_out_req = bReq; fg_out_len = wLen; fg_out_at = at;
        fg_dcache_flush(va, va + space);
        fg_ep0_state = 5;
        fg_ep0_trb(0, data ? fg_install_pa[at >> 12] : fg_pa_ep0 + 256, space, 5);
        return;
      }
    }
#if FG_USB_TEST_IMAGE
    if (bmReq == 0x40 && bReq == 0x53 && !wLen) {
      if (wIdx == FG_USB_TEST_KEY && fg_install_mapped)
        __atomic_store_n((unsigned *)FG_VA_INSTALL + FG_USB_KEY, wVal & 1u, __ATOMIC_SEQ_CST);
      if (wIdx == FG_USB_TEST_GPU && wVal >> 12 == FG_TEST_REWIRE) {
        fg_test_rewire = FG_TEST_REWIRE_NOW | (wVal & 0xfffu);
        fg_ep0_state = 2; return;
      }
#ifdef FOGONA_GPU_GOVERNOR
      volatile unsigned *gc = __atomic_load_n(&fg_gc_page, __ATOMIC_ACQUIRE);
      static unsigned serial;
      if (wIdx == FG_USB_TEST_GPU && gc) {
        serial = (serial + 1u) & 0xffffu;
        if (!serial) serial = 1u;
        gc[32] = serial << 16 | wVal;
        __asm__ volatile("dsb sy" ::: "memory");
      }
#endif
      fg_ep0_state = 2; return;
    }
#endif
    if (bReq == 0x56) {
      /* Fingerprint service control command: wVal = op, wIdx = arg. */
      if (fg_fp_cmd) {
        fg_fp_cmd[17] = wVal;
        fg_fp_cmd[18] = wIdx;
        __atomic_store_n((unsigned *)&fg_fp_cmd[16], ++fg_fp_usb_seq, __ATOMIC_RELEASE);
      }
      fg_ep0_state = 2; return;
    }
    if (bReq == 0x5e) { fg_reset_mode = 2; fg_ep0_state = 2; return; }
    if (bReq == 0x5f) { fg_reset_mode = 1; fg_ep0_state = 2; return; }
  }
  fg_ep0_stall_and_restart();
}

/* Restart the phone from any supervisor thread: PSCI SYSTEM_RESET through the
 * root task's own secure-monitor capability. The generated seL4_ARM_SMC_Call
 * writes the root thread's IPC buffer, so the message is made here; the call
 * takes no arguments beyond its number. Should it come back, the AP watchdog
 * is set to a second and left alone. Does not return. */
static void fg_system_reset(void) {
  fg_resetting = 1;
  __asm__ volatile("dsb sy" ::: "memory");
  seL4_Word function = 0x84000009u, a = 0, b = 0, c = 0;
  seL4_CallWithMRs(seL4_CapSMC, seL4_MessageInfo_new(ARMSMCCall, 0, 0, 8), &function, &a, &b, &c);
  if (fg_wdt) {
    fg_wdt[2] = 0;
    fg_wdt[1] = 1;
    fg_wdt[4] = 32765;
    fg_wdt[5] = 32765;
    fg_wdt[2] = 1;
  }
  for (;;) seL4_Yield();
}

static void fg_do_reset(unsigned mode) {
  if (mode == 2) {
    /* Power serializes all transactions on the PM6125 PON channel. */
    seL4_Word op = EXECUTE, key = 0x4062, enable = 1, arg = 0;
    fg_reset_mode = 0;
    if (!procs[POWER].running) {
      fg_reset_error = 1;
      return;
    }
    seL4_MessageInfo_t reply = seL4_CallWithMRs(procs[POWER].ep,
        seL4_MessageInfo_new(0, 0, 0, 4), &op, &key, &enable, &arg);
    if (!seL4_MessageInfo_get_length(reply) || op) {
      fg_reset_error = 2;
      return;
    }
    fg_reset_error = 0;
  }
  fg_wr32(FG_R_DCTL, fg_rd32(FG_R_DCTL) & ~(1u << 31));
  for (volatile unsigned d = 0; d < 2000000u; d++) {}
  if (mode == 2) {
    /* Mirror the PMIC bootloader request in Qualcomm IMEM. */
    fg_wr32(FG_VA_IMEM + 0x65cul, 0x77665500u);
  }
  fg_system_reset();
}

static volatile unsigned *fg_usb_public_phase;

static void fg_usb_checkpoint(enum fg_usb_phase phase) {
  fg_trace->usb_phase = phase;
  if (fg_usb_public_phase) *fg_usb_public_phase = phase;
  __asm__ volatile("dsb sy" ::: "memory");
}

/* Khaje GCC USB30 primary domain and clock branches from the factory DT.
 * Only touch DWC3 after the power domain and its bus clocks report ready. */
static bool fg_usb_wait_bits(unsigned reg, unsigned mask, unsigned expected) {
  unsigned long long start = vm_counter();
  unsigned long long timeout = vm_counter_frequency() / 100; /* 10 ms */
  do {
    if ((fg_rd32(reg) & mask) == expected) return true;
  } while (vm_counter() - start < timeout);
  return false;
}

static void fg_usb_update(unsigned reg, unsigned mask, unsigned value) {
  fg_wr32(reg, (fg_rd32(reg) & ~mask) | value);
  (void)fg_rd32(reg);
}

/* SNPS Femto high-speed PHY, RETUS board tuning from hsphy@1613000. */
static void fg_usb_delay_us(unsigned us) {
  unsigned long long start = vm_counter();
  unsigned long long ticks = (vm_counter_frequency() * us + 999999u) / 1000000u;
  while (vm_counter() - start < ticks) {}
}

static void fg_usb_phy_start(void) {
  unsigned base = FG_VA_USB_PHY;
  fg_usb_update(FG_VA_PHY_RESET, 1, 1);
  fg_usb_delay_us(125);
  fg_usb_update(FG_VA_PHY_RESET, 1, 0);
  fg_usb_update(base + 0x94, 2, 2); /* common control override */
  fg_usb_update(base + 0x50, 2, 2); /* power-on reset */
  fg_usb_update(base + 0x54, 0x70, 0);
  fg_usb_update(base + 0x58, 0x20, 0x20); /* tune PLL */
  fg_usb_update(base + 0xa0, 3, 2); /* reference clock */
  fg_usb_update(base + 0x58, 0x10, 0x10);
#ifdef FOGONA_USB_HOST
  fg_usb_update(base + 0x60, 1, 0);
#else
  fg_usb_update(base + 0x60, 1, 1); /* device-mode VBUS valid */
#endif
  fg_wr32(base + 0x6c, 0xa6);
  fg_wr32(base + 0x70, 0x2a);
  fg_wr32(base + 0x74, 0x1a);
  fg_usb_update(base + 0x5c, 1, 1);
  fg_usb_update(base + 0x64, 0xc, 0xc); /* override suspend during startup */
  fg_usb_update(base + 0x3c, 1, 1);
  fg_usb_update(base + 0x54, 4, 0); /* leave analog power-down */
  fg_usb_update(base + 0x50, 2, 0);
  fg_usb_update(base + 0x64, 8, 0);
  fg_usb_update(base + 0x94, 2, 0);
}

#ifdef FOGONA_USB_HOST
static volatile unsigned fg_host_started;
#endif
static void fg_dwc3_init(void) {
  fg_usb_checkpoint(FG_USB_POWER);
  unsigned gdsc = FG_VA_USB_GCC + 4;
  fg_wr32(gdsc, fg_rd32(gdsc) & ~1u); /* clear SW_COLLAPSE */
  if (!fg_usb_wait_bits(gdsc, 1u << 31, 1u << 31)) return;

  fg_usb_checkpoint(FG_USB_CLOCKS);
  /* Master, sleep, UTMI, configuration AXI, system AXI. */
  static const unsigned branches[] = {0x10, 0x14, 0x18, 0x84, 0x80};
  for (unsigned i = 0; i < sizeof(branches) / sizeof(branches[0]); ++i) {
    unsigned reg = FG_VA_USB_GCC + branches[i];
    fg_wr32(reg, fg_rd32(reg) | 1u);
    if (!fg_usb_wait_bits(reg, 1u << 31, 0)) return;
  }

  fg_usb_checkpoint(FG_USB_HALTING);
  fg_wr32(FG_R_DCTL, fg_rd32(FG_R_DCTL) & ~(1u << 31));
  unsigned i;
  for (i = 0; i < 100000u; i++)
    if (fg_rd32(FG_R_DSTS) & (1u << 22)) break;
  if (i == 100000u) return;

  fg_usb_checkpoint(FG_USB_PHY);
  fg_usb_update(FG_VA_PHY_REF, 1, 1);
  fg_usb_update(FG_VA_PHY_BUS + 8, 1, 1);
  if (!fg_usb_wait_bits(FG_VA_PHY_BUS + 8, 1u << 31, 0)) return;
  fg_usb_phy_start();
  /* High-speed device: clock PIPE from UTMI while the SS PHY is off. */
  unsigned mux = FG_VA_QSCRATCH + 0x808;
  fg_usb_update(mux, 1u << 8, 1u << 8);
  fg_usb_delay_us(5);
  fg_usb_update(mux, 9, 9);
  fg_usb_delay_us(5);
  fg_usb_update(mux, 1u << 8, 0);
  fg_usb_checkpoint(FG_USB_CORE_RESET);
  fg_wr32(FG_R_DCTL, 1u << 30);
  for (i = 0; i < 1000000u; i++)
    if (!(fg_rd32(FG_R_DCTL) & (1u << 30))) break;
  if (i == 1000000u) return;

#ifdef FOGONA_USB_HOST
  /* Host direction, USB2 only. Never assert a synthetic device VBUS. */
  fg_usb_update(FG_R_GUSB2PHYCFG, (1u << 6) | (1u << 8), 0);
  fg_usb_update(FG_R_QSCRATCH_HS, (1u << 20) | (1u << 28), 0);
  fg_usb_update(FG_R_QSCRATCH_SS, 1u << 24, 0);
  fg_usb_update(FG_R_GCTL, 3u << 12, (1u << 12) | 1u);
  fg_usb_delay_us(1000);
  fg_host_started = 1;
  return;
#endif
  fg_usb_checkpoint(FG_USB_ENDPOINTS);

  fg_wr32(FG_R_GCTL, (fg_rd32(FG_R_GCTL) & ~(3u << 12)) | (2u << 12) | 1u);
  fg_wr32(FG_R_GUSB2PHYCFG, fg_rd32(FG_R_GUSB2PHYCFG) & ~((1u << 6) | (1u << 8)));
  fg_wr32(FG_R_GUSB3PIPECTL, fg_rd32(FG_R_GUSB3PIPECTL) & ~(1u << 17));
  fg_wr32(FG_R_QSCRATCH_HS, fg_rd32(FG_R_QSCRATCH_HS) | (1u << 20) | (1u << 28));
  fg_wr32(FG_R_QSCRATCH_SS, fg_rd32(FG_R_QSCRATCH_SS) | (1u << 24));

  fg_wr32(FG_R_GEVNTADRLO, (unsigned)fg_pa_evt);
  fg_wr32(FG_R_GEVNTADRHI, (unsigned)(fg_pa_evt >> 32));
  fg_wr32(FG_R_GEVNTSIZ, 4096u);
  unsigned cnt = fg_rd32(FG_R_GEVNTCOUNT) & 0xffffu;
  if (cnt) fg_wr32(FG_R_GEVNTCOUNT, cnt);
  fg_evt_pos = 0;

  fg_wr32(FG_R_DCFG, (1u << 17) | 0u);
  fg_wr32(FG_R_DEVTEN, 0x07u | (1u << 9));
  fg_depcmd(0, 9, 0, 0, 0);
  fg_ep0_cfg(64, 0);
  fg_depcmd(0, 2, 1, 0, 0);
  fg_depcmd(1, 2, 1, 0, 0);
  fg_wr32(FG_R_DALEPENA, 0x3u);
  fg_ep0_arm_setup();
  if (fg_trace->usb_cmd_error) {
    if (fg_usb_public_phase) *fg_usb_public_phase = 0x80000000u | fg_trace->usb_cmd_error;
    return;
  }
  fg_wr32(FG_R_DCTL, (fg_rd32(FG_R_DCTL) & ~(0xfu << 9)) | (1u << 31));
  fg_usb_checkpoint(FG_USB_RUNNING);
  fg_usb_ready = 1;
}

/* Hand an install to the Open Runtime, if it is still allowed: the switch may
 * have gone off since its data came. */
static void fg_install_commit(void) {
  if (fg_usb_allows(0x40, 0x49, 0, fg_usb_word()))
    __atomic_add_fetch((unsigned *)FG_VA_INSTALL, 1u, __ATOMIC_RELEASE);
}

/* A control write's data has landed: window data stays where the DMA put it;
 * a commit is copied to the control page, and its serial bumped for the Open
 * Runtime (runtime/open/mod.rs `usb_installs`). */
static void fg_install_out_done(void) {
  if (fg_out_req == 0x4a) {
    unsigned long va = FG_VA_INSTALL + PAGE + fg_out_at;
    fg_dcache_flush(va, va + ((fg_out_len + 63u) & ~63u));
    return;
  }
  fg_dcache_flush(FG_VA_DMA_EP0 + 256u, FG_VA_DMA_EP0 + 512u);
  volatile unsigned char *ctl = (volatile unsigned char *)FG_VA_INSTALL;
  ((volatile unsigned *)FG_VA_INSTALL)[3] = 0;
  for (unsigned i = 0; i < 200u; i++) ctl[16 + i] = i < fg_out_len ? fg_ep0_data_buf[i] : 0;
  /* A bulk block the controller has not yet reported landed holds the
   * commit back until it has (fg_dwc3_poll). */
  if (fg_bulk_active) fg_commit_waiting = 1;
  else fg_install_commit();
}

static void fg_dwc3_poll(void) {
  if (!fg_usb_ready) return;
  unsigned cnt = fg_rd32(FG_R_GEVNTCOUNT) & 0xfffcu;
  if (cnt >= 4u) fg_usb_event = vm_counter();
  while (cnt >= 4u) {
    __asm__ volatile("dsb sy" ::: "memory");
    unsigned ev = fg_evt_buf[fg_evt_pos >> 2];
    fg_evt_pos = (fg_evt_pos + 4u) & 4095u;
    fg_wr32(FG_R_GEVNTCOUNT, 4u);
    cnt -= 4u;
    if (ev & 1u) {
      unsigned type = (ev >> 8) & 0xfu;
      if (type == 0u || type == 1u) {
        fg_usb_finger(0);
        fg_usb_lift_key(0);
        /* Disconnect or bus reset: the bulk endpoint waits for the next
         * SET_CONFIGURATION, and a held commit is dropped with its block. */
        fg_bulk_end();
        fg_bulk_ready = 0;
        fg_commit_waiting = 0;
        fg_usb_configured = 0u;
        if (fg_power_sample) {
          fg_power_sample[16] = 0u;
          __asm__ volatile("dsb sy" ::: "memory");
        }
      }
      if (type == 0u) {
        /* Forget the old host's pending control request. Bus reset on
         * the next attach arms a fresh SETUP transfer. */
        fg_reset_mode = 0;
        fg_ep0_end(1);
        fg_ep0_end(0);
        fg_ep0_state = 0;
        fg_ep0_busy_since = 0;
      } else if (type == 1u) {
        fg_reset_mode = 0;
        fg_trace->usb_reset++;
        fg_ep0_end(1);
        if (fg_ep0_state != 0) fg_ep0_end(0);
        fg_wr32(FG_R_DCFG, fg_rd32(FG_R_DCFG) & ~(0x7fu << 3));
        fg_depcmd(0, 5, 0, 0, 0);
        if (!fg_ep0_active[0]) fg_ep0_arm_setup();
      } else if (type == 2u) {
        fg_trace->usb_connect++;
        unsigned spd = fg_rd32(FG_R_DSTS) & 7u;
        fg_ep0_cfg(spd == 4u ? 512u : 64u, 2u);
        if (!fg_ep0_active[0]) fg_ep0_arm_setup();
      } else if (type == 9u) {
        fg_usb_erratic++;
        fg_bulk_end();
        fg_bulk_ready = 0;
        fg_commit_waiting = 0;
        fg_ep0_end(1);
        fg_ep0_end(0);
        fg_ep0_state = 0;
        fg_ep0_busy_since = 0;
        fg_usb_ready = 0;
        return;
      }
    } else {
      unsigned ep = (ev >> 1) & 0x1fu, type = (ev >> 6) & 0xfu, st = (ev >> 12) & 0x3u;
      if (ep == FG_BULK_EP) {
        /* A bulk block landed: completion (the full 64 KiB) or in progress
         * (a short packet ended it). Release a commit held for it. */
        if ((type == 1u || type == 2u) && fg_bulk_active) {
          /* A completed transfer has given its resource back already. */
          if (type == 1u) fg_bulk_active = 0;
          fg_bulk_end();
          fg_dcache_flush(FG_VA_INSTALL + PAGE, FG_VA_INSTALL + 17u * PAGE);
          if (fg_commit_waiting) {
            fg_commit_waiting = 0;
            fg_install_commit();
          }
        }
        continue;
      }
      if (type == 1u) {
        if (ep < 2u) {
          fg_ep0_active[ep] = 0;
        }
        if (ep == 0u && fg_ep0_state == 0u) {
          fg_trace->usb_setup++;
          fg_handle_setup();
        } else if (ep == 1u && fg_ep0_state == 1u) {
          if (fg_ep0_needs_empty(fg_ep0_tx_len, fg_ep0_asked)) {
            fg_ep0_tx_len = 0;
            fg_ep0_trb(1, fg_pa_ep0 + 256, 0, 5);
          } else {
            fg_ep0_state = 3u;
          }
        } else if (ep == 0u && fg_ep0_state == 5u) {
          fg_install_out_done();
          fg_ep0_state = 6u;
        } else if ((ep == 1u && (fg_ep0_state == 2u || fg_ep0_state == 6u)) || (ep == 0u && fg_ep0_state == 3u)) {
          if (fg_reset_mode) fg_do_reset(fg_reset_mode);
          fg_ep0_arm_setup();
        } else if (ep < 2u) {
          fg_usb_ep0_err++;
          fg_ep0_stall_and_restart();
        }
      } else if (type == 3u) {
        if (ep == 1u && fg_ep0_state == 2u && st == 2u && !fg_ep0_active[1])
          fg_ep0_trb(1, fg_pa_ep0 + 256, 0, 3);
        else if (ep == 1u && fg_ep0_state == 6u && st == 2u && !fg_ep0_active[1])
          fg_ep0_trb(1, fg_pa_ep0 + 256, 0, 4); /* a control write's status stage */
        else if (ep == 0u && fg_ep0_state == 3u && st == 2u && !fg_ep0_active[0])
          fg_ep0_trb(0, fg_pa_ep0 + 256, 0, 4);
        else if (ep == 0u && fg_ep0_state == 1u && st == 2u) {
          /* Host moved to Status OUT early on short DATA IN. */
          fg_ep0_end(1);
          fg_ep0_state = 3u;
          fg_ep0_trb(0, fg_pa_ep0 + 256, 0, 4);
        } else if (ep == 0u && fg_ep0_state == 0u && !fg_ep0_active[0]) {
          fg_ep0_arm_setup();
        } else if (ep < 2u && !fg_ep0_active[ep] && (st == 1u || st == 2u)) {
          fg_usb_ep0_err++;
          fg_ep0_stall_and_restart();
        }
      }
    }
  }
}

static volatile unsigned long long fg_boot_start;

/* The timekeeper's: whether the phone rests (cpu_rest.h), and how long the USB
 * worker may go without a look. A timed build pets its watchdog from here. */
unsigned fogona_resting(void) { return fg_cpu_rest; }
unsigned fogona_usb_wait_ms(void) { return VIOLET_FOGONA_TIMEOUT_SEC > 0 ? FG_USB_IDLE_MS : fg_usb_wait(fg_cpu_rest); }

void fogona_usb_tick(tk_mask badge) {
  fg_tk_ticks++;
  for (tk_mask bits = badge & (((tk_mask)1 << TK_CLIENTS) - 1u); bits; bits &= bits - 1u) fg_tk_kicks[__builtin_ctzll(bits)]++;
  fogona_thermal_guard();
  if (fg_log_mapped && !(fg_tk_ticks & 31u)) {
    fg_trace->tk = fg_tk_ticks;
    fg_trace->usb = fg_usb_polls;
    fg_trace->wire_stage = fg_wire_stage;
    fg_trace->console_bytes = ((volatile unsigned *)FG_VA_LOG)[2];
#ifdef FOGONA_WLAN_LOADER
    if (fg_wlan_status) {
      fg_trace->enter = fg_wlan_status->poll_enter;
      fg_trace->exit = fg_wlan_status->poll_exit;
      fg_trace->stage = fg_wlan_status->stage;
      fg_trace->modem = fg_wlan_status->modem_state;
    }
#endif
  }
#if FG_USB_TEST_IMAGE && defined(FOGONA_WLAN_LOADER)
  if (generation > 1 && fg_log_mapped && fg_wlan_status) {
    volatile const unsigned *event = (volatile const void *)fg_wlan_status->last_event;
    fg_trace->tk = fg_tk_ticks;
    fg_trace->usb = fg_usb_polls;
    fg_trace->stage = fg_wlan_status->stage | fg_wlan_status->poll_enter << 8;
    fg_trace->enter = event[0];
    fg_trace->exit = event[1];
    fg_trace->modem = event[2];
    fg_trace->usb_reset = event[3];
    fg_trace->usb_connect = event[4];
    fg_trace->usb_setup = last_fault[0] << 24 | (last_fault[3] & 0xffffffu);
    fg_trace->console_bytes = fg_test_note;
    __asm__ volatile("dsb sy" ::: "memory");
  }
#endif
  unsigned long long now_usb = vm_counter(), hz_usb = vm_counter_frequency();
  if (fg_usb_notify && fg_usb_due(now_usb, fg_usb_woken, fg_usb_event, hz_usb, fg_cpu_rest)) {
    fg_usb_woken = now_usb;
    tk_signal(fg_usb_notify);
  }
#if VIOLET_FOGONA_TIMEOUT_SEC > 0
  if (fg_boot_start) {
    unsigned long long hz = vm_counter_frequency();
    if (!hz) hz = 19200000ull;
    unsigned long long now = vm_counter();
    if (fg_trial_pet && !fg_resetting && now - fg_trial_pet >= hz) {
      fg_wdt[1] = 1;
      fg_trial_pet = now;
    }
    if (now - fg_boot_start > (unsigned long long)VIOLET_FOGONA_TIMEOUT_SEC * hz) {
      fg_system_reset();
    }
  }
#endif
}

/* From the supervisor's health check alone: a loop that stops, or is stuck
 * in a call, stops serving the watchdog. Timed builds serve it from the
 * timekeeper instead and never switch it off. */
static void fogona_watchdog_tick(void) {
  if (fg_resetting) return; /* fg_system_reset waits for it */
#if VIOLET_FOGONA_TIMEOUT_SEC == 0
  unsigned long long hz = vm_counter_frequency();
  bool on_trial = storage_ready && storage_ready[TRIAL_WORD] == TRIAL_MARK;
  switch (trial_watchdog_step(&fg_trial, vm_counter(), hz ? hz : 19200000ull, on_trial, fg_mark_result)) {
  case TRIAL_WATCHDOG_PET:
    fg_wdt[1] = 1;
    break;
  case TRIAL_WATCHDOG_OFF:
    /* Again on the next check should it still be on. */
    if (fg_wdt[2] & 1) fg_wdt[1] = 1, fg_wdt[2] = 0;
    break;
  case TRIAL_WATCHDOG_BITE:
    // Evidence of the expired trial deadline, not an inference from a reboot.
    fg_note_fault(VR_TRIAL);
    break;
  }
#endif
  fg_wdt_on = fg_wdt[2] & 1;
}

/* A finger held from the cable goes up when the passcode pad or a question
 * comes, so the person's own finger is the one that counts. */
static void fg_usb_lift_finger(void) {
  fg_usb_lift_key(fg_usb_word());
  if (!fg_touch_mbox_mapped) return;
  unsigned sample = __atomic_load_n((unsigned *)FG_VA_TOUCH_MBOX, __ATOMIC_ACQUIRE);
  unsigned lifted = fg_usb_lift(sample, fg_usb_word(), FG_USB_TEST_IMAGE);
  if (lifted) fg_usb_finger(lifted);
}

#ifdef FOGONA_USB_HOST
extern void serial_worker(unsigned, unsigned, const unsigned *, volatile unsigned *, volatile unsigned *) __attribute__((noreturn));
unsigned long long serial_ms(void) { return vm_counter() / (vm_counter_frequency() / 1000); }
void serial_wait(void) {
  if (tk_ready) tk_wait(fg_usb_notify);
  else seL4_Yield();
}
bool serial_permitted(void) {
  unsigned allow = FG_USB_ON | FG_USB_UNLOCKED | FG_USB_CLEAR;
  return (fg_usb_bits(fg_usb_word()) & allow) == allow;
}
#endif
static void fg_usb_main(void) {
#ifdef FOGONA_USB_HOST
  fg_host_started = 0;
  fg_dwc3_init();
  if (fg_host_started && fg_usb_public_phase && !(fg_pa_evt >> 32) && !(fg_pa_ep0 >> 32)) {
    /* In host mode installs are disabled. Reserve words 256 onward in
     * the install control page for requests and USB status for replies. */
    serial_worker(fg_pa_evt, fg_pa_ep0, fg_scratch,
                  (volatile unsigned *)FG_VA_INSTALL + 256, fg_usb_public_phase + 256);
  }
  for (;;) serial_wait();
#endif
  unsigned long long hz = vm_counter_frequency();
  if (!hz) hz = 19200000ull;
  unsigned long long last_attempt = vm_counter();
  unsigned long long last_health = last_attempt;
  fg_dwc3_init();
  for (;;) {
    if (tk_ready) tk_wait(fg_usb_notify);
    unsigned long long now = vm_counter();
    if (!fg_usb_ready && (!last_attempt || now - last_attempt > 2 * hz)) {
      fg_trace->usb_cmd_error = 0;
      fg_ep0_active[0] = fg_ep0_active[1] = 0;
      fg_ep0_state = 0;
      fg_ep0_busy_since = 0;
      fg_bulk_active = fg_bulk_rsc = fg_bulk_ready = fg_commit_waiting = 0;
      fg_reset_mode = 0;
      fg_dwc3_init();
      last_attempt = vm_counter();
      last_health = last_attempt;
    }
    fg_dwc3_poll();
    fg_usb_lift_finger();
    if (fg_usb_ready) {
      now = vm_counter();
      if (fg_ep0_state != 0 && fg_ep0_busy_since && now > fg_ep0_busy_since &&
          now - fg_ep0_busy_since > hz) {
        fg_usb_ep0_err++;
        fg_ep0_stall_and_restart();
      }
      if (now - last_health >= hz / 2) {
        last_health = now;
        unsigned dctl = fg_rd32(FG_R_DCTL);
        unsigned dsts = fg_rd32(FG_R_DSTS);
        if (!(dctl & (1u << 31)) || (dsts & (1u << 22))) {
          fg_usb_reinit_count++;
          fg_usb_ready = 0;
          last_attempt = 0;
        } else {
          if (fg_ep0_state == 0 && !fg_ep0_active[0]) fg_ep0_arm_setup();
          if (fg_ep0_stuck(fg_ep0_state == 0)) {
            fg_usb_reinit_count++;
            fg_usb_ready = 0;
            last_attempt = 0;
          }
        }
      }
    }
    ++fg_usb_polls;
    if (!tk_ready) seL4_Yield();
  }
}

/* Display the stop record even during recovery, before USB is available.
 * Only the first 64 KiB of scanout is mapped here. Keep rows 16..21 for
 * the existing stage marks. All addresses in this board's EL0 images fit
 * in one 32-bit word. */
#include "../../src/glyphs.h"
static void fg_stop_word(volatile unsigned *pixels, unsigned x, unsigned value, unsigned digits) {
  while (digits) {
    unsigned nibble = (value >> (4 * --digits)) & 15u;
    for (unsigned y = 0; y < 14; ++y)
      for (unsigned col = 0; col < 12; ++col)
        pixels[(1 + y) * 720 + x + col] =
            col < 10 && (glyph[nibble][col / 2] & (1u << (y / 2))) ? 0xffffffffu : 0xff000000u;
    x += 12;
  }
}

static void fg_stop_record(void) {
  if (!fg_fb_top_mapped) return;
  volatile unsigned *pixels = (volatile unsigned *)FG_VA_FB_TOP;
  /* Per-service records use MR0/MR1 for PC/address on VM faults. */
  volatile unsigned *fault = last_fault[0] || !open_fault[0] ? last_fault : open_fault;
  fg_stop_word(pixels, 16, generation, 4);
  fg_stop_word(pixels, 76, fault == open_fault ? OPEN_RT : last_fault[0], 2);
  fg_stop_word(pixels, 112, fault[1], 2);
  fg_stop_word(pixels, 148, fault[2], 8);
  fg_stop_word(pixels, 256, fault[3], 8);
  fg_stop_word(pixels, 364, check_failed[0], 4);
  fg_stop_word(pixels, 424, check_failed[1], 8);
  fg_stop_word(pixels, 532, stop_caller, 8);
}
void fogona_on_stop(void) {
  fg_stopping = 1; /* from here the cable has the health text and a restart */
  fg_stop_record();
  fg_bar(9, 0xffff3030u); /* bright red = stop() hit */
  unsigned long long start = vm_counter();
  unsigned long long hz = vm_counter_frequency();
  if (!hz) hz = 19200000ull;
  /* Keep USB alive for 20s so host diagnostics can inspect check_failed/stop_caller, then auto-reset. */
  for (;;) {
    if (!fg_usb_thread) fg_dwc3_poll();
    if (vm_counter() - start > 20ull * hz) {
      if (fg_usb_ready) fg_do_reset(1);
      else fg_system_reset();
    }
    seL4_Yield();
  }
}

/* --- Supervisor wiring hooks ---------------------------------------------- */
#ifdef FOGONA_WLAN_LOADER
/* Keep the windows in the bootstrap task until Radio's VSpace exists. */
static struct {
  unsigned pa, count, bits;
  seL4_CPtr first;
  seL4_CapRights_t rights;
} fg_radio_windows[64];
static unsigned fg_radio_count;

static void fg_radio_window(unsigned pa, unsigned bytes, seL4_CapRights_t rights) {
  mapping = &bootstrap;
  while (bytes) {
    unsigned bits = 21;
    while ((1u << bits) > bytes || (pa & ((1u << bits) - 1))) --bits;
    if (fg_radio_count == sizeof(fg_radio_windows) / sizeof(fg_radio_windows[0])) stop();
    map_device_rights(pa, pa, bits, rights);
    unsigned i = fg_radio_count++;
    fg_radio_windows[i].pa = pa;
    fg_radio_windows[i].first = WINDOW_FIRST;
    fg_radio_windows[i].count = WINDOW_COUNT;
    fg_radio_windows[i].bits = window_bits;
    fg_radio_windows[i].rights = rights;
    pa += 1u << bits;
    bytes -= 1u << bits;
  }
}
#endif

#ifdef FOGONA_FP_SERVICE
static struct {
  unsigned pa, va, count, bits;
  seL4_CPtr first;
  seL4_CapRights_t rights;
  seL4_ARM_VMAttributes attrs;
} fg_fp_windows[8];
static unsigned fg_fp_count;

static void fg_fp_carve(unsigned pa, unsigned va, unsigned bytes,
                        seL4_CapRights_t rights, seL4_ARM_VMAttributes attrs) {
  mapping = &bootstrap;
  while (bytes) {
    unsigned bits = 21;
    while ((1u << bits) > bytes || (pa & ((1u << bits) - 1))) --bits;
    if (fg_fp_count == sizeof(fg_fp_windows) / sizeof(fg_fp_windows[0])) stop();
    map_device_rights(pa, pa, bits, rights);
    unsigned i = fg_fp_count++;
    fg_fp_windows[i].pa = pa;
    fg_fp_windows[i].va = va;
    fg_fp_windows[i].first = WINDOW_FIRST;
    fg_fp_windows[i].count = WINDOW_COUNT;
    fg_fp_windows[i].bits = window_bits;
    fg_fp_windows[i].rights = rights;
    fg_fp_windows[i].attrs = attrs;
    pa += 1u << bits;
    va += 1u << bits;
    bytes -= 1u << bits;
  }
}
#endif


static void fogona_fp_attach(seL4_CPtr state_frame, seL4_CPtr cmd_frame) {
  map_shared(state_frame, &bootstrap, FG_VA_FP_STATUS, seL4_CanRead);
  map_shared(cmd_frame, &bootstrap, FG_VA_FP_CMD, seL4_AllRights);
  fg_fp_status = (volatile const unsigned *)FG_VA_FP_STATUS;
  fg_fp_cmd = (volatile unsigned *)FG_VA_FP_CMD;
  fg_fp_usb_seq = 0;
}

#ifdef FOGONA_WLAN_LOADER
_Static_assert(sizeof(((struct FgWlanHandoff *)0)->seed) == HWSEED_RAW, "rng-seed handoff size");
// The bootloader's /chosen/rng-seed, which the loader left for Radio in its
// handoff page (wlan/bootstrap.c boot_seed; zero without one).
static void fg_seed_gather(void) {
  hwseed_handoff(&hwseed, RADIO, fg_wlan_status->seed);
  __asm__ volatile("dsb sy" ::: "memory");
}
#endif
static void fogona_wire_devices(void) {
  fg_healthy = 0;
  fg_usb_ready = 0;
  fg_usb_polls = 0;
  fg_log_mapped = 0;
  fg_open_log_mapped = 0;
  fg_bt_diag_mapped = 0;
  fg_touch_mbox_mapped = 0;
  fg_fb_top_mapped = 0;
  fg_fb1_top_mapped = 0;
  fg_mdss_root_mapped = 0;
  fg_mdss_ro_mapped = 0;
  fg_mdss_cb3_mapped = 0;
  fg_smmu_cb_mapped = 0;
  fg_smmu_gr0_mapped = 0;
  fg_open_surf_mapped = 0;
  fg_disp_status_mapped = 0;
  fg_disp_status = 0;
  fg_touch_gpio80_mapped = 0;
  fg_touch_ring_mapped = 0;
  fg_touch_inject_note = 0;
  fg_osm_mapped = 0;
  fg_tsens_mapped = 0;
  fg_fp_status = 0;
  fg_fp_cmd = 0;
  fg_gpu_mapped = 0;
#ifdef FOGONA_GPU_GOVERNOR
  /* The last wiring's page is gone, and the timekeeper runs before the next
   * one is made (fogona_open_memory). */
  __atomic_store_n(&fg_gc_page, (volatile unsigned *)0, __ATOMIC_RELEASE);
#endif
  fg_wire_stage = 1;

  /* OSM CPUFREQ domains in Mid UT [0x0f400000, 0x0f800000), ascending, RW uncached Device. */
  mapping = &bootstrap;
  map_device_rights(FG_PA_OSM_LITTLE, FG_VA_OSM_LITTLE, 12, seL4_AllRights);
  map_device_rights(FG_PA_OSM_BIG,    FG_VA_OSM_BIG,    12, seL4_AllRights);
  fg_osm_mapped = 1;

#ifdef FOGONA_WLAN_LOADER
  /* The previous generation's frame capabilities were revoked. */
  fg_radio_count = 0;
  fg_radio_window(FG_WLAN_SMEM, 0x200000u, seL4_AllRights);
#else
  /* The last page of Qualcomm SMEM holds its immutable partition table. */
  device(0, 0x461ff000u, 0x0e040000u, 12);
  fg_modem_toc = WINDOW_FIRST;
#endif

  /* 0. Map first 64 KiB of framebuffer (0x5c000000) early for visual stage blocks. */
  device(0, FG_PA_FB, FG_VA_FB_TOP, 16);
  fg_fb_first = WINDOW_FIRST;
  fg_fb_count = WINDOW_COUNT;
  fg_fb_step  = WINDOW_STEP;
  fg_fb_top_mapped = 1;
  fg_bar(0, 0xff38df82u);

  /* 1. Low MMIO untyped [0x00000000, 0x0f200000), strictly ascending PA:
   *    TLMM GPIO80 -> QUPv3 SPI0 -> DWC3 -> QSCRATCH -> IMEM. */
#ifdef FOGONA_WLAN_LOADER
  fg_radio_window(FG_WLAN_LOCK, PAGE, seL4_AllRights);
#endif
  for (unsigned i = 0; i < sizeof(fg_low_devices) / sizeof(*fg_low_devices); i++) {
    if (fg_low_devices[i].pa == 0x04804000u) {
      /* Read-only TSENS v2.4 (SROT 0x04410000, TM 0x04411000): between PS_HOLD and RPM. */
      mapping = &bootstrap;
      map_device_rights(FG_PA_TSENS_SROT, FG_VA_TSENS_SROT, 12, seL4_CanRead);
      map_device_rights(FG_PA_TSENS_TM,   FG_VA_TSENS_TM,   12, seL4_CanRead);
      fg_tsens_mapped = 1;
      /* Boost LITTLE (1.9 GHz) & BIG (2.4 GHz) to max OPP with TSENS guard active. */
      fogona_osm_init();
    }
#ifdef FOGONA_WLAN_LOADER
    if (fg_low_devices[i].pa == 0x04804000u)
      fg_radio_window(FG_WLAN_RPM, 0x7000u, seL4_AllRights);
#endif
    if (fg_low_devices[i].pa == 0x0141f000u) {
      device(0, 0x0141a000u, FG_VA_USB_GCC, 12);
      device(0, 0x0141c000u, FG_VA_PHY_RESET, 12);
      device(0, 0x0141d000u, FG_VA_PHY_BUS, 12);
    }
    /* The USB PHY's two pages before the first row above them, the SPMI
     * arbiter's core (0x01c40000; before 9 December the PON write channel,
     * 0x026e0000, the next row then): same pages, same order. */
    if (fg_low_devices[i].pa == 0x01c40000u) {
      device(0, 0x0149f000u, FG_VA_PHY_REF, 12);
      device(0, 0x01613000u, FG_VA_USB_PHY, 12);
    }
    if (fg_low_devices[i].pa == 0x05c1b000u) {
#ifdef FOGONA_USB_HOST
      for (unsigned off = 0; off < 0xc000; off += PAGE)
        device(0, 0x04e00000u + off, 0x0e080000u + off, 12);
#endif
      device(0, FG_PA_DWC3_C000, FG_VA_DWC3_C000, 12);
      device(0, FG_PA_DWC3_D000, FG_VA_DWC3_D000, 12);
      device(0, FG_PA_QSCRATCH,  FG_VA_QSCRATCH,  12);
#ifdef FOGONA_WLAN_LOADER
      fg_radio_window(FG_IPA_GSI_MMIO_PA, FG_IPA_GSI_MMIO_BYTES, seL4_AllRights);
      fg_radio_window(FG_IPA_MMIO_PA, FG_IPA_MMIO_BYTES, seL4_AllRights);
#endif
#ifdef FOGONA_GPU
      for (unsigned g = 0; g < sizeof(fg_gpu_low_devices) / sizeof(*fg_gpu_low_devices); g++) {
        unsigned bits = fg_gpu_low_devices[g].bits ? fg_gpu_low_devices[g].bits : 12;
        device(0, fg_gpu_low_devices[g].pa,
               bits == 16 ? 0x0c0f0000u : 0x0c0e0000u + g * PAGE, bits);
        fg_gpu_low_devices[g].frame = WINDOW_FIRST;
        fg_gpu_low_devices[g].pieces = WINDOW_COUNT;
        fg_gpu_low_devices[g].piece_bits = window_bits;
        for (unsigned k = 0; k < fg_gpu_low_devices[g].pieces; k++)
          check(seL4_ARM_Page_Unmap(fg_gpu_low_devices[g].frame + k));
      }
#endif
    }
    device(0, fg_low_devices[i].pa, 0x0c000000u + i * PAGE, 12);
    fg_low_devices[i].frame = WINDOW_FIRST;
    fg_low_devices[i].pieces = WINDOW_COUNT;
    fg_low_devices[i].piece_bits = window_bits;
  }
  /* Minimal MDSS/DSI0 pages (0x05e00000..0x05e94000), strictly ascending after
   * CAMERA (0x05cb3000) and before ADSP/AUDIO/IMEM (>= 0x0a600000).
   * MDP_TOP, CTL_0, and SSPP_VIG0 stay mapped in bootstrap for dismantle(). */
  for (unsigned k = 0; k < 8u; k++) {
    unsigned va = (k >= 1u && k <= 3u)
                      ? (FG_VA_MDSS_MDP_TOP + (k - 1u) * PAGE)
                      : (0x0c0d0000u + k * PAGE);
    /* The page of DSPP_0 with its colour matrix (PCC, 0x05e55000 + 0x1700), between
     * LM_0 and INTF_1: Display's night light (services/display/process.rs `tint`). */
    if (k == 6u) {
      device(0, 0x05e56000u, 0x0c0d0000u + 8u * PAGE, 12);
      fg_mdss_pcc_cap = WINDOW_FIRST;
    }
    device(0, fg_mdss_pas[k], va, 12);
    fg_mdss_caps[k] = WINDOW_FIRST;
  }
  if (!fg_mdss_boot_layer0)
    fg_mdss_boot_layer0 = *(volatile unsigned *)(FG_VA_MDSS_CTL0 + 0x000u);
  fg_mdss_root_mapped = 1;
  /* INTF_1's frame and line counters on (FRAME_LINE_COUNT_EN, bits 0 and 1), before Display
   * and the Open Runtime start: Display's flips wait on the frame count, and the beam is read
   * from the line (intf_beam.rs; Faceplate round four's fogona_intf_counters). */
  {
    volatile unsigned *intf = (volatile unsigned *)(0x0c0d0000u + 6u * PAGE);
    if ((intf[0x8a8u / 4u] & 3u) != 3u) intf[0x8a8u / 4u] = 3u;
    __asm__ volatile("dsb sy" ::: "memory");
  }
#ifdef FOGONA_DAILY_AUDIO
  fg_radio_window(0x0a600000u, PAGE, seL4_AllRights);
  fg_radio_window(0x0a620000u, PAGE, seL4_AllRights);
  fg_radio_window(0x0a740000u, 2 * PAGE, seL4_AllRights);
  fg_radio_window(0x0a7c1000u, PAGE, seL4_CanRead);
  fg_radio_window(0x0a7c5000u, PAGE, seL4_CanRead);
#endif
  device(0, FG_PA_IMEM,      FG_VA_IMEM,      12);
  /* Read-only apps-smmu GR0 (0x0c600000) and CB3 (0x0c643000): strictly
   * ascending between IMEM (0x0c125000) and WLAN CE (0x0ca40000), for EL0
   * confinement verification and the DMA route report (fg_report_dma). */
  mapping = &bootstrap;
  map_device_rights(FG_PA_SMMU_GR0, FG_VA_SMMU_GR0_RO, 12, seL4_CanRead);
  fg_smmu_gr0_mapped = 1;
  /* Context banks 0..2, read-only, before CB3: ABL's own banks, so the
   * bypass audit can read every bank an entry points at. */
  map_device_rights(FG_PA_SMMU_CB0, FG_VA_SMMU_CB_RO, 13, seL4_CanRead);
  map_device_rights(FG_PA_SMMU_CB0 + 0x2000u, FG_VA_SMMU_CB_RO + 0x2000u, 12, seL4_CanRead);
  map_device_rights(FG_PA_MDSS_SMMU_CB3, FG_VA_MDSS_SMMU_CB3_RO, 12, seL4_CanRead);
  fg_mdss_cb3_cap = WINDOW_FIRST;
  fg_mdss_cb3_mapped = 1;
  /* Read-only context banks 4..47 (0x0c644000..0x0c66ffff), in ascending
   * order right after CB3: wherever the loader put the IPA's and devices'
   * banks, their fault status, address and syndrome are in the USB status. */
  map_device_rights(FG_PA_SMMU_CB0 + 0x4000u, FG_VA_SMMU_CB_RO + 0x4000u, 14, seL4_CanRead);
  map_device_rights(FG_PA_SMMU_CB0 + 0x8000u, FG_VA_SMMU_CB_RO + 0x8000u, 15, seL4_CanRead);
  map_device_rights(FG_PA_SMMU_CB0 + 0x10000u, FG_VA_SMMU_CB_RO + 0x10000u, 16, seL4_CanRead);
  map_device_rights(FG_PA_SMMU_CB0 + 0x20000u, FG_VA_SMMU_CB_RO + 0x20000u, 16, seL4_CanRead);
  fg_smmu_cb_mapped = 1;
#ifdef FOGONA_WLAN_LOADER
  fg_radio_window(FG_WLAN_CE, 0xd000u, seL4_AllRights);
#endif
  fg_wdt = device(0, 0x0f017000u, 0x0e060000u, 12);
  if (!fg_trial.late) fg_wdt[1] = 1; /* the rest of wire() has its whole time */
#ifdef FOGONA_WLAN_LOADER
  fg_radio_window(FG_WLAN_DOORBELL, PAGE, seL4_AllRights);
#endif

  /* USB's DMA pages are fixed (after the catalogs, below). The worker starts
   * USB after the trace is mapped. */
  fg_reset_ipc = create(ram, seL4_ARM_SmallPageObject);
  fg_wire_stage = 2;
  fg_bar(1, 0xff38df82u);

  /* 2. High RAM device untyped [0xc4000000, 0x100000000): virtual devices + catalogs. */
  for (unsigned i = 0; i < sizeof(fg_ram_devices) / sizeof(*fg_ram_devices); i++) {
    unsigned bits = fg_ram_devices[i].bits ? fg_ram_devices[i].bits : 12;
    device(0, fg_ram_devices[i].pa,
           bits == 21 ? 0x0c200000u : bits == 16 ? 0x0c0f0000u : fg_ram_devices[i].id ? 0x0c040000u + i * PAGE : fg_ram_devices[i].va, bits);
    fg_ram_devices[i].frame = WINDOW_FIRST;
    fg_ram_devices[i].pieces = WINDOW_COUNT;
    fg_ram_devices[i].piece_bits = window_bits;
#ifdef FOGONA_WLAN_LOADER
    if (fg_ram_devices[i].id == OPEN_RT && fg_ram_devices[i].va == 0x09400000u)
      ((volatile unsigned *)0x0c0f0000u)[5] = NET_EXTENT;
#endif
    if (bits >= 16)
      for (unsigned k = 0; k < fg_ram_devices[i].pieces; k++)
        check(seL4_ARM_Page_Unmap(fg_ram_devices[i].frame + k));
  }
  report        = device(0, 0xc5300000u, 0x09100000u, 12);
  const struct archive *staged   = device(0, 0xc5400000u, 0x09400000u, 20);
  const struct archive *previous = device(0, 0xc5500000u, 0x09500000u, 20);
  inbox         = device(0, 0xc5600000u, 0x09600000u, 20);
  local_catalog = device(0, 0xc5700000u, 0x09700000u, 20);
  new_catalog   = device(0, 0xc5800000u, 0x09800000u, 20);
  /* USB's DMA pages, the only memory the loader maps for its SMMU stream
   * (dma_windows.h): fixed, so the loader knows them before seL4 starts, and
   * here, the next addresses up in this device untyped. The event and
   * endpoint 0 pages and the host scratch are Device memory, as before; the
   * install pages are carved now and mapped cacheable when installs are set
   * up (fogona_map_devices). */
  device(0, FG_DMA_USB_EVT_PA, FG_VA_DMA_EVT, 12);
  device(0, FG_DMA_USB_EP0_PA, FG_VA_DMA_EP0, 12);
#ifdef FOGONA_USB_HOST
  for (unsigned i = 0; i < 4; ++i) {
    device(0, FG_DMA_USB_SCRATCH_PA + i * PAGE, 0x0e08c000u + i * PAGE, 12);
    fg_scratch[i] = FG_DMA_USB_SCRATCH_PA + i * PAGE;
  }
#endif
  device(0, FG_DMA_USB_INSTALL_PA, 0x0c0f0000u, 16);
  fg_usb_install_frames = WINDOW_FIRST;
  for (unsigned k = 0; k < WINDOW_COUNT; k++)
    check(seL4_ARM_Page_Unmap(fg_usb_install_frames + k));
  fg_pa_evt = FG_DMA_USB_EVT_PA;
  fg_pa_ep0 = FG_DMA_USB_EP0_PA;
  fg_evt_buf = (volatile unsigned *)FG_VA_DMA_EVT;
  fg_ep0_trbs = (volatile struct fg_dwc3_trb *)FG_VA_DMA_EP0;
  fg_setup_buf = (volatile unsigned char *)(FG_VA_DMA_EP0 + 128);
  fg_ep0_data_buf = (volatile unsigned char *)(FG_VA_DMA_EP0 + 256);
  memset((void *)FG_VA_DMA_EVT, 0, PAGE);
  memset((void *)FG_VA_DMA_EP0, 0, PAGE);
  __asm__ volatile("dsb sy" ::: "memory");
  if (!generation || source == 3)
    source = staged->magic ? 1 : 0;
  if (source == 1 && !parse(staged, 1 << 20))
    source = 2;
  if (source == 2 && !parse(previous, 1 << 20))
    source = 0;
  volume_bank = volume_load(local_catalog);
  if (volume_bank && parse(local_catalog, 1 << 20))
    source = 3;
  fg_wire_stage = 3;
#ifdef FOGONA_WLAN_LOADER
  fg_radio_window(FG_WLAN_RMTFS, FG_WLAN_RMTFS_BYTES, seL4_AllRights);
  fg_radio_window(FG_WLAN_DMA, 0x200000u, seL4_AllRights);
  fg_radio_window(FG_WLAN_HANDOFF, PAGE, seL4_AllRights);
  seL4_CPtr handoff_copy = next_slot++;
  check(seL4_CNode_Copy(seL4_CapInitThreadCNode, handoff_copy, SEL4_DEPTH,
                        seL4_CapInitThreadCNode, WINDOW_FIRST, SEL4_DEPTH, seL4_AllRights));
  check(seL4_ARM_Page_Map(handoff_copy, bootstrap.pd, 0x0e050000u, seL4_AllRights,
                          seL4_ARM_ExecuteNever));
#ifdef FOGONA_DAILY_AUDIO
  fg_radio_window(0xc6940000u, 0x40000u, seL4_AllRights);
#endif
  fg_radio_window(FG_IPA_DMA_PA, FG_IPA_DMA_BYTES, seL4_AllRights);
#ifdef FOGONA_GPU_GOVERNOR
  /* No answer and no request of an earlier Radio. The request comes back with
   * the next look at the GPU service's words. */
  memset((void *)(0x0e050000u+2172u),0,132);
  __asm__ volatile("dsb sy" ::: "memory");
#endif
  fg_wlan_status = (void *)0x0e050000u;
  fg_seed_gather();
  /* Before any component runs: a Storage that cannot read the disk does not
   * say that this is a trial. */
  if (((volatile struct FgFwInfoHandoff *)((uintptr_t)fg_wlan_status + FG_FW_INFO_HANDOFF_OFFSET))->slot_trial)
    fg_trial.trial = 1;
  fg_radio_window(FG_WLAN_EFS, FG_WLAN_EFS_BYTES, seL4_AllRights);
  fg_radio_window(FG_WLAN_RFS_PRESEED_PA, FG_WLAN_RFS_PRESEED_BYTES, seL4_CanRead);
  fg_radio_window(FG_WLAN_FIRMWARE, FG_WLAN_FW_BYTES, seL4_CanRead);
#endif
  fg_bar(2, 0xff38df82u);
}

static void fg_mdss_quiesce_irqs(void) {
  if (!fg_mdss_root_mapped) return;
  volatile unsigned *mdp  = (volatile unsigned *)FG_VA_MDSS_MDP_TOP;
  volatile unsigned *intf = (volatile unsigned *)(0x0c0d0000u + 6u * PAGE);
  volatile unsigned *dsi  = (volatile unsigned *)(0x0c0d0000u + 7u * PAGE);
  mdp[0x010u / 4u] = 0u;
  mdp[0x018u / 4u] = 0xffffffffu;
  mdp[0x008u / 4u] = 0u;
  mdp[0x02cu / 4u] = 0xffffffffu;
  mdp[0x01cu / 4u] = 0u;
  mdp[0x024u / 4u] = 0xffffffffu;
  intf[0x9c0u / 4u] = 0u;
  intf[0x9c8u / 4u] = 0xffffffffu;
  dsi[0x10cu / 4u]  = 0xffffffffu;
  unsigned dsi_ic = dsi[0x110u / 4u];
  dsi[0x110u / 4u] = (dsi_ic & ~0xa22aaa02u) | (dsi_ic & 0x57115501u);
  __asm__ volatile("dsb sy" ::: "memory");
}

static void fogona_map_devices(void) {
  /* seL4 checks a nonzero SMC badge against the requested function ID. */
  check(seL4_CNode_Mint(procs[POWER].task.caps, 14, CAP_BITS, seL4_CapInitThreadCNode,
                        seL4_CapSMC, SEL4_DEPTH, seL4_AllRights, 0xc2000902u));
  /* PSCI SYSTEM_RESET (0x84000009) for warm reboot (e.g. OTA slot switch). */
  check(seL4_CNode_Mint(procs[POWER].task.caps, 16, CAP_BITS, seL4_CapInitThreadCNode,
                        seL4_CapSMC, SEL4_DEPTH, seL4_AllRights, 0x84000009u));
#ifdef FOGONA_FP_SERVICE
  if (procs[FINGERPRINT].task.pd) {
    /* Least-privilege badged SMC caps for FINGERPRINT (slots 16..27 + 6..8;
     * leaves FAULT_SLOT=15, FP_SLOT_STORAGE=5, TK_WAIT_SLOT=29, TK_KICK_SLOT=30, REPLY_SLOT=31 clear). */
    static const struct { unsigned slot, id; } fp_smc_caps[14] = {
      {16u, 0x00000001u}, /* QCOM_SCM_INTERRUPTED */
      {17u, 0x42000c1cu}, /* SHMBRIDGE_ENABLE */
      {18u, 0x42000c1eu}, /* SHMBRIDGE_CREATE */
      {19u, 0x42000c1du}, /* SHMBRIDGE_DELETE */
      {20u, 0x42002402u}, /* WAITQ_RESUME */
      {21u, 0x42002403u}, /* WAITQ_ACK */
      {22u, 0x72000101u}, /* QSEOS_APP_START */
      {23u, 0x72000102u}, /* QSEOS_APP_SHUTDOWN */
      {24u, 0x72000103u}, /* QSEOS_APP_LOOKUP */
      {25u, 0x70000001u}, /* QSEOS_APP_SEND */
      {26u, 0x70000006u}, /* QSEOS_APP_SEND_WL */
      {27u, 0x72000203u}, /* QSEOS_LISTENER_RESP */
      {6u,  0x72000201u}, /* QSEOS_LISTENER_REGISTER (legacy synchronous 0xEE02) */
      {8u,  0x72000202u}, /* QSEOS_LISTENER_DEREGISTER */
    };
    for (unsigned s = 0; s < 14u; ++s) {
      check(seL4_CNode_Mint(procs[FINGERPRINT].task.caps, fp_smc_caps[s].slot, CAP_BITS,
                            seL4_CapInitThreadCNode, seL4_CapSMC, SEL4_DEPTH,
                            seL4_AllRights, fp_smc_caps[s].id));
    }
  }
#endif
  fg_wire_stage = 4;
  fg_bar(3, 0xff38df82u);
#ifndef FOGONA_WLAN_LOADER
  check(seL4_ARM_Page_Unmap(fg_modem_toc));
  check(seL4_ARM_Page_Map(fg_modem_toc, procs[RADIO].task.pd, 0x09000000u,
                          seL4_CanRead, seL4_ARM_ExecuteNever));
#endif
#ifdef FOGONA_WLAN_LOADER
  for (unsigned i = 0; i < fg_radio_count; ++i) {
    for (unsigned j = 0; j < fg_radio_windows[i].count; ++j) {
      seL4_CPtr frame = fg_radio_windows[i].first + j;
      unsigned address = fg_radio_windows[i].pa + (j << fg_radio_windows[i].bits);
      seL4_ARM_VMAttributes attrs = seL4_ARM_ExecuteNever;
      /* The firmware staging buffer is read only and has no device reader.
         Keep SMEM and the DMA buffers uncached. */
      if (address >= FG_WLAN_FIRMWARE && address - FG_WLAN_FIRMWARE < FG_WLAN_FW_BYTES)
        attrs |= seL4_ARM_PageCacheable;
      check(seL4_ARM_Page_Unmap(frame));
      check(seL4_ARM_Page_Map(frame, procs[RADIO].task.pd, address,
                              fg_radio_windows[i].rights, attrs));
    }
  }
#endif
  /* Map each peripheral into the service that owns it. */
  for (unsigned i = 0; i < sizeof(fg_low_devices) / sizeof(*fg_low_devices); i++) {
    struct device_page d = fg_low_devices[i];
    struct task *t = &procs[d.id].task;
    if (!t || !t->pd) continue;
    /* The SPMI arbiter's core is only read (Power's motor check). */
    seL4_CapRights_t rights = seL4_AllRights;
    if (d.pa == 0x01c40000u) rights = seL4_CanRead;
    if (d.pa == FG_PA_BT_SW_CTRL) rights = seL4_CanRead;
    for (unsigned k = 0; k < d.pieces; k++) {
      check(seL4_ARM_Page_Unmap(d.frame + k));
      check(seL4_ARM_Page_Map(d.frame + k, t->pd, d.va + ((seL4_Word)k << d.piece_bits),
                              rights, seL4_ARM_ExecuteNever));
    }
    if (d.pa == FG_PA_TLMM_GPIO80) {
      seL4_CPtr copy = next_slot++;
      ensure_table(&bootstrap, FG_VA_TLMM_GPIO80);
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, d.frame, SEL4_DEPTH, seL4_AllRights));
      check(seL4_ARM_Page_Map(copy, bootstrap.pd, FG_VA_TLMM_GPIO80,
                              seL4_AllRights, seL4_ARM_ExecuteNever));
      /* Quiesce GPIO80 before INTID 259 is wired; Touch arms falling-edge when ready. */
      *(volatile unsigned *)(FG_VA_TLMM_GPIO80 + 0x08u) = 0xe0u;
      *(volatile unsigned *)(FG_VA_TLMM_GPIO80 + 0x0cu) = 0u;
      __asm__ volatile("dsb sy" ::: "memory");
      fg_touch_gpio80_mapped = 1;
    }
  }
#ifdef FOGONA_GPU
  if (procs[GPU].task.pd) {
    for (unsigned g = 0; g < sizeof(fg_gpu_low_devices) / sizeof(*fg_gpu_low_devices); g++) {
      struct device_page d = fg_gpu_low_devices[g];
      for (unsigned k = 0; k < d.pieces; k++) {
        check(seL4_ARM_Page_Map(d.frame + k, procs[GPU].task.pd,
                                d.va + ((seL4_Word)k << d.piece_bits),
                                seL4_AllRights, seL4_ARM_ExecuteNever));
      }
    }
  }
#endif
  fg_mdss_quiesce_irqs();
  for (unsigned k = 0; k < 8u; k++) {
    if (k == 0u || k >= 4u)
      check(seL4_ARM_Page_Unmap(fg_mdss_caps[k]));
    if (k == 0u || k == 4u || k == 6u) {
      unsigned ro_va = k == 0u ? FG_VA_MDSS_HW_RO : k == 4u ? FG_VA_MDSS_DMA0_RO : FG_VA_MDSS_INTF1_RO;
      seL4_CPtr ro_copy = next_slot++;
      ensure_table(&bootstrap, ro_va);
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, ro_copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, fg_mdss_caps[k], SEL4_DEPTH, seL4_CanRead));
      check(seL4_ARM_Page_Map(ro_copy, bootstrap.pd, ro_va, seL4_CanRead, seL4_ARM_ExecuteNever));
    }
    if (procs[DISPLAY].task.pd) {
      seL4_CPtr copy = next_slot++;
      seL4_CapRights_t rights = (k == 0u) ? seL4_CanRead : seL4_AllRights;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, fg_mdss_caps[k], SEL4_DEPTH, rights));
      check(seL4_ARM_Page_Map(copy, procs[DISPLAY].task.pd,
                              FG_DISPLAY_MDSS_VA + k * PAGE, rights, seL4_ARM_ExecuteNever));
    }
    if (k == 6u && procs[OPEN_RT].task.pd) {
      seL4_CPtr copy = next_slot++;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, fg_mdss_caps[k], SEL4_DEPTH, seL4_CanRead));
      check(seL4_ARM_Page_Map(copy, procs[OPEN_RT].task.pd,
                              FG_OPEN_INTF_VA, seL4_CanRead, seL4_ARM_ExecuteNever));
    }
  }
  check(seL4_ARM_Page_Unmap(fg_mdss_pcc_cap));
  if (procs[DISPLAY].task.pd) {
    seL4_CPtr pcc_copy = next_slot++;
    check(seL4_CNode_Copy(seL4_CapInitThreadCNode, pcc_copy, SEL4_DEPTH,
                          seL4_CapInitThreadCNode, fg_mdss_pcc_cap, SEL4_DEPTH, seL4_AllRights));
    check(seL4_ARM_Page_Map(pcc_copy, procs[DISPLAY].task.pd,
                            FG_DISPLAY_MDSS_VA + 9u * PAGE, seL4_AllRights, seL4_ARM_ExecuteNever));
  }
  if (fg_mdss_cb3_mapped && procs[DISPLAY].task.pd) {
    seL4_CPtr cb3_copy = next_slot++;
    check(seL4_CNode_Copy(seL4_CapInitThreadCNode, cb3_copy, SEL4_DEPTH,
                          seL4_CapInitThreadCNode, fg_mdss_cb3_cap, SEL4_DEPTH, seL4_CanRead));
    check(seL4_ARM_Page_Map(cb3_copy, procs[DISPLAY].task.pd,
                            FG_DISPLAY_MDSS_VA + 8u * PAGE, seL4_CanRead, seL4_ARM_ExecuteNever));
  }
  fg_mdss_ro_mapped = 1;
  /* RAM-backed virtual devices (Normal Cacheable, non-exec so atomics work on Kryo silicon). */
  seL4_ARM_VMAttributes ram_attrs = seL4_ARM_PageCacheable | seL4_ARM_ExecuteNever;
  for (unsigned i = 0; i < sizeof(fg_ram_devices) / sizeof(*fg_ram_devices); i++) {
    struct device_page d = fg_ram_devices[i];
    struct task *t = &procs[d.id].task;
    if (d.id == OPEN_RT && net_page(d.va)) t = net_task(t);
    if (d.id == OPEN_RT && bt_page(d.va)) t = bt_task(t);
    if (!t || !t->pd) continue;
    seL4_CapRights_t rights = d.pa == FG_PA_ROOT_KEY ? seL4_CanRead : seL4_AllRights;
    /* The UFS descriptors and single block stay uncached; the 64 KiB run
       buffer (0xc5100000) is cacheable and ufs.rs cleans and invalidates
       it around each transfer, so its copies run at memory speed. */
    seL4_ARM_VMAttributes attrs = d.id == STORAGE && (d.pa == 0xc5008000u || d.pa == 0xc5009000u)
                                   ? seL4_ARM_ExecuteNever : ram_attrs;
#ifdef FOGONA_DAILY_AUDIO
    if (d.id == AUDIO && d.pa == 0xc5221000u) rights = seL4_CanRead;
    if (d.id == AUDIO && (d.pa == 0xc5210000u || d.pa == 0xc5221000u)) attrs = seL4_ARM_ExecuteNever;
    if (d.id == AUDIO && d.pa == 0xc5204000u) {
      seL4_CPtr copy = next_slot++;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, d.frame, SEL4_DEPTH, seL4_AllRights));
      check(seL4_ARM_Page_Map(copy, procs[RADIO].task.pd, FG_RADIO_AUDIO_CONTROL_VA, seL4_AllRights, ram_attrs));
    }
#endif
    for (unsigned k = 0; k < d.pieces; k++) {
      check(seL4_ARM_Page_Unmap(d.frame + k));
      check(seL4_ARM_Page_Map(d.frame + k, t->pd, d.va + ((seL4_Word)k << d.piece_bits),
                              rights, attrs));
    }
#ifdef FOGONA_WLAN_LOADER
    if (d.id == OPEN_RT && d.va >= NET_PAGES && d.va < NET_PAGES_END) {
      for (unsigned k = 0; k < d.pieces; ++k) {
        seL4_CPtr copy = next_slot++;
        check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                              seL4_CapInitThreadCNode, d.frame + k, SEL4_DEPTH, seL4_AllRights));
        check(seL4_ARM_Page_Map(copy, procs[RADIO].task.pd,
                                0x0b000000u + d.va - 0x09400000u + (k << d.piece_bits),
                                seL4_AllRights, ram_attrs));
      }
    }
#endif
    if (d.pa == FG_PA_OPEN_LOG) {
      seL4_CPtr copy = next_slot++;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, d.frame, SEL4_DEPTH, seL4_CanRead));
      check(seL4_ARM_Page_Map(copy, bootstrap.pd, FG_VA_OPEN_LOG, seL4_CanRead, ram_attrs));
      fg_open_log_mapped = 1;
    }
    if (d.pa == FG_PA_BT_DIAG) {
      seL4_CPtr copy = next_slot++;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, d.frame, SEL4_DEPTH, seL4_CanRead));
      check(seL4_ARM_Page_Map(copy, bootstrap.pd, FG_VA_BT_DIAG, seL4_CanRead, ram_attrs));
      fg_bt_diag_mapped = 1;
    }
    if (d.pa == FG_PA_TOUCH_MBOX) {
      seL4_CPtr copy = next_slot++;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, d.frame, SEL4_DEPTH, seL4_AllRights));
      check(seL4_ARM_Page_Map(copy, bootstrap.pd, FG_VA_TOUCH_MBOX, seL4_AllRights, ram_attrs));
      fg_touch_mbox_mapped = 1;
    }
  }
  fg_wire_stage = 5;
}

/* 2.0 GiB Open Runtime app RAM pool (a Vulkan image: 1888 MiB) in 6 power-of-two pieces
 * matching runtime/open/pages.rs BOARD_POOL_BITS_FOGONA (PROCMGR_BITS=20):
 * piece 0 holds all three heaps (<= 256 MiB); piece 5 holds the unpacked /apps
 * image at the top. Each piece sits in its own seL4 device-untyped window in
 * strictly ascending order relative to every other Fogona mapping. */
static const struct {
  seL4_Word pa;
  unsigned bits;
} fg_pool[] = {
  {0x0e0000000ull, 28},
  {0x080000000ull, 29},
#ifdef FOGONA_VULKAN
  {0x0c8000000ull, 26},
  {0x0cc000000ull, 25},
#else
  {0x0c8000000ull, 27},
  {0x0d8000000ull, 27},
#endif
  {0x100000000ull, 29},
  {0x120000000ull, 29},
};

static void fogona_open_memory(struct task *t) {
#ifdef FOGONA_GPU_GOVERNOR
  /* One page the supervisor writes and the GPU service may only read. */
  if(!procs[GPU].task.pd)stop();
  __atomic_store_n(&fg_gc_page,(volatile unsigned *)0,__ATOMIC_RELEASE);
  seL4_CPtr ceiling_page=create(ram,seL4_ARM_SmallPageObject);
  map_shared(ceiling_page,&bootstrap,FG_GC_SUP_VA,seL4_AllRights);
  map_shared(ceiling_page,&procs[GPU].task,FG_GC_GPU_VA,seL4_CanRead);
  memset((void *)FG_GC_SUP_VA,0,PAGE);
  /* The timekeeper is already running and is the only writer from here. */
  __atomic_store_n(&fg_gc_page,(volatile unsigned *)FG_GC_SUP_VA,__ATOMIC_RELEASE);
#endif

  /* Power publishes gauge + charger telemetry; bootstrap writes word 16 (USB host configured). */
  seL4_CPtr gauge = create(ram, seL4_ARM_SmallPageObject);
  map_shared(gauge, &procs[POWER].task, 0x09015000u, seL4_AllRights);
  map_shared(gauge, &bootstrap, 0x0e00c000u, seL4_AllRights);
  fg_power_sample = (volatile unsigned *)0x0e00c000u;
  fg_power_sample[16] = fg_usb_configured;
  __asm__ volatile("dsb sy" ::: "memory");
#ifdef FOGONA_DAILY_AUDIO
  map_shared(gauge, &procs[AUDIO].task, 0x09020000u, seL4_CanRead);
  /* Radio owns ADSP SMEM GLINK and publishes live SNS accel samples here. */
  seL4_CPtr accel_page = create(ram, seL4_ARM_SmallPageObject);
  if (procs[RADIO].task.pd)
    map_shared(accel_page, &procs[RADIO].task, FG_RADIO_ACCEL_SAMPLE_VA, seL4_AllRights);
  map_shared(accel_page, &procs[POWER].task, 0x0901a000u, seL4_CanRead);
  map_shared(accel_page, &bootstrap, 0x0e00d000u, seL4_CanRead);
  fg_accel_sample = (volatile const unsigned *)0x0e00d000u;
#endif
  /* Read-only USB phase and, in host builds, serial replies. */
  seL4_CPtr usb_status = create(ram, seL4_ARM_SmallPageObject);
  map_shared(usb_status, &bootstrap, 0x0e007000u, seL4_AllRights);
  map_shared(usb_status, t, 0x09b10000u, seL4_CanRead);
  fg_usb_public_phase = (volatile unsigned *)0x0e007000u;
  // Word zero is USB phase. Optional host replies start at word 256.
  vr_connect(fg_usb_public_phase + VR_USB_WORD);
  /* Installs over USB (fogona-host bundle-push): a control page and a 64 KiB
   * data window, filled here by endpoint 0's DMA and read by the Open Runtime
   * at 0x09500000 (runtime/open/mod.rs `usb_installs`), as USB Diagnostics
   * fills them on the G Pure. The socket pages also listed at 0x09500000 go
   * to the network bridge (net_task), not the Open Runtime. */
  /* The control page is RAM; endpoint 0 fills the 16 data pages, USB's
   * fixed install window (FG_DMA_USB_INSTALL_PA, carved above). */
  seL4_CPtr install_control = create(ram, seL4_ARM_SmallPageObject);
  map_shared(install_control, &bootstrap, FG_VA_INSTALL, seL4_AllRights);
  map_shared(install_control, t, 0x09500000u, seL4_AllRights);
  for (unsigned i = 0; i < 16u; i++) {
    map_shared(fg_usb_install_frames + i, &bootstrap, FG_VA_INSTALL + (i + 1u) * PAGE, seL4_AllRights);
    map_shared(fg_usb_install_frames + i, t, 0x09501000u + i * PAGE, seL4_AllRights);
    fg_install_pa[i] = FG_DMA_USB_INSTALL_PA + i * PAGE;
  }
  memset((void *)FG_VA_INSTALL, 0, 17u * PAGE);
  fg_dcache_flush(FG_VA_INSTALL, FG_VA_INSTALL + 17u * PAGE);
  fg_install_mapped = 1;
  fg_bar(4, tk_ready ? 0xff38df82u : 0xffffd030u); /* green if tk_ready=1, yellow if tk_ready=0 */
  fg_wire_stage = 6;
  mapping = t;
  /* Map /apps (initfs.cpio) at 0x10000000 RO + Cacheable (6 x 16 MiB = 96 MiB). */
  for (unsigned off = 0; off < 0x06000000u; off += 0x01000000u) {
    map_device_rights(FG_PA_APPS + off, 0x10000000u + off, 24, seL4_CanRead);
    for (unsigned k = 0; k < WINDOW_COUNT; k++) {
      check(seL4_ARM_Page_Unmap(WINDOW_FIRST + k));
      check(seL4_ARM_Page_Map(WINDOW_FIRST + k, t->pd,
                              0x10000000u + off + ((seL4_Word)k << window_bits),
                              seL4_CanRead, seL4_ARM_PageCacheable | seL4_ARM_ExecuteNever));
    }
  }
  /* 16 MiB with the three compositor surfaces follow the 96 MiB initfs window. */
  open_surface(FG_PA_APPS + 0x06000000u, 0);
  open_surface(FG_PA_APPS + 0x06800000u, 1);
  /* The app RAM pool in 6 pieces (matches BOARD_POOL_BITS_FOGONA, PROCMGR_BITS=20). */
  for (unsigned i = 0; i < sizeof(fg_pool) / sizeof(fg_pool[0]); i++)
    give_pm(PM_SLOT_POOL + i, device_untyped(fg_pool[i].pa, fg_pool[i].bits));
#ifdef FOGONA_VULKAN
  /* The foreground game's mesh lease. These tails are not in fg_pool:
   * [ce000000,d0000000) follows piece 3 in the c8000000 device untyped;
   * [d8000000,e0000000) is a separate, aligned device-untyped window.
   * Both must be consumed here, before any later high-DRAM GPU mappings.
   * Only GPU owns these frame caps and their uncached, execute-never CPU
   * mappings. No lease page is granted to Open Runtime or the app pool.
   * 80 x 2 MiB pages make a contiguous CPU VA [14000000,1e000000).
   * vm_page_map creates the AArch64 page-table levels on demand. */
  if (!procs[GPU].task.pd) stop();
  mapping = &procs[GPU].task;
  for (unsigned off = 0; off < 0x02000000u; off += 0x00200000u)
    map_device_rights(0xce000000u + off, 0x14000000u + off, 21, seL4_AllRights);
  for (unsigned off = 0; off < 0x08000000u; off += 0x00200000u)
    map_device_rights(0xd8000000u + off, 0x16000000u + off, 21, seL4_AllRights);
  mapping = t;
#endif
  fg_wire_stage = 7;
  fg_bar(5, 0xff38df82u);
}

static void fogona_camera_frame(unsigned off, seL4_Word frame_va, unsigned frame_bits, seL4_CPtr *frame_out) {
  seL4_ARM_VMAttributes cache_attrs = seL4_ARM_PageCacheable | seL4_ARM_ExecuteNever;
  device(CAMERA, FG_PA_CAMERA + off, frame_va, frame_bits);
  seL4_CPtr saved = WINDOW_FIRST;
  for (unsigned k = 0; k < WINDOW_COUNT; k++) {
    check(seL4_ARM_Page_Unmap(saved + k));
    check(seL4_ARM_Page_Map(saved + k, procs[CAMERA].task.pd, frame_va + k * WINDOW_STEP,
                            seL4_AllRights, cache_attrs));
  }
  if (off + (1u << frame_bits) == 0x400000u) {
    /* Map 12 MiB cacheable TFE0 RDI0 DMA target (0xf0400000..0xf0ffffff) into CAMERA at 0x0b400000
     * (holds both rear S5KJNS 2.8 MiB and front OV08F 10 MiB RAW10 frames) and hand its 6 x 2 MiB
     * frame caps to CAMERA at slots 8..13 for page_invalidate(). */
    for (unsigned d = 0; d < 0xc00000u; d += (1u << frame_bits)) {
      device(CAMERA, FG_PA_CAMERA + 0x400000u + d, 0x0b400000u + d, frame_bits);
      seL4_CPtr dma_cap = WINDOW_FIRST;
      for (unsigned k = 0; k < WINDOW_COUNT; k++) {
        check(seL4_ARM_Page_Unmap(dma_cap + k));
        check(seL4_ARM_Page_Map(dma_cap + k, procs[CAMERA].task.pd, 0x0b400000u + d + k * WINDOW_STEP,
                                seL4_AllRights, cache_attrs));
      }
      check(seL4_CNode_Copy(procs[CAMERA].task.caps, 8u + (d >> frame_bits), CAP_BITS,
                            seL4_CapInitThreadCNode, dma_cap, SEL4_DEPTH, seL4_AllRights));
    }
  }
  *frame_out = saved;
}

static void fogona_display_map(void) {
  fg_wire_stage = 8;
  /* Display's view of scanout: Device memory, both page-flipped buffers (the MDSS flips
   * between them on its VSync; services/display/process.rs). The cached view the single
   * buffer had for a while (Faceplate round four) is not used with the flips. */
  const seL4_ARM_VMAttributes fb_attrs = seL4_ARM_ExecuteNever;
  /* Share first 64 KiB of framebuffer already mapped at FG_VA_FB_TOP into Display. */
  struct task *disp = &procs[DISPLAY].task;
  if (disp->pd) {
    seL4_CPtr disp_status = create(ram, seL4_ARM_SmallPageObject);
    map_shared(disp_status, disp, 0x09811000u, seL4_AllRights);
    map_shared(disp_status, &bootstrap, FG_VA_DISPLAY_STATUS, seL4_CanRead);
    fg_disp_status = (volatile const unsigned *)FG_VA_DISPLAY_STATUS;
    fg_disp_status_mapped = 1;
  }
  for (unsigned k = 0; k < fg_fb_count; k++) {
    seL4_CPtr copy = next_slot++;
    check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                          seL4_CapInitThreadCNode, fg_fb_first + k, SEL4_DEPTH, seL4_AllRights));
    check(seL4_ARM_Page_Map(copy, disp->pd, 0x08000000u + k * fg_fb_step,
                            seL4_AllRights, fb_attrs));
  }
  /* Remaining MDSS scanout framebuffer at 0x5c010000.. (720x1600x4 BGRA8888).
   * Map into bootstrap (uncached, for USB screenshots at FG_VA_FB_TOP) and share into Display. */
  for (unsigned off = 65536u; off < 720u * 1600u * 4u; off += 65536u) {
    device(0, FG_PA_FB + off, FG_VA_FB_TOP + off, 16);
    for (unsigned k = 0; k < WINDOW_COUNT; k++) {
      seL4_CPtr copy = next_slot++;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, WINDOW_FIRST + k, SEL4_DEPTH, seL4_AllRights));
      check(seL4_ARM_Page_Map(copy, disp->pd, 0x08000000u + off + k * WINDOW_STEP,
                              seL4_AllRights, fb_attrs));
    }
  }
  /* Second scanout buffer at 0x5c600000..0x5ca6ffff (4.5 MiB, double-buffered MDSS flip). */
  for (unsigned off = 0u; off < 720u * 1600u * 4u; off += 65536u) {
    device(0, FG_PA_FB1 + off, FG_VA_FB1_TOP + off, 16);
    for (unsigned k = 0; k < WINDOW_COUNT; k++) {
      seL4_CPtr copy = next_slot++;
      check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                            seL4_CapInitThreadCNode, WINDOW_FIRST + k, SEL4_DEPTH, seL4_AllRights));
      check(seL4_ARM_Page_Map(copy, disp->pd, 0x08800000u + off + k * WINDOW_STEP,
                              seL4_AllRights, seL4_ARM_ExecuteNever));
    }
  }
  fg_fb1_top_mapped = 1;
  /* Map the 64 KiB pstore console log AFTER 0x5c000000 (strictly ascending PA). */
  device(0, FG_PA_LOG, FG_VA_LOG, 16);
  if (fg_trace->magic == FG_TRACE_MAGIC &&
      (fg_trace->version == 1 || fg_trace->version == FG_TRACE_VERSION))
    fg_previous = *fg_trace;
  else
    fg_previous = (struct fg_trace){0};
  unsigned previous_kind = fg_note_take(fg_pending, fg_previous.epoch);
  if (fg_previous.magic == FG_TRACE_MAGIC && previous_kind && !vr_last.serial) {
    vr_last = (struct vr_note){.serial = 2, .kind = previous_kind};
    vr_publish(vr_page, &vr_last);
  }
  fg_trace->magic = 0;
  fg_trace->version = FG_TRACE_VERSION;
  fg_trace->tk = fg_trace->usb = fg_trace->enter = fg_trace->exit = 0;
  fg_trace->modem = fg_trace->stage = fg_trace->console_bytes = 0;
  fg_trace->epoch = fg_previous.epoch + 1;
  fg_trace->usb_phase = FG_USB_UNSTARTED;
  fg_trace->usb_reset = fg_trace->usb_connect = fg_trace->usb_setup = 0;
  fg_trace->usb_cmd_error = 0;
  fg_trace->wire_stage = 9;
  __asm__ volatile("dsb sy" ::: "memory");
  fg_trace->magic = FG_TRACE_MAGIC;
  fg_log_mapped = 1;
#ifdef FOGONA_GPU
  /* Map the GPU's DRAM uncached into the GPU service after Camera
   * (0xf0000000..0xf0ffffff), strictly ascending: 0xf1000000..0xf1ffffff here and
   * its buffer pool 0xf2c00000..0xf3ffffff below, around the Fingerprint service's
   * 0xf2000000..0xf2bfffff, which the GPU service never maps. The 4 KiB handoff
   * page (0xf103f000) is shared RO into bootstrap for USB diagnostics. */
  if (procs[GPU].task.pd) {
    mapping = &procs[GPU].task;
    for (unsigned off = 0; off < 0x40000u; off += PAGE) {
      map_device_rights(0xf1000000u + off, GPU_DRAM_VA + off, 12, seL4_AllRights);
      if (0xf1000000u + off == FG_PA_GPU_HANDOFF) {
        seL4_CPtr copy = next_slot++;
        check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH,
                              seL4_CapInitThreadCNode, WINDOW_FIRST, SEL4_DEPTH, seL4_CanRead));
        check(seL4_ARM_Page_Map(copy, bootstrap.pd, FG_VA_GPU_HANDOFF,
                                seL4_CanRead, seL4_ARM_ExecuteNever));
        fg_gpu_mapped = 1;
      }
    }
    for (unsigned off = 0x40000u; off < 0x200000u; off += 0x10000u)
      map_device_rights(0xf1000000u + off, GPU_DRAM_VA + off, 16, seL4_AllRights);
    for (unsigned off = 0x200000u; off < 0x1000000u; off += 0x200000u)
      map_device_rights(0xf1000000u + off, GPU_DRAM_VA + off, 21, seL4_AllRights);
  } else {
    mapping = &bootstrap;
    map_device_rights(FG_PA_GPU_HANDOFF, FG_VA_GPU_HANDOFF, 12, seL4_CanRead);
    fg_gpu_mapped = 1;
  }
#endif
#ifdef FOGONA_FP_SERVICE
  if (procs[FINGERPRINT].task.pd) {
    /* Carve and map strictly ascending PA inside [0xf0000000, 0xf4000000) after
     * Camera (0xf0000000..0xf0ffffff), between the GPU's 0xf1000000..0xf1ffffff and
     * its buffer pool at 0xf2c00000..0xf3ffffff, below kernel RAM at 0xf4000000:
     *   0xf2000000..0xf23fffff (4 MiB RO cacheable): signed fpctzapp.fpta staged by loader
     *   0xf2400000..0xf2bfffff (8 MiB RW uncached):  SHMBridge DMA region */
    fg_fp_count = 0;
    fg_fp_carve(FG_PA_FP_TA, 0x0a000000u, 0x00400000u,
                seL4_CanRead, seL4_ARM_PageCacheable | seL4_ARM_ExecuteNever);
    fg_fp_carve(FG_PA_FP_SHM, 0x0b000000u, 0x00800000u,
                seL4_AllRights, seL4_ARM_ExecuteNever);
    for (unsigned i = 0; i < fg_fp_count; ++i) {
      for (unsigned j = 0; j < fg_fp_windows[i].count; ++j) {
        seL4_CPtr frame = fg_fp_windows[i].first + j;
        unsigned va = fg_fp_windows[i].va + (j << fg_fp_windows[i].bits);
        check(seL4_ARM_Page_Unmap(frame));
        check(seL4_ARM_Page_Map(frame, procs[FINGERPRINT].task.pd, va,
                                fg_fp_windows[i].rights, fg_fp_windows[i].attrs));
      }
    }
  }
#endif
#ifdef FOGONA_GPU
  if (procs[GPU].task.pd) {
    mapping = &procs[GPU].task;
    for (unsigned off = 0x1c00000u; off < 0x3000000u; off += 0x200000u)
      map_device_rights(0xf1000000u + off, GPU_DRAM_VA + off, 21, seL4_AllRights);
  }
#endif
  fg_wire_stage = 9;
  fg_bar(6, 0xff38df82u);
}

#ifdef FOGONA_WLAN_LOADER
static void fogona_start_modem(void) {
  static bool attempted;
  if (generation > 1) {
    /* Before any service runs: see FG_WLAN_LEFT. The word at 512 is the DSP
     * link's `ready` (audio_glink.h). */
    fg_wlan_status->ready = FG_WLAN_LEFT;
    *(volatile unsigned *)((unsigned long)fg_wlan_status + 512u) = 0;
    __asm__ volatile("dsb sy" ::: "memory");
    return;
  }
  if (attempted || fg_wlan_status->ready != FG_WLAN_PREPARED) return;
  attempted = true;
  seL4_ARM_SMCContext args = {.x0 = 0x42000205u, .x1 = 1, .x2 = 4};
  seL4_ARM_SMCContext reply = {0};
  seL4_Error err;
  for (unsigned attempt = 0; attempt < 32; ++attempt) {
    err = seL4_ARM_SMC_Call(seL4_CapSMC, &args, &reply);
    if (err || reply.x0 != 1) break;
    args.x0 = 1;
    args.x6 = reply.x6;
  }
  fg_wlan_status->detail = err ? (unsigned)err : (unsigned)reply.x0;
  fg_wlan_status->ready = !err && !reply.x0 && !reply.x1 ? FG_WLAN_READY : 0;
}
#endif

static void fogona_usb_start(void) {
  fg_usb_notify = tk_make(seL4_NotificationObject);
  fg_usb_thread = tk_make(seL4_TCBObject);
  if (!fg_usb_thread || !fg_usb_notify) stop();
  check(seL4_TCB_Configure(fg_usb_thread, 0, seL4_CapInitThreadCNode, 0,
                           seL4_CapInitThreadVSpace, 0, 0, fg_reset_ipc));
  if (tk_thread) check(seL4_TCB_SetIPCBuffer(tk_thread, FG_TK_IPC, fg_reset_ipc));
  /* Timekeeper setup has finished; teardown suspends USB before stopping it. */
  check(seL4_TCB_SetPriority(fg_usb_thread, seL4_CapInitThreadTCB,
                            fg_usb_priority(tk_ready, TK_GUARD_PRIORITY)));
  seL4_UserContext regs = {.pc = (seL4_Word)fg_usb_main,
                           .sp = (seL4_Word)(fg_usb_stack + sizeof(fg_usb_stack))};
  fg_boot_start = vm_counter();
#if VIOLET_FOGONA_TIMEOUT_SEC > 0
  /* Keep timed boots recoverable if a bus stall stops the CPU timer. The
   * timekeeper serves it from here, with a shorter bite than the loader's. */
  fg_wdt[2] = 0;
  fg_wdt[1] = 1;
  fg_wdt[4] = 8 * 32765;
  fg_wdt[5] = 12 * 32765;
  fg_wdt[2] = 1;
  if (fg_wdt[2] & 1) fg_trial_pet = fg_boot_start;
#endif

  fg_wire_stage = 10;
  fg_trace->wire_stage = 10;
  fg_bar(8, 0xff38df82u);
  check(seL4_TCB_WriteRegisters(fg_usb_thread, 1, 0, sizeof(regs) / sizeof(seL4_Word), &regs));
}

static void fogona_usb_stop(void) {
  if (fg_usb_thread) {
    if (fg_usb_ready) {
      fg_wr32(FG_R_DCTL, fg_rd32(FG_R_DCTL) & ~(1u << 31));
      fg_usb_ready = 0;
    }
    seL4_TCB_Suspend(fg_usb_thread);
#ifdef FOGONA_USB_HOST
    if (fg_host_started) {
      unsigned op = 0x0e080000u + (fg_rd32(0x0e080000u) & 255u);
      fg_wr32(op, 0);
      if (!fg_usb_wait_bits(op + 4, 1, 1)) stop();
      fg_usb_update(FG_R_GCTL, 3u << 12, 2u << 12);
      fg_host_started = 0;
    }
#endif
    fg_usb_thread = 0;
    fg_usb_notify = 0;
  }
}
