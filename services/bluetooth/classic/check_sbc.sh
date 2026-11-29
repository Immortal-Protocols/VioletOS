#!/usr/bin/env bash
# The SBC encoder (sbc.rs) against an independent decoder: ffmpeg's. Encodes
# a 1 kHz tone (left) and 440 Hz (right) at 44.1 kHz, 8 subbands, 16 blocks,
# bitpool 53, as stereo and as joint stereo, has ffmpeg decode each, and
# prints the signal-to-noise ratio after the best delay and gain. Not part of
# any make target (it needs ffmpeg); run it after changing sbc.rs.
set -euo pipefail
cd "$(dirname "$0")/../../.."
RUSTC="${HOST_RUSTC:-$(command -v rustc || echo build/spike1/rustup/toolchains/1.91.1-aarch64-apple-darwin/bin/rustc)}"
out=build/tests/sbc
mkdir -p "$out"
"$RUSTC" --edition=2021 -O services/bluetooth/classic/tests/check_sbc.rs -o "$out/check_sbc"
for mode in stereo joint; do
  rm -f "$out/tone-$mode.sbc.raw"
  "$out/check_sbc" "$out/tone-$mode.sbc" ${mode/stereo/} >/dev/null
  ffmpeg -hide_banner -loglevel error -y -f sbc -i "$out/tone-$mode.sbc" -f s16le -ar 44100 -ac 2 "$out/tone-$mode.sbc.raw"
  echo "--- $mode"
  "$out/check_sbc" "$out/tone-$mode.sbc" ${mode/stereo/}
done
