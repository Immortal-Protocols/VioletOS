/* Qualcomm GLINK framing shared by the loader and runtime audio transport. */
enum {
    GLINK_VERSION = 0,
    GLINK_VERSION_ACK = 1,
    GLINK_OPEN = 2,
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
    ADSP_IPCRTR_CHANNEL = 2,
    ADSP_FASTRPC_CHANNEL = 3,
    QRTR_INTENT_BYTES = 2048,
    QRTR_HELLO = 2,
    QRTR_NEW_SERVER = 4,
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
    __asm__ volatile("dsb sy" ::: "memory");
}

static volatile uint32_t *word(unsigned long address)
{
    return (volatile uint32_t *)address;
}

static void kick(unsigned bit)
{
    fence();
    *word(APCS_IPC) = 1u << bit;
    fence();
}

/* Standalone loader trials start one remote at a time. */
#ifdef FOGONA_AUDIO_RUNTIME
static const unsigned glink_doorbell = 8;
#else
static unsigned glink_doorbell = 12;
#endif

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
    for (unsigned i = 0; i < (length - 8) / 4; ++i)
        tx.words[((head + 8 + 4 * i) % tx.size) / 4] = i < body_words ? body[i] : 0;
    fence();
    control[TX_HEAD] = (head + length) % tx.size;
    kick(glink_doorbell);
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

static int fg_glink_match_name(struct Item rx, unsigned body, unsigned name_bytes, const char *expected)
{
    unsigned exp_len = 0;
    while (expected[exp_len]) ++exp_len;
    unsigned total = exp_len + 1;
    if (name_bytes != total && name_bytes != exp_len) return 0;
    for (unsigned i = 0; i < exp_len; ++i) {
        uint8_t c = (uint8_t)(peek(rx, body + (i & ~3u)) >> (8u * (i & 3u)));
        if (c != (uint8_t)expected[i]) return 0;
    }
    if (name_bytes == total) {
        uint8_t nul = (uint8_t)(peek(rx, body + (exp_len & ~3u)) >> (8u * (exp_len & 3u)));
        if (nul != 0) return 0;
    }
    return 1;
}

static int fg_glink_open_name(volatile uint32_t *ctrl, struct Item tx, unsigned local_ch, const char *name)
{
    uint32_t words[8] = {0};
    unsigned len = 0;
    while (name[len] && len < 31) {
        words[len / 4] |= (uint32_t)(uint8_t)name[len] << (8u * (len & 3u));
        ++len;
    }
    ++len; /* include NUL terminator */
    unsigned word_count = (len + 3u) / 4u;
    return send_frame(ctrl, tx, (local_ch << 16) | GLINK_OPEN, len, words, word_count);
}

static int fg_glink_advertise_ch(volatile uint32_t *ctrl, struct Item tx, unsigned local_ch,
                                 unsigned size, unsigned id)
{
    const uint32_t intent[] = {size, id};
    return send_frame(ctrl, tx, (local_ch << 16) | GLINK_INTENT, 1, intent, 2);
}

static int advertise(volatile uint32_t *ctrl, struct Item tx, unsigned id)
{
    return fg_glink_advertise_ch(ctrl, tx, QRTR_CHANNEL, QRTR_INTENT_BYTES, id);
}

#ifdef FOGONA_DAILY_AUDIO
#include "memory.h"
/* Private to the loader and Radio, in the unused tail of the WLAN handoff page. */
_Static_assert(sizeof(struct FgWlanHandoff) <= 512, "separate DSP handoffs");
#define FG_AUDIO_READY 0x31414746u
#define FG_AUDIO_LINK ((struct FgAudioLink *)(uintptr_t)(FG_WLAN_HANDOFF + 512))
struct FgAudioLink {
    volatile uint32_t ready;
    volatile uint32_t *ctrl;
    struct Item tx, rx;
    unsigned remote, handle, count, credits[32];
    unsigned ipcrtr_remote, fastrpc_remote, seen_ch_count;
    unsigned seen_ch_info[8];
    unsigned seen_ch_name0[8];
    unsigned seen_ch_name1[8];
};

_Static_assert(512 + sizeof(struct FgAudioLink) <= FG_WIFI_TOTALS_OFFSET, "audio link overlaps Wi-Fi totals");

#define FG_ACCEL_MAGIC 0x43434156u
struct FgAccelSample {
    volatile uint32_t magic;
    volatile uint32_t state;
    volatile uint32_t chip_id;
    volatile uint32_t seq;
    volatile int32_t x_um_s2;
    volatile int32_t y_um_s2;
    volatile int32_t z_um_s2;
    volatile uint32_t diag;
    volatile uint32_t qrtr_svcs[16];
};
#ifdef FOGONA_AUDIO_RUNTIME
#define FG_ACCEL_SAMPLE ((struct FgAccelSample *)(uintptr_t)FG_RADIO_ACCEL_SAMPLE_VA)
#endif
#endif
