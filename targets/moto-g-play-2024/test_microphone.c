/* Run the Fogona microphone driver with an in-memory codec and SoundWire bus. */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>

#define FG_SWR_TX 0x0a740000u
static uint32_t swr[0x1300 / 4], tx[0x500 / 4];
static unsigned char wcd[0x3500], slave[0x300];
static unsigned wcd_id, fail_reg;

static volatile uint32_t *word(unsigned address)
{
    if (address >= FG_SWR_TX) {
        assert(address < FG_SWR_TX + sizeof swr);
        return &swr[(address - FG_SWR_TX) / 4];
    }
    assert(address >= 0x0a620000 && address < 0x0a620000 + sizeof tx);
    return &tx[(address - 0x0a620000) / 4];
}

static void fence(void)
{
    uint32_t command = swr[0x300 / 4];
    if (!command) return;
    swr[0x300 / 4] = 0;
    unsigned reg = command & 0xffff;
    if (((command >> 20) & 15) == 15) {
        assert(reg == 0x60 || reg == 0x70);
        swr[0x104c / 4] = (reg - 0x60) / 16;
    } else {
        assert(reg < sizeof slave);
        slave[reg] = command >> 24;
    }
}

static int wcd_read(unsigned reg, unsigned *value)
{
    assert(reg < sizeof wcd);
    if (reg == fail_reg) return 0;
    if (reg == 0x3126) {
        assert(wcd[0x306e] == 0xfa && wcd[0x306f] == 0x81);
        assert(wcd[0x3023] == 0x64 && (wcd[0x3015] & 0x80));
        assert((wcd[0x3121] & 0x70) == 0x10 && (wcd[0x3120] & 0x18) == 8);
    }
    *value = wcd[reg];
    return 1;
}

static int wcd_update(unsigned reg, unsigned mask, unsigned bits)
{
    unsigned old;
    if (!wcd_read(reg, &old)) return 0;
    wcd[reg] = (old & ~mask) | (bits & mask);
    return 1;
}

static void codec_wait_us(unsigned us) { (void)us; }
#include "microphone.h"

int main(void)
{
    /* Simultaneous playback and phone capture. Checking an insertion may
     * borrow the codec clocks, but must leave both streams running. */
    wcd[0x3408] = 3;
    wcd[0x3409] = 11;
    wcd[0x3015] = 9;
    wcd[0x3120] = 0x82;
    wcd[0x3121] = 5;
    wcd[0x306e] = 0x1a;
    wcd[0x306f] = 0x98; /* Reset value 0x18 with an unrelated bit set. */
    assert(microphone_on(0, 1));
    assert(!(tx[0x404 / 4] & 0x80) && !tx[0xc0 / 4]);
    assert(tx[0x100 / 4] == 1 && slave[0x130] == 1 && !slave[0x230]);
    assert(swr[0x1164 / 4] == 0x01000103 && wcd[0x3022] == 0x64);
    wcd[0x3125] = 0x40;
    for (unsigned raw = 0; raw < 256; ++raw) {
        wcd[0x3126] = raw;
        unsigned mv = raw * 125 * 2800 / 18000;
        assert(headset_probe() == (mv >= 75 * 2800 / 1800 && mv <= 1700 * 2800 / 1800));
    }
    wcd[0x3126] = 64;
    wcd[0x3125] = 0xc0;
    assert(headset_probe() < 0); /* timeout, even with a stale result */
    wcd[0x3125] = 0x40;
    fail_reg = 0x3126;
    assert(headset_probe() < 0);
    fail_reg = 0;
    assert(wcd[0x3023] == 0 && wcd[0x3022] == 0x64);
    assert(wcd[0x3015] == 9 && wcd[0x3120] == 0x82 && wcd[0x3121] == 5);
    assert(wcd[0x3408] == 0x1b && wcd[0x3409] == 0xfb);
    microphone_off();

    struct mic_jack jack = {0};
    /* Transient ADC failures must not consume either valid measurement. */
    wcd[0x3125] = 0x80;
    for (unsigned i = 0; i < 10; ++i) assert(mic_jack_poll(&jack, 0) == 0x100);
    assert(!jack.present && !jack.probes && !jack.wait);
    wcd[0x3125] = 0x40;
    wcd[0x3126] = 0;
    mic_jack_poll(&jack, 0);
    assert(!jack.present);
    wcd[0x3126] = 64;
    mic_jack_poll(&jack, 0);
    assert(jack.present && !wcd[0x3023]);
    wcd[0x3127] = 0x80;
    /* Bolero 2.1 needs the upper SMIC bank and a /4 clock for SWR_MIC5. */
    tx[0x404 / 4] = 0x16;
    tx[0xc0 / 4] = 0x81;
    assert(microphone_on(FG_HEADSET_MIC, 1));
    assert(tx[0x404 / 4] == 0x90 && tx[0xc0 / 4] == 0x85);
    assert(wcd[0x306e] == 0xfa && wcd[0x306f] == 0x81);
    assert(tx[0x100 / 4] == 6 && !slave[0x130] && slave[0x230] == 1);
    assert(!swr[0x1164 / 4] && swr[0x1264 / 4] == 0x02000003);
    assert(slave[0x238] == 1 && swr[0x1268 / 4] == 1);
    assert(!(wcd[0x3127] & 0x80) && wcd[0x3023] == 0x64 && !(wcd[0x3022] & 0xc0));
    wcd[0x3126] = 0; /* inline button */
    mic_jack_poll(&jack, 1);
    assert(jack.present && wcd[0x3023] == 0x64);
    fail_reg = 0x3019;
    assert(mic_jack_poll(&jack, 1) == 0x100 && jack.present);
    fail_reg = 0;
    wcd[0x3019] = 0x10;
    assert(mic_jack_poll(&jack, 1) == 0x110);
    assert(!jack.present);
    microphone_off();
    assert(!(wcd[0x3023] & 0xc0) && wcd[0x3408] == 3 && wcd[0x3409] == 11);
    fail_reg = 0x3127; /* ADC2 MUX readback failed after MICBIAS2 came up */
    assert(!microphone_on(FG_HEADSET_MIC, 1));
    microphone_off();
    fail_reg = 0;
    assert(!(wcd[0x3023] & 0xc0));
    assert(microphone_on(0, 1) && tx[0x100 / 4] == 1 && !slave[0x230]);
    assert(tx[0x404 / 4] == 0x10);
    microphone_off();
    /* Bolero 2.2 selects the same input without the 2.1 clock override. */
    tx[0xc0 / 4] = 0;
    assert(microphone_on(FG_HEADSET_MIC, 0));
    assert(tx[0x100 / 4] == 6 && tx[0x404 / 4] == 0x10 && !tx[0xc0 / 4]);
    microphone_off();
    puts("Fogona wired microphone: ok");
}
