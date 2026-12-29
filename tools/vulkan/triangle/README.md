The triangle probe qualifies real Vulkan graphics execution and pixel readback. Run python3 tools/vulkan/triangle/build.py from this checkout.

It compiles and validates vertex and fragment SPIR-V for Vulkan 1.0, embeds both into a small C program, and tests an actual hardware graphics queue. The scene clears a 64 by 64 RGBA target to opaque black, draws a triangle with red, green and blue regions, copies the image to coherent host memory, waits for a fence, and checks five exact RGBA pixels. Two corners must remain black and three interior points must match the shader. This exercises image allocation, render passes, a programmable graphics pipeline, command submission, synchronization and readback.

Only an integrated or discrete hardware GPU with Vulkan 1.0 qualifies. A missing loader, required function or suitable hardware returns exit 77. A Vulkan failure or mismatched pixel returns exit 1. Success returns 0 and a JSON status line.

The build runs six Mac tests through the installed MoltenVK library and checks that a deliberately missing driver returns unsupported. It then builds the same code as a statically linked AArch64 executable and packages it as a Violet VBDL. Artifacts are confined to build/vulkan-triangle.

Phone linkage follows the compute probe. A linked driver can provide vkGetInstanceProcAddr through the weak symbol. The environment variable VIOLET_VULKAN_LIBRARY can select a host dynamic driver. A static musl phone binary cannot be assumed to load an arbitrary shared Vulkan library. The current executable therefore explicitly reports unsupported when no linked driver exists. It has not been deployed or run on the phone.

On 22 December, all six Mac runs passed on Apple M3 Ultra using Vulkan 1.0 through MoltenVK. Each readback returned black at (2,2) and (62,62), red at (20,20), green at (44,20), and blue at (32,40). The complete shader compile, validation, six Mac executions, missing-driver check, phone compile and package took 1.27 seconds. The phone ELF was 78,408 bytes and bundle 196,608 bytes. These measurements are development-host results.

This probe provides a graphics acceptance test for a future native driver. It does not implement that driver, shader isolation, a window system or display presentation. It intentionally avoids production and device operations.

The Vulkan 1.0 baseline is intentional. Mesa 24.3.4 Turnip advertises Vulkan 1.0 on A610 in its default configuration. Both programs request API 1.0 and compile/validate shaders against vulkan1.0. The optional vkEnumerateInstanceVersion function is used only when present; its absence means a 1.0 loader. No version override is applied.

The build also compiles a test-only loader fixture which exposes one CPU device and omits vkEnumerateInstanceVersion. Each program accepts the loader as Vulkan 1.0, then rejects the CPU device with exit 77. The missing-library test separately returns 77. The fixture is a host test and is never included in the phone bundle.
