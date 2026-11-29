#!/usr/bin/env bash
# The Mac companion's Shield windows and tier-0 rule, compiled with
# ShieldWindows.swift alone. Seconds; part of `make test-unit` on macOS with
# swiftc, skipped elsewhere.
set -euo pipefail
cd "$(dirname "$0")/../../.."
if [[ "$(uname)" != Darwin ]] || ! command -v swiftc >/dev/null; then
  echo "companion Shield tests: skipped (needs macOS and swiftc)"
  exit 0
fi
out=build/tests/companion-shield; mkdir -p "$out"
for t in ShieldRelayEvidence ShieldTier0; do
  swiftc companion/mac/VioletAgent/Shield/ShieldWindows.swift "companion/mac/Tests/$t.swift" -o "$out/$t"
  "$out/$t"
done
echo "companion Shield tests: passed"
