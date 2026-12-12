#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
OUT_BIN="${1:-$REPO_ROOT/build/emulator-supervisor}"
OUT_DIR="$(dirname "$OUT_BIN")"
INFO_PLIST="$SCRIPT_DIR/Info.plist"

mkdir -p "$OUT_DIR"

TMP_BIN="${OUT_BIN}.tmp.$$"
trap 'rm -f "$TMP_BIN"' EXIT

clang \
  -O2 \
  -arch arm64 \
  -mmacosx-version-min=15.0 \
  -g0 \
  -Wall -Wextra -Werror \
  -ffile-prefix-map="$REPO_ROOT=VioletOS" \
  -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist -Xlinker "$INFO_PLIST" \
  "$SCRIPT_DIR/main.c" \
  -o "$TMP_BIN"

strip -S "$TMP_BIN" 2>/dev/null || true

if [[ "${CODE_SIGNING_ALLOWED:-YES}" != "NO" ]]; then
  codesign --force --sign - "$TMP_BIN"
fi

mv -f "$TMP_BIN" "$OUT_BIN"
chmod 755 "$OUT_BIN"
