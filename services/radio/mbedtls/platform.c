/* What Mbed TLS needs of a platform, in Radio (services/radio/build_mbedtls.py):
 * no C library, no files, no threads. Entropy comes from the board
 * (violet_tls_entropy), the clock from radio_unix_time, memory from the
 * session's arena (mbedtls_memory_buffer_alloc_init, tls.c and
 * targets/moto-g-pure/eap_tls_mbedtls.c). Formatting is only what Mbed TLS
 * writes for itself: %s, %c, %d, %u, %x, %X with a width and zero padding,
 * and the l, ll and z lengths. */
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "mbedtls/platform.h"
#include "mbedtls/platform_time.h"
#include "mbedtls/platform_util.h"

#include "mbedtls/memory_buffer_alloc.h"
#include "psa/crypto.h"
extern unsigned radio_unix_time(void);
extern int radio_entropy(unsigned char seed[32]);

// The board's entropy for the random generator Mbed TLS keeps
// (services/radio/mbedtls/platform.c): Radio's own source, 32 bytes a time.
// The Moto G Play, which has one seed and no source after it, has its own
// (targets/moto-g-play-2024/wlan/radio_platform.c).
__attribute__((weak)) int violet_tls_entropy(unsigned char *out, size_t length) {
  unsigned char seed[32];
  while (length) {
    if (!radio_entropy(seed)) return -1;
    size_t n = length < sizeof seed ? length : sizeof seed;
    memcpy(out, seed, n);
    out += n;
    length -= n;
  }
  mbedtls_platform_zeroize(seed, sizeof seed);
  return 0;
}

/* Everything Mbed TLS allocates, for the whole boot: the PSA core's own
 * state, which it keeps from psa_crypto_init on, and each session's (records,
 * certificates, keys), which the session frees when it ends (tls.c,
 * targets/moto-g-pure/eap_tls_mbedtls.c eap_tls_close). */
enum { ARENA = 64 * 1024 };
static unsigned char arena[ARENA] __attribute__((aligned(16)));

/* Once a boot: the allocator, then the PSA core, its random generator and
 * its key slots. */
int radio_tls_init(void) {
  static int ready;
  if (!ready) {
    static int arena_ready;
    if (!arena_ready) mbedtls_memory_buffer_alloc_init(arena, sizeof arena), arena_ready = 1;
    ready = psa_crypto_init() == PSA_SUCCESS;
  }
  return ready;
}


/* The string functions Mbed TLS calls that Radio has no other copy of; weak,
 * so a board's own win. Not in a host build, which has its C library's. */
#if !__STDC_HOSTED__
__attribute__((weak)) int strcmp(const char *a, const char *b)
{
    while (*a && *a == *b) a++, b++;
    return (unsigned char)*a - (unsigned char)*b;
}

__attribute__((weak)) int strncmp(const char *a, const char *b, size_t n)
{
    for (; n; n--, a++, b++) {
        if (*a != *b) return (unsigned char)*a - (unsigned char)*b;
        if (!*a) return 0;
    }
    return 0;
}

__attribute__((weak)) char *strchr(const char *s, int c)
{
    for (;; s++) {
        if (*s == (char)c) return (char *)s;
        if (!*s) return NULL;
    }
}

__attribute__((weak)) char *strstr(const char *h, const char *n)
{
    size_t k = strlen(n);
    for (; *h; h++)
        if (!strncmp(h, n, k)) return (char *)h;
    return k ? NULL : (char *)h;
}

__attribute__((weak)) char *strncpy(char *d, const char *s, size_t n)
{
    size_t i = 0;
    for (; i < n && s[i]; i++) d[i] = s[i];
    for (; i < n; i++) d[i] = 0;
    return d;
}

#endif

struct out {
    char *at;
    size_t left, total;
};

static void put(struct out *o, char c)
{
    if (o->left > 1) {
        *o->at++ = c;
        o->left--;
    }
    o->total++;
}

int violet_mbedtls_vsnprintf(char *buf, size_t size, const char *f, va_list ap)
{
    struct out o = {buf, size, 0};
    for (; *f; f++) {
        if (*f != '%') {
            put(&o, *f);
            continue;
        }
        f++;
        char pad = ' ';
        unsigned width = 0;
        if (*f == '0') pad = '0', f++;
        while (*f >= '0' && *f <= '9') width = width * 10 + (unsigned)(*f++ - '0');
        int lng = 0;
        while (*f == 'l' || *f == 'z') lng = *f == 'z' ? 2 : lng + 1, f++;
        if (*f == 's') {
            const char *s = va_arg(ap, const char *);
            for (s = s ? s : "(null)"; *s; s++) put(&o, *s);
            continue;
        }
        if (*f == 'c') {
            put(&o, (char)va_arg(ap, int));
            continue;
        }
        if (*f == '%') {
            put(&o, '%');
            continue;
        }
        unsigned long long v;
        int negative = 0;
        if (*f == 'd' || *f == 'i') {
            long long s = lng >= 2 ? va_arg(ap, long long) : lng ? va_arg(ap, long) : va_arg(ap, int);
            negative = s < 0;
            v = negative ? 0ull - (unsigned long long)s : (unsigned long long)s;
        } else {
            v = lng >= 2 ? va_arg(ap, unsigned long long) : lng ? va_arg(ap, unsigned long) : va_arg(ap, unsigned);
        }
        unsigned base = (*f == 'x' || *f == 'X') ? 16 : 10;
        const char *digits = *f == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
        char tmp[24];
        unsigned n = 0;
        do tmp[n++] = digits[v % base], v /= base; while (v && n < sizeof tmp);
        if (negative) tmp[n++] = '-';
        while (n < width && n < sizeof tmp) tmp[n++] = pad;
        while (n) put(&o, tmp[--n]);
    }
    if (size) *o.at = 0;
    return (int)o.total;
}

int violet_mbedtls_snprintf(char *buf, size_t size, const char *f, ...)
{
    va_list ap;
    va_start(ap, f);
    int n = violet_mbedtls_vsnprintf(buf, size, f, ap);
    va_end(ap);
    return n;
}

/* Nothing is printed: Radio has no console for Mbed TLS. */
int violet_mbedtls_printf(const char *f, ...)
{
    (void)f;
    return 0;
}

int violet_mbedtls_fprintf(void *file, const char *f, ...)
{
    (void)file, (void)f;
    return 0;
}

void violet_mbedtls_exit(int status)
{
    (void)status;
    for (;;) __asm__ volatile("" ::: "memory");
}

void mbedtls_platform_zeroize(void *p, size_t n)
{
    volatile unsigned char *b = p;
    while (n--) *b++ = 0;
}

/* The time an 802.1X join checks certificates at, which it is given with its
 * request (targets/moto-g-pure/eap_tls_mbedtls.c); 0: Radio's own clock. */
static unsigned long long given_time;
void violet_tls_set_time(unsigned long long unix)
{
    given_time = unix;
}

long long violet_mbedtls_time(long long *t)
{
    long long now = given_time ? (long long)given_time : radio_unix_time();
    if (t) *t = now;
    return now;
}

mbedtls_ms_time_t mbedtls_ms_time(void)
{
    return (mbedtls_ms_time_t)radio_unix_time() * 1000;
}

/* The civil date of Unix time `t` (Howard Hinnant's days_from_civil, run
 * backwards), for certificates' validity dates. */
struct tm *mbedtls_platform_gmtime_r(const mbedtls_time_t *tt, struct tm *out)
{
    long long t = *tt, days = t / 86400, secs = t % 86400;
    if (secs < 0) secs += 86400, days--;
    out->tm_hour = (int)(secs / 3600);
    out->tm_min = (int)(secs / 60 % 60);
    out->tm_sec = (int)(secs % 60);
    days += 719468;
    long long era = (days >= 0 ? days : days - 146096) / 146097;
    unsigned doe = (unsigned)(days - era * 146097);
    unsigned yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    unsigned doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    unsigned mp = (5 * doy + 2) / 153;
    unsigned day = doy - (153 * mp + 2) / 5 + 1;
    unsigned month = mp < 10 ? mp + 3 : mp - 9;
    long long year = (long long)yoe + era * 400 + (month <= 2);
    out->tm_year = (int)(year - 1900);
    out->tm_mon = (int)month - 1;
    out->tm_mday = (int)day;
    out->tm_wday = out->tm_yday = out->tm_isdst = 0;
    return out;
}

int mbedtls_platform_get_entropy(psa_driver_get_entropy_flags_t flags, size_t *estimate_bits,
                                 unsigned char *output, size_t output_size)
{
    (void)flags;
    if (violet_tls_entropy(output, output_size)) return PSA_ERROR_INSUFFICIENT_ENTROPY;
    *estimate_bits = 8 * output_size;
    return 0;
}
