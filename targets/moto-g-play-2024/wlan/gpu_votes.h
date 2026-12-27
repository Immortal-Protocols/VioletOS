#pragma once
/* The GPU's four supply votes, sent by Radio because Radio owns the one
 * channel to the power processor. The supervisor asks for them with one word,
 * on or off; the values are here. While they are held, Radio's own votes on
 * the same four resources are never sent below them.
 *
 * An unanswered or refused vote is an unknown supply: the page stops saying
 * "ready", which closes the GPU's ceiling, and the votes are sent again later,
 * three times at most. */
#include <stdint.h>
#define FG_GV_REQUEST_OFFSET 2172u
#define FG_GV_OFFSET 2176u
#define FG_GV_MAGIC 0x33565447u
#define FG_GV_TRIES 3u
#ifndef FG_GPU_VOTE_RELEASE
#define FG_GPU_VOTE_RELEASE 0
#endif
enum { FG_GV_SENT = 1u, FG_GV_READY = 2u, FG_GV_FAILED = 4u };
struct FgGvRecord { uint32_t seq, status; uint64_t begin, end; };
struct FgGvPage { uint32_t magic, version, size, serial, status, tries; uint64_t frequency; struct FgGvRecord sent[4]; };
_Static_assert(sizeof(struct FgGvPage) == 128, "GPU votes page");
/* rwmx and rwcx levels for 1,114.8 MHz, the DDR clock (kHz) and the bus (bytes/s, IPA's 100 MB/s on top). */
static const u32 fg_gv_type[4] = {0x786d7772u, 0x78637772u, 0x326b6c63u, 0x766c7362u};
static const u32 fg_gv_key[4] = {0x006c6676u, 0x006c6676u, 0x007a484bu, 0x00007762u};
static const uint64_t fg_gv_value[4] = {128u, 416u, 2042969u, 4185000000ull};
static struct FgGvPage fg_gv;
static volatile struct FgGvPage *fg_gv_page;
static unsigned fg_gv_busy, fg_gv_pinned;
/* What Radio itself last asked of the same four, to go back to. */
static uint64_t fg_gv_own[4];

static void fg_gv_publish(void) {
    if (!fg_gv_page) return;
    unsigned seq = (fg_gv_page->serial + 1u) | 1u;
    fg_gv_page->serial = seq; __atomic_thread_fence(__ATOMIC_SEQ_CST);
    fg_gv_page->magic = FG_GV_MAGIC; fg_gv_page->version = 3; fg_gv_page->size = sizeof fg_gv;
    fg_gv_page->status = fg_gv.status; fg_gv_page->tries = fg_gv.tries; fg_gv_page->frequency = fg_gv.frequency;
    for (unsigned i = 0; i < 4; i++) fg_gv_page->sent[i] = fg_gv.sent[i];
    __atomic_thread_fence(__ATOMIC_RELEASE); fg_gv_page->serial = seq + 1u;
}
static int fg_gv_kind(const u32 *p, unsigned words) {
    if (words < 12 || p[2] != 0x00716572u || p[5] != 0 || p[7] != 0) return -1;
    for (int i = 0; i < 4; i++) if (p[6] == fg_gv_type[i] && p[9] == fg_gv_key[i]) return i;
    return -1;
}
/* Every request Radio makes of the power processor goes through here. */
static unsigned fg_gv_send(struct RpmLink *l, const u32 *p, unsigned words, unsigned seq, unsigned ms) {
    if (__atomic_exchange_n(&fg_gv_busy, 1u, __ATOMIC_ACQUIRE)) return 3u;
    u32 copy[32]; unsigned status = 3u;
    if (words <= 32u) {
        for (unsigned i = 0; i < words; i++) copy[i] = p[i];
        int kind = fg_gv_kind(copy, words);
        int odd = 0;
        if (kind >= 0) {
            unsigned wide = kind == 3;
            odd = copy[10] != (wide ? 8u : 4u) || words != (wide ? 13u : 12u);
            if (!odd) {
                uint64_t value = copy[11] | (wide ? (uint64_t)copy[12] << 32 : 0);
                fg_gv_own[kind] = value;
                if (fg_gv_pinned && value < fg_gv_value[kind]) {
                    copy[11] = (u32)fg_gv_value[kind];
                    if (wide) copy[12] = (u32)(fg_gv_value[kind] >> 32);
                }
            }
        }
        /* A shape this cannot raise to the held value must not lower it. */
        status = odd && fg_gv_pinned ? 2u : rpm_send_wait_status_unlocked(l, copy, words, seq, ms);
        if (kind >= 0 && fg_gv_pinned && !odd && status != 1u) {
            fg_gv.status = (fg_gv.status | FG_GV_FAILED) & ~FG_GV_READY; fg_gv_publish();
        }
    }
    __atomic_store_n(&fg_gv_busy, 0u, __ATOMIC_RELEASE);
    return status;
}
static int fg_gv_vote(struct RpmLink *l, unsigned kind, uint64_t value, unsigned seq) {
    unsigned wide = kind == 3;
    const u32 packet[] = {wide ? 44u : 40u, 0, 0x00716572u, wide ? 36u : 32u, seq, 0, fg_gv_type[kind], 0,
                          wide ? 16u : 12u, fg_gv_key[kind], wide ? 8u : 4u, (u32)value, (u32)(value >> 32)};
    if (__atomic_exchange_n(&fg_gv_busy, 1u, __ATOMIC_ACQUIRE)) return 0;
    uint64_t begin = read_counter();
    unsigned status = rpm_send_wait_status_unlocked(l, packet, wide ? 13u : 12u, seq, 500u);
    fg_gv.sent[kind] = (struct FgGvRecord){seq, status, begin, read_counter()};
    __atomic_store_n(&fg_gv_busy, 0u, __ATOMIC_RELEASE);
    return status == 1u;
}
/* From Radio's loop. Blocks it for four answers when something changes. */
static void fg_gv_tick(struct RpmLink *l, volatile void *handoff, unsigned long now_ms) {
    static unsigned seq = 0x7e100000u;
    static unsigned long next_ms;
    static unsigned gives;
    volatile const uint32_t *request = (volatile const uint32_t *)((volatile uint8_t *)handoff + FG_GV_REQUEST_OFFSET);
    if (!fg_gv_page) {
        fg_gv_page = (volatile struct FgGvPage *)((volatile uint8_t *)handoff + FG_GV_OFFSET);
        fg_gv.frequency = read_cntfrq();
    }
    int want = *request == 1u, ready = (fg_gv.status & (FG_GV_READY | FG_GV_FAILED)) == FG_GV_READY;
    if (want) gives = 0;
    if (want && !ready) {
        if (fg_gv.tries >= FG_GV_TRIES || now_ms < next_ms) return;
        fg_gv.tries++; next_ms = now_ms + 5000ul;
        if (!rpm_open_ms(l, 500u)) return;
        /* Pinned first: a vote of Radio's own between these must not undo one. */
        fg_gv_pinned = 1; fg_gv.status = FG_GV_SENT; fg_gv_publish();
        int ok = 1;
        for (unsigned i = 0; i < 4 && ok; i++) ok = fg_gv_vote(l, i, fg_gv_value[i], ++seq);
        if (ok) { fg_gv.status |= FG_GV_READY; fg_gv.tries = 0; } else fg_gv.status |= FG_GV_FAILED;
        fg_gv_publish();
    } else if (!want && fg_gv_pinned && FG_GPU_VOTE_RELEASE && gives < FG_GV_TRIES && now_ms >= next_ms) {
        /* Not ready before anything goes down, and not pinned only once it did. */
        fg_gv.status &= ~FG_GV_READY; fg_gv_publish();
        next_ms = now_ms + 5000ul;
        /* A processor that does not answer is asked three times, one vote each:
         * Radio waits for every answer. The votes stay pinned, and not ready. */
        gives++;
        int ok = 1;
        for (unsigned i = 4; i-- > 0 && ok;) ok = fg_gv_vote(l, i, fg_gv_own[i], ++seq);
        if (ok) { fg_gv_pinned = 0; fg_gv.status = 0; }
        fg_gv_publish();
    }
}
