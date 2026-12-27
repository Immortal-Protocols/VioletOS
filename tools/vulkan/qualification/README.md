# Native GPU host evidence

Run from a trusted checkout:

```sh
python3 tools/vulkan/qualification/host.py --out build/vulkan-host-qualification-001
```

Use a new output directory on every run. Exit zero means both host page-size
configurations ran GPU tests successfully against unchanged source. The report
captures the commit, working-tree status and a digest of tracked and unignored
source files, including local changes. Editing sources during the run invalidates
the result. Output belongs under ignored `build/` or outside the source tree.
The compiler adapter enables `fogona_vulkan` for host builds so the runtime
upload route and its normally excluded transport tests actually execute. Six
critical signature, upload, retirement and cleanup tests must pass by name.
The runner uses a separate integration build directory, has a ten-minute timeout,
and never accesses a phone, changes trust keys or enables an image feature.

The existing host scenarios exercise the shipped queue and program parser,
real signature verification with discarded test fixtures, upload ownership and
snapshots, private mapping policy, retirement, close/scrub/reuse, translation
switch failures and uncertain completion. Hardware edges are mocked. Compiler
resource-budget tests and full image builds are separate checks; this runner
does not claim to run them. A passing report always says **NOT QUALIFIED** for
production.

Release prerequisites remain those in [phone-games.md](../../../docs/vulkan/phone-games.md):

* A reviewed production trust/compiler model and enforced resource budgets.
  The current development-machine signer is unsuitable for a public build service.
* Protected queue infrastructure and reliable recovery/preemption before widening
  the shader API. Host table checks cannot prove SMMU/cache enforcement or recovery
  on an engine that has stopped responding. Never induce faults on a user's phone.
* Eight live clients and teardown under memory pressure on dedicated release
  hardware; lifecycle, mixed apps, power transitions, a normal restart, long runs
  and interrupted installs with exact image and app identities recorded.
* Physical screen/touch, frame pacing, battery and thermal checks, plus older apps
  on both supported boards. This A610 experiment targets Fogona; it does not
  establish native Vulkan support on Ellis or Vulkan conformance.

Keep production shader gates closed until these requirements are independently
reviewed and met. No report from this tool changes those gates.
