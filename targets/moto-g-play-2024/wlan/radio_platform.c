#include "memory.h"
#ifndef FG_HOST_TEST
#include <bearssl.h>
#endif

typedef uint32_t u32;
typedef uint64_t u64;

extern void delay_ms(unsigned);
extern void fg_firmware_servers(const struct FgWlanHandoff *);

#ifndef FG_HOST_TEST
static struct FgWlanHandoff *const handoff = (void *)(uintptr_t)FG_WLAN_HANDOFF;
static br_hmac_drbg_context rng;
#else
static union {
    struct FgWlanHandoff wlan;
    uint8_t page[4096];
} host_handoff_storage;
static struct FgWlanHandoff *const handoff = &host_handoff_storage.wlan;
struct FgWlanHandoff *fg_host_handoff_ptr(void) { return handoff; }
extern unsigned long read_counter(void);
extern unsigned long read_cntfrq(void);
#endif

#ifndef FG_HOST_TEST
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
#endif

void live_usb_poll(void) { delay_ms(1); }

enum { FG_RADIO_LOG_CAP = 32 };
struct FgRadioLogEntry {
    uint32_t ms;
    uint32_t seq;
    uint64_t detail;
    char event[48];
};

static struct FgRadioLogEntry fg_log_ring[FG_RADIO_LOG_CAP];
static unsigned fg_log_seq;
static uint8_t fg_crash_pinned;

void fg_radio_log_pin_crash(const char *reason)
{
    volatile struct FgWlanHandoff *state = handoff;
    if (!reason || !reason[0]) {
        fg_crash_pinned = 0;
        return;
    }
    static const char prefix[] = "CRASH: ";
    unsigned p = 0;
    for (unsigned k = 0; prefix[k] && p + 1 < sizeof(state->last_event); ++k)
        state->last_event[p++] = prefix[k];
    for (unsigned k = 0; reason[k] && p + 1 < sizeof(state->last_event); ++k)
        state->last_event[p++] = reason[k];
    state->last_event[p] = 0;
    state->detail = 0x421u;
    fg_crash_pinned = 1;
}

void fg_radio_log(const char *event, unsigned long detail)
{
    volatile struct FgWlanHandoff *state = handoff;
    if (!fg_crash_pinned) {
        unsigned i = 0;
        for (; i + 1 < sizeof(state->last_event) && event[i]; ++i)
            state->last_event[i] = event[i];
        state->last_event[i] = 0;
        state->detail = detail;
    }

    unsigned long freq = read_cntfrq();
    uint32_t ms = freq >= 1000ul ? (uint32_t)(read_counter() / (freq / 1000ul)) : 0u;
    struct FgRadioLogEntry *slot = &fg_log_ring[fg_log_seq % FG_RADIO_LOG_CAP];
    slot->ms = ms;
    slot->seq = ++fg_log_seq;
    slot->detail = (uint64_t)detail;
    unsigned j = 0;
    for (; j + 1 < sizeof(slot->event) && event[j]; ++j)
        slot->event[j] = event[j];
    slot->event[j] = 0;
}

unsigned fg_radio_log_count(void)
{
    return fg_log_seq < FG_RADIO_LOG_CAP ? fg_log_seq : FG_RADIO_LOG_CAP;
}

int fg_radio_log_get(unsigned index_from_oldest, struct FgRadioLogEntry *out)
{
    unsigned stored = fg_radio_log_count();
    if (!out || index_from_oldest >= stored) return 0;
    unsigned oldest = fg_log_seq > FG_RADIO_LOG_CAP ? fg_log_seq - FG_RADIO_LOG_CAP : 0;
    *out = fg_log_ring[(oldest + index_from_oldest) % FG_RADIO_LOG_CAP];
    return 1;
}

void fg_wifi_event(unsigned code, unsigned detail)
{
    volatile struct FgWlanHandoff *s = handoff;
    unsigned head = s->wifi_head;
    s->wifi_events[head % 16] = (struct FgWifiEventRecord){
        read_counter() / (read_cntfrq() / 1000), code, detail
    };
    volatile struct FgWifiTotals *totals = fg_wifi_totals(s);
    switch (code) {
    case FG_SCAN_OK:        ++totals->scan_ok; break;
    case FG_SCAN_FAIL:      ++totals->scan_fail; break;
    case FG_LINK_LOST:      ++totals->link_lost; s->wifi_reason = detail; break;
    case FG_STOP_TIMEOUT:   ++s->wifi_stop_failures; break;
    case FG_GROUP_REPLY_SUBMITTED:    ++s->wifi_rekeys; break;
    case FG_AUTH_FAIL:      ++totals->auth_fail; break;
    case FG_DHCP_OK:        ++totals->dhcp_ok; break;
    case FG_DHCP_FAIL:      ++totals->dhcp_fail; break;
    case FG_TRANSPORT_LOST: ++totals->transport_lost; break;
    }
#if defined(__aarch64__) && !defined(FG_HOST_TEST)
    __asm__ volatile("dmb ishst" ::: "memory");
#else
    __atomic_thread_fence(__ATOMIC_RELEASE);
#endif
    s->wifi_head = head + 1;
}

void fg_wifi_signal(uint32_t channel, int32_t rssi)
{
    uint32_t magnitude = rssi < 0 && rssi >= -128 ? (uint32_t)-rssi : 0;
    fg_wifi_totals(handoff)->link_sample = (magnitude << 8) | channel;
}

unsigned fg_wifi_counts(uint32_t *rekeys, uint32_t *reason)
{
    volatile struct FgWlanHandoff *s = handoff;
    *rekeys = s->wifi_rekeys;
    *reason = s->wifi_reason;
    return fg_wifi_totals(s)->gtk_install_seen;
}

void fg_radio_stage(unsigned stage)
{
    ((volatile struct FgWlanHandoff *)handoff)->stage = stage;
}

#ifndef FG_HOST_TEST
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
    *fg_wifi_totals(handoff) = (struct FgWifiTotals){0};
    handoff->wifi_head = handoff->wifi_rekeys = handoff->wifi_reason = handoff->wifi_stop_failures = 0;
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
#endif
