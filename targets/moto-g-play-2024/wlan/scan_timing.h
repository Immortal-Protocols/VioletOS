#pragma once
#include <stdint.h>

// The naturally aligned uint64_t is atomically published to the USB reader.
union FgScanSample {
    uint64_t word;
    struct {
        uint8_t valid, result_count;
        uint16_t duration_ms, visits, max_visit_ms;
    } values;
};

_Static_assert(sizeof(union FgScanSample) == sizeof(uint64_t), "scan sample must fit one atomic word");

struct FgScanTiming {
    uint32_t start_ms, entered_ms;
    unsigned started, visiting;
    union FgScanSample sample;
};

enum {
    FG_WMI_SCAN_STARTED = 1,
    FG_WMI_SCAN_COMPLETED = 2,
    FG_WMI_SCAN_BSS_CHANNEL = 4,
    FG_WMI_SCAN_FOREIGN_CHANNEL = 8,
    FG_WMI_SCAN_DEQUEUED = 16,
    FG_WMI_SCAN_PREEMPTED = 32,
    FG_WMI_SCAN_START_FAILED = 64,
    FG_WMI_SCAN_FOREIGN_CHANNEL_EXIT = 256
};

static inline uint16_t fg_scan_time_ms(uint32_t start, uint32_t end)
{
    uint32_t duration = end - start;
    return duration > UINT16_MAX ? UINT16_MAX : (uint16_t)duration;
}

// The caller filters requestor, scan ID and VDEV. Discard an unpaired
// entry on a new channel; a terminal event alone cannot end a channel visit.
static inline void fg_scan_observe(struct FgScanTiming *t, uint32_t event, uint32_t ms)
{
    if (event == FG_WMI_SCAN_STARTED) {
        *t = (struct FgScanTiming){ .start_ms = ms, .started = 1 };
    } else if (event == FG_WMI_SCAN_DEQUEUED || event == FG_WMI_SCAN_PREEMPTED ||
               event == FG_WMI_SCAN_START_FAILED) {
        *t = (struct FgScanTiming){0};
    } else if (t->started && event == FG_WMI_SCAN_FOREIGN_CHANNEL) {
        t->entered_ms = ms;
        t->visiting = 1;
    } else if (t->visiting && (event == FG_WMI_SCAN_FOREIGN_CHANNEL_EXIT ||
                               event == FG_WMI_SCAN_BSS_CHANNEL)) {
        uint16_t elapsed = fg_scan_time_ms(t->entered_ms, ms);
        if (elapsed > t->sample.values.max_visit_ms) t->sample.values.max_visit_ms = elapsed;
        if (t->sample.values.visits < UINT16_MAX) ++t->sample.values.visits;
        t->visiting = 0;
    } else if (t->started && event == FG_WMI_SCAN_COMPLETED) {
        t->sample.values.valid = 1;
        t->sample.values.duration_ms = fg_scan_time_ms(t->start_ms, ms);
        t->started = t->visiting = 0;
    }
}
