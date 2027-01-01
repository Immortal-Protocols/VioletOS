#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "memory.h"
#include "qmi_cellular.h"
#include "../../../services/wipe.h"
#ifdef FOGONA_RADIO
#include "ipa_gsi.h"
extern int fg_ipa_clock_vote(int enable);
extern void fg_gpu_votes_tick(unsigned long now_ms);
#endif

extern unsigned long fg_modem_now_ms(void);
extern unsigned fg_tftp_ram_stats(unsigned *files_out, unsigned *used_bytes_out,
                                   unsigned *total_writes_out);
extern unsigned fg_memshare_non1_count(void);

#ifdef FG_HOST_TEST
/* Weak host fallbacks so binaries linking qmi_cellular.c without modem_smem.c/firmware_services.c still link. */
__attribute__((weak)) void fg_qrtr_diag_snapshot(uint64_t *svc_mask_lo, uint16_t extra_svcs[6],
                                                 uint32_t *drop_diag, uint32_t *lookup_diag,
                                                 char glink_other_ch[16])
{
    if (svc_mask_lo) *svc_mask_lo = 0;
    if (extra_svcs) memset(extra_svcs, 0, 6u * sizeof(uint16_t));
    if (drop_diag) *drop_diag = 0;
    if (lookup_diag) *lookup_diag = 0;
    if (glink_other_ch) glink_other_ch[0] = 0;
}
__attribute__((weak)) unsigned fg_rmtfs_diag(void) { return 0; }
__attribute__((weak)) unsigned fg_memshare_diag(uint32_t *last_bytes)
{
    if (last_bytes) *last_bytes = 0;
    return 0;
}
#endif

/* ---- Little-endian wire helpers and QMI TLV codecs ---- */

uint16_t qmi_get_le16(const uint8_t *p)
{
    return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}

uint32_t qmi_get_le32(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static uint64_t qmi_get_le64(const uint8_t *p)
{
    return (uint64_t)qmi_get_le32(p) | ((uint64_t)qmi_get_le32(p + 4u) << 32);
}

void qmi_put_le16(uint8_t *p, uint16_t v)
{
    p[0] = (uint8_t)(v & 0xffu);
    p[1] = (uint8_t)((v >> 8) & 0xffu);
}

void qmi_put_le32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)(v & 0xffu);
    p[1] = (uint8_t)((v >> 8) & 0xffu);
    p[2] = (uint8_t)((v >> 16) & 0xffu);
    p[3] = (uint8_t)((v >> 24) & 0xffu);
}

unsigned qmi_msg_init(uint8_t *buf, unsigned cap, uint8_t cntl, uint16_t txn, uint16_t msg_id)
{
    if (!buf || cap < 7u) return 0;
    buf[0] = cntl;
    qmi_put_le16(buf + 1, txn);
    qmi_put_le16(buf + 3, msg_id);
    qmi_put_le16(buf + 5, 0);
    return 7u;
}

int qmi_tlv_add(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag,
                const void *val, uint16_t len)
{
    if (!buf || !off || *off > cap || 3u > cap - *off || len > cap - *off - 3u)
        return 0;
    buf[*off] = tag;
    qmi_put_le16(buf + *off + 1, len);
    if (len && val) {
        const uint8_t *src = (const uint8_t *)val;
        for (unsigned i = 0; i < len; ++i) buf[*off + 3u + i] = src[i];
    }
    *off += 3u + len;
    return 1;
}

int qmi_tlv_add_u8(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag, uint8_t val)
{
    return qmi_tlv_add(buf, off, cap, tag, &val, 1);
}

int qmi_tlv_add_u16(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag, uint16_t val)
{
    uint8_t tmp[2];
    qmi_put_le16(tmp, val);
    return qmi_tlv_add(buf, off, cap, tag, tmp, 2);
}

int qmi_tlv_add_u32(uint8_t *buf, unsigned *off, unsigned cap, uint8_t tag, uint32_t val)
{
    uint8_t tmp[4];
    qmi_put_le32(tmp, val);
    return qmi_tlv_add(buf, off, cap, tag, tmp, 4);
}

unsigned qmi_msg_finish(uint8_t *buf, unsigned total_len)
{
    if (!buf || total_len < 7u) return 0;
    qmi_put_le16(buf + 5, (uint16_t)(total_len - 7u));
    return total_len;
}

int qmi_msg_parse_header(const uint8_t *buf, unsigned len, uint8_t *cntl,
                         uint16_t *txn, uint16_t *msg_id, uint16_t *tlv_len)
{
    if (!buf || len < 7u) return 0;
    uint16_t payload_len = qmi_get_le16(buf + 5);
    if (payload_len != len - 7u) return 0;
    if (cntl) *cntl = buf[0];
    if (txn) *txn = qmi_get_le16(buf + 1);
    if (msg_id) *msg_id = qmi_get_le16(buf + 3);
    if (tlv_len) *tlv_len = payload_len;
    return 1;
}

int qmi_tlv_next(const uint8_t *buf, unsigned len, unsigned *off,
                 uint8_t *tag, uint16_t *vlen, const uint8_t **val)
{
    if (!buf || !off || *off >= len || len - *off < 3u) return 0;
    uint8_t t = buf[*off];
    uint16_t l = qmi_get_le16(buf + *off + 1);
    if (l > len - *off - 3u) return 0;
    if (tag) *tag = t;
    if (vlen) *vlen = l;
    if (val) *val = buf + *off + 3u;
    *off += 3u + l;
    return 1;
}

int qmi_parse_result_tlv(const uint8_t *buf, unsigned len,
                         uint16_t *qmi_result, uint16_t *qmi_err)
{
    if (!qmi_msg_parse_header(buf, len, 0, 0, 0, 0)) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x02u && vlen == 4u) {
            if (qmi_result) *qmi_result = qmi_get_le16(val);
            if (qmi_err) *qmi_err = qmi_get_le16(val + 2);
            return 1;
        }
    }
    return 0;
}

static void qmi_copy_ascii(char *dst, unsigned cap, const uint8_t *src, unsigned len)
{
    if (!dst || !cap) return;
    unsigned n = 0;
    for (; n + 1 < cap && n < len && src[n] != 0; ++n) {
        uint8_t c = src[n];
        dst[n] = (c >= 0x20u && c < 0x7fu) ? (char)c : '?';
    }
    dst[n] = 0;
}

static char qmi_gsm7_map(uint8_t septet, int escaped)
{
    if (escaped) {
        switch (septet) {
        case 0x14u: return '^';
        case 0x28u: return '{';
        case 0x29u: return '}';
        case 0x2fu: return '\\';
        case 0x3cu: return '[';
        case 0x3du: return '~';
        case 0x3eu: return ']';
        case 0x40u: return '|';
        case 0x65u: return 'E';
        default: return 0;
        }
    }
    if (septet == 0x00u) return '@';
    if (septet == 0x02u) return '$';
    if (septet == 0x0au || septet == 0x0du) return ' ';
    if (septet == 0x11u) return '_';
    if (septet == 0x24u) return '$';
    if ((septet >= 0x20u && septet <= 0x5au) || (septet >= 0x61u && septet <= 0x7au))
        return (char)septet;
    return 0;
}

/* Decode QMI_NAS_GET_SERVING_SYSTEM current_plmn description: handles plain
 * ASCII, UCS-2 (BE/LE ASCII subset), and raw 3GPP TS 23.038 7-bit GSM packed
 * strings sent by Qualcomm MPSS NITZ (e.g. "T-Mobile" in 7 bytes). */
static void qmi_decode_plmn_desc(char *dst, unsigned cap, const uint8_t *src, unsigned len)
{
    if (!dst || !cap) return;
    dst[0] = 0;
    if (!src || !len) return;

    unsigned alen = len;
    while (alen > 0u && src[alen - 1u] == 0u) --alen;
    if (!alen) return;

    int all_ascii = 1;
    for (unsigned i = 0; i < alen; ++i) {
        if (src[i] < 0x20u || src[i] >= 0x7fu) {
            all_ascii = 0;
            break;
        }
    }
    if (all_ascii) {
        qmi_copy_ascii(dst, cap, src, alen);
        return;
    }

    if ((len & 1u) == 0u && len >= 2u) {
        int be_ok = (src[0] == 0u && src[1] >= 0x20u && src[1] < 0x7fu);
        int le_ok = (src[1] == 0u && src[0] >= 0x20u && src[0] < 0x7fu);
        if (be_ok || le_ok) {
            unsigned out_n = 0u;
            int valid = 1;
            for (unsigned i = 0; i + 1u < len && out_n + 1u < cap; i += 2u) {
                uint8_t hi = be_ok ? src[i] : src[i + 1u];
                uint8_t lo = be_ok ? src[i + 1u] : src[i];
                if (hi == 0u && lo == 0u) break;
                if (hi != 0u || lo < 0x20u || lo >= 0x7fu) {
                    valid = 0;
                    break;
                }
                dst[out_n++] = (char)lo;
            }
            if (valid && out_n > 0u) {
                dst[out_n] = 0;
                return;
            }
            dst[0] = 0;
        }
    }

    {
        unsigned max_septets = (len * 8u) / 7u;
        char gsm_buf[64];
        unsigned out_n = 0u;
        int escaped = 0, gsm_ok = 1;
        for (unsigned i = 0; i < max_septets && out_n + 1u < sizeof(gsm_buf); ++i) {
            unsigned bit_pos = i * 7u;
            unsigned byte_idx = bit_pos >> 3;
            unsigned bit_off = bit_pos & 7u;
            uint16_t raw16 = (uint16_t)src[byte_idx];
            if (byte_idx + 1u < len)
                raw16 |= ((uint16_t)src[byte_idx + 1u]) << 8;
            uint8_t septet = (uint8_t)((raw16 >> bit_off) & 0x7fu);
            if (!escaped && i + 1u == max_septets && (septet == 0u || septet == 0x0du))
                break;
            if (!escaped && septet == 0x1bu) {
                escaped = 1;
                continue;
            }
            char ch = qmi_gsm7_map(septet, escaped);
            escaped = 0;
            if (!ch) {
                gsm_ok = 0;
                break;
            }
            gsm_buf[out_n++] = ch;
        }
        if (gsm_ok && !escaped && out_n > 0u) {
            unsigned copy_n = out_n < cap - 1u ? out_n : cap - 1u;
            for (unsigned i = 0; i < copy_n; ++i) dst[i] = gsm_buf[i];
            dst[copy_n] = 0;
            return;
        }
    }

    qmi_copy_ascii(dst, cap, src, len);
}

static int qmi_is_digit_str(const char *s, unsigned min_len, unsigned max_len)
{
    unsigned n = 0;
    while (s[n]) {
        if (s[n] < '0' || s[n] > '9') return 0;
        ++n;
        if (n > max_len) return 0;
    }
    return n >= min_len;
}

static int qmi_ci_contains(const char *hay, const char *needle)
{
    if (!hay || !needle || !needle[0]) return 0;
    for (unsigned i = 0; hay[i]; ++i) {
        unsigned j = 0;
        while (needle[j] && hay[i + j]) {
            char a = hay[i + j], b = needle[j];
            if (a >= 'A' && a <= 'Z') a += 'a' - 'A';
            if (b >= 'A' && b <= 'Z') b += 'a' - 'A';
            if (a != b) break;
            ++j;
        }
        if (!needle[j]) return 1;
    }
    return 0;
}

/* ---- DMS (0x02) ---- */

unsigned qmi_dms_build_get_ids(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_DMS_GET_IDS);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_dms_parse_get_ids(const uint8_t *buf, unsigned len, struct QmiDmsIds *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x11u) {
            qmi_copy_ascii(out->imei, sizeof(out->imei), val, vlen);
            out->has_imei = qmi_is_digit_str(out->imei, 14u, 15u) ? 1u : 0u;
        } else if (tag == 0x12u) {
            qmi_copy_ascii(out->meid, sizeof(out->meid), val, vlen);
        } else if (tag == 0x13u) {
            qmi_copy_ascii(out->imei_sv, sizeof(out->imei_sv), val, vlen);
        }
    }
    return 1;
}

unsigned qmi_dms_build_get_op_mode(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_DMS_GET_OPERATING_MODE);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_dms_parse_get_op_mode_ex(const uint8_t *buf, unsigned len, uint8_t *mode,
                                 uint16_t *offline_reason, uint8_t *has_offline_reason,
                                 uint8_t *hw_restricted, uint8_t *has_hw_restricted,
                                 uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (has_offline_reason) *has_offline_reason = 0;
    if (has_hw_restricted) *has_hw_restricted = 0;
    if (offline_reason) *offline_reason = 0;
    if (hw_restricted) *hw_restricted = 0;
    if (!mode || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    int got_mode = 0;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 1u) {
            *mode = val[0];
            got_mode = 1;
        } else if (tag == 0x10u && vlen >= 1u) {
            if (offline_reason) {
                *offline_reason = vlen >= 2u ? qmi_get_le16(val) : (uint16_t)val[0];
            }
            if (has_offline_reason) *has_offline_reason = 1u;
        } else if (tag == 0x11u && vlen >= 1u) {
            if (hw_restricted) *hw_restricted = val[0];
            if (has_hw_restricted) *has_hw_restricted = 1u;
        }
    }
    return got_mode;
}

int qmi_dms_parse_get_op_mode(const uint8_t *buf, unsigned len, uint8_t *mode, uint16_t *err)
{
    return qmi_dms_parse_get_op_mode_ex(buf, len, mode, 0, 0, 0, 0, err);
}

unsigned qmi_dms_build_set_op_mode(uint8_t *buf, unsigned cap, uint16_t txn, uint8_t mode)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_DMS_SET_OPERATING_MODE);
    if (!off || !qmi_tlv_add_u8(buf, &off, cap, 0x01u, mode)) return 0;
    return qmi_msg_finish(buf, off);
}

unsigned qmi_dms_build_get_device_cap(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_DMS_GET_DEVICE_CAP);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_dms_parse_get_device_cap(const uint8_t *buf, unsigned len,
                                 uint32_t *max_tx, uint32_t *max_rx,
                                 uint8_t *data_cap, uint8_t *sim_cap,
                                 uint8_t *num_rats, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (max_tx) *max_tx = 0;
    if (max_rx) *max_rx = 0;
    if (data_cap) *data_cap = 0;
    if (sim_cap) *sim_cap = 0;
    if (num_rats) *num_rats = 0;
    if (!qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 10u) {
            if (max_tx) *max_tx = qmi_get_le32(val);
            if (max_rx) *max_rx = qmi_get_le32(val + 4);
            if (data_cap) *data_cap = val[8];
            if (sim_cap) *sim_cap = val[9];
            if (num_rats) *num_rats = vlen >= 11u ? val[10] : 0u;
            return 1;
        }
    }
    return 0;
}

unsigned qmi_dms_build_get_activation_state(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_DMS_GET_ACTIVATION_STATE);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_dms_parse_get_activation_state(const uint8_t *buf, unsigned len,
                                       uint16_t *act_state, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (act_state) *act_state = 0;
    if (!act_state || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 1u) {
            *act_state = vlen >= 2u ? qmi_get_le16(val) : (uint16_t)val[0];
            return 1;
        }
    }
    return 0;
}

unsigned qmi_dms_build_get_band_cap(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_DMS_GET_BAND_CAPABILITY);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_dms_parse_get_band_cap(const uint8_t *buf, unsigned len,
                               uint64_t *band_cap, uint64_t *lte_band_cap, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (band_cap) *band_cap = 0;
    if (lte_band_cap) *lte_band_cap = 0;
    if (!qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    int got = 0;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 8u) {
            if (band_cap) *band_cap = qmi_get_le64(val);
            got = 1;
        } else if (tag == 0x10u && vlen >= 8u) {
            if (lte_band_cap) *lte_band_cap = qmi_get_le64(val);
            got = 1;
        }
    }
    return got;
}

/* ---- UIM (0x0b) ---- */

unsigned qmi_uim_build_get_card_status(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_UIM_GET_CARD_STATUS);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_uim_parse_get_card_status(const uint8_t *buf, unsigned len,
                                  struct QmiUimCardInfo *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag != 0x10u || vlen < 9u) continue;
        uint16_t idx_gw_pri = qmi_get_le16(val);
        uint8_t num_slots = val[8];
        out->num_slots = num_slots;
        unsigned pos = 9u;
        int best_score = -1;
        for (unsigned s = 0; s < num_slots; ++s) {
            if (vlen - pos < 6u) return 0;
            uint8_t card_state = val[pos + 0];
            uint8_t err_code = val[pos + 4];
            uint8_t num_app = val[pos + 5];
            pos += 6u;
            if (s == 0 && best_score < 0) {
                out->card_state = card_state;
                out->error_code = err_code;
            }
            for (unsigned a = 0; a < num_app; ++a) {
                if (vlen - pos < 7u) return 0;
                uint8_t app_type = val[pos + 0];
                uint8_t app_state = val[pos + 1];
                uint8_t perso_state = val[pos + 2];
                uint8_t aid_len = val[pos + 6];
                pos += 7u;
                if (vlen - pos < (unsigned)aid_len + 7u) return 0;
                const uint8_t *aid_ptr = val + pos;
                pos += aid_len;
                uint8_t pin1_state = val[pos + 1];
                uint8_t pin1_retries = val[pos + 2];
                uint8_t puk1_retries = val[pos + 3];
                pos += 7u;
                int score = (s == 0 && a == 0) ? 1 : 0;
                if (idx_gw_pri != 0xffffu && s == (idx_gw_pri >> 8) && a == (idx_gw_pri & 0xffu)) {
                    score = (app_type == 2u || app_type == 1u) ? 5 : 4;
                } else if (idx_gw_pri != 0xffffu &&
                           s == (idx_gw_pri & 0xffu) && a == (idx_gw_pri >> 8) &&
                           (app_type == 2u || app_type == 1u)) {
                    score = 3;
                } else if (app_type == 2u || app_type == 1u) {
                    score = (app_state == 7u) ? 3 : 2;
                }
                if (score > best_score) {
                    best_score = score;
                    out->card_state = card_state;
                    out->error_code = err_code;
                    out->app_type = app_type;
                    out->app_state = app_state;
                    out->perso_state = perso_state;
                    out->pin1_state = pin1_state;
                    out->pin1_retries = pin1_retries;
                    out->puk1_retries = puk1_retries;
                    out->aid_len = aid_len <= sizeof(out->aid) ? aid_len : (uint8_t)sizeof(out->aid);
                    for (unsigned k = 0; k < out->aid_len; ++k) out->aid[k] = aid_ptr[k];
                }
            }
        }
        return 1;
    }
    return 0;
}

unsigned qmi_uim_build_get_slot_status(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_UIM_GET_SLOT_STATUS);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_uim_parse_get_slot_status(const uint8_t *buf, unsigned len,
                                  struct QmiUimSlotInfo *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag != 0x10u || vlen < 1u) continue;
        uint8_t n = val[0];
        out->num_slots = n;
        unsigned pos = 1u;
        int picked = 0;
        for (unsigned s = 0; s < n; ++s) {
            if (vlen - pos < 10u) return 0;
            uint32_t card_st = qmi_get_le32(val + pos);
            uint32_t slot_st = qmi_get_le32(val + pos + 4);
            uint8_t log_slot = val[pos + 8];
            uint8_t icc_len = val[pos + 9];
            pos += 10u;
            if (vlen - pos < icc_len) return 0;
            if (!picked || slot_st == 1u) {
                out->card_status = (uint8_t)card_st;
                out->slot_status = (uint8_t)slot_st;
                out->logical_slot = log_slot;
                out->iccid_len = icc_len <= sizeof(out->iccid_bcd) ? icc_len : (uint8_t)sizeof(out->iccid_bcd);
                for (unsigned k = 0; k < out->iccid_len; ++k) out->iccid_bcd[k] = val[pos + k];
                picked = 1;
                if (slot_st == 1u) break;
            }
            pos += icc_len;
        }
        return picked;
    }
    return 0;
}

unsigned qmi_uim_build_verify_pin(uint8_t *buf, unsigned cap, uint16_t txn,
                                  uint8_t session_type, const uint8_t *aid, uint8_t aid_len,
                                  uint8_t pin_id, const char *pin)
{
    if (!pin || aid_len > 32u) return 0;
    unsigned pin_len = 0;
    while (pin[pin_len] && pin_len < 16u) ++pin_len;
    if (!pin_len) return 0;
    uint8_t sess[34];
    sess[0] = session_type;
    sess[1] = aid_len;
    for (unsigned i = 0; i < aid_len; ++i) sess[2u + i] = aid ? aid[i] : 0;

    uint8_t info[18];
    info[0] = pin_id;
    info[1] = (uint8_t)pin_len;
    for (unsigned i = 0; i < pin_len; ++i) info[2u + i] = (uint8_t)pin[i];

    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_UIM_VERIFY_PIN);
    if (!off ||
        !qmi_tlv_add(buf, &off, cap, 0x01u, sess, (uint16_t)(2u + aid_len)) ||
        !qmi_tlv_add(buf, &off, cap, 0x02u, info, (uint16_t)(2u + pin_len)))
        return 0;
    return qmi_msg_finish(buf, off);
}

int qmi_uim_parse_verify_pin(const uint8_t *buf, unsigned len,
                             uint8_t *retries_left, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x10u && vlen >= 2u && retries_left)
            *retries_left = val[0];
    }
    return res == 0;
}

unsigned qmi_uim_build_read_transparent(uint8_t *buf, unsigned cap, uint16_t txn,
                                        uint8_t session_type, const uint8_t *aid, uint8_t aid_len,
                                        uint16_t file_id, const uint16_t *path, unsigned path_elems,
                                        uint16_t offset, uint16_t read_len)
{
    if (aid_len > 32u || path_elems > 8u || (path_elems && !path)) return 0;
    uint8_t sess[34];
    sess[0] = session_type;
    sess[1] = aid_len;
    for (unsigned i = 0; i < aid_len; ++i) sess[2u + i] = aid ? aid[i] : 0;

    uint8_t file_tlv[3 + 16];
    qmi_put_le16(file_tlv, file_id);
    file_tlv[2] = (uint8_t)(path_elems * 2u);
    for (unsigned i = 0; i < path_elems; ++i)
        qmi_put_le16(file_tlv + 3u + 2u * i, path[i]);

    uint8_t read_tlv[4];
    qmi_put_le16(read_tlv, offset);
    qmi_put_le16(read_tlv + 2, read_len);

    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_UIM_READ_TRANSPARENT);
    if (!off ||
        !qmi_tlv_add(buf, &off, cap, 0x01u, sess, (uint16_t)(2u + aid_len)) ||
        !qmi_tlv_add(buf, &off, cap, 0x02u, file_tlv, (uint16_t)(3u + path_elems * 2u)) ||
        !qmi_tlv_add(buf, &off, cap, 0x03u, read_tlv, 4u))
        return 0;
    return qmi_msg_finish(buf, off);
}

int qmi_uim_parse_read_transparent(const uint8_t *buf, unsigned len,
                                     uint8_t *out, unsigned out_cap, unsigned *out_len,
                                     uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !out_len || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    *out_len = 0;
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x11u && vlen >= 2u) {
            uint16_t clen = qmi_get_le16(val);
            if (clen > vlen - 2u || clen > out_cap) return 0;
            for (unsigned i = 0; i < clen; ++i) out[i] = val[2u + i];
            *out_len = clen;
            return 1;
        }
    }
    return 0;
}

int qmi_uim_decode_iccid(const uint8_t *raw, unsigned raw_len, char *out, unsigned out_cap)
{
    if (!raw || !out || !out_cap || !raw_len) return 0;
    unsigned pos = 0;
    for (unsigned i = 0; i < raw_len; ++i) {
        uint8_t lo = raw[i] & 0x0fu;
        uint8_t hi = (raw[i] >> 4) & 0x0fu;
        if (lo == 0x0fu) break;
        if (lo > 9u) { out[0] = 0; return 0; }
        if (pos + 1 >= out_cap) break;
        out[pos++] = (char)('0' + lo);
        if (hi == 0x0fu) break;
        if (hi > 9u) { out[0] = 0; return 0; }
        if (pos + 1 >= out_cap) break;
        out[pos++] = (char)('0' + hi);
    }
    out[pos] = 0;
    return pos >= 10u ? (int)pos : 0;
}

int qmi_uim_decode_imsi(const uint8_t *raw, unsigned raw_len, char *out, unsigned out_cap)
{
    if (!raw || !out || !out_cap || raw_len < 2u) return 0;
    unsigned byte_cnt = raw[0];
    if (byte_cnt == 0 || byte_cnt > raw_len - 1u || byte_cnt > 8u) {
        out[0] = 0;
        return 0;
    }
    unsigned pos = 0;
    uint8_t first = (raw[1] >> 4) & 0x0fu;
    if (first > 9u) { out[0] = 0; return 0; }
    if (pos + 1 < out_cap) out[pos++] = (char)('0' + first);
    for (unsigned i = 2u; i <= byte_cnt; ++i) {
        uint8_t lo = raw[i] & 0x0fu;
        uint8_t hi = (raw[i] >> 4) & 0x0fu;
        if (lo == 0x0fu) break;
        if (lo > 9u) { out[0] = 0; return 0; }
        if (pos + 1 < out_cap) out[pos++] = (char)('0' + lo);
        if (hi == 0x0fu) break;
        if (hi > 9u) { out[0] = 0; return 0; }
        if (pos + 1 < out_cap) out[pos++] = (char)('0' + hi);
    }
    out[pos] = 0;
    return pos >= 6u ? (int)pos : 0;
}

int qmi_uim_extract_mcc_mnc(const char *imsi, uint8_t ad_mnc_len,
                            char mcc_out[4], char mnc_out[4], uint8_t *mnc_len_out)
{
    if (!imsi || !mcc_out || !mnc_out) return 0;
    unsigned len = 0;
    while (imsi[len]) ++len;
    if (len < 6u) return 0;
    for (unsigned i = 0; i < 3u; ++i) {
        if (imsi[i] < '0' || imsi[i] > '9') return 0;
        mcc_out[i] = imsi[i];
    }
    mcc_out[3] = 0;

    uint8_t mnc_len = (ad_mnc_len == 2u || ad_mnc_len == 3u) ? ad_mnc_len : 0u;
    if (!mnc_len) {
        unsigned mcc_val = (unsigned)(mcc_out[0] - '0') * 100u +
                           (unsigned)(mcc_out[1] - '0') * 10u +
                           (unsigned)(mcc_out[2] - '0');
        mnc_len = ((mcc_val >= 310u && mcc_val <= 316u) || mcc_val == 302u) ? 3u : 2u;
    }
    if (len < 3u + mnc_len) return 0;
    for (unsigned i = 0; i < mnc_len; ++i) {
        char c = imsi[3u + i];
        if (c < '0' || c > '9') return 0;
        mnc_out[i] = c;
    }
    mnc_out[mnc_len] = 0;
    if (mnc_len_out) *mnc_len_out = mnc_len;
    return 1;
}

/* ---- PDC (0x24) ---- */

unsigned qmi_pdc_build_ind_register(uint8_t *buf, unsigned cap, uint16_t txn, uint8_t reg_mask)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_PDC_IND_REGISTER);
    if (!off || !qmi_tlv_add_u8(buf, &off, cap, 0x10u, reg_mask)) return 0;
    return qmi_msg_finish(buf, off);
}

unsigned qmi_pdc_build_list_configs(uint8_t *buf, unsigned cap, uint16_t txn,
                                    uint8_t config_type, uint32_t token)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_PDC_LIST_CONFIGS);
    if (!off ||
        !qmi_tlv_add_u32(buf, &off, cap, 0x10u, token) ||
        !qmi_tlv_add_u32(buf, &off, cap, 0x11u, (uint32_t)config_type))
        return 0;
    return qmi_msg_finish(buf, off);
}

static int pdc_validate_config_list(const uint8_t *val, unsigned vlen, unsigned type_width)
{
    if (!val || vlen < 1u) return 0;
    unsigned n = val[0], pos = 1u;
    for (unsigned i = 0; i < n; ++i) {
        if (pos + type_width + 1u > vlen) return 0;
        unsigned idlen = val[pos + type_width];
        pos += type_width + 1u;
        if (idlen > vlen - pos) return 0;
        pos += idlen;
    }
    return pos == vlen;
}

static void pdc_decode_config_list(const uint8_t *val, unsigned vlen, unsigned type_width,
                                   struct QmiPdcListResult *out)
{
    unsigned n = val[0], pos = 1u;
    for (unsigned i = 0; i < n && pos + type_width + 1u <= vlen; ++i) {
        uint8_t ctype = val[pos];
        uint8_t idlen = val[pos + type_width];
        pos += type_width + 1u;
        if (idlen > vlen - pos) break;
        if (out->count < 32u) {
            struct QmiPdcConfigEntry *e = &out->items[out->count++];
            e->config_type = ctype;
            e->id_len = idlen <= sizeof(e->id) ? idlen : (uint8_t)sizeof(e->id);
            for (unsigned k = 0; k < e->id_len; ++k) e->id[k] = val[pos + k];
        }
        pos += idlen;
    }
}

int qmi_pdc_parse_list_configs_ind(const uint8_t *buf, unsigned len,
                                   struct QmiPdcListResult *out)
{
    uint8_t cntl = 0;
    uint16_t msg_id = 0;
    if (!out || !qmi_msg_parse_header(buf, len, &cntl, 0, &msg_id, 0) ||
        cntl != QMI_CNTL_INDICATION || msg_id != QMI_PDC_LIST_CONFIGS)
        return 0;
    memset(out, 0, sizeof(*out));
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    int got_err = 0;
    const uint8_t *v11 = 0, *v12 = 0;
    unsigned len11 = 0, len12 = 0;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 2u) {
            out->ind_error = qmi_get_le16(val);
            got_err = 1;
        } else if (tag == 0x02u && vlen >= 4u) {
            uint16_t res = qmi_get_le16(val);
            out->ind_error = res ? qmi_get_le16(val + 2u) : 0u;
            got_err = 1;
        } else if (tag == 0x10u && vlen == 4u) {
            out->token = qmi_get_le32(val);
        } else if (tag == 0x11u) {
            v11 = val; len11 = vlen;
        } else if (tag == 0x12u) {
            v12 = val; len12 = vlen;
        }
    }
    /* Real SM6225 QMI PDC uses 0x11=more_indications(u8), 0x12=configs(u32 type + id).
     * Support legacy synthetic 0x11=configs, 0x12=more fallback cleanly. */
    unsigned w12 = pdc_validate_config_list(v12, len12, 4u) ? 4u
                 : (pdc_validate_config_list(v12, len12, 1u) ? 1u : 0u);
    unsigned w11 = pdc_validate_config_list(v11, len11, 4u) ? 4u
                 : (pdc_validate_config_list(v11, len11, 1u) ? 1u : 0u);
    if (w12 && (len12 > 1u || !w11 || len11 == 1u)) {
        pdc_decode_config_list(v12, len12, w12, out);
        if (v11 && len11 >= 1u) out->more_indications = v11[0];
    } else if (w11) {
        pdc_decode_config_list(v11, len11, w11, out);
        if (v12 && len12 >= 1u) out->more_indications = v12[0];
    }
    return got_err || out->count > 0 || w12 || w11;
}

unsigned qmi_pdc_build_get_selected_config(uint8_t *buf, unsigned cap, uint16_t txn,
                                           uint8_t config_type, uint32_t token)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_PDC_GET_SELECTED_CONFIG);
    if (!off ||
        !qmi_tlv_add_u32(buf, &off, cap, 0x01u, (uint32_t)config_type) ||
        !qmi_tlv_add_u32(buf, &off, cap, 0x10u, token))
        return 0;
    return qmi_msg_finish(buf, off);
}

static int pdc_parse_selected_tlvs(const uint8_t *buf, unsigned len,
                                   struct QmiPdcSelectedResult *out)
{
    memset(out, 0, sizeof(*out));
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    int got_err = 0;
    const uint8_t *v10 = 0, *v11 = 0, *v12 = 0;
    unsigned l10 = 0, l11 = 0, l12 = 0;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 2u) {
            out->ind_error = qmi_get_le16(val);
            got_err = 1;
        } else if (tag == 0x02u && vlen >= 4u) {
            uint16_t res = qmi_get_le16(val);
            out->ind_error = res ? qmi_get_le16(val + 2u) : 0u;
            got_err = 1;
        } else if (tag == 0x10u && vlen > 0u) {
            v10 = val; l10 = vlen;
        } else if (tag == 0x11u && vlen > 0u) {
            v11 = val; l11 = vlen;
        } else if (tag == 0x12u && vlen > 0u) {
            v12 = val; l12 = vlen;
        }
    }
    const uint8_t *act = 0, *pend = 0;
    unsigned act_len = 0, pend_len = 0;
    if (v10 && v12) {
        out->token = l10 == 4u ? qmi_get_le32(v10) : 0u;
        act = v11; act_len = l11;
        pend = v12; pend_len = l12;
    } else if (v10) {
        act = v10; act_len = l10;
        pend = v11; pend_len = l11;
    } else {
        act = v11; act_len = l11;
        pend = v12; pend_len = l12;
    }
    if (act && act_len > 0u) {
        out->active_len = act_len <= sizeof(out->active_id) ? (uint8_t)act_len : (uint8_t)sizeof(out->active_id);
        for (unsigned k = 0; k < out->active_len; ++k) out->active_id[k] = act[k];
    }
    if (pend && pend_len > 0u) {
        out->pending_len = pend_len <= sizeof(out->pending_id) ? (uint8_t)pend_len : (uint8_t)sizeof(out->pending_id);
        for (unsigned k = 0; k < out->pending_len; ++k) out->pending_id[k] = pend[k];
    }
    return got_err || out->active_len > 0 || out->pending_len > 0;
}

int qmi_pdc_parse_get_selected_config_ind(const uint8_t *buf, unsigned len,
                                          struct QmiPdcSelectedResult *out)
{
    uint8_t cntl = 0;
    uint16_t msg_id = 0;
    if (!out || !qmi_msg_parse_header(buf, len, &cntl, 0, &msg_id, 0) ||
        cntl != QMI_CNTL_INDICATION || msg_id != QMI_PDC_GET_SELECTED_CONFIG)
        return 0;
    return pdc_parse_selected_tlvs(buf, len, out);
}

unsigned qmi_pdc_build_get_config_info(uint8_t *buf, unsigned cap, uint16_t txn,
                                       uint8_t config_type, const uint8_t *id, uint8_t id_len,
                                       uint32_t token)
{
    if (!id || !id_len || id_len > 32u) return 0;
    uint8_t spec[37];
    qmi_put_le32(spec, (uint32_t)config_type);
    spec[4] = id_len;
    for (unsigned i = 0; i < id_len; ++i) spec[5u + i] = id[i];
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_PDC_GET_CONFIG_INFO);
    if (!off ||
        !qmi_tlv_add(buf, &off, cap, 0x01u, spec, (uint16_t)(5u + id_len)) ||
        !qmi_tlv_add_u32(buf, &off, cap, 0x10u, token))
        return 0;
    return qmi_msg_finish(buf, off);
}

int qmi_pdc_parse_get_config_info_ind(const uint8_t *buf, unsigned len,
                                      struct QmiPdcConfigInfoResult *out)
{
    uint8_t cntl = 0;
    uint16_t msg_id = 0;
    if (!out || !qmi_msg_parse_header(buf, len, &cntl, 0, &msg_id, 0) ||
        cntl != QMI_CNTL_INDICATION || msg_id != QMI_PDC_GET_CONFIG_INFO)
        return 0;
    memset(out, 0, sizeof(*out));
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    int got_err = 0;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 2u) {
            out->ind_error = qmi_get_le16(val);
            got_err = 1;
        } else if (tag == 0x02u && vlen >= 4u) {
            uint16_t res = qmi_get_le16(val);
            out->ind_error = res ? qmi_get_le16(val + 2u) : 0u;
            got_err = 1;
        } else if (tag == 0x10u && vlen == 4u) {
            out->token = qmi_get_le32(val);
        } else if (tag == 0x11u && vlen == 4u) {
            out->version = qmi_get_le32(val);
        } else if (tag == 0x12u) {
            qmi_copy_ascii(out->description, sizeof(out->description), val, vlen);
        } else if (tag == 0x13u && vlen == 4u) {
            out->size = qmi_get_le32(val);
        }
    }
    return got_err;
}

/* ---- NAS (0x03) ---- */

unsigned qmi_nas_build_set_sys_sel_pref(uint8_t *buf, unsigned cap, uint16_t txn,
                                        uint16_t mode_pref, uint8_t permanent)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_NAS_SET_SYS_SEL_PREF);
    if (!off ||
        !qmi_tlv_add_u16(buf, &off, cap, 0x11u, mode_pref) ||
        !qmi_tlv_add_u8(buf, &off, cap, 0x17u, permanent ? 1u : 0u))
        return 0;
    return qmi_msg_finish(buf, off);
}

unsigned qmi_nas_build_get_serving_system(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_NAS_GET_SERVING_SYSTEM);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_nas_parse_serving_system(const uint8_t *buf, unsigned len,
                                 struct QmiNasServingInfo *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    int got = 0;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 5u) {
            out->reg_state = val[0];
            /* QMI CS/PS attach state: 0=unknown, 1=attached, 2=detached. */
            out->cs_attached = (val[1] == 1u) ? 1u : 0u;
            out->ps_attached = (val[2] == 1u) ? 1u : 0u;
            out->selected_net = val[3];
            uint8_t n = val[4];
            if (5u + n > vlen) return 0;
            out->num_radio_if = n <= sizeof(out->radio_if) ? n : (uint8_t)sizeof(out->radio_if);
            for (unsigned i = 0; i < out->num_radio_if; ++i)
                out->radio_if[i] = val[5u + i];
            got = 1;
        } else if (tag == 0x10u && vlen >= 1u) {
            /* QMI roaming_indicator: 0 = roaming, 1 = home, 2 = flash. */
            out->roaming = val[0] == 0u ? 1u : 0u;
        } else if (tag == 0x12u && vlen >= 5u) {
            out->mcc = qmi_get_le16(val);
            out->mnc = qmi_get_le16(val + 2);
            out->has_plmn = 1;
            uint8_t dlen = val[4];
            if (dlen > vlen - 5u) return 0;
            qmi_decode_plmn_desc(out->desc, sizeof(out->desc), val + 5u, dlen);
        } else if ((tag == 0x1Au || tag == 0x26u) && vlen >= 1u) {
            out->mnc_pcs_digit = val[0];
        }
    }
    return got;
}

unsigned qmi_nas_build_get_signal_info(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_NAS_GET_SIGNAL_INFO);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_nas_parse_signal_info(const uint8_t *buf, unsigned len,
                              struct QmiNasSignalInfo *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x14u && vlen >= 6u) {
            out->has_lte = 1;
            out->lte_rssi = (int8_t)val[0];
            out->lte_rsrq = (int8_t)val[1];
            out->lte_rsrp = (int16_t)qmi_get_le16(val + 2);
            out->lte_snr = (int16_t)qmi_get_le16(val + 4);
        }
    }
    return out->has_lte;
}

unsigned qmi_nas_build_get_signal_strength(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_NAS_GET_SIGNAL_STRENGTH);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_nas_parse_signal_strength(const uint8_t *buf, unsigned len,
                                  struct QmiNasSignalInfo *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 2u) {
            out->has_generic = 1;
            out->generic_rssi = (int8_t)val[0];
            out->generic_radio_if = val[1];
            return 1;
        }
    }
    return 0;
}

static uint16_t qmi_nas_map_lte_band(uint16_t b)
{
    if (b >= 120u && b <= 133u) return (uint16_t)(b - 119u); /* EUTRAN 1..14 */
    if (b >= 135u && b <= 142u) return (uint16_t)(b - 102u); /* EUTRAN 33..40 */
    if (b >= 143u && b <= 146u) return (uint16_t)(b - 125u); /* EUTRAN 18..21 */
    if (b >= 149u && b <= 151u) return (uint16_t)(b - 108u); /* EUTRAN 41..43 */
    if (b >= 155u && b <= 157u) return (uint16_t)(b - 30u);  /* EUTRAN 125..127 */
    if (b >= 158u && b <= 160u) return (uint16_t)(b - 130u); /* EUTRAN 28..30 */
    switch (b) {
    case 134u: return 17u;
    case 147u: return 24u;
    case 148u: return 25u;
    case 152u: return 23u;
    case 153u: return 26u;
    case 154u: return 32u;
    case 161u: return 66u;
    case 162u: return 250u;
    case 163u: return 46u;
    case 164u: return 27u;
    case 165u: return 31u;
    case 166u: return 47u;
    case 167u: return 48u;
    case 168u: return 71u;
    default: return 0u;
    }
}

static uint8_t qmi_nas_dl_bw_tenths(uint32_t dl_bw)
{
    static const uint8_t map[6] = {14u, 30u, 50u, 100u, 150u, 200u};
    return dl_bw < 6u ? map[dl_bw] : 0u;
}

static void nas_extract_band_list(const uint8_t *val, unsigned vlen, int ext32,
                                  struct QmiNasRfBandInfo *out)
{
    unsigned elem_sz = ext32 ? 7u : 5u;
    if (!val || vlen < 1u) return;
    unsigned n = val[0];
    if (n == 0u || (vlen - 1u) / elem_sz < n) return;
    int picked = 0;
    for (unsigned i = 0; i < n; ++i) {
        const uint8_t *e = val + 1u + i * elem_sz;
        uint8_t rif = e[0];
        uint16_t band = qmi_get_le16(e + 1u);
        uint32_t chan = ext32 ? qmi_get_le32(e + 3u) : (uint32_t)qmi_get_le16(e + 3u);
        if (!picked || rif == QMI_NAS_RADIO_IF_LTE) {
            out->valid = 1u;
            out->radio_if = rif;
            out->qmi_band = band;
            out->lte_band = (rif == QMI_NAS_RADIO_IF_LTE) ? qmi_nas_map_lte_band(band) : 0u;
            out->active_channel = chan;
            picked = 1;
            if (rif == QMI_NAS_RADIO_IF_LTE) break;
        }
    }
}

unsigned qmi_nas_build_get_rf_band_info(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_NAS_GET_RF_BAND_INFO);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_nas_parse_rf_band_info(const uint8_t *buf, unsigned len,
                               struct QmiNasRfBandInfo *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;

    const uint8_t *v01 = 0, *v11 = 0, *v12 = 0;
    unsigned l01 = 0, l11 = 0, l12 = 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u) { v01 = val; l01 = vlen; }
        else if (tag == 0x11u) { v11 = val; l11 = vlen; }
        else if (tag == 0x12u) { v12 = val; l12 = vlen; }
    }

    nas_extract_band_list(v01, l01, 0, out);
    nas_extract_band_list(v11, l11, 1, out);

    if (v12 && l12 >= 1u) {
        unsigned n = v12[0];
        if (n > 0u && (l12 - 1u) / 5u >= n) {
            uint8_t want_rif = out->valid ? out->radio_if : QMI_NAS_RADIO_IF_LTE;
            for (unsigned i = 0; i < n; ++i) {
                const uint8_t *bw = v12 + 1u + i * 5u;
                uint8_t rif = bw[0];
                uint32_t dl_bw = qmi_get_le32(bw + 1u);
                if (!out->has_bandwidth || rif == want_rif || rif == QMI_NAS_RADIO_IF_LTE) {
                    out->has_bandwidth = 1u;
                    out->dl_bw_enum = (uint8_t)(dl_bw & 0xffu);
                    out->dl_bw_mhz_tenths = qmi_nas_dl_bw_tenths(dl_bw);
                    if (rif == want_rif || rif == QMI_NAS_RADIO_IF_LTE) break;
                }
            }
        }
    }
    return out->valid;
}

/* ---- WDS (0x01) ---- */

unsigned qmi_wds_build_bind_mux_data_port(uint8_t *buf, unsigned cap, uint16_t txn,
                                          uint32_t ep_type, uint32_t iface_id,
                                          uint8_t mux_id, uint32_t client_type)
{
    uint8_t ep[8];
    qmi_put_le32(ep, ep_type);
    qmi_put_le32(ep + 4, iface_id);
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDS_BIND_MUX_DATA_PORT);
    if (!off ||
        !qmi_tlv_add(buf, &off, cap, 0x10u, ep, 8u) ||
        !qmi_tlv_add_u8(buf, &off, cap, 0x11u, mux_id) ||
        !qmi_tlv_add_u32(buf, &off, cap, 0x13u, client_type))
        return 0;
    return qmi_msg_finish(buf, off);
}

unsigned qmi_wds_build_set_ip_family(uint8_t *buf, unsigned cap, uint16_t txn, uint8_t ip_family)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDS_SET_CLIENT_IP_FAMILY);
    if (!off || !qmi_tlv_add_u8(buf, &off, cap, 0x01u, ip_family)) return 0;
    return qmi_msg_finish(buf, off);
}

unsigned qmi_wds_build_start_network(uint8_t *buf, unsigned cap, uint16_t txn,
                                     const char *apn, uint8_t ip_family)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDS_START_NETWORK_INTERFACE);
    if (!off) return 0;
    if (apn && apn[0]) {
        unsigned alen = 0;
        while (apn[alen] && alen < 63u) ++alen;
        if (!qmi_tlv_add(buf, &off, cap, 0x14u, apn, (uint16_t)alen)) return 0;
    }
    if (ip_family == QMI_WDS_IP_FAMILY_IPV4 || ip_family == QMI_WDS_IP_FAMILY_IPV6 ||
        ip_family == QMI_WDS_IP_FAMILY_UNSPECIFIED) {
        if (!qmi_tlv_add_u8(buf, &off, cap, 0x19u, ip_family)) return 0;
    }
    return qmi_msg_finish(buf, off);
}

int qmi_wds_parse_start_network(const uint8_t *buf, unsigned len,
                                uint32_t *pkt_handle, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen == 4u) {
            if (pkt_handle) *pkt_handle = qmi_get_le32(val);
            return 1;
        }
    }
    return 0;
}

unsigned qmi_wds_build_stop_network(uint8_t *buf, unsigned cap, uint16_t txn, uint32_t pkt_handle)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDS_STOP_NETWORK_INTERFACE);
    if (!off || !qmi_tlv_add_u32(buf, &off, cap, 0x01u, pkt_handle)) return 0;
    return qmi_msg_finish(buf, off);
}

unsigned qmi_wds_build_get_current_settings(uint8_t *buf, unsigned cap, uint16_t txn,
                                            uint32_t requested_mask)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDS_GET_CURRENT_SETTINGS);
    if (!off || !qmi_tlv_add_u32(buf, &off, cap, 0x10u, requested_mask)) return 0;
    return qmi_msg_finish(buf, off);
}

int qmi_wds_parse_current_settings(const uint8_t *buf, unsigned len,
                                   struct QmiWdsSettings *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;
    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        switch (tag) {
        case 0x15u:
            if (vlen == 4u) { out->ipv4_dns1 = qmi_get_le32(val); out->has_ipv4_dns1 = 1; }
            break;
        case 0x16u:
            if (vlen == 4u) { out->ipv4_dns2 = qmi_get_le32(val); out->has_ipv4_dns2 = 1; }
            break;
        case 0x1Eu:
            if (vlen == 4u) { out->ipv4_addr = qmi_get_le32(val); out->has_ipv4_addr = 1; }
            break;
        case 0x20u:
            if (vlen == 4u) { out->ipv4_gw = qmi_get_le32(val); out->has_ipv4_gw = 1; }
            break;
        case 0x21u:
            if (vlen == 4u) { out->ipv4_mask = qmi_get_le32(val); out->has_ipv4_mask = 1; }
            break;
        case 0x25u:
            if (vlen >= 17u) {
                for (unsigned i = 0; i < 16u; ++i) out->ipv6_addr[i] = val[i];
                out->ipv6_prefix_len = val[16];
                out->has_ipv6_addr = 1;
            }
            break;
        case 0x26u:
            if (vlen >= 17u) {
                for (unsigned i = 0; i < 16u; ++i) out->ipv6_gw[i] = val[i];
                out->ipv6_gw_prefix_len = val[16];
                out->has_ipv6_gw = 1;
            }
            break;
        case 0x27u:
            if (vlen >= 16u) {
                for (unsigned i = 0; i < 16u; ++i) out->ipv6_dns1[i] = val[i];
                out->has_ipv6_dns1 = 1;
            }
            break;
        case 0x28u:
            if (vlen >= 16u) {
                for (unsigned i = 0; i < 16u; ++i) out->ipv6_dns2[i] = val[i];
                out->has_ipv6_dns2 = 1;
            }
            break;
        case 0x29u:
            if (vlen == 4u) { out->mtu = qmi_get_le32(val); out->has_mtu = 1; }
            break;
        case 0x2Fu:
            /* Operator Reserved PCO: if >= 18 bytes and starts with valid 3GPP MCC/MNC + container,
             * scan for 12-byte PREF64 / NAT64 prefix if present; otherwise CLAT uses RFC 7050. */
            if (vlen >= 19u) {
                uint16_t pco_len = qmi_get_le16(val + 5u);
                if (pco_len >= 12u && 7u + pco_len <= vlen) {
                    const uint8_t *p = val + 7u;
                    /* Accept explicit 12-byte /96 prefix when operator PCO provides it. */
                    if (pco_len == 12u && (p[0] != 0 || p[1] != 0)) {
                        for (unsigned i = 0; i < 12u; ++i) out->pco_nat64_prefix[i] = p[i];
                        out->has_pco_nat64 = 1;
                    }
                }
            }
            break;
        default:
            break;
        }
    }
    return 1;
}

unsigned qmi_wds_build_get_channel_rate(uint8_t *buf, unsigned cap, uint16_t txn)
{
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_WDS_GET_CURRENT_CHANNEL_RATE);
    return off ? qmi_msg_finish(buf, off) : 0;
}

int qmi_wds_parse_channel_rate(const uint8_t *buf, unsigned len,
                               struct QmiWdsChannelRate *out, uint16_t *err)
{
    uint16_t res = 1, e = 0xffffu;
    if (!out || !qmi_parse_result_tlv(buf, len, &res, &e)) return 0;
    if (err) *err = e;
    memset(out, 0, sizeof(*out));
    if (res != 0) return 0;

    unsigned off = 7u;
    uint8_t tag;
    uint16_t vlen;
    const uint8_t *val;
    while (qmi_tlv_next(buf, len, &off, &tag, &vlen, &val)) {
        if (tag == 0x01u && vlen >= 8u) {
            out->cur_tx_bps = qmi_get_le32(val + 0u);
            out->cur_rx_bps = qmi_get_le32(val + 4u);
            if (vlen >= 16u) {
                out->max_tx_bps = qmi_get_le32(val + 8u);
                out->max_rx_bps = qmi_get_le32(val + 12u);
            }
            out->valid = 1u;
            return 1;
        }
    }
    return 0;
}

/* Default/max cellular bearer MTU on T-Mobile LTE GTP-U path. */
#define QMI_CELL_MAX_MTU 1420u

/* ---- Cellular QMI Control Plane State Machine ---- */

struct QmiSvcEndpoint {
    uint8_t up;
    uint32_t node;
    uint32_t port;
    uint32_t instance;
};

struct QmiTxnWait {
    uint8_t waiting;
    uint16_t txn;
    uint16_t msg_id;
    unsigned long sent_ms;
};

struct WdsClientState {
    uint8_t ip_family; /* 6 or 4 */
    uint16_t local_port;
    uint8_t mux_bound;
    uint8_t ip_pref_set;
    uint8_t active;
    uint8_t stop_requested;
    uint8_t permanent_fail;
    uint8_t settings_ok;
    uint32_t pkt_handle;
    unsigned long retry_ms;
    struct QmiTxnWait wait;
};

static struct {
    struct FgCellQmiStatus st;
    FgQmiSendFn send_fn;
    FgQmiLookupFn lookup_fn;
    void (*log_fn)(const char *, unsigned long);

    struct QmiSvcEndpoint dms, uim, pdc, nas, wds;
    uint16_t next_txn;

    uint32_t mux_ep_type;
    uint32_t mux_iface_id;
    char pin[16];

    /* DMS state */
    struct QmiTxnWait dms_wait;
    uint8_t dms_ids_done;
    uint8_t resting; /* the screen is off: fg_cell_qmi_set_rest */
    uint8_t wifi; /* Wi-Fi is joined and has an address: fg_cell_qmi_set_wifi */
    uint8_t parked; /* the data sessions are given up for now: cell_tick_park */
    uint8_t park_timing;
    unsigned long park_since_ms;
    uint8_t dms_mode_known;
    uint8_t dms_we_onlined;
    uint8_t dms_last_target;
    uint8_t dms_lpm_rejected;
    uint8_t dms_mpm_rejected;
    uint8_t dms_online_fails;
    uint16_t dms_last_err;
    uint16_t dms_offline_reason;
    uint8_t dms_offline_reason_valid;
    uint8_t dms_hw_restricted;
    uint8_t dms_hw_restricted_valid;
    uint8_t dms_set_mask;
    uint8_t dms_cap_done;
    uint8_t dms_act_done;
    uint8_t dms_band_done;
    uint8_t dms_has_cap;
    uint8_t dms_has_act;
    uint8_t dms_has_band;
    uint8_t dms_data_cap;
    uint8_t dms_sim_cap;
    uint8_t dms_num_rats;
    uint16_t dms_act_state;
    uint64_t dms_band_cap;
    uint64_t dms_lte_bands;
    unsigned long dms_retry_ms;
    unsigned long dms_mode_ms;

    /* UIM state */
    struct QmiTxnWait uim_wait;
    uint8_t uim_slot_done;
    uint8_t uim_card_known;
    uint8_t uim_iccid_done;
    uint8_t uim_imsi_done;
    uint8_t uim_ad_done;
    uint8_t uim_pin_tried;
    uint8_t uim_imsi_tried;
    uint8_t uim_pending_file;
    uint8_t uim_ad_mnc_len;
    uint8_t uim_app_type;
    uint8_t uim_app_state;
    uint8_t uim_perso_state;
    uint8_t uim_error_code;
    uint8_t uim_aid_len;
    uint8_t uim_aid[32];
    unsigned long uim_retry_ms;
    unsigned long uim_status_ms;

    /* PDC state */
    struct QmiTxnWait pdc_wait;
    uint8_t pdc_ind_reg_done;
    uint8_t pdc_sel_req_done;
    uint8_t pdc_sel_ind_done;
    uint8_t pdc_sel_mode;
    uint8_t pdc_sel_ok_rsp;
    uint8_t pdc_info_req_done;
    uint8_t pdc_info_mode;
    uint8_t pdc_info_done;
    uint8_t pdc_list_req_done;
    uint8_t pdc_list_ind_done;
    uint8_t pdc_list_mode;
    uint8_t pdc_list_ok_rsp;
    uint8_t pdc_plat_tried;
    uint8_t pdc_multi_retried;
    uint8_t pdc_used_u32;
    uint16_t pdc_last_err;
    uint16_t pdc_sel_err;
    uint16_t pdc_hw_sel_err;
    uint8_t pdc_query_type;
    uint8_t pdc_sw_pend_ok;
    uint8_t pdc_hw_sel_req_done;
    uint8_t pdc_hw_sel_ind_done;
    uint8_t pdc_hw_sel_mode;
    uint8_t pdc_hw_selected_ok;
    uint8_t pdc_hw_pend_ok;
    uint8_t pdc_hw_configs_seen;
    uint8_t pdc_sel_id_len;
    uint8_t pdc_sel_id[32];
    uint8_t pdc_listed_count;
    uint8_t pdc_listed_cursor;
    struct QmiPdcConfigEntry pdc_listed[32];
    uint32_t pdc_token;
    unsigned long pdc_retry_ms;
    unsigned long pdc_sel_deadline_ms;
    unsigned long pdc_list_deadline_ms;
    unsigned long pdc_hw_sel_deadline_ms;

    /* NAS state */
    struct QmiTxnWait nas_wait;
    uint8_t nas_pref_set;
    unsigned long nas_srv_ms;
    unsigned long nas_sig_ms;
    unsigned long nas_band_ms;

    /* WDS dual clients (v6 + v4) */
    struct WdsClientState wds_c[2];
    unsigned long wds_rate_ms;

    uint8_t ipa_clk_voted;
    unsigned long ipa_clk_retry_ms;

    uint8_t tx_buf[256];
} cell;

static uint32_t qmi_bearer_gen = 1u;
static uint8_t cell_modem_resetting;

static void cell_bump_bearer_gen(void)
{
    if (++qmi_bearer_gen == 0u) qmi_bearer_gen = 1u;
}

#ifdef FOGONA_RADIO
static uint8_t qmi_handoff_pub_valid;
static uint64_t qmi_last_handoff_sig;
static unsigned long qmi_last_handoff_ms;
#endif

static void cell_log(const char *msg, unsigned long detail)
{
    if (cell.log_fn) cell.log_fn(msg, detail);
}

static uint16_t cell_alloc_txn(void)
{
    uint16_t t = ++cell.next_txn;
    if (!t) t = ++cell.next_txn;
    return t;
}

static int cell_send(unsigned src_port, const struct QmiSvcEndpoint *ep,
                     struct QmiTxnWait *wait, const uint8_t *pkt, unsigned len,
                     unsigned long now_ms)
{
    if (!ep->up || !len || !cell.send_fn) return 0;
    if (wait) {
        wait->waiting = 1;
        wait->txn = qmi_get_le16(pkt + 1);
        wait->msg_id = qmi_get_le16(pkt + 3);
        wait->sent_ms = now_ms;
    }
    if (!cell.send_fn(src_port, ep->node, ep->port, pkt, len)) {
        if (wait) wait->waiting = 0;
        return 0;
    }
    ++cell.st.qmi_tx_count;
    return 1;
}

static uint8_t cell_compute_bars(uint8_t registered, int16_t rsrp_dbm, int16_t rssi_dbm)
{
    if (registered != 1u) return 0;
    if (rsrp_dbm < 0 && rsrp_dbm >= -140) {
        if (rsrp_dbm >= -85) return 4u;
        if (rsrp_dbm >= -95) return 3u;
        if (rsrp_dbm >= -105) return 2u;
        if (rsrp_dbm >= -115) return 1u;
        return 0u;
    }
    if (rssi_dbm < 0 && rssi_dbm >= -120) {
        if (rssi_dbm >= -65) return 4u;
        if (rssi_dbm >= -75) return 3u;
        if (rssi_dbm >= -85) return 2u;
        if (rssi_dbm >= -95) return 1u;
    }
    return 0u;
}

static void cell_update_state(void)
{
    if (cell_modem_resetting) {
        cell.st.state = FG_CELL_STATE_ERROR;
    } else if (cell.st.wds_up != 0) {
        cell.st.state = FG_CELL_STATE_ONLINE;
    } else if (cell.st.probe_only || cell.st.enabled == 2u) {
        cell.st.state = (cell.dms.up || cell.uim.up || cell.nas.up)
                        ? FG_CELL_STATE_PROBING : FG_CELL_STATE_IDLE;
    } else if (cell.st.enabled == 0u) {
        cell.st.state = FG_CELL_STATE_IDLE;
    } else if (cell.st.sim_state == FG_SIM_PIN_REQUIRED) {
        cell.st.state = FG_CELL_STATE_PIN_WAIT;
    } else if (cell.st.sim_state == FG_SIM_PUK_OR_BLOCKED || cell.st.sim_state == FG_SIM_ERROR) {
        cell.st.state = FG_CELL_STATE_ERROR;
    } else if (cell.st.nas_registered == 1u && cell.st.ps_attached) {
        cell.st.state = FG_CELL_STATE_CONNECTING;
    } else {
        cell.st.state = FG_CELL_STATE_ATTACHING;
    }
    cell.st.signal_bars = cell_compute_bars(cell.st.nas_registered, cell.st.rsrp_dbm, cell.st.rssi_dbm);
}

static void cell_clear_rf_band(void)
{
    cell.st.rf_band_valid = 0;
    cell.st.lte_band = 0;
    cell.st.lte_qmi_band = 0;
    cell.st.lte_earfcn = 0;
    cell.st.lte_dl_bw_tenths = 0;
}

static void cell_clear_chan_rate(void)
{
    cell.st.chan_rate_valid = 0;
    cell.st.wds_cur_tx_bps = 0;
    cell.st.wds_cur_rx_bps = 0;
    cell.st.wds_max_tx_bps = 0;
    cell.st.wds_max_rx_bps = 0;
    cell.wds_rate_ms = 0;
}

static void cell_clear_wds_addresses(int clear_v4, int clear_v6)
{
    if (clear_v4) {
        cell.st.wds_up &= ~1u;
        cell.st.ipv4_addr = 0;
        cell.st.ipv4_gw = 0;
        cell.st.ipv4_dns1 = 0;
        cell.st.ipv4_dns2 = 0;
    }
    if (clear_v6) {
        cell.st.wds_up &= ~2u;
        cell.st.ipv6_prefix_len = 0;
        cell.st.pco_nat64_valid = 0;
        memset(cell.st.ipv6_addr, 0, sizeof(cell.st.ipv6_addr));
        memset(cell.st.ipv6_gw, 0, sizeof(cell.st.ipv6_gw));
        memset(cell.st.ipv6_dns1, 0, sizeof(cell.st.ipv6_dns1));
        memset(cell.st.ipv6_dns2, 0, sizeof(cell.st.ipv6_dns2));
        memset(cell.st.pco_nat64_prefix, 0, sizeof(cell.st.pco_nat64_prefix));
    }
    if (clear_v4 || clear_v6) cell_bump_bearer_gen();
    if (!cell.st.wds_up) {
        cell.st.mtu = 0;
        cell_clear_chan_rate();
    }
}

void fg_cell_qmi_reset(void)
{
    cell_modem_resetting = 0u;
    FgQmiSendFn saved_send = cell.send_fn ? cell.send_fn : fg_qrtr_send;
    FgQmiLookupFn saved_lookup = cell.lookup_fn ? cell.lookup_fn : fg_qrtr_service_lookup;
    void (*saved_log)(const char *, unsigned long) = cell.log_fn;

    memset(&cell, 0, sizeof(cell));
    cell.send_fn = saved_send;
    cell.lookup_fn = saved_lookup;
    cell.log_fn = saved_log;

    cell.st.enabled = 2u; /* Default to safe Phase 1 read-only probe on boot. */
    cell.st.probe_only = 1u;
    cell.st.dms_mode = 0xffu;
    cell.st.pin_retries = -1;
    cell.st.mux_id = 1u;
    cell.st.ip_family = QMI_WDS_IP_FAMILY_DUAL;
    cell.mux_ep_type = QMI_DATA_EP_EMBEDDED;
    cell.mux_iface_id = 1u;
    cell.pdc_token = 1u;

    cell.wds_c[0].ip_family = QMI_WDS_IP_FAMILY_IPV6;
    cell.wds_c[0].local_port = QMI_CLIENT_WDS_V6;
    cell.wds_c[1].ip_family = QMI_WDS_IP_FAMILY_IPV4;
    cell.wds_c[1].local_port = QMI_CLIENT_WDS_V4;
    cell_bump_bearer_gen();
#ifdef FOGONA_RADIO
    qmi_handoff_pub_valid = 0u;
    qmi_last_handoff_sig = 0ull;
    qmi_last_handoff_ms = 0ul;
#endif
    cell_update_state();
#ifdef FOGONA_RADIO
    fg_cell_publish_handoff(FG_WLAN_HANDOFF);
#endif
}

void fg_cell_qmi_set_transport(FgQmiSendFn send_fn, FgQmiLookupFn lookup_fn)
{
    cell.send_fn = send_fn ? send_fn : fg_qrtr_send;
    cell.lookup_fn = lookup_fn ? lookup_fn : fg_qrtr_service_lookup;
}

void fg_cell_qmi_set_logger(void (*log_fn)(const char *, unsigned long))
{
    cell.log_fn = log_fn;
}

void fg_cell_set_enabled(int en)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
    uint8_t next = en == 1 ? 1u : (en == 2 ? 2u : 0u);
    if (cell.st.enabled == next) return;
    cell.st.enabled = next;
    cell.st.probe_only = (next == 2u) ? 1u : 0u;
    if (next == 1u) {
        cell.wds_c[0].permanent_fail = 0;
        cell.wds_c[1].permanent_fail = 0;
        cell.wds_c[0].retry_ms = 0;
        cell.wds_c[1].retry_ms = 0;
        cell.nas_pref_set = 0;
    } else {
        cell.st.last_wds_err = 0;
    }
    cell_update_state();
    cell_log("cell: mode set ", next);
}

void fg_cell_set_apn(const char *apn, int ip_family)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
    char next_apn[64];
    memset(next_apn, 0, sizeof(next_apn));
    if (apn) {
        unsigned i = 0;
        for (; i + 1 < sizeof(next_apn) && apn[i]; ++i) next_apn[i] = apn[i];
        next_apn[i] = 0;
    }
    uint8_t fam = QMI_WDS_IP_FAMILY_DUAL;
    if (ip_family == 4) fam = QMI_WDS_IP_FAMILY_IPV4;
    else if (ip_family == 6) fam = QMI_WDS_IP_FAMILY_IPV6;
    else if (ip_family == 46) fam = QMI_WDS_IP_FAMILY_DUAL;

    int changed = (memcmp(cell.st.apn, next_apn, sizeof(next_apn)) != 0) ||
                  (cell.st.ip_family != fam);
    memcpy(cell.st.apn, next_apn, sizeof(next_apn));
    cell.st.ip_family = fam;
    if (changed) {
        cell.wds_c[0].permanent_fail = 0;
        cell.wds_c[1].permanent_fail = 0;
        cell.wds_c[0].retry_ms = 0;
        cell.wds_c[1].retry_ms = 0;
        cell.st.last_wds_err = 0;
        /* If already online on old APN, cleanly stop active handles before reconnecting. */
        for (unsigned k = 0; k < 2u; ++k) {
            if (cell.wds_c[k].active && cell.wds_c[k].pkt_handle) {
                cell.wds_c[k].stop_requested = 1;
                cell.wds_c[k].settings_ok = 0;
            }
        }
        cell_clear_wds_addresses(1, 1);
        cell_bump_bearer_gen();
    }
    cell_update_state();
}

void fg_cell_set_pin(const char *pin)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
    violet_wipe(cell.pin, sizeof(cell.pin));
    if (pin) {
        unsigned i = 0;
        for (; i + 1 < sizeof(cell.pin) && pin[i]; ++i) cell.pin[i] = pin[i];
        cell.pin[i] = 0;
    }
    cell.uim_pin_tried = 0;
}

void fg_cell_set_mux_binding(uint32_t ep_type, uint32_t iface_id, uint8_t mux_id)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
    cell.mux_ep_type = ep_type;
    cell.mux_iface_id = iface_id;
    cell.st.mux_id = mux_id ? mux_id : 1u;
    cell.wds_c[0].mux_bound = 0;
    cell.wds_c[1].mux_bound = 0;
    cell_bump_bearer_gen();
}

void fg_cell_qmi_on_service(unsigned service, unsigned instance,
                            unsigned node, unsigned port, int alive)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
#ifdef FOGONA_RADIO
    if (service == QMI_SVC_WDA || service == QMI_SVC_IPA || service == QMI_SVC_DFS)
        fg_cell_ipa_on_service(service, instance, node, port, alive);
#endif
    struct QmiSvcEndpoint *ep = 0;
    switch (service) {
    case QMI_SVC_DMS: ep = &cell.dms; break;
    case QMI_SVC_UIM: ep = &cell.uim; break;
    case QMI_SVC_PDC: ep = &cell.pdc; break;
    case QMI_SVC_NAS: ep = &cell.nas; break;
    case QMI_SVC_WDS: ep = &cell.wds; break;
    default: return;
    }
    if (alive) {
        ep->up = 1;
        ep->node = node;
        ep->port = port;
        ep->instance = instance;
        cell_log("cell: QMI service up ", ((unsigned long)service << 32) | port);
    } else if (ep->up && ep->node == node && ep->port == port) {
        ep->up = 0;
        ep->port = 0;
        cell_log("cell: QMI service down ", service);
        if (service == QMI_SVC_WDS) {
            cell.wds_c[0].mux_bound = cell.wds_c[0].ip_pref_set = cell.wds_c[0].active = 0;
            cell.wds_c[1].mux_bound = cell.wds_c[1].ip_pref_set = cell.wds_c[1].active = 0;
            cell.wds_c[0].pkt_handle = cell.wds_c[1].pkt_handle = 0;
            cell.wds_c[0].wait.waiting = cell.wds_c[1].wait.waiting = 0;
            cell_clear_wds_addresses(1, 1);
        } else if (service == QMI_SVC_DMS) {
            cell.dms_wait.waiting = 0;
        } else if (service == QMI_SVC_UIM) {
            cell.uim_wait.waiting = 0;
        } else if (service == QMI_SVC_PDC) {
            cell.pdc_wait.waiting = 0;
        } else if (service == QMI_SVC_NAS) {
            cell.nas_wait.waiting = 0;
            cell.st.nas_registered = 0;
            cell.st.ps_attached = 0;
            cell.st.rat = 0;
            cell.nas_band_ms = 0;
            cell_clear_rf_band();
        }
    }
    cell_update_state();
}

static void cell_handle_dms_rx(const uint8_t *data, unsigned bytes, uint8_t cntl,
                               uint16_t txn, uint16_t msg_id)
{
    if (cntl != QMI_CNTL_RESPONSE || !cell.dms_wait.waiting ||
        txn != cell.dms_wait.txn || msg_id != cell.dms_wait.msg_id)
        return;
    cell.dms_wait.waiting = 0;
    uint16_t err = 0;
    if (msg_id == QMI_DMS_GET_IDS) {
        struct QmiDmsIds ids;
        if (qmi_dms_parse_get_ids(data, bytes, &ids, &err)) {
            memcpy(cell.st.imei, ids.imei, sizeof(cell.st.imei));
            cell.st.imei_valid = ids.has_imei;
            if (ids.has_imei) {
                cell.dms_ids_done = 1;
                cell_log("cell: DMS IMEI valid ", 1);
            }
        } else {
            ++cell.st.qmi_err_count;
            cell.dms_last_err = err;
            cell_log("cell: DMS GET_IDS err ", err);
        }
    } else if (msg_id == QMI_DMS_GET_OPERATING_MODE) {
        uint8_t mode = 0xffu, hw_rest = 0u, has_hw = 0u, has_off = 0u;
        uint16_t off_reason = 0u;
        if (qmi_dms_parse_get_op_mode_ex(data, bytes, &mode, &off_reason, &has_off,
                                         &hw_rest, &has_hw, &err)) {
            if (!cell.dms_mode_known || cell.st.dms_mode != mode)
                cell_log("cell: DMS op_mode ", mode);
            cell.st.dms_mode = mode;
            cell.dms_mode_known = 1;
            cell.dms_mode_ms = 0;
            if (has_off) {
                cell.dms_offline_reason = off_reason;
                cell.dms_offline_reason_valid = 1u;
            }
            if (has_hw) {
                cell.dms_hw_restricted = hw_rest;
                cell.dms_hw_restricted_valid = 1u;
            }
        } else {
            ++cell.st.qmi_err_count;
            cell.dms_last_err = err;
            cell_log("cell: DMS GET_OP_MODE err ", err);
        }
    } else if (msg_id == QMI_DMS_SET_OPERATING_MODE) {
        uint16_t res = 1;
        if (qmi_parse_result_tlv(data, bytes, &res, &err) && res == 0) {
            cell.dms_mode_known = 0; /* re-read to confirm */
            cell.dms_online_fails = 0;
            if (cell.dms_last_target == 0u) {
                cell.dms_lpm_rejected = 0;
                cell.dms_mpm_rejected = 0;
            }
            cell.dms_last_err = 0;
            cell.dms_retry_ms = 0;
            cell_log("cell: DMS SET_OPERATING_MODE ok ", 1);
        } else {
            ++cell.st.qmi_err_count;
            cell.dms_last_err = err;
            if (cell.dms_online_fails < 255u) ++cell.dms_online_fails;
            if (cell.dms_last_target == 1u && (err == 0x3cu || err == 0x01u))
                cell.dms_lpm_rejected = 1u;
            if (cell.dms_last_target == 7u && (err == 0x3cu || err == 0x01u))
                cell.dms_mpm_rejected = 1u;
            cell.dms_mode_known = 0; /* re-read live mode before retrying */
            cell_log("cell: DMS SET_OP_MODE err ", ((unsigned long)cell.st.dms_mode << 16) | err);
        }
    } else if (msg_id == QMI_DMS_GET_DEVICE_CAP) {
        uint8_t data_cap = 0, sim_cap = 0, num_rats = 0;
        cell.dms_cap_done = 1u;
        if (qmi_dms_parse_get_device_cap(data, bytes, 0, 0, &data_cap, &sim_cap, &num_rats, &err)) {
            cell.dms_has_cap = 1u;
            cell.dms_data_cap = data_cap;
            cell.dms_sim_cap = sim_cap;
            cell.dms_num_rats = num_rats;
            cell_log("cell: DMS cap data/sim ", ((unsigned long)data_cap << 8) | sim_cap);
        } else {
            ++cell.st.qmi_err_count;
            cell_log("cell: DMS GET_CAP err ", err);
        }
    } else if (msg_id == QMI_DMS_GET_ACTIVATION_STATE) {
        uint16_t act = 0;
        cell.dms_act_done = 1u;
        if (qmi_dms_parse_get_activation_state(data, bytes, &act, &err)) {
            cell.dms_has_act = 1u;
            cell.dms_act_state = act;
            cell_log("cell: DMS act_state ", act);
        } else {
            cell.dms_has_act = 0u;
            cell.dms_act_state = err ? (err & 0x7fffu) : 0x7fffu;
            ++cell.st.qmi_err_count;
            cell_log("cell: DMS GET_ACT err ", err);
        }
    } else if (msg_id == QMI_DMS_GET_BAND_CAPABILITY) {
        uint64_t bc = 0, lte = 0;
        cell.dms_band_done = 1u;
        if (qmi_dms_parse_get_band_cap(data, bytes, &bc, &lte, &err)) {
            cell.dms_has_band = 1u;
            cell.dms_band_cap = bc;
            cell.dms_lte_bands = lte;
            cell_log("cell: DMS lte_bands ", (unsigned long)lte);
        } else {
            cell.dms_has_band = 0u;
            ++cell.st.qmi_err_count;
            cell_log("cell: DMS GET_BAND_CAP err ", err);
        }
    }
}

static void cell_handle_uim_rx(const uint8_t *data, unsigned bytes, uint8_t cntl,
                               uint16_t txn, uint16_t msg_id)
{
    if (cntl != QMI_CNTL_RESPONSE || !cell.uim_wait.waiting ||
        txn != cell.uim_wait.txn || msg_id != cell.uim_wait.msg_id)
        return;
    cell.uim_wait.waiting = 0;
    uint16_t err = 0;
    if (msg_id == QMI_UIM_GET_SLOT_STATUS) {
        struct QmiUimSlotInfo slot;
        if (qmi_uim_parse_get_slot_status(data, bytes, &slot, &err)) {
            cell.uim_slot_done = 1;
            cell.st.slot_present = (slot.card_status == 2u) ? 1u : 0u;
            if (!cell.st.iccid_valid && slot.iccid_len) {
                if (qmi_uim_decode_iccid(slot.iccid_bcd, slot.iccid_len,
                                         cell.st.iccid, sizeof(cell.st.iccid))) {
                    cell.st.iccid_valid = 1;
                    cell.uim_iccid_done = 1;
                }
            }
            cell_log("cell: UIM slot card_status ", slot.card_status);
        } else {
            cell.uim_slot_done = 1; /* Don't block card status if modem omits slot status. */
        }
    } else if (msg_id == QMI_UIM_GET_CARD_STATUS) {
        struct QmiUimCardInfo card;
        if (qmi_uim_parse_get_card_status(data, bytes, &card, &err)) {
            uint8_t prev_sim = cell.st.sim_state;
            cell.uim_card_known = 1;
            cell.st.card_known = 1; /* kept after a refresh: the band's "No SIM" (CELL_FLAG_SIM_KNOWN) */
            cell.uim_app_type = card.app_type;
            cell.uim_app_state = card.app_state;
            cell.uim_perso_state = card.perso_state;
            cell.uim_error_code = card.error_code;
            cell.st.pin_retries = (int8_t)card.pin1_retries;
            cell.st.slot_present = (card.card_state == 1u) ? 1u : 0u;
            cell.uim_aid_len = card.aid_len;
            for (unsigned i = 0; i < card.aid_len; ++i) cell.uim_aid[i] = card.aid[i];
            if (card.card_state == 0u) {
                cell.st.sim_state = FG_SIM_ABSENT;
                cell.uim_slot_done = 0;
                cell.uim_iccid_done = 0;
                cell.uim_imsi_done = 0;
                cell.uim_imsi_tried = 0;
                cell.uim_ad_done = 0;
                cell.uim_pin_tried = 0;
                cell.st.iccid_valid = 0;
                cell.st.imsi_valid = 0;
                cell.st.iccid[0] = 0;
                cell.st.imsi[0] = 0;
                cell.st.mcc[0] = 0;
                cell.st.mnc[0] = 0;
                cell.st.mnc_len = 0;
            } else {
                if (prev_sim == FG_SIM_ABSENT || prev_sim == FG_SIM_ERROR) {
                    /* Hot-inserted SIM: refresh slot, EF_ICCID, EF_IMSI, and EF_AD. */
                    cell.uim_slot_done = 0;
                    cell.uim_iccid_done = 0;
                    cell.uim_imsi_done = 0;
                    cell.uim_imsi_tried = 0;
                    cell.uim_ad_done = 0;
                    cell.uim_pin_tried = 0;
                    cell.st.iccid_valid = 0;
                    cell.st.imsi_valid = 0;
                }
                if (card.card_state == 2u) {
                    cell.st.sim_state = FG_SIM_ERROR;
                } else if (card.app_state == 7u) {
                    cell.st.sim_state = FG_SIM_READY;
                    if (prev_sim != FG_SIM_READY && !cell.st.imsi_valid) {
                        cell.uim_imsi_done = 0;
                        cell.uim_ad_done = 0;
                    }
                } else if (card.app_state == 2u) {
                    cell.st.sim_state = FG_SIM_PIN_REQUIRED;
                } else if (card.app_state == 3u || card.app_state == 5u) {
                    cell.st.sim_state = FG_SIM_PUK_OR_BLOCKED;
                } else {
                    cell.st.sim_state = FG_SIM_PRESENT;
                }
            }
            if (prev_sim != cell.st.sim_state)
                cell_log("cell: UIM sim_state ", cell.st.sim_state);
        } else {
            ++cell.st.qmi_err_count;
            cell_log("cell: UIM GET_CARD_STATUS err ", err);
        }
    } else if (msg_id == QMI_UIM_VERIFY_PIN) {
        uint8_t left = 0;
        if (qmi_uim_parse_verify_pin(data, bytes, &left, &err)) {
            cell.uim_card_known = 0; /* refresh card status */
            cell_log("cell: UIM PIN verified ", 1);
        } else {
            cell.st.pin_retries = (int8_t)left;
            ++cell.st.qmi_err_count;
            cell_log("cell: UIM PIN verify err ", err);
        }
    } else if (msg_id == QMI_UIM_READ_TRANSPARENT) {
        uint8_t raw[32];
        unsigned rlen = 0;
        uint8_t ftag = cell.uim_pending_file;
        cell.uim_pending_file = 0;
        int ok = qmi_uim_parse_read_transparent(data, bytes, raw, sizeof(raw), &rlen, &err);
        if (ftag == 1u || (!ftag && !cell.uim_iccid_done)) {
            cell.uim_iccid_done = 1;
            if (ok && qmi_uim_decode_iccid(raw, rlen, cell.st.iccid, sizeof(cell.st.iccid))) {
                cell.st.iccid_valid = 1;
                cell_log("cell: UIM EF_ICCID bytes ", rlen);
            } else {
                ++cell.st.qmi_err_count;
                cell_log("cell: UIM EF_ICCID err ", err);
            }
        } else if (ftag == 2u || (!ftag && !cell.uim_imsi_done)) {
            if (cell.st.sim_state == FG_SIM_READY) cell.uim_imsi_done = 1;
            if (ok && qmi_uim_decode_imsi(raw, rlen, cell.st.imsi, sizeof(cell.st.imsi))) {
                cell.uim_imsi_done = 1;
                cell.st.imsi_valid = 1;
                qmi_uim_extract_mcc_mnc(cell.st.imsi, cell.uim_ad_mnc_len,
                                        cell.st.mcc, cell.st.mnc, &cell.st.mnc_len);
                cell_log("cell: UIM EF_IMSI bytes ", rlen);
            } else {
                ++cell.st.qmi_err_count;
                cell_log("cell: UIM EF_IMSI err ", err);
            }
        } else if (ftag == 3u || (!ftag && !cell.uim_ad_done)) {
            cell.uim_ad_done = 1;
            if (ok && rlen >= 4u) {
                uint8_t ad_len = raw[3] & 0x0fu;
                if (ad_len == 2u || ad_len == 3u) cell.uim_ad_mnc_len = ad_len;
            }
            if (cell.st.imsi_valid) {
                qmi_uim_extract_mcc_mnc(cell.st.imsi, cell.uim_ad_mnc_len,
                                        cell.st.mcc, cell.st.mnc, &cell.st.mnc_len);
                if (!cell.st.apn[0] &&
                    ((cell.st.mcc[0] == '3' && cell.st.mcc[1] == '1' && cell.st.mcc[2] == '0') ||
                     (cell.st.mcc[0] == '0' && cell.st.mcc[1] == '0' && cell.st.mcc[2] == '1'))) {
                    static const char tmo_apn[] = "fast.t-mobile.com";
                    memcpy(cell.st.apn, tmo_apn, sizeof(tmo_apn));
                    cell.st.ip_family = QMI_WDS_IP_FAMILY_DUAL;
                    cell_bump_bearer_gen();
                }
            }
            cell_log("cell: UIM MNC len ", cell.st.mnc_len);
        }
    }
}

static int pdc_cache_listed_entry(const struct QmiPdcConfigEntry *e)
{
    if (!e || !e->id_len) return 0;
    for (unsigned i = 0; i < cell.pdc_listed_count; ++i) {
        if (cell.pdc_listed[i].id_len == e->id_len &&
            memcmp(cell.pdc_listed[i].id, e->id, e->id_len) == 0)
            return 0;
    }
    if (cell.pdc_listed_count < 32u) {
        cell.pdc_listed[cell.pdc_listed_count++] = *e;
        return 1;
    }
    return 0;
}

static void cell_handle_pdc_rx(const uint8_t *data, unsigned bytes, uint8_t cntl,
                               uint16_t txn, uint16_t msg_id)
{
    if (cntl == QMI_CNTL_RESPONSE && cell.pdc_wait.waiting &&
        txn == cell.pdc_wait.txn && msg_id == cell.pdc_wait.msg_id) {
        cell.pdc_wait.waiting = 0;
        uint16_t res = 1, err = 0xffffu;
        if (!qmi_parse_result_tlv(data, bytes, &res, &err) || res != 0) {
            ++cell.st.qmi_err_count;
            cell.pdc_last_err = err;
            cell.pdc_retry_ms = 0;
            cell_log("cell: PDC resp err ", ((unsigned long)msg_id << 16) | err);
            if (msg_id == QMI_PDC_IND_REGISTER) {
                cell.pdc_ind_reg_done = 1;
            } else if (msg_id == QMI_PDC_GET_SELECTED_CONFIG) {
                if (cell.pdc_query_type == QMI_PDC_CONFIG_PLATFORM) {
                    cell.pdc_hw_sel_err = err;
                    if (cell.pdc_hw_sel_mode < 4u) {
                        ++cell.pdc_hw_sel_mode;
                        cell.pdc_hw_sel_req_done = 0;
                    } else {
                        cell.pdc_hw_sel_ind_done = 1;
                    }
                } else {
                    cell.pdc_sel_err = err;
                    if (cell.pdc_sel_mode < 4u) {
                        ++cell.pdc_sel_mode;
                        cell.pdc_sel_req_done = 0;
                    } else {
                        cell.pdc_sel_ind_done = 1;
                    }
                }
            } else if (msg_id == QMI_PDC_GET_CONFIG_INFO) {
                if (!cell.pdc_info_done && cell.pdc_sel_id_len) {
                    if (cell.pdc_info_mode == 0u) {
                        cell.pdc_info_mode = 1u;
                        cell.pdc_info_req_done = 0;
                    } else {
                        cell.pdc_info_done = 1;
                    }
                } else if (cell.pdc_listed_cursor < cell.pdc_listed_count) {
                    ++cell.pdc_listed_cursor;
                }
            } else if (msg_id == QMI_PDC_LIST_CONFIGS) {
                if (cell.pdc_query_type == QMI_PDC_CONFIG_PLATFORM) {
                    cell.pdc_list_ind_done = 1;
                } else if (cell.pdc_list_mode < 6u) {
                    ++cell.pdc_list_mode;
                    cell.pdc_list_req_done = 0;
                } else {
                    cell.pdc_list_ind_done = 1;
                }
            }
        } else {
            cell.pdc_last_err = 0;
            if (msg_id == QMI_PDC_IND_REGISTER) {
                cell.pdc_ind_reg_done = 1;
                cell.pdc_retry_ms = 0;
            } else if (msg_id == QMI_PDC_GET_SELECTED_CONFIG) {
                struct QmiPdcSelectedResult sel;
                if (cell.pdc_query_type == QMI_PDC_CONFIG_PLATFORM) {
                    if (pdc_parse_selected_tlvs(data, bytes, &sel)) {
                        if (sel.pending_len > 0u) cell.pdc_hw_pend_ok = 1u;
                        if (sel.active_len > 0u) {
                            cell.pdc_hw_sel_ind_done = 1;
                            cell.pdc_retry_ms = 0;
                            cell.pdc_hw_selected_ok = 1u;
                        }
                    }
                } else {
                    cell.pdc_sel_ok_rsp = 1;
                    if (cell.pdc_sel_mode <= 1u || cell.pdc_sel_mode == 4u) cell.pdc_used_u32 = 1;
                    if (pdc_parse_selected_tlvs(data, bytes, &sel)) {
                        if (sel.pending_len > 0u) cell.pdc_sw_pend_ok = 1u;
                        if (sel.active_len > 0u) {
                            cell.pdc_sel_ind_done = 1;
                            cell.pdc_retry_ms = 0;
                            cell.st.pdc_selected_ok = 1u;
                            cell.pdc_sel_id_len = sel.active_len;
                            for (unsigned i = 0; i < sel.active_len; ++i)
                                cell.pdc_sel_id[i] = sel.active_id[i];
                        }
                    }
                }
            } else if (msg_id == QMI_PDC_LIST_CONFIGS) {
                if (cell.pdc_query_type != QMI_PDC_CONFIG_PLATFORM) {
                    cell.pdc_list_ok_rsp = 1;
                    if (cell.pdc_list_mode <= 2u || cell.pdc_list_mode == 6u) cell.pdc_used_u32 = 1;
                }
            }
        }
        return;
    }
    if (cntl != QMI_CNTL_INDICATION) return;
    if (msg_id == QMI_PDC_GET_SELECTED_CONFIG) {
        struct QmiPdcSelectedResult sel;
        if (qmi_pdc_parse_get_selected_config_ind(data, bytes, &sel)) {
            cell.pdc_retry_ms = 0;
            if (sel.ind_error) cell.pdc_last_err = sel.ind_error;
            if (cell.pdc_query_type == QMI_PDC_CONFIG_PLATFORM) {
                cell.pdc_hw_sel_ind_done = 1;
                if (sel.ind_error) cell.pdc_hw_sel_err = sel.ind_error;
                if (sel.pending_len > 0u) cell.pdc_hw_pend_ok = 1u;
                if (sel.ind_error == 0u && sel.active_len > 0u) cell.pdc_hw_selected_ok = 1u;
            } else {
                cell.pdc_sel_ind_done = 1;
                if (sel.ind_error) cell.pdc_sel_err = sel.ind_error;
                if (sel.pending_len > 0u) cell.pdc_sw_pend_ok = 1u;
                if (sel.active_len > 0u || !cell.st.pdc_selected_ok) {
                    cell.st.pdc_selected_ok = (sel.ind_error == 0 && sel.active_len > 0) ? 1u : 0u;
                    cell.pdc_sel_id_len = sel.active_len;
                    for (unsigned i = 0; i < sel.active_len; ++i) cell.pdc_sel_id[i] = sel.active_id[i];
                }
                if (!cell.pdc_sel_id_len) cell.pdc_info_done = 1;
            }
            cell_log("cell: PDC sel err/len ", ((unsigned long)sel.ind_error << 16) | sel.active_len);
        } else {
            if (cell.pdc_query_type == QMI_PDC_CONFIG_PLATFORM)
                cell.pdc_hw_sel_ind_done = 1;
            else
                cell.pdc_sel_ind_done = 1;
            cell.pdc_retry_ms = 0;
            ++cell.st.qmi_err_count;
            cell_log("cell: PDC sel ind parse fail ", bytes);
        }
    } else if (msg_id == QMI_PDC_GET_CONFIG_INFO) {
        struct QmiPdcConfigInfoResult info;
        if (qmi_pdc_parse_get_config_info_ind(data, bytes, &info)) {
            int querying_active = !cell.pdc_info_done && cell.pdc_sel_id_len;
            cell.pdc_retry_ms = 0;
            if (info.ind_error) cell.pdc_last_err = info.ind_error;
            if (querying_active) {
                cell.pdc_info_done = 1;
                qmi_copy_ascii(cell.st.pdc_selected_label, sizeof(cell.st.pdc_selected_label),
                               (const uint8_t *)info.description, 31u);
            } else {
                if (cell.pdc_listed_cursor < cell.pdc_listed_count) ++cell.pdc_listed_cursor;
                if (!cell.st.pdc_selected_label[0] && info.description[0]) {
                    qmi_copy_ascii(cell.st.pdc_selected_label, sizeof(cell.st.pdc_selected_label),
                                   (const uint8_t *)info.description, 31u);
                }
            }
            if (qmi_ci_contains(info.description, "TMO") ||
                qmi_ci_contains(info.description, "T-Mobile") ||
                qmi_ci_contains(info.description, "TMUS")) {
                cell.st.pdc_tmo_matched = 1;
                if (querying_active || !cell.st.pdc_selected_ok) {
                    qmi_copy_ascii(cell.st.pdc_selected_label, sizeof(cell.st.pdc_selected_label),
                                   (const uint8_t *)info.description, 31u);
                }
            }
            cell_log("cell: PDC config err/ver ", ((unsigned long)info.ind_error << 16) | (info.version & 0xffffu));
        } else if (!cell.pdc_info_done) {
            cell.pdc_info_done = 1;
        } else if (cell.pdc_listed_cursor < cell.pdc_listed_count) {
            ++cell.pdc_listed_cursor;
        }
    } else if (msg_id == QMI_PDC_LIST_CONFIGS) {
        struct QmiPdcListResult list;
        if (qmi_pdc_parse_list_configs_ind(data, bytes, &list)) {
            if (list.ind_error) cell.pdc_last_err = list.ind_error;
            if (cell.pdc_query_type == QMI_PDC_CONFIG_PLATFORM) {
                unsigned nw = (unsigned)cell.pdc_hw_configs_seen + list.count;
                cell.pdc_hw_configs_seen = nw > 255u ? 255u : (uint8_t)nw;
            } else {
                for (unsigned i = 0; i < list.count; ++i)
                    if (pdc_cache_listed_entry(&list.items[i]))
                        ++cell.st.pdc_configs_seen;
            }
            if (!list.more_indications) {
                cell.pdc_list_ind_done = 1;
                cell.pdc_retry_ms = 0;
            }
            cell_log("cell: PDC list err/count ", ((unsigned long)list.ind_error << 16) | list.count);
        } else {
            cell.pdc_list_ind_done = 1;
            cell.pdc_retry_ms = 0;
            ++cell.st.qmi_err_count;
            cell_log("cell: PDC list ind parse fail ", bytes);
        }
    }
}

static void cell_handle_nas_rx(const uint8_t *data, unsigned bytes, uint8_t cntl,
                               uint16_t txn, uint16_t msg_id)
{
    if (cntl != QMI_CNTL_RESPONSE || !cell.nas_wait.waiting ||
        txn != cell.nas_wait.txn || msg_id != cell.nas_wait.msg_id)
        return;
    cell.nas_wait.waiting = 0;
    uint16_t err = 0;
    if (msg_id == QMI_NAS_SET_SYS_SEL_PREF) {
        uint16_t res = 1;
        if (qmi_parse_result_tlv(data, bytes, &res, &err) && res == 0) {
            cell_log("cell: NAS LTE pref accepted ", 1);
        } else {
            ++cell.st.qmi_err_count;
            cell_log("cell: NAS LTE pref err ", err);
        }
    } else if (msg_id == QMI_NAS_GET_SERVING_SYSTEM) {
        struct QmiNasServingInfo srv;
        if (qmi_nas_parse_serving_system(data, bytes, &srv, &err)) {
            cell.st.nas_registered = srv.reg_state;
            cell.st.ps_attached = srv.ps_attached;
            cell.st.roaming = srv.roaming;
            cell.st.rat = srv.num_radio_if ? srv.radio_if[0] : 0u;
            for (unsigned i = 0; i < srv.num_radio_if; ++i) {
                if (srv.radio_if[i] == QMI_NAS_RADIO_IF_LTE) {
                    cell.st.rat = QMI_NAS_RADIO_IF_LTE;
                    break;
                }
            }
            if (srv.desc[0]) {
                memcpy(cell.st.operator_name, srv.desc, sizeof(cell.st.operator_name));
            }
            if (srv.reg_state != 1u) cell_clear_rf_band();
        } else {
            ++cell.st.qmi_err_count;
        }
    } else if (msg_id == QMI_NAS_GET_SIGNAL_INFO) {
        struct QmiNasSignalInfo sig;
        if (qmi_nas_parse_signal_info(data, bytes, &sig, &err)) {
            cell.st.rssi_dbm = sig.lte_rssi;
            cell.st.rsrp_dbm = sig.lte_rsrp;
            cell.st.rsrq_db = sig.lte_rsrq;
            cell.st.snr_tenth_db = sig.lte_snr;
        }
    } else if (msg_id == QMI_NAS_GET_SIGNAL_STRENGTH) {
        struct QmiNasSignalInfo sig;
        if (qmi_nas_parse_signal_strength(data, bytes, &sig, &err)) {
            cell.st.rssi_dbm = sig.generic_rssi;
        }
    } else if (msg_id == QMI_NAS_GET_RF_BAND_INFO) {
        struct QmiNasRfBandInfo rf;
        if (qmi_nas_parse_rf_band_info(data, bytes, &rf, &err)) {
            cell.st.rf_band_valid = 1u;
            cell.st.lte_qmi_band = rf.qmi_band;
            cell.st.lte_band = rf.lte_band;
            cell.st.lte_earfcn = rf.active_channel;
            if (rf.has_bandwidth) cell.st.lte_dl_bw_tenths = rf.dl_bw_mhz_tenths;
        } else if (err != 0u) {
            cell.nas_band_ms = cell.nas_wait.sent_ms + 15000ul;
        }
    }
}

static void cell_handle_wds_rx(struct WdsClientState *wc, const uint8_t *data,
                               unsigned bytes, uint8_t cntl, uint16_t txn, uint16_t msg_id)
{
    if (cntl != QMI_CNTL_RESPONSE || !wc->wait.waiting ||
        txn != wc->wait.txn || msg_id != wc->wait.msg_id)
        return;
    wc->wait.waiting = 0;
    uint16_t res = 1, err = 0xffffu;
    if (msg_id == QMI_WDS_BIND_MUX_DATA_PORT) {
        if (qmi_parse_result_tlv(data, bytes, &res, &err) && res == 0) {
            wc->mux_bound = 1;
            cell_log("cell: WDS mux bound fam ", wc->ip_family);
        } else {
            ++cell.st.qmi_err_count;
            cell.st.last_wds_err = err;
            wc->retry_ms = wc->wait.sent_ms + 3000ul;
        }
    } else if (msg_id == QMI_WDS_SET_CLIENT_IP_FAMILY) {
        if (qmi_parse_result_tlv(data, bytes, &res, &err) && res == 0) {
            wc->ip_pref_set = 1;
        } else {
            ++cell.st.qmi_err_count;
            cell.st.last_wds_err = err;
            wc->retry_ms = wc->wait.sent_ms + 3000ul;
        }
    } else if (msg_id == QMI_WDS_START_NETWORK_INTERFACE) {
        uint32_t handle = 0;
        if (qmi_wds_parse_start_network(data, bytes, &handle, &err)) {
            wc->pkt_handle = handle;
            wc->active = 1;
            wc->settings_ok = 0;
            cell.st.last_wds_err = 0;
            cell.st.wds_up |= (wc->ip_family == QMI_WDS_IP_FAMILY_IPV4) ? 1u : 2u;
            if (cell.st.mtu == 0u) cell.st.mtu = QMI_CELL_MAX_MTU;
            cell_bump_bearer_gen();
            cell_log("cell: WDS session up fam ", wc->ip_family);
        } else {
            ++cell.st.qmi_err_count;
            /* On single-stack APNs under dual-stack, suppress non-active family errors once one PDN is up. */
            if (cell.st.ip_family == QMI_WDS_IP_FAMILY_DUAL &&
                (wc->ip_family == QMI_WDS_IP_FAMILY_IPV4 || cell.st.wds_up != 0)) {
                wc->permanent_fail = 1;
                if (!cell.st.wds_up) cell.st.last_wds_err = err;
            } else if (!cell.st.wds_up) {
                cell.st.last_wds_err = err;
            }
            wc->retry_ms = wc->wait.sent_ms + 5000ul;
            cell_log("cell: WDS start err ", ((unsigned long)wc->ip_family << 16) | err);
        }
    } else if (msg_id == QMI_WDS_GET_CURRENT_SETTINGS) {
        struct QmiWdsSettings cfg;
        if (qmi_wds_parse_current_settings(data, bytes, &cfg, &err)) {
            wc->settings_ok = 1;
            if (cfg.has_ipv4_addr) cell.st.ipv4_addr = cfg.ipv4_addr;
            if (cfg.has_ipv4_gw) cell.st.ipv4_gw = cfg.ipv4_gw;
            if (cfg.has_ipv4_dns1) cell.st.ipv4_dns1 = cfg.ipv4_dns1;
            if (cfg.has_ipv4_dns2) cell.st.ipv4_dns2 = cfg.ipv4_dns2;
            if (cfg.has_ipv6_addr) {
                memcpy(cell.st.ipv6_addr, cfg.ipv6_addr, 16u);
                cell.st.ipv6_prefix_len = cfg.ipv6_prefix_len;
            }
            if (cfg.has_ipv6_gw) memcpy(cell.st.ipv6_gw, cfg.ipv6_gw, 16u);
            if (cfg.has_ipv6_dns1) memcpy(cell.st.ipv6_dns1, cfg.ipv6_dns1, 16u);
            if (cfg.has_ipv6_dns2) memcpy(cell.st.ipv6_dns2, cfg.ipv6_dns2, 16u);
            {
                uint32_t eff_mtu = QMI_CELL_MAX_MTU;
                if (cfg.has_mtu && cfg.mtu >= 1280u) {
                    eff_mtu = cfg.mtu > QMI_CELL_MAX_MTU ? QMI_CELL_MAX_MTU : cfg.mtu;
                }
                if (cell.st.mtu == 0u || eff_mtu < cell.st.mtu) {
                    cell.st.mtu = (uint16_t)eff_mtu;
                }
            }
            if (cfg.has_pco_nat64) {
                memcpy(cell.st.pco_nat64_prefix, cfg.pco_nat64_prefix, 12u);
                cell.st.pco_nat64_valid = 1;
            }
            cell_bump_bearer_gen();
            cell_log("cell: WDS settings mtu ", cell.st.mtu);
        } else {
            ++cell.st.qmi_err_count;
            cell.st.last_wds_err = err;
            wc->retry_ms = wc->wait.sent_ms + 2000ul;
        }
    } else if (msg_id == QMI_WDS_STOP_NETWORK_INTERFACE) {
        wc->active = 0;
        wc->stop_requested = 0;
        wc->pkt_handle = 0;
        wc->settings_ok = 0;
        cell_clear_wds_addresses(wc->ip_family == QMI_WDS_IP_FAMILY_IPV4,
                                 wc->ip_family == QMI_WDS_IP_FAMILY_IPV6);
        cell_log("cell: WDS stopped fam ", wc->ip_family);
    } else if (msg_id == QMI_WDS_GET_CURRENT_CHANNEL_RATE) {
        struct QmiWdsChannelRate cr;
        if (qmi_wds_parse_channel_rate(data, bytes, &cr, &err)) {
            cell.st.chan_rate_valid = 1u;
            cell.st.wds_cur_tx_bps = cr.cur_tx_bps;
            cell.st.wds_cur_rx_bps = cr.cur_rx_bps;
            cell.st.wds_max_tx_bps = cr.max_tx_bps;
            cell.st.wds_max_rx_bps = cr.max_rx_bps;
        } else if (err != 0u) {
            cell.wds_rate_ms = wc->wait.sent_ms + 15000ul;
        }
    }
}

void fg_cell_qmi_on_rx(unsigned dst_port, unsigned src_node, unsigned src_port,
                       const uint8_t *data, unsigned bytes)
{
    (void)src_node;
    (void)src_port;
    if (!cell.send_fn) fg_cell_qmi_reset();
    uint8_t cntl = 0;
    uint16_t txn = 0, msg_id = 0, tlv_len = 0;
    if (!qmi_msg_parse_header(data, bytes, &cntl, &txn, &msg_id, &tlv_len)) return;
    ++cell.st.qmi_rx_count;

    switch (dst_port) {
    case QMI_CLIENT_DMS:
        cell_handle_dms_rx(data, bytes, cntl, txn, msg_id);
        break;
    case QMI_CLIENT_UIM:
        cell_handle_uim_rx(data, bytes, cntl, txn, msg_id);
        break;
    case QMI_CLIENT_PDC:
        cell_handle_pdc_rx(data, bytes, cntl, txn, msg_id);
        break;
    case QMI_CLIENT_NAS:
        cell_handle_nas_rx(data, bytes, cntl, txn, msg_id);
        break;
    case QMI_CLIENT_WDS_V6:
        cell_handle_wds_rx(&cell.wds_c[0], data, bytes, cntl, txn, msg_id);
        break;
    case QMI_CLIENT_WDS_V4:
        cell_handle_wds_rx(&cell.wds_c[1], data, bytes, cntl, txn, msg_id);
        break;
#ifdef FOGONA_RADIO
    case QMI_CLIENT_WDA:
    case QMI_CLIENT_IPA:
    case QMI_CLIENT_DPM:
        fg_cell_ipa_on_qmi_rx(dst_port, src_node, src_port, data, bytes);
        return;
#endif
    default:
        break;
    }
    cell_update_state();
}

static void cell_sync_registry(void)
{
    if (!cell.lookup_fn) return;
    struct {
        unsigned svc;
        struct QmiSvcEndpoint *ep;
    } list[] = {
        {QMI_SVC_DMS, &cell.dms},
        {QMI_SVC_UIM, &cell.uim},
        {QMI_SVC_PDC, &cell.pdc},
        {QMI_SVC_NAS, &cell.nas},
        {QMI_SVC_WDS, &cell.wds},
    };
    for (unsigned i = 0; i < sizeof(list) / sizeof(list[0]); ++i) {
        if (!list[i].ep->up) {
            unsigned n = 0, p = 0, inst = 0;
            if (cell.lookup_fn(list[i].svc, &n, &p, &inst)) {
                list[i].ep->up = 1;
                list[i].ep->node = n;
                list[i].ep->port = p;
                list[i].ep->instance = inst;
            }
        }
    }
}

static void cell_expire_wait(struct QmiTxnWait *w, unsigned long now_ms, unsigned long timeout_ms)
{
    if (w->waiting && now_ms - w->sent_ms >= timeout_ms)
        w->waiting = 0;
}

/* How long until the modem is asked again for something it was just asked for. Every question wakes
 * it, and with the screen off nobody reads the answers: half a minute then, ten seconds while there
 * is no service to lose. What the modem has not answered yet is still asked at its own pace. */
static unsigned long cell_poll_ms(unsigned long awake_ms)
{
    if (!cell.resting) return awake_ms;
    return cell.st.nas_registered == 1u ? 30000ul : 10000ul;
}

void fg_cell_qmi_set_wifi(int has_address)
{
    cell.wifi = (uint8_t)(has_address != 0);
}

/* With the screen off and Wi-Fi carrying everything, the data sessions serve nobody, yet whatever
 * the network sends to their addresses wakes the modem. They are stopped once both have lasted
 * CELL_PARK_MS, and started again as soon as either ends. The modem stays registered. */
enum { CELL_PARK_MS = 30000 };
static void cell_tick_park(unsigned long now_ms)
{
    if (!cell.resting || !cell.wifi) {
        cell.park_timing = 0;
        if (!cell.parked) return;
        cell.parked = 0;
        for (unsigned k = 0; k < 2u; ++k) cell.wds_c[k].retry_ms = 0;
        cell_log("cell: data wanted again ", 1u);
        return;
    }
    if (cell.parked) return;
    if (!cell.park_timing) {
        cell.park_timing = 1;
        cell.park_since_ms = now_ms;
    } else if (now_ms - cell.park_since_ms >= CELL_PARK_MS) {
        cell.parked = 1;
        cell_log("cell: data parked on Wi-Fi ", 1u);
    }
}

void fg_cell_qmi_set_rest(int rest)
{
    if (cell.resting == (rest != 0)) return;
    cell.resting = (uint8_t)(rest != 0);
    if (cell.resting) return;
    /* Awake: everything shown is asked for now. (0 means "not set yet" for the mode's.) */
    cell.nas_sig_ms = cell.nas_band_ms = cell.nas_srv_ms = 0;
    cell.wds_rate_ms = cell.uim_status_ms = 0;
    cell.dms_mode_ms = 1;
}

static void cell_tick_dms(unsigned long now_ms)
{
    if (!cell.dms.up) return;
    cell_expire_wait(&cell.dms_wait, now_ms, 3000ul);
    if (cell.dms_wait.waiting || now_ms < cell.dms_retry_ms) return;

    if (cell.dms_mode_known && cell.dms_mode_ms == 0)
        cell.dms_mode_ms = now_ms + cell_poll_ms(cell.st.dms_mode >= 2u ? 1500ul : 5000ul);

    unsigned len = 0;
    if (!cell.dms_ids_done) {
        len = qmi_dms_build_get_ids(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.dms_retry_ms = now_ms + 1500ul;
    } else if (!cell.dms_mode_known) {
        len = qmi_dms_build_get_op_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.dms_retry_ms = now_ms + 1500ul;
    } else if (cell.st.dms_mode >= 2u && (cell.st.probe_only || cell.dms_online_fails >= 2u) &&
               !cell.dms_cap_done) {
        len = qmi_dms_build_get_device_cap(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.dms_retry_ms = now_ms + 500ul;
    } else if (cell.st.dms_mode >= 2u && (cell.st.probe_only || cell.dms_online_fails >= 2u) &&
               !cell.dms_act_done) {
        len = qmi_dms_build_get_activation_state(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.dms_retry_ms = now_ms + 500ul;
    } else if (cell.st.dms_mode >= 2u && (cell.st.probe_only || cell.dms_online_fails >= 2u) &&
               !cell.dms_band_done) {
        len = qmi_dms_build_get_band_cap(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.dms_retry_ms = now_ms + 500ul;
    } else if (cell.st.enabled == 1u && !cell.st.probe_only && cell.st.dms_mode != 0u) {
        uint8_t target = 0u;
        if (cell.st.dms_mode == 2u || cell.st.dms_mode == 3u) {
            if (!cell.dms_lpm_rejected)
                target = 1u; /* LPM first when OFFLINE/FTM */
            else if (!cell.dms_mpm_rejected && cell.dms_online_fails == 2u &&
                     cell.dms_last_err == 0x3cu)
                target = 7u; /* MODE_ONLY_LPM probe if ONLINE hit INVALID_TRANSITION */
            else
                target = 0u; /* ONLINE */
        }
        cell.dms_last_target = target;
        if (target == 0u) cell.dms_set_mask |= 1u << 0;
        else if (target == 1u) cell.dms_set_mask |= 1u << 1;
        else if (target == 4u) cell.dms_set_mask |= 1u << 2;
        else if (target == 7u) cell.dms_set_mask |= 1u << 3;
        len = qmi_dms_build_set_op_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(), target);
        if (target == 0u) cell.dms_we_onlined = 1;
        cell.dms_retry_ms = now_ms + (cell.dms_online_fails >= 6u ? 5000ul : 2000ul);
    } else if (cell.st.enabled == 0u && cell.dms_we_onlined && cell.st.dms_mode == 0u && !cell.st.wds_up) {
        cell.dms_last_target = 1u;
        len = qmi_dms_build_set_op_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(), 1u);
        cell.dms_we_onlined = 0;
        cell.dms_retry_ms = now_ms + 2000ul;
    } else if (now_ms >= cell.dms_mode_ms) {
        len = qmi_dms_build_get_op_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.dms_mode_ms = now_ms + cell_poll_ms(cell.st.dms_mode >= 2u ? 1500ul : 5000ul);
    }
    if (len) cell_send(QMI_CLIENT_DMS, &cell.dms, &cell.dms_wait, cell.tx_buf, len, now_ms);
}

static void cell_tick_uim(unsigned long now_ms)
{
    if (!cell.uim.up) return;
    cell_expire_wait(&cell.uim_wait, now_ms, 3000ul);
    if (cell.uim_wait.waiting || now_ms < cell.uim_retry_ms) return;

    unsigned len = 0;
    if (!cell.uim_slot_done) {
        len = qmi_uim_build_get_slot_status(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.uim_retry_ms = now_ms + 1500ul;
    } else if (!cell.uim_card_known ||
               (cell.st.sim_state == FG_SIM_PIN_REQUIRED && cell.pin[0] && !cell.uim_pin_tried)) {
        if (cell.st.sim_state == FG_SIM_PIN_REQUIRED && cell.pin[0] && !cell.uim_pin_tried) {
            len = qmi_uim_build_verify_pin(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                           QMI_UIM_SESSION_PRIMARY_GW, cell.uim_aid, cell.uim_aid_len,
                                           QMI_UIM_PIN_ID_1, cell.pin);
            cell.uim_pin_tried = 1;
            cell.uim_retry_ms = now_ms + 1500ul;
        } else {
            len = qmi_uim_build_get_card_status(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
            cell.uim_status_ms = now_ms + cell_poll_ms(cell.st.sim_state == FG_SIM_ABSENT ? 2000ul : 1500ul);
            cell.uim_retry_ms = now_ms + 500ul;
        }
    } else if (!cell.uim_iccid_done && cell.st.sim_state != FG_SIM_ABSENT) {
        static const uint16_t iccid_path[] = {0x3F00u};
        cell.uim_pending_file = 1u;
        len = qmi_uim_build_read_transparent(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                             QMI_UIM_SESSION_PRIMARY_GW, 0, 0,
                                             0x2FE2u, iccid_path, 1u, 0u, 10u);
        cell.uim_retry_ms = now_ms + 1000ul;
    } else if (!cell.st.imsi_valid &&
               ((cell.st.sim_state == FG_SIM_READY && !cell.uim_imsi_done) ||
                (cell.st.sim_state == FG_SIM_PRESENT && cell.uim_imsi_tried < 2u))) {
        static const uint16_t usim_path[] = {0x3F00u, 0x7FFFu};
        uint8_t sess = QMI_UIM_SESSION_PRIMARY_GW;
        const uint8_t *aid = 0;
        uint8_t aid_len = 0;
        if (cell.st.sim_state == FG_SIM_PRESENT) {
            if (cell.uim_imsi_tried == 1u && cell.uim_aid_len > 0u) {
                sess = 0x04u; /* NON_PROVISIONING_SLOT1 with AID */
                aid = cell.uim_aid;
                aid_len = cell.uim_aid_len;
            }
            ++cell.uim_imsi_tried;
        }
        cell.uim_pending_file = 2u;
        len = qmi_uim_build_read_transparent(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                             sess, aid, aid_len,
                                             0x6F07u, usim_path, 2u, 0u, 9u);
        cell.uim_retry_ms = now_ms + 1000ul;
    } else if (cell.st.sim_state == FG_SIM_READY && cell.uim_imsi_done && !cell.uim_ad_done) {
        static const uint16_t usim_path[] = {0x3F00u, 0x7FFFu};
        cell.uim_pending_file = 3u;
        len = qmi_uim_build_read_transparent(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                             QMI_UIM_SESSION_PRIMARY_GW, 0, 0,
                                             0x6FADu, usim_path, 2u, 0u, 4u);
        cell.uim_retry_ms = now_ms + 1000ul;
    } else if (cell.st.sim_state != FG_SIM_READY &&
               cell.st.sim_state != FG_SIM_PUK_OR_BLOCKED &&
               now_ms >= cell.uim_status_ms) {
        len = qmi_uim_build_get_card_status(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        cell.uim_status_ms = now_ms + cell_poll_ms(cell.st.sim_state == FG_SIM_ABSENT ? 2000ul : 1500ul);
        cell.uim_retry_ms = now_ms + 500ul;
    }
    if (len && !cell_send(QMI_CLIENT_UIM, &cell.uim, &cell.uim_wait, cell.tx_buf, len, now_ms))
        cell.uim_pending_file = 0;
}

static unsigned cell_pdc_build_sel_mode(uint8_t *buf, unsigned cap, uint16_t txn,
                                          uint8_t mode, uint8_t config_type, uint32_t token)
{
    if (mode == 0u)
        return qmi_pdc_build_get_selected_config(buf, cap, txn, config_type, token);
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_PDC_GET_SELECTED_CONFIG);
    if (!off) return 0;
    if (mode == 1u) {
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x01u, (uint32_t)config_type)) return 0;
    } else if (mode == 2u) {
        if (!qmi_tlv_add_u8(buf, &off, cap, 0x01u, config_type)) return 0;
    } else if (mode == 3u) {
        if (!qmi_tlv_add_u8(buf, &off, cap, 0x01u, config_type) ||
            !qmi_tlv_add_u32(buf, &off, cap, 0x10u, token))
            return 0;
    } else {
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x10u, token) ||
            !qmi_tlv_add_u32(buf, &off, cap, 0x11u, (uint32_t)config_type))
            return 0;
    }
    return qmi_msg_finish(buf, off);
}

static unsigned cell_pdc_build_list_mode(uint8_t *buf, unsigned cap, uint16_t txn,
                                           uint8_t mode, uint8_t config_type, uint32_t token)
{
    if (mode == 0u)
        return qmi_pdc_build_list_configs(buf, cap, txn, config_type, token);
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_PDC_LIST_CONFIGS);
    if (!off) return 0;
    if (mode == 1u) {
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x01u, (uint32_t)config_type) ||
            !qmi_tlv_add_u32(buf, &off, cap, 0x10u, token))
            return 0;
    } else if (mode == 2u) {
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x01u, (uint32_t)config_type)) return 0;
    } else if (mode == 3u) {
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x10u, token) ||
            !qmi_tlv_add_u8(buf, &off, cap, 0x11u, config_type))
            return 0;
    } else if (mode == 4u) {
        if (!qmi_tlv_add_u8(buf, &off, cap, 0x01u, config_type)) return 0;
    } else if (mode == 6u) {
        if (!qmi_tlv_add_u32(buf, &off, cap, 0x10u, token) ||
            !qmi_tlv_add_u32(buf, &off, cap, 0x11u, (uint32_t)config_type) ||
            !qmi_tlv_add_u8(buf, &off, cap, 0x12u, 1u))
            return 0;
    }
    return qmi_msg_finish(buf, off);
}

static unsigned cell_pdc_build_info_u8(uint8_t *buf, unsigned cap, uint16_t txn,
                                       uint8_t config_type, const uint8_t *id, uint8_t id_len,
                                       uint32_t token)
{
    if (!id || !id_len || id_len > 32u) return 0;
    uint8_t spec[34];
    spec[0] = config_type;
    spec[1] = id_len;
    for (unsigned i = 0; i < id_len; ++i) spec[2u + i] = id[i];
    unsigned off = qmi_msg_init(buf, cap, QMI_CNTL_REQUEST, txn, QMI_PDC_GET_CONFIG_INFO);
    if (!off ||
        !qmi_tlv_add(buf, &off, cap, 0x01u, spec, (uint16_t)(2u + id_len)) ||
        !qmi_tlv_add_u32(buf, &off, cap, 0x10u, token))
        return 0;
    return qmi_msg_finish(buf, off);
}

static void cell_tick_pdc(unsigned long now_ms)
{
    if (!cell.pdc.up) return;
    cell_expire_wait(&cell.pdc_wait, now_ms, 3000ul);
    if (cell.pdc_wait.waiting || now_ms < cell.pdc_retry_ms) return;

    unsigned len = 0;
    if (!cell.pdc_ind_reg_done) {
        len = qmi_pdc_build_ind_register(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(), 1u);
        if (len) {
            cell.pdc_retry_ms = now_ms + 1500ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms))
                cell.pdc_retry_ms = 0;
        }
    } else if (!cell.pdc_sel_req_done) {
        cell.pdc_query_type = QMI_PDC_CONFIG_SOFTWARE;
        len = cell_pdc_build_sel_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                      cell.pdc_sel_mode, QMI_PDC_CONFIG_SOFTWARE, ++cell.pdc_token);
        if (len) {
            cell.pdc_sel_req_done = 1;
            cell.pdc_sel_deadline_ms = now_ms + 1000ul;
            cell.pdc_retry_ms = now_ms + 100ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms)) {
                cell.pdc_sel_req_done = 0;
                cell.pdc_retry_ms = 0;
            }
        }
    } else if (cell.pdc_sel_ind_done && cell.pdc_sel_id_len && !cell.pdc_info_req_done) {
        len = (cell.pdc_info_mode == 0u)
              ? qmi_pdc_build_get_config_info(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                              QMI_PDC_CONFIG_SOFTWARE, cell.pdc_sel_id,
                                              cell.pdc_sel_id_len, ++cell.pdc_token)
              : cell_pdc_build_info_u8(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                       QMI_PDC_CONFIG_SOFTWARE, cell.pdc_sel_id,
                                       cell.pdc_sel_id_len, ++cell.pdc_token);
        if (len) {
            cell.pdc_info_req_done = 1;
            cell.pdc_retry_ms = now_ms + 200ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms)) {
                cell.pdc_info_req_done = 0;
                cell.pdc_retry_ms = 0;
            }
        }
    } else if (!cell.pdc_list_req_done &&
               (cell.pdc_sel_ind_done || now_ms >= cell.pdc_sel_deadline_ms)) {
        cell.pdc_query_type = QMI_PDC_CONFIG_SOFTWARE;
        len = cell_pdc_build_list_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                       cell.pdc_list_mode, QMI_PDC_CONFIG_SOFTWARE, ++cell.pdc_token);
        if (len) {
            cell.pdc_list_req_done = 1;
            cell.pdc_list_deadline_ms = now_ms + 800ul;
            cell.pdc_retry_ms = now_ms + 800ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms)) {
                cell.pdc_list_req_done = 0;
                cell.pdc_retry_ms = 0;
            }
        }
    } else if (!cell.pdc_list_ind_done && cell.pdc_list_ok_rsp && !cell.pdc_multi_retried &&
               now_ms >= cell.pdc_list_deadline_ms) {
        /* If page 1 stopped with more_indications=1, retry once with TLV 0x12 (multi_support=1). */
        cell.pdc_query_type = QMI_PDC_CONFIG_SOFTWARE;
        cell.pdc_multi_retried = 1;
        cell.pdc_list_mode = 6u;
        cell.pdc_list_deadline_ms = now_ms + 800ul;
        len = cell_pdc_build_list_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                       cell.pdc_list_mode, QMI_PDC_CONFIG_SOFTWARE, ++cell.pdc_token);
        if (len) {
            cell.pdc_retry_ms = now_ms + 800ul;
            (void)cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms);
        }
    } else if (!cell.pdc_list_ind_done && cell.pdc_multi_retried &&
               now_ms >= cell.pdc_list_deadline_ms) {
        cell.pdc_list_ind_done = 1;
        cell.pdc_retry_ms = 0;
    } else if (cell.pdc_list_ind_done && cell.pdc_list_ok_rsp &&
               cell.st.pdc_configs_seen == 0u && !cell.pdc_plat_tried) {
        cell.pdc_query_type = QMI_PDC_CONFIG_PLATFORM;
        len = cell_pdc_build_list_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                       cell.pdc_list_mode, QMI_PDC_CONFIG_PLATFORM, ++cell.pdc_token);
        if (len) {
            cell.pdc_plat_tried = 1;
            cell.pdc_retry_ms = now_ms + 1500ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms)) {
                cell.pdc_plat_tried = 0;
                cell.pdc_retry_ms = 0;
            }
        }
    } else if (cell.pdc_list_ind_done && (!cell.pdc_sel_id_len || cell.pdc_info_done) &&
               !cell.st.pdc_tmo_matched && cell.pdc_listed_cursor < cell.pdc_listed_count) {
        const struct QmiPdcConfigEntry *e = &cell.pdc_listed[cell.pdc_listed_cursor];
        len = (cell.pdc_used_u32 || cell.pdc_info_mode == 0u)
              ? qmi_pdc_build_get_config_info(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                              e->config_type, e->id, e->id_len, ++cell.pdc_token)
              : cell_pdc_build_info_u8(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                       e->config_type, e->id, e->id_len, ++cell.pdc_token);
        if (len) {
            cell.pdc_retry_ms = now_ms + 300ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms))
                cell.pdc_retry_ms = 0;
        } else {
            ++cell.pdc_listed_cursor;
        }
    } else if (cell.pdc_list_ind_done && (cell.pdc_sel_ind_done || now_ms >= cell.pdc_sel_deadline_ms) &&
               (!cell.pdc_sel_id_len || cell.pdc_info_done) &&
               (cell.st.pdc_tmo_matched || cell.pdc_listed_cursor >= cell.pdc_listed_count) &&
               !cell.pdc_hw_sel_req_done) {
        cell.pdc_query_type = QMI_PDC_CONFIG_PLATFORM;
        len = cell_pdc_build_sel_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                      cell.pdc_hw_sel_mode, QMI_PDC_CONFIG_PLATFORM, ++cell.pdc_token);
        if (len) {
            cell.pdc_hw_sel_req_done = 1;
            cell.pdc_hw_sel_deadline_ms = now_ms + 800ul;
            cell.pdc_retry_ms = now_ms + 800ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms)) {
                cell.pdc_hw_sel_req_done = 0;
                cell.pdc_retry_ms = 0;
            }
        }
    } else if (cell.pdc_hw_sel_req_done && !cell.pdc_hw_sel_ind_done &&
               now_ms >= cell.pdc_hw_sel_deadline_ms) {
        cell.pdc_hw_sel_ind_done = 1;
        cell.pdc_retry_ms = 0;
    } else if (cell.pdc_hw_sel_ind_done && !cell.pdc_plat_tried && cell.pdc_list_ok_rsp) {
        cell.pdc_query_type = QMI_PDC_CONFIG_PLATFORM;
        len = cell_pdc_build_list_mode(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                       cell.pdc_list_mode, QMI_PDC_CONFIG_PLATFORM, ++cell.pdc_token);
        if (len) {
            cell.pdc_plat_tried = 1;
            cell.pdc_retry_ms = now_ms + 800ul;
            if (!cell_send(QMI_CLIENT_PDC, &cell.pdc, &cell.pdc_wait, cell.tx_buf, len, now_ms)) {
                cell.pdc_plat_tried = 0;
                cell.pdc_retry_ms = 0;
            }
        }
    }
}

static void cell_tick_nas(unsigned long now_ms)
{
    if (!cell.nas.up) return;
    cell_expire_wait(&cell.nas_wait, now_ms, 3000ul);
    if (cell.nas_wait.waiting) return;

    unsigned len = 0;
    if (cell.st.enabled == 1u && !cell.st.probe_only &&
        cell.st.dms_mode == 0u && !cell.nas_pref_set) {
        len = qmi_nas_build_set_sys_sel_pref(cell.tx_buf, sizeof(cell.tx_buf),
                                             cell_alloc_txn(), QMI_NAS_RAT_MODE_LTE, 0u);
        if (len && cell_send(QMI_CLIENT_NAS, &cell.nas, &cell.nas_wait, cell.tx_buf, len, now_ms))
            cell.nas_pref_set = 1;
        return;
    }

    if (cell.st.nas_registered == 1u && now_ms >= cell.nas_sig_ms) {
        len = qmi_nas_build_get_signal_info(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        if (len) {
            int ok = cell_send(QMI_CLIENT_NAS, &cell.nas, &cell.nas_wait, cell.tx_buf, len, now_ms);
            cell.nas_sig_ms = now_ms + (ok ? cell_poll_ms(3000ul) : 250ul);
        }
        return;
    }

    if (cell.st.nas_registered == 1u && now_ms >= cell.nas_band_ms) {
        len = qmi_nas_build_get_rf_band_info(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        if (len) {
            int ok = cell_send(QMI_CLIENT_NAS, &cell.nas, &cell.nas_wait, cell.tx_buf, len, now_ms);
            cell.nas_band_ms = now_ms + (ok ? cell_poll_ms(5000ul) : 250ul);
        }
        return;
    }

    unsigned long srv_period = (cell.st.nas_registered == 1u && cell.st.wds_up) ? 5000ul : 1000ul;
    if (now_ms >= cell.nas_srv_ms) {
        len = qmi_nas_build_get_serving_system(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn());
        if (len) {
            int ok = cell_send(QMI_CLIENT_NAS, &cell.nas, &cell.nas_wait, cell.tx_buf, len, now_ms);
            cell.nas_srv_ms = now_ms + (ok ? cell_poll_ms(srv_period) : 250ul);
        }
    }
}

static void cell_tick_wds_one(struct WdsClientState *wc, unsigned long now_ms, int want_up)
{
    if (!cell.wds.up) return;
    cell_expire_wait(&wc->wait, now_ms, 5000ul);
    if (wc->wait.waiting || now_ms < wc->retry_ms) return;

    unsigned len = 0;
    if (!want_up || wc->stop_requested) {
        if (wc->active && wc->pkt_handle) {
            len = qmi_wds_build_stop_network(cell.tx_buf, sizeof(cell.tx_buf),
                                             cell_alloc_txn(), wc->pkt_handle);
            wc->retry_ms = now_ms + 1000ul;
            if (len) cell_send(wc->local_port, &cell.wds, &wc->wait, cell.tx_buf, len, now_ms);
        } else {
            wc->stop_requested = 0;
        }
        return;
    }

    if (wc->permanent_fail || cell.st.sim_state != FG_SIM_READY ||
        cell.st.nas_registered != 1u || !cell.st.ps_attached) return;

    if (!wc->mux_bound) {
        len = qmi_wds_build_bind_mux_data_port(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                               cell.mux_ep_type, cell.mux_iface_id,
                                               cell.st.mux_id, QMI_WDS_CLIENT_TETHERED);
    } else if (!wc->ip_pref_set) {
        len = qmi_wds_build_set_ip_family(cell.tx_buf, sizeof(cell.tx_buf),
                                          cell_alloc_txn(), wc->ip_family);
    } else if (!wc->active) {
        len = qmi_wds_build_start_network(cell.tx_buf, sizeof(cell.tx_buf), cell_alloc_txn(),
                                          cell.st.apn, wc->ip_family);
    } else if (!wc->settings_ok) {
        /* Request IP, DNS, Gateway, MTU, IP family, Ext tech, Operator Reserved PCO. */
        len = qmi_wds_build_get_current_settings(cell.tx_buf, sizeof(cell.tx_buf),
                                                 cell_alloc_txn(), 0x0003bf10u);
    } else if ((wc == &cell.wds_c[0] || !cell.wds_c[0].active) &&
               now_ms >= cell.wds_rate_ms) {
        len = qmi_wds_build_get_channel_rate(cell.tx_buf, sizeof(cell.tx_buf),
                                             cell_alloc_txn());
        if (len) {
            wc->retry_ms = now_ms + 1000ul;
            cell.wds_rate_ms = now_ms + cell_poll_ms(3000ul);
            cell_send(wc->local_port, &cell.wds, &wc->wait, cell.tx_buf, len, now_ms);
        }
        return;
    }
    if (len) {
        wc->retry_ms = now_ms + 1000ul;
        cell_send(wc->local_port, &cell.wds, &wc->wait, cell.tx_buf, len, now_ms);
    }
}

void fg_cell_qmi_on_modem_reset(int resetting)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
    cell_modem_resetting = (uint8_t)(resetting != 0);
    if (!cell_modem_resetting) {
        cell_update_state();
        return;
    }
    fg_cell_qmi_on_service(QMI_SVC_WDS, 0u, cell.wds.node, cell.wds.port, 0);
    fg_cell_qmi_on_service(QMI_SVC_NAS, 0u, cell.nas.node, cell.nas.port, 0);
    fg_cell_qmi_on_service(QMI_SVC_PDC, 0u, cell.pdc.node, cell.pdc.port, 0);
    fg_cell_qmi_on_service(QMI_SVC_UIM, 0u, cell.uim.node, cell.uim.port, 0);
    fg_cell_qmi_on_service(QMI_SVC_DMS, 0u, cell.dms.node, cell.dms.port, 0);
    cell.dms_wait.waiting = 0u;
    cell.uim_wait.waiting = 0u;
    cell.pdc_wait.waiting = 0u;
    cell.nas_wait.waiting = 0u;
    cell.wds_c[0].wait.waiting = 0u;
    cell.wds_c[1].wait.waiting = 0u;
    cell.st.dms_mode = 0xffu;
    cell.st.nas_registered = 0u;
    cell.st.ps_attached = 0u;
    cell.st.roaming = 0u;
    cell.st.rat = 0u;
    cell.st.rsrp_dbm = 0;
    cell.st.rsrq_db = 0;
    cell.st.snr_tenth_db = 0;
    cell.st.rssi_dbm = 0;
    cell_clear_rf_band();
    cell_clear_chan_rate();
    cell_clear_wds_addresses(1, 1);
#ifdef FOGONA_RADIO
    if (cell.ipa_clk_voted) {
        fg_cell_ipa_set_clock_active(0);
        fg_ipa_clock_vote(0);
        cell.ipa_clk_voted = 0u;
    }
#endif
    cell_update_state();
}

void fg_cell_qmi_tick(unsigned long now_ms)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
    if (cell_modem_resetting) {
#ifdef FOGONA_RADIO
        if (cell.ipa_clk_voted) {
            fg_cell_ipa_set_clock_active(0);
            fg_ipa_clock_vote(0);
            cell.ipa_clk_voted = 0u;
        }
#endif
        return;
    }
    cell_sync_registry();
    cell_tick_dms(now_ms);
    cell_tick_uim(now_ms);
    cell_tick_pdc(now_ms);
    cell_tick_nas(now_ms);

    cell_tick_park(now_ms);
    int data_on = (cell.st.enabled == 1u && !cell.st.probe_only);
    int want_data = data_on && !cell.parked;
    int want_v6 = want_data && (cell.st.ip_family == QMI_WDS_IP_FAMILY_IPV6 ||
                              cell.st.ip_family == QMI_WDS_IP_FAMILY_DUAL);
    int want_v4 = want_data && (cell.st.ip_family == QMI_WDS_IP_FAMILY_IPV4 ||
                              cell.st.ip_family == QMI_WDS_IP_FAMILY_DUAL);
    cell_tick_wds_one(&cell.wds_c[0], now_ms, want_v6);
    cell_tick_wds_one(&cell.wds_c[1], now_ms, want_v4);
#ifdef FOGONA_RADIO
    fg_gpu_votes_tick(now_ms);
    if (data_on) {
        if (!cell.ipa_clk_voted && now_ms >= cell.ipa_clk_retry_ms) {
            int ok = fg_ipa_clock_vote(1);
            cell_log("cell: IPA clock vote ", (unsigned long)(ok != 0));
            if (ok) {
                cell.ipa_clk_voted = 1;
                fg_cell_ipa_set_clock_active(1);
            } else {
                cell.ipa_clk_retry_ms = now_ms + 2000ul;
            }
        }
    } else if (cell.st.enabled == 0u && cell.ipa_clk_voted && !cell.st.wds_up) {
        fg_cell_ipa_set_clock_active(0);
        fg_ipa_clock_vote(0);
        cell.ipa_clk_voted = 0;
        cell.ipa_clk_retry_ms = 0;
    }
    fg_cell_ipa_poll();
#endif
    cell_update_state();
}

#ifdef FOGONA_RADIO
static uint64_t cell_handoff_digest(void)
{
    unsigned rw_files = 0, rw_bytes = 0, rw_writes = 0;
    unsigned svc_seen = 0, del_seen = 0, cont_frames = 0;
    unsigned ro_seeded = 0, ro_hits = 0, ro_mask = 0;
    fg_tftp_ram_stats(&rw_files, &rw_bytes, &rw_writes);
    fg_qrtr_stats(&svc_seen, &del_seen, &cont_frames);
    fg_tftp_ro_stats(&ro_seeded, &ro_hits, &ro_mask);

    uint64_t h = 0x9e3779b97f4a7c15ull;
    h = (h * 1315423911ull) ^ ((uint64_t)cell.st.state |
                                 ((uint64_t)cell.st.sim_state << 8) |
                                 ((uint64_t)cell.st.dms_mode << 16) |
                                 ((uint64_t)cell.st.nas_registered << 24) |
                                 ((uint64_t)cell.st.ps_attached << 32) |
                                 ((uint64_t)cell.st.wds_up << 40) |
                                 ((uint64_t)cell.st.signal_bars << 48) |
                                 ((uint64_t)cell.st.enabled << 56));
    h = (h * 1315423911ull) ^ ((uint64_t)cell.st.qmi_tx_count |
                                 ((uint64_t)cell.st.qmi_rx_count << 32));
    h = (h * 1315423911ull) ^ ((uint64_t)cell.st.qmi_err_count |
                                 ((uint64_t)cell.st.last_wds_err << 32) |
                                 ((uint64_t)cell.st.pdc_configs_seen << 48));
    h = (h * 1315423911ull) ^ ((uint64_t)svc_seen |
                                 ((uint64_t)del_seen << 16) |
                                 ((uint64_t)rw_writes << 32) |
                                 ((uint64_t)ro_hits << 48));
    h = (h * 1315423911ull) ^ ((uint64_t)fg_memshare_non1_count() |
                                 ((uint64_t)cell.st.mtu << 16) |
                                 ((uint64_t)cell.st.imei_valid << 32) |
                                 ((uint64_t)cell.st.iccid_valid << 33) |
                                 ((uint64_t)cell.st.imsi_valid << 34) |
                                 ((uint64_t)cell.st.pdc_tmo_matched << 35) |
                                 ((uint64_t)cell.st.rf_band_valid << 36) |
                                 ((uint64_t)cell.st.chan_rate_valid << 37) |
                                 ((uint64_t)(uint16_t)cell.st.rsrp_dbm << 48));
    h = (h * 1315423911ull) ^ ((uint64_t)(uint8_t)cell.st.rssi_dbm |
                                 ((uint64_t)(uint8_t)cell.st.rsrq_db << 8) |
                                 ((uint64_t)(uint16_t)cell.st.snr_tenth_db << 16) |
                                 ((uint64_t)cell.st.lte_band << 32) |
                                 ((uint64_t)cell.st.lte_dl_bw_tenths << 48));
    h = (h * 1315423911ull) ^ ((uint64_t)cell.st.lte_earfcn |
                                 ((uint64_t)cell.st.wds_cur_tx_bps << 32));
    h = (h * 1315423911ull) ^ ((uint64_t)cell.st.wds_cur_rx_bps |
                                 ((uint64_t)cell.st.wds_max_tx_bps << 32));
    h = (h * 1315423911ull) ^ ((uint64_t)cell.st.wds_max_rx_bps |
                                 ((uint64_t)cell.st.lte_qmi_band << 32));
    return h;
}
#endif

void fg_cell_qmi_poll(void)
{
    unsigned long now_ms = fg_modem_now_ms();
#ifdef FOGONA_RADIO
    fg_cell_qmi_set_rest(fg_radio_rest());
#endif
    fg_cell_qmi_tick(now_ms);
#ifdef FOGONA_RADIO
    uint64_t sig = cell_handoff_digest();
    if (!qmi_handoff_pub_valid || sig != qmi_last_handoff_sig ||
        now_ms - qmi_last_handoff_ms >= 250ul) {
        qmi_handoff_pub_valid = 1u;
        qmi_last_handoff_sig = sig;
        qmi_last_handoff_ms = now_ms;
        fg_cell_publish_handoff(FG_WLAN_HANDOFF);
    }
#endif
}

uint32_t fg_cell_bearer_generation(void)
{
    if (!cell.send_fn) fg_cell_qmi_reset();
    return qmi_bearer_gen;
}

int fg_cell_qmi_status(struct FgCellQmiStatus *out)
{
    if (!out) return 0;
    if (!cell.send_fn) fg_cell_qmi_reset();
    *out = cell.st;
    return 1;
}

int fg_cell_probe_snapshot(struct FgCellQmiStatus *out)
{
    return fg_cell_qmi_status(out);
}

void fg_cell_publish_handoff(uintptr_t handoff_page_addr)
{
    if (!handoff_page_addr) return;
    if (!cell.send_fn) fg_cell_qmi_reset();
    volatile struct FgCellHandoff *h =
        (volatile struct FgCellHandoff *)(handoff_page_addr + FG_CELL_HANDOFF_OFFSET);
    unsigned rw_files = 0, rw_bytes = 0, rw_writes = 0;
    fg_tftp_ram_stats(&rw_files, &rw_bytes, &rw_writes);
    unsigned svc_seen = 0, del_seen = 0, cont_frames = 0;
    fg_qrtr_stats(&svc_seen, &del_seen, &cont_frames);
    unsigned tx_ok = 0, tx_no_intent = 0, tx_fifo_full = 0, rx_done_cnt = 0;
    unsigned intents_free = 0, resume_rx_cnt = 0;
    fg_qrtr_debug_stats(&tx_ok, &tx_no_intent, &tx_fifo_full, &rx_done_cnt, &intents_free, &resume_rx_cnt);
    (void)tx_ok;
    (void)rx_done_cnt;

    h->magic = FG_CELL_HANDOFF_MAGIC;
    h->state = cell.st.state;
    h->sim_state = ((uint32_t)cell.uim_app_type << 24) |
                   ((uint32_t)(cell.uim_perso_state & 0x0fu) << 20) |
                   ((uint32_t)(cell.uim_error_code & 0x0fu) << 16) |
                   ((uint32_t)cell.uim_app_state << 8) |
                   (uint32_t)cell.st.sim_state;
    h->dms_mode = ((uint32_t)cell.dms_last_err << 16) |
                  ((uint32_t)cell.dms_online_fails << 8) |
                  (uint32_t)cell.st.dms_mode;
    h->nas_reg = cell.st.nas_registered;
    h->rat = cell.st.rat;
    h->rsrp_dbm = cell.st.rsrp_dbm;
    h->signal_bars = cell.st.signal_bars;
    h->wds_up = cell.st.wds_up;
    h->ipv4_addr = cell.st.ipv4_addr;
    uint32_t pdc_bits = ((uint32_t)(cell.pdc_last_err & 0xffu) << 24) |
                        ((uint32_t)(cell.pdc_list_mode & 0x7u) << 21) |
                        (cell.pdc_list_ok_rsp ? (1u << 20) : 0u) |
                        (cell.pdc_sel_ok_rsp ? (1u << 19) : 0u) |
                        (cell.pdc_list_ind_done ? (1u << 18) : 0u) |
                        (cell.pdc_sel_ind_done ? (1u << 17) : 0u);
    h->pdc_info = pdc_bits | ((uint32_t)cell.st.pdc_selected_ok << 16) | cell.st.pdc_configs_seen;
    uint32_t svc_bits = (cell.dms.up ? (1u << 8) : 0u) |
                        (cell.uim.up ? (1u << 9) : 0u) |
                        (cell.pdc.up ? (1u << 10) : 0u) |
                        (cell.nas.up ? (1u << 11) : 0u) |
                        (cell.wds.up ? (1u << 12) : 0u);
    if (cell.lookup_fn) {
        unsigned n = 0, p = 0, inst = 0;
        if (cell.lookup_fn(QMI_SVC_WDA, &n, &p, &inst)) svc_bits |= (1u << 13);
        if (cell.lookup_fn(QMI_SVC_IPA, &n, &p, &inst) ||
            cell.lookup_fn(QMI_SVC_DFS, &n, &p, &inst)) svc_bits |= (1u << 14);
        if (cell.lookup_fn(QMI_SVC_LOC, &n, &p, &inst)) svc_bits |= (1u << 15);
        if (cell.lookup_fn(0x45u, &n, &p, &inst))       svc_bits |= (1u << 16);
    }
    uint32_t diag_bits = (tx_no_intent > 0u ? (1u << 17) : 0u) |
                         (tx_fifo_full > 0u ? (1u << 18) : 0u) |
                         (resume_rx_cnt > 0u ? (1u << 19) : 0u) |
                         ((uint32_t)(cell.st.qmi_err_count > 15u ? 15u : cell.st.qmi_err_count) << 20) |
                         ((uint32_t)(intents_free > 255u ? 255u : intents_free) << 24);
    h->flags = (cell.st.imei_valid ? 1u : 0u) |
               (cell.st.iccid_valid ? 2u : 0u) |
               (cell.st.imsi_valid ? 4u : 0u) |
               (cell.st.probe_only ? 8u : 0u) |
               (cell.st.slot_present ? 16u : 0u) |
               (cell.st.ps_attached ? 32u : 0u) |
               (cell.st.pdc_tmo_matched ? 64u : 0u) |
               svc_bits | diag_bits;
    h->tx_rx = ((cell.st.qmi_tx_count & 0xffffu) << 16) | (cell.st.qmi_rx_count & 0xffffu);
    h->last_wds_err = cell.st.last_wds_err;
    h->tftp_rw_files = (rw_files & 0xffu) | (fg_wl_diag_word() & ~0xffu);
    h->tftp_rw_bytes = (rw_bytes & 0xffffu) | ((fg_tftp_rw_diag_mask() & 0xffffu) << 16);
    {
        unsigned ro_seeded = 0, ro_hits = 0, ro_mask = 0;
        fg_tftp_ro_stats(&ro_seeded, &ro_hits, &ro_mask);
        (void)ro_seeded;
        volatile struct FgRfsPreseedHandoff *rh =
            (volatile struct FgRfsPreseedHandoff *)(handoff_page_addr + FG_RFS_PRESEED_HANDOFF_OFFSET);
        if (rh->magic == FG_RFS_PRESEED_HANDOFF_MAGIC) {
            rh->runtime_hits = ro_hits;
            rh->runtime_hit_mask = ro_mask;
        }
    }
    h->memshare_non1 = fg_memshare_non1_count();
    h->qrtr_services_seen = svc_seen;
    h->qrtr_del_seen = del_seen;
    h->glink_cont_frames = cont_frames;
    for (unsigned i = 0; i < sizeof(h->imei); ++i) h->imei[i] = cell.st.imei[i];
    for (unsigned i = 0; i < sizeof(h->iccid); ++i) h->iccid[i] = cell.st.iccid[i];
    for (unsigned i = 0; i < sizeof(h->mcc); ++i) h->mcc[i] = cell.st.mcc[i];
    for (unsigned i = 0; i < sizeof(h->mnc); ++i) h->mnc[i] = cell.st.mnc[i];
    char crash_buf[128];
    crash_buf[0] = 0;
    fg_modem_crash_copy(crash_buf, sizeof(crash_buf));
    for (unsigned i = 0; i < sizeof(h->crash_reason); ++i) h->crash_reason[i] = crash_buf[i];
    {
        uint64_t svc_mask_lo = 0;
        uint16_t extra_svcs[6] = {0};
        uint32_t drop_diag = 0, lookup_diag = 0;
        char glink_other[16];
        glink_other[0] = 0;
        fg_qrtr_diag_snapshot(&svc_mask_lo, extra_svcs, &drop_diag, &lookup_diag, glink_other);
        h->qrtr_svc_mask_lo = svc_mask_lo;
        for (unsigned i = 0; i < 6u; ++i) h->qrtr_extra_svcs[i] = extra_svcs[i];
        h->qrtr_drop_diag = drop_diag;
        h->qrtr_lookup_diag = lookup_diag;
        h->rmtfs_diag = fg_rmtfs_diag();
        uint32_t ms_bytes = 0;
        h->memshare_diag = fg_memshare_diag(&ms_bytes);
        h->memshare_last_bytes = ms_bytes;
        h->dms_cap_diag = ((uint32_t)(cell.dms_act_state & 0x7fffu)) |
                          (cell.dms_has_act ? (1u << 15) : 0u) |
                          ((uint32_t)(cell.dms_sim_cap & 0x7fu) << 16) |
                          (cell.dms_has_cap ? (1u << 23) : 0u) |
                          ((uint32_t)(cell.dms_data_cap & 0x0fu) << 24) |
                          ((uint32_t)(cell.dms_num_rats > 15u ? 15u : cell.dms_num_rats) << 28);
        for (unsigned i = 0; i < sizeof(h->glink_other_ch); ++i)
            h->glink_other_ch[i] = glink_other[i];
        for (unsigned i = 0; i < sizeof(h->pdc_label); ++i)
            h->pdc_label[i] = cell.st.pdc_selected_label[i];
        h->dms_band_cap = cell.dms_band_cap;
        h->dms_lte_bands = cell.dms_lte_bands;
        h->pdc_diag2 = ((uint32_t)(cell.pdc_sel_err & 0xffu)) |
                       ((uint32_t)(cell.pdc_hw_sel_err & 0xffu) << 8) |
                       (cell.pdc_hw_selected_ok ? (1u << 16) : 0u) |
                       (cell.pdc_sw_pend_ok ? (1u << 17) : 0u) |
                       (cell.pdc_hw_pend_ok ? (1u << 18) : 0u) |
                       (cell.pdc_hw_sel_ind_done ? (1u << 19) : 0u) |
                       (cell.dms_band_done ? (1u << 20) : 0u) |
                       (cell.dms_has_band ? (1u << 21) : 0u) |
                       ((uint32_t)(cell.pdc_hw_configs_seen & 0xffu) << 24);
        h->mtu = cell.st.mtu;
        h->rf_qual_diag = ((uint32_t)(uint8_t)(int8_t)cell.st.rssi_dbm) |
                          ((uint32_t)(uint8_t)cell.st.rsrq_db << 8) |
                          ((uint32_t)(uint16_t)cell.st.snr_tenth_db << 16);
        h->lte_band_info = ((uint32_t)cell.st.lte_band) |
                           ((uint32_t)cell.st.lte_qmi_band << 16);
        h->lte_bw_flags = ((uint32_t)cell.st.lte_dl_bw_tenths) |
                          (cell.st.rf_band_valid ? (1u << 8) : 0u) |
                          (cell.st.chan_rate_valid ? (1u << 9) : 0u);
        h->lte_earfcn = cell.st.lte_earfcn;
        h->wds_cur_tx_bps = cell.st.wds_cur_tx_bps;
        h->wds_cur_rx_bps = cell.st.wds_cur_rx_bps;
        h->wds_max_tx_bps = cell.st.wds_max_tx_bps;
        h->wds_max_rx_bps = cell.st.wds_max_rx_bps;
    }
    {
        struct FgCellDiagHandoff diag = {0};
        const volatile struct FgCellDiagHandoff *prev_d =
            (const volatile struct FgCellDiagHandoff *)(handoff_page_addr + FG_CELL_DIAG_HANDOFF_OFFSET);
        if (prev_d->magic == FG_CELL_DIAG_HANDOFF_MAGIC) {
            diag.mmi_smem_status = prev_d->mmi_smem_status;
            diag.mmi_smem_rev = prev_d->mmi_smem_rev;
            diag.mmi_smem_radio = prev_d->mmi_smem_radio;
            for (unsigned i = 0; i < sizeof(diag.mmi_smem_dev); ++i)
                diag.mmi_smem_dev[i] = prev_d->mmi_smem_dev[i];
        }
        diag.magic = FG_CELL_DIAG_HANDOFF_MAGIC;
        diag.offline_reason = cell.dms_offline_reason;
        diag.offline_reason_valid = cell.dms_offline_reason_valid;
        diag.hw_restricted_mode = cell.dms_hw_restricted;
        diag.hw_restricted_valid = cell.dms_hw_restricted_valid;
        diag.imei_valid = cell.st.imei_valid;
        diag.dms_set_mask = cell.dms_set_mask;
        fg_tftp_diag_snapshot(&diag);
        volatile uint8_t *dst_d =
            (volatile uint8_t *)(handoff_page_addr + FG_CELL_DIAG_HANDOFF_OFFSET);
        const uint8_t *src_d = (const uint8_t *)&diag;
        for (unsigned i = 0; i < sizeof(diag); ++i) dst_d[i] = src_d[i];
    }
}
