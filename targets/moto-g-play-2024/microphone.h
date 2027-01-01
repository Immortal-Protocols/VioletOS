/* Fogona. Audio requests a source and a generation in one control word.
 * Only Radio touches the codec. See audio.rs and the board's wired jack notes. */
#define FG_HEADSET_MIC (1u << 31)

static int mic_bias(unsigned reg)
{
    /* Apply the WCD937x MICB2 setup before powering the jack for either
     * contact detection or capture. Leave the onboard mic's bias alone. */
    if (reg == 0x3023 && (!wcd_update(0x306e, 0xff, 0xfa) ||
                          !wcd_update(0x306f, 0x38, 0))) return 0;
    /* Both analog mics use 2.8 V in bengal-fogona-audio-overlay.dtsi. */
    return wcd_update(0x3409, 0xf0, 0xf0) && wcd_update(0x3408, 0x10, 0x10) &&
        wcd_update(0x306c, 1, 1) && wcd_update(0x306f, 1, 1) &&
        wcd_update(0x3072, 1, 1) && wcd_update(reg, 0xff, 0x64);
}

/* A three-pole plug also trips the mechanical switch. Measure IN2P with
 * the WCD937x accessory ADC, without starting capture or changing playback.
 * Preserve the phone microphone's clocks if it is already recording.
 * Return -1 on an inconclusive read, 0 for headphones or 1 for a mic. */
static int headset_probe(void)
{
    unsigned digital, analog, bias, control, mux, elect;
    if (!wcd_read(0x3409, &digital) || !wcd_read(0x3408, &analog) ||
        !wcd_read(0x3023, &bias) || !wcd_read(0x3120, &control) ||
        !wcd_read(0x3121, &mux) || !wcd_read(0x3015, &elect)) return -1;

    unsigned status, adc;
    int mic = -1;
    if (mic_bias(0x3023) && wcd_update(0x3120, 0x1c, 0) &&
        wcd_update(0x3015, 0x86, 0) && wcd_update(0x3121, 0x70, 0x10)) {
        codec_wait_us(2000);
        if (wcd_update(0x3015, 0x80, 0x80) && wcd_update(0x3120, 8, 8)) {
            for (unsigned retry = 0; retry < 6; ++retry) {
                codec_wait_us(600);
                if (!wcd_read(0x3125, &status) || (status & 0x80)) break;
                if (!(status & 0x40)) continue;
                /* Vendor thresholds 75..1700 mV at 12.5 mV per count.
                 * Both the step and thresholds scale with MICBIAS2. */
                if (wcd_read(0x3126, &adc)) mic = adc >= 6 && adc <= 136;
                break;
            }
        }
    }
    int ok = wcd_update(0x3120, 0x1c, control);
    ok &= wcd_update(0x3015, 0x86, elect);
    ok &= wcd_update(0x3121, 0x70, mux);
    ok &= wcd_update(0x3023, 0xff, bias);
    ok &= wcd_update(0x3408, 0x10, analog);
    ok &= wcd_update(0x3409, 0xf0, digital);
    return ok ? mic : -1;
}

/* Latch the result until removal. Inline buttons can short a headset mic
 * to ground. They must not cause a switch to the phone mic mid-sentence. */
enum { MIC_JACK_PROBES = 2 };
struct mic_jack { unsigned sample, present, probes, wait; };
static unsigned mic_jack_poll(struct mic_jack *jack, unsigned headset_active)
{
    /* A bus error is not an unplug. Keep private audio on the jack. */
    unsigned value;
    if (!wcd_read(0x3019, &value)) return jack->sample;
    jack->sample = 0x100 | value;
    if (value & 0x10) {
        jack->wait = jack->probes = jack->present = 0;
    } else if (jack->wait) {
        --jack->wait;
    } else if (!headset_active && !jack->present && jack->probes < MIC_JACK_PROBES) {
        int mic = headset_probe();
        if (mic < 0) {
            jack->wait = 4; /* Retry in one second at the 5 Hz jack poll rate. */
        } else {
            ++jack->probes;
            jack->present = mic;
        }
    }
    return jack->sample;
}

static void tx_bits(unsigned reg, unsigned mask, unsigned val)
{
    volatile uint32_t *addr = word(0x0a620000 + reg);
    *addr = (*addr & ~mask) | (val & mask);
    fence();
}
static void mic_swr_write(unsigned dev, unsigned reg, unsigned value)
{
    unsigned id = dev == 15 ? 15 : (wcd_id = wcd_id % 14 + 1);
    *word(FG_SWR_TX + 0x300) = value << 24 | dev << 20 | id << 16 | reg;
    fence();
    codec_wait_us(250);
}
static int mic_port(unsigned enabled, unsigned headset)
{
    unsigned bank = (*word(FG_SWR_TX + 0x104c) & 1) ^ 1;
    /* The inactive bank can still hold the previous source. Disable it
     * before selecting ADC1 -> TX1 CH1 or ADC2 -> TX2 CH2 on the other lane. */
    unsigned port = headset ? 1 : 0;
    unsigned lane = headset ? 1 : 0;
    unsigned offset = headset ? 0 : 1;
    unsigned channels = enabled ? (headset ? 2 : 1) : 0;
    unsigned master = FG_SWR_TX + 0x1124 + bank * 64;
    unsigned slave = 0x120 + bank * 16;
    mic_swr_write(1, slave + (1 - port) * 256, 0);
    *word(master + (1 - port) * 256) = 0;
    master += port * 256;
    slave += port * 256;
    mic_swr_write(1, slave, enabled);
    mic_swr_write(1, slave + 2, 3);
    mic_swr_write(1, slave + 4, offset);
    mic_swr_write(1, slave + 5, 0);
    mic_swr_write(1, slave + 8, lane);
    *word(master) = channels << 24 | offset << 8 | 3;
    *word(master + 4) = lane;
    *word(master + 16) = 0xf0;
    *word(FG_SWR_TX + 0x101c + bank * 64) = enabled ? 0x5000f : 0x2f0008;
    fence();
    mic_swr_write(15, 0x60 + bank * 16, enabled ? 15 : 8);
    codec_wait_us(2000);
    return (*word(FG_SWR_TX + 0x104c) & 1) == bank;
}
static int microphone_on(unsigned headset, unsigned smic5_div4)
{
    tx_bits(0x90, 1, 1);
    tx_bits(0, 1, 1);
    tx_bits(0x42c, 0x3f, 0x0a);
    tx_bits(4, 3, 1);
    /* Bolero 2.1 needs the matching DEC0 input mode and a 2.4 MHz
     * clock for SWR_MIC5. The phone mic always uses the lower input. */
    int upper = headset && smic5_div4;
    tx_bits(0x404, 0x86, upper ? 0x80 : 0);
    if (upper) tx_bits(0xc0, 0x0e, 2 << 1); /* 9.6 MHz / 4 */
    tx_bits(0x100, 15, headset ? 6 : 1); /* DEC0: SWR_MIC5 or SWR_MIC0 */
    tx_bits(0x104, 3, 1);
    tx_bits(0x40c, 255, 0);
    tx_bits(0x400, 0x3f, 0x31);
    if (!mic_bias(headset ? 0x3023 : 0x3022) || !wcd_update(0x3408, 8, 8) ||
        (headset && !wcd_update(0x3127, 0x80, 0)) || /* ADC2 MUX: INP2 */
        !wcd_update(0x3457, 3, 2) || !wcd_update(0x300f, 64, 64) ||
        !wcd_update(0x3011, 64, 64) || !wcd_update(0x300e, 0x9f, 0x8c) ||
        !wcd_update(0x300f, 0xdf, headset ? 0x8c : 0x80) ||
        !wcd_update(0x3010, 128, 128) || !mic_port(1, headset)) return 0;
    tx_bits(0x400, 16, 0);
    return 1;
}
static void microphone_off(void)
{
    tx_bits(0x400, 0x30, 0x10);
    mic_port(0, 0);
    wcd_update(0x300e, 128, 0);
    wcd_update(0x300f, 128, 0);
    wcd_update(0x3010, 128, 0);
    wcd_update(0x3022, 0xc0, 0);
    wcd_update(0x3023, 0xc0, 0);
    wcd_update(0x3408, 0x18, 0);
    wcd_update(0x3409, 0xf0, 0);
    tx_bits(0x88, 1, 0);
}
