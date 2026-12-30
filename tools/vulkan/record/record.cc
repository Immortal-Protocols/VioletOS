// Build-time only. Collect the resources of a single unsubmitted command
// buffer. The deterministic addresses are never installed on a device.
#include "tu_cmd_buffer.h"
#include "tu_device.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct Allocation {
   tu_bo *bo;
   unsigned flags;
   char name[80];
};
static Allocation objects[128];
static unsigned count;
static uint64_t next_data = 0xf2c00000;
static uint64_t next_code = 0xf1100000;

static void track(tu_bo *bo, unsigned flags, const char *name)
{
   bool code = name && strcmp(name, "pipeline_suballoc") == 0;
   if (code && !(flags & TU_BO_ALLOC_GPU_READ_ONLY)) exit(2);
   auto &next_address = code ? next_code : next_data;
   uint64_t limit = code ? 0xf1200000 : 0xf4000000;
   if (count >= 128 || !bo->size || bo->size > limit - next_address) {
      fprintf(stderr, "offline allocation cannot fit in the phone pool: %s needs %llu bytes, %llu available, %u objects\n", name ? name : "unknown", (unsigned long long)bo->size, (unsigned long long)(limit - next_address), count);
      exit(2);
   }
   bo->iova = next_address;
   next_address += (bo->size + 4095) & ~4095ull;
   Allocation &a = objects[count++];
   a.bo = bo;
   a.flags = flags;
   snprintf(a.name, sizeof(a.name), "%s", name ? name : "unknown");
}

static void untrack(tu_bo *bo)
{
   for (unsigned i = 0; i < count; i++)
      if (objects[i].bo == bo)
         objects[i].bo = nullptr;
}

extern "C" __attribute__((visibility("default"))) int record_commands(VkCommandBuffer);
extern "C" __attribute__((visibility("default"))) int
record_commands(VkCommandBuffer handle)
{
   auto cmd = (tu_cmd_buffer *)handle;
   auto &cs = cmd->cs;
   if (!cs.entry_count || cs.entry_count > 64) return 2;
   for (unsigned i = 0; i < count; i++) {
      const auto &a = objects[i];
      if (!a.bo) continue;
      const auto &bo = *a.bo;
      printf("BO %llx %llu %u %s\n", (unsigned long long)bo.iova,
             (unsigned long long)bo.size, a.flags, a.name);
      char path[64];
      snprintf(path, sizeof(path), "%llx.bin", (unsigned long long)bo.iova);
      FILE *f = fopen(path, "wb");
      if (!f || fwrite(bo.map, 1, bo.size, f) != bo.size || fclose(f)) return 3;
   }
   for (unsigned i = 0; i < cs.entry_count; i++) {
      const auto &e = cs.entries[i];
      if (!e.bo || !e.size || (e.size | e.offset) % 4 ||
          uint64_t(e.offset) + e.size > e.bo->size) return 4;
      bool found = false;
      for (unsigned j = 0; j < count; j++)
         if (objects[j].bo == e.bo) found = true;
      if (!found) return 5;
      printf("IB %llx %u %u\n", (unsigned long long)e.bo->iova, e.offset, e.size);
   }
   puts("Recorded only. No device submission or readback.");
   return 0;
}
