#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "memory.h"
#include "qmi_cellular.h"
#include "rfs_preseed_ufs.inc"

_Static_assert(sizeof(struct FgCellQmiStatus) == 360, "FgCellQmiStatus matches service.rs layout");
_Static_assert(QMI_PDC_GET_SELECTED_CONFIG == 0x0022u, "PDC GET_SELECTED_CONFIG is 0x0022");
_Static_assert(QMI_PDC_LIST_CONFIGS == 0x0024u, "PDC LIST_CONFIGS is 0x0024");
_Static_assert(QMI_PDC_GET_CONFIG_INFO == 0x0028u, "PDC GET_CONFIG_INFO is 0x0028");

/* Host test symbols exported by firmware_services.c, modem_smem.c, radio_platform.c */
extern unsigned memshare_enabled;
extern unsigned rfs_enabled;
extern unsigned fg_memshare_non1_count(void);
extern unsigned memshare_handle(const uint8_t *req, unsigned bytes, uint8_t *response,
                                void (*log_value)(const char *, unsigned long));
extern unsigned rfs_handle(const uint8_t *request, unsigned bytes, uint8_t response[32],
                           void (*log_value)(const char *, unsigned long));
extern unsigned fg_tftp_ram_stats(unsigned *files_out, unsigned *used_bytes_out,
                                  unsigned *total_writes_out);
extern unsigned fg_tftp_seed_ro_handoff(const struct FgRfsPreseedHandoff *rh,
                                        const uint8_t *preseed_base, unsigned preseed_bytes);
extern void fg_tftp_reset_all_test(void);
extern int fg_tftp_ram_lookup(const char *path, const uint8_t **data_out, unsigned *size_out);
extern void fg_tftp_reset_transfers(void);
extern unsigned fg_tftp_wlan_stats(unsigned *blocks_out, unsigned *done_out, unsigned *started_out);
extern unsigned tftp_handle(unsigned dst, unsigned src, const uint8_t *req, unsigned bytes,
                            uint8_t *response, unsigned *origin,
                            void (*log_value)(const char *, unsigned long));
extern unsigned tftp_next(uint8_t *response, unsigned *origin, unsigned *dest,
                          void (*log_value)(const char *, unsigned long));
extern void tftp_data_sent(unsigned client, const uint8_t *response, unsigned bytes);
extern void tftp_read_ack(unsigned src, const uint8_t *req,
                          void (*log_value)(const char *, unsigned long));

extern void fg_glink_reasm_reset(void);
extern int fg_glink_reasm_feed(int is_cont, unsigned intent_id, const uint8_t *chunk,
                               unsigned bytes, unsigned left,
                               const uint8_t **out_buf, unsigned *out_len);
extern void fg_qrtr_dispatch_test_frame(const uint8_t *frame, unsigned bytes,
                                        void (*log_value)(const char *, unsigned long));
extern int fg_glink_open_test(unsigned channel, const char *name, unsigned name_bytes,
                              uint32_t *ack_hdr_out, uint32_t *ack_val_out);

struct FgRadioLogEntry {
    uint32_t ms;
    uint32_t seq;
    uint64_t detail;
    char event[48];
};
extern struct FgWlanHandoff *fg_host_handoff_ptr(void);
extern void fg_radio_log(const char *event, unsigned long detail);
extern unsigned fg_radio_log_count(void);
extern int fg_radio_log_get(unsigned index_from_oldest, struct FgRadioLogEntry *out);
extern void fg_modem_crash_record(const volatile uint8_t *reason, unsigned bytes);
extern unsigned fg_host_smp2p_kicks;
extern void fg_smp2p_bind_tx_test(volatile uint32_t *words, unsigned size_bytes);
extern void fg_smp2p_scan_peer_words(const volatile uint32_t *words, unsigned size_bytes,
                                     volatile struct FgWlanHandoff *status);

/* Required freestanding stubs linked against the target C translation units */
__attribute__((visibility("hidden"))) const uint8_t wlan_board_blob[4] = {0};
__attribute__((visibility("hidden"))) const uint8_t wlan_board_blob_end[1] = {0};
__attribute__((visibility("hidden"))) const uint8_t wlan_regdb_blob[4] = {0};
__attribute__((visibility("hidden"))) const uint8_t wlan_regdb_blob_end[1] = {0};

static unsigned long mock_time_ms = 1000;

unsigned long read_counter(void) { return mock_time_ms * 1000ul; }
unsigned long read_cntfrq(void) { return 1000000ul; }
void delay_ms(unsigned ms) { mock_time_ms += ms; }
void fg_firmware_servers(const struct FgWlanHandoff *h) { (void)h; }
int wlan_power_rails(void) { return 1; }
int arm_ap_watchdog(void) { return 1; }
void disarm_ap_watchdog(void) {}
void pet_ap_watchdog(void) {}
int wlfw_map_region(unsigned base, unsigned size, unsigned secure,
                    void (*log_value)(const char *, unsigned long))
{
    (void)base;
    (void)size;
    (void)secure;
    (void)log_value;
    return 1;
}
int wlan_ce_grant(void (*log_value)(const char *, unsigned long))
{
    (void)log_value;
    return 1;
}
void live_reason_text(const volatile uint8_t *reason, unsigned bytes)
{
    (void)reason;
    (void)bytes;
}

static unsigned log_calls;
static void test_logger(const char *msg, unsigned long detail)
{
    ++log_calls;
    fg_radio_log(msg, detail);
}

static void put_le16(uint8_t *p, uint16_t v)
{
    p[0] = (uint8_t)(v & 0xffu);
    p[1] = (uint8_t)((v >> 8) & 0xffu);
}

static void put_le32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)(v & 0xffu);
    p[1] = (uint8_t)((v >> 8) & 0xffu);
    p[2] = (uint8_t)((v >> 16) & 0xffu);
    p[3] = (uint8_t)((v >> 24) & 0xffu);
}

/* Build a QRTR v1/v3 frame for fg_qrtr_dispatch_test_frame(). */
static unsigned build_qrtr_v3(uint8_t *out, unsigned type, unsigned src_node, unsigned src_port,
                              unsigned dst_node, unsigned dst_port,
                              const uint8_t *body, unsigned body_len)
{
    uint32_t w0 = 3u | ((type & 0xffu) << 8);
    put_le32(out + 0, w0);
    put_le32(out + 4, body_len);
    put_le32(out + 8, (src_node & 0xffffu) | ((src_port & 0xffffu) << 16));
    put_le32(out + 12, (dst_node & 0xffffu) | ((dst_port & 0xffffu) << 16));
    if (body && body_len) memcpy(out + 16, body, body_len);
    return 16u + body_len;
}

static unsigned build_qrtr_ctrl_server(uint8_t *out, unsigned type, uint32_t service,
                                       uint32_t instance, uint32_t node, uint32_t port)
{
    uint8_t payload[20];
    put_le32(payload + 0, type);
    put_le32(payload + 4, service);
    put_le32(payload + 8, instance);
    put_le32(payload + 12, node);
    put_le32(payload + 16, port);
    return build_qrtr_v3(out, type, node, 0xfffeu, 1u, 0xfffeu, payload, sizeof(payload));
}

/* ---- 1. GLINK Multi-Chunk Reassembly ---- */
static void test_glink_reassembly(void)
{
    fg_glink_reasm_reset();
    unsigned before_svc = 0, before_del = 0, before_cont = 0;
    fg_qrtr_stats(&before_svc, &before_del, &before_cont);

    uint8_t single[32];
    for (unsigned i = 0; i < sizeof(single); ++i) single[i] = (uint8_t)(i + 1u);
    const uint8_t *out = 0;
    unsigned out_len = 0;
    assert(fg_glink_reasm_feed(0, 1u, single, sizeof(single), 0u, &out, &out_len) == 1);
    assert(out == single && out_len == sizeof(single));

    /* 3-chunk 8192-byte packet on intent 3 interleaved with 2-chunk packet on intent 2 */
    static uint8_t big[8192];
    for (unsigned i = 0; i < sizeof(big); ++i) big[i] = (uint8_t)((i * 7u + 3u) & 0xffu);
    static uint8_t small_p[1000];
    for (unsigned i = 0; i < sizeof(small_p); ++i) small_p[i] = (uint8_t)(0xa5u ^ (i & 0xffu));

    assert(fg_glink_reasm_feed(0, 3u, big, 4000u, 4192u, &out, &out_len) == 0);
    assert(fg_glink_reasm_feed(0, 2u, small_p, 600u, 400u, &out, &out_len) == 0);
    assert(fg_glink_reasm_feed(1, 3u, big + 4000u, 3000u, 1192u, &out, &out_len) == 0);
    assert(fg_glink_reasm_feed(1, 2u, small_p + 600u, 400u, 0u, &out, &out_len) == 1);
    assert(out_len == sizeof(small_p));
    assert(memcmp(out, small_p, sizeof(small_p)) == 0);
    assert(fg_glink_reasm_feed(1, 3u, big + 7000u, 1192u, 0u, &out, &out_len) == 1);
    assert(out_len == sizeof(big));
    assert(memcmp(out, big, sizeof(big)) == 0);

    unsigned after_svc = 0, after_del = 0, after_cont = 0;
    fg_qrtr_stats(&after_svc, &after_del, &after_cont);
    assert(after_cont == before_cont + 3u);

    /* Error cases: orphan CONT, invalid intent ID, overflow > 8192, mismatched left */
    assert(fg_glink_reasm_feed(1, 4u, single, 16u, 0u, &out, &out_len) == -1);
    assert(fg_glink_reasm_feed(0, 0u, single, 16u, 0u, &out, &out_len) == -1);
    assert(fg_glink_reasm_feed(0, 9u, single, 16u, 0u, &out, &out_len) == -1);
    assert(fg_glink_reasm_feed(0, 5u, big, 8000u, 193u, &out, &out_len) == -1);
    assert(fg_glink_reasm_feed(0, 5u, single, 16u, 16u, &out, &out_len) == 0);
    assert(fg_glink_reasm_feed(1, 5u, single + 16u, 8u, 12u, &out, &out_len) == -1);
    fg_glink_reasm_reset();
    assert(fg_glink_reasm_feed(1, 5u, single, 16u, 0u, &out, &out_len) == -1);
}

/* ---- 2. QRTR Registry & Widened Ephemeral Routing ---- */
static unsigned ipa_rx_calls, ipa_last_node, ipa_last_port, ipa_last_bytes;
static uint8_t ipa_last_buf[64];
static void ipa_rx_cb(unsigned src_node, unsigned src_port, const uint8_t *data, unsigned bytes)
{
    ++ipa_rx_calls;
    ipa_last_node = src_node;
    ipa_last_port = src_port;
    ipa_last_bytes = bytes;
    if (bytes <= sizeof(ipa_last_buf)) memcpy(ipa_last_buf, data, bytes);
}

static unsigned wda_rx_calls;
static void wda_rx_cb(unsigned src_node, unsigned src_port, const uint8_t *data, unsigned bytes)
{
    (void)src_node;
    (void)src_port;
    (void)data;
    (void)bytes;
    ++wda_rx_calls;
}

static void test_qrtr_registry_and_routing(void)
{
    uint8_t frame[128];
    unsigned n, p, inst;

    assert(!fg_qrtr_register_client(0x6fffu, ipa_rx_cb));
    assert(!fg_qrtr_register_client(0x8000u, ipa_rx_cb));
    assert(fg_qrtr_register_client(QMI_CLIENT_WDA, wda_rx_cb));
    assert(fg_qrtr_register_client(QMI_CLIENT_IPA, ipa_rx_cb));

    /* Advertise QMI_SVC_WDA (0x1a), QMI_SVC_IPA (0x31), QMI_SVC_DFS / legacy 0x30 */
    unsigned flen = build_qrtr_ctrl_server(frame, 4u, QMI_SVC_WDA, 0x10u, 3u, 0x41u);
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    flen = build_qrtr_ctrl_server(frame, 4u, QMI_SVC_IPA, 0x20u, 3u, 0x42u);
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    flen = build_qrtr_ctrl_server(frame, 4u, QMI_SVC_DFS, 0x01u, 3u, 0x43u);
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);

    assert(fg_qrtr_service_lookup(QMI_SVC_WDA, &n, &p, &inst) && n == 3u && p == 0x41u && inst == 0x10u);
    assert(fg_qrtr_service_lookup(QMI_SVC_IPA, &n, &p, &inst) && n == 3u && p == 0x42u && inst == 0x20u);
    assert(fg_qrtr_service_lookup(QMI_SVC_DFS, &n, &p, &inst) && n == 3u && p == 0x43u && inst == 0x01u);

    /* Inbound DATA frames to QMI_CLIENT_IPA (0x700a) and QMI_CLIENT_WDA (0x7009) */
    const uint8_t ipa_msg[12] = {0x02, 0x01, 0x00, 0x20, 0x00, 0x05, 0x00, 0x02, 0x04, 0x00, 0x00, 0x00};
    flen = build_qrtr_v3(frame, 1u, 3u, 0x42u, 1u, QMI_CLIENT_IPA, ipa_msg, sizeof(ipa_msg));
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    assert(ipa_rx_calls == 1u && ipa_last_node == 3u && ipa_last_port == 0x42u && ipa_last_bytes == 12u);

    flen = build_qrtr_v3(frame, 1u, 3u, 0x41u, 1u, QMI_CLIENT_WDA, ipa_msg, sizeof(ipa_msg));
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    assert(wda_rx_calls == 1u);

    /* QRTR_DEL_SERVER removes 0x30 while preserving 0x31 */
    unsigned s_seen = 0, d_seen = 0, c_seen = 0;
    fg_qrtr_stats(&s_seen, &d_seen, &c_seen);
    flen = build_qrtr_ctrl_server(frame, 5u, QMI_SVC_DFS, 0x01u, 3u, 0x43u);
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    assert(!fg_qrtr_service_lookup(QMI_SVC_DFS, &n, &p, &inst));
    assert(fg_qrtr_service_lookup(QMI_SVC_IPA, &n, &p, &inst) && p == 0x42u);
    unsigned s2 = 0, d2 = 0;
    fg_qrtr_stats(&s2, &d2, 0);
    assert(d2 == d_seen + 1u);

    /* Confirm_rx=1 bit in QRTR v3 header increments resume_rx counter cleanly. */
    unsigned res0 = 0, res1 = 0;
    fg_qrtr_debug_stats(0, 0, 0, 0, 0, &res0);
    flen = build_qrtr_v3(frame, 1u, 3u, 0x42u, 1u, QMI_CLIENT_IPA, ipa_msg, sizeof(ipa_msg));
    frame[2] |= 0x01u; /* bit 16 confirm_rx */
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    fg_qrtr_debug_stats(0, 0, 0, 0, 0, &res1);
    assert(res1 == res0 + 1u && ipa_rx_calls == 2u);

    /* Registry holds >= 39 concurrent services without dropping #33..#39 (e.g. LOC/WLFW). */
    for (unsigned k = 0; k < 36u; ++k) {
        flen = build_qrtr_ctrl_server(frame, 4u, 0x1000u + k, 1u, 0u, 0x100u + k);
        fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    }
    flen = build_qrtr_ctrl_server(frame, 4u, QMI_SVC_LOC, 1u, 0u, 0x130u);
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    flen = build_qrtr_ctrl_server(frame, 4u, 0x45u, 1u, 0u, 0x131u);
    fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    assert(fg_qrtr_service_lookup(QMI_SVC_LOC, &n, &p, &inst) && p == 0x130u);
    assert(fg_qrtr_service_lookup(0x45u, &n, &p, &inst) && p == 0x131u);
    assert(fg_qrtr_service_lookup(QMI_SVC_IPA, &n, &p, &inst) && p == 0x42u);
    for (unsigned k = 0; k < 36u; ++k) {
        flen = build_qrtr_ctrl_server(frame, 5u, 0x1000u + k, 1u, 0u, 0x100u + k);
        fg_qrtr_dispatch_test_frame(frame, flen, test_logger);
    }
}

/* ---- 3. TFTP /readwrite RAM Store & MEMSHARE Non-1 Reject/Log ---- */
static unsigned build_tftp_req(uint8_t *buf, uint16_t opcode, const char *path,
                               const char *blksize_str, const char *tsize_str)
{
    buf[0] = 0;
    buf[1] = (uint8_t)opcode;
    unsigned off = 2u;
    size_t plen = strlen(path);
    memcpy(buf + off, path, plen + 1u);
    off += (unsigned)(plen + 1u);
    memcpy(buf + off, "octet", 6u);
    off += 6u;
    if (blksize_str) {
        memcpy(buf + off, "blksize", 8u);
        off += 8u;
        size_t blen = strlen(blksize_str);
        memcpy(buf + off, blksize_str, blen + 1u);
        off += (unsigned)(blen + 1u);
    }
    if (tsize_str) {
        memcpy(buf + off, "tsize", 6u);
        off += 6u;
        size_t tlen = strlen(tsize_str);
        memcpy(buf + off, tsize_str, tlen + 1u);
        off += (unsigned)(tlen + 1u);
    }
    return off;
}

static void tftp_write_ram_file(unsigned client_port, const char *path, const uint8_t *data,
                                unsigned len, unsigned blksize)
{
    uint8_t req[256], resp[8192];
    char bstr[16], tstr[16];
    snprintf(bstr, sizeof(bstr), "%u", blksize);
    snprintf(tstr, sizeof(tstr), "%u", len);
    unsigned rlen = build_tftp_req(req, 2u, path, bstr, tstr);
    unsigned origin = 0;
    unsigned out_len = tftp_handle(4096u, client_port, req, rlen, resp, &origin, test_logger);
    assert(origin == 4097u && out_len >= 4u && resp[0] == 0 && resp[1] == 6u); /* OACK */

    uint8_t pkt[8192];
    unsigned off = 0, block = 1u;
    for (;;) {
        unsigned chunk = len - off;
        if (chunk > blksize) chunk = blksize;
        pkt[0] = 0;
        pkt[1] = 3u;
        pkt[2] = (uint8_t)(block >> 8);
        pkt[3] = (uint8_t)(block & 0xffu);
        if (chunk) memcpy(pkt + 4, data + off, chunk);
        out_len = tftp_handle(4097u, client_port, pkt, 4u + chunk, resp, &origin, test_logger);
        assert(out_len == 4u && resp[0] == 0 && resp[1] == 4u);
        assert(((unsigned)resp[2] << 8 | resp[3]) == block);
        off += chunk;
        ++block;
        if (chunk < blksize) break; /* includes 0-byte terminator when exact multiple */
    }
    assert(off == len);
}

static unsigned tftp_read_ram_file(unsigned client_port, const char *path, uint8_t *out, unsigned cap,
                                   unsigned blksize)
{
    uint8_t req[256], resp[8192], ack[4];
    char bstr[16];
    snprintf(bstr, sizeof(bstr), "%u", blksize);
    unsigned rlen = build_tftp_req(req, 1u, path, bstr, "0");
    unsigned origin = 0, dest = 0;
    unsigned out_len = tftp_handle(4096u, client_port, req, rlen, resp, &origin, test_logger);
    assert(origin == 4097u && out_len >= 4u && resp[0] == 0 && resp[1] == 6u);

    ack[0] = 0; ack[1] = 4u; ack[2] = 0; ack[3] = 0;
    tftp_read_ack(client_port, ack, test_logger);

    unsigned total = 0;
    for (;;) {
        out_len = tftp_next(resp, &origin, &dest, test_logger);
        assert(out_len >= 4u && resp[0] == 0 && resp[1] == 3u && dest == client_port);
        tftp_data_sent(client_port, resp, out_len);
        unsigned dlen = out_len - 4u;
        assert(total + dlen <= cap);
        if (dlen) memcpy(out + total, resp + 4, dlen);
        total += dlen;
        ack[2] = resp[2]; ack[3] = resp[3];
        tftp_read_ack(client_port, ack, test_logger);
        if (dlen < blksize) break;
    }
    return total;
}

static void test_tftp_ram_and_memshare(void)
{
    rfs_enabled = 1u;
    memshare_enabled = 1u;

    uint8_t dhob[1024]; /* exact 2 * 512 bytes multiple */
    for (unsigned i = 0; i < sizeof(dhob); ++i) dhob[i] = (uint8_t)(i ^ 0x5au);
    uint8_t shob[19] = "SHOB_CAL_BLOB_V123";
    uint8_t mot[128];
    memset(mot, 0x33, sizeof(mot));
    const char *sim_rep = "simlock=unlocked\n";
    const char *fsg_rep = "fsg=ro\n";
    const char *srv_chk = "ok=1\n";

    tftp_write_ram_file(5001u, "/readwrite/dhob.bin", dhob, sizeof(dhob), 512u);
    tftp_write_ram_file(5002u, "/readwrite/shob.bin", shob, sizeof(shob), 512u);
    tftp_write_ram_file(5003u, "readwrite/mot_rfs/cal.dat", mot, sizeof(mot), 512u);
    tftp_write_ram_file(5004u, "/readwrite/simlock_report.txt", (const uint8_t *)sim_rep,
                        (unsigned)strlen(sim_rep), 512u);
    tftp_write_ram_file(5005u, "/readwrite/fsg_report.txt", (const uint8_t *)fsg_rep,
                        (unsigned)strlen(fsg_rep), 512u);
    tftp_write_ram_file(5006u, "/readwrite/server_check.txt", (const uint8_t *)srv_chk,
                        (unsigned)strlen(srv_chk), 512u);

    uint8_t readback[1500];
    unsigned rb_len = tftp_read_ram_file(5010u, "/readwrite/dhob.bin", readback, sizeof(readback), 512u);
    assert(rb_len == sizeof(dhob) && memcmp(readback, dhob, sizeof(dhob)) == 0);

    /* Rewrite growth compaction test: overwrite shob.bin with larger 300-byte blob */
    uint8_t shob_big[300];
    for (unsigned i = 0; i < sizeof(shob_big); ++i) shob_big[i] = (uint8_t)(0xc0u + (i & 0x3fu));
    tftp_write_ram_file(5011u, "/readwrite/shob.bin", shob_big, sizeof(shob_big), 512u);

    const uint8_t *lk_ptr = 0;
    unsigned lk_sz = 0;
    assert(fg_tftp_ram_lookup("/readwrite/shob.bin", &lk_ptr, &lk_sz) && lk_sz == sizeof(shob_big));
    assert(memcmp(lk_ptr, shob_big, sizeof(shob_big)) == 0);
    assert(fg_tftp_ram_lookup("readwrite/mot_rfs/cal.dat", &lk_ptr, &lk_sz) && lk_sz == sizeof(mot));
    assert(memcmp(lk_ptr, mot, sizeof(mot)) == 0);

    unsigned expected_used = (unsigned)(sizeof(dhob) + sizeof(shob_big) + sizeof(mot) +
                                        strlen(sim_rep) + strlen(fsg_rep) + strlen(srv_chk));
    unsigned files = 0, used = 0, writes = 0;
    fg_tftp_ram_stats(&files, &used, &writes);
    assert(files == 6u && writes == 7u && used == expected_used);
    assert(fg_tftp_ram_lookup("/readwrite/dhob.bin", &lk_ptr, &lk_sz) && lk_sz == sizeof(dhob));
    assert(memcmp(lk_ptr, dhob, sizeof(dhob)) == 0);

    /* Rejections: missing /readwrite file (ERROR 1), path traversal, write to RO (ERROR 2), wlanmdsp RO */
    uint8_t req[256], resp[600];
    unsigned origin = 0;
    unsigned rlen = build_tftp_req(req, 1u, "/readwrite/missing.bin", "512", 0);
    unsigned elen = tftp_handle(4096u, 5020u, req, rlen, resp, &origin, test_logger);
    assert(elen >= 4u && resp[1] == 5u && resp[3] == 1u);

    rlen = build_tftp_req(req, 1u, "/readwrite/dhob_miss.bin", "512", 0);
    elen = tftp_handle(4096u, 5025u, req, rlen, resp, &origin, test_logger);
    assert(elen >= 4u && resp[1] == 5u && resp[3] == 1u);
    rlen = build_tftp_req(req, 1u, "/readwrite/shob_miss.bin", "512", 0);
    elen = tftp_handle(4096u, 5026u, req, rlen, resp, &origin, test_logger);
    assert(elen >= 4u && resp[1] == 5u && resp[3] == 1u);
    unsigned rw_diag = fg_tftp_rw_diag_mask();
    assert((rw_diag & (1u << 1)) != 0u && (rw_diag & (1u << 2)) != 0u); /* dhob & shob written */
    assert((rw_diag & (1u << 7)) != 0u && (rw_diag & (1u << 8)) != 0u); /* dhob & shob RRQ miss */
    assert(((rw_diag >> 12) & 0xfu) >= 3u);

    rlen = build_tftp_req(req, 2u, "/readwrite/../readonly/evil.bin", "512", 0);
    elen = tftp_handle(4096u, 5021u, req, rlen, resp, &origin, test_logger);
    assert(elen >= 4u && resp[1] == 5u && resp[3] == 2u);

    rlen = build_tftp_req(req, 2u, "/readonly/firmware/wlanmdsp.mbn", "512", 0);
    elen = tftp_handle(4096u, 5022u, req, rlen, resp, &origin, test_logger);
    assert(elen >= 4u && resp[1] == 5u && resp[3] == 2u);

    /* Pool exhaustion rejection (> 32768 B) returns ERROR 3 cleanly */
    rlen = build_tftp_req(req, 2u, "/readwrite/too_big.bin", "512", "40000");
    elen = tftp_handle(4096u, 5023u, req, rlen, resp, &origin, test_logger);
    assert(elen >= 4u && resp[1] == 5u && resp[3] == 3u);

    /* Read wlanmdsp.mbn succeeds */
    rb_len = tftp_read_ram_file(5024u, "/readonly/firmware/image/wlanmdsp.mbn",
                                readback, sizeof(readback), 512u);
    assert(rb_len > 0 && memcmp(readback, "WLAN_DSP_MOCK", 13u) == 0);

    /* Concurrent TFTP regression (#338 #2): stream wlanmdsp.mbn (blksize=16, 5 blocks)
     * concurrently with two /readwrite/ writes and a /readwrite/ read on different ports. */
    fg_tftp_reset_transfers();
    uint8_t wl_out[128], dh_out[1200];
    uint8_t oack_w[512], ack[4];
    unsigned w_len = build_tftp_req(req, 1u, "/readonly/firmware/image/wlanmdsp.mbn", "16", "0");
    unsigned w_oack = tftp_handle(4096u, 5030u, req, w_len, oack_w, &origin, test_logger);
    assert(origin == 4097u && w_oack >= 4u && oack_w[1] == 6u);
    ack[0] = 0; ack[1] = 4u; ack[2] = 0; ack[3] = 0;
    tftp_read_ack(5030u, ack, test_logger);

    /* Deliver block 1 of wlanmdsp.mbn, leaving 5030 active mid-transfer */
    unsigned dest = 0, out_len = tftp_next(resp, &origin, &dest, test_logger);
    assert(dest == 5030u && out_len == 20u && resp[2] == 0 && resp[3] == 1u);
    tftp_data_sent(5030u, resp, out_len);
    memcpy(wl_out, resp + 4, 16u);
    ack[2] = 0; ack[3] = 1u;
    tftp_read_ack(5030u, ack, test_logger);

    /* Interleave /readwrite/ write WITHOUT tsize AND concurrent read of dhob.bin */
    uint8_t c_wrq[256], c_resp[512];
    unsigned cw_len = build_tftp_req(c_wrq, 2u, "/readwrite/sim_concurrent.txt", "64", 0);
    unsigned co_len = tftp_handle(4096u, 5031u, c_wrq, cw_len, c_resp, &origin, test_logger);
    assert(origin == 4097u && co_len >= 4u && c_resp[1] == 6u);

    unsigned dh_rlen = build_tftp_req(c_wrq, 1u, "/readwrite/dhob.bin", "512", "0");
    co_len = tftp_handle(4096u, 5032u, c_wrq, dh_rlen, c_resp, &origin, test_logger);
    assert(origin == 4097u && co_len >= 4u && c_resp[1] == 6u);
    ack[2] = 0; ack[3] = 0;
    tftp_read_ack(5032u, ack, test_logger);

    /* Finish concurrent write while both 5030 and 5032 reads stay active */
    const char *conc_txt = "concurrent_rw_ok";
    uint8_t pkt_w[64];
    pkt_w[0] = 0; pkt_w[1] = 3u; pkt_w[2] = 0; pkt_w[3] = 1u;
    memcpy(pkt_w + 4, conc_txt, strlen(conc_txt));
    co_len = tftp_handle(4097u, 5031u, pkt_w, (unsigned)(4u + strlen(conc_txt)), c_resp, &origin, test_logger);
    assert(co_len == 4u && c_resp[1] == 4u && c_resp[3] == 1u);

    /* Pump round-robin tftp_next() until BOTH 5030 (wlanmdsp.mbn) and 5032 (dhob.bin) complete */
    unsigned wl_got = 16u, dh_got = 0;
    int wl_done = 0, dh_done = 0;
    for (unsigned step = 0; step < 32u && (!wl_done || !dh_done); ++step) {
        out_len = tftp_next(resp, &origin, &dest, test_logger);
        assert(out_len >= 4u && resp[0] == 0 && resp[1] == 3u);
        tftp_data_sent(dest, resp, out_len);
        unsigned dlen = out_len - 4u;
        ack[2] = resp[2]; ack[3] = resp[3];
        tftp_read_ack(dest, ack, test_logger);
        if (dest == 5030u) {
            memcpy(wl_out + wl_got, resp + 4, dlen);
            wl_got += dlen;
            if (dlen < 16u) wl_done = 1;
        } else {
            assert(dest == 5032u);
            memcpy(dh_out + dh_got, resp + 4, dlen);
            dh_got += dlen;
            if (dlen < 512u) dh_done = 1;
        }
    }
    assert(wl_done && wl_got == 64u && memcmp(wl_out, "WLAN_DSP_MOCK", 13u) == 0);
    assert(dh_done && dh_got == sizeof(dhob) && memcmp(dh_out, dhob, sizeof(dhob)) == 0);
    assert(fg_tftp_ram_lookup("/readwrite/sim_concurrent.txt", &lk_ptr, &lk_sz) &&
           lk_sz == strlen(conc_txt) && memcmp(lk_ptr, conc_txt, lk_sz) == 0);
    unsigned wl_blks = 0, wl_fin = 0, wl_st = 0;
    fg_tftp_wlan_stats(&wl_blks, &wl_fin, &wl_st);
    assert(wl_blks == 5u && wl_fin == 1u && wl_st == 1u);
    unsigned wl_diag = fg_wl_diag_word();
    assert(((wl_diag >> 8) & 0xfffu) == 5u && ((wl_diag >> 20) & 3u) == 3u);

    /* Ensure host dispatch leaves active wlanmdsp transfer alive while /readwrite/ arrives via QRTR */
    uint8_t qrtr_tftp[80];
    memset(qrtr_tftp, 0, sizeof(qrtr_tftp));
    unsigned w2_len = build_tftp_req(c_wrq, 2u, "/readwrite/qrtr_q_check.bin", "512", "4");
    unsigned padded = (w2_len + 3u) & ~3u;
    put_le32(qrtr_tftp, (0u << 24) | (1u << 8) | 3u); /* v3 data */
    put_le32(qrtr_tftp + 4, w2_len);
    put_le32(qrtr_tftp + 8, (5033u << 16) | 0u);
    put_le32(qrtr_tftp + 12, (4096u << 16) | 1u);
    memcpy(qrtr_tftp + 16, c_wrq, w2_len);
    fg_qrtr_dispatch_test_frame(qrtr_tftp, 16u + padded, test_logger);

    /* RMTFS modem_fsg (client id = 4) write vector MUST fail (RO) */
    uint8_t rfs_req[32];
    memset(rfs_req, 0, sizeof(rfs_req));
    rfs_req[0] = 0; put_le16(rfs_req + 1, 1u); put_le16(rfs_req + 3, 4u); /* RFS_IOVEC */
    /* tag 1 (id=4), tag 2 (write=1) */
    uint8_t iovec_req[64];
    memset(iovec_req, 0, sizeof(iovec_req));
    iovec_req[0] = 0; put_le16(iovec_req + 1, 7u); put_le16(iovec_req + 3, 4u);
    put_le16(iovec_req + 5, 29u);
    iovec_req[7] = 1u; put_le16(iovec_req + 8, 4u); put_le32(iovec_req + 10, 4u);
    iovec_req[14] = 2u; put_le16(iovec_req + 15, 1u); iovec_req[17] = 1u;
    iovec_req[18] = 3u; put_le16(iovec_req + 19, 13u); iovec_req[21] = 1u;
    put_le32(iovec_req + 22, 0u); put_le32(iovec_req + 26, 0xc5c01000u); put_le32(iovec_req + 30, 1u);
    uint8_t rfs_resp[32];
    unsigned rfs_out = rfs_handle(iovec_req, 36u, rfs_resp, test_logger);
    assert(rfs_out >= 14u && rfs_resp[10] != 0u);

    /* Non-1 MEMSHARE QUERY (op 0x24) & ALLOC (op 0x22) logged & counted cleanly */
    unsigned non1_before = fg_memshare_non1_count();
    uint8_t ms_req[48];
    memset(ms_req, 0, sizeof(ms_req));
    ms_req[0] = 0;
    put_le16(ms_req + 1, 10u);
    put_le16(ms_req + 3, 0x24u); /* MEMSHARE_QUERY_SIZE */
    put_le16(ms_req + 5, 14u);
    ms_req[7] = 1u; put_le16(ms_req + 8, 4u); put_le32(ms_req + 10, 2u); /* client_id = 2 */
    ms_req[14] = 0x10u; put_le16(ms_req + 15, 4u); put_le32(ms_req + 17, 0u); /* proc_id = 0 */
    uint8_t ms_resp[64];
    unsigned ms_out = memshare_handle(ms_req, 21u, ms_resp, test_logger);
    assert(ms_out >= 14u && ms_resp[12] == 2u);
    assert(fg_memshare_non1_count() == non1_before + 1u);

    memset(ms_req, 0, sizeof(ms_req));
    ms_req[0] = 0;
    put_le16(ms_req + 1, 11u);
    put_le16(ms_req + 3, 0x22u); /* MEMSHARE_ALLOC_GENERIC */
    put_le16(ms_req + 5, 28u);
    ms_req[7]  = 1u; put_le16(ms_req + 8,  4u); put_le32(ms_req + 10, 4096u); /* capacity */
    ms_req[14] = 2u; put_le16(ms_req + 15, 4u); put_le32(ms_req + 17, 1u);    /* client_id = 1 */
    ms_req[21] = 3u; put_le16(ms_req + 22, 4u); put_le32(ms_req + 24, 3u);    /* proc_id = 3 */
    ms_req[28] = 4u; put_le16(ms_req + 29, 4u); put_le32(ms_req + 31, 99u);   /* seq */
    ms_out = memshare_handle(ms_req, 35u, ms_resp, test_logger);
    assert(ms_out >= 14u && ms_resp[12] == 2u);
    assert(fg_memshare_non1_count() == non1_before + 2u);
}

/* ---- 4. Radio Discovery / Event Log Ring Wrap-Around ---- */
static void test_radio_log_ring(void)
{
    for (unsigned i = 0; i < 40u; ++i) {
        mock_time_ms += 10ul;
        fg_radio_log("ring: event", 1000ul + i);
    }
    assert(fg_radio_log_count() == 32u);
    struct FgRadioLogEntry e0, e31;
    assert(fg_radio_log_get(0u, &e0));
    assert(fg_radio_log_get(31u, &e31));
    assert(e31.detail == 1039ul && e0.detail == 1008ul);
    assert(e31.seq == e0.seq + 31u);
    assert(strcmp(e31.event, "ring: event") == 0);
    assert(!fg_radio_log_get(32u, &e0));

    /* Boot placeholder "SFR Init:" stays overwritable by real fatal SMEM 421 string. */
    static const uint8_t sfr_init[] = "SFR Init: wdog or kernel error suspected.";
    static const uint8_t smem_err[] = "ERR_FATAL rf_ctl.c:412\nNV missing";
    char cbuf[128];
    fg_modem_crash_record(sfr_init, sizeof(sfr_init) - 1u);
    assert(fg_modem_crash_copy(cbuf, sizeof(cbuf)) > 0u && strncmp(cbuf, "SFR Init:", 9) == 0);
    fg_modem_crash_record(smem_err, sizeof(smem_err) - 1u);
    unsigned clen = fg_modem_crash_copy(cbuf, sizeof(cbuf));
    assert(clen > 0u && strcmp(cbuf, "ERR_FATAL rf_ctl.c:412.NV missing") == 0);
    fg_modem_crash_record(sfr_init, sizeof(sfr_init) - 1u);
    assert(fg_modem_crash_copy(cbuf, sizeof(cbuf)) > 0u &&
           strcmp(cbuf, "ERR_FATAL rf_ctl.c:412.NV missing") == 0);
    fg_radio_log_pin_crash(cbuf);
    struct FgWlanHandoff *ho = fg_host_handoff_ptr();
    assert(strncmp(ho->last_event, "CRASH: ERR_FATAL rf_ctl.c:412", 29) == 0);
    fg_radio_log("later: event", 77ul);
    assert(strncmp(ho->last_event, "CRASH: ERR_FATAL rf_ctl.c:412", 29) == 0);
    assert(fg_radio_log_get(31u, &e31) && strcmp(e31.event, "later: event") == 0);
    fg_radio_log_pin_crash(0);
}

static void test_smp2p_ipa_clock_handoff(void)
{
    uint32_t tx_words[85];
    uint32_t rx_words[85];
    memset(tx_words, 0, sizeof(tx_words));
    memset(rx_words, 0, sizeof(rx_words));

    fg_smp2p_bind_tx_test(tx_words, sizeof(tx_words));
    assert(tx_words[0] == 0x504d5324u && (tx_words[1] & 255u) == 1u);
    assert(tx_words[3] == ((2u << 16) | 16u));
    assert(tx_words[5] == 0x7473616du && tx_words[6] == 0x6b2d7265u &&
           tx_words[7] == 0x656e7265u && tx_words[8] == 0x6cu);
    assert(tx_words[10] == 0x00617069u && tx_words[11] == 0u && tx_words[14] == 0u);

    fg_smp2p_ipa_set_clock(1);
    assert(tx_words[14] == 0x3u && fg_host_smp2p_kicks == 1u);

    struct FgWlanHandoff st_ho;
    memset(&st_ho, 0, sizeof(st_ho));
    rx_words[0] = 0x504d5324u;
    rx_words[1] = 1u;
    rx_words[2] = 1u << 16;
    rx_words[3] = (2u << 16) | 16u;
    rx_words[5] = 0x76616c73u; /* "slav" */
    rx_words[6] = 0x656b2d65u; /* "e-ke" */
    rx_words[7] = 0x6c656e72u; /* "rnel" */
    rx_words[8] = 0u;
    rx_words[9] = 0x6u;
    rx_words[10] = 0x00617069u; /* "ipa\0" */
    rx_words[14] = 0x1u;        /* ipa-clock-query = 1 */
    fg_smp2p_scan_peer_words(rx_words, sizeof(rx_words), &st_ho);
    assert(st_ho.modem_sampled == 1u && st_ho.modem_state == 0x6u);
    assert(fg_smp2p_ipa_rx_state() == 0x1u);
    assert(fg_host_smp2p_kicks == 2u && tx_words[14] == 0x3u);

    /* Unchanged poll does not emit duplicate kick; clock-query deassert triggers kick. */
    fg_smp2p_scan_peer_words(rx_words, sizeof(rx_words), &st_ho);
    assert(fg_host_smp2p_kicks == 2u);
    rx_words[14] = 0x0u;
    fg_smp2p_scan_peer_words(rx_words, sizeof(rx_words), &st_ho);
    assert(fg_smp2p_ipa_rx_state() == 0x0u && fg_host_smp2p_kicks == 3u && tx_words[14] == 0x3u);

    fg_smp2p_ipa_set_clock(0);
    assert(tx_words[14] == 0x1u && fg_host_smp2p_kicks == 4u);
}

/* ---- 5. QMI TLV Codecs & SIM Decoders ---- */
static void build_qmi_ok_hdr(uint8_t *buf, unsigned *off, uint16_t txn, uint16_t msg_id)
{
    *off = qmi_msg_init(buf, 512u, QMI_CNTL_RESPONSE, txn, msg_id);
    const uint8_t res_ok[4] = {0, 0, 0, 0};
    assert(qmi_tlv_add(buf, off, 512u, 0x02u, res_ok, 4u));
}

static void test_qmi_codecs_and_sim_decoders(void)
{
    uint8_t buf[512];
    unsigned off = 0;
    uint16_t err = 0;

    /* DMS GET_IDS */
    build_qmi_ok_hdr(buf, &off, 1u, QMI_DMS_GET_IDS);
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x11u, "354999110011223", 15u));
    unsigned total = qmi_msg_finish(buf, off);
    struct QmiDmsIds ids;
    assert(qmi_dms_parse_get_ids(buf, total, &ids, &err));
    assert(ids.has_imei && strcmp(ids.imei, "354999110011223") == 0);

    /* UIM ICCID + IMSI + MCC/MNC decoders */
    const uint8_t raw_iccid[10] = {0x98u, 0x10u, 0x62u, 0x00u, 0x12u, 0x34u, 0x56u, 0x78u, 0x90u, 0xf1u};
    char iccid[24], imsi[16], mcc[4], mnc[4];
    uint8_t mnc_len = 0;
    assert(qmi_uim_decode_iccid(raw_iccid, sizeof(raw_iccid), iccid, sizeof(iccid)) == 19);
    assert(strcmp(iccid, "8901260021436587091") == 0);

    /* IMSI: 310260123456789 (15 digits: len=8, b1=0x39 -> odd+digit0 '3', then 1,0 2,6 0,1 2,3 4,5 6,7 8,9) */
    const uint8_t raw_imsi[9] = {0x08u, 0x39u, 0x01u, 0x62u, 0x10u, 0x32u, 0x54u, 0x76u, 0x98u};
    assert(qmi_uim_decode_imsi(raw_imsi, sizeof(raw_imsi), imsi, sizeof(imsi)) == 15);
    assert(strcmp(imsi, "310260123456789") == 0);
    assert(qmi_uim_extract_mcc_mnc(imsi, 3u, mcc, mnc, &mnc_len));
    assert(mnc_len == 3u && strcmp(mcc, "310") == 0 && strcmp(mnc, "260") == 0);
    assert(qmi_uim_extract_mcc_mnc("310260123456789", 2u, mcc, mnc, &mnc_len));
    assert(mnc_len == 2u && strcmp(mnc, "26") == 0);

    /* UIM multi-app GET_CARD_STATUS (app[0]=ISIM detected, app[1]=USIM ready, perso=2) */
    build_qmi_ok_hdr(buf, &off, 11u, QMI_UIM_GET_CARD_STATUS);
    uint8_t multi_cs[] = {
        0xffu, 0xffu, 0xffu, 0xffu, 0xffu, 0xffu, 0xffu, 0xffu,
        1u, /* num_slots */
        1u, 0u, 0u, 0u, 0u, 2u, /* present, error=0, num_apps=2 */
        5u, 1u, 2u, 0u, 3u, 0u, 2u, 0xa0u, 0x01u, 0u, 3u, 3u, 10u, 0u, 0u, 0u, /* ISIM DETECTED */
        2u, 7u, 2u, 0u, 3u, 0u, 2u, 0xa0u, 0x02u, 0u, 3u, 3u, 10u, 0u, 0u, 0u  /* USIM READY */
    };
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x10u, multi_cs, sizeof(multi_cs)));
    total = qmi_msg_finish(buf, off);
    struct QmiUimCardInfo cinfo;
    assert(qmi_uim_parse_get_card_status(buf, total, &cinfo, &err));
    assert(cinfo.app_type == 2u && cinfo.app_state == 7u && cinfo.perso_state == 2u);
    assert(cinfo.aid_len == 2u && cinfo.aid[1] == 0x02u);

    /* Exact index_gw_pri = (slot=0<<8) | app=1 and swapped fallback (0x0100 on single slot) */
    multi_cs[0] = 0x01u; multi_cs[1] = 0x00u; /* le16 = 0x0001 -> slot 0, app 1 */
    build_qmi_ok_hdr(buf, &off, 12u, QMI_UIM_GET_CARD_STATUS);
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x10u, multi_cs, sizeof(multi_cs)));
    total = qmi_msg_finish(buf, off);
    assert(qmi_uim_parse_get_card_status(buf, total, &cinfo, &err));
    assert(cinfo.app_type == 2u && cinfo.app_state == 7u);

    multi_cs[0] = 0x00u; multi_cs[1] = 0x01u; /* swapped le16 = 0x0100 */
    build_qmi_ok_hdr(buf, &off, 13u, QMI_UIM_GET_CARD_STATUS);
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x10u, multi_cs, sizeof(multi_cs)));
    total = qmi_msg_finish(buf, off);
    assert(qmi_uim_parse_get_card_status(buf, total, &cinfo, &err));
    assert(cinfo.app_type == 2u && cinfo.app_state == 7u);

    /* PDC builders encode u32 config_type cleanly with libqmi wire message IDs */
    const uint8_t sample_cfg_id[4] = {0x11, 0x22, 0x33, 0x44};
    unsigned pdc_len = qmi_pdc_build_ind_register(buf, sizeof(buf), 8u, 1u);
    assert(pdc_len == 7u + 4u && buf[3] == 0x20u && buf[7] == 0x10u && buf[10] == 1u);
    pdc_len = qmi_pdc_build_get_selected_config(buf, sizeof(buf), 1u, QMI_PDC_CONFIG_SOFTWARE, 9u);
    assert(pdc_len == 7u + 7u + 7u && buf[3] == 0x22u && buf[7] == 0x01u && buf[8] == 4u && buf[14] == 0x10u);
    pdc_len = qmi_pdc_build_list_configs(buf, sizeof(buf), 2u, QMI_PDC_CONFIG_SOFTWARE, 10u);
    assert(pdc_len == 7u + 7u + 7u && buf[3] == 0x24u && buf[7] == 0x10u && buf[14] == 0x11u && buf[15] == 4u);
    pdc_len = qmi_pdc_build_get_config_info(buf, sizeof(buf), 3u, QMI_PDC_CONFIG_SOFTWARE, sample_cfg_id, 4u, 11u);
    assert(pdc_len == 7u + 3u + 9u + 7u && buf[3] == 0x28u && buf[7] == 0x01u && buf[8] == 9u && buf[10] == 1u);

    /* SM6225 real PDC wire layout: 0x10=active_id (GET_SELECTED), 0x11=more / 0x12=u32 configs (LIST_CONFIGS) */
    off = qmi_msg_init(buf, sizeof(buf), QMI_CNTL_INDICATION, 12u, QMI_PDC_GET_SELECTED_CONFIG);
    const uint8_t real_act[6] = {0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6};
    assert(qmi_tlv_add_u16(buf, &off, sizeof(buf), 0x01u, 0u));
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x10u, real_act, sizeof(real_act)));
    total = qmi_msg_finish(buf, off);
    struct QmiPdcSelectedResult psel;
    assert(qmi_pdc_parse_get_selected_config_ind(buf, total, &psel));
    assert(psel.ind_error == 0u && psel.active_len == sizeof(real_act) && memcmp(psel.active_id, real_act, sizeof(real_act)) == 0);

    off = qmi_msg_init(buf, sizeof(buf), QMI_CNTL_INDICATION, 13u, QMI_PDC_LIST_CONFIGS);
    uint8_t real_list[1u + 2u * (4u + 1u + 4u)];
    memset(real_list, 0, sizeof(real_list));
    real_list[0] = 2u;
    real_list[1] = QMI_PDC_CONFIG_SOFTWARE; real_list[5] = 4u;
    memcpy(real_list + 6, sample_cfg_id, 4u);
    real_list[10] = QMI_PDC_CONFIG_SOFTWARE; real_list[14] = 4u;
    real_list[15] = 0x55; real_list[16] = 0x66; real_list[17] = 0x77; real_list[18] = 0x88;
    assert(qmi_tlv_add_u16(buf, &off, sizeof(buf), 0x01u, 0u));
    assert(qmi_tlv_add_u8(buf, &off, sizeof(buf), 0x11u, 1u)); /* more_indications */
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, real_list, sizeof(real_list)));
    total = qmi_msg_finish(buf, off);
    struct QmiPdcListResult plist;
    assert(qmi_pdc_parse_list_configs_ind(buf, total, &plist));
    assert(plist.ind_error == 0u && plist.more_indications == 1u && plist.count == 2u);
    assert(plist.items[0].config_type == QMI_PDC_CONFIG_SOFTWARE && plist.items[0].id_len == 4u &&
           memcmp(plist.items[0].id, sample_cfg_id, 4u) == 0);
    assert(plist.items[1].id[0] == 0x55u && plist.items[1].id[3] == 0x88u);

    /* NAS Serving System + Signal Info */
    build_qmi_ok_hdr(buf, &off, 2u, QMI_NAS_GET_SERVING_SYSTEM);
    const uint8_t srv[6] = {1u, 1u, 1u, 0u, 1u, QMI_NAS_RADIO_IF_LTE};
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, srv, sizeof(srv)));
    assert(qmi_tlv_add_u8(buf, &off, sizeof(buf), 0x10u, 1u)); /* T-Mobile home=1 */
    uint8_t plmn[13];
    put_le16(plmn + 0, 310u);
    put_le16(plmn + 2, 260u);
    plmn[4] = 8u;
    memcpy(plmn + 5, "T-Mobile", 8u);
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, plmn, 13u));
    assert(qmi_tlv_add_u8(buf, &off, sizeof(buf), 0x26u, 1u)); /* 3-digit MNC */
    total = qmi_msg_finish(buf, off);
    struct QmiNasServingInfo ns;
    assert(qmi_nas_parse_serving_system(buf, total, &ns, &err));
    assert(ns.reg_state == 1u && ns.ps_attached == 1u && ns.roaming == 0u);
    assert(ns.mcc == 310u && ns.mnc == 260u && strcmp(ns.desc, "T-Mobile") == 0);
    assert(ns.mnc_pcs_digit == 1u);

    /* GSM 7-bit packed NITZ PLMN strings (including live T-Mobile "d4 56 f3 2d 4e b3 cb" -> "?V?-N??" bug). */
    {
        static const uint8_t gsm7_tmo[] = {0xd4u, 0x56u, 0xf3u, 0x2du, 0x4eu, 0xb3u, 0xcbu};
        uint8_t plmn7[5u + sizeof(gsm7_tmo)];
        build_qmi_ok_hdr(buf, &off, 21u, QMI_NAS_GET_SERVING_SYSTEM);
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, srv, sizeof(srv)));
        put_le16(plmn7 + 0, 310u);
        put_le16(plmn7 + 2, 260u);
        plmn7[4] = (uint8_t)sizeof(gsm7_tmo);
        memcpy(plmn7 + 5, gsm7_tmo, sizeof(gsm7_tmo));
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, plmn7, sizeof(plmn7)));
        total = qmi_msg_finish(buf, off);
        assert(qmi_nas_parse_serving_system(buf, total, &ns, &err));
        assert(strcmp(ns.desc, "T-Mobile") == 0);

        /* 7-char GSM7 with 7 zero spare bits ("Verizon") must not append trailing '@'. */
        static const uint8_t gsm7_vzw[] = {0xd6u, 0xb2u, 0x3cu, 0xadu, 0x7fu, 0xbbu, 0x01u};
        uint8_t plmn_vzw[5u + sizeof(gsm7_vzw)];
        build_qmi_ok_hdr(buf, &off, 23u, QMI_NAS_GET_SERVING_SYSTEM);
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, srv, sizeof(srv)));
        put_le16(plmn_vzw + 0, 311u);
        put_le16(plmn_vzw + 2, 480u);
        plmn_vzw[4] = (uint8_t)sizeof(gsm7_vzw);
        memcpy(plmn_vzw + 5, gsm7_vzw, sizeof(gsm7_vzw));
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, plmn_vzw, sizeof(plmn_vzw)));
        total = qmi_msg_finish(buf, off);
        assert(qmi_nas_parse_serving_system(buf, total, &ns, &err));
        assert(strcmp(ns.desc, "Verizon") == 0);

        /* 4-char GSM7 ("AT&T") and UCS-2BE ("T-Mobile") encodings. */
        static const uint8_t gsm7_att[] = {0x41u, 0xaau, 0x89u, 0x0au};
        uint8_t plmn_att[5u + sizeof(gsm7_att)];
        build_qmi_ok_hdr(buf, &off, 24u, QMI_NAS_GET_SERVING_SYSTEM);
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, srv, sizeof(srv)));
        put_le16(plmn_att + 0, 310u);
        put_le16(plmn_att + 2, 410u);
        plmn_att[4] = (uint8_t)sizeof(gsm7_att);
        memcpy(plmn_att + 5, gsm7_att, sizeof(gsm7_att));
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, plmn_att, sizeof(plmn_att)));
        total = qmi_msg_finish(buf, off);
        assert(qmi_nas_parse_serving_system(buf, total, &ns, &err));
        assert(strcmp(ns.desc, "AT&T") == 0);

        static const uint8_t ucs2_tmo[] = {
            0x00, 'T', 0x00, '-', 0x00, 'M', 0x00, 'o',
            0x00, 'b', 0x00, 'i', 0x00, 'l', 0x00, 'e'
        };
        uint8_t plmn_ucs[5u + sizeof(ucs2_tmo)];
        build_qmi_ok_hdr(buf, &off, 25u, QMI_NAS_GET_SERVING_SYSTEM);
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, srv, sizeof(srv)));
        put_le16(plmn_ucs + 0, 310u);
        put_le16(plmn_ucs + 2, 260u);
        plmn_ucs[4] = (uint8_t)sizeof(ucs2_tmo);
        memcpy(plmn_ucs + 5, ucs2_tmo, sizeof(ucs2_tmo));
        assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, plmn_ucs, sizeof(plmn_ucs)));
        total = qmi_msg_finish(buf, off);
        assert(qmi_nas_parse_serving_system(buf, total, &ns, &err));
        assert(strcmp(ns.desc, "T-Mobile") == 0);
    }

    /* QMI NAS DETACHED (cs=2, ps=2) MUST NOT look attached! (#304 Bug A) */
    build_qmi_ok_hdr(buf, &off, 22u, QMI_NAS_GET_SERVING_SYSTEM);
    const uint8_t srv_det[6] = {0u, 2u, 2u, 0u, 0u, 0u};
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, srv_det, sizeof(srv_det)));
    total = qmi_msg_finish(buf, off);
    assert(qmi_nas_parse_serving_system(buf, total, &ns, &err));
    assert(ns.reg_state == 0u && ns.cs_attached == 0u && ns.ps_attached == 0u);

    build_qmi_ok_hdr(buf, &off, 3u, QMI_NAS_GET_SIGNAL_INFO);
    uint8_t lte_sig[6] = {(uint8_t)(int8_t)-71, (uint8_t)(int8_t)-9, 0, 0, 0, 0};
    put_le16(lte_sig + 2, (uint16_t)(int16_t)-96);
    put_le16(lte_sig + 4, (uint16_t)(int16_t)145);
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x14u, lte_sig, sizeof(lte_sig)));
    total = qmi_msg_finish(buf, off);
    struct QmiNasSignalInfo sig;
    assert(qmi_nas_parse_signal_info(buf, total, &sig, &err));
    assert(sig.has_lte && sig.lte_rssi == -71 && sig.lte_rsrq == -9 &&
           sig.lte_rsrp == -96 && sig.lte_snr == 145);

    /* WDS Current Settings (IPv4 + IPv6 + DNS + MTU + Operator Reserved PCO NAT64) */
    build_qmi_ok_hdr(buf, &off, 4u, QMI_WDS_GET_CURRENT_SETTINGS);
    assert(qmi_tlv_add_u32(buf, &off, sizeof(buf), 0x1Eu, 0x0a2b0c01u));
    assert(qmi_tlv_add_u32(buf, &off, sizeof(buf), 0x20u, 0x0a2b0c02u));
    assert(qmi_tlv_add_u32(buf, &off, sizeof(buf), 0x15u, 0x08080808u));
    assert(qmi_tlv_add_u32(buf, &off, sizeof(buf), 0x29u, 1420u));
    uint8_t v6a[17] = {0x26, 0x07, 0xfb, 0x90, 0x11, 0x22, 0x33, 0x44, 0, 0, 0, 0, 0, 0, 0, 1, 64};
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x25u, v6a, sizeof(v6a)));
    uint8_t pco[19] = {0x03, 0x10, 0x02, 0x60, 0x00, 12u, 0u,
                       0x26, 0x07, 0x77, 0x00, 0, 0, 0, 0, 0, 0, 0, 0};
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x2Fu, pco, sizeof(pco)));
    total = qmi_msg_finish(buf, off);
    struct QmiWdsSettings cfg;
    assert(qmi_wds_parse_current_settings(buf, total, &cfg, &err));
    assert(cfg.has_ipv4_addr && cfg.ipv4_addr == 0x0a2b0c01u && cfg.ipv4_gw == 0x0a2b0c02u);
    assert(cfg.has_ipv6_addr && cfg.ipv6_prefix_len == 64u && cfg.ipv6_addr[15] == 1u);
    assert(cfg.has_mtu && cfg.mtu == 1420u);
    assert(cfg.has_pco_nat64 && cfg.pco_nat64_prefix[1] == 0x07u && cfg.pco_nat64_prefix[2] == 0x77u);
}

/* ---- 6. End-to-End QMI FSM & Fake Modem Responder ---- */
static struct {
    uint8_t dms_mode;
    uint8_t dms_reject_direct_online;
    uint8_t sim_absent;
    uint8_t sim_error_card;
    uint8_t sim_pin_locked;
    uint8_t use_mint_imsi;
    uint8_t pdc_reject_selected;
    uint8_t pdc_require_u8;
    uint8_t pdc_strict_v01;
    uint8_t pdc_sm6225_layout;
    uint8_t dms_reject_lpm_with_3c;
    uint8_t dms_online_fail_0x34_once;
    uint8_t sim_detected_only;
    uint8_t dms_always_offline;
    uint8_t nas_lte_pref_set;
    uint8_t reject_v4_start;
    uint8_t reject_v6_start;
    uint32_t next_handle;
    unsigned dms_set_online_tx;
    unsigned dms_set_lpm_tx;
    unsigned pdc_list_multi_tx;
    unsigned nas_set_pref_tx;
    unsigned wds_bind_tx;
    unsigned wds_start_tx;
    unsigned wds_stop_tx;
    unsigned wds_start_v4_tx;
    unsigned wds_start_v6_tx;
    unsigned wds_omit_mtu;
    unsigned wds_mtu_override;
    uint8_t nas_rf_band_err;
    uint8_t wds_chan_rate_err;
    uint8_t fam_by_port[0x8000];
} fake_modem;

static int fake_qmi_lookup(unsigned service, unsigned *out_node, unsigned *out_port,
                           unsigned *out_instance)
{
    (void)service; (void)out_node; (void)out_port; (void)out_instance;
    return 0;
}

static int fake_qmi_send(unsigned src_port, unsigned dst_node, unsigned dst_port,
                         const uint8_t *data, unsigned bytes)
{
    uint8_t cntl = 0;
    uint16_t txn = 0, msg_id = 0, tlen = 0;
    assert(qmi_msg_parse_header(data, bytes, &cntl, &txn, &msg_id, &tlen));
    assert(cntl == QMI_CNTL_REQUEST);

    uint8_t rsp[512], ind[512];
    unsigned off = 0, rlen = 0;

    if (dst_port == 0x2002u) { /* DMS */
        if (msg_id == QMI_DMS_GET_IDS) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x11u, "354999110011223", 15u));
        } else if (msg_id == QMI_DMS_GET_OPERATING_MODE) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            assert(qmi_tlv_add_u8(rsp, &off, sizeof(rsp), 0x01u, fake_modem.dms_mode));
        } else if (msg_id == QMI_DMS_SET_OPERATING_MODE) {
            uint8_t target = 0u;
            unsigned toff = 7u;
            uint8_t tag;
            uint16_t vlen;
            const uint8_t *val;
            while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                if (tag == 0x01u && vlen >= 1u) target = val[0];
            }
            if (target == 1u) ++fake_modem.dms_set_lpm_tx;
            if (target == 1u && fake_modem.dms_reject_lpm_with_3c) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 0x3cu, 0u}; /* InvalidTransition */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
            } else if (target == 0u && fake_modem.dms_online_fail_0x34_once) {
                fake_modem.dms_online_fail_0x34_once = 0u;
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 0x34u, 0u}; /* DeviceNotReady */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
            } else if (target == 0u && fake_modem.dms_mode == 3u && fake_modem.dms_reject_direct_online) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 60u, 0u}; /* InvalidTransition */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
            } else if (fake_modem.dms_always_offline) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 0x1au, 0u}; /* DeviceNotReady */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
            } else {
                if (target == 0u) ++fake_modem.dms_set_online_tx;
                fake_modem.dms_mode = target;
                build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            }
        } else if (msg_id == QMI_DMS_GET_DEVICE_CAP) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            uint8_t cap_tlv[12] = {0};
            put_le32(cap_tlv + 0, 50000000u);
            put_le32(cap_tlv + 4, 150000000u);
            cap_tlv[8] = 3u;
            cap_tlv[9] = 2u;
            cap_tlv[10] = 1u;
            cap_tlv[11] = 8u;
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x01u, cap_tlv, sizeof(cap_tlv)));
        } else if (msg_id == QMI_DMS_GET_ACTIVATION_STATE) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            assert(qmi_tlv_add_u16(rsp, &off, sizeof(rsp), 0x01u, 1u));
        } else if (msg_id == QMI_DMS_GET_BAND_CAPABILITY) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            uint8_t bc[8] = {0}, lte[8] = {0};
            put_le32(bc, 0x0003ffffu);
            put_le32(lte, 0x0000185au);
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x01u, bc, sizeof(bc)));
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x10u, lte, sizeof(lte)));
        } else {
            off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
            const uint8_t res_err[4] = {1u, 0u, 0x5eu, 0u}; /* NotSupported */
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
        }
        rlen = qmi_msg_finish(rsp, off);
        fg_cell_qmi_on_rx(src_port, dst_node, dst_port, rsp, rlen);
    } else if (dst_port == 0x200bu) { /* UIM */
        if (msg_id == QMI_UIM_GET_SLOT_STATUS) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            uint8_t sl[21];
            memset(sl, 0, sizeof(sl));
            sl[0] = 1u; /* num_slots */
            put_le32(sl + 1, fake_modem.sim_absent ? 1u : 2u); /* 1=absent, 2=present */
            put_le32(sl + 5, 1u); /* slot_status = active */
            sl[9] = 0u; /* logical_slot */
            sl[10] = fake_modem.sim_absent ? 0u : 10u; /* iccid_len */
            const uint8_t icc[10] = {0x98u, 0x10u, 0x62u, 0x00u, 0x12u, 0x34u, 0x56u, 0x78u, 0x90u, 0xf1u};
            if (!fake_modem.sim_absent) memcpy(sl + 11, icc, 10u);
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x10u, sl, fake_modem.sim_absent ? 11u : 21u));
        } else if (msg_id == QMI_UIM_GET_CARD_STATUS) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            uint8_t cs[33] = {
                0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, /* idx_gw_pri=0, idx_1x_pri=ffff, sec=ffff */
                1u,          /* num_slots */
                (uint8_t)(fake_modem.sim_error_card ? 2u : (fake_modem.sim_absent ? 0u : 1u)), 0u, /* card_state */
                0u,          /* upin_retries */
                0u,          /* upuk_retries */
                (uint8_t)(fake_modem.sim_error_card ? 1u : 0u), /* error */
                (uint8_t)((fake_modem.sim_absent || fake_modem.sim_error_card) ? 0u : 1u), /* num_apps */
                2u,          /* app_type = USIM */
                (uint8_t)(fake_modem.sim_pin_locked ? 2u :
                          (fake_modem.sim_detected_only ? 1u : 7u)), /* app_state */
                2u,          /* perso_state = READY */
                0u,          /* perso_feature */
                0u, 0u,      /* perso retries/unblock */
                4u, 0xa0u, 0x00u, 0x00u, 0x87u, /* AID len=4 */
                0u,          /* univ pin */
                (uint8_t)(fake_modem.sim_pin_locked ? 1u : 3u), /* pin1_state */
                3u, 10u,     /* pin1_retries=3, puk1_retries=10 */
                0u, 0u, 0u   /* pin2_state, pin2_retries, puk2_retries */
            };
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x10u, cs,
                               (fake_modem.sim_absent || fake_modem.sim_error_card) ? 15u : sizeof(cs)));
        } else if (msg_id == QMI_UIM_VERIFY_PIN) {
            fake_modem.sim_pin_locked = 0u;
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            const uint8_t ret[2] = {3u, 10u};
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x10u, ret, 2u));
        } else if (msg_id == QMI_UIM_READ_TRANSPARENT) {
            uint16_t fid = 0;
            unsigned toff = 7u;
            uint8_t tag;
            uint16_t vlen;
            const uint8_t *val;
            while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                if (tag == 0x02u && vlen >= 2u) fid = qmi_get_le16(val);
            }
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            if (fid == 0x2FE2u) {
                const uint8_t icc[12] = {10u, 0u, 0x98u, 0x10u, 0x62u, 0x00u, 0x12u, 0x34u, 0x56u, 0x78u, 0x90u, 0xf1u};
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x11u, icc, sizeof(icc)));
            } else if (fid == 0x6F07u) {
                /* 310260... or Mint 310240... (byte3=0x42 for digits 2,4) */
                const uint8_t ims[11] = {
                    9u, 0u, 0x08u, 0x39u, 0x01u,
                    (uint8_t)(fake_modem.use_mint_imsi ? 0x42u : 0x62u),
                    0x10u, 0x32u, 0x54u, 0x76u, 0x98u
                };
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x11u, ims, sizeof(ims)));
            } else if (fid == 0x6FADu) {
                const uint8_t ad[6] = {4u, 0u, 0x00u, 0x00u, 0x00u, 0x03u};
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x11u, ad, sizeof(ad)));
            }
        }
        rlen = qmi_msg_finish(rsp, off);
        fg_cell_qmi_on_rx(src_port, dst_node, dst_port, rsp, rlen);
    } else if (dst_port == 0x2024u) { /* PDC */
        if (fake_modem.pdc_strict_v01) {
            unsigned toff = 7u;
            uint8_t tag;
            uint16_t vlen;
            const uint8_t *val;
            int valid = 0;
            if (msg_id == QMI_PDC_GET_SELECTED_CONFIG) {
                int has_01 = 0, bad = 0;
                while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                    if (tag == 0x01u && vlen == 4u) has_01 = 1;
                    else if (tag == 0x10u && vlen == 4u) {}
                    else bad = 1;
                }
                valid = has_01 && !bad;
            } else if (msg_id == QMI_PDC_LIST_CONFIGS) {
                int has_type = 0, bad = 0;
                while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                    if (tag == 0x10u && vlen == 4u) {}
                    else if (tag == 0x11u && vlen == 4u) has_type = 1;
                    else bad = 1;
                }
                valid = has_type && !bad;
            } else if (msg_id == QMI_PDC_GET_CONFIG_INFO) {
                int has_01 = 0, bad = 0;
                while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                    if (tag == 0x01u && vlen >= 6u) has_01 = 1; /* u32 config_type + u8 len + id */
                    else if (tag == 0x10u && vlen == 4u) {}
                    else bad = 1;
                }
                valid = has_01 && !bad;
            }
            if (!valid) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 1u, 0u}; /* MalformedMsg */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
                rlen = qmi_msg_finish(rsp, off);
                fg_cell_qmi_on_rx(src_port, dst_node, dst_port, rsp, rlen);
                return 1;
            }
        }
        if (fake_modem.pdc_require_u8 &&
            (msg_id == QMI_PDC_GET_SELECTED_CONFIG || msg_id == QMI_PDC_LIST_CONFIGS)) {
            uint16_t ct_len = 0;
            unsigned toff = 7u;
            uint8_t tag;
            uint16_t vlen;
            const uint8_t *val;
            uint8_t want_tag = (msg_id == QMI_PDC_GET_SELECTED_CONFIG) ? 0x01u : 0x11u;
            while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                if (tag == want_tag) ct_len = vlen;
            }
            if (ct_len != 1u) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 1u, 0u}; /* MalformedMsg */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
                rlen = qmi_msg_finish(rsp, off);
                fg_cell_qmi_on_rx(src_port, dst_node, dst_port, rsp, rlen);
                return 1;
            }
        }
        build_qmi_ok_hdr(rsp, &off, txn, msg_id);
        rlen = qmi_msg_finish(rsp, off);
        fg_cell_qmi_on_rx(src_port, dst_node, dst_port, rsp, rlen);

        const uint8_t cfg_id[4] = {0x11, 0x22, 0x33, 0x44};
        const uint8_t hw_cfg_id[4] = {0xaa, 0xbb, 0xcc, 0xdd};
        uint8_t req_cfg_type = QMI_PDC_CONFIG_SOFTWARE;
        {
            unsigned toff = 7u;
            uint8_t tag; uint16_t vlen; const uint8_t *val;
            uint8_t want_tag = (msg_id == QMI_PDC_LIST_CONFIGS) ? 0x11u : 0x01u;
            while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                if (tag == want_tag && vlen >= 1u) req_cfg_type = val[0];
            }
        }
        if (msg_id == QMI_PDC_IND_REGISTER) {
            /* OK */
        } else if (msg_id == QMI_PDC_GET_SELECTED_CONFIG) {
            off = qmi_msg_init(ind, sizeof(ind), QMI_CNTL_INDICATION, txn, msg_id);
            if (fake_modem.pdc_reject_selected) {
                const uint8_t err_not_prov[2] = {0x4au, 0x00u}; /* No selected config */
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x01u, err_not_prov, 2u));
            } else if (req_cfg_type == QMI_PDC_CONFIG_PLATFORM) {
                const uint8_t err_ok[2] = {0, 0};
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x01u, err_ok, 2u));
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x11u, hw_cfg_id, sizeof(hw_cfg_id)));
            } else if (fake_modem.pdc_sm6225_layout) {
                const uint8_t err_ok[2] = {0, 0};
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x01u, err_ok, 2u));
                /* Intentionally leave 0x10/0x11 unselected so LIST + INFO path is exercised. */
            } else {
                const uint8_t err_ok[2] = {0, 0};
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x01u, err_ok, 2u));
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x11u, cfg_id, sizeof(cfg_id)));
            }
            rlen = qmi_msg_finish(ind, off);
            fg_cell_qmi_on_rx(src_port, dst_node, dst_port, ind, rlen);
        } else if (msg_id == QMI_PDC_GET_CONFIG_INFO) {
            uint8_t req_id0 = 0;
            unsigned toff = 7u;
            uint8_t tag; uint16_t vlen; const uint8_t *val;
            while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                if (tag == 0x01u && vlen >= 6u) req_id0 = val[5];
            }
            const char *desc = (fake_modem.pdc_sm6225_layout && req_id0 == 0x22u)
                               ? "ROW-Commercial" : "TMO-USA-Commercial";
            off = qmi_msg_init(ind, sizeof(ind), QMI_CNTL_INDICATION, txn, msg_id);
            const uint8_t err_ok[2] = {0, 0};
            assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x01u, err_ok, 2u));
            assert(qmi_tlv_add_u32(ind, &off, sizeof(ind), 0x11u, 1u));
            assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x12u, desc, (uint16_t)strlen(desc)));
            assert(qmi_tlv_add_u32(ind, &off, sizeof(ind), 0x13u, 65536u));
            rlen = qmi_msg_finish(ind, off);
            fg_cell_qmi_on_rx(src_port, dst_node, dst_port, ind, rlen);
        } else if (msg_id == QMI_PDC_LIST_CONFIGS) {
            off = qmi_msg_init(ind, sizeof(ind), QMI_CNTL_INDICATION, txn, msg_id);
            const uint8_t err_ok[2] = {0, 0};
            assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x01u, err_ok, 2u));
            if (req_cfg_type == QMI_PDC_CONFIG_PLATFORM) {
                uint8_t hlist[1u + 4u + 1u + 4u];
                memset(hlist, 0, sizeof(hlist));
                hlist[0] = 1u;
                hlist[1] = QMI_PDC_CONFIG_PLATFORM;
                hlist[5] = 4u;
                memcpy(hlist + 6, hw_cfg_id, 4u);
                assert(qmi_tlv_add_u8(ind, &off, sizeof(ind), 0x11u, 0u));
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x12u, hlist, sizeof(hlist)));
            } else if (fake_modem.pdc_sm6225_layout) {
                int has_multi = 0;
                unsigned toff = 7u;
                uint8_t tag; uint16_t vlen; const uint8_t *val;
                while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                    if (tag == 0x12u && vlen >= 1u && val[0] == 1u) has_multi = 1;
                }
                if (has_multi) ++fake_modem.pdc_list_multi_tx;
                uint8_t list2[1u + 2u * (4u + 1u + 4u)];
                memset(list2, 0, sizeof(list2));
                list2[0] = 2u;
                list2[1] = QMI_PDC_CONFIG_SOFTWARE; list2[5] = 4u;
                list2[6] = 0x22; list2[7] = 0x22; list2[8] = 0x22; list2[9] = 0x22;
                list2[10] = QMI_PDC_CONFIG_SOFTWARE; list2[14] = 4u;
                memcpy(list2 + 15, cfg_id, 4u);
                if (!has_multi) {
                    /* Simulate single page (1 config, more_indications=1) before TLV 0x12 retry. */
                    list2[0] = 1u;
                    assert(qmi_tlv_add_u8(ind, &off, sizeof(ind), 0x11u, 1u));
                    assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x12u, list2, 1u + 4u + 1u + 4u));
                } else {
                    assert(qmi_tlv_add_u8(ind, &off, sizeof(ind), 0x11u, 0u));
                    assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x12u, list2, sizeof(list2)));
                }
            } else {
                uint8_t list_buf[1 + 6];
                list_buf[0] = 1u;
                list_buf[1] = QMI_PDC_CONFIG_SOFTWARE;
                list_buf[2] = 4u;
                memcpy(list_buf + 3, cfg_id, 4u);
                assert(qmi_tlv_add(ind, &off, sizeof(ind), 0x11u, list_buf, sizeof(list_buf)));
                assert(qmi_tlv_add_u8(ind, &off, sizeof(ind), 0x12u, 0u));
            }
            rlen = qmi_msg_finish(ind, off);
            fg_cell_qmi_on_rx(src_port, dst_node, dst_port, ind, rlen);
        }
    } else if (dst_port == 0x2003u) { /* NAS */
        if (msg_id == QMI_NAS_SET_SYS_SEL_PREF) {
            ++fake_modem.nas_set_pref_tx;
            fake_modem.nas_lte_pref_set = 1u;
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
        } else if (msg_id == QMI_NAS_GET_SERVING_SYSTEM) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            const uint8_t srv_absent[6] = {0u, 2u, 2u, 0u, 0u, 0u}; /* detached (val==2) */
            const uint8_t srv_ok[6] = {1u, 1u, 1u, 0u, 1u, QMI_NAS_RADIO_IF_LTE};
            const uint8_t *srv = fake_modem.sim_absent ? srv_absent : srv_ok;
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x01u, srv, 6u));
            if (!fake_modem.sim_absent) {
                assert(qmi_tlv_add_u8(rsp, &off, sizeof(rsp), 0x10u, 1u));
                uint8_t plmn[13];
                put_le16(plmn + 0, 310u);
                put_le16(plmn + 2, fake_modem.use_mint_imsi ? 240u : 260u);
                plmn[4] = 8u;
                memcpy(plmn + 5, "T-Mobile", 8u);
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x12u, plmn, sizeof(plmn)));
                assert(qmi_tlv_add_u8(rsp, &off, sizeof(rsp), 0x26u, 1u));
            }
        } else if (msg_id == QMI_NAS_GET_SIGNAL_INFO) {
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            uint8_t lte_sig[6] = {(uint8_t)(int8_t)-69, (uint8_t)(int8_t)-8, 0, 0, 0, 0};
            put_le16(lte_sig + 2, (uint16_t)(int16_t)-92);
            put_le16(lte_sig + 4, (uint16_t)(int16_t)160);
            assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x14u, lte_sig, sizeof(lte_sig)));
        } else if (msg_id == QMI_NAS_GET_RF_BAND_INFO) {
            if (fake_modem.nas_rf_band_err) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 0x47u, 0u};
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
            } else {
                build_qmi_ok_hdr(rsp, &off, txn, msg_id);
                uint8_t b01[1 + 5];
                b01[0] = 1u;
                b01[1] = QMI_NAS_RADIO_IF_LTE;
                put_le16(b01 + 2, 161u); /* EUTRAN_66 */
                put_le16(b01 + 4, 1250u); /* truncated 16-bit */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x01u, b01, sizeof(b01)));
                uint8_t b11[1 + 7];
                b11[0] = 1u;
                b11[1] = QMI_NAS_RADIO_IF_LTE;
                put_le16(b11 + 2, 161u); /* EUTRAN_66 */
                put_le32(b11 + 4, 66786u);
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x11u, b11, sizeof(b11)));
                uint8_t b12[1 + 5];
                b12[0] = 1u;
                b12[1] = QMI_NAS_RADIO_IF_LTE;
                put_le32(b12 + 2, 5u); /* 20 MHz */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x12u, b12, sizeof(b12)));
            }
        }
        rlen = off >= 7u ? qmi_msg_finish(rsp, off) : 0u;
        if (rlen) fg_cell_qmi_on_rx(src_port, dst_node, dst_port, rsp, rlen);
    } else if (dst_port == 0x2001u) { /* WDS */
        if (msg_id == QMI_WDS_BIND_MUX_DATA_PORT) {
            ++fake_modem.wds_bind_tx;
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
        } else if (msg_id == QMI_WDS_SET_CLIENT_IP_FAMILY) {
            unsigned toff = 7u;
            uint8_t tag;
            uint16_t vlen;
            const uint8_t *val;
            while (qmi_tlv_next(data, bytes, &toff, &tag, &vlen, &val)) {
                if (tag == 0x01u && vlen == 1u && src_port < 0x8000u)
                    fake_modem.fam_by_port[src_port] = val[0];
            }
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
        } else if (msg_id == QMI_WDS_START_NETWORK_INTERFACE) {
            ++fake_modem.wds_start_tx;
            uint8_t fam = src_port < 0x8000u ? fake_modem.fam_by_port[src_port] : 0u;
            if (fam == 4u) ++fake_modem.wds_start_v4_tx;
            else ++fake_modem.wds_start_v6_tx;

            if ((fam == 4u && fake_modem.reject_v4_start) ||
                (fam == 6u && fake_modem.reject_v6_start)) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 14u, 0u}; /* CallFailed */
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
            } else {
                build_qmi_ok_hdr(rsp, &off, txn, msg_id);
                assert(qmi_tlv_add_u32(rsp, &off, sizeof(rsp), 0x01u, ++fake_modem.next_handle));
            }
        } else if (msg_id == QMI_WDS_GET_CURRENT_SETTINGS) {
            uint8_t fam = src_port < 0x8000u ? fake_modem.fam_by_port[src_port] : 0u;
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
            if (fam == 4u) {
                assert(qmi_tlv_add_u32(rsp, &off, sizeof(rsp), 0x1Eu, 0x0a2b0c01u));
                assert(qmi_tlv_add_u32(rsp, &off, sizeof(rsp), 0x20u, 0x0a2b0c02u));
                assert(qmi_tlv_add_u32(rsp, &off, sizeof(rsp), 0x15u, 0x08080808u));
                if (!fake_modem.wds_omit_mtu) {
                    unsigned mtu = fake_modem.wds_mtu_override ? fake_modem.wds_mtu_override : 1440u;
                    assert(qmi_tlv_add_u32(rsp, &off, sizeof(rsp), 0x29u, mtu));
                }
            } else {
                uint8_t v6a[17] = {0x26, 0x07, 0xfb, 0x90, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 5, 64};
                uint8_t v6d[16] = {0xfd, 0x00, 0x97, 0x6a, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9};
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x25u, v6a, sizeof(v6a)));
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x27u, v6d, sizeof(v6d)));
                if (!fake_modem.wds_omit_mtu) {
                    unsigned mtu = fake_modem.wds_mtu_override ? fake_modem.wds_mtu_override : 1420u;
                    assert(qmi_tlv_add_u32(rsp, &off, sizeof(rsp), 0x29u, mtu));
                }
                uint8_t pco[19] = {0x03, 0x10, 0x02, 0x60, 0x00, 12u, 0u,
                                   0x26, 0x07, 0x77, 0x00, 0, 0, 0, 0, 0, 0, 0, 0};
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x2Fu, pco, sizeof(pco)));
            }
        } else if (msg_id == QMI_WDS_STOP_NETWORK_INTERFACE) {
            ++fake_modem.wds_stop_tx;
            build_qmi_ok_hdr(rsp, &off, txn, msg_id);
        } else if (msg_id == QMI_WDS_GET_CURRENT_CHANNEL_RATE) {
            if (fake_modem.wds_chan_rate_err) {
                off = qmi_msg_init(rsp, sizeof(rsp), QMI_CNTL_RESPONSE, txn, msg_id);
                const uint8_t res_err[4] = {1u, 0u, 0x47u, 0u};
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x02u, res_err, 4u));
            } else {
                build_qmi_ok_hdr(rsp, &off, txn, msg_id);
                uint8_t rates[16];
                put_le32(rates + 0, 25000000u);
                put_le32(rates + 4, 75000000u);
                put_le32(rates + 8, 50000000u);
                put_le32(rates + 12, 150000000u);
                assert(qmi_tlv_add(rsp, &off, sizeof(rsp), 0x01u, rates, sizeof(rates)));
            }
        }
        rlen = off >= 7u ? qmi_msg_finish(rsp, off) : 0u;
        if (rlen) fg_cell_qmi_on_rx(src_port, dst_node, dst_port, rsp, rlen);
    }
    return 1;
}

static void pump_fsm(unsigned steps, unsigned step_ms)
{
    for (unsigned i = 0; i < steps; ++i) {
        mock_time_ms += step_ms;
        fg_cell_qmi_tick(mock_time_ms);
    }
}

static void test_qmi_fsm_end_to_end(void)
{
    /* Scenario A: Phase 1 Read-Only Probe */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.dms_mode = 1u; /* LPM on cold boot */
    fake_modem.next_handle = 100u;

    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_set_logger(test_logger);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_PDC, 1u, 0u, 0x2024u, 1);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 1);
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 1);

    pump_fsm(16u, 1500u);

    struct FgCellQmiStatus st;
    assert(fg_cell_probe_snapshot(&st));
    assert(st.enabled == 2u && st.probe_only == 1u);
    assert(st.state == FG_CELL_STATE_PROBING);
    assert(st.imei_valid && strcmp(st.imei, "354999110011223") == 0);
    assert(st.sim_state == FG_SIM_READY && st.slot_present == 1u);
    assert(st.card_known == 1u); /* the card's status was read: the band may say "No SIM" when there is none */
    assert(st.iccid_valid && strcmp(st.iccid, "8901260021436587091") == 0);
    assert(st.imsi_valid && strcmp(st.imsi, "310260123456789") == 0);
    assert(strcmp(st.mcc, "310") == 0 && strcmp(st.mnc, "260") == 0 && st.mnc_len == 3u);
    assert(st.pdc_selected_ok && st.pdc_tmo_matched && st.pdc_configs_seen == 1u);
    assert(st.nas_registered == 1u && st.rat == QMI_NAS_RADIO_IF_LTE);
    assert(st.rsrp_dbm == -92 && st.signal_bars == 3u);
    /* CRITICAL INVARIANT: ZERO active RF / DMS Online / NAS SetPref / WDS TX in probe mode */
    assert(fake_modem.dms_set_online_tx == 0u);
    assert(fake_modem.nas_set_pref_tx == 0u);
    assert(fake_modem.wds_bind_tx == 0u);
    assert(fake_modem.wds_start_tx == 0u);
    assert(st.wds_up == 0u);

    /* Handoff snapshot matches supervisor offset 1536 */
    struct FgWlanHandoff *host_ho = fg_host_handoff_ptr();
    fg_cell_publish_handoff((uintptr_t)host_ho);
    const struct FgCellHandoff *ch = (const struct FgCellHandoff *)((uintptr_t)host_ho + FG_CELL_HANDOFF_OFFSET);
    assert(ch->magic == FG_CELL_HANDOFF_MAGIC);
    assert(ch->state == FG_CELL_STATE_PROBING && ch->wds_up == 0u);
    assert(strcmp(ch->imei, "354999110011223") == 0);
    assert((ch->flags & 0x7fu) == (1u | 2u | 4u | 8u | 16u | 32u | 64u));
    assert((ch->flags & 0x1f00u) == 0x1f00u); /* DMS..WDS QRTR services up */

    /* Scenario A2: Absent-SIM Phase 1 read-only probe + WDA/IPA QRTR service bitmap */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.dms_mode = 1u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fg_qrtr_service_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_PDC, 1u, 0u, 0x2024u, 1);
    /* Re-use 0x1a (WDA) & 0x31 (IPA) already registered in QRTR test registry */
    fg_cell_qmi_tick(mock_time_ms + 1500u);
    fg_cell_publish_handoff((uintptr_t)host_ho);
    assert(ch->magic == FG_CELL_HANDOFF_MAGIC);
    assert((ch->flags & 0x6700u) == 0x6700u); /* DMS, UIM, PDC, WDA(13), IPA(14) */
    assert(ch->qrtr_services_seen >= 2u);
    assert((ch->tx_rx >> 16) > 0u);

    /* Scenario B & C: SIM PIN unlock -> Phase 2 fast.t-mobile.com IPv6-only with v4 rejection */
    fake_modem.sim_pin_locked = 1u;
    fake_modem.dms_mode = 1u;
    fake_modem.reject_v4_start = 1u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 1);
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 1);
    fg_cell_set_apn("fast.t-mobile.com", 46);
    fg_cell_set_enabled(1);
    pump_fsm(6u, 1600u);
    assert(fg_cell_qmi_status(&st) && st.sim_state == FG_SIM_PIN_REQUIRED);
    assert(st.state == FG_CELL_STATE_PIN_WAIT);

    fg_cell_set_pin("1234");
    pump_fsm(16u, 1500u);
    assert(fg_cell_qmi_status(&st));
    assert(st.sim_state == FG_SIM_READY);
    assert(fake_modem.dms_set_online_tx == 1u && st.dms_mode == 0u);
    assert(fake_modem.nas_set_pref_tx == 1u);
    assert(st.wds_up == 2u); /* IPv6 session UP */
    assert(st.state == FG_CELL_STATE_ONLINE);
    assert(st.last_wds_err == 0u); /* working IPv6 must not expose stale dual-stack v4 err */
    assert(st.mtu == 1420u && st.ipv6_prefix_len == 64u && st.ipv6_addr[15] == 5u);
    assert(st.pco_nat64_valid && st.pco_nat64_prefix[2] == 0x77u);
    /* Verify IPv4 start failed once and backed off permanently without spamming retries */
    unsigned v4_tries_before = fake_modem.wds_start_v4_tx;
    assert(v4_tries_before == 1u);
    pump_fsm(6u, 6000u);
    assert(fake_modem.wds_start_v4_tx == v4_tries_before);

    /* Scenario D: Switch APN to wholesale (IPv4) -> stops IPv6 cleanly, brings up IPv4 */
    fake_modem.reject_v4_start = 0u;
    fg_cell_set_apn("wholesale", 4);
    pump_fsm(14u, 1500u);
    assert(fg_cell_qmi_status(&st));
    assert(fake_modem.wds_stop_tx == 1u);
    assert(st.wds_up == 1u);
    assert(st.last_wds_err == 0u);
    assert(st.ipv4_addr == 0x0a2b0c01u && st.ipv4_gw == 0x0a2b0c02u && st.ipv4_dns1 == 0x08080808u);
    assert(st.ipv6_prefix_len == 0u && st.pco_nat64_valid == 0u);
    assert(st.mtu == 1420u); /* 1440u WDS MTU clamped to T-Mobile LTE 1420 */

    /* Wi-Fi's power save: a station that is not started always, a joined one at rest, and never
     * one that is joining or in use. */
    assert(fg_wifi_save(0, 0, 0) == 1u && fg_wifi_save(0, 0, 1) == 1u);
    assert(fg_wifi_save(1, 1, 1) == 1u && fg_wifi_save(1, 1, 0) == 2u);
    assert(fg_wifi_save(1, 0, 1) == 2u && fg_wifi_save(1, 0, 0) == 2u);

    /* The screen off: ten minutes with few questions, and the answers wanted again at once after. */
    pump_fsm(60u, 1000u);
    unsigned awake = st.qmi_tx_count;
    assert(fg_cell_qmi_status(&st));
    awake = st.qmi_tx_count - awake;
    assert(awake > 60u); /* more than one a second */
    fg_cell_qmi_set_rest(1);
    pump_fsm(60u, 1000u); /* what was already due */
    assert(fg_cell_qmi_status(&st));
    unsigned before = st.qmi_tx_count;
    pump_fsm(600u, 1000u);
    assert(fg_cell_qmi_status(&st));
    assert(st.qmi_tx_count - before <= 6u * 21u); /* six kinds, each half a minute */
    assert(st.wds_up == 1u && st.nas_registered == 1u);
    before = st.qmi_tx_count;
    fg_cell_qmi_set_rest(0);
    pump_fsm(10u, 100u);
    assert(fg_cell_qmi_status(&st) && st.qmi_tx_count - before >= 5u);

    /* The screen off on Wi-Fi: the data session is given up after half a minute, the modem stays
     * registered, and the session is back within seconds of the wake or of Wi-Fi going. */
    for (unsigned wake = 0; wake < 2u; ++wake) {
        unsigned stops = fake_modem.wds_stop_tx;
        fg_cell_qmi_set_wifi(1);
        pump_fsm(120u, 1000u); /* the screen on: kept */
        assert(fg_cell_qmi_status(&st) && st.wds_up == 1u && fake_modem.wds_stop_tx == stops);
        fg_cell_qmi_set_rest(1);
        pump_fsm(20u, 1000u);
        fg_cell_qmi_set_wifi(0); /* Wi-Fi came and went: the time starts over */
        pump_fsm(1u, 1000u);
        fg_cell_qmi_set_wifi(1);
        pump_fsm(20u, 1000u);
        assert(fg_cell_qmi_status(&st) && st.wds_up == 1u && fake_modem.wds_stop_tx == stops);
        pump_fsm(20u, 1000u);
        assert(fg_cell_qmi_status(&st) && st.wds_up == 0u && st.ipv4_addr == 0u);
        assert(fake_modem.wds_stop_tx == stops + 1u && st.nas_registered == 1u && st.enabled == 1u);
        unsigned starts = fake_modem.wds_start_tx;
        pump_fsm(600u, 1000u); /* and stays so */
        assert(fg_cell_qmi_status(&st) && st.wds_up == 0u && fake_modem.wds_start_tx == starts);
        if (wake) fg_cell_qmi_set_rest(0);
        else fg_cell_qmi_set_wifi(0);
        pump_fsm(5u, 1000u);
        assert(fg_cell_qmi_status(&st) && st.wds_up == 1u && st.ipv4_addr == 0x0a2b0c01u);
        fg_cell_qmi_set_rest(0);
        fg_cell_qmi_set_wifi(0);
    }

    /* Scenario E: QRTR_DEL_SERVER teardown */
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 0);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 0);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 0);
    assert(fg_cell_qmi_status(&st));
    assert(st.wds_up == 0u && st.ipv4_addr == 0u && st.nas_registered == 0u);

    /* Scenario F: Pre-SIM readiness (#304): sim_absent, ps=2 DETACHED, DMS Offline->LPM->Online,
     * PDC LIST_CONFIGS even when GET_SELECTED_CONFIG fails, 2s hot-insert -> Mint 310-240 + fallback. */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.sim_absent = 1u;
    fake_modem.sim_error_card = 1u; /* Reproduce card_state=2 before hot-insert */
    fake_modem.dms_mode = 3u; /* OFFLINE on cold boot */
    fake_modem.dms_reject_direct_online = 1u;
    fake_modem.pdc_reject_selected = 1u;
    fake_modem.pdc_require_u8 = 1u; /* Verify u32 -> u8 width fallback on both PDC RPCs */
    fake_modem.use_mint_imsi = 1u;
    fake_modem.next_handle = 200u;

    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_PDC, 1u, 0u, 0x2024u, 1);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 1);
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 1);
    pump_fsm(8u, 500u);
    assert(fg_cell_qmi_status(&st));
    assert(st.dms_mode == 3u);
    assert(st.sim_state == FG_SIM_ERROR && st.slot_present == 0u);
    assert(st.ps_attached == 0u); /* Bug A fix: detached val==2 must yield 0 */
    assert(st.pdc_selected_ok == 0u && st.pdc_configs_seen == 1u); /* Bug B fix: u32->u8 & LIST_CONFIGS */
    fg_cell_publish_handoff((uintptr_t)host_ho);
    assert((ch->pdc_info & 0xffffu) == 1u);
    assert((ch->pdc_info & (1u << 18)) != 0u); /* pdc_list_ind_done set */
    assert(((ch->pdc_info >> 21) & 0x7u) == 3u); /* pdc_list_mode == 3 without 2-bit truncation */
    assert((ch->dms_cap_diag & 0x8000u) != 0u && (ch->dms_cap_diag & 0x7fffu) == 1u);
    assert((ch->dms_cap_diag & 0x00800000u) != 0u && ((ch->dms_cap_diag >> 16) & 0x7fu) == 2u);
    assert(fake_modem.wds_start_tx == 0u);

    /* Periodic DMS op-mode refresh in probe_only mode notices external mode change 3 -> 1 */
    fake_modem.dms_mode = 1u;
    pump_fsm(4u, 1500u);
    assert(fg_cell_qmi_status(&st) && st.dms_mode == 1u);

    /* Enable data with OFFLINE(3) direct-Online rejection -> falls back LPM(1) -> ONLINE(0) */
    fake_modem.dms_mode = 3u;
    fg_cell_set_enabled(1);
    pump_fsm(10u, 1500u);
    assert(fg_cell_qmi_status(&st) && st.dms_mode == 0u && fake_modem.dms_set_online_tx == 1u);
    assert(fake_modem.wds_start_tx == 0u); /* Never start WDS with ERROR/ABSENT SIM */

    /* Hot-insert Mint Mobile (310-240) SIM -> recovers from FG_SIM_ERROR within 2s without reset */
    fake_modem.sim_absent = 0u;
    fake_modem.sim_error_card = 0u;
    fake_modem.reject_v6_start = 1u;
    pump_fsm(12u, 1000u);
    assert(fg_cell_qmi_status(&st));
    assert(st.sim_state == FG_SIM_READY && st.slot_present == 1u);
    assert(strcmp(st.mcc, "310") == 0 && strcmp(st.mnc, "240") == 0);
    assert(strcmp(st.apn, "fast.t-mobile.com") == 0);
    assert(st.wds_up == 1u && strcmp(st.apn, "fast.t-mobile.com") == 0); /* dual-stack v4 brought UP */
    assert(st.last_wds_err == 0u);

    /* Test wholesale failure -> fast.t-mobile.com IPv6 fallback transition */
    fake_modem.reject_v4_start = 1u;
    fake_modem.reject_v6_start = 0u;
    fg_cell_set_apn("wholesale", 4);
    pump_fsm(8u, 1500u);
    assert(fg_cell_qmi_status(&st) && st.wds_up == 0u && st.last_wds_err == 14u);
    fg_cell_set_apn("fast.t-mobile.com", 6);
    pump_fsm(10u, 1500u);
    assert(fg_cell_qmi_status(&st) && st.wds_up == 2u && st.last_wds_err == 0u);

    /* Scenario G: Strict v01 PDC (0x0022/0x0024/0x0028), PRESENT-but-unready SIM EF_IMSI read,
     * and packed DMS/UIM/flags telemetry in FgCellHandoff (#318). */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.dms_mode = 3u;
    fake_modem.dms_always_offline = 1u;
    fake_modem.sim_detected_only = 1u;
    fake_modem.pdc_strict_v01 = 1u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_PDC, 1u, 0u, 0x2024u, 1);
    fg_cell_set_enabled(1);
    pump_fsm(12u, 1000u);
    assert(fg_cell_qmi_status(&st));
    assert(st.dms_mode == 3u);
    assert(st.sim_state == FG_SIM_PRESENT && st.iccid_valid == 1u && st.imsi_valid == 1u);
    assert(strcmp(st.mcc, "310") == 0 && strcmp(st.mnc, "260") == 0);
    assert(st.pdc_selected_ok == 1u && st.pdc_tmo_matched == 1u && st.pdc_configs_seen == 1u);
    fg_cell_publish_handoff((uintptr_t)host_ho);
    assert((ch->dms_mode & 0xffu) == 3u && ((ch->dms_mode >> 16) & 0xffffu) == 0x1au);
    assert(((ch->dms_mode >> 8) & 0xffu) >= 1u);
    assert((ch->sim_state & 0xffu) == FG_SIM_PRESENT && ((ch->sim_state >> 8) & 0xffu) == 1u);
    assert(((ch->sim_state >> 20) & 0xfu) == 2u && ((ch->sim_state >> 24) & 0xffu) == 2u);
    assert(((ch->pdc_info >> 24) & 0xffu) == 0u && ((ch->pdc_info >> 19) & 0x3u) == 0x3u);
    assert(strcmp(ch->crash_reason, "ERR_FATAL rf_ctl.c:412.NV missing") == 0);

    /* Scenario H: Real SM6225 PDC layout (IND_REGISTER -> 0x11=more=1 -> multi_support 0x12 -> INFO)
     * plus DMS LPM 0x3c fallback skip -> ONLINE(0) retry convergence. */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.dms_mode = 3u;
    fake_modem.dms_reject_lpm_with_3c = 1u;
    fake_modem.dms_online_fail_0x34_once = 1u;
    fake_modem.pdc_sm6225_layout = 1u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_PDC, 1u, 0u, 0x2024u, 1);
    fg_cell_set_enabled(1);
    pump_fsm(14u, 1500u);
    assert(fg_cell_qmi_status(&st));
    assert(fake_modem.pdc_list_multi_tx == 1u);
    assert(st.pdc_configs_seen == 2u && st.pdc_tmo_matched == 1u);
    assert(strcmp(st.pdc_selected_label, "TMO-USA-Commercial") == 0);
    assert(fake_modem.dms_set_lpm_tx == 1u && fake_modem.dms_set_online_tx >= 1u);
    assert(st.dms_mode == 0u);
    fg_cell_publish_handoff((uintptr_t)host_ho);
    assert(strcmp(ch->pdc_label, "TMO-USA-Commercial") == 0);
}

struct MockExt4Ctx {
    const uint8_t *img;
    uint32_t size;
    unsigned reads;
};

static int mock_ext4_read(void *ctx_p, uint64_t off, void *dst, uint32_t len)
{
    struct MockExt4Ctx *c = (struct MockExt4Ctx *)ctx_p;
    if (!c || off > c->size || len > c->size - off) return -1;
    memcpy(dst, c->img + off, len);
    c->reads++;
    return 0;
}

static void ext4_w16(uint8_t *p, uint16_t v)
{
    p[0] = (uint8_t)v;
    p[1] = (uint8_t)(v >> 8);
}

static void ext4_w32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)v;
    p[1] = (uint8_t)(v >> 8);
    p[2] = (uint8_t)(v >> 16);
    p[3] = (uint8_t)(v >> 24);
}

static void ext4_add_dir_entry(uint8_t *blk, unsigned *pos, uint32_t ino,
                               uint8_t ft, const char *name, int is_last)
{
    uint8_t nlen = (uint8_t)strlen(name);
    uint16_t rec = is_last ? (uint16_t)(4096u - *pos)
                           : (uint16_t)((8u + nlen + 3u) & ~3u);
    ext4_w32(blk + *pos + 0u, ino);
    ext4_w16(blk + *pos + 4u, rec);
    blk[*pos + 6u] = nlen;
    blk[*pos + 7u] = ft;
    memcpy(blk + *pos + 8u, name, nlen);
    *pos += rec;
}

static void ext4_init_inode_dir(uint8_t *itbl, uint32_t ino, uint32_t blk_no)
{
    uint8_t *in = itbl + (ino - 1u) * 128u;
    ext4_w16(in + 0x00u, 0x41edu); /* dir 0755 */
    ext4_w32(in + 0x04u, 4096u);
    ext4_w32(in + 0x28u, blk_no);
}

static void test_rfs_preseed_ext4_and_tftp_ro(void)
{
    static uint8_t img[32u * 4096u];
    memset(img, 0, sizeof(img));

    /* Superblock at byte offset 1024 (4 KiB blocks, rev1, 128 B inodes). */
    uint8_t *sb = img + 1024u;
    ext4_w32(sb + 0x00u, 64u);      /* s_inodes_count */
    ext4_w32(sb + 0x04u, 32u);      /* s_blocks_count_lo */
    ext4_w32(sb + 0x14u, 0u);       /* s_first_data_block */
    ext4_w32(sb + 0x18u, 2u);       /* s_log_block_size = 2 => 4096 B */
    ext4_w32(sb + 0x28u, 64u);      /* s_inodes_per_group */
    ext4_w32(sb + 0x4cu, 1u);       /* s_rev_level */
    ext4_w16(sb + 0x58u, 128u);     /* s_inode_size */
    ext4_w16(sb + 0x38u, 0xEF53u);  /* s_magic */

    /* Group 0 descriptor at block 1 -> inode table at block 2. */
    uint8_t *gd = img + 1u * 4096u;
    ext4_w32(gd + 0x08u, 2u);

    uint8_t *itbl = img + 2u * 4096u;
    ext4_init_inode_dir(itbl, 2u, 4u); /* / */
    ext4_init_inode_dir(itbl, 3u, 5u); /* /rfs */
    ext4_init_inode_dir(itbl, 4u, 6u); /* /rfs/msm */
    ext4_init_inode_dir(itbl, 5u, 7u); /* /rfs/msm/mpss */
    ext4_init_inode_dir(itbl, 6u, 8u); /* /rfs/msm/mpss/readwrite */
    ext4_init_inode_dir(itbl, 7u, 9u); /* /rfs/msm/mpss/datablock */
    ext4_init_inode_dir(itbl, 8u, 10u); /* /fps */

    unsigned p = 0;
    uint8_t *d = img + 4u * 4096u;
    ext4_add_dir_entry(d, &p, 2u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 2u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 3u, 2u, "rfs", 0);
    ext4_add_dir_entry(d, &p, 8u, 2u, "fps", 1);

    p = 0; d = img + 5u * 4096u;
    ext4_add_dir_entry(d, &p, 3u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 2u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 4u, 2u, "msm", 1);

    p = 0; d = img + 6u * 4096u;
    ext4_add_dir_entry(d, &p, 4u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 3u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 5u, 2u, "mpss", 1);

    p = 0; d = img + 7u * 4096u;
    ext4_add_dir_entry(d, &p, 5u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 4u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 9u, 1u, "shob.bin", 0);
    ext4_add_dir_entry(d, &p, 6u, 2u, "readwrite", 0);
    ext4_add_dir_entry(d, &p, 7u, 2u, "datablock", 0);
    ext4_add_dir_entry(d, &p, 13u, 1u, "hob_report.txt", 1);

    p = 0; d = img + 8u * 4096u;
    ext4_add_dir_entry(d, &p, 6u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 5u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 10u, 1u, "dhob.bin", 0);
    ext4_add_dir_entry(d, &p, 12u, 1u, "extra_cfg.bin", 1);

    p = 0; d = img + 9u * 4096u;
    ext4_add_dir_entry(d, &p, 7u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 5u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 11u, 1u, "slid", 1);

    p = 0; d = img + 10u * 4096u;
    ext4_add_dir_entry(d, &p, 8u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 2u, 2u, "..", 1);

    /* File payloads */
    uint8_t shob_pay[700];
    uint8_t dhob_pay[900];
    uint8_t slid_pay[24];
    uint8_t extra_pay[128];
    for (unsigned i = 0; i < sizeof(shob_pay); ++i) shob_pay[i] = (uint8_t)(0x10u + (i & 0x7fu));
    for (unsigned i = 0; i < sizeof(dhob_pay); ++i) dhob_pay[i] = (uint8_t)(0xa0u ^ (i * 7u));
    memcpy(slid_pay, "TMOUS_SIMLOCK_BLOCK_0123", sizeof(slid_pay));
    for (unsigned i = 0; i < sizeof(extra_pay); ++i) extra_pay[i] = (uint8_t)(0x55u + i);

    /* Inode 9: shob.bin via direct block 11 */
    uint8_t *in9 = itbl + 8u * 128u;
    ext4_w16(in9 + 0x00u, 0x81a4u);
    ext4_w32(in9 + 0x04u, sizeof(shob_pay));
    ext4_w32(in9 + 0x28u, 11u);
    memcpy(img + 11u * 4096u, shob_pay, sizeof(shob_pay));

    /* Inode 10: dhob.bin via EXT4_EXTENTS_FL pointing to block 12 */
    uint8_t *in10 = itbl + 9u * 128u;
    ext4_w16(in10 + 0x00u, 0x81a4u);
    ext4_w32(in10 + 0x04u, sizeof(dhob_pay));
    ext4_w32(in10 + 0x20u, 0x00080000u);
    ext4_w16(in10 + 0x28u + 0u, 0xF30Au); /* eh_magic */
    ext4_w16(in10 + 0x28u + 2u, 1u);      /* eh_entries */
    ext4_w16(in10 + 0x28u + 4u, 4u);      /* eh_max */
    ext4_w16(in10 + 0x28u + 6u, 0u);      /* eh_depth */
    ext4_w32(in10 + 0x28u + 12u + 0u, 0u);  /* ee_block */
    ext4_w16(in10 + 0x28u + 12u + 4u, 1u);  /* ee_len */
    ext4_w16(in10 + 0x28u + 12u + 6u, 0u);  /* ee_start_hi */
    ext4_w32(in10 + 0x28u + 12u + 8u, 12u); /* ee_start_lo */
    memcpy(img + 12u * 4096u, dhob_pay, sizeof(dhob_pay));

    /* Inode 11: datablock/slid via EXT4_INLINE_DATA_FL */
    uint8_t *in11 = itbl + 10u * 128u;
    ext4_w16(in11 + 0x00u, 0x81a4u);
    ext4_w32(in11 + 0x04u, sizeof(slid_pay));
    ext4_w32(in11 + 0x20u, 0x10000000u);
    memcpy(in11 + 0x28u, slid_pay, sizeof(slid_pay));

    /* Inode 12: extra_cfg.bin via direct block 13 */
    uint8_t *in12 = itbl + 11u * 128u;
    ext4_w16(in12 + 0x00u, 0x81a4u);
    ext4_w32(in12 + 0x04u, sizeof(extra_pay));
    ext4_w32(in12 + 0x28u, 13u);
    memcpy(img + 13u * 4096u, extra_pay, sizeof(extra_pay));

    /* Inode 13: hob_report.txt (must be skipped by directory discovery) */
    uint8_t *in13 = itbl + 12u * 128u;
    ext4_w16(in13 + 0x00u, 0x81a4u);
    ext4_w32(in13 + 0x04u, 16u);
    ext4_w32(in13 + 0x28u, 14u);
    memcpy(img + 14u * 4096u, "HOB_REPORT_IGNOR", 16u);

    uint8_t scratch8k[8192];
    struct MockExt4Ctx mctx = { img, sizeof(img), 0u };
    struct fp_ext4_fs fs;
    assert(fp_ext4_mount(&fs, mock_ext4_read, &mctx, sizeof(img), scratch8k) == 0);
    assert(mctx.reads > 0u);

    static uint8_t preseed_buf[8192];
    uint8_t preseed_copy[8192];
    memset(preseed_buf, 0, sizeof(preseed_buf));

    struct FgRfsPreseedHandoff rh;
    memset(&rh, 0, sizeof(rh));
    rh.magic = FG_RFS_PRESEED_HANDOFF_MAGIC;
    rh.flags = FG_RFS_FLAG_PERSIST_GPT | FG_RFS_FLAG_PERSIST_EXT4;
    rfs_preseed_stage_from_ext4(&fs, preseed_buf, sizeof(preseed_buf), &rh);
    memcpy(preseed_copy, preseed_buf, sizeof(preseed_buf));

    assert((rh.flags & FG_RFS_FLAG_NONEMPTY_SEED) != 0u);
    assert(rh.file_count == 4u);
    assert((rh.found_mask & ((1u << 0) | (1u << 1) | (1u << 5) |
                             (1u << 16) | (1u << 17) | (1u << 19))) ==
           ((1u << 0) | (1u << 1) | (1u << 5) | (1u << 16) | (1u << 17) | (1u << 19)));
    assert(strcmp(rh.files[0].path, "/readwrite/shob.bin") == 0 && rh.files[0].size == sizeof(shob_pay));
    assert(strcmp(rh.files[1].path, "/readwrite/dhob.bin") == 0 && rh.files[1].size == sizeof(dhob_pay));
    assert(strcmp(rh.files[2].path, "/readwrite/datablock/slid") == 0 && rh.files[2].size == sizeof(slid_pay));
    assert(strcmp(rh.files[3].path, "/readwrite/extra_cfg.bin") == 0 && rh.files[3].size == sizeof(extra_pay));

    /* Feed RO snapshots into TFTP and stream dhob.bin + shob.bin concurrently. */
    fg_tftp_reset_all_test();
    fg_tftp_reset_transfers();
    assert(fg_tftp_seed_ro_handoff(&rh, preseed_buf, sizeof(preseed_buf)) == 4u);
    const uint8_t *lk = 0;
    unsigned lk_sz = 0;
    assert(fg_tftp_ram_lookup("/readwrite/dhob.bin", &lk, &lk_sz) &&
           lk == preseed_buf + rh.files[1].offset && lk_sz == sizeof(dhob_pay));
    assert(!fg_tftp_ram_lookup("/readwrite/hob_report.txt", &lk, &lk_sz));

    uint8_t rsp[600];
    uint8_t rx_dhob[1024], rx_shob[1024];
    unsigned dhob_got = 0, shob_got = 0;
    unsigned origin = 0, dest = 0;

    static const uint8_t rrq_dhob[] = {
        0, 1, '/', 'r', 'e', 'a', 'd', 'w', 'r', 'i', 't', 'e', '/', 'd', 'h', 'o', 'b', '.', 'b', 'i', 'n', 0,
        'o', 'c', 't', 'e', 't', 0,
        'b', 'l', 'k', 's', 'i', 'z', 'e', 0, '5', '1', '2', 0,
        'w', 'i', 'n', 'd', 'o', 'w', 's', 'i', 'z', 'e', 0, '1', 0
    };
    static const uint8_t rrq_shob[] = {
        0, 1, '/', 'r', 'e', 'a', 'd', 'w', 'r', 'i', 't', 'e', '/', 's', 'h', 'o', 'b', '.', 'b', 'i', 'n', 0,
        'o', 'c', 't', 'e', 't', 0,
        'b', 'l', 'k', 's', 'i', 'z', 'e', 0, '5', '1', '2', 0,
        'w', 'i', 'n', 'd', 'o', 'w', 's', 'i', 'z', 'e', 0, '1', 0
    };

    unsigned n = tftp_handle(4096u, 0x9010u, rrq_dhob, sizeof(rrq_dhob), rsp, &origin, test_logger);
    assert(n >= 4u && rsp[1] == 6u);
    n = tftp_handle(4096u, 0x9011u, rrq_shob, sizeof(rrq_shob), rsp, &origin, test_logger);
    assert(n >= 4u && rsp[1] == 6u);

    uint8_t ack0[4] = {0, 4, 0, 0};
    tftp_read_ack(0x9010u, ack0, test_logger);
    tftp_read_ack(0x9011u, ack0, test_logger);

    for (unsigned step = 0; step < 16u; ++step) {
        n = tftp_next(rsp, &origin, &dest, test_logger);
        if (!n) break;
        assert(rsp[1] == 3u && (dest == 0x9010u || dest == 0x9011u));
        tftp_data_sent(dest, rsp, n);
        unsigned pay_len = n - 4u;
        if (dest == 0x9010u) {
            memcpy(rx_dhob + dhob_got, rsp + 4u, pay_len);
            dhob_got += pay_len;
        } else {
            memcpy(rx_shob + shob_got, rsp + 4u, pay_len);
            shob_got += pay_len;
        }
        uint8_t ack_pkt[4] = {0, 4, rsp[2], rsp[3]};
        tftp_read_ack(dest, ack_pkt, test_logger);
    }
    assert(dhob_got == sizeof(dhob_pay) && memcmp(rx_dhob, dhob_pay, sizeof(dhob_pay)) == 0);
    assert(shob_got == sizeof(shob_pay) && memcmp(rx_shob, shob_pay, sizeof(shob_pay)) == 0);

    unsigned seeded = 0, hits = 0, hit_mask = 0;
    fg_tftp_ro_stats(&seeded, &hits, &hit_mask);
    assert(seeded == 4u && hits == 2u && hit_mask == 0x3u);

    /* Verify runtime WRQ overlays into volatile RAM without touching RO preseed buffer. */
    static const uint8_t wrq_dhob[] = {
        0, 2, '/', 'r', 'e', 'a', 'd', 'w', 'r', 'i', 't', 'e', '/', 'd', 'h', 'o', 'b', '.', 'b', 'i', 'n', 0,
        'o', 'c', 't', 'e', 't', 0
    };
    n = tftp_handle(4096u, 0x9020u, wrq_dhob, sizeof(wrq_dhob), rsp, &origin, test_logger);
    assert(n >= 4u && rsp[1] == 4u);
    uint8_t wr_pkt[24] = {0, 3, 0, 1};
    memcpy(wr_pkt + 4u, "RUNTIME_DHOB_PATCHED", 20u);
    n = tftp_handle(origin, 0x9020u, wr_pkt, sizeof(wr_pkt), rsp, &origin, test_logger);
    assert(n == 4u && rsp[1] == 4u);

    assert(memcmp(preseed_buf, preseed_copy, sizeof(preseed_buf)) == 0);
    assert(fg_tftp_ram_lookup("/readwrite/dhob.bin", &lk, &lk_sz) &&
           lk_sz == 20u && memcmp(lk, "RUNTIME_DHOB_PATCHED", 20u) == 0);

    /* Verify fg_cell_publish_handoff updates runtime_hits/hit_mask cleanly on 4 KiB handoff page. */
    uint8_t ho_page[4096];
    memset(ho_page, 0, sizeof(ho_page));
    memcpy(ho_page + FG_RFS_PRESEED_HANDOFF_OFFSET, &rh, sizeof(rh));
    fg_cell_publish_handoff((uintptr_t)ho_page);
    const struct FgRfsPreseedHandoff *rh_out =
        (const struct FgRfsPreseedHandoff *)(ho_page + FG_RFS_PRESEED_HANDOFF_OFFSET);
    assert(rh_out->magic == FG_RFS_PRESEED_HANDOFF_MAGIC &&
           rh_out->runtime_hits == 2u && rh_out->runtime_hit_mask == 0x3u);

    /* Non-fatal on corrupt/missing persist ext4 image. */
    uint8_t bad_img[8192];
    memset(bad_img, 0, sizeof(bad_img));
    struct MockExt4Ctx bad_ctx = { bad_img, sizeof(bad_img), 0u };
    struct fp_ext4_fs bad_fs;
    assert(fp_ext4_mount(&bad_fs, mock_ext4_read, &bad_ctx, sizeof(bad_img), scratch8k) < 0);
    assert(fg_tftp_seed_ro_handoff(0, 0, 0) == 0u);
}

static void test_tftp_slot_reclaim_unlink_error5_and_rsize0(void)
{
    fg_tftp_reset_all_test();
    fg_tftp_reset_transfers();

    /* Re-seed a synthetic RO dhob.bin + shob.bin pair. */
    static uint8_t ro_buf[2048];
    for (unsigned i = 0; i < 600u; ++i) ro_buf[i] = (uint8_t)(0x30u + (i & 0x3fu));
    struct FgRfsPreseedHandoff rh;
    memset(&rh, 0, sizeof(rh));
    rh.magic = FG_RFS_PRESEED_HANDOFF_MAGIC;
    rh.file_count = 1u;
    strcpy(rh.files[0].path, "/readwrite/dhob.bin");
    rh.files[0].offset = 0u;
    rh.files[0].size = 600u;
    assert(fg_tftp_seed_ro_handoff(&rh, ro_buf, sizeof(ro_buf)) == 1u);

    uint8_t req[256], rsp[600];
    unsigned origin = 0, dest = 0;

    /* 1. Active WLAN transfer must survive 48 consecutive OACK-only TFTP_STAT probes
     * on distinct client ports (verifies #364 slot-leak + is_wlan LRU protection). */
    unsigned wlen = build_tftp_req(req, 1u, "/readonly/firmware/image/wlanmdsp.mbn", "16", "0");
    unsigned n = tftp_handle(4096u, 0xa000u, req, wlen, rsp, &origin, test_logger);
    assert(origin == 4097u && n >= 4u && rsp[1] == 6u);
    uint8_t ack_w[4] = {0, 4, 0, 0};
    tftp_read_ack(0xa000u, ack_w, test_logger);

    uint8_t wlan_out[128];
    unsigned wlan_got = 0;
    n = tftp_next(rsp, &origin, &dest, test_logger);
    assert(dest == 0xa000u && n == 20u && rsp[1] == 3u && rsp[3] == 1u);
    tftp_data_sent(0xa000u, rsp, n);
    memcpy(wlan_out, rsp + 4u, 16u);
    wlan_got = 16u;
    ack_w[3] = 1u;
    tftp_read_ack(0xa000u, ack_w, test_logger);

    for (unsigned i = 0; i < 48u; ++i) {
        unsigned rlen = build_tftp_req(req, 1u, "/readwrite/dhob.bin", "512", "0");
        n = tftp_handle(4096u, 0xa100u + i, req, rlen, rsp, &origin, test_logger);
        assert(n >= 4u && rsp[1] == 6u);
    }

    /* WLAN transfer finishes all remaining blocks cleanly without eviction or ERROR 3. */
    for (unsigned step = 0; step < 16u; ++step) {
        n = tftp_next(rsp, &origin, &dest, test_logger);
        if (!n) break;
        assert(dest == 0xa000u && rsp[1] == 3u);
        tftp_data_sent(0xa000u, rsp, n);
        memcpy(wlan_out + wlan_got, rsp + 4u, n - 4u);
        wlan_got += (n - 4u);
        uint8_t ack[4] = {0, 4, rsp[2], rsp[3]};
        tftp_read_ack(0xa000u, ack, test_logger);
    }
    assert(wlan_got == 64u && memcmp(wlan_out, "WLAN_DSP_MOCK", 13u) == 0);

    /* 2. ERROR(5) from MPSS cleanly aborts both active WRQ and active RRQ slots. */
    unsigned wr_len = build_tftp_req(req, 2u, "/readwrite/abort_wr.bin", "512", "1024");
    n = tftp_handle(4096u, 0xb001u, req, wr_len, rsp, &origin, test_logger);
    assert(n >= 4u && rsp[1] == 6u);
    static const uint8_t err5[5] = {0, 5, 0, 0, 0};
    assert(tftp_handle(4097u, 0xb001u, err5, sizeof(err5), rsp, &origin, test_logger) == 0u);
    const uint8_t *lk = 0;
    unsigned lk_sz = 0;
    assert(!fg_tftp_ram_lookup("/readwrite/abort_wr.bin", &lk, &lk_sz));

    /* Pool space from aborted write is released cleanly; new write to same name works. */
    tftp_write_ram_file(0xb002u, "/readwrite/mcfg.tmp", (const uint8_t *)"CFG1", 4u, 512u);
    assert(fg_tftp_ram_lookup("/readwrite/mcfg.tmp", &lk, &lk_sz) && lk_sz == 4u);

    /* 3. TFTP_UNLINK (WRQ + unlink option) deletes volatile entry & returns OACK cleanly. */
    static const uint8_t wrq_unlink[] = {
        0, 2, '/', 'r', 'e', 'a', 'd', 'w', 'r', 'i', 't', 'e', '/', 'm', 'c', 'f', 'g', '.', 't', 'm', 'p', 0,
        'o', 'c', 't', 'e', 't', 0,
        'u', 'n', 'l', 'i', 'n', 'k', 0, '1', 0,
        't', 'i', 'm', 'e', 'o', 'u', 't', 'm', 's', 0, '5', '0', '0', 0
    };
    n = tftp_handle(4096u, 0xb003u, wrq_unlink, sizeof(wrq_unlink), rsp, &origin, test_logger);
    assert(origin == 4097u && n >= 4u && rsp[1] == 6u);
    assert(!fg_tftp_ram_lookup("/readwrite/mcfg.tmp", &lk, &lk_sz));
    unsigned files = 0, used = 0, writes = 0;
    fg_tftp_ram_stats(&files, &used, &writes);
    assert(files == 0u && used == 0u);

    /* 4. RRQ with rsize=0 & tsize=0 echoes OACK(tsize=600, rsize=0) and sends 0-byte EOF if ACKed. */
    static const uint8_t rrq_rsize0[] = {
        0, 1, '/', 'r', 'e', 'a', 'd', 'w', 'r', 'i', 't', 'e', '/', 'd', 'h', 'o', 'b', '.', 'b', 'i', 'n', 0,
        'o', 'c', 't', 'e', 't', 0,
        't', 's', 'i', 'z', 'e', 0, '0', 0,
        'r', 's', 'i', 'z', 'e', 0, '0', 0
    };
    n = tftp_handle(4096u, 0xb004u, rrq_rsize0, sizeof(rrq_rsize0), rsp, &origin, test_logger);
    assert(origin == 4097u && n >= 4u && rsp[1] == 6u);
    uint8_t ack0[4] = {0, 4, 0, 0};
    tftp_read_ack(0xb004u, ack0, test_logger);
    n = tftp_next(rsp, &origin, &dest, test_logger);
    assert(dest == 0xb004u && n == 4u && rsp[1] == 3u && rsp[3] == 1u);
    tftp_data_sent(0xb004u, rsp, n);
    uint8_t ack1[4] = {0, 4, 0, 1};
    tftp_read_ack(0xb004u, ack1, test_logger);
    assert(tftp_next(rsp, &origin, &dest, test_logger) == 0u);
}

static void test_dms_ext_tlvs_tftp_miss_and_rw_snippets(void)
{
    /* 1. Verify QMI_DMS_GET_OPERATING_MODE TLVs 0x10 (offline_reason) and 0x11 (hw_restricted). */
    uint8_t sdu[64];
    unsigned off = qmi_msg_init(sdu, sizeof(sdu), QMI_CNTL_RESPONSE, 0x0044u, QMI_DMS_GET_OPERATING_MODE);
    assert(off > 0u);
    uint8_t res_ok[4] = {0, 0, 0, 0};
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x02u, res_ok, 4u));
    assert(qmi_tlv_add_u8(sdu, &off, sizeof(sdu), 0x01u, 3u));     /* Offline */
    assert(qmi_tlv_add_u16(sdu, &off, sizeof(sdu), 0x10u, 0x0002u)); /* PRIImageMisconfig */
    assert(qmi_tlv_add_u8(sdu, &off, sizeof(sdu), 0x11u, 1u));     /* hw_restricted */
    unsigned slen = qmi_msg_finish(sdu, off);

    uint8_t mode = 0xffu, has_off = 0u, hw_rest = 0u, has_hw = 0u;
    uint16_t off_reason = 0u, err = 0xffffu;
    assert(qmi_dms_parse_get_op_mode_ex(sdu, slen, &mode, &off_reason, &has_off,
                                        &hw_rest, &has_hw, &err));
    assert(err == 0u && mode == 3u && has_off == 1u && off_reason == 0x0002u &&
           has_hw == 1u && hw_rest == 1u);

    /* Backward-compatible parser with absent 0x10/0x11 still succeeds cleanly. */
    off = qmi_msg_init(sdu, sizeof(sdu), QMI_CNTL_RESPONSE, 0x0045u, QMI_DMS_GET_OPERATING_MODE);
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x02u, res_ok, 4u));
    assert(qmi_tlv_add_u8(sdu, &off, sizeof(sdu), 0x01u, 0u));
    slen = qmi_msg_finish(sdu, off);
    assert(qmi_dms_parse_get_op_mode_ex(sdu, slen, &mode, &off_reason, &has_off,
                                        &hw_rest, &has_hw, &err));
    assert(mode == 0u && has_off == 0u && has_hw == 0u);

    /* 2. Test /shared/ RO preseed + TFTP miss tracking + volatile report snippet capture. */
    fg_tftp_reset_all_test();
    fg_tftp_reset_transfers();

    static uint8_t shared_buf[256] = "SHARED_CAL_V1";
    struct FgRfsPreseedHandoff rh;
    memset(&rh, 0, sizeof(rh));
    rh.magic = FG_RFS_PRESEED_HANDOFF_MAGIC;
    rh.file_count = 1u;
    strcpy(rh.files[0].path, "/shared/cal.bin");
    rh.files[0].offset = 0u;
    rh.files[0].size = 13u;
    assert(fg_tftp_seed_ro_handoff(&rh, shared_buf, sizeof(shared_buf)) == 1u);

    const uint8_t *lk = 0;
    unsigned lk_sz = 0;
    assert(fg_tftp_ram_lookup("/shared/cal.bin", &lk, &lk_sz) && lk_sz == 13u &&
           memcmp(lk, "SHARED_CAL_V1", 13u) == 0);

    uint8_t req[256], rsp[600];
    unsigned origin = 0;
    /* WRQ to /shared/ must fail with ERROR 2 and record write miss. */
    unsigned rlen = build_tftp_req(req, 2u, "/shared/cal.bin", "512", 0);
    unsigned elen = tftp_handle(4096u, 0xc001u, req, rlen, rsp, &origin, test_logger);
    assert(elen >= 4u && rsp[1] == 5u && rsp[3] == 2u);

    /* RRQ misses across /readwrite/, /shared/, and /readonly/ (long path tail preserved). */
    rlen = build_tftp_req(req, 1u, "/readwrite/missing_mot.txt", "512", 0);
    assert(tftp_handle(4096u, 0xc002u, req, rlen, rsp, &origin, test_logger) >= 4u && rsp[1] == 5u);
    assert(tftp_handle(4096u, 0xc003u, req, rlen, rsp, &origin, test_logger) >= 4u && rsp[1] == 5u);

    rlen = build_tftp_req(req, 1u, "/readonly/vendor/fsg", "512", 0);
    assert(tftp_handle(4096u, 0xc004u, req, rlen, rsp, &origin, test_logger) >= 4u && rsp[1] == 5u);

    rlen = build_tftp_req(req, 1u, "/readonly/vendor/firmware_mnt/image/testpd.mbn", "512", 0);
    assert(tftp_handle(4096u, 0xc005u, req, rlen, rsp, &origin, test_logger) >= 4u && rsp[1] == 5u);

    /* Write server_check.txt + long dhob_report.txt + simlock_report.txt cleanly into volatile RAM. */
    tftp_write_ram_file(0xc010u, "/readwrite/server_check.txt", (const uint8_t *)"hello", 5u, 512u);
    static const char long_dhob_rep[] =
        "==== MOTOROLA DHOB REPORT START 0123456789 ====\nstatus=1\nERR: blank dhob in trusted mode\n";
    tftp_write_ram_file(0xc011u, "/readwrite/dhob_report.txt",
                        (const uint8_t *)long_dhob_rep, (unsigned)strlen(long_dhob_rep), 512u);
    tftp_write_ram_file(0xc012u, "/readwrite/simlock_report.txt",
                        (const uint8_t *)"Simlock config is absent", 24u, 512u);

    uint8_t ho_page[4096];
    memset(ho_page, 0, sizeof(ho_page));
    fg_cell_publish_handoff((uintptr_t)ho_page);
    const struct FgCellDiagHandoff *cd =
        (const struct FgCellDiagHandoff *)(ho_page + FG_CELL_DIAG_HANDOFF_OFFSET);
    assert(cd->magic == FG_CELL_DIAG_HANDOFF_MAGIC);
    assert(cd->miss_total == 5u && cd->miss_count == 4u);
    assert(cd->misses[0].is_write == 1u && cd->misses[0].kind == 1u &&
           strcmp(cd->misses[0].path, "/shared/cal.bin") == 0);
    assert(cd->misses[1].count == 2u && cd->misses[1].kind == 0u &&
           strcmp(cd->misses[1].path, "/readwrite/missing_mot.txt") == 0);
    assert(cd->misses[2].kind == 2u && strcmp(cd->misses[2].path, "/readonly/vendor/fsg") == 0);
    assert(cd->misses[3].kind == 2u && strncmp(cd->misses[3].path, "...", 3u) == 0 &&
           strstr(cd->misses[3].path, "testpd.mbn") != 0);

    /* Priority reports appear before non-report files, and smart seek centers on ERR:,
     * with +0 head slice appended when an extra slot remains. */
    assert(cd->wr_count == 4u);
    assert(strcmp(cd->writes[0].name, "dhob_report.txt") == 0 &&
           strstr(cd->writes[0].snippet, "ERR: blank dhob") != 0);
    assert(strcmp(cd->writes[1].name, "simlock_report.txt") == 0 &&
           strcmp(cd->writes[1].snippet, "Simlock config is absent") == 0);
    assert(strcmp(cd->writes[2].name, "server_check.txt") == 0 &&
           strcmp(cd->writes[2].snippet, "hello") == 0);
    assert(strcmp(cd->writes[3].name, "dhob_report.txt+0") == 0 &&
           strncmp(cd->writes[3].snippet, "==== MOTOROLA DHOB", 18u) == 0);

    /* Loader-seeded SMEM 134 mmi_unit_info diagnostics survive QMI handoff updates. */
    {
        struct FgCellDiagHandoff *seed_cd =
            (struct FgCellDiagHandoff *)(ho_page + FG_CELL_DIAG_HANDOFF_OFFSET);
        seed_cd->mmi_smem_status = 0x04000c33u;
        seed_cd->mmi_smem_rev = 0x82b0u;
        seed_cd->mmi_smem_radio = 1u;
        memcpy(seed_cd->mmi_smem_dev, "fogona", 7u);
        fg_cell_publish_handoff((uintptr_t)ho_page);
        assert(cd->magic == FG_CELL_DIAG_HANDOFF_MAGIC);
        assert(cd->mmi_smem_status == 0x04000c33u);
        assert(cd->mmi_smem_rev == 0x82b0u);
        assert(cd->mmi_smem_radio == 1u);
        assert(strcmp((const char *)cd->mmi_smem_dev, "fogona") == 0);
    }
}

static void test_fsg_ro_preseed_and_tftp(void)
{
    assert(FG_WLAN_RFS_PRESEED_BYTES == 0x000e0000u);
    assert(FG_CELL_DIAG_WR_MAX == 4u && FG_CELL_DIAG_WR_SNIPPET_LEN == 72u);

    static uint8_t img[32u * 4096u];
    memset(img, 0, sizeof(img));

    uint8_t *sb = img + 1024u;
    ext4_w32(sb + 0x00u, 64u);
    ext4_w32(sb + 0x04u, 32u);
    ext4_w32(sb + 0x14u, 0u);
    ext4_w32(sb + 0x18u, 2u);
    ext4_w32(sb + 0x28u, 64u);
    ext4_w32(sb + 0x4cu, 1u);
    ext4_w16(sb + 0x58u, 128u);
    ext4_w16(sb + 0x38u, 0xEF53u);

    uint8_t *gd = img + 1u * 4096u;
    ext4_w32(gd + 0x08u, 2u);

    uint8_t *itbl = img + 2u * 4096u;
    ext4_init_inode_dir(itbl, 2u, 4u); /* / */
    ext4_init_inode_dir(itbl, 3u, 5u); /* /mcfg_hw */
    ext4_init_inode_dir(itbl, 4u, 6u); /* /mcfg_sw */
    ext4_init_inode_dir(itbl, 5u, 7u); /* /vendor */
    ext4_init_inode_dir(itbl, 6u, 8u); /* /vendor/fsg */

    unsigned p = 0;
    uint8_t *d = img + 4u * 4096u;
    ext4_add_dir_entry(d, &p, 2u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 2u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 7u, 1u, "tmo_usa_stock.mbn", 0);
    ext4_add_dir_entry(d, &p, 3u, 2u, "mcfg_hw", 0);
    ext4_add_dir_entry(d, &p, 4u, 2u, "mcfg_sw", 0);
    ext4_add_dir_entry(d, &p, 5u, 2u, "vendor", 1);

    p = 0; d = img + 5u * 4096u;
    ext4_add_dir_entry(d, &p, 3u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 2u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 8u, 1u, "mbn_hw.dig", 1);

    p = 0; d = img + 6u * 4096u;
    ext4_add_dir_entry(d, &p, 4u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 2u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 9u, 1u, "mbn_sw.dig", 1);

    p = 0; d = img + 7u * 4096u;
    ext4_add_dir_entry(d, &p, 5u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 2u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 6u, 2u, "fsg", 1);

    p = 0; d = img + 8u * 4096u;
    ext4_add_dir_entry(d, &p, 6u, 2u, ".", 0);
    ext4_add_dir_entry(d, &p, 5u, 2u, "..", 0);
    ext4_add_dir_entry(d, &p, 10u, 1u, "oem_sw.txt", 1);

    uint8_t mbn_pay[640];
    for (unsigned i = 0; i < sizeof(mbn_pay); ++i) mbn_pay[i] = (uint8_t)(0x42u ^ (i * 3u));
    static const char hw_dig[] = "HW_DIGEST_TEST_0123456789ABCDEF!";
    static const char sw_dig[] = "SW_DIGEST_TEST_FEDCBA9876543210!";
    static const char oem_sw[] = "TMO_USA_STOCK_OEM\n";
    const unsigned hw_len = (unsigned)(sizeof(hw_dig) - 1u);
    const unsigned sw_len = (unsigned)(sizeof(sw_dig) - 1u);
    const unsigned oem_len = (unsigned)(sizeof(oem_sw) - 1u);

    uint8_t *in7 = itbl + 6u * 128u;
    ext4_w16(in7 + 0x00u, 0x81a4u);
    ext4_w32(in7 + 0x04u, sizeof(mbn_pay));
    ext4_w32(in7 + 0x28u, 9u);
    memcpy(img + 9u * 4096u, mbn_pay, sizeof(mbn_pay));

    uint8_t *in8 = itbl + 7u * 128u;
    ext4_w16(in8 + 0x00u, 0x81a4u);
    ext4_w32(in8 + 0x04u, hw_len);
    ext4_w32(in8 + 0x28u, 10u);
    memcpy(img + 10u * 4096u, hw_dig, hw_len);

    uint8_t *in9 = itbl + 8u * 128u;
    ext4_w16(in9 + 0x00u, 0x81a4u);
    ext4_w32(in9 + 0x04u, sw_len);
    ext4_w32(in9 + 0x28u, 11u);
    memcpy(img + 11u * 4096u, sw_dig, sw_len);

    uint8_t *in10 = itbl + 9u * 128u;
    ext4_w16(in10 + 0x00u, 0x81a4u);
    ext4_w32(in10 + 0x04u, oem_len);
    ext4_w32(in10 + 0x28u, 12u);
    memcpy(img + 12u * 4096u, oem_sw, oem_len);

    uint8_t scratch8k[8192];
    struct MockExt4Ctx mctx = { img, sizeof(img), 0u };
    struct fp_ext4_fs fs;
    assert(fp_ext4_mount(&fs, mock_ext4_read, &mctx, sizeof(img), scratch8k) == 0);

    static uint8_t preseed_buf[8192];
    uint8_t preseed_copy[8192];
    memset(preseed_buf, 0, sizeof(preseed_buf));

    struct FgRfsPreseedHandoff rh;
    memset(&rh, 0, sizeof(rh));
    rh.magic = FG_RFS_PRESEED_HANDOFF_MAGIC;
    rh.flags = FG_RFS_FLAG_FSG_GPT | FG_RFS_FLAG_FSG_EXT4;
    rfs_preseed_stage_fsg_ext4(&fs, preseed_buf, sizeof(preseed_buf), &rh);
    memcpy(preseed_copy, preseed_buf, sizeof(preseed_buf));

    assert((rh.flags & FG_RFS_FLAG_NONEMPTY_SEED) != 0u);
    assert(rh.file_count == 4u);
    assert(rh.found_mask == ((1u << 20) | (1u << 21) | (1u << 22) | (1u << 26)));
    assert(strcmp(rh.files[0].path, "/readonly/vendor/fsg/tmo_usa_stock.mbn") == 0 &&
           rh.files[0].size == sizeof(mbn_pay) && rh.files[0].source == FG_RFS_SRC_GPT_FSG);
    assert(strcmp(rh.files[1].path, "/readonly/vendor/fsg/mcfg_hw/mbn_hw.dig") == 0 &&
           rh.files[1].size == hw_len && rh.files[1].source == FG_RFS_SRC_GPT_FSG);
    assert(strcmp(rh.files[2].path, "/readonly/vendor/fsg/mcfg_sw/mbn_sw.dig") == 0 &&
           rh.files[2].size == sw_len && rh.files[2].source == FG_RFS_SRC_GPT_FSG);
    assert(strcmp(rh.files[3].path, "/readonly/vendor/fsg/oem_sw.txt") == 0 &&
           rh.files[3].size == oem_len && rh.files[3].source == FG_RFS_SRC_GPT_FSG);

    fg_tftp_reset_all_test();
    fg_tftp_reset_transfers();
    assert(fg_tftp_seed_ro_handoff(&rh, preseed_buf, sizeof(preseed_buf)) == 4u);

    /* Stream /readonly/vendor/fsg/tmo_usa_stock.mbn and mcfg_hw/mbn_hw.dig over TFTP. */
    uint8_t req[256], rsp[600];
    uint8_t rx_mbn[1024], rx_hw[64];
    unsigned mbn_got = 0, hw_got = 0;
    unsigned origin = 0, dest = 0;

    unsigned rlen = build_tftp_req(req, 1u, "/readonly/vendor/fsg/tmo_usa_stock.mbn", "512", "1");
    unsigned n = tftp_handle(4096u, 0xd001u, req, rlen, rsp, &origin, test_logger);
    assert(n >= 4u && rsp[1] == 6u);
    rlen = build_tftp_req(req, 1u, "/readonly/vendor/fsg/mcfg_hw/mbn_hw.dig", "512", "1");
    n = tftp_handle(4096u, 0xd002u, req, rlen, rsp, &origin, test_logger);
    assert(n >= 4u && rsp[1] == 6u);

    uint8_t ack0[4] = {0, 4, 0, 0};
    tftp_read_ack(0xd001u, ack0, test_logger);
    tftp_read_ack(0xd002u, ack0, test_logger);

    for (unsigned step = 0; step < 16u; ++step) {
        n = tftp_next(rsp, &origin, &dest, test_logger);
        if (!n) break;
        assert(rsp[1] == 3u && (dest == 0xd001u || dest == 0xd002u));
        tftp_data_sent(dest, rsp, n);
        unsigned pay_len = n - 4u;
        if (dest == 0xd001u) {
            memcpy(rx_mbn + mbn_got, rsp + 4u, pay_len);
            mbn_got += pay_len;
        } else {
            memcpy(rx_hw + hw_got, rsp + 4u, pay_len);
            hw_got += pay_len;
        }
        uint8_t ack_pkt[4] = {0, 4, rsp[2], rsp[3]};
        tftp_read_ack(dest, ack_pkt, test_logger);
    }
    assert(mbn_got == sizeof(mbn_pay) && memcmp(rx_mbn, mbn_pay, sizeof(mbn_pay)) == 0);
    assert(hw_got == hw_len && memcmp(rx_hw, hw_dig, hw_len) == 0);

    unsigned seeded = 0, hits = 0, hit_mask = 0;
    fg_tftp_ro_stats(&seeded, &hits, &hit_mask);
    assert(seeded == 4u && hits == 2u && hit_mask == 0x3u);

    /* WRQ to /readonly/vendor/fsg/<file> must fail with ERROR 2 and record write miss. */
    rlen = build_tftp_req(req, 2u, "/readonly/vendor/fsg/tmo_usa_stock.mbn", "512", 0);
    n = tftp_handle(4096u, 0xd003u, req, rlen, rsp, &origin, test_logger);
    assert(n >= 4u && rsp[1] == 5u && rsp[3] == 2u);
    assert(memcmp(preseed_buf, preseed_copy, sizeof(preseed_buf)) == 0);
    const uint8_t *lk = 0;
    unsigned lk_sz = 0;
    assert(fg_tftp_ram_lookup("/readonly/vendor/fsg/tmo_usa_stock.mbn", &lk, &lk_sz) &&
           lk_sz == sizeof(mbn_pay) && memcmp(lk, mbn_pay, sizeof(mbn_pay)) == 0);

    /* Long RW report snippet uses widened 72-B window and records exact byte size. */
    static const char hob_rep[] =
        "==== MOTOROLA HOB INIT ====\n"
        "hob_report.txt: c, 596: ERR: HOB NV 91003 inactive mot_s_hob_amss.c end\n";
    tftp_write_ram_file(0xd004u, "/readwrite/hob_report.txt",
                        (const uint8_t *)hob_rep, (unsigned)strlen(hob_rep), 512u);

    uint8_t ho_page[4096];
    memset(ho_page, 0, sizeof(ho_page));
    fg_cell_publish_handoff((uintptr_t)ho_page);
    const struct FgCellDiagHandoff *cd =
        (const struct FgCellDiagHandoff *)(ho_page + FG_CELL_DIAG_HANDOFF_OFFSET);
    assert(cd->magic == FG_CELL_DIAG_HANDOFF_MAGIC);
    assert(cd->miss_total == 1u && cd->miss_count == 1u);
    assert(cd->misses[0].is_write == 1u && cd->misses[0].kind == 2u &&
           strcmp(cd->misses[0].path, "/readonly/vendor/fsg/tmo_usa_stock.mbn") == 0);
    assert(cd->wr_count == 2u);
    assert(strcmp(cd->writes[0].name, "hob_report.txt") == 0);
    assert(cd->writes[0].size == (uint16_t)strlen(hob_rep));
    assert(strlen(cd->writes[0].snippet) < FG_CELL_DIAG_WR_SNIPPET_LEN);
    assert(strstr(cd->writes[0].snippet, "ERR: HOB NV 91003 inactive mot_s_hob_amss.c") != 0);
    assert(strcmp(cd->writes[1].name, "hob_report.txt+0") == 0 &&
           strncmp(cd->writes[1].snippet, "==== MOTOROLA HOB", 17u) == 0);
}

static void test_dms_cap_modem_preseed_and_diag(void)
{
    /* 1. DMS GET_DEVICE_CAP (0x0020) & GET_ACTIVATION_STATE (0x0031) codecs. */
    uint8_t sdu[64];
    unsigned req_len = qmi_dms_build_get_device_cap(sdu, sizeof(sdu), 0x0051u);
    uint8_t cntl = 0;
    uint16_t txn = 0, msg_id = 0, tlv_len = 0;
    assert(req_len == 7u && qmi_msg_parse_header(sdu, req_len, &cntl, &txn, &msg_id, &tlv_len) &&
           cntl == QMI_CNTL_REQUEST && txn == 0x0051u && msg_id == QMI_DMS_GET_DEVICE_CAP &&
           tlv_len == 0u);

    uint8_t res_ok[4] = {0, 0, 0, 0};
    uint8_t cap_tlv[15] = {0};
    put_le32(cap_tlv + 0, 50000000u);
    put_le32(cap_tlv + 4, 150000000u);
    cap_tlv[8] = 3u;  /* simultaneous CS+PS */
    cap_tlv[9] = 2u;  /* SIM supported */
    cap_tlv[10] = 4u; /* 4 RATs */
    cap_tlv[11] = 1u; cap_tlv[12] = 4u; cap_tlv[13] = 5u; cap_tlv[14] = 8u;
    unsigned off = qmi_msg_init(sdu, sizeof(sdu), QMI_CNTL_RESPONSE, 0x0051u, QMI_DMS_GET_DEVICE_CAP);
    assert(off > 0u);
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x02u, res_ok, 4u));
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x01u, cap_tlv, sizeof(cap_tlv)));
    unsigned slen = qmi_msg_finish(sdu, off);

    uint32_t max_tx = 0, max_rx = 0;
    uint8_t data_cap = 0, sim_cap = 0, num_rats = 0;
    uint16_t err = 0xffffu;
    assert(qmi_dms_parse_get_device_cap(sdu, slen, &max_tx, &max_rx,
                                        &data_cap, &sim_cap, &num_rats, &err));
    assert(err == 0u && max_tx == 50000000u && max_rx == 150000000u &&
           data_cap == 3u && sim_cap == 2u && num_rats == 4u);

    /* Truncated TLV 0x01 must be rejected cleanly. */
    off = qmi_msg_init(sdu, sizeof(sdu), QMI_CNTL_RESPONSE, 0x0052u, QMI_DMS_GET_DEVICE_CAP);
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x02u, res_ok, 4u));
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x01u, cap_tlv, 8u));
    slen = qmi_msg_finish(sdu, off);
    assert(!qmi_dms_parse_get_device_cap(sdu, slen, &max_tx, &max_rx,
                                         &data_cap, &sim_cap, &num_rats, &err));

    req_len = qmi_dms_build_get_activation_state(sdu, sizeof(sdu), 0x0053u);
    assert(req_len == 7u && qmi_msg_parse_header(sdu, req_len, &cntl, &txn, &msg_id, &tlv_len) &&
           cntl == QMI_CNTL_REQUEST && txn == 0x0053u && msg_id == QMI_DMS_GET_ACTIVATION_STATE);

    off = qmi_msg_init(sdu, sizeof(sdu), QMI_CNTL_RESPONSE, 0x0053u, QMI_DMS_GET_ACTIVATION_STATE);
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x02u, res_ok, 4u));
    assert(qmi_tlv_add_u16(sdu, &off, sizeof(sdu), 0x01u, 1u));
    slen = qmi_msg_finish(sdu, off);
    uint16_t act_state = 0xffffu;
    assert(qmi_dms_parse_get_activation_state(sdu, slen, &act_state, &err));
    assert(err == 0u && act_state == 1u);

    uint8_t res_err[4] = {1, 0, 0x5eu, 0}; /* NOT_SUPPORTED */
    off = qmi_msg_init(sdu, sizeof(sdu), QMI_CNTL_RESPONSE, 0x0054u, QMI_DMS_GET_ACTIVATION_STATE);
    assert(qmi_tlv_add(sdu, &off, sizeof(sdu), 0x02u, res_err, 4u));
    slen = qmi_msg_finish(sdu, off);
    assert(!qmi_dms_parse_get_activation_state(sdu, slen, &act_state, &err) && err == 0x005eu);

    /* 2. RO modem (/image/) ext4 fallback stages mbn_hw.dig / mbn_hw.txt / oem_sw.txt without touching existing bits. */
    static uint8_t mimg[32u * 4096u];
    memset(mimg, 0, sizeof(mimg));
    uint8_t *msb = mimg + 1024u;
    ext4_w32(msb + 0x00u, 64u);
    ext4_w32(msb + 0x04u, 32u);
    ext4_w32(msb + 0x14u, 0u);
    ext4_w32(msb + 0x18u, 2u);
    ext4_w32(msb + 0x28u, 64u);
    ext4_w32(msb + 0x4cu, 1u);
    ext4_w16(msb + 0x58u, 128u);
    ext4_w16(msb + 0x38u, 0xEF53u);
    ext4_w32(mimg + 1u * 4096u + 0x08u, 2u);

    uint8_t *mitbl = mimg + 2u * 4096u;
    ext4_init_inode_dir(mitbl, 2u, 4u); /* / */
    ext4_init_inode_dir(mitbl, 3u, 5u); /* /image */

    unsigned mp = 0;
    uint8_t *md = mimg + 4u * 4096u;
    ext4_add_dir_entry(md, &mp, 2u, 2u, ".", 0);
    ext4_add_dir_entry(md, &mp, 2u, 2u, "..", 0);
    ext4_add_dir_entry(md, &mp, 3u, 2u, "image", 1);

    mp = 0;
    md = mimg + 5u * 4096u;
    ext4_add_dir_entry(md, &mp, 3u, 2u, ".", 0);
    ext4_add_dir_entry(md, &mp, 2u, 2u, "..", 0);
    ext4_add_dir_entry(md, &mp, 7u, 1u, "mbn_hw.dig", 0);
    ext4_add_dir_entry(md, &mp, 8u, 1u, "mbn_hw.txt", 0);
    ext4_add_dir_entry(md, &mp, 9u, 1u, "mbn_sw.dig", 0);
    ext4_add_dir_entry(md, &mp, 10u, 1u, "oem_sw.txt", 1);

    static const char mhw_dig[] = "MODEM_HW_DIG_32BYTES_VERIFIED!!!";
    static const char mhw_txt[] = "mcfg_hw/generic/common/mcfg_hw.mbn\n";
    static const char msw_dig[] = "SHOULD_NOT_OVERWRITE_FSG_SW_DIG!";
    static const char moem_sw[] = "MODEM_OEM_SW_TXT\n";

    uint8_t *in7 = mitbl + 6u * 128u;
    ext4_w16(in7 + 0x00u, 0x81a4u); ext4_w32(in7 + 0x04u, 32u); ext4_w32(in7 + 0x28u, 7u);
    memcpy(mimg + 7u * 4096u, mhw_dig, 32u);
    uint8_t *in8 = mitbl + 7u * 128u;
    ext4_w16(in8 + 0x00u, 0x81a4u); ext4_w32(in8 + 0x04u, (uint32_t)strlen(mhw_txt)); ext4_w32(in8 + 0x28u, 8u);
    memcpy(mimg + 8u * 4096u, mhw_txt, strlen(mhw_txt));
    uint8_t *in9 = mitbl + 8u * 128u;
    ext4_w16(in9 + 0x00u, 0x81a4u); ext4_w32(in9 + 0x04u, 32u); ext4_w32(in9 + 0x28u, 9u);
    memcpy(mimg + 9u * 4096u, msw_dig, 32u);
    uint8_t *in10 = mitbl + 9u * 128u;
    ext4_w16(in10 + 0x00u, 0x81a4u); ext4_w32(in10 + 0x04u, (uint32_t)strlen(moem_sw)); ext4_w32(in10 + 0x28u, 10u);
    memcpy(mimg + 10u * 4096u, moem_sw, strlen(moem_sw));

    uint8_t mscratch[8192];
    struct MockExt4Ctx mmctx = { mimg, sizeof(mimg), 0u };
    struct fp_ext4_fs mfs;
    assert(fp_ext4_mount(&mfs, mock_ext4_read, &mmctx, sizeof(mimg), mscratch) == 0);

    static uint8_t prebuf[4096];
    memset(prebuf, 0, sizeof(prebuf));
    memcpy(prebuf, "FSG_SW_DIGEST_ORIGINAL", 22u);
    struct FgRfsPreseedHandoff mrh;
    memset(&mrh, 0, sizeof(mrh));
    mrh.magic = FG_RFS_PRESEED_HANDOFF_MAGIC;
    mrh.flags = FG_RFS_FLAG_FSG_GPT | FG_RFS_FLAG_FSG_EXT4 | FG_RFS_FLAG_MODEM_GPT | FG_RFS_FLAG_MODEM_EXT4;
    mrh.file_count = 1u;
    mrh.total_bytes = 22u;
    mrh.found_mask = (1u << 22);
    strcpy(mrh.files[0].path, "/readonly/vendor/fsg/mcfg_sw/mbn_sw.dig");
    mrh.files[0].offset = 0u;
    mrh.files[0].size = 22u;
    mrh.files[0].source = FG_RFS_SRC_GPT_FSG;

    rfs_preseed_stage_modem_ext4(&mfs, prebuf, sizeof(prebuf), &mrh);
    assert(mrh.file_count == 4u);
    assert(mrh.found_mask == ((1u << 22) | (1u << 21) | (1u << 23) | (1u << 26)));
    assert(strcmp(mrh.files[1].path, "/readonly/vendor/fsg/mcfg_hw/mbn_hw.dig") == 0 &&
           mrh.files[1].source == FG_RFS_SRC_GPT_MODEM);
    assert(strcmp(mrh.files[2].path, "/readonly/vendor/fsg/mcfg_hw/mbn_hw.txt") == 0 &&
           mrh.files[2].source == FG_RFS_SRC_GPT_MODEM);
    assert(strcmp(mrh.files[3].path, "/readonly/vendor/fsg/oem_sw.txt") == 0 &&
           mrh.files[3].source == FG_RFS_SRC_GPT_MODEM);

    fg_tftp_reset_all_test();
    fg_tftp_reset_transfers();
    assert(fg_tftp_seed_ro_handoff(&mrh, prebuf, sizeof(prebuf)) == 4u);
    const uint8_t *lk = 0;
    unsigned lk_sz = 0;
    assert(fg_tftp_ram_lookup("/readonly/vendor/fsg/mcfg_hw/mbn_hw.dig", &lk, &lk_sz) &&
           lk_sz == 32u && memcmp(lk, mhw_dig, 32u) == 0);
    assert(fg_tftp_ram_lookup("/readonly/vendor/fsg/mcfg_sw/mbn_sw.dig", &lk, &lk_sz) &&
           lk_sz == 22u && memcmp(lk, "FSG_SW_DIGEST_ORIGINAL", 22u) == 0);

    /* 3. QRTR diagnostics: svc mask <64, extra >=64, NEW_LOOKUP, dropped DATA dst port. */
    uint8_t qframe[64];
    unsigned qlen = build_qrtr_ctrl_server(qframe, 4u, 0x24u, 1u, 3u, 0x51u);
    fg_qrtr_dispatch_test_frame(qframe, qlen, test_logger);
    qlen = build_qrtr_ctrl_server(qframe, 4u, 0x1004u, 1u, 3u, 0x52u);
    fg_qrtr_dispatch_test_frame(qframe, qlen, test_logger);
    qlen = build_qrtr_ctrl_server(qframe, 10u, 0x001au, 1u, 3u, 0xfffeu); /* NEW_LOOKUP */
    fg_qrtr_dispatch_test_frame(qframe, qlen, test_logger);
    const uint8_t dpay[4] = {1, 2, 3, 4};
    uint32_t drop0 = 0;
    fg_qrtr_diag_snapshot(0, 0, &drop0, 0, 0);
    unsigned dcnt0 = (drop0 >> 16) & 0xffu;
    qlen = build_qrtr_v3(qframe, 1u, 3u, 0x52u, 1u, 0x8123u, dpay, sizeof(dpay));
    fg_qrtr_dispatch_test_frame(qframe, qlen, test_logger);
    qlen = build_qrtr_v3(qframe, 1u, 3u, 0x52u, 1u, 0x7777u, dpay, sizeof(dpay));
    fg_qrtr_dispatch_test_frame(qframe, qlen, test_logger);

    uint64_t svc_mask_lo = 0;
    uint16_t extra_svcs[6] = {0};
    uint32_t drop_diag = 0, lookup_diag = 0;
    char glink_ch[16];
    fg_qrtr_diag_snapshot(&svc_mask_lo, extra_svcs, &drop_diag, &lookup_diag, glink_ch);
    assert((svc_mask_lo & (1ull << 0x24u)) != 0ull);
    int found_1004 = 0;
    for (unsigned i = 0; i < 6u; ++i) {
        if (extra_svcs[i] == 0x1004u) found_1004 = 1;
    }
    assert(found_1004);
    assert((drop_diag & 0xffffu) == 0x7777u && ((drop_diag >> 16) & 0xffu) == dcnt0 + 2u);
    assert((lookup_diag & 0xffffu) == 0x001au && ((lookup_diag >> 16) & 0xffffu) >= 1u);

    /* 4. RMTFS & MEMSHARE live diagnostics. */
    rfs_enabled = 1u;
    memshare_enabled = 1u;
    uint8_t open_req[32] = {0};
    put_le16(open_req + 1, 1u);
    put_le16(open_req + 3, 1u); /* RFS_OPEN */
    put_le16(open_req + 5, 18u);
    open_req[7] = 1u;
    put_le16(open_req + 8, 15u);
    memcpy(open_req + 10, "/boot/modem_fsc", 15u);
    uint8_t rfs_rsp[32];
    unsigned rout = rfs_handle(open_req, 25u, rfs_rsp, test_logger);
    assert(rout >= 14u && rfs_rsp[10] == 0u);

    uint8_t alloc_req[32] = {0};
    put_le16(alloc_req + 1, 2u);
    put_le16(alloc_req + 3, 4u); /* RFS_ALLOC_BUFF */
    put_le16(alloc_req + 5, 14u);
    alloc_req[7] = 1u; put_le16(alloc_req + 8, 4u); put_le32(alloc_req + 10, 3u);
    alloc_req[14] = 2u; put_le16(alloc_req + 15, 4u); put_le32(alloc_req + 17, 4096u);
    rout = rfs_handle(alloc_req, 21u, rfs_rsp, test_logger);
    assert(rout >= 14u && rfs_rsp[10] == 0u);

    uint8_t io_req[28] = {0};
    put_le16(io_req + 1, 3u);
    put_le16(io_req + 3, 3u); /* RFS_IOVEC (0 entries -> increments rw_ops without phys deref) */
    put_le16(io_req + 5, 15u);
    io_req[7] = 1u; put_le16(io_req + 8, 4u); put_le32(io_req + 10, 3u);
    io_req[14] = 2u; put_le16(io_req + 15, 1u); io_req[17] = 0u;
    io_req[18] = 3u; put_le16(io_req + 19, 1u); io_req[21] = 0u;
    rout = rfs_handle(io_req, 22u, rfs_rsp, test_logger);
    assert(rout >= 14u && rfs_rsp[10] == 0u);

    uint8_t close_req[24] = {0};
    put_le16(close_req + 1, 4u);
    put_le16(close_req + 3, 2u); /* RFS_CLOSE */
    put_le16(close_req + 5, 7u);
    close_req[7] = 1u; put_le16(close_req + 8, 4u); put_le32(close_req + 10, 3u);
    rout = rfs_handle(close_req, 14u, rfs_rsp, test_logger);
    assert(rout >= 14u && rfs_rsp[10] == 0u);

    uint32_t rmtd = fg_rmtfs_diag();
    assert(((rmtd & 0x0fu) & (1u << 2)) != 0u); /* fsc (id=3) recorded in ever mask */
    assert((((rmtd >> 4) & 0x0fu) & (1u << 2)) == 0u); /* closed cleanly */
    assert(((rmtd >> 8) & 0xffu) == 3u);
    assert(((rmtd >> 16) & 0xffu) >= 1u); /* rw_ops incremented */
    assert(((rmtd >> 24) & 0xffu) >= 1u);

    uint8_t qms_req[24] = {0}, ms_rsp[64];
    put_le16(qms_req + 1, 19u);
    put_le16(qms_req + 3, 0x24u); /* MEMSHARE_QUERY_SIZE */
    put_le16(qms_req + 5, 14u);
    qms_req[7] = 1u; put_le16(qms_req + 8, 4u); put_le32(qms_req + 10, 1u);
    qms_req[14] = 0x10u; put_le16(qms_req + 15, 4u); put_le32(qms_req + 17, 0u);
    unsigned mout = memshare_handle(qms_req, 21u, ms_rsp, test_logger);
    assert(mout >= 14u && ms_rsp[10] == 0u);

    uint8_t ms_req[48] = {0};
    put_le16(ms_req + 1, 20u);
    put_le16(ms_req + 3, 0x22u); /* MEMSHARE_ALLOC */
    put_le16(ms_req + 5, 28u);
    ms_req[7]  = 1u; put_le16(ms_req + 8,  4u); put_le32(ms_req + 10, 8192u);
    ms_req[14] = 2u; put_le16(ms_req + 15, 4u); put_le32(ms_req + 17, 1u);
    ms_req[21] = 3u; put_le16(ms_req + 22, 4u); put_le32(ms_req + 24, 0u);
    ms_req[28] = 4u; put_le16(ms_req + 29, 4u); put_le32(ms_req + 31, 7u);
    mout = memshare_handle(ms_req, 35u, ms_rsp, test_logger);
    assert(mout >= 14u && ms_rsp[10] == 0u);
    uint32_t ms_last_bytes = 0;
    uint32_t msd = fg_memshare_diag(&ms_last_bytes);
    assert(ms_last_bytes == 8192u);
    assert((msd & 0xffu) >= 1u && ((msd >> 8) & 0xffu) == 1u &&
           ((msd >> 16) & 0xffu) == 0u && ((msd >> 24) & 0xffu) >= 1u);

    /* 5. Oversized hob_report.txt (>200 B) produces primary ERR +0 and +tail slices. */
    static const char full_hob_rep[] =
        "s_hob_phase_check header line 0000111122223333444455556666777788889999\n"
        "mid_pad_aaaaabbbbbcccccddddeeeeffff: "
        "ERR: HOB NV 91003 inactive mot_s_hob_amss.c endline\n"
        "more_context_lines_to_exceed_two_hundred_bytes_TAIL_END_MARKER_99\n";
    assert(strlen(full_hob_rep) > 200u);
    tftp_write_ram_file(0xd101u, "/readwrite/hob_report.txt",
                        (const uint8_t *)full_hob_rep, (unsigned)strlen(full_hob_rep), 512u);
    uint8_t ho_page[4096];
    memset(ho_page, 0, sizeof(ho_page));
    fg_cell_publish_handoff((uintptr_t)ho_page);
    const struct FgCellHandoff *ch = (const struct FgCellHandoff *)(ho_page + FG_CELL_HANDOFF_OFFSET);
    const struct FgCellDiagHandoff *cd =
        (const struct FgCellDiagHandoff *)(ho_page + FG_CELL_DIAG_HANDOFF_OFFSET);
    assert(cd->wr_count == 3u);
    assert(strcmp(cd->writes[0].name, "hob_report.txt") == 0 &&
           strstr(cd->writes[0].snippet, "ERR: HOB NV 91003") != 0);
    assert(strcmp(cd->writes[1].name, "hob_report.txt+0") == 0 &&
           strstr(cd->writes[1].snippet, "s_hob_phase_check header") != 0);
    assert(strcmp(cd->writes[2].name, "hob_report.txt+tail") == 0 &&
           strstr(cd->writes[2].snippet, "TAIL_END_MARKER_99") != 0);
    assert(ch->qrtr_svc_mask_lo == svc_mask_lo);
    assert(ch->qrtr_drop_diag == drop_diag && ch->qrtr_lookup_diag == lookup_diag);
    assert(ch->rmtfs_diag == rmtd && ch->memshare_diag == msd &&
           ch->memshare_last_bytes == 8192u);

    /* 6. QMI DMS GET_BAND_CAPABILITY (0x0045), glink_ssr OPEN_ACK, and MCFG_HW//// TFTP aliasing. */
    uint8_t bbuf[64];
    unsigned blen = qmi_dms_build_get_band_cap(bbuf, sizeof(bbuf), 0x0061u);
    assert(blen == 7u && qmi_msg_parse_header(bbuf, blen, &cntl, &txn, &msg_id, &tlv_len) &&
           cntl == QMI_CNTL_REQUEST && msg_id == QMI_DMS_GET_BAND_CAPABILITY);
    off = qmi_msg_init(bbuf, sizeof(bbuf), QMI_CNTL_RESPONSE, 0x0061u, QMI_DMS_GET_BAND_CAPABILITY);
    assert(qmi_tlv_add(bbuf, &off, sizeof(bbuf), 0x02u, res_ok, 4u));
    uint8_t bc8[8] = {0}, lte8[8] = {0};
    put_le32(bc8, 0x12345678u);
    put_le32(lte8, 0x0000185au);
    lte8[4] = 0x01u;
    assert(qmi_tlv_add(bbuf, &off, sizeof(bbuf), 0x01u, bc8, sizeof(bc8)));
    assert(qmi_tlv_add(bbuf, &off, sizeof(bbuf), 0x10u, lte8, sizeof(lte8)));
    slen = qmi_msg_finish(bbuf, off);
    uint64_t out_bc = 0, out_lte = 0;
    assert(qmi_dms_parse_get_band_cap(bbuf, slen, &out_bc, &out_lte, &err) &&
           err == 0u && out_bc == 0x12345678ull && out_lte == 0x010000185aull);

    /* Verify glink_ssr OPEN sends GLINK_OPEN_ACK and DIAG OPEN does not. */
    uint32_t g_hdr = 0, g_val = 0;
    assert(fg_glink_open_test(0x0007u, "glink_ssr", 10u, &g_hdr, &g_val) == 1);
    assert(g_hdr == ((0x0007u << 16) | 4u) && g_val == 0u);
    assert(fg_glink_open_test(0x0008u, "DIAG", 5u, &g_hdr, &g_val) == 0);
    fg_qrtr_diag_snapshot(0, 0, 0, 0, glink_ch);
    assert(strcmp(glink_ch, "glink_ssr") == 0);

    /* Verify MCFG_HW/MCFG_SW staging, 79-char agatti path alias, and /// collapse. */
    memset(md, 0, 4096u);
    mp = 0u;
    ext4_add_dir_entry(md, &mp, 3u, 2u, ".", 0);
    ext4_add_dir_entry(md, &mp, 2u, 2u, "..", 0);
    ext4_add_dir_entry(md, &mp, 7u, 1u, "mbn_hw.dig", 0);
    ext4_add_dir_entry(md, &mp, 8u, 1u, "mbn_hw.txt", 0);
    ext4_add_dir_entry(md, &mp, 9u, 1u, "mbn_sw.dig", 0);
    ext4_add_dir_entry(md, &mp, 10u, 1u, "oem_sw.txt", 0);
    ext4_add_dir_entry(md, &mp, 11u, 1u, "mcfg_hw.mbn", 0);
    ext4_add_dir_entry(md, &mp, 12u, 1u, "mcfg_sw.mbn", 1);
    static const uint8_t mcfg_hw_pay[20] = {'M','C','F','G','_','H','W','_','T','E','S','T','_','P','A','Y','L','O','A','D'};
    static const uint8_t mcfg_sw_pay[16] = {'M','C','F','G','_','S','W','_','P','A','Y','L','O','A','D','!'};
    uint8_t *in11 = mitbl + 10u * 128u;
    ext4_w16(in11 + 0x00u, 0x81a4u); ext4_w32(in11 + 0x04u, sizeof(mcfg_hw_pay)); ext4_w32(in11 + 0x28u, 11u);
    memcpy(mimg + 11u * 4096u, mcfg_hw_pay, sizeof(mcfg_hw_pay));
    uint8_t *in12 = mitbl + 11u * 128u;
    ext4_w16(in12 + 0x00u, 0x81a4u); ext4_w32(in12 + 0x04u, sizeof(mcfg_sw_pay)); ext4_w32(in12 + 0x28u, 12u);
    memcpy(mimg + 12u * 4096u, mcfg_sw_pay, sizeof(mcfg_sw_pay));

    memset(prebuf, 0, sizeof(prebuf));
    memset(&mrh, 0, sizeof(mrh));
    mrh.magic = FG_RFS_PRESEED_HANDOFF_MAGIC;
    mrh.flags = FG_RFS_FLAG_MODEM_GPT | FG_RFS_FLAG_MODEM_EXT4;
    rfs_preseed_stage_modem_ext4(&mfs, prebuf, sizeof(prebuf), &mrh);
    assert(mrh.file_count == 5u);
    assert(mrh.found_mask == ((1u << 21) | (1u << 23) | (1u << 26) | (1u << 28) | (1u << 29)));

    fg_tftp_reset_all_test();
    fg_tftp_reset_transfers();
    assert(fg_tftp_seed_ro_handoff(&mrh, prebuf, sizeof(prebuf)) == 5u);

    const char *long_hw = "/readonly/vendor/fsg/mcfg_hw/generic/common/agatti/la/7+7_mode/sr_dsds/mcfg_hw.mbn";
    assert(strlen(long_hw) == 82u);
    assert(fg_tftp_ram_lookup(long_hw, &lk, &lk_sz) &&
           lk_sz == sizeof(mcfg_hw_pay) && memcmp(lk, mcfg_hw_pay, sizeof(mcfg_hw_pay)) == 0);
    assert(fg_tftp_ram_lookup("/readonly/vendor/fsg/mcfg_sw/generic/na/tmo/commerci/mcfg_sw.mbn", &lk, &lk_sz) &&
           lk_sz == sizeof(mcfg_sw_pay) && memcmp(lk, mcfg_sw_pay, sizeof(mcfg_sw_pay)) == 0);

    /* Full TFTP RRQ for 79-char agatti mcfg_hw.mbn path + collapsed ///oem_hw.txt miss. */
    uint8_t req2[160], rsp2[512];
    unsigned o2 = 0;
    unsigned rl2 = build_tftp_req(req2, 1u, long_hw, "512", "1");
    unsigned rn2 = tftp_handle(4096u, 0xd201u, req2, rl2, rsp2, &o2, test_logger);
    assert(rn2 >= 4u && rsp2[1] == 6u);
    uint8_t ack_zero[4] = {0, 4, 0, 0};
    tftp_read_ack(0xd201u, ack_zero, test_logger);
    rn2 = tftp_next(rsp2, &o2, &o2, test_logger);
    assert(rn2 == 4u + sizeof(mcfg_hw_pay) && memcmp(rsp2 + 4u, mcfg_hw_pay, sizeof(mcfg_hw_pay)) == 0);

    rl2 = build_tftp_req(req2, 1u, "/readonly/vendor/fsg///oem_hw.txt", "512", 0);
    rn2 = tftp_handle(4096u, 0xd202u, req2, rl2, rsp2, &o2, test_logger);
    assert(rn2 >= 4u && rsp2[1] == 5u && rsp2[3] == 1u);
    fg_cell_publish_handoff((uintptr_t)ho_page);
    assert(cd->miss_count == 1u &&
           strcmp(cd->misses[0].path, "/readonly/vendor/fsg/oem_hw.txt") == 0);

    /* FSM test: pdc_sel_err preserved (0x4a) across LIST_CONFIGS, hw_sel & dms_band published. */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.dms_mode = 3u;
    fake_modem.dms_always_offline = 1u;
    fake_modem.pdc_reject_selected = 1u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_PDC, 1u, 0u, 0x2024u, 1);
    fg_cell_set_enabled(1);
    pump_fsm(16u, 1000u);
    fg_cell_publish_handoff((uintptr_t)ho_page);
    assert(ch->dms_band_cap == 0x0003ffffull && ch->dms_lte_bands == 0x0000185aull);
    assert((ch->pdc_diag2 & 0xffu) == 0x4au);          /* sw_sel_err preserved */
    assert(((ch->pdc_diag2 >> 8) & 0xffu) == 0x4au);   /* hw_sel_err recorded */
    assert((ch->pdc_diag2 & (1u << 19)) != 0u);        /* hw_sel_done */
    assert((ch->pdc_diag2 & (1u << 20)) != 0u);        /* dms_band_done */
    assert((ch->pdc_diag2 & (1u << 21)) != 0u);        /* dms_has_band */
    assert(((ch->pdc_diag2 >> 24) & 0xffu) >= 1u);     /* hw_configs_seen */
}

static void test_bearer_generation_and_poll(void)
{
    memset(&fake_modem, 0, sizeof(fake_modem));
    fg_cell_qmi_reset();
    uint32_t g0 = fg_cell_bearer_generation();
    assert(g0 != 0u);
    fg_cell_qmi_poll();
    assert(fg_cell_bearer_generation() == g0);

    fg_cell_set_apn("wholesale", 4);
    uint32_t g1 = fg_cell_bearer_generation();
    assert(g1 != g0);
    fg_cell_set_apn("wholesale", 4);
    assert(fg_cell_bearer_generation() == g1);

    fg_cell_set_mux_binding(QMI_DATA_EP_EMBEDDED, 1u, 3u);
    uint32_t g2 = fg_cell_bearer_generation();
    assert(g2 != g1);

    fg_cell_qmi_reset();
    assert(fg_cell_bearer_generation() != g2);

    /* End-to-end FSM MTU clamping & handoff exposure: omitted -> 1420, 1500 -> 1420, 1380 -> 1380 */
    uint8_t ho[4096];
    struct FgCellQmiStatus st_mtu;
    const struct FgCellHandoff *ch = (const struct FgCellHandoff *)(ho + FG_CELL_HANDOFF_OFFSET);

    /* Case 1: WDS omits TLV 0x29 -> defaults to 1420 */
    memset(ho, 0, sizeof(ho));
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.reject_v4_start = 1u;
    fake_modem.wds_omit_mtu = 1u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 1);
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 1);
    fg_cell_set_enabled(1);
    pump_fsm(16u, 1500u);
    assert(fg_cell_qmi_status(&st_mtu) && st_mtu.wds_up == 2u && st_mtu.mtu == 1420u);
    fg_cell_publish_handoff((uintptr_t)ho);
    assert(ch->magic == FG_CELL_HANDOFF_MAGIC && ch->mtu == 1420u);

    /* Case 2: WDS reports 1500 -> clamped to 1420 */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.reject_v4_start = 1u;
    fake_modem.wds_mtu_override = 1500u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 1);
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 1);
    fg_cell_set_enabled(1);
    pump_fsm(16u, 1500u);
    assert(fg_cell_qmi_status(&st_mtu) && st_mtu.wds_up == 2u && st_mtu.mtu == 1420u);
    fg_cell_publish_handoff((uintptr_t)ho);
    assert(ch->magic == FG_CELL_HANDOFF_MAGIC && ch->mtu == 1420u);

    /* Case 3: WDS reports smaller 1380 (< 1420) -> preserved as 1380 */
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.reject_v4_start = 1u;
    fake_modem.wds_mtu_override = 1380u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 1);
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 1);
    fg_cell_set_enabled(1);
    pump_fsm(16u, 1500u);
    assert(fg_cell_qmi_status(&st_mtu) && st_mtu.wds_up == 2u && st_mtu.mtu == 1380u);
    fg_cell_publish_handoff((uintptr_t)ho);
    assert(ch->magic == FG_CELL_HANDOFF_MAGIC && ch->mtu == 1380u);
}

static void test_nas_rf_band_and_wds_channel_rate(void)
{
    uint8_t buf[256];
    unsigned off = 0, len = 0;
    uint16_t err = 0;

    /* 1. Request builder checks */
    len = qmi_nas_build_get_rf_band_info(buf, sizeof(buf), 11u);
    assert(len == 7u && qmi_get_le16(buf + 3) == QMI_NAS_GET_RF_BAND_INFO);
    len = qmi_wds_build_get_channel_rate(buf, sizeof(buf), 12u);
    assert(len == 7u && qmi_get_le16(buf + 3) == QMI_WDS_GET_CURRENT_CHANNEL_RATE);

    /* 2. Legacy 16-bit TLV 0x01 only (EUTRAN_2 -> Band 2, EARFCN 1150) */
    struct QmiNasRfBandInfo rf;
    build_qmi_ok_hdr(buf, &off, 11u, QMI_NAS_GET_RF_BAND_INFO);
    uint8_t b01_only[1 + 5] = {1u, QMI_NAS_RADIO_IF_LTE, 121u, 0u, (uint8_t)(1150u & 0xffu), (uint8_t)(1150u >> 8)};
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, b01_only, sizeof(b01_only)));
    len = qmi_msg_finish(buf, off);
    assert(qmi_nas_parse_rf_band_info(buf, len, &rf, &err) && err == 0u);
    assert(rf.valid && rf.radio_if == QMI_NAS_RADIO_IF_LTE && rf.qmi_band == 121u &&
           rf.lte_band == 2u && rf.active_channel == 1150u && !rf.has_bandwidth);

    /* 3. Multi-entry TLV 0x01 + Extended 32-bit TLV 0x11 + Bandwidth 0x12 (B66, EARFCN 66786, 20 MHz) */
    build_qmi_ok_hdr(buf, &off, 12u, QMI_NAS_GET_RF_BAND_INFO);
    uint8_t b01_multi[1 + 10] = {
        2u,
        0x0Cu, 200u, 0u, 0x34u, 0x12u,
        QMI_NAS_RADIO_IF_LTE, 161u, 0u, 0xffu, 0xffu,
    };
    uint8_t b11_ext[1 + 14] = {
        2u,
        0x0Cu, 200u, 0u, 0x78u, 0x56u, 0x34u, 0x12u,
        QMI_NAS_RADIO_IF_LTE, 161u, 0u, 0, 0, 0, 0,
    };
    put_le32(b11_ext + 1u + 7u + 3u, 66786u);
    uint8_t bw_list[1 + 10] = {
        2u,
        0x0Cu, 5u, 0, 0, 0,
        QMI_NAS_RADIO_IF_LTE, 5u, 0, 0, 0, /* QMI_NAS_DL_BANDWIDTH_20 = 5 -> 200 tenths */
    };
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, b01_multi, sizeof(b01_multi)));
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x11u, b11_ext, sizeof(b11_ext)));
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, bw_list, sizeof(bw_list)));
    len = qmi_msg_finish(buf, off);
    assert(qmi_nas_parse_rf_band_info(buf, len, &rf, &err) && err == 0u);
    assert(rf.valid && rf.radio_if == QMI_NAS_RADIO_IF_LTE && rf.qmi_band == 161u &&
           rf.lte_band == 66u && rf.active_channel == 66786u &&
           rf.has_bandwidth && rf.dl_bw_mhz_tenths == 200u);

    /* 4. Order independence: Extended TLV 0x11 before 0x01 (B71, EARFCN 68736, 10 MHz) */
    build_qmi_ok_hdr(buf, &off, 13u, QMI_NAS_GET_RF_BAND_INFO);
    uint8_t b11_71[1 + 7] = {1u, QMI_NAS_RADIO_IF_LTE, 168u, 0u, 0, 0, 0, 0};
    put_le32(b11_71 + 4u, 68736u);
    uint8_t b01_71[1 + 5] = {1u, QMI_NAS_RADIO_IF_LTE, 168u, 0u, 0xffu, 0xffu};
    uint8_t bw_71[1 + 5] = {1u, QMI_NAS_RADIO_IF_LTE, 3u, 0, 0, 0}; /* 10 MHz -> 100 tenths */
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x11u, b11_71, sizeof(b11_71)));
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, b01_71, sizeof(b01_71)));
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x12u, bw_71, sizeof(bw_71)));
    len = qmi_msg_finish(buf, off);
    assert(qmi_nas_parse_rf_band_info(buf, len, &rf, &err) && err == 0u);
    assert(rf.lte_band == 71u && rf.qmi_band == 168u && rf.active_channel == 68736u &&
           rf.has_bandwidth && rf.dl_bw_mhz_tenths == 100u);

    /* 5. NAS RF band error response */
    off = qmi_msg_init(buf, sizeof(buf), QMI_CNTL_RESPONSE, 14u, QMI_NAS_GET_RF_BAND_INFO);
    const uint8_t nas_err_tlv[4] = {1u, 0u, 0x1au, 0u};
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x02u, nas_err_tlv, 4u));
    len = qmi_msg_finish(buf, off);
    assert(!qmi_nas_parse_rf_band_info(buf, len, &rf, &err) && err == 0x1au && !rf.valid);

    /* 6. WDS Get Current Channel Rate (16-byte full and 8-byte short) */
    struct QmiWdsChannelRate cr;
    build_qmi_ok_hdr(buf, &off, 15u, QMI_WDS_GET_CURRENT_CHANNEL_RATE);
    uint8_t cr16[16];
    put_le32(cr16 + 0, 12345678u);
    put_le32(cr16 + 4, 87654321u);
    put_le32(cr16 + 8, 50000000u);
    put_le32(cr16 + 12, 150000000u);
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, cr16, sizeof(cr16)));
    len = qmi_msg_finish(buf, off);
    assert(qmi_wds_parse_channel_rate(buf, len, &cr, &err) && err == 0u);
    assert(cr.valid && cr.cur_tx_bps == 12345678u && cr.cur_rx_bps == 87654321u &&
           cr.max_tx_bps == 50000000u && cr.max_rx_bps == 150000000u);

    build_qmi_ok_hdr(buf, &off, 16u, QMI_WDS_GET_CURRENT_CHANNEL_RATE);
    assert(qmi_tlv_add(buf, &off, sizeof(buf), 0x01u, cr16, 8u));
    len = qmi_msg_finish(buf, off);
    assert(qmi_wds_parse_channel_rate(buf, len, &cr, &err) && err == 0u);
    assert(cr.valid && cr.cur_tx_bps == 12345678u && cr.cur_rx_bps == 87654321u &&
           cr.max_tx_bps == 0u && cr.max_rx_bps == 0u);

    /* 7. End-to-end FSM polling + FgCellQmiStatus + FgCellHandoff + service-down reset */
    uint8_t ho[4096];
    memset(ho, 0, sizeof(ho));
    memset(&fake_modem, 0, sizeof(fake_modem));
    fake_modem.reject_v4_start = 1u;
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fake_qmi_lookup);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 1u, 0u, 0x2002u, 1);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 1u, 0u, 0x200bu, 1);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 1);
    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 1);
    fg_cell_set_enabled(1);
    pump_fsm(16u, 1500u);

    struct FgCellQmiStatus st;
    assert(fg_cell_qmi_status(&st));
    assert(st.rsrp_dbm == -92 && st.rsrq_db == -8 && st.snr_tenth_db == 160 && st.rssi_dbm == -69);
    assert(st.rf_band_valid == 1u && st.lte_band == 66u && st.lte_qmi_band == 161u &&
           st.lte_earfcn == 66786u && st.lte_dl_bw_tenths == 200u);
    assert(st.chan_rate_valid == 1u && st.wds_cur_tx_bps == 25000000u &&
           st.wds_cur_rx_bps == 75000000u && st.wds_max_tx_bps == 50000000u &&
           st.wds_max_rx_bps == 150000000u);

    fg_cell_publish_handoff((uintptr_t)ho);
    const struct FgCellHandoff *ch = (const struct FgCellHandoff *)(ho + FG_CELL_HANDOFF_OFFSET);
    assert(ch->rsrp_dbm == -92);
    assert((int8_t)(ch->rf_qual_diag & 0xffu) == -69);
    assert((int8_t)((ch->rf_qual_diag >> 8) & 0xffu) == -8);
    assert((int16_t)((ch->rf_qual_diag >> 16) & 0xffffu) == 160);
    assert((ch->lte_band_info & 0xffffu) == 66u);
    assert(((ch->lte_band_info >> 16) & 0xffffu) == 161u);
    assert((ch->lte_bw_flags & 0xffu) == 200u);
    assert((ch->lte_bw_flags & (3u << 8)) == (3u << 8));
    assert(ch->lte_earfcn == 66786u);
    assert(ch->wds_cur_tx_bps == 25000000u && ch->wds_cur_rx_bps == 75000000u &&
           ch->wds_max_tx_bps == 50000000u && ch->wds_max_rx_bps == 150000000u);

    fg_cell_qmi_on_service(QMI_SVC_WDS, 1u, 0u, 0x2001u, 0);
    assert(fg_cell_qmi_status(&st) && !st.chan_rate_valid && st.wds_cur_rx_bps == 0u);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 1u, 0u, 0x2003u, 0);
    assert(fg_cell_qmi_status(&st) && !st.rf_band_valid && st.lte_band == 0u && st.lte_earfcn == 0u);
}

static void test_smem_crash_611_and_ssr_teardown(void)
{
    /* 1. Verify SMEM v12 TOC lookup finds both uncached item 421 and cached item 611 (descending). */
    enum { SMEM_SZ = 0x200000u, TOC_OFF = 0x1ff000u, PRT_OFF = 0x030000u, PRT_SZ = 0x010000u };
    uint8_t *smem = (uint8_t *)calloc(1u, SMEM_SZ);
    assert(smem != 0);

    uint8_t *toc = smem + TOC_OFF;
    put_le32(toc + 0u, 0x434f5424u); /* "$TOC" */
    put_le32(toc + 4u, 1u);
    put_le32(toc + 8u, 1u);
    uint8_t *te = toc + 32u;
    put_le32(te + 0u, PRT_OFF);
    put_le32(te + 4u, PRT_SZ);
    put_le32(te + 8u, 0u);
    put_le32(te + 12u, 0x00010000u); /* APPS-MPSS */
    put_le32(te + 16u, 64u);         /* 64-byte cacheline */

    uint8_t *prt = smem + PRT_OFF;
    put_le32(prt + 0u, 0x54525024u); /* "$PRT" */
    put_le32(prt + 4u, 0x00010000u);
    put_le32(prt + 8u, PRT_SZ);

    /* Uncached item 421 at offset 32. */
    static const char s421[] = "rflm_diag_error.cc:323:RFLM fatal err - see rflm_diag_error_info";
    uint32_t l421 = (uint32_t)((sizeof(s421) + 7u) & ~7u);
    put_le32(prt + 32u + 0u, (421u << 16) | 0xa5a5u);
    put_le32(prt + 32u + 4u, l421);
    put_le32(prt + 32u + 8u, l421 - (uint32_t)sizeof(s421));
    memcpy(prt + 32u + 16u, s421, sizeof(s421));
    put_le32(prt + 12u, 32u + 16u + l421); /* offset_free_uncached */

    /* Cached items descending from PRT_SZ with 64-byte aligned headers: item 610 then item 611. */
    uint32_t cpos = PRT_SZ - 64u;
    uint32_t c610_len = 128u;
    put_le32(prt + cpos + 0u, (610u << 16) | 0xa5a5u);
    put_le32(prt + cpos + 4u, c610_len);
    put_le32(prt + cpos + 8u, 0u);
    cpos -= c610_len + 64u;

    static const char s611[] =
        "err_smem_ver: 1\n"
        "EF:rflm_diag_error.cc:323:DM handle exhausted id=0x19\n"
        "Registers:\nSP=0x4c102000\nFP=0x4c102040\nPC=0xc0e1e818\nSSR=0x00000007\nBADVA=0x0\nLR=0xc0e1e900\n"
        "StackDump: 0xdeadbeef 0xcafebabe\n";
    uint32_t c611_len = (uint32_t)((sizeof(s611) + 63u) & ~63u);
    put_le32(prt + cpos + 0u, (611u << 16) | 0xa5a5u);
    put_le32(prt + cpos + 4u, c611_len);
    put_le32(prt + cpos + 8u, c611_len - (uint32_t)sizeof(s611));
    memcpy(prt + (cpos - c611_len), s611, sizeof(s611));
    put_le32(prt + 16u, cpos - c611_len); /* offset_free_cached */

    char buf[192];
    unsigned raw_len = 0u, cached = 99u;
    assert(fg_smem_lookup_crash_item_test(smem, 421u, buf, sizeof(buf), &raw_len, &cached) == 1);
    assert(cached == 0u && strcmp(buf, s421) == 0);

    assert(fg_smem_lookup_crash_item_test(smem, 611u, buf, sizeof(buf), &raw_len, &cached) == 1);
    assert(cached == 1u && raw_len == sizeof(s611));
    assert(strstr(buf, "EF:rflm_diag_error.cc:323:DM handle exhausted id=0x19") != 0);
    assert(strstr(buf, "| Registers: SP=0x4c102000") != 0);
    assert(strstr(buf, "PC=0xc0e1e818") != 0);
    assert(strstr(buf, "| StackDump") != 0);
    free(smem);

    /* 2. Verify SMP2P fatal teardown clears QRTR servers, resets QMI to ERROR, and stops QMI TX. */
    fg_modem_reset_fatal_test();
    memset(&fake_modem, 0, sizeof(fake_modem));
    fg_cell_qmi_reset();
    fg_cell_qmi_set_transport(fake_qmi_send, fg_qrtr_service_lookup);

    uint8_t qrtr_frame[64];
    static const struct { uint32_t svc; uint32_t port; } svcs[] = {
        { QMI_SVC_DMS, 0x2002u },
        { QMI_SVC_UIM, 0x200bu },
        { QMI_SVC_NAS, 0x2003u },
        { QMI_SVC_WDS, 0x2001u },
    };
    for (unsigned i = 0u; i < 4u; ++i) {
        unsigned qf = build_qrtr_ctrl_server(qrtr_frame, 4u, svcs[i].svc, 1u, 0u, svcs[i].port);
        fg_qrtr_dispatch_test_frame(qrtr_frame, qf, test_logger);
    }
    unsigned lk_node = 0u, lk_port = 0u, lk_inst = 0u;
    assert(fg_qrtr_service_lookup(QMI_SVC_WDS, &lk_node, &lk_port, &lk_inst) == 1);
    fg_cell_set_enabled(1);
    pump_fsm(12u, 2000u);

    struct FgCellQmiStatus st_pre;
    assert(fg_cell_qmi_status(&st_pre) && st_pre.wds_up != 0u && st_pre.state == FG_CELL_STATE_ONLINE);
    uint32_t tx_before = st_pre.qmi_tx_count;

    uint32_t rx_words[85];
    memset(rx_words, 0, sizeof(rx_words));
    rx_words[0] = 0x504d5324u;
    rx_words[1] = 1u;
    rx_words[2] = 1u << 16;
    rx_words[3] = (1u << 16) | 16u;
    rx_words[5] = 0x76616c73u; /* "slave-kernel" */
    rx_words[6] = 0x656b2d65u;
    rx_words[7] = 0x6c656e72u;
    rx_words[8] = 0u;
    rx_words[9] = 0x7u;        /* bit 0 fatal ERR_FATAL */
    struct FgWlanHandoff st_ho;
    memset(&st_ho, 0, sizeof(st_ho));
    st_ho.modem_sampled = 1u;
    st_ho.modem_state = 0x6u;
    fg_smp2p_scan_peer_words(rx_words, sizeof(rx_words), &st_ho);

    assert(st_ho.modem_changes == 1u && st_ho.modem_state == 0x7u);
    assert(fg_qrtr_service_lookup(QMI_SVC_WDS, &lk_node, &lk_port, &lk_inst) == 0);
    assert(fg_qrtr_service_lookup(QMI_SVC_DMS, &lk_node, &lk_port, &lk_inst) == 0);
    assert(fg_qrtr_service_lookup(QMI_SVC_NAS, &lk_node, &lk_port, &lk_inst) == 0);

    struct FgCellQmiStatus st_post;
    assert(fg_cell_qmi_status(&st_post));
    assert(st_post.state == FG_CELL_STATE_ERROR);
    assert(st_post.wds_up == 0u && st_post.nas_registered == 0u &&
           st_post.ipv4_addr == 0u && st_post.rf_band_valid == 0u);
    fg_cell_qmi_tick(mock_time_ms + 5000u);
    assert(fg_cell_qmi_status(&st_post) && st_post.qmi_tx_count == tx_before);

    struct FgCrashDiagHandoff cr;
    fg_modem_crash_diag_copy(&cr);
    assert(cr.magic == FG_CRASH_DIAG_HANDOFF_MAGIC && (cr.flags & FG_CRASH_FLAG_SMP2P_FATAL) != 0u);

    fg_modem_reset_fatal_test();
    fg_cell_qmi_reset();
}

int main(void)
{
    test_glink_reassembly();
    test_qrtr_registry_and_routing();
    test_tftp_ram_and_memshare();
    test_radio_log_ring();
    test_smp2p_ipa_clock_handoff();
    test_qmi_codecs_and_sim_decoders();
    test_qmi_fsm_end_to_end();
    test_rfs_preseed_ext4_and_tftp_ro();
    test_tftp_slot_reclaim_unlink_error5_and_rsize0();
    test_dms_ext_tlvs_tftp_miss_and_rw_snippets();
    test_fsg_ro_preseed_and_tftp();
    test_dms_cap_modem_preseed_and_diag();
    test_bearer_generation_and_poll();
    test_nas_rf_band_and_wds_channel_rate();
    test_smem_crash_611_and_ssr_teardown();
    puts("test_cellular_qmi: all assertions passed");
    return 0;
}
