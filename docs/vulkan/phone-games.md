# Vulkan games on the Moto G Play 2024

This is a private Vulkan 1.3 experiment based on VioletOS 21. Three games running on the Adreno 610 recorded dynamic rendering commands and submitted them with Mesa Turnip 26.3.3. Each full client contains a static driver. A separate small client for each game bypasses Mesa and calls the very same restricted GPU service directly.

## App-supplied shaders on one developer boot

Build from a trusted VioletOS development checkout with the Turnip and AArch64 toolchains described below. The [app builder](../../tools/vulkan/app-client/README.md) takes game.c and scene.frag. The ordinary game logic is cross-compiled. The local compiler uses a separate trusted state generator to capture GPU work. A new fragment shader requires a new app bundle only. No app name, shader hash, or per-game rule goes into the OS.

```sh
sh tools/agent-workspace/build --vulkan-app "$PWD/tools/vulkan/app-shader/examples/tide-run" --output "$PWD/build/tide-example"
python3 tools/vulkan/app-trust/test.py
```

### Approve games from your Mac

A Vulkan-enabled phone and the matching Mac companion support Store games without setup. To test locally signed games, pair the Mac and open Violet Agent. Build a game as above or run this once from a VioletOS checkout to create your compiler identity and display the key ID.

```sh
python3 tools/vulkan/app-trust/sign.py --init
shasum -a 256 "$HOME/Library/Application Support/Violet Agent/GameSigning/compiler.x963"
```

On the phone, open **Settings → Your Mac → Mac developer games**. The switch appears after the Mac offers a key. Compare the 12 characters shown in the confirmation with the start of the checksum, then tap **Trust** on the phone. Turn the switch off to revoke access. Approval survives a reboot. A new pairing or a different key requires another confirmation.

All checkouts under this Mac login use the same private `compiler.pem` in that GameSigning folder. Keep it private. Violet Agent reads only `compiler.x963`. Rebuild older local games signed with a checkout-specific key. The phone’s distribution key stays in place. See [Vulkan games](../../image/keys/README.md#vulkan-games) for release signing.

The new path supports one full-screen fragment shader, a fixed vertex shader, RGBA8 at 192 × 384 and 64 bytes of push constants. It does not offer arbitrary command submission, new descriptor layouts, textures, general vertex programs or compute. A different Mac needs its own development trust setup. The phone verifies the compiler signature before loading a program.

### Hardware record

On development boot `7d6ea977ce8c1e280ac36cb538d55620f165d08a38336df5b7903a1402464757` we installed three independent lab packages. Their signed program payloads and full SPIR-V digest fields were absent from the boot image. Each VBDL contained its signed program. On every successful launch, the service reported pipeline 5 and the corresponding first 32 bits of the compiled fragment digest. This short tag is diagnostic only. The signature covers the full digest and sparse program. The local lab branch contains the seven screen captures and the interval measurements in evidence/app-proof.json.

| App shader | GPU FPS | Sample |
| --- | ---: | ---: |
| Prism Aurora | 60.03 | 32 s |
| Prism with orbit | 59.98 | 32 s |
| Prism Sprint | 60.00 | 32 s |
| Tide Run | 59.99 | 35 s |
| Moon Lander original | 39.97 | 32 s |
| Moon Lander Lacuna | 60.02 | 32 s |
| Moon Lander Eclipse | 60.00 | 32 s |

Eclipse completed another 7,201 frames in 120.026 seconds at 60.00 GPU FPS. The Mac builder took 7.2 to 9.0 seconds per new game package, including independent compilation and signing. These figures exclude model latency, USB transfer and installation. The separate Light Lab results at commit `3101d9d` include the app and boot digests, screen captures, startup costs and samples.

The phone received the same USB touch pattern during each measurement. The FPS count is the difference in completed work on the service divided by elapsed host monotonic time, using the midpoint of each USB read. These samples include gameplay, end screens and repeated starts. Eclipse and Lacuna retained the original game.c. Eclipse reduces full-frame procedural noise and skips regions outside the lander, sky and mountains. It retained the detailed visual style. We changed several operations together so these runs cannot attribute the gain to any single operation.

The phone rejected a deliberately damaged signature with errno 13 and one extra refusal. The load and frame counters remained unchanged. A previous game resumed with its existing client. We observed 38 verified Home transitions across five test runs and seven replacements of working clients. They include a frozen Moon Lander update and replacing only one of two separately installed copies of the exact same Prism Sprint package. No sampled translation fault appeared. A direct USB capture can combine rows of adjacent frames. The test used programmatic touch events. It did not measure the physical panel or prove recovery from a real GPU fault.

The host suite passed 744 tests in each of the 4 KiB and 64 KiB configurations, with two ignored per configuration. The mocked service tests use the actual verifier with a discarded fixture key. The native apps logged unsupported AArch64 syscall 119 (sched_setscheduler) on startup and continued rendering. Each full driver bundle is about 17 MB. The loader alone logged about 1.1 seconds per start.

## Earlier per-client GPU memory and replacement trials

The follow-up development image was `1042dd25f58ec971a0eff47d156e86000add8bed19b23c395fd8dfdec7c9140a`. Two separately installed copies of Prism Bounce used the same reviewed program, ID 2. The GPU reported distinct client IDs and active address space identifiers 0x101 and 0x102. Both games kept their own context across Home transitions. We replaced the first with the [reviewed sunset shader](../../tools/vulkan/sunset/README.md). Its client changed from 1 to 3. The second copy kept its original palette and client 2. After the runtime logged the second app frozen, the same update retired its old process and started a new process with client 4 and shader 4.

Eight successful USB bundle replacements produced eight new clients after the initial two. Twenty additional switches between the two apps passed with advancing counters in the foreground, stopped counters at Home and zero reported translation faults. The test included all four presets and a faster Neon build. It exercised ten clients in succession, two at a time. The final service count was 4,527 completed renders. Both temporary packages were deleted and the prior Bro image restored by temporary boot. Neither slot was written.

The full host suite passed 742 tests per page configuration, with two skipped per configuration. The map tests check every virtual page for each of eight owner slots and four allowed programs. The scheduler tests exercise scratch initialization, close, reuse, stale roots, timeout and incomplete cleanup. A caller cannot choose the client ID through the draw request. Distinct opens have independent nonwrapping IDs. Duplicated or inherited descriptors retain the same authority until last close.

## Earlier per-pipeline baseline on one phone

| Full client | Rendered frames | Seconds | Renders per second | Mesa startup |
| --- | ---: | ---: | ---: | ---: |
| Neon Run | 2,164 | 36.053 | 60.0 | 546 ms |
| Prism Bounce | 1,988 | 33.141 | 60.0 | 555 ms |
| Moon Lander | 1,608 | 36.103 | 44.5 | 649 ms |

These warm samples count completed GPU renders copied to the caller’s target. The display can present fewer frames. All three use a 192 × 384 RGBA target scaled below the trusted system band. Screenshots came from the phone’s downsampled USB diagnostic endpoint. Reading rows from different display refreshes can split a moving object. A physical test is still needed for visible tearing, frame pacing, real touch latency, battery use and heat.

The signed development image SHA-256 was `233ec9edb4f3a9340e5fb973f4cb86cac3869e5ad7c6f95533b21184ef2eecfd`. The GPU service ELF SHA-256 was `a1c26b3699a3e4fca8a5ad14691bcd7b7e6ea5dcbc8c8c83da58250db17385f9`. Extracting the MMIO helper functions for testing produced a byte-identical GPU service. These tests used a temporary Fastboot boot. The device returns to the installed OS on restart.

## Runtime and builder verification

The [experimental workspace command](../../tools/vulkan/agent-preset/README.md) reproduced all three tested bundles byte for byte. The gameplay-only mod changed the Neon Run speed from 0.24 to 0.32. The game reached six gates with taps timed for the faster speed. The baseline also scored six under its own timing. This covers custom gameplay code with the existing graphics preset. Neither the production Mac UI nor model-generated changes were timed.

An initial switching run stopped at a USB long press on the Home tile. A fresh pass with shorter taps completed 24 consecutive transitions between full clients, confirming the selected pipeline, increasing frame counts, no reported SMMU fault, and a stopped queue after each return to Home. A separate series did nine switches between the small clients and another did five Neon full-app resumes. That trial exposed a stale frozen instance after replacement. The speed mod used a fresh process. The follow-up retires old processes by package root on committed updates.

The host integration suite passed 731 tests in each of two page-size configurations, with two skipped in each. Ten tests execute the actual queue scheduler on owned host memory, including timeout, failed root restoration, ownership, malformed requests, multiple pipelines, and conversion of every pixel in a synthetic frame. Hardware testing compared screenshots and counters. The tests do not qualify general GPU access or recovery from an actual hardware hang.

## Reproduce

1. Use the board’s [firmware and build guide](../../targets/moto-g-play-2024/README.md) and the local Mesa [Turnip build](../../tools/vulkan/turnip-modern/README.md) and [AArch64 cross build](../../tools/vulkan/cross/README.md). The lab and toolchain inputs are development dependencies. See each tool’s README for paths.
2. Build and check [the renderer](../../tools/vulkan/play/README.md), [Neon capture](../../tools/vulkan/template/README.md) [other captures](../../tools/vulkan/multi/README.md) and the [fourth reviewed shader](../../tools/vulkan/sunset/README.md). Reconstruct the recorded buffers and compare all three push inputs. The phone build checks all four sparse payload hashes before embedding the verified bytes.
3. For this temporary G Play image only, set `VIOLET_RELEASE=0`, `VIOLET_TURNIP_PLAY=1`, and use fresh initfs with GPU firmware and `--require-gpu`. Release mode, simultaneous staging checks, separate qualification probes, missing firmware, fingerprint probe and skipped initfs were each tested and rejected. Keep the original boot image available and identify the phone by serial and USB location before any reboot.
4. Build the [three full clients](../../tools/vulkan/play-phone/README.md). Build the sunset client as described above. Verify `vk: games ready  0x4`, serial, image identity, health, and the initial frame counter. Install the matching VBDLs. Confirm the app ID and a new process after an update. Run two copies on the same preset and compare `vk_client` and `vk_asid` across a verified freeze and replacement.
5. Start each game via its Home tile. Check Mesa initialization, a changing `vk_frames`, `vk_fence`, the expected `vk_pipeline`, and zero `vk_fsr`. Steer, observe the image, lose and restart, and switch through Home. After return to Home the counter should settle with `vk_stage=6`. Capture interval timing from a monotonic clock. Repeat transitions under load. A diagnostic USB tap can turn into a long press if its release is delayed.
6. Run `bash tests/integration/run.sh` for both host configurations and the [queue tests](../../tools/vulkan/play-phone/README.md) for each client. Tests use simulated hardware faults. Never induce an actual memory fault on a user’s phone. Measurements for individual build steps are [here](../../tools/vulkan/timing/README.md).

## Trust boundary

The full client verifies a known command layout locally. That improves diagnostics. Security rests on the GPU service. An app may request a reviewed preset or upload a compiler-signed program of at most 64 KiB for an owned target. Uploads contain a signed replay with code, sparse virtual addresses and initial command data. The local signer independently rebuilds from source. It rejects incompatible or oversized shaders, noncanonical loops, more than four loops and combined iteration budgets above 64. The verifier checks the signature, layout, ascending addresses and forbidden push range before any device write. The synchronous upload borrows a stable snapshot from the runtime. A draw uses an owned target and 16 bounded float values. Pipeline 5 is unavailable before a valid upload by that client. The service serializes draws, checks the system map and private tables at preparation, changes TTBR0 and ASID while idle, invalidates translations, waits for retirement and restores the system map before returning pixels. Uncertain retirement or a failed translation switch takes the service offline.

The service gives each live GPU client its own page table, ASID, writable scratch, constants, initialization and command pages. Eight slots use 0xf2c00000 through 0xf315ffff. Immutable seeds occupy 0xf3160000 through 0xf31dffff, followed by eight 16 KiB tables. The next two MiB starting at 0xf3200000 hold private executable slots of 128 KiB each plus alignment padding. The system GPU cannot map these eight MiB. The allocator starts at 0xf3400000 with 12 MiB remaining. Only the service writes private code, which the owning GPU client sees read-only at 0xf1100000. The service clears it on retirement and reinitialization. A program selection only changes which read-only executable and trusted initial state are used. A frozen client keeps its slot. Last close requires retirement, idle hardware, no translation fault and a verified system root before unlink and scrub. Uncertain cleanup can strand a slot and needs recovery work.

These restricted contexts share trusted SQE, ring and fence infrastructure. The client cannot supply unsigned device instructions. This assumes a trusted development machine, compiler, local signer and key. A process with access to that key is inside the trust boundary. This setup is unsuitable for signing untrusted downloads or for a public build service. The tests demonstrate separate mappings and resource lifetime on the reviewed path. They cannot certify containment of arbitrary shader execution, cache behavior on faults or recovery from a wedged engine.

## Before release

* Keep raw shader submission disabled. A wider API needs protected queue infrastructure, bounded resource and compiler budgets, command validation outside the app, robust buffer access and reliable preemption or recovery. Verify eight live clients and teardown under memory pressure before evaluating third-party shaders.
* Treat the measured 17 MB per full client and CPU copy as prototype costs. Compare a shared driver against the 192 KiB preset client, profile the Lander fragment workload, and measure at higher resolution.
* Test mixed foreground and background apps, power transitions, a normal reboot, long gameplay and interrupted installs on release-equivalent hardware. Verify physical display and touch. Check older non-Vulkan apps on both supported boards.
* The experiment covers one specific draw path and binary fence behavior. No Vulkan conformance claim, public API, production switch or general driver release follows from these tests.
