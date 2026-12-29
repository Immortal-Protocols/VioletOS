/* Test-only loader fixture. It advertises one CPU device and deliberately
   omits vkEnumerateInstanceVersion, as a Vulkan 1.0 loader would. */
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <string.h>
static VkResult create(const VkInstanceCreateInfo *ci,const VkAllocationCallbacks *a,VkInstance *out){
 (void)a;if(ci->pApplicationInfo->apiVersion!=VK_API_VERSION_1_0)return VK_ERROR_INCOMPATIBLE_DRIVER;
 *out=(VkInstance)(uintptr_t)1;return VK_SUCCESS;
}
static void destroy(VkInstance instance,const VkAllocationCallbacks *a){(void)instance;(void)a;}
static VkResult enumerate(VkInstance instance,uint32_t *n,VkPhysicalDevice *out){(void)instance;if(out)out[0]=(VkPhysicalDevice)(uintptr_t)2;*n=1;return VK_SUCCESS;}
static void props(VkPhysicalDevice d,VkPhysicalDeviceProperties *p){(void)d;memset(p,0,sizeof(*p));p->apiVersion=VK_API_VERSION_1_0;p->deviceType=VK_PHYSICAL_DEVICE_TYPE_CPU;strcpy(p->deviceName,"TEST CPU DEVICE");}
static void unused(void){}
VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vkGetInstanceProcAddr(VkInstance instance,const char *name){
 (void)instance;
 if(!strcmp(name,"vkEnumerateInstanceVersion"))return 0;
 if(!strcmp(name,"vkCreateInstance"))return (PFN_vkVoidFunction)create;
 if(!strcmp(name,"vkDestroyInstance"))return (PFN_vkVoidFunction)destroy;
 if(!strcmp(name,"vkEnumeratePhysicalDevices"))return (PFN_vkVoidFunction)enumerate;
 if(!strcmp(name,"vkGetPhysicalDeviceProperties"))return (PFN_vkVoidFunction)props;
 return unused;
}
