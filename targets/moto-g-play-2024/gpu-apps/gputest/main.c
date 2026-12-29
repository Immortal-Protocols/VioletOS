#define _POSIX_C_SOURCE 200809L
/* Live spinning lit + textured 3D cube & RGB triangle rendered on Adreno 610
 * through the hardened VioletOS 3D GPU C-ABI v1 (/dev/violet/gpu). */
#include <fcntl.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <time.h>
#include <unistd.h>

#include "../../../../apps/lib/violet/include/violet_gpu.h"

enum {
    W = 720,
    H = 1600,
    SCREEN_IOC_WAIT_VSYNC = 0x5604,
};

static uint64_t now_us(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ull + (uint64_t)ts.tv_nsec / 1000ull;
}

static void mat4_identity(float m[16]) {
    memset(m, 0, 16 * sizeof(float));
    m[0] = m[5] = m[10] = m[15] = 1.f;
}

static void mat4_mul(float out[16], const float a[16], const float b[16]) {
    float r[16];
    for (int c = 0; c < 4; c++) {
        for (int row = 0; row < 4; row++) {
            r[c * 4 + row] =
                a[0 * 4 + row] * b[c * 4 + 0] +
                a[1 * 4 + row] * b[c * 4 + 1] +
                a[2 * 4 + row] * b[c * 4 + 2] +
                a[3 * 4 + row] * b[c * 4 + 3];
        }
    }
    memcpy(out, r, sizeof(r));
}

static void mat4_perspective(float m[16], float fov_y, float aspect, float zn, float zf) {
    float f = 1.f / tanf(fov_y * 0.5f);
    float nf = 1.f / (zn - zf);
    memset(m, 0, 16 * sizeof(float));
    m[0] = f / aspect;
    m[5] = -f; /* Y-down screen viewport -> world +Y up */
    m[10] = (zf + zn) * nf;
    m[11] = -1.f;
    m[14] = 2.f * zf * zn * nf;
}

static void mat4_translate(float m[16], float x, float y, float z) {
    mat4_identity(m);
    m[12] = x; m[13] = y; m[14] = z;
}

static void mat4_rotate_y(float m[16], float a) {
    float c = cosf(a), s = sinf(a);
    mat4_identity(m);
    m[0] = c;  m[2] = -s;
    m[8] = s;  m[10] = c;
}

static void mat4_rotate_x(float m[16], float a) {
    float c = cosf(a), s = sinf(a);
    mat4_identity(m);
    m[5] = c;  m[6] = s;
    m[9] = -s; m[10] = c;
}

static void build_cube(struct violet_gpu_lit_vertex v[24], uint16_t idx[36]) {
    struct face { float n[3]; float p[4][3]; float c[4]; };
    static const struct face faces[6] = {
        { { 0, 0, 1}, {{-1,-1, 1},{ 1,-1, 1},{ 1, 1, 1},{-1, 1, 1}}, {0.40f, 0.92f, 1.00f, 1.f} },
        { { 0, 0,-1}, {{ 1,-1,-1},{-1,-1,-1},{-1, 1,-1},{ 1, 1,-1}}, {0.72f, 0.44f, 1.00f, 1.f} },
        { { 1, 0, 0}, {{ 1,-1, 1},{ 1,-1,-1},{ 1, 1,-1},{ 1, 1, 1}}, {1.00f, 0.35f, 0.68f, 1.f} },
        { {-1, 0, 0}, {{-1,-1,-1},{-1,-1, 1},{-1, 1, 1},{-1, 1,-1}}, {0.38f, 1.00f, 0.62f, 1.f} },
        { { 0, 1, 0}, {{-1, 1, 1},{ 1, 1, 1},{ 1, 1,-1},{-1, 1,-1}}, {1.00f, 0.84f, 0.32f, 1.f} },
        { { 0,-1, 0}, {{-1,-1,-1},{ 1,-1,-1},{ 1,-1, 1},{-1,-1, 1}}, {0.32f, 0.56f, 1.00f, 1.f} },
    };
    static const float uvs[4][2] = { {0, 1}, {1, 1}, {1, 0}, {0, 0} };
    for (int f = 0; f < 6; f++) {
        for (int j = 0; j < 4; j++) {
            struct violet_gpu_lit_vertex *o = &v[f * 4 + j];
            memcpy(o->pos, faces[f].p[j], 12);
            memcpy(o->norm, faces[f].n, 12);
            memcpy(o->uv, uvs[j], 8);
            memcpy(o->color, faces[f].c, 16);
        }
        uint16_t b = (uint16_t)(f * 4);
        idx[f * 6 + 0] = b + 0; idx[f * 6 + 1] = b + 1; idx[f * 6 + 2] = b + 2;
        idx[f * 6 + 3] = b + 0; idx[f * 6 + 4] = b + 2; idx[f * 6 + 5] = b + 3;
    }
}

static void build_checker_tex(uint8_t *rgba, uint32_t dim) {
    for (uint32_t y = 0; y < dim; y++) {
        for (uint32_t x = 0; x < dim; x++) {
            int chk = ((x >> 3) ^ (y >> 3)) & 1;
            int border = (x < 2 || y < 2 || x >= dim - 2 || y >= dim - 2);
            uint8_t v = border ? 255 : (chk ? 235 : 155);
            uint32_t o = (y * dim + x) * 4;
            rgba[o + 0] = v;
            rgba[o + 1] = v;
            rgba[o + 2] = v;
            rgba[o + 3] = 255;
        }
    }
}

int main(void) {
    int gfd = violet_gpu_open();
    if (gfd < 0) { perror("open /dev/violet/gpu"); return 1; }

    struct violet_gpu_caps caps;
    if (violet_gpu_get_caps(gfd, &caps) != 0) { perror("VIOLET_GPU_IOC_GET_CAPS"); return 1; }
    printf("gputest: abi_ver=%u chip_id=0x%08x max_tex=%u pool=%u KiB features=0x%x\n",
           caps.abi_ver, caps.chip_id, caps.max_tex_dim, caps.pool_total_bytes / 1024u, caps.features);
    fflush(stdout);
    if (caps.abi_ver != VIOLET_GPU_ABI_VERSION) {
        fprintf(stderr, "gputest: unexpected ABI version %u\n", caps.abi_ver);
        return 1;
    }

    int sfd = open("/dev/violet/screen", O_RDWR);
    int efd = open("/dev/violet/events", O_RDONLY | O_NONBLOCK);

    uint32_t target = 0;
    if (violet_gpu_create_target(gfd, W, H, VIOLET_GPU_TARGET_HAS_DEPTH, &target) != 0) {
        perror("create_target"); return 1;
    }

    struct violet_gpu_lit_vertex cube_v[24];
    uint16_t cube_i[36];
    build_cube(cube_v, cube_i);

    uint32_t vb = 0, ib = 0, tri_vb = 0, tex = 0, pitch = 0;
    if (violet_gpu_create_buf(gfd, sizeof(cube_v), VIOLET_GPU_BUF_VERTEX, &vb) != 0 ||
        violet_gpu_upload_buf(gfd, vb, 0, cube_v, sizeof(cube_v)) != 0 ||
        violet_gpu_create_buf(gfd, sizeof(cube_i), VIOLET_GPU_BUF_INDEX, &ib) != 0 ||
        violet_gpu_upload_buf(gfd, ib, 0, cube_i, sizeof(cube_i)) != 0) {
        perror("cube buffers"); return 1;
    }

    static const struct violet_gpu_color_vertex tri_v[3] = {
        { { 0.0f,  0.55f, 0.0f}, 0.f, {1.f, 0.15f, 0.35f, 0.85f} },
        { {-0.55f,-0.45f, 0.0f}, 0.f, {0.15f, 1.f, 0.55f, 0.85f} },
        { { 0.55f,-0.45f, 0.0f}, 0.f, {0.25f, 0.55f, 1.f, 0.85f} },
    };
    if (violet_gpu_create_buf(gfd, sizeof(tri_v), VIOLET_GPU_BUF_VERTEX, &tri_vb) != 0 ||
        violet_gpu_upload_buf(gfd, tri_vb, 0, tri_v, sizeof(tri_v)) != 0) {
        perror("tri buffer"); return 1;
    }

    uint8_t tex_rgba[64 * 64 * 4];
    build_checker_tex(tex_rgba, 64);
    if (violet_gpu_create_tex(gfd, 64, 64, 0, &tex, &pitch) != 0 ||
        violet_gpu_upload_tex(gfd, tex, 0, 64, 64 * 4, tex_rgba) != 0) {
        perror("checker texture"); return 1;
    }

    float proj[16], view[16], vp[16];
    mat4_perspective(proj, 1.05f, (float)W / (float)H, 0.2f, 40.f);
    mat4_translate(view, 0.f, 0.f, -5.2f);
    mat4_mul(vp, proj, view);

    uint8_t stream[4096];
    float theta = 0.f;
    uint64_t frame = 0, win_t0 = now_us(), win_frames = 0, win_gpu_us = 0, win_pres_us = 0;
    int focused = 1;

    for (;;) {
        if (efd >= 0) {
            uint8_t ev[24];
            while (read(efd, ev, sizeof(ev)) == (ssize_t)sizeof(ev)) {
                uint16_t kind;
                int32_t y, val;
                memcpy(&kind, ev + 8, 2);
                memcpy(&y, ev + 16, 4);
                memcpy(&val, ev + 20, 4);
                if (kind == 1 && y < 160) {
                    int sy = open("/dev/violet/sys", O_RDWR);
                    if (sy >= 0) { (void)write(sy, "home\n", 5); close(sy); }
                } else if (kind == 7) { /* LIFECYCLE */
                    if (val == 3) { /* QUIT */
                        if (target) violet_gpu_destroy(gfd, target);
                        return 0;
                    } else if (val == 2 || val == 4) { /* FOCUS_LOST / LOW_MEMORY */
                        if (val == 2) focused = 0;
                        if (target) {
                            violet_gpu_destroy(gfd, target);
                            target = 0;
                        }
                    } else if (val == 1) { /* FOCUS_GAINED */
                        focused = 1;
                    }
                }
            }
        }
        if (!focused) {
            struct timespec ts = { 0, 25000000L };
            nanosleep(&ts, NULL);
            continue;
        }
        if (!target) {
            if (violet_gpu_create_target(gfd, W, H, VIOLET_GPU_TARGET_HAS_DEPTH, &target) != 0) {
                struct timespec ts = { 0, 50000000L };
                nanosleep(&ts, NULL);
                continue;
            }
        }

        uint64_t f0 = now_us();
        float rx[16], ry[16], model[16], mvp[16];
        mat4_rotate_x(rx, theta * 0.7f);
        mat4_rotate_y(ry, theta);
        mat4_mul(model, ry, rx);
        mat4_mul(mvp, vp, model);

        struct violet_gpu_uniforms u;
        memset(&u, 0, sizeof(u));
        memcpy(u.mvp, mvp, sizeof(mvp));
        memcpy(u.model, model, sizeof(model));
        u.light_dir[0] = 0.45f; u.light_dir[1] = 0.78f; u.light_dir[2] = 0.43f;
        u.light_color[0] = 1.0f; u.light_color[1] = 0.96f; u.light_color[2] = 0.90f;
        u.ambient_color[0] = 0.22f; u.ambient_color[1] = 0.24f; u.ambient_color[2] = 0.30f; u.ambient_color[3] = 1.0f;

        struct violet_gpu_pass_builder pb;
        violet_gpu_pass_begin(&pb, stream, sizeof(stream),
                              VIOLET_GPU_CLEAR_COLOR | VIOLET_GPU_CLEAR_DEPTH,
                              0xFF101320u, 1.0f);
        violet_gpu_pass_viewport(&pb, 0, 0, W, H);
        violet_gpu_pass_scissor(&pb, 0, 0, W, H);
        violet_gpu_pass_pipeline(&pb, VIOLET_GPU_PIPE_LIT_MESH,
                                 VIOLET_GPU_STATE_DEPTH_TEST | VIOLET_GPU_STATE_DEPTH_WRITE | VIOLET_GPU_STATE_CULL_BACK);
        violet_gpu_pass_uniforms(&pb, &u);
        violet_gpu_pass_bind_tex(&pb, tex, VIOLET_GPU_SAMPLER_LINEAR | VIOLET_GPU_SAMPLER_REPEAT);
        violet_gpu_pass_bind_vb(&pb, vb, 0, sizeof(struct violet_gpu_lit_vertex));
        violet_gpu_pass_bind_ib(&pb, ib, 0, VIOLET_GPU_INDEX_U16);
        violet_gpu_pass_draw_indexed(&pb, 0, 36, 0);

        /* Orbiting translucent RGB triangle behind/around cube. */
        float tri_tr[16], tri_m[16], tri_mvp[16];
        mat4_translate(tri_tr, 0.f, -2.1f, 0.f);
        mat4_rotate_y(ry, -theta * 1.4f);
        mat4_mul(tri_m, tri_tr, ry);
        mat4_mul(tri_mvp, vp, tri_m);
        memcpy(u.mvp, tri_mvp, sizeof(tri_mvp));
        memcpy(u.model, tri_m, sizeof(tri_m));
        violet_gpu_pass_pipeline(&pb, VIOLET_GPU_PIPE_UNLIT_COLOR,
                                 VIOLET_GPU_STATE_DEPTH_TEST | VIOLET_GPU_STATE_BLEND_ALPHA);
        violet_gpu_pass_uniforms(&pb, &u);
        violet_gpu_pass_bind_vb(&pb, tri_vb, 0, sizeof(struct violet_gpu_color_vertex));
        violet_gpu_pass_draw(&pb, 0, 3);

        uint32_t fence = 0, gpu_us = 0;
        if (violet_gpu_submit_pass(gfd, target, stream, pb.len, &fence, &gpu_us) != 0) {
            perror("submit_pass"); return 1;
        }
        uint64_t p0 = now_us();
        if (violet_gpu_present(gfd, target, 0, H) != 0) {
            perror("present"); return 1;
        }
        uint64_t pres_us = now_us() - p0;

        win_frames++;
        win_gpu_us += gpu_us;
        win_pres_us += pres_us;
        if (frame == 0 || frame == 1 || frame == 10 || win_frames >= 60) {
            uint64_t dt = now_us() - win_t0;
            double fps = dt ? (double)win_frames * 1e6 / (double)dt : 0.0;
            double frame_ms = (double)(now_us() - f0) / 1000.0;
            struct violet_gpu_stats st;
            violet_gpu_get_stats(gfd, &st);
            printf("gputest: frame=%llu fence=%u gpu_us=%llu pres_us=%llu frame_ms=%.1f fps=%.1f passes=%llu resets=%u faults=%u\n",
                   (unsigned long long)frame, fence,
                   (unsigned long long)(win_gpu_us / win_frames),
                   (unsigned long long)(win_pres_us / win_frames),
                   frame_ms, fps, (unsigned long long)st.passes, st.resets, st.faults);
            fflush(stdout);
            if (win_frames >= 60) { win_t0 = now_us(); win_frames = 0; win_gpu_us = 0; win_pres_us = 0; }
        }

        if (sfd >= 0) {
            uint32_t vsync[4] = {0};
            (void)ioctl(sfd, SCREEN_IOC_WAIT_VSYNC, vsync);
        }

        frame++;
        theta += 0.03f;
        if (theta >= 6.2831853f) theta -= 6.2831853f;
    }
    return 0;
}
