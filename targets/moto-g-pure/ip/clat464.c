#include "clat464.h"
#include <string.h>

static uint16_t rd16(const uint8_t *p) {
  return (uint16_t)(((uint16_t)p[0] << 8) | p[1]);
}

static void wr16(uint8_t *p, uint16_t v) {
  p[0] = (uint8_t)(v >> 8);
  p[1] = (uint8_t)(v & 0xff);
}

static uint32_t rd32(const uint8_t *p) {
  return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) |
         ((uint32_t)p[2] << 8) | (uint32_t)p[3];
}

static void wr32(uint8_t *p, uint32_t v) {
  p[0] = (uint8_t)(v >> 24);
  p[1] = (uint8_t)(v >> 16);
  p[2] = (uint8_t)(v >> 8);
  p[3] = (uint8_t)(v & 0xff);
}

static uint32_t sum_bytes_be(const uint8_t *p, uint16_t len) {
  uint32_t sum = 0;
  for (uint16_t i = 0; i + 1 < len; i += 2)
    sum += rd16(p + i);
  if (len & 1)
    sum += (uint32_t)p[len - 1] << 8;
  return sum;
}

static uint16_t fold_cksum(uint32_t sum) {
  while (sum >> 16)
    sum = (sum & 0xffffu) + (sum >> 16);
  return (uint16_t)~sum;
}

static uint16_t inet_cksum(const uint8_t *p, uint16_t len) {
  return fold_cksum(sum_bytes_be(p, len));
}

static uint16_t pseudo6_cksum(const uint8_t src[16], const uint8_t dst[16],
                              uint8_t nexth, const uint8_t *l4, uint16_t l4_len) {
  uint32_t sum = sum_bytes_be(src, 16) + sum_bytes_be(dst, 16);
  sum += (uint32_t)l4_len;
  sum += (uint32_t)nexth;
  sum += sum_bytes_be(l4, l4_len);
  return fold_cksum(sum);
}

/* RFC 1624 incremental update when pseudo-header endpoints change between IPv4 and IPv6. */
static uint16_t adjust_cksum(uint16_t old_cksum,
                             const uint8_t *old_a, uint16_t old_a_len,
                             const uint8_t *old_b, uint16_t old_b_len,
                             const uint8_t *new_a, uint16_t new_a_len,
                             const uint8_t *new_b, uint16_t new_b_len) {
  uint32_t acc = (uint16_t)(~old_cksum);
  for (uint16_t i = 0; i + 1 < old_a_len; i += 2)
    acc += (uint16_t)(~rd16(old_a + i));
  for (uint16_t i = 0; i + 1 < old_b_len; i += 2)
    acc += (uint16_t)(~rd16(old_b + i));
  acc += sum_bytes_be(new_a, new_a_len);
  acc += sum_bytes_be(new_b, new_b_len);
  return fold_cksum(acc);
}

static int valid_prefix_len(uint8_t plen) {
  return plen == 32 || plen == 40 || plen == 48 || plen == 56 || plen == 64 || plen == 96;
}

int clat464_v4_to_v6(const struct clat464_cfg *cfg,
                     const uint8_t v4[4],
                     uint8_t out_v6[16]) {
  if (!cfg || !v4 || !out_v6 || !valid_prefix_len(cfg->prefix_len))
    return -1;
  memcpy(out_v6, cfg->nat64_prefix, 16);
  switch (cfg->prefix_len) {
  case 96:
    memcpy(out_v6 + 12, v4, 4);
    break;
  case 64:
    out_v6[8] = 0;
    memcpy(out_v6 + 9, v4, 4);
    memset(out_v6 + 13, 0, 3);
    break;
  case 56:
    out_v6[7] = v4[0];
    out_v6[8] = 0;
    memcpy(out_v6 + 9, v4 + 1, 3);
    memset(out_v6 + 12, 0, 4);
    break;
  case 48:
    out_v6[6] = v4[0];
    out_v6[7] = v4[1];
    out_v6[8] = 0;
    out_v6[9] = v4[2];
    out_v6[10] = v4[3];
    memset(out_v6 + 11, 0, 5);
    break;
  case 40:
    out_v6[5] = v4[0];
    out_v6[6] = v4[1];
    out_v6[7] = v4[2];
    out_v6[8] = 0;
    out_v6[9] = v4[3];
    memset(out_v6 + 10, 0, 6);
    break;
  case 32:
    memcpy(out_v6 + 4, v4, 4);
    memset(out_v6 + 8, 0, 8);
    break;
  default:
    return -1;
  }
  return 0;
}

int clat464_v6_to_v4(const struct clat464_cfg *cfg,
                     const uint8_t v6[16],
                     uint8_t out_v4[4]) {
  if (!cfg || !v6 || !out_v4 || !valid_prefix_len(cfg->prefix_len))
    return 0;
  uint16_t pbytes = (uint16_t)(cfg->prefix_len / 8u);
  if (memcmp(v6, cfg->nat64_prefix, pbytes) != 0)
    return 0;
  switch (cfg->prefix_len) {
  case 96:
    memcpy(out_v4, v6 + 12, 4);
    return 1;
  case 64:
    if (v6[8] != 0) return 0;
    memcpy(out_v4, v6 + 9, 4);
    return 1;
  case 56:
    if (v6[8] != 0) return 0;
    out_v4[0] = v6[7];
    memcpy(out_v4 + 1, v6 + 9, 3);
    return 1;
  case 48:
    if (v6[8] != 0) return 0;
    out_v4[0] = v6[6]; out_v4[1] = v6[7];
    out_v4[2] = v6[9]; out_v4[3] = v6[10];
    return 1;
  case 40:
    if (v6[8] != 0) return 0;
    out_v4[0] = v6[5]; out_v4[1] = v6[6];
    out_v4[2] = v6[7]; out_v4[3] = v6[9];
    return 1;
  case 32:
    memcpy(out_v4, v6 + 4, 4);
    return 1;
  default:
    return 0;
  }
}

static int is_ipv4only_arpa_v4(const uint8_t v4[4]) {
  return v4[0] == 192 && v4[1] == 0 && v4[2] == 0 && (v4[3] == 170 || v4[3] == 171);
}

int clat464_prefix_from_ipv4only_arpa(const uint8_t resolved_v6[16],
                                      uint8_t *out_prefix_len,
                                      uint8_t out_prefix[16]) {
  static const uint8_t lens[] = {96, 64, 56, 48, 40, 32};
  if (!resolved_v6 || !out_prefix_len || !out_prefix)
    return 0;
  for (unsigned i = 0; i < sizeof(lens); i++) {
    struct clat464_cfg probe;
    uint8_t extracted[4];
    memset(&probe, 0, sizeof(probe));
    probe.prefix_len = lens[i];
    memcpy(probe.nat64_prefix, resolved_v6, lens[i] / 8u);
    if (clat464_v6_to_v4(&probe, resolved_v6, extracted) && is_ipv4only_arpa_v4(extracted)) {
      *out_prefix_len = lens[i];
      memcpy(out_prefix, probe.nat64_prefix, 16);
      return 1;
    }
  }
  return 0;
}

void clat464_make_src_v6(const uint8_t prefix64[8],
                         const uint8_t nat64_prefix[16],
                         uint8_t prefix_len,
                         const uint8_t src_v4[4],
                         uint8_t out_v6[16]) {
  memcpy(out_v6, prefix64, 8);
  /* RFC 7050/SIIT locally-scoped deterministic CLAT interface ID; adjust final u16 for neutral sum. */
  out_v6[8] = 0x02;
  out_v6[9] = 0x00;
  out_v6[10] = 0x5e;
  out_v6[11] = 0x0f;
  out_v6[12] = 0x46;
  out_v6[13] = 0x4c;
  out_v6[14] = 0x00;
  out_v6[15] = 0x00;

  uint8_t zero4[4] = {0, 0, 0, 0};
  uint8_t dummy_nat64[16];
  struct clat464_cfg tmp;
  memset(&tmp, 0, sizeof(tmp));
  tmp.prefix_len = valid_prefix_len(prefix_len) ? prefix_len : 96;
  memcpy(tmp.nat64_prefix, nat64_prefix, 16);
  clat464_v4_to_v6(&tmp, zero4, dummy_nat64);

  /* Choose bytes 14..15 so sum16(out_v6) + sum16(nat64_fixed) == sum16(src_v4) in 1's comp. */
  uint32_t s_v4 = sum_bytes_be(src_v4, 4);
  uint32_t s_other = sum_bytes_be(out_v6, 14) + sum_bytes_be(dummy_nat64, 16);
  uint16_t inv_other = fold_cksum(s_other);
  uint32_t adj = s_v4 + inv_other;
  while (adj >> 16)
    adj = (adj & 0xffffu) + (adj >> 16);
  wr16(out_v6 + 14, (uint16_t)adj);
}

static int valid_v4_dst(const uint8_t dst[4]) {
  if ((dst[0] & 0xf0) == 0xe0) return 0; /* multicast 224.0.0.0/4 */
  if (dst[0] == 255 && dst[1] == 255 && dst[2] == 255 && dst[3] == 255) return 0;
  if (dst[0] == 127 || dst[0] == 0) return 0;
  return 1;
}

int clat464_4to6(const struct clat464_cfg *cfg,
                 const uint8_t *v4,
                 uint16_t v4_len,
                 uint8_t *v6,
                 uint16_t v6_cap,
                 uint16_t *out_len) {
  if (!cfg || !cfg->active || !v4 || !v6 || !out_len || v4_len < 20)
    return -1;
  if ((v4[0] >> 4) != 4)
    return -1;
  uint16_t ihl = (uint16_t)((v4[0] & 0x0fu) * 4u);
  uint16_t tot = rd16(v4 + 2);
  if (ihl < 20 || tot < ihl || tot > v4_len)
    return -1;
  if (!valid_v4_dst(v4 + 16))
    return -1;

  uint8_t ttl = v4[8];
  if (ttl <= 1)
    return -1;
  uint8_t hoplim = (uint8_t)(ttl - 1u);

  uint16_t ff = rd16(v4 + 6);
  int mf = (ff & 0x2000u) != 0;
  uint16_t foff = (uint16_t)((ff & 0x1fffu) << 3);
  int is_frag = mf || foff != 0;
  uint16_t pay_len = (uint16_t)(tot - ihl);
  uint16_t hdr_len = is_frag ? 48u : 40u;
  if ((uint32_t)hdr_len + pay_len > v6_cap)
    return -1;

  uint8_t proto = v4[9];
  uint8_t v6_proto = proto == 1 ? 58u : proto;
  if (proto != 6 && proto != 17 && proto != 1)
    return -1;

  uint8_t dst_v6[16];
  if (clat464_v4_to_v6(cfg, v4 + 16, dst_v6) != 0)
    return -1;

  uint8_t tos = v4[1];
  v6[0] = (uint8_t)(0x60u | (tos >> 4));
  v6[1] = (uint8_t)((tos << 4) & 0xf0u);
  v6[2] = 0;
  v6[3] = 0;
  wr16(v6 + 4, (uint16_t)(pay_len + (is_frag ? 8u : 0u)));
  v6[6] = is_frag ? 44u : v6_proto;
  v6[7] = hoplim;
  memcpy(v6 + 8, cfg->src_v6, 16);
  memcpy(v6 + 24, dst_v6, 16);

  if (is_frag) {
    v6[40] = v6_proto;
    v6[41] = 0;
    wr16(v6 + 42, (uint16_t)(foff | (mf ? 1u : 0u)));
    v6[44] = 0; v6[45] = 0;
    v6[46] = v4[4]; v6[47] = v4[5];
  }

  uint8_t *l4 = v6 + hdr_len;
  memcpy(l4, v4 + ihl, pay_len);

  if (foff == 0) {
    if (proto == 6) {
      if (pay_len < 20) return -1;
      uint16_t old_c = rd16(l4 + 16);
      uint16_t new_c = adjust_cksum(old_c, v4 + 12, 4, v4 + 16, 4,
                                    cfg->src_v6, 16, dst_v6, 16);
      wr16(l4 + 16, new_c);
    } else if (proto == 17) {
      if (pay_len < 8) return -1;
      uint16_t old_c = rd16(l4 + 6);
      uint16_t new_c;
      if (old_c == 0) {
        if (is_frag) return -1; /* Cannot compute full UDP checksum on first fragment alone. */
        wr16(l4 + 6, 0);
        new_c = pseudo6_cksum(cfg->src_v6, dst_v6, 17, l4, pay_len);
      } else {
        new_c = adjust_cksum(old_c, v4 + 12, 4, v4 + 16, 4,
                             cfg->src_v6, 16, dst_v6, 16);
      }
      wr16(l4 + 6, new_c == 0 ? 0xffffu : new_c);
    } else if (proto == 1) {
      if (is_frag || pay_len < 8) return -1;
      uint8_t type = l4[0], code = l4[1];
      if (type == 8 && code == 0) {
        l4[0] = 128; /* ICMPv6 Echo Request */
      } else if (type == 0 && code == 0) {
        l4[0] = 129; /* ICMPv6 Echo Reply */
      } else {
        return -1;
      }
      wr16(l4 + 2, 0);
      uint16_t c = pseudo6_cksum(cfg->src_v6, dst_v6, 58, l4, pay_len);
      wr16(l4 + 2, c);
    }
  }

  *out_len = (uint16_t)(hdr_len + pay_len);
  return 0;
}

int clat464_6to4(const struct clat464_cfg *cfg,
                 const uint8_t *v6,
                 uint16_t v6_len,
                 uint8_t *v4,
                 uint16_t v4_cap,
                 uint16_t *out_len,
                 uint16_t *out_ptb_mtu) {
  if (out_ptb_mtu) *out_ptb_mtu = 0;
  if (!cfg || !cfg->active || !v6 || !v4 || !out_len || v6_len < 40)
    return 0;
  if ((v6[0] >> 4) != 6)
    return 0;

  uint8_t src_v4[4];
  if (!clat464_v6_to_v4(cfg, v6 + 8, src_v4))
    return 0;
  if (!cfg->shared_src_v6 && memcmp(v6 + 24, cfg->src_v6, 16) != 0)
    return 0;

  uint16_t plen = rd16(v6 + 4);
  if ((uint32_t)40u + plen > v6_len)
    return -1;

  uint8_t nh = v6[6];
  uint16_t pay_off = 40;
  uint16_t pay_len = plen;
  uint16_t ff = 0x4000u; /* DF=1 when unfragmented */
  uint16_t id16 = 0;
  int has_frag = 0;

  if (nh == 44) {
    if (pay_len < 8) return -1;
    has_frag = 1;
    nh = v6[40];
    uint16_t fraw = rd16(v6 + 42);
    uint16_t foff_bytes = (uint16_t)(fraw & 0xfff8u);
    int mf = (fraw & 1u) != 0;
    id16 = rd16(v6 + 46);
    ff = (uint16_t)((foff_bytes >> 3) | (mf ? 0x2000u : 0u));
    pay_off = 48;
    pay_len = (uint16_t)(pay_len - 8u);
  }

  if (nh != 6 && nh != 17 && nh != 58)
    return -1;
  if ((uint32_t)20u + pay_len > v4_cap || (uint32_t)20u + pay_len > 65535u)
    return -1;

  uint8_t dst_v4[4];
  wr32(dst_v4, cfg->src_v4_be);

  uint8_t tos = (uint8_t)(((v6[0] & 0x0fu) << 4) | (v6[1] >> 4));
  uint8_t ttl = v6[7] > 1 ? (uint8_t)(v6[7] - 1u) : 0;
  if (ttl == 0)
    return -1;

  uint8_t v4_proto = nh == 58 ? 1u : nh;
  uint8_t *l4 = v4 + 20;
  memcpy(l4, v6 + pay_off, pay_len);

  uint16_t foff_bytes = (uint16_t)((ff & 0x1fffu) << 3);
  if (foff_bytes == 0) {
    if (nh == 6) {
      if (pay_len < 20) return -1;
      uint16_t old_c = rd16(l4 + 16);
      uint16_t new_c = adjust_cksum(old_c, v6 + 8, 16, v6 + 24, 16,
                                    src_v4, 4, dst_v4, 4);
      wr16(l4 + 16, new_c);
    } else if (nh == 17) {
      if (pay_len < 8) return -1;
      uint16_t old_c = rd16(l4 + 6);
      if (old_c == 0) return -1; /* RFC 7915 forbids 0 UDP checksum over IPv6. */
      uint16_t new_c = adjust_cksum(old_c, v6 + 8, 16, v6 + 24, 16,
                                    src_v4, 4, dst_v4, 4);
      wr16(l4 + 6, new_c == 0 ? 0xffffu : new_c);
    } else if (nh == 58) {
      if (has_frag || pay_len < 8) return -1;
      uint8_t type = l4[0], code = l4[1];
      if (type == 128 && code == 0) {
        l4[0] = 8;
        l4[1] = 0;
      } else if (type == 129 && code == 0) {
        l4[0] = 0;
        l4[1] = 0;
      } else if (type == 2 && code == 0) {
        /* ICMPv6 Packet Too Big -> ICMPv4 Fragmentation Needed (type 3, code 4) + clamp MTU. */
        uint32_t mtu6 = rd32(l4 + 4);
        uint16_t mtu4 = mtu6 > 1280u ? (uint16_t)(mtu6 - 20u) : 1260u;
        if (out_ptb_mtu) *out_ptb_mtu = mtu4;
        l4[0] = 3;
        l4[1] = 4;
        l4[4] = 0; l4[5] = 0;
        wr16(l4 + 6, mtu4);
        /* Truncate any inner v6 payload beyond header if present; simple error body allowed cleanly. */
        if (pay_len > 8)
          pay_len = 8;
      } else if (type == 1) {
        l4[0] = 3;
        l4[1] = (code == 1) ? 10 : (code == 3 ? 3 : 1);
        memset(l4 + 4, 0, 4);
        if (pay_len > 8)
          pay_len = 8;
      } else if (type == 3) {
        l4[0] = 11;
        l4[1] = code;
        memset(l4 + 4, 0, 4);
        if (pay_len > 8)
          pay_len = 8;
      } else {
        return -1;
      }
      wr16(l4 + 2, 0);
      wr16(l4 + 2, inet_cksum(l4, pay_len));
    }
  }

  v4[0] = 0x45;
  v4[1] = tos;
  wr16(v4 + 2, (uint16_t)(20u + pay_len));
  wr16(v4 + 4, id16);
  wr16(v4 + 6, ff);
  v4[8] = ttl;
  v4[9] = v4_proto;
  v4[10] = 0;
  v4[11] = 0;
  memcpy(v4 + 12, src_v4, 4);
  memcpy(v4 + 16, dst_v4, 4);
  wr16(v4 + 10, inet_cksum(v4, 20));

  *out_len = (uint16_t)(20u + pay_len);
  return 1;
}
