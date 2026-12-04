#!/usr/bin/env bash
# Violet voice server Python environment (VAD, ASR, Smart-Turn, Phonon TTS):
#   companion/mac/voice/setup.sh     creates build/voice-env and downloads voice models
# Models go to the Hugging Face cache (~/.cache/huggingface).
# Optional ChatGPT mode uses Codex CLI (`codex login`) and Node (`brew install node`).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
env="${VOICE_ENV:-$repo/build/voice-env}"
python="${VOICE_PYTHON:-$(command -v python3.12 || echo /opt/homebrew/bin/python3.12)}"

[[ -x "$env/bin/python" ]] || "$python" -m venv "$env"
"$env/bin/pip" install -q -U pip
"$env/bin/pip" install -q -r "$here/requirements.txt"

"$env/bin/python" "$here/violet_voice/download_models.py"
command -v node >/dev/null || echo "Install Node if using Codex CLI mode: brew install node" >&2
echo "Violet voice environment ready: $env"
