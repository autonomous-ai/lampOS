"""Scores the rules on static_features.py's numbers: per gesture n/N on the shown
hand, split by stage, and the other gestures' false claims.

usage: static_score.py FEATURES.jsonl [--split dev|test|all] [--palm 0.5] [--conf 0.5] [--fails]
"""
import argparse
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rules  # noqa: E402

NAME = {"thumbs_up": "thumbs_up", "point": "point", "open_palm": "raised_hand"}


def on_truth(c, boxes):
    for x, y, bw, bh in boxes:
        if x - 0.25 * bw <= c[0] <= x + 1.25 * bw and y - 0.25 * bh <= c[1] <= y + 1.25 * bh:
            return True
    return False


def judge(r, palm_bar, conf_bar, face_guard=False, crop=False):
    tb = [b for l, b in zip(r["labels"], r["boxes"]) if l == r["cls"]]
    kp = np.array(r["kp"])
    out = {"palm": False, "lm": False, "said_on_hand": [], "said_any": []}
    for hnd in r["hands"] + (r.get("hands_crop", []) if crop else []):
        if hnd["palm"] < palm_bar:
            continue
        lm = None if hnd["lm"] is None or hnd["conf"] < conf_bar else np.array(hnd["lm"])
        if lm is not None:
            # back to pixels so angles are right on a wide picture
            lm = lm * [r["w"], r["h"], r["w"]]
        c = (lm[:, :2].mean(0) / [r["w"], r["h"]]) if lm is not None else hnd["pc"]
        mine = on_truth(c, tb)
        g = NAME.get(rules.hand_gesture(lm)) if lm is not None else None
        if g == "point" and face_guard and rules.index_at_mouth(lm, kp * [r["w"], r["h"], 1]):
            g = None
        if mine:
            out["palm"] = True
            out["lm"] = out["lm"] or lm is not None
            if g:
                out["said_on_hand"].append(g)
        if g:
            out["said_any"].append(g)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("features")
    ap.add_argument("--split", default="test")
    ap.add_argument("--palm", type=float, default=0.5)
    ap.add_argument("--conf", type=float, default=0.5)
    ap.add_argument("--face-guard", action="store_true")
    ap.add_argument("--crop", action="store_true", help="add the person-region search's hands (static_crop.py)")
    ap.add_argument("--min-box", type=float, default=0.0, help="only shown hands at least this wide (share of the picture)")
    a = ap.parse_args()
    rows = [json.loads(x) for x in open(a.features)]
    rows = [r for r in rows if a.split == "all" or r["split"] == a.split]
    res = {}
    for r in rows:
        tb = [b for l, b in zip(r["labels"], r["boxes"]) if l == r["cls"]]
        if r["truth"] != "none" and max((b[2] for b in tb), default=0) < a.min_box:
            continue
        res.setdefault(r["truth"], []).append((r, judge(r, a.palm, a.conf, a.face_guard, a.crop)))
    summary = {}
    for truth in ("thumbs_up", "point", "raised_hand"):
        js = res.get(truth, [])
        n = len(js)
        if not n:
            continue
        ok = sum(truth in j["said_on_hand"] for _, j in js)
        palm = sum(j["palm"] for _, j in js)
        lm = sum(j["lm"] for _, j in js)
        wrong = sum(bool(j["said_on_hand"]) and truth not in j["said_on_hand"] for _, j in js)
        summary[truth] = {"seen": ok, "n": n, "palm": palm, "landmarks": lm, "wrong": wrong}
        print(f"{truth:12s} seen {ok}/{n} = {100 * ok / n:5.1f}%   palm on the hand {palm}/{n} ({100 * palm / n:.1f}%), "
              f"landmarks {lm}/{n} ({100 * lm / n:.1f}%), rule {ok}/{lm} ({100 * ok / max(lm, 1):.1f}%), other said {wrong}")
    neg = res.get("none", [])
    for g in ("thumbs_up", "point", "raised_hand"):
        by = {}
        for r, j in neg:
            if g in j["said_any"]:
                by[r["cls"]] = by.get(r["cls"], 0) + 1
        k = sum(by.values())
        summary[f"false_{g}"] = {"n": k, "of": len(neg), "by": by}
        print(f"false {g:12s} {k}/{len(neg)} other-gesture stills ({100 * k / max(len(neg), 1):.1f}%) {by}")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
