Arrakis game adapter

Run `python3 prepare.py` to create build/source from the original Arrakis checkout. The adapter checks each C source and header against sources.json. The adapter retains the game's simulation, procedural artwork, sky, menus, audio, input and lifecycle. The copied phone entry saves to /data/vkarrqa and exits if Vulkan drawing fails. It never presents the software framebuffer.

Compile phone.c as the game translation unit, with the shipped violet_gpu.h in the include path. Link these backend hooks against the phone transport and the renderer.

```c
int arrakis_vulkan_frame(const ArFrame *frame);
int arrakis_vulkan_present(unsigned safe_y);
void arrakis_vulkan_release(void);
```

The frame hook returns zero on success. It should lazily create the phone target and initialize the transport, then call ar_record and ar_submit. The present hook presents at physical y72 over the game's1528-pixel canvas. The release hook destroys the phone target, invalidates the upload cache and allows a fresh frame after focus returns. It is invoked whenever the original game releases its shadow target on blur, low-memory or shutdown.

bridge.h stores CPU copies of the game's GPU resource inputs. It parses the original V3D1 draw stream into renderer/arrakis.h's fixed ArFrame triangle arrays. Indexed dune and quad draws are expanded. Opaque, alpha, additive and menu wash retain their original order and blend/depth groups. The sky is the game's actual96x128 atmospheric texture with its original end row. HUD halves are combined into the original720x1528 canvas. Hidden HUD halves are cleared. No CPU rasterizer is used.

The VIOLET_GPU_MOCK macro selects the original source's resource-call seam. In this adapter its implementations collect GPU inputs for Vulkan. The host software rasterizer from gpu-tests.c is never included in phone.c.

The geometry is already projected by the source into NDC. The source uses an identity MVP for color geometry. Lighting and fog are baked into vertex colors, so no new fog model is introduced.

Host scene export

```sh
clang -O2 -ffast-math -fwrapv -I/path/to/shipping/apps/lib/violet/include export.c -o build/export
./build/export cover build/cover.frame
./build/export play build/play.frame
./build/export steer build/steer.frame
./build/export eclipse build/eclipse.frame
./build/export pause build/pause.frame
```

Each output is one raw ArFrame,8,357,076 bytes with the current ABI. Repeating play produced byte-identical output. The steering test starts a fresh hunt, drags from348,1107 to510,1108, advances25 simulation ticks, then releases. It asserts rightward steering and verifies the release clears the pressed state. Observed heading advanced from0 to0.515698 radians with finger0.76. The legacy touch.c replay still fails its heading assertion. The earlier dive puts the game in cinematic scene 2, which processes the scene instead of normal steering even with finger set to 0.76. The new replay checks steering during active play. This adapter does not alter that gameplay code.

Before counting phone qualification, confirm current telemetry says mode=vulkan, captures contain the original desert and sculpted worm, steering changes the real game, blur/resume recreates the target and saved progression remains in the QA namespace. A frame export or host rendering alone does not establish phone execution or performance.

HUD damage

The adapter retains the complete HUD in ArFrame across submissions. Each original texture upload records its changed row interval. The assembled texture copies those rows within the source's current visible crop and clears old rows when the visible crop changes. Stable frames do not copy or clear the complete HUD. Geometry padding clears only the previous frame's used vertices.

During the frame hook, `arrakis_game_hud_damage` from hud_dirty.h returns at most two full-width row bands in source720x1528 coordinates. Old pixels that need erasing are included. A first frame and recreated target damage the complete HUD. `arrakis_game_hud_epoch` increments on target retirement. If the backend rejects a frame, its damage remains pending for the next attempt. The ArFrame binary layout is unchanged.

The renderer can round each damage interval outward to even rows when making its2x2 HUD texture. It should preserve its scaled HUD between frames and upload those regions only. An absent HUD damage function in host standalone exports means the renderer should process the complete input texture.

`test_hud.c` drives100 source frames and compares every assembled HUD byte against the original resource's current draw bands. It checks that every changed row is damaged, hidden rows erase, retries retain damage, and focus resets force a complete refresh.86 frames need no HUD update. The test does not establish the cause of the photographed split thumb circle. The deterministic play snapshot's HUD was identical before and after this adapter change, so the renderer and phone upload path still need verification against a matching frame.

Run `sh tools/vulkan/arrakis/game/test_replay.sh` after the [phone build](../phone/README.md). It compares incremental HUD rendering with forced full refreshes at native resolution through steering, dive, release, pause and target recreation.
