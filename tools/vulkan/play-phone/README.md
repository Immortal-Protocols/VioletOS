# Verified preset Vulkan phone clients

The small clients run game logic and touch on the CPU, submit a fixed GPU shader preset through the developer service, and present the GPU-rendered target. The experimental full clients additionally link real Mesa Turnip 26.3.3, create a Vulkan 1.3 graphics pipeline, record a dynamic fullscreen draw, and call actual `vkQueueSubmit` every frame.

The full-client KNL adapter accepts only one pinned game recording. It validates the primary IB address, size and offset, every allocation's address, size, flags and saved name, and every BO word except one identified 64-byte push payload. It extracts that payload directly from recorded command-buffer memory. It then invokes the fixed typed GPU ioctl and propagates failures through Vulkan. There is no independent duplicate push submission in the full client. Other shaders or command structures are rejected.

The service receives no application-provided executable shader or raw GPU command. This is a restricted Vulkan bridge for three reviewed presets. It does not provide a general-purpose Vulkan driver or isolated app-defined GPU programs.

## Build and output

```sh
python3 tools/vulkan/play-phone/build.py --full-turnip
python3 tools/vulkan/play-phone/build.py --full-turnip --game prism-bounce
python3 tools/vulkan/play-phone/build.py --full-turnip --game moon-lander-vk
```

| Game | Pipeline | Full app ID | ELF bytes | Bundle bytes |
|---|---:|---|---:|---:|
| Neon Run | 1 | vkfull-neon | 16,764,728 | 16,842,752 |
| Prism Bounce | 2 | vkfull-prism | 16,758,352 | 16,842,752 |
| Moon Lander | 3 | vkfull-moon | 16,783,248 | 16,908,288 |

Neon outputs are under `build/vulkan-play-phone`. The other games use subdirectories `prism-bounce` and `moon-lander-vk`, so their builds preserve Neon artifacts. Each full app has a same-named `.vbdl` bundle. Small client IDs are vkg-neon, vkg-prism and vkg-moon. All six ELFs pass Violet's real loader checks.

The phone request uses `/dev/violet/gpu`, a 192 × 384 target, and the 80-byte developer ioctl `0xc050568a`. First push floats are the render dimensions. The returned fence must be nonzero. Presentation preserves the trusted 72-pixel system band. Focus loss releases the GPU target, focus gain recreates it, and fresh touch after game over resets that game.

## Evidence

All three full clients ran on the physical G Play. The GPU service measured 60.0, 60.0 and 44.5 completed renders per second respectively over 33–36 second intervals. See [phone results and limitations](../../../docs/vulkan/phone-games.md).

Each game passed eleven tests against real Mac Turnip queue submission. A valid recording reached an actual ioctl on `/dev/null`, whose failure propagated as VK_ERROR_DEVICE_LOST. Corrupting each of eight BOs, inserting NaN in recorded push memory or changing its width was rejected before ioctl with VK_ERROR_FEATURE_NOT_PRESENT. Those negative tests do not simulate successful GPU rendering.

Missing GPU support shows an error screen once, logs its failing phase, then exits after three seconds. Phase and numeric codes identify initialization, recording, BO shape/bytes, IB shape, invalid push values and the service ioctl. Host error-image rendering and ordinary no-device startup were tested. The full app also logs AArch64 fault PC, LR and LR relative to main.

## Static driver details

The private KNL backing allocator rounds allocations to 16 KiB to match the pinned template captured on the Mac. This leaves the phone's physical page size unchanged. Mesa's supported TU_BUILD_ID_OVERRIDE is scoped to the exact archive, shaders and fixture because static dladdr/timestamp driver identification is unavailable. The driver archive is whole-linked to retain weak dispatch implementations, with one duplicate generated IR3 decoder removed and unused sections collected.

Only private build copies of Mesa objects are modified. The original Mesa source and archive remain intact. Device deployment and release decisions belong to the parent task.
