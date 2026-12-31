# Atlas drawing

## Coverage of overlapping discs

Map markers and clusters use one coverage value per pixel for the union
of their discs. Blending each disc separately would darken overlaps.
The drawing primitive owns that calculation. The map layer supplies
centres, a shared radius, colour and opacity.

For each pixel, discard centres outside the disc's bounding box including
the antialiased edge. A squared distance safely inside the radius gives
full coverage immediately. Only candidates near the boundary need the
Euclidean distance. The nearest edge determines the fractional coverage,
and the canvas blends once.

Keep the reference test independent of these shortcuts. It evaluates
every centre with the full distance formula, including subpixel circles,
fractional centres and intersecting edges.

## Panning and the tile worker

Maps gives Atlas the camera velocity in screen pixels per second and
the time spent on the current frame, including presentation. Drawing
stages at most one replacement grid. The frame loop dispatches it after
presentation and can resume it on a wake even if nothing was redrawn.

The pacing policy in `tiles/pacing.rs` limits work outside the viewport.
It estimates when a pan will reach the nearest edge of the current grid
and reserves one frame for the swap. Each slice rechecks speed and time
left. A visible gap, a change of scale or an imminent edge takes priority.
A slice ends between cells, so its time budget is a target.

The UI keeps drawing the complete front grid until the worker returns
all missing cells. If the worker exits, Maps falls back to drawing the
ground directly. Neither path changes how Maps requests online data.

The worker owns the spare canvases in `tiles/pool.rs`. Returns go through
the same queue as paint requests, ahead of the next job. A cache needs
at most two grids of 40 cells each (20 MiB of grid pixels at 720 × 1600).
The opening image and the overview are separate. After two seconds of
inactivity the worker releases the opening image and trims spare cells
one at a time to at most one grid. Every reused cell is fully repainted.
