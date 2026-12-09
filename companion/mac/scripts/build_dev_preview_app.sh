#!/usr/bin/env bash
# Build an isolated local Dev Preview of Violet Agent.app with the self-contained
# VioletOS emulator bundled, plus a release-style compressed DMG and ZIP for
# size measurement and clean-host verification.
#
# Isolation guarantees:
# - Distinct app name:       Violet Agent Preview.app
# - Distinct bundle ID:      com.immortal.violet.agent.preview
# - Distinct profile:        DevPreview (Application Support/Violet Agent DevPreview)
# - Clean-Mac standalone:    VioletRepoPath stripped from Info.plist
# - Leaves production Violet Agent.app and existing Dev profile untouched.
#
# Usage:
#   companion/mac/scripts/build_dev_preview_app.sh \
#     [--image-dir /path/to/build/sel4/qemu-aarch64] \
#     [--out-dir /path/to/build/preview-mac] \
#     [--sign-identity <sha1|->] [--skip-dmg]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MAC_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$MAC_DIR/../.." && pwd)"

OUT_DIR="${VIOLET_PREVIEW_DIR:-$REPO_ROOT/build/preview-mac}"
DERIVED_DATA="${VIOLET_PREVIEW_DERIVED_DATA:-$REPO_ROOT/build/preview-mac-derived}"
SPARKLE_STAGE="${VIOLET_SPARKLE_STAGE:-$REPO_ROOT/build/sparkle}"
EMULATOR_CACHE="${VIOLET_EMULATOR_CACHE:-$REPO_ROOT/build/emulator-cache}"
EMULATOR_IMAGE_DIR="${VIOLET_EMULATOR_IMAGE_DIR:-$REPO_ROOT/build/sel4/qemu-aarch64}"
SPARKLE_PUBLIC_ED_KEY="${VIOLET_SPARKLE_PUBLIC_ED_KEY:-V7WLxh8CtcT3P/8WCpCcBxxtrWmK/6rLcwagxslgPcg=}"
SIGN_IDENTITY="${VIOLET_PREVIEW_SIGN_IDENTITY:-6E1739CEBD219E54CDA4421ABE2496ADBBA3A4FF}"
PREVIEW_APP_NAME="Violet Agent Preview.app"
PREVIEW_BUNDLE_ID="com.immortal.violet.agent.preview"
PREVIEW_PROFILE="DevPreview"
SKIP_DMG=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --image-dir) EMULATOR_IMAGE_DIR="$2"; shift 2 ;;
    --out-dir) OUT_DIR="$2"; shift 2 ;;
    --sign-identity) SIGN_IDENTITY="$2"; shift 2 ;;
    --skip-dmg) SKIP_DMG=1; shift ;;
    *) echo "Unknown argument: $1" >&2; exit 2 ;;
  esac
done

if [[ ! -f "$EMULATOR_IMAGE_DIR/qemu64.json" ]]; then
  echo "ERROR: VioletOS emulator image not found at $EMULATOR_IMAGE_DIR/qemu64.json" >&2
  echo "Run 'make qemu-image' or pass --image-dir <path>" >&2
  exit 1
fi

echo "Staging pinned Sparkle 2 framework..."
/usr/bin/python3 "$SCRIPT_DIR/sparkle_framework.py" stage "$SPARKLE_STAGE" --fetch --tools

XCODEGEN="${XCODEGEN:-}"
if [[ -z "$XCODEGEN" ]]; then
  if command -v xcodegen >/dev/null 2>&1; then
    XCODEGEN="$(command -v xcodegen)"
  elif [[ -x "$REPO_ROOT/build/xcodegen/xcodegen/bin/xcodegen" ]]; then
    XCODEGEN="$REPO_ROOT/build/xcodegen/xcodegen/bin/xcodegen"
  elif [[ -x "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS/build/xcodegen/xcodegen/bin/xcodegen" ]]; then
    XCODEGEN="/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS/build/xcodegen/xcodegen/bin/xcodegen"
  fi
fi

if [[ -n "$XCODEGEN" ]]; then
  echo "Generating VioletAgent.xcodeproj with $XCODEGEN..."
  (cd "$MAC_DIR" && "$XCODEGEN" generate)
else
  echo "Using existing $MAC_DIR/VioletAgent.xcodeproj (xcodegen not found)"
fi

echo "Building VioletAgent (Release, arm64) for local Dev Preview..."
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

OUT_APP="$OUT_DIR/$PREVIEW_APP_NAME"
mkdir -p "$OUT_DIR"
rm -rf "$OUT_APP"
ditto --norsrc --noextattr "$BUILT_APP" "$OUT_APP"
xattr -cr "$OUT_APP" 2>/dev/null || true

echo "Embedding Sparkle 2..."
/usr/bin/python3 "$SCRIPT_DIR/sparkle_framework.py" embed \
  "$OUT_APP" \
  --cache-dir "$SPARKLE_STAGE" \
  --public-ed-key "$SPARKLE_PUBLIC_ED_KEY" \
  --sign-identity -
/usr/bin/python3 "$SCRIPT_DIR/sparkle_framework.py" verify "$OUT_APP" --skip-codesign

# Configure isolated DevPreview identity & clean-Mac profile (never touches Dev or Production)
PLIST="$OUT_APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $PREVIEW_BUNDLE_ID" "$PLIST"
/usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName Violet Agent Preview" "$PLIST"
/usr/libexec/PlistBuddy -c "Delete :VioletRepoPath" "$PLIST" 2>/dev/null || true
if /usr/libexec/PlistBuddy -c "Print :VioletAgentProfile" "$PLIST" >/dev/null 2>&1; then
  /usr/libexec/PlistBuddy -c "Set :VioletAgentProfile $PREVIEW_PROFILE" "$PLIST"
else
  /usr/libexec/PlistBuddy -c "Add :VioletAgentProfile string $PREVIEW_PROFILE" "$PLIST"
fi

echo "Bundling self-contained VioletOS emulator..."
/usr/bin/python3 "$SCRIPT_DIR/bundle_emulator.py" bundle \
  "$OUT_APP" \
  --cache-dir "$EMULATOR_CACHE" \
  --image-dir "$EMULATOR_IMAGE_DIR" \
  --fetch

# Strip debug symbols (-S) from main app executable so no /Users/<dev> stabs remain
MAIN_EXEC_NAME="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$PLIST")"
strip -S "$OUT_APP/Contents/MacOS/$MAIN_EXEC_NAME"
xattr -cr "$OUT_APP" 2>/dev/null || true

echo "Signing $PREVIEW_APP_NAME bottom-up (identity: $SIGN_IDENTITY)..."
/usr/bin/python3 - "$OUT_APP" "$SIGN_IDENTITY" "$MAC_DIR/VioletAgent/VioletAgent.entitlements" "$SCRIPT_DIR" <<'PY'
import sys, tempfile
from pathlib import Path

app = Path(sys.argv[1])
identity = sys.argv[2]
app_entitlements = Path(sys.argv[3])
script_dir = Path(sys.argv[4])
sys.path.insert(0, str(script_dir))

from sign_and_notarize_macos import CODEX_ENTITLEMENTS_PLIST, Runner, sign_bundle_inside_out
from bundle_emulator import sign_emulator_binaries, refresh_manifest

if identity == "-":
    # Ad-hoc signing (no hardened runtime on dylibs so Library Validation doesn't reject ad-hoc Team IDs)
    import subprocess
    from scan_macos_bundle import is_macho, BUNDLE_SUFFIXES
    sign_emulator_binaries(app, identity="-", hardened_runtime=False, timestamp=False)
    refresh_manifest(app)
    with tempfile.NamedTemporaryFile("w", suffix=".plist", delete=False) as cf:
        cf.write(CODEX_ENTITLEMENTS_PLIST)
        codex_ent = Path(cf.name)
    try:
        info_exec = app / "Contents" / "MacOS" / "Violet Agent"
        for p in sorted(app.rglob("*"), key=lambda x: (len(x.parts), str(x)), reverse=True):
            if p.is_symlink() or not p.is_file() or p == info_exec or not is_macho(p):
                continue
            if "Helpers/emulator/" in p.as_posix():
                continue
            cmd = ["codesign", "--force", "--sign", "-"]
            if p.name.startswith("codex"):
                cmd += ["--entitlements", str(codex_ent)]
            cmd.append(str(p))
            subprocess.check_call(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for b in sorted(app.rglob("*"), key=lambda x: (len(x.parts), str(x)), reverse=True):
            if not b.is_symlink() and b.is_dir() and b.name.endswith(BUNDLE_SUFFIXES):
                subprocess.check_call(["codesign", "--force", "--sign", "-", str(b)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.check_call(["codesign", "--force", "--sign", "-", "--entitlements", str(app_entitlements), str(app)])
    finally:
        codex_ent.unlink(missing_ok=True)
else:
    log_dir = app.parent / "sign-logs"
    runner = Runner(log_dir)
    with tempfile.NamedTemporaryFile("w", suffix=".plist", delete=False) as cf:
        cf.write(CODEX_ENTITLEMENTS_PLIST)
        codex_ent = Path(cf.name)
    try:
        sign_bundle_inside_out(runner, app, identity, app_entitlements, codex_ent)
    finally:
        codex_ent.unlink(missing_ok=True)
PY

echo "Verifying codesign and bundled emulator..."
codesign --verify --deep --strict --verbose=2 "$OUT_APP"
/usr/bin/python3 "$SCRIPT_DIR/bundle_emulator.py" verify "$OUT_APP"

SCAN_ARGS=(--bundle-id "$PREVIEW_BUNDLE_ID" --arch arm64 --allow-guest-image-paths --json-out "$OUT_DIR/preview-scan.json")
if [[ "$SIGN_IDENTITY" != "-" ]]; then
  SCAN_ARGS+=(--verify-signed)
fi
/usr/bin/python3 "$SCRIPT_DIR/scan_macos_bundle.py" "$OUT_APP" "${SCAN_ARGS[@]}"

VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$PLIST")"
ZIP_PATH="$OUT_DIR/Violet-Agent-Preview-${VERSION}-macos-arm64.zip"
DMG_PATH="$OUT_DIR/Violet-Agent-Preview-${VERSION}-macos-arm64.dmg"

rm -f "$ZIP_PATH" "$DMG_PATH"
echo "Creating compressed ZIP archive: $ZIP_PATH"
ditto -c -k --sequesterRsrc --keepParent "$OUT_APP" "$ZIP_PATH"

if [[ "$SKIP_DMG" -eq 0 ]]; then
  echo "Creating compressed UDZO DMG archive: $DMG_PATH"
  STAGE_DMG="$(mktemp -d /tmp/violet-preview-dmg-XXXXXX)"
  trap 'rm -rf "$STAGE_DMG"' EXIT
  ditto "$OUT_APP" "$STAGE_DMG/$PREVIEW_APP_NAME"
  ln -s /Applications "$STAGE_DMG/Applications"
  hdiutil create -volname "Violet Agent Preview" -srcfolder "$STAGE_DMG" -ov -format UDZO "$DMG_PATH" >/dev/null
  rm -rf "$STAGE_DMG"
  trap - EXIT
fi

echo ""
echo "=== Violet Agent Preview Build & Size Summary ==="
/usr/bin/python3 - "$OUT_APP" "$ZIP_PATH" "$DMG_PATH" <<'PY'
import sys
from pathlib import Path

app = Path(sys.argv[1])
zip_p = Path(sys.argv[2])
dmg_p = Path(sys.argv[3])

def dir_bytes(p: Path) -> int:
    if not p.exists():
        return 0
    if p.is_file():
        return p.stat().st_size
    return sum(f.stat().st_size for f in p.rglob("*") if f.is_file() and not f.is_symlink())

def fmt(n: int) -> str:
    return f"{n / (1024 * 1024):.2f} MiB ({n:,} bytes)"

total_app = dir_bytes(app)
qemu_bin = dir_bytes(app / "Contents/Helpers/emulator/qemu-system-aarch64")
qemu_libs = dir_bytes(app / "Contents/Helpers/emulator/lib")
emu_image = dir_bytes(app / "Contents/Resources/Emulator/image")
emu_lic = dir_bytes(app / "Contents/Resources/Emulator/LICENSES")
emu_total = qemu_bin + qemu_libs + emu_image + emu_lic

print(f"Preview .app:            {app}")
print(f"Total .app uncompressed: {fmt(total_app)}")
print(f"  Emulator total:        {fmt(emu_total)}")
print(f"    qemu-system-aarch64: {fmt(qemu_bin)}")
print(f"    emulator dylibs:     {fmt(qemu_libs)}")
print(f"    VioletOS image:      {fmt(emu_image)}")
print(f"    emulator LICENSES:   {fmt(emu_lic)}")
print(f"  Non-emulator app:      {fmt(total_app - emu_total)}")
if zip_p.is_file():
    print(f"Compressed .zip:         {fmt(zip_p.stat().st_size)}  ({zip_p.name})")
if dmg_p.is_file():
    print(f"Compressed .dmg (UDZO):  {fmt(dmg_p.stat().st_size)}  ({dmg_p.name})")
PY
