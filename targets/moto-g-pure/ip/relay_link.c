// Phone Internet's link with Violet Relay on the iPhone: its keys, and the
// encryption between the two.
//
//   root       = HMAC-SHA256("VioletOS Phone Internet 2", pairing code)
//   Wi-Fi      = base32(first 80 bits of HMAC-SHA256(root, "wifi")), then
//                WPA2's own PBKDF2-HMAC-SHA1 with the network's name
//   link key   = HMAC-SHA256(root, "link")
//
// The code carries 80 random bits beside the network's tag, so a recorded
// WPA2 handshake cannot be searched for it.
//
// Every TCP connection to the iPhone starts with a handshake of its own:
// Noise_NNpsk0_25519_ChaChaPoly_SHA256 (noiseprotocol.org), this phone first,
// the link key as the PSK. Each side so proves that it knows the code, and the
// keys that follow are new each time: finding the code later opens no recorded
// connection.
//
//   phone   "VRLK" version(2)  e[32] tag[16]
//   iPhone  "VRLK" version(2)  0  e[32] tag[16]    or  1 (wrong code), 2 (version)
//   then    length[2, big endian]  ciphertext  tag[16], both ways
//
// The version is also in the handshake's prologue, so nobody can lower it. An
// empty record ends a direction: a connection that only closes was cut. Inside
// is SOCKS5 without a password. There is no unencrypted way through: a Violet
// Relay from before the link closes at the first byte, which is not SOCKS5's 5.
#include "relay_link.h"
#include <bearssl.h>
#include <string.h>

extern int radio_random(unsigned char *, size_t);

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

void relay_link_key(const unsigned char root[32], unsigned char key[32]) {
  hmac(&br_sha256_vtable, root, 32, "link", 4, "", 0, key);
}

static void wipe(void *p, size_t n) {
  volatile unsigned char *b = p;
  while (n--) *b++ = 0;
}

// ---- Noise -----------------------------------------------------------------
static const unsigned char magic[4] = {'V', 'R', 'L', 'K'};
static const char prologue[] = "VioletRelay link 2";

static void mix_hash(struct relay_link *l, const void *data, size_t n) {
  br_sha256_context c;
  br_sha256_init(&c);
  br_sha256_update(&c, l->hello.hash, 32);
  br_sha256_update(&c, data, n);
  br_sha256_out(&c, l->hello.hash);
}
// Noise's HKDF: `count` (2 or 3) keys from the chain and `in`.
static void derive(const unsigned char chain[32], const void *in, size_t n, unsigned char out[][32], unsigned count) {
  unsigned char key[32], block[33];
  hmac(&br_sha256_vtable, chain, 32, in, n, "", 0, key);
  for (unsigned i = 0; i < count; i++) {
    unsigned had = i ? 32 : 0;
    block[had] = i + 1;
    hmac(&br_sha256_vtable, key, 32, block, had + 1, "", 0, out[i]);
    memcpy(block, out[i], 32);
  }
  wipe(key, sizeof key);
  wipe(block, sizeof block);
}
static void mix_key(struct relay_link *l, const void *in, size_t n, unsigned char key[32]) {
  unsigned char out[2][32];
  derive(l->hello.chain, in, n, out, 2);
  memcpy(l->hello.chain, out[0], 32);
  memcpy(key, out[1], 32);
  wipe(out, sizeof out);
}
// ChaCha20-Poly1305 over data, in place. Sealing writes the tag, opening
// compares it. The nonce is 4 zero bytes and the counter, little endian.
static int aead(const unsigned char key[32], uint64_t count, const void *aad, size_t aad_len, unsigned char *data,
                size_t n, unsigned char *tag, int seal) {
  unsigned char nonce[12] = {0}, made[16], differ = 0;
  for (unsigned i = 0; i < 8; i++) nonce[4 + i] = (unsigned char)(count >> 8 * i);
  br_poly1305_ctmul_run(key, nonce, data, n, aad, aad_len, made, br_chacha20_ct_run, seal);
  if (seal) memcpy(tag, made, 16);
  else for (unsigned i = 0; i < 16; i++) differ |= tag[i] ^ made[i];
  return !differ;
}
// X25519. This BearSSL implementation takes the scalar as RFC 7748 does and
// clamps it; others of its implementations take it the other way round.
static int x25519(const unsigned char secret[32], unsigned char point[32]) {
  return br_ec_c25519_m31.mul(point, 32, secret, 32, BR_EC_curve25519) != 0;
}

// The first message for this secret: e[32], then the payload and its tag.
static void write_first(struct relay_link *l, const unsigned char psk[32], const void *pro, size_t pro_len,
                        const unsigned char secret[32], const void *payload, size_t n, unsigned char *out) {
  static const char name[] = "Noise_NNpsk0_25519_ChaChaPoly_SHA256";
  unsigned char keys[3][32], key[32];
  br_sha256_context c;
  br_sha256_init(&c);
  br_sha256_update(&c, name, sizeof name - 1);
  br_sha256_out(&c, l->hello.hash);
  memcpy(l->hello.chain, l->hello.hash, 32);
  mix_hash(l, pro, pro_len);
  derive(l->hello.chain, psk, 32, keys, 3);
  memcpy(l->hello.chain, keys[0], 32);
  mix_hash(l, keys[1], 32);
  memcpy(l->hello.secret, secret, 32);
  memset(out, 0, 32);
  out[0] = 9;
  x25519(secret, out);
  mix_hash(l, out, 32);
  mix_key(l, out, 32, key);
  memcpy(out + 32, payload, n);
  aead(key, 0, l->hello.hash, 32, out + 32, n, out + 32 + n, 1);
  mix_hash(l, out + 32, n + 16);
  wipe(keys, sizeof keys);
  wipe(key, sizeof key);
}
// The answer to it, whose payload is decrypted where it is: then the link's
// keys take the handshake's place.
static int read_second(struct relay_link *l, unsigned char *in, size_t n) {
  unsigned char key[32], shared[32], keys[2][32], after[32];
  size_t payload = n - 48;
  memcpy(shared, in, 32);
  mix_hash(l, in, 32);
  mix_key(l, in, 32, key);
  int ok = x25519(l->hello.secret, shared);
  mix_key(l, shared, 32, key);
  // The hash covers the ciphertext, so it is taken before that is opened.
  memcpy(after, l->hello.hash, 32);
  ok &= aead(key, 0, after, 32, in + 32, payload, in + 32 + payload, 0);
  derive(l->hello.chain, "", 0, keys, 2);
  wipe(l, sizeof *l);
  if (ok)
    for (unsigned i = 0; i < 2; i++) memcpy(l->way[i].key, keys[i], 32);
  wipe(key, sizeof key);
  wipe(shared, sizeof shared);
  wipe(keys, sizeof keys);
  return ok;
}

int relay_link_hello(struct relay_link *l, const unsigned char key[32], unsigned char out[RELAY_HELLO]) {
  unsigned char secret[32];
  if (radio_random(secret, sizeof secret) != 0) return 0;
  memcpy(out, magic, 4);
  out[4] = RELAY_VERSION;
  write_first(l, key, prologue, sizeof prologue - 1, secret, "", 0, out + 5);
  wipe(secret, sizeof secret);
  return 1;
}

enum relay_result relay_link_answer(struct relay_link *l, const unsigned char *in, size_t n, size_t *used) {
  unsigned char second[48];
  if (memcmp(in, magic, n < 4 ? n : 4)) return RELAY_BAD;
  if (n < 6) return RELAY_MORE;
  if (in[4] != RELAY_VERSION) return in[4] < RELAY_VERSION ? RELAY_UPDATE_IPHONE : RELAY_UPDATE_PHONE;
  if (in[5]) return in[5] == 1 ? RELAY_WRONG_CODE : RELAY_BAD;
  if (n < RELAY_ANSWER) return RELAY_MORE;
  memcpy(second, in + 6, sizeof second);
  *used = RELAY_ANSWER;
  return read_second(l, second, sizeof second) ? RELAY_UP : RELAY_BAD;
}

// ---- Records ---------------------------------------------------------------
unsigned relay_link_seal(struct relay_link *l, unsigned char *record, unsigned n) {
  record[0] = (n + RELAY_TAG) >> 8;
  record[1] = n + RELAY_TAG;
  aead(l->way[0].key, l->way[0].count, "", 0, record + RELAY_HEAD, n, record + RELAY_HEAD + n, 1);
  return RELAY_HEAD + n + RELAY_TAG;
}
void relay_link_sent(struct relay_link *l) { l->way[0].count++; }
int relay_link_open(struct relay_link *l, unsigned char *sealed, unsigned n) {
  if (n < RELAY_TAG || n > RELAY_RECORD + RELAY_TAG) return -1;
  n -= RELAY_TAG;
  if (!aead(l->way[1].key, l->way[1].count, "", 0, sealed, n, sealed + n, 0)) return -1;
  l->way[1].count++;
  return (int)n;
}
