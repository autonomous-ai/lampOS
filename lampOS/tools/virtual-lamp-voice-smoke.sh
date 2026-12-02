#!/usr/bin/env bash
# The real voice's smoke on the virtual lamp, no key needed (h3, 1 Dec): starts tools/virtual-lamp-voice.sh with a DUMMY relay key and
# passes when the voice starts on its FIRST try and the ears are listening; it fails on `did not start`, on ReferenceBacklog (the first
# microphone block came too late: see mic_feed.rs) or after 90 s. The dummy key is never sent anywhere that matters: a spoken turn is not
# part of it (that needs the person's real relay key, typed at `lamp-sim keys set relay`).
#   lampOS/tools/virtual-lamp-voice-smoke.sh [extra arguments for try.js, e.g. a body flag]     BUILD=yes builds first (default: no)
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
work="$(mktemp -d)"
log="$work/run.log"
pid=""; log="$work/run.log"; : > "$log"
stop() { [ -n "$pid" ] && kill -INT "$pid" 2>/dev/null && wait "$pid" 2>/dev/null; rm -rf "$work"; }
trap stop EXIT
free_port() { node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})'; }
LAMPOS_VOICE_KEYS_FILE="$work/no-keys.toml" LAMPOS_VOICE_RELAY_KEY=dummy-smoke-not-a-key BUILD="${BUILD:-no}" \
  tools/virtual-lamp-voice.sh --no-open --port "$(free_port)" --twin-port "$(free_port)" "$@" > "$log" 2>&1 &
pid=$!
for _ in $(seq 1 900); do
  if grep -q 'did not start\|ReferenceBacklog' "$log"; then echo "smoke FAILED: $(grep -m1 'did not start\|ReferenceBacklog' "$log" | cut -c1-200)"; exit 1; fi
  if grep -q '"status":"listening_ready"' "$log" && grep -q 'real voice started' "$log"; then
    echo "smoke ok: the real voice started on try 1 and is listening_ready"; exit 0
  fi
  kill -0 "$pid" 2>/dev/null || { echo "smoke FAILED: the lamp ended: $(tail -n 3 "$log" | cut -c1-200)"; exit 1; }
  sleep 0.1
done
echo "smoke FAILED: no listening_ready in 90 s"; exit 1
