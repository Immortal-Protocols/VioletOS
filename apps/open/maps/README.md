# Maps

Atlas draws all five native map styles. Maps looks for shapes in the owner's
`/data/lastbook-map.vmap` first and the bundled `/etc/lastbook-map.vmap` second.
If neither provides shapes, it looks for saved or online vector tiles. A local
archive can have incomplete edges because it lacks a reliable coverage polygon.

## Beyond an installed map

Maps starts at the current fix. To browse manually, enter latitude and longitude
separated by a comma and press Search (for example 52.37308, 4.89255). Tap
Locate to resume positioning. Pan, double-tap to zoom and use the pen to
change styles. Search uses loaded places. Choosing a destination can hand it
to Compass. Compass cannot read the tile cache or use the network.

VioletOS asks separately for network access when a built-in app declares both
location and network capabilities. Maps checks the system answer before
contacting [OpenFreeMap](https://openfreemap.org/). Allowing access loads
missing areas automatically. Denying it leaves installed maps and valid saved
tiles available. Change the answer in Settings under Privacy.

The provider and CDN receive the IP address and can infer the viewed area
from tile requests. These can include nearby detail tiles ahead of a swipe
and overview tiles around the screen and along long camera moves. See the provider's [privacy notice](https://openfreemap.org/privacy/)
and [terms](https://openfreemap.org/tos/).

## Loading and limits

Maps reads the versioned HTTPS template from [TileJSON](https://tiles.openfreemap.org/planet).
It selects visible XYZ tiles up to zoom 14 and scales the same geometry above
that zoom. A broad view can load overview tiles first. At street scale, detail
takes priority over warming adjacent coarse coverage. Once the current
view is complete, a swipe can load up to three more detail tiles and their
overview coverage per prediction. They share the same download limits.
The app can reuse an in-flight tile after a pan. It cancels obsolete transfers and rejects stale
frames. Leaving the foreground stops new requests. A request already in
progress may finish.

- Up to four downloads can run at once. The source reserves each tile's
  maximum body size against a 32 MiB session budget before dispatch. This
  is separate from network billing, which includes protocol overhead and retries.
- The private disk cache holds up to 48 compressed responses and 32 MiB,
  plus a temporary replacement. Storage can fill earlier. Offline reuse
  depends on expiry, cache directives and available space. Old revisions
  can be used while valid. There is no bulk download or region pinning.
- Visible detail has an 8 MiB limit within a 12 MiB detail cache. Coarse
  geometry has a separate 4 MiB limit. Decoded street names and places,
  displayed snapshots, in-flight work and pixel buffers use additional memory.
- A single raster worker reuses up to 120 grid cells (30 MiB of pixels
  across all scales and transitions). After motion it gradually reduces
  spare storage toward 10 MiB. See [Atlas profiling](../../lib/atlas/PERFORMANCE.md)
  for buffer accounting and the repeatable 3 km flight.

## Validation

From `apps/` run `cargo test -p atlas -p maps -p compass`. From the repository
root run `tests/integration/run.sh maps_keeps` for the real manifests and
storage policy. The optional ignored `dam_sample` test reads six decompressed
PBF files from `ATLAS_SAMPLE` named `8414-5383.pbf` through `8415-5385.pbf`.
No test needs to contact the provider.

On both AArch64 Moto boards compare a 30-second pan and zoom trace against
the pixel-cache baseline. Include offline Berlin, cold and saved Amsterdam,
a pan across tile edges, a style change, a dropped link, revocation,
backgrounding and an offline restart. Record first useful frame, p95 frame
interval, peak memory and bytes used. The targets are 33 ms p95, no 100 ms
input stalls and stable memory across ten repeats.
