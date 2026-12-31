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

Only tapping the notice opens the Faceplate confirmation sheet. It
explains that OpenFreeMap sees the IP address and the area being viewed.
**Privacy details** expands the sheet locally. It shows what Maps
sends, where to disable downloads, and the address of the
[OpenFreeMap privacy policy](https://openfreemap.org/privacy/).
Reading it makes no request and records no decision. The sheet uses the
original touch timestamps so a queued tap cannot grant access or pan
the map. **Stay offline** and dismissing the sheet
both leave downloads off and bring back the notice.

**Go online** saves the choice. Maps waits until the sheet closes before
checking system network access. By default VioletOS asks for permission
if Maps has no existing grant. With automatic internet access enabled,
VioletOS can grant that permission without another prompt.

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
