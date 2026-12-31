#pragma once

/* Radio virtual addresses for its two shared control pages. Socket pages
 * occupy 0x0b000000 through at most 0x0bffffff (sockets.c MAX_EXTENT). */
#define FG_RADIO_AUDIO_CONTROL_VA  0x0c000000u
#define FG_RADIO_ACCEL_SAMPLE_VA   0x0c001000u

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
/* The last 512 KiB of the firmware window hold the Bluetooth controller's
 * files (bt_firmware.py, bt_qca.rs Pack); Wi-Fi's stay below them. */
#define FG_BT_PACK_BYTES       0x80000u
#define FG_WLAN_FW_FILES       (FG_WLAN_FW_BYTES - FG_BT_PACK_BYTES)
#define FG_BT_PACK             (FG_WLAN_FIRMWARE + FG_WLAN_FW_FILES)
/* Its last 16 bytes: "BTA1" and this phone's Bluetooth address (bt_address.h). */
#define FG_BT_ADDRESS          (FG_BT_PACK + FG_BT_PACK_BYTES - 16u)
/* Radio's Bluetooth pages (bt.rs): the UART's engine, and its SW_CTRL pin. */
#define FG_RADIO_BT_UART_VA    0x0c010000u
#define FG_RADIO_BT_SW_CTRL_VA 0x0c011000u
#define FG_WLAN_PREPARED       0x50524550u
#define FG_WLAN_READY          0x574c414eu
/* Every service was started again, but the modem, the DSP and the power
 * processor were not. Their queues stand where the earlier Radio left them, so
 * this one sends them nothing: opening the power processor's link a second time
 * stops the whole phone. They come back with a restart of the phone. */
#define FG_WLAN_LEFT           0x5446454cu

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
    uint32_t voice_ack; /* Previously padding. Low 20 bits of 16 kHz clock and 12 bits of frame count. */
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
#define FG_WIFI_TOTALS_OFFSET  1024u
#ifndef FG_CELL_HANDOFF_OFFSET
#define FG_CELL_HANDOFF_OFFSET 1536u
#endif
#ifndef FG_IPA_HANDOFF_MAGIC
#define FG_IPA_HANDOFF_MAGIC   0x41504946u /* "FIPA" */
#define FG_IPA_HANDOFF_OFFSET  2048u

struct FgIpaHandoff {
    uint32_t magic;
    uint32_t state;
    uint32_t clock_active;
    uint32_t modem_resetting;
    uint32_t wda_done;
    uint32_t ipa_qmi_done;
    uint32_t gsi_ready;
    uint32_t tx_ok;
    uint32_t rx_ok;
    uint32_t errors;
    uint32_t last_qmi_err; /* (last_wda_err << 16) | last_ipa_qmi_err */
    uint32_t wda_mode;     /* (ep_type << 16) | ep_iface_id */
    uint32_t rpm_diag;     /* Packed RPM GLINK clk+bus ACK/NACK/timeout diagnostics */
    uint32_t smem_reg;     /* IPA_REG_SHARED_MEM_SIZE (0x0054) readback */
    uint32_t bcr_val;      /* IPA_REG_BCR (0x01d0) readback */
    uint32_t loader_diag;  /* EL1 loader SMMU/PAS15 status (preserved across radio init) */
    uint32_t qmi_diag;     /* Packed QMI_IPA/WDA flags, svc_id, ch masks, and hw step */
    uint32_t hw_diag;      /* gsi_err[15:0] | uc_rsp[3:0]<<16 | uc_st[3:0]<<20 | ipa_irq[7:0]<<24 */
    uint32_t smp2p_diag;   /* (fg_smp2p_ipa_rx_state() & 0xffffu) | (smp2p_tx_bits << 16) */
    uint32_t qmi_rx_diag;  /* bits[3:0]=0x20/23/27/35 rx, [15:8]=rx_cnt, [31:16]=ind_peer_port */
    uint32_t gsi_ch_rp;    /* bytes [ch3:24][ch2:16][ch1:8][ch0:0] HW CH_CNTXT_4 slot (00..1f, ff=oob) */
    uint32_t gsi_ch_wp;    /* bytes [ch3:24][ch2:16][ch1:8][ch0:0] HW CH_CNTXT_6 slot (00..1f, ff=oob) */
    uint32_t gsi_ev_rp;    /* bytes [ev3:24][ev2:16][ev1:8][ev0:0] HW EV_CNTXT_4 slot (00..1f, ff=oob) */
    uint32_t gsi_ev_wp;    /* bytes [ev3:24][ev2:16][ev1:8][ev0:0] HW EV_CNTXT_6 slot (00..1f, ff=oob) */
    uint32_t gsi_ch_state; /* [ev3..0 state nibbles : 16..31][ch3..0 state nibbles : 0..15] */
    uint32_t gsi_rx_diag;  /* [tx_comp:24][lan_rx_ev:16][mdm_rx_ev:8][cmd_comp:0] */
};
#endif

// SM6225 IPA v4.2 / GSI physical windows & PAS 15 firmware reservation (`qcom,ipa@0x5800000`):
// IPA-REG + SRAM lives at 0x05840000 (+0x9000); GSI lives at 0x05804000 (+0x28000).
#define FG_IPA_MMIO_PA         0x05840000u
#define FG_IPA_MMIO_BYTES      0x00009000u
#define FG_IPA_GSI_MMIO_PA     0x05804000u
#define FG_IPA_GSI_MMIO_BYTES  0x00028000u
#define FG_IPA_DMA_PA          0xc6980000u
#define FG_IPA_DMA_BYTES       0x00080000u
#define FG_IPA_IOVA            0x10000000u
#define FG_IPA_SMMU_L1_PA      0xc690c000u
#define FG_IPA_SMMU_L2_PA      0xc690d000u
#define FG_IPA_SMMU_L3_IMEM_PA 0xc690e000u
#define FG_IPA_SMMU_L3_DMA_PA  0xc690f000u
/* One zeroed L1 table: the Stage-1 tables of the IPA's WLAN and uC streams
 * (0x141, 0x142), which translate nothing. Clear of audio 0xc6900000..2fff
 * and camera 0xc6904000..5fff (loader/speaker_dma.rs). */
#define FG_IPA_SMMU_EMPTY_L1_PA 0xc6903000u
/* qcom,additional-mapping of the stock ipa_smmu_ap node: IMEM, 1:1. */
#define FG_IPA_IMEM_PA         0x0c123000u
#define FG_IPA_IMEM_BYTES      0x00002000u
#define FG_IPA_FW_PA           0x55600000u
#define FG_IPA_FW_BYTES        0x00010000u
#define FG_IPA_PAS_ID          15u

/* The loader's record of how it confined the IPA's three SMMU streams
 * (loader/ipa_smmu.h), right after FgIpaHandoff and before the GPU votes
 * at 2172. Radio starts the IPA only with status FG_IPA_SMMU_CONFINED; the
 * supervisor's USB status reports it and each bank's fault registers. */
#define FG_IPA_SMMU_HANDOFF_MAGIC  0x554d5349u /* "ISMU" */
#define FG_IPA_SMMU_HANDOFF_OFFSET 2152u
enum FgIpaSmmuStatus {
    FG_IPA_SMMU_NOT_RUN   = 0u, /* no record: the loader never got there */
    FG_IPA_SMMU_CONFINED  = 1u, /* all three streams behind their own Stage-1 bank */
    FG_IPA_SMMU_BAD_SMMU  = 2u, /* ID registers or sCR0 not the ones these banks assume */
    FG_IPA_SMMU_CLAIMED   = 3u, /* a stream already has a match entry: not ours to change */
    FG_IPA_SMMU_NO_SMR    = 4u, /* fewer than three free stream match entries */
    FG_IPA_SMMU_NO_BANK   = 5u, /* fewer than three free context banks */
    FG_IPA_SMMU_BANK_FAIL = 6u, /* a bank did not keep its translation settings */
    FG_IPA_SMMU_SMR_FAIL  = 7u, /* a stream match entry did not keep its value */
};
struct FgIpaSmmuHandoff {
    uint32_t magic;
    uint32_t status;  /* enum FgIpaSmmuStatus */
    uint32_t banks;   /* context bank of 0x140 | 0x141 << 8 | 0x142 << 16 */
    uint32_t smrs;    /* stream match entry, packed the same way */
};
_Static_assert(FG_IPA_HANDOFF_OFFSET + sizeof(struct FgIpaHandoff) <= FG_IPA_SMMU_HANDOFF_OFFSET,
               "IPA SMMU record overlaps FgIpaHandoff");
_Static_assert(FG_IPA_SMMU_HANDOFF_OFFSET + sizeof(struct FgIpaSmmuHandoff) <= 2172u,
               "IPA SMMU record overlaps the GPU votes (gpu_votes.h)");

static inline int fg_ipa_smmu_confined(const volatile struct FgIpaSmmuHandoff *h)
{
    return h->magic == FG_IPA_SMMU_HANDOFF_MAGIC && h->status == FG_IPA_SMMU_CONFINED;
}

/* Strictly read-only loader snapshot staging area for MPSS `/readwrite/` files
 * (`persist` ext4 `/rfs/msm/mpss/...` + `/rfs/shared/...`, optional non-blank `hob`/`dhob`
 * GPT, plus active `fsg_a`/`fsg_b`/`fsg` `/vendor/fsg/` MCFG blobs).
 * Spans `0xc6f20000..0xc6ffffff` (`896 KiB`) strictly between `FG_WLAN_EFS`
 * (ends `0xc6f20000`) and `FG_WLAN_FIRMWARE` (`0xc7000000`), mapped `seL4_CanRead`-only into RADIO. */
#define FG_WLAN_RFS_PRESEED_PA        0xc6f20000u
#define FG_WLAN_RFS_PRESEED_BYTES     0x000e0000u
#define FG_RFS_PRESEED_HANDOFF_MAGIC  0x52465331u /* "RFS1" */
#define FG_RFS_PRESEED_HANDOFF_OFFSET 2304u
#define FG_RFS_PRESEED_MAX_FILES      16u
#define FG_RFS_PRESEED_PATH_LEN       48u

enum FgRfsPreseedFlags {
    FG_RFS_FLAG_PERSIST_GPT   = 1u << 0,
    FG_RFS_FLAG_PERSIST_EXT4  = 1u << 1,
    FG_RFS_FLAG_GPT_HOB       = 1u << 2,
    FG_RFS_FLAG_GPT_DHOB      = 1u << 3,
    FG_RFS_FLAG_NONEMPTY_SEED = 1u << 4,
    FG_RFS_FLAG_FSG_GPT       = 1u << 5,
    FG_RFS_FLAG_FSG_EXT4      = 1u << 6,
    FG_RFS_FLAG_MODEM_GPT     = 1u << 7,
    FG_RFS_FLAG_MODEM_EXT4    = 1u << 8,
};

enum FgRfsPreseedSource {
    FG_RFS_SRC_NONE       = 0,
    FG_RFS_SRC_PERSIST_FS = 1,
    FG_RFS_SRC_GPT_HOB    = 2,
    FG_RFS_SRC_GPT_DHOB   = 3,
    FG_RFS_SRC_GPT_FSG    = 4,
    FG_RFS_SRC_GPT_MODEM  = 5,
};

struct FgRfsPreseedEntry {
    char     path[FG_RFS_PRESEED_PATH_LEN];
    uint32_t offset;
    uint32_t size;
    uint8_t  source;
    uint8_t  reserved[3];
};

struct FgRfsPreseedHandoff {
    uint32_t magic;
    uint32_t flags;
    int32_t  persist_err;
    uint32_t file_count;
    uint32_t total_bytes;
    uint32_t hob_part_bytes;
    uint32_t dhob_part_bytes;
    uint32_t found_mask;
    uint32_t runtime_hits;
    uint32_t runtime_hit_mask;
    struct FgRfsPreseedEntry files[FG_RFS_PRESEED_MAX_FILES];
};

#define FG_CELL_DIAG_HANDOFF_MAGIC   0x43444941u /* "CDIA" */
#define FG_CELL_DIAG_HANDOFF_OFFSET  3304u
#define FG_CELL_DIAG_MISS_MAX        8u
#define FG_CELL_DIAG_MISS_PATH_LEN   40u
#define FG_CELL_DIAG_WR_MAX          4u
#define FG_CELL_DIAG_WR_NAME_LEN     22u
#define FG_CELL_DIAG_WR_SNIPPET_LEN  72u

struct FgCellTftpMissEntry {
    char path[FG_CELL_DIAG_MISS_PATH_LEN];
    uint16_t count;
    uint8_t is_write;
    uint8_t kind; /* 0=/readwrite/, 1=/shared/, 2=/readonly/, 3=other */
};

struct FgCellRwWrEntry {
    char name[FG_CELL_DIAG_WR_NAME_LEN];
    uint16_t size;
    char snippet[FG_CELL_DIAG_WR_SNIPPET_LEN];
};

struct FgCellDiagHandoff {
    uint32_t magic;
    uint16_t offline_reason;
    uint8_t  offline_reason_valid;
    uint8_t  hw_restricted_mode;
    uint8_t  hw_restricted_valid;
    uint8_t  imei_valid;
    uint8_t  dms_set_mask;
    uint8_t  miss_count;
    uint32_t miss_total;
    uint8_t  wr_count;
    uint8_t  reserved[3];
    struct FgCellTftpMissEntry misses[FG_CELL_DIAG_MISS_MAX];
    struct FgCellRwWrEntry writes[FG_CELL_DIAG_WR_MAX];
    uint32_t mmi_smem_status;
    uint32_t mmi_smem_rev;
    uint32_t mmi_smem_radio;
    uint8_t  mmi_smem_dev[16];
};

#define FG_FW_INFO_HANDOFF_MAGIC   0x46574931u /* "FWI1" */
#define FG_FW_INFO_HANDOFF_OFFSET  1152u

enum {
    FG_FW_SRC_EMBED        = 1u,
    FG_FW_SRC_UFS          = 2u,
    FG_FW_SRC_UFS_FALLBACK = 3u,
};

struct FgFwInfoHandoff {
    uint32_t magic;
    uint8_t  fw_source;         /* FG_FW_SRC_* */
    int8_t   matched_entry;     /* FGFW1 index or -1 */
    uint8_t  allow_any_signed;
    uint8_t  used_fallback_slot;
    uint32_t loaded_lun;
    uint32_t modem_mdt_sha32;   /* big-endian first 4 bytes of modem.mdt SHA-256 */
    uint32_t modem_sha32;       /* big-endian first 4 bytes of modem segments SHA-256 */
    uint32_t wlanmdsp_sha32;    /* big-endian first 4 bytes of wlanmdsp.mbn SHA-256 */
    char     label[23];
    uint8_t  slot_trial;        /* the loader found this image in an unmarked active slot; without magic too */
};

#define FG_CRASH_DIAG_HANDOFF_MAGIC  0x43525348u /* "CRSH" */
#define FG_CRASH_DIAG_HANDOFF_OFFSET 1200u

enum {
    FG_CRASH_FLAG_SMEM421        = 1u << 0,
    FG_CRASH_FLAG_SMEM611        = 1u << 1,
    FG_CRASH_FLAG_SMEM611_CACHED = 1u << 2,
    FG_CRASH_FLAG_SMP2P_FATAL    = 1u << 3,
    FG_CRASH_FLAG_GLINK_SSR      = 1u << 4,
    FG_CRASH_FLAG_PDR_DOWN       = 1u << 5,
    FG_CRASH_FLAG_TRANSPORT_ERR  = 1u << 6,
};

struct FgCrashDiagHandoff {
    uint32_t magic;
    uint32_t flags;             /* FG_CRASH_FLAG_* */
    uint32_t smem611_len;       /* raw SMEM 611 payload length observed */
    uint32_t crash_uptime_ms;   /* uptime in ms when fatal teardown latched */
    char     smem421[88];       /* full SMEM 421 crash string */
    char     smem611[232];      /* sanitized SMEM 611 ERR_LOG_SMEM_ITEM summary */
};

_Static_assert(sizeof(struct FgWlanHandoff) <= 512, "WLAN header overlaps audio link");
_Static_assert(FG_WIFI_TOTALS_OFFSET + sizeof(struct FgWifiTotals) <= FG_FW_INFO_HANDOFF_OFFSET, "Wi-Fi totals overlap firmware info handoff");
_Static_assert(FG_FW_INFO_HANDOFF_OFFSET + sizeof(struct FgFwInfoHandoff) <= FG_CRASH_DIAG_HANDOFF_OFFSET, "Firmware info handoff overlaps crash diag handoff");
_Static_assert(FG_CRASH_DIAG_HANDOFF_OFFSET + sizeof(struct FgCrashDiagHandoff) <= FG_CELL_HANDOFF_OFFSET, "Crash diag handoff overlaps cellular handoff");
_Static_assert(FG_IPA_HANDOFF_OFFSET + sizeof(struct FgIpaHandoff) <= FG_RFS_PRESEED_HANDOFF_OFFSET, "IPA handoff overlaps RFS preseed handoff");
_Static_assert(FG_RFS_PRESEED_HANDOFF_OFFSET + sizeof(struct FgRfsPreseedHandoff) <= FG_CELL_DIAG_HANDOFF_OFFSET, "RFS preseed overlaps cellular diag handoff");
/* The page's last two words, which the loader does not clear: only 1 is rest. */
#define FG_REST_HANDOFF_OFFSET 4088u
struct FgRestHandoff {
    uint32_t rest;       /* the supervisor's, twice a second: 1 while the phone rests (cpu_rest.h) */
    uint32_t power_save; /* Radio's: Wi-Fi power save, 1 on, 2 off, 0 not asked for yet */
};
_Static_assert(FG_CELL_DIAG_HANDOFF_OFFSET + sizeof(struct FgCellDiagHandoff) <= FG_REST_HANDOFF_OFFSET, "Cellular diag overlaps the rest words");
_Static_assert(FG_REST_HANDOFF_OFFSET + sizeof(struct FgRestHandoff) <= 4096, "Rest words exceed page");
static inline volatile struct FgRestHandoff *fg_rest_handoff(volatile struct FgWlanHandoff *header)
{
    return (volatile struct FgRestHandoff *)((uintptr_t)header + FG_REST_HANDOFF_OFFSET);
}
/* What the Wi-Fi firmware is told of the station's power save (1 on, 2 off). Joined, it sleeps
 * between beacons while the phone rests, and never makes anything wait with the screen on. Not
 * started it is always on: the receiver of an idle station with it off runs all the time (Linux,
 * ath10k_mac_vif_setup_ps, forces it for the same firmware). */
static inline unsigned fg_wifi_save(unsigned started, unsigned joined, unsigned rests)
{
    return !started || (joined && rests) ? 1u : 2u;
}
static inline volatile struct FgWifiTotals *fg_wifi_totals(volatile struct FgWlanHandoff *header)
{
    return (volatile struct FgWifiTotals *)((uintptr_t)header + FG_WIFI_TOTALS_OFFSET);
}
#ifdef FOGONA_RADIO
void fg_wifi_event(unsigned code, unsigned detail);
int fg_ipa_clock_vote(int enable);
int fg_radio_rest(void);
void fg_gpu_votes_tick(unsigned long now_ms);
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
