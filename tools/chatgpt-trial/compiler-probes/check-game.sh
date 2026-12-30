#!/bin/sh
# Reference build for a single-translation-unit Violet game using arm64-tcc.
set -eu
if [ "$#" -ne 5 ]; then
    echo "Usage: $0 arm64-tcc tcc-include musl-sysroot game/phone.c output" >&2
    exit 2
fi
here=$(CDPATH='' cd "$(dirname "$0")" && pwd)
lib=$3/lib
exec "$1" -nostdinc -include "$here/tcc-math.h" -nostdlib -static -Wl,-e,_start \
    -I"$2" -I"$3/include" -I"$(dirname "$4")" -L"$lib" \
    "$lib/crt1.o" "$lib/crti.o" "$4" -lc "$lib/crtn.o" -o "$5"
