/* Live spinning 3D smooth-shaded RGB triangle rendered on Adreno 610 through
 * standard Linux drm/msm (/dev/dri/renderD128) and presented to /dev/violet/screen. */
#include <fcntl.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

enum {
    W = 720,
    H = 1600,
    PIXELS = W * H,
    RT_BYTES = (PIXELS * 4 + 4095) & ~4095,
    SCREEN_IOC_GET_INFO = 0x5601,
    SCREEN_IOC_WAIT_VSYNC = 0x5604,
    MSM_PIPE_3D0 = 1,
    MSM_PARAM_GPU_ID = 0x01,
    MSM_PARAM_GMEM_SIZE = 0x02,
    MSM_PARAM_CHIP_ID = 0x03,
    MSM_PARAM_MAX_FREQ = 0x04,
    MSM_PARAM_TIMESTAMP = 0x05,
    MSM_INFO_GET_OFFSET = 0,
    MSM_INFO_GET_IOVA = 1,
    MSM_PREP_READ = 0x01,
    MSM_SUBMIT_BO_READ = 0x0001,
    MSM_SUBMIT_BO_WRITE = 0x0002,
    MSM_SUBMIT_CMD_BUF = 0x0001,
};

#define DRM_IOC(dir, nr, sz) (((unsigned long)(dir) << 30) | ((unsigned long)(sz) << 16) | ((unsigned long)'d' << 8) | (nr))
#define DRM_IOCTL_VERSION            DRM_IOC(3, 0x00, sizeof(struct drm_version))
#define DRM_IOCTL_GEM_CLOSE          DRM_IOC(1, 0x09, sizeof(struct drm_gem_close))
#define DRM_IOCTL_MSM_GET_PARAM      DRM_IOC(3, 0x40, sizeof(struct drm_msm_param))
#define DRM_IOCTL_MSM_GEM_NEW        DRM_IOC(3, 0x42, sizeof(struct drm_msm_gem_new))
#define DRM_IOCTL_MSM_GEM_INFO       DRM_IOC(3, 0x43, sizeof(struct drm_msm_gem_info))
#define DRM_IOCTL_MSM_GEM_CPU_PREP   DRM_IOC(1, 0x44, sizeof(struct drm_msm_gem_cpu_prep))
#define DRM_IOCTL_MSM_GEM_CPU_FINI   DRM_IOC(1, 0x45, sizeof(struct drm_msm_gem_cpu_fini))
#define DRM_IOCTL_MSM_GEM_SUBMIT     DRM_IOC(3, 0x46, sizeof(struct drm_msm_gem_submit))
#define DRM_IOCTL_MSM_WAIT_FENCE     DRM_IOC(1, 0x47, sizeof(struct drm_msm_wait_fence))
#define DRM_IOCTL_MSM_SUBMITQUEUE_NEW DRM_IOC(3, 0x4a, sizeof(struct drm_msm_submitqueue))
#define DRM_IOCTL_VIOLET_PRESENT     DRM_IOC(1, 0x7f, sizeof(struct drm_violet_present))

struct drm_msm_timespec { int64_t tv_sec, tv_nsec; };
struct drm_violet_present { uint32_t handle, y, h, flags; };
struct drm_version {
    int32_t major, minor, patch;
    uint32_t _pad;
    uint64_t name_len, name, date_len, date, desc_len, desc;
};
struct drm_gem_close { uint32_t handle, pad; };
struct drm_msm_param { uint32_t pipe, param; uint64_t value; };
struct drm_msm_gem_new { uint64_t size; uint32_t flags, handle; };
struct drm_msm_gem_info { uint32_t handle, info; uint64_t value; };
struct drm_msm_gem_cpu_prep { uint32_t handle, op; struct drm_msm_timespec timeout; };
struct drm_msm_gem_cpu_fini { uint32_t handle; };
struct drm_msm_gem_submit_bo { uint32_t flags, handle; uint64_t presumed; };
struct drm_msm_gem_submit_cmd { uint32_t type, submit_idx, submit_offset, size, pad, nr_relocs; uint64_t relocs; };
struct drm_msm_gem_submit { uint32_t flags, fence, nr_bos, nr_cmds; uint64_t bos, cmds; int32_t fence_fd; uint32_t queueid; };
struct drm_msm_wait_fence { uint32_t fence, flags; struct drm_msm_timespec timeout; uint32_t queueid, pad; };
struct drm_msm_submitqueue { uint32_t flags, prio, id, pad; };

static inline uint32_t parity(uint32_t v) { return ((uint32_t)__builtin_popcount(v) ^ 1u) & 1u; }
static inline uint32_t pkt4(uint32_t reg, uint32_t cnt) {
    return (4u << 28) | (parity(reg) << 27) | ((reg & 0x3ffffu) << 8) | (parity(cnt) << 7) | (cnt & 0x7fu);
}
static inline uint32_t pkt7(uint32_t op, uint32_t cnt) {
    return (7u << 28) | (parity(op) << 23) | ((op & 0x7fu) << 16) | (parity(cnt) << 15) | (cnt & 0x7fffu);
}
static inline uint32_t f2u(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }

static uint32_t *ib_p;
static inline void emit(uint32_t w) { *ib_p++ = w; }
static void emit_z(uint32_t reg, uint32_t n) { emit(pkt4(reg, n)); while (n--) emit(0); }

static uint64_t now_us(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000ull + (uint64_t)ts.tv_nsec / 1000ull;
}

static struct drm_msm_timespec deadline_s(int secs) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (struct drm_msm_timespec){ ts.tv_sec + secs, ts.tv_nsec };
}

struct bo { uint32_t handle; uint64_t iova; size_t size; uint8_t *ptr; };

static struct bo alloc_bo(int fd, size_t size) {
    struct drm_msm_gem_new req = { .size = size };
    if (ioctl(fd, DRM_IOCTL_MSM_GEM_NEW, &req) != 0) { perror("GEM_NEW"); exit(1); }
    struct drm_msm_gem_info gi = { .handle = req.handle, .info = MSM_INFO_GET_IOVA };
    struct drm_msm_gem_info go = { .handle = req.handle, .info = MSM_INFO_GET_OFFSET };
    if (ioctl(fd, DRM_IOCTL_MSM_GEM_INFO, &gi) != 0 || ioctl(fd, DRM_IOCTL_MSM_GEM_INFO, &go) != 0) {
        perror("GEM_INFO"); exit(1);
    }
    uint8_t *p = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)go.value);
    if (p == MAP_FAILED) { perror("mmap bo"); exit(1); }
    return (struct bo){ req.handle, gi.value, size, p };
}

static uint32_t build_ib1(uint32_t *dst, uint32_t vs, uint32_t fs, uint32_t vb, uint32_t ts, uint32_t rt) {
    ib_p = dst;
    const uint32_t br = ((uint32_t)(H - 1) << 16) | (uint32_t)(W - 1);

    /* 1. A2D solid clear RT -> dark slate 0xFF14151A. */
    emit(pkt7(0x63, 1)); emit(0);
    emit(pkt7(0x65, 1)); emit(12);
    emit(pkt7(0x26, 0));
    emit(pkt4(0x08e07, 1)); emit(0x01000001u);
    emit(pkt4(0x08400, 7)); emit(0x00f03080u); emit(0); emit(W - 1); emit(0); emit(H - 1); emit(0); emit(br);
    emit(pkt4(0x08c00, 2)); emit(0x00f03080u); emit(0);
    emit(pkt4(0x0acc0, 1)); emit(0x0000f180u);
    emit(pkt4(0x08c2c, 4)); emit(0x14); emit(0x15); emit(0x1a); emit(0xff);
    emit(pkt4(0x08c17, 4)); emit(0x00000430u); emit(rt); emit(0); emit((W * 4) >> 6);
    emit(pkt7(0x2c, 1)); emit(3);
    emit(pkt7(0x46, 4)); emit(0x1d); emit(ts); emit(0); emit(1);
    emit(pkt7(0x26, 0));

    /* 2. A610 3D sysmem direct-render state (byte-exact with verified Phase B1). */
    emit(pkt7(0x65, 1)); emit(1);
    emit(pkt7(0x26, 0));
    emit(pkt4(0x0bb08, 1)); emit(0x000fffffu);
    emit(pkt7(0x26, 0));
    emit(pkt4(0x08e07, 1)); emit(0x01000001u);

    emit(pkt7(0x43, 3)); emit(0x00040000u); emit(0); emit(0);
    for (uint32_t t = 0; t < 3; t++) { emit(pkt7(0x55, 3)); emit(0); emit(0); emit(t << 20); }
    emit(pkt7(0x1d, 1)); emit(0);
    emit(pkt7(0x23, 1)); emit(1);
    emit(pkt7(0x64, 1)); emit(1);

    emit_z(0x08600, 1); emit_z(0x09600, 1); emit_z(0x09602, 1); emit_z(0x09e72, 1);
    emit_z(0x0ae00, 1); emit_z(0x0ae03, 2);
    emit(pkt4(0x0ae0f, 1)); emit(0x3f);
    emit_z(0x0b600, 1);
    emit(pkt4(0x0b605, 1)); emit(0x44);
    emit(pkt4(0x0be00, 2)); emit(0x80); emit(0);
    emit_z(0x0be04, 1);
    emit(pkt7(0x26, 0));

    emit_z(0x08094, 1); emit_z(0x08098, 1); emit_z(0x08872, 6); emit_z(0x08880, 7);
    emit_z(0x088d5, 1); emit_z(0x08900, 6); emit_z(0x08100, 2); emit_z(0x08103, 5); emit_z(0x08109, 2);
    emit_z(0x0a83b, 1); emit_z(0x0a863, 1); emit_z(0x0a894, 1); emit_z(0x0a9bb, 1);
    emit_z(0x0b801, 3); emit_z(0x0a801, 1); emit_z(0x0a81e, 4); emit_z(0x0a825, 1);
    emit_z(0x0a981, 1); emit_z(0x0a985, 4); emit_z(0x0a9a8, 2);
    emit(pkt4(0x0ab00, 1)); emit(0x5);
    emit_z(0x0ab20, 1); emit_z(0x0b982, 1); emit_z(0x0bb11, 1); emit_z(0x0b180, 4);
    emit(pkt4(0x0b300, 4)); emit(0); emit(0x4); emit(0); emit(0);
    emit(pkt4(0x0b309, 1)); emit(0xa2);

    /* VS */
    emit(pkt4(0x0a800, 1)); emit(0x00100100u);
    emit(pkt4(0x0a802, 2)); emit(0x2); emit(0x0f000f04u);
    emit(pkt4(0x0a813, 1)); emit(0x0400);
    emit(pkt4(0x0a81b, 3)); emit(0); emit(vs); emit(0);
    emit(pkt4(0x0a823, 2)); emit(0x100); emit(1);
    emit(pkt4(0x0b800, 1)); emit(0x100);

    /* FS */
    emit(pkt4(0x0a980, 1)); emit(0x81400100u);
    emit(pkt4(0x0a982, 3)); emit(0); emit(fs); emit(0);
    emit(pkt4(0x0a989, 6)); emit(0); emit(0); emit(0xf); emit(0xfcfcfc00u); emit(1); emit(4);
    emit(pkt4(0x0a996, 1)); emit(0x30);
    emit(pkt4(0x0a99e, 1)); emit(0);
    emit(pkt4(0x0ab04, 2)); emit(0x100); emit(1);
    emit(pkt4(0x0b980, 1)); emit(2);
    emit(pkt4(0x0b983, 4)); emit(0xfcfcfcfcu); emit(0xfcfcfc00u); emit(0xfcfcfcfcu); emit(0xfcfcfcfcu);
    emit(pkt4(0x0bb10, 1)); emit(0x100);

    /* Preload VS + FS */
    emit(pkt7(0x32, 3)); emit(0x00620000u); emit(vs); emit(0);
    emit(pkt7(0x34, 3)); emit(0x00720000u); emit(fs); emit(0);

    /* VFD */
    emit(pkt4(0x0a000, 10));
    emit(0x00000202u); emit(0xfcfcfcfcu); emit(0xfcfcfcfcu); emit(0xfcfcfcfcu); emit(0xfcfcfcfcu);
    emit(0xfcfcfcfcu); emit(0); emit(0); emit(0); emit(3);
    emit(pkt4(0x0a00e, 6)); emit(0); emit(0); emit(vb); emit(0); emit(96); emit(32);
    for (uint32_t i = 1; i < 32; i++) emit_z(0x0a010 + i * 4, 4);
    emit(pkt4(0x0a090, 4)); emit(0x88200000u); emit(0); emit(0x88200200u); emit(0);
    emit(pkt4(0x0a0d0, 2)); emit(0x0f); emit(0x4f);

    /* VPC + PC */
    emit(pkt4(0x09101, 1)); emit(0x00ffff00u);
    emit(pkt4(0x09104, 1)); emit(0x00ffffffu);
    emit_z(0x09107, 2); emit_z(0x09200, 16); emit_z(0x09210, 2);
    emit(pkt4(0x09212, 4)); emit(0xfffffff0u); emit(0xffffffffu); emit(0xffffffffu); emit(0xffffffffu);
    emit_z(0x09236, 1); emit_z(0x09300, 1);
    emit(pkt4(0x09301, 7)); emit(0x00ff0408u); emit(0); emit(0); emit(0xff01ff04u); emit(0); emit(0); emit(0);
    emit(pkt4(0x09311, 1)); emit(0x00ffff00u);
    emit(pkt4(0x09314, 1)); emit(0x00ffffffu);
    emit_z(0x09806, 1); emit_z(0x09808, 1); emit_z(0x0980a, 1); emit_z(0x09980, 2);
    emit(pkt4(0x09b00, 5)); emit(0); emit(8); emit(0); emit(0); emit(0);
    emit_z(0x09b06, 2);

    /* GRAS */
    emit_z(0x08000, 2);
    emit(pkt4(0x08005, 2)); emit(1); emit(0);
    emit(pkt4(0x08010, 6)); emit(f2u(360.f)); emit(f2u(360.f)); emit(f2u(800.f)); emit(f2u(800.f)); emit(0); emit(f2u(1.f));
    emit(pkt4(0x08070, 2)); emit(0); emit(f2u(1.f));
    emit_z(0x08090, 1); emit_z(0x08099, 1); emit_z(0x0809b, 1);
    emit(pkt4(0x080a0, 4)); emit(2); emit(0x00c00000u); emit(0); emit(4);
    emit_z(0x080af, 1);
    emit(pkt4(0x080b0, 2)); emit(0); emit(br);
    emit(pkt4(0x080d0, 2)); emit(0); emit(br);
    emit(pkt4(0x080f0, 2)); emit(0); emit(br);
    emit(pkt4(0x08110, 1)); emit(2);

    /* RB + MRT0 */
    emit(pkt4(0x08800, 4)); emit(0x00c00000u); emit(0x10); emit(0); emit(4);
    emit(pkt4(0x08809, 9)); emit(0x0401); emit(0); emit(0); emit(1); emit(0xf); emit(0); emit(0); emit(0); emit(0x10);
    emit_z(0x08818, 7);
    emit(pkt4(0x08864, 2)); emit(0); emit(0xffff0000u);
    emit_z(0x08870, 2); emit_z(0x08890, 1); emit_z(0x08898, 1); emit_z(0x088f0, 1);
    emit(pkt4(0x08820, 8));
    emit(0x0780); emit(0); emit(0x2030); emit((W * 4) >> 6); emit((PIXELS * 4) >> 6); emit(rt); emit(0); emit(0);

    /* Draw 3-vertex RGB triangle */
    emit(pkt7(0x38, 3)); emit(0x84); emit(1); emit(3);
    return (uint32_t)(ib_p - dst);
}

static void write_vb(void *dst, float theta) {
    static const float col[3][4] = {
        {1.f, 0.f, 0.f, 1.f}, {0.f, 1.f, 0.f, 1.f}, {0.f, 0.f, 1.f, 1.f}
    };
    const float rx = 0.78f, ry = rx * ((float)W / (float)H);
    float v[24];
    for (int i = 0; i < 3; i++) {
        float a = theta + (float)i * (2.0943951f) - 1.5707963f;
        v[i * 8 + 0] = rx * cosf(a);
        v[i * 8 + 1] = ry * sinf(a);
        v[i * 8 + 2] = 0.f;
        v[i * 8 + 3] = 1.f;
        memcpy(&v[i * 8 + 4], col[i], 16);
    }
    memcpy(dst, v, sizeof(v));
}

int main(void) {
    int gfd = open("/dev/dri/renderD128", O_RDWR);
    if (gfd < 0) { perror("open /dev/dri/renderD128"); return 1; }

    char drv[16] = {0}, date[16] = {0}, desc[32] = {0};
    struct drm_version ver = {
        .name_len = sizeof(drv) - 1, .name = (uintptr_t)drv,
        .date_len = sizeof(date) - 1, .date = (uintptr_t)date,
        .desc_len = sizeof(desc) - 1, .desc = (uintptr_t)desc,
    };
    if (ioctl(gfd, DRM_IOCTL_VERSION, &ver) != 0) { perror("VERSION"); return 1; }
    printf("gputest: drm driver='%s' v%d.%d.%d\n", drv, ver.major, ver.minor, ver.patch);

    struct drm_msm_param p_chip = { .pipe = MSM_PIPE_3D0, .param = MSM_PARAM_CHIP_ID };
    struct drm_msm_param p_gid  = { .pipe = MSM_PIPE_3D0, .param = MSM_PARAM_GPU_ID };
    struct drm_msm_param p_gmem = { .pipe = MSM_PIPE_3D0, .param = MSM_PARAM_GMEM_SIZE };
    struct drm_msm_param p_freq = { .pipe = MSM_PIPE_3D0, .param = MSM_PARAM_MAX_FREQ };
    struct drm_msm_param p_ts   = { .pipe = MSM_PIPE_3D0, .param = MSM_PARAM_TIMESTAMP };
    ioctl(gfd, DRM_IOCTL_MSM_GET_PARAM, &p_chip);
    ioctl(gfd, DRM_IOCTL_MSM_GET_PARAM, &p_gid);
    ioctl(gfd, DRM_IOCTL_MSM_GET_PARAM, &p_gmem);
    ioctl(gfd, DRM_IOCTL_MSM_GET_PARAM, &p_freq);
    ioctl(gfd, DRM_IOCTL_MSM_GET_PARAM, &p_ts);
    printf("gputest: chip_id=0x%llx gpu_id=%llu gmem=%llu KiB max_freq=%llu MHz ts=0x%llx\n",
           (unsigned long long)p_chip.value, (unsigned long long)p_gid.value,
           (unsigned long long)(p_gmem.value / 1024), (unsigned long long)(p_freq.value / 1000000),
           (unsigned long long)p_ts.value);
    if (p_chip.value != 0x06010001ull) { fprintf(stderr, "unexpected chip_id\n"); return 1; }

    struct drm_msm_submitqueue sq = {0};
    ioctl(gfd, DRM_IOCTL_MSM_SUBMITQUEUE_NEW, &sq);

    int sfd = open("/dev/violet/screen", O_RDWR);
    if (sfd < 0) { perror("open /dev/violet/screen"); return 1; }
    int efd = open("/dev/violet/events", O_RDONLY | O_NONBLOCK);

    struct bo shader_vb = alloc_bo(gfd, 4096);
    struct bo ib1 = alloc_bo(gfd, 16384);
    struct bo rt = alloc_bo(gfd, RT_BYTES);
    printf("gputest: BOs shader_vb=0x%llx ib1=0x%llx rt=0x%llx (%u KiB) [zero-copy A2D present]\n",
           (unsigned long long)shader_vb.iova, (unsigned long long)ib1.iova,
           (unsigned long long)rt.iova, (unsigned)(RT_BYTES / 1024));
    fflush(stdout);

    static const uint32_t ir3_vs[8] = { 0x00000000u, 0x03000000u };
    static const uint32_t ir3_fs[16] = {
        0x00002000u, 0x47308b04u,
        0x00000000u, 0x00000500u,
        0x00000000u, 0x03000000u,
    };
    memset(shader_vb.ptr, 0, 512);
    memcpy(shader_vb.ptr, ir3_vs, sizeof(ir3_vs));
    memcpy(shader_vb.ptr + 0x80, ir3_fs, sizeof(ir3_fs));

    uint32_t ib_dwords = build_ib1(
        (uint32_t *)ib1.ptr,
        (uint32_t)shader_vb.iova, (uint32_t)(shader_vb.iova + 0x80),
        (uint32_t)(shader_vb.iova + 0x100), (uint32_t)(shader_vb.iova + 0x200),
        (uint32_t)rt.iova);

    struct drm_msm_gem_submit_bo bos[3] = {
        { MSM_SUBMIT_BO_READ,  shader_vb.handle, shader_vb.iova },
        { MSM_SUBMIT_BO_READ,  ib1.handle,       ib1.iova },
        { MSM_SUBMIT_BO_WRITE, rt.handle,        rt.iova },
    };
    struct drm_msm_gem_submit_cmd cmd = {
        .type = MSM_SUBMIT_CMD_BUF, .submit_idx = 1, .submit_offset = 0, .size = ib_dwords * 4,
    };

    float theta = 0.f;
    uint64_t frame = 0, win_t0 = now_us(), win_frames = 0, win_gpu_us = 0, win_pres_us = 0;
    uint32_t center_px = 0, bg_px = 0;

    for (;;) {
        uint64_t f0 = now_us();
        write_vb(shader_vb.ptr + 0x100, theta);
        struct drm_msm_gem_cpu_fini fini = { shader_vb.handle };
        ioctl(gfd, DRM_IOCTL_MSM_GEM_CPU_FINI, &fini);

        struct drm_msm_gem_submit sub = {
            .flags = MSM_PIPE_3D0, .nr_bos = 3, .nr_cmds = 1,
            .bos = (uintptr_t)bos, .cmds = (uintptr_t)&cmd, .fence_fd = -1, .queueid = sq.id,
        };
        uint64_t g0 = now_us();
        if (ioctl(gfd, DRM_IOCTL_MSM_GEM_SUBMIT, &sub) != 0) { perror("GEM_SUBMIT"); return 1; }
        struct drm_msm_wait_fence wf = { .fence = sub.fence, .timeout = deadline_s(2), .queueid = sq.id };
        if (ioctl(gfd, DRM_IOCTL_MSM_WAIT_FENCE, &wf) != 0) { perror("WAIT_FENCE"); return 1; }
        uint64_t gpu_us = now_us() - g0;

        /* Verify exact pixel values once on frame 0 via CPU_PREP(READ). */
        if (frame == 0) {
            struct drm_msm_gem_cpu_prep prep = { .handle = rt.handle, .op = MSM_PREP_READ, .timeout = deadline_s(2) };
            if (ioctl(gfd, DRM_IOCTL_MSM_GEM_CPU_PREP, &prep) == 0) {
                center_px = ((const uint32_t *)rt.ptr)[800 * W + 360];
                bg_px = ((const uint32_t *)rt.ptr)[10 * W + 10];
            }
        }

        /* Zero-copy A2D GPU present: rt_bo -> Open back surface -> Display A2D scanout! */
        uint64_t p0 = now_us();
        struct drm_violet_present vp = { .handle = rt.handle, .y = 0, .h = H, .flags = 0 };
        if (ioctl(gfd, DRM_IOCTL_VIOLET_PRESENT, &vp) != 0) { perror("VIOLET_PRESENT"); return 1; }
        uint64_t pres_us = now_us() - p0;

        win_frames++;
        win_gpu_us += gpu_us;
        win_pres_us += pres_us;
        if (frame == 0 || frame == 1 || frame == 10 || win_frames >= 60) {
            uint64_t dt = now_us() - win_t0;
            double fps = dt ? (double)win_frames * 1e6 / (double)dt : 0.0;
            double frame_ms = (double)(now_us() - f0) / 1000.0;
            printf("gputest: frame=%llu fence=%u theta=%.2f gpu_us=%llu pres_us=%llu frame_ms=%.1f fps=%.1f center=0x%08x bg=0x%08x\n",
                   (unsigned long long)frame, sub.fence, (double)theta,
                   (unsigned long long)(win_gpu_us / win_frames),
                   (unsigned long long)(win_pres_us / win_frames),
                   frame_ms, fps, center_px, bg_px);
            fflush(stdout);
            if (win_frames >= 60) { win_t0 = now_us(); win_frames = 0; win_gpu_us = 0; win_pres_us = 0; }
        }

        if (efd >= 0) {
            uint8_t ev[24];
            while (read(efd, ev, sizeof(ev)) == (ssize_t)sizeof(ev)) {
                uint16_t kind;
                int32_t y;
                memcpy(&kind, ev + 8, 2);
                memcpy(&y, ev + 16, 4);
                if (kind == 1 && y < 160) {
                    int sy = open("/dev/violet/sys", O_RDWR);
                    if (sy >= 0) { (void)write(sy, "home\n", 5); close(sy); }
                }
            }
        }

        /* Pace cleanly to 60 Hz VSync so CPU stays cool and touch/USB stay responsive. */
        uint32_t vsync[4] = {0};
        (void)ioctl(sfd, SCREEN_IOC_WAIT_VSYNC, vsync);

        frame++;
        theta += 0.04f;
        if (theta >= 6.2831853f) theta -= 6.2831853f;
    }
    return 0;
}
