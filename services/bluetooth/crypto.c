// AES-128 and P-256 for the Bluetooth host's Security Manager (smp.rs,
// crypto.rs), from the pinned BearSSL the Open Runtime already links for
// Violet Shield's signatures (services/sentinel/crypto.c). Both are BearSSL's
// constant-time implementations: aes_ct and ec_prime_i31.
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "bearssl.h"
#include "../wipe.h"

// One block, in place: AES-128 with `key` (both in the byte order the
// Bluetooth Core spec writes them, most significant byte first).
void bt_aes128(const uint8_t key[16], uint8_t block[16]) {
  br_aes_ct_cbcenc_keys k;
  uint8_t iv[16] = {0};
  br_aes_ct_cbcenc_init(&k, key, 16);
  br_aes_ct_cbcenc_run(&k, iv, block, 16);
  violet_wipe(&k, sizeof k);
}

// The public key 0x04 || X || Y (big-endian) of the private scalar `priv`
// (big-endian, 1 <= priv < n). 1 on success.
int bt_p256_public(const uint8_t priv[32], uint8_t out[65]) {
  return br_ec_prime_i31.mulgen(out, priv, 32, BR_EC_secp256r1) == 65;
}

// The x coordinate of priv * peer (Diffie-Hellman), big-endian. `peer` is
// 0x04 || X || Y; BearSSL refuses a point that is not on the curve (the
// invalid-curve attack on LE Secure Connections). 1 on success.
int bt_p256_shared(const uint8_t priv[32], const uint8_t peer[65], uint8_t x[32]) {
  uint8_t p[65];
  memcpy(p, peer, 65);
  if (p[0] != 4 || br_ec_prime_i31.mul(p, 65, priv, 32, BR_EC_secp256r1) != 1) {
    violet_wipe(p, sizeof p);
    return 0;
  }
  memcpy(x, p + 1, 32);
  violet_wipe(p, sizeof p);
  return 1;
}
