This trusted local AOT compiler accepts an application fragment shader and captures reviewed command data for developer signing. It does not compile or run an application's game.c on the Mac.

Invoke it with a directory containing game.c and scene.frag

    python3 tools/vulkan/app-shader/build.py --source /absolute/local/app --out /absolute/fresh/capture

The output must be fresh. Inputs are snapshotted before compilation. The original source directory is never written. scene.frag is copied into the capture directory for the signer to rebuild independently. The game.c bytes are hashed for provenance but not included in host compiler commands. The recorder links only the fixed capture_game.c from this tool. The application C is compiled for the phone by the separate app-client builder.

The shader follows the current small fullscreen ABI. A single fragment main receives four vec4 push constants at offsets 0,16,32,48 and emits one vec4 at output location zero. The first vector holds resolution and time; the remaining twelve floats belong to the application. GLSL includes are forbidden, including continued or comment-separated directive forms. Compilation uses a frozen private source copy. SPIR-V validation, capability checks and reflection reject descriptor resources, vertex inputs, unsupported outputs and incompatible push layouts. This is a local authoring interface, not a remotely exposed compiler or shader-termination proof.

Outputs include scene.frag, scene.vert.spv, scene.frag.spv, shaders.h, game.fixed and game.json. game.fixed contains the sparse reviewed GPU seed. Metadata records bounds, shaders, source hashes, command buffer, readback destination and the 64-byte push location. All zero, per-word sentinel and fixed real-shaped input captures must reproduce with changes confined exactly to that push range. No source or command acceptance rule is relaxed for new shaders.

Signing is a separate step provided by the parent trust tool

    python3 tools/vulkan/app-trust/sign.py /absolute/capture /absolute/program.vks

The signer rebuilds the snapshotted fragment source independently using blank application C and fixed inputs: the pinned NDK 28.2 shader tools and the Turnip build at build/turnip-modern, which may be a link. It ignores every VIOLET_, VULKAN_ and ANDROID_ override, compares the exact captured payload, then emits a developer signature. The device trust implementation and per-app upload/submit wrapper belong to the parent task. None of these commands deploys, installs or publishes a program.

Three examples demonstrate application-authored graphics

| Example | New visuals | A610 fragment code |
| --- | --- | ---: |
| prism-aurora | Aurora ribbons, stars, glass tiles, copper paddle and pearl ball | 6,656 bytes |
| moon-lacuna | Ringed planet, layered mountains, light lunar surface and detailed lander | 2,816 bytes |
| prism-aurora-update | Animated orbital shield around the ball and a paddle light field | 7,168 bytes |

The two Aurora examples have byte-identical game.c. The update changes only shader source, while preserving the game state model and controls. Lacuna retains the MIT Moon Lander gameplay adaptation and its license. Its fragment code is 69% smaller than the prior 9,096-byte Moon Lander shader, which makes it a cheaper candidate rather than an established handset speedup.

Run python3 tools/vulkan/app-shader/test.py for actual Mac Vulkan previews using only the known trusted reference game models shipped here. It also tests seven rejection cases. The three previews were visually checked. The shader-only update changed 373 pixels by more than six color levels at frame 48. Captured shader hashes matched the preview hashes. No application-supplied C is executed by that preview test.

Run python3 tools/vulkan/app-shader/test_capture_input.py to prove the host boundary. It supplies game.c containing a deliberate compile-time error, yet all three capture modes succeed because only the trusted stub is linked on the host.

Prepared capture directories are build/vulkan-app-shader/prism-aurora, moon-lacuna and prism-aurora-update. Each includes a program.vks developer signature from the independent signer. Preview and rejection evidence is under build/vulkan-app-shader-tests. No handset execution is claimed by this component.
