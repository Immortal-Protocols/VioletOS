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

#include "../audio_glink.h"
static volatile uint32_t *partition(unsigned host)
{
    volatile uint32_t *toc = word(SMEM_BASE + SMEM_TOC);
    unsigned count = toc[2];
    if (toc[0] != 0x434f5424u || toc[1] != 1 || count > (4096 - 32) / 48) return 0;
    for (unsigned i = 0; i < count; ++i) {
        volatile uint32_t *entry = toc + 8 + 12 * i;
        unsigned hosts = entry[3];
        if (hosts != host && hosts != (host << 16)) continue;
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

static int provision(volatile uint32_t *part, struct Item *smp, struct Item *ctrl, struct Item *tx, unsigned smp_id)
{
    volatile uint32_t *lock = word(TCSR_LOCK3);
    unsigned long deadline = read_counter() + read_cntfrq() / 10;
    do {
        *lock = 1;                    /* The AP's hardware mutex owner ID. */
        fence();
        if (*lock != 1) continue;
        *smp = get_item(part, smp_id, 340);
        *ctrl = get_item(part, GLINK_DESCRIPTOR, 32);
        *tx = get_item(part, GLINK_TX, 16384);
        fence();
        *lock = 0;
        fence();
        return smp->words && ctrl->words && tx->words;
    } while (read_counter() < deadline);
    return 0;
}

static void qrtr_server(struct Item rx, unsigned start, unsigned bytes,
                        void (*log_value)(const char *, unsigned long))
{
    if (bytes < 16) return;
    uint32_t first = peek(rx, start), type, header, source_port, dest_port, body;
    if (first == 1 && bytes >= 32) {
        type = peek(rx, start + 4);
        source_port = peek(rx, start + 12);
        dest_port = peek(rx, start + 28);
        body = peek(rx, start + 20);
        header = 32;
    } else if ((first & 255u) == 3) {
        type = (first >> 8) & 255u;
        source_port = peek(rx, start + 8) >> 16;
        dest_port = peek(rx, start + 12) >> 16;
        body = peek(rx, start + 4);
        header = 16 + (first >> 24);
    } else return;

    /* QRTR control port -2, or its old 16-bit representation. */
    if ((source_port != 0xfffffffeu && source_port != 0xfffeu)
        || (dest_port != 0xfffffffeu && dest_port != 0xfffeu && dest_port != 0xffffu)
        || type != QRTR_NEW_SERVER || header & 3u || header > bytes
        || body != 20 || bytes - header != body)
        return;
    start += header;
    if (peek(rx, start) != QRTR_NEW_SERVER) return;
    unsigned service = peek(rx, start + 4);
    log_value("modem: QRTR service ", service);
    if (service == WLFW_SERVICE) {
        log_value("modem: WLFW instance ", peek(rx, start + 8));
        log_value("modem: WLFW node ", peek(rx, start + 12));
        log_value("modem: WLFW port ", peek(rx, start + 16));
    }
}

#ifdef FOGONA_SPEAKER_GRAPH
#include "speaker_gpr.h"
#endif

static void discover(volatile uint32_t *part, volatile uint32_t *ctrl, struct Item tx,
                     unsigned remote, unsigned audio, void (*log_value)(const char *, unsigned long))
{
    /* A QRTR v1 control packet, sent on a remote intent. Stock Android
     * traces show the AP as QRTR node 1 and the modem as node 0.
     */
    const uint32_t hello[] = {
        52, 0,                                  /* GLINK chunk bytes, bytes remaining */
        1, QRTR_HELLO, 1, 0xfffffffeu, 0, 20, 0, 0xfffffffeu,
        QRTR_HELLO, 0, 0, 0, 0,
    };
    /* spf_core_is_apm_ready on RETUS: GET_SPF_STATE, service 3 to APM 1. */
    const uint32_t spf_state[] = {24, 0, 0x1860, 0x0302, 3, 1, 0, 0x01001021};
    const uint32_t *message = audio ? spf_state : hello;
    unsigned words = audio ? sizeof(spf_state)/4 : sizeof(hello)/4;
    for (unsigned id = 1; id <= 4; ++id)
        if (!advertise(ctrl, tx, id)) return;
    int said_hello = 0;
    unsigned credits[32], available = 0, attempts = 0;
    unsigned credit_bytes[32], largest = 0;
    unsigned busy_id[32], busy_bytes[32], busy_count = 0;
#ifdef FOGONA_SPEAKER_GRAPH
    struct SpeakerTrial trial;
    trial.next = (const uint32_t *)speaker_parameters;
    trial.end = (const uint32_t *)speaker_parameters_end;
    unsigned graph_words = next_speaker_command(&trial);
    unsigned graph_ready = 0, graph_sent = 0, cal_handle = 0, pcm_handle = 0, intent_token = ~0u;
    int core_held = 0, clock_held = 0, started = 0, opened = 0, unwind = 0;
#endif
    unsigned long next_query = read_counter();
    unsigned long deadline = read_counter() + read_cntfrq() * (audio ? 12 : 4);
    while (read_counter() < deadline) {
#ifdef FOGONA_SPEAKER_GRAPH
        if (audio && graph_ready && !graph_sent) {
            for (unsigned i = 0; i < available; ++i) {
                if (credit_bytes[i] < trial.frame[0]) continue;
                if (busy_count >= 32) break;
                if (!send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA,
                                credits[i], trial.frame, trial.words)) break;
                busy_id[busy_count] = credits[i];
                busy_bytes[busy_count++] = credit_bytes[i];
                credits[i] = credits[--available];
                credit_bytes[i] = credit_bytes[available];
                if (trial.frame[7] == 0x0400100a) {
                    for (unsigned n = 0; n < 24; ++n)
                        log_value("speaker: playing feedback 750/500 Hz ", feedback_score());
                    fogona_output_disable();
                }
                graph_sent = 1;
                log_value("adsp: speaker command sent ", trial.frame[7]);
                break;
            }
            if (!graph_sent && intent_token != trial.frame[6] &&
                send(ctrl, tx, GLINK_INTENT_REQUEST, QRTR_CHANNEL, trial.frame[0]))
                intent_token = trial.frame[6];
        } else if (!graph_ready)
#endif
        if (audio && available && read_counter() >= next_query) {
            if (send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA, credits[available-1], message, words)) {
                --available;
                ++attempts;
                next_query = read_counter() + read_cntfrq() / 4;
            }
        }
        struct Item rx = get_item(part, GLINK_RX, 0);
        if (rx.size < 16 || rx.size & 7u) continue;
        unsigned head = ctrl[RX_HEAD], tail = ctrl[RX_TAIL];
        if ((head | tail) & 7u || head >= rx.size || tail >= rx.size || head == tail) continue;
        unsigned used = (head + rx.size - tail) % rx.size, length = 8;
        fence();
        unsigned hdr = peek(rx, tail), value = peek(rx, tail + 4);
        unsigned command = hdr & 65535u, channel = hdr >> 16;
        if (command == GLINK_INTENT) {
            if (value > 256) break;
            length += 8 * value;
            if (used < length) continue;
            if (channel == remote && (audio || !said_hello)) {
                for (unsigned i = 0; i < value; ++i) {
                    if (peek(rx, tail + 8 + 8 * i) < message[0]) continue;
                    unsigned id = peek(rx, tail + 12 + 8 * i);
                    if (audio) {
                        unsigned size = peek(rx, tail + 8 + 8 * i);
                        if (size > largest) { largest = size; log_value("adsp: largest receive intent ", size); }
                        unsigned idx = available;
                        if (available == 32) {
                            idx = 0;
                            for (unsigned k = 1; k < available; ++k)
                                if (credit_bytes[k] < credit_bytes[idx]) idx = k;
                            if (size <= credit_bytes[idx]) continue;
                        } else ++available;
                        credit_bytes[idx] = size;
                        credits[idx] = id;
                        continue;
                    }
                    said_hello = send_frame(ctrl, tx, QRTR_CHANNEL << 16 | GLINK_DATA,
                                            id, message, words);
                    if (said_hello) log_value(audio ? "adsp: GET_SPF_STATE sent " : "modem: QRTR hello sent ", id);
                    break;
                }
            }
        } else if (command == GLINK_DATA || command == GLINK_DATA_CONT) {
            if (used < 16) continue;
            unsigned bytes = peek(rx, tail + 8), left = peek(rx, tail + 12);
            if (bytes > rx.size - 16) break;
            length = 16 + ((bytes + 7) & ~7u);
            if (used < length) continue;
            if (audio && bytes >= 24) log_value("adsp: received opcode ", peek(rx, tail + 36));
            unsigned opcode = bytes >= 24 ? peek(rx, tail + 36) : 0;
            int basic = opcode == 0x02001005;
            int prm = opcode == 0x02001002 || opcode == 0x02001003;
            int mapped = opcode == 0x02001001 && bytes == 28;
            int played = opcode == 0x05001004 && bytes == 56;
            if (audio && command == GLINK_DATA && left == 0 && value >= 1 && value <= 4 &&
                channel == remote && ((bytes >= 32 && (basic || prm)) || mapped || played)) {
                if (basic || prm) log_value("adsp: response to ", peek(rx, tail + 40));
                unsigned status = mapped ? 0 : peek(rx, tail + (played ? 52 : 44));
                log_value("adsp: response status ", status);
#ifdef FOGONA_SPEAKER_GRAPH
                if (graph_sent && ((mapped && trial.frame[7] == 0x0100100c) ||
                    (played && trial.frame[7] == 0x0400100a && peek(rx, tail+48) == pcm_handle) ||
                    (basic && peek(rx, tail + 40) == trial.frame[7]) ||
                    (prm && trial.frame[5] == 2 && peek(rx, tail + 40) == trial.frame[13] &&
                     ((opcode == 0x02001002 && trial.frame[7] == 0x0100100f) ||
                      (opcode == 0x02001003 && trial.frame[7] == 0x01001010)))) &&
                    peek(rx, tail + 32) == trial.frame[6]) {
                    unsigned error = status;
                    if (mapped && trial.frame[10] != 0x10000000u) {
                        cal_handle = peek(rx, tail + 40);
                    } else if (mapped) {
                        pcm_handle = peek(rx, tail+40);
#ifndef FOGONA_DAILY_AUDIO
                        unsigned on = fogona_output_enable();
                        log_value("speaker: enabled outputs ", on);
                        if (on) {
                            for (unsigned n = 0; n < 3; ++n)
                                log_value("speaker: idle feedback 750/500 Hz ", feedback_score());
                        }
#endif
                    }
                    if (played) log_value("speaker: DSP consumed PCM status ", status);
                    send(ctrl, tx, GLINK_RX_DONE, QRTR_CHANNEL, value);
                    fence();
                    ctrl[RX_TAIL] = (tail + length) % rx.size;
                    advertise(ctrl, tx, value);
#ifdef FOGONA_DAILY_AUDIO
                    if (mapped && pcm_handle) {
                        struct FgAudioLink *link = FG_AUDIO_LINK;
                        link->ctrl = ctrl; link->tx = tx; link->rx = rx;
                        link->remote = remote; link->handle = pcm_handle;
                        link->count = 0;
                        for (unsigned i = 0; i < available; ++i)
                            if (credit_bytes[i] >= 72) link->credits[link->count++] = credits[i];
                        fence();
                        link->ready = FG_AUDIO_READY;
                        return;
                    }
#endif
#ifdef FOGONA_DAILY_AUDIO
                    if (trial.frame[7] == 0x0100100f && trial.frame[13] == 0x0800102c && trial.frame[17] != 0x100) {
                        extern void fg_codec_identify(void (*)(const char *, unsigned long));
                        log_value("codec: clock id/status ", ((unsigned long)trial.frame[17]<<32)|error);
                        if (!error && trial.frame[17] == 0x308) fg_codec_identify(log_value);
                    }
#endif
                    if (!error && trial.frame[7] == 0x0100100f && trial.frame[13] == 0x08001032) {
                        log_value("speaker: pin configuration ", fogona_i2s_pins(1));
                        unsigned smmu = fogona_pcm_map();
                        log_value("speaker: dedicated PCM mapping ", smmu);
                        if (!smmu) error = 1;
                    }
                    if (!error && trial.frame[7] == 0x0100100d && !pcm_handle) {
                        fogona_cal_unmap();
                        cal_handle = 0;
                    }
                    if (!error && trial.frame[7] == 0x01001004) {
                        log_value("speaker: restored pins ", fogona_i2s_pins(0));
                    }
                    if (!error && trial.frame[7] == 0x01001002 && trial.frame[17] == 0xb0000002) {
                        started = 1;
                        unsigned left = fogona_speaker_clock(0x35);
                        unsigned right = fogona_speaker_clock(0x34);
                        log_value("speaker: left running clock status ", left);
                        log_value("speaker: right running clock status ", right);
                        if (left == UINT32_MAX || right == UINT32_MAX ||
                            (left & 0x11) != 0x11 || (right & 0x11) != 0x11) error = 1;
                    }
                    if (!error) {
                        if (trial.frame[7] == 0x01001000) opened = 1;
                        if (trial.frame[7] == 0x01001002) started = 1;
                        if (trial.frame[7] == 0x0100100d) pcm_handle = 0;
                        if (trial.frame[7] == 0x0100100f && trial.frame[13] == 0x08001032) core_held = 1;
                        if (trial.frame[7] == 0x0100100f && trial.frame[13] == 0x0800102c) clock_held = 1;
                    } else unwind = 1;
                    do {
                        if (!next_speaker_command(&trial)) return;
                    } while (unwind &&
                        !((pcm_handle || cal_handle) && trial.frame[7] == 0x0100100d) &&
                        !(started && trial.frame[7] == 0x01001003) &&
                        !(opened && trial.frame[7] == 0x01001004) &&
                        !(trial.frame[7] == 0x01001010 &&
                          ((clock_held && trial.frame[13] == 0x0800102c) ||
                           (core_held && trial.frame[13] == 0x08001032))));
                    if (trial.frame[7] == 0x01001006 && trial.frame[8]) trial.frame[10] = cal_handle;
                    if (trial.frame[7] == 0x0400100a) trial.frame[10] = pcm_handle;
                    if (trial.frame[7] == 0x0100100d) trial.frame[8] = pcm_handle ? pcm_handle : cal_handle;
                    graph_sent = 0;
                    continue;
                }
#endif
            }
            if (channel == remote && value >= 1 && value <= 4 && left == 0) {
                if (command == GLINK_DATA && bytes <= QRTR_INTENT_BYTES) {
                    if (!audio) qrtr_server(rx, tail + 16, bytes, log_value);
                    else if (bytes == 28 && peek(rx, tail + 16) == 0x1c60 &&
                             peek(rx, tail + 36) == 0x02001007) {
                        log_value("adsp: SPF state ", peek(rx, tail + 40));
                        if (peek(rx, tail + 40) == 1 && send(ctrl, tx, GLINK_RX_DONE, QRTR_CHANNEL, value)) {
                            fence();
                            ctrl[RX_TAIL] = (tail + length) % rx.size;
#ifdef FOGONA_SPEAKER_GRAPH
                            if (!graph_words) return;
                            graph_ready = 1;

                            advertise(ctrl, tx, value);
                            continue;
#else
                            return;
#endif
                        }
                    }
                }
                if (!send(ctrl, tx, GLINK_RX_DONE, QRTR_CHANNEL, value)
                    || !advertise(ctrl, tx, value)) break;
            }
        } else if (audio && command == GLINK_INTENT_REQUEST_ACK) {
            log_value("adsp: intent request ack ", value);
        } else if (audio && (command == GLINK_RX_DONE_REUSE || command == GLINK_RX_DONE) && channel == remote) {
            unsigned bytes = 24;
            for (unsigned i = 0; i < busy_count; ++i) {
                if (busy_id[i] != value) continue;
                bytes = busy_bytes[i];
                busy_id[i] = busy_id[--busy_count];
                busy_bytes[i] = busy_bytes[busy_count];
                break;
            }
            if (command == GLINK_RX_DONE_REUSE && available < 32) {
                credit_bytes[available] = bytes;
                credits[available++] = value;
            }
        } else if (command == GLINK_INTENT_REQUEST && channel == remote) {
            if (audio) log_value("adsp: requested receive bytes ", value);
            if (!send(ctrl, tx, GLINK_INTENT_REQUEST_ACK, QRTR_CHANNEL, 0)) break;
        } else if (command == GLINK_OPEN) {
            unsigned name = value & 65535u;
            if (name == 0 || name > 32) break;
            length += (name + 7) & ~7u;
            if (used < length) continue;
#ifdef FOGONA_DAILY_AUDIO
            if (audio && channel != remote) {
                unsigned body = (tail + 8) % rx.size;
                struct FgAudioLink *link = FG_AUDIO_LINK;
                log_value("adsp: peer GLINK_OPEN ch/len ", (channel << 16) | name);
                if (link->seen_ch_count < 8) {
                    unsigned k = link->seen_ch_count++;
                    link->seen_ch_info[k] = (channel << 16) | name;
                    link->seen_ch_name0[k] = peek(rx, body);
                    link->seen_ch_name1[k] = name > 4 ? peek(rx, body + 4) : 0;
                }
                if (fg_glink_match_name(rx, body, name, "IPCRTR")) {
                    send(ctrl, tx, GLINK_OPEN_ACK, channel, 0);
                    link->ipcrtr_remote = channel;
                } else if (fg_glink_match_name(rx, body, name, "fastrpcglink-apps-dsp")) {
                    send(ctrl, tx, GLINK_OPEN_ACK, channel, 0);
                    link->fastrpc_remote = channel;
                }
            }
#endif
        } else if (command != GLINK_INTENT_REQUEST_ACK && command != GLINK_READ_NOTIF && command != GLINK_RX_DONE
                   && command != GLINK_RX_DONE_REUSE && command != GLINK_SIGNALS) {
            log_value("modem: QRTR paused at GLINK command ", hdr);
            return;
        }
        ctrl[RX_TAIL] = (tail + length) % rx.size;
        if (command == GLINK_READ_NOTIF) kick(glink_doorbell);
    }
    log_value(audio ? "adsp: SPF readiness attempts " : "modem: QRTR discovery ended, hello sent ", audio ? attempts : (unsigned)said_hello);
}

static void connect(volatile uint32_t *part, volatile uint32_t *ctrl, struct Item tx, unsigned audio,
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
                if (audio) {
                    /* "adsp_apps" including its NUL; GPR channel on the LPASS edge. */
                    const uint32_t name[] = {0x70736461u, 0x7070615fu, 0x73u};
                    if (!send_frame(ctrl, tx, (1u << 16) | GLINK_OPEN, 10, name, 3)) continue;
                } else if (!send(ctrl, tx, GLINK_OPEN, QRTR_CHANNEL, 7)) continue;
                open_sent = 1;
                log_value(audio ? "adsp: GLINK v1 acknowledged " : "modem: GLINK v1 acknowledged ", part[3]);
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
            if ((audio && fg_glink_match_name(rx, body, name_bytes, "adsp_apps")) ||
                (!audio && name_bytes == 7 && peek(rx, body) == 0x52435049u &&
                 (peek(rx, body + 4) & 0xffffffu) == 0x005254u)) {
                if (!send(ctrl, tx, GLINK_OPEN_ACK, parameter, 0)) continue;
                remote = parameter;
            }
#ifdef FOGONA_DAILY_AUDIO
            else if (audio) {
                struct FgAudioLink *link = FG_AUDIO_LINK;
                log_value("adsp: connect GLINK_OPEN ch/len ", (parameter << 16) | name_bytes);
                if (link->seen_ch_count < 8) {
                    unsigned k = link->seen_ch_count++;
                    link->seen_ch_info[k] = (parameter << 16) | name_bytes;
                    link->seen_ch_name0[k] = peek(rx, body);
                    link->seen_ch_name1[k] = name_bytes > 4 ? peek(rx, body + 4) : 0;
                }
                if (fg_glink_match_name(rx, body, name_bytes, "IPCRTR")) {
                    if (send(ctrl, tx, GLINK_OPEN_ACK, parameter, 0))
                        link->ipcrtr_remote = parameter;
                } else if (fg_glink_match_name(rx, body, name_bytes, "fastrpcglink-apps-dsp")) {
                    if (send(ctrl, tx, GLINK_OPEN_ACK, parameter, 0))
                        link->fastrpc_remote = parameter;
                }
            }
#endif
        } else if (command == GLINK_OPEN_ACK && parameter == QRTR_CHANNEL && open_sent) {
            open_acked = 1;
        } else if (command != GLINK_READ_NOTIF) {
            log_value("modem: GLINK paused at command ", header);
            return;
        }
        ctrl[RX_TAIL] = (tail + length) % rx.size;
        if (command == GLINK_READ_NOTIF) kick(glink_doorbell);
        if (open_acked && remote) {
            if (audio) {
                log_value("adsp: GPR adsp_apps channel open ", remote);
                discover(part, ctrl, tx, remote, 1, log_value);
#ifdef FOGONA_SPEAKER_GRAPH
#ifdef FOGONA_DAILY_AUDIO
                if (FG_AUDIO_LINK->ready == FG_AUDIO_READY) return;
#endif
                fogona_output_disable();
                fogona_i2s_pins(0);
                fogona_pcm_unmap();
#endif
                return;
            }
            log_value("modem: IPCRTR open, modem channel ", remote);
            discover(part, ctrl, tx, remote, 0, log_value);
            return;
        }
    }
    struct Item peer = get_item(part, audio ? 443 : SMP2P_RX, 0);
    log_value(audio ? "adsp: GLINK timeout, peer SMP2P bytes " : "modem: GLINK timeout, peer SMP2P bytes ", peer.size);
}

static void glink(unsigned host, void (*log_value)(const char *, unsigned long))
{
#ifdef FOGONA_DAILY_AUDIO
    if (host == 2) {
        struct FgAudioLink *link = FG_AUDIO_LINK;
        link->ready = 0;
        link->ipcrtr_remote = 0;
        link->fastrpc_remote = 0;
        link->seen_ch_count = 0;
    } else {
        FG_AUDIO_LINK->ready = 0;
    }
#endif
    glink_doorbell = host == 2 ? 8 : 12;
    volatile uint32_t *part = partition(host);
    if (!part) {
        log_value("modem: SMEM partition unavailable ", 0);
        return;
    }
    struct Item smp, control, tx;
    if (!provision(part, &smp, &control, &tx, host == 2 ? 429 : SMP2P_TX)) {
        log_value("modem: cannot reserve SMEM queues ", 0);
        return;
    }
    /* SMP2P master-kernel entry (0) plus LPASS SEE PROC_AWAKE "sleepstate" (1). */
    unsigned nent = host == 2 ? 2u : 1u;
    smp.words[0] = 0;
    smp.words[1] = 0;
    smp.words[2] = host << 16;
    smp.words[3] = (nent << 16) | 16u;
    smp.words[4] = 0;
    smp.words[5] = 0x7473616du;
    smp.words[6] = 0x6b2d7265u;
    smp.words[7] = 0x656e7265u;
    smp.words[8] = 0x6cu;
    smp.words[9] = 0;
    if (host == 2) {
        smp.words[10] = 0x65656c73u; /* "slee" */
        smp.words[11] = 0x61747370u; /* "psta" */
        smp.words[12] = 0x00006574u; /* "te\0\0" */
        smp.words[13] = 0u;
        smp.words[14] = (1u << 12);  /* BIT(12) PROC_AWAKE */
    }
    smp.words[0] = 0x504d5324u;
    fence();
    smp.words[1] = 1;                /* Written last to publish SMP2P v1. */
    kick(host == 2 ? 10 : 14);
    connect(part, control.words, tx, host == 2, log_value);
}

void fogona_modem_glink(void (*log_value)(const char *, unsigned long)) { glink(1, log_value); }
#ifdef FOGONA_AUDIO_PAYLOAD
void fogona_audio_glink(void (*log_value)(const char *, unsigned long)) { glink(2, log_value); }
#endif
