#include "violet_gpu.h"
#ifdef GAME_FRAME_HEADER
#include GAME_FRAME_HEADER
#else
#include "arrakis.h"
#endif
#ifndef GAME_LABEL
#define GAME_LABEL "Arrakis"
#endif
#include <stdio.h>
#include <errno.h>
#include <time.h>
static uint64_t microtime(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000 + t.tv_nsec / 1000;
}
static uint64_t record_us, queue_us, write_us, draw_us, sent, sends, present_us;

#include <string.h>
#include <unistd.h>
#include <sys/ioctl.h>
extern const unsigned char program_start[], program_end[];
extern int violet_play_bind_gpu(int, uint32_t);
extern int violet_play_error_reason(void);
static int fd = -1, initialized;
static uint32_t target;
static unsigned frames;
int mesh_upload(int gpu, uint32_t dst, uint32_t address, const void *data, uint32_t bytes) {
    struct {
        uint32_t target, addr, len, reserved;
        uint64_t src;
    } req = {dst, address, bytes, 0, (uintptr_t)data};
    uint64_t start = microtime();
    int result = ioctl(gpu, 0xc018568cUL, &req);
    if (address) {
        write_us += microtime() - start;
        sent += bytes;
        sends++;
    }
    if (result < 0)
        fprintf(stderr, "Mesh upload %x %u errno %d\n", address, bytes, errno);
    return result;
}
int mesh_submit(int gpu, uint32_t dst, uint32_t *fence, uint32_t *sample) {
    struct {
        uint32_t target, pipeline, push[16], fence, sample;
    } req = {dst, 6};
    uint64_t start = microtime();
    int result = ioctl(gpu, 0xc050568aUL, &req);
    draw_us += microtime() - start;
    if (result < 0)
        fprintf(stderr, "Mesh submit errno %d\n", errno);
    *fence = req.fence;
    *sample = req.sample;
    return result;
}
static int mesh_init(void) {
    if (!initialized) {
        if (ar_init() != 0)
            return -1;
        initialized = 1;
    }
    if (fd < 0)
        fd = violet_gpu_open();
    if (fd < 0)
        return -1;
    // Open maps a busy target pool to ENOMEM. Yield during a foreground
    // handoff while the previous owner finishes its fence and releases it.
    for (unsigned attempt = 0; ; attempt++) {
        if (violet_gpu_create_target(fd, AR_WIDTH, AR_HEIGHT, 2, &target) == 0)
            break;
        if (errno != ENOMEM || attempt == 8)
            return -1;
        struct timespec delay = {0, 16000000};
        nanosleep(&delay, NULL);
    }
    uint32_t n = program_end - program_start;
    if (mesh_upload(fd, target, 0, program_start, n) < 0)
        return -1;
    struct {
        char magic[8];
        uint32_t bytes, reserved;
    } header = {{'V', 'K', 'M', '4', 'A', '6', '1', '0'}, n, 0};
    struct {
        uint32_t target, len;
        uint64_t ptr;
    } req = {target, sizeof(header), (uintptr_t)&header};
    if (ioctl(fd, 0xc010568bUL, &req) < 0)
        return -1;
    fprintf(stderr, GAME_LABEL " loaded Vulkan %ux%u target %u\n", AR_WIDTH, AR_HEIGHT, target);
    return violet_play_bind_gpu(fd, target);
}
#if defined(VIOLET_PACKET_QUEUE)
#include "packet_submission.h"
#elif defined(VIOLET_PIPELINE)
#include "submission.h"
#endif
// Wait for the most recent scheduled presentation before sampling a frame.
int arrakis_vulkan_drain(void) {
#if defined(VIOLET_PACKET_QUEUE)
    if(packet_ready>=0)return -1;
    return packet_started?vf_drain(&packet_queue):0;
#elif defined(VIOLET_PIPELINE)
    if (ready) return -1;
    return started ? drain() : 0;
#else
    return 0;
#endif
}
void arrakis_vulkan_release(void) {
#if defined(VIOLET_PACKET_QUEUE)
    packet_stop();
#elif defined(VIOLET_PIPELINE)
    stop_worker();
#endif
    violet_play_bind_gpu(-1, 0);
    if (target && violet_gpu_destroy(fd, target) < 0)
        fprintf(stderr, "Mesh release errno %d\n", errno);
    target = 0;
    if (fd >= 0)
        close(fd);
    fd = -1;
}
#ifdef VIOLET_PACKET_QUEUE
int arrakis_vulkan_set_latency(int enabled){
    if(enabled!=0&&enabled!=1){errno=EINVAL;return -1;}
    if(packet_reserved>=0||packet_ready>=0){errno=EBUSY;return -1;}
    packet_latency=enabled;return 0;
}
int arrakis_vulkan_wait_capacity(void){
    // Reserving a producer slot must work before the first scene upload.
    // The renderer is initialized by frame(), after simulation has produced
    // its first world. A canceled reservation therefore needs no GPU target.
    if(packet_start()||packet_ready>=0)return -1;
    if(packet_reserved>=0)return 0;
    unsigned slot;if(vf_acquire(&packet_queue,&slot))return -1;
    packet_reserved=(int)slot;
    if(packet_input_window(slot)){vf_cancel_preparing(&packet_queue,slot);packet_reserved=-1;return -1;}return 0;
}
int arrakis_vulkan_input_sampled(void){
    if(!packet_started||packet_reserved<0){errno=EINVAL;return -1;}
    pthread_mutex_lock(&packet_queue.lock);packet_queue.slots[packet_reserved].timing.input_sampled=microtime();pthread_mutex_unlock(&packet_queue.lock);return 0;
}
int arrakis_vulkan_cancel_capacity(void){
    if(packet_reserved<0)return 0;
    int result=vf_cancel_preparing(&packet_queue,(unsigned)packet_reserved);if(!result)packet_reserved=-1;return result;
}
#endif
int arrakis_vulkan_frame(const ArFrame *frame) {
    if (!target && mesh_init() != 0) {
        fprintf(stderr, "Mesh init errno %d\n", errno);
        arrakis_vulkan_release();
        return -1;
    }
#if defined(VIOLET_PACKET_QUEUE)
    if(packet_start()||packet_ready>=0)return -1;
    unsigned slot;
    if(packet_reserved>=0){slot=(unsigned)packet_reserved;packet_reserved=-1;}
    else if(vf_acquire(&packet_queue,&slot))return -1;
    pthread_mutex_lock(&packet_queue.lock);packet_queue.slots[slot].timing.record_begin=microtime();pthread_mutex_unlock(&packet_queue.lock);
    if(arrakis_record_game(frame)){vf_abort(&packet_queue,slot);return -1;}
    if(vf_seal(&packet_queue,slot))return -1;
    pthread_mutex_lock(&packet_queue.lock);
    VioletFrameTiming timing=packet_queue.slots[slot].timing;pthread_mutex_unlock(&packet_queue.lock);
    if(timing.input_sampled&&timing.seal_end>=timing.input_sampled){
        uint64_t sample=timing.seal_end-timing.input_sampled;if(sample>100000)sample=100000;
        packet_preparation_us=(7*packet_preparation_us+sample)/8;
    }
    packet_ready=(int)slot;return 0;
}
#else
#ifdef VIOLET_PIPELINE
    if (start_worker() || ready || drain()) return -1;
#endif
    uint64_t start = microtime();
    if (arrakis_record_game(frame))
        return -1;
    uint64_t recorded = microtime();
    record_us += recorded - start;
#ifdef VIOLET_PIPELINE
    ready = 1;
    return 0;
}
static int submit_cached(void) {
    uint64_t recorded = microtime();
#endif
    if (ar_submit(NULL, 0)) {
        fprintf(stderr, "Mesh queue failed %d\n", violet_play_error_reason());
        return -1;
    }
    queue_us += microtime() - recorded;
    if (frames++ == 0)
        fprintf(stderr, GAME_LABEL " Vulkan first frame complete\n");
    return 0;
}
#endif
int arrakis_vulkan_present(unsigned safe_y) {
#if defined(VIOLET_PACKET_QUEUE)
    if(!packet_started||packet_ready<0){errno=EINVAL;return -1;}
    unsigned slot=(unsigned)packet_ready;
    if(vf_schedule(&packet_queue,slot,safe_y))return -1;
    pthread_mutex_lock(&packet_queue.lock);
    packet_last_generation=packet_queue.slots[slot].timing.generation;
    packet_last_sequence=packet_queue.slots[slot].timing.sequence;
    pthread_mutex_unlock(&packet_queue.lock);
    packet_ready=-1;return 0;
}
#else
#ifdef VIOLET_PIPELINE
    return schedule(safe_y);
}
static int present_cached(unsigned safe_y) {
#endif
    uint64_t start = microtime();
    // A scanout buffer can still be on its way to the panel. Keep the
    // rendered target intact and present it when a surface becomes free.
    int result;
    unsigned retries = 0;
    for (;;) {
        result = violet_gpu_present(fd, target, safe_y, AR_HEIGHT);
        if (result >= 0 || errno != EAGAIN || microtime() - start >= 34000) break;
        retries++;
        struct timespec pause = {0,500000};
        nanosleep(&pause, NULL);
    }
    if (result < 0) fprintf(stderr, "GPU present failed errno=%d retries=%u\n",errno,retries);
    present_us += microtime() - start;
    if (frames % 60 == 0) {
        fprintf(stderr,
                "mesh avg60 us record=%u compare=%u write=%u draw=%u present=%u kb=%u sends=%u bytes=%u\n",
                (unsigned)(record_us / 60), (unsigned)((queue_us - write_us - draw_us) / 60),
                (unsigned)(write_us / 60), (unsigned)(draw_us / 60), (unsigned)(present_us / 60),
                (unsigned)(sent / 60 / 1024), (unsigned)(sends / 60), (unsigned)(sent / 60));
        record_us = queue_us = write_us = draw_us = present_us = sent = sends = 0;
    }
    return result;
}
#endif
