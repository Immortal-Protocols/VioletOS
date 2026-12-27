/* VioletOS 3D GPU C-ABI v1 (/dev/violet/gpu).
 *
 * Canonical structured 3D command-stream & resource interface shared across
 * C, Rust (`violet::gpu`), and Python (`violet_gpu` / `_violet_gpu`).
 *
 * All structs are packed little-endian (`#[repr(C)]`), matching
 * `services/gpu/proto.rs` and `runtime/open/gpu.rs`.
 */
#ifndef VIOLET_GPU_H
#define VIOLET_GPU_H

#include <fcntl.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

#ifdef __cplusplus
extern "C" {
#endif

#define VIOLET_GPU_DEVICE_PATH "/dev/violet/gpu"
#define VIOLET_GPU_ABI_VERSION 1u
#define VIOLET_GPU_PASS_MAGIC  0x56334431u /* "V3D1" */

/* Hard protocol limits (enforced by services/gpu). */
#define VIOLET_GPU_MAX_BUF_BYTES      (8u * 1024u * 1024u)
#define VIOLET_GPU_MAX_TEX_DIM        1024u
#define VIOLET_GPU_MAX_TARGET_W       720u
#define VIOLET_GPU_MAX_TARGET_H       1600u
#define VIOLET_GPU_MAX_DRAWS_PER_PASS 512u
#define VIOLET_GPU_MAX_VERTS_PER_DRAW 196605u
#define VIOLET_GPU_MAX_PASS_STREAM    65536u

/* Caps feature bits (`violet_gpu_caps.features`). */
#define VIOLET_GPU_FEAT_DEPTH             (1u << 0)
#define VIOLET_GPU_FEAT_TEX2D             (1u << 1)
#define VIOLET_GPU_FEAT_INDEXED           (1u << 2)
#define VIOLET_GPU_FEAT_BLEND             (1u << 3)
#define VIOLET_GPU_FEAT_A2D_SCALE_PRESENT (1u << 4)

/* Buffer usage flags (`violet_gpu_create_buf.usage`). */
#define VIOLET_GPU_BUF_VERTEX  (1u << 0)
#define VIOLET_GPU_BUF_INDEX   (1u << 1)
#define VIOLET_GPU_BUF_DYNAMIC (1u << 2)

/* Texture formats (`violet_gpu_create_tex.format`). */
#define VIOLET_GPU_FMT_RGBA8888 0u

/* Render target flags (`violet_gpu_create_target.flags`). */
#define VIOLET_GPU_TARGET_HAS_DEPTH (1u << 0)

/* Pass clear flags (`violet_gpu_pass_header.clear_flags`). */
#define VIOLET_GPU_CLEAR_COLOR (1u << 0)
#define VIOLET_GPU_CLEAR_DEPTH (1u << 1)

/* Built-in pipelines (`CMD_PIPELINE`). */
#define VIOLET_GPU_PIPE_LIT_MESH    0u /* 48 B LitVertex */
#define VIOLET_GPU_PIPE_UNLIT_COLOR 1u /* 32 B ColorVertex */
#define VIOLET_GPU_PIPE_HUD_2D      2u /* 32 B HudVertex */

/* Pipeline state flags (`CMD_PIPELINE`). */
#define VIOLET_GPU_STATE_DEPTH_TEST   (1u << 0)
#define VIOLET_GPU_STATE_DEPTH_WRITE  (1u << 1)
#define VIOLET_GPU_STATE_CULL_BACK    (1u << 2)
#define VIOLET_GPU_STATE_CULL_FRONT   (1u << 3)
#define VIOLET_GPU_STATE_BLEND_ALPHA  (1u << 4)
#define VIOLET_GPU_STATE_BLEND_ADD    (1u << 5)
#define VIOLET_GPU_STATE_DEPTH_LEQUAL (1u << 6)

/* Sampler flags (`CMD_BIND_TEX`). */
#define VIOLET_GPU_SAMPLER_LINEAR (1u << 0)
#define VIOLET_GPU_SAMPLER_REPEAT (1u << 1)

/* Index types (`CMD_BIND_IB`). */
#define VIOLET_GPU_INDEX_U16 0u
#define VIOLET_GPU_INDEX_U32 1u

/* Pass TLV command tags. */
#define VIOLET_GPU_CMD_VIEWPORT     1u
#define VIOLET_GPU_CMD_SCISSOR      2u
#define VIOLET_GPU_CMD_PIPELINE     3u
#define VIOLET_GPU_CMD_UNIFORMS     4u
#define VIOLET_GPU_CMD_BIND_TEX     5u
#define VIOLET_GPU_CMD_BIND_VB      6u
#define VIOLET_GPU_CMD_BIND_IB      7u
#define VIOLET_GPU_CMD_DRAW         8u
#define VIOLET_GPU_CMD_DRAW_INDEXED 9u

/* ---- Ioctl Payload Structs ---- */

struct violet_gpu_caps {
    uint32_t abi_ver;
    uint32_t chip_id;
    uint32_t max_tex_dim;
    uint32_t max_buf_bytes;
    uint32_t pool_total_bytes;
    uint32_t max_draws_per_pass;
    uint32_t features;
    uint32_t _pad;
};

struct violet_gpu_create_buf {
    uint32_t size;
    uint32_t usage;
    uint32_t handle_out;
    uint32_t aligned_size_out;
};

struct violet_gpu_upload_buf {
    uint32_t handle;
    uint32_t dst_off;
    uint32_t len;
    uint32_t _pad;
    uint64_t src_ptr;
};

struct violet_gpu_create_tex {
    uint32_t width;
    uint32_t height;
    uint32_t format;
    uint32_t flags;
    uint32_t handle_out;
    uint32_t pitch_out;
};

struct violet_gpu_upload_tex {
    uint32_t handle;
    uint32_t y;
    uint32_t rows;
    uint32_t src_stride;
    uint64_t src_ptr;
};

struct violet_gpu_create_target {
    uint32_t width;
    uint32_t height;
    uint32_t flags;
    uint32_t handle_out;
};

struct violet_gpu_submit_pass {
    uint32_t target;
    uint32_t stream_len;
    uint32_t flags;
    uint32_t fence_out;
    uint32_t gpu_us_out;
    uint32_t _pad;
    uint64_t stream_ptr;
};

struct violet_gpu_present {
    uint32_t target;
    uint32_t y;
    uint32_t h;
    uint32_t flags;
};

struct violet_gpu_destroy {
    uint32_t handle;
    uint32_t _pad;
};

struct violet_gpu_stats {
    uint64_t passes;
    uint64_t draws;
    uint32_t resets;
    uint32_t faults;
    uint32_t last_us;
    uint32_t max_us;
    uint32_t pool_used;
    uint32_t pool_total;
    uint32_t _pad[2];
};

/* ---- Pass Command Stream & Vertex Layouts ---- */

struct violet_gpu_pass_header {
    uint32_t magic;
    uint32_t clear_flags;
    uint32_t clear_color; /* BGRA8888 (0xAARRGGBB) */
    float    clear_depth;
    uint32_t cmd_count;
    uint32_t _reserved[3];
};

struct violet_gpu_tlv {
    uint16_t tag;
    uint16_t size_bytes;
};

struct violet_gpu_uniforms {
    float mvp[16];           /* col-major 4x4 (c0..c3) */
    float model[16];         /* col-major 4x4 (c4..c7) */
    float light_dir[4];      /* c8: normalized xyz toward light */
    float light_color[4];    /* c9: directional rgb */
    float ambient_color[4];  /* c10: ambient rgb, w=alpha_mul */
    float fog_color[4];      /* c11: fog rgb */
    float fog_params[4];     /* c12: [fog_start, fog_inv_range, 0, 0] */
};

struct violet_gpu_lit_vertex {
    float pos[3];
    float norm[3];
    float uv[2];
    float color[4];
};

struct violet_gpu_color_vertex {
    float pos[3];
    float _pad;
    float color[4];
};

struct violet_gpu_hud_vertex {
    float pos[2];
    float uv[2];
    float color[4];
};

struct violet_gpu_cmd_rect {
    struct violet_gpu_tlv hdr;
    uint32_t x, y, w, h;
};

struct violet_gpu_cmd_pipeline {
    struct violet_gpu_tlv hdr;
    uint32_t pipeline_id;
    uint32_t state_flags;
    uint32_t _pad;
};

struct violet_gpu_cmd_uniforms {
    struct violet_gpu_tlv hdr;
    struct violet_gpu_uniforms u;
};

struct violet_gpu_cmd_bind_tex {
    struct violet_gpu_tlv hdr;
    uint32_t tex_handle;
    uint32_t sampler_flags;
};

struct violet_gpu_cmd_bind_vb {
    struct violet_gpu_tlv hdr;
    uint32_t buf_handle;
    uint32_t offset_bytes;
    uint32_t stride_bytes;
};

struct violet_gpu_cmd_bind_ib {
    struct violet_gpu_tlv hdr;
    uint32_t buf_handle;
    uint32_t offset_bytes;
    uint32_t index_type;
};

struct violet_gpu_cmd_draw {
    struct violet_gpu_tlv hdr;
    uint32_t first_vertex;
    uint32_t vertex_count;
};

struct violet_gpu_cmd_draw_indexed {
    struct violet_gpu_tlv hdr;
    uint32_t first_index;
    uint32_t index_count;
    int32_t  base_vertex;
};

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
_Static_assert(sizeof(struct violet_gpu_caps) == 32, "violet_gpu_caps size");
_Static_assert(sizeof(struct violet_gpu_create_buf) == 16, "violet_gpu_create_buf size");
_Static_assert(sizeof(struct violet_gpu_upload_buf) == 24, "violet_gpu_upload_buf size");
_Static_assert(sizeof(struct violet_gpu_create_tex) == 24, "violet_gpu_create_tex size");
_Static_assert(sizeof(struct violet_gpu_upload_tex) == 24, "violet_gpu_upload_tex size");
_Static_assert(sizeof(struct violet_gpu_create_target) == 16, "violet_gpu_create_target size");
_Static_assert(sizeof(struct violet_gpu_submit_pass) == 32, "violet_gpu_submit_pass size");
_Static_assert(sizeof(struct violet_gpu_present) == 16, "violet_gpu_present size");
_Static_assert(sizeof(struct violet_gpu_destroy) == 8, "violet_gpu_destroy size");
_Static_assert(sizeof(struct violet_gpu_stats) == 48, "violet_gpu_stats size");
_Static_assert(sizeof(struct violet_gpu_pass_header) == 32, "violet_gpu_pass_header size");
_Static_assert(sizeof(struct violet_gpu_uniforms) == 208, "violet_gpu_uniforms size");
_Static_assert(sizeof(struct violet_gpu_lit_vertex) == 48, "violet_gpu_lit_vertex size");
_Static_assert(sizeof(struct violet_gpu_color_vertex) == 32, "violet_gpu_color_vertex size");
_Static_assert(sizeof(struct violet_gpu_hud_vertex) == 32, "violet_gpu_hud_vertex size");
_Static_assert(sizeof(struct violet_gpu_cmd_rect) == 20, "cmd_rect size");
_Static_assert(sizeof(struct violet_gpu_cmd_pipeline) == 16, "cmd_pipeline size");
_Static_assert(sizeof(struct violet_gpu_cmd_uniforms) == 212, "cmd_uniforms size");
_Static_assert(sizeof(struct violet_gpu_cmd_bind_tex) == 12, "cmd_bind_tex size");
_Static_assert(sizeof(struct violet_gpu_cmd_bind_vb) == 16, "cmd_bind_vb size");
_Static_assert(sizeof(struct violet_gpu_cmd_bind_ib) == 16, "cmd_bind_ib size");
_Static_assert(sizeof(struct violet_gpu_cmd_draw) == 12, "cmd_draw size");
_Static_assert(sizeof(struct violet_gpu_cmd_draw_indexed) == 16, "cmd_draw_indexed size");
#endif

/* ---- Linux-Compatible Ioctl Numbers (magic 'V' = 0x56, nr 0x80..0x89) ---- */

#define VIOLET_GPU_IOC(dir, nr, sz) \
    (((unsigned long)(dir) << 30) | ((unsigned long)(sz) << 16) | ((unsigned long)'V' << 8) | (unsigned long)(nr))

#define VIOLET_GPU_IOC_GET_CAPS      VIOLET_GPU_IOC(2, 0x80, sizeof(struct violet_gpu_caps))
#define VIOLET_GPU_IOC_CREATE_BUF    VIOLET_GPU_IOC(3, 0x81, sizeof(struct violet_gpu_create_buf))
#define VIOLET_GPU_IOC_UPLOAD_BUF    VIOLET_GPU_IOC(1, 0x82, sizeof(struct violet_gpu_upload_buf))
#define VIOLET_GPU_IOC_CREATE_TEX    VIOLET_GPU_IOC(3, 0x83, sizeof(struct violet_gpu_create_tex))
#define VIOLET_GPU_IOC_UPLOAD_TEX    VIOLET_GPU_IOC(1, 0x84, sizeof(struct violet_gpu_upload_tex))
#define VIOLET_GPU_IOC_CREATE_TARGET VIOLET_GPU_IOC(3, 0x85, sizeof(struct violet_gpu_create_target))
#define VIOLET_GPU_IOC_SUBMIT_PASS   VIOLET_GPU_IOC(3, 0x86, sizeof(struct violet_gpu_submit_pass))
#define VIOLET_GPU_IOC_PRESENT       VIOLET_GPU_IOC(1, 0x87, sizeof(struct violet_gpu_present))
#define VIOLET_GPU_IOC_DESTROY       VIOLET_GPU_IOC(1, 0x88, sizeof(struct violet_gpu_destroy))
#define VIOLET_GPU_IOC_GET_STATS     VIOLET_GPU_IOC(2, 0x89, sizeof(struct violet_gpu_stats))

/* ---- Inline Helper Wrappers ---- */

static inline int violet_gpu_open(void) {
    return open(VIOLET_GPU_DEVICE_PATH, O_RDWR);
}

static inline int violet_gpu_get_caps(int fd, struct violet_gpu_caps *out) {
    memset(out, 0, sizeof(*out));
    return ioctl(fd, VIOLET_GPU_IOC_GET_CAPS, out);
}

static inline int violet_gpu_create_buf(int fd, uint32_t size, uint32_t usage, uint32_t *handle_out) {
    struct violet_gpu_create_buf req = { size, usage, 0, 0 };
    int rc = ioctl(fd, VIOLET_GPU_IOC_CREATE_BUF, &req);
    if (rc == 0 && handle_out) *handle_out = req.handle_out;
    return rc;
}

static inline int violet_gpu_upload_buf(int fd, uint32_t handle, uint32_t dst_off, const void *src, uint32_t len) {
    struct violet_gpu_upload_buf req = { handle, dst_off, len, 0, (uint64_t)(uintptr_t)src };
    return ioctl(fd, VIOLET_GPU_IOC_UPLOAD_BUF, &req);
}

static inline int violet_gpu_create_tex(int fd, uint32_t w, uint32_t h, uint32_t flags, uint32_t *handle_out, uint32_t *pitch_out) {
    struct violet_gpu_create_tex req = { w, h, VIOLET_GPU_FMT_RGBA8888, flags, 0, 0 };
    int rc = ioctl(fd, VIOLET_GPU_IOC_CREATE_TEX, &req);
    if (rc == 0) {
        if (handle_out) *handle_out = req.handle_out;
        if (pitch_out) *pitch_out = req.pitch_out;
    }
    return rc;
}

static inline int violet_gpu_upload_tex(int fd, uint32_t handle, uint32_t y, uint32_t rows, uint32_t src_stride, const void *src) {
    struct violet_gpu_upload_tex req = { handle, y, rows, src_stride, (uint64_t)(uintptr_t)src };
    return ioctl(fd, VIOLET_GPU_IOC_UPLOAD_TEX, &req);
}

static inline int violet_gpu_create_target(int fd, uint32_t w, uint32_t h, uint32_t flags, uint32_t *handle_out) {
    struct violet_gpu_create_target req = { w, h, flags, 0 };
    int rc = ioctl(fd, VIOLET_GPU_IOC_CREATE_TARGET, &req);
    if (rc == 0 && handle_out) *handle_out = req.handle_out;
    return rc;
}

static inline int violet_gpu_submit_pass(int fd, uint32_t target, const void *stream, uint32_t stream_len, uint32_t *fence_out, uint32_t *gpu_us_out) {
    struct violet_gpu_submit_pass req = { target, stream_len, 0, 0, 0, 0, (uint64_t)(uintptr_t)stream };
    int rc = ioctl(fd, VIOLET_GPU_IOC_SUBMIT_PASS, &req);
    if (rc == 0) {
        if (fence_out) *fence_out = req.fence_out;
        if (gpu_us_out) *gpu_us_out = req.gpu_us_out;
    }
    return rc;
}

static inline int violet_gpu_present(int fd, uint32_t target, uint32_t y, uint32_t h) {
    struct violet_gpu_present req = { target, y, h, 0 };
    return ioctl(fd, VIOLET_GPU_IOC_PRESENT, &req);
}

static inline int violet_gpu_destroy(int fd, uint32_t handle) {
    struct violet_gpu_destroy req = { handle, 0 };
    return ioctl(fd, VIOLET_GPU_IOC_DESTROY, &req);
}

static inline int violet_gpu_get_stats(int fd, struct violet_gpu_stats *out) {
    memset(out, 0, sizeof(*out));
    return ioctl(fd, VIOLET_GPU_IOC_GET_STATS, out);
}

/* ---- Pass Command Stream Builder ---- */

struct violet_gpu_pass_builder {
    uint8_t *buf;
    uint32_t cap;
    uint32_t len;
    int      overflow;
};

static inline void violet_gpu_pass_begin(
    struct violet_gpu_pass_builder *b,
    uint8_t *buf,
    uint32_t cap,
    uint32_t clear_flags,
    uint32_t clear_color,
    float clear_depth
) {
    b->buf = buf;
    b->cap = cap;
    b->len = 0;
    b->overflow = 0;
    if (cap < sizeof(struct violet_gpu_pass_header)) {
        b->overflow = 1;
        return;
    }
    struct violet_gpu_pass_header hdr = {
        VIOLET_GPU_PASS_MAGIC, clear_flags, clear_color, clear_depth, 0, { 0, 0, 0 }
    };
    memcpy(buf, &hdr, sizeof(hdr));
    b->len = (uint32_t)sizeof(hdr);
}

static inline int violet_gpu_pass_emit(struct violet_gpu_pass_builder *b, const void *cmd, uint32_t sz) {
    if (b->overflow || b->len + sz > b->cap) {
        b->overflow = 1;
        return -1;
    }
    memcpy(b->buf + b->len, cmd, sz);
    b->len += sz;
    struct violet_gpu_pass_header *hdr = (struct violet_gpu_pass_header *)b->buf;
    hdr->cmd_count += 1;
    return 0;
}

static inline int violet_gpu_pass_viewport(struct violet_gpu_pass_builder *b, uint32_t x, uint32_t y, uint32_t w, uint32_t h) {
    struct violet_gpu_cmd_rect c = { { VIOLET_GPU_CMD_VIEWPORT, sizeof(c) }, x, y, w, h };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_scissor(struct violet_gpu_pass_builder *b, uint32_t x, uint32_t y, uint32_t w, uint32_t h) {
    struct violet_gpu_cmd_rect c = { { VIOLET_GPU_CMD_SCISSOR, sizeof(c) }, x, y, w, h };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_pipeline(struct violet_gpu_pass_builder *b, uint32_t pipe_id, uint32_t state_flags) {
    struct violet_gpu_cmd_pipeline c = { { VIOLET_GPU_CMD_PIPELINE, sizeof(c) }, pipe_id, state_flags, 0 };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_uniforms(struct violet_gpu_pass_builder *b, const struct violet_gpu_uniforms *u) {
    struct violet_gpu_cmd_uniforms c;
    c.hdr.tag = VIOLET_GPU_CMD_UNIFORMS;
    c.hdr.size_bytes = sizeof(c);
    c.u = *u;
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_bind_tex(struct violet_gpu_pass_builder *b, uint32_t tex_handle, uint32_t sampler_flags) {
    struct violet_gpu_cmd_bind_tex c = { { VIOLET_GPU_CMD_BIND_TEX, sizeof(c) }, tex_handle, sampler_flags };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_bind_vb(struct violet_gpu_pass_builder *b, uint32_t buf_handle, uint32_t offset_bytes, uint32_t stride_bytes) {
    struct violet_gpu_cmd_bind_vb c = { { VIOLET_GPU_CMD_BIND_VB, sizeof(c) }, buf_handle, offset_bytes, stride_bytes };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_bind_ib(struct violet_gpu_pass_builder *b, uint32_t buf_handle, uint32_t offset_bytes, uint32_t index_type) {
    struct violet_gpu_cmd_bind_ib c = { { VIOLET_GPU_CMD_BIND_IB, sizeof(c) }, buf_handle, offset_bytes, index_type };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_draw(struct violet_gpu_pass_builder *b, uint32_t first_vertex, uint32_t vertex_count) {
    struct violet_gpu_cmd_draw c = { { VIOLET_GPU_CMD_DRAW, sizeof(c) }, first_vertex, vertex_count };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

static inline int violet_gpu_pass_draw_indexed(struct violet_gpu_pass_builder *b, uint32_t first_index, uint32_t index_count, int32_t base_vertex) {
    struct violet_gpu_cmd_draw_indexed c = { { VIOLET_GPU_CMD_DRAW_INDEXED, sizeof(c) }, first_index, index_count, base_vertex };
    return violet_gpu_pass_emit(b, &c, sizeof(c));
}

#ifdef __cplusplus
}
#endif

#endif /* VIOLET_GPU_H */
