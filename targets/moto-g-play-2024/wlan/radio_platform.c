#include "memory.h"
#include <bearssl.h>

typedef uint32_t u32;
typedef uint64_t u64;

extern void delay_ms(unsigned);
extern void fg_firmware_servers(const struct FgWlanHandoff *);

static struct FgWlanHandoff *const handoff = (void *)(uintptr_t)FG_WLAN_HANDOFF;
static br_hmac_drbg_context rng;

unsigned long read_counter(void)
{
    /* Cortex-A73 Erratum 858921 (SM6225 BIG core 3): dual-read rollover guard. */
    unsigned long a, b;
    __asm__ volatile("isb; mrs %0, cntvct_el0; mrs %1, cntvct_el0" : "=r"(a), "=r"(b));
    return (((a ^ b) >> 32) & 1ul) ? a : b;
}

unsigned long read_cntfrq(void)
{
    unsigned long frequency;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(frequency));
    return frequency;
}

static u32 rd32(u64 address)
{
    return *(volatile u32 *)(uintptr_t)address;
}

static void wr32(u64 address, u32 value)
{
    *(volatile u32 *)(uintptr_t)address = value;
    __asm__ volatile("dsb sy" ::: "memory");
}

void live_usb_poll(void) { delay_ms(1); }

void fg_radio_log(const char *event, unsigned long detail)
{
    volatile struct FgWlanHandoff *state = handoff;
    unsigned i = 0;
    for (; i + 1 < sizeof(state->last_event) && event[i]; ++i)
        state->last_event[i] = event[i];
    state->last_event[i] = 0;
    state->detail = detail;
}

void fg_radio_stage(unsigned stage)
{
    ((volatile struct FgWlanHandoff *)handoff)->stage = stage;
}

#define live_modem_log fg_radio_log
#include "power.inc"

int fg_platform_init(void)
{
    if (handoff->ready != FG_WLAN_READY) return 0;
    for (unsigned i = 0; i < FG_WLAN_BLOBS; ++i) {
        struct FgWlanBlob blob = handoff->blobs[i];
        if (!blob.size || blob.offset >= FG_WLAN_FW_BYTES ||
            blob.size > FG_WLAN_FW_BYTES - blob.offset) return 0;
    }
    for (unsigned i = 0; i < 3; ++i) {
        unsigned maximum = i == 2 ? FG_WLAN_FSC_BYTES : FG_WLAN_FS_BYTES;
        if (!handoff->efs_bytes[i] || handoff->efs_bytes[i] > maximum) return 0;
    }
    br_hmac_drbg_init(&rng, &br_sha256_vtable, handoff->seed, sizeof(handoff->seed));
    volatile uint8_t *seed = handoff->seed;
    for (unsigned i = 0; i < sizeof(handoff->seed); ++i) seed[i] = 0;
    handoff->poll_enter = handoff->poll_exit = 0;
    handoff->modem_sampled = handoff->modem_state = handoff->modem_changes = 0;
    fg_firmware_servers(handoff);
    return 1;
}

int radio_random(uint8_t *out, size_t length)
{
    if (!rng.vtable) return -1;
    br_hmac_drbg_generate(&rng, out, length);
    return 0;
}
