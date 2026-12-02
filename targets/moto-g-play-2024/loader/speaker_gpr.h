/* Optional RAM-boot speaker diagnostics, used by the GLINK consumer. */
extern const unsigned char speaker_parameters[], speaker_parameters_end[];

struct SpeakerTrial {
    const uint32_t *next, *end;
    uint32_t frame[1024];
    unsigned words;
};

extern uint32_t fogona_output_enable(void);
extern void fogona_output_disable(void);
extern uint32_t fogona_i2s_pins(uint32_t enable);
extern uint32_t fogona_speaker_clock(uint8_t address);
extern uint32_t fogona_pcm_map(void);
extern void fogona_cal_unmap(void);
extern void fogona_pcm_unmap(void);
/* Fold the serial voltage/current feedback by phase. A coherent component
 * at the test frequency survives averaging across 20 periods. Compare an
 * adjacent frequency in the very same samples and repeat with idle output. */
static unsigned feedback_score(void) {
    volatile unsigned *pad = word(0x0a7c9004);
    static unsigned sums[2][16][4], counts[2][16][4];
    for (unsigned k=0; k<2; ++k) for (unsigned bit=0; bit<16; ++bit)
        for (unsigned phase=0; phase<4; ++phase) sums[k][bit][phase] = counts[k][bit][phase] = 0;
    unsigned long t0 = read_counter(), ticks = read_cntfrq();
    unsigned long dt;
    while ((dt = read_counter() - t0) < ticks / 25) {
        unsigned level = *pad & 1;
        // Separate serial bit positions so opposite bit patterns cannot cancel.
        unsigned bit = (dt % 400) / 25;
        unsigned phase[2] = { (dt / (ticks / 2000)) & 3, (dt * 3000 / ticks) & 3 };
        for (unsigned k = 0; k < 2; ++k) {
            sums[k][bit][phase[k]] += level;
            ++counts[k][bit][phase[k]];
        }
    }
    unsigned result = 0;
    for (unsigned k = 0; k < 2; ++k) {
        unsigned best = 0;
        for (unsigned bit=0; bit<16; ++bit) {
            int v[4];
            for (unsigned i = 0; i < 4; ++i)
                v[i] = counts[k][bit][i] ? sums[k][bit][i]*10000/counts[k][bit][i] : 0;
            int a = v[0]-v[2], b = v[1]-v[3];
            unsigned power = (a<0?-a:a)+(b<0?-b:b);
            if (power > best) best = power;
        }
        result |= best << (16*k);
    }
    return result;
}
static int next_speaker_command(struct SpeakerTrial *trial)
{
    if (trial->next >= trial->end) return 0;
    unsigned bytes = *trial->next++;
    if (bytes < 24 || (bytes & 3) || bytes / 4 + 2 > 1024 ||
        bytes / 4 > (unsigned long)(trial->end - trial->next)) return 0;
    trial->words = bytes / 4 + 2;
    trial->frame[0] = bytes;
    trial->frame[1] = 0;
    for (unsigned i = 0; i < bytes / 4; ++i) trial->frame[2 + i] = *trial->next++;
    return 1;
}
