#!/usr/bin/env bash
# Repeatable Release build of Violet Agent.app (arm64, macOS 15.0+, clean-Mac ready).
# Stages the clean Release bundle to build/release-mac/Violet Agent.app (outside iCloud).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MAC_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$MAC_DIR/../.." && pwd)"

DERIVED_DATA="${VIOLET_DERIVED_DATA:-$REPO_ROOT/build/release-mac-derived}"
OUT_DIR="${VIOLET_RELEASE_DIR:-$REPO_ROOT/build/release-mac}"
OUT_APP="$OUT_DIR/Violet Agent.app"
SPARKLE_STAGE="${VIOLET_SPARKLE_STAGE:-$REPO_ROOT/build/sparkle}"
SPARKLE_PUBLIC_ED_KEY="${VIOLET_SPARKLE_PUBLIC_ED_KEY:-V7WLxh8CtcT3P/8WCpCcBxxtrWmK/6rLcwagxslgPcg=}"

echo "Staging pinned Sparkle 2 framework and tools..."
/usr/bin/python3 "$SCRIPT_DIR/sparkle_framework.py" stage "$SPARKLE_STAGE" --fetch --tools

XCODEGEN="${XCODEGEN:-}"
if [[ -z "$XCODEGEN" ]]; then
  if command -v xcodegen >/dev/null 2>&1; then
    XCODEGEN="$(command -v xcodegen)"
  elif [[ -x "$REPO_ROOT/build/xcodegen/xcodegen/bin/xcodegen" ]]; then
    XCODEGEN="$REPO_ROOT/build/xcodegen/xcodegen/bin/xcodegen"
  fi
fi

if [[ -n "$XCODEGEN" ]]; then
  echo "Generating VioletAgent.xcodeproj with $XCODEGEN..."
  (cd "$MAC_DIR" && "$XCODEGEN" generate)
else
  echo "Using existing $MAC_DIR/VioletAgent.xcodeproj (xcodegen not found)"
fi

echo "Building VioletAgent (Release, arm64)..."
xcodebuild \
  -project "$MAC_DIR/VioletAgent.xcodeproj" \
  -scheme VioletAgent \
  -configuration Release \
  -destination "platform=macOS,arch=arm64" \
  -derivedDataPath "$DERIVED_DATA" \
  ARCHS=arm64 \
  ONLY_ACTIVE_ARCH=NO \
  -allowProvisioningUpdates \
  build

BUILT_APP="$DERIVED_DATA/Build/Products/Release/Violet Agent.app"
if [[ ! -d "$BUILT_APP" ]]; then
  echo "ERROR: Built app not found at $BUILT_APP" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
rm -rf "$OUT_APP"
ditto --norsrc --noextattr "$BUILT_APP" "$OUT_APP"
xattr -cr "$OUT_APP" 2>/dev/null || true

echo "Embedding Sparkle 2 release configuration..."
/usr/bin/python3 "$SCRIPT_DIR/sparkle_framework.py" embed \
  "$OUT_APP" \
  --cache-dir "$SPARKLE_STAGE" \
  --public-ed-key "$SPARKLE_PUBLIC_ED_KEY" \
  --sign-identity -
/usr/bin/python3 "$SCRIPT_DIR/sparkle_framework.py" verify "$OUT_APP" --skip-codesign

EMULATOR_CACHE="${VIOLET_EMULATOR_CACHE:-$REPO_ROOT/build/emulator-cache}"
EMULATOR_IMAGE_DIR="${VIOLET_EMULATOR_IMAGE_DIR:-$REPO_ROOT/build/sel4/qemu-aarch64}"
if [[ "${VIOLET_BUNDLE_EMULATOR:-1}" != "0" ]]; then
  if [[ -f "$EMULATOR_IMAGE_DIR/qemu64.json" ]]; then
    echo "Bundling self-contained VioletOS emulator from $EMULATOR_IMAGE_DIR..."
    /usr/bin/python3 "$SCRIPT_DIR/bundle_emulator.py" bundle \
      "$OUT_APP" \
      --cache-dir "$EMULATOR_CACHE" \
      --image-dir "$EMULATOR_IMAGE_DIR" \
      --fetch \
      --sign-identity -
    /usr/bin/python3 "$SCRIPT_DIR/bundle_emulator.py" verify "$OUT_APP"
  else
    echo "ERROR: Missing bundled emulator image ($EMULATOR_IMAGE_DIR/qemu64.json). Run 'make qemu-image' or set VIOLET_EMULATOR_IMAGE_DIR (or pass VIOLET_BUNDLE_EMULATOR=0 to opt out)." >&2
    exit 1
  fi
fi

echo "Staged clean Release app at: $OUT_APP"
