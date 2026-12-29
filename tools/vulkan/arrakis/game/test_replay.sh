#!/bin/sh
set -eu
cd "$(dirname "$0")/../../../.."
game=tools/vulkan/arrakis/game
renderer=tools/vulkan/arrakis/renderer
variant=${1:-hud}
reuse=0
detail=0
case "$variant" in
    detail) fast=1; reuse=1; detail=1 ;;
    reuse) fast=1; reuse=1 ;;
    fast) fast=1 ;;
    hud) fast=0 ;;
    *) echo "expected hud, fast, reuse or detail" >&2; exit 2 ;;
esac
out=build/vulkan-arrakis-renderer-$variant
mvk=../VioletOS-vulkan-lab/.tools/MoltenVK/MoltenVK
clang -O2 -ffast-math -fwrapv -fno-strict-aliasing -DAR_REUSE="$reuse" -DAR_DETAIL="$detail" -Iapps/lib/violet/include -I"$mvk/include" -I"$out" \
    -DAR_LIBRARY -DAR_FAST="$fast" -DAR_INDIRECT=1 -DAR_LINEAR=1 -DAR_HUD=1 \
    "$game/test_replay.c" "$renderer/main.c" -o "$out/test-replay"
MVK_CONFIG_LOG_LEVEL=1 VIOLET_VULKAN_LIBRARY="$mvk/dynamic/dylib/macOS/libMoltenVK.dylib" "$out/test-replay"
