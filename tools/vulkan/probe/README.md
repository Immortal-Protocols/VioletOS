# Native Vulkan qualification probe

`python3 tools/vulkan/probe/build.py` compiles and validates a Vulkan 1.0 compute shader, builds the Mac probe, runs it on the installed MoltenVK library, verifies that a deliberately absent loader returns unsupported, and statically cross-compiles the same C probe for AArch64 Violet using its existing musl toolchain. All generated files are under `build/vulkan-probe`. The build uses the sibling developer lab's headers and tools and the sibling builder checkout's musl toolchain. It installs nothing.

The executable locates a linked Vulkan loader on the phone or opens the library specified by `VIOLET_VULKAN_LIBRARY` (default `libvulkan.so.1`). It enumerates the loader version, physical devices and queue families. A hardware integrated or discrete GPU with Vulkan 1.0 and a compute queue is required. CPU implementations do not qualify.

It creates a storage buffer, compiles the already validated SPIR-V into a pipeline, submits a real compute dispatch, waits on a fence for up to five seconds and checks that the readback word equals `0xff3366cc`. The shader writes that exact RGBA test value. A successful run cleans up every allocated resource.

Exit 0 means the hardware dispatch and readback passed. Exit 1 means a Vulkan operation failed or the readback differed. Exit 77 means a loader, required entry point or suitable device is absent. This is a qualification tool for future driver work. It does not implement a Vulkan driver, presentation, or shader isolation. Its result is printed to stdout and failures to stderr. No device deploy is performed.

The phone executable is statically linked, so the eventual native implementation should supply `vkGetInstanceProcAddr` when linking the driver. A static musl program cannot be assumed to load an arbitrary ELF shared driver using dlopen. Without a linked driver the current phone build is expected to report unsupported. That phone result has not been exercised on hardware.

Measured locally on 22 December, all six Mac runs (initial plus five repeats) passed on the Apple M3 Ultra integrated GPU using MoltenVK. Loader version was 1.4.357 and device API version 1.1.357. Each readback equaled `ff3366cc`. The deliberately nonexistent driver path returned 77. The first complete build, initial test and phone cross-compile took 1.36 seconds. The phone ELF is 70,696 bytes. Its 196,608-byte VBDL bundle passed inspection with zero bad chunks. These are Mac and build results only.

Artifacts

- `build/vulkan-probe/probe-mac`
- `build/vulkan-probe/probe-phone`
- `build/vulkan-probe/probe.vbdl`
- `build/vulkan-probe/mac.log`
- `build/vulkan-probe/results.json`

The Vulkan 1.0 baseline is intentional. Mesa 24.3.4 Turnip advertises Vulkan 1.0 on A610 in its default configuration. Both programs request API 1.0 and compile/validate shaders against vulkan1.0. The optional vkEnumerateInstanceVersion function is used only when present; its absence means a 1.0 loader. No version override is applied.

The build also compiles a test-only loader fixture which exposes one CPU device and omits vkEnumerateInstanceVersion. Each program accepts the loader as Vulkan 1.0, then rejects the CPU device with exit 77. The missing-library test separately returns 77. The fixture is a host test and is never included in the phone bundle.
