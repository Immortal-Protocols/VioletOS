Build the small fixed GPU preset clients with python3 tools/vulkan/multi-clients/build.py. Outputs stay in build/vulkan-multi-clients. The source wrapper is read from tools/vulkan/play-phone/main.c and never edited. Generated copies replace only the preset ID and log label, then link the matching original lab gameplay C file.

Prism Bounce GPU uses app ID vkg-prism, preset 2 and artifact build/vulkan-multi-clients/prism-bounce/vkg-prism.vbdl. It drags the paddle horizontally to bounce the ball into the targets.

Moon Lander GPU uses app ID vkg-lander, preset 3 and artifact build/vulkan-multi-clients/moon-lander-vk/vkg-lander.vbdl. Hold to thrust and move horizontally to tilt. It preserves the lab model's landing and fuel thresholds. Its MIT original-game attribution remains in the lab example.

Both wrappers normalize touch against the entire display width and content height below the 72-pixel system header. Their shader scene dimensions are fixed at 192 by 384, and the GPU result is scaled to that content region on presentation. Their fixed shader push layout is scene vec4 followed by the matching game's twelve floats. Touching a game-over state resets the game. The wrapper releases the GPU target on focus loss and recreates it on return. The runtime reports fixed-preset submission failures on the screen; it does not use CPU shader rendering as a fallback.

Both client ELFs passed the Violet loader inspector, and both 196,608-byte VBDLs passed chunk inspection with zero bad chunks. Host checks verified the unavailable-device exit and visible error page. ASan and UBSan gameplay tests covered breakout scoring/death/reset and Moon Lander safe landing, hard landings, excess tilt, lateral speed, fuel exhaustion and finite uniforms. These are build and host results. No handset execution was performed by these scripts.

The trusted driver must separately provide matching captured shader presets 2 and 3. An app compiling successfully does not establish that the current phone image includes those presets. This path calls the fixed developer service ioctl directly. The separate full Turnip client is maintained by the phone-wrapper task.
