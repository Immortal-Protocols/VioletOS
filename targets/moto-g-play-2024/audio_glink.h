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

static int advertise(volatile uint32_t *ctrl, struct Item tx, unsigned id)
{
    const uint32_t intent[] = {QRTR_INTENT_BYTES, id};
    return send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_INTENT, 1, intent, 2);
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
};
#endif
