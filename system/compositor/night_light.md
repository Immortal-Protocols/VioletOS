# Night Light

Open **Settings → Display → Night Light** or search for **warmth** from
Home. The same controls appear in Faceplate and Studio.

* **Off** is the default. It preserves the chosen times and strength.
* **Scheduled** uses the local clock and city in Settings. The plus and
  minus keys move each endpoint by 15 minutes, wrap at midnight and skip
  an equal start and end. Warmth fades in and out inside the interval over
  up to 30 minutes at each end. Short intervals meet halfway.
* **Adaptive** follows that schedule and can reduce warmth in a bright
  room. Preview, Moto G Pure and Moto G Play 2024 currently expose no
  dedicated illuminance reading to the Open Runtime. Settings explains
  that Adaptive uses the schedule on these builds. No camera is opened.
* **Warm now** applies the slider strength at any time. **Pause** restores
  normal colours. Both overrides remain in effect until you select **Auto**
  or choose a mode. The slider follows the finger and saves on release.

## Persistence and timing

Settings writes one validated value to the existing protected preferences
file via `set display.night`. For example, `adaptive,20:15,06:45,78,pause`
contains the mode, local start and end, strength from 0 to 100, and
`run`, `warm` or `pause`. Among apps, only foreground Settings with the
screen unlocked and uncovered can write the preference. Missing or
invalid settings resolve to Off.

[The controller](../../runtime/open/night_light.rs) reads the stored
setting once the data volume opens. A successful edit or a Phone Twin
restore invalidates the cache. The existing trusted UI tick supplies wall
time and elapsed monotonic time. Active schedules are sampled at most
once per second while awake, with no additional wakeup timer. Local time
is computed with the status bar's time-zone and daylight-saving rules.
The runtime sends Display only changed gains through `SCREEN_NIGHT_LIGHT`.

A future dedicated sensor driver can provide an optional lux reading
through `ambient_lux`. The controller asks only during an active adaptive
interval. [The policy](night_light.rs) smooths readings over about 20
seconds, bounds the effect of a delayed sample and ignores small changes
near equilibrium. Missing or invalid readings ease back to scheduled
warmth. With no samples, Adaptive and Scheduled are identical.

## Display path

The supervisor tries to reserve a private, non-executable 720 × 1600
canvas after the other boot allocations. This needs 4,608,000 bytes,
rounded to three 2 MiB frames on AArch64 or five 1 MiB frames on AArch32.
It advertises a complete mapping only to Display. An older supervisor or
insufficient RAM leaves normal scanout in service and Settings reports
Night Light unavailable.

At neutral output the existing direct layer, GPU blit and CPU copy paths
remain available. Display performs no conversion. At nonzero warmth the
compositor uses single-plane composition. This matters for Fogona, where
the app can otherwise go straight to VIG0 under a separate DMA0 alpha
overlay. Display waits for both planes to be free before changing gains,
restores app rows from the handed-off surface and repaints the trusted
band and overlays when switching paths.

While active, [Display](../../services/display/process.rs) draws into
the private canvas and converts dirty rows into physical scanout before
cache maintenance. A change of strength also refreshes a stationary
frame. The transform preserves red and alpha, reducing green and blue
with rounded integer gains. At full warmth white becomes `#ffd7a5`.
The values have no panel calibration. Every conversion starts from
unfiltered pixels. App buffers, consented screen captures and compositor
inputs retain their original colours. The Preview viewer sees physical
output. Returning to neutral restores the unfiltered frame, clears the
private canvas and allows direct scanout again.

The active path trades direct scanout for a CPU copy and per-row
conversion. AArch64 processes 16 pixels at a time with NEON. The ordinary
frame budget includes the conversion. Measure frame times and power on
hardware before drawing conclusions about a handset.

## Verification

The existing compositor host suites exercise both status-band layouts,
including channel rounding, schedule boundaries, adaptation, a pending
flip, partial damage, static content, trusted prompts, lock, wake,
classic apps, capture colours and returning to the direct layer. Settings
tests exercise both appearances. The trusted UI integration suite checks
the protected preference across a simulated reboot.

```sh
mkdir -p build/tests/display
rustc --edition=2021 --test -O --cfg band_over_app \
  system/compositor/tests/host.rs -o build/tests/display/host
build/tests/display/host night_light
cargo test --manifest-path apps/Cargo.toml -p settings night_light
tests/integration/run.sh night_light
```

For a still comparison, the host renderer writes the original pictures
and opt-in filtered companions in `build/tests/display/prompt-pictures/`.

```sh
rustc --edition=2021 --test -O --cfg band_over_app \
  system/compositor/tests/prompts_png.rs -o build/tests/display/prompts
VIOLET_NIGHT_LIGHT_PREVIEW='adaptive,20:00,07:00,80,run 22:00 40' \
  build/tests/display/prompts --ignored
```

Compare `studio-allow.ppm` and `studio-allow-night.ppm`. The second word
sets the local preview time. The optional third word supplies simulated
lux for three minutes of steady samples. Omitting it exercises fallback.

On a Moto G Play 2024, check **Warm now** over a static white page, a
directly scanned game, the voice overlay, a permission prompt and the
lock screen. Check the display after wake. Compare a granted capture with
the original colours. Switch to **Pause** and verify that direct scanout
returns without a stale overlay. Repeat with **Auto** on both sides of
midnight, then reboot and confirm the selected settings after unlock.
