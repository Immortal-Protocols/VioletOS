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
progress_path="${VIOLET_MODEL_PROGRESS_PATH:-}"
child_pid=""

emit_progress() {
  [[ -n "$progress_path" ]] || return 0
  local phase="$1" title="$2" detail="$3" step="$4" error_msg="${5:-}" error_code="${6:-}"
  /usr/bin/python3 - "$progress_path" "$phase" "$title" "$detail" "$step" "$error_msg" "$error_code" <<'PY' 2>/dev/null || true
import json, sys, time
from pathlib import Path
path = Path(sys.argv[1])
payload = {
    "phase": sys.argv[2],
    "title": sys.argv[3],
    "detail": sys.argv[4],
    "step": int(sys.argv[5]),
    "stages": 3,
    "timestamp": time.time(),
}
if sys.argv[6]:
    payload["error"] = sys.argv[6]
if sys.argv[7]:
    payload["errorCode"] = sys.argv[7]
path.parent.mkdir(parents=True, exist_ok=True)
tmp = path.with_suffix(path.suffix + ".tmp")
tmp.write_text(json.dumps(payload), encoding="utf-8")
tmp.replace(path)
PY
}

on_cancel() {
  if [[ -n "$child_pid" ]] && kill -0 "$child_pid" 2>/dev/null; then
    kill -TERM "$child_pid" 2>/dev/null || true
    wait "$child_pid" 2>/dev/null || true
  fi
  emit_progress "cancelled" "Voice model setup cancelled" "Download stopped. Retry to resume from cached files." 1 "" "cancelled"
  exit 130
}

trap on_cancel TERM INT

run_step() {
  "$@" &
  child_pid=$!
  wait "$child_pid"
  local rc=$?
  child_pid=""
  return "$rc"
}

if [[ ! -x "$python" ]]; then
  emit_progress "failed" "Python 3.12 required" "Python 3.12 was not found. Install Python 3.12 and retry." 1 "Python 3.12 was not found. Install Python 3.12 and retry." "missing_tool"
  echo "Python 3.12 not found at $python" >&2
  exit 1
fi

if [[ ! -x "$env/bin/python" ]]; then
  emit_progress "preparing" "Preparing voice environment" "Creating isolated Python environment…" 1
  run_step "$python" -m venv "$env"
fi

emit_progress "installing" "Installing voice runtime" "Updating Python packaging tools…" 1
run_step "$env/bin/pip" install -q -U pip

emit_progress "installing" "Installing voice runtime" "Installing MLX speech packages…" 1
run_step "$env/bin/pip" install -q -r "$here/requirements.txt"

run_step "$env/bin/python" "$here/violet_voice/download_models.py"
command -v node >/dev/null || echo "Install Node if using Codex CLI mode: brew install node" >&2
echo "Violet voice environment ready: $env"
