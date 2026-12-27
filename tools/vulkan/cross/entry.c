#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
extern PFN_vkVoidFunction vk_icdGetInstanceProcAddr(VkInstance,const char *);
PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance instance,const char *name){return vk_icdGetInstanceProcAddr(instance,name);}
