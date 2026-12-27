/* Offline pipeline compilation backend. Never submits GPU work or renders. */
#include <stdlib.h>
#include "tu_device.h"
#include "tu_knl.h"
#include "vk_sync_dummy.h"
static VkResult offline_init(tu_device *dev) {dev->fd=-1;return VK_SUCCESS;}
static void offline_finish(tu_device*) {}
static VkResult offline_status(tu_device*) {return VK_SUCCESS;}
static int offline_timestamp(tu_device*,uint64_t *ts) {*ts=0;return -1;}
static int offline_queue(tu_device*,tu_queue*) {return 0;}
static void offline_queue_close(tu_device*,tu_queue*) {}
static VkResult offline_alloc(tu_device*,vk_object_base *base,tu_bo **out,uint64_t size,uint64_t,uint64_t,VkMemoryPropertyFlags,tu_bo_alloc_flags,tu_sparse_vma *lazy,const char *name) {
 if(lazy)return VK_ERROR_FEATURE_NOT_PRESENT;
 auto bo=(tu_bo*)calloc(1,sizeof(tu_bo));if(!bo)return VK_ERROR_OUT_OF_HOST_MEMORY;
 if(posix_memalign(&bo->map,4096,(size+4095)&~4095ull)) {free(bo);return VK_ERROR_OUT_OF_HOST_MEMORY;}
 memset(bo->map,0,size);bo->size=size;bo->iova=(uintptr_t)bo->map;bo->refcnt=1;bo->base=base;bo->name=name;*out=bo;return VK_SUCCESS;
}
static VkResult offline_map(tu_device*,tu_bo*,void*) {return VK_SUCCESS;}
static void offline_free(tu_device*,tu_bo *bo) {if(p_atomic_dec_zero(&bo->refcnt)) {free(bo->map);free(bo);}}
static void offline_dump(tu_device*,tu_bo*) {}
static VkResult offline_import(tu_device*,tu_bo**,uint64_t,uint64_t,tu_bo_alloc_flags,int) {return VK_ERROR_FEATURE_NOT_PRESENT;}
static int offline_export(tu_device*,tu_bo*) {return -1;}
static VkResult offline_wait(tu_device*,tu_u_trace_syncobj*) {return VK_ERROR_FEATURE_NOT_PRESENT;}
static VkResult offline_submit(tu_queue*,void*,struct vk_sync_wait*,uint32_t,struct vk_sync_signal*,uint32_t,tu_u_trace_submission_data*) {return VK_ERROR_FEATURE_NOT_PRESENT;}
static const vk_device_entrypoint_table offline_entrypoints={};
static const tu_knl offline_knl={
 .name="offline-pipeline-only",.device_init=offline_init,.device_finish=offline_finish,
 .device_get_gpu_timestamp=offline_timestamp,.device_get_suspend_count=offline_timestamp,
 .device_check_status=offline_status,.submitqueue_new=offline_queue,.submitqueue_close=offline_queue_close,
 .bo_init=offline_alloc,.bo_init_dmabuf=offline_import,.bo_export_dmabuf=offline_export,
 .bo_map=offline_map,.bo_allow_dump=offline_dump,.bo_finish=offline_free,
 .queue_submit=offline_submit,.device_entrypoints=&offline_entrypoints,
};
VkResult tu_offline_enumerate(vk_instance *vk);
VkResult tu_offline_enumerate(vk_instance *vk) {
 auto instance=container_of(vk,tu_instance,vk);
 auto dev=(tu_physical_device*)vk_zalloc(&vk->alloc,sizeof(tu_physical_device),8,VK_SYSTEM_ALLOCATION_SCOPE_INSTANCE);
 if(!dev)return VK_ERROR_OUT_OF_HOST_MEMORY;
 dev->instance=instance;dev->local_fd=-1;dev->master_fd=-1;dev->dev_id.gpu_id=610;dev->dev_id.chip_id=0x06010001;
 dev->gmem_size=132*1024;dev->gmem_base=0x100000;dev->submitqueue_priority_count=1;
 dev->heap.size=256*1024*1024;dev->heap.flags=VK_MEMORY_HEAP_DEVICE_LOCAL_BIT;
 dev->sync_types[0]=&vk_sync_dummy_type;dev->sync_types[1]=NULL;
 dev->ubwc_config.highest_bank_bit=13;dev->ubwc_config.bank_swizzle_levels=6;
 dev->ubwc_config.macrotile_mode=FDL_MACROTILE_4_CHANNEL;
 instance->knl=&offline_knl;
 VkResult r=tu_physical_device_init(dev,instance);
 if(r!=VK_SUCCESS) {vk_free(&vk->alloc,dev);return r;}
 list_addtail(&dev->vk.link,&vk->physical_devices.list);
 return VK_SUCCESS;
}
