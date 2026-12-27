/* Signed local AOT app program upload, followed by the existing exact recorder
 * gate. No raw app commands or shader code are submitted through the draw ABI. */
#include <stdint.h>
#include <sys/ioctl.h>
#include <errno.h>
#include <stdio.h>
#include "program.h"
static_assert(sizeof(app_program) <= 65536, "signed program exceeds upload ABI");
static int uploaded_fd = -1;
static uint32_t uploaded_target;
static int app_ioctl(int fd, unsigned long request, void *arg) {
    if (request != 0xc050568aul || !arg) { errno = EINVAL; return -1; }
    const uint32_t *draw = (const uint32_t *)arg;
    if (!draw[0] || draw[1] != 5) { errno = EINVAL; return -1; }
    if (fd != uploaded_fd || draw[0] != uploaded_target) {
        struct Upload { uint32_t target, len; uint64_t addr; } upload = {
            draw[0], sizeof(app_program), (uint64_t)(uintptr_t)app_program
        };
        static_assert(sizeof(upload) == 16, "app program upload ABI");
        if (ioctl(fd, 0xc010568bul, &upload) < 0) {
            fprintf(stderr, "app shader upload failed errno=%d\n", errno);
            return -1;
        }
        uploaded_fd = fd;
        uploaded_target = draw[0];
    }
    return ioctl(fd, request, arg);
}
#ifndef APP_UPLOAD_TEST
#define ioctl app_ioctl
#include "../play-phone/queue_hook.cc"
#undef ioctl
#endif
