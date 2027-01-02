# How Maps builds a view

## Choosing a map

Maps reads a wider area than the screen needs so nearby pans can reuse
geometry. When a pan or zoom settles, Maps checks the bounds of local
features against the visible map, even inside that cached area. It leaves
a 24-point margin for the controls, scale and credits. The normal search
tray height stays fixed for this check so opening search never changes
the map source.

Maps tries the owner's Lastbook archive first, then the bundled archive.
It reads each at most once per loaded area and reuses the result on a
return pan. Feature bounds are a coverage estimate. A feature on one
side can still leave the other side blank.

## Before the first request

When the camera settles outside installed coverage and the user has
not opted in, **This area needs online maps** fades in just above the
search tray. The tray and notice use the same Faceplate motion. A drag
can start on the notice and pan back to the installed map. The notice
fades out without saving a choice or requesting network access.

Only a tap on the notice asks VioletOS for internet access. Maps waits
for a first-use choice before contacting OpenFreeMap.

- If VioletOS opens its permission dialog, the Maps manifest explains
  that OpenFreeMap receives the IP address and the area being viewed.
  Display takes focus. When focus returns, Maps checks the answer and
  saves the online choice only after **Allow**. It restores the zoom
  and pan relative to the next location fix. The pending request and
  relative view live only in memory.
- If access is already allowed, including through **Allow internet
  automatically**, Maps shows its own sheet with the same disclosure.
  **Privacy details** expands it locally. **Go online** saves the
  choice. Dismissal or **Stay offline** brings back the notice.
- If VioletOS denies access, Maps stays offline and shows **Network
  access is off**. It cannot grant itself access.

The manifest has one reason for both location and internet access, so
it also explains why Maps uses location. A location grant alone never
enables online maps. A restart during the permission dialog leaves the
OpenFreeMap choice unset. The next tap checks access again.

To stop downloads, turn off **Go online** in **Settings → Apps → Maps**.
An explicit denial overrides automatic internet access. Leaving Maps
drops the current view and stops retries. A request already in progress
may finish, but the worker cannot start another download for that view.

Changing system permission preserves the OpenFreeMap choice. If access
is restored, Maps checks permission again on the next coverage miss.
Installed maps still take priority and need no network access.

Maps stores only the choice in its private file `/data/maps.openfreemap`.
Missing or invalid data keeps Maps offline. If saving fails, Maps stays
offline and displays a warning.

VioletOS checks network access separately from location. A pending
decision delays all provider requests. Denial leaves installed maps usable.
Sentinel applies this rule to built-in apps that declare both capabilities.
Compass declares no network capability.

## Reusing the raster cache across online views

Once the first online view has opened, each new result repaints a sharp
frame with the current geometry. Atlas reuses the worker, grid buffers
and opening image and mask. Every reused image is painted from opaque
land up. The overview is cleared as soon as the ground changes.

Only one grid job runs at a time. If a view arrives during a paint,
the cache keeps the newest request and sends the obsolete reply back
to the worker for recycling. A partial margin never enters the new
grid. Changing the style or source, leaving Maps or losing the location
fix still drops the cache.

The worker holds at most two grids of cells. One screen-sized image
and its mask can also be reused across updates. After two seconds of
inactivity the worker trims spare buffers one at a time. The UI and
worker exchange ownership under a short lock. Both painting and
freeing memory happen outside it.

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
