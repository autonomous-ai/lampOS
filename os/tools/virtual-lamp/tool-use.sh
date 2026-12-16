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
export PAI_TOOLS=on PAI_CLOCK=on PAI_TIME_PLACES=on
export PAI_SKILLS_DIR="$dir/skills-tools" PAI_USE_SKILL=on
# Keep simulated capabilities away from the live action directory.
PAI_ACTIONS_DIR="$(mktemp -d "$HOME/probe.XXXXXX")"
export PAI_ACTIONS_DIR
/usr/local/bin/pai-voice probe-tool-catalog > "$PAI_ACTIONS_DIR/tools.json"
export PAI_MEMORY_SOCKET="$HOME/mem/memory.sock"
export PAI_SCHEDULE_TOOLS=on PAI_SCHEDULE_SPEAK=skill
export PAI_TASKS_DIR="$dir/tasks" PAI_TASKS_TARGET=lamp
exec /usr/local/bin/pai-voice probe-tool-use "$CREDENTIALS_DIRECTORY/provider.json" \
    "$CREDENTIALS_DIRECTORY/second.json" "$output" "$@"
