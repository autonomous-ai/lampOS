"""Recompute every figure in this folder's README from the files beside it (standard library only).

    python3 -I recompute.py

1. Speaking, per second (seconds.tsv): a second counts when a face is in half its looks or more; it is "yes"
   when 13/25 of its looks or more say speaking; its truth is "talk" when 13 or more of its 25 frame centres
   fall in the played person's own talk. Talk caught = alone talk seconds said yes; silent false = alone silent
   seconds said yes; others' talk false = tv seconds (all silent) said yes.
2. lamp-eyes' CPU (eyes-cpu.txt, clock-pairs.txt, steps.json): each 2 s sample's share of a core, placed by
   its midpoint: in a step from 2 s after its start to its end; left out in a step's first 2 s or within 1 s
   of a step's start or end; "no face" more than 1 s outside every step. The alone samples are split by the
   scored seconds they touch (seconds.tsv): all talk, all silent, or both.
3. Looks on the NPU and Light-ASD's seconds read (journal-counters.txt, product-path-20261211/).
"""
import json
import os
import re
import statistics

HERE = os.path.dirname(os.path.abspath(__file__))


def at(name):
    return os.path.join(HERE, name)


def pct(a, b):
    return f"{100 * a / b:.1f}%" if b else "-"


def speaking():
    rows = []
    with open(at("seconds.tsv")) as f:
        cols = f.readline().rstrip("\n").split("\t")
        for line in f:
            rows.append(dict(zip(cols, line.rstrip("\n").split("\t"))))
    print(f"speaking, {len(rows)} scored seconds of the played set (seconds.tsv)")
    print(f"{'row':34} {'talk caught':>17} {'silent false':>17} {'others talk false':>19}")
    for key, label in (("product", "today's product rule (replay)"),
                       ("live_bus", "the switched-on build, live"),
                       ("live_frames", "  the same, at the looks' frames")):
        c = {"talk": [0, 0], "silent": [0, 0], "tv": [0, 0]}
        for r in rows:
            looks, face, yes = (int(r[f"{key}_{x}"]) for x in ("looks", "face_looks", "yes_looks"))
            assert (r["truth"] == "talk") == (int(r["own_talk_frames_of_25"]) >= 13)
            if not (looks > 0 and face >= looks / 2):
                continue
            said = looks > 0 and yes >= 13 / 25 * looks
            group = "tv" if r["kind"] == "tv" else r["truth"]
            c[group][0] += said
            c[group][1] += 1
        cells = [f"{c[g][0]:>4}/{c[g][1]:<4} {pct(*c[g]):>6}" for g in ("talk", "silent", "tv")]
        print(f"{label:34} {cells[0]:>17} {cells[1]:>17} {cells[2]:>19}")


def cpu():
    rows = [tuple(map(int, x.split())) for x in open(at("eyes-cpu.txt")) if len(x.split()) == 3]
    pairs = [tuple(map(int, x.split())) for x in open(at("clock-pairs.txt")) if x.strip()]
    off = statistics.median([m - w * 1000 for m, w in pairs])
    steps = [(s["lamp_at_us"], s["lamp_end_us"], s["kind"]) for s in json.load(open(at("steps.json")))["steps"]
             if s["kind"] in ("alone", "tv")]
    # The alone steps' scored seconds and their truth, to split the alone samples by what the person did.
    with open(at("seconds.tsv")) as f:
        cols = f.readline().rstrip("\n").split("\t")
        secs = [dict(zip(cols, x.rstrip("\n").split("\t"))) for x in f]
    secs = [(int(s["lamp_a_us"]), int(s["lamp_b_us"]), s["truth"]) for s in secs if s["kind"] == "alone"]
    by = {}
    for (w0, c0, hz), (w1, c1, _) in zip(rows, rows[1:]):
        a, b = w0 * 1000 + off, w1 * 1000 + off
        mid = (a + b) / 2
        kind = next((k for s, e, k in steps if s + 2e6 <= mid <= e), None)
        if kind is None and any(s - 1e6 <= mid <= e + 1e6 for s, e, k in steps):
            continue
        share = (c1 - c0) / hz / ((w1 - w0) / 1000) * 100
        by.setdefault(kind or "no face", []).append(share)
        if kind == "alone":
            touched = {t for s, e, t in secs if s < b and e > a}
            part = {"talk"}, {"silent"}
            what = "in talk" if touched == part[0] else "in silent" if touched == part[1] else "across both"
            by.setdefault(f"  {what}", []).append(share)
    print(f"\nlamp-eyes' CPU, % of a core, {len(rows)} samples every 2 s (eyes-cpu.txt)")
    for k in ("alone", "  in talk", "  in silent", "  across both", "tv", "no face"):
        v = by[k]
        print(f"{k:14} mean {statistics.mean(v):5.1f}  p50 {statistics.median(v):5.1f}  "
              f"p90 {sorted(v)[int(0.9 * (len(v) - 1))]:5.1f}  n={len(v)}")


def counters(name):
    npu = cpu_looks = asd_s = minutes = 0
    for line in open(at(name)):
        m = re.search(r"LAMP_EYES_NPU=on, last 10 s: (\d+) looks by the NPU, (\d+) fell back", line)
        if m:
            npu += int(m.group(1))
            cpu_looks += int(m.group(2))
        m = re.search(r"LAMP_EYES_SPEAKING_ASD, last minute: .* (\d+) seconds read", line)
        if m:
            asd_s += int(m.group(1))
            minutes += 1
    return npu, cpu_looks, asd_s, minutes


def journal():
    for name, what in (("journal-counters.txt", "10 Dec 22:30 run"),
                       ("product-path-20261211/journal-counters-main.txt", "11 Dec 00:02 product paths, main play")):
        npu, cpu_looks, asd_s, minutes = counters(name)
        print(f"\n{what} ({name}):")
        print(f"  looks on the NPU in the 10 s lines: {npu} of {npu + cpu_looks} "
              f"({100 * npu / (npu + cpu_looks):.1f}%), {cpu_looks} on the CPU")
        print(f"  Light-ASD: {asd_s} seconds read in {minutes} minute lines")


if __name__ == "__main__":
    speaking()
    cpu()
    journal()
