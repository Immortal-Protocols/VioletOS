#!/usr/bin/env bash
# Build and run the host integration tests (make test-integration; seconds).
#
#   tests/integration/run.sh [test-name-filter] [options of the test binary]
#
# INTEGRATION_CFG adds --cfg flags to both builds. The mesh draws of a Vulkan
# image (scenarios/gpu_joined.rs, gpu_parked.rs) are in the 64 KiB build, and
# in the 4 KiB one, which ships, only with
#   INTEGRATION_CFG="fogona_vulkan" (or as the W4 image, "fogona_vulkan
#   fogona_gpu_governor fogona_gpu_rate_diag gpu_async_meter")
#
# One rustc invocation builds tests/integration/main.rs, which pulls the
# shipped sources in by path. It is built twice, in parallel: with the 4 KiB
# pages runtime/open/sys.rs ships, and with `--cfg page64` for the 64 KiB
# configuration procmgr.rs still supports (as runtime/open/tests/paging_host.rs
# does). Both run. The OTA scenarios verify real P-256 signatures:
# BearSSL's verifier is compiled for the host (as
# system/package-manager/test_ota.sh does) whenever any of its sources
# changed, and the signed manifests are made afresh on every run by
# tools/test_ota_bundle.py --fixtures (a tenth of a second), so they can
# never be older than the code that reads them. Everything goes under
# build/tests/integration (INTEGRATION_OUT to change it).
set -euo pipefail
cd "$(dirname "$0")/../.."
RUSTC="${HOST_RUSTC:-rustc}"
PYTHON="${PYTHON:-python3}"
out="${INTEGRATION_OUT:-build/tests/integration}"
pki="$out/pki"

HOST_RUSTC="$RUSTC" "$PYTHON" tools/run_unit_tests.py --integration-prep "$out"
[[ -d "$out/fixtures" ]] || { echo "run.sh: fixtures missing in $out/fixtures" >&2; exit 1; }
case "$out" in
  /*) abs_out="$out" ;;
  *) abs_out="$PWD/$out" ;;
esac
# The supervisor's own update check (verify.rs `ota_verify`, the C entry
# supervisor.c calls) as the image builds it, with a rollback floor of 4:
# not a test build, so its `root` module and the build-time floor are there.
VIOLET_SYSTEM_VERSION=4 VIOLET_PACKAGE_KEYS_RS="$abs_out/fixtures/package_keys.rs" \
  HOST_RUSTC="$RUSTC" "$PYTHON" tools/run_unit_tests.py --cas-rustc "$out/libviolet_verify.rlib" -- \
  --edition=2021 -O --crate-type=rlib --crate-name violet_verify system/package-manager/verify.rs \
  -L "$out" -l static=packagecrypto  # its own link to BearSSL, so a linker that minds the order (GNU ld) finds it after the rlib
# The whole Open Runtime as the image builds it, as a library (glue/runtime.rs):
# not a test build, in its AArch64 form on every host. An x86 host is told it
# is that form too, so its `cfg(target_arch = "aarch64")` arms are the ones
# built (rustc allows the flag as a lint; nothing of the standard library is
# rebuilt by it). The font is the empty one the type-check uses.
printf 'const ALPHABET:&[u8]=b"";\nconst GLYPHS:&[[u8;5]]=&[];\n' > "$out/glyphs.rs.new"
cmp -s "$out/glyphs.rs.new" "$out/glyphs.rs" 2>/dev/null || mv "$out/glyphs.rs.new" "$out/glyphs.rs"
form=()
case "$("$RUSTC" -vV | sed -n 's/^host: //p')" in
  aarch64-*) ;;
  *) form=(--cfg 'target_arch="aarch64"' -A explicit_builtin_cfgs_in_flags) ;;
esac
VIOLET_GLYPHS_RS="$abs_out/glyphs.rs" \
  HOST_RUSTC="$RUSTC" "$PYTHON" tools/run_unit_tests.py --cas-rustc "$out/libopen_runtime.rlib" -- \
  --edition=2021 -O --crate-type=rlib --crate-name open_runtime --cfg runtime_host ${form[@]+"${form[@]}"} \
  tests/integration/glue/runtime.rs
cfgs=()
for c in ${INTEGRATION_CFG:-}; do cfgs+=(--cfg "$c"); done
build() {
  local dest="$1"
  shift
  VIOLET_PACKAGE_KEYS_RS="$abs_out/fixtures/package_keys.rs" \
    HOST_RUSTC="$RUSTC" "$PYTHON" tools/run_unit_tests.py --cas-rustc "$dest" -- \
    --edition=2021 --test -O ${cfgs[@]+"${cfgs[@]}"} "$@" tests/integration/main.rs -L "$out" \
    -l static=packagecrypto -l static=btcrypto -l static=wifitls -l static=watchdoggate \
    -l static=fogonausb --extern violet_verify="$out/libviolet_verify.rlib" \
    --extern open_runtime="$out/libopen_runtime.rlib"
}
build "$out/integration" &
small=$!
# The 64 KiB build also turns on the serve loop's meter (runtime/open/meter.rs), so both forms build and its report is tested.
# It is also a Vulkan image's (scenarios/gpu_joined.rs, gpu_parked.rs), so those run on every `make test-unit`.
build "$out/integration-page64" --cfg page64 --cfg loop_meter --cfg fogona_vulkan --cfg fogona_gpu_governor \
  --cfg fogona_gpu_rate_diag --cfg gpu_async_meter &
large=$!
status=0
wait "$small" || status=1
wait "$large" || status=1
[[ $status == 0 ]] || exit 1

OTA_FIXTURES="$out/fixtures" WIFI_PKI="$pki" "$out/integration" "$@" >"$out/run-4k.log" 2>&1 &
run4=$!
OTA_FIXTURES="$out/fixtures" WIFI_PKI="$pki" "$out/integration-page64" "$@" >"$out/run-64k.log" 2>&1 &
run64=$!
s4=0; s64=0
wait "$run4" || s4=$?
wait "$run64" || s64=$?
echo "--- 4 KiB pages (as shipped) ---"
cat "$out/run-4k.log"
echo "--- 64 KiB pages (--cfg page64) ---"
cat "$out/run-64k.log"
[[ $s4 == 0 && $s64 == 0 ]] || exit 1
