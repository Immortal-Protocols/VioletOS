#include <AudioToolbox/AudioToolbox.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <unistd.h>

#define DYLD_INTERPOSE(_replacement, _replacee)                                 \
    __attribute__((used)) static struct {                                       \
        const void *replacement;                                                \
        const void *replacee;                                                   \
    } _interpose_##_replacee __attribute__((section("__DATA,__interpose"))) = { \
        (const void *)(unsigned long)&_replacement,                             \
        (const void *)(unsigned long)&_replacee                                 \
    };

#define LINUX_ARM_O_NONBLOCK 04000
#define VIOLET_AUDIO_IOC_CONFIG 0x5610
/* The Mac plays one app's sound alone: there is nobody to duck. */
#define VIOLET_AUDIO_IOC_DUCK 0x5613

static char g_data_root[PATH_MAX];
static char g_session_root[PATH_MAX];
static int g_has_data = 0;
static int g_has_session = 0;

static void mkdir_p(const char *dir) {
    char tmp[PATH_MAX];
    size_t len = strnlen(dir, sizeof(tmp) - 1);
    if (len == 0) return;
    memcpy(tmp, dir, len);
    tmp[len] = '\0';
    for (char *p = tmp + 1; *p; p++) {
        if (*p == '/') {
            *p = '\0';
            mkdir(tmp, 0755);
            *p = '/';
        }
    }
    mkdir(tmp, 0755);
}

__attribute__((constructor))
static void violet_shim_init(void) {
    const char *d = getenv("VIOLET_HOST_DATA");
    if (d && d[0]) {
        snprintf(g_data_root, sizeof(g_data_root), "%s", d);
        g_has_data = 1;
        char sub[PATH_MAX];
        snprintf(sub, sizeof(sub), "%s/data", g_data_root);
        mkdir_p(sub);
    }
    const char *s = getenv("VIOLET_HOST_SESSION");
    if (s && s[0]) {
        snprintf(g_session_root, sizeof(g_session_root), "%s", s);
        g_has_session = 1;
        char sub[PATH_MAX];
        snprintf(sub, sizeof(sub), "%s/apps", g_session_root);
        mkdir_p(sub);
        snprintf(sub, sizeof(sub), "%s/tmp", g_session_root);
        mkdir_p(sub);
    }
}

static const char *rewrite_path(const char *path, char *buf, size_t cap) {
    if (!path) return path;
    if (g_has_data) {
        if (strcmp(path, "/data") == 0) {
            snprintf(buf, cap, "%s/data", g_data_root);
            return buf;
        }
        if (strncmp(path, "/data/", 6) == 0) {
            snprintf(buf, cap, "%s/data/%s", g_data_root, path + 6);
            return buf;
        }
    }
    if (g_has_session) {
        if (strcmp(path, "/apps") == 0) {
            snprintf(buf, cap, "%s/apps", g_session_root);
            return buf;
        }
        if (strncmp(path, "/apps/", 6) == 0) {
            snprintf(buf, cap, "%s/apps/%s", g_session_root, path + 6);
            return buf;
        }
        if (strncmp(path, "/tmp/.locomo", 12) == 0 ||
            strcmp(path, "/tmp/.agent-screen") == 0) {
            snprintf(buf, cap, "%s/tmp/%s", g_session_root, path + 5);
            return buf;
        }
    }
    return path;
}

// ---------- Virtual /dev/violet/audio -> CoreAudio AudioQueue ----------

#define AUDIO_RING_BYTES (64 * 1024)
#define AUDIO_BUF_BYTES 4096
#define AUDIO_NUM_BUFS 3

typedef struct {
    pthread_mutex_t mu;
    pthread_cond_t cv;
    uint8_t ring[AUDIO_RING_BYTES];
    size_t rpos;
    size_t wpos;
    size_t count;
    int read_fd;
    int write_fd;
    int eof;
    AudioQueueRef aq;
    AudioQueueBufferRef bufs[AUDIO_NUM_BUFS];
    pthread_t reader_thread;
} AudioCtx;

static pthread_mutex_t g_audio_fd_mu = PTHREAD_MUTEX_INITIALIZER;
static int g_audio_fds[16] = {-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1};

static void track_audio_fd(int fd) {
    pthread_mutex_lock(&g_audio_fd_mu);
    for (int i = 0; i < 16; i++) {
        if (g_audio_fds[i] < 0) {
            g_audio_fds[i] = fd;
            break;
        }
    }
    pthread_mutex_unlock(&g_audio_fd_mu);
}

static int is_audio_fd(int fd) {
    int found = 0;
    pthread_mutex_lock(&g_audio_fd_mu);
    for (int i = 0; i < 16; i++) {
        if (g_audio_fds[i] == fd) {
            found = 1;
            break;
        }
    }
    pthread_mutex_unlock(&g_audio_fd_mu);
    return found;
}

static void untrack_audio_fd(int fd) {
    pthread_mutex_lock(&g_audio_fd_mu);
    for (int i = 0; i < 16; i++) {
        if (g_audio_fds[i] == fd) {
            g_audio_fds[i] = -1;
        }
    }
    pthread_mutex_unlock(&g_audio_fd_mu);
}

static void aq_callback(void *userdata, AudioQueueRef aq, AudioQueueBufferRef buf) {
    AudioCtx *ctx = (AudioCtx *)userdata;
    uint8_t *dst = (uint8_t *)buf->mAudioData;
    size_t want = AUDIO_BUF_BYTES;

    pthread_mutex_lock(&ctx->mu);
    size_t take = ctx->count < want ? ctx->count : want;
    if (take > 0) {
        size_t first = AUDIO_RING_BYTES - ctx->rpos;
        if (first > take) first = take;
        memcpy(dst, ctx->ring + ctx->rpos, first);
        if (take > first) {
            memcpy(dst + first, ctx->ring, take - first);
        }
        ctx->rpos = (ctx->rpos + take) % AUDIO_RING_BYTES;
        ctx->count -= take;
        pthread_cond_signal(&ctx->cv);
    }
    int done = ctx->eof && ctx->count == 0;
    pthread_mutex_unlock(&ctx->mu);

    if (take < want) {
        memset(dst + take, 0, want - take);
    }
    buf->mAudioDataByteSize = (UInt32)want;
    if (!done) {
        AudioQueueEnqueueBuffer(aq, buf, 0, NULL);
    }
}

static void *audio_reader_main(void *userdata) {
    AudioCtx *ctx = (AudioCtx *)userdata;
    uint8_t tmp[4096];

    for (;;) {
        pthread_mutex_lock(&ctx->mu);
        while (!ctx->eof && (AUDIO_RING_BYTES - ctx->count) < sizeof(tmp)) {
            pthread_cond_wait(&ctx->cv, &ctx->mu);
        }
        int eof = ctx->eof;
        pthread_mutex_unlock(&ctx->mu);
        if (eof) break;

        ssize_t n = read(ctx->read_fd, tmp, sizeof(tmp));
        if (n < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (n == 0) {
            pthread_mutex_lock(&ctx->mu);
            ctx->eof = 1;
            pthread_mutex_unlock(&ctx->mu);
            break;
        }

        pthread_mutex_lock(&ctx->mu);
        size_t avail = AUDIO_RING_BYTES - ctx->count;
        size_t put = (size_t)n < avail ? (size_t)n : avail;
        size_t first = AUDIO_RING_BYTES - ctx->wpos;
        if (first > put) first = put;
        memcpy(ctx->ring + ctx->wpos, tmp, first);
        if (put > first) {
            memcpy(ctx->ring, tmp + first, put - first);
        }
        ctx->wpos = (ctx->wpos + put) % AUDIO_RING_BYTES;
        ctx->count += put;
        pthread_mutex_unlock(&ctx->mu);
    }

    // Drain remaining ring buffer briefly before teardown.
    for (int i = 0; i < 40; i++) {
        pthread_mutex_lock(&ctx->mu);
        size_t left = ctx->count;
        pthread_mutex_unlock(&ctx->mu);
        if (left == 0) break;
        usleep(15000);
    }

    if (ctx->aq) {
        AudioQueueStop(ctx->aq, true);
        AudioQueueDispose(ctx->aq, true);
    }
    close(ctx->read_fd);
    pthread_mutex_destroy(&ctx->mu);
    pthread_cond_destroy(&ctx->cv);
    free(ctx);
    return NULL;
}

static int open_virtual_audio(int oflag) {
    int fds[2];
    if (pipe(fds) != 0) return -1;

    if (oflag & (O_NONBLOCK | LINUX_ARM_O_NONBLOCK)) {
        int fl = fcntl(fds[1], F_GETFL);
        if (fl >= 0) fcntl(fds[1], F_SETFL, fl | O_NONBLOCK);
    }

    AudioCtx *ctx = (AudioCtx *)calloc(1, sizeof(AudioCtx));
    if (!ctx) {
        close(fds[0]);
        close(fds[1]);
        errno = ENOMEM;
        return -1;
    }
    pthread_mutex_init(&ctx->mu, NULL);
    pthread_cond_init(&ctx->cv, NULL);
    ctx->read_fd = fds[0];
    ctx->write_fd = fds[1];

    AudioStreamBasicDescription fmt = {0};
    fmt.mSampleRate = 48000.0;
    fmt.mFormatID = kAudioFormatLinearPCM;
    fmt.mFormatFlags = kLinearPCMFormatFlagIsSignedInteger | kLinearPCMFormatFlagIsPacked;
    fmt.mBytesPerPacket = 4;
    fmt.mFramesPerPacket = 1;
    fmt.mBytesPerFrame = 4;
    fmt.mChannelsPerFrame = 2;
    fmt.mBitsPerChannel = 16;

    OSStatus st = AudioQueueNewOutput(&fmt, aq_callback, ctx, NULL, NULL, 0, &ctx->aq);
    if (st != noErr || !ctx->aq) {
        close(fds[0]);
        close(fds[1]);
        pthread_mutex_destroy(&ctx->mu);
        pthread_cond_destroy(&ctx->cv);
        free(ctx);
        errno = ENODEV;
        return -1;
    }

    for (int i = 0; i < AUDIO_NUM_BUFS; i++) {
        AudioQueueAllocateBuffer(ctx->aq, AUDIO_BUF_BYTES, &ctx->bufs[i]);
        memset(ctx->bufs[i]->mAudioData, 0, AUDIO_BUF_BYTES);
        ctx->bufs[i]->mAudioDataByteSize = AUDIO_BUF_BYTES;
        AudioQueueEnqueueBuffer(ctx->aq, ctx->bufs[i], 0, NULL);
    }
    AudioQueueStart(ctx->aq, NULL);

    if (pthread_create(&ctx->reader_thread, NULL, audio_reader_main, ctx) == 0) {
        pthread_detach(ctx->reader_thread);
    } else {
        AudioQueueStop(ctx->aq, true);
        AudioQueueDispose(ctx->aq, true);
        close(fds[0]);
        close(fds[1]);
        pthread_mutex_destroy(&ctx->mu);
        pthread_cond_destroy(&ctx->cv);
        free(ctx);
        errno = EAGAIN;
        return -1;
    }

    track_audio_fd(fds[1]);
    return fds[1];
}

// ---------- Interposed syscalls ----------

static int my_open(const char *path, int oflag, ...) {
    mode_t mode = 0;
    if (oflag & O_CREAT) {
        va_list ap;
        va_start(ap, oflag);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    if (path && strcmp(path, "/dev/violet/audio") == 0) {
        return open_virtual_audio(oflag);
    }
    char buf[PATH_MAX];
    return open(rewrite_path(path, buf, sizeof(buf)), oflag, mode);
}

static int my_openat(int fd, const char *path, int oflag, ...) {
    mode_t mode = 0;
    if (oflag & O_CREAT) {
        va_list ap;
        va_start(ap, oflag);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    if (path && strcmp(path, "/dev/violet/audio") == 0) {
        return open_virtual_audio(oflag);
    }
    char buf[PATH_MAX];
    return openat(fd, rewrite_path(path, buf, sizeof(buf)), oflag, mode);
}

static int my_close(int fd) {
    if (is_audio_fd(fd)) {
        untrack_audio_fd(fd);
    }
    return close(fd);
}

static int my_ioctl(int fd, unsigned long request, ...) {
    va_list ap;
    va_start(ap, request);
    void *arg = va_arg(ap, void *);
    va_end(ap);
    if (is_audio_fd(fd) && (request == VIOLET_AUDIO_IOC_CONFIG || request == VIOLET_AUDIO_IOC_DUCK)) {
        return 0;
    }
    return ioctl(fd, request, arg);
}

static int my_stat(const char *path, struct stat *st) {
    char buf[PATH_MAX];
    return stat(rewrite_path(path, buf, sizeof(buf)), st);
}

static int my_lstat(const char *path, struct stat *st) {
    char buf[PATH_MAX];
    return lstat(rewrite_path(path, buf, sizeof(buf)), st);
}

static int my_fstatat(int fd, const char *path, struct stat *st, int flag) {
    char buf[PATH_MAX];
    return fstatat(fd, rewrite_path(path, buf, sizeof(buf)), st, flag);
}

static int my_access(const char *path, int amode) {
    char buf[PATH_MAX];
    return access(rewrite_path(path, buf, sizeof(buf)), amode);
}

static int my_mkdir(const char *path, mode_t mode) {
    char buf[PATH_MAX];
    return mkdir(rewrite_path(path, buf, sizeof(buf)), mode);
}

static int my_rmdir(const char *path) {
    char buf[PATH_MAX];
    return rmdir(rewrite_path(path, buf, sizeof(buf)));
}

static int my_unlink(const char *path) {
    char buf[PATH_MAX];
    return unlink(rewrite_path(path, buf, sizeof(buf)));
}

static int my_unlinkat(int fd, const char *path, int flag) {
    char buf[PATH_MAX];
    return unlinkat(fd, rewrite_path(path, buf, sizeof(buf)), flag);
}

static int my_rename(const char *oldp, const char *newp) {
    char b1[PATH_MAX], b2[PATH_MAX];
    return rename(rewrite_path(oldp, b1, sizeof(b1)), rewrite_path(newp, b2, sizeof(b2)));
}

static int my_renameat(int oldfd, const char *oldp, int newfd, const char *newp) {
    char b1[PATH_MAX], b2[PATH_MAX];
    return renameat(oldfd, rewrite_path(oldp, b1, sizeof(b1)), newfd, rewrite_path(newp, b2, sizeof(b2)));
}

static DIR *my_opendir(const char *path) {
    char buf[PATH_MAX];
    return opendir(rewrite_path(path, buf, sizeof(buf)));
}

DYLD_INTERPOSE(my_open, open)
DYLD_INTERPOSE(my_openat, openat)
DYLD_INTERPOSE(my_close, close)
DYLD_INTERPOSE(my_ioctl, ioctl)
DYLD_INTERPOSE(my_stat, stat)
DYLD_INTERPOSE(my_lstat, lstat)
DYLD_INTERPOSE(my_fstatat, fstatat)
DYLD_INTERPOSE(my_access, access)
DYLD_INTERPOSE(my_mkdir, mkdir)
DYLD_INTERPOSE(my_rmdir, rmdir)
DYLD_INTERPOSE(my_unlink, unlink)
DYLD_INTERPOSE(my_unlinkat, unlinkat)
DYLD_INTERPOSE(my_rename, rename)
DYLD_INTERPOSE(my_renameat, renameat)
DYLD_INTERPOSE(my_opendir, opendir)
