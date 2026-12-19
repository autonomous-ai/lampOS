#!/bin/bash
# The MuJoCo virtual lamp, with a short demo video (sim only): mujoco_body.py (the lamp in a room), then
# `pai-sim run DIR --mujoco DIR/world.sock` with the real pai-body and pai-control, then demo.mjs, which pairs as a
# program would and plays the recorded nod and greeting and one look at the person stand-in.
#   run.sh OUT.mp4 [LOOK_YAW LOOK_PITCH]          (defaults 20 30: the stand-in's place, clamped by the body's reach)
# Env: BIN (pai-sim, pai-body, pai-control, pai-skills; default os/target/debug), VENV (a python venv with
# ../requirements-build.txt, as the lamp is built if missing; default tools/mujoco/.venv), PAI_DIR (the lamp folder; an older LAMP_DIR is still read: short, private, under a private parent;
# default ~/.lampsim-mujoco/run), PORT (7795), SCREEN_CAMERA (a camera device, e.g. /dev/video0: the screen in front of the
# desk shows it live; PRIVATE: keep such a video out of the repo and off GitHub). The lamp model is built first if missing.
set -u
OUT=$1; YAW=${2:-20}; PITCH=${3:-30}
HERE=$(cd "$(dirname "$0")" && pwd); TOOLS=$(cd "$HERE/.." && pwd); LAMPOS=$(cd "$TOOLS/../.." && pwd)
BIN=${BIN:-$LAMPOS/target/debug}; VENV=${VENV:-$TOOLS/.venv}; PY=$VENV/bin/python
DIR=${PAI_DIR:-${LAMP_DIR:-$HOME/.lampsim-mujoco/run}}; PORT=${PORT:-7795}; LOGS=$(dirname "$DIR")
for b in pai-sim pai-body pai-control pai-skills; do [ -x "$BIN/$b" ] || { echo "run.sh: no $BIN/$b (cargo build them, or set BIN)"; exit 2; }; done
[ -x "$PY" ] || { echo "run.sh: no python at $PY: python3 -m venv $VENV && $VENV/bin/pip install -r $TOOLS/requirements-build.txt"; exit 2; }
if [ ! -f "$TOOLS/lamp/build/lamp.xml" ]; then (cd "$TOOLS/lamp" && "$PY" build_assets.py) || exit 3; fi
mkdir -m 700 -p "$LOGS"; rm -rf "$DIR"; mkdir -m 700 -p "$DIR"
MUJOCO_GL=${MUJOCO_GL:-egl} "$PY" "$HERE/mujoco_body.py" --dir "$DIR" --video "$OUT" --seconds "${SECONDS_LONG:-36}" \
  --record-from "${RECORD_FROM:-13}" --stand-in --walk "${WALK:-15,21}" ${SCREEN_CAMERA:+--screen-camera "$SCREEN_CAMERA"} \
  > "$LOGS/mujoco-body.log" 2>&1 &
BODY=$!; SIM=
trap 'kill $BODY $SIM 2>/dev/null' EXIT
for i in $(seq 1 60); do grep -q "listening" "$LOGS/mujoco-body.log" && break; sleep 0.5; done
"$BIN/pai-sim" run "$DIR" --bin-dir "$BIN" --listen 127.0.0.1:$PORT --mujoco "$DIR/world.sock" --camera=always \
  > "$LOGS/pai-sim.log" 2>&1 &
SIM=$!
for i in $(seq 1 60); do grep -q "up on" "$LOGS/pai-sim.log" && [ -S "$DIR/a.sock" ] && break; sleep 0.5; done  # pai-control answers for a code a moment after "up on"
DEMO_LOOK_AT_S=${LOOK_AT:-23} node "$HERE/demo.mjs" "$LAMPOS/tools/sim-control" "$DIR" "$BIN" "$PORT" "$YAW" "$PITCH"
wait $BODY
echo "video: $OUT (logs in $LOGS)"
