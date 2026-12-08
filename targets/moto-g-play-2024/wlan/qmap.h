#pragma once

#include <stddef.h>
#include <stdint.h>
#include "qmi_cellular.h"

#ifdef __cplusplus
extern "C" {
#endif

/* QMAP v1 raw-IP L3 framing constants (`include/linux/if_rmnet.h`, `rmnet_map.h`). */
enum {
    QMAP_HEADER_SIZE       = 4u,
    QMAP_AGGR_LIMIT        = 1u,
    QMAP_DL_AGGR_LIMIT     = 1u,
    QMAP_DEFAULT_MUX_ID    = 0x01u,
    QMAP_MAX_PACKET_SIZE   = 2048u,
    QMAP_MAX_FRAME_SIZE    = QMAP_HEADER_SIZE + QMAP_MAX_PACKET_SIZE + 4u,

    QMAP_HDR_CD_BIT        = 0x80u,
    QMAP_HDR_NEXT_HDR_BIT  = 0x40u,
    QMAP_HDR_PAD_MASK      = 0x3fu,

    QMAP_CMD_NONE          = 0u,
    QMAP_CMD_FLOW_DISABLE  = 1u,
    QMAP_CMD_FLOW_ENABLE   = 2u,

    QMAP_CMD_TYPE_REQUEST     = 0u,
    QMAP_CMD_TYPE_ACK         = 1u,
    QMAP_CMD_TYPE_UNSUPPORTED = 2u,
    QMAP_CMD_TYPE_INVALID     = 3u,

    QMAP_CMD_FLOW_PAYLOAD_LEN = 16u,
};

/* QMI_WDA (0x1a) and QMI_IPA (0x31 primary, 0x30 legacy fallback) wire constants. */
enum {
    QMI_SVC_IPA_V01        = 0x31u,
    QMI_SVC_IPA_LEGACY     = 0x30u,

    QMI_WDA_SET_DATA_FORMAT = 0x0020u,
    QMI_WDA_GET_DATA_FORMAT = 0x0021u,

    QMI_WDA_LINK_802_3     = 1u,
    QMI_WDA_LINK_RAW_IP    = 2u,
    QMI_WDA_AGG_DISABLED   = 0u,
    QMI_WDA_AGG_QMAP       = 5u,
    QMI_WDA_AGG_QMAP_V5    = 9u,

    QMI_IPA_INDICATION_REGISTER    = 0x0020u,
    QMI_IPA_INIT_DRIVER            = 0x0021u,
    QMI_IPA_INIT_COMPLETE_IND      = 0x0022u,
    QMI_IPA_INSTALL_FILTER_RULE    = 0x0023u,
    QMI_IPA_FILTER_INSTALLED_NOTIF = 0x0024u,
    QMI_IPA_CONFIG                 = 0x0027u,
    QMI_IPA_DRIVER_INIT_COMPLETE   = 0x0035u,
    QMI_IPA_ENDP_DESC_IND          = 0x003fu,

    QMI_IPA_PLATFORM_MSM_ANDROID  = 3u,
    QMI_IPA_IP_V4                 = 0u,
    QMI_IPA_IP_V6                 = 1u,
    QMI_IPA_FILTER_ROUTING_AND_NAT = 0u,
    QMI_IPA_FILTER_ROUTING_ONLY   = 2u,
    QMI_IPA_FILTER_MAX_RULES      = 16u,
    QMI_IPA_FILTER_MEQ32_MAX      = 2u,
    QMI_IPA_ENDP_DESC_MAX         = 8u,

    QMI_IPA_PERIPH_USB            = 0u,
    QMI_IPA_PERIPH_HSIC           = 1u,
    QMI_IPA_PERIPH_PCIE           = 2u,
};

static inline int qmi_is_ipa_service(unsigned service_id)
{
    return service_id == QMI_SVC_IPA_V01 || service_id == QMI_SVC_IPA_LEGACY;
}

struct QmapFrame {
    uint8_t cd_bit;
    uint8_t next_hdr;
    uint8_t pad_len;
    uint8_t mux_id;
    uint8_t ip_version;
    uint16_t pkt_len;
    uint16_t payload_len;
    uint16_t consumed;
    const uint8_t *payload;
};

struct QmapFlowControlCmd {
    uint8_t mux_id;
    uint8_t command_name;
    uint8_t cmd_type;
    uint8_t ip_family;
    uint32_t transaction_id;
    uint16_t flow_control_seq_num;
    uint32_t qos_id;
};

struct QmiWdaDataFormat {
    uint8_t has_qos;
    uint8_t qos_format;
    uint8_t has_ep_info;
    uint8_t has_dl_min_padding;
    uint8_t has_flow_control;
    uint8_t flow_control;
    uint32_t link_protocol;
    uint32_t ul_agg_protocol;
    uint32_t dl_agg_protocol;
    uint32_t ndp_signature;
    uint32_t dl_max_datagrams;
    uint32_t dl_max_size;
    uint32_t ul_max_datagrams;
    uint32_t ul_max_size;
    uint32_t dl_min_padding;
    uint32_t ep_type;
    uint32_t ep_iface_id;
};

struct QmiIpaMemBounds {
    uint32_t start;
    uint32_t end;
};

struct QmiIpaMemRange {
    uint32_t start;
    uint32_t size;
};

struct QmiIpaIndicationRegReq {
    uint8_t has_master_driver_init_complete;
    uint8_t master_driver_init_complete;
    uint8_t has_data_usage_quota_reached;
    uint8_t data_usage_quota_reached;
    uint8_t has_ipa_mhi_ready_ind;
    uint8_t ipa_mhi_ready_ind;
    uint8_t has_endpoint_desc_ind;
    uint8_t endpoint_desc_ind;
    uint8_t has_bw_change_ind;
    uint8_t bw_change_ind;
};

struct QmiIpaInitDriverReq {
    uint8_t has_platform_type;
    uint32_t platform_type;
    uint8_t has_hdr_tbl;
    struct QmiIpaMemBounds hdr_tbl;
    uint8_t has_v4_route_tbl;
    struct QmiIpaMemBounds v4_route_tbl;
    uint8_t has_v6_route_tbl;
    struct QmiIpaMemBounds v6_route_tbl;
    uint8_t has_v4_filter_start;
    uint32_t v4_filter_start;
    uint8_t has_v6_filter_start;
    uint32_t v6_filter_start;
    uint8_t has_modem_mem;
    struct QmiIpaMemRange modem_mem;
    uint8_t has_ctrl_comm_dest_ep;
    uint32_t ctrl_comm_dest_ep;
    uint8_t has_is_ssr_bootup;
    uint8_t is_ssr_bootup;
    uint8_t has_hdr_proc_ctx_tbl;
    struct QmiIpaMemBounds hdr_proc_ctx_tbl;
    uint8_t has_stats_quota;
    struct QmiIpaMemRange stats_quota;
    uint8_t has_smem_info;
    struct QmiIpaMemRange smem_info;
};

struct QmiIpaInitDriverRsp {
    uint8_t has_ctrl_comm_dest_ep;
    uint32_t ctrl_comm_dest_ep;
    uint8_t has_default_ep;
    uint32_t default_ep;
    uint8_t has_modem_init_pending;
    uint8_t modem_init_pending;
};

struct QmiIpaMaskEq32 {
    uint8_t offset;
    uint32_t value;
    uint32_t mask;
};

struct QmiIpaFilterRuleSpec {
    uint32_t filter_spec_id;
    int32_t ip_type;
    uint16_t rule_eq_bitmap;
    uint8_t protocol_eq_present;
    uint8_t protocol_eq;
    uint8_t tos_eq_present;
    uint8_t tos_eq;
    int32_t filter_action;
    uint8_t is_route_tbl_idx_valid;
    uint32_t route_table_index;
    uint8_t is_mux_id_valid;
    uint32_t mux_id;
    uint8_t is_ex_spec;
    uint8_t is_rule_id_valid;
    uint32_t rule_id;
    uint8_t is_rule_hashable;
    uint8_t num_offset_meq_32;
    struct QmiIpaMaskEq32 offset_meq_32[QMI_IPA_FILTER_MEQ32_MAX];
    uint8_t num_ihl_offset_meq_32;
    struct QmiIpaMaskEq32 ihl_offset_meq_32[QMI_IPA_FILTER_MEQ32_MAX];
    uint8_t metadata_eq_present;
    struct QmiIpaMaskEq32 metadata_eq;
};

struct QmiIpaInstallFilterReq {
    uint8_t rule_count;
    struct QmiIpaFilterRuleSpec rules[QMI_IPA_FILTER_MAX_RULES];
    uint8_t has_source_pipe_index;
    uint32_t source_pipe_index;
    uint8_t has_num_ipv4_filters;
    uint32_t num_ipv4_filters;
    uint8_t has_num_ipv6_filters;
    uint32_t num_ipv6_filters;
};

struct QmiIpaInstallFilterRsp {
    uint8_t handle_count;
    uint32_t filter_spec_ids[QMI_IPA_FILTER_MAX_RULES];
    uint32_t filter_handles[QMI_IPA_FILTER_MAX_RULES];
    uint8_t rule_id_count;
    uint32_t rule_ids[QMI_IPA_FILTER_MAX_RULES];
};

struct QmiIpaFilterInstalledNotifReq {
    uint32_t source_pipe_index;
    uint16_t install_status;
    uint8_t handle_count;
    uint32_t filter_spec_ids[QMI_IPA_FILTER_MAX_RULES];
    uint32_t filter_handles[QMI_IPA_FILTER_MAX_RULES];
    uint8_t rule_id_count;
    uint32_t rule_ids[QMI_IPA_FILTER_MAX_RULES];
};

struct QmiIpaEndpDescEntry {
    uint32_t ep_type;
    uint32_t iface_id;
    uint32_t ep_id;
    uint32_t dir;
};

struct QmiIpaEndpDescInd {
    uint8_t ep_count;
    struct QmiIpaEndpDescEntry eps[QMI_IPA_ENDP_DESC_MAX];
    uint8_t has_num_eps;
    uint32_t num_eps;
};

struct QmiIpaConfigReq {
    uint8_t has_peripheral_type;
    int32_t peripheral_type;
    uint8_t has_hw_deaggr_supported;
    uint8_t hw_deaggr_supported;
    uint8_t has_max_aggr_frame_size;
    uint32_t max_aggr_frame_size;
    uint8_t has_ingress_pipe_mode;
    int32_t ingress_pipe_mode;
    uint8_t has_peripheral_speed_info;
    uint32_t peripheral_speed_info;
    uint8_t has_dl_aggr_time_limit;
    uint32_t dl_aggr_time_limit;
    uint8_t has_dl_aggr_pkt_limit;
    uint32_t dl_aggr_pkt_limit;
    uint8_t has_dl_aggr_byte_limit;
    uint32_t dl_aggr_byte_limit;
    uint8_t has_ul_aggr_time_limit;
    uint32_t ul_aggr_time_limit;
    uint8_t has_hw_control_flags;
    uint32_t hw_control_flags;
    uint8_t has_ul_msi_event_threshold;
    uint32_t ul_msi_event_threshold;
    uint8_t has_dl_msi_event_threshold;
    uint32_t dl_msi_event_threshold;
    uint8_t has_ul_fifo_size;
    uint32_t ul_fifo_size;
    uint8_t has_dl_fifo_size;
    uint32_t dl_fifo_size;
    uint8_t has_dl_buf_size;
    uint32_t dl_buf_size;
};

/* QMAP v1 codecs. */
int qmap_ip_version(const uint8_t *pkt, uint16_t len);
int qmap_encode_raw_ip(uint8_t mux_id, const uint8_t *ip_pkt, uint16_t ip_len,
                       int pad_align4, uint8_t *out, uint16_t out_cap,
                       uint16_t *out_len);
int qmap_decode_frame(const uint8_t *frame, uint16_t frame_len,
                      uint8_t aggr_limit, struct QmapFrame *out);
int qmap_encode_flow_cmd(const struct QmapFlowControlCmd *cmd,
                         uint8_t *out, uint16_t out_cap, uint16_t *out_len);
int qmap_decode_flow_cmd(const struct QmapFrame *frame,
                         struct QmapFlowControlCmd *out);

/* QMI_WDA (0x1a) and QMI_DPM (0x2f) codecs. */
enum {
    QMI_DPM_OPEN_PORT  = 0x0020u,
    QMI_DPM_CLOSE_PORT = 0x0021u,
};

struct QmiDpmHwPort {
    uint32_t ep_type;
    uint32_t iface_id;
    uint32_t rx_id; /* modem consumer pipe num (AP -> modem) */
    uint32_t tx_id; /* modem producer pipe num (modem -> AP) */
};

unsigned qmi_wda_build_set_data_format(uint8_t *buf, unsigned cap, uint16_t txn,
                                       const struct QmiWdaDataFormat *cfg);
int qmi_wda_parse_data_format_rsp(const uint8_t *buf, unsigned len,
                                  struct QmiWdaDataFormat *out, uint16_t *err);
unsigned qmi_wda_build_get_data_format(uint8_t *buf, unsigned cap, uint16_t txn,
                                       uint8_t has_ep, uint32_t ep_type,
                                       uint32_t ep_iface_id);
unsigned qmi_dpm_build_open_port_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                     const struct QmiDpmHwPort *hw_port);
int qmi_dpm_parse_open_port_rsp(const uint8_t *buf, unsigned len, uint16_t *err);

/* QMI_IPA (0x31 / 0x30) codecs. */
unsigned qmi_ipa_build_result_rsp(uint8_t *buf, unsigned cap, uint16_t txn,
                                  uint16_t msg_id, uint16_t qmi_result,
                                  uint16_t qmi_error);
unsigned qmi_ipa_build_indication_register_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                               const struct QmiIpaIndicationRegReq *req);
int qmi_ipa_parse_indication_register_req(const uint8_t *buf, unsigned len,
                                          struct QmiIpaIndicationRegReq *out);
unsigned qmi_ipa_build_init_driver_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                       const struct QmiIpaInitDriverReq *req);
int qmi_ipa_parse_init_driver_rsp(const uint8_t *buf, unsigned len,
                                  struct QmiIpaInitDriverRsp *out, uint16_t *err);
unsigned qmi_ipa_build_init_complete_ind(uint8_t *buf, unsigned cap, uint16_t txn,
                                         uint16_t qmi_result, uint16_t qmi_error);
int qmi_ipa_parse_init_complete_ind(const uint8_t *buf, unsigned len,
                                    uint16_t *qmi_result, uint16_t *qmi_error);
unsigned qmi_ipa_build_install_filter_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                          const struct QmiIpaInstallFilterReq *req);
int qmi_ipa_parse_install_filter_req(const uint8_t *buf, unsigned len,
                                     struct QmiIpaInstallFilterReq *out);
unsigned qmi_ipa_build_install_filter_rsp(uint8_t *buf, unsigned cap, uint16_t txn,
                                          uint16_t qmi_result, uint16_t qmi_error,
                                          const struct QmiIpaInstallFilterRsp *rsp);
int qmi_ipa_parse_install_filter_rsp(const uint8_t *buf, unsigned len,
                                     struct QmiIpaInstallFilterRsp *out, uint16_t *err);
unsigned qmi_ipa_build_config_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                  const struct QmiIpaConfigReq *req);
int qmi_ipa_parse_config_req(const uint8_t *buf, unsigned len,
                             struct QmiIpaConfigReq *out);
unsigned qmi_ipa_build_driver_init_complete_req(uint8_t *buf, unsigned cap,
                                                uint16_t txn, uint8_t status);
int qmi_ipa_parse_driver_init_complete_req(const uint8_t *buf, unsigned len,
                                           uint8_t *status_out);
unsigned qmi_ipa_build_install_filter_ex_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                             uint8_t list_tlv,
                                             const struct QmiIpaInstallFilterReq *req);
unsigned qmi_ipa_build_filter_installed_notif_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                                  const struct QmiIpaFilterInstalledNotifReq *req);
int qmi_ipa_parse_filter_installed_notif_req(const uint8_t *buf, unsigned len,
                                             struct QmiIpaFilterInstalledNotifReq *out);
unsigned qmi_ipa_build_endp_desc_ind(uint8_t *buf, unsigned cap, uint16_t txn,
                                     const struct QmiIpaEndpDescInd *ind);
int qmi_ipa_parse_endp_desc_ind(const uint8_t *buf, unsigned len,
                                struct QmiIpaEndpDescInd *out);

#ifdef __cplusplus
}
#endif
