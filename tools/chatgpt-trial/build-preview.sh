#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
bundle="${1:?Supply the verified Violet Sign In bundle}"
export VIOLET_AUTH_BROWSER_SHA256="$(python3 tools/chatgpt-trial/pin.py "$bundle")"
export VIOLET_CHATGPT_TRIAL=1 VIOLET_OPEN_LDSO=1
# Extra memory is private to this emulator image and is removed from source afterward.
git apply --check tools/chatgpt-trial/preview.patch
git apply tools/chatgpt-trial/preview.patch
trap 'git apply -R tools/chatgpt-trial/preview.patch' EXIT
make setup
build/sel4/venv/bin/python targets/qemu64/stack.py --out "${2:-$PWD/build/direct-preview}"
