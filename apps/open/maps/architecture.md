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
drops the current view, cancels transfers and stops retries. A blocking
DNS lookup or connection attempt can still take time to return.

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

Atlas keeps the current view separate from the order of its downloads.
The source worker reuses decoded geometry for tiles still on screen and
requests the remaining tiles nearest the centre first. Moving the centre
within the same set of tiles does not trigger a reload.

`online/downloads.rs` runs up to four HTTPS GETs at once. Each slot
reserves up to 2 MiB against the 32 MiB session budget until the source
consumes the reply. If other reservations leave too little room for a
tile, the source waits for replies before dispatching it. Only bytes
already spent can reduce the 2 MiB limit on a request. Queued and
cancelled transfers still occupy a slot.
The source accounts for the larger of the response body and the socket
bytes observed by the transfer token, up to the reservation. The budget
limits tile data, not all network overhead or process memory.

HTTP reports an oversized body separately from a broken connection,
including when gzip expansion crosses the limit. Reconnecting cannot
make that body fit. Atlas remembers the last rejected tile for the pinned
revision and skips retries while the view needs it. A reduced allowance
shows the session limit. A tile exceeding the full 2 MiB allowance shows
as unavailable. Smaller tiles elsewhere can still use the remaining
budget. Temporary failures keep the 30-second retry.

During a drag, Maps can cancel requests that have left the screen. A tile
shared by successive views keeps its transfer. New requests wait for the
camera to settle and the usual coverage and permission checks. The UI
never waits for a socket or joins a worker.

One source worker decodes replies as they arrive. It projects each piece
into the same coordinate system as an installed map. Only a complete,
current view can replace the displayed ground. The worker restores tile
coordinate order before handing it to Atlas, so arrival order cannot
change the result. Adjacent tiles share a rounded clip edge. The existing
pixel cache, renderer and five styles draw the map.
