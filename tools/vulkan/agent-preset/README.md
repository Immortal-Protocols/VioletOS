# Optional native Vulkan preset builds

The actual agent workspace build entry point now accepts an experimental mode

```sh
./build --vulkan-preset neon-run --output /absolute/fresh-output
./build --vulkan-preset prism-bounce --output /absolute/fresh-output
./build --vulkan-preset moon-lander-vk --output /absolute/fresh-output
./build --vulkan-preset sunset-prism --output /absolute/fresh-output
./build --vulkan-preset neon-run --game /absolute/custom/game.c --output /absolute/fresh-output
```

From the source checkout use `sh tools/agent-workspace/build` in place of `./build`. Existing `./build NAME` behavior remains unchanged. Nothing activates this mode by default.

This compiles the real full Turnip phone client using the already prepared per-preset archive. It does not rebuild or modify that archive, generate a shader, run a game, install anything or change previous output. The output folder must be fresh. It contains the native AArch64 ELF, VBDL package and a build record with source/archive hashes, bundle checksum, wall time and pipeline ID. There is no deployment step.

The custom C source implements the same five game functions as the selected preset's original game.c. Its local headers are supported by the compiler's ordinary source-directory search. This enables gameplay changes such as speed, scoring and control behavior. The reviewed preset shader and its 12-float game-state contract remain fixed. Supplying a fragment shader or a different preset fails clearly. A new game requiring different shader semantics needs a separately reviewed template.

The runtime remains the exact preset Vulkan queue bridge described in tools/vulkan/play-phone/README.md. The command does not make general-purpose Vulkan available to arbitrary apps. It depends on this developer checkout, its prepared driver artifacts, headers, C++ runtime archives and sibling Violet builder toolchain. These dependencies are checked before compilation. They are not bundled into the current public Mac app.

## Entry point verification

All three baseline builds went through the actual shell build entry point and matched their prior full phone bundle byte for byte. The original outputs remained intact.

| Build | Wall seconds |
|---|---:|
| Neon Run baseline | 2.3452 |
| Prism Bounce baseline | 1.1899 |
| Moon Lander baseline | 2.6200 |
| Neon Run speed change from 0.24 to 0.32 | 4.3690 |

These are compile and package timings during other development work. They exclude model response time and device installation. The gameplay mod retained the exact same packed driver archive hash and produced a different ELF/bundle. A fresh copy was installed on the G Play over USB in 7.9 seconds. The faster version scored six points under timed touch input. The test app was removed afterward.

Eight checks passed: three baseline parity comparisons, the gameplay-only mod with an unchanged driver, unknown preset rejection, shader-file rejection, command-character input rejection and existing-output preservation. No generated app was executed.

The prepared mod bundle is `build/vulkan-agent-preset/neon-faster/vkfull-neon.vbdl`, and its baseline is `build/vulkan-agent-preset/neon-baseline/vkfull-neon.vbdl`. The mod checksum is `4873fcd91e68fa04ea26dfb814e6d41641fe329945a47e487b1de38101f38c2c`. Install naming is left to the caller, so the caller can use a separate app ID when preserving a baseline on a device.


## Fourth reviewed preset

`sunset-prism` selects the reviewed warm Prism shader, pipeline ID 4 and package ID
`vkfull-sunset`. It uses the prepared assets described in
`tools/vulkan/sunset/README.md`, including its exact-match queue bridge and static
Turnip archive. The default gameplay source remains Prism Bounce. `--game` can
change that gameplay while retaining the reviewed sunset shader; it cannot accept
an arbitrary shader. Runtime support for pipeline 4 is required on the device.

Run `python3 tools/vulkan/agent-preset/test_four.py` to exercise the actual workspace
entry point in a fresh random output directory. It checks byte parity against all
four prepared bundles, a Sunset gameplay-only speed edit, the edited game's host
state, unknown-preset and arbitrary-shader rejection, output-collision preservation,
and that the original bundles remain unchanged. It never installs or deploys.

The latest nine checks passed; details and output locations are recorded in
`test-results-four.json`. All four baselines were byte-identical. Changing the
Sunset ball's initial horizontal velocity from 0.23 to 0.28 changed its game state
and bundle while preserving the packed driver/archive hash. This is build and
host gameplay verification; no on-phone test was performed in this integration.
