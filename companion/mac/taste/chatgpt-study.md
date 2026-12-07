# How the ChatGPT Mac app builds its chat (read with REA)

Read-only, static: `/Applications/ChatGPT.app/Contents/Resources/app.asar` (sha256 `c6488597…1f13`), opened with REA
`open_binary` + `inspect_artifact` (evidence `ev_ae4db3c3…`), its main stylesheet `webview/assets/async/4ff0598cbb79.css`
extracted with `extract_artifact` (`ev_9f038c50…`), and its webview JavaScript scanned for motion configurations.
Nothing was run. These are their measured values, to learn proportions and timing from; none of their code, words or
pictures go into Violet.

## Motion

| What | Value |
| --- | --- |
| Durations | 150 ms (basic), 200 ms (moderate), 300 ms (relaxed) |
| Enter | `cubic-bezier(.19, 1, .22, 1)` (expo out); snappy enter `cubic-bezier(.23, 1, .32, 1)` |
| Exit | `cubic-bezier(.8, 0, .4, 1)`; snappy exit `cubic-bezier(.65, 0, .4, 1)`; move `cubic-bezier(.65, 0, .35, 1)` |
| Springs (Framer Motion, by count) | mostly `bounce: 0` with a set duration (37 uses); `duration .28–.35, bounce 0–.02`; `stiffness 420 / damping 38`; `350 / 28, mass .65`; `675 / 45`; one playful `visualDuration .3, bounce .375` |
| A spring as a CSS curve | `--ease-spring-snappy: linear(0, .086, .254, .428, .579, .698, .788, .853, .9, .932, .955, .97, .98, …, 1)` |
| Waiting | a dot that pulses `scale 1 → 1.25 → 1` over 1.25 s ease-in-out; text that shimmers (a light band crossing it) over 2 s, its mask over 2.8 s |
| Arriving | `motion-fade-in`: opacity 0 → 1 |

So: critically damped springs almost everywhere, fast (≈ 300 ms), a little bounce only where something is "picked up".

## Shapes

| What | Value |
| --- | --- |
| Your message | `rounded-2xl` (16 px), padding 12 × 8, 14/20 type, fill = text colour at 5 %, right aligned with a 24 px start margin |
| Their message | no bubble: plain text across the column |
| Column | `--thread-content-max-width` 42–48 rem (672–768 px) |
| Composer | radius 28 px (22 px when one line); fill the elevated surface; shadow `0 3px 7.5px #0000000a, 0 0 20px #0000000d` with a 1 px stroke; round buttons 32–36 px, gap 4 px |
| Primary key | solid ink circle (send), the same place turns into stop |
| Form text | 14 px, tracking −0.15 px |

## Model picker, voice and dark (second pass)

From `webview/assets/async/564125.bd853473f6.js` (the model menu) and `117056.68b05a942b.js` (voice and settings), both
extracted with REA `extract_artifact` (`ev_e7d2a857…`, `ev_3d022551…`), and the stylesheet above.

| What | Value |
| --- | --- |
| Model picker | titled "Select model"; each model a name with one plain line under it ("Frontier intelligence for your most demanding tasks", "Fast, affordable model for simpler tasks"); groups "Recommended set of models" and "Older models"; a speed choice (Standard / Fast, "Consumes usage faster"); "Reset to default"; springs 420/38 and 220/26 |
| Voice level | the microphone through an analyser: `fftSize 2048`, `minDecibels −100`, `maxDecibels −80`, `smoothingTimeConstant .8`, sampled every 32 ms; the reply's own audio smoothed at `.86` for the scale of the visual |
| Voice controls | Mute microphone, Mute speakers, End Voice, Always show live transcription, Choose a voice, a model for voice chat; dictation says "Transcribing…" |
| Dark | grays as `light-dark()` pairs: `#fff / #0d0d0d`, `#f9f9f9 / #131313`, `#ededed / #181818`, `#cdcdcd / #212121`, `#afafaf / #303030`; borders black 5 % in light, white 6 % in dark |
