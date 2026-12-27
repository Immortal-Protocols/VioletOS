/* Restricted bridge for one exact trusted recorded Vulkan command template.
 * Only signed input ranges can be uploaded to the service's recorded template. */
#include "tu_cmd_buffer.h"
#include "tu_device.h"
#include "tu_knl.h"
#include "tu_queue.h"
#include "vk_sync.h"
#include <sys/ioctl.h>
#include <math.h>
#include <string.h>
#include <stdlib.h>
#include <stdio.h>
#include <errno.h>
#include "expected.h"
#include "damage.h"
extern "C" ArDamageBytes ar_damage_bytes;
struct Tracked{tu_bo*bo;unsigned flags;char name[80];};static Tracked tracked[128];static unsigned tracked_count;
static uint64_t next_data=0xf2c00000,next_code=0xf1100000;
static int bound_fd=-1;static uint32_t bound_target,completed_fence,completed_sample;static int bridge_error;
static void invalidate_cache();
static bool record_valid;
static unsigned allocation_generation,validated_generation;
extern "C" __attribute__((visibility("default"))) int violet_play_bind_gpu(int,uint32_t);
extern "C" __attribute__((visibility("default"))) int violet_play_bind_gpu(int fd,uint32_t target){if(fd!=bound_fd||target!=bound_target)invalidate_cache();bound_fd=fd;bound_target=target;return fd<0||!target;}
extern "C" __attribute__((visibility("default"))) void violet_play_last_result(uint32_t*,uint32_t*);
extern "C" __attribute__((visibility("default"))) void violet_play_last_result(uint32_t*f,uint32_t*s){*f=completed_fence;*s=completed_sample;}
extern "C" __attribute__((visibility("default"))) int violet_play_error_reason(void);
extern "C" __attribute__((visibility("default"))) int violet_play_error_reason(void){return bridge_error;}
static bool track(tu_bo*bo,unsigned flags,const char*name){allocation_generation++;bool code=name&&!strcmp(name,"pipeline_suballoc");uint64_t&address=code?next_code:next_data;uint64_t end=code?0xf1120000:0xf3c00000;if(tracked_count>=128||bo->size>end-address)return false;bo->iova=address;address+=(bo->size+4095)&~4095ull;Tracked&t=tracked[tracked_count++];t.bo=bo;t.flags=flags;snprintf(t.name,sizeof(t.name),"%s",name?name:"unknown");return true;}
static void untrack(tu_bo*bo){allocation_generation++;for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo==bo)tracked[i].bo=nullptr;}
static void print_shapes(){for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo)fprintf(stderr,"bridge BO%u iova=%llx size=%llu flags=%u name=%s\n",i,(unsigned long long)tracked[i].bo->iova,(unsigned long long)tracked[i].bo->size,tracked[i].flags,tracked[i].name);}

extern "C" int mesh_upload(int,uint32_t,uint32_t,const void*,uint32_t);
extern "C" int mesh_submit(int,uint32_t,uint32_t*,uint32_t*);
// Violet's freestanding libc compares byte by byte. Check four vectors
// at a time so skipping an unchanged input page costs a handful of loads.
#if defined(__aarch64__)
#include <arm_neon.h>
#endif
static bool page_changed(const unsigned char *a,const unsigned char *b,size_t bytes) {
#if defined(__aarch64__)
 while(bytes >= 64){
  uint8x16_t d0=veorq_u8(vld1q_u8(a),vld1q_u8(b));
  uint8x16_t d1=veorq_u8(vld1q_u8(a+16),vld1q_u8(b+16));
  uint8x16_t d2=veorq_u8(vld1q_u8(a+32),vld1q_u8(b+32));
  uint8x16_t d3=veorq_u8(vld1q_u8(a+48),vld1q_u8(b+48));
  if(vmaxvq_u8(vorrq_u8(vorrq_u8(d0,d1),vorrq_u8(d2,d3))))return true;
  a+=64; b+=64; bytes-=64;
 }
#endif
 return bytes && memcmp(a,b,bytes);
}
static unsigned char *previous[sizeof(mutable_ranges)/sizeof(mutable_ranges[0])];
static bool valid[sizeof(mutable_ranges)/sizeof(mutable_ranges[0])];
static void invalidate_cache(){record_valid=false;for(unsigned n=0;n<sizeof(mutable_ranges)/sizeof(mutable_ranges[0]);n++)valid[n]=false;}
static bool mutable_address(uint64_t address){for(const auto&r:mutable_ranges)if(address>=r.base&&address<r.base+r.bytes)return true;return false;}
static Tracked*find_bo(uint64_t addr,uint32_t bytes){for(unsigned i=0;i<tracked_count;i++){auto&t=tracked[i];if(t.bo&&addr>=t.bo->iova&&addr+bytes<=t.bo->iova+t.bo->size)return &t;}return nullptr;}
// Local commands are checked once per allocation generation and binding.
// Only the server's immutable template is executed; subsequent uploads contain
// exclusively declared input bytes, regardless of local command-memory writes.
static bool validate_record(){
 unsigned live=0;for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo)live++;
 if(live!=sizeof(expected_bos)/sizeof(expected_bos[0])){bridge_error=2;return false;}
 bool full=!record_valid||validated_generation!=allocation_generation;
 for(const auto&e:expected_bos){auto*t=find_bo(e.base,e.bytes);if(!t||t->bo->iova!=e.base||t->bo->size!=e.bytes||t->flags!=e.flags||strcmp(t->name,e.name)){bridge_error=3;return false;}
  if(!full)continue;
  auto*words=(const uint32_t*)t->bo->map;unsigned sparse=e.first;
  for(uint32_t off=0;off<e.bytes;off+=4){uint64_t addr=e.base+off;uint32_t value=0;if(sparse<e.last&&expected_values[sparse].address==addr)value=expected_values[sparse++].value;if(!mutable_address(addr)&&words[off/4]!=value){bridge_error=4;fprintf(stderr,"Arrakis static mismatch %llx actual%08x expected%08x\n",(unsigned long long)addr,words[off/4],value);return false;}}
 }
 record_valid=true;validated_generation=allocation_generation;
 return true;
}
static bool upload_changed(){
 for(unsigned n=0;n<sizeof(mutable_ranges)/sizeof(mutable_ranges[0]);n++){
  auto&r=mutable_ranges[n];auto*t=find_bo(r.base,r.bytes);if(!t||(r.base|r.bytes)%4){bridge_error=8;return false;}
  const unsigned char *data=(const unsigned char*)t->bo->map+(r.base-t->bo->iova);
  bool first=!valid[n];if(!previous[n]){previous[n]=(unsigned char*)malloc(r.bytes);if(!previous[n]){bridge_error=9;return false;}}
  uint32_t start=0;
  while(start<r.bytes){uint32_t bytes=r.bytes-start<4096?r.bytes-start:4096;
   if(!first&&(!ar_may_change(&ar_damage_bytes,n,start,bytes)||!page_changed(previous[n]+start,data+start,bytes))){start+=bytes;continue;}
   uint32_t end=start+bytes;
   while(end<r.bytes&&end-start<8*1024*1024){uint32_t next=r.bytes-end<4096?r.bytes-end:4096;if(!first&&(!ar_may_change(&ar_damage_bytes,n,end,next)||!page_changed(previous[n]+end,data+end,next)))break;end+=next;}
   if(mesh_upload(bound_fd,bound_target,r.base+start,data+start,end-start)!=0){invalidate_cache();bridge_error=10;return false;}
   memcpy(previous[n]+start,data+start,end-start);start=end;
  }
  valid[n]=true;
 }
 return true;
}
struct Submit{unsigned count;bool bad;tu_cs_entry entries[64];};
static void*bridge_create(tu_device*){return calloc(1,sizeof(Submit));}
static void bridge_finish(tu_device*,void*s){free(s);}
static void bridge_add(tu_device*,void*s,tu_cs_entry*entries,unsigned count){auto*t=(Submit*)s;if(!entries||count>64-t->count){t->bad=true;return;}for(unsigned i=0;i<count;i++)t->entries[t->count++]=entries[i];}
static VkResult bridge_wait(tu_queue*,uint32_t fence,uint64_t){return fence<=completed_fence?VK_SUCCESS:VK_TIMEOUT;}
static VkResult bridge_submit(tu_queue*queue,void*ptr,struct vk_sync_wait*,uint32_t waits,struct vk_sync_signal*signals,uint32_t count,tu_u_trace_submission_data*trace){
 auto*s=(Submit*)ptr;
 if(!s||s->bad||waits||trace||(count&&!signals)){bridge_error=1;return VK_ERROR_FEATURE_NOT_PRESENT;}
 // Mesa implements QueueWaitIdle by submitting a signal with no IBs. The
 // bridge completes every mesh_submit synchronously before returning, even
 // if the caller releases the binding before destroying its Vulkan device.
 // Never submit a draw, upload, or manufacture a hardware fence for this.
 if(s->count==0 && count) {
   if(bridge_error==7)return VK_ERROR_DEVICE_LOST;
   if(queue->fence>completed_fence)return VK_ERROR_DEVICE_LOST;
 } else {
 if(bound_fd<0||!bound_target||s->count!=sizeof(expected_ibs)/sizeof(expected_ibs[0])){bridge_error=1;return VK_ERROR_FEATURE_NOT_PRESENT;}
 for(unsigned i=0;i<s->count;i++){auto&e=s->entries[i];auto&x=expected_ibs[i];if(!e.bo||e.bo->iova!=x.base||e.offset!=x.offset||e.size!=x.bytes){bridge_error=6;return VK_ERROR_FEATURE_NOT_PRESENT;}}
 if(!validate_record()||!upload_changed())return VK_ERROR_FEATURE_NOT_PRESENT;
 if(mesh_submit(bound_fd,bound_target,&completed_fence,&completed_sample)||!completed_fence){bridge_error=7;return VK_ERROR_DEVICE_LOST;}
 queue->fence=completed_fence;bridge_error=0;
 }
 for(unsigned i=0;i<count;i++){VkResult r=vk_sync_signal(&queue->device->vk,signals[i].sync,signals[i].signal_value);if(r!=VK_SUCCESS)return r;}
 return VK_SUCCESS;
}
struct BridgeSync{vk_sync base;bool signaled;};
static VkResult sync_init(vk_device*,vk_sync*s,uint64_t value){((BridgeSync*)s)->signaled=value!=0;return VK_SUCCESS;}
static void sync_finish(vk_device*,vk_sync*){}
static VkResult sync_signal(vk_device*,vk_sync*s,uint64_t){((BridgeSync*)s)->signaled=true;return VK_SUCCESS;}
static VkResult sync_reset(vk_device*,vk_sync*s){((BridgeSync*)s)->signaled=false;return VK_SUCCESS;}
static VkResult sync_wait(vk_device*,vk_sync*s,uint64_t,vk_sync_wait_flags,uint64_t){return ((BridgeSync*)s)->signaled?VK_SUCCESS:VK_TIMEOUT;}
static const vk_sync_type bridge_sync_type={.size=sizeof(BridgeSync),.features=(vk_sync_features)(VK_SYNC_FEATURE_BINARY|VK_SYNC_FEATURE_GPU_WAIT|VK_SYNC_FEATURE_CPU_WAIT|VK_SYNC_FEATURE_CPU_RESET|VK_SYNC_FEATURE_CPU_SIGNAL),.init=sync_init,.finish=sync_finish,.signal=sync_signal,.reset=sync_reset,.wait=sync_wait};
