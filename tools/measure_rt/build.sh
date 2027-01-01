#!/bin/sh
# Build the runtime-overhead measurement images (docs/open-runtime-instances.md):
#   tools/measure_rt/build.sh pure     build/sel4/measure-pure  (Moto G Pure's pool and kernel memory)
#   tools/measure_rt/build.sh play     build/sel4/measure-play  (Moto G Play's)
#   tools/measure_rt/build.sh pure32   the Pure profile with 32 app slots (raising the slot limit)
# Heavy: takes the shared lock as every heavy job on this Mac does.
set -e
cd "$(dirname "$0")/../.."
profile=${1:-pure}
slots=""
case "$profile" in
  pure32) base=pure; slots=32; dts=pure32 ;;
  pure|play) base=$profile; dts=$profile ;;
  *) echo "usage: $0 pure|play|pure32" >&2; exit 2 ;;
esac
exec lockf -k -t 2700 /tmp/violet-heavy.lock env VIOLET_ARCH=aarch64 VIOLET_MEASURE_RT=1 VIOLET_MEASURE_PROFILE=$base \
  VIOLET_MEASURE_SLOTS=$slots VIOLET_MEASURE_MEMORY_DTS="$PWD/tools/measure_rt/$dts-memory.dts" \
  VIOLET_OPEN_EXTRA_APPS="$PWD/tools/measure_rt/apps" \
  python3 targets/qemu64/stack.py --out "build/sel4/measure-$profile"
