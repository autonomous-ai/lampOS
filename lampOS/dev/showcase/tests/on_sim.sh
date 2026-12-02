#!/bin/bash
# Each program, unchanged, against the MuJoCo sim (first/kit-integration dev/sim, port 18800, --silent).
# The sim's room is scripted: a face from 4 s to 25 s of every 36 s, a clap every 16 s, no music score,
# no room/activity, no voice/state, no think slow. What each program does there is in evidence/sim/.
cd "$(dirname "$0")/.." || exit 1
. .venv/bin/activate
export LAMP=127.0.0.1:18800
OUT=evidence/sim/programs-$(date +%H%M)
mkdir -p "$OUT"
python tools/watch.py "$OUT/topics.jsonl" 200 body/gesture light/state voice/said focus/state > /dev/null 2>&1 &
W=$!
sleep 1
for p in hello-nod clap-light little-dance; do
  echo "== $p, 50 s" | tee -a "$OUT/runs.txt"
  python -u programs/$p/main.py >> "$OUT/runs.txt" 2>&1 &
  G=$!; sleep 50; kill $G; wait $G 2>/dev/null
done
echo "== see-you --now" | tee -a "$OUT/runs.txt"
python -u programs/see-you/main.py --now >> "$OUT/runs.txt" 2>&1
echo "== plan-evening" | tee -a "$OUT/runs.txt"
python -u programs/plan-evening/main.py >> "$OUT/runs.txt" 2>&1
echo "== focus-buddy, a round asked for (0.2 min)" | tee -a "$OUT/runs.txt"
python -u programs/focus-buddy/main.py >> "$OUT/runs.txt" 2>&1 &
G=$!; sleep 4; lm pub focus/start '{"minutes": 0.2}' >> "$OUT/runs.txt" 2>&1; sleep 22; kill $G; wait $G 2>/dev/null
sleep 2; kill $W; wait $W 2>/dev/null
python - "$OUT/topics.jsonl" <<'EOF' | tee "$OUT/summary.txt"
import json, sys
rows = [json.loads(l) for l in open(sys.argv[1])]
for r in rows:
    if r["topic"] in ("body/gesture", "voice/said", "focus/state"):
        print(r["at"], r["topic"], r["m"])
EOF
echo "runs: $OUT/runs.txt"
