/* Freestanding FastRPC reverse-RPC (apps_remotectl + apps_std) VFS for fogona ADSP sensors. */
#include <stddef.h>
#include "fastrpc_vfs.h"
#include "fastrpc_vfs_data.inc"

enum {
    VFS_ERR_OK       = 0,
    VFS_ERR_GENERIC  = -1,
    VFS_ERR_ENOENT   = 2,
    VFS_ERR_EBADF    = 9,
    VFS_ERR_EACCES   = 13,
    VFS_ERR_EBADPARM = 14,
    VFS_ERR_ENOSPC   = 28,
    VFS_ERR_EUNSUPP  = 20,
    VFS_RAM_INIT_CAP = 256u,
    VFS_DT_DIR       = 4u,
    VFS_DT_REG       = 8u,
};

static uint32_t vfs_r32(const uint8_t *p)
{
    return (uint32_t)p[0]
         | ((uint32_t)p[1] << 8)
         | ((uint32_t)p[2] << 16)
         | ((uint32_t)p[3] << 24);
}

static uint64_t vfs_r64(const uint8_t *p)
{
    return (uint64_t)vfs_r32(p) | ((uint64_t)vfs_r32(p + 4) << 32);
}

static void vfs_w32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)(v & 0xffu);
    p[1] = (uint8_t)((v >> 8) & 0xffu);
    p[2] = (uint8_t)((v >> 16) & 0xffu);
    p[3] = (uint8_t)((v >> 24) & 0xffu);
}

static void vfs_w64(uint8_t *p, uint64_t v)
{
    vfs_w32(p, (uint32_t)(v & 0xffffffffu));
    vfs_w32(p + 4, (uint32_t)(v >> 32));
}

static void vfs_zero(void *dst, size_t n)
{
    uint8_t *d = (uint8_t *)dst;
    for (size_t i = 0; i < n; ++i) d[i] = 0u;
}

static void vfs_copy(void *dst, const void *src, size_t n)
{
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    for (size_t i = 0; i < n; ++i) d[i] = s[i];
}

static size_t vfs_strlen(const char *s)
{
    size_t n = 0;
    while (s && s[n]) ++n;
    return n;
}

static int vfs_streq(const char *a, const char *b)
{
    size_t i = 0;
    while (a[i] && b[i]) {
        if (a[i] != b[i]) return 0;
        ++i;
    }
    return a[i] == b[i];
}

static uint32_t vfs_fnv1a(const char *s)
{
    uint32_t h = 0x811c9dc5u;
    for (size_t i = 0; s[i]; ++i) {
        h ^= (uint8_t)s[i];
        h *= 0x01000193u;
    }
    return h;
}

/* Collapse duplicate slashes, strip "/./" segments, and drop trailing '/' (except "/"). */
static int vfs_norm_path(const char *raw, uint32_t raw_len, char *out, size_t cap)
{
    if (!raw || raw_len == 0u || cap < 2u) return -1;
    uint32_t n = 0u;
    while (n < raw_len && raw[n] != '\0') ++n;
    uint32_t o = 0u;
    for (uint32_t i = 0u; i < n; ++i) {
        char c = raw[i];
        if (c == '/' && o > 0u && out[o - 1u] == '/') continue;
        if (c == '.' && (i + 1u == n || raw[i + 1u] == '/')) {
            if (o == 0u || out[o - 1u] == '/') continue;
        }
        if (o + 1u >= cap) return -1;
        out[o++] = c;
    }
    while (o > 1u && out[o - 1u] == '/') --o;
    if (o == 0u) {
        out[0] = '/';
        o = 1u;
    }
    out[o] = '\0';
    return 0;
}

static int vfs_read_cstr(const struct fastrpc_arg *arg, char *out, size_t cap)
{
    if (!arg || !arg->in_pv || arg->len == 0u) return -1;
    uint32_t lim = arg->len < cap - 1u ? arg->len : (uint32_t)(cap - 1u);
    uint32_t i = 0u;
    for (; i < lim && arg->in_pv[i] != '\0'; ++i) out[i] = (char)arg->in_pv[i];
    out[i] = '\0';
    return 0;
}

static int vfs_read_norm_path(const struct fastrpc_arg *arg, char *out, size_t cap)
{
    if (!arg || !arg->in_pv || arg->len == 0u) return -1;
    return vfs_norm_path((const char *)arg->in_pv, arg->len, out, cap);
}

static int vfs_has_c(const char *s, char c)
{
    for (size_t i = 0; s[i]; ++i) {
        if (s[i] == c) return 1;
    }
    return 0;
}

/* Extract the immediate child segment under dir_path, returning 1 (is_dir) or 0 (exact match) or -1. */
static int vfs_child_under(const char *dir_path, const char *item_path,
                           char *child_out, size_t cap, int *is_dir)
{
    size_t dlen = vfs_strlen(dir_path);
    const char *rest = NULL;
    if (dlen == 1u && dir_path[0] == '/') {
        if (item_path[0] != '/' || item_path[1] == '\0') return -1;
        rest = item_path + 1u;
    } else {
        for (size_t i = 0; i < dlen; ++i) {
            if (item_path[i] != dir_path[i]) return -1;
        }
        if (item_path[dlen] != '/') return -1;
        rest = item_path + dlen + 1u;
    }
    if (!rest[0]) return -1;
    size_t i = 0;
    while (rest[i] && rest[i] != '/') {
        if (i + 1u >= cap) return -1;
        child_out[i] = rest[i];
        ++i;
    }
    child_out[i] = '\0';
    *is_dir = (rest[i] == '/') ? 1 : 0;
    return 0;
}

static int vfs_find_rom(const char *path)
{
    for (size_t i = 0; i < sizeof(fastrpc_rom_files) / sizeof(fastrpc_rom_files[0]); ++i) {
        if (vfs_streq(path, fastrpc_rom_files[i].path)) return (int)i;
    }
    return -1;
}

static void vfs_arena_cstr(const struct fastrpc_vfs *vfs, uint32_t off, char *out, size_t cap)
{
    size_t i = 0;
    while (i + 1u < cap && off + i < vfs->arena_used) {
        char c = (char)vfs->arena[off + i];
        out[i] = c;
        if (c == '\0') return;
        ++i;
    }
    out[i] = '\0';
}

static int vfs_arena_eq(const struct fastrpc_vfs *vfs, uint32_t off, const char *s)
{
    size_t i = 0;
    while (s[i] && off + i < vfs->arena_used) {
        if ((char)vfs->arena[off + i] != s[i]) return 0;
        ++i;
    }
    return s[i] == '\0' && off + i < vfs->arena_used && vfs->arena[off + i] == '\0';
}

static void vfs_arena_free(struct fastrpc_vfs *vfs, uint32_t off, uint32_t len)
{
    if (!len) return;
    for (;;) {
        if (off + len == vfs->arena_used) {
            vfs->arena_used = off;
            int merged_tail = 0;
            for (uint32_t i = 0; i < vfs->free_ext_cnt; ++i) {
                if (vfs->free_ext[i].off + vfs->free_ext[i].len == vfs->arena_used) {
                    off = vfs->free_ext[i].off;
                    len = vfs->free_ext[i].len;
                    vfs->free_ext[i] = vfs->free_ext[--vfs->free_ext_cnt];
                    merged_tail = 1;
                    break;
                }
            }
            if (!merged_tail) return;
            continue;
        }
        int merged = 0;
        for (uint32_t i = 0; i < vfs->free_ext_cnt; ++i) {
            if (vfs->free_ext[i].off + vfs->free_ext[i].len == off) {
                off = vfs->free_ext[i].off;
                len += vfs->free_ext[i].len;
                vfs->free_ext[i] = vfs->free_ext[--vfs->free_ext_cnt];
                merged = 1;
                break;
            }
            if (off + len == vfs->free_ext[i].off) {
                len += vfs->free_ext[i].len;
                vfs->free_ext[i] = vfs->free_ext[--vfs->free_ext_cnt];
                merged = 1;
                break;
            }
        }
        if (!merged) break;
    }
    if (vfs->free_ext_cnt < FASTRPC_MAX_FREE_EXT) {
        vfs->free_ext[vfs->free_ext_cnt].off = off;
        vfs->free_ext[vfs->free_ext_cnt].len = len;
        vfs->free_ext_cnt++;
    }
}

static int vfs_arena_alloc(struct fastrpc_vfs *vfs, uint32_t need, uint32_t *out_off)
{
    if (!need) return -1;
    for (uint32_t i = 0; i < vfs->free_ext_cnt; ++i) {
        if (vfs->free_ext[i].len >= need) {
            *out_off = vfs->free_ext[i].off;
            if (vfs->free_ext[i].len == need) {
                vfs->free_ext[i] = vfs->free_ext[--vfs->free_ext_cnt];
            } else {
                vfs->free_ext[i].off += need;
                vfs->free_ext[i].len -= need;
            }
            return 0;
        }
    }
    if (vfs->arena_used + need > vfs->arena_cap) return -1;
    *out_off = vfs->arena_used;
    vfs->arena_used += need;
    return 0;
}

static int vfs_arena_alloc_cstr(struct fastrpc_vfs *vfs, const char *s,
                                uint32_t *out_off, uint16_t *out_cap)
{
    size_t len = vfs_strlen(s);
    if (len >= FASTRPC_PATH_CAP) len = FASTRPC_PATH_CAP - 1u;
    uint32_t need = (uint32_t)(len + 1u);
    uint32_t off = 0u;
    if (vfs_arena_alloc(vfs, need, &off) != 0) return -1;
    for (size_t i = 0; i < len; ++i) vfs->arena[off + i] = (uint8_t)s[i];
    vfs->arena[off + len] = '\0';
    *out_off = off;
    if (out_cap) *out_cap = (uint16_t)need;
    return 0;
}

static void vfs_free_ram_slot(struct fastrpc_vfs *vfs, int idx)
{
    struct fastrpc_ram_file *rf = &vfs->ram_files[idx];
    if (!rf->used) return;
    rf->used = 0u;
    vfs_arena_free(vfs, rf->arena_off, rf->cap);
    vfs_arena_free(vfs, rf->path_off, rf->path_cap);
    rf->arena_off = 0u;
    rf->cap = 0u;
    rf->size = 0u;
    rf->path_off = 0u;
    rf->path_cap = 0u;
    if (vfs->ram_count > 0u) vfs->ram_count--;
}

static int vfs_find_ram(const struct fastrpc_vfs *vfs, const char *path)
{
    for (unsigned i = 0; i < FASTRPC_MAX_RAM_FILES; ++i) {
        if (vfs->ram_files[i].used && vfs_arena_eq(vfs, vfs->ram_files[i].path_off, path)) return (int)i;
    }
    return -1;
}

static int vfs_dir_exists(const struct fastrpc_vfs *vfs, const char *dir_path)
{
    if (vfs_streq(dir_path, "/")) return 1;
    for (unsigned i = 0; i < FASTRPC_MAX_RAM_DIRS; ++i) {
        if (vfs->ram_dirs[i].used && vfs_arena_eq(vfs, vfs->ram_dirs[i].path_off, dir_path)) return 1;
    }
    char child[FASTRPC_PATH_CAP];
    char rpath[FASTRPC_PATH_CAP];
    int dummy_dir = 0;
    for (size_t i = 0; i < sizeof(fastrpc_rom_files) / sizeof(fastrpc_rom_files[0]); ++i) {
        if (vfs_child_under(dir_path, fastrpc_rom_files[i].path, child, sizeof(child), &dummy_dir) == 0)
            return 1;
    }
    for (unsigned i = 0; i < FASTRPC_MAX_RAM_FILES; ++i) {
        if (!vfs->ram_files[i].used) continue;
        vfs_arena_cstr(vfs, vfs->ram_files[i].path_off, rpath, sizeof(rpath));
        if (vfs_child_under(dir_path, rpath, child, sizeof(child), &dummy_dir) == 0)
            return 1;
    }
    return 0;
}

static int vfs_create_dir(struct fastrpc_vfs *vfs, const char *path)
{
    if (vfs_dir_exists(vfs, path)) return 0;
    for (unsigned i = 0; i < FASTRPC_MAX_RAM_DIRS; ++i) {
        if (!vfs->ram_dirs[i].used) {
            uint32_t poff = 0u;
            if (vfs_arena_alloc_cstr(vfs, path, &poff, NULL) != 0) return VFS_ERR_ENOSPC;
            vfs->ram_dirs[i].used = 1u;
            vfs->ram_dirs[i].path_off = poff;
            return 0;
        }
    }
    return VFS_ERR_ENOSPC;
}

static void vfs_record_fail(struct fastrpc_vfs *vfs, uint32_t reason,
                            const char *path, const char *mode)
{
    vfs->fopen_fail++;
    vfs->last_missing_hash = vfs_fnv1a(path);
    /* Prefer preserving the first ENOSPC reason/path, and avoid masking real ENOENT with "null". */
    if (vfs->fail_reason >= 1u && vfs->fail_reason <= 3u && reason > 3u) return;
    if (reason == 4u && vfs_streq(path, "null") && vfs->fail_reason == 4u &&
        vfs->fail_tail[0] && !vfs_streq(vfs->fail_tail, "null"))
        return;
    vfs->fail_reason = reason;
    vfs->fail_sc = vfs->last_sc;
    size_t plen = vfs_strlen(path);
    size_t start = plen > 16u ? plen - 16u : 0u;
    size_t n = plen - start;
    if (n > 19u) n = 19u;
    vfs_zero(vfs->fail_tail, sizeof(vfs->fail_tail));
    vfs_copy(vfs->fail_tail, path + start, n);
    vfs_zero(vfs->fail_mode, sizeof(vfs->fail_mode));
    if (mode) {
        size_t ml = vfs_strlen(mode);
        if (ml > 3u) ml = 3u;
        vfs_copy(vfs->fail_mode, mode, ml);
    }
}

static int vfs_create_ram(struct fastrpc_vfs *vfs, const char *path, int trunc, uint32_t *why)
{
    int idx = vfs_find_ram(vfs, path);
    if (idx >= 0) {
        if (trunc) vfs->ram_files[idx].size = 0u;
        return idx;
    }
    for (unsigned i = 0; i < FASTRPC_MAX_RAM_FILES; ++i) {
        if (vfs->ram_files[i].used) continue;
        uint32_t poff = 0u, doff = 0u;
        uint16_t pcap = 0u;
        if (vfs_arena_alloc_cstr(vfs, path, &poff, &pcap) != 0) {
            if (why) *why = 2u;
            return -1;
        }
        if (vfs_arena_alloc(vfs, VFS_RAM_INIT_CAP, &doff) != 0) {
            vfs_arena_free(vfs, poff, pcap);
            if (why) *why = 2u;
            return -1;
        }
        vfs->ram_files[i].used = 1u;
        vfs->ram_files[i].path_off = poff;
        vfs->ram_files[i].path_cap = pcap;
        vfs->ram_files[i].arena_off = doff;
        vfs->ram_files[i].cap = VFS_RAM_INIT_CAP;
        vfs->ram_files[i].size = 0u;
        vfs->ram_count++;
        return (int)i;
    }
    if (why) *why = 1u;
    return -1;
}

static int vfs_ram_grow(struct fastrpc_vfs *vfs, struct fastrpc_ram_file *rf, uint32_t need)
{
    if (need <= rf->cap) return 0;
    uint32_t new_cap = (need + 255u) & ~255u;
    if (rf->cap * 2u > new_cap) new_cap = rf->cap * 2u;
    if (rf->arena_off + rf->cap == vfs->arena_used) {
        uint32_t extra = new_cap - rf->cap;
        if (vfs->arena_used + extra > vfs->arena_cap) return -1;
        vfs->arena_used += extra;
        rf->cap = new_cap;
        return 0;
    }
    uint32_t new_off = 0u;
    if (vfs_arena_alloc(vfs, new_cap, &new_off) != 0) return -1;
    uint32_t old_off = rf->arena_off, old_cap = rf->cap;
    for (uint32_t i = 0; i < rf->size; ++i) vfs->arena[new_off + i] = vfs->arena[old_off + i];
    rf->arena_off = new_off;
    rf->cap = new_cap;
    vfs_arena_free(vfs, old_off, old_cap);
    return 0;
}

static uint32_t vfs_backing_size(const struct fastrpc_vfs *vfs, const struct fastrpc_open_file *f)
{
    if (f->rom_idx >= 0) return fastrpc_rom_files[f->rom_idx].size;
    if (f->ram_idx >= 0) return vfs->ram_files[f->ram_idx].size;
    return 0u;
}

static uint8_t vfs_read_backing_byte(const struct fastrpc_vfs *vfs,
                                     const struct fastrpc_open_file *f, uint32_t off)
{
    if (f->rom_idx >= 0) return fastrpc_rom_files[f->rom_idx].data[off];
    if (f->ram_idx >= 0) return vfs->arena[vfs->ram_files[f->ram_idx].arena_off + off];
    return 0u;
}

static int vfs_open_stream(struct fastrpc_vfs *vfs, const char *path, const char *mode, uint32_t *out_sin)
{
    int want_write = vfs_has_c(mode, 'w') || vfs_has_c(mode, 'a') || vfs_has_c(mode, '+');
    int want_trunc = vfs_has_c(mode, 'w');
    int want_append = vfs_has_c(mode, 'a');

    int ram_idx = vfs_find_ram(vfs, path);
    int rom_idx = vfs_find_rom(path);
    uint32_t why = 1u;

    if (want_write) {
        if (rom_idx >= 0 && !want_trunc && ram_idx < 0) {
            /* Materialize editable RAM copy if opened r+/a on a ROM-backed path. */
            ram_idx = vfs_create_ram(vfs, path, 0, &why);
            if (ram_idx >= 0) {
                uint32_t copy_n = fastrpc_rom_files[rom_idx].size;
                if (copy_n <= vfs->ram_files[ram_idx].cap ||
                    vfs_ram_grow(vfs, &vfs->ram_files[ram_idx], copy_n) == 0) {
                    for (uint32_t i = 0; i < copy_n; ++i)
                        vfs->arena[vfs->ram_files[ram_idx].arena_off + i] =
                            fastrpc_rom_files[rom_idx].data[i];
                    vfs->ram_files[ram_idx].size = copy_n;
                }
            }
        } else if (want_trunc || ram_idx < 0) {
            if (!want_trunc && vfs_has_c(mode, 'r')) {
                vfs_record_fail(vfs, 4u, path, mode);
                return VFS_ERR_ENOENT;
            }
            ram_idx = vfs_create_ram(vfs, path, want_trunc, &why);
        }
        if (ram_idx < 0) {
            vfs_record_fail(vfs, why, path, mode);
            return VFS_ERR_ENOSPC;
        }
        rom_idx = -1;
    } else if (ram_idx >= 0) {
        rom_idx = -1;
    } else if (rom_idx < 0) {
        vfs_record_fail(vfs, 4u, path, mode);
        return VFS_ERR_ENOENT;
    }

    for (unsigned i = 0; i < FASTRPC_MAX_FILES; ++i) {
        if (vfs->files[i].used) continue;
        vfs->files[i].used = 1u;
        vfs->files[i].writable = (uint8_t)(want_write ? 1u : 0u);
        vfs->files[i].rom_idx = (int16_t)rom_idx;
        vfs->files[i].ram_idx = (int16_t)ram_idx;
        vfs->files[i].pos = want_append && ram_idx >= 0 ? vfs->ram_files[ram_idx].size : 0u;
        vfs->files[i].eof = 0u;
        vfs->open_active++;
        if (vfs->open_active > vfs->open_peak) vfs->open_peak = vfs->open_active;
        *out_sin = (uint32_t)(i + 1u);
        return VFS_ERR_OK;
    }
    vfs_record_fail(vfs, 3u, path, mode);
    return VFS_ERR_ENOSPC;
}

static struct fastrpc_open_file *vfs_get_file(struct fastrpc_vfs *vfs, uint32_t sin)
{
    if (sin == 0u || sin > FASTRPC_MAX_FILES) return NULL;
    struct fastrpc_open_file *f = &vfs->files[sin - 1u];
    return f->used ? f : NULL;
}

static const char *vfs_getenv_str(const struct fastrpc_vfs *vfs, const char *key)
{
    for (unsigned i = 0; i < FASTRPC_MAX_ENV; ++i) {
        if (vfs->env[i].used && vfs_streq(vfs->env[i].key, key)) return vfs->env[i].val;
    }
    return NULL;
}

static int vfs_setenv_str(struct fastrpc_vfs *vfs, const char *key, const char *val, int overwrite)
{
    int free_idx = -1;
    for (unsigned i = 0; i < FASTRPC_MAX_ENV; ++i) {
        if (vfs->env[i].used && vfs_streq(vfs->env[i].key, key)) {
            if (!overwrite) return VFS_ERR_OK;
            size_t vl = vfs_strlen(val);
            if (vl >= sizeof(vfs->env[i].val)) vl = sizeof(vfs->env[i].val) - 1u;
            vfs_copy(vfs->env[i].val, val, vl);
            vfs->env[i].val[vl] = '\0';
            return VFS_ERR_OK;
        }
        if (!vfs->env[i].used && free_idx < 0) free_idx = (int)i;
    }
    if (free_idx < 0) return VFS_ERR_ENOSPC;
    struct fastrpc_env_entry *e = &vfs->env[free_idx];
    size_t kl = vfs_strlen(key);
    size_t vl = vfs_strlen(val);
    if (kl >= sizeof(e->key) || vl >= sizeof(e->val)) return VFS_ERR_EBADPARM;
    e->used = 1u;
    vfs_copy(e->key, key, kl + 1u);
    vfs_copy(e->val, val, vl + 1u);
    return VFS_ERR_OK;
}

/* Split delim-separated search list and try "<dir>/<name>" then raw "<name>". */
static int vfs_open_with_env(struct fastrpc_vfs *vfs, const char *envname, char delim,
                             const char *name, const char *mode, uint32_t *out_sin)
{
    char norm[FASTRPC_PATH_CAP];
    const char *env_val = vfs_getenv_str(vfs, envname);
    if (env_val && name[0] != '/') {
        const char *p = env_val;
        while (*p) {
            const char *sep = p;
            while (*sep && *sep != delim) ++sep;
            size_t dlen = (size_t)(sep - p);
            size_t nlen = vfs_strlen(name);
            if (dlen > 0u && dlen + 1u + nlen < sizeof(norm)) {
                char joined[FASTRPC_PATH_CAP];
                vfs_copy(joined, p, dlen);
                joined[dlen] = '/';
                vfs_copy(joined + dlen + 1u, name, nlen + 1u);
                if (vfs_norm_path(joined, (uint32_t)(dlen + 1u + nlen), norm, sizeof(norm)) == 0 &&
                    vfs_open_stream(vfs, norm, mode, out_sin) == VFS_ERR_OK) {
                    return VFS_ERR_OK;
                }
            }
            p = (*sep == delim) ? sep + 1u : sep;
        }
    }
    if (vfs_norm_path(name, (uint32_t)vfs_strlen(name), norm, sizeof(norm)) != 0)
        return VFS_ERR_EBADPARM;
    return vfs_open_stream(vfs, norm, mode, out_sin);
}

static void vfs_write_stat(uint8_t *dst, uint64_t ino, uint32_t mode, uint64_t size)
{
    vfs_zero(dst, 96u);
    vfs_w64(dst + 0x00u, 0ull);
    vfs_w64(dst + 0x08u, 1ull);      /* st_dev */
    vfs_w64(dst + 0x10u, ino);       /* st_ino */
    vfs_w32(dst + 0x18u, mode);      /* st_mode */
    vfs_w32(dst + 0x1cu, 1u);        /* st_nlink */
    vfs_w64(dst + 0x20u, 0ull);      /* st_rdev */
    vfs_w64(dst + 0x28u, size);      /* st_size */
}

static int vfs_readdir_next(const struct fastrpc_vfs *vfs, struct fastrpc_open_dir *d,
                            uint32_t *out_ino, char *name_out, uint32_t *out_eof)
{
    const size_t rom_n = sizeof(fastrpc_rom_files) / sizeof(fastrpc_rom_files[0]);
    *out_ino = 0u;
    *out_eof = 0u;
    vfs_zero(name_out, 256u);

    if (d->dot_stage == 0u) {
        d->dot_stage = 1u;
        *out_ino = 1u;
        name_out[0] = '.';
        return VFS_ERR_OK;
    }
    if (d->dot_stage == 1u) {
        d->dot_stage = 2u;
        *out_ino = 2u;
        name_out[0] = '.';
        name_out[1] = '.';
        return VFS_ERR_OK;
    }

    char cand[FASTRPC_PATH_CAP];
    int is_dir = 0;

    while (d->rom_cursor < rom_n) {
        uint16_t idx = d->rom_cursor++;
        if (vfs_child_under(d->path, fastrpc_rom_files[idx].path, cand, sizeof(cand), &is_dir) != 0)
            continue;
        /* Deduplicate directory segments and shadowed ROM entries already seen earlier. */
        int dup = 0;
        for (uint16_t k = 0; k < idx; ++k) {
            char prev[FASTRPC_PATH_CAP];
            int pdir = 0;
            if (vfs_child_under(d->path, fastrpc_rom_files[k].path, prev, sizeof(prev), &pdir) == 0 &&
                vfs_streq(cand, prev)) {
                dup = 1;
                break;
            }
        }
        if (dup) continue;
        *out_ino = 100u + (uint32_t)idx;
        vfs_copy(name_out, cand, vfs_strlen(cand) + 1u);
        return VFS_ERR_OK;
    }

    while (d->ram_cursor < FASTRPC_MAX_RAM_FILES) {
        uint16_t idx = d->ram_cursor++;
        if (!vfs->ram_files[idx].used) continue;
        char rpath[FASTRPC_PATH_CAP];
        vfs_arena_cstr(vfs, vfs->ram_files[idx].path_off, rpath, sizeof(rpath));
        if (vfs_child_under(d->path, rpath, cand, sizeof(cand), &is_dir) != 0)
            continue;
        int dup = (vfs_find_rom(rpath) >= 0);
        if (!dup && is_dir) {
            for (size_t k = 0; k < rom_n; ++k) {
                char prev[FASTRPC_PATH_CAP];
                int pdir = 0;
                if (vfs_child_under(d->path, fastrpc_rom_files[k].path, prev, sizeof(prev), &pdir) == 0 &&
                    vfs_streq(cand, prev)) {
                    dup = 1;
                    break;
                }
            }
        }
        if (!dup) {
            for (uint16_t k = 0; k < idx; ++k) {
                char prev[FASTRPC_PATH_CAP], kpath[FASTRPC_PATH_CAP];
                int pdir = 0;
                if (!vfs->ram_files[k].used) continue;
                vfs_arena_cstr(vfs, vfs->ram_files[k].path_off, kpath, sizeof(kpath));
                if (vfs_child_under(d->path, kpath, prev, sizeof(prev), &pdir) == 0 &&
                    vfs_streq(cand, prev)) {
                    dup = 1;
                    break;
                }
            }
        }
        if (dup) continue;
        *out_ino = 1000u + (uint32_t)idx;
        vfs_copy(name_out, cand, vfs_strlen(cand) + 1u);
        return VFS_ERR_OK;
    }

    while (d->rdir_cursor < FASTRPC_MAX_RAM_DIRS) {
        uint16_t idx = d->rdir_cursor++;
        if (!vfs->ram_dirs[idx].used) continue;
        char rdpath[FASTRPC_PATH_CAP];
        vfs_arena_cstr(vfs, vfs->ram_dirs[idx].path_off, rdpath, sizeof(rdpath));
        if (vfs_child_under(d->path, rdpath, cand, sizeof(cand), &is_dir) != 0)
            continue;
        *out_ino = 2000u + (uint32_t)idx;
        vfs_copy(name_out, cand, vfs_strlen(cand) + 1u);
        return VFS_ERR_OK;
    }

    *out_eof = 1u;
    return VFS_ERR_OK;
}

void fastrpc_vfs_init(struct fastrpc_vfs *vfs, volatile uint8_t *arena, uint32_t arena_cap)
{
    vfs_zero(vfs, sizeof(*vfs));
    vfs->arena = arena;
    vfs->arena_cap = arena_cap;
    vfs->next_sin = 1u;
    vfs_create_dir(vfs, "/mnt/vendor/persist/sensors");
    vfs_create_dir(vfs, "/mnt/vendor/persist/sensors/registry");
    vfs_create_dir(vfs, "/mnt/vendor/persist/sensors/registry/registry");
    vfs_setenv_str(vfs, "ADSP_LIBRARY_PATH", "/vendor/etc/sensors/config;/vendor/dsp/adsp", 1);
    vfs_setenv_str(vfs, "ADSP_AVS_CFG_PATH", "/vendor/etc/sensors/config", 1);
}

int fastrpc_listener_unpack(const uint8_t *buf, uint32_t len, uint32_t sc,
                            struct fastrpc_arg *in, unsigned *n_in,
                            uint32_t *out_lens, unsigned *n_out)
{
    unsigned nin = (sc >> 16) & 0xffu;
    unsigned nout = (sc >> 8) & 0xffu;
    if (nin > FASTRPC_MAX_ARGS || nout > FASTRPC_MAX_ARGS) return -1;
    if (((sc & 0xffu) != 0u) || ((sc >> 4) & 0xfu) != 0u) return -1;

    uint32_t pos = 0u;
    for (unsigned i = 0; i < nin; ++i) {
        if (pos + 4u > len) return -1;
        uint32_t l = vfs_r32(buf + pos);
        pos += 4u;
        in[i].pv = NULL;
        in[i].len = l;
        if (l > 0u) {
            pos = (pos + 7u) & ~7u;
            if (pos + l > len) return -1;
            in[i].in_pv = buf + pos;
            pos += l;
        } else {
            in[i].in_pv = NULL;
        }
    }
    for (unsigned j = 0; j < nout; ++j) {
        if (pos + 4u > len) return -1;
        out_lens[j] = vfs_r32(buf + pos);
        pos += 4u;
    }
    *n_in = nin;
    *n_out = nout;
    return 0;
}

int fastrpc_listener_prepare_out(uint8_t *outbuf, uint32_t cap,
                                 const uint32_t *out_lens, unsigned n_out,
                                 struct fastrpc_arg *out, uint32_t *outlen_used)
{
    uint32_t pos = 0u;
    for (unsigned j = 0; j < n_out; ++j) {
        if (pos + 4u > cap) return -1;
        uint32_t l = out_lens[j];
        vfs_w32(outbuf + pos, l);
        pos += 4u;
        out[j].in_pv = NULL;
        out[j].len = l;
        if (l > 0u) {
            uint32_t aligned = (pos + 7u) & ~7u;
            for (uint32_t z = pos; z < aligned && z < cap; ++z) outbuf[z] = 0u;
            pos = aligned;
            if (pos + l > cap) return -1;
            out[j].pv = outbuf + pos;
            vfs_zero(out[j].pv, l);
            pos += l;
        } else {
            out[j].pv = NULL;
        }
    }
    *outlen_used = pos;
    return 0;
}

static int handle_remotectl(struct fastrpc_vfs *vfs, uint32_t sc,
                            const struct fastrpc_arg *in, unsigned n_in,
                            struct fastrpc_arg *out, unsigned n_out)
{
    uint32_t method = (sc >> 24) & 0x1fu;
    if (method == 0u) {
        if (n_in < 2u || n_out < 2u || in[0].len < 8u || out[0].len < 8u) return VFS_ERR_EBADPARM;
        char name[FASTRPC_PATH_CAP];
        if (vfs_read_cstr(&in[1], name, sizeof(name)) != 0) return VFS_ERR_EBADPARM;
        vfs->open_calls++;
        uint32_t h = 0u;
        int dlerr = 0;
        if (vfs_streq(name, "apps_std")) h = FASTRPC_HANDLE_APPS_STD;
        else if (vfs_streq(name, "apps_mem")) h = FASTRPC_HANDLE_APPS_MEM;
        else if (vfs_streq(name, "adspmsgd_apps")) h = FASTRPC_HANDLE_ADSPMSGD;
        else {
            dlerr = VFS_ERR_ENOENT;
            vfs->last_missing_hash = vfs_fnv1a(name);
            if (out[1].len >= 10u) vfs_copy(out[1].pv, "not found", 10u);
        }
        vfs_w32(out[0].pv, h);
        vfs_w32(out[0].pv + 4u, (uint32_t)dlerr);
        return VFS_ERR_OK;
    }
    if (method == 1u) {
        if (n_out >= 1u && out[0].len >= 4u) vfs_w32(out[0].pv, 0u);
        return VFS_ERR_OK;
    }
    return VFS_ERR_EUNSUPP;
}

static int handle_apps_std_ext(struct fastrpc_vfs *vfs, uint32_t method,
                               const struct fastrpc_arg *in, unsigned n_in,
                               struct fastrpc_arg *out, unsigned n_out)
{
    uint32_t ext = vfs_r32(in[0].in_pv);
    (void)method;
    if (ext == 31u) { /* stat */
        if (n_in < 2u || n_out < 1u || in[0].len < 8u || out[0].len < 96u) return VFS_ERR_EBADPARM;
        char path[FASTRPC_PATH_CAP];
        if (vfs_read_norm_path(&in[1], path, sizeof(path)) != 0) return VFS_ERR_EBADPARM;
        int ram_idx = vfs_find_ram(vfs, path);
        int rom_idx = vfs_find_rom(path);
        if (ram_idx >= 0) {
            vfs_write_stat(out[0].pv, 1000u + (uint64_t)ram_idx, 0100644u, vfs->ram_files[ram_idx].size);
            return VFS_ERR_OK;
        }
        if (rom_idx >= 0) {
            vfs_write_stat(out[0].pv, 100u + (uint64_t)rom_idx, 0100444u, fastrpc_rom_files[rom_idx].size);
            return VFS_ERR_OK;
        }
        if (vfs_dir_exists(vfs, path)) {
            vfs_write_stat(out[0].pv, 50u, 0040755u, 0ull);
            return VFS_ERR_OK;
        }
        return VFS_ERR_ENOENT;
    }
    if (ext == 32u) { /* ftrunc */
        if (n_in < 1u || in[0].len < 12u) return VFS_ERR_EBADPARM;
        uint32_t sin = vfs_r32(in[0].in_pv + 4u);
        uint32_t new_len = vfs_r32(in[0].in_pv + 8u);
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        if (!f || !f->writable || f->ram_idx < 0) return VFS_ERR_EACCES;
        struct fastrpc_ram_file *rf = &vfs->ram_files[f->ram_idx];
        if (new_len > rf->cap && vfs_ram_grow(vfs, rf, new_len) != 0) return VFS_ERR_ENOSPC;
        rf->size = new_len;
        if (f->pos > new_len) f->pos = new_len;
        return VFS_ERR_OK;
    }
    if (ext == 33u) { /* frename */
        if (n_in < 3u || in[0].len < 12u) return VFS_ERR_EBADPARM;
        char oldp[FASTRPC_PATH_CAP], newp[FASTRPC_PATH_CAP];
        if (vfs_read_norm_path(&in[1], oldp, sizeof(oldp)) != 0 ||
            vfs_read_norm_path(&in[2], newp, sizeof(newp)) != 0)
            return VFS_ERR_EBADPARM;
        vfs->rename_calls++;
        int oidx = vfs_find_ram(vfs, oldp);
        if (oidx < 0) return VFS_ERR_ENOENT;
        int nidx = vfs_find_ram(vfs, newp);
        if (nidx >= 0 && nidx != oidx) vfs_free_ram_slot(vfs, nidx);
        size_t nlen = vfs_strlen(newp);
        if (nlen + 1u <= vfs->ram_files[oidx].path_cap) {
            uint32_t poff = vfs->ram_files[oidx].path_off;
            for (size_t i = 0; i <= nlen; ++i) vfs->arena[poff + i] = (uint8_t)newp[i];
        } else {
            uint32_t old_poff = vfs->ram_files[oidx].path_off;
            uint16_t old_pcap = vfs->ram_files[oidx].path_cap;
            uint32_t poff = 0u;
            uint16_t pcap = 0u;
            if (vfs_arena_alloc_cstr(vfs, newp, &poff, &pcap) != 0) return VFS_ERR_ENOSPC;
            vfs->ram_files[oidx].path_off = poff;
            vfs->ram_files[oidx].path_cap = pcap;
            vfs_arena_free(vfs, old_poff, old_pcap);
        }
        return VFS_ERR_OK;
    }
    if (ext == 34u) { /* fopen_fd */
        if (n_in < 3u || n_out < 1u || in[0].len < 12u || out[0].len < 8u) return VFS_ERR_EBADPARM;
        char path[FASTRPC_PATH_CAP], mode[16];
        if (vfs_read_norm_path(&in[1], path, sizeof(path)) != 0 ||
            vfs_read_cstr(&in[2], mode, sizeof(mode)) != 0)
            return VFS_ERR_EBADPARM;
        vfs->fopen_calls++;
        uint32_t sin = 0u;
        int rc = vfs_open_stream(vfs, path, mode, &sin);
        if (rc != VFS_ERR_OK) return rc;
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        vfs_w32(out[0].pv, sin);
        vfs_w32(out[0].pv + 4u, f ? vfs_backing_size(vfs, f) : 0u);
        return VFS_ERR_OK;
    }
    if (ext == 35u) { /* fclose_fd */
        if (n_in < 1u || in[0].len < 8u) return VFS_ERR_EBADPARM;
        struct fastrpc_open_file *f = vfs_get_file(vfs, vfs_r32(in[0].in_pv + 4u));
        if (!f) return VFS_ERR_EBADF;
        f->used = 0u;
        if (vfs->open_active > 0u) vfs->open_active--;
        return VFS_ERR_OK;
    }
    if (ext == 36u) { /* fopen_with_env_and_len */
        if (n_in < 5u || n_out < 1u || in[0].len < 20u || out[0].len < 8u) return VFS_ERR_EBADPARM;
        char envn[40], delim[8], name[FASTRPC_PATH_CAP], mode[16];
        if (vfs_read_cstr(&in[1], envn, sizeof(envn)) != 0 ||
            vfs_read_cstr(&in[2], delim, sizeof(delim)) != 0 ||
            vfs_read_cstr(&in[3], name, sizeof(name)) != 0 ||
            vfs_read_cstr(&in[4], mode, sizeof(mode)) != 0)
            return VFS_ERR_EBADPARM;
        vfs->fopen_calls++;
        uint32_t sin = 0u;
        int rc = vfs_open_with_env(vfs, envn, delim[0] ? delim[0] : ';', name, mode, &sin);
        if (rc != VFS_ERR_OK) return rc;
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        vfs_w32(out[0].pv, sin);
        vfs_w32(out[0].pv + 4u, f ? vfs_backing_size(vfs, f) : 0u);
        return VFS_ERR_OK;
    }
    vfs->unhandled_calls++;
    return VFS_ERR_EUNSUPP;
}

static int handle_apps_std_rw_seek(struct fastrpc_vfs *vfs, uint32_t method,
                                   const struct fastrpc_arg *in, unsigned n_in,
                                   struct fastrpc_arg *out, unsigned n_out)
{
    if (method == 4u) { /* fread */
        if (n_in < 1u || n_out < 2u || in[0].len < 8u || out[0].len < 8u) return VFS_ERR_EBADPARM;
        uint32_t sin = vfs_r32(in[0].in_pv);
        uint32_t req = vfs_r32(in[0].in_pv + 4u);
        if (req > out[1].len) return VFS_ERR_EBADPARM;
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        if (!f) return VFS_ERR_EBADF;
        vfs->fread_calls++;
        uint32_t total = vfs_backing_size(vfs, f);
        uint32_t avail = f->pos < total ? total - f->pos : 0u;
        uint32_t n = req < avail ? req : avail;
        for (uint32_t i = 0; i < n; ++i) out[1].pv[i] = vfs_read_backing_byte(vfs, f, f->pos + i);
        f->pos += n;
        if (n < req) f->eof = 1u;
        vfs_w32(out[0].pv, n);
        vfs_w32(out[0].pv + 4u, (uint32_t)f->eof);
        return VFS_ERR_OK;
    }
    if (method == 5u) { /* fwrite */
        if (n_in < 2u || n_out < 1u || in[0].len < 8u || out[0].len < 8u) return VFS_ERR_EBADPARM;
        uint32_t sin = vfs_r32(in[0].in_pv);
        uint32_t req = vfs_r32(in[0].in_pv + 4u);
        if (req > in[1].len) return VFS_ERR_EBADPARM;
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        if (!f || !f->writable || f->ram_idx < 0) return VFS_ERR_EACCES;
        vfs->fwrite_calls++;
        struct fastrpc_ram_file *rf = &vfs->ram_files[f->ram_idx];
        if (f->pos + req > rf->cap && vfs_ram_grow(vfs, rf, f->pos + req) != 0)
            return VFS_ERR_ENOSPC;
        for (uint32_t i = 0; i < req; ++i) vfs->arena[rf->arena_off + f->pos + i] = in[1].in_pv[i];
        f->pos += req;
        if (f->pos > rf->size) rf->size = f->pos;
        vfs_w32(out[0].pv, req);
        vfs_w32(out[0].pv + 4u, 0u);
        return VFS_ERR_OK;
    }
    if (method == 8u || method == 10u || method == 12u || method == 13u || method == 25u) {
        if (n_in < 1u || n_out < 1u || in[0].len < 4u) return VFS_ERR_EBADPARM;
        uint32_t sin = vfs_r32(in[0].in_pv);
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        if (!f) return VFS_ERR_EBADF;
        if (method == 10u) {
            if (out[0].len < 8u) return VFS_ERR_EBADPARM;
            vfs_w64(out[0].pv, (uint64_t)vfs_backing_size(vfs, f));
        } else {
            if (out[0].len < 4u) return VFS_ERR_EBADPARM;
            uint32_t v = (method == 8u) ? f->pos : (method == 12u) ? (uint32_t)f->eof
                       : (method == 25u) ? sin : 0u;
            vfs_w32(out[0].pv, v);
        }
        return VFS_ERR_OK;
    }
    if (method == 9u) { /* fseek */
        if (n_in < 1u || in[0].len < 12u) return VFS_ERR_EBADPARM;
        uint32_t sin = vfs_r32(in[0].in_pv);
        int32_t off = (int32_t)vfs_r32(in[0].in_pv + 4u);
        uint32_t whence = vfs_r32(in[0].in_pv + 8u);
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        if (!f) return VFS_ERR_EBADF;
        int64_t base = (whence == 0u) ? 0 : (whence == 1u) ? (int64_t)f->pos
                     : (whence == 2u) ? (int64_t)vfs_backing_size(vfs, f) : -1;
        if (base < 0 || base + (int64_t)off < 0) return VFS_ERR_EBADPARM;
        f->pos = (uint32_t)(base + (int64_t)off);
        f->eof = 0u;
        return VFS_ERR_OK;
    }
    if (method == 20u) { /* fgets */
        if (n_in < 1u || n_out < 2u || in[0].len < 8u || out[0].len < 4u || out[1].len == 0u)
            return VFS_ERR_EBADPARM;
        uint32_t sin = vfs_r32(in[0].in_pv);
        uint32_t req = vfs_r32(in[0].in_pv + 4u);
        if (req > out[1].len || req == 0u) return VFS_ERR_EBADPARM;
        struct fastrpc_open_file *f = vfs_get_file(vfs, sin);
        if (!f) return VFS_ERR_EBADF;
        uint32_t total = vfs_backing_size(vfs, f);
        uint32_t i = 0u;
        while (i + 1u < req && f->pos < total) {
            uint8_t c = vfs_read_backing_byte(vfs, f, f->pos++);
            out[1].pv[i++] = c;
            if (c == '\n') break;
        }
        out[1].pv[i] = 0u;
        if (i == 0u && f->pos >= total) f->eof = 1u;
        vfs_w32(out[0].pv, (uint32_t)f->eof);
        return VFS_ERR_OK;
    }
    vfs->unhandled_calls++;
    return VFS_ERR_EUNSUPP;
}

static int handle_apps_std(struct fastrpc_vfs *vfs, uint32_t sc,
                           const struct fastrpc_arg *in, unsigned n_in,
                           struct fastrpc_arg *out, unsigned n_out)
{
    uint32_t method = (sc >> 24) & 0x1fu;
    if (method == 31u) {
        if (n_in < 1u || in[0].len < 4u) return VFS_ERR_EBADPARM;
        return handle_apps_std_ext(vfs, method, in, n_in, out, n_out);
    }
    if (method == 0u) { /* fopen */
        if (n_in < 3u || n_out < 1u || in[0].len < 8u || out[0].len < 4u) return VFS_ERR_EBADPARM;
        char path[FASTRPC_PATH_CAP], mode[16];
        if (vfs_read_norm_path(&in[1], path, sizeof(path)) != 0 ||
            vfs_read_cstr(&in[2], mode, sizeof(mode)) != 0)
            return VFS_ERR_EBADPARM;
        vfs->fopen_calls++;
        uint32_t sin = 0u;
        int rc = vfs_open_stream(vfs, path, mode, &sin);
        if (rc != VFS_ERR_OK) return rc;
        vfs_w32(out[0].pv, sin);
        return VFS_ERR_OK;
    }
    if (method == 19u) { /* fopen_with_env */
        if (n_in < 5u || n_out < 1u || in[0].len < 16u || out[0].len < 4u) return VFS_ERR_EBADPARM;
        char envn[40], delim[8], name[FASTRPC_PATH_CAP], mode[16];
        if (vfs_read_cstr(&in[1], envn, sizeof(envn)) != 0 ||
            vfs_read_cstr(&in[2], delim, sizeof(delim)) != 0 ||
            vfs_read_cstr(&in[3], name, sizeof(name)) != 0 ||
            vfs_read_cstr(&in[4], mode, sizeof(mode)) != 0)
            return VFS_ERR_EBADPARM;
        vfs->fopen_calls++;
        uint32_t sin = 0u;
        int rc = vfs_open_with_env(vfs, envn, delim[0] ? delim[0] : ';', name, mode, &sin);
        if (rc != VFS_ERR_OK) return rc;
        vfs_w32(out[0].pv, sin);
        return VFS_ERR_OK;
    }
    if (method == 2u || method == 3u || method == 11u || method == 14u || method == 23u) {
        if (n_in < 1u || in[0].len < 4u) return VFS_ERR_EBADPARM;
        struct fastrpc_open_file *f = vfs_get_file(vfs, vfs_r32(in[0].in_pv));
        if (!f) return VFS_ERR_EBADF;
        if (method == 3u) {
            f->used = 0u;
            if (vfs->open_active > 0u) vfs->open_active--;
        }
        else if (method == 11u) { f->pos = 0u; f->eof = 0u; }
        else if (method == 14u) f->eof = 0u;
        return VFS_ERR_OK;
    }
    if (method == 4u || method == 5u || method == 8u || method == 9u ||
        method == 10u || method == 12u || method == 13u || method == 20u || method == 25u)
        return handle_apps_std_rw_seek(vfs, method, in, n_in, out, n_out);

    if (method == 16u) { /* getenv */
        if (n_in < 2u || n_out < 2u || in[0].len < 8u || out[0].len < 4u) return VFS_ERR_EBADPARM;
        char key[40];
        if (vfs_read_cstr(&in[1], key, sizeof(key)) != 0) return VFS_ERR_EBADPARM;
        const char *val = vfs_getenv_str(vfs, key);
        if (!val) return VFS_ERR_ENOENT;
        uint32_t need = (uint32_t)(vfs_strlen(val) + 1u);
        vfs_w32(out[0].pv, need);
        if (out[1].len > 0u) {
            uint32_t cp = need < out[1].len ? need : out[1].len - 1u;
            vfs_copy(out[1].pv, val, cp);
            out[1].pv[cp] = 0u;
        }
        return VFS_ERR_OK;
    }
    if (method == 17u) { /* setenv */
        if (n_in < 3u || in[0].len < 12u) return VFS_ERR_EBADPARM;
        char key[40], val[96];
        if (vfs_read_cstr(&in[1], key, sizeof(key)) != 0 ||
            vfs_read_cstr(&in[2], val, sizeof(val)) != 0)
            return VFS_ERR_EBADPARM;
        return vfs_setenv_str(vfs, key, val, (int)vfs_r32(in[0].in_pv + 8u));
    }
    if (method == 22u) { /* fileExists */
        if (n_in < 2u || n_out < 1u || in[0].len < 4u || out[0].len < 1u) return VFS_ERR_EBADPARM;
        char path[FASTRPC_PATH_CAP];
        if (vfs_read_norm_path(&in[1], path, sizeof(path)) != 0) return VFS_ERR_EBADPARM;
        out[0].pv[0] = (uint8_t)((vfs_find_ram(vfs, path) >= 0 || vfs_find_rom(path) >= 0 ||
                                  vfs_dir_exists(vfs, path)) ? 1u : 0u);
        return VFS_ERR_OK;
    }
    if (method == 24u) { /* remove */
        if (n_in < 2u || in[0].len < 4u) return VFS_ERR_EBADPARM;
        char path[FASTRPC_PATH_CAP];
        if (vfs_read_norm_path(&in[1], path, sizeof(path)) != 0) return VFS_ERR_EBADPARM;
        vfs->remove_calls++;
        int idx = vfs_find_ram(vfs, path);
        if (idx < 0) return VFS_ERR_ENOENT;
        vfs_free_ram_slot(vfs, idx);
        return VFS_ERR_OK;
    }
    if (method == 26u) { /* opendir */
        if (n_in < 2u || n_out < 1u || in[0].len < 4u || out[0].len < 8u) return VFS_ERR_EBADPARM;
        char path[FASTRPC_PATH_CAP];
        if (vfs_read_norm_path(&in[1], path, sizeof(path)) != 0) return VFS_ERR_EBADPARM;
        vfs->opendir_calls++;
        if (!vfs_dir_exists(vfs, path)) {
            vfs->last_missing_hash = vfs_fnv1a(path);
            return VFS_ERR_ENOENT;
        }
        for (unsigned i = 0; i < FASTRPC_MAX_DIRS; ++i) {
            if (vfs->dirs[i].used) continue;
            vfs_zero(&vfs->dirs[i], sizeof(vfs->dirs[i]));
            vfs->dirs[i].used = 1u;
            vfs_copy(vfs->dirs[i].path, path, vfs_strlen(path) + 1u);
            vfs_w64(out[0].pv, (uint64_t)(i + 1u));
            return VFS_ERR_OK;
        }
        return VFS_ERR_ENOSPC;
    }
    if (method == 27u) { /* closedir */
        if (n_in < 1u || in[0].len < 8u) return VFS_ERR_EBADPARM;
        uint64_t h = vfs_r64(in[0].in_pv);
        if (h == 0u || h > FASTRPC_MAX_DIRS || !vfs->dirs[h - 1u].used) return VFS_ERR_EBADF;
        vfs->dirs[h - 1u].used = 0u;
        return VFS_ERR_OK;
    }
    if (method == 28u) { /* readdir */
        if (n_in < 1u || n_out < 1u || in[0].len < 8u || out[0].len < 264u) return VFS_ERR_EBADPARM;
        uint64_t h = vfs_r64(in[0].in_pv);
        if (h == 0u || h > FASTRPC_MAX_DIRS || !vfs->dirs[h - 1u].used) return VFS_ERR_EBADF;
        vfs->readdir_calls++;
        uint32_t ino = 0u, eof = 0u;
        char name[256];
        int rc = vfs_readdir_next(vfs, &vfs->dirs[h - 1u], &ino, name, &eof);
        if (rc != VFS_ERR_OK) return rc;
        vfs_w32(out[0].pv, ino);
        vfs_copy(out[0].pv + 4u, name, 256u);
        vfs_w32(out[0].pv + 260u, eof);
        return VFS_ERR_OK;
    }
    if (method == 29u) { /* mkdir */
        if (n_in < 2u || in[0].len < 8u) return VFS_ERR_EBADPARM;
        char path[FASTRPC_PATH_CAP];
        if (vfs_read_norm_path(&in[1], path, sizeof(path)) != 0) return VFS_ERR_EBADPARM;
        vfs->mkdir_calls++;
        return vfs_create_dir(vfs, path);
    }
    if (method == 21u) { /* get_search_paths_with_env: empty list, out buffers already zeroed */
        return VFS_ERR_OK;
    }
    if (method == 30u) return VFS_ERR_OK; /* rmdir */
    vfs->unhandled_calls++;
    return VFS_ERR_EUNSUPP;
}

int fastrpc_vfs_handle(struct fastrpc_vfs *vfs, uint32_t handle, uint32_t sc,
                       const uint8_t *inbuf, uint32_t inlen,
                       uint8_t *outbuf, uint32_t outcap, uint32_t *outlen_used)
{
    struct fastrpc_arg in[FASTRPC_MAX_ARGS];
    struct fastrpc_arg out[FASTRPC_MAX_ARGS];
    uint32_t out_lens[FASTRPC_MAX_ARGS];
    unsigned n_in = 0u, n_out = 0u;

    vfs->rev_calls++;
    vfs->last_handle = handle;
    vfs->last_sc = sc;
    *outlen_used = 0u;

    if (fastrpc_listener_unpack(inbuf, inlen, sc, in, &n_in, out_lens, &n_out) != 0) {
        vfs->last_ret = (uint32_t)VFS_ERR_EBADPARM;
        return VFS_ERR_EBADPARM;
    }
    if (fastrpc_listener_prepare_out(outbuf, outcap, out_lens, n_out, out, outlen_used) != 0) {
        *outlen_used = 0u;
        vfs->last_ret = (uint32_t)VFS_ERR_EBADPARM;
        return VFS_ERR_EBADPARM;
    }

    int rc = VFS_ERR_EUNSUPP;
    if (handle == FASTRPC_HANDLE_REMOTECTL) {
        rc = handle_remotectl(vfs, sc, in, n_in, out, n_out);
    } else if (handle == FASTRPC_HANDLE_APPS_STD) {
        rc = handle_apps_std(vfs, sc, in, n_in, out, n_out);
    } else if (handle == FASTRPC_HANDLE_ADSPMSGD || handle == FASTRPC_HANDLE_APPS_MEM) {
        rc = VFS_ERR_OK;
    } else {
        vfs->unhandled_calls++;
    }
    vfs->last_ret = (uint32_t)rc;
    return rc;
}
