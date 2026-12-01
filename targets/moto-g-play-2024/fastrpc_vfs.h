/* Freestanding FastRPC reverse-RPC (apps_remotectl + apps_std) VFS for fogona ADSP sensors. */
#ifndef FOGONA_FASTRPC_VFS_H
#define FOGONA_FASTRPC_VFS_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum {
    FASTRPC_HANDLE_REMOTECTL = 0u,
    FASTRPC_HANDLE_APPS_STD  = 0x1001u,
    FASTRPC_HANDLE_APPS_MEM  = 0x1002u,
    FASTRPC_HANDLE_ADSPMSGD  = 0x1003u,
};

enum {
    FASTRPC_MAX_ARGS      = 8u,
    FASTRPC_MAX_FILES     = 96u,
    FASTRPC_MAX_DIRS      = 8u,
    FASTRPC_MAX_RAM_FILES = 256u,
    FASTRPC_MAX_RAM_DIRS  = 32u,
    FASTRPC_MAX_ENV       = 8u,
    FASTRPC_MAX_FREE_EXT  = 32u,
    FASTRPC_PATH_CAP      = 112u,
};

struct fastrpc_free_ext {
    uint32_t off;
    uint32_t len;
};

struct fastrpc_arg {
    uint8_t *pv;
    const uint8_t *in_pv;
    uint32_t len;
};

struct fastrpc_ram_file {
    uint32_t path_off;
    uint32_t arena_off;
    uint32_t size;
    uint32_t cap;
    uint16_t path_cap;
    uint8_t used;
};

struct fastrpc_ram_dir {
    uint32_t path_off;
    uint8_t used;
};

struct fastrpc_open_file {
    uint8_t used;
    uint8_t writable;
    int16_t rom_idx;
    int16_t ram_idx;
    uint32_t pos;
    uint8_t eof;
};

struct fastrpc_open_dir {
    uint8_t used;
    char path[FASTRPC_PATH_CAP];
    uint16_t rom_cursor;
    uint16_t ram_cursor;
    uint16_t rdir_cursor;
    uint8_t dot_stage;
};

struct fastrpc_env_entry {
    uint8_t used;
    char key[32];
    char val[96];
};

struct fastrpc_vfs {
    volatile uint8_t *arena;
    uint32_t arena_cap;
    uint32_t arena_used;
    uint32_t next_sin;
    struct fastrpc_open_file files[FASTRPC_MAX_FILES];
    struct fastrpc_open_dir dirs[FASTRPC_MAX_DIRS];
    struct fastrpc_ram_file ram_files[FASTRPC_MAX_RAM_FILES];
    struct fastrpc_ram_dir ram_dirs[FASTRPC_MAX_RAM_DIRS];
    struct fastrpc_env_entry env[FASTRPC_MAX_ENV];
    struct fastrpc_free_ext free_ext[FASTRPC_MAX_FREE_EXT];
    uint32_t free_ext_cnt;
    /* Diagnostic counters for hardware bring-up telemetry. */
    uint32_t rev_calls;
    uint32_t open_calls;
    uint32_t fopen_calls;
    uint32_t fopen_fail;
    uint32_t opendir_calls;
    uint32_t readdir_calls;
    uint32_t fread_calls;
    uint32_t fwrite_calls;
    uint32_t mkdir_calls;
    uint32_t rename_calls;
    uint32_t remove_calls;
    uint32_t unhandled_calls;
    uint32_t last_handle;
    uint32_t last_sc;
    uint32_t last_ret;
    uint32_t last_missing_hash;
    uint32_t open_active;
    uint32_t open_peak;
    uint32_t ram_count;
    uint32_t fail_reason;
    uint32_t fail_sc;
    char fail_tail[20];
    char fail_mode[4];
};

/* Initialize VFS state with caller-supplied byte arena (may be uncached Device RAM). */
void fastrpc_vfs_init(struct fastrpc_vfs *vfs, volatile uint8_t *arena, uint32_t arena_cap);

/* Unpack adsp_listener next2 pra[3] inbufs + outbuf_lens. Returns 0 on success, -1 on bounds error. */
int fastrpc_listener_unpack(const uint8_t *buf, uint32_t len, uint32_t sc,
                            struct fastrpc_arg *in, unsigned *n_in,
                            uint32_t *out_lens, unsigned *n_out);

/* Prepare adsp_listener outbuf[0..n_out-1] slices directly inside outbuf[0..cap). */
int fastrpc_listener_prepare_out(uint8_t *outbuf, uint32_t cap,
                                 const uint32_t *out_lens, unsigned n_out,
                                 struct fastrpc_arg *out, uint32_t *outlen_used);

/* Handle one FastRPC reverse-RPC call and pack response into outbuf. Returns AEE result code. */
int fastrpc_vfs_handle(struct fastrpc_vfs *vfs, uint32_t handle, uint32_t sc,
                       const uint8_t *inbuf, uint32_t inlen,
                       uint8_t *outbuf, uint32_t outcap, uint32_t *outlen_used);

#ifdef __cplusplus
}
#endif

#endif
