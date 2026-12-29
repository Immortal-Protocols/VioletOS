# Maps

Atlas draws the five native sheets. It opens the owner's `/data/lastbook-map.vmap` first, then the image's `/etc/lastbook-map.vmap`. A local read with shapes wins. Where both reads miss, Maps tries online and saved tiles. Existing archives do not define reliable coverage polygons, so partial edges may be incomplete.

## Browse beyond an installed map

VioletOS asks for network access separately from location when a built-in app declares both. Maps checks the system answer before contacting [OpenFreeMap](https://openfreemap.org/). Allowing access loads missing areas automatically. Denying it leaves installed maps and valid cached tiles available. Change the answer in Settings under Privacy.

The provider and CDN can infer the viewed area from tile URLs and receive your IP address. All connections, including tethered links, count. See [privacy](https://openfreemap.org/privacy/) and [terms](https://openfreemap.org/tos/).

With a fix, start where you are. To browse manually enter latitude and longitude separated by a comma and press Search (for example 52.37308, 4.89255). Tap Locate to resume positioning. Pan, double-tap to zoom and use the pen to change sheets. Place search runs over currently loaded data. Choose one place to guide to it in Compass. Compass cannot read the tile cache or use the network.

Leaving the foreground stops new requests. A transfer already underway may finish. A pan can reuse an in-flight tile that still intersects the new view. Superseded frames are discarded.

## Resource limits and freshness

The app requests visible XYZ tiles only, centre first, with up to four concurrent downloads. For wider views it first requests lower-resolution tiles covering that view. These add some data on a cold load and keep major features visible during sweeps as street detail arrives. It checks the provider's [TileJSON](https://tiles.openfreemap.org/planet) for the versioned HTTPS template. Above z14 Atlas scales the same geometry. The visible view has an 8 MiB decoded tile budget. Recently visible tiles can use the rest of a shared 16 MiB budget for decoded geometry and encoded annotations. The app remembers the last 64 size estimates to skip tiles that would exceed the active budget. A change of data revision, source zoom or projection origin clears this history.

Pixel storage, in-flight work and the displayed scene use additional memory. The painter reuses up to 16 retired 256 × 256 pixel buffers (4 MiB) and frees the excess off the UI thread during grid updates.

The process budgets 32 MiB for response bodies, reserving each tile’s maximum size before dispatch and accounting for received bytes on completion. This is separate from network billing, which includes protocol overhead and retries. The disk cache holds up to 48 compressed responses and 32 MiB plus a temporary replacement. Storage can fill earlier. Reuse depends on cache directives and available space. Old revisions can be used offline while valid. This is best-effort reuse of visited areas. There is no bulk download or guaranteed region pinning.

## Validation

From `apps/` run `cargo test -p atlas -p maps -p compass`. From the repository root run `tests/integration/run.sh maps_keeps` for the real manifests and storage policy. The optional ignored `dam_sample` test reads six decompressed PBF files from `ATLAS_SAMPLE` named `8414-5383.pbf` through `8415-5385.pbf`. No test contacts the provider.

On both AArch64 Moto boards compare a 30-second pan and zoom trace against the pixel-cache baseline. Include offline Berlin, cold and saved Amsterdam, a pan across tile edges, a sheet change, a dropped link, revocation, backgrounding and an offline restart. Record first useful frame, p95 frame interval, peak memory and bytes used. The targets are 33 ms p95, no 100 ms input stalls and stable memory across ten repeats.
