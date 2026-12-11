#define _POSIX_C_SOURCE 200112L
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "smem_mmi_info.h"

struct TestFdt {
    uint8_t buf[8192];
    uint8_t structs[4096];
    uint8_t strings[2048];
    uint32_t st_len;
    uint32_t str_len;
};

static void put_be32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)(v >> 24);
    p[1] = (uint8_t)(v >> 16);
    p[2] = (uint8_t)(v >> 8);
    p[3] = (uint8_t)v;
}

static void put_le32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)v;
    p[1] = (uint8_t)(v >> 8);
    p[2] = (uint8_t)(v >> 16);
    p[3] = (uint8_t)(v >> 24);
}

static void fdt_init(struct TestFdt *f)
{
    memset(f, 0, sizeof(*f));
}

static uint32_t fdt_add_str(struct TestFdt *f, const char *s)
{
    uint32_t off = f->str_len;
    size_t len = strlen(s) + 1u;
    assert(off + len <= sizeof(f->strings));
    memcpy(f->strings + off, s, len);
    f->str_len += (uint32_t)len;
    return off;
}

static void fdt_begin(struct TestFdt *f, const char *name)
{
    size_t nlen = strlen(name) + 1u;
    uint32_t aligned = (uint32_t)((nlen + 3u) & ~3u);
    assert(f->st_len + 4u + aligned <= sizeof(f->structs));
    put_be32(f->structs + f->st_len, 1u);
    memcpy(f->structs + f->st_len + 4u, name, nlen);
    f->st_len += 4u + aligned;
}

static void fdt_end_node(struct TestFdt *f)
{
    assert(f->st_len + 4u <= sizeof(f->structs));
    put_be32(f->structs + f->st_len, 2u);
    f->st_len += 4u;
}

static void fdt_prop_bytes(struct TestFdt *f, const char *name, const void *data, uint32_t len)
{
    uint32_t noff = fdt_add_str(f, name);
    uint32_t aligned = (len + 3u) & ~3u;
    assert(f->st_len + 12u + aligned <= sizeof(f->structs));
    put_be32(f->structs + f->st_len, 3u);
    put_be32(f->structs + f->st_len + 4u, len);
    put_be32(f->structs + f->st_len + 8u, noff);
    if (len > 0u)
        memcpy(f->structs + f->st_len + 12u, data, len);
    f->st_len += 12u + aligned;
}

static void fdt_prop_u32(struct TestFdt *f, const char *name, uint32_t val)
{
    uint8_t b[4];
    put_be32(b, val);
    fdt_prop_bytes(f, name, b, 4u);
}

static void fdt_prop_str(struct TestFdt *f, const char *name, const char *s)
{
    fdt_prop_bytes(f, name, s, (uint32_t)(strlen(s) + 1u));
}

static void fdt_finish(struct TestFdt *f)
{
    assert(f->st_len + 4u <= sizeof(f->structs));
    put_be32(f->structs + f->st_len, 9u);
    f->st_len += 4u;

    uint32_t off_struct = 40u;
    uint32_t off_strings = off_struct + f->st_len;
    uint32_t totalsize = off_strings + f->str_len;
    assert(totalsize <= sizeof(f->buf));

    put_be32(f->buf + 0u, 0xd00dfeedu);
    put_be32(f->buf + 4u, totalsize);
    put_be32(f->buf + 8u, off_struct);
    put_be32(f->buf + 12u, off_strings);
    put_be32(f->buf + 16u, 40u);
    put_be32(f->buf + 20u, 17u);
    put_be32(f->buf + 24u, 16u);
    put_be32(f->buf + 28u, 0u);
    put_be32(f->buf + 32u, f->str_len);
    put_be32(f->buf + 36u, f->st_len);
    memcpy(f->buf + off_struct, f->structs, f->st_len);
    memcpy(f->buf + off_strings, f->strings, f->str_len);
}

static uint32_t g_log_count;
static void test_logger(const char *msg, unsigned long val)
{
    (void)msg;
    (void)val;
    ++g_log_count;
}

static uint8_t *alloc_smem_buf(void)
{
    uint8_t *p = NULL;
    int rc = posix_memalign((void **)&p, 4096u, FG_SMEM_REGION_SIZE);
    assert(rc == 0 && p != NULL);
    memset(p, 0, FG_SMEM_REGION_SIZE);
    return p;
}

static void init_v12_smem(uint8_t *smem, uint32_t part_off, uint32_t part_size)
{
    memset(smem, 0, FG_SMEM_REGION_SIZE);
    put_le32(smem + 0x5cu, 0x000c0000u); /* version[7] >> 16 == 0x0c (v12) */
    put_le32(smem + 0xc0u, 1u);          /* initialized = 1 */
    put_le32(smem + 0xccu, 0u);          /* reserved = 0 */

    /* Put two $TOC entries: AP-MPSS (0:1) first, then global (0xfffe:0xfffe). */
    uint8_t *toc = smem + FG_SMEM_TOC_OFFSET;
    put_le32(toc + 0u, FG_SMEM_TOC_MAGIC);
    put_le32(toc + 4u, 1u);
    put_le32(toc + 8u, 2u);

    uint8_t *e0 = toc + 32u;
    put_le32(e0 + 0u, 0x010000u);
    put_le32(e0 + 4u, 0x010000u);
    put_le32(e0 + 12u, 0x00010000u);

    uint8_t *e1 = toc + 32u + 48u;
    put_le32(e1 + 0u, part_off);
    put_le32(e1 + 4u, part_size);
    put_le32(e1 + 12u, FG_SMEM_GLOBAL_HOSTS);

    uint8_t *prt = smem + part_off;
    put_le32(prt + 0u, FG_SMEM_PRT_MAGIC);
    put_le32(prt + 4u, FG_SMEM_GLOBAL_HOSTS);
    put_le32(prt + 8u, part_size);
    put_le32(prt + 12u, 32u);        /* offset_free_uncached */
    put_le32(prt + 16u, part_size);  /* offset_free_cached */
}

static void add_v12_item(uint8_t *smem, uint32_t part_off, uint16_t item,
                         uint32_t data_size, uint16_t pad_hdr, uint16_t pad_data)
{
    uint8_t *prt = smem + part_off;
    uint32_t pub = fg_mmi_le32(prt + 12u);
    uint32_t elen = data_size + pad_data;
    assert((elen & 3u) == 0u && (pad_hdr & 3u) == 0u);
    uint8_t *e = prt + pub;
    put_le32(e + 0u, ((uint32_t)item << 16) | FG_SMEM_ENTRY_CANARY);
    put_le32(e + 4u, elen);
    put_le32(e + 8u, ((uint32_t)pad_hdr << 16) | pad_data);
    put_le32(e + 12u, 0u);
    put_le32(prt + 12u, pub + 16u + pad_hdr + elen);
}

static void init_v11_smem(uint8_t *smem)
{
    memset(smem, 0, FG_SMEM_REGION_SIZE);
    put_le32(smem + 0x5cu, 0x000b0000u); /* version[7] >> 16 == 0x0b (v11) */
    put_le32(smem + 0xc0u, 1u);
    put_le32(smem + 0xc4u, 0x3000u);     /* free_offset */
    put_le32(smem + 0xc8u, 0x40000u);    /* available */
    put_le32(smem + 0xccu, 0u);
}

static void test_fdt_and_v12_alloc_and_reuse(void)
{
    struct TestFdt f;
    fdt_init(&f);
    fdt_begin(&f, "");
    fdt_begin(&f, "chosen");
    fdt_prop_u32(&f, "linux,hwrev", 0xa100u);
    fdt_prop_u32(&f, "linux,seriallow", 0x12345678u);
    fdt_prop_u32(&f, "linux,serialhigh", 0x9abcdef0u);
    fdt_prop_u32(&f, "mmi,powerup_reason", 0x00004000u);
    fdt_prop_str(&f, "mmi,baseband", "HA12_26.35.01.59R");
    /* Nested child inside /chosen must not clobber /chosen fields; properties after it still parse. */
    fdt_begin(&f, "mmi,storage");
    fdt_prop_u32(&f, "linux,hwrev", 0xdeadbeefu);
    fdt_end_node(&f);
    fdt_prop_str(&f, "bootargs",
                 "console=tty0 foo=barandroidboot.device=bad "
                 "androidboot.serialno=ZL8326SHS5 "
                 "androidboot.carrier=tmo "
                 "androidboot.device=fogona "
                 "androidboot.radio=0x1");
    fdt_end_node(&f);
    fdt_begin(&f, "soc");
    fdt_begin(&f, "chosen");
    fdt_prop_u32(&f, "linux,hwrev", 0xbad00000u);
    fdt_end_node(&f);
    fdt_end_node(&f);
    fdt_end_node(&f);
    fdt_finish(&f);

    uint8_t *smem = alloc_smem_buf();
    init_v12_smem(smem, 0x020000u, 0x010000u);
    /* Existing global item 137 (socinfo, 256 B) and 469 (image versions, 4096 B). */
    add_v12_item(smem, 0x020000u, 137u, 256u, 0u, 0u);
    add_v12_item(smem, 0x020000u, 469u, 4096u, 0u, 0u);
    uint32_t pub_before = fg_mmi_le32(smem + 0x020000u + 12u);

    uint32_t tcsr_lock = 0u;
    struct FgMmiSmemDiag diag;
    g_log_count = 0u;
    int rc = fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, (uintptr_t)&tcsr_lock, &diag, test_logger);
    assert(rc == 0);
    assert(tcsr_lock == 0u);
    assert(g_log_count == 3u);

    uint32_t expect_status = FG_MMI_SMEM_OK | FG_MMI_SMEM_V12 | FG_MMI_SMEM_FDT_OK |
                             FG_MMI_SMEM_HAS_DEV | FG_MMI_SMEM_HAS_RADIO |
                             (0x0cu << 8) | (1024u << 16);
    assert(diag.status == expect_status);
    assert(diag.system_rev == 0xa100u);
    assert(diag.radio == 1u);
    assert(diag.pu_reason == 0x00004000u);
    assert(strcmp((const char *)diag.device, "fogona") == 0);
    assert(strcmp((const char *)diag.radio_str, "0x1") == 0);
    assert(strcmp((const char *)diag.carrier, "tmo") == 0);

    uint32_t pub_after = fg_mmi_le32(smem + 0x020000u + 12u);
    assert(pub_after == pub_before + 16u + 1024u);

    const uint8_t *entry = smem + 0x020000u + pub_before;
    assert(fg_mmi_le32(entry + 0u) == ((134u << 16) | FG_SMEM_ENTRY_CANARY));
    assert(fg_mmi_le32(entry + 4u) == 1024u);
    assert(fg_mmi_le32(entry + 8u) == 0u);

    const struct FgMmiUnitInfo *mui = (const struct FgMmiUnitInfo *)(entry + 16u);
    assert(mui->version == 3u);
    assert(mui->system_rev == 0xa100u);
    assert(mui->system_serial_low == 0x12345678u);
    assert(mui->system_serial_high == 0x9abcdef0u);
    assert(strcmp((const char *)mui->machine, "") == 0);
    assert(strcmp((const char *)mui->barcode, "ZL8326SHS5") == 0);
    assert(strcmp((const char *)mui->carrier, "tmo") == 0);
    assert(strcmp((const char *)mui->baseband, "HA12_26.35.01.59R") == 0);
    assert(strcmp((const char *)mui->device, "fogona") == 0);
    assert(mui->radio == 1u);
    assert(mui->pu_reason == 0x00004000u);
    assert(strcmp((const char *)mui->radio_str, "0x1") == 0);

    /* Second publish updates item 134 in place without bumping offset_free_uncached. */
    fdt_init(&f);
    fdt_begin(&f, "");
    fdt_begin(&f, "chosen");
    fdt_prop_u32(&f, "linux,hwrev", 0xb100u);
    fdt_prop_str(&f, "bootargs", "androidboot.device=fogona androidboot.radio=NA");
    fdt_end_node(&f);
    fdt_end_node(&f);
    fdt_finish(&f);

    rc = fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, (uintptr_t)&tcsr_lock, &diag, NULL);
    assert(rc == 0);
    assert(fg_mmi_le32(smem + 0x020000u + 12u) == pub_after);
    assert((diag.status & FG_MMI_SMEM_REUSED) != 0u);
    assert((diag.status & FG_MMI_SMEM_HAS_RADIO) != 0u);
    assert(mui->system_rev == 0xb100u);
    assert(mui->radio == 0u);
    assert(strcmp((const char *)mui->radio_str, "NA") == 0);
    assert(strcmp((const char *)mui->barcode, "") == 0);

    /* Update in place with non-zero pad_hdr and pad_data. */
    init_v12_smem(smem, 0x020000u, 0x010000u);
    add_v12_item(smem, 0x020000u, 134u, 1024u, 8u, 8u);
    uint32_t pub_padded = fg_mmi_le32(smem + 0x020000u + 12u);
    rc = fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, (uintptr_t)&tcsr_lock, &diag, NULL);
    assert(rc == 0);
    assert(fg_mmi_le32(smem + 0x020000u + 12u) == pub_padded);
    assert((diag.status & FG_MMI_SMEM_REUSED) != 0u);
    const struct FgMmiUnitInfo *mui_pad = (const struct FgMmiUnitInfo *)(smem + 0x020000u + 32u + 16u + 8u);
    assert(mui_pad->version == 3u && mui_pad->system_rev == 0xb100u);

    /* Existing item 134 too small (<1024) must reject cleanly. */
    init_v12_smem(smem, 0x020000u, 0x010000u);
    add_v12_item(smem, 0x020000u, 134u, 512u, 0u, 0u);
    rc = fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, (uintptr_t)&tcsr_lock, &diag, NULL);
    assert(rc == -5);
    assert((diag.status & FG_MMI_SMEM_OK) == 0u);

    free(smem);
}

static void test_v11_fallback_and_errors(void)
{
    struct TestFdt f;
    fdt_init(&f);
    fdt_begin(&f, "");
    fdt_begin(&f, "chosen");
    fdt_prop_u32(&f, "linux,hwrev", 0xc200u);
    /* Test token length capping and hex edge cases. */
    fdt_prop_str(&f, "mmi,baseband",
                 "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                 "0123456789abcdef0123456789abcdef_EXTRA");
    fdt_prop_str(&f, "bootargs",
                 "androidboot.device=0123456789abcdef0123456789abcdef_TRUNC "
                 "androidboot.serialno=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef_TRUNC "
                 "androidboot.radio=0XdeadBEEF");
    fdt_end_node(&f);
    fdt_end_node(&f);
    fdt_finish(&f);

    uint8_t *smem = alloc_smem_buf();
    init_v11_smem(smem);

    uint32_t tcsr_lock = 0u;
    struct FgMmiSmemDiag diag;
    int rc = fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, (uintptr_t)&tcsr_lock, &diag, NULL);
    assert(rc == 0);
    assert(tcsr_lock == 0u);
    assert(diag.status == (FG_MMI_SMEM_OK | FG_MMI_SMEM_V11 | FG_MMI_SMEM_FDT_OK |
                           FG_MMI_SMEM_HAS_DEV | FG_MMI_SMEM_HAS_RADIO |
                           (0x0bu << 8) | (1024u << 16)));
    assert(diag.radio == 0xdeadbeefu);

    uint32_t item_off = fg_mmi_le32(smem + 0xd0u + 134u * 16u + 4u);
    assert(item_off == 0x3000u);
    assert(fg_mmi_le32(smem + 0xd0u + 134u * 16u + 0u) == 1u);
    assert(fg_mmi_le32(smem + 0xc4u) == 0x3000u + 1024u);
    assert(fg_mmi_le32(smem + 0xc8u) == 0x40000u - 1024u);

    const struct FgMmiUnitInfo *mui = (const struct FgMmiUnitInfo *)(smem + 0x3000u);
    assert(strlen((const char *)mui->device) == 31u);
    assert(strlen((const char *)mui->barcode) == 63u);
    assert(strlen((const char *)mui->baseband) == 96u);
    assert(mui->radio == 0xdeadbeefu);

    /* Second v11 call updates in place. */
    rc = fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, (uintptr_t)&tcsr_lock, &diag, NULL);
    assert(rc == 0);
    assert((diag.status & FG_MMI_SMEM_REUSED) != 0u);
    assert(fg_mmi_le32(smem + 0xc4u) == 0x3000u + 1024u);

    /* Invalid inputs: NULL FDT, bad magic, missing /chosen, uninit SMEM. */
    assert(fg_smem_publish_mmi_info(NULL, (uintptr_t)smem, 0u, &diag, NULL) == -1);
    assert(diag.status == 0u);

    struct TestFdt no_chosen;
    fdt_init(&no_chosen);
    fdt_begin(&no_chosen, "");
    fdt_begin(&no_chosen, "memory");
    fdt_end_node(&no_chosen);
    fdt_end_node(&no_chosen);
    fdt_finish(&no_chosen);
    assert(fg_smem_publish_mmi_info(no_chosen.buf, (uintptr_t)smem, 0u, &diag, NULL) == -1);

    /* Corrupt uninit SMEM header. */
    put_le32(smem + 0xc0u, 0u);
    assert(fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, 0u, &diag, NULL) == -2);
    assert((diag.status & FG_MMI_SMEM_FDT_OK) != 0u);

    /* Out of space v12 global partition fails cleanly without touching pub offset. */
    init_v12_smem(smem, 0x020000u, 512u);
    assert(fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, 0u, &diag, NULL) == -6);
    assert(fg_mmi_le32(smem + 0x020000u + 12u) == 32u);

    /* Hex overflow / garbage defaults radio to 0 while keeping radio_str. */
    fdt_init(&f);
    fdt_begin(&f, "");
    fdt_begin(&f, "chosen");
    fdt_prop_str(&f, "bootargs", "androidboot.radio=0x100000000");
    fdt_end_node(&f);
    fdt_end_node(&f);
    fdt_finish(&f);
    init_v12_smem(smem, 0x020000u, 0x010000u);
    assert(fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, 0u, &diag, NULL) == 0);
    assert(diag.radio == 0u && strcmp((const char *)diag.radio_str, "0x100000000") == 0);

    /* /chosen/mmi,bootconfig newline-delimited params must override fallback bootargs in any property order. */
    fdt_init(&f);
    fdt_begin(&f, "");
    fdt_begin(&f, "chosen");
    fdt_prop_u32(&f, "linux,hwrev", 0xc000u);
    fdt_prop_str(&f, "mmi,bootconfig",
                 "androidboot.serialno=ZL8326SHS5\n"
                 "androidboot.device=fogona\n"
                 "androidboot.radio=RET\n"
                 "androidboot.carrier=retus\n");
    fdt_prop_str(&f, "bootargs",
                 "console=tty0 androidboot.device=stale_dev androidboot.radio=stale_rad");
    fdt_end_node(&f);
    fdt_end_node(&f);
    fdt_finish(&f);
    init_v12_smem(smem, 0x020000u, 0x010000u);
    assert(fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, 0u, &diag, NULL) == 0);
    assert((diag.status & (FG_MMI_SMEM_OK | FG_MMI_SMEM_HAS_DEV | FG_MMI_SMEM_HAS_RADIO)) ==
           (FG_MMI_SMEM_OK | FG_MMI_SMEM_HAS_DEV | FG_MMI_SMEM_HAS_RADIO));
    assert(strcmp((const char *)diag.device, "fogona") == 0);
    assert(strcmp((const char *)diag.radio_str, "RET") == 0);
    assert(strcmp((const char *)diag.carrier, "retus") == 0);
    const struct FgMmiUnitInfo *mui_bc = (const struct FgMmiUnitInfo *)(smem + 0x020000u + 32u + 16u);
    assert(strcmp((const char *)mui_bc->barcode, "ZL8326SHS5") == 0);
    assert(strcmp((const char *)mui_bc->device, "fogona") == 0);
    assert(strcmp((const char *)mui_bc->radio_str, "RET") == 0);
    assert(strcmp((const char *)mui_bc->carrier, "retus") == 0);
    assert(mui_bc->radio == 0u && mui_bc->system_rev == 0xc000u);

    /* Unaligned FDT buffer must parse cleanly via byte-wise reads. */
    uint8_t *unaligned_fdt = malloc(sizeof(f.buf) + 1u);
    assert(unaligned_fdt != NULL);
    memcpy(unaligned_fdt + 1u, f.buf, sizeof(f.buf));
    init_v12_smem(smem, 0x020000u, 0x010000u);
    assert(fg_smem_publish_mmi_info(unaligned_fdt + 1u, (uintptr_t)smem, 0u, &diag, NULL) == 0);
    assert(diag.radio == 0u && strcmp((const char *)diag.radio_str, "RET") == 0);
    assert(strcmp((const char *)diag.device, "fogona") == 0);
    free(unaligned_fdt);

    /* Unaligned SMEM/lock pointers and truncated FDT must reject cleanly. */
    assert(fg_smem_publish_mmi_info(f.buf, (uintptr_t)(smem + 4u), 0u, &diag, NULL) == -1);
    assert(fg_smem_publish_mmi_info(f.buf, (uintptr_t)smem, (uintptr_t)smem + 1u, &diag, NULL) == -1);
    uint8_t bad_fdt[64];
    memcpy(bad_fdt, f.buf, sizeof(bad_fdt));
    put_be32(bad_fdt + 36u, 0x10000u); /* size_dt_struct exceeds totalsize */
    assert(fg_smem_publish_mmi_info(bad_fdt, (uintptr_t)smem, 0u, &diag, NULL) == -1);

    free(smem);
}

static size_t build_initrd_with_bootconfig(uint8_t *out, size_t cap, const char *bc_text, size_t tail_pad)
{
    static const char magic[] = "#BOOTCONFIG\n";
    size_t dummy_ramdisk = 64u;
    size_t bc_len = strlen(bc_text);
    size_t bc_aligned = (bc_len + 3u) & ~3u;
    size_t total = dummy_ramdisk + bc_aligned + 8u + 12u + tail_pad;
    assert(total <= cap);
    memset(out, 0, total);
    memcpy(out, "CPIO_DUMMY", 10u);
    memcpy(out + dummy_ramdisk, bc_text, bc_len);

    uint32_t csum = 0u;
    for (size_t i = 0u; i < bc_aligned; ++i)
        csum += (uint32_t)out[dummy_ramdisk + i];

    size_t hdr = dummy_ramdisk + bc_aligned;
    put_le32(out + hdr + 0u, (uint32_t)bc_aligned);
    put_le32(out + hdr + 4u, csum);
    memcpy(out + hdr + 8u, magic, 12u);
    return total;
}

static void test_bootconfig_trailer_and_meta(void)
{
    uint8_t initrd[1024];
    const char *bc =
        "# Android v4 vendor bootconfig\n"
        "androidboot.radio= androidboot.device = \"fogona\";\n"
        "androidboot {\n"
        "  radio = \"RET\"\n"
        "  carrier = 'retus'\n"
        "  nested { device = \"wrong_nested\" }\n"
        "}\n"
        "androidboot.serialno = ZL8326SHS5 # inline comment\n";

    for (size_t pad = 0u; pad < 4u; ++pad) {
        size_t total = build_initrd_with_bootconfig(initrd, sizeof(initrd), bc, pad);
        struct FgMmiUnitInfo info;
        fg_mmi_zero(&info, sizeof(info));
        uint8_t prio[5] = {0u, 0u, 0u, 0u, 0u};
        assert(fg_mmi_parse_initrd_bootconfig(initrd, total, &info, prio, 2u) == 1);
        assert(strcmp((const char *)info.device, "fogona") == 0);
        assert(strcmp((const char *)info.radio_str, "RET") == 0);
        assert(strcmp((const char *)info.carrier, "retus") == 0);
        assert(strcmp((const char *)info.barcode, "ZL8326SHS5") == 0);

        /* Corrupting checksum or magic must reject cleanly. */
        uint8_t corrupted[1024];
        memcpy(corrupted, initrd, total);
        corrupted[64] ^= 1u;
        fg_mmi_zero(&info, sizeof(info));
        assert(fg_mmi_parse_initrd_bootconfig(corrupted, total, &info, prio, 2u) == 0);
        memcpy(corrupted, initrd, total);
        corrupted[total - pad - 1u] = 'X';
        assert(fg_mmi_parse_initrd_bootconfig(corrupted, total, &info, prio, 2u) == 0);
    }

    /* Test FDT 64-bit/32-bit linux,initrd-*, mmi,prod_id, mmi,msm_hw, and empty-value isolation. */
    struct TestFdt f;
    fdt_init(&f);
    fdt_begin(&f, "");
    fdt_begin(&f, "chosen");
    fdt_prop_u32(&f, "linux,hwrev", 0xc000u);
    fdt_prop_u32(&f, "mmi,prod_id", 0x0000000du);
    fdt_prop_str(&f, "mmi,msm_hw", "SM6225");
    uint8_t initrd_start64[8], initrd_end64[8];
    put_be32(initrd_start64 + 0u, 0u);
    put_be32(initrd_start64 + 4u, 0x50000000u);
    put_be32(initrd_end64 + 0u, 0u);
    put_be32(initrd_end64 + 4u, 0x51000000u);
    fdt_prop_bytes(&f, "linux,initrd-start", initrd_start64, 8u);
    fdt_prop_bytes(&f, "linux,initrd-end", initrd_end64, 8u);
    fdt_prop_str(&f, "bootargs", "androidboot.radio= androidboot.device=fogona androidboot.baseband=BB_FALLBACK");
    fdt_end_node(&f);
    fdt_end_node(&f);
    fdt_finish(&f);

    struct FgMmiUnitInfo info;
    struct FgMmiChosenMeta meta;
    fg_mmi_zero(&info, sizeof(info));
    fg_mmi_zero(&meta, sizeof(meta));
    assert(fg_mmi_parse_chosen_meta(f.buf, &info, &meta) == 1);
    assert(meta.prod_id == 0x0du);
    assert(strcmp((const char *)meta.msm_hw, "SM6225") == 0);
    assert(meta.initrd_start == 0x50000000ull);
    assert(meta.initrd_end == 0x51000000ull);
    assert((meta.initrd_info & 0x7u) == 0x7u);
    assert(strcmp((const char *)info.device, "fogona") == 0);
    assert(strcmp((const char *)info.radio_str, "") == 0);
    assert(strcmp((const char *)info.baseband, "BB_FALLBACK") == 0);
}

int main(void)
{
    test_fdt_and_v12_alloc_and_reuse();
    test_v11_fallback_and_errors();
    test_bootconfig_trailer_and_meta();
    printf("PASS test_smem_mmi_info\n");
    return 0;
}
