# Android apps on VioletOS: a feasibility spike

December 31, 2026. Measured in the AArch64 QEMU image, not on a handset.

## Recommendation

**Go, in stages, with route A: run Android's own runtime (ART) as an ordinary
VioletOS app.** Do not pursue a virtual machine or wasmdroid in Ladybird for the
phones we support.

ART already runs. An unmodified Android 10-era ART executes a `.dex` file inside
a sealed VioletOS bundle, with no permissions and Violet Shield on. Java written
against Android's API (`Activity`, `Button`, `Canvas`, `MotionEvent`) draws on
the screen and takes touch.

**One real APK runs, unmodified:** Expression Evaluator, a small calculator from
F-Droid. That is not "Android apps run". Its 13 calls into Android are all in the
small framework written here; of 16 other small F-Droid apps, none has more than
56 % of the calls it makes ([below](#a-real-apk)). The framework is most of the
work.

The realistic goal is selected apps that don't need Google services. It is not
"Android on VioletOS". Stop after milestone 2 if its limits are not met.

| Milestone | Done when |
| --- | --- |
| 1. Fast start, on a handset | On a Moto G Play, the bundle here passes its checks and shows its first frame in under 2 s. In QEMU it takes 8–10 s, and 3–4 s when opened again. The JIT stays off. |
| 2. One real APK with a screen. **Partly done, in QEMU** | Done: the app opens, draws, takes typing and scrolling, and comes back from Home as it was. Open: memory, the packing of permissions, `membarrier`, a handset. The aim: a simple open-source APK, unmodified, opens an Activity, draws text and a button, takes a tap, and pauses and resumes. It uses under 200 MB. Packing turns the APK into a sealed bundle and maps its Android permissions to VioletOS capabilities. |
| 3. A measured set of apps | 20 APKs from F-Droid, chosen beforehand, each recorded as works, partly works or fails, with the missing API. The result decides whether to offer this to users. |

## What the experiment showed

<img src="screenshot.png" width="240" alt="The demo activity after three taps and one stroke">

`build.py` packs ART, its core libraries, the demo and 29 KB of `.dex` into an
87 MiB bundle (41 MiB without compiled code). `run.py` boots the image, installs
the bundle the way a phone does, taps its Home tile, then taps the demo's button
three times and draws a stroke.

Everything passed: the taps and the stroke, collections and lambdas, a null
pointer caught (a real fault turned into a Java exception), four threads on one
lock, garbage collection, ICU formatting, and a file written and read back. The
phone's rules also held: Java code was refused the microphone, the network, and
writing to its own code.

### A real APK

<img src="apk.png" width="240" alt="Expression Evaluator with four sums and their answers, above the VioletOS keyboard">

Expression Evaluator 1.2 (public domain, for Android 8.1 to 16) is the file F-Droid
publishes, checked by SHA-256 and packed as it is. `violet.Launch` opens it as
Home would on Android: it reads the compiled manifest, finds the launcher
activity, and makes its views from the compiled layouts. `run.py --apk` types on
VioletOS's own keyboard, finds the app's answers in the phone's memory, drags
the list, goes Home and comes back:

    (7+5)/8 = 1.5            sqrt(2) = 1.4142135623730951
    cos(0)+1/3 = 1.3333333333333333    0.1+0.2 = 0.30000000000000004

The first frame came after 7.5–9.8 s in six runs. The APK has no permissions and
the bundle no capabilities.

**How far that is from other apps.** I took 17 F-Droid apps under 300 KB with no
permissions and no native code, so among the easiest there are, and compared the
Android methods each calls with the ones here. This counts methods; it does not
run the apps, and a method that is here may still do less than Android's.

| Covered | Apps |
| --- | --- |
| 100 % | Expression Evaluator, for which it was written |
| 41–56 % | 5 |
| 11–36 % | 11 |

Most often missing: `Intent`, `SharedPreferences`, `AlertDialog`, `Window`,
`Toast`, `Handler`, and more of `Activity`, `View` and `Resources`. Adding those by
hand would reach some of the 17. It will not keep up with ordinary apps, so
**milestone 3 should start from an existing framework** (see
[the open choice](#the-three-routes)), not from more of this one.

### Speed

All in QEMU, which emulates the processor. None of these are handset figures.

| | First version | Now | Opened again |
| --- | --- | --- | --- |
| Load `libart.so` | 8–11 s | 1.9–2.7 s | 0.7–0.8 s |
| Start ART | 18–22 s | 4.7–6.2 s | 1.8–2.7 s |
| First frame, from the start | no screen yet | 7.5–10.1 s | 3.3–4.3 s |
| `fib(27)` | 0.23–0.36 s | 0.005–0.007 s | |

An earlier version of this page blamed the cost of each system call and page. A
profile showed that most of the time went to waiting for the bundle to be read:

- **A runtime bug, on every board.** While an app waits for a page, the runtime's
  loop looks for the answer every 200 µs, counted from the *start* of its pass.
  When a pass takes longer than that it never sleeps, and since it outranks
  Storage it holds up the read it waits for. It now leaves time in proportion to
  the pass (`runtime/open/cores.rs`, `look_again`).
- **Two costs of the emulator only.** Its storage used software AES and read one
  512-byte sector a request. It now uses the processor's AES instructions and
  reads seven. The Moto G Play already did better on both.
- **Interpreting.** The libraries and the app are now compiled ahead of time.
- **Parsing fonts.** musl's allocator makes about 600 system calls for each font.
  The demo's drawing library uses one that keeps its memory, which saved about
  2 s. VioletOS's own Rust apps parse fonts with musl's allocator and may gain too.

What is left on a first start is mostly 490 reads of 64 KiB (about 5 s).

### Compiled code under the W^X rule

VioletOS lets a bundle's code be mapped only if it shares no 64 KiB window with
anything else. The rule is unchanged. `dex2oat.patch` makes ART's compiler lay its
output out that way. It also fixes a crash in ART: for a Cortex-A53 erratum the
compiler read the instruction before a method's first one.

**One protection is lost, for this app only:** the compiled libraries load at a fixed
address. ART would move them by a multiple of 4 KiB, off the windows. An
ART built from source could move them by 64 KiB steps instead.

### Workarounds in the launcher

None of these touches the OS.

- ART keeps its heap below 4 GiB and asks with an address hint, which the Open
  Runtime ignores there. The launcher asks for the fixed address instead, already
  allowed. This app loses the protection that a pointer cut to 32 bits always faults.
- VioletOS has no `/etc/passwd`; the launcher answers `getpwuid_r` itself.
- VioletOS has no `process_vm_readv`, with which ART inspects a fault in compiled
  code. The launcher answers it for the app's own memory, through a pipe.
- VioletOS has no `membarrier`. Without it, loading a library that has
  thread-local variables hung once ART's threads were running. The launcher
  loads the drawing library first. **A real app's native libraries would hang
  the same way, so milestone 2 needs `membarrier` in the OS.**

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
- The framework here covers the demo and this one APK: one activity, one finger,
  no themes, styles, pictures, menus, dialogs or animation. A list stops with the
  finger and its rows take no taps. What an app's layout asks for and it lacks is
  said in the log (`apk: not supported`); a missing method is an error when called.
- Memory was measured only before the compiled code and the screen (20 MB).
- An earlier version of this page said `dex2oat` had failed once more, unexplained,
  and not in 137 repeats. Those repeats mostly tested another step. It failed about
  one time in three, and the fault was in `dex2oat.patch`: it enlarged the heap
  image to 64 KiB steps but not the buffer behind it. Fixed; 30 of 30 runs now give
  the same bytes.
- Most stock apps were left out of the test image.
- `make test-unit`, `test-system` and `test-ci` pass, except three unit tests
  that need Swift. (The last two ran before the APK work, which is all in this
  folder.) `make test-system32` did not: its image is 880 KB too big
  for the test slot, and with three games left out it never reports ready. It
  fails the same way with `main`'s storage and runtime, so the changes to those
  are untested on the 32-bit system.

## Run it

Needs the AArch64 build tools ([README](../../README.md)), a JDK and the NDK.

    spikes/android-art/dex2oat.sh          # ART's compiler from source, about 10 minutes, once; x86-64 Linux
    python3 spikes/android-art/build.py --dex2oat build/android-art/dex2oat/art_standalone/out/host/linux-x86/bin/dex2oat
    python3 spikes/android-art/run.py     # about 90 s; the log and screenshots go to build/android-art

With `--apk` for both `build.py` and `run.py` it is Expression Evaluator instead of the
demo. `build.py --apk=FILE` packs another APK. Without `--dex2oat` the bundle is interpreted.

| | |
| --- | --- |
| `launcher/` | Starts ART. C, because ART's entry point is a C interface and the program must itself supply calls ART's libraries link to |
| `screen/` | The native half of the screen: a thin Rust layer over `apps/lib/violet` |
| `framework/` | The part of Android's API the demo and the APK use; `violet.Host`, which runs an activity; `violet.Apk` and `violet.Axml`, which read an APK's manifest, resources and layouts |
| `demo/` | The demo activity. It uses only Android's API |
| `java/` | The checks |
