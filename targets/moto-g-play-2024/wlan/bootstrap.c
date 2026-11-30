#include "memory.h"

typedef void (*Logger)(const char *, unsigned long);
extern unsigned long read_counter(void), read_cntfrq(void);
extern const uint8_t rfs_fsg_blob[], rfs_fsg_blob_end[];
extern const uint8_t wlan_dsp_blob[], wlan_dsp_blob_end[];
extern const uint8_t wlan_board_blob[], wlan_board_blob_end[];
extern const uint8_t wlan_regdb_blob[], wlan_regdb_blob_end[];

static volatile uint32_t *word(unsigned long address)
{
    return (volatile uint32_t *)address;
}

static void fence(void) { __asm__ volatile("dsb sy" ::: "memory"); }
static void dma_write(unsigned long address, unsigned value) { *word(address) = value; fence(); }
static void wlan_word64(unsigned long address, unsigned long value)
{
    *(volatile unsigned long *)address = value;
    fence();
}

enum {
    WLAN_SMMU = 0x0c600000,
    WLAN_DMA_PA = FG_WLAN_DMA,
    WLAN_DMA_IOVA = 0xa0000000u,
    WLAN_DMA_BYTES = 0x200000,
    WLAN_DMA_L1 = 0xc6800000,
    WLAN_DMA_L2 = 0xc6801000,
};
static unsigned wlan_context_base;
#include "wlan_dma.inc"

enum { AP_WDT = 0x0f017000, AP_WDT_HZ = 32765 };
static int arm_ap_watchdog(void)
{
    if (*word(AP_WDT + 8)) return 0;
    dma_write(AP_WDT + 4, 1);
    dma_write(AP_WDT + 16, 8 * AP_WDT_HZ);
    dma_write(AP_WDT + 20, 12 * AP_WDT_HZ);
    dma_write(AP_WDT + 8, 1);
    return *word(AP_WDT + 8) & 1;
}
static void disarm_ap_watchdog(void) { dma_write(AP_WDT + 8, 0); }

void live_usb_poll(void) {}

#define fs1 ((uint8_t *)(uintptr_t)FG_WLAN_EFS)
#define fs2 (fs1 + FG_WLAN_FS_BYTES)
#define fsc (fs2 + FG_WLAN_FS_BYTES)
static unsigned rfs_sizes[3];
#include "efs-stock-ufs.inc"

static unsigned be32(const uint8_t *p)
{
    return (unsigned)p[0] << 24 | (unsigned)p[1] << 16 | (unsigned)p[2] << 8 | p[3];
}

/* Fogona ABL supplies /chosen/rng-seed. Consume it before entering seL4 and
 * leave the copy only in the private Radio handoff page. */
static int boot_seed(uint8_t *fdt, volatile uint8_t *out)
{
    if ((uintptr_t)fdt < 0x40000000ul || (uintptr_t)fdt >= 0x50000000ul ||
        be32(fdt) != 0xd00dfeedu)
        return 0;
    unsigned size = be32(fdt + 4), structure = be32(fdt + 8), strings = be32(fdt + 12);
    unsigned string_size = be32(fdt + 32), struct_size = be32(fdt + 36);
    if (size < 40 || size > 4 * 1024 * 1024 || structure > size ||
        struct_size > size - structure || strings > size || string_size > size - strings)
        return 0;
    uint8_t *p = fdt + structure, *end = p + struct_size;
    unsigned depth = 0, chosen = 0;
    while ((unsigned long)(end - p) >= 4) {
        unsigned tag = be32(p);
        p += 4;
        if (tag == 1) {
            unsigned len = 0;
            while (p + len < end && p[len]) ++len;
            unsigned aligned = (len + 4) & ~3u;
            if (aligned > (unsigned long)(end - p)) return 0;
            ++depth;
            if (depth == 2 && len == 6 && p[0]=='c' && p[1]=='h' && p[2]=='o' &&
                p[3]=='s' && p[4]=='e' && p[5]=='n') chosen = 1;
            p += aligned;
        } else if (tag == 2) {
            if (!depth) return 0;
            if (depth == 2) chosen = 0;
            --depth;
        } else if (tag == 3) {
            if ((unsigned long)(end - p) < 8) return 0;
            unsigned len = be32(p), name = be32(p + 4);
            p += 8;
            if (len > (unsigned long)(end - p) || ((len + 3) & ~3u) > (unsigned long)(end - p))
                return 0;
            static const char required[] = "rng-seed";
            const uint8_t *property = name <= string_size && sizeof(required) <= string_size - name
                                      ? fdt + strings + name : 0;
            unsigned match = 0;
            if (property)
                while (match < sizeof(required) && property[match] == required[match]) ++match;
            if (chosen && depth == 2 && match == sizeof(required) && len >= 64) {
                unsigned bits = 0, different = 0;
                for (unsigned i = 0; i < 64; ++i) {
                    bits |= p[i];
                    different |= p[i] ^ p[0];
                }
                if (!bits || !different) return 0;
                for (unsigned i = 0; i < 64; ++i) out[i] = p[i];
                for (unsigned i = 0; i < len; ++i) ((volatile uint8_t *)p)[i] = 0;
                return 1;
            }
            p += (len + 3) & ~3u;
        } else if (tag != 4) {
            return 0;
        }
    }
    return 0;
}

int fg_wlan_prepare(uint8_t *fdt, Logger log_value)
{
    volatile struct FgWlanHandoff *state = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    if (!arm_ap_watchdog()) return 0;
    int dma = wlan_dma_context(log_value);
    disarm_ap_watchdog();
    if (!dma || !snapshot_modem_efs(log_value)) return 0;
    const uint8_t *const starts[] = {rfs_fsg_blob, wlan_dsp_blob, wlan_board_blob, wlan_regdb_blob};
    const uint8_t *const ends[] = {rfs_fsg_blob_end, wlan_dsp_blob_end, wlan_board_blob_end, wlan_regdb_blob_end};
    unsigned used = 0;
    for (unsigned i = 0; i < FG_WLAN_BLOBS; ++i) {
        unsigned long size = ends[i] - starts[i];
        if (!size || size > FG_WLAN_FW_BYTES - used) return 0;
        volatile uint8_t *to = (void *)(uintptr_t)(FG_WLAN_FIRMWARE + used);
        for (unsigned j = 0; j < size; ++j) to[j] = starts[i][j];
        state->blobs[i].offset = used;
        state->blobs[i].size = size;
        used += size;
    }
    for (unsigned i = 0; i < 3; ++i) state->efs_bytes[i] = rfs_sizes[i];
    volatile uint64_t *dma_buffer = (void *)(uintptr_t)FG_WLAN_DMA;
    for (unsigned i = 0; i < WLAN_DMA_BYTES / 8; ++i) dma_buffer[i] = 0;
    int seeded = boot_seed(fdt, state->seed);
    log_value("wlan: boot entropy available ", seeded);
    return seeded;
}
