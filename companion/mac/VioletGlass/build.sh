#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
OUT_BIN="${1:-$REPO_ROOT/build/violet-glass}"
OUT_DIR="$(dirname "$OUT_BIN")"
ENTITLEMENTS="$SCRIPT_DIR/VioletGlass.entitlements"
INFO_PLIST="$SCRIPT_DIR/Info.plist"

mkdir -p "$OUT_DIR"

START_MS=$(python3 -c 'import time; print(int(time.time()*1000))')

swiftc -O \
  -framework AppKit \
  -framework WebKit \
  -framework Foundation \
  -framework ImageIO \
  -framework UniformTypeIdentifiers \
  -framework VideoToolbox \
  -framework CoreMedia \
  -framework CoreVideo \
  -lz \
  -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist -Xlinker "$INFO_PLIST" \
  "$SCRIPT_DIR/SSRFGuard.swift" \
  "$SCRIPT_DIR/VideoEncoder.swift" \
  "$SCRIPT_DIR/VdsExtractor.swift" \
  "$SCRIPT_DIR/GlassServer.swift" \
  "$SCRIPT_DIR/main.swift" \
  -o "$OUT_BIN"

strip -S "$OUT_BIN" 2>/dev/null || true

# Ad-hoc codesign with real macOS App-Sandbox entitlements (network.client + network.server only; zero $HOME / Keychain)
codesign --force --sign - --entitlements "$ENTITLEMENTS" "$OUT_BIN"

END_MS=$(python3 -c 'import time; print(int(time.time()*1000))')
ELAPSED=$((END_MS - START_MS))

echo "Built App-Sandboxed $OUT_BIN in ${ELAPSED}ms"
