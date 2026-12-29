#!/usr/bin/env bash
# Runnable final Moto G Play 2024 (fogona, XT2413-2) permission-prompt
# verification procedure for combined RC5 with explicit build & serial guards.
#
# Safety invariants:
#   - Temporary RAM trial (`fastboot boot`) ONLY; never flashes slots or erases saves.
#   - Requires explicit FASTBOOT_SERIAL, USB_LOCATION, BOOT_IMG, EXPECTED_COMMIT,
#     and EXPECTED_BOOT_SHA256 before any device command runs.
#   - Refuses production keys / VIOLET_RELEASE=1.
#   - Supports `--dry-run` to validate arguments, build provenance, and checksums
#     with zero device access.
set -euo pipefail

DRY_RUN=0
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN=1
  shift
fi

die() { echo "ERROR: $*" >&2; exit 1; }

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
FASTBOOT_SERIAL="${FASTBOOT_SERIAL:-}"
USB_LOCATION="${USB_LOCATION:-}"
BOOT_IMG="${BOOT_IMG:-}"
EXPECTED_COMMIT="${EXPECTED_COMMIT:-$(git -C "$REPO_ROOT" rev-parse HEAD)}"
EXPECTED_BOOT_SHA256="${EXPECTED_BOOT_SHA256:-}"
FOGONA_HOST="${FOGONA_HOST:-}"
FOGONA_SWIPE="${FOGONA_SWIPE:-}"
LOG_DIR="${LOG_DIR:-$REPO_ROOT/build/gplay-prompt-verify}"

# ---- 1. Production-key & release-mode guard ----
if [[ "${VIOLET_RELEASE:-0}" != "0" ]]; then
  die "VIOLET_RELEASE must be 0 for developer handset qualification"
fi
if [[ -n "${VIOLET_PROD_KEY:-}" || -n "${VIOLET_RELEASE_KEY_DIR:-}" ]]; then
  die "Production key environment variables must not be set during qualification"
fi

# ---- 2. Explicit build & provenance guards ----
ACTUAL_COMMIT="$(git -C "$REPO_ROOT" rev-parse HEAD)"
[[ "$ACTUAL_COMMIT" == "$EXPECTED_COMMIT" ]] \
  || die "Worktree HEAD ($ACTUAL_COMMIT) != EXPECTED_COMMIT ($EXPECTED_COMMIT)"

if [[ -n "$(git -C "$REPO_ROOT" status --porcelain)" ]]; then
  die "Worktree $REPO_ROOT is dirty; commit or clean before handset verification"
fi

[[ -n "$BOOT_IMG" ]] || die "BOOT_IMG must be set to the built fogona boot.img path"
[[ -f "$BOOT_IMG" ]] || die "BOOT_IMG not found: $BOOT_IMG"
[[ -n "$EXPECTED_BOOT_SHA256" ]] || die "EXPECTED_BOOT_SHA256 must be set"

ACTUAL_SHA256="$(shasum -a 256 "$BOOT_IMG" | awk '{print $1}')"
[[ "$ACTUAL_SHA256" == "$EXPECTED_BOOT_SHA256" ]] \
  || die "boot.img SHA-256 mismatch: got $ACTUAL_SHA256, expected $EXPECTED_BOOT_SHA256"

# ---- 3. Explicit serial & USB location guards ----
[[ -n "$FASTBOOT_SERIAL" ]] || die "FASTBOOT_SERIAL must be set explicitly (as listed by: fastboot devices)"
[[ -n "$USB_LOCATION" ]] || die "USB_LOCATION must be set explicitly (e.g. 0x01100000)"

echo "=== Guard checks passed ==="
echo "  Worktree commit : $ACTUAL_COMMIT"
echo "  Boot image      : $BOOT_IMG"
echo "  Boot SHA-256    : $ACTUAL_SHA256"
echo "  Target serial   : $FASTBOOT_SERIAL"
echo "  USB location    : $USB_LOCATION"

if [[ "$DRY_RUN" == "1" ]]; then
  echo "=== --dry-run complete (no device commands executed) ==="
  exit 0
fi

command -v fastboot >/dev/null 2>&1 || die "fastboot not found in PATH"
[[ -n "$FOGONA_HOST" && -x "$FOGONA_HOST" ]] || die "FOGONA_HOST executable must be set"
[[ -n "$FOGONA_SWIPE" && -x "$FOGONA_SWIPE" ]] || die "FOGONA_SWIPE executable must be set"

mkdir -p "$LOG_DIR"

# Verify exact Fastboot serial before issuing any command
FB_LIST="$(fastboot devices)"
echo "$FB_LIST" | awk '{print $1}' | grep -Fxq "$FASTBOOT_SERIAL" \
  || die "Target serial $FASTBOOT_SERIAL not present in 'fastboot devices': $FB_LIST"

# Read-only slot check (never modifies slots)
SLOT="$(fastboot -s "$FASTBOOT_SERIAL" getvar current-slot 2>&1 | awk -F': ' '/current-slot/{print $2}' | tr -d '\r')"
echo "  Active slot     : ${SLOT:-unknown} (preserved; RAM trial only)"

# ---- 4. Temporary RAM trial boot (no flashing) ----
echo "=== Booting temporary RAM trial on $FASTBOOT_SERIAL ==="
fastboot -s "$FASTBOOT_SERIAL" boot "$BOOT_IMG" | tee "$LOG_DIR/fastboot-boot.log"

echo "Waiting for VioletOS USB diagnostics at $USB_LOCATION..."
BOOT_OK=0
for _ in $(seq 1 30); do
  if "$FOGONA_HOST" --location "$USB_LOCATION" status > "$LOG_DIR/status-boot.log" 2>/dev/null; then
    if grep -q "usb_access   0x1" "$LOG_DIR/status-boot.log"; then
      BOOT_OK=1
      break
    fi
  fi
  sleep 1
done
[[ "$BOOT_OK" == "1" ]] || die "Timed out waiting for fogona-host status (usb_access 0x1)"

# Confirm booted handset serial matches FASTBOOT_SERIAL
"$FOGONA_HOST" --location "$USB_LOCATION" log > "$LOG_DIR/boot-dmesg.log"
grep -q "androidboot.serialno=$FASTBOOT_SERIAL" "$LOG_DIR/boot-dmesg.log" \
  || die "Booted handset serial did not match $FASTBOOT_SERIAL in kernel log"

echo "=== Handset verified ($FASTBOOT_SERIAL). Run permission-prompt matrix: ==="
cat <<'CHECKLIST'
1. Launch a full-screen Vulkan game (e.g. Arrakis or Sunder Metal) from Home.
   - Verify full-screen rendering with no software black disk, extra margin, or violet ring around the physical camera cutout (underlying game pixels show through cleanly).
2. Trigger a permission prompt over the running Vulkan game.
   - Verify no software black disk, extra margin, or violet ring appears around the camera cutout (the question comes out of the black of the phone's own top edge: round the camera there is that black, or the dimmed game).
   - Verify app title, capability text, and buttons are legible and immutable.
   - Tap ALLOW immediately during entrance / within 700 ms quiet interval:
     verify early tap is REJECTED and prompt stays visible.
3. Blur / app-switch (swipe up to Home):
   - Verify prompt withdraws without granting permission (EV_PROMPT_GONE).
   - Re-enter game and verify full-screen Vulkan frames and touch input resume cleanly.
4. Sleep (press power button) with a prompt active:
   - Verify prompt withdraws without granting permission.
   - Wake handset and verify game resumes cleanly with no camera cutout outline.
5. Normal tap (wait > 700 ms quiet interval, tap ALLOW or DENY):
   - Verify prompt closes cleanly with zero stale overlay pixels in the status band.
   - Verify full-screen Vulkan game resumes rendering and receives touches normally.
CHECKLIST

"$FOGONA_HOST" --location "$USB_LOCATION" status > "$LOG_DIR/status-final.log"
echo "Saved logs to $LOG_DIR"
