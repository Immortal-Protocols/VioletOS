// hostap's hashes on BearSSL, which Radio already carries for TLS: hostap's own
// SHA-1, MD5 and SHA-256 would be second copies of about 9 KB.
#include "utils/includes.h"

#include "utils/common.h"
#include "crypto/md5.h"
#include "crypto/sha1.h"
#include "crypto/sha256.h"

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
