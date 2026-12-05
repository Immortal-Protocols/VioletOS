#include <assert.h>
#include "scan_timing.h"

int main(void)
{
    struct FgScanTiming t = {0};
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL, 5);
    fg_scan_observe(&t, FG_WMI_SCAN_COMPLETED, 9);
    assert(t.sample.word == 0);

    fg_scan_observe(&t, FG_WMI_SCAN_STARTED, UINT32_MAX - 9);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL, UINT32_MAX - 3);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL_EXIT, 12);
    fg_scan_observe(&t, FG_WMI_SCAN_BSS_CHANNEL, 14);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL, 20);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL, 22);
    fg_scan_observe(&t, FG_WMI_SCAN_BSS_CHANNEL, 25);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL, 30);
    fg_scan_observe(&t, FG_WMI_SCAN_COMPLETED, 45);
    assert(t.sample.values.valid && t.sample.values.duration_ms == 55);
    assert(t.sample.values.visits == 2 && t.sample.values.max_visit_ms == 16);

    fg_scan_observe(&t, FG_WMI_SCAN_STARTED, 20);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL, 20);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL_EXIT, 80000);
    fg_scan_observe(&t, FG_WMI_SCAN_COMPLETED, 90000);
    assert(t.sample.values.visits == 1 && t.sample.values.max_visit_ms == UINT16_MAX);
    assert(t.sample.values.duration_ms == UINT16_MAX);
    t.sample.values.result_count = 64;
    union FgScanSample published = { .word = t.sample.word };
    assert(published.values.valid == 1 && published.values.result_count == 64);
    assert(published.values.duration_ms == UINT16_MAX && published.values.max_visit_ms == UINT16_MAX);
    fg_scan_observe(&t, FG_WMI_SCAN_STARTED, 0);
    fg_scan_observe(&t, FG_WMI_SCAN_FOREIGN_CHANNEL, 10);
    fg_scan_observe(&t, FG_WMI_SCAN_PREEMPTED, 27);
    fg_scan_observe(&t, FG_WMI_SCAN_COMPLETED, 30);
    assert(t.sample.word == 0);
    return 0;
}
