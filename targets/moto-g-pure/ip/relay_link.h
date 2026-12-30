// The keys of Phone Internet's link with Violet Relay on the iPhone
// (relay_link.c). companion/ios/App/RelayPairing.swift and
// services/usb-diagnostics/host/moto-relay derive the same ones.
#pragma once
#include <stddef.h>

// The pairing code (runtime/protocol.rs RELAY_CODE_LEN characters) as the root
// of every key below.
void relay_root(const unsigned char *code, size_t len, unsigned char root[32]);
// The Wi-Fi password: 16 characters and a NUL. It does not give the root away,
// so an iPhone that shares its Wi-Fi password shares nothing else.
enum { RELAY_PASSPHRASE = 17 };
void relay_passphrase(const unsigned char root[32], char out[RELAY_PASSPHRASE]);
// WPA2's pairwise master key for that password on the network `ssid`.
void relay_wifi_key(const unsigned char root[32], const unsigned char *ssid, size_t len, unsigned char pmk[32]);
