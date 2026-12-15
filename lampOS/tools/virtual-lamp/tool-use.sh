#!/bin/bash
# Run once INSIDE an already configured, isolated virtual lamp.
set -euo pipefail
umask 077
output=/memory/tool-use-10529.jsonl
if (( $# )); then
    if [[ $# != 1 || $1 != --history ]]; then echo 'Expected only --history' >&2; exit 2; fi
    output=/memory/tool-history-10529.jsonl
fi
shopt -s nullglob
lamps=(/lamp/h.*/.lampsim-try-*)
if (( ${#lamps[@]} != 1 )); then echo 'Need one running virtual lamp' >&2; exit 2; fi
dir=${lamps[0]}
export HOME="${dir%/*}"
export CREDENTIALS_DIRECTORY="$dir/voice/keep"
if [[ ! -r "$CREDENTIALS_DIRECTORY/second.json" || ! -r "$CREDENTIALS_DIRECTORY/provider.json" ]]; then
    echo 'No active second voice configuration. No calls.' >&2
    exit 2
fi
export LAMP_TOOLS=on LAMP_CLOCK=on LAMP_TIME_PLACES=on
export LAMP_SKILLS_DIR="$dir/skills-tools" LAMP_USE_SKILL=on
# Keep simulated capabilities away from the live action directory.
LAMP_ACTIONS_DIR="$(mktemp -d "$HOME/probe.XXXXXX")"
export LAMP_ACTIONS_DIR
/usr/local/bin/lamp-voice probe-tool-catalog > "$LAMP_ACTIONS_DIR/tools.json"
export LAMP_MEMORY_SOCKET="$HOME/mem/memory.sock"
export LAMP_SCHEDULE_TOOLS=on LAMP_SCHEDULE_SPEAK=skill LAMP_TIMER_ASKS_HOW_LONG=on
export LAMP_TASKS_DIR="$dir/tasks" LAMP_TASKS_TARGET=lamp LAMP_TASKS_AFTER_NEWS=on
exec /usr/local/bin/lamp-voice probe-tool-use "$CREDENTIALS_DIRECTORY/provider.json" \
    "$CREDENTIALS_DIRECTORY/second.json" "$output" "$@"
