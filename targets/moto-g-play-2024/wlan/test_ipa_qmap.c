#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "qmap.h"
#include "ipa_gsi.h"
#include "memory.h"

/* Host stubs for qmi_cellular.c externs when linking qmap.c + ipa_gsi.c + qmi_cellular.c. */
static unsigned long g_mock_now_ms = 1000ul;
unsigned long fg_modem_now_ms(void) { return g_mock_now_ms; }
unsigned fg_tftp_ram_stats(unsigned *a, unsigned *b, unsigned *c)
{
    if (a) *a = 0;
    if (b) *b = 0;
    if (c) *c = 0;
    return 0;
}
unsigned fg_memshare_non1_count(void) { return 0; }
int wlan_power_rails(void) { return 1; }
int fg_qrtr_register_client(unsigned port, FgQrtrRxCallback cb) { (void)port; (void)cb; return 1; }
int fg_qrtr_service_lookup(unsigned svc, unsigned *n, unsigned *p, unsigned *i)
{
    (void)svc; (void)n; (void)p; (void)i;
    return 0;
}
int fg_qrtr_send(unsigned sp, unsigned dn, unsigned dp, const uint8_t *d, unsigned b)
{
    (void)sp; (void)dn; (void)dp; (void)d; (void)b;
    return 1;
}
unsigned fg_qrtr_stats(unsigned *s, unsigned *d, unsigned *c)
{
    if (s) *s = 0;
    if (d) *d = 0;
    if (c) *c = 0;
    return 0;
}
unsigned fg_qrtr_debug_stats(unsigned *tx_ok, unsigned *tx_no_intent, unsigned *tx_fifo_full,
                             unsigned *rx_done_cnt, unsigned *intents_free, unsigned *resume_rx_cnt)
{
    if (tx_ok) *tx_ok = 0;
    if (tx_no_intent) *tx_no_intent = 0;
    if (tx_fifo_full) *tx_fifo_full = 0;
    if (rx_done_cnt) *rx_done_cnt = 0;
    if (intents_free) *intents_free = 0;
    if (resume_rx_cnt) *resume_rx_cnt = 0;
    return 0;
}
unsigned fg_wl_diag_word(void) { return 0; }
unsigned fg_tftp_rw_diag_mask(void) { return 0; }
unsigned fg_tftp_ro_stats(unsigned *s, unsigned *h, unsigned *m)
{
    if (s) *s = 0;
    if (h) *h = 0;
    if (m) *m = 0;
    return 0;
}
void fg_tftp_diag_snapshot(struct FgCellDiagHandoff *out) { (void)out; }
void fg_smp2p_ipa_set_clock(int enabled) { (void)enabled; }
unsigned fg_smp2p_ipa_rx_state(void) { return 0; }
unsigned fg_modem_crash_copy(char *out, unsigned cap)
{
    if (out && cap) out[0] = 0;
    return 0;
}
void fg_radio_log_pin_crash(const char *reason) { (void)reason; }

enum { TEST_TRACE_CAP = 32u };
static struct {
    char event[64];
    unsigned long detail;
} g_trace_ring[TEST_TRACE_CAP];
static unsigned g_trace_count;

static void mock_trace_reset(void)
{
    g_trace_count = 0u;
    memset(g_trace_ring, 0, sizeof(g_trace_ring));
}

static void mock_trace_cb(const char *event, unsigned long detail)
{
    assert(event != NULL);
    assert(strlen(event) <= 47u);
    if (g_trace_count < TEST_TRACE_CAP) {
        snprintf(g_trace_ring[g_trace_count].event,
                 sizeof(g_trace_ring[g_trace_count].event), "%s", event);
        g_trace_ring[g_trace_count].detail = detail;
    }
    g_trace_count++;
}

static int mock_trace_has_prefix(const char *prefix, unsigned start_idx)
{
    size_t plen = strlen(prefix);
    unsigned n = g_trace_count < TEST_TRACE_CAP ? g_trace_count : TEST_TRACE_CAP;
    for (unsigned i = start_idx; i < n; ++i) {
        if (strncmp(g_trace_ring[i].event, prefix, plen) == 0)
            return 1;
    }
    return 0;
}

/* Mock IPA + GSI MMIO register space + DMA arena. */
enum {
    MOCK_IPA_WORDS = FG_IPA_MMIO_BYTES / 4u,
    MOCK_GSI_WORDS = FG_IPA_GSI_BYTES / 4u,
};

struct MockHw {
    uint32_t ipa[MOCK_IPA_WORDS];
    uint32_t gsi[MOCK_GSI_WORDS];
    uint8_t dma[0x80000u] __attribute__((aligned(4096)));
    uint32_t ipa_reads;
    uint32_t ipa_writes;
    uint32_t gsi_reads;
    uint32_t gsi_writes;
    uint32_t last_tx_db;
    uint32_t last_rx_db;
    uint32_t tx_db_count;
    uint32_t rx_db_count;
    uint32_t ev_db_count;
    uint32_t generic_cmd_count;
    uint32_t last_gsi_write_off;
};

static struct MockHw g_hw;

static uint32_t mock_ipa_read32(void *ctx, uint32_t off)
{
    struct MockHw *hw = (struct MockHw *)ctx;
    hw->ipa_reads++;
    return hw->ipa[off / 4u];
}

static void mock_ipa_write32(void *ctx, uint32_t off, uint32_t val)
{
    struct MockHw *hw = (struct MockHw *)ctx;
    hw->ipa_writes++;
    hw->ipa[off / 4u] = val;
}

static uint32_t mock_gsi_read32(void *ctx, uint32_t off)
{
    struct MockHw *hw = (struct MockHw *)ctx;
    hw->gsi_reads++;
    return hw->gsi[off / 4u];
}

static void mock_gsi_write32(void *ctx, uint32_t off, uint32_t val)
{
    struct MockHw *hw = (struct MockHw *)ctx;
    hw->gsi_writes++;
    hw->gsi[off / 4u] = val;
    if (off >= GSI_REG_CH_DOORBELL_BASE &&
        off < GSI_REG_CH_DOORBELL_BASE + FG_IPA_CH_COUNT * GSI_REG_DOORBELL_STRIDE &&
        (off & 7u) == 0u) {
        assert(hw->last_gsi_write_off == off + 4u);
    }
    if (off >= GSI_REG_EV_DOORBELL_BASE &&
        off < GSI_REG_EV_DOORBELL_BASE + FG_IPA_CH_COUNT * GSI_REG_DOORBELL_STRIDE &&
        (off & 7u) == 0u) {
        assert(hw->last_gsi_write_off == off + 4u);
        hw->ev_db_count++;
    }
    if (off == GSI_REG_CH_DOORBELL_BASE + FG_IPA_CH_AP_MODEM_TX * GSI_REG_DOORBELL_STRIDE) {
        hw->last_tx_db = val;
        hw->tx_db_count++;
    } else if (off == GSI_REG_CH_DOORBELL_BASE + FG_IPA_CH_AP_MODEM_RX * GSI_REG_DOORBELL_STRIDE) {
        hw->last_rx_db = val;
        hw->rx_db_count++;
    } else if (off == GSI_REG_GENERIC_CMD) {
        hw->generic_cmd_count++;
    }
    hw->last_gsi_write_off = off;
}

static const struct FgIpaMmioOps g_mmio_ops = {
    .ipa_read32 = mock_ipa_read32,
    .ipa_write32 = mock_ipa_write32,
    .gsi_read32 = mock_gsi_read32,
    .gsi_write32 = mock_gsi_write32,
    .ctx = &g_hw,
};

/* Mock QRTR responder simulating modem WDA, DPM & QMI_IPA peer endpoints. */
struct MockQmiBus {
    int wda_configured;
    int init_driver_rx;
    int init_complete_ind_rx;
    int endp_desc_ind_rx;
    int filter_installed_notif_rx;
    int rsp_sent;
    int reject_wda_until_attempt;
    int wda_attempts;
    int dpm_present;
    int dpm_open_rx;
    int reject_dpm;
    int wda_get_attempts;
    int wda_get_returns_rawip;
    uint32_t last_wda_ep_type;
    uint32_t last_wda_ep_iface;
    uint32_t last_wda_dl_max_datagrams;
    uint32_t last_wda_dl_max_size;
    uint32_t wda_rsp_dl_max_datagrams;
    uint32_t last_wda_dl_min_pad;
    uint8_t last_wda_has_dl_min_pad;
    uint32_t dpm_ep_type;
    uint32_t dpm_ep_iface;
    uint32_t dpm_rx_id;
    uint32_t dpm_tx_id;
    uint32_t last_ind_dst_port;
    uint32_t last_rsp_dst_port;
    uint32_t last_notif_dst_port;
    struct QmiIpaFilterInstalledNotifReq last_notif;
    struct QmiIpaEndpDescInd last_endp_desc;
    uint8_t last_wda_has_ep;
    uint16_t last_msg_id;
    unsigned sent_count;
} g_qmi;

static int mock_qmi_lookup(unsigned service, unsigned *node, unsigned *port, unsigned *inst)
{
    if (service == QMI_SVC_WDA) {
        *node = 0u; *port = 0x201au; *inst = 1u;
        return 1;
    }
    if (service == QMI_SVC_IPA_V01) {
        *node = 0u; *port = 0x2031u; *inst = 1u;
        return 1;
    }
    if (g_qmi.dpm_present && service == QMI_SVC_DPM) {
        *node = 0u; *port = 0x202fu; *inst = 1u;
        return 1;
    }
    return 0;
}

static int mock_qmi_send(unsigned src_port, unsigned dst_node, unsigned dst_port,
                         const uint8_t *data, unsigned bytes)
{
    uint8_t cntl = 0u;
    uint16_t txn = 0u, msg_id = 0u, tlv_len = 0u;
    uint8_t reply[128];
    unsigned rlen = 0u;
    (void)dst_node;

    assert(qmi_msg_parse_header(data, bytes, &cntl, &txn, &msg_id, &tlv_len));
    g_qmi.sent_count++;
    g_qmi.last_msg_id = msg_id;

    if (src_port == QMI_CLIENT_DPM && msg_id == QMI_DPM_OPEN_PORT && dst_port == 0x202fu) {
        unsigned roff = 7u;
        uint8_t rtag = 0u;
        uint16_t rvlen = 0u;
        const uint8_t *rval = NULL;
        g_qmi.dpm_open_rx++;
        while (qmi_tlv_next(data, bytes, &roff, &rtag, &rvlen, &rval) > 0) {
            if (rtag == 0x11u && rvlen == 17u && rval[0] == 1u) {
                g_qmi.dpm_ep_type = qmi_get_le32(rval + 1u);
                g_qmi.dpm_ep_iface = qmi_get_le32(rval + 5u);
                g_qmi.dpm_rx_id = qmi_get_le32(rval + 9u);
                g_qmi.dpm_tx_id = qmi_get_le32(rval + 13u);
            }
        }
        unsigned off = qmi_msg_init(reply, sizeof(reply), QMI_CNTL_RESPONSE, txn, QMI_DPM_OPEN_PORT);
        uint8_t res_tlv[4];
        res_tlv[0] = g_qmi.reject_dpm ? 1u : 0u;
        res_tlv[1] = 0u;
        res_tlv[2] = g_qmi.reject_dpm ? 0x46u : 0u;
        res_tlv[3] = 0u;
        assert(off > 0u);
        assert(qmi_tlv_add(reply, &off, sizeof(reply), 0x02u, res_tlv, 4u));
        rlen = qmi_msg_finish(reply, off);
        fg_cell_ipa_on_qmi_rx(QMI_CLIENT_DPM, 0u, dst_port, reply, rlen);
        return 1;
    }

    if (src_port == QMI_CLIENT_WDA && msg_id == QMI_WDA_GET_DATA_FORMAT && dst_port == 0x201au) {
        unsigned off = qmi_msg_init(reply, sizeof(reply), QMI_CNTL_RESPONSE, txn, QMI_WDA_GET_DATA_FORMAT);
        g_qmi.wda_get_attempts++;
        assert(off > 0u);
        if (g_qmi.wda_get_returns_rawip) {
            uint8_t ok[4] = {0, 0, 0, 0};
            assert(qmi_tlv_add(reply, &off, sizeof(reply), 0x02u, ok, 4u));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x11u, QMI_WDA_LINK_RAW_IP));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x12u, QMI_WDA_AGG_QMAP));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x13u, QMI_WDA_AGG_QMAP));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x15u,
                               g_qmi.wda_rsp_dl_max_datagrams ? g_qmi.wda_rsp_dl_max_datagrams : QMAP_DL_AGGR_LIMIT));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x16u, FG_IPA_BUF_STRIDE));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x17u, QMAP_AGGR_LIMIT));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x18u, FG_IPA_BUF_STRIDE));
            assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x1au, 4u));
            assert(qmi_tlv_add_u8(reply, &off, sizeof(reply), 0x1bu, 1u));
        } else {
            uint8_t fail[4] = {0x01, 0x00, 0x46, 0x00}; /* QMI_ERR_INVALID_OPERATION = 0x0046 */
            assert(qmi_tlv_add(reply, &off, sizeof(reply), 0x02u, fail, 4u));
        }
        rlen = qmi_msg_finish(reply, off);
        fg_cell_ipa_on_qmi_rx(QMI_CLIENT_WDA, 0u, dst_port, reply, rlen);
        return 1;
    }

    if (src_port == QMI_CLIENT_WDA && msg_id == QMI_WDA_SET_DATA_FORMAT && dst_port == 0x201au) {
        unsigned roff = 7u;
        uint8_t rtag = 0u;
        uint16_t rvlen = 0u;
        const uint8_t *rval = NULL;
        g_qmi.wda_attempts++;
        g_qmi.last_wda_has_ep = 0u;
        g_qmi.last_wda_ep_type = 0u;
        g_qmi.last_wda_ep_iface = 0u;
        g_qmi.last_wda_dl_max_datagrams = 0u;
        g_qmi.last_wda_dl_max_size = 0u;
        g_qmi.last_wda_has_dl_min_pad = 0u;
        g_qmi.last_wda_dl_min_pad = 0u;
        while (qmi_tlv_next(data, bytes, &roff, &rtag, &rvlen, &rval) > 0) {
            if (rtag == 0x15u && rvlen >= 4u) {
                g_qmi.last_wda_dl_max_datagrams = qmi_get_le32(rval);
            } else if (rtag == 0x16u && rvlen >= 4u) {
                g_qmi.last_wda_dl_max_size = qmi_get_le32(rval);
            } else if (rtag == 0x17u && rvlen >= 8u) {
                g_qmi.last_wda_has_ep = 1u;
                g_qmi.last_wda_ep_type = qmi_get_le32(rval);
                g_qmi.last_wda_ep_iface = qmi_get_le32(rval + 4);
            } else if (rtag == 0x18u && rvlen >= 4u) {
                g_qmi.last_wda_has_dl_min_pad = 1u;
                g_qmi.last_wda_dl_min_pad = qmi_get_le32(rval);
            }
        }
        if (g_qmi.wda_attempts <= g_qmi.reject_wda_until_attempt) {
            unsigned off = qmi_msg_init(reply, sizeof(reply), QMI_CNTL_RESPONSE, txn, QMI_WDA_SET_DATA_FORMAT);
            uint8_t fail[4] = {0x01, 0x00, 0x30, 0x00}; /* QMI_ERR_INVALID_ARG = 0x0030 */
            assert(off > 0u);
            assert(qmi_tlv_add(reply, &off, sizeof(reply), 0x02u, fail, 4u));
            rlen = qmi_msg_finish(reply, off);
            fg_cell_ipa_on_qmi_rx(QMI_CLIENT_WDA, 0u, dst_port, reply, rlen);
            return 1;
        }
        unsigned off = qmi_msg_init(reply, sizeof(reply), QMI_CNTL_RESPONSE, txn, QMI_WDA_SET_DATA_FORMAT);
        uint8_t ok[4] = {0, 0, 0, 0};
        assert(off > 0u);
        assert(qmi_tlv_add(reply, &off, sizeof(reply), 0x02u, ok, 4u));
        assert(qmi_tlv_add_u8(reply, &off, sizeof(reply), 0x10u, 0u));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x11u, QMI_WDA_LINK_RAW_IP));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x12u, QMI_WDA_AGG_QMAP));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x13u, QMI_WDA_AGG_QMAP));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x15u,
                               g_qmi.wda_rsp_dl_max_datagrams ? g_qmi.wda_rsp_dl_max_datagrams : QMAP_DL_AGGR_LIMIT));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x16u, FG_IPA_BUF_STRIDE));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x17u, QMAP_AGGR_LIMIT));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x18u, FG_IPA_BUF_STRIDE));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x1au, 8u));
        assert(qmi_tlv_add_u8(reply, &off, sizeof(reply), 0x1bu, 1u));
        rlen = qmi_msg_finish(reply, off);
        g_qmi.wda_configured = 1;
        fg_cell_ipa_on_qmi_rx(QMI_CLIENT_WDA, 0u, dst_port, reply, rlen);
        return 1;
    }

    if (src_port == QMI_CLIENT_IPA && msg_id == QMI_IPA_INIT_DRIVER && dst_port == 0x2031u) {
        unsigned roff = 7u;
        uint8_t rtag = 0u;
        uint16_t rvlen = 0u;
        const uint8_t *rval = NULL;
        uint8_t seen_plat = 0u, seen_ep = 0u, seen_ssr = 0u, seen_quota_st = 0u, seen_quota_sz = 0u, seen_smem = 0u;
        while (qmi_tlv_next(data, bytes, &roff, &rtag, &rvlen, &rval) > 0) {
            if (rtag == 0x10u && rvlen == 4u) {
                assert(qmi_get_le32(rval) == QMI_IPA_PLATFORM_MSM_ANDROID);
                seen_plat = 1u;
            } else if (rtag == 0x17u && rvlen == 4u) {
                assert(qmi_get_le32(rval) == FG_IPA_EP_AP_MODEM_RX);
                seen_ep = 1u;
            } else if (rtag == 0x18u && rvlen == 1u) {
                assert(rval[0] == 0u);
                seen_ssr = 1u;
            } else if (rtag == 0x1fu && rvlen == 4u) {
                assert(qmi_get_le32(rval) == FG_IPA_MEM_STATS_QUOTA_OFF);
                seen_quota_st = 1u;
            } else if (rtag == 0x20u && rvlen == 4u) {
                assert(qmi_get_le32(rval) == FG_IPA_MEM_STATS_QUOTA_SIZE);
                seen_quota_sz = 1u;
            } else if (rtag == 0x24u && rvlen == 8u) {
                assert(qmi_get_le32(rval) == 0u);
                assert(qmi_get_le32(rval + 4) == FG_IPA_SRAM_BYTES || qmi_get_le32(rval + 4) == 8192u);
                seen_smem = 1u;
            }
        }
        assert(seen_plat && seen_ep && seen_ssr && seen_quota_st && seen_quota_sz && seen_smem);
        unsigned off = qmi_msg_init(reply, sizeof(reply), QMI_CNTL_RESPONSE, txn, QMI_IPA_INIT_DRIVER);
        uint8_t ok[4] = {0, 0, 0, 0};
        assert(qmi_tlv_add(reply, &off, sizeof(reply), 0x02u, ok, 4u));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x10u, FG_IPA_EP_AP_MODEM_RX));
        assert(qmi_tlv_add_u32(reply, &off, sizeof(reply), 0x11u, FG_IPA_EP_AP_MODEM_RX));
        assert(qmi_tlv_add_u8(reply, &off, sizeof(reply), 0x12u, 1u));
        rlen = qmi_msg_finish(reply, off);
        g_qmi.init_driver_rx = 1;
        fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, dst_port, reply, rlen);
        return 1;
    }

    if (src_port == QMI_CLIENT_IPA && msg_id == QMI_IPA_INIT_COMPLETE_IND) {
        g_qmi.init_complete_ind_rx = 1;
        g_qmi.last_ind_dst_port = dst_port;
        return 1;
    }

    if (src_port == QMI_CLIENT_IPA && msg_id == QMI_IPA_ENDP_DESC_IND) {
        assert(qmi_ipa_parse_endp_desc_ind(data, bytes, &g_qmi.last_endp_desc) == 0);
        g_qmi.endp_desc_ind_rx = 1;
        g_qmi.last_ind_dst_port = dst_port;
        return 1;
    }

    if (src_port == QMI_CLIENT_IPA && msg_id == QMI_IPA_FILTER_INSTALLED_NOTIF &&
        cntl == QMI_CNTL_REQUEST) {
        assert(qmi_ipa_parse_filter_installed_notif_req(data, bytes, &g_qmi.last_notif) == 0);
        g_qmi.filter_installed_notif_rx = 1;
        g_qmi.last_notif_dst_port = dst_port;
        rlen = qmi_ipa_build_result_rsp(reply, sizeof(reply), txn,
                                        QMI_IPA_FILTER_INSTALLED_NOTIF, 0u, 0u);
        fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, dst_port, reply, rlen);
        return 1;
    }

    if (src_port == QMI_CLIENT_IPA && cntl == QMI_CNTL_RESPONSE) {
        g_qmi.rsp_sent++;
        g_qmi.last_rsp_dst_port = dst_port;
        return 1;
    }
    return 1;
}

static uint16_t make_ipv4_udp(uint8_t *buf, uint16_t payload_len)
{
    uint16_t tot = (uint16_t)(28u + payload_len);
    memset(buf, 0, tot);
    buf[0] = 0x45u;
    buf[2] = (uint8_t)(tot >> 8);
    buf[3] = (uint8_t)(tot & 0xffu);
    buf[8] = 64u;
    buf[9] = 17u; /* UDP */
    buf[12] = 10; buf[13] = 0; buf[14] = 0; buf[15] = 2;
    buf[16] = 1;  buf[17] = 1; buf[18] = 1; buf[19] = 1;
    for (uint16_t i = 0u; i < payload_len; i++) buf[28u + i] = (uint8_t)(0xa0u + i);
    return tot;
}

static uint16_t make_ipv6_udp(uint8_t *buf, uint16_t payload_len)
{
    uint16_t tot = (uint16_t)(40u + payload_len);
    memset(buf, 0, tot);
    buf[0] = 0x60u;
    buf[4] = (uint8_t)(payload_len >> 8);
    buf[5] = (uint8_t)(payload_len & 0xffu);
    buf[6] = 17u;
    buf[7] = 64u;
    buf[8] = 0xfeu; buf[9] = 0x80u; buf[23] = 1u;
    buf[24] = 0x20u; buf[25] = 0x01u; buf[39] = 1u;
    for (uint16_t i = 0u; i < payload_len; i++) buf[40u + i] = (uint8_t)(0x50u + i);
    return tot;
}

static void test_qmap_codecs(void)
{
    uint8_t ipv4[64], ipv6[80], wire[160], double_wire[256];
    uint16_t v4_len = make_ipv4_udp(ipv4, 5u); /* 33 bytes -> needs 3 pad bytes */
    uint16_t v6_len = make_ipv6_udp(ipv6, 12u); /* 52 bytes -> 0 pad bytes */
    uint16_t wlen = 0u, wlen2 = 0u;
    struct QmapFrame qf;

    /* Valid raw IPv4 + IPv6 detection; Ethernet frame rejected. */
    assert(qmap_ip_version(ipv4, v4_len) == 4);
    assert(qmap_ip_version(ipv4, 19u) == 0);
    assert(qmap_ip_version(ipv6, v6_len) == 6);
    ipv4[0] = 0x00u; /* not IPv4/6 */
    assert(qmap_ip_version(ipv4, v4_len) == 0);
    ipv4[0] = 0x45u;

    /* Encode/decode single raw IPv4 packet with 4-byte padding & mux_id. */
    assert(qmap_encode_raw_ip(7u, ipv4, v4_len, 1, wire, sizeof(wire), &wlen) == 0);
    assert(wlen == 4u + 36u);
    assert((wire[0] & QMAP_HDR_CD_BIT) == 0u);
    assert((wire[0] & QMAP_HDR_PAD_MASK) == 3u);
    assert(wire[1] == 7u);
    assert(wire[2] == 0u && wire[3] == 36u);
    assert(wire[4 + v4_len] == 0u && wire[4 + v4_len + 2] == 0u);

    assert(qmap_decode_frame(wire, wlen, QMAP_AGGR_LIMIT, &qf) == 0);
    assert(qf.cd_bit == 0u && qf.mux_id == 7u && qf.pad_len == 3u);
    assert(qf.ip_version == 4u && qf.payload_len == v4_len);
    assert(memcmp(qf.payload, ipv4, v4_len) == 0);

    /* Enforce aggr_limit = 1: reject concatenated second QMAP frame. */
    assert(qmap_encode_raw_ip(7u, ipv6, v6_len, 1, wire + 80, sizeof(wire) - 80, &wlen2) == 0);
    memcpy(double_wire, wire, wlen);
    memcpy(double_wire + wlen, wire + 80, wlen2);
    assert(qmap_decode_frame(double_wire, (uint16_t)(wlen + wlen2), QMAP_AGGR_LIMIT, &qf) == -2);
    assert(qmap_decode_frame(double_wire, (uint16_t)(wlen + wlen2), 0u, &qf) == 0);

    /* Corrupt length/pad rejected cleanly. */
    wire[0] = 40u; /* pad_len > pkt_len */
    assert(qmap_decode_frame(wire, wlen, QMAP_AGGR_LIMIT, &qf) < 0);

    /* Encode/decode QMAP flow-control command (cd_bit=1). */
    struct QmapFlowControlCmd cmd = {
        .mux_id = 3u,
        .command_name = QMAP_CMD_FLOW_DISABLE,
        .cmd_type = QMAP_CMD_TYPE_REQUEST,
        .ip_family = 1u,
        .transaction_id = 0x11223344u,
        .flow_control_seq_num = 0x0042u,
        .qos_id = 0xdeadbeefu,
    }, out_cmd;
    assert(qmap_encode_flow_cmd(&cmd, wire, sizeof(wire), &wlen) == 0);
    assert(wlen == 20u);
    assert(qmap_decode_frame(wire, wlen, QMAP_AGGR_LIMIT, &qf) == 0);
    assert(qf.cd_bit == 1u && qf.ip_version == 0u);
    assert(qmap_decode_flow_cmd(&qf, &out_cmd) == 0);
    assert(out_cmd.command_name == QMAP_CMD_FLOW_DISABLE);
    assert(out_cmd.transaction_id == 0x11223344u);
    assert(out_cmd.flow_control_seq_num == 0x0042u);
    assert(out_cmd.qos_id == 0xdeadbeefu);
}

static void test_qmi_wda_and_ipa_codecs(void)
{
    uint8_t msg[1800];
    unsigned len;
    uint16_t err = 0xffffu, qres = 1u;

    /* QMI_WDA Set Data Format request build + response parse (UL max=1 TLV 0x17 in rsp). */
    struct QmiWdaDataFormat wreq = {
        .has_qos = 1u, .qos_format = 0u, .has_ep_info = 1u,
        .link_protocol = QMI_WDA_LINK_RAW_IP,
        .ul_agg_protocol = QMI_WDA_AGG_QMAP,
        .dl_agg_protocol = QMI_WDA_AGG_QMAP,
        .dl_max_datagrams = 1u, .dl_max_size = 2056u,
        .ul_max_datagrams = 1u, .ul_max_size = 2056u,
        .ep_type = QMI_DATA_EP_EMBEDDED, .ep_iface_id = 1u,
    };
    len = qmi_wda_build_set_data_format(msg, sizeof(msg), 11u, &wreq);
    assert(len > 7u);
    assert(msg[0] == QMI_CNTL_REQUEST && qmi_get_le16(msg + 3) == QMI_WDA_SET_DATA_FORMAT);

    len = qmi_wda_build_get_data_format(msg, sizeof(msg), 12u, 1u, QMI_DATA_EP_EMBEDDED, 1u);
    assert(len > 7u && qmi_get_le16(msg + 3) == QMI_WDA_GET_DATA_FORMAT);

    struct QmiDpmHwPort hw_port = {
        .ep_type = QMI_DATA_EP_EMBEDDED, .iface_id = 1u,
        .rx_id = FG_IPA_EP_AP_MODEM_TX, .tx_id = FG_IPA_EP_AP_MODEM_RX,
    };
    len = qmi_dpm_build_open_port_req(msg, sizeof(msg), 13u, &hw_port);
    assert(len == 7u + 3u + 17u);
    assert(qmi_get_le16(msg + 3) == QMI_DPM_OPEN_PORT);
    assert(msg[7] == 0x11u && qmi_get_le16(msg + 8) == 17u && msg[10] == 1u);
    assert(qmi_get_le32(msg + 11) == QMI_DATA_EP_EMBEDDED && qmi_get_le32(msg + 15) == 1u);
    assert(qmi_get_le32(msg + 19) == 1u && qmi_get_le32(msg + 23) == 9u);
    uint8_t dpm_rsp[16];
    unsigned doff = qmi_msg_init(dpm_rsp, sizeof(dpm_rsp), QMI_CNTL_RESPONSE, 13u, QMI_DPM_OPEN_PORT);
    uint8_t dok[4] = {0, 0, 0, 0};
    assert(qmi_tlv_add(dpm_rsp, &doff, sizeof(dpm_rsp), 0x02u, dok, 4u));
    uint16_t dpm_err = 0x1234u;
    assert(qmi_dpm_parse_open_port_rsp(dpm_rsp, qmi_msg_finish(dpm_rsp, doff), &dpm_err) == 0);
    assert(dpm_err == 0u);

    /* Non-zero QMI failure TLV returns -2 with extracted error code. */
    unsigned off = qmi_msg_init(msg, sizeof(msg), QMI_CNTL_RESPONSE, 11u, QMI_WDA_SET_DATA_FORMAT);
    uint8_t bad_res[4] = {0x01, 0x00, 0x47, 0x00};
    assert(qmi_tlv_add(msg, &off, sizeof(msg), 0x02u, bad_res, 4u));
    len = qmi_msg_finish(msg, off);
    assert(qmi_wda_parse_data_format_rsp(msg, len, &wreq, &err) == -2 && err == 0x0047u);

    /* QMI_WDA success response decodes DL min padding (0x1a, u32) and flow control (0x1b, u8). */
    off = qmi_msg_init(msg, sizeof(msg), QMI_CNTL_RESPONSE, 14u, QMI_WDA_SET_DATA_FORMAT);
    uint8_t ok_res[4] = {0u, 0u, 0u, 0u};
    assert(qmi_tlv_add(msg, &off, sizeof(msg), 0x02u, ok_res, 4u));
    assert(qmi_tlv_add_u8(msg, &off, sizeof(msg), 0x10u, 0u));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x11u, QMI_WDA_LINK_RAW_IP));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x12u, QMI_WDA_AGG_QMAP));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x13u, QMI_WDA_AGG_QMAP));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x15u, 4u));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x16u, 8192u));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x17u, 1u));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x18u, 4096u));
    assert(qmi_tlv_add_u32(msg, &off, sizeof(msg), 0x1au, 4u));
    assert(qmi_tlv_add_u8(msg, &off, sizeof(msg), 0x1bu, 1u));
    len = qmi_msg_finish(msg, off);
    struct QmiWdaDataFormat wout;
    assert(qmi_wda_parse_data_format_rsp(msg, len, &wout, &err) == 0 && err == 0u);
    assert(wout.has_qos == 1u && wout.qos_format == 0u);
    assert(wout.dl_max_datagrams == 4u && wout.dl_max_size == 8192u);
    assert(wout.ul_max_datagrams == 1u && wout.ul_max_size == 4096u);
    assert(wout.has_dl_min_padding == 1u && wout.dl_min_padding == 4u);
    assert(wout.has_flow_control == 1u && wout.flow_control == 1u);

    /* QMI_IPA INDICATION_REGISTER round-trip. */
    struct QmiIpaIndicationRegReq ireq = {
        .has_master_driver_init_complete = 1u, .master_driver_init_complete = 1u,
        .has_bw_change_ind = 1u, .bw_change_ind = 1u,
    }, ireq_out;
    len = qmi_ipa_build_indication_register_req(msg, sizeof(msg), 1u, &ireq);
    assert(qmi_ipa_parse_indication_register_req(msg, len, &ireq_out) == 0);
    assert(ireq_out.master_driver_init_complete == 1u && ireq_out.bw_change_ind == 1u);

    /* QMI_IPA INIT_DRIVER + INIT_COMPLETE_IND round-trip. */
    struct QmiIpaInitDriverReq init_req = {
        .has_platform_type = 1u, .platform_type = QMI_IPA_PLATFORM_MSM_ANDROID,
        .has_modem_mem = 1u, .modem_mem = {FG_IPA_MEM_MODEM_OFF, FG_IPA_MEM_MODEM_SIZE},
        .has_ctrl_comm_dest_ep = 1u, .ctrl_comm_dest_ep = FG_IPA_EP_AP_MODEM_RX,
        .has_is_ssr_bootup = 1u, .is_ssr_bootup = 0u,
        .has_smem_info = 1u, .smem_info = {0u, FG_IPA_SRAM_BYTES},
    };
    len = qmi_ipa_build_init_driver_req(msg, sizeof(msg), 2u, &init_req);
    assert(len > 20u && qmi_get_le16(msg + 3) == QMI_IPA_INIT_DRIVER);
    len = qmi_ipa_build_init_complete_ind(msg, sizeof(msg), 3u, 0u, 0u);
    assert(qmi_ipa_parse_init_complete_ind(msg, len, &qres, &err) == 0 && qres == 0u && err == 0u);

    /* QMI_IPA INSTALL_FILTER_RULE req + rsp round-trip. */
    struct QmiIpaInstallFilterReq freq;
    struct QmiIpaInstallFilterRsp frsp, frsp_out;
    memset(&freq, 0, sizeof(freq));
    freq.rule_count = 2u;
    freq.has_source_pipe_index = 1u; freq.source_pipe_index = FG_IPA_EP_AP_MODEM_TX;
    freq.has_num_ipv4_filters = 1u; freq.num_ipv4_filters = 1u;
    freq.has_num_ipv6_filters = 1u; freq.num_ipv6_filters = 1u;
    freq.rules[0].filter_spec_id = 100u;
    freq.rules[0].ip_type = QMI_IPA_IP_V4;
    freq.rules[0].rule_eq_bitmap = 0x02u;
    freq.rules[0].protocol_eq_present = 1u;
    freq.rules[0].protocol_eq = 17u;
    freq.rules[0].filter_action = QMI_IPA_FILTER_ROUTING_ONLY;
    freq.rules[0].is_mux_id_valid = 1u; freq.rules[0].mux_id = 1u;
    freq.rules[1].filter_spec_id = 101u;
    freq.rules[1].ip_type = QMI_IPA_IP_V6;
    freq.rules[1].filter_action = QMI_IPA_FILTER_ROUTING_ONLY;
    freq.rules[1].is_mux_id_valid = 1u; freq.rules[1].mux_id = 2u;

    len = qmi_ipa_build_install_filter_req(msg, sizeof(msg), 4u, &freq);
    assert(len > 350u);
    struct QmiIpaInstallFilterReq freq_out;
    assert(qmi_ipa_parse_install_filter_req(msg, len, &freq_out) == 0);
    assert(freq_out.rule_count == 2u);
    assert(freq_out.rules[0].filter_spec_id == 100u && freq_out.rules[0].protocol_eq == 17u);
    assert(freq_out.rules[1].ip_type == QMI_IPA_IP_V6 && freq_out.rules[1].mux_id == 2u);

    memset(&frsp, 0, sizeof(frsp));
    frsp.handle_count = 2u;
    frsp.filter_spec_ids[0] = 100u; frsp.filter_handles[0] = 11u;
    frsp.filter_spec_ids[1] = 101u; frsp.filter_handles[1] = 12u;
    len = qmi_ipa_build_install_filter_rsp(msg, sizeof(msg), 4u, 0u, 0u, &frsp);
    assert(qmi_ipa_parse_install_filter_rsp(msg, len, &frsp_out, &err) == 0);
    assert(frsp_out.handle_count == 2u && frsp_out.filter_handles[1] == 12u);

    /* QMI_IPA CONFIG + DRIVER_INIT_COMPLETE round-trip (all TLVs 0x10..0x1e). */
    struct QmiIpaConfigReq creq = {
        .has_peripheral_type = 1u, .peripheral_type = QMI_IPA_PERIPH_USB,
        .has_hw_deaggr_supported = 1u, .hw_deaggr_supported = 1u,
        .has_max_aggr_frame_size = 1u, .max_aggr_frame_size = 2048u,
        .has_ingress_pipe_mode = 1u, .ingress_pipe_mode = 1,
        .has_peripheral_speed_info = 1u, .peripheral_speed_info = 3u,
        .has_dl_aggr_time_limit = 1u, .dl_aggr_time_limit = 5u,
        .has_dl_aggr_pkt_limit = 1u, .dl_aggr_pkt_limit = 16u,
        .has_dl_aggr_byte_limit = 1u, .dl_aggr_byte_limit = 16384u,
        .has_ul_aggr_time_limit = 1u, .ul_aggr_time_limit = 2u,
        .has_hw_control_flags = 1u, .hw_control_flags = 0x10u,
        .has_ul_msi_event_threshold = 1u, .ul_msi_event_threshold = 4u,
        .has_dl_msi_event_threshold = 1u, .dl_msi_event_threshold = 8u,
        .has_ul_fifo_size = 1u, .ul_fifo_size = 4096u,
        .has_dl_fifo_size = 1u, .dl_fifo_size = 32768u,
        .has_dl_buf_size = 1u, .dl_buf_size = 8192u,
    }, creq_out;
    len = qmi_ipa_build_config_req(msg, sizeof(msg), 5u, &creq);
    assert(qmi_ipa_parse_config_req(msg, len, &creq_out) == 0);
    assert(creq_out.has_hw_deaggr_supported == 1u && creq_out.hw_deaggr_supported == 1u);
    assert(creq_out.max_aggr_frame_size == 2048u && creq_out.ingress_pipe_mode == 1);
    assert(creq_out.has_dl_aggr_time_limit == 1u && creq_out.dl_aggr_time_limit == 5u);
    assert(creq_out.has_dl_aggr_pkt_limit == 1u && creq_out.dl_aggr_pkt_limit == 16u);
    assert(creq_out.has_dl_aggr_byte_limit == 1u && creq_out.dl_aggr_byte_limit == 16384u);
    assert(creq_out.has_ul_aggr_time_limit == 1u && creq_out.ul_aggr_time_limit == 2u);
    assert(creq_out.has_hw_control_flags == 1u && creq_out.hw_control_flags == 0x10u);
    assert(creq_out.has_ul_msi_event_threshold == 1u && creq_out.ul_msi_event_threshold == 4u);
    assert(creq_out.has_dl_msi_event_threshold == 1u && creq_out.dl_msi_event_threshold == 8u);
    assert(creq_out.ul_fifo_size == 4096u && creq_out.dl_fifo_size == 32768u && creq_out.dl_buf_size == 8192u);

    uint8_t init_st = 99u;
    len = qmi_ipa_build_driver_init_complete_req(msg, sizeof(msg), 6u, 1u);
    assert(qmi_ipa_parse_driver_init_complete_req(msg, len, &init_st) == 0 && init_st == 1u);
    len = qmi_ipa_build_driver_init_complete_req(msg, sizeof(msg), 7u, 0u);
    assert(qmi_ipa_parse_driver_init_complete_req(msg, len, &init_st) == 0 && init_st == 0u);
}

static uint8_t g_cb_pkt[QMAP_MAX_PACKET_SIZE];
static uint16_t g_cb_len;
static uint8_t g_cb_mux;
static unsigned g_cb_count;
static int test_rx_cb(uint8_t mux_id, const uint8_t *pkt, uint16_t len)
{
    g_cb_mux = mux_id;
    g_cb_len = len;
    g_cb_count++;
    memcpy(g_cb_pkt, pkt, len);
    return 0;
}

static int test_rx_fail_cb(uint8_t mux_id, const uint8_t *pkt, uint16_t len)
{
    (void)mux_id;
    (void)pkt;
    (void)len;
    return -1;
}

static void inject_modem_ind_reg(void)
{
    uint8_t msg[128];
    struct QmiIpaIndicationRegReq ireq = {
        .has_master_driver_init_complete = 1u, .master_driver_init_complete = 1u,
    };
    unsigned n = qmi_ipa_build_indication_register_req(msg, sizeof(msg), 50u, &ireq);
    fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, 0x2099u, msg, n);
}

static void inject_modem_qmi_post_ind_requests(uint8_t cmplt_status)
{
    uint8_t msg[512];
    unsigned n;
    struct QmiIpaInstallFilterReq freq;
    memset(&freq, 0, sizeof(freq));
    freq.rule_count = 1u;
    freq.rules[0].filter_spec_id = 1u;
    freq.rules[0].ip_type = QMI_IPA_IP_V6;
    freq.rules[0].is_mux_id_valid = 1u;
    freq.rules[0].mux_id = 1u;
    n = qmi_ipa_build_install_filter_req(msg, sizeof(msg), 51u, &freq);
    fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, 0x2099u, msg, n);

    struct QmiIpaConfigReq creq = {
        .has_peripheral_type = 1u, .peripheral_type = 1,
        .has_hw_deaggr_supported = 1u, .hw_deaggr_supported = 1u,
        .has_max_aggr_frame_size = 1u, .max_aggr_frame_size = 2048u,
        .has_ingress_pipe_mode = 1u, .ingress_pipe_mode = 1,
        .has_dl_aggr_time_limit = 1u, .dl_aggr_time_limit = 3u,
        .has_dl_aggr_pkt_limit = 1u, .dl_aggr_pkt_limit = 8u,
        .has_ul_fifo_size = 1u, .ul_fifo_size = 4096u,
        .has_dl_fifo_size = 1u, .dl_fifo_size = 32768u,
        .has_dl_buf_size = 1u, .dl_buf_size = 8192u,
    };
    n = qmi_ipa_build_config_req(msg, sizeof(msg), 52u, &creq);
    fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, 0x2099u, msg, n);

    n = qmi_ipa_build_driver_init_complete_req(msg, sizeof(msg), 53u, cmplt_status);
    fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, 0x2099u, msg, n);
}

static void inject_modem_qmi_requests(uint8_t cmplt_status)
{
    inject_modem_ind_reg();
    inject_modem_qmi_post_ind_requests(cmplt_status);
}

static void push_mock_gsi_event(uint32_t ch_id, uint64_t xfer_ptr, uint16_t len, uint16_t *ev_wp)
{
    uint16_t n_tre = (ch_id == FG_IPA_CH_AP_LAN_RX) ? FG_IPA_LAN_TRE_COUNT : FG_IPA_TRE_COUNT;
    uint64_t ev_base_iova = 0x10000000u + 4u * 4096u + (uint64_t)ch_id * 4096u;
    struct FgGsiEvent *ev = (struct FgGsiEvent *)(g_hw.dma + 4u * 4096u + (uintptr_t)ch_id * 4096u);
    uint16_t slot = *ev_wp % n_tre;
    memset(&ev[slot], 0, sizeof(ev[slot]));
    ev[slot].xfer_ptr = xfer_ptr;
    ev[slot].len = len;
    ev[slot].type = GSI_RE_XFER;
    ev[slot].chid = (uint8_t)ch_id;
    *ev_wp = (uint16_t)((slot + 1u) % n_tre);
    g_hw.gsi[(GSI_REG_EV_CNTXT_4_BASE + ch_id * GSI_REG_EV_STRIDE) / 4u] =
        (uint32_t)(ev_base_iova + (uint64_t)(*ev_wp) * 16u);
}

static void test_ipa_gsi_and_bus_guards(void)
{
    struct FgIpaConfig cfg;
    struct FgIpaStats st;
    uint8_t tx_v4[64], tx_v6[80], rx_pop_buf[128];
    uint16_t v4_len = make_ipv4_udp(tx_v4, 9u);
    uint16_t v6_len = make_ipv6_udp(tx_v6, 16u);
    uint16_t ev_wp[FG_IPA_CH_COUNT] = {0, 0, 0, 0};

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    /* Populate live SM6225 IPA SRAM register BADDR=0 SIZE=8360 (0x0415), GSI enabled=1. */
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x0415u;
    g_hw.ipa[IPA_REG_TX_CFG / 4u] = (1u << 12); /* PA_MASK_EN set initially; untouched */
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;
    g_hw.ipa[0x700cu / 4u] = 0x03u;
    g_hw.ipa[0x701cu / 4u] = 0x05u;
    g_hw.ipa[IPA_REG_IRQ_STTS / 4u] = 0x0au;
    g_hw.ipa[(0x5000u + FG_IPA_MEM_MODEM_OFF) / 4u] = 0xa5a55a5au;
    g_hw.ipa[(0x7000u + FG_IPA_MEM_MODEM_OFF) / 4u] = 0xdeadbeefu;

    memset(&cfg, 0, sizeof(cfg));
    uint8_t handoff_page[4096];
    memset(handoff_page, 0, sizeof(handoff_page));
    ((struct FgIpaHandoff *)(handoff_page + FG_IPA_HANDOFF_OFFSET))->loader_diag = 0x00000067u;
    cfg.dma_virt = (uintptr_t)g_hw.dma;
    cfg.dma_iova = 0x10000000ull;
    cfg.dma_size = sizeof(g_hw.dma);
    cfg.handoff_va = (uintptr_t)handoff_page;
    cfg.mmio_ops = &g_mmio_ops;
    cfg.mux_id = 1u;
    cfg.clock_active = 0u; /* Clocks off initially: zero MMIO and zero QMI WDA/IPA allowed! */
    cfg.modem_resetting = 0u;
    cfg.ep_type = QMI_DATA_EP_EMBEDDED;
    cfg.ep_iface_id = 1u;
    g_qmi.reject_wda_until_attempt = 1; /* Reject (4,1) with 0x0030, succeed on fallback (4,0). */

    assert(fg_cell_ipa_init(&cfg) == 0);
    assert(fg_cell_ipa_initialized() == 1);
    mock_trace_reset();
    fg_cell_ipa_set_trace_cb(mock_trace_cb);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);
    fg_cell_ipa_poll(); /* probe_only / clock_active == 0: must NOT send QMI_WDA or QMI_IPA! */
    assert(g_qmi.sent_count == 0u);
    assert(g_hw.ipa_reads == 0u && g_hw.ipa_writes == 0u && g_hw.gsi_reads == 0u && g_hw.gsi_writes == 0u);
    assert(fg_cell_ipa_ready() == 0);
    assert(fg_cell_qmap_tx(1u, tx_v4, v4_len) < 0);
    const struct FgIpaHandoff *ih = (const struct FgIpaHandoff *)(handoff_page + FG_IPA_HANDOFF_OFFSET);
    assert(ih->magic == FG_IPA_HANDOFF_MAGIC && ih->state == 1u);
    assert(ih->loader_diag == 0x00000067u);

    /* Enable IPA clock: verify SM6225 v4.2 setup, baddr=0 LOCAL_PKT_PROC, +0x7000 SRAM zeroing + canaries,
     * EE=1 modem channel alloc, and NO RX channel doorbell before QMI_IPA_INIT_DRIVER. */
    g_hw.ipa[IPA_REG_BCR / 4u] = 0x12345678u;
    g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_CMD_TX * IPA_REG_ENDP_STRIDE) / 4u] = 0x101u;
    g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_LAN_RX * IPA_REG_ENDP_STRIDE) / 4u] = 0x101u;
    g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] = 0x101u;
    g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_MODEM_RX * IPA_REG_ENDP_STRIDE) / 4u] = 0x101u;
    g_hw.ipa[(IPA_REG_ENDP_INIT_DEAGGR + FG_IPA_EP_AP_CMD_TX * IPA_REG_ENDP_STRIDE) / 4u] = 0x1234u;
    g_hw.ipa[(IPA_REG_ENDP_INIT_DEAGGR + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] = 0x5678u;
    g_hw.ipa[(IPA_REG_ENDP_STATUS + FG_IPA_EP_AP_CMD_TX * IPA_REG_ENDP_STRIDE) / 4u] = 0x99u;
    g_hw.ipa[(IPA_REG_ENDP_STATUS + FG_IPA_EP_AP_LAN_RX * IPA_REG_ENDP_STRIDE) / 4u] = 0x99u;
    g_hw.ipa[(IPA_REG_ENDP_STATUS + FG_IPA_EP_AP_MODEM_RX * IPA_REG_ENDP_STRIDE) / 4u] = 0x99u;
    g_hw.ipa[IPA_REG_STATE_AGGR_ACTIVE / 4u] = 0x00000201u;
    fg_cell_ipa_set_clock_active(1);
    assert(g_hw.ipa_writes > 0u && g_hw.gsi_writes > 0u);
    assert(g_hw.ev_db_count >= 4u);
    assert(g_hw.generic_cmd_count == 4u);
    assert(g_hw.rx_db_count == 0u);
    assert(g_hw.ipa[IPA_REG_BCR / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_CMD_TX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_LAN_RX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HOL_EN + FG_IPA_EP_AP_MODEM_RX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(ih->smem_reg == 0x0415u);
    assert(ih->bcr_val == 0x12345678u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_SEQ + FG_IPA_EP_AP_CMD_TX * IPA_REG_ENDP_STRIDE) / 4u] == 0x00u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_SEQ + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] == 0x0806u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_DEAGGR + FG_IPA_EP_AP_CMD_TX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_DEAGGR + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_STATUS + FG_IPA_EP_AP_CMD_TX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_STATUS + FG_IPA_EP_AP_LAN_RX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    assert(g_hw.ipa[(IPA_REG_ENDP_STATUS + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] ==
           (1u | (FG_IPA_EP_MODEM_AP_RX << 1)));
    assert(g_hw.ipa[(IPA_REG_ENDP_STATUS + FG_IPA_EP_AP_MODEM_RX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);
    {
        static const uint8_t k_exp_tlv[FG_IPA_CH_COUNT] = { 8u, 20u, 6u, 6u };
        for (uint32_t c = 0u; c < FG_IPA_CH_COUNT; ++c) {
            uint32_t ev_off = c * GSI_REG_EV_STRIDE;
            uint32_t ch_off = c * GSI_REG_CH_STRIDE;
            uint32_t toward_ipa = (c < 2u) ? 1u : 0u;
            assert(g_hw.gsi[(GSI_REG_EV_CNTXT_0_BASE + ev_off) / 4u] ==
                   (0x2u | (1u << 16) | (16u << 24)));
            assert(g_hw.gsi[(GSI_REG_EV_CNTXT_8_BASE + ev_off) / 4u] == 0u);
            assert(g_hw.gsi[(GSI_REG_CH_CNTXT_0_BASE + ch_off) / 4u] ==
                   (0x2u | (toward_ipa << 3) | (c << 14) | (16u << 24)));
            assert(g_hw.gsi[(GSI_REG_CH_SCRATCH_0_BASE + ch_off) / 4u] == 0u);
            assert(g_hw.gsi[(GSI_REG_CH_SCRATCH_1_BASE + ch_off) / 4u] == 0u);
            assert(g_hw.gsi[(GSI_REG_CH_SCRATCH_2_BASE + ch_off) / 4u] ==
                   (((uint32_t)k_exp_tlv[c] * 16u) << 16));
            assert(g_hw.gsi[(GSI_REG_CH_SCRATCH_3_BASE + ch_off) / 4u] == ((2u * 16u) << 16));
        }
    }
    {
        const struct FgGsiTre *cmd_ring = (const struct FgGsiTre *)(g_hw.dma + 4096u);
        assert(cmd_ring[0].len_opcode == IPA_CMD_HDR_INIT_LOCAL);
        assert((cmd_ring[0].flags >> GSI_TRE_TYPE_SHIFT) == GSI_RE_IMMD_CMD);
        assert((cmd_ring[0].flags & GSI_TRE_FLAG_CHAIN) != 0u);
        assert((cmd_ring[0].flags & GSI_TRE_FLAG_BEI) == 0u);
        assert(cmd_ring[1].len_opcode == IPA_CMD_IP_V4_ROUTING_INIT);
        assert(cmd_ring[2].len_opcode == IPA_CMD_IP_V6_ROUTING_INIT);
        assert(cmd_ring[3].len_opcode == IPA_CMD_IP_V4_FILTER_INIT);
        assert(cmd_ring[4].len_opcode == IPA_CMD_IP_V6_FILTER_INIT);
        assert((cmd_ring[4].flags & GSI_TRE_FLAG_IEOT) != 0u);
        assert((cmd_ring[4].flags & GSI_TRE_FLAG_BEI) == 0u);
        assert(g_hw.gsi[(GSI_REG_CH_DOORBELL_BASE + FG_IPA_CH_AP_CMD_TX * GSI_REG_DOORBELL_STRIDE) / 4u] ==
               (uint32_t)(0x10000000ull + 4096u + 5u * 16u));

        const struct FgGsiTre *lan_ring = (const struct FgGsiTre *)(g_hw.dma + 2u * 4096u);
        const struct FgGsiTre *mdm_ring = (const struct FgGsiTre *)(g_hw.dma + 3u * 4096u);
        assert(lan_ring[0].addr != mdm_ring[0].addr);
        assert((lan_ring[0].flags & GSI_TRE_FLAG_IEOT) != 0u);
        assert((lan_ring[0].flags & GSI_TRE_FLAG_BEI) == 0u);
        assert((mdm_ring[0].flags & GSI_TRE_FLAG_IEOT) != 0u);
        assert((mdm_ring[0].flags & GSI_TRE_FLAG_BEI) == 0u);
    }
    assert(g_hw.ipa[IPA_REG_CLKON_CFG / 4u] == ((1u << 28) | (1u << 29)));
    assert(g_hw.ipa[IPA_REG_COMP_CFG / 4u] == ((1u << 7) | (1u << 8) | (1u << 15)));
    assert(g_hw.ipa[IPA_REG_QSB_MAX_WRITES / 4u] == 8u);
    assert(g_hw.ipa[IPA_REG_QSB_MAX_READS / 4u] == 12u);
    assert(g_hw.ipa[IPA_REG_FILT_ROUT_HASH_EN / 4u] == 0u);
    assert(g_hw.ipa[IPA_REG_FILT_ROUT_HASH_FL / 4u] == 0u);
    assert(g_hw.ipa[IPA_REG_IDLE_IND_CFG / 4u] == 256u);
    assert(g_hw.ipa[IPA_REG_LOCAL_PKT_PROC / 4u] == FG_IPA_MEM_MODEM_PROC_OFF);
    assert(g_hw.ipa[IPA_REG_ROUTE / 4u] == (FG_IPA_EP_AP_LAN_RX << 1));
    assert(g_hw.ipa[IPA_REG_SRC_RSRC_GRP_01 / 4u] == 0x3f03u);
    assert(g_hw.ipa[IPA_REG_DST_RSRC_GRP_01 / 4u] == 0x0303u);
    assert(g_hw.ipa[(0x5000u + FG_IPA_MEM_MODEM_OFF) / 4u] == 0xa5a55a5au);
    assert(g_hw.ipa[(0x7000u + FG_IPA_MEM_MODEM_OFF) / 4u] == 0u);
    assert(g_hw.ipa[(0x7000u + 0x0280u) / 4u] == 0xdeadbeefu);
    assert(g_hw.ipa[(0x7000u + 0x1ffcu) / 4u] == 0xdeadbeefu);
    assert(g_hw.ipa[IPA_REG_TX_CFG / 4u] == 0u);
    assert(g_hw.ipa[IPA_REG_COUNTER_CFG / 4u] == (15u << 4));
    assert(ih->smp2p_diag == (0x3u << 16));
    assert(ih->hw_diag == ((0x3u << 16) | (0x5u << 20) | (0x0au << 24)));
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HDR + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] != 0u);
    assert(g_hw.ipa[IPA_REG_IRQ_EN / 4u] == 0u);
    assert(g_hw.ipa[IPA_REG_IRQ_CLR / 4u] == 0xffffffffu);
    assert(g_hw.gsi[GSI_REG_CNTXT_INTSET / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_TYPE_IRQ_MSK / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_SRC_CH_IRQ_MSK / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_SRC_EV_IRQ_MSK / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_IEOB_MSK / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_IEOB_MSK_HI / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_GLOB_EN / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_GSI_EN / 4u] == 0u);
    assert(g_hw.gsi[GSI_REG_CNTXT_SRC_CH_CLR / 4u] == 0xffffffffu);
    assert(g_hw.gsi[GSI_REG_CNTXT_SRC_EV_CLR / 4u] == 0xffffffffu);
    assert(g_hw.gsi[GSI_REG_CNTXT_IEOB_CLR / 4u] == 0xffffffffu);
    assert(g_hw.gsi[GSI_REG_CNTXT_GSI_CLR / 4u] == 0xffffffffu);

    /* Poll 1 sends QMI_IPA_INIT_DRIVER FIRST; 0x0022 IND must wait for 0x0020 client peer,
     * and WDA must NOT fire before modem_init_done == 1! */
    fg_cell_ipa_poll();
    assert(g_qmi.init_driver_rx == 1 && g_qmi.init_complete_ind_rx == 0);
    assert(g_qmi.wda_attempts == 0);
    assert(g_hw.rx_db_count == 0u);

    /* Modem sends 0x0020 from client port 0x2099 -> triggers 0x0022 IND to 0x2099 (NOT 0x2031),
     * then filter/config/driver_init_complete (status=1 TRUE) -> rings RX doorbells. */
    inject_modem_qmi_requests(1u);
    assert(g_qmi.init_complete_ind_rx == 1 && g_qmi.last_ind_dst_port == 0x2099u);
    assert(g_qmi.endp_desc_ind_rx == 0);
    assert(g_qmi.filter_installed_notif_rx == 1 && g_qmi.last_notif_dst_port == 0x2031u);
    assert(g_qmi.last_rsp_dst_port == 0x2099u);
    assert(ih->qmi_rx_diag == 0x209906ffu);
    assert(g_hw.rx_db_count == 1u && g_hw.last_rx_db != 0u);

    /* Poll 2 (now modem_init_done == 1) sends WDA (4,1), sees 0x0030, queues fallback (4,0). */
    fg_cell_ipa_poll();
    assert(g_qmi.wda_attempts == 1 && g_qmi.last_wda_has_ep == 1u);
    assert(g_qmi.last_wda_dl_max_datagrams == QMAP_DL_AGGR_LIMIT);
    assert(g_qmi.last_wda_ep_type == QMI_DATA_EP_EMBEDDED && g_qmi.last_wda_ep_iface == 1u);
    fg_cell_ipa_stats(&st);
    assert(st.last_wda_err == 0x0030u && st.wda_configured == 0u);
    assert(ih->last_qmi_err == (0x0030u << 16));
    assert(ih->wda_mode == (4u << 16));
    assert(fg_cell_ipa_ready() == 0);

    /* Poll 3 retries WDA with (4,0) and brings dataplane ready. */
    fg_cell_ipa_poll();
    assert(g_qmi.wda_attempts == 2 && g_qmi.last_wda_ep_type == QMI_DATA_EP_EMBEDDED && g_qmi.last_wda_ep_iface == 0u);
    assert(g_qmi.wda_configured == 1);
    uint32_t ep_t = 99u, ep_i = 99u;
    fg_cell_ipa_get_ep_info(&ep_t, &ep_i);
    assert(ep_t == QMI_DATA_EP_EMBEDDED && ep_i == 0u);
    fg_cell_ipa_stats(&st);
    assert(st.wda_configured == 1u && st.modem_init_done == 1u && st.filter_rules_installed == 1u);
    assert(st.last_wda_err == 0x0030u);
    assert(st.wda_rsp_has_dl_min_padding == 1u && st.wda_dl_min_padding == 8u);
    assert(st.wda_rsp_has_flow_control == 1u && st.wda_rsp_flow_control == 1u);
    assert(st.wda_dl_max_datagrams == QMAP_DL_AGGR_LIMIT && st.wda_dl_max_size == FG_IPA_BUF_STRIDE);
    assert(st.wda_ul_max_datagrams == QMAP_AGGR_LIMIT && st.wda_ul_max_size == FG_IPA_BUF_STRIDE);
    assert(st.ipa_cfg_received == 1u && st.ipa_cfg_hw_deaggr == 1u);
    assert(st.ipa_cfg_max_aggr_frame_size == 2048u && st.ipa_cfg_dl_aggr_time_ms == 3u);
    assert(st.ipa_cfg_dl_aggr_pkt_limit == 8u && st.ipa_cfg_ul_fifo_size == 4096u);
    assert(st.ipa_cfg_dl_fifo_size == 32768u && st.ipa_cfg_dl_buf_size == 8192u);
    assert(st.reg_readback_valid == 1u);
    assert(st.rb_counter_cfg == (15u << 4) && st.rb_tx_cfg == 0u);
    assert(st.rb_state_aggr_active == 0x00000201u);
    assert(st.rb_ep9_aggr == 0u && st.rb_ep9_status == 0u);
    assert(st.rb_ep1_aggr == ((2u << 0) | (6u << 2)) &&
           st.rb_ep1_status == (1u | (FG_IPA_EP_MODEM_AP_RX << 1)));
    assert(mock_trace_has_prefix("ipa: cfg ", 0u));
    assert(mock_trace_has_prefix("ipa: ep1 ", 0u));
    assert(mock_trace_has_prefix("ipa: ep9 ", 0u));
    assert(mock_trace_has_prefix("ipa: wda ", 0u));
    assert(mock_trace_has_prefix("ipa: rb 9=00000000 1=0000001a a=00000201 c=0f0", 0u));
    assert(strcmp(g_trace_ring[(g_trace_count < TEST_TRACE_CAP ? g_trace_count : TEST_TRACE_CAP) - 1u].event,
                  "ipa: rb 9=00000000 1=0000001a a=00000201 c=0f0") == 0);
    assert(g_trace_ring[(g_trace_count < TEST_TRACE_CAP ? g_trace_count : TEST_TRACE_CAP) - 1u].detail ==
           ((unsigned long)0x000000f0u << 16));
    assert(fg_cell_ipa_ready() == 1);

    /* TX path: raw IPv4 -> QMAP v1 -> GSI TRE + doorbell, with zero extra MMIO/handoff overhead. */
    uint32_t ipa_r0 = g_hw.ipa_reads, ipa_w0 = g_hw.ipa_writes;
    uint32_t gsi_r0 = g_hw.gsi_reads, gsi_w0 = g_hw.gsi_writes;
    assert(fg_cell_qmap_tx(3u, tx_v4, v4_len) == 0);
    assert(g_hw.tx_db_count == 1u);
    assert(g_hw.ipa_reads == ipa_r0 && g_hw.ipa_writes == ipa_w0);
    assert(g_hw.gsi_reads == gsi_r0 && g_hw.gsi_writes == gsi_w0 + 2u);
    /* Steady idle poll skips heavy diag MMIO sampling and avoids spurious IEOB_CLR/doorbells,
     * and skips redundant handoff writes/DMB when counters and state are unchanged (256-poll refresh). */
    ipa_r0 = g_hw.ipa_reads; ipa_w0 = g_hw.ipa_writes;
    gsi_r0 = g_hw.gsi_reads; gsi_w0 = g_hw.gsi_writes;
    fg_cell_ipa_poll();
    assert(g_hw.ipa_reads == ipa_r0 && g_hw.ipa_writes == ipa_w0);
    assert(g_hw.gsi_reads == gsi_r0 + FG_IPA_CH_COUNT && g_hw.gsi_writes == gsi_w0);
    assert(ih->magic == FG_IPA_HANDOFF_MAGIC && ih->tx_ok == 1u);
    ((struct FgIpaHandoff *)(handoff_page + FG_IPA_HANDOFF_OFFSET))->magic = 0x11223344u;
    ipa_r0 = g_hw.ipa_reads; gsi_r0 = g_hw.gsi_reads; gsi_w0 = g_hw.gsi_writes;
    fg_cell_ipa_poll();
    assert(ih->magic == 0x11223344u);
    assert(g_hw.ipa_reads == ipa_r0 && g_hw.gsi_reads == gsi_r0 + FG_IPA_CH_COUNT && g_hw.gsi_writes == gsi_w0);
    for (unsigned p = 2u; p < 255u; ++p)
        fg_cell_ipa_poll();
    assert(ih->magic == 0x11223344u);
    fg_cell_ipa_poll();
    assert(ih->magic == FG_IPA_HANDOFF_MAGIC);
    const struct FgGsiTre *tx_ring = (const struct FgGsiTre *)g_hw.dma;
    assert(tx_ring[0].addr == 0x10000000ull + 8u * 4096u);
    assert((tx_ring[0].flags >> GSI_TRE_TYPE_SHIFT) == GSI_RE_XFER);
    assert((tx_ring[0].flags & GSI_TRE_FLAG_IEOT) != 0u);
    assert((tx_ring[0].flags & GSI_TRE_FLAG_BEI) == 0u);
    const uint8_t *tx_dma_pkt = g_hw.dma + 8u * 4096u;
    struct QmapFrame decoded_tx;
    assert(qmap_decode_frame(tx_dma_pkt, tx_ring[0].len_opcode, QMAP_AGGR_LIMIT, &decoded_tx) == 0);
    assert(decoded_tx.mux_id == 3u && decoded_tx.payload_len == v4_len);
    assert(memcmp(decoded_tx.payload, tx_v4, v4_len) == 0);

    /* Simulate TX completion event and check RX QMAP decode + latency telemetry. */
    g_mock_now_ms += 47ul;
    push_mock_gsi_event(FG_IPA_CH_AP_MODEM_TX, 0x10000000ull, 0u, &ev_wp[FG_IPA_CH_AP_MODEM_TX]);
    uint8_t *rx_slot0 = g_hw.dma + 8u * 4096u + FG_IPA_TX_SLOTS * FG_IPA_BUF_STRIDE;
    uint16_t rx_qlen = 0u;
    assert(qmap_encode_raw_ip(4u, tx_v6, v6_len, 1, rx_slot0, FG_IPA_BUF_STRIDE, &rx_qlen) == 0);
    push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX, 0x10000000ull + 8u * 4096u + FG_IPA_TX_SLOTS * FG_IPA_BUF_STRIDE,
                        rx_qlen, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);

    uint8_t pop_mux = 0u;
    uint16_t pop_len = 0u;
    assert(fg_cell_qmap_rx_pop(&pop_mux, rx_pop_buf, sizeof(rx_pop_buf), &pop_len) == 1);
    assert(pop_mux == 4u && pop_len == v6_len && memcmp(rx_pop_buf, tx_v6, v6_len) == 0);
    assert(fg_cell_qmap_rx_pop(&pop_mux, rx_pop_buf, sizeof(rx_pop_buf), &pop_len) == 0);
    fg_cell_ipa_stats(&st);
    assert(st.tx_comp_last_us == 47000u && st.tx_comp_max_us == 47000u);
    assert(st.tx_rx_last_us == 47000u && st.tx_rx_max_us == 47000u);
    assert(st.last_tx_burst_before_rx == 1u && st.tx_since_last_rx == 0u);
    assert(st.max_poll_gap_us == 47000u && st.tx_tcp_retrans == 0u && st.rx_tcp_retrans == 0u);

    /* Post-traffic QMI_IPA_CONFIG updates stats without overwriting `ipa: c=...` latency logs. */
    {
        uint32_t pre_cfg_cnt = g_trace_count;
        uint8_t cmsg[256];
        struct QmiIpaConfigReq creq2 = {
            .has_max_aggr_frame_size = 1u, .max_aggr_frame_size = 4096u,
            .has_dl_aggr_time_limit = 1u, .dl_aggr_time_limit = 7u,
        };
        assert(pre_cfg_cnt > 0u && pre_cfg_cnt <= TEST_TRACE_CAP);
        assert(strncmp(g_trace_ring[pre_cfg_cnt - 1u].event, "ipa: c=", 7u) == 0);
        unsigned cn = qmi_ipa_build_config_req(cmsg, sizeof(cmsg), 99u, &creq2);
        fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, 0x2099u, cmsg, cn);
        fg_cell_ipa_stats(&st);
        assert(st.ipa_cfg_max_aggr_frame_size == 4096u && st.ipa_cfg_dl_aggr_time_ms == 7u);
        assert(g_trace_count == pre_cfg_cnt);
        assert(strncmp(g_trace_ring[g_trace_count - 1u].event, "ipa: c=", 7u) == 0);
    }

    /* QMAP flow control DISABLE -> pauses TX & transmits ACK, ENABLE -> resumes TX. */
    struct QmapFlowControlCmd fc_dis = {
        .mux_id = 4u, .command_name = QMAP_CMD_FLOW_DISABLE, .cmd_type = QMAP_CMD_TYPE_REQUEST,
        .ip_family = 2u, .transaction_id = 99u, .flow_control_seq_num = 1u, .qos_id = 0u,
    };
    uint8_t *rx_slot1 = rx_slot0 + FG_IPA_BUF_STRIDE;
    uint16_t fc_len = 0u;
    assert(qmap_encode_flow_cmd(&fc_dis, rx_slot1, FG_IPA_BUF_STRIDE, &fc_len) == 0);
    push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                        0x10000000ull + 8u * 4096u + (FG_IPA_TX_SLOTS + 1u) * FG_IPA_BUF_STRIDE,
                        fc_len, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
    fg_cell_ipa_poll();
    fg_cell_ipa_stats(&st);
    assert(st.tx_flow_paused == 1u && st.flow_cmds == 1u);
    assert(g_hw.tx_db_count == 2u); /* ACK TRE sent */
    assert(fg_cell_qmap_tx(4u, tx_v6, v6_len) == -2);

    fc_dis.command_name = QMAP_CMD_FLOW_ENABLE;
    fc_dis.transaction_id = 100u;
    uint8_t *rx_slot2 = rx_slot1 + FG_IPA_BUF_STRIDE;
    assert(qmap_encode_flow_cmd(&fc_dis, rx_slot2, FG_IPA_BUF_STRIDE, &fc_len) == 0);
    push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                        0x10000000ull + 8u * 4096u + (FG_IPA_TX_SLOTS + 2u) * FG_IPA_BUF_STRIDE,
                        fc_len, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
    fg_cell_ipa_set_rx_cb(test_rx_cb);
    uint8_t *rx_slot3 = rx_slot2 + FG_IPA_BUF_STRIDE;
    assert(qmap_encode_raw_ip(5u, tx_v4, v4_len, 1, rx_slot3, FG_IPA_BUF_STRIDE, &rx_qlen) == 0);
    push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                        0x10000000ull + 8u * 4096u + (FG_IPA_TX_SLOTS + 3u) * FG_IPA_BUF_STRIDE,
                        rx_qlen, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
    fg_cell_ipa_poll();
    fg_cell_ipa_stats(&st);
    assert(st.tx_flow_paused == 0u && g_cb_mux == 5u && g_cb_len == v4_len);

    /* Strict !modem_resetting bus-hang protection: ZERO IPA/GSI MMIO access while resetting! */
    fg_cell_set_modem_resetting(1);
    assert(fg_cell_ipa_ready() == 0);
    uint32_t snap_r = g_hw.ipa_reads + g_hw.gsi_reads;
    uint32_t snap_w = g_hw.ipa_writes + g_hw.gsi_writes;
    assert(fg_cell_qmap_tx(1u, tx_v4, v4_len) == -1);
    fg_cell_ipa_poll();
    assert((g_hw.ipa_reads + g_hw.gsi_reads) == snap_r);
    assert((g_hw.ipa_writes + g_hw.gsi_writes) == snap_w);
    fg_cell_ipa_stats(&st);
    assert(st.bus_guard_blocks > 0u);
    const struct FgIpaHandoff *ih_rst = (const struct FgIpaHandoff *)(handoff_page + FG_IPA_HANDOFF_OFFSET);
    assert(ih_rst->magic == FG_IPA_HANDOFF_MAGIC);
    assert(ih_rst->modem_resetting == 1u);
    assert(ih_rst->tx_ok == 1u && ih_rst->rx_ok == 2u && ih_rst->errors == st.bus_guard_blocks);
    fg_cell_ipa_set_clock_active(0);
    assert(ih_rst->smp2p_diag == (0x1u << 16));
}

static void test_wda_fallback_exhaustion_to_no_ep(void)
{
    struct FgIpaConfig cfg;
    struct FgIpaStats st;
    uint8_t handoff_page[4096];

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    memset(&cfg, 0, sizeof(cfg));
    memset(handoff_page, 0, sizeof(handoff_page));
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x0400u;
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;

    cfg.dma_virt = (uintptr_t)g_hw.dma;
    cfg.dma_iova = 0x10000000ull;
    cfg.dma_size = sizeof(g_hw.dma);
    cfg.handoff_va = (uintptr_t)handoff_page;
    cfg.mmio_ops = &g_mmio_ops;
    cfg.mux_id = 1u;
    cfg.clock_active = 1u;
    cfg.ep_type = QMI_DATA_EP_EMBEDDED;
    cfg.ep_iface_id = 1u;
    g_qmi.reject_wda_until_attempt = 4; /* Reject (4,1), (4,0), (5,1), (5,0); accept no-ep (0,0). */

    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);

    /* Also verify reverse order: 0x0020 arrives BEFORE QMI_IPA_INIT_DRIVER_RESP. */
    inject_modem_ind_reg();
    assert(g_qmi.init_complete_ind_rx == 0 && g_qmi.last_rsp_dst_port == 0x2099u);
    fg_cell_ipa_poll(); /* sends QMI_IPA_INIT_DRIVER first -> triggers 0x0022 IND to 0x2099u */
    assert(g_qmi.init_complete_ind_rx == 1 && g_qmi.last_ind_dst_port == 0x2099u);
    assert(g_qmi.wda_attempts == 0);
    const struct FgIpaHandoff *ih = (const struct FgIpaHandoff *)(handoff_page + FG_IPA_HANDOFF_OFFSET);
    inject_modem_qmi_post_ind_requests(0u); /* modem_init_done = 1 (also accepts status=0) */
    assert(ih->qmi_rx_diag == 0x209906dfu);

    fg_cell_ipa_poll(); /* attempt 1: (4,1) rejected */
    assert(g_qmi.last_wda_has_ep == 1u && g_qmi.last_wda_ep_type == 4u && g_qmi.last_wda_ep_iface == 1u);
    assert(g_qmi.last_wda_dl_max_size == FG_IPA_BUF_STRIDE);
    assert(g_qmi.last_wda_has_dl_min_pad == 1u && g_qmi.last_wda_dl_min_pad == 0u);
    fg_cell_ipa_poll(); /* attempt 2: (4,0) rejected */
    assert(g_qmi.last_wda_has_ep == 1u && g_qmi.last_wda_ep_type == 4u && g_qmi.last_wda_ep_iface == 0u);
    fg_cell_ipa_poll(); /* attempt 3: (5,1) rejected */
    assert(g_qmi.last_wda_has_ep == 1u && g_qmi.last_wda_ep_type == 5u && g_qmi.last_wda_ep_iface == 1u);
    fg_cell_ipa_poll(); /* attempt 4: (5,0) rejected */
    assert(g_qmi.last_wda_has_ep == 1u && g_qmi.last_wda_ep_type == 5u && g_qmi.last_wda_ep_iface == 0u);
    fg_cell_ipa_poll(); /* attempt 5: no-ep accepted */
    assert(g_qmi.last_wda_has_ep == 0u && g_qmi.wda_configured == 1);
    fg_cell_ipa_stats(&st);
    assert(st.wda_configured == 1u);
    assert(ih->wda_mode == 0u && ih->wda_done == 1u);
}

static void test_smp2p_modem_fatal_blocks_ipa(void)
{
    struct FgIpaConfig cfg;
    uint8_t handoff_page[4096];

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    memset(&cfg, 0, sizeof(cfg));
    memset(handoff_page, 0, sizeof(handoff_page));

    struct FgWlanHandoff *wh = (struct FgWlanHandoff *)handoff_page;
    wh->ready = FG_WLAN_READY;
    wh->modem_sampled = 1u;
    wh->modem_state = 0x7u; /* bit 0 fatal asserted */

    cfg.dma_virt = (uintptr_t)g_hw.dma;
    cfg.dma_iova = 0x10000000ull;
    cfg.dma_size = sizeof(g_hw.dma);
    cfg.handoff_va = (uintptr_t)handoff_page;
    cfg.mmio_ops = &g_mmio_ops;
    cfg.mux_id = 1u;
    cfg.clock_active = 0u;
    cfg.modem_resetting = 0u;

    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);
    assert(fg_ipa_can_dma() == 0);

    fg_cell_ipa_set_clock_active(1);
    fg_cell_ipa_poll();

    const struct FgIpaHandoff *ih = (const struct FgIpaHandoff *)(handoff_page + FG_IPA_HANDOFF_OFFSET);
    assert(g_hw.ipa_reads == 0u && g_hw.ipa_writes == 0u);
    assert(g_hw.gsi_reads == 0u && g_hw.gsi_writes == 0u);
    assert(g_qmi.sent_count == 0u);
    assert(ih->modem_resetting == 1u);
    assert(fg_cell_ipa_ready() == 0);
    assert(fg_ipa_can_dma() == 0);

    /* Passive polling while latched must NOT spin bus_guard_blocks into an artificial error storm. */
    struct FgIpaStats st;
    fg_cell_ipa_stats(&st);
    uint32_t blocks_before = st.bus_guard_blocks;
    uint32_t err_before = ih->errors;
    for (unsigned i = 0u; i < 50u; ++i)
        fg_cell_ipa_poll();
    fg_cell_ipa_stats(&st);
    assert(st.bus_guard_blocks == blocks_before && ih->errors == err_before);

    /* An actual data-plane TX attempt during fatal reset increments bus_guard_blocks by exactly 1. */
    uint8_t dummy_pkt[24] = {0x45, 0};
    assert(fg_cell_qmap_tx(1u, dummy_pkt, sizeof(dummy_pkt)) == -1);
    fg_cell_ipa_stats(&st);
    assert(st.bus_guard_blocks == blocks_before + 1u && ih->errors == blocks_before + 1u);
}

static void test_dpm_open_port_and_wda_0x46_recovery(void)
{
    struct FgIpaConfig cfg;
    struct FgIpaStats st;
    uint8_t handoff_page[4096];

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    memset(&cfg, 0, sizeof(cfg));
    memset(handoff_page, 0, sizeof(handoff_page));
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x0400u;
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;

    cfg.dma_virt = (uintptr_t)g_hw.dma;
    cfg.dma_iova = 0x10000000ull;
    cfg.dma_size = sizeof(g_hw.dma);
    cfg.handoff_va = (uintptr_t)handoff_page;
    cfg.mmio_ops = &g_mmio_ops;
    cfg.mux_id = 1u;
    cfg.clock_active = 1u;
    cfg.ep_type = QMI_DATA_EP_EMBEDDED;
    cfg.ep_iface_id = 1u;
    g_qmi.dpm_present = 1;
    g_qmi.reject_wda_until_attempt = 5; /* Exhaust all 5 EPs in round 0, succeed on round 1 (4,1). */

    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);

    fg_cell_ipa_poll();
    inject_modem_ind_reg();
    inject_modem_qmi_post_ind_requests(1u);

    /* First poll after modem_init_done sends DPM OPEN_PORT before WDA SET_DATA_FORMAT. */
    fg_cell_ipa_poll();
    assert(g_qmi.dpm_open_rx == 1);
    assert(g_qmi.dpm_ep_type == QMI_DATA_EP_EMBEDDED && g_qmi.dpm_ep_iface == 1u);
    assert(g_qmi.dpm_rx_id == FG_IPA_EP_AP_MODEM_TX && g_qmi.dpm_tx_id == FG_IPA_EP_AP_MODEM_RX);
    assert(g_qmi.wda_attempts == 1);

    /* Exhaust remaining 4 candidates in round 0, then trigger GET_DATA_FORMAT probe + cooldown retry. */
    for (unsigned i = 0u; i < 4u; i++) fg_cell_ipa_poll();
    assert(g_qmi.wda_attempts == 5);
    assert(g_qmi.wda_configured == 0);

    /* Poll through GET_DATA_FORMAT probe + 64-tick cooldown until round 1 succeeds on (4,1). */
    for (unsigned i = 0u; i < 66u && !g_qmi.wda_configured; i++) fg_cell_ipa_poll();
    assert(g_qmi.wda_get_attempts == 1);
    assert(g_qmi.wda_attempts == 6);
    assert(g_qmi.last_wda_ep_type == QMI_DATA_EP_EMBEDDED && g_qmi.last_wda_ep_iface == 1u);
    assert(g_qmi.wda_configured == 1);
    fg_cell_ipa_stats(&st);
    assert(st.dpm_seen == 1u && st.dpm_sent == 1u && st.dpm_ok == 1u);
    assert(st.wda_rounds == 1u && st.wda_configured == 1u);
    assert(fg_cell_ipa_ready() == 1);

    /* Verify GET_DATA_FORMAT returning raw-IP + QMAP satisfies WDA readiness after SET exhaustion. */
    memset(&g_qmi, 0, sizeof(g_qmi));
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x0400u;
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;
    g_qmi.reject_wda_until_attempt = 20;
    g_qmi.wda_get_returns_rawip = 1;
    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);
    fg_cell_ipa_poll();
    inject_modem_ind_reg();
    inject_modem_qmi_post_ind_requests(1u);
    for (unsigned i = 0u; i < 7u; i++) fg_cell_ipa_poll();
    fg_cell_ipa_stats(&st);
    assert(g_qmi.wda_get_attempts == 1 && st.wda_configured == 1u && fg_cell_ipa_ready() == 1);
}

static void test_gsi_tx_retirement_and_rx_wrap(void)
{
    struct FgIpaConfig cfg;
    struct FgIpaStats st;
    uint8_t handoff_page[4096];
    uint8_t pkt[128];
    uint16_t plen = make_ipv6_udp(pkt, 20u);
    uint16_t ev_wp[FG_IPA_CH_COUNT] = {0, 0, 0, 0};

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    memset(&cfg, 0, sizeof(cfg));
    memset(handoff_page, 0, sizeof(handoff_page));
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x0415u;
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;
    for (uint32_t c = 0u; c < FG_IPA_CH_COUNT; ++c) {
        g_hw.gsi[(GSI_REG_CH_CNTXT_4_BASE + c * GSI_REG_CH_STRIDE) / 4u] =
            (uint32_t)(0x10000000ull + (uint64_t)c * 4096u);
        g_hw.gsi[(GSI_REG_CH_CNTXT_6_BASE + c * GSI_REG_CH_STRIDE) / 4u] =
            (uint32_t)(0x10000000ull + (uint64_t)c * 4096u);
    }

    cfg.dma_virt = (uintptr_t)g_hw.dma;
    cfg.dma_iova = 0x10000000ull;
    cfg.dma_size = sizeof(g_hw.dma);
    cfg.handoff_va = (uintptr_t)handoff_page;
    cfg.mmio_ops = &g_mmio_ops;
    cfg.mux_id = 1u;
    cfg.clock_active = 1u;
    cfg.ep_type = QMI_DATA_EP_EMBEDDED;
    cfg.ep_iface_id = 0u;

    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);
    fg_cell_ipa_poll();
    inject_modem_qmi_requests(1u);
    fg_cell_ipa_poll();
    assert(fg_cell_ipa_ready() == 1);

    /* Retire the 5 chained AP_CMD_TX init TREs via event on tre_idx=4. */
    for (uint32_t c = 0u; c < FG_IPA_CH_COUNT; ++c) {
        g_hw.gsi[(GSI_REG_CH_CNTXT_0_BASE + c * GSI_REG_CH_STRIDE) / 4u] |= (2u << 20);
        g_hw.gsi[(GSI_REG_EV_CNTXT_0_BASE + c * GSI_REG_EV_STRIDE) / 4u] |= (2u << 20);
    }
    push_mock_gsi_event(FG_IPA_CH_AP_CMD_TX, 0x10000000ull + 4096u + 4u * 16u, 0u,
                        &ev_wp[FG_IPA_CH_AP_CMD_TX]);
    fg_cell_ipa_poll();
    const struct FgIpaHandoff *ih = (const struct FgIpaHandoff *)(handoff_page + FG_IPA_HANDOFF_OFFSET);
    assert((ih->gsi_rx_diag & 0xffu) == 5u);

    /* Saturate TX ring at 87 pending packets (88 TX slots, 128 TREs), then retire in batches to wrap cleanly. */
    g_mock_now_ms = 5000ul;
    assert(fg_cell_ipa_tx_pending() == 0);
    for (unsigned i = 0u; i < FG_IPA_TX_MAX_INFLIGHT; ++i)
        assert(fg_cell_qmap_tx(1u, pkt, plen) == 0);
    assert(fg_cell_ipa_tx_pending() == 1);
    assert(fg_cell_qmap_tx(1u, pkt, plen) == -2);

    g_mock_now_ms += 5ul;
    for (unsigned batch = 0u; batch < 10u; ++batch) {
        uint16_t tre_idx = (uint16_t)((batch * 3u + 2u) % FG_IPA_TRE_COUNT);
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_TX,
                            0x10000000ull + (uint64_t)tre_idx * 16u,
                            0u, &ev_wp[FG_IPA_CH_AP_MODEM_TX]);
        fg_cell_ipa_poll();
    }
    for (unsigned i = 0u; i < 15u; ++i)
        assert(fg_cell_qmap_tx(1u, pkt, plen) == 0);
    fg_cell_ipa_stats(&st);
    assert(st.tx_packets == FG_IPA_TX_MAX_INFLIGHT + 15u);
    assert(st.tx_comp_last_us == 5000u && st.tx_comp_max_us == 5000u);
    assert((ih->gsi_rx_diag >> 24) == 30u);

    /* Simulate 160 DL QMAP frames using real hardware ev.xfer_ptr = tre_ring IOVA across full 128-slot wrap. */
    fg_cell_ipa_set_rx_cb(test_rx_cb);
    uint16_t rx_hw_idx = 0u;
    struct FgGsiTre *mdm_ring = (struct FgGsiTre *)(g_hw.dma + 3u * 4096u);
    g_mock_now_ms += 1000ul;
    for (unsigned n = 0u; n < 160u; ++n) {
        uint64_t buf_iova = mdm_ring[rx_hw_idx].addr;
        uint64_t rx_base = 0x10000000ull + 8u * 4096u + FG_IPA_TX_SLOTS * FG_IPA_BUF_STRIDE;
        assert(buf_iova >= rx_base &&
               buf_iova < rx_base + (uint64_t)FG_IPA_RX_SLOTS * FG_IPA_BUF_STRIDE);
        uint16_t slot = (uint16_t)((buf_iova - rx_base) / FG_IPA_BUF_STRIDE);
        uint8_t *slot_va = g_hw.dma + 8u * 4096u + (FG_IPA_TX_SLOTS + slot) * FG_IPA_BUF_STRIDE;
        uint16_t qlen = 0u;
        pkt[plen - 1u] = (uint8_t)(n + 1u);
        assert(qmap_encode_raw_ip(1u, pkt, plen, 1, slot_va, FG_IPA_BUF_STRIDE, &qlen) == 0);
        g_cb_len = 0u;
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                            0x10000000ull + 3u * 4096u + (uint64_t)rx_hw_idx * 16u,
                            qlen, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
        fg_cell_ipa_poll();
        if (n == 0u) {
            fg_cell_ipa_stats(&st);
            assert(st.tx_rx_last_us == 1005000u && st.tx_rx_max_us == 1005000u);
            assert(st.last_tx_burst_before_rx == FG_IPA_TX_MAX_INFLIGHT + 15u);
            assert(st.tx_since_last_rx == 0u);
        }
        assert(g_cb_mux == 1u && g_cb_len == plen);
        assert(g_cb_pkt[plen - 1u] == (uint8_t)(n + 1u));
        rx_hw_idx = (uint16_t)((rx_hw_idx + 1u) % FG_IPA_TRE_COUNT);
    }

    /* Also verify AP_LAN_RX (ch=2) completion wraps 16-slot ring cleanly without dropping RX frames. */
    struct FgGsiTre *lan_ring = (struct FgGsiTre *)(g_hw.dma + 2u * 4096u);
    assert(lan_ring[0].addr != mdm_ring[0].addr);
    for (unsigned k = 0u; k < 20u; ++k) {
        uint16_t lidx = (uint16_t)(k % FG_IPA_LAN_TRE_COUNT);
        push_mock_gsi_event(FG_IPA_CH_AP_LAN_RX,
                            0x10000000ull + 2u * 4096u + (uint64_t)lidx * 16u,
                            16u, &ev_wp[FG_IPA_CH_AP_LAN_RX]);
        fg_cell_ipa_poll();
    }
    fg_cell_ipa_publish_handoff((uintptr_t)handoff_page);
    fg_cell_ipa_stats(&st);
    assert(st.rx_packets == 160u && st.rx_drops == 0u);
    assert(((ih->gsi_rx_diag >> 16) & 0xffu) == 20u);
    assert(((ih->gsi_rx_diag >> 8) & 0xffu) == 160u);
    assert((ih->gsi_ch_state & 0xffffu) == 0x2222u);
    assert(((ih->gsi_ev_rp >> 24) & 0x7fu) == 32u);
    assert(((ih->gsi_ev_rp >> 16) & 0x7fu) == 4u);

    /* Verify strict single-packet QMAP DL + explicit RX drop accounting (zero silent drops). */
    {
        uint64_t rx_base = 0x10000000ull + 8u * 4096u + FG_IPA_TX_SLOTS * FG_IPA_BUF_STRIDE;
        uint16_t slot = (uint16_t)((mdm_ring[rx_hw_idx].addr - rx_base) / FG_IPA_BUF_STRIDE);
        uint8_t *slot_va = g_hw.dma + 8u * 4096u + (FG_IPA_TX_SLOTS + slot) * FG_IPA_BUF_STRIDE;
        uint16_t total_len = 0u, sub_len = 0u;

        /* 1) Aggregated multi-QMAP DL frame rejected cleanly when QMAP_DL_AGGR_LIMIT == 1u. */
        assert(qmap_encode_raw_ip(1u, pkt, plen, 1, slot_va, FG_IPA_BUF_STRIDE, &sub_len) == 0);
        total_len = (uint16_t)(total_len + sub_len);
        assert(qmap_encode_raw_ip(1u, pkt, plen, 1, slot_va + total_len,
                                  (uint16_t)(FG_IPA_BUF_STRIDE - total_len), &sub_len) == 0);
        total_len = (uint16_t)(total_len + sub_len);
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                            0x10000000ull + 3u * 4096u + (uint64_t)rx_hw_idx * 16u,
                            total_len, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
        fg_cell_ipa_poll();
        fg_cell_ipa_stats(&st);
        assert(st.rx_packets == 160u && st.rx_drops == 1u);
        rx_hw_idx = (uint16_t)((rx_hw_idx + 1u) % FG_IPA_TRE_COUNT);

        /* 2) ev.len == 0 and ev.len > FG_IPA_BUF_STRIDE count as RX drops. */
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                            0x10000000ull + 3u * 4096u + (uint64_t)rx_hw_idx * 16u,
                            0u, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
        rx_hw_idx = (uint16_t)((rx_hw_idx + 1u) % FG_IPA_TRE_COUNT);
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                            0x10000000ull + 3u * 4096u + (uint64_t)rx_hw_idx * 16u,
                            FG_IPA_BUF_STRIDE + 1u, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
        rx_hw_idx = (uint16_t)((rx_hw_idx + 1u) % FG_IPA_TRE_COUNT);
        fg_cell_ipa_poll();
        fg_cell_ipa_stats(&st);
        assert(st.rx_packets == 160u && st.rx_drops == 3u);

        /* 3) Downstream RX delivery failure (< 0) increments rx_drops without bumping rx_packets. */
        slot = (uint16_t)((mdm_ring[rx_hw_idx].addr - rx_base) / FG_IPA_BUF_STRIDE);
        slot_va = g_hw.dma + 8u * 4096u + (FG_IPA_TX_SLOTS + slot) * FG_IPA_BUF_STRIDE;
        assert(qmap_encode_raw_ip(1u, pkt, plen, 1, slot_va, FG_IPA_BUF_STRIDE, &sub_len) == 0);
        fg_cell_ipa_set_rx_cb(test_rx_fail_cb);
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                            0x10000000ull + 3u * 4096u + (uint64_t)rx_hw_idx * 16u,
                            sub_len, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
        fg_cell_ipa_poll();
        fg_cell_ipa_stats(&st);
        assert(st.rx_packets == 160u && st.rx_drops == 4u);
        rx_hw_idx = (uint16_t)((rx_hw_idx + 1u) % FG_IPA_TRE_COUNT);

        /* 4) Skipping 2 RX TREs (tre_idx != old_tail) charges +2 rx_drops and delivers target TRE. */
        fg_cell_ipa_set_rx_cb(test_rx_cb);
        uint16_t skip_idx = (uint16_t)((rx_hw_idx + 2u) % FG_IPA_TRE_COUNT);
        slot = (uint16_t)((mdm_ring[skip_idx].addr - rx_base) / FG_IPA_BUF_STRIDE);
        slot_va = g_hw.dma + 8u * 4096u + (FG_IPA_TX_SLOTS + slot) * FG_IPA_BUF_STRIDE;
        pkt[plen - 1u] = 0xc3u;
        assert(qmap_encode_raw_ip(1u, pkt, plen, 1, slot_va, FG_IPA_BUF_STRIDE, &sub_len) == 0);
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                            0x10000000ull + 3u * 4096u + (uint64_t)skip_idx * 16u,
                            sub_len, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
        fg_cell_ipa_poll();
        fg_cell_ipa_stats(&st);
        assert(st.rx_packets == 161u && st.rx_drops == 6u);
        assert(g_cb_mux == 1u && g_cb_len == plen && g_cb_pkt[plen - 1u] == 0xc3u);
        rx_hw_idx = (uint16_t)((skip_idx + 1u) % FG_IPA_TRE_COUNT);

        /* 5) TCP retransmit tracking skips pure 0-byte ACKs and counts duplicate data segments. */
        uint8_t tcp6[64];
        memset(tcp6, 0, sizeof(tcp6));
        tcp6[0] = 0x60u;
        tcp6[5] = 20u; /* IPv6 payload len = 20-byte TCP ACK header */
        tcp6[6] = 6u;  /* TCP */
        tcp6[7] = 64u;
        tcp6[40] = 0xc7u; tcp6[41] = 0x38u; /* sport = 51000 */
        tcp6[42] = 0x01u; tcp6[43] = 0xbbu; /* dport = 443 */
        tcp6[44] = 0x11u; tcp6[45] = 0x22u; tcp6[46] = 0x33u; tcp6[47] = 0x44u; /* seq */
        tcp6[52] = 0x50u; /* data offset = 20 bytes */
        tcp6[53] = 0x10u; /* pure ACK */
        assert(fg_cell_qmap_tx(1u, tcp6, 60u) == 0);
        assert(fg_cell_qmap_tx(1u, tcp6, 60u) == 0);
        fg_cell_ipa_stats(&st);
        assert(st.tx_tcp_retrans == 0u);

        tcp6[5] = 24u;    /* 20-byte TCP header + 4-byte payload */
        tcp6[53] = 0x18u; /* PSH+ACK */
        assert(fg_cell_qmap_tx(1u, tcp6, 64u) == 0);
        assert(fg_cell_qmap_tx(1u, tcp6, 64u) == 0);
        fg_cell_ipa_stats(&st);
        assert(st.tx_tcp_retrans == 1u);

        tcp6[40] = 0x01u; tcp6[41] = 0xbbu; /* sport = 443 */
        tcp6[42] = 0xc7u; tcp6[43] = 0x38u; /* dport = 51000 */
        for (unsigned r = 0u; r < 2u; ++r) {
            slot = (uint16_t)((mdm_ring[rx_hw_idx].addr - rx_base) / FG_IPA_BUF_STRIDE);
            slot_va = g_hw.dma + 8u * 4096u + (FG_IPA_TX_SLOTS + slot) * FG_IPA_BUF_STRIDE;
            assert(qmap_encode_raw_ip(1u, tcp6, 64u, 1, slot_va, FG_IPA_BUF_STRIDE, &sub_len) == 0);
            push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                                0x10000000ull + 3u * 4096u + (uint64_t)rx_hw_idx * 16u,
                                sub_len, &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
            fg_cell_ipa_poll();
            rx_hw_idx = (uint16_t)((rx_hw_idx + 1u) % FG_IPA_TRE_COUNT);
        }
        fg_cell_ipa_stats(&st);
        assert(st.rx_tcp_retrans == 1u);
    }
}

static uint64_t read_le64(const uint8_t *p)
{
    return (uint64_t)qmi_get_le32(p) | ((uint64_t)qmi_get_le32(p + 4u) << 32);
}

static void test_sm6225_fltrt_encoding_and_runtime_filters(void)
{
    uint8_t msg[1024];
    unsigned len;

    /* 1. Verify QMI_IPA INSTALL_FILTER_RULE ex (0x15) and ex2 (0x16) wire round-trip. */
    struct QmiIpaInstallFilterReq freq, freq_out;
    memset(&freq, 0, sizeof(freq));
    freq.rule_count = 2u;
    freq.has_source_pipe_index = 1u;
    freq.source_pipe_index = FG_IPA_EP_AP_MODEM_TX;
    freq.rules[0].ip_type = QMI_IPA_IP_V4;
    freq.rules[0].filter_action = 0; /* PASS_TO_ROUTING */
    freq.rules[0].is_route_tbl_idx_valid = 1u;
    freq.rules[0].route_table_index = 2u;
    freq.rules[0].is_mux_id_valid = 1u;
    freq.rules[0].mux_id = 1u;
    freq.rules[0].is_ex_spec = 1u;
    freq.rules[0].is_rule_id_valid = 1u;
    freq.rules[0].rule_id = 17u;
    freq.rules[0].is_rule_hashable = 1u;

    freq.rules[1].ip_type = QMI_IPA_IP_V6;
    freq.rules[1].rule_eq_bitmap = 0x0003u;
    freq.rules[1].tos_eq_present = 1u;
    freq.rules[1].tos_eq = 0x10u;
    freq.rules[1].protocol_eq_present = 1u;
    freq.rules[1].protocol_eq = 17u;
    freq.rules[1].num_offset_meq_32 = 1u;
    freq.rules[1].offset_meq_32[0].offset = 12u;
    freq.rules[1].offset_meq_32[0].value = 0x0a000002u;
    freq.rules[1].offset_meq_32[0].mask = 0xffffffffu;
    freq.rules[1].metadata_eq_present = 1u;
    freq.rules[1].metadata_eq.offset = 0u;
    freq.rules[1].metadata_eq.value = 0x00010000u;
    freq.rules[1].metadata_eq.mask = 0x00ff0000u;
    freq.rules[1].filter_action = 0;
    freq.rules[1].is_route_tbl_idx_valid = 1u;
    freq.rules[1].route_table_index = 4u;
    freq.rules[1].is_ex_spec = 1u;
    freq.rules[1].is_rule_id_valid = 1u;
    freq.rules[1].rule_id = 18u;

    len = qmi_ipa_build_install_filter_ex_req(msg, sizeof(msg), 11u, 0x15u, &freq);
    assert(len > 7u);
    assert(qmi_ipa_parse_install_filter_req(msg, len, &freq_out) == 0);
    assert(freq_out.rule_count == 2u && freq_out.source_pipe_index == FG_IPA_EP_AP_MODEM_TX);
    assert(freq_out.rules[0].is_ex_spec == 1u && freq_out.rules[0].rule_id == 17u &&
           freq_out.rules[0].is_rule_hashable == 1u && freq_out.rules[0].route_table_index == 2u);
    assert(freq_out.rules[1].num_offset_meq_32 == 1u &&
           freq_out.rules[1].offset_meq_32[0].offset == 12u &&
           freq_out.rules[1].offset_meq_32[0].value == 0x0a000002u);
    assert(freq_out.rules[1].metadata_eq_present == 1u &&
           freq_out.rules[1].metadata_eq.value == 0x00010000u &&
           freq_out.rules[1].rule_id == 18u);

    len = qmi_ipa_build_install_filter_ex_req(msg, sizeof(msg), 12u, 0x16u, &freq);
    assert(len > 7u && qmi_ipa_parse_install_filter_req(msg, len, &freq_out) == 0);
    assert(freq_out.rule_count == 2u && freq_out.rules[0].rule_id == 17u);

    /* 2. Verify QMI_IPA_FILTER_INSTALLED_NOTIF (0x24) & QMI_IPA_ENDP_DESC_IND (0x3f). */
    struct QmiIpaFilterInstalledNotifReq notif, notif_out;
    memset(&notif, 0, sizeof(notif));
    notif.source_pipe_index = FG_IPA_EP_AP_MODEM_TX;
    notif.install_status = 0u;
    notif.handle_count = 2u;
    notif.filter_spec_ids[0] = 0u; notif.filter_handles[0] = 1u;
    notif.filter_spec_ids[1] = 0u; notif.filter_handles[1] = 2u;
    notif.rule_id_count = 2u;
    notif.rule_ids[0] = 17u; notif.rule_ids[1] = 18u;
    len = qmi_ipa_build_filter_installed_notif_req(msg, sizeof(msg), 13u, &notif);
    assert(len > 7u);
    assert(qmi_ipa_parse_filter_installed_notif_req(msg, len, &notif_out) == 0);
    assert(notif_out.source_pipe_index == FG_IPA_EP_AP_MODEM_TX && notif_out.install_status == 0u);
    assert(notif_out.handle_count == 2u && notif_out.filter_handles[1] == 2u);
    assert(notif_out.rule_id_count == 2u && notif_out.rule_ids[1] == 18u);

    struct QmiIpaEndpDescInd edesc, edesc_out;
    memset(&edesc, 0, sizeof(edesc));
    edesc.ep_count = 1u;
    edesc.eps[0].ep_type = 4u;
    edesc.eps[0].iface_id = 3u;
    edesc.eps[0].ep_id = FG_IPA_EP_AP_MODEM_RX;
    edesc.eps[0].dir = 2u;
    edesc.has_num_eps = 1u;
    edesc.num_eps = 1u;
    len = qmi_ipa_build_endp_desc_ind(msg, sizeof(msg), 14u, &edesc);
    assert(len > 7u && qmi_ipa_parse_endp_desc_ind(msg, len, &edesc_out) == 0);
    assert(edesc_out.ep_count == 1u && edesc_out.eps[0].ep_id == FG_IPA_EP_AP_MODEM_RX);
    assert(edesc_out.has_num_eps == 1u && edesc_out.num_eps == 1u);

    /* 3. Verify SM6225 endpoint configs, boot SMEM table addresses/bitmaps, and runtime
     *    INSTALL_FILTER_RULE -> HW FLT rule programming + DMA_SHARED_MEM + hash flush. */
    struct FgIpaConfig cfg;
    struct FgIpaStats st;
    uint8_t handoff_page[4096];

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    memset(&cfg, 0, sizeof(cfg));
    memset(handoff_page, 0, sizeof(handoff_page));
    cfg.dma_virt = (uintptr_t)g_hw.dma;
    cfg.dma_iova = 0x10000000ull;
    cfg.dma_size = sizeof(g_hw.dma);
    cfg.handoff_va = (uintptr_t)handoff_page;
    cfg.mmio_ops = &g_mmio_ops;
    cfg.mux_id = 1u;
    cfg.clock_active = 1u;
    cfg.ep_type = QMI_DATA_EP_EMBEDDED;
    cfg.ep_iface_id = 1u;

    /* Verify non-zero SRAM base address encoding (`0x04000400` -> `baddr = 0x2000`). */
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x04000400u;
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;
    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_poll();
    fg_cell_ipa_stats(&st);
    assert(st.sram_baddr == 0x2000u);
    const struct FgGsiTre *b2k_ring = (const struct FgGsiTre *)(g_hw.dma + 1u * 4096u);
    const uint8_t *b2k_flt = g_hw.dma + (b2k_ring[3].addr - cfg.dma_iova);
    assert(((read_le64(b2k_flt + 8u) >> 40) & 0xffffu) == 0x2000u + FG_IPA_MEM_V4_FLT_OFF);

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    memset(handoff_page, 0, sizeof(handoff_page));
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x0400u; /* baddr=0 for mock_qmi_send INIT_DRIVER check */
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;
    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);
    fg_cell_ipa_poll();

    /* AP_MODEM_TX (ep=1): deaggr QMAP, HDR=4|ofst_meta_valid|ofst_pkt_size=2, HDR_EXT BE+pad. */
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HDR + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] ==
           (4u | (1u << 6) | (2u << 20)));
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HDR_EXT + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] ==
           ((1u << 0) | (1u << 1) | (1u << 3) | (2u << 10)));
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HDR_MASK + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] ==
           0x00ff0000u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_AGGR + FG_IPA_EP_AP_MODEM_TX * IPA_REG_ENDP_STRIDE) / 4u] ==
           ((2u << 0) | (6u << 2)));

    /* AP_MODEM_RX (ep=9): aggr_en MUST be 0 on ep >= 4; HDR_MASK selects byte 1. */
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_HDR_MASK + FG_IPA_EP_AP_MODEM_RX * IPA_REG_ENDP_STRIDE) / 4u] ==
           0xff000000u);
    assert(g_hw.ipa[(IPA_REG_ENDP_INIT_AGGR + FG_IPA_EP_AP_MODEM_RX * IPA_REG_ENDP_STRIDE) / 4u] == 0u);

    /* Boot AP_CMD_TX TREs [0..4]: inspect V4_RT (tre 1) and V4_FLT (tre 3) SMEM table encodings. */
    const struct FgGsiTre *cmd_ring = (const struct FgGsiTre *)(g_hw.dma + 1u * 4096u);
    assert(cmd_ring[0].len_opcode == IPA_CMD_HDR_INIT_LOCAL);
    assert(cmd_ring[1].len_opcode == IPA_CMD_IP_V4_ROUTING_INIT);
    assert(cmd_ring[3].len_opcode == IPA_CMD_IP_V4_FILTER_INIT);

    uint64_t cmd_scratch_iova = cmd_ring[0].addr; /* scratch + 0x000 */
    const uint8_t *scratch = g_hw.dma + (cmd_scratch_iova - cfg.dma_iova);
    const uint8_t *v4_flt_cmd = g_hw.dma + (cmd_ring[3].addr - cfg.dma_iova);
    uint64_t v4_flt_fl = read_le64(v4_flt_cmd + 8u);
    assert(((v4_flt_fl >> 28) & 0xfffu) == 48u);
    const uint8_t *flt_tbl = g_hw.dma + (read_le64(v4_flt_cmd + 16u) - cfg.dma_iova);
    uint64_t expected_empty = (((cmd_scratch_iova + 0x1000ull) >> 3) << 7) | 1ull;
    assert(read_le64(flt_tbl + 0u) == 0x136ull);
    for (unsigned i = 1u; i <= 5u; i++)
        assert(read_le64(flt_tbl + i * 8u) == expected_empty);

    const uint8_t *rt_tbl = scratch + 0x1400u;
    assert(read_le64(rt_tbl + 0u) == expected_empty);
    uint64_t dflt_rt_entry = read_le64(rt_tbl + 8u * 8u);
    assert((dflt_rt_entry & 1ull) == 1ull && dflt_rt_entry != expected_empty);
    uint64_t dflt_rt_rule = read_le64(scratch + 0x1600u);
    assert((dflt_rt_rule & 0xffffull) == 0x0020ull);
    assert(((dflt_rt_rule >> 16) & 0x1full) == FG_IPA_EP_AP_MODEM_RX);
    assert(((dflt_rt_rule >> 47) & 1ull) == 1ull);

    /* Complete INIT_DRIVER + INDICATION_REGISTER -> verifies INIT_COMPLETE_IND without unsolicited 0x3f. */
    inject_modem_ind_reg();
    assert(g_qmi.init_complete_ind_rx == 1 && g_qmi.endp_desc_ind_rx == 0);

    /* Inject runtime INSTALL_FILTER_RULE (ex 0x15): 1 V4 catch-all + 1 V6 masked -> TREs [5..7]. */
    len = qmi_ipa_build_install_filter_ex_req(msg, sizeof(msg), 21u, 0x15u, &freq);
    fg_cell_ipa_on_qmi_rx(QMI_CLIENT_IPA, 0u, 0x2099u, msg, len);
    fg_cell_ipa_stats(&st);
    assert(st.flt_hw_committed == 1u && st.filter_notif_sent == 1u && st.endp_desc_sent == 0u);
    assert(g_qmi.filter_installed_notif_rx == 1 && g_qmi.last_notif_dst_port == 0x2031u);
    assert(g_qmi.last_notif.source_pipe_index == FG_IPA_EP_AP_MODEM_TX);
    assert(g_qmi.last_notif.install_status == 0u);
    assert(g_qmi.last_notif.handle_count == 2u && g_qmi.last_notif.rule_id_count == 2u);
    assert(g_qmi.last_notif.rule_ids[0] == 17u && g_qmi.last_notif.rule_ids[1] == 18u);

    /* Inspect AP_CMD_TX TREs [5, 6, 7]: DMA V4_FLT+16, DMA V6_FLT+16, REG_WRITE HASH_FL. */
    assert(cmd_ring[5].len_opcode == IPA_CMD_DMA_SHARED_MEM);
    assert(cmd_ring[6].len_opcode == IPA_CMD_DMA_SHARED_MEM);
    assert(cmd_ring[7].len_opcode == IPA_CMD_REGISTER_WRITE);
    assert((cmd_ring[7].flags & GSI_TRE_FLAG_IEOT) != 0u);

    const uint8_t *dma_v4 = g_hw.dma + (cmd_ring[5].addr - cfg.dma_iova);
    const uint8_t *dma_v6 = g_hw.dma + (cmd_ring[6].addr - cfg.dma_iova);
    const uint8_t *reg_fl = g_hw.dma + (cmd_ring[7].addr - cfg.dma_iova);
    uint64_t dma_v4_q0 = read_le64(dma_v4);
    uint64_t dma_v6_q0 = read_le64(dma_v6);
    assert(((dma_v4_q0 >> 16) & 0xffffu) == 8u);
    assert(((dma_v4_q0 >> 32) & 0xffffu) == FG_IPA_MEM_V4_FLT_OFF + 16u);
    assert(read_le64(dma_v4 + 8u) == cmd_scratch_iova + 0x3800ull);
    assert(((dma_v6_q0 >> 32) & 0xffffu) == FG_IPA_MEM_V6_FLT_OFF + 16u);
    assert(read_le64(reg_fl + 0u) == (((uint64_t)IPA_REG_FILT_ROUT_HASH_FL << 16) | (0x11ull << 32)));
    assert(read_le64(reg_fl + 8u) == 0x11ull);

    /* Inspect encoded HW rules in DDR. */
    assert(read_le64(scratch + 0x3800u) == ((((cmd_scratch_iova + 0x1800ull) >> 3) << 7) | 1ull));
    uint64_t v4_hdr = read_le64(scratch + 0x1800u);
    assert((v4_hdr & 0xffffull) == 0x0020ull);
    assert(((v4_hdr >> 16) & 0x3ull) == 0ull);
    assert(((v4_hdr >> 21) & 0x1full) == 2ull);
    assert(((v4_hdr >> 26) & 1ull) == 1ull);
    assert(((v4_hdr >> 32) & 0x3ffull) == 17ull);
    assert(read_le64(scratch + 0x1808u) == 0ull && read_le64(scratch + 0x1810u) == 0ull);
    assert(read_le64(scratch + 0x1818u) == 0ull); /* terminator */

    uint64_t v6_hdr = read_le64(scratch + 0x2800u);
    assert((v6_hdr & 0xffffull) == ((1u << 0) | (1u << 1) | (1u << 5) | (1u << 6)));
    assert(((v6_hdr >> 21) & 0x1full) == 4ull);
    assert(((v6_hdr >> 32) & 0x3ffull) == 18ull);
    assert(scratch[0x2808u] == 0x10u && scratch[0x2809u] == 17u &&
           scratch[0x280au] == 12u && scratch[0x280bu] == 0u);
    assert(qmi_get_le32(scratch + 0x2810u) == 0xffffffffu &&
           qmi_get_le32(scratch + 0x2814u) == 0x0a000002u);
    assert(qmi_get_le32(scratch + 0x2818u) == 0x00ff0000u &&
           qmi_get_le32(scratch + 0x281cu) == 0x00010000u);
}

static void test_tx_batching_and_multi_dl_aggr(void)
{
    struct FgIpaConfig cfg;
    struct FgIpaStats st;
    uint8_t handoff_page[4096];
    uint8_t pkt4[64], pkt6[80];
    uint16_t p4 = make_ipv4_udp(pkt4, 9u);
    uint16_t p6 = make_ipv6_udp(pkt6, 16u);
    uint16_t ev_wp[FG_IPA_CH_COUNT] = {0, 0, 0, 0};

    memset(&g_hw, 0, sizeof(g_hw));
    memset(&g_qmi, 0, sizeof(g_qmi));
    memset(&cfg, 0, sizeof(cfg));
    memset(handoff_page, 0, sizeof(handoff_page));
    g_hw.ipa[IPA_REG_SHARED_MEM_SIZE / 4u] = 0x0415u;
    g_hw.gsi[GSI_REG_STATUS / 4u] = 1u;
    g_qmi.wda_rsp_dl_max_datagrams = 4u;

    cfg.dma_virt = (uintptr_t)g_hw.dma;
    cfg.dma_iova = 0x10000000ull;
    cfg.dma_size = sizeof(g_hw.dma);
    cfg.handoff_va = (uintptr_t)handoff_page;
    cfg.mmio_ops = &g_mmio_ops;
    cfg.mux_id = 1u;
    cfg.clock_active = 1u;
    cfg.ep_type = QMI_DATA_EP_EMBEDDED;
    cfg.ep_iface_id = 0u;

    assert(fg_cell_ipa_init(&cfg) == 0);
    fg_cell_ipa_bind_qmi(mock_qmi_send, mock_qmi_lookup);
    fg_cell_ipa_poll();
    inject_modem_qmi_requests(1u);
    fg_cell_ipa_poll();
    assert(fg_cell_ipa_ready() == 1);

    /* TX doorbell batching: 20 frames -> 1 intermediate doorbell at 16, 1 final doorbell at tx_batch(0). */
    uint32_t db0 = g_hw.tx_db_count;
    fg_cell_ipa_tx_batch(1);
    for (unsigned i = 0u; i < 15u; ++i)
        assert(fg_cell_qmap_tx(1u, pkt6, p6) == 0);
    assert(g_hw.tx_db_count == db0);
    assert(fg_cell_qmap_tx(1u, pkt6, p6) == 0);
    assert(g_hw.tx_db_count == db0 + 1u);
    for (unsigned i = 0u; i < 4u; ++i)
        assert(fg_cell_qmap_tx(1u, pkt6, p6) == 0);
    assert(g_hw.tx_db_count == db0 + 1u);
    fg_cell_ipa_tx_batch(0);
    assert(g_hw.tx_db_count == db0 + 2u);
    assert(fg_cell_ipa_tx_pending() == 1);

    /* Guard: tx_batch(0) with clock_active == 0 must not perform any GSI MMIO write. */
    fg_cell_ipa_tx_batch(1);
    assert(fg_cell_qmap_tx(1u, pkt6, p6) == 0);
    fg_cell_ipa_set_clock_active(0);
    uint32_t gsi_w0 = g_hw.gsi_writes;
    fg_cell_ipa_tx_batch(0);
    assert(g_hw.gsi_writes == gsi_w0);
    fg_cell_ipa_set_clock_active(1);
    fg_cell_ipa_poll(); /* flushes pending doorbell once clock returns */
    assert(g_hw.tx_db_count == db0 + 3u);

    /* Wrap TX buffer slots (88) and 128-TRE ring cleanly by retiring & sending 140 packets. */
    for (unsigned round = 0u; round < 7u; ++round) {
        uint16_t retire_idx = (uint16_t)((round * 20u + 19u) % FG_IPA_TRE_COUNT);
        push_mock_gsi_event(FG_IPA_CH_AP_MODEM_TX,
                            0x10000000ull + (uint64_t)retire_idx * 16u,
                            0u, &ev_wp[FG_IPA_CH_AP_MODEM_TX]);
        fg_cell_ipa_poll();
        if (round == 0u) {
            /* Second retirement for the 1 extra packet queued in the guard test. */
            push_mock_gsi_event(FG_IPA_CH_AP_MODEM_TX,
                                0x10000000ull + 20u * 16u,
                                0u, &ev_wp[FG_IPA_CH_AP_MODEM_TX]);
            fg_cell_ipa_poll();
            assert(fg_cell_ipa_tx_pending() == 0);
        }
        fg_cell_ipa_tx_batch(1);
        for (unsigned i = 0u; i < 20u; ++i)
            assert(fg_cell_qmap_tx(1u, pkt4, p4) == 0);
        fg_cell_ipa_tx_batch(0);
    }

    /* Multi-packet QMAP DL aggregation when WDA negotiated dl_max_datagrams = 4. */
    fg_cell_ipa_set_rx_cb(test_rx_cb);
    g_cb_count = 0u;
    struct FgGsiTre *mdm_ring = (struct FgGsiTre *)(g_hw.dma + 3u * 4096u);
    uint64_t rx_base = 0x10000000ull + 8u * 4096u + FG_IPA_TX_SLOTS * FG_IPA_BUF_STRIDE;
    uint16_t slot = (uint16_t)((mdm_ring[0].addr - rx_base) / FG_IPA_BUF_STRIDE);
    uint8_t *slot_va = g_hw.dma + 8u * 4096u + (FG_IPA_TX_SLOTS + slot) * FG_IPA_BUF_STRIDE;
    uint16_t l1 = 0u, l2 = 0u;
    assert(qmap_encode_raw_ip(1u, pkt4, p4, 1, slot_va, FG_IPA_BUF_STRIDE, &l1) == 0);
    assert(qmap_encode_raw_ip(2u, pkt6, p6, 1, slot_va + l1,
                              (uint16_t)(FG_IPA_BUF_STRIDE - l1), &l2) == 0);
    push_mock_gsi_event(FG_IPA_CH_AP_MODEM_RX,
                        0x10000000ull + 3u * 4096u,
                        (uint16_t)(l1 + l2), &ev_wp[FG_IPA_CH_AP_MODEM_RX]);
    fg_cell_ipa_poll();
    fg_cell_ipa_stats(&st);
    assert(st.wda_dl_max_datagrams == 4u);
    assert(g_cb_count == 2u && st.rx_packets == 2u && st.rx_drops == 0u);
    assert(g_cb_mux == 2u && g_cb_len == p6);
    assert(memcmp(g_cb_pkt, pkt6, p6) == 0);
}

int main(void)
{
    test_qmap_codecs();
    test_qmi_wda_and_ipa_codecs();
    test_ipa_gsi_and_bus_guards();
    test_wda_fallback_exhaustion_to_no_ep();
    test_smp2p_modem_fatal_blocks_ipa();
    test_dpm_open_port_and_wda_0x46_recovery();
    test_gsi_tx_retirement_and_rx_wrap();
    test_sm6225_fltrt_encoding_and_runtime_filters();
    test_tx_batching_and_multi_dl_aggr();
    printf("PASS: test_ipa_qmap\n");
    return 0;
}
