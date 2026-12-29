#ifndef VIOLET_VULKAN_PLAY_H
#define VIOLET_VULKAN_PLAY_H
#include <stddef.h>
enum {PLAY_WIDTH=192,PLAY_HEIGHT=384,PLAY_BYTES=192*384*4};
/* Trusted fixed shader renderer. API returns 0, error1, or unsupported77.
   init allocates one reusable primary command buffer and fixed target.
   record resets/re-records that buffer with exactly64 bytes of push constants.
   submit waits for completion and copies top-down RGBA8 to caller's buffer. */
int play_init(void);
int play_record(const float push[16]);
/* Submit the recorded frame and wait for its fence, without copying pixels. */
int play_submit_only(void);
int play_submit_readback(void *rgba,size_t bytes);
int play_offline_capture(void);
int play_close(void);
#endif
