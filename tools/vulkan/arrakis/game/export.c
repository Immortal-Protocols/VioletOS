#define TEST_PHONE
#define VIOLET_GPU_MOCK
#include "build/source/phone.c"
#include "bridge.h"
static const char *output;
int arrakis_vulkan_frame(const ArFrame*f){FILE*out=fopen(output,"wb");assert(out);assert(fwrite(f,sizeof *f,1,out)==1);fclose(out);fprintf(stderr,"scene state=%d opaque=%u alpha=%u additive=%u sky_end=%.0f frame_bytes=%zu\n",mode,f->opaque_count,f->alpha_count,f->additive_count,f->sky_end,sizeof *f);return 0;}
int arrakis_vulkan_present(unsigned safe_y){return 0;}
static unsigned release_count;
void arrakis_vulkan_release(void){release_count++;}
static void tick(int n){for(int i=0;i<n;i++){advance(1.f/60);releaseDrag(1.f/60);}}
int main(int argc,char**argv){assert(argc==3);output=argv[2];size(720,1528);boot(1,0);assert(gpu_init(720,1528));sceneScale(1.f);tick(1);
 if(strcmp(argv[1],"cover")){menuAction(PRIMARY);assert(mode==PLAY);tick(30);}
 if(!strcmp(argv[1],"steer")){float before=heading;event((Event){0,1,0,348,1107,0});event((Event){0,2,0,510,1108,0});tick(25);fprintf(stderr,"steer before=%f after=%f finger=%f pressed=%d mode=%d\n",before,heading,finger,pressed,mode);assert(finger>.5f&&pressed&&heading>before+.1f);event((Event){0,3,0,510,1108,0});tick(12);assert(!pressed);}
 if(!strcmp(argv[1],"lifecycle")){unsigned before=release_count;event((Event){0,7,0,0,0,2});assert(!gpu_st.target&&release_count==before+1);event((Event){0,7,0,0,0,1});assert(gpu_st.target);tick(1);fprintf(stderr,"lifecycle release=%u reacquired=1 mode=%d\n",release_count,mode);}
 if(!strcmp(argv[1],"eclipse")){key(2048,1);tick(1);}
 if(!strcmp(argv[1],"pause")){pauseGame();tick(1);}
 assert(gpu_submit_and_present(72));gpu_shutdown();return 0;}
