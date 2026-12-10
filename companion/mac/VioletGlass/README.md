# VioletGlass

Native macOS App-Sandboxed `WKWebView` split-renderer daemon for VioletOS Ladybird.
Compiles directly with `swiftc` in < 3 seconds with zero external dependencies and 0 MB Chromium install.

## Security Model

1. **Per-Session Ephemeral `WKWebsiteDataStore.nonPersistent()`**:
   - Never shares Mac Safari cookies or caches.
   - Never persists cookies, localStorage, or cache to disk.
   - Destroyed immediately on `POST /v1/close` or after 5 minutes of inactivity (max 6 concurrent sessions).
2. **DNS-Resolving SSRF Firewall (`SSRFGuard.swift`)**:
   - Validates URLs before navigation AND inside `WKNavigationDelegate.decidePolicyFor` (catching HTTP 30x redirects, JS redirects, and `<meta http-equiv="refresh">`).
   - Resolves hostnames via `getaddrinfo` (IPv4 + IPv6, including IPv4-mapped IPv6 and NAT64) and rejects (`403`):
     - Non-`http`/`https` schemes (`file:`, `javascript:`, `data:`, `ftp:`, etc.)
     - Non-`80`/`443` ports (unless `--allow-test-port <port>` is explicitly passed for local QA)
     - `127.0.0.0/8`, `0.0.0.0/8`, `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16`, `100.64.0.0/10` (Tailscale CGNAT), `::1`, `fc00::/7`, `fe80::/10`, `localhost`, `*.local`.
3. **Built-in `WKContentRuleList` Tracker & Subresource SSRF Blocker**:
   - Blocks `doubleclick.net`, `googlesyndication.com`, `google-analytics.com`, `googletagmanager.com`, `connect.facebook.net`, `scorecardresearch.com`, `taboola.com`, `outbrain.com`, plus literal private/CGNAT subresource requests.
4. **Bearer Auth Token**:
   - `--token <secret>` or `VIOLET_GLASS_TOKEN` enforces constant-time `Authorization: Bearer <secret>` on all `/v1/*` routes (`401` on mismatch).
   - Mandatory when binding any non-loopback address (`--bind 0.0.0.0`).
5. **App-Sandbox Entitlements (`VioletGlass.entitlements`)**:
   - `com.apple.security.app-sandbox = true`
   - `com.apple.security.network.client = true`
   - `com.apple.security.network.server = true`
   - Zero `$HOME` file access, zero Keychain, zero camera/mic.

## Build & Run

```bash
chmod +x companion/mac/VioletGlass/build.sh
companion/mac/VioletGlass/build.sh

# Local loopback (default 127.0.0.1:7842)
build/violet-glass

# LAN / Tailscale Funnel with mandatory bearer token
build/violet-glass --bind 0.0.0.0 --port 7842 --token "super-secret"
```

## HTTP/1.1 Wire Protocol (v1)

- `GET /health` -> `200 OK` `{"ok":true,"engine":"wkwebview","sandbox":"non-persistent"}`
- `POST /v1/open` -> `{"session":"s1","url":"https://...","w":360,"h":636,"dpr":2,"mode":"auto","dark":false}`
- `POST /v1/tap` -> `{"session":"s1","x":180,"y":300,"scroll_y":0}`
- `POST /v1/scroll` -> `{"session":"s1","scroll_y":800}`
- `POST /v1/input` -> `{"session":"s1","id":"in0","value":"...","submit":true}`
- `GET /v1/frame?session=s1&seq=N[&id=c0]` -> `200 OK` `image/jpeg`
- `POST /v1/close` -> `{"session":"s1"}`

JSON responses automatically compress with RFC 1952 `gzip` when `Accept-Encoding: gzip` is present.
