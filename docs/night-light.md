# Night light

In the evening the whole glass turns warm: all of it, every application, the keyboard and the control center. It takes blue away, as the
light of a lamp has less of it than daylight.

- **On and off**: the moon in the control center, or Settings, Display. It fades in 0.9 seconds and never jumps.
- **How warm**: hold the moon; it grows into a slider. The glass follows the finger. 0 is hardly warm (about 5 600 K), 50 a lamp (4 100 K), 100 candle light (2 500 K).
- **By itself**: from sunset to sunrise (computed for the place of the phone's time zone, nothing is asked over the network), or between two
  times of day. Switched by hand, it stays that way until the next change of the plan.

| What is kept | Values |
| --- | --- |
| `fp.nightLight` | `1` on, `0` off |
| `fp.nightWarm` | 0 to 100 |
| `fp.nightWhen` | empty: by hand; `sun`; `22:00-07:00` |

How warm it is and when lies in [runtime/open/night.rs](../runtime/open/night.rs), which runs on the host too; what one command
does in `night_tick` and `night_set` of [trusted_ui.rs](../runtime/open/trusted_ui.rs).

**On the Moto G Play 2024** the display chip does it: the runtime sends three gains to Display (`SCREEN_NIGHT`), and Display writes them into the
colour matrix of the pipe (`tint` in [services/display/process.rs](../services/display/process.rs)). A frame costs no more with it than without.
Display gets that one page of registers and no other ([formal-verification.md](formal-verification.md), `fg_mdss_pcc_cap`).

**Everywhere else** (the emulator, the Moto G Pure) the runtime mixes it into each frame as it is laid on the glass
([scanout.rs](../runtime/open/scanout.rs), `set_warm`).
