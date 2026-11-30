#include <stddef.h>
#include <stdint.h>
#include "memory.h"

#define RMTFS_BASE 0xc5c01000ul
#define RMTFS_MAX  0x200000u


extern __attribute__((visibility("hidden"))) const uint8_t rfs_fsg_blob[], rfs_fsg_blob_end[];

typedef void (*Logger)(const char *, unsigned long);

__attribute__((visibility("hidden"))) unsigned memshare_enabled;
unsigned rfs_enabled;
static unsigned handles_seen;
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

#ifndef FOGONA_RADIO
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

#ifndef FOGONA_RADIO
int rfs_prepare(Logger log_value)
{
    static int attempted, valid;
    if (attempted) return valid;
    attempted = 1;
    log_value("modem: RMTFS factory retail EFS image bytes ", rfs_fsg_blob_end - rfs_fsg_blob);
    valid = snapshot_modem_efs(log_value);
    return valid;
}

#else
void fg_firmware_servers(const struct FgWlanHandoff *handoff)
{
    for (unsigned i = 0; i < 3; ++i) rfs_sizes[i] = handoff->efs_bytes[i];
    rfs_enabled = 1;
    memshare_enabled = 1;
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
    __asm__ volatile("dsb sy" ::: "memory");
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
    __asm__ volatile("dsb sy" ::: "memory");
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
            else { handles_seen |= 1u << id; value = id; width = 4; log_value("modem: RMTFS opened file ", id); }
        } else {
            unsigned id = params[1].len == 4 ? read_le(params[1].bytes, 4) : 0;
            if (id == 0 || id > 4 || !(handles_seen & (1u << id))) error = 1;
            else if (op == 2) handles_seen &= ~(1u << id);
            else if (op == 3) error = iovec(id, params[2], params[3], log_value) ? 0 : 1;
            else if (op == 4) {
                if (params[2].len != 4 || read_le(params[2].bytes, 4) > RMTFS_MAX) error = 1;
                else { value = RMTFS_BASE; width = 8; }
            } else if (op == 5) width = 1;
            else error = 2;
        }
    }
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
 * backed by a reserved 5 MiB modem-only RAM region. */
#define MEMSHARE_CLIENT 1u
#define MEMSHARE_BASE 0xc6000000ul
#define MEMSHARE_SIZE 0x500000u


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
    if (memshare_enabled && opcode == 0x24 &&
        fields[1].len == 4 && read_le(fields[1].bytes, 4) == MEMSHARE_CLIENT &&
        (!process.bytes || (process.len == 4 && read_le(process.bytes, 4) == 0))) {
        error = 0;
        response[length] = 0x10;
        write_le(response + length + 1, 4, 2);
        write_le(response + length + 3, MEMSHARE_SIZE, 4);
        length += 7;
    } else if (memshare_enabled && opcode == 0x22 &&
               fields[1].len == 4 && fields[2].len == 4 && fields[3].len == 4 && fields[4].len == 4 &&
               read_le(fields[2].bytes, 4) == MEMSHARE_CLIENT && read_le(fields[3].bytes, 4) == 0) {
        unsigned capacity = read_le(fields[1].bytes, 4);
        log_value("modem: MEMSHARE requested bytes ", capacity);
        if (capacity != 0 && capacity <= MEMSHARE_SIZE) {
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

/* Temporary local QRTR TFTP service. The only readable file is the signed
 * Fogona WLAN DSP image compiled into this test. */
enum { TFTP_SERVICE_PORT = 4096, TFTP_TRANSFER_PORT = 4097, TFTP_MAX_BLOCK = 7680 };
static uint8_t server_check[4096];
static unsigned check_bytes;

#ifndef FOGONA_RADIO
extern __attribute__((visibility("hidden"))) const uint8_t wlan_dsp_blob[], wlan_dsp_blob_end[];
#endif


static struct {
    unsigned client;
    unsigned block_bytes;
    unsigned offset;
    unsigned remaining;
    unsigned block;
    unsigned active;
    unsigned oack;
    unsigned writing;
    unsigned window;
    unsigned acknowledged;
    unsigned sent;
    unsigned started;
    const uint8_t *image;
} transfer;

static int field_eq(const uint8_t *value, unsigned length, const char *expected)
{
    unsigned i = 0;
    for (; i < length && expected[i]; i++) if (value[i] != (uint8_t)expected[i]) return 0;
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

unsigned tftp_next(uint8_t *response, unsigned *origin, unsigned *dest,
                   void (*log_value)(const char *, unsigned long))
{
    if (transfer.writing || !transfer.active || !transfer.started) return 0;
    unsigned final = transfer.remaining / transfer.block_bytes + 1;
    unsigned block = transfer.sent + 1;
    if (block > final || block > transfer.acknowledged + transfer.window) return 0;
    unsigned offset = (block - 1) * transfer.block_bytes;
    unsigned bytes = transfer.remaining - offset;
    if (bytes > transfer.block_bytes) bytes = transfer.block_bytes;
    response[0] = 0;
    response[1] = 3;
    response[2] = block >> 8;
    response[3] = block;
    for (unsigned i = 0; i < bytes; ++i)
        response[4+i] = transfer.image[transfer.offset + offset + i];
    if (transfer.image == wlan_dsp_blob && (block <= 2 || !(block & 63u)))
        log_value("modem: TFTP WLAN formed data block ", block);
    *origin = TFTP_TRANSFER_PORT;
    *dest = transfer.client;
    return 4 + bytes;
}

void tftp_data_sent(unsigned client, const uint8_t *response, unsigned bytes)
{
    if (!transfer.active || transfer.writing || client != transfer.client ||
        bytes < 4 || response[0] != 0 || response[1] != 3) return;
    unsigned block = (unsigned)response[2] << 8 | response[3];
    if (block == transfer.sent + 1) transfer.sent = block;
}

void tftp_read_ack(unsigned src, const uint8_t *req, Logger log_value)
{
    if (src != transfer.client || transfer.writing || !transfer.active) return;
    unsigned block = (unsigned)req[2] << 8 | req[3];
    if (transfer.oack) {
        if (block == 0) {
            transfer.oack = 0;
            transfer.started = 1;
        }
        return;
    }
    if (block > transfer.sent || block < transfer.acknowledged) return;
    if (transfer.image == wlan_dsp_blob)
        log_value("modem: TFTP WLAN ack block ", block);
    if (block == transfer.remaining / transfer.block_bytes + 1) {
        transfer.active = 0;
        if (transfer.image == wlan_dsp_blob)
            log_value("modem: WLAN TFTP transfer completed, blocks ", block);
    } else if (block > transfer.acknowledged) {
        transfer.acknowledged = block;
    } else if (transfer.sent == block + transfer.window) {
        transfer.sent = block;
    }
}

unsigned tftp_handle(unsigned dst, unsigned src, const uint8_t *req, unsigned bytes,
                     uint8_t *response, unsigned *origin, Logger log_value)
{
    if (bytes < 2 || req[0] != 0) return 0;
    *origin = dst;
    if (dst == TFTP_SERVICE_PORT && (req[1] == 1 || req[1] == 2)) {
        unsigned writing = req[1] == 2;
        int filename = field_len(req + 2, bytes - 2);
        if (filename < 1) return 0;
        log_value("modem: TFTP RRQ name length ", filename);
        for (unsigned i = 0; i < (unsigned)filename; i += 8) {
            unsigned long fragment = 0;
            for (unsigned j = 0; j < 8 && i + j < (unsigned)filename; j++)
                fragment |= (unsigned long)req[2+i+j] << (8*j);
            log_value("modem: TFTP path chunk ", fragment);
        }
        int mode = field_len(req + 3 + filename, bytes - 3 - filename);
        if (mode != 5 || !field_eq(req + 3 + filename, 5, "octet")) return 0;
        const uint8_t *path = req + 2;
        int check = field_eq(path, filename, "/readwrite/server_check.txt");
        int wlan = field_eq(path, filename, "/readonly/firmware/image/wlanmdsp.mbn") ||
                   field_eq(path, filename, "/readonly/firmware/wlanmdsp.mbn") ||
                   field_eq(path, filename, "/readonly/vendor/firmware_mnt/image/wlanmdsp.mbn") ||
                   field_eq(path, filename, "/readonly/vendor/firmware/wlanmdsp.mbn") ||
                   field_eq(path, filename, "wlanmdsp.mbn");
        if ((!check && !wlan) || (writing && !check)) {
            response[0] = 0; response[1] = 5; response[2] = 0; response[3] = writing ? 2 : 1;
            response[4] = 0;
            return 5;
        }

        unsigned image = check ? (writing ? sizeof(server_check) : check_bytes) : wlan_dsp_blob_end - wlan_dsp_blob;
        unsigned block = 512, seek = 0, take = 0, timeout = 0, window = 0, size_option = 0;
        int has_size = 0;
        for (unsigned at = 4 + filename + mode; at < bytes;) {
            int key = field_len(req + at, bytes - at);
            if (key < 1 || bytes - at <= (unsigned)key + 1) return 0;
            unsigned value_start = at + key + 1;
            int width = field_len(req + value_start, bytes - value_start);
            unsigned value;
            if (width < 0 || !number_field(req + value_start, width, &value)) return 0;
            if (field_eq(req + at, key, "blksize")) block = value;
            else if (field_eq(req + at, key, "seek")) seek = value;
            else if (field_eq(req + at, key, "rsize")) take = value;
            else if (field_eq(req + at, key, "timeoutms")) timeout = value;
            else if (field_eq(req + at, key, "wsize")) window = value;
            else if (field_eq(req + at, key, "tsize")) { has_size = 1; size_option = value; }
            at = value_start + width + 1;
        }

        if (block < 8 || seek > image || (take && take > image - seek) ||
            (writing && (seek || (has_size && size_option > sizeof(server_check))))) return 0;
        *origin = TFTP_TRANSFER_PORT;
        transfer.client = src;
        transfer.writing = writing;
        transfer.image = check ? server_check : wlan_dsp_blob;
        if (writing) check_bytes = 0;
        transfer.block_bytes = block > TFTP_MAX_BLOCK ? TFTP_MAX_BLOCK : block;
        transfer.offset = seek;
        transfer.remaining = take ? take : image - seek;
        if (wlan) {
            log_value("modem: TFTP negotiated WLAN block ", transfer.block_bytes);
            log_value("modem: TFTP requested WLAN bytes ", take);
            log_value("modem: TFTP requested WLAN window ", window);
        }
        transfer.block = 1;
        transfer.window = window ? (window > 10 ? 10 : window) : 1;
        if (writing) transfer.window = 1;
        transfer.acknowledged = 0;
        transfer.sent = 0;
        transfer.started = 0;
        transfer.active = 1;
        transfer.oack = bytes > (unsigned)(4 + filename + mode);
        log_value(writing ? "modem: TFTP accepting server check " : "modem: TFTP send bytes ", transfer.remaining);
        if (!transfer.oack) {
            if (!writing) {
                transfer.started = 1;
                return 0;
            }
            response[0] = 0; response[1] = 4; response[2] = 0; response[3] = 0;
            return 4;
        }

        response[0] = 0;
        response[1] = 6;
        unsigned count = 2;
        write_field(response, &count, "blksize", transfer.block_bytes);
        write_field(response, &count, "timeoutms", timeout ? timeout : 1000);
        if (has_size) write_field(response, &count, "tsize", writing ? size_option : image);
        if (window) write_field(response, &count, "wsize", transfer.window);
        if (take) write_field(response, &count, "rsize", take);
        if (seek) write_field(response, &count, "seek", seek);
        return count;
    }

    if (dst != TFTP_TRANSFER_PORT || src != transfer.client || bytes < 4) return 0;
    unsigned block = (unsigned)req[2] << 8 | req[3];
    if (transfer.writing && req[1] == 3) {
        unsigned count = bytes - 4;
        if (count > transfer.block_bytes || count > sizeof(server_check) - check_bytes) return 0;
        if (block == transfer.block && transfer.active) {
            for (unsigned i = 0; i < count; ++i) server_check[check_bytes+i] = req[4+i];
            check_bytes += count;
            transfer.block++;
            if (count < transfer.block_bytes) {
                transfer.active = 0;
                log_value("modem: TFTP server check completed, bytes ", check_bytes);
            }
        } else if (block != transfer.block - 1 || !block) {
            return 0;
        }
        response[0] = 0; response[1] = 4; response[2] = block >> 8; response[3] = block;
        return 4;
    }
    return 0;
}
