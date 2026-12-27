/* Developer experiment: fixed verified Neon Run shader on the GPU service. */
#define _GNU_SOURCE 1
#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <errno.h>
#include <signal.h>
#include <sys/ucontext.h>
#include <time.h>
#include <poll.h>
#include <unistd.h>
#include <sys/mman.h>
#include "violet_gpu.h"
void game_reset(void);void game_update(float,float,float,int);void game_uniforms(float*);int game_score(void);int game_over(void);
struct shader_request{uint32_t target,pipeline;float push[16];uint32_t fence_out,sample_out;};
_Static_assert(sizeof(struct shader_request)==80,"shader request ABI");
#define SHADER_IOCTL 0xc050568aul
#ifndef PIPELINE_ID
#define PIPELINE_ID 1
#endif
#ifdef FULL_TURNIP
#include "play.h"
int violet_play_bind_gpu(int,uint32_t);void violet_play_last_result(uint32_t*,uint32_t*);int violet_play_error_reason(void);
#endif
struct Event{uint64_t when;uint16_t type,code;int x,y,value;};
static double seconds(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec+t.tv_nsec/1e9;}
static const char *stage_text="GPU OPEN";
static const char *letters="ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
static const unsigned char font[][7]={{14,17,17,31,17,17,17},{30,17,17,30,17,17,30},{14,17,16,16,16,17,14},{30,17,17,17,17,17,30},{31,16,16,30,16,16,31},{31,16,16,30,16,16,16},{14,17,16,23,17,17,15},{17,17,17,31,17,17,17},{14,4,4,4,4,4,14},{7,2,2,2,18,18,12},{17,18,20,24,20,18,17},{16,16,16,16,16,16,31},{17,27,21,21,17,17,17},{17,25,25,21,19,19,17},{14,17,17,17,17,17,14},{30,17,17,30,16,16,16},{14,17,17,17,21,18,13},{30,17,17,30,20,18,17},{15,16,16,14,1,1,30},{31,4,4,4,4,4,4},{17,17,17,17,17,17,14},{17,17,17,17,17,10,4},{17,17,17,21,21,21,10},{17,17,10,4,10,17,17},{17,17,10,4,4,4,4},{31,1,2,4,8,16,31},{14,17,19,21,25,17,14},{4,12,4,4,4,4,14},{14,17,1,2,4,8,31},{30,1,1,14,1,1,30},{2,6,10,18,31,2,2},{31,16,16,30,1,1,30},{14,16,16,30,17,17,14},{31,1,2,4,8,8,8},{14,17,17,14,17,17,14},{14,17,17,15,1,1,14}};
static void text(uint32_t*fb,int stride,int w,int h,int y,const char*s,int scale,uint32_t color){int x=(w-(int)strlen(s)*6*scale)/2;for(;*s;s++,x+=scale*6){const char*p=strchr(letters,*s);if(!p)continue;for(int yy=0;yy<7;yy++)for(int xx=0;xx<5;xx++)if(font[p-letters][yy]&(1<<(4-xx)))for(int a=0;a<scale;a++)for(int b=0;b<scale;b++){int dx=x+xx*scale+b,dy=y+yy*scale+a;if(dx>=0&&dy>=72&&dx<w&&dy<h)fb[dy*stride+dx]=color;}}}
static void error_image(uint32_t*fb,int stride,int w,int h,int error){for(int y=72;y<h;y++)for(int x=0;x<w;x++)fb[y*stride+x]=0xff111421;text(fb,stride,w,h,h/2-100,"GPU SHADER UNAVAILABLE",4,0xfff5f3ef);text(fb,stride,w,h,h/2-35,stage_text,3,0xffa7b8d2);char s[32];snprintf(s,sizeof s,"ERROR %d",error);text(fb,stride,w,h,h/2+30,s,3,0xffff8faf);}
static void error_screen(int screen,uint32_t*fb,const uint32_t*info,int error){error_image(fb,info[2]/4,info[0],info[1],error);uint32_t region[6]={0,72,info[0],info[1]-72,0,0};(void)write(screen,region,sizeof region);fprintf(stderr,"neon gpu: unavailable errno=%d\n",error);}

#if defined(__aarch64__) && !defined(__APPLE__)
int main(int,char**);
static char*hexword(char*p,uintptr_t v){const char*h="0123456789abcdef";*p++='0';*p++='x';for(int i=15;i>=0;i--)*p++=h[(v>>(i*4))&15];*p++=' ';return p;}
static void fault_handler(int sig,siginfo_t*info,void*context){ucontext_t*c=(ucontext_t*)context;char b[256],*p=b;const char*label="VKFAULT addr pc lr lr-minus-main main ";while(*label)*p++=*label++;p=hexword(p,(uintptr_t)info->si_addr);p=hexword(p,c->uc_mcontext.pc);p=hexword(p,c->uc_mcontext.regs[30]);p=hexword(p,c->uc_mcontext.regs[30]-(uintptr_t)&main);p=hexword(p,(uintptr_t)&main);*p++='\n';write(2,b,p-b);_exit(128+sig);}
static void install_fault_handler(void){struct sigaction a={0};a.sa_sigaction=fault_handler;a.sa_flags=SA_SIGINFO;sigemptyset(&a.sa_mask);sigaction(SIGSEGV,&a,0);sigaction(SIGBUS,&a,0);sigaction(SIGILL,&a,0);}
#else
static void install_fault_handler(void){}
#endif

int main(int argc,char**argv){
 install_fault_handler();
 if(argc==3&&!strcmp(argv[1],"--test-error-ppm")){uint32_t *p=calloc(720*1600,4);if(!p)return 1;error_image(p,720,720,1600,ENOTTY);FILE*f=fopen(argv[2],"wb");if(!f)return 1;fprintf(f,"P6\n720 1600\n255\n");for(int i=0;i<720*1600;i++){unsigned char rgb[3]={p[i]>>16,p[i]>>8,p[i]};fwrite(rgb,3,1,f);}fclose(f);free(p);return 0;}
 int screen=open("/dev/violet/screen",O_RDWR),events=open("/dev/violet/events",O_RDONLY);uint32_t info[6]={0};if(screen<0||events<0||ioctl(screen,0x5601,info)||info[3]!=1||info[0]<240||info[1]<480||info[2]<info[0]*4||info[5]<(uint64_t)info[2]*info[1])return 2;
 uint32_t*fb=mmap(0,info[5],PROT_READ|PROT_WRITE,MAP_SHARED,screen,0);if(fb==MAP_FAILED)return 3;
 int gpu=violet_gpu_open(),error=0;
#ifdef FULL_TURNIP
 int turnip_initialized=0;
#endif
uint32_t target=0;int focus=1,stop=0,down=0;float x=.5f,y=.5f;double start=seconds(),last=start,report=start;unsigned frames=0;game_reset();
 if(gpu<0)error=errno;
#ifdef FULL_TURNIP
 if(!error){setenv("MESA_SHADER_CACHE_DISABLE","true",1);unsetenv("TU_DEBUG");unsetenv("MESA_VK_VERSION_OVERRIDE");stage_text="VULKAN INITIALIZATION";if(play_init()!=0)error=ENOTSUP;else turnip_initialized=1;}
#endif
 while(!stop){struct pollfd poller={events,POLLIN,0};int n=poll(&poller,1,focus&&!error?0:100);if(n<0&&errno!=EINTR)break;
  while(n>0&&(poller.revents&POLLIN)){struct Event e;if(read(events,&e,sizeof e)!=sizeof e){stop=1;break;}if(e.type==7){if(e.value==1){focus=1;last=seconds();}else if(e.value==2){focus=0;down=0;if(target){violet_gpu_destroy(gpu,target);target=0;}}else if(e.value==3)stop=1;}else if(focus&&e.type>=1&&e.type<=3){if(e.type==3)down=0;else if(e.y>=72){if(e.type==1&&game_over())game_reset();down=1;x=fmaxf(0,fminf(1,(float)e.x/info[0]));y=fmaxf(0,fminf(1,(float)(e.y-72)/(info[1]-72)));}}poller.revents=0;n=poll(&poller,1,0);}
  if(stop||!focus)continue;if(error){error_screen(screen,fb,info,error);fflush(stdout);struct timespec hold={3,0};nanosleep(&hold,0);break;}
  if(!target&&violet_gpu_create_target(gpu,192,384,0,&target)){error=errno;continue;}
  double t=seconds();game_update(fminf((float)(t-last),.05f),x,y,down);last=t;struct shader_request r={.target=target,.pipeline=PIPELINE_ID,.push={192,384,(float)(t-start),0}};game_uniforms(r.push+4);
#ifdef FULL_TURNIP
  stage_text="VULKAN RECORDING";if(play_record(r.push)!=0){error=EIO;continue;}
  stage_text="VULKAN QUEUE SUBMIT";if(violet_play_bind_gpu(gpu,target)!=0||play_submit_only()!=0){error=100+violet_play_error_reason();continue;}
  violet_play_last_result(&r.fence_out,&r.sample_out);
#endif
 #ifndef FULL_TURNIP
  if(ioctl(gpu,SHADER_IOCTL,&r)<0){error=errno;continue;}
 #endif
  if(!r.fence_out){error=EIO;continue;}
  int waited=0;if(violet_gpu_present(gpu,target,72,info[1]-72)<0){if(errno==EAGAIN||errno==EBUSY){uint32_t vs[4]={0};ioctl(screen,0x5604,vs);waited=1;if(violet_gpu_present(gpu,target,72,info[1]-72)<0){error=errno;continue;}}else{error=errno;continue;}}
  frames++;if(t-report>=2){printf("neon gpu frames=%u fps=%.2f score=%d fence=%u sample=%08x\n",frames,frames/(t-report),game_score(),r.fence_out,r.sample_out);fflush(stdout);frames=0;report=t;}
  if(!waited){uint32_t vs[4]={0};ioctl(screen,0x5604,vs);}
 }
 if(target)violet_gpu_destroy(gpu,target);if(gpu>=0)close(gpu);
#ifdef FULL_TURNIP
 if(turnip_initialized)play_close();
#endif
 munmap(fb,info[5]);close(screen);close(events);return 0;
}
