/* Freestanding SHA-256 helper backed by BearSSL sha2small.c (GPR-only, no NEON). */
#pragma once

#include <stddef.h>
#include <stdint.h>
#include "bearssl_hash.h"

typedef br_sha256_context fg_sha256_ctx;

static inline void fg_sha256_init(fg_sha256_ctx *ctx)
{
    br_sha256_init(ctx);
}

static inline void fg_sha256_update(fg_sha256_ctx *ctx, const void *data, size_t len)
{
    if (len) {
        br_sha256_update(ctx, data, len);
    }
}

static inline void fg_sha256_final(const fg_sha256_ctx *ctx, uint8_t out[32])
{
    br_sha256_out(ctx, out);
}

static inline void fg_sha256_bytes(const void *data, size_t len, uint8_t out[32])
{
    fg_sha256_ctx ctx;
    fg_sha256_init(&ctx);
    fg_sha256_update(&ctx, data, len);
    fg_sha256_final(&ctx, out);
}

static inline int fg_sha256_eq(const uint8_t a[32], const uint8_t b[32])
{
    uint8_t diff = 0;
    for (unsigned i = 0; i < 32u; ++i) {
        diff |= (uint8_t)(a[i] ^ b[i]);
    }
    return diff == 0;
}
