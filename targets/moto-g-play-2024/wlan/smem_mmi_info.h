#ifndef FOGONA_SMEM_MMI_INFO_H
#define FOGONA_SMEM_MMI_INFO_H

#include <stddef.h>
#include <stdint.h>

/*
 * Stock Motorola Moto G Play 2024 (fogona) global SMEM item 134 (SMEM_ID_VENDOR0)
 * publisher, matching mmi_info.ko + smem.ko for pre-PAS modem RF card selection.
 *
 * Safe to call from AArch64 freestanding loader with MMU/D-cache off (byte-wise
 * FDT reads, 32-bit aligned volatile SMEM/MMIO accesses, zero external libc).
 */

enum {
    FG_SMEM_REGION_SIZE = 0x200000u,
    FG_SMEM_TOC_OFFSET = 0x1ff000u,
    FG_SMEM_ITEM_MMI_UNIT_INFO = 134u, /* 0x86: SMEM_ID_VENDOR0 */
    FG_SMEM_MMI_UNIT_INFO_SIZE = 1024u,
    FG_SMEM_MMI_VERSION = 3u,
    FG_SMEM_TOC_MAGIC = 0x434f5424u,    /* "$TOC" */
    FG_SMEM_PRT_MAGIC = 0x54525024u,    /* "$PRT" */
    FG_SMEM_ENTRY_CANARY = 0xa5a5u,
    FG_SMEM_GLOBAL_HOSTS = 0xfffefffeu, /* host0=0xfffe, host1=0xfffe */
    FG_SMEM_LEGACY_ITEMS = 512u,
    FG_SMEM_LEGACY_TABLE_END = 0xd0u + FG_SMEM_LEGACY_ITEMS * 16u, /* 0x20d0 */
    FG_SMEM_AP_LOCK_OWNER = 1u,
};

enum {
    FG_MMI_SMEM_OK = 1u << 0,
    FG_MMI_SMEM_V12 = 1u << 1,
    FG_MMI_SMEM_V11 = 1u << 2,
    FG_MMI_SMEM_REUSED = 1u << 3,
    FG_MMI_SMEM_FDT_OK = 1u << 4,
    FG_MMI_SMEM_HAS_DEV = 1u << 5,
    FG_MMI_SMEM_HAS_RADIO = 1u << 6,
};

struct FgMmiSmemDiag {
    uint32_t status;        /* bit0=ok, bit1=v12, bit2=v11, bit3=reused, bit4=fdt_ok, bit5=has_dev, bit6=has_radio, bits[15:8]=smem_ver, bits[31:16]=alloc_bytes */
    uint32_t system_rev;    /* 0x004 */
    uint32_t radio;         /* 0x138 hex radio */
    uint32_t pu_reason;     /* 0x13c */
    uint8_t  device[16];    /* 0x114 androidboot.device= */
    uint8_t  radio_str[16]; /* 0x140 androidboot.radio= */
    uint8_t  carrier[16];   /* 0x072 androidboot.carrier= */
};

struct FgMmiUnitInfo {
    uint32_t version;                      /* 0x000: 3 */
    uint32_t system_rev;                   /* 0x004: /chosen/linux,hwrev */
    uint32_t system_serial_low;            /* 0x008: /chosen/linux,seriallow */
    uint32_t system_serial_high;           /* 0x00c: /chosen/linux,serialhigh */
    uint8_t  machine[33];                  /* 0x010: "" */
    uint8_t  barcode[65];                  /* 0x031: androidboot.serialno= */
    uint8_t  carrier[65];                  /* 0x072: androidboot.carrier= */
    uint8_t  baseband[97];                 /* 0x0b3: /chosen/mmi,baseband */
    uint8_t  device[33];                   /* 0x114: androidboot.device= */
    uint8_t  pad_135[3];                   /* 0x135..0x137 */
    uint32_t radio;                        /* 0x138: hex androidboot.radio= */
    uint32_t pu_reason;                    /* 0x13c: /chosen/mmi,powerup_reason */
    uint8_t  radio_str[33];                /* 0x140: androidboot.radio= */
    uint8_t  reserved[FG_SMEM_MMI_UNIT_INFO_SIZE - 0x161u]; /* 0x161..0x3ff */
};

_Static_assert(sizeof(struct FgMmiUnitInfo) == FG_SMEM_MMI_UNIT_INFO_SIZE, "FgMmiUnitInfo size must be 1024");
_Static_assert(offsetof(struct FgMmiUnitInfo, version) == 0x000u, "version offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, system_rev) == 0x004u, "system_rev offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, system_serial_low) == 0x008u, "system_serial_low offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, system_serial_high) == 0x00cu, "system_serial_high offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, machine) == 0x010u, "machine offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, barcode) == 0x031u, "barcode offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, carrier) == 0x072u, "carrier offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, baseband) == 0x0b3u, "baseband offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, device) == 0x114u, "device offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, radio) == 0x138u, "radio offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, pu_reason) == 0x13cu, "pu_reason offset");
_Static_assert(offsetof(struct FgMmiUnitInfo, radio_str) == 0x140u, "radio_str offset");

static inline uint32_t fg_mmi_be32(const uint8_t *p)
{
    return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) |
           ((uint32_t)p[2] << 8) | (uint32_t)p[3];
}

static inline uint32_t fg_mmi_le32(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static inline uint64_t fg_mmi_be_addr(const uint8_t *p, uint32_t len)
{
    if (len == 4u)
        return (uint64_t)fg_mmi_be32(p);
    if (len == 8u)
        return ((uint64_t)fg_mmi_be32(p) << 32) | (uint64_t)fg_mmi_be32(p + 4u);
    return 0ull;
}

static inline uint32_t fg_smem_r32(uintptr_t addr)
{
    return *(const volatile uint32_t *)addr;
}

static inline void fg_smem_w32(uintptr_t addr, uint32_t val)
{
    *(volatile uint32_t *)addr = val;
}

static inline void fg_smem_dsb_sy(void)
{
#if defined(__aarch64__) && (!defined(__STDC_HOSTED__) || (__STDC_HOSTED__ == 0)) && !defined(FG_HOST_TEST)
    __asm__ volatile("dsb sy" ::: "memory");
#else
    __atomic_thread_fence(__ATOMIC_SEQ_CST);
#endif
}

static inline void fg_mmi_zero(void *ptr, size_t bytes)
{
    /* Volatile writes prevent freestanding -fno-builtin from emitting memset(). */
    volatile uint8_t *p = (volatile uint8_t *)ptr;
    for (size_t i = 0; i < bytes; ++i)
        p[i] = 0u;
}

static inline void fg_mmi_store_diag(struct FgMmiSmemDiag *dst,
                                     const struct FgMmiSmemDiag *src)
{
    if (!dst)
        return;
    dst->status = src->status;
    dst->system_rev = src->system_rev;
    dst->radio = src->radio;
    dst->pu_reason = src->pu_reason;
    for (size_t i = 0u; i < sizeof(dst->device); ++i) {
        dst->device[i] = src->device[i];
        dst->radio_str[i] = src->radio_str[i];
        dst->carrier[i] = src->carrier[i];
    }
}

static inline int fg_mmi_is_space(uint8_t c)
{
    return c == (uint8_t)' ' || c == (uint8_t)'\t' ||
           c == (uint8_t)'\r' || c == (uint8_t)'\n';
}

static inline int fg_mmi_prop_eq(const uint8_t *prop, uint32_t max_bytes, const char *lit)
{
    uint32_t i = 0u;
    while (lit[i] != '\0') {
        if (i >= max_bytes || prop[i] != (uint8_t)lit[i])
            return 0;
        ++i;
    }
    return i < max_bytes && prop[i] == 0u;
}

static inline void fg_mmi_copy_cstr(uint8_t *dst, size_t cap,
                                    const uint8_t *src, size_t src_len)
{
    if (cap == 0u)
        return;
    size_t i = 0u;
    while (i + 1u < cap && i < src_len && src[i] != 0u) {
        dst[i] = src[i];
        ++i;
    }
    dst[i] = 0u;
}

static inline uint32_t fg_mmi_parse_u32_hex(const uint8_t *s, size_t len)
{
    size_t i = 0u;
    if (len == 0u)
        return 0u;
    if (len >= 2u && s[0] == (uint8_t)'0' &&
        (s[1] == (uint8_t)'x' || s[1] == (uint8_t)'X')) {
        i = 2u;
        if (i >= len)
            return 0u;
    }
    uint64_t val = 0u;
    for (; i < len; ++i) {
        uint8_t c = s[i];
        uint32_t d;
        if (c >= (uint8_t)'0' && c <= (uint8_t)'9')
            d = (uint32_t)(c - (uint8_t)'0');
        else if (c >= (uint8_t)'a' && c <= (uint8_t)'f')
            d = 10u + (uint32_t)(c - (uint8_t)'a');
        else if (c >= (uint8_t)'A' && c <= (uint8_t)'F')
            d = 10u + (uint32_t)(c - (uint8_t)'A');
        else
            return 0u;
        val = (val << 4) | d;
        if (val > 0xffffffffull)
            return 0u;
    }
    return (uint32_t)val;
}

static inline int fg_mmi_key_eq2(const uint8_t *pfx, const uint8_t *key, size_t klen,
                                 const char *lit)
{
    size_t i = 0u;
    const uint8_t *cur = pfx;
    size_t pos = 0u;
    if (cur && cur[0] != 0u) {
        while (cur[pos] != 0u) {
            if (lit[i] == '\0' || cur[pos] != (uint8_t)lit[i])
                return 0;
            ++i;
            ++pos;
        }
        if (lit[i] != '.')
            return 0;
        ++i;
    }
    for (size_t j = 0u; j < klen; ++j) {
        if (lit[i] == '\0' || key[j] != (uint8_t)lit[i])
            return 0;
        ++i;
    }
    return lit[i] == '\0';
}

static inline void fg_mmi_apply_kv(struct FgMmiUnitInfo *info,
                                   uint8_t field_prio[5], uint8_t prio,
                                   const uint8_t *pfx,
                                   const uint8_t *key, size_t klen,
                                   const uint8_t *val, size_t vlen)
{
    if (fg_mmi_key_eq2(pfx, key, klen, "androidboot.serialno")) {
        if (prio >= field_prio[0]) {
            fg_mmi_copy_cstr(info->barcode, 64u, val, vlen); /* mmi_info.ko strlcpy(..., 64) */
            field_prio[0] = prio;
        }
    } else if (fg_mmi_key_eq2(pfx, key, klen, "androidboot.carrier")) {
        if (prio >= field_prio[1]) {
            fg_mmi_copy_cstr(info->carrier, sizeof(info->carrier), val, vlen);
            field_prio[1] = prio;
        }
    } else if (fg_mmi_key_eq2(pfx, key, klen, "androidboot.device")) {
        if (prio >= field_prio[2]) {
            fg_mmi_copy_cstr(info->device, 32u, val, vlen); /* mmi_info.ko strlcpy(..., 32) */
            field_prio[2] = prio;
        }
    } else if (fg_mmi_key_eq2(pfx, key, klen, "androidboot.radio")) {
        if (prio >= field_prio[3]) {
            info->radio = fg_mmi_parse_u32_hex(val, vlen);
            fg_mmi_copy_cstr(info->radio_str, sizeof(info->radio_str), val, vlen);
            field_prio[3] = prio;
        }
    } else if (fg_mmi_key_eq2(pfx, key, klen, "androidboot.baseband")) {
        if (prio >= field_prio[4] && info->baseband[0] == 0u) {
            fg_mmi_copy_cstr(info->baseband, sizeof(info->baseband), val, vlen);
            field_prio[4] = prio;
        }
    }
}

/* Parse key=value bootargs, mmi,bootconfig, and bootconfig text (spaces/quotes/blocks). */
static inline void fg_mmi_parse_bootconfig_text(struct FgMmiUnitInfo *info,
                                                uint8_t field_prio[5], uint8_t prio,
                                                const uint8_t *text, size_t len)
{
    uint8_t block_pfx[32];
    block_pfx[0] = 0u;
    uint32_t brace_depth = 0u;

    size_t i = 0u;
    while (i < len && text[i] != 0u) {
        while (i < len && text[i] != 0u &&
               (fg_mmi_is_space(text[i]) || text[i] == (uint8_t)';'))
            ++i;
        if (i >= len || text[i] == 0u)
            break;
        if (text[i] == (uint8_t)'#') {
            while (i < len && text[i] != 0u && text[i] != (uint8_t)'\n')
                ++i;
            continue;
        }
        if (text[i] == (uint8_t)'}') {
            if (brace_depth > 0u)
                --brace_depth;
            if (brace_depth == 0u)
                block_pfx[0] = 0u;
            ++i;
            continue;
        }

        size_t k_start = i;
        while (i < len && text[i] != 0u && !fg_mmi_is_space(text[i]) &&
               text[i] != (uint8_t)'=' && text[i] != (uint8_t)';' &&
               text[i] != (uint8_t)'#' && text[i] != (uint8_t)'{' &&
               text[i] != (uint8_t)'}')
            ++i;
        size_t k_len = i - k_start;

        size_t j = i;
        while (j < len && (text[j] == (uint8_t)' ' || text[j] == (uint8_t)'\t'))
            ++j;
        if (j < len && text[j] == (uint8_t)'{') {
            if (brace_depth == 0u && k_len > 0u)
                fg_mmi_copy_cstr(block_pfx, sizeof(block_pfx), text + k_start, k_len);
            ++brace_depth;
            i = j + 1u;
            continue;
        }
        if (j >= len || text[j] != (uint8_t)'=') {
            i = (i == k_start) ? (i + 1u) : i;
            continue;
        }

        int spaced_eq = (j > i);
        i = j + 1u;
        if (spaced_eq) {
            while (i < len && (text[i] == (uint8_t)' ' || text[i] == (uint8_t)'\t'))
                ++i;
        }
        if (i >= len || text[i] == 0u)
            break;

        const uint8_t *val = text + i;
        size_t v_len = 0u;
        if (text[i] == (uint8_t)'"' || text[i] == (uint8_t)'\'') {
            uint8_t q = text[i];
            ++i;
            val = text + i;
            while (i < len && text[i] != 0u && text[i] != q && text[i] != (uint8_t)'\n')
                ++i;
            v_len = (size_t)((text + i) - val);
            if (i < len && text[i] == q)
                ++i;
        } else if (fg_mmi_is_space(text[i]) || text[i] == (uint8_t)';' ||
                   text[i] == (uint8_t)'#' || text[i] == (uint8_t)'}') {
            v_len = 0u;
        } else {
            size_t v_start = i;
            if (spaced_eq) {
                while (i < len && text[i] != 0u && text[i] != (uint8_t)'\r' &&
                       text[i] != (uint8_t)'\n' && text[i] != (uint8_t)';' &&
                       text[i] != (uint8_t)'#' && text[i] != (uint8_t)'}')
                    ++i;
                v_len = i - v_start;
                while (v_len > 0u &&
                       (val[v_len - 1u] == (uint8_t)' ' || val[v_len - 1u] == (uint8_t)'\t'))
                    --v_len;
            } else {
                while (i < len && text[i] != 0u && !fg_mmi_is_space(text[i]) &&
                       text[i] != (uint8_t)';' && text[i] != (uint8_t)'#')
                    ++i;
                v_len = i - v_start;
            }
        }

        if (k_len > 0u && brace_depth <= 1u)
            fg_mmi_apply_kv(info, field_prio, prio, block_pfx, text + k_start, k_len, val, v_len);
    }
}

/* Verify Linux initrd #BOOTCONFIG\n trailer (20 B footer + 0..3 pad) and parse entries. */
static inline int fg_mmi_parse_initrd_bootconfig(const uint8_t *initrd, size_t initrd_size,
                                                 struct FgMmiUnitInfo *info,
                                                 uint8_t field_prio[5], uint8_t prio)
{
    static const char magic[] = "#BOOTCONFIG\n";
    if (!initrd || !info || initrd_size < 20u || initrd_size > 64u * 1024u * 1024u)
        return 0;

    size_t magic_off = 0u;
    int found = 0;
    for (size_t pad = 0u; pad < 4u; ++pad) {
        if (initrd_size < 20u + pad)
            break;
        size_t cand = initrd_size - 12u - pad;
        if (pad > 0u && initrd[initrd_size - pad] != 0u)
            break;
        int ok = 1;
        for (size_t k = 0u; k < 12u; ++k) {
            if (initrd[cand + k] != (uint8_t)magic[k]) {
                ok = 0;
                break;
            }
        }
        if (ok) {
            magic_off = cand;
            found = 1;
            break;
        }
    }
    if (!found || magic_off < 8u)
        return 0;

    uint32_t bc_size = fg_mmi_le32(initrd + magic_off - 8u);
    uint32_t bc_csum = fg_mmi_le32(initrd + magic_off - 4u);
    if (bc_size == 0u || bc_size > 65536u || (size_t)bc_size > magic_off - 8u)
        return 0;

    const uint8_t *bc = initrd + magic_off - 8u - bc_size;
    uint32_t sum = 0u;
    for (uint32_t i = 0u; i < bc_size; ++i)
        sum += (uint32_t)bc[i];
    if (sum != bc_csum)
        return 0;

    fg_mmi_parse_bootconfig_text(info, field_prio, prio, bc, bc_size);
    return 1;
}

struct FgMmiChosenMeta {
    uint32_t prod_id;
    uint32_t initrd_info; /* bit0=has_start, bit1=has_end, bit2=in_dram, bit3=bootconfig_ok */
    uint64_t initrd_start;
    uint64_t initrd_end;
    uint8_t  msm_hw[32];
};

/* Parse ABL FDT /chosen properties, mmi,bootconfig, initrd bootconfig, and bootargs byte-by-byte. */
static inline int fg_mmi_parse_chosen_meta(const uint8_t *fdt, struct FgMmiUnitInfo *info,
                                           struct FgMmiChosenMeta *meta)
{
    if (!fdt || !info || fg_mmi_be32(fdt) != 0xd00dfeedu)
        return 0;

    uint32_t size = fg_mmi_be32(fdt + 4u);
    uint32_t off_struct = fg_mmi_be32(fdt + 8u);
    uint32_t off_strings = fg_mmi_be32(fdt + 12u);
    uint32_t size_strings = fg_mmi_be32(fdt + 32u);
    uint32_t size_struct = fg_mmi_be32(fdt + 36u);
    if (size < 40u || size > 4u * 1024u * 1024u ||
        off_struct < 40u || off_struct > size || size_struct > size - off_struct ||
        off_strings < 40u || off_strings > size || size_strings > size - off_strings)
        return 0;

    const uint8_t *p = fdt + off_struct;
    const uint8_t *end = p + size_struct;
    const uint8_t *strings = fdt + off_strings;
    uint32_t depth = 0u;
    uint8_t field_prio[5] = {0u, 0u, 0u, 0u, 0u};
    int in_chosen = 0;
    int found_chosen = 0;
    struct FgMmiChosenMeta local_meta;
    fg_mmi_zero(&local_meta, sizeof(local_meta));

    while ((size_t)(end - p) >= 4u) {
        uint32_t tag = fg_mmi_be32(p);
        p += 4u;
        if (tag == 1u) { /* FDT_BEGIN_NODE */
            uint32_t len = 0u;
            while (p + len < end && p[len] != 0u)
                ++len;
            if (p + len >= end)
                return 0;
            uint64_t aligned = ((uint64_t)len + 4ull) & ~3ull;
            if (aligned > (uint64_t)(end - p))
                return 0;
            ++depth;
            if (depth == 2u && fg_mmi_prop_eq(p, len + 1u, "chosen")) {
                in_chosen = 1;
                found_chosen = 1;
            }
            p += (size_t)aligned;
        } else if (tag == 2u) { /* FDT_END_NODE */
            if (depth == 0u)
                return 0;
            if (depth == 2u)
                in_chosen = 0;
            --depth;
        } else if (tag == 3u) { /* FDT_PROP */
            if ((size_t)(end - p) < 8u)
                return 0;
            uint32_t len = fg_mmi_be32(p);
            uint32_t nameoff = fg_mmi_be32(p + 4u);
            p += 8u;
            uint64_t aligned = ((uint64_t)len + 3ull) & ~3ull;
            if (aligned > (uint64_t)(end - p))
                return 0;
            if (in_chosen && depth == 2u && nameoff < size_strings) {
                const uint8_t *pname = strings + nameoff;
                uint32_t pmax = size_strings - nameoff;
                if (fg_mmi_prop_eq(pname, pmax, "linux,hwrev") && len >= 4u)
                    info->system_rev = fg_mmi_be32(p);
                else if (fg_mmi_prop_eq(pname, pmax, "linux,seriallow") && len >= 4u)
                    info->system_serial_low = fg_mmi_be32(p);
                else if (fg_mmi_prop_eq(pname, pmax, "linux,serialhigh") && len >= 4u)
                    info->system_serial_high = fg_mmi_be32(p);
                else if (fg_mmi_prop_eq(pname, pmax, "mmi,powerup_reason") && len >= 4u)
                    info->pu_reason = fg_mmi_be32(p);
                else if (fg_mmi_prop_eq(pname, pmax, "mmi,prod_id") && len >= 4u)
                    local_meta.prod_id = fg_mmi_be32(p);
                else if (fg_mmi_prop_eq(pname, pmax, "mmi,msm_hw") && len > 0u)
                    fg_mmi_copy_cstr(local_meta.msm_hw, sizeof(local_meta.msm_hw), p, len);
                else if (fg_mmi_prop_eq(pname, pmax, "mmi,baseband") && len > 0u)
                    fg_mmi_copy_cstr(info->baseband, sizeof(info->baseband), p, len);
                else if (fg_mmi_prop_eq(pname, pmax, "mmi,bootconfig") && len > 0u)
                    fg_mmi_parse_bootconfig_text(info, field_prio, 3u, p, len);
                else if (fg_mmi_prop_eq(pname, pmax, "bootconfig") && len > 0u)
                    fg_mmi_parse_bootconfig_text(info, field_prio, 2u, p, len);
                else if (fg_mmi_prop_eq(pname, pmax, "bootargs") && len > 0u)
                    fg_mmi_parse_bootconfig_text(info, field_prio, 1u, p, len);
                else if (fg_mmi_prop_eq(pname, pmax, "linux,initrd-start") && (len == 4u || len == 8u)) {
                    local_meta.initrd_start = fg_mmi_be_addr(p, len);
                    local_meta.initrd_info |= 1u << 0;
                } else if (fg_mmi_prop_eq(pname, pmax, "linux,initrd-end") && (len == 4u || len == 8u)) {
                    local_meta.initrd_end = fg_mmi_be_addr(p, len);
                    local_meta.initrd_info |= 1u << 1;
                }
            }
            p += (size_t)aligned;
        } else if (tag == 9u) { /* FDT_END */
            break;
        } else if (tag != 4u) { /* FDT_NOP */
            return 0;
        }
    }

    if (found_chosen && (local_meta.initrd_info & 3u) == 3u &&
        local_meta.initrd_start >= 0x40000000ull &&
        local_meta.initrd_end > local_meta.initrd_start &&
        local_meta.initrd_end <= 0xc0000000ull &&
        (local_meta.initrd_end - local_meta.initrd_start) <= 64ull * 1024ull * 1024ull) {
        local_meta.initrd_info |= 1u << 2;
#if defined(__aarch64__) && (!defined(__STDC_HOSTED__) || (__STDC_HOSTED__ == 0)) && !defined(FG_HOST_TEST)
        const uint8_t *initrd = (const uint8_t *)(uintptr_t)local_meta.initrd_start;
        size_t initrd_size = (size_t)(local_meta.initrd_end - local_meta.initrd_start);
        if (fg_mmi_parse_initrd_bootconfig(initrd, initrd_size, info, field_prio, 2u))
            local_meta.initrd_info |= 1u << 3;
#endif
    }

    if (meta) {
        meta->prod_id = local_meta.prod_id;
        meta->initrd_info = local_meta.initrd_info;
        meta->initrd_start = local_meta.initrd_start;
        meta->initrd_end = local_meta.initrd_end;
        for (size_t k = 0u; k < sizeof(meta->msm_hw); ++k)
            meta->msm_hw[k] = local_meta.msm_hw[k];
    }
    return found_chosen;
}

static inline int fg_mmi_parse_chosen(const uint8_t *fdt, struct FgMmiUnitInfo *info)
{
    return fg_mmi_parse_chosen_meta(fdt, info, NULL);
}

static inline int fg_smem_lock_tcsr(uintptr_t tcsr_lock3_pa)
{
    if (tcsr_lock3_pa == 0u)
        return 1;
#if defined(__aarch64__) && (!defined(__STDC_HOSTED__) || (__STDC_HOSTED__ == 0)) && !defined(FG_HOST_TEST)
    uint64_t freq = 0u, now = 0u;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(freq));
    __asm__ volatile("mrs %0, cntpct_el0" : "=r"(now));
    uint64_t deadline = now + (freq ? (freq / 10u) : 1920000u);
    for (uint32_t i = 0u; i < 2000000u; ++i) {
        fg_smem_w32(tcsr_lock3_pa, FG_SMEM_AP_LOCK_OWNER);
        fg_smem_dsb_sy();
        if (fg_smem_r32(tcsr_lock3_pa) == FG_SMEM_AP_LOCK_OWNER)
            return 1;
        __asm__ volatile("mrs %0, cntpct_el0" : "=r"(now));
        if (now >= deadline)
            break;
        __asm__ volatile("yield" ::: "memory");
    }
    return 0;
#else
    for (uint32_t i = 0u; i < 1024u; ++i) {
        fg_smem_w32(tcsr_lock3_pa, FG_SMEM_AP_LOCK_OWNER);
        fg_smem_dsb_sy();
        if (fg_smem_r32(tcsr_lock3_pa) == FG_SMEM_AP_LOCK_OWNER)
            return 1;
    }
    return 0;
#endif
}

static inline void fg_smem_unlock_tcsr(uintptr_t tcsr_lock3_pa)
{
    if (tcsr_lock3_pa == 0u)
        return;
    fg_smem_dsb_sy();
    fg_smem_w32(tcsr_lock3_pa, 0u);
    fg_smem_dsb_sy();
}

static inline void fg_smem_write_unit_info_words(uintptr_t dst_pa,
                                                 const struct FgMmiUnitInfo *info)
{
    const uint8_t *src = (const uint8_t *)info;
    for (uint32_t i = 0u; i < FG_SMEM_MMI_UNIT_INFO_SIZE / 4u; ++i)
        fg_smem_w32(dst_pa + (uintptr_t)i * 4u, fg_mmi_le32(src + (size_t)i * 4u));
}

static inline int fg_smem_publish_v12(uintptr_t smem_base,
                                      const struct FgMmiUnitInfo *info,
                                      uint32_t *status_io)
{
    uintptr_t toc_pa = smem_base + FG_SMEM_TOC_OFFSET;
    uint32_t count = fg_smem_r32(toc_pa + 8u);
    if (fg_smem_r32(toc_pa + 0u) != FG_SMEM_TOC_MAGIC ||
        fg_smem_r32(toc_pa + 4u) != 1u ||
        count > (4096u - 32u) / 48u)
        return -2;

    uintptr_t part_pa = 0u;
    uint32_t part_size = 0u;
    for (uint32_t i = 0u; i < count; ++i) {
        uintptr_t e = toc_pa + 32u + (uintptr_t)i * 48u;
        uint32_t hosts = fg_smem_r32(e + 12u);
        if (hosts != FG_SMEM_GLOBAL_HOSTS)
            continue;
        uint32_t off = fg_smem_r32(e + 0u);
        uint32_t sz = fg_smem_r32(e + 4u);
        if (off == 0u || sz < 32u || (off & 4095u) != 0u || (sz & 7u) != 0u ||
            off >= FG_SMEM_TOC_OFFSET || sz > FG_SMEM_TOC_OFFSET - off)
            return -2;
        part_pa = smem_base + off;
        part_size = sz;
        break;
    }
    if (part_pa == 0u)
        return -3;

    if (fg_smem_r32(part_pa + 0u) != FG_SMEM_PRT_MAGIC ||
        fg_smem_r32(part_pa + 4u) != FG_SMEM_GLOBAL_HOSTS ||
        fg_smem_r32(part_pa + 8u) != part_size)
        return -4;

    uint32_t pub = fg_smem_r32(part_pa + 12u);
    uint32_t cached = fg_smem_r32(part_pa + 16u);
    if (((pub | cached) & 3u) != 0u || pub < 32u || cached < pub || cached > part_size)
        return -4;

    uint32_t pos = 32u;
    while (pos < pub) {
        if (pub - pos < 16u)
            return -4;
        uintptr_t e = part_pa + pos;
        uint32_t w0 = fg_smem_r32(e + 0u);
        uint32_t elen = fg_smem_r32(e + 4u);
        uint32_t w2 = fg_smem_r32(e + 8u);
        uint32_t canary = w0 & 0xffffu;
        uint32_t item = w0 >> 16;
        uint32_t pad_data = w2 & 0xffffu;
        uint32_t pad_hdr = w2 >> 16;
        if (canary != FG_SMEM_ENTRY_CANARY || ((elen | pad_hdr) & 3u) != 0u ||
            pad_data > elen || pad_hdr > pub - pos - 16u ||
            elen > pub - pos - 16u - pad_hdr)
            return -4;
        if (item == FG_SMEM_ITEM_MMI_UNIT_INFO) {
            uint32_t data_bytes = elen - pad_data;
            uintptr_t dst_pa = e + 16u + pad_hdr;
            if (data_bytes < FG_SMEM_MMI_UNIT_INFO_SIZE || (dst_pa & 3u) != 0u)
                return -5;
            fg_smem_write_unit_info_words(dst_pa, info);
            fg_smem_dsb_sy();
            uint32_t clamped = data_bytes > 0xffffu ? 0xffffu : data_bytes;
            *status_io |= FG_MMI_SMEM_OK | FG_MMI_SMEM_V12 | FG_MMI_SMEM_REUSED | (clamped << 16);
            return 0;
        }
        pos += 16u + pad_hdr + elen;
    }
    if (pos != pub)
        return -4;

    if ((pub & 7u) != 0u || cached - pub < 16u ||
        FG_SMEM_MMI_UNIT_INFO_SIZE > cached - pub - 16u)
        return -6;

    uintptr_t ne = part_pa + pub;
    fg_smem_write_unit_info_words(ne + 16u, info);
    fg_smem_w32(ne + 4u, FG_SMEM_MMI_UNIT_INFO_SIZE);
    fg_smem_w32(ne + 8u, 0u);
    fg_smem_w32(ne + 12u, 0u);
    fg_smem_w32(ne + 0u, (FG_SMEM_ITEM_MMI_UNIT_INFO << 16) | FG_SMEM_ENTRY_CANARY);
    fg_smem_dsb_sy();
    fg_smem_w32(part_pa + 12u, pub + 16u + FG_SMEM_MMI_UNIT_INFO_SIZE);
    fg_smem_dsb_sy();
    *status_io |= FG_MMI_SMEM_OK | FG_MMI_SMEM_V12 | (FG_SMEM_MMI_UNIT_INFO_SIZE << 16);
    return 0;
}

static inline int fg_smem_publish_v11(uintptr_t smem_base,
                                      const struct FgMmiUnitInfo *info,
                                      uint32_t *status_io)
{
    uintptr_t e = smem_base + 0xd0u + (uintptr_t)FG_SMEM_ITEM_MMI_UNIT_INFO * 16u;
    uint32_t allocated = fg_smem_r32(e + 0u);
    if (allocated != 0u) {
        uint32_t off = fg_smem_r32(e + 4u);
        uint32_t sz = fg_smem_r32(e + 8u);
        if ((off & 3u) != 0u || sz < FG_SMEM_MMI_UNIT_INFO_SIZE ||
            off < FG_SMEM_LEGACY_TABLE_END || off > FG_SMEM_TOC_OFFSET - sz)
            return -5;
        fg_smem_write_unit_info_words(smem_base + off, info);
        fg_smem_dsb_sy();
        uint32_t clamped = sz > 0xffffu ? 0xffffu : sz;
        *status_io |= FG_MMI_SMEM_OK | FG_MMI_SMEM_V11 | FG_MMI_SMEM_REUSED | (clamped << 16);
        return 0;
    }

    uint32_t free_off = fg_smem_r32(smem_base + 0xc4u);
    uint32_t avail = fg_smem_r32(smem_base + 0xc8u);
    if ((free_off & 7u) != 0u || free_off < FG_SMEM_LEGACY_TABLE_END ||
        avail < FG_SMEM_MMI_UNIT_INFO_SIZE ||
        free_off > FG_SMEM_TOC_OFFSET - FG_SMEM_MMI_UNIT_INFO_SIZE)
        return -6;

    fg_smem_write_unit_info_words(smem_base + free_off, info);
    fg_smem_w32(e + 4u, free_off);
    fg_smem_w32(e + 8u, FG_SMEM_MMI_UNIT_INFO_SIZE);
    fg_smem_w32(e + 12u, 0u);
    fg_smem_dsb_sy();
    fg_smem_w32(e + 0u, 1u);
    fg_smem_w32(smem_base + 0xc4u, free_off + FG_SMEM_MMI_UNIT_INFO_SIZE);
    fg_smem_w32(smem_base + 0xc8u, avail - FG_SMEM_MMI_UNIT_INFO_SIZE);
    fg_smem_dsb_sy();
    *status_io |= FG_MMI_SMEM_OK | FG_MMI_SMEM_V11 | (FG_SMEM_MMI_UNIT_INFO_SIZE << 16);
    return 0;
}

static inline int fg_smem_publish_mmi_info(const uint8_t *fdt, uintptr_t smem_base,
                                           uintptr_t tcsr_lock3_pa,
                                           struct FgMmiSmemDiag *diag_out,
                                           void (*log_value)(const char *, unsigned long))
{
    struct FgMmiSmemDiag diag;
    fg_mmi_zero(&diag, sizeof(diag));

    if (smem_base == 0u || (smem_base & 7u) != 0u || (tcsr_lock3_pa & 3u) != 0u) {
        fg_mmi_store_diag(diag_out, &diag);
        return -1;
    }

    struct FgMmiUnitInfo info;
    struct FgMmiChosenMeta meta;
    fg_mmi_zero(&info, sizeof(info));
    fg_mmi_zero(&meta, sizeof(meta));
    info.version = FG_SMEM_MMI_VERSION;

    if (!fg_mmi_parse_chosen_meta(fdt, &info, &meta)) {
        fg_mmi_store_diag(diag_out, &diag);
        if (log_value)
            log_value("mmi_smem: bad_fdt ", 1ul);
        return -1;
    }

    diag.status = FG_MMI_SMEM_FDT_OK;
    if (info.device[0] != 0u)
        diag.status |= FG_MMI_SMEM_HAS_DEV;
    if (info.radio_str[0] != 0u)
        diag.status |= FG_MMI_SMEM_HAS_RADIO;
    diag.system_rev = info.system_rev;
    diag.radio = info.radio;
    diag.pu_reason = info.pu_reason;
    fg_mmi_copy_cstr(diag.device, sizeof(diag.device), info.device, sizeof(info.device));
    fg_mmi_copy_cstr(diag.radio_str, sizeof(diag.radio_str), info.radio_str, sizeof(info.radio_str));
    fg_mmi_copy_cstr(diag.carrier, sizeof(diag.carrier), info.carrier, sizeof(info.carrier));

    if (fg_smem_r32(smem_base + 0xc0u) != 1u || fg_smem_r32(smem_base + 0xccu) != 0u) {
        fg_mmi_store_diag(diag_out, &diag);
        if (log_value)
            log_value("mmi_smem: uninit  ", (unsigned long)diag.status);
        return -2;
    }

    uint32_t smem_ver = (fg_smem_r32(smem_base + 0x5cu) >> 16) & 0xffffu;
    diag.status |= (smem_ver & 0xffu) << 8;

    int rc;
    if (!fg_smem_lock_tcsr(tcsr_lock3_pa)) {
        rc = -7;
    } else {
        if (smem_ver == 0x0cu)
            rc = fg_smem_publish_v12(smem_base, &info, &diag.status);
        else if (smem_ver == 0x0bu)
            rc = fg_smem_publish_v11(smem_base, &info, &diag.status);
        else
            rc = -2;
        fg_smem_unlock_tcsr(tcsr_lock3_pa);
    }

    fg_mmi_store_diag(diag_out, &diag);
    if (log_value) {
        log_value("mmi_smem: status  ", (unsigned long)diag.status);
        if (meta.prod_id != 0u)
            log_value("mmi_smem: prod_id ", (unsigned long)meta.prod_id);
        if (meta.initrd_info != 0u)
            log_value("mmi_smem: initrd  ", (unsigned long)meta.initrd_info);
        if (rc == 0) {
            log_value("mmi_smem: hwrev   ", (unsigned long)diag.system_rev);
            log_value("mmi_smem: radio   ", (unsigned long)diag.radio);
        } else {
            log_value("mmi_smem: err     ", (unsigned long)(uint32_t)(-rc));
        }
    }
    return rc;
}

#endif
