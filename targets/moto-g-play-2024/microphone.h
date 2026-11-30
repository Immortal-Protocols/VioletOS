/* The onboard analog microphone feeds ADC1 and TX decimator 0. */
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
static int mic_port(unsigned enabled)
{
    unsigned bank = (*word(FG_SWR_TX + 0x104c) & 1) ^ 1;
    unsigned master = FG_SWR_TX + 0x1124 + bank * 64;
    unsigned slave = 0x120 + bank * 16;
    mic_swr_write(1, slave, enabled);
    mic_swr_write(1, slave + 2, 3);
    mic_swr_write(1, slave + 4, 1);
    mic_swr_write(1, slave + 5, 0);
    mic_swr_write(1, slave + 8, 0);
    *word(master) = enabled << 24 | 0x103;
    *word(master + 4) = 0;
    *word(master + 16) = 0xf0;
    *word(FG_SWR_TX + 0x101c + bank * 64) = enabled ? 0x5000f : 0x2f0008;
    fence();
    mic_swr_write(15, 0x60 + bank * 16, enabled ? 15 : 8);
    codec_wait_us(2000);
    return (*word(FG_SWR_TX + 0x104c) & 1) == bank;
}
static int microphone_on(void)
{
    tx_bits(0x90, 1, 1);
    tx_bits(0, 1, 1);
    tx_bits(0x42c, 0x3f, 0x0a);
    tx_bits(4, 3, 1);
    tx_bits(0x100, 15, 1);
    tx_bits(0x104, 3, 1);
    tx_bits(0x404, 0x86, 0);
    tx_bits(0x40c, 255, 0);
    tx_bits(0x400, 0x3f, 0x31);
    if (!wcd_update(0x3409, 0xf0, 0xf0) || !wcd_update(0x3408, 0x18, 0x18) ||
        !wcd_update(0x306c, 1, 1) || !wcd_update(0x306f, 1, 1) ||
        !wcd_update(0x3072, 1, 1) || !wcd_update(0x3022, 0xff, 0x64) ||
        !wcd_update(0x3457, 3, 2) || !wcd_update(0x300f, 64, 64) ||
        !wcd_update(0x3011, 64, 64) || !wcd_update(0x300e, 0x9f, 0x8c) ||
        !wcd_update(0x300f, 0xc0, 0x80) || !wcd_update(0x3010, 128, 128) ||
        !mic_port(1)) return 0;
    tx_bits(0x400, 16, 0);
    return 1;
}
static void microphone_off(void)
{
    tx_bits(0x400, 0x30, 0x10);
    mic_port(0);
    wcd_update(0x300e, 128, 0);
    wcd_update(0x300f, 128, 0);
    wcd_update(0x3010, 128, 0);
    wcd_update(0x3022, 0xc0, 0);
    wcd_update(0x3408, 0x18, 0);
    wcd_update(0x3409, 0xf0, 0);
    tx_bits(0x88, 1, 0);
}
