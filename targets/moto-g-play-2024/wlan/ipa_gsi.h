#pragma once

#include <stddef.h>
#include <stdint.h>
#include "qmap.h"

#ifdef __cplusplus
extern "C" {
#endif

/* SM6225 IPA v4.2 + GSI hardware layout (verified on live silicon):
 * - IPA-REG + SRAM window: PA 0x05840000, size 0x9000
 * - GSI window:            PA 0x05804000, size 0x28000 (EE_AP = 0x05823000)
 */
#ifndef FG_IPA_MMIO_PA
#define FG_IPA_MMIO_PA             0x05840000u
#endif
#ifndef FG_IPA_MMIO_BYTES
#define FG_IPA_MMIO_BYTES          0x00009000u
#endif
#ifndef FG_IPA_GSI_MMIO_PA
#define FG_IPA_GSI_MMIO_PA         0x05804000u
#endif
#ifndef FG_IPA_GSI_MMIO_BYTES
#define FG_IPA_GSI_MMIO_BYTES      0x00028000u
#endif
enum {
    FG_IPA_BASE_PA             = FG_IPA_MMIO_PA,
    FG_IPA_GSI_PA              = FG_IPA_GSI_MMIO_PA,
    FG_IPA_GSI_BYTES           = FG_IPA_GSI_MMIO_BYTES,
    FG_IPA_SRAM_BADDR_FALLBACK = 0x00005000u,
    FG_IPA_SRAM_BYTES          = 0x000020a8u, /* 8360 B on SM6225 */

    /* IPA v4.2 SRAM offsets relative to SHARED_MEM_SIZE MEM_BADDR (`ipa_data-v4.2.c`). */
    FG_IPA_MEM_UC_SHARED_OFF   = 0x0000u,
    FG_IPA_MEM_UC_INFO_OFF     = 0x0080u,
    FG_IPA_MEM_V4_FLT_OFF      = 0x0290u,
    FG_IPA_MEM_V6_FLT_OFF      = 0x0318u,
    FG_IPA_MEM_V4_RT_OFF       = 0x03a0u,
    FG_IPA_MEM_V6_RT_OFF       = 0x0428u,
    FG_IPA_MEM_MODEM_HDR_OFF   = 0x04a8u,
    FG_IPA_MEM_MODEM_HDR_SIZE  = 0x0140u,
    FG_IPA_MEM_MODEM_PROC_OFF  = 0x05f0u,
    FG_IPA_MEM_MODEM_PROC_SIZE = 0x0200u,
    FG_IPA_MEM_AP_PROC_OFF     = 0x07f0u,
    FG_IPA_MEM_AP_PROC_SIZE    = 0x0200u,
    FG_IPA_MEM_STATS_QUOTA_OFF = 0x0a50u,
    FG_IPA_MEM_STATS_QUOTA_SIZE = 0x0060u,
    FG_IPA_MEM_MODEM_OFF       = 0x0bf0u,
    FG_IPA_MEM_MODEM_SIZE      = 0x140cu,

    /* IPA register offsets relative to FG_IPA_BASE_PA (`ipa_reg-v4.2.c`). */
    IPA_REG_ENABLED_PIPES      = 0x0038u,
    IPA_REG_COMP_CFG           = 0x003cu,
    IPA_REG_CLKON_CFG          = 0x0044u,
    IPA_REG_ROUTE              = 0x0048u,
    IPA_REG_SHARED_MEM_SIZE    = 0x0054u,
    IPA_REG_QSB_MAX_WRITES     = 0x0074u,
    IPA_REG_QSB_MAX_READS      = 0x0078u,
    IPA_REG_STATE_AGGR_ACTIVE  = 0x00b4u,
    IPA_REG_FILT_ROUT_HASH_EN  = 0x0148u,
    IPA_REG_FILT_ROUT_HASH_FL  = 0x014cu,
    IPA_REG_BCR                = 0x01d0u,
    IPA_REG_LOCAL_PKT_PROC     = 0x01e8u,
    IPA_REG_COUNTER_CFG        = 0x01f0u,
    IPA_REG_TX_CFG             = 0x01fcu,
    IPA_REG_FLAVOR_0           = 0x0210u,
    IPA_REG_IDLE_IND_CFG       = 0x0240u,
    IPA_REG_SRC_RSRC_GRP_01    = 0x0400u,
    IPA_REG_SRC_RSRC_STRIDE    = 0x0020u,
    IPA_REG_DST_RSRC_GRP_01    = 0x0500u,
    IPA_REG_DST_RSRC_STRIDE    = 0x0020u,

    IPA_REG_ENDP_STRIDE        = 0x0070u,
    IPA_REG_ENDP_INIT_CFG      = 0x0808u,
    IPA_REG_ENDP_INIT_NAT      = 0x080cu,
    IPA_REG_ENDP_INIT_HDR      = 0x0810u,
    IPA_REG_ENDP_INIT_HDR_EXT  = 0x0814u,
    IPA_REG_ENDP_INIT_HDR_MASK = 0x0818u,
    IPA_REG_ENDP_INIT_MODE     = 0x0820u,
    IPA_REG_ENDP_INIT_AGGR     = 0x0824u,
    IPA_REG_ENDP_INIT_HOL_EN   = 0x082cu,
    IPA_REG_ENDP_INIT_DEAGGR   = 0x0834u,
    IPA_REG_ENDP_INIT_RSRC_GRP = 0x0838u,
    IPA_REG_ENDP_INIT_SEQ      = 0x083cu,
    IPA_REG_ENDP_STATUS        = 0x0840u,

    IPA_REG_IRQ_STTS           = 0x3008u,
    IPA_REG_IRQ_EN             = 0x300cu,
    IPA_REG_IRQ_CLR            = 0x3010u,

    /* GSI v4.0 offsets relative to FG_IPA_GSI_PA (EE = 0 AP). */
    GSI_REG_CH_CNTXT_0_BASE    = 0x1c000u,
    GSI_REG_CH_CNTXT_1_BASE    = 0x1c004u,
    GSI_REG_CH_CNTXT_2_BASE    = 0x1c008u,
    GSI_REG_CH_CNTXT_3_BASE    = 0x1c00cu,
    GSI_REG_CH_QOS_BASE        = 0x1c05cu,
    GSI_REG_CH_SCRATCH_0_BASE  = 0x1c060u,
    GSI_REG_CH_SCRATCH_1_BASE  = 0x1c064u,
    GSI_REG_CH_SCRATCH_2_BASE  = 0x1c068u,
    GSI_REG_CH_SCRATCH_3_BASE  = 0x1c06cu,
    GSI_REG_CH_STRIDE          = 0x00080u,

    GSI_REG_EV_CNTXT_0_BASE    = 0x1d000u,
    GSI_REG_EV_CNTXT_1_BASE    = 0x1d004u,
    GSI_REG_EV_CNTXT_2_BASE    = 0x1d008u,
    GSI_REG_EV_CNTXT_3_BASE    = 0x1d00cu,
    GSI_REG_EV_CNTXT_4_BASE    = 0x1d010u,
    GSI_REG_EV_CNTXT_8_BASE    = 0x1d020u,
    GSI_REG_EV_STRIDE          = 0x00080u,

    GSI_REG_CH_DOORBELL_BASE    = 0x1e000u,
    GSI_REG_CH_DOORBELL_HI_BASE = 0x1e004u,
    GSI_REG_EV_DOORBELL_BASE    = 0x1e100u,
    GSI_REG_EV_DOORBELL_HI_BASE = 0x1e104u,
    GSI_REG_DOORBELL_STRIDE     = 0x00008u,

    GSI_REG_STATUS             = 0x1f000u,
    GSI_REG_CH_CMD             = 0x1f008u,
    GSI_REG_EV_CH_CMD          = 0x1f010u,
    GSI_REG_GENERIC_CMD        = 0x1f018u,
    GSI_REG_CNTXT_TYPE_IRQ     = 0x1f080u,
    GSI_REG_CNTXT_TYPE_IRQ_MSK = 0x1f088u,
    GSI_REG_CNTXT_SRC_CH_IRQ   = 0x1f090u,
    GSI_REG_CNTXT_SRC_EV_IRQ   = 0x1f094u,
    GSI_REG_CNTXT_SRC_CH_IRQ_MSK = 0x1f098u,
    GSI_REG_CNTXT_SRC_EV_IRQ_MSK = 0x1f09cu,
    GSI_REG_CNTXT_SRC_CH_CLR   = 0x1f0a0u,
    GSI_REG_CNTXT_SRC_EV_CLR   = 0x1f0a4u,
    GSI_REG_CNTXT_IEOB_IRQ     = 0x1f0b0u,
    GSI_REG_CNTXT_IEOB_MSK     = 0x1f0b8u,
    GSI_REG_CNTXT_IEOB_MSK_HI  = 0x1f0bcu,
    GSI_REG_CNTXT_IEOB_CLR     = 0x1f0c0u,
    GSI_REG_CNTXT_GLOB_STTS    = 0x1f100u,
    GSI_REG_CNTXT_GLOB_EN      = 0x1f108u,
    GSI_REG_CNTXT_GLOB_CLR     = 0x1f110u,
    GSI_REG_CNTXT_GSI_STTS     = 0x1f118u,
    GSI_REG_CNTXT_GSI_EN       = 0x1f120u,
    GSI_REG_CNTXT_GSI_CLR      = 0x1f128u,
    GSI_REG_CNTXT_INTSET       = 0x1f180u,
    GSI_REG_ERROR_LOG          = 0x1f200u,
    GSI_REG_CNTXT_SCRATCH_0    = 0x1f400u,

    /* SM6225 AP channels & IPA pipe indices. */
    FG_IPA_CH_AP_MODEM_TX      = 0u,
    FG_IPA_CH_AP_CMD_TX        = 1u,
    FG_IPA_CH_AP_LAN_RX        = 2u,
    FG_IPA_CH_AP_MODEM_RX      = 3u,
    FG_IPA_CH_COUNT            = 4u,

    FG_IPA_EP_AP_MODEM_TX      = 1u,
    FG_IPA_EP_MODEM_AP_TX      = 4u,
    FG_IPA_EP_AP_CMD_TX        = 6u,
    FG_IPA_EP_AP_LAN_RX        = 8u,
    FG_IPA_EP_AP_MODEM_RX      = 9u,
    FG_IPA_EP_MODEM_AP_RX      = 10u,

    /* GSI channel/event commands & TRE flags. */
    GSI_CH_CMD_ALLOCATE        = 0x0u,
    GSI_CH_CMD_START           = 0x1u,
    GSI_CH_CMD_STOP            = 0x2u,
    GSI_CH_CMD_RESET           = 0x9u,
    GSI_CH_CMD_DE_ALLOC        = 0xau,

    GSI_EVT_CMD_ALLOCATE       = 0x0u,
    GSI_EVT_CMD_RESET          = 0x9u,
    GSI_EVT_CMD_DE_ALLOC       = 0xau,
    GSI_GENERIC_ALLOCATE_CH    = 0x2u,
    GSI_EE_MODEM               = 0x1u,

    GSI_REG_CH_CNTXT_4_BASE    = 0x1c010u,
    GSI_REG_CH_CNTXT_6_BASE    = 0x1c018u,
    GSI_REG_EV_CNTXT_6_BASE    = 0x1d018u,

    GSI_RE_XFER                = 0x2u,
    GSI_RE_IMMD_CMD            = 0x3u,
    GSI_TRE_FLAG_CHAIN         = 1u << 0,
    GSI_TRE_FLAG_IEOT          = 1u << 9,
    GSI_TRE_FLAG_BEI           = 1u << 10,
    GSI_TRE_TYPE_SHIFT         = 16u,

    IPA_CMD_IP_V4_FILTER_INIT  = 0x03u,
    IPA_CMD_IP_V6_FILTER_INIT  = 0x04u,
    IPA_CMD_IP_V4_ROUTING_INIT = 0x07u,
    IPA_CMD_IP_V6_ROUTING_INIT = 0x08u,
    IPA_CMD_HDR_INIT_LOCAL     = 0x9u,
    IPA_CMD_REGISTER_WRITE     = 0x0cu,
    IPA_CMD_DMA_SHARED_MEM     = 0x13u,

    FG_IPA_TRE_COUNT           = 128u,
    FG_IPA_LAN_TRE_COUNT       = 16u,
    FG_IPA_TX_SLOTS            = 88u,
    FG_IPA_RX_SLOTS            = 128u,
    FG_IPA_LAN_RX_SLOTS        = 16u,
    FG_IPA_TX_MAX_INFLIGHT     = 87u,
    FG_IPA_BUF_STRIDE          = 2048u,
    FG_IPA_DMA_MIN_BYTES       = 0x80000u,
};

struct FgGsiTre {
    uint64_t addr;
    uint16_t len_opcode;
    uint16_t reserved;
    uint32_t flags;
};

struct FgGsiEvent {
    uint64_t xfer_ptr;
    uint16_t len;
    uint8_t reserved1;
    uint8_t code;
    uint16_t reserved2;
    uint8_t type;
    uint8_t chid;
};

typedef uint32_t (*FgIpaMmioRead32Fn)(void *ctx, uint32_t reg_off);
typedef void (*FgIpaMmioWrite32Fn)(void *ctx, uint32_t reg_off, uint32_t val);

struct FgIpaMmioOps {
    FgIpaMmioRead32Fn ipa_read32;
    FgIpaMmioWrite32Fn ipa_write32;
    FgIpaMmioRead32Fn gsi_read32;
    FgIpaMmioWrite32Fn gsi_write32;
    void *ctx;
};

struct FgIpaConfig {
    uintptr_t ipa_mmio;
    uintptr_t gsi_mmio;
    uintptr_t dma_virt;
    uint64_t dma_iova;
    uint32_t dma_size;
    uintptr_t handoff_va;
    const struct FgIpaMmioOps *mmio_ops;
    uint8_t mux_id;
    uint8_t clock_active;
    uint8_t modem_resetting;
    uint8_t register_qrtr;
    uint32_t ep_type;
    uint32_t ep_iface_id;
};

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
    uint32_t last_qmi_err;
    uint32_t wda_mode;
    uint32_t rpm_diag;
    uint32_t smem_reg;
    uint32_t bcr_val;
    uint32_t loader_diag;
    uint32_t qmi_diag;
    uint32_t hw_diag;
    uint32_t smp2p_diag;
    uint32_t qmi_rx_diag;
    uint32_t gsi_ch_rp;
    uint32_t gsi_ch_wp;
    uint32_t gsi_ev_rp;
    uint32_t gsi_ev_wp;
    uint32_t gsi_ch_state;
    uint32_t gsi_rx_diag;
};
#endif

struct FgIpaStats {
    uint8_t initialized;
    uint8_t clock_active;
    uint8_t modem_resetting;
    uint8_t gsi_ready;
    uint8_t sram_initialized;
    uint8_t ipa_qmi_bound;
    uint8_t wda_qmi_bound;
    uint8_t init_driver_sent;
    uint8_t init_driver_ok;
    uint8_t init_complete_sent;
    uint8_t modem_init_done;
    uint8_t wda_sent;
    uint8_t wda_configured;
    uint8_t tx_flow_paused;
    uint8_t dataplane_ready;
    uint16_t ipa_svc_id;
    uint32_t ipa_node;
    uint32_t ipa_port;
    uint32_t wda_node;
    uint32_t wda_port;
    uint32_t sram_baddr;
    uint32_t sram_size;
    uint32_t tx_packets;
    uint32_t rx_packets;
    uint32_t flow_cmds;
    uint32_t filter_rules_installed;
    uint32_t bus_guard_blocks;
    uint32_t rx_drops;
    uint16_t last_wda_err;
    uint16_t last_ipa_qmi_err;
    uint8_t dpm_seen;
    uint8_t dpm_sent;
    uint8_t dpm_ok;
    uint8_t wda_get_sent;
    uint8_t wda_rounds;
    uint16_t last_dpm_err;
    uint8_t flt_hw_committed;
    uint8_t filter_notif_sent;
    uint8_t endp_desc_sent;
    uint32_t tx_comp_last_us;
    uint32_t tx_comp_max_us;
    uint32_t tx_rx_last_us;
    uint32_t tx_rx_max_us;
    uint32_t tx_since_last_rx;
    uint32_t last_tx_burst_before_rx;
    uint32_t max_poll_gap_us;
    uint32_t tx_tcp_retrans;
    uint32_t rx_tcp_retrans;
    uint8_t wda_rsp_qos_format;
    uint8_t wda_rsp_has_dl_min_padding;
    uint8_t wda_rsp_has_flow_control;
    uint8_t wda_rsp_flow_control;
    uint32_t wda_dl_max_datagrams;
    uint32_t wda_dl_max_size;
    uint32_t wda_ul_max_datagrams;
    uint32_t wda_ul_max_size;
    uint32_t wda_dl_min_padding;
    uint8_t ipa_cfg_received;
    uint8_t ipa_cfg_hw_deaggr;
    int32_t ipa_cfg_peripheral_type;
    int32_t ipa_cfg_ingress_pipe_mode;
    uint32_t ipa_cfg_max_aggr_frame_size;
    uint32_t ipa_cfg_dl_aggr_time_ms;
    uint32_t ipa_cfg_dl_aggr_pkt_limit;
    uint32_t ipa_cfg_dl_aggr_byte_limit;
    uint32_t ipa_cfg_ul_fifo_size;
    uint32_t ipa_cfg_dl_fifo_size;
    uint32_t ipa_cfg_dl_buf_size;
    uint8_t reg_readback_valid;
    uint32_t rb_counter_cfg;
    uint32_t rb_tx_cfg;
    uint32_t rb_state_aggr_active;
    uint32_t rb_ep9_aggr;
    uint32_t rb_ep9_hdr;
    uint32_t rb_ep9_hdr_ext;
    uint32_t rb_ep9_cfg;
    uint32_t rb_ep9_status;
    uint32_t rb_ep1_aggr;
    uint32_t rb_ep1_hdr;
    uint32_t rb_ep1_hdr_ext;
    uint32_t rb_ep1_cfg;
    uint32_t rb_ep1_status;
};

typedef int (*FgCellRxL3Fn)(uint8_t mux_id, const uint8_t *pkt, uint16_t len);
typedef void (*FgIpaTraceFn)(const char *event, unsigned long detail);

/* Platform & QMI wiring. */
void fg_cell_ipa_reset_state(void);
int fg_cell_ipa_init(const struct FgIpaConfig *cfg);
/* fg_cell_ipa_init_default's answer when the loader did not confine the IPA's
 * SMMU streams (memory.h FgIpaSmmuHandoff): the IPA stays off. */
#define FG_IPA_INIT_UNCONFINED (-2)
int fg_cell_ipa_init_default(uintptr_t handoff_va);
int fg_cell_ipa_initialized(void);
void fg_cell_ipa_bind_qmi(FgQmiSendFn send_fn, FgQmiLookupFn lookup_fn);
void fg_cell_ipa_set_clock_active(int active);
void fg_cell_set_modem_resetting(int resetting);
void fg_cell_ipa_on_service(unsigned service, unsigned instance,
                            unsigned node, unsigned port, int alive);
void fg_cell_ipa_on_qmi_rx(unsigned dst_port, unsigned src_node, unsigned src_port,
                           const uint8_t *data, unsigned bytes);
void fg_cell_ipa_poll(void);
void fg_cell_ipa_publish_handoff(uintptr_t handoff_page_va);
void fg_cell_ipa_stats(struct FgIpaStats *out);
void fg_cell_ipa_get_ep_info(uint32_t *ep_type, uint32_t *ep_iface_id);
int fg_ipa_can_dma(void);

/* @tmo-net-ui cellular L3 dataplane interface (raw-IP over QMAP v1, aggr_limit=1). */
int fg_cell_ipa_ready(void);
void fg_cell_ipa_tx_batch(int begin);
int fg_cell_ipa_tx_pending(void);
int fg_cell_qmap_tx(uint8_t mux_id, const uint8_t *ip_pkt, uint16_t len);
int fg_cell_qmap_rx_pop(uint8_t *mux_id, uint8_t *out, uint16_t cap, uint16_t *len);
void fg_cell_ipa_set_rx_cb(FgCellRxL3Fn cb);
void fg_cell_ipa_set_trace_cb(FgIpaTraceFn cb);
int cell_netif_rx_l3(uint8_t mux_id, const uint8_t *pkt, uint16_t len);

#ifdef __cplusplus
}
#endif
