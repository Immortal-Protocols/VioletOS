# Two additional fixed game fixtures

`build.py` builds Prism Bounce and Moon Lander using their existing lab fragment shaders and C game state. It compiles a private renderer from the shared play renderer, generates private SPIR-V headers, and imports the template/record helpers to capture zero, sentinel and real game-start push payloads. It writes only under `build/vulkan-multi`; the original play, template and recorder files remain untouched.

```sh
python3 tools/vulkan/multi/build.py
python3 tools/vulkan/multi/verify.py
```

Both fixtures use exactly the same resource layout, buffer sizes/flags, primary command range, constant packet and readback as the reviewed Neon template. Primary IB is `0xf2ca0000`, offset0,992bytes. The only mutable region is the sixteen push words at `0xf2ca82a0` (offset672bytes/168dwords in draw sub cs BO `0xf2ca8000`). It follows the pinned immediate `CP_LOAD_STATE6` header `[0x70b60013,0x04384000,0,0]`. Linear RGBA8 readback is `0xf2c58000`,192×384,294912bytes and768bytes per row. Data allocations end at `0xf2cac000`. Code remains in the131072-byte allocation at `0xf1100000`.

| Game | Sparse bytes | Sparse SHA-256 | Real A610 vertex / fragment bytes |
| --- | ---: | --- | ---: |
| Prism Bounce | 23,880 | `8c46b0c0b2f3ccd67cffed690fb266cdc9943df9d6cc7bef7ef8b61dc3c14a66` | 128 / 5,920 |
| Moon Lander | 30,672 | `04a02ac63958a421502cdc7b899eff11f82689988fdaf3e7eb8f25117c8dcb4b` | 128 / 9,096 |

Those shader byte sizes come from the actual captured Turnip pipeline variants, using a private extension to inspect `cmd->state.shaders[stage]->variant->info.sizedwords`. Stage0 is vertex, stage4 is fragment. They are distinct from SPIR-V sizes and earlier standalone IR3 compiler experiments. The extra metadata print did not change either fixture hash.

Each game directory contains `game.fixed`, `game.json`, all three capture directories and its private renderer. Metadata records shader and C source hashes, renderer hash, SPIR-V sizes, pushes, buffers and draw commands. `verified.json` contains the nonzero word ranges and all word ranges differing from Neon for each BO. All differences across game variants must be treated as immutable parts of that game's fixture; only the64-byte constant payload is mutable at runtime.

The verifier pins both fixture hashes and sizes, confirms exact Neon layout, bounds-checks every sparse address and rejects duplicates. It reconstructs each complete zeroed BO image, applies the three distinct push payloads and compares every byte against the corresponding capture. Both fixtures passed all three reconstructions. The independent second capture produced the same hashes.

These are trusted fixed-template fixtures for a typed game selection operation. Applications must never choose command addresses, shader addresses or arbitrary command bytes. The first4MiB data reservation and code reservation must be owned by the service before use. Clear recorded buffer ranges before sparse loading. These checks are offline only, with no GPU rendering, device access or hardware replay in this task.
