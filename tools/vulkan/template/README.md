# Fixed Neon Run frame template

This tool captures one reviewed Vulkan 1.3 dynamic-rendering game command buffer through the offline Turnip recorder. Its renderer is supplied by `tools/vulkan/play`. It imports the existing recorder, relinks a private copy and adds an explicit readback-buffer marker. The original recorder and Mesa sources/build outputs are unchanged. GPU code is confined to `0xf1100000..0xf11fffff`; data to the first4MiB of the pool, `0xf2c00000..0xf2ffffff`.

Run from the hardware worktree:

```sh
python3 tools/vulkan/template/capture.py --renderer build/vulkan-play/play-record --pushes build/vulkan-play/pushes.json
python3 tools/vulkan/template/verify.py build/vulkan-template
```

The three recordings use zero constants, sixteen distinct float sentinels and actual game-start constants. All BOs, primary IB ranges and readback layout must match. The only allowed byte differences are a single64-byte immediate constant payload following the reviewed `CP_LOAD_STATE6` prefix `[0x70b60013,0x04384000,0,0]`. The tool checks all16 words track the supplied payload in all three captures. A code change, unrelated byte change, allocation change, offset change or unexpected packet causes failure.

The captured template has these exact locations:

| Resource | GPU address | Bytes |
| --- | --- | ---: |
| Code allocation | `0xf1100000` | 131,072 |
| Primary IB | `0xf2ca0000` | 992 |
| Push payload | `0xf2ca82a0` | 64 |
| Linear RGBA8 readback | `0xf2c58000` | 294,912 |

The readback is192×384 with768 bytes per row. Push payload offset is672 bytes /168 dwords into the `draw sub cs` BO at `0xf2ca8000`. The last data allocation ends at `0xf2cac000`. The surface allocation begins at `0xf2c0c000` and occupies311,296 bytes, including the layout padding chosen by Mesa. Do not treat the surface itself as linear readback.

`neon.fixed` contains little-endian `(absolute_address, nonzero_word)` pairs. Clear every range in `neon.json.clear_ranges` first, copy the sparse words and then update only the sixteen push words. The pinned sparse fixture is24,744 bytes with SHA-256 `ae4cd0b94a9bc3ec545ae049cc22dedef25e1de97b0b61c77b694afbd0c7fb12`. `verify.py` pins both that hash and the exact push/IB/readback locations. It reconstructs the zeroed BO image, applies each of the three pushes and compares every byte against the corresponding recording.

These checks establish deterministic template relocation on the host. They do not establish hardware rendering, frame rate, synchronization or memory isolation. The GPU service must accept a typed fixed-template operation and own these allocations. It must never accept an app-selected arbitrary IB, shader pointer or sparse fixture. New shaders, compiler settings, renderer changes or addresses require a new reviewed capture and pin. The file `neon.json` also records the renderer binary hash, payloads, buffer flags and full BO digests. Generated artifacts remain under `build/vulkan-template`.
