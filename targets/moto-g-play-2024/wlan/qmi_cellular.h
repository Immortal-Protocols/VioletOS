#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* QMI service numbers discovered via QRTR_NEW_SERVER / QRTR_DEL_SERVER. */
enum {
    QMI_SVC_WDS = 0x01u,
    QMI_SVC_DMS = 0x02u,
    QMI_SVC_NAS = 0x03u,
    QMI_SVC_UIM = 0x0bu,
    QMI_SVC_LOC = 0x10u,
    QMI_SVC_WDA = 0x1au,
    QMI_SVC_PDC        = 0x24u,
    QMI_SVC_DPM        = 0x2fu,
    QMI_SVC_DFS        = 0x30u,
    QMI_SVC_IPA        = 0x31u,
};

/* Ephemeral QRTR client ports on AP node 1 (0x7000..0x7003 used by PDR/WLFW/LOC). */
enum {
    QMI_CLIENT_DMS    = 0x7004u,
    QMI_CLIENT_UIM    = 0x7005u,
    QMI_CLIENT_PDC    = 0x7006u,
    QMI_CLIENT_NAS    = 0x7007u,
    QMI_CLIENT_WDS_V6 = 0x7008u,
    QMI_CLIENT_WDA    = 0x7009u,
    QMI_CLIENT_IPA    = 0x700au,
    QMI_CLIENT_WDS_V4 = 0x700bu,
    QMI_CLIENT_DPM    = 0x700cu,
};

/* QMI message IDs per service (libqmi wire definitions). */
enum {
    QMI_DMS_GET_DEVICE_CAP     = 0x0020u,
    QMI_DMS_GET_IDS            = 0x0025u,
    QMI_DMS_GET_OPERATING_MODE = 0x002Du,
    QMI_DMS_SET_OPERATING_MODE = 0x002Eu,
    QMI_DMS_GET_ACTIVATION_STATE = 0x0031u,
    QMI_DMS_GET_BAND_CAPABILITY  = 0x0045u,

    QMI_UIM_READ_TRANSPARENT   = 0x0020u,
    QMI_UIM_VERIFY_PIN         = 0x0026u,
    QMI_UIM_GET_CARD_STATUS    = 0x002Fu,
    QMI_UIM_GET_SLOT_STATUS    = 0x0047u,

    QMI_PDC_IND_REGISTER        = 0x0020u,
    QMI_PDC_GET_SELECTED_CONFIG = 0x0022u,
    QMI_PDC_LIST_CONFIGS        = 0x0024u,
    QMI_PDC_GET_CONFIG_INFO     = 0x0028u,

    QMI_NAS_GET_SIGNAL_STRENGTH = 0x0020u,
    QMI_NAS_GET_SERVING_SYSTEM  = 0x0024u,
    QMI_NAS_GET_RF_BAND_INFO    = 0x0031u,
    QMI_NAS_SET_SYS_SEL_PREF    = 0x0033u,
    QMI_NAS_GET_SIGNAL_INFO     = 0x004Fu,

    QMI_WDS_START_NETWORK_INTERFACE  = 0x0020u,
    QMI_WDS_STOP_NETWORK_INTERFACE   = 0x0021u,
    QMI_WDS_GET_CURRENT_CHANNEL_RATE = 0x0023u,
    QMI_WDS_GET_CURRENT_SETTINGS     = 0x002Du,
    QMI_WDS_SET_CLIENT_IP_FAMILY     = 0x004Du,
    QMI_WDS_BIND_MUX_DATA_PORT       = 0x00A2u,
};

/* QMI control flags and common constants. */
enum {
    QMI_CNTL_REQUEST    = 0x00u,
    QMI_CNTL_RESPONSE   = 0x02u,
    QMI_CNTL_INDICATION = 0x04u,
};

enum {
    QMI_WDS_IP_FAMILY_IPV4        = 4u,
    QMI_WDS_IP_FAMILY_IPV6        = 6u,
    QMI_WDS_IP_FAMILY_UNSPECIFIED = 8u,
    QMI_WDS_IP_FAMILY_DUAL        = 46u, /* Host helper setting: run v6 + v4 WDS sessions */
};

enum {
    QMI_DATA_EP_EMBEDDED = 4u,
    QMI_DATA_EP_BAM_DMUX = 5u,
    QMI_WDS_CLIENT_TETHERED = 1u,
};

enum {
    QMI_NAS_RAT_MODE_LTE = 0x0010u,
    QMI_NAS_RADIO_IF_NONE = 0x00u,
    QMI_NAS_RADIO_IF_LTE  = 0x08u,
};

enum {
    QMI_UIM_SESSION_PRIMARY_GW = 0x00u,
    QMI_UIM_SESSION_CARD_SLOT1 = 0x06u,
    QMI_UIM_PIN_ID_1 = 0x01u,
};

enum {
    QMI_PDC_CONFIG_PLATFORM = 0x00u,
    QMI_PDC_CONFIG_SOFTWARE = 0x01u,
};

enum FgSimState {
    FG_SIM_ABSENT         = 0,
    FG_SIM_PRESENT        = 1,
    FG_SIM_PIN_REQUIRED   = 2,
    FG_SIM_PUK_OR_BLOCKED = 3,
    FG_SIM_READY          = 4,
    FG_SIM_ERROR          = 5,
};

enum FgCellState {
    FG_CELL_STATE_IDLE       = 0,
    FG_CELL_STATE_PROBING    = 1,
    FG_CELL_STATE_PIN_WAIT   = 2,
    FG_CELL_STATE_ATTACHING  = 3,
    FG_CELL_STATE_CONNECTING = 4,
    FG_CELL_STATE_ONLINE     = 5,
    FG_CELL_STATE_ERROR      = 6,
};

/* Public cellular control-plane status snapshot consumed by service.rs and cell_netif.c.
 * - ipv4_{addr,gw,dns1,dns2} are uint32_t in host byte order (0 = unset).
 * - ipv6_{addr,gw,dns1,dns2}[16] and pco_nat64_prefix[12] are network byte order.
 */
struct FgCellQmiStatus {
    uint8_t state;            /* enum FgCellState */
    uint8_t sim_state;        /* enum FgSimState */
    uint8_t dms_mode;         /* 0=online, 1=lpm, 0xff=unknown */
    uint8_t probe_only;       /* 1 when running read-only Phase 1 probe */
    uint8_t enabled;          /* 0=off, 1=enabled, 2=probe-only */
    uint8_t nas_registered;   /* 0=not reg, 1=reg, 2=searching, 3=denied, 4=unknown */
    uint8_t ps_attached;      /* 1 when packet-switched attached */
    uint8_t roaming;          /* 1 when roaming, 0 home */
    uint8_t rat;              /* QMI_NAS_RADIO_IF_* (8 = LTE) */
    uint8_t signal_bars;      /* 0..4 */
    uint8_t wds_up;           /* bit 0 = IPv4 session up, bit 1 = IPv6 session up */
    uint8_t mux_id;           /* QMAP mux ID (default 1) */
    uint8_t ip_family;        /* 4, 6, or 46 */
    uint8_t ipv6_prefix_len;  /* e.g. 64 */
    uint8_t pco_nat64_valid;  /* 1 if PCO provided NAT64 /96 prefix */
    uint8_t mnc_len;          /* 2 or 3 */
    uint16_t mtu;             /* bearer MTU */
    uint16_t last_wds_err;    /* QMI error code from WDS */
    int16_t rssi_dbm;         /* signed dBm, 0 if unknown */
    int16_t rsrp_dbm;         /* signed dBm, 0 if unknown */
    int8_t rsrq_db;           /* signed dB, 0 if unknown */
    int8_t pin_retries;       /* remaining PIN1 retries, -1 if unknown */
    int16_t snr_tenth_db;     /* LTE SNR in 0.1 dB units */
    uint32_t ipv4_addr;       /* host byte order */
    uint32_t ipv4_gw;         /* host byte order */
    uint32_t ipv4_dns1;       /* host byte order */
    uint32_t ipv4_dns2;       /* host byte order */
    uint8_t ipv6_addr[16];    /* network byte order */
    uint8_t ipv6_gw[16];      /* network byte order */
    uint8_t ipv6_dns1[16];    /* network byte order */
    uint8_t ipv6_dns2[16];    /* network byte order */
    uint8_t pco_nat64_prefix[12]; /* /96 prefix, network byte order */
    char imei[16];            /* NUL-terminated ASCII digits */
    char iccid[24];           /* NUL-terminated ASCII digits */
    char imsi[16];            /* NUL-terminated ASCII digits */
    char mcc[4];              /* 3-digit ASCII + NUL */
    char mnc[4];              /* 2 or 3-digit ASCII + NUL */
    char operator_name[32];   /* NUL-terminated PLMN description */
    char apn[64];             /* active/configured APN */
    uint8_t imei_valid;
    uint8_t iccid_valid;
    uint8_t imsi_valid;
    uint8_t slot_present;
    uint16_t pdc_configs_seen;
    uint8_t pdc_selected_ok;
    uint8_t pdc_tmo_matched;
    char pdc_selected_label[32];
    uint32_t qmi_tx_count;
    uint32_t qmi_rx_count;
    uint32_t qmi_err_count;
    uint16_t lte_band;        /* serving 3GPP E-UTRA band (0 if unknown) */
    uint16_t lte_qmi_band;    /* raw QmiNasActiveBand enum from 0x0031 */
    uint32_t lte_earfcn;      /* serving LTE EARFCN (32-bit via TLV 0x11 if present) */
    uint8_t lte_dl_bw_tenths; /* DL bandwidth in 0.1 MHz units (e.g. 200 = 20.0 MHz) */
    uint8_t rf_band_valid;    /* 1 after QMI_NAS_GET_RF_BAND_INFO succeeded */
    uint8_t chan_rate_valid;  /* 1 after QMI_WDS_GET_CURRENT_CHANNEL_RATE succeeded */
    uint8_t card_known;       /* 1 once UIM's card status has been read (a SIM absent is then known) */
    uint32_t wds_cur_tx_bps;  /* QMI_WDS_GET_CURRENT_CHANNEL_RATE (0x0023) */
    uint32_t wds_cur_rx_bps;
    uint32_t wds_max_tx_bps;
    uint32_t wds_max_rx_bps;
};

/* Compact handoff snapshot placed at FG_WLAN_HANDOFF + 1536 (shared with supervisor 0x51 USB). */
#define FG_CELL_HANDOFF_MAGIC 0x4c4c4543u /* "CELL" */
#ifndef FG_CELL_HANDOFF_OFFSET
#define FG_CELL_HANDOFF_OFFSET 1536u
#endif
struct FgCellHandoff {
    uint32_t magic;
    uint32_t state;
    uint32_t sim_state;      /* [7:0]=sim_state, [15:8]=app_state, [19:16]=err, [23:20]=perso, [31:24]=app_type */
    uint32_t dms_mode;       /* [7:0]=dms_mode, [15:8]=online_fails, [31:16]=dms_last_err */
    uint32_t nas_reg;
    uint32_t rat;
    int32_t rsrp_dbm;
    uint32_t signal_bars;
    uint32_t wds_up;
    uint32_t ipv4_addr;
    uint32_t pdc_info;       /* [15:0]=configs, [16]=sel_ok, [18:17]=ind_done, [20:19]=ok_rsp, [23:21]=mode, [31:24]=err */
    uint32_t flags;          /* [6:0]=status, [16:8]=svc_up, [19:17]=qrtr_diag, [23:20]=qmi_err, [31:24]=intents_free */
    uint32_t tx_rx;          /* (qmi_tx_count << 16) | (qmi_rx_count & 0xffff) */
    uint32_t last_wds_err;
    uint32_t tftp_rw_files;  /* [7:0]=rw_files, [19:8]=wlan_blks, [20]=wlan_done, [21]=started, [26:22]=wlfw, [31:27]=pdr/pdm/drop */
    uint32_t tftp_rw_bytes;  /* [15:0]=rw_bytes, [21:16]=rw_wr_mask, [27:22]=rw_miss_mask, [31:28]=rw_misses */
    uint32_t memshare_non1;
    uint32_t qrtr_services_seen;
    uint32_t qrtr_del_seen;
    uint32_t glink_cont_frames;
    char imei[16];
    char iccid[24];
    char mcc[4];
    char mnc[4];
    char crash_reason[128];
    uint64_t qrtr_svc_mask_lo;
    uint16_t qrtr_extra_svcs[6];
    uint32_t qrtr_drop_diag;     /* [15:0]=last_drop_dst, [23:16]=drop_cnt, [31:24]=glink_other_cnt */
    uint32_t qrtr_lookup_diag;   /* [15:0]=last_lookup_svc, [31:16]=lookup_cnt */
    uint32_t rmtfs_diag;         /* [7:0]=handles_seen, [15:8]=last_id, [23:16]=rw_ops, [31:24]=err_cnt */
    uint32_t memshare_diag;      /* [7:0]=alloc_ok_cnt, [15:8]=last_client_id, [23:16]=last_proc_id, [31:24]=query_cnt */
    uint32_t memshare_last_bytes;
    uint32_t dms_cap_diag;       /* [15:0]=act_state|(has_act<<15), [23:16]=sim_cap|(has_cap<<7), [31:24]=data_cap|(num_rats<<4) */
    char glink_other_ch[16];
    char pdc_label[32];
    uint64_t dms_band_cap;       /* QMI_DMS_GET_BAND_CAPABILITY (0x0045) TLV 0x01 */
    uint64_t dms_lte_bands;      /* QMI_DMS_GET_BAND_CAPABILITY (0x0045) TLV 0x10 */
    uint32_t pdc_diag2;          /* [7:0]=sw_sel_err,[15:8]=hw_sel_err,[16]=hw_sel_ok,[17]=sw_pend_ok,[18]=hw_pend_ok,[19]=hw_sel_done,[20]=band_done,[21]=band_ok,[31:24]=hw_configs */
    uint32_t mtu;                /* effective bearer MTU (default/clamped <= 1420) */
    uint32_t rf_qual_diag;       /* [7:0]=(uint8_t)(int8_t)rssi_dbm, [15:8]=(uint8_t)(int8_t)rsrq_db, [31:16]=(uint16_t)snr_tenth_db */
    uint32_t lte_band_info;      /* [15:0]=lte_band, [31:16]=lte_qmi_band */
    uint32_t lte_bw_flags;       /* [7:0]=lte_dl_bw_tenths, [8]=rf_band_valid, [9]=chan_rate_valid */
    uint32_t lte_earfcn;         /* serving LTE EARFCN (32-bit) */
    uint32_t wds_cur_tx_bps;     /* QMI_WDS_GET_CURRENT_CHANNEL_RATE (0x0023) */
    uint32_t wds_cur_rx_bps;
    uint32_t wds_max_tx_bps;
    uint32_t wds_max_rx_bps;
};
_Static_assert(sizeof(struct FgCellHandoff) <= 512, "FgCellHandoff fits inside 512 bytes at offset 1536");

/* Parsed helper structs for QMI decoders (unit-tested and used internally). */
struct QmiDmsIds {
    char imei[16];
    char meid[16];
    char imei_sv[8];
    uint8_t has_imei;
};

struct QmiUimCardInfo {
    uint8_t num_slots;
    uint8_t card_state;       /* 0=absent, 1=present, 2=error */
    uint8_t error_code;
    uint8_t app_type;         /* 1=SIM, 2=USIM, 5=ISIM */
    uint8_t app_state;        /* 2=PIN1 req, 3=PUK1 req, 4=perso, 7=Ready */
    uint8_t perso_state;      /* 2=Ready, 3=Code required */
    uint8_t pin1_state;
    uint8_t pin1_retries;
    uint8_t puk1_retries;
    uint8_t aid_len;
    uint8_t aid[32];
};

struct QmiUimSlotInfo {
    uint8_t num_slots;
    uint8_t card_status;      /* 0=unknown, 1=absent, 2=present */
    uint8_t slot_status;      /* 0=inactive, 1=active */
    uint8_t logical_slot;
    uint8_t iccid_len;
    uint8_t iccid_bcd[12];
};

struct QmiPdcConfigEntry {
    uint8_t config_type;
    uint8_t id_len;
    uint8_t id[32];
};

struct QmiPdcListResult {
    uint16_t ind_error;
    uint32_t token;
    uint8_t count;
    struct QmiPdcConfigEntry items[32];
    uint8_t more_indications;
};

struct QmiPdcSelectedResult {
    uint16_t ind_error;
    uint32_t token;
    uint8_t active_len;
    uint8_t active_id[32];
    uint8_t pending_len;
    uint8_t pending_id[32];
};

struct QmiPdcConfigInfoResult {
    uint16_t ind_error;
    uint32_t token;
    uint32_t version;
    uint32_t size;
    char description[48];
};

struct QmiNasServingInfo {
    uint8_t reg_state;
    uint8_t cs_attached;
    uint8_t ps_attached;
    uint8_t selected_net;
    uint8_t num_radio_if;
    uint8_t radio_if[8];
    uint8_t roaming;          /* 1=roaming, 0=home */
    uint16_t mcc;
    uint16_t mnc;
    uint8_t has_plmn;
    uint8_t mnc_pcs_digit;
    char desc[32];
};

struct QmiNasSignalInfo {
    uint8_t has_lte;
    int8_t lte_rssi;
    int8_t lte_rsrq;
    int16_t lte_rsrp;
    int16_t lte_snr;          /* 0.1 dB units */
    uint8_t has_generic;
    int8_t generic_rssi;
    uint8_t generic_radio_if;
};

struct QmiNasRfBandInfo {
    uint8_t valid;
    uint8_t radio_if;         /* QMI_NAS_RADIO_IF_* (8 = LTE) */
    uint16_t qmi_band;        /* raw QmiNasActiveBand (e.g. 161=EUTRAN-66, 168=EUTRAN-71) */
    uint16_t lte_band;        /* mapped 3GPP E-UTRA band number (0 if non-LTE/unmapped) */
    uint32_t active_channel;  /* EARFCN (prefers Extended 32-bit TLV 0x11 when present) */
    uint8_t has_bandwidth;
    uint8_t dl_bw_enum;       /* QmiNasDLBandwidth (0=1.4, 1=3, 2=5, 3=10, 4=15, 5=20 MHz) */
    uint8_t dl_bw_mhz_tenths; /* e.g. 14=1.4 MHz .. 200=20.0 MHz */
};

struct QmiWdsChannelRate {
    uint8_t valid;
    uint32_t cur_tx_bps;
    uint32_t cur_rx_bps;
    uint32_t max_tx_bps;
    uint32_t max_rx_bps;
};

struct QmiWdsSettings {
    uint8_t has_ipv4_addr;
    uint8_t has_ipv4_gw;
    uint8_t has_ipv4_mask;
    uint8_t has_ipv4_dns1;
    uint8_t has_ipv4_dns2;
    uint8_t has_ipv6_addr;
    uint8_t has_ipv6_gw;
    uint8_t has_ipv6_dns1;
    uint8_t has_ipv6_dns2;
    uint8_t has_mtu;
    uint8_t has_pco_nat64;
    uint8_t ipv6_prefix_len;
    uint8_t ipv6_gw_prefix_len;
    uint32_t ipv4_addr;
    uint32_t ipv4_gw;
    uint32_t ipv4_mask;
    uint32_t ipv4_dns1;
    uint32_t ipv4_dns2;
    uint32_t mtu;
    uint8_t ipv6_addr[16];
    uint8_t ipv6_gw[16];
    uint8_t ipv6_dns1[16];
    uint8_t ipv6_dns2[16];
    uint8_t pco_nat64_prefix[12];
};

/* QRTR transport callbacks and registry (implemented in modem_smem.c).
 * All three return 1 on success / found, and 0 on failure / not found.
 */
typedef void (*FgQrtrRxCallback)(unsigned src_node, unsigned src_port,
                                 const uint8_t *data, unsigned bytes);
int fg_qrtr_register_client(unsigned local_port, FgQrtrRxCallback cb);
int fg_qrtr_service_lookup(unsigned service, unsigned *out_node,
                           unsigned *out_port, unsigned *out_instance);
int fg_qrtr_send(unsigned src_port, unsigned dst_node, unsigned dst_port,
                 const uint8_t *data, unsigned bytes);
unsigned fg_qrtr_stats(unsigned *services_seen, unsigned *del_seen, unsigned *cont_frames);
unsigned fg_qrtr_debug_stats(unsigned *tx_ok, unsigned *tx_no_intent, unsigned *tx_fifo_full,
                             unsigned *rx_done_cnt, unsigned *intents_free, unsigned *resume_rx_cnt);
void fg_qrtr_diag_snapshot(uint64_t *svc_mask_lo, uint16_t extra_svcs[6],
                           uint32_t *drop_diag, uint32_t *lookup_diag,
                           char glink_other_ch[16]);
struct FgCellDiagHandoff;
unsigned fg_wl_diag_word(void);
unsigned fg_tftp_rw_diag_mask(void);
unsigned fg_tftp_ro_stats(unsigned *seeded_out, unsigned *hits_out, unsigned *hit_mask_out);
void fg_tftp_diag_snapshot(struct FgCellDiagHandoff *out);
unsigned fg_rmtfs_diag(void);
unsigned fg_memshare_diag(uint32_t *last_bytes);
unsigned fg_modem_crash_copy(char *out, unsigned cap);
struct FgCrashDiagHandoff;
void fg_modem_crash_diag_copy(struct FgCrashDiagHandoff *out);
#ifdef FG_HOST_TEST
void fg_modem_reset_fatal_test(void);
#endif
int fg_smem_lookup_crash_item_test(const uint8_t *smem_buf, unsigned id,
                                   char *out, unsigned cap,
                                   unsigned *len_out, unsigned *is_cached_out);
void fg_smp2p_ipa_set_clock(int enabled);
unsigned fg_smp2p_ipa_rx_state(void);
void fg_radio_log_pin_crash(const char *reason);

/* Low-level QMI SDU / TLV codecs. */
uint16_t qmi_get_le16(const uint8_t *p);
uint32_t qmi_get_le32(const uint8_t *p);
void qmi_put_le16(uint8_t *p, uint16_t v);
void qmi_put_le32(uint8_t *p, uint32_t v);

unsigned qmi_msg_init(uint8_t *buf, unsigned cap, uint8_t cntl, uint16_t txn, uint16_t msg_id);
int qmi_tlv_add(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag,
                const void *val, uint16_t len);
int qmi_tlv_add_u8(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag, uint8_t val);
int qmi_tlv_add_u16(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag, uint16_t val);
int qmi_tlv_add_u32(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag, uint32_t val);
unsigned qmi_msg_finish(uint8_t *buf, unsigned total_len);
int qmi_msg_parse_header(const uint8_t *buf, unsigned len, uint8_t *cntl,
                         uint16_t *txn, uint16_t *msg_id, uint16_t *tlv_len);
int qmi_tlv_next(const uint8_t *buf, unsigned len, unsigned *off,
                 uint8_t *tag, uint16_t *vlen, const uint8_t **val);
int qmi_parse_result_tlv(const uint8_t *buf, unsigned len,
                         uint16_t *qmi_result, uint16_t *qmi_err);

/* DMS codecs. */
unsigned qmi_dms_build_get_device_cap(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_dms_parse_get_device_cap(const uint8_t *buf, unsigned len,
                                 uint32_t *max_tx, uint32_t *max_rx,
                                 uint8_t *data_cap, uint8_t *sim_cap,
                                 uint8_t *num_rats, uint16_t *err);
unsigned qmi_dms_build_get_activation_state(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_dms_parse_get_activation_state(const uint8_t *buf, unsigned len,
                                       uint16_t *act_state, uint16_t *err);
unsigned qmi_dms_build_get_band_cap(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_dms_parse_get_band_cap(const uint8_t *buf, unsigned len,
                               uint64_t *band_cap, uint64_t *lte_band_cap, uint16_t *err);
unsigned qmi_dms_build_get_ids(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_dms_parse_get_ids(const uint8_t *buf, unsigned len, struct QmiDmsIds *out, uint16_t *err);
unsigned qmi_dms_build_get_op_mode(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_dms_parse_get_op_mode(const uint8_t *buf, unsigned len, uint8_t *mode, uint16_t *err);
int qmi_dms_parse_get_op_mode_ex(const uint8_t *buf, unsigned len, uint8_t *mode,
                                 uint16_t *offline_reason, uint8_t *has_offline_reason,
                                 uint8_t *hw_restricted, uint8_t *has_hw_restricted,
                                 uint16_t *err);
unsigned qmi_dms_build_set_op_mode(uint8_t *buf, unsigned cap, uint16_t txn, uint8_t mode);

/* UIM codecs & SIM EF decoders. */
unsigned qmi_uim_build_get_card_status(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_uim_parse_get_card_status(const uint8_t *buf, unsigned len,
                                  struct QmiUimCardInfo *out, uint16_t *err);
unsigned qmi_uim_build_get_slot_status(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_uim_parse_get_slot_status(const uint8_t *buf, unsigned len,
                                  struct QmiUimSlotInfo *out, uint16_t *err);
unsigned qmi_uim_build_verify_pin(uint8_t *buf, unsigned cap, uint16_t txn,
                                  uint8_t session_type, const uint8_t *aid, uint8_t aid_len,
                                  uint8_t pin_id, const char *pin);
int qmi_uim_parse_verify_pin(const uint8_t *buf, unsigned len,
                             uint8_t *retries_left, uint16_t *err);
unsigned qmi_uim_build_read_transparent(uint8_t *buf, unsigned cap, uint16_t txn,
                                        uint8_t session_type, const uint8_t *aid, uint8_t aid_len,
                                        uint16_t file_id, const uint16_t *path, unsigned path_elems,
                                        uint16_t offset, uint16_t read_len);
int qmi_uim_parse_read_transparent(const uint8_t *buf, unsigned len,
                                     uint8_t *out, unsigned out_cap, unsigned *out_len,
                                     uint16_t *err);
int qmi_uim_decode_iccid(const uint8_t *raw, unsigned raw_len, char *out, unsigned out_cap);
int qmi_uim_decode_imsi(const uint8_t *raw, unsigned raw_len, char *out, unsigned out_cap);
int qmi_uim_extract_mcc_mnc(const char *imsi, uint8_t ad_mnc_len,
                            char mcc_out[4], char mnc_out[4], uint8_t *mnc_len_out);

/* PDC codecs. */
unsigned qmi_pdc_build_ind_register(uint8_t *buf, unsigned cap, uint16_t txn, uint8_t reg_mask);
unsigned qmi_pdc_build_list_configs(uint8_t *buf, unsigned cap, uint16_t txn,
                                    uint8_t config_type, uint32_t token);
int qmi_pdc_parse_list_configs_ind(const uint8_t *buf, unsigned len,
                                   struct QmiPdcListResult *out);
unsigned qmi_pdc_build_get_selected_config(uint8_t *buf, unsigned cap, uint16_t txn,
                                           uint8_t config_type, uint32_t token);
int qmi_pdc_parse_get_selected_config_ind(const uint8_t *buf, unsigned len,
                                          struct QmiPdcSelectedResult *out);
unsigned qmi_pdc_build_get_config_info(uint8_t *buf, unsigned cap, uint16_t txn,
                                       uint8_t config_type, const uint8_t *id, uint8_t id_len,
                                       uint32_t token);
int qmi_pdc_parse_get_config_info_ind(const uint8_t *buf, unsigned len,
                                      struct QmiPdcConfigInfoResult *out);

/* NAS codecs. */
unsigned qmi_nas_build_set_sys_sel_pref(uint8_t *buf, unsigned cap, uint16_t txn,
                                        uint16_t mode_pref, uint8_t permanent);
unsigned qmi_nas_build_get_serving_system(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_nas_parse_serving_system(const uint8_t *buf, unsigned len,
                                 struct QmiNasServingInfo *out, uint16_t *err);
unsigned qmi_nas_build_get_signal_info(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_nas_parse_signal_info(const uint8_t *buf, unsigned len,
                              struct QmiNasSignalInfo *out, uint16_t *err);
unsigned qmi_nas_build_get_signal_strength(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_nas_parse_signal_strength(const uint8_t *buf, unsigned len,
                                  struct QmiNasSignalInfo *out, uint16_t *err);
unsigned qmi_nas_build_get_rf_band_info(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_nas_parse_rf_band_info(const uint8_t *buf, unsigned len,
                               struct QmiNasRfBandInfo *out, uint16_t *err);

/* WDS codecs. */
unsigned qmi_wds_build_bind_mux_data_port(uint8_t *buf, unsigned cap, uint16_t txn,
                                          uint32_t ep_type, uint32_t iface_id,
                                          uint8_t mux_id, uint32_t client_type);
unsigned qmi_wds_build_set_ip_family(uint8_t *buf, unsigned cap, uint16_t txn, uint8_t ip_family);
unsigned qmi_wds_build_start_network(uint8_t *buf, unsigned cap, uint16_t txn,
                                     const char *apn, uint8_t ip_family);
int qmi_wds_parse_start_network(const uint8_t *buf, unsigned len,
                                uint32_t *pkt_handle, uint16_t *err);
unsigned qmi_wds_build_stop_network(uint8_t *buf, unsigned cap, uint16_t txn, uint32_t pkt_handle);
unsigned qmi_wds_build_get_current_settings(uint8_t *buf, unsigned cap, uint16_t txn,
                                            uint32_t requested_mask);
int qmi_wds_parse_current_settings(const uint8_t *buf, unsigned len,
                                   struct QmiWdsSettings *out, uint16_t *err);
unsigned qmi_wds_build_get_channel_rate(uint8_t *buf, unsigned cap, uint16_t txn);
int qmi_wds_parse_channel_rate(const uint8_t *buf, unsigned len,
                               struct QmiWdsChannelRate *out, uint16_t *err);

/* Cellular control-plane state machine & runtime integration.
 * Send and lookup callbacks return 1 on success/found, 0 on failure/not-found.
 */
typedef int (*FgQmiSendFn)(unsigned src_port, unsigned dst_node, unsigned dst_port,
                           const uint8_t *data, unsigned bytes);
typedef int (*FgQmiLookupFn)(unsigned service, unsigned *out_node,
                             unsigned *out_port, unsigned *out_instance);

void fg_cell_qmi_reset(void);
void fg_cell_qmi_set_transport(FgQmiSendFn send_fn, FgQmiLookupFn lookup_fn);
void fg_cell_qmi_set_logger(void (*log_fn)(const char *, unsigned long));
void fg_cell_qmi_on_service(unsigned service, unsigned instance,
                            unsigned node, unsigned port, int alive);
void fg_cell_qmi_on_modem_reset(int resetting);
void fg_cell_qmi_on_rx(unsigned dst_port, unsigned src_node, unsigned src_port,
                       const uint8_t *data, unsigned bytes);
void fg_cell_qmi_tick(unsigned long now_ms);
/* The screen went off, or came on: how often the modem is asked for what is only shown. */
void fg_cell_qmi_set_rest(int rest);
void fg_cell_qmi_set_wifi(int has_address);
void fg_cell_qmi_poll(void);
uint32_t fg_cell_bearer_generation(void);
int fg_cell_qmi_status(struct FgCellQmiStatus *out);
int fg_cell_probe_snapshot(struct FgCellQmiStatus *out);
void fg_cell_set_enabled(int en);
void fg_cell_set_apn(const char *apn, int ip_family);
void fg_cell_set_pin(const char *pin);
void fg_cell_set_mux_binding(uint32_t ep_type, uint32_t iface_id, uint8_t mux_id);
void fg_cell_publish_handoff(uintptr_t handoff_page_addr);

#ifdef __cplusplus
}
#endif
