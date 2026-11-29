// MT6765 TOPRGU, from Motorola's drivers/watchdog/mtk_wdt.c.
#include "platform.h"
#include "watchdog_gate.h"
#include "watch.h"
static volatile uint32_t *reload;
static uint32_t last_reload;
// The supervisor's heartbeat (watchdog_gate.h), once Touch knows where it is.
static volatile const uint32_t *heartbeat;
static struct watchdog_gate gate;
static int closed;

void watchdog_attach(volatile uint32_t *registers) {
    if (registers[0] & 1u) {
        reload = &registers[0x08 / sizeof(uint32_t)];
        *reload = 0x1971;
        last_reload = ticks();
    }
}

void watchdog_heartbeat(volatile const uint32_t *word) {
    gate.seen = 0;
    gate.since = ticks();
    heartbeat = word;
}

void watchdog_progress(void) {
    if (!reload) return;
    uint32_t now = ticks();
    uint32_t beat = heartbeat ? *heartbeat : 0;
    // A supervisor whose loop has stopped gets no more kicks: the phone resets.
    if (heartbeat && !watchdog_gate_open(&gate, beat, now, WATCHDOG_GATE_MS * ticks_per_ms)) {
        // The watch words (watch.h): the first refusal after a kick.
        if (!closed) watch_slot(WATCH_TOUCH, WATCH_KICK, 1u << 23 | (beat & 0xffff), beat);
        closed = 1;
        return;
    }
    if (now - last_reload >= 100 * ticks_per_ms) {
        *reload = 0x1971;
        last_reload = now;
        closed = 0;
        watch_slot(WATCH_TOUCH, WATCH_KICK, beat & 0xffff, beat);
    }
}
