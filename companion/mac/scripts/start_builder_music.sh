#!/bin/sh
set -eu
cd "${ACESTEP_HOME:-$HOME/ACE-Step-1.5}"
export ACESTEP_CONFIG_PATH=acestep-v15-xl-turbo
export ACESTEP_LM_MODEL_PATH=acestep-5Hz-lm-1.7B
export ACESTEP_INIT_LLM=true
export ACESTEP_LM_BACKEND=mlx
exec .venv/bin/acestep-api --host 127.0.0.1 --port 8001
