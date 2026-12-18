#!/bin/bash
# lamp-sim-conformance.sh BIN_DIR: every SDK example against the virtual lamp, black
# box (tools/sim-control conformance/examples.js --sim): each example runs as a program of its
# own, paired with every grant as a person's program would be, and the lamp must
# show what it is for. Starts `pai-sim run` from BIN_DIR (pai-sim, pai-body,
# pai-control), ends it, and checks that no part of it is left running. About
# 2.5 minutes: the rows wait on the lamp's own clock (a debounce, a fade). Linux
# only (the real pai-body runs there only). Exit 0 when every row held.
#   needs: python3 with the lampos SDK (pip install -e crates/tasks/script-helper), node with
#   tools/sim-control's dependencies (npm install there).
set -u
BIN=${1:?usage: lamp-sim-conformance.sh BIN_DIR}
# Absolute: the scripts change folder, and a relative BIN_DIR would then point nowhere.
BIN=$(cd -- "$BIN" 2>/dev/null >/dev/null && pwd) || { echo "lamp-sim-conformance.sh: no such folder: $1" >&2; exit 2; }
HERE=$(cd "$(dirname "$0")/.." && pwd)
# A free port from the kernel unless PAI_SIM_CONFORMANCE_PORT (or the older LAMP_SIM_CONFORMANCE_PORT) names one, so two
# runs on one machine do not collide.
PORT=${PAI_SIM_CONFORMANCE_PORT:-${LAMP_SIM_CONFORMANCE_PORT:-$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')}}
# Short and private (socket paths hold 103 bytes; pai-body wants a private
# folder outside any world-writable one).
DIR=$HOME/.lampsim-conf-$$
fail() { echo "lamp-sim-conformance: FAIL: $*" >&2; kill_lamp; exit 1; }
kill_lamp() { [ -n "${SIM:-}" ] && kill "$SIM" 2>/dev/null; sleep 2; }
mkdir -p "$DIR/home" && chmod 700 "$DIR" || exit 2
trap 'kill_lamp; rm -rf "$DIR"' EXIT

"$BIN/pai-sim" run "$DIR/lamp" --bin-dir "$BIN" --listen 127.0.0.1:$PORT > "$DIR/run.log" 2>&1 &
SIM=$!
for _ in $(seq 1 50); do [ -S "$DIR/lamp/a.sock" ] && break; sleep 0.2; done
[ -S "$DIR/lamp/a.sock" ] || fail "the lamp did not come up ($(tail -n 2 "$DIR/run.log"))"
sleep 2

# Every grant (pai-sim's default), as the examples ask for what they need.
export LAMPOS_HOME=$DIR/home PYTHONPATH="$HERE/crates/tasks/script-helper/src:${PYTHONPATH:-}"
code_json=$("$BIN/pai-sim" code "$DIR/lamp") || fail "no pairing code"
code=$(printf '%s' "$code_json" | python3 -c 'import sys,json;print(json.load(sys.stdin)["code"])')
pin=$(printf '%s' "$code_json" | python3 -c 'import sys,json;print(json.load(sys.stdin)["pin"])')
python3 -m lampos.cli pair "$code" --pin "$pin" --host 127.0.0.1 --port $PORT > "$DIR/pair.log" 2>&1 \
  || fail "pairing: $(tail -n 2 "$DIR/pair.log")"
echo "paired: $(cat "$DIR/pair.log")"

( cd "$HERE/tools/sim-control" && timeout 600 node conformance/examples.js --sim "$DIR/lamp" --lamp-sim "$BIN/pai-sim" ) > "$DIR/examples.log" 2>&1
rc=$?
cat "$DIR/examples.log"
[ $rc -eq 0 ] || fail "examples.js exited $rc"
echo "examples: $(grep -c ' ok$' "$DIR/examples.log") ok, $(grep -c skipped "$DIR/examples.log") skipped"

# Ending the lamp leaves nothing running.
kill "$SIM"; sleep 3; SIM=
left=$(ls /proc 2>/dev/null | grep -E '^[0-9]+$' | while read -r p; do cat /proc/$p/cmdline 2>/dev/null | tr '\0' ' ' | grep -q "$DIR/lamp" && echo "$p"; done)
[ -z "$left" ] || fail "parts left running after the lamp ended: $left"
echo "lamp-sim-conformance: ok"
