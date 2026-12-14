#!/bin/bash
# The PM's smoke run of the lamp-mind adapter in one folder: start, ask, restart, ask again.
# Nothing here touches the lamp's voice or the product's setting: the adapter listens on its
# own port and reads a made-up setting file in this run's folder.
#
#   run-smoke.sh ADAPTER_DIR PORT CLAUDE_BIN "ADAPTER_FLAGS" "SMOKE_FLAGS"
#   CLAUDE_CONFIG_DIR is passed through as set by the caller.
set -u
DIR=$(cd "$1" && pwd) || exit 2
PORT=$2
CLAUDE_BIN=$3
ADAPTER_FLAGS=${4:-}
SMOKE_FLAGS=${5:-}
HERE=$(cd "$(dirname "$0")" && pwd)
PY=${PYTHON:-python3.11}
WORK="$DIR/smoke-work"
mkdir -p "$WORK" && chmod 700 "$WORK"
printf '{"version":1,"engine":"claude"}\n' > "$WORK/engine.json"
FUNCS="$DIR/functions.json"
[ -f "$FUNCS" ] || { echo "no functions.json in $DIR"; exit 2; }

start_adapter() {
  # shellcheck disable=SC2086
  ( cd "$DIR" && exec "$PY" -B -I adapter.py --port "$PORT" --engine-file "$WORK/engine.json" \
      --claude-bin "$CLAUDE_BIN" --codex-bin none $ADAPTER_FLAGS ) > "$WORK/adapter.out" 2>&1 &
  APID=$!
  echo "adapter started, pid $APID"
}
stop_adapter() {
  kill -TERM "$APID" 2>/dev/null
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    kill -0 "$APID" 2>/dev/null || break
    sleep 0.5
  done
  kill -0 "$APID" 2>/dev/null && { echo "adapter did not stop by itself: killing"; kill -KILL "$APID"; }
  wait "$APID" 2>/dev/null
  echo "adapter stopped"
}
CPID=
trap 'kill -TERM ${CPID:-0} ${APID:-0} 2>/dev/null' EXIT
# A killed or hung-up run still stops its adapter and its client: the signal becomes an exit, so the
# line above runs. The client runs in the background and is waited for, because bash acts on a signal
# at once only while it waits.
trap 'exit 143' TERM INT HUP

echo "== first start: $(date '+%H:%M:%S')"
start_adapter
# shellcheck disable=SC2086
"$PY" -I -B "$HERE/lamp_smoke.py" "$PORT" "$FUNCS" "$WORK/state.json" first $SMOKE_FLAGS &
CPID=$!; wait "$CPID"
R1=$?; CPID=
stop_adapter
echo "== restart: $(date '+%H:%M:%S')"
start_adapter
"$PY" -I -B "$HERE/lamp_smoke.py" "$PORT" "$FUNCS" "$WORK/state.json" after-restart &
CPID=$!; wait "$CPID"
R2=$?; CPID=
stop_adapter
trap - EXIT
echo "== the adapter's own log, numbers only"
"$PY" -I -B - "$DIR/adapter.log" <<'PY'
import json, sys, statistics
rows = [json.loads(l) for l in open(sys.argv[1]) if l.strip()]
chats = [r for r in rows if r.get("chat")]
ok = [r for r in chats if r.get("status") == 200]
print("lines", len(rows), "| chat", len(chats), "| 200:", len(ok), "| 503 reasons:",
      sorted({str(r.get("reason")) for r in chats if r.get("status") == 503}) or "-",
      "| other reasons:", sorted({str(r.get("reason")) for r in rows if r.get("reason") and not r.get("chat")}) or "-")
def col(name):
    v = [r[name] for r in ok if isinstance(r.get(name), (int, float))]
    return f"{name} n={len(v)}" + (f" median {statistics.median(v):.1f} max {max(v):.1f}" if v else "")
for name in ("first_ms", "world_ms", "world_age_ms", "notes"):
    print("  ", col(name))
for name in ("world_failed", "world_skipped", "web", "agents", "unheard", "compacting", "calls"):
    print("  ", name, "sum", sum(r.get(name) or 0 for r in chats))
PY
echo "== result: first $R1, after restart $R2"
[ "$R1" = 0 ] && [ "$R2" = 0 ]
