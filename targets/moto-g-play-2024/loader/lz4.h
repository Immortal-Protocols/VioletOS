/* Minimal bounds-checked LZ4 raw block and FGZ4 chunked stream decoder. */
#pragma once

#include <stddef.h>
#include <stdint.h>

#define FG_LZ4_MAGIC 0x345a4746u /* "FGZ4" little-endian */
#define FG_LZ4_MAX_ORIG (128u * 1024u * 1024u)

/**
 * Decompress one raw LZ4 block of `src_len` bytes into `dst[0..dst_cap-1]`.
 * Writes decoded length to `*out_len` on success. Returns 0 or negative error.
 */
int fg_lz4_decompress_block(const uint8_t *src, size_t src_len,
                            uint8_t *dst, size_t dst_cap, size_t *out_len);

/**
 * Validate and return original uncompressed byte size of an FGZ4 blob, or 0
 * if invalid. Header: magic("FGZ4"), u32 orig_size, u32 chunk_size, u32 flags.
 */
uint32_t fg_lz4_stream_size(const uint8_t *src, size_t src_len);

/**
 * Decompress an FGZ4 chunked stream of `src_len` bytes into `dst[0..dst_cap-1]`.
 * Writes exact decoded byte count to `*out_len`. Returns 0 or negative error.
 */
int fg_lz4_decompress_stream(const uint8_t *src, size_t src_len,
                             uint8_t *dst, size_t dst_cap, size_t *out_len);
