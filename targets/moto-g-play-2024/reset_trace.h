#pragma once
#include <stdint.h>

/* Numeric heartbeat at the end of the reserved ramoops console. Each aligned
 * word is independent so a watchdog between stores can leave adjacent samples. */
#define FG_TRACE_OFFSET 0xffc0u
/* One conditional reset hint immediately before the heartbeat. No fault
 * words, service hashes, stack addresses, log contents or identifiers. */
#define FG_NOTE_OFFSET (FG_TRACE_OFFSET - 16u)
struct fg_reset_note { uint32_t magic, epoch, kind, check; };
#define FG_NOTE_MAGIC 0x31524e56u
static inline void fg_note_store(volatile struct fg_reset_note *n, uint32_t epoch, uint32_t kind) {
    // The deadline can be observed on several ticks before the reset.
    if (n->magic == FG_NOTE_MAGIC && n->epoch == epoch && n->kind == kind &&
        n->check == ~(epoch ^ kind)) return;
    n->magic = 0;
    __sync_synchronize();
    n->epoch = epoch;
    n->kind = kind;
    n->check = ~(epoch ^ kind);
    __sync_synchronize();
    n->magic = FG_NOTE_MAGIC;
    __sync_synchronize();
}
static inline uint32_t fg_note_take(volatile struct fg_reset_note *n, uint32_t epoch) {
    uint32_t kind = n->kind;
    int valid = n->magic == FG_NOTE_MAGIC && n->epoch == epoch && n->check == ~(epoch ^ kind);
    n->magic = 0;
    __sync_synchronize();
    return valid && kind >= 1 && kind <= 4 ? kind : 0;
}
_Static_assert(sizeof(struct fg_reset_note) == FG_TRACE_OFFSET - FG_NOTE_OFFSET, "reset hint reservation");
#define FG_TRACE_MAGIC 0x46545231u
#define FG_TRACE_VERSION 2u
struct fg_trace {
    uint32_t magic, version, tk, usb, enter, exit, stage, modem, console_bytes, epoch;
    uint32_t usb_phase, usb_reset, usb_connect, usb_setup, usb_cmd_error, wire_stage;
};
_Static_assert(sizeof(struct fg_trace) <= 0x10000 - FG_TRACE_OFFSET, "console reservation");

/* The console text before both: "CGBD", where the text starts, how much there
 * is, then the text (Linux's persistent_ram_buffer, as the loader writes it).
 * It starts again when full. */
#define FG_RING_SIG 0x43474244u
#define FG_RING_LIMIT (FG_NOTE_OFFSET - 16u)
static inline void fg_ring_putc(volatile uint32_t *ring, unsigned char c) {
    uint32_t n = ring[2];
    if (ring[0] != FG_RING_SIG || n >= FG_RING_LIMIT) n = 0;
    ((volatile unsigned char *)ring)[12 + n] = c;
    __sync_synchronize();
    ring[1] = ring[2] = n + 1;
    ring[0] = FG_RING_SIG;
}
