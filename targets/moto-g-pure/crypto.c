// hostap's hashes and AES on BearSSL, which Radio already carries for TLS:
// hostap's own would be second copies of about 14 KB.
#include "utils/includes.h"

#include "utils/common.h"
#include "crypto/aes.h"
#include "crypto/md5.h"
#include "crypto/sha1.h"
#include "crypto/sha256.h"

#include "bearssl_block.h"
#include "bearssl_hash.h"

#define VECTOR(name, bear)                                                     \
  int name(size_t count, const u8 *addr[], const size_t *len, u8 *mac) {       \
    br_##bear##_context hash;                                                  \
    br_##bear##_init(&hash);                                                   \
    for (size_t i = 0; i < count; i++)                                         \
      br_##bear##_update(&hash, addr[i], len[i]);                              \
    br_##bear##_out(&hash, mac);                                               \
    return 0;                                                                  \
  }
VECTOR(md5_vector, md5)
VECTOR(sha1_vector, sha1)
VECTOR(sha256_vector, sha256)

// One block of AES is one block of CBC with nothing chained in.
#define AES(way, cbc)                                                          \
  void *aes_##way##_init(const u8 *key, size_t len) {                          \
    br_aes_ct64_##cbc##_keys *keys;                                            \
    if (len != 16 && len != 24 && len != 32)                                   \
      return NULL;                                                             \
    keys = os_malloc(sizeof(*keys));                                           \
    if (keys)                                                                  \
      br_aes_ct64_##cbc##_init(keys, key, len);                                \
    return keys;                                                               \
  }                                                                            \
  int aes_##way(void *ctx, const u8 *from, u8 *to) {                           \
    u8 block[AES_BLOCK_SIZE], none[AES_BLOCK_SIZE] = {0};                      \
    os_memcpy(block, from, sizeof(block));                                     \
    br_aes_ct64_##cbc##_run(ctx, none, block, sizeof(block));                  \
    os_memcpy(to, block, sizeof(block));                                       \
    return 0;                                                                  \
  }                                                                            \
  void aes_##way##_deinit(void *ctx) {                                         \
    if (ctx)                                                                   \
      forced_memzero(ctx, sizeof(br_aes_ct64_##cbc##_keys));                   \
    os_free(ctx);                                                              \
  }
AES(encrypt, cbcenc)
AES(decrypt, cbcdec)
