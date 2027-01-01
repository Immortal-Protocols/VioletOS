/* WCD937x analog register transactions use logical device 1 on TX SoundWire. */
#pragma once
#define FG_SWR_TX 0x0a740000u
#define FG_CODEC_SMIC5_DIV4 (1u << 2) /* codec_ready: Bolero 2.1 headset clock */
static unsigned wcd_id;
static int wcd_read(unsigned reg, unsigned *value)
{
    unsigned id = wcd_id = wcd_id % 14 + 1;
    *word(FG_SWR_TX + 0x304) = (1u << 24) | (1u << 20) | (id << 16) | reg;
    fence();
    unsigned long until = read_counter() + read_cntfrq() / 500;
    do {
        if (*word(FG_SWR_TX + 0x30c) & 0x1f0000) {
            unsigned data = *word(FG_SWR_TX + 0x318);
            if (((data >> 8) & 15) == id) { *value = data & 255; return 1; }
        }
    } while (read_counter() < until);
    return 0;
}
static int wcd_update(unsigned reg, unsigned mask, unsigned bits)
{
    unsigned old, check;
    if (!wcd_read(reg, &old)) return 0;
    unsigned value = (old & ~mask) | (bits & mask);
    if (old == value) return 1;
    unsigned id = wcd_id = wcd_id % 14 + 1;
    *word(FG_SWR_TX + 0x300) = (value << 24) | (1u << 20) | (id << 16) | reg;
    fence();
    codec_wait_us(250);
    return wcd_read(reg, &check) && (check & mask) == (value & mask);
}
