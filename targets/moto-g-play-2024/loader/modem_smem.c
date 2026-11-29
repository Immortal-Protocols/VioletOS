/* Khaje AP-modem shared memory and the first GLINK exchange. All queue
 * allocations stay in the AP/modem partition selected by firmware.
 */
#include <stdint.h>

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
    GLINK_OPEN_ACK = 4,
    GLINK_READ_NOTIF = 13,
    QRTR_CHANNEL = 1,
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
    __asm__ volatile("dsb sy" ::: "memory");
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

static void kick(unsigned bit)
{
    fence();
    *word(APCS_IPC) = 1u << bit;
    fence();
}

static int send(volatile uint32_t *control, struct Item tx, unsigned command,
                unsigned parameter, unsigned value)
{
    unsigned head = control[TX_HEAD], tail = control[TX_TAIL];
    if ((head | tail) & 7u || head >= tx.size || tail >= tx.size) return 0;
    unsigned length = command == GLINK_OPEN ? 16 : 8;
    unsigned free = head < tail ? tail - head : tx.size - head + tail;
    if (free < length + 16) return 0;  /* Leave room for the peer to request a read notification. */
    tx.words[head / 4] = (parameter << 16) | command;
    tx.words[head / 4 + 1] = value;
    if (command == GLINK_OPEN) {
        unsigned body = (head + 8) % tx.size;
        tx.words[body / 4] = 0x52435049u;  /* IPCR */
        tx.words[body / 4 + 1] = 0x005254u; /* TR\0 */
    }
    fence();
    control[TX_HEAD] = (head + length) % tx.size;
    kick(12);
    return 1;
}

static void connect(volatile uint32_t *part, volatile uint32_t *ctrl, struct Item tx,
                    void (*log_value)(const char *, unsigned long))
{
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
            return;
        }
    }
    struct Item peer = get_item(part, SMP2P_RX, 0);
    log_value("modem: GLINK timeout, peer SMP2P bytes ", peer.size);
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
    /* SMP2P only advertises the AP's master-kernel entry. */
    smp.words[0] = 0;
    smp.words[1] = 0;
    smp.words[2] = 1u << 16;
    smp.words[3] = (1u << 16) | 16u;
    smp.words[4] = 0;
    smp.words[5] = 0x7473616du;
    smp.words[6] = 0x6b2d7265u;
    smp.words[7] = 0x656e7265u;
    smp.words[8] = 0x6cu;
    smp.words[9] = 0;
    smp.words[0] = 0x504d5324u;
    fence();
    smp.words[1] = 1;                /* Written last to publish SMP2P v1. */
    kick(14);
    connect(part, control.words, tx, log_value);
}
