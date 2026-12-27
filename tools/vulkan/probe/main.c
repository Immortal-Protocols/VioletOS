/* Real Vulkan 1.0 compute and readback probe. Exit 77 means unsupported. */
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <dlfcn.h>
#include "shader.h"
#if defined(__APPLE__)
extern PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance,const char*) __attribute__((weak_import));
#elif defined(__GNUC__)
extern PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance,const char*) __attribute__((weak));
#endif
#define GET(name) PFN_##name name=(PFN_##name)get(instance,#name); if(!name){fprintf(stderr,"missing entry %s\n",#name);return 77;}
#define OK(expr) do { VkResult result=(expr);if(result!=VK_SUCCESS){fprintf(stderr,"%s failed %d\n",#expr,result);return 1;} } while(0)
int main(void){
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
 if(!get){const char *path=getenv("VIOLET_VULKAN_LIBRARY");if(!path)path="libvulkan.so.1";void*lib=dlopen(path,RTLD_NOW|RTLD_LOCAL);if(lib)get=(PFN_vkGetInstanceProcAddr)dlsym(lib,entry);}
 if(!get){puts("{\"status\":\"unsupported\",\"reason\":\"No native Vulkan loader or linked driver\"}");return 77;}
 VkInstance instance=VK_NULL_HANDLE;
 PFN_vkEnumerateInstanceVersion enumerate=(PFN_vkEnumerateInstanceVersion)get(instance,"vkEnumerateInstanceVersion");uint32_t version=VK_API_VERSION_1_0;if(enumerate)OK(enumerate(&version));
 printf("loader_version=%u.%u.%u\n",VK_VERSION_MAJOR(version),VK_VERSION_MINOR(version),VK_VERSION_PATCH(version));
 if(version<VK_API_VERSION_1_0){puts("Vulkan 1.0 required");return 77;}
 GET(vkCreateInstance);
 VkApplicationInfo ai={.sType=VK_STRUCTURE_TYPE_APPLICATION_INFO,.pApplicationName="Violet native Vulkan probe",.apiVersion=VK_API_VERSION_1_0};
 VkInstanceCreateInfo ii={.sType=VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,.pApplicationInfo=&ai};OK(vkCreateInstance(&ii,NULL,&instance));
 GET(vkDestroyInstance);GET(vkEnumeratePhysicalDevices);GET(vkGetPhysicalDeviceProperties);GET(vkGetPhysicalDeviceQueueFamilyProperties);GET(vkGetPhysicalDeviceMemoryProperties);GET(vkCreateDevice);GET(vkGetDeviceProcAddr);
 uint32_t count=0;OK(vkEnumeratePhysicalDevices(instance,&count,NULL));if(!count){puts("No physical device");vkDestroyInstance(instance,NULL);return 77;}
 VkPhysicalDevice *devices=calloc(count,sizeof(*devices));if(!devices)return 1;OK(vkEnumeratePhysicalDevices(instance,&count,devices));
 VkPhysicalDevice physical=VK_NULL_HANDLE;uint32_t family=0;VkPhysicalDeviceProperties props={0};
 for(uint32_t i=0;i<count;i++){
  VkPhysicalDeviceProperties p;vkGetPhysicalDeviceProperties(devices[i],&p);
  printf("device[%u]=%s type=%u vendor=%x api=%u.%u.%u\n",i,p.deviceName,p.deviceType,p.vendorID,VK_VERSION_MAJOR(p.apiVersion),VK_VERSION_MINOR(p.apiVersion),VK_VERSION_PATCH(p.apiVersion));
  if(p.apiVersion<VK_API_VERSION_1_0||(p.deviceType!=VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU&&p.deviceType!=VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU))continue;
  uint32_t n=0;vkGetPhysicalDeviceQueueFamilyProperties(devices[i],&n,NULL);VkQueueFamilyProperties*q=calloc(n,sizeof(*q));if(!q)return 1;vkGetPhysicalDeviceQueueFamilyProperties(devices[i],&n,q);
  for(uint32_t j=0;j<n;j++)if(q[j].queueCount&&(q[j].queueFlags&VK_QUEUE_COMPUTE_BIT)){physical=devices[i];props=p;family=j;break;}
  free(q);if(physical)break;
 }
 free(devices);if(!physical){puts("No hardware Vulkan 1.0 compute device; CPU drivers do not qualify");vkDestroyInstance(instance,NULL);return 77;}
 float priority=1;VkDeviceQueueCreateInfo qi={.sType=VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,.queueFamilyIndex=family,.queueCount=1,.pQueuePriorities=&priority};
 VkDeviceCreateInfo di={.sType=VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,.queueCreateInfoCount=1,.pQueueCreateInfos=&qi};VkDevice device;OK(vkCreateDevice(physical,&di,NULL,&device));
 #define DEV(name) PFN_##name name=(PFN_##name)vkGetDeviceProcAddr(device,#name);if(!name){fprintf(stderr,"missing device entry %s\n",#name);return 77;}
 DEV(vkDestroyDevice);DEV(vkGetDeviceQueue);DEV(vkCreateBuffer);DEV(vkDestroyBuffer);DEV(vkGetBufferMemoryRequirements);DEV(vkAllocateMemory);DEV(vkFreeMemory);DEV(vkBindBufferMemory);DEV(vkMapMemory);DEV(vkUnmapMemory);DEV(vkCreateDescriptorSetLayout);DEV(vkDestroyDescriptorSetLayout);DEV(vkCreateDescriptorPool);DEV(vkDestroyDescriptorPool);DEV(vkAllocateDescriptorSets);DEV(vkUpdateDescriptorSets);DEV(vkCreateShaderModule);DEV(vkDestroyShaderModule);DEV(vkCreatePipelineLayout);DEV(vkDestroyPipelineLayout);DEV(vkCreateComputePipelines);DEV(vkDestroyPipeline);DEV(vkCreateCommandPool);DEV(vkDestroyCommandPool);DEV(vkAllocateCommandBuffers);DEV(vkBeginCommandBuffer);DEV(vkEndCommandBuffer);DEV(vkCmdBindPipeline);DEV(vkCmdBindDescriptorSets);DEV(vkCmdDispatch);DEV(vkCmdPipelineBarrier);DEV(vkCreateFence);DEV(vkDestroyFence);DEV(vkQueueSubmit);DEV(vkWaitForFences);DEV(vkDeviceWaitIdle);
 VkQueue queue;vkGetDeviceQueue(device,family,0,&queue);
 VkBufferCreateInfo bi={.sType=VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,.size=4,.usage=VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,.sharingMode=VK_SHARING_MODE_EXCLUSIVE};VkBuffer buffer;OK(vkCreateBuffer(device,&bi,NULL,&buffer));VkMemoryRequirements req;vkGetBufferMemoryRequirements(device,buffer,&req);
 VkPhysicalDeviceMemoryProperties memory;vkGetPhysicalDeviceMemoryProperties(physical,&memory);uint32_t mt=UINT32_MAX;
 for(uint32_t i=0;i<memory.memoryTypeCount;i++)if((req.memoryTypeBits&(1u<<i))&&((memory.memoryTypes[i].propertyFlags&(VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT))==(VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT))){mt=i;break;}
 if(mt==UINT32_MAX){puts("No coherent readback memory");return 77;}
 VkMemoryAllocateInfo ma={.sType=VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,.allocationSize=req.size,.memoryTypeIndex=mt};VkDeviceMemory mem;OK(vkAllocateMemory(device,&ma,NULL,&mem));OK(vkBindBufferMemory(device,buffer,mem,0));uint32_t*mapped;OK(vkMapMemory(device,mem,0,4,0,(void**)&mapped));*mapped=0;
 VkDescriptorSetLayoutBinding binding={.binding=0,.descriptorType=VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,.descriptorCount=1,.stageFlags=VK_SHADER_STAGE_COMPUTE_BIT};VkDescriptorSetLayoutCreateInfo li={.sType=VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,.bindingCount=1,.pBindings=&binding};VkDescriptorSetLayout layout;OK(vkCreateDescriptorSetLayout(device,&li,NULL,&layout));
 VkDescriptorPoolSize ps={VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,1};VkDescriptorPoolCreateInfo pi={.sType=VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,.maxSets=1,.poolSizeCount=1,.pPoolSizes=&ps};VkDescriptorPool pool;OK(vkCreateDescriptorPool(device,&pi,NULL,&pool));
 VkDescriptorSetAllocateInfo da={.sType=VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,.descriptorPool=pool,.descriptorSetCount=1,.pSetLayouts=&layout};VkDescriptorSet ds;OK(vkAllocateDescriptorSets(device,&da,&ds));VkDescriptorBufferInfo db={buffer,0,4};VkWriteDescriptorSet dw={.sType=VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,.dstSet=ds,.dstBinding=0,.descriptorCount=1,.descriptorType=VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,.pBufferInfo=&db};vkUpdateDescriptorSets(device,1,&dw,0,NULL);
 VkShaderModuleCreateInfo si={.sType=VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,.codeSize=sizeof(shader),.pCode=shader};VkShaderModule module;OK(vkCreateShaderModule(device,&si,NULL,&module));VkPipelineLayoutCreateInfo pli={.sType=VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,.setLayoutCount=1,.pSetLayouts=&layout};VkPipelineLayout pl;OK(vkCreatePipelineLayout(device,&pli,NULL,&pl));VkComputePipelineCreateInfo ci={.sType=VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,.stage={.sType=VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,.stage=VK_SHADER_STAGE_COMPUTE_BIT,.module=module,.pName="main"},.layout=pl};VkPipeline pipeline;OK(vkCreateComputePipelines(device,VK_NULL_HANDLE,1,&ci,NULL,&pipeline));
 VkCommandPoolCreateInfo cp={.sType=VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,.queueFamilyIndex=family};VkCommandPool commands;OK(vkCreateCommandPool(device,&cp,NULL,&commands));VkCommandBufferAllocateInfo ca={.sType=VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,.commandPool=commands,.level=VK_COMMAND_BUFFER_LEVEL_PRIMARY,.commandBufferCount=1};VkCommandBuffer cb;OK(vkAllocateCommandBuffers(device,&ca,&cb));VkCommandBufferBeginInfo begin={.sType=VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};OK(vkBeginCommandBuffer(cb,&begin));vkCmdBindPipeline(cb,VK_PIPELINE_BIND_POINT_COMPUTE,pipeline);vkCmdBindDescriptorSets(cb,VK_PIPELINE_BIND_POINT_COMPUTE,pl,0,1,&ds,0,NULL);vkCmdDispatch(cb,1,1,1);
 VkMemoryBarrier barrier={.sType=VK_STRUCTURE_TYPE_MEMORY_BARRIER,.srcAccessMask=VK_ACCESS_SHADER_WRITE_BIT,.dstAccessMask=VK_ACCESS_HOST_READ_BIT};vkCmdPipelineBarrier(cb,VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,VK_PIPELINE_STAGE_HOST_BIT,0,1,&barrier,0,NULL,0,NULL);OK(vkEndCommandBuffer(cb));
#ifdef VIOLET_OFFLINE_RECORD
 void *driver=dlopen(getenv("VIOLET_VULKAN_LIBRARY"),RTLD_NOW|RTLD_LOCAL);
 int (*record)(VkCommandBuffer)=(int(*)(VkCommandBuffer))dlsym(driver,"record_commands");
 if(!record){fprintf(stderr,"No offline recorder\n");return 77;}
 fprintf(stderr,"OFFLINE ONLY: command generation, no submission or pixel readback\n");
 return record(cb);
#endif

 VkFence fence=VK_NULL_HANDLE;
#ifndef VIOLET_OFFLINE_RECORD
 VkFenceCreateInfo fi={.sType=VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
 OK(vkCreateFence(device,&fi,NULL,&fence));
#endif
VkSubmitInfo submit={.sType=VK_STRUCTURE_TYPE_SUBMIT_INFO,.commandBufferCount=1,.pCommandBuffers=&cb};OK(vkQueueSubmit(queue,1,&submit,fence));OK(vkWaitForFences(device,1,&fence,VK_TRUE,5000000000ull));uint32_t pixel=*mapped;printf("pixel=%08x expected=ff3366cc device_type=%u\n",pixel,props.deviceType);
 OK(vkDeviceWaitIdle(device));vkDestroyFence(device,fence,NULL);vkDestroyCommandPool(device,commands,NULL);vkDestroyPipeline(device,pipeline,NULL);vkDestroyPipelineLayout(device,pl,NULL);vkDestroyShaderModule(device,module,NULL);vkDestroyDescriptorPool(device,pool,NULL);vkDestroyDescriptorSetLayout(device,layout,NULL);vkUnmapMemory(device,mem);vkDestroyBuffer(device,buffer,NULL);vkFreeMemory(device,mem,NULL);vkDestroyDevice(device,NULL);vkDestroyInstance(instance,NULL);
 puts(pixel==0xff3366ccu?"{\"status\":\"passed\",\"test\":\"hardware compute and readback\"}":"{\"status\":\"failed\",\"test\":\"readback mismatch\"}");return pixel!=0xff3366ccu;
}
