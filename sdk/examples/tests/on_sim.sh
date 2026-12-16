#!/bin/bash
# Each example with a main.py, unchanged, against pai sim, the kit's simulated lamp.
# usage: run pai sim in one terminal; in another, export ROBOT as it says, then tests/on_sim.sh
# (from anywhere, with the kit installed).
# pai sim makes no claps (pai pub ears/sudden sends one) and has no music score or room/activity:
# a program waiting for those waits.
: "${ROBOT:?set ROBOT to the simulated lamp, as pai sim says it}"
cd "$(dirname "$0")/.." || exit 1
for p in hello-nod clap-light little-dance; do
  echo "== $p, 50 s"
  python -u "$p/main.py" &
  G=$!; sleep 50; kill $G 2>/dev/null; wait $G 2>/dev/null
done
echo "== see-you --now"
python -u see-you/main.py --now
echo "== plan-evening"
python -u plan-evening/main.py
echo "== focus-buddy, a round asked for (0.2 min), 30 s"
python -u focus-buddy/main.py &
G=$!; sleep 12; pai pub focus/start '{"minutes": 0.2}'; sleep 18; kill $G 2>/dev/null; wait $G 2>/dev/null
