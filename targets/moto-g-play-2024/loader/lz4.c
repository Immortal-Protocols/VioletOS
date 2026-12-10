/* Minimal freestanding, strict-align LZ4 block and FGZ4 chunked stream decoder. */
#include "lz4.h"

static inline uint16_t lz4_le16(const uint8_t *p)
{
    return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}

static inline uint32_t lz4_le32(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static int lz4_read_ext(const uint8_t **ip, const uint8_t *iend, size_t *len)
{
    uint8_t s;
    do {
        if (*ip >= iend) return -1;
        s = *(*ip)++;
        if (*len > SIZE_MAX - (size_t)s) return -2;
        *len += (size_t)s;
    } while (s == 255u);
    return 0;
}

int fg_lz4_decompress_block(const uint8_t *src, size_t src_len,
                            uint8_t *dst, size_t dst_cap, size_t *out_len)
{
    if (!src || !dst || !out_len) return -1;
    *out_len = 0;
    const uint8_t *ip = src;
    const uint8_t *iend = src + src_len;
    size_t op = 0;

    while (ip < iend) {
        uint8_t token = *ip++;
        size_t lit_len = (size_t)(token >> 4);
        if (lit_len == 15u) {
            if (lz4_read_ext(&ip, iend, &lit_len) != 0) return -2;
        }
        if (lit_len > (size_t)(iend - ip) || lit_len > dst_cap - op) return -3;
        for (size_t i = 0; i < lit_len; ++i) {
            dst[op + i] = ip[i];
        }
        ip += lit_len;
        op += lit_len;
        if (ip >= iend) break;

        if ((size_t)(iend - ip) < 2u) return -4;
        uint16_t offset = lz4_le16(ip);
        ip += 2;
        if (offset == 0u || (size_t)offset > op) return -5;

        size_t match_len = (size_t)(token & 15u);
        if (match_len == 15u) {
            if (lz4_read_ext(&ip, iend, &match_len) != 0) return -6;
        }
        if (match_len > SIZE_MAX - 4u) return -7;
        match_len += 4u;
        if (match_len > dst_cap - op) return -8;

        size_t ref = op - (size_t)offset;
        /* Byte-by-byte copy handles overlapping matches (offset < match_len). */
        for (size_t i = 0; i < match_len; ++i) {
            dst[op + i] = dst[ref + i];
        }
        op += match_len;
    }

    *out_len = op;
    return 0;
}

uint32_t fg_lz4_stream_size(const uint8_t *src, size_t src_len)
{
    if (!src || src_len < 16u) return 0u;
    if (lz4_le32(src) != FG_LZ4_MAGIC) return 0u;
    uint32_t orig = lz4_le32(src + 4u);
    uint32_t chunk = lz4_le32(src + 8u);
    uint32_t flags = lz4_le32(src + 12u);
    if (orig == 0u || orig > FG_LZ4_MAX_ORIG || chunk == 0u || chunk > 0x400000u || flags != 0u) {
        return 0u;
    }
    return orig;
}

int fg_lz4_decompress_stream(const uint8_t *src, size_t src_len,
                             uint8_t *dst, size_t dst_cap, size_t *out_len)
{
    if (!src || !dst || !out_len) return -1;
    *out_len = 0;
    uint32_t orig = fg_lz4_stream_size(src, src_len);
    if (orig == 0u || (size_t)orig > dst_cap) return -2;

    uint32_t chunk_sz = lz4_le32(src + 8u);
    size_t pos = 16u;
    size_t out = 0u;

    while (out < (size_t)orig) {
        if (pos + 4u > src_len) return -3;
        uint32_t csz = lz4_le32(src + pos);
        pos += 4u;
        uint32_t rem = orig - (uint32_t)out;
        uint32_t raw_len = rem < chunk_sz ? rem : chunk_sz;
        if (csz == 0u || csz > raw_len || csz > src_len - pos) return -4;

        if (csz == raw_len) {
            for (uint32_t i = 0; i < raw_len; ++i) {
                dst[out + i] = src[pos + i];
            }
        } else {
            size_t decoded = 0;
            if (fg_lz4_decompress_block(src + pos, csz, dst + out, raw_len, &decoded) != 0 ||
                decoded != (size_t)raw_len) {
                return -5;
            }
        }
        pos += csz;
        out += raw_len;
    }

    if (pos != src_len) return -6;
    *out_len = out;
    return 0;
}
