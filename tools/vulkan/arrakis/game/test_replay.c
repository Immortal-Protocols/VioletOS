// Link this with the native --hud renderer on the host. Each frame is
// submitted once incrementally, then again with all HUD rows invalidated.
#define TEST_PHONE
#define VIOLET_GPU_MOCK
#include "build/source/phone.c"
#include "bridge.h"

static uint8_t partial[AR_RGBA_BYTES], full[AR_RGBA_BYTES];
static unsigned frames, no_damage;
int arrakis_vulkan_present(unsigned safe_y) {
    assert(safe_y == 72);
    return 0;
}
void arrakis_vulkan_release(void) {}
int arrakis_vulkan_frame(const ArFrame *f) {
    ArGameRect rects[2];
    no_damage += !arrakis_game_hud_damage(rects);
    assert(!arrakis_record_game(f) && !ar_submit(partial, sizeof partial));
    ++ar_hud_generation;
    assert(!arrakis_record_game(f) && !ar_submit(full, sizeof full));
    if (memcmp(partial, full, sizeof full)) {
        fprintf(stderr, "Full and incremental draws disagree at frame %u\n", frames);
        abort();
    }
    ++frames;
    return 0;
}
static void step_frames(int count) {
    for (int k = 0; k < count; k++) {
        advance(1.f / 60);
        releaseDrag(1.f / 60);
        assert(gpu_submit_and_present(72));
    }
}
int main(void) {
    size(720, 1528);
    boot(1, 0);
    assert(gpu_init(720, 1528));
    sceneScale(1.f);
    assert(!ar_init());
    step_frames(4);
    menuAction(PRIMARY);
    step_frames(174);
    pauseGame();
    step_frames(5);
    event((Event){0, 7, 0, 0, 0, 2});
    assert(!gpu_st.target);
    event((Event){0, 7, 0, 0, 0, 1});
    assert(gpu_st.target);
    step_frames(3);
    begin(1);
    step_frames(6);
    event((Event){0, 1, 0, 360, 1230, 0});
    event((Event){0, 2, 0, 510, 1230, 0});
    step_frames(24);
    assert(heading > .1f && finger > .5f);
    event((Event){0, 2, 0, 244, 1400, 0});
    step_frames(28);
    assert(held && finger < -.5f);
    event((Event){0, 3, 0, 244, 1400, 0});
    step_frames(28);
    assert(!pressed && !held && leap > 0);
    gpu_shutdown();
    assert(!ar_close());
    assert(no_damage);
    printf("Matched %u native 720x1528 Vulkan frame pairs (%u unchanged HUDs)\n", frames,
           no_damage);
}
