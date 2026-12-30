# Arrakis on the Moto G Play 2024

This is a developer-only build of the original C game. Use the fogona temporary boot procedure with `VIOLET_RELEASE=0`, `VIOLET_TURNIP_PLAY=1`, the matching local test public key and the board's GPU firmware. Keep the production and test keys separate. The checked game saves under `/data/vkarrqa`. The comparison package uses a different save path.

## Launch screen trial

Build the interactive game first. The second step adds one launch image to a copy of the same bundle. It checks that packaging the executable on its own still reproduces the baseline bundle byte for byte.

```sh
python3 tools/vulkan/arrakis/phone/build.py --fast
python3 tools/vulkan/arrakis/phone/cover.py
```

The game without the cover lives under `build/arrakis-phone`. The copy with a cover lives under `build/arrakis-cover`. Both use the same game ID, save path, executable, shaders, and permissions. Keep the optional pipeline cache off for this comparison. Only the development G Play Vulkan runtime reads the optional `launch.idx` file from a mounted bundle on a cold Home tile tap. It has a fixed 256-entry BGRX palette followed by 720 × 1528 byte indices. The runtime forces opaque color and reserves the top 72 rows for the system. Missing or malformed data leaves the usual opening path in place.

The card is rendered from the title scene with the game’s own typeface. It reads Loading until the first live frame replaces it. The game handles Begin. There is no minimum wait. Time the cover separately from the first playable screen and test a warm return to a paused game.

On the temporary G Play image, three cold Home launches of the same reinstalled test bundle queued the card in 60.2 ms each (read plus draw, excluding the Home animation and display latency). Full-frame captures showed Loading and then Begin. Two additional timing measurements within those three runs put the first observed Vulkan frame at 1.95 s and 1.89 s from the USB tap, using host polling. This is comparable to a previous 2.03 s launch without the cover. These samples establish no speedup. Begin started gameplay, returning from Home to the paused hunt preserved 21.8 m and two eaten, and Resume continued the hunt. GPU error and translation fault counters stayed zero. The installed OS was unchanged. A normal restart removes the temporary runtime support.

## Matched chase comparison

```sh
python3 tools/vulkan/arrakis/phone/legacy.py
python3 tools/vulkan/arrakis/phone/build.py --fast --bench
sh tools/vulkan/arrakis/game/test_replay.sh fast
```

Use separate test app IDs for the reference and Vulkan bundles. Each replays the same 600 frames without reading or writing a save. Capture overlapping device logs as PREFIXa.status, PREFIXb.status and PREFIXc.status to preserve all ten samples. Run `python3 tools/vulkan/arrakis/phone/compare.py LOG_DIRECTORY --pair REFERENCE_PREFIX VULKAN_PREFIX`, repeating the pair flag for additional runs. Comparisons reject missing windows or differing headings. Actual elapsed time determines FPS. The initial window includes first Vulkan setup but legacy setup preceded its timer. These are game-loop timings, not tap-to-play measurements.

Three complete pairs on the development handset averaged 59.5 fps on Vulkan versus 58.2 fps on the reference after the first 60 frames. Including those frames gave 56.6 versus 58.2. A fourth Vulkan capture missed one log window and was excluded. The interactive close-up remained slower than the chase, with one sample at 46.1 fps. Full-frame USB captures of steering and diving showed a single control and intact text. The host test compared 272 pairs of incremental and complete draws. Qualification of an installed, signed release remains separate.

## Reproduce the earlier renderer

Start at the repo root with the toolchains and local dependencies from the Vulkan recording, cross and app-trust experiments already prepared. This includes the patched Mesa 26.3.3 offline driver, the AArch64 cross runtime, the NDK, and the sibling VioletOS-vulkan-lab MoltenVK SDK. Set `ARRAKIS_ROOT` to the original checkout if it is not in the sibling port-arrakis directory. The adapter checks source hashes before patching its private copy.

```sh
python3 tools/vulkan/arrakis/phone/build.py --hud
python3 tools/vulkan/arrakis/capture/test_capture.py
python3 tools/vulkan/arrakis/capture/test_upload.py
python3 tools/vulkan/arrakis/capture/test_validation.py
AR_RENDERER_OUT="$PWD/build/vulkan-arrakis-renderer-hud" AR_HUD_EXPECT=1 python3 tools/vulkan/arrakis/renderer/test.py
sh tools/vulkan/arrakis/game/test_replay.sh
bash tests/integration/run.sh gpu_mesh_layout
```

The phone builder compiles a steering frame, records two batches of three independent Turnip captures, compares the immutable templates, builds the matching queue adapter and signs the verified template. The bundle, manifest and signed program are in `build/arrakis-phone`. Omitting `--hud` selects the older reduced HUD baseline. Neither command installs or flashes anything. Install the bundle as `vkarrqa` (Arrakis VK) on the verified test device only. The public OS lacks this development interface.

## Memory and execution

One foreground mesh uses a dedicated GPU address space. The framebuffer occupies the normal presentation pool. Only unused scratch slots can be borrowed. The private page tables, code, seeds and existing allocations remain reserved. Closing waits for queue completion, wipes the mapped storage and releases the loan. Legacy geometry can also use idle scratch through a separate GPU page table. The app cannot supply raw hardware work to the kernel. It carries a developer-signed, pre-recorded draw template. The service checks the signature, fixed layout, target ownership, input spans and indirect draw counts. Only the signed input ranges change per frame. Rebinding forces the queue to verify all fixed data again and fully upload each mutable range.

The current HUD uses a linear RGBA texture with a padded pitch of 3072 bytes. The renderer excludes transparent rows and reports changed byte ranges, including cleared geometry tails. The queue compares pages within those ranges. On upload failure the cache is invalidated. A valid first bind and a failed submit are never counted as evidence of continuous gameplay by themselves.

## Handset results

The phone ran the temporary development image with SHA-256
`258ef9b3c69040b9d74b60e782855ba09d2ac6271c98e97333e8acdea7f2301a`.
The tested game bundle SHA-256 was
`6f615a91369178d0ba3a348c49d315b0743dc85f8809c936f9245ce7ac00472a`.
The full HUD build used 14,090,240 data bytes plus 131,072 code bytes. The local app build took 15.3 seconds with dependencies present. The launcher reported Vulkan mode, 720 × 1528, pipeline 6, address space 0x201 and program 0x4995b353. The original game reported GPU mode at the same resolution.

| New hunt without screenshots | Original GPU | Vulkan |
| --- | ---: | ---: |
| Opening mean, five samples | 59.8 fps | 49.4 fps |
| Transition sample | 56.6 fps | 46.8 fps |
| Close-up sample | 39.5 fps | 35.3 fps |

Each game reports after 60 frames or about one second. The window crossing from menus into play was excluded. During the opening, Vulkan typically spent about 9–10 ms on submission through completion, 3.3–3.5 ms uploading data and 2.6–2.7 ms on presentation. The game's legacy gpu_us field is a placeholder in the Vulkan adapter. Use mesh avg60 timing instead. A count of triangles is the final frame of a reporting window.

Phone checks covered USB-driven steering both ways, diving, release, scoring, controls, pausing and resuming. Three round trips preserved independent paused states. An app with one changed signature byte failed three times with no new GPU frames. Reinstalling the valid app restored rendering on the same boot. Tide Run then loaded a separate signed shader on pipeline 5 and switching back restored Arrakis. GPU and SMMU error counters stayed zero in those samples.

This is a restricted development profile. It has no release qualification for arbitrary shader execution. That earlier build trailed the original. Its USB captures could combine rows from different frames. Two transient artifacts need independent inspection on the physical display. Verify physical touch, thermal endurance, isolation, recovery and the exact production image before considering a release. The subsequently rebuilt image after formatting has a different hash and was not booted.
