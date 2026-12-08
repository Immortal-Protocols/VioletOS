#include "qmap.h"
#include <string.h>

enum {
    QMI_IPA_FILTER_RULE_WIRE_SIZE    = 150u,
    QMI_IPA_FILTER_SPEC_WIRE_SIZE    = 172u,
    QMI_IPA_FILTER_SPEC_EX_WIRE_SIZE = 173u,
    QMI_IPA_ENDP_DESC_WIRE_SIZE      = 16u,
};

static uint16_t get_be16(const uint8_t *p)
{
    return ((uint16_t)p[0] << 8) | (uint16_t)p[1];
}

static uint32_t get_be32(const uint8_t *p)
{
    return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) |
           ((uint32_t)p[2] << 8) | (uint32_t)p[3];
}

static void put_be16(uint8_t *p, uint16_t v)
{
    p[0] = (uint8_t)((v >> 8) & 0xffu);
    p[1] = (uint8_t)(v & 0xffu);
}

static void put_be32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)((v >> 24) & 0xffu);
    p[1] = (uint8_t)((v >> 16) & 0xffu);
    p[2] = (uint8_t)((v >> 8) & 0xffu);
    p[3] = (uint8_t)(v & 0xffu);
}

static int tlv_add_u32_pair(uint8_t *buf, unsigned *off, unsigned cap,
                            uint8_t tag, uint32_t first, uint32_t second)
{
    uint8_t v[8];
    qmi_put_le32(v, first);
    qmi_put_le32(v + 4, second);
    return qmi_tlv_add(buf, off, cap, tag, v, 8u);
}

static int tlv_add_result(uint8_t *buf, unsigned *off, unsigned cap,
                          uint8_t tag, uint16_t result, uint16_t error)
{
    uint8_t v[4];
    qmi_put_le16(v, result);
    qmi_put_le16(v + 2, error);
    return qmi_tlv_add(buf, off, cap, tag, v, 4u);
}

/** Validate raw L3 IPv4/IPv6 packet header and return version (4, 6, or 0). */
int qmap_ip_version(const uint8_t *pkt, uint16_t len)
{
    uint8_t ver;
    if (!pkt || len == 0u) return 0;
    ver = (uint8_t)(pkt[0] >> 4);
    if (ver == 4u) {
        uint16_t ihl, tot_len;
        if (len < 20u) return 0;
        ihl = (uint16_t)((pkt[0] & 0x0fu) * 4u);
        tot_len = get_be16(pkt + 2);
        if (ihl < 20u || ihl > len || tot_len < ihl || tot_len > len) return 0;
        return 4;
    }
    if (ver == 6u) {
        uint32_t payload_len;
        if (len < 40u) return 0;
        payload_len = get_be16(pkt + 4);
        if (40u + payload_len > (uint32_t)len) return 0;
        return 6;
    }
    return 0;
}

/** Frame a single raw IPv4/IPv6 packet into a QMAP v1 data frame (aggr_limit=1). */
int qmap_encode_raw_ip(uint8_t mux_id, const uint8_t *ip_pkt, uint16_t ip_len,
                       int pad_align4, uint8_t *out, uint16_t out_cap,
                       uint16_t *out_len)
{
    uint8_t pad;
    uint32_t wire_pkt_len;
    if (!ip_pkt || !out || !out_len) return -1;
    if (ip_len == 0u || ip_len > QMAP_MAX_PACKET_SIZE) return -1;
    if (qmap_ip_version(ip_pkt, ip_len) == 0) return -1;

    pad = pad_align4 ? (uint8_t)((4u - (ip_len & 3u)) & 3u) : 0u;
    wire_pkt_len = (uint32_t)ip_len + (uint32_t)pad;
    if (wire_pkt_len > 0xffffu || QMAP_HEADER_SIZE + wire_pkt_len > out_cap) return -1;

    out[0] = (uint8_t)(pad & QMAP_HDR_PAD_MASK);
    out[1] = mux_id;
    put_be16(out + 2, (uint16_t)wire_pkt_len);
    memcpy(out + QMAP_HEADER_SIZE, ip_pkt, ip_len);
    if (pad) memset(out + QMAP_HEADER_SIZE + ip_len, 0, pad);
    *out_len = (uint16_t)(QMAP_HEADER_SIZE + wire_pkt_len);
    return 0;
}

/** Parse and validate one QMAP v1 data or command frame, enforcing aggr_limit when set. */
int qmap_decode_frame(const uint8_t *frame, uint16_t frame_len,
                      uint8_t aggr_limit, struct QmapFrame *out)
{
    uint8_t cd_bit, next_hdr, pad_len;
    uint16_t pkt_len, payload_len;
    uint32_t total_len;
    if (!frame || !out || frame_len < QMAP_HEADER_SIZE) return -1;

    cd_bit = (uint8_t)((frame[0] & QMAP_HDR_CD_BIT) != 0u);
    next_hdr = (uint8_t)((frame[0] & QMAP_HDR_NEXT_HDR_BIT) != 0u);
    pad_len = (uint8_t)(frame[0] & QMAP_HDR_PAD_MASK);
    pkt_len = get_be16(frame + 2);
    if (pkt_len == 0u || pad_len > pkt_len) return -1;

    total_len = QMAP_HEADER_SIZE + (uint32_t)pkt_len;
    if (total_len > frame_len) return -1;
    /* Reject trailing aggregated frames when single-packet QMAP (aggr_limit=1) is configured. */
    if (aggr_limit == 1u && total_len != frame_len) return -2;

    payload_len = (uint16_t)(pkt_len - pad_len);
    if (!cd_bit) {
        int ver = qmap_ip_version(frame + QMAP_HEADER_SIZE, payload_len);
        if (ver == 0) return -1;
        out->ip_version = (uint8_t)ver;
    } else {
        out->ip_version = 0u;
    }

    out->cd_bit = cd_bit;
    out->next_hdr = next_hdr;
    out->pad_len = pad_len;
    out->mux_id = frame[1];
    out->pkt_len = pkt_len;
    out->payload_len = payload_len;
    out->consumed = (uint16_t)total_len;
    out->payload = frame + QMAP_HEADER_SIZE;
    return 0;
}

/** Encode a 20-byte QMAP v1 flow-control command frame (cd_bit=1). */
int qmap_encode_flow_cmd(const struct QmapFlowControlCmd *cmd,
                         uint8_t *out, uint16_t out_cap, uint16_t *out_len)
{
    uint8_t *body;
    if (!cmd || !out || !out_len) return -1;
    if (out_cap < QMAP_HEADER_SIZE + QMAP_CMD_FLOW_PAYLOAD_LEN) return -1;

    out[0] = QMAP_HDR_CD_BIT;
    out[1] = cmd->mux_id;
    put_be16(out + 2, QMAP_CMD_FLOW_PAYLOAD_LEN);

    body = out + QMAP_HEADER_SIZE;
    body[0] = cmd->command_name;
    body[1] = (uint8_t)(cmd->cmd_type & 0x03u);
    body[2] = 0u;
    body[3] = 0u;
    qmi_put_le32(body + 4, cmd->transaction_id);
    qmi_put_le16(body + 8, (uint16_t)(cmd->ip_family & 0x03u));
    put_be16(body + 10, cmd->flow_control_seq_num);
    put_be32(body + 12, cmd->qos_id);

    *out_len = QMAP_HEADER_SIZE + QMAP_CMD_FLOW_PAYLOAD_LEN;
    return 0;
}

/** Decode a QMAP flow-control command payload parsed by qmap_decode_frame(). */
int qmap_decode_flow_cmd(const struct QmapFrame *frame,
                         struct QmapFlowControlCmd *out)
{
    const uint8_t *body;
    if (!frame || !out || !frame->cd_bit || !frame->payload) return -1;
    if (frame->payload_len < QMAP_CMD_FLOW_PAYLOAD_LEN) return -1;

    body = frame->payload;
    out->mux_id = frame->mux_id;
    out->command_name = body[0];
    out->cmd_type = (uint8_t)(body[1] & 0x03u);
    out->transaction_id = qmi_get_le32(body + 4);
    out->ip_family = (uint8_t)(qmi_get_le16(body + 8) & 0x03u);
    out->flow_control_seq_num = get_be16(body + 10);
    out->qos_id = get_be32(body + 12);
    return 0;
}

/** Build a QMI_WDA (0x1a) SET_DATA_FORMAT (0x0020) request for raw-IP + QMAP. */
unsigned qmi_wda_build_set_data_format(uint8_t *buf, unsigned cap, uint16_t txn,
                                       const struct QmiWdaDataFormat *cfg)
{
    unsigned off;
    if (!cfg) return 0u;
    off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDA_SET_DATA_FORMAT);
    if (!off) return 0u;

    if (cfg->has_qos && !qmi_tlv_add_u8(buf, &off, cap, 0x10u, cfg->qos_format)) return 0u;
    if (cfg->link_protocol && !qmi_tlv_add_u32(buf, &off, cap, 0x11u, cfg->link_protocol)) return 0u;
    if (!qmi_tlv_add_u32(buf, &off, cap, 0x12u, cfg->ul_agg_protocol)) return 0u;
    if (!qmi_tlv_add_u32(buf, &off, cap, 0x13u, cfg->dl_agg_protocol)) return 0u;
    if (cfg->ndp_signature && !qmi_tlv_add_u32(buf, &off, cap, 0x14u, cfg->ndp_signature)) return 0u;
    if (cfg->dl_max_datagrams && !qmi_tlv_add_u32(buf, &off, cap, 0x15u, cfg->dl_max_datagrams)) return 0u;
    if (cfg->dl_max_size && !qmi_tlv_add_u32(buf, &off, cap, 0x16u, cfg->dl_max_size)) return 0u;
    if (cfg->has_ep_info && !tlv_add_u32_pair(buf, &off, cap, 0x17u, cfg->ep_type, cfg->ep_iface_id)) return 0u;
    if (cfg->has_ep_info && cfg->dl_agg_protocol == QMI_WDA_AGG_QMAP &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x18u,
                         cfg->has_dl_min_padding ? cfg->dl_min_padding : 0u)) return 0u;
    if (cfg->ul_max_datagrams && !qmi_tlv_add_u32(buf, &off, cap, 0x1bu, cfg->ul_max_datagrams)) return 0u;
    if (cfg->ul_max_size && !qmi_tlv_add_u32(buf, &off, cap, 0x1cu, cfg->ul_max_size)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Parse QMI_WDA SET_DATA_FORMAT / GET_DATA_FORMAT response TLVs. */
int qmi_wda_parse_data_format_rsp(const uint8_t *buf, unsigned len,
                                  struct QmiWdaDataFormat *out, uint16_t *err)
{
    uint16_t res = 1u, code = 0u, msg_id = 0u;
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, tlv_len = 0u, vlen = 0u;
    unsigned off = 7u;
    const uint8_t *val = NULL;

    if (out) memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_RESPONSE) return -1;
    if (msg_id != QMI_WDA_SET_DATA_FORMAT && msg_id != QMI_WDA_GET_DATA_FORMAT) return -1;
    if (!qmi_parse_result_tlv(buf, len, &res, &code)) return -1;
    if (err) *err = code;
    if (res != 0u) return -2;
    if (!out) return 0;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (tag == 0x10u && vlen >= 1u) {
            out->has_qos = 1u;
            out->qos_format = val[0];
        } else if (tag == 0x1bu && vlen >= 1u) {
            out->has_flow_control = 1u;
            out->flow_control = val[0];
        } else if (vlen >= 4u) {
            uint32_t v = qmi_get_le32(val);
            switch (tag) {
            case 0x11u: out->link_protocol = v; break;
            case 0x12u: out->ul_agg_protocol = v; break;
            case 0x13u: out->dl_agg_protocol = v; break;
            case 0x14u: out->ndp_signature = v; break;
            case 0x15u: out->dl_max_datagrams = v; break;
            case 0x16u: out->dl_max_size = v; break;
            case 0x17u: out->ul_max_datagrams = v; break;
            case 0x18u: out->ul_max_size = v; break;
            case 0x1au:
                out->has_dl_min_padding = 1u;
                out->dl_min_padding = v;
                break;
            default: break;
            }
        }
    }
    return 0;
}

/** Build a QMI_WDA (0x1a) GET_DATA_FORMAT (0x0021) request. */
unsigned qmi_wda_build_get_data_format(uint8_t *buf, unsigned cap, uint16_t txn,
                                       uint8_t has_ep, uint32_t ep_type,
                                       uint32_t ep_iface_id)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDA_GET_DATA_FORMAT);
    if (!off) return 0u;
    if (has_ep && !tlv_add_u32_pair(buf, &off, cap, 0x10u, ep_type, ep_iface_id)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Build a QMI_DPM (0x2f) OPEN_PORT (0x0020) request with TLV 0x11 hardware_data_port_list. */
unsigned qmi_dpm_build_open_port_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                     const struct QmiDpmHwPort *hw_port)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_DPM_OPEN_PORT);
    if (!off) return 0u;
    if (hw_port) {
        uint8_t v[17];
        v[0] = 1u;
        qmi_put_le32(v + 1u, hw_port->ep_type);
        qmi_put_le32(v + 5u, hw_port->iface_id);
        qmi_put_le32(v + 9u, hw_port->rx_id);
        qmi_put_le32(v + 13u, hw_port->tx_id);
        if (!qmi_tlv_add(buf, &off, cap, 0x11u, v, (uint16_t)sizeof(v))) return 0u;
    }
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_DPM (0x2f) OPEN_PORT (0x0020) response TLV 0x02 result. */
int qmi_dpm_parse_open_port_rsp(const uint8_t *buf, unsigned len, uint16_t *err)
{
    uint16_t res = 1u, code = 0u, msg_id = 0u, txn = 0u, tlv_len = 0u;
    uint8_t cntl = 0u;
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_RESPONSE || msg_id != QMI_DPM_OPEN_PORT) return -1;
    if (!qmi_parse_result_tlv(buf, len, &res, &code)) return -1;
    if (err) *err = code;
    return (res == 0u) ? 0 : -2;
}

static void pack_mask_eq32(uint8_t *dst, const struct QmiIpaMaskEq32 *eq)
{
    dst[0] = eq->offset;
    qmi_put_le32(dst + 1u, eq->value);
    qmi_put_le32(dst + 5u, eq->mask);
}

static void unpack_mask_eq32(const uint8_t *src, struct QmiIpaMaskEq32 *eq)
{
    eq->offset = src[0];
    eq->value = qmi_get_le32(src + 1u);
    eq->mask = qmi_get_le32(src + 5u);
}

static void pack_filter_spec_wire(uint8_t *dst, const struct QmiIpaFilterRuleSpec *r, int is_ex)
{
    unsigned wire_sz = is_ex ? QMI_IPA_FILTER_SPEC_EX_WIRE_SIZE : QMI_IPA_FILTER_SPEC_WIRE_SIZE;
    uint8_t *rule = dst + (is_ex ? 4u : 8u);
    uint8_t *tail = rule + QMI_IPA_FILTER_RULE_WIRE_SIZE;
    uint8_t n_meq, n_imeq;

    memset(dst, 0, wire_sz);
    if (is_ex) {
        qmi_put_le32(dst + 0u, (uint32_t)r->ip_type);
    } else {
        qmi_put_le32(dst + 0u, r->filter_spec_id);
        qmi_put_le32(dst + 4u, (uint32_t)r->ip_type);
    }

    qmi_put_le16(rule + 0u, r->rule_eq_bitmap);
    rule[2] = r->tos_eq_present;
    rule[3] = r->tos_eq;
    rule[4] = r->protocol_eq_present;
    rule[5] = r->protocol_eq;

    n_meq = r->num_offset_meq_32 <= QMI_IPA_FILTER_MEQ32_MAX ?
            r->num_offset_meq_32 : QMI_IPA_FILTER_MEQ32_MAX;
    rule[17] = n_meq;
    for (unsigned i = 0u; i < n_meq; i++)
        pack_mask_eq32(rule + 18u + i * 9u, &r->offset_meq_32[i]);

    n_imeq = r->num_ihl_offset_meq_32 <= QMI_IPA_FILTER_MEQ32_MAX ?
             r->num_ihl_offset_meq_32 : QMI_IPA_FILTER_MEQ32_MAX;
    rule[53] = n_imeq;
    for (unsigned i = 0u; i < n_imeq; i++)
        pack_mask_eq32(rule + 54u + i * 9u, &r->ihl_offset_meq_32[i]);

    rule[139] = r->metadata_eq_present;
    if (r->metadata_eq_present)
        pack_mask_eq32(rule + 140u, &r->metadata_eq);

    qmi_put_le32(tail + 0u, (uint32_t)r->filter_action);
    tail[4] = r->is_route_tbl_idx_valid;
    qmi_put_le32(tail + 5u, r->route_table_index);
    tail[9] = r->is_mux_id_valid;
    qmi_put_le32(tail + 10u, r->mux_id);
    if (is_ex) {
        qmi_put_le32(tail + 14u, r->rule_id);
        tail[18] = r->is_rule_hashable;
    }
}

static void unpack_filter_spec_wire(const uint8_t *src, struct QmiIpaFilterRuleSpec *r, int is_ex)
{
    const uint8_t *rule = src + (is_ex ? 4u : 8u);
    const uint8_t *tail = rule + QMI_IPA_FILTER_RULE_WIRE_SIZE;
    uint8_t n_meq, n_imeq;

    memset(r, 0, sizeof(*r));
    r->is_ex_spec = (uint8_t)(is_ex ? 1u : 0u);
    if (is_ex) {
        r->ip_type = (int32_t)qmi_get_le32(src + 0u);
    } else {
        r->filter_spec_id = qmi_get_le32(src + 0u);
        r->ip_type = (int32_t)qmi_get_le32(src + 4u);
    }

    r->rule_eq_bitmap = qmi_get_le16(rule + 0u);
    r->tos_eq_present = rule[2];
    r->tos_eq = rule[3];
    r->protocol_eq_present = rule[4];
    r->protocol_eq = rule[5];

    n_meq = rule[17];
    r->num_offset_meq_32 = n_meq <= QMI_IPA_FILTER_MEQ32_MAX ? n_meq : QMI_IPA_FILTER_MEQ32_MAX;
    for (unsigned i = 0u; i < r->num_offset_meq_32; i++)
        unpack_mask_eq32(rule + 18u + i * 9u, &r->offset_meq_32[i]);

    n_imeq = rule[53];
    r->num_ihl_offset_meq_32 = n_imeq <= QMI_IPA_FILTER_MEQ32_MAX ? n_imeq : QMI_IPA_FILTER_MEQ32_MAX;
    for (unsigned i = 0u; i < r->num_ihl_offset_meq_32; i++)
        unpack_mask_eq32(rule + 54u + i * 9u, &r->ihl_offset_meq_32[i]);

    r->metadata_eq_present = rule[139];
    if (r->metadata_eq_present)
        unpack_mask_eq32(rule + 140u, &r->metadata_eq);

    r->filter_action = (int32_t)qmi_get_le32(tail + 0u);
    r->is_route_tbl_idx_valid = tail[4];
    r->route_table_index = qmi_get_le32(tail + 5u);
    r->is_mux_id_valid = tail[9];
    r->mux_id = qmi_get_le32(tail + 10u);
    if (is_ex) {
        r->is_rule_id_valid = 1u;
        r->rule_id = qmi_get_le32(tail + 14u);
        r->is_rule_hashable = tail[18];
    }
}

static int tlv_add_u32_pair_list(uint8_t *buf, unsigned *off, unsigned cap,
                                 uint8_t tag, uint8_t count,
                                 const uint32_t *first, const uint32_t *second)
{
    uint8_t tmp[1u + QMI_IPA_FILTER_MAX_RULES * 8u];
    uint8_t n = count <= QMI_IPA_FILTER_MAX_RULES ? count : QMI_IPA_FILTER_MAX_RULES;
    tmp[0] = n;
    for (unsigned i = 0u; i < n; i++) {
        qmi_put_le32(tmp + 1u + i * 8u, first[i]);
        qmi_put_le32(tmp + 5u + i * 8u, second[i]);
    }
    return qmi_tlv_add(buf, off, cap, tag, tmp, (uint16_t)(1u + (unsigned)n * 8u));
}

static int tlv_add_u32_list(uint8_t *buf, unsigned *off, unsigned cap,
                            uint8_t tag, uint8_t count, const uint32_t *vals)
{
    uint8_t tmp[1u + QMI_IPA_FILTER_MAX_RULES * 4u];
    uint8_t n = count <= QMI_IPA_FILTER_MAX_RULES ? count : QMI_IPA_FILTER_MAX_RULES;
    tmp[0] = n;
    for (unsigned i = 0u; i < n; i++)
        qmi_put_le32(tmp + 1u + i * 4u, vals[i]);
    return qmi_tlv_add(buf, off, cap, tag, tmp, (uint16_t)(1u + (unsigned)n * 4u));
}

/** Build a QMI_IPA INSTALL_FILTER_RULE (0x0023) request using TLV `list_tlv` (`0x10`, `0x15`, `0x16`). */
unsigned qmi_ipa_build_install_filter_ex_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                             uint8_t list_tlv,
                                             const struct QmiIpaInstallFilterReq *req)
{
    unsigned off, tlv_vlen, wire_sz;
    int is_ex;
    if (!req || req->rule_count > QMI_IPA_FILTER_MAX_RULES) return 0u;
    if (list_tlv != 0x10u && list_tlv != 0x15u && list_tlv != 0x16u) return 0u;
    is_ex = (list_tlv != 0x10u);
    wire_sz = is_ex ? QMI_IPA_FILTER_SPEC_EX_WIRE_SIZE : QMI_IPA_FILTER_SPEC_WIRE_SIZE;

    off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_IPA_INSTALL_FILTER_RULE);
    if (!off) return 0u;
    if (req->rule_count > 0u) {
        tlv_vlen = 1u + (unsigned)req->rule_count * wire_sz;
        if (off + 3u + tlv_vlen > cap) return 0u;
        buf[off++] = list_tlv;
        qmi_put_le16(buf + off, (uint16_t)tlv_vlen);
        off += 2u;
        buf[off++] = req->rule_count;
        for (unsigned i = 0u; i < req->rule_count; i++) {
            pack_filter_spec_wire(buf + off, &req->rules[i], is_ex);
            off += wire_sz;
        }
    }
    if (req->has_source_pipe_index) {
        uint8_t v[4];
        qmi_put_le32(v, req->source_pipe_index);
        if (!qmi_tlv_add(buf, &off, cap, 0x11u, v, 4u)) return 0u;
    }
    if (req->has_num_ipv4_filters) {
        uint8_t v[4];
        qmi_put_le32(v, req->num_ipv4_filters);
        if (!qmi_tlv_add(buf, &off, cap, 0x12u, v, 4u)) return 0u;
    }
    if (req->has_num_ipv6_filters) {
        uint8_t v[4];
        qmi_put_le32(v, req->num_ipv6_filters);
        if (!qmi_tlv_add(buf, &off, cap, 0x13u, v, 4u)) return 0u;
    }
    return qmi_msg_finish(buf, off);
}

/** Build a QMI_IPA FILTER_INSTALLED_NOTIF (0x0024) request. */
unsigned qmi_ipa_build_filter_installed_notif_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                                  const struct QmiIpaFilterInstalledNotifReq *req)
{
    unsigned off;
    uint8_t pipe_le[4], status_le[2];
    if (!req || req->handle_count > QMI_IPA_FILTER_MAX_RULES ||
        req->rule_id_count > QMI_IPA_FILTER_MAX_RULES)
        return 0u;
    off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_IPA_FILTER_INSTALLED_NOTIF);
    if (!off) return 0u;
    qmi_put_le32(pipe_le, req->source_pipe_index);
    if (!qmi_tlv_add(buf, &off, cap, 0x01u, pipe_le, 4u)) return 0u;
    qmi_put_le16(status_le, req->install_status);
    if (!qmi_tlv_add(buf, &off, cap, 0x02u, status_le, 2u)) return 0u;
    if (!tlv_add_u32_pair_list(buf, &off, cap, 0x03u, req->handle_count,
                               req->filter_spec_ids, req->filter_handles))
        return 0u;
    if (req->rule_id_count > 0u) {
        if (!tlv_add_u32_list(buf, &off, cap, 0x17u, req->rule_id_count, req->rule_ids))
            return 0u;
    }
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA FILTER_INSTALLED_NOTIF (0x0024) request. */
int qmi_ipa_parse_filter_installed_notif_req(const uint8_t *buf, unsigned len,
                                             struct QmiIpaFilterInstalledNotifReq *out)
{
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u, vlen = 0u;
    const uint8_t *val = 0;
    unsigned off = 7u;
    int seen_pipe = 0, seen_status = 0, seen_handles = 0;

    if (!out) return -1;
    memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_REQUEST || msg_id != QMI_IPA_FILTER_INSTALLED_NOTIF) return -1;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (tag == 0x01u && vlen >= 4u) {
            out->source_pipe_index = qmi_get_le32(val);
            seen_pipe = 1;
        } else if (tag == 0x02u && vlen >= 2u) {
            out->install_status = qmi_get_le16(val);
            seen_status = 1;
        } else if (tag == 0x03u && vlen >= 1u) {
            uint8_t n = val[0];
            if (1u + (unsigned)n * 8u > vlen) return -1;
            out->handle_count = n < QMI_IPA_FILTER_MAX_RULES ? n : QMI_IPA_FILTER_MAX_RULES;
            for (unsigned i = 0u; i < out->handle_count; i++) {
                out->filter_spec_ids[i] = qmi_get_le32(val + 1u + i * 8u);
                out->filter_handles[i] = qmi_get_le32(val + 5u + i * 8u);
            }
            seen_handles = 1;
        } else if (tag == 0x17u && vlen >= 1u) {
            uint8_t n = val[0];
            if (1u + (unsigned)n * 4u > vlen) return -1;
            out->rule_id_count = n < QMI_IPA_FILTER_MAX_RULES ? n : QMI_IPA_FILTER_MAX_RULES;
            for (unsigned i = 0u; i < out->rule_id_count; i++)
                out->rule_ids[i] = qmi_get_le32(val + 1u + i * 4u);
        }
    }
    return (seen_pipe && seen_status && seen_handles) ? 0 : -1;
}

/** Build a QMI_IPA ENDP_DESC_IND (0x003f) indication. */
unsigned qmi_ipa_build_endp_desc_ind(uint8_t *buf, unsigned cap, uint16_t txn,
                                     const struct QmiIpaEndpDescInd *ind)
{
    unsigned off;
    if (!ind || ind->ep_count > QMI_IPA_ENDP_DESC_MAX) return 0u;
    off = qmi_msg_init(buf, cap, QMI_CNTL_INDICATION, txn, QMI_IPA_ENDP_DESC_IND);
    if (!off) return 0u;
    if (ind->ep_count > 0u) {
        uint8_t v[1u + QMI_IPA_ENDP_DESC_MAX * QMI_IPA_ENDP_DESC_WIRE_SIZE];
        v[0] = ind->ep_count;
        for (unsigned i = 0u; i < ind->ep_count; i++) {
            uint8_t *dst = v + 1u + i * QMI_IPA_ENDP_DESC_WIRE_SIZE;
            qmi_put_le32(dst + 0u, ind->eps[i].ep_type);
            qmi_put_le32(dst + 4u, ind->eps[i].iface_id);
            qmi_put_le32(dst + 8u, ind->eps[i].ep_id);
            qmi_put_le32(dst + 12u, ind->eps[i].dir);
        }
        if (!qmi_tlv_add(buf, &off, cap, 0x10u, v,
                         (uint16_t)(1u + (unsigned)ind->ep_count * QMI_IPA_ENDP_DESC_WIRE_SIZE)))
            return 0u;
    }
    if (ind->has_num_eps) {
        uint8_t num_le[4];
        qmi_put_le32(num_le, ind->num_eps);
        if (!qmi_tlv_add(buf, &off, cap, 0x11u, num_le, 4u)) return 0u;
    }
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA ENDP_DESC_IND (0x003f) indication. */
int qmi_ipa_parse_endp_desc_ind(const uint8_t *buf, unsigned len,
                                struct QmiIpaEndpDescInd *out)
{
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u, vlen = 0u;
    const uint8_t *val = 0;
    unsigned off = 7u;

    if (!out) return -1;
    memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_INDICATION || msg_id != QMI_IPA_ENDP_DESC_IND) return -1;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (tag == 0x10u && vlen >= 1u) {
            uint8_t n = val[0];
            if (1u + (unsigned)n * QMI_IPA_ENDP_DESC_WIRE_SIZE > vlen) return -1;
            out->ep_count = n < QMI_IPA_ENDP_DESC_MAX ? n : QMI_IPA_ENDP_DESC_MAX;
            for (unsigned i = 0u; i < out->ep_count; i++) {
                const uint8_t *src = val + 1u + i * QMI_IPA_ENDP_DESC_WIRE_SIZE;
                out->eps[i].ep_type = qmi_get_le32(src + 0u);
                out->eps[i].iface_id = qmi_get_le32(src + 4u);
                out->eps[i].ep_id = qmi_get_le32(src + 8u);
                out->eps[i].dir = qmi_get_le32(src + 12u);
            }
        } else if (tag == 0x11u && vlen >= 4u) {
            out->has_num_eps = 1u;
            out->num_eps = qmi_get_le32(val);
        }
    }
    return 0;
}

/** Build a minimal QMI_IPA response containing standard TLV 0x02 result. */
unsigned qmi_ipa_build_result_rsp(uint8_t *buf, unsigned cap, uint16_t txn,
                                  uint16_t msg_id, uint16_t qmi_result,
                                  uint16_t qmi_error)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_RESPONSE, txn, msg_id);
    if (!off) return 0u;
    if (!tlv_add_result(buf, &off, cap, 0x02u, qmi_result, qmi_error)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Build a QMI_IPA INDICATION_REGISTER (0x0020) request. */
unsigned qmi_ipa_build_indication_register_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                               const struct QmiIpaIndicationRegReq *req)
{
    unsigned off;
    if (!req) return 0u;
    off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_IPA_INDICATION_REGISTER);
    if (!off) return 0u;
    if (req->has_master_driver_init_complete &&
        !qmi_tlv_add_u8(buf, &off, cap, 0x10u, req->master_driver_init_complete)) return 0u;
    if (req->has_data_usage_quota_reached &&
        !qmi_tlv_add_u8(buf, &off, cap, 0x11u, req->data_usage_quota_reached)) return 0u;
    if (req->has_ipa_mhi_ready_ind &&
        !qmi_tlv_add_u8(buf, &off, cap, 0x12u, req->ipa_mhi_ready_ind)) return 0u;
    if (req->has_endpoint_desc_ind &&
        !qmi_tlv_add_u8(buf, &off, cap, 0x13u, req->endpoint_desc_ind)) return 0u;
    if (req->has_bw_change_ind &&
        !qmi_tlv_add_u8(buf, &off, cap, 0x14u, req->bw_change_ind)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Parse an incoming QMI_IPA INDICATION_REGISTER (0x0020) request. */
int qmi_ipa_parse_indication_register_req(const uint8_t *buf, unsigned len,
                                          struct QmiIpaIndicationRegReq *out)
{
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u, vlen = 0u;
    unsigned off = 7u;
    const uint8_t *val = NULL;

    if (!out) return -1;
    memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_REQUEST || msg_id != QMI_IPA_INDICATION_REGISTER) return -1;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (vlen < 1u) continue;
        switch (tag) {
        case 0x10u: out->has_master_driver_init_complete = 1u; out->master_driver_init_complete = val[0]; break;
        case 0x11u: out->has_data_usage_quota_reached = 1u; out->data_usage_quota_reached = val[0]; break;
        case 0x12u: out->has_ipa_mhi_ready_ind = 1u; out->ipa_mhi_ready_ind = val[0]; break;
        case 0x13u: out->has_endpoint_desc_ind = 1u; out->endpoint_desc_ind = val[0]; break;
        case 0x14u: out->has_bw_change_ind = 1u; out->bw_change_ind = val[0]; break;
        default: break;
        }
    }
    return 0;
}

/** Build a QMI_IPA INIT_DRIVER (0x0021) request announcing IPA SRAM partitioning. */
unsigned qmi_ipa_build_init_driver_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                       const struct QmiIpaInitDriverReq *req)
{
    unsigned off;
    if (!req) return 0u;
    off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_IPA_INIT_DRIVER);
    if (!off) return 0u;

    if (req->has_platform_type && !qmi_tlv_add_u32(buf, &off, cap, 0x10u, req->platform_type)) return 0u;
    if (req->has_hdr_tbl &&
        !tlv_add_u32_pair(buf, &off, cap, 0x11u, req->hdr_tbl.start, req->hdr_tbl.end)) return 0u;
    if (req->has_v4_route_tbl &&
        !tlv_add_u32_pair(buf, &off, cap, 0x12u, req->v4_route_tbl.start, req->v4_route_tbl.end)) return 0u;
    if (req->has_v6_route_tbl &&
        !tlv_add_u32_pair(buf, &off, cap, 0x13u, req->v6_route_tbl.start, req->v6_route_tbl.end)) return 0u;
    if (req->has_v4_filter_start &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x14u, req->v4_filter_start)) return 0u;
    if (req->has_v6_filter_start &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x15u, req->v6_filter_start)) return 0u;
    if (req->has_modem_mem &&
        !tlv_add_u32_pair(buf, &off, cap, 0x16u, req->modem_mem.start, req->modem_mem.size)) return 0u;
    if (req->has_ctrl_comm_dest_ep &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x17u, req->ctrl_comm_dest_ep)) return 0u;
    if (req->has_is_ssr_bootup &&
        !qmi_tlv_add_u8(buf, &off, cap, 0x18u, req->is_ssr_bootup)) return 0u;
    if (req->has_hdr_proc_ctx_tbl &&
        !tlv_add_u32_pair(buf, &off, cap, 0x19u, req->hdr_proc_ctx_tbl.start, req->hdr_proc_ctx_tbl.end)) return 0u;
    if (req->has_stats_quota) {
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x1fu, req->stats_quota.start)) return 0u;
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x20u, req->stats_quota.size)) return 0u;
    }
    if (req->has_smem_info &&
        !tlv_add_u32_pair(buf, &off, cap, 0x24u, req->smem_info.start, req->smem_info.size)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA INIT_DRIVER (0x0021) response. */
int qmi_ipa_parse_init_driver_rsp(const uint8_t *buf, unsigned len,
                                  struct QmiIpaInitDriverRsp *out, uint16_t *err)
{
    uint16_t res = 1u, code = 0u, msg_id = 0u;
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, tlv_len = 0u, vlen = 0u;
    unsigned off = 7u;
    const uint8_t *val = NULL;

    if (out) memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_RESPONSE || msg_id != QMI_IPA_INIT_DRIVER) return -1;
    if (!qmi_parse_result_tlv(buf, len, &res, &code)) return -1;
    if (err) *err = code;
    if (res != 0u) return -2;
    if (!out) return 0;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (tag == 0x10u && vlen >= 4u) {
            out->has_ctrl_comm_dest_ep = 1u;
            out->ctrl_comm_dest_ep = qmi_get_le32(val);
        } else if (tag == 0x11u && vlen >= 4u) {
            out->has_default_ep = 1u;
            out->default_ep = qmi_get_le32(val);
        } else if (tag == 0x12u && vlen >= 1u) {
            out->has_modem_init_pending = 1u;
            out->modem_init_pending = val[0];
        }
    }
    return 0;
}

/** Build a QMI_IPA INIT_COMPLETE_IND (0x0022) indication. */
unsigned qmi_ipa_build_init_complete_ind(uint8_t *buf, unsigned cap, uint16_t txn,
                                         uint16_t qmi_result, uint16_t qmi_error)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_INDICATION, txn, QMI_IPA_INIT_COMPLETE_IND);
    if (!off) return 0u;
    if (!tlv_add_result(buf, &off, cap, 0x02u, qmi_result, qmi_error)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA INIT_COMPLETE_IND (0x0022) indication. */
int qmi_ipa_parse_init_complete_ind(const uint8_t *buf, unsigned len,
                                    uint16_t *qmi_result, uint16_t *qmi_error)
{
    uint8_t cntl = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u;
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_INDICATION || msg_id != QMI_IPA_INIT_COMPLETE_IND) return -1;
    return qmi_parse_result_tlv(buf, len, qmi_result, qmi_error) ? 0 : -1;
}

/** Encode one ipa_filter_spec_type_v01 entry directly into a QMI TLV buffer. */
static void pack_filter_spec(uint8_t *dst, const struct QmiIpaFilterRuleSpec *r)
{
    memset(dst, 0, QMI_IPA_FILTER_SPEC_WIRE_SIZE);
    qmi_put_le32(dst + 0, r->filter_spec_id);
    qmi_put_le32(dst + 4, (uint32_t)r->ip_type);

    /* Embedded 150-byte ipa_filter_rule_type_v01 begins at offset 8. */
    qmi_put_le16(dst + 8, r->rule_eq_bitmap);
    dst[10] = r->tos_eq_present;
    dst[11] = r->tos_eq;
    dst[12] = r->protocol_eq_present;
    dst[13] = r->protocol_eq;

    /* Footer fields follow offset 8 + 150 = 158. */
    qmi_put_le32(dst + 158, (uint32_t)r->filter_action);
    dst[162] = r->is_route_tbl_idx_valid;
    qmi_put_le32(dst + 163, r->route_table_index);
    dst[167] = r->is_mux_id_valid;
    qmi_put_le32(dst + 168, r->mux_id);
}

/** Decode one ipa_filter_spec_type_v01 entry from a QMI TLV payload. */

/** Build a QMI_IPA INSTALL_FILTER_RULE (0x0023) request without large stack buffers. */
unsigned qmi_ipa_build_install_filter_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                          const struct QmiIpaInstallFilterReq *req)
{
    unsigned off;
    if (!req || req->rule_count > QMI_IPA_FILTER_MAX_RULES) return 0u;
    off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_IPA_INSTALL_FILTER_RULE);
    if (!off) return 0u;

    if (req->rule_count > 0u) {
        unsigned tlv_vlen = 1u + (unsigned)req->rule_count * QMI_IPA_FILTER_SPEC_WIRE_SIZE;
        if (off + 3u + tlv_vlen > cap) return 0u;
        buf[off++] = 0x10u;
        qmi_put_le16(buf + off, (uint16_t)tlv_vlen);
        off += 2u;
        buf[off++] = req->rule_count;
        for (unsigned i = 0u; i < req->rule_count; i++) {
            pack_filter_spec(buf + off, &req->rules[i]);
            off += QMI_IPA_FILTER_SPEC_WIRE_SIZE;
        }
    }
    if (req->has_source_pipe_index &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x11u, req->source_pipe_index)) return 0u;
    if (req->has_num_ipv4_filters &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x12u, req->num_ipv4_filters)) return 0u;
    if (req->has_num_ipv6_filters &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x13u, req->num_ipv6_filters)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA INSTALL_FILTER_RULE (0x0023) request. */
int qmi_ipa_parse_install_filter_req(const uint8_t *buf, unsigned len,
                                     struct QmiIpaInstallFilterReq *out)
{
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u, vlen = 0u;
    unsigned off = 7u;
    const uint8_t *val = NULL;

    if (!out) return -1;
    memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_REQUEST || msg_id != QMI_IPA_INSTALL_FILTER_RULE) return -1;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if ((tag == 0x10u || tag == 0x15u || tag == 0x16u) && vlen >= 1u) {
            uint8_t count = val[0];
            int is_ex = (tag != 0x10u);
            unsigned wire_sz = is_ex ? QMI_IPA_FILTER_SPEC_EX_WIRE_SIZE :
                                       QMI_IPA_FILTER_SPEC_WIRE_SIZE;
            unsigned base = out->rule_count;
            unsigned room = (base < QMI_IPA_FILTER_MAX_RULES) ?
                            (QMI_IPA_FILTER_MAX_RULES - base) : 0u;
            unsigned add = (unsigned)count < room ? (unsigned)count : room;
            if (1u + (unsigned)count * wire_sz > vlen) return -1;
            for (unsigned i = 0u; i < add; i++)
                unpack_filter_spec_wire(val + 1u + i * wire_sz, &out->rules[base + i], is_ex);
            out->rule_count = (uint8_t)(base + add);
        } else if (tag == 0x11u && vlen >= 4u) {
            out->has_source_pipe_index = 1u;
            out->source_pipe_index = qmi_get_le32(val);
        } else if (tag == 0x12u && vlen >= 4u) {
            out->has_num_ipv4_filters = 1u;
            out->num_ipv4_filters = qmi_get_le32(val);
        } else if (tag == 0x13u && vlen >= 4u) {
            out->has_num_ipv6_filters = 1u;
            out->num_ipv6_filters = qmi_get_le32(val);
        }
    }
    return 0;
}

/** Build a QMI_IPA INSTALL_FILTER_RULE (0x0023) response with filter handles. */
unsigned qmi_ipa_build_install_filter_rsp(uint8_t *buf, unsigned cap, uint16_t txn,
                                          uint16_t qmi_result, uint16_t qmi_error,
                                          const struct QmiIpaInstallFilterRsp *rsp)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_RESPONSE, txn, QMI_IPA_INSTALL_FILTER_RULE);
    if (!off) return 0u;
    if (!tlv_add_result(buf, &off, cap, 0x02u, qmi_result, qmi_error)) return 0u;
    if (rsp && rsp->handle_count > 0u) {
        unsigned n = rsp->handle_count <= QMI_IPA_FILTER_MAX_RULES ? rsp->handle_count : QMI_IPA_FILTER_MAX_RULES;
        unsigned tlv_vlen = 1u + n * 8u;
        if (off + 3u + tlv_vlen > cap) return 0u;
        buf[off++] = 0x10u;
        qmi_put_le16(buf + off, (uint16_t)tlv_vlen);
        off += 2u;
        buf[off++] = (uint8_t)n;
        for (unsigned i = 0u; i < n; i++) {
            qmi_put_le32(buf + off, rsp->filter_spec_ids[i]);
            qmi_put_le32(buf + off + 4u, rsp->filter_handles[i]);
            off += 8u;
        }
    }
    if (rsp && rsp->rule_id_count > 0u) {
        unsigned n = rsp->rule_id_count <= QMI_IPA_FILTER_MAX_RULES ? rsp->rule_id_count : QMI_IPA_FILTER_MAX_RULES;
        unsigned tlv_vlen = 1u + n * 4u;
        if (off + 3u + tlv_vlen > cap) return 0u;
        buf[off++] = 0x11u;
        qmi_put_le16(buf + off, (uint16_t)tlv_vlen);
        off += 2u;
        buf[off++] = (uint8_t)n;
        for (unsigned i = 0u; i < n; i++) {
            qmi_put_le32(buf + off, rsp->rule_ids[i]);
            off += 4u;
        }
    }
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA INSTALL_FILTER_RULE (0x0023) response. */
int qmi_ipa_parse_install_filter_rsp(const uint8_t *buf, unsigned len,
                                     struct QmiIpaInstallFilterRsp *out, uint16_t *err)
{
    uint16_t res = 1u, code = 0u, msg_id = 0u;
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, tlv_len = 0u, vlen = 0u;
    unsigned off = 7u;
    const uint8_t *val = NULL;

    if (out) memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_RESPONSE || msg_id != QMI_IPA_INSTALL_FILTER_RULE) return -1;
    if (!qmi_parse_result_tlv(buf, len, &res, &code)) return -1;
    if (err) *err = code;
    if (res != 0u) return -2;
    if (!out) return 0;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (tag == 0x10u && vlen >= 1u) {
            uint8_t n = val[0];
            if (1u + (unsigned)n * 8u > vlen) return -1;
            out->handle_count = n < QMI_IPA_FILTER_MAX_RULES ? n : QMI_IPA_FILTER_MAX_RULES;
            for (unsigned i = 0u; i < out->handle_count; i++) {
                out->filter_spec_ids[i] = qmi_get_le32(val + 1u + i * 8u);
                out->filter_handles[i] = qmi_get_le32(val + 5u + i * 8u);
            }
        } else if (tag == 0x11u && vlen >= 1u) {
            uint8_t n = val[0];
            if (1u + (unsigned)n * 4u > vlen) return -1;
            out->rule_id_count = n < QMI_IPA_FILTER_MAX_RULES ? n : QMI_IPA_FILTER_MAX_RULES;
            for (unsigned i = 0u; i < out->rule_id_count; i++)
                out->rule_ids[i] = qmi_get_le32(val + 1u + i * 4u);
        }
    }
    return 0;
}

/** Build a QMI_IPA CONFIG (0x0027) request. */
unsigned qmi_ipa_build_config_req(uint8_t *buf, unsigned cap, uint16_t txn,
                                  const struct QmiIpaConfigReq *req)
{
    unsigned off;
    if (!req) return 0u;
    off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_IPA_CONFIG);
    if (!off) return 0u;
    if (req->has_peripheral_type &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x10u, (uint32_t)req->peripheral_type)) return 0u;
    if (req->has_hw_deaggr_supported &&
        !qmi_tlv_add_u8(buf, &off, cap, 0x11u, req->hw_deaggr_supported)) return 0u;
    if (req->has_max_aggr_frame_size &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x12u, req->max_aggr_frame_size)) return 0u;
    if (req->has_ingress_pipe_mode &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x13u, (uint32_t)req->ingress_pipe_mode)) return 0u;
    if (req->has_peripheral_speed_info &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x14u, req->peripheral_speed_info)) return 0u;
    if (req->has_dl_aggr_time_limit &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x15u, req->dl_aggr_time_limit)) return 0u;
    if (req->has_dl_aggr_pkt_limit &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x16u, req->dl_aggr_pkt_limit)) return 0u;
    if (req->has_dl_aggr_byte_limit &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x17u, req->dl_aggr_byte_limit)) return 0u;
    if (req->has_ul_aggr_time_limit &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x18u, req->ul_aggr_time_limit)) return 0u;
    if (req->has_hw_control_flags &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x19u, req->hw_control_flags)) return 0u;
    if (req->has_ul_msi_event_threshold &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x1au, req->ul_msi_event_threshold)) return 0u;
    if (req->has_dl_msi_event_threshold &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x1bu, req->dl_msi_event_threshold)) return 0u;
    if (req->has_ul_fifo_size &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x1cu, req->ul_fifo_size)) return 0u;
    if (req->has_dl_fifo_size &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x1du, req->dl_fifo_size)) return 0u;
    if (req->has_dl_buf_size &&
        !qmi_tlv_add_u32(buf, &off, cap, 0x1eu, req->dl_buf_size)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA CONFIG (0x0027) request. */
int qmi_ipa_parse_config_req(const uint8_t *buf, unsigned len,
                             struct QmiIpaConfigReq *out)
{
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u, vlen = 0u;
    unsigned off = 7u;
    const uint8_t *val = NULL;

    if (!out) return -1;
    memset(out, 0, sizeof(*out));
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_REQUEST || msg_id != QMI_IPA_CONFIG) return -1;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (tag == 0x11u && vlen >= 1u) {
            out->has_hw_deaggr_supported = 1u;
            out->hw_deaggr_supported = val[0];
        } else if (vlen >= 4u) {
            uint32_t v = qmi_get_le32(val);
            switch (tag) {
            case 0x10u: out->has_peripheral_type = 1u; out->peripheral_type = (int32_t)v; break;
            case 0x12u: out->has_max_aggr_frame_size = 1u; out->max_aggr_frame_size = v; break;
            case 0x13u: out->has_ingress_pipe_mode = 1u; out->ingress_pipe_mode = (int32_t)v; break;
            case 0x14u: out->has_peripheral_speed_info = 1u; out->peripheral_speed_info = v; break;
            case 0x15u: out->has_dl_aggr_time_limit = 1u; out->dl_aggr_time_limit = v; break;
            case 0x16u: out->has_dl_aggr_pkt_limit = 1u; out->dl_aggr_pkt_limit = v; break;
            case 0x17u: out->has_dl_aggr_byte_limit = 1u; out->dl_aggr_byte_limit = v; break;
            case 0x18u: out->has_ul_aggr_time_limit = 1u; out->ul_aggr_time_limit = v; break;
            case 0x19u: out->has_hw_control_flags = 1u; out->hw_control_flags = v; break;
            case 0x1au: out->has_ul_msi_event_threshold = 1u; out->ul_msi_event_threshold = v; break;
            case 0x1bu: out->has_dl_msi_event_threshold = 1u; out->dl_msi_event_threshold = v; break;
            case 0x1cu: out->has_ul_fifo_size = 1u; out->ul_fifo_size = v; break;
            case 0x1du: out->has_dl_fifo_size = 1u; out->dl_fifo_size = v; break;
            case 0x1eu: out->has_dl_buf_size = 1u; out->dl_buf_size = v; break;
            default: break;
            }
        }
    }
    return 0;
}

/** Build a QMI_IPA DRIVER_INIT_COMPLETE (0x0035) request. */
unsigned qmi_ipa_build_driver_init_complete_req(uint8_t *buf, unsigned cap,
                                                uint16_t txn, uint8_t status)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_IPA_DRIVER_INIT_COMPLETE);
    if (!off) return 0u;
    if (!qmi_tlv_add_u8(buf, &off, cap, 0x01u, status)) return 0u;
    return qmi_msg_finish(buf, off);
}

/** Parse a QMI_IPA DRIVER_INIT_COMPLETE (0x0035) request. */
int qmi_ipa_parse_driver_init_complete_req(const uint8_t *buf, unsigned len,
                                           uint8_t *status_out)
{
    uint8_t cntl = 0u, tag = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u, vlen = 0u;
    unsigned off = 7u;
    const uint8_t *val = NULL;

    if (!status_out) return -1;
    if (!qmi_msg_parse_header(buf, len, &cntl, &txn, &msg_id, &tlv_len)) return -1;
    if (cntl != QMI_CNTL_REQUEST || msg_id != QMI_IPA_DRIVER_INIT_COMPLETE) return -1;

    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val) > 0) {
        if (tag == 0x01u && vlen >= 1u) {
            *status_out = val[0];
            return 0;
        }
    }
    return -1;
}
