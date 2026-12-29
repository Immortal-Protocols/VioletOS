#define _POSIX_C_SOURCE 200809L
#define _DARWIN_C_SOURCE 1
// Offscreen Vulkan 1.3 renderer. One process per session. No window system
// required. stdin = four float32 values per frame (dt, x, y, pressed; negative
// pressed resets). stdout = float32 score, ended, elapsed, render_ms, then
// RGBA8 top-down pixels.
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <dlfcn.h>
#include <string.h>
#include "shaders.h"
#include "arrakis.h"
#define PLAY_WIDTH AR_WIDTH
#define PLAY_HEIGHT AR_HEIGHT
#if !defined(__APPLE__)
extern PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance,const char*) __attribute__((weak));
#endif
#define CHECK(call)                                                            \
  do {                                                                         \
    VkResult res = (call);                                                     \
    if (res != VK_SUCCESS) {                                                   \
      fprintf(stderr, "%s failed (%d)\n", #call, res);                         \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)
#define INFO(t) .sType = VK_STRUCTURE_TYPE_##t

static PFN_vkAllocateCommandBuffers vkAllocateCommandBuffers;
static PFN_vkAllocateMemory vkAllocateMemory;
static PFN_vkBeginCommandBuffer vkBeginCommandBuffer;
static PFN_vkBindBufferMemory vkBindBufferMemory;
static PFN_vkBindImageMemory vkBindImageMemory;
static PFN_vkCmdBindPipeline vkCmdBindPipeline;
static PFN_vkCmdCopyImageToBuffer vkCmdCopyImageToBuffer;
static PFN_vkCmdDraw vkCmdDraw;
static PFN_vkCmdPipelineBarrier vkCmdPipelineBarrier;
static PFN_vkCmdPushConstants vkCmdPushConstants;
static PFN_vkCreateBuffer vkCreateBuffer;
static PFN_vkCreateCommandPool vkCreateCommandPool;
static PFN_vkCreateDevice vkCreateDevice;
static PFN_vkCreateFence vkCreateFence;
static PFN_vkCreateGraphicsPipelines vkCreateGraphicsPipelines;
static PFN_vkCreateImage vkCreateImage;
static PFN_vkCreateImageView vkCreateImageView;
static PFN_vkCreateInstance vkCreateInstance;
static PFN_vkCreatePipelineLayout vkCreatePipelineLayout;
static PFN_vkCreateShaderModule vkCreateShaderModule;
static PFN_vkDestroyBuffer vkDestroyBuffer;
static PFN_vkDestroyCommandPool vkDestroyCommandPool;
static PFN_vkDestroyDevice vkDestroyDevice;
static PFN_vkDestroyFence vkDestroyFence;
static PFN_vkDestroyImage vkDestroyImage;
static PFN_vkDestroyImageView vkDestroyImageView;
static PFN_vkDestroyInstance vkDestroyInstance;
static PFN_vkDestroyPipeline vkDestroyPipeline;
static PFN_vkDestroyPipelineLayout vkDestroyPipelineLayout;
static PFN_vkDestroyShaderModule vkDestroyShaderModule;
static PFN_vkDeviceWaitIdle vkDeviceWaitIdle;
static PFN_vkEndCommandBuffer vkEndCommandBuffer;
static PFN_vkEnumerateDeviceExtensionProperties vkEnumerateDeviceExtensionProperties;
static PFN_vkEnumeratePhysicalDevices vkEnumeratePhysicalDevices;
static PFN_vkFreeMemory vkFreeMemory;
static PFN_vkGetBufferMemoryRequirements vkGetBufferMemoryRequirements;
static PFN_vkGetDeviceQueue vkGetDeviceQueue;
static PFN_vkGetImageMemoryRequirements vkGetImageMemoryRequirements;
static PFN_vkGetPhysicalDeviceMemoryProperties vkGetPhysicalDeviceMemoryProperties;
static PFN_vkGetPhysicalDeviceProperties vkGetPhysicalDeviceProperties;
static PFN_vkGetPhysicalDeviceQueueFamilyProperties vkGetPhysicalDeviceQueueFamilyProperties;
static PFN_vkMapMemory vkMapMemory;
static PFN_vkQueueSubmit vkQueueSubmit;
static PFN_vkResetFences vkResetFences;
static PFN_vkUnmapMemory vkUnmapMemory;
static PFN_vkWaitForFences vkWaitForFences;
static PFN_vkCmdBeginRendering vkCmdBeginRendering;
static PFN_vkCmdEndRendering vkCmdEndRendering;
static VkInstance ins;
static VkQueue q;
static VkImage image;
static VkDeviceMemory pixels;
static VkImageView view;
static VkBuffer readback;
static VkDeviceMemory transfer;
static void * data;
static VkPipelineLayout layout;
static VkPipeline pipes[6];
static VkCommandPool pool;
static VkCommandBuffer cmd;
#ifndef VIOLET_OFFLINE_RECORD
static VkFence fence;
#endif
static PFN_vkResetCommandBuffer vkResetCommandBuffer;
#ifndef AR_INDIRECT
#define AR_INDIRECT 0
#endif
#ifndef AR_LINEAR
#define AR_LINEAR 0
#endif
#ifndef AR_HUD
#define AR_HUD 0
#endif
#ifndef AR_FAST
#define AR_FAST 0
#endif
#ifndef AR_REUSE
#define AR_REUSE 0
#endif
#define BUFFER_COUNT (7+AR_INDIRECT)
#define EXTRA(X) X(vkGetImageSubresourceLayout) X(vkCmdDrawIndirect) X(vkCmdBindVertexBuffers) X(vkCreateDescriptorSetLayout) X(vkCreateDescriptorPool) X(vkAllocateDescriptorSets) X(vkUpdateDescriptorSets) X(vkCmdBindDescriptorSets) X(vkCreateSampler) X(vkCmdCopyBufferToImage) X(vkDestroySampler) X(vkDestroyDescriptorSetLayout) X(vkDestroyDescriptorPool)
#define DECL(n) static PFN_##n n;
EXTRA(DECL)
#undef DECL
static VkDescriptorSetLayout dlayout;
static VkDescriptorPool dpool;
enum { SET_COUNT = AR_REUSE ? 4 : 2 };
static VkDescriptorSet dsets[SET_COUNT];
static VkSampler sampler;
static VkImage depth_image,tex_images[2];
static VkImageView depth_view,tex_views[2];
static VkDeviceMemory depth_mem,tex_mem[2];
static VkBuffer buffers[8];
static VkDeviceMemory memories[8];
static void *maps[8];
#define HUD_W 360
#define HUD_H 764
#if SUN_PUFF
// Three indirect command slots. Sunslip dedicates the unused additive pass
// to clouds and flames, preserving early depth testing on the terrain.
enum { third_capacity = 1024*6 };
#else
enum { third_capacity = AR_ADDITIVE };
#endif
static size_t sizes[8]={AR_OPAQUE*16,AR_ALPHA*16,third_capacity*16,6*16,96,AR_SKY_BYTES,HUD_W*HUD_H*4,48};
typedef struct {float x,y,z;uint8_t rgba[4];} PackedVertex;
#if SUN_PUFF
#include "puff_bounds.h"
#endif
typedef struct {uint32_t x,y,w,h;} ArDamage;
__attribute__((weak)) unsigned arrakis_game_hud_damage(ArDamage out[2]){out[0]=(ArDamage){0,0,720,1528};return 1;}
__attribute__((weak)) uint32_t arrakis_game_hud_epoch(void){return 0;}
static uint32_t previous_vertices[4],hud_epoch;
static int hud_valid;
static float clear_float[4];
#if AR_HUD
static VkDeviceSize hud_pitch;
static uint8_t hud_rows[1528];
static void make_linear_hud(void);
static void image_barrier(VkImage,VkImageAspectFlags,VkImageLayout,VkImageLayout,VkAccessFlags,VkAccessFlags,VkPipelineStageFlags,VkPipelineStageFlags);
#endif
#if AR_LINEAR
static VkDeviceSize linear_pitch,linear_offset;
static void make_linear_target(uint32_t w,uint32_t h);
#endif
static VkPhysicalDevice gpu;
static VkDevice dev;
#include "pipeline_cache.h"
static double now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1000. + t.tv_nsec / 1e6;
}
static VkDeviceMemory allocate(VkMemoryRequirements r,
                               VkMemoryPropertyFlags f) {
  VkPhysicalDeviceMemoryProperties p;
  vkGetPhysicalDeviceMemoryProperties(gpu, &p);
  for (uint32_t i = 0; i < p.memoryTypeCount; i++) {
    if ((r.memoryTypeBits & (1u << i)) &&
        (p.memoryTypes[i].propertyFlags & f) == f) {
      VkDeviceMemory m;
      VkMemoryAllocateInfo a = {INFO(MEMORY_ALLOCATE_INFO),
                                .allocationSize = r.size, .memoryTypeIndex = i};
      CHECK(vkAllocateMemory(dev, &a, NULL, &m));
      return m;
    }
  }
  fprintf(stderr, "No suitable memory type\n");
  exit(1);
}
static VkShaderModule module(const char *path) {
 const uint32_t *code=path[0]=='v'?vertex_shader:path[0]=='t'?texture_shader:fragment_shader;
 size_t size=path[0]=='v'?sizeof(vertex_shader):path[0]=='t'?sizeof(texture_shader):sizeof(fragment_shader);
#if AR_FAST
#if AR_REUSE
#if AR_DETAIL || SUN_PUFF
 if(!strcmp(path,"material")){code=material_shader;size=sizeof material_shader;}
#endif
#if SUN_INK
 if(!strcmp(path,"geometry")){code=geometry_shader;size=sizeof geometry_shader;}
 if(!strcmp(path,"ink")){code=ink_shader;size=sizeof ink_shader;}
#endif
 if(!strcmp(path,"shared")){code=shared_shader;size=sizeof shared_shader;}
#endif
 if(!strcmp(path,"color")){code=fast_color_shader;size=sizeof fast_color_shader;}else if(!strcmp(path,"skyvertex")){code=fast_sky_vertex_shader;size=sizeof fast_sky_vertex_shader;}else if(!strcmp(path,"skyfragment")){code=fast_sky_fragment_shader;size=sizeof fast_sky_fragment_shader;}else if(!strcmp(path,"hud")){code=fast_hud_shader;size=sizeof fast_hud_shader;}
#endif
 VkShaderModuleCreateInfo ci={INFO(SHADER_MODULE_CREATE_INFO),.codeSize=size,.pCode=code};
 VkShaderModule m;CHECK(vkCreateShaderModule(dev,&ci,NULL,&m));return m;
}
static void make_buffer(int i,VkBufferUsageFlags usage);
static void make_image(VkImage *im,VkImageView *vw,VkDeviceMemory *mem,uint32_t w,uint32_t h,VkFormat fmt,VkImageUsageFlags usage,VkImageAspectFlags aspect);
int ar_init(void) {
 memset(previous_vertices,0,sizeof previous_vertices);hud_valid=0;
  setenv("TU_DEBUG","sysmem",1);
  uint32_t w=PLAY_WIDTH,h=PLAY_HEIGHT;
  if (!w || !h || w > 2048 || h > 4096)
    return 2;
#if defined(__APPLE__)
 PFN_vkGetInstanceProcAddr get=(PFN_vkGetInstanceProcAddr)dlsym(RTLD_DEFAULT,"vkGetInstanceProcAddr");
#else
 PFN_vkGetInstanceProcAddr get=vkGetInstanceProcAddr;
#endif
 #ifdef VIOLET_OFFLINE_RECORD
 const char *entry="vk_icdGetInstanceProcAddr";
#else
 const char *entry="vkGetInstanceProcAddr";
#endif
 if(!get){const char *path=getenv("VIOLET_VULKAN_LIBRARY");if(!path)path="libvulkan.so.1";void *lib=dlopen(path,RTLD_NOW|RTLD_LOCAL);if(lib)get=(PFN_vkGetInstanceProcAddr)dlsym(lib,entry);}
 if(!get){puts("{\"status\":\"unsupported\",\"reason\":\"No native Vulkan loader or linked driver\"}");return 77;}
 vkCreateInstance=(PFN_vkCreateInstance)get(VK_NULL_HANDLE,"vkCreateInstance");
 PFN_vkEnumerateInstanceVersion enumerate=(PFN_vkEnumerateInstanceVersion)get(VK_NULL_HANDLE,"vkEnumerateInstanceVersion");
 uint32_t version=VK_API_VERSION_1_0;
 if(!vkCreateInstance||(enumerate&&enumerate(&version)!=VK_SUCCESS)||version<VK_API_VERSION_1_3){puts("{\"status\":\"unsupported\",\"reason\":\"Vulkan 1.3 loader required\"}");return 77;}
 fprintf(stderr,"loader_api=%u.%u.%u\n",VK_VERSION_MAJOR(version),VK_VERSION_MINOR(version),VK_VERSION_PATCH(version));
  double start = now();
  VkApplicationInfo app = {INFO(APPLICATION_INFO),
                           .pApplicationName = "Violet Light Lab",
                           .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo ii = {INFO(INSTANCE_CREATE_INFO),
                             .pApplicationInfo = &app};

  CHECK(vkCreateInstance(&ii, NULL, &ins));
  vkResetCommandBuffer=(PFN_vkResetCommandBuffer)get(ins,"vkResetCommandBuffer");if(!vkResetCommandBuffer)return 77;
  vkAllocateCommandBuffers=(PFN_vkAllocateCommandBuffers)get(ins,"vkAllocateCommandBuffers");if(!vkAllocateCommandBuffers)return 77;
  vkAllocateMemory=(PFN_vkAllocateMemory)get(ins,"vkAllocateMemory");if(!vkAllocateMemory)return 77;
  vkBeginCommandBuffer=(PFN_vkBeginCommandBuffer)get(ins,"vkBeginCommandBuffer");if(!vkBeginCommandBuffer)return 77;
  vkBindBufferMemory=(PFN_vkBindBufferMemory)get(ins,"vkBindBufferMemory");if(!vkBindBufferMemory)return 77;
  vkBindImageMemory=(PFN_vkBindImageMemory)get(ins,"vkBindImageMemory");if(!vkBindImageMemory)return 77;
  vkCmdBindPipeline=(PFN_vkCmdBindPipeline)get(ins,"vkCmdBindPipeline");if(!vkCmdBindPipeline)return 77;
  vkCmdCopyImageToBuffer=(PFN_vkCmdCopyImageToBuffer)get(ins,"vkCmdCopyImageToBuffer");if(!vkCmdCopyImageToBuffer)return 77;
  vkCmdDraw=(PFN_vkCmdDraw)get(ins,"vkCmdDraw");if(!vkCmdDraw)return 77;
  vkCmdPipelineBarrier=(PFN_vkCmdPipelineBarrier)get(ins,"vkCmdPipelineBarrier");if(!vkCmdPipelineBarrier)return 77;
  vkCmdPushConstants=(PFN_vkCmdPushConstants)get(ins,"vkCmdPushConstants");if(!vkCmdPushConstants)return 77;
  vkCreateBuffer=(PFN_vkCreateBuffer)get(ins,"vkCreateBuffer");if(!vkCreateBuffer)return 77;
  vkCreateCommandPool=(PFN_vkCreateCommandPool)get(ins,"vkCreateCommandPool");if(!vkCreateCommandPool)return 77;
  vkCreateDevice=(PFN_vkCreateDevice)get(ins,"vkCreateDevice");if(!vkCreateDevice)return 77;
  vkCreateFence=(PFN_vkCreateFence)get(ins,"vkCreateFence");if(!vkCreateFence)return 77;
  vkCreateGraphicsPipelines=(PFN_vkCreateGraphicsPipelines)get(ins,"vkCreateGraphicsPipelines");if(!vkCreateGraphicsPipelines)return 77;
  vkCreateImage=(PFN_vkCreateImage)get(ins,"vkCreateImage");if(!vkCreateImage)return 77;
  vkCreateImageView=(PFN_vkCreateImageView)get(ins,"vkCreateImageView");if(!vkCreateImageView)return 77;
  vkCreatePipelineLayout=(PFN_vkCreatePipelineLayout)get(ins,"vkCreatePipelineLayout");if(!vkCreatePipelineLayout)return 77;
  vkCreateShaderModule=(PFN_vkCreateShaderModule)get(ins,"vkCreateShaderModule");if(!vkCreateShaderModule)return 77;
  vkDestroyBuffer=(PFN_vkDestroyBuffer)get(ins,"vkDestroyBuffer");if(!vkDestroyBuffer)return 77;
  vkDestroyCommandPool=(PFN_vkDestroyCommandPool)get(ins,"vkDestroyCommandPool");if(!vkDestroyCommandPool)return 77;
  vkDestroyDevice=(PFN_vkDestroyDevice)get(ins,"vkDestroyDevice");if(!vkDestroyDevice)return 77;
  vkDestroyFence=(PFN_vkDestroyFence)get(ins,"vkDestroyFence");if(!vkDestroyFence)return 77;
  vkDestroyImage=(PFN_vkDestroyImage)get(ins,"vkDestroyImage");if(!vkDestroyImage)return 77;
  vkDestroyImageView=(PFN_vkDestroyImageView)get(ins,"vkDestroyImageView");if(!vkDestroyImageView)return 77;
  vkDestroyInstance=(PFN_vkDestroyInstance)get(ins,"vkDestroyInstance");if(!vkDestroyInstance)return 77;
  vkDestroyPipeline=(PFN_vkDestroyPipeline)get(ins,"vkDestroyPipeline");if(!vkDestroyPipeline)return 77;
  vkDestroyPipelineLayout=(PFN_vkDestroyPipelineLayout)get(ins,"vkDestroyPipelineLayout");if(!vkDestroyPipelineLayout)return 77;
  vkDestroyShaderModule=(PFN_vkDestroyShaderModule)get(ins,"vkDestroyShaderModule");if(!vkDestroyShaderModule)return 77;
  vkDeviceWaitIdle=(PFN_vkDeviceWaitIdle)get(ins,"vkDeviceWaitIdle");if(!vkDeviceWaitIdle)return 77;
  vkEndCommandBuffer=(PFN_vkEndCommandBuffer)get(ins,"vkEndCommandBuffer");if(!vkEndCommandBuffer)return 77;
  vkEnumerateDeviceExtensionProperties=(PFN_vkEnumerateDeviceExtensionProperties)get(ins,"vkEnumerateDeviceExtensionProperties");if(!vkEnumerateDeviceExtensionProperties)return 77;
  vkEnumeratePhysicalDevices=(PFN_vkEnumeratePhysicalDevices)get(ins,"vkEnumeratePhysicalDevices");if(!vkEnumeratePhysicalDevices)return 77;
  vkFreeMemory=(PFN_vkFreeMemory)get(ins,"vkFreeMemory");if(!vkFreeMemory)return 77;
  vkGetBufferMemoryRequirements=(PFN_vkGetBufferMemoryRequirements)get(ins,"vkGetBufferMemoryRequirements");if(!vkGetBufferMemoryRequirements)return 77;
  vkGetDeviceQueue=(PFN_vkGetDeviceQueue)get(ins,"vkGetDeviceQueue");if(!vkGetDeviceQueue)return 77;
  vkGetImageMemoryRequirements=(PFN_vkGetImageMemoryRequirements)get(ins,"vkGetImageMemoryRequirements");if(!vkGetImageMemoryRequirements)return 77;
  vkGetPhysicalDeviceMemoryProperties=(PFN_vkGetPhysicalDeviceMemoryProperties)get(ins,"vkGetPhysicalDeviceMemoryProperties");if(!vkGetPhysicalDeviceMemoryProperties)return 77;
  vkGetPhysicalDeviceProperties=(PFN_vkGetPhysicalDeviceProperties)get(ins,"vkGetPhysicalDeviceProperties");if(!vkGetPhysicalDeviceProperties)return 77;
  vkGetPhysicalDeviceQueueFamilyProperties=(PFN_vkGetPhysicalDeviceQueueFamilyProperties)get(ins,"vkGetPhysicalDeviceQueueFamilyProperties");if(!vkGetPhysicalDeviceQueueFamilyProperties)return 77;
  vkMapMemory=(PFN_vkMapMemory)get(ins,"vkMapMemory");if(!vkMapMemory)return 77;
  vkQueueSubmit=(PFN_vkQueueSubmit)get(ins,"vkQueueSubmit");if(!vkQueueSubmit)return 77;
  vkResetFences=(PFN_vkResetFences)get(ins,"vkResetFences");if(!vkResetFences)return 77;
  vkUnmapMemory=(PFN_vkUnmapMemory)get(ins,"vkUnmapMemory");if(!vkUnmapMemory)return 77;
  vkWaitForFences=(PFN_vkWaitForFences)get(ins,"vkWaitForFences");if(!vkWaitForFences)return 77;
  uint32_t n = 0;
  CHECK(vkEnumeratePhysicalDevices(ins, &n, NULL));
  if (!n){vkDestroyInstance(ins,NULL);return 77;}
  VkPhysicalDevice *gpus = calloc(n, sizeof *gpus);
  CHECK(vkEnumeratePhysicalDevices(ins, &n, gpus));
  gpu=VK_NULL_HANDLE;
  for(uint32_t i=0;i<n;i++){VkPhysicalDeviceProperties candidate;vkGetPhysicalDeviceProperties(gpus[i],&candidate);
   if(candidate.apiVersion>=VK_API_VERSION_1_3&&(candidate.deviceType==VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU||candidate.deviceType==VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU)){gpu=gpus[i];break;}}
  if(!gpu){free(gpus);vkDestroyInstance(ins,NULL);puts("{\"status\":\"unsupported\",\"reason\":\"No hardware Vulkan 1.3 GPU\"}");return 77;}
  free(gpus);
  VkPhysicalDeviceProperties props;
  vkGetPhysicalDeviceProperties(gpu, &props);
  vkGetPhysicalDeviceQueueFamilyProperties(gpu, &n, NULL);
  VkQueueFamilyProperties *families = calloc(n, sizeof *families);
  vkGetPhysicalDeviceQueueFamilyProperties(gpu, &n, families);
  uint32_t family = 0;
  while (family < n && !(families[family].queueFlags & VK_QUEUE_GRAPHICS_BIT))
    family++;
  if (family == n){free(families);vkDestroyInstance(ins,NULL);return 77;}
  free(families);
  float priority = 1;
  VkDeviceQueueCreateInfo qi = {INFO(DEVICE_QUEUE_CREATE_INFO),
                                .queueFamilyIndex = family, .queueCount = 1,
                                .pQueuePriorities = &priority};
  PFN_vkGetPhysicalDeviceFeatures2 features2=(PFN_vkGetPhysicalDeviceFeatures2)get(ins,"vkGetPhysicalDeviceFeatures2");
  if(!features2){puts("{\"status\":\"unsupported\",\"reason\":\"No Vulkan 1.3 feature query\"}");return 77;}
  VkPhysicalDeviceDynamicRenderingFeatures dyn={INFO(PHYSICAL_DEVICE_DYNAMIC_RENDERING_FEATURES)};
  VkPhysicalDeviceFeatures2 features={INFO(PHYSICAL_DEVICE_FEATURES_2),.pNext=&dyn};
  features2(gpu,&features);
  if(!dyn.dynamicRendering){puts("{\"status\":\"unsupported\",\"reason\":\"dynamicRendering not supported\"}");vkDestroyInstance(ins,NULL);return 77;}
  vkCmdBeginRendering=(PFN_vkCmdBeginRendering)get(ins,"vkCmdBeginRendering");
  vkCmdEndRendering=(PFN_vkCmdEndRendering)get(ins,"vkCmdEndRendering");
  if(!vkCmdBeginRendering||!vkCmdEndRendering)return 77;
  fprintf(stderr,"device_api=%u.%u.%u dynamicRendering=1\n",VK_VERSION_MAJOR(props.apiVersion),VK_VERSION_MINOR(props.apiVersion),VK_VERSION_PATCH(props.apiVersion));
  dyn.dynamicRendering=VK_TRUE;
  VkDeviceCreateInfo di = {INFO(DEVICE_CREATE_INFO),.pNext=&dyn, .queueCreateInfoCount = 1,
                           .pQueueCreateInfos = &qi};
  const char *port = "VK_KHR_portability_subset";
  CHECK(vkEnumerateDeviceExtensionProperties(gpu, NULL, &n, NULL));
  VkExtensionProperties *ex = calloc(n, sizeof *ex);
  CHECK(vkEnumerateDeviceExtensionProperties(gpu, NULL, &n, ex));
  for (uint32_t i = 0; i < n; i++)
    if (!__builtin_strcmp(ex[i].extensionName, port)) {
      di.enabledExtensionCount = 1;
      di.ppEnabledExtensionNames = &port;
    }
  free(ex);
  CHECK(vkCreateDevice(gpu, &di, NULL, &dev));

  vkGetDeviceQueue(dev, family, 0, &q);

#define LOAD(n) n=(PFN_##n)get(ins,#n);if(!n)return 77;
 EXTRA(LOAD)
#undef LOAD
#if AR_LINEAR
 make_linear_target(w,h);
#else
 make_image(&image,&view,&pixels,w,h,VK_FORMAT_B8G8R8A8_UNORM,VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT|VK_IMAGE_USAGE_TRANSFER_SRC_BIT,VK_IMAGE_ASPECT_COLOR_BIT);
#endif
 make_image(&depth_image,&depth_view,&depth_mem,w,h,VK_FORMAT_D16_UNORM,VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT,VK_IMAGE_ASPECT_DEPTH_BIT);
 for(int i=0;i<BUFFER_COUNT;i++){if(AR_HUD&&i==6)continue;make_buffer(i,AR_REUSE&&i<3?VK_BUFFER_USAGE_STORAGE_BUFFER_BIT|VK_BUFFER_USAGE_VERTEX_BUFFER_BIT:i==7?VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT:i<4?VK_BUFFER_USAGE_VERTEX_BUFFER_BIT:i==4?VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT:VK_BUFFER_USAGE_TRANSFER_SRC_BIT);}
#if !AR_LINEAR
 VkBufferCreateInfo bi={INFO(BUFFER_CREATE_INFO),.size=AR_RGBA_BYTES,.usage=VK_BUFFER_USAGE_TRANSFER_DST_BIT};CHECK(vkCreateBuffer(dev,&bi,NULL,&readback));VkMemoryRequirements req;vkGetBufferMemoryRequirements(dev,readback,&req);transfer=allocate(req,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);CHECK(vkBindBufferMemory(dev,readback,transfer,0));CHECK(vkMapMemory(dev,transfer,0,AR_RGBA_BYTES,0,&data));
 #endif
 make_image(&tex_images[0],&tex_views[0],&tex_mem[0],96,128,VK_FORMAT_R8G8B8A8_UNORM,VK_IMAGE_USAGE_TRANSFER_DST_BIT|VK_IMAGE_USAGE_SAMPLED_BIT,VK_IMAGE_ASPECT_COLOR_BIT);
#if AR_HUD
 make_linear_hud();
#else
 make_image(&tex_images[1],&tex_views[1],&tex_mem[1],HUD_W,HUD_H,VK_FORMAT_R8G8B8A8_UNORM,VK_IMAGE_USAGE_TRANSFER_DST_BIT|VK_IMAGE_USAGE_SAMPLED_BIT,VK_IMAGE_ASPECT_COLOR_BIT);
#endif
 VkSamplerCreateInfo si={INFO(SAMPLER_CREATE_INFO),.magFilter=VK_FILTER_LINEAR,.minFilter=VK_FILTER_LINEAR,.mipmapMode=VK_SAMPLER_MIPMAP_MODE_NEAREST,.addressModeU=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,.addressModeV=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,.addressModeW=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,.maxLod=0};CHECK(vkCreateSampler(dev,&si,NULL,&sampler));
 VkDescriptorSetLayoutBinding bindings[3]={{.binding=0,.descriptorType=VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,.descriptorCount=1,.stageFlags=VK_SHADER_STAGE_VERTEX_BIT|(AR_FAST?VK_SHADER_STAGE_FRAGMENT_BIT:0)},{.binding=1,.descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,.descriptorCount=1,.stageFlags=VK_SHADER_STAGE_FRAGMENT_BIT}};
 bindings[2]=(VkDescriptorSetLayoutBinding){.binding=2,.descriptorType=VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,.descriptorCount=1,.stageFlags=VK_SHADER_STAGE_VERTEX_BIT};
 VkDescriptorSetLayoutCreateInfo dl={INFO(DESCRIPTOR_SET_LAYOUT_CREATE_INFO),.bindingCount=2+AR_REUSE,.pBindings=bindings};CHECK(vkCreateDescriptorSetLayout(dev,&dl,NULL,&dlayout));
 VkDescriptorPoolSize ps[3]={{VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,SET_COUNT},{VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,SET_COUNT},{VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,SET_COUNT}};VkDescriptorPoolCreateInfo dp={INFO(DESCRIPTOR_POOL_CREATE_INFO),.maxSets=SET_COUNT,.poolSizeCount=2+AR_REUSE,.pPoolSizes=ps};CHECK(vkCreateDescriptorPool(dev,&dp,NULL,&dpool));
 VkDescriptorSetLayout layouts[4]={dlayout,dlayout,dlayout,dlayout};VkDescriptorSetAllocateInfo da={INFO(DESCRIPTOR_SET_ALLOCATE_INFO),.descriptorPool=dpool,.descriptorSetCount=SET_COUNT,.pSetLayouts=layouts};CHECK(vkAllocateDescriptorSets(dev,&da,dsets));
 for(int i=0;i<SET_COUNT;i++){VkDescriptorBufferInfo ub={buffers[4],0,96};VkDescriptorImageInfo ti={sampler,tex_views[i==1],AR_HUD&&i==1?VK_IMAGE_LAYOUT_GENERAL:VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};VkWriteDescriptorSet wr[3]={{INFO(WRITE_DESCRIPTOR_SET),.dstSet=dsets[i],.dstBinding=0,.descriptorCount=1,.descriptorType=VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,.pBufferInfo=&ub},{INFO(WRITE_DESCRIPTOR_SET),.dstSet=dsets[i],.dstBinding=1,.descriptorCount=1,.descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,.pImageInfo=&ti}};
  // Sky and HUD use sets 0 and 1. Opaque, alpha, additive use 0, 2, 3.
  unsigned slot=i>=2?i-1:0;
#if SUN_PUFF
  if(i==3)slot=0; // Puff parameters remain in the same bounded opaque buffer.
#endif
  VkDescriptorBufferInfo geometry={buffers[slot],0,sizes[slot]};
  wr[2]=(VkWriteDescriptorSet){INFO(WRITE_DESCRIPTOR_SET),.dstSet=dsets[i],.dstBinding=2,
      .descriptorCount=1,.descriptorType=VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,.pBufferInfo=&geometry};
  vkUpdateDescriptorSets(dev,2+AR_REUSE,wr,0,NULL);
 }
 VkPushConstantRange push={VK_SHADER_STAGE_VERTEX_BIT,0,4};VkPipelineLayoutCreateInfo li={INFO(PIPELINE_LAYOUT_CREATE_INFO),.setLayoutCount=1,.pSetLayouts=&dlayout,.pushConstantRangeCount=1,.pPushConstantRanges=&push};CHECK(vkCreatePipelineLayout(dev,&li,NULL,&layout));
 ar_cache_open(get,&props);
 double pipeline_start=now();
 VkShaderModule vs=module("vertex"),fs=module("fragment"),ts=module("texture");
#if AR_FAST
#if AR_REUSE
 VkShaderModule shared=module("shared");
#if SUN_INK
 VkShaderModule ink=module("ink"),geometry=module("geometry");
#endif
#if AR_DETAIL || SUN_PUFF
 VkShaderModule material=module("material");
#endif
#endif
 VkShaderModule cv=module("color"),sv=module("skyvertex"),sf=module("skyfragment"),hv=module("hud");
#endif
 VkVertexInputBindingDescription vb={0,16,VK_VERTEX_INPUT_RATE_VERTEX};VkVertexInputAttributeDescription at[2]={{0,0,VK_FORMAT_R32G32B32_SFLOAT,0},{1,0,VK_FORMAT_R8G8B8A8_UNORM,12}};
 VkPipelineVertexInputStateCreateInfo vertex={INFO(PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO),.vertexBindingDescriptionCount=1,.pVertexBindingDescriptions=&vb,.vertexAttributeDescriptionCount=2,.pVertexAttributeDescriptions=at};
 VkPipelineInputAssemblyStateCreateInfo input={INFO(PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO),.topology=VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};VkViewport vp={0,0,w,h,0,1};VkRect2D area={{0,0},{w,h}};VkPipelineViewportStateCreateInfo viewport={INFO(PIPELINE_VIEWPORT_STATE_CREATE_INFO),.viewportCount=1,.pViewports=&vp,.scissorCount=1,.pScissors=&area};VkPipelineRasterizationStateCreateInfo raster={INFO(PIPELINE_RASTERIZATION_STATE_CREATE_INFO),.lineWidth=1};VkPipelineMultisampleStateCreateInfo multi={INFO(PIPELINE_MULTISAMPLE_STATE_CREATE_INFO),.rasterizationSamples=VK_SAMPLE_COUNT_1_BIT};
 VkFormat fmt=VK_FORMAT_B8G8R8A8_UNORM;VkPipelineRenderingCreateInfo rendering={INFO(PIPELINE_RENDERING_CREATE_INFO),.colorAttachmentCount=1,.pColorAttachmentFormats=&fmt,.depthAttachmentFormat=VK_FORMAT_D16_UNORM};
 for(int i=0;i<6;i++){VkPipelineShaderStageCreateInfo stages[2]={{INFO(PIPELINE_SHADER_STAGE_CREATE_INFO),.stage=VK_SHADER_STAGE_VERTEX_BIT,.module=vs,.pName="main"},{INFO(PIPELINE_SHADER_STAGE_CREATE_INFO),.stage=VK_SHADER_STAGE_FRAGMENT_BIT,.module=(i==0||i==5)?ts:fs,.pName="main"}};
#if AR_FAST
 stages[0].module=i==0?sv:i==5?hv:cv;stages[1].module=i==0?sf:i==5?ts:fs;
 vertex.vertexBindingDescriptionCount=(i==0||i==5)?0:1;vertex.vertexAttributeDescriptionCount=(i==0||i==5)?0:2;
#endif
#if AR_REUSE
 if(i>=1&&i<=3){
  stages[0].module=shared;
#if AR_DETAIL || SUN_PUFF
#if SUN_PUFF
  if(i==3)stages[1].module=material;
#if SUN_INK
  if(i==1){stages[0].module=geometry;stages[1].module=ink;}
#endif
#else
  if(i==1)stages[1].module=material;
#endif
#endif
  vertex.vertexBindingDescriptionCount=vertex.vertexAttributeDescriptionCount=0;
 }
#endif
 VkPipelineDepthStencilStateCreateInfo ds={INFO(PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO),.depthTestEnable=(i>=1&&i<=3)||(AR_FAST&&i==0),.depthWriteEnable=i==1||(AR_FAST&&i==0),.depthCompareOp=AR_FAST&&i==0?VK_COMPARE_OP_ALWAYS:VK_COMPARE_OP_LESS_OR_EQUAL};
 int blend=i>=2;
#if SUN_INK
 if(i==1)blend=1;
#endif
#if SUN_PUFF
 if(i==3){ds.depthWriteEnable=VK_TRUE;blend=0;}
#endif
 VkPipelineColorBlendAttachmentState ba={.colorWriteMask=15,.blendEnable=blend,.srcColorBlendFactor=VK_BLEND_FACTOR_SRC_ALPHA,.dstColorBlendFactor=i==3?VK_BLEND_FACTOR_ONE:VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,.colorBlendOp=VK_BLEND_OP_ADD,.srcAlphaBlendFactor=VK_BLEND_FACTOR_ONE,.dstAlphaBlendFactor=VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,.alphaBlendOp=VK_BLEND_OP_ADD};VkPipelineColorBlendStateCreateInfo bs={INFO(PIPELINE_COLOR_BLEND_STATE_CREATE_INFO),.attachmentCount=1,.pAttachments=&ba};VkGraphicsPipelineCreateInfo pi={INFO(GRAPHICS_PIPELINE_CREATE_INFO),.pNext=&rendering,.stageCount=2,.pStages=stages,.pVertexInputState=&vertex,.pInputAssemblyState=&input,.pViewportState=&viewport,.pRasterizationState=&raster,.pMultisampleState=&multi,.pDepthStencilState=&ds,.pColorBlendState=&bs,.layout=layout};CHECK(vkCreateGraphicsPipelines(dev,ar_pipeline_cache,1,&pi,NULL,&pipes[i]));}
#if AR_FAST
#if AR_REUSE
 vkDestroyShaderModule(dev,shared,NULL);
#if SUN_INK
 vkDestroyShaderModule(dev,ink,NULL);vkDestroyShaderModule(dev,geometry,NULL);
#endif
#if AR_DETAIL || SUN_PUFF
 vkDestroyShaderModule(dev,material,NULL);
#endif
#endif
 vkDestroyShaderModule(dev,cv,NULL);vkDestroyShaderModule(dev,sv,NULL);vkDestroyShaderModule(dev,sf,NULL);vkDestroyShaderModule(dev,hv,NULL);
#endif
 vkDestroyShaderModule(dev,vs,NULL);vkDestroyShaderModule(dev,fs,NULL);vkDestroyShaderModule(dev,ts,NULL);
 if(ar_cache_path[0])fprintf(stderr,"PIPE_CACHE pipelines_ms=%.3f\n",now()-pipeline_start);
 ar_cache_save(&props);
 VkCommandPoolCreateInfo cp={INFO(COMMAND_POOL_CREATE_INFO),.flags=VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,.queueFamilyIndex=family};CHECK(vkCreateCommandPool(dev,&cp,NULL,&pool));VkCommandBufferAllocateInfo ca={INFO(COMMAND_BUFFER_ALLOCATE_INFO),.commandPool=pool,.commandBufferCount=1};CHECK(vkAllocateCommandBuffers(dev,&ca,&cmd));
#ifndef VIOLET_OFFLINE_RECORD
 VkFenceCreateInfo fi={INFO(FENCE_CREATE_INFO)};CHECK(vkCreateFence(dev,&fi,NULL,&fence));
#endif
#if AR_HUD && !defined(VIOLET_OFFLINE_RECORD) && !defined(VIOLET_MESH_PHONE)
 // The host performs the initial PREINITIALIZED transition once. The phone
 // service materializes its image from captured GENERAL-state instructions.
 VkCommandBufferBeginInfo initbi={INFO(COMMAND_BUFFER_BEGIN_INFO)};CHECK(vkBeginCommandBuffer(cmd,&initbi));image_barrier(tex_images[1],VK_IMAGE_ASPECT_COLOR_BIT,VK_IMAGE_LAYOUT_PREINITIALIZED,VK_IMAGE_LAYOUT_GENERAL,VK_ACCESS_HOST_WRITE_BIT,VK_ACCESS_SHADER_READ_BIT,VK_PIPELINE_STAGE_HOST_BIT,VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT);CHECK(vkEndCommandBuffer(cmd));VkSubmitInfo initial={INFO(SUBMIT_INFO),.commandBufferCount=1,.pCommandBuffers=&cmd};CHECK(vkQueueSubmit(q,1,&initial,fence));CHECK(vkWaitForFences(dev,1,&fence,VK_TRUE,5000000000ULL));CHECK(vkResetFences(dev,1,&fence));
#endif
 fprintf(stderr,"Arrakis Vulkan1.3 %ux%u started %.2fms\n",w,h,now()-start);return 0;
}
static void make_buffer(int i,VkBufferUsageFlags usage){VkBufferCreateInfo b={INFO(BUFFER_CREATE_INFO),.size=sizes[i],.usage=usage};CHECK(vkCreateBuffer(dev,&b,NULL,&buffers[i]));VkMemoryRequirements r;vkGetBufferMemoryRequirements(dev,buffers[i],&r);memories[i]=allocate(r,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);CHECK(vkBindBufferMemory(dev,buffers[i],memories[i],0));CHECK(vkMapMemory(dev,memories[i],0,sizes[i],0,&maps[i]));memset(maps[i],0,sizes[i]);}
static void make_image(VkImage *im,VkImageView *vw,VkDeviceMemory *mem,uint32_t w,uint32_t h,VkFormat fmt,VkImageUsageFlags usage,VkImageAspectFlags aspect){VkImageCreateInfo ci={INFO(IMAGE_CREATE_INFO),.imageType=VK_IMAGE_TYPE_2D,.format=fmt,.extent={w,h,1},.mipLevels=1,.arrayLayers=1,.samples=VK_SAMPLE_COUNT_1_BIT,.tiling=VK_IMAGE_TILING_OPTIMAL,.usage=usage};CHECK(vkCreateImage(dev,&ci,NULL,im));VkMemoryRequirements r;vkGetImageMemoryRequirements(dev,*im,&r);*mem=allocate(r,VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);CHECK(vkBindImageMemory(dev,*im,*mem,0));VkImageViewCreateInfo vi={INFO(IMAGE_VIEW_CREATE_INFO),.image=*im,.viewType=VK_IMAGE_VIEW_TYPE_2D,.format=fmt,.subresourceRange={aspect,0,1,0,1}};CHECK(vkCreateImageView(dev,&vi,NULL,vw));}
#if AR_LINEAR
static void make_linear_target(uint32_t w,uint32_t h){
 VkImageCreateInfo ci={INFO(IMAGE_CREATE_INFO),.flags=VK_IMAGE_CREATE_ALIAS_BIT,.imageType=VK_IMAGE_TYPE_2D,.format=VK_FORMAT_B8G8R8A8_UNORM,.extent={w,h,1},.mipLevels=1,.arrayLayers=1,.samples=VK_SAMPLE_COUNT_1_BIT,.tiling=VK_IMAGE_TILING_LINEAR,.usage=VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT};CHECK(vkCreateImage(dev,&ci,NULL,&image));
 VkImageSubresource sub={VK_IMAGE_ASPECT_COLOR_BIT,0,0};VkSubresourceLayout sl;vkGetImageSubresourceLayout(dev,image,&sub,&sl);linear_pitch=sl.rowPitch;linear_offset=sl.offset;
 fprintf(stderr,"AR_LINEAR pitch=%llu offset=%llu size=%llu bytes=%llu\n",(unsigned long long)sl.rowPitch,(unsigned long long)sl.offset,(unsigned long long)sl.size,(unsigned long long)(sl.rowPitch*h));
 if(sl.rowPitch<w*4||sl.size<sl.rowPitch*h){fprintf(stderr,"Unsupported linear image layout\n");exit(77);}
 VkBufferCreateInfo bc={INFO(BUFFER_CREATE_INFO),.size=sl.rowPitch*h,.usage=VK_BUFFER_USAGE_TRANSFER_SRC_BIT};CHECK(vkCreateBuffer(dev,&bc,NULL,&readback));VkMemoryRequirements ir,br;vkGetImageMemoryRequirements(dev,image,&ir);vkGetBufferMemoryRequirements(dev,readback,&br);if(sl.offset%br.alignment){fprintf(stderr,"Linear alias buffer offset alignment unsupported\n");exit(77);}ir.memoryTypeBits&=br.memoryTypeBits;if(ir.size<br.size+sl.offset)ir.size=br.size+sl.offset;
#ifdef VIOLET_MESH_PHONE
 pixels=allocate(ir,VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
#else
 pixels=allocate(ir,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
#endif
 CHECK(vkBindImageMemory(dev,image,pixels,0));CHECK(vkBindBufferMemory(dev,readback,pixels,sl.offset));transfer=pixels;
#ifndef VIOLET_MESH_PHONE
 CHECK(vkMapMemory(dev,pixels,0,ir.size,0,&data));data=(uint8_t*)data+sl.offset;
#endif
 VkImageViewCreateInfo vi={INFO(IMAGE_VIEW_CREATE_INFO),.image=image,.viewType=VK_IMAGE_VIEW_TYPE_2D,.format=VK_FORMAT_B8G8R8A8_UNORM,.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1}};CHECK(vkCreateImageView(dev,&vi,NULL,&view));
}
#endif
#if AR_HUD
static void make_linear_hud(void){
 VkImageCreateInfo ci={INFO(IMAGE_CREATE_INFO),.flags=VK_IMAGE_CREATE_ALIAS_BIT,.imageType=VK_IMAGE_TYPE_2D,.format=VK_FORMAT_R8G8B8A8_UNORM,.extent={720,1528,1},.mipLevels=1,.arrayLayers=1,.samples=VK_SAMPLE_COUNT_1_BIT,.tiling=VK_IMAGE_TILING_LINEAR,.usage=VK_IMAGE_USAGE_SAMPLED_BIT,.initialLayout=VK_IMAGE_LAYOUT_PREINITIALIZED};CHECK(vkCreateImage(dev,&ci,NULL,&tex_images[1]));
 VkImageSubresource sub={VK_IMAGE_ASPECT_COLOR_BIT,0,0};VkSubresourceLayout sl;vkGetImageSubresourceLayout(dev,tex_images[1],&sub,&sl);hud_pitch=sl.rowPitch;sizes[6]=hud_pitch*1528;
 fprintf(stderr,"AR_HUD pitch=%llu offset=%llu size=%llu\n",(unsigned long long)hud_pitch,(unsigned long long)sl.offset,(unsigned long long)sizes[6]);
 VkBufferCreateInfo bc={INFO(BUFFER_CREATE_INFO),.size=sizes[6],.usage=VK_BUFFER_USAGE_TRANSFER_SRC_BIT};CHECK(vkCreateBuffer(dev,&bc,NULL,&buffers[6]));VkMemoryRequirements ir,br;vkGetImageMemoryRequirements(dev,tex_images[1],&ir);vkGetBufferMemoryRequirements(dev,buffers[6],&br);if(sl.offset%br.alignment||hud_pitch<720*4||sl.size<sizes[6])exit(77);ir.memoryTypeBits&=br.memoryTypeBits;if(ir.size<br.size+sl.offset)ir.size=br.size+sl.offset;
 tex_mem[1]=memories[6]=allocate(ir,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);CHECK(vkBindImageMemory(dev,tex_images[1],tex_mem[1],0));CHECK(vkBindBufferMemory(dev,buffers[6],memories[6],sl.offset));CHECK(vkMapMemory(dev,memories[6],0,ir.size,0,&maps[6]));maps[6]=(uint8_t*)maps[6]+sl.offset;memset(maps[6],0,sizes[6]);memset(hud_rows,0,sizeof hud_rows);
 VkImageViewCreateInfo vi={INFO(IMAGE_VIEW_CREATE_INFO),.image=tex_images[1],.viewType=VK_IMAGE_VIEW_TYPE_2D,.format=VK_FORMAT_R8G8B8A8_UNORM,.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1}};CHECK(vkCreateImageView(dev,&vi,NULL,&tex_views[1]));
}
#endif
static void image_barrier(VkImage im,VkImageAspectFlags aspect,VkImageLayout old,VkImageLayout new,VkAccessFlags src,VkAccessFlags dst,VkPipelineStageFlags a,VkPipelineStageFlags b){VkImageMemoryBarrier mb={INFO(IMAGE_MEMORY_BARRIER),.srcAccessMask=src,.dstAccessMask=dst,.oldLayout=old,.newLayout=new,.srcQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED,.dstQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED,.image=im,.subresourceRange={aspect,0,1,0,1}};vkCmdPipelineBarrier(cmd,a,b,0,0,NULL,0,NULL,1,&mb);}
#ifdef VIOLET_MESH_PHONE
#include "../capture/damage.h"
ArDamageBytes ar_damage_bytes;
static unsigned bands;
#endif
#if AR_DETAIL
// The sky is opaque. Its fourth channel carries a repeating, filtered
// relief tile. Keep the texture allocation and command layout unchanged.
static void sand_tile(uint8_t *rgba) {
 static uint8_t tile[96*128];
 static int ready;
 if (!ready) {
  uint32_t state=89;
  for (int y=0;y<128;y++) for(int x=0;x<96;x++){
   float u=x/95.f,v=y/127.f;
   float t=6.2831853f*(6*u+.18f*sinf(6.2831853f*(v+u))+.076f*sinf(18.84956f*v));
   float ridge=cosf(t)*.47f+.12f*cosf(t*2.f);
   state=1664525u*state+1013904223u;
   float noise=(float)(state>>24)-127.f;
   tile[96*y+x]=(uint8_t)(128.f+112.f*ridge+.42f*noise);
  }
  for(int y=0;y<128;y++)tile[96*y+95]=tile[96*y];
  memcpy(tile+96*127,tile,96);
  ready=1;
 }
 for(int i=0;i<96*128;i++)rgba[4*i+3]=tile[i];
}
#endif
static void pack_vertices(unsigned slot,const void *data,uint32_t count){
 PackedVertex *out=maps[slot];
#ifdef VIOLET_MESH_PHONE
 // Shrinking a batch clears its old tail. Include it in this frame's upload.
 if(slot<3)ar_damage_bytes.vertices[slot]=(count>previous_vertices[slot]?count:previous_vertices[slot])*sizeof *out;
#endif
 for(uint32_t i=0;i<count;i++){ArVertex value;memcpy(&value,(const uint8_t*)data+i*sizeof value,sizeof value);const ArVertex *v=&value;out[i].x=v->x;out[i].y=v->y;out[i].z=v->z;const float *color=&v->r;for(int c=0;c<4;c++){float v=color[c];out[i].rgba[c]=v<=0?0:v>=1?255:(uint8_t)(v*255.f+.5f);}}
 if(count<previous_vertices[slot])memset(out+count,0,(previous_vertices[slot]-count)*sizeof *out);
 previous_vertices[slot]=count;
}
static void update_hud_rows(const ArFrame *f,uint32_t first,uint32_t last){
 if(first>1528)first=1528;if(last>1528)last=1528;
#if AR_HUD
#ifdef VIOLET_MESH_PHONE
 ar_damage_bytes.first[bands]=first*hud_pitch;
 ar_damage_bytes.end[bands++]=last*hud_pitch;
#endif
 for(uint32_t y=first;y<last;y++){const uint8_t *src=f->hud+y*720*4;memcpy((uint8_t*)maps[6]+y*hud_pitch,src,720*4);uint8_t occupied=0;for(unsigned x=0;x<720;x++)occupied|=src[x*4+3];hud_rows[y]=occupied;}
#else
 uint8_t *hud=maps[6];for(uint32_t y=first/2;y<(last+1)/2;y++)for(uint32_t x=0;x<HUD_W;x++){unsigned sum[4]={0};for(unsigned dy=0;dy<2;dy++)for(unsigned dx=0;dx<2;dx++){const uint8_t*p=f->hud+4*((y*2+dy)*720+x*2+dx);sum[3]+=p[3];for(int c=0;c<3;c++)sum[c]+=p[c]*p[3];}uint8_t*out=hud+4*(y*HUD_W+x);for(int c=0;c<3;c++)out[c]=sum[3]?sum[c]/sum[3]:0;out[3]=sum[3]/4;}
#endif
}
#if AR_REUSE
int ar_record(const ArFrame *f){return ar_record_shared(f,NULL);}
int ar_record_shared(const ArFrame *f,const ArBatches *batches){
#else
int ar_record(const ArFrame *f){
#endif
 if(!f)return 1;
#if AR_FAST
 // The original Arrakis exporter already projects vertices into clip space.
 // Reject any other transform instead of silently rendering it incorrectly.
 for(unsigned i=0;i<16;i++)if(f->mvp[i]!=(i%5==0?1.f:0.f))return 1;
#endif
 if(f->opaque_count>AR_OPAQUE||f->alpha_count>AR_ALPHA||f->additive_count>AR_ADDITIVE||f->opaque_count%3||f->alpha_count%3||f->additive_count%3)return 1;
#if AR_INDIRECT
 VkDrawIndirectCommand draws[3]={{f->opaque_count,1,0,0},{f->alpha_count,1,0,0},{f->additive_count,1,0,0}};
 #if !AR_REUSE
 memcpy(maps[7],draws,sizeof draws);
 #endif
#endif
#if AR_REUSE
 // The fixed identity projection leaves room for three topology records.
 // Standalone frame exports still contain expanded triangle lists.
#if SUN_PUFF
 if(f->additive_count || (batches && batches->domes>third_capacity/6))return 1;
#endif
 if(batches){
  for(unsigned i=0;i<3;i++){
   ArTopology t=batches->layout[i];
   uint32_t count=draws[i].vertexCount;
#if SUN_PUFF
   enum { dome_indices=6, dome_points=3 };
#else
   enum { dome_indices=216, dome_points=49 };
#endif
   uint32_t domes=0;
#ifdef SUNSLIP_VK
   if(i==0)domes=batches->domes;
   if(domes>1111 || domes>count/dome_indices || t.grid>count-domes*dome_indices || t.triangles<t.grid+domes*dome_indices)return 1;
   if(t.grid){
    if(!t.columns || t.columns>t.grid/6 || (t.grid/6)%t.columns ||
       (uint64_t)(t.columns+1)*(t.grid/6/t.columns+1)!=t.points)return 1;
   }
#endif
   if(t.grid>t.triangles || t.triangles>count || t.grid%6 || t.triangles%6 ||
      t.points>t.grid || (t.grid && !t.columns) ||
      t.points+domes*dome_points+(t.triangles-t.grid-domes*dome_indices)/6*4+(count-t.triangles)!=batches->count[i] ||
      (batches->count[i] && !batches->vertices[i]))return 1;
  }
  // Validate all three streams before changing any pending draw.
  for(unsigned i=0;i<3;i++)pack_vertices(i,batches->vertices[i],batches->count[i]);
#if SUN_PUFF
  puff_bounds((PackedVertex*)maps[0]+batches->layout[0].points,batches->domes);
  draws[0].vertexCount-=batches->domes*6;
  draws[2].vertexCount=batches->domes*6;
#endif
  memcpy(maps[4],batches->layout,sizeof batches->layout);
#ifdef SUNSLIP_VK
  ((float*)maps[4])[12]=(float)batches->domes;
#endif
#if AR_DETAIL
  memcpy((float *)maps[4]+12,batches->camera,sizeof batches->camera);
  ((float *)maps[4])[17]=batches->half_width_over_focal;
#endif
 }else
#endif
 {
  pack_vertices(0,f->opaque,f->opaque_count);
  pack_vertices(1,f->alpha,f->alpha_count);
  pack_vertices(2,f->additive,f->additive_count);
#if AR_REUSE
  memset(maps[4],0,64);
#else
  memcpy(maps[4],f->mvp,64);
#endif
 }
#if AR_REUSE
 memcpy(maps[7],draws,sizeof draws);
#endif
 pack_vertices(3,f->wash,6);
 ((float*)maps[4])[16]=f->sky_end/1528.f;memcpy(maps[5],f->sky,AR_SKY_BYTES);
#if AR_DETAIL
 sand_tile(maps[5]);
#endif
#ifdef VIOLET_MESH_PHONE
 bands=0;
 ar_damage_bytes.end[0]=AR_HUD?0:sizeof f->hud;
 ar_damage_bytes.end[1]=0;
#endif
 uint32_t epoch=arrakis_game_hud_epoch();
 if(!hud_valid||epoch!=hud_epoch){update_hud_rows(f,0,1528);hud_valid=1;hud_epoch=epoch;}
 else{ArDamage damage[2];unsigned count=arrakis_game_hud_damage(damage);if(count>2)return 1;for(unsigned i=0;i<count;i++)update_hud_rows(f,damage[i].y,damage[i].y+damage[i].h);}
#if AR_HUD
 // Split at the longest completely transparent row gap. All nonzero rows
 // remain inside one of these two quads; an empty HUD yields degenerates.
 uint32_t first=1528,last=0,gap_first=0,gap_len=0,run=0;
 for(uint32_t y=0;y<1528;y++){if(hud_rows[y]){if(first==1528)first=y;last=y+1;run=0;}else{run++;if(first<1528&&run>gap_len){gap_len=run;gap_first=y+1-run;}}}
 if(gap_first+gap_len>=last){gap_first=last;gap_len=0;run=0;for(uint32_t y=first;y<last;y++){if(hud_rows[y])run=0;else if(++run>gap_len){gap_len=run;gap_first=y+1-run;}}}
 float *bounds=(float*)maps[4]+20;
 if(first>=last){bounds[0]=bounds[1]=bounds[2]=bounds[3]=0;}
 else{bounds[0]=first/1528.f;bounds[1]=gap_first/1528.f;bounds[2]=(gap_first+gap_len)/1528.f;bounds[3]=last/1528.f;}
#endif
#ifdef VIOLET_MESH_PHONE
 // The recorded draws have constant sizes. Every mutable input lives in
 // mapped buffers, and the preceding submission has completed synchronously.
 static VkCommandBuffer recorded;
 if(recorded==cmd)return 0;
 recorded=cmd;
#endif
 clear_float[0]=.09f;clear_float[1]=.07f;clear_float[2]=.12f;clear_float[3]=1;
 CHECK(vkResetCommandBuffer(cmd,0));VkCommandBufferBeginInfo bi={INFO(COMMAND_BUFFER_BEGIN_INFO),.flags=0};CHECK(vkBeginCommandBuffer(cmd,&bi));
 VkMemoryBarrier host={INFO(MEMORY_BARRIER),.srcAccessMask=VK_ACCESS_HOST_WRITE_BIT,.dstAccessMask=VK_ACCESS_VERTEX_ATTRIBUTE_READ_BIT|VK_ACCESS_SHADER_READ_BIT|VK_ACCESS_UNIFORM_READ_BIT|VK_ACCESS_TRANSFER_READ_BIT|VK_ACCESS_INDIRECT_COMMAND_READ_BIT};vkCmdPipelineBarrier(cmd,VK_PIPELINE_STAGE_HOST_BIT,VK_PIPELINE_STAGE_VERTEX_INPUT_BIT|VK_PIPELINE_STAGE_VERTEX_SHADER_BIT|VK_PIPELINE_STAGE_TRANSFER_BIT|VK_PIPELINE_STAGE_DRAW_INDIRECT_BIT,0,1,&host,0,NULL,0,NULL);
 for(int i=0;i<(AR_HUD?1:2);i++){image_barrier(tex_images[i],VK_IMAGE_ASPECT_COLOR_BIT,VK_IMAGE_LAYOUT_UNDEFINED,VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,0,VK_ACCESS_TRANSFER_WRITE_BIT,VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,VK_PIPELINE_STAGE_TRANSFER_BIT);VkBufferImageCopy c={.imageSubresource={VK_IMAGE_ASPECT_COLOR_BIT,0,0,1},.imageExtent={i?HUD_W:96,i?HUD_H:128,1}};vkCmdCopyBufferToImage(cmd,buffers[5+i],tex_images[i],VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,1,&c);image_barrier(tex_images[i],VK_IMAGE_ASPECT_COLOR_BIT,VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,VK_ACCESS_TRANSFER_WRITE_BIT,VK_ACCESS_SHADER_READ_BIT,VK_PIPELINE_STAGE_TRANSFER_BIT,VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT);}
#if AR_HUD
 image_barrier(tex_images[1],VK_IMAGE_ASPECT_COLOR_BIT,VK_IMAGE_LAYOUT_GENERAL,VK_IMAGE_LAYOUT_GENERAL,VK_ACCESS_HOST_WRITE_BIT,VK_ACCESS_SHADER_READ_BIT,VK_PIPELINE_STAGE_HOST_BIT,VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT);
#endif
 image_barrier(image,VK_IMAGE_ASPECT_COLOR_BIT,VK_IMAGE_LAYOUT_UNDEFINED,VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,0,VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT);image_barrier(depth_image,VK_IMAGE_ASPECT_DEPTH_BIT,VK_IMAGE_LAYOUT_UNDEFINED,VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,0,VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT,VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT);
 VkRenderingAttachmentInfo color={INFO(RENDERING_ATTACHMENT_INFO),.imageView=view,.imageLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,.loadOp=AR_FAST?VK_ATTACHMENT_LOAD_OP_DONT_CARE:VK_ATTACHMENT_LOAD_OP_CLEAR,.storeOp=VK_ATTACHMENT_STORE_OP_STORE};memcpy(color.clearValue.color.float32,clear_float,16);VkRenderingAttachmentInfo depth={INFO(RENDERING_ATTACHMENT_INFO),.imageView=depth_view,.imageLayout=VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,.loadOp=AR_FAST?VK_ATTACHMENT_LOAD_OP_DONT_CARE:VK_ATTACHMENT_LOAD_OP_CLEAR,.storeOp=VK_ATTACHMENT_STORE_OP_DONT_CARE,.clearValue.depthStencil={1,0}};VkRenderingInfo ri={INFO(RENDERING_INFO),.renderArea={{0,0},{AR_WIDTH,AR_HEIGHT}},.layerCount=1,.colorAttachmentCount=1,.pColorAttachments=&color,.pDepthAttachment=&depth};vkCmdBeginRendering(cmd,&ri);
 const uint32_t counts[6]={6,AR_OPAQUE,AR_ALPHA,AR_ADDITIVE,6,AR_HUD?12:6};const int slots[6]={3,0,1,2,3,AR_HUD?0:3};for(uint32_t pass=0;pass<6;pass++){
#if SUN_PUFF
 const uint32_t order[6]={0,1,3,2,4,5};
 uint32_t i=order[pass];
#else
 uint32_t i=pass;
#endif
 VkDeviceSize off=0;vkCmdBindPipeline(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,pipes[i]);vkCmdBindDescriptorSets(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,layout,0,1,&dsets[AR_REUSE&&(i==2||i==3)?i:(i==5)],0,NULL);vkCmdPushConstants(cmd,layout,VK_SHADER_STAGE_VERTEX_BIT,0,4,&i);vkCmdBindVertexBuffers(cmd,0,1,&buffers[slots[i]],&off);
#if AR_INDIRECT
 if(i>=1&&i<=3)vkCmdDrawIndirect(cmd,buffers[7],(i-1)*sizeof(VkDrawIndirectCommand),1,sizeof(VkDrawIndirectCommand));else
#endif
 vkCmdDraw(cmd,counts[i],1,0,0);}vkCmdEndRendering(cmd);
#if AR_LINEAR
 image_barrier(image,VK_IMAGE_ASPECT_COLOR_BIT,VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,VK_IMAGE_LAYOUT_GENERAL,VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,VK_ACCESS_HOST_READ_BIT,VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,VK_PIPELINE_STAGE_HOST_BIT);
#else
 image_barrier(image,VK_IMAGE_ASPECT_COLOR_BIT,VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,VK_ACCESS_TRANSFER_READ_BIT,VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,VK_PIPELINE_STAGE_TRANSFER_BIT);VkBufferImageCopy copy={.imageSubresource={VK_IMAGE_ASPECT_COLOR_BIT,0,0,1},.imageExtent={AR_WIDTH,AR_HEIGHT,1}};vkCmdCopyImageToBuffer(cmd,image,VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,readback,1,&copy);VkMemoryBarrier end={INFO(MEMORY_BARRIER),.srcAccessMask=VK_ACCESS_TRANSFER_WRITE_BIT,.dstAccessMask=VK_ACCESS_HOST_READ_BIT};vkCmdPipelineBarrier(cmd,VK_PIPELINE_STAGE_TRANSFER_BIT,VK_PIPELINE_STAGE_HOST_BIT,0,1,&end,0,NULL,0,NULL);
#endif
CHECK(vkEndCommandBuffer(cmd));return 0;}
int ar_capture(void){void *driver=dlopen(getenv("VIOLET_VULKAN_LIBRARY"),RTLD_NOW|RTLD_LOCAL);int(*record)(VkCommandBuffer)=dlsym(driver,"record_commands");void(*tag)(VkBuffer)=dlsym(driver,"record_readback");void(*buffer)(const char*,VkBuffer,size_t,size_t)=dlsym(driver,"record_buffer");if(!record)return 77;if(tag)tag(readback);if(buffer){const char*names[]={"opaque_vertices","alpha_vertices","additive_vertices","wash_vertices","uniforms","sky_texture","hud_texture","draw_counts"};for(int i=0;i<BUFFER_COUNT;i++)buffer(names[i],buffers[i],0,sizes[i]);}return record(cmd);}
int ar_submit(void *rgba,size_t len){
#ifdef VIOLET_OFFLINE_RECORD
 (void)rgba;(void)len;return 77;
#else
#ifndef VIOLET_MESH_PHONE
 if(!rgba||len<AR_RGBA_BYTES)return 1;
#endif
 VkSubmitInfo si={INFO(SUBMIT_INFO),.commandBufferCount=1,.pCommandBuffers=&cmd};
#ifdef VIOLET_MESH_PHONE
 if(vkQueueSubmit(q,1,&si,fence)!=VK_SUCCESS)return 1;
#else
 CHECK(vkQueueSubmit(q,1,&si,fence));
#endif
 CHECK(vkWaitForFences(dev,1,&fence,VK_TRUE,5000000000ULL));CHECK(vkResetFences(dev,1,&fence));
#ifndef VIOLET_MESH_PHONE
#if AR_LINEAR
 for(uint32_t y=0;y<AR_HEIGHT;y++)memcpy((uint8_t*)rgba+y*AR_WIDTH*4,(uint8_t*)data+y*linear_pitch,AR_WIDTH*4);
#else
 memcpy(rgba,data,AR_RGBA_BYTES);
#endif
#endif
 return 0;
#endif
}
int ar_close(void){CHECK(vkDeviceWaitIdle(dev));ar_cache_close();
#ifndef VIOLET_OFFLINE_RECORD
 vkDestroyFence(dev,fence,NULL);
#endif
 vkDestroyCommandPool(dev,pool,NULL);for(int i=0;i<6;i++)vkDestroyPipeline(dev,pipes[i],NULL);vkDestroyPipelineLayout(dev,layout,NULL);vkDestroyDescriptorPool(dev,dpool,NULL);vkDestroyDescriptorSetLayout(dev,dlayout,NULL);vkDestroySampler(dev,sampler,NULL);
 for(int i=0;i<BUFFER_COUNT;i++){vkUnmapMemory(dev,memories[i]);vkDestroyBuffer(dev,buffers[i],NULL);if(!(AR_HUD&&i==6))vkFreeMemory(dev,memories[i],NULL);}for(int i=0;i<2;i++){vkDestroyImageView(dev,tex_views[i],NULL);vkDestroyImage(dev,tex_images[i],NULL);vkFreeMemory(dev,tex_mem[i],NULL);}vkDestroyImageView(dev,view,NULL);vkDestroyImage(dev,image,NULL);
#if !AR_LINEAR
 vkFreeMemory(dev,pixels,NULL);
#endif
vkDestroyImageView(dev,depth_view,NULL);vkDestroyImage(dev,depth_image,NULL);vkFreeMemory(dev,depth_mem,NULL);
#if !defined(VIOLET_MESH_PHONE) || !AR_LINEAR
 vkUnmapMemory(dev,transfer);
#endif
 vkDestroyBuffer(dev,readback,NULL);vkFreeMemory(dev,transfer,NULL);vkDestroyDevice(dev,NULL);vkDestroyInstance(ins,NULL);return 0;}
#ifndef AR_LIBRARY
int main(int argc,char **argv){ArFrame *f=calloc(1,sizeof *f);if(argc>1){FILE*in=fopen(argv[1],"rb");if(!in||fread(f,sizeof *f,1,in)!=1)return 2;fclose(in);}else{for(int i=0;i<4;i++)f->mvp[i*5]=1;f->sky_end=1528;f->clear_color=0xff12213a;for(unsigned i=0;i<AR_SKY_BYTES;i+=4){f->sky[i]=50;f->sky[i+1]=90;f->sky[i+2]=130;f->sky[i+3]=255;}ArVertex t[3]={{-.7f,-.7f,.5f,0,1,0,0,1},{.7f,-.7f,.5f,0,0,1,0,1},{0,.7f,.5f,0,0,0,1,1}};memcpy(f->opaque,t,sizeof t);f->opaque_count=3;}int r=ar_init();if(r)return r;r=ar_record(f);if(r)return r;
#ifdef VIOLET_OFFLINE_RECORD
 return ar_capture();
#else
 void*out=malloc(AR_RGBA_BYTES);r=ar_submit(out,AR_RGBA_BYTES);const char*path=getenv("AR_RGBA");if(path){FILE*fp=fopen(path,"wb");fwrite(out,AR_RGBA_BYTES,1,fp);fclose(fp);}return r;
#endif
}
#endif
