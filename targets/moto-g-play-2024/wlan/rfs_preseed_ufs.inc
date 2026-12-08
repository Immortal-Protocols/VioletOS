/* Strictly READ-ONLY UFS loader helper (`SCSI READ(10)` 0x28 only, zero UFS writes)
 * that passively snapshots MPSS `/readwrite/` inputs (`persist` ext4 `/rfs/msm/mpss/...`
 * plus optional non-blank `hob`/`dhob` GPT partitions) into volatile DRAM at
 * `FG_WLAN_RFS_PRESEED_PA` and records metadata at `FG_WLAN_HANDOFF + FG_RFS_PRESEED_HANDOFF_OFFSET`.
 *
 * Completely non-fatal if partitions or files are absent.
 * Never included into the seL4 RADIO component (`FOGONA_RADIO`).
 */
#pragma once

#include <stdint.h>
#include "memory.h"
#include "../loader/fp_ext4.h"

static int rfs_cstr_eq(const char *a, const char *b)
{
    while (*a && *b) {
        if (*a++ != *b++) return 0;
    }
    return *a == 0 && *b == 0;
}

static unsigned rfs_cstr_len(const char *s)
{
    unsigned n = 0;
    while (s[n]) ++n;
    return n;
}

static int rfs_cstr_ends_with(const char *s, unsigned slen, const char *sfx)
{
    unsigned k = rfs_cstr_len(sfx);
    if (slen < k) return 0;
    for (unsigned i = 0; i < k; ++i) {
        if (s[slen - k + i] != sfx[i]) return 0;
    }
    return 1;
}

static int rfs_cstr_starts_with(const char *s, unsigned slen, const char *pfx)
{
    unsigned k = rfs_cstr_len(pfx);
    if (slen < k) return 0;
    for (unsigned i = 0; i < k; ++i) {
        if (s[i] != pfx[i]) return 0;
    }
    return 1;
}

static void rfs_copy_cstr(char *dst, unsigned cap, const char *src)
{
    if (!cap) return;
    unsigned i = 0;
    for (; i + 1u < cap && src[i]; ++i) dst[i] = src[i];
    dst[i] = 0;
}

static int rfs_handoff_has_path(const struct FgRfsPreseedHandoff *rh, const char *path)
{
    for (uint32_t i = 0; i < rh->file_count && i < FG_RFS_PRESEED_MAX_FILES; ++i) {
        if (rfs_cstr_eq(rh->files[i].path, path)) return 1;
    }
    return 0;
}

static int rfs_ext4_path_ino(const struct fp_ext4_fs *fs, const char *path, uint32_t *out_ino)
{
    if (!fs || !path || !out_ino) return -1;
    uint32_t ino = 2u;
    const char *p = path;
    while (*p == '/') ++p;
    if (!*p) {
        *out_ino = ino;
        return 0;
    }
    while (*p) {
        const char *seg = p;
        uint32_t slen = 0;
        while (p[slen] && p[slen] != '/') ++slen;
        uint32_t next_ino = 0;
        int r = fp_ext4_lookup_in_dir(fs, ino, seg, slen, &next_ino);
        if (r != 0) return r;
        ino = next_ino;
        p += slen;
        while (*p == '/') ++p;
    }
    *out_ino = ino;
    return 0;
}

static int rfs_stage_ext4_file_src(const struct fp_ext4_fs *fs, const char *ext4_path,
                                   const char *tftp_path, uint8_t source,
                                   uint8_t *dst_buf, uint32_t dst_cap,
                                   struct FgRfsPreseedHandoff *rh, int *too_big_out)
{
    if (too_big_out) *too_big_out = 0;
    if (!fs || !ext4_path || !tftp_path || !dst_buf || !rh) return 0;
    if (rh->file_count >= FG_RFS_PRESEED_MAX_FILES) return 0;
    if (rfs_handoff_has_path(rh, tftp_path)) return 0;

    uint32_t ino = 0;
    if (rfs_ext4_path_ino(fs, ext4_path, &ino) != 0) return 0;

    uint8_t inode_raw[128];
    if (fp_ext4_read_inode(fs, ino, inode_raw) != 0) return 0;
    uint16_t mode = fp_ext4_u16(inode_raw + 0x00);
    if ((mode & 0xF000u) != 0x8000u) return 0; /* regular files only */

    uint32_t fsize = fp_ext4_u32(inode_raw + 0x04);
    uint32_t off = (rh->total_bytes + 3u) & ~3u;
    if (fsize == 0u) return 0;
    if (off > dst_cap || fsize > dst_cap - off) {
        if (too_big_out) *too_big_out = 1;
        return 0;
    }

    int got = fp_ext4_read_path(fs, ext4_path, dst_buf + off, fsize);
    if (got != (int)fsize) return 0;

    uint32_t idx = rh->file_count++;
    rfs_copy_cstr(rh->files[idx].path, FG_RFS_PRESEED_PATH_LEN, tftp_path);
    rh->files[idx].offset = off;
    rh->files[idx].size = fsize;
    rh->files[idx].source = source;
    rh->files[idx].reserved[0] = 0;
    rh->files[idx].reserved[1] = 0;
    rh->files[idx].reserved[2] = 0;
    rh->total_bytes = off + fsize;
    rh->flags |= FG_RFS_FLAG_NONEMPTY_SEED;
    return 1;
}

static int rfs_stage_ext4_file(const struct fp_ext4_fs *fs, const char *ext4_path,
                               const char *tftp_path, uint8_t *dst_buf, uint32_t dst_cap,
                               struct FgRfsPreseedHandoff *rh)
{
    return rfs_stage_ext4_file_src(fs, ext4_path, tftp_path, FG_RFS_SRC_PERSIST_FS,
                                   dst_buf, dst_cap, rh, 0);
}

static void rfs_join_path(char *out, unsigned cap, const char *dir, const char *name)
{
    unsigned pos = 0;
    for (unsigned i = 0; dir[i] && pos + 2u < cap; ++i) out[pos++] = dir[i];
    if (pos > 0 && out[pos - 1] != '/' && pos + 2u < cap) out[pos++] = '/';
    for (unsigned i = 0; name[i] && pos + 1u < cap; ++i) out[pos++] = name[i];
    out[pos] = 0;
}

static int rfs_skip_dir_filename(const char *name, unsigned nlen)
{
    if (nlen == 0u || nlen >= 32u) return 1;
    if (name[0] == '.' && (nlen == 1u || (nlen == 2u && name[1] == '.'))) return 1;
    if (rfs_cstr_ends_with(name, nlen, "_report.txt")) return 1;
    if (rfs_cstr_starts_with(name, nlen, "modem_efs_log")) return 1;
    if (rfs_cstr_eq(name, "mot_efs_buffered_log.txt")) return 1;
    return 0;
}

/* Discover regular files in an ext4 directory (two-step: collect names before
 * reading file payloads so fp_ext4_read_path never clobbers fs->scratch). */
static void rfs_stage_ext4_dir(const struct fp_ext4_fs *fs, const char *ext4_dir,
                               const char *tftp_prefix, uint8_t *dst_buf, uint32_t dst_cap,
                               struct FgRfsPreseedHandoff *rh)
{
    if (!rh || rh->file_count >= FG_RFS_PRESEED_MAX_FILES - 6u) return;
    uint32_t dir_ino = 0;
    if (rfs_ext4_path_ino(fs, ext4_dir, &dir_ino) != 0) return;

    uint8_t dir_inode[128];
    if (fp_ext4_read_inode(fs, dir_ino, dir_inode) != 0) return;
    if ((fp_ext4_u16(dir_inode + 0x00) & 0xF000u) != 0x4000u) return;

    uint32_t dsize = fp_ext4_u32(dir_inode + 0x04);
    uint32_t nblocks = (dsize + fs->blk_sz - 1u) / fs->blk_sz;
    if (nblocks > 8u) nblocks = 8u;

    enum { RFS_DIR_BATCH = 12 };
    char names[RFS_DIR_BATCH][32];
    unsigned found = 0;

    uint8_t *blk = fs->scratch;
    for (uint32_t lbn = 0; lbn < nblocks && found < RFS_DIR_BATCH; ++lbn) {
        uint64_t pblk = 0;
        if (fp_ext4_map_block(fs, dir_inode, lbn, &pblk) != 0 || pblk == 0) continue;
        if (fs->read(fs->ctx, pblk * fs->blk_sz, blk, fs->blk_sz) != 0) break;

        uint32_t pos = 0;
        while (pos + 8u <= fs->blk_sz && found < RFS_DIR_BATCH) {
            uint32_t e_ino = fp_ext4_u32(blk + pos);
            uint16_t rec_len = fp_ext4_u16(blk + pos + 4u);
            uint8_t e_nlen = blk[pos + 6u];
            uint8_t e_ft = blk[pos + 7u];
            if (rec_len < 8u || (rec_len & 3u) || pos + rec_len > fs->blk_sz) break;
            if (e_ino != 0 && (e_ft == 0u || e_ft == 1u) &&
                8u + e_nlen <= rec_len && e_nlen > 0 && e_nlen < 32u) {
                char candidate[32];
                for (unsigned k = 0; k < e_nlen; ++k) candidate[k] = (char)blk[pos + 8u + k];
                candidate[e_nlen] = 0;
                char dst_path[FG_RFS_PRESEED_PATH_LEN];
                rfs_join_path(dst_path, sizeof(dst_path), tftp_prefix, candidate);
                if (!rfs_skip_dir_filename(candidate, e_nlen) &&
                    !rfs_handoff_has_path(rh, dst_path)) {
                    rfs_copy_cstr(names[found], sizeof(names[found]), candidate);
                    ++found;
                }
            }
            pos += rec_len;
        }
    }

    for (unsigned i = 0; i < found && rh->file_count < FG_RFS_PRESEED_MAX_FILES - 6u; ++i) {
        char src_path[96];
        char dst_path[FG_RFS_PRESEED_PATH_LEN];
        rfs_join_path(src_path, sizeof(src_path), ext4_dir, names[i]);
        rfs_join_path(dst_path, sizeof(dst_path), tftp_prefix, names[i]);
        rfs_stage_ext4_file(fs, src_path, dst_path, dst_buf, dst_cap, rh);
    }
}

static void rfs_preseed_stage_from_ext4(const struct fp_ext4_fs *fs, uint8_t *dst_buf,
                                        uint32_t dst_cap, struct FgRfsPreseedHandoff *rh)
{
    if (!fs || !dst_buf || !rh) return;

    uint32_t probe_ino = 0;
    if (rfs_ext4_path_ino(fs, "/rfs/msm/mpss", &probe_ino) == 0) rh->found_mask |= (1u << 16);
    if (rfs_ext4_path_ino(fs, "/rfs/msm/mpss/readwrite", &probe_ino) == 0) rh->found_mask |= (1u << 17);
    if (rfs_ext4_path_ino(fs, "/rfs/shared", &probe_ino) == 0) rh->found_mask |= (1u << 18);
    if (rfs_ext4_path_ino(fs, "/fps", &probe_ino) == 0) rh->found_mask |= (1u << 19);

    static const char *const priority_rel[] = {
        "shob.bin",           /* bit 0 */
        "dhob.bin",           /* bit 1 */
        "dhob.bin.bak",       /* bit 2 */
        "ticf.bin",           /* bit 3 */
        "datablock/id",       /* bit 4 */
        "datablock/slid",     /* bit 5 */
        "mot_rfs/imei_sv",    /* bit 6 */
        "prsrvd/id",          /* bit 7 */
        "prsrvd/iccid",       /* bit 8 */
        "efs_file_copy_done", /* bit 9 */
        "server_check.txt",   /* bit 10 */
    };
    const unsigned n_prio = (unsigned)(sizeof(priority_rel) / sizeof(priority_rel[0]));
    for (unsigned i = 0; i < n_prio; ++i) {
        char ext4_rw[96];
        char ext4_flat[96];
        char tftp_path[FG_RFS_PRESEED_PATH_LEN];
        rfs_join_path(ext4_rw, sizeof(ext4_rw), "/rfs/msm/mpss/readwrite", priority_rel[i]);
        rfs_join_path(ext4_flat, sizeof(ext4_flat), "/rfs/msm/mpss", priority_rel[i]);
        rfs_join_path(tftp_path, sizeof(tftp_path), "/readwrite", priority_rel[i]);

        int staged = rfs_stage_ext4_file(fs, ext4_rw, tftp_path, dst_buf, dst_cap, rh);
        if (!staged) staged = rfs_stage_ext4_file(fs, ext4_flat, tftp_path, dst_buf, dst_cap, rh);
        if (staged) rh->found_mask |= (1u << i);
    }

    rfs_stage_ext4_dir(fs, "/rfs/msm/mpss/readwrite", "/readwrite", dst_buf, dst_cap, rh);
    rfs_stage_ext4_dir(fs, "/rfs/msm/mpss", "/readwrite", dst_buf, dst_cap, rh);
    rfs_stage_ext4_dir(fs, "/rfs/msm/mpss/datablock", "/readwrite/datablock", dst_buf, dst_cap, rh);
    rfs_stage_ext4_dir(fs, "/rfs/msm/mpss/mot_rfs", "/readwrite/mot_rfs", dst_buf, dst_cap, rh);
    rfs_stage_ext4_dir(fs, "/rfs/msm/mpss/prsrvd", "/readwrite/prsrvd", dst_buf, dst_cap, rh);
    rfs_stage_ext4_dir(fs, "/rfs/shared", "/shared", dst_buf, dst_cap, rh);
}

/* Stage MCFG carrier blobs requested over TFTP at `/readonly/vendor/fsg/<rel>`
 * from the read-only `fsg` (`fsg_a`/`fsg_b`/`fsg`) ext4 partition. */
static void rfs_preseed_stage_fsg_ext4(const struct fp_ext4_fs *fs, uint8_t *dst_buf,
                                       uint32_t dst_cap, struct FgRfsPreseedHandoff *rh)
{
    if (!fs || !dst_buf || !rh) return;

    static const char *const fsg_targets[] = {
        "tmo_usa_stock.mbn",   /* bit 20 */
        "mcfg_hw/mbn_hw.dig",  /* bit 21 */
        "mcfg_sw/mbn_sw.dig",  /* bit 22 */
        "mcfg_hw/mbn_hw.txt",  /* bit 23 */
        "mcfg_sw/mbn_sw.txt",  /* bit 24 */
        "oem_hw.txt",          /* bit 25 */
        "oem_sw.txt",          /* bit 26 */
    };
    const unsigned n_fsg = (unsigned)(sizeof(fsg_targets) / sizeof(fsg_targets[0]));
    for (unsigned i = 0; i < n_fsg; ++i) {
        char ext4_root[96];
        char ext4_sub[96];
        char tftp_path[FG_RFS_PRESEED_PATH_LEN];
        int too_big = 0;
        rfs_join_path(ext4_root, sizeof(ext4_root), "", fsg_targets[i]);
        rfs_join_path(ext4_sub, sizeof(ext4_sub), "/vendor/fsg", fsg_targets[i]);
        rfs_join_path(tftp_path, sizeof(tftp_path), "/readonly/vendor/fsg", fsg_targets[i]);

        int staged = rfs_stage_ext4_file_src(fs, ext4_root, tftp_path, FG_RFS_SRC_GPT_FSG,
                                             dst_buf, dst_cap, rh, &too_big);
        if (!staged && !too_big) {
            staged = rfs_stage_ext4_file_src(fs, ext4_sub, tftp_path, FG_RFS_SRC_GPT_FSG,
                                             dst_buf, dst_cap, rh, &too_big);
        }
        if (staged) rh->found_mask |= (1u << (20u + i));
        else if (too_big && i == 0u) rh->found_mask |= (1u << 27);
    }
}

/* Stage fallback MCFG HW/SW digests & lists from the read-only `modem`
 * (`NON-HLOS` `/image/`) ext4 partition when absent from `fsg` (e.g.
 * `/readonly/vendor/fsg/mcfg_hw/mbn_hw.dig`). Strictly SCSI READ(10)-only. */
static void rfs_preseed_stage_modem_ext4(const struct fp_ext4_fs *fs, uint8_t *dst_buf,
                                         uint32_t dst_cap, struct FgRfsPreseedHandoff *rh)
{
    if (!fs || !dst_buf || !rh) return;

    static const struct {
        const char *modem_rel;
        const char *fsg_rel;
        unsigned    bit;
    } modem_targets[] = {
        { "mbn_hw.dig",  "mcfg_hw/mbn_hw.dig",  21u },
        { "mbn_hw.txt",  "mcfg_hw/mbn_hw.txt",  23u },
        { "mbn_sw.txt",  "mcfg_sw/mbn_sw.txt",  24u },
        { "oem_hw.txt",  "oem_hw.txt",          25u },
        { "oem_sw.txt",  "oem_sw.txt",          26u },
        { "mcfg_hw.mbn", "mcfg_hw/mcfg_hw.mbn", 28u },
        { "mcfg_sw.mbn", "mcfg_sw/mcfg_sw.mbn", 29u },
    };
    const unsigned n_mod = (unsigned)(sizeof(modem_targets) / sizeof(modem_targets[0]));
    for (unsigned i = 0; i < n_mod; ++i) {
        if (rh->found_mask & (1u << modem_targets[i].bit)) continue;
        char ext4_img[96];
        char ext4_root[96];
        char tftp_path[FG_RFS_PRESEED_PATH_LEN];
        int too_big = 0;
        rfs_join_path(ext4_img, sizeof(ext4_img), "/image", modem_targets[i].modem_rel);
        rfs_join_path(ext4_root, sizeof(ext4_root), "", modem_targets[i].modem_rel);
        rfs_join_path(tftp_path, sizeof(tftp_path), "/readonly/vendor/fsg", modem_targets[i].fsg_rel);

        int staged = rfs_stage_ext4_file_src(fs, ext4_img, tftp_path, FG_RFS_SRC_GPT_MODEM,
                                             dst_buf, dst_cap, rh, &too_big);
        if (!staged && !too_big) {
            staged = rfs_stage_ext4_file_src(fs, ext4_root, tftp_path, FG_RFS_SRC_GPT_MODEM,
                                             dst_buf, dst_cap, rh, &too_big);
        }
        if (staged) rh->found_mask |= (1u << modem_targets[i].bit);
    }
}

#if !defined(FG_HOST_TEST) && defined(FOGONA_WLAN_LOADER)

enum {
    RFS_UFS_HCI       = 0x04804000u,
    RFS_UFS_BLOCK     = 4096u,
    /* Placed in upper FG_WLAN_DMA tail and wiped cleanly before leaving loader. */
    RFS_UFS_TRD       = FG_WLAN_DMA + 0x1e0000u, /* 4 KiB UTRD slot 0 */
    RFS_UFS_UCD       = FG_WLAN_DMA + 0x1e1000u, /* 4 KiB UCD + PRDT */
    RFS_UFS_DATA      = FG_WLAN_DMA + 0x1e2000u, /* 4 KiB read target */
    RFS_EXT4_SCRATCH  = FG_WLAN_DMA + 0x1e4000u, /* 8 KiB ext4 scratch */
    RFS_GPT_BUF       = FG_WLAN_DMA + 0x1e8000u, /* 16 KiB GPT copy */
    RFS_SCRATCH_BYTES = 0x0000c000u,             /* 0x1e0000..0x1ec000 */
    RFS_RAW_GPT_CAP   = 65536u,                  /* cap raw hob/dhob snapshot at 64 KiB */
};

struct rfs_ufs_part {
    uint32_t lun;
    uint32_t first_lba;
    uint64_t bytes;
    uint32_t cached_lba;
    int      cache_valid;
    int      found;
    uint8_t  slot_attr; /* GPT entry byte 54: A/B active (0x04) & priority [1:0] */
};

static inline void rfs_fence(void) { __asm__ volatile("dsb sy" ::: "memory"); }

static inline uint32_t rfs_r32(uint64_t addr)
{
    uint32_t v = *(volatile uint32_t *)(uintptr_t)addr;
    rfs_fence();
    return v;
}

static inline void rfs_w32(uint64_t addr, uint32_t v)
{
    rfs_fence();
    *(volatile uint32_t *)(uintptr_t)addr = v;
    rfs_fence();
}

static uint64_t rfs_le(const volatile uint8_t *p, unsigned n)
{
    uint64_t v = 0;
    while (n) v = (v << 8) | p[--n];
    return v;
}

static uint32_t rfs_crc32(const volatile uint8_t *p, unsigned n, int gpt_hdr)
{
    uint32_t sum = ~0u;
    for (unsigned i = 0; i < n; ++i) {
        sum ^= (gpt_hdr && i >= 16u && i < 20u) ? 0u : p[i];
        for (unsigned b = 0; b < 8u; ++b)
            sum = (sum >> 1) ^ ((0u - (sum & 1u)) & 0xedb88320u);
    }
    return ~sum;
}

static int rfs_gpt_name_eq(const volatile uint8_t *utf16, const char *ascii)
{
    for (; *ascii; ++ascii, utf16 += 2) {
        if (utf16[0] != (uint8_t)*ascii || utf16[1] != 0u) return 0;
    }
    return utf16[0] == 0u && utf16[1] == 0u;
}

/* Strictly READ-ONLY SCSI READ(10) (opcode 0x28) of one 4 KiB UFS block. */
static int rfs_ufs_read_block(uint32_t lun, uint32_t lba)
{
    if (rfs_r32(RFS_UFS_HCI + 0x58u) & 1u) return 0;

    volatile uint32_t *trd = (volatile uint32_t *)(uintptr_t)RFS_UFS_TRD;
    volatile uint8_t *ucd = (volatile uint8_t *)(uintptr_t)RFS_UFS_UCD;
    volatile uint32_t *prdt = (volatile uint32_t *)(uintptr_t)(RFS_UFS_UCD + 1024u);

    for (unsigned i = 0; i < (2u * RFS_UFS_BLOCK) / 4u; ++i) trd[i] = 0;
    trd[0] = 0x15000000u; /* DD=2 (read), CT=1 (UFS), INT=1 */
    trd[2] = 15u;
    trd[4] = RFS_UFS_UCD;
    trd[6] = (128u << 16) | 128u;
    trd[7] = (256u << 16) | 1u;

    ucd[0] = 1u;          /* COMMAND UPIU */
    ucd[1] = 0x40u;       /* R=1, W=0 */
    ucd[2] = (uint8_t)lun;
    ucd[14] = 0x10u;      /* 4096 bytes BE */
    ucd[16] = 0x28u;      /* SCSI READ(10) - read-only */
    ucd[18] = (uint8_t)(lba >> 24);
    ucd[19] = (uint8_t)(lba >> 16);
    ucd[20] = (uint8_t)(lba >> 8);
    ucd[21] = (uint8_t)lba;
    ucd[24] = 1u;

    prdt[0] = RFS_UFS_DATA;
    prdt[3] = RFS_UFS_BLOCK - 1u;

    rfs_fence();
    rfs_w32(RFS_UFS_HCI + 0x58u, 1u);

    uint64_t hz = read_cntfrq();
    if (!hz) hz = 19200000ul;
    uint64_t deadline = read_counter() + hz / 2u;
    while (rfs_r32(RFS_UFS_HCI + 0x58u) & 1u) {
        if (read_counter() >= deadline) return 0;
    }
    rfs_fence();
    return (trd[2] & 15u) == 0u && ucd[512] == 0x21u && ucd[518] == 0u && ucd[519] == 0u;
}

static int rfs_ufs_read_bytes(void *ctx, uint64_t byte_off, void *dst, uint32_t len)
{
    struct rfs_ufs_part *part = (struct rfs_ufs_part *)ctx;
    if (!part || !part->found || !dst) return -1;
    if (byte_off > part->bytes || (uint64_t)len > part->bytes - byte_off) return -2;

    const volatile uint8_t *dma = (const volatile uint8_t *)(uintptr_t)RFS_UFS_DATA;
    uint8_t *out = (uint8_t *)dst;
    uint32_t copied = 0;
    while (copied < len) {
        uint64_t cur = byte_off + copied;
        uint32_t rel_lba = (uint32_t)(cur / RFS_UFS_BLOCK);
        uint32_t blk_off = (uint32_t)(cur % RFS_UFS_BLOCK);
        uint32_t take = RFS_UFS_BLOCK - blk_off;
        if (take > len - copied) take = len - copied;
        uint32_t abs_lba = part->first_lba + rel_lba;
        if (!part->cache_valid || part->cached_lba != abs_lba) {
            if (!rfs_ufs_read_block(part->lun, abs_lba)) return -3;
            part->cached_lba = abs_lba;
            part->cache_valid = 1;
        }
        for (uint32_t i = 0; i < take; ++i) out[copied + i] = dma[blk_off + i];
        copied += take;
    }
    return 0;
}

static void rfs_scan_lun_gpt(uint32_t lun, struct rfs_ufs_part *persist_out,
                             struct rfs_ufs_part *hob_out, struct rfs_ufs_part *dhob_out,
                             struct rfs_ufs_part *fsg_a_out, struct rfs_ufs_part *fsg_b_out,
                             struct rfs_ufs_part *fsg_out,
                             struct rfs_ufs_part *modem_a_out, struct rfs_ufs_part *modem_b_out,
                             struct rfs_ufs_part *modem_out,
                             struct rfs_ufs_part *boot_a_out, struct rfs_ufs_part *boot_b_out)
{
    const volatile uint8_t *data = (const volatile uint8_t *)(uintptr_t)RFS_UFS_DATA;
    if (!rfs_ufs_read_block(lun, 1u)) return;
    if (rfs_le(data, 8u) != 0x5452415020494645ull) return; /* "EFI PART" */

    uint32_t hdr_sz = (uint32_t)rfs_le(data + 12u, 4u);
    if (hdr_sz < 92u || hdr_sz > RFS_UFS_BLOCK) return;
    if (rfs_crc32(data, hdr_sz, 1) != (uint32_t)rfs_le(data + 16u, 4u)) return;

    uint64_t first_u = rfs_le(data + 40u, 8u);
    uint64_t last_u = rfs_le(data + 48u, 8u);
    uint64_t table = rfs_le(data + 72u, 8u);
    uint32_t count = (uint32_t)rfs_le(data + 80u, 4u);
    uint32_t esize = (uint32_t)rfs_le(data + 84u, 4u);
    uint32_t ecrc = (uint32_t)rfs_le(data + 88u, 4u);

    if (table < 2u || table > 0xffffffffull || first_u < table || last_u > 0xffffffffull ||
        last_u < first_u || count == 0u || count > 128u || esize != 128u) {
        return;
    }
    uint32_t total = count * esize;
    if (total > 16384u || total > (first_u - table) * RFS_UFS_BLOCK) return;

    volatile uint8_t *gpt = (volatile uint8_t *)(uintptr_t)RFS_GPT_BUF;
    for (uint32_t off = 0; off < total; off += RFS_UFS_BLOCK) {
        uint32_t n = total - off;
        if (n > RFS_UFS_BLOCK) n = RFS_UFS_BLOCK;
        if (!rfs_ufs_read_block(lun, (uint32_t)(table + off / RFS_UFS_BLOCK))) return;
        for (uint32_t i = 0; i < n; ++i) gpt[off + i] = data[i];
    }
    if (rfs_crc32(gpt, total, 0) != ecrc) return;

    for (uint32_t i = 0; i < count; ++i) {
        const volatile uint8_t *e = gpt + i * 128u;
        uint64_t first = rfs_le(e + 32u, 8u);
        uint64_t last = rfs_le(e + 40u, 8u);
        if (first < first_u || last < first || last > last_u || last > 0xffffffffull) continue;
        struct rfs_ufs_part *target = 0;
        if (!persist_out->found && rfs_gpt_name_eq(e + 56u, "persist")) target = persist_out;
        else if (!hob_out->found && rfs_gpt_name_eq(e + 56u, "hob")) target = hob_out;
        else if (!dhob_out->found && rfs_gpt_name_eq(e + 56u, "dhob")) target = dhob_out;
        else if (!fsg_a_out->found && rfs_gpt_name_eq(e + 56u, "fsg_a")) target = fsg_a_out;
        else if (!fsg_b_out->found && rfs_gpt_name_eq(e + 56u, "fsg_b")) target = fsg_b_out;
        else if (!fsg_out->found && rfs_gpt_name_eq(e + 56u, "fsg")) target = fsg_out;
        else if (!modem_a_out->found && rfs_gpt_name_eq(e + 56u, "modem_a")) target = modem_a_out;
        else if (!modem_b_out->found && rfs_gpt_name_eq(e + 56u, "modem_b")) target = modem_b_out;
        else if (!modem_out->found && rfs_gpt_name_eq(e + 56u, "modem")) target = modem_out;
        else if (!boot_a_out->found && rfs_gpt_name_eq(e + 56u, "boot_a")) target = boot_a_out;
        else if (!boot_b_out->found && rfs_gpt_name_eq(e + 56u, "boot_b")) target = boot_b_out;
        if (!target) continue;

        target->lun = lun;
        target->first_lba = (uint32_t)first;
        target->bytes = (last - first + 1ull) * RFS_UFS_BLOCK;
        target->cached_lba = 0;
        target->cache_valid = 0;
        target->slot_attr = e[54];
        target->found = 1;
    }
}

static void rfs_stage_raw_part_fallback(struct rfs_ufs_part *part, const char *tftp_path,
                                        uint8_t source, uint8_t *dst_buf, uint32_t dst_cap,
                                        struct FgRfsPreseedHandoff *rh)
{
    if (!part->found || !part->bytes || rh->file_count >= FG_RFS_PRESEED_MAX_FILES) return;
    if (rfs_handoff_has_path(rh, tftp_path)) return;

    uint32_t off = (rh->total_bytes + 3u) & ~3u;
    if (off >= dst_cap) return;
    uint32_t want = part->bytes > RFS_RAW_GPT_CAP ? RFS_RAW_GPT_CAP : (uint32_t)part->bytes;
    if (want > dst_cap - off) want = (dst_cap - off) & ~(RFS_UFS_BLOCK - 1u);
    if (want < RFS_UFS_BLOCK) return;

    if (rfs_ufs_read_bytes(part, 0u, dst_buf + off, RFS_UFS_BLOCK) != 0) return;
    /* Ignore erased/blank partitions (all 0x00 or all 0xff). */
    uint8_t first_b = dst_buf[off];
    int nonblank = (first_b != 0x00u && first_b != 0xffu);
    for (uint32_t i = 1; i < RFS_UFS_BLOCK && !nonblank; ++i) {
        if (dst_buf[off + i] != first_b) nonblank = 1;
    }
    if (!nonblank) return;

    if (want > RFS_UFS_BLOCK) {
        if (rfs_ufs_read_bytes(part, RFS_UFS_BLOCK, dst_buf + off + RFS_UFS_BLOCK,
                               want - RFS_UFS_BLOCK) != 0) {
            return;
        }
    }

    uint32_t idx = rh->file_count++;
    rfs_copy_cstr(rh->files[idx].path, FG_RFS_PRESEED_PATH_LEN, tftp_path);
    rh->files[idx].offset = off;
    rh->files[idx].size = want;
    rh->files[idx].source = source;
    rh->files[idx].reserved[0] = 0;
    rh->files[idx].reserved[1] = 0;
    rh->files[idx].reserved[2] = 0;
    rh->total_bytes = off + want;
    rh->flags |= FG_RFS_FLAG_NONEMPTY_SEED;
}

static void rfs_preseed_probe_ufs(void (*log_value)(const char *, unsigned long))
{
    volatile uint8_t *rh_raw = (volatile uint8_t *)(uintptr_t)(FG_WLAN_HANDOFF + FG_RFS_PRESEED_HANDOFF_OFFSET);
    for (unsigned i = 0; i < sizeof(struct FgRfsPreseedHandoff); ++i) rh_raw[i] = 0;

    struct FgRfsPreseedHandoff local = {0};
    local.magic = FG_RFS_PRESEED_HANDOFF_MAGIC;

    uint32_t hcs = rfs_r32(RFS_UFS_HCI + 0x30u);
    uint32_t dbr = rfs_r32(RFS_UFS_HCI + 0x58u);
    if ((hcs & 3u) != 3u || dbr != 0u) {
        local.persist_err = -100;
        const uint8_t *src = (const uint8_t *)&local;
        for (unsigned i = 0; i < sizeof(local); ++i) rh_raw[i] = src[i];
        log_value("rfs: ufs_not_ready ", ((unsigned long)dbr << 32) | hcs);
        return;
    }

    int wdt = arm_ap_watchdog();
    uint32_t old_base = rfs_r32(RFS_UFS_HCI + 0x50u);
    uint32_t old_high = rfs_r32(RFS_UFS_HCI + 0x54u);
    uint32_t old_run  = rfs_r32(RFS_UFS_HCI + 0x60u);
    rfs_w32(RFS_UFS_HCI + 0x60u, 0u);
    rfs_w32(RFS_UFS_HCI + 0x50u, RFS_UFS_TRD);
    rfs_w32(RFS_UFS_HCI + 0x54u, 0u);
    rfs_w32(RFS_UFS_HCI + 0x60u, 1u);

    struct rfs_ufs_part persist = {0}, hob = {0}, dhob = {0};
    struct rfs_ufs_part fsg_a = {0}, fsg_b = {0}, fsg_plain = {0};
    struct rfs_ufs_part modem_a = {0}, modem_b = {0}, modem_plain = {0};
    struct rfs_ufs_part boot_a = {0}, boot_b = {0};
    for (uint32_t lun = 0; lun < 6u; ++lun) {
        if (rfs_r32(RFS_UFS_HCI + 0x58u) & 1u) break;
        rfs_scan_lun_gpt(lun, &persist, &hob, &dhob,
                         &fsg_a, &fsg_b, &fsg_plain,
                         &modem_a, &modem_b, &modem_plain,
                         &boot_a, &boot_b);
    }

    uint8_t *dst_buf = (uint8_t *)(uintptr_t)FG_WLAN_RFS_PRESEED_PA;
    if (persist.found) {
        local.flags |= FG_RFS_FLAG_PERSIST_GPT;
        struct fp_ext4_fs fs;
        int mr = fp_ext4_mount(&fs, rfs_ufs_read_bytes, &persist, persist.bytes,
                               (uint8_t *)(uintptr_t)RFS_EXT4_SCRATCH);
        local.persist_err = mr;
        if (mr == 0) {
            local.flags |= FG_RFS_FLAG_PERSIST_EXT4;
            rfs_preseed_stage_from_ext4(&fs, dst_buf, FG_WLAN_RFS_PRESEED_BYTES, &local);
        }
    } else {
        local.persist_err = -200;
    }

    {
        int prefer_b = boot_b.found &&
            ((boot_b.slot_attr & 0x04u) != 0u ||
             (!boot_a.found || (boot_b.slot_attr & 0x03u) > (boot_a.slot_attr & 0x03u)));
        struct rfs_ufs_part *fsg_cands[3] = {
            prefer_b ? &fsg_b : &fsg_a,
            prefer_b ? &fsg_a : &fsg_b,
            &fsg_plain
        };
        for (unsigned c = 0; c < 3u; ++c) {
            struct rfs_ufs_part *fp = fsg_cands[c];
            if (!fp->found) continue;
            local.flags |= FG_RFS_FLAG_FSG_GPT;
            struct fp_ext4_fs fsg_fs;
            if (fp_ext4_mount(&fsg_fs, rfs_ufs_read_bytes, fp, fp->bytes,
                              (uint8_t *)(uintptr_t)RFS_EXT4_SCRATCH) == 0) {
                local.flags |= FG_RFS_FLAG_FSG_EXT4;
                rfs_preseed_stage_fsg_ext4(&fsg_fs, dst_buf, FG_WLAN_RFS_PRESEED_BYTES, &local);
                break;
            }
        }
        struct rfs_ufs_part *modem_cands[3] = {
            prefer_b ? &modem_b : &modem_a,
            prefer_b ? &modem_a : &modem_b,
            &modem_plain
        };
        for (unsigned c = 0; c < 3u; ++c) {
            struct rfs_ufs_part *mp = modem_cands[c];
            if (!mp->found) continue;
            local.flags |= FG_RFS_FLAG_MODEM_GPT;
            struct fp_ext4_fs modem_fs;
            if (fp_ext4_mount(&modem_fs, rfs_ufs_read_bytes, mp, mp->bytes,
                              (uint8_t *)(uintptr_t)RFS_EXT4_SCRATCH) == 0) {
                local.flags |= FG_RFS_FLAG_MODEM_EXT4;
                rfs_preseed_stage_modem_ext4(&modem_fs, dst_buf, FG_WLAN_RFS_PRESEED_BYTES, &local);
                break;
            }
        }
    }

    if (hob.found) {
        local.flags |= FG_RFS_FLAG_GPT_HOB;
        local.hob_part_bytes = hob.bytes > 0xffffffffull ? 0xffffffffu : (uint32_t)hob.bytes;
        rfs_stage_raw_part_fallback(&hob, "/readwrite/shob.bin", FG_RFS_SRC_GPT_HOB,
                                    dst_buf, FG_WLAN_RFS_PRESEED_BYTES, &local);
    }
    if (dhob.found) {
        local.flags |= FG_RFS_FLAG_GPT_DHOB;
        local.dhob_part_bytes = dhob.bytes > 0xffffffffull ? 0xffffffffu : (uint32_t)dhob.bytes;
        rfs_stage_raw_part_fallback(&dhob, "/readwrite/dhob.bin", FG_RFS_SRC_GPT_DHOB,
                                    dst_buf, FG_WLAN_RFS_PRESEED_BYTES, &local);
    }

    if (rfs_r32(RFS_UFS_HCI + 0x58u) == 0u) {
        rfs_w32(RFS_UFS_HCI + 0x60u, 0u);
        rfs_w32(RFS_UFS_HCI + 0x50u, old_base);
        rfs_w32(RFS_UFS_HCI + 0x54u, old_high);
        rfs_w32(RFS_UFS_HCI + 0x60u, old_run);
    }
    if (wdt) disarm_ap_watchdog();

    volatile uint64_t *scratch = (volatile uint64_t *)(uintptr_t)RFS_UFS_TRD;
    for (unsigned i = 0; i < RFS_SCRATCH_BYTES / 8u; ++i) scratch[i] = 0;

    rfs_fence();
    const uint8_t *src = (const uint8_t *)&local;
    for (unsigned i = 0; i < sizeof(local); ++i) rh_raw[i] = src[i];
    rfs_fence();

    log_value("rfs: preseed files/bytes ",
              ((unsigned long)local.flags << 48) | ((unsigned long)local.file_count << 32) | local.total_bytes);
}

#endif /* !FG_HOST_TEST && FOGONA_WLAN_LOADER */
