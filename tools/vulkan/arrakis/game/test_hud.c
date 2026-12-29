#define TEST_PHONE
#define VIOLET_GPU_MOCK
#include "build/source/phone.c"
#include "bridge.h"
static unsigned char previous[AR_HUD_BYTES];
static unsigned frames,fail_next,last_damage,empty_frames;
static unsigned long long total_dirty;
int arrakis_vulkan_present(unsigned y){return 0;}
void arrakis_vulkan_release(void){}
int arrakis_vulkan_frame(const ArFrame*f){
 ArGameRect damage[2];unsigned n=arrakis_game_hud_damage(damage),bytes=0;
 for(unsigned i=0;i<n;i++){assert(damage[i].x==0&&damage[i].w==720&&damage[i].y+damage[i].h<=1528);bytes+=damage[i].w*damage[i].h*4;}
 for(unsigned y=0;y<1528;y++){
  unsigned half=y/764;int visible=gpu_st.hud_has_pixels[half]&&y>=(unsigned)gpu_st.hud_prev_y0[half]&&y<(unsigned)gpu_st.hud_prev_y1[half];
  if(visible){assert(gpu_st.tex_hud[half]);assert(!memcmp(f->hud+y*2880,ar_res[gpu_st.tex_hud[half]].data+(y%764)*2880,2880));}
  else for(unsigned x=0;x<2880;x++)assert(!f->hud[y*2880+x]);
  if(memcmp(f->hud+y*2880,previous+y*2880,2880)){int found=0;for(unsigned i=0;i<n;i++)found|=y>=damage[i].y&&y<damage[i].y+damage[i].h;assert(found);}
 }
 memcpy(previous,f->hud,AR_HUD_BYTES);frames++;total_dirty+=bytes;if(!bytes)empty_frames++;last_damage=bytes;
 if(fail_next){fail_next=0;return -1;}return 0;
}
static void draw(void){assert(gpu_submit_and_present(72));}
int main(void){size(720,1528);boot(1,0);assert(gpu_init(720,1528));sceneScale(1.f);advance(1.f/60);draw();assert(last_damage==AR_HUD_BYTES);draw();assert(last_damage==0);
 menuAction(PRIMARY);for(unsigned i=0;i<90;i++){advance(1.f/60);draw();}
 event((Event){0,1,0,360,1100,0});event((Event){0,2,0,510,1150,0});advance(1.f/60);draw();event((Event){0,3,0,510,1150,0});
 pauseGame();advance(1.f/60);draw();
 // Original source omits hidden half draws; verify stale resource pixels stay masked.
 int was=gpu_st.hud_has_pixels[1];gpu_st.hud_has_pixels[1]=0;draw();gpu_st.hud_has_pixels[1]=was;draw();
 // Dirty damage persists when backend rejects a frame, even without another source upload.
 ar_hud_first=1;fail_next=1;assert(!gpu_submit_and_present(72));assert(last_damage==AR_HUD_BYTES);draw();assert(last_damage==AR_HUD_BYTES);draw();assert(last_damage==0);
 unsigned epoch=arrakis_game_hud_epoch();event((Event){0,7,0,0,0,2});assert(arrakis_game_hud_epoch()>epoch);event((Event){0,7,0,0,0,1});advance(1.f/60);draw();assert(last_damage==AR_HUD_BYTES);gpu_shutdown();
 printf("PASS %u frames exact visible HUD bytes, damage coverage, hidden-row erasure, retry and lifecycle; %u unchanged HUD frames\n",frames,empty_frames);printf("HUD damage bytes %llu versus full-frame baseline %llu\n",total_dirty,(unsigned long long)frames*AR_HUD_BYTES);return 0;}
