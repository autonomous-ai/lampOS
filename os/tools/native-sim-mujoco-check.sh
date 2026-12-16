#!/usr/bin/env bash
# One line, as a developer runs it: `native-sim.sh BUNDLE --mujoco`. First with no GL library asked for (physics, no pictures), the lamp
# must follow the world; then, with OSMesa, the head camera must draw.
#   native-sim-mujoco-check.sh BUNDLE.tar.gz            (the world's lamp-sim-mujoco.tar.gz beside it)
set -euo pipefail
bundle=$1
tools=$(cd "$(dirname "$0")" && pwd)
export LAMP_SIM_SPEAKER=silent
log=$(mktemp)
sim=
trap '[ -z "$sim" ] || kill "$sim" 2>/dev/null; rm -f "$log"' EXIT
run() { # run MUJOCO_GL: starts it and waits for "up"
  MUJOCO_GL=$1 bash "$tools/native-sim.sh" "$bundle" --verbose --mujoco --kit=8797 --listen 127.0.0.1:7797 > "$log" 2>&1 &
  sim=$!
  for _ in $(seq 1 1800); do grep -q 'lamp-sim: up on' "$log" && return 0; kill -0 "$sim" 2>/dev/null || break; sleep 0.1; done
  cat "$log"; echo "the lamp did not come up" >&2; return 1
}
stop() { kill "$sim"; wait "$sim" 2>/dev/null || true; sim=; }
expect() { for _ in $(seq 1 100); do grep -q "$1" "$log" && return 0; sleep 0.1; done; cat "$log"; echo "not said: $1" >&2; return 1; }
run disable
expect 'no head camera here'
expect 'the servos follow the MuJoCo world'
stop
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libosmesa6 > /dev/null
rm -f "$HOME/.lampsim/native/sight.jpg"
run osmesa
expect 'the servos follow the MuJoCo world'
# As a developer's program sees it, with no --camera: it listens to camera/jpeg, and the head draws for as long as it does (into lamp-sim's
# own sight.jpg, which its stand-in eyes say on camera/image, where the bridge reads it).
PYTHONPATH="$tools/../../dev/python/src:$tools/../../dev/python/vendor" python3 - <<'PY' || { cat "$log"; echo "no head camera picture through the kit" >&2; exit 1; }
import threading
from lamp import Lamp
with Lamp("ws://127.0.0.1:8797") as lamp:
    got = threading.Event()
    lamp.subscribe("camera/jpeg", lambda _: got.set())
    assert got.wait(30), "no camera/jpeg in 30 s"
PY
[ -s "$HOME/.lampsim/native/sight.jpg" ] || { cat "$log"; echo "the head camera drew nothing" >&2; exit 1; }
stop
echo "native-sim-mujoco-check: ok"
