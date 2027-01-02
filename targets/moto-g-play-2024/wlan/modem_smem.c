void live_usb_poll(void);
/* Khaje AP-modem shared memory and the first GLINK exchange. All queue
 * allocations stay in the AP/modem partition selected by firmware.
 */
#include <stdint.h>
#include "memory.h"
#include "ce_rx.h"
#include "htt_rx_observation.h"
#include "scan_request.h"
#include "station_address.h"
#include "qmi_cellular.h"
#ifdef FOGONA_RADIO
extern int fg_cell_ipa_init_default(uintptr_t handoff_va);
extern void fg_cell_set_modem_resetting(int resetting);
extern int fg_cell_ipa_initialized(void);
#endif

#define SMEM_BASE 0x46000000ul
#define SMEM_TOC 0x1ff000u
#define TCSR_LOCK3 0x00343000ul
#define APCS_IPC 0x0f111008ul

#define GLINK_DESCRIPTOR 478u
#define GLINK_TX 479u
#define GLINK_RX 480u
#define SMP2P_TX 428u                /* APPS -> modem */
#define SMP2P_RX 435u                /* modem -> APPS */

enum {
    GLINK_VERSION = 0,
    GLINK_VERSION_ACK = 1,
    GLINK_OPEN = 2,
    GLINK_CLOSE = 3,
    GLINK_CLOSE_ACK = 11,
    GLINK_OPEN_ACK = 4,
    GLINK_INTENT = 5,
    GLINK_RX_DONE = 6,
    GLINK_INTENT_REQUEST = 7,
    GLINK_INTENT_REQUEST_ACK = 8,
    GLINK_DATA = 9,
    GLINK_DATA_CONT = 12,
    GLINK_READ_NOTIF = 13,
    GLINK_RX_DONE_REUSE = 14,
    GLINK_SIGNALS = 15,
    QRTR_CHANNEL = 1,
    QRTR_INTENT_BYTES = 8192,
    QRTR_HELLO = 2,
    QRTR_NEW_SERVER = 4,
    QRTR_DEL_SERVER = 5,
    QRTR_RESUME_TX = 7,
    WLFW_SERVICE = 0x45,
};
enum { TX_TAIL, TX_HEAD, RX_TAIL, RX_HEAD };

struct Item {
    volatile uint32_t *words;
    unsigned size;
};

extern unsigned long read_counter(void);
extern unsigned long read_cntfrq(void);

static void fence(void)
{
#if defined(__aarch64__) && !defined(FG_HOST_TEST)
    __asm__ volatile("dsb sy" ::: "memory");
#else
    __atomic_thread_fence(__ATOMIC_SEQ_CST);
#endif
}

static volatile uint32_t *word(unsigned long address)
{
    return (volatile uint32_t *)address;
}

static volatile uint32_t *partition(void)
{
    volatile uint32_t *toc = word(SMEM_BASE + SMEM_TOC);
    unsigned count = toc[2];
    if (toc[0] != 0x434f5424u || toc[1] != 1 || count > (4096 - 32) / 48) return 0;
    for (unsigned i = 0; i < count; ++i) {
        volatile uint32_t *entry = toc + 8 + 12 * i;
        unsigned hosts = entry[3];
        if (hosts != 1 && hosts != 0x10000) continue;
        unsigned offset = entry[0], size = entry[1];
        if (offset & 4095u || offset >= SMEM_TOC || size < 32 || size > SMEM_TOC - offset) return 0;
        volatile uint32_t *part = word(SMEM_BASE + offset);
        if (part[0] == 0x54525024u && part[1] == hosts && part[2] == size) return part;
        return 0;
    }
    return 0;
}

/* Only uncached SMEM items are used by the GLINK and SMP2P transports. The
 * allocation lock protects updates. Readers snapshot the published end.
 */
static struct Item get_item(volatile uint32_t *part, unsigned id, unsigned allocate)
{
    struct Item empty = {0};
    unsigned size = part[2], published = part[3], cached = part[4];
    fence();
    if ((published | cached) & 3u || published < 32 || cached < published || cached > size)
        return empty;

    unsigned pos = 32;
    for (; published - pos >= 16;) {
        volatile uint32_t *entry = part + pos / 4;
        unsigned ident = entry[0], length = entry[1], padding = entry[2];
        unsigned pad_data = padding & 65535u, pad_header = padding >> 16;
        if ((ident & 65535u) != 0xa5a5u || (length | pad_header) & 3u || pad_data > length
            || pad_header > published - pos - 16 || length > published - pos - 16 - pad_header)
            return empty;
        if ((ident >> 16) == id) {
            if (allocate && allocate != length - pad_data) return empty;
            struct Item item = {entry + 4 + pad_header / 4, length - pad_data};
            return item;
        }
        pos += 16 + pad_header + length;
    }
    if (pos != published || !allocate || allocate > size) return empty;
    unsigned length = (allocate + 7) & ~7u;
    if (cached - published < 16 || length > cached - published - 16) return empty;
    volatile uint32_t *entry = part + published / 4;
    for (unsigned i = 0; i < length / 4; ++i) entry[4 + i] = 0;
    entry[0] = (id << 16) | 0xa5a5u;
    entry[1] = length;
    entry[2] = length - allocate;
    entry[3] = 0;
    fence();
    part[3] = published + 16 + length;
    struct Item item = {entry + 4, allocate};
    return item;
}

static int provision(volatile uint32_t *part, struct Item *smp, struct Item *ctrl, struct Item *tx)
{
    volatile uint32_t *lock = word(TCSR_LOCK3);
    unsigned long deadline = read_counter() + read_cntfrq() / 10;
    do {
        *lock = 1;                    /* The AP's hardware mutex owner ID. */
        fence();
        if (*lock != 1) continue;
        *smp = get_item(part, SMP2P_TX, 340);
        *ctrl = get_item(part, GLINK_DESCRIPTOR, 32);
        *tx = get_item(part, GLINK_TX, 16384);
        fence();
        *lock = 0;
        fence();
        return smp->words && ctrl->words && tx->words;
    } while (read_counter() < deadline);
    return 0;
}

#ifdef FG_HOST_TEST
unsigned fg_host_smp2p_kicks;
#endif

static void kick(unsigned bit)
{
    fence();
#ifdef FG_HOST_TEST
    if (bit == 14u) ++fg_host_smp2p_kicks;
#else
    *word(APCS_IPC) = 1u << bit;
#endif
    fence();
}

#ifdef FOGONA_RADIO
static unsigned notify_batch, notify_pending;
#endif

static void notify_glink(void)
{
#ifdef FOGONA_RADIO
    if (notify_batch) {
        notify_pending = 1;
        return;
    }
#endif
    kick(12);
}

static int send_frame(volatile uint32_t *control, struct Item tx, uint32_t header,
                      unsigned value, const uint32_t *body, unsigned body_words)
{
    unsigned head = control[TX_HEAD], tail = control[TX_TAIL];
    if ((head | tail) & 7u || head >= tx.size || tail >= tx.size) return 0;
    unsigned length = 8 + ((body_words + 1) & ~1u) * 4;
    unsigned free = head < tail ? tail - head : tx.size - head + tail;
    if (free < length + 16) return 0;  /* Leave room for the peer to request a read notification. */
    tx.words[head / 4] = header;
    tx.words[head / 4 + 1] = value;
    unsigned pos = head + 8;
    for (unsigned i = 0; i < (length - 8) / 4; ++i) {
        if (pos == tx.size) pos = 0;
        tx.words[pos / 4] = i < body_words ? body[i] : 0;
        pos += 4;
    }
    fence();
    control[TX_HEAD] = (head + length) % tx.size;
    notify_glink();
    return 1;
}

static int send(volatile uint32_t *ctrl, struct Item tx, unsigned command,
                unsigned parameter, unsigned value)
{
    const uint32_t name[] = {0x52435049u, 0x005254u};  /* IPCRTR */
    return send_frame(ctrl, tx, (parameter << 16) | command, value,
                      name, command == GLINK_OPEN ? 2 : 0);
}

static uint32_t peek(struct Item rx, unsigned position)
{
    return rx.words[(position % rx.size) / 4];
}

static int advertise(volatile uint32_t *ctrl, struct Item tx, unsigned id)
{
    const uint32_t intent[] = {QRTR_INTENT_BYTES, id};
    return send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_INTENT, 1, intent, 2);
}

#include "qmi_location.h"

int fg_location_query(unsigned owner, uint8_t *out)
{
    return loc_query(owner, out, read_counter(), read_cntfrq());
}

static unsigned wlan_notifier_port;

static unsigned wlfw_service_port;

enum {
    MAX_QRTR_SERVICES = 64,
    MAX_QRTR_CLIENTS  = 16,
    QRTR_PORT_MIN     = 0x7000u,
    QRTR_PORT_MAX     = 0x7fffu,
};

struct QrtrServiceEntry {
    uint32_t service;
    uint32_t instance;
    uint32_t node;
    uint32_t port;
    uint8_t active;
};

struct QrtrClientEntry {
    uint16_t port;
    uint8_t active;
    FgQrtrRxCallback cb;
};

static struct QrtrServiceEntry qrtr_services[MAX_QRTR_SERVICES];
static struct QrtrClientEntry qrtr_clients[MAX_QRTR_CLIENTS];
static unsigned qrtr_services_seen;
static unsigned qrtr_del_seen;
static unsigned glink_cont_frames;
static uint64_t qrtr_svc_mask_lo;
static uint16_t qrtr_extra_svcs[6];
static unsigned qrtr_drop_last_dst;
static unsigned qrtr_drop_cnt;
static unsigned qrtr_lookup_last_svc;
static unsigned qrtr_lookup_cnt;
static unsigned glink_other_cnt;
static char glink_other_ch[16];
static unsigned qrtr_tx_ok;
static unsigned qrtr_tx_no_intent;
static unsigned qrtr_tx_fifo_full;
static unsigned glink_rx_done_cnt;
static unsigned qrtr_resume_rx_cnt;

static uint32_t qrtr_le32(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static void qrtr_registry_update(unsigned is_new, unsigned service, unsigned instance,
                                 unsigned node, unsigned port,
                                 void (*log_value)(const char *, unsigned long))
{
    if (is_new) {
        ++qrtr_services_seen;
        if (service < 64u) {
            qrtr_svc_mask_lo |= (1ull << service);
        } else {
            uint16_t s16 = service > 0xffffu ? 0xffffu : (uint16_t)service;
            for (unsigned i = 0; i < 6u; ++i) {
                if (qrtr_extra_svcs[i] == s16) break;
                if (qrtr_extra_svcs[i] == 0u) {
                    qrtr_extra_svcs[i] = s16;
                    break;
                }
            }
        }
        int empty = -1;
        for (unsigned i = 0; i < MAX_QRTR_SERVICES; ++i) {
            if (qrtr_services[i].active &&
                qrtr_services[i].service == service &&
                qrtr_services[i].node == node &&
                qrtr_services[i].port == port) {
                qrtr_services[i].instance = instance;
                empty = -2;
                break;
            }
            if (!qrtr_services[i].active && empty < 0) empty = (int)i;
        }
        if (empty >= 0) {
            qrtr_services[empty] = (struct QrtrServiceEntry){
                .service = service, .instance = instance,
                .node = node, .port = port, .active = 1
            };
        }
        log_value("modem: QRTR service ", service);
        if (service == 0x42 && instance == 0xb401 && !node)
            wlan_notifier_port = port;
        if (service == LOC_SERVICE && !node) {
            if (loc.port != port) loc = (struct LocState){.port = port};
        }
        if (service == WLFW_SERVICE && !node) {
            wlfw_service_port = port;
            log_value("modem: WLFW instance ", instance);
            log_value("modem: WLFW node ", node);
            log_value("modem: WLFW port ", port);
        }
        fg_cell_qmi_on_service(service, instance, node, port, 1);
    } else {
        ++qrtr_del_seen;
        for (unsigned i = 0; i < MAX_QRTR_SERVICES; ++i) {
            if (qrtr_services[i].active &&
                qrtr_services[i].service == service &&
                qrtr_services[i].node == node &&
                qrtr_services[i].port == port) {
                qrtr_services[i].active = 0;
            }
        }
        log_value("modem: QRTR del server ", ((unsigned long)service << 32) | port);
        if (service == 0x42 && !node && wlan_notifier_port == port)
            wlan_notifier_port = 0;
        if (service == LOC_SERVICE && !node && loc.port == port)
            loc = (struct LocState){0};
        if (service == WLFW_SERVICE && !node && wlfw_service_port == port)
            wlfw_service_port = 0;
        fg_cell_qmi_on_service(service, instance, node, port, 0);
    }
}

static void fg_qrtr_clear_services(void)
{
    for (unsigned i = 0; i < MAX_QRTR_SERVICES; ++i) {
        if (!qrtr_services[i].active) continue;
        unsigned svc = qrtr_services[i].service;
        unsigned inst = qrtr_services[i].instance;
        unsigned node = qrtr_services[i].node;
        unsigned port = qrtr_services[i].port;
        qrtr_services[i].active = 0;
        if (svc == 0x42 && !node && wlan_notifier_port == port) wlan_notifier_port = 0;
        if (svc == LOC_SERVICE && !node && loc.port == port) loc = (struct LocState){0};
        if (svc == WLFW_SERVICE && !node && wlfw_service_port == port) wlfw_service_port = 0;
        fg_cell_qmi_on_service(svc, inst, node, port, 0);
    }
}

int fg_qrtr_register_client(unsigned local_port, FgQrtrRxCallback cb)
{
    if (local_port < QRTR_PORT_MIN || local_port > QRTR_PORT_MAX) return 0;
    int empty = -1;
    for (unsigned i = 0; i < MAX_QRTR_CLIENTS; ++i) {
        if (qrtr_clients[i].active && qrtr_clients[i].port == local_port) {
            qrtr_clients[i].cb = cb;
            qrtr_clients[i].active = cb != 0;
            return 1;
        }
        if (!qrtr_clients[i].active && empty < 0) empty = (int)i;
    }
    if (empty < 0 || !cb) return 0;
    qrtr_clients[empty] = (struct QrtrClientEntry){
        .port = (uint16_t)local_port, .active = 1, .cb = cb
    };
    return 1;
}

int fg_qrtr_service_lookup(unsigned service, unsigned *out_node,
                           unsigned *out_port, unsigned *out_instance)
{
    for (unsigned i = 0; i < MAX_QRTR_SERVICES; ++i) {
        if (qrtr_services[i].active && qrtr_services[i].service == service) {
            if (out_node) *out_node = qrtr_services[i].node;
            if (out_port) *out_port = qrtr_services[i].port;
            if (out_instance) *out_instance = qrtr_services[i].instance;
            return 1;
        }
    }
    return 0;
}

unsigned fg_qrtr_stats(unsigned *services_seen, unsigned *del_seen, unsigned *cont_frames)
{
    if (services_seen) *services_seen = qrtr_services_seen;
    if (del_seen) *del_seen = qrtr_del_seen;
    if (cont_frames) *cont_frames = glink_cont_frames;
    unsigned active = 0;
    for (unsigned i = 0; i < MAX_QRTR_SERVICES; ++i)
        if (qrtr_services[i].active) ++active;
    return active;
}

void fg_qrtr_diag_snapshot(uint64_t *svc_mask_lo, uint16_t extra_svcs[6],
                           uint32_t *drop_diag, uint32_t *lookup_diag,
                           char glink_other_out[16])
{
    if (svc_mask_lo) *svc_mask_lo = qrtr_svc_mask_lo;
    if (extra_svcs) {
        for (unsigned i = 0; i < 6u; ++i) extra_svcs[i] = qrtr_extra_svcs[i];
    }
    if (drop_diag) {
        unsigned dc = qrtr_drop_cnt > 255u ? 255u : qrtr_drop_cnt;
        unsigned gc = glink_other_cnt > 255u ? 255u : glink_other_cnt;
        *drop_diag = (qrtr_drop_last_dst & 0xffffu) | (dc << 16) | (gc << 24);
    }
    if (lookup_diag) {
        unsigned lc = qrtr_lookup_cnt > 0xffffu ? 0xffffu : qrtr_lookup_cnt;
        *lookup_diag = (qrtr_lookup_last_svc & 0xffffu) | (lc << 16);
    }
    if (glink_other_out) {
        for (unsigned i = 0; i < 16u; ++i) glink_other_out[i] = glink_other_ch[i];
        glink_other_out[15] = 0;
    }
}

static int glink_name_is(struct Item rx, unsigned body, unsigned name_bytes, const char *expected)
{
    unsigned elen = 0;
    while (expected[elen]) ++elen;
    if (name_bytes != elen && name_bytes != elen + 1u) return 0;
    for (unsigned i = 0; i < elen; ++i) {
        unsigned p = (body + i) % rx.size;
        uint8_t c = (uint8_t)(rx.words[p / 4u] >> (8u * (p & 3u)));
        if (c != (uint8_t)expected[i]) return 0;
    }
    if (name_bytes == elen + 1u) {
        unsigned p = (body + elen) % rx.size;
        uint8_t c = (uint8_t)(rx.words[p / 4u] >> (8u * (p & 3u)));
        if (c != 0u) return 0;
    }
    return 1;
}

static void record_glink_other_channel(struct Item rx, unsigned body, unsigned name_bytes)
{
    if (glink_other_cnt < 255u) ++glink_other_cnt;
    if (!glink_other_ch[0]) {
        unsigned n = name_bytes;
        if (n > 15u) n = 15u;
        for (unsigned i = 0; i < n; ++i) {
            unsigned p = (body + i) % rx.size;
            uint8_t c = (uint8_t)(rx.words[p / 4u] >> (8u * (p & 3u)));
            if (!c) { n = i; break; }
            glink_other_ch[i] = (c >= 0x20u && c < 0x7fu) ? (char)c : '.';
        }
        glink_other_ch[n] = 0;
    }
}

static uint16_t glink_ssr_channel;
static uint8_t glink_ssr_open_seen;

static void handle_glink_other_open(volatile uint32_t *ctrl, struct Item tx,
                                    struct Item rx, unsigned channel,
                                    unsigned body, unsigned name_bytes)
{
    if (glink_name_is(rx, body, name_bytes, "glink_ssr")) {
        glink_ssr_channel = (uint16_t)channel;
        glink_ssr_open_seen = 1u;
        (void)send(ctrl, tx, GLINK_OPEN_ACK, channel, 0);
    }
    record_glink_other_channel(rx, body, name_bytes);
}

#ifdef FG_HOST_TEST
int fg_glink_open_test(unsigned channel, const char *name, unsigned name_bytes,
                       uint32_t *ack_hdr_out, uint32_t *ack_val_out)
{
    uint32_t ctrl[4] = {0};
    uint32_t tx_words[32] = {0};
    uint32_t rx_words[32] = {0};
    struct Item tx = { tx_words, sizeof(tx_words) };
    struct Item rx = { rx_words, sizeof(rx_words) };
    for (unsigned i = 0; i < name_bytes && i < sizeof(rx_words); ++i) {
        rx_words[i / 4u] |= (uint32_t)(uint8_t)name[i] << (8u * (i % 4u));
    }
    handle_glink_other_open(ctrl, tx, rx, channel, 0u, name_bytes);
    if (ack_hdr_out) *ack_hdr_out = ctrl[TX_HEAD] >= 8u ? tx_words[0] : 0u;
    if (ack_val_out) *ack_val_out = ctrl[TX_HEAD] >= 8u ? tx_words[1] : 0u;
    return ctrl[TX_HEAD] >= 8u ? 1 : 0;
}
#endif

static void qrtr_server_bytes(const uint8_t *frame, unsigned bytes,
                              void (*log_value)(const char *, unsigned long))
{
    if (bytes < 16) return;
    uint32_t first = qrtr_le32(frame), type, header, source_port, dest_port, body;
    if (first == 1 && bytes >= 32) {
        type = qrtr_le32(frame + 4);
        source_port = qrtr_le32(frame + 12);
        dest_port = qrtr_le32(frame + 28);
        body = qrtr_le32(frame + 20);
        header = 32;
    } else if ((first & 255u) == 3) {
        type = (first >> 8) & 255u;
        source_port = qrtr_le32(frame + 8) >> 16;
        dest_port = qrtr_le32(frame + 12) >> 16;
        body = qrtr_le32(frame + 4);
        header = 16 + (first >> 24);
    } else return;

    /* QRTR control port -2, or its old 16-bit representation. */
    if ((source_port != 0xfffffffeu && source_port != 0xfffeu)
        || (dest_port != 0xfffffffeu && dest_port != 0xfffeu && dest_port != 0xffffu)
        || (header & 3u) || header > bytes
        || body != 20 || bytes - header != body)
        return;
    const uint8_t *ctrl_pkt = frame + header;
    unsigned cmd = qrtr_le32(ctrl_pkt);
    if (type == 10u && cmd == 10u) {
        unsigned lsvc = qrtr_le32(ctrl_pkt + 4);
        qrtr_lookup_last_svc = lsvc;
        if (qrtr_lookup_cnt < 0xffffu) ++qrtr_lookup_cnt;
        log_value("modem: QRTR lookup ", lsvc);
        return;
    }
    if (type != QRTR_NEW_SERVER && type != QRTR_DEL_SERVER)
        return;
    if (cmd != type) return;
    qrtr_registry_update(type == QRTR_NEW_SERVER,
                         qrtr_le32(ctrl_pkt + 4),
                         qrtr_le32(ctrl_pkt + 8),
                         qrtr_le32(ctrl_pkt + 12),
                         qrtr_le32(ctrl_pkt + 16),
                         log_value);
}

extern int wlan_power_rails(void);
extern int arm_ap_watchdog(void);
extern void disarm_ap_watchdog(void);
extern unsigned tftp_next(uint8_t *, unsigned *, unsigned *,
                             void (*)(const char *, unsigned long));
extern unsigned tftp_handle(unsigned, unsigned, const uint8_t *, unsigned, uint8_t *,
                            unsigned *, void (*)(const char *, unsigned long));
extern void tftp_read_ack(unsigned, const uint8_t *, void (*)(const char *, unsigned long));
extern void tftp_data_sent(unsigned, const uint8_t *, unsigned);
extern void fg_tftp_reset_transfers(void);
extern unsigned fg_tftp_wlan_stats(unsigned *blocks_out, unsigned *done_out, unsigned *started_out);

enum { TFTP_CTRL_Q_LEN = 16, TFTP_CTRL_MAX_BYTES = 256 };
static struct {
    unsigned bytes, source, dest;
    uint8_t payload[7684];
} pending_tftp;
static struct TftpCtrlReply {
    unsigned bytes, source, dest;
    uint8_t payload[TFTP_CTRL_MAX_BYTES];
} tftp_ctrl_q[TFTP_CTRL_Q_LEN];
static unsigned tftp_ctrl_head, tftp_ctrl_count, tftp_ctrl_dropped;
static unsigned pd_mapper_hits, pdr_ind_acks;

static void fg_tftp_queues_reset(void)
{
    pending_tftp.bytes = 0;
    tftp_ctrl_head = 0;
    tftp_ctrl_count = 0;
    tftp_ctrl_dropped = 0;
    pd_mapper_hits = 0;
    pdr_ind_acks = 0;
    fg_tftp_reset_transfers();
}
extern __attribute__((visibility("hidden"))) unsigned memshare_enabled;
extern unsigned memshare_handle(const uint8_t *, unsigned, uint8_t *,
                                void (*)(const char *, unsigned long));
extern __attribute__((visibility("hidden"))) unsigned rfs_enabled;
extern unsigned rfs_handle(const uint8_t *request, unsigned bytes, uint8_t *response,
                           void (*log_value)(const char *, unsigned long));

#define MAX_REMOTE_INTENTS 64u
struct RemoteIntents {
    unsigned ids[MAX_REMOTE_INTENTS];
    unsigned sizes[MAX_REMOTE_INTENTS];
    unsigned assigned[MAX_REMOTE_INTENTS];
};

static void offer(struct RemoteIntents *intents, unsigned id, unsigned size)
{
    for (unsigned i = 0; i < MAX_REMOTE_INTENTS; i++) {
        if (intents->assigned[i] && intents->ids[i] == id) {
            intents->sizes[i] = intents->assigned[i] = size;
            return;
        }
    }
    for (unsigned i = 0; i < MAX_REMOTE_INTENTS; i++) {
        if (!intents->assigned[i]) {
            intents->ids[i] = id;
            intents->sizes[i] = intents->assigned[i] = size;
            return;
        }
    }
}

static int qrtr_send_node(volatile uint32_t *ctrl, struct Item tx, struct RemoteIntents *intents,
                          unsigned type, unsigned src, unsigned dst_node, unsigned dst,
                          const uint8_t *data, unsigned bytes)
{
    static uint32_t payload[(40 + QRTR_INTENT_BYTES) / 4];
    unsigned padded = (bytes + 3) & ~3u;
    if (bytes > QRTR_INTENT_BYTES || padded > sizeof(payload) - 40) return 0;
    for (unsigned i = 0; i < (40 + padded) / 4; ++i) payload[i] = 0;
    payload[0] = 32 + padded;
    payload[2] = 1; /* QRTR header version */
    payload[3] = type;
    payload[4] = 1; /* AP */
    payload[5] = src;
    payload[7] = bytes;
    payload[8] = dst_node;
    payload[9] = dst;
    for (unsigned i = 0; i < bytes; ++i) payload[10 + i / 4] |= (uint32_t)data[i] << (8 * (i % 4));
    /* Best-fit selection preserves larger intents (4-8 KiB) for WLFW/TFTP. */
    int best = -1;
    for (unsigned i = 0; i < MAX_REMOTE_INTENTS; ++i) {
        if (intents->sizes[i] >= payload[0] &&
            (best < 0 || intents->sizes[i] < intents->sizes[best])) {
            best = (int)i;
        }
    }
    if (best < 0) {
        ++qrtr_tx_no_intent;
        return 0;
    }
    if (!send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA, intents->ids[best],
                    payload, 10 + padded / 4)) {
        ++qrtr_tx_fifo_full;
        return 0;
    }
    intents->sizes[best] = 0;
    ++qrtr_tx_ok;
    return 1;
}

static int qrtr_send(volatile uint32_t *ctrl, struct Item tx, struct RemoteIntents *intents,
                     unsigned type, unsigned src, unsigned dst, const uint8_t *data, unsigned bytes)
{
    return qrtr_send_node(ctrl, tx, intents, type, src, 0, dst, data, bytes);
}

static const uint8_t wlan_path[] = "msm/modem/wlan_pd";
enum { PDR_CLIENT = 0x7000 };

static unsigned pdr_register(uint8_t *out)
{
    const unsigned path_len = sizeof(wlan_path) - 1;
    out[0] = 0; out[1] = 1; out[2] = 0; out[3] = 0x20; out[4] = 0;
    out[5] = 7 + path_len; out[6] = 0;
    out[7] = 1; out[8] = 1; out[9] = 0; out[10] = 1;
    out[11] = 2; out[12] = path_len; out[13] = 0;
    for (unsigned i = 0; i < path_len; ++i) out[14+i] = wlan_path[i];
    return 14 + path_len;
}

static unsigned pdr_receive(const uint8_t *in, unsigned bytes, uint8_t *out,
                            void (*log_value)(const char *, unsigned long))
{
    if (bytes < 7 || (unsigned)(in[5] | in[6] << 8) != bytes - 7) return 0;
    unsigned op = in[3] | in[4] << 8;
    if (in[0] == 2) {
        log_value("modem: WLAN PDR response opcode ", op);
        for (unsigned at = 7; at + 3 <= bytes;) {
            unsigned tag = in[at], len = in[at+1] | in[at+2] << 8;
            at += 3;
            if (len > bytes - at) return 0;
            if ((tag == 2 || tag == 0x10) && len == 4) {
                unsigned value = in[at] | (unsigned)in[at+1] << 8 | (unsigned)in[at+2] << 16 | (unsigned)in[at+3] << 24;
                log_value(tag == 2 ? "modem: WLAN PDR response result " : "modem: WLAN PDR current state ", value);
            }
            at += len;
        }
        return 0;
    }
    if (in[0] != 4 || op != 0x22) return 0;
    unsigned state = 0, txn = 0;
    int have_path = 0, have_txn = 0;
    const unsigned path_len = sizeof(wlan_path)-1;
    for (unsigned at = 7; at + 3 <= bytes;) {
        unsigned tag = in[at], len = in[at+1] | in[at+2] << 8;
        at += 3;
        if (len > bytes - at) return 0;
        if (tag == 1 && len == 4)
            state = in[at] | (unsigned)in[at+1] << 8 | (unsigned)in[at+2] << 16 | (unsigned)in[at+3] << 24;
        else if (tag == 2 && len == path_len) {
            unsigned i = 0;
            while (i < len && in[at+i] == wlan_path[i]) ++i;
            have_path = i == len;
        } else if (tag == 3 && len == 2) {
            txn = in[at] | in[at+1] << 8;
            have_txn = 1;
        }
        at += len;
    }
    log_value("modem: WLAN PDR indication state ", state);
    if (!have_path || !have_txn) return 0;
    out[0] = 0; out[1] = 2; out[2] = 0; out[3] = 0x23; out[4] = 0;
    out[5] = 8 + path_len; out[6] = 0;
    out[7] = 1; out[8] = path_len; out[9] = 0;
    for (unsigned i = 0; i < path_len; ++i) out[10+i] = wlan_path[i];
    out[10+path_len] = 2; out[11+path_len] = 2; out[12+path_len] = 0;
    out[13+path_len] = txn; out[14+path_len] = txn >> 8;
    return 15 + path_len;
}

#define PD_MAPPER_PORT 64u
static int pd_equal(const uint8_t *str, unsigned len, const char *name)
{
    unsigned i = 0;
    for (; i < len && name[i]; ++i) if (str[i] != (uint8_t)name[i]) return 0;
    return i == len && !name[i];
}

static unsigned pd_mapper_handle(const uint8_t *req, unsigned bytes, uint8_t *response,
                                 void (*log_value)(const char *, unsigned long))
{
    if (bytes < 7 || req[0] != 0 || (unsigned)(req[5] | req[6] << 8) != bytes - 7) return 0;
    unsigned opcode = req[3] | req[4] << 8;
    if (opcode != 0x21 && opcode != 0x24) return 0;
    unsigned offset = 0, error = 0, name_len = 0;
    const uint8_t *name = 0;
    for (unsigned i = 7; i < bytes;) {
        if (bytes - i < 3) return 0;
        unsigned tag = req[i], len = req[i+1] | req[i+2] << 8;
        i += 3;
        if (len > bytes - i) return 0;
        if (tag == 1) { name = req+i; name_len = len; }
        else if (tag == 0x10 && len == 4)
            offset = req[i] | (unsigned)req[i+1] << 8 | (unsigned)req[i+2] << 16 | (unsigned)req[i+3] << 24;
        i += len;
    }
    if (!name || !name_len || name_len > 64) error = 2;
    const char *domain = 0;
    unsigned instance = 180;
    if (!error && opcode == 0x21) {
        for (unsigned i = 0; i < name_len; i += 8) {
            unsigned long chunk = 0;
            for (unsigned j = 0; j < 8 && i+j < name_len; ++j) chunk |= (unsigned long)name[i+j] << (8*j);
            log_value("modem: PD mapper service name ", chunk);
        }
        if (pd_equal(name, name_len, "kernel/elf_loader") ||
            pd_equal(name, name_len, "wlan/fw") || pd_equal(name, name_len, "tms/servreg"))
            domain = "msm/modem/wlan_pd";
        else if (pd_equal(name, name_len, "gps/gps_service"))
            domain = "msm/modem/root_pd";
    }
    unsigned at = 14;
    if (!error && opcode == 0x21) {
        response[at++] = 0x10; response[at++] = 2; response[at++] = 0;
        response[at++] = !!domain; response[at++] = 0;
        response[at++] = 0x11; response[at++] = 2; response[at++] = 0;
        response[at++] = 1; response[at++] = 0;
        if (domain && !offset) {
            unsigned n = 0;
            while (domain[n]) ++n;
            response[at++] = 0x12; response[at++] = n + 11; response[at++] = 0;
            response[at++] = 1; response[at++] = n;
            for (unsigned j = 0; j < n; ++j) response[at++] = domain[j];
            for (unsigned j = 0; j < 4; ++j) response[at++] = instance >> (8*j);
            for (unsigned j = 0; j < 5; ++j) response[at++] = 0;
            log_value("modem: PD mapper domain instance ", instance);
        }
    }
    response[0] = 2;
    for (unsigned i = 1; i < 5; ++i) response[i] = req[i];
    response[5] = at - 7; response[6] = 0;
    response[7] = 2; response[8] = 4; response[9] = 0;
    response[10] = !!error; response[11] = 0; response[12] = error; response[13] = 0;
    return at;
}

enum WlfwStage {
    WLFW_NEW, WLFW_HOST_CAP, WLFW_REGISTERED, WLFW_MSA_REQUESTED, WLFW_MSA_MAPPED,
    WLFW_MSA_REPLIED, WLFW_CAP_REQUESTED, WLFW_CAP_DONE, WLFW_DAEMON_REGISTER, WLFW_DAEMON_CAP, WLFW_BDF, WLFW_CAL_REPORT, WLFW_WAIT_READY,
    WLFW_READY, WLFW_CONFIGURED, WLFW_MISSION, WLFW_FAILED,
};
enum { FOGONA_MSA_START = 0x51900000, FOGONA_MSA_SIZE = 0x100000, WLFW_CLIENT = 0x7001, WLFW_DAEMON = 0x7002 };
static enum WlfwStage wlfw_stage;
static unsigned wlfw_txn, wlfw_segment, wlfw_seen_msa;
static unsigned wlfw_file; /* Motorola's daemon sends regulatory data before board data. */
static unsigned wlfw_board_id=0xff; /* Motorola ICNSS default when CAP omits board-info. */
#ifdef FOGONA_RADIO
#define wlan_board_blob fg_wlan_blob(FG_WLAN_BOARD)
#define wlan_board_blob_end (wlan_board_blob + fg_wlan_blob_size(FG_WLAN_BOARD))
#define wlan_regdb_blob fg_wlan_blob(FG_WLAN_REGDB)
#define wlan_regdb_blob_end (wlan_regdb_blob + fg_wlan_blob_size(FG_WLAN_REGDB))
#else
extern __attribute__((visibility("hidden"))) const uint8_t wlan_board_blob[], wlan_board_blob_end[];
extern __attribute__((visibility("hidden"))) const uint8_t wlan_regdb_blob[], wlan_regdb_blob_end[];
#endif
extern int wlfw_map_region(unsigned base, unsigned size, unsigned secure,
                           void (*log_value)(const char *, unsigned long));

static unsigned long wlfw_get(const uint8_t *data, unsigned count)
{
    unsigned long value = 0;
    while (count) value = (value << 8) | data[--count];
    return value;
}

static void wlfw_put(uint8_t *data, unsigned long value, unsigned count)
{
    for (unsigned i = 0; i < count; ++i) data[i] = value >> (8*i);
}

static unsigned wlfw_file_size(void)
{
    return wlfw_file ? wlan_board_blob_end-wlan_board_blob : wlan_regdb_blob_end-wlan_regdb_blob;
}

static void wlfw_tlv(uint8_t *out, unsigned *end, unsigned type, unsigned width, unsigned value)
{
    out[(*end)++] = type;
    wlfw_put(out+*end, width, 2); *end += 2;
    wlfw_put(out+*end, value, width); *end += width;
}

/* SNOC target pipe configuration, using the documented WCN3990 layout. */
static unsigned wlfw_copy_engine_cfg(uint8_t *out, unsigned end)
{
    static const char version[] = "VioletOS";
    static const unsigned pipes[][4] = {
        /* Direction, entries on the target, max bytes, flags. */
        {2,32,2048,0}, {1,32,2048,0}, {1,64,2048,0}, {2,32,2048,0},
        {2,256,256,8}, {2,1024,64,8}, {3,32,16384,0}, {4,0,0,8},
        {1,32,2048,0}, {1,32,2048,0}, {1,32,2048,0}, {1,32,2048,0},
    };
    static const unsigned streams[][3] = {
        {0x104,2,3},{0x104,1,2},{0x102,2,3},{0x102,1,2},{0x101,2,3},{0x101,1,2},
        {0x103,2,3},{0x103,1,2},{0x100,2,3},{0x100,1,2},{1,2,0},{1,1,2},
        {0xfe00,2,0},{0xfe00,1,2},{0x300,2,4},{0x300,1,1},{0x500,2,5},
        {0x301,1,9},{0x302,1,10},{0x600,1,11},{0,0,0},
    };
    out[end++] = 0x10; wlfw_put(out+end, sizeof(version)-1, 2); end += 2;
    for (unsigned i = 0; i < sizeof(version)-1; ++i) out[end++] = version[i];
    unsigned count = sizeof(pipes)/sizeof(pipes[0]);
    out[end++] = 0x11; wlfw_put(out+end, 1+20*count, 2); end += 2;
    out[end++] = count;
    for (unsigned i = 0; i < count; ++i) {
        wlfw_put(out+end, i, 4); end += 4;
        for (unsigned j = 0; j < 4; ++j) { wlfw_put(out+end, pipes[i][j], 4); end += 4; }
    }
    count = sizeof(streams)/sizeof(streams[0]);
    out[end++] = 0x12; wlfw_put(out+end, 1+12*count, 2); end += 2;
    out[end++] = count;
    for (unsigned i = 0; i < count; ++i)
        for (unsigned j = 0; j < 3; ++j) { wlfw_put(out+end, streams[i][j], 4); end += 4; }
    static const uint16_t shadow[][2] = {
        {0,0x3c},{3,0x3c},{4,0x3c},{5,0x3c},{7,0x3c},
        {1,0x40},{2,0x40},{7,0x40},{8,0x40},{9,0x40},{10,0x40},{11,0x40},
    };
    count = sizeof(shadow)/sizeof(shadow[0]);
    out[end++] = 0x13; wlfw_put(out+end, 1+4*count, 2); end += 2;
    out[end++] = count;
    for (unsigned i = 0; i < count; ++i)
        for (unsigned j = 0; j < 2; ++j) { wlfw_put(out+end, shadow[i][j], 2); end += 2; }
    return end;
}

/* The test attaches only the WLAN copy-engine stream pair to its private
   DMA range. It neither disables global stream checks nor changes other streams. */
enum {
    WLAN_SMMU = 0x0c600000,
    WLAN_CE_BASE = 0x0ca40000,
    WLAN_DMA_PA = 0xc6600000,
    WLAN_DMA_IOVA = 0xa0000000u,
    WLAN_DMA_BYTES = 0x200000,
    WLAN_DMA_L1 = 0xc6800000,
    WLAN_DMA_L2 = 0xc6801000,
    WLAN_RRI = 0x0f000,
    CE_RX_COUNT = 16,
    CE_RX_BYTES = 4096,
};
extern int wlan_ce_grant(void (*log_value)(const char *, unsigned long));

static void dma_write(unsigned long address, unsigned value) { *word(address)=value; fence(); }

#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
static void wlan_word64(unsigned long address, unsigned long value)
{
    *(volatile unsigned long *)address=value;
    fence();
}

static unsigned wlan_context_base;

#include "wlan_dma.inc"
#endif

static unsigned ce_receive;
#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
static unsigned long next_ce_report;
static unsigned ce_reports;
#endif

static void wlan_config_rri(void)
{
    for (unsigned i=0; i<12; ++i) *word(WLAN_DMA_PA+WLAN_RRI+4*i)=0;
    dma_write(WLAN_CE_BASE+0xc004,WLAN_DMA_IOVA+WLAN_RRI);
    dma_write(WLAN_CE_BASE+0xc008,0);
    static const unsigned active_pipes[]={0,1,2,3,4,9,10};
    for (unsigned i=0; i<sizeof(active_pipes)/sizeof(active_pipes[0]); ++i) {
        unsigned ctrl=WLAN_CE_BASE+active_pipes[i]*4096+0x18;
        dma_write(ctrl,*word(ctrl)|0x80000);
    }
}

#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
static void wlan_report_dma(void (*log_value)(const char *, unsigned long))
{
    unsigned long now=read_counter();
    if (now < next_ce_report || ce_reports == 3) return;
    next_ce_report=now+read_cntfrq()*2;
    ++ce_reports;
    log_value("wlan DMA: global fault and stream ", ((unsigned long)*word(WLAN_SMMU+0x48)<<32)|*word(WLAN_SMMU+0x54));
    log_value("wlan DMA: context fault and syndrome ", ((unsigned long)*word(wlan_context_base+0x58)<<32)|*word(wlan_context_base+0x68));
    log_value("wlan DMA: fault address ", *(volatile const unsigned long *)(unsigned long)(wlan_context_base+0x60));
    for (unsigned i=0; i<5; ++i) {
        unsigned base=WLAN_CE_BASE+i*4096;
        log_value("wlan DMA: CE and ring index ", ((unsigned long)i<<32)|*word(WLAN_DMA_PA+WLAN_RRI+4*i));
        log_value("wlan DMA: CE SRC/DST RI ", ((unsigned long)*word(base+0x44)<<32)|*word(base+0x48));
        log_value("wlan DMA: CE misc interrupts ",*word(base+0x38));
    }
}

#endif

static int wlan_ce_config_rx(unsigned index)
{
    unsigned base=WLAN_CE_BASE+index*4096;
    unsigned ring=index*4096;
    unsigned arena=0x10000+index*0x10000;
    if (*word(base+0x40) || *word(base+0x48)) return 0;
    volatile struct WlanCeSlot *desc=(volatile struct WlanCeSlot *)(unsigned long)(WLAN_DMA_PA+ring);
    for (unsigned i=0; i<CE_RX_COUNT; ++i) {
        desc[i].address=WLAN_DMA_IOVA+arena+i*CE_RX_BYTES;
        desc[i].bytes=0; desc[i].flags=0; desc[i].hash=0;
    }
    dma_write(base+0x0c,WLAN_DMA_IOVA+ring);
    dma_write(base+0x10,0);
    dma_write(base+0x14,CE_RX_COUNT);
    dma_write(base+0x50,CE_RX_COUNT);
    dma_write(base+0x40,CE_RX_COUNT-1);
    return *word(base+0x14)==CE_RX_COUNT;
}

static unsigned htc_tx_next[5], htc_state, wmi_endpoint, htt_endpoint;
static unsigned extscan_available, extscan_done;
static unsigned htc_credit, htt_version_sent, htt_version_seen, htt_rx_posted, wmi_chain_mask;
enum { WMI_SCAN_REQUESTOR = 0xa001 };
static unsigned wmi_scan_id = WMI_SCAN_REQUESTOR;
#ifdef FOGONA_RADIO
static unsigned keepalive_supported, keepalive_configured, no_ack_streak;
static unsigned power_save; /* as FgRestHandoff.power_save: what the station was last told */
static unsigned idle_save_sent, save_delay_sent;
static struct FgScanTiming scan_timing;
extern uint8_t fg_station_scan_result_count(void);
static unsigned wlan_vdev_created, wlan_scan_requested, wlan_scan_failed, station_stopped, stop_pending;
#endif
static unsigned wmi_service_ready, wmi_init_sent, wmi_scan_stage, wmi_beacons, htt_beacons;
static unsigned long wmi_scan_due;
static unsigned wmi_abi[6], wmi_scan_stats_pending;
#if defined(FOGONA_WPA) && !defined(FOGONA_RADIO)
extern void pet_ap_watchdog(void);
static unsigned station_watchdog;
#endif
static unsigned htt_bank_sent, htt_aggregation_sent, wmi_aps;
static uint8_t wmi_bssid[64][6];
/* The station interface's address (station_address.h), the factory's as the
 * firmware reports it (for Bluetooth alone: bt.rs `address`), and the one
 * Radio chose for the next interface (fg_driver_address). */
static uint8_t wmi_mac[6], wmi_factory[6], wmi_wanted[6];
static unsigned wmi_wanted_set;
static unsigned ce_read_index[12];

static int wlan_ce_config_tx(unsigned index)
{
    unsigned base=WLAN_CE_BASE+index*4096;
    unsigned ring_offset=index*4096;
    if (*word(base+0x3c) || *word(base+0x44)) return 0;
    volatile struct WlanCeSlot *ring=(volatile struct WlanCeSlot *)(unsigned long)(WLAN_DMA_PA+ring_offset);
    for (unsigned i=0; i<CE_RX_COUNT; ++i) {
        ring[i].address=0; ring[i].bytes=0; ring[i].flags=0; ring[i].hash=0;
    }
    dma_write(base+0x00,WLAN_DMA_IOVA+ring_offset);
    dma_write(base+0x04,0);
    dma_write(base+0x08,CE_RX_COUNT);
    dma_write(base+0x18,(*word(base+0x18)&0xffff0000u)|(index==4?256:CE_RX_BYTES));
    dma_write(base+0x4c,CE_RX_COUNT);
    return *word(base+8)==CE_RX_COUNT;
}

static int wlan_htc_send(unsigned endpoint, const uint8_t *message, unsigned bytes)
{
    if (bytes > CE_RX_BYTES-8) return 0;
    unsigned index=!endpoint?0:endpoint==htt_endpoint?4:3;
    unsigned base=WLAN_CE_BASE+index*4096;
    unsigned ring_offset=index*4096;
    unsigned tx=htc_tx_next[index];
    unsigned hardware_read=*word(base+0x44)&(CE_RX_COUNT-1);
    unsigned next=(tx+1)&(CE_RX_COUNT-1);
    // CE4 owns a distinct 4 KiB staging buffer per HTT ring slot.
    // Keep control commands serialized and reserve two entries for CE4.
    unsigned used = (tx - hardware_read) & (CE_RX_COUNT - 1);
    if (next == hardware_read || (index == 4 ? used >= CE_RX_COUNT - 2 : endpoint && used))
        return 0;
    unsigned offset=(0xd0000+(index==3?0x10000:index==4?0x20000:0))+tx*CE_RX_BYTES;
    volatile uint8_t *wire=(volatile uint8_t *)(unsigned long)(WLAN_DMA_PA+offset);
    wire[0]=endpoint; wire[1]=0; wire[2]=bytes; wire[3]=bytes>>8;
    wire[4]=0; wire[5]=tx; wire[6]=0; wire[7]=0;
    for (unsigned i=0; i<bytes; ++i) wire[8+i]=message[i];

    volatile struct WlanCeSlot *ring=(volatile struct WlanCeSlot *)(unsigned long)(WLAN_DMA_PA+ring_offset);
    ring[tx].address=WLAN_DMA_IOVA+offset;
    ring[tx].bytes=bytes+8;
    ring[tx].flags=0;
    ring[tx].hash=0;
    fence();
    dma_write(base+0x3c,next);
    htc_tx_next[index]=next;
    return 1;
}

static int wlan_wmi_init(void)
{
    /* Use the handset firmware's advertised WMI ABI. No host memory was requested. */
    static const unsigned resources[] = {
        4,33,4,4,2,66,16,7,7,100,100,100,40,1,4,4,4,8,0,0,0,1024,2,0,0,0,0,
        2,1024,2,1,32,2,5,0,6,0,1,1,0,0,0,0,0,
    };
    uint8_t message[4+4+(sizeof(wmi_abi)+4)+4+sizeof(resources)+4];
    unsigned used=0;
    wlfw_put(message+used,1,4); used+=4;
    wlfw_put(message+used,(0x4au<<16)|(sizeof(wmi_abi)+4),4); used+=4;
    for (unsigned i=0;i<6;++i) {
        wlfw_put(message+used,wmi_abi[i],4); used+=4;
    }
    wlfw_put(message+used,0,4); used+=4;
    wlfw_put(message+used,(0x4bu<<16)|sizeof(resources),4); used+=4;
    for (unsigned i=0;i<sizeof(resources)/sizeof(resources[0]);++i) {
        unsigned value=(i==7 || i==8)?wmi_chain_mask:resources[i];
        if (i==43) value=1u<<9; /* Bundle management TX confirmations. */
        wlfw_put(message+used,value,4); used+=4;
    }
    wlfw_put(message+used,0x12u<<16,4); used+=4;
    return wlan_htc_send(wmi_endpoint,message,used);
}

enum { HTT_PTRS=0x100000, HTT_INDEX=0x101000, HTT_FRAME=0x110000, HTT_FRAME_SIZE=2048, HTT_RX_COUNT=256, HTT_TX_BANK=0x190000 };
static int wlan_htt_rx_ring(void)
{
    volatile unsigned long *entries=(volatile unsigned long *)(unsigned long)(WLAN_DMA_PA+HTT_PTRS);
    for (unsigned i=0;i<HTT_RX_COUNT;++i) {
        unsigned offset=HTT_FRAME+i*HTT_FRAME_SIZE;
        entries[i]=i<HTT_RX_COUNT-1?WLAN_DMA_IOVA+offset:0;
        for (unsigned j=0;j<HTT_FRAME_SIZE;j+=8) {
            *(volatile unsigned long *)(unsigned long)(WLAN_DMA_PA+offset+j)=0;
        }
    }
    dma_write(WLAN_DMA_PA+HTT_INDEX,HTT_RX_COUNT-1);
    uint8_t message[48]={2,1};
    wlfw_put(message+4,WLAN_DMA_IOVA+HTT_INDEX,8);
    wlfw_put(message+12,WLAN_DMA_IOVA+HTT_PTRS,8);
    wlfw_put(message+20,HTT_RX_COUNT,2);
    wlfw_put(message+22,HTT_FRAME_SIZE,2);
    wlfw_put(message+24,0xffff,2);
    wlfw_put(message+26,0,2);
    static const unsigned offsets[] = {74, FG_RX_PAYLOAD, 27, 37, FG_RX_MPDU_START, 26,
                                       FG_RX_MSDU_START, FG_RX_MSDU_END, FG_RX_ATTENTION, 2};
    for (unsigned i=0;i<10;++i) wlfw_put(message+28+i*2,offsets[i],2);
    return wlan_htc_send(htt_endpoint,message,sizeof(message));
}

static int wlan_htt_frag_bank(void)
{
    enum { count=1056, stride=72 };
    for (unsigned i=0;i<count*stride;i+=8)
        *(volatile unsigned long *)(unsigned long)(WLAN_DMA_PA+HTT_TX_BANK+i)=0;
    uint8_t message[64]={6,0,1,stride};
    wlfw_put(message+4,WLAN_DMA_IOVA+HTT_TX_BANK,8);
    wlfw_put(message+38,count-1,2);
    message[60]=1;
    return wlan_htc_send(htt_endpoint,message,sizeof(message));
}

#ifndef FOGONA_RADIO
static void wlan_htt_observe(void (*log_value)(const char *, unsigned long))
{
    static uint8_t seen[HTT_RX_COUNT];
    for (unsigned i=0;i<HTT_RX_COUNT-1;++i) {
        if (seen[i]) continue;
        unsigned address=WLAN_DMA_PA+HTT_FRAME+i*HTT_FRAME_SIZE;
        unsigned attention=*word(address+4);
        if (!(attention&0x80000000u)) continue;
        seen[i]=1;
        fence();
        if (i<8) log_value("wlan HTT: RX buffer attention ",attention);
        volatile const uint8_t *hdr=(volatile const uint8_t *)(unsigned long)(address+296);
        if ((attention&0x40000100u)==0x100 && (hdr[0]&0xfc)==0x80) {
            ++htt_beacons;
            if (htt_beacons<=3) log_value("wlan HTT: beacon delivered ",htt_beacons);
        }
    }
}
#endif

static unsigned wlan_dma_load32(volatile const uint8_t *p)
{
    return p[0]|p[1]<<8|(unsigned)p[2]<<16|(unsigned)p[3]<<24;
}


static int wlan_wmi_request_pdev_stats(void)
{
    uint8_t packet[28]={0};
    wlfw_put(packet,0x16001,4);
    wlfw_put(packet+4,(0x8fu<<16)|20,4);
    wlfw_put(packet+8,4,4);
    return wlan_htc_send(wmi_endpoint,packet,sizeof(packet));
}

static unsigned wlan_passive_dwell_ms(void);

static void wlan_wmi_passive_scan(void (*log_value)(const char *, unsigned long))
{
#ifdef FOGONA_RADIO
    if (!wlan_scan_requested) return;
#endif
    if (wmi_scan_stage<1 || wmi_scan_stage>3 || read_counter()<wmi_scan_due || !htt_aggregation_sent) return;
    /* Non-DFS 5 GHz, US 2.4 GHz, then DFS channels 52-64 and 100-144:
       dual-band access points often put their 5 GHz radio on one, and a scan
       without them left the phone on the slower 2.4 GHz radio. The scan is
       passive, so a DFS channel is only listened to. */
    static const unsigned channels[]={
        5180,5200,5220,5240,5745,5765,5785,5805,5825,
        2412,2417,2422,2427,2432,2437,2442,2447,2452,2457,2462,
        5260,5280,5300,5320,
        5500,5520,5540,5560,5580,5600,5620,5640,5660,5680,5700,5720,
    };
    enum { count_channels=sizeof(channels)/sizeof(channels[0]) };
    uint8_t packet[1280];
    unsigned words[320]={0}, count=0;
    if (wmi_scan_stage==1) {
        words[0]=0x3003;
        words[1]=(0x4fu<<16)|4;
        words[2]=count_channels;
        words[3]=(0x12u<<16)|(28*count_channels);
        count=4;
        for (unsigned i=0;i<count_channels;++i) {
            unsigned mhz=channels[i];
            words[count++]=(0x50u<<16)|24;
            words[count++]=mhz;
            words[count++]=mhz;
            words[count++]=0;
            /* Passive with HT/VHT receive; DFS (bit 10) on 5250-5730 MHz. */
            words[count++]=mhz<5000?0x881:mhz>5250&&mhz<5730?0x1c80:0x1880;
            words[count++]=(40u<<8)|(40u<<16);
            words[count++]=40u<<8;
        }
    } else if (wmi_scan_stage==2) {
        if (wmi_wanted_set) for (unsigned i=0;i<6;++i) wmi_mac[i]=wmi_wanted[i];
        count=fg_vdev_create(words, wmi_mac);
    } else {
        count=fg_scan_start_fields(words, wmi_scan_id, WMI_SCAN_REQUESTOR, count_channels,
                                   wlan_passive_dwell_ms());
        words[count++]=(0x10u<<16)|(4*count_channels);
        for (unsigned i=0;i<count_channels;++i) words[count++]=channels[i];
        words[count++]=0x13u<<16;
        words[count++]=(0x13u<<16)|8;
        words[count++]=0xffffffff;
        words[count++]=0x0000ffff;
        words[count++]=0x11u<<16;
    }
    for (unsigned i=0;i<count;++i) wlfw_put(packet+4*i,words[i],4);
    if (wlan_htc_send(wmi_endpoint,packet,count*4)) {
        log_value("wlan WMI: passive scan command sent ",words[0]);
        ++wmi_scan_stage;
#ifdef FOGONA_RADIO
        if (wmi_scan_stage == 3) wlan_vdev_created = 1;
        if (wmi_scan_stage == 4) scan_timing = (struct FgScanTiming){0};
#endif
        wmi_scan_due=read_counter()+read_cntfrq()/10;
    }
}

#ifdef FOGONA_JOIN
#ifdef FOGONA_RADIO
#define FG_WIFI_METRICS (fg_wifi_totals((volatile struct FgWlanHandoff *)(uintptr_t)FG_WLAN_HANDOFF))
#define FG_WIFI_COUNT(field) (++FG_WIFI_METRICS->field)
#else
#define FG_WIFI_COUNT(field) ((void)0)
#endif
#include "fogona-station-wire.inc"
#ifdef FOGONA_WPA
#include "fogona-wpa-wire.inc"
#endif
#endif

static unsigned wlan_passive_dwell_ms(void)
{
#ifdef FOGONA_RADIO
    return fg_scan_passive_dwell_ms(station_stage == JOIN_ASSOCIATED, peer_authorized != 0);
#else
    return fg_scan_passive_dwell_ms(0, 0);
#endif
}

static void wlan_htc_frame(volatile const uint8_t *p, unsigned count,
                           void (*log_value)(const char *, unsigned long))
{
    if (count<10 || count>CE_RX_BYTES) return;
    unsigned endpoint=p[0], flags=p[1], bytes=p[2]|p[3]<<8;
    if (bytes>count-8 || bytes<2) return;
    if (flags & 2) {
        unsigned trailer=p[4];
        if (trailer>bytes-2) return;
        bytes-=trailer;
    }
    if (endpoint==0) {
        unsigned op=p[8]|p[9]<<8;
        log_value("wlan HTC: control message ",op);
        if (op==1 && bytes>=8 && !htc_state) {
            unsigned credit=p[10]|p[11]<<8;
            unsigned unit=p[12]|p[13]<<8;
            log_value("wlan HTC: ready credits ",credit);
            log_value("wlan HTC: credit size ",unit);
            if (!credit || !unit || !p[14]) return;
            if (credit>255) credit=255;
            const uint8_t htt[]={2,0,0,3,8,0,0,0};
            if (wlan_htc_send(0,htt,sizeof(htt))) {
                htc_state=4;
                htc_credit=credit;
            }
        } else if (op==3 && bytes>=8 && htc_state==4) {
            unsigned service=p[10]|p[11]<<8, status=p[12], eid=p[13];
            if (service!=0x300) return;
            log_value("wlan HTC: HTT status ",status);
            if (!status && eid && eid<16) {
                htt_endpoint=eid;
                log_value("wlan HTC: HTT endpoint ",eid);
            }
            const uint8_t wmi[]={2,0,0,1,8,htc_credit,0,0};
            if (wlan_htc_send(0,wmi,sizeof(wmi))) htc_state=1;
        } else if (op==3 && bytes>=8 && htc_state==1) {
            unsigned service=p[10]|p[11]<<8, status=p[12], eid=p[13];
            if (service!=0x100 || status || !eid || eid>=16) return;
            log_value("wlan HTC: WMI endpoint ",eid);
            wmi_endpoint=eid;
            const uint8_t setup[]={5,0,0,0,0,0,0,0,0,0,0,0};
            if (wlan_htc_send(0,setup,sizeof(setup))) htc_state=2;
        }
    } else if (endpoint==htt_endpoint && htc_state==2) {
#ifdef FOGONA_WPA
        station_htt_event(p+8,bytes,log_value);
#endif
        static unsigned logged;
        if (logged++<16) log_value("wlan HTT: indication and length ",((unsigned long)p[8]<<32)|bytes);
        if (htt_version_sent && p[8]==0 && bytes>=4) {
            htt_version_seen=1;
            log_value("wlan HTT: major and minor ",((unsigned long)p[10]<<32)|p[9]);
        }
    } else if (endpoint==wmi_endpoint && htc_state==2 && bytes>=4) {
        unsigned message=p[8]|p[9]<<8|(unsigned)p[10]<<16;
        unsigned pdev_stats=0;
        if (message==0x7001) {
            static unsigned logged_mgmt;
            unsigned verbose=logged_mgmt++<4;
            unsigned offset=12;
#ifdef FOGONA_JOIN
            unsigned frame_size=0;
            int rssi = 0;
#endif
            if (verbose) log_value("wlan RF: WMI management event bytes ",bytes);
            while (offset+4<=bytes+8) {
                unsigned length=p[offset]|p[offset+1]<<8, tag=p[offset+2]|p[offset+3]<<8;
                offset+=4;
                if (length>bytes+8-offset) break;
                if (verbose) {
                    log_value("wlan RF: management TLV tag and bytes ",(tag<<16)|length);
                    if (tag==17 && length) log_value("wlan RF: management frame type ",p[offset]);
                }
#ifdef FOGONA_JOIN
                if (tag==44 && length>=24) {
                    frame_size=wlan_dma_load32(p+offset+16);
                    unsigned snr = wlan_dma_load32(p+offset+4);
                    rssi = snr && snr < 95 ? (int)snr - 95 : 0;
                }
                if (tag==17 && frame_size>=24 && frame_size<=length && frame_size<=768) {
                    uint8_t frame[768];
                    for (unsigned j=0;j<frame_size;++j) frame[j]=p[offset+j];
                    station_accept_management(frame,frame_size,rssi,log_value);
                }
#endif
                if (tag==17 && length>=24 && (p[offset]&0xfc)==0x80) {
                    ++wmi_beacons;
                    unsigned ap=0;
                    while (ap<wmi_aps) {
                        unsigned i=0;
                        while (i<6 && wmi_bssid[ap][i]==p[offset+16+i]) ++i;
                        if (i==6) break;
                        ++ap;
                    }
                    if (ap==wmi_aps && wmi_aps<64) {
                        for (unsigned i=0;i<6;++i) wmi_bssid[ap][i]=p[offset+16+i];
                        ++wmi_aps;
                    }
                    break;
                }
                offset+=length;
            }
            return;
        }
        log_value("wlan WMI: event ",message);
        log_value("wlan WMI: event bytes ",bytes);
        unsigned service_bitmap_seen = 0;
        for (unsigned i=12, end=bytes+8; i+4<=end;) {
            unsigned size=p[i]|p[i+1]<<8, tag=p[i+2]|p[i+3]<<8;
            i+=4;
            if (size>end-i) break;
            log_value("wlan WMI: TLV tag and bytes ",(tag<<16)|size);
            if (message==1 && (i==16 || tag==18)) {
                for (unsigned j=0; j+4<=size && j<112; j+=4) {
                    unsigned v=p[i+j]|p[i+j+1]<<8|(unsigned)p[i+j+2]<<16|(unsigned)p[i+j+3]<<24;
                    log_value("wlan WMI: service-ready data word ",((unsigned long)(j/4)<<32)|v);
                }
            }
            // SERVICE_READY contains more than one UINT32 array. Only its first
            // array is the service bitmap (one low nibble per little-endian word).
            if (message==1 && tag==16 && !service_bitmap_seen) {
                service_bitmap_seen = 1;
                static const unsigned services[]={1,29,61,65,76};
                for (unsigned j=0;j<sizeof(services)/sizeof(services[0]);++j) {
                    unsigned id=services[j];
                    unsigned offset = 4 * (id / 4);
                    unsigned set = offset + 4 <= size && ((wlan_dma_load32(p+i+offset) >> (id%4)) & 1);
                    log_value("wlan WMI: service ID and enabled ",((unsigned long)id<<32)|set);
#ifdef FOGONA_RADIO
                    if (id==29) { // WMI_TLV_SERVICE_STA_KEEP_ALIVE
                        keepalive_supported = set;
                        FG_WIFI_METRICS->keepalive_capability = set ? 2 : 1;
                    }
#endif
                    if (id==61) extscan_available=set;
                }
            }
            if (message==1 && tag==32 && size>=80 && wlan_dma_load32(p+i+4)==0x01000000 &&
                wlan_dma_load32(p+i+12)==0x5f414351 && wlan_dma_load32(p+i+16)==0x4c4d &&
                !wlan_dma_load32(p+i+18*4)) {
                unsigned chains=wlan_dma_load32(p+i+9*4);
                if (chains>=1 && chains<=3) {
                    wmi_chain_mask=(1u<<chains)-1;
                    for (unsigned j=0;j<6;++j) wmi_abi[j]=wlan_dma_load32(p+i+4+4*j);
                    wmi_service_ready=1;
                    log_value("wlan WMI: RF chains ",chains);
                }
            }
            if (message==2 && tag==35 && size>=36) {
                unsigned status=wlan_dma_load32(p+i+32);
                log_value("wlan WMI: init status ",status);
                if (!status && wmi_init_sent && !wmi_scan_stage) {
                    unsigned any=0;
                    for (unsigned j=0;j<6;++j) any|=(wmi_factory[j]=p[i+24+j]);
                    if (!any || (wmi_factory[0]&1)) for (unsigned j=0;j<6;++j) wmi_factory[j]=0;
                    /* Never the factory's address for Wi-Fi: it is the same on
                       every network. Radio's choice, or until it makes one a
                       locally administered one from the counter. */
                    unsigned long stamp=read_counter();
                    wmi_mac[0]=2;
                    for (unsigned j=1;j<6;++j) wmi_mac[j]=(stamp>>(8*(j-1)));
                    wmi_scan_stage=1;
                    wmi_scan_due=read_counter()+read_cntfrq()/4;
                }
            }
#ifdef FOGONA_JOIN
#ifdef FOGONA_RADIO
            // The stopped-event payload is a single little-endian vdev_id.
            if (message == 0x5002 && tag == 41 && size >= 4 && stop_pending && !wlan_dma_load32(p + i))
                station_stopped = 1;
            // The interface is gone (station_address.h): make it again.
            if (message == FG_VDEV_DELETE_RESP && station_stage == JOIN_WAIT_DELETE)
                station_stage = JOIN_CREATE;
#endif
            if (message==0x5001 && tag==40 && size>=16 && station_stage==JOIN_WAIT_VDEV) {
                unsigned status=wlan_dma_load32(p+i+12);
                log_value("wlan join: station start status ",status);
#ifdef FOGONA_RADIO
                if (status) vdev_started = 0;
#endif
                station_stage=status?JOIN_FAILED:JOIN_PEER;
            }
#endif
#ifdef FOGONA_WPA
#ifdef FOGONA_RADIO
            if (message == 0x6001 && tag == 43 && size >= 12 && peer_authorized) {
                unsigned mac = 0;
                while (mac < 6 && p[i + 4 + mac] == station_bssid[mac]) ++mac;
                if (mac == 6) {
                    FG_WIFI_COUNT(kickout);
                    fg_wifi_event(FG_LINK_LOST, 0);
                    peer_authorized = 0;
                    station_stage = JOIN_FAILED;
                }
            }
#endif
#ifdef FOGONA_RADIO
            // wmi_vdev_install_key_complete_event_fixed_param (tag 42).
            if (message == 0x5003 && tag == 42 && size >= 24 && gtk_witness.pending) {
                unsigned mac = 0;
                while (mac < 6 && p[i + 4 + mac] == station_bssid[mac]) ++mac;
                if (fg_gtk_completed(&gtk_witness, wlan_dma_load32(p + i + 12),
                                     wlan_dma_load32(p + i + 16), wlan_dma_load32(p + i),
                                     mac == 6, peer_authorized && station_stage == JOIN_ASSOCIATED
                                         && supplicant_state == 2, wlan_dma_load32(p + i + 20)))
                    FG_WIFI_METRICS->gtk_install_seen = 1;
            }
#endif
            if (message==0x5003 && tag==42 && size>=24 && key_installed<key_head) {
                unsigned result=wlan_dma_load32(p+i+20);
                log_value("wlan WPA2: key install status ",result);
                if (!result) ++key_installed;
                else { FG_WIFI_COUNT(key_install_fail); supplicant_state=3; }
            }
#endif
            if (message==0x4002 && tag==38 && size>=36) {
                unsigned frequency=wlan_dma_load32(p+i+4), flags=wlan_dma_load32(p+i+8);
                unsigned noise=wlan_dma_load32(p+i+12), rxclear=wlan_dma_load32(p+i+16);
                unsigned cycles=wlan_dma_load32(p+i+20), frames=wlan_dma_load32(p+i+32);
                log_value("wlan RF: channel statistics frequency and flags ",((unsigned long)frequency<<32)|flags);
                log_value("wlan RF: channel noise and RX frames ",((unsigned long)noise<<32)|frames);
                log_value("wlan RF: channel cycle and clear counters ",((unsigned long)cycles<<32)|rxclear);
            }
            if (message==0x2c001 && tag==0x139 && size>=24) {
                log_value("wlan RF: extended scan status ",wlan_dma_load32(p+i+20));
            } else if (message==0x2c002 && tag==0x138 && size>=24) {
                unsigned event=wlan_dma_load32(p+i+12);
                log_value("wlan RF: extended scan operation ",event);
                if (event==2) extscan_done=1;
            } else if (message==0x2c004 && tag==0x13d && size>=44) {
                log_value("wlan RF: cached access point count ",wlan_dma_load32(p+i+32));
            }
            if (message==0x1d004 && tag==0x46 && size>=8)
                pdev_stats=wlan_dma_load32(p+i+4)==1;
            if (message==0x1d004 && tag==0x11 && pdev_stats && size>=28) {
                unsigned tx=wlan_dma_load32(p+i+4), rx=wlan_dma_load32(p+i+8);
                unsigned phys=wlan_dma_load32(p+i+20);
                log_value("wlan RF: pdev TX and RX counters ",((unsigned long)tx<<32)|rx);
                log_value("wlan RF: pdev PHY error count ",phys);
            }
            if (message==0x3001 && tag==36 && size>=24) {
                unsigned kind=wlan_dma_load32(p+i), reason=wlan_dma_load32(p+i+4);
                unsigned request=wlan_dma_load32(p+i+12), scan=wlan_dma_load32(p+i+16);
                if (request==WMI_SCAN_REQUESTOR && scan==wmi_scan_id) {
#ifdef FOGONA_RADIO
                    if (wlan_dma_load32(p+i+20) == 0) {
                        fg_scan_observe(&scan_timing, kind, read_counter() / (read_cntfrq() / 1000));
                        if (kind == FG_WMI_SCAN_COMPLETED && !reason) {
                            scan_timing.sample.values.result_count = fg_station_scan_result_count();
                            __atomic_store_n(&FG_WIFI_METRICS->last_scan_sample, scan_timing.sample.word, __ATOMIC_RELAXED);
                        }
                    }
#endif
                    log_value("wlan RF: scan event and reason ",((unsigned long)kind<<32)|reason);
                    if (kind==8) log_value("wlan RF: scanned frequency ",wlan_dma_load32(p+i+8));
                    if (kind&0x72) {
#ifndef FOGONA_WPA
                        wmi_scan_stats_pending=1;
#endif
#ifdef FOGONA_JOIN
                        if (kind==2 && !reason) station_scan_done=1;
#ifdef FOGONA_RADIO
                        else wlan_scan_failed=1;
                        fg_wifi_event(wlan_scan_failed ? FG_SCAN_FAIL : FG_SCAN_OK, reason);
#endif
#endif
                        log_value("wlan RF: beacon frames received ",wmi_beacons);
                        log_value("wlan RF: unique access points ",wmi_aps);
                        log_value("wlan HTT: beacon frames received ",htt_beacons);
                    }
                }
            }
            i+=size;
        }
        if (message==0x4009 && wmi_service_ready && !wmi_init_sent) {
            wmi_init_sent=wlan_wmi_init();
            log_value("wlan WMI: init sent ",wmi_init_sent);
        }
    }
}

static void wlan_receive_once(void (*log_value)(const char *, unsigned long))
{
    if (!ce_receive) return;

#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
    wlan_report_dma(log_value);
#endif
    if (wmi_scan_stage && htt_endpoint && !htt_version_sent) {
        const uint8_t version[4]={0};
        htt_version_sent=wlan_htc_send(htt_endpoint,version,sizeof(version));
        if (htt_version_sent) log_value("wlan HTT: version requested ",htt_endpoint);
    }
    if (htt_version_seen && !htt_bank_sent) {
        htt_bank_sent=wlan_htt_frag_bank();
        if (htt_bank_sent) log_value("wlan HTT: fragment descriptor bank configured ",1);
    } else if (htt_bank_sent && !htt_rx_posted) {
        htt_rx_posted=wlan_htt_rx_ring();
        if (htt_rx_posted) log_value("wlan HTT: RX buffers posted ",HTT_RX_COUNT-1);
    } else if (htt_rx_posted && !htt_aggregation_sent) {
        const uint8_t config[]={5,64,3,0};
        htt_aggregation_sent=wlan_htc_send(htt_endpoint,config,sizeof(config));
        if (htt_aggregation_sent) log_value("wlan HTT: aggregation configuration sent ",1);
    }
#ifndef FOGONA_RADIO
    if (htt_rx_posted) wlan_htt_observe(log_value);
#endif
    wlan_wmi_passive_scan(log_value);
#ifdef FOGONA_JOIN
    station_poll(log_value);
#ifdef FOGONA_WPA
    station_wpa_tick(log_value);
#endif
#endif
    if (wmi_scan_stats_pending && wlan_wmi_request_pdev_stats()) {
        wmi_scan_stats_pending=0;
        log_value("wlan RF: requested aggregate pdev stats ",1);
    }
    for (unsigned i=0;i<sizeof(receive_pipes)/sizeof(receive_pipes[0]);++i) {
        unsigned index=receive_pipes[i];
        if (!(ce_receive&(1u<<index))) continue;
        unsigned slot=ce_read_index[index];
        volatile struct WlanCeSlot *ring=(volatile struct WlanCeSlot *)(unsigned long)(WLAN_DMA_PA+index*4096);
        unsigned count=ring[slot].bytes;
        if (!count) continue;
        fence();
        unsigned arena=0x10000+index*0x10000;
        volatile const uint8_t *p=(volatile const uint8_t *)(unsigned long)(WLAN_DMA_PA+arena+slot*CE_RX_BYTES);
        static unsigned extra[12];
        if (index>2 && extra[index]++<8) {
            log_value("wlan HTT: additional pipe and bytes ",((unsigned long)index<<32)|count);
        }
        wlan_htc_frame(p,count,log_value);
        ring[slot].address=WLAN_DMA_IOVA+arena+slot*CE_RX_BYTES;
        ring[slot].bytes=0; ring[slot].flags=0; ring[slot].hash=0;
        fence();
        unsigned new_write=slot;
        dma_write(WLAN_CE_BASE+index*4096+0x40,new_write);
        ce_read_index[index]=(slot+1)&(CE_RX_COUNT-1);
    }
}

#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
static void audit_wlan_bus(void (*log_value)(const char *, unsigned long))
{
    enum { WLAN = 0x0c800000, CE = 0x0ca40000, SMMU = 0x0c600000 };
    log_value("wlan bus: SMMU control ", *word(SMMU));
    log_value("wlan bus: SMMU ID0 ", *word(SMMU+0x20));
    log_value("wlan bus: SMMU ID1 ", *word(SMMU+0x24));
    unsigned free = 0;
    for (unsigned n = 0; n < 50; ++n) {
        unsigned smr = *word(SMMU+0x800+4*n);
        unsigned s2cr = *word(SMMU+0xc00+4*n);
        unsigned id = smr & 0x7fff, mask = (smr >> 16) & 0x7fff;
        unsigned valid = (smr >> 31) || (s2cr & (1u<<10));
        if (!valid) ++free;
        else if (!((id ^ 0x1a0) & ~mask)) {
            log_value("wlan bus: SMMU stream match register ", n);
            log_value("wlan bus: SMMU stream route ", ((unsigned long)smr<<32)|s2cr);
        }
    }
    log_value("wlan bus: SMMU free stream entries ", free);
    log_value("wlan bus: reading CE registers ", CE);
    log_value("wlan bus: CE0 src ring size ", *word(CE+8));
    log_value("wlan bus: CE0 control ", *word(CE+0x18));
    log_value("wlan bus: CE2 dst ring size ", *word(CE+0x2000+0x14));

}

#endif

static unsigned wlfw_request(enum WlfwStage stage, uint8_t *out, unsigned txn)
{
    unsigned opcode, end = 7;
    if (stage == WLFW_NEW) {
        opcode = 0x20;
        const uint8_t indication[] = {0x10,1,0,1, 0x13,1,0,1, 0x15,4,0,0x4c,0x45,0x4e,0x4b};
        for (unsigned i = 0; i < sizeof(indication); ++i) out[end++] = indication[i];
    } else if (stage == WLFW_DAEMON_REGISTER) {
        opcode=0x20;
        wlfw_tlv(out,&end,0x10,1,1); /* Firmware-ready subscription. */
        wlfw_tlv(out,&end,0x11,1,1); /* Calibration download requests. */
        wlfw_tlv(out,&end,0x12,1,1); /* Calibration update requests. */
        wlfw_tlv(out,&end,0x15,4,0x444d4f4e); /* Motorola's DMON client ID. */
    } else if (stage == WLFW_REGISTERED) {
        opcode = 0x2d;
        out[end++] = 1; out[end++] = 8; out[end++] = 0;
        wlfw_put(out+end, FOGONA_MSA_START, 8); end += 8;
        out[end++] = 2; out[end++] = 4; out[end++] = 0;
        wlfw_put(out+end, FOGONA_MSA_SIZE, 4); end += 4;
    } else if (stage == WLFW_MSA_MAPPED) {
        opcode = 0x2e;
    } else if (stage == WLFW_MSA_REPLIED || stage == WLFW_DAEMON_CAP) {
        opcode = 0x24;
    } else if (stage == WLFW_BDF) {
        opcode = 0x25;
        unsigned size = wlfw_file_size();
        unsigned offset = wlfw_segment * 6144;
        if (offset >= size) return 0;
        unsigned bytes = size - offset;
        if (bytes > 6144) bytes = 6144;
        wlfw_tlv(out, &end, 1, 1, 1);
        wlfw_tlv(out, &end, 0x10, 4, 0);
        wlfw_tlv(out, &end, 0x11, 4, size);
        wlfw_tlv(out, &end, 0x12, 4, wlfw_segment);
        out[end++] = 0x13;
        wlfw_put(out+end, bytes+2, 2); end += 2;
        wlfw_put(out+end, bytes, 2); end += 2;
        const uint8_t *file = wlfw_file ? wlan_board_blob : wlan_regdb_blob;
        for (unsigned i = 0; i < bytes; ++i) out[end++] = file[offset+i];
        wlfw_tlv(out, &end, 0x14, 1, offset+bytes == size);
        wlfw_tlv(out, &end, 0x15, 1, wlfw_file ? 0 : 4);

    } else if (stage == WLFW_READY) {
        opcode = 0x23;
        end = wlfw_copy_engine_cfg(out, end);
    } else if (stage == WLFW_CONFIGURED) {
        opcode = 0x22;
        wlfw_tlv(out, &end, 1, 4, 0); /* mission mode */
        wlfw_tlv(out, &end, 0x10, 1, 0); /* hardware debug off */
    } else if (stage == WLFW_CAL_REPORT) {
        opcode = 0x26;
        wlfw_tlv(out, &end, 1, 1, 0);
    } else return 0;

    out[0] = 0;
    wlfw_put(out+1, txn, 2);
    wlfw_put(out+3, opcode, 2);
    wlfw_put(out+5, end-7, 2);
    return end;
}

static int wlfw_regions(const uint8_t *data, unsigned bytes,
                        void (*log_value)(const char *, unsigned long))
{
    if (!bytes || data[0] > 2 || bytes != 1 + 13u*data[0]) return 0;
    struct Region { unsigned base, size, secure; } regions[2];
    for (unsigned i = 0; i < data[0]; ++i) {
        const uint8_t *entry = data + 1 + 13*i;
        unsigned long base = wlfw_get(entry, 8), size = wlfw_get(entry+8, 4);
        unsigned secure = entry[12];
        log_value("modem: WLAN MSA base ", base);
        log_value("modem: WLAN MSA region size ", size);
        log_value("modem: WLAN MSA secure flag ", secure);
        if (base < FOGONA_MSA_START || base >= FOGONA_MSA_START + FOGONA_MSA_SIZE ||
            size == 0 || size > FOGONA_MSA_START + FOGONA_MSA_SIZE - base ||
            ((base|size) & 4095u) || secure > 1) return 0;
        if (i && base < regions[0].base + regions[0].size && regions[0].base < base + size)
            return 0;
        regions[i] = (struct Region){base, size, secure};
    }
    /* Motorola's Adrastea driver hands this fixed carve-out to WLFW without
       reassigning it from HLOS. The AP has no role in the DSP's mappings. */
    return 1;
}

static void wlfw_receive(const uint8_t *in, unsigned bytes,
                         void (*log_value)(const char *, unsigned long))
{
    if (bytes < 7 || wlfw_get(in+5, 2) != bytes - 7) return;
    unsigned opcode = wlfw_get(in+3, 2);
    if (in[0] == 4) {
        log_value("modem: WLFW indication ", opcode);
        if (opcode == 0x2b) {
            wlfw_seen_msa = 1;
            if (wlfw_stage == WLFW_CAP_DONE) wlfw_stage = WLFW_DAEMON_REGISTER;
        }
        if (opcode == 0x28 || opcode == 0x2a) {
            if (bytes>=14 && in[7]==1 && wlfw_get(in+8,2)==4)
                log_value("modem: WLFW calibration file ID ",wlfw_get(in+10,4));
        }
        if (opcode == 0x21 && wlfw_stage < WLFW_READY) {
            log_value("modem: WLFW firmware ready ", 1);
            wlfw_stage = WLFW_READY;
        }
        return;
    }
    if (in[0] != 2 || wlfw_get(in+1, 2) != wlfw_txn) return;
    log_value("modem: WLFW response ", opcode);
    const uint8_t *region = 0;
    unsigned region_bytes = 0;
    unsigned result = 0xffffffffu;
    for (unsigned i = 7; i < bytes;) {
        if (bytes - i < 3) return;
        unsigned tag = in[i], len = wlfw_get(in+i+1, 2);
        i += 3;
        if (len > bytes - i) return;
        if (tag == 2 && len == 4) result = wlfw_get(in+i,4);
        if (tag == 3 && opcode == 0x2d) { region = in+i; region_bytes = len; }
        if (tag == 0x10 && opcode == 0x20 && len == 8)
            log_value("modem: WLFW status ", wlfw_get(in+i,8));
        if (opcode == 0x24 && len >= 4) {
            if (tag == 0x10) log_value("modem: WLAN chipset ID ", wlfw_get(in+i,4));
            if (tag == 0x11) {
                wlfw_board_id = wlfw_get(in+i,4);
                log_value("modem: WLAN board ID ", wlfw_board_id);
            }
            if (tag == 0x12) log_value("modem: WLAN SoC ID ", wlfw_get(in+i,4));
            if (tag == 0x13) log_value("modem: WLAN firmware version ", wlfw_get(in+i,4));
        }
        i += len;
    }
    log_value("modem: WLFW QMI result ", result);
    int last_segment = opcode == 0x25 && (wlfw_segment+1)*6144 >= wlfw_file_size();
    if (result) { wlfw_stage = WLFW_FAILED; return; }
    if (opcode == 0x20) wlfw_stage = wlfw_stage == WLFW_DAEMON_REGISTER ? WLFW_DAEMON_CAP : WLFW_REGISTERED;
    if (opcode == 0x2d) wlfw_stage = region && wlfw_regions(region, region_bytes, log_value) ?
                                      WLFW_MSA_MAPPED : WLFW_FAILED;
    if (opcode == 0x2e) wlfw_stage = WLFW_MSA_REPLIED;
    if (opcode == 0x24) {
        log_value("modem: WLAN effective board file ID ",wlfw_board_id);
        if (wlfw_stage == WLFW_DAEMON_CAP) wlfw_stage = WLFW_BDF;
        else wlfw_stage = wlfw_seen_msa ? WLFW_DAEMON_REGISTER : WLFW_CAP_DONE;
    }
    if (opcode == 0x25 && last_segment) {
        if (wlfw_file) wlfw_stage = WLFW_CAL_REPORT;
        else { wlfw_file = 1; wlfw_segment = 0; }
    } else if (opcode == 0x25) ++wlfw_segment;
    if (opcode == 0x23) wlfw_stage = WLFW_CONFIGURED;
    if (opcode == 0x22) {
        log_value("modem: WLAN mission mode accepted ", 1);
        wlfw_stage = WLFW_MISSION;
#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
        if (arm_ap_watchdog()) {
            log_value("wlan bus: protected audit started ", 1);
            audit_wlan_bus(log_value);
            if (wlan_dma_context(log_value)) {
#else
        {
            {
#endif
            log_value("wlan DMA: initializing read index buffer ",1);
                wlan_config_rri();
                log_value("wlan DMA: read index buffer ",*word(WLAN_CE_BASE+0xc004));
                if (wlan_ce_config_tx(0) && wlan_ce_config_tx(3) && wlan_ce_config_tx(4) && wlan_ce_config_rx(1) && wlan_ce_config_rx(2)) {
                    const unsigned extra[]={9,10};
                    ce_receive=(1u<<1)|(1u<<2);
                    for (unsigned i=0;i<sizeof(extra)/sizeof(extra[0]);++i) {
                        if (wlan_ce_config_rx(extra[i])) ce_receive|=1u<<extra[i];
                    }
                    log_value("wlan DMA: RX ring mask ",ce_receive);
                }
            }
#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
#ifdef FOGONA_WPA
            station_watchdog=1;
#else
            disarm_ap_watchdog();
#endif
            log_value("wlan bus: protected audit completed ", 1);
#endif
        }
    }
    if (opcode == 0x26 && wlfw_stage < WLFW_READY) wlfw_stage = WLFW_WAIT_READY;
}

/* Keep a blocked response with its inbound GLINK intent. That intent is
 * returned only after the response commits, so its slot cannot be reused. */
static struct DeferredReply {
    unsigned src, dst, bytes, done_sent;
    uint8_t payload[80];
} deferred[8];

enum { FG_GLINK_REASM_SLOTS = 4 };
struct GlinkReasmSlot {
    uint8_t active;
    uint8_t intent_id;
    uint16_t _pad;
    uint32_t expected;
    uint32_t received;
    uint8_t data[QRTR_INTENT_BYTES];
};

static struct GlinkReasmSlot glink_reasm[FG_GLINK_REASM_SLOTS];
static uint8_t qrtr_rx_scratch[QRTR_INTENT_BYTES];

void fg_glink_reasm_reset(void)
{
    for (unsigned i = 0; i < FG_GLINK_REASM_SLOTS; ++i) {
        glink_reasm[i].active = 0;
        glink_reasm[i].intent_id = 0;
        glink_reasm[i].expected = 0;
        glink_reasm[i].received = 0;
    }
}

/* Reassemble GLINK_DATA / GLINK_DATA_CONT chunks by intent ID.
 * Returns:
 *   1 = complete packet in *out_buf / *out_len
 *   0 = intermediate chunk buffered (wait for GLINK_DATA_CONT; do not release intent yet)
 *  -1 = malformed / oversized / unmatched chunk */
int fg_glink_reasm_feed(int is_cont, unsigned intent_id, const uint8_t *chunk,
                        unsigned bytes, unsigned left,
                        const uint8_t **out_buf, unsigned *out_len)
{
    if (!chunk || intent_id == 0 || intent_id > 8) return -1;
    if (is_cont) ++glink_cont_frames;

    int match = -1;
    for (unsigned i = 0; i < FG_GLINK_REASM_SLOTS; ++i) {
        if (glink_reasm[i].active && glink_reasm[i].intent_id == intent_id) {
            match = (int)i;
            break;
        }
    }

    if (!is_cont) {
        if (match >= 0) glink_reasm[match].active = 0;
        if (bytes > QRTR_INTENT_BYTES || left > QRTR_INTENT_BYTES - bytes) return -1;
        if (left == 0) {
            *out_buf = chunk;
            *out_len = bytes;
            return 1;
        }
        int free_slot = -1;
        for (unsigned i = 0; i < FG_GLINK_REASM_SLOTS; ++i) {
            if (!glink_reasm[i].active) { free_slot = (int)i; break; }
        }
        if (free_slot < 0) return -1;
        struct GlinkReasmSlot *s = &glink_reasm[free_slot];
        s->active = 1;
        s->intent_id = (uint8_t)intent_id;
        s->expected = bytes + left;
        s->received = bytes;
        for (unsigned i = 0; i < bytes; ++i) s->data[i] = chunk[i];
        return 0;
    }

    if (match < 0) return -1;
    struct GlinkReasmSlot *s = &glink_reasm[match];
    if (bytes > s->expected - s->received || left > s->expected - s->received - bytes ||
        s->received + bytes + left != s->expected) {
        s->active = 0;
        return -1;
    }
    for (unsigned i = 0; i < bytes; ++i) s->data[s->received + i] = chunk[i];
    s->received += bytes;
    if (left == 0) {
        s->active = 0;
        *out_buf = s->data;
        *out_len = s->received;
        return 1;
    }
    return 0;
}

static int rfs_request_bytes(unsigned credit, const uint8_t *frame, unsigned frame_bytes,
                             volatile uint32_t *ctrl, struct Item tx, struct RemoteIntents *intents,
                             void (*log_value)(const char *, unsigned long))
{
    if (frame_bytes < 16) return 0;
    unsigned first = qrtr_le32(frame), type, src, node, dst, header, body, confirm;
    if (first == 1 && frame_bytes >= 32) {
        type = qrtr_le32(frame + 4);
        node = qrtr_le32(frame + 8);
        src = qrtr_le32(frame + 12);
        confirm = qrtr_le32(frame + 16);
        body = qrtr_le32(frame + 20);
        dst = qrtr_le32(frame + 28);
        header = 32;
    } else if ((first & 255u) == 3) {
        type = (first >> 8) & 255u;
        confirm = (first >> 16) & 1u;
        body = qrtr_le32(frame + 4);
        unsigned appear = qrtr_le32(frame + 8);
        node = appear & 65535u;
        src = appear >> 16;
        dst = qrtr_le32(frame + 12) >> 16;
        header = 16 + (first >> 24);
    } else return 0;

    int ephem = (dst >= QRTR_PORT_MIN && dst <= QRTR_PORT_MAX);
    int fixed = (dst == 14 || dst == 52 || dst == 64 || dst == 4096 || dst == 4097);
    if (type != 1 || (!ephem && (!fixed || node != 0)) || (!ephem && !fixed) ||
        (header & 3u) || header > frame_bytes || body > frame_bytes - header ||
        body > QRTR_INTENT_BYTES || body < 2) {
        if (type == 1 && !ephem && !fixed) {
            qrtr_drop_last_dst = dst & 0xffffu;
            if (qrtr_drop_cnt < 255u) ++qrtr_drop_cnt;
        }
        return 0;
    }
    if (dst == 14 && !rfs_enabled) return 0;

    const uint8_t *request = frame + header;
    uint8_t response[80];
    if (confirm) {
        ++qrtr_resume_rx_cnt;
        if (ctrl && tx.words && intents) {
            const uint32_t resume[] = {QRTR_RESUME_TX, 1, dst, 0, 0};
            int sent = qrtr_send_node(ctrl, tx, intents, QRTR_RESUME_TX,
                                      0xfffffffeu, node, 0xfffffffeu,
                                      (const uint8_t *)resume, sizeof(resume));
            log_value("modem: QRTR resume TX sent ", sent);
        }
    }
    if (dst == LOC_CLIENT) {
        if (src == loc.port) loc_receive(request, body, read_counter());
        return 1;
    }
    if (dst == WLFW_CLIENT || dst == WLFW_DAEMON) {
        if (src == wlfw_service_port) wlfw_receive(request, body, log_value);
        return 1;
    }
    if (dst == PD_MAPPER_PORT) {
        unsigned reply = pd_mapper_handle(request, body, response, log_value);
        if (reply) ++pd_mapper_hits;
        if (reply && ctrl && tx.words && intents &&
            !qrtr_send(ctrl, tx, intents, 1, dst, src, response, reply))
            log_value("modem: PD mapper reply deferred ", src);
        return 1;
    }
    if (dst == PDR_CLIENT) {
        if (src == wlan_notifier_port) {
            unsigned reply = pdr_receive(request, body, response, log_value);
            if (reply && ctrl && tx.words && intents &&
                qrtr_send(ctrl, tx, intents, 1, dst, src, response, reply)) {
                ++pdr_ind_acks;
                log_value("modem: WLAN PDR state acknowledged ", 1);
            }
        }
        return 1;
    }
    if (dst == 4096 || dst == 4097) {
        if (dst == 4097) {
            static unsigned transfer_frames;
            if (++transfer_frames <= 14)
                log_value("modem: TFTP incoming transfer opcode and source ",
                    ((unsigned long)src << 16) | request[0] << 8 | request[1]);
        }
        if (dst == 4096) {
            log_value("modem: TFTP listener opcode ", request[0] << 8 | request[1]);
            log_value("modem: TFTP listener packet bytes ", body);
        }
        if ((dst == 4096 || (body >= 4 && request[0] == 0 && request[1] == 5)) &&
            pending_tftp.bytes && pending_tftp.dest == src) {
            pending_tftp.bytes = 0;
        }
        if (dst == 4097 && body == 4 && request[0] == 0 && request[1] == 4) {
            tftp_read_ack(src, request, log_value);
        } else {
            uint8_t reply[TFTP_CTRL_MAX_BYTES];
            unsigned origin = 0;
            unsigned reply_bytes = tftp_handle(dst, src, request, body, reply, &origin, log_value);
            if (reply_bytes) {
                if (reply_bytes <= TFTP_CTRL_MAX_BYTES && tftp_ctrl_count < TFTP_CTRL_Q_LEN) {
                    unsigned tail_idx = (tftp_ctrl_head + tftp_ctrl_count) % TFTP_CTRL_Q_LEN;
                    struct TftpCtrlReply *q = &tftp_ctrl_q[tail_idx];
                    q->bytes = reply_bytes;
                    q->source = origin;
                    q->dest = src;
                    for (unsigned i = 0; i < reply_bytes; ++i) q->payload[i] = reply[i];
                    ++tftp_ctrl_count;
                } else {
                    ++tftp_ctrl_dropped;
                    log_value("modem: TFTP ctrl reply dropped ", reply_bytes);
                }
            }
        }
        return 1;
    }
    if (ephem) {
        for (unsigned i = 0; i < MAX_QRTR_CLIENTS; ++i) {
            if (qrtr_clients[i].active && qrtr_clients[i].port == dst && qrtr_clients[i].cb) {
                qrtr_clients[i].cb(node, src, request, body);
                return 1;
            }
        }
        if (dst >= QMI_CLIENT_DMS && dst <= QMI_CLIENT_WDS_V4) {
            fg_cell_qmi_on_rx(dst, node, src, request, body);
            return 1;
        }
        qrtr_drop_last_dst = dst & 0xffffu;
        if (qrtr_drop_cnt < 255u) ++qrtr_drop_cnt;
        return 1;
    }
    unsigned count = dst == 14 ? rfs_handle(request, body, response, log_value) :
                                memshare_handle(request, body, response, log_value);
    if (!count) return 1;
    log_value("modem: RMTFS sending reply ", (request[3] << 16) | response[10]);
    if (ctrl && tx.words && intents &&
        qrtr_send(ctrl, tx, intents, 1, dst, src, response, count))
        log_value("modem: RMTFS reply sent, op/result ", (request[3] << 16) | response[10]);
    else if (credit >= 1 && credit <= 8) {
        struct DeferredReply *reply = &deferred[credit - 1];
        reply->src = dst;
        reply->dst = src;
        reply->bytes = count;
        for (unsigned i = 0; i < count; ++i) reply->payload[i] = response[i];
        log_value("modem: RMTFS reply deferred, opcode ", request[3]);
    }
    return 1;
}

void fg_qrtr_dispatch_test_frame(const uint8_t *frame, unsigned bytes,
                                 void (*log_value)(const char *, unsigned long))
{
    if (!rfs_request_bytes(0, frame, bytes, 0, (struct Item){0}, 0, log_value))
        qrtr_server_bytes(frame, bytes, log_value);
}

static char fg_modem_crash_reason[128];
static uint8_t fg_modem_crash_captured;
static struct FgCrashDiagHandoff fg_crash_diag;
static uint8_t fg_modem_fatal_seen;
static uint8_t fg_transport_lost_emitted;
static unsigned fg_smem611_poll_tries;

static void fg_modem_teardown_transport(volatile struct FgWlanHandoff *status, unsigned trigger_flag);

unsigned fg_modem_crash_copy(char *out, unsigned cap)
{
    if (!out || !cap) return 0;
    unsigned i = 0;
    for (; i + 1 < cap && fg_modem_crash_reason[i]; ++i)
        out[i] = fg_modem_crash_reason[i];
    out[i] = 0;
    return i;
}

void fg_modem_crash_diag_copy(struct FgCrashDiagHandoff *out)
{
    if (!out) return;
    *out = fg_crash_diag;
}

static void fg_crash_diag_sync(volatile struct FgWlanHandoff *status)
{
#ifdef FOGONA_RADIO
    if (!status) status = (volatile struct FgWlanHandoff *)(uintptr_t)FG_WLAN_HANDOFF;
    if ((uintptr_t)status == (uintptr_t)FG_WLAN_HANDOFF) {
        volatile uint8_t *dst =
            (volatile uint8_t *)(uintptr_t)(FG_WLAN_HANDOFF + FG_CRASH_DIAG_HANDOFF_OFFSET);
        const uint8_t *src = (const uint8_t *)&fg_crash_diag;
        for (unsigned i = 0u; i < sizeof(fg_crash_diag); ++i) dst[i] = src[i];
    }
#else
    (void)status;
#endif
}

static int fg_is_sfr_init_banner(const char *s)
{
    static const char pfx[] = "SFR Init:";
    for (unsigned i = 0; pfx[i]; ++i) {
        if (s[i] != pfx[i]) return 0;
    }
    return 1;
}

static void fg_copy_sanitized_line(const volatile uint8_t *src, unsigned bytes,
                                   char *out, unsigned cap)
{
    if (!out || !cap) return;
    unsigned pos = 0u;
    for (unsigned i = 0u; i < bytes && pos + 1u < cap; ++i) {
        uint8_t c = src[i];
        if (!c) break;
        out[pos++] = (c >= 32u && c < 127u) ? (char)c : '.';
    }
    out[pos] = 0;
}

static const volatile uint8_t *fg_find_substr(const volatile uint8_t *hay, unsigned hlen,
                                              const char *needle)
{
    unsigned nlen = 0u;
    while (needle[nlen]) ++nlen;
    if (!nlen || hlen < nlen) return 0;
    for (unsigned i = 0u; i <= hlen - nlen; ++i) {
        unsigned j = 0u;
        while (j < nlen && hay[i + j] == (uint8_t)needle[j]) ++j;
        if (j == nlen) return hay + i;
    }
    return 0;
}

/* Compact ERR_LOG_SMEM_ITEM (SMEM 611) keeping "EF:..." and "Registers:..." within 191 chars. */
static void fg_format_smem611(const volatile uint8_t *raw, unsigned bytes,
                              char *out, unsigned cap)
{
    if (!out || !cap) return;
    out[0] = 0;
    if (!raw || !bytes) return;
    unsigned scan = bytes > 4096u ? 4096u : bytes;
    unsigned slen = 0u;
    while (slen < scan && raw[slen]) ++slen;
    if (!slen) return;

    const volatile uint8_t *ef = fg_find_substr(raw, slen, "EF:");
    const volatile uint8_t *regs = fg_find_substr(raw, slen, "Registers:");
    const volatile uint8_t *sd = fg_find_substr(raw, slen, "StackDump");
    unsigned pos = 0u;
    if (ef) {
        unsigned rem = slen - (unsigned)(ef - raw);
        unsigned max_ef = regs ? 72u : (cap - 1u);
        int prev_space = 0;
        for (unsigned i = 0u; i < rem && pos + 1u < cap && pos < max_ef; ++i) {
            uint8_t c = ef[i];
            if (!c) break;
            if (c == '\r' || c == '\n' || c == '\t' || c == ' ') {
                if (!prev_space && pos > 0u) out[pos++] = ' ';
                prev_space = 1;
                if (c == '\n' && pos + 10u < rem && fg_find_substr(ef + i + 1u, rem - i - 1u, "Registers:") == ef + i + 1u)
                    break;
            } else {
                out[pos++] = (c >= 32u && c < 127u) ? (char)c : '.';
                prev_space = 0;
            }
        }
        while (pos > 0u && out[pos - 1u] == ' ') --pos;
    }
    if (regs) {
        if (pos > 0u && pos + 4u < cap) {
            out[pos++] = ' ';
            out[pos++] = '|';
            out[pos++] = ' ';
        }
        unsigned rem = slen - (unsigned)(regs - raw);
        int prev_space = 0;
        for (unsigned i = 0u; i < rem && pos + 1u < cap; ++i) {
            uint8_t c = regs[i];
            if (!c) break;
            if (rem - i >= 9u &&
                regs[i] == 'S' && regs[i+1] == 't' && regs[i+2] == 'a' &&
                regs[i+3] == 'c' && regs[i+4] == 'k' && regs[i+5] == 'D' &&
                regs[i+6] == 'u' && regs[i+7] == 'm' && regs[i+8] == 'p')
                break;
            if (c == '\r' || c == '\n' || c == '\t' || c == ' ') {
                if (!prev_space && pos > 0u) out[pos++] = ' ';
                prev_space = 1;
            } else {
                out[pos++] = (c >= 32u && c < 127u) ? (char)c : '.';
                prev_space = 0;
            }
        }
        while (pos > 0u && out[pos - 1u] == ' ') --pos;
    }
    if (sd && pos + 8u < cap) {
        if (pos > 0u) {
            out[pos++] = ' ';
            out[pos++] = '|';
            out[pos++] = ' ';
        }
        unsigned rem = slen - (unsigned)(sd - raw);
        int prev_space = 0;
        for (unsigned i = 0u; i < rem && pos + 1u < cap; ++i) {
            uint8_t c = sd[i];
            if (!c) break;
            if (c == '\r' || c == '\n' || c == '\t' || c == ' ') {
                if (!prev_space && pos > 0u) out[pos++] = ' ';
                prev_space = 1;
            } else {
                out[pos++] = (c >= 32u && c < 127u) ? (char)c : '.';
                prev_space = 0;
            }
        }
        while (pos > 0u && out[pos - 1u] == ' ') --pos;
    }
    if (!pos) {
        int prev_space = 0;
        for (unsigned i = 0u; i < slen && pos + 1u < cap; ++i) {
            uint8_t c = raw[i];
            if (c == '\r' || c == '\n' || c == '\t' || c == ' ') {
                if (!prev_space && pos > 0u) out[pos++] = ' ';
                prev_space = 1;
            } else {
                out[pos++] = (c >= 32u && c < 127u) ? (char)c : '.';
                prev_space = 0;
            }
        }
        while (pos > 0u && out[pos - 1u] == ' ') --pos;
    }
    out[pos] = 0;
}

static int fg_smem_find_in_base(uintptr_t smem_base, unsigned id,
                                const volatile uint8_t **data_out,
                                unsigned *bytes_out,
                                unsigned *is_cached_out)
{
    if (!smem_base) return 0;
    const volatile uint32_t *toc = (const volatile uint32_t *)(smem_base + SMEM_TOC);
    unsigned count = toc[2];
    if (toc[0] == 0x434f5424u && toc[1] == 1u && count <= (4096u - 32u) / 48u) {
        for (unsigned i = 0u; i < count; ++i) {
            const volatile uint32_t *entry = toc + 8u + 12u * i;
            unsigned hosts = entry[3];
            if (hosts != 0xfffefffeu && hosts != 1u && hosts != 0x10000u) continue;
            unsigned offset = entry[0], size = entry[1], cacheline = entry[4];
            if ((offset & 4095u) || offset >= SMEM_TOC || size < 32u || size > SMEM_TOC - offset)
                continue;
            const volatile uint32_t *part = (const volatile uint32_t *)(smem_base + offset);
            if (part[0] != 0x54525024u || part[1] != hosts || part[2] != size) continue;
            unsigned published = part[3], cached = part[4];
            fence();
            if (((published | cached) & 3u) || published < 32u || cached < published || cached > size)
                continue;

            /* Pass 1: uncached items growing upward from offset 32..published. */
            unsigned pos = 32u;
            while (published >= pos && published - pos >= 16u) {
                const volatile uint32_t *pe = part + pos / 4u;
                unsigned ident = pe[0], length = pe[1], padding = pe[2];
                unsigned pad_data = padding & 65535u, pad_hdr = padding >> 16;
                if ((ident & 65535u) != 0xa5a5u || ((length | pad_hdr) & 3u) ||
                    pad_data > length || pad_hdr > published - pos - 16u ||
                    length > published - pos - 16u - pad_hdr)
                    break;
                if ((ident >> 16) == id && length > pad_data) {
                    if (data_out) *data_out = (const volatile uint8_t *)part + pos + 16u + pad_hdr;
                    if (bytes_out) *bytes_out = length - pad_data;
                    if (is_cached_out) *is_cached_out = 0u;
                    return 1;
                }
                pos += 16u + pad_hdr + length;
            }

            /* Pass 2: cached items growing downward from size..cached. */
            unsigned cl = (cacheline >= 16u && cacheline <= 256u &&
                           (cacheline & (cacheline - 1u)) == 0u) ? cacheline : 32u;
            unsigned hdr_aligned = (16u + cl - 1u) & ~(cl - 1u);
            if (cached < size && size >= hdr_aligned) {
                unsigned cpos = size - hdr_aligned;
                for (unsigned step = 0u; step < 4096u && cpos >= cached && cpos >= 32u; ++step) {
                    const volatile uint32_t *pe = part + cpos / 4u;
                    unsigned ident = pe[0], length = pe[1], padding = pe[2];
                    unsigned pad_data = padding & 65535u;
                    if ((ident & 65535u) != 0xa5a5u || (length & 3u) ||
                        pad_data > length || length > cpos - 32u || (cpos - length) < cached)
                        break;
                    if ((ident >> 16) == id && length > pad_data) {
                        if (data_out) *data_out = (const volatile uint8_t *)part + (cpos - length);
                        if (bytes_out) *bytes_out = length - pad_data;
                        if (is_cached_out) *is_cached_out = 1u;
                        return 1;
                    }
                    if (cpos < length + hdr_aligned) break;
                    cpos -= length + hdr_aligned;
                }
            }
        }
    }

    if (id < 512u) {
        const volatile uint32_t *legacy = (const volatile uint32_t *)(smem_base + 208u + id * 16u);
        unsigned offset = legacy[1], size = legacy[2];
        if (legacy[0] == 1u && !(legacy[3] & ~3u) && !(offset & 3u) &&
            offset < SMEM_TOC && size >= 4u && size <= SMEM_TOC - offset) {
            if (data_out) *data_out = (const volatile uint8_t *)(smem_base + offset);
            if (bytes_out) *bytes_out = size;
            if (is_cached_out) *is_cached_out = 0u;
            return 1;
        }
    }
    return 0;
}

#ifdef FG_HOST_TEST
int fg_smem_lookup_crash_item_test(const uint8_t *smem_buf, unsigned id,
                                   char *out, unsigned cap,
                                   unsigned *len_out, unsigned *is_cached_out)
{
    const volatile uint8_t *data = 0;
    unsigned bytes = 0u, cached = 0u;
    if (!fg_smem_find_in_base((uintptr_t)smem_buf, id, &data, &bytes, &cached))
        return 0;
    if (len_out) *len_out = bytes;
    if (is_cached_out) *is_cached_out = cached;
    if (id == 611u)
        fg_format_smem611(data, bytes, out, cap);
    else
        fg_copy_sanitized_line(data, bytes, out, cap);
    return 1;
}

void fg_modem_reset_fatal_test(void)
{
    fg_modem_crash_reason[0] = 0;
    fg_modem_crash_captured = 0;
    fg_crash_diag = (struct FgCrashDiagHandoff){0};
    fg_modem_fatal_seen = 0;
    fg_transport_lost_emitted = 0;
    fg_smem611_poll_tries = 0;
    glink_ssr_channel = 0;
    glink_ssr_open_seen = 0;
}
#endif

void fg_modem_crash_record(const volatile uint8_t *reason, unsigned bytes)
{
    char tmp[128];
    fg_copy_sanitized_line(reason, bytes, tmp, (unsigned)sizeof(tmp));
    if (!tmp[0]) return;
    int is_init = fg_is_sfr_init_banner(tmp);
    if (fg_modem_crash_captured && is_init) return;
    unsigned i = 0u;
    for (; tmp[i]; ++i) fg_modem_crash_reason[i] = tmp[i];
    fg_modem_crash_reason[i] = 0;
    if (!is_init) fg_modem_crash_captured = 1;
    fg_crash_diag.magic = FG_CRASH_DIAG_HANDOFF_MAGIC;
    fg_crash_diag.flags |= FG_CRASH_FLAG_SMEM421;
    unsigned j = 0u;
    for (; j + 1u < sizeof(fg_crash_diag.smem421) && tmp[j]; ++j)
        fg_crash_diag.smem421[j] = tmp[j];
    fg_crash_diag.smem421[j] = 0;
    fg_crash_diag_sync(0);
#ifdef FOGONA_RADIO
    fg_radio_log_pin_crash(fg_modem_crash_reason);
#endif
}

#ifndef FOGONA_RADIO
void live_reason_text(const volatile uint8_t *reason, unsigned bytes);
#endif

static void fg_poll_crash_reason(void)
{
#ifndef FG_HOST_TEST
    if (!fg_modem_crash_captured) {
        const volatile uint8_t *d421 = 0;
        unsigned b421 = 0u, c421 = 0u;
        if (fg_smem_find_in_base(SMEM_BASE, 421u, &d421, &b421, &c421) && b421 && d421[0]) {
            fg_modem_crash_record(d421, b421);
#ifndef FOGONA_RADIO
            if (fg_modem_crash_captured) live_reason_text(d421, b421);
#endif
        }
    }
    if (!(fg_crash_diag.flags & FG_CRASH_FLAG_SMEM611) && fg_smem611_poll_tries < 64u) {
        ++fg_smem611_poll_tries;
        const volatile uint8_t *d611 = 0;
        unsigned b611 = 0u, c611 = 0u;
        if (fg_smem_find_in_base(SMEM_BASE, 611u, &d611, &b611, &c611) && b611) {
            fg_format_smem611(d611, b611, fg_crash_diag.smem611,
                              (unsigned)sizeof(fg_crash_diag.smem611));
            if (fg_crash_diag.smem611[0]) {
                fg_crash_diag.magic = FG_CRASH_DIAG_HANDOFF_MAGIC;
                fg_crash_diag.smem611_len = b611;
                fg_crash_diag.flags |= FG_CRASH_FLAG_SMEM611 |
                                       (c611 ? FG_CRASH_FLAG_SMEM611_CACHED : 0u);
                fg_crash_diag_sync(0);
            }
        }
    }
#endif
}

struct Discovery {
    volatile uint32_t *partition, *control;
    struct Item tx;
    struct RemoteIntents intents;
    unsigned remote;
    unsigned rx_credit;
    int rx_done_queued;
    int said_hello, said_rfs, said_mem, said_tftp, wlan_listener, said_pdm, said_ipa_host, intent_requested;
    int running;
};

static struct Discovery discovery;

static void fg_request_intent_if_needed(unsigned bytes)
{
    if (discovery.intent_requested) return;
    unsigned extent = 32 + ((bytes + 3) & ~3u);
    for (unsigned i = 0; i < MAX_REMOTE_INTENTS; ++i) {
        if (discovery.intents.sizes[i] >= extent) return;
    }
    discovery.intent_requested = send(discovery.control, discovery.tx,
                                      GLINK_INTENT_REQUEST, QRTR_CHANNEL, extent);
}

int fg_qrtr_send(unsigned src_port, unsigned dst_node, unsigned dst_port,
                 const uint8_t *data, unsigned bytes)
{
    if (!discovery.running || !discovery.said_hello || !data || !bytes || bytes > QRTR_INTENT_BYTES)
        return 0;
    if (qrtr_send_node(discovery.control, discovery.tx, &discovery.intents,
                       1, src_port, dst_node, dst_port, data, bytes))
        return 1;
    fg_request_intent_if_needed(bytes);
    return 0;
}

unsigned fg_qrtr_debug_stats(unsigned *tx_ok, unsigned *tx_no_intent, unsigned *tx_fifo_full,
                             unsigned *rx_done_cnt, unsigned *intents_free, unsigned *resume_rx_cnt)
{
    if (tx_ok) *tx_ok = qrtr_tx_ok;
    if (tx_no_intent) *tx_no_intent = qrtr_tx_no_intent;
    if (tx_fifo_full) *tx_fifo_full = qrtr_tx_fifo_full;
    if (rx_done_cnt) *rx_done_cnt = glink_rx_done_cnt;
    if (resume_rx_cnt) *resume_rx_cnt = qrtr_resume_rx_cnt;
    unsigned free_cnt = 0;
    for (unsigned i = 0; i < MAX_REMOTE_INTENTS; ++i)
        if (discovery.intents.sizes[i] > 0) ++free_cnt;
    if (intents_free) *intents_free = free_cnt;
    return free_cnt;
}

unsigned fg_wl_diag_word(void)
{
    unsigned blocks = 0, done = 0, started = 0;
    fg_tftp_wlan_stats(&blocks, &done, &started);
    if (blocks > 0xfffu) blocks = 0xfffu;
    return (blocks << 8) |
           (done ? (1u << 20) : 0u) |
           (started ? (1u << 21) : 0u) |
           (((unsigned)wlfw_stage & 0x1fu) << 22) |
           (wlan_notifier_port ? (1u << 27) : 0u) |
           (discovery.wlan_listener ? (1u << 28) : 0u) |
           (pd_mapper_hits ? (1u << 29) : 0u) |
           (pdr_ind_acks ? (1u << 30) : 0u) |
           (tftp_ctrl_dropped ? (1u << 31) : 0u);
}

static void flush_tftp_ctrl_q(volatile uint32_t *ctrl, struct Item tx,
                              void (*log_value)(const char *, unsigned long))
{
    while (tftp_ctrl_count) {
        struct TftpCtrlReply *q = &tftp_ctrl_q[tftp_ctrl_head];
        if (!qrtr_send(ctrl, tx, &discovery.intents, 1, q->source, q->dest, q->payload, q->bytes)) {
            fg_request_intent_if_needed(q->bytes);
            break;
        }
        if (q->payload[1] == 6)
            log_value("modem: TFTP sent OACK to modem port ", q->dest);
        tftp_ctrl_head = (tftp_ctrl_head + 1u) % TFTP_CTRL_Q_LEN;
        --tftp_ctrl_count;
        discovery.intent_requested = 0;
    }
}

unsigned long fg_modem_now_ms(void)
{
    unsigned long freq = read_cntfrq();
    return freq >= 1000ul ? read_counter() / (freq / 1000ul) : 0ul;
}

static enum FgTransportOutcome discover_once(void (*log_value)(const char *, unsigned long))
{
    volatile uint32_t *part = discovery.partition;
    volatile uint32_t *ctrl = discovery.control;
    struct Item tx = discovery.tx;
    unsigned remote = discovery.remote;
    const uint32_t hello[] = {QRTR_HELLO,0,0,0,0};
    const uint32_t fs_ad[] = {QRTR_NEW_SERVER,14,1,1,14};
    const uint32_t mem_ad[] = {QRTR_NEW_SERVER,52,0x101,1,52};
    const uint32_t tftp_ad[] = {QRTR_NEW_SERVER,4096,1,1,4096};
    const unsigned ns=0xfffffffeu;
    for (unsigned i = 0; i < 8; ++i) {
        struct DeferredReply *reply = &deferred[i];
        if (reply->bytes && qrtr_send(ctrl, tx, &discovery.intents, 1, reply->src,
                                     reply->dst, reply->payload, reply->bytes)) {
            reply->bytes = 0;
            reply->done_sent = 1;
            log_value("modem: deferred response sent, intent ", i + 1);
        }
        if (reply->done_sent == 1 && send(ctrl, tx, GLINK_RX_DONE, QRTR_CHANNEL, i + 1))
            reply->done_sent = 2;
        if (reply->done_sent == 2 && advertise(ctrl, tx, i + 1))
            reply->done_sent = 0;
    }
    wlan_receive_once(log_value);
    /* A data frame consumes one advertised intent. Return it exactly once,
       even if the shared TX FIFO could only accept half of the reply. */
    if (discovery.rx_credit) {
        if (!discovery.rx_done_queued) {
            if (!send(ctrl, tx, GLINK_RX_DONE, QRTR_CHANNEL, discovery.rx_credit))
                return FG_TRANSPORT_RUNNING;
            discovery.rx_done_queued = 1;
        }
        if (!advertise(ctrl, tx, discovery.rx_credit)) return FG_TRANSPORT_RUNNING;
        discovery.rx_credit = 0;
        discovery.rx_done_queued = 0;
    }
    if (!discovery.said_hello) {
        discovery.said_hello=qrtr_send(ctrl,tx,&discovery.intents,QRTR_HELLO,ns,ns,(const uint8_t *)hello,sizeof(hello));
        if (discovery.said_hello) log_value("modem: QRTR hello sent ",1);
    }
    if (loc.port && (loc.owner || loc.active || loc.waiting)) {
        uint8_t packet[32];
        unsigned long now = read_counter();
        unsigned n = loc_request(packet, now);
        if (n && qrtr_send(ctrl, tx, &discovery.intents, 1, LOC_CLIENT, loc.port, packet, n))
            loc_sent(packet, now, read_cntfrq());
    }
    if (wlfw_service_port) {
        static int attempted;
        if (!attempted) {
            attempted = 1;
            if (!wlan_power_rails()) wlfw_stage = WLFW_FAILED;
        }
        static uint8_t request[6200];
        static unsigned sent_key = ~0u;
        unsigned key = ((unsigned)wlfw_stage << 16) | (wlfw_file << 8) | wlfw_segment;
        if (sent_key != key) {
            unsigned bytes = wlfw_request(wlfw_stage, request, wlfw_txn+1);
            unsigned client=wlfw_stage>=WLFW_DAEMON_REGISTER && wlfw_stage<=WLFW_CAL_REPORT ?
                            WLFW_DAEMON : WLFW_CLIENT;
            if (bytes && qrtr_send(ctrl, tx, &discovery.intents, 1, client, wlfw_service_port, request, bytes)) {
                sent_key = key;
                ++wlfw_txn;
                log_value("modem: WLFW client/opcode ", ((unsigned long)client<<32)|request[3]);
            } else if (bytes > 1024) {
                fg_request_intent_if_needed(bytes);
            }
        }
    }
    if (discovery.said_mem && discovery.said_rfs && wlan_notifier_port && !discovery.wlan_listener) {
        uint8_t request[40];
        unsigned bytes = pdr_register(request);
        discovery.wlan_listener = qrtr_send(ctrl, tx, &discovery.intents, 1, PDR_CLIENT, wlan_notifier_port, request, bytes);
        if (discovery.wlan_listener) log_value("modem: WLAN PDR listener requested ", wlan_notifier_port);
    }
    if (discovery.said_hello && !discovery.said_pdm) {
        const uint32_t pdm_ad[] = {QRTR_NEW_SERVER,64,0x101,1,PD_MAPPER_PORT};
        discovery.said_pdm = qrtr_send(ctrl,tx,&discovery.intents,QRTR_NEW_SERVER,ns,ns,(const uint8_t *)pdm_ad,sizeof(pdm_ad));
        if (discovery.said_pdm) log_value("modem: PD mapper advertised ", 64);
    }
#ifdef FOGONA_RADIO
    if (discovery.said_hello && !discovery.said_ipa_host && fg_cell_ipa_initialized()) {
        const uint32_t ipa_ad[] = {QRTR_NEW_SERVER, 0x31u, 0x101u, 1u, QMI_CLIENT_IPA};
        discovery.said_ipa_host = qrtr_send(ctrl, tx, &discovery.intents, QRTR_NEW_SERVER, ns, ns,
                                            (const uint8_t *)ipa_ad, sizeof(ipa_ad));
        if (discovery.said_ipa_host) log_value("modem: QMI IPA host advertised ", 0x31u);
    }
#endif
    if (discovery.said_hello && !discovery.said_tftp) {
        discovery.said_tftp = qrtr_send(ctrl,tx,&discovery.intents,QRTR_NEW_SERVER,ns,ns,(const uint8_t *)tftp_ad,sizeof(tftp_ad));
        if (discovery.said_tftp) log_value("modem: TFTP advertised ", 4096);
    }
    flush_tftp_ctrl_q(ctrl, tx, log_value);
    if (!pending_tftp.bytes)
        pending_tftp.bytes = tftp_next(pending_tftp.payload, &pending_tftp.source,
                                       &pending_tftp.dest, log_value);
    if (pending_tftp.bytes) {
        if (qrtr_send(ctrl,tx,&discovery.intents,1,pending_tftp.source,pending_tftp.dest,pending_tftp.payload,pending_tftp.bytes)) {
            tftp_data_sent(pending_tftp.dest, pending_tftp.payload, pending_tftp.bytes);
            if (pending_tftp.payload[1] == 6)
                log_value("modem: TFTP sent OACK to modem port ", pending_tftp.dest);
            pending_tftp.bytes = 0;
            discovery.intent_requested = 0;
        } else {
            fg_request_intent_if_needed(pending_tftp.bytes);
        }
    }
    if (discovery.said_hello && !discovery.said_mem && memshare_enabled) {
        discovery.said_mem = qrtr_send(ctrl,tx,&discovery.intents,QRTR_NEW_SERVER,ns,ns,(const uint8_t *)mem_ad,sizeof(mem_ad));
        if (discovery.said_mem) log_value("modem: MEMSHARE advertised ", 52);
    }
    if (discovery.said_hello && !discovery.said_rfs && rfs_enabled) {
        discovery.said_rfs=qrtr_send(ctrl,tx,&discovery.intents,QRTR_NEW_SERVER,ns,ns,(const uint8_t *)fs_ad,sizeof(fs_ad));
        if (discovery.said_rfs) log_value("modem: RMTFS advertised ",14);
    }
    struct Item rx = get_item(part, GLINK_RX, 0);
    if (rx.size >= 16 && !(rx.size & 7u)) {
        for (unsigned rx_step = 0; rx_step < 16u; ++rx_step) {
            if (discovery.rx_credit) {
                if (!discovery.rx_done_queued) {
                    if (!send(ctrl, tx, GLINK_RX_DONE, QRTR_CHANNEL, discovery.rx_credit))
                        break;
                    discovery.rx_done_queued = 1;
                }
                if (!advertise(ctrl, tx, discovery.rx_credit)) break;
                discovery.rx_credit = 0;
                discovery.rx_done_queued = 0;
            }
            unsigned head = ctrl[RX_HEAD], tail = ctrl[RX_TAIL];
            if ((head | tail) & 7u || head >= rx.size || tail >= rx.size || head == tail) break;
            unsigned used = (head + rx.size - tail) % rx.size, length = 8;
            fence();
            unsigned hdr = peek(rx, tail), value = peek(rx, tail + 4);
            unsigned command = hdr & 65535u, channel = hdr >> 16;
            if (command == GLINK_INTENT) {
                if (value > (rx.size - 8) / 8) return FG_TRANSPORT_INVALID_LENGTH;
                length += 8 * value;
                if (used < length) break;
                if (channel == remote) {
                    for (unsigned i = 0; i < value; i++)
                        offer(&discovery.intents, peek(rx, tail + 12 + 8 * i), peek(rx, tail + 8 + 8 * i));
                    discovery.intent_requested = 0;
                }
            } else if (command == GLINK_DATA || command == GLINK_DATA_CONT) {
                if (used < 16) break;
                unsigned bytes = peek(rx, tail + 8), left = peek(rx, tail + 12);
                if (bytes > rx.size - 16) return FG_TRANSPORT_INVALID_LENGTH;
                length = 16 + ((bytes + 7) & ~7u);
                if (used < length) break;
                if (channel == remote && value >= 1 && value <= 8) {
                    if (bytes <= QRTR_INTENT_BYTES) {
                        for (unsigned i = 0; i < bytes; i++)
                            qrtr_rx_scratch[i] = (uint8_t)(peek(rx, tail + 16 + (i & ~3u)) >> (8 * (i % 4)));
                        const uint8_t *assembled = 0;
                        unsigned assembled_len = 0;
                        int rc = fg_glink_reasm_feed(command == GLINK_DATA_CONT, value,
                                                     qrtr_rx_scratch, bytes, left, &assembled, &assembled_len);
                        if (rc == 1 && assembled && assembled_len) {
                            if (!rfs_request_bytes(value, assembled, assembled_len, ctrl, tx,
                                                   &discovery.intents, log_value))
                                qrtr_server_bytes(assembled, assembled_len, log_value);
                        }
                    }
                    if (left == 0 && !deferred[value - 1].bytes) discovery.rx_credit = value;
                }
            } else if (command == GLINK_INTENT_REQUEST) {
                if (channel == remote && !send(ctrl, tx, GLINK_INTENT_REQUEST_ACK, QRTR_CHANNEL, 0))
                    break;
            } else if (command == GLINK_INTENT_REQUEST_ACK) {
                if (channel == remote && !value) {
                    log_value("modem: TFTP receive intent rejected, bytes ", pending_tftp.bytes);
                    pending_tftp.bytes = 0;
                    discovery.intent_requested = 0;
                }
            } else if (command == GLINK_OPEN) {
                unsigned name = value & 65535u;
                if (name == 0 || name > 32) return FG_TRANSPORT_INVALID_LENGTH;
                length += (name + 7) & ~7u;
                if (used < length) break;
                unsigned body = (tail + 8) % rx.size;
                handle_glink_other_open(ctrl, tx, rx, channel, body, name);
            } else if (command == GLINK_RX_DONE || command == GLINK_RX_DONE_REUSE) {
                if (channel == remote) {
                    ++glink_rx_done_cnt;
                    for (unsigned i = 0; i < MAX_REMOTE_INTENTS; ++i)
                        if (discovery.intents.assigned[i] && discovery.intents.ids[i] == value) {
                            if (command == GLINK_RX_DONE) discovery.intents.assigned[i] = 0;
                            discovery.intents.sizes[i] = discovery.intents.assigned[i];
                            break;
                        }
                }
            } else if (command == GLINK_CLOSE) {
                if (!send(ctrl, tx, GLINK_CLOSE_ACK, channel, 0)) break;
                if (channel == remote || (glink_ssr_open_seen && channel == glink_ssr_channel)) {
                    unsigned flag = (channel == remote) ? FG_CRASH_FLAG_TRANSPORT_ERR : FG_CRASH_FLAG_GLINK_SSR;
                    fg_modem_teardown_transport(0, flag);
                    ctrl[RX_TAIL] = (tail + length) % rx.size;
                    fence();
                    return FG_TRANSPORT_CHANNEL_CLOSED;
                }
            } else if (command != GLINK_READ_NOTIF && command != GLINK_SIGNALS &&
                       command != GLINK_OPEN_ACK && command != GLINK_CLOSE_ACK) {
                log_value("modem: QRTR transport stopped ", FG_TRANSPORT_UNKNOWN_CONTROL);
                return FG_TRANSPORT_UNKNOWN_CONTROL;
            }
            ctrl[RX_TAIL] = (tail + length) % rx.size;
            if (command == GLINK_READ_NOTIF) notify_glink();
        }
    }
    if (discovery.rx_credit) {
        if (!discovery.rx_done_queued && send(ctrl, tx, GLINK_RX_DONE, QRTR_CHANNEL, discovery.rx_credit))
            discovery.rx_done_queued = 1;
        if (discovery.rx_done_queued && advertise(ctrl, tx, discovery.rx_credit)) {
            discovery.rx_credit = 0;
            discovery.rx_done_queued = 0;
        }
    }
    if (discovery.said_hello) {
        flush_tftp_ctrl_q(ctrl, tx, log_value);
#ifndef FOGONA_RADIO
        fg_cell_qmi_tick(fg_modem_now_ms());
#endif
    }
    return FG_TRANSPORT_RUNNING;
}

static void discover(volatile uint32_t *part, volatile uint32_t *ctrl, struct Item tx,
                     unsigned remote, void (*log_value)(const char *, unsigned long))
{
    for (unsigned id=1;id<=8;id++) if (!advertise(ctrl,tx,id)) return;
    discovery.partition = part;
    discovery.control = ctrl;
    discovery.tx = tx;
    discovery.remote = remote;
    discovery.running = 1;
#ifndef FOGONA_RADIO
    unsigned rounds = 0;
#ifdef FOGONA_WPA
    unsigned long deadline=read_counter()+read_cntfrq()*90;
#else
    unsigned long deadline=read_counter()+read_cntfrq()*39;
#endif
    while(read_counter()<deadline) {
        live_usb_poll();
        if (!(++rounds & 4095u)) fg_poll_crash_reason();
#ifdef FOGONA_WPA
        if (station_watchdog) {
            static unsigned long next_kick;
            unsigned long now=read_counter();
            if (now>=next_kick) {
                pet_ap_watchdog();
                next_kick=now+read_cntfrq()/2;
            }
        }
#endif
        if (discover_once(log_value) != FG_TRANSPORT_RUNNING) break;
    }
#ifdef FOGONA_WPA
    if (station_watchdog) disarm_ap_watchdog();
#endif
    log_value("modem: QRTR discovery ended, hello sent ",discovery.said_hello);
#else
    (void)log_value;
#endif
}

static void connect(volatile uint32_t *part, volatile uint32_t *ctrl, struct Item tx,
                    void (*log_value)(const char *, unsigned long))
{
    if (log_value) log_value("modem: GLINK queue before start, sent/received ",
                             (unsigned long)(ctrl[TX_HEAD] | ctrl[TX_TAIL]) << 32 | (ctrl[RX_HEAD] | ctrl[RX_TAIL]));
    ctrl[TX_HEAD] = 0;
    ctrl[RX_TAIL] = 0;
    if (!send(ctrl, tx, GLINK_VERSION, 1, 0)) {
        log_value("modem: cannot send GLINK version ", 0);
        return;
    }

    unsigned remote = 0;
    int open_sent = 0, open_acked = 0;
    unsigned long deadline = read_counter() + read_cntfrq() * 3;
    while (read_counter() < deadline) {
        live_usb_poll();
        struct Item rx = get_item(part, GLINK_RX, 0);
        if (rx.size < 16 || rx.size & 7u) continue;
        unsigned head = ctrl[RX_HEAD], tail = ctrl[RX_TAIL];
        if ((head | tail) & 7u || head >= rx.size || tail >= rx.size || head == tail) continue;
        unsigned used = (head + rx.size - tail) % rx.size;
        fence();
        unsigned header = rx.words[tail / 4], value = rx.words[tail / 4 + 1];
        unsigned command = header & 65535u, parameter = header >> 16;
        unsigned length = 8;
        if (command == GLINK_VERSION && parameter == 1) {
            if (!send(ctrl, tx, GLINK_VERSION_ACK, 1, 0)) continue;
        } else if (command == GLINK_VERSION_ACK && parameter == 1) {
            if (!open_sent) {
                if (!send(ctrl, tx, GLINK_OPEN, QRTR_CHANNEL, 7)) continue;
                open_sent = 1;
                log_value("modem: GLINK v1 acknowledged ", part[3]);
            }
        } else if (command == GLINK_OPEN && parameter != 0) {
            unsigned name_bytes = value & 65535u;
            if (name_bytes == 0 || name_bytes > 32) {
                log_value("modem: invalid GLINK channel length ", name_bytes);
                return;
            }
            length += (name_bytes + 7) & ~7u;
            if (length > used) continue;
            unsigned body = (tail + 8) % rx.size;
            if (name_bytes == 7 && rx.words[body / 4] == 0x52435049u
                && (rx.words[body / 4 + 1] & 0xffffffu) == 0x005254u) {
                if (!send(ctrl, tx, GLINK_OPEN_ACK, parameter, 0)) continue;
                remote = parameter;
            } else {
                handle_glink_other_open(ctrl, tx, rx, parameter, body, name_bytes);
            }
        } else if (command == GLINK_OPEN_ACK && parameter == QRTR_CHANNEL && open_sent) {
            open_acked = 1;
        } else if (command != GLINK_READ_NOTIF) {
            log_value("modem: GLINK paused at command ", header);
            return;
        }
        ctrl[RX_TAIL] = (tail + length) % rx.size;
        if (command == GLINK_READ_NOTIF) kick(12);
        if (open_acked && remote) {
            log_value("modem: IPCRTR open, modem channel ", remote);
            discover(part, ctrl, tx, remote, log_value);
            return;
        }
    }
    struct Item peer = get_item(part, SMP2P_RX, 0);
    log_value("modem: GLINK timeout, peer SMP2P bytes ", peer.size);
}

static struct Item smp2p_tx_item;
static uint32_t smp2p_ipa_tx_val;
static uint32_t smp2p_ipa_rx_val;
static uint8_t smp2p_ipa_rx_sampled;

static void fg_smp2p_publish_tx_words(volatile uint32_t *words, unsigned size_bytes, uint32_t ipa_val)
{
    if (!words || size_bytes < 60u) return;
    /* Advertise both AP entries: entry 0 = "master-kernel", entry 1 = "ipa". */
    for (unsigned i = 0; i < 15u; ++i) words[i] = 0;
    words[2] = 1u << 16;             /* features = 0, version = 1 */
    words[3] = (2u << 16) | 16u;     /* valid_entries = 2, total_entries = 16 */
    words[5] = 0x7473616du;          /* "mast" */
    words[6] = 0x6b2d7265u;          /* "er-k" */
    words[7] = 0x656e7265u;          /* "erne" */
    words[8] = 0x6cu;                /* "l\0\0\0" */
    words[10] = 0x00617069u;         /* "ipa\0" */
    words[14] = ipa_val;
    words[0] = 0x504d5324u;          /* "$SMP" magic */
    fence();
    words[1] = 1u;                   /* Written last to publish SMP2P v1. */
}

#ifdef FG_HOST_TEST
void fg_smp2p_bind_tx_test(volatile uint32_t *words, unsigned size_bytes)
{
    smp2p_tx_item.words = words;
    smp2p_tx_item.size = size_bytes;
    smp2p_ipa_tx_val = 0u;
    smp2p_ipa_rx_val = 0u;
    smp2p_ipa_rx_sampled = 0u;
    fg_host_smp2p_kicks = 0u;
    fg_smp2p_publish_tx_words(words, size_bytes, 0u);
}
#endif

void fg_smp2p_ipa_set_clock(int enabled)
{
    smp2p_ipa_tx_val = enabled ? 0x3u : 0x1u;
    if (smp2p_tx_item.words && smp2p_tx_item.size >= 60u) {
        smp2p_tx_item.words[14] = smp2p_ipa_tx_val;
        fence();
        kick(14);
    }
}

unsigned fg_smp2p_ipa_rx_state(void)
{
    return smp2p_ipa_rx_val;
}

static void fg_modem_teardown_transport(volatile struct FgWlanHandoff *status, unsigned trigger_flag)
{
    fg_modem_fatal_seen = 1u;
    fg_crash_diag.magic = FG_CRASH_DIAG_HANDOFF_MAGIC;
    fg_crash_diag.flags |= trigger_flag;
    if (!fg_crash_diag.crash_uptime_ms)
        fg_crash_diag.crash_uptime_ms = (uint32_t)fg_modem_now_ms();
    fg_poll_crash_reason();
    fg_qrtr_clear_services();
    fg_cell_qmi_on_modem_reset(1);
    fg_glink_reasm_reset();
    fg_tftp_queues_reset();
    discovery.said_ipa_host = 0;
    discovery.running = 0;
    wlfw_stage = WLFW_FAILED;
#ifdef FOGONA_RADIO
    keepalive_configured = no_ack_streak = power_save = 0;
    peer_authorized = 0;
    supplicant_state = 0;
    station_stage = JOIN_FAILED;
    fg_cell_set_modem_resetting(1);
    fg_gtk_left(&gtk_witness);
    FG_WIFI_METRICS->keepalive_interval = 0;
    if (!fg_transport_lost_emitted) {
        fg_transport_lost_emitted = 1u;
        fg_wifi_event(FG_TRANSPORT_LOST, trigger_flag);
    }
#endif
    fg_crash_diag_sync(status);
}

void fg_smp2p_scan_peer_words(const volatile uint32_t *words, unsigned size_bytes,
                              volatile struct FgWlanHandoff *status)
{
    if (!words || size_bytes < 40u || words[0] != 0x504d5324u || (words[1] & 255u) != 1u)
        return;
    unsigned count = words[3] >> 16;
    if (count > (size_bytes - 20u) / 20u) return;
    fence();
    for (unsigned i = 0; i < count; ++i) {
        const volatile uint32_t *entry = words + 5u + i * 5u;
        /* Little-endian "slave-kernel", with a terminating zero. */
        if (entry[0] == 0x76616c73u && entry[1] == 0x656b2d65u &&
            entry[2] == 0x6c656e72u && !(entry[3] & 255u)) {
            unsigned value = entry[4];
            if (status) {
                if (status->modem_sampled && value != status->modem_state)
                    ++status->modem_changes;
                status->modem_state = value;
                status->modem_sampled = 1;
            }
            if (value & 1u)
                fg_modem_teardown_transport(status, FG_CRASH_FLAG_SMP2P_FATAL);
        } else if (entry[0] == 0x00617069u && entry[1] == 0u &&
                   entry[2] == 0u && !(entry[3] & 255u)) {
            unsigned value = entry[4];
            if (!smp2p_ipa_rx_sampled || value != smp2p_ipa_rx_val) {
                int notify = (!smp2p_ipa_rx_sampled && value != 0u) ||
                             (smp2p_ipa_rx_sampled && value != smp2p_ipa_rx_val);
                smp2p_ipa_rx_sampled = 1u;
                smp2p_ipa_rx_val = value;
                if (notify && smp2p_tx_item.words && smp2p_tx_item.size >= 60u) {
                    smp2p_tx_item.words[14] = smp2p_ipa_tx_val;
                    fence();
                    kick(14);
                }
            }
        }
    }
}

void fogona_modem_glink(void (*log_value)(const char *, unsigned long))
{
    volatile uint32_t *part = partition();
    if (!part) {
        log_value("modem: SMEM partition unavailable ", 0);
        return;
    }
    struct Item smp, control, tx;
    if (!provision(part, &smp, &control, &tx)) {
        log_value("modem: cannot reserve SMEM queues ", 0);
        return;
    }
    smp2p_tx_item = smp;
    fg_smp2p_publish_tx_words(smp.words, smp.size, smp2p_ipa_tx_val);
    kick(14);
    connect(part, control.words, tx, log_value);
}

#ifdef FOGONA_RADIO
extern void fg_radio_log(const char *, unsigned long);
extern void delay_ms(unsigned);
extern void fg_station_clear(void);
extern unsigned fg_station_pick(uint8_t *, unsigned *, uint8_t *);
extern void station_wpa_close(void);

int fg_driver_start(void)
{
    const struct FgWlanHandoff *handoff = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    if (handoff->ready != FG_WLAN_READY) return 0;
    discovery = (struct Discovery){0};
    smp2p_tx_item = (struct Item){0};
    smp2p_ipa_tx_val = 0u;
    smp2p_ipa_rx_val = 0u;
    smp2p_ipa_rx_sampled = 0u;
    fg_modem_crash_reason[0] = 0;
    fg_modem_crash_captured = 0;
    fg_modem_fatal_seen = 0;
    fg_transport_lost_emitted = 0;
    fg_smem611_poll_tries = 0;
    glink_ssr_channel = 0;
    glink_ssr_open_seen = 0;
    fg_crash_diag = (struct FgCrashDiagHandoff){0};
    fg_crash_diag_sync(0);
    wlfw_stage = WLFW_NEW;
    wlfw_txn = wlfw_segment = wlfw_seen_msa = 0;
    station_stage = JOIN_IDLE;
    supplicant_state = 0;
    peer_authorized = 0;
    station_selected = 0;
    keepalive_configured = no_ack_streak = power_save = idle_save_sent = save_delay_sent = 0;
    fg_radio_log_pin_crash(0);
    fg_glink_reasm_reset();
    fg_tftp_queues_reset();
    fg_cell_qmi_reset();
    fg_cell_qmi_set_logger(fg_radio_log);
    if (fg_cell_ipa_init_default(FG_WLAN_HANDOFF) == -2)
        fg_radio_log("cellular: IPA off, SMMU not confined; loader status ",
                     ((const volatile struct FgIpaSmmuHandoff *)(uintptr_t)
                      (FG_WLAN_HANDOFF + FG_IPA_SMMU_HANDOFF_OFFSET))->status);
    fg_cell_set_modem_resetting(0);
    fogona_modem_glink(fg_radio_log);
    return discovery.running;
}

/* Sample the stock modem's SMP2P slave-kernel signals. The peer publishes
 * valid_entries before we can discover the entry on a later poll. */
static void fg_sample_modem(volatile struct FgWlanHandoff *status)
{
    static unsigned long next;
    unsigned long now = read_counter();
    if (now < next) return;
    next = now + read_cntfrq() / 10;
    struct Item peer = get_item(discovery.partition, SMP2P_RX, 0);
    fg_smp2p_scan_peer_words(peer.words, peer.size, status);
}

int fg_driver_rx_ready(void)
{
    return discovery.running && fg_ce_rx_ready((const volatile uint8_t *)(uintptr_t)WLAN_DMA_PA,
                                               ce_receive, ce_read_index);
}

int fg_radio_rest(void) { return fg_rest_handoff((void *)(uintptr_t)FG_WLAN_HANDOFF)->rest == 1u; }

void fg_driver_poll(void)
{
#ifdef FOGONA_DAILY_AUDIO
    extern void fg_audio_poll(void);
    fg_audio_poll();
#endif
    if (!discovery.running) {
        if (fg_modem_fatal_seen && !(fg_crash_diag.flags & FG_CRASH_FLAG_SMEM611) &&
            fg_smem611_poll_tries < 64u) {
            fg_poll_crash_reason();
        }
        return;
    }
    /* One service step processes at most one modem control frame and one
     * completion per receive pipe. Keep the caller responsive while polling. */
    /* Publish all the TX frames and the updated RX tail before ringing the
       modem once. A received packet can generate both RX_DONE and INTENT. */
    volatile struct FgWlanHandoff *status = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    ++status->poll_enter;
    fg_sample_modem(status);
    if (fg_modem_fatal_seen) {
        status->poll_exit = status->poll_enter;
        return;
    }
    notify_batch = 1;
    enum FgTransportOutcome outcome = discover_once(fg_radio_log);
    int running = outcome == FG_TRANSPORT_RUNNING;
    notify_batch = 0;
    if (notify_pending) {
        notify_pending = 0;
        notify_glink();
    }
    if (fg_modem_fatal_seen) {
        status->poll_exit = status->poll_enter;
        return;
    }
    // WMI_TLV_STA_KEEPALIVE_CMDID, firmware NULL-frame method, VDEV 0.
    // The second TLV is mandatory; its unused ARP fields remain zero.
    if (running && keepalive_supported && peer_authorized && station_stage == JOIN_ASSOCIATED && !keepalive_configured) {
        uint8_t command[44] = {0};
        wlfw_put(command, 0x1c005, 4);
        wlfw_put(command + 4, (0x7fu << 16) | 16, 4);
        wlfw_put(command + 12, 1, 4);
        wlfw_put(command + 16, 1, 4);
        wlfw_put(command + 20, 30, 4);
        wlfw_put(command + 24, (0x80u << 16) | 16, 4);
        if (wlan_htc_send(wmi_endpoint, command, sizeof(command))) {
            keepalive_configured = 1;
            FG_WIFI_COUNT(keepalive_submissions);
            FG_WIFI_METRICS->keepalive_interval = 30;
        }
    }
    // WMI_PDEV_SET_PARAM_CMDID, IDLE_PS_CONFIG (44): the chip sleeps while no
    // station needs it. Once per start of the firmware, as Linux does it.
    if (running && htt_aggregation_sent && wmi_scan_stage && !idle_save_sent) {
        uint8_t command[20] = {0};
        wlfw_put(command, 0x4003, 4);
        wlfw_put(command + 4, (0x52u << 16) | 12, 4);
        wlfw_put(command + 12, 44, 4);
        wlfw_put(command + 16, 1, 4);
        idle_save_sent = wlan_htc_send(wmi_endpoint, command, sizeof(command));
    }
    // WMI_STA_POWERSAVE_PARAM_CMDID, VDEV 0, INACTIVITY_TIME (3): asleep again
    // 100 ms after the last frame.
    if (running && wlan_vdev_created && !save_delay_sent) {
        uint8_t command[20] = {0};
        wlfw_put(command, 0x9002, 4);
        wlfw_put(command + 4, (0x6du << 16) | 12, 4);
        wlfw_put(command + 12, 3, 4);
        wlfw_put(command + 16, 100, 4);
        save_delay_sent = wlan_htc_send(wmi_endpoint, command, sizeof(command));
    }
    // WMI_STA_POWERSAVE_MODE_CMDID, VDEV 0 (memory.h `fg_wifi_save`).
    unsigned save = fg_wifi_save(vdev_started, peer_authorized && station_stage == JOIN_ASSOCIATED, fg_radio_rest());
    if (running && wlan_vdev_created && power_save != save) {
        uint8_t command[16] = {0};
        wlfw_put(command, 0x9001, 4);
        wlfw_put(command + 4, (0x6cu << 16) | 8, 4);
        wlfw_put(command + 12, save == 1u, 4);
        if (wlan_htc_send(wmi_endpoint, command, sizeof(command))) power_save = save;
    }
    fg_rest_handoff(status)->power_save = power_save;
    if (!running) {
        fg_modem_teardown_transport(status, (status->modem_state & 1u)
                                            ? FG_CRASH_FLAG_SMP2P_FATAL
                                            : FG_CRASH_FLAG_TRANSPORT_ERR);
    }
    discovery.running = running && !fg_modem_fatal_seen;
    status->poll_exit = status->poll_enter;
}

int fg_driver_available(void) { return discovery.running && wlfw_stage != WLFW_FAILED; }

int fg_driver_scan_started(void) { return wmi_scan_stage == 4; }

int fg_driver_scan(int start)
{
    if (!discovery.running || wlfw_stage == WLFW_FAILED) return -1;
    if (start) wlan_scan_requested = 1;
    if (start && (station_scan_done || wlan_scan_failed) && (station_stage == JOIN_IDLE || station_stage == JOIN_ASSOCIATED)) {
        fg_station_clear();
        wmi_aps = wmi_beacons = station_scan_done = wlan_scan_failed = 0;
        wmi_scan_id = 0xa000u | ((wmi_scan_id + 1) & 0xfffu);
        wmi_scan_stage = wlan_vdev_created ? 3 : 1;
        wmi_scan_due = read_counter();
    }
    return wlan_scan_failed ? -1 : station_scan_done;
}

int fg_driver_join(const uint8_t pmk[32], unsigned open)
{
    if (station_stage != JOIN_IDLE || !discovery.running) return 0;
    station_ssid_len = fg_station_pick(station_bssid, &station_freq, station_ssid);
    if (!station_ssid_len) return 0;
    for (unsigned i = 0; i < 32; ++i) station_secret[i] = pmk[i];
    station_open = open;
    secret_ready = station_selected = 1;
    station_stage = wmi_wanted_set && fg_vdev_readdress(wlan_vdev_created, wmi_mac, wmi_wanted) ? JOIN_READDRESS : JOIN_VDEV;
    return 1;
}

int fg_driver_link(void)
{
    if (supplicant_state == 3) return auth_refused || eapol_m1_count >= 3 ? -3 : -2;
    if (!discovery.running || station_stage == JOIN_FAILED) return -1;
    return peer_authorized != 0;
}

static int fg_station_command(unsigned cmd, unsigned tag, unsigned count)
{
    uint8_t packet[20] = {0};
    wlfw_put(packet, cmd, 4);
    wlfw_put(packet+4, tag << 16 | count, 4);
    if (count == 12)
        for (unsigned i = 0; i < 6; ++i) packet[12+i] = station_bssid[i];
    return wlan_htc_send(wmi_endpoint, packet, 8+count);
}

// Advance teardown once. Firmware-owned DMA is reusable only after STOPPED.
// A late acknowledgment can finish cleanup even after the requesting job ends.
int fg_driver_leave_step(void)
{
    static unsigned leaving, stop_reported;
    static unsigned long stop_due;
    if (!station_selected) return 1;
    if (!leaving) {
        leaving = 1;
        fg_gtk_left(&gtk_witness);
        keepalive_configured = no_ack_streak = power_save = 0;
        FG_WIFI_METRICS->keepalive_interval = 0;
        peer_authorized = 0;
        supplicant_state = 3;
        station_stage = JOIN_FAILED;
        station_wpa_close();
        station_wipe(station_secret, sizeof(station_secret));
        station_wipe(driver_key, sizeof(driver_key));
        station_wipe(eapol_out, sizeof(eapol_out));
        key_head = key_tail = key_installed = eapol_length = secret_ready = 0;
        ethernet_head = ethernet_tail = 0;
    }
    if (discovery.running) {
        if (vdev_up) {
            if (!fg_station_command(0x5007, 0x5e, 4)) return 0;
            vdev_up = 0;
        }
        if (peer_created) {
            if (!fg_station_command(0x6002, 0x62, 12)) return 0;
            peer_created = 0;
        }
        if (vdev_started) {
            if (!station_stopped) {
                // A delayed reply has no transaction ID. Keep only one STOP in
                // flight so its acknowledgment can never apply to a subsequent link.
                if (!stop_pending) {
                    if (!fg_station_command(0x5006, 0x5d, 4)) return 0;
                    stop_pending = 1;
                    stop_due = read_counter() + read_cntfrq();
                }
                if (!stop_reported && read_counter() >= stop_due) {
                    stop_reported = 1;
                    fg_wifi_event(FG_STOP_TIMEOUT, 0);
                }
                return 0;
            }
            // The stopped VDEV has released the DMA frames. A completion still
            // queued on HTT must not free the next link's frame at the same slot.
            station_tx_in_use = 0;
            FG_WIFI_METRICS->tx_slots = 0;
            station_tx_base = (station_tx_base + 16) % 1024;
            vdev_started = station_stopped = stop_pending = 0;
        }
    } else {
        station_tx_in_use = 0;
        FG_WIFI_METRICS->tx_slots = 0;
        vdev_up = peer_created = vdev_started = station_stopped = stop_pending = 0;
    }
    leaving = stop_reported = 0;
    station_open = auth_refused = eapol_m1_count = 0;
    station_selected = supplicant_state = station_tries = offered_assoc_len = station_descriptor = 0;
    station_stage = JOIN_IDLE;
    return 1;
}

int radio_l2_send(const uint8_t *data, size_t size)
{
    if (station_stage != JOIN_ASSOCIATED || !peer_authorized || size < 14 || size > 1518) return -1;
    return station_send_data(data, (unsigned)data[12] << 8 | data[13], data+14, size-14, station_open) ? 0 : -1;
}

int radio_l2_recv(uint8_t *out, size_t capacity)
{
    if (station_stage != JOIN_ASSOCIATED || !peer_authorized) return -1;
    if (ethernet_head == ethernet_tail) {
        fg_driver_poll();
        if (station_stage != JOIN_ASSOCIATED || !peer_authorized) return -1;
        /* Empty: no nap here (it cost a millisecond after every batch of
         * frames). Radio's loop naps when a pass took no frames
         * (service.rs); lwIP's own waits poll again, as on the Moto G Pure. */
        if (ethernet_head == ethernet_tail) return 0;
    }
    unsigned slot = ethernet_head++ % FG_RX_DEPTH;
    unsigned length = ethernet_rx[slot].len;
    if (length > capacity) return -1;
    for (unsigned i = 0; i < length; ++i) out[i] = ethernet_rx[slot].data[i];
    return length;
}

/* The factory's address, for the Bluetooth controller's (bt.rs): zero if
 * the firmware gave none. */
void fg_driver_mac(uint8_t mac[6])
{
    for (unsigned i = 0; i < 6; ++i) mac[i] = wmi_factory[i];
}

/* The station interface's address now (for lwIP). */
void fg_driver_station_mac(uint8_t mac[6])
{
    for (unsigned i = 0; i < 6; ++i) mac[i] = wmi_mac[i];
}

/* The address for the next interface Radio makes (address.rs): the first
 * one, or the one a join whose address differs makes again. */
void fg_driver_address(const uint8_t mac[6])
{
    for (unsigned i = 0; i < 6; ++i) wmi_wanted[i] = mac[i];
    wmi_wanted_set = 1;
}
#endif
