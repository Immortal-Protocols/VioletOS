# Maps

Atlas draws the five native sheets. It opens the owner's `/data/lastbook-map.vmap` first, then the image's `/etc/lastbook-map.vmap`. A successful local read wins by default. Where both reads miss, Maps tries its own saved tiles. Existing archives do not define reliable coverage polygons. At a partial edge you can switch the whole view to the online source.

## Browse beyond an installed map

1. Tap **Online maps**. The notice explains the network and storage costs. **Use online maps** opts this foreground session into [OpenFreeMap](https://openfreemap.org/). All connections, including tethered links, count. The provider and CDN can infer the viewed area from URLs and receive your IP address. See [privacy](https://openfreemap.org/privacy/) and [terms](https://openfreemap.org/tos/).
2. With a fix, start where you are. Without a fix the online view starts at Dam Square. **Browse Amsterdam** also works offline if you have viewed it before. To jump elsewhere enter latitude and longitude separated by a comma and press Search. Manual browsing has no location dot. Tap Locate to resume positioning.
3. Pan, double-tap to zoom and use the pen to change sheets. Place search runs over the currently loaded data, which may be incomplete. Choose a place to guide to it in Compass. A separate action shares up to 256 water and place entries with Compass. Compass uses them within 10 km when local data is absent and ignores them after seven days. It cannot read the tile cache or use the network.
4. Turning off online maps or leaving the foreground stops new requests. A transfer already underway may finish. A pan can reuse an in-flight tile that still intersects the new view. Superseded frames are discarded. **Clear saved maps and places** also removes the shared snapshot. Installed archives are preserved.

## Resource limits and freshness

The app requests visible XYZ tiles only, centre first, one request at a time. For wider views it first requests lower-resolution tiles covering that view. These add some data on a cold load and keep major features visible during sweeps as street detail arrives. It checks the provider's [TileJSON](https://tiles.openfreemap.org/planet) for the versioned HTTPS template. The date on screen comes from the dataset revision. Above z14 Atlas scales the same geometry. Memory holds a bounded set of decoded parts plus the pixel cache, the displayed scene and transient decoding and painting buffers.

The process budgets 32 MiB for response bodies, counting expanded bytes and charging the request limit for errors. This is separate from network billing, which includes protocol overhead and retries. The disk cache holds up to 48 compressed responses and 32 MiB plus a temporary replacement. Storage can fill earlier. Reuse depends on cache directives and available space. Old revisions can be used offline while valid. This is best-effort reuse of visited areas. There is no bulk download or guaranteed region pinning.

## Validation

From `apps/` run `cargo test -p atlas -p maps -p compass`. From the repository root run `tests/integration/run.sh maps_keeps` for the real manifests and storage policy. The optional ignored `dam_sample` test reads six decompressed PBF files from `ATLAS_SAMPLE` named `8414-5383.pbf` through `8415-5385.pbf`. No test contacts the provider.

On both AArch64 Moto boards compare a 30-second pan and zoom trace against the pixel-cache baseline. Include offline Berlin, cold and saved Amsterdam, a pan across tile edges, a sheet change, a dropped link, revocation, backgrounding and an offline restart. Record first useful frame, p95 frame interval, peak memory and bytes used. The targets are 33 ms p95, no 100 ms input stalls and stable memory across ten repeats.
