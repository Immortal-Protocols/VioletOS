# Profiling Atlas

Run these commands from the repository root. Normal builds have no profiling
timers or counters. The replay is opt-in and adds no QEMU boot to CI.

```sh
cargo test --manifest-path apps/Cargo.toml -p atlas
cargo test --release --manifest-path apps/Cargo.toml -p atlas atlas_replay -- --ignored --nocapture
cargo test --release --manifest-path apps/Cargo.toml -p atlas how_long_the_ground_takes -- --ignored --nocapture
```

## Following a view through Atlas

1. [Maps](src/maps.rs) checks local coverage. [Online](src/online.rs) checks
   system network consent and suppresses duplicate requests for the same view.
2. The [worker](src/online/worker.rs) keeps only the newest pending view.
   Replacing a view closes its reply channel, so a full channel cannot hold
   the decoder after a pan or focus loss.
3. The [planner](src/online/plan.rs) ranks visible and supporting tiles.
   The [source](src/online/source.rs) chooses one revision, consults the
   [disk cache](src/saved.rs) and dispatches [downloads](src/online/source/downloads.rs).
   Overlapping transfers can outlive a view. Only the current view can draw.
4. [Geometry storage](src/online/source/memory.rs) tracks the active view,
   recent tiles and the budgets for each resolution. The basemap can reach
   the [raster worker](src/tiles.rs) before street names or pins are decoded.
5. [Map layers](src/maps/layers.rs) draw the latest accepted data. Measure
   the individual passes before attributing a slow frame to tile fetching.

## Checking a pan across tile boundaries

- Once visible detail and annotations arrive, the planner looks up to 600 ms
  ahead along a drag, capped at 240 logical pixels. It selects at most three
  extra detail tiles per prediction. The source also plans overview coverage.
  Changing direction replaces the prediction. A real view always takes priority.
- The worker sends predicted geometry on a separate channel. The raster cache
  accepts it only if every visible part still has the same bounds and identity.
  This lets the existing grid paint past the edge without changing the visible
  place list, search results or selected marker.
- During a drag or coast, each poll permits one uncached annotation tile.
  Permits do not accumulate. The source caches projected places and their IDs
  with the tile. The UI carries motion across snapshots by matching these IDs.
- Compare the first trip east from Dam Square on a fresh disk with a repeat.
  Track a street as it crosses the right edge, then a cluster as it enters.
  The cluster fade starts on screen and counts at most 20 ms per frame
  toward its 160 ms duration, even after a slow tile or display update.

## Repeatable layer measurements

The replay uses the bundled Berlin data and a 720 × 1600 surface. It samples
a 3 km eastward pan, a zoom from 0.24 to 3.2 logical pixels per metre and
the flight home at 60 samples per second. A second zoom covers the denser centre. A warm-up pass precedes the timed
pass. Compare p50, p95 and maximum microseconds for each gesture and layer on
the same host, build profile and fixture. The advance phase includes grouping.
Vectors measure full vector painting, bypassing cached tile compositing.
The replay deliberately excludes network, background scheduling, display and
frame pacing. Use the second benchmark for the five styles.

## Instrumented runs

Enable Cargo feature `atlas/atlas-perf` when building Maps, or add
`--features atlas-perf` before the host test filter when testing Atlas.
The feature logs aggregate counts, elapsed microseconds and peaks at the
end of a burst of motion. Counters contain no coordinates, tile IDs or labels.
Read worker totals over several bursts because sampling can straddle a job.
Durations overlap across threads and nested stages. Do not sum them.

- Source planning and availability live in `online/plan.rs`. MEMORY_HIT
  counts retained detail, DISK includes decompression, DECODE parses the
  base geometry and WAIT_DOWNLOAD includes waiting for a worker reply.
- RASTER measures individual grid cells. ALLOCATE and REUSE count
  worker buffer requests. DEFER counts frames where a fade still holds
  cells needed by a paint request. TRIM times individual releases after
  idle, including opening frames and excess wide images. It excludes
  cache teardown.
- BACKDROP measures the wide raster, including interrupted attempts.
  INTERRUPTED counts paints stopped at a checkpoint. Dragging, coasting
  and zooming keep the last complete overview. Routine changes collapse
  into one refresh after the camera and detail grid settle. Visible gaps
  and a flight corridor can request coverage during motion. The worker
  checks between source tiles and paint passes and recycles partial images
  without sending them to the compositor.
- BASEMAP, LABELS, POINTS and LOCATION are separate passes in
  `maps/layers.rs`. DRAW includes those passes and app controls.
- INTERVAL measures consecutive motion submissions after presentation.
  PRESENT includes the display call. For a stall, compare against the
  framebuffer sequence and runtime memory activity before assigning CPU cost.

## Keeping frames responsive

- Maps sends at most one location request at a time. READ_FIX measures
  service time off the UI thread. Discarding the reader on focus loss
  also discards its reply channel. The next session starts a new reader.
- Drawing stages one grid request. The frame loop dispatches it after
  presentation. A wake without a redraw also resumes unfinished work.
  During a pan, Atlas estimates when the viewport will reach the nearest
  edge of the current grid using drag or coast velocity in pixels per
  second. It reserves one frame to swap grids.
- For offscreen cells, the painter gets a third of the remaining frame
  time, clamped to 1–5 ms. It normally returns after one or two cells.
  The minimum rises with the number of cells left and the approach speed.
  SPLIT counts partial replies. Each reply keeps the original source
  snapshot and the UI swaps in the completed grid as a unit.
- Visible gaps, scale changes, flights and edges within two frames bypass
  splitting. The raster worker can still yield between cells for a new
  foreground frame. During motion it yields after half the spare time
  in the last frame, clamped to 2–8 ms. RASTER_YIELD measures elapsed
  time across the yield itself. A single cell can exceed either budget.
- SKIP_COVERED counts frames where an opaque previous scale covers
  some or all of the new grid. Intermediate blend weights still sample
  both. Compare clipped output with the full-overdraw reference test.
- On the first disk hit, the source worker reserves up to 2 MiB plus
  the header for compressed input and 2 MiB for checked zlib output.
  Reads borrow those buffers until the next decode. They are separate
  from the pixel budget and the on-disk cache. Check a first flight after
  boot separately from repeated flights that reuse decoded geometry.

## Stress check

In the AArch64 emulator use the Dam test fix (52.37308, 4.89255), warm the
map, pan east three times by 240 logical pixels at 0.24, then double-tap
until the scale reads 20 m. Press Locate. Repeat with ten CPU workers for
seven seconds starting half a second before pressing. Record the guest
frame sequence and video, noting cache state and any skipped samples.
Measure only moving frames, excluding the stationary end of the recording.
Check edges, detail at arrival, pin transitions, and the next gesture after
idle trimming. Compare to an uninstrumented build and validate on both
phones before treating emulator measurements as handset performance.

## Pixel storage

The grid budget covers three 5 × 8 grids (120 cells, 30 MiB of pixels)
across the visible scale, previous scale, transitions, worker and spare
cells together. Nothing is preallocated. The UI admits one replacement
job at a time. If fades still own too many cells, the UI keeps drawing
and retries with the latest view when a fade advances. Returned cells
precede new paint requests on the worker queue and are reused first.
This avoids freeing a burst of pixel allocations in the shared runtime.

Opening frames, wide images, masks and decoded geometry are separate.
WIDE_ALLOCATE and WIDE_REUSE refer to the image, not its mask. The worker
waits for a quiet two-second interval, then releases at most one buffer
per 100 ms. Jobs interrupt the wait. A frame even without a job restarts
the grace period at the next check. One wide spare and the wide mask
count toward the warm reserve of about 10 MiB. The pool is discarded
with its cache.
