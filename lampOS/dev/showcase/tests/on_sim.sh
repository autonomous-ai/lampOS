#!/bin/bash
# Each showcase program, unchanged, against the kit's MuJoCo sim (lampOS/dev/sim, started with --silent).
# usage: LAMP=<the sim, as host:port> tests/on_sim.sh     (run from anywhere; the kit installed)
# The sim's room is scripted: a face from 4 s to 25 s of every 36 s, a clap every 16 s, and it has no
# music score, room/activity, voice/state, expression/state or think slow: expect little-dance to wait for
# them (the kit says so), plan-evening to end saying its agent could not, and hello-nod and clap-light to wait.
# (lm sim, the kit's own simulated lamp, runs them too: export LAMP as it says, then this script.)
: "${LAMP:?set LAMP to the sim, as host:port}"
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
G=$!; sleep 12; lm pub focus/start '{"minutes": 0.2}'; sleep 18; kill $G 2>/dev/null; wait $G 2>/dev/null
