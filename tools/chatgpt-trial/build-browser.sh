#!/usr/bin/env bash
# Build a separate, net-only VioletOS browser for a local sign-in trial.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
export VIOLETOS_DIR="$(cd "$here/../.." && pwd)"
port="${1:-$VIOLETOS_DIR/build/violet-auth}"
ref=87027179b20eb77ca7313b6fac64d8f5db18805b
if [ ! -e "$port" ]; then
    git clone https://github.com/nskpaun/violet-ladybird.git "$port"
    git -C "$port" checkout --detach "$ref"
fi
cd "$port"
[ "$(git rev-parse HEAD)" = "$ref" ] || { echo "Expected violet-ladybird $ref" >&2; exit 1; }
if ! git apply --reverse --check "$here/browser.patch" 2>/dev/null; then
    git apply "$here/browser.patch"
fi
export JS_JIT=OFF
if [ "${CHROME_ONLY:-0}" != 1 ]; then
    bash scripts/run-docker.sh env CARGO_BUILD_JOBS=1 bash scripts/build-ladybird.sh
fi
[ "$(git -C upstream rev-parse HEAD)" = 21702e463c62b3d82f1994be8726c43689713f33 ]
loader="$VIOLETOS_DIR/build/open-toolchain/aarch64/musl-shared/lib/libc.so"
if [ -f "$loader" ]; then
    mkdir -p build/violet-loader/lib
    cp "$loader" build/violet-loader/lib/libc.so
fi
bash scripts/run-docker.sh env VIOLET_APP_NAME=violet-auth bash scripts/build-chrome.sh
bash scripts/run-docker.sh python3 scripts/pack-bundle.py --name violet-auth \
    --title "Violet Sign In" --manifest /violetos/tools/chatgpt-trial/browser.manifest -o out/violet-auth.vbdl
python3 "$here/pin.py" out/violet-auth.vbdl
