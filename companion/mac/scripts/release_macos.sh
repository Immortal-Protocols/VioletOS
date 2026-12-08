#!/usr/bin/env bash
# Repeatable Developer ID signing, notarization, DMG packaging, stapling, and verification
# for Violet Agent for macOS.
#
# Usage:
#   companion/mac/scripts/release_macos.sh \
#     --app /path/to/Violet\ Agent.app \
#     --out-dir /path/to/output-dir \
#     [--source-commit <sha>] [--version <ver>] [--clean-out] [--skip-notarize]
#
# Environment overrides (optional):
#   VIOLET_CODESIGN_IDENTITY   Developer ID SHA-1 (default: 6E1739CEBD219E54CDA4421ABE2496ADBBA3A4FF)
#   VIOLET_NOTARY_PROFILE      Optional xcrun notarytool keychain profile
#   VIOLET_ASC_KEY_PATH        App Store Connect .p8 path (default: ~/.appstoreconnect/private_keys/AuthKey_6W953KNZ4J.p8)
#   VIOLET_ASC_KEY_ID          App Store Connect Key ID (default: 6W953KNZ4J)
#   VIOLET_ASC_ISSUER_ID       App Store Connect Issuer ID (default: f2a8bd72-1d69-4ac9-81ab-2b4230869627)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MAC_DIR="$(dirname "$SCRIPT_DIR")"
REPO_DIR="$(cd "$MAC_DIR/../.." && pwd)"

EXTRA_ARGS=()
if [[ -n "${VIOLET_CODESIGN_IDENTITY:-}" ]]; then
  EXTRA_ARGS+=(--identity "$VIOLET_CODESIGN_IDENTITY")
fi
if [[ -n "${VIOLET_NOTARY_PROFILE:-}" ]]; then
  EXTRA_ARGS+=(--keychain-profile "$VIOLET_NOTARY_PROFILE")
fi
if [[ -n "${VIOLET_ASC_KEY_PATH:-}" ]]; then
  EXTRA_ARGS+=(--api-key "$VIOLET_ASC_KEY_PATH")
fi
if [[ -n "${VIOLET_ASC_KEY_ID:-}" ]]; then
  EXTRA_ARGS+=(--api-key-id "$VIOLET_ASC_KEY_ID")
fi
if [[ -n "${VIOLET_ASC_ISSUER_ID:-}" ]]; then
  EXTRA_ARGS+=(--api-issuer "$VIOLET_ASC_ISSUER_ID")
fi

exec /usr/bin/python3 "$SCRIPT_DIR/sign_and_notarize_macos.py" \
  --entitlements "$MAC_DIR/VioletAgent/VioletAgent.entitlements" \
  ${EXTRA_ARGS[@]+"${EXTRA_ARGS[@]}"} \
  "$@"
