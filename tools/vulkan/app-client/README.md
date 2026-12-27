# Experimental locally built app shaders

```sh
sh tools/agent-workspace/build --vulkan-app /absolute/app-source --output /absolute/fresh-output
```

The source directory contains `game.c` and `scene.frag`. The game exports the same
five functions as the existing Vulkan examples. Its state occupies twelve floats;
the fullscreen fragment shader receives sixteen push floats (192, 384, time, zero,
then those twelve game floats). Local C headers are supported. GLSL must satisfy
the existing compatible fragment-shader validator and fixed framebuffer ABI.

This opt-in command snapshots source, compiles and validates its SPIR-V, captures
three real Mesa recordings using a trusted host game-state stub, signs the AOT
program through the local trusted signer, and cross-compiles a native phone app.
It does **not** execute the supplied game C on the host. Existing builder modes
and previous outputs are unchanged. Output directories must be fresh.

The phone client uses actual Vulkan initialization, pipeline creation, command
recording and `vkQueueSubmit`. The queue hook checks its recorded commands and BOs
against that app's captured template, extracting only the sixteen actual push
floats. It uploads the signed app program through `0xc010568b` once per GPU fd and
target, then submits via app pipeline 5. Device firmware must support this signed
upload ABI. No firmware game preset or new image is required for each app shader.
A successful host build alone is not evidence of hardware rendering.

The output contains an AArch64 ELF, VBDL bundle, public signed `app.vks`, fragment
SPIR-V, capture metadata and `build.json`. Signing secrets are not copied. There
is no install/deploy step. The archive is rebuilt privately for the app's exact
recording, with the existing static Mesa runtime. This is a developer-checkout
workflow, not a published Mac app capability.

For a separate negative-test build, add `--tamper-signature`. This flips the last
signed-program byte before embedding it; `build.json` explicitly marks the output
as tampered. The phone must reject its upload rather than draw. Never use this
flag for a normal app.

`python3 tools/vulkan/app-client/test_upload.py` checks upload caching, fd/target
changes, failure/retry and invalid draw rejection through a fake ioctl boundary.
It does not render or execute user game code. Hardware qualification belongs to
the parent task.


## Verified in this checkout

The actual workspace command built Prism Aurora (8.51 seconds), Moon Lacuna
(7.26 seconds), a different Prism shader (7.59 seconds), and a separate
bad-signature Prism trial (7.38 seconds). These include capture, independent
signer recapture, driver compilation and packaging; they exclude model and
installation time. Bundle paths and hashes are recorded in `test-results.json`.
Normal app IDs are stable per original source directory, independent of ECDSA
signature randomness. The tampered trial has a separate `vkbad` ID.

Ten upload-adapter checks passed. Eleven real Mesa host queue tests passed using
the signed Prism program: initialization and recording succeeded, pristine
submission propagated the unsupported upload ioctl, and ten mutated command/
push cases stopped before upload. The captured Prism uses eight BOs totaling
835,584 bytes. This is host driver qualification, not physical GPU execution.

Six CLI checks passed: missing input, invalid GLSL and output conflicts rejected;
a game file containing a non-AArch64 compile error built successfully only via
the cross toolchain; repeated builds kept their app ID; the old Sunset preset
still produced its exact original bundle. No supplied game C was host-executed.

Run `test_cli.py` for those CLI checks. To repeat the real queue tests, prepare a
private driver with `build_driver.py --capture CAPTURE --out PRIVATE_DRIVER` and
its `program.h`, then use `test_queue.py --driver PRIVATE_DRIVER --capture CAPTURE
--out FRESH_TEST_OUTPUT`. The tests use only the trusted renderer and fixed host
state, not the app's gameplay C. No existing build directory is overwritten.


The historical Sunset byte-parity check explicitly selects its original
Rust 1.91.1 toolchain for the RELRO-seal startup object. A newer selected Rust
changes that object and therefore the ELF hash even with the same C compiler and
source. This pin applies only to the historical-fixture subprocess; app shader
builds keep their normal toolchain selection. The fixture and exact comparison
remain unchanged.
