"""lamp-eyes' share of a core by what the monitor showed, from this folder alone.

    python3 -I recount.py

The same arithmetic as lamp-vision-evals `data/attention-live-20261209/scripts/cpu_phases.py`:
eyes-cpu.txt is the run's sampler on the lamp (wall ms, lamp-eyes' utime + stime in ticks, ticks
a second, every 2 s), clock-pairs.txt maps the lamp's monotonic clock to wall time, and steps.json
is the played steps on the lamp's clock (numbers and ids only, from the run's lines.json). A
sample counts for a step from 2 s after it starts to its end; samples within 1 s of a step that are
not inside one are left out; the rest are "no face (black)".
"""
import json
import pathlib
import statistics

here = pathlib.Path(__file__).parent
rows = [tuple(map(int, l.split())) for l in open(here / "eyes-cpu.txt") if len(l.split()) == 3]
pairs = [tuple(map(int, l.split())) for l in open(here / "clock-pairs.txt") if l.strip()]
off = statistics.median([m - w * 1000 for m, w in pairs])
steps = [(s["lamp_at_us"], s["lamp_end_us"], s["kind"])
         for s in json.load(open(here / "steps.json"))["steps"] if s["kind"] in ("alone", "tv")]
by = {}
for (w0, c0, hz), (w1, c1, _) in zip(rows, rows[1:]):
    mid = (w0 + w1) / 2 * 1000 + off
    kind = next((k for a, b, k in steps if a + 2e6 <= mid <= b), None)
    if kind is None and any(a - 1e6 <= mid <= b + 1e6 for a, b, k in steps):
        continue
    by.setdefault(kind or "no face (black)", []).append((c1 - c0) / hz / ((w1 - w0) / 1000) * 100)
for k, v in by.items():
    print(f"{k:16} {statistics.mean(v):5.1f}% of a core (p50 {statistics.median(v):.1f}, p90 "
          f"{sorted(v)[int(0.9 * (len(v) - 1))]:.1f}; {len(v)} samples of 2 s)")
