# Android apps on VioletOS: a feasibility spike

December 30, 2026. Measured in the AArch64 QEMU image, not on a handset.

## Recommendation

**Go, in stages, with route A: run Android's own runtime (ART) as an ordinary
VioletOS app.** Do not pursue a virtual machine or wasmdroid in Ladybird for the
phones we support.

ART already runs. An unmodified Android 10-era ART executed a `.dex` file inside
a sealed VioletOS bundle, with no permissions, no change to the OS and Violet
Shield on. What is missing is the Android *framework* (activities, views,
Binder services), and that is most of the work. **No APK and no Android
screen has run yet.**

The realistic goal is selected apps that don't need Google services. It is not
"Android on VioletOS". Stop after milestone 2 if its limits are not met.

| Milestone | Done when |
| --- | --- |
| 1. Fast start, on a handset | On a Moto G Play, the bundle here passes its checks and reaches `Main` in under 2 s. This needs ART and `dex2oat` built from source with 64 KiB-separated code, so the libraries can be compiled ahead of time. The JIT stays off. |
| 2. One real APK with a screen | A simple open-source APK, unmodified, opens an Activity, draws text and a button, takes a tap, and pauses and resumes. It uses under 200 MB. Packing turns the APK into a sealed bundle and maps its Android permissions to VioletOS capabilities. |
| 3. A measured set of apps | 20 APKs from F-Droid, chosen beforehand, each recorded as works, partly works or fails, with the missing API. The result decides whether to offer this to users. |

## What the experiment showed

`build.py` packs ART, its core libraries and a 7 KB `.dex` into a 34.8 MiB
bundle. `run.py` boots the image, installs the bundle the way a phone does and
taps its Home tile.

All 12 checks passed: collections and lambdas, a null pointer caught (a real
fault turned into a Java exception), four threads on one lock, garbage
collection, ICU formatting, and a file written and read back. The phone's rules
also held: Java code was refused the microphone, the network, and writing to its
own code.

| | VioletOS in QEMU | Same bundle on Linux, `qemu-user` |
| --- | --- | --- |
| Load `libart.so` | 8–11 s | 0.03 s |
| Start ART | 18–22 s | 0.9 s |
| `fib(27)`, interpreted | 0.23–0.36 s | 0.17–0.18 s |
| App memory at the end | 20 MB | not measured |

**Plain computing is near the comparison run; starting is far slower.** A probe
in the guest suggests why: 0.66 ms per system call, 2.5 ms for each 4 KiB file
page touched for the first time (0.34 ms once cached), and 1.7 MB/s for reading
bundle files. One thread serves all of this for every app. QEMU emulates the
processor, so these are not handset figures, and the handset may be much
quicker. Milestone 1 measures it.

**Ahead-of-time compiling helps, but VioletOS refuses the result today.**
Compiling the core libraries with Alpine's `dex2oat` cut ART's start on Linux
from 0.94 s to 0.31 s. In VioletOS, mapping `boot.oat` returned `EACCES`,
and ART went back to interpreting. Its code shares a 64 KiB window with data,
which the W^X rule forbids. The fix belongs in `dex2oat`'s alignment, not in
the rule. The compiled files also add about 45 MB.

Workarounds in the launcher, none of which touches the OS:

- ART keeps its heap below 4 GiB and asks with an address hint, which the Open
  Runtime ignores there. The launcher asks for the fixed address instead, already
  allowed. This app loses the protection that a pointer cut to 32 bits always faults.
- VioletOS has no `/etc/passwd`; the launcher answers `getpwuid_r` itself.
- ART forks once to look for a compiler, fails, and carries on.

One thing to look into: Violet Shield's scorer logged `warn` for the app in two
early boots, both before the bundle worked. It took no action, and the
warning did not recur in the passing boots.

## The three routes

Figures marked † are estimates, not measurements.

| | A. ART as an app | B. Android in a VM | C. wasmdroid in Ladybird |
| --- | --- | --- | --- |
| Memory on a Moto G Play (2 GiB app pool) | 20 MB for this test. With a framework, one tester [reports](https://github.com/cheipstudio-cmyk/cheip-os/issues/357) 130–315 MB per app on two phones | 1.5–2 GB† for Android alone | 2.5–2.8 GB per tab by its own documentation. **Does not fit** |
| Speed | Native instructions. Interpreted now, compiled ahead later | Near native with hardware virtualization, which we lack. Otherwise emulated and far slower† | arm64 translated to WASM, then to arm64 again. Slowest† |
| Security | Best fit: sealed code, no JIT, one VioletOS sandbox and permission set per app | Strong wall around Android, but one sandbox for all its apps, and new privileged VM code in the OS | Browser sandbox, but Ladybird needs the `jit` capability to be usable, and all Android apps share one tab |
| Licences | ART and `bionic_translation`: Apache-2.0. Android Translation Layer's framework: **GPL-3.0** | Android mostly Apache-2.0, Linux GPL-2.0 | wasmdroid MIT; its `unkernel` GPL-2.0-or-later; kernel patches GPL-2.0-only |
| Size | 35 MB now, 100–200 MB† with a framework, shared or per app | 1–2 GB† | About 400 MB first download, 750–850 MB system |
| Apps that would work | Few at first: simple apps without Google services. Each missing API is separate work | Most without Google services or Play Integrity† | As B, arm64 only, limited by speed |
| Work | Medium to large, and useful in steps† | Very large: hypervisor, virtual devices, graphics† | Large in Ladybird, for a result that does not fit† |

**Why not B.** Our seL4 is built without hypervisor support. More importantly,
the Moto G Play's bootloader enters us at EL1. The level needed for hardware
virtualization is not ours, presumably because Qualcomm's hypervisor holds it.
The Moto G Pure does start at EL2, but has less memory, and its other cores
misbehave when moved from EL2 to EL1 the usual way.

**Why not C.** It solves a different problem: running Android where no arm64 Linux
interface exists. VioletOS already has one. It also needs WebGL2, JSPI, shared
WebAssembly memory and OPFS. Ladybird's
[December release](https://github.com/LadybirdBrowser/ladybird/releases/tag/2026.50.0)
has JSPI and some WebGL2; I could not confirm the other two.

**Inside A, the framework is the open choice.** Android Translation Layer (ATL)
is the quickest way to milestone 2, but brings GTK 4 and GPL-3.0. Shipping it
as a separate bundle probably keeps it apart from VioletOS's MIT code; get that
checked first. The alternative is our own small framework over VioletOS's drawing,
with fewer apps for longer. The same tester saw two F-Droid apps crash on ATL
for missing pieces, so expect gaps.

## The starting notes, checked

| Note | Finding |
| --- | --- |
| wasmdroid is all of LineageOS on Linux in WASM, about 3 GB a tab, `unkernel` GPL | Right; 2.5–2.8 GB |
| Native Linux calls mean no CPU translation | Right for arm64 and Java code. 32-bit-only native libraries would not run in this 64-bit process |
| No executable `mmap`, so no `dlopen` or JIT | **Out of date.** Since `76d031bf`, sealed bundle code can be mapped executable. A JIT exists behind the `jit` capability, which this does not use |
| Only musl's libc loads dynamically | **Out of date.** This bundle carries 29 libraries. Some lines of [runtime/open/README.md](../../runtime/open/README.md) still say otherwise |
| No copy-on-write `fork` | Right. It rules out Android's zygote, but one process per app needs none |
| Small app memory pool | True in QEMU (384 MiB). The 64-bit handset pool is 2 GiB |
| Binder is missing | Right. Not needed for one app in one process if the framework answers those calls itself. Apps talking to each other would need a replacement |

## Limits

- ART is Alpine's `art_standalone`, from the Android 10 generation. Apps built
  for newer versions may need newer core libraries.
- The packages are pinned by SHA-256, but Alpine edge deletes old versions. A real
  effort must build ART from source.
- Most stock apps were left out of the test image. `make test-local` was not
  run, since nothing the OS ships changed.

## Run it

Needs the AArch64 build tools ([README](../../README.md)), a JDK and the NDK.

    python3 spikes/android-art/build.py   # the bundle, then the stock image with musl's loader
    python3 spikes/android-art/run.py     # about 90 s; the log and screenshots go to build/android-art

`launcher/` is C because ART's entry point is a C interface, and because the
program must itself supply the `mmap` that ART's libraries link to. The
launcher also uses `boot/arm64/boot.{art,oat,vdex}` if the bundle has them. To repeat the
compiling test, make them with `dex2oat --image=… --base=0x70000000
--instruction-set=arm64 --compiler-filter=speed --host` from the same Alpine
package, naming the two core jars by their paths under `/apps/dexhello`.
