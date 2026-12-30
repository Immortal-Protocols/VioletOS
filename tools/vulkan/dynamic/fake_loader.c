/* Test fixture for explicit rejection of lower APIs, CPU GPUs and missing feature. */
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <stdlib.h>
#include <string.h>
static VkResult version(uint32_t *v){*v=VK_API_VERSION_1_3;return VK_SUCCESS;}
static VkResult create(const VkInstanceCreateInfo *ci,const VkAllocationCallbacks *a,VkInstance *out){(void)a;if(ci->pApplicationInfo->apiVersion!=VK_API_VERSION_1_3)return VK_ERROR_INCOMPATIBLE_DRIVER;*out=(VkInstance)(uintptr_t)1;return VK_SUCCESS;}
static void destroy(VkInstance i,const VkAllocationCallbacks *a){(void)i;(void)a;}
static VkResult enumerate(VkInstance i,uint32_t *n,VkPhysicalDevice *out){(void)i;if(out)out[0]=(VkPhysicalDevice)(uintptr_t)2;*n=1;return VK_SUCCESS;}
static void props(VkPhysicalDevice d,VkPhysicalDeviceProperties *p){(void)d;memset(p,0,sizeof(*p));const char *mode=getenv("FAKE_VK_CASE");p->apiVersion=mode&&!strcmp(mode,"lower")?VK_API_VERSION_1_0:VK_API_VERSION_1_3;p->deviceType=mode&&!strcmp(mode,"cpu")?VK_PHYSICAL_DEVICE_TYPE_CPU:VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU;strcpy(p->deviceName,"TEST DEVICE");}
static void queues(VkPhysicalDevice d,uint32_t *n,VkQueueFamilyProperties *p){(void)d;*n=1;if(p){memset(p,0,sizeof(*p));p->queueCount=1;p->queueFlags=VK_QUEUE_GRAPHICS_BIT;}}
static void features(VkPhysicalDevice d,VkPhysicalDeviceFeatures2 *f){(void)d;VkPhysicalDeviceDynamicRenderingFeatures *p=f->pNext;p->dynamicRendering=VK_FALSE;}
static void unused(void){}
VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vkGetInstanceProcAddr(VkInstance i,const char *name){
 (void)i;
 if(!strcmp(name,"vkEnumerateInstanceVersion"))return (PFN_vkVoidFunction)version;
 if(!strcmp(name,"vkCreateInstance"))return (PFN_vkVoidFunction)create;
 if(!strcmp(name,"vkDestroyInstance"))return (PFN_vkVoidFunction)destroy;
 if(!strcmp(name,"vkEnumeratePhysicalDevices"))return (PFN_vkVoidFunction)enumerate;
 if(!strcmp(name,"vkGetPhysicalDeviceProperties"))return (PFN_vkVoidFunction)props;
 if(!strcmp(name,"vkGetPhysicalDeviceQueueFamilyProperties"))return (PFN_vkVoidFunction)queues;
 if(!strcmp(name,"vkGetPhysicalDeviceFeatures2"))return (PFN_vkVoidFunction)features;
 return unused;
}
