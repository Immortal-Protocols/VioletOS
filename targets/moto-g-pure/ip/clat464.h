#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* RFC 7335 well-known CLAT local IPv4 address: 192.0.0.4 (network byte order helper). */
#define CLAT464_LOCAL_IP4_BE(a, b, c, d) \
  (((uint32_t)(a) << 24) | ((uint32_t)(b) << 16) | ((uint32_t)(c) << 8) | (uint32_t)(d))

/* Stateless 464XLAT (CLAT, RFC 7915 + RFC 6052 + RFC 7050) configuration. */
struct clat464_cfg {
  uint8_t active;
  uint8_t prefix_len;       /* RFC 6052 NAT64 prefix length: 32, 40, 48, 56, 64, or 96. */
  uint8_t shared_src_v6;    /* Non-zero if bearer only routed a /128 matching netif->ip6_addr[0]. */
  uint8_t pad0;
  uint8_t nat64_prefix[16]; /* Network byte order; unused bits zeroed. */
  uint8_t src_v6[16];       /* Local CLAT IPv6 source address (network byte order). */
  uint32_t src_v4_be;       /* Local CLAT IPv4 address (big-endian bytes, e.g. 192.0.0.4 as host BE u32). */
  uint16_t mtu;             /* Effective IPv6 egress MTU (clamped >= 1280). */
  uint16_t pad1;
};

/* Check whether an IPv6 address contains 192.0.0.170 or 192.0.0.171 per RFC 7050 ipv4only.arpa.
 * On match, writes prefix_len (32/40/48/56/64/96) and normalized 16-byte prefix and returns 1. */
int clat464_prefix_from_ipv4only_arpa(const uint8_t resolved_v6[16],
                                      uint8_t *out_prefix_len,
                                      uint8_t out_prefix[16]);

/* Build a checksum-neutral RFC 7050 IID inside a delegated /64 prefix for src_v4. */
void clat464_make_src_v6(const uint8_t prefix64[8],
                         const uint8_t nat64_prefix[16],
                         uint8_t prefix_len,
                         const uint8_t src_v4[4],
                         uint8_t out_v6[16]);

/* Map a 4-byte IPv4 address (wire bytes) into an IPv6 NAT64 address per RFC 6052. */
int clat464_v4_to_v6(const struct clat464_cfg *cfg,
                     const uint8_t v4[4],
                     uint8_t out_v6[16]);

/* Extract embedded IPv4 address if v6 matches cfg->nat64_prefix/prefix_len; returns 1 on match. */
int clat464_v6_to_v4(const struct clat464_cfg *cfg,
                     const uint8_t v6[16],
                     uint8_t out_v4[4]);

/* Translate an outgoing IPv4 L3 packet into an IPv6 L3 packet (RFC 7915).
 * Returns 0 on success (writing *out_len), -1 on invalid/unsupported/dropped packet. */
int clat464_4to6(const struct clat464_cfg *cfg,
                 const uint8_t *v4,
                 uint16_t v4_len,
                 uint8_t *v6,
                 uint16_t v6_cap,
                 uint16_t *out_len);

/* Translate an incoming IPv6 L3 packet into an IPv4 L3 packet (RFC 7915).
 * When shared_src_v6 is 0, requires dst == cfg->src_v6 and src inside nat64_prefix.
 * Returns 1 if translated (*out_len written, optional *out_ptb_mtu set on ICMPv6 PTB),
 * 0 if packet does not match CLAT (caller should pass to native IPv6),
 * -1 if packet matched CLAT but was malformed or dropped. */
int clat464_6to4(const struct clat464_cfg *cfg,
                 const uint8_t *v6,
                 uint16_t v6_len,
                 uint8_t *v4,
                 uint16_t v4_cap,
                 uint16_t *out_len,
                 uint16_t *out_ptb_mtu);

#ifdef __cplusplus
}
#endif
