# Trusted Arrakis offline capture

For the current full-resolution hardware profile, use the [phone build](../phone/README.md). To inspect the default renderer separately, build it first, then capture a fixed real game frame.

```sh
python3 tools/vulkan/arrakis/capture/capture.py --sysmem --bgra --width 720 --height 1528 --pitch 2880 \
  --renderer build/vulkan-arrakis-renderer/arrakis-record \
  --out build/vulkan-arrakis-sysmem \
  "$PWD/tools/vulkan/arrakis/game/build/steer.frame"
python3 tools/vulkan/arrakis/capture/build_hook.py \
  --capture build/vulkan-arrakis-sysmem \
  --out build/vulkan-arrakis-sysmem-cross
python3 tools/vulkan/arrakis/capture/test_capture.py
python3 tools/vulkan/arrakis/capture/test_upload.py
python3 tools/vulkan/arrakis/capture/test_validation.py
```

The output directory must be empty. Three fresh processes must reproduce every BO byte and command entry. The generated `arrakis.json` records the complete BO allocation map, flags, mutable input ranges, readback address and pitch. `arrakis.fixed` stores all nonzero address/u32 pairs. `hardware_replay` remains false until a separate handset test. Capture submits nothing.

Data VAs are bounded by 0xf2c00000–0xf3c00000 and executable VAs by 0xf1100000–0xf1120000. The renderer marks buffers through `record_buffer(label,buffer,offset,length)` and readback through `record_readback(buffer)`. Mutable inputs are buffers containing vertices, uniforms and texture upload data. They cannot overlap executable allocations. The runtime queue adapter verifies every other BO word and all primary IB entries against the fixed template before invoking the owning OS bridge.

`libturnip-arrakis.a` contains the private AArch64 allocator and queue adapter. Link the renderer/game with that archive and existing musl/C++ runtimes. The caller supplies `mesh_upload(fd,target,gpu_va,src,length)` and `mesh_submit(fd,target,fence,sample)`, both returning zero on success. The former receives changed aligned pages, coalesced up to eight MiB. Zeroed changes are included. Failed uploads are retried and binding a new target invalidates cached inputs. The adapter exposes the existing `violet_play_bind_gpu`, `violet_play_last_result` and error reason interfaces. GPU readback/presentation is owned by the caller.

The earlier reduced-resolution experiment used 9,682,944 bytes and three primary command entries in sysmem mode. Readback is RGBA8, 360×764, pitch 1440, at 0xf32ac000. The nonmutable sparse seed is about 172 KB, requiring the OS staging path rather than a 64 KB command. This is one trusted renderer with static commands. It does not accept arbitrary application GPU commands.

Command reuse validates every static BO word on the first submit for a binding or allocation generation. Later submits retain BO and primary command shape checks. The server continues executing its immutable recorded commands. A local change to command-memory contents after initial validation is never uploaded. Binding a different target or freeing/allocating a BO forces full validation again.
