#!/usr/bin/env bash
# The Mac companion's Shield windows and tier-0 rule, compiled with
# ShieldWindows.swift alone, its build-output path check and its Inkling lane checks. Seconds; part of
# `make test-unit` on macOS with swiftc, skipped elsewhere.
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
# Which files may be installed as a built app (the workspace's target directory, links resolved).
swiftc companion/mac/VioletAgent/BuildOutput.swift companion/mac/Tests/BuildOutputTest.swift -o "$out/BuildOutputTest"
"$out/BuildOutputTest"
# The Inkling lanes: a busy port, the lane count, and what the startup test request warns about.
swiftc companion/mac/VioletAgent/NanoServer.swift companion/mac/Tests/NanoServerTest.swift -o "$out/NanoServerTest"
"$out/NanoServerTest"
echo "companion Shield, build-output and Inkling lane tests: passed"
