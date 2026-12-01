/* RETUS WCD937x stereo headphone path; Radio owns the codec bus and RPM. */
extern int fg_headphone_supply(int enable);

static void rx_bits(unsigned reg, unsigned mask, unsigned val)
{
    volatile uint32_t *addr = word(0x0a600000 + reg);
    *addr = (*addr & ~mask) | (val & mask);
    fence();
}

struct wcd_step { unsigned short reg; unsigned char mask, bits; unsigned short settle_us; };
static int headphone_on(void)
{
    if (!fg_headphone_supply(1)) return 0;
    codec_wait_us(1000);
    rx_bits(0x200, 1, 1);
    rx_bits(0x208, 7, 0);
    rx_bits(0x20c, 63, 0x1c);
    rx_bits(0x21c, 15, 0);
    rx_bits(0x220, 255, 0xc0);
    for (unsigned ch = 0; ch < 2; ++ch) {
        unsigned path = 0x400 + 0x80 * ch, comp = 0x800 + 0x40 * ch;
        rx_bits(0x180 + ch * 8, 15, 5 + ch);
        rx_bits(path, 0x3f, 0x34); /* muted while paths power up */
        rx_bits(path + 0x40, 1, 1);
        rx_bits(path + 0x0c, 3, 3);
        rx_bits(path + 0x10, 3, 3);
        /* HPH_ULP lookup table. Both byte writes advance the coefficient FIFO. */
        static const unsigned short coeff[] = {0x40,0x4c,0x5a,0x6b,0x7f,0x97,
            0xb3,0xd5,0xfd,0x12d,0x166,0x1a7,0x1f8,0x257,0x2c7,0x34b,
            0x3e9,0x4a3,0x57d,0x690,0x7d1,0x949,0xb00,0xd01,0xf59};
        for (unsigned i = 0; i < sizeof(coeff)/sizeof(*coeff); ++i) {
            *word(0x0a600020 + ch * 20) = coeff[i] & 255;
            fence();
            *word(0x0a600024 + ch * 20) = coeff[i] >> 8;
            fence();
        }
        rx_bits(path + 0x34, 7, 2);
        rx_bits(comp, 3, 0);
        rx_bits(path + 4, 0x4a, 0);
        rx_bits(path + 8, 1, 0);
        rx_bits(path + 0x14, 255, 0xfa); /* -6 dB digital headroom; Audio scales volume */
    }
    static const struct wcd_step steps[] = {
        /* Digital and analog clocks, RX supply, companders */
        {0x3409, 11, 11, 0}, {0x3408, 3, 3, 0}, {0x3008, 1, 1, 0},
        {0x340d, 64, 0, 0}, {0x340e, 64, 0, 0}, {0x344e, 12, 12, 0},
        {0x30d9, 128, 0, 0}, {0x3414, 3, 0, 0},
        {0x30d3, 0x3f, 0x26, 0}, {0x30d6, 0x3f, 0x26, 0},
        /* Bring up flyback and buck before enabling the Class AB outputs. */
        {0x3008, 14, 0, 0}, {0x30a8, 0xf0, 0x70, 0},
        {0x30af, 0xe0, 0xa0, 110}, {0x3099, 2, 2, 0},
        {0x3098, 255, 0x1c, 0}, {0x30a5, 0xe0, 0xe0, 0},
        {0x3008, 64, 64, 110}, {0x30af, 0xe0, 0xe0, 510},
        {0x30c7, 255, 0xaa, 110}, {0x3008, 128, 128, 510},
        {0x3098, 255, 0x3a, 510},
        {0x30d2, 0x50, 0, 0}, /* Release both jack pull-downs before PA startup. */
        {0x3009, 12, 12, 0}, {0x3009, 0x30, 0x30, 110},
        {0x3465, 0x17, 0x13, 0}, {0x3466, 0x17, 0x13, 0},
        {0x3009, 0xc0, 0xc0, 20100}, {0x313a, 2, 2, 0}, {0x3008, 2, 2, 0}
    };
    for (unsigned i = 0; i < sizeof(steps) / sizeof(*steps); ++i) {
        const struct wcd_step *s = &steps[i];
        if (!wcd_update(s->reg, s->mask, s->bits)) return 0;
        if (s->settle_us) codec_wait_us(s->settle_us);
    }
    rx_bits(0x400, 16, 0);
    rx_bits(0x480, 16, 0);
    rx_bits(0x418, 16, 0);
    rx_bits(0x498, 16, 0);
    return 1;
}
static void headphone_off(void)
{
    rx_bits(0x400, 16, 16);
    rx_bits(0x480, 16, 16);
    wcd_update(0x3465, 7, 0);
    wcd_update(0x3466, 7, 0);
    wcd_update(0x3009, 0xc0, 0);
    codec_wait_us(20100);
    wcd_update(0x30d2, 0x50, 0x50);
    wcd_update(0x3009, 0x30, 0);
    wcd_update(0x3008, 64, 0);
    codec_wait_us(610);
    wcd_update(0x3008, 128, 0);
    codec_wait_us(510);
    wcd_update(0x3414, 3, 0);
    wcd_update(0x3008, 1, 0);
    wcd_update(0x3408, 3, 0);
    wcd_update(0x3409, 11, 0);
    rx_bits(0x400, 32, 0);
    rx_bits(0x480, 32, 0);
    fg_headphone_supply(0);
}
