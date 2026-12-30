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
#include "play.h"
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
static VkPipelineShaderStageCreateInfo stages[2];
static VkPipeline pipe;
static VkCommandPool pool;
static VkCommandBuffer cmd;
static VkFence fence;
static VkCommandBufferBeginInfo begin;
static VkRenderingAttachmentInfo attachment;
static VkRenderingInfo renderinginfo;
static VkImageMemoryBarrier tocolor;
static VkImageMemoryBarrier tocopy;
static VkBufferImageCopy copy;
static VkMemoryBarrier barrier;
static VkSubmitInfo submit;
static PFN_vkResetCommandBuffer vkResetCommandBuffer;
static VkPhysicalDevice gpu;
static VkDevice dev;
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
 const uint32_t *code=path[0]=='v'?vertex_shader:fragment_shader;
 size_t size=path[0]=='v'?sizeof(vertex_shader):sizeof(fragment_shader);
 VkShaderModuleCreateInfo ci={INFO(SHADER_MODULE_CREATE_INFO),.codeSize=size,.pCode=code};
 VkShaderModule m;CHECK(vkCreateShaderModule(dev,&ci,NULL,&m));return m;
}
int play_init(void) {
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
 printf("loader_api=%u.%u.%u\n",VK_VERSION_MAJOR(version),VK_VERSION_MINOR(version),VK_VERSION_PATCH(version));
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
  printf("device_api=%u.%u.%u dynamicRendering=1\n",VK_VERSION_MAJOR(props.apiVersion),VK_VERSION_MINOR(props.apiVersion),VK_VERSION_PATCH(props.apiVersion));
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
  VkFormat fmt = VK_FORMAT_R8G8B8A8_UNORM;
  VkImageCreateInfo im = {INFO(IMAGE_CREATE_INFO),
                          .imageType = VK_IMAGE_TYPE_2D,
                          .format = fmt,
                          .extent = {w, h, 1},
                          .mipLevels = 1,
                          .arrayLayers = 1,
                          .samples = VK_SAMPLE_COUNT_1_BIT,
                          .tiling = VK_IMAGE_TILING_OPTIMAL,
                          .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT |
                                   VK_IMAGE_USAGE_TRANSFER_SRC_BIT};

  CHECK(vkCreateImage(dev, &im, NULL, &image));
  VkMemoryRequirements req;
  vkGetImageMemoryRequirements(dev, image, &req);
  pixels = allocate(req, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
  CHECK(vkBindImageMemory(dev, image, pixels, 0));
  VkImageViewCreateInfo vi = {
      INFO(IMAGE_VIEW_CREATE_INFO), .image = image,
      .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = fmt,
      .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};

  CHECK(vkCreateImageView(dev, &vi, NULL, &view));
  VkBufferCreateInfo bi = {INFO(BUFFER_CREATE_INFO), .size = w * h * 4,
                           .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT};

  CHECK(vkCreateBuffer(dev, &bi, NULL, &readback));
  vkGetBufferMemoryRequirements(dev, readback, &req);
  transfer =
      allocate(req, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT |
                        VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
  CHECK(vkBindBufferMemory(dev, readback, transfer, 0));

  CHECK(vkMapMemory(dev, transfer, 0, bi.size, 0, &data));
  VkPushConstantRange push = {VK_SHADER_STAGE_FRAGMENT_BIT, 0, 64};
  VkPipelineLayoutCreateInfo li = {INFO(PIPELINE_LAYOUT_CREATE_INFO),
                                   .pushConstantRangeCount = 1,
                                   .pPushConstantRanges = &push};

  CHECK(vkCreatePipelineLayout(dev, &li, NULL, &layout));
  stages[0]=(VkPipelineShaderStageCreateInfo){INFO(PIPELINE_SHADER_STAGE_CREATE_INFO),.stage=VK_SHADER_STAGE_VERTEX_BIT,.module=module("vertex"),.pName="main"};
  stages[1]=(VkPipelineShaderStageCreateInfo){INFO(PIPELINE_SHADER_STAGE_CREATE_INFO),.stage=VK_SHADER_STAGE_FRAGMENT_BIT,.module=module("fragment"),.pName="main"};
  VkPipelineVertexInputStateCreateInfo vertex = {
      INFO(PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO)};
  VkPipelineInputAssemblyStateCreateInfo input = {
      INFO(PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO),
      .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
  VkViewport vp = {0, 0, w, h, 0, 1};
  VkRect2D area = {{0, 0}, {w, h}};
  VkPipelineViewportStateCreateInfo viewport = {
      INFO(PIPELINE_VIEWPORT_STATE_CREATE_INFO), .viewportCount = 1,
      .pViewports = &vp, .scissorCount = 1, .pScissors = &area};
  VkPipelineRasterizationStateCreateInfo raster = {
      INFO(PIPELINE_RASTERIZATION_STATE_CREATE_INFO), .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo multi = {
      INFO(PIPELINE_MULTISAMPLE_STATE_CREATE_INFO),
      .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState blend = {.colorWriteMask = 15};
  VkPipelineColorBlendStateCreateInfo color = {
      INFO(PIPELINE_COLOR_BLEND_STATE_CREATE_INFO), .attachmentCount = 1,
      .pAttachments = &blend};
  VkPipelineRenderingCreateInfo rendering={INFO(PIPELINE_RENDERING_CREATE_INFO),.colorAttachmentCount=1,.pColorAttachmentFormats=&fmt};
  VkGraphicsPipelineCreateInfo pipeline = {INFO(GRAPHICS_PIPELINE_CREATE_INFO),.pNext=&rendering,
                                           .stageCount = 2,
                                           .pStages = stages,
                                           .pVertexInputState = &vertex,
                                           .pInputAssemblyState = &input,
                                           .pViewportState = &viewport,
                                           .pRasterizationState = &raster,
                                           .pMultisampleState = &multi,
                                           .pColorBlendState = &color,
                                           .layout = layout,
                                           .renderPass = VK_NULL_HANDLE};

  CHECK(vkCreateGraphicsPipelines(dev, VK_NULL_HANDLE, 1, &pipeline, NULL,
                                  &pipe));
  VkCommandPoolCreateInfo poolinfo = {
      INFO(COMMAND_POOL_CREATE_INFO),
      .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
      .queueFamilyIndex = family};

  CHECK(vkCreateCommandPool(dev, &poolinfo, NULL, &pool));
  VkCommandBufferAllocateInfo ai = {INFO(COMMAND_BUFFER_ALLOCATE_INFO),
                                    .commandPool = pool,
                                    .commandBufferCount = 1};

  CHECK(vkAllocateCommandBuffers(dev, &ai, &cmd));
  fence=VK_NULL_HANDLE;
#ifndef VIOLET_OFFLINE_RECORD
  VkFenceCreateInfo fenceinfo = {INFO(FENCE_CREATE_INFO)};
  CHECK(vkCreateFence(dev, &fenceinfo, NULL, &fence));
#endif
  begin = (VkCommandBufferBeginInfo){
      INFO(COMMAND_BUFFER_BEGIN_INFO),
      .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
  attachment=(VkRenderingAttachmentInfo){INFO(RENDERING_ATTACHMENT_INFO),
    .imageView=view,.imageLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,.loadOp=VK_ATTACHMENT_LOAD_OP_CLEAR,
    .storeOp=VK_ATTACHMENT_STORE_OP_STORE,.clearValue={.color={{0,0,0,1}}}};
  renderinginfo=(VkRenderingInfo){INFO(RENDERING_INFO),.renderArea=area,.layerCount=1,.colorAttachmentCount=1,
    .pColorAttachments=&attachment};
  tocolor=(VkImageMemoryBarrier){INFO(IMAGE_MEMORY_BARRIER),
    .srcAccessMask=0,.dstAccessMask=VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
    .oldLayout=VK_IMAGE_LAYOUT_UNDEFINED,.newLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
    .srcQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED,.dstQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED,
    .image=image,.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1}};
  tocopy=tocolor;
  tocopy.srcAccessMask=VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT;tocopy.dstAccessMask=VK_ACCESS_TRANSFER_READ_BIT;
  tocopy.oldLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;tocopy.newLayout=VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
  copy = (VkBufferImageCopy){
      .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
      .imageExtent = {w, h, 1}};
  barrier = (VkMemoryBarrier){INFO(MEMORY_BARRIER),
                             .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
                             .dstAccessMask = VK_ACCESS_HOST_READ_BIT};
  submit = (VkSubmitInfo){INFO(SUBMIT_INFO), .commandBufferCount = 1,
                         .pCommandBuffers = &cmd};
  fprintf(stderr, "Vulkan %u.%u device %s | %ux%u | startup %.3f ms\n",
          VK_VERSION_MAJOR(props.apiVersion),
          VK_VERSION_MINOR(props.apiVersion), props.deviceName, w, h,
          now() - start);
  return 0;
}
int play_record(const float pc[16]){
    if(!pc)return 1;
    for(int i=0;i<16;i++)if(!isfinite(pc[i]))return 1;
    CHECK(vkResetCommandBuffer(cmd,0));
    CHECK(vkBeginCommandBuffer(cmd, &begin));
    vkCmdPipelineBarrier(cmd,VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,0,0,NULL,0,NULL,1,&tocolor);
    vkCmdBeginRendering(cmd,&renderinginfo);
    vkCmdBindPipeline(cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, pipe);
    vkCmdPushConstants(cmd, layout, VK_SHADER_STAGE_FRAGMENT_BIT, 0, 64, pc);
    vkCmdDraw(cmd, 3, 1, 0, 0);
    vkCmdEndRendering(cmd);
    vkCmdPipelineBarrier(cmd,VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,VK_PIPELINE_STAGE_TRANSFER_BIT,0,0,NULL,0,NULL,1,&tocopy);
    vkCmdCopyImageToBuffer(cmd, image, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                           readback, 1, &copy);
    vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT,
                         VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &barrier, 0, NULL, 0,
                         NULL);
    CHECK(vkEndCommandBuffer(cmd));
 return 0;
}
int play_offline_capture(void){
    void *driver=dlopen(getenv("VIOLET_VULKAN_LIBRARY"),RTLD_NOW|RTLD_LOCAL);
    int (*record)(VkCommandBuffer)=(int(*)(VkCommandBuffer))dlsym(driver,"record_commands");
    if(!record){fprintf(stderr,"No offline recorder\n");return 77;}
    void (*tag_readback)(VkBuffer)=(void(*)(VkBuffer))dlsym(driver,"record_readback");if(tag_readback)tag_readback(readback);
    fprintf(stderr,"OFFLINE ONLY: command generation, no submission or pixel readback\n");
    return record(cmd);

}
int play_submit_only(void){
#ifdef VIOLET_OFFLINE_RECORD
 return 77;
#else
    VkResult result=vkQueueSubmit(q,1,&submit,fence);
    if(result!=VK_SUCCESS){fprintf(stderr,"vkQueueSubmit failed (%d)\n",result);return 1;}
    result=vkWaitForFences(dev,1,&fence,VK_TRUE,5000000000ULL);
    if(result!=VK_SUCCESS){fprintf(stderr,"vkWaitForFences failed (%d)\n",result);return 1;}
    result=vkResetFences(dev,1,&fence);
    if(result!=VK_SUCCESS){fprintf(stderr,"vkResetFences failed (%d)\n",result);return 1;}
    return 0;
#endif
}
int play_submit_readback(void *rgba,size_t bytes){
 if(!rgba||bytes<PLAY_BYTES)return 1;
 int result=play_submit_only();if(result)return result;
 memcpy(rgba,data,PLAY_BYTES);
 return 0;
}
int play_close(void){
  CHECK(vkDeviceWaitIdle(dev));
  vkDestroyFence(dev, fence, NULL);
  vkDestroyCommandPool(dev, pool, NULL);
  vkDestroyPipeline(dev, pipe, NULL);
  vkDestroyPipelineLayout(dev, layout, NULL);
  for (int i = 0; i < 2; i++)
    vkDestroyShaderModule(dev, stages[i].module, NULL);
  vkDestroyImageView(dev, view, NULL);
  vkDestroyImage(dev, image, NULL);
  vkDestroyBuffer(dev, readback, NULL);
  vkUnmapMemory(dev, transfer);
  vkFreeMemory(dev, transfer, NULL);
  vkFreeMemory(dev, pixels, NULL);
  vkDestroyDevice(dev, NULL);
  vkDestroyInstance(ins, NULL);
  return 0;
}

#ifndef PLAY_LIBRARY
extern void game_reset(void),game_update(float,float,float,int),game_uniforms(float *);
int main(int argc,char **argv){
 int r=play_init();if(r)return r;
 float push[16]={PLAY_WIDTH,PLAY_HEIGHT};game_reset();game_uniforms(push+4);
 const char *mode=argc>1?argv[1]:"game";
 if(!strcmp(mode,"zero"))memset(push,0,sizeof push);
 else if(!strcmp(mode,"sentinel"))for(int i=0;i<16;i++)push[i]=1001.f+i;
 else if(strcmp(mode,"game"))return 2;
 fprintf(stderr,"PUSH_HEX64=");const unsigned char *p=(const unsigned char*)push;
 for(int i=0;i<64;i++)fprintf(stderr,"%02x",p[i]);fprintf(stderr,"\n");
 r=play_record(push);if(r)return r;
#ifdef VIOLET_OFFLINE_RECORD
 return play_offline_capture();
#else
 unsigned char rgba[PLAY_BYTES];r=play_submit_readback(rgba,sizeof rgba);
 if(r)return r;
 const char *out=getenv("PLAY_RGBA");if(out){FILE *f=fopen(out,"wb");if(!f)return 1;fwrite(rgba,sizeof rgba,1,f);fclose(f);}
 unsigned checksum=0;for(unsigned i=0;i<sizeof rgba;i++)checksum=checksum*33+rgba[i];
 printf("{\"status\":\"passed\",\"test\":\"native Vulkan Neon Run frame\",\"rgba_checksum\":%u}\n",checksum);
 return play_close();
#endif
}
#endif
