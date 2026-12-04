#pragma once

// A 100-TU beacon period is 102.4 ms. Keep 150 ms for ordinary discovery
// and recovery. Only a live, authorized station uses the shorter visit.
static inline unsigned fg_scan_passive_dwell_ms(int associated, int authorized)
{
    return associated && authorized ? 120u : 150u;
}

// WMI_START_SCAN command and fixed TLV, followed by the caller's channel list.
static inline unsigned fg_scan_start_fields(unsigned *words, unsigned id, unsigned requestor,
                                            unsigned channels, unsigned passive_dwell_ms)
{
    const unsigned fields[] = {
        id, requestor, 0, 1, 0x17f, 50, passive_dwell_ms, 50, 500, 0, 0, 0, 20000, 5, 0x31,
        0, channels, 1, 0, 0, 0, 0, 0, 0, 0,
    };
    words[0] = 0x3001;
    words[1] = (0x4du << 16) | sizeof(fields);
    for (unsigned i = 0; i < sizeof(fields) / sizeof(fields[0]); ++i) words[2 + i] = fields[i];
    return 2 + sizeof(fields) / sizeof(fields[0]);
}
