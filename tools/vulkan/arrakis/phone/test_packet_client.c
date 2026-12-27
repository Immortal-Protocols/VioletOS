#define _POSIX_C_SOURCE 200809L
#include "violet_gpu.h"
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <string.h>
static int test_ioctl(int,unsigned long,...),test_open(const char *,int,...),test_close(int);
static int test_gpu_open(void),test_create(int,unsigned,unsigned,unsigned,uint32_t *),test_present(int,uint32_t,unsigned,unsigned),test_destroy(int,uint32_t);
#define ioctl test_ioctl
#define open test_open
#define close test_close
#define violet_gpu_open test_gpu_open
#define violet_gpu_create_target test_create
#define violet_gpu_present test_present
#define violet_gpu_destroy test_destroy
#define GAME_FRAME_HEADER "test_client_frame.h"
#define VIOLET_PACKET_QUEUE 1
#include "client.c"
static pthread_mutex_t gate=PTHREAD_MUTEX_INITIALIZER;static pthread_cond_t wake=PTHREAD_COND_INITIALIZER;
static unsigned staging,packet_value[2],busy[2],submitted,presented,entered,held,created,destroyed,query_rollovers,retry_once;
static int block_gpu;
static int world_loaded;
static int ar_init(void){assert(world_loaded);return 0;}
static int arrakis_record_game(const ArFrame *frame){staging=frame->tick;return 0;}
static int ar_submit(void *p,size_t n){(void)p;(void)n;return -1;}
int violet_play_bind_gpu(int gpu,uint32_t dst){if(gpu<0){pthread_mutex_lock(&gate);assert(!held);pthread_mutex_unlock(&gate);}else assert(gpu==41&&dst);return 0;}
int violet_play_error_reason(void){return 0;}
void violet_play_last_result(uint32_t *f,uint32_t *s){*f=submitted;*s=17;}
int violet_frame_seal(unsigned slot){pthread_mutex_lock(&gate);assert(slot<2&&!busy[slot]);packet_value[slot]=staging;busy[slot]=1;pthread_mutex_unlock(&gate);return 0;}
int violet_frame_submit(unsigned slot){
 pthread_mutex_lock(&gate);assert(busy[slot]);unsigned value=packet_value[slot];pthread_mutex_unlock(&gate);
 if(mesh_upload(41,target,0xf2c00000,&value,sizeof value))return -1;
 uint32_t f,s;return mesh_submit(41,target,&f,&s);
}
int violet_frame_discard(unsigned slot){pthread_mutex_lock(&gate);assert(busy[slot]);busy[slot]=0;pthread_mutex_unlock(&gate);return 0;}
static int test_gpu_open(void){return 41;}
static int test_open(const char *path,int flags,...){(void)flags;assert(!strcmp(path,"/dev/violet/screen"));return 42;}
static int test_close(int handle){assert(handle==41||handle==42);return 0;}
static int test_create(int handle,unsigned w,unsigned h,unsigned flags,uint32_t *out){assert(handle==41&&w==720&&h==1528&&flags==2);*out=100+(++created);return 0;}
static int test_destroy(int handle,uint32_t dst){assert(handle==41&&dst);pthread_mutex_lock(&gate);assert(!held);destroyed++;pthread_mutex_unlock(&gate);return 0;}
static int test_present(int handle,uint32_t dst,unsigned y,unsigned h){
 assert(handle==41&&dst&&y==72&&h==1528);pthread_mutex_lock(&gate);assert(!held);
 if(submitted==3&&!retry_once){retry_once=1;pthread_mutex_unlock(&gate);errno=EAGAIN;return -1;}
 assert(submitted==presented+1);presented++;pthread_mutex_unlock(&gate);return 0;
}
static int test_ioctl(int handle,unsigned long command,...){
 va_list args;va_start(args,command);void *ptr=va_arg(args,void *);va_end(args);
 if(handle==42&&command==0x5605){
  // Cross a hardware refresh inside the first query. The caller must sample
  // CLOCK_MONOTONIC after this function returns, rather than before it.
  if(!query_rollovers){uint64_t next=(microtime()/1000+1)*1000;while(microtime()<next){struct timespec delay={0,100000};nanosleep(&delay,NULL);}query_rollovers++;}
  uint64_t now=microtime();VFVsync *v=ptr;*v=(VFVsync){(uint32_t)(now/1000),1000,now/1000*1000};return 0;
 }
 assert(handle==41);
 if(command==0xc010568bUL)return 0;
 if(command==0xc018568cUL){struct {uint32_t target,addr,len,reserved;uint64_t src;} *r=ptr;assert(r->target==target);if(r->addr){assert(r->len==4);unsigned value;memcpy(&value,(void*)(uintptr_t)r->src,4);assert(value==submitted+1);}return 0;}
 if(command==0xc050568aUL){
  struct {uint32_t target,pipeline,push[16],fence,sample;} *r=ptr;assert(r->target==target&&r->pipeline==6);
  pthread_mutex_lock(&gate);held=1;entered++;pthread_cond_broadcast(&wake);while(block_gpu)pthread_cond_wait(&wake,&gate);held=0;submitted++;r->fence=submitted;r->sample=17;pthread_mutex_unlock(&gate);return 0;
 }
 assert(!"unexpected ioctl");return -1;
}
static void *unblock(void *unused){(void)unused;struct timespec delay={0,12000000};nanosleep(&delay,NULL);pthread_mutex_lock(&gate);block_gpu=0;pthread_cond_broadcast(&wake);pthread_mutex_unlock(&gate);return NULL;}
static int compare_u64(const void *a,const void *b){uint64_t x=*(const uint64_t*)a,y=*(const uint64_t*)b;return(x>y)-(x<y);}
int main(int argc,char **argv){
 int latency=argc>1?atoi(argv[1]):1;assert(!arrakis_vulkan_set_latency(latency));
 assert(!arrakis_vulkan_wait_capacity());
 assert(target==0 && !initialized);
 assert(!arrakis_vulkan_cancel_capacity());
 for(unsigned tick=1;tick<=64;tick++){assert(!arrakis_vulkan_wait_capacity());assert(!arrakis_vulkan_input_sampled());world_loaded=1;ArFrame f={tick};assert(!arrakis_vulkan_frame(&f)&&!arrakis_vulkan_present(72));}
 assert(!arrakis_vulkan_drain());assert(submitted==64&&presented==64&&query_rollovers==1&&retry_once);
 uint64_t generation,sequence,lost;assert(!violet_frame_last_ticket(&generation,&sequence)&&generation==1&&sequence==64);
 VioletFrameTiming times[128];size_t n=violet_frame_timings(times,128,&lost);assert(n==64&&!lost);
 for(size_t i=0;i<n;i++){assert(times[i].sequence==i+1&&times[i].outcome==VIOLET_FRAME_PRESENTED&&times[i].fence==i+1);assert(times[i].present_begin>=times[i].fence_complete);assert(times[i].input_sampled>=times[i].capacity_ready&&times[i].record_begin>=times[i].input_sampled);}
 uint64_t ages[64],pressure[64];for(unsigned i=0;i<64;i++){ages[i]=times[i].present_end-times[i].input_sampled;pressure[i]=times[i].backpressure_us;}
 qsort(ages,64,sizeof *ages,compare_u64);qsort(pressure,64,sizeof *pressure,compare_u64);
 printf("{\"latency\":%d,\"frames_presented\":64,\"fake_period_us\":1000,\"input_to_present_p50_us\":%llu,\"input_to_present_p95_us\":%llu,\"backpressure_p50_us\":%llu}\n",latency,(unsigned long long)ages[31],(unsigned long long)ages[60],(unsigned long long)pressure[31]);
 arrakis_vulkan_release();assert(destroyed==1);
 // Ownership loss: an active fence is waited, pending work is never shown.
 pthread_mutex_lock(&gate);submitted=presented=entered=0;block_gpu=1;pthread_mutex_unlock(&gate);
 ArFrame first={1},second={2};assert(!arrakis_vulkan_frame(&first)&&!arrakis_vulkan_present(72));
 pthread_mutex_lock(&gate);while(!entered)pthread_cond_wait(&wake,&gate);pthread_mutex_unlock(&gate);
 assert(!arrakis_vulkan_wait_capacity());assert(!arrakis_vulkan_cancel_capacity());
 assert(packet_queue.generation==2&&held&&busy[0]);
 assert(!arrakis_vulkan_frame(&second)&&!arrakis_vulkan_present(72));pthread_t helper;assert(!pthread_create(&helper,NULL,unblock,NULL));
 uint64_t start=microtime();arrakis_vulkan_release();assert(microtime()-start>=10000);pthread_join(helper,NULL);
 assert(submitted==1&&!presented&&!busy[0]&&!busy[1]&&destroyed==2);
 n=violet_frame_timings(times,128,&lost);assert(n==2);for(size_t i=0;i<n;i++)assert(times[i].generation==2&&times[i].outcome==VIOLET_FRAME_DROPPED);
 puts("PASS actual shared client: FIFO, query rollover, phase pacing, EAGAIN, final drain/ticket/timings, synchronous release after active fence, stale generation suppressed");return 0;
}
