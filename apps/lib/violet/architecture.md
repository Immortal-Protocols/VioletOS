# HTTP request lifetime

## Cancellable GETs

The caller keeps a clone of a transfer token for each GET. When a map
view changes, the caller can cancel one tile while keeping overlapping
requests alive. The same token counts bytes read from the socket. These
include TLS overhead and differ from the decoded body length.

The HTTP client checks cancellation before choosing a connection, before
the exchange, during socket I/O and before returning the result. A
nonblocking socket under rustls lets a stalled TLS record observe the
token. A would-block response sleeps for 5 ms between checks and keeps
the existing I/O timeout. DNS and a blocking connect can still take time.

Only a completed, reusable exchange can return to the keep-alive pool.
The client first detaches the token and restores blocking mode. Dropping
an unfinished exchange closes its connection. Ordinary requests and
controlled streaming requests keep their existing entry points.
