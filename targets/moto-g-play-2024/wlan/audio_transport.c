/* Radio owns the Qualcomm SMEM and APCS doorbell. Audio can queue only PCM
 * block lengths; all DSP commands, handles and IOVAs originate here. */
#include <stdint.h>
#define APCS_IPC 0x0f111008ul
#define FOGONA_AUDIO_RUNTIME
#include "../audio_glink.h"

void fg_audio_poll(void)
{
    struct FgAudioLink *link = FG_AUDIO_LINK;
    if (link->ready != FG_AUDIO_READY) return;
    volatile uint32_t *q = word(0x0b100000);
    volatile struct FgWlanHandoff *stats = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    static unsigned active, requested, token, sent_count, sent_intents[32];
    static unsigned long deadline;
    stats->audio_volume = q[13];
    if (q[3]) return;
    if ((active || requested) && read_counter() > deadline) goto invalid;
    volatile uint32_t *ctrl = link->ctrl;
    struct Item rx = link->rx, tx = link->tx;
    for (unsigned n = 0; n < 16; ++n) {
        unsigned head = ctrl[RX_HEAD], tail = ctrl[RX_TAIL];
        if (head == tail) break;
        if ((head | tail) & 7 || head >= rx.size || tail >= rx.size) goto invalid;
        unsigned used = (head + rx.size - tail) % rx.size, len = 8;
        fence();
        unsigned hdr = peek(rx, tail), op = hdr & 65535, val = peek(rx, tail + 4);
        if (op == GLINK_INTENT) {
            if (val > 256) goto invalid;
            len += 8 * val;
            if (used < len) break;
            if ((hdr >> 16) == link->remote) for (unsigned i = 0; i < val; ++i) {
                if (peek(rx, tail + 8 + 8*i) >= 68 && link->count < 32) {
                    link->credits[link->count++] = peek(rx, tail + 12 + 8*i);
                    requested = 0;
                }
            }
        } else if (op == GLINK_DATA || op == GLINK_DATA_CONT) {
            if (used < 16) break;
            unsigned bytes = peek(rx, tail + 8);
            if (bytes > rx.size - 16) goto invalid;
            len = 16 + ((bytes + 7) & ~7u);
            if (used < len) break;
            if ((hdr >> 16) != link->remote || val < 1 || val > 4 ||
                peek(rx, tail + 12) || op == GLINK_DATA_CONT) goto invalid;
            if (bytes == 56 && peek(rx, tail+36) == 0x05001004 && active &&
                peek(rx,tail+32) == token) {
                if (peek(rx,tail+48) != link->handle || peek(rx,tail+52) || peek(rx,tail+44) != 1 ||
                    peek(rx,tail+40) != 0x10000000u + (q[2] % 4)*16384) goto invalid;
                stats->audio_frames += q[4 + q[2] % 4];
                unsigned peak = q[9 + q[2] % 4];
                if (peak > stats->audio_peak) stats->audio_peak = peak;
                active = 0;
                fence();
                ++q[2];
            }
            /* Reuse the local receive intent with a single atomic TX frame. */
            if (!send(ctrl, tx, GLINK_RX_DONE_REUSE, QRTR_CHANNEL, val)) goto invalid;
        } else if ((op == GLINK_RX_DONE || op == GLINK_RX_DONE_REUSE) && (hdr >> 16) == link->remote) {
            for (unsigned i = 0; i < sent_count; ++i) {
                if (sent_intents[i] != val) continue;
                sent_intents[i] = sent_intents[--sent_count];
                if (op == GLINK_RX_DONE_REUSE && link->count < 32) link->credits[link->count++] = val;
                break;
            }
        } else if (op == GLINK_INTENT_REQUEST) {
            if (!send(ctrl, tx, GLINK_INTENT_REQUEST_ACK, QRTR_CHANNEL, 0)) break;
        } else if (op == GLINK_INTENT_REQUEST_ACK && !val) requested = 0;
        else if (op != GLINK_READ_NOTIF && op != GLINK_INTENT_REQUEST_ACK &&
                 op != GLINK_RX_DONE && op != GLINK_RX_DONE_REUSE && op != GLINK_SIGNALS) goto invalid;
        fence();
        ctrl[RX_TAIL] = (tail + len) % rx.size;
        if (op == GLINK_READ_NOTIF) kick(8);
    }
    unsigned tail = q[2], queued = q[1] - tail;
    fence();
    if (active || !queued) return;
    if (queued > 4) goto invalid;
    if (q[8] - tail <= queued && q[8] != tail) { q[2] = q[8]; return; }
    unsigned frames = q[4 + tail % 4];
    if (!frames || frames > 4096) goto invalid;
    if (!link->count) {
        if (!requested && send(ctrl, tx, GLINK_INTENT_REQUEST, QRTR_CHANNEL, 68)) {
            requested = 1;
            deadline = read_counter() + 2 * read_cntfrq();
        }
        return;
    }
    unsigned data[] = {68, 0, 0x4460, 0x302, 0x2003, 0x4001, tail+1, 0x0400100a,
                       0x10000000u + (tail % 4)*16384, 1, link->handle, frames*4, 0,0,0x10,0,0,0,0};
    if (sent_count == 32) goto invalid;
    unsigned credit = link->credits[link->count-1];
    if (send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA, credit, data, 19)) {
        --link->count;
        sent_intents[sent_count++] = credit;
        active = 1;
        token = tail+1;
        deadline = read_counter() + 2 * read_cntfrq();
        ++stats->audio_blocks;
    }
    return;
invalid:
    q[3] = stats->audio_errors = 1;
}
