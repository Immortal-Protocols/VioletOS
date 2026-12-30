// The keys of Phone Internet's connection with Violet Relay on the iPhone, and
// the encrypted link inside it (relay_link.c says how it works).
// companion/ios/App/RelayPairing.swift and RelayLink.swift are the iPhone's
// side; services/usb-diagnostics/host/moto-relay derives the root key too.
#pragma once
#include <stddef.h>
#include <stdint.h>

// The pairing code (runtime/protocol.rs RELAY_CODE_LEN characters) as the root
// of every key below.
void relay_root(const unsigned char *code, size_t len, unsigned char root[32]);
// The Wi-Fi password: 16 characters and a NUL. It does not give the root away,
// so an iPhone that shares its Wi-Fi password shares nothing else.
enum { RELAY_PASSPHRASE = 17 };
void relay_passphrase(const unsigned char root[32], char out[RELAY_PASSPHRASE]);
// WPA2's pairwise master key for that password on the network `ssid`.
void relay_wifi_key(const unsigned char root[32], const unsigned char *ssid, size_t len, unsigned char pmk[32]);
// The link's key.
void relay_link_key(const unsigned char root[32], unsigned char key[32]);

enum {
  RELAY_VERSION = 2,
  RELAY_HELLO = 5 + 48,    // what the phone says first
  RELAY_ANSWER = 6 + 48,   // what the iPhone answers, when it takes it
  RELAY_RECORD = 4096,     // the most plaintext in a record
  RELAY_HEAD = 2,          // a record's length, big endian: the ciphertext and its tag
  RELAY_TAG = 16,
  RELAY_SEALED = RELAY_HEAD + RELAY_RECORD + RELAY_TAG,
};
// How a link stands, or why there is none.
enum relay_result {
  RELAY_MORE,          // not enough bytes yet
  RELAY_UP,
  RELAY_BAD,           // not Violet Relay, or somebody changed what was sent
  RELAY_WRONG_CODE,    // the iPhone has another pairing code
  RELAY_UPDATE_IPHONE, // its Violet Relay is from before this link
  RELAY_UPDATE_PHONE,  // it is newer than this VioletOS
  RELAY_SILENT,        // it did not answer
};
struct relay_cipher {
  unsigned char key[32];
  uint64_t count;
};
struct relay_link {
  union {
    struct {
      unsigned char chain[32], hash[32], secret[32];
    } hello;
    struct relay_cipher way[2];  // to the iPhone, from it
  };
};

// Start a link: the first message, or 0 without random numbers.
int relay_link_hello(struct relay_link *l, const unsigned char key[32], unsigned char out[RELAY_HELLO]);
// The iPhone's answer, `n` bytes of it so far. *used is how many were its.
enum relay_result relay_link_answer(struct relay_link *l, const unsigned char *in, size_t n, size_t *used);
// Seal n (at most RELAY_RECORD) bytes that stand at record + RELAY_HEAD, and
// return the record's length. An empty record says that no more will follow.
// The same place in the stream is sealed again until relay_link_sent, so a
// record that could not be sent leaves no hole. Only one of them may be sent.
unsigned relay_link_seal(struct relay_link *l, unsigned char *record, unsigned n);
void relay_link_sent(struct relay_link *l);
// Open n bytes (a record without its head) where they are: the plaintext's
// length, or -1 if it is not the next record the iPhone sent.
int relay_link_open(struct relay_link *l, unsigned char *sealed, unsigned n);
