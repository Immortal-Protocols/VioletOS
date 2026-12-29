// Trusted offline renderer metadata. This code never submits to a GPU.
#include "tu_buffer.h"
#include "tu_image.h"
extern "C" __attribute__((visibility("default"))) int record_buffer(const char*, VkBuffer, uint64_t, uint64_t);
extern "C" __attribute__((visibility("default"))) int record_readback(VkBuffer);
static bool range_ok(tu_bo *bo, uint64_t offset, uint64_t size) {
 if (!bo || !size || offset > bo->size || size > bo->size-offset) return false;
 for (unsigned i=0;i<count;i++) if(objects[i].bo==bo)return true;
 return false;
}
extern "C" __attribute__((visibility("default"))) int record_buffer(const char *label, VkBuffer handle, uint64_t offset, uint64_t size) {
 auto b=(tu_buffer*)handle;
 if(!b || offset>b->vk.size || size>b->vk.size-offset || b->vk.device_address < b->bo->iova)return 21;
 uint64_t off=b->vk.device_address-b->bo->iova+offset;
 if(!range_ok(b->bo,off,size))return 22;
 printf("MUTABLE %s %llx %llu\n",label,(unsigned long long)(b->bo->iova+off),(unsigned long long)size);
 return 0;
}
extern "C" __attribute__((visibility("default"))) int record_readback(VkBuffer handle) {
 auto b=(tu_buffer*)handle;
 if(!b || !b->bo || b->vk.device_address < b->bo->iova || !range_ok(b->bo,b->vk.device_address-b->bo->iova,b->vk.size))return 23;
 printf("READBACK %llx %llu\n",(unsigned long long)b->vk.device_address,(unsigned long long)b->vk.size);
 return 0;
}
