"""Scores replay.py's pauses under each end rule. Usage: score.py OUT.json

A rule gives, for a pause, the ms from its start at which the line ends (or
None). An internal pause long enough ends the line there: a split, and the
detector re-arms. The final pause gives the delay (finished clips) or an early
end (unfinished clips ending before 1,200 ms).
"""
import json
import statistics
import sys

from replay import product_end


def product(r):
    if r["st"] is None:
        return None
    return product_end(r["st"], r["speech_ms"])


def t1_rule(c, t, also_st=False):
    def rule(r):
        base = product(r)
        v = r["t1"].get(str(c))
        if v is not None and v >= t and (not also_st or (r["st"] is not None and r["st"] >= 0.9)):
            return c if base is None else min(c, base)
        return base
    return rule


def t1_only(c, t):
    """turn-1-mini alone: ends at c when its score at c reaches t, else 1,200 ms."""
    def rule(r):
        v = r["t1"].get(str(c))
        if v is not None and v >= t:
            return c
        return 1200 if (r["pause_ms"] >= 200 or r["final"]) else None
    return rule


def score(rows, rule):
    clips = {}
    for r in rows:
        clips.setdefault(r["clip"], []).append(r)
    splits = clips_split = early = 0
    delays = []
    for rs in clips.values():
        split_here = False
        for r in rs:
            e = rule(r)
            if r["final"]:
                end = e if e is not None else 2000
                if rs[0]["finished"]:
                    delays.append(end)
                elif end < 1200:
                    early += 1
            elif e is not None and r["pause_ms"] >= e:
                splits += 1
                split_here = True
        clips_split += split_here
    fin = sum(1 for rs in clips.values() if rs[0]["finished"])
    return dict(splits=splits, clips_split=clips_split, delay_p50=statistics.median(delays),
                delay_mean=round(statistics.mean(delays)), early=early, unfinished=len(clips) - fin,
                finished=fin, clips=len(clips))


def main(path):
    rows = json.load(open(path))["rows"]
    rules = [("product (Smart Turn, 400/1200/1500)", product)]
    for c in (200, 300, 400, 500, 600):
        for t in (0.5, 0.6, 0.7, 0.8, 0.9):
            rules.append((f"t1 eot@{c}>={t}", t1_rule(c, t)))
            rules.append((f"t1@{c}>={t} and ST>=0.9", t1_rule(c, t, True)))
            rules.append((f"t1 alone@{c}>={t}, else 1200", t1_only(c, t)))
    base = score(rows, product)
    out = []
    for name, rule in rules:
        s = score(rows, rule)
        s["name"] = name
        s["added_splits"] = s["splits"] - base["splits"]
        s["saved_p50_ms"] = base["delay_p50"] - s["delay_p50"]
        s["saved_mean_ms"] = base["delay_mean"] - s["delay_mean"]
        out.append(s)
    for s in out:
        print(f"{s['name']:<34} splits {s['splits']:>4} ({s['added_splits']:+4}) clips {s['clips_split']:>4} "
              f"p50 {s['delay_p50']:>5} mean {s['delay_mean']:>5} saved p50 {s['saved_p50_ms']:>4} "
              f"mean {s['saved_mean_ms']:>4} early {s['early']:>3}/{s['unfinished']}")
    json.dump(out, open(path.replace(".json", "-scores.json"), "w"), indent=1)


if __name__ == "__main__":
    main(sys.argv[1])
