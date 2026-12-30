# Turnip 24.3.4 offline Vulkan pipeline creation

This experiment creates genuine Mesa Turnip Vulkan objects using an explicitly offline kernel backend. Its BOs are host allocations, its device is the A610 compiler target, and queue submission returns `VK_ERROR_FEATURE_NOT_PRESENT`. It performs no rendering or GPU access and is not a usable ICD for games.

Starting from the pinned source prepared by `tools/vulkan/prepare_mesa_ir3.py`, apply `offline.patch` with `patch -p1` and copy `tu_knl_offline.cc` into `src/freedreno/vulkan`. Configure with `-Dvulkan-drivers=freedreno -Dfreedreno-kmds= -Dtools=`, otherwise using the offline compiler's disabled graphics/platform/LLVM options. This builds all Turnip Vulkan pipeline code. The patch also handles Mach-O optional entrypoints, macOS condition-variable clock setup, and avoids privileged ARM cache register reads for host-only allocations. Cache helpers remain unchanged for actual drivers in the original source checkout.

On Mac, build `src/freedreno/vulkan/libvulkan_freedreno.dylib`, then compile the harness with `clang -DVK_NO_PROTOTYPES -I/path/to/mesa/include pipelines.c -o pipelines`. Compile `tools/vulkan/probe/fill.comp` with glslc. Invoke:

```sh
./pipelines /absolute/libvulkan_freedreno.dylib fullscreen-vertex.spv scene.spv fill.spv
```

A completed run calls real `vkCreateInstance`, enumerates the compiler target, creates a real `VkDevice`, graphics shader modules, render pass, layout and graphics pipeline, then a descriptor layout, compute pipeline layout and compute pipeline for the storage-buffer fill shader. It destroys every created object and exits zero. An early teardown failure exposed a missing BO reference-count decrement in this experimental backend; that is fixed. Results are under `build/turnip-native/pipeline3.log`.

The initial interface uses a 64-byte graphics push constant range and one storage-buffer descriptor at set0/binding0 for compute. It does not submit those pipelines. `tu_knl_offline.cc` is test infrastructure, not a handset memory driver, protection mechanism or Vulkan conformance claim. Device properties derive from Mesa's A610 metadata and do not establish physical hardware presence. The console explicitly labels the run as offline compilation.
