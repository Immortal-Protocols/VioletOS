#pragma once

/* Radio virtual addresses for its two shared control pages. Socket pages
 * occupy 0x0b000000 through at most 0x0b2fffff (sockets.c MAX_EXTENT). */
#define FG_RADIO_AUDIO_CONTROL_VA  0x0b300000u
#define FG_RADIO_ACCEL_SAMPLE_VA   0x0b301000u

/* Physical addresses, mapped identically within the Radio process where
 * applicable. SMMU programming and secure assignments stay in the loader. */
#define FG_WLAN_SMEM           0x46000000u
#define FG_WLAN_LOCK           0x00343000u
#define FG_WLAN_RPM            0x045f0000u
#define FG_WLAN_DOORBELL       0x0f111000u
#define FG_WLAN_CE             0x0ca40000u
#define FG_WLAN_RMTFS          0xc5c01000u
#define FG_WLAN_RMTFS_BYTES    0x200000u
#define FG_WLAN_DMA            0xc6600000u
#define FG_WLAN_HANDOFF        0xc6802000u
#define FG_WLAN_EFS            0xc6a00000u
#define FG_WLAN_FS_BYTES       0x280000u
#define FG_WLAN_FSC_BYTES      0x20000u
#define FG_WLAN_EFS_BYTES      (2 * FG_WLAN_FS_BYTES + FG_WLAN_FSC_BYTES)
#define FG_WLAN_FIRMWARE       0xc7000000u
#define FG_WLAN_FW_BYTES       0x800000u
#define FG_WLAN_PREPARED       0x50524550u
#define FG_WLAN_READY          0x574c414eu

#ifndef __ASSEMBLER__
#include <stdint.h>
#include "scan_timing.h"

struct FgWlanBlob {
    uint32_t offset, size;
};

enum { FG_WLAN_FSG, FG_WLAN_DSP, FG_WLAN_BOARD, FG_WLAN_REGDB, FG_WLAN_BLOBS };

enum FgWifiEvent { FG_SCAN_OK = 1, FG_SCAN_FAIL, FG_LINK_LOST, FG_STOP_TIMEOUT,
                   FG_GROUP_REPLY_SUBMITTED, FG_AUTH_FAIL, FG_DHCP_OK, FG_DHCP_FAIL, FG_TRANSPORT_LOST };
/* A terminal GLINK receive outcome is the low word of FG_TRANSPORT_LOST.
 * Older Radio builds published zero for every such event. */
enum FgTransportOutcome {
    FG_TRANSPORT_RUNNING = 0,
    FG_TRANSPORT_CHANNEL_CLOSED = 1,
    FG_TRANSPORT_UNKNOWN_CONTROL = 2,
    FG_TRANSPORT_INVALID_LENGTH = 3,
};
struct FgWifiEventRecord { uint32_t ms, code, detail; };
struct FgWifiTotals {
    uint32_t scan_ok, scan_fail, link_lost, auth_fail, dhcp_ok, dhcp_fail, transport_lost;
    uint32_t beacons, tx_submitted, tx_busy, tx_no_ack, rx_delivered, rx_queue_full, tx_slots;
    uint32_t assoc_fail, eapol_m1, eapol_ok, eapol_fail, peer_disconnect, kickout, key_install_fail;
    uint32_t keepalive_capability, keepalive_submissions, keepalive_interval;
    uint32_t link_sample;
    uint64_t last_scan_sample;
    uint32_t gtk_install_seen;
    uint32_t rx_wpa2_ccmp_confirmed, rx_wpa2_unclassified, rx_wpa2_rejected;
};
struct FgWlanHandoff {
    uint32_t ready, stage;
    uint64_t detail;
    struct FgWlanBlob blobs[FG_WLAN_BLOBS];
    uint32_t efs_bytes[3];
    uint8_t seed[64];
    char last_event[64];
    uint32_t poll_enter, poll_exit, modem_sampled, modem_state, modem_changes;
    uint32_t audio_blocks, audio_frames, audio_errors, audio_peak, audio_volume;
    uint32_t codec_ready, jack_sample, headphone_on, hp_wcd_irq, hp_lane, mic_frames, mic_error, mic_peak, mic_mode, audio_request, audio_serial, mic_lane, mic_band[6];
    uint32_t wifi_head, wifi_rekeys, wifi_reason, wifi_stop_failures;
    struct FgWifiEventRecord wifi_events[16];
};

// The audio DSP link occupies the region beginning at byte 512 of this page.
#define FG_WIFI_TOTALS_OFFSET 1024u
_Static_assert(sizeof(struct FgWlanHandoff) <= 512, "WLAN header overlaps audio link");
_Static_assert(FG_WIFI_TOTALS_OFFSET + sizeof(struct FgWifiTotals) <= 4096, "Wi-Fi totals exceed handoff page");
static inline volatile struct FgWifiTotals *fg_wifi_totals(volatile struct FgWlanHandoff *header)
{
    return (volatile struct FgWifiTotals *)((uintptr_t)header + FG_WIFI_TOTALS_OFFSET);
}
#ifdef FOGONA_RADIO
void fg_wifi_event(unsigned code, unsigned detail);
#endif
static inline const uint8_t *fg_wlan_blob(unsigned id)
{
    const struct FgWlanHandoff *handoff = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    return (const uint8_t *)(uintptr_t)(FG_WLAN_FIRMWARE + handoff->blobs[id].offset);
}

static inline unsigned fg_wlan_blob_size(unsigned id)
{
    const struct FgWlanHandoff *handoff = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    return handoff->blobs[id].size;
}
#endif
