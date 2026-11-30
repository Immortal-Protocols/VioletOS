/* Radio owns the Qualcomm SMEM and APCS doorbell. Audio can queue only PCM
 * block lengths; all DSP commands, handles and IOVAs originate here. */
#include <stdint.h>
#define APCS_IPC 0x0f111008ul
#define FOGONA_AUDIO_RUNTIME
#include "../audio_glink.h"
static void codec_wait_us(unsigned us)
{
    unsigned long until = read_counter() + read_cntfrq() * us / 1000000;
    while (read_counter() < until) {}
}
#include "../wcd937x.h"
#include "../headphone.h"
#include "../microphone.h"

void fg_audio_poll(void)
{
    struct FgAudioLink *link = FG_AUDIO_LINK;
    if (link->ready != FG_AUDIO_READY) return;
    volatile uint32_t *q = word(0x0b100000);
    volatile struct FgWlanHandoff *stats = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    static unsigned active, requested, token, sent_count, sent_intents[32];
    static unsigned long deadline;
    static unsigned long next_jack;
    if ((stats->codec_ready & 2) && read_counter() >= next_jack) {
        unsigned value;
        stats->jack_sample = wcd_read(0x3019, &value) ? 256 + value : 0;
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
    q[14] = stats->jack_sample;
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
    static unsigned mic_epoch, mic_active, mic_pending, mic_slot, mic_token, mic_generation;
    static unsigned long mic_deadline;
    enum { STOPPED, PREPARED, RUNNING };
    static unsigned graph_state = PREPARED, graph_op, graph_token, failed_epoch;
    static unsigned long graph_deadline;
    unsigned want_mic = q[17];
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
        mic_active = microphone_on();
        if (!mic_active) {
            failed_epoch = mic_epoch;
            microphone_off();
            stats->mic_error = 1;
        } else stats->mic_error = 0;
    }
    q[25] = stats->audio_request;
    fence();
    q[24] = stats->audio_serial;
    for (unsigned i = 0; i < 6; ++i) stats->mic_band[i] = q[26+i];
    stats->mic_peak = q[23];
    stats->mic_mode = q[22];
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
                if (peek(rx, tail + 8 + 8*i) >= 72 && link->count < 32) {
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
                    fence();
                    ++q[18];
                    stats->mic_frames += size / 2;
                }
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
    if (active || !queued) return;
    if (queued > 4) goto invalid;
    if (q[8] - tail <= queued && q[8] != tail) { q[2] = q[8]; return; }
    unsigned frames = q[4 + tail % 4];
    if (!frames || frames > 4096) goto invalid;
    if (!link->count) {
        if (!requested && send(ctrl, tx, GLINK_INTENT_REQUEST, QRTR_CHANNEL, 72)) {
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
