/* Optional real Vulkan pipeline cache. Private application cache files only. */
#include <unistd.h>
#define AR_CACHE_MAX (8u*1024u*1024u)
static char ar_cache_path[512];
static int ar_cache_started;
static VkPipelineCache ar_pipeline_cache;
static PFN_vkCreatePipelineCache ar_vkCreatePipelineCache;
static PFN_vkGetPipelineCacheData ar_vkGetPipelineCacheData;
static PFN_vkDestroyPipelineCache ar_vkDestroyPipelineCache;
int ar_cache_configure(const char *path){
 if(ar_cache_started)return 1;
 if(!path||!*path){ar_cache_path[0]=0;return 0;}
 size_t n=strlen(path);if(n>=sizeof ar_cache_path)return 1;
 memcpy(ar_cache_path,path,n+1);return 0;
}
static uint32_t ar_cache_word(const uint8_t *p){return (uint32_t)p[0]|(uint32_t)p[1]<<8|(uint32_t)p[2]<<16|(uint32_t)p[3]<<24;}
int ar_cache_header_matches(const void *bytes,size_t size,uint32_t vendor,uint32_t device,const uint8_t uuid[VK_UUID_SIZE]){
 if(!bytes||!uuid||size<32||size>AR_CACHE_MAX)return 0;
 const uint8_t *p=bytes;
 return ar_cache_word(p)==32 && ar_cache_word(p+4)==VK_PIPELINE_CACHE_HEADER_VERSION_ONE && ar_cache_word(p+8)==vendor && ar_cache_word(p+12)==device && !memcmp(p+16,uuid,VK_UUID_SIZE);
}
static void ar_cache_open(PFN_vkGetInstanceProcAddr get,const VkPhysicalDeviceProperties *props){
 ar_cache_started=1;
 if(!ar_cache_path[0])return;
 ar_vkCreatePipelineCache=(PFN_vkCreatePipelineCache)get(ins,"vkCreatePipelineCache");
 ar_vkGetPipelineCacheData=(PFN_vkGetPipelineCacheData)get(ins,"vkGetPipelineCacheData");
 ar_vkDestroyPipelineCache=(PFN_vkDestroyPipelineCache)get(ins,"vkDestroyPipelineCache");
 if(!ar_vkCreatePipelineCache||!ar_vkGetPipelineCacheData||!ar_vkDestroyPipelineCache){fprintf(stderr,"PIPE_CACHE unsupported\n");return;}
 size_t size=0;void *initial=NULL;FILE *file=fopen(ar_cache_path,"rb");
 if(file){if(!fseek(file,0,SEEK_END)){long n=ftell(file);if(n>=32&&(unsigned long)n<=AR_CACHE_MAX&&!fseek(file,0,SEEK_SET)){initial=malloc((size_t)n);if(initial&&fread(initial,1,(size_t)n,file)==(size_t)n&&ar_cache_header_matches(initial,(size_t)n,props->vendorID,props->deviceID,props->pipelineCacheUUID))size=(size_t)n;}}fclose(file);}
 VkPipelineCacheCreateInfo ci={INFO(PIPELINE_CACHE_CREATE_INFO),.initialDataSize=size,.pInitialData=size?initial:NULL};
 VkResult result=ar_vkCreatePipelineCache(dev,&ci,NULL,&ar_pipeline_cache);free(initial);
 if(result!=VK_SUCCESS){ci.initialDataSize=0;ci.pInitialData=NULL;result=ar_vkCreatePipelineCache(dev,&ci,NULL,&ar_pipeline_cache);size=0;}
 if(result!=VK_SUCCESS){ar_pipeline_cache=VK_NULL_HANDLE;fprintf(stderr,"PIPE_CACHE unavailable\n");return;}
 fprintf(stderr,"PIPE_CACHE loaded_bytes=%zu\n",size);
}
static void ar_cache_save(const VkPhysicalDeviceProperties *props){
 if(!ar_pipeline_cache)return;
 size_t size=0;if(ar_vkGetPipelineCacheData(dev,ar_pipeline_cache,&size,NULL)!=VK_SUCCESS||size<32||size>AR_CACHE_MAX)return;
 void *bytes=malloc(size);if(!bytes)return;
 if(ar_vkGetPipelineCacheData(dev,ar_pipeline_cache,&size,bytes)!=VK_SUCCESS||!ar_cache_header_matches(bytes,size,props->vendorID,props->deviceID,props->pipelineCacheUUID)){free(bytes);return;}
 char temporary[560];int n=snprintf(temporary,sizeof temporary,"%s.tmp-%ld",ar_cache_path,(long)getpid());
 if(n>0&&(size_t)n<sizeof temporary){FILE *f=fopen(temporary,"wb");if(f){int ok=fwrite(bytes,1,size,f)==size;if(fflush(f))ok=0;if(fclose(f))ok=0;if(ok&&rename(temporary,ar_cache_path)==0)fprintf(stderr,"PIPE_CACHE saved_bytes=%zu\n",size);else remove(temporary);}}
 free(bytes);
}
static void ar_cache_close(void){if(ar_pipeline_cache){ar_vkDestroyPipelineCache(dev,ar_pipeline_cache,NULL);ar_pipeline_cache=VK_NULL_HANDLE;}ar_cache_started=0;}
