# Turnip 26.3.3 offline Vulkan 1.3 compiler

The official Mesa 26.3.3 archive used in this experiment has SHA-256 `36d5dd6f96244ceb3ab27e93cd20da63c8c57800151d032955d4d7adc81df025`. The backend copies the real board metadata, GPU ID610, chip ID `0x06010001`, GMEM132KiB at `0x00100000`. The enumerated device is a compiler target. It is not evidence of connected hardware.

Apply `offline.patch` to an extracted source tree and copy `tu_knl_offline.cc` into `src/freedreno/vulkan`. Configure as in the older offline experiment with all kernel drivers disabled. Use a real glslangValidator>=12.2 on the build PATH. This experiment builds upstream glslang15.1.0 locally with `-DENABLE_OPT=OFF -DENABLE_HLSL=OFF -DENABLE_GLSLANG_BINARIES=ON`, and uses the worktree's local Meson, Ninja and Bison. No system installs are needed.

```sh
meson setup mbuild mesa-26.3.3 -Dtools= -Dgallium-drivers= -Dvulkan-drivers=freedreno -Dfreedreno-kmds= -Dplatforms= -Dglx=disabled -Degl=disabled -Dgbm=disabled -Dllvm=disabled -Dgles1=disabled -Dgles2=disabled -Dopengl=false -Dshared-glapi=disabled -Dbuild-tests=false -Dvideo-codecs= -Dzstd=disabled
ninja -C mbuild -j6 src/freedreno/vulkan/libvulkan_freedreno.dylib
clang -DVK_NO_PROTOTYPES -Imesa-26.3.3/include pipelines.c -o pipelines
./pipelines /absolute/libvulkan_freedreno.dylib vertex.spv scene.spv fill.spv
```

The harness requests Vulkan1.3, and Mesa reports `Turnip Adreno (TM)610 Vulkan1.3.363`. It creates a real Turnip Vulkan instance and device, graphics shader modules, a render pass, graphics pipeline layout and pipeline; it then creates a compute storage-buffer descriptor layout and compute pipeline for `tools/vulkan/probe/fill.comp`. Every object is destroyed and the process exits0.

The macOS adaptations handle optional entrypoints and condition-variable clocks. Physical device initialization skips CPU cache-granularity detection only for the named offline backend, avoiding a forbidden CTR_EL0 read. The kernel backend supplies reference-counted host allocations for pipeline state and shader uploads. It neither opens device files nor performs GPU execution. Application rendering, performance and isolation must be tested through the separate real handset backend. This test adapter is not a production GPU driver.

The modern library is roughly20MiB; the complete modern source, glslang, build and result tree used957MiB. The successful dylib lives under `build/turnip-modern/mbuild/src/freedreno/vulkan`. The pipeline harness is `build/turnip-modern/pipelines`, and the initial API test log is `build/turnip-modern/pipeline2.log`.

The canonical six examples, Caustic Water, Crystal Study, Moon Lander, Neon Run, Prism Bounce and Orbit Mesh, each passed three runs. All18 runs created both graphics and compute pipelines and exited0. Orbit Mesh used its own vertex stage. The other examples used the real shared fullscreen vertex stage. Total process times were around0.25–0.30seconds, including loading the driver, creating the instance/device, both pipelines and teardown. These measurements exclude any rendering, installation, game source generation or Vulkan compiler build. Results are in `build/turnip-modern/results/results.json` with individual logs. No GPU commands were submitted.
