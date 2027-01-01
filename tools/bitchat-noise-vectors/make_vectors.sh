#!/bin/sh
# The golden vectors in apps/open/bitchat/src/noise.rs (tests), made by bitchat
# iOS's own Noise code: NoiseProtocol.swift at a pinned commit, compiled on a
# Mac with stubs for its logger and keychain (Stubs.swift) and a harness
# (main.swift) that runs both sides of a handshake over fixed keys. Prints the
# messages; the Rust tests must reproduce them byte for byte. Not part of any
# make target (it fetches the upstream source).
set -eu
COMMIT=${BITCHAT_COMMIT:-0de3a3616d5d9623ebeb146b30144dc6b58c3bbe}  # December 30, 2026
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git -C "$work" init -q src
git -C "$work/src" remote add origin https://github.com/permissionlesstech/bitchat.git
git -C "$work/src" fetch -q --depth 1 origin "$COMMIT"
git -C "$work/src" checkout -q FETCH_HEAD
echo "bitchat iOS $(git -C "$work/src" log -1 --format='%h %cd')" >&2
sed -e '/^import BitLogger/d' -e '/^import BitFoundation/d' "$work/src/bitchat/Noise/NoiseProtocol.swift" > "$work/NoiseProtocol.swift"
swiftc -O -o "$work/harness" "$here/Stubs.swift" "$work/NoiseProtocol.swift" "$here/main.swift"
"$work/harness"
