/* Restricted bridge for one exact trusted recorded Vulkan command template.
 * GPU receives only the push payload extracted from validated recorded memory. */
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
struct Tracked{tu_bo*bo;unsigned flags;char name[80];};static Tracked tracked[32];static unsigned tracked_count;
static uint64_t next_data=0xf2c00000,next_code=0xf1100000;
static int bound_fd=-1;static uint32_t bound_target,completed_fence,completed_sample;static int bridge_error;
extern "C" __attribute__((visibility("default"))) int violet_play_bind_gpu(int,uint32_t);
extern "C" __attribute__((visibility("default"))) int violet_play_bind_gpu(int fd,uint32_t target){bound_fd=fd;bound_target=target;return fd<0||!target;}
extern "C" __attribute__((visibility("default"))) void violet_play_last_result(uint32_t*,uint32_t*);
extern "C" __attribute__((visibility("default"))) void violet_play_last_result(uint32_t*f,uint32_t*s){*f=completed_fence;*s=completed_sample;}
extern "C" __attribute__((visibility("default"))) int violet_play_error_reason(void);
extern "C" __attribute__((visibility("default"))) int violet_play_error_reason(void){return bridge_error;}
static bool track(tu_bo*bo,unsigned flags,const char*name){bool code=name&&!strcmp(name,"pipeline_suballoc");uint64_t&address=code?next_code:next_data;uint64_t end=code?0xf1200000:0xf3000000;if(tracked_count>=32||bo->size>end-address)return false;bo->iova=address;address+=(bo->size+4095)&~4095ull;Tracked&t=tracked[tracked_count++];t.bo=bo;t.flags=flags;snprintf(t.name,sizeof(t.name),"%s",name?name:"unknown");return true;}
static void untrack(tu_bo*bo){for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo==bo)tracked[i].bo=nullptr;}
static void print_shapes(){for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo)fprintf(stderr,"bridge BO%u iova=%llx size=%llu flags=%u name=%s\n",i,(unsigned long long)tracked[i].bo->iova,(unsigned long long)tracked[i].bo->size,tracked[i].flags,tracked[i].name);}
static bool validate_record(float out[16]){
 bridge_error=2;unsigned live=0;for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo)live++;
 if(live!=sizeof(expected_bos)/sizeof(expected_bos[0])){fprintf(stderr,"template BO count %u\n",live);return false;}
 bool got_push=false;
 bridge_error=3;for(const auto&e:expected_bos){Tracked*found=nullptr;for(unsigned j=0;j<tracked_count;j++)if(tracked[j].bo&&tracked[j].bo->iova==e.base)found=&tracked[j];
  if(!found||found->bo->size!=e.bytes||found->flags!=e.flags||strcmp(found->name,e.name)){fprintf(stderr,"template BO shape %llx got_size=%llu flags=%u name=%s expected_size=%u flags=%u name=%s\n",(unsigned long long)e.base,found?(unsigned long long)found->bo->size:0,found?found->flags:0,found?found->name:"missing",e.bytes,e.flags,e.name);return false;}
  bridge_error=4;const uint32_t*words=(const uint32_t*)found->bo->map;unsigned sparse=e.first;
  for(uint32_t offset=0;offset<e.bytes;offset+=4){uint64_t address=e.base+offset;
   if(address>=expected_push&&address<expected_push+64){memcpy((char*)out+(address-expected_push),words+offset/4,4);got_push=true;continue;}
   uint32_t value=0;if(sparse<e.last&&expected_values[sparse].address==address)value=expected_values[sparse++].value;
   if(words[offset/4]!=value){fprintf(stderr,"template mismatch %llx actual%08x expected%08x\n",(unsigned long long)address,words[offset/4],value);return false;}
  }
 }
 bridge_error=5;if(!got_push||out[0]!=192.f||out[1]!=384.f)return false;for(int i=0;i<16;i++)if(!isfinite(out[i]))return false;bridge_error=0;return true;
}
struct Submit{unsigned count;bool bad;tu_cs_entry entries[4];};
static void*bridge_create(tu_device*){return calloc(1,sizeof(Submit));}
static void bridge_finish(tu_device*,void*s){free(s);}
static void bridge_add(tu_device*,void*s,tu_cs_entry*entries,unsigned count){auto*submit=(Submit*)s;if(!entries||count>4-submit->count){submit->bad=true;return;}for(unsigned i=0;i<count;i++)submit->entries[submit->count++]=entries[i];}
static VkResult bridge_wait(tu_queue*,uint32_t fence,uint64_t){return fence<=completed_fence?VK_SUCCESS:VK_TIMEOUT;}
static VkResult bridge_submit(tu_queue*queue,void*ptr,struct vk_sync_wait*,uint32_t wait_count,struct vk_sync_signal*signals,uint32_t signal_count,tu_u_trace_submission_data*trace){
 bridge_error=1;auto*s=(Submit*)ptr;if(!s||s->bad||s->count!=1||wait_count||trace||bound_fd<0||!bound_target){fprintf(stderr,"bridge submit rejected ptr=%p bad=%u count=%u waits=%u signals=%u trace=%p fd=%d target=%u\n",s,s?s->bad:0,s?s->count:0,wait_count,signal_count,trace,bound_fd,bound_target);if(s)for(unsigned i=0;i<s->count&&i<4;i++)fprintf(stderr,"bridge entry%u bo=%p iova=%llx size=%u offset=%u\n",i,s->entries[i].bo,s->entries[i].bo?(unsigned long long)s->entries[i].bo->iova:0,s->entries[i].size,s->entries[i].offset);return VK_ERROR_FEATURE_NOT_PRESENT;}
 auto&e=s->entries[0];if(!e.bo||e.bo->iova!=expected_ib||e.offset!=expected_ib_offset||e.size!=expected_ib_bytes){bridge_error=6;print_shapes();fprintf(stderr,"bridge IB mismatch iova=%llx expected=%llx offset=%u expected=%u bytes=%u expected=%u\n",e.bo?(unsigned long long)e.bo->iova:0,(unsigned long long)expected_ib,e.offset,expected_ib_offset,e.size,expected_ib_bytes);return VK_ERROR_FEATURE_NOT_PRESENT;}
 struct{uint32_t target,pipeline;float push[16];uint32_t fence,sample;}r={};static_assert(sizeof(r)==80,"ABI");r.target=bound_target;r.pipeline=expected_pipeline;
 if(!validate_record(r.push)){print_shapes();return VK_ERROR_FEATURE_NOT_PRESENT;}
 if(ioctl(bound_fd,0xc050568aul,&r)<0||!r.fence){bridge_error=7;fprintf(stderr,"preset GPU ioctl failed errno=%d\n",errno);return VK_ERROR_DEVICE_LOST;}
 completed_fence=r.fence;completed_sample=r.sample;queue->fence=r.fence;
 for(unsigned i=0;i<signal_count;i++){VkResult result=vk_sync_signal(&queue->device->vk,signals[i].sync,signals[i].signal_value);if(result!=VK_SUCCESS)return result;}
 return VK_SUCCESS;
}
struct BridgeSync{vk_sync base;bool signaled;};
static VkResult sync_init(vk_device*,vk_sync*s,uint64_t value){((BridgeSync*)s)->signaled=value!=0;return VK_SUCCESS;}
static void sync_finish(vk_device*,vk_sync*){}
static VkResult sync_signal(vk_device*,vk_sync*s,uint64_t){((BridgeSync*)s)->signaled=true;return VK_SUCCESS;}
static VkResult sync_reset(vk_device*,vk_sync*s){((BridgeSync*)s)->signaled=false;return VK_SUCCESS;}
static VkResult sync_wait(vk_device*,vk_sync*s,uint64_t,vk_sync_wait_flags,uint64_t){return ((BridgeSync*)s)->signaled?VK_SUCCESS:VK_TIMEOUT;}
static const vk_sync_type bridge_sync_type={.size=sizeof(BridgeSync),.features=(vk_sync_features)(VK_SYNC_FEATURE_BINARY|VK_SYNC_FEATURE_GPU_WAIT|VK_SYNC_FEATURE_CPU_WAIT|VK_SYNC_FEATURE_CPU_RESET|VK_SYNC_FEATURE_CPU_SIGNAL),.init=sync_init,.finish=sync_finish,.signal=sync_signal,.reset=sync_reset,.wait=sync_wait};
