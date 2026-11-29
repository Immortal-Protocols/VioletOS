/* The Khaje PAS bootstrap runs before seL4 with the MMU and caches off.
 * Motorola's signed image is authenticated by secure firmware. The loader
 * copies firmware into the stock modem reservation and private metadata RAM.
 */
#include <stdint.h>

#define MODEM_BASE 0x4ab00000ul
#define MODEM_END 0x51400000ul
#define METADATA_PA 0xc5a00000ul
#define METADATA_SIZE 9100u
#define MODEM_PERIPHERAL 4u

/* Qualcomm SiP calls using the 64-bit SMCCC convention. */
enum {
    SCM_INFO_FAST = 0xc2000601u,
    SCM_PAS_INIT_IMAGE = 0x42000201u,
    SCM_PAS_MEM_SETUP = 0x42000202u,
    SCM_PAS_AUTH_AND_RESET = 0x42000205u,
};

void fogona_modem_glink(void (*log_value)(const char *, unsigned long));

static uint32_t u32(const unsigned char *p)
{
    return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
}

static void copy_to(unsigned long physical, const unsigned char *data, unsigned len)
{
    volatile unsigned char *target = (volatile unsigned char *)physical;
    for (unsigned i = 0; i < len; ++i) target[i] = data[i];
}

static uint64_t scm(unsigned id, unsigned args, uint64_t a, uint64_t b, uint64_t c,
                    uint64_t *result)
{
    register uint64_t x0 __asm__("x0") = id;
    register uint64_t x1 __asm__("x1") = args;
    register uint64_t x2 __asm__("x2") = a;
    register uint64_t x3 __asm__("x3") = b;
    register uint64_t x4 __asm__("x4") = c;
    register uint64_t x5 __asm__("x5") = 0;
    register uint64_t x6 __asm__("x6") = 0;
    register uint64_t x7 __asm__("x7") = 0;

    /* A return of 1 requests continuation with Qualcomm's cookie in x6. */
    for (unsigned i = 0; i < 32; ++i) {
        x1 = args;
        x2 = a;
        x3 = b;
        x4 = c;
        x5 = x7 = 0;
        __asm__ volatile("dsb sy; smc #0"
                         : "+r"(x0), "+r"(x1), "+r"(x2), "+r"(x3), "+r"(x4), "+r"(x5), "+r"(x6), "+r"(x7)
                         : : "memory", "cc");
        if (x0 != 1) break;
    }
    *result = x1;
    return x0;
}

void fogona_modem_boot(const unsigned char *image, unsigned long size,
                       void (*log_value)(const char *, unsigned long))
{
    if (size == 0) return;
    if (size < 16 || u32(image) != 0x5353504du) {
        log_value("modem: invalid bundle ", size);
        return;
    }
    unsigned count = u32(image + 4), metadata = u32(image + 8);
    if (count == 0 || count > 32 || metadata != 16 + 16 * count
        || size < metadata + METADATA_SIZE || u32(image + 12) != METADATA_SIZE) {
        log_value("modem: invalid header ", count);
        return;
    }
    unsigned long end = MODEM_BASE;
    unsigned long offset = metadata + METADATA_SIZE;
    for (unsigned i = 0; i < count; ++i) {
        const unsigned char *record = image + 16 + 16 * i;
        unsigned pa = u32(record), memory = u32(record + 4), len = u32(record + 12);
        if (pa < end || pa >= MODEM_END || memory == 0 || memory > MODEM_END - pa
            || len > memory || u32(record + 8) != offset || len > size - offset) {
            log_value("modem: invalid segment ", i);
            return;
        }
        if (i == 0 && pa != MODEM_BASE) {
            log_value("modem: invalid first address ", pa);
            return;
        }
        end = (unsigned long)pa + memory;
        offset += len;
    }
    if (offset != size) {
        log_value("modem: invalid payload size ", size);
        return;
    }

    uint64_t result;
    log_value("modem: querying PAS ", MODEM_PERIPHERAL);
    uint64_t error = scm(SCM_INFO_FAST, 1, 0x02000201u, 0, 0, &result);
    if (error || result != 1) {
        log_value("modem: PAS unavailable ", error ? error : result);
        return;
    }
    copy_to(METADATA_PA, image + metadata, METADATA_SIZE);
    log_value("modem: init image ", METADATA_PA);
    // SCM arginfo 0x82 means two arguments, a scalar and a read/write buffer.
    error = scm(SCM_PAS_INIT_IMAGE, 0x82, MODEM_PERIPHERAL, METADATA_PA, 0, &result);
    if (error || result) {
        log_value("modem: init failed ", error ? error : result);
        return;
    }
    unsigned long span = (end - MODEM_BASE + 4095u) & ~4095ul;
    log_value("modem: memory setup ", span);
    error = scm(SCM_PAS_MEM_SETUP, 3, MODEM_PERIPHERAL, MODEM_BASE, span, &result);
    if (error || result) {
        log_value("modem: memory setup failed ", error ? error : result);
        return;
    }
    for (unsigned i = 0; i < count; ++i) {
        const unsigned char *record = image + 16 + 16 * i;
        unsigned pa = u32(record), memory = u32(record + 4), len = u32(record + 12);
        copy_to(pa, image + u32(record + 8), len);
        volatile unsigned char *tail = (volatile unsigned char *)(unsigned long)(pa + len);
        for (unsigned j = len; j < memory; ++j) *tail++ = 0;
    }
    log_value("modem: authenticating ", count);
    error = scm(SCM_PAS_AUTH_AND_RESET, 1, MODEM_PERIPHERAL, 0, 0, &result);
    if (error || result) log_value("modem: authentication failed ", error ? error : result);
    else {
        log_value("modem: PAS accepted the image ", MODEM_PERIPHERAL);
        fogona_modem_glink(log_value);
    }
}
