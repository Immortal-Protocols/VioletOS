#!/bin/sh
# Builds ART's ahead-of-time compiler (dex2oat, x86-64 Linux host, ARM64 output)
# for build.py --dex2oat: the source of the ART in packages.txt, with
# dex2oat.patch so that compiled code has 64 KiB windows of its own. About ten
# minutes on four cores. On Ubuntu 24.04 it needs:
#   apt-get install g++ make default-jdk-headless python-is-python3 libbsd-dev \
#       libcap-dev libelf-dev libexpat1-dev libicu-dev liblz4-dev libunwind-dev \
#       libvixl-dev zlib1g-dev
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$here/../../build/android-art/dex2oat
# The commit Alpine built packages.txt's art_standalone from. A later one writes
# another oat version, which that libart refuses.
commit=a1edfc40e8cea3644d80e4e776d3fa7fc397a1c2
mkdir -p "$work/shim"
cd "$work"
if [ ! -d art_standalone ]; then
    git init -q art_standalone.part
    git -C art_standalone.part fetch -q --depth 1 https://gitlab.com/android_translation_layer/art_standalone.git $commit
    git -C art_standalone.part checkout -q FETCH_HEAD
    git -C art_standalone.part apply "$here/dex2oat.patch"
    mv art_standalone.part art_standalone
fi
cc -shared -fPIC -Wl,-soname,libdl_bio.so.0 -o shim/libdl_bio.so.0 "$here/launcher/libdl_bio.c"
ln -sf libdl_bio.so.0 shim/libdl_bio.so
cd art_standalone
LD_LIBRARY_PATH=$work/shim LIBRARY_PATH=$work/shim make -j"$(nproc)" ART_HOST_CODEGEN_ARCHS="arm arm64 x86 x86_64" dex2oat
cp ../shim/libdl_bio.so.0 out/host/linux-x86/lib64/
echo "$PWD/out/host/linux-x86/bin/dex2oat"
