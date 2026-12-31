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
