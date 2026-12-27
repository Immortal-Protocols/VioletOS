// Run once with ordinary expanded vertices, once with shared mesh corners.
// Stream full-resolution frames to the comparator, including the attack.
#include <unistd.h>
#define TEST_PHONE
#define VIOLET_GPU_MOCK
#include "build/source/phone.c"
#include "bridge.h"
static uint8_t frame_pixels[AR_RGBA_BYTES];
static FILE *frames;
int arrakis_vulkan_present(unsigned y) { assert(y==72); return 0; }
void arrakis_vulkan_release(void) {}
int arrakis_vulkan_frame(const ArFrame *f) {
    assert(!arrakis_record_game(f) && !ar_submit(frame_pixels, sizeof frame_pixels));
    assert(fwrite(frame_pixels, sizeof frame_pixels, 1, frames)==1);
    return 0;
}
int main(void) {
    frames=fdopen(dup(1),"wb");
    assert(frames && dup2(2,1)==1);
    size(720,1528);
    boot(1,0);
    assert(gpu_init(720,1528));
    sceneScale(1.f);
    assert(!ar_init());
    begin(1);
    for(unsigned i=0;i<600;i++){
        advance(1.f/60);
        releaseDrag(1.f/60);
        if(i>=360 && i<480)assert(scene.type==EAT_RIG);
        assert(gpu_submit_and_present(72));
    }
    gpu_shutdown();
    assert(!ar_close());
    return fclose(frames);
}
