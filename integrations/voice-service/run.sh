#!/usr/bin/env bash
# Start the service on a server: reads RELAY_KEY from ~/.config/voice-bench/env (never printed), logs to run.log.
set -euo pipefail
cd "$(dirname "$0")"
CONFIG="${1:-configs/demo.json}"
PY="${PY:-python3}"
mkdir -p results
set -a; . "$HOME/.config/voice-bench/env"; set +a
# Server-local settings (VOICE_LLM_URL, VOICE_MEM_COLLECTION) live in local.env, never committed.
if [ -f local.env ]; then set -a; . ./local.env; set +a; fi
test -n "${VOICE_LLM_URL:-}" || { echo "VOICE_LLM_URL is not set (e.g. http://<llm-host>:9090/v1)" >&2; exit 1; }
export MEM0_TELEMETRY=False
test -n "${RELAY_KEY:-}" || { echo "RELAY_KEY missing in ~/.config/voice-bench/env" >&2; exit 1; }
echo $$ > "${RUN_PID:-run.pid}"
exec "$PY" -m voice_service.server --config "$CONFIG"
