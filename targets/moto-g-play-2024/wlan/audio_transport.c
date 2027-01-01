/* Radio owns the Qualcomm SMEM and APCS doorbell. Audio can queue only PCM
 * block lengths; all DSP commands, handles and IOVAs originate here. */
#include <stdint.h>
#define APCS_IPC 0x0f111008ul
#define FOGONA_AUDIO_RUNTIME
#include "../audio_glink.h"
#include "../ssc_wire.h"
#include "../fastrpc_vfs.h"
static void codec_wait_us(unsigned us)
{
    unsigned long until = read_counter() + read_cntfrq() * us / 1000000;
    while (read_counter() < until) {}
}
#include "../wcd937x.h"
#include "../headphone.h"
#include "../microphone.h"

static int fg_ipcrtr_send(volatile uint32_t *ctrl, struct Item tx,
                          unsigned *credits, unsigned *sizes, unsigned *count,
                          unsigned *sent_ids, unsigned *sent_sizes, unsigned *sent_cnt, unsigned sent_cap,
                          unsigned dst_node, unsigned dst_port,
                          unsigned qtype, unsigned src_port,
                          const uint8_t *data, unsigned bytes)
{
    uint32_t frame[520];
    unsigned padded = (bytes + 3u) & ~3u;
    if (padded > 2000u) return 0;
    unsigned total = 32u + padded;
    int slot = -1;
    for (unsigned i = 0; i < *count; ++i) {
        if (sizes[i] >= total) {
            slot = (int)i;
            break;
        }
    }
    if (slot < 0) return 0;

    for (unsigned i = 0; i < (40u + padded) / 4u; ++i) frame[i] = 0;
    frame[0] = total;
    frame[1] = 0;
    frame[2] = 1u; /* QRTR v1 */
    frame[3] = qtype;
    frame[4] = 1u; /* AP node */
    frame[5] = src_port;
    frame[6] = 0u;
    frame[7] = bytes;
    frame[8] = dst_node;
    frame[9] = dst_port;
    for (unsigned i = 0; i < bytes; ++i)
        frame[10u + i / 4u] |= (uint32_t)data[i] << (8u * (i & 3u));

    unsigned id = credits[slot], sz = sizes[slot];
    if (!send_frame(ctrl, tx, (ADSP_IPCRTR_CHANNEL << 16) | GLINK_DATA, id, frame, 10u + padded / 4u))
        return 0;
    credits[slot] = credits[--(*count)];
    sizes[slot] = sizes[*count];
    if (*sent_cnt < sent_cap) {
        sent_ids[*sent_cnt] = id;
        sent_sizes[*sent_cnt] = sz;
        ++(*sent_cnt);
    }
    return 1;
}

enum {
    FASTRPC_VA_BASE   = 0xc6940000u,
    FASTRPC_HANDLE_PG = 1u,
    FASTRPC_HANDLE_LISTENER = 3u,
};
#define FASTRPC_IOVA_BASE 0x0000000380000000ull

static inline void rpc_w32(uintptr_t a, uint32_t v) { *(volatile uint32_t *)a = v; }
static inline uint32_t rpc_r32(uintptr_t a) { return *(volatile uint32_t *)a; }
static inline void rpc_w64(uintptr_t a, uint64_t v) { *(volatile uint64_t *)a = v; }

static void rpc_zero(uintptr_t a, unsigned bytes)
{
    for (unsigned i = 0; i < bytes; i += 4u) rpc_w32(a + i, 0u);
}

static unsigned rpc_pack_invoke(unsigned page_off, uint32_t sc,
                                const uint32_t *lens, const void *in0, const void *in1,
                                unsigned in1_dma_off, unsigned out3_dma_off,
                                unsigned *out2_off, unsigned *out3_off)
{
    unsigned inbufs = (sc >> 16) & 0xffu;
    unsigned outbufs = (sc >> 8) & 0xffu;
    unsigned nargs = inbufs + outbufs;
    uintptr_t va = (uintptr_t)(FASTRPC_VA_BASE + page_off);
    uint64_t iova = (uint64_t)(FASTRPC_IOVA_BASE + page_off);
    rpc_zero(va, 4096u);

    unsigned list_off = 16u * nargs;
    unsigned pages_off = list_off + 8u * nargs;
    unsigned metalen = pages_off + 16u * nargs + 484u;
    unsigned cur = (metalen + 127u) & ~127u;
    if (out2_off) *out2_off = 0;
    if (out3_off) *out3_off = 0;

    for (unsigned k = 0; k < nargs; ++k) {
        uint32_t l = lens[k];
        if (!l) {
            rpc_w64(va + 16u * k, 0ull);
            rpc_w64(va + 16u * k + 8u, 0ull);
            rpc_w32(va + list_off + 8u * k, 0u);
            rpc_w32(va + list_off + 8u * k + 4u, k);
            continue;
        }
        unsigned ext_off = (k == 1u) ? in1_dma_off : (k == 3u) ? out3_dma_off : 0u;
        if (ext_off) {
            uint64_t ext_iova = (uint64_t)(FASTRPC_IOVA_BASE + ext_off);
            rpc_w64(va + 16u * k, ext_iova);
            rpc_w64(va + 16u * k + 8u, (uint64_t)l);
            rpc_w32(va + list_off + 8u * k, 1u);
            rpc_w32(va + list_off + 8u * k + 4u, k);
            rpc_w64(va + pages_off + 16u * k, ext_iova & ~4095ull);
            rpc_w64(va + pages_off + 16u * k + 8u, (uint64_t)((l + (ext_off & 4095u) + 4095u) & ~4095u));
            if (k == 3u && out3_off) *out3_off = ext_off;
            continue;
        }
        rpc_w64(va + 16u * k, iova + cur);
        rpc_w64(va + 16u * k + 8u, (uint64_t)l);
        rpc_w32(va + list_off + 8u * k, 1u);
        rpc_w32(va + list_off + 8u * k + 4u, k);
        rpc_w64(va + pages_off + 16u * k, iova + (cur & ~4095u));
        rpc_w64(va + pages_off + 16u * k + 8u, (uint64_t)((l + (cur & 4095u) + 4095u) & ~4095u));
        const uint8_t *src = (k == 0) ? (const uint8_t *)in0 : (k == 1) ? (const uint8_t *)in1 : 0;
        if (src) {
            for (unsigned b = 0; b < l; ++b) *(volatile uint8_t *)(va + cur + b) = src[b];
        }
        if (k == 2 && out2_off) *out2_off = cur;
        if (k == 3 && out3_off) *out3_off = cur;
        cur = (cur + l + 127u) & ~127u;
    }
    fence();
    return 4096u;
}

static int fg_has_ci(const char *hay, const char *needle)
{
    for (unsigned i = 0; hay[i]; ++i) {
        unsigned j = 0;
        while (needle[j]) {
            char a = hay[i + j], b = needle[j];
            if (a >= 'A' && a <= 'Z') a = (char)(a + ('a' - 'A'));
            if (b >= 'A' && b <= 'Z') b = (char)(b + ('a' - 'A'));
            if (!a || a != b) break;
            ++j;
        }
        if (!needle[j]) return 1;
    }
    return 0;
}

static size_t qmi_append_jumbo(uint8_t *qpkt, size_t qlen, size_t cap)
{
    if (!qlen || qlen + 4u > cap) return qlen;
    uint16_t blen = (uint16_t)qpkt[5] | ((uint16_t)qpkt[6] << 8);
    blen = (uint16_t)(blen + 4u);
    qpkt[5] = (uint8_t)(blen & 0xffu);
    qpkt[6] = (uint8_t)(blen >> 8);
    qpkt[qlen]     = 0x10u; /* TLV 0x10: use_jumbo_report */
    qpkt[qlen + 1] = 0x01u;
    qpkt[qlen + 2] = 0x00u;
    qpkt[qlen + 3] = 0x01u;
    return qlen + 4u;
}

static size_t encode_attr_qmi_req(uint8_t *qpkt, size_t cap, uint16_t txn, const struct ssc_suid *suid)
{
    uint8_t pb[40];
    size_t n = 0u;
    pb[n++] = 0x0au; pb[n++] = 18u;
    pb[n++] = 0x09u;
    for (unsigned k = 0; k < 8u; ++k) pb[n++] = (uint8_t)(suid->low >> (8u * k));
    pb[n++] = 0x11u;
    for (unsigned k = 0; k < 8u; ++k) pb[n++] = (uint8_t)(suid->high >> (8u * k));
    pb[n++] = 0x15u; pb[n++] = 1u; pb[n++] = 0u; pb[n++] = 0u; pb[n++] = 0u; /* ATTR_REQ */
    pb[n++] = 0x1au; pb[n++] = 4u; pb[n++] = 0x08u; pb[n++] = 1u; pb[n++] = 0x10u; pb[n++] = 0u;
    pb[n++] = 0x22u; pb[n++] = 0u; /* empty sns_std_request */
    pb[n++] = 0x38u; pb[n++] = 1u; /* SNS_TECH_SENSORS */
    size_t qlen = sns_qmi_encode_client_req(qpkt, cap, txn, pb, n);
    return qmi_append_jumbo(qpkt, qlen, cap);
}

static int fg_fastrpc_send(volatile uint32_t *ctrl, struct Item tx,
                           unsigned *credits, unsigned *sizes, unsigned *count,
                           unsigned *sent_ids, unsigned *sent_sizes, unsigned *sent_cnt, unsigned sent_cap,
                           uint32_t pid, uint32_t tid, uint64_t ctx,
                           uint32_t handle, uint32_t sc, uint64_t iova, uint64_t page_bytes)
{
    int slot = -1;
    for (unsigned i = 0; i < *count; ++i) {
        if (sizes[i] >= 40u) {
            slot = (int)i;
            break;
        }
    }
    if (slot < 0) return 0;

    uint32_t frame[12];
    frame[0] = 40u;
    frame[1] = 0u;
    frame[2] = pid;
    frame[3] = tid;
    frame[4] = (uint32_t)ctx;
    frame[5] = (uint32_t)(ctx >> 32);
    frame[6] = handle;
    frame[7] = sc;
    frame[8] = (uint32_t)iova;
    frame[9] = (uint32_t)(iova >> 32);
    frame[10] = (uint32_t)page_bytes;
    frame[11] = (uint32_t)(page_bytes >> 32);

    unsigned id = credits[slot], sz = sizes[slot];
    if (!send_frame(ctrl, tx, (ADSP_FASTRPC_CHANNEL << 16) | GLINK_DATA, id, frame, 12u))
        return 0;
    credits[slot] = credits[--(*count)];
    sizes[slot] = sizes[*count];
    if (*sent_cnt < sent_cap) {
        sent_ids[*sent_cnt] = id;
        sent_sizes[*sent_cnt] = sz;
        ++(*sent_cnt);
    }
    return 1;
}

void fg_audio_poll(void)
{
    struct FgAudioLink *link = FG_AUDIO_LINK;
    if (link->ready != FG_AUDIO_READY) return;
    volatile uint32_t *q = word(FG_RADIO_AUDIO_CONTROL_VA);
    volatile struct FgWlanHandoff *stats = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    volatile struct FgAccelSample *accel = FG_ACCEL_SAMPLE;
    enum {
        AUDIO_SLOTS = 8u,
        AUDIO_BLOCK = 1024u,
        AUDIO_SLOT_BYTES = 4096u,
        AUDIO_MAX_INFLIGHT = 3u,
    };
    static unsigned sent, requested, sent_count, sent_intents[32];
    static unsigned long deadline;
    static unsigned long next_jack;
    static unsigned sns_inited, ipcrtr_remote, ipcrtr_acked, ipcrtr_hello_sent, ipcrtr_hello_rx;
    static unsigned fastrpc_remote, fastrpc_acked, qrtr_rx_cnt, qrtr_svc_cnt;
    static unsigned sns_node, sns_port, sns_found, suid_req_sent, suid_ready, stream_req_sent;
    static unsigned long next_suid_tick;
    static unsigned ip_skip_cnt, qother_cnt, rpc_rx_cnt, rpc_last_op, rpc_last_sz;
    static unsigned ip_intent_req, ip_rx_done_cnt, ip_rx_reuse_cnt, suid_req_cnt;
    static unsigned ip_rx_next_id, ip_intent_rx_cnt, attr_req_sent, attr_state, attr_len, attr_resp;
    static unsigned stream_port_rx_cnt, chip_kind, resume_tx_cnt;
    static unsigned pending_resume, pending_resume_node, pending_resume_port, pending_resume_local;
    static char chip_name[24];
    static uint32_t qmi_last_meta, qmi_last_qsize, qmi_last_w0, qmi_last_w1, qmi_resp_word, qmi_ind_word, skip_last_meta;
    static unsigned rpc_intent_req, rpc_stage, rpc_rsp_cnt, rpc_last_ret, rpc_next_o2, rpc_next_o3;
    static unsigned rpc_open_o2, rpc_open_o3, rpc_dl_handle, rpc_open_sent, rpc_reg_sent, rpc_next_done;
    static unsigned rpc_prev_ctx, rpc_prev_res, rpc_prev_out_len, rpc_next_inflight;
    static unsigned rpc_getin_inflight, rpc_getin_o1, rpc_getin_o2;
    static uint32_t rpc_req_ctx, rpc_req_handle, rpc_req_sc, rpc_req_inlen;
    static struct fastrpc_vfs vfs;
    static struct ssc_suid accel_suid;
    static struct ssc_accel_binding accel_binding;
    static unsigned ip_credits[16], ip_credit_sizes[16], ip_credit_cnt;
    static unsigned ip_sent_ids[16], ip_sent_sizes[16], ip_sent_cnt;
    static unsigned rpc_credits[8], rpc_credit_sizes[8], rpc_credit_cnt;
    static unsigned rpc_sent_ids[8], rpc_sent_sizes[8], rpc_sent_cnt;

    if (!sns_inited) {
        sns_inited = 1;
        accel->magic = FG_ACCEL_MAGIC;
        accel->state = 2; /* discovering ADSP GLINK/QRTR */
        accel->chip_id = 0x0400;
        accel->seq = 0;
        accel->x_um_s2 = accel->y_um_s2 = accel->z_um_s2 = 0;
        for (unsigned i = 0; i < 16; ++i) accel->qrtr_svcs[i] = 0;
        fastrpc_vfs_init(&vfs, (volatile uint8_t *)(uintptr_t)(FASTRPC_VA_BASE + 0x10000u), 0x30000u);
        rpc_prev_ctx = 0u;
        rpc_prev_res = 0xffffffffu;
        rpc_prev_out_len = 0u;
        ipcrtr_remote = link->ipcrtr_remote;
        fastrpc_remote = link->fastrpc_remote;
        if (fg_glink_open_name(link->ctrl, link->tx, ADSP_IPCRTR_CHANNEL, "IPCRTR")) {
            for (unsigned id = 1; id <= 8; ++id)
                fg_glink_advertise_ch(link->ctrl, link->tx, ADSP_IPCRTR_CHANNEL, QRTR_INTENT_BYTES, id);
            fg_glink_advertise_ch(link->ctrl, link->tx, ADSP_IPCRTR_CHANNEL, 4096u, 9u);
            fg_glink_advertise_ch(link->ctrl, link->tx, ADSP_IPCRTR_CHANNEL, 4096u, 10u);
            ip_rx_next_id = 10u;
        }
        if (fg_glink_open_name(link->ctrl, link->tx, ADSP_FASTRPC_CHANNEL, "fastrpcglink-apps-dsp")) {
            for (unsigned id = 1; id <= 4; ++id)
                fg_glink_advertise_ch(link->ctrl, link->tx, ADSP_FASTRPC_CHANNEL, QRTR_INTENT_BYTES, id);
        }
    }
    static struct mic_jack jack;
    static unsigned mic_epoch, mic_active, mic_pending, mic_slot, mic_token, mic_generation;
    if ((stats->codec_ready & 2) && read_counter() >= next_jack) {
        stats->jack_sample = mic_jack_poll(&jack, mic_active && (mic_epoch & FG_HEADSET_MIC));
        unsigned irq0 = 0, irq1 = 0, irq2 = 0;
        wcd_read(0x346e, &irq0);
        wcd_read(0x346f, &irq1);
        wcd_read(0x3470, &irq2);
        stats->hp_wcd_irq = irq0 | irq1 << 8 | irq2 << 16;
        unsigned changes = 0, ones = 0, previous = *word(0x0a7c5004) & 1;
        for (unsigned i = 0; i < 512; i++) {
            unsigned sample = *word(0x0a7c5004) & 1;
            ones += sample;
            changes += previous != sample;
            previous = sample;
        }
        stats->hp_lane = changes << 16 | ones;
        if (q[17]) {
            unsigned high = 0, edges = 0, last = *word(0x0a7c1004) & 1;
            for (unsigned i = 0; i < 512; i++) {
                unsigned bit = *word(0x0a7c1004) & 1;
                edges += last != bit;
                high += bit;
                last = bit;
            }
            stats->mic_lane = edges << 16 | high;
        }
        next_jack = read_counter() + read_cntfrq() / 5;
    }
    q[14] = stats->jack_sample | (jack.present ? FG_HEADSET_MIC : 0);
    unsigned want_hp = q[15] && (q[14] & 0x110) == 0x100;
    static unsigned hp_on, hp_attempted;
    if (want_hp != hp_attempted) {
        hp_attempted = want_hp;
        if (want_hp) {
            hp_on = headphone_on();
            if (!hp_on) headphone_off();
        } else {
            headphone_off();
            hp_on = 0;
        }
        stats->headphone_on = hp_on;
    }
    static unsigned long mic_deadline;
    enum { STOPPED, PREPARED, RUNNING };
    static unsigned graph_state = PREPARED, graph_op, graph_token, failed_epoch;
    static unsigned long graph_deadline;
    unsigned want_mic = q[17];
    if ((want_mic & FG_HEADSET_MIC) && !jack.present) want_mic = 0;
    if (mic_pending && read_counter() > mic_deadline) {
        stats->mic_error = 2;
        failed_epoch = mic_generation;
    }
    if (graph_op && read_counter() > graph_deadline) {
        if (mic_active) microphone_off();
        mic_active = 0;
        failed_epoch = mic_epoch;
        stats->mic_error = 4;
    }
    if (want_mic && want_mic != failed_epoch && !mic_active && !graph_op && !mic_pending) {
        mic_epoch = want_mic;
        mic_active = microphone_on(want_mic & FG_HEADSET_MIC, stats->codec_ready & FG_CODEC_SMIC5_DIV4);
        if (!mic_active) {
            failed_epoch = mic_epoch;
            microphone_off();
            stats->mic_error = 1;
        } else stats->mic_error = 0;
    }
    if ((want_mic & FG_HEADSET_MIC) && failed_epoch == want_mic) {
        /* Let Audio request the phone mic. Never change a generation's source. */
        jack.present = 0;
        jack.probes = MIC_JACK_PROBES;
        q[14] = stats->jack_sample;
    }
    q[25] = stats->audio_request;
    fence();
    q[24] = stats->audio_serial;
    for (unsigned i = 0; i < 6; ++i) stats->mic_band[i] = q[26+i];
    stats->mic_peak = q[23];
    stats->mic_mode = q[22];
    stats->audio_volume = q[13];
    if (q[3]) return;
    if (((sent != q[2]) || requested) && read_counter() > deadline) goto invalid;
    volatile uint32_t *ctrl = link->ctrl;
    struct Item rx = link->rx, tx = link->tx;
    for (unsigned n = 0; n < 32; ++n) {
        unsigned head = ctrl[RX_HEAD], tail = ctrl[RX_TAIL];
        if (head == tail) break;
        if ((head | tail) & 7 || head >= rx.size || tail >= rx.size) goto invalid;
        unsigned used = (head + rx.size - tail) % rx.size, len = 8;
        fence();
        unsigned hdr = peek(rx, tail), op = hdr & 65535, val = peek(rx, tail + 4);
        unsigned ch = hdr >> 16;
        if (op == GLINK_OPEN) {
            unsigned nlen = val & 65535u;
            if (nlen == 0 || nlen > 32) goto invalid;
            len += (nlen + 7u) & ~7u;
            if (used < len) break;
            unsigned body = (tail + 8) % rx.size;
            if (fg_glink_match_name(rx, body, nlen, "IPCRTR")) {
                ipcrtr_remote = ch;
                send(ctrl, tx, GLINK_OPEN_ACK, ch, 0);
            } else if (fg_glink_match_name(rx, body, nlen, "fastrpcglink-apps-dsp")) {
                fastrpc_remote = ch;
                send(ctrl, tx, GLINK_OPEN_ACK, ch, 0);
            }
        } else if (op == GLINK_OPEN_ACK) {
            if (ch == ADSP_IPCRTR_CHANNEL) ipcrtr_acked = 1;
            else if (ch == ADSP_FASTRPC_CHANNEL) fastrpc_acked = 1;
        } else if (op == GLINK_INTENT) {
            if (val > 256) goto invalid;
            len += 8 * val;
            if (used < len) break;
            if (ch == link->remote) {
                for (unsigned i = 0; i < val; ++i) {
                    if (peek(rx, tail + 8 + 8*i) >= 72 && link->count < 32) {
                        link->credits[link->count++] = peek(rx, tail + 12 + 8*i);
                        requested = 0;
                    }
                }
            } else if (ch == ipcrtr_remote) {
                ip_intent_req = 0u;
                for (unsigned i = 0; i < val && ip_credit_cnt < 16; ++i) {
                    unsigned sz = peek(rx, tail + 8 + 8*i);
                    if (sz >= 64) {
                        ip_credit_sizes[ip_credit_cnt] = sz;
                        ip_credits[ip_credit_cnt++] = peek(rx, tail + 12 + 8*i);
                    }
                }
            } else if (ch == fastrpc_remote) {
                for (unsigned i = 0; i < val && rpc_credit_cnt < 8; ++i) {
                    unsigned sz = peek(rx, tail + 8 + 8*i);
                    if (sz >= 64) {
                        rpc_credit_sizes[rpc_credit_cnt] = sz;
                        rpc_credits[rpc_credit_cnt++] = peek(rx, tail + 12 + 8*i);
                    }
                }
            }
        } else if (op == GLINK_DATA || op == GLINK_DATA_CONT) {
            if (used < 16) break;
            unsigned bytes = peek(rx, tail + 8);
            if (bytes > rx.size - 16) goto invalid;
            len = 16 + ((bytes + 7) & ~7u);
            if (used < len) break;
            unsigned left = peek(rx, tail + 12);
            if (ch == link->remote) {
                if (val < 1 || val > 4 || left || op == GLINK_DATA_CONT) goto invalid;
                if (bytes == 56 && peek(rx, tail+36) == 0x05001004 && sent != q[2] &&
                    peek(rx, tail+32) == q[2] + 1u) {
                    unsigned slot = q[2] % AUDIO_SLOTS;
                    if (peek(rx, tail+48) != link->handle || peek(rx, tail+52) || peek(rx, tail+44) != 1 ||
                        peek(rx, tail+40) != 0x10000000u + slot * AUDIO_SLOT_BYTES) goto invalid;
                    stats->audio_frames += q[32 + slot];
                    q[48 + slot] = (unsigned)(read_counter() / (read_cntfrq()/16000));
                    q[58 + slot] = q[2]+1u;
                    static unsigned last_ack;
                    unsigned tick = q[48 + slot];
                    if (!last_ack || tick - last_ack > 8000u) {
                        fg_wifi_totals(stats)->voice_ack = (tick & 0xfffffu) | (q[32 + slot] << 20);
                    }
                    last_ack = tick;
                    unsigned peak = q[40 + slot];
                    if (peak > stats->audio_peak) stats->audio_peak = peak;
                    fence();
                    ++q[2];
                    if (sent != q[2]) deadline = read_counter() + 2 * read_cntfrq();
                }
                if (bytes == 32 && graph_op && peek(rx, tail+36) == 0x02001005 &&
                    peek(rx, tail+32) == graph_token && peek(rx, tail+40) == graph_op) {
                    unsigned status = peek(rx, tail+44);
                    if (status) {
                        failed_epoch = mic_epoch;
                        stats->mic_error = 0x100 | status;
                        if (mic_active) microphone_off();
                        mic_active = 0;
                    } else if (graph_op == 0x01001003) {
                        graph_state = STOPPED;
                        mic_pending = 0;
                        if (mic_active) microphone_off();
                        mic_active = 0;
                    } else graph_state = graph_op == 0x01001001 ? PREPARED : RUNNING;
                    graph_op = 0;
                }
                if (bytes == 80 && peek(rx, tail+36) == 0x05001005 && mic_pending &&
                    peek(rx, tail+32) == mic_token) {
                    unsigned size = peek(rx, tail+56);
                    mic_pending = 0;
                    if (peek(rx, tail+40) || peek(rx, tail+44) != 0x10010000 + mic_slot * 2048 ||
                        peek(rx, tail+48) != 1 || peek(rx, tail+52) != link->handle ||
                        !size || size > 2048 || (size & 1)) {
                        stats->mic_error = 3;
                        failed_epoch = mic_generation;
                    } else if (mic_active && mic_generation == want_mic && failed_epoch != mic_generation) {
                        q[20 + mic_slot] = size / 2;
                        q[56 + mic_slot] = (unsigned)(read_counter() / (read_cntfrq()/16000));
                        q[66 + mic_slot] = mic_generation;
                        fence();
                        ++q[18];
                        stats->mic_frames += size / 2;
                    }
                }
                /* Reuse the local receive intent with a single atomic TX frame. */
                if (!send(ctrl, tx, GLINK_RX_DONE_REUSE, QRTR_CHANNEL, val)) goto invalid;
            } else if (ch == ipcrtr_remote) {
                if (op == GLINK_DATA && left == 0 && bytes >= 32 && bytes <= 4096 && peek(rx, tail + 16) == 1u) {
                    unsigned qtype = peek(rx, tail + 20);
                    unsigned qsrc_node = peek(rx, tail + 24);
                    unsigned qsrc_port = peek(rx, tail + 28);
                    unsigned qconfirm = peek(rx, tail + 32);
                    unsigned qsize = peek(rx, tail + 36);
                    unsigned qdst_port = peek(rx, tail + 44);
                    ++qrtr_rx_cnt;
                    if (qconfirm) {
                        const uint32_t resume[5] = { 7u, 1u, qdst_port, 0u, 0u };
                        if (fg_ipcrtr_send(ctrl, tx, ip_credits, ip_credit_sizes, &ip_credit_cnt,
                                           ip_sent_ids, ip_sent_sizes, &ip_sent_cnt, 16u,
                                           qsrc_node, qsrc_port, 7u, qdst_port,
                                           (const uint8_t *)resume, sizeof(resume))) {
                            ++resume_tx_cnt;
                        } else {
                            pending_resume_node = qsrc_node;
                            pending_resume_port = qsrc_port;
                            pending_resume_local = qdst_port;
                            pending_resume = 1u;
                        }
                    }
                    if (qtype == QRTR_HELLO) {
                        ipcrtr_hello_rx = 1;
                    } else if (qtype == QRTR_NEW_SERVER && bytes >= 52) {
                        unsigned qcmd = peek(rx, tail + 48);
                        unsigned qsvc = peek(rx, tail + 52);
                        unsigned qnode = peek(rx, tail + 60);
                        unsigned qport = peek(rx, tail + 64);
                        if (qcmd == QRTR_NEW_SERVER && qsvc) {
                            unsigned entry = (qsvc << 16) | (qport & 0xffffu);
                            int dup = 0;
                            for (unsigned k = 0; k < qrtr_svc_cnt; ++k)
                                if (accel->qrtr_svcs[k] == entry) dup = 1;
                            if (!dup && qrtr_svc_cnt < 7) accel->qrtr_svcs[qrtr_svc_cnt++] = entry;
                            if (qsvc == SNS_QMI_SVC_ID) {
                                sns_found = 1;
                                sns_node = qnode;
                                sns_port = qport;
                                if (accel->state < 3) accel->state = 3;
                            }
                        }
                    } else {
                        qmi_last_meta = ((++qother_cnt & 0xffu) << 24)
                                      | ((qtype & 0xfu) << 20)
                                      | ((qdst_port & 0xffu) << 12)
                                      | (qconfirm ? 0x800u : 0u)
                                      | (bytes & 0x7ffu);
                        qmi_last_qsize = qsize;
                        qmi_last_w0 = (bytes >= 36u) ? peek(rx, tail + 48u) : 0u;
                        qmi_last_w1 = (bytes >= 40u) ? peek(rx, tail + 52u) : 0u;
                        if (qdst_port == 0x5003u) ++stream_port_rx_cnt;
                        if (qtype == 1u &&
                            (qdst_port == 0x5001u || qdst_port == 0x5003u || qdst_port == 0x5004u) &&
                            qsize >= 7u && qsize <= bytes - 32u) {
                            uint8_t *qpkt = (uint8_t *)(uintptr_t)(FASTRPC_VA_BASE + 0x3000u);
                            for (unsigned i = 0; i < qsize; i += 4u) {
                                unsigned w = peek(rx, tail + 48u + i);
                                qpkt[i] = (uint8_t)(w & 0xffu);
                                if (i + 1 < qsize) qpkt[i + 1] = (uint8_t)(w >> 8);
                                if (i + 2 < qsize) qpkt[i + 2] = (uint8_t)(w >> 16);
                                if (i + 3 < qsize) qpkt[i + 3] = (uint8_t)(w >> 24);
                            }
                            uint16_t txn = 0, qerr = 0, mid = 0;
                            uint32_t sres = 0;
                            uint64_t cid = 0;
                            const uint8_t *pb_out = 0;
                            size_t pb_len = 0;
                            int rc_resp = sns_qmi_decode_resp(qpkt, qsize, &txn, &qerr, &sres, &cid);
                            if (qdst_port == 0x5004u) {
                                if (rc_resp == SSC_OK) {
                                    attr_resp = 0x80u | ((qerr || sres) ? 0x40u : 0u) | ((qerr ? qerr : sres) & 0x3fu);
                                    if (attr_state < 1u) attr_state = 1u;
                                } else if (sns_qmi_decode_ind(qpkt, qsize, &mid, &cid, &pb_out, &pb_len) == SSC_OK) {
                                    attr_len = (unsigned)pb_len;
                                    if (ssc_decode_attr_name(pb_out, pb_len, chip_name, sizeof(chip_name)) == SSC_OK) {
                                        if (fg_has_ci(chip_name, "stk83")) chip_kind = 1u;
                                        else if (fg_has_ci(chip_name, "lis2d")) chip_kind = 2u;
                                        else if (fg_has_ci(chip_name, "bma2x")) chip_kind = 3u;
                                        else chip_kind = 4u;
                                        accel->chip_id = (chip_kind << 8) | (accel->chip_id & 0xffu);
                                        fence();
                                        attr_state = 3u;
                                    } else {
                                        attr_state = 2u;
                                    }
                                }
                            } else if (rc_resp == SSC_OK) {
                                qmi_resp_word = 0x80000000u
                                              | ((uint32_t)qerr << 16)
                                              | ((uint32_t)(txn & 0xffu) << 8)
                                              | (sres & 0xffu);
                                if (qerr || sres) accel->state = 6;
                            } else {
                                int rc_ind = sns_qmi_decode_ind(qpkt, qsize, &mid, &cid, &pb_out, &pb_len);
                                if (rc_ind == SSC_OK) {
                                    if (!suid_ready && qdst_port == 0x5001u) {
                                        int rc = ssc_decode_suid_event(pb_out, pb_len, "accel", 5, &accel_suid);
                                        qmi_ind_word = 0x80000000u
                                                     | (((uint32_t)rc & 0xffu) << 20)
                                                     | ((uint32_t)pb_len & 0xfffffu);
                                        if (rc == SSC_OK) {
                                            suid_ready = 1;
                                            ssc_accel_bind(&accel_binding, &accel_suid, UINT64_MAX);
                                            accel->state = 5;
                                        }
                                    } else {
                                        struct ssc_accel_sample sample;
                                        unsigned evs = 0;
                                        int rc = ssc_decode_accel_events(&accel_binding, pb_out, pb_len,
                                                                         UINT64_MAX, &sample, &evs);
                                        if (rc == SSC_OK) {
                                            accel->x_um_s2 = sample.xyz_um_s2[0];
                                            accel->y_um_s2 = sample.xyz_um_s2[1];
                                            accel->z_um_s2 = sample.xyz_um_s2[2];
                                            accel->chip_id = ((chip_kind ? chip_kind : 4u) << 8) | (sample.status & 0xffu);
                                            accel->qrtr_svcs[11] = (uint32_t)sample.timestamp;
                                            fence();
                                            ++accel->seq;
                                            fence();
                                            accel->state = 1;
                                        } else if (rc != SSC_E_CONTROL) {
                                            qmi_ind_word = 0x80000000u
                                                         | (((uint32_t)rc & 0xffu) << 20)
                                                         | ((uint32_t)pb_len & 0xfffffu);
                                        }
                                    }
                                } else {
                                    qmi_ind_word = 0x40000000u
                                                 | (((uint32_t)rc_resp & 0xffu) << 8)
                                                 | ((uint32_t)rc_ind & 0xffu);
                                }
                            }
                            (void)qsrc_port;
                        }
                    }
                } else {
                    skip_last_meta = ((++ip_skip_cnt & 0xffu) << 24)
                                   | ((op & 0xfu) << 20)
                                   | (left ? 0x80000u : 0u)
                                   | (bytes & 0x7ffffu);
                }
                if (!send(ctrl, tx, GLINK_RX_DONE_REUSE, ADSP_IPCRTR_CHANNEL, val)) break;
            } else if (ch == fastrpc_remote) {
                ++rpc_rx_cnt;
                rpc_last_op = op;
                rpc_last_sz = bytes;
                if (op == GLINK_DATA && left == 0 && bytes >= 16u) {
                    fence();
                    uint32_t rctx = peek(rx, tail + 16u);
                    uint32_t rret = peek(rx, tail + 24u);
                    ++rpc_rsp_cnt;
                    rpc_last_ret = rret;
                    unsigned cidx = (rctx & ~0x3u) >> 6;
                    if (cidx == 1u && rpc_stage == 1u && rret == 0u) {
                        rpc_stage = 2u;
                    } else if (cidx == 2u && rpc_stage == 3u && rret == 0u) {
                        rpc_stage = 4u;
                    } else if (cidx == 3u) {
                        rpc_next_inflight = 0u;
                        rpc_next_done = 1u;
                        if (rret == 0u && rpc_next_o2) {
                            uintptr_t p2 = (uintptr_t)(FASTRPC_VA_BASE + 0x2000u);
                            uint32_t r_ctx = rpc_r32(p2 + rpc_next_o2);
                            uint32_t r_h   = rpc_r32(p2 + rpc_next_o2 + 4u);
                            uint32_t r_sc  = rpc_r32(p2 + rpc_next_o2 + 8u);
                            uint32_t r_len = rpc_r32(p2 + rpc_next_o2 + 12u);
                            if (r_len <= 8192u) {
                                uint32_t out_used = 0u;
                                int vrc = fastrpc_vfs_handle(
                                    &vfs, r_h, r_sc,
                                    (const uint8_t *)(uintptr_t)(FASTRPC_VA_BASE + 0xa000u), r_len,
                                    (uint8_t *)(uintptr_t)(FASTRPC_VA_BASE + 0x8000u), 8192u, &out_used);
                                rpc_prev_ctx = r_ctx;
                                rpc_prev_res = (uint32_t)vrc;
                                rpc_prev_out_len = out_used;
                            } else if (r_len <= 16384u) {
                                rpc_req_ctx = r_ctx;
                                rpc_req_handle = r_h;
                                rpc_req_sc = r_sc;
                                rpc_req_inlen = r_len;
                                rpc_getin_inflight = 1u;
                            } else {
                                rpc_prev_ctx = r_ctx;
                                rpc_prev_res = 14u;
                                rpc_prev_out_len = 0u;
                            }
                        }
                    } else if (cidx == 6u) {
                        rpc_getin_inflight = 0u;
                        if (rret == 0u) {
                            uint32_t out_used = 0u;
                            int vrc = fastrpc_vfs_handle(
                                &vfs, rpc_req_handle, rpc_req_sc,
                                (const uint8_t *)(uintptr_t)(FASTRPC_VA_BASE + 0xc000u), rpc_req_inlen,
                                (uint8_t *)(uintptr_t)(FASTRPC_VA_BASE + 0x8000u), 8192u, &out_used);
                            rpc_prev_ctx = rpc_req_ctx;
                            rpc_prev_res = (uint32_t)vrc;
                            rpc_prev_out_len = out_used;
                        } else {
                            rpc_prev_ctx = rpc_req_ctx;
                            rpc_prev_res = rret;
                            rpc_prev_out_len = 0u;
                        }
                    } else if (cidx == 4u && rret == 0u) {
                        uintptr_t p5 = (uintptr_t)(FASTRPC_VA_BASE + 0x5000u);
                        uint32_t h = rpc_r32(p5 + rpc_open_o2);
                        uint32_t derr = rpc_r32(p5 + rpc_open_o2 + 4u);
                        rpc_dl_handle = h;
                        if (!derr && h) rpc_open_sent = 2u;
                    } else if (cidx == 5u) {
                        rpc_reg_sent = 2u;
                    }
                }
                if (!send(ctrl, tx, GLINK_RX_DONE_REUSE, ADSP_FASTRPC_CHANNEL, val)) break;
            }
        } else if (op == GLINK_RX_DONE || op == GLINK_RX_DONE_REUSE) {
            if (ch == link->remote) {
                for (unsigned i = 0; i < sent_count; ++i) {
                    if (sent_intents[i] != val) continue;
                    sent_intents[i] = sent_intents[--sent_count];
                    if (op == GLINK_RX_DONE_REUSE && link->count < 32) link->credits[link->count++] = val;
                    break;
                }
            } else if (ch == ipcrtr_remote) {
                if (op == GLINK_RX_DONE_REUSE) ++ip_rx_reuse_cnt;
                else ++ip_rx_done_cnt;
                for (unsigned i = 0; i < ip_sent_cnt; ++i) {
                    if (ip_sent_ids[i] != val) continue;
                    unsigned sz = ip_sent_sizes[i];
                    ip_sent_ids[i] = ip_sent_ids[--ip_sent_cnt];
                    ip_sent_sizes[i] = ip_sent_sizes[ip_sent_cnt];
                    if (op == GLINK_RX_DONE_REUSE && ip_credit_cnt < 16) {
                        ip_credits[ip_credit_cnt] = val;
                        ip_credit_sizes[ip_credit_cnt++] = sz;
                    }
                    break;
                }
            } else if (ch == fastrpc_remote) {
                for (unsigned i = 0; i < rpc_sent_cnt; ++i) {
                    if (rpc_sent_ids[i] != val) continue;
                    unsigned sz = rpc_sent_sizes[i];
                    rpc_sent_ids[i] = rpc_sent_ids[--rpc_sent_cnt];
                    rpc_sent_sizes[i] = rpc_sent_sizes[rpc_sent_cnt];
                    if (op == GLINK_RX_DONE_REUSE && rpc_credit_cnt < 8) {
                        rpc_credits[rpc_credit_cnt] = val;
                        rpc_credit_sizes[rpc_credit_cnt++] = sz;
                    }
                    break;
                }
            }
        } else if (op == GLINK_INTENT_REQUEST) {
            unsigned ack_ch = ch == link->remote ? QRTR_CHANNEL
                            : ch == ipcrtr_remote ? ADSP_IPCRTR_CHANNEL
                            : ch == fastrpc_remote ? ADSP_FASTRPC_CHANNEL : 0;
            if (ack_ch && !send(ctrl, tx, GLINK_INTENT_REQUEST_ACK, ack_ch, 0)) break;
            if (ch == ipcrtr_remote && val > 0u) {
                ++ip_intent_rx_cnt;
                unsigned rsz = val <= rx.size - 32u ? val : rx.size - 32u;
                fg_glink_advertise_ch(ctrl, tx, ADSP_IPCRTR_CHANNEL, rsz, ++ip_rx_next_id);
            }
        } else if (op == GLINK_INTENT_REQUEST_ACK && !val) {
            if (ch == link->remote) requested = 0;
            else if (ch == ipcrtr_remote) ip_intent_req = 0;
        }
        else if (op != GLINK_READ_NOTIF && op != GLINK_INTENT_REQUEST_ACK &&
                 op != GLINK_RX_DONE && op != GLINK_RX_DONE_REUSE && op != GLINK_SIGNALS &&
                 op != GLINK_VERSION && op != GLINK_VERSION_ACK) goto invalid;
        fence();
        ctrl[RX_TAIL] = (tail + len) % rx.size;
        if (op == GLINK_READ_NOTIF) kick(8);
    }

    if (ipcrtr_acked && ipcrtr_remote && !ipcrtr_hello_sent) {
        const uint8_t hello_body[20] = {QRTR_HELLO, 0};
        if (fg_ipcrtr_send(ctrl, tx, ip_credits, ip_credit_sizes, &ip_credit_cnt,
                           ip_sent_ids, ip_sent_sizes, &ip_sent_cnt, 16u,
                           0u, 0xfffffffeu, QRTR_HELLO, 0xfffffffeu, hello_body, sizeof(hello_body)))
            ipcrtr_hello_sent = 1;
    }

    if (fastrpc_acked && fastrpc_remote) {
        if (!rpc_credit_cnt && !rpc_intent_req &&
            send(ctrl, tx, GLINK_INTENT_REQUEST, ADSP_FASTRPC_CHANNEL, 64u)) {
            rpc_intent_req = 1u;
        }
        if (rpc_stage == 0u && rpc_credit_cnt > 0u) {
            static const uint32_t lens0[1] = { 4u };
            static const uint32_t tgid_val[1] = { 100u };
            unsigned psz = rpc_pack_invoke(0u, 0x00010000u, lens0, tgid_val, 0, 0u, 0u, 0, 0);
            if (fg_fastrpc_send(ctrl, tx, rpc_credits, rpc_credit_sizes, &rpc_credit_cnt,
                                rpc_sent_ids, rpc_sent_sizes, &rpc_sent_cnt, 8u,
                                0u, 1u, (uint64_t)((1u << 6) | 2u),
                                FASTRPC_HANDLE_PG, 0x00010000u, FASTRPC_IOVA_BASE, psz)) {
                rpc_stage = 1u;
            }
        } else if (rpc_stage == 2u && rpc_credit_cnt > 0u) {
            unsigned psz = rpc_pack_invoke(0x1000u, 0x03000000u, 0, 0, 0, 0u, 0u, 0, 0);
            if (fg_fastrpc_send(ctrl, tx, rpc_credits, rpc_credit_sizes, &rpc_credit_cnt,
                                rpc_sent_ids, rpc_sent_sizes, &rpc_sent_cnt, 8u,
                                100u, 1u, (uint64_t)((2u << 6) | 2u),
                                FASTRPC_HANDLE_LISTENER, 0x03000000u, FASTRPC_IOVA_BASE + 0x1000u, psz)) {
                rpc_stage = 3u;
            }
        } else if (rpc_stage >= 4u) {
            if (rpc_stage == 4u) rpc_stage = 5u;
            if (!rpc_open_sent && rpc_credit_cnt > 0u) {
                static const uint32_t lens_open[4] = { 8u, 22u, 8u, 255u };
                static const uint32_t in0_open[2] = { 22u, 255u };
                static const char name_dl[22] = "adsp_default_listener";
                unsigned psz = rpc_pack_invoke(0x5000u, 0x00020200u, lens_open, in0_open, name_dl,
                                               0u, 0u, &rpc_open_o2, &rpc_open_o3);
                if (fg_fastrpc_send(ctrl, tx, rpc_credits, rpc_credit_sizes, &rpc_credit_cnt,
                                    rpc_sent_ids, rpc_sent_sizes, &rpc_sent_cnt, 8u,
                                    100u, 2u, (uint64_t)((4u << 6) | 2u),
                                    0u, 0x00020200u, FASTRPC_IOVA_BASE + 0x5000u, psz)) {
                    rpc_open_sent = 1u;
                }
            } else if (rpc_open_sent == 2u && !rpc_reg_sent && rpc_dl_handle && rpc_credit_cnt > 0u) {
                unsigned psz = rpc_pack_invoke(0x6000u, 0x00000000u, 0, 0, 0, 0u, 0u, 0, 0);
                if (fg_fastrpc_send(ctrl, tx, rpc_credits, rpc_credit_sizes, &rpc_credit_cnt,
                                    rpc_sent_ids, rpc_sent_sizes, &rpc_sent_cnt, 8u,
                                    100u, 2u, (uint64_t)((5u << 6) | 2u),
                                    rpc_dl_handle, 0x00000000u, FASTRPC_IOVA_BASE + 0x6000u, psz)) {
                    rpc_reg_sent = 1u;
                }
            }
            if (rpc_getin_inflight == 1u && rpc_credit_cnt > 0u) {
                uint32_t lens6[3] = { 12u, 16384u, 4u };
                uint32_t in6[3] = { rpc_req_ctx, 0u, 16384u };
                unsigned psz = rpc_pack_invoke(0x7000u, 0x05010200u, lens6, in6, 0,
                                               0xc000u, 0u, &rpc_getin_o1, &rpc_getin_o2);
                if (fg_fastrpc_send(ctrl, tx, rpc_credits, rpc_credit_sizes, &rpc_credit_cnt,
                                    rpc_sent_ids, rpc_sent_sizes, &rpc_sent_cnt, 8u,
                                    100u, 1u, (uint64_t)((6u << 6) | 2u),
                                    FASTRPC_HANDLE_LISTENER, 0x05010200u, FASTRPC_IOVA_BASE + 0x7000u, psz)) {
                    rpc_getin_inflight = 2u;
                }
            } else if (!rpc_next_inflight && !rpc_getin_inflight && rpc_credit_cnt > 0u) {
                uint32_t lens2[4] = { 16u, rpc_prev_out_len, 16u, 8192u };
                uint32_t in0[4] = { rpc_prev_ctx, rpc_prev_res, rpc_prev_out_len, 8192u };
                unsigned psz = rpc_pack_invoke(0x2000u, 0x04020200u, lens2, in0, 0,
                                               rpc_prev_out_len ? 0x8000u : 0u, 0xa000u,
                                               &rpc_next_o2, &rpc_next_o3);
                if (fg_fastrpc_send(ctrl, tx, rpc_credits, rpc_credit_sizes, &rpc_credit_cnt,
                                    rpc_sent_ids, rpc_sent_sizes, &rpc_sent_cnt, 8u,
                                    100u, 1u, (uint64_t)((3u << 6) | 2u),
                                    FASTRPC_HANDLE_LISTENER, 0x04020200u, FASTRPC_IOVA_BASE + 0x2000u, psz)) {
                    rpc_next_inflight = 1u;
                }
            }
        }
    }

    if (ipcrtr_acked && ipcrtr_remote && ipcrtr_hello_sent) {
        if (!ip_credit_cnt && !ip_intent_req &&
            send(ctrl, tx, GLINK_INTENT_REQUEST, ADSP_IPCRTR_CHANNEL, 256u)) {
            ip_intent_req = 1u;
        }
        if (pending_resume && ip_credit_cnt > 0u) {
            const uint32_t resume[5] = { 7u, 1u, pending_resume_local, 0u, 0u };
            if (fg_ipcrtr_send(ctrl, tx, ip_credits, ip_credit_sizes, &ip_credit_cnt,
                               ip_sent_ids, ip_sent_sizes, &ip_sent_cnt, 16u,
                               pending_resume_node, pending_resume_port, 7u, pending_resume_local,
                               (const uint8_t *)resume, sizeof(resume))) {
                ++resume_tx_cnt;
                pending_resume = 0u;
            }
        }
        if (sns_found && !suid_ready && (rpc_reg_sent == 2u || vfs.rev_calls >= 1500u) &&
            read_counter() >= next_suid_tick) {
            uint8_t pb[128], qpkt[256];
            size_t pb_len = 0;
            if (ssc_encode_suid_lookup_req(pb, sizeof(pb), &pb_len, "accel", 5, 0) == SSC_OK) {
                size_t qlen = sns_qmi_encode_client_req(qpkt, sizeof(qpkt), (uint16_t)(suid_req_cnt + 1u), pb, pb_len);
                if (qlen && fg_ipcrtr_send(ctrl, tx, ip_credits, ip_credit_sizes, &ip_credit_cnt,
                                           ip_sent_ids, ip_sent_sizes, &ip_sent_cnt, 16u,
                                           sns_node, sns_port, 1u, 0x5001u, qpkt, (unsigned)qlen)) {
                    ++suid_req_cnt;
                    suid_req_sent = 1u;
                    next_suid_tick = read_counter() + (suid_req_cnt < 32u ? read_cntfrq() : 5u * read_cntfrq());
                    if (accel->state < 4u) accel->state = 4u; /* SUID lookup sent */
                }
            }
        }
    }

    if (suid_ready && !stream_req_sent && !fg_radio_rest() && ip_credit_cnt > 0u) {
        uint8_t pb[128], qpkt[256];
        size_t pb_len = 0;
        /* Request 25.0 Hz (IEEE-754 0x41c80000) continuous accelerometer stream on clean port 0x5003. */
        if (ssc_encode_accel_stream_req(pb, sizeof(pb), &pb_len, &accel_suid, 0x41c80000u) == SSC_OK) {
            size_t qlen = sns_qmi_encode_client_req(qpkt, sizeof(qpkt), 0x200u, pb, pb_len);
            qlen = qmi_append_jumbo(qpkt, qlen, sizeof(qpkt));
            if (qlen && fg_ipcrtr_send(ctrl, tx, ip_credits, ip_credit_sizes, &ip_credit_cnt,
                                       ip_sent_ids, ip_sent_sizes, &ip_sent_cnt, 16u,
                                       sns_node, sns_port, 1u, 0x5003u, qpkt, (unsigned)qlen)) {
                stream_req_sent = 1;
            }
        }
    }
    /* The screen off: nobody turns the phone's picture then, and the stream keeps the DSP and the
     * sensor awake. The stream is asked for again, above, on the first pass after. */
    if (stream_req_sent && accel->state == 1u && fg_radio_rest() && ip_credit_cnt > 0u) {
        uint8_t pb[128], qpkt[256];
        size_t pb_len = 0;
        if (ssc_encode_stream_off_req(pb, sizeof(pb), &pb_len, &accel_suid) == SSC_OK) {
            size_t qlen = sns_qmi_encode_client_req(qpkt, sizeof(qpkt), 0x201u, pb, pb_len);
            qlen = qmi_append_jumbo(qpkt, qlen, sizeof(qpkt));
            if (qlen && fg_ipcrtr_send(ctrl, tx, ip_credits, ip_credit_sizes, &ip_credit_cnt,
                                       ip_sent_ids, ip_sent_sizes, &ip_sent_cnt, 16u,
                                       sns_node, sns_port, 1u, 0x5003u, qpkt, (unsigned)qlen)) {
                stream_req_sent = 0;
            }
        }
    }
    if (suid_ready && !attr_req_sent && ip_credit_cnt > 0u) {
        uint8_t qpkt[128];
        size_t qlen = encode_attr_qmi_req(qpkt, sizeof(qpkt), 0x300u, &accel_suid);
        if (qlen && fg_ipcrtr_send(ctrl, tx, ip_credits, ip_credit_sizes, &ip_credit_cnt,
                                   ip_sent_ids, ip_sent_sizes, &ip_sent_cnt, 16u,
                                   sns_node, sns_port, 1u, 0x5004u, qpkt, (unsigned)qlen)) {
            attr_req_sent = 1u;
        }
    }

    accel->diag = (ipcrtr_acked ? 1u : 0u)
                | (ipcrtr_remote ? 2u : 0u)
                | (ipcrtr_hello_sent ? 4u : 0u)
                | (sns_found ? 8u : 0u)
                | (fastrpc_acked ? 16u : 0u)
                | (fastrpc_remote ? 32u : 0u)
                | (suid_req_sent ? 64u : 0u)
                | (ipcrtr_hello_rx ? 128u : 0u)
                | ((sns_node & 0xfu) << 8)
                | (suid_ready ? (1u << 12) : 0u)
                | (stream_req_sent ? (1u << 13) : 0u)
                | ((rpc_stage & 0x3u) << 14)
                | ((sns_port & 0xffu) << 16)
                | ((qrtr_rx_cnt & 0xffu) << 24);
    accel->qrtr_svcs[7] = (ip_credit_cnt & 0xffu)
                        | ((ip_sent_cnt & 0xffu) << 8)
                        | ((suid_req_cnt & 0xffu) << 16)
                        | (((ip_rx_done_cnt + ip_rx_reuse_cnt) & 0xffu) << 24);
    if (accel->state != 1u) {
        accel->qrtr_svcs[8]  = qmi_last_meta;
        accel->qrtr_svcs[9]  = qmi_last_qsize;
        accel->qrtr_svcs[10] = qmi_last_w0;
        accel->qrtr_svcs[11] = qmi_last_w1;
        accel->qrtr_svcs[12] = qmi_ind_word;
        accel->qrtr_svcs[13] = qmi_resp_word;
        accel->qrtr_svcs[14] = (vfs.rev_calls & 0xffffu)
                             | ((rpc_rsp_cnt & 0xffu) << 16)
                             | ((attr_len & 0xffu) << 24);
        accel->qrtr_svcs[15] = ip_skip_cnt ? skip_last_meta
                             : ((rpc_stage & 3u)
                                | ((ip_intent_rx_cnt & 3u) << 2)
                                | ((attr_state & 0xfu) << 4)
                                | ((attr_resp & 0xffu) << 8)
                                | ((stream_port_rx_cnt & 0xffu) << 16)
                                | ((ip_rx_reuse_cnt & 0xffu) << 24));
    } else {
        accel->qrtr_svcs[13] = (resume_tx_cnt & 0xffffu)
                             | ((attr_state & 0xfu) << 16)
                             | ((attr_len & 0xfffu) << 20);
        if (chip_name[0]) {
            accel->qrtr_svcs[14] = (uint32_t)(uint8_t)chip_name[0]
                                 | ((uint32_t)(uint8_t)chip_name[1] << 8)
                                 | ((uint32_t)(uint8_t)chip_name[2] << 16)
                                 | ((uint32_t)(uint8_t)chip_name[3] << 24);
            accel->qrtr_svcs[15] = (uint32_t)(uint8_t)chip_name[4]
                                 | ((uint32_t)(uint8_t)chip_name[5] << 8)
                                 | ((uint32_t)(uint8_t)chip_name[6] << 16)
                                 | ((uint32_t)(uint8_t)chip_name[7] << 24);
        } else {
            accel->qrtr_svcs[14] = (uint32_t)accel_suid.low;
            accel->qrtr_svcs[15] = (uint32_t)accel_suid.high;
        }
    }
    fence();
    unsigned next_op = 0;
    unsigned keep = mic_active && want_mic == mic_epoch && want_mic != failed_epoch;
    if (keep && graph_state == STOPPED) next_op = 0x01001001;
    if (keep && graph_state == PREPARED) next_op = 0x01001002;
    if (!keep && graph_state == RUNNING && (!mic_pending || read_counter() > mic_deadline))
        next_op = 0x01001003;
    if (!keep && graph_state != RUNNING && !graph_op && mic_active) {
        microphone_off();
        mic_active = 0;
    }
    if (!graph_op && next_op && link->count && sent_count < 32) {
        unsigned token = 0xc0000000 | ((graph_token + 1) & 0x0fffffff);
        unsigned cmd[] = {72, 0, 0x4860, 0x302, 0x2003, 1, token, next_op,
            0, 0, 0, 32, 1, 0x08001005, 12, 0, 2, 0xb0000039, 0xb00000ce, 0};
        unsigned credit = link->credits[link->count - 1];
        if (send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA, credit, cmd, 20)) {
            sent_intents[sent_count++] = credit;
            --link->count;
            graph_op = next_op;
            graph_token = token;
            graph_deadline = read_counter() + 2 * read_cntfrq();
        }
    }
    if (keep && graph_state == RUNNING && !graph_op && !mic_pending && q[18] - q[19] < 2 && link->count && sent_count < 32) {
        mic_slot = q[18] % 2;
        ++mic_token;
        unsigned cmd[] = {56, 0, 0x3860, 0x302, 0x2003, 0x4547, mic_token, 0x0400100b,
            0x10010000 + mic_slot * 2048, 1, link->handle, 2048, 0, 0, 0, 0};
        unsigned credit = link->credits[link->count - 1];
        if (send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA, credit, cmd, 16)) {
            sent_intents[sent_count++] = credit;
            --link->count;
            mic_pending = 1;
            mic_generation = mic_epoch;
            mic_deadline = read_counter() + 2 * read_cntfrq();
        }
    }
    if ((next_op || (keep && !mic_pending)) && !link->count && !requested &&
        send(ctrl, tx, GLINK_INTENT_REQUEST, QRTR_CHANNEL, 72)) {
        requested = 1;
        deadline = read_counter() + 2 * read_cntfrq();
    }
    unsigned head_q = q[1], tail_q = q[2], queued_q = head_q - tail_q;
    fence();
    if (queued_q > AUDIO_SLOTS) goto invalid;
    unsigned drop = q[8];
    unsigned drop_valid = (drop != tail_q) && ((drop - tail_q) <= queued_q);
    if (sent == tail_q && drop_valid) {
        q[2] = sent = drop;
        tail_q = drop;
        queued_q = head_q - tail_q;
        drop_valid = 0;
    }
    while ((sent - tail_q) < AUDIO_MAX_INFLIGHT && sent != head_q) {
        if (drop_valid && (drop - tail_q) > (sent - tail_q)) break;
        unsigned slot = sent % AUDIO_SLOTS;
        unsigned frames = q[32 + slot];
        if (!frames || frames > AUDIO_BLOCK) goto invalid;
        if (!link->count) {
            if (!requested && send(ctrl, tx, GLINK_INTENT_REQUEST, QRTR_CHANNEL, 72)) {
                requested = 1;
                deadline = read_counter() + 2 * read_cntfrq();
            }
            break;
        }
        if (sent_count == 32) goto invalid;
        unsigned data[] = {68, 0, 0x4460, 0x302, 0x2003, 0x4001, sent + 1u, 0x0400100a,
                           0x10000000u + slot * AUDIO_SLOT_BYTES, 1, link->handle, frames * 4u, 0,0,0x10,0,0,0,0};
        unsigned credit = link->credits[link->count - 1];
        if (!send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA, credit, data, 19)) break;
        --link->count;
        sent_intents[sent_count++] = credit;
        if (sent == tail_q) deadline = read_counter() + 2 * read_cntfrq();
        ++sent;
        ++stats->audio_blocks;
    }
    return;
invalid:
    q[3] = stats->audio_errors = 1;
}
