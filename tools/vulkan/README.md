For the current phone prototype, see [Vulkan games on the G Play](../../docs/vulkan/phone-games.md) and the [agent build command](agent-preset/README.md). The early compiler adapter below remains a separate experiment.

# Mesa A610 offline compilation experiment

This adapter is derived from Mesa 24.3.4's MIT-licensed `src/gallium/drivers/freedreno/ir3/ir3_cmdline.c`. It exercises Mesa SPIR-V → NIR → IR3 compilation for a fragment or vertex entry point named `main` on GPU ID 610. It emits a binary and disassembly. It is an offline compiler experiment and provides no Vulkan device, descriptor binding, rendering, or proof of hardware execution.

The upstream tool's capability list is permissive and is preserved here for the experiment. Successful compilation must not be treated as a promise that an application's resources can be bound through Violet's current API. Production needs Turnip's proper Vulkan lowering, pipeline metadata, descriptors, resource validation and safe submission.

Local dependencies belong under `build/turnip-tools`. The Mesa 24.3.4 source archive from archive.mesa3d.org had SHA-256 `e641ae27191d387599219694560d221b7feaa91c900bcec46bf444218ed66025`. The Python virtual environment contains Meson, Ninja, Mako, PyYAML and Packaging. Apple's Bison 2.3 cannot process Mesa's IR3 grammar, so Bison 3.8.2 is built and installed within this worktree. No system changes are needed.

Run `prepare_mesa_ir3.py /path/to/mesa-24.3.4` to apply the following local changes. The preparation also disables the IR3 disk cache because its initialization assumes ELF build-id APIs unavailable on macOS. No shader optimizer assertions are disabled. Copy `mesa_ir3_spirv.c` to `src/freedreno/ir3/violet_spirv.c` and append the accompanying Meson fragment to that directory's `meson.build`. Disable optional libarchive/libxml2 download fallbacks in `src/freedreno/meson.build` for the compiler-only experiment. Configure with the local virtual environment and local Bison on PATH before running Meson. When a prior configuration cached `/usr/bin/bison`, regenerate the IR3 parser with the local Bison or update that generated Ninja command.

```sh
meson setup mbuild mesa-24.3.4 -Dtools=freedreno -Dgallium-drivers= -Dvulkan-drivers= -Dplatforms= -Dglx=disabled -Degl=disabled -Dgbm=disabled -Dllvm=disabled -Dgles1=disabled -Dgles2=disabled -Dopengl=false -Dshared-glapi=disabled -Dbuild-tests=false -Dvideo-codecs= -Dzstd=disabled
ninja -C mbuild -j6 src/freedreno/ir3/violet_spirv
mbuild/src/freedreno/ir3/violet_spirv scene.spv scene.ir3 fragment
mbuild/src/freedreno/ir3/violet_spirv vertex.spv vertex.ir3 vertex
```

Build and run results are recorded in `docs/vulkan/handset-driver.md` as available.

The adapter also initializes Mesa GLSL type state, inlines SPIR-V functions, assigns output slots, preserves A6xx fragment coordinate system values, and lowers the examples’ pipeline-local 64-byte push constants to IR3 constant registers using Turnip’s lowering pattern. It does not emit full Vulkan pipeline metadata or descriptors.

The fullscreen and synthetic vertex programs exposed duplicate variant lowering. Mesa already clones and lowers the variant inside ir3_context_init. The adapter now lets Mesa do that once. A repeat with assertions enabled passed all 37 inputs, including duplicate builder outputs. Recheck the small vertex regression independently with these commands in the hardware checkout.

```sh
glslc --target-env=vulkan1.1 tools/vulkan/synthetic-vertex.vert -o build/turnip-tools/synthetic.spv
spirv-val --target-env vulkan1.1 build/turnip-tools/synthetic.spv
build/turnip-tools/mbuild/src/freedreno/ir3/violet_spirv build/turnip-tools/synthetic.spv build/turnip-tools/synthetic.ir3 vertex
```

These trusted local examples exercise the compiler only. Do not accept arbitrary game binaries in this tool. Keep the phone's shader interface closed until the hardware protection and recovery tests pass.
