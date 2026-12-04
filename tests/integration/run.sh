#!/usr/bin/env bash
# Build and run the host integration tests (make test-integration; seconds).
#
#   tests/integration/run.sh [test-name-filter] [options of the test binary]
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
out="${INTEGRATION_OUT:-build/tests/integration}"
src=build/sel4/bearssl-0.6
[[ -d "$src/src" ]] || { echo "BearSSL sources are missing: run make qemu-image (or make setup) first" >&2; exit 1; }
mkdir -p "$out/bearssl"
lib="$out/libpackagecrypto.a"
if [[ ! -f "$lib" || -n "$(find system/package-manager/verify_crypto.c "$src/src" "$src/inc" -newer "$lib" -print -quit)" ]]; then
  root=$PWD
  rm -f "$out"/bearssl/*.o
  (cd "$out/bearssl" && cc -O2 -I "$root/$src/inc" -I "$root/$src/src" -c \
    "$root/$src"/src/int/i31_*.c "$root/$src"/src/int/i32_div32.c "$root/$src"/src/codec/*.c \
    "$root/$src"/src/hash/sha2small.c "$root/$src"/src/ec/ecdsa_i31_vrfy_raw.c \
    "$root/$src"/src/ec/ecdsa_i31_bits.c "$root/$src"/src/ec/ec_p256_m31.c "$root/$src"/src/ec/ec_secp*.c \
    "$root/system/package-manager/verify_crypto.c")
  rm -f "$lib"
  ar rcs "$lib" "$out"/bearssl/*.o
fi
# Wi-Fi (tests/integration/radio): the whole of BearSSL for the host, under
# the phone's 802.1X TLS client (targets/moto-g-pure/eap_tls_bearssl.c) and
# the software access point's TLS server (radio/eap_server.c). The library is
# rebuilt when any of them changed.
wifi="$out/libwifitls.a"
if [[ ! -f "$wifi" || -n "$(find targets/moto-g-pure/eap_tls_bearssl.c tests/integration/radio/eap_server.c "$src/src" "$src/inc" -newer "$wifi" -print -quit)" ]]; then
  root=$PWD
  rm -rf "$out/wifitls"; mkdir -p "$out/wifitls"
  (cd "$out/wifitls" && for f in "$root/$src"/src/*/*.c "$root/$src"/src/*.c; do
     [[ -f "$f" ]] || continue
     cc -O2 -I "$root/$src/inc" -I "$root/$src/src" -c "$f" -o "$(basename "$(dirname "$f")")-$(basename "${f%.c}").o" &
   done; wait
   cc -O2 -Wall -Wextra -I "$root/$src/inc" -c "$root/targets/moto-g-pure/eap_tls_bearssl.c" -o eap_tls_bearssl.o
   cc -O2 -Wall -Wextra -I "$root/$src/inc" -c "$root/tests/integration/radio/eap_server.c" -o eap_server.o)
  rm -f "$wifi"
  ar rcs "$wifi" "$out"/wifitls/*.o
fi
# A throwaway authority, a RADIUS server's certificate and a client's, and an
# authority nobody trusts, made afresh when older than a week (they are good
# for 30 days). The tests read them from WIFI_PKI.
pki="$out/pki"
if [[ ! -f "$pki/done" || -n "$(find "$pki/done" -mtime +7 -print)" ]]; then
  rm -rf "$pki"; mkdir -p "$pki"
  q() { openssl "$@" >/dev/null 2>&1; }
  printf '[req]\ndistinguished_name=dn\n[dn]\n[ca]\nbasicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\n' > "$pki/ca.cnf"
  for ca in ca other-ca; do
    q ecparam -name prime256v1 -genkey -noout -out "$pki/$ca.key"
    q req -x509 -sha256 -new -key "$pki/$ca.key" -subj "/CN=Violet test $ca" -days 30 -config "$pki/ca.cnf" -extensions ca -out "$pki/$ca.pem"
    q x509 -in "$pki/$ca.pem" -outform DER -out "$pki/$ca.der"
  done
  leaf() { # name ca extensions; the key is already in name.key
    q req -new -key "$pki/$1.key" -subj "/CN=$1" -out "$pki/$1.csr"
    printf '%s\n' "$3" > "$pki/$1.ext"
    q x509 -req -sha256 -in "$pki/$1.csr" -CA "$pki/$2.pem" -CAkey "$pki/$2.key" -CAcreateserial -days 30 -extfile "$pki/$1.ext" -out "$pki/$1.pem"
    q x509 -in "$pki/$1.pem" -outform DER -out "$pki/$1.der"
  }
  q genrsa -out "$pki/server.key" 2048
  q rsa -in "$pki/server.key" -outform DER -out "$pki/server.key.der"
  leaf server ca $'subjectAltName=DNS:radius.violet.test\nextendedKeyUsage=serverAuth'
  for c in client stranger; do
    q ecparam -name prime256v1 -genkey -noout -out "$pki/$c.key"
    q ec -in "$pki/$c.key" -outform DER -out "$pki/$c.key.der"
  done
  leaf client ca "extendedKeyUsage=clientAuth"
  leaf stranger other-ca "extendedKeyUsage=clientAuth"
  for f in ca.der other-ca.der server.der server.key.der client.der client.key.der stranger.der stranger.key.der; do
    [[ -s "$pki/$f" ]] || { echo "run.sh: openssl did not make $pki/$f" >&2; exit 1; }
  done
  touch "$pki/done"
fi
# The Bluetooth host's AES-128 and P-256 (services/bluetooth/crypto.c), on the same host BearSSL.
bt="$out/libbtcrypto.a"
if [[ ! -f "$bt" || -n "$(find services/bluetooth/crypto.c "$src/inc" -newer "$bt" -print -quit)" ]]; then
  cc -O2 -Wall -Wextra -I "$src/inc" -c services/bluetooth/crypto.c -o "$out/btcrypto.o"
  rm -f "$bt"
  ar rcs "$bt" "$out/btcrypto.o"
fi
# The watchdog's gate on the supervisor's heartbeat (platform/sel4/include/
# watchdog_gate.h), as Touch links it.
gate="$out/libwatchdoggate.a"
if [[ ! -f "$gate" || -n "$(find platform/sel4/include/watchdog_gate.h tests/integration/kernel/watchdog_gate.c -newer "$gate" -print -quit)" ]]; then
  cc -O2 -Wall -Wextra -I platform/sel4/include -c tests/integration/kernel/watchdog_gate.c -o "$out/watchdog_gate.o"
  rm -f "$gate"
  ar rcs "$gate" "$out/watchdog_gate.o"
fi
# Fogona's USB worker priority, as selected by the supervisor at startup.
usb="$out/libfogonausb.a"
if [[ ! -f "$usb" || -n "$(find targets/moto-g-play-2024/usb_schedule.h tests/integration/kernel/fogona_usb.c -newer "$usb" -print -quit)" ]]; then
  cc -O2 -Wall -Wextra -I targets/moto-g-play-2024 -c tests/integration/kernel/fogona_usb.c -o "$out/fogona_usb.o"
  rm -f "$usb"
  ar rcs "$usb" "$out/fogona_usb.o"
fi
rm -rf "$out/fixtures"
python3 tools/test_ota_bundle.py --fixtures "$out/fixtures" >/dev/null
# The supervisor's own update check (verify.rs `ota_verify`, the C entry
# supervisor.c calls) as the image builds it, with a rollback floor of 4:
# not a test build, so its `root` module and the build-time floor are there.
VIOLET_SYSTEM_VERSION=4 VIOLET_PACKAGE_KEYS_RS="$PWD/$out/fixtures/package_keys.rs" "$RUSTC" --edition=2021 -O \
  --crate-type=rlib --crate-name violet_verify system/package-manager/verify.rs -o "$out/libviolet_verify.rlib" \
  -L "$out" -l static=packagecrypto  # its own link to BearSSL, so a linker that minds the order (GNU ld) finds it after the rlib
build() {
  VIOLET_PACKAGE_KEYS_RS="$PWD/$out/fixtures/package_keys.rs" "$RUSTC" --edition=2021 --test -O \
    "$@" tests/integration/main.rs -L "$out" -l static=packagecrypto -l static=btcrypto -l static=wifitls -l static=watchdoggate -l static=fogonausb --extern violet_verify="$out/libviolet_verify.rlib"
}
build -o "$out/integration" &
small=$!
# The 64 KiB build also turns on the serve loop's meter (runtime/open/meter.rs), so both forms build and its report is tested.
build --cfg page64 --cfg loop_meter -o "$out/integration-page64" &
large=$!
status=0
wait "$small" || status=1
wait "$large" || status=1
[[ $status == 0 ]] || exit 1
echo "--- 4 KiB pages (as shipped) ---"
OTA_FIXTURES="$out/fixtures" WIFI_PKI="$pki" "$out/integration" "$@"
echo "--- 64 KiB pages (--cfg page64) ---"
OTA_FIXTURES="$out/fixtures" WIFI_PKI="$pki" "$out/integration-page64" "$@"
