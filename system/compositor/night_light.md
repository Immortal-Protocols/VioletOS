# Night Light in the compositor preview

The host renderer can show how an evening display filter would affect the app,
system band and trusted prompts together. It always writes the original PPM
files. An opt-in run adds a separate `*-night.ppm` beside each one in
`build/tests/display/prompt-pictures/`.

Run from the repository root.

```sh
mkdir -p build/tests/display
rustc --edition=2021 --test -O --cfg band_over_app \
  system/compositor/tests/prompts_png.rs -o build/tests/display/prompts
VIOLET_NIGHT_LIGHT_PREVIEW='adaptive,20:00,07:00,80,run 22:00 40' \
  build/tests/display/prompts --ignored
```

Compare `studio-allow.ppm` with `studio-allow-night.ppm`. The preview time
controls the warmth. Each picture keeps its original clock and pixel data.

The first word is a single round-trippable setting. It contains the mode
(`off`, `scheduled` or `adaptive`), local start and end times, strength from
0 to 100 and either `run` or `pause`. Pause leaves the selected mode,
schedule and strength intact. The second word gives local preview time.
An optional third word supplies a simulated lux reading.

| Preview value | Expected appearance |
|---|---|
| `scheduled,20:00,07:00,80,run 20:15` | Halfway through the evening fade |
| `adaptive,20:00,07:00,80,run 22:00` | Full scheduled warmth, no sensor |
| `adaptive,20:00,07:00,80,run 22:00 300` | Less warmth in a bright room |
| `adaptive,20:00,07:00,80,pause 22:00 10` | Identical to the reference |

Fades stay inside the scheduled interval and take up to 30 minutes at
each end. Short intervals meet halfway. The host simulates three minutes
of steady input for a still picture. A continuous caller would supply
local seconds after midnight and elapsed milliseconds between samples.
The ambient filter limits a single large step after sleep and gradually
returns to the schedule if readings disappear.

## Scope and board integration

This revision exposes no dedicated ambient-light reading. Settings'
Display page documents that limitation in `apps/open/settings/src/faceplate.rs`.
The preview uses only its supplied number. It never opens a sensor or camera.

The module uses only `core`. The host test and preview harnesses include it.
Phone Settings controls, protected persistence and live panel output remain
future work. The format above is a preview setting and does not write any
device settings.

Fogona can put the app surface and system overlay on separate hardware
planes in `services/display/process.rs`. A filter on CPU-written rows alone
would miss the app plane. A board implementation needs a verified stage
after both planes combine and must preserve the original app and capture
pixels. Validate the trusted indicator, overlays, wake and direct scanout
on a handset before enabling it. The color gains here are for visual
evaluation and have no panel calibration.

## Focused tests

```sh
rustc --edition=2021 --test -O system/compositor/tests/host.rs \
  -o build/tests/display/host
build/tests/display/host night_light
```
