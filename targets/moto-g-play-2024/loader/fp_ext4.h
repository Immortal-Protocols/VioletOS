/* Minimal freestanding, strictly read-only ext2/ext3/ext4 path reader.
 * Used by fogona's Phase 1 fingerprint probe to passively read
 * /fps/vendor_id and /fps/last_vendor_id from the UFS `persist` partition.
 * Also host-testable directly against ext4 images.
 */
#pragma once
#include <stdint.h>

typedef int (*fp_ext4_read_fn)(void *ctx, uint64_t byte_off, void *dst, uint32_t len);

struct fp_ext4_fs {
    fp_ext4_read_fn read;
    void *ctx;
    uint64_t part_bytes;
    uint32_t blk_sz;
    uint32_t first_data_blk;
    uint32_t inodes_count;
    uint32_t inodes_per_group;
    uint32_t inode_size;
    uint32_t desc_size;
    uint64_t blocks_count;
    uint8_t *scratch; /* caller-provided 8192-byte scratch buffer (two 4 KiB blocks) */
};

static inline uint16_t fp_ext4_u16(const uint8_t *p) {
    return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}
static inline uint32_t fp_ext4_u32(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static int fp_ext4_mount(struct fp_ext4_fs *fs, fp_ext4_read_fn read, void *ctx,
                         uint64_t part_bytes, uint8_t scratch8k[8192]) {
    if (!fs || !read || !scratch8k || part_bytes < 4096) return -1;
    fs->read = read;
    fs->ctx = ctx;
    fs->part_bytes = part_bytes;
    fs->scratch = scratch8k;

    uint8_t *sb = scratch8k;
    if (read(ctx, 1024, sb, 1024) != 0) return -2;
    if (fp_ext4_u16(sb + 0x38) != 0xEF53u) return -3;

    uint32_t log_bs = fp_ext4_u32(sb + 0x18);
    if (log_bs > 2u) return -4; /* support 1 KiB, 2 KiB, 4 KiB blocks */
    fs->blk_sz = 1024u << log_bs;
    fs->first_data_blk = fp_ext4_u32(sb + 0x14);
    fs->inodes_count = fp_ext4_u32(sb + 0x00);
    fs->inodes_per_group = fp_ext4_u32(sb + 0x28);
    uint32_t rev = fp_ext4_u32(sb + 0x4c);
    fs->inode_size = (rev == 0) ? 128u : fp_ext4_u16(sb + 0x58);
    uint32_t incompat = fp_ext4_u32(sb + 0x60);
    uint16_t raw_desc = fp_ext4_u16(sb + 0xfe);
    fs->desc_size = ((incompat & 0x80u) && raw_desc >= 64u && raw_desc <= 1024u) ? raw_desc : 32u;
    uint64_t blks = fp_ext4_u32(sb + 0x04);
    if (incompat & 0x80u) blks |= ((uint64_t)fp_ext4_u32(sb + 0x150) << 32);
    fs->blocks_count = blks;

    if (!fs->inodes_count || !fs->inodes_per_group ||
        fs->inode_size < 128u || fs->inode_size > fs->blk_sz ||
        !fs->blocks_count || fs->blocks_count > part_bytes / fs->blk_sz) {
        return -5;
    }
    return 0;
}

static int fp_ext4_read_inode(const struct fp_ext4_fs *fs, uint32_t ino, uint8_t inode_raw[128]) {
    if (ino == 0 || ino > fs->inodes_count) return -1;
    uint32_t group = (ino - 1u) / fs->inodes_per_group;
    uint32_t idx = (ino - 1u) % fs->inodes_per_group;

    uint64_t gdt_off = (uint64_t)(fs->first_data_blk + 1u) * fs->blk_sz +
                       (uint64_t)group * fs->desc_size;
    if (gdt_off + fs->desc_size > fs->part_bytes) return -2;

    uint8_t gd[64];
    uint32_t gd_len = fs->desc_size >= 64u ? 64u : 32u;
    if (fs->read(fs->ctx, gdt_off, gd, gd_len) != 0) return -3;

    uint64_t itbl_blk = fp_ext4_u32(gd + 0x08);
    if (gd_len >= 64u) itbl_blk |= ((uint64_t)fp_ext4_u32(gd + 0x28) << 32);
    if (itbl_blk >= fs->blocks_count) return -4;

    uint64_t ino_off = itbl_blk * fs->blk_sz + (uint64_t)idx * fs->inode_size;
    if (ino_off + 128u > fs->part_bytes) return -5;
    return fs->read(fs->ctx, ino_off, inode_raw, 128u);
}

/* Map logical block `lbn` of `inode_raw` to physical block `*pblk` (0 = hole/sparse). */
static int fp_ext4_map_block(const struct fp_ext4_fs *fs, const uint8_t inode_raw[128],
                             uint32_t lbn, uint64_t *pblk) {
    *pblk = 0;
    uint32_t flags = fp_ext4_u32(inode_raw + 0x20);
    const uint8_t *iblk = inode_raw + 0x28;

    if (flags & 0x00080000u) {
        /* EXT4_EXTENTS_FL: walk extent tree starting in i_block[0..59]. */
        const uint8_t *node = iblk;
        uint32_t node_bytes = 60u;
        uint8_t *idx_buf = fs->scratch + 4096;

        for (unsigned level = 0; level < 6u; ++level) {
            if (fp_ext4_u16(node + 0) != 0xF30Au) return -1;
            uint16_t entries = fp_ext4_u16(node + 2);
            uint16_t depth = fp_ext4_u16(node + 6);
            if (12u + (uint32_t)entries * 12u > node_bytes) return -2;

            if (depth == 0) {
                for (uint16_t i = 0; i < entries; ++i) {
                    const uint8_t *e = node + 12u + (uint32_t)i * 12u;
                    uint32_t ee_block = fp_ext4_u32(e + 0);
                    uint16_t ee_len = fp_ext4_u16(e + 4);
                    uint16_t ee_hi = fp_ext4_u16(e + 6);
                    uint32_t ee_lo = fp_ext4_u32(e + 8);
                    int unwritten = (ee_len > 32768u);
                    uint32_t len = unwritten ? (uint32_t)(ee_len - 32768u) : (uint32_t)ee_len;
                    if (lbn >= ee_block && (lbn - ee_block) < len) {
                        if (unwritten) { *pblk = 0; return 0; }
                        uint64_t start = ((uint64_t)ee_hi << 32) | ee_lo;
                        uint64_t phys = start + (lbn - ee_block);
                        if (phys >= fs->blocks_count) return -3;
                        *pblk = phys;
                        return 0;
                    }
                }
                *pblk = 0;
                return 0;
            }

            /* Internal index node: pick last entry with ei_block <= lbn. */
            if (entries == 0) return 0;
            const uint8_t *chosen = 0;
            for (uint16_t i = 0; i < entries; ++i) {
                const uint8_t *ix = node + 12u + (uint32_t)i * 12u;
                if (fp_ext4_u32(ix + 0) <= lbn) chosen = ix;
                else break;
            }
            if (!chosen) return 0;
            uint64_t next_blk = ((uint64_t)fp_ext4_u16(chosen + 8) << 32) | fp_ext4_u32(chosen + 4);
            if (next_blk >= fs->blocks_count) return -4;
            if (fs->read(fs->ctx, next_blk * fs->blk_sz, idx_buf, fs->blk_sz) != 0) return -5;
            node = idx_buf;
            node_bytes = fs->blk_sz;
        }
        return -6;
    }

    /* Legacy direct / single-indirect blocks. */
    if (lbn < 12u) {
        uint64_t b = fp_ext4_u32(iblk + lbn * 4u);
        if (b >= fs->blocks_count) return -7;
        *pblk = b;
        return 0;
    }
    uint32_t ptrs = fs->blk_sz / 4u;
    if (lbn < 12u + ptrs) {
        uint64_t ind = fp_ext4_u32(iblk + 12u * 4u);
        if (!ind) return 0;
        if (ind >= fs->blocks_count) return -8;
        uint8_t *ind_buf = fs->scratch + 4096;
        if (fs->read(fs->ctx, ind * fs->blk_sz, ind_buf, fs->blk_sz) != 0) return -9;
        uint64_t b = fp_ext4_u32(ind_buf + (lbn - 12u) * 4u);
        if (b >= fs->blocks_count) return -10;
        *pblk = b;
        return 0;
    }
    return -11;
}

static int fp_ext4_lookup_in_dir(const struct fp_ext4_fs *fs, uint32_t dir_ino,
                                 const char *name, uint32_t name_len, uint32_t *out_ino) {
    uint8_t inode_raw[128];
    if (fp_ext4_read_inode(fs, dir_ino, inode_raw) != 0) return -1;
    uint16_t mode = fp_ext4_u16(inode_raw + 0x00);
    if ((mode & 0xF000u) != 0x4000u) return -2; /* not a directory */

    uint32_t size = fp_ext4_u32(inode_raw + 0x04);
    uint32_t nblocks = (size + fs->blk_sz - 1u) / fs->blk_sz;
    if (nblocks > 32u) nblocks = 32u; /* bounded scan */

    uint8_t *blk = fs->scratch;
    for (uint32_t lbn = 0; lbn < nblocks; ++lbn) {
        uint64_t pblk = 0;
        if (fp_ext4_map_block(fs, inode_raw, lbn, &pblk) != 0) return -3;
        if (pblk == 0) continue;
        if (fs->read(fs->ctx, pblk * fs->blk_sz, blk, fs->blk_sz) != 0) return -4;

        uint32_t pos = 0;
        while (pos + 8u <= fs->blk_sz) {
            uint32_t e_ino = fp_ext4_u32(blk + pos);
            uint16_t rec_len = fp_ext4_u16(blk + pos + 4u);
            uint8_t e_nlen = blk[pos + 6u];
            if (rec_len < 8u || (rec_len & 3u) || pos + rec_len > fs->blk_sz) break;
            if (e_ino != 0 && e_nlen == name_len && 8u + e_nlen <= rec_len) {
                int match = 1;
                for (uint32_t k = 0; k < name_len; ++k) {
                    if (blk[pos + 8u + k] != (uint8_t)name[k]) { match = 0; break; }
                }
                if (match) {
                    *out_ino = e_ino;
                    return 0;
                }
            }
            pos += rec_len;
        }
    }
    return -5; /* not found */
}

/* Read up to `cap` bytes of regular file at `path` (e.g. "/fps/vendor_id").
 * Returns bytes read (>= 0) or negative error code. */
static int fp_ext4_read_path(const struct fp_ext4_fs *fs, const char *path,
                             uint8_t *dst, uint32_t cap) {
    if (!fs || !path || !dst || !cap) return -1;
    uint32_t ino = 2u; /* ext4 root inode */
    const char *p = path;
    while (*p == '/') ++p;
    if (!*p) return -2;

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

    uint8_t inode_raw[128];
    if (fp_ext4_read_inode(fs, ino, inode_raw) != 0) return -10;
    uint16_t mode = fp_ext4_u16(inode_raw + 0x00);
    if ((mode & 0xF000u) != 0x8000u) return -11; /* not a regular file */

    uint32_t size = fp_ext4_u32(inode_raw + 0x04);
    uint32_t want = size < cap ? size : cap;
    uint32_t flags = fp_ext4_u32(inode_raw + 0x20);
    if (flags & 0x10000000u) {
        /* EXT4_INLINE_DATA_FL */
        if (want > 60u) want = 60u;
        for (uint32_t i = 0; i < want; ++i) dst[i] = inode_raw[0x28u + i];
        return (int)want;
    }

    uint32_t copied = 0;
    uint8_t *blk = fs->scratch;
    while (copied < want) {
        uint32_t lbn = copied / fs->blk_sz;
        uint32_t chunk = want - copied;
        if (chunk > fs->blk_sz) chunk = fs->blk_sz;
        uint64_t pblk = 0;
        if (fp_ext4_map_block(fs, inode_raw, lbn, &pblk) != 0) return -12;
        if (pblk == 0) {
            for (uint32_t i = 0; i < chunk; ++i) dst[copied + i] = 0;
        } else {
            if (fs->read(fs->ctx, pblk * fs->blk_sz, blk, fs->blk_sz) != 0) return -13;
            for (uint32_t i = 0; i < chunk; ++i) dst[copied + i] = blk[i];
        }
        copied += chunk;
    }
    return (int)copied;
}
