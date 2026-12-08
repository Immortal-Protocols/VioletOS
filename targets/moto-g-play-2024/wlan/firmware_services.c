#include <stddef.h>
#include <stdint.h>
#include "memory.h"

#define RMTFS_BASE 0xc5c01000ul
#define RMTFS_MAX  0x200000u


#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
extern __attribute__((visibility("hidden"))) const uint8_t rfs_fsg_blob[], rfs_fsg_blob_end[];
#elif defined(FG_HOST_TEST)
static const uint8_t rfs_fsg_blob[16] = {1, 2, 3, 4};
#define rfs_fsg_blob_end (rfs_fsg_blob + sizeof(rfs_fsg_blob))
#endif

typedef void (*Logger)(const char *, unsigned long);

__attribute__((visibility("hidden"))) unsigned memshare_enabled;
unsigned rfs_enabled;
static unsigned handles_seen;
static unsigned rmtfs_handles_ever;
static unsigned rmtfs_last_id;
static unsigned rmtfs_ops_cnt;
static unsigned rmtfs_err_cnt;
#ifdef FOGONA_RADIO
#define fs1 ((uint8_t *)(uintptr_t)FG_WLAN_EFS)
#define fs2 (fs1 + FG_WLAN_FS_BYTES)
#define fsc (fs2 + FG_WLAN_FS_BYTES)
#define rfs_fsg_blob fg_wlan_blob(FG_WLAN_FSG)
#define rfs_fsg_blob_end (rfs_fsg_blob + fg_wlan_blob_size(FG_WLAN_FSG))
#define wlan_dsp_blob fg_wlan_blob(FG_WLAN_DSP)
#define wlan_dsp_blob_end (wlan_dsp_blob + fg_wlan_blob_size(FG_WLAN_DSP))
#else
static uint8_t fs1[FG_WLAN_FS_BYTES], fs2[FG_WLAN_FS_BYTES], fsc[FG_WLAN_FSC_BYTES];
#endif
static unsigned rfs_sizes[] = {FG_WLAN_FS_BYTES, FG_WLAN_FS_BYTES, FG_WLAN_FSC_BYTES, 0x4000000u};

#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
#include "efs-stock-ufs.inc"
#endif

static uint32_t read_le(const uint8_t *data, unsigned n)
{
    uint32_t value = 0;
    for (unsigned i = 0; i < n; i++) value |= (uint32_t)data[i] << (8 * i);
    return value;
}

static void write_le(uint8_t *data, uint64_t value, unsigned n)
{
    for (unsigned i = 0; i < n; i++) data[i] = (uint8_t)(value >> (8 * i));
}

unsigned fg_tftp_seed_ro_handoff(const struct FgRfsPreseedHandoff *rh,
                                 const uint8_t *preseed_base, unsigned preseed_bytes);

#ifdef FOGONA_RADIO
void fg_firmware_servers(const struct FgWlanHandoff *handoff)
{
    for (unsigned i = 0; i < 3; ++i) rfs_sizes[i] = handoff->efs_bytes[i];
    rfs_enabled = 1;
    memshare_enabled = 1;
#ifndef FG_HOST_TEST
    const struct FgRfsPreseedHandoff *rh =
        (const struct FgRfsPreseedHandoff *)((uintptr_t)handoff + FG_RFS_PRESEED_HANDOFF_OFFSET);
    fg_tftp_seed_ro_handoff(rh, (const uint8_t *)(uintptr_t)FG_WLAN_RFS_PRESEED_PA,
                             FG_WLAN_RFS_PRESEED_BYTES);
#else
    (void)handoff;
    fg_tftp_seed_ro_handoff(0, 0, 0);
#endif
}
#elif !defined(FG_HOST_TEST)
int rfs_prepare(Logger log_value)
{
    static int attempted, valid;
    if (attempted) return valid;
    attempted = 1;
    log_value("modem: RMTFS factory retail EFS image bytes ", rfs_fsg_blob_end - rfs_fsg_blob);
    valid = snapshot_modem_efs(log_value);
    return valid;
}
#endif

struct Tlv { const uint8_t *bytes; unsigned len; };

static unsigned file_id(const uint8_t *s, unsigned n)
{
    const char names[][16] = {"/boot/modem_fs1", "/boot/modem_fs2", "/boot/modem_fsc", "/boot/modem_fsg"};
    if (n == 16 && s[15] == 0) n--;
    if (n != 15) return 0;
    for (unsigned file = 0; file < 4; file++) {
        unsigned i = 0;
        for (; i < 15; i++) if (s[i] != (uint8_t)names[file][i]) break;
        if (i == 15) return file + 1;
    }
    return 0;
}

static int iovec(unsigned id, struct Tlv direction, struct Tlv vectors, Logger log_value)
{
    if (direction.len != 1 || !vectors.len || direction.bytes[0] > 1) return 0;
    unsigned entries = vectors.bytes[0];
    if (vectors.len != 1 + entries * 12) return 0;
    unsigned write = direction.bytes[0];
    volatile uint8_t *file = id == 1 ? fs1 : id == 2 ? fs2 : id == 3 ? fsc : 0;
    if (write && id == 4) return 0;
    for (unsigned k = 0; k < entries; ++k) {
        const uint8_t *entry = vectors.bytes + 1 + 12 * k;
        uint64_t start = (uint64_t)read_le(entry, 4) << 9;
        uint64_t bytes = (uint64_t)read_le(entry + 8, 4) << 9;
        unsigned phys = read_le(entry + 4, 4);
        unsigned size = rfs_sizes[id - 1];
        log_value("modem: RMTFS sector/direction ", ((unsigned long)write << 32) | (start >> 9));
        log_value("modem: RMTFS destination ", phys);
        log_value("modem: RMTFS transfer bytes ", bytes);
        if (start > size || bytes > size - start
            || phys < RMTFS_BASE || phys > RMTFS_BASE + RMTFS_MAX
            || bytes > RMTFS_BASE + RMTFS_MAX - phys)
            return 0;
    }
#if defined(__aarch64__) && !defined(FG_HOST_TEST)
    __asm__ volatile("dsb sy" ::: "memory");
#else
    __atomic_thread_fence(__ATOMIC_SEQ_CST);
#endif
    for (unsigned k = 0; k < entries; ++k) {
        const uint8_t *entry = vectors.bytes + 1 + 12 * k;
        unsigned start = read_le(entry, 4) << 9;
        unsigned bytes = read_le(entry + 8, 4) << 9;
        volatile uint8_t *ram = (volatile uint8_t *)(uintptr_t)read_le(entry + 4, 4);
        if (write) for (unsigned j = 0; j < bytes; j++) file[start+j] = ram[j];
        else if (id != 4) for (unsigned j = 0; j < bytes; j++) ram[j] = file[start+j];
        else {
            unsigned size = rfs_fsg_blob_end - rfs_fsg_blob;
            for (unsigned j = 0; j < bytes; ++j)
                ram[j] = start+j < size ? rfs_fsg_blob[start+j] : 0;
        }
    }
#if defined(__aarch64__) && !defined(FG_HOST_TEST)
    __asm__ volatile("dsb sy" ::: "memory");
#else
    __atomic_thread_fence(__ATOMIC_SEQ_CST);
#endif
    return 1;
}

unsigned rfs_handle(const uint8_t *request, unsigned bytes, uint8_t response[32], Logger log_value)
{
    if (bytes < 7 || request[0] != 0 || read_le(request+5, 2) != bytes-7) return 0;
    unsigned op = read_le(request+3, 2);
    log_value("modem: RMTFS request ", op);
    struct Tlv params[5] = {{0}};
    unsigned error = 0, width = 0;
    uint64_t value = 0;

    for (unsigned at = 7; at < bytes;) {
        if (bytes - at < 3) {error = 2; break;}
        unsigned tag = request[at], len = read_le(request+at+1, 2);
        at += 3;
        if (len > bytes - at) {error = 2; break;}
        if (tag < 5) {
            if (params[tag].bytes) {error = 2; break;}
            params[tag] = (struct Tlv){request+at, len};
        }
        at += len;
    }
    if (!error) {
        if (op == 1) {
            unsigned id = file_id(params[1].bytes, params[1].len);
            if (!id) error = 1;
            else {
                handles_seen |= 1u << id;
                rmtfs_handles_ever |= 1u << id;
                rmtfs_last_id = id;
                value = id;
                width = 4;
                log_value("modem: RMTFS opened file ", id);
            }
        } else {
            unsigned id = params[1].len == 4 ? read_le(params[1].bytes, 4) : 0;
            if (id == 0 || id > 4 || !(handles_seen & (1u << id))) error = 1;
            else {
                rmtfs_last_id = id;
                if (op == 2) handles_seen &= ~(1u << id);
                else if (op == 3) {
                    ++rmtfs_ops_cnt;
                    error = iovec(id, params[2], params[3], log_value) ? 0 : 1;
                } else if (op == 4) {
                    if (params[2].len != 4 || read_le(params[2].bytes, 4) > RMTFS_MAX) error = 1;
                    else { value = RMTFS_BASE; width = 8; }
                } else if (op == 5) width = 1;
                else error = 2;
            }
        }
    }
    if (error) ++rmtfs_err_cnt;
    log_value("modem: RMTFS op/result ", (op << 16) | error);
    unsigned data_size = 7 + (width ? 3 + width : 0);
    response[0] = 2;
    for (unsigned i=1;i<5;i++) response[i] = request[i];
    write_le(response+5, data_size, 2);
    response[7] = 2;
    write_le(response+8, 4, 2);
    write_le(response+10, error ? 1 : 0, 2);
    write_le(response+12, error, 2);
    if (width) {
        response[14] = 0x10;
        write_le(response+15, width, 2);
        write_le(response+17, value, width);
    }
    return 7 + data_size;
}

/* Temporary stock-protocol MEMSHARE test. Only the radio firmware client is
 * backed by a reserved 5 MiB modem-only RAM region. Non-1 client requests are
 * logged and rejected safely. */
#define MEMSHARE_CLIENT 1u
#define MEMSHARE_BASE 0xc6000000ul
#define MEMSHARE_SIZE 0x500000u

static unsigned memshare_non1_count;
static unsigned memshare_alloc_ok;
static unsigned memshare_query_cnt;
static unsigned memshare_last_client;
static unsigned memshare_last_proc;
static uint32_t memshare_last_bytes;

unsigned fg_rmtfs_diag(void)
{
    unsigned ever = (rmtfs_handles_ever >> 1) & 0x0fu;
    unsigned open = (handles_seen >> 1) & 0x0fu;
    unsigned ops = rmtfs_ops_cnt > 0xffu ? 0xffu : rmtfs_ops_cnt;
    unsigned errs = rmtfs_err_cnt > 0xffu ? 0xffu : rmtfs_err_cnt;
    return ever | (open << 4) | ((rmtfs_last_id & 0xffu) << 8) | (ops << 16) | (errs << 24);
}

unsigned fg_memshare_non1_count(void)
{
    return memshare_non1_count;
}

unsigned fg_memshare_diag(uint32_t *last_bytes)
{
    if (last_bytes) *last_bytes = memshare_last_bytes;
    unsigned ok = memshare_alloc_ok > 0xffu ? 0xffu : memshare_alloc_ok;
    unsigned q = memshare_query_cnt > 0xffu ? 0xffu : memshare_query_cnt;
    return ok | ((memshare_last_client & 0xffu) << 8) |
           ((memshare_last_proc & 0xffu) << 16) | (q << 24);
}

unsigned memshare_handle(const uint8_t *req, unsigned bytes, uint8_t *response, Logger log_value)
{
    if (bytes < 7 || req[0] || read_le(req + 5, 2) != bytes - 7) return 0;
    const unsigned opcode = read_le(req + 3, 2);
    log_value("modem: MEMSHARE request ", opcode);
    struct Tlv fields[5] = {{0}};
    struct Tlv process = {0};
    for (unsigned i = 7; i < bytes;) {
        if (bytes - i < 3) return 0;
        unsigned tag = req[i], extent = read_le(req + i + 1, 2);
        i += 3;
        if (extent > bytes - i) return 0;
        if (tag < 5) {
            if (fields[tag].bytes) return 0;
            fields[tag] = (struct Tlv){req + i, extent};
        } else if (tag == 0x10) {
            process = (struct Tlv){req + i, extent};
        }
        i += extent;
    }
    unsigned error = 2;
    unsigned length = 14;
    if (memshare_enabled && opcode == 0x24 && fields[1].len == 4) {
        unsigned client_id = read_le(fields[1].bytes, 4);
        unsigned proc_id = process.len == 4 ? read_le(process.bytes, 4) : 0;
        ++memshare_query_cnt;
        memshare_last_client = client_id;
        memshare_last_proc = proc_id;
        if (client_id != MEMSHARE_CLIENT || (process.bytes && (process.len != 4 || proc_id != 0))) {
            ++memshare_non1_count;
            log_value("modem: MEMSHARE non-1 client query ", ((unsigned long)proc_id << 32) | client_id);
        } else {
            error = 0;
            response[length] = 0x10;
            write_le(response + length + 1, 4, 2);
            write_le(response + length + 3, MEMSHARE_SIZE, 4);
            length += 7;
        }
    } else if (memshare_enabled && opcode == 0x22 &&
               fields[1].len == 4 && fields[2].len == 4 && fields[3].len == 4 && fields[4].len == 4) {
        unsigned capacity = read_le(fields[1].bytes, 4);
        unsigned client_id = read_le(fields[2].bytes, 4);
        unsigned proc_id = read_le(fields[3].bytes, 4);
        memshare_last_client = client_id;
        memshare_last_proc = proc_id;
        memshare_last_bytes = capacity;
        if (client_id != MEMSHARE_CLIENT || proc_id != 0) {
            ++memshare_non1_count;
            log_value("modem: MEMSHARE non-1 client alloc ", ((unsigned long)client_id << 32) | capacity);
            log_value("modem: MEMSHARE non-1 proc ", proc_id);
        } else {
            log_value("modem: MEMSHARE requested bytes ", capacity);
            if (capacity != 0 && capacity <= MEMSHARE_SIZE) {
                ++memshare_alloc_ok;
                error = 0;
                response[length] = 0x10;
                write_le(response + length + 1, 4, 2);
                write_le(response + length + 3, read_le(fields[4].bytes, 4), 4);
                length += 7;
                response[length] = 0x11;
                write_le(response + length + 1, 13, 2);
                response[length + 3] = 1;
                write_le(response + length + 4, MEMSHARE_BASE, 8);
                write_le(response + length + 12, capacity, 4);
                length += 16;
            }
        }
    }
    response[0] = 2;
    for (unsigned i = 1; i < 5; i++) response[i] = req[i];
    write_le(response + 5, length - 7, 2);
    response[7] = 2;
    write_le(response + 8, 4, 2);
    write_le(response + 10, !!error, 2);
    write_le(response + 12, error, 2);
    log_value("modem: MEMSHARE op/result ", (opcode << 16) | error);
    return length;
}

/* Local QRTR TFTP service. Readable firmware stays restricted to wlanmdsp.mbn;
 * all /readwrite/ requests (shob.bin, dhob.bin, mot_rfs/, reports) live in a
 * volatile DRAM store and never touch UFS. */
enum {
    TFTP_SERVICE_PORT = 4096,
    TFTP_TRANSFER_PORT = 4097,
    TFTP_MAX_BLOCK = 7680,
    TFTP_RAM_MAX_FILES = 16,
    TFTP_RAM_POOL_BYTES = 32768
};

struct TftpRamFile {
    char path[64];
    uint32_t offset;
    uint32_t size;
    uint32_t cap;
    uint32_t writes;
    uint8_t used;
    uint8_t valid;
};

static uint8_t tftp_ram_pool[TFTP_RAM_POOL_BYTES];
static struct TftpRamFile tftp_ram_files[TFTP_RAM_MAX_FILES];
struct TftpRoFile {
    char path[FG_RFS_PRESEED_PATH_LEN];
    const uint8_t *data;
    uint32_t size;
    uint8_t used;
};
static struct TftpRoFile tftp_ro_files[FG_RFS_PRESEED_MAX_FILES];
static unsigned tftp_ro_count;
static unsigned tftp_ro_hits;
static unsigned tftp_ro_hit_mask;
static unsigned tftp_pool_used;
static unsigned tftp_total_writes;
static unsigned tftp_rw_misses;
static unsigned tftp_rw_op_mask;

static int tftp_str_eq(const char *a, const char *b);
static int tftp_starts_with(const char *s, const char *pfx);
static int tftp_normalize_rw_path(const uint8_t *raw, unsigned len, char out[64]);
static int tftp_normalize_shared_path(const uint8_t *raw, unsigned len, char out[64]);
static int tftp_normalize_fsg_path(const uint8_t *raw, unsigned len, char *out, unsigned out_cap);

static struct FgCellTftpMissEntry tftp_miss_entries[FG_CELL_DIAG_MISS_MAX];
static unsigned tftp_miss_count;
static unsigned tftp_miss_total;

static int tftp_ro_find(const char *norm_path)
{
    for (unsigned i = 0; i < FG_RFS_PRESEED_MAX_FILES; ++i) {
        if (tftp_ro_files[i].used && tftp_str_eq(tftp_ro_files[i].path, norm_path))
            return (int)i;
    }
    return -1;
}

static int tftp_ro_find_alias(const char *norm_path)
{
    int idx = tftp_ro_find(norm_path);
    if (idx >= 0) return idx;
    if (!tftp_starts_with(norm_path, "/readonly/vendor/fsg/")) return -1;
    unsigned nlen = 0;
    while (norm_path[nlen]) ++nlen;
    if (tftp_starts_with(norm_path, "/readonly/vendor/fsg/mcfg_hw/") &&
        nlen > 12u && tftp_str_eq(norm_path + nlen - 12u, "/mcfg_hw.mbn")) {
        return tftp_ro_find("/readonly/vendor/fsg/mcfg_hw/mcfg_hw.mbn");
    }
    if (tftp_starts_with(norm_path, "/readonly/vendor/fsg/mcfg_sw/") &&
        nlen > 12u && tftp_str_eq(norm_path + nlen - 12u, "/mcfg_sw.mbn")) {
        return tftp_ro_find("/readonly/vendor/fsg/mcfg_sw/mcfg_sw.mbn");
    }
    return -1;
}

/* Seed TFTP `/readwrite/` and `/shared/` read-only fallback entries from strictly
 * RO loader snapshots staged in volatile `preseed_base[0..preseed_bytes-1]`. */
unsigned fg_tftp_seed_ro_handoff(const struct FgRfsPreseedHandoff *rh,
                                 const uint8_t *preseed_base, unsigned preseed_bytes)
{
    for (unsigned i = 0; i < FG_RFS_PRESEED_MAX_FILES; ++i) {
        tftp_ro_files[i].used = 0;
        tftp_ro_files[i].data = 0;
        tftp_ro_files[i].size = 0;
        tftp_ro_files[i].path[0] = 0;
    }
    tftp_ro_count = 0;
    tftp_ro_hits = 0;
    tftp_ro_hit_mask = 0;

    if (!rh || rh->magic != FG_RFS_PRESEED_HANDOFF_MAGIC || !preseed_base || !preseed_bytes)
        return 0;

    unsigned limit = rh->file_count;
    if (limit > FG_RFS_PRESEED_MAX_FILES) limit = FG_RFS_PRESEED_MAX_FILES;
    for (unsigned i = 0; i < limit; ++i) {
        const struct FgRfsPreseedEntry *e = &rh->files[i];
        if (!e->size || e->offset > preseed_bytes || e->size > preseed_bytes - e->offset)
            continue;
        unsigned plen = 0;
        while (plen + 1u < FG_RFS_PRESEED_PATH_LEN && e->path[plen]) ++plen;
        if (!plen || e->path[plen] != 0) continue;
        char norm[64];
        if (!tftp_normalize_rw_path((const uint8_t *)e->path, plen, norm) &&
            !tftp_normalize_shared_path((const uint8_t *)e->path, plen, norm) &&
            !tftp_normalize_fsg_path((const uint8_t *)e->path, plen, norm, sizeof(norm)))
            continue;
        if (plen >= FG_RFS_PRESEED_PATH_LEN) continue;
        int dup = tftp_ro_find(norm);
        unsigned slot = (dup >= 0) ? (unsigned)dup : tftp_ro_count;
        if (slot >= FG_RFS_PRESEED_MAX_FILES) continue;
        unsigned k = 0;
        for (; k + 1u < FG_RFS_PRESEED_PATH_LEN && norm[k]; ++k)
            tftp_ro_files[slot].path[k] = norm[k];
        if (norm[k] != 0) continue;
        tftp_ro_files[slot].path[k] = 0;
        tftp_ro_files[slot].data = preseed_base + e->offset;
        tftp_ro_files[slot].size = e->size;
        tftp_ro_files[slot].used = 1;
        if (dup < 0) ++tftp_ro_count;
    }
    return tftp_ro_count;
}

unsigned fg_tftp_ro_stats(unsigned *seeded_out, unsigned *hits_out, unsigned *hit_mask_out)
{
    if (seeded_out) *seeded_out = tftp_ro_count;
    if (hits_out) *hits_out = tftp_ro_hits;
    if (hit_mask_out) *hit_mask_out = tftp_ro_hit_mask;
    return tftp_ro_count;
}

#ifdef FG_HOST_TEST
void fg_tftp_reset_all_test(void)
{
    for (unsigned i = 0; i < TFTP_RAM_MAX_FILES; ++i) {
        tftp_ram_files[i].used = 0;
        tftp_ram_files[i].valid = 0;
        tftp_ram_files[i].offset = 0;
        tftp_ram_files[i].size = 0;
        tftp_ram_files[i].cap = 0;
        tftp_ram_files[i].writes = 0;
        tftp_ram_files[i].path[0] = 0;
    }
    tftp_pool_used = 0;
    tftp_total_writes = 0;
    tftp_rw_misses = 0;
    tftp_rw_op_mask = 0;
    tftp_miss_count = 0;
    tftp_miss_total = 0;
    for (unsigned i = 0; i < FG_CELL_DIAG_MISS_MAX; ++i) {
        tftp_miss_entries[i].path[0] = 0;
        tftp_miss_entries[i].count = 0;
        tftp_miss_entries[i].is_write = 0;
        tftp_miss_entries[i].kind = 0;
    }
    fg_tftp_seed_ro_handoff(0, 0, 0);
}
#endif

#if !defined(FOGONA_RADIO) && !defined(FG_HOST_TEST)
extern __attribute__((visibility("hidden"))) const uint8_t wlan_dsp_blob[], wlan_dsp_blob_end[];
#elif defined(FG_HOST_TEST)
static const uint8_t wlan_dsp_blob[64] = {
    'W', 'L', 'A', 'N', '_', 'D', 'S', 'P', '_', 'M', 'O', 'C', 'K'
};
#define wlan_dsp_blob_end (wlan_dsp_blob + sizeof(wlan_dsp_blob))
#endif


enum { TFTP_MAX_TRANSFERS = 32, TFTP_DEFAULT_WRITE_RESERVE = 8192 };

struct TftpTransfer {
    unsigned client;
    unsigned block_bytes;
    unsigned offset;
    unsigned remaining;
    unsigned block;
    unsigned window;
    unsigned acknowledged;
    unsigned sent;
    unsigned is_wlan;
    uint32_t last_seq;
    uint8_t active;
    uint8_t oack;
    uint8_t writing;
    uint8_t started;
    int rw_index;
    const uint8_t *image;
};

static struct TftpTransfer transfers[TFTP_MAX_TRANSFERS];
static unsigned tftp_next_cursor;
static unsigned tftp_wlan_started;
static unsigned tftp_wlan_blocks;
static unsigned tftp_wlan_done;
static unsigned tftp_seq_counter;

static int field_eq(const uint8_t *value, unsigned length, const char *expected)
{
    unsigned i = 0;
    for (; i < length && expected[i]; i++) if (value[i] != (uint8_t)expected[i]) return 0;
    return i == length && !expected[i];
}

static int field_eq_nocase(const uint8_t *value, unsigned length, const char *expected)
{
    unsigned i = 0;
    for (; i < length && expected[i]; i++) {
        uint8_t a = value[i], b = (uint8_t)expected[i];
        if (a >= 'A' && a <= 'Z') a += 'a' - 'A';
        if (b >= 'A' && b <= 'Z') b += 'a' - 'A';
        if (a != b) return 0;
    }
    return i == length && !expected[i];
}

static int field_len(const uint8_t *data, unsigned length)
{
    for (unsigned i = 0; i < length; ++i) if (!data[i]) return i;
    return -1;
}

static int number_field(const uint8_t *data, unsigned length, unsigned *value)
{
    *value = 0;
    if (length == 0 || length > 8) return 0;
    for (unsigned i = 0; i < length; ++i) {
        if (data[i] < '0' || data[i] > '9') return 0;
        *value = 10 * *value + data[i] - '0';
    }
    return 1;
}

static void write_field(uint8_t *out, unsigned *at, const char *label, unsigned value)
{
    while (*label) out[(*at)++] = *label++;
    out[(*at)++] = 0;
    unsigned chars = 1, scale = 1;
    while (value / scale >= 10) { chars++; scale *= 10; }
    while (chars--) {
        out[(*at)++] = '0' + value / scale;
        value %= scale;
        scale /= 10;
    }
    out[(*at)++] = 0;
}

static void write_str_field(uint8_t *out, unsigned *at, const char *label, const char *val)
{
    while (*label) out[(*at)++] = (uint8_t)*label++;
    out[(*at)++] = 0;
    if (val) {
        while (*val) out[(*at)++] = (uint8_t)*val++;
    }
    out[(*at)++] = 0;
}

static int tftp_normalize_prefix_path(const uint8_t *raw, unsigned len,
                                      const char *canon_prefix, unsigned canon_len,
                                      const char *alt_prefix, unsigned alt_len,
                                      char *out, unsigned out_cap)
{
    unsigned off = 0;
    if (len >= canon_len && field_eq(raw, canon_len, canon_prefix)) {
        raw += canon_len;
        len -= canon_len;
    } else if (len >= alt_len && field_eq(raw, alt_len, alt_prefix)) {
        raw += alt_len;
        len -= alt_len;
    } else {
        return 0;
    }
    while (len && raw[0] == '/') {
        ++raw;
        --len;
    }
    if (len == 0 || canon_len >= out_cap || raw[len - 1] == '/') return 0;
    for (unsigned i = 0; i < canon_len; ++i) out[off++] = canon_prefix[i];
    for (unsigned i = 0; i < len; ++i) {
        if (raw[i] < 0x20u || raw[i] >= 0x7fu) return 0;
        if (raw[i] == '.' && (i == 0 || raw[i - 1] == '/') &&
            i + 1 < len && raw[i + 1] == '.' &&
            (i + 2 == len || raw[i + 2] == '/'))
            return 0;
        if (raw[i] == '/' && off > 0 && out[off - 1] == '/')
            continue;
        if (off + 1u >= out_cap) return 0;
        out[off++] = (char)raw[i];
    }
    if (off <= canon_len || out[off - 1] == '/') return 0;
    out[off] = 0;
    return 1;
}

static int tftp_normalize_rw_path(const uint8_t *raw, unsigned len, char out[64])
{
    return tftp_normalize_prefix_path(raw, len, "/readwrite/", 11u, "readwrite/", 10u, out, 64u);
}

static int tftp_normalize_shared_path(const uint8_t *raw, unsigned len, char out[64])
{
    return tftp_normalize_prefix_path(raw, len, "/shared/", 8u, "shared/", 7u, out, 64u);
}

static int tftp_normalize_fsg_path(const uint8_t *raw, unsigned len, char *out, unsigned out_cap)
{
    return tftp_normalize_prefix_path(raw, len, "/readonly/vendor/fsg/", 21u,
                                      "readonly/vendor/fsg/", 20u, out, out_cap);
}

static void tftp_diag_record_miss(const uint8_t *raw, unsigned len, unsigned is_write)
{
    ++tftp_miss_total;
    if (!raw || !len) return;
    uint8_t kind = 3u;
    if ((len >= 11u && field_eq(raw, 11u, "/readwrite/")) ||
        (len >= 10u && field_eq(raw, 10u, "readwrite/")))
        kind = 0u;
    else if ((len >= 8u && field_eq(raw, 8u, "/shared/")) ||
             (len >= 7u && field_eq(raw, 7u, "shared/")))
        kind = 1u;
    else if ((len >= 10u && field_eq(raw, 10u, "/readonly/")) ||
             (len >= 9u && field_eq(raw, 9u, "readonly/")))
        kind = 2u;

    char norm[FG_CELL_DIAG_MISS_PATH_LEN];
    unsigned out = 0;
    if (len < FG_CELL_DIAG_MISS_PATH_LEN) {
        for (unsigned i = 0; i < len; ++i) {
            uint8_t c = raw[i];
            norm[out++] = (c >= 0x20u && c < 0x7fu) ? (char)c : '.';
        }
    } else {
        /* Preserve tail leaf filename when a full path exceeds 39 chars. */
        norm[out++] = '.';
        norm[out++] = '.';
        norm[out++] = '.';
        unsigned start = len - (FG_CELL_DIAG_MISS_PATH_LEN - 4u);
        for (unsigned i = start; i < len; ++i) {
            uint8_t c = raw[i];
            norm[out++] = (c >= 0x20u && c < 0x7fu) ? (char)c : '.';
        }
    }
    norm[out] = 0;

    for (unsigned i = 0; i < tftp_miss_count; ++i) {
        if (tftp_miss_entries[i].is_write == (uint8_t)(is_write != 0) &&
            tftp_miss_entries[i].kind == kind &&
            tftp_str_eq(tftp_miss_entries[i].path, norm)) {
            if (tftp_miss_entries[i].count < 0xffffu) ++tftp_miss_entries[i].count;
            return;
        }
    }
    if (tftp_miss_count < FG_CELL_DIAG_MISS_MAX) {
        struct FgCellTftpMissEntry *e = &tftp_miss_entries[tftp_miss_count++];
        for (unsigned k = 0; k <= out; ++k) e->path[k] = norm[k];
        e->count = 1u;
        e->is_write = (uint8_t)(is_write != 0);
        e->kind = kind;
    }
}

static int tftp_contains_ci(const char *hay, unsigned hay_len, const char *needle)
{
    unsigned nlen = 0;
    while (needle[nlen]) ++nlen;
    if (!nlen || hay_len < nlen) return 0;
    for (unsigned i = 0; i <= hay_len - nlen; ++i) {
        unsigned j = 0;
        for (; j < nlen; ++j) {
            char a = hay[i + j], b = needle[j];
            if (a >= 'A' && a <= 'Z') a += 'a' - 'A';
            if (b >= 'A' && b <= 'Z') b += 'a' - 'A';
            if (a != b) break;
        }
        if (j == nlen) return 1;
    }
    return 0;
}

static unsigned tftp_find_err_offset(const uint8_t *buf, unsigned len)
{
    static const char *const keys[] = {
        "ERR", "FATAL", "fail", "absent", "not allowed", "inactive", "invalid", "corrupt", "mismatch"
    };
    for (unsigned pos = 0; pos < len; ++pos) {
        for (unsigned k = 0; k < (unsigned)(sizeof(keys) / sizeof(keys[0])); ++k) {
            unsigned nlen = 0;
            while (keys[k][nlen]) ++nlen;
            if (len - pos < nlen) continue;
            if (tftp_contains_ci((const char *)(buf + pos), nlen, keys[k]))
                return pos > 8u ? pos - 8u : 0u;
        }
    }
    return 0u;
}

static void tftp_copy_rw_slice(struct FgCellRwWrEntry *dst, const struct TftpRamFile *f,
                                unsigned start, const char *suffix)
{
    unsigned plen = 0;
    while (f->path[plen]) ++plen;
    const char *name = f->path;
    if (plen >= 11u && field_eq((const uint8_t *)name, 11u, "/readwrite/"))
        name += 11u;
    unsigned slen = 0;
    if (suffix) {
        while (suffix[slen]) ++slen;
    }
    unsigned max_base = FG_CELL_DIAG_WR_NAME_LEN - 1u;
    if (slen < max_base) max_base -= slen;
    else max_base = 0u;

    unsigned n = 0;
    for (; n < max_base && name[n]; ++n)
        dst->name[n] = name[n];
    if (suffix) {
        for (unsigned j = 0; j < slen && n + 1u < FG_CELL_DIAG_WR_NAME_LEN; ++j)
            dst->name[n++] = suffix[j];
    }
    dst->name[n] = 0;
    dst->size = f->size > 0xffffu ? 0xffffu : (uint16_t)f->size;

    const uint8_t *raw = tftp_ram_pool + f->offset;
    if (start > f->size) start = f->size;
    unsigned out = 0;
    int last_space = 1;
    for (unsigned i = start; i < f->size && out + 1u < FG_CELL_DIAG_WR_SNIPPET_LEN; ++i) {
        uint8_t c = raw[i];
        if (c == '\r' || c == '\n' || c == '\t' || c == ' ') {
            if (!last_space) {
                dst->snippet[out++] = ' ';
                last_space = 1;
            }
        } else if (c >= 0x20u && c < 0x7fu) {
            dst->snippet[out++] = (char)c;
            last_space = 0;
        } else if (c == 0u) {
            continue;
        } else {
            dst->snippet[out++] = '.';
            last_space = 0;
        }
    }
    while (out > 0 && dst->snippet[out - 1u] == ' ') --out;
    dst->snippet[out] = 0;
}

static int tftp_is_prio_file(const struct TftpRamFile *f)
{
    static const char *const prio_sub[] = {
        "dhob_report", "hob_report", "simlock_report", "fsg_report", "datablock_report", "mot_efs"
    };
    unsigned plen = 0;
    while (f->path[plen]) ++plen;
    for (unsigned p = 0; p < (unsigned)(sizeof(prio_sub) / sizeof(prio_sub[0])); ++p) {
        if (tftp_contains_ci(f->path, plen, prio_sub[p])) return 1;
    }
    return 0;
}

void fg_tftp_diag_snapshot(struct FgCellDiagHandoff *out)
{
    if (!out) return;
    out->miss_count = tftp_miss_count > FG_CELL_DIAG_MISS_MAX
        ? (uint8_t)FG_CELL_DIAG_MISS_MAX : (uint8_t)tftp_miss_count;
    out->miss_total = tftp_miss_total;
    for (unsigned i = 0; i < FG_CELL_DIAG_MISS_MAX; ++i) {
        out->misses[i] = (i < out->miss_count) ? tftp_miss_entries[i]
                                               : (struct FgCellTftpMissEntry){0};
    }

    uint8_t picked[TFTP_RAM_MAX_FILES] = {0};
    unsigned err_start[TFTP_RAM_MAX_FILES] = {0};
    unsigned wr_n = 0;
    for (unsigned pass = 0; pass < 2u && wr_n < FG_CELL_DIAG_WR_MAX; ++pass) {
        for (unsigned i = 0; i < TFTP_RAM_MAX_FILES && wr_n < FG_CELL_DIAG_WR_MAX; ++i) {
            if (picked[i] || !tftp_ram_files[i].used || !tftp_ram_files[i].valid) continue;
            if (pass == 0u && !tftp_is_prio_file(&tftp_ram_files[i])) continue;
            picked[i] = 1u;
            const struct TftpRamFile *f = &tftp_ram_files[i];
            unsigned st = (f->size > FG_CELL_DIAG_WR_SNIPPET_LEN - 1u)
                ? tftp_find_err_offset(tftp_ram_pool + f->offset, f->size) : 0u;
            err_start[i] = st;
            tftp_copy_rw_slice(&out->writes[wr_n++], f, st, "");
        }
    }
    /* Append head (+0) and tail (+tail) slices for oversized priority reports when slots remain. */
    for (unsigned i = 0; i < TFTP_RAM_MAX_FILES && wr_n < FG_CELL_DIAG_WR_MAX; ++i) {
        if (!picked[i] || !tftp_is_prio_file(&tftp_ram_files[i])) continue;
        const struct TftpRamFile *f = &tftp_ram_files[i];
        unsigned win = FG_CELL_DIAG_WR_SNIPPET_LEN - 1u;
        if (f->size <= win) continue;
        if (err_start[i] > 0u && wr_n < FG_CELL_DIAG_WR_MAX) {
            tftp_copy_rw_slice(&out->writes[wr_n++], f, 0u, "+0");
        }
        unsigned tail_st = f->size > win ? f->size - win : 0u;
        if (tail_st > err_start[i] + 8u && wr_n < FG_CELL_DIAG_WR_MAX) {
            tftp_copy_rw_slice(&out->writes[wr_n++], f, tail_st, "+tail");
        }
    }
    out->wr_count = (uint8_t)wr_n;
    for (unsigned i = wr_n; i < FG_CELL_DIAG_WR_MAX; ++i)
        out->writes[i] = (struct FgCellRwWrEntry){0};
}

static int tftp_str_eq(const char *a, const char *b)
{
    unsigned i = 0;
    while (a[i] && b[i] && a[i] == b[i]) ++i;
    return a[i] == 0 && b[i] == 0;
}

static int tftp_ram_find(const char *norm_path)
{
    for (unsigned i = 0; i < TFTP_RAM_MAX_FILES; ++i)
        if (tftp_ram_files[i].used && tftp_str_eq(tftp_ram_files[i].path, norm_path))
            return (int)i;
    return -1;
}

static void tftp_ram_compact(void)
{
    unsigned cursor = 0;
    for (;;) {
        int best = -1;
        unsigned best_off = ~0u;
        for (unsigned i = 0; i < TFTP_RAM_MAX_FILES; ++i) {
            if (!tftp_ram_files[i].used || !tftp_ram_files[i].cap) continue;
            if (tftp_ram_files[i].offset >= cursor && tftp_ram_files[i].offset < best_off) {
                best_off = tftp_ram_files[i].offset;
                best = (int)i;
            }
        }
        if (best < 0) break;
        struct TftpRamFile *f = &tftp_ram_files[best];
        if (f->offset != cursor) {
            for (unsigned j = 0; j < f->size; ++j)
                tftp_ram_pool[cursor + j] = tftp_ram_pool[f->offset + j];
            f->offset = cursor;
        }
        cursor += f->cap;
    }
    tftp_pool_used = cursor;
}

static struct TftpTransfer *tftp_find_client(unsigned client)
{
    for (unsigned i = 0; i < TFTP_MAX_TRANSFERS; ++i)
        if (transfers[i].active && transfers[i].client == client)
            return &transfers[i];
    return 0;
}

static void tftp_touch_seq(struct TftpTransfer *t)
{
    if (t) t->last_seq = ++tftp_seq_counter;
}

static unsigned tftp_slot_tier(const struct TftpTransfer *t)
{
    /* Reclaim orphan OACK-only TFTP_STAT probes first, never evicting WLAN unless
     * every single slot is WLAN. */
    if (!t->is_wlan && !t->writing && t->oack) return 0u;
    if (!t->is_wlan && !t->writing) return 1u;
    if (!t->is_wlan) return 2u;
    return 3u;
}

static int tftp_seq_older(uint32_t a, uint32_t b)
{
    return (int32_t)(a - b) < 0;
}

static void tftp_abort_transfer(struct TftpTransfer *t);

static struct TftpTransfer *tftp_alloc_slot(void)
{
    for (unsigned i = 0; i < TFTP_MAX_TRANSFERS; ++i)
        if (!transfers[i].active) return &transfers[i];

    struct TftpTransfer *victim = &transfers[0];
    unsigned best_tier = tftp_slot_tier(victim);
    for (unsigned i = 1; i < TFTP_MAX_TRANSFERS; ++i) {
        struct TftpTransfer *cand = &transfers[i];
        unsigned tier = tftp_slot_tier(cand);
        if (tier < best_tier ||
            (tier == best_tier && tftp_seq_older(cand->last_seq, victim->last_seq))) {
            victim = cand;
            best_tier = tier;
        }
    }
    tftp_abort_transfer(victim);
    return victim;
}

static int tftp_rw_busy_other(int rw_idx, const struct TftpTransfer *ignore)
{
    if (rw_idx < 0) return 0;
    for (unsigned i = 0; i < TFTP_MAX_TRANSFERS; ++i) {
        if (&transfers[i] != ignore && transfers[i].active && transfers[i].rw_index == rw_idx)
            return 1;
    }
    return 0;
}

static int tftp_starts_with(const char *s, const char *pfx)
{
    unsigned i = 0;
    for (; pfx[i]; ++i)
        if (s[i] != pfx[i]) return 0;
    return 1;
}

static unsigned tftp_rw_path_bit(const char *norm_path)
{
    const char *p = norm_path + 11; /* skip "/readwrite/" */
    if (tftp_starts_with(p, "server_check")) return 0u;
    if (tftp_starts_with(p, "dhob")) return 1u;
    if (tftp_starts_with(p, "shob")) return 2u;
    if (tftp_starts_with(p, "simlock")) return 3u;
    if (tftp_starts_with(p, "fsg")) return 4u;
    return 5u;
}

static void tftp_rw_record(const char *norm_path, int is_miss)
{
    unsigned bit = tftp_rw_path_bit(norm_path);
    if (is_miss) {
        ++tftp_rw_misses;
        tftp_rw_op_mask |= (1u << (6u + bit));
        unsigned capped = tftp_rw_misses > 15u ? 15u : tftp_rw_misses;
        tftp_rw_op_mask = (tftp_rw_op_mask & 0x0fffu) | (capped << 12);
    } else {
        tftp_rw_op_mask |= (1u << bit);
    }
}

unsigned fg_tftp_rw_diag_mask(void)
{
    return tftp_rw_op_mask;
}

static void tftp_abort_transfer(struct TftpTransfer *t)
{
    if (!t || !t->active) return;
    if (t->writing && t->rw_index >= 0 && t->rw_index < (int)TFTP_RAM_MAX_FILES) {
        struct TftpRamFile *f = &tftp_ram_files[t->rw_index];
        f->size = 0;
        f->cap = 0;
        f->valid = 0;
        if (!f->writes) f->used = 0;
        tftp_ram_compact();
    }
    t->active = 0;
    t->rw_index = -1;
}

void fg_tftp_reset_transfers(void)
{
    for (unsigned i = 0; i < TFTP_MAX_TRANSFERS; ++i)
        if (transfers[i].active) tftp_abort_transfer(&transfers[i]);
    tftp_next_cursor = 0;
    tftp_wlan_started = 0;
    tftp_wlan_blocks = 0;
    tftp_wlan_done = 0;
}

unsigned fg_tftp_wlan_stats(unsigned *blocks_out, unsigned *done_out, unsigned *started_out)
{
    if (blocks_out) *blocks_out = tftp_wlan_blocks;
    if (done_out) *done_out = tftp_wlan_done;
    if (started_out) *started_out = tftp_wlan_started;
    return tftp_wlan_blocks;
}

static unsigned tftp_make_error(uint8_t *response, unsigned code)
{
    response[0] = 0;
    response[1] = 5;
    response[2] = 0;
    response[3] = (uint8_t)code;
    response[4] = 0;
    return 5;
}

unsigned fg_tftp_ram_stats(unsigned *files_out, unsigned *used_bytes_out, unsigned *total_writes_out)
{
    unsigned valid = 0;
    for (unsigned i = 0; i < TFTP_RAM_MAX_FILES; ++i)
        if (tftp_ram_files[i].used && tftp_ram_files[i].valid) ++valid;
    if (files_out) *files_out = valid;
    if (used_bytes_out) *used_bytes_out = tftp_pool_used;
    if (total_writes_out) *total_writes_out = tftp_total_writes;
    return valid;
}

int fg_tftp_ram_lookup(const char *path, const uint8_t **data_out, unsigned *size_out)
{
    if (!path) return 0;
    unsigned len = 0;
    while (path[len]) ++len;
    char norm[128];
    int is_rw = len < 64u && tftp_normalize_rw_path((const uint8_t *)path, len, norm);
    if (is_rw) {
        int idx = tftp_ram_find(norm);
        if (idx >= 0 && tftp_ram_files[idx].valid) {
            if (data_out) *data_out = tftp_ram_pool + tftp_ram_files[idx].offset;
            if (size_out) *size_out = tftp_ram_files[idx].size;
            return 1;
        }
    } else if (!tftp_normalize_shared_path((const uint8_t *)path, len, norm) &&
               !tftp_normalize_fsg_path((const uint8_t *)path, len, norm, sizeof(norm))) {
        return 0;
    }
    int ro_idx = tftp_ro_find_alias(norm);
    if (ro_idx >= 0) {
        if (data_out) *data_out = tftp_ro_files[ro_idx].data;
        if (size_out) *size_out = tftp_ro_files[ro_idx].size;
        return 1;
    }
    return 0;
}

unsigned tftp_next(uint8_t *response, unsigned *origin, unsigned *dest,
                   void (*log_value)(const char *, unsigned long))
{
    for (unsigned step = 0; step < TFTP_MAX_TRANSFERS; ++step) {
        unsigned idx = (tftp_next_cursor + step) % TFTP_MAX_TRANSFERS;
        struct TftpTransfer *t = &transfers[idx];
        if (t->writing || !t->active || !t->started) continue;
        unsigned final = t->remaining / t->block_bytes + 1;
        unsigned block = t->sent + 1;
        if (block > final || block > t->acknowledged + t->window) continue;
        unsigned offset = (block - 1) * t->block_bytes;
        unsigned bytes = t->remaining - offset;
        if (bytes > t->block_bytes) bytes = t->block_bytes;
        const uint8_t *base = t->rw_index >= 0
            ? (tftp_ram_pool + tftp_ram_files[t->rw_index].offset)
            : t->image;
        response[0] = 0;
        response[1] = 3;
        response[2] = (uint8_t)(block >> 8);
        response[3] = (uint8_t)block;
        for (unsigned i = 0; i < bytes; ++i)
            response[4 + i] = base[t->offset + offset + i];
        if (t->is_wlan && (block <= 2 || !(block & 63u)))
            log_value("modem: TFTP WLAN formed data block ", block);
        *origin = TFTP_TRANSFER_PORT;
        *dest = t->client;
        tftp_next_cursor = (idx + 1u) % TFTP_MAX_TRANSFERS;
        tftp_touch_seq(t);
        return 4 + bytes;
    }
    return 0;
}

void tftp_data_sent(unsigned client, const uint8_t *response, unsigned bytes)
{
    if (bytes < 4 || response[0] != 0 || response[1] != 3) return;
    struct TftpTransfer *t = tftp_find_client(client);
    if (!t || t->writing) return;
    unsigned block = ((unsigned)response[2] << 8) | response[3];
    if (block == t->sent + 1) t->sent = block;
    tftp_touch_seq(t);
}

void tftp_read_ack(unsigned src, const uint8_t *req, Logger log_value)
{
    struct TftpTransfer *t = tftp_find_client(src);
    if (!t || t->writing) return;
    tftp_touch_seq(t);
    unsigned block = ((unsigned)req[2] << 8) | req[3];
    if (t->oack) {
        if (block == 0) {
            t->oack = 0;
            t->started = 1;
        }
        return;
    }
    if (block > t->sent || block < t->acknowledged) return;
    if (t->is_wlan) {
        if (block > tftp_wlan_blocks) tftp_wlan_blocks = block;
        log_value("modem: TFTP WLAN ack block ", block);
    }
    if (block == t->remaining / t->block_bytes + 1) {
        t->active = 0;
        t->rw_index = -1;
        if (t->is_wlan) {
            tftp_wlan_done = 1;
            log_value("modem: WLAN TFTP transfer completed, blocks ", block);
        }
    } else if (block > t->acknowledged) {
        t->acknowledged = block;
    } else if (t->sent == block + t->window) {
        t->sent = block;
    }
}

unsigned tftp_handle(unsigned dst, unsigned src, const uint8_t *req, unsigned bytes,
                     uint8_t *response, unsigned *origin, Logger log_value)
{
    if (bytes < 2 || req[0] != 0) return 0;
    if ((dst == TFTP_TRANSFER_PORT || dst == TFTP_SERVICE_PORT) && bytes >= 4 && req[1] == 5) {
        tftp_abort_transfer(tftp_find_client(src));
        return 0;
    }
    *origin = dst;
    if (dst == TFTP_SERVICE_PORT && (req[1] == 1 || req[1] == 2)) {
        struct TftpTransfer *existing = tftp_find_client(src);
        if (existing) tftp_abort_transfer(existing);

        unsigned writing = req[1] == 2;
        int filename = field_len(req + 2, bytes - 2);
        if (filename < 1) return 0;
        log_value(writing ? "modem: TFTP WRQ name length " : "modem: TFTP RRQ name length ", filename);
        for (unsigned i = 0; i < (unsigned)filename; i += 8) {
            unsigned long fragment = 0;
            for (unsigned j = 0; j < 8 && i + j < (unsigned)filename; j++)
                fragment |= (unsigned long)req[2+i+j] << (8*j);
            log_value("modem: TFTP path chunk ", fragment);
        }
        int mode = field_len(req + 3 + filename, bytes - 3 - filename);
        if (mode != 5 || !field_eq_nocase(req + 3 + filename, 5, "octet")) return 0;
        const uint8_t *path = req + 2;
        char rw_norm[128];
        int is_rw = tftp_normalize_rw_path(path, (unsigned)filename, rw_norm);
        int is_shared = !is_rw && (tftp_normalize_shared_path(path, (unsigned)filename, rw_norm) ||
                                   tftp_normalize_fsg_path(path, (unsigned)filename, rw_norm, sizeof(rw_norm)));
        int wlan = !is_rw && !is_shared && (
                   field_eq(path, filename, "/readonly/firmware/image/wlanmdsp.mbn") ||
                   field_eq(path, filename, "/readonly/firmware/wlanmdsp.mbn") ||
                   field_eq(path, filename, "/readonly/vendor/firmware_mnt/image/wlanmdsp.mbn") ||
                   field_eq(path, filename, "/readonly/vendor/firmware/wlanmdsp.mbn") ||
                   field_eq(path, filename, "wlanmdsp.mbn"));
        if ((!is_rw && !is_shared && !wlan) || (writing && !is_rw)) {
            tftp_diag_record_miss(path, (unsigned)filename, writing);
            return tftp_make_error(response, writing ? 2u : 1u);
        }

        unsigned block = 512, seek = 0, take = 0, timeout = 0, window = 0, size_option = 0;
        int has_size = 0, has_rsize = 0, has_unlink = 0;
        char unlink_val[16] = {0};
        for (unsigned at = 4 + (unsigned)filename + (unsigned)mode; at < bytes;) {
            int key = field_len(req + at, bytes - at);
            if (key < 1 || bytes - at <= (unsigned)key + 1) return 0;
            unsigned value_start = at + (unsigned)key + 1;
            int width = field_len(req + value_start, bytes - value_start);
            if (width < 0) return 0;
            unsigned value = 0;
            int numeric = number_field(req + value_start, (unsigned)width, &value);
            if (field_eq_nocase(req + at, (unsigned)key, "blksize")) {
                if (!numeric) return 0;
                block = value;
            } else if (field_eq_nocase(req + at, (unsigned)key, "seek")) {
                if (!numeric) return 0;
                seek = value;
            } else if (field_eq_nocase(req + at, (unsigned)key, "rsize")) {
                if (!numeric) return 0;
                has_rsize = 1;
                take = value;
            } else if (field_eq_nocase(req + at, (unsigned)key, "timeoutms")) {
                if (!numeric) return 0;
                timeout = value;
            } else if (field_eq_nocase(req + at, (unsigned)key, "wsize")) {
                if (!numeric) return 0;
                window = value;
            } else if (field_eq_nocase(req + at, (unsigned)key, "tsize")) {
                if (!numeric) return 0;
                has_size = 1;
                size_option = value;
            } else if (field_eq_nocase(req + at, (unsigned)key, "unlink")) {
                has_unlink = 1;
                unsigned copy_n = (unsigned)width;
                if (copy_n >= sizeof(unlink_val)) copy_n = sizeof(unlink_val) - 1u;
                for (unsigned k = 0; k < copy_n; ++k)
                    unlink_val[k] = (char)req[value_start + k];
                unlink_val[copy_n] = 0;
            }
            at = value_start + (unsigned)width + 1;
        }
        if (block < 8) return 0;

        int rw_idx = -1;
        int ro_hit_idx = -1;
        unsigned image = 0;
        unsigned reserve = 0;
        const uint8_t *src_image = wlan_dsp_blob;
        if (is_rw || is_shared) {
            rw_idx = is_rw ? tftp_ram_find(rw_norm) : -1;
            if (is_rw && writing && has_unlink) {
                if (rw_idx >= 0) {
                    if (tftp_rw_busy_other(rw_idx, 0)) return tftp_make_error(response, 2u);
                    struct TftpRamFile *prev = &tftp_ram_files[rw_idx];
                    prev->size = 0;
                    prev->cap = 0;
                    prev->valid = 0;
                    prev->used = 0;
                    tftp_ram_compact();
                }
                *origin = TFTP_TRANSFER_PORT;
                response[0] = 0;
                response[1] = 6;
                unsigned count = 2;
                write_str_field(response, &count, "unlink", unlink_val);
                write_field(response, &count, "timeoutms", timeout ? timeout : 1000);
                return count;
            }
            if (!writing) {
                if (is_rw && rw_idx >= 0 && tftp_ram_files[rw_idx].valid && !tftp_rw_busy_other(rw_idx, 0)) {
                    image = tftp_ram_files[rw_idx].size;
                    src_image = tftp_ram_pool + tftp_ram_files[rw_idx].offset;
                } else {
                    int ro_idx = (is_rw && rw_idx >= 0 && tftp_rw_busy_other(rw_idx, 0))
                        ? -1 : tftp_ro_find_alias(rw_norm);
                    if (ro_idx >= 0) {
                        rw_idx = -1;
                        ro_hit_idx = ro_idx;
                        image = tftp_ro_files[ro_idx].size;
                        src_image = tftp_ro_files[ro_idx].data;
                    } else {
                        unsigned nlen = 0;
                        while (rw_norm[nlen]) ++nlen;
                        tftp_diag_record_miss((const uint8_t *)rw_norm, nlen, 0u);
                        if (is_rw) tftp_rw_record(rw_norm, 1);
                        log_value("modem: TFTP /readwrite miss ", (unsigned)filename);
                        return tftp_make_error(response, 1u);
                    }
                }
            } else {
                if (seek != 0) return tftp_make_error(response, 2u);
                if (tftp_rw_busy_other(rw_idx, 0)) return tftp_make_error(response, 2u);
                if (rw_idx < 0) {
                    for (unsigned i = 0; i < TFTP_RAM_MAX_FILES; ++i) {
                        if (!tftp_ram_files[i].used) {
                            rw_idx = (int)i;
                            break;
                        }
                    }
                    if (rw_idx < 0) return tftp_make_error(response, 3u);
                } else {
                    struct TftpRamFile *prev = &tftp_ram_files[rw_idx];
                    prev->size = 0;
                    prev->cap = 0;
                    prev->valid = 0;
                    tftp_ram_compact();
                }
                unsigned avail = TFTP_RAM_POOL_BYTES - tftp_pool_used;
                reserve = has_size ? size_option :
                    (avail > TFTP_DEFAULT_WRITE_RESERVE ? TFTP_DEFAULT_WRITE_RESERVE : avail);
                if (reserve > avail) {
                    if (!tftp_ram_files[rw_idx].writes) tftp_ram_files[rw_idx].used = 0;
                    return tftp_make_error(response, 3u);
                }
                image = has_size ? size_option : avail;
            }
        } else {
            image = (unsigned)(wlan_dsp_blob_end - wlan_dsp_blob);
        }

        if (seek > image || (has_rsize && take > image - seek)) {
            if (is_rw && writing && rw_idx >= 0 && !tftp_ram_files[rw_idx].writes)
                tftp_ram_files[rw_idx].used = 0;
            return tftp_make_error(response, 0u);
        }

        struct TftpTransfer *t = tftp_alloc_slot();
        if (!t) {
            if (is_rw && writing && rw_idx >= 0 && !tftp_ram_files[rw_idx].writes)
                tftp_ram_files[rw_idx].used = 0;
            return tftp_make_error(response, 3u);
        }

        if (is_rw && writing) {
            struct TftpRamFile *f = &tftp_ram_files[rw_idx];
            unsigned k = 0;
            for (; rw_norm[k]; ++k) f->path[k] = rw_norm[k];
            f->path[k] = 0;
            f->offset = tftp_pool_used;
            f->size = 0;
            f->cap = reserve;
            if (!f->used) f->writes = 0;
            f->used = 1;
            f->valid = 0;
            tftp_pool_used += reserve;
            src_image = tftp_ram_pool + f->offset;
        }
        if (ro_hit_idx >= 0) {
            ++tftp_ro_hits;
            if ((unsigned)ro_hit_idx < 32u) tftp_ro_hit_mask |= (1u << (unsigned)ro_hit_idx);
        }

        *origin = TFTP_TRANSFER_PORT;
        t->client = src;
        t->writing = (uint8_t)writing;
        t->is_wlan = (unsigned)wlan;
        t->rw_index = rw_idx;
        t->image = src_image;
        t->block_bytes = block > TFTP_MAX_BLOCK ? TFTP_MAX_BLOCK : block;
        t->offset = seek;
        t->remaining = has_rsize ? take : (image - seek);
        if (wlan) {
            ++tftp_wlan_started;
            tftp_wlan_done = 0;
            log_value("modem: TFTP negotiated WLAN block ", t->block_bytes);
            log_value("modem: TFTP requested WLAN bytes ", t->remaining);
            log_value("modem: TFTP requested WLAN window ", window);
        }
        t->block = 1;
        t->window = window ? (window > 10 ? 10 : window) : 1;
        if (writing) t->window = 1;
        t->acknowledged = 0;
        t->sent = 0;
        t->started = 0;
        t->active = 1;
        t->oack = (uint8_t)(bytes > (unsigned)(4 + filename + mode));
        tftp_touch_seq(t);
        log_value(writing ? "modem: TFTP accepting RAM write " : "modem: TFTP send bytes ",
                  writing ? (unsigned long)(rw_idx + 1) : (unsigned long)t->remaining);
        if (!t->oack) {
            if (!writing) {
                t->started = 1;
                return 0;
            }
            response[0] = 0; response[1] = 4; response[2] = 0; response[3] = 0;
            return 4;
        }

        response[0] = 0;
        response[1] = 6;
        unsigned count = 2;
        write_field(response, &count, "blksize", t->block_bytes);
        write_field(response, &count, "timeoutms", timeout ? timeout : 1000);
        if (has_size) write_field(response, &count, "tsize", writing ? size_option : image);
        if (window) write_field(response, &count, "wsize", t->window);
        if (has_rsize) write_field(response, &count, "rsize", take);
        if (seek) write_field(response, &count, "seek", seek);
        return count;
    }

    if (dst != TFTP_TRANSFER_PORT || bytes < 4) return 0;
    struct TftpTransfer *t = tftp_find_client(src);
    if (!t || !t->writing) return 0;
    tftp_touch_seq(t);
    unsigned block = ((unsigned)req[2] << 8) | req[3];
    if (req[1] == 3) {
        if (t->rw_index < 0 || t->rw_index >= (int)TFTP_RAM_MAX_FILES) return 0;
        struct TftpRamFile *f = &tftp_ram_files[t->rw_index];
        unsigned count = bytes - 4;
        if (count > t->block_bytes) return 0;
        if (block == t->block) {
            if (count > f->cap - f->size) {
                if (f->offset + f->cap == tftp_pool_used &&
                    count <= TFTP_RAM_POOL_BYTES - f->offset - f->size) {
                    f->cap = f->size + count;
                    tftp_pool_used = f->offset + f->cap;
                } else {
                    tftp_abort_transfer(t);
                    *origin = TFTP_TRANSFER_PORT;
                    return tftp_make_error(response, 3u);
                }
            }
            for (unsigned i = 0; i < count; ++i)
                tftp_ram_pool[f->offset + f->size + i] = req[4 + i];
            f->size += count;
            t->block++;
            if (count < t->block_bytes) {
                int at_tail = (f->offset + f->cap == tftp_pool_used);
                f->cap = f->size;
                f->valid = 1;
                ++f->writes;
                ++tftp_total_writes;
                tftp_rw_record(f->path, 0);
                if (at_tail) {
                    tftp_pool_used = f->offset + f->cap;
                } else {
                    tftp_pool_used = 0;
                    for (unsigned i = 0; i < TFTP_RAM_MAX_FILES; ++i) {
                        if (tftp_ram_files[i].used && tftp_ram_files[i].cap > 0) {
                            unsigned end = tftp_ram_files[i].offset + tftp_ram_files[i].cap;
                            if (end > tftp_pool_used) tftp_pool_used = end;
                        }
                    }
                }
                t->active = 0;
                t->rw_index = -1;
                log_value("modem: TFTP RAM write completed, bytes ", f->size);
            }
        } else if (block != t->block - 1 || !block) {
            return 0;
        }
        response[0] = 0; response[1] = 4; response[2] = (uint8_t)(block >> 8); response[3] = (uint8_t)block;
        return 4;
    }
    return 0;
}
