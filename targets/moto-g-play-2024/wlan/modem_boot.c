/* The Khaje PAS bootstrap runs before seL4 with the MMU and caches off.
 * Motorola's signed image is authenticated by secure firmware. The loader
 * copies firmware into the stock modem reservation and private metadata RAM.
 */
#include <stdint.h>
#include "memory.h"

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


void live_usb_poll(void);

static void copy_to(unsigned long physical, const unsigned char *data, unsigned len)
{
    unsigned i = 0;
    if (!((physical | (unsigned long)data) & 3)) {
        const void *source = __builtin_assume_aligned(data, 4);
        volatile uint32_t *target = (volatile uint32_t *)physical;
        for (; len - i >= 4; i += 4) {
            uint32_t word;
            __builtin_memcpy(&word, (const unsigned char *)source + i, sizeof(word));
            target[i / 4] = word;
            if (!(i & 65535u)) live_usb_poll();
        }
    }
    volatile unsigned char *target = (volatile unsigned char *)physical;
    for (; i < len; ++i) {
        target[i] = data[i];
        if (!(i & 65535u)) live_usb_poll();
    }
}

static void zero_to(unsigned long physical, unsigned bytes)
{
    while (bytes && (physical & 7)) {
        *(volatile unsigned char *)physical++ = 0;
        --bytes;
    }
    for (unsigned i = 0; bytes >= 8; bytes -= 8, physical += 8, i += 8) {
        *(volatile uint64_t *)physical = 0;
        if (!(i & 65535u)) live_usb_poll();
    }
    while (bytes--) *(volatile unsigned char *)physical++ = 0;
}

static uint64_t scm(unsigned id, unsigned args, uint64_t a, uint64_t b, uint64_t c, uint64_t d,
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
        x5 = d; x7 = 0;
        __asm__ volatile("dsb sy; smc #0"
                         : "+r"(x0), "+r"(x1), "+r"(x2), "+r"(x3), "+r"(x4), "+r"(x5), "+r"(x6), "+r"(x7)
                         : : "memory", "cc");
        if (x0 != 1) break;
    }
    *result = x1;
    return x0;
}


/* A dedicated 2 MiB AP/modem data window with a guard page at each end.
 * Only AP and the MSS MSA domain receive read/write access. */
static int rfs_memory_probe(void (*log_value)(const char *, unsigned long))
{
    uint64_t *cell = (uint64_t *)0xc5a03000ul;
    volatile uint64_t *params = cell;
    for (unsigned i = 0; i < 64; ++i) params[i] = 0;
    params[0] = 0xc5c01000ul;
    params[1] = 0x200000ul;
    params[8] = 3; /* sole current owner: application processor */
    params[16] = (6ul << 32) | 3;    /* AP read/write */
    params[19] = (6ul << 32) | 15;   /* modem read/write */
    params[22] = (6ul << 32) | 0x2b; /* stock NAV VM */
    params[32] = 4;                  /* source VMID array size */
    params[33] = (unsigned long)(cell + 16);
    params[34] = 72;                 /* destination VMID array size */
    params[35] = 0;
    log_value("modem: requesting RMTFS memory with stock NAV permissions ", params[0]);
    uint64_t value;
    uint64_t status = scm(0x42000c16, 0x1117, (unsigned long)cell, 16,
                          (unsigned long)(cell + 8), (unsigned long)(cell + 32), &value);
    log_value("modem: RMTFS assignment status ", status);
    log_value("modem: RMTFS assignment result ", value);
    return !status && !value;
}
#ifndef FOGONA_WLAN_LOADER
int wlfw_map_region(unsigned base, unsigned size, unsigned secure,
                    void (*log_value)(const char *, unsigned long))
{
    volatile uint64_t *params = (volatile uint64_t *)0xc5a03000ul;
    for (unsigned i = 0; i < 64; ++i) params[i] = 0;
    params[0] = base;
    params[1] = size;
    params[8] = 3;
    params[16] = (6ul << 32) | 15;
    params[19] = (6ul << 32) | 24;
    params[22] = (6ul << 32) | 25;
    params[32] = 4;
    params[33] = (unsigned long)(params + 16);
    params[34] = secure ? 48 : 72;
    uint64_t result;
    uint64_t status = scm(0x42000c16, 0x1117, (unsigned long)params, 16,
                          (unsigned long)(params + 8), (unsigned long)(params + 32), &result);
    log_value("modem: WLAN MSA assignment status ", status);
    log_value("modem: WLAN MSA assignment result ", result);
    return !status && !result;
}
int wlan_ce_grant(void (*log_value)(const char *, unsigned long))
{
    volatile uint64_t *params=(volatile uint64_t *)0xc5a03000ul;
    for (unsigned i=0; i<64; ++i) params[i]=0;
    params[0]=0xc6600000ul;
    params[1]=0x200000ul;
    params[8]=3;
    params[16]=(6ul<<32)|3;
    params[19]=(6ul<<32)|25;
    params[24]=4;
    params[25]=(unsigned long)(params+16);
    params[26]=48;
    uint64_t result;
    uint64_t ret=scm(0x42000c16,0x1117,(unsigned long)params,16,
                      (unsigned long)(params+8),(unsigned long)(params+24),&result);
    log_value("wlan DMA: assignment status ",ret);
    log_value("wlan DMA: assignment result ",result);
    return !ret && !result;
}
extern __attribute__((visibility("hidden"))) unsigned memshare_enabled;
#endif

static int memshare_memory_probe(void (*log_value)(const char *, unsigned long))
{
    const unsigned long base = 0xc6000000ul;
    const unsigned long span = 0x500000ul;
    volatile uint64_t *params = (volatile uint64_t *)0xc5a03000ul;
    /* Give the stock modem client a clean 5 MiB region. It becomes inaccessible
       to the AP after assignment, so do not touch it again this boot. */
    zero_to(base, span);
    for (unsigned i = 0; i < 64; ++i) params[i] = 0;
    params[0] = base;
    params[1] = span;
    params[8] = 3;
    params[16] = (6ul << 32) | 15;
    params[24] = 4;
    params[25] = (unsigned long)(params + 16);
    params[26] = 24;
    uint64_t result;
    uint64_t status = scm(0x42000c16, 0x1117, (unsigned long)params, 16,
                          (unsigned long)(params + 8), (unsigned long)(params + 24), &result);
    log_value("modem: MEMSHARE assignment status ", status);
    log_value("modem: MEMSHARE assignment result ", result);
    return !status && !result;
}

int fogona_modem_pas_prepare(const unsigned char *mdt, unsigned mdt_size,
                             unsigned long base, unsigned long span,
                             void (*log_value)(const char *, unsigned long))
{
    if (!mdt || mdt_size != METADATA_SIZE || base != MODEM_BASE ||
        span == 0ul || span > MODEM_END - MODEM_BASE)
        return -1;
    uint64_t result;
    log_value("modem: querying PAS ", MODEM_PERIPHERAL);
    uint64_t error = scm(SCM_INFO_FAST, 1, 0x02000201u, 0, 0, 0, &result);
    if (error || result != 1) {
        log_value("modem: PAS unavailable ", error ? error : result);
        return -2;
    }
    copy_to(METADATA_PA, mdt, METADATA_SIZE);
    log_value("modem: init image ", METADATA_PA);
    // SCM arginfo 0x82 means two arguments, a scalar and a read/write buffer.
    error = scm(SCM_PAS_INIT_IMAGE, 0x82, MODEM_PERIPHERAL, METADATA_PA, 0, 0, &result);
    if (error || result) {
        log_value("modem: init failed ", error ? error : result);
        return -3;
    }
    log_value("modem: memory setup ", span);
    error = scm(SCM_PAS_MEM_SETUP, 3, MODEM_PERIPHERAL, MODEM_BASE, span, 0, &result);
    if (error || result) {
        log_value("modem: memory setup failed ", error ? error : result);
        return -4;
    }
    return 0;
}

void fogona_modem_pas_finish(unsigned count, void (*log_value)(const char *, unsigned long))
{
#ifdef FOGONA_WLAN_LOADER
    (void)count;
    /* Start the remote only once seL4 has initialized the interrupt
       controller and the supervisor has wired its Radio and timer. */
    if (rfs_memory_probe(log_value) && memshare_memory_probe(log_value)) {
        volatile struct FgWlanHandoff *handoff = (void *)(uintptr_t)FG_WLAN_HANDOFF;
        __asm__ volatile("dsb sy" ::: "memory");
        handoff->ready = FG_WLAN_PREPARED;
    }
#else
    uint64_t result;
    log_value("modem: authenticating ", count);
    uint64_t error = scm(SCM_PAS_AUTH_AND_RESET, 1, MODEM_PERIPHERAL, 0, 0, 0, &result);
    if (error || result) log_value("modem: authentication failed ", error ? error : result);
    else {
        log_value("modem: PAS accepted the image ", MODEM_PERIPHERAL);
        extern __attribute__((visibility("hidden"))) unsigned rfs_enabled;
        extern int rfs_prepare(void (*log_value)(const char *, unsigned long));
        rfs_enabled = rfs_memory_probe(log_value) && rfs_prepare(log_value);
        memshare_enabled = rfs_enabled && memshare_memory_probe(log_value);
        fogona_modem_glink(log_value);
    }
#endif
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

    unsigned long span = (end - MODEM_BASE + 4095u) & ~4095ul;
    if (fogona_modem_pas_prepare(image + metadata, METADATA_SIZE, MODEM_BASE, span, log_value) != 0)
        return;
    for (unsigned i = 0; i < count; ++i) {
        const unsigned char *record = image + 16 + 16 * i;
        unsigned pa = u32(record), memory = u32(record + 4), len = u32(record + 12);
        copy_to(pa, image + u32(record + 8), len);
        zero_to((unsigned long)pa + len, memory - len);
    }
    fogona_modem_pas_finish(count, log_value);
}
