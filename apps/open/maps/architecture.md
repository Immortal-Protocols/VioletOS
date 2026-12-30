# How Maps builds a view

## Choosing a map

Maps projects the camera into metres around the current origin. A small
pan inside the loaded radius needs no archive read. Beyond it, Maps tries
the owner's Lastbook archive, then the bundled archive. The first scene
with shapes wins. This is a coverage heuristic. An archive can contain
shapes on one side of the screen and leave the other side blank.

## Before the first request

On the first coverage miss, Maps explains that OpenFreeMap sees the IP
address and the area being viewed. **Stay offline** keeps downloads off.
**Online maps…** reopens the same choice. Only **Go online** lets Maps
check network permission and start a worker, even when VioletOS grants
internet access automatically and Maps already has a location fix.

Maps stores only the choice in its private file `/data/maps.openfreemap`.
Missing or invalid data prompts again. If saving fails, Maps stays offline
and displays a warning. **Go offline** remains available over installed
maps too. It stops retries and further requests. A GET already in progress
may finish, but its result cannot update the screen. The current map stays
visible until the view is replaced or Maps leaves the foreground.

VioletOS checks network access separately from location. A pending
decision delays all provider requests. Denial leaves installed maps usable.
Sentinel applies this rule to built-in apps that declare both capabilities.
Compass declares no network capability.

## From OpenFreeMap to Atlas

The client reads the planet metadata and accepts only a revision under
the expected HTTPS host and path. Tile URLs contain zoom, column and row.
No search string or raw GPS fix goes into the request.

A worker fetches and decodes the visible vector tiles. The decoder bounds
the response size and geometry work, then projects each piece into the
same coordinate system as an installed map. Adjacent tiles share a rounded
clip edge so buffered roads and polygons do not paint twice. The output is
Atlas ground. The existing pixel cache, renderer and five styles draw it.

The foreground view owns the reply. A newer view can reuse overlapping
geometry, but an obsolete reply cannot replace the map. Leaving Maps
retires the view.
