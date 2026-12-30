# How Maps builds a view

## Choosing a map

Maps projects the camera into metres around the current origin. A small
pan inside the loaded radius needs no archive read. Beyond it, Maps tries
the owner's Lastbook archive, then the bundled archive. The first scene
with shapes wins. This is a coverage heuristic. An archive can contain
shapes on one side of the screen and leave the other side blank.

Only a miss can start online work. Maps asks VioletOS for network access
separately from location access. The system can grant internet access
automatically. With automatic access disabled, a pending decision delays
all provider requests. Denial leaves the local archives usable. Sentinel
applies this rule to built-in apps that declare both capabilities. Compass
declares no network capability.

## From OpenFreeMap to Atlas

The loading message explains that OpenFreeMap receives the IP address and
can infer the viewed area. The client asks for the planet metadata and
accepts only a revision under the expected HTTPS host and path. Tile URLs
contain zoom, column and row. No search string or raw GPS fix goes into
the request.

A worker fetches and decodes the visible vector tiles. The decoder bounds
the response size and geometry work, then projects each piece into the
same coordinate system as an installed map. Adjacent tiles share a rounded
clip edge so buffered roads and polygons do not paint twice. The output is
Atlas ground. The existing pixel cache, renderer and five styles draw it.

The foreground view owns the reply. A newer view can reuse overlapping
geometry, but an obsolete reply cannot replace the map. Leaving Maps
retires the view. A request already in progress may finish.
