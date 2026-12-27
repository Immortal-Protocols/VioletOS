/* CPU-only measurements of real game scene preparation and Vulkan adapter.
 * Does not submit or emulate GPU work. */
#define TEST_PHONE
#define VIOLET_GPU_MOCK
#include "build/timing-tests/vulkan/phone.c"
#include "bridge.h"
#include <inttypes.h>
static uint64_t checksum=0;
int arrakis_vulkan_frame(const ArFrame*f){checksum+=f->opaque_count+f->alpha_count+f->additive_count;return 0;}
int arrakis_vulkan_present(unsigned y){return 0;}
void arrakis_vulkan_release(void){}
static uint64_t digest(const void*p,size_t n){const unsigned char*b=p;uint64_t h=1469598103934665603ull;for(size_t i=0;i<n;i++)h=(h^b[i])*1099511628211ull;return h;}
int main(void){size(720,1528);boot(1,0);assert(gpu_init(720,1528));sceneScale(1.f);menuAction(PRIMARY);
 uint64_t sim=0,bridge=0,frames_digest=0;unsigned frames=300;
 for(unsigned i=0;i<frames;i++){
  if(i==60){event((Event){0,1,0,348,1107,0});event((Event){0,2,0,510,1108,0});}
  if(i==90)event((Event){0,3,0,510,1108,0});
  if(i==150){pauseGame();}if(i==165)menuAction(PRIMARY);
  uint64_t t=gpu_clock_us();advance(1.f/60);releaseDrag(1.f/60);uint64_t after=gpu_clock_us();assert(gpu_submit_and_present(72));uint64_t end=gpu_clock_us();sim+=after-t;bridge+=end-after;
#ifdef AR_BRIDGE_HASH_FRAMES
  frames_digest=(frames_digest^digest(&ar_game_frame,sizeof ar_game_frame))*1099511628211ull;
#endif
 }
 printf("{\"fast\":%d,\"frames\":%u,\"simulation_us\":%"PRIu64",\"adapter_us\":%"PRIu64",\"counts_checksum\":%"PRIu64",\"frames_digest\":\"%016"PRIx64"\",\"final_frame_digest\":\"%016"PRIx64"\"}\n",AR_BRIDGE_FAST,frames,sim,bridge,checksum,frames_digest,digest(&ar_game_frame,sizeof ar_game_frame));gpu_shutdown();return 0;}
