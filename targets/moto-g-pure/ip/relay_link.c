// Phone Internet's link with Violet Relay on the iPhone: its keys.
//
//   root       = HMAC-SHA256("VioletOS Phone Internet 2", pairing code)
//   Wi-Fi      = base32(first 80 bits of HMAC-SHA256(root, "wifi")), then
//                WPA2's own PBKDF2-HMAC-SHA1 with the network's name
//
// The code carries 80 random bits beside the network's tag, so a recorded
// WPA2 handshake cannot be searched for it.
#include "relay_link.h"
#include <bearssl.h>
#include <string.h>

static void hmac(const br_hash_class *hash, const void *key, size_t key_len, const void *a, size_t a_len,
                 const void *b, size_t b_len, unsigned char *out) {
  br_hmac_key_context k;
  br_hmac_context h;
  br_hmac_key_init(&k, hash, key, key_len);
  br_hmac_init(&h, &k, 0);
  br_hmac_update(&h, a, a_len);
  br_hmac_update(&h, b, b_len);
  br_hmac_out(&h, out);
}

void relay_root(const unsigned char *code, size_t len, unsigned char root[32]) {
  static const char label[] = "VioletOS Phone Internet 2";
  hmac(&br_sha256_vtable, label, sizeof label - 1, code, len, "", 0, root);
}

void relay_passphrase(const unsigned char root[32], char out[RELAY_PASSPHRASE]) {
  static const char alphabet[] = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
  unsigned char bits[32];
  hmac(&br_sha256_vtable, root, 32, "wifi", 4, "", 0, bits);
  for (unsigned i = 0; i < RELAY_PASSPHRASE - 1; i++) {
    unsigned at = i * 5, pair = (unsigned)bits[at / 8] << 8 | bits[at / 8 + 1];
    out[i] = alphabet[pair >> (11 - at % 8) & 31];
  }
  out[RELAY_PASSPHRASE - 1] = 0;
}

void relay_wifi_key(const unsigned char root[32], const unsigned char *ssid, size_t len, unsigned char pmk[32]) {
  char pass[RELAY_PASSPHRASE];
  relay_passphrase(root, pass);
  for (unsigned block = 1, at = 0; at < 32; block++) {
    const unsigned char index[4] = {0, 0, 0, (unsigned char)block};
    unsigned char u[20], t[20];
    hmac(&br_sha1_vtable, pass, RELAY_PASSPHRASE - 1, ssid, len, index, 4, u);
    memcpy(t, u, 20);
    for (unsigned n = 1; n < 4096; n++) {
      hmac(&br_sha1_vtable, pass, RELAY_PASSPHRASE - 1, u, 20, "", 0, u);
      for (unsigned i = 0; i < 20; i++) t[i] ^= u[i];
    }
    for (unsigned i = 0; i < 20 && at < 32; i++) pmk[at++] = t[i];
  }
}
