Matched phone benchmark

Prepare two distinct output directories. Neither command needs to rewrite the active phone build's generated source.

```sh
python3 prepare.py --backend legacy --out build/bench-legacy
python3 prepare.py --backend vulkan --out build/bench-vulkan
```

Both generated phone.c files contain the same timing instrumentation behind `AR_BENCH`. Compile with `-DAR_BENCH=1`, optionally `-DAR_BENCH_FRAMES=600`. The Vulkan translation unit must still define VIOLET_GPU_MOCK and include bridge.h after its prepared phone.c. The legacy translation unit uses its direct V21 GPU calls and no bridge. The script build/vulkan-review/legacy.py patches the OS to support that legacy comparison; it does not build the game.

Benchmark mode starts a fresh hunt seeded by boot(1,0), bypasses save reads and writes, advances exactly1/60 second per frame and applies the same240-frame steering/dive/release sequence. It ignores ordinary touchscreen input during the replay while preserving lifecycle events. A failed GPU frame aborts qualification. The default stops after600 rendered loop iterations.

Every60frames, `arrbench` logs backend, cumulative frame number, real elapsed FPS, average loop wall time, simulation time, audio time, the complete submit-and-present call time, total work time and pacing wait time. The simulation clock remains frame/60 even when the real phone runs slower. FPS uses real monotonic elapsed time. These numbers must come from the same phone/image with matching display, audio, game source and compiler settings for a useful comparison. Normal builds omit all benchmark replay/timing code.

CPU adapter comparison

`AR_BRIDGE_FAST=1` is the default. Non-indexed arrays use one bounds-checked memcpy. Indexed quads use a bulk expansion only after verifying the complete original static index buffer. Other indexed draws retain the generic path. Set `-DAR_BRIDGE_FAST=0` for the baseline.

`bench_bridge.c` measures real scene simulation and adapter preparation through300frames including steering and pause. It does no rendering and cannot establish GPU or phone FPS. Build it with each fast setting after generating build/timing-tests/vulkan. For correctness, additionally define AR_BRIDGE_HASH_FRAMES to hash every full output frame after the timed interval. Baseline and fast versions matched all300frame hashes, geometry counts and final frames. Three ordinary timing runs saved about13microseconds per frame on this Mac. Phone benefits require measurement.
