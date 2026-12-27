# Adreno 610 fixed workload test

Mesa Turnip generates the commands on the Mac. The G Play executes those
specific commands in its trusted boot diagnostic before any application runs.
This tests the phone GPU with Vulkan-generated work. Applications still
cannot make Vulkan calls to the phone GPU. Existing phone games continue to
use their original renderer. No performance or conformance claim follows.

## Generate

Prepare the offline Mesa tree as in ../turnip-modern, then from the repo root run

```sh
python3 tools/vulkan/probe/build.py
python3 tools/vulkan/triangle/build.py
python3 tools/vulkan/dynamic/build.py
python3 tools/vulkan/record/run.py
python3 tools/vulkan/record/fixed.py
```

The recorder links a separate host library with fixed allocation addresses.
It stops after vkEndCommandBuffer, before submission. Each case starts from
a fresh process and checks all allocation contents and primary buffer ranges
across five repeats. The optional --legacy flag uses the older Mesa tree and
runs the two Vulkan 1.0 workloads. Only the modern output is eligible for the
fixed test.

The boot test accepts only two pinned captures. One compute workgroup writes
one 32-bit value. The other uses Vulkan 1.3 dynamic rendering and copies a
64 by 64 RGBA8 triangle to a linear buffer. Each case starts with a cleared
pool and a poisoned output word. Timestamps 7 and 8 are separate from the
preceding loader test. The code waits with a deadline, checks CB0 faults,
compares the output with the original Mac tests and clears the scratch space
on success. No pointer, shader or command from an application is used.

## Scope and operation

For an isolated full build, use the board's normal firmware paths and
--require-gpu, VIOLET_RELEASE=0, VIOLET_SYSTEM_VERSION=21 and
VIOLET_TURNIP_QUALIFY=1. Do not combine with --fp-probe, which uses a
temporary logging buffer inside the GPU pool. A release build must reject
this option. Never use an image built with a stale initfs. Boot temporarily
on an identified development handset as in the board guide. Check the
targeted boot log and wait for the matching healthy status after each boot.

```sh
python3 tools/vulkan/record/verify.py path/to/boot.img results.json \
  --run boot1.log status1.txt --run boot2.log status2.txt
```

The checker compares the running image layout, GPU identity, fault count,
health, dispatch order, result words and pixel coordinates. The SHA-256
records the host file. USB loader metadata alone is not a measurement of the
entire boot image. The output excludes raw USB logs and hardware identifiers.

Keep this developer experiment separate from app execution. The fixed
workloads use the loader's original shared translation context. The inactive
data-only table experiment is separate. Before exposing custom shaders,
the driver needs isolated mappings, protected command submission, device
loss and recovery handling, and presentation through the compositor.
