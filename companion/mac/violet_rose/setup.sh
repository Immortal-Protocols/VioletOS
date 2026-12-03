#!/usr/bin/env bash
# Rose's Python environment for Violet Agent, from the copy in companion/mac/roseos:
#   companion/mac/violet_rose/setup.sh                 build/rose-env, Rose's voice models, her local chat model and its drafter (~20 GB)
#   companion/mac/violet_rose/setup.sh --no-local-chat without downloading the local conversation model
# Models go to the Hugging Face cache (~/.cache/huggingface), shared with RoseOS.
# Rose's conversation uses Codex (Sign in with ChatGPT: `codex login`) and Node (brew install node).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
rose="$here/../roseos/prototypes/voice-phone-demo"
env="${ROSE_ENV:-$repo/build/rose-env}"
python="${ROSE_PYTHON:-$(command -v python3.12 || echo /opt/homebrew/bin/python3.12)}"

[[ -x "$env/bin/python" ]] || "$python" -m venv "$env"
"$env/bin/pip" install -q -U pip
"$env/bin/pip" install -q -r "$rose/requirements.txt" cryptography

# This reports progress per stage and download to the app when launched from setup.
"$env/bin/python" "$here/download_models.py" "$@"
command -v node >/dev/null || echo "Install Node for Rose's Codex bridge: brew install node" >&2
echo "Rose's environment: $env (Rose $(head -1 "$here/../roseos/ROSE_VERSION" | cut -c1-8))"
